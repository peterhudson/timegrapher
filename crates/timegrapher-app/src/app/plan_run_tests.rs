//! Running a test plan (#3062, A4), headless, with a stand of the test's
//! own in place of the station's: Start Plan starts it on the watch
//! picked; a Full Wind Positions Test, a Dynamic Poise, a Hold a Position
//! and a 24 Hours After Positions Test run in turn, each keeping its own
//! take with the watch, its session file naming the run; the 24 Hours
//! After step waits for its time; Stop Plan keeps the take under way.

use super::*;
use crate::app::e_stop::tests::{wait, WAIT};
use crate::app::stand_turn::tests::{
    open_fakes, open_fakes_cut_short, open_fakes_failing_at, open_fakes_holding,
    open_fakes_unconfirmed, Log, OPENER,
};
use crate::app::tests::quiet_input;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use timegrapher_core::plan::{store, Plan, RunDownPositions, Step, Wind};
use timegrapher_core::power_reserve::{self as core_reserve, Ending};
use timegrapher_core::session::Position as CorePosition;
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::synth::{generate, SynthConfig};

pub(in crate::app) const H: f64 = 3600.0;

thread_local! {
    /// The runner's clock in a test on this thread: Unix seconds, where
    /// the test set it ([`plan_run::plan_clock`]).
    pub(super) static CLOCK: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}
/// 2026-12-10 09:00:00 UTC.
pub(in crate::app) const T0: f64 = 1_796_893_200.0;

/// The plan the headless test runs: Full Wind, Dynamic Poise, an hour
/// in Crown Left, then 24 Hours After.
pub(in crate::app) fn four_steps() -> Plan {
    Plan {
        name: "Bench Check".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::dynamic_poise(),
            Step::hold("CL", Some(H)),
            Step::positions_test(Wind::DayAfter),
        ],
    }
}

/// A bench with watch "W" picked, a stand on its station, `plans` kept
/// and the first set up, and every stand opened on this thread one of
/// the test's own, noting to the log given back. Its folder goes at the
/// end of the test.
pub(in crate::app) struct Bench {
    pub(in crate::app) app: TimegrapherApp,
    pub(in crate::app) log: Log,
    pub(in crate::app) base: PathBuf,
    pub(in crate::app) watch_dir: PathBuf,
    /// The input of the take listening, held open while it listens, and
    /// how many have opened.
    pub(in crate::app) input: Option<std::sync::mpsc::Sender<Event>>,
    opened: usize,
    /// The Power Reserve pane's title as the last run heard fell silent.
    running_title: Option<String>,
    /// The time its input's first second is stamped with: an hour on, so
    /// however slow the machine, no sound taken in is behind a stand's
    /// arrival (#3709).
    clock: std::time::SystemTime,
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.app.bench.session.discard_recording();
        OPENER.with(|o| *o.borrow_mut() = None);
        CLOCK.with(|c| c.set(None));
        crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(false));
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

pub(in crate::app) fn bench(tag: &str, plans: &[Plan]) -> Bench {
    let base = std::env::temp_dir().join(format!("otg-plan-run-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let watch_dir = lib.add(&library::Watch::new("W")).unwrap();
    let id = lib.find("W").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&id);
    let plans_at = base.join("settings").join("plans.json");
    std::fs::create_dir_all(plans_at.parent().unwrap()).unwrap();
    for p in plans {
        store::PlanStore::update_at(&plans_at, |s| s.save(p.clone(), None)).unwrap();
    }
    app.plans = test_plan_pane::Plans::at(Some(plans_at), app.plan_timings(), app.test_positions());
    let stand: StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
    app.bench.recording.device = Some("coreaudio:a".into());
    let log = Log::default();
    open_fakes(&log);
    crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(true));
    app.new_take(NewTake::TestPlan, false);
    assert_eq!(app.ready_test(), Some(NewTake::TestPlan));
    Bench {
        app,
        log,
        base,
        watch_dir,
        input: None,
        opened: 0,
        running_title: None,
        clock: std::time::SystemTime::now() + std::time::Duration::from_secs(3_600),
    }
}

impl Bench {
    /// The app's Settle and Each Position, and every kept step's: a step
    /// runs with its own (#3272).
    fn timings(&mut self, settle_s: f64, each_s: f64) {
        self.app.set_positions_times(settle_s, each_s);
        let plans_at = self.base.join("settings").join("plans.json");
        store::PlanStore::update_at(&plans_at, |s| {
            for p in s.plans.iter_mut() {
                let steps = std::mem::take(&mut p.steps);
                p.steps = steps
                    .into_iter()
                    .map(|t| t.timed(settle_s, each_s))
                    .collect();
            }
            Ok(())
        })
        .unwrap();
        self.app.plans = test_plan_pane::Plans::at(
            Some(plans_at),
            (settle_s, each_s),
            self.app.test_positions(),
        );
    }

    /// The run's steps held in one position read in stretches of `each_s`
    /// after `settle_s`, written into its file as in a run made before
    /// #3706, which a new run's 5 min ones would make minutes of sound.
    pub(in crate::app) fn run_held_for(&mut self, settle_s: f64, each_s: f64) {
        let held = |s: &Step| s.one_position();
        let r = self.app.bench.test.plan_run.as_mut().unwrap();
        r.run = store::update_run(&r.path, |run| {
            for s in run.plan.steps.iter_mut().filter(|s| held(s)) {
                *s = s.clone().timed(settle_s, each_s);
            }
            Ok(())
        })
        .unwrap();
        let on = self.app.plan_step();
        if on.is_some_and(|i| held(&self.run().plan.steps[i])) {
            self.app.set_positions_times(settle_s, each_s);
        }
    }

    /// Frames at `now`, the sound taken in, until `done` holds: an input
    /// opening for a step's take opens on one of the test's own.
    /// 30 s ends a test that hangs, and is sooner than the 60 s after which
    /// the app tries a failed write again (`recorder::STREAM_RETRY`).
    pub(in crate::app) fn until(
        &mut self,
        now: f64,
        what: &str,
        done: impl Fn(&TimegrapherApp) -> bool,
    ) {
        self.until_within(now, what, 30, done);
    }

    /// [`Self::until`] waiting up to `cap_s` seconds of wall clock: a
    /// run-down's take is minutes of sound, and its save can take longer
    /// than that on a busy machine (Felix 48 on #3114).
    pub(in crate::app) fn until_within(
        &mut self,
        now: f64,
        what: &str,
        cap_s: u64,
        done: impl Fn(&TimegrapherApp) -> bool,
    ) {
        CLOCK.with(|c| c.set(Some(now)));
        let began = std::time::Instant::now();
        while !done(&self.app) {
            // Only once it has looked: one slow frame can outlast the limit
            // and still be the one that did it (#4779).
            assert!(
                began.elapsed() < std::time::Duration::from_secs(cap_s),
                "{what}: never; {:?}",
                self.app.message
            );
            if self.app.opening_input() {
                self.opened += 1;
                let (capture, tx) = quiet_input(&self.base.join(format!("input-{}", self.opened)));
                self.app.opened_with(capture);
                self.app.bench.recording.audio_at = Some(Instant::now());
                self.input = Some(tx);
            }
            // The test's input sends nothing meanwhile, and a slow machine
            // can wait here for over the 3 s after which one has failed
            // (#4482). A test of a silent input clears this time first.
            if let Some(at) = &mut self.app.bench.recording.audio_at {
                *at = Instant::now();
            }
            self.app.poll();
            self.app.plan_tick_at(now);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    pub(in crate::app) fn run(&self) -> &timegrapher_core::plan::Run {
        let mut runs = self.app.benches().filter_map(|b| b.test.plan_run.as_ref());
        &runs.next().unwrap().run
    }

    pub(in crate::app) fn turns(&self) -> Vec<String> {
        let log = self.log.lock().unwrap();
        log.iter()
            .filter(|l| l.starts_with("turn"))
            .cloned()
            .collect()
    }

    /// The take step `i` kept: its folder in the watch's takes, and the
    /// run and step its session file names.
    pub(in crate::app) fn kept_take(&self, i: usize) -> timegrapher_core::plan::PlanLink {
        let take = self.run().steps[i].take.clone().expect("a take kept");
        let dir = self.watch_dir.join(library::TAKES).join(&take);
        let listed: Vec<_> = std::fs::read_dir(self.watch_dir.join(library::TAKES))
            .map(|r| r.flatten().map(|e| e.file_name()).collect())
            .unwrap_or_default();
        let (m, _) = read_manifest(&dir).unwrap().unwrap_or_else(|| {
            panic!(
                "no session file in {take}: {listed:?}, {:?}",
                self.app.bench.session.saved_to()
            )
        });
        m.plan_run.expect("the take names its run")
    }

    /// The guided test of the step under way ends as Stop Test ends one,
    /// its take kept, and the step with it.
    pub(in crate::app) fn end_test(&mut self, i: usize, now: f64) {
        self.until(now, "the test began", |a| a.guided_running());
        self.hear_a_second();
        self.app.stop_test();
        self.until(now, "the step ended", |a| {
            let r = &a.bench.test.plan_run.as_ref().unwrap().run;
            r.steps[i].take.is_some()
        });
        self.input = None;
    }
}

impl Bench {
    /// A second of silence taken in where the step under way has heard
    /// nothing yet: a take with no sound isn't kept (#3861).
    fn hear_a_second(&mut self) {
        if self.app.heard_s() > 0.0 {
            return;
        }
        let tx = self.input.clone().expect("the test's input");
        hear_silence(&mut self.app, &tx, self.clock);
    }
}

/// A second of silence stamped `at` sent to `a`'s input by `tx`, and taken
/// in.
fn hear_silence(
    a: &mut TimegrapherApp,
    tx: &std::sync::mpsc::Sender<Event>,
    at: std::time::SystemTime,
) {
    let to = a.heard_s() + 0.9;
    let samples = vec![0.0; 48_000];
    let block = timegrapher_core::capture::Block { samples, at };
    tx.send(Event::Audio(block)).unwrap();
    let began = Instant::now();
    while a.heard_s() < to {
        assert!(began.elapsed().as_secs() < 10, "a second not taken in");
        a.poll_for(std::time::Duration::from_millis(50));
    }
}

/// Every step's take counts its hours from the wind Start Plan set, though
/// the watch's own is set elsewhere while the plan runs (#4187).
#[test]
fn a_plans_steps_keep_its_wind_when_the_watch_is_wound_elsewhere() {
    let mut b = bench("wound-elsewhere", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the first test began", |a| a.guided_running());
    let mut w = b.app.open_watch().unwrap().watch.clone();
    w.full_wind = Some("2026-12-10T10:00:00.000Z".into());
    let Ok(Some(lib)) = &mut b.app.library else {
        panic!("a library");
    };
    lib.update(&w).unwrap();
    assert_eq!(b.app.wound_unix(), Some(T0 + H));
    assert_eq!(b.app.take_wound(), Some(T0));
    b.end_test(0, T0 + 600.0);
    b.until(T0 + 600.0, "the poise test began", |a| a.guided_running());
    assert_eq!(b.app.take_wound(), Some(T0), "the next step's");
}

/// The headless run (#3062 spec, "Tests asked for"; A4's row in the plan):
/// each step in turn, each its own take naming the run and the step, the
/// stand turning the watch for each, the hold listening only once the
/// stand is there and let go, and the 24 Hours After step waiting until
/// 24 h after the wind Start Plan set.
#[test]
fn a_plan_runs_each_step_on_the_stand_keeping_its_take() {
    let mut b = bench("whole", &[four_steps()]);
    b.app.start_plan_at(T0);
    assert!(b.app.plan_running_at(T0), "{:?}", b.app.message);
    b.until(T0, "the first test began", |a| a.guided_running());
    // The run kept new in the watch's folder, the wind set to its start.
    let runs = b.watch_dir.join(store::RUNS);
    let files: Vec<_> = std::fs::read_dir(&runs).unwrap().flatten().collect();
    assert_eq!(files.len(), 1, "one run file, no part file");
    assert_eq!(b.app.wound_unix(), Some(T0));
    assert_eq!(
        b.run().steps[0].began.as_deref(),
        Some("2026-12-10T09:00:00.000Z")
    );

    // 1: the Full Wind Positions Test, the stand turning to Dial Up.
    assert_eq!(
        b.app.bench.test.guided.as_ref().map(|t| t.kind),
        Some(guided::Kind::Positions)
    );
    // Stop Test lets the stand go: each step is ended once its stand is
    // there, not before its turn (Vernon 359 on #3289).
    let log = Arc::clone(&b.log);
    let turned = move |n: usize| {
        let log = Arc::clone(&log);
        move |_: &TimegrapherApp| {
            log.lock()
                .unwrap()
                .iter()
                .filter(|l| l.starts_with("turn"))
                .count()
                >= n
        }
    };
    b.until(T0, "the stand turned to Dial Up", turned(1));
    b.end_test(0, T0 + 600.0);
    let link = b.kept_take(0);
    assert_eq!((link.step, link.run.len()), (1, 16));
    // Its later steps keep the wind Start Plan set.
    assert_eq!(b.app.wound_unix(), Some(T0));

    // 2: the Dynamic Poise, from its first upright stop.
    b.until(T0 + 600.0, "the poise test began", |a| a.guided_running());
    assert_eq!(
        b.app.bench.test.guided.as_ref().map(|t| t.kind),
        Some(guided::Kind::Poise)
    );
    b.until(T0 + 600.0, "the stand turned to its first stop", turned(2));
    b.end_test(1, T0 + 1200.0);
    assert_eq!(b.kept_take(1).step, 2);
    assert_eq!(b.app.wound_unix(), Some(T0), "not wound again");

    hold_an_hour_in_crown_left(&mut b, T0 + 1200.0);
    day_after(&mut b, T0 + 1200.0 + H);

    // Done: nothing more runs, every step done, and the rows say so.
    assert!(!b.app.plan_running_at(T0 + 25.0 * H));
    let rows = b.app.running_rows_at(T0 + 25.0 * H).unwrap();
    assert!(rows.rows.iter().all(|r| r.mark == Some("✓")));
    assert!(
        rows.title.starts_with("Bench Check · W · started "),
        "{}",
        rows.title
    );
    // The stand turned for each step: Dial Up, the first upright stop
    // (Crown Down), Crown Left, Dial Up again.
    assert_eq!(
        b.turns(),
        [
            Position::DialUp,
            Position::CrownDown,
            Position::CrownLeft,
            Position::DialUp
        ]
        .map(turn)
    );
}

/// How the test's stand notes a turn to `p`: by core's code for it.
fn turn(p: Position) -> String {
    format!("turn {}", p.core().code())
}

/// Step 3 of [`four_steps`], begun at `held_from`: an hour in Crown Left,
/// turned there, then listening, torque off, with no turn while it
/// listens.
fn hold_an_hour_in_crown_left(b: &mut Bench, held_from: f64) {
    // 3: an hour in Crown Left: turned there, then listening, torque off.
    b.app.plan_tick_at(held_from);
    b.until(held_from, "listening", |a| a.reserve_running());
    let there = |a: &TimegrapherApp| a.bench.take.position == Position::CrownLeft;
    assert!(hear_until(b, 20, held_from, there), "never there");
    assert_eq!(b.turns().last(), Some(&turn(Position::CrownLeft)));
    let turned = b.turns().len();
    b.app.plan_tick_at(held_from + 0.5 * H);
    assert!(b.app.running(), "still held");
    b.until(held_from + H, "the hold ended", |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[2]
            .take
            .is_some()
    });
    assert_eq!(b.turns().len(), turned, "no turn while it listened");
    assert_eq!(b.kept_take(2).step, 3);
    b.input = None;
}

/// Step 4 of [`four_steps`], once the hold ended at `after`: due 24 h
/// after the wind, not before, and set against the run's own full wind.
fn day_after(b: &mut Bench, after: f64) {
    // 4: due 24 h after the wind, not before.
    let turned = b.turns().len();
    b.app.plan_tick_at(after);
    assert_eq!(b.run().steps[3].began, None);
    assert_eq!(
        b.app.running_rows_at(after).unwrap().rows[3]
            .state
            .as_deref(),
        Some(
            timegrapher_core::plan::words::row_state(timegrapher_core::plan::RowState::Due {
                at_unix: T0 + 24.0 * H
            })
            .as_str()
        )
    );
    b.app.plan_tick_at(T0 + 23.9 * H);
    assert_eq!(b.run().steps[3].began, None, "waits for its time");
    // Waiting, nothing is recorded: Stop Plan…'s question says so (Hugh
    // 160 on #3095).
    assert!(b.app.plan_running() && !b.app.running());
    assert_eq!(
        b.app.stop_plan_words(),
        (
            "No take is being made now. No more steps start, and every take made so far is \
             kept.",
            "Keep Waiting"
        )
    );
    // Set against the run's own full-wind test: its results kept beside
    // its take, as the test's end writes them.
    let first = b.run().steps[0].take.clone().unwrap();
    std::fs::write(
        b.watch_dir
            .join(library::TAKES)
            .join(first)
            .join(guided::RESULTS_FILE),
        full_wind(T0).to_json(),
    )
    .unwrap();
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert!(b.run().steps[3].began.is_some(), "{:?}", b.app.message);
    b.until(T0 + 24.0 * H, "the 24 h test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert!(test.full.is_some(), "set against the run's full wind");
    assert_eq!(test.wind_h(), Some(24.0), "hours since the run's wind");
    // Ended once its stand is there (Vernon 359 on #3289).
    let log = Arc::clone(&b.log);
    b.until(
        T0 + 24.0 * H,
        "the stand turned for the 24 h test",
        move |_| {
            log.lock()
                .unwrap()
                .iter()
                .filter(|l| l.starts_with("turn"))
                .count()
                > turned
        },
    );
    b.end_test(3, T0 + 24.2 * H);
    assert_eq!(b.kept_take(3).step, 4);
}

/// A full-wind test of the six began at `began`, as its take keeps it.
pub(in crate::app) fn full_wind(began: f64) -> guided::FullWind {
    let row = |position: &str| guided::KeptRow {
        position: position.into(),
        rate_s_per_day: Some(5.0),
        amplitude_deg: Some(300.0),
        beat_error_ms: Some(0.1),
        beat_error_source: None,
        ses: timegrapher_core::session::FigureSes::NONE,
        stand_notes: Vec::new(),
        masked: Vec::new(),
        correction: None,
        clock_corrected: None,
    };
    guided::FullWind {
        format: guided::RESULTS_FORMAT.into(),
        began_utc: "2026-12-10T09:00:00.000Z".into(),
        began_unix: began,
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        settle_s: None,
        measure_s: None,
        positions: ["DU", "DD", "CD", "CL", "CU", "CR"].map(row).to_vec(),
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        stops: Vec::new(),
        sphere: None,
    }
}

/// Stop Plan… asks first; Stop Plan ends the step under way, keeping its
/// take, which reads stopped, and starts nothing more; the Listen card
/// offers Stop Plan… while the plan runs.
#[test]
fn stop_plan_keeps_the_take_under_way_and_starts_nothing_more() {
    let mut b = bench("stop", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    let none_yet = b.app.stop_plan_words().0;
    assert!(none_yet.starts_with("No take is being made now"));
    b.hear_a_second();
    assert!(b.app.plan_running());
    // A take is being made: its question says it ends and is kept.
    assert_eq!(
        b.app.stop_plan_words(),
        (
            "The step under way ends now and its take is kept, with every take before it. \
             No more steps start.",
            "Keep Measuring"
        )
    );
    b.app.stop_plan_at(T0 + 300.0);
    assert!(!b.app.plan_running_at(T0 + 300.0));
    b.until(T0 + 300.0, "the stop noted", |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
            .take
            .is_some()
    });
    assert!(!b.app.plan_running_at(T0 + 300.0));
    assert_eq!(b.kept_take(0).step, 1);
    let rows = b.app.running_rows_at(T0 + 400.0).unwrap();
    let states: Vec<_> = rows.rows.iter().map(|r| r.state.clone().unwrap()).collect();
    assert!(states[0].starts_with("Stopped "), "{states:?}");
    assert_eq!(&states[1..], ["Not run", "Not run", "Not run"]);
    // Nothing more starts, whenever.
    b.app.plan_tick_at(T0 + 30.0 * H);
    assert_eq!(b.run().steps[1].began, None);
}

/// The words the Test Plan pane draws.
pub(in crate::app) fn pane_lines(app: &mut TimegrapherApp) -> Vec<String> {
    let ctx = crate::app::tests::themed();
    let out = ctx.run(crate::app::tests::screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.plan_pane(ui));
    });
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// The pane says to wind the watch and press Start Plan only where there
/// is one: before New Test it names New Test, and while another test runs
/// it says so, with a stand or without, as winding the watch would spoil
/// that test (#3431).
#[test]
fn the_pane_says_to_wind_the_watch_only_with_start_plan_there() {
    let wind = "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card.";
    let new_test = "New Test sets the plan up on a clear Bench.";
    let running =
        "Another test is running on this station. Once it ends, New Test sets the plan up.";
    let mut b = bench("pane-next", &[four_steps()]);
    let said = |app: &mut TimegrapherApp| -> Vec<String> {
        let any = [wind, new_test, running, plan::words::NEEDS_STAND];
        let lines = pane_lines(app).into_iter();
        lines.filter(|l| any.contains(&l.as_str())).collect()
    };
    assert_eq!(said(&mut b.app), [wind]);
    b.app.leave_ready_test();
    assert_eq!(said(&mut b.app), [new_test]);
    b.app.new_take(NewTake::PowerReserve, false);
    b.app.start_reserve_asked(true);
    b.until(T0, "the run began", |a| a.test_listening());
    assert_eq!(said(&mut b.app), [running]);
    let stand = b.app.station_mut().stand.take();
    assert_eq!(said(&mut b.app), [running]);
    b.app.station_mut().stand = stand;
    b.app.stop_listening();
    assert_eq!(said(&mut b.app), [new_test]);
}

/// The Test Plan pane says why Start Plan is greyed, in its hover's words,
/// where it otherwise says to wind the watch and start: with no watch
/// picked and with no stand (#3530, #3502). With no plan kept Start Plan is
/// greyed too, before any other reason (#3170).
#[test]
fn the_pane_says_why_start_plan_is_greyed() {
    use timegrapher_core::plan::words;
    let mut b = bench("why-pane", &[four_steps()]);
    let says = |app: &mut TimegrapherApp, line: &str| {
        let all = pane_lines(app);
        let either = [words::BEFORE_START, words::NEEDS_WATCH, words::NEEDS_STAND];
        let said: Vec<&String> = all
            .iter()
            .filter(|l| either.contains(&l.as_str()))
            .collect();
        assert_eq!(said, [line], "{all:?}");
    };
    says(&mut b.app, words::BEFORE_START);
    let watch = b.app.watches_view.watch_open.take();
    says(
        &mut b.app,
        "Pick the watch in Watches first: a plan keeps each step's take with it.",
    );
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some(words::NEEDS_WATCH)
    );
    b.app.watches_view.watch_open = watch;
    says(&mut b.app, words::BEFORE_START);
    b.app.station_mut().stand = None;
    says(
        &mut b.app,
        "A plan turns the watch: set up a stand on this station first",
    );
    b.app.plans = test_plan_pane::Plans::default();
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some("Choose a plan first")
    );
}

/// Start Plan is greyed, saying why: with no stand, and with no watch
/// picked to keep the takes with.
#[test]
fn start_plan_says_why_it_cant_start() {
    let mut b = bench("why", &[four_steps()]);
    assert_eq!(b.app.start_plan_why_not().as_deref(), None);
    b.app.watches_view.watch_open = None;
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some(plan::words::NEEDS_WATCH)
    );
    b.app.station_mut().stand = None;
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some(timegrapher_core::plan::words::NEEDS_STAND)
    );
    // Greyed, it starts nothing.
    b.app.start_plan_at(T0);
    assert!(b.app.bench.test.plan_run.is_none());
}

/// Start Plan needs no pick while nobody knows where the stand is (#3449):
/// every step has positions of its own, which its stand turns the watch to
/// first (#3705).
#[test]
fn start_plan_needs_no_pick_where_the_stand_is_not_known() {
    let mut b = bench("not-known", &[four_steps()]);
    b.app.bench.test.not_known = true;
    assert_eq!(b.app.start_plan_why_not(), None);
}

/// Start Plan is greyed for a stand picked but not set up, its hover
/// saying so in core's words; greyed, it starts nothing; set up, it starts
/// (#3107). A fault in the plan's own content comes first: a step with no
/// positions, on a stand not set up, says it needs its positions (Hugh
/// 175 on #3129).
#[test]
fn start_plan_is_greyed_for_a_stand_that_cant_turn_the_watch() {
    use crate::app::stand_turn::tests::UNREADY;
    use timegrapher_core::plan::words;
    let mut b = bench("unready", &[four_steps()]);
    UNREADY.with(|u| u.set(true));
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some(words::STAND_NOT_SET_UP)
    );
    b.app.start_plan_at(T0);
    assert!(b.app.bench.test.plan_run.is_none());
    UNREADY.with(|u| u.set(false));
    assert_eq!(b.app.start_plan_why_not().as_deref(), None);
    b.app.start_plan_at(T0);
    assert!(b.app.bench.test.plan_run.is_some());
    // A step with no positions says so first: the stand is no use to it.
    let mut b = bench("unready-current", &[at_current()]);
    UNREADY.with(|u| u.set(true));
    assert_eq!(
        b.app.start_plan_why_not(),
        Some(words::needs_positions_hover(1))
    );
    b.app.start_plan_at(T0);
    assert!(b.app.bench.test.plan_run.is_none());
    UNREADY.with(|u| u.set(false));
}

/// A plan kept before #3705, its second step at Current Position Only.
fn at_current() -> Plan {
    Plan {
        name: "Kept Before".into(),
        steps: vec![
            Step::cycle(RunDownPositions::CycleSix, plan::Until::ForH { h: 1.0 }),
            Step::cycle(RunDownPositions::Current, plan::Until::Stops),
        ],
    }
}

/// Through core's own check of the stands' settings: a stand that isn't
/// kept there, never set up, greys Start Plan (#3107).
#[test]
fn start_plan_reads_the_stands_settings() {
    let mut b = bench("unready-kept", &[four_steps()]);
    crate::app::stand_turn::tests::OPENER.with(|o| *o.borrow_mut() = None);
    b.app.station_mut().stand =
        Some(serde_json::from_str(r#"{"controller":{"sim":97},"bus_ids":[1,2]}"#).unwrap());
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some(timegrapher_core::plan::words::STAND_NOT_SET_UP)
    );
}

/// While a plan runs the status bar names it and its step, and the pane's
/// title line names the plan, the watch and the start, all in core's
/// words, whole (#3062 spec, pick 1A).
#[test]
fn the_status_bar_and_title_name_the_plan_and_its_step() {
    let mut b = bench("words", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    assert_eq!(
        b.app.status_words(),
        "Test Plan · W · Bench Check, step 1 of 4, Positions Test"
    );
    let rows = b.app.running_rows_at(T0 + 60.0).unwrap();
    assert_eq!(
        rows.title,
        timegrapher_core::plan::words::running_title(b.run(), "W")
    );
    assert!(rows.title.ends_with(", wound fully"), "{}", rows.title);
    // The step under way: marked, how far through it is of its length, and a
    // bar; the rest after the step before, or due 24 h after the wind.
    assert!(rows.rows[0].now);
    assert!(rows.rows[0].progress.is_some());
    let states: Vec<_> = rows.rows.iter().map(|r| r.state.clone()).collect();
    assert!(
        states[0]
            .as_deref()
            .is_some_and(|s| s.starts_with("1:00 of ")),
        "{states:?}"
    );
    assert_eq!(states[1].as_deref(), Some("After step 1"));
    assert_eq!(states[2].as_deref(), Some("After step 2"));
    assert!(
        states[3]
            .as_deref()
            .is_some_and(|s| s.starts_with("Due ") && s.ends_with(", 24 h after winding")),
        "{states:?}"
    );
    b.app.stop_plan_at(T0 + 120.0);
}

/// Each step's row has one mark: ✓ in its number's place once done, the
/// number on a blue disc for the one running, the number alone for the
/// rest, so every name starts at the same place (#4733).
#[test]
fn each_step_has_one_mark_and_the_one_running_is_on_a_disc() {
    let mut b = bench("marks", &[four_steps()]);
    b.app.start_plan_at(T0);
    let log = Arc::clone(&b.log);
    b.until(T0, "the stand turned to Dial Up", |_| {
        log.lock().unwrap().iter().any(|l| l.starts_with("turn"))
    });
    b.end_test(0, T0 + 600.0);
    b.until(T0 + 600.0, "the second test began", |a| a.guided_running());

    let ctx = crate::app::tests::themed();
    let mut out = egui::FullOutput::default();
    for _ in 0..2 {
        out = ctx.run(crate::app::tests::screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| b.app.plan_pane(ui));
        });
    }
    let texts: Vec<_> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect();
    let steps = &b.run().plan.steps;
    let names: Vec<_> = (steps.iter())
        .map(timegrapher_core::plan::words::step_name)
        .collect();
    let rows: Vec<_> = (texts.iter()).filter(|t| names.contains(&&*t.0)).collect();
    assert_eq!(rows.len(), 4, "{texts:?}");
    assert!(rows.iter().all(|r| r.1.left() == rows[0].1.left()));
    let marks: Vec<_> = (rows.iter())
        .map(|(_, name)| {
            let on_row =
                |r: &egui::Rect| r.right() <= name.left() && name.y_range().contains(r.center().y);
            let words: Vec<_> = (texts.iter().filter(|t| on_row(&t.1)))
                .map(|t| t.0.as_str())
                .collect();
            let disc = out.shapes.iter().any(|c| {
                matches!(&c.shape, egui::Shape::Circle(d)
                    if d.fill == theme::DARK.accent && name.y_range().contains(d.center.y))
            });
            (words.join(" "), disc)
        })
        .collect();
    let want = [("✓", false), ("2", true), ("3", false), ("4", false)];
    assert_eq!(marks, want.map(|(w, d)| (w.to_string(), d)));
    b.app.stop_plan_at(T0 + 700.0);
}

/// [`held_full_kept`], run until the 24 h step is due.
fn held_then_full(tag: &str, full_began: f64) -> Bench {
    let mut b = held_full_kept(tag, full_began);
    b.app.plan_tick_at(T0 + 24.0 * H);
    b
}

/// A Hold Dial Up for 12 h, then the Full Wind test, then 24 Hours After
/// (Norm 190 on #3095): run until the Full Wind test is over, its results
/// kept beside its take as begun at `full_began`.
fn held_full_kept(tag: &str, full_began: f64) -> Bench {
    let plan = Plan {
        name: "Held First".into(),
        steps: vec![
            Step::hold("DU", Some(12.0 * H)),
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let mut b = bench(tag, &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening in DU", |a| a.running());
    b.hear_a_second();
    b.until(T0 + 12.0 * H, "the hold ended", |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
            .take
            .is_some()
    });
    b.input = None;
    b.app.plan_tick_at(T0 + 12.0 * H);
    b.end_test(1, T0 + 12.2 * H);
    let full = b.run().steps[1].take.clone().unwrap();
    std::fs::write(
        b.watch_dir
            .join(library::TAKES)
            .join(full)
            .join(guided::RESULTS_FILE),
        full_wind(full_began).to_json(),
    )
    .unwrap();
    b
}

/// A plan waiting for its next step has nothing open, and its station's
/// Stand menu stays greyed, saying why, until the plan is stopped (#4219).
#[test]
fn the_stand_menu_stays_greyed_while_a_plan_waits() {
    let mut b = held_full_kept("stand-menu", T0 + 12.0 * H);
    b.app.plan_tick_at(T0 + 13.0 * H);
    CLOCK.with(|c| c.set(Some(T0 + 13.0 * H)));
    assert!(
        b.app.bench_stands().is_empty(),
        "nothing has the stand open"
    );
    let why = b.app.stand_pick_refused(0).expect("greyed");
    assert!(why.contains("stop the test or plan"), "{why}");
    b.app.stop_plan_at(T0 + 14.0 * H);
    assert_eq!(b.app.stand_pick_refused(0), None);
}

/// The Microphone menu is greyed too while a plan waits for its next step,
/// saying why: the step would listen to the microphone picked, another
/// watch's maybe. It opens again once the plan is stopped (#4241).
#[test]
fn the_microphone_menu_stays_greyed_while_a_plan_waits() {
    let mut b = held_full_kept("mic-menu", T0 + 12.0 * H);
    b.app.plan_tick_at(T0 + 13.0 * H);
    CLOCK.with(|c| c.set(Some(T0 + 13.0 * H)));
    assert!(!b.app.running(), "between its steps");
    // All that shows with the pointer resting on the menu, then pressing it.
    let pressed = |app: &mut TimegrapherApp| {
        let ctx = crate::app::tests::themed();
        ctx.style_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        let mut at = egui::Pos2::ZERO;
        let mut text = String::new();
        for frame in 0..8 {
            let mut input = crate::app::tests::screen();
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            input.events = match frame {
                0 => vec![],
                4 => vec![button(true)],
                5 => vec![button(false)],
                _ => vec![egui::Event::PointerMoved(at)],
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.station_menu(ui, 300.0, true, 0);
                    at = ui.min_rect().left_top() + egui::vec2(40.0, 10.0);
                });
            });
            text += &crate::app::tests::painted_text(&out);
        }
        text
    };
    let text = pressed(&mut b.app);
    assert!(text.contains("stop the test or plan"), "{text}");
    assert!(!text.contains("Rescan"), "{text}");
    b.app.stop_plan_at(T0 + 14.0 * H);
    let text = pressed(&mut b.app);
    assert!(text.contains("Rescan"), "{text}");
}

/// A test's last position can't be measured again while a plan waits for
/// its next step: hours on, it would count as the full wind figure. It can
/// once the plan is stopped (#4246).
#[test]
fn a_position_is_not_measured_again_while_a_plan_waits() {
    let mut b = held_full_kept("again", T0 + 12.0 * H);
    b.app.plan_tick_at(T0 + 13.0 * H);
    CLOCK.with(|c| c.set(Some(T0 + 13.0 * H)));
    let whole = guided::tests::whole(guided::Test::new(), Some(3.0), None);
    b.app.bench.test.guided = Some(whole);
    let again = |app: &mut TimegrapherApp| {
        app.guided_tick(&egui::Context::default());
        app.bench.test.guided.as_ref().unwrap().last_again()
    };
    assert_eq!(again(&mut b.app), None);
    b.app.stop_plan_at(T0 + 14.0 * H);
    assert_eq!(again(&mut b.app), Some(5));
}

/// The 24 h step records 24.0 h since the run's wind, not the 12 since
/// its pair began (Norm 175 Q5, Norm 190 on #3095).
#[test]
fn a_24_h_step_records_hours_since_the_runs_wind() {
    let mut b = held_then_full("wind-h", T0 + 12.0 * H);
    b.until(T0 + 24.0 * H, "the 24 h test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert_eq!(
        test.full.as_ref().map(|f| f.0.began_unix),
        Some(T0 + 12.0 * H)
    );
    assert_eq!(test.wind_h(), Some(24.0));
}

/// A 24 h step runs against its full-wind test as that take is read now: a
/// lift angle put right in it while the plan waited (#4224).
#[test]
fn a_24_h_step_runs_against_its_full_wind_test_as_read_now() {
    use crate::app::results_again::tests::{finished, session};
    let mut b = held_full_kept("lift-right", T0 + 12.0 * H);
    let take = b.run().steps[1].take.clone().unwrap();
    let dir = b.watch_dir.join(library::TAKES).join(take);
    let made = b.base.join("made");
    let full = guided::FullWind {
        began_unix: T0 + 12.0 * H,
        ..finished(&made)
    };
    // The take the plan made is silence: this test's sound, still its take.
    let file = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&file).unwrap();
    let plan = &text[text.find("[plan_run]").expect("the plan's mark")..];
    for f in std::fs::read_dir(&dir).unwrap().flatten() {
        std::fs::remove_file(f.path()).unwrap();
    }
    let sound = "take_part01-001.wav";
    std::fs::copy(made.join(sound), dir.join(sound)).unwrap();
    std::fs::write(&file, session(53.0, &["DU", "DD"]) + plan).unwrap();
    std::fs::write(dir.join(guided::RESULTS_FILE), full.to_json()).unwrap();
    let against = |a: &TimegrapherApp| {
        let t = a.bench.test.guided.as_ref()?;
        Some(t.full.as_ref()?.0.clone())
    };
    b.app.plan_tick_at(T0 + 24.0 * H);
    b.until(T0 + 24.0 * H, "the 24 h test began", |a| a.guided_running());
    b.until_within(T0 + 24.0 * H, "its full wind test was read", 300, |a| {
        a.bench.test.compare_take.is_none()
            && against(a).is_some_and(|f| f.lift_angle_deg == Some(53.0))
    });
    let now = against(&b.app).unwrap();
    assert!(now.positions[0].amplitude_deg > full.positions[0].amplitude_deg);
}

/// A full-wind test begun before the run's wind is never the 24 h step's
/// pair: the plan stops, saying so whole, and the step keeps no take
/// (Norm 190, Hugh 160 on #3095).
#[test]
fn a_24_h_step_with_no_pair_from_this_run_stops_the_plan() {
    let b = held_then_full("no-pair", T0 - 4.0 * H);
    assert!(!b.app.plan_running_at(T0 + 24.0 * H));
    assert!(b.run().stopped.is_some());
    assert_eq!(b.run().steps[2].take, None, "not the Full Wind test's take");
    assert_eq!(
        b.app.message.as_ref().map(|m| m.0.as_str()),
        Some(
            "The plan stopped\nStep 3 has no Full Wind Positions Test from this run of the plan \
             to compare with."
        )
    );
}

/// Another run's take under the Full Wind test's name, its own moved away
/// while the plan waited, is never the 24 h step's pair (#3946), though it
/// too began after this run's wind.
#[test]
fn a_24_h_step_is_never_paired_with_another_runs_take() {
    let mut b = held_full_kept("not-own", T0 + 12.0 * H);
    let link = b.kept_take(1);
    let take = b.run().steps[1].take.clone().unwrap();
    let file = b.watch_dir.join(library::TAKES).join(take).join(MANIFEST);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(&link.run), "{text}");
    std::fs::write(&file, text.replace(&link.run, "0f0f0f0f0f0f0f0f")).unwrap();
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert!(!b.app.plan_running_at(T0 + 24.0 * H));
    assert_eq!(b.run().steps[2].take, None);
    let said = b.app.message.as_ref().map(|m| m.0.as_str());
    assert!(
        said.is_some_and(|m| m.contains("no Full Wind Positions Test from this run")),
        "{said:?}"
    );
}

/// Start Plan is greyed for a 24 Hours After step with no Full Wind test
/// before it, after the stand and before a step this build doesn't run
/// (Hugh 160 on #3095).
#[test]
fn start_plan_names_a_24_h_step_with_no_full_wind_before_it() {
    let lone = Plan {
        name: "Next Day".into(),
        steps: vec![
            Step::hold("DU", Some(24.0 * H)),
            Step::positions_test(Wind::DayAfter),
            Step::cycle(RunDownPositions::CycleSix, plan::Until::Stops),
        ],
    };
    let mut b = bench("unpaired", &[lone]);
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some("Step 2 needs a Full Wind Positions Test before it in the plan")
    );
    b.app.station_mut().stand = None;
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some(timegrapher_core::plan::words::NEEDS_STAND)
    );
}

/// Move Watches… while the plan waits for its 24 h step: the step waits
/// for the move, then begins, noted in the run file where the move put
/// it, with nothing left at the old place (Felix 46 on #3095).
#[test]
fn a_plan_waiting_through_move_watches_carries_on_where_its_watch_went() {
    let plan = Plan {
        name: "Two Halves".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let mut b = bench("moved", &[plan]);
    b.app.start_plan_at(T0);
    b.end_test(0, T0 + 600.0);
    let first = b.run().steps[0].take.clone().unwrap();
    std::fs::write(
        b.watch_dir
            .join(library::TAKES)
            .join(first)
            .join(guided::RESULTS_FILE),
        full_wind(T0).to_json(),
    )
    .unwrap();
    let from = b.base.join("Timegrapher Data");
    let to = b.base.join("Moved Data");
    let runs_at = |root: &Path| {
        let rest = b.watch_dir.strip_prefix(&from).unwrap();
        root.join(rest).join(store::RUNS)
    };
    let (old_runs, new_runs) = (runs_at(&from), runs_at(&to));
    // Moving: the step comes due, and waits.
    // Unlocked, as Move Watches… does before its copy (a held lock
    // can't be moved on Windows).
    if let Ok(Some(l)) = &mut b.app.library {
        l.unlock();
    }
    let (_tx, rx) = std::sync::mpsc::channel();
    b.app.library_moving = Some((to.clone(), rx));
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert_eq!(b.run().steps[1].began, None, "waits for the move");
    library::move_library(&from, &to).unwrap();
    b.app.paths_moved(&from, &to);
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert_eq!(b.run().steps[1].began, None, "still moving");
    // Moved: it begins, noted where the run file is now.
    b.app.library_moving = None;
    b.app.use_library(Some(to.clone()));
    b.watch_dir = to.join(b.watch_dir.strip_prefix(&from).unwrap());
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert!(b.run().steps[1].began.is_some(), "{:?}", b.app.message);
    // Nothing noted at the old place: gone, or (where the move left a
    // file the system still held, as Windows may) never written since.
    let old_noted = std::fs::read_dir(&old_runs)
        .map(|d| {
            d.flatten()
                .filter_map(|f| store::load_run(&f.path()).ok())
                .collect()
        })
        .unwrap_or_else(|_| Vec::new());
    assert!(
        old_noted.iter().all(|r| r.steps[1].began.is_none()),
        "nothing noted at the old place"
    );
    let file = std::fs::read_dir(&new_runs)
        .unwrap()
        .flatten()
        .next()
        .unwrap();
    let kept = store::load_run(&file.path()).unwrap();
    assert_eq!(kept.steps[1].began, b.run().steps[1].began);
}

/// A stand that stops part way through a test step (a limit or the
/// encoder's seam missing a position) stops the plan, saying why, as a
/// hold's stand failure does, keeping the take so far; nothing more
/// starts (Walter 196 on #3095). The fault is set as the stand's thread
/// gives it to the test.
#[test]
fn a_stand_stopping_in_a_test_step_stops_the_plan_saying_why() {
    let mut b = bench("stand-stops", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the first test began", |a| a.guided_running());
    b.hear_a_second();
    let why = "the stand's tilt servo is outside its limits";
    b.app.bench.test.guided.as_mut().unwrap().stand_fault = Some(why.into());
    b.until(T0 + 60.0, "the plan stopped", |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    assert_eq!(
        b.app.message.as_ref().map(|m| m.0.as_str()),
        Some(
            "The plan stopped\nThe stand couldn't turn the watch: the stand's tilt servo is \
             outside its limits."
        )
    );
    // The status bar shows the first line: that the plan stopped.
    let shown = b
        .app
        .message
        .as_ref()
        .map(|m| crate::app::readouts::error_short(&m.0));
    assert_eq!(shown.as_deref(), Some("The plan stopped…"));
    // The pane keeps it under its title, whatever the status bar says next.
    b.app.info_msg("Analysed the saved take again".into());
    let rows = b.app.running_rows_at(T0 + 60.0).unwrap();
    assert_eq!(
        rows.stopped_why.as_deref(),
        Some(
            "The plan stopped\nThe stand couldn't turn the watch: the stand's tilt servo is \
             outside its limits."
        )
    );
    assert!(!b.app.plan_running_at(T0 + 60.0));
    assert!(b.run().steps[0].take.is_some(), "its take kept");
    assert_eq!(b.kept_take(0).step, 1);
    b.app.plan_tick_at(T0 + 120.0);
    assert_eq!(b.run().steps[1].began, None, "nothing more starts");
}

/// Frames at `now` with every input opening for a step answered with
/// `error`, as an unplugged or busy device answers, until the plan stops.
fn opening_fails(b: &mut Bench, now: f64, error: &str) {
    CLOCK.with(|c| c.set(Some(now)));
    let began = std::time::Instant::now();
    while b.run().stopped.is_none() {
        if b.app.opening_input() {
            b.app.open_failed_with(error);
        }
        assert!(
            began.elapsed() < std::time::Duration::from_secs(10),
            "never stopped; {:?}",
            b.app.message
        );
        b.app.poll();
        b.app.plan_tick_at(now);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// The input fails to open for a step's take, a test's or a hold's: the
/// plan stops, saying so on its first line and why on the next, and the
/// step keeps no take; it never counts on with nothing recorded (Vernon
/// 265 on #3095).
#[test]
fn an_input_that_wont_open_stops_the_plan_saying_why() {
    let mut b = bench("no-input-test", &[four_steps()]);
    b.app.start_plan_at(T0);
    opening_fails(&mut b, T0, "no such device");
    assert!(!b.app.plan_running_at(T0 + H));
    assert!(b.run().steps[0].began.is_some());
    assert_eq!(b.run().steps[0].take, None);
    let said = b.app.message.as_ref().map(|m| m.0.clone()).unwrap();
    assert!(
        said.starts_with("The plan stopped\nCan't open the input."),
        "{said}"
    );
    assert_eq!(
        crate::app::readouts::error_short(&said),
        "The plan stopped…"
    );

    // A step held in one position: its take won't open, so nothing turns.
    let hold = Plan {
        name: "Held".into(),
        steps: vec![Step::hold("CL", Some(H))],
    };
    let mut b = bench("no-input-hold", &[hold]);
    b.app.start_plan_at(T0);
    opening_fails(&mut b, T0, "no such device");
    assert!(b.turns().is_empty(), "{:?}", b.turns());
    assert!(!b.app.plan_running_at(T0 + 2.0 * H));
    assert_eq!(b.run().steps[0].take, None, "no take, never ✓");
    assert_eq!(b.run().steps[0].ended, None);
    let said = b.app.message.as_ref().map(|m| m.0.clone()).unwrap();
    assert!(
        said.starts_with("The plan stopped\nCan't open the input."),
        "{said}"
    );
}

/// The reason comes from the input's own fault, never a stale error the
/// status bar still shows; with no fault of its own, the plain words
/// (Hugh 160 on #3095).
#[test]
fn an_input_stop_names_the_inputs_fault_not_a_stale_error() {
    let mut b = bench("stale", &[four_steps()]);
    b.app.error("Couldn't read the calibre list".into());
    b.app.start_plan_at(T0);
    opening_fails(&mut b, T0, "no such device");
    let why = format!(
        "The plan stopped\n{}",
        crate::app::recording::open_failure_words("no such device")
    );
    assert_eq!(
        b.app.message.as_ref().map(|m| m.0.as_str()),
        Some(why.as_str())
    );
    // With no fault of the input's own: the plain words.
    b.app.bench.recording.input_fault = None;
    b.app.error("Couldn't read the calibre list".into());
    assert_eq!(
        b.app.input_stopped(),
        "The plan stopped\nThe input stopped or didn't open."
    );
}

/// The spec's five steps (#3062, "Tests asked for"): [`four_steps`], then
/// a run-down turned through the six.
fn five_steps() -> Plan {
    let mut p = four_steps();
    p.steps
        .push(Step::cycle(RunDownPositions::CycleSix, plan::Until::Stops));
    p
}

/// The watch heard (21,600 bph, 280°) for `ticks_s` seconds, then nothing
/// for `silent_s`, sent on the take's input a second at a time; after each
/// second the run's beats are read as the window reads them and the plan
/// ticks at `now`, a second later each second. Stops once the run has
/// ended in the silence. Gives the stand's turns as they stood when the
/// silence began.
pub(in crate::app) fn hear_run(b: &mut Bench, ticks_s: usize, silent_s: usize, now: f64) -> usize {
    hear_run_on(b, 0, ticks_s, silent_s, now)
}

/// Waits until the run's stand asks whether it matches its drawing: its
/// thread asks in its own time.
fn wait_asks(b: &mut Bench) {
    wait("the stand never asked", || {
        b.app.reserve_stand_follow(b.app.heard_s());
        b.app.reserve_first_asks()
    });
}

/// The run heard on, a second at a time, until `done`: 2 min of wall clock
/// at most, for a busy machine reads the sound slowly.
fn hear_on(b: &mut Bench, what: &str, done: impl Fn(&TimegrapherApp) -> bool) {
    let began = std::time::Instant::now();
    while !done(&b.app) {
        assert!(began.elapsed().as_secs() < 120, "{what}");
        let heard = b.app.heard_s().round() as usize;
        hear_run_on(b, heard, 1, 0, T0);
    }
}

/// [`hear_run`] in a take that has heard `from_s` seconds already, its
/// blocks' clock carrying on from there.
fn hear_run_on(b: &mut Bench, from_s: usize, ticks_s: usize, silent_s: usize, now: f64) -> usize {
    hear_run_at(b, 0.0, from_s, ticks_s, silent_s, now)
}

/// [`hear_run_on`] with the watch at `rate` s/d.
fn hear_run_at(
    b: &mut Bench,
    rate: f64,
    from_s: usize,
    ticks_s: usize,
    silent_s: usize,
    now: f64,
) -> usize {
    let cfg = SynthConfig {
        duration_s: ticks_s as f64,
        bph: 21_600,
        rate_s_per_day: rate,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    hear_sound(b, &ticks, from_s, silent_s, now)
}

/// [`hear_run_on`] with whole seconds of any sound for the watch's.
fn hear_sound(b: &mut Bench, ticks: &[f32], from_s: usize, silent_s: usize, now: f64) -> usize {
    let tx = b.input.clone().expect("the run-down's input");
    let ticks_s = ticks.len() / 48_000;
    let silence = vec![0.0f32; 48_000];
    let mut turns_at_silence = 0;
    for k in 0..ticks_s + silent_s {
        if k == ticks_s {
            turns_at_silence = b.turns().len();
            b.running_title = b
                .app
                .bench
                .test
                .reserve
                .as_ref()
                .map(crate::reserve::run_title);
        }
        let samples = ticks.chunks(48_000).nth(k).unwrap_or(&silence).to_vec();
        let at = b.clock + std::time::Duration::from_secs((from_s + k) as u64);
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples,
            at,
        }))
        .unwrap();
        let to = b.app.heard_s() + 0.9;
        for _ in 0..500 {
            b.app.poll_for(std::time::Duration::from_millis(50));
            if b.app.heard_s() >= to {
                break;
            }
        }
        assert!(b.app.heard_s() >= to, "second {k} not taken in");
        b.app.bench.recording.audio_at = Some(Instant::now());
        b.app.e_stop_if_pressed();
        b.app.reserve_follow();
        b.app.plan_tick_at(now + k as f64);
        // The stand's thread answers a turn at once; it is taken in on the
        // next second's read.
        std::thread::sleep(std::time::Duration::from_millis(3));
        if k > ticks_s && !b.app.reserve_running() {
            break;
        }
    }
    turns_at_silence
}

/// The kept results of the run-down step `i` kept.
pub(in crate::app) fn run_down_results(b: &Bench, i: usize) -> core_reserve::Results {
    let take = b.run().steps[i].take.clone().expect("the run-down's take");
    let dir = b.watch_dir.join(library::TAKES).join(take);
    let text = std::fs::read_to_string(dir.join(core_reserve::FILE)).unwrap();
    core_reserve::Results::from_json(&text).unwrap()
}

/// The spec's headless run (#3062, "Tests asked for"; A5): a five-step
/// plan through its 24 Hours After step and a run-down turned through the
/// six, to a stop. Each step keeps its own take naming the run; the stand
/// turns the watch to the cycle's first position before the run begins
/// and on after each visit, never while the watch is silent; and the
/// position it holds at the stop is the one the record names.
#[test]
fn a_five_step_plan_runs_down_turning_the_watch_to_a_stop() {
    let mut b = bench("five", &[five_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the first test began", |a| a.guided_running());
    b.end_test(0, T0 + 600.0);
    b.until(T0 + 600.0, "the poise test began", |a| a.guided_running());
    b.end_test(1, T0 + 1200.0);
    hold_an_hour_in_crown_left(&mut b, T0 + 1200.0);
    day_after(&mut b, T0 + 1200.0 + H);
    let before = b.turns().len();

    // 5: the run-down, each visit the one Settle and Each Position.
    b.timings(5.0, 20.0);
    let now = T0 + 24.3 * H;
    b.app.plan_tick_at(now);
    b.until(now, "the run-down began", |a| a.reserve_running());
    assert_eq!(b.app.plan_step(), Some(4));
    let silent_from = hear_run(&mut b, 70, 700, now);
    b.until_within(now, "the run-down kept its take", 120, |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[4]
            .take
            .is_some()
    });
    assert_eq!(b.kept_take(4).step, 5);
    assert!(!b.app.plan_running_at(now), "the plan is done");

    // Turned to Dial Up before the run, then on in the six's order, and
    // never once the watch went silent.
    let run_turns: Vec<String> = b.turns()[before..].to_vec();
    assert!(run_turns.len() >= 3, "{run_turns:?}");
    let six: Vec<String> = CorePosition::ALL
        .iter()
        .map(|p| format!("turn {}", p.code()))
        .collect();
    assert_eq!(run_turns, six[..run_turns.len()], "in the six's order");
    assert_eq!(
        b.turns().len(),
        silent_from,
        "no turn while the watch was silent"
    );

    // The record: a stop, cycled through the six, stopped in the position
    // the stand held, each visit kept.
    let r = run_down_results(&b, 4);
    assert_eq!(r.ending, Ending::Stopped);
    // Its power reserve counts from the wind Start Plan set, a day
    // before the run-down began, not from its own first beat (#3272).
    let began = b.run().began_unix(4).unwrap() - b.run().wound_unix();
    assert!(began > 24.0 * H, "{began}");
    let before_first = r.wind_s - began;
    assert!(
        (0.0..120.0).contains(&before_first),
        "from the wind: {}",
        r.wind_s
    );
    assert_eq!(r.reserve_s(), r.wind_s + r.run_s);
    assert!(r.run_words().starts_with("24 h"), "{}", r.run_words());
    // While it ran, after its first beat, its title counted from the wind
    // too, so it doesn't jump as the run ends (Hugh 199 on #3291).
    let live = b
        .running_title
        .clone()
        .expect("the run's title while it ran");
    assert!(live.starts_with("24 h"), "{live}");
    let cycle = r.cycle.expect("the cycle kept");
    let codes: Vec<&str> = CorePosition::ALL.iter().map(|p| p.common()).collect();
    assert_eq!(cycle.positions, codes);
    assert_eq!((cycle.settle_s, cycle.each_s), (5.0, 20.0));
    assert_eq!(cycle.visits.len(), run_turns.len());
    let held = CorePosition::ALL[run_turns.len() - 1].common();
    assert_eq!(cycle.stopped_in.as_deref(), Some(held));
    // The card names where the watch stopped, for the next take (Vernon
    // 274).
    assert_eq!(Some(b.app.bench.take.position), Position::from_name(held));
    assert_eq!(Some(b.app.shown_position()), Position::from_name(held));
    assert_eq!(r.position, codes[..run_turns.len()].join(" "));
    // The run begins at the first position: none of its beats is heard
    // before the watch is there.
    assert!(r.first_beat_s >= cycle.visits[0].from_s);
    // The run notes the last beat, the silence's wait before the step's
    // end (Walter 250 on #3281).
    let step = &b.run().steps[4];
    assert!(step.watch_stopped);
    let unix = |s: &Option<String>| {
        timegrapher_core::full_wind::unix_of_utc(s.as_deref().unwrap()).unwrap()
    };
    let waited = unix(&step.ended) - unix(&step.last_beat);
    assert!(
        (waited - core_reserve::STOP_AFTER_S).abs() < 5.0,
        "the last beat {waited} s before the end"
    );
}

/// A plan whose one step is a run-down turned through the six.
fn run_down_only() -> Plan {
    Plan {
        name: "Run Down".into(),
        steps: vec![Step::cycle(RunDownPositions::CycleSix, plan::Until::Stops)],
    }
}

/// The stand failing to turn the watch to the cycle's first position
/// stops the plan saying why, as for any step: no run begins.
#[test]
fn a_run_down_whose_first_turn_fails_stops_the_plan_saying_why() {
    let mut b = bench("first-fails", &[run_down_only()]);
    open_fakes_failing_at(&b.log, CorePosition::CH);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down's input opened", |a| a.reserve_running());
    // The stand's answer is read as the run's beats are.
    wait("the plan never stopped", || {
        b.app.reserve_follow();
        b.app.poll();
        b.app.plan_tick_at(T0);
        b.run().stopped.is_some()
    });
    assert_eq!(b.turns(), [turn(Position::DialUp)]);
    let r = b.app.bench.test.plan_run.as_ref().unwrap();
    assert_eq!(
        r.stopped_why(),
        Some(
            "The plan stopped\nThe stand couldn't turn the watch: the stand's tilt servo is \
             outside its limits."
        )
    );
    assert!(!b.app.reserve_running());
}

/// While a plan's Cycle runs, the Power Reserve pane's greyed Positions
/// menu shows the step's own positions, not the pane's choice; once the
/// run is over, the pane's choice again (Walter 250, #3282).
#[test]
fn the_positions_menu_shows_a_plan_cycles_own_positions_while_it_runs() {
    let mut b = bench("menu-shows-step", &[run_down_only()]);
    assert_eq!(
        b.app.bench.test.reserve_positions,
        RunDownPositions::Current
    );
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down's input opened", |a| a.reserve_running());
    assert_eq!(
        b.app.reserve_positions_shown_now(true),
        RunDownPositions::CycleSix
    );
    assert_eq!(
        b.app.reserve_positions_shown_now(false),
        RunDownPositions::Current
    );
}

/// The Power Reserve pane's own run, its first turn failing: the run never
/// began, so it keeps no take and asks nothing, listening stops, and the
/// stand's reason stays on the status bar (Walter 203 on #3114).
#[test]
fn a_cycled_runs_first_turn_failing_in_the_pane_keeps_no_take_and_says_why() {
    let mut b = bench("pane-first-fails", &[]);
    open_fakes_failing_at(&b.log, CorePosition::CH);
    b.app.new_take(NewTake::PowerReserve, false);
    b.app.bench.test.reserve_positions = RunDownPositions::CycleSix;
    b.app.start_reserve_asked(true);
    b.until(T0, "the run's input opened", |a| a.reserve_running());
    wait("the run never stopped", || {
        b.app.reserve_follow();
        b.app.poll();
        !b.app.reserve_running()
    });
    assert_eq!(b.turns(), [turn(Position::DialUp)]);
    for _ in 0..50 {
        b.app.poll();
    }
    assert_eq!(
        b.app.message.as_ref().map(|m| m.0.as_str()),
        Some(
            "The Power Reserve Test stopped before it began\nThe stand couldn't turn the watch: \
             the stand's tilt servo is outside its limits."
        )
    );
    assert!(b.app.bench.test.reserve.is_none(), "no run to show");
    assert_eq!(b.app.bench.test.test_keep, None, "no take to keep");
    assert!(!b.app.running(), "listening stopped");
}

/// A plan's Run Down whose input never opens: the plan stops, and its
/// choice of positions goes with it, so a run started by hand on the pane
/// afterwards stays in the one position its menu names (Felix 48 on
/// #3114).
#[test]
fn a_run_downs_positions_go_with_a_plan_that_stops_before_its_run() {
    let mut b = bench("run-down-no-input", &[run_down_only()]);
    b.app.start_plan_at(T0);
    opening_fails(&mut b, T0, "the device is busy");
    assert_eq!(b.app.bench.test.reserve_plan_positions, None);
    assert_eq!(
        b.app.bench.test.reserve_positions,
        RunDownPositions::Current
    );
    b.app.new_take(NewTake::PowerReserve, false);
    b.app.start_reserve_asked(true);
    b.until(T0, "the run's input opened", |a| a.reserve_running());
    b.app.reserve_follow();
    assert!(
        b.app.bench.test.reserve_stand.is_none(),
        "no stand turns it"
    );
    assert!(b.turns().is_empty());
    let t = b.app.bench.test.reserve.as_ref().unwrap();
    assert!(t.cycle.is_none() && t.first_turn.is_none(), "one position");
}

/// Eleven minutes of a fan over the watch end no run of a plan, and the stop
/// found once it is off says so (#4750).
#[test]
fn a_fan_ends_no_run_of_a_plan() {
    let mut b = bench("fan", &[run_down_only()]);
    b.timings(5.0, 3600.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    let mut rng = timegrapher_core::synth::Rng::new(5);
    let mut sound = generate(
        &SynthConfig {
            duration_s: 730.0,
            bph: 21_600,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    )
    .samples;
    let peak = sound.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    for v in &mut sound[70 * 48_000..] {
        *v += 0.9 * peak * rng.normal() as f32;
    }
    hear_sound(&mut b, &sound, 0, 0, T0);
    assert!(b.app.reserve_running(), "ended under the fan");
    let quiet = vec![0.0f32; 48_000];
    hear_sound(&mut b, &quiet, 730, 650, T0 + 730.0);
    assert!(!b.app.reserve_running(), "never ended");
    let t = b.app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.ending, Some(Ending::StoppedUnderNoise));
    let noise_s = t.results.as_ref().and_then(|r| r.noise_s).unwrap();
    assert!((640.0..680.0).contains(&noise_s), "{noise_s}");
}

/// The run begins where the stand's first turn arrives: beats heard
/// while the stand still turns the watch there don't count (Vernon 274 on
/// #3114).
#[test]
fn a_run_down_counts_no_beat_before_the_stand_arrives() {
    let mut b = bench("first-slow", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CH, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down's input opened", |a| a.reserve_running());
    hear_run(&mut b, 10, 0, T0);
    assert!(
        (b.app.bench.test.reserve.as_ref()).is_some_and(|t| t.first_turn.is_some()),
        "still waiting for the stand"
    );
    // The card and the Stand pane say the stand turns (Vernon 360 on
    // #3290).
    assert_eq!(
        b.app.stand_doing(),
        Some(crate::app::position_card::StandDoing::Turning)
    );
    release.store(true, Ordering::Relaxed);
    hear_run(&mut b, 15, 0, T0);
    // Arrived: the wait is over and the Info says where the run is.
    let t = b.app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.first_turn, None);
    // Its power reserve is from the wind to that first beat all the same,
    // the turn there included (#3853).
    let first = t.heard.first_s.expect("a beat heard there");
    assert!(first > 10.0, "after the turn: {first}");
    let wind_s = b.run().began_unix(0).unwrap() - b.run().wound_unix() + first;
    assert!((t.wind_s - wind_s).abs() < 1e-3, "{} {wind_s}", t.wind_s);
    let info = crate::reserve::info_lines_in(t, "", &[], b.app.position_names);
    assert!(
        info[0].starts_with("Running in Dial Up (DU). "),
        "{}",
        info[0]
    );
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    let r = run_down_results(&b, 0);
    let cycle = r.cycle.expect("the cycle kept");
    let arrived = cycle.visits[0].from_s;
    assert!(arrived >= 9.0, "the stand arrived at {arrived}");
    assert!(
        r.first_beat_s >= arrived,
        "{} before {arrived}",
        r.first_beat_s
    );
}

/// A Cycle whose stand is still turning to its first position as the take
/// begins, as after a Positions Test's Crown Right: the take the app keeps
/// is one core reads a position at a time, as the app does (Shane 11 on
/// #3592).
#[test]
fn a_cycle_begun_in_another_position_is_kept_as_a_run_read_apart() {
    let mut b = bench("cycle-late", &[run_down_only()]);
    b.app.bench.take.position = Position::CrownRight;
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CH, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down's input opened", |a| a.reserve_running());
    hear_run(&mut b, 10, 0, T0);
    release.store(true, Ordering::Relaxed);
    let second = |a: &TimegrapherApp| a.reserve_visits().is_some_and(|v| v.len() == 2);
    assert!(hear_until(&mut b, 60, T0, second), "DU, then in DD");
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the cycle kept its take", 120, |a| {
        (a.bench.test.plan_run.as_ref()).is_some_and(|r| r.run.stopped.is_some())
    });
    let take = b.run().steps[0].take.clone().expect("the cycle's take");
    let dir = b.watch_dir.join(library::TAKES).join(take);
    let (m, _) = read_manifest(&dir).unwrap().expect("its session file");
    let of = |e: &timegrapher_core::session::RecordingEntry| e.position.clone().unwrap();
    let positions: Vec<String> = m.recordings.iter().map(of).collect();
    assert_eq!(positions, ["CR", "DU"], "{:?}", m.recordings);
    let run = timegrapher_core::take::cycled_run(&dir, &m).unwrap();
    assert!(run.is_some(), "{:?}", m.recordings);
}

/// A run stopped while the stand turns the watch from one position to the
/// next: the visit it left ends where the turn began, and the record
/// names no position after it (Vernon 274 on #3114).
#[test]
fn a_run_down_stopped_mid_turn_ends_the_visit_it_left() {
    let mut b = bench("stop-mid-turn", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CB, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    assert_eq!(
        b.turns(),
        [turn(Position::DialUp), turn(Position::DialDown)],
        "turning to DD"
    );
    // Let the stand's thread go as Stop lets the stand go.
    release.store(true, Ordering::Relaxed);
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    let r = run_down_results(&b, 0);
    let cycle = r.cycle.expect("the cycle kept");
    assert_eq!(cycle.visits.len(), 1, "DU only: DD never arrived");
    let left = cycle.visits[0].to_s.expect("the visit left ends");
    assert!(left < r.last_beat_s, "it ends at the turn's start, {left}");
    assert_eq!(cycle.stopped_in, None);
}

/// The files of `from` as a crash leaves them, in the new folder `to`,
/// opened as a take.
fn opened_after_a_crash(from: &Path, to: &Path) -> TimegrapherApp {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
    opened_in_place(to)
}

/// The take in `to`, opened in an app of its own.
fn opened_in_place(to: &Path) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(to);
    let began = Instant::now();
    while app.bench.recording.batch.is_some() && began.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    app
}

/// The take recording into its watch, holding the sound as it does heard
/// live: all but its last few seconds. A test's sound comes faster than it
/// is saved, so on a slow machine the save under way can have begun long
/// before the end; the app starts the next at its next look (#3847).
fn take_as_live(app: &mut TimegrapherApp) -> PathBuf {
    app.wait_for_save();
    app.wait_for_so_far();
    app.poll();
    app.wait_for_save();
    let unsaved = app.bench.session.unsaved_s();
    assert!(unsaved < STREAM_EVERY_S, "{unsaved} s not in the watch");
    app.bench.session.saved_to().unwrap().to_path_buf()
}

/// A crash part way through a Cycle leaves each position's sound under
/// that position (#3483), in the take recording into its watch and in the
/// sound kept beside it: the visits so far, the run at least as long as
/// heard, never all of it under the first position.
#[test]
fn a_crash_during_a_cycle_leaves_each_visit_under_its_position() {
    let mut b = bench("cycle-crash", &[run_down_only()]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    let third = |a: &TimegrapherApp| {
        a.reserve_visits()
            .is_some_and(|v| v.len() == 3 && a.heard_s() > v[2].measure_from_s + 12.0)
    };
    assert!(hear_until(&mut b, 120, T0, third), "DU, DD, then in CD");
    let take = take_as_live(&mut b.app);
    let visits = b.app.reserve_visits().unwrap().to_vec();
    let rec = b.app.bench.session.recorder.as_mut().unwrap();
    rec.flush().unwrap();
    let kept = rec.dir().to_path_buf();
    for (from, name) in [(take, "in the watch"), (kept, "kept beside it")] {
        let app = opened_after_a_crash(&from, &b.base.join(name));
        assert_eq!(app.reserve_visits(), Some(&visits[..]), "{name}");
        let r = (app.bench.test.reserve.as_ref())
            .and_then(|t| t.results.as_ref())
            .unwrap();
        assert_eq!(r.ending, core_reserve::Ending::RecordingFailed, "{name}");
        assert_eq!(r.position, "DU DD CD", "{name}");
        let table = app.free_table(&egui::Context::default()).unwrap();
        for v in &visits {
            let p = Position::from_name(&v.position).unwrap();
            let label = guided::position_label(p.core());
            let row = table.rows.iter().find(|r| r.0 == label).unwrap();
            // The visit the crash ended is read to the sound's end.
            let whole = v.to_s.map(|to| to - v.measure_from_s);
            assert!(
                whole.map_or(row.1 > 5.0 && row.1 < 20.0, |s| (row.1 - s).abs() < 0.1),
                "{name}: {label} read over {} s of {v:?}",
                row.1
            );
        }
    }
}

/// A cycled run with no watch picked, ended and waiting for where to keep
/// it: a crash then opens it as it ended, and so does one after a save
/// that failed (Felix 80 on #3570).
#[test]
fn a_crash_after_a_cycled_run_ended_opens_it_as_it_ended() {
    let mut b = bench("cycle-crash-ended", &[]);
    b.timings(5.0, 20.0);
    b.app.new_take(NewTake::PowerReserve, false);
    b.app.watches_view.watch_open = None;
    b.app.bench.test.reserve_positions = RunDownPositions::CycleSix;
    b.app.start_reserve_asked(true);
    b.until(T0, "the run began", |a| a.reserve_running());
    let second = |a: &TimegrapherApp| {
        a.reserve_visits()
            .is_some_and(|v| v.len() == 2 && a.heard_s() > v[1].measure_from_s + 5.0)
    };
    assert!(hear_until(&mut b, 120, T0, second), "DU, then in DD");
    b.app.stop_listening();
    assert_eq!(
        b.app.bench.test.test_keep,
        Some(super::super::TestKeep::PowerReserve)
    );
    let ended = |a: &TimegrapherApp| {
        let t = a.bench.test.reserve.as_ref().expect("the run");
        let r = t.results.as_ref().expect("its results");
        (r.ending, r.position.clone(), r.run_s, r.cycle.clone())
    };
    let results = ended(&b.app);
    assert_eq!((results.0, results.1.as_str()), (Ending::ByHand, "DU DD"));
    let kept = b.app.bench.session.recorder.as_ref().unwrap().dir();
    let kept = kept.to_path_buf();
    let app = opened_after_a_crash(&kept, &b.base.join("waiting"));
    assert_eq!(ended(&app), results);
    // A save that fails leaves them there too.
    let no_folder = b.base.join("a file");
    std::fs::write(&no_folder, "").unwrap();
    b.app.save_into(&no_folder);
    b.app.wait_for_save();
    let said = b.app.message.as_ref().map(|m| m.0.clone());
    assert!(said.unwrap().starts_with("Saving the recording failed"));
    let app = opened_after_a_crash(&kept, &b.base.join("save failed"));
    assert_eq!(ended(&app), results);
    // One that fails only as it copies has taken them away by then.
    std::fs::remove_file(kept.join(core_reserve::FILE)).unwrap();
    let failed = "the disk is full".to_string();
    b.app.save_failed(Streamed::No, &no_folder, failed);
    let app = opened_after_a_crash(&kept, &b.base.join("copy failed"));
    assert_eq!(ended(&app), results);
}

/// A crash long into a visit loses less than the last minute of the run:
/// the hours read so far and the time from the wind are kept with it, as
/// they are written each minute and not only at a turn (Vernon 412 on
/// #3570).
#[test]
fn a_crash_long_into_a_visit_keeps_the_run_to_the_last_minute() {
    let mut b = bench("cycle-crash-long", &[six_for(12.0)]);
    b.timings(5.0, 150.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 100, 0, T0);
    assert_eq!(b.app.reserve_visits().unwrap().len(), 1, "still in DU");
    b.app.wait_for_so_far();
    b.app.wait_for_save();
    let running = b.app.bench.test.reserve.as_ref().unwrap();
    let (hours, wind_s) = (running.so_far.clone(), running.wind_s);
    assert!(!hours.is_empty() && wind_s > 0.0, "{hours:?} {wind_s}");
    let kept = b.app.bench.session.recorder.as_ref().unwrap().dir();
    let app = opened_after_a_crash(kept, &b.base.join("crashed"));
    let t = app.bench.test.reserve.as_ref().unwrap();
    let r = t.results.as_ref().expect("its results");
    assert!((60.0..101.0).contains(&r.run_s), "{}", r.run_s);
    assert_eq!(r.hours, hours);
    assert!(!r.hours_left_out(), "read over whole rounds");
    assert_eq!(r.wind_s, wind_s);
}

/// A crash while the stand turns the watch: the visit it was leaving ends
/// where the turn began, and no position is named after it (#3483).
#[test]
fn a_crash_during_a_cycles_turn_ends_the_visit_it_left() {
    let mut b = bench("cycle-crash-turning", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CB, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    assert_eq!(b.turns().len(), 2, "turning to DD");
    let take = take_as_live(&mut b.app);
    let app = opened_after_a_crash(&take, &b.base.join("crashed"));
    let [v] = app.reserve_visits().expect("a cycled run") else {
        panic!("Dial Up alone: {:?}", app.reserve_visits());
    };
    let to = v.to_s.expect("the visit left ends");
    assert!((20.0..23.0).contains(&(to - v.measure_from_s)), "{v:?}");
    assert!(to < app.latest_s() - 5.0, "nothing named over the turn");
    release.store(true, Ordering::Relaxed);
}

/// The Positions Test pane's This Take over a Cycle step: each position
/// the stand turned the watch to has its own measured seconds, none all in
/// the first, while it runs, stopped, opened again and read for Compare
/// With; the position the stand holds is the one worked on.
#[test]
fn a_cycle_steps_this_take_gives_each_position_its_own_row() {
    let mut b = bench("cycle-this-take", &[run_down_only()]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    let fourth = |a: &TimegrapherApp| a.reserve_visits().is_some_and(|v| v.len() == 4);
    let there = hear_until(&mut b, 120, T0, fourth);
    assert!(there, "DU, DD, CD, then settling in CL");
    let visits = b.app.reserve_visits().unwrap().to_vec();
    // Each whole visit's measured seconds, from its record.
    let whole: Vec<(Position, f64)> = visits[..3]
        .iter()
        .map(|v| {
            let p = Position::from_name(&v.position).unwrap();
            (p, v.to_s.unwrap() - v.measure_from_s)
        })
        .collect();
    let check = |t: &guided::FreeTable, when: &str| {
        for (p, s) in &whole {
            let label = guided::position_label(p.core());
            let row = t.rows.iter().find(|r| r.0 == label).unwrap();
            assert!(
                (row.1 - s).abs() < 0.1,
                "{when}: {label} {} of {s} s",
                row.1
            );
            assert!(
                matches!(row.2, guided::FreeCell::Read(..)),
                "{when}: {label} is read"
            );
        }
    };
    let ctx = egui::Context::default();
    let live = table_read(&b.app, &ctx);
    check(&live, "live");
    // Crown Left settles now, counted from the stand's arrival there.
    let held = Position::from_name(&visits[3].position).unwrap();
    let left = visits[3].measure_from_s - b.app.heard_s();
    assert!(left > 0.0, "settling, {left}");
    let marks = b.app.free_marks(&live);
    assert_eq!(marks.settling, Some((held.core(), left)));
    b.app.note_worked_on(&ctx, None);
    assert_eq!(crate::position_lanes::now(&ctx), Some(held.core()));

    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    let stopped = b.app.free_table(&ctx).unwrap();
    check(&stopped, "stopped");
    let label = guided::position_label(held.core());
    let cell = &stopped.rows.iter().find(|r| r.0 == label).unwrap().2;
    assert!(
        matches!(cell, guided::FreeCell::EndedInSettle(..)),
        "stopped while Crown Left settled: {cell:?}"
    );

    let (mut opened, dir) = opened_again(&b);
    let shown = opened.free_table(&ctx).unwrap();
    check(&shown, "opened");

    // Compare With reads the take's rows as its own table shows them.
    opened.read_compare_take(dir.clone());
    let began = std::time::Instant::now();
    while opened.bench.test.compare_take.is_some() && began.elapsed().as_secs() < 120 {
        opened.poll_compare_take();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let full = opened.bench.test.guided_earlier.as_ref();
    let rows = &full
        .unwrap_or_else(|| panic!("{:?}", opened.message))
        .positions;
    for (p, _) in &whole {
        assert!(
            rows.iter().any(|r| r.position == p.code()),
            "compared: {} in {:?}",
            p.code(),
            rows.iter().map(|r| &r.position).collect::<Vec<_>>()
        );
    }

    // Results that can't be read stop the comparison: its rows would be
    // the first position's alone (Vernon 411 on #3467).
    std::fs::write(dir.join(core_reserve::FILE), "{").unwrap();
    opened.read_compare_take(dir);
    while opened.bench.test.compare_take.is_some() && began.elapsed().as_secs() < 240 {
        opened.poll_compare_take();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(opened.bench.test.guided_earlier.is_none(), "no rows");
    let said = opened.message.as_ref().map(|m| m.0.as_str()).unwrap_or("");
    let why = "This take's Power Reserve results can't be read: ";
    assert!(said.contains(why), "{said}");
}

/// The Positions Test pane's This Take, once read in the background.
fn table_read(app: &TimegrapherApp, ctx: &egui::Context) -> guided::FreeTable {
    let began = std::time::Instant::now();
    loop {
        let t = app.free_table(ctx);
        if let Some(t) = t.filter(|_| app.bench.results.free_job.borrow().is_none()) {
            return t;
        }
        assert!(began.elapsed().as_secs() < 60, "never read");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The plan's first step's take opened again in a new window, and its
/// folder.
fn opened_again(b: &Bench) -> (TimegrapherApp, PathBuf) {
    let take = b.run().steps[0].take.clone().unwrap();
    let dir = b.watch_dir.join(library::TAKES).join(take);
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.start_batch(&dir);
    let began = std::time::Instant::now();
    while opened.bench.recording.batch.is_some() && began.elapsed().as_secs() < 120 {
        opened.poll();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    (opened, dir)
}

/// Vernon 405 on #3467: what the E-STOP holds of a Cycle step adds
/// nothing to the row the stand holds, while held, stopped still held, and
/// opened again.
#[test]
fn a_cycle_steps_row_stands_still_while_the_e_stop_holds_it() {
    let mut b = bench("cycle-held-row", &[run_down_only()]);
    b.timings(5.0, 60.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 25, 0, T0);
    e_stop_at(&mut b, T0 + 25.0);
    let pressed = b.app.bench.test.e_stop_from.expect("held");
    let before = pressed - b.app.reserve_visits().unwrap()[0].measure_from_s;
    assert!(before > 15.0, "{before}");
    hear_run_on(&mut b, 25, 12, 0, T0 + 25.0);
    assert!(b.app.heard_s() > pressed + 10.0, "heard on while held");
    let ctx = egui::Context::default();
    let check = |t: &guided::FreeTable, when: &str| {
        let label = guided::position_label(CorePosition::CH);
        let row = t.rows.iter().find(|r| r.0 == label).unwrap();
        assert!(
            (row.1 - before).abs() < 0.1,
            "{when}: {} of {before} s",
            row.1
        );
    };
    check(&table_read(&b.app, &ctx), "held");
    // Nor does it count a Settle, over more than one Settle's length.
    for k in 0..8 {
        hear_run_on(&mut b, 37 + k, 1, 0, T0 + (37 + k) as f64);
        let t = table_read(&b.app, &ctx);
        check(&t, "still held");
        assert_eq!(b.app.free_marks(&t).settling, None, "{k} s on");
    }
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
    check(&table_read(&b.app, &ctx), "stopped");
    let (opened, _) = opened_again(&b);
    check(&table_read(&opened, &ctx), "opened");
    let kept = opened.reserve_visits().unwrap();
    assert_eq!(kept.last().unwrap().to_s, Some(pressed), "{kept:?}");
}

/// Walter 294 on #3467: pressed while a visit settles, the row the stand
/// holds keeps the Settle the press left, not counting until All Clear.
#[test]
fn a_cycle_steps_row_held_settling_keeps_its_count() {
    let mut b = bench("cycle-held-settling", &[run_down_only()]);
    b.timings(15.0, 60.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 8, 0, T0);
    e_stop_at(&mut b, T0 + 8.0);
    let pressed = b.app.bench.test.e_stop_from.expect("held");
    let left = b.app.reserve_visits().unwrap()[0].measure_from_s - pressed;
    assert!(left > 2.0, "{left}");
    let ctx = egui::Context::default();
    for k in 0..20 {
        hear_run_on(&mut b, 8 + k, 1, 0, T0 + (8 + k) as f64);
        let marks = b.app.free_marks(&table_read(&b.app, &ctx));
        assert_eq!(marks.settling, Some((CorePosition::CH, left)), "{k} s on");
        let masked = timegrapher_core::measure::Wait::Masked.title();
        assert_eq!(b.app.cards_unheard().map(|w| w.0), Some(masked), "{k} s on");
    }
}

/// #3484: each position of a Cycle step settles as a Positions Test's do.
/// After a turn the cards say Settling and give no figure, the strip has
/// its band, and no reading of the take falls in the turn or the Settle;
/// the figures after it are the new position's alone. The same opened.
#[test]
fn each_position_of_a_cycle_step_settles() {
    let mut b = bench("cycle-settles", &[run_down_only()]);
    b.timings(10.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    let second = |a: &TimegrapherApp| a.reserve_visits().is_some_and(|v| v.len() == 2);
    assert!(hear_until(&mut b, 60, T0, second), "turned to DD");
    let heard = b.app.heard_s() as usize;
    hear_run_on(&mut b, heard, 2, 0, T0);
    let visits = b.app.reserve_visits().unwrap().to_vec();
    let (left, settled) = (visits[0].to_s.unwrap(), visits[1].measure_from_s);
    assert!(b.app.heard_s() < settled, "still settling");
    let r = b.app.card_reading();
    let said = b.app.waiting(r.as_ref()).map(|w| w.0);
    assert!(
        said.as_ref().is_some_and(|w| w.starts_with("Settling, ")),
        "{said:?}, {:?}",
        r.and_then(|r| r.rate_s_per_day)
    );
    let band = |a: &TimegrapherApp| {
        let s = a.strip_settles();
        s.iter()
            .any(|s| s.0 <= left && (s.1 - settled).abs() < 1e-6)
    };
    assert!(band(&b.app), "{:?}", b.app.strip_settles());
    hear_run_on(&mut b, heard + 2, 16, 0, T0);
    let none_read = |a: &TimegrapherApp, when: &str| {
        let live = a.bench.recording.live.as_ref().unwrap();
        let read = (live.trend(a.bench.take.average_s).into_iter())
            .filter(|p| p.t > left + 1.0 && p.t < settled)
            .filter(|p| p.rate_s_per_day.is_some() || p.amplitude_deg.is_some())
            .count();
        assert_eq!(read, 0, "{when}: read in the turn or its Settle");
    };
    none_read(&b.app, "live");
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
    let (opened, _) = opened_again(&b);
    assert!(band(&opened), "{:?}", opened.strip_settles());
    none_read(&opened, "opened");
}

/// Walter 299 on #3714: while the stand still turns the watch to Dial Down,
/// the strip says Settling from the turn's start and names no position
/// there, and the cards give no figure.
#[test]
fn a_cycles_turn_under_way_is_settling_from_its_start() {
    let mut b = bench("cycle-turn-band", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CB, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    assert_eq!(b.turns().len(), 2, "turning to DD");
    let from = b.app.cycle_turning().expect("the turn under way");
    let now = b.app.latest_s();
    assert!(now > from + 10.0, "{from}, now {now}");
    let track = b.app.strip_tracks().0;
    assert_eq!(track.len(), 1, "Dial Up alone: {track:?}");
    assert_eq!(track[0].1, from, "to the turn's start: {track:?}");
    let settling = b.app.strip_settles();
    assert!(
        settling.iter().any(|s| s.0 == from && s.1 >= now),
        "from {from}, now {now}: {settling:?}"
    );
    let r = b.app.card_reading();
    let said = b.app.waiting(r.as_ref()).map(|w| w.0);
    assert!(
        said.as_ref().is_some_and(|w| w.starts_with("Settling, ")),
        "{said:?}"
    );
    on_show(&mut b.app);
    assert!(b.app.test_turns_to().is_some(), "the stand on show turns");
    assert_eq!(b.app.cards_unheard().map(|w| w.0), said);
    let t = b.app.free_table(&egui::Context::default()).unwrap();
    assert_eq!(b.app.free_marks(&t).settling, None, "no row's position");
    // A crash now opens with the turn settling still.
    b.app.wait_for_so_far();
    let rec = b.app.bench.session.recorder.as_mut().unwrap();
    rec.flush().unwrap();
    let kept = rec.dir().to_path_buf();
    let crashed = opened_after_a_crash(&kept, &b.base.join("crashed"));
    let settling = crashed.strip_settles();
    assert!(
        settling.iter().any(|s| s.0 == from && s.1 >= from + 5.0),
        "from {from}: {settling:?}"
    );
    release.store(true, Ordering::Relaxed);
    // Stopped during the turn, the figures are those from before it.
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
    assert_eq!(b.app.stopped_in_settle(), Some(from));
    let r = b.app.card_reading().and_then(|r| r.rate_s_per_day);
    assert!(r.is_some(), "Dial Up's own figures");
    assert_eq!(b.app.cards_unheard(), None, "and on the cards");
}

/// #3816: from the turn's start to the end of its Settle the cards say
/// Settling and give no figure, whether the watch is heard meanwhile or not:
/// the newest beat may be from the position before.
#[test]
fn a_cycles_cards_drop_the_old_figures_as_its_turn_begins() {
    for silent in [false, true] {
        let mut b = bench(&format!("cycle-turn-cards-{silent}"), &[run_down_only()]);
        let release = Arc::new(AtomicBool::new(false));
        open_fakes_holding(&b.log, CorePosition::CB, &release);
        b.timings(5.0, 30.0);
        b.app.bench.take.average_s = 10.0;
        b.app.start_plan_at(T0);
        b.until(T0, "the run-down began", |a| a.reserve_running());
        let figures = |a: &TimegrapherApp| {
            let r = a.shown_on_cards()?;
            a.cards_unheard().is_none().then_some(r.amplitude_deg?)
        };
        // Read to the end of what is heard, as listening in real time is.
        let read = |b: &mut Bench| {
            (b.app.bench.recording.live.as_mut().unwrap()).read_as_file_now();
        };
        let turning = |a: &TimegrapherApp| a.heard_s() > 1.0 && a.cycle_turning().is_some();
        assert!(hear_until(&mut b, 60, T0, turning), "Dial Up, then a turn");
        read(&mut b);
        let mut settled = None;
        for k in 0..40 {
            if k == 8 {
                release.store(true, Ordering::Relaxed);
            }
            let visits = b.app.reserve_visits();
            settled = visits.and_then(|v| Some(v.get(1)?.measure_from_s));
            if settled.is_some_and(|s| b.app.heard_s() >= s) {
                break;
            }
            let said = b.app.cards_unheard().map(|w| w.0);
            let settling = said.as_ref().is_some_and(|w| w.starts_with("Settling, "));
            // Failing, the stand still held would never let the bench go.
            release.fetch_or(!settling, Ordering::Relaxed);
            assert!(settling, "silent {silent}, {k} s on: {said:?}");
            assert_eq!(figures(&b.app), None, "silent {silent}, {k} s on");
            let heard = b.app.heard_s().round() as usize;
            hear_run_on(&mut b, heard, !silent as usize, silent as usize, T0);
            read(&mut b);
        }
        assert!(settled.is_some_and(|s| b.app.heard_s() >= s), "{settled:?}");
    }
}

/// Until the stand has turned the watch to the first position and it has
/// settled there, the cards give no figure, the strip names no position
/// and no reading uses those beats (#3720, #3731); so too opened again.
#[test]
fn a_cycles_first_turn_is_settling_too() {
    let mut b = bench("cycle-first-turn", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CH, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down's input opened", |a| a.reserve_running());
    hear_run(&mut b, 15, 0, T0);
    (b.app.bench.recording.live.as_mut().unwrap()).read_as_file_now();
    assert_eq!(b.app.strip_tracks().0, [], "in no position yet");
    let now = b.app.latest_s();
    assert_eq!(b.app.settlings(now), [(0.0, now)]);
    let r = b.app.card_reading();
    let said = b.app.waiting(r.as_ref()).map(|w| w.0);
    assert!(
        said.as_ref().is_some_and(|w| w.starts_with("Settling, ")),
        "{said:?}"
    );
    release.store(true, Ordering::Relaxed);
    let began = |a: &TimegrapherApp| a.reserve_visits().is_some_and(|v| !v.is_empty());
    assert!(hear_until(&mut b, 30, T0, began), "the stand arrived");
    let heard = b.app.heard_s() as usize;
    hear_run_on(&mut b, heard, 18, 0, T0);
    (b.app.bench.recording.live.as_mut().unwrap()).read_as_file_now();
    let settled = b.app.reserve_visits().unwrap()[0].measure_from_s;
    let none_read = |a: &TimegrapherApp, when: &str| {
        assert_eq!(a.settlings(settled), [(0.0, settled)], "{when}");
        let live = a.bench.recording.live.as_ref().unwrap();
        let first = (live.trend(a.bench.take.average_s).into_iter())
            .filter(|p| p.rate_s_per_day.is_some() || p.amplitude_deg.is_some())
            .map(|p| p.t)
            .fold(f64::MAX, f64::min);
        assert!(
            (settled..f64::MAX).contains(&first),
            "{when}: {settled}, {first:e}"
        );
    };
    none_read(&b.app, "live");
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
    let (opened, _) = opened_again(&b);
    none_read(&opened, "opened");
}

/// A plan's test begins with the stand where nobody knows: until its first
/// turn arrives the cards say so, and that stretch is masked (#3749).
#[test]
fn a_plans_test_says_its_position_is_not_known_until_its_first_turn_arrives() {
    let plan = Plan {
        steps: vec![Step::positions_test(Wind::FullWind)],
        ..four_steps()
    };
    let mut b = bench("test-first-turn", &[plan]);
    b.app.stands.lister = |ids| {
        ids.iter()
            .map(crate::app::card_turn::tests::found)
            .collect()
    };
    b.app.list_stands();
    assert!(b.app.stand_lost());
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CH, &release);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    hear_run(&mut b, 8, 0, T0);
    let words = timegrapher_core::measure::Wait::PositionNotKnown.title();
    assert_eq!(b.app.cards_unheard().map(|w| w.0), Some(words));
    let now = b.app.heard_now();
    assert_eq!(b.app.not_known_span(now), now.map(|t| (0.0, t)));
    release.store(true, Ordering::Relaxed);
    b.until(T0, "arrived", |a| a.test_turning().is_none());
    assert_eq!(b.app.not_known_open(), None);
    assert_eq!(b.app.bench.take.masked.len(), 1);
}

/// The run's stand is the station's, as the cards and the Stand pane
/// have it.
fn on_show(app: &mut TimegrapherApp) {
    let motion = Arc::clone(&app.reserve_test_stand().unwrap().motion);
    let id = app.station().stand.clone().unwrap();
    app.stands.motions.insert(id, motion);
}

/// Norm 263 on #3714: while a Cycle's stand asks whether it matches its
/// drawing, the cards and the strip say the position isn't known; after
/// Yes, Settling, the same seconds left out from Start Test throughout.
#[test]
fn a_cycle_whose_stand_asks_first_says_its_position_is_not_known() {
    let mut b = bench("cycle-asks", &[run_down_only()]);
    open_fakes_unconfirmed(&b.log);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down's input opened", |a| a.reserve_running());
    hear_run(&mut b, 15, 0, T0);
    wait_asks(&mut b);
    let said = |a: &TimegrapherApp| a.waiting(a.card_reading().as_ref()).map(|w| w.0);
    let all_left_out = |a: &TimegrapherApp| {
        let now = a.latest_s();
        assert_eq!(a.strip_tracks().0, [], "in no position yet");
        assert_eq!(a.settlings(now), [(0.0, now)]);
        let live = a.bench.recording.live.as_ref().unwrap();
        assert_eq!(live.masked(), [(0.0, f64::MAX)], "the engine's own");
    };
    let words = timegrapher_core::measure::Wait::PositionNotKnown.title();
    assert_eq!(said(&b.app).as_ref(), Some(&words));
    on_show(&mut b.app);
    assert_eq!(b.app.cards_unheard().map(|w| w.0), Some(words));
    let now = b.app.heard_now().unwrap();
    assert_eq!(b.app.not_known_shown(), Some((0.0, now)));
    assert_eq!(b.app.masked_drawn(), [], "words alone, in no file");
    let ctx = crate::app::tests::themed();
    let strip = |a: &mut TimegrapherApp| {
        let out = ctx.run(crate::app::tests::screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.strip_pane(ui));
        });
        let drawn = crate::app::tests::painted_text(&out);
        [
            "Settling",
            timegrapher_core::stand::position_not_known::STRIP,
        ]
        .map(|w| drawn.contains(w))
    };
    assert_eq!(strip(&mut b.app), [false, true], "hatched and named");
    assert!(b.turns().is_empty(), "nothing turned yet");
    all_left_out(&b.app);
    b.app.asking_stand().unwrap().confirm(true);
    assert_eq!(b.app.not_known_shown(), None);
    let settles = said(&b.app).is_some_and(|w| w.starts_with("Settling, "));
    assert!(settles, "{:?}", said(&b.app));
    all_left_out(&b.app);
    assert_eq!(strip(&mut b.app), [true, false]);
    let began = |a: &TimegrapherApp| a.reserve_visits().is_some_and(|v| !v.is_empty());
    hear_on(&mut b, "the stand never arrived", began);
    let settled = b.app.reserve_visits().unwrap()[0].measure_from_s;
    assert_eq!(b.app.settlings(settled), [(0.0, settled)]);
}

/// Norm 263 on #3484: with Average Over longer than a visit, no figure
/// after a turn is of the position before it. The watch gains a minute a
/// day more from the turn on, and each reading there says the new rate.
#[test]
fn a_long_average_reads_no_beat_of_the_visit_before() {
    let mut b = bench("cycle-average", &[run_down_only()]);
    b.timings(5.0, 20.0);
    b.app.bench.take.average_s = 60.0;
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    let second = |a: &TimegrapherApp| a.reserve_visits().is_some_and(|v| v.len() == 2);
    assert!(hear_until(&mut b, 60, T0, second), "turned to DD");
    let visits = b.app.reserve_visits().unwrap().to_vec();
    let (left, settled) = (visits[0].to_s.unwrap(), visits[1].measure_from_s);
    let heard = b.app.heard_s() as usize;
    hear_run_at(&mut b, 60.0, heard, 22, 0, T0);
    assert_eq!(b.app.reserve_visits().unwrap().len(), 2, "still in DD");
    // All the way through the visit, up to where a turn is nearly due.
    let new_rate = |live: &timegrapher_core::live::LiveAnalyzer, when: &str| {
        // Cut, not only masked: the watch verdict looks back through a mask.
        for t in [left, settled] {
            assert!(live.breaks().contains(&t), "{when}: {:?}", live.breaks());
        }
        for s in [12.0, 14.0, 16.0] {
            let r = live.reading_at(settled + s, 60.0).rate_s_per_day;
            assert!(
                r.is_some_and(|r| (r - 60.0).abs() < 10.0),
                "{when}, {s} s in: {r:?}"
            );
        }
    };
    // The figures read as a file catch up with what was heard first.
    (b.app.bench.recording.live.as_mut().unwrap()).read_as_file_now();
    let card = b.app.card_reading().and_then(|r| r.rate_s_per_day);
    assert!(
        card.is_some_and(|r| (r - 60.0).abs() < 10.0),
        "the card: {card:?}"
    );
    new_rate(b.app.bench.recording.live.as_ref().unwrap(), "live");
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
    b.until_within(T0 + 600.0, "the take stopped was read", 120, |a| {
        a.stopped_take().is_some()
    });
    new_rate(&b.app.stopped_take().unwrap().live, "stopped");
    let (mut opened, _) = opened_again(&b);
    new_rate(opened.bench.recording.live.as_ref().unwrap(), "opened");
    // A position moved by hand there works the cuts out afresh.
    opened.positions_moved(opened.bench.take.position);
    new_rate(opened.bench.recording.live.as_ref().unwrap(), "moved");
}

/// Norm 263 on #3484: after a turn that failed the cards settle once, as
/// the watch moved there too, and then read on; opened again, that turn
/// and its Settle are shaded still.
#[test]
fn a_run_whose_stand_failed_reads_on_after_one_settle() {
    let mut b = bench("cycle-lost", &[run_down_only()]);
    open_fakes_failing_at(&b.log, CorePosition::H9);
    b.timings(10.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    let lost = |a: &TimegrapherApp| {
        (a.reserve_visits()).is_some_and(|v| v.len() == 2 && v[1].to_s.is_some())
    };
    assert!(hear_until(&mut b, 100, T0, lost), "the turn to CD failed");
    let heard = b.app.heard_s() as usize;
    hear_run_on(&mut b, heard, 4, 0, T0);
    let r = b.app.card_reading();
    let said = b.app.waiting(r.as_ref()).map(|w| w.0);
    assert!(
        said.as_ref().is_some_and(|w| w.starts_with("Settling, ")),
        "{said:?}"
    );
    let t = b.app.free_table(&egui::Context::default()).unwrap();
    assert_eq!(b.app.free_marks(&t).settling, None, "no row's position");
    hear_run_on(&mut b, heard + 4, 30, 0, T0);
    let r = b.app.card_reading().and_then(|r| r.rate_s_per_day);
    assert!(r.is_some(), "the cards read on");
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
    let r = run_down_results(&b, 0);
    let c = r.cycle.as_ref().unwrap();
    let (from, to) = c.lost_s.expect("the failed turn kept");
    assert_eq!(Some(from), c.visits[1].to_s);
    assert!((10.0..14.0).contains(&(to - from)), "{from} to {to}");
    let (opened, _) = opened_again(&b);
    let settling = opened.strip_settles();
    assert!(
        settling
            .iter()
            .any(|s| s.0 <= from && (s.1 - to).abs() < 1e-6),
        "{settling:?}"
    );
}

/// Vernon 411 on #3467: a later position's Settle just over, its row keeps
/// saying the last second until a table read after it comes, never "Not
/// marked".
#[test]
fn a_cycle_steps_row_says_its_settles_last_second_until_the_next_read() {
    let mut b = bench("cycle-last-second", &[run_down_only()]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    let second = |a: &TimegrapherApp| a.reserve_visits().is_some_and(|v| v.len() == 2);
    assert!(hear_until(&mut b, 60, T0, second), "turned to DD");
    let settled = b.app.reserve_visits().unwrap()[1].measure_from_s;
    assert!(b.app.heard_s() < settled, "settling");
    let shown = table_read(&b.app, &egui::Context::default());
    while b.app.heard_s() <= settled {
        let heard = b.app.heard_s() as usize;
        hear_run_on(&mut b, heard, 1, 0, T0 + heard as f64);
    }
    let marks = b.app.free_marks(&shown);
    assert_eq!(marks.settling, Some((CorePosition::CB, 1.0)));
}

/// A turn under way isn't read as the position it left: that position's
/// seconds end where the turn began.
#[test]
fn a_cycles_turn_under_way_adds_nothing_to_the_position_it_left() {
    let mut b = bench("cycle-turning", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CB, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    assert_eq!(b.turns().len(), 2, "turning to DD");
    let read = b.app.reserve_stretches().unwrap();
    let [(p, from, to)] = read[..] else {
        panic!("Dial Up alone: {read:?}");
    };
    assert_eq!(p, CorePosition::CH);
    assert!((20.0..22.0).contains(&(to - from)), "{from} to {to}");
    release.store(true, Ordering::Relaxed);
}

/// A Cycle kept at Current Position Only has no positions of its own, so
/// Start Plan is greyed saying which step until they are picked (#3705).
#[test]
fn start_plan_waits_for_the_positions_of_a_step_with_none() {
    let mut b = bench("needs-positions", &[at_current()]);
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some("Step 2 needs its positions: choose them in Settings, Test Plans")
    );
    b.app.start_plan_at(T0);
    assert!(b.app.bench.test.plan_run.is_none());
    let mut plan = at_current();
    plan.steps[1].set_positions(RunDownPositions::One("CB".into()));
    b.app
        .card_asked("Kept Before", plan_cards::CardAsk::Changed(plan));
    assert_eq!(b.app.start_plan_why_not(), None);
}

/// The stand failing part way through a run-down: the run goes on where
/// it stopped, turned no more, saying so; the visit it left ends where
/// the turn began, and the record names no position after it.
#[test]
fn a_run_down_whose_stand_fails_part_way_goes_on_unturned() {
    let mut b = bench("part-way", &[run_down_only()]);
    open_fakes_failing_at(&b.log, CorePosition::H9);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 70, 0, T0);
    assert!(b.app.reserve_running(), "the run goes on");
    assert!(b.app.plan_running_at(T0), "and the plan with it");
    assert_eq!(
        b.app.message.as_ref().map(|m| m.0.as_str()),
        Some(
            "The stand stopped turning the watch\nThe stand couldn't turn the watch: the \
             stand's tilt servo is outside its limits. The run goes on with the watch where the \
             stand left it, in no named position."
        )
    );
    // The card keeps the position the stand last held, its hover saying
    // the watch is in no named position now (Hugh 167).
    assert_eq!(b.app.shown_position(), Position::DialDown);
    assert_eq!(
        b.app.position_lock_words(),
        "The stand stopped part way from that position, so the watch is in no named position \
         now: Stop Test to end the run."
    );
    // The strip's track is the visits: DU, then DD up to the turn that
    // failed, and no named position after it (Walter 203).
    let track = b.app.reserve_cycle_track().expect("a cycled run's track");
    let named: Vec<Position> = track.iter().map(|v| v.2).collect();
    assert_eq!(named, [Position::DialUp, Position::DialDown]);
    assert!(track[0].1 <= track[1].0, "no position over the turn");
    assert!(track[1].1 < b.app.latest_s(), "the visit left ends");
    let turned = b.turns().len();
    hear_run(&mut b, 10, 0, T0);
    assert_eq!(b.turns().len(), turned, "turned no more");
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    let r = run_down_results(&b, 0);
    let cycle = r.cycle.expect("the cycle kept");
    assert_eq!(cycle.visits.len(), 2, "DU, DD, then the failed turn to CD");
    assert!(cycle.visits[1].to_s.is_some(), "the visit left ends");
    assert_eq!(r.ending, Ending::ByHand);
    // Stopped by hand, it names no position it stopped in.
    assert_eq!(cycle.stopped_in, None);
    // The card, and the next take, name where the stand last held the
    // watch, not the cycle's first position (Vernon 274).
    assert_eq!(b.app.bench.take.position, Position::DialDown);
    assert_eq!(b.app.shown_position(), Position::DialDown);
}

/// A plan's Full Wind step runs its own positions, whatever the Positions
/// Test pane holds, and its 24 Hours After step those of that full-wind
/// test, changed on the pane or not between them; the pane keeps its own
/// (#3705; Vernon 265 on #3091).
#[test]
fn a_plans_full_wind_step_runs_its_own_positions_and_its_24_h_step_the_same() {
    let mut full_wind_step = Step::positions_test(Wind::FullWind);
    full_wind_step.set_positions(plan::picks::kept(&plan::picks::ORDER));
    let plan = Plan {
        name: "Ten Check".into(),
        steps: vec![full_wind_step, Step::positions_test(Wind::DayAfter)],
    };
    let mut b = bench("ten", &[plan]);
    let pane = RunDownPositions::One("CB".into());
    b.app.bench.test.test_positions = pane.clone();
    b.app.start_plan_at(T0);
    b.until(T0, "the full-wind test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.order(), guided::TEN_ORDER);
    assert!(b.app.bench.test.ten_positions, "the card at 10");
    b.end_test(0, T0 + 600.0);

    // Another pick on the pane before the 24 h step: the step still runs
    // the ten its full-wind test ran.
    assert_eq!(b.app.bench.test.test_positions, pane);
    b.app.bench.test.test_positions = RunDownPositions::CycleSix;
    let first = b.run().steps[0].take.clone().unwrap();
    let mut full = full_wind(T0);
    full.positions = guided::TEN_ORDER
        .iter()
        .map(|p| guided::KeptRow {
            position: p.code().into(),
            ..full.positions[0].clone()
        })
        .collect();
    std::fs::write(
        b.watch_dir
            .join(library::TAKES)
            .join(first)
            .join(guided::RESULTS_FILE),
        full.to_json(),
    )
    .unwrap();
    b.app.plan_tick_at(T0 + 24.0 * H);
    b.until(T0 + 24.0 * H, "the 24 h test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert!(test.full.is_some(), "set against the run's full wind");
    assert_eq!(test.order(), guided::TEN_ORDER);
}

/// A plan's step runs its own positions, with a whole-sphere test picked
/// on the Positions Test pane too (#3064).
#[test]
fn a_plans_step_runs_its_own_positions_with_a_sphere_picked() {
    let mut step = Step::positions_test(Wind::FullWind);
    step.set_positions(plan::picks::kept(&plan::picks::ORDER));
    let plan = Plan {
        name: "Ten Check".into(),
        steps: vec![step],
    };
    let mut b = bench("ten-sphere", &[plan]);
    b.app.bench.test.test_sphere = Some(timegrapher_core::sphere::SphereSize::P26);
    assert!(b.app.next_sphere().is_some(), "the pane's next test");
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.order(), guided::TEN_ORDER);
    assert_eq!(test.sphere_size(), None);
}

/// Peter's run: a Cycle through Dial Down and 4:30 Down for 36 h. The
/// run's file holds those two, and the stand turns the watch to them in
/// turn and to no other (#3705).
#[test]
fn a_cycle_of_two_positions_turns_the_watch_to_those_two_alone() {
    let two = [CorePosition::CB, CorePosition::H10h30];
    let until = plan::Until::ForH { h: 36.0 };
    let plan = Plan {
        name: "Two Down".into(),
        steps: vec![Step::cycle(plan::picks::kept(&two), until).timed(5.0, 20.0)],
    };
    let mut b = bench("two-down", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 100, 0, T0);
    let turns = b.turns();
    assert!(turns.len() >= 3, "{turns:?}");
    let round = two.map(|p| format!("turn {}", p.code()));
    for (i, t) in turns.iter().enumerate() {
        assert_eq!(*t, round[i % 2], "{turns:?}");
    }
    let file = std::fs::read_dir(b.watch_dir.join(store::RUNS))
        .unwrap()
        .flatten()
        .next()
        .expect("the run's file");
    let run: plan::Run =
        serde_json::from_str(&std::fs::read_to_string(file.path()).unwrap()).unwrap();
    assert_eq!(run.positions(0), two);
    let kept = RunDownPositions::Chosen(vec!["CB".into(), "10H30".into()]);
    assert_eq!(run.plan.steps[0].own_positions(), Some(&kept));
}

/// A plan's Full Wind step with positions of its own, as a My List put
/// into it before #3705 may be in, runs them in their order, the card at
/// the first and on ten for its 45° stop, and its 24 h step runs the same
/// (#3062, step A1c).
#[test]
fn a_plans_full_wind_step_keeps_its_order_and_its_24_h_step_the_same() {
    use timegrapher_core::stop::Stop;
    let order = [Position::CrownUp, Position::Up7h30, Position::DialUp];
    let stops: Vec<Stop> = order.iter().map(|p| p.core().into()).collect();
    let mut full_wind_step = Step::positions_test(Wind::FullWind);
    full_wind_step.set_positions(plan::picks::kept(&order.map(|p| p.core())));
    let plan = Plan {
        name: "Mine".into(),
        steps: vec![full_wind_step, Step::positions_test(Wind::DayAfter)],
    };
    let mut b = bench("mine", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the full-wind test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.order(), order);
    assert_eq!(b.app.bench.take.position, Position::CrownUp);
    assert!(b.app.bench.test.ten_positions, "the card at 10");
    b.end_test(0, T0 + 600.0);

    let first = b.run().steps[0].take.clone().unwrap();
    let mut full = full_wind(T0);
    full.positions = order
        .iter()
        .map(|p| guided::KeptRow {
            position: p.code().into(),
            ..full.positions[0].clone()
        })
        .collect();
    full.stops = stops;
    std::fs::write(
        b.watch_dir
            .join(library::TAKES)
            .join(first)
            .join(guided::RESULTS_FILE),
        full.to_json(),
    )
    .unwrap();
    b.app.plan_tick_at(T0 + 24.0 * H);
    b.until(T0 + 24.0 * H, "the 24 h test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert!(test.full.is_some(), "set against the run's full wind");
    assert_eq!(test.order(), order);
}

/// The Takes list's copy of a run keeps up with the bench: after a step
/// ends, and after Stop Plan, it reads as the run does (Vernon 273 on
/// #3113).
#[test]
fn the_takes_list_keeps_up_with_the_run() {
    let mut b = bench("listed", &[four_steps()]);
    let listed = |b: &Bench| {
        let lib = b.app.library.as_ref().unwrap().as_ref().unwrap();
        let runs = &lib.find("W").unwrap().plan_runs;
        assert_eq!(runs.len(), 1, "one run listed");
        runs[0].clone()
    };
    b.app.start_plan_at(T0);
    b.end_test(0, T0 + 600.0);
    assert_eq!(&listed(&b), b.run());
    assert_eq!(
        plan::words::group_tags(&listed(&b), false, T0 + 700.0),
        "1 of 4 steps done"
    );
    b.until(T0 + 700.0, "step 2 began", |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[1]
            .began
            .is_some()
    });
    assert_eq!(&listed(&b), b.run());
    b.app.stop_plan_at(T0 + 800.0);
    b.until(T0 + 800.0, "the stop noted", |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    assert_eq!(&listed(&b), b.run());
    assert!(
        plan::words::group_tags(&listed(&b), false, T0 + 900.0).starts_with("Stopped"),
        "{}",
        plan::words::group_tags(&listed(&b), false, T0 + 900.0)
    );
}

/// A step that ends with the next one waiting (24 Hours After) is counted
/// in the Takes list at once: the rescan at a step's end, not only at the
/// next one's start (Vernon 273 on #3113).
#[test]
fn the_takes_list_counts_a_step_while_the_next_one_waits() {
    let plan = Plan {
        name: "Wind and Wait".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let mut b = bench("waits", &[plan]);
    b.app.start_plan_at(T0);
    b.end_test(0, T0 + 600.0);
    assert_eq!(b.run().steps[1].began, None, "step 2 waits");
    let lib = b.app.library.as_ref().unwrap().as_ref().unwrap();
    let listed = &lib.find("W").unwrap().plan_runs[0];
    assert_eq!(listed, b.run());
    assert_eq!(
        plan::words::group_tags(listed, false, T0 + 700.0),
        "1 of 2 steps done"
    );
}

/// A copy of the app that only reads the library (another copy holds its
/// lock) can't start a plan: Start Plan says the library's reason, and no
/// run file is written (#3162).
#[test]
fn a_copy_that_only_reads_the_library_starts_no_plan() {
    let mut b = bench("read-only", &[four_steps()]);
    let why = "Another copy of the app has the Watches folder open".to_string();
    match &mut b.app.library {
        Ok(Some(l)) => l.read_only = Some(why.clone()),
        _ => panic!("no library"),
    }
    assert_eq!(b.app.start_plan_why_not(), Some(why.clone()));
    // First of Start Plan's reasons: said even with no stand.
    let stand = b.app.station_mut().stand.take();
    assert_eq!(b.app.start_plan_why_not(), Some(why));
    b.app.station_mut().stand = stand;
    b.app.start_plan_at(T0);
    assert!(b.app.bench.test.plan_run.is_none());
    let runs = b.watch_dir.join(store::RUNS);
    let written = std::fs::read_dir(&runs).map_or(0, |d| d.count());
    assert_eq!(written, 0, "nothing in {}", runs.display());
}

/// A plan of a Cycle through the six for `h` hours, then a Positions Test.
fn six_for(h: f64) -> Plan {
    Plan {
        name: "Six For".into(),
        steps: vec![
            Step::cycle(RunDownPositions::CycleSix, plan::Until::ForH { h }),
            Step::positions_test(Wind::FullWind),
        ],
    }
}

/// A Cycle through the six for 1 h runs as the Power Reserve Test and
/// ends when its hour is up: its take kept, and the next step starts
/// (Vernon 356 on #3281, ask 8a).
#[test]
fn a_cycle_for_an_hour_ends_at_the_hour_and_the_next_step_starts() {
    let mut b = bench("six-hour", &[six_for(1.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 70, 0, T0);
    assert!(b.app.reserve_running(), "still running before the hour");
    b.until_within(T0 + H, "the cycle kept its take", 120, |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
            .take
            .is_some()
    });
    assert!(!b.run().steps[0].watch_stopped);
    // Its plan ended it, not a hand (#3318).
    assert_eq!(run_down_results(&b, 0).ending, Ending::PlanEnded);
    b.until(T0 + H, "the Positions Test began", |a| a.guided_running());
    assert_eq!(b.app.plan_step(), Some(1));
}

/// The test a press on Start begins holds its tucked pane out; the next
/// one, which the plan goes on to by itself, leaves its pane tucked and
/// the one held out where it is (#4802).
#[test]
fn a_plans_next_step_brings_no_tucked_pane_out() {
    use tucked::Edge::Right;
    let mut b = bench("tucked", &[six_for(1.0)]);
    b.app.tuck(Pane::PositionsTest, Right);
    b.app.tuck(Pane::PowerReserve, Right);
    let out = |b: &Bench, p| b.app.bench.panes_view.tucks.out_from(p).is_some();
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    assert!(out(&b, Pane::PowerReserve));
    hear_run(&mut b, 70, 0, T0);
    b.until_within(T0 + H, "the Positions Test began", 120, |a| {
        a.guided_running()
    });
    assert!(out(&b, Pane::PowerReserve));
    assert!(!out(&b, Pane::PositionsTest));
    assert!(b.app.bench.panes_view.shows(Pane::PositionsTest));
}

/// Stop Plan during a Cycle keeps its run counted from the plan's wind,
/// as its title counted it up to the stop (Walter 251 on #3291).
#[test]
fn a_cycle_stopped_with_its_plan_keeps_its_wind() {
    let mut b = bench("six-stop-plan", &[six_for(12.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    let held = b.app.bench.test.reserve.as_ref().unwrap().wind_s;
    assert!(held > 0.0, "the wind known once a beat is heard: {held}");
    b.app.stop_plan_at(T0 + 60.0);
    b.until_within(T0 + 60.0, "the cycle kept its take", 120, |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
            .take
            .is_some()
    });
    let r = run_down_results(&b, 0);
    assert_eq!(r.ending, Ending::ByHand);
    assert_eq!(r.wind_s, held);
    assert_eq!(r.reserve_s(), r.wind_s + r.run_s);
}

/// The watch stopping in a Cycle until its 12 h are up ends the plan: the
/// row says when, to the last beat, and the next step never starts
/// (Vernon 356, ask 8b; Walter 250 on #3281). Main only (Norm 263 on #3215).
#[test]
fn a_watch_stopping_in_a_cycle_for_hours_ends_the_plan_at_its_last_beat_on_main() {
    let mut b = bench("six-stops", &[six_for(12.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    // Heard until 3 h after the wind, then silent.
    let from = T0 + 3.0 * H - 70.0;
    hear_run(&mut b, 70, 700, from);
    let end = from + 770.0;
    b.until_within(end, "the cycle kept its take", 120, |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
            .take
            .is_some()
    });
    assert!(!b.app.plan_running_at(end), "the plan is done");
    let run = b.run();
    assert!(run.steps[0].watch_stopped);
    let row = |i| plan::words::row_state(plan::row_state(run, i, end).unwrap());
    assert_eq!(row(0), "Stopped at 3.0 h, before its 12 h were up");
    assert_eq!(row(1), "Never starts: the plan ends when the watch stops");
}

/// A Cycle of Dial Up until it stops runs as the Power Reserve Test
/// through Dial Up alone, the stand turning the watch there first
/// (Vernon 356, ask 8c).
#[test]
fn a_cycle_of_one_position_until_it_stops_turns_the_watch_there_first() {
    let plan = Plan {
        name: "DU Down".into(),
        steps: vec![Step::cycle(
            RunDownPositions::One("DU".into()),
            plan::Until::Stops,
        )],
    };
    let mut b = bench("du-down", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    wait("the stand never turned", || {
        b.app.reserve_follow();
        b.app.poll();
        b.app.plan_tick_at(T0);
        !b.turns().is_empty()
    });
    assert_eq!(b.turns(), [turn(Position::DialUp)]);
    assert_eq!(b.run().positions(0), [CorePosition::CH]);
    assert!(b.app.reserve_running());
    assert!(!b.app.guided_running(), "not a hold");
}

/// A step runs with its own Settle and Each Position, never the app's;
/// the app's are put back when it ends, and are what the settings keep
/// meanwhile (#3272, Hugh 199's spec).
#[test]
fn a_step_runs_with_its_own_settle_and_each_position() {
    let plan = Plan {
        name: "Own Times".into(),
        steps: vec![Step::positions_test(Wind::FullWind).timed(5.0, 20.0)],
    };
    let mut b = bench("own-times", &[plan]);
    b.app.set_positions_times(30.0, 90.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    let read = |a: &TimegrapherApp| (a.bench.session.settle_len(), a.bench.test.guided_measure_s);
    assert_eq!(read(&b.app), (5.0, 20.0));
    assert_eq!(b.app.plan_timings(), (30.0, 90.0));
    let kept = b.app.settings();
    let kept = (kept.positions_settle_s, kept.positions_measure_s);
    assert_eq!(kept, (30.0, 90.0), "saved during the step");
    b.end_test(0, T0 + 600.0);
    assert_eq!(read(&b.app), (30.0, 90.0));
    assert_eq!(b.app.plan_timings(), (30.0, 90.0));
    // Stop Plan mid-step puts the app's back too (Vernon 357).
    let mut b = bench("own-times-stopped", &[b.run().plan.clone()]);
    b.app.set_positions_times(30.0, 90.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    assert_eq!(read(&b.app), (5.0, 20.0));
    b.app.stop_plan_at(T0 + 60.0);
    b.until_within(T0 + 60.0, "the plan stopped", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    assert_eq!(read(&b.app), (30.0, 90.0));
}

/// A Cycle until it has fallen, with no visit to its position within 2 h
/// of the wind before it, greys Start Plan with its card's words (Hugh
/// 199 on #3272).
#[test]
fn start_plan_is_greyed_for_a_fall_with_no_full_wind_visit() {
    let plan = Plan {
        name: "Late Fall".into(),
        steps: vec![
            Step::cycle(
                RunDownPositions::One("CL".into()),
                plan::Until::ForH { h: 30.0 },
            ),
            Step::cycle(
                RunDownPositions::One("DU".into()),
                plan::Until::FallenBy { deg: 70.0 },
            ),
        ],
    };
    let b = bench("late-fall", &[plan]);
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some("Needs a visit in DU within 2 h of the wind: add a step before it that visits DU.")
    );
}

/// The watch heard (21,600 bph, 280°) a second at a time for up to
/// `secs` seconds from `now`, the plan ticking a second later each
/// second, until `done` holds; whether it did.
pub(in crate::app) fn hear_until(
    b: &mut Bench,
    secs: usize,
    now: f64,
    done: impl Fn(&TimegrapherApp) -> bool,
) -> bool {
    hear_until_at(b, 280.0, secs, now, done)
}

/// [`hear_until`] with the watch at `deg` of amplitude.
fn hear_until_at(
    b: &mut Bench,
    deg: f64,
    secs: usize,
    now: f64,
    done: impl Fn(&TimegrapherApp) -> bool,
) -> bool {
    let tx = b.input.clone().expect("the cycle's input");
    let cfg = SynthConfig {
        duration_s: secs as f64,
        bph: 21_600,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| deg, |_| 0.0).samples;
    // The blocks' clock carries on from what the take has heard.
    let from_s = b.app.heard_s().round() as u64;
    for (k, chunk) in ticks.chunks(48_000).enumerate() {
        if done(&b.app) {
            return true;
        }
        let at = b.clock + std::time::Duration::from_secs(from_s + k as u64);
        if tx
            .send(Event::Audio(timegrapher_core::capture::Block {
                samples: chunk.to_vec(),
                at,
            }))
            .is_err()
        {
            break;
        }
        let to = b.app.heard_s() + 0.9;
        for _ in 0..500 {
            b.app.poll_for(std::time::Duration::from_millis(50));
            if b.app.heard_s() >= to {
                break;
            }
        }
        b.app.bench.recording.audio_at = Some(Instant::now());
        b.app.e_stop_if_pressed();
        b.app.reserve_follow();
        b.app.plan_tick_at(now + k as f64);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    done(&b.app)
}

/// A Cycle until the verticals average a line ends on its own visits,
/// read from its run's beats: once Crown Left's last three are at or
/// under it, the next step starts; above it, it keeps cycling (#3272).
/// Main only (Norm 263 on #3215).
#[test]
fn a_cycle_ends_when_its_visits_meet_its_until_on_main() {
    let plan = |deg: f64| Plan {
        name: format!("Under {deg}"),
        steps: vec![
            Step::cycle(
                RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]),
                plan::Until::VerticalsAtOrUnder { deg },
            )
            .timed(5.0, 20.0),
            Step::positions_test(Wind::FullWind),
        ],
    };
    let step_kept = |a: &TimegrapherApp| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
            .take
            .is_some()
    };
    // Heard at 280°: a line of 300° is met.
    let mut b = bench("under-300", &[plan(300.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    let reads = |a: &TimegrapherApp| a.bench.test.plan_run.as_ref().unwrap().reads.len();
    let ended = hear_until(&mut b, 300, T0, |a| !a.reserve_running());
    assert!(ended, "the cycle never ended on its visits");
    b.until_within(T0 + 400.0, "the cycle kept its take", 120, step_kept);
    assert!(
        reads(&b.app) >= 3,
        "its visits are kept for the steps after"
    );
    assert!(!b.run().steps[0].watch_stopped);
    b.until(T0 + 400.0, "the next step began", |a| a.guided_running());
    // A line of 200° is not: still cycling after the same time.
    let mut b = bench("under-200", &[plan(200.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    assert!(!hear_until(&mut b, 220, T0, |a| !a.reserve_running()));
    assert_eq!(b.app.plan_step(), Some(0));
}

/// A Cycle until Continue keeps cycling, its note on the pane and the
/// status bar with Continue, until Continue is pressed: then it ends, its
/// take kept, and the plan goes on (#3272: "I want until continue to stay
/// in").
#[test]
fn a_cycle_until_continue_waits_for_continue() {
    let mut cycle = Step::cycle(RunDownPositions::One("CH".into()), plan::Until::Continue);
    if let Step::Cycle { note, .. } = &mut cycle {
        *note = "Rewind it fully".into();
    }
    let plan = Plan {
        name: "Rewind".into(),
        steps: vec![cycle, Step::positions_test(Wind::FullWind)],
    };
    let mut b = bench("continue", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    assert!(!hear_until(&mut b, 60, T0, |a| !a.reserve_running()));
    assert_eq!(
        b.app.plan_waits(),
        Some(("Step 1 waits: Rewind it fully".to_string(), true))
    );
    assert!(
        b.app
            .status_words()
            .ends_with("Step 1 waits: Rewind it fully"),
        "{}",
        b.app.status_words()
    );
    b.app.plan_continue();
    b.until_within(T0 + 60.0, "the cycle kept its take", 120, |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
            .take
            .is_some()
    });
    assert!(!b.run().steps[0].watch_stopped);
    b.until(T0 + 60.0, "the next step began", |a| a.guided_running());
    assert_eq!(b.app.plan_waits(), None);

    // Stopped while it waits: no waiting words and no Continue (Walter 251).
    let mut b = bench("continue-stopped", &[b.run().plan.clone()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    assert!(!hear_until(&mut b, 20, T0, |a| !a.reserve_running()));
    assert!(b.app.plan_waits().is_some());
    b.app.stop_plan_at(T0 + 20.0);
    b.until_within(T0 + 20.0, "the plan stopped", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    assert_eq!(b.app.plan_waits(), None);
    assert!(
        !b.app.status_words().contains("waits"),
        "{}",
        b.app.status_words()
    );
}

/// The watch heard a second at a time for up to `secs` seconds from
/// `now`, at 300° while a Positions Test runs and 250° otherwise, each
/// step's input opened as it asks, the plan ticking a second later each
/// second, until `done` holds; whether it did.
fn hear_steps(
    b: &mut Bench,
    secs: usize,
    now: f64,
    done: impl Fn(&TimegrapherApp) -> bool,
) -> bool {
    let cfg = SynthConfig {
        duration_s: secs as f64,
        bph: 21_600,
        ..Default::default()
    };
    let full = generate(&cfg, |_| 300.0, |_| 0.0).samples;
    hear_steps_tested(b, &full, secs, now, done)
}

/// [`hear_steps`] hearing `tested` in a test.
fn hear_steps_tested(
    b: &mut Bench,
    tested: &[f32],
    secs: usize,
    now: f64,
    done: impl Fn(&TimegrapherApp) -> bool,
) -> bool {
    let cfg = SynthConfig {
        duration_s: secs as f64,
        bph: 21_600,
        ..Default::default()
    };
    let fallen = generate(&cfg, |_| 250.0, |_| 0.0).samples;
    let ctx = egui::Context::default();
    for k in 0..secs {
        if done(&b.app) {
            return true;
        }
        CLOCK.with(|c| c.set(Some(now + k as f64)));
        if b.app.opening_input() {
            b.opened += 1;
            let (capture, tx) = quiet_input(&b.base.join(format!("input-{}", b.opened)));
            b.app.opened_with(capture);
            b.input = Some(tx);
        }
        let testing = b.app.guided_running();
        if !testing && !b.app.reserve_running() {
            // Between steps: the take is kept and the next opened.
            b.until_within(now + k as f64, "the next step", 120, |a| {
                a.guided_running() || a.reserve_running() || done(a)
            });
            continue;
        }
        let audio = if testing { tested } else { &fallen };
        if let (Some(tx), Some(chunk)) = (b.input.clone(), audio.chunks(48_000).nth(k)) {
            let at = b.clock + std::time::Duration::from_secs(k as u64);
            let sent = tx.send(Event::Audio(timegrapher_core::capture::Block {
                samples: chunk.to_vec(),
                at,
            }));
            if sent.is_ok() {
                let to = b.app.heard_s() + 0.9;
                for _ in 0..500 {
                    b.app.poll_for(std::time::Duration::from_millis(50));
                    if b.app.heard_s() >= to {
                        break;
                    }
                }
            }
        }
        b.app.poll();
        b.app.bench.recording.audio_at = Some(Instant::now());
        if testing {
            b.app.guided_tick(&ctx);
        }
        b.app.reserve_follow();
        b.app.plan_tick_at(now + k as f64);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    done(&b.app)
}

/// A Cycle until fallen reads its fall from the Positions Test before it
/// (Norm 246): heard at 300° in the test and 250° after, its reference is
/// the mean of the test's Dial Up and its own first two visits, all
/// within 2 h of the wind (about 267°), so a fall of 15° is met once its
/// latest visits are read and a fall of 30° is not. Without the test's
/// reads its own first visits would be the reference, and no fall would
/// be met.
#[test]
fn a_cycle_until_fallen_reads_its_fall_from_the_positions_test_before_it() {
    let plan = |deg: f64| Plan {
        name: format!("Fallen {deg}"),
        steps: vec![
            Step::positions_test(Wind::FullWind).timed(2.0, 10.0),
            Step::cycle(
                RunDownPositions::One("CH".into()),
                plan::Until::FallenBy { deg },
            )
            .timed(2.0, 10.0),
            Step::positions_test(Wind::FullWind),
        ],
    };
    let cycling = |a: &TimegrapherApp| a.plan_step() == Some(1) && a.reserve_running();
    let mut b = bench("fallen-15", &[plan(15.0)]);
    b.app.start_plan_at(T0);
    b.run_held_for(2.0, 10.0);
    b.until(T0, "the test began", |a| a.guided_running());
    let began = hear_steps(&mut b, 400, T0, cycling);
    assert!(
        began,
        "the cycle never began: step {:?}, guided {}, reserve {}, {:?}, {:?}",
        b.app.plan_step(),
        b.app.guided_running(),
        b.app.reserve_running(),
        b.app.message,
        b.run()
            .steps
            .iter()
            .map(|s| (s.began.clone(), s.ended.clone()))
            .collect::<Vec<_>>()
    );
    let tested = b.app.bench.test.plan_run.as_ref().unwrap().reads.clone();
    assert!(
        tested
            .iter()
            .any(|r| r.step == 0 && r.position == CorePosition::CH),
        "the Positions Test's Dial Up kept: {tested:?}"
    );
    let ended = hear_steps(&mut b, 200, T0 + 400.0, |a| a.plan_step() == Some(2));
    assert!(
        ended,
        "a fall of 15° never met: {:?} {:?} {:?}",
        b.app.plan_waits(),
        b.app.plan_reads(T0 + 600.0),
        b.app.plan_step()
    );

    let mut b = bench("fallen-30", &[plan(30.0)]);
    b.app.start_plan_at(T0);
    b.run_held_for(2.0, 10.0);
    b.until(T0, "the test began", |a| a.guided_running());
    let began = hear_steps(&mut b, 400, T0, cycling);
    assert!(
        began,
        "the cycle never began: step {:?}, guided {}, reserve {}, {:?}, {:?}",
        b.app.plan_step(),
        b.app.guided_running(),
        b.app.reserve_running(),
        b.app.message,
        b.run()
            .steps
            .iter()
            .map(|s| (s.began.clone(), s.ended.clone()))
            .collect::<Vec<_>>()
    );
    assert!(!hear_steps(&mut b, 120, T0 + 400.0, |a| a.plan_step() == Some(2)));
    assert!(cycling(&b.app), "still cycling short of 30°");
}

/// A mask added after a Cycle's visits were read has them read again
/// (Vernon 357): the rule decides on the figures read over the masked
/// take, as the chart does.
#[test]
fn a_mask_added_after_a_visit_is_read_has_it_read_again() {
    let plan = Plan {
        name: "Under 100".into(),
        steps: vec![Step::cycle(
            RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]),
            plan::Until::VerticalsAtOrUnder { deg: 100.0 },
        )
        .timed(5.0, 20.0)],
    };
    let mut b = bench("mask-read", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    assert!(!hear_until(&mut b, 60, T0, |a| !a.reserve_running()));
    let read = b.app.plan_reads(T0 + 60.0);
    assert!(!read.is_empty(), "a closed visit read");
    assert!(read.iter().all(|r| r.amplitude_deg.is_some()), "{read:?}");
    let end = b.app.heard_s();
    b.app.mask(0.0, end);
    let again = b.app.plan_reads(T0 + 60.0);
    assert_eq!(again.len(), read.len());
    assert!(
        again.iter().all(|r| r.amplitude_deg.is_none()),
        "read again over the mask: {again:?}"
    );
}

/// A step after a Cycle is decided on the run's reads (Vernon 357, Norm
/// 242): a Cycle until the verticals average 190°, heard at 140°, ends,
/// and the Dynamic Poise after it is skipped where it was due, never run,
/// since the verticals average under 150°.
#[test]
fn a_poise_after_a_cycle_under_150_is_skipped() {
    let plan = Plan {
        name: "Tired".into(),
        steps: vec![
            Step::cycle(
                RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]),
                plan::Until::VerticalsAtOrUnder { deg: 190.0 },
            )
            .timed(5.0, 20.0),
            Step::dynamic_poise(),
        ],
    };
    let mut b = bench("poise-skipped", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    let ended = hear_until_at(&mut b, 140.0, 300, T0, |a| !a.reserve_running());
    assert!(ended, "the cycle never ended at 140°");
    b.until_within(T0 + 300.0, "the poise step decided", 120, |a| {
        let r = &a.bench.test.plan_run.as_ref().unwrap().run;
        r.steps[1].began.is_some()
    });
    let step = &b.run().steps[1];
    assert!(step.skipped_deg.is_some(), "skipped: {step:?}");
    assert!(step.skipped_deg.unwrap() < 150.0, "{step:?}");
    assert_eq!(step.began, step.ended, "skipped where it was due");
    assert!(!b.app.guided_running(), "the poise never ran");
}

/// While a run-down reads, its takes can't be moved or deleted, nor the
/// Watches folder holding them moved (Felix 66 on #3295): the Cycle's
/// take and the folder, to check they are let go once it is read.
fn run_down_holds(b: &mut Bench) -> (PathBuf, PathBuf) {
    let held = b
        .watch_dir
        .join(library::TAKES)
        .join(b.run().steps[0].take.clone().unwrap());
    assert_eq!(
        b.app.take_busy(&held, false).as_deref(),
        Some(super::run_down_view::RUN_DOWN_READING)
    );
    // It ends by itself: a move asked for meanwhile waits for it (#3311).
    assert!(b.app.take_refusal(&held, false).is_some_and(|r| r.ends));
    let root = b.app.library_root().unwrap();
    assert_eq!(
        b.app.move_wait(&root),
        Some(super::library_folder::RUN_DOWN_READING_INSIDE)
    );
    (held, root)
}

/// The run-down read, waited for a frame at a time, up to 10 min: it took
/// over 2 min in a debug build with every core busy (Felix 80 on #3496).
fn run_down_waited(app: &mut TimegrapherApp) {
    for _ in 0..6000 {
        app.run_down_follow();
        if app.run_down_read().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the run-down not read: {:?}", app.message);
}

/// The run-down read: its caption counts the two Cycles and gives the
/// run's time as the power reserve words it, from the last Cycle's own
/// results, never "0 s", and the Isochronism pane says the same (Hugh 199,
/// Norm 250 on #3295).
fn run_down_caption_said(b: &mut Bench) {
    run_down_waited(&mut b.app);
    let expected = timegrapher_core::plan::run_down::caption(
        "Down",
        2,
        timegrapher_core::plan::run_down::run_s(
            b.run(),
            1,
            Some(run_down_results(b, 1).reserve_s()),
        ),
    );
    assert_eq!(b.app.run_down_read().unwrap().read.caption, expected);
    assert!(!expected.ends_with(" 0 s from the wind"), "{expected}");
    assert_eq!(b.app.run_down_caption(), Some(expected.as_str()));
    assert_eq!(b.app.run_down_iso_lines().unwrap().first(), Some(&expected));
}

/// Whether `pane` is in view.
fn in_view(b: &Bench, pane: Pane) -> bool {
    crate::app::pane_visible(&b.app.bench.panes_view.panes.tiles, pane)
}

/// A run of two Cycles, the first until Continue an hour in, ended in the
/// second by Stop Plan, on the bench it ran on.
fn two_cycles_run(tag: &str) -> Bench {
    let cycle = |until| Step::cycle(RunDownPositions::One("CH".into()), until).timed(2.0, 10.0);
    let plan = Plan {
        name: "Down".into(),
        steps: vec![cycle(plan::Until::Continue), cycle(plan::Until::Stops)],
    };
    let mut b = bench(tag, &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the first cycle began", |a| a.reserve_running());
    hear_run(&mut b, 30, 0, T0);
    b.app.plan_continue();
    b.until_within(T0 + H, "the second cycle began", 120, |a| {
        a.plan_step() == Some(1) && a.reserve_running()
    });
    assert!(!b.app.run_down_offered(), "not while the plan runs");
    hear_run(&mut b, 30, 0, T0 + H);
    b.app.stop_plan_at(T0 + H + 30.0);
    b.until_within(T0 + H + 30.0, "the cycle kept its take", 120, |a| {
        let r = &a.bench.test.plan_run.as_ref().unwrap().run;
        r.stopped.is_some() && r.steps[1].take.is_some()
    });
    b
}

/// Open Run-Down (#3272 step 3, Hugh 199, #3437): once a run of two
/// Cycles has ended (here by Stop Plan), its row offers the button, and
/// their takes are read as one run-down: core's caption, their hours each
/// placed after the wind, and one joined isochronism.
/// Opened from Watches in a new launch, it is the same. Main only (Norm 263 on #3215).
#[test]
fn an_ended_run_opens_its_takes_as_one_run_down_on_main() {
    let mut b = two_cycles_run("run-down-view");
    assert!(b.app.run_down_offered(), "an ended run of two Cycles");
    for pane in [Pane::PowerReserve, Pane::Isochronism] {
        crate::app::set_pane_visible(&mut b.app.bench.panes_view.panes.tiles, pane, false);
    }
    opens_once_its_results_are_written(&mut b);
    opens_by_its_button(&mut b);
    // It says it reads (Hugh 199 on #3295), its takes held meanwhile.
    assert!(
        matches!(
            &b.app.bench.test.run_down,
            Some(super::run_down_view::RunDownView::Reading(r))
                if r.line == timegrapher_core::plan::run_down::reading("Down")
        ),
        "the reading line"
    );
    assert!(b.app.repaint_every().is_some(), "drawn once it is read");
    // Its tab is clear beside it: no take, and no test's results.
    assert!(b.app.bench.recording.live.is_none() && b.app.take_held().is_none());
    assert!(b.app.bench.test.reserve.is_none());
    let (held, root) = run_down_holds(&mut b);
    // Its toolbar names no positions to run in (Hugh 199 on #3295).
    assert!(!b.app.reserve_positions_shown());
    // The press brings the Power Reserve pane into view on the next frame
    // (Walter 256 on #3295), and the plot asked for once it is read.
    b.app.run_down_follow();
    assert!(in_view(&b, Pane::PowerReserve));
    run_down_caption_said(&mut b);
    assert!(in_view(&b, Pane::Isochronism));
    let shown = b.app.run_down_read().unwrap();
    let hours = &shown.read.hours;
    let steps: std::collections::BTreeSet<usize> = hours.iter().map(|h| h.step).collect();
    assert!(steps.into_iter().eq([0, 1]), "both Cycles' hours");
    for h in hours {
        let began_h = b.run().wind_h_at(b.run().began_unix(h.step).unwrap());
        assert!(h.from_h >= began_h - 0.1, "{} vs {began_h}", h.from_h);
    }
    let iso = b.app.iso_positions_shown().expect("the joined isochronism");
    let names: Vec<&str> = iso.iter().map(|p| p.position.as_str()).collect();
    let cycled = CorePosition::parse("CH").unwrap().common();
    assert_eq!(names, [cycled]);
    assert!(
        iso.iter().all(|p| p.walk.is_none()),
        "no walk over joined takes"
    );
    let id = b.run().id().to_string();
    let by_button = run_down_figures(&b.app);
    // Read, it holds them no more.
    assert_eq!(b.app.take_busy(&held, false), None);
    assert_eq!(b.app.move_wait(&root), None);
    // Asked for again, its tab shows, and it is read again.
    let tab = b.app.shown_at;
    b.app.show_bench(0);
    b.app.open_run_down();
    assert_eq!((b.app.shown_at, b.app.run_down_reading()), (tab, true));
    run_down_waited(&mut b.app);
    // One of its takes opens beside it, and the panes there show that
    // take's own results (Vernon 363 on #3295), the positions line back.
    b.app
        .take_action(Some(watches::TakeAction::Open(held.clone())));
    assert!(b.app.bench_at(tab).test.run_down.is_some());
    assert!(b.app.run_down_read().is_none());
    assert!(b.app.reserve_positions_shown());
    let own = b
        .app
        .bench
        .test
        .reserve
        .as_ref()
        .and_then(|t| t.results.as_ref());
    assert_eq!(own, Some(&run_down_results(&b, 0)));
    b.app.stop();
    b.app.show_bench(tab);
    let why = b.app.no_run_table();
    b.app.new_session();
    assert!(b.app.bench.test.run_down.is_none());
    says_it_has_no_table(why, &b.app);
    opens_the_same_from_watches(&mut b, &by_button);
    a_run_open_shows_marks_saved_since(&mut b, &held, &id);
}

/// Copy and Save as CSV say `why` they are greyed with a run-down on show,
/// and with it gone that no run has ended (#3871).
fn says_it_has_no_table(why: &str, a: &TimegrapherApp) {
    assert!(why.starts_with("It works on one take at a time"), "{why}");
    assert_eq!(a.no_run_table(), "No run ended yet");
}

/// The run-down on show: its caption, hours and curves.
fn run_down_figures(a: &TimegrapherApp) -> String {
    let r = &a.run_down_read().unwrap().read;
    format!("{} {:?} {:?}", r.caption, r.hours, r.by_position)
}

/// Masks saved in one of the run's takes since it was read show once the
/// run is opened again, in the tab it has (Vernon 425 on #4704).
fn a_run_open_shows_marks_saved_since(b: &mut Bench, take: &Path, id: &str) {
    let (before, tab) = (run_down_figures(&b.app), b.app.shown_at);
    let id = id.to_string();
    b.app
        .take_action(Some(watches::TakeAction::Open(take.to_path_buf())));
    b.until_within(T0 + H + 30.0, "the take read", 120, |a| {
        a.bench.recording.batch.is_none()
    });
    b.app.set_masked(vec![(4.0, 20.0)]);
    b.app.save_marks();
    let tabs = b.app.bench_count();
    b.app.watches_view.view = View::Watches;
    b.app.take_action(Some(watches::TakeAction::OpenRun {
        run: id,
        pick: None,
    }));
    assert_eq!((b.app.bench_count(), b.app.shown_at), (tabs, tab));
    assert_eq!(b.app.watches_view.view, View::Bench);
    let status = format!("Run-down of {} · Opening", b.app.tab_name(tab));
    assert_eq!(b.app.status_words(), status);
    run_down_waited(&mut b.app);
    assert_ne!(run_down_figures(&b.app), before, "still as before the mask");
}

/// The run opened from its row in Watches, in an app that never ran it,
/// gives what Open Run-Down gave where it ran (`by_button`); the row is
/// picked and its takes show (#3437). The station is left as it is (#4685).
fn opens_the_same_from_watches(b: &mut Bench, by_button: &str) {
    let id = b.run().id().to_string();
    let fresh = TimegrapherApp::with_devices(Vec::new(), None);
    drop(std::mem::replace(&mut b.app, fresh));
    b.input = None;
    b.app.use_library(Some(b.base.join("Timegrapher Data")));
    let watch = b.app.library.as_ref().unwrap().as_ref().unwrap();
    let watch = watch.find("W").unwrap().watch.id.clone();
    // Its page only looked at, the Bench's own pick another (#3489).
    (b.app.watches_view).look_at(watches_view::Picked::watch(watch.clone()));
    b.app.watches_view.view = View::Watches;
    assert_ne!(b.app.watches_view.watch_open, Some(watch.clone()));
    assert!(b.app.bench.test.plan_run.is_none());
    let file = store::run_path(&b.watch_dir, &id).unwrap();
    // A click on the row picks it and shows its takes; the next lets both go.
    for pick in [Some(file.clone()), None] {
        b.app.take_action(Some(watches::TakeAction::ShowPlan {
            run: id.clone(),
            pick: pick.clone(),
        }));
        assert_eq!(b.app.bench.keeping.take_picked, pick);
        assert_eq!(b.app.watches_view.plans_open.contains(&id), pick.is_some());
    }
    // Masks not saved, a test set up: the station keeps them, unasked.
    b.app.bench.take.opened_masks = Some(Vec::new());
    b.app.bench.take.masked = vec![(1.0, 2.0)];
    b.app.bench.test.test_ready = Some(NewTake::PowerReserve);
    b.app.take_action(Some(watches::TakeAction::OpenRun {
        run: id.clone(),
        pick: Some(file.clone()),
    }));
    assert_eq!((b.app.confirm.clone(), b.app.shown_at), (None, 1));
    assert!(b.app.bench.take_only && b.app.run_down_reading());
    let station = b.app.bench_at(0);
    assert_eq!(station.take.masked, [(1.0, 2.0)]);
    assert_eq!(station.test.test_ready, Some(NewTake::PowerReserve));
    assert_eq!(b.app.watches_view.view, View::Bench);
    assert_eq!(b.app.bench.keeping.take_picked, Some(file));
    assert!(b.app.watches_view.plans_open.contains(&id));
    assert_eq!(b.app.bench.take.watch, "W", "the run's watch on its tab");
    assert_eq!(b.app.watches_view.watch_open, Some(watch), "and picked");
    run_down_waited(&mut b.app);
    assert_eq!(run_down_figures(&b.app), by_button);
    let name = b.app.tab_name(1);
    let status = format!("Run-down of {name} · Opened");
    assert_eq!(b.app.status_words(), status, "never New Take");
}

/// The last Cycle's results refused by the disk are written before the run
/// opens, never let go with the Bench; still refused, nothing opens and
/// the status bar says so (Hugh 213 on #3437).
fn opens_once_its_results_are_written(b: &mut Bench) {
    let name = b.run().steps[1].take.clone().unwrap();
    let take = b.watch_dir.join(library::TAKES).join(name);
    let results = take.join(core_reserve::FILE);
    std::fs::remove_file(&results).unwrap();
    let wait = |a: &mut TimegrapherApp, dir: PathBuf| {
        let t = a.bench.test.reserve.as_mut().expect("the Cycle's results");
        t.unwritten = Some((dir, Instant::now()));
    };
    wait(&mut b.app, b.base.join("no such folder"));
    b.app.open_run_down();
    assert!(b.app.bench.test.run_down.is_none());
    assert!(b.app.bench.test.reserve.is_some(), "still there to write");
    let said = b.app.message.clone().unwrap().0;
    assert_eq!(
        crate::app::readouts::error_short(&said),
        "The run can't be opened yet\u{2026}",
        "whole in the status bar"
    );
    // Opened on another tab, those waiting on this one are written too.
    wait(&mut b.app, take);
    let run = b.run().clone();
    let (dir, at) = (b.watch_dir.clone(), b.app.shown_at);
    let other = b.app.add_station_on(None);
    b.app.show_station(other);
    assert_ne!(b.app.shown_at, at);
    b.app.open_run(dir, run);
    assert!(results.is_file(), "written first");
    b.app.bench.test.run_down = None;
    b.app.take_tab_settled();
    b.app.show_bench(at);
}

/// Open Run-Down pressed on the Test Plan pane while the station listens:
/// the run opens in a tab of its own, and the station goes on (#4685).
fn opens_by_its_button(b: &mut Bench) {
    let ctx = egui::Context::default();
    crate::app::theme::install(&ctx);
    let press = |a: &mut TimegrapherApp| {
        let mut at = egui::Pos2::ZERO;
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for step in 0..4 {
            let events = match step {
                0 => vec![],
                1 => vec![egui::Event::PointerMoved(at)],
                _ => vec![button(at, step == 2)],
            };
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| a.dock_ui(ui));
            });
            at = (out.shapes.iter())
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Open Run-Down" => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("the button");
        }
    };
    let (capture, _tx) = quiet_input(&b.base.join("busy"));
    b.app.bench.recording.capture = Some(capture);
    let at = b.app.shown_at;
    b.app.show_pane(Pane::TestPlan, true);
    let panes = |a: &TimegrapherApp, i: usize| {
        let tiles = &a.bench_at(i).panes_view.panes.tiles;
        Pane::ALL.map(|p| pane_visible(tiles, p))
    };
    let before = panes(&b.app, at);
    // Twice: the second press shows the tab that has the run.
    for _ in 0..2 {
        b.app.show_bench(at);
        press(&mut b.app);
        assert!(b.app.bench.take_only && b.app.run_down_reading());
        assert!(b.app.bench_at(at).running(), "it stopped");
        let tab = b.app.shown_at;
        assert_eq!(panes(&b.app, at), before, "the station's panes");
        assert_eq!(panes(&b.app, tab), before, "laid out as the station's");
    }
    b.app.with_bench(at, |a| a.bench.recording.capture = None);
}

/// The plan's row as the Test Plan pane words it at `now`.
fn row_words(b: &Bench, now: f64) -> Option<String> {
    b.app.running_rows_at(now).unwrap().rows[0].state.clone()
}

/// One Cycle for an hour, in Crown Left.
fn an_hour_held() -> Plan {
    Plan {
        name: "Hold".into(),
        steps: vec![Step::hold("CL", Some(H))],
    }
}

/// The E-STOP pressed at `at`, Unix seconds, and the frame's start that
/// opens the held span.
fn e_stop_at(b: &mut Bench, at: f64) {
    CLOCK.with(|c| c.set(Some(at)));
    b.app.e_stop();
    b.app.e_stop_if_pressed();
}

/// All Clear pressed at `at`: when the settle after it is over.
fn all_clear_at(b: &mut Bench, at: f64) -> f64 {
    CLOCK.with(|c| c.set(Some(at)));
    b.app.all_clear();
    at + b.app.bench.session.settle_len()
}

fn step_kept(a: &TimegrapherApp) -> bool {
    a.bench.test.plan_run.as_ref().unwrap().run.steps[0]
        .take
        .is_some()
}

/// Norm 245's test 1 on #3285, in the app: a Hold for an hour that the
/// E-STOP held 5 min gets that time and the settle after All Clear back.
/// Its time left is the same just before the press and after the settle.
#[test]
fn a_hold_the_e_stop_held_gets_its_time_back() {
    let mut b = bench("e-stop-hold", &[an_hour_held()]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening in CL", |a| a.running());
    b.hear_a_second();
    let pressed = T0 + 0.25 * H;
    let before = row_words(&b, pressed);
    assert!(
        before.as_deref().is_some_and(|w| w.contains(" of ")),
        "{before:?}"
    );
    e_stop_at(&mut b, pressed);
    assert!(b.run().holding(), "noted in the run");
    b.app.plan_tick_at(T0 + 2.0 * H);
    assert!(b.app.running(), "held, its time doesn't run out");
    let settled = all_clear_at(&mut b, pressed + 300.0);
    assert!(!b.run().holding());
    assert_eq!(row_words(&b, settled), before);
    let end = T0 + H + (settled - pressed);
    b.app.plan_tick_at(end - 1.0);
    assert!(b.app.running(), "still owed");
    b.until(end, "the hold ended", step_kept);
}

/// Norm 245's test 8 on #3285: two stations held, the plan's unticked.
/// The other resumes; the plan's time left stays as it was until its
/// stand is resumed, hours later, and then runs on from there.
#[test]
fn a_plan_on_an_unticked_stand_waits_until_it_is_resumed() {
    let mut b = bench("e-stop-unticked", &[an_hour_held()]);
    b.app.stations.push(crate::settings::Station::named(2));
    b.app.stations[1].stand =
        Some(serde_json::from_str(r#"{"controller":{"sim":2},"bus_ids":[1,2]}"#).unwrap());
    b.app.start_plan_at(T0);
    b.until(T0, "listening in CL", |a| a.running());
    b.hear_a_second();
    let pressed = T0 + 0.25 * H;
    let before = row_words(&b, pressed);
    assert!(
        before.as_deref().is_some_and(|w| w.contains(" of ")),
        "{before:?}"
    );
    e_stop_at(&mut b, pressed);
    let rows = |a: &TimegrapherApp| (a.e_stop_holds(0), a.e_stop_holds(1));
    assert_eq!(rows(&b.app), (true, true));
    b.app.e_stop.as_mut().unwrap().rows[0].tick = false;
    all_clear_at(&mut b, pressed + 300.0);
    assert_eq!(rows(&b.app), (true, false), "the other resumed");
    assert!(b.run().holding(), "the plan's stand still held");
    let resumed = T0 + 3.0 * H;
    assert_eq!(row_words(&b, resumed), before, "frozen");
    b.app.plan_tick_at(resumed);
    assert!(b.app.running(), "its time doesn't run out while held");
    b.app.e_stop.as_mut().unwrap().rows[0].tick = true;
    let settled = all_clear_at(&mut b, resumed);
    assert_eq!(rows(&b.app), (false, false));
    assert_eq!(row_words(&b, settled), before);
    let end = T0 + H + (settled - pressed);
    b.app.plan_tick_at(end - 1.0);
    assert!(b.app.running(), "still owed");
    b.until(end, "the hold ended", step_kept);
}

/// Set Up… pressed at `at` on the plan's station while it listens
/// (#3348): the stand is lent, Set Up opens, and the frame's start opens
/// the held span.
fn set_up_at(b: &mut Bench, at: f64) -> egui::Context {
    CLOCK.with(|c| c.set(Some(at)));
    crate::app::set_up_hold::tests::connected(&mut b.app);
    let ctx = egui::Context::default();
    b.app.set_up_stand(&ctx, 0);
    let began = std::time::Instant::now();
    while b.app.stands.setup.is_none() {
        assert!(began.elapsed() < WAIT, "Set Up never opened");
        b.app.set_up_hold_follow(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    b.app.e_stop_if_pressed();
    ctx
}

/// Set Up closed at `at`: once the stand has turned back, when the settle
/// after it is over.
fn set_up_closed_at(b: &mut Bench, ctx: &egui::Context, at: f64) -> f64 {
    CLOCK.with(|c| c.set(Some(at)));
    b.app.stands.setup = None;
    let began = std::time::Instant::now();
    while b.app.stands.hold.is_some() {
        assert!(began.elapsed() < WAIT, "never turned back");
        b.app.set_up_hold_follow(ctx);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    at + b.app.bench.session.settle_len()
}

/// Norm 258's test 3 on #3348: a Hold for an hour that Set Up held 5 min
/// with the stand's set-up unchanged gets that time and the settle after
/// back, as for the E-STOP (Norm 245's test 1). Changed, the step measures
/// its whole hour again from that settle.
#[test]
fn a_hold_set_up_held_gets_its_time_back_or_all_of_it_when_changed() {
    use crate::app::set_up_hold::tests::set_up_kept;
    for changed in [false, true] {
        let tag = format!("set-up-hold-{changed}");
        let mut b = bench(&tag, &[an_hour_held()]);
        b.app.start_plan_at(T0);
        b.until(T0, "listening in CL", |a| a.running());
        b.hear_a_second();
        let pressed = T0 + 0.25 * H;
        let before = row_words(&b, pressed);
        let ctx = set_up_at(&mut b, pressed);
        assert!(b.run().holding(), "noted in the run");
        assert!(b.app.e_stop.is_none(), "no E-STOP chip");
        b.app.plan_tick_at(T0 + 2.0 * H);
        assert!(b.app.running(), "held, its time doesn't run out");
        if changed {
            set_up_kept(&b.app);
        }
        let settled = set_up_closed_at(&mut b, &ctx, pressed + 300.0);
        assert!(!b.run().holding());
        let end = match changed {
            false => {
                assert_eq!(row_words(&b, settled), before);
                T0 + H + (settled - pressed)
            }
            true => settled + H,
        };
        b.app.plan_tick_at(end - 1.0);
        assert!(b.app.running(), "still owed");
        b.until(end, "the hold ended", step_kept);
    }
}

/// Vernon 388 on #3351: Set Up that changed the stand masks a timed Hold
/// back to where its step began, in the take's seconds: `now` heard less
/// the time since the step began, not where Set Up was clicked.
#[test]
fn a_changed_set_up_masks_a_timed_hold_back_to_where_its_step_began() {
    let mut b = bench("set-up-hold-mask", &[an_hour_held()]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening in CL", |a| a.running());
    let i = b.app.plan_step().expect("a step");
    let began = b.run().steps[i].began.clone().expect("begun");
    let began = timegrapher_core::full_wind::unix_of_utc(&began).unwrap();
    let pressed = T0 + 0.25 * H;
    let _ctx = set_up_at(&mut b, pressed);
    let closed = pressed + 300.0;
    CLOCK.with(|c| c.set(Some(closed)));
    let heard = 4000.0;
    let from = b.app.plan_hold_whole(heard).expect("held part way");
    assert!(
        (from - (heard - (closed - began))).abs() < 1e-6,
        "{from}: the step began {} s before the close",
        closed - began
    );
}

/// Norm 258's test 5 on #3348: the watch stops while Set Up holds the
/// stand. The run-down ends at the stop heard, and the plan ends. Main only (Norm 263 on #3215).
#[test]
fn a_run_down_ends_when_the_watch_stops_during_set_up_on_main() {
    let mut b = bench("set-up-run-down", &[run_down_only()]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    let _ctx = set_up_at(&mut b, T0 + 40.0);
    let turns = b.turns().len();
    hear_run(&mut b, 1, 700, T0 + 40.0);
    b.until_within(T0 + 800.0, "the run-down kept its take", 120, step_kept);
    let step = &b.run().steps[0];
    assert!(step.watch_stopped);
    let unix = |s: &Option<String>| {
        timegrapher_core::full_wind::unix_of_utc(s.as_deref().unwrap()).unwrap()
    };
    let waited = unix(&step.ended) - unix(&step.last_beat);
    assert!(
        (waited - core_reserve::STOP_AFTER_S).abs() < 5.0,
        "the last beat {waited} s before the end"
    );
    assert!(!b.app.plan_running_at(T0 + 800.0), "the plan ended");
    assert_eq!(b.turns().len(), turns, "no turn during Set Up");
}

/// Norm 245's test 3 on #3285: the watch stops while the stand is held.
/// The run-down ends at the stop heard, the plan ends, and the stand
/// stays held, turned no more. Main only (Norm 263 on #3215).
#[test]
fn a_run_down_ends_when_the_watch_stops_while_held_on_main() {
    let mut b = bench("e-stop-run-down", &[run_down_only()]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    e_stop_at(&mut b, T0 + 40.0);
    let turns = b.turns().len();
    hear_run(&mut b, 1, 700, T0 + 40.0);
    b.until_within(T0 + 800.0, "the run-down kept its take", 120, step_kept);
    let step = &b.run().steps[0];
    assert!(step.watch_stopped);
    let unix = |s: &Option<String>| {
        timegrapher_core::full_wind::unix_of_utc(s.as_deref().unwrap()).unwrap()
    };
    let waited = unix(&step.ended) - unix(&step.last_beat);
    assert!(
        (waited - core_reserve::STOP_AFTER_S).abs() < 5.0,
        "the last beat {waited} s before the end"
    );
    assert!(!b.app.plan_running_at(T0 + 800.0), "the plan ended");
    assert!(b.app.e_stop_holds(0), "the stand stays held");
    assert_eq!(b.turns().len(), turns, "no turn while held");
}

/// Norm 245's test 5 on #3285: a Cycle until the verticals are at or
/// under 300°, heard at 320°. A drop to 280° heard only while the stand
/// is held doesn't end it; the same drop heard after All Clear's settle
/// does. Main only (Norm 263 on #3215).
#[test]
fn a_drop_heard_while_held_meets_no_until_on_main() {
    let plan = Plan {
        name: "Under 300".into(),
        steps: vec![Step::cycle(
            RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]),
            plan::Until::VerticalsAtOrUnder { deg: 300.0 },
        )
        .timed(5.0, 20.0)],
    };
    let mut b = bench("e-stop-until", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    let ended = |a: &TimegrapherApp| !a.reserve_running();
    assert!(!hear_until_at(&mut b, 320.0, 60, T0, ended));
    e_stop_at(&mut b, T0 + 60.0);
    assert!(!hear_until_at(&mut b, 280.0, 300, T0 + 60.0, ended));
    assert_eq!(b.app.plan_step(), Some(0), "still cycling");
    all_clear_at(&mut b, T0 + 360.0);
    assert!(
        hear_until_at(&mut b, 280.0, 300, T0 + 360.0, ended),
        "never ended after All Clear"
    );
}

/// Walter 269 on #3324: Start Plan pressed while the E-STOP holds the
/// stand. The run opens held: its first step begins only at All Clear,
/// so it gets its whole time.
#[test]
fn a_plan_started_while_held_begins_at_all_clear() {
    let mut b = bench("e-stop-start", &[an_hour_held()]);
    e_stop_at(&mut b, T0);
    b.app.start_plan_at(T0);
    assert!(b.run().holding(), "opened held");
    b.app.plan_tick_at(T0 + 600.0);
    assert_eq!(b.run().steps[0].began, None, "nothing begins while held");
    assert!(b.turns().is_empty(), "nothing turned");
    let rows = b.app.running_rows_at(T0 + 600.0).unwrap().rows;
    assert_eq!(rows[0].state.as_deref(), Some("After All Clear"));
    let cleared = T0 + 900.0;
    all_clear_at(&mut b, cleared);
    b.until(cleared, "listening in CL", |a| a.running());
    assert_eq!(b.run().began_unix(0), Some(cleared));
    assert_eq!(
        plan::row_state(b.run(), 0, cleared),
        Some(plan::RowState::Now {
            elapsed_s: 0.0,
            length_s: Some(H)
        }),
        "its whole time left"
    );
    b.app.plan_tick_at(cleared + H - 1.0);
    b.hear_a_second();
    assert!(b.app.running(), "its whole hour");
    b.until(cleared + H, "the hold ended", step_kept);
}

/// #3854: the E-STOP stops a plan's turn part way, then Stop Plan, and
/// Start Plan with the stand still held: the card names no position, as
/// All Clear says, until All Clear has the stand turn on.
#[test]
fn a_plan_started_over_a_stand_held_part_way_names_no_position() {
    let plan = Plan {
        steps: vec![Step::positions_test(Wind::FullWind)],
        ..four_steps()
    };
    let mut b = bench("e-stop-part-way", &[plan]);
    b.app.stands.lister = |ids| {
        ids.iter()
            .map(crate::app::card_turn::tests::found)
            .collect()
    };
    b.app.list_stands();
    let id = b.app.station().stand.clone().unwrap();
    b.app.stand_motion(&id).set_lost(false);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_cut_short(&b.log, CorePosition::CH, &release);
    b.app.start_plan_at(T0);
    b.until(T0, "the stand turns", |a| {
        a.guided_running() && a.test_turning().is_some()
    });
    while b.turns().is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // A first turn under way names where it goes, held by nothing.
    b.app.stand_motion(&id).set_lost(true);
    assert_eq!(b.app.known_position_name(), "Dial Up");
    b.app.stand_motion(&id).set_lost(false);
    e_stop_at(&mut b, T0);
    assert_eq!(b.app.known_position_name(), "Not known");
    b.app.stop_plan_at(T0);
    release.store(true, Ordering::Relaxed);
    b.until(T0, "stopped, its stand let go", |a| {
        !a.plan_running() && a.bench.test.stand.is_none() && a.bench.keeping.saving.is_none()
    });
    b.input = None;
    b.app.new_take(NewTake::TestPlan, false);
    b.app.follow_not_known();
    assert_eq!(b.app.known_position_name(), "Not known");
    open_fakes(&b.log);
    b.app.start_plan_at(T0);
    b.app.follow_not_known();
    assert!(b.run().holding(), "opened held");
    assert_eq!(b.app.known_position_name(), "Not known");
    all_clear_at(&mut b, T0);
    b.until(T0, "arrived", |a| {
        a.guided_running() && a.bench.test.stand.is_some() && a.test_turning().is_none()
    });
    b.app.follow_not_known();
    assert_eq!(b.app.known_position_name(), "Dial Up");
}

/// The E-STOP on a stand nobody knows the position of, a kept take opened:
/// the card still names the take's position, which is its history.
#[test]
fn a_stand_held_where_nobody_knows_leaves_an_opened_take_its_position() {
    let steps = vec![
        Step::positions_test(Wind::FullWind),
        Step::positions_test(Wind::DayAfter),
    ];
    let name = "Opened held".into();
    let mut b = bench("opened-held", &[Plan { name, steps }]);
    b.app.stands.lister = |ids| {
        ids.iter()
            .map(crate::app::card_turn::tests::found)
            .collect()
    };
    b.app.list_stands();
    b.app.start_plan_at(T0);
    b.until(T0, "listening", |a| a.guided_running() && a.running());
    hear_run(&mut b, 4, 0, T0);
    b.end_test(0, T0 + 60.0);
    let take = b.run().steps[0].take.clone().expect("a take kept");
    let kept = b.watch_dir.join(library::TAKES).join(take);
    b.app.open_recording(&kept, false);
    // Read whole as it opens, which takes long on a busy machine.
    b.until_within(T0 + 60.0, "opened", 60, |a| a.opened_position());
    let id = b.app.station().stand.clone().unwrap();
    b.app.stand_motion(&id).set_lost(true);
    e_stop_at(&mut b, T0 + 60.0);
    b.app.follow_not_known();
    assert_eq!((b.app.held_here(), b.app.stand_lost()), (true, true));
    assert_eq!(b.app.known_position_name(), "Dial Up");
}

#[path = "reserve_lost_tests.rs"]
mod reserve_lost_tests;
#[path = "reserve_rounds_tests.rs"]
mod reserve_rounds_tests;

/// From a plan's start to its end, between its steps too, the plan sets the
/// position and no other test is set up: while a Cycle holds one position
/// the Position card is greyed (#3486), and while a 24 Hours After step
/// waits, every New Test is greyed and a press on it does nothing (#3487).
/// Stopped, both are live again.
#[test]
fn a_running_plan_locks_the_position_card_and_every_new_test() {
    let steps = vec![
        Step::positions_test(Wind::FullWind),
        Step::hold("CL", Some(H)),
        Step::positions_test(Wind::DayAfter),
    ];
    let mut b = bench(
        "locks",
        &[Plan {
            name: "Locks".into(),
            steps,
        }],
    );
    b.app.start_plan_at(T0);
    b.end_test(0, T0 + 600.0);
    b.until(T0 + 600.0, "listening", |a| a.reserve_running());
    let there = |a: &TimegrapherApp| a.shown_position() == Position::CrownLeft;
    assert!(hear_until(&mut b, 20, T0 + 600.0, there), "never there");
    assert!(!b.app.position_editable(), "held in CL");
    assert_eq!(
        b.app.position_lock_words(),
        "The test plan sets the position."
    );
    let after = T0 + 600.0 + H;
    b.until(after, "the hold ended", |a| {
        let r = &a.bench.test.plan_run.as_ref().unwrap().run;
        r.steps[1].take.is_some()
    });
    b.input = None;
    assert!(b.app.plan_running() && !b.app.running(), "waiting");
    assert!(!b.app.position_editable(), "waiting");
    assert_eq!(b.app.shown_position(), Position::CrownLeft);
    let s = b.app.shown_station().expect("a station");
    let busy = b.app.station_busy(s).expect("busy between steps");
    assert!(busy.ends_with(" is running a test plan."), "{busy}");
    assert_eq!(b.app.new_take_why(), Some(busy), "beside New Take");

    type Toolbar = fn(&mut TimegrapherApp, &mut egui::Ui);
    let toolbars: [(NewTake, Toolbar); 4] = [
        (NewTake::Positions, |a, ui| a.positions_settings(ui)),
        (NewTake::Poise, |a, ui| a.poise_settings(ui)),
        (NewTake::Complication, |a, ui| a.complication_settings(ui)),
        (NewTake::PowerReserve, |a, ui| a.reserve_settings(ui)),
    ];
    for (kind, bar) in toolbars {
        press_new_test(&mut b.app, bar);
        assert_eq!(b.app.ready_test(), None, "{kind:?}");
        assert_eq!(b.app.confirm, None, "{kind:?}");
    }
    assert!(b.app.plan_running(), "still waiting");

    b.app.stop_plan_at(after);
    assert!(!b.app.plan_running() && b.app.position_editable());
    assert_eq!(b.app.station_busy(s), None);
    assert_eq!(b.app.new_take_why(), None);
    press_new_test(&mut b.app, |a, ui| a.positions_settings(ui));
    assert_eq!(b.app.ready_test(), Some(NewTake::Positions));
}

/// A running plan's steps all count from its one wind, so the Wind menu
/// is greyed in a Dynamic Poise step too, though not in that test run on
/// its own: Not Given there would leave the steps after it without one (#3666).
#[test]
fn a_running_plan_locks_the_wind_in_every_step() {
    let steps = vec![Step::positions_test(Wind::FullWind), Step::dynamic_poise()];
    let name = "Wind".into();
    let mut b = bench("wind-locked", &[Plan { name, steps }]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening", |a| a.guided_running() && a.running());
    assert!(!b.app.wind_field().settable, "the Positions Test");
    b.end_test(0, T0 + 600.0);
    b.until(T0 + 601.0, "poise", |a| a.guided_running() && a.running());
    let wind = b.app.wind_field();
    assert!(!wind.settable && wind.given, "the Dynamic Poise Test");
}

/// While a plan waits, the Position card shows where the plan has the
/// watch, though the last turn came after the take's last beat (Vernon 407
/// on #3486); a take opened meanwhile shows its own last position heard.
#[test]
fn a_waiting_plan_shows_its_position_and_an_opened_take_its_own() {
    let steps = vec![
        Step::positions_test(Wind::FullWind),
        Step::positions_test(Wind::DayAfter),
    ];
    let name = "Waits".into();
    let mut b = bench("waits-at", &[Plan { name, steps }]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening", |a| a.guided_running() && a.running());
    hear_run(&mut b, 4, 0, T0);
    b.app.set_position(Position::DialDown);
    hear_run(&mut b, 4, 0, T0);
    b.app.set_position(Position::CrownDown);
    b.end_test(0, T0 + 60.0);
    assert!(b.app.plan_running() && !b.app.running(), "waiting");
    assert_eq!(b.app.shown_position(), Position::CrownDown);

    let take = b.run().steps[0].take.clone().expect("a take kept");
    let kept = b.watch_dir.join(library::TAKES).join(take);
    b.app.open_recording(&kept, false);
    b.until(T0 + 60.0, "opened", |a| {
        a.bench.recording.live.is_some() && a.bench.session.stretches().len() > 1
    });
    assert!(b.app.plan_running() && !b.app.position_editable());
    assert_eq!(b.app.shown_position(), Position::DialDown);
    assert_eq!(
        b.app.position_lock_words(),
        "Shown, not set here: an opened take's positions are kept as they were."
    );
}

/// A bench whose plan waits between its steps, for its 24 Hours After,
/// the first step's take read, so its cards show no wait.
pub(in crate::app) fn waiting_plan() -> Bench {
    let steps = vec![
        Step::positions_test(Wind::FullWind),
        Step::positions_test(Wind::DayAfter),
    ];
    let name = "Waiting".into();
    let mut b = bench("waiting", &[Plan { name, steps }]);
    b.app.start_plan_at(T0);
    b.end_test(0, T0 + 60.0);
    b.until(T0 + 60.0, "the step's take read", |a| {
        a.stop_read_waits().is_none()
    });
    assert!(b.app.plan_running() && !b.app.running(), "waiting");
    b
}

/// Click New Test on the toolbar `bar` draws.
fn press_new_test(app: &mut TimegrapherApp, bar: fn(&mut TimegrapherApp, &mut egui::Ui)) {
    click_word(app, "New Test", |app, ui| {
        theme::pane_toolbar(ui, "Test", &[], |ui| bar(app, ui))
    });
}

/// Click `word` in what `draw` draws; the texts drawn before the click.
fn click_word(
    app: &mut TimegrapherApp,
    word: &str,
    draw: impl Fn(&mut TimegrapherApp, &mut egui::Ui),
) -> Vec<String> {
    let ctx = crate::app::tests::themed();
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(2560.0, 300.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
        })
    };
    let _ = frame(Vec::new());
    let out = frame(Vec::new());
    let drawn = |c: &egui::epaint::ClippedShape| match &c.shape {
        egui::Shape::Text(t) => Some((
            t.galley.text().to_string(),
            c.shape.visual_bounding_rect().center(),
        )),
        _ => None,
    };
    let texts: Vec<_> = out.shapes.iter().filter_map(drawn).collect();
    let at = (texts.iter())
        .find(|t| t.0 == word)
        .unwrap_or_else(|| panic!("{word}: {texts:?}"))
        .1;
    assert!(at.x < 2560.0 && at.y < 300.0, "on screen: {at:?}");
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = frame(vec![egui::Event::PointerMoved(at)]);
    let _ = frame(vec![button(true)]);
    let _ = frame(vec![button(false)]);
    texts.into_iter().map(|t| t.0).collect()
}

/// How the reason starts where the step's input went part way.
const INPUT_WENT: &str = "The plan stopped\nInput stopped. ";

/// Frames at `now` until the plan stops, its first step's take kept.
/// Nothing after that step begins, then or an hour on; gives what the
/// status bar says, which the pane keeps showing (#3421).
fn stopped_after_first(b: &mut Bench, now: f64) -> String {
    b.until_within(now, "the plan stopped", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    assert!(b.run().steps[0].take.is_some(), "its take kept");
    assert_eq!(b.kept_take(0).step, 1);
    b.app.plan_tick_at(now + H);
    assert!(!b.app.plan_running_at(now + H));
    assert_eq!(b.run().steps[1].began, None, "nothing starts after it");
    let said = b.app.message.as_ref().map(|m| m.0.clone()).unwrap();
    let r = b.app.bench.test.plan_run.as_ref().unwrap();
    assert_eq!(r.stopped_why(), Some(said.as_str()));
    said
}

/// The microphone unplugged part way through a Cycle ends the run, not
/// the step: the plan stops with the input's reason, its take kept, and
/// the next step never starts, even with the Cycle's time up by then
/// (#3421).
#[test]
fn an_input_lost_part_way_through_a_cycle_stops_the_plan() {
    for (tag, on) in [("lost-early", 71.0), ("lost-due", H)] {
        let mut b = bench(tag, &[six_for(1.0)]);
        b.app.start_plan_at(T0);
        b.until(T0, "the cycle began", |a| a.reserve_running());
        hear_run(&mut b, 70, 0, T0);
        let input = b.input.as_ref().unwrap();
        input
            .send(Event::Error("microphone unplugged".into()))
            .unwrap();
        b.app.poll();
        let said = stopped_after_first(&mut b, T0 + on);
        assert!(said.starts_with(INPUT_WENT), "{said}");
        assert!(said.contains("microphone unplugged"), "{said}");
        assert_eq!(run_down_results(&b, 0).ending, Ending::InputFailed);
    }
}

/// The disk full part way through a Cycle: the plan stops with the
/// recording's reason (#3421).
#[test]
fn a_recording_that_fails_part_way_through_a_cycle_stops_the_plan() {
    let mut b = bench("disk-full", &[six_for(1.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 70, 0, T0);
    b.app.recording_failed("no space left on device".into());
    b.until_within(T0 + 71.0, "the plan stopped", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    b.app.plan_tick_at(T0 + 2.0 * H);
    assert_eq!(b.run().steps[1].began, None, "nothing starts after it");
    let said = b.app.message.as_ref().map(|m| m.0.clone()).unwrap();
    assert!(
        said.starts_with("The plan stopped\n") && said.contains("no space left on device"),
        "{said}"
    );
}

/// A Cycle for longer than a Power Reserve Test lasts ends at the test's
/// time limit with its Until not met: the plan stops saying so (#3421).
#[test]
fn a_cycle_past_the_time_limit_stops_the_plan() {
    let mut b = bench("past-limit", &[six_for(100.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    // The run began the limit ago: its next read ends it.
    let t = b.app.bench.test.reserve.as_mut().unwrap();
    t.began_s -= core_reserve::LIMIT_S;
    hear_until(&mut b, 10, T0 + 80.0 * H, |a| !a.reserve_running());
    assert_eq!(
        stopped_after_first(&mut b, T0 + 80.0 * H),
        "The plan stopped\nReached the 80 h limit while the watch still ran."
    );
}

/// A Cycle for exactly as long as a Power Reserve Test lasts: the time
/// limit ends the run as its Until is met, so the step is done and the
/// next one begins (Vernon 405 on #3469).
#[test]
fn a_cycle_whose_until_is_met_at_the_time_limit_goes_on() {
    let mut b = bench("met-at-limit", &[six_for(80.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    let t = b.app.bench.test.reserve.as_mut().unwrap();
    t.began_s -= core_reserve::LIMIT_S;
    // The run ends by its own limit before the plan next looks.
    b.app.bench.test.reserve_read_s = 0.0;
    b.app.reserve_follow();
    let ending = |b: &Bench| b.app.bench.test.reserve.as_ref().and_then(|t| t.ending);
    assert_eq!(ending(&b), Some(Ending::Limit));
    let now = T0 + 80.0 * H;
    b.until_within(now, "the next step began", 60, |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[1]
            .began
            .is_some()
    });
    assert!(b.run().steps[0].take.is_some(), "its take kept");
    assert!(b.app.plan_running_at(now));
}

/// A Positions Test or a Dynamic Poise that heard no regular beat in any
/// position is never ticked as done: the plan stops, saying so, as a
/// Cycle's does when the watch stops, its take kept (#3870). So it is with
/// a watch that runs too quietly to be heard.
#[test]
fn a_test_that_heard_no_beat_stops_the_plan() {
    let silent = vec![0.0; 300 * 48_000];
    let faint = SynthConfig {
        duration_s: 300.0,
        bph: 21_600,
        snr_db: -50.0,
        ..Default::default()
    };
    let faint = generate(&faint, |_| 280.0, |_| 0.0).samples;
    // Its noise is loud beside the beats: kept under clipping.
    let faint: Vec<f32> = faint.iter().map(|x| x * 1e-3).collect();
    for (tag, first, sound) in [
        ("silent", Step::positions_test(Wind::FullWind), &silent),
        ("silent-poise", Step::dynamic_poise(), &silent),
        ("faint", Step::positions_test(Wind::FullWind), &faint),
    ] {
        let plan = Plan {
            name: "Unheard".into(),
            steps: vec![first.timed(2.0, 10.0), Step::positions_test(Wind::FullWind)],
        };
        let mut b = bench(tag, &[plan]);
        b.app.start_plan_at(T0);
        b.until(T0, "the test began", |a| a.guided_running());
        let over = |a: &TimegrapherApp| {
            let r = &a.bench.test.plan_run.as_ref().unwrap().run;
            r.stopped.is_some() || r.steps[1].began.is_some()
        };
        let ended = hear_steps_tested(&mut b, sound, 300, T0, over);
        assert!(ended, "{tag}: never over");
        assert_eq!(b.run().steps[1].began, None, "{tag}: went on");
        let said = stopped_after_first(&mut b, T0 + 300.0);
        assert_eq!(said, plan::words::nothing_heard_stopped(), "{tag}");
        // The test's own pane says it once.
        let unheard = timegrapher_core::test_marks::NOTHING_HEARD;
        let test = b.app.bench.test.guided.as_ref().unwrap();
        let notes = test.saved_read_note();
        let read = !test.readings_so_far().is_empty();
        assert_eq!(notes.as_deref() == Some(unheard), !read, "{tag}: {notes:?}");
        let rows = b.app.running_rows_at(T0 + 300.0).unwrap().rows;
        assert_eq!(rows[0].mark, None, "{tag}: never a tick");
        let state = rows[0].state.as_deref().unwrap();
        assert!(state.starts_with("Stopped "), "{tag}: {state}");
    }
}

/// A Positions Test of a watch heard too weakly for an amplitude, its rate
/// read, is done: the plan goes on (#3870).
#[test]
fn a_test_with_a_rate_and_no_amplitude_goes_on() {
    let mut b = bench("rate-only", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    b.hear_a_second();
    b.app.stop_test();
    let read = guided::tests::whole(guided::Test::new(), Some(3.0), None);
    b.app.bench.test.guided = Some(read);
    b.until(T0, "the next step began", |a| a.plan_step() == Some(1));
    assert!(b.run().steps[0].take.is_some() && b.run().stopped.is_none());
}

/// #3897, Felix 89: a plan asks nobody as it goes on to its next step, and
/// one whose take holds its sound whole leaves no copy. With the take's
/// folder gone the plan stops, saying so and naming no take (#3960), and
/// the only copy is kept as the Bench lets it go.
#[test]
fn a_step_whose_takes_folder_went_keeps_its_only_copy() {
    for gone in [false, true] {
        let mut b = bench(&format!("step-gone-{gone}"), &[four_steps()]);
        b.app.start_plan_at(T0);
        b.until(T0, "the test began", |a| a.guided_running());
        assert!(!hear_until(&mut b, 6, T0, |a| !a.guided_running()));
        let copy = b.app.recording_dir().unwrap();
        // Its own copy stays, though the take held it whole (#3981).
        let held = std::sync::Arc::new(());
        let r = b.app.bench.session.recorder.as_mut().unwrap();
        r.hold_hours_for(&held);
        b.app.wait_for_save();
        if gone {
            let takes = b.watch_dir.join("takes");
            std::fs::remove_dir_all(&takes).unwrap();
            std::fs::write(&takes, "in its place").unwrap();
        }
        b.app.stop_test();
        let read = guided::tests::whole(guided::Test::new(), Some(3.0), None);
        b.app.bench.test.guided = Some(read);
        if gone {
            b.until(T0, "the plan stopped", |a| !a.plan_running_at(T0));
            assert_eq!(b.run().steps[0].take, None, "no take there");
            assert_eq!(b.run().steps[1].began, None, "went on");
            let said = b.app.message.clone().unwrap().0;
            assert_eq!(said, plan::words::take_not_saved_stopped(0));
            b.app.new_session();
        } else {
            b.until(T0, "the next step began", |a| a.plan_step() == Some(1));
        }
        let kept = crate::app::unsaved::kept_sounds(copy.parent().unwrap());
        let ours: Vec<_> = kept.iter().filter(|k| k.dir == copy).collect();
        assert_eq!(ours.len(), usize::from(gone), "{gone}");
        assert!(ours.iter().all(|k| k.duration_s >= Some(5.0)), "whole");
        let _ = std::fs::remove_dir_all(&copy);
    }
}

/// A step whose last save fails, its folder still there, stops the plan
/// too, a Positions Test's or a Cycle's: it is never marked done, its pane
/// says why, and the run names the take the sound went into (#3960).
#[test]
fn a_step_whose_take_cant_be_saved_stops_the_plan() {
    for (tag, plan) in [("test", four_steps()), ("cycle", six_for(1.0))] {
        let mut b = bench(&format!("unsaved-{tag}"), &[plan]);
        b.app.start_plan_at(T0);
        b.until(T0, "it began", |a| {
            a.guided_running() || a.reserve_running()
        });
        hear_run(&mut b, 70, 0, T0);
        b.app.wait_for_save();
        let take = b.app.bench.session.saved_to().unwrap().to_path_buf();
        let file = take.join(timegrapher_core::take::MANIFEST);
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(file.join("in its place")).unwrap();
        if tag == "test" {
            b.app.stop_test();
            let read = guided::tests::whole(guided::Test::new(), Some(3.0), None);
            b.app.bench.test.guided = Some(read);
        }
        let now = T0 + H;
        b.until(now, "the plan stopped", |a| {
            let run = &a.bench.test.plan_run.as_ref().unwrap().run;
            run.stopped.is_some() || run.steps[0].ended.is_some()
        });
        let run = b.run();
        assert!(
            run.stopped.is_some() && run.steps[0].ended.is_none(),
            "{tag}"
        );
        let name = take.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(run.steps[0].take, Some(name), "{tag}");
        let why = plan::words::take_not_saved_stopped(0);
        let rows = b.app.running_rows_at(now).unwrap();
        assert_eq!(rows.stopped_why.as_deref(), Some(&*why), "{tag}");
        assert_eq!(rows.rows[0].mark, None, "{tag}: never a tick");
        assert!(b.app.take_lags(), "{tag}: still on the Bench");
        // A save that works then puts that right.
        assert_eq!(b.app.message.as_ref().unwrap().0, why, "{tag}");
        b.app.done_msg("Saved it".into());
        assert_eq!(b.app.message, Some(("Saved it".into(), false)), "{tag}");
    }
}

/// The microphone unplugged part way through a Positions Test: the plan
/// stops as for a Cycle, naming the input, not the stand (#3421).
#[test]
fn an_input_lost_part_way_through_a_test_stops_the_plan() {
    let mut b = bench("lost-test", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    assert!(!hear_until(&mut b, 5, T0, |a| !a.guided_running()));
    let input = b.input.as_ref().unwrap();
    input
        .send(Event::Error("microphone unplugged".into()))
        .unwrap();
    b.app.poll();
    let said = stopped_after_first(&mut b, T0 + 6.0);
    assert!(said.starts_with(INPUT_WENT), "{said}");
    assert!(said.contains("microphone unplugged"), "{said}");
    // Its test read again from the saved take is said under why (#4158).
    let read = crate::app::test_read::SAVED_READ_DONE;
    b.app.done_msg(read.into());
    assert_eq!(b.app.message, Some((format!("{said}\n{read}"), true)));
}

/// A Cycle in one position, a vertical, counts each stretch there as a
/// visit: it ends once its last three are at or under its line and the
/// next step starts; above the line it goes on (#3423).
#[test]
fn a_cycle_in_one_position_meets_its_until() {
    let until = |deg: f64| Plan {
        name: format!("Here Until {deg}"),
        steps: vec![
            Step::cycle(
                RunDownPositions::One("6H".into()),
                plan::Until::VerticalsAtOrUnder { deg },
            )
            .timed(5.0, 20.0),
            Step::positions_test(Wind::FullWind),
        ],
    };
    let ended = |a: &TimegrapherApp| !a.reserve_running();
    let mut b = bench("one-met", &[until(300.0)]);
    b.app.start_plan_at(T0);
    b.run_held_for(5.0, 20.0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    assert!(
        !hear_until(&mut b, 62, T0, ended),
        "ended before three whole visits"
    );
    assert!(hear_until(&mut b, 60, T0 + 62.0, ended), "never ended");
    assert_eq!(b.turns(), [turn(Position::CrownLeft)]);
    b.until_within(T0 + 130.0, "the next step began", 120, |a| {
        a.guided_running()
    });
    assert_eq!(b.app.plan_step(), Some(1));

    let mut b = bench("one-not-met", &[until(200.0)]);
    b.app.start_plan_at(T0);
    b.run_held_for(5.0, 20.0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    assert!(!hear_until(&mut b, 130, T0, ended), "280° is over 200°");
}

/// A Cycle until the watch stops reads no visit, in one position
/// or through several: its Until needs none and no step follows it. The
/// same Cycle until Continue, or for a time, reads them (Norm 263 on
/// #3469).
#[test]
fn a_cycle_until_it_stops_reads_no_visits() {
    let heard = |tag: &str, positions: RunDownPositions, until: plan::Until| {
        let plan = Plan {
            name: tag.into(),
            steps: vec![Step::cycle(positions, until).timed(5.0, 20.0)],
        };
        let mut b = bench(tag, &[plan]);
        b.app.start_plan_at(T0);
        b.run_held_for(5.0, 20.0);
        b.until(T0, "the cycle began", |a| a.reserve_running());
        hear_run(&mut b, 60, 0, T0);
        let r = b.app.bench.test.plan_run.as_ref().unwrap();
        r.live_reads.as_ref().map_or(0, |l| l.reads.len())
    };
    let two = || RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]);
    let here = || RunDownPositions::One("CH".into());
    assert_eq!(heard("stops-here", here(), plan::Until::Stops), 0);
    assert_eq!(heard("stops-two", two(), plan::Until::Stops), 0);
    assert!(heard("on-here", here(), plan::Until::Continue) > 0);
    assert!(heard("for-here", here(), plan::Until::ForH { h: 1.0 }) > 0);
    assert!(heard("for-two", two(), plan::Until::ForH { h: 1.0 }) > 0);
}

/// A plan of `cycle` then `then`.
fn cycle_then(cycle: Step, then: Step) -> Plan {
    Plan {
        name: "Then".into(),
        steps: vec![cycle, then],
    }
}

/// A Cycle in one position for a time keeps the readings the same Cycle
/// until Continue does, to the bit, for the steps after it (#4688). One
/// shorter than a stretch keeps none, and the plan goes on.
#[test]
fn a_cycle_in_one_position_for_a_time_keeps_its_readings() {
    let kept = |tag: &str, until: plan::Until, stretch: Option<f64>| {
        let here = Step::cycle(RunDownPositions::One("CH".into()), until);
        let mut b = bench(
            tag,
            &[cycle_then(here, Step::positions_test(Wind::FullWind))],
        );
        b.app.start_plan_at(T0);
        if let Some(s) = stretch {
            b.run_held_for(2.0, s);
        }
        b.until(T0, "the cycle began", |a| a.reserve_running());
        hear_run(&mut b, 71, 0, T0);
        b.app.plan_continue();
        b.until_within(T0 + 72.0, "the next step began", 120, |a| {
            a.guided_running()
        });
        let r = b.app.bench.test.plan_run.as_ref().unwrap();
        (r.reads.iter())
            .map(|r| (r.amplitude_deg, r.rate_s_per_day))
            .collect::<Vec<_>>()
    };
    let hour = plan::Until::ForH { h: 0.02 };
    let held = kept("held-for", hour, Some(10.0));
    assert!(held.len() >= 5, "{held:?}");
    assert!(held.iter().all(|r| r.0.is_some() && r.1.is_some()));
    let on = kept("held-on", plan::Until::Continue, Some(10.0));
    assert_eq!(held, on);
    assert_eq!(kept("held-short", hour, None), []);
}

/// What those readings decide (#4688): Dial Up for a time, then until it
/// has fallen 70°, ends at the fall; Crown Left held to 130° leaves the
/// Dynamic Poise after it skipped, though it was at 280° before.
#[test]
fn a_hold_leaves_the_steps_after_it_their_readings() {
    let hold = |code: &str| {
        Step::cycle(
            RunDownPositions::One(code.into()),
            plan::Until::ForH { h: 0.02 },
        )
    };
    let kept = |b: &Bench, i: usize| b.run().steps[i].take.is_some();
    let begin = |tag: &str, code: &str, then: Step, deg: f64| {
        let mut b = bench(tag, &[cycle_then(hold(code), then)]);
        b.app.start_plan_at(T0);
        b.run_held_for(2.0, 10.0);
        b.until(T0, "the hold began", |a| a.reserve_running());
        hear_until_at(&mut b, deg, 72, T0, |_| false);
        b
    };
    let fallen = Step::cycle(
        RunDownPositions::One("CH".into()),
        plan::Until::FallenBy { deg: 70.0 },
    );
    let mut b = begin("hold-fall", "CH", fallen, 280.0);
    let now = T0 + 73.0;
    b.until_within(now, "the fall's step began", 120, |a| {
        a.plan_step() == Some(1) && a.reserve_running()
    });
    assert!(kept(&b, 0));
    let ended = |a: &TimegrapherApp| !a.reserve_running();
    // Past the 2 h a full-wind reading may be taken in.
    assert!(
        hear_until_at(&mut b, 190.0, 90, T0 + 3.0 * H, ended),
        "never ended at the fall: {:?}",
        b.app.plan_waits()
    );
    let mut b = begin("hold-poise", "6H", Step::dynamic_poise(), 130.0);
    b.until_within(now, "the poise step decided", 120, |a| {
        let r = &a.bench.test.plan_run.as_ref().unwrap().run;
        r.steps[1].began.is_some()
    });
    let skipped = b.run().steps[1].skipped_deg;
    assert!(skipped.is_some_and(|d| d < 150.0), "{skipped:?}");
}

/// A plan's Cycle that hears no first beat stops the plan, saying so, its
/// take kept: 10 min after its stand arrived, whatever its Until, or once
/// its time is up. One whose time is up before it has listened a minute is
/// done, and one until Continue ends as pressed (Norm 268 on #4687).
#[test]
fn a_cycle_that_never_hears_a_beat_stops_the_plan() {
    let cycled = |until: plan::Until| {
        let step = Step::cycle(RunDownPositions::CycleSix, until).timed(5.0, 20.0);
        cycle_then(step, Step::positions_test(Wind::FullWind))
    };
    let under = plan::Until::VerticalsAtOrUnder { deg: 190.0 };
    let hours = |h: f64| plan::Until::ForH { h };
    for (tag, until, slow_s, runs_s) in [
        ("unheard-stops", plan::Until::Stops, 0, 600),
        ("unheard-under", under, 30, 600),
        ("unheard-for", hours(0.1), 0, 360),
    ] {
        let mut b = bench(tag, &[cycled(until)]);
        let release = Arc::new(AtomicBool::new(slow_s == 0));
        open_fakes_holding(&b.log, CorePosition::CH, &release);
        b.app.start_plan_at(T0);
        b.until(T0, "the cycle began", |a| a.reserve_running());
        hear_run(&mut b, 0, slow_s, T0);
        release.store(true, Ordering::Relaxed);
        // The run is read every 2 s.
        hear_run_on(&mut b, slow_s, 0, runs_s - 3, T0 + slow_s as f64);
        assert!(b.app.reserve_running(), "{tag}: stopped early");
        let on = slow_s + runs_s - 3;
        hear_run_on(&mut b, on, 0, 12, T0 + on as f64);
        assert!(!b.app.reserve_running(), "{tag}: still waiting");
        let said = stopped_after_first(&mut b, T0 + 700.0);
        assert_eq!(said, "The plan stopped\nNo beat was heard in step 1.");
        let rows = b.app.running_rows_at(T0 + 700.0).unwrap().rows;
        assert_eq!(rows[0].mark, None, "{tag}: never a tick");
    }
    let soon = plan::Until::HoursAfterWind { h: 0.01 };
    for (tag, until, silent_s) in [
        ("unheard-soon", soon, 40),
        ("unheard-on", plan::Until::Continue, 90),
    ] {
        let mut b = bench(tag, &[cycled(until)]);
        b.app.start_plan_at(T0);
        b.until(T0, "the cycle began", |a| a.reserve_running());
        hear_run(&mut b, 0, silent_s, T0);
        b.app.plan_continue();
        let now = T0 + silent_s as f64;
        b.until_within(now, "the next step began", 120, |a| a.guided_running());
        assert!(b.run().steps[0].take.is_some() && b.run().stopped.is_none());
    }
}

/// One beat heard is enough to end that rule: another beat rate picked over
/// 10 min into the Cycle has the beats heard afresh, none yet, and the plan
/// goes on (Vernon 412 on #4696).
#[test]
fn a_beat_rate_picked_in_a_cycle_does_not_stop_the_plan() {
    let mut b = bench("rate-picked", &[six_for(1.0)]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    hear_run(&mut b, 40, 0, T0);
    let t = b.app.bench.test.reserve.as_mut().unwrap();
    assert!(t.heard.last_s.is_some());
    // The run began 10 min earlier.
    t.began_s -= 600.0;
    b.app.pick_bph(Some(28_800));
    let mut none_yet = false;
    for s in 40..52 {
        hear_run_on(&mut b, s, 1, 0, T0 + s as f64);
        let t = b.app.bench.test.reserve.as_ref().unwrap();
        none_yet |= t.heard.last_s.is_none();
        assert!(b.run().stopped.is_none(), "stopped at {s} s");
    }
    assert!(none_yet, "the beats were never heard afresh");
    assert!(b.app.reserve_running());
}

/// A Full Wind Positions Test then a 24 Hours After one, the first ended
/// and the plan waiting for the second's time.
fn waiting_a_day(tag: &str) -> Bench {
    waiting_a_day_at(tag, None)
}

/// The watch's beat rate changed to `bph` in its folder.
fn give_rate(b: &mut Bench, bph: Option<u32>) {
    let mut w = b.app.open_watch().unwrap().watch.clone();
    w.bph = bph;
    let Ok(Some(lib)) = &mut b.app.library else {
        panic!("a library");
    };
    lib.update(&w).unwrap();
}

/// [`waiting_a_day`], begun on a watch set to `bph`.
fn waiting_a_day_at(tag: &str, bph: Option<u32>) -> Bench {
    let plan = Plan {
        name: "Two Halves".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let mut b = bench(tag, &[plan]);
    give_rate(&mut b, bph);
    b.app.start_plan_at(T0);
    b.end_test(0, T0 + 600.0);
    let take = b.run().steps[0].take.clone().unwrap();
    let take = b.watch_dir.join(library::TAKES).join(take);
    // On the take's masks, as a save writes them: else the next step reads
    // the results again from this second of silence, which fails, and says
    // so over what a test is to see.
    let mut full = full_wind(T0);
    let kept = read_manifest(&take).unwrap().expect("its session file").0;
    results_again::note_masks(&mut full, &kept);
    std::fs::write(take.join(guided::RESULTS_FILE), full.to_json()).unwrap();
    assert!(b.app.plan_running() && !b.app.running(), "waiting");
    b
}

/// The step's take is the plan's own watch's, whatever was picked or
/// opened while it waited (#3642): saved in its folder, with its name and
/// lift angle as they are now and the beat rate of the step before it, Auto
/// (#4243). The page looked at stays.
#[test]
fn a_waiting_plans_next_take_goes_into_its_own_watch() {
    type Way = fn(&mut TimegrapherApp, &str, &Path);
    let ways: [(&str, Way); 5] = [
        ("list", |a, seiko, _| a.list_pick(seiko.into())),
        ("line", |a, seiko, _| a.line_pick(Some(seiko.into()), false)),
        ("no-watch", |a, _, _| a.line_pick(None, false)),
        ("unsorted", |a, _, _| a.unsorted_clicked()),
        ("opened", |a, seiko, take| {
            a.list_pick(seiko.into());
            a.open_recording(take, true);
        }),
    ];
    for (way, pick) in ways {
        for hidden in [false, true] {
            let what = format!("{way}, hidden {hidden}");
            let mut b = waiting_a_day(&format!("own-watch-{way}-{hidden}"));
            let Ok(Some(lib)) = &mut b.app.library else {
                panic!("a library");
            };
            let mut w = lib.find("W").unwrap().watch.clone();
            (w.lift, w.bph) = (Some(46.0), Some(21_600));
            lib.update(&w).unwrap();
            let mut s = library::Watch::new("Seiko");
            (s.lift, s.bph) = (Some(53.0), Some(28_800));
            let seikos = lib.add(&s).unwrap().join(library::TAKES);
            let seiko = lib.find("Seiko").unwrap().watch.id.clone();
            let old = seikos.join("old one");
            drop(crate::app::tests::opened_recording(
                &old,
                "take_part01-001.wav",
                10.0,
            ));
            b.app.scan_library();
            let status = b.app.status_words();
            assert!(status.contains(" · W · "), "{status}");

            pick(&mut b.app, &seiko, &old);
            assert_eq!(b.app.confirm, None, "{what}");
            let opened = way == "opened";
            if opened {
                b.until(T0 + H, "opened", |a| a.bench.recording.batch.is_none());
                assert_eq!(b.app.watches_view.watch_open, Some(seiko.clone()));
            } else {
                assert_eq!(b.app.watches_view.watch_open, Some(w.id.clone()), "{what}");
                assert_eq!(b.app.status_words(), status, "{what}");
            }
            let page = b.app.watches_view.shown();
            if hidden {
                b.app.stations.push(Default::default());
                let i = b.app.add_bench(1).expect("a second station's tab");
                b.app.show_bench(i);
            }
            let shown = b.app.watches_view.shown();

            let due = T0 + 24.0 * H;
            CLOCK.with(|c| c.set(Some(due)));
            end_day_after(&mut b, 0, due);
            let run = |a: &mut TimegrapherApp| a.bench.test.plan_run.as_ref().unwrap().run.clone();
            let run = b.app.with_bench(0, run).unwrap();
            // Compared with its own watch's full wind, in its own folder.
            let full = |a: &mut TimegrapherApp| a.bench.test.guided.as_ref()?.full.clone();
            let (full, _) = b.app.with_bench(0, full).flatten().expect("compared");
            assert_eq!((full.watch.as_str(), full.began_unix), ("W", T0), "{what}");
            let take = run.steps[1].take.clone().expect("a take kept");
            assert_ne!(Some(&take), run.steps[0].take.as_ref(), "{what}");
            let dir = b.watch_dir.join(library::TAKES).join(take);
            let (m, _) = read_manifest(&dir).unwrap().expect("in the plan's watch");
            assert_eq!(m.watch.as_deref(), Some("W"), "{what}");
            assert_eq!((m.lift, m.bph), (Some(46.0), None), "{what}");
            let left = std::fs::read_dir(&seikos).unwrap().count();
            assert_eq!(left, 1, "{what}: nothing new in Seiko");
            assert_eq!(b.app.watches_view.shown(), shown, "{what}: the page moved");
            if !hidden {
                assert_eq!(shown, page);
            }
        }
    }
}

/// A recording's Keep in a Watch… or Add to a Watch asked while the plan
/// waits and answered, or its copy ended, once the next step has begun:
/// the step's take stays the plan's watch's, and it goes on (#3642). With the recording opened in no watch, a click on another
/// watch only looks, as before it.
#[test]
fn an_answer_after_a_step_has_begun_leaves_the_plan_its_watch() {
    for way in ["cancel", "keep", "copy", "add and open"] {
        let mut b = waiting_a_day(&format!("late-{}", way.replace(' ', "-")));
        let Ok(Some(lib)) = &mut b.app.library else {
            panic!("a library");
        };
        let own = lib.find("W").unwrap().watch.id.clone();
        let seikos = lib.add(&library::Watch::new("Seiko")).unwrap();
        let seikos = seikos.join(library::TAKES);
        let seiko = lib.find("Seiko").unwrap().watch.id.clone();
        let outside = b.base.join("outside");
        drop(crate::app::tests::opened_recording(
            &outside,
            "plain.wav",
            10.0,
        ));
        let outside = outside.join("plain.wav");
        b.app.bench.recording.input = Input::File;
        b.app.open_recording_as(&outside, true, true);
        b.until(T0 + H, "opened", |a| a.bench.recording.batch.is_none());
        assert_eq!(b.app.watches_view.watch_open, None);
        b.app.list_pick(seiko.clone());
        assert_eq!(b.app.watches_view.watch_open, None, "only looked at");

        b.app.keep_into(&seiko);
        assert_eq!(b.app.watches_view.watch_open, Some(seiko.clone()));
        let mut ask = b.app.bench.keeping.open_ask.take().expect("asked");
        let due = T0 + 24.0 * H;
        b.until(due, "began", |a| a.guided_running());
        ask.started = "2026-10-22 14:30".into();
        ask.keeping = way != "add and open";
        let need = b.app.open_need(&ask);
        match way {
            "cancel" => b.app.keep_cancelled(),
            "copy" => {
                // Only a take, with its session file, is copied so.
                let kept = b.run().steps[0].take.clone().unwrap();
                let kept = b.watch_dir.join(library::TAKES).join(kept);
                let take = b.base.join("a take");
                std::fs::create_dir(&take).unwrap();
                for f in std::fs::read_dir(kept).unwrap().flatten() {
                    std::fs::copy(f.path(), take.join(f.file_name())).unwrap();
                }
                b.app.start_take_add(take, seiko.clone(), true);
                assert!(b.app.bench.keeping.take_add.is_some());
                b.until(due, "copied", |a| a.bench.keeping.take_add.is_none());
            }
            _ => b.app.answer_open_ask(ask, need),
        }
        assert_eq!(b.app.watches_view.watch_open, Some(own), "{way}");
        assert!(b.app.running(), "{way}: the step goes on");
        b.end_test(1, due);
        let take = b.run().steps[1].take.clone();
        let take = take.unwrap_or_else(|| panic!("{way}: no take kept"));
        assert!(
            b.watch_dir.join(library::TAKES).join(take).is_dir(),
            "{way}"
        );
        let kept = std::fs::read_dir(&seikos).map_or(0, |d| d.count());
        assert_eq!(kept, usize::from(way != "cancel"), "{way}: only the copy");
    }
}

/// Another Watches folder chosen while a plan waits: the plan stops, saying
/// why, and no take goes into the new folder (#3642).
#[test]
fn a_plan_whose_watch_is_not_in_the_folder_stops() {
    let mut b = waiting_a_day("watch-gone");
    let other = b.base.join("Other Data");
    drop(library::Library::create(&other).unwrap());
    b.app.use_library(Some(other));
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert!(!b.app.plan_running() && !b.app.opening_input());
    assert_eq!(b.run().steps[1].began, None);
    let said = b.app.message.clone().expect("said why").0;
    assert_eq!(
        said,
        "The plan stopped\nIts watch isn't in the Watches folder now."
    );
}

/// While a plan waits, no other station listens to its watch, which would
/// stop the plan at its next step (#3647): New Take on the watch's page and
/// every way to listen there say which station runs it. Another watch may
/// be listened to, even one whose take is open where the plan runs.
/// Stopped, the plan's watch is free again.
#[test]
fn a_waiting_plans_watch_is_kept_from_other_stations() {
    let mut b = waiting_a_day("kept-from-others");
    let Ok(Some(lib)) = &mut b.app.library else {
        panic!("a library");
    };
    let own = lib.find("W").unwrap().watch.id.clone();
    lib.add(&library::Watch::new("Seiko")).unwrap();
    let seiko = lib.find("Seiko").unwrap().watch.id.clone();
    let i = b.app.add_station_on(Some("coreaudio:b".into()));
    let i = b.app.add_bench(i).expect("a second station's tab");
    let why = "Station 1 is running a test plan on this watch.";
    assert_eq!(b.app.listen_refused(), None, "its own plan goes on");
    // A take of Seiko opened on the plan's station picks Seiko there.
    for there in [&own, &seiko] {
        b.app.watches_view.watch_open = Some(there.clone());
        b.app.show_bench(i);
        b.app.list_pick(own.clone());
        assert_eq!(b.app.new_take_why().as_deref(), Some(why));
        assert_eq!(b.app.listen_refused().as_deref(), Some(why));
        b.app.start_microphone();
        assert!(!b.app.running() && !b.app.opening_input());
        assert_eq!(b.app.message.as_ref().map(|m| m.0.as_str()), Some(why));
        b.app.list_pick(seiko.clone());
        assert_eq!(b.app.new_take_why(), None);
        assert_eq!(b.app.listen_refused(), None);
        b.app.show_bench(0);
    }
    b.app.stop_plan();
    b.app.show_bench(i);
    b.app.list_pick(own);
    assert_eq!(b.app.new_take_why(), None);
    assert_eq!(b.app.listen_refused(), None);
}

/// While a plan waits, the Watch line's menu greys the watches and says
/// why once; stopped, they can be picked again (#3642).
#[test]
fn a_waiting_plan_greys_the_watch_lines_watches() {
    let mut b = waiting_a_day("line-greyed");
    let Ok(Some(lib)) = &mut b.app.library else {
        panic!("a library");
    };
    lib.add(&library::Watch::new("Seiko")).unwrap();
    let why = "Stop the test plan to pick another watch";
    let click =
        |a: &mut TimegrapherApp| click_word(a, "Seiko", |a, ui| a.watch_line_menu(ui, false));
    let texts = click(&mut b.app);
    assert_eq!(texts.iter().filter(|t| *t == why).count(), 1, "{texts:?}");
    assert_eq!(b.app.open_watch().unwrap().watch.name, "W");
    b.app.stop_plan_at(T0 + H);
    let texts = click(&mut b.app);
    assert!(!texts.iter().any(|t| t == why), "{texts:?}");
    assert_eq!(b.app.open_watch().unwrap().watch.name, "Seiko");
}

/// One frame, with the window's close asked for or not: what it told the
/// window, and whether Stop Plan…'s question shows, `keep` on its button.
fn quit_frame(
    a: &mut TimegrapherApp,
    close: bool,
    keep: &str,
) -> (Vec<egui::ViewportCommand>, bool) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut input = egui::RawInput::default();
    if close {
        let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        root.events.push(egui::ViewportEvent::Close);
    }
    // A sheet's first frame only measures it.
    let mut shown = String::new();
    let mut told = Vec::new();
    for input in [input, egui::RawInput::default()] {
        let out = ctx.run(input, |ctx| {
            a.close_requests(ctx);
            a.stop_plan_dialog(ctx);
        });
        shown = format!("{:?}", out.shapes);
        told.extend(
            out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone(),
        );
    }
    let asks = shown.contains(STOP_PLAN_TITLE) && shown.contains(keep);
    (told, asks)
}

/// Quit, or the window's close, while a plan waits or measures, on show or
/// hidden, asks what Stop Plan… asks (#3664). Keep calls the close off and
/// the plan goes on; Stop Plan stops it as Stop Plan does, its take kept,
/// then the window closes. So a step cut short never reads as finished
/// (#3665).
#[test]
fn quitting_asks_before_it_ends_a_plan() {
    for (measuring, hidden) in [(false, false), (false, true), (true, false)] {
        let what = format!("measuring {measuring}, hidden {hidden}");
        let mut b = waiting_a_day(&format!("quit-{measuring}-{hidden}"));
        let due = T0 + 24.0 * H;
        let keep = if measuring {
            "Keep Measuring"
        } else {
            "Keep Waiting"
        };
        if measuring {
            b.until(due, "began", |a| a.guided_running());
            b.hear_a_second();
        }
        if hidden {
            b.app.stations.push(Default::default());
            let i = b.app.add_bench(1).expect("a second station's tab");
            b.app.show_bench(i);
        }
        let cancel = [egui::ViewportCommand::CancelClose];
        let (told, _) = quit_frame(&mut b.app, true, keep);
        assert_eq!(told, cancel, "{what}");
        assert_eq!(b.app.shown_at, 0, "{what}: the plan's station shows");
        let (told, asks) = quit_frame(&mut b.app, false, keep);
        assert!(told.is_empty() && asks, "{what}: {told:?}");
        // Keep: nothing closes, and the plan goes on.
        b.app.bench.test.plan_run.as_mut().unwrap().stop_ask = false;
        for _ in 0..2 {
            let (told, asks) = quit_frame(&mut b.app, false, keep);
            assert!(told.is_empty() && !asks, "{what}: {told:?}");
        }
        assert!(b.app.plan_running(), "{what}");

        assert_eq!(quit_frame(&mut b.app, true, keep).0, cancel, "{what}");
        b.app.stop_plan();
        let mut told = Vec::new();
        let began = std::time::Instant::now();
        while told.is_empty() {
            assert!(began.elapsed().as_secs() < 20, "{what}: never closed");
            told = quit_frame(&mut b.app, false, keep).0;
            b.app.poll();
            b.app.plan_tick_at(due);
        }
        assert_eq!(told, [egui::ViewportCommand::Close], "{what}");
        let run = b.run();
        assert!(run.stopped.is_some(), "{what}: its row reads Stopped");
        assert_eq!(run.steps[1].take.is_some(), measuring, "{what}");
        assert!(quit_frame(&mut b.app, true, keep).0.is_empty(), "{what}");
    }
}

/// Kept waiting after Quit's question, the plan stopped later leaves the app
/// open: that Quit is over (Vernon 411 on #3648).
#[test]
fn a_quit_called_off_doesnt_close_the_app_later() {
    let mut b = waiting_a_day("quit-off");
    let (told, asks) = quit_frame(&mut b.app, true, "Keep Waiting");
    assert!(asks && told == [egui::ViewportCommand::CancelClose]);
    b.app.bench.test.plan_run.as_mut().unwrap().stop_ask = false;
    assert_eq!(quit_frame(&mut b.app, false, "").0, []);
    b.app.stop_plan();
    assert!(b.run().stopped.is_some());
    assert_eq!(quit_frame(&mut b.app, false, "").0, []);
}

/// Stop Plan closes the app though the stop can't be written, its watch's
/// drive gone: the plan has stopped here, and the next launch ends the run
/// in its file (Vernon 411 on #3648).
#[test]
fn quitting_closes_though_the_plans_stop_cant_be_written() {
    let mut b = waiting_a_day("quit-unwritten");
    timegrapher_core::recorder::rename_settled(&b.watch_dir, &b.base.join("unplugged")).unwrap();
    let cancel = [egui::ViewportCommand::CancelClose];
    assert_eq!(quit_frame(&mut b.app, true, "").0, cancel);
    b.app.stop_plan();
    let said = b.app.message.clone().expect("said").0;
    assert!(
        said.contains("Couldn't note that the plan stopped"),
        "{said}"
    );
    assert!(!b.app.plan_running());
    let close = [egui::ViewportCommand::Close];
    assert_eq!(quit_frame(&mut b.app, false, "").0, close);
    assert_eq!(quit_frame(&mut b.app, true, "").0, [], "nothing asks again");
}

/// While Move Watches… moves the plan's watch, Quit waits for it as it does
/// without a plan (#4660), and doesn't ask about the plan (Vernon 411 on
/// #3648).
#[test]
fn quitting_while_the_watches_move_waits_before_the_plan_is_asked_about() {
    let mut b = waiting_a_day("quit-moving");
    let (_tx, rx) = std::sync::mpsc::channel();
    b.app.library_moving = Some((b.base.join("moved"), rx));
    let (told, asks) = quit_frame(&mut b.app, true, "");
    assert!(!asks && told == [egui::ViewportCommand::CancelClose]);
    let waits_for = b.app.written().map(|(what, _)| what);
    assert_eq!(waits_for, Some(closing::Written::Watches));
    assert!(b.app.bench.keeping.close_after_save, "closes by itself");
}

/// Keep in a Watch ▸ New Watch… asked while the plan waits and saved once
/// the next step has begun, its input not yet open: the step stays the
/// plan's watch's (Vernon 411 on #3648).
#[test]
fn a_new_watch_saved_as_a_step_begins_leaves_the_plan_its_watch() {
    let mut b = waiting_a_day("new-watch-late");
    let own = b.app.watches_view.watch_open.clone();
    b.app.keep_in_new_watch();
    let form = b.app.watches_view.watch_form.as_mut().expect("asked");
    form.watch.name = "Seiko".into();
    let due = T0 + 24.0 * H;
    CLOCK.with(|c| c.set(Some(due)));
    b.app.plan_tick_at(due);
    assert!(b.app.plan_step_under_way() == Some(1) && !b.app.running());
    b.app.save_watch_form();
    assert!(b.app.watches_view.watch_form.is_none());
    assert_eq!(b.app.watches_view.watch_open, own);
    assert_eq!(b.app.bench.take.watch, "W");
}

/// The 24 Hours After test of [`waiting_a_day`]'s plan, on bench `i`,
/// begins at `now`, is stopped and its take kept.
fn end_day_after(b: &mut Bench, i: usize, now: f64) {
    let began = std::time::Instant::now();
    let (mut stopped, mut kept) = (false, false);
    let base = b.base.join("day-after-input");
    while !kept {
        assert!(began.elapsed().as_secs() < 20, "{:?}", b.app.message);
        b.app.with_bench(i, |a| {
            if a.opening_input() {
                let (capture, tx) = quiet_input(&base);
                a.opened_with(capture);
                a.bench.recording.audio_at = Some(Instant::now());
                b.input = Some(tx);
            }
            a.poll();
            a.plan_tick_at(now);
            if a.guided_running() && !stopped {
                stopped = true;
                let tx = b.input.as_ref().expect("its input");
                hear_silence(a, tx, b.clock);
                a.stop_test();
            }
            kept = a.bench.test.plan_run.as_ref().unwrap().run.steps[1]
                .take
                .is_some();
        });
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    b.input = None;
}

/// The listening thread's turns alone at `now`, as while the window is
/// minimised or covered and never draws.
fn no_frames_at(b: &mut Bench, now: f64) {
    CLOCK.with(|c| c.set(Some(now)));
    for _ in 0..5 {
        b.app.pump_bench(0);
    }
}

/// A step whose time comes while the window isn't drawn starts all the
/// same, from the listening thread, and not before; with its stand held
/// it waits for All Clear (#3424).
#[test]
fn a_due_step_starts_with_the_window_not_drawing() {
    let mut b = waiting_a_day("no-frames");
    no_frames_at(&mut b, T0 + 24.0 * H - 1.0);
    assert_eq!(b.run().steps[1].began, None, "a second early");
    no_frames_at(&mut b, T0 + 24.0 * H);
    assert_eq!(b.run().began_unix(1), Some(T0 + 24.0 * H));
    // Its test moves on with the sound from there too.
    b.until(T0 + 24.0 * H, "the test began", |a| a.guided_running());
    assert!(b.app.bench.test.guided_unused.is_empty());
    for _ in 0..3 {
        b.app.pump_bench(0);
        assert!(!hear_until(&mut b, 2, T0 + 24.0 * H, |_| false));
    }
    b.app.pump_bench(0);
    assert!(
        !b.app.bench.test.guided_unused.is_empty(),
        "its settle under way"
    );

    let mut b = waiting_a_day("no-frames-held");
    e_stop_at(&mut b, T0 + 20.0 * H);
    no_frames_at(&mut b, T0 + 25.0 * H);
    assert_eq!(b.run().steps[1].began, None, "held: nothing starts");
}

/// While a plan waits for a step's time the app asks to stay awake, as
/// Keep Awake says, and the window draws each second with no input;
/// neither once the plan has stopped (#3424).
#[test]
fn a_waiting_plan_keeps_the_computer_awake_and_the_window_drawing() {
    let mut b = waiting_a_day("awake");
    CLOCK.with(|c| c.set(Some(T0 + 2.0 * H)));
    b.until(T0 + 2.0 * H, "the work ended", |a| {
        a.repaint_every() != Some(std::time::Duration::from_millis(100))
    });
    b.app.keep_awake = true;
    assert!(b.app.any_wants_awake());
    assert_eq!(
        b.app.repaint_every(),
        Some(std::time::Duration::from_secs(1))
    );
    b.app.keep_awake = false;
    assert!(!b.app.any_wants_awake(), "Keep Awake off");
    b.app.keep_awake = true;
    b.app.stop_plan_at(T0 + 2.0 * H);
    assert!(!b.app.any_wants_awake(), "stopped");
    assert_eq!(b.app.repaint_every(), None);
}

/// Seconds of a watch into the plan's input, one at a time, each taken in
/// by the listening thread's turns alone, until `done`: no frame at all.
fn hear_no_frames(b: &mut Bench, secs: usize, done: impl Fn(&mut Bench) -> bool) -> bool {
    let tx = b.input.clone().unwrap();
    let cfg = SynthConfig {
        duration_s: secs as f64,
        bph: 21_600,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let heard = |b: &mut Bench| b.app.with_bench(0, |a| a.heard_s()).unwrap();
    for (k, chunk) in ticks.chunks(48_000).enumerate() {
        if done(b) {
            return true;
        }
        let block = timegrapher_core::capture::Block {
            samples: chunk.to_vec(),
            at: b.clock + std::time::Duration::from_secs(k as u64),
        };
        if tx.send(Event::Audio(block)).is_err() {
            break;
        }
        let to = heard(b) + 0.9;
        for _ in 0..500 {
            b.app.pump_bench(0);
            if heard(b) >= to || done(b) {
                break;
            }
        }
        // The stand's thread answers a turn at once.
        std::thread::sleep(std::time::Duration::from_millis(3));
        b.app.pump_bench(0);
    }
    done(b)
}

/// The first station's guided test heard with only the listening thread's
/// turns, no frame at all, until it ends by itself and its input closes.
fn hear_test_end(b: &mut Bench) {
    let ended = |b: &mut Bench| {
        b.app
            .with_bench(0, |a| !a.guided_running() && !a.running())
            .unwrap()
    };
    let over = hear_no_frames(b, 300, ended);
    let state = b.app.with_bench(0, |a| {
        let g = a.bench.test.guided.as_ref();
        let step = g.map(|g| (g.step, g.stand_fault.clone()));
        format!("{:.0} s heard, step {step:?}, {:?}", a.heard_s(), a.message)
    });
    assert!(over, "the test never ended: {state:?}");
}

/// A plan with nothing but the listening thread's turns from its first
/// step's start: its Positions Test turns the stand through all six
/// positions and ends by itself, its take is kept, the next step's input
/// opens, and its Cycle turns the stand on. Its own tab is on show, or
/// `behind` another station's.
fn a_plan_goes_on_with_no_frames(tag: &str, behind: bool) {
    let plan = Plan {
        name: "No Frames".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::cycle(RunDownPositions::CycleSix, plan::Until::ForH { h: 1.0 }),
        ],
    };
    let mut b = bench(tag, &[plan]);
    b.timings(2.0, 10.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    if behind {
        let other = b.app.add_station_on(None);
        let at = b.app.add_bench(other).unwrap();
        b.app.show_bench(at);
    }
    hear_test_end(&mut b);
    let turned = b.turns();
    assert_eq!(turned.len(), 6, "{turned:?}");

    // The next step's input opens and its run begins.
    let began = std::time::Instant::now();
    let runs = |b: &mut Bench| b.app.with_bench(0, |a| a.reserve_running()).unwrap();
    while !runs(&mut b) {
        assert!(began.elapsed().as_secs() < 120, "the next step never began");
        if b.app.with_bench(0, |a| a.opening_input()).unwrap() {
            let (capture, tx) = quiet_input(&b.base.join("input-next"));
            b.app.with_bench(0, |a| a.opened_with(capture));
            b.input = Some(tx);
        }
        b.app.pump_bench(0);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    let on = hear_no_frames(&mut b, 60, |b| b.turns().len() >= 8);
    assert!(on, "the Cycle never turned the stand on: {:?}", b.turns());
    b.app.show_bench(0);
    assert!(b.run().steps[0].take.is_some(), "its take kept");
}

/// The microphone unplugged as a plan's Positions Test ends whole: every
/// position is measured, so the step ends with its take and the plan goes
/// on (#4138).
#[test]
fn an_input_lost_as_a_test_ends_whole_leaves_the_plan_on() {
    let mut b = bench("lost-whole", &[four_steps()]);
    b.timings(2.0, 10.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    let over = hear_no_frames(&mut b, 300, |b| {
        let whole = (b.app.bench.test.guided.as_ref()).is_some_and(|t| t.ended_whole());
        if whole {
            b.app.bench.recording.input_fault = Some("microphone unplugged".into());
        }
        whole && !b.app.running()
    });
    assert!(over, "the test never ended whole");
    let began = std::time::Instant::now();
    while b.run().stopped.is_none() && b.run().steps[0].take.is_none() {
        assert!(began.elapsed().as_secs() < 60, "its take was never kept");
        b.app.pump_bench(0);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    assert_eq!(b.run().stopped, None);
    assert!(b.run().steps[0].take.is_some());
}

/// Another station's tab is on show (#3481).
#[test]
fn a_plan_behind_another_tab_ends_its_steps() {
    a_plan_goes_on_with_no_frames("behind-tab", true);
}

/// The plan's own tab is on show, and the window draws no frame at all, as
/// with the screen locked or the window minimised (#3481).
#[test]
fn a_plan_goes_on_with_the_screen_locked() {
    a_plan_goes_on_with_no_frames("locked", false);
}

/// A Cycle until hours after winding that have already passed is over as
/// its turn comes, at several positions or at one: the stand doesn't
/// turn, no take is made, and the next step begins (#3482).
#[test]
fn a_cycle_whose_hours_have_passed_makes_no_take() {
    for (tag, positions) in [
        ("passed-six", RunDownPositions::CycleSix),
        ("passed-one", RunDownPositions::One("CH".into())),
    ] {
        let plan = Plan {
            name: "Passed".into(),
            steps: vec![
                Step::positions_test(Wind::FullWind),
                Step::cycle(positions, plan::Until::HoursAfterWind { h: 0.1 }),
                Step::dynamic_poise(),
            ],
        };
        let mut b = bench(tag, &[plan]);
        b.app.start_plan_at(T0);
        b.end_test(0, T0 + 600.0);
        let before = b.turns().len();
        b.until(T0 + 601.0, "the next step began", |a| a.guided_running());
        assert_eq!(b.app.plan_step(), Some(2));
        assert_eq!(b.run().steps[1].began, b.run().steps[1].ended);
        assert!(b.run().steps[1].ended.is_some(), "over at once");
        assert_eq!(b.run().steps[1].take, None);
        assert_eq!(b.opened, 2, "an input opened for each test alone");
        // Either Cycle would turn to Dial Up first; a Dynamic Poise never
        // does.
        let begins = turn(Position::DialUp);
        let since = b.turns()[before..].to_vec();
        assert!(!since.contains(&begins), "{since:?}");
    }
}

/// A Positions Test on its own and a plain take, with another station's
/// tab on show or its own, and nothing but the listening thread's turns,
/// as with the screen locked: the stand
/// turns the watch on, the test ends by itself, and the save of each take
/// is seen to end (#3512). Main only (Norm 263 on #3215).
#[test]
fn a_test_and_a_take_with_no_frames_end_and_are_kept_on_main() {
    for behind in [true, false] {
        a_test_and_a_take_with_no_frames(behind);
    }
}

fn a_test_and_a_take_with_no_frames(behind: bool) {
    let mut b = bench("alone", &[four_steps()]);
    b.timings(2.0, 10.0);
    let other = b.app.add_station_on(None);
    let at = b.app.add_bench(other).unwrap();
    let at = if behind { at } else { 0 };
    let kept = |b: &mut Bench| {
        let began = std::time::Instant::now();
        let saved =
            |a: &mut TimegrapherApp| a.bench.keeping.saving.is_none() && a.unsaved_s() == 0.0;
        while !b.app.with_bench(0, saved).unwrap() {
            assert!(began.elapsed().as_secs() < 60, "the save never ended");
            b.app.pump_bench(0);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
    };

    b.app.new_take(NewTake::Positions, false);
    b.app.start_guided(None);
    b.until(T0, "the test began", |a| a.guided_running());
    let before = b.turns().len();
    b.app.show_bench(at);
    hear_test_end(&mut b);
    assert!(b.turns().len() >= before + 5, "{:?}", b.turns());
    kept(&mut b);

    b.app.show_bench(0);
    b.app.new_take(NewTake::Listen, false);
    b.app.start_microphone();
    b.until(T0, "listening", |a| a.running());
    assert!(!hear_until(&mut b, 5, T0, |_| false));
    b.app.stop_listening();
    b.app.show_bench(at);
    kept(&mut b);
}

/// The visits a plan's Cycle keeps are what the run's own beats read, on
/// no clock, to the bit (#3407): the visits before live reads its first
/// chunk again, about a minute in, are read again then, the input's clock
/// found part way steps none, and another lift angle reads each again.
#[test]
fn a_cycles_kept_visits_read_as_its_run_on_no_clock() {
    let plan = Plan {
        name: "Kept".into(),
        steps: vec![Step::cycle(
            RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]),
            plan::Until::VerticalsAtOrUnder { deg: 100.0 },
        )
        .timed(5.0, 20.0)],
    };
    let mut b = bench("kept-visits", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    let figures = |reads: &[plan::until::Read]| -> Vec<(Option<f64>, Option<f64>)> {
        (reads.iter())
            .map(|r| (r.amplitude_deg, r.rate_s_per_day))
            .collect()
    };
    // The same visits read afresh from the run's whole log.
    let afresh = |b: &Bench| -> Vec<(Option<f64>, Option<f64>)> {
        let (log, _, breaks) = b.app.reserve_inputs().unwrap();
        let settled = b.app.bench.recording.live.as_ref().unwrap().final_s();
        let c = b.app.bench.test.reserve.as_ref().unwrap();
        (c.cycle.as_ref().unwrap().visits().iter())
            .filter_map(|v| Some((v.measure_from_s, v.to_s?)))
            .filter(|&(_, to)| to <= settled)
            .map(|(from, to)| {
                let masked = &b.app.bench.take.masked;
                let before: Vec<_> = (breaks.iter().copied())
                    .filter(|k| k.audio_s < to)
                    .collect();
                let m = timegrapher_core::session::measure_masked(
                    &log, None, &before, masked, from, to,
                );
                (m.amplitude_deg, m.rate_s_per_day)
            })
            .collect()
    };

    hear_run(&mut b, 60, 0, T0);
    let first = figures(&b.app.plan_reads(T0 + 60.0));
    assert!(first.len() >= 2, "{first:?}");
    assert!(first.iter().all(|f| f.0.is_some() && f.1.is_some()));
    assert_eq!(first, afresh(&b));

    b.app.bench.recording.clock = Some(clockstore::DeviceClock {
        device: "syn".into(),
        id: None,
        port: None,
        ppm: 50.0,
        ppm_sd: None,
        span_s: 600.0,
        measured_utc: "2026-12-09T09:00:00Z".into(),
        source: "measure".into(),
    });
    assert!(b.app.reserve_inputs().unwrap().1.is_some(), "on a clock");
    hear_run(&mut b, 60, 0, T0 + 60.0);
    let later = figures(&b.app.plan_reads(T0 + 120.0));
    assert!(later.len() > first.len(), "{later:?}");
    let switched = |b: &Bench| {
        b.app
            .bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .template_switch_s()
    };
    assert!(switched(&b).is_some_and(|s| s > 60.0), "{:?}", switched(&b));
    assert_eq!(later, afresh(&b), "the clock steps none");

    b.app.set_lift(40.0);
    let relifted = figures(&b.app.plan_reads(T0 + 120.0));
    assert_eq!(relifted, afresh(&b));
    assert!(relifted.iter().zip(&later).all(|(a, b)| a.0 != b.0));
}

/// A visit that ended just before its step did is read too: its last
/// beats may still be timed again while the sound goes on, and are final
/// once the input has closed (Vernon 405 on #3600).
#[test]
fn a_visit_that_ends_as_its_step_does_is_read() {
    let chosen = ["CH", "6H"].map(String::from).to_vec();
    let plan = Plan {
        name: "Last".into(),
        steps: vec![
            Step::cycle(RunDownPositions::Chosen(chosen), plan::Until::Continue).timed(5.0, 20.0),
        ],
    };
    let mut b = bench("last-read", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    let closed = |b: &Bench| {
        // None until the stand's first answer is taken in.
        let visits = b.app.reserve_visits().unwrap_or_default();
        visits.iter().filter(|v| v.to_s.is_some()).count()
    };
    let heard = (0..90).any(|_| {
        hear_run(&mut b, 1, 0, T0);
        closed(&b) == 2
    });
    assert!(heard, "two visits never ended");
    let read = b.app.plan_reads(T0).len();
    assert_eq!(read, 1, "the second waits for its last beats");
    b.app.plan_continue();
    b.until_within(T0, "the cycle kept its take", 120, |a| {
        (a.bench.test.plan_run.as_ref()).is_some_and(|r| r.run.steps[0].take.is_some())
    });
    let reads = &b.app.bench.test.plan_run.as_ref().unwrap().reads;
    let whole: Vec<_> = reads.iter().map(|r| (r.position, r.whole)).collect();
    assert_eq!(whole, [(CorePosition::CH, true), (CorePosition::H6, true)]);
}

/// A waiting plan's last take moved to another watch leaves the plan its
/// own: the station, on show or not, reads that take again, and the next
/// step's take is still the plan's watch's (Vernon 411 on #3663).
#[test]
fn a_waiting_plan_keeps_its_watch_when_its_last_take_is_moved() {
    for hidden in [false, true] {
        let mut b = waiting_a_day(&format!("moved-take-{hidden}"));
        let Ok(Some(lib)) = &mut b.app.library else {
            panic!("a library");
        };
        let mut w = lib.find("W").unwrap().watch.clone();
        (w.lift, w.bph) = (Some(46.0), Some(21_600));
        lib.update(&w).unwrap();
        let mut s = library::Watch::new("Seiko");
        (s.lift, s.bph) = (Some(53.0), Some(28_800));
        lib.add(&s).unwrap();
        let seiko = lib.find("Seiko").unwrap().watch.id.clone();
        if hidden {
            b.app.stations.push(Default::default());
            let i = b.app.add_bench(1).expect("a second station's tab");
            b.app.show_bench(i);
        }
        let run = |a: &mut TimegrapherApp| a.bench.test.plan_run.as_ref().unwrap().run.clone();
        let first = b.app.with_bench(0, run).unwrap().steps[0].take.clone();
        let takes = b.watch_dir.join(library::TAKES);
        let first = takes.join(first.unwrap());
        let toml = first.join("session.toml");
        let text = std::fs::read_to_string(&toml).unwrap();
        let no_clock = |l: &&str| !l.starts_with("clock");
        let text: Vec<_> = text.lines().filter(no_clock).collect();
        std::fs::write(&toml, text.join("\n")).unwrap();
        // Sound to read again: the test's was stopped as it began.
        drop(crate::app::tests::opened_recording(
            &first,
            "audio-001.wav",
            10.0,
        ));
        b.app.move_take(&first, &seiko);
        let read = b.app.with_bench(0, |a| a.bench.recording.batch.is_some());
        assert_eq!(read, Some(true), "hidden {hidden}: {:?}", b.app.message);

        // Put back, as a step with no take to compare with stops the plan.
        std::fs::create_dir_all(&first).unwrap();
        std::fs::write(first.join("session.toml"), text.join("\n")).unwrap();
        std::fs::write(first.join(guided::RESULTS_FILE), full_wind(T0).to_json()).unwrap();
        let due = T0 + 24.0 * H;
        CLOCK.with(|c| c.set(Some(due)));
        end_day_after(&mut b, 0, due);
        let take = b.app.with_bench(0, run).unwrap().steps[1].take.clone();
        let (m, _) = read_manifest(&takes.join(take.unwrap())).unwrap().unwrap();
        assert_eq!(m.watch.as_deref(), Some("W"), "hidden {hidden}");
        assert_eq!((m.lift, m.bph), (Some(46.0), None));
        let _ = std::fs::remove_dir_all(&b.base);
    }
}

/// The run file on `b`'s bench, unreadable as a full disk leaves it
/// unwritable: what it held, to put back.
fn run_file_out(b: &Bench) -> (PathBuf, String) {
    let path = b.app.bench.test.plan_run.as_ref().unwrap().path.clone();
    let held = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, "{").unwrap();
    (path, held)
}

/// A plan stopped while its run file couldn't be written stays stopped
/// through an E-STOP and All Clear, and the file has the stop, at its own
/// time, a minute on, as a new plan is set up or as the app quits (#3867).
#[test]
fn a_stop_that_couldnt_be_written_stays_and_is_written_later() {
    for way in ["minute", "new test", "quit"] {
        let mut b = waiting_a_day(&format!("stop-later-{way}"));
        let (path, held) = run_file_out(&b);
        b.app.stop_plan_at(T0 + H);
        let at = b.run().stopped.clone().expect("stopped here");
        std::fs::write(&path, held).unwrap();
        b.app.plan_hold(T0 + 2.0 * H);
        assert!(b.run().stopped.is_some() && !b.run().holding());
        b.app.plan_unhold(T0 + 2.0 * H, 10.0);
        b.app.plan_tick_at(T0 + 25.0 * H);
        assert!(!b.app.plan_running_at(T0 + 25.0 * H));
        assert!(!b.app.guided_running() && !b.app.opening_input());
        assert_eq!(store::load_run(&path).unwrap().stopped, None);
        let wait = b.app.stop_retry_in().expect("tried again");
        assert!(wait <= STREAM_RETRY && b.app.repaint_every().is_some());

        match way {
            "new test" => b.app.new_take(NewTake::TestPlan, false),
            "quit" => b.app.bench_exit(true),
            _ => {
                a_minute_on(&mut b, T0 + 25.0 * H);
                assert_eq!(b.app.stop_retry_in(), None);
            }
        }
        let run = store::load_run(&path).unwrap();
        assert_eq!(run.stopped, Some(at), "{way}");
        assert!(!run.holding());
    }
}

/// The next tick at `now`, a minute after the stop was last tried.
fn a_minute_on(b: &mut Bench, now: f64) {
    let r = b.app.bench.test.plan_run.as_mut().unwrap();
    *r.stop_unwritten.as_mut().unwrap() -= STREAM_RETRY;
    b.app.plan_tick_at(now);
}

/// The stop written later names the take of the step it stopped, as one
/// written at once does (#3867).
#[test]
fn a_stop_written_later_names_the_steps_take() {
    let mut b = bench("stop-later-take", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    b.hear_a_second();
    let (path, held) = run_file_out(&b);
    b.app.stop_plan_at(T0 + 60.0);
    b.until(T0 + 60.0, "noted here", |a| a.stop_retry_in().is_some());
    std::fs::write(&path, held).unwrap();
    // A new take on the Bench since: the step's is still named.
    b.app.new_session();
    // Not into a Watches folder being moved.
    let (_tx, rx) = std::sync::mpsc::channel();
    b.app.library_moving = Some((b.base.join("moved"), rx));
    a_minute_on(&mut b, T0 + 120.0);
    b.app.write_stop_again();
    assert_eq!(store::load_run(&path).unwrap().stopped, None);
    b.app.library_moving = None;
    a_minute_on(&mut b, T0 + 180.0);
    let run = store::load_run(&path).unwrap();
    assert!(run.stopped.is_some());
    let take = run.steps[0].take.as_ref().expect("the step's take");
    assert!(b.watch_dir.join(library::TAKES).join(take).is_dir());
}

/// Where the run's file says it was stopped meanwhile, by another copy of
/// the app or the command line, that stop stands and nothing is tried again
/// (Vernon 405 on #3963).
#[test]
fn a_stop_not_written_yields_to_one_in_the_file() {
    let mut b = waiting_a_day("stop-elsewhere");
    let (path, held) = run_file_out(&b);
    b.app.stop_plan_at(T0 + 2.0 * H);
    let ours = b.run().stopped.clone().expect("stopped here");
    std::fs::write(&path, held).unwrap();
    let theirs = utc_of(T0 + H);
    store::update_run(&path, |run| run.stop(&theirs, None)).unwrap();
    assert_ne!(ours, theirs);
    a_minute_on(&mut b, T0 + 3.0 * H);
    assert_eq!(b.run().stopped, Some(theirs.clone()));
    assert_eq!(b.app.stop_retry_in(), None);
    assert_eq!(store::load_run(&path).unwrap().stopped, Some(theirs));
}

/// The pane says why a plan stopped though its stop couldn't be written
/// either: the recording failing on a full disk, and a step's end that
/// couldn't be noted (#3868).
#[test]
fn the_pane_says_why_a_plan_stopped_with_the_disk_full() {
    let why = |b: &Bench| {
        let rows = b.app.running_rows_at(T0 + H).unwrap();
        rows.stopped_why.expect("the pane says why")
    };
    let mut b = bench("why-recording", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    run_file_out(&b);
    b.app.recording_failed("no space left on device".into());
    b.until(T0 + 60.0, "the plan stopped", |a| !a.plan_running_at(T0));
    b.until(T0 + 60.0, "noted here", |a| a.stop_retry_in().is_some());
    let said = why(&b);
    assert!(said.starts_with("The plan stopped\n"), "{said}");
    assert!(said.contains("no space left on device"), "{said}");
    let message = b.app.message.clone().unwrap().0;
    assert!(message.starts_with(&said), "{message}");
    let unnoted = "\nCouldn't note that the plan stopped: ";
    assert!(message.contains(unnoted), "{message}");
    // The take's save is said under both.
    b.app.done_msg("Saved it".into());
    let after = b.app.message.clone().unwrap().0;
    assert_eq!(after, format!("{message}\nSaved it"));

    let mut b = bench("why-note", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    run_file_out(&b);
    b.app.stop_test();
    b.until(T0 + 60.0, "noted here", |a| a.stop_retry_in().is_some());
    let said = why(&b);
    let first = "The plan stopped\nCouldn't note the plan's step 1: ";
    assert!(said.starts_with(first), "{said}");
    assert!(!said.contains("plan-runs"), "why, not the file: {said}");

    // A step's beginning that couldn't be noted.
    let mut b = waiting_a_day("why-begin");
    run_file_out(&b);
    b.app.plan_tick_at(T0 + 25.0 * H);
    let said = why(&b);
    let second = "The plan stopped\nCouldn't note the plan's step 2: ";
    assert!(said.starts_with(second), "{said}");
}

/// The pane's heading and the status bar call the watch by its name now,
/// renamed while its plan runs (#3871).
#[test]
fn a_running_plan_names_its_watch_as_it_is_called_now() {
    let mut b = waiting_a_day("renamed");
    let Ok(Some(lib)) = &mut b.app.library else {
        panic!("a library");
    };
    let mut w = lib.find("W").unwrap().watch.clone();
    w.name = "Seiko 5".into();
    lib.update(&w).unwrap();
    let title = b.app.running_rows_at(T0 + H).unwrap().title;
    assert!(title.contains("Seiko 5"), "{title}");
    let status = b.app.plan_status().unwrap();
    assert!(status.contains(" · Seiko 5 · "), "{status}");
}

/// The Plan menu names the plan running though it was deleted meanwhile;
/// stopped, the one New Test would set up (#3871).
#[test]
fn the_plan_menu_names_the_plan_running_after_it_is_deleted() {
    let other = Plan {
        name: "Aardvark".into(),
        ..four_steps()
    };
    let mut b = bench("deleted", &[four_steps(), other]);
    b.app.start_plan_at(T0);
    let menu = |b: &Bench| b.app.plan_menu_text().unwrap();
    assert_eq!(menu(&b), "Bench Check");
    b.app.plans.change("", |s| Ok(s.remove("Bench Check")));
    assert_eq!(b.app.plans.list().len(), 1);
    assert_eq!(menu(&b), "Bench Check");
    b.app.stop_plan_at(T0 + 60.0);
    b.until(T0 + 60.0, "stopped", |a| !a.plan_running());
    assert_eq!(menu(&b), "Aardvark");
}

/// A Cycle kept as its analysis alone names its take in the run, by the
/// time it ends and by Stop Plan, and the next step waits until it is
/// written (#3875).
#[test]
fn a_cycle_kept_as_its_analysis_alone_names_its_take() {
    for stop in [false, true] {
        let mut b = bench(&format!("analysis-{stop}"), &[six_for(1.0)]);
        b.app.bench.test.reserve_keep_sound = false;
        b.app.start_plan_at(T0);
        b.until(T0, "the cycle began", |a| a.reserve_running());
        hear_run(&mut b, 70, 0, T0);
        assert!(b.app.kept_running(), "no sound written");
        let now = T0 + if stop { 60.0 } else { H };
        if stop {
            b.app.stop_plan_at(now);
        }
        // The write is taken in by the listening thread, as with no frames.
        let began = Instant::now();
        let over = |a: &TimegrapherApp| {
            let run = &a.bench.test.plan_run.as_ref().unwrap().run;
            run.stopped.is_some() || run.steps[0].ended.is_some()
        };
        CLOCK.with(|c| c.set(Some(now)));
        while !over(&b.app) {
            assert!(began.elapsed().as_secs() < 120, "{:?}", b.app.message);
            b.app.pump();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let take = b.run().steps[0].take.clone().expect("its take named");
        let dir = b.watch_dir.join(library::TAKES).join(take);
        assert!(timegrapher_core::analysis_take::is_analysis_only(&dir));
        assert_eq!(b.kept_take(0).step, 1);
        assert_eq!(b.run().stopped.is_some(), stop);
    }
}

/// A test plan stopped before any sound came leaves no take in the watch
/// and says nothing of one: its first step a Positions Test, or a Cycle
/// with its sound or its analysis alone kept (#3861).
#[test]
fn a_plan_stopped_before_any_sound_leaves_no_take() {
    let ways = [
        ("sound-test", four_steps(), true),
        ("sound-cycle", six_for(1.0), true),
        ("sound-analysis", six_for(1.0), false),
    ];
    for (tag, plan, keep_sound) in ways {
        let mut b = bench(tag, &[plan]);
        b.app.bench.test.reserve_keep_sound = keep_sound;
        b.app.start_plan_at(T0);
        b.until(T0, "listening", |a| {
            a.running() && (a.guided_running() || a.reserve_running())
        });
        b.app.message = None;
        // A run-down says it waits for sound, and that it carries on.
        b.app.waits_out(4.0);
        b.app.stop_plan_at(T0 + 1.0);
        b.until(T0 + 1.0, "stopped", |a| {
            a.bench
                .test
                .plan_run
                .as_ref()
                .unwrap()
                .run
                .stopped
                .is_some()
        });
        assert_eq!(takes_kept(&b), 0, "{tag}");
        assert_eq!(b.run().steps[0].take, None, "{tag}");
        let said = b.app.message.clone();
        assert_eq!(said, None, "{tag}");
        assert!(
            !b.app.kept_running() && !b.app.needs_save_confirmation(),
            "{tag}"
        );
    }
}

/// A plan's Dynamic Poise step puts the Position card at 10 for its own
/// stops, and the card's own 6 is back once it ends or Stop Plan stops it,
/// kept in the settings meanwhile. A press on 6 | 10 during a step is kept
/// past it (#3871).
#[test]
fn the_cards_6_is_back_after_a_plans_dynamic_poise_step() {
    let step = super::super::plan_cards::kinds((5.0, 20.0))
        .into_iter()
        .find(|s| matches!(s, Step::DynamicPoise { .. }))
        .unwrap();
    let plan = Plan {
        name: "Poise".into(),
        steps: vec![step],
    };
    let started = |name: &str| {
        let mut b = bench(name, std::slice::from_ref(&plan));
        assert!(!b.app.bench.test.ten_positions, "at 6 before");
        b.app.start_plan_at(T0);
        b.until(T0, "the test began", |a| a.guided_running());
        assert!(b.app.bench.test.ten_positions, "at 10 for its stops");
        assert!(!b.app.settings().ten_positions, "6 is what is kept");
        b
    };
    let mut b = started("poise-six");
    b.app.add_take_bench(Path::new("a take"));
    let tab = &b.app.hidden.last().unwrap().test;
    assert!(!tab.ten_positions, "a new tab opens at 6");
    b.end_test(0, T0 + 600.0);
    assert!(!b.app.bench.test.ten_positions, "6 is back");
    b.app.bench.test.ten_positions = true;
    assert!(b.app.settings().ten_positions, "its own again");

    let mut b = started("poise-six-stopped");
    b.hear_a_second();
    b.app.stop_plan_at(T0 + 60.0);
    b.until(T0 + 60.0, "the plan stopped", |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    assert!(!b.app.bench.test.ten_positions, "6 is back");

    let mut b = started("poise-ten");
    b.app.bench.test.ten_positions = false;
    click_word(&mut b.app, "10", |a, ui| a.position_card(ui, false));
    assert!(b.app.settings().ten_positions);
    b.end_test(0, T0 + 600.0);
    assert!(b.app.bench.test.ten_positions, "10, as pressed");
}

/// Nor does one whose app quits before any sound came (#3861).
#[test]
fn a_plan_quit_before_any_sound_leaves_no_take() {
    let mut b = bench("quit-no-sound", &[four_steps()]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening", |a| a.running() && a.guided_running());
    b.app.bench_exit(true);
    assert_eq!(takes_kept(&b), 0);
}

/// A Cycle whose time is over with no sound at all isn't done: the plan
/// stops, saying why (Walter 297 on #3861).
#[test]
fn a_cycle_that_heard_no_sound_stops_the_plan() {
    let mut b = bench("cycle-no-sound", &[six_for(1.0)]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "settling", |a| a.settling_left().is_some());
    b.app.bench.recording.audio_at = None;
    b.app.bench.recording.opened_at -= std::time::Duration::from_secs(4);
    b.until(T0 + H, "the plan stopped", |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .stopped_why()
            .is_some()
    });
    let run = b.run();
    assert!(run.stopped.is_some() && run.steps[0].ended.is_none());
    assert_eq!(takes_kept(&b), 0);
    // The input was open, and silent.
    let why = b.app.running_rows_at(T0 + H).unwrap().stopped_why.unwrap();
    assert_eq!(
        why,
        "The plan stopped\nNo sound is arriving from this input."
    );
    let ending = b.app.bench.test.reserve.as_ref().unwrap().ending;
    assert_eq!(ending, Some(Ending::InputFailed));
    // The cards wait for nothing to settle.
    assert_eq!(b.app.waiting(None).unwrap().0, "No Beats Heard");
}

/// How many takes the watch's folder holds.
fn takes_kept(b: &Bench) -> usize {
    let takes = b.watch_dir.join(library::TAKES);
    std::fs::read_dir(takes).map_or(0, Iterator::count)
}

#[path = "plan_slip_tests.rs"]
mod slip;

#[path = "plan_again_tests.rs"]
mod again_tests;

/// A Cycle's visits heard with half the watch's rate locked on to, one of
/// its sides lost, read no rate, and those before keep theirs (#4081).
#[test]
fn a_cycles_visits_heard_at_another_rate_read_none() {
    let chosen = ["CH", "6H"].map(String::from).to_vec();
    let until = plan::Until::VerticalsAtOrUnder { deg: 100.0 };
    let plan = Plan {
        name: "Side lost".into(),
        steps: vec![Step::cycle(RunDownPositions::Chosen(chosen), until).timed(5.0, 20.0)],
    };
    let mut b = bench("side-lost", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    let tx = b.input.clone().expect("the cycle's input");
    let mut heard = Vec::new();
    for (duration_s, odd_gains) in [(150.0, None), (120.0, Some([0.0; 3]))] {
        let cfg = SynthConfig {
            duration_s,
            odd_gains,
            ..Default::default()
        };
        heard.extend(generate(&cfg, |_| 280.0, |_| 0.0).samples);
    }
    for (k, chunk) in heard.chunks(48_000).enumerate() {
        let at = b.clock + std::time::Duration::from_secs(k as u64);
        let samples = chunk.to_vec();
        let block = timegrapher_core::capture::Block { samples, at };
        tx.send(Event::Audio(block)).unwrap();
        let to = b.app.heard_s() + 0.9;
        for _ in 0..500 {
            b.app.poll_for(std::time::Duration::from_millis(50));
            if b.app.heard_s() >= to {
                break;
            }
        }
        b.app.bench.recording.audio_at = Some(Instant::now());
        b.app.reserve_follow();
        b.app.plan_tick_at(T0 + k as f64);
    }
    let reads = b.app.plan_reads(T0 + 270.0);
    let rates: Vec<_> = reads.iter().map(|r| r.rate_s_per_day).collect();
    let near = |r: &f64| (r - 5.0).abs() < 0.5;
    assert!(rates[0].as_ref().is_some_and(near), "{rates:?}");
    assert!(rates.iter().flatten().all(near), "{rates:?}");
    assert_eq!(rates.last(), Some(&None), "{rates:?}");
}

/// While a plan's 24 Hours After step is to come, its Full Wind test's take
/// can't be moved or deleted, and the menu says why; once the plan is
/// stopped it can (#4242).
#[test]
fn a_take_a_waiting_plan_needs_cant_be_moved_or_deleted() {
    use crate::watches::{self, hover_tests::menu_after, TakeAction, PLAN_NEEDS};
    let mut b = held_full_kept("needs-take", T0 + 12.0 * H);
    let full = b.run().steps[1].take.clone().unwrap();
    for stopped in [false, true] {
        if stopped {
            b.app.stop_plan_at(T0 + 13.0 * H);
        }
        let running = b.app.plans_running(T0 + 13.0 * H);
        assert_eq!(running.is_empty(), stopped);
        let e = b.app.open_watch().unwrap();
        assert_eq!(e.takes[0].name, full);
        let readings = Default::default();
        let cx = watches::TakesContext {
            others: &[],
            writable: true,
            keeping: None,
            unsorted: false,
            picked: None,
            also: &[],
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &watches::NO_PLANS_OPEN,
            plans_running: &running,
            reports: &[],
            now_unix: T0 + 13.0 * H,
        };
        for item in ["Move To", "Delete…"] {
            let (_, texts) = menu_after(e, &cx, item, false);
            let says = texts.iter().any(|t| t == PLAN_NEEDS);
            assert_eq!(says, !stopped, "{item}: {texts:?}");
        }
        let delete = TakeAction::Delete(e.take_dir(&e.takes[0]));
        let (act, _) = menu_after(e, &cx, "Delete…", true);
        assert_eq!(act, stopped.then_some(delete));
    }
}

/// A step listens at the beat rate the plan's take before it was read at,
/// though the watch was given another while the plan waited (#4243).
#[test]
fn a_plans_step_keeps_the_beat_rate_of_the_take_before_it() {
    for set in [None, Some(28_800)] {
        let mut b = waiting_a_day_at(&format!("keeps-rate-{set:?}"), set);
        give_rate(&mut b, Some(18_000));
        b.app.plan_tick_at(T0 + 24.0 * H);
        b.until(T0 + 24.0 * H, "the 24 h test began", |a| a.guided_running());
        assert_eq!(b.app.bench.take.bph, set);
        let _ = std::fs::remove_dir_all(&b.base);
    }
}

/// A plan on Auto stays on Auto though its test heard the watch, whose rate
/// that test's session file gives (#2375, Felix 91 on #4341). One picked on
/// the test's own take since is the next step's.
#[test]
fn a_plan_on_auto_stays_on_auto_once_a_test_heard_the_watch() {
    for picked in [None, Some(18_000)] {
        let steps = [Wind::FullWind, Wind::DayAfter].map(Step::positions_test);
        let plan = Plan {
            name: "Two Halves".into(),
            steps: steps.to_vec(),
        };
        let mut b = bench(&format!("stays-auto-{picked:?}"), &[plan]);
        b.app.start_plan_at(T0);
        b.until(T0, "the test began", |a| a.guided_running());
        hear_until(&mut b, 45, T0, |_| false);
        b.app.stop_test();
        b.until(T0 + 600.0, "the step ended", |a| {
            let r = a.bench.test.plan_run.as_ref().unwrap();
            r.run.steps[0].ended.is_some()
        });
        b.input = None;
        let take = b.run().steps[0].take.clone().unwrap();
        let dir = b.watch_dir.join(library::TAKES).join(take);
        let (m, _) = read_manifest(&dir).unwrap().unwrap();
        assert_eq!(m.bph, Some(21_600), "the rate heard");
        std::fs::write(dir.join(guided::RESULTS_FILE), full_wind(T0).to_json()).unwrap();
        if let Some(bph) = picked {
            let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
            let text = text.replace("bph = 21600", &format!("bph = {bph}"));
            std::fs::write(dir.join(MANIFEST), text).unwrap();
        }
        b.app.plan_tick_at(T0 + 24.0 * H);
        b.until(T0 + 24.0 * H, "the 24 h test began", |a| a.guided_running());
        assert_eq!(b.app.bench.take.bph, picked);
        let _ = std::fs::remove_dir_all(&b.base);
    }
}

/// The rate is the last take's of the run, never that of another run's take
/// in its place (Vernon 418 on #4341).
#[test]
fn a_plans_rate_is_from_its_own_last_take() {
    let b = held_full_kept("own-last-take", T0 + 12.0 * H);
    let run = b.run();
    let edit = |step: usize, to: &dyn Fn(String) -> String| {
        let take = run.steps[step].take.as_deref().unwrap();
        let at = b.watch_dir.join(library::TAKES).join(take).join(MANIFEST);
        std::fs::write(&at, to(std::fs::read_to_string(&at).unwrap())).unwrap();
    };
    edit(0, &|text| format!("bph = 18000\n{text}"));
    edit(1, &|text| format!("bph = 21600\n{text}"));
    assert_eq!(b.app.plan_bph(2), Some(Some(21_600)));
    edit(1, &|text| text.replace(run.id(), "0f0f0f0f0f0f0f0f"));
    assert_eq!(b.app.plan_bph(2), Some(Some(18_000)));
    let _ = std::fs::remove_dir_all(&b.base);
}
