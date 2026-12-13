//! Set Up's Check and Limits steps, Copy From Another Stand and the
//! outside-limits check (#3030, S7b); the Motors and Match steps are the
//! parent module's.

use super::*;
use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stand::bench::{back_toward_high, Target, MAX_UNSET_JOG_DEG};
use crate::stand::geometry::Angles;
use crate::stand::geometry::{
    counts_of, Axis, Direction, Limits, LimitsError, Reading, Stand, Unreached, EDGE_SLACK_DEG,
    MIN_GAP_DEG, REST,
};
use crate::stand::store::{StandId, StandSettings, StandStore};
use crate::stand::turn::{TurnError, READBACK_DEG};
use crate::stand::wind::{wind_words, REACH_MARGIN_DEG};
use crate::stop::Stop;

/// How far each Check move turns its servo from 6D, degrees (#3030, Set
/// Up step 3: "tilt 45° ..., rotation 45° clockwise").
pub const CHECK_DEG: f64 = 45.0;

/// The jog buttons' names, as the sheet shows them: for each servo of
/// [`CHECKS`], its − way then its + way, in the words of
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
/// positions: 6D in Hour Down names, 12H in Hour Up.
pub fn rest_name(names: PositionNames) -> String {
    REST.short_in(names)
}

/// The same pose in words, as the CLI and agents write it: "6 down" in
/// Hour Down names, never its code (#3137, Hugh 180 on #3143).
pub fn rest_words(names: PositionNames) -> String {
    REST.words_in(names).to_lowercase()
}

/// The servos Check moves, in turn: the rotation first, 45° clockwise as
/// seen from the front; then the tilt, 45° its + way, the clamp toward
/// you, which at 6D turns the dial to face your left (Norm 166 on #3030).
/// Both start from 6D, where the drawing shows them, and go back there.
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

/// The farthest a free jog takes the tilt from 6D, degrees, either way:
/// any limits leave a gap of at least [`MIN_GAP_DEG`], so no end lies
/// farther. The rotation's free jog stops inside its recorded reach
/// instead ([`SetUp::free_reach`]).
pub const TILT_FREE_DEG: f64 = 360.0 - MIN_GAP_DEG;

/// The farthest a free jog takes the rotation from 6D before its reach is
/// recorded, degrees, either way: Check's move and one jog step (Norm 192
/// on #3099).
pub const UNREACHED_FREE_DEG: f64 = CHECK_DEG + LARGEST_STEP_DEG;

/// The farthest a rotation jog goes from 6 down on the Reach step, degrees,
/// either way, on a side whose reach isn't recorded in the sheet yet: as
/// far as any limits could ever lie (a gap of [`MIN_GAP_DEG`] left), so a
/// stand whose tilt cable reaches further keeps this as its reach, never
/// more than the true reach. The jog goes at Slow only (#3099; owner, 11
/// Dec: the servos move only under power, from the jogs, never by hand).
/// Ruled by Norm 201 on #3099 (issuecomment-7635547912): out to 350°.
pub(crate) const REACH_JOG_MAX_DEG: f64 = 360.0 - MIN_GAP_DEG;

// Short of a whole turn, so the Reach step never winds the tilt cable a
// full turn.
const _: () = assert!(REACH_JOG_MAX_DEG < 360.0);

/// The largest jog step, degrees.
const LARGEST_STEP_DEG: f64 = JOG_STEPS_DEG[JOG_STEPS_DEG.len() - 1];

const _: () = {
    let mut i = 0;
    while i < JOG_STEPS_DEG.len() {
        assert!(JOG_STEPS_DEG[i] <= LARGEST_STEP_DEG);
        i += 1;
    }
};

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
pub(super) fn role_words(role: Role) -> &'static str {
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

/// The held state read back as a line (Hugh 177 on #3135): "Read:
/// rotation +340° (0 full turns), tilt 0°." and, where both angles name a
/// position within [`READBACK_DEG`] (the rotation give or take whole
/// turns), " That is 6 Down." in `names`. `angles` are rotation then tilt,
/// degrees from 6 down with their full turns.
pub fn read_back_words(angles: [f64; 2], names: PositionNames) -> String {
    // Rounded first, to the degree, as the question and its answers are
    // (Norm 195, Hugh 178 on #3145): one angle reads the same in each.
    let [rotation, tilt] = angles.map(f64::round);
    let turns = (rotation.abs().round() / 360.0).floor();
    let s = if turns == 1.0 { "" } else { "s" };
    let read = format!(
        "Read: rotation {} ({turns} full turn{s}), tilt {}.",
        angle_words(rotation),
        angle_words(tilt)
    );
    match named_pose(angles) {
        Some(p) => format!("{read} That is {}.", p.words_in(names)),
        None => read,
    }
}

/// The position whose angles are `angles` within [`READBACK_DEG`], each
/// give or take whole turns; None between positions.
fn named_pose(angles: [f64; 2]) -> Option<Position> {
    let near = |a: f64, b: f64| (a - b + 180.0).rem_euclid(360.0) - 180.0;
    let fits = |w: &crate::stand::geometry::Angles| {
        near(angles[0], w.rotation_deg).abs() <= READBACK_DEG
            && near(angles[1], w.tilt_deg).abs() <= READBACK_DEG
    };
    (Position::UPRIGHT.into_iter())
        .chain([Position::CH, Position::CB])
        .find(|p| ways(*p).iter().any(fits))
}

/// Why limits typed for `role` can't be kept, in words.
fn limits_words(role: Role, e: LimitsError) -> String {
    let r = role_words(role);
    match e {
        LimitsError::NotFinite => format!("{r}: a limit isn't a number."),
        LimitsError::Empty => {
            let [low, high] = role.limit_names();
            format!("{r}: the {low} limit must be a smaller angle than the {high} one.")
        }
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
    // Finish ends at 6D, so limits that leave it out are refused before
    // anything is kept (Walter 187).
    for role in CHECKS {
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
    let mut lines: Vec<String> = (stand.unreached().iter())
        .map(|u| unreached_words(u, names))
        .collect();
    lines.extend(range_lines(&stand, names));
    Ok(lines)
}

/// Why a test whose order is `stops` can't start on a stand set up with
/// `limits` ([`crate::stand::turn::Turner::order_refusal`]'s check, on
/// limits not yet kept). None when it can, or when the limits can't be
/// kept.
pub fn order_refusal(limits: &StandLimits, stops: &[Stop], names: PositionNames) -> Option<String> {
    let stand = limits_stand(limits).ok()?;
    crate::stand::turn::order_words(&stand, stops, names)
}

/// The rotation limits that hold every built-in test's stops in the
/// operating range, degrees (Norm 200 on #3144, 7676648348).
pub(crate) const HOLDS_EVERY_TEST_DEG: [f64; 2] = [-135.0, 210.0];

/// The built-in tests a Set Up line names, each with its stops: the
/// Positions Test's six, and the 8, 12 and 16 stop Dynamic Poise.
fn built_in_tests() -> Vec<(Option<u8>, Vec<crate::stop::Stop>)> {
    let mut out = vec![(None, Position::ALL.iter().map(|&p| p.into()).collect())];
    for n in crate::plan::POISE_STOPS {
        out.push((
            Some(n),
            crate::stop::Stop::poise(n.into()).unwrap_or_default(),
        ));
    }
    out
}

/// The tests in a Set Up line: "Positions Test", "Dynamic Poise, 8 and
/// 16 stops", or both, joined by "; ".
fn tests_words(tests: &[Option<u8>]) -> String {
    let mut parts = Vec::new();
    if tests.contains(&None) {
        parts.push("Positions Test".to_string());
    }
    let counts: Vec<String> = tests.iter().flatten().map(|n| n.to_string()).collect();
    if let Some((last, rest)) = counts.split_last() {
        let list = match rest.is_empty() {
            true => last.clone(),
            false => format!("{} and {last}", rest.join(", ")),
        };
        parts.push(format!("Dynamic Poise, {list} stops"));
    }
    parts.join("; ")
}

/// A stop off the range: where the limits place it, the place that
/// would hold it, and the built-in tests that use it.
type OffStop = (Stop, Angles, Option<Angles>, Vec<Option<u8>>);

/// Set Up's lines for the stops of the built-in tests that `stand`'s
/// limits place off the operating range, one per stop with every test
/// that uses it, after a line naming the limits that hold them all
/// (Norm 200 on #3144, 7676648348 item 2; Hugh 172's words, (a)). The
/// limits are kept: a test that needs such a stop is greyed at Start.
fn range_lines(stand: &Stand, names: PositionNames) -> Vec<String> {
    use crate::stand::range::deg_words;
    let mut off: Vec<OffStop> = Vec::new();
    for (test, stops) in built_in_tests() {
        for stop in stops {
            let Err(TurnError::StopOff { placed, hold, .. }) =
                crate::stand::range::stop_ok(stand, &stop)
            else {
                continue;
            };
            match off.iter_mut().find(|o| o.0 == stop) {
                Some(o) => o.3.push(test),
                None => off.push((stop, placed, hold, vec![test])),
            }
        }
    }
    if off.is_empty() {
        return Vec::new();
    }
    let [low, high] = HOLDS_EVERY_TEST_DEG;
    let mut lines = vec![format!(
        "Rotation limits from {} to {} hold every built-in test.",
        deg_words(low),
        deg_words(high)
    )];
    for (stop, placed, hold, tests) in off {
        let (who, at) = (
            format!("{} ({})", stop.words_in(names), tests_words(&tests)),
            deg_words(placed.rotation_deg),
        );
        lines.push(match hold {
            Some(h) => {
                let h = deg_words(h.rotation_deg);
                format!(
                    "{who} needs rotation {h}, but your limits put it at {at}, outside the range \
                     the stand is checked to turn to. To run it, let the rotation reach {h}."
                )
            }
            None => format!(
                "{who}: your limits put it at {at}, outside the range the stand is checked to \
                 turn to. No limits can hold it on this stand."
            ),
        });
    }
    lines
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
    let k = CHECKS.iter().position(|r| *r == axis.role()).unwrap_or(0);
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

/// Why Match is refused: the rotation is followed at `deg`, nearer a
/// whole turn than 0 (Norm 192, section 3), in the words of
/// docs/reference/stand-vocabulary.md (sections 3 and 5a).
pub(super) fn wound_words(deg: f64, rest: &str) -> String {
    let turns = super::turns_off(deg).unsigned_abs();
    let s = if turns == 1 { "" } else { "s" };
    format!(
        "the tilt cable is wound {turns} full turn{s} {}, as seen from the front: jog the rotation \
         back to {rest} the way it came, then match the stand",
        if deg < 0.0 {
            "anticlockwise"
        } else {
            "clockwise"
        }
    )
}

/// Match's refusal while the sheet's cable question waits and the
/// rotation's cable wind waiting for its answer lies `deg` from the zero,
/// a whole turn or more: the turn may have been unwound by hand, so the person answers
/// the question rather than unwinds it (Hugh 169).
pub(super) fn waiting_words(deg: f64) -> String {
    let turns = super::turns_off(deg).unsigned_abs();
    let s = if turns == 1 { "" } else { "s" };
    format!(
        "the tilt cable may be wound {turns} full turn{s} {}, as seen from the front: answer the \
         question above how it is wound first, then match the stand",
        if deg < 0.0 {
            "anticlockwise"
        } else {
            "clockwise"
        }
    )
}

impl SetUp {
    /// Refused before Match, and once a servo is no longer followed:
    /// Check moves from 6D.
    fn since_match(&mut self) -> Result<(), String> {
        self.followed_counts().map(|_| ())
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

    /// Both servos' angles from 6D after Match, rotation then tilt,
    /// degrees the way the user sees them; `None` before Match.
    /// The cable winds followed, as the user's angles: both servos' angles
    /// from 6D, rotation then tilt, through every full turn (a hand turn
    /// to 370° reads 370°). `None` before Match and once a servo isn't
    /// followed.
    pub fn angles(&self) -> Option<[f64; 2]> {
        if !self.matched {
            return None;
        }
        let s = self.roles_kept().ok()?;
        Some([
            s.rotation.angle_of(self.bench.wind(s.rotation.bus_id)?)?,
            s.tilt.angle_of(self.bench.wind(s.tilt.bus_id)?)?,
        ])
    }

    /// The rotation's cable wind in words, after Match.
    #[cfg(test)]
    pub(super) fn wind_words(&self) -> Option<String> {
        self.angles().map(|a| wind_words(a[0], &self.rest()))
    }

    /// Turn the servo that plays `role` by `counts` raw counts, in steps a
    /// free jog may take. Where it is comes from the cable wind followed,
    /// not from what each step was asked (Norm 173, Norm 192).
    fn free_counts(&mut self, role: Role, counts: i32) -> Result<(), String> {
        let id = self.bus_id(role)?;
        let goal = self.read_from_zero(role, id)? + counts;
        // A guarded step (the Reach step, Norm 201) is one step, never
        // taken on: one that stops short may be at a taut cable.
        if self.guarded(role) {
            let at = self.read_from_zero(role, id)?;
            self.bench.free_step_at(id, goal - at, true)?;
            return Ok(());
        }
        let most = counts_of(MAX_UNSET_JOG_DEG).round() as i32;
        // A servo can stop a count or two from its goal, or settle once
        // its torque goes off; the next step takes it on. Bounded, so a
        // servo that keeps missing can't hold the sheet.
        for _ in 0..MAX_FREE_STEPS {
            let at = self.read_from_zero(role, id)?;
            let left = goal - at;
            if left == 0 {
                break;
            }
            if let Err(e) = self.bench.free_step(id, left.clamp(-most, most)) {
                // A zero forgotten on the way leaves nothing to count from:
                // Set Up goes back to Match.
                if self.read_zero(role).is_none() {
                    self.matched = false;
                    self.lapsed = false;
                }
                return Err(e);
            }
            if self.read_from_zero(role, id)? == at {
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

    /// The kept zero of the servo that plays `role`, if any.
    fn read_zero(&self, role: Role) -> Option<u16> {
        let s = self.roles_kept().ok()?;
        match role {
            Role::Rotation => s.rotation.zero,
            Role::Tilt => s.tilt.zero,
        }
    }

    /// Read the servo on `id`, that plays `role`, and give its cable wind
    /// followed: counts from its zero, through every turn.
    pub(super) fn read_from_zero(&mut self, role: Role, id: u8) -> Result<i32, String> {
        self.bench.raw(id)?;
        Ok(self.followed_counts()?[Self::slot(role)])
    }

    /// How far a free jog takes the servo playing `role` from 6D, low then
    /// high, degrees the way the user sees them: the rotation stops
    /// [`REACH_MARGIN_DEG`] inside the reach recorded each way, or before
    /// any is recorded, [`UNREACHED_FREE_DEG`] each way; the tilt
    /// [`TILT_FREE_DEG`] each way (Norm 192, section 2).
    pub fn free_reach(&self, role: Role) -> [f64; 2] {
        match role {
            // On the Reach step, each side out to what this sheet has
            // recorded that way, else [`REACH_JOG_MAX_DEG`].
            Role::Rotation if self.reach_step => {
                let side = |r: Option<f64>| r.map_or(REACH_JOG_MAX_DEG, |d| d - REACH_MARGIN_DEG);
                [-side(self.reaching[0]), side(self.reaching[1])]
            }
            Role::Rotation => match self.kept_reach() {
                Some([less, more]) => [-(less - REACH_MARGIN_DEG), more - REACH_MARGIN_DEG],
                None => [-UNREACHED_FREE_DEG, UNREACHED_FREE_DEG],
            },
            Role::Tilt => [-TILT_FREE_DEG, TILT_FREE_DEG],
        }
    }

    /// A jog after Match (see the module's header): `step_deg` the way the
    /// user sees it, up to [`SetUp::free_reach`]. Whether it moved.
    pub(super) fn free_jog(&mut self, role: Role, step_deg: f64) -> Result<bool, String> {
        if !step_deg.is_finite() || step_deg.abs() > MAX_UNSET_JOG_DEG {
            return Err(format!("a jog step is at most {MAX_UNSET_JOG_DEG}°"));
        }
        let sign = self.direction(role)?.sign();
        let id = self.bus_id(role)?;
        // From where the servo is followed now, its last settle counted
        // (Norm 173).
        let at = self.read_from_zero(role, id)?;
        let at_deg = deg_of_counts(sign * at);
        let [low, high] = self.free_reach(role);
        let to = (at_deg + deg_of_counts(counts_of(step_deg).round() as i32))
            .clamp(low.min(at_deg), high.max(at_deg));
        let goal = sign * counts_of(to).round() as i32;
        if goal == at {
            return Ok(false);
        }
        self.free_counts(role, goal - at)?;
        Ok(true)
    }

    /// The sheet is on the Reach step (`on`), or has left it: there the
    /// rotation jogs slowly out to [`REACH_JOG_MAX_DEG`] on each side not
    /// recorded in this sheet yet ([`SetUp::free_reach`]).
    pub fn reach_step(&mut self, on: bool) {
        self.reach_step = on;
    }

    /// Where the software holds the stand now, rotation then tilt, degrees
    /// from 6 down with their full turns: each servo's followed cable wind, or
    /// one kept and waiting for the person's confirm. None while either
    /// isn't known or the stand has no zeros.
    pub fn held_angles(&self) -> Option<[f64; 2]> {
        let s = self.roles_kept().ok()?;
        let at = |servo: &ServoSettings| {
            let id = servo.bus_id;
            servo.angle_of(self.bench.wind(id).or(self.bench.to_confirm(id))?)
        };
        Some([at(&s.rotation)?, at(&s.tilt)?])
    }

    /// On the Reach step, the rotation standing at the edge of its jog on a
    /// side not kept yet ([`REACH_JOG_MAX_DEG`]): that it goes no further,
    /// and what to do if the tilt cable isn't taut yet (Hugh 178). None
    /// elsewhere.
    pub fn reach_edge_words(&self) -> Option<String> {
        let [deg, _] = self.angles()?;
        let side = usize::from(deg > 0.0);
        let edge = (deg.abs() - REACH_JOG_MAX_DEG).abs() <= deg_of_counts(1);
        (self.reach_step && edge && self.reaching[side].is_none()).then(|| {
            format!(
                "Here the rotation goes no further than {max:.0}° from {} this way. If the tilt \
                 cable isn't taut yet, press Reach Here to keep {max:.0}°.",
                self.angles_from(),
                max = REACH_JOG_MAX_DEG
            )
        })
    }

    /// After Match, a rotation wound a full turn or more from 6 down: what to
    /// do, before limits are kept (#3099, item 3). None under a turn.
    pub fn wound_warning(&self) -> Option<String> {
        let [deg, _] = self.angles()?;
        let turns = (deg.abs().round() / 360.0).floor();
        (turns >= 1.0).then(|| {
            format!(
                "The tilt cable is wound {}. Jog the rotation back to {} the way it came before \
                 you keep a reach or limits.",
                wind_words(deg, &self.angles_from()),
                self.angles_from()
            )
        })
    }

    /// The rotation's reach kept for this stand: anticlockwise then
    /// clockwise from 6D, degrees as positive numbers.
    pub fn kept_reach(&self) -> Option<[f64; 2]> {
        self.kept()?.reach_deg
    }

    /// Reach (Norm 192, section 2; Norm 201): the person has jogged the
    /// rotation out until the tilt cable is just taut. Keep the
    /// rotation's followed angle as its reach that way (anticlockwise for
    /// an angle below 0, clockwise above). Once both ways are recorded in
    /// this sheet they are kept for the stand. Gives the reach recorded so
    /// far, anticlockwise then clockwise.
    pub fn reach_here(&mut self) -> Result<[Option<f64>; 2], String> {
        // Stopped by a stall, the stand stands past just taut: one jog
        // back first (Norm 201).
        if self.bench.stalled(self.bus_id(Role::Rotation)?).is_some() {
            return Err(
                "jog the rotation back one step first: where it stopped, the tilt cable \
                        is pulled past just taut"
                    .into(),
            );
        }
        let [deg, _] = self.followed_counts().and_then(|_| {
            self.angles()
                .ok_or_else(|| "match the stand to the drawing first (Match)".to_string())
        })?;
        if deg.abs() < CHECK_DEG {
            return Err(format!(
                "jog the rotation further, slowly, until the tilt cable is just taut: it is only \
                 {}",
                wind_words(deg, &self.angles_from())
            ));
        }
        let side = usize::from(deg > 0.0);
        self.reaching[side] = Some(deg.abs());
        if let [Some(less), Some(more)] = self.reaching {
            self.keep(|kept| kept.reach_deg = Some([less, more]))?;
        }
        Ok(self.reaching)
    }

    /// Check: turn the servo that plays `role` [`CHECK_DEG`] from 6D,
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

    /// Turn the servo that plays `role` back to 6D, its zero.
    fn back(&mut self, role: Role) -> Result<(), String> {
        let id = self.bus_id(role)?;
        let at = self.read_from_zero(role, id)?;
        self.free_counts(role, -at)
    }

    /// What the user saw the Check move of `role` do. The servo goes back
    /// to 6D whatever it was; It Went the Other Way flips its direction
    /// (the sheet then repeats the move).
    pub fn seen(&mut self, role: Role, seen: Seen) -> Result<(), String> {
        self.since_match()?;
        self.back(role)?;
        if seen != Seen::OtherWay {
            return Ok(());
        }
        let id = self.id.clone();
        self.bench.write_store(&self.store, |st| {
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
    /// gap, and bring the stand back to 6D. Refused, with nothing kept,
    /// when the limits can't be kept or a servo now lies outside them.
    /// Gives the reach check's words for what the limits miss.
    pub fn finish(
        &mut self,
        limits: StandLimits,
        names: PositionNames,
    ) -> Result<Vec<String>, String> {
        let missed = reach(&limits, names)?;
        // Inside the reach (Norm 192, section 2): never where the tilt
        // cable is taut.
        let [less, more] = self.kept_reach().ok_or(
            "record how far the rotation reaches each way first: jog it slowly until the tilt \
             cable is just taut (Reach)",
        )?;
        let [low, high] = limits.rotation;
        if low < -(less - REACH_MARGIN_DEG) || high > more - REACH_MARGIN_DEG {
            return Err(format!(
                "Rotation: each limit must lie at least {REACH_MARGIN_DEG:.0}° inside the reach \
                 ({} to {}), so from {} to {}.",
                angle_words(-less),
                angle_words(more),
                angle_words(-(less - REACH_MARGIN_DEG)),
                angle_words(more - REACH_MARGIN_DEG)
            ));
        }
        // After Match each servo's angle is followed through the turns: one
        // wound past a limit by more than the gap reads inside it mod a
        // turn, so the followed angle is what is checked (Vernon 245, Norm
        // 192). A servo no longer followed sends Set Up back to Match.
        if self.matched {
            self.followed_counts()?;
        }
        let wound = self.angles();
        let s = self.roles_kept()?;
        for role in CHECKS {
            let [low, high] = limits.of(role);
            let outside_wound = wound.is_some_and(|a| {
                let deg = a[Self::slot(role)];
                deg < low - EDGE_SLACK_DEG || deg > high + EDGE_SLACK_DEG
            });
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
            if outside_wound || matches!(axis.reading(raw), Reading::Outside { .. }) {
                return Err(format!(
                    "the {} servo is outside these limits now. Press Set Here again, or jog it \
                     back between them",
                    role_words(role).to_lowercase()
                ));
            }
        }
        self.keep(|kept| kept.keep_limits(&limits))?;
        self.matched = false;
        self.lapsed = false;
        // The tilt first, then level, so the rotation turns with the tilt
        // at 0 (the move order of a test's turn).
        let level = Target::Angles {
            tilt_deg: Some(0.0),
            rotation_deg: None,
        };
        // The one move that may start off the operating range's table
        // (Norm 200 on #3183, 7668454528 item 1).
        self.bench.set_up_return = true;
        let back = self.come_back(&s, level);
        self.bench.set_up_return = false;
        back?;
        Ok(missed)
    }

    /// Set Up's return to rest: level, then the rotation.
    fn come_back(&mut self, s: &StandSettings, level: Target<'_>) -> Result<(), String> {
        self.bench.centre(s.tilt.bus_id)?;
        self.bench.move_to(level, Some(s.tilt.bus_id))?;
        self.bench.centre(s.rotation.bus_id)?;
        self.bench
            .move_to(Target::Position(REST.code()), Some(s.rotation.bus_id))?;
        Ok(())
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
        self.bench.write_store(&self.store, |st| {
            let kept = (st.stands.iter_mut())
                .find(|k| k.id() == id)
                .ok_or("the stand's settings went away")?;
            kept.rotation.direction = other.rotation.direction;
            kept.tilt.direction = other.tilt.direction;
            Ok(())
        })?;
        let limits = StandLimits {
            rotation: other.rotation.limits_deg.ok_or("no rotation limits")?,
            tilt: other.tilt.limits_deg.ok_or("no tilt limits")?,
        };
        Ok(Copied { roles, limits })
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
                    "{name} is outside its limits, probably turned by hand while off. Press \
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
