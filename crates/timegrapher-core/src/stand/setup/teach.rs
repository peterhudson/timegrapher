//! Set Up, variant B (#3030, S8): a stand built differently from the
//! reference design is taught position by position. After Motors, **My
//! Stand Is Built Differently** starts teaching: the user jogs the stand to
//! each position and saves it, both servos' counts kept for that position.
//! **Finish** puts each servo's seam in the middle of its gap.
//!
//! **Angles.** Teaching starts where the stand stands: that pose is each
//! servo's zero, and its jogs are free (as after Match), so an angle is
//! known through the whole turn and past half of it. Each servo's limits
//! are the span of the angles taught for it, one [`EDGE_SLACK_DEG`] past
//! the farthest each way (so a single angle still gives limits), and the
//! angle it stands at as Finish is pressed. Every taught pose was reached
//! by jogging, so the limits lie inside what the user jogged through, and
//! a test's move between two taught positions stays inside them and never
//! crosses the gap ([`super::super::geometry`]). The limits are kept with
//! every position saved, so teaching closed half way goes on where it
//! stopped next time.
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
/// [`EDGE_SLACK_DEG`] past the farthest each way; or why they leave too
/// little of the turn.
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
            Err(LimitsError::GapTooSmall { .. }) => Err(format!(
                "the {} would turn through {:.0}° between the positions taught, but it must \
                 leave at least {MIN_GAP_DEG:.0}° of its turn unused",
                role_words(role).to_lowercase(),
                high - low
            )),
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
    /// zeros where both servos stand, its limits and any positions taught
    /// before forgotten.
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
            self.from_zero = Some(at);
            self.teaching = true;
            return Ok(());
        }
        self.keep(|kept| {
            for (servo, raw) in [(&mut kept.rotation, rotation), (&mut kept.tilt, tilt)] {
                servo.zero = Some(raw);
                servo.direction.get_or_insert(Direction::Forward);
                servo.limits_deg = None;
            }
            kept.taught.clear();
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

    /// Save Here: keep where both servos stand as position `p`, over any
    /// taught for it before, and the limits that now hold every position
    /// taught. Refused, with nothing kept, when those limits would leave
    /// too little of a servo's turn unused.
    pub fn teach(&mut self, p: Position) -> Result<(), String> {
        let (here, raw) = self.taught_here()?;
        let s = self.teaching()?;
        let mut angles = Self::other_taught(&s, Some(p))?;
        angles.push(here);
        let limits = span(&angles)?;
        let [rotation, tilt] = [Role::Rotation, Role::Tilt].map(|r| raw[Self::slot(r)]);
        self.keep(|kept| {
            kept.teach(p, tilt, rotation);
            kept.keep_limits(&limits);
        })
    }

    /// Whether this stand was taught position by position before: the sheet
    /// then opens with My Stand Is Built Differently chosen.
    pub fn is_taught(&self) -> bool {
        self.kept().is_some_and(|s| !s.taught.is_empty())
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
    /// servo's seam in the middle of its gap (the tilt first). The stand
    /// ends at the middle of its limits. Refused with nothing taught, or
    /// when the limits would leave too little of a turn unused. Gives the
    /// words for each position not taught.
    pub fn finish_taught(&mut self, names: PositionNames) -> Result<Vec<String>, String> {
        let (here, _) = self.taught_here()?;
        let s = self.teaching()?;
        if s.taught.is_empty() {
            return Err("save at least one position first".into());
        }
        let mut angles = Self::other_taught(&s, None)?;
        angles.push(here);
        let limits = span(&angles)?;
        self.keep(|kept| kept.keep_limits(&limits))?;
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
