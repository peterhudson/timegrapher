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
}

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
            Some(f) if stop == f => Err("the stand's tilt servo is outside its limits".into()),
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
/// goes on by hand, waiting for Start as with no stand.
#[test]
fn a_stand_that_fails_leaves_the_test_to_the_hand() {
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
    assert_eq!(phase, guided::Phase::Turn, "waits for Start");
    let t = test_of(&app);
    assert_eq!(t.step, 0);
    assert!(!t.stand_moving);
    let (_, detail, _) = guided::phase_words(t, phase);
    let by_hand = format!(
        "Turn the watch to it, then press Start {} Measurement. Until then the strip marks it \
         Not Used.",
        t.step_code(1)
    );
    assert_eq!(
        detail,
        format!(
            "The stand can't turn the watch for this test. The stand's tilt servo is outside its \
             limits. {by_hand}"
        )
    );
    // By hand from here: nothing more is asked of the stand, and once
    // Start is pressed the panel reads as a test with no stand (Hugh 148).
    app.apply_guided_action(guided::Action::Next, 103.0);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.step, 1);
    assert_eq!(t.stand_fault, None);
    let phase = t.tick(103.1);
    let (_, detail, _) = guided::phase_words(t, phase);
    assert_eq!(detail, "Letting the watch settle, 1 s");
}

/// A stand that can't be opened: the test, not begun, waits paused for
/// the watch to be put in its first position by hand.
#[test]
fn a_stand_that_cant_open_leaves_the_test_paused_before_it_begins() {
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
    assert_eq!(
        detail,
        format!(
            "The stand can't turn the watch for this test. Its controller isn't connected \
             (simulated controller 1, servos on bus IDs 1 and 2). Put the watch in {} by hand, \
             then press Resume. Until then the strip marks the time Before Test.",
            t.step_name(0)
        )
    );
    t.resume(110.0);
    assert!(matches!(t.tick(110.0), guided::Phase::Settling(_)));
    assert_eq!(t.began_s(), Some(110.0));
    // Before Test runs up to the start; nothing is marked Not Used.
    let unused = t.unused(110.0);
    assert_eq!(unused, vec![(0.0, 110.0, guided::BEFORE_TEST)]);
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

/// A reading the stand flagged stays flagged once kept (#3053): its
/// entry in the take's session file carries core's note and the others
/// none, and the take opened again has the note for under its table.
#[test]
fn a_flagged_reading_keeps_its_note_in_the_session_file() {
    let log = Log::default();
    let mut stand = fake(&log);
    let test = guided::Test::new().timed(0.5, 2.0);
    let label = test.row_label(1);
    stand.noted = Some(label.clone());
    let (mut app, _gone) = bench_with(test, stand, "kept-note");
    let t = run_through(&mut app, 3);
    follow_until(&mut app, t, |a| test_of(a).stand_notes().count() == 1);
    let note = format!("{label}: the stand moved.");
    // The sound kept, so the test's stretches are in the take's seconds.
    let kept = std::env::temp_dir().join(format!("otg-stand-kept-note-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&kept);
    let mut r = Recorder::start(&kept, app.info("test", 8000, 16)).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 8000 * 120],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    let m = app.take_manifest();
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&kept);
    let kept: Vec<Option<String>> = (m.recordings.iter())
        .map(|e| e.stand_note.clone())
        .collect();
    assert_eq!(kept, [None, Some(note.clone()), None]);
    let text = toml::to_string_pretty(&m).unwrap();
    assert_eq!(text.matches("stand_note = ").count(), 1, "{text}");
    // Opened again, the note is the take's, for under its table.
    let back: Manifest = toml::from_str(&text).unwrap();
    let mut opened = synthetic(20.0, 0.0);
    opened.apply_manifest(&back, &back.recordings, None);
    assert_eq!(opened.bench.take.stand_notes, [note]);
}

/// A take opened with a stand's note kept on an entry shows it under the
/// take's tables (#3053); a new take after it, and the next take opened
/// with none, show none (Vernon 310).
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
    assert_eq!(app.bench.take.stand_notes, [note]);
    let ctx = egui::Context::default();
    let marks = app.free_marks(&app.free_table(&ctx).unwrap());
    assert_eq!(marks.stand_notes, [note]);
    app.new_session();
    assert!(app.bench.take.stand_notes.is_empty());
    let plain = opened_recording(&base.join("plain"), "take.wav", 20.0);
    assert!(plain.bench.take.stand_notes.is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
