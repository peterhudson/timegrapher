//! A stand turns the watch for a guided test (#3030, "During a test"):
//! one [`Turner`] per station answers the test's turn step. It moves the
//! stand to the next position, waits for it to arrive and leaves its
//! torque off; the test then settles as it does when the user turns the
//! watch, and measures. Both servos are read as a reading starts and
//! again as it ends: if either moved more than [`READBACK_DEG`], the
//! reading is flagged. The stand never moves while a reading is open.
//!
//! **Move order** (math ruling on #3030, Norm 166). The rotation servo
//! turns only with the tilt at 0: into dial up or down the stand rotates
//! first, then tilts; leaving them it tilts back to 0 first. Every tilt a
//! test makes then happens at 3D or 9D, about a level axis, and every pose on the
//! way is one the upright positions already pass. A turn between dial up
//! and dial down at the same rotation is a tilt alone. A servo within
//! [`READBACK_DEG`] of where it is to go counts as there and isn't
//! driven, so measuring again in place moves nothing.
//!
//! The app holds one [`Turner`] per station while its test runs, opened
//! by [`Turner::open`], and drives it with [`Turner::turn`],
//! [`Turner::reading_starts`] and [`Turner::reading_ends`], which words
//! a flagged reading's note. Dropped, or stopped part way through a move
//! by the flag it was opened with, its torque goes off where the stand is.
//!
//! **Any stop** (#3062, T7). A test's stop is a [`Stop`]: a named
//! position, through the ways the reference design holds it; a dial stop
//! of a 12 or 16 stop Dynamic Poise test, upright by the same rule as the
//! named upright positions; or tilt and rotation angles typed for the
//! stand, taken as given. A stop the limits miss moves nothing, and the
//! refusal names the servo, the angle it needs and the limit nearer it.
//! Every stop moves in the order above, through [`ordered_move`].
//!
//! **Arrival** (Norm 200 on #3182). Stopped is not arrived: each leg's
//! servo must read within [`ARRIVE_DEG`] of its goal before its torque
//! goes off, and rest within [`REST_DEG`] of it once limp
//! ([`Controller::run_arriving`]). A rotation leg starts only with the
//! tilt read at rest within [`REST_DEG`] of level. A reading starts only
//! with both servos within [`REST_DEG`] of the stop's planned angles, and
//! is flagged if either is further off as it ends. Any miss stops the
//! turn with both servos' torque off, names the servo, where it is and
//! where it was sent, and leaves no stop reached for a reading.
//!
//! What this doesn't do yet: a stand taught position by position (#3030
//! variant B, S8) has no [`Stand`]; S8 gives it a turn. Whether a move
//! shows in a neighbouring station's sound is pre-build check 2 (#3030):
//! if it does, the neighbours' rule joins here.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stop::Stop;

use super::bench::{load_store, Bench};
#[cfg(doc)]
use super::controller::ARRIVE_DEG;
use super::controller::{ControlError, Controller, Pace, REST_DEG};
use super::geometry::{
    upright, Angles, Axis, Limits, Move, PlanError, Reading, Role, Stand, StandError, Unreached,
    EDGE_SLACK_DEG,
};
use super::port;
use super::setup::angle_words;
use super::store::{StandId, StandStore};

/// Why a stand can't turn the watch before Set Up is done.
const NOT_SET_UP: &str =
    "the stand isn't set up yet: Set Up gives both its servos their zeros and limits";

/// Why a stand set up by Teach, position by position, can't turn the
/// watch: a test doesn't turn to taught positions yet (guide chapter 3c;
/// Walter 199 on #3107).
const TAUGHT: &str = "a taught stand doesn't turn the watch in a test yet";

/// Why a stand kept in the stands' settings can't turn the watch in a
/// test ([`Turner::unready`]), as [`Turner::open`] refuses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unready {
    /// Set Up hasn't given both servos their zeros and limits.
    NotSetUp,
    /// Set up by Teach, position by position: a test doesn't turn to
    /// taught positions yet.
    Taught,
}

impl Unready {
    /// The refusal's words, as a test begun on the stand gives them.
    fn why(self) -> &'static str {
        match self {
            Unready::NotSetUp => NOT_SET_UP,
            Unready::Taught => TAUGHT,
        }
    }
}

/// How far a servo may move while a reading is taken before the reading
/// is flagged, degrees: #3030's "if either moved more than 1°".
pub(crate) const READBACK_DEG: f64 = 1.0;

// A movement read-back accepts never reads as outside the limits (math
// ruling on #3032).
const _: () = assert!(EDGE_SLACK_DEG >= READBACK_DEG);

// A servo [`there`] already and not driven rests within REST_DEG of its
// goal, so it passes the rest check too (Norm 200 on #3182, item 5).
const _: () = assert!(READBACK_DEG <= REST_DEG);

/// Which arrival check a servo failed (Norm 200 on #3182).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    /// Stopped, under torque, more than [`ARRIVE_DEG`] from its goal.
    Held,
    /// Limp and settled, more than [`REST_DEG`] from its goal.
    Rest,
    /// The tilt, before a rotation leg, more than [`REST_DEG`] from level.
    Level,
    /// As a reading starts, more than [`REST_DEG`] from the stop's
    /// planned angle.
    Reading,
}

/// Why the stand didn't turn the watch, or a reading couldn't be read
/// back.
#[derive(Debug)]
pub(crate) enum TurnError {
    /// Driving the servos failed. Their torque is off.
    Control(ControlError),
    /// A servo reads outside its limits, or the limits don't reach the
    /// position. Nothing moved.
    Stand(StandError),
    /// The limits don't reach a dial stop or typed angles: the stop, the
    /// servo, the angle it needs and its limits. Nothing moved.
    Beyond {
        stop: Stop,
        role: Role,
        need_deg: f64,
        limits: Limits,
    },
    /// A reading is open: the stand never moves while one is taken.
    Reading,
    /// No reading is open to end, or none can start before the stand has
    /// turned the watch to a position.
    NoReading,
    /// The rotation's cable wind isn't known, so nothing moves (#3099), or
    /// it couldn't be kept: why, and what to do.
    Wind(String),
    /// A servo wasn't where it was sent (Norm 200 on #3182). Both servos'
    /// torque is off.
    Missed(Miss),
    /// The move would leave the stand's operating range (#3183). Nothing
    /// moved.
    Range(super::range::RangeRefusal),
    /// A position or dial stop the limits place off the operating range:
    /// where, and the place in range that would hold it (Norm 200 on
    /// #3144, 7676648348). Nothing moved.
    StopOff {
        stop: Stop,
        placed: Angles,
        hold: Option<Angles>,
    },
}

/// A [`TurnError`] with its positions named in `names`, as the user
/// names them (docs/reference/stand-vocabulary.md, section 4).
pub(crate) struct Worded<'a> {
    error: &'a TurnError,
    names: PositionNames,
}

impl TurnError {
    /// This refusal in words, its positions named in `names`.
    pub(crate) fn in_names(&self, names: PositionNames) -> Worded<'_> {
        Worded { error: self, names }
    }
}

/// Worded in Hour Up (Witschi's) names, as a log line takes it.
impl std::fmt::Display for TurnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.in_names(PositionNames::HourUp).fmt(f)
    }
}

impl std::fmt::Display for Worded<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names = self.names;
        match self.error {
            TurnError::Control(e) => write!(f, "{e}"),
            TurnError::Stand(StandError::Outside { role, .. }) => write!(
                f,
                "the stand's {} servo is outside its limits: jog it back between them",
                role_name(*role)
            ),
            TurnError::Stand(StandError::Unreached(u)) => write!(
                f,
                "the stand's {} servo can't reach {}: {:.0}° is outside its limits",
                role_name(u.role),
                u.position.short_in(names),
                u.need_deg
            ),
            TurnError::Beyond {
                stop,
                role,
                need_deg,
                limits,
            } => {
                let (limit, need) = limits.nearer(*need_deg);
                write!(
                    f,
                    "the stand's {} servo can't reach {}: it needs {}, and its limits stop at {}",
                    role_name(*role),
                    stop.short_in(names),
                    angle_words(need),
                    angle_words(limit)
                )
            }
            TurnError::Reading => write!(f, "the stand doesn't move while a reading is taken"),
            TurnError::NoReading => write!(f, "no reading is being taken on this stand"),
            TurnError::Wind(why) => write!(f, "{why}"),
            TurnError::Missed(miss) => write!(f, "{miss}"),
            TurnError::Range(why) => write!(f, "{why}"),
            TurnError::StopOff { stop, placed, hold } => {
                write!(f, "{}", stop_off_words(stop, *placed, *hold, names))
            }
        }
    }
}

impl std::error::Error for TurnError {}

impl From<ControlError> for TurnError {
    fn from(e: ControlError) -> Self {
        TurnError::Control(e)
    }
}

impl From<StandError> for TurnError {
    fn from(e: StandError) -> Self {
        TurnError::Stand(e)
    }
}

/// A servo that wasn't where it was sent (Norm 200 on #3182): which, the
/// angle it reads (`None` outside its limits), the angle it was sent to
/// and the check it failed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Miss {
    pub(crate) role: Role,
    pub(crate) at_deg: Option<f64>,
    pub(crate) goal_deg: f64,
    pub(crate) check: Check,
}

/// In words: a turn's refusal, and `timegrapher stand move`'s.
impl std::fmt::Display for Miss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&missed_words(self))
    }
}

fn missed_words(miss: &Miss) -> String {
    let servo = role_name(miss.role);
    let at = (miss.at_deg).map_or("outside its limits".to_string(), |d| {
        format!("at {}", angle_words(d))
    });
    let goal = angle_words(miss.goal_deg);
    match miss.check {
        Check::Held => format!(
            "the stand's {servo} servo stopped {at}, not at {goal} where it was sent: it didn't \
             get there, so the stand stopped with its torque off"
        ),
        Check::Rest => format!(
            "the stand's {servo} servo came to rest {at}, more than {REST_DEG:.0}° from {goal} \
             where it was sent, so the stand stopped with its torque off"
        ),
        Check::Level => format!(
            "the stand's {servo} servo is {at}, more than {REST_DEG:.0}° from level, so the \
             rotation didn't turn and the stand stopped with its torque off"
        ),
        Check::Reading => format!(
            "the stand's {servo} servo is {at}, more than {REST_DEG:.0}° from {goal} where this \
             position holds it, so no reading starts"
        ),
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Rotation => "rotation",
        Role::Tilt => "tilt",
    }
}

/// Where the stand put the watch: the stop, and the angles both servos
/// read once it stopped.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Arrived {
    pub(crate) position: Stop,
    pub(crate) angles: Angles,
}

/// How far each servo moved while a reading was taken, degrees; `None`
/// for one that now reads outside its limits. And how far from the
/// stop's planned angles the further servo was as it ended (Norm 200 on
/// #3182), `None` when either reads outside its limits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReadBack {
    pub(crate) position: Stop,
    pub(crate) tilt_moved_deg: Option<f64>,
    pub(crate) rotation_moved_deg: Option<f64>,
    pub(crate) off_plan_deg: Option<f64>,
}

impl ReadBack {
    /// Whether the reading is flagged: either servo moved more than
    /// [`READBACK_DEG`] while it was taken, or left its limits, or ended
    /// more than [`REST_DEG`] from the stop's planned angles.
    pub(crate) fn flagged(&self) -> bool {
        [self.tilt_moved_deg, self.rotation_moved_deg]
            .iter()
            .any(|m| m.is_none_or(|d| d > READBACK_DEG))
            || self.off_plan_deg.is_none_or(|d| d > REST_DEG)
    }

    /// What the test's notes say of the reading of the position labelled
    /// `label`, when it is flagged: how far the stand moved while it was
    /// measured, or that it left its limits. None when it isn't flagged.
    pub(crate) fn note(&self, label: &str) -> Option<String> {
        if !self.flagged() {
            return None;
        }
        let moved = [self.tilt_moved_deg, self.rotation_moved_deg];
        let drifted = moved.iter().any(|m| m.is_some_and(|d| d > READBACK_DEG));
        Some(match moved {
            [Some(_), Some(_)] if !drifted => format!(
                "{label}: the stand was {:.1}° from this position as it was measured, more than \
                 the {REST_DEG:.0}° a reading allows.",
                self.off_plan_deg.unwrap_or(f64::INFINITY)
            ),
            [Some(t), Some(r)] => format!(
                "{label}: the stand moved {:.1}° while this position was measured, more than \
                 the {READBACK_DEG:.0}° a reading allows.",
                t.max(r)
            ),
            _ => format!("{label}: the stand left its limits while this position was measured."),
        })
    }
}

/// Raw counts of both servos as a reading started.
#[derive(Debug, Clone, Copy)]
struct Start {
    tilt: u16,
    rotation: u16,
}

/// The turns to check before a test starts. A run-down can repeat:
/// check the way from its last stop back to its first, without counting
/// that first stop twice when the limits place it off the range.
#[derive(Default)]
pub struct TestOrder {
    stops: Vec<Stop>,
    back: Option<[Stop; 2]>,
}

impl TestOrder {
    /// A test that visits its stops once, in order.
    pub fn once(stops: Vec<Stop>) -> Self {
        Self { stops, back: None }
    }

    /// A Power Reserve Test (no preceding stops), or a plan ending in
    /// Run Down. Keep the turn from the preceding step into the cycle.
    pub fn with_cycle(mut stops: Vec<Stop>, cycle: &[Position]) -> Self {
        let back = match cycle {
            [first, .., last] if first != last => Some([(*last).into(), (*first).into()]),
            _ => None,
        };
        stops.extend(cycle.iter().copied().map(Stop::from));
        Self { stops, back }
    }

    /// Check one lap, then its closing turn if all stops passed.
    pub fn refusal(&self, mut check: impl FnMut(&[Stop]) -> Option<String>) -> Option<String> {
        check(&self.stops).or_else(|| check(self.back.as_ref()?))
    }
}

/// One station's stand, turning the watch through a guided test.
pub struct Turner {
    /// The controller, following both servos and keeping the cable wind
    /// (#3099).
    bench: Bench,
    stand: Stand,
    tilt_id: u8,
    rotation_id: u8,
    /// The stop the stand last turned the watch to, and the angles that
    /// hold it there inside the limits.
    at: Option<(Stop, Angles)>,
    /// Set while a reading is taken.
    reading: Option<Start>,
    /// How the user names positions, for the words of a refusal.
    names: PositionNames,
}

impl Turner {
    /// The stand `stand` on `bench`, its tilt servo on bus ID `tilt_id`
    /// and its rotation servo on `rotation_id`. Moves nothing.
    pub(crate) fn new(bench: Bench, stand: Stand, tilt_id: u8, rotation_id: u8) -> Self {
        Turner {
            bench,
            stand,
            tilt_id,
            rotation_id,
            at: None,
            reading: None,
            names: PositionNames::default(),
        }
    }

    /// The bench under this Turner, for a test to let time pass on.
    #[cfg(test)]
    pub(crate) fn bench_mut(&mut self) -> &mut Bench {
        &mut self.bench
    }

    /// This Turner, naming positions in `names`, for a test.
    #[cfg(test)]
    pub(crate) fn in_names_of(self, names: PositionNames) -> Self {
        Turner { names, ..self }
    }

    /// Open the controller of stand `id`, wherever it is plugged in now,
    /// for a test: a move stops part way, its torque off, once `stop` is
    /// set. Moves nothing. Refused when the stand isn't connected, its
    /// settings can't be read, or Set Up hasn't given both servos their
    /// zeros and limits. A refusal names positions in `names`.
    pub fn open(
        id: &StandId,
        stop: Arc<AtomicBool>,
        names: PositionNames,
    ) -> Result<Turner, String> {
        let infos = port::list().map_err(|e| e.to_string())?;
        let info = (infos.iter())
            .find(|i| i.key == id.controller)
            .ok_or_else(|| format!("its controller isn't connected ({})", id.detail()))?;
        let (_, store, unreadable) = load_store();
        let (stand, tilt, rotation) = kept_set_up(&store, unreadable, id)?;
        let mut bench = Bench::open(Some(&info.port))?;
        bench.controller().stop_on(stop);
        Ok(Turner {
            names,
            ..Turner::new(bench, stand, tilt, rotation)
        })
    }

    /// Whether the limits Set Up gave stand `id` reach `stop`, read from
    /// the stands' settings without opening its controller: My List
    /// refuses typed angles as they are entered (#3062, step A1c), in the
    /// words a turn to them would refuse them with ([`reach`]). Refused
    /// too when the settings can't be read or Set Up hasn't given both
    /// servos their limits. A refusal names positions in `names`.
    pub fn reaches(id: &StandId, stop: &Stop, names: PositionNames) -> Result<(), String> {
        let (_, store, unreadable) = load_store();
        reaches_in(&store, unreadable, id, stop, names)
    }

    /// Why a test whose order is `order` can't start on stand `id`, read
    /// from the stands' settings without opening its controller: every
    /// stop the limits place off the operating range, and every turn
    /// between them, checked before the first turn (Norm 200 on #3144,
    /// 7676648348 item 3), in words for Start's hover (Hugh 172, (b)).
    /// None when it can start, or when the stand isn't set up or the
    /// settings can't be read: [`Turner::unready`] and the turn say so.
    pub fn order_refusal(id: &StandId, order: &TestOrder, names: PositionNames) -> Option<String> {
        let (_, store, unreadable) = load_store();
        let (stand, _, _) = kept_set_up(&store, unreadable, id).ok()?;
        order.refusal(|stops| order_words(&stand, stops, names))
    }

    /// Why stand `id` can't turn the watch in a test, read from the
    /// stands' settings without opening its controller, by the check
    /// [`Turner::open`] makes: none once Set Up has matched it to the
    /// reference design. Start Plan is greyed by it (#3107). None too
    /// when the settings can't be read: the test's own refusal says so.
    pub fn unready(id: &StandId) -> Option<Unready> {
        let (_, store, unreadable) = load_store();
        unready_in(&store, unreadable.is_some(), id)
    }

    /// The test's turn step: [`Turner::turn_to_stop`] to any stop, a named
    /// position among them, its refusal worded in the user's position
    /// names.
    pub fn turn(&mut self, stop: impl Into<Stop>) -> Result<(), String> {
        let names = self.names;
        (self.turn_to_stop(&stop.into()))
            .map(|_| ())
            .map_err(|e| e.in_names(names).to_string())
    }

    /// A reading starts ([`Turner::begin_reading`]). One that fails to
    /// start can't be read back, so [`Turner::reading_ends`] flags it.
    pub fn reading_starts(&mut self) -> Result<(), String> {
        self.begin_reading().map_err(|e| e.to_string())
    }

    /// The reading of the position labelled `label` ends
    /// ([`Turner::end_reading`]): its note when it is flagged, None when
    /// both servos held. A reading that couldn't be read back is flagged
    /// too: the stand may have moved during it.
    pub fn reading_ends(&mut self, label: &str) -> Option<String> {
        match self.end_reading() {
            Ok(r) => r.note(label),
            Err(e) => Some(format!(
                "{label}: the stand couldn't be read back after this position was measured \
                 ({e}), so it may have moved."
            )),
        }
    }

    /// While the test waits, read both servos so every turn is followed,
    /// and keep the cable wind that moved (#3099): the test's thread calls
    /// this each [`super::setup::FOLLOW_EVERY`].
    pub fn tick(&mut self) -> Result<(), String> {
        self.bench.tick()
    }

    fn id(&self, role: Role) -> u8 {
        match role {
            Role::Tilt => self.tilt_id,
            Role::Rotation => self.rotation_id,
        }
    }

    /// [`Turner::turn_to_stop`] to the named position `p`: the tests'
    /// shorthand.
    #[cfg(test)]
    pub(crate) fn turn_to(&mut self, p: Position) -> Result<Arrived, TurnError> {
        self.turn_to_stop(&Stop::Position(p))
    }

    /// Turn the watch to `stop`, any stop a test measures (#3062, T7): the
    /// test's turn step. Both servos are read first; if either is outside
    /// its limits or the limits miss `stop`, nothing moves. Each move
    /// waits for its servo to stop and switches its torque off. Refused
    /// while a reading is open. On any failure the torque of every servo
    /// it has driven goes off where the stand is.
    pub(crate) fn turn_to_stop(&mut self, stop: &Stop) -> Result<Arrived, TurnError> {
        if self.reading.is_some() {
            return Err(TurnError::Reading);
        }
        self.at = None;
        let turned = self.legs(stop);
        if turned.is_err() {
            let _ = self.bench.controller().release();
        }
        let (angles, planned) = turned?;
        self.at = Some((stop.clone(), planned));
        Ok(Arrived {
            position: stop.clone(),
            angles,
        })
    }

    /// The moves to `stop`, made in order by [`ordered_move`]: the angles
    /// both servos read after, and the angles planned.
    fn legs(&mut self, stop: &Stop) -> Result<(Angles, Angles), TurnError> {
        // Nothing moves while the rotation's cable wind isn't known (#3099,
        // Norm 192's follow-up ruling: the rotation alone).
        // Refused in Set Up's own words, after where (Hugh 180 on #3143).
        let rest = super::setup::rest_name(self.names);
        let lost = |why: &str| match self.bench.servo(self.rotation_id) {
            Some((_, s)) => super::setup::wind_lost_words(why, s, &rest, true),
            None => super::bench::say_so(&rest, "in Set Up")(why),
        };
        (self
            .bench
            .wind_refusal(self.rotation_id, &rest, "in Set Up", lost))
        .map_err(TurnError::Wind)?;
        let tilt = self.bench.controller().read(self.tilt_id)?;
        let rotation = self.bench.controller().read(self.rotation_id)?;
        // Both read inside, and the limits reach a named position, before
        // anything moves; [`ordered_move`] checks every stop the same way.
        if let Some(p) = stop.named() {
            self.stand.plan(tilt, rotation, p)?;
        }
        let to = super::range::stop_ok(&self.stand, stop)?;
        let ids = Ids {
            tilt: self.tilt_id,
            rotation: self.rotation_id,
        };
        let moved = (self
            .bench
            .kept_ordered_move(&self.stand, ids, [tilt, rotation], to))
        .map_err(TurnError::Wind)?;
        moved.map_err(|e| match e {
            Refused::Plan(role, e) => match (stop.named(), e) {
                (Some(p), e) => TurnError::Stand(stand_error(e, role, p, self.stand.axis(role))),
                (_, PlanError::Unreachable { deg }) => {
                    beyond(stop, role, deg, self.stand.axis(role).limits())
                }
                (
                    _,
                    PlanError::Outside {
                        past_high_deg,
                        short_of_low_deg,
                    },
                ) => TurnError::Stand(StandError::Outside {
                    role,
                    past_high_deg,
                    short_of_low_deg,
                }),
            },
            Refused::Seam(role) => {
                TurnError::Control(ControlError::CrossesSeam { id: ids.of(role) })
            }
            Refused::Control(e) => TurnError::Control(e),
            Refused::Missed(miss) => TurnError::Missed(miss),
            Refused::Range(why) => TurnError::Range(why),
        })?;
        let placed = |role: Role, deg: f64| self.stand.axis(role).limits().place(deg);
        // Every leg was planned to these, so the limits place them.
        let planned = Angles {
            tilt_deg: placed(Role::Tilt, to.tilt_deg).unwrap_or(to.tilt_deg),
            rotation_deg: placed(Role::Rotation, to.rotation_deg).unwrap_or(to.rotation_deg),
        };
        let read = Angles {
            tilt_deg: self.angle(Role::Tilt)?,
            rotation_deg: self.angle(Role::Rotation)?,
        };
        Ok((read, planned))
    }

    /// The angle the servo playing `role` reads now.
    fn angle(&mut self, role: Role) -> Result<f64, TurnError> {
        let id = self.id(role);
        let raw = self.bench.controller().read(id)?;
        match self.stand.axis(role).reading(raw) {
            Reading::Inside { deg } => Ok(deg),
            Reading::Outside {
                past_high_deg,
                short_of_low_deg,
            } => Err(TurnError::Stand(StandError::Outside {
                role,
                past_high_deg,
                short_of_low_deg,
            })),
        }
    }

    /// A reading starts: both servos are read, and the stand won't move
    /// until [`Turner::end_reading`]. Only once it has turned the watch
    /// to a position, and only with both servos within [`REST_DEG`] of
    /// the angles that hold it there (Norm 200 on #3182): otherwise no
    /// reading is kept against a position the stand isn't at.
    pub(crate) fn begin_reading(&mut self) -> Result<(), TurnError> {
        let Some((_, planned)) = self.at.clone() else {
            return Err(TurnError::NoReading);
        };
        if self.reading.is_some() {
            return Err(TurnError::Reading);
        }
        let start = Start {
            tilt: self.bench.controller().read(self.tilt_id)?,
            rotation: self.bench.controller().read(self.rotation_id)?,
        };
        for (role, raw, goal_deg) in [
            (Role::Tilt, start.tilt, planned.tilt_deg),
            (Role::Rotation, start.rotation, planned.rotation_deg),
        ] {
            let at_deg = inside(self.stand.axis(role), raw);
            if at_deg.is_none_or(|d| (d - goal_deg).abs() > REST_DEG) {
                return Err(TurnError::Missed(Miss {
                    role,
                    at_deg,
                    goal_deg,
                    check: Check::Reading,
                }));
            }
        }
        self.reading = Some(start);
        Ok(())
    }

    /// The reading ends: both servos are read back, and how far each
    /// moved since it started is given, with the flag. The stand may move
    /// again after, whether or not the read-back worked.
    pub(crate) fn end_reading(&mut self) -> Result<ReadBack, TurnError> {
        let (Some(start), Some((position, planned))) = (self.reading.take(), self.at.clone())
        else {
            return Err(TurnError::NoReading);
        };
        let tilt = self.bench.controller().read(self.tilt_id)?;
        let rotation = self.bench.controller().read(self.rotation_id)?;
        let tilt_axis = self.stand.axis(Role::Tilt);
        let rot_axis = self.stand.axis(Role::Rotation);
        // Against the planned angles, not only the start (Norm 200 on #3182).
        let off = |axis: &Axis, raw: u16, deg: f64| inside(axis, raw).map(|d| (d - deg).abs());
        let off_plan_deg = off(tilt_axis, tilt, planned.tilt_deg)
            .zip(off(rot_axis, rotation, planned.rotation_deg))
            .map(|(t, r)| t.max(r));
        Ok(ReadBack {
            position,
            tilt_moved_deg: moved(tilt_axis, start.tilt, tilt),
            rotation_moved_deg: moved(rot_axis, start.rotation, rotation),
            off_plan_deg,
        })
    }

    /// Torque off on both servos where the stand is: Stop, quit or an
    /// error in the test. A reading still open is dropped. Dropping the
    /// turner does the same.
    pub(crate) fn release(&mut self) -> Result<(), TurnError> {
        self.reading = None;
        self.bench.controller().release().map_err(TurnError::from)
    }
}

/// Stand `id` as the stands' settings keep it, set up
/// ([`set_up`]): refused when the settings couldn't be read
/// (`unreadable`), as [`Turner::open`] and [`Turner::reaches`] refuse.
fn kept_set_up(
    store: &StandStore,
    unreadable: Option<String>,
    id: &StandId,
) -> Result<(Stand, u8, u8), String> {
    if let Some(e) = unreadable {
        return Err(format!("the stands' settings can't be read: {e}"));
    }
    Ok(set_up(store, id)?)
}

/// [`Turner::reaches`] in the stands' settings `store`, as read.
fn reaches_in(
    store: &StandStore,
    unreadable: Option<String>,
    id: &StandId,
    stop: &Stop,
    names: PositionNames,
) -> Result<(), String> {
    let (stand, _, _) = kept_set_up(store, unreadable, id)?;
    reach(&stand, stop).map_err(|e| e.in_names(names).to_string())
}

/// Stand `id` as `store` keeps it, once Set Up has given both servos
/// their zeros and limits: its geometry, and its tilt and rotation
/// servos' bus IDs.
fn set_up(store: &StandStore, id: &StandId) -> Result<(Stand, u8, u8), &'static str> {
    kept_stand(store, id).map_err(Unready::why)
}

/// [`Turner::unready`] in the stands' settings `store`, as read, and
/// whether they couldn't be read (`unreadable`).
fn unready_in(store: &StandStore, unreadable: bool, id: &StandId) -> Option<Unready> {
    if unreadable {
        return None;
    }
    kept_stand(store, id).err()
}

/// The one check: stand `id` as `store` keeps it, matched to the
/// reference design with both servos' zeros and limits, or why not. A
/// stand with no geometry that Set Up still counts as set up was taught.
fn kept_stand(store: &StandStore, id: &StandId) -> Result<(Stand, u8, u8), Unready> {
    let kept = store.get(id).ok_or(Unready::NotSetUp)?;
    match kept.stand() {
        Some(stand) => Ok((stand, kept.tilt.bus_id, kept.rotation.bus_id)),
        None if kept.set_up() => Err(Unready::Taught),
        None => Err(Unready::NotSetUp),
    }
}

/// A [`PlanError`] of the servo playing `role` on the way to `p`, as a
/// [`StandError`].
fn stand_error(e: PlanError, role: Role, p: Position, axis: &Axis) -> StandError {
    match e {
        PlanError::Outside {
            past_high_deg,
            short_of_low_deg,
        } => StandError::Outside {
            role,
            past_high_deg,
            short_of_low_deg,
        },
        PlanError::Unreachable { deg } => StandError::Unreached(Unreached {
            position: p,
            role,
            need_deg: deg,
            limits: axis.limits(),
        }),
    }
}

/// The limits of the servo playing `role` miss `deg`, which `stop` needs.
pub(super) fn beyond(stop: &Stop, role: Role, deg: f64, limits: Limits) -> TurnError {
    TurnError::Beyond {
        stop: stop.clone(),
        role,
        need_deg: deg,
        limits,
    }
}

/// The angles that hold the watch at `stop`: a named position's
/// through [`Stand::angles`] (the first way the limits reach); a dial
/// stop's upright by the named positions' rule; typed angles as
/// typed. [`ordered_move`] takes each into the limits, give or take
/// whole turns, or refuses.
pub(super) fn target(stand: &Stand, stop: &Stop) -> Result<Angles, TurnError> {
    if let Some(p) = stop.named() {
        return (stand.angles(p)).map_err(|u| StandError::Unreached(u).into());
    }
    match stop {
        Stop::Position(p @ Position::Typed(_)) => Ok(crate::stand::geometry::ways(*p)[0]),
        Stop::Position(_) => Ok(upright(stop.top_deg().unwrap_or(0.0))),
        Stop::Typed {
            tilt_deg,
            rotation_deg,
            ..
        } => Ok(Angles {
            tilt_deg: *tilt_deg,
            rotation_deg: *rotation_deg,
        }),
    }
}

/// Whether `stand` can turn the watch to `stop`, any stop, as a turn to
/// it would ([`super::range::stop_ok`]).
fn reach(stand: &Stand, stop: &Stop) -> Result<(), TurnError> {
    super::range::stop_ok(stand, stop).map(|_| ())
}

/// The step panel's words once a test's turn to `stop` is refused, its
/// place off the range (Hugh 172 on #3144, the comment after
/// 7676639133, (c)): no hand turning, the test only stopped.
fn stop_off_words(
    stop: &Stop,
    placed: Angles,
    hold: Option<Angles>,
    names: PositionNames,
) -> String {
    let then = match hold {
        Some(h) => format!(
            "Then, in Set Up, let the rotation reach {}.",
            super::range::deg_words(h.rotation_deg)
        ),
        None => "No limits can hold it on this stand.".to_string(),
    };
    format!(
        "{CANT_TURN_TO}{}: your rotation limits put it at {}, outside its checked range. \
         Stop Test… ends the test here. {then}",
        stop.words_in(names),
        super::range::deg_words(placed.rotation_deg)
    )
}

/// How a refused turn's words begin when they end the test themselves
/// ([`TurnError::StopOff`]): the app shows them whole, with nothing to
/// do by hand after them.
pub const CANT_TURN_TO: &str = "The stand can't turn to ";

/// [`Turner::order_refusal`] on `stand`.
pub(crate) fn order_words(stand: &Stand, stops: &[Stop], names: PositionNames) -> Option<String> {
    use super::range::{deg_words, OrderRefused};
    match super::range::order_refusal(stand, stops).err()? {
        OrderRefused::Stops(refused) => {
            let more = match refused.len() - 1 {
                0 => String::new(),
                1 => " (and 1 more stop)".to_string(),
                n => format!(" (and {n} more stops)"),
            };
            Some(match &refused[0] {
                TurnError::StopOff { stop, placed, hold } => {
                    let then = match hold {
                        Some(h) => format!(
                            "In Set Up, let the rotation reach {}.",
                            deg_words(h.rotation_deg)
                        ),
                        None => "No limits can hold it on this stand.".to_string(),
                    };
                    format!(
                        "Can't start: the stand won't turn to {}{more}, which your rotation \
                         limits put at {}, outside its checked range. {then}",
                        stop.words_in(names),
                        deg_words(placed.rotation_deg)
                    )
                }
                // A stop the limits miss, or typed angles off the range:
                // the turn's own words.
                e => {
                    let words = e.in_names(names).to_string();
                    let (reason, detail) = words.split_once('\n').unwrap_or((&words, ""));
                    let mut c = reason.trim_end_matches('.').chars();
                    let first = c.next().map(|f| f.to_lowercase().collect::<String>());
                    let mut hover = format!(
                        "Can't start: {}{}{more}.",
                        first.unwrap_or_default(),
                        c.as_str()
                    );
                    if !detail.is_empty() {
                        hover.push(' ');
                        hover.push_str(detail);
                    }
                    hover
                }
            })
        }
        OrderRefused::Way(stop) => Some(format!(
            "Can't start: the way to {} leaves the stand's checked range. In Set Up, change the \
             rotation limits.",
            stop.words_in(names)
        )),
    }
}

/// A stand's two bus IDs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ids {
    pub(crate) tilt: u8,
    pub(crate) rotation: u8,
}

impl Ids {
    pub(crate) fn of(self, role: Role) -> u8 {
        match role {
            Role::Tilt => self.tilt,
            Role::Rotation => self.rotation,
        }
    }
}

/// One move of an [`ordered_move`], as made.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Leg {
    pub(crate) role: Role,
    /// The count read before it.
    pub(crate) from_raw: u16,
    pub(crate) mv: Move,
    /// The count read when it stopped; `from_raw` when not driven.
    pub(crate) to_raw: u16,
    /// False when the servo was already [`there`] and nothing was sent.
    pub(crate) driven: bool,
}

/// Why an [`ordered_move`] moved nothing, or stopped.
#[derive(Debug)]
pub(crate) enum Refused {
    /// The servo playing this role reads in the gap, or can't reach its
    /// angle (or, when the rotation must turn, tilt 0). Nothing moved.
    Plan(Role, PlanError),
    /// Its way crosses the encoder's seam: the seam isn't in its gap yet.
    /// Nothing moved.
    Seam(Role),
    /// Driving a servo failed.
    Control(ControlError),
    /// A servo wasn't where it was sent, or the tilt wasn't level for a
    /// rotation leg (Norm 200 on #3182): which, the angle it reads (`None`
    /// outside its limits), where it was sent and the check it failed. Its
    /// torque is off; the caller switches the other's off.
    Missed(Miss),
    /// The move leaves the stand's operating range (#3183). Nothing moved.
    Range(super::range::RangeRefusal),
}

impl From<ControlError> for Refused {
    fn from(e: ControlError) -> Self {
        Refused::Control(e)
    }
}

/// Move a stand set up as `stand` to the angles `to`, in the one order
/// a stand moves (math ruling on #3030, Norm 166; Norm 169 on #3039): the
/// rotation turns only with the tilt at 0. If the rotation must turn,
/// the tilt goes to 0 first, then the rotation, then the tilt to `to`;
/// otherwise the tilt alone. Both servos are read and every move is
/// planned before anything moves; a servo in its gap, an angle its
/// limits miss, or a way across the seam refuses the lot. A servo within
/// [`READBACK_DEG`] of where it is to go isn't driven. Each move waits
/// for its servo to stop, checks it arrived and switches its torque off
/// ([`Controller::run_arriving`]); the rotation turns only once the tilt
/// reads within [`REST_DEG`] of level (Norm 200 on #3182). Turner and
/// `timegrapher stand move` both move this way.
pub(crate) fn ordered_move(
    ctl: &mut Controller,
    stand: &Stand,
    ids: Ids,
    to: Angles,
    mode: super::range::Mode,
) -> Result<Vec<Leg>, Refused> {
    let tilt_axis = stand.axis(Role::Tilt);
    let rot_axis = stand.axis(Role::Rotation);
    let tilt_raw = ctl.read(ids.tilt)?;
    let rot_raw = ctl.read(ids.rotation)?;
    let plan = |axis: &Axis, raw: u16, deg: f64| {
        let mv = axis
            .plan(raw, deg)
            .map_err(|e| Refused::Plan(axis.role(), e))?;
        if mv.crosses_seam {
            return Err(Refused::Seam(axis.role()));
        }
        Ok(mv)
    };
    // Both are checked for the gap first, whichever moves.
    for (axis, raw) in [(tilt_axis, tilt_raw), (rot_axis, rot_raw)] {
        if let Reading::Outside {
            past_high_deg,
            short_of_low_deg,
        } = axis.reading(raw)
        {
            return Err(Refused::Plan(
                axis.role(),
                PlanError::Outside {
                    past_high_deg,
                    short_of_low_deg,
                },
            ));
        }
    }
    let rot_mv = plan(rot_axis, rot_raw, to.rotation_deg)?;
    let turns = super::range::rotation_turns(rot_mv.travel_deg());
    if turns {
        let level = plan(tilt_axis, tilt_raw, 0.0)?;
        plan(tilt_axis, level.goal, to.tilt_deg)?;
    } else {
        plan(tilt_axis, tilt_raw, to.tilt_deg)?;
    }
    let steps = super::range::steps(turns, to);
    // Every move keeps to the operating range, from where both read
    // (#3183): planned and checked before anything moves.
    let present = |axis: &Axis, raw: u16| match axis.reading(raw) {
        Reading::Inside { deg } => deg,
        Reading::Outside { .. } => f64::NAN,
    };
    let from = Angles {
        tilt_deg: present(tilt_axis, tilt_raw),
        rotation_deg: present(rot_axis, rot_raw),
    };
    // Each angle as the servo will reach it, inside its limits.
    let placed: Vec<(Role, f64)> = (steps.iter())
        .map(|&(role, deg)| (role, stand.axis(role).limits().place(deg).unwrap_or(deg)))
        .collect();
    super::range::check(from, &placed, mode).map_err(Refused::Range)?;
    let mut legs = Vec::new();
    for (role, deg) in steps {
        let axis = stand.axis(role);
        let id = ids.of(role);
        if role == Role::Rotation {
            // Read afresh: the tilt must still rest level as the rotation
            // starts, whether or not its leg was driven.
            let at_deg = inside(tilt_axis, ctl.read(ids.tilt)?);
            if at_deg.is_none_or(|d| d.abs() > REST_DEG) {
                return Err(Refused::Missed(Miss {
                    role: Role::Tilt,
                    at_deg,
                    goal_deg: 0.0,
                    check: Check::Level,
                }));
            }
        }
        let from_raw = ctl.read(id)?;
        let mv = plan(axis, from_raw, deg)?;
        let driven = !there(&mv);
        let to_raw = if driven {
            ctl.run_arriving(id, &mv, Pace::Turn).map_err(|e| match e {
                ControlError::Missed { at, limp, .. } => Refused::Missed(Miss {
                    role,
                    at_deg: inside(axis, at),
                    goal_deg: mv.to_deg,
                    check: if limp { Check::Rest } else { Check::Held },
                }),
                e => Refused::Control(e),
            })?
        } else {
            from_raw
        };
        legs.push(Leg {
            role,
            from_raw,
            mv,
            to_raw,
            driven,
        });
    }
    Ok(legs)
}

/// Whether a servo planned to make `mv` is already where it is to go:
/// within [`READBACK_DEG`], the drift a reading accepts unflagged. A
/// servo settles a count or two after its torque goes off (Vernon 232,
/// Norm 164 on #3034), so an exact count would make a Redo at dial up
/// tilt the watch to level and back (Vernon 236 on #3038).
fn there(mv: &Move) -> bool {
    mv.travel_deg() <= READBACK_DEG
}

/// The angle raw count `raw` puts a servo set up as `axis` at, `None` in
/// its gap.
fn inside(axis: &Axis, raw: u16) -> Option<f64> {
    match axis.reading(raw) {
        Reading::Inside { deg } => Some(deg),
        Reading::Outside { .. } => None,
    }
}

/// How far a servo set up as `axis` moved from raw count `from` to `to`,
/// degrees, through the one mapping of a reading to an angle; `None`
/// when either reads outside its limits.
fn moved(axis: &Axis, from: u16, to: u16) -> Option<f64> {
    match (axis.reading(from), axis.reading(to)) {
        (Reading::Inside { deg: a }, Reading::Inside { deg: b }) => Some((b - a).abs()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
