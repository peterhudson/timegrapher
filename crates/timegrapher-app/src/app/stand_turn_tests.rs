//! A stand turning the watch for a guided test (#3030, S9b), with a
//! stand of the test's own in core's place: it turns the watch to each
//! position before it settles and never while a reading is open, the
//! read-back note lands under the table, a failed turn leaves the test
//! to be stopped, and Stop stops a move where it is.

use super::*;
use crate::app::tests::{queued_capture, synthetic};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use timegrapher_core::session::Position as StandPosition;

/// What the stand was asked, in order: "turn DU", "start", "end DU".
pub(crate) type Log = Arc<Mutex<Vec<String>>>;

/// How [`TestStand::open`] opens a stand in a test on this thread: a
/// stand of the test's own in place of the station's (#3062, A4).
pub(crate) type Opener = Arc<dyn Fn() -> Result<Box<dyn Drive>, String> + Send + Sync>;

thread_local! {
    pub(crate) static OPENER: std::cell::RefCell<Option<Opener>> =
        const { std::cell::RefCell::new(None) };
    /// While [`OPENER`] is set, why the stand can't turn the watch, as
    /// core's settings would say ([`super::unready`]): none, set up.
    pub(crate) static UNREADY: std::cell::Cell<Option<Unready>> =
        const { std::cell::Cell::new(None) };
    /// While set, why a test's order can't start, as core's check on the
    /// stand's kept limits would say ([`super::order_refusal`]).
    pub(crate) static ORDER: std::cell::RefCell<Option<OrderCheck>> =
        const { std::cell::RefCell::new(None) };
}

/// How [`ORDER`] checks a test's order.
pub(crate) type OrderCheck = Arc<dyn Fn(&[Stop], PositionNames) -> Option<String>>;

/// Stands opened on this thread are `fake`s noting to `log`.
pub(crate) fn open_fakes(log: &Log) {
    let log = Arc::clone(log);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || Ok(Box::new(fake(&log)) as Box<dyn Drive>)));
    });
}

/// Stands opened on this thread are `fake`s noting to `log` that fail
/// every turn to `at`, as a stand outside its limits does (#3062, A5).
pub(crate) fn open_fakes_failing_at(log: &Log, at: StandPosition) {
    let log = Arc::clone(log);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let mut f = fake(&log);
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

/// A stand in a test: it notes every ask, fails a turn to `fail_at`, and
/// notes the reading of `noted` as moved.
struct Fake {
    log: Log,
    fail_at: Option<StandPosition>,
    noted: Option<String>,
    /// While set, a turn waits for the stop flag, as a long move would.
    slow: Option<Arc<AtomicBool>>,
    /// A turn to this position arrives once the flag is set.
    hold: Option<(StandPosition, Arc<AtomicBool>)>,
    /// How many times the thread followed the stand while it waited.
    ticks: Arc<std::sync::atomic::AtomicUsize>,
    /// Why a reading start is refused, as core's when a servo isn't at
    /// the position (Norm 200 on #3182).
    refuse_start: Option<String>,
    /// Why a turn to `fail_at` is refused, in core's words.
    fail_words: String,
}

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
        match self.fail_at {
            Some(f) if stop == f => Err(self.fail_words.clone()),
            _ => Ok(()),
        }
    }
    fn tick(&mut self) {
        self.ticks.fetch_add(1, Ordering::Relaxed);
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        self.log.lock().unwrap().push("start".into());
        self.refuse_start.clone().map_or(Ok(()), Err)
    }
    fn reading_ends(&mut self, label: &str) -> Option<String> {
        self.log.lock().unwrap().push(format!("end {label}"));
        (self.noted.as_deref() == Some(label)).then(|| format!("{label}: the stand moved."))
    }
}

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
        ticks: Arc::default(),
        refuse_start: None,
        fail_words: "the stand's tilt servo is outside its limits".into(),
    }
}

/// A bench listening, with `test` begun on it and `stand` turning it.
fn bench_with(test: guided::Test, stand: Fake, base: &str) -> (TimegrapherApp, impl Drop) {
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-{base}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(test);
    let stop = Arc::new(AtomicBool::new(false));
    app.test_stand_turns(TestStand::with(stop, move || Ok(Box::new(stand))));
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
    for (i, p) in guided::ORDER.iter().enumerate() {
        want.push(format!("turn {}", p.core().code()));
        want.push("start".to_string());
        want.push(format!("end {}", test_of(&app).row_label(i)));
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
    stand.noted = Some(label.clone());
    let (mut app, _gone) = bench_with(test, stand, "noted");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0, 102.6] {
        app.follow_stand_at(Some(t));
    }
    // The note comes in as the stand turns on to the next.
    follow_until(&mut app, 102.6, |a| {
        test_of(a).stand_notes().count() == 1 && test_of(a).step == 1
    });
    let note = test_of(&app).stand_notes().next().unwrap().to_string();
    assert_eq!(note, format!("{label}: the stand moved."));
    // Restart of the second position part way: its reading is given up.
    app.follow_stand_at(Some(103.5));
    app.apply_guided_action(guided::Action::Redo, 103.6);
    app.follow_stand_at(Some(103.6));
    app.stand_test_ended();
    follow_until(&mut app, 103.7, |a| a.bench.test.stand.is_none());
    let log = log.lock().unwrap().clone();
    assert_eq!(
        &log[log.len() - 2..],
        ["start", "end "],
        "given up, unlabelled"
    );
    assert_eq!(test_of(&app).stand_notes().count(), 1);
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

/// A turn that fails: its torque is off (core's), the test says why and
/// can only be stopped: no one turns a servo stand by hand (Norm 200 on
/// #3144, 7676648348 item 4).
#[test]
fn a_stand_that_fails_leaves_the_test_to_be_stopped() {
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
    let phase = app.bench.test.guided.as_mut().unwrap().tick(103.0);
    assert_eq!(phase, guided::Phase::Turn, "waits");
    let t = test_of(&app);
    assert_eq!(t.step, 0);
    assert!(!t.stand_moving);
    let (_, detail, _) = guided::phase_words(t, phase);
    assert_eq!(
        detail,
        format!(
            "The stand can't turn the watch for this test. The stand's tilt servo is outside its \
             limits. Only the stand can turn the watch to {}, so this test can't go on by hand. \
             Stop Test… ends it.",
            t.step_name(1)
        )
    );
    assert!(!detail.contains("Turn the watch"), "{detail}");
    // Start can't take it on by hand.
    assert!(t.stand_only(1));
    app.apply_guided_action(guided::Action::Next, 103.0);
    assert_eq!(test_of(&app).step, 0);
}

/// A stand that can't be opened: the test, not begun, waits paused and
/// can only be stopped.
#[test]
fn a_stand_that_cant_open_leaves_the_test_paused_to_be_stopped() {
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-open-{}", std::process::id()));
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    let stop = Arc::new(AtomicBool::new(false));
    app.test_stand_turns(TestStand::with(stop, || {
        Err(
            "its controller isn't connected (simulated controller 1, servos on bus IDs 1 and 2)"
                .into(),
        )
    }));
    follow_until(&mut app, 100.0, |a| a.bench.test.stand.is_none());
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.tick(100.0), guided::Phase::Paused);
    assert_eq!(t.began_s(), None);
    let (_, detail, _) = guided::phase_words(t, guided::Phase::Paused);
    // Not by hand: the test can only be stopped (Norm 200 on #3144,
    // 7676648348 item 4).
    assert_eq!(
        detail,
        format!(
            "The stand can't turn the watch for this test. Its controller isn't connected \
             (simulated controller 1, servos on bus IDs 1 and 2). Only the stand can turn the \
             watch to {}, so this test can't go on by hand. Stop Test… ends it.",
            t.step_name(0)
        )
    );
    assert!(t.stand_only(0));
    assert_eq!(t.stand_only_hint(0), guided::STAND_STOPPED_HINT);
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
    app.test_stand_turns(TestStand::with(stop, move || Ok(Box::new(stand))));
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
    let _ = std::fs::remove_dir_all(&dir);
}

/// Listening that stops under a test (an input that failed) stops the
/// stand too, and the test goes on by hand.
#[test]
fn listening_stopped_stops_the_stand() {
    let log = Log::default();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "stopped");
    follow_until(&mut app, 100.0, |a| !moving(a));
    app.bench.recording.capture = None;
    follow_until(&mut app, 100.5, |a| a.bench.test.stand.is_none());
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.stand_fault.as_deref(), Some(LISTENING_STOPPED));
    let phase = t.tick(100.5);
    let (_, detail, _) = guided::phase_words(t, phase);
    assert!(
        detail.starts_with("The stand can't turn the watch for this test. Listening stopped. "),
        "{detail}"
    );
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
/// begins, and the frames follow it, leaving the test paused before it
/// begins with the stand's reason (Vernon 244 on #3052).
#[test]
fn a_test_on_a_station_whose_stand_isnt_plugged_in_waits_paused() {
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
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.tick(100.0), guided::Phase::Paused);
    assert_eq!(t.began_s(), None);
    let (_, detail, _) = guided::phase_words(t, guided::Phase::Paused);
    assert!(
        detail.starts_with(
            "The stand can't turn the watch for this test. Its controller isn't connected ("
        ),
        "{detail}"
    );
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The stand fails part way and the user presses Stop Test instead of
/// Start: the finished test's words carry no stand reason (Vernon 244 on
/// #3052).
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
    assert!(test_of(&app).stand_fault.is_some());
    app.stop_test();
    let t = app.bench.test.guided.as_mut().unwrap();
    let phase = t.tick(104.0);
    assert_eq!(phase, guided::Phase::Finished);
    let (_, detail, _) = guided::phase_words(t, phase);
    assert!(!detail.contains("stand"), "{detail}");
    t.stand_fault = None;
    assert_eq!(detail, guided::phase_words(t, phase).1);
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
    run(move || Ok(Box::new(stand)), asks, answer);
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

/// Vernon 295 on #3143: while the test waits, its stand's thread follows
/// the stand every [`setup::FOLLOW_EVERY`], so a turn made meanwhile is
/// followed through every full turn (#3099).
#[test]
fn a_waiting_stand_is_followed() {
    let log = Log::default();
    let stand = fake(&log);
    let ticks = Arc::clone(&stand.ticks);
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "ticks");
    follow_until(&mut app, 100.0, |a| !moving(a));
    let began = Instant::now();
    while ticks.load(Ordering::Relaxed) == 0 {
        assert!(began.elapsed() < Duration::from_secs(5), "never followed");
        std::thread::sleep(setup::FOLLOW_EVERY);
    }
}

/// A reading core refuses to start, as when a servo was knocked more
/// than 2° off the position during the settle (Norm 200 on #3182): the
/// stand stops, the step's measurement is given up, so no row and no
/// Average takes it, and the step panel gives core's words. The test
/// goes on by hand from Resume (Norm 212 and Walter 219 on #3185).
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
    // Measured on to the end of the step's window: nothing is kept.
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.tick(102.6), guided::Phase::Paused);
    assert_eq!(t.step, 0);
    assert!(t.stretches().is_empty(), "{:?}", t.stretches());
    assert!(!t.needs_reading());
    assert_eq!(t.stand_notes().count(), 0);
    assert_eq!(t.stand_fault.as_deref(), Some(why));
    let (_, detail, _) = guided::phase_words(t, guided::Phase::Paused);
    assert!(
        detail.starts_with(
            "The stand can't turn the watch for this test. The stand's tilt servo is at +92.5°, \
             more than 2° from +90° where this position holds it, so no reading starts. "
        ),
        "{detail}"
    );
    // Nothing more was asked of the stand: no reading was ended on it.
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(*log.lock().unwrap(), [first.as_str(), "start"]);
    // By hand from here: Resume settles and measures it again.
    t.resume(110.0);
    assert_eq!(t.stand_fault, None);
    assert!(matches!(t.tick(110.0), guided::Phase::Settling(_)));
}

/// A begun test paused by a reading the stand refused to start. The
/// station has a stand and opens it through the same path as Resume.
fn refused_reading(log: &Log, base: &str) -> (TimegrapherApp, impl Drop) {
    let dir = std::env::temp_dir().join(format!("otg-stand-turn-{base}-{}", std::process::id()));
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &dir);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    app.station_mut().stand =
        Some(serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap());
    let asks = Arc::clone(log);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            Ok(Box::new(Fake {
                refuse_start: Some("the stand isn't at this position".into()),
                ..fake(&asks)
            }))
        }));
    });
    app.stand_begins_test();
    OPENER.with(|o| *o.borrow_mut() = None);
    follow_until(&mut app, 100.0, |a| !moving(a));
    for now in [100.0, 100.25, 101.0] {
        app.follow_stand_at(Some(now));
    }
    follow_until(&mut app, 101.0, |a| a.bench.test.stand.is_none());
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.tick(102.6), guided::Phase::Paused);
    assert!(t.began_s().is_some() && t.stretches().is_empty());
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(*log.lock().unwrap(), [first.as_str(), "start"]);
    (app, Gone { _input: tx, dir })
}

/// Resume after a refused reading turns to that step again. Settling
/// waits for the turn, then the stand checks the reading anew (#3144).
#[test]
fn a_refused_reading_waits_for_another_turn_and_readback() {
    let log = Log::default();
    let (mut app, _gone) = refused_reading(&log, "resume-refused");
    let t = test_of(&app);
    assert!(t.can_act(guided::Action::Resume));
    assert!(!t.can_act(guided::Action::Redo));
    let (_, words, _) = guided::phase_words(t, guided::Phase::Paused);
    assert!(
        words.contains("Press Resume for the stand") && !words.contains("by hand"),
        "{words}"
    );
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, guided::ORDER[0].core(), &release);
    app.apply_guided_action(guided::Action::Resume, 110.0);
    OPENER.with(|o| *o.borrow_mut() = None);
    let t = app.bench.test.guided.as_mut().unwrap();
    let waiting = t.tick(112.6);
    release.store(true, Ordering::Relaxed);
    assert_eq!(waiting, guided::Phase::Moving);
    assert!(!t.can_act(guided::Action::Resume));
    assert!(t.stretches().is_empty());
    follow_until(&mut app, 115.0, |a| !moving(a));
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(matches!(t.tick(115.0), guided::Phase::Settling(_)));
    assert_eq!(t.stand_fault, None);
    follow_until(&mut app, 116.0, |_| log.lock().unwrap().len() >= 4);
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(
        *log.lock().unwrap(),
        [first.as_str(), "start", &first, "start"]
    );
    app.follow_stand_at(Some(117.6));
    assert_eq!(
        test_of(&app).stretches(),
        &[(guided::ORDER[0], 115.5, 117.5)]
    );
}

/// A failed second turn is a failed powered turn. Neither another
/// Resume nor Restart can measure without the stand (#3144 item 4).
#[test]
fn a_refused_reading_with_a_failed_retry_can_only_stop() {
    let log = Log::default();
    let (mut app, _gone) = refused_reading(&log, "retry-failed");
    open_fakes_failing_at(&log, guided::ORDER[0].core());
    app.apply_guided_action(guided::Action::Resume, 110.0);
    OPENER.with(|o| *o.borrow_mut() = None);
    follow_until(&mut app, 110.0, |a| a.bench.test.stand.is_none());
    let t = test_of(&app);
    assert!(!t.can_act(guided::Action::Resume));
    let (_, words, _) = guided::phase_words(t, guided::Phase::Paused);
    assert!(
        words.contains("Stop Test…") && !words.contains("Resume"),
        "{words}"
    );
    for action in [guided::Action::Resume, guided::Action::Redo] {
        app.apply_guided_action(action, 111.0);
    }
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.tick(114.0), guided::Phase::Paused);
    assert!(t.stretches().is_empty() && t.stand_fault.is_some());
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(*log.lock().unwrap(), [first.as_str(), "start", &first]);
}

/// A changed station or a replacement stand gets no turn.
#[test]
fn a_refused_reading_cannot_resume_on_another_station_or_stand() {
    for change_station in [false, true] {
        let log = Log::default();
        let (mut app, _gone) = refused_reading(&log, "retry-changed");
        if change_station {
            let old = app.station().stand.clone();
            app.add_station();
            app.bench.station = app.stations.len() - 1;
            app.station_mut().stand = old;
        } else {
            app.station_mut().stand =
                Some(serde_json::from_str(r#"{"controller":{"sim":2},"bus_ids":[1,2]}"#).unwrap());
        }
        open_fakes(&log);
        app.apply_guided_action(guided::Action::Resume, 110.0);
        OPENER.with(|o| *o.borrow_mut() = None);
        assert!(app.bench.test.stand.is_none());
        let t = app.bench.test.guided.as_mut().unwrap();
        assert_eq!(t.tick(113.0), guided::Phase::Paused);
        assert!(!t.can_act(guided::Action::Resume));
        assert!(t.stretches().is_empty());
        assert_eq!(log.lock().unwrap().len(), 2);
    }
}

/// An ordinary Pause keeps the stand at this position. Resume and
/// Restart both settle it again without opening or turning it anew.
#[test]
fn a_voluntary_pause_keeps_resume_and_restart_on_the_stand() {
    let log = Log::default();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, fake(&log), "pause-resume");
    follow_until(&mut app, 100.0, |a| !moving(a));
    app.apply_guided_action(guided::Action::Pause, 100.25);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.tick(102.6), guided::Phase::Paused);
    assert!(t.can_act(guided::Action::Resume));
    app.apply_guided_action(guided::Action::Resume, 103.0);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(matches!(t.tick(103.0), guided::Phase::Settling(_)));
    assert!(t.can_act(guided::Action::Redo));
    app.apply_guided_action(guided::Action::Redo, 103.25);
    follow_until(&mut app, 104.0, |_| log.lock().unwrap().len() >= 2);
    let first = format!("turn {}", guided::ORDER[0].core().code());
    assert_eq!(*log.lock().unwrap(), [first.as_str(), "start"]);
    app.follow_stand_at(Some(105.8));
    assert_eq!(
        test_of(&app).stretches(),
        &[(guided::ORDER[0], 103.75, 105.75)]
    );
}

/// A failed turn leaves the previous reading as it was. Restart can't
/// discard it and start another measurement without the stand (#3144).
#[test]
fn a_failed_turn_cannot_restart_the_previous_measurement() {
    let log = Log::default();
    let mut stand = fake(&log);
    stand.fail_at = Some(guided::ORDER[1].core());
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "restart-failed");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0, 102.6] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 102.6, |a| a.bench.test.stand.is_none());
    let first = test_of(&app).stretches().to_vec();
    assert_eq!(first.len(), 1);
    assert!(!test_of(&app).can_act(guided::Action::Redo));
    app.apply_guided_action(guided::Action::Redo, 103.0);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.tick(104.0), guided::Phase::Turn);
    assert_eq!(t.stretches(), first);
    assert!(t.stand_fault.is_some());
}

/// A turn refused mid-test because its stop is off the operating range
/// (the limits changed under a plan, say): the step panel gives core's
/// words whole, the test can only be stopped, and nothing says to turn
/// the watch (Norm 200 on #3144, 7676648348 item 4; Hugh 172, (c)).
#[test]
fn a_turn_off_the_range_mid_test_only_stops_the_test() {
    let log = Log::default();
    let mut stand = fake(&log);
    stand.fail_at = Some(guided::ORDER[1].core());
    // Core's words for the refusal (stand::turn's tests assert them).
    let words = "The stand can't turn to 10:30 Down: your rotation limits put it at +225°, \
                 outside its checked range. Stop Test… ends the test here. Then, in Set Up, let \
                 the rotation reach −135°.";
    stand.fail_words = words.into();
    let test = guided::Test::new().timed(0.5, 2.0);
    let (mut app, _gone) = bench_with(test, stand, "off-range");
    follow_until(&mut app, 100.0, |a| !moving(a));
    for t in [100.0, 100.25, 101.0, 102.6] {
        app.follow_stand_at(Some(t));
    }
    follow_until(&mut app, 102.6, |a| a.bench.test.stand.is_none());
    let phase = app.bench.test.guided.as_mut().unwrap().tick(103.0);
    let t = test_of(&app);
    let (title, detail, _) = guided::phase_words(t, phase);
    assert_eq!(detail, words);
    assert!(
        !title.contains("Turn the watch") && !detail.contains("Turn the watch"),
        "{title} {detail}"
    );
    // Start can't take the test on by hand.
    assert!(t.stand_only(t.step + 1));
    assert_eq!(t.stand_only_hint(t.step + 1), guided::STAND_STOPPED_HINT);
    // Neither greyed hover says to turn the watch (Hugh 172 on #3144).
    for hint in [guided::STAND_STOPPED_HINT, guided::STAND_ONLY_HINT] {
        assert!(!hint.contains("Turn the watch"), "{hint}");
    }
    assert_eq!(
        guided::STAND_STOPPED_HINT,
        "The stand can't go on with this test: Stop Test… ends it"
    );
}
