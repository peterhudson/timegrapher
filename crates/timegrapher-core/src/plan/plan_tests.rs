//! Test plans: the model, the store, the run record, the "what next"
//! rule with its 24 h due time from the wind, and the pane's words.

use std::fs;
use std::path::PathBuf;

use super::store::{self, PlanStore};
use super::words;
use super::*;
use crate::position_names::PositionNames;

const H: f64 = 3600.0;

/// A run id as `store::new_run_id` makes them.
const RUN_ID: &str = "0123456789abcdef";

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-plans-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

/// The five-step plan the spec's sim test runs.
fn morning() -> Plan {
    Plan {
        name: "Morning Check".into(),
        steps: vec![
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::DynamicPoise { stops: 12 },
            Step::HoldAPosition {
                position: "CL".into(),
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

/// 2026-12-09 09:00:00 UTC, and a UTC time `h` hours after it.
const T0: f64 = 1_796_806_800.0;
fn utc(h: f64) -> String {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(T0 + h * H);
    crate::recorder::utc(t)
}

fn run_of(plan: &Plan, wound_h: Option<f64>) -> Run {
    let wound = wound_h.map(utc);
    Run::new(RUN_ID.into(), "w1", plan, &utc(0.0), wound.as_deref()).unwrap()
}

fn at(h: f64) -> f64 {
    T0 + h * H
}

#[test]
fn a_24_hours_after_step_is_due_24_h_after_the_wind_not_the_start() {
    let plan = morning();
    // Wound at the start: due 24.0 h on.
    let run = run_of(&plan, None);
    assert_eq!(plan.steps[3].due_unix(run.wound_unix()), Some(at(24.0)));
    // Wound 1.5 h before Start Plan (the user gave the time): due 22.5 h
    // after the start, never 24 h after it.
    let run = run_of(&plan, Some(-1.5));
    assert!(run.wound_given);
    assert_eq!(plan.steps[3].due_unix(run.wound_unix()), Some(at(22.5)));
    // No other step has a time of its own.
    for i in [0, 1, 2, 4] {
        assert_eq!(plan.steps[i].due_unix(run.wound_unix()), None, "{i}");
    }
}

/// Run the steps before `i`, each ending at the hour given.
fn ran(run: &mut Run, ends: &[f64]) {
    let mut from = 0.0;
    for (i, &end) in ends.iter().enumerate() {
        run.begin(i, &utc(from)).unwrap();
        run.end(i, &utc(end), Some(&format!("take {i}"))).unwrap();
        from = end;
    }
}

#[test]
fn the_steps_run_in_order_and_a_24_h_step_waits_for_its_time() {
    let plan = morning();
    let mut run = run_of(&plan, Some(-1.5));
    assert_eq!(next(&run, at(0.0)), Next::Start(0));
    run.begin(0, &utc(0.0)).unwrap();
    assert_eq!(next(&run, at(0.5)), Next::Running(0));
    run.end(0, &utc(1.0), Some("take 0")).unwrap();
    assert_eq!(next(&run, at(1.0)), Next::Start(1));
    run.begin(1, &utc(1.0)).unwrap();
    run.end(1, &utc(2.0), None).unwrap();
    // Hold CL until 24 h after winding: 22.5 h after the start.
    assert_eq!(next(&run, at(2.0)), Next::Start(2));
    run.begin(2, &utc(2.0)).unwrap();
    assert_eq!(next(&run, at(22.4)), Next::Running(2));
    assert_eq!(next(&run, at(22.5)), Next::End(2));
    run.end(2, &utc(22.5), Some("take 2")).unwrap();
    assert_eq!(next(&run, at(22.5)), Next::Start(3));
}

#[test]
fn a_24_h_step_after_a_short_step_waits_then_starts() {
    let plan = Plan {
        name: "Two".into(),
        steps: vec![
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
        ],
    };
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    assert_eq!(
        next(&run, at(1.0)),
        Next::Wait {
            step: 1,
            at_unix: at(24.0)
        }
    );
    assert_eq!(
        next(&run, at(23.99)),
        Next::Wait {
            step: 1,
            at_unix: at(24.0)
        }
    );
    assert_eq!(next(&run, at(24.0)), Next::Start(1));
    // Due inside a break: it starts at resume, whenever that is.
    assert_eq!(next(&run, at(30.0)), Next::Start(1));
}

#[test]
fn a_hold_for_a_time_ends_after_it_and_until_24_h_ends_at_once_when_past() {
    let hold = Step::HoldAPosition {
        position: "CL".into(),
        for_s: Some(1800.0),
    };
    assert_eq!(hold.hold_ends_unix(at(2.0), at(0.0)), Some(at(2.5)));
    let until = Step::HoldAPosition {
        position: "CL".into(),
        for_s: None,
    };
    assert_eq!(until.hold_ends_unix(at(2.0), at(0.0)), Some(at(24.0)));
    assert_eq!(until.hold_ends_unix(at(25.0), at(0.0)), Some(at(25.0)));
    assert_eq!(until.held(), Some(Position::H6));
    assert_eq!(
        Step::DynamicPoise { stops: 8 }.hold_ends_unix(at(2.0), at(0.0)),
        None
    );
}

#[test]
fn steps_after_a_run_down_never_start() {
    let mut plan = morning();
    plan.steps.swap(3, 4); // Run Down now fourth, 24 Hours After fifth.
    assert!(plan.never_starts(4));
    assert!(!plan.never_starts(3));
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0, 24.0]);
    assert_eq!(next(&run, at(24.0)), Next::Start(3));
    run.begin(3, &utc(24.0)).unwrap();
    assert_eq!(next(&run, at(60.0)), Next::Running(3));
    run.end(3, &utc(62.0), Some("run down")).unwrap();
    assert_eq!(next(&run, at(62.0)), Next::Done);
    assert_eq!(row_state(&run, 4, at(62.0)), Some(RowState::NeverStarts));
}

#[test]
fn a_stopped_run_starts_nothing_more_and_a_finished_one_is_done() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    run.begin(0, &utc(0.0)).unwrap();
    run.stopped = Some(utc(0.2));
    assert_eq!(next(&run, at(0.2)), Next::Done);
    assert!(run.end(0, &utc(0.2), None).is_err());
    let mut plan = morning();
    plan.steps.truncate(2);
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0]);
    assert_eq!(next(&run, at(2.0)), Next::Done);
}

#[test]
fn a_step_begins_once_and_ends_once() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    assert!(run.end(0, &utc(1.0), None).is_err());
    run.begin(0, &utc(0.0)).unwrap();
    assert!(run.begin(0, &utc(0.1)).is_err());
    run.end(0, &utc(1.0), Some("t")).unwrap();
    assert!(run.end(0, &utc(1.1), None).is_err());
    assert!(run.begin(9, &utc(1.0)).is_err());
    assert_eq!(
        run.link(0),
        PlanLink {
            run: RUN_ID.into(),
            step: 1
        }
    );
}

#[test]
fn each_row_says_where_its_step_stands() {
    let plan = morning();
    let mut run = run_of(&plan, Some(-1.5));
    assert_eq!(row_state(&run, 0, at(0.0)), None);
    ran(&mut run, &[1.25]);
    run.begin(1, &utc(1.25)).unwrap();
    let rows: Vec<_> = (0..5)
        .map(|i| row_state(&run, i, at(1.5)).map(words::row_state_utc))
        .collect();
    assert_eq!(
        rows,
        [
            Some("Done 10:15 · 1:15:00".to_string()),
            Some("15:00 so far".into()),
            Some("After step 2".into()),
            Some("Due 07:30 Thu, 24 h after winding".into()),
            Some("After step 4".into()),
        ]
    );
    run.end(1, &utc(2.0), None).unwrap();
    run.begin(2, &utc(2.0)).unwrap();
    assert_eq!(
        row_state(&run, 2, at(3.0))
            .map(words::row_state_utc)
            .as_deref(),
        Some("1:00:00 of 20:30:00")
    );
}

#[test]
fn before_the_start_each_row_says_when_its_step_comes() {
    // The first step starts with Start Plan; the 24 Hours After step waits
    // for the wind; a step after the Run Down never starts, a 24 Hours
    // After one included.
    let mut plan = morning();
    plan.steps.push(Step::PositionsTest {
        wind: Wind::FullWind,
    });
    plan.steps.push(Step::PositionsTest {
        wind: Wind::DayAfter,
    });
    let rows: Vec<_> = (0..8)
        .map(|i| row_before_start(&plan, i).map(words::row_state_utc))
        .collect();
    assert_eq!(
        rows,
        [
            None,
            Some("After step 1".to_string()),
            Some("After step 2".into()),
            Some("Due 24 h after winding".into()),
            Some("After step 4".into()),
            Some("Never starts: after a Run Down".into()),
            Some("Never starts: after a Run Down".into()),
            None,
        ]
    );
    // A plan whose first step is 24 Hours After has no Full Wind test to
    // pair with: it says so (Hugh 160 and Norm 190 on #3095).
    let day_after = Plan {
        name: "Next Day".into(),
        steps: vec![Step::PositionsTest {
            wind: Wind::DayAfter,
        }],
    };
    assert_eq!(
        row_before_start(&day_after, 0),
        Some(RowState::NeedsFullWind)
    );
}

#[test]
fn the_pane_and_status_bar_say_the_specs_words_whole() {
    let plan = morning();
    assert_eq!(words::plan_title(&plan), "Morning Check · 5 steps");
    let one = Plan {
        name: " Quick ".into(),
        steps: vec![Step::DynamicPoise { stops: 8 }],
    };
    assert_eq!(words::plan_title(&one), "Quick · 1 step");
    assert_eq!(
        words::BEFORE_START,
        "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card."
    );
    assert_eq!(
        words::AFTER_RUN_DOWN,
        "Steps after a Run Down never start: it ends when the watch stops."
    );
    assert_eq!(words::NOT_WHILE_RUNNING, "Not while the plan runs");
    assert_eq!(
        words::NEEDS_STAND,
        "A plan turns the watch: set up a stand on this station first"
    );
    let run = run_of(&plan, None);
    assert_eq!(
        words::running_title_utc(&run, "Explorer"),
        "Morning Check · Explorer · started 09:00, wound fully"
    );
    let run = run_of(&plan, Some(-1.5));
    assert_eq!(
        words::running_title_utc(&run, "Explorer"),
        "Morning Check · Explorer · started 09:00, wound at 07:30"
    );
    assert_eq!(
        words::status_bar(&run, "Explorer", 1),
        "Test Plan · Explorer · Morning Check, step 2 of 5, Dynamic Poise"
    );
}

#[test]
fn each_step_names_itself_and_its_settings() {
    let crown = PositionNames::Crown;
    let lines: Vec<_> = morning()
        .steps
        .iter()
        .map(|s| {
            format!(
                "{} / {}",
                words::step_name(s),
                words::settings_line(s, crown)
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            "Positions Test / Full Wind",
            "Dynamic Poise / 12 Stops",
            "Hold a Position / CL until 24 h after winding",
            "Positions Test / 24 Hours After",
            "Run Down / Cycle DU DD CD CL CU CR",
        ]
    );
    let hold = Step::HoldAPosition {
        position: "CL".into(),
        for_s: Some(7200.0),
    };
    assert_eq!(words::settings_line(&hold, crown), "CL for 2 h");
    assert_eq!(
        words::settings_line(&hold, PositionNames::HourDown),
        "12D for 2 h"
    );
    // A length that isn't whole hours reads as the take's length does.
    let short_hold = Step::HoldAPosition {
        position: "CL".into(),
        for_s: Some(600.0),
    };
    assert_eq!(words::settings_line(&short_hold, crown), "CL for 10:00");
    // An hour and a half is not whole hours: it reads as a length.
    let half_hours = Step::HoldAPosition {
        position: "CL".into(),
        for_s: Some(5400.0),
    };
    assert_eq!(words::settings_line(&half_hours, crown), "CL for 1:30:00");
    let line = |p| words::settings_line(&Step::RunDown { positions: p }, crown);
    assert_eq!(line(RunDownPositions::Current), "Current Position Only");
    assert_eq!(
        line(RunDownPositions::CycleList),
        "Cycle the Positions Test's List"
    );
    assert_eq!(
        line(RunDownPositions::Chosen(vec!["CH".into(), "9H".into()])),
        "Cycle DU CD"
    );
}

#[test]
fn a_plan_with_a_bad_step_is_refused() {
    let with = |s: Step| Plan {
        name: "P".into(),
        steps: vec![s],
    };
    assert!(with(Step::DynamicPoise { stops: 16 }).check().is_ok());
    assert!(with(Step::DynamicPoise { stops: 10 }).check().is_err());
    for bad in [Some(0.0), Some(-5.0), Some(f64::NAN), Some(f64::INFINITY)] {
        let s = Step::HoldAPosition {
            position: "DU".into(),
            for_s: bad,
        };
        assert!(with(s).check().is_err(), "{bad:?}");
    }
    let s = Step::HoldAPosition {
        position: "sideways".into(),
        for_s: None,
    };
    assert!(with(s).check().is_err());
    for list in [vec![], vec!["DU".to_string(), "nowhere".to_string()]] {
        let s = Step::RunDown {
            positions: RunDownPositions::Chosen(list),
        };
        assert!(with(s).check().is_err());
    }
    assert!(Plan {
        name: " ".into(),
        steps: morning().steps
    }
    .check()
    .is_err());
    assert!(Plan {
        name: "Empty".into(),
        steps: vec![]
    }
    .check()
    .is_err());
}

#[test]
fn a_plan_is_kept_in_this_form() {
    let plan = Plan {
        name: "P".into(),
        steps: vec![
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
            Step::HoldAPosition {
                position: "6H".into(),
                for_s: Some(600.0),
            },
            Step::RunDown {
                positions: RunDownPositions::Chosen(vec!["CH".into()]),
            },
        ],
    };
    let json = serde_json::to_string(&plan).unwrap();
    assert_eq!(
        json,
        r#"{"name":"P","steps":[{"kind":"positions-test","wind":"24-hours-after"},{"kind":"hold-a-position","position":"6H","for_s":600.0},{"kind":"run-down","positions":{"chosen":["CH"]}}]}"#
    );
    assert_eq!(serde_json::from_str::<Plan>(&json).unwrap(), plan);
    // A step kind this build doesn't know, or a field it doesn't, is
    // refused, not dropped.
    assert!(serde_json::from_str::<Step>(r#"{"kind":"warp"}"#).is_err());
    assert!(serde_json::from_str::<Step>(r#"{"kind":"dynamic-poise","stops":8,"x":1}"#).is_err());
}

#[test]
fn plans_are_saved_renamed_and_removed_by_name() {
    let mut s = PlanStore::default();
    s.save(morning(), None).unwrap();
    let mut other = morning();
    other.name = "morning check ".into();
    assert!(
        s.save(other.clone(), None).is_err(),
        "same name, other case"
    );
    other.name = "Evening".into();
    s.save(other, None).unwrap();
    // Renamed in place, keeping its place in the menu.
    let mut renamed = morning();
    renamed.name = "Morning Long".into();
    s.save(renamed, Some("Morning Check")).unwrap();
    let names: Vec<_> = s.plans.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Morning Long", "Evening"]);
    // Renamed onto another's name: refused.
    let mut clash = morning();
    clash.name = "Evening".into();
    assert!(s.save(clash, Some("Morning Long")).is_err());
    assert!(s.get("evening").is_some());
    assert!(s.remove("EVENING"));
    assert!(!s.remove("Evening"));
    assert_eq!(s.plans.len(), 1);
}

#[test]
fn the_plan_store_is_written_whole_and_a_bad_change_leaves_it() {
    let d = scratch("store");
    let p = d.join(store::STORE_FILE);
    assert_eq!(PlanStore::load_from(&p).unwrap(), PlanStore::default());
    PlanStore::update_at(&p, |s| s.save(morning(), None)).unwrap();
    let before = fs::read_to_string(&p).unwrap();
    assert!(
        before.starts_with("{\n  \"schema\": \"timegrapher.plans/1\""),
        "{before}"
    );
    let bad = PlanStore::update_at(&p, |s| {
        s.plans.push(Plan {
            name: "Bad".into(),
            steps: vec![],
        });
        Ok(())
    });
    assert!(bad.is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), before);
    fs::write(&p, before.replace("plans/1", "plans/9")).unwrap();
    assert!(PlanStore::load_from(&p).is_err());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn two_changes_at_once_both_keep() {
    let d = scratch("race");
    let p = d.join(store::STORE_FILE);
    let threads: Vec<_> = (0..8)
        .map(|i| {
            let p = p.clone();
            std::thread::spawn(move || {
                let mut plan = morning();
                plan.name = format!("Plan {i}");
                PlanStore::update_at(&p, |s| s.save(plan, None)).unwrap();
            })
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    assert_eq!(PlanStore::load_from(&p).unwrap().plans.len(), 8);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_run_is_kept_new_in_its_watch_and_changed_whole() {
    let d = scratch("run");
    let mut run = run_of(&morning(), None);
    run.id = store::new_run_id();
    let p = store::create_run(&d, &run).unwrap();
    assert_eq!(p, d.join("plan-runs").join(format!("{}.json", run.id)));
    assert!(store::is_run_id(&run.id), "{}", run.id);
    // Made new: a second run of the same id is refused, the first kept.
    assert!(store::create_run(&d, &run).is_err());
    assert_eq!(store::load_run(&p).unwrap(), run);
    let back = store::update_run(&p, |r| r.begin(0, &utc(0.0))).unwrap();
    assert_eq!(back.steps[0].began.as_deref(), Some(utc(0.0).as_str()));
    let kept = fs::read_to_string(&p).unwrap();
    // A refused change, a changed id or an unreadable time leave it.
    assert!(store::update_run(&p, |r| r.begin(0, &utc(0.1))).is_err());
    assert!(store::update_run(&p, |r| {
        r.id = "other".into();
        Ok(())
    })
    .is_err());
    assert!(store::update_run(&p, |r| {
        r.stopped = Some("soon".into());
        Ok(())
    })
    .is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), kept);
    assert_eq!(store::load_run(&p).unwrap(), back);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_run_needs_one_record_per_step_and_readable_times() {
    let plan = morning();
    assert!(Run::new(RUN_ID.into(), "w", &plan, "yesterday", None).is_err());
    assert!(Run::new(RUN_ID.into(), "w", &plan, &utc(0.0), Some("earlier")).is_err());
    let mut run = run_of(&plan, None);
    run.steps.pop();
    assert!(run.check().is_err());
    // Wound after the start: refused; at the start or before, kept.
    assert!(Run::new(RUN_ID.into(), "w", &plan, &utc(0.0), Some(&utc(0.1))).is_err());
    assert!(Run::new(RUN_ID.into(), "w", &plan, &utc(0.0), Some(&utc(0.0))).is_ok());
    assert_eq!(day_after_unix(at(-1.5)), at(22.5));
}

#[test]
fn a_takes_session_file_names_its_run_and_older_files_read_as_none() {
    let toml_text = "watch = \"Explorer\"\n\n[plan_run]\nrun = \"ab12\"\nstep = 3\n\n\
                     [[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    let m: crate::session::Manifest = toml::from_str(toml_text).unwrap();
    assert_eq!(
        m.plan_run,
        Some(PlanLink {
            run: "ab12".into(),
            step: 3
        })
    );
    let back = toml::to_string(&m).unwrap();
    assert!(
        back.contains("[plan_run]\nrun = \"ab12\"\nstep = 3\n"),
        "{back}"
    );
    let old: crate::session::Manifest =
        toml::from_str("watch = \"Explorer\"\n\n[[recording]]\nfile = \".\"\n").unwrap();
    assert_eq!(old.plan_run, None);
    assert!(!toml::to_string(&old).unwrap().contains("plan_run"));
}

#[test]
fn the_local_clock_words_are_the_same_strings_and_the_store_sits_in_settings() {
    let run = run_of(&morning(), None);
    let title = words::running_title(&run, "Explorer");
    assert!(
        title.starts_with("Morning Check · Explorer · started "),
        "{title}"
    );
    assert!(title.ends_with(", wound fully"), "{title}");
    assert_eq!(words::row_state(RowState::After(2)), "After step 2");
    if let Some(p) = store::path() {
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("plans.json"));
    }
}

#[test]
fn a_stopped_run_stops_counting_and_its_later_steps_read_not_run() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    // Stop Plan… at 10:41 during step 2, begun at 10:00.
    run.begin(1, &utc(1.0)).unwrap();
    run.stopped = Some(utc(1.0 + 41.0 / 60.0));
    let rows: Vec<_> = (0..5)
        .map(|i| row_state(&run, i, at(30.0)).map(words::row_state_utc))
        .collect();
    assert_eq!(
        rows,
        [
            Some("Done 10:00 · 1:00:00".to_string()),
            Some("Stopped 10:41 · 41:00".into()),
            Some("Not run".into()),
            Some("Not run".into()),
            Some("Not run".into()),
        ]
    ); // Rows and the runner agree: nothing more runs.
    assert_eq!(next(&run, at(30.0)), Next::Done);
}

#[test]
fn a_due_time_already_past_reads_after_the_step_before() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0]);
    // Step 3 holds until 24 h after winding, then runs on to 25 h.
    run.begin(2, &utc(2.0)).unwrap();
    assert_eq!(
        row_state(&run, 3, at(23.0))
            .map(words::row_state_utc)
            .as_deref(),
        Some("Due 09:00 Thu, 24 h after winding")
    );
    for h in [24.0, 25.0] {
        assert_eq!(row_state(&run, 3, at(h)), Some(RowState::After(3)), "{h}");
    }
    assert_eq!(words::row_state_utc(RowState::After(3)), "After step 3");
    assert_eq!(
        words::row_state_utc(RowState::Now {
            elapsed_s: 3.0 * H + 12.0 * 60.0 + 5.0,
            length_s: None
        }),
        "3:12:05 so far"
    );
}

#[test]
fn a_run_id_that_isnt_one_never_becomes_a_path() {
    let d = std::path::Path::new("watch");
    assert_eq!(
        store::run_path(d, RUN_ID).unwrap(),
        d.join("plan-runs").join("0123456789abcdef.json")
    );
    for bad in [
        "../../x",
        "0123456789ABCDEF",
        "0123456789abcde",
        "0123456789abcdef0",
        "",
        "0123456789abcdeg",
    ] {
        assert!(store::run_path(d, bad).is_err(), "{bad}");
        assert!(
            Run::new(bad.into(), "w", &morning(), &utc(0.0), None).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn save_plan_under_its_own_name_replaces_it_in_place() {
    let mut s = PlanStore::default();
    s.save(morning(), None).unwrap();
    let mut other = morning();
    other.name = "Evening".into();
    s.save(other, None).unwrap();
    for name in ["Morning Check", "morning check"] {
        let mut edited = morning();
        edited.name = name.into();
        edited.steps.truncate(2);
        s.save(edited, Some("Morning Check")).unwrap();
        assert_eq!(s.plans.len(), 2, "{name}");
        assert_eq!(s.plans[0].name, name);
        assert_eq!(s.plans[0].steps.len(), 2);
        // The sheet opened on the name it now has.
        s.plans[0].name = "Morning Check".into();
    }
}

#[test]
fn a_plans_file_with_two_plans_of_one_name_is_refused() {
    let d = scratch("twice");
    let p = d.join(store::STORE_FILE);
    let mut s = PlanStore::default();
    let mut a = morning();
    a.name = "Morning".into();
    let mut b = morning();
    b.name = " morning".into();
    s.plans = vec![a, b];
    fs::create_dir_all(&d).unwrap();
    fs::write(&p, serde_json::to_string(&s).unwrap()).unwrap();
    let e = PlanStore::load_from(&p).unwrap_err();
    assert!(e.ends_with("two plans are called \"morning\""), "{e}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_rows_time_of_day_rounds_to_the_second_as_the_strip_does() {
    // Ends at 10:40:59.6: "Done 10:41", as the strip's cursor reads 10:41:00.
    let state = RowState::Done {
        ended_unix: at(1.0) + 40.0 * 60.0 + 59.6,
        length_s: 60.0,
    };
    assert_eq!(words::row_state_utc(state), "Done 10:41 · 1:00");
}

/// Power cut (Norm 175 on #3062, Q5 and Q7): at the next launch the run
/// is at the step it was running, or waiting for; a 24 Hours After step
/// that fell due inside the break starts at the resume, with its true
/// hours since full wind, never 24.0; the prompt says where it stopped.
#[test]
fn a_cut_run_resumes_and_a_24_h_step_due_in_the_break_runs_at_its_true_wind() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0, 22.0]);
    // The app stopped at 23.0 h, waiting for step 4 (due at 24.0 h):
    // relaunched before it is due, or after.
    assert_eq!(
        next(&run, at(23.5)),
        Next::Wait {
            step: 3,
            at_unix: at(24.0)
        }
    );
    assert_eq!(cut_step(&run, at(23.5)), Some(3));
    assert_eq!(cut_step(&run, at(26.0)), Some(3));
    assert_eq!(
        words::interrupted_prompt_utc(&run, "Bench Watch", 3, at(23.0)),
        "Test Plan \"Morning Check\" on Bench Watch was interrupted at step 4 of 5 because the \
         app wasn't running. The plan was still running at 08:00 on 10 Dec."
    );
    assert!(
        words::interrupted_prompt(&run, "Bench Watch", 3, at(23.0)).starts_with(
            "Test Plan \"Morning Check\" on Bench Watch was interrupted at step 4 of 5 because "
        )
    );
    assert_eq!([words::RESUME, words::STOP_PLAN], ["Resume", "Stop Plan"]);
    run.resume(&utc(23.0), &utc(26.0)).unwrap();
    assert_eq!(next(&run, at(26.0)), Next::Start(3));
    run.begin(3, &utc(26.0)).unwrap();
    assert_eq!(
        crate::full_wind::wind_h_at_start(run.wound_unix(), at(26.0)),
        Some(26.0)
    );
    // A Hold a Position step running at the cut whose time is up by the
    // relaunch is the step to resume (and end).
    let mut held = run_of(&plan, None);
    ran(&mut held, &[1.0, 2.0]);
    held.begin(2, &utc(2.0)).unwrap();
    assert_eq!(next(&held, at(25.0)), Next::End(2));
    assert_eq!(cut_step(&held, at(25.0)), Some(2));
    // A step running at the cut is the step to resume.
    let mut cut = run_of(&plan, None);
    ran(&mut cut, &[1.0]);
    cut.begin(1, &utc(1.0)).unwrap();
    assert_eq!(cut_step(&cut, at(5.0)), Some(1));
    // Done, or stopped by Stop Plan: nothing to resume.
    let mut done = run_of(&plan, None);
    ran(&mut done, &[1.0, 2.0, 22.0, 25.0, 40.0]);
    assert_eq!(cut_step(&done, at(41.0)), None);
    cut.stopped = Some(utc(6.0));
    assert_eq!(cut_step(&cut, at(7.0)), None);
    assert!(cut.resume(&utc(5.0), &utc(7.0)).is_err());
}

/// Each cut is kept in the run file in order and read back; a cut before
/// the start or the last resume, or a resume before its cut, is refused
/// and leaves the run as it was.
#[test]
fn cuts_are_kept_in_order_and_checked() {
    let dir = scratch("cuts");
    let mut run = run_of(&morning(), None);
    assert!(run.resume(&utc(-1.0), &utc(1.0)).is_err());
    assert!(run.resume(&utc(3.0), &utc(2.0)).is_err());
    assert!(run.cuts.is_empty());
    run.resume(&utc(2.0), &utc(3.0)).unwrap();
    assert!(run.resume(&utc(2.5), &utc(4.0)).is_err());
    run.resume(&utc(5.0), &utc(5.0)).unwrap();
    assert_eq!(run.cuts.len(), 2);
    let p = store::create_run(&dir, &run).unwrap();
    assert_eq!(store::load_run(&p).unwrap(), run);
    let json = fs::read_to_string(&p).unwrap();
    assert!(json.contains("\"cuts\""), "{json}");
    // A run never cut writes no `cuts`.
    let plain = run_of(&morning(), None);
    let plain = serde_json::to_string(&plain).unwrap();
    assert!(!plain.contains("cuts"), "{plain}");
    let _ = fs::remove_dir_all(&dir);
}

/// A plan with three 12 h holds before a 24 Hours After step (Norm 184's
/// 12 + 12 + 12) after the Full Wind test it pairs with: the step can't
/// start before 36 h after winding.
fn held_three(hours: [f64; 3]) -> Plan {
    let hold = |h: f64| Step::HoldAPosition {
        position: "CL".into(),
        for_s: Some(h * H),
    };
    Plan {
        name: "Long Hold".into(),
        steps: vec![
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            hold(hours[0]),
            hold(hours[1]),
            hold(hours[2]),
            Step::PositionsTest {
                wind: Wind::DayAfter,
            },
        ],
    }
}

/// Holds before a 24 Hours After step that last over 24 h by their set
/// times push it later, and every place that shows its time says so,
/// whole (Hugh 155 on #3076): the pane's row before the start and while
/// it runs, and the sheet's line under it. At exactly 24 h the old words
/// stay; a hold until 24 h after winding adds nothing; a Run Down before
/// it still wins.
#[test]
fn holds_that_push_a_24_h_step_later_say_when_it_can_start() {
    let plan = held_three([12.0, 12.0, 12.0]);
    assert_eq!(set_hold_before_h(&plan, 4), Some(36));
    let pushed = Some("After step 4, 36 h or more after winding".to_string());
    assert_eq!(row_before_start(&plan, 4).map(words::row_state), pushed);
    assert_eq!(
        words::holds_line(&plan, 4).as_deref(),
        Some("Starts 36 h or more after winding: the holds before it last 36 h")
    );
    // Running, until the step starts: the same words, never "Due".
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 12.0]);
    assert_eq!(
        row_state(&run, 4, at(13.0)).map(words::row_state_utc),
        pushed
    );
    // The other steps keep their words, and the sheet has no line for them.
    assert_eq!(set_hold_before_h(&plan, 3), None);
    assert_eq!(words::holds_line(&plan, 3), None);
    // Whole hours, rounded down, keep "or more" true.
    let odd = held_three([12.0, 12.0, 12.9]);
    assert_eq!(set_hold_before_h(&odd, 4), Some(36));

    // Exactly 24 h of holds: today's words.
    let level = held_three([12.0, 12.0, 0.0]);
    let level = Plan {
        steps: [&level.steps[..3], &level.steps[4..]].concat(),
        ..level
    };
    assert_eq!(set_hold_before_h(&level, 3), None);
    assert_eq!(
        row_before_start(&level, 3).map(words::row_state).as_deref(),
        Some("Due 24 h after winding")
    );
    assert_eq!(words::holds_line(&level, 3), None);

    // A hold until 24 h after winding adds nothing to the sum.
    let mut until = held_three([12.0, 12.0, 12.0]);
    until.steps[3] = Step::HoldAPosition {
        position: "CL".into(),
        for_s: None,
    };
    assert_eq!(set_hold_before_s(&until, 4), 24.0 * H);
    assert_eq!(set_hold_before_h(&until, 4), None);

    // A Run Down before it: it never starts, whatever the holds.
    let mut down = held_three([12.0, 12.0, 12.0]);
    down.steps.insert(
        4,
        Step::RunDown {
            positions: RunDownPositions::Current,
        },
    );
    assert_eq!(
        row_before_start(&down, 5).map(words::row_state).as_deref(),
        Some("Never starts: after a Run Down")
    );
}

/// Stop Plan keeps the take the step running was making, and that step
/// reads stopped; a run stopped once can't be stopped again.
#[test]
fn stop_plan_keeps_the_running_steps_take() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    run.begin(1, &utc(1.0)).unwrap();
    run.stop(&utc(1.5), Some("2026-12-09 10.00")).unwrap();
    assert_eq!(run.steps[1].take.as_deref(), Some("2026-12-09 10.00"));
    assert_eq!(run.steps[1].ended, None);
    assert_eq!(
        row_state(&run, 1, at(2.0))
            .map(words::row_state_utc)
            .as_deref(),
        Some("Stopped 10:30 · 30:00")
    );
    assert_eq!(next(&run, at(30.0)), Next::Done);
    assert!(run.stop(&utc(2.0), None).is_err());
    // Stopped between steps: no step's take changes.
    let mut between = run_of(&plan, None);
    ran(&mut between, &[1.0]);
    between.stop(&utc(1.2), Some("unused")).unwrap();
    assert!(between.steps.iter().skip(1).all(|s| s.take.is_none()));
    assert!(run_of(&plan, None).stop("soon", None).is_err());
}

/// A run file is linked in whole: no part file is left beside it, and a
/// second run of its id is refused with the first kept as it was.
#[test]
fn a_new_run_file_leaves_no_part_file() {
    let d = scratch("run-part");
    let run = run_of(&morning(), None);
    let p = store::create_run(&d, &run).unwrap();
    let names = |d: &std::path::Path| -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(d.join(store::RUNS))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    };
    assert_eq!(names(&d), [format!("{RUN_ID}.json")]);
    let kept = fs::read_to_string(&p).unwrap();
    assert!(store::create_run(&d, &run).is_err());
    assert_eq!(names(&d), [format!("{RUN_ID}.json")]);
    assert_eq!(fs::read_to_string(&p).unwrap(), kept);
    let _ = fs::remove_dir_all(&d);
}

/// A 24 Hours After step pairs only with the run's own Full Wind test:
/// with none before it, its row and sheet line say so whole and Start
/// Plan names it; a test begun before the run's wind is no pair; and the
/// step's hours count from the run's wind whatever its pair's start
/// (Norm 190, Hugh 160 on #3095).
#[test]
fn a_24_h_step_pairs_only_with_this_runs_full_wind_and_counts_from_the_wind() {
    let day_after = Step::PositionsTest {
        wind: Wind::DayAfter,
    };
    let full = Step::PositionsTest {
        wind: Wind::FullWind,
    };
    let hold = |h: f64| Step::HoldAPosition {
        position: "DU".into(),
        for_s: Some(h * H),
    };
    let plan = |steps: Vec<Step>| Plan {
        name: "P".into(),
        steps,
    };
    let unpaired = plan(vec![hold(24.0), day_after.clone()]);
    assert!(needs_full_wind_before(&unpaired, 1));
    assert_eq!(first_unpaired(&unpaired), Some(1));
    let needs = "Needs a Full Wind Positions Test before it in the plan";
    assert_eq!(
        row_before_start(&unpaired, 1)
            .map(words::row_state)
            .as_deref(),
        Some(needs)
    );
    assert_eq!(words::holds_line(&unpaired, 1).as_deref(), Some(needs));
    assert_eq!(
        words::needs_full_wind_hover(1),
        "Step 2 needs a Full Wind Positions Test before it in the plan"
    );
    assert_eq!(
        words::no_pair_stopped(3),
        "The plan stopped\nStep 4 has no Full Wind Positions Test from this run of the plan \
         to compare with."
    );
    // Only that line, though its holds would push it past 24 h too.
    let both = plan(vec![hold(13.0), hold(13.0), day_after.clone()]);
    assert_eq!(words::holds_line(&both, 2).as_deref(), Some(needs));
    // After a Full Wind step: today's words.
    let paired = plan(vec![full.clone(), day_after.clone()]);
    assert_eq!(first_unpaired(&paired), None);
    assert_eq!(
        row_before_start(&paired, 1)
            .map(words::row_state)
            .as_deref(),
        Some("Due 24 h after winding")
    );
    // A Run Down before it still wins.
    let down = plan(vec![
        Step::RunDown {
            positions: RunDownPositions::Current,
        },
        day_after.clone(),
    ]);
    assert_eq!(
        row_before_start(&down, 1).map(words::row_state).as_deref(),
        Some("Never starts: after a Run Down")
    );
    // Hold 12 h, then the Full Wind test, then 24 Hours After at 24.0 h:
    // 24.0 h since the wind, not 12 since its pair began.
    let later = plan(vec![hold(12.0), full, day_after]);
    let run = run_of(&later, None);
    assert_eq!(run.wind_h_at(at(24.0)), 24.0);
    assert!(run.pairs_with(at(12.0)) && run.pairs_with(at(0.0)));
    assert!(!run.pairs_with(at(-4.0)), "begun before this wind");
}

/// A Run Down step's choice becomes its positions in one place: the one
/// held now, the six in their order, the Positions Test's list, or the
/// chosen ones in the order chosen, a repeat kept and a stray code left
/// out.
#[test]
fn a_run_down_choice_gives_its_positions_in_order() {
    let list = [Position::H9, Position::H3];
    let of = |p: RunDownPositions| p.positions(Position::H6, &list);
    assert_eq!(of(RunDownPositions::Current), [Position::H6]);
    assert_eq!(of(RunDownPositions::CycleSix), Position::ALL);
    assert_eq!(of(RunDownPositions::CycleList), list);
    let chosen = RunDownPositions::Chosen(vec!["CL".into(), "DU".into(), "XX".into(), "CL".into()]);
    let codes: Vec<&str> = of(chosen).iter().map(|p| p.common()).collect();
    assert_eq!(codes, ["CL", "DU", "CL"]);
}

/// The Power Reserve pane's Positions menu, whole (#3062 spec, pick 2A):
/// the position held now named after Current Position Only, the cycles
/// as a Run Down step's settings line says them.
#[test]
fn the_reserve_positions_menu_says_each_item_whole() {
    let n = PositionNames::Crown;
    let item = |p: RunDownPositions| words::run_down_item(&p, Position::H6, n);
    assert_eq!(
        item(RunDownPositions::Current),
        "Current Position Only (CL)"
    );
    assert_eq!(item(RunDownPositions::CycleSix), "Cycle DU DD CD CL CU CR");
    assert_eq!(
        item(RunDownPositions::CycleList),
        "Cycle the Positions Test's List"
    );
    assert_eq!(
        item(RunDownPositions::Chosen(vec!["CL".into(), "DU".into()])),
        "Cycle CL DU"
    );
    assert_eq!(words::CHOOSE_POSITIONS, "Choose Positions…");
}

/// Start Plan's hover for a station's stand that can't turn the watch:
/// one for each reason, the taught stand's saying what is true (#3107,
/// Walter 199).
#[test]
fn start_plan_says_why_the_stand_cant_turn_the_watch() {
    use crate::stand::turn::Unready;
    assert_eq!(
        words::unready_hover(Unready::NotSetUp),
        "A plan turns the watch: set up this station's stand first, in Settings > Stations"
    );
    assert_eq!(
        words::unready_hover(Unready::Taught),
        "A plan turns the watch: a taught stand doesn't turn the watch in a test yet"
    );
}

/// A take of `run`'s step `i` (from 0), begun at `from_h` and `long_s`
/// long, as a watch's scan lists it.
fn take_of(run: &Run, i: usize, name: &str, from_h: f64, long_s: f64) -> Take {
    serde_json::from_value(serde_json::json!({
        "name": name,
        "bytes": 0,
        "audio": true,
        "incomplete": false,
        "started_utc": utc(from_h),
        "duration_s": long_s,
        "positions": [],
        "at_end": null,
        "plan_run": run.link(i),
    }))
    .unwrap()
}

/// At the next launch (#3062 spec, "Power cut"): the cut is when the app
/// was last known to run the plan, the end of the sound a take of the run
/// holds where that is later than every time the run notes, never the
/// launch; the take named is the step under way's own, begun since it
/// last started, not an earlier step's or the same step's before a resume.
#[test]
fn a_launch_finds_where_and_when_a_run_was_cut_and_the_take_under_way() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    run.begin(1, &utc(1.0)).unwrap();
    let takes = [
        take_of(&run, 0, "full wind", 0.0, 0.9 * H),
        take_of(&run, 1, "poise", 1.0, 0.5 * H),
    ];
    let found = interrupted(&run, &takes, at(9.0)).unwrap();
    assert_eq!(found.step, 1);
    assert!((found.at_unix - at(1.5)).abs() < 1e-6, "{}", found.at_unix);
    assert_eq!(found.take.as_deref(), Some("poise"));
    // Another run's take, and no take at all: the run's own last time.
    let mut other = run.clone();
    other.id = "fedcba9876543210".into();
    let stray = [take_of(&other, 1, "stray", 1.0, 5.0 * H)];
    let found = interrupted(&run, &stray, at(9.0)).unwrap();
    assert!((found.at_unix - at(1.0)).abs() < 1e-6);
    assert_eq!(found.take, None);
    // Waiting for a step: no take under way, whatever the step before kept.
    let mut waiting = run_of(&plan, None);
    ran(&mut waiting, &[1.0, 2.0, 22.0]);
    let kept = [take_of(&waiting, 2, "hold", 2.0, 20.0 * H)];
    let found = interrupted(&waiting, &kept, at(23.0)).unwrap();
    assert_eq!((found.step, found.take), (3, None));
    assert!((found.at_unix - at(22.0)).abs() < 1e-6);
    // Done, or stopped: nothing to find.
    let mut done = run_of(&plan, None);
    ran(&mut done, &[1.0, 2.0, 22.0, 25.0, 40.0]);
    assert_eq!(interrupted(&done, &[], at(41.0)), None);
}

/// A step under way at a cut is measured again from the resume: its hours
/// since full wind count from there (Norm 175 Q5), and the take named at a
/// later cut is the one begun since; a cut after a step ended moves
/// nothing of it.
#[test]
fn a_step_under_way_at_a_cut_restarts_at_the_resume() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    run.begin(1, &utc(1.0)).unwrap();
    assert_eq!(run.restarted_unix(1), Some(at(1.0)));
    assert_eq!(run.restarted_unix(2), None);
    run.resume(&utc(1.5), &utc(3.0)).unwrap();
    assert_eq!(run.restarted_unix(1), Some(at(3.0)));
    assert!((run.wind_h_at(run.restarted_unix(1).unwrap()) - 3.0).abs() < 1e-9);
    assert_eq!(run.restarted_unix(0), Some(at(0.0)), "ended before the cut");
    let takes = [
        take_of(&run, 1, "before the cut", 1.0, 0.5 * H),
        take_of(&run, 1, "after the resume", 3.0, 0.25 * H),
    ];
    let found = interrupted(&run, &takes, at(9.0)).unwrap();
    assert_eq!(found.take.as_deref(), Some("after the resume"));
    assert!((found.at_unix - at(3.25)).abs() < 1e-6);
    run.end(1, &utc(4.0), Some("after the resume")).unwrap();
    assert_eq!(run.restarted_unix(1), Some(at(3.0)));
}

/// A step measured again after a cut, then cut again before the
/// re-measure's take was first saved (a flickering supply): the watch
/// holds only the take from before the first cut, which the re-measure
/// replaces, so none is named, and the cut is the resume (code review on
/// #3160).
#[test]
fn a_second_cut_before_the_re_measure_saved_names_no_take() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    run.begin(1, &utc(1.0)).unwrap();
    run.resume(&utc(1.5), &utc(3.0)).unwrap();
    let takes = [take_of(&run, 1, "before the cut", 1.0, 0.5 * H)];
    let found = interrupted(&run, &takes, at(9.0)).unwrap();
    assert_eq!(found.step, 1);
    assert_eq!(found.take, None);
    assert!((found.at_unix - at(3.0)).abs() < 1e-6);
}
