//! One stand controller's servos, driven safely: every move starts from
//! where the servo is, ends with its torque off, and never crosses the
//! encoder's seam; whatever goes wrong, and when the controller is
//! dropped, the torque goes off where the stand is (#3030, "What never
//! happens").
//!
//! **The seam.** A servo in position mode goes to a goal count the short
//! way along 0 to 4095, never across 4095 to 0. So a move whose way
//! inside the limits crosses that seam can't be sent as a goal: it would
//! go round the other way, through the gap. [`Controller::run`] refuses
//! such a move, and [`Controller::centre_seam`] puts the seam in the
//! middle of the gap with the servo's own recentring (the ST table,
//! address 40, "calibrate any current position to 2048"), after which no
//! move crosses it. Set Up does that once a servo's limits are known.
//!
//! **Following** (#3099, [`super::wind`]). Every servo named by
//! [`Controller::follow`] is followed for as long as the controller is
//! open: each read of its position goes through its [`Follower`], the
//! other servos are read at each poll of a move, and an owner with
//! nothing to do calls [`Controller::follow_now`] each [`ARRIVAL_POLL`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
#[cfg(not(test))]
use std::time::{SystemTime, UNIX_EPOCH};

use super::feetech::{self, Bus, Torque, MAX_POSITION};
use super::geometry::{self, Axis, Move, PlanError, Reading};
use super::port::{self, ControllerInfo, PortError, Stream};
use super::wind::{Follower, Stamp};
#[path = "progress.rs"]
mod progress;
use progress::Progress;

/// How often a moving servo is asked whether it has arrived.
pub(crate) const ARRIVAL_POLL: Duration = Duration::from_millis(20);

/// How long a move may take before its torque goes off and it is called
/// failed. A guard, not a measurement: over twice a whole turn at
/// [`TURN_DEG_PER_S`], the slowest a move goes, so a move of most of a
/// turn has room to speed up and slow down. Set Up's jogs go at the
/// servo's top speed ([`Pace::Top`]).
pub(crate) const MOVE_TIMEOUT: Duration = Duration::from_secs(30);

/// The most a turn between positions turns a servo in a second, degrees
/// (#3061): a twelfth of a turn, so a half turn with a watch in the clamp
/// takes about 6 s. Not a setting: #3030 has none.
pub(crate) const TURN_DEG_PER_S: f64 = 30.0;

/// The longest a guarded step ([`Pace::Guarded`]) may take to arrive,
/// from its torque going on, before its torque goes off and it is called
/// stalled (Norm 201 on #3099): a step into a taut tilt cable never
/// arrives, and mustn't pull at stall torque for [`MOVE_TIMEOUT`].
pub(crate) const GUARDED_ARRIVE_MAX: Duration = Duration::from_millis(300);

/// The largest guarded step, degrees (Norm 201 on #3099): no more than a
/// held Slow jog goes in a person's reaction time (about 0.5 s at 2°/s),
/// as one step can't be stopped part way.
pub(crate) const GUARDED_STEP_MAX_DEG: f64 = 1.0;

// A guarded step at the turn speed, three polls to see it arrive and one
// lost reply fit inside the time it has (Norm 201, as Norm 202 amended
// it): a stall is called a poll and a reply early, so a healthy step is
// seen to arrive before one can be.
const _: () = assert!(
    GUARDED_STEP_MAX_DEG / TURN_DEG_PER_S
        + 3.0 * ARRIVAL_POLL.as_secs_f64()
        + ARRIVAL_POLL.as_secs_f64()
        + port::REPLY_TIMEOUT.as_secs_f64()
        <= GUARDED_ARRIVE_MAX.as_secs_f64()
);

// Twice a whole turn at the turn speed fits in the move timeout.
const _: () = assert!(2.0 * 360.0 / TURN_DEG_PER_S <= MOVE_TIMEOUT.as_secs() as f64);

/// How far, in counts, a servo may read from where this controller left
/// it and still be taken as untouched since, its turn count known
/// (#3056): a servo settles a count or two after its torque goes off
/// (Vernon 232, Norm 164 on #3034). Further, it is made to forget its
/// turns before it is driven.
pub(crate) const LEFT_COUNTS: u16 = 3;

/// How many times one command to a servo is sent before a move gives up
/// on it, when its reply goes missing or comes garbled (#3059: one
/// dropped reply ended a wiggle, and three tries a minute later all
/// worked). Reads and the move's own writes (goal, torque on and off) are
/// sent again; each does the same whether it landed or not. A forget of
/// the turns has its own tries ([`FORGET_TRIES`]). Hours of unattended
/// turns in a test plan (#3062) need it.
pub(crate) const REPLY_TRIES: u32 = 3;

/// How long a servo whose torque has just gone off is read, until two
/// readings [`ARRIVAL_POLL`] apart agree: a tilt servo under a watch head
/// sags (#3059: about 10 counts), so the count it rests on is read after,
/// not at arrival. A guard, not a measurement: the bench session is to
/// time a real sag.
pub(crate) const SAG_WAIT: Duration = Duration::from_millis(500);

/// How far from its goal a servo may stop, under torque, and have
/// arrived, degrees (Norm 200 on #3182, check 1): read after the moving
/// flag clears and two reads agree, before the torque goes off. About 11
/// counts: far above a servo's holding error, far below a real
/// obstruction. A servo stopped further off (a stall against something,
/// a lost step, a goal not reached) hasn't arrived.
pub(crate) const ARRIVE_DEG: f64 = 1.0;

/// How far from its goal a servo may rest once limp and settled after
/// [`SAG_WAIT`], degrees (Norm 200 on #3182, check 2): a tilt servo under
/// a watch head sags about 0.9° (#3059), with room. The same bound names
/// where the stand is for a reading, and a rotation leg starts only with
/// the tilt this close to level.
pub(crate) const REST_DEG: f64 = 2.0;

/// The margin, degrees, the stand's operating range keeps from every
/// state the cable model hasn't shown to be stable: its stop states pass
/// the overshoot test over this much each way (Norm 200 on #3183,
/// issuecomment-7667879601). One definition: #3183's operating range
/// takes it from here, or puts its own at this path.
pub const RANGE_MARGIN_DEG: f64 = 2.0;

// A servo that has arrived also rests: a limp sag only adds to it. A
// stand at rest anywhere inside REST_DEG is inside the margin the cable
// model validated (Norm 200 on #3182).
const _: () = assert!(ARRIVE_DEG <= REST_DEG);
const _: () = assert!(REST_DEG <= RANGE_MARGIN_DEG);

/// How many times a servo is asked to forget its turns before a move
/// gives up: a lost reply or packet mustn't end it, as the correction it
/// writes back is kept only while the controller is open.
const FORGET_TRIES: u32 = 3;

/// What went wrong driving a stand.
#[derive(Debug)]
pub(crate) enum ControlError {
    /// The original failure and a release we could not confirm.
    Release { id: u8, cause: Box<ControlError> },
    /// A release itself reported a fault while another failure was
    /// already being handled.
    CleanupFault {
        cause: Box<ControlError>,
        fault: feetech::Error,
    },
    /// A servo did not reply to the scan before a move.
    Silent { id: u8 },
    /// The position reported in this move disagrees with its tracking.
    TrackingLost { id: u8 },
    /// The followed rotation and the one named by the raw count are
    /// a turn apart. A known wind must not be silently renumbered.
    WrongTurn,
    /// The last good wind is still known but the latest raw sample
    /// was too far from it to follow.
    DroppedRotation,
    /// The same followed turn cannot be established for a reading.
    ReadingUntracked,
    /// Talking to the servo failed.
    Bus(feetech::Error),
    /// The servo read a count outside one turn.
    BadReading { id: u8, value: i16 },
    /// The move's way inside the limits crosses the encoder's seam.
    CrossesSeam { id: u8 },
    /// The servo hadn't stopped within [`MOVE_TIMEOUT`].
    NotArrived { id: u8 },
    /// The servo reads in the gap: nothing moves until it is jogged back.
    Outside {
        id: u8,
        past_high_deg: f64,
        short_of_low_deg: f64,
    },
    /// After recentring, the seam still isn't in the gap.
    SeamNotInGap { id: u8 },
    /// The move was stopped part way ([`Controller::stop_on`]): the
    /// servo's torque is off where it stood.
    Stopped { id: u8 },
    /// A planned leg stopped progressing (#3142), or
    /// a guarded step didn't arrive within [`GUARDED_ARRIVE_MAX`], or the
    /// servo reported a fault: its torque is off where it stood (Norm 201).
    Stalled { id: u8 },
    /// The servo stopped away from its goal ([`Controller::run_arriving`],
    /// Norm 200 on #3182): `at` is the count it reads, `goal` the count it
    /// was sent to; `limp` when it was found once its torque was off and
    /// it had settled ([`REST_DEG`]), else under torque ([`ARRIVE_DEG`]).
    /// Its torque is off where it stands.
    Missed {
        id: u8,
        at: u16,
        goal: u16,
        limp: bool,
    },
}

impl std::fmt::Display for ControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ControlError::Release { id, cause } => f.write_str(&feetech::release_error(cause, *id)),
            ControlError::CleanupFault { cause, fault } => {
                write!(f, "{cause}. During release, {fault}")
            }
            ControlError::Silent { id } => write!(f, "no servo answers to bus ID {id}"),
            ControlError::TrackingLost { id } => {
                write!(f, "lost track of the position of bus ID {id}")
            }
            ControlError::WrongTurn => {
                write!(f, "the tracked rotation is outside the stand's limits")
            }
            ControlError::DroppedRotation => {
                write!(f, "the last rotation reading changed too fast to follow")
            }
            ControlError::ReadingUntracked => write!(
                f,
                "the stand lost track of the rotation before the reading was checked"
            ),
            ControlError::Bus(e) => write!(f, "{e}"),
            ControlError::BadReading { id, value } => {
                write!(f, "servo on bus ID {id} read {value}, outside one turn")
            }
            ControlError::CrossesSeam { id } => write!(
                f,
                "servo on bus ID {id} would pass its encoder's seam: set up its limits first"
            ),
            ControlError::NotArrived { id } => {
                write!(f, "servo on bus ID {id} didn't stop moving in time")
            }
            ControlError::Outside { id, .. } => write!(
                f,
                "servo on bus ID {id} is outside its limits: jog it back between them"
            ),
            ControlError::SeamNotInGap { id } => write!(
                f,
                "servo on bus ID {id}: recentring didn't put its encoder's seam in the gap"
            ),
            ControlError::Stopped { id } => {
                write!(f, "servo on bus ID {id} was stopped before it arrived")
            }
            ControlError::Stalled { id } => {
                write!(f, "servo on bus ID {id} stalled before it arrived")
            }
            ControlError::Missed { id, at, goal, .. } => write!(
                f,
                "servo on bus ID {id} stopped at count {at}, not at count {goal} where it was \
                 sent: its torque is off where it stands"
            ),
        }
    }
}

impl ControlError {
    /// A leg and the enclosing move can both try to release the same
    /// servo. The caller needs one warning per affected ID.
    fn reports_release(&self, id: u8) -> bool {
        match self {
            Self::Release { id: other, cause } => *other == id || cause.reports_release(id),
            Self::CleanupFault { cause, .. } => cause.reports_release(id),
            Self::Bus(feetech::Error::Release { id: other, .. }) => *other == id,
            _ => false,
        }
    }

    /// A failed release must not replace the original error, or hide a
    /// new fault bit returned in the reply to the off command.
    fn unconfirmed(self, id: u8, off: feetech::Error) -> Self {
        let cause = match off {
            fault @ feetech::Error::Fault { .. } => Self::CleanupFault {
                cause: Box::new(self),
                fault,
            },
            _ => self,
        };
        if cause.reports_release(id) {
            return cause;
        }
        Self::Release {
            id,
            cause: Box::new(cause),
        }
    }
}

impl std::error::Error for ControlError {}

impl From<feetech::Error> for ControlError {
    fn from(e: feetech::Error) -> Self {
        ControlError::Bus(e)
    }
}

pub(crate) type Result<T> = std::result::Result<T, ControlError>;

/// How fast a move turns its servo: written before every move, as a
/// servo keeps the last speed written to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pace {
    /// [`TURN_DEG_PER_S`]: a move to a position or an angle, with a watch
    /// in the clamp (a test's turns, `timegrapher stand move`, the move to
    /// the limits' middle when the seam is centred).
    Turn,
    /// The servo's top speed: Set Up's steps of a few degrees (jog, free
    /// step, sway, wiggle), whose own pace comes from how often they step
    /// ([`super::setup::Speed`]).
    Top,
    /// [`TURN_DEG_PER_S`], with the stall stop (Norm 201 on #3099): a step
    /// of at most [`GUARDED_STEP_MAX_DEG`] that must arrive within
    /// [`GUARDED_ARRIVE_MAX`] with no fault bit, else its torque goes off
    /// and it has stalled. Set Up's Reach step, and the rotation's jogs
    /// while its cable wind isn't known.
    Guarded,
}

/// The rotation that must still be followed before a command can be
/// sent, including while the tilt goes level (#3176).
#[derive(Clone, Copy)]
pub(super) struct Tracking {
    pub(super) rotation: u8,
    pub(super) epoch: u32,
    pub(super) base: i64,
    pub(super) axis: Axis,
    /// Only for a jog back from the adjacent gap. Never a test move.
    pub(super) returning_from: Option<i64>,
}

impl Tracking {
    fn current_at(self, servos: &[(u8, Option<Follower>)], now: Stamp) -> bool {
        matches!(self.inside_at(servos, now), Ok(Some(true)))
    }

    /// The encoder alone cannot distinguish full turns. A dropped
    /// reading must not borrow the last good sample's winding either.
    fn inside_at(self, servos: &[(u8, Option<Follower>)], now: Stamp) -> Result<Option<bool>> {
        let Some(f) = Controller::follower_at(servos, self.rotation, now) else {
            return Ok(None);
        };
        if f.epoch() != self.epoch {
            return Ok(None);
        }
        if f.dropped() {
            return Err(ControlError::DroppedRotation);
        }
        Ok(Some(
            self.axis
                .wind_inside(f.counts() - self.base, self.returning_from),
        ))
    }

    /// A lapse alone need not prevent a tilt-only move. A known
    /// wrong turn or a rejected sample invalidates the plan itself.
    pub(super) fn check_turn(self, ctl: &Controller) -> Result<()> {
        if self.inside_at(&ctl.followed, ctl.clock.peek())? == Some(false) {
            return Err(ControlError::WrongTurn);
        }
        Ok(())
    }

    /// Both ends of a reading must still use the turn's original zero.
    pub(super) fn reading_inside(self, ctl: &Controller) -> Result<bool> {
        self.inside_at(&ctl.followed, ctl.clock.peek())?
            .ok_or(ControlError::ReadingUntracked)
    }

    pub(super) fn current(self, ctl: &Controller) -> bool {
        self.current_at(&ctl.followed, ctl.clock.peek())
    }
}

/// Writes that prepare or start a move. Even a goal at the present
/// position enables torque (#3056).
#[derive(Clone, Copy)]
enum DriveWrite {
    Goal(u16),
    Enable,
}

/// One controller and the servos on its bus.
pub(crate) struct Controller {
    bus: Bus<Stream>,
    /// How many times [`Controller::again`] sends a command: one in a
    /// guarded step's poll loop, where a lost reply is a stall (Norm 202),
    /// else [`REPLY_TRIES`].
    tries: u32,
    /// Servos this controller has sent a command to: the ones whose
    /// torque goes off on [`Controller::release`] and on drop.
    touched: Vec<u8>,
    /// Set to stop a move part way ([`Controller::stop_on`]).
    stop: Option<Arc<AtomicBool>>,
    /// Where this controller last left each servo it drove or recentred,
    /// with its turns known: the count read then.
    left: Vec<(u8, u16)>,
    /// The correction each servo had before a forget of its turns that
    /// didn't finish: written back, not read afresh, on the next try, as
    /// the one read then may be the recentre's (Norm 174 on #3052).
    kept: Vec<(u8, u16)>,
    /// The servos followed ([`Controller::follow`]), each with its
    /// follower once it has been read.
    followed: Vec<(u8, Option<Follower>)>,
    /// The move under way: the servo, the count it started from and its
    /// goal.
    driving: Option<(u8, u16, u16)>,
    /// Set before the first holding goal, cleared before release.
    progress: Option<Progress>,
    /// A planned move has a specific stand. Do not release other stands
    /// sharing its controller, even when they are also being followed.
    pair: Option<[u8; 2]>,
    clock: Clock,
    #[cfg(test)]
    stalled_after: Option<Duration>,
    #[cfg(test)]
    wake_late: Option<Duration>,
    #[cfg(test)]
    slow_reply: Option<(u8, bool, Duration)>,
    /// Before the nth drive write the simulated clock jumps by this much.
    #[cfg(test)]
    pub(super) delay_write: Option<(usize, Duration)>,
    /// A hand turn between the first reading and the move's own plan.
    #[cfg(test)]
    pub(super) drift_before_plan: Option<(port::SharedSim, Duration, u16)>,
}

/// The time reads are taken at. In this crate's tests it moves only at
/// each pause of the controller ([`Controller::pause`]) and when a test
/// lets time pass ([`Controller::skip`]), so a test follows a hand turn at
/// a speed it chooses and no loaded test runner makes a gap.
#[derive(Debug)]
struct Clock {
    #[cfg(not(test))]
    start: Instant,
    #[cfg(test)]
    now: Duration,
    /// How far the test's wall clock is ahead of its steady one.
    #[cfg(test)]
    wall_ahead: Duration,
}

impl Clock {
    fn new() -> Self {
        Clock {
            #[cfg(not(test))]
            start: Instant::now(),
            #[cfg(test)]
            now: Duration::ZERO,
            #[cfg(test)]
            wall_ahead: Duration::ZERO,
        }
    }

    /// The time now by both clocks, without moving it.
    fn peek(&self) -> Stamp {
        #[cfg(not(test))]
        return Stamp {
            mono: self.start.elapsed(),
            wall: (SystemTime::now().duration_since(UNIX_EPOCH)).unwrap_or_default(),
        };
        #[cfg(test)]
        Stamp {
            mono: self.now,
            wall: self.now + self.wall_ahead,
        }
    }

    /// A pause of `d` passed.
    fn paused(&mut self, _d: Duration) {
        #[cfg(test)]
        {
            self.now += _d;
        }
    }
}

impl Controller {
    pub(crate) fn new(stream: Stream) -> Self {
        Controller {
            bus: Bus::new(stream),
            tries: REPLY_TRIES,
            touched: Vec::new(),
            stop: None,
            left: Vec::new(),
            kept: Vec::new(),
            followed: Vec::new(),
            driving: None,
            progress: None,
            pair: None,
            clock: Clock::new(),
            #[cfg(test)]
            stalled_after: None,
            #[cfg(test)]
            wake_late: None,
            #[cfg(test)]
            slow_reply: None,
            #[cfg(test)]
            delay_write: None,
            #[cfg(test)]
            drift_before_plan: None,
        }
    }

    /// Treat every fault flag during a planned move as an error,
    /// including a single fault on a read before the first leg.
    pub(super) fn planned<T>(&mut self, ids: [u8; 2], f: impl FnOnce(&mut Self) -> T) -> T {
        let old = self.pair.replace(ids);
        let check = std::mem::replace(&mut self.bus.check_faults, true);
        let result = f(self);
        self.pair = old;
        self.bus.check_faults = check;
        result
    }

    /// Preserve the cause of a failed move. Release each servo even
    /// when the other one did not reply, and keep any uncertainty.
    pub(super) fn release_after(&mut self, mut cause: ControlError, ids: &[u8]) -> ControlError {
        for (id, error) in self.failed_releases(ids) {
            cause = cause.unconfirmed(id, error);
        }
        cause
    }

    /// A move cannot rely on either the last position or an earlier
    /// acknowledgement when a release fails. Always try both servos.
    pub(super) fn failed_releases(&mut self, ids: &[u8]) -> Vec<(u8, feetech::Error)> {
        let mut failed = Vec::new();
        for &id in ids {
            if let Err(error) = self.bus.set_torque(id, Torque::Off) {
                if self.bus.check_faults {
                    self.lose(id);
                }
                failed.push((id, error));
            }
        }
        failed
    }

    /// A new move from the command line first checks that both servos
    /// answer. A silent ping is a failure even when the bus is healthy.
    pub(super) fn scan_and_read(&mut self, pair: [u8; 2]) -> Result<[u16; 2]> {
        self.planned(pair, |ctl| {
            ctl.require(&pair).map_err(|e| ctl.release_after(e, &pair))
        })?;
        self.starting_readings(pair)
    }

    /// The stand's readings before choosing a path. A fault before
    /// movement still releases a servo left holding by a previous run.
    pub(super) fn starting_readings(&mut self, pair: [u8; 2]) -> Result<[u16; 2]> {
        self.planned(pair, |c| {
            c.read(pair[0])
                .and_then(|a| c.read(pair[1]).map(|b| [a, b]))
                .map_err(|cause| c.release_after(cause, &pair))
        })
    }

    /// Follow the servos on `ids` from now on, as well as any followed
    /// already.
    pub(crate) fn follow(&mut self, ids: &[u8]) {
        for &id in ids {
            if !self.followed.iter().any(|f| f.0 == id) {
                self.followed.push((id, None));
            }
        }
    }

    /// Read every servo followed, but `but`: an owner with nothing else to
    /// do calls this each [`ARRIVAL_POLL`]. A read that fails is a read
    /// missed: following lapses only once [`super::wind::FOLLOW_GAP_MAX`]
    /// passes without a good one.
    pub(crate) fn follow_now(&mut self) {
        let _ = self.follow_but(None, None);
    }

    /// Read every servo followed but `but`. In a guarded step's poll
    /// (`guarded`: the servo and when its torque went on), each read waits
    /// for [`Self::due`], and the reads stop at the first that fails: the
    /// bound leaves room for one lost reply, however many servos the
    /// controller follows (Vernon 290 on #3145); a read missed is a read
    /// missed already.
    fn follow_but(&mut self, but: Option<u8>, guarded: Option<(u8, Duration)>) -> Result<()> {
        let ids: Vec<u8> = (self.followed.iter())
            .map(|f| f.0)
            .filter(|id| Some(*id) != but)
            .collect();
        for id in ids {
            self.due(guarded)?;
            if let Err(error) = self.read(id) {
                if self.bus.check_faults && self.pair.is_none_or(|pair| pair.contains(&id)) {
                    self.lose(id);
                    return Err(error);
                }
                if guarded.is_some() {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Wait `d`, reading every servo followed each [`ARRIVAL_POLL`].
    pub(crate) fn wait(&mut self, d: Duration) {
        let started = Instant::now();
        while let Some(left) = d.checked_sub(started.elapsed()) {
            self.pause(left.min(ARRIVAL_POLL));
            self.follow_now();
        }
    }

    /// Sleep `d`, which the clock reads take their time from sees too.
    fn pause(&mut self, d: Duration) {
        std::thread::sleep(d);
        self.clock.paused(d);
        #[cfg(test)]
        if let Some(late) = self.wake_late.take() {
            self.clock.now += late;
        }
    }

    /// The next reply from the servo on `id` to a moving-flag read
    /// (`moving`) or a position read takes `took` on the controller's clock
    /// (tests: a slow reply).
    #[cfg(test)]
    pub(crate) fn slow_reply(&mut self, id: u8, moving: bool, took: Duration) {
        self.slow_reply = Some((id, moving, took));
    }

    /// A reply came from `id` (`moving`: to a moving-flag read): one made
    /// slow ([`Self::slow_reply`]) takes its time (tests).
    fn replied(&mut self, _id: u8, _moving: bool) {
        #[cfg(test)]
        if let Some((id, moving, took)) = self.slow_reply {
            if (id, moving) == (_id, _moving) {
                self.slow_reply = None;
                self.clock.now += took;
            }
        }
    }

    /// The next pause wakes `late` after it should (tests: a loaded
    /// computer).
    #[cfg(test)]
    pub(crate) fn wake_late(&mut self, late: Duration) {
        self.wake_late = Some(late);
    }

    /// `d` passed while this thread waited on something else.
    pub(crate) fn waited(&mut self, d: Duration) {
        self.clock.paused(d);
    }

    /// The servo on `id`'s followed counts and their epoch, if it is
    /// followed now: read, and with no gap since.
    pub(crate) fn followed(&self, id: u8) -> Option<(u32, i64)> {
        Self::follower_at(&self.followed, id, self.clock.peek()).map(|f| (f.epoch(), f.counts()))
    }

    fn follower_at(servos: &[(u8, Option<Follower>)], id: u8, t: Stamp) -> Option<&Follower> {
        let f = servos.iter().find(|f| f.0 == id)?.1.as_ref()?;
        (!f.lapsed(t)).then_some(f)
    }

    /// Follow the servo on `id` from raw count `raw`, read just now
    /// ([`Follower::stand_on`]): its epoch and counts there.
    pub(crate) fn stand_on(&mut self, id: u8, raw: u16) -> (u32, i64) {
        self.follow(&[id]);
        let t = self.clock.peek();
        let slot = (self.followed.iter_mut())
            .find(|f| f.0 == id)
            .expect("followed just now");
        let f = slot.1.get_or_insert_with(|| Follower::start(raw, t));
        f.stand_on(raw, t);
        (f.epoch(), f.counts())
    }

    /// The followed servo on `id`, if it has been read.
    fn follower(&mut self, id: u8) -> Option<&mut Follower> {
        self.followed.iter_mut().find(|f| f.0 == id)?.1.as_mut()
    }

    /// Following of the servo on `id` is lost: the next read starts again.
    pub(crate) fn lose(&mut self, id: u8) {
        if let Some(f) = self.follower(id) {
            f.lose();
        }
    }

    /// A good read of `raw` from the servo on `id`, for its follower.
    fn note(&mut self, id: u8, raw: u16) -> super::wind::Read {
        use super::wind::Read;
        let driving = self.driving.filter(|d| d.0 == id);
        let Some(slot) = self.followed.iter_mut().find(|f| f.0 == id) else {
            // A move with no cable follower still has a position reply.
            return Read::Followed(0);
        };
        let t = self.clock.peek();
        match (&mut slot.1, driving) {
            (None, _) => {
                slot.1 = Some(Follower::start(raw, t));
                Read::Restarted
            }
            (Some(f), Some((_, from, goal))) => f.driven(raw, t, from, goal),
            (Some(f), None) => f.read(raw, t),
        }
    }

    /// The wall clock now, since the Unix epoch.
    pub(crate) fn wall_now(&self) -> Duration {
        self.clock.peek().wall
    }

    /// Time passes with no read: as if `d` went by (tests).
    #[cfg(test)]
    pub(crate) fn skip(&mut self, d: Duration) {
        self.clock.now += d;
    }

    /// The wall clock jumps `d` ahead while the steady one stands, as
    /// over a laptop's sleep (tests).
    #[cfg(test)]
    pub(crate) fn sleep_wall(&mut self, d: Duration) {
        self.clock.wall_ahead += d;
    }

    /// From now on, a move stops where the servo is, its torque off, once
    /// `stop` is set: a test's Stop, or the app quitting, while the stand
    /// turns the watch. Each move is refused while it stays set.
    pub(crate) fn stop_on(&mut self, stop: Arc<AtomicBool>) {
        self.stop = Some(stop);
    }

    fn stopped(&self) -> bool {
        self.stop
            .as_ref()
            .is_some_and(|s| s.load(Ordering::Relaxed))
    }

    /// Open the controller `info` lists.
    pub(crate) fn open(info: &ControllerInfo) -> std::result::Result<Self, PortError> {
        port::open(info).map(Controller::new)
    }

    /// The bus IDs in `ids` a servo answers to. Moves nothing.
    pub(crate) fn scan(&mut self, ids: impl IntoIterator<Item = u8>) -> Result<Vec<u8>> {
        let mut found = Vec::new();
        for id in ids {
            if self.bus.ping(id)?.is_some() {
                found.push(id);
            }
        }
        Ok(found)
    }

    /// Every requested ID must be present before planning a move.
    pub(super) fn require(&mut self, ids: &[u8]) -> Result<()> {
        let answer = self.scan(ids.iter().copied())?;
        match ids.iter().find(|id| !answer.contains(id)) {
            Some(&id) => Err(ControlError::Silent { id }),
            None => Ok(()),
        }
    }

    /// `command` on the bus, sent again while its reply goes missing or
    /// comes garbled, up to [`REPLY_TRIES`] times in all (once in a guarded
    /// step's poll loop). Only for a
    /// command that does the same whether it landed or not.
    fn again<T>(
        &mut self,
        mut command: impl FnMut(&mut Bus<Stream>) -> feetech::Result<T>,
    ) -> feetech::Result<T> {
        Self::retry(self.tries, || command(&mut self.bus))
    }

    /// An unacknowledged write may have landed. If we can't try again,
    /// keep the lost reply and the move under way, never "nothing moved".
    fn retry<T>(tries: u32, mut command: impl FnMut() -> feetech::Result<T>) -> feetech::Result<T> {
        let mut lost = None;
        for attempt in 1..=tries {
            match command() {
                Err(e) if e.reply_lost() && attempt < tries => lost = Some(e),
                Err(feetech::Error::NotSent) => return Err(lost.unwrap_or(feetech::Error::NotSent)),
                done => return done,
            }
        }
        unreachable!("there is at least one attempt")
    }

    /// Recheck on every attempt, after the port has cleared its input.
    /// A read after a gap can be fresh but in a different epoch.
    fn drive_write(
        &mut self,
        id: u8,
        command: DriveWrite,
        tracking: Option<Tracking>,
    ) -> Result<()> {
        let result = Self::retry(self.tries, || {
            let allowed = || {
                #[cfg(test)]
                if let Some((n, duration)) = &mut self.delay_write {
                    *n -= 1;
                    if *n == 0 {
                        self.clock.paused(*duration);
                        self.delay_write = None;
                    }
                }
                let now = self.clock.peek();
                self.stop
                    .as_ref()
                    .is_none_or(|stop| !stop.load(Ordering::Relaxed))
                    && tracking.is_none_or(|t| t.current_at(&self.followed, now))
                    && self
                        .progress
                        .is_none_or(|p| p.check(now.mono, port::REPLY_TIMEOUT).is_ok())
            };
            match command {
                DriveWrite::Goal(at) => self.bus.set_goal_position_if(id, at, allowed),
                DriveWrite::Enable => self.bus.set_torque_if(id, Torque::On, allowed),
            }
        });
        // Preserve an ambiguous lost reply. If this was the first
        // attempt, report whether time or tracking prevented it.
        if matches!(result, Err(feetech::Error::NotSent)) {
            if self.stopped() {
                return Err(ControlError::Stopped { id });
            }
            self.in_time(port::REPLY_TIMEOUT)?;
            if let Some(t) = tracking {
                t.check_turn(self)?;
            }
        }
        result?;
        Ok(())
    }

    /// Reserve time after clearing the port on every attempt, including
    /// retries. A late successful reply cannot renew an expired interval.
    fn poll<T>(
        &mut self,
        mut read: impl FnMut(&mut Bus<Stream>, &mut dyn FnMut() -> bool) -> feetech::Result<T>,
    ) -> Result<T> {
        let p = self.progress;
        let clock = &self.clock;
        let stop = &self.stop;
        let result = Self::retry(self.tries, || {
            read(&mut self.bus, &mut || {
                stop.as_ref()
                    .is_none_or(|stop| !stop.load(Ordering::Relaxed))
                    && p.is_none_or(|p| p.check(clock.peek().mono, port::REPLY_TIMEOUT).is_ok())
            })
        });
        if matches!(result, Err(feetech::Error::NotSent)) {
            self.in_time(port::REPLY_TIMEOUT)?;
        }
        Ok(result?)
    }

    fn in_time(&mut self, reserve: Duration) -> Result<()> {
        if let Some(p) = self.progress {
            if self.stopped() {
                return Err(ControlError::Stopped { id: p.id });
            }
            let now = self.clock.peek().mono;
            let result = p.check(now, reserve);
            #[cfg(test)]
            if matches!(result, Err(ControlError::Stalled { .. })) {
                self.stalled_after = Some(p.elapsed(now));
            }
            return result;
        }
        Ok(())
    }

    /// The raw count the servo on `id` reads, 0 to 4095. Moves nothing.
    pub(crate) fn read(&mut self, id: u8) -> Result<u16> {
        let value = if self.progress.is_some() {
            self.poll(|b, due| b.present_position_if(id, due))?
        } else {
            self.again(|b| b.present_position(id))?
        }
        .value;
        self.replied(id, false);
        let raw = u16::try_from(value)
            .ok()
            .filter(|v| *v <= MAX_POSITION)
            .ok_or(ControlError::BadReading { id, value })?;
        self.in_time(Duration::ZERO)?;
        match self.note(id, raw) {
            super::wind::Read::Followed(_) => {
                if let Some(p) = self.progress.as_mut().filter(|p| p.id == id) {
                    p.observe(raw, self.clock.peek().mono)?;
                }
            }
            super::wind::Read::Restarted => {
                if let Some(p) = self.progress.as_mut().filter(|p| p.id == id) {
                    p.restart(raw);
                }
            }
            super::wind::Read::Dropped
                if self.bus.check_faults && self.pair.is_none_or(|pair| pair.contains(&id)) =>
            {
                self.lose(id);
                return Err(ControlError::TrackingLost { id });
            }
            _ => {}
        }
        Ok(raw)
    }

    /// Whether the servo on `id` has its torque on, and the fault bits it
    /// sent with the answer. Moves nothing.
    pub(crate) fn torque(&mut self, id: u8) -> Result<(bool, feetech::Status)> {
        let a = self.again(|b| b.torque(id))?;
        Ok((a.value == Torque::On, a.status))
    }

    /// Switch the torque off on the servos on `ids`, driven by this
    /// controller or not (a stand left holding by a command that was
    /// interrupted): each is tried even when one fails, and the first
    /// failure is given.
    pub(crate) fn torque_off(&mut self, ids: &[u8]) -> Result<()> {
        match self.failed_releases(ids).into_iter().next() {
            Some((_, error)) => Err(error.into()),
            None => Ok(()),
        }
    }

    /// Give the servo on `id` the bus ID `new_id`, kept through power off
    /// ([`feetech::Bus::set_id`]). Moves nothing.
    pub(crate) fn set_bus_id(&mut self, id: u8, new_id: u8) -> Result<()> {
        self.bus.set_id(id, new_id)?;
        if let Some(t) = self.touched.iter_mut().find(|t| **t == id) {
            *t = new_id;
        }
        Ok(())
    }

    /// Switch the torque off on every servo this controller has driven:
    /// each is tried even when one fails, and the first failure is given.
    pub(crate) fn release(&mut self) -> Result<()> {
        let touched = self.touched.clone();
        self.torque_off(&touched)
    }

    /// Make the move `mv` on the servo on `id`, wait for it to stop, and
    /// switch its torque off: torque off while measuring (#3030). The
    /// goal is first set to where the servo is, so switching the torque
    /// on doesn't drive it back to an old goal after a hand move. A move
    /// that crosses the seam is refused. Gives the count it rests on once
    /// limp ([`Controller::limp_reading`]), and keeps it as where this
    /// controller left the servo, so a sag after the torque goes off
    /// doesn't make the next move forget the turns (Norm 174 on #3052).
    /// Its speed is `pace`'s.
    pub(crate) fn run(&mut self, id: u8, mv: &Move, pace: Pace) -> Result<u16> {
        self.run_held(id, mv, pace, None).map(|(_, end)| end)
    }

    /// The one way a move is made, for [`Controller::run`] and
    /// [`Controller::run_arriving`]: gives the count the servo stopped on
    /// under torque and the count it rests on once limp, kept as where it
    /// was left.
    pub(super) fn run_held(
        &mut self,
        id: u8,
        mv: &Move,
        pace: Pace,
        tracking: Option<Tracking>,
    ) -> Result<(u16, u16)> {
        if mv.crosses_seam {
            return Err(ControlError::CrossesSeam { id });
        }
        if !self.touched.contains(&id) {
            self.touched.push(id);
        }
        let check = std::mem::replace(&mut self.bus.check_faults, pace == Pace::Turn);
        let result = self.drive_and_release(id, mv, pace, tracking);
        self.bus.check_faults = check;
        result
    }

    fn drive_and_release(
        &mut self,
        id: u8,
        mv: &Move,
        pace: Pace,
        tracking: Option<Tracking>,
    ) -> Result<(u16, u16)> {
        let moved = self.drive(id, mv.goal, pace, tracking);
        let powered = self.progress.take().is_some();
        let off = self.again(|b| b.set_torque(id, Torque::Off));
        if pace == Pace::Turn && (moved.is_err() || off.is_err()) {
            // The first write can have landed even without a reply.
            // Release the partner before any further read. A fresh poll
            // alone cannot certify the old winding after an unknown move.
            // Even before the first goal, a servo left holding by an
            // earlier command may still be powered if release failed.
            if off.is_err()
                || (powered && !matches!(moved, Err(ControlError::Bus(feetech::Error::NotSent))))
            {
                self.lose(id);
            }
            let mut cause = match (moved, off) {
                (Err(cause), Ok(_)) => cause,
                (Ok(_), Err(error)) => feetech::Error::Release {
                    id,
                    cause: Box::new(error),
                }
                .into(),
                (Err(cause), Err(error)) => cause.unconfirmed(id, error),
                (Ok(_), Ok(_)) => unreachable!(),
            };
            if let Some(other) = self
                .pair
                .and_then(|pair| pair.into_iter().find(|&n| n != id))
            {
                cause = self.release_after(cause, &[other]);
            }
            return Err(cause);
        } else if let Err(ControlError::Stalled { .. }) = moved {
            self.rest_after_stall(id, off.is_ok());
        }
        let held = moved?;
        off?;
        let end = self.limp_reading(id).map_err(|error| {
            if pace == Pace::Turn {
                self.lose(id);
                if let Some(pair) = self.pair {
                    return self.release_after(error, &pair);
                }
            }
            error
        })?;
        self.leave(id, end);
        Ok((held, end))
    }

    /// [`Controller::run`], checked for arrival (Norm 200 on #3182): once
    /// the servo has stopped, and before its torque goes off, it must read
    /// within [`ARRIVE_DEG`] of the goal; once limp and settled, within
    /// [`REST_DEG`]. Otherwise the move failed: [`ControlError::Missed`],
    /// with the servo's torque off and the count it rests on kept as where
    /// it was left, so what is followed and shown is where it stopped. A
    /// test's turns and `timegrapher stand move` move this way.
    pub(super) fn run_arriving(
        &mut self,
        id: u8,
        mv: &Move,
        pace: Pace,
        tracking: Option<Tracking>,
    ) -> Result<u16> {
        let (held, end) = self.run_held(id, mv, pace, tracking)?;
        if off_deg(held, mv.goal) > ARRIVE_DEG {
            return Err(ControlError::Missed {
                id,
                at: held,
                goal: mv.goal,
                limp: false,
            });
        }
        if off_deg(end, mv.goal) > REST_DEG {
            return Err(ControlError::Missed {
                id,
                at: end,
                goal: mv.goal,
                limp: true,
            });
        }
        Ok(end)
    }

    /// After a stall, its torque off (`off`): follow the servo on `id` to
    /// where it came to rest, so the angle and cable wind shown are where
    /// it stopped. A stall on a lost reply came with no read of how far the
    /// servo went (its goal write may have landed): if that rest can't be
    /// read either, or the torque may still be on, its following is lost,
    /// never left where it was before the step (Norm 208, #3154).
    fn rest_after_stall(&mut self, id: u8, off: bool) {
        match off.then(|| self.limp_reading(id)) {
            Some(Ok(end)) => self.leave(id, end),
            _ => self.lose(id),
        }
    }

    /// The count the servo on `id`, its torque just off, rests on: read
    /// until two readings [`ARRIVAL_POLL`] apart agree, or the last read
    /// once [`SAG_WAIT`] has passed.
    fn limp_reading(&mut self, id: u8) -> Result<u16> {
        let started = Instant::now();
        let mut last = self.read(id)?;
        loop {
            self.pause(ARRIVAL_POLL);
            self.follow_but(Some(id), None)?;
            let now = self.read(id)?;
            if now == last || started.elapsed() > SAG_WAIT {
                return Ok(now);
            }
            last = now;
        }
    }

    /// Drive the servo on `id` to `goal` and wait for it to stop: gives
    /// the count it read as it stopped, its torque still on.
    fn drive(&mut self, id: u8, goal: u16, pace: Pace, tracking: Option<Tracking>) -> Result<u16> {
        if self.stopped() {
            return Err(ControlError::Stopped { id });
        }
        let present = self.turns_known(id)?;
        let unit = self.again(|b| b.speed_unit(id))?.value;
        let speed = match pace {
            Pace::Turn | Pace::Guarded => unit.speed(geometry::counts_of(TURN_DEG_PER_S)),
            Pace::Top => unit.top(),
        };
        self.again(|b| b.set_goal_speed(id, speed))?;
        // Even a goal at the current position enables torque (#3056).
        if pace == Pace::Turn {
            self.progress = Some(Progress::new(id, present, goal, self.clock.peek().mono));
        }
        self.drive_write(id, DriveWrite::Goal(present), tracking)?;
        self.driving = Some((id, present, goal));
        let driven = self.drive_to(id, goal, pace, tracking);
        self.driving = None;
        driven
    }

    /// [`Controller::drive`] from the torque on: its reads are on the
    /// move's way ([`Follower::driven`]). A guarded one ([`Pace::Guarded`])
    /// stalls on any fault bit, a lost reply, or once it may not arrive
    /// within [`GUARDED_ARRIVE_MAX`] (Norm 201, timing as Norm 202 amended
    /// it): each of its poll's commands is sent once, and the stall is
    /// called while the next poll, even with one lost reply, still ends
    /// inside the time, so the torque goes off within it.
    fn drive_to(
        &mut self,
        id: u8,
        goal: u16,
        pace: Pace,
        tracking: Option<Tracking>,
    ) -> Result<u16> {
        self.drive_write(id, DriveWrite::Enable, tracking)?;
        // On the controller's clock: real time, but in tests it moves only
        // at each pause, so a test sees the exact poll a stall comes at
        // (Vernon 290 on #3145).
        let started = self.clock.peek().mono;
        if pace != Pace::Guarded {
            self.drive_write(id, DriveWrite::Goal(goal), tracking)?;
            return self.arrive(id, None);
        }
        // Guarded, every command goes once, the goal write too: a lost
        // reply is a stall, not up to REPLY_TRIES timeouts with the torque
        // on before the first lateness check (Norm 202, #3154).
        self.tries = 1;
        let arrived = match self.again(|b| b.set_goal_position(id, goal)) {
            Ok(_) => self.arrive(id, Some(started)),
            Err(e) => Err(e.into()),
        };
        self.tries = REPLY_TRIES;
        match arrived {
            Err(ControlError::Bus(e)) if e.reply_lost() => Err(ControlError::Stalled { id }),
            done => done,
        }
    }

    /// Poll the servo on `id` until it stops, the move is stopped or
    /// [`MOVE_TIMEOUT`] passes; guarded, from its torque on at `guarded`,
    /// until it stalls. Gives the count it stopped on: stopped is not
    /// arrived, which [`Controller::run_arriving`] checks.
    fn arrive(&mut self, id: u8, guarded: Option<Duration>) -> Result<u16> {
        let started = Instant::now();
        let guarded = guarded.map(|on| (id, on));
        let mut last = None;
        loop {
            self.due(guarded)?;
            // Stopped means: not moving, and the same count twice running,
            // so a flag read before the servo starts isn't taken for arrival.
            let answer = if self.progress.is_some() {
                self.poll(|b, due| b.is_moving_if(id, due))?
            } else {
                self.again(|b| b.is_moving(id))?
            };
            self.replied(id, true);
            if guarded.is_some() && !answer.status.is_clear() {
                return Err(ControlError::Stalled { id });
            }
            let moving = answer.value;
            self.due(guarded)?;
            let now = self.read(id)?;
            self.follow_but(Some(id), guarded)?;
            self.in_time(Duration::ZERO)?;
            if !moving && last == Some(now) {
                return Ok(now);
            }
            last = Some(now);
            if self.stopped() {
                return Err(ControlError::Stopped { id });
            }
            if started.elapsed() > MOVE_TIMEOUT {
                return Err(ControlError::NotArrived { id });
            }
            self.pause(ARRIVAL_POLL);
        }
    }

    /// Before each bus command in a guarded step's poll (`guarded`: the
    /// servo and when its torque went on, on the controller's clock): a
    /// stall now if that command's reply, lost, would end past
    /// [`GUARDED_ARRIVE_MAX`], so the command isn't sent and the torque
    /// goes off next, however late a pause woke (Norm 202 on #3145). Past
    /// that bound are only the torque-off write's own bus time and how late
    /// the computer ends a read already waiting on its timeout; neither
    /// grows with the polls.
    fn due(&mut self, guarded: Option<(u8, Duration)>) -> Result<()> {
        self.in_time(port::REPLY_TIMEOUT)?;
        let Some((id, on)) = guarded else {
            return Ok(());
        };
        let elapsed = self.clock.peek().mono.saturating_sub(on);
        if elapsed + port::REPLY_TIMEOUT <= GUARDED_ARRIVE_MAX {
            return Ok(());
        }
        #[cfg(test)]
        {
            self.stalled_after = Some(elapsed);
        }
        Err(ControlError::Stalled { id })
    }

    /// How long after its torque went on the last guarded step stalled by
    /// its time, on the controller's clock (tests).
    #[cfg(test)]
    pub(crate) fn stalled_after(&self) -> Option<Duration> {
        self.stalled_after
    }

    /// The count the servo on `id` reads, once its own turn count is
    /// sure to match it (#3056): unless it reads where this controller
    /// left it (within [`LEFT_COUNTS`], in plain counts, so a nudge across
    /// the seam counts as moved), it may have been turned by hand across
    /// the seam while limp, so it forgets its turns first. A forget that
    /// didn't finish is finished first, with the correction kept from
    /// before it, and the servo isn't driven until one has. Not caught: a
    /// hand turn of whole turns that ends within [`LEFT_COUNTS`] of where
    /// it was left.
    fn turns_known(&mut self, id: u8) -> Result<u16> {
        let present = self.read(id)?;
        let left = self.left.iter().find(|l| l.0 == id).map(|l| l.1);
        let unfinished = self.kept.iter().any(|k| k.0 == id);
        if !unfinished && left.is_some_and(|l| present.abs_diff(l) <= LEFT_COUNTS) {
            return Ok(present);
        }
        let correction = match self.kept.iter().find(|k| k.0 == id) {
            Some(k) => k.1,
            None => {
                let c = self.again(|b| b.position_correction(id))?;
                self.kept.push((id, c));
                c
            }
        };
        // Each try is safe ([`Bus::forget_turns`]): one lost reply
        // doesn't end it, as the correction kept here is lost with this
        // controller (Vernon 244 on #3052).
        let mut tries = 1;
        while let Err(e) = self.bus.forget_turns(id, correction) {
            if tries == FORGET_TRIES || matches!(e, feetech::Error::Fault { .. }) {
                // The reading may have moved with a correction not put
                // back: its counts can't be followed through that.
                self.lose(id);
                return Err(e.into());
            }
            tries += 1;
        }
        self.kept.retain(|k| k.0 != id);
        let present = self.read(id)?;
        self.leave(id, present);
        Ok(present)
    }

    /// Note that the servo on `id` was left reading `raw`, its turns known.
    fn leave(&mut self, id: u8, raw: u16) {
        match self.left.iter_mut().find(|l| l.0 == id) {
            Some(l) => l.1 = raw,
            None => self.left.push((id, raw)),
        }
    }

    /// Put the seam of the servo on `id`, set up as `axis`, in the middle
    /// of its gap: recentre where it stands (the seam goes half a turn
    /// away, so not on the way to the limits' middle), move to the
    /// middle of the limits, and recentre there. Gives the axis with its
    /// zero moved to match; an axis whose seam is already in the gap is
    /// given back as it is, and nothing is written. A servo that reads in
    /// the gap is refused before anything is written.
    pub(crate) fn centre_seam(&mut self, id: u8, axis: &Axis) -> Result<Axis> {
        self.centre_seam_kept(id, axis, |_| {})
    }

    /// [`Controller::centre_seam`], telling `reached` the axis after each
    /// recentring: a caller that keeps the zero can keep it true to the
    /// servo even when a later step fails (Felix 38).
    pub(crate) fn centre_seam_kept(
        &mut self,
        id: u8,
        axis: &Axis,
        mut reached: impl FnMut(&Axis),
    ) -> Result<Axis> {
        if axis.seam_in_gap() {
            return Ok(*axis);
        }
        let raw = self.read(id)?;
        if let Reading::Outside {
            past_high_deg,
            short_of_low_deg,
        } = axis.reading(raw)
        {
            return Err(ControlError::Outside {
                id,
                past_high_deg,
                short_of_low_deg,
            });
        }
        let here = self.recentre(id, axis)?;
        reached(&here);
        let present = self.read(id)?;
        let mv = here
            .plan(present, here.limits().middle_deg())
            .map_err(|e| plan_error(id, e))?;
        self.run(id, &mv, Pace::Turn)?;
        let centred = self.recentre(id, &here)?;
        reached(&centred);
        if centred.seam_in_gap() {
            Ok(centred)
        } else {
            Err(ControlError::SeamNotInGap { id })
        }
    }

    /// Recentre the servo on `id` where it stands, and give `axis` with
    /// its zero moved by the same shift. The count is read just before the
    /// write, not taken from the end of a move: a servo can settle a count
    /// or two after its torque goes off (Vernon 232, Norm 164 on #3034).
    fn recentre(&mut self, id: u8, axis: &Axis) -> Result<Axis> {
        let (raw, mid) = self.recentre_here(id)?;
        Ok(axis.recentred(raw, mid))
    }

    /// Recentre the servo on `id` where it stands: it reads the middle
    /// count after, and every count it reads shifts by the same amount.
    /// Gives the count read just before and the count read after. Set Up
    /// uses it before Limits are known, when a jog would pass the seam
    /// (the seam goes half a turn from where the servo stands).
    pub(crate) fn recentre_here(&mut self, id: u8) -> Result<(u16, u16)> {
        if !self.touched.contains(&id) {
            self.touched.push(id);
        }
        // The zero and limits are in the frame from before a forget
        // that didn't finish: put it back first.
        if self.kept.iter().any(|k| k.0 == id) {
            self.turns_known(id)?;
        }
        let raw = self.read(id)?;
        let centred = self.bus.centre_here(id).map_err(ControlError::from);
        let mid = centred.and_then(|a| {
            u16::try_from(a.value)
                .ok()
                .filter(|v| *v <= MAX_POSITION)
                .ok_or(ControlError::BadReading { id, value: a.value })
        });
        let mid = match mid {
            Ok(mid) => mid,
            // It may have recentred without its answer coming back: its
            // counts can't be followed through that.
            Err(e) => {
                self.lose(id);
                return Err(e);
            }
        };
        if let Some(f) = self.follower(id) {
            f.shift(i32::from(mid) - i32::from(raw));
        }
        // A recentre clears the servo's turn count too (#3056).
        self.leave(id, mid);
        Ok((raw, mid))
    }
}

/// How far raw count `at` is from `goal`, degrees, the short way round
/// the turn.
pub(crate) fn off_deg(at: u16, goal: u16) -> f64 {
    let turn = i32::from(geometry::COUNTS_PER_TURN);
    let d = (i32::from(at) - i32::from(goal)).rem_euclid(turn);
    f64::from(d.min(turn - d)) * 360.0 / f64::from(geometry::COUNTS_PER_TURN)
}

fn plan_error(id: u8, e: PlanError) -> ControlError {
    match e {
        PlanError::Outside {
            past_high_deg,
            short_of_low_deg,
        } => ControlError::Outside {
            id,
            past_high_deg,
            short_of_low_deg,
        },
        // The limits' middle always lies inside them.
        PlanError::Unreachable { .. } => ControlError::SeamNotInGap { id },
    }
}

impl Drop for Controller {
    /// Torque off where the stand is, however the controller goes away.
    fn drop(&mut self) {
        let _ = self.release();
    }
}

#[cfg(test)]
#[path = "controller_tests.rs"]
mod tests;
