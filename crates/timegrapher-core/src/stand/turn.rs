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
//! test makes then happens at 3 Down or 9 Down, about a level axis, and every pose on the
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
//! position, through the ways the reference design holds it, or tilt and
//! rotation angles typed for the stand, taken as given. A stop the limits
//! miss moves nothing, and the refusal names the servo, the angle it needs
//! and the limit nearer it.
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
//! What this doesn't do yet: whether a move
//! shows in a neighbouring station's sound is pre-build check 2 (#3030):
//! if it does, the neighbours' rule joins here.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stop::Stop;

use super::bench::{load_store, Bench, MAX_UNSET_JOG_DEG};
#[cfg(doc)]
use super::controller::ARRIVE_DEG;
use super::controller::{ControlError, Controller, Pace, REST_DEG};
use super::geometry::{
    Angles, Axis, Limits, Move, PlanError, Reading, Role, Stand, StandError, Unreached,
    EDGE_SLACK_DEG,
};
use super::live::Live;
use super::note::Fault;
use super::port;
use super::setup::{angle_words, Pose};
use super::store::{StandId, StandStore};

/// Why a stand can't turn the watch before Set Up is done: never done, or
/// closed with Match still to do after new Which Motor answers (#3563).
const NOT_SET_UP: &str = "the stand isn't set up yet: Set Up was never done, or was closed \
     before Match. Open Set Up and finish Match";

/// Why a stand turns nothing before the person has said it matches its
/// drawing ([`Turner::confirm`]).
const NOT_CONFIRMED: &str = "nobody has said the stand matches its drawing since the app \
     started or last lost track of it";

/// How near 6 Down, and level, a stand that may have been turned past its
/// seam must stand to be asked about, degrees: there its lead is plainly
/// free or wound a whole turn round it, and nowhere else (Norm 262 on
/// #3659).
const ASK_DEG: f64 = 45.0;

/// The furthest from 6 Down a whole-sphere test turns the rotation, either
/// way, degrees: as far as the stand was seen to stay clear (the owner, 14
/// Dec 2026, plan #3198). The reference limits lie inside it; limits kept
/// before them may not.
const CLEAR_DEG: f64 = 200.0;

/// The stands the person has said match their drawing, while the app
/// keeps track of them (plan #3198 step 3, #3184): one confirmation
/// carries across tests and plans until the app restarts, a stand's
/// controller isn't found, a reply is lost, a move doesn't arrive or it may
/// have been turned past its seam by hand.
static CONFIRMED: Mutex<Vec<StandId>> = Mutex::new(Vec::new());

fn confirmed_stands() -> MutexGuard<'static, Vec<StandId>> {
    CONFIRMED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the person has said stand `id` matches its drawing since the
/// app last lost track of it ([`Turner::confirmed`]).
pub(crate) fn confirmed(id: &StandId) -> bool {
    confirmed_stands().contains(id)
}

/// The person has said stand `id` matches its drawing.
pub(crate) fn confirm(id: &StandId) {
    let mut c = confirmed_stands();
    if !c.contains(id) {
        c.push(id.clone());
    }
}

/// The app has lost track of stand `id`: it asks again before it moves.
pub(crate) fn forget(id: &StandId) {
    confirmed_stands().retain(|c| c != id);
}

/// How often the app reads that a stand still rests where it was turned,
/// while its bench listens ([`Turner::still_at`], #3658).
pub const REST_READ_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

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
    /// As a cycled run's visit starts or ends, the same (Norm 262 on
    /// #3415).
    Visit,
    /// As a plan's reading ends, the same (Norm 262 on #3855).
    Measured,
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
    /// The limits don't reach typed angles: the stop, the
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
    /// A servo wasn't where it was sent (Norm 200 on #3182). Both servos'
    /// torque is off.
    Missed(Miss),
    /// Nobody has said the stand matches its drawing since the app last
    /// lost track of it ([`Turner::confirm`]): nothing moves.
    NotConfirmed,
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
            TurnError::Missed(miss) => write!(f, "{miss}"),
            TurnError::NotConfirmed => f.write_str(NOT_CONFIRMED),
        }
    }
}

impl std::error::Error for TurnError {}

impl TurnError {
    /// Whether the app loses track of the stand: any failure but a
    /// refusal made before anything moved, which says nothing about
    /// where the stand is.
    fn loses_track(&self) -> bool {
        !matches!(
            self,
            TurnError::Beyond { .. }
                | TurnError::Stand(StandError::Unreached(_))
                | TurnError::Reading
                | TurnError::NoReading
                | TurnError::NotConfirmed
        )
    }
}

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
    let goal = angle_words(miss.goal_deg);
    // Outside its limits it reads no angle, so none is compared (#3415).
    let Some(at) = miss.at_deg.map(angle_words) else {
        let then = match miss.check {
            Check::Held | Check::Rest => {
                format!("not at {goal} where it was sent, so the stand stopped with its torque off")
            }
            Check::Level => format!(
                "more than {REST_DEG:.0}° from level, so the rotation didn't turn and the stand \
                 stopped with its torque off"
            ),
            Check::Reading => {
                format!("not at {goal} where this position holds it, so no reading starts")
            }
            Check::Visit => {
                format!("not at {goal} where this position holds it, so the visit is left out")
            }
            Check::Measured => {
                format!("not at {goal} where this position holds it, so its measurement isn't used")
            }
        };
        return format!(
            "the stand's {servo} servo is outside its limits, {then}. Jog it back between its \
             limits"
        );
    };
    match miss.check {
        Check::Held => format!(
            "the stand's {servo} servo stopped at {at}, short of {goal}: something may be in \
             its way. The stand stopped with its torque off"
        ),
        Check::Rest => format!(
            "the stand's {servo} servo came to rest at {at}, more than {REST_DEG:.0}° from \
             {goal} where it was sent, so the stand stopped with its torque off"
        ),
        Check::Level => format!(
            "the stand's {servo} servo is at {at}, more than {REST_DEG:.0}° from level, so the \
             rotation didn't turn and the stand stopped with its torque off"
        ),
        Check::Reading => format!(
            "the stand's {servo} servo is at {at}, more than {REST_DEG:.0}° from {goal} where \
             this position holds it, so no reading starts"
        ),
        Check::Visit => format!(
            "the stand's {servo} servo is at {at}, more than {REST_DEG:.0}° from {goal} where \
             this position holds it, so the visit is left out"
        ),
        Check::Measured => format!(
            "the stand's {servo} servo is at {at}, more than {REST_DEG:.0}° from {goal} where \
             this position holds it, so its measurement isn't used"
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

    /// Why the reading is flagged: how far the stand moved while it was
    /// measured, or that it left its limits. None when it isn't flagged.
    pub(crate) fn fault(&self) -> Option<Fault> {
        if !self.flagged() {
            return None;
        }
        let (Some(t), Some(r), Some(off)) = (
            self.tilt_moved_deg,
            self.rotation_moved_deg,
            self.off_plan_deg,
        ) else {
            return Some(Fault::LeftLimits);
        };
        Some(if t.max(r) > READBACK_DEG {
            Fault::Moved {
                deg: t.max(r),
                allowed_deg: READBACK_DEG,
            }
        } else {
            Fault::OffPosition {
                deg: off,
                allowed_deg: REST_DEG,
            }
        })
    }
}

/// Raw counts of both servos as a reading started, or ended.
#[derive(Debug, Clone, Copy)]
struct Start {
    tilt: u16,
    rotation: u16,
}

/// One station's stand, turning the watch through a guided test.
pub struct Turner {
    /// The controller.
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
    /// The stand, once opened by [`Turner::open`]: it turns only once
    /// confirmed ([`Turner::confirm`]). None in core's own tests.
    id: Option<StandId>,
    /// Told what both servos read as it turns (the Stand pane, #3510).
    live: Option<Live>,
    /// Whether the last turn, visit's or reading's read found a servo off
    /// its goal ([`Turner::moved`]).
    slipped: bool,
    /// How many such slips since a visit or a reading last held.
    slips: u32,
}

/// How many slips in a row an unattended run carries on after: a second
/// means something is wrong with the stand, not one knock (#3415).
const SLIPS_CARRIED: u32 = 1;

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
            id: None,
            live: None,
            slipped: false,
            slips: 0,
        }
    }

    /// From now on, tell `live` what both servos read as the stand turns:
    /// read whole once, before its next turn moves anything, then at each
    /// check the turn makes.
    pub fn tell(&mut self, live: Live) {
        self.live = Some(live);
    }

    /// Open the controller of stand `id`, wherever it is plugged in now,
    /// for a test: a move stops part way, its torque off, once `stop` is
    /// set. Moves nothing, and lets both servos go
    /// ([`Controller::let_go`]). Refused when the stand isn't connected,
    /// its settings can't be read, or Set Up hasn't given both servos their
    /// zeros and limits. A refusal names positions in `names`.
    pub fn open(
        id: &StandId,
        stop: Arc<AtomicBool>,
        names: PositionNames,
    ) -> Result<Turner, String> {
        let opened = Turner::open_kept(id, stop, names);
        // Not found, or not answering: unplugged, maybe moved.
        if opened.is_err() {
            forget(id);
        }
        opened
    }

    fn open_kept(
        id: &StandId,
        stop: Arc<AtomicBool>,
        names: PositionNames,
    ) -> Result<Turner, String> {
        let infos = port::list().map_err(|e| e.to_string())?;
        let info = (infos.iter())
            .find(|i| i.has(&id.controller))
            .ok_or_else(|| format!("its controller isn't connected ({})", id.detail()))?;
        let mut bench = Bench::open(Some(&info.port))?;
        // Before anything can refuse (#3655).
        (bench.controller().let_go(&id.bus_ids)).map_err(|e| e.to_string())?;
        let (_, store, unreadable) = load_store();
        let (stand, tilt, rotation) = kept_set_up(&store, unreadable, id)?;
        bench.controller().stop_on(Some(stop));
        let mut t = Turner {
            names,
            id: Some(id.clone()),
            ..Turner::new(bench, stand, tilt, rotation)
        };
        let _ = t.pose();
        Ok(t)
    }

    /// The Stand pane's Details of this stand ([`super::bench::Details`]),
    /// asked of the thread that holds it open, so its port is never
    /// opened twice (#3342). Moves nothing.
    pub fn details(&mut self) -> Result<super::bench::Details, String> {
        self.bench.details([self.tilt_id, self.rotation_id])
    }

    /// Whether the person has said this stand matches its drawing since
    /// the app last lost track of it: until then it turns nothing, and
    /// the app shows [`Turner::pose`] drawn and asks.
    pub fn confirmed(&self) -> bool {
        (self.id.as_ref()).is_none_or(|id| confirmed_stands().contains(id))
    }

    /// The person has said the stand matches its drawing at
    /// [`Turner::pose`], its two manual joints locked and its lead
    /// running free: it turns from now until the app loses track of it.
    /// Read first: one that can't be asked about there, turned past its
    /// seam since it was drawn among them, isn't confirmed.
    pub fn confirm(&mut self) {
        if self.asked_at().is_err() {
            return;
        }
        let ids = [self.tilt_id, self.rotation_id];
        if let Some(id) = &self.id {
            confirm(id);
        }
        self.bench.controller().forget_known(&ids);
    }

    /// Where both servos read now, to draw the stand there and ask.
    /// The app loses track of the stand where one may have been turned by
    /// hand past its encoder's seam, so it asks before it turns it, and
    /// only once it stands at 6 Down ([`ASK_DEG`], #3659).
    pub fn pose(&mut self) -> Result<Pose, String> {
        let read = self.asked_at();
        match read {
            Ok((tilt_deg, rotation_deg)) => Ok(Pose {
                tilt_deg,
                rotation_deg,
            }),
            Err(e) => Err(self.lost(e).to_string()),
        }
    }

    /// [`Turner::pose`]'s two angles, tilt first.
    fn asked_at(&mut self) -> Result<(f64, f64), TurnError> {
        let read = [self.angle(Role::Tilt), self.angle(Role::Rotation)];
        let past = (self.bench.controller()).past(&[self.tilt_id, self.rotation_id]);
        let near = |d: &f64| d.abs() <= ASK_DEG;
        if past && !read.iter().all(|r| r.as_ref().is_ok_and(near)) {
            return Err(ControlError::PastSeam.into());
        }
        let [tilt, rotation] = read;
        Ok((tilt?, rotation?))
    }

    /// `e`, the app's track of the stand lost with it if it loses it.
    fn lost(&self, e: TurnError) -> TurnError {
        if let (true, Some(id)) = (e.loses_track(), &self.id) {
            forget(id);
        }
        e
    }

    /// Where stand `id` holds the watch at `stop`, by the stands'
    /// settings, read without opening its controller: the stand as the
    /// app believes it is, which the Stand pane draws (#3286). None until
    /// Set Up has matched it to the reference design, or where its limits
    /// don't reach `stop`.
    pub fn pose_at(id: &StandId, stop: &Stop) -> Option<Pose> {
        let (_, store, unreadable) = load_store();
        let (stand, _, _) = kept_set_up(&store, unreadable, id).ok()?;
        placed_pose(&stand, stop)
    }

    /// Whether stand `id`, held open by no one, still holds the watch at
    /// `stop`: both servos read now, each within [`REST_DEG`] of the angles
    /// that hold it there, as a cycled run's visit is read (#3658). Opens
    /// its controller and closes it; moves nothing. Refused when the stand
    /// can't be read, or its set-up has no angles for `stop`.
    pub fn still_at(id: &StandId, stop: &Stop) -> Result<bool, String> {
        let read = super::bench::details(id)?;
        let planned = Turner::pose_at(id, stop).ok_or(NOT_SET_UP)?;
        Ok(rests_at(read.pose(), planned))
    }

    /// Whether stand `id` can't turn the watch in a test, as Set Up isn't
    /// done, read from the stands' settings without opening its controller,
    /// by the check [`Turner::open`] makes. Start Plan is greyed by it
    /// (#3107). False when the settings can't be read: the test's own
    /// refusal says so.
    pub fn unready(id: &StandId) -> bool {
        let (_, store, unreadable) = load_store();
        unready_in(&store, unreadable.is_some(), id)
    }

    /// Whether stand `id` can hold the watch at every one of `stops`, no
    /// further than [`CLEAR_DEG`] from 6 Down, by the stands' settings,
    /// read without opening its controller. Else why not, positions in
    /// `names`: for the first stop it misses, the servo, the angle it needs
    /// and the limit, in the words of a turn it refuses.
    // #3064's next step, the whole-sphere test in the app, calls this.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn reaches(
        id: &StandId,
        stops: &[Stop],
        names: PositionNames,
    ) -> Result<(), String> {
        let (_, store, unreadable) = load_store();
        reaches_in(&store, unreadable, id, stops, names)
    }

    /// The test's turn step: [`Turner::turn_to_stop`] to any stop, a named
    /// position among them, its refusal worded in the user's position
    /// names.
    pub fn turn(&mut self, stop: impl Into<Stop>) -> Result<(), String> {
        let names = self.names;
        if !self.confirmed() {
            return Err(TurnError::NotConfirmed.to_string());
        }
        let turned = self.turn_to_stop(&stop.into());
        self.slipped = matches!(turned, Err(TurnError::Missed(_)));
        turned
            .map(|_| ())
            .map_err(|e| self.lost(e).in_names(names).to_string())
    }

    /// Whether the last turn or read of a visit or reading failed because a
    /// servo was found off where it was sent, rather than one that couldn't
    /// be driven or read.
    pub fn moved(&self) -> bool {
        self.slipped
    }

    /// Whether an unattended run carries on after the failure just given,
    /// its stand turning on with nobody asked (the owner's pick on #3415,
    /// which changes #3184 for these runs): only after a slip
    /// ([`Turner::moved`]), the first since a visit or reading held, with
    /// both servos read inside their limits now. A slip isn't a lost angle,
    /// and the next turn is checked on arrival as any is.
    pub fn carries_on(&mut self) -> bool {
        if !std::mem::take(&mut self.slipped) {
            return false;
        }
        self.slips += 1;
        if self.slips > SLIPS_CARRIED {
            return false;
        }
        // The pose loses track of it again where it isn't to be turned.
        self.id.iter().for_each(confirm);
        self.pose().is_ok() && self.confirmed()
    }

    /// A reading starts ([`Turner::begin_reading`]). One that fails to
    /// start can't be read back, so [`Turner::reading_ends`] flags it.
    pub fn reading_starts(&mut self) -> Result<(), String> {
        let begun = self.begin_reading();
        self.slipped = matches!(begun, Err(TurnError::Missed(_)));
        begun.map_err(|e| self.lost(e).to_string())
    }

    /// The reading ends ([`Turner::end_reading`]): its fault when it is
    /// flagged, None when both servos held. A reading that couldn't be
    /// read back is flagged too: the stand may have moved during it.
    pub fn reading_ends(&mut self) -> Option<Fault> {
        match self.end_reading() {
            Ok(r) => {
                // A flagged read-back is a stand that moved or isn't where
                // it was sent: a miss, as at the reading's start (Norm 231).
                if let (true, Some(id)) = (r.flagged(), &self.id) {
                    forget(id);
                }
                r.fault()
            }
            Err(e) => Some(Fault::NotReadBack {
                why: self.lost(e).to_string(),
            }),
        }
    }

    /// The reading of a test nobody watches, a plan's, ends (Norm 262 on
    /// #3855): judged in place as a visit is ([`Turner::visit_ends`]). A
    /// drift that ends in place gives its fault, and the stand isn't asked
    /// about; else why nothing of the reading may be used. `whole`, not one
    /// given up part way: one that held means the next slip is again a
    /// single one ([`Turner::carries_on`]).
    pub fn reading_held(&mut self, whole: bool) -> Result<Option<Fault>, String> {
        let read = match (self.reading.take(), self.at.clone()) {
            (Some(start), Some((position, planned))) => self
                .in_place(planned, Check::Measured)
                .map(|end| self.read_back(position, planned, start, end)),
            _ => Err(TurnError::NoReading),
        };
        self.slipped = matches!(read, Err(TurnError::Missed(_)));
        let back = read.map_err(|e| self.lost(e).to_string())?;
        if whole {
            self.slips = 0;
        }
        Ok(back.fault())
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
        // Tried again at the next turn if it fails: only the pane waits.
        if let Some(live) = self.live.as_ref() {
            if !self.bench.controller().followed() {
                let _ = self.bench.follow([self.tilt_id, self.rotation_id], live);
            }
        }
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

    /// The angles that hold the watch at `stop`: a named position's
    /// through [`Stand::angles`] (the first way the limits reach); typed
    /// angles as typed. [`ordered_move`] takes each into the limits, give
    /// or take whole turns, or refuses.
    fn target(&self, stop: &Stop) -> Result<Angles, TurnError> {
        target(&self.stand, stop)
    }

    /// The moves to `stop`, made in order by [`ordered_move`]: the angles
    /// both servos read after, and the angles planned.
    fn legs(&mut self, stop: &Stop) -> Result<(Angles, Angles), TurnError> {
        let tilt = self.bench.controller().read_known(self.tilt_id)?;
        let rotation = self.bench.controller().read_known(self.rotation_id)?;
        // Both read inside, and the limits reach a named position, before
        // anything moves; [`ordered_move`] checks every stop the same way.
        if let Some(p) = stop.position() {
            self.stand.plan(tilt, rotation, p)?;
        }
        let to = self.target(stop)?;
        let ids = Ids {
            tilt: self.tilt_id,
            rotation: self.rotation_id,
        };
        let legs = (self.bench.ordered_move(&self.stand, ids, to)).map_err(|e| match e {
            Refused::Plan(role, e) => match (stop.position(), e) {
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
        })?;
        self.keep_loads(ids, &legs);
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

    /// Keep the heaviest load of each servo a finished turn's `legs` drove,
    /// and the turn's line for the app's log (#3537).
    fn keep_loads(&self, ids: Ids, legs: &[Leg]) {
        let Some(live) = &self.live else {
            return;
        };
        let driven = || legs.iter().filter(|l| l.driven);
        let moves: Vec<String> = driven()
            .map(|l| {
                let axis = self.stand.axis(l.role);
                let at = |raw| inside(axis, raw).map_or("?".into(), angle_words);
                format!(
                    "{} {} to {}, heaviest load {:.1}%",
                    role_name(l.role),
                    at(l.from_raw),
                    at(l.to_raw),
                    l.heaviest_pct
                )
            })
            .collect();
        if moves.is_empty() {
            return;
        }
        let stand = (self.id.as_ref()).map_or(String::new(), |id| format!(" ({})", id.detail()));
        let line = format!("stand turned{stand}: {}", moves.join("; "));
        live.turned(driven().map(|l| (ids.of(l.role), l.heaviest_pct)), line);
    }

    /// The angle the servo playing `role` reads now.
    fn angle(&mut self, role: Role) -> Result<f64, TurnError> {
        let id = self.id(role);
        let raw = self.bench.controller().read(id)?;
        if !self.bench.controller().know(id, raw, [raw; 2]) {
            self.id.iter().for_each(forget);
        }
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
        self.reading = Some(self.in_place(planned, Check::Reading)?);
        Ok(())
    }

    /// Both servos read now, each within [`REST_DEG`] of the angles
    /// `planned` that hold the watch where it was turned; else the miss,
    /// as `check`.
    fn in_place(&mut self, planned: Angles, check: Check) -> Result<Start, TurnError> {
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
                    check,
                }));
            }
        }
        Ok(start)
    }

    /// Both servos read as a cycled run's visit starts or ends, each in
    /// place or the visit is left out (Norm 262 on #3415): against the
    /// planned angles alone, as the turn's arrival is, so a drift that
    /// ends in place keeps it.
    fn visit_read(&mut self) -> Result<(), String> {
        let read = match self.at.clone() {
            Some((_, planned)) => self.in_place(planned, Check::Visit).map(|_| ()),
            None => Err(TurnError::NoReading),
        };
        self.slipped = matches!(read, Err(TurnError::Missed(_)));
        read.map_err(|e| self.lost(e).to_string())
    }

    /// A cycled run's visit starts to be measured, its Settle over.
    pub fn visit_starts(&mut self) -> Result<(), String> {
        self.visit_read()
    }

    /// The visit ends, before anything drives the stand. One that held
    /// means the next slip is again a single one ([`Turner::carries_on`]).
    pub fn visit_ends(&mut self) -> Result<(), String> {
        self.visit_read()?;
        self.slips = 0;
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
        let end = Start {
            tilt: self.bench.controller().read(self.tilt_id)?,
            rotation: self.bench.controller().read(self.rotation_id)?,
        };
        Ok(self.read_back(position, planned, start, end))
    }

    /// The reading in `position`, planned at `planned`: both servos' raw
    /// counts as it started and as it ended.
    fn read_back(&self, position: Stop, planned: Angles, start: Start, end: Start) -> ReadBack {
        let tilt_axis = self.stand.axis(Role::Tilt);
        let rot_axis = self.stand.axis(Role::Rotation);
        // Against the planned angles, not only the start (Norm 200 on #3182).
        let off = |axis: &Axis, raw: u16, deg: f64| inside(axis, raw).map(|d| (d - deg).abs());
        let off_plan_deg = off(tilt_axis, end.tilt, planned.tilt_deg)
            .zip(off(rot_axis, end.rotation, planned.rotation_deg))
            .map(|(t, r)| t.max(r));
        ReadBack {
            position,
            tilt_moved_deg: moved(tilt_axis, start.tilt, end.tilt),
            rotation_moved_deg: moved(rot_axis, start.rotation, end.rotation),
            off_plan_deg,
        }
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
/// (`unreadable`), as [`Turner::open`] refuses.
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

/// Stand `id` as `store` keeps it, once Set Up has given both servos
/// their zeros and limits: its geometry, and its tilt and rotation
/// servos' bus IDs.
fn set_up(store: &StandStore, id: &StandId) -> Result<(Stand, u8, u8), &'static str> {
    let kept = store.get(id).filter(|k| k.set_up()).ok_or(NOT_SET_UP)?;
    let stand = kept.stand().ok_or(NOT_SET_UP)?;
    Ok((stand, kept.tilt.bus_id, kept.rotation.bus_id))
}

/// [`Turner::unready`] in the stands' settings `store`, as read, and
/// whether they couldn't be read (`unreadable`).
fn unready_in(store: &StandStore, unreadable: bool, id: &StandId) -> bool {
    !unreadable && set_up(store, id).is_err()
}

/// [`Turner::reaches`] in the stands' settings `store`, as read, or why
/// they couldn't be (`unreadable`).
fn reaches_in(
    store: &StandStore,
    unreadable: Option<String>,
    id: &StandId,
    stops: &[Stop],
    names: PositionNames,
) -> Result<(), String> {
    let (stand, _, _) = kept_set_up(store, unreadable, id)?;
    (stops.iter()).try_for_each(|stop| reach_clear(&stand, stop, names))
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
fn beyond(stop: &Stop, role: Role, deg: f64, limits: Limits) -> TurnError {
    TurnError::Beyond {
        stop: stop.clone(),
        role,
        need_deg: deg,
        limits,
    }
}

/// Where `stand` holds the watch at `stop`: a named position by its
/// geometry, typed angles as typed.
/// Where `stand` holds the watch at `stop`: each angle placed inside its
/// servo's limits, as [`Axis::plan`] places it (typed rotation 450° is
/// held at 90°), and `None` where the turn is refused or an angle falls
/// in the gap (Norm 248 on #3290).
fn placed_pose(stand: &Stand, stop: &Stop) -> Option<Pose> {
    reach(stand, stop).ok()?;
    let a = target(stand, stop).ok()?;
    Some(Pose {
        tilt_deg: stand.axis(Role::Tilt).limits().place(a.tilt_deg)?,
        rotation_deg: stand.axis(Role::Rotation).limits().place(a.rotation_deg)?,
    })
}

/// Whether a stand whose servos read `at` (`None`: one is outside its
/// limits) rests where `planned` has it, each within [`REST_DEG`].
pub fn rests_at(at: Option<Pose>, planned: Pose) -> bool {
    at.is_some_and(|at| within(at, planned, REST_DEG))
}

/// How far a stand followed as it turns may turn from one look at it to
/// the next, degrees: two of Set Up's steps, each at most
/// [`MAX_UNSET_JOG_DEG`], where a look missed one, and the rest a servo
/// settles by. A turn between positions takes about a second over it.
const FOLLOWED_DEG: f64 = 2.0 * MAX_UNSET_JOG_DEG + REST_DEG;
/// Two named positions are never one look apart: the nearest are 45° apart.
const _: () = assert!(FOLLOWED_DEG < 45.0);

/// Whether a stand last seen at `before` and now at `now` was followed
/// from one to the other. If so, a picture of it on the way can stay until
/// the next is drawn; if not, as after a turn nothing drew, that picture
/// is of another position (#3707).
pub fn followed(before: Pose, now: Pose) -> bool {
    within(before, now, FOLLOWED_DEG)
}

fn within(a: Pose, b: Pose, deg: f64) -> bool {
    (a.tilt_deg - b.tilt_deg).abs() <= deg && (a.rotation_deg - b.rotation_deg).abs() <= deg
}

fn target(stand: &Stand, stop: &Stop) -> Result<Angles, TurnError> {
    match stop {
        Stop::Position(p @ Position::Typed(_)) => Ok(crate::stand::geometry::ways(*p)[0]),
        Stop::Position(p) => (stand.angles(*p)).map_err(|u| StandError::Unreached(u).into()),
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

/// Whether `stand`'s limits reach typed angles `stop`, give or take
/// whole turns, as [`ordered_move`] plans them: the rotation first, then
/// the tilt, the first a limit misses refused as a turn to it is
/// ([`TurnError::Beyond`]). A named position is the
/// turn's to check, against where the stand is then.
fn reach(stand: &Stand, stop: &Stop) -> Result<(), TurnError> {
    let Stop::Typed {
        tilt_deg,
        rotation_deg,
        ..
    } = stop
    else {
        return Ok(());
    };
    for (role, deg) in [(Role::Rotation, *rotation_deg), (Role::Tilt, *tilt_deg)] {
        let limits = stand.axis(role).limits();
        if limits.place(deg).is_none() {
            return Err(beyond(stop, role, deg, limits));
        }
    }
    Ok(())
}

/// Why `stand` can't hold the watch at `stop`, a named position or typed
/// angles, or not with the rotation within [`CLEAR_DEG`] of 6 Down;
/// positions in `names`.
fn reach_clear(stand: &Stand, stop: &Stop, names: PositionNames) -> Result<(), String> {
    let refused = |e: TurnError| e.in_names(names).to_string();
    reach(stand, stop).map_err(refused)?;
    if let Some(p) = stop.position() {
        (stand.angles(p)).map_err(|u| refused(beyond(stop, u.role, u.need_deg, u.limits)))?;
    }
    match placed_pose(stand, stop) {
        Some(at) if at.rotation_deg.abs() > CLEAR_DEG => Err(format!(
            "the stand would turn to {} for {}, and this test goes no further than {CLEAR_DEG}° \
             from {}: run Set Up again",
            angle_words(at.rotation_deg),
            stop.short_in(names),
            Position::H12.short_in(names)
        )),
        _ => Ok(()),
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
    /// The heaviest load the servo read on its way, %; 0 when not driven.
    pub(crate) heaviest_pct: f64,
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
/// reads within [`REST_DEG`] of level (Norm 200 on #3182), and once every
/// move is made both servos must rest within [`REST_DEG`] of `to`. Turner and
/// `timegrapher stand move` both move this way.
pub(crate) fn ordered_move(
    ctl: &mut Controller,
    stand: &Stand,
    ids: Ids,
    to: Angles,
) -> Result<Vec<Leg>, Refused> {
    let tilt_axis = stand.axis(Role::Tilt);
    let rot_axis = stand.axis(Role::Rotation);
    let tilt_raw = ctl.read_known(ids.tilt)?;
    let rot_raw = ctl.read_known(ids.rotation)?;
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
    let mut steps: Vec<(Role, f64)> = Vec::new();
    if there(&rot_mv) {
        plan(tilt_axis, tilt_raw, to.tilt_deg)?;
    } else {
        let level = plan(tilt_axis, tilt_raw, 0.0)?;
        plan(tilt_axis, level.goal, to.tilt_deg)?;
        steps.push((Role::Tilt, 0.0));
        steps.push((Role::Rotation, to.rotation_deg));
    }
    steps.push((Role::Tilt, to.tilt_deg));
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
        let from_raw = ctl.read_known(id)?;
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
            heaviest_pct: if driven { ctl.heaviest_pct() } else { 0.0 },
        });
    }
    // Every leg arrived, but the rotation is limp while the tilt moves
    // after it, and can slip then: both must rest at `to` (#3415).
    for (axis, deg) in [(tilt_axis, to.tilt_deg), (rot_axis, to.rotation_deg)] {
        let at_deg = inside(axis, ctl.read_known(ids.of(axis.role()))?);
        let goal_deg = axis.limits().place(deg).unwrap_or(deg);
        if at_deg.is_none_or(|d| (d - goal_deg).abs() > REST_DEG) {
            return Err(Refused::Missed(Miss {
                role: axis.role(),
                at_deg,
                goal_deg,
                check: Check::Rest,
            }));
        }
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
/// when either reads outside its limits. The shorter way round: knocked
/// across the gap, it reads near its other limit, almost a turn away
/// (#3855). As the gap is over [`READBACK_DEG`], such a move still flags.
fn moved(axis: &Axis, from: u16, to: u16) -> Option<f64> {
    match (axis.reading(from), axis.reading(to)) {
        (Reading::Inside { deg: a }, Reading::Inside { deg: b }) => {
            let d = (b - a).abs();
            Some(d.min(360.0 - d))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
