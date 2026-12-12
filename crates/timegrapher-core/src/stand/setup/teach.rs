//! Set Up, variant B (#3030, S8): a stand built differently from the
//! reference design is taught position by position. After Motors, **My
//! Stand Is Built Differently** starts teaching: the user jogs the stand to
//! each position and saves it, both servos' counts kept for that position.
//! **Finish** puts each servo's seam in the middle of its gap.
//!
//! **Angles.** Teaching starts where the stand stands, the person having
//! seen that the tilt cable is unwound: that pose is each servo's zero,
//! with a cable wind of 0, and its jogs are free (as after Match). Every
//! angle is the cable wind followed ([`super::super::wind`]), through every
//! turn, and a position is saved as those counts, never a reading (Norm
//! 192 on #3099, section 4). While teaching, each servo's kept limits hold
//! every angle it has been followed at since teaching started, hand moves
//! included, one [`EDGE_SLACK_DEG`] past each end; they are written before
//! a jog that widens them, and as a hand turn widens them, so a sheet
//! closed (or a stand switched off) half way leaves every count with one
//! angle and teaching goes on where it stopped (Norm 183 on #3073). A jog
//! that would leave less than [`MIN_GAP_DEG`] of the turn is refused; a
//! hand turn that far can't be refused, so Save Here and Finish are, with
//! the cable wind's words. **Finish** narrows the limits to
//! the span of the angles taught and the angle the servo stands at, one
//! slack past the farthest each way (so a single angle still gives
//! limits). Every taught pose was reached by jogging, so a test's move
//! between two taught positions stays inside what the user jogged through
//! and never crosses the gap ([`super::super::geometry`]).
//!
//! A servo's direction isn't checked on a stand built differently: it is
//! kept as it was, else taken as [`Direction::Forward`].

use super::*;
use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stand::geometry::{counts_of, Limits, LimitsError, EDGE_SLACK_DEG, MIN_GAP_DEG};
use crate::stand::store::Taught;
use crate::stand::wind::wind_words;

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

/// Why teaching can't go on: the cable wind isn't known.
const TEACH_NOT_KNOWN: &str = "how far the stand has turned since teaching started isn't known, \
     so the positions taught can't be used yet: confirm what you see first, or jog the rotation \
     back, slowly, to where teaching started and confirm that";

/// Why Save Here or Finish is refused: the servo playing `role` is
/// followed at `deg`, past what teaching can hold.
fn too_far_words(role: Role, deg: f64) -> String {
    let rest = "where teaching started";
    let at = match role {
        Role::Rotation => wind_words(deg, rest),
        Role::Tilt => format!("{} from {rest}", angle_words(deg)),
    };
    format!(
        "the {} is at {at}, further than teaching can hold (it can turn through at most \
         {MOST_TURN_DEG:.0}°): jog it back the way it came",
        role_words(role).to_lowercase()
    )
}

/// The words for a position a stand built differently wasn't taught.
fn untaught_words(p: Position, names: PositionNames) -> String {
    format!(
        "{} isn't taught, so the stand can't turn the watch to it.",
        p.short_in(names)
    )
}

impl SetUp {
    /// Refused unless My Stand Is Built Differently started teaching.
    fn teaching(&self) -> Result<StandSettings, String> {
        match (self.teaching, self.matched) {
            (true, true) => self.roles_kept(),
            _ => Err("press My Stand Is Built Differently first".into()),
        }
    }

    /// My Stand Is Built Differently (#3030, variant B), after Motors: the
    /// stand is taught from where it stands. A stand taught before goes on
    /// from its kept zeros and limits, once its cable wind is known (kept
    /// and followed, or confirmed: [`SetUp::wind_to_confirm`]); any other
    /// starts afresh here, the person having seen the tilt cable unwound,
    /// its zeros where both servos stand with a cable wind of 0, its limits
    /// around them, any positions taught before forgotten: a stand left
    /// before any Save Here loses nothing by that. Either way the stand is
    /// kept as being taught, not set up, until Finish.
    pub fn built_differently(&mut self) -> Result<(), String> {
        let s = self.roles_kept()?;
        let rotation = self.bench.raw(s.rotation.bus_id)?;
        let tilt = self.bench.raw(s.tilt.bus_id)?;
        if resumable(&s) {
            let winds = [s.rotation.bus_id, s.tilt.bus_id].map(|id| self.bench.wind(id));
            let [Some(r), Some(t)] = winds else {
                return Err(TEACH_NOT_KNOWN.into());
            };
            for (role, servo, c) in [(Role::Rotation, &s.rotation, r), (Role::Tilt, &s.tilt, t)] {
                let deg = servo.angle_of(c).ok_or("teaching lost its start")?;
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
        self.bench.set_wind_at(s.rotation.bus_id, 0, rotation)?;
        self.bench.set_wind_at(s.tilt.bus_id, 0, tilt)?;
        self.matched = true;
        self.teaching = true;
        Ok(())
    }

    /// Both servos' cable winds followed now, counts from where teaching
    /// started, and their angles, rotation then tilt. Refused, with the
    /// cable wind's words, where either lies outside the limits teaching
    /// kept: a hand turned it past what teaching can hold (Norm 192,
    /// section 4).
    fn taught_here(&mut self) -> Result<([f64; 2], [i32; 2]), String> {
        let s = self.teaching()?;
        let counts = self.followed_counts()?;
        let angles = self.angles().ok_or("teaching lost its start")?;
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
        let id = self.bus_id(role)?;
        self.read_from_zero(role, id)?;
        let here = self.angles().ok_or("teaching lost its start")?[Self::slot(role)];
        // Where the jog ends: a free jog turns whole counts.
        let to = here + deg_of_counts(counts_of(step_deg).round() as i32);
        self.widen_to(role, here.min(to), here.max(to))
    }

    /// While teaching, as the sheet waits for the person: widen each
    /// servo's kept limits to hold the angle it is followed at, so a hand
    /// turn is held as a jog is. One that would leave less than
    /// [`MIN_GAP_DEG`] of the turn can't be held: the limits stay, and Save
    /// Here and Finish are refused while the servo stands outside them.
    pub(super) fn widen_here(&mut self) -> Result<(), String> {
        let Some(angles) = self.angles() else {
            return Ok(());
        };
        for role in CHECKS {
            let deg = angles[Self::slot(role)];
            // Too far to hold: the limits stay as they were.
            let _ = self.widen_to(role, deg, deg);
        }
        Ok(())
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
    /// Gives the words for each position not taught.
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
        self.lapsed = false;
        self.teaching = false;
        self.bench.centre(s.tilt.bus_id)?;
        self.bench.centre(s.rotation.bus_id)?;
        let kept = self.kept().ok_or("the stand's settings went away")?;
        Ok((TAUGHT.iter())
            .filter(|p| kept.taught(**p).is_none())
            .map(|p| untaught_words(*p, names))
            .collect())
    }
}

#[cfg(test)]
#[path = "teach_tests.rs"]
mod tests;
