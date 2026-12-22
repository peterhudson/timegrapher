//! Set Up, variant B (#3030, S8): a stand built differently from the
//! reference design is taught position by position. After Which Motor, **My
//! Stand Is Built Differently** starts teaching: the user jogs the stand to
//! each position and saves it, both servos' counts kept for that position.
//! **Finish** puts each servo's seam in the middle of its gap.
//!
//! **Angles.** Teaching starts where the stand stands, the person having
//! seen that the tilt cable is unwound: that pose is each servo's zero,
//! and each servo is recentred there, so its seam lies half a turn away
//! and bounds its jogs, which are free as after Match (Norm 216 on #3198).
//! Every angle comes from one reading, and a position is saved as both
//! servos' counts from their zeros (Norm 192 on #3099, section 4). While
//! teaching, each servo's kept limits hold every angle it has been jogged
//! to since teaching started, one [`EDGE_SLACK_DEG`] past each end; they
//! are written before a jog that widens them, so a sheet closed (or a
//! stand switched off) half way leaves every count with one angle and
//! teaching goes on where it stopped (Norm 183 on #3073). A jog that would
//! leave less than [`MIN_GAP_DEG`] of the turn is refused. **Finish**
//! narrows the limits to the span of the angles taught and the angle the
//! servo stands at, one slack past the farthest each way (so a single
//! angle still gives limits). Every taught pose was reached by jogging, so
//! a test's move between two taught positions stays inside what the user
//! jogged through and never crosses the gap ([`super::super::geometry`]).
//!
//! A servo's direction isn't checked on a stand built differently: it is
//! kept as it was, else taken as [`Direction::Forward`].

use super::*;
use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stand::geometry::{counts_of, Limits, LimitsError, EDGE_SLACK_DEG, MIN_GAP_DEG};
use crate::stand::store::Taught;

/// The most a servo of a stand built differently turns through while it
/// is taught, degrees: its limits, one [`EDGE_SLACK_DEG`] past each end,
/// must leave [`MIN_GAP_DEG`] of the turn.
pub const MOST_TURN_DEG: f64 = 360.0 - MIN_GAP_DEG - 2.0 * EDGE_SLACK_DEG;

/// One row of the positions a stand built differently is taught: saved,
/// with both servos' angles from where teaching started (rotation then
/// tilt), or not yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaughtRow {
    pub position: Position,
    pub angles: Option<[f64; 2]>,
}

/// The positions taught: the Positions Test's six and the Dynamic Poise
/// stops, each once ([`Position::TEN`]).
pub const TAUGHT: [Position; 10] = Position::TEN;

/// The angles of a taught position `t` of stand `s`, rotation then tilt:
/// its counts from each zero, the way the user sees them.
fn taught_angles(s: &StandSettings, t: &Taught) -> Option<[f64; 2]> {
    let [r, tl] = t.at();
    Some([s.rotation.angle_of(r)?, s.tilt.angle_of(tl)?])
}

/// Whether `deg` lies inside the kept limits of `servo`, with the slack.
fn inside(servo: &ServoSettings, deg: f64) -> bool {
    servo
        .limits_deg
        .is_some_and(|[low, high]| (low - EDGE_SLACK_DEG..=high + EDGE_SLACK_DEG).contains(&deg))
}

/// Whether stand `s` is being taught and can go on from its kept zeros
/// and limits: it has taught positions, and both servos zeros and limits.
fn resumable(s: &StandSettings) -> bool {
    !s.taught.is_empty()
        && s.rotation.axis(Role::Rotation).is_some()
        && s.tilt.axis(Role::Tilt).is_some()
}

/// The limits that hold every angle of `angles` (rotation then tilt),
/// [`EDGE_SLACK_DEG`] past the farthest each way. Each angle lies inside
/// the limits kept while teaching, which leave the gap, so these can only
/// leave more of it.
fn span(angles: &[[f64; 2]]) -> Result<StandLimits, String> {
    let one = |role: Role| -> Result<[f64; 2], String> {
        let k = SetUp::slot(role);
        let low = angles.iter().map(|a| a[k]).fold(f64::INFINITY, f64::min);
        let high = angles
            .iter()
            .map(|a| a[k])
            .fold(f64::NEG_INFINITY, f64::max);
        let (low, high) = (low - EDGE_SLACK_DEG, high + EDGE_SLACK_DEG);
        match Limits::new(low, high) {
            Ok(_) => Ok([low, high]),
            Err(e) => Err(format!("{}: {e:?}", role_words(role))),
        }
    };
    Ok(StandLimits {
        rotation: one(Role::Rotation)?,
        tilt: one(Role::Tilt)?,
    })
}

/// Why Save Here or Finish is refused: the servo playing `role` reads
/// `deg`, past what teaching can hold.
fn too_far_words(role: Role, deg: f64) -> String {
    format!(
        "the {} is at {} from where teaching started, further than teaching can hold (it can turn through at most \
         {MOST_TURN_DEG:.0}°): jog it back the way it came",
        role_words(role).to_lowercase(),
        angle_words(deg)
    )
}

/// The one line for the positions a stand built differently wasn't
/// taught, in `TAUGHT` order; none when it was taught them all, so a
/// station card's Stand row stays one line (Hugh 207 on #3310).
fn untaught_words(left: &[Position], names: PositionNames) -> Option<String> {
    let named: Vec<String> = left.iter().map(|p| p.short_in(names)).collect();
    match named.len() {
        0 => None,
        1 => Some(format!(
            "{} isn't taught, so the stand can't turn the watch to it.",
            named[0]
        )),
        _ => Some(format!(
            "{} aren't taught, so the stand can't turn the watch to them.",
            crate::session::and_list(&named)
        )),
    }
}

impl SetUp {
    /// Refused unless My Stand Is Built Differently started teaching.
    fn teaching(&self) -> Result<StandSettings, String> {
        match (self.teaching, self.matched) {
            (true, true) => self.roles_kept(),
            _ => Err("press My Stand Is Built Differently first".into()),
        }
    }

    /// My Stand Is Built Differently (#3030, variant B), after Which Motor: the
    /// stand is taught from where it stands. A stand taught before goes on
    /// from its kept zeros and limits; any other starts afresh here, the
    /// person having seen the tilt cable unwound, its zeros where both
    /// servos stand, each recentred there ([`SetUp::matched`]), its limits
    /// around them, any positions taught before forgotten: a stand left
    /// before any Save Here loses nothing by that. Either way the stand is
    /// kept as being taught, not set up, until Finish.
    pub fn built_differently(&mut self) -> Result<(), String> {
        let s = self.roles_kept()?;
        let rotation = self.bench.raw(s.rotation.bus_id)?;
        let tilt = self.bench.raw(s.tilt.bus_id)?;
        if resumable(&s) {
            for (role, servo, raw) in [
                (Role::Rotation, &s.rotation, rotation),
                (Role::Tilt, &s.tilt, tilt),
            ] {
                let deg = (servo.counts_from_zero(raw))
                    .and_then(|c| servo.angle_of(c))
                    .ok_or("teaching lost its start")?;
                if !inside(servo, deg) {
                    return Err(format!(
                        "the {} is outside the limits it was taught: jog it back toward the \
                         positions taught",
                        role_words(role).to_lowercase()
                    ));
                }
            }
            self.keep(|kept| kept.teaching = true)?;
            self.matched = true;
            self.teaching = true;
            return Ok(());
        }
        self.keep(|kept| {
            for (servo, raw) in [(&mut kept.rotation, rotation), (&mut kept.tilt, tilt)] {
                servo.zero = Some(raw);
                servo.direction.get_or_insert(Direction::Forward);
                servo.limits_deg = Some([-EDGE_SLACK_DEG, EDGE_SLACK_DEG]);
            }
            kept.taught.clear();
            kept.teaching = true;
        })?;
        self.recentre_both(&s)?;
        self.matched = true;
        self.teaching = true;
        Ok(())
    }

    /// Both servos' counts now from where teaching started, and their
    /// angles, rotation then tilt. Refused where either lies outside the
    /// limits teaching kept (Norm 192, section 4).
    fn taught_here(&mut self) -> Result<([f64; 2], [i32; 2]), String> {
        let s = self.teaching()?;
        let counts = self.counts_now()?;
        let angles = [s.rotation.angle_of(counts[0]), s.tilt.angle_of(counts[1])];
        let [Some(r), Some(t)] = angles else {
            return Err("teaching lost its start".into());
        };
        let angles = [r, t];
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            let deg = angles[Self::slot(role)];
            if !inside(servo, deg) {
                return Err(too_far_words(role, deg));
            }
        }
        Ok((angles, counts))
    }

    /// The angles of every position taught but `but`, rotation then tilt.
    fn other_taught(s: &StandSettings, but: Option<Position>) -> Result<Vec<[f64; 2]>, String> {
        (s.taught.iter())
            .filter(|t| but.is_none_or(|p| Position::parse(&t.position) != Some(p)))
            .map(|t| {
                taught_angles(s, t)
                    .ok_or_else(|| format!("{} taught before can't be read", t.position))
            })
            .collect()
    }

    /// While teaching, before a jog of `step_deg` (the way the user sees
    /// it) of the servo playing `role`: widen its kept limits to hold
    /// where the jog ends, and write them before anything moves. Refused,
    /// with nothing moved or kept, when they would leave less than
    /// [`MIN_GAP_DEG`] of its turn.
    pub(super) fn widen(&mut self, role: Role, step_deg: f64) -> Result<(), String> {
        let here = self.angles().ok_or("teaching lost its start")?[Self::slot(role)];
        // Where the jog ends: a free jog turns whole counts.
        let to = here + deg_of_counts(counts_of(step_deg).round() as i32);
        self.widen_to(role, here.min(to), here.max(to))
    }

    /// While teaching, widen the kept limits of the servo playing `role`
    /// to hold `from` to `to` degrees (one slack past each), and write them
    /// before anything moves. Refused, with nothing kept, when they would
    /// leave less than [`MIN_GAP_DEG`] of its turn.
    fn widen_to(&mut self, role: Role, from: f64, to: f64) -> Result<(), String> {
        let s = self.teaching()?;
        let servo = match role {
            Role::Rotation => &s.rotation,
            Role::Tilt => &s.tilt,
        };
        let [low, high] = servo.limits_deg.unwrap_or([from, to]);
        let wide = [
            low.min(from - EDGE_SLACK_DEG),
            high.max(to + EDGE_SLACK_DEG),
        ];
        if wide == [low, high] {
            return Ok(());
        }
        if let Err(LimitsError::GapTooSmall { .. }) = Limits::new(wide[0], wide[1]) {
            return Err(format!(
                "the {} can't turn further this way: it has turned through {:.0}° since \
                 teaching started, and it can turn through at most {MOST_TURN_DEG:.0}°. Take a \
                 smaller step, or reach the position the other way round",
                role_words(role).to_lowercase(),
                high - low - 2.0 * EDGE_SLACK_DEG
            ));
        }
        self.keep(|kept| {
            let servo = match role {
                Role::Rotation => &mut kept.rotation,
                Role::Tilt => &mut kept.tilt,
            };
            servo.limits_deg = Some(wide);
        })
    }

    /// Save Here: keep where both servos stand as position `p`, over any
    /// taught for it before. The kept limits already hold it: they hold
    /// every pose since teaching started.
    pub fn teach(&mut self, p: Position) -> Result<(), String> {
        let (_, counts) = self.taught_here()?;
        self.keep(|kept| kept.teach(p, counts))
    }

    /// Whether this stand was taught position by position before: the sheet
    /// then opens with My Stand Is Built Differently chosen.
    pub fn is_taught(&self) -> bool {
        self.kept().is_some_and(|s| s.taught_way())
    }

    /// The positions to teach, in [`TAUGHT`]'s order, each saved with its
    /// angles or not yet.
    pub fn taught(&self) -> Vec<TaughtRow> {
        let kept = self.kept();
        TAUGHT
            .iter()
            .map(|&position| TaughtRow {
                position,
                angles: (kept.as_ref())
                    .and_then(|s| Some((s, s.taught(position)?)))
                    .and_then(|(s, t)| taught_angles(s, t)),
            })
            .collect()
    }

    /// Finish, on a stand built differently: keep the limits that hold
    /// every position taught and where the stand stands, then put each
    /// servo's seam in the middle of its gap (the tilt first). A servo
    /// whose seam lay inside its limits ends at their middle; one whose
    /// seam already lay in its gap doesn't move. Refused with nothing
    /// taught.
    /// Gives one line naming the positions not taught, or none.
    pub fn finish_taught(&mut self, names: PositionNames) -> Result<Vec<String>, String> {
        let (here, _) = self.taught_here()?;
        let s = self.teaching()?;
        if s.taught.is_empty() {
            return Err("save at least one position first".into());
        }
        let mut angles = Self::other_taught(&s, None)?;
        angles.push(here);
        let limits = span(&angles)?;
        self.keep(|kept| {
            kept.keep_limits(&limits);
            kept.teaching = false;
        })?;
        self.matched = false;
        self.teaching = false;
        let tilt = self.bench.centre(s.tilt.bus_id);
        if let Err(e) = tilt.and_then(|()| self.bench.centre(s.rotation.bus_id)) {
            // Stopped, what was taught still holds: Finish asked again
            // goes on.
            if self.stopped() {
                self.keep(|kept| kept.teaching = true)?;
                (self.matched, self.teaching) = (true, true);
            }
            return Err(e);
        }
        let kept = self.kept().ok_or("the stand's settings went away")?;
        let left: Vec<Position> = (TAUGHT.iter().copied())
            .filter(|p| kept.taught(*p).is_none())
            .collect();
        Ok(untaught_words(&left, names).into_iter().collect())
    }
}

#[cfg(test)]
#[path = "teach_tests.rs"]
mod tests;
