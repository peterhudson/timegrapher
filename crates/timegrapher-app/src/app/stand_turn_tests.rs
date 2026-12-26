//! A stand turning the watch for a guided test (#3030, S9b), with a
//! stand of the test's own in core's place: it turns the watch to each
//! position before it settles and never while a reading is open, the
//! read-back note lands under the table, a failure leaves the test to
//! the hand, and Stop stops a move where it is.

use super::*;
use crate::app::tests::{queued_capture, synthetic};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use timegrapher_core::session::Position as StandPosition;
use timegrapher_core::stand::note;

/// What the stand was asked, in order: "turn CH", "start", "end".
pub(crate) type Log = Arc<Mutex<Vec<String>>>;

/// How [`TestStand::open`] opens a stand in a test on this thread: a
/// stand of the test's own in place of the station's (#3062, A4).
pub(crate) type Opener = Arc<dyn Fn() -> Result<Box<dyn Drive>, String> + Send + Sync>;

thread_local! {
    pub(crate) static OPENER: std::cell::RefCell<Option<Opener>> =
        const { std::cell::RefCell::new(None) };
    /// While [`OPENER`] is set, whether the stand can't turn the watch, as
    /// core's settings would say ([`super::unready`]).
    pub(crate) static UNREADY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Stands opened on this thread are `fake`s noting to `log`.
pub(crate) fn open_fakes(log: &Log) {
    let log = Arc::clone(log);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || Ok(Box::new(fake(&log)) as Box<dyn Drive>)));
    });
}

/// Stands opened on this thread are `fake`s noting to `log`, none yet
/// confirmed to match its drawing: each asks first.
pub(crate) fn open_fakes_unconfirmed(log: &Log) {
    let log = Arc::clone(log);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let f = Fake {
                confirmed: false,
                ..fake(&log)
            };
            Ok(Box::new(f) as Box<dyn Drive>)
        }));
    });
}

/// Stands opened on this thread are `fake`s noting to `log` that fail
/// every turn to `at`, as a stand outside its limits does (#3062, A5).
pub(crate) fn open_fakes_failing_at(log: &Log, at: StandPosition) {
    open_fakes_failing_once(log, at, &Arc::new(AtomicBool::new(true)));
}

/// As [`open_fakes_failing_at`], each turn to `at` failing only once
/// `release` is set, so a test reads the turn before it fails.
pub(crate) fn open_fakes_failing_once(log: &Log, at: StandPosition, release: &Arc<AtomicBool>) {
    let log = Arc::clone(log);
    let release = Arc::clone(release);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let mut f = fake(&log);
            f.hold = Some((at, Arc::clone(&release)));
            f.fail_at = Some(at);
            Ok(Box::new(f) as Box<dyn Drive>)
        }));
    });
}

/// Stands opened on this thread are `fake`s noting to `log` whose turn
/// to `at` arrives only once `release` is set, as a servo slow to get
/// there: a test reads the run while the stand still turns (Vernon 274 on
/// #3114). Set `release` before the stand is let go, which waits for it.
pub(crate) fn open_fakes_holding(log: &Log, at: StandPosition, release: &Arc<AtomicBool>) {
    let log = Arc::clone(log);
    let release = Arc::clone(release);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let mut f = fake(&log);
            f.hold = Some((at, Arc::clone(&release)));
            Ok(Box::new(f) as Box<dyn Drive>)
        }));
    });
}

/// [`open_fakes_holding`], the turn to `at` ending part way once released,
/// as one Stop Test stops does (#3514).
pub(crate) fn open_fakes_cut_short(log: &Log, at: StandPosition, release: &Arc<AtomicBool>) {
    let log = Arc::clone(log);
    let release = Arc::clone(release);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let mut f = fake(&log);
            f.hold = Some((at, Arc::clone(&release)));
            f.fail_at = Some(at);
            Ok(Box::new(f) as Box<dyn Drive>)
        }));
    });
}

/// [`open_fakes_holding`], doing `fault` once as well.
pub(crate) fn open_fakes_holding_with(
    log: &Log,
    at: StandPosition,
    release: &Arc<AtomicBool>,
    fault: Fault,
) {
    let (log, release) = (Arc::clone(log), Arc::clone(release));
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let mut f = fake(&log);
            f.hold = Some((at, Arc::clone(&release)));
            f.faults = VecDeque::from([fault.clone()]);
            Ok(Box::new(f) as Box<dyn Drive>)
        }));
    });
}

/// Stands opened on this thread are `fake`s noting to `log`, confirmed
/// when first opened; opened again, as after Set Up, each asks first.
pub(crate) fn open_fakes_asking_again(log: &Log) {
    let log = Arc::clone(log);
    let opened = AtomicBool::new(false);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let mut f = fake(&log);
            f.confirmed = !opened.swap(true, Ordering::SeqCst);
            Ok(Box::new(f) as Box<dyn Drive>)
        }));
    });
}

/// What a [`Fake`] does once, as it is asked `when` ("turn CB", "starts
/// CB", "ends CB").
#[derive(Clone)]
pub(crate) enum Fault {
    /// Found off its position, both servos read inside their limits.
    Slip(&'static str),
    /// Its servos can't be read.
    Unread(&'static str),
    /// Nothing: asked once more before the next.
    None(&'static str),
}

/// Stands opened on this thread are `fake`s noting to `log` that do
/// `faults` in turn, each once, and carry on after one slip as core's
/// [`Turner::carries_on`] does (#3415).
pub(crate) fn open_fakes_with(log: &Log, faults: &[Fault]) {
    let log = Arc::clone(log);
    let faults = faults.to_vec();
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let mut f = fake(&log);
            f.faults = faults.clone().into();
            Ok(Box::new(f) as Box<dyn Drive>)
        }));
    });
}

/// A stand in a test: it notes every ask, fails a turn to `fail_at`, and
/// notes the reading of `noted` as moved.
struct Fake {
    log: Log,
    fail_at: Option<StandPosition>,
    noted: Option<&'static str>,
    /// While set, a turn waits for the stop flag, as a long move would.
    slow: Option<Arc<AtomicBool>>,
    /// A turn to this position arrives once the flag is set.
    hold: Option<(StandPosition, Arc<AtomicBool>)>,
    /// Why a reading start is refused, as core's when a servo isn't at
    /// the position (Norm 200 on #3182).
    refuse_start: Option<String>,
    /// Whether the person has said the stand matches its drawing: until
    /// then it asks first (plan #3198 step 3).
    confirmed: bool,
    /// Its faults to come, and whether the last was a slip.
    faults: VecDeque<Fault>,
    moved: bool,
    /// Slips since a visit last held.
    slips: u32,
    /// Where it last turned the watch.
    at: String,
}

impl Fake {
    /// Note `what`, and fail as the next fault says if it is its turn.
    fn faulted(&mut self, what: &str) -> Result<(), String> {
        self.moved = false;
        let (when, moved, why) = match self.faults.front() {
            Some(Fault::Slip(w)) => (*w, true, Some(SLIPPED)),
            Some(Fault::Unread(w)) => (*w, false, Some("a servo didn't answer")),
            Some(Fault::None(w)) => (*w, false, None),
            None => return Ok(()),
        };
        if when != what {
            return Ok(());
        }
        self.faults.pop_front();
        let Some(why) = why else {
            return Ok(());
        };
        self.moved = moved;
        self.confirmed = false;
        Err(why.into())
    }
}

/// The fault of a reading a [`Fake`] flags, and its words after the label.
const NOTED: note::Fault = note::Fault::Moved {
    deg: 2.5,
    allowed_deg: 1.0,
};
const NOTED_WORDS: &str = "the stand moved 2.5° while this position was measured, more than the \
                           1° a reading allows.";

/// Why a [`Fake`] that slipped fails.
pub(crate) const SLIPPED: &str = "the stand's rotation servo is at +62°, not at +90°";

impl Drive for Fake {
    fn turn(&mut self, stop: Stop) -> Result<(), String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("turn {}", named(&stop)));
        if let Some(stop) = &self.slow {
            let began = Instant::now();
            // Long enough to outlast Stop Test keeping the take: a stop is
            // what ends it, not the time.
            while !stop.load(Ordering::Relaxed) && began.elapsed() < Duration::from_secs(120) {
                std::thread::sleep(Duration::from_millis(1));
            }
            self.log.lock().unwrap().push("stopped".into());
            return Err("stopped".into());
        }
        if let Some((at, release)) = &self.hold {
            let began = Instant::now();
            while stop == *at
                && !release.load(Ordering::Relaxed)
                && began.elapsed() < Duration::from_secs(120)
            {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        self.at = named(&stop);
        self.faulted(&format!("turn {}", named(&stop)))?;
        match self.fail_at {
            Some(f) if stop == f => Err("the stand's tilt servo is outside its limits".into()),
            _ => Ok(()),
        }
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        self.log.lock().unwrap().push("start".into());
        self.faulted(&format!("starts {}", self.at))?;
        self.refuse_start.clone().map_or(Ok(()), Err)
    }
    fn reading_ends(&mut self) -> Option<note::Fault> {
        self.log.lock().unwrap().push("end".into());
        (self.noted == Some(self.at.as_str())).then_some(NOTED)
    }
    fn reading_held(&mut self, whole: bool) -> Result<Option<note::Fault>, String> {
        let fault = self.reading_ends();
        self.faulted(&format!("ends {}", self.at))?;
        self.slips *= u32::from(!whole);
        Ok(fault)
    }
    fn visit_starts(&mut self) -> Result<(), String> {
        let what = format!("starts {}", self.at);
        self.log.lock().unwrap().push(what.clone());
        self.faulted(&what)
    }
    fn visit_ends(&mut self) -> Result<(), String> {
        let what = format!("ends {}", self.at);
        self.log.lock().unwrap().push(what.clone());
        self.faulted(&what)?;
        self.slips = 0;
        Ok(())
    }
    fn moved(&self) -> bool {
        self.moved
    }
    fn carries_on(&mut self) -> bool {
        self.slips += u32::from(self.moved);
        let on = self.moved && self.slips == 1;
        self.confirmed |= on;
        on
    }
    fn confirmed(&self) -> bool {
        self.confirmed
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        self.log.lock().unwrap().push("read".into());
        Ok(POSE)
    }
    fn confirm(&mut self) {
        self.log.lock().unwrap().push("confirmed".into());
        self.confirmed = true;
    }
}

/// Where a [`Fake`] stand's servos read.
const POSE: setup::Pose = setup::Pose {
    tilt_deg: 0.0,
    rotation_deg: 12.5,
};

/// A stop as the log names it: a position's code, typed angles' name.
fn named(stop: &Stop) -> String {
    match stop {
        Stop::Position(p) => p.code().into(),
        Stop::Typed { name, .. } => name.clone(),
    }
}

fn fake(log: &Log) -> Fake {
    Fake {
        log: Arc::clone(log),
        fail_at: None,
        noted: None,
        slow: None,
        hold: None,
        refuse_start: None,
        confirmed: true,
        faults: VecDeque::new(),
        moved: false,
        slips: 0,
        at: String::new(),
    }
}

/// A bench listening, with `test` begun on it and `stand` turning it.
fn bench_with(
    test: guided::Test,
    stand: impl Drive + 'static,
    base: &str,
) -> (TimegrapherApp, impl Drop) {
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-{base}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(test);
    let stop = Arc::new(AtomicBool::new(false));
    app.test_stand_turns(TestStand::with(stop, Default::default(), move || {
        Ok(Box::new(stand))
    }));
    (app, Gone { _input: tx, dir })
}

/// The input, held open while the test runs, and its folder, gone at
/// the end of a test.
struct Gone {
    _input: std::sync::mpsc::Sender<Event>,
    dir: std::path::PathBuf,
}

impl Drop for Gone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Follow the stand at `t` until `done` holds, as frames would.
fn follow_until(app: &mut TimegrapherApp, t: f64, done: impl Fn(&TimegrapherApp) -> bool) {
    let began = Instant::now();
    while !done(app) {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the stand never answered"
        );
        app.follow_stand_at(Some(t));
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn test_of(app: &TimegrapherApp) -> &guided::Test {
    app.bench.test.guided.as_ref().unwrap()
}

fn moving(app: &TimegrapherApp) -> bool {
    test_of(app).stand_moving
}

/// Run the test on, the stand answering: each position settles from
/// when the stand got there and is measured; returns the time after the
/// last is measured.
fn run_through(app: &mut TimegrapherApp, n: usize) -> f64 {
    let mut t = 100.0;
    follow_until(app, t, |a| !moving(a));
    for i in 0..n {
        // Settling, then measuring, then measured.
        for dt in [0.25, 1.0, 2.6] {
            app.follow_stand_at(Some(t + dt));
        }
        t += 2.6;
        assert_eq!(
            test_of(app).stretches().len(),
            i + 1,
            "position {i} measured"
        );
        if i + 1 < n {
            // Asked to turn on: no Start until the stand is there.
            let test = app.bench.test.guided.as_mut().unwrap();
            assert_eq!(test.tick(t), guided::Phase::Moving, "turning on from {i}");
            assert_eq!(test.stand_fault, None);
            follow_until(app, t, |a| !moving(a) && test_of(a).step == i + 1);
            assert_eq!(
                app.bench.take.position,
                test_of(app).position(),
                "noted as a move"
            );
        }
    }
    t
}

/// The stand turns the watch to the first position before the test
/// begins, then on from each once measured; it never turns while a
/// reading is open, and each reading is started and ended on it.
#[test]
fn the_stand_turns_the_watch_through_a_positions_test() {
    let log = Log::default();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "positions");
    // Waiting for the stand: the test hasn't begun.
    assert_eq!(
        app.bench.test.guided.as_mut().unwrap().tick(50.0),
        guided::Phase::Moving
    );
    assert_eq!(test_of(&app).began_s(), None);
    run_through(&mut app, guided::ORDER.len());
    // The test began where the stand got there, not when it was asked.
    assert_eq!(test_of(&app).began_s(), Some(100.0));
    // The last position's reading ends once the stand is let go.
    app.stand_test_ended();
    follow_until(&mut app, 200.0, |a| a.bench.test.stand.is_none());
    let log = log.lock().unwrap().clone();
    let mut want = Vec::new();
    for p in guided::ORDER.iter() {
        want.push(format!("turn {}", p.core().code()));
        want.push("start".to_string());
        want.push("end".to_string());
    }
    assert_eq!(log, want);
}

/// The Dynamic Poise test's eight stops, the same way.
#[test]
fn the_stand_turns_the_watch_through_a_dynamic_poise() {
    let log = Log::default();
    let test = guided::Test::poise().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "poise");
    run_through(&mut app, 8);
    let turns: Vec<String> = (log.lock().unwrap().iter())
        .filter(|l| l.starts_with("turn"))
        .cloned()
        .collect();
    let want: Vec<String> = (guided::POISE_ORDER.iter())
        .map(|p| format!("turn {}", p.core().code()))
        .collect();
    assert_eq!(turns, want);
}

/// A Positions Test of Ten (#3062, step A1b): the stand turns the watch
/// to each of its ten stops in the test's order, 45° stops included.
#[test]
fn the_stand_turns_the_watch_through_a_test_of_ten() {
    let log = Log::default();
    let test = guided::Test::of_list(guided::List::Ten).timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "ten");
    run_through(&mut app, 10);
    let turns: Vec<String> = (log.lock().unwrap().iter())
        .filter(|l| l.starts_with("turn"))
        .cloned()
        .collect();
    let want: Vec<String> = (guided::TEN_ORDER.iter())
        .map(|p| format!("turn {}", p.core().code()))
        .collect();
    assert_eq!(turns, want);
}

/// A reading the stand moved during gets core's note under the table;
/// a reading given up part way (Restart) is ended with no note kept.
#[test]
fn a_reading_the_stand_moved_during_is_noted() {
    let log = Log::default();
    let mut stand = fake(&log);
    let test = guided::Test::new().timed(0.5, 2.0);
    let label = test.row_label(0);
    stand.noted = Some(guided::ORDER[0].core().code());
    let (mut app, _gone) = bench_with(test, stand, "noted");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0, 102.6] {
        app.follow_stand_at(Some(t));
    }
    // The note comes in as the stand turns on to the next.
    follow_until(&mut app, 102.6, |a| {
        test_of(a).stand_notes().count() == 1 && test_of(a).step == 1
    });
    let note = test_of(&app).stand_notes().next().unwrap();
    assert_eq!(note, format!("{label}: {NOTED_WORDS}"));
    // Restart of the second position part way: its reading is given up.
    app.follow_stand_at(Some(103.5));
    app.apply_guided_action(guided::Action::Redo, 103.6);
    app.follow_stand_at(Some(103.6));
    app.stand_test_ended();
    follow_until(&mut app, 103.7, |a| a.bench.test.stand.is_none());
    let log = log.lock().unwrap().clone();
    assert_eq!(&log[log.len() - 2..], ["start", "end"], "given up");
    assert_eq!(test_of(&app).stand_notes().count(), 1);
}

/// A plan's position measured in one go, its measuring never seen under
/// way, is read as it ends all the same: only then does the stand turn on
/// (#3855).
#[test]
fn a_plans_position_heard_in_one_go_is_still_read_back() {
    let log = Log::default();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "one-go");
    app.bench.test.guided.as_mut().unwrap().unattended = true;
    let stand = app.bench.test.stand.as_ref().unwrap();
    stand.flags.unattended.store(true, Ordering::SeqCst);
    follow_until(&mut app, 100.0, |a| !moving(a));
    app.follow_stand_at(Some(100.0));
    follow_until(&mut app, 102.6, |a| test_of(a).step == 1);
    let turns = guided::ORDER.map(|p| format!("turn {}", p.core().code()));
    let asked = log.lock().unwrap().clone();
    assert_eq!(asked, [&*turns[0], "start", "end", &*turns[1]]);
}

/// A plan's position is read back once, however long the stand takes to
/// answer (#3855).
#[test]
fn a_plans_position_is_read_back_once() {
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&Log::default()), "once");
    let mut stand = app.bench.test.stand.take().unwrap();
    let (ask, asks) = mpsc::channel();
    stand.asks = Some(ask);
    let mut t = guided::Test::new().timed(0.5, 2.0);
    t.unattended = true;
    t.tick(0.0);
    for _ in 0..3 {
        let phase = t.tick(2.6);
        follow_reading(&mut stand, &t, phase);
    }
    let asked: Vec<_> = asks.try_iter().collect();
    assert!(
        matches!(asked[..], [Ask::Start, Ask::End(Some(0))]),
        "{asked:?}"
    );
}

/// A step's note goes with its reading: measured again, it is gone, and
/// a note for a step not measured is never kept.
#[test]
fn a_note_goes_with_its_reading() {
    let mut t = guided::Test::new().timed(0.5, 2.0);
    t.tick(0.0);
    t.note_stand(0, "early".into());
    assert_eq!(t.stand_notes().count(), 0, "not measured yet");
    assert_eq!(t.tick(2.6), guided::Phase::Turn);
    t.note_stand(0, "DU moved".into());
    assert_eq!(t.stand_notes().collect::<Vec<_>>(), ["DU moved"]);
    t.redo(3.0);
    assert_eq!(t.stand_notes().count(), 0);
}

/// A turn that fails part way: its torque is off (core's), nothing more
/// is asked of the stand, and the test ends as Stop Test ends it, the
/// position measured keeping its row, saying why (Hugh 179 on #3146).
#[test]
fn a_stand_that_fails_part_way_stops_the_test() {
    let log = Log::default();
    let mut stand = fake(&log);
    stand.fail_at = Some(guided::ORDER[1].core());
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "fails");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0, 102.6] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 102.6, |a| a.bench.test.stand.is_none());
    assert!(!app.guided_running(), "the test ended");
    let t = test_of(&app);
    assert_eq!(t.readings_so_far().len(), 1, "step 0's row is kept");
    assert_eq!(
        app.message.as_ref().map(|m| m.0.as_str()),
        Some(
            "The Positions Test stopped\nThe stand couldn't turn the watch: the stand's tilt \
             servo is outside its limits."
        )
    );
    let first = format!("turn {}", guided::ORDER[0].core().code());
    let next = format!("turn {}", guided::ORDER[1].core().code());
    assert_eq!(
        *log.lock().unwrap(),
        [first, "start".into(), "end".into(), next]
    );
}

/// The same in a Dynamic Poise: the words name it.
#[test]
fn a_dynamic_poise_whose_stand_fails_says_so() {
    let log = Log::default();
    let test = guided::Test::poise().timed(0.5, 2.0);
    let second = guided::POISE_ORDER[1].core();
    let mut stand = fake(&log);
    stand.fail_at = Some(second);
    let (mut app, _gone) = bench_with(test, stand, "poise-fails");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0, 102.6] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 102.6, |a| a.bench.test.stand.is_none());
    assert!(!app.guided_running());
    let said = app.message.as_ref().map(|m| m.0.as_str()).unwrap_or("");
    assert!(
        said.starts_with("The Dynamic Poise Test stopped\n"),
        "{said}"
    );
}

/// A stand that can't be opened: nothing was measured, so the test stops
/// before it begins, keeps no take and asks nothing, saying why (Hugh 179
/// on #3146), the reason's own full stop not doubled (Hugh 183).
#[test]
fn a_stand_that_cant_open_stops_the_test_before_it_begins() {
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-open-{}", std::process::id()));
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    let stop = Arc::new(AtomicBool::new(false));
    app.test_stand_turns(TestStand::with(stop, Default::default(), || {
        Err(
            "its controller isn't connected (simulated controller 1, servos on bus IDs 1 and 2)."
                .into(),
        )
    }));
    follow_until(&mut app, 100.0, |a| a.bench.test.stand.is_none());
    assert!(app.bench.test.guided.is_none(), "no test remains");
    assert_eq!(app.bench.test.test_keep, None, "no take to keep");
    assert_eq!(
        app.message.as_ref().map(|m| m.0.as_str()),
        Some(
            "The Positions Test stopped before it began\nThe stand couldn't turn the watch: its \
             controller isn't connected (simulated controller 1, servos on bus IDs 1 and 2)."
        )
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Stop Test while the stand turns the watch: the move stops part way
/// (core switches its torque off where it is), and the stand is let go.
#[test]
fn stop_test_stops_a_move_part_way() {
    let log = Log::default();
    let stop = Arc::new(AtomicBool::new(false));
    let mut stand = fake(&log);
    stand.slow = Some(Arc::clone(&stop));
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-stop-{}", std::process::id()));
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    app.test_stand_turns(TestStand::with(stop, Default::default(), move || {
        Ok(Box::new(stand))
    }));
    let began = Instant::now();
    while log.lock().unwrap().is_empty() {
        assert!(began.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
    app.stop_test();
    // Stop Test alone stops the move: wait on the log, the stand still
    // held (Vernon 244 on #3052).
    let began = Instant::now();
    while log.lock().unwrap().len() < 2 {
        assert!(began.elapsed() < Duration::from_secs(2), "the move went on");
        std::thread::sleep(Duration::from_millis(1));
    }
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(*log.lock().unwrap(), [first.as_str(), "stopped"]);
    // The stand's "stopped" is the person's Stop, so the status bar
    // blames no stand (Vernon 333 on #3238).
    let began = Instant::now();
    while app.bench.test.stand.is_some() {
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "the thread went on"
        );
        app.follow_stand_at(None);
        std::thread::sleep(Duration::from_millis(1));
    }
    let said = app.message.as_ref().map_or("", |m| m.0.as_str());
    assert!(!said.contains("stand"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Listening that stops under a test (an input that failed) stops the
/// stand and the test, and the stand adds nothing to the input's own
/// words on the status bar (Hugh 179 on #3146).
#[test]
fn listening_stopped_stops_the_stand() {
    let log = Log::default();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "stopped");
    follow_until(&mut app, 100.0, |a| !moving(a));
    app.message = None;
    app.bench.recording.capture = None;
    follow_until(&mut app, 100.5, |a| a.bench.test.stand.is_none());
    assert!(!app.guided_running());
    let said = app.message.as_ref().map_or("", |m| m.0.as_str());
    assert!(!said.contains("stand"), "{said}");
}

/// Listening that stops while the sheet asks: the sheet goes at once,
/// and the status bar keeps the input's own words, not "you said it
/// doesn't match" (Vernon 333 on #3238).
#[test]
fn listening_stopped_while_the_sheet_asks_says_nothing_of_the_stand() {
    let log = Log::default();
    let stand = Fake {
        confirmed: false,
        ..fake(&log)
    };
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "confirm-stopped");
    follow_until(&mut app, 100.0, |a| {
        a.bench.test.stand.as_ref().is_some_and(TestStand::asking)
    });
    app.message = None;
    app.bench.recording.capture = None;
    app.follow_stand_at(Some(100.0));
    assert!(app.asking_stand().is_none(), "the sheet goes");
    follow_until(&mut app, 100.5, |a| a.bench.test.stand.is_none());
    assert!(!app.guided_running());
    let said = app.message.as_ref().map_or("", |m| m.0.as_str());
    assert!(
        !said.contains("stand") && !said.contains("drawing"),
        "{said}"
    );
    assert_eq!(*log.lock().unwrap(), ["read"], "nothing turned");
}

/// With no stand picked for the station, a test waits for the watch to
/// be turned by hand as before: nothing moves, nothing is opened.
#[test]
fn with_no_stand_the_user_turns_the_watch() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    app.stand_begins_test();
    assert!(app.bench.test.stand.is_none());
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(!t.stand_moving);
    assert!(matches!(t.tick(10.0), guided::Phase::Settling(_)));
}

/// Through the app's own wiring: a Positions Test started on a station
/// whose stand's controller isn't plugged in opens the stand as it
/// begins, and the frames follow it, stopping the test before it begins
/// with the stand's reason (Vernon 244 on #3052, Hugh 179 on #3146).
#[test]
fn a_test_on_a_station_whose_stand_isnt_plugged_in_stops_before_it_begins() {
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-wired-{}", std::process::id()));
    let mut app = synthetic(20.0, 0.0);
    let _tx = queued_capture(&mut app, &dir);
    let station = app.bench.station;
    // No OTG_SIM_STAND here: no simulated controller is listed.
    app.stations[station].stand =
        Some(serde_json::from_str(r#"{"controller":{"sim":99},"bus_ids":[1,2]}"#).unwrap());
    app.start_guided(None);
    assert!(app.bench.test.stand.is_some(), "{:?}", app.message);
    let began = Instant::now();
    while app.bench.test.stand.is_some() {
        assert!(began.elapsed() < Duration::from_secs(5), "never followed");
        app.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.bench.test.guided.is_none());
    let said = app.message.as_ref().map_or("", |m| m.0.as_str());
    assert!(
        said.starts_with(
            "The Positions Test stopped before it began\nThe stand couldn't turn the watch: its \
             controller isn't connected ("
        ),
        "{said}"
    );
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The stand fails part way: the finished test's words carry no stand
/// reason, which is on the status bar alone (Vernon 244 on #3052).
#[test]
fn a_test_stopped_after_its_stand_failed_reads_as_finished() {
    let log = Log::default();
    let mut stand = fake(&log);
    stand.fail_at = Some(guided::ORDER[1].core());
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "fails-stop");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0, 102.6] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 102.6, |a| a.bench.test.stand.is_none());
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.stand_fault, None);
    let phase = t.tick(104.0);
    assert_eq!(phase, guided::Phase::Finished);
    let (_, detail, _) = guided::phase_words(t, phase);
    assert!(!detail.contains("stand"), "{detail}");
}

/// The stand's thread hands its stand whatever stop the test asks for
/// (#3062, A1a): typed angles reach it as typed, never as a named
/// position, and a refusal comes back in the stand's own words.
#[test]
fn the_stands_thread_turns_to_any_stop() {
    let log = Log::default();
    let wrist = Stop::Typed {
        name: "Wrist Out".into(),
        tilt_deg: 30.0,
        rotation_deg: 90.0,
    };
    let stand = Fake {
        fail_at: Some(StandPosition::CH),
        ..fake(&log)
    };
    let (ask, asks) = mpsc::channel();
    let (answer, answers) = mpsc::channel();
    for a in [
        Ask::Turn(wrist.clone()),
        Ask::Turn(StandPosition::H3.into()),
        Ask::Turn(StandPosition::CH.into()),
    ] {
        ask.send(a).unwrap();
    }
    drop(ask);
    run(
        move || Ok(Box::new(stand)),
        &Flags::default(),
        asks,
        answer,
        &Motion::default(),
    );
    assert_eq!(
        *log.lock().unwrap(),
        ["turn Wrist Out", "turn 3H", "turn CH"]
    );
    assert_eq!(
        answers.iter().collect::<Vec<_>>(),
        [
            Answer::Arrived,
            Answer::Arrived,
            Answer::Failed("the stand's tilt servo is outside its limits".into()),
        ]
    );
}

/// A reading core refuses to start, as when a servo was knocked more
/// than 2° off the position during the settle (Norm 200 on #3182): the
/// stand stops, the step's measurement is given up, so nothing is kept
/// against it (Norm 212 on #3185), and the test stops; as it is the
/// first position, before it began, saying core's words (Hugh 179).
#[test]
fn a_reading_the_stand_refuses_to_start_keeps_nothing() {
    let log = Log::default();
    let why = "the stand's tilt servo is at +92.5°, more than 2° from +90° where this position \
               holds it, so no reading starts";
    let stand = Fake {
        refuse_start: Some(why.into()),
        ..fake(&log)
    };
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "refused-start");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 101.0, |a| a.bench.test.stand.is_none());
    assert!(app.bench.test.guided.is_none(), "nothing kept");
    assert_eq!(
        app.message.as_ref().map(|m| m.0.clone()),
        Some(format!(
            "The Positions Test stopped before it began\nThe stand couldn't turn the watch: {why}."
        ))
    );
    // Nothing more was asked of the stand: no reading was ended on it.
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(*log.lock().unwrap(), [first.as_str(), "start"]);
}

/// A [`Fake`] that starts the first reading and refuses every one after,
/// saying `why`.
struct RefusesAgain {
    fake: Fake,
    starts: usize,
    why: &'static str,
}

impl Drive for RefusesAgain {
    fn turn(&mut self, stop: Stop) -> Result<(), String> {
        self.fake.turn(stop)
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        self.starts += 1;
        self.fake.reading_starts()?;
        match self.starts {
            1 => Ok(()),
            _ => Err(self.why.into()),
        }
    }
    fn reading_ends(&mut self) -> Option<note::Fault> {
        self.fake.reading_ends()
    }
    fn confirmed(&self) -> bool {
        self.fake.confirmed()
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        self.fake.pose()
    }
    fn confirm(&mut self) {
        self.fake.confirm()
    }
}

/// Vernon 404 on #3386: the first position measures, the person presses
/// Measure Again, and the stand refuses the restarted reading's start.
/// Time was measured before that attempt, so it says the test stopped,
/// not that it stopped before it began, though nothing is kept (Hugh 211:
/// a refusal takes back only its own attempt's time).
#[test]
fn a_reading_refused_after_measure_again_says_stopped() {
    let log = Log::default();
    let why = "the stand's tilt servo is at +92.5°, more than 2° from +90° where this position \
               holds it, so no reading starts";
    let stand = RefusesAgain {
        fake: fake(&log),
        starts: 0,
        why,
    };
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "refused-after-redo");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0] {
        app.follow_stand_at(Some(t));
    }
    assert!(test_of(&app).measured_any(), "half a second measured");
    (app.bench.test.guided.as_mut().unwrap()).redo(101.2);
    for t in [101.3, 101.8] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 101.8, |a| a.bench.test.stand.is_none());
    assert!(app.bench.test.guided.is_none(), "nothing kept");
    assert_eq!(
        app.message.as_ref().map(|m| m.0.clone()),
        Some(format!(
            "The Positions Test stopped\nThe stand couldn't turn the watch: {why}."
        ))
    );
    let first = format!("turn {}", guided::ORDER[0].core().code());
    // The first reading given up ends, then the second start is refused.
    assert_eq!(
        *log.lock().unwrap(),
        [first.as_str(), "start", "end", "start"]
    );
}

/// Stop Test pressed after a reading's start is asked and before the
/// stand's refusal comes in: the person's Stop, so the status bar blames
/// no stand (Vernon 333 on #3238).
#[test]
fn stop_test_before_a_refused_start_comes_in_blames_no_stand() {
    let log = Log::default();
    let stand = Fake {
        refuse_start: Some("more than 2° off".into()),
        ..fake(&log)
    };
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "stop-refused-start");
    follow_until(&mut app, 100.0, |a| !moving(a));
    let mut t = 100.0;
    while !log.lock().unwrap().iter().any(|l| l == "start") {
        assert!(t < 102.0, "no reading start was asked");
        t += 0.05;
        app.follow_stand_at(Some(t));
        std::thread::sleep(Duration::from_millis(20));
    }
    // The refusal is on its way, not yet taken in.
    app.stop_test();
    follow_until(&mut app, t, |a| a.bench.test.stand.is_none());
    let said = app.message.as_ref().map_or("", |m| m.0.as_str());
    assert!(
        !said.contains("The stand couldn't turn the watch"),
        "{said}"
    );
}

/// Plan #3198 step 3: a stand not confirmed since the app last lost
/// track of it reads where it is and waits for the person, turning
/// nothing; Yes confirms it and the turn asked meanwhile goes ahead.
#[test]
fn an_unconfirmed_stand_asks_first_and_turns_on_yes() {
    let log = Log::default();
    let stand = Fake {
        confirmed: false,
        ..fake(&log)
    };
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "confirm-yes");
    follow_until(&mut app, 100.0, |a| {
        a.bench.test.stand.as_ref().is_some_and(TestStand::asking)
    });
    assert!(moving(&app), "the test waits");
    assert_eq!(*log.lock().unwrap(), ["read"], "nothing turned");
    // The step panel says it waits for the person, not that it turns
    // (Walter 233 on #3238).
    let words = |a: &mut TimegrapherApp| {
        let t = a.bench.test.guided.as_mut().unwrap();
        let phase = t.tick(100.0);
        (
            guided::phase_words(t, phase).1,
            guided::row_status(t, Some(phase)),
        )
    };
    let first_name = test_of(&app).step_name(0);
    assert_eq!(
        words(&mut app),
        (
            format!(
                "The stand turns the watch to {first_name} once you say it matches its drawing."
            ),
            Some("Waiting…")
        )
    );
    assert!(app.asking_stand().is_some());
    let s = app.bench.test.stand.as_mut().unwrap();
    assert_eq!(s.asking.as_ref().map(|a| a.0), Some(POSE));
    s.confirm(true);
    assert!(app.asking_stand().is_none());
    // After Yes, as the turn starts: turning, not waiting. The fake's turn
    // may already be done, so look only while it still turns.
    app.follow_stand_at(Some(100.0));
    if moving(&app) {
        assert_eq!(
            words(&mut app),
            (
                format!(
                    "The stand is turning the watch to {first_name}. It settles there, then is \
                     measured."
                ),
                Some("Turning…")
            )
        );
    }
    follow_until(&mut app, 100.0, |a| !moving(a));
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(*log.lock().unwrap(), ["read", "confirmed", first.as_str()]);
}

/// No: the stand turns nothing, and the test stops before it begins,
/// saying the person said the stand doesn't match its drawing.
#[test]
fn no_turns_nothing_and_stops_the_test() {
    let log = Log::default();
    let stand = Fake {
        confirmed: false,
        ..fake(&log)
    };
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "confirm-no");
    follow_until(&mut app, 100.0, |a| {
        a.bench.test.stand.as_ref().is_some_and(TestStand::asking)
    });
    app.bench.test.stand.as_mut().unwrap().confirm(false);
    follow_until(&mut app, 100.0, |a| a.bench.test.stand.is_none());
    assert_eq!(*log.lock().unwrap(), ["read"], "nothing turned");
    assert!(app.bench.test.guided.is_none());
    assert_eq!(
        app.message.as_ref().map(|m| m.0.as_str()),
        Some(
            "The Positions Test stopped before it began\nThe stand couldn't turn the watch: you \
             said it doesn't match its drawing."
        )
    );
}

/// A stand already confirmed asks nothing: the thread turns at once.
#[test]
fn a_confirmed_stand_asks_nothing() {
    let log = Log::default();
    let (ask, asks) = mpsc::channel();
    let (answer, answers) = mpsc::channel();
    ask.send(Ask::Turn(StandPosition::H3.into())).unwrap();
    drop(ask);
    let stand = fake(&log);
    run(
        move || Ok(Box::new(stand)),
        &Flags::default(),
        asks,
        answer,
        &Motion::default(),
    );
    assert_eq!(*log.lock().unwrap(), ["turn 3H"]);
    assert_eq!(answers.iter().collect::<Vec<_>>(), [Answer::Arrived]);
}

/// The words a frame of the window drew.
fn drawn(out: &egui::FullOutput) -> Vec<String> {
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// The sheet asks over the drawing, lists the three checks and the
/// hands-off line, and No opens Settings › Stations and waits there to
/// open Set Up at Match on the station's stand (plan #3198 step 3).
#[test]
fn the_confirm_sheet_asks_three_things_and_no_opens_set_up() {
    let log = Log::default();
    let stand = Fake {
        confirmed: false,
        ..fake(&log)
    };
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "confirm-sheet");
    follow_until(&mut app, 100.0, |a| {
        a.bench.test.stand.as_ref().is_some_and(TestStand::asking)
    });
    let ctx = crate::app::tests::themed();
    let station = app.bench.station;
    let title = app.station_title(station);
    // An egui sheet sizes itself on its first frame and draws on the next.
    let _ = ctx.run(crate::app::tests::screen(), |ctx| {
        app.stand_confirm_dialog(ctx)
    });
    let out = ctx.run(crate::app::tests::screen(), |ctx| {
        app.stand_confirm_dialog(ctx)
    });
    let words = drawn(&out);
    let want = [
        format!("Does {title}'s stand match its drawing?"),
        "• The stand is where the drawing shows it.".into(),
        "• The silver tube and the cradle are locked.".into(),
        "• The lead from the rotation servo to the tilt servo runs free.".into(),
        "It might not ask again before the app restarts, so keep the silver tube and the \
         cradle locked, even while you change the watch."
            .into(),
        "Yes, It Matches".into(),
        "No, Open Set Up".into(),
    ];
    for w in &want {
        assert!(words.contains(w), "{w} not in {words:?}");
    }
    // The question names one station: its mark before it (#3225).
    let colour = crate::app::stations::tape_in(app.station_tape(station));
    assert!(
        crate::app::stations::marked(&out, &want[0], colour),
        "no station mark before the question"
    );
    // A long name the user gave wraps beside the mark, inside the sheet
    // (Hugh 204 on #3304).
    let short = app.stations[station].name.clone();
    let long = "Weishi QC bench, left end of the second shelf";
    app.stations[station].name = long.into();
    let mut long_out = None;
    for _ in 0..2 {
        long_out = Some(ctx.run(crate::app::tests::screen(), |ctx| {
            app.stand_confirm_dialog(ctx)
        }));
    }
    let long_out = long_out.unwrap();
    let q = format!("Does {long}'s stand match its drawing?");
    let (rows, width) = (long_out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == q => {
                Some((t.galley.rows.len(), t.galley.rect.width()))
            }
            _ => None,
        })
        .expect("the long question");
    assert!(rows >= 2 && width <= CONFIRM_W, "{rows} rows, {width} wide");
    assert!(crate::app::stations::marked(&long_out, &q, colour));
    app.stations[station].name = short;
    for _ in 0..2 {
        let _ = ctx.run(crate::app::tests::screen(), |ctx| {
            app.stand_confirm_dialog(ctx)
        });
    }
    let no = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "No, Open Set Up" => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        })
        .unwrap();
    for pressed in [true, false] {
        let input = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(no),
                egui::Event::PointerButton {
                    pos: no,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
            ..crate::app::tests::screen()
        };
        let _ = ctx.run(input, |ctx| app.stand_confirm_dialog(ctx));
    }
    assert_eq!(app.stands.set_up_again, Some(station));
    assert_eq!(app.settings_tab, Some(Tab::Stations));
    follow_until(&mut app, 100.0, |a| a.bench.test.stand.is_none());
    assert_eq!(*log.lock().unwrap(), ["read"], "nothing turned");
}

/// Set Up asked for by a No waits only for the station to stop
/// listening; refused for anything else, it is dropped, so it never
/// opens long after (Vernon 333 on #3238).
#[test]
fn set_up_after_a_no_waits_only_for_listening() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = crate::app::tests::themed();
    // No stand picked for the station: "Pick a stand that is connected".
    app.stands.set_up_again = Some(app.bench.station);
    let _ = ctx.run(crate::app::tests::screen(), |ctx| {
        app.stand_confirm_dialog(ctx)
    });
    assert_eq!(app.stands.set_up_again, None);
    assert!(app.stands.setup.is_none());
}

/// A reading the stand flagged stays flagged once kept (#3053): the saved
/// take's `session.json` has its fault, position and stretch, and its
/// session file nothing v1.2.1 doesn't know (#3801). Opened again, the
/// take has the note, on that stretch.
#[test]
fn a_flagged_reading_keeps_its_note_with_the_take() {
    use crate::app::tests::reopened;
    let log = Log::default();
    let mut stand = fake(&log);
    let test = guided::Test::new().timed(0.5, 2.0);
    let label = test.row_label(1);
    stand.noted = Some(guided::ORDER[1].core().code());
    let (mut app, _gone) = bench_with(test, stand, "kept-note");
    let t = run_through(&mut app, 3);
    follow_until(&mut app, t, |a| test_of(a).stand_notes().count() == 1);
    // The sound kept, so the test's stretches are in the take's seconds.
    let base = std::env::temp_dir().join(format!("otg-stand-kept-note-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut r = Recorder::start(&base.join("rec"), app.info("test", 8000, 16)).unwrap();
    let sound = timegrapher_core::synth::SynthConfig {
        duration_s: 120.0,
        sample_rate: 8000,
        ..Default::default()
    };
    let sound = timegrapher_core::synth::generate(&sound, |_| 280.0, |_| 0.0);
    let start = std::time::SystemTime::now();
    for (second, samples) in (1..).zip(sound.samples.chunks(8000)) {
        r.write(&timegrapher_core::capture::Block {
            samples: samples.to_vec(),
            at: start + Duration::from_secs(second),
        })
        .unwrap();
    }
    app.bench.session.recorder = Some(r);
    // Kept as its analysis alone first, then with its sound: both have it.
    app.start_analysis_save(&base.join("analysis"));
    // Only that save is polled: the fake input, silent for over 3 s on a
    // slow computer, would count as failed.
    let since = Instant::now();
    while app.bench.keeping.analysis_save.is_some() && since.elapsed().as_secs() < 120 {
        app.poll_analysis_save();
        std::thread::sleep(Duration::from_millis(5));
    }
    let (analysis, _) = app.bench.keeping.analysis_kept_to.clone().expect("kept");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let take = app.bench.session.saved_to().unwrap().to_path_buf();
    app.bench.session.discard_recording();
    let text = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    assert!(!text.contains("stand_note"), "{text}");
    let m: Manifest = toml::from_str(&text).unwrap();
    let notes = note::in_folder(&take);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].fault, NOTED);
    assert_eq!(note::in_folder(&analysis), notes);
    let on: Vec<bool> = (m.recordings.iter())
        .map(|e| notes[0].overlaps(e.start_s, e.end_s))
        .collect();
    assert_eq!(on, [false, true, false]);
    let opened = reopened(&take);
    assert_eq!(opened.bench.take.stand_notes, notes);
    assert_eq!(
        guided::Kind::Positions.stand_words(&notes),
        [format!("{label}: {NOTED_WORDS}")]
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A take opened with a stand's note kept as finished words on an entry,
/// as before #3191, shows it under the take's tables (#3053); a new take
/// after it, and the next take opened with none, show none (Vernon 310).
#[test]
fn an_opened_take_brings_its_stand_note_back() {
    use crate::app::tests::opened_recording;
    let base = std::env::temp_dir().join(format!("otg-stand-note-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("flagged")).unwrap();
    let note = "Dial Down (DD): the stand moved 2.5° while this position was measured, \
                more than the 1° a reading allows.";
    let manifest = format!(
        "watch = \"Test\"\n\n\
         [[recording]]\nfile = \".\"\nposition = \"DU\"\nend_s = 20.0\nsettle_s = 0.0\n\n\
         [[recording]]\nfile = \".\"\nposition = \"DD\"\nstart_s = 20.0\nsettle_s = 0.0\n\
         stand_note = \"{note}\"\n"
    );
    std::fs::write(base.join("flagged").join(MANIFEST), manifest).unwrap();
    let mut app = opened_recording(&base.join("flagged"), "audio-001.wav", 40.0);
    let ctx = egui::Context::default();
    let marks = app.free_marks(&app.free_table(&ctx).unwrap());
    let shown = guided::Kind::Positions.stand_words(&marks.stand_notes);
    assert_eq!(shown, [note]);
    app.new_session();
    assert!(app.bench.take.stand_notes.is_empty());
    let plain = opened_recording(&base.join("plain"), "take.wav", 20.0);
    assert!(plain.bench.take.stand_notes.is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

/// Stop Test while a set-up stand turns: the move stops part way, so the
/// card and the Stand pane no longer say where it is; while it turned,
/// they said so (Vernon 360 on #3290).
#[test]
fn a_move_stopped_part_way_leaves_the_stand_not_known() {
    use crate::app::position_card::StandDoing;
    use crate::app::stand_row::tests::{sim_stand, two_found};
    let log = Log::default();
    let stop = Arc::new(AtomicBool::new(false));
    let mut stand = fake(&log);
    stand.slow = Some(Arc::clone(&stop));
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-lost-{}", std::process::id()));
    let mut app = synthetic(20.0, 0.0);
    app.stands_found(two_found());
    let id = sim_stand(2);
    app.station_mut().stand = Some(id.clone());
    // Known once turned there this run (Vernon 360).
    app.stand_motion(&id).set_lost(false);
    assert_eq!(app.stand_doing(), Some(StandDoing::Held));
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    let motion = app.stand_motion(&id);
    app.test_stand_turns(TestStand::with(stop, motion, move || Ok(Box::new(stand))));
    assert_eq!(app.stand_doing(), Some(StandDoing::Turning));
    let began = Instant::now();
    while log.lock().unwrap().is_empty() {
        assert!(began.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
    app.stop_test();
    let began = Instant::now();
    while app.bench.test.stand.is_some() {
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "the thread went on"
        );
        app.follow_stand_at(None);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.stand_doing(), Some(StandDoing::NotKnown));
    assert_eq!(app.position_sub_line(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A turn asked, then let go before the stand's thread takes it up (its
/// controller still opening): the thread ends without the turn, so the
/// stand isn't left turning for the rest of the run, and isn't known
/// (Vernon 360 on #3290).
#[test]
fn a_turn_let_go_before_it_starts_leaves_nothing_turning() {
    let stop = Arc::new(AtomicBool::new(false));
    let motion = Arc::new(Motion::default());
    motion.set_lost(false);
    let opening = Arc::clone(&stop);
    let mut stand = TestStand::with(stop, Arc::clone(&motion), move || {
        let began = Instant::now();
        while !opening.load(Ordering::Relaxed) && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        Err("let go while opening".into())
    });
    stand.turn(guided::ORDER[0].core().into());
    assert!(motion.moving(), "turning from the ask");
    let first = Some(guided::ORDER[0].core().into());
    assert_eq!(motion.to(), first, "where, from the ask");
    stand.turn(guided::ORDER[1].core().into());
    assert_eq!(motion.to(), first, "the next turn waits for this one");
    stand.let_go();
    drop(stand);
    assert!(!motion.moving(), "still turning after it was let go");
    assert_eq!(motion.to(), None);
    assert!(motion.lost());
}

/// The next turn asked just after a visit's read failed and ended the
/// stand's thread, as a Cycle asks one straight after the other: nothing
/// is there to turn it, so it isn't left turning, nor known (#3991).
#[test]
fn a_turn_asked_of_a_stand_that_has_failed_leaves_nothing_turning() {
    let mut stand = fake(&Log::default());
    stand.faults = vec![Fault::Unread("ends ")].into();
    let motion = Arc::new(Motion::default());
    let mut stand = TestStand::with(Arc::default(), Arc::clone(&motion), move || {
        Ok(Box::new(stand))
    });
    stand.visit_ends();
    let began = Instant::now();
    while !stand.ended() {
        assert!(began.elapsed() < Duration::from_secs(5), "it goes on");
        std::thread::sleep(Duration::from_millis(1));
    }
    stand.turn(StandPosition::H9.into());
    assert!(!motion.moving(), "turning with nothing to turn it");
    assert_eq!(motion.to(), None);
    assert!(motion.lost());
    assert!(!stand.ask_details(), "nothing would read them");
}

/// A reading core refuses to start (a servo more than 2° off, Norm 200):
/// the stand isn't where the card says, so the card and the Stand pane
/// no longer say it holds the watch (Vernon 360 on #3290).
#[test]
fn a_refused_reading_start_leaves_the_stand_not_known() {
    use crate::app::position_card::StandDoing;
    use crate::app::stand_row::tests::{sim_stand, two_found};
    let log = Log::default();
    let stand = Fake {
        refuse_start: Some("more than 2° off".into()),
        ..fake(&log)
    };
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-refused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = synthetic(20.0, 0.0);
    app.stands_found(two_found());
    let id = sim_stand(2);
    app.station_mut().stand = Some(id.clone());
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    let stop = Arc::new(AtomicBool::new(false));
    let motion = app.stand_motion(&id);
    app.test_stand_turns(TestStand::with(stop, motion, move || Ok(Box::new(stand))));
    follow_until(&mut app, 100.0, |a| !moving(a));
    assert_eq!(app.stand_doing(), Some(StandDoing::Held), "arrived");
    for t in [100.0, 100.25, 101.0] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 101.0, |a| a.bench.test.stand.is_none());
    assert_eq!(app.stand_doing(), Some(StandDoing::NotKnown));
    assert_eq!(app.position_sub_line(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A visit whose first read finds a slip as its end read is already asked
/// for (its run stopping just then) is left out once: the end read isn't
/// made, so it isn't counted as a second slip in a row (#3415).
#[test]
fn a_visit_left_out_at_its_first_read_is_not_read_again() {
    let log = Log::default();
    let mut stand = fake(&log);
    stand.faults = vec![Fault::Slip("starts CB"), Fault::Slip("ends CB")].into();
    let (ask, asks) = mpsc::channel();
    let (answer, answers) = mpsc::channel();
    for a in [
        Ask::Turn(StandPosition::CB.into()),
        Ask::VisitStarts,
        Ask::VisitEnds,
        Ask::Turn(StandPosition::H9.into()),
    ] {
        ask.send(a).unwrap();
    }
    drop(ask);
    let flags = Flags::default();
    flags.cycling.store(true, Ordering::SeqCst);
    let open = move || Ok(Box::new(stand) as Box<dyn Drive>);
    run(open, &flags, asks, answer, &Motion::default());
    assert_eq!(*log.lock().unwrap(), ["turn CB", "starts CB", "turn 9H"]);
    assert_eq!(
        answers.iter().collect::<Vec<_>>(),
        [
            Answer::Arrived,
            Answer::LeftOut(LeftOut::Moved, true),
            Answer::Arrived
        ]
    );
}

/// A bench whose stand, known to be at Crown Left, turns as `open` says;
/// its input held opening until [`begun`].
pub(in crate::app) fn ready(kind: NewTake, open: impl Fn(&Log)) -> (TimegrapherApp, Log) {
    let log = Log::default();
    open(&log);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let id: StandId = serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(id.clone());
    app.stand_motion(&id).set_lost(false);
    app.set_position(Position::CrownLeft);
    app.new_take(kind, false);
    assert_eq!(app.ready_test(), Some(kind));
    (app, log)
}

/// Start Test on [`ready`]'s bench, its input opened.
pub(in crate::app) fn begun(app: &mut TimegrapherApp, tag: &str) -> impl Drop {
    use crate::app::recording::opening::HOLD_OPEN;
    let dir = std::env::temp_dir().join(format!("otg-stand-ready-{tag}-{}", std::process::id()));
    HOLD_OPEN.with(|h| h.set(true));
    app.start_ready_test();
    HOLD_OPEN.with(|h| h.set(false));
    let (c, input) = crate::app::tests::quiet_input(&dir);
    app.opened_with(c);
    assert!(app.running(), "{:?}", app.message);
    Gone { _input: input, dir }
}

/// #3446: New Test turns no stand, so the card goes on saying where the
/// stand is until Start Test turns it to the test's first position.
#[test]
fn new_test_leaves_the_card_where_the_stand_is() {
    for (kind, first) in [
        (NewTake::Positions, guided::ORDER[0]),
        (NewTake::Poise, guided::POISE_ORDER[0]),
    ] {
        let (mut app, log) = ready(kind, open_fakes);
        assert_eq!(app.shown_position(), Position::CrownLeft, "{kind:?}");
        let _gone = begun(&mut app, "new-test");
        assert_eq!(app.shown_position(), first, "{kind:?}: turned to");
        follow_until(&mut app, 1.0, |a| !moving(a));
        assert_eq!(
            *log.lock().unwrap(),
            [format!("turn {}", first.core().code())]
        );
        app.bench.test.stand = None;
    }
}

/// A position picked on the card with a test set up turned the stand:
/// Cancel Test leaves the card there (#3447).
#[test]
fn cancel_test_leaves_the_card_where_a_pick_turned_the_stand() {
    let (mut app, _log) = ready(NewTake::Positions, open_fakes);
    app.bench.take.position = Position::CrownUp;
    app.leave_ready_test();
    assert_eq!(app.shown_position(), Position::CrownUp);
}

/// #3447: a test's take thrown away moves no stand, so the card stays at
/// the last position the stand got to, not where it was before New Test;
/// a stand that got nowhere leaves the card where it was.
#[test]
fn throw_away_leaves_the_card_where_the_stand_is() {
    let throw = |app: &mut TimegrapherApp| {
        app.pause();
        app.new_session();
        app.shown_position()
    };
    // At the first position.
    let (mut app, _log) = ready(NewTake::Positions, open_fakes);
    let _gone = begun(&mut app, "first");
    follow_until(&mut app, 1.0, |a| !moving(a));
    assert_eq!(throw(&mut app), guided::ORDER[0]);
    // On at the second.
    let (mut app, _log) = ready(NewTake::Positions, open_fakes);
    let _gone = begun(&mut app, "second");
    let t = app.bench.test.guided.take().unwrap();
    app.bench.test.guided = Some(t.timed(0.5, 2.0));
    run_through(&mut app, 1);
    follow_until(&mut app, 103.0, |a| test_of(a).step == 1);
    assert_eq!(throw(&mut app), guided::ORDER[1]);
    // It couldn't turn: never at the first, so back at Crown Left.
    let (mut app, _log) = ready(NewTake::Positions, |l| {
        open_fakes_failing_at(l, guided::ORDER[0].core())
    });
    let _gone = begun(&mut app, "failed");
    follow_until(&mut app, 1.0, |a| a.bench.test.guided.is_none());
    assert_eq!(app.shown_position(), Position::CrownLeft);
}

/// The same for a Power Reserve Test the stand turns through positions:
/// thrown away, the card stays where the stand last held the watch.
#[test]
fn a_reserve_cycle_thrown_away_leaves_the_card_where_the_stand_is() {
    use timegrapher_core::plan::RunDownPositions;
    let (mut app, _log) = ready(NewTake::PowerReserve, open_fakes);
    app.bench.test.reserve_positions = RunDownPositions::CycleSix;
    let _gone = begun(&mut app, "reserve");
    let began = Instant::now();
    while app.reserve_stand_follow(1.0) {
        assert!(began.elapsed() < Duration::from_secs(5), "never there");
        std::thread::sleep(Duration::from_millis(1));
    }
    let first = Position::of_core(StandPosition::ALL[0]).unwrap();
    assert_ne!(first, Position::CrownLeft);
    app.pause();
    app.new_session();
    assert_eq!(app.shown_position(), first);
}

/// #3447: a pick on the card with a test set up turned the stand, so the
/// test thrown away before its stand gets anywhere leaves the card at the
/// pick, not where it was before New Test; with a second pick's turn
/// still under way at Start Test, it goes back to where that turn began.
#[test]
fn a_test_thrown_away_at_once_leaves_the_card_where_a_pick_turned_the_stand() {
    use timegrapher_core::plan::RunDownPositions;
    let picked = |app: &mut TimegrapherApp| {
        app.stands.lister = |ids| {
            let found = |id: &StandId| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand A".into(),
                detail: String::new(),
                set_up: true,
            };
            ids.iter().map(found).collect()
        };
        app.pick_position(Position::CrownDown);
        let began = Instant::now();
        while app.bench.test.card_turn.is_some() {
            assert!(began.elapsed() < Duration::from_secs(5), "never there");
            app.follow_card_turn();
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    // In one position too, where the stand turns nothing (#3667); Start
    // Test waits there for a pick's turn.
    let (six, stays) = (RunDownPositions::CycleSix, RunDownPositions::Current);
    for (kind, positions, picks) in [
        (NewTake::Positions, &six, &[false, true][..]),
        (NewTake::PowerReserve, &six, &[false, true]),
        (NewTake::PowerReserve, &stays, &[false]),
        (NewTake::Complication, &stays, &[false]),
    ] {
        for &under_way in picks {
            let release = Arc::new(AtomicBool::new(false));
            let (mut app, _log) = ready(kind, |l| {
                open_fakes_holding(l, Position::CrownUp.core(), &release);
            });
            app.bench.test.reserve_positions = positions.clone();
            picked(&mut app);
            if under_way {
                app.pick_position(Position::CrownUp);
                assert!(app.bench.test.card_turn.is_some(), "held");
                assert_eq!(app.shown_position(), Position::CrownUp);
            }
            // Let go unread: Start Test waits for the turn to stop.
            release.store(true, Ordering::Relaxed);
            let _gone = begun(&mut app, "at-once");
            assert!(app.bench.test.card_turn.is_none(), "the test's now");
            app.pause();
            app.new_session();
            let at = app.shown_position();
            assert_eq!(
                at,
                Position::CrownDown,
                "{kind:?}, {positions:?}, {under_way}"
            );
        }
    }
}

/// A Positions Test whose listening runs behind: the position settles from
/// the second of sound taken in up to the stand's arrival, never from one
/// heard before it, the card naming where it is (Walter 299 on #3710).
/// Held by the E-STOP it still waits; let go, for no sound.
#[test]
fn a_test_settles_from_the_sound_of_the_arrival() {
    // Before the stand starts to turn.
    let long_ago = Instant::now();
    let log = Log::default();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (app, _gone) = bench_with(test, fake(&log), "behind");
    let mut app = crate::app::card_turn::tests::paired(app);
    let motion = Arc::clone(&app.bench.test.stand.as_ref().unwrap().motion);
    let id = app.station().stand.clone().unwrap();
    app.stands.motions.insert(id, motion);
    let heard_to = |app: &mut TimegrapherApp, to: Option<Instant>| {
        app.bench.test.stand.as_mut().unwrap().hears(to);
    };
    heard_to(&mut app, Some(long_ago));
    // The cards, pinned open, and the strip that stands for them.
    let cards = |app: &mut TimegrapherApp| {
        [true, false].map(|pinned| {
            app.bench.panes_view.readings_pinned = pinned;
            let ctx = crate::app::tests::themed();
            let out = ctx.run(crate::app::tests::screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.readings(ui));
            });
            crate::app::tests::painted_text(&out)
        })
    };
    // Read before the turn: from its ask on the engine has none (#3749).
    let figures = |app: &TimegrapherApp| {
        let live = app.bench.recording.live.as_ref().unwrap();
        let r = live.reading_at(15.0, app.bench.take.average_s);
        [
            readouts::amplitude_figure(&r).expect("an amplitude"),
            readouts::beat_error_figure(&r).expect("a beat error"),
        ]
    };
    let landed = |a: &TimegrapherApp| {
        !a.bench
            .test
            .stand
            .as_ref()
            .unwrap()
            .motion
            .moving
            .load(Ordering::Relaxed)
    };
    while !landed(&app) {
        std::thread::sleep(Duration::from_millis(1));
    }
    for t in [70.0, 80.0, 90.0] {
        app.follow_stand_at(Some(t));
        assert!(
            moving(&app),
            "arrived at {t}, the sound before it still to come"
        );
        assert!(app.bench.test.stand.as_ref().unwrap().motion.moving());
        let t = test_of(&app);
        let words = guided::phase_words(t, guided::Phase::Moving).1;
        assert!(words.starts_with("The stand has turned"), "{words}");
        let row = guided::row_status(t, Some(guided::Phase::Moving));
        assert_eq!(row, Some("Catching up…"));
        // The position shown is still the one before.
        let there = std::mem::replace(&mut app.bench.take.position, Position::CrownLeft);
        assert_ne!(there, Position::CrownLeft);
        assert_eq!(app.watch_at(), there);
        // No figure of the one before under its name.
        let word = app.cards_unheard().map(|w| w.0);
        assert_eq!(word.as_deref(), Some("Masked"));
        let old = figures(&app);
        let painted = cards(&mut app);
        assert!(painted[0].contains("Masked"), "{painted:?}");
        let [to, from] = [there, Position::CrownLeft].map(|p| p.name_in(app.position_names));
        // The Stand pane, and what All Clear would resume.
        assert_eq!(app.known_position_name(), to);
        let resumes = app.resumes_words(None, None);
        assert!(resumes.contains(&format!("settles at {to}")), "{resumes}");
        for p in painted {
            assert!(p.contains(to) && !p.contains(from), "{to}: {p}");
            for f in &old {
                assert!(!p.contains(f), "{f} in {p}");
            }
        }
        // Looking back, the cards show that moment's figures.
        app.bench.panes_view.strip_end = Some(15.0);
        assert!(app.shown_on_cards().is_some());
        assert_eq!(app.cards_unheard(), None);
        app.bench.panes_view.strip_end = None;
        app.bench.take.position = there;
    }
    heard_to(&mut app, Some(Instant::now()));
    follow_until(&mut app, 100.0, |a| !moving(a));
    assert_eq!(test_of(&app).began_s(), Some(100.0));
    let word = app.cards_unheard().unwrap().0;
    assert!(word.starts_with("Settling"), "{word}");
    held_and_let_go(app.bench.test.stand.as_mut().unwrap(), long_ago);
}

/// Listening behind, the stand's arrival has waited for its sound: the
/// second position settles from there, not later by as much again.
#[test]
fn a_test_settles_each_position_once_from_its_arrival() {
    let log = Log::default();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "once");
    run_through(&mut app, 1);
    assert!(moving(&app), "on to the second");
    app.bench.recording.behind = Instant::now().checked_sub(Duration::from_secs(50));
    assert!(app.late_s() > 45.0);
    follow_until(&mut app, 110.0, |a| !moving(a));
    assert_eq!(test_of(&app).settling_left(110.0), Some(0.5));
}

/// `stand`, there with the sound up to then unheard since `long_ago`: held it
/// still waits, and let go it doesn't.
fn held_and_let_go(stand: &mut TestStand, long_ago: Instant) {
    stand.hears(Some(long_ago));
    assert!(stand.motion.moving());
    stand.hold();
    stand.hears(Some(long_ago));
    assert!(stand.motion.moving() && !stand.motion.turning(), "held");
    // Its thread ends while it waits: it is there, not lost.
    stand.asks = None;
    while !stand.ended() {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(stand.motion.unheard() && !stand.motion.lost());
    stand.let_go();
    assert!(!stand.motion.moving(), "let go");
}

/// The answers of a stand whose arrivals wait for their sound: each comes
/// once, what the E-STOP read before them, and a turn back after Set Up
/// that failed gives only why.
#[test]
fn a_stand_answers_each_arrival_once_its_sound_is_in() {
    let long_ago = Instant::now();
    let motion = Arc::new(Motion::default());
    let open = || Err("no stand".to_string());
    let mut stand = TestStand::with(Arc::default(), Arc::clone(&motion), open);
    while !stand.ended() {
        std::thread::sleep(Duration::from_millis(1));
    }
    let (tx, rx) = std::sync::mpsc::channel();
    stand.answers = rx;
    let arrives = || {
        motion.starts(None);
        motion.ended(true);
        motion.hears(Some(long_ago));
        tx.send(Answer::Arrived).unwrap();
    };
    let empty = Err(TryRecvError::Empty);
    arrives();
    arrives();
    let held = HeldAt {
        read: Ok(()),
        to: None,
        from: None,
        began: false,
    };
    tx.send(Answer::Held(held.clone())).unwrap();
    stand.held_asked = 1;
    assert_eq!(stand.next_answer(), Ok(Answer::Held(held)));
    stand.held_asked = 0;
    assert_eq!(stand.next_answer(), empty);
    motion.hears(Some(Instant::now()));
    assert_eq!(stand.next_answer(), Ok(Answer::Arrived));
    assert_eq!(stand.next_answer(), Ok(Answer::Arrived));
    assert_eq!(stand.next_answer(), empty);

    // Turning back, it gives none; there, the one it owes.
    let turns_back = |s: &mut TestStand| {
        arrives();
        assert_eq!(s.next_answer(), empty);
        s.back = true;
        motion.starts(None);
        assert_eq!(s.next_answer(), empty, "turning back");
    };
    turns_back(&mut stand);
    motion.ended(true);
    motion.hears(Some(Instant::now()));
    assert_eq!(stand.next_answer(), Ok(Answer::Arrived));
    // A later turn waits for no turn back.
    arrives();
    motion.starts(None);
    assert_eq!(stand.next_answer(), Ok(Answer::Arrived));

    turns_back(&mut stand);
    motion.ended(false);
    tx.send(Answer::Failed("stuck".into())).unwrap();
    assert_eq!(stand.next_answer(), Ok(Answer::Failed("stuck".into())));
}

/// Only an arrival waits for the sound: not a turn that failed, nor one
/// begun since.
#[test]
fn only_an_arrival_waits_for_the_sound() {
    let motion = Motion::default();
    let behind = Instant::now();
    std::thread::sleep(Duration::from_millis(1));
    motion.starts(None);
    motion.ended(true);
    motion.hears(Some(behind));
    assert!(motion.unheard() && motion.moving());
    motion.starts(None);
    assert!(!motion.unheard() && motion.moving(), "turning again");
    motion.ended(false);
    assert!(!motion.unheard() && !motion.moving(), "failed");
}
