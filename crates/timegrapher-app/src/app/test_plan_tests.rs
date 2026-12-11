//! The Test Plan pane and its Edit Plan sheet (#3062, A3): the pane first
//! among the tests and hidden until wanted; plans made, edited and kept
//! through core's store; the steps listed before the start with each
//! state at the right in a wide window and under its settings in a narrow
//! one, never cut; New Test setting the plan up; Start Plan greyed.

use super::*;
use crate::app::tests::themed;
use timegrapher_core::plan::{words, Plan, RunDownPositions, Step, Wind};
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
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::DynamicPoise { stops: 12 },
            Step::HoldAPosition {
                position: "CH".into(),
                for_s: None,
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
            Step::RunDown {
                positions: RunDownPositions::CycleSix,
            },
        ],
    }
}

/// An app whose plans are kept in the scratch folder `name`, with
/// `plans` saved there through the Edit Plan sheet.
fn app_with(name: &str, plans: &[Plan]) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.plans = test_plan_pane::Plans::at(Some(scratch(name).join("plans.json")));
    for p in plans {
        app.plans.sheet = Some(plan_sheet::Sheet::new_plan());
        let sheet = app.plans.sheet.as_mut().unwrap();
        sheet.name = p.name.clone();
        sheet.steps = p.steps.clone();
        app.save_plan_pressed();
        assert!(
            app.plans.sheet.is_none(),
            "{:?}",
            app.plans.sheet.as_ref().map(|s| &s.error)
        );
    }
    app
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
fn drawn_by(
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
fn a_plan_saved_from_the_sheet_is_kept_and_picked_and_another_of_its_name_is_refused() {
    let mut app = app_with("save", &[morning()]);
    let path = app.plans.path.clone().unwrap();
    assert_eq!(app.bench.test.plan.as_deref(), Some("Morning Check"));
    assert_eq!(app.plan_picked(), Some(&morning()));
    // Kept on disk: a fresh read finds it.
    let again = test_plan_pane::Plans::at(Some(path.clone()));
    assert_eq!(again.list(), [morning()]);
    // A new plan of the same name, case aside, is refused with core's
    // words, and the sheet stays open saying so.
    app.plans.sheet = Some(plan_sheet::Sheet::new_plan());
    app.plans.sheet.as_mut().unwrap().name = " morning check ".into();
    app.save_plan_pressed();
    let sheet = app.plans.sheet.as_ref().expect("still open");
    assert_eq!(
        sheet.error.as_deref(),
        Some("A plan called \"morning check\" is already kept")
    );
    assert_eq!(app.plans.list().len(), 1);
    // Edit Steps… on it keeps it in its place under a new name.
    let mut edit = plan_sheet::Sheet::edit(&morning());
    edit.name = "Full Check".into();
    app.plans.sheet = Some(edit);
    app.save_plan_pressed();
    let names: Vec<&str> = app.plans.list().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Full Check"]);
    assert_eq!(
        app.plan_picked().map(|p| p.name.as_str()),
        Some("Full Check")
    );
}

#[test]
fn save_plan_is_greyed_without_a_name_or_a_step() {
    let mut s = plan_sheet::Sheet::new_plan();
    assert_eq!(
        s.save_why_not(),
        Some("Give the plan a name"),
        "a new plan has no name yet"
    );
    s.name = "   ".into();
    assert_eq!(s.save_why_not(), Some("Give the plan a name"));
    s.name = "Quick".into();
    assert_eq!(s.save_why_not(), None);
    s.steps.clear();
    assert_eq!(s.save_why_not(), Some("Add a step first"));
    // Nothing is kept while it is greyed.
    let mut app = app_with("greyed", &[]);
    app.plans.sheet = Some(s);
    app.save_plan_pressed();
    assert!(app.plans.sheet.is_some() && app.plans.list().is_empty());
}

#[test]
fn the_sheet_moves_takes_out_and_adds_steps() {
    let mut s = plan_sheet::Sheet::edit(&morning());
    let kinds =
        |s: &plan_sheet::Sheet| -> Vec<&str> { s.steps.iter().map(words::step_name).collect() };
    s.ask_row(1, plan_sheet::RowAsk::Up);
    assert_eq!(
        kinds(&s),
        [
            "Dynamic Poise",
            "Positions Test",
            "Hold a Position",
            "Positions Test",
            "Run Down"
        ]
    );
    // The first can't go up, nor the last down.
    s.ask_row(0, plan_sheet::RowAsk::Up);
    s.ask_row(4, plan_sheet::RowAsk::Down);
    assert_eq!(kinds(&s)[0], "Dynamic Poise");
    assert_eq!(kinds(&s)[4], "Run Down");
    s.ask_row(3, plan_sheet::RowAsk::Down);
    assert_eq!(kinds(&s)[3..], ["Run Down", "Positions Test"]);
    s.ask_row(2, plan_sheet::RowAsk::Remove);
    assert_eq!(
        kinds(&s),
        [
            "Dynamic Poise",
            "Positions Test",
            "Run Down",
            "Positions Test"
        ]
    );
    // Add Step offers the four kinds, each as it starts.
    let offered: Vec<&str> = plan_sheet::kinds().iter().map(words::step_name).collect();
    assert_eq!(
        offered,
        [
            "Positions Test",
            "Dynamic Poise",
            "Hold a Position",
            "Run Down"
        ]
    );
    let names = position::Names::default();
    let lines: Vec<String> = plan_sheet::kinds()
        .iter()
        .map(|k| words::settings_line(k, names))
        .collect();
    assert_eq!(
        lines,
        [
            "Full Wind",
            "8 Stops",
            "DU until 24 h after winding",
            "Current Position Only"
        ]
    );
}

#[test]
fn before_the_start_the_pane_lists_the_steps_with_the_specs_words() {
    let mut app = app_with("words", &[morning()]);
    let texts = drawn(&mut app, 2560.0);
    for w in [
        "Morning Check · 5 steps",
        words::BEFORE_START,
        "Positions Test",
        "Full Wind",
        "Dynamic Poise",
        "12 Stops",
        "Hold a Position",
        "DU until 24 h after winding",
        "24 Hours After",
        "Run Down",
        "Cycle DU DD CD CL CU CR",
        "After step 1",
        "After step 2",
        "Due 24 h after winding",
        "After step 4",
    ] {
        find(&texts, w);
    }
}

#[test]
fn each_state_sits_at_its_rows_right_when_wide_and_under_its_settings_when_narrow() {
    let mut app = app_with("widths", &[morning()]);
    for w in [2560.0, 1000.0, 800.0] {
        let texts = drawn(&mut app, w);
        let settings = *find(&texts, "12 Stops");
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
    let settings = *find(&texts, "12 Stops");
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
    // On bench 0, Edit Steps… on Morning Check renames it.
    let mut edit = plan_sheet::Sheet::edit(&morning());
    edit.name = "Dawn Check".into();
    app.plans.sheet = Some(edit);
    app.save_plan_pressed();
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
    // The spec's five steps hold 12 poise stops, which this build doesn't
    // run yet (A2); it runs their Run Down (A5).
    assert_eq!(
        app.start_plan_why_not().as_deref(),
        Some(
            "This build runs Positions Test, Hold a Position, Run Down and 8-stop Dynamic Poise \
             steps. 12 or 16 stops come in a later build"
        )
    );
    assert_eq!(app.start_plan_why_not().as_deref(), Some(plan_run::NOT_YET));
}

#[test]
fn with_no_plan_picked_edit_steps_and_new_test_say_where_to_choose_one() {
    assert_eq!(
        test_plan_pane::NO_PLAN,
        "Choose a plan in the Plan menu first, or make one there with New Plan…"
    );
}

#[test]
fn a_hold_offers_whole_hours_then_until_24_h_after_winding() {
    let names = position::Names::default();
    let words: Vec<String> = plan_sheet::hold_choices("CL", None, names)
        .into_iter()
        .map(|(_, w)| w)
        .collect();
    assert_eq!(
        words,
        [
            "for 1 h",
            "for 2 h",
            "for 4 h",
            "for 8 h",
            "for 12 h",
            "until 24 h after winding"
        ]
    );
    // A length kept from elsewhere is offered too, so it shows.
    let kept: Vec<String> = plan_sheet::hold_choices("CL", Some(600.0), names)
        .into_iter()
        .map(|(_, w)| w)
        .collect();
    assert_eq!(
        kept,
        [
            "for 1 h",
            "for 2 h",
            "for 4 h",
            "for 8 h",
            "for 12 h",
            "until 24 h after winding",
            "for 10:00"
        ]
    );
    let last = plan_sheet::hold_choices("CL", Some(600.0), names).pop();
    assert_eq!(last, Some((Some(600.0), "for 10:00".to_string())));
}

#[test]
fn the_help_gives_the_steps_in_the_panes_own_words() {
    assert!(help::TEST_PLAN.contains(
        &"1. Choose a plan in the Plan menu; New Plan… there makes one, and Edit Steps… \
          changes its name and its steps."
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
