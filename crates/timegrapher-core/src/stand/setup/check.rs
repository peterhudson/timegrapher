//! Set Up's Check and Limits steps, Copy From Another Stand and the
//! outside-limits check (#3030, S7b); the Motors and Match steps are the
//! parent module's.

use super::*;
use crate::position_names::PositionNames;
use crate::stand::bench::{Target, MAX_UNSET_JOG_DEG};
use crate::stand::geometry::{
    counts_of, Axis, Direction, Limits, LimitsError, Reading, Stand, Unreached, MIN_GAP_DEG, REST,
};
use crate::stand::store::{StandId, StandSettings, StandStore};

/// How far each Check move turns its servo from rest, degrees (#3030, Set
/// Up step 3: "tilt 45° ..., rotation 45° clockwise").
pub const CHECK_DEG: f64 = 45.0;

/// The servos Check moves, in turn: the rotation first, 45° clockwise as
/// you look at the dial; then the tilt, 45° its + way, which at rest turns
/// the dial to face your left (Norm 166 on #3030). Both start from rest,
/// where the drawing shows them, and go back there.
pub const CHECKS: [Role; 2] = [Role::Rotation, Role::Tilt];

/// The pose the drawing shows for the Check move of `role`.
pub fn check_pose(role: Role) -> Pose {
    let rest = rest_pose();
    match role {
        Role::Rotation => Pose {
            rotation_deg: rest.rotation_deg + CHECK_DEG,
            ..rest
        },
        Role::Tilt => Pose {
            tilt_deg: rest.tilt_deg + CHECK_DEG,
            ..rest
        },
    }
}

/// What the user saw a Check move do (#3030, Set Up step 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// "Yes": it went as the drawing shows.
    Yes,
    /// "It Went the Other Way": its direction flips, and the move repeats.
    OtherWay,
    /// "Something Else": back to Motors.
    SomethingElse,
}

/// The farthest a free jog takes a servo from rest, degrees, either way:
/// any limits leave a gap of at least [`MIN_GAP_DEG`], so no end lies
/// farther.
pub const FREE_REACH_DEG: f64 = 360.0 - MIN_GAP_DEG;

/// The most steps one free move takes: a whole turn in the largest steps,
/// and some over for steps that stop short.
const MAX_FREE_STEPS: usize = 64;

// A whole turn fits in the steps.
const _: () = assert!(MAX_FREE_STEPS as f64 * MAX_UNSET_JOG_DEG > 2.0 * 360.0);

/// Limits for both servos, degrees in the stand's frame: low then high.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StandLimits {
    pub rotation: [f64; 2],
    pub tilt: [f64; 2],
}

impl StandLimits {
    pub fn of(&self, role: Role) -> [f64; 2] {
        match role {
            Role::Rotation => self.rotation,
            Role::Tilt => self.tilt,
        }
    }
}

/// What Copy From Another Stand took: the roles, by this stand's bus IDs,
/// and the limits for the Limits step to start from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Copied {
    pub roles: Roles,
    pub limits: StandLimits,
}

/// The words for a role, as the sheet names it.
fn role_words(role: Role) -> &'static str {
    match role {
        Role::Rotation => "Rotation",
        Role::Tilt => "Tilt",
    }
}

/// Degrees as the sheet writes an angle: signed, to a tenth where it has
/// one ("+170°", "−92.5°", "0°").
pub fn angle_words(deg: f64) -> String {
    let tenths = (deg * 10.0).round() / 10.0;
    let body = if tenths.fract() == 0.0 {
        format!("{}", tenths.abs())
    } else {
        format!("{:.1}", tenths.abs())
    };
    match tenths {
        t if t > 0.0 => format!("+{body}°"),
        t if t < 0.0 => format!("−{body}°"),
        _ => format!("{body}°"),
    }
}

/// Why limits typed for `role` can't be kept, in words.
fn limits_words(role: Role, e: LimitsError) -> String {
    let r = role_words(role);
    match e {
        LimitsError::NotFinite => format!("{r}: a limit isn't a number."),
        LimitsError::Empty => format!("{r}: the low limit must be below the high one."),
        LimitsError::GapTooSmall { gap_deg } => format!(
            "{r}: the limits leave {gap_deg:.0}° of the turn. Leave at least {MIN_GAP_DEG:.0}° \
             the stand never enters."
        ),
    }
}

/// The geometry the limits give, with any direction and zero: the reach
/// check depends on the limits alone.
fn limits_stand(limits: &StandLimits) -> Result<Stand, String> {
    let axis = |role: Role| {
        let [low, high] = limits.of(role);
        let l = Limits::new(low, high).map_err(|e| limits_words(role, e))?;
        Axis::new(role, Direction::Forward, 0, l).ok_or_else(|| "no zero".to_string())
    };
    let stand = Stand::new(axis(Role::Rotation)?, axis(Role::Tilt)?);
    stand.ok_or_else(|| "the servos' roles are mixed up".into())
}

/// One position the limits miss, in words: "Rotation needs to reach 12D
/// (180°). Your limits stop at +170°." The limit named is the one nearer
/// the angle, and the angle is given on that side of it.
fn unreached_words(u: &Unreached, names: PositionNames) -> String {
    let (low, high) = (u.limits.low_deg(), u.limits.high_deg());
    let past_high = (u.need_deg - high).rem_euclid(360.0);
    let short_of_low = (low - u.need_deg).rem_euclid(360.0);
    let (stop, need) = if past_high <= short_of_low {
        (high, high + past_high)
    } else {
        (low, low - short_of_low)
    };
    format!(
        "{} needs to reach {} ({}). Your limits stop at {}.",
        role_words(u.role),
        u.position.short_in(names),
        angle_words(need),
        angle_words(stop)
    )
}

/// The reach check (#3030, Limits): the positions of the Positions Test
/// and the Dynamic Poise stops that `limits` miss, each in words; or why
/// the limits can't be kept.
pub fn reach(limits: &StandLimits, names: PositionNames) -> Result<Vec<String>, String> {
    let stand = limits_stand(limits)?;
    Ok((stand.unreached().iter())
        .map(|u| unreached_words(u, names))
        .collect())
}

/// Raw counts as degrees.
fn deg_of_counts(counts: i32) -> f64 {
    f64::from(counts) * 360.0 / counts_of(360.0)
}

impl SetUp {
    /// Refused before Match: Check moves from rest.
    fn since_match(&self) -> Result<(), String> {
        match self.from_zero {
            Some(_) => Ok(()),
            None => Err("match the stand to the drawing first (Match)".into()),
        }
    }

    /// The kept direction of the servo that plays `role`, after Match.
    fn direction(&self, role: Role) -> Result<Direction, String> {
        let s = self.roles_kept()?;
        let servo = match role {
            Role::Rotation => &s.rotation,
            Role::Tilt => &s.tilt,
        };
        servo
            .direction
            .ok_or_else(|| "match the stand to the drawing first (Match)".into())
    }

    fn slot(role: Role) -> usize {
        match role {
            Role::Rotation => 0,
            Role::Tilt => 1,
        }
    }

    /// Both servos' angles from rest after Match, rotation then tilt,
    /// degrees the way the user sees them; `None` before Match.
    pub fn angles(&self) -> Option<[f64; 2]> {
        let counts = self.from_zero?;
        let mut out = [0.0; 2];
        for role in CHECKS {
            let sign = self.direction(role).ok()?.sign();
            out[Self::slot(role)] = deg_of_counts(sign * counts[Self::slot(role)]);
        }
        Some(out)
    }

    /// Turn the servo that plays `role` by `counts` raw counts, in steps a
    /// free jog may take, counting each into `from_zero`.
    fn free_counts(&mut self, role: Role, counts: i32) -> Result<(), String> {
        let s = self.roles_kept()?;
        let id = Roles {
            rotation: s.rotation.bus_id,
            tilt: s.tilt.bus_id,
        }
        .of(role);
        let most = counts_of(MAX_UNSET_JOG_DEG).round() as i32;
        let mut left = counts;
        // A servo can stop a count or two from its goal; the next step
        // takes it on. Bounded, so a servo that keeps missing can't hold
        // the sheet.
        for _ in 0..MAX_FREE_STEPS {
            if left == 0 {
                break;
            }
            let step = left.clamp(-most, most);
            let turned = self.bench.free_step(id, step)?;
            if let Some(z) = &mut self.from_zero {
                z[Self::slot(role)] += turned;
            }
            if turned == 0 {
                break;
            }
            left -= turned;
        }
        Ok(())
    }

    /// A jog after Match (see the module's header): `step_deg` the way the
    /// user sees it, up to [`FREE_REACH_DEG`] from rest. Whether it moved.
    pub(super) fn free_jog(&mut self, role: Role, step_deg: f64) -> Result<bool, String> {
        if !step_deg.is_finite() || step_deg.abs() > MAX_UNSET_JOG_DEG {
            return Err(format!("a jog step is at most {MAX_UNSET_JOG_DEG}°"));
        }
        let sign = self.direction(role)?.sign();
        let at = self.from_zero.map_or(0, |z| z[Self::slot(role)]);
        let reach = counts_of(FREE_REACH_DEG).round() as i32;
        let goal = (at + sign * counts_of(step_deg).round() as i32).clamp(-reach, reach);
        if goal == at {
            return Ok(false);
        }
        self.free_counts(role, goal - at)?;
        Ok(true)
    }

    /// Check: turn the servo that plays `role` [`CHECK_DEG`] from rest,
    /// the + way as its direction says, and leave it there for the user
    /// to compare with the drawing ([`check_pose`]).
    pub fn check(&mut self, role: Role) -> Result<(), String> {
        self.since_match()?;
        self.direction(role)?;
        self.back(role)?;
        self.free_jog_by(role, CHECK_DEG)
    }

    /// A free jog of `deg` that may be larger than one step.
    fn free_jog_by(&mut self, role: Role, deg: f64) -> Result<(), String> {
        let sign = self.direction(role)?.sign();
        self.free_counts(role, sign * counts_of(deg).round() as i32)
    }

    /// Turn the servo that plays `role` back to rest, its zero.
    fn back(&mut self, role: Role) -> Result<(), String> {
        let at = self.from_zero.map_or(0, |z| z[Self::slot(role)]);
        self.free_counts(role, -at)
    }

    /// What the user saw the Check move of `role` do. The servo goes back
    /// to rest whatever it was; It Went the Other Way flips its direction
    /// (the sheet then repeats the move).
    pub fn seen(&mut self, role: Role, seen: Seen) -> Result<(), String> {
        self.since_match()?;
        self.back(role)?;
        if seen != Seen::OtherWay {
            return Ok(());
        }
        let id = self.id.clone();
        StandStore::update_at(&self.store, |st| {
            let kept = (st.stands.iter_mut())
                .find(|k| k.id() == id)
                .ok_or("the stand's settings went away")?;
            let servo = match role {
                Role::Rotation => &mut kept.rotation,
                Role::Tilt => &mut kept.tilt,
            };
            servo.direction = servo.direction.map(Direction::flipped);
            Ok(())
        })?;
        self.bench.reload(&self.store);
        Ok(())
    }

    /// The limits kept for this stand, if it has both.
    pub fn kept_limits(&self) -> Option<StandLimits> {
        let s = self.kept()?;
        Some(StandLimits {
            rotation: s.rotation.limits_deg?,
            tilt: s.tilt.limits_deg?,
        })
    }

    /// Finish: keep `limits`, put each servo's seam in the middle of its
    /// gap, and bring the stand back to rest. Refused, with nothing kept,
    /// when the limits can't be kept or a servo now lies outside them.
    /// Gives the reach check's words for what the limits miss.
    pub fn finish(
        &mut self,
        limits: StandLimits,
        names: PositionNames,
    ) -> Result<Vec<String>, String> {
        let missed = reach(&limits, names)?;
        let s = self.roles_kept()?;
        for role in CHECKS {
            let servo = match role {
                Role::Rotation => &s.rotation,
                Role::Tilt => &s.tilt,
            };
            let mut with = servo.clone();
            with.limits_deg = Some(limits.of(role));
            let axis = with
                .axis(role)
                .ok_or("match the stand to the drawing first (Match)")?;
            let raw = self.bench.raw(servo.bus_id)?;
            if let Reading::Outside { .. } = axis.reading(raw) {
                return Err(format!(
                    "the {} servo is outside these limits now: jog it back between them",
                    role_words(role).to_lowercase()
                ));
            }
        }
        let id = self.id.clone();
        StandStore::update_at(&self.store, |st| {
            let kept = (st.stands.iter_mut())
                .find(|k| k.id() == id)
                .ok_or("the stand's settings went away")?;
            kept.rotation.limits_deg = Some(limits.rotation);
            kept.tilt.limits_deg = Some(limits.tilt);
            Ok(())
        })?;
        self.bench.reload(&self.store);
        self.from_zero = None;
        // The tilt first, then level, so the rotation turns with the tilt
        // at 0 (the move order of a test's turn).
        let level = Target::Angles {
            tilt_deg: Some(0.0),
            rotation_deg: None,
        };
        self.bench.centre(s.tilt.bus_id)?;
        self.bench.move_to(level, Some(s.tilt.bus_id))?;
        self.bench.centre(s.rotation.bus_id)?;
        self.bench
            .move_to(Target::Position(REST.code()), Some(s.rotation.bus_id))?;
        Ok(missed)
    }

    /// The other stands kept on this computer that are set up: Copy From
    /// Another Stand offers these.
    pub fn copies(&self) -> Vec<StandId> {
        let Ok(st) = StandStore::load_from(&self.store) else {
            return Vec::new();
        };
        (st.stands.iter())
            .filter(|s| s.id() != self.id && s.stand().is_some())
            .map(StandSettings::id)
            .collect()
    }

    /// Copy From Another Stand: keep `from`'s roles and directions for
    /// this stand's servos, its lower bus ID's for this lower one. The
    /// zeros aren't copied (Match runs), nor are the limits kept (they are
    /// given for the Limits step, after Check).
    pub fn copy_from(&mut self, from: &StandId) -> Result<Copied, String> {
        let st = StandStore::load_from(&self.store)?;
        let other = (st.get(from).filter(|s| s.stand().is_some()))
            .ok_or("that stand isn't set up")?
            .clone();
        let ours = |theirs: u8| {
            let k = from.bus_ids.iter().position(|b| *b == theirs).unwrap_or(0);
            self.id.bus_ids[k]
        };
        let roles = Roles {
            rotation: ours(other.rotation.bus_id),
            tilt: ours(other.tilt.bus_id),
        };
        self.keep_roles(roles)?;
        let id = self.id.clone();
        StandStore::update_at(&self.store, |st| {
            let kept = (st.stands.iter_mut())
                .find(|k| k.id() == id)
                .ok_or("the stand's settings went away")?;
            kept.rotation.direction = other.rotation.direction;
            kept.tilt.direction = other.tilt.direction;
            Ok(())
        })?;
        self.bench.reload(&self.store);
        let limits = StandLimits {
            rotation: other.rotation.limits_deg.ok_or("no rotation limits")?,
            tilt: other.tilt.limits_deg.ok_or("no tilt limits")?,
        };
        Ok(Copied { roles, limits })
    }

    /// Whether the stand, set up before, now lies outside its limits:
    /// both servos are read, and a reading in the gap gives the words that
    /// ask the user to jog it back (#3030, After power-off or a hand move).
    /// `name` is the stand's name.
    pub fn outside(&mut self, name: &str) -> Result<Option<String>, String> {
        let Some(s) = self.kept() else {
            return Ok(None);
        };
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            let Some(axis) = servo.axis(role) else {
                continue;
            };
            let raw = self.bench.raw(servo.bus_id)?;
            if let Reading::Outside { .. } = axis.reading(raw) {
                return Ok(Some(format!(
                    "{name} is outside its limits, probably turned by hand while off. Jog it \
                     back between them."
                )));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
