//! Running a test plan (#3062, A4), headless, with a stand of the test's
//! own in place of the station's: Start Plan starts it on the watch
//! picked; a Full Wind Positions Test, a Dynamic Poise, a Hold a Position
//! and a 24 Hours After Positions Test run in turn, each keeping its own
//! take with the watch, its session file naming the run; the 24 Hours
//! After step waits for its time; Stop Plan keeps the take under way.

use super::*;
use crate::app::stand_turn::tests::{
    open_fakes, open_fakes_failing_at, open_fakes_holding, Log, OPENER,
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
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::DynamicPoise { stops: 8 },
            Step::HoldAPosition {
                position: "CL".into(),
                for_s: Some(H),
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
        ],
    }
}

/// A bench with watch "W" picked, a stand on its station, `plans` kept
/// and the first set up, and every stand opened on this thread one of
/// the test's own, noting to the log given back. Its folder goes at the
/// end of the test.
pub(in crate::app) struct Bench {
    pub(in crate::app) app: TimegrapherApp,
    log: Log,
    pub(in crate::app) base: PathBuf,
    pub(in crate::app) watch_dir: PathBuf,
    /// The input of the take listening, held open while it listens, and
    /// how many have opened.
    pub(in crate::app) input: Option<std::sync::mpsc::Sender<Event>>,
    opened: usize,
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
    app.plans = test_plan_pane::Plans::at(Some(plans_at));
    let stand: StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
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
    }
}

impl Bench {
    /// Frames at `now`, the sound taken in, until `done` holds: an input
    /// opening for a step's take opens on one of the test's own.
    pub(in crate::app) fn until(
        &mut self,
        now: f64,
        what: &str,
        done: impl Fn(&TimegrapherApp) -> bool,
    ) {
        self.until_within(now, what, 10, done);
    }

    /// [`Self::until`] waiting up to `cap_s` seconds of wall clock: a
    /// run-down's take is minutes of sound, and its save can take longer
    /// than 10 s on a busy machine (Felix 48 on #3114).
    fn until_within(
        &mut self,
        now: f64,
        what: &str,
        cap_s: u64,
        done: impl Fn(&TimegrapherApp) -> bool,
    ) {
        CLOCK.with(|c| c.set(Some(now)));
        let began = std::time::Instant::now();
        while !done(&self.app) {
            if self.app.opening_input() {
                self.opened += 1;
                let (capture, tx) = quiet_input(&self.base.join(format!("input-{}", self.opened)));
                self.app.opened_with(capture);
                self.input = Some(tx);
            }
            assert!(
                began.elapsed() < std::time::Duration::from_secs(cap_s),
                "{what}: never; {:?}",
                self.app.message
            );
            self.app.poll();
            self.app.plan_tick_at(now);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    pub(in crate::app) fn run(&self) -> &timegrapher_core::plan::Run {
        &self.app.bench.test.plan_run.as_ref().unwrap().run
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
        self.app.stop_test();
        self.until(now, "the step ended", |a| {
            let r = &a.bench.test.plan_run.as_ref().unwrap().run;
            r.steps[i].take.is_some()
        });
        self.input = None;
    }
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
    b.until(held_from, "listening in CL", |a| a.running());
    assert_eq!(b.turns().last(), Some(&turn(Position::CrownLeft)));
    assert_eq!(b.app.bench.take.position, Position::CrownLeft);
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
        stops: Vec::new(),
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

/// Start Plan is greyed, saying why: with no stand, and with no watch
/// picked to keep the takes with. A Dynamic Poise of 12 or 16 stops runs
/// (#3062, step A2), so it greys nothing.
#[test]
fn start_plan_says_why_it_cant_start() {
    let mut down = four_steps();
    down.steps.push(Step::DynamicPoise { stops: 12 });
    let mut b = bench("why", &[down]);
    assert_eq!(b.app.start_plan_why_not().as_deref(), None);
    b.app.plans.kept.as_mut().unwrap().plans[0] = four_steps();
    assert_eq!(b.app.start_plan_why_not().as_deref(), None);
    b.app.watches_view.watch_open = None;
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some(plan_run::NEEDS_WATCH)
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

/// Start Plan is greyed for a stand picked but not set up, and for one
/// set up by Teach, each hover saying which in core's words; greyed, it
/// starts nothing; set up, it starts (#3107). A fault in the plan's own
/// content comes first: a Run Down cycling My List with no named
/// position on a taught stand says My List's (Hugh 175 on #3129).
#[test]
fn start_plan_is_greyed_for_a_stand_that_cant_turn_the_watch() {
    use crate::app::stand_turn::tests::UNREADY;
    use timegrapher_core::plan::words;
    use timegrapher_core::stand::turn::Unready;
    let mut b = bench("unready", &[four_steps()]);
    for (why, hover) in [
        (Unready::NotSetUp, words::STAND_NOT_SET_UP),
        (Unready::Taught, words::STAND_TAUGHT),
    ] {
        UNREADY.with(|u| u.set(Some(why)));
        assert_eq!(b.app.start_plan_why_not().as_deref(), Some(hover));
        b.app.start_plan_at(T0);
        assert!(b.app.bench.test.plan_run.is_none(), "{why:?}");
    }
    UNREADY.with(|u| u.set(None));
    assert_eq!(b.app.start_plan_why_not().as_deref(), None);
    b.app.start_plan_at(T0);
    assert!(b.app.bench.test.plan_run.is_some());
    let plan = Plan {
        name: "Dial Run".into(),
        steps: vec![Step::RunDown {
            positions: RunDownPositions::CycleList,
        }],
    };
    let mut b = bench("unready-list", &[plan]);
    b.app.bench.test.positions_list = guided::List::Mine;
    b.app.my_list.stops = vec![timegrapher_core::stop::Stop::Position(
        timegrapher_core::session::Position::at_quarters(1),
    )];
    UNREADY.with(|u| u.set(Some(Unready::Taught)));
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some("My List has no named position for the stand to turn the watch to")
    );
    UNREADY.with(|u| u.set(None));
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
    // The step under way: ▶, how far through it is of its length, and a
    // bar; the rest after the step before, or due 24 h after the wind.
    assert_eq!(rows.rows[0].mark, Some("▶"));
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

/// A Hold Dial Up for 12 h, then the Full Wind test, then 24 Hours After
/// (Norm 190 on #3095): run until the 24 h step is due, the Full Wind
/// test's results kept beside its take as begun at `full_began`.
fn held_then_full(tag: &str, full_began: f64) -> Bench {
    let plan = Plan {
        name: "Held First".into(),
        steps: vec![
            Step::HoldAPosition {
                position: "DU".into(),
                for_s: Some(12.0 * H),
            },
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
        ],
    };
    let mut b = bench(tag, &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening in DU", |a| a.running());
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
    b.app.plan_tick_at(T0 + 24.0 * H);
    b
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

/// Start Plan is greyed for a 24 Hours After step with no Full Wind test
/// before it, after the stand and before a step this build doesn't run
/// (Hugh 160 on #3095).
#[test]
fn start_plan_names_a_24_h_step_with_no_full_wind_before_it() {
    let lone = Plan {
        name: "Next Day".into(),
        steps: vec![
            Step::HoldAPosition {
                position: "DU".into(),
                for_s: Some(24.0 * H),
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
            Step::RunDown {
                positions: RunDownPositions::Current,
            },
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
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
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

    // A hold: the stand turns the watch, then its take won't open.
    let hold = Plan {
        name: "Held".into(),
        steps: vec![Step::HoldAPosition {
            position: "CL".into(),
            for_s: Some(H),
        }],
    };
    let mut b = bench("no-input-hold", &[hold]);
    b.app.start_plan_at(T0);
    opening_fails(&mut b, T0, "no such device");
    assert_eq!(b.turns(), [turn(Position::CrownLeft)]);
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
    p.steps.push(Step::RunDown {
        positions: RunDownPositions::CycleSix,
    });
    p
}

/// The watch heard (21,600 bph, 280°) for `ticks_s` seconds, then nothing
/// for `silent_s`, sent on the take's input a second at a time; after each
/// second the run's beats are read as the window reads them and the plan
/// ticks at `now`. Stops once the run has ended in the silence. Gives the
/// stand's turns as they stood when the silence began.
fn hear_run(b: &mut Bench, ticks_s: usize, silent_s: usize, now: f64) -> usize {
    let tx = b.input.clone().expect("the run-down's input");
    let cfg = SynthConfig {
        duration_s: ticks_s as f64,
        bph: 21_600,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let silence = vec![0.0f32; 48_000];
    let mut turns_at_silence = 0;
    for k in 0..ticks_s + silent_s {
        if k == ticks_s {
            turns_at_silence = b.turns().len();
        }
        let samples = ticks.chunks(48_000).nth(k).unwrap_or(&silence).to_vec();
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + k as u64);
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
        b.app.reserve_follow();
        b.app.plan_tick_at(now);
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
fn run_down_results(b: &Bench, i: usize) -> core_reserve::Results {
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
    b.app.set_positions_times(5.0, 20.0);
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
}

/// Hold delivery of a real Save As result until Stop Plan has returned.
/// The writer still uses the recorder's normal copy and install paths.
fn hold_run_down_save_as(
    b: &mut Bench,
    watch: &std::path::Path,
    fail: bool,
) -> (PathBuf, std::sync::mpsc::Sender<()>) {
    use std::fs;
    use timegrapher_core::take::{MANIFEST, RECORD};

    let parent = b.base.join("outside");
    let recorder = b.app.bench.session.recorder.as_mut().unwrap();
    let dest = recorder.claim_first_copy(&parent, "Export").unwrap();
    if fail {
        // The copy still names this take, but a directory at the
        // manifest's name makes the background install refuse it.
        fs::copy(watch.join(RECORD), dest.join(RECORD)).unwrap();
        fs::create_dir(dest.join(MANIFEST)).unwrap();
    }
    b.app.save_into(&parent);
    let mut saving = b.app.bench.keeping.saving.take().expect("Save As started");
    assert_eq!(saving.dest, dest);
    assert_eq!(saving.streamed, Streamed::No);
    assert_eq!(saving.secs, 17.0);
    // Complete disk I/O first so that closing the recorder cannot race
    // the copy. The bench still has its pending Save As until released.
    let result = saving.thread.join().unwrap();
    if fail {
        assert!(result.is_err(), "the obstructed export must fail");
    } else if let Err(e) = &result {
        panic!("the outside copy failed: {e}");
    }
    let (release, held) = std::sync::mpsc::channel();
    saving.thread = std::thread::spawn(move || {
        held.recv_timeout(std::time::Duration::from_secs(120))
            .expect("Stop Plan should not block the frame waiting for Save As");
        result
    });
    b.app.bench.keeping.saving = Some(saving);
    (dest, release)
}

/// Leave a final second of input waiting on a live Save As.
fn run_down_saving_as(
    tag: &str,
    fail: bool,
) -> (Bench, PathBuf, PathBuf, std::sync::mpsc::Sender<()>) {
    use timegrapher_core::recorder::sound_on_disk_s;

    let mut b = bench(tag, &[run_down_only()]);
    b.app.bench.test.reserve_keep_sound = true;
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 17, 0, T0);
    b.app.wait_for_save();
    let watch = b.app.bench.session.saved_to().unwrap().to_path_buf();
    assert_eq!(watch.parent().unwrap(), b.watch_dir.join(library::TAKES));
    let partial = sound_on_disk_s(&watch).expect("the streamed watch copy");
    assert!((5.0..=17.0).contains(&partial));
    let (dest, release) = hold_run_down_save_as(&mut b, &watch, fail);
    b.input
        .as_ref()
        .unwrap()
        .send(Event::Audio(timegrapher_core::capture::Block {
            samples: vec![0.0; 48_000],
            at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_017),
        }))
        .unwrap();
    (b, watch, dest, release)
}

/// The extra second waiting on the input belongs to Stop, not the earlier
/// Save As. The watch must receive it even if the outside copy fails.
fn stop_run_down_during_save_as(tag: &str, fail: bool) {
    use std::fs;
    use timegrapher_core::recorder::{in_use, sound_on_disk_s};
    use timegrapher_core::take::{MANIFEST, RECORD};

    let (mut b, watch, dest, release) = run_down_saving_as(tag, fail);
    let log = store::run_path(&b.watch_dir, b.run().id()).unwrap();
    let link = b.run().link(0);
    let stop = T0 + 18.0;
    b.app.stop_plan_at(stop);
    assert!(!b.app.running());
    assert!(b.app.plan_saving());
    assert!(store::load_run(&log).unwrap().stopped.is_none());
    release.send(()).unwrap();
    b.app.wait_for_save();
    if fail {
        assert!(dest.join(MANIFEST).is_dir());
        assert!(b.app.message.as_ref().is_some_and(|(_, bad)| *bad));
    } else {
        assert_eq!(sound_on_disk_s(&dest), Some(17.0));
    }

    // Poll the actual frame queue. Neither a test-only save nor another
    // Stop should be needed to install the final watch copy.
    b.until_within(stop + 1.0, "Stop Plan kept the watch's take", 120, |a| {
        a.bench
            .test
            .plan_run
            .as_ref()
            .unwrap()
            .run
            .stopped
            .is_some()
    });
    let kept = store::load_run(&log).unwrap();
    assert_eq!(kept.stopped, Some(utc_of(stop)));
    assert_eq!(
        kept.steps[0].take.as_deref(),
        watch.file_name().unwrap().to_str()
    );
    assert_eq!(b.kept_take(0), link);
    assert_eq!(b.app.bench.session.saved_to(), Some(watch.as_path()));
    let reserve = b.app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(reserve.saved.as_deref(), Some(watch.as_path()));
    assert_eq!(sound_on_disk_s(&watch), Some(18.0));
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(watch.join(RECORD)).unwrap()).unwrap();
    assert_eq!(record["duration_s"], 18.0);
    assert!(record.get("plan_checkpoint").is_none());
    let results = run_down_results(&b, 0);
    assert_eq!(results.ending, Ending::ByHand);
    assert!(results.cycle.is_some());
    assert!(!dest.join(core_reserve::FILE).exists());
    assert!(!in_use(&watch) && !in_use(&dest));
    assert!(!b.app.plan_saving());
}

#[test]
fn a_linked_run_down_stopped_during_save_as_finishes_in_its_watch() {
    stop_run_down_during_save_as("stop-during-save-as", false);
}

#[test]
fn a_linked_run_down_stopped_during_a_failed_save_as_still_finishes_in_its_watch() {
    stop_run_down_during_save_as("stop-during-failed-save-as", true);
}

/// A tab close or quit can arrive while the final watch update is
/// waiting on Save As. No frame follows to collect the writer or note Stop.
fn close_during_run_down_save_as(tag: &str, fail: bool, answered: bool) {
    use timegrapher_core::recorder::{in_use, sound_on_disk_s};
    use timegrapher_core::take::RECORD;

    let (mut b, watch, dest, release) = run_down_saving_as(tag, fail);
    let log = store::run_path(&b.watch_dir, b.run().id()).unwrap();
    let link = b.run().link(0);
    // Close drops a user's other asks, even one waiting before Stop.
    assert!(b
        .app
        .behind_save(|_| panic!("an unrelated ask ran at close")));
    let stop = T0 + 18.0;
    b.app.stop_plan_at(stop);
    assert!(!b.app.running() && b.app.plan_saving());
    release.send(()).unwrap();
    b.app.bench_exit(answered);
    if !fail {
        assert_eq!(sound_on_disk_s(&dest), Some(17.0));
    }
    assert!(!dest.join(core_reserve::FILE).exists());
    assert_eq!(sound_on_disk_s(&watch), Some(18.0));
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(watch.join(RECORD)).unwrap()).unwrap();
    assert!(record.get("plan_checkpoint").is_none());
    let kept = store::load_run(&log).unwrap();
    assert_eq!(kept.stopped, Some(utc_of(stop)));
    assert_eq!(
        kept.steps[0].take.as_deref(),
        watch.file_name().unwrap().to_str()
    );
    assert_eq!(b.kept_take(0), link);
    assert_eq!(run_down_results(&b, 0).ending, Ending::ByHand);
    assert!(!in_use(&watch) && !in_use(&dest));
    assert!(!b.app.plan_saving());
}

#[test]
fn closing_a_bench_keeps_the_stopped_run_down_after_save_as() {
    close_during_run_down_save_as("close-during-save-as", false, true);
}

#[test]
fn quitting_keeps_the_stopped_run_down_after_a_failed_save_as() {
    close_during_run_down_save_as("quit-during-failed-save-as", true, false);
}

/// A successful live export is no proof that the final write into the
/// watch succeeded. Keep trying that watch or keep the sound at Close.
fn refused_run_down_watch_save(tag: &str, close: bool) {
    use timegrapher_core::recorder::{in_use, sound_on_disk_s};
    let (mut b, watch, dest, release) = run_down_saving_as(tag, false);
    let log = store::run_path(&b.watch_dir, b.run().id()).unwrap();
    let live = b
        .app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .dir()
        .to_path_buf();
    let blocked = watch.join(core_reserve::FILE);
    std::fs::create_dir(&blocked).unwrap();
    let stop = T0 + 18.0;
    b.app.stop_plan_at(stop);
    release.send(()).unwrap();
    if close {
        b.app.bench_exit(true);
        assert_eq!(
            sound_on_disk_s(&live),
            Some(18.0),
            "last second recoverable"
        );
        assert!(!in_use(&watch) && !in_use(&live));
        assert!(store::load_run(&log).unwrap().stopped.is_none());
    } else {
        b.app.wait_for_save();
        b.app.run_after_save();
        b.app.wait_for_save();
        b.app.poll();
        assert!(b.app.message.as_ref().is_some_and(|m| m.1));
        assert!(b.app.bench.test.reserve.as_ref().unwrap().saved.is_none());
        assert!(store::load_run(&log).unwrap().stopped.is_none());
        assert!(b.app.plan_saving(), "still owes the watch its take");
        std::fs::remove_dir(&blocked).unwrap();
        b.app.save_again();
        b.until(stop + 1.0, "the watch saved on retry", |a| !a.plan_saving());
        let kept = store::load_run(&log).unwrap();
        assert_eq!(kept.stopped, Some(utc_of(stop)));
        assert_eq!(
            kept.steps[0].take.as_deref(),
            watch.file_name().unwrap().to_str()
        );
        assert_eq!(sound_on_disk_s(&watch), Some(18.0));
        assert!(watch.join(core_reserve::FILE).is_file());
        assert_eq!(
            b.app.bench.test.reserve.as_ref().unwrap().saved.as_deref(),
            Some(watch.as_path())
        );
        assert!(!in_use(&watch));
    }
    assert_eq!(sound_on_disk_s(&dest), Some(17.0));
    assert!(!dest.join(core_reserve::FILE).exists());
}

#[test]
fn a_run_down_watch_write_failure_leaves_save_again_pointing_to_the_watch() {
    refused_run_down_watch_save("retry-watch", false);
}

#[test]
fn a_run_down_watch_write_failure_at_close_keeps_the_last_second_for_recovery() {
    refused_run_down_watch_save("refused-close", true);
}

#[test]
fn a_run_down_watch_change_waits_for_the_plan_to_record_its_take() {
    let (mut b, watch, _, release) = run_down_saving_as("queued-no-watch", false);
    let log = store::run_path(&b.watch_dir, b.run().id()).unwrap();
    let stop = T0 + 18.0;
    b.app.stop_plan_at(stop);
    b.app.line_pick(None, false);
    assert!(b.app.open_watch().is_some());
    release.send(()).unwrap();
    b.until(stop + 1.0, "the queued No Watch ran", |a| {
        a.open_watch().is_none()
    });
    let kept = store::load_run(&log).unwrap();
    assert_eq!(kept.stopped, Some(utc_of(stop)));
    assert_eq!(
        kept.steps[0].take.as_deref(),
        watch.file_name().unwrap().to_str()
    );
    assert!(watch.join(core_reserve::FILE).is_file());
}

/// A watch that stopped on its own ended the step, without Stop Plan.
/// No Watch can wait on its final save even without a live Save As.
#[test]
fn a_run_down_watch_stopping_naturally_keeps_its_take_before_no_watch() {
    let mut b = bench("natural-no-watch", &[run_down_only()]);
    b.app.bench.test.reserve_keep_sound = true;
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    let log = store::run_path(&b.watch_dir, b.run().id()).unwrap();
    let now = T0 + 720.0;
    CLOCK.with(|c| c.set(Some(now)));
    hear_run(&mut b, 20, 700, now);
    assert!(!b.app.running() && !b.app.reserve_running());
    assert_eq!(
        b.app.bench.test.reserve.as_ref().unwrap().ending,
        Some(Ending::Stopped)
    );
    assert!(b.app.plan_saving() && b.run().steps[0].ended.is_none());
    let watch = b.app.bench.keeping.saving.as_ref().unwrap().dest.clone();
    b.app.line_pick(None, false);
    assert!(b.app.open_watch().is_some());
    b.until_within(now, "the queued No Watch ran", 120, |a| {
        a.open_watch().is_none()
    });
    let kept = store::load_run(&log).unwrap();
    assert!(kept.stopped.is_none(), "the run ended without Stop Plan");
    assert_eq!(kept.steps[0].ended, Some(utc_of(now)));
    assert_eq!(
        kept.steps[0].take.as_deref(),
        watch.file_name().unwrap().to_str()
    );
    let text = std::fs::read_to_string(watch.join(core_reserve::FILE)).unwrap();
    assert_eq!(
        core_reserve::Results::from_json(&text).unwrap().ending,
        Ending::Stopped
    );
}

#[derive(PartialEq)]
enum LeaveRun {
    Tab,
    Quit,
    Window,
}

fn close_listening_run_down(tag: &str, leave: LeaveRun) {
    use timegrapher_core::recorder::{in_use, sound_on_disk_s};
    use timegrapher_core::take::RECORD;

    let (mut b, watch, dest, release) = run_down_saving_as(tag, false);
    let log = store::run_path(&b.watch_dir, b.run().id()).unwrap();
    release.send(()).unwrap();
    b.app.wait_for_save();
    assert_eq!(b.app.bench.session.saved_to(), Some(dest.as_path()));
    assert!(b.app.reserve_running() && b.app.streams());
    let stop = T0 + 18.0;
    CLOCK.with(|c| c.set(Some(stop)));
    if leave == LeaveRun::Tab {
        b.app.add_station();
        b.app.add_bench(1).unwrap();
        b.app.close_tab(0);
        assert_eq!(b.app.confirm, Some(Confirm::CloseBench));
        b.app.confirm = None;
        b.app.close_bench_now(false);
        assert_eq!(b.app.bench_count(), 1);
    } else {
        if leave == LeaveRun::Window {
            let mut input = egui::RawInput::default();
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .events
                .push(egui::ViewportEvent::Close);
            let ctx = egui::Context::default();
            let _ = ctx.run(input, |ctx| b.app.close_requests(ctx));
            assert!(
                b.app.reserve_running(),
                "a window close did not press Stop Plan"
            );
        }
        b.app.bench_exit(false);
    }
    assert_eq!(sound_on_disk_s(&dest), Some(17.0));
    assert_eq!(sound_on_disk_s(&watch), Some(18.0));
    assert!(!dest.join(core_reserve::FILE).exists());
    assert!(!in_use(&watch) && !in_use(&dest));
    let kept = store::load_run(&log).unwrap();
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(watch.join(RECORD)).unwrap()).unwrap();
    if leave == LeaveRun::Tab {
        assert_eq!(kept.stopped, Some(utc_of(stop)));
        assert_eq!(
            kept.steps[0].take.as_deref(),
            watch.file_name().unwrap().to_str()
        );
        assert!(watch.join(core_reserve::FILE).is_file());
        assert!(record.get("plan_checkpoint").is_none());
    } else {
        assert!(kept.stopped.is_none() && kept.steps[0].ended.is_none());
        assert!(!watch.join(core_reserve::FILE).exists());
        assert_eq!(record["plan_checkpoint"]["frame"], 18 * 48_000);
    }
}

#[test]
fn a_run_down_watch_take_survives_stop_and_close_on_its_active_tab() {
    close_listening_run_down("active-close", LeaveRun::Tab);
}

#[test]
fn a_run_down_watch_take_at_quit_is_an_interruption_without_stop_plan() {
    close_listening_run_down("active-quit", LeaveRun::Quit);
}

#[test]
fn a_run_down_watch_take_at_window_close_is_an_interruption_too() {
    close_listening_run_down("active-window", LeaveRun::Window);
}

/// A plan whose one step is a run-down turned through the six.
fn run_down_only() -> Plan {
    Plan {
        name: "Run Down".into(),
        steps: vec![Step::RunDown {
            positions: RunDownPositions::CycleSix,
        }],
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
    for _ in 0..5000 {
        b.app.reserve_follow();
        b.app.poll();
        b.app.plan_tick_at(T0);
        if b.run().stopped.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(b.run().stopped.is_some(), "{:?}", b.app.message);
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
    for _ in 0..5000 {
        b.app.reserve_follow();
        b.app.poll();
        if !b.app.reserve_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(!b.app.reserve_running(), "{:?}", b.app.message);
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

/// The run begins where the stand's first turn arrives: beats heard
/// while the stand still turns the watch there don't count (Vernon 274 on
/// #3114).
#[test]
fn a_run_down_counts_no_beat_before_the_stand_arrives() {
    let mut b = bench("first-slow", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CH, &release);
    b.app.set_positions_times(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down's input opened", |a| a.reserve_running());
    hear_run(&mut b, 10, 0, T0);
    assert!(
        (b.app.bench.test.reserve.as_ref()).is_some_and(|t| t.first_turn.is_some()),
        "still waiting for the stand"
    );
    release.store(true, Ordering::Relaxed);
    hear_run(&mut b, 15, 0, T0);
    // Arrived: the wait is over and the Info says where the run is.
    let t = b.app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.first_turn, None);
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

/// A run stopped while the stand turns the watch from one position to the
/// next: the visit it left ends where the turn began, and the record
/// names no position after it (Vernon 274 on #3114).
#[test]
fn a_run_down_stopped_mid_turn_ends_the_visit_it_left() {
    let mut b = bench("stop-mid-turn", &[run_down_only()]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CB, &release);
    b.app.set_positions_times(5.0, 20.0);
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

/// A plan's Run Down cycling the Positions Test's List, My List picked
/// with no named position: Start Plan is greyed, saying why (Hugh 167 on
/// #3114).
#[test]
fn start_plan_is_greyed_for_a_run_down_through_a_my_list_with_no_named_position() {
    let plan = Plan {
        name: "Dial Run".into(),
        steps: vec![Step::RunDown {
            positions: RunDownPositions::CycleList,
        }],
    };
    let mut b = bench("dial-list", &[plan]);
    b.app.bench.test.positions_list = guided::List::Mine;
    b.app.my_list.stops = vec![timegrapher_core::stop::Stop::Position(
        timegrapher_core::session::Position::at_quarters(1),
    )];
    assert_eq!(
        b.app.start_plan_why_not().as_deref(),
        Some("My List has no named position for the stand to turn the watch to")
    );
}

/// The stand failing part way through a run-down: the run goes on where
/// it stopped, turned no more, saying so; the visit it left ends where
/// the turn began, and the record names no position after it.
#[test]
fn a_run_down_whose_stand_fails_part_way_goes_on_unturned() {
    let mut b = bench("part-way", &[run_down_only()]);
    open_fakes_failing_at(&b.log, CorePosition::H9);
    b.app.set_positions_times(5.0, 20.0);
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

/// A plan's Full Wind step runs the list the Bench's 6 | 10 switch sets,
/// and its 24 Hours After step the list that full-wind test ran, even
/// where the switch was turned back to six between them (#3062 A1b,
/// Vernon 265 on #3091).
#[test]
fn a_plans_full_wind_step_runs_the_benchs_list_and_its_24_h_step_the_same() {
    let plan = Plan {
        name: "Ten Check".into(),
        steps: vec![
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
        ],
    };
    let mut b = bench("ten", &[plan]);
    b.app.bench.test.positions_list = guided::List::Ten;
    b.app.start_plan_at(T0);
    b.until(T0, "the full-wind test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.order(), guided::TEN_ORDER);
    assert!(b.app.bench.test.ten_positions, "the card at 10");
    b.end_test(0, T0 + 600.0);

    // The switch back at six before the 24 h step: the step still runs
    // the ten its full-wind test ran.
    b.app.bench.test.positions_list = guided::List::Six;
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

/// A plan's Full Wind step with My List picked runs My List's stops in
/// its order, the card at its first stop and on ten for its 45° stop, and
/// its 24 h step runs the same stops after the list was changed (#3062,
/// step A1c).
#[test]
fn a_plans_full_wind_step_runs_my_list_and_its_24_h_step_the_same() {
    use timegrapher_core::stop::Stop;
    let plan = Plan {
        name: "Mine".into(),
        steps: vec![
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
        ],
    };
    let order = [Position::CrownUp, Position::Up7h30, Position::DialUp];
    let stops: Vec<Stop> = order.iter().map(|p| p.core().into()).collect();
    let mut b = bench("mine", &[plan]);
    b.app.my_list.stops = stops.clone();
    b.app.bench.test.positions_list = guided::List::Mine;
    b.app.start_plan_at(T0);
    b.until(T0, "the full-wind test began", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.order(), order);
    assert_eq!(b.app.bench.take.position, Position::CrownUp);
    assert!(b.app.bench.test.ten_positions, "the card at 10");
    b.end_test(0, T0 + 600.0);

    // My List changed before the 24 h step: the step still runs the
    // stops its full-wind test ran.
    b.app.my_list.stops = vec![Position::DialDown.core().into()];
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
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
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

/// A plan's Dynamic Poise step of 12 or 16 runs its own stops, whatever
/// Stops was at, and Stops reads the step's count as it runs (#3062,
/// step A2; Vernon 291's mutant on #3148: without it the step ran 8).
#[test]
fn a_plan_poise_step_runs_its_own_count_of_stops() {
    for stops in [12_u8, 16] {
        let plan = Plan {
            name: "Poise".into(),
            steps: vec![Step::DynamicPoise { stops }],
        };
        let mut b = bench(&format!("poise{stops}"), &[plan]);
        b.app.bench.test.poise_stops = 8;
        b.app.start_plan_at(T0);
        b.until(T0, "the poise test began", |a| a.guided_running());
        let test = b.app.bench.test.guided.as_ref().unwrap();
        assert_eq!(test.kind, guided::Kind::Poise);
        assert_eq!(test.order(), guided::Test::poise_of(stops.into()).order());
        assert_eq!(test.order().len(), usize::from(stops));
        assert_eq!(b.app.bench.test.poise_stops, stops);
    }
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
