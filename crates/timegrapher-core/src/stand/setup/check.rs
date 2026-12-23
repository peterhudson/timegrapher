//! Set Up's Try It step and Finish, copying a twin stand and the
//! outside-limits check (#3030, #3219); Which Motor and Match are the
//! parent module's.

use super::*;
use crate::position_names::{hour_at_top_in, PositionNames};
use crate::session::Position;
use crate::stand::bench::{back_toward_high, Target, MAX_UNSET_JOG_DEG};
use crate::stand::geometry::{
    counts_of, Axis, Direction, Limits, LimitsError, Reading, Stand, Unreached, DEG_PER_TURN,
    MIN_GAP_DEG, REST,
};
use crate::stand::store::{StandId, StandSettings, StandStore};

/// How far Try It turns the stand and then tilts it, degrees (Hugh 189
/// on #3219): clockwise to 4:30 down, then the clamp toward you, both
/// well inside the reference limits.
pub const TRY_DEG: f64 = 45.0;

/// The jog buttons' names: for the rotation then the tilt, its − way then its + way, in the words of
/// docs/reference/stand-vocabulary.md (section 3): the rotation
/// anticlockwise or clockwise as seen from the front, the tilt's clamp
/// away from you or toward you.
pub const JOG_NAMES: [[&str; 2]; 2] = [
    [ANTICLOCKWISE, CLOCKWISE],
    [CLAMP_AWAY_FROM_YOU, CLAMP_TOWARD_YOU],
];

/// The jog buttons' names on a stand built differently (variant B, S8):
/// each servo's − way then its + way, by the sign of the angle Teach's
/// rows show, since no one has checked which way a servo turns the watch
/// there (Hugh 154 on #3073).
pub const TEACH_JOG_NAMES: [[&str; 2]; 2] = [[MINUS, PLUS], [MINUS, PLUS]];

/// A − way's button on a stand built differently.
pub const MINUS: &str = "−";
/// A + way's button on a stand built differently.
pub const PLUS: &str = "+";

/// The jog buttons' names for a stand: [`TEACH_JOG_NAMES`] for one taught
/// position by position, else [`JOG_NAMES`].
pub fn jog_names(taught: bool) -> [[&'static str; 2]; 2] {
    match taught {
        true => TEACH_JOG_NAMES,
        false => JOG_NAMES,
    }
}

/// The rotation's − way's button.
pub const ANTICLOCKWISE: &str = "Anticlockwise";
/// The rotation's + way's button.
pub const CLOCKWISE: &str = "Clockwise";
/// The tilt's − way's button: the clamp goes away from you.
pub const CLAMP_AWAY_FROM_YOU: &str = "Clamp Away From You";
/// The tilt's + way's button: the clamp comes toward you.
pub const CLAMP_TOWARD_YOU: &str = "Clamp Toward You";

/// The name of the pose where both angles are 0, as the user names
/// positions: 6 Down in Hour Down names, 12H in Hour Up.
pub fn rest_name(names: PositionNames) -> String {
    REST.short_in(names)
}

/// The rest pose named in full in `names`, as Set Up's words say it: "6
/// Down" (Hugh 193 on #3234: never "rest").
pub fn rest_words(names: PositionNames) -> String {
    REST.words_in(names)
}

/// How many moves Try It makes: out, tilted, and back.
pub const TRY_MOVES: usize = 3;

/// Try It's poses in turn (Hugh 189 on #3219): the rotation
/// [`TRY_DEG`] clockwise from 6 Down, to 4:30 down; then the tilt [`TRY_DEG`]
/// its + way, the clamp toward you; then back to 6 Down. The drawing shows
/// each as the stand reaches it.
pub fn try_poses() -> [Pose; TRY_MOVES] {
    let rest = rest_pose();
    let turned = rest.swung(Role::Rotation, TRY_DEG);
    [turned, turned.swung(Role::Tilt, TRY_DEG), rest]
}

/// Where Try It turns the stand first, positions named in `names`: "4:30
/// Down" in Hour Down names, as "6 Down" is said on the same screen
/// (Hugh 193 on #3234).
pub fn try_turn_name(names: PositionNames) -> String {
    // Turned clockwise by r, the dial's hour −r is at the top.
    let top = (-try_poses()[0].rotation_deg).rem_euclid(DEG_PER_TURN);
    Position::UPRIGHT
        .into_iter()
        .find(|p| p.top_deg() == Some(top))
        .map_or_else(|| hour_at_top_in(top, names), |p| p.words_in(names))
}

/// The caption while Try It moves to its pose `n` of [`try_poses`],
/// positions named in `names`: "Turning to 4:30 Down…".
pub fn try_words(n: usize, names: PositionNames) -> String {
    match n {
        0 => crate::stand::turning_to(&try_turn_name(names)),
        1 => "Tilting the clamp toward you…".into(),
        _ => format!("Coming back to {}…", rest_words(names)),
    }
}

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
    /// The reference stand's limits (plan #3198, step 1): the rotation
    /// −163.75° to +186.25°, its seam at +191.25° between two poise stops,
    /// and the tilt −95° to +95°, 5° past dial up and dial down (#3209).
    pub const REFERENCE: StandLimits = StandLimits {
        rotation: crate::stand::geometry::ROTATION_LIMITS_DEG,
        tilt: crate::stand::geometry::TILT_LIMITS_DEG,
    };

    pub fn of(&self, role: Role) -> [f64; 2] {
        match role {
            Role::Rotation => self.rotation,
            Role::Tilt => self.tilt,
        }
    }
}

/// The words for a role, as the sheet names it.
pub(super) fn role_words(role: Role) -> &'static str {
    match role {
        Role::Rotation => "Rotation",
        Role::Tilt => "Tilt",
    }
}

/// The button that goes back from a jog of `step_deg` on the servo
/// playing `role`: the other one of its pair.
fn back_button(role: Role, step_deg: f64, taught: bool) -> &'static str {
    let row = jog_names(taught)[usize::from(role == Role::Tilt)];
    row[usize::from(step_deg < 0.0)]
}

/// Why a Set Up jog of `step_deg` on the servo playing `role` goes no
/// further: its way passes the encoder's seam (Hugh 190 on #3221).
pub(super) fn seam_stop_words(role: Role, step_deg: f64, taught: bool) -> String {
    format!(
        "The {} goes no further this way: past here the stand can't tell its angle. Press {} \
         to go back.",
        role_words(role).to_lowercase(),
        back_button(role, step_deg, taught)
    )
}

/// Why a tilt jog of `step_deg` after Match goes no further: it is at
/// its reference limit (Hugh 190 on #3221).
pub(super) fn tilt_stop_words(step_deg: f64) -> String {
    let [low, high] = StandLimits::REFERENCE.tilt;
    let edge = if step_deg > 0.0 { high } else { low };
    format!(
        "The tilt goes no further this way: {} is as far as it tilts. Press {} to go back.",
        angle_words(edge),
        back_button(Role::Tilt, step_deg, false)
    )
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

/// Why limits typed for `role`, or read for it from the stands' settings,
/// can't be kept, in words. The gap is rounded down to a tenth, so one
/// just short of the least never reads as enough (#3108).
pub(crate) fn limits_words(role: Role, e: LimitsError) -> String {
    match e {
        LimitsError::NotFinite => "a limit isn't a number.".into(),
        LimitsError::Empty => {
            let [low, high] = role.limit_names();
            format!("the {low} limit must be a smaller angle than the {high} one.")
        }
        LimitsError::GapTooSmall { gap_deg } => {
            let tenths = |deg: f64| angle_words(deg).trim_start_matches('+').to_string();
            let have = match gap_deg < 0.0 {
                true => format!(
                    "the limits span {}, more than a full turn",
                    tenths(DEG_PER_TURN - gap_deg)
                ),
                false => format!(
                    "the limits leave {} of the turn",
                    tenths((gap_deg * 10.0 + 1e-6).floor() / 10.0)
                ),
            };
            format!("{have}. Leave at least {MIN_GAP_DEG:.0}° the stand never enters.")
        }
    }
}

/// The geometry the limits give, with any direction and zero: the reach
/// check depends on the limits alone.
fn limits_stand(limits: &StandLimits) -> Result<Stand, String> {
    let axis = |role: Role| {
        let [low, high] = limits.of(role);
        let l = Limits::new(low, high)
            .map_err(|e| format!("{}: {}", role_words(role), limits_words(role, e)))?;
        Axis::new(role, Direction::Forward, 0, l).ok_or_else(|| "no zero".to_string())
    };
    let stand = Stand::new(axis(Role::Rotation)?, axis(Role::Tilt)?);
    stand.ok_or_else(|| "the servos' roles are mixed up".into())
}

/// One position the limits miss, in words: "Rotation needs to reach 12 Down
/// (180°). Your limits stop at +170°." The limit named is the one nearer
/// the angle, and the angle is given on that side of it.
fn unreached_words(u: &Unreached, names: PositionNames) -> String {
    let (stop, need) = u.limits.nearer(u.need_deg);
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
    // Finish ends at 6 Down, so limits that leave it out are refused before
    // anything is kept (Walter 187).
    for role in ROLES {
        let [low, high] = limits.of(role);
        if ![-360.0, 0.0, 360.0]
            .iter()
            .any(|r| (low..=high).contains(r))
        {
            return Err(format!(
                "{}: the limits must include {} (0°).",
                role_words(role),
                rest_name(names)
            ));
        }
    }
    Ok((stand.unreached().iter())
        .map(|u| unreached_words(u, names))
        .collect())
}

/// The button that brings a servo, set up as `axis` and reading `raw`,
/// back between its limits, if it stands outside them: back toward the
/// low limit is the + way, toward the high one the − way
/// ([`back_toward_high`] picks which). Gives whether that is the + way,
/// and its button's name in `names`.
fn way_back(axis: &Axis, raw: u16, names: [[&'static str; 2]; 2]) -> Option<(bool, &'static str)> {
    let Reading::Outside {
        past_high_deg,
        short_of_low_deg,
    } = axis.reading(raw)
    else {
        return None;
    };
    let high = back_toward_high(axis, raw, past_high_deg, short_of_low_deg);
    let k = ROLES.iter().position(|r| *r == axis.role()).unwrap_or(0);
    Some((!high, names[k][usize::from(!high)]))
}

/// Whether a jog of `step_deg` on a servo set up as `axis` and reading
/// `raw` is refused, and why: from outside its limits only the way back
/// [`way_back`] names is taken, never on into the gap (Walter 187). The
/// buttons are named from `names`.
pub(super) fn jog_from_gap(
    axis: &Axis,
    raw: u16,
    step_deg: f64,
    names: [[&'static str; 2]; 2],
) -> Result<(), String> {
    let Some((plus, button)) = way_back(axis, raw, names) else {
        return Ok(());
    };
    match (step_deg > 0.0) == plus {
        true => Ok(()),
        false => Err(format!(
            "that way takes the {} further from its limits: press {button} to bring it back \
             between them",
            role_words(axis.role()).to_lowercase()
        )),
    }
}

/// Raw counts as degrees.
pub(super) fn deg_of_counts(counts: i32) -> f64 {
    f64::from(counts) * 360.0 / counts_of(360.0)
}

impl SetUp {
    /// Refused before Match: Try It moves from 6 Down.
    fn since_match(&mut self) -> Result<(), String> {
        self.counts_now().map(|_| ())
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

    pub(super) fn slot(role: Role) -> usize {
        match role {
            Role::Rotation => 0,
            Role::Tilt => 1,
        }
    }

    /// Both servos' angles from 6 Down after Match, rotation then tilt,
    /// degrees the way the user sees them, each from one reading: the seam
    /// bounds every free jog, so a reading has one angle. `None` before
    /// Match.
    pub fn angles(&mut self) -> Option<[f64; 2]> {
        let [r, t] = self.counts_now().ok()?;
        let s = self.roles_kept().ok()?;
        Some([s.rotation.angle_of(r)?, s.tilt.angle_of(t)?])
    }

    /// Turn the servo that plays `role` by `counts` raw counts, in steps a
    /// free jog may take. Where it is comes from a reading after each step,
    /// not from what each step was asked (Norm 173). A step whose way
    /// passes the seam is refused ([`Bench::free_step`]).
    fn free_counts(&mut self, role: Role, counts: i32) -> Result<(), String> {
        self.free_counts_seen(role, counts, &AtomicBool::new(false), &mut |_| {})
    }

    /// [`SetUp::free_counts`], calling `seen` after each step, so Try It's
    /// drawing moves with the stand.
    fn free_counts_seen(
        &mut self,
        role: Role,
        counts: i32,
        stop: &AtomicBool,
        seen: &mut dyn FnMut(&mut SetUp),
    ) -> Result<(), String> {
        let id = self.bus_id(role)?;
        let goal = self.read_from_zero(role)? + counts;
        let most = counts_of(MAX_UNSET_JOG_DEG).round() as i32;
        // A servo can stop a count or two from its goal, or settle once
        // its torque goes off; the next step takes it on. Bounded, so a
        // servo that keeps missing can't hold the sheet.
        for _ in 0..MAX_FREE_STEPS {
            let at = self.read_from_zero(role)?;
            let left = goal - at;
            if left == 0 || stop.load(Ordering::Relaxed) {
                break;
            }
            self.bench.free_step(id, left.clamp(-most, most))?;
            seen(self);
            if self.read_from_zero(role)? == at {
                break;
            }
        }
        Ok(())
    }

    /// The bus ID of the servo that plays `role`.
    pub(super) fn bus_id(&self, role: Role) -> Result<u8, String> {
        let s = self.roles_kept()?;
        Ok(Roles {
            rotation: s.rotation.bus_id,
            tilt: s.tilt.bus_id,
        }
        .of(role))
    }

    /// Turn the servo that plays `role` back to 6 Down, its zero.
    pub(super) fn back(&mut self, role: Role) -> Result<(), String> {
        let at = self.read_from_zero(role)?;
        self.free_counts(role, -at)
    }

    /// Read the servo that plays `role`, and give its counts from
    /// its zero ([`ServoSettings::counts_from_zero`]): refused before Match.
    pub(super) fn read_from_zero(&mut self, role: Role) -> Result<i32, String> {
        if !self.matched {
            return Err("match the stand to the drawing first (Match)".into());
        }
        let s = self.roles_kept()?;
        let servo = match role {
            Role::Rotation => &s.rotation,
            Role::Tilt => &s.tilt,
        };
        let raw = self.bench.raw(servo.bus_id)?;
        (servo.counts_from_zero(raw))
            .ok_or_else(|| "match the stand to the drawing first (Match)".into())
    }

    /// A jog after Match (see the module's header): `step_deg` the way the
    /// user sees it, refused where its way passes the seam. On the
    /// reference design the tilt also stops at ±95°, its reference limits,
    /// as [`Axis::jog`] does: never further out, and from outside them only
    /// back toward them (Norm 216 on #3198). Whether it moved.
    pub(super) fn free_jog(&mut self, role: Role, step_deg: f64) -> Result<bool, String> {
        if !step_deg.is_finite() || step_deg.abs() > MAX_UNSET_JOG_DEG {
            return Err(format!("a jog step is at most {MAX_UNSET_JOG_DEG}°"));
        }
        let sign = self.direction(role)?.sign();
        let mut counts = sign * counts_of(step_deg).round() as i32;
        if role == Role::Tilt && !self.teaching {
            let [low, high] = StandLimits::REFERENCE
                .tilt
                .map(|d| counts_of(d).round() as i32);
            let at = sign * self.read_from_zero(role)?;
            let to = (at + sign * counts).clamp(low.min(at), high.max(at));
            if to == at && counts != 0 {
                return Err(tilt_stop_words(step_deg));
            }
            counts = sign * (to - at);
        }
        if counts == 0 {
            return Ok(false);
        }
        let present = self.bench.raw(self.bus_id(role)?)?;
        if crate::stand::geometry::raw_move(present, counts).crosses_seam {
            return Err(seam_stop_words(role, step_deg, self.teaching));
        }
        self.free_counts(role, counts)?;
        Ok(true)
    }

    /// Try It: move the stand to `pose` from wherever it is after Match,
    /// in free steps. Back to 6 Down the tilt goes first, so the rotation
    /// turns level; out, the rotation first, as a test's turn does.
    #[cfg(test)]
    pub(crate) fn go_to(&mut self, pose: Pose) -> Result<(), String> {
        self.go_to_seen(pose, &AtomicBool::new(false), |_| {})
    }

    /// [`SetUp::go_to`], calling `seen` after each step, so the drawing
    /// follows the stand (Hugh 189 on #3219).
    /// Set `stop` and it stops after the step it is making (Escape or
    /// Close, Vernon 329 on #3234).
    pub fn go_to_seen(
        &mut self,
        pose: Pose,
        stop: &AtomicBool,
        mut seen: impl FnMut(&mut SetUp),
    ) -> Result<(), String> {
        self.since_match()?;
        self.at_drawing = false;
        let order = match pose.tilt_deg == 0.0 {
            true => [Role::Tilt, Role::Rotation],
            false => [Role::Rotation, Role::Tilt],
        };
        for role in order {
            let to = match role {
                Role::Rotation => pose.rotation_deg,
                Role::Tilt => pose.tilt_deg,
            };
            let sign = self.direction(role)?.sign();
            let at = self.read_from_zero(role)?;
            let counts = sign * counts_of(to).round() as i32 - at;
            self.free_counts_seen(role, counts, stop, &mut seen)?;
        }
        Ok(())
    }

    /// The limits kept for this stand, if it has both.
    #[cfg(test)]
    pub(crate) fn kept_limits(&self) -> Option<StandLimits> {
        let s = self.kept()?;
        Some(StandLimits {
            rotation: s.rotation.limits_deg?,
            tilt: s.tilt.limits_deg?,
        })
    }

    /// Finish: keep `limits`, put each servo's seam in the middle of its
    /// gap, and bring the stand back to 6 Down. Refused, with nothing kept,
    /// when the limits can't be kept or a servo now lies outside them.
    /// Gives the reach check's words for what the limits miss.
    pub fn finish(
        &mut self,
        limits: StandLimits,
        names: PositionNames,
    ) -> Result<Vec<String>, String> {
        let missed = reach(&limits, names)?;
        let s = self.roles_kept()?;
        for role in ROLES {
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
            if matches!(axis.reading(raw), Reading::Outside { .. }) {
                return Err(format!(
                    "the {} servo is outside these limits now. Press Set Here again, or jog it \
                     back between them",
                    role_words(role).to_lowercase()
                ));
            }
        }
        self.keep(|kept| kept.keep_limits(&limits))?;
        self.matched = false;
        // The tilt first, then level, so the rotation turns with the tilt
        // at 0 (the move order of a test's turn).
        let level = Target::Angles {
            tilt_deg: Some(0.0),
            rotation_deg: None,
        };
        let rest = Target::Position(REST.code());
        for (id, to) in [(s.tilt.bus_id, level), (s.rotation.bus_id, rest)] {
            let moved = (self.bench.centre(id)).and_then(|()| self.bench.move_to(to, Some(id)));
            // Stopped or failed: the app has lost track of the stand, as
            // of any turn.
            if let Err(e) = moved {
                crate::stand::turn::forget(&self.id);
                return Err(e);
            }
        }
        Ok(missed)
    }

    /// The other stands kept on this computer that are set up, for
    /// [`SetUp::twin`].
    fn copies(&self) -> Vec<StandId> {
        let Ok(st) = StandStore::load_from(&self.store) else {
            return Vec::new();
        };
        (st.stands.iter())
            .filter(|s| s.id() != self.id && s.stand().is_some())
            .map(StandSettings::id)
            .collect()
    }

    /// The stand set up already on the same bus IDs as this one, if any:
    /// Which Motor copies its motors at once (Hugh 189 on #3219). None
    /// once this stand has Which Motor's answers of its own: a copy would
    /// write over them and its limits (#3445).
    pub fn twin(&self) -> Option<StandId> {
        let answered = |s: &ServoSettings| s.direction.is_some();
        if (self.kept()).is_some_and(|s| answered(&s.rotation) || answered(&s.tilt)) {
            return None;
        }
        (self.copies().into_iter()).find(|c| c.bus_ids == self.id.bus_ids)
    }

    /// Copy a twin: keep `from`'s roles and directions for
    /// this stand's servos, its lower bus ID's for this lower one. The
    /// zeros aren't copied (Match runs), nor are the limits (Finish keeps
    /// the reference limits). Gives the roles, by this stand's bus IDs.
    pub fn copy_from(&mut self, from: &StandId) -> Result<Roles, String> {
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
        self.bench.write_store(&self.store, |st| {
            let kept = (st.stands.iter_mut())
                .find(|k| k.id() == id)
                .ok_or("the stand's settings went away")?;
            kept.rotation.set_direction(other.rotation.direction);
            kept.tilt.set_direction(other.tilt.direction);
            Ok(())
        })?;
        Ok(roles)
    }

    /// Whether the stand, set up before, now lies outside its limits:
    /// both servos are read, and a reading in the gap gives the words that
    /// ask the user to jog it back (#3030, After power-off or a hand move).
    /// `name` is the stand's name. A stand taught position by position
    /// names its buttons as Teach does ([`jog_names`]).
    pub fn outside(&mut self, name: &str) -> Result<Option<String>, String> {
        let Some(s) = self.kept() else {
            return Ok(None);
        };
        let names = jog_names(s.taught_way());
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            let Some(axis) = servo.axis(role) else {
                continue;
            };
            let raw = self.bench.raw(servo.bus_id)?;
            if let Some((_, button)) = way_back(&axis, raw, names) {
                return Ok(Some(format!(
                    "{name} is outside its limits. Press \
                     {button} to bring the {} back between them.",
                    role_words(role).to_lowercase()
                )));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
