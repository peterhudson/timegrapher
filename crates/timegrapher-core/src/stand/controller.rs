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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::feetech::{self, Bus, Torque, MAX_POSITION};
use super::geometry::{self, Axis, Move, PlanError, Reading};
use super::live::Feed;
use super::port::{self, ControllerInfo, ControllerKey, PortError, Stream};
use super::window::{window, Window};

/// How often a moving servo is asked whether it has arrived.
pub(crate) const ARRIVAL_POLL: Duration = Duration::from_millis(20);

/// How long a move may take before its torque goes off and it is called
/// failed. A guard, not a measurement: over twice a whole turn at
/// [`TURN_DEG_PER_S`], the slowest a move goes, so a move of most of a
/// turn has room to speed up and slow down. Set Up's jogs go at the
/// servo's top speed ([`Pace::Top`]). The longest move on the bench took
/// 11.8 s (#3199).
pub(crate) const MOVE_TIMEOUT: Duration = Duration::from_secs(30);

/// A moving servo gets on by at least this toward its goal, degrees, in
/// each [`STALL_AFTER`], or it has stalled (Norm 262 on #3142): a
/// thirtieth of a turn's pace ([`TURN_DEG_PER_S`]), and well over the 0
/// counts a servo at rest wavers.
const PROGRESS_DEG: f64 = 1.0;

/// How long a move may gain less than [`PROGRESS_DEG`] before its torque
/// goes off (Norm 262 on #3142): against whatever stopped it, a servo
/// pushes with all it has. [`MOVE_TIMEOUT`] still ends one that creeps.
const STALL_AFTER: Duration = Duration::from_secs(1);

/// The longest a good move may take to be seen moving: its slowest start
/// on the bench (#3099), two lost replies and two checks.
const SLOWEST_START: Duration = Duration::from_millis(600);
const _: () = assert!(
    SLOWEST_START.as_millis() + 2 * port::REPLY_TIMEOUT.as_millis() + 2 * ARRIVAL_POLL.as_millis()
        <= STALL_AFTER.as_millis()
);

/// The most a turn between positions turns a servo in a second, degrees
/// (#3061): a twelfth of a turn, so a half turn with a watch in the clamp
/// takes about 6 s. Not a setting: #3030 has none.
pub(crate) const TURN_DEG_PER_S: f64 = 30.0;

// Twice a whole turn at the turn speed fits in the move timeout.
const _: () = assert!(2.0 * 360.0 / TURN_DEG_PER_S <= MOVE_TIMEOUT.as_secs() as f64);

/// How far, in counts, a servo may read from where this controller left
/// it and still be taken as untouched since, its turn count known
/// (#3056): a servo settles a count or two after its torque goes off
/// (Vernon 232, Norm 164 on #3034). Further, it is made to forget its
/// turns before it is driven.
pub(crate) const LEFT_COUNTS: u16 = 3;

/// Whether a servo reading `present` is taken as untouched since it was
/// left reading `left`: within [`LEFT_COUNTS`], in plain counts.
pub(crate) fn untouched(present: u16, left: u16) -> bool {
    present.abs_diff(left) <= LEFT_COUNTS
}

/// Where a servo could be with nobody touching it, from the lowest count
/// to the highest (Norm 262 on #3659): both the count it rests on after a
/// move that arrived; while one is under way, or where one failed, the
/// count it left and the one it was sent to. None once it may have been
/// turned past its seam ([`past_seam`]), until [`Controller::forget_known`].
type Known = (u8, Option<[u16; 2]>);

/// The servos of one controller, each as last [`Known`].
type KnownServos = Arc<Mutex<Vec<Known>>>;

/// What is known of the servos on the controller known by `key`, kept
/// until the app quits however often it is opened or unplugged.
fn known_on(key: &ControllerKey) -> KnownServos {
    static KNOWN: Mutex<Vec<(ControllerKey, KnownServos)>> = Mutex::new(Vec::new());
    let mut all = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = all.iter().find(|k| k.0 == *key) {
        return Arc::clone(&k.1);
    }
    let new = KnownServos::default();
    all.push((key.clone(), Arc::clone(&new)));
    new
}

/// Whether a servo that could be at `lo` to `hi` and reads `raw` may have
/// been turned by hand past its encoder's seam: the way there is shorter
/// over the seam than along the counts, which no move of the app's leaves
/// (Norm 262 on #3659).
fn past_seam([lo, hi]: [u16; 2], raw: u16) -> bool {
    let turn = geometry::COUNTS_PER_TURN;
    match raw {
        _ if raw < lo => turn - hi + raw < lo - raw,
        _ if raw > hi => turn - raw + lo < raw - hi,
        _ => false,
    }
}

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
/// not at arrival. A guard: on the reference stand the tilt sagged 0 to
/// 1 count at dial up and dial down, and none over 30 s (bench, #3199).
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
    /// The servo reads as turned by hand past its encoder's seam since it
    /// was last known ([`past_seam`]): its lead may be wound a turn
    /// further than the count says.
    PastSeam,
    /// After recentring, the seam still isn't in the gap.
    SeamNotInGap { id: u8 },
    /// The servo gave a position correction none can hold
    /// ([`feetech::Frame::holds`]): nothing was written or moved.
    BadCorrection { id: u8 },
    /// Its turns forgotten, the servo doesn't hold the correction written
    /// back or doesn't read as it did before (#4009): it wasn't moved.
    FrameLost { id: u8 },
    /// The move was stopped part way ([`Controller::stop_on`]): the
    /// servo's torque is off where it stood.
    Stopped { id: u8 },
    /// The servo stopped away from its goal ([`Controller::run_arriving`],
    /// Norm 200 on #3182), or stalled on its way there, in any move
    /// ([`STALL_AFTER`]): `at` is the count it reads, `goal` the count it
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
            ControlError::PastSeam => write!(
                f,
                "the stand may have been turned past the end of its range. Turn it to 6 Down by hand, \
                 its lead not wound round it"
            ),
            ControlError::SeamNotInGap { id } => write!(
                f,
                "servo on bus ID {id}: recentring didn't put its encoder's seam in the gap"
            ),
            ControlError::BadCorrection { id } => write!(
                f,
                "servo on bus ID {id} gave a position correction no servo can hold, so it wasn't \
                 moved. Switch the stand's power off and on, then try again"
            ),
            ControlError::FrameLost { id } => write!(
                f,
                "servo on bus ID {id} read another position once it was made ready to move, so \
                 it wasn't moved. Try again. If the stand isn't where the app shows it, run Set Up again"
            ),
            ControlError::Stopped { id } => {
                write!(f, "servo on bus ID {id} was stopped before it arrived")
            }
            ControlError::Missed { id, at, goal, .. } => write!(
                f,
                "servo on bus ID {id} stopped at count {at}, not at count {goal} where it was \
                 sent: its torque is off where it stands"
            ),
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
    /// ([`super::setup::HOLD_DEG_PER_S`]).
    Top,
}

/// One controller and the servos on its bus.
pub(crate) struct Controller {
    bus: Bus<Stream>,
    /// Servos this controller has sent a command to: the ones whose
    /// torque goes off on [`Controller::release`] and on drop.
    touched: Vec<u8>,
    /// Whether it has sent a servo anywhere ([`Controller::drive`]).
    moved: bool,
    /// Set to stop a move part way ([`Controller::stop_on`]).
    stop: Option<Arc<AtomicBool>>,
    /// The app's window: a move holds while it can't hear Esc.
    window: &'static Window,
    /// How long a move, a hold, or the wait for either may take:
    /// [`MOVE_TIMEOUT`].
    limit: Duration,
    /// Where this controller last left each servo it drove or recentred,
    /// with its turns known: the count read then.
    left: Vec<(u8, u16)>,
    /// The correction each servo had before a forget of its turns that
    /// didn't finish: written back, not read afresh, on the next try, as
    /// the one read then may be the recentre's (Norm 174 on #3052).
    kept: Vec<(u8, u16)>,
    /// Where each servo could be, shared with every opening of this
    /// controller ([`known_on`]).
    known: KnownServos,
    /// Shown both servos at each check of a move ([`Controller::follow`]).
    feed: Option<Feed>,
    /// The heaviest load the servo driven last read on its way, %.
    heaviest_pct: f64,
}

/// Held while a stand no one holds open is read for the Stand pane
/// ([`super::bench::details`]): a port opens for one at a time, so
/// [`Controller::open`] waits for the read, a few milliseconds, where it
/// would otherwise be refused.
static READING_ALONE: Mutex<()> = Mutex::new(());

pub(super) fn reading_alone() -> MutexGuard<'static, ()> {
    READING_ALONE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Controller {
    pub(crate) fn new(stream: Stream) -> Self {
        Controller {
            bus: Bus::new(stream),
            touched: Vec::new(),
            moved: false,
            stop: None,
            window: window(),
            limit: MOVE_TIMEOUT,
            left: Vec::new(),
            kept: Vec::new(),
            known: KnownServos::default(),
            feed: None,
            heaviest_pct: 0.0,
        }
    }

    /// Whether it has sent any servo a move, arrived or not.
    pub(crate) fn moved(&self) -> bool {
        self.moved
    }

    /// From now on, show `feed` both servos at each check of a move.
    pub(crate) fn follow(&mut self, feed: Feed) {
        self.feed = Some(feed);
    }

    /// Whether a feed is shown each move ([`Controller::follow`]).
    pub(crate) fn followed(&self) -> bool {
        self.feed.is_some()
    }

    /// Wait `d`.
    pub(crate) fn wait(&mut self, d: Duration) {
        std::thread::sleep(d);
    }

    /// The wall clock now, since the Unix epoch.
    pub(crate) fn wall_now(&self) -> Duration {
        (SystemTime::now().duration_since(UNIX_EPOCH)).unwrap_or_default()
    }

    /// From now on, a move stops where the servo is, its torque off, once
    /// `stop` is set: a test's Stop, or the app quitting, while the stand
    /// turns the watch. Each move is refused while it stays set. None:
    /// nothing stops a move part way.
    pub(crate) fn stop_on(&mut self, stop: Option<Arc<AtomicBool>>) {
        self.stop = stop;
    }

    fn stopped(&self) -> bool {
        self.stop
            .as_ref()
            .is_some_and(|s| s.load(Ordering::Relaxed))
    }

    /// An Esc was heard: the torque of the servo on `id` goes off, tried
    /// again until it has, and the move ends once the E-STOP has run, so
    /// that whoever asked for the move knows it held when it ends.
    fn end_for_esc(&mut self, id: u8) -> ControlError {
        let heard = Instant::now();
        loop {
            let off = self.again(|b| b.set_torque(id, Torque::Off));
            let waits = self.window.esc_waits() && !self.stopped();
            if !waits || heard.elapsed() > self.limit {
                return match off {
                    Ok(_) => ControlError::Stopped { id },
                    Err(e) => e.into(),
                };
            }
            std::thread::sleep(ARRIVAL_POLL);
        }
    }

    /// Wait until the servo on `id` may start: the window can hear an Esc,
    /// none is heard, and no stop is set.
    fn may_start(&mut self, id: u8) -> Result<()> {
        let asked = Instant::now();
        while self.window.unanswered() && !self.stopped() && !self.window.esc_waits() {
            if asked.elapsed() > self.limit {
                return Err(ControlError::NotArrived { id });
            }
            std::thread::sleep(ARRIVAL_POLL);
        }
        self.go_on(id)
    }

    /// Refused once an Esc is heard or a stop is set, the servo's torque
    /// off at an Esc ([`Controller::end_for_esc`]).
    fn go_on(&mut self, id: u8) -> Result<()> {
        if self.window.esc_waits() {
            return Err(self.end_for_esc(id));
        }
        match self.stopped() {
            true => Err(ControlError::Stopped { id }),
            false => Ok(()),
        }
    }

    /// Open the controller `info` lists, once no stand is being read alone
    /// ([`reading_alone`]).
    pub(crate) fn open(info: &ControllerInfo) -> std::result::Result<Self, PortError> {
        let _wait = reading_alone();
        Controller::open_now(info)
    }

    /// [`Controller::open`] for the one that reads alone.
    pub(super) fn open_now(info: &ControllerInfo) -> std::result::Result<Self, PortError> {
        let mut opened = Controller::new(port::open(info)?);
        opened.known = known_on(&info.key);
        Ok(opened)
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

    /// `command` on the bus, sent again while its reply goes missing or
    /// comes garbled, up to [`REPLY_TRIES`] times in all. Only for a
    /// command that does the same whether it landed or not.
    fn again<T>(
        &mut self,
        mut command: impl FnMut(&mut Bus<Stream>) -> feetech::Result<T>,
    ) -> feetech::Result<T> {
        let mut tries = 1;
        loop {
            match command(&mut self.bus) {
                Err(e) if e.reply_lost() && tries < REPLY_TRIES => tries += 1,
                done => return done,
            }
        }
    }

    /// The raw count the servo on `id` reads, 0 to 4095. Moves nothing.
    pub(crate) fn read(&mut self, id: u8) -> Result<u16> {
        let value = self.again(|b| b.present_position(id))?.value;
        one_turn(id, value)
    }

    /// The heaviest load the servo this controller drove last read at any
    /// check of that move ([`Controller::arrive`]), %.
    pub(crate) fn heaviest_pct(&self) -> f64 {
        self.heaviest_pct
    }

    /// [`Controller::read`], refused where the servo may have been turned
    /// by hand past its encoder's seam ([`past_seam`]).
    pub(crate) fn read_known(&mut self, id: u8) -> Result<u16> {
        let raw = self.read(id)?;
        match self.know(id, raw, [raw; 2]) {
            true => Ok(raw),
            false => Err(ControlError::PastSeam),
        }
    }

    /// The servo on `id`, reading `raw`, could be at `now` from here.
    /// False where it may be past its seam, and from then on, whatever
    /// moves it, until it is forgotten: the long way round leads back to
    /// where it reads as known (Norm 262 on #3659).
    pub(crate) fn know(&mut self, id: u8, raw: u16, now: [u16; 2]) -> bool {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        match known.iter_mut().find(|k| k.0 == id) {
            Some(k) => {
                k.1 = k.1.filter(|&at| !past_seam(at, raw)).map(|_| now);
                k.1.is_some()
            }
            None => {
                known.push((id, Some(now)));
                true
            }
        }
    }

    /// Whether a servo on `ids` was found past its seam and not forgotten
    /// since.
    pub(crate) fn past(&self, ids: &[u8]) -> bool {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.iter().any(|k| ids.contains(&k.0) && k.1.is_none())
    }

    /// Forget where the servos on `ids` were: the person says the stand is
    /// as they read, its lead running free.
    pub(crate) fn forget_known(&mut self, ids: &[u8]) {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.retain(|k| !ids.contains(&k.0));
    }

    /// Everything the servo on `id` reports of itself, and its count,
    /// checked as [`Controller::read`] checks it. Moves nothing.
    pub(crate) fn report(&mut self, id: u8) -> Result<(u16, feetech::Report)> {
        let report = self.again(|b| b.report(id))?.value;
        Ok((one_turn(id, report.present.position)?, report))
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
        let mut first = None;
        for &id in ids {
            if let Err(e) = self.bus.set_torque(id, Torque::Off) {
                first.get_or_insert(e);
            }
        }
        first.map_or(Ok(()), |e| Err(e.into()))
    }

    /// Before anything drives them, switch the torque off on the servos on
    /// `ids`, each asked again until it reads off, up to [`REPLY_TRIES`]
    /// times: one whose controller was unplugged part way through a move
    /// goes on, and holds there, with nothing driving it (#3655).
    pub(crate) fn let_go(&mut self, ids: &[u8]) -> Result<()> {
        let mut all = Ok(());
        // Every one is asked, though one fails.
        for &id in ids {
            let off = self.again(|b| {
                b.set_torque(id, Torque::Off)?;
                match b.torque(id)?.value {
                    Torque::Off => Ok(()),
                    Torque::On => Err(feetech::Error::NoReply),
                }
            });
            all = all.and(off.map_err(ControlError::from));
        }
        all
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
        self.run_held(id, mv, pace).map(|(_, end)| end)
    }

    /// The one way a move is made, for [`Controller::run`] and
    /// [`Controller::run_arriving`]: gives the count the servo stopped on
    /// under torque and the count it rests on once limp, kept as where it
    /// was left.
    fn run_held(&mut self, id: u8, mv: &Move, pace: Pace) -> Result<(u16, u16)> {
        if mv.crosses_seam {
            return Err(ControlError::CrossesSeam { id });
        }
        if !self.touched.contains(&id) {
            self.touched.push(id);
        }
        let moved = self.drive(id, mv.goal, pace);
        let off = self.again(|b| b.set_torque(id, Torque::Off));
        let held = moved?;
        self.know(id, held, [held; 2]);
        off?;
        let end = self.limp_reading(id)?;
        self.leave(id, end);
        Ok((held, end))
    }

    /// [`Controller::run`], checked for arrival (Norm 200 on #3182): once
    /// the servo has stopped, and before its torque goes off, it must read
    /// within [`ARRIVE_DEG`] of the goal; once limp and settled, within
    /// [`REST_DEG`]. Otherwise the move failed: [`ControlError::Missed`],
    /// with the servo's torque off and the count it rests on kept as where
    /// it was left, so what is shown is where it stopped. A
    /// test's turns and `timegrapher stand move` move this way.
    pub(crate) fn run_arriving(&mut self, id: u8, mv: &Move, pace: Pace) -> Result<u16> {
        let (held, end) = self.run_held(id, mv, pace)?;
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

    /// The count the servo on `id`, its torque just off, rests on: read
    /// until two readings [`ARRIVAL_POLL`] apart agree, or the last read
    /// once [`SAG_WAIT`] has passed.
    fn limp_reading(&mut self, id: u8) -> Result<u16> {
        let started = Instant::now();
        let mut last = self.read(id)?;
        loop {
            std::thread::sleep(ARRIVAL_POLL);
            let now = self.read(id)?;
            if now == last || started.elapsed() > SAG_WAIT {
                return Ok(now);
            }
            last = now;
        }
    }

    /// Drive the servo on `id` to `goal` and wait for it to stop: gives
    /// the count it read as it stopped, its torque still on.
    fn drive(&mut self, id: u8, goal: u16, pace: Pace) -> Result<u16> {
        self.may_start(id)?;
        let present = self.turns_known(id)?;
        self.know(id, present, [present.min(goal), present.max(goal)]);
        let unit = self.again(|b| b.speed_unit(id))?.value;
        let speed = match pace {
            Pace::Turn => unit.speed(geometry::counts_of(TURN_DEG_PER_S)),
            Pace::Top => unit.top(),
        };
        self.again(|b| b.set_goal_speed(id, speed))?;
        self.again(|b| b.set_goal_position(id, present))?;
        // Again: reading the turns, or forgetting them, takes its time. No
        // wait for the window here, where a servo still limp could be
        // turned by hand: [`Controller::arrive`] holds it.
        self.go_on(id)?;
        self.again(|b| b.set_torque(id, Torque::On))?;
        self.moved = true;
        self.again(|b| b.set_goal_position(id, goal))?;
        self.arrive(id, goal)
    }

    /// Poll the servo on `id`, sent to `goal`, until it stops, the move is
    /// stopped, it stalls or [`MOVE_TIMEOUT`] passes. Gives the count it
    /// stopped on: stopped is not arrived, which
    /// [`Controller::run_arriving`] checks. One that gets no nearer within
    /// [`ARRIVE_DEG`] of its goal has stopped; further off, it has stalled
    /// ([`ControlError::Missed`]). While the window can't hear Esc
    /// ([`Window::unanswered`]) the servo holds where it is, its torque on,
    /// and then goes on: that time counts for neither a stall nor
    /// [`MOVE_TIMEOUT`], but a hold as long as that ends the move. Past
    /// either it looks once more ([`Controller::rests_there`]).
    fn arrive(&mut self, id: u8, goal: u16) -> Result<u16> {
        let mut started = Instant::now();
        self.heaviest_pct = 0.0;
        let mut last = None;
        let mut held: Option<Instant> = None;
        // How far off it was as it last got on, and when. In plain counts:
        // a move never crosses the seam, so its way may be over half a turn.
        let mut got_on: Option<(f64, Instant)> = None;
        loop {
            // Stopped means: not moving, and the same count twice running,
            // so a flag read before the servo starts isn't taken for arrival.
            let asked = Instant::now();
            let read = self.again(|b| b.present(id))?;
            let now = one_turn(id, read.value.position)?;
            self.heaviest_pct = self.heaviest_pct.max(read.value.load_pct);
            if let Some(f) = &mut self.feed {
                f.read(id, now, &read, Some(true));
            }
            if held.is_none() && !read.value.moving && last == Some(now) {
                return Ok(now);
            }
            last = Some(now);
            self.go_on(id)?;
            match (self.window.unanswered(), held) {
                (true, None) => {
                    self.again(|b| b.set_goal_position(id, now))?;
                    held = Some(Instant::now());
                }
                (false, Some(since)) => {
                    self.again(|b| b.set_goal_position(id, goal))?;
                    started += since.elapsed();
                    (held, last, got_on) = (None, None, None);
                }
                (_, since) if since.unwrap_or(started).elapsed() > self.limit => {
                    let there = self.rests_there(id, goal)?;
                    return there.ok_or(ControlError::NotArrived { id });
                }
                (true, Some(since)) => self.window.note_held(since.elapsed()),
                (false, None) => {
                    // Judged by the time it was asked, never later than the reading:
                    // the computer may pause after the servo answers (Norm 262 on
                    // #3627).
                    let left = geometry::deg_of(f64::from(now.abs_diff(goal)));
                    match got_on {
                        Some((was, since)) if was - left < PROGRESS_DEG => {
                            if asked.saturating_duration_since(since) >= STALL_AFTER {
                                if left <= ARRIVE_DEG {
                                    return Ok(now);
                                }
                                return Err(ControlError::Missed {
                                    id,
                                    at: now,
                                    goal,
                                    limp: false,
                                });
                            }
                        }
                        _ => got_on = Some((left, Instant::now())),
                    }
                }
            }
            // The resting servo's read takes its time out of the wait, so
            // the next check comes no later for it.
            let checked = Instant::now();
            self.read_resting(id);
            std::thread::sleep(ARRIVAL_POLL.saturating_sub(checked.elapsed()));
        }
    }

    /// The last look before a move to `goal` is given up as too long: the
    /// app may have been frozen while the servo on `id` went on and got
    /// there (#3898). The count it rests on, read twice from now, where it
    /// has stopped, as [`Controller::arrive`] tells it, within
    /// [`ARRIVE_DEG`] of the goal; else none. It only reads.
    fn rests_there(&mut self, id: u8, goal: u16) -> Result<Option<u16>> {
        let first = self.again(|b| b.present(id))?.value;
        std::thread::sleep(ARRIVAL_POLL);
        let read = self.again(|b| b.present(id))?.value;
        let at = one_turn(id, read.position)?;
        // In plain counts, as a move never crosses the seam.
        let left = geometry::deg_of(f64::from(at.abs_diff(goal)));
        let rests = !read.moving && first.position == read.position;
        Ok((rests && left <= ARRIVE_DEG).then_some(at))
    }

    /// Show the feed, where there is one, the servo resting while the one
    /// on `moving` moves. Only shown, so nothing here fails or slows the
    /// move: a lost reply isn't asked for again, and is waited for no
    /// longer than a check ([`ARRIVAL_POLL`]).
    fn read_resting(&mut self, moving: u8) {
        let Some(feed) = &mut self.feed else {
            return;
        };
        let Some(id) = feed.resting(moving) else {
            return;
        };
        let Ok(read) = self.bus.present_within(id, ARRIVAL_POLL) else {
            return;
        };
        if let Ok(raw) = one_turn(id, read.value.position) {
            // One this controller drove was left limp ([`Self::run`]).
            let torque = self.touched.contains(&id).then_some(false);
            feed.read(id, raw, &read, torque);
        }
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
    ///
    /// The correction is read with the position in one reply that no
    /// other's can pass for, and one no servo can hold is never written
    /// back. After, the servo must hold it and read as before, or it isn't
    /// driven (#4009).
    fn turns_known(&mut self, id: u8) -> Result<u16> {
        let present = self.read(id)?;
        let left = self.left.iter().find(|l| l.0 == id).map(|l| l.1);
        let unfinished = self.kept.iter().any(|k| k.0 == id);
        if !unfinished && left.is_some_and(|l| untouched(present, l)) {
            return Ok(present);
        }
        let mut before = self.again(|b| b.frame(id))?.value;
        let correction = match self.kept.iter().find(|k| k.0 == id) {
            Some(k) => k.1,
            None if !before.holds() => return Err(ControlError::BadCorrection { id }),
            None => {
                self.kept.push((id, before.correction));
                before.correction
            }
        };
        // Each try is safe ([`Bus::forget_turns`]): one lost reply
        // doesn't end it, as the correction kept here is lost with this
        // controller (Vernon 244 on #3052).
        let mut tries = 1;
        loop {
            let failed = match self.bus.forget_turns(id, correction) {
                Ok(()) => {
                    let after = self.again(|b| b.frame(id))?.value;
                    if after.correction == correction && same_place(before, after) {
                        self.kept.retain(|k| k.0 != id);
                        let present = one_turn(id, after.position)?;
                        self.leave(id, present);
                        return Ok(present);
                    }
                    before = after;
                    ControlError::FrameLost { id }
                }
                Err(e) => e.into(),
            };
            if tries == FORGET_TRIES {
                return Err(failed);
            }
            tries += 1;
        }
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
        let mid = centred.and_then(|a| one_turn(id, a.value))?;
        // Its counts start again from here, but it is as past as it was.
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        for k in known.iter_mut().filter(|k| k.0 == id) {
            k.1 = k.1.map(|_| [mid; 2]);
        }
        drop(known);
        // A recentre clears the servo's turn count too (#3056).
        self.leave(id, mid);
        Ok((raw, mid))
    }
}

/// The count `value` the servo on `id` read, as a raw count in one turn,
/// 0 to [`MAX_POSITION`]; any other is [`ControlError::BadReading`].
fn one_turn(id: u8, value: i16) -> Result<u16> {
    u16::try_from(value)
        .ok()
        .filter(|v| *v <= MAX_POSITION)
        .ok_or(ControlError::BadReading { id, value })
}

/// Whether a servo's shaft stands where it did, whatever correction it
/// held then and holds now: its reading and its correction give the
/// shaft's own count (bench, #3056). A servo just let go may sag as its
/// turns are forgotten, so within [`REST_DEG`].
fn same_place(before: feetech::Frame, now: feetech::Frame) -> bool {
    let shaft = |f: feetech::Frame| {
        let turn = i32::from(geometry::COUNTS_PER_TURN);
        let count = i32::from(f.position) + feetech::shift_of(f.correction);
        u16::try_from(count.rem_euclid(turn)).expect("within a turn")
    };
    off_deg(shaft(now), shaft(before)) <= REST_DEG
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
pub(super) mod tests;
