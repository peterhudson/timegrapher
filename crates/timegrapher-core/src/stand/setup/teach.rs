//! Set Up, variant B (#3030, S8): a stand built differently from the
//! reference design is taught position by position. After Motors, **My
//! Stand Is Built Differently** starts teaching: the user jogs the stand to
//! each position and saves it, both servos' counts kept for that position.
//! **Finish** puts each servo's seam in the middle of its gap.
//!
//! **Angles.** Teaching starts where the stand stands: that pose is each
//! servo's zero, and its jogs are free (as after Match), so an angle is
//! known through the whole turn and past half of it. While teaching, each
//! servo's kept limits hold every angle it has stood at since teaching
//! started, one [`EDGE_SLACK_DEG`] past each end, and are written before a
//! jog that widens them, so a sheet closed (or a stand switched off) half
//! way leaves every count with one angle and teaching goes on where it
//! stopped (Norm 183 on #3073). A jog that would leave less than
//! [`MIN_GAP_DEG`] of the turn is refused. **Finish** narrows the limits to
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
use crate::stand::geometry::{
    counts_of, Limits, LimitsError, Reading, COUNTS_PER_TURN, EDGE_SLACK_DEG, MIN_GAP_DEG,
};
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

/// The angle the servo `servo`, playing `role`, reads at raw count `raw`,
/// if it has a zero and limits and `raw` lies inside them.
fn angle_at(servo: &ServoSettings, role: Role, raw: u16) -> Option<f64> {
    match servo.axis(role)?.reading(raw) {
        Reading::Inside { deg } => Some(deg),
        Reading::Outside { .. } => None,
    }
}

/// The angles a taught position `t` of stand `s` reads at, rotation then
/// tilt.
fn taught_angles(s: &StandSettings, t: &Taught) -> Option<[f64; 2]> {
    Some([
        angle_at(&s.rotation, Role::Rotation, t.rotation)?,
        angle_at(&s.tilt, Role::Tilt, t.tilt)?,
    ])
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
        match (self.teaching, self.from_zero) {
            (true, Some(_)) => self.roles_kept(),
            _ => Err("press My Stand Is Built Differently first".into()),
        }
    }

    /// My Stand Is Built Differently (#3030, variant B), after Motors: the
    /// stand is taught from where it stands. A stand taught before goes on
    /// from its kept zeros and limits; any other starts afresh here, its
    /// zeros where both servos stand and its limits around them, any
    /// positions taught before forgotten: a stand left before any Save
    /// Here loses nothing by that. Either way the stand is kept as being
    /// taught, not set up, until Finish.
    pub fn built_differently(&mut self) -> Result<(), String> {
        let s = self.roles_kept()?;
        let rotation = self.bench.raw(s.rotation.bus_id)?;
        let tilt = self.bench.raw(s.tilt.bus_id)?;
        if resumable(&s) {
            let mut at = [0; 2];
            for (role, servo, raw) in [
                (Role::Rotation, &s.rotation, rotation),
                (Role::Tilt, &s.tilt, tilt),
            ] {
                let deg = angle_at(servo, role, raw).ok_or_else(|| {
                    format!(
                        "the {} is outside the limits it was taught: jog it back toward the \
                         positions taught",
                        role_words(role).to_lowercase()
                    )
                })?;
                let sign = servo.direction.unwrap_or(Direction::Forward).sign();
                at[Self::slot(role)] = sign * counts_of(deg).round() as i32;
            }
            self.keep(|kept| kept.teaching = true)?;
            self.from_zero = Some(at);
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
        self.from_zero = Some([0, 0]);
        self.teaching = true;
        Ok(())
    }

    /// Both servos read now, their angles from where teaching started,
    /// rotation then tilt, and their raw counts, rotation then tilt.
    fn taught_here(&mut self) -> Result<([f64; 2], [u16; 2]), String> {
        let s = self.teaching()?;
        let turn = i32::from(COUNTS_PER_TURN);
        let mut raw = [0; 2];
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            let at = self.read_from_zero(role, servo.bus_id)?;
            let zero = servo.zero.ok_or("teaching lost its start")?;
            raw[Self::slot(role)] = (i32::from(zero) + at).rem_euclid(turn) as u16;
        }
        let angles = self.angles().ok_or("teaching lost its start")?;
        Ok((angles, raw))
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
        let s = self.teaching()?;
        let id = self.bus_id(role)?;
        self.read_from_zero(role, id)?;
        let here = self.angles().ok_or("teaching lost its start")?[Self::slot(role)];
        let servo = match role {
            Role::Rotation => &s.rotation,
            Role::Tilt => &s.tilt,
        };
        let [low, high] = servo.limits_deg.unwrap_or([here, here]);
        // Where the jog ends: a free jog turns whole counts.
        let to = here + deg_of_counts(counts_of(step_deg).round() as i32);
        let wide = [low.min(to - EDGE_SLACK_DEG), high.max(to + EDGE_SLACK_DEG)];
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
        let (_, raw) = self.taught_here()?;
        let [rotation, tilt] = [Role::Rotation, Role::Tilt].map(|r| raw[Self::slot(r)]);
        self.keep(|kept| kept.teach(p, tilt, rotation))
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
        self.from_zero = None;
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
