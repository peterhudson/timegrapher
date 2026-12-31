//! The Test Plan pane (#3062, A3) and Settings › Test Plans' cards
//! (#3272): the pane first among the tests and hidden until wanted; plans
//! made, changed, duplicated and deleted through core's store; the steps listed before the start with each
//! state at the right in a wide window and under its settings in a narrow
//! one, never cut; New Test setting the plan up; Start Plan greyed.

use super::*;
use crate::app::tests::themed;
use timegrapher_core::plan::{words, Plan, RunDownPositions, Step, Wind};
use timegrapher_core::session::Position as CorePosition;
use timegrapher_core::stand::pairing::StandId;

/// A scratch settings folder of its own for each test.
fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("otg-plan-pane-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The five steps the spec's example runs.
fn morning() -> Plan {
    Plan {
        name: "Morning Check".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::dynamic_poise(),
            Step::hold("CH", None),
            Step::positions_test(Wind::DayAfter),
            Step::cycle(RunDownPositions::CycleSix, plan::Until::Stops),
        ],
    }
}

/// An app whose plans are kept in the scratch folder `name`, with
/// `plans` kept there, each picked in turn, as New Plan picks one.
fn app_with(name: &str, plans: &[Plan]) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.plans = test_plan_pane::Plans::at(
        Some(scratch(name).join("plans.json")),
        app.plan_timings(),
        app.test_positions(),
    );
    for p in plans {
        let kept = app.plans.change(&p.name, |s| s.save(p.clone(), None));
        assert!(kept.is_some(), "{:?}", app.plans.error);
        app.bench.test.plan = Some(p.name.clone());
    }
    app
}

/// Plans kept before #3705 that couldn't be written with their positions as
/// the app opened keep them, on screen and in the file, through the next
/// change to any plan (Felix 89 on #3765).
#[test]
fn positions_an_opening_couldnt_write_are_kept_by_the_next_change() {
    let old = r#"{"schema":"timegrapher.plans/1","plans":[{"name":"Old","steps":[
        {"kind":"positions-test","wind":"full-wind","settle_s":20.0,"each_s":60.0},
        {"kind":"cycle","positions":"cycle-list","until":{"kind":"stops"},"settle_s":20.0,"each_s":60.0}]}]}"#;
    let path = scratch("not-written").join("plans.json");
    std::fs::write(&path, old).unwrap();
    let held = vec![CorePosition::CB, CorePosition::H3];
    let two = plan::picks::kept(&held);
    let mut plans = test_plan_pane::Plans::at(Some(path.clone()), (20.0, 60.0), held);
    // As a full disk leaves it: right on screen, the file as it was.
    std::fs::write(&path, old).unwrap();
    let copy = plans.change("Old", |s| s.duplicate("Old").ok_or("no plan".into()));
    assert!(copy.is_some(), "{:?}", plans.error);
    let kept = plan::store::PlanStore::load_from(&path).unwrap();
    for of in [plans.list(), &kept.plans] {
        assert_eq!(of.len(), 2);
        for s in of.iter().flat_map(|p| &p.steps) {
            assert_eq!(s.own_positions(), Some(&two));
        }
    }
}

/// Every text the pane and its toolbar draw in a window `w` wide, with
/// where it was drawn.
fn drawn(app: &mut TimegrapherApp, w: f32) -> Vec<(String, egui::Rect)> {
    drawn_by(app, w, |app, ui| {
        app.pane_tools(ui, Pane::TestPlan);
        app.plan_pane(ui);
    })
}

/// Every text `draw` draws in a window `w` wide, with where it was drawn.
pub(in crate::app) fn drawn_by(
    app: &mut TimegrapherApp,
    w: f32,
    mut draw: impl FnMut(&mut TimegrapherApp, &mut egui::Ui),
) -> Vec<(String, egui::Rect)> {
    let ctx = themed();
    let mut texts = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

fn find<'a>(texts: &'a [(String, egui::Rect)], words: &str) -> &'a egui::Rect {
    &texts
        .iter()
        .find(|(t, _)| t == words)
        .unwrap_or_else(|| panic!("{words:?} not drawn whole in {texts:?}"))
        .1
}

#[test]
fn the_test_plan_pane_comes_first_among_the_tests_and_is_hidden_until_wanted() {
    assert_eq!(Pane::TESTS[0], Pane::TestPlan);
    assert_eq!(Pane::ALL[0], Pane::TestPlan);
    assert_eq!(Pane::TestPlan.title(), "Test Plan");
    assert_eq!(pane_icon(Pane::TestPlan), Icon::Plan);
    let fresh = default_layout(true);
    assert!(fresh.tiles.find_pane(&Pane::TestPlan).is_some());
    assert!(!pane_visible(&fresh.tiles, Pane::TestPlan));
    // A layout saved before the pane was there gets it, hidden.
    let mut old = default_layout(true);
    let id = old.tiles.find_pane(&Pane::TestPlan).unwrap();
    old.remove_recursively(id);
    let up = upgraded_layout(old);
    assert!(up.tiles.find_pane(&Pane::TestPlan).is_some());
    assert!(!pane_visible(&up.tiles, Pane::TestPlan));
}

#[test]
fn a_plan_renamed_on_its_card_is_kept_and_another_of_its_name_is_refused() {
    let evening = Plan {
        name: "Evening".into(),
        ..morning()
    };
    let mut app = app_with("save", &[evening, morning()]);
    let path = app.plans.path.clone().unwrap();
    assert_eq!(app.bench.test.plan.as_deref(), Some("Morning Check"));
    assert_eq!(app.plan_picked(), Some(&morning()));
    // Kept on disk: a fresh read finds it.
    let again =
        test_plan_pane::Plans::at(Some(path.clone()), app.plan_timings(), app.test_positions());
    assert_eq!(again.list()[1], morning());
    // Another plan's name, case aside, is refused with core's words, under
    // the card renamed.
    app.card_asked(
        "Evening",
        plan_cards::CardAsk::Rename(" morning check ".into()),
    );
    assert_eq!(
        app.plans.error,
        Some((
            "Evening".into(),
            "A plan called \"morning check\" is already kept".into()
        ))
    );
    // A name left empty isn't kept either.
    app.card_asked("Evening", plan_cards::CardAsk::Rename("   ".into()));
    assert_eq!(
        app.plans.error.as_ref().map(|e| e.1.as_str()),
        Some("Give the plan a name")
    );
    let names = |app: &TimegrapherApp| -> Vec<String> {
        app.plans.list().iter().map(|p| p.name.clone()).collect()
    };
    assert_eq!(names(&app), ["Evening", "Morning Check"]);
    // Renamed, it keeps its place, and stays picked.
    app.card_asked(
        "Morning Check",
        plan_cards::CardAsk::Rename("Full Check".into()),
    );
    assert_eq!(app.plans.error, None);
    assert_eq!(names(&app), ["Evening", "Full Check"]);
    assert_eq!(
        app.plan_picked().map(|p| p.name.as_str()),
        Some("Full Check")
    );
}

#[test]
fn new_plan_duplicate_and_delete_keep_the_store_as_the_cards_show_it() {
    let mut app = app_with("cards", &[morning()]);
    let names = |app: &TimegrapherApp| -> Vec<String> {
        app.plans.list().iter().map(|p| p.name.clone()).collect()
    };
    app.set_positions_times(15.0, 45.0);
    app.new_plan_pressed();
    app.new_plan_pressed();
    assert_eq!(names(&app), ["Morning Check", "New Plan", "New Plan 2"]);
    // New Plan's one step takes the app's Settle and Each Position.
    let made = &app.plans.list()[1];
    assert_eq!(made.steps, [plan_cards::kinds((15.0, 45.0))[0].clone()]);
    app.card_asked("Morning Check", plan_cards::CardAsk::Duplicate);
    assert_eq!(
        names(&app),
        [
            "Morning Check",
            "Morning Check copy",
            "New Plan",
            "New Plan 2"
        ]
    );
    // Delete Plan… asks first; nothing goes until it is answered.
    app.card_asked("New Plan", plan_cards::CardAsk::Delete);
    assert_eq!(app.plans.deleting.as_deref(), Some("New Plan"));
    assert_eq!(names(&app).len(), 4);
    app.delete_plan_confirmed();
    assert_eq!(app.plans.deleting, None);
    assert_eq!(
        names(&app),
        ["Morning Check", "Morning Check copy", "New Plan 2"]
    );
    // A step changed on its card is kept at once.
    let mut p = morning();
    p.steps.swap(0, 1);
    app.card_asked("Morning Check", plan_cards::CardAsk::Changed(p.clone()));
    let again = test_plan_pane::Plans::at(
        app.plans.path.clone(),
        app.plan_timings(),
        app.test_positions(),
    );
    assert_eq!(again.list()[0], p);
}

#[test]
fn a_cards_rows_move_take_out_and_add_steps() {
    let mut steps = morning().steps;
    let kinds = |s: &[Step]| -> Vec<&str> { s.iter().map(words::step_name).collect() };
    plan_cards::ask_rows(&mut steps, 1, plan_cards::RowAsk::Up);
    assert_eq!(
        kinds(&steps),
        [
            "Dynamic Poise",
            "Positions Test",
            "Cycle",
            "Positions Test",
            "Cycle"
        ]
    );
    // The first can't go up, nor the last down.
    plan_cards::ask_rows(&mut steps, 0, plan_cards::RowAsk::Up);
    plan_cards::ask_rows(&mut steps, 4, plan_cards::RowAsk::Down);
    assert_eq!(kinds(&steps)[0], "Dynamic Poise");
    assert_eq!(kinds(&steps)[4], "Cycle");
    plan_cards::ask_rows(&mut steps, 2, plan_cards::RowAsk::Remove);
    // A plan's only step has its × greyed: a plan keeps one (Vernon 357).
    assert!(plan_cards::row_can_go(2, 1));
    assert!(!plan_cards::row_can_go(1, 1));
    // A Cycle reads verticals only where its positions have one (Vernon
    // 357).
    let through = |ps: &[CorePosition]| Step::cycle(plan::picks::kept(ps), plan::Until::Stops);
    let flat = through(&[CorePosition::CH, CorePosition::CB]);
    assert!(!plan_cards::verticals_of(&flat));
    let one_up = through(&[CorePosition::CH, CorePosition::H6]);
    assert!(plan_cards::verticals_of(&one_up));
    assert_eq!(
        kinds(&steps),
        ["Dynamic Poise", "Positions Test", "Positions Test", "Cycle"]
    );
    // Add Step offers the four kinds, each as it starts, with the
    // Settle and Each Position the app has when it is added; a Pause
    // measures nothing.
    let offered: Vec<&str> = plan_cards::kinds((20.0, 60.0))
        .iter()
        .map(words::step_name)
        .collect();
    assert_eq!(
        offered,
        ["Positions Test", "Dynamic Poise", "Cycle", "Pause"]
    );
    let timed = |k: &Step| !k.is_pause();
    for k in plan_cards::kinds((35.0, 120.0)).into_iter().filter(timed) {
        assert_eq!(k.timings(), (35.0, 120.0), "{k:?}");
    }
    let names = position::Names::default();
    let lines: Vec<String> = plan_cards::kinds((20.0, 60.0))
        .iter()
        .map(|k| words::settings_line(k, names))
        .collect();
    assert_eq!(
        lines,
        [
            "Full Wind: 6 Positions",
            "8 Stops",
            "6 Positions until it stops",
            "Full Wind"
        ]
    );
}

#[test]
fn before_the_start_the_pane_lists_the_steps_with_the_specs_words() {
    let mut app = app_with("words", &[morning()]);
    let texts = drawn(&mut app, 2560.0);
    for w in [
        "Morning Check · 5 steps",
        // No stand on this station: the line says so (#3530).
        words::NEEDS_STAND,
        "Positions Test",
        "Full Wind: 6 Positions",
        "Dynamic Poise",
        "8 Stops",
        "Cycle",
        "Dial Up until 24 h after winding",
        "24 Hours After",
        "Cycle",
        "6 Positions until it stops",
        "After step 1",
        "After step 2",
        "Due 24 h after winding",
        "After step 4",
    ] {
        find(&texts, w);
    }
}

/// The row of a 24 Hours After step counts the Positions Test before it
/// at its own positions: with 23.9 h between, six (8 min) push it
/// past 24 h and one doesn't (Vernon 405 on #3469).
#[test]
fn a_24_h_steps_row_counts_the_full_wind_steps_positions() {
    let mut app = app_with("own-positions", &[]);
    for (n, row) in [
        (6, "After step 2, 24 h or more after winding"),
        (1, "Due 24 h after winding"),
    ] {
        let mut full = Step::positions_test(Wind::FullWind);
        full.set_positions(plan::picks::kept(&CorePosition::ALL[..n]));
        let plan = Plan {
            name: format!("Nearly a Day {n}"),
            steps: vec![
                full,
                Step::cycle(RunDownPositions::CycleSix, plan::Until::ForH { h: 23.9 }),
                Step::positions_test(Wind::DayAfter),
            ],
        };
        app.bench.test.plan = Some(plan.name.clone());
        app.plans.change(&plan.name, |s| s.save(plan.clone(), None));
        find(&drawn(&mut app, 2560.0), row);
    }
}

#[test]
fn each_state_sits_at_its_rows_right_when_wide_and_under_its_settings_when_narrow() {
    let mut app = app_with("widths", &[morning()]);
    for w in [2560.0, 1000.0, 800.0] {
        let texts = drawn(&mut app, w);
        let settings = *find(&texts, "8 Stops");
        let state = *find(&texts, "After step 1");
        let due = *find(&texts, "Due 24 h after winding");
        if w >= test_plan_pane::STATE_BESIDE_MIN_W {
            assert!(
                state.left() > settings.right() && state.top() < settings.bottom(),
                "{w}: beside, {state:?} {settings:?}"
            );
        } else {
            assert!(
                state.top() >= settings.bottom() - 0.5 && state.left() < settings.right(),
                "{w}: under, {state:?} {settings:?}"
            );
        }
        // Never cut: every state is drawn whole inside the window.
        for r in [state, due] {
            assert!(r.right() <= w + 0.5, "{w}: {r:?}");
        }
    }
}

/// A pane narrower than its names and states puts each state under its
/// settings even in a wide window: docked beside the others, say.
#[test]
fn a_narrow_pane_in_a_wide_window_puts_the_state_under_its_settings() {
    let mut app = app_with("narrow", &[morning()]);
    let texts = drawn_by(&mut app, 2560.0, |app, ui| {
        ui.allocate_ui(Vec2::new(300.0, 860.0), |ui| {
            ui.set_max_width(300.0);
            app.plan_pane(ui);
        });
    });
    let settings = *find(&texts, "8 Stops");
    let state = *find(&texts, "After step 1");
    assert!(
        state.top() >= settings.bottom() - 0.5 && state.left() < settings.right(),
        "under, {state:?} {settings:?}"
    );
    for (t, r) in &texts {
        assert!(r.right() <= 300.0 + 0.5, "{t:?} past the pane: {r:?}");
    }
}

/// A plan renamed on one bench keeps its place on every other bench that
/// had it set up, and a bench with another plan keeps that one.
#[test]
fn a_rename_reaches_every_bench_that_had_the_plan() {
    let evening = Plan {
        name: "Evening".into(),
        ..morning()
    };
    let mut app = app_with("rename", &[evening.clone(), morning()]);
    app.add_station();
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    assert_eq!(app.add_bench(2), Some(2));
    app.with_bench(1, |a| a.bench.test.plan = Some("morning check".into()));
    app.with_bench(2, |a| a.bench.test.plan = Some("Evening".into()));
    // Its card renames Morning Check.
    app.card_asked(
        "Morning Check",
        plan_cards::CardAsk::Rename("Dawn Check".into()),
    );
    let picked = |app: &mut TimegrapherApp, i| {
        app.with_bench(i, |a| a.plan_picked().map(|p| p.name.clone()))
            .unwrap()
    };
    assert_eq!(picked(&mut app, 0).as_deref(), Some("Dawn Check"));
    assert_eq!(picked(&mut app, 1).as_deref(), Some("Dawn Check"));
    assert_eq!(picked(&mut app, 2).as_deref(), Some("Evening"));
}

/// With plans kept and none picked yet, as on a fresh launch, the pane
/// shows the first plan kept.
#[test]
fn with_none_picked_the_first_plan_kept_is_shown() {
    let evening = Plan {
        name: "Evening".into(),
        ..morning()
    };
    let mut app = app_with("first", &[evening.clone(), morning()]);
    app.bench.test.plan = None;
    assert_eq!(app.plan_picked(), Some(&evening));
}

/// With a plan set up the Listen card offers Start Plan, never Start Test.
#[test]
fn with_a_plan_set_up_the_listen_card_offers_start_plan() {
    let mut app = app_with("listen", &[morning()]);
    app.new_take(NewTake::TestPlan, false);
    let texts = drawn_by(&mut app, 1280.0, |app, ui| app.listen_go(ui, None));
    find(&texts, "Start Plan");
    assert!(!texts.iter().any(|(t, _)| t == "Start Test"), "{texts:?}");
}

#[test]
fn with_no_plan_kept_the_pane_says_how_to_make_one_and_new_test_waits() {
    let mut app = app_with("none", &[]);
    assert!(app.plan_picked().is_none());
    let texts = drawn(&mut app, 1280.0);
    assert!(
        texts
            .iter()
            .any(|(t, _)| t.starts_with("No plan kept yet.")),
        "{texts:?}"
    );
    find(&texts, "Choose a Plan");
}

#[test]
fn new_test_sets_the_plan_up_and_cancel_test_takes_it_down() {
    let mut app = app_with("ready", &[morning()]);
    app.watches_view.view = View::Watches;
    app.new_take(NewTake::TestPlan, false);
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.ready_test(), Some(NewTake::TestPlan));
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::TestPlan
    ));
    assert_eq!(NewTake::TestPlan.name(), "Test Plan");
    // Start Test's paths start nothing for a plan: Start Plan is A4's.
    app.start_ready_test();
    assert_eq!(app.ready_test(), Some(NewTake::TestPlan));
    assert!(!app.running() && app.bench.test.reserve.is_none());
    app.leave_ready_test();
    assert_eq!(app.ready_test(), None);
}

/// #3730: while the Bench listens to a watch's take, every pane's New Test
/// is greyed and says why; over a Quick Listen it can be pressed.
#[test]
fn new_test_is_greyed_while_a_watchs_take_listens() {
    use crate::app::not_known::tests::Heard;
    type Toolbar = fn(&mut TimegrapherApp, &mut egui::Ui);
    let toolbars: [(NewTake, Toolbar); 5] = [
        (NewTake::TestPlan, |a, ui| {
            a.pane_tools(ui, Pane::TestPlan);
        }),
        (NewTake::Positions, |a, ui| a.positions_settings(ui)),
        (NewTake::Poise, |a, ui| a.poise_settings(ui)),
        (NewTake::Complication, |a, ui| a.complication_settings(ui)),
        (NewTake::PowerReserve, |a, ui| a.reserve_settings(ui)),
    ];
    let mut b = Heard::from(app_with("listens", &[morning()]), "new-test");
    b.hears(5.0);
    for quick in [true, false] {
        b.app.bench.recording.quick_listen = quick;
        let why = (!quick).then_some("Stop the take on the Bench first.");
        assert_eq!(b.app.new_test_why_not(), why);
        for (kind, bar) in toolbars {
            let ctx = themed();
            let mut grey = Color32::TRANSPARENT;
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    grey = theme::pal(ui).text_tertiary;
                    ui.horizontal(|ui| bar(&mut b.app, ui));
                });
            });
            let ink = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "New Test" => {
                    Some(t.galley.job.sections[0].format.color)
                }
                _ => None,
            });
            assert_eq!(ink.expect("drawn") == grey, !quick, "{kind:?}");
        }
    }
    b.app.new_take(NewTake::TestPlan, false);
    assert!(b.app.running() && b.app.ready_test().is_none(), "left be");
    b.app.bench.recording.quick_listen = true;
    b.app.new_take(NewTake::TestPlan, false);
    assert_eq!(b.app.ready_test(), Some(NewTake::TestPlan));
    assert!(!b.app.running(), "the Quick Listen stopped");
}

#[test]
fn start_plan_is_greyed_saying_a_plan_needs_a_stand() {
    let mut app = app_with("stand", &[morning()]);
    assert_eq!(
        app.start_plan_why_not().as_deref(),
        Some("A plan turns the watch: set up a stand on this station first")
    );
    let stand: StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
    // The spec's five steps hold 12 poise stops, which run since #3062
    // step A2, and their Run Down (A5): with a stand picked, the next
    // reason is that it isn't set up yet (#3107).
    assert_eq!(
        app.start_plan_why_not().as_deref(),
        Some(words::STAND_NOT_SET_UP)
    );
}

#[test]
fn with_no_plan_picked_new_test_says_where_to_choose_one() {
    assert_eq!(
        test_plan_pane::NO_PLAN,
        "Choose a plan in the Plan menu first, or make one there with Edit Plans…"
    );
}

#[test]
fn the_help_gives_the_steps_in_the_panes_own_words() {
    assert!(help::TEST_PLAN.contains(
        &"1. Choose a plan in the Plan menu; Edit Plans… there opens Settings › Test Plans, \
          where a card for each plan changes its name and its steps."
    ));
    assert!(help::TEST_PLAN
        .iter()
        .any(|l| l.ends_with(words::BEFORE_START)));
    assert!(help::TEST_PLAN
        .iter()
        .any(|l| l.ends_with(words::AFTER_RUN_DOWN)));
}

/// The Tests group's hover names the Test Plan and the guided tests.
#[test]
fn the_tests_group_hover_names_the_plan_and_the_guided_tests() {
    let tests = pane_groups()[2];
    assert_eq!(tests.0, "Tests");
    assert_eq!(
        tests.1,
        "The Test Plan and the guided tests: Positions Test, Dynamic Poise, Complication \
         and Power Reserve, each with its results"
    );
}

/// A plan kept by v1.2 ran with the app's own Settle and Each Position:
/// its steps take the app's as it reads them, follow them when they
/// change, and keep them once saved (Felix 64 on #3281).
#[test]
fn an_old_plans_steps_take_the_apps_settle_and_each_position() {
    let path = scratch("old-timings").join("plans.json");
    std::fs::write(
        &path,
        r#"{"schema":"timegrapher.plans/1","plans":[{"name":"Old","steps":[
            {"kind":"positions-test","wind":"full-wind"},
            {"kind":"hold-a-position","position":"CL","for_s":90}]}]}"#,
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_positions_times(10.0, 30.0);
    app.plans =
        test_plan_pane::Plans::at(Some(path.clone()), app.plan_timings(), app.test_positions());
    let timings = |app: &TimegrapherApp| -> Vec<(f64, f64)> {
        app.plan_picked()
            .unwrap()
            .steps
            .iter()
            .map(Step::timings)
            .collect()
    };
    assert_eq!(timings(&app), [(10.0, 30.0), (10.0, 30.0)]);
    app.set_positions_times(15.0, 45.0);
    app.plans_follow_timings();
    assert_eq!(timings(&app), [(15.0, 45.0), (15.0, 45.0)]);
    // Saved, they are the step's own.
    let p = app.plan_picked().unwrap().clone();
    app.card_asked("Old", plan_cards::CardAsk::Changed(p));
    let kept = std::fs::read_to_string(&path).unwrap();
    assert!(kept.contains("\"settle_s\": 15.0"), "{kept}");
    app.set_positions_times(20.0, 60.0);
    app.plans_follow_timings();
    assert_eq!(timings(&app), [(15.0, 45.0), (15.0, 45.0)]);
}

/// A Cycle held in one position shows no Settle or Each Position, and
/// keeps both for when it has more; an Until's number has its unit in its
/// box, the words after it outside (#3706).
#[test]
fn one_position_shows_no_times_and_an_untils_unit_is_in_its_box() {
    let until = plan::Until::HoursAfterWind { h: 24.0 };
    let shown = |positions: RunDownPositions, until: plan::Until| {
        let plan = Plan {
            name: "One".into(),
            steps: vec![Step::cycle(positions, until).timed(60.0, 600.0)],
        };
        let mut app = app_with("one", &[plan]);
        let texts = drawn_by(&mut app, 1000.0, |app, ui| app.plans_page(ui));
        let kept = app.plans.list()[0].steps[0].timings();
        assert_eq!(kept, (60.0, 600.0), "both kept");
        texts.into_iter().map(|(t, _)| t).collect::<Vec<_>>()
    };
    let one = |code: &str| RunDownPositions::One(code.into());
    let chosen = RunDownPositions::Chosen(vec!["CL".into()]);
    for p in [RunDownPositions::Current, one("DU"), chosen] {
        let texts = shown(p.clone(), until);
        for w in ["Settle", "Each Position", "1 min", "10 min"] {
            assert!(!texts.iter().any(|t| t == w), "{p:?}: {w} in {texts:?}");
        }
    }
    for p in [RunDownPositions::CycleSix, RunDownPositions::CycleList] {
        let texts = shown(p.clone(), until);
        for w in ["Settle", "Each Position", "1 min", "10 min"] {
            assert!(texts.iter().any(|t| t == w), "{p:?}: no {w} in {texts:?}");
        }
    }
    for (until, number, after) in [
        (until, "24 h", None),
        (plan::Until::ForH { h: 30.0 }, "30 h", None),
        (plan::Until::VerticalsAtOrUnder { deg: 190.0 }, "190°", None),
        (
            plan::Until::FallenBy { deg: 70.0 },
            "70°",
            Some("from full wind"),
        ),
    ] {
        let texts = shown(one("DU"), until);
        assert!(texts.iter().any(|t| t == number), "{number}: {texts:?}");
        for w in ["after winding", "from full wind"] {
            let there = texts.iter().any(|t| t == w);
            assert_eq!(there, after == Some(w), "{number}: {w} in {texts:?}");
        }
    }
}

/// Settings › Test Plans draws a card per plan, up to three across, then
/// New Plan's tile; one column at 1000 and 800 (Hugh 199). The cards
/// stretch edge to edge (Hugh 211 on #3340).
#[test]
fn the_test_plans_page_draws_each_plan_as_a_card_then_new_plan() {
    use super::settings_cards::{grid_columns, grid_width};
    assert_eq!(grid_columns(2400.0, 700.0), 3);
    assert_eq!(grid_columns(1440.0, 700.0), 2);
    assert_eq!(grid_columns(960.0, 700.0), 1);
    assert_eq!(grid_columns(760.0, 700.0), 1);
    // Cards stretch across the room, never centred in it.
    assert_eq!(grid_width(2500.0, 3), (2500.0 - 40.0) / 3.0);
    assert_eq!(grid_width(950.0, 1), 950.0);
    assert_eq!(grid_width(600.0, 1), 600.0);
    let mut app = app_with("page", &[morning()]);
    for w in [2560.0, 1000.0, 800.0] {
        let texts = drawn_by(&mut app, w, |app, ui| app.plans_page(ui));
        let name = *find(&texts, "Morning Check");
        let caption = *find(&texts, "5 steps · ends when the watch stops");
        assert!(caption.top() >= name.bottom() - 1.0, "{w}: {texts:?}");
        let wind = *find(&texts, "Full Wind");
        let stops = *find(&texts, "8 Stops");
        // The poise's words start where the menu's above do (Hugh 199).
        assert!(
            (stops.left() - wind.left()).abs() < 2.0,
            "{w}: {stops:?} under {wind:?}"
        );
        find(&texts, "Each Stop");
        find(&texts, "until it stops");
        let new_plan = *find(&texts, "New Plan");
        // Every step two lines (Hugh 199): its Settle and Each on the
        // line under its kind, never on the kind's line or a third.
        let lines = |words: &[&str]| -> Vec<egui::Rect> {
            let mut r: Vec<_> = (texts.iter())
                .filter(|(t, _)| words.contains(&t.as_str()))
                .map(|(_, r)| *r)
                .collect();
            r.sort_by(|a, b| a.top().total_cmp(&b.top()));
            r
        };
        let kinds = lines(&["Positions Test", "Dynamic Poise", "Cycle"]);
        let settles = lines(&["Settle"]);
        let eaches = lines(&["Each Position", "Each Stop"]);
        // None for the third, held in one position (#3706).
        assert_eq!((kinds.len(), settles.len(), eaches.len()), (5, 4, 4), "{w}");
        for (row, k) in [0, 1, 3, 4].into_iter().enumerate() {
            let line2 = settles[row];
            assert!(
                line2.top() >= kinds[k].bottom(),
                "{w}: step {k} Settle on line 1"
            );
            assert!(
                kinds
                    .get(k + 1)
                    .is_none_or(|next| line2.bottom() <= next.top()),
                "{w}: step {k} Settle past its row"
            );
            assert!(
                (eaches[row].center().y - line2.center().y).abs() < 1.0,
                "{w}: step {k} Each not beside Settle: {texts:?}"
            );
        }
        // A Cycle's Settle is on its Until's line, never a third (Hugh 199).
        let untils = lines(&["until it stops", "until hours after winding"]);
        let cycles = lines(&["Cycle"]);
        assert_eq!(cycles.len(), untils.len(), "{w}: a Until per Cycle");
        for (cycle, until) in cycles.iter().zip(&untils).skip(1) {
            let settle = (settles.iter().find(|r| r.top() >= cycle.bottom())).unwrap();
            assert!(
                (settle.center().y - until.center().y).abs() < 1.0,
                "{w}: Settle not on its Until's line: {settle:?} {until:?}"
            );
        }
        // A Cycle and a Full Wind test each show their own positions' set.
        assert_eq!(lines(&["6 Positions"]).len(), 2, "{w}: {texts:?}");
        // Every text inside the window.
        for (t, r) in &texts {
            assert!(r.right() <= w + 0.5, "{w}: {t} at {r:?}");
        }
        if w < 1500.0 {
            assert!(new_plan.top() > caption.bottom(), "{w}: under the card");
        } else {
            assert!(new_plan.left() > caption.right(), "{w}: beside the card");
        }
    }
}

/// Frames of Settings at Test Plans, 2560 by 1383, the last with
/// `events`; the last's texts, with where each was drawn.
fn plans_shown(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    app.settings_tab = Some(settings_window::Tab::TestPlans);
    let input = |events| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(2560.0, 1383.0),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run(input(events), |ctx| app.settings_window(ctx));
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// A click at `at`, then `typed` and Return.
fn click_and_type(app: &mut TimegrapherApp, ctx: &egui::Context, at: egui::Pos2, typed: &str) {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
        plans_shown(app, ctx, vec![e]);
    }
    plans_shown(app, ctx, vec![]);
    plans_shown(app, ctx, vec![egui::Event::Text(typed.into())]);
    let enter = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    };
    plans_shown(app, ctx, vec![enter(true), enter(false)]);
    plans_shown(app, ctx, vec![]);
}

/// A plan's name has the pencil after it, as a station's has (Hugh 211
/// on #3340): a click on the pencil, or on the name, selects the whole
/// name, so what is typed replaces it.
#[test]
fn a_plans_pencil_or_name_selects_the_name_to_type_over() {
    let ctx = themed();
    let mut app = app_with("pencil", &[morning()]);
    plans_shown(&mut app, &ctx, vec![]);
    let texts = plans_shown(&mut app, &ctx, vec![]);
    // Inside the name, between its letters: the whole of it still goes.
    let name = *find(&texts, "Morning Check");
    let inside = egui::pos2(name.left() + 30.0, name.center().y);
    click_and_type(&mut app, &ctx, inside, "Dawn");
    assert_eq!(app.plans.list()[0].name, "Dawn", "{:?}", app.plans.error);
    // The pencil after it.
    let mut app = app_with("pencil", &[morning()]);
    let ctx = themed();
    plans_shown(&mut app, &ctx, vec![]);
    let texts = plans_shown(&mut app, &ctx, vec![]);
    let name = *find(&texts, "Morning Check");
    let pencil = egui::pos2(name.right() + 6.0 + 7.0, name.center().y);
    click_and_type(&mut app, &ctx, pencil, "Dusk");
    assert_eq!(app.plans.list()[0].name, "Dusk", "{:?}", app.plans.error);
}

/// A Cycle's hours are typed as hours: "24" with ":30" after it is 24 h
/// 30 min, shown as 24.5 h (#3462).
#[test]
fn a_cycles_hours_are_typed_as_hours() {
    let ctx = themed();
    let until = plan::Until::ForH { h: 24.0 };
    let plan = Plan {
        name: "Hours".into(),
        steps: vec![Step::cycle(RunDownPositions::CycleSix, until)],
    };
    let mut app = app_with("hours", &[plan]);
    plans_shown(&mut app, &ctx, vec![]);
    let texts = plans_shown(&mut app, &ctx, vec![]);
    // Clicked between the number and its h.
    let hours = *find(&texts, "24 h");
    let end = egui::pos2(hours.left() + 0.6 * hours.width(), hours.center().y);
    click_and_type(&mut app, &ctx, end, ":30");
    let until = plan::Until::ForH { h: 24.5 };
    let kept = &app.plans.list()[0].steps[0];
    assert_eq!(*kept, Step::cycle(RunDownPositions::CycleSix, until));
    find(&plans_shown(&mut app, &ctx, vec![]), "24.5 h");
}

/// Each time box on a plan's card has a ⏷ of common times: one picked is
/// kept, in the box it was picked in (#4686).
#[test]
fn a_plans_times_are_picked_from_their_lists() {
    let ctx = themed();
    let until = plan::Until::ForH { h: 30.0 };
    let cycle = Step::cycle(RunDownPositions::CycleSix, until).timed(25.0, 90.0);
    let test = Step::positions_test(Wind::FullWind).timed(26.0, 91.0);
    let plan = Plan {
        name: "Picked".into(),
        steps: vec![cycle, test],
    };
    let mut app = app_with("picked", &[plan]);
    plans_shown(&mut app, &ctx, vec![]);
    let mut pick = |shown: &str, gone: &str, wanted: &str| {
        let texts = plans_shown(&mut app, &ctx, vec![]);
        let text = *find(&texts, shown);
        // The ⏷ is the last of the box, whose text starts 14 in from its left.
        let x = text.left() - 14.0 + 48.0 + fields::COMBO_CHROME_W - 12.0;
        click_at(&mut app, &ctx, egui::pos2(x, text.center().y));
        let texts = plans_shown(&mut app, &ctx, vec![]);
        let offered = |w: &str| texts.iter().any(|(t, _)| t == w);
        assert!(!offered(gone), "{gone} offered for {shown}: {texts:?}");
        click_words(&mut app, &ctx, wanted);
        app.plans.list()[0].steps.clone()
    };
    let steps = pick("30 h", "30 min", "36 h");
    let until = plan::Until::ForH { h: 36.0 };
    let cycle = Step::cycle(RunDownPositions::CycleSix, until);
    assert_eq!(steps[0], cycle.clone().timed(25.0, 90.0));
    let steps = pick("25 s", "30 min", "10 s");
    assert_eq!(steps[0].timings(), (10.0, 90.0));
    let steps = pick("90 s", "3 min", "30 min");
    assert_eq!(steps[0], cycle.timed(10.0, 1800.0));
    let steps = pick("26 s", "3 min", "1 min");
    assert_eq!(steps[1].timings(), (60.0, 91.0));
    let steps = pick("91 s", "1 h", "3 min");
    assert_eq!(steps[1].timings(), (60.0, 180.0));
}

/// Tab goes from one time box to the next, past its ⏷, so a time typed
/// straight after it is kept (#4695).
#[test]
fn tab_from_a_plans_time_reaches_the_next_box() {
    let ctx = themed();
    let plan = Plan {
        name: "Tabbed".into(),
        steps: vec![Step::positions_test(Wind::FullWind).timed(25.0, 90.0)],
    };
    let mut app = app_with("tabbed", &[plan]);
    plans_shown(&mut app, &ctx, vec![]);
    let texts = plans_shown(&mut app, &ctx, vec![]);
    click_at(&mut app, &ctx, find(&texts, "25 s").center());
    let key = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let none = egui::Modifiers::NONE;
    plans_shown(&mut app, &ctx, vec![key(egui::Key::Tab, none)]);
    plans_shown(&mut app, &ctx, vec![]);
    // In the box Tab reached: all of it typed over.
    let typed = egui::Event::Text("77 s".into());
    for e in [key(egui::Key::A, egui::Modifiers::COMMAND), typed] {
        plans_shown(&mut app, &ctx, vec![e]);
    }
    plans_shown(&mut app, &ctx, vec![key(egui::Key::Enter, none)]);
    plans_shown(&mut app, &ctx, vec![]);
    let kept = app.plans.list()[0].steps[0].timings();
    assert_eq!(kept, (25.0, 77.0));
}

/// Plan cards fill upwards (Hugh 211 on #3340): three across at 2560, a
/// tall plan first, then four of one step. The fourth goes under the
/// second, beside the tall one, not under it; New Plan goes under the
/// fourth.
#[test]
fn plan_cards_fill_upwards_beside_a_tall_one() {
    let short = |name: &str| Plan {
        name: name.into(),
        steps: vec![Step::positions_test(Wind::FullWind)],
    };
    let ctx = themed();
    let plans = [morning(), short("B"), short("C"), short("D"), short("E")];
    let mut app = app_with("masonry", &plans);
    plans_shown(&mut app, &ctx, vec![]);
    let texts = plans_shown(&mut app, &ctx, vec![]);
    let at = |w: &str| *find(&texts, w);
    let (tall, b, c, d, e) = (at("Morning Check"), at("B"), at("C"), at("D"), at("E"));
    // The tall card's foot: the lowest text in its column.
    let foot = (texts.iter())
        .filter(|(_, r)| (r.left() - tall.left()).abs() < b.left() - tall.left() - 1.0)
        .filter(|(_, r)| r.left() >= tall.left() - 40.0)
        .map(|(_, r)| r.bottom())
        .fold(f32::MIN, f32::max);
    assert!((d.left() - b.left()).abs() < 0.5, "D under B: {d:?} {b:?}");
    assert!((e.left() - c.left()).abs() < 0.5, "E under C: {e:?} {c:?}");
    assert!(d.top() > b.bottom() && d.top() < foot, "{d:?} {foot}");
    // New Plan in the shortest column, the leftmost of the two: under D.
    let new_plan = at(words::NEW_PLAN_NAME);
    let x = new_plan.center().x;
    assert!(x > b.left() && x < c.left(), "{new_plan:?}");
    assert!(new_plan.top() > d.bottom(), "{new_plan:?}");
}

/// A click on the last text drawn `words` in Settings › Test Plans.
fn click_words(app: &mut TimegrapherApp, ctx: &egui::Context, words: &str) {
    let texts = plans_shown(app, ctx, vec![]);
    let (_, r) = (texts.iter().rev().find(|(t, _)| t == words))
        .unwrap_or_else(|| panic!("{words:?} in {texts:?}"));
    click_at(app, ctx, r.center());
}

/// A click at `at` in Settings › Test Plans.
fn click_at(app: &mut TimegrapherApp, ctx: &egui::Context, at: egui::Pos2) {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
        plans_shown(app, ctx, vec![e]);
    }
    plans_shown(app, ctx, vec![]);
}

/// Peter's run, set by clicks alone: a Cycle through Dial Down and 4:30
/// Down for 36 h, kept in the plan's file as each click is made. Down to
/// one position its Settle and Each Position go from the card (#3706), and
/// back at two they are as they were (#3705).
#[test]
fn a_cycle_of_dial_down_and_4_30_is_set_by_clicks() {
    let ctx = themed();
    let until = plan::Until::ForH { h: 36.0 };
    let plan = Plan {
        name: "Two Down".into(),
        steps: vec![Step::cycle(RunDownPositions::CycleSix, until).timed(25.0, 90.0)],
    };
    let mut app = app_with("two-down", &[plan]);
    app.position_names = position::Names::HourDown;
    plans_shown(&mut app, &ctx, vec![]);
    let kept = |app: &TimegrapherApp| {
        let path = app.plans.path.clone().unwrap();
        plan::store::PlanStore::open_at(&path, &[]).unwrap().plans[0].steps[0].clone()
    };
    let step = |ps: &[&str]| {
        let ps = match ps {
            [p] => RunDownPositions::One(p.to_string()),
            ps => RunDownPositions::Chosen(ps.iter().map(|p| p.to_string()).collect()),
        };
        Step::cycle(ps, until).timed(25.0, 90.0)
    };
    click_words(&mut app, &ctx, "6 Positions");
    click_words(&mut app, &ctx, "Dial Up/Down");
    click_words(&mut app, &ctx, "Dial Up");
    assert_eq!(kept(&app), step(&["CB"]));
    let texts = plans_shown(&mut app, &ctx, vec![]);
    assert!(!texts.iter().any(|(t, _)| t == "Settle"), "{texts:?}");
    click_words(&mut app, &ctx, "4:30 Down");
    assert_eq!(kept(&app), step(&["CB", "10H30"]));
    let texts = plans_shown(&mut app, &ctx, vec![]);
    find(&texts, "Settle");
    find(&texts, "Dial Down, 4:30 Down");
    find(&texts, "In this order: Dial Down, 4:30 Down");
}
