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
            Step::positions_test(Wind::FullWind),
            Step::dynamic_poise(),
            Step::hold("CL", None),
            Step::positions_test(Wind::DayAfter),
            Step::cycle(RunDownPositions::CycleSix, Until::Stops),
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
        run.begin(i, &utc(from), &[]).unwrap();
        run.end(i, &utc(end), Some(&format!("take {i}"))).unwrap();
        from = end;
    }
}

#[test]
fn the_steps_run_in_order_and_a_24_h_step_waits_for_its_time() {
    let plan = morning();
    let mut run = run_of(&plan, Some(-1.5));
    assert_eq!(next(&run, at(0.0), &[]), Next::Start(0));
    run.begin(0, &utc(0.0), &[]).unwrap();
    assert_eq!(next(&run, at(0.5), &[]), Next::Running(0));
    run.end(0, &utc(1.0), Some("take 0")).unwrap();
    assert_eq!(next(&run, at(1.0), &[]), Next::Start(1));
    run.begin(1, &utc(1.0), &[]).unwrap();
    run.end(1, &utc(2.0), None).unwrap();
    // Hold CL until 24 h after winding: 22.5 h after the start.
    assert_eq!(next(&run, at(2.0), &[]), Next::Start(2));
    run.begin(2, &utc(2.0), &[]).unwrap();
    assert_eq!(next(&run, at(22.4), &[]), Next::Running(2));
    assert_eq!(next(&run, at(22.5), &[]), Next::End(2));
    run.end(2, &utc(22.5), Some("take 2")).unwrap();
    assert_eq!(next(&run, at(22.5), &[]), Next::Start(3));
}

#[test]
fn a_24_h_step_after_a_short_step_waits_then_starts() {
    let plan = Plan {
        name: "Two".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    assert_eq!(
        next(&run, at(1.0), &[]),
        Next::Wait {
            step: 1,
            at_unix: at(24.0)
        }
    );
    assert_eq!(
        next(&run, at(23.99), &[]),
        Next::Wait {
            step: 1,
            at_unix: at(24.0)
        }
    );
    assert_eq!(next(&run, at(24.0), &[]), Next::Start(1));
    // Past its due time: it starts at once.
    assert_eq!(next(&run, at(30.0), &[]), Next::Start(1));
}

#[test]
fn a_hold_for_a_time_ends_after_it_and_until_24_h_ends_at_once_when_past() {
    let hold = Step::hold("CL", Some(1800.0));
    assert_eq!(hold.ends_unix(at(2.0), at(0.0)), Some(at(2.5)));
    let until = Step::hold("CL", None);
    assert_eq!(until.ends_unix(at(2.0), at(0.0)), Some(at(24.0)));
    assert_eq!(until.ends_unix(at(25.0), at(0.0)), Some(at(25.0)));
    assert_eq!(Step::dynamic_poise().ends_unix(at(2.0), at(0.0)), None);
}

#[test]
fn steps_after_a_run_down_never_start() {
    let mut plan = morning();
    plan.steps.swap(3, 4); // Run Down now fourth, 24 Hours After fifth.
    assert!(plan.never_starts(4));
    assert!(!plan.never_starts(3));
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0, 24.0]);
    assert_eq!(next(&run, at(24.0), &[]), Next::Start(3));
    run.begin(3, &utc(24.0), &[]).unwrap();
    assert_eq!(next(&run, at(60.0), &[]), Next::Running(3));
    run.end(3, &utc(62.0), Some("run down")).unwrap();
    assert_eq!(next(&run, at(62.0), &[]), Next::Done);
    assert_eq!(row_state(&run, 4, at(62.0)), Some(RowState::NeverStarts));
}

#[test]
fn a_stopped_run_starts_nothing_more_and_a_finished_one_is_done() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    run.begin(0, &utc(0.0), &[]).unwrap();
    run.stopped = Some(utc(0.2));
    assert_eq!(next(&run, at(0.2), &[]), Next::Done);
    assert!(run.end(0, &utc(0.2), None).is_err());
    let mut plan = morning();
    plan.steps.truncate(2);
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0]);
    assert_eq!(next(&run, at(2.0), &[]), Next::Done);
}

#[test]
fn a_step_begins_once_and_ends_once() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    assert!(run.end(0, &utc(1.0), None).is_err());
    run.begin(0, &utc(0.0), &[]).unwrap();
    assert!(run.begin(0, &utc(0.1), &[]).is_err());
    run.end(0, &utc(1.0), Some("t")).unwrap();
    assert!(run.end(0, &utc(1.1), None).is_err());
    assert!(run.begin(9, &utc(1.0), &[]).is_err());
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
    run.begin(1, &utc(1.25), &[]).unwrap();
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
    run.begin(2, &utc(2.0), &[]).unwrap();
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
    plan.steps.push(Step::positions_test(Wind::FullWind));
    plan.steps.push(Step::positions_test(Wind::DayAfter));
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
            Some("Never starts: the plan ends when the watch stops".into()),
            Some("Never starts: the plan ends when the watch stops".into()),
            None,
        ]
    );
    // A plan whose first step is 24 Hours After has no Full Wind test to
    // pair with: it says so (Hugh 160 and Norm 190 on #3095).
    let day_after = Plan {
        name: "Next Day".into(),
        steps: vec![Step::positions_test(Wind::DayAfter)],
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
        steps: vec![Step::dynamic_poise()],
    };
    assert_eq!(words::plan_title(&one), "Quick · 1 step");
    assert_eq!(
        words::BEFORE_START,
        "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card."
    );
    assert_eq!(
        words::AFTER_RUN_DOWN,
        "Steps after a Cycle until it stops never start: the plan ends when the watch stops, or \
         goes on at the next Full Wind pause."
    );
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
            "Positions Test / Full Wind: 6 Positions",
            "Dynamic Poise / 8 Stops",
            "Cycle / Crown Left until 24 h after winding",
            "Positions Test / 24 Hours After",
            "Cycle / 6 Positions until it stops",
        ]
    );
    let hold = Step::hold("CL", Some(7200.0));
    assert_eq!(words::settings_line(&hold, crown), "Crown Left for 2 h");
    assert_eq!(
        words::settings_line(&hold, PositionNames::HourDown),
        "12 Down for 2 h"
    );
    // A length that isn't whole hours reads as the take's length does.
    let short_hold = Step::hold("CL", Some(600.0));
    assert_eq!(
        words::settings_line(&short_hold, crown),
        "Crown Left for 10:00"
    );
    // An hour and a half is not whole hours: it reads as a length.
    let half_hours = Step::hold("CL", Some(5400.0));
    assert_eq!(
        words::settings_line(&half_hours, crown),
        "Crown Left for 1:30:00"
    );
    let line = |p| words::settings_line(&Step::cycle(p, Until::Stops), crown);
    assert_eq!(
        line(RunDownPositions::Current),
        "Current Position Only until it stops"
    );
    assert_eq!(
        line(RunDownPositions::CycleList),
        "The Positions Test's List until it stops"
    );
    assert_eq!(
        line(RunDownPositions::Chosen(vec!["CH".into(), "9H".into()])),
        "Dial Up, Crown Down until it stops"
    );
}

#[test]
fn a_plan_with_a_bad_step_is_refused() {
    let with = |s: Step| Plan {
        name: "P".into(),
        steps: vec![s],
    };
    assert!(with(Step::dynamic_poise()).check().is_ok());
    for bad in [Some(0.0), Some(-5.0), Some(f64::NAN), Some(f64::INFINITY)] {
        let s = Step::hold("DU", bad);
        assert!(with(s).check().is_err(), "{bad:?}");
    }
    let s = Step::hold("sideways", None);
    assert!(with(s).check().is_err());
    for list in [vec![], vec!["DU".to_string(), "nowhere".to_string()]] {
        let s = Step::cycle(RunDownPositions::Chosen(list), Until::Stops);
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
            Step::positions_test(Wind::DayAfter),
            Step::hold("6H", Some(1800.0)),
            Step::cycle(RunDownPositions::Chosen(vec!["CH".into()]), Until::Stops),
        ],
    };
    let json = serde_json::to_string(&plan).unwrap();
    assert_eq!(
        json,
        r#"{"name":"P","steps":[{"kind":"positions-test","wind":"24-hours-after","settle_s":20.0,"each_s":60.0},{"kind":"cycle","positions":{"one":"6H"},"until":{"kind":"for-h","h":0.5},"settle_s":20.0,"each_s":60.0},{"kind":"cycle","positions":{"chosen":["CH"]},"until":{"kind":"stops"},"settle_s":20.0,"each_s":60.0}]}"#
    );
    assert_eq!(serde_json::from_str::<Plan>(&json).unwrap(), plan);
    // A step kind this build doesn't know, or a field it doesn't, is
    // refused, not dropped.
    assert!(serde_json::from_str::<Step>(r#"{"kind":"warp"}"#).is_err());
    assert!(serde_json::from_str::<Step>(r#"{"kind":"dynamic-poise","stops":8,"x":1}"#).is_err());
    // A Dynamic Poise step a build before #3284 kept with its stops still
    // opens, as the eight stops, and is written without them.
    for stops in [8, 12, 16] {
        let kept = format!(r#"{{"kind":"dynamic-poise","stops":{stops}}}"#);
        let step = serde_json::from_str::<Step>(&kept).unwrap();
        // Kept with no timings, it takes the app's (Felix 64 on #3281).
        assert_eq!(step, Step::dynamic_poise().without_timings(), "{stops}");
        assert!(!serde_json::to_string(&step).unwrap().contains("stops"));
    }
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
    fs::create_dir_all(&d).unwrap();
    let mut run = run_of(&morning(), None);
    run.id = store::new_run_id();
    let p = store::create_run(&d, &run).unwrap();
    assert_eq!(p, d.join("plan-runs").join(format!("{}.json", run.id)));
    assert!(store::is_run_id(&run.id), "{}", run.id);
    // Made new: a second run of the same id is refused, the first kept.
    assert!(store::create_run(&d, &run).is_err());
    assert_eq!(store::load_run(&p).unwrap(), run);
    let back = store::update_run(&p, |r| r.begin(0, &utc(0.0), &[])).unwrap();
    assert_eq!(back.steps[0].began.as_deref(), Some(utc(0.0).as_str()));
    let kept = fs::read_to_string(&p).unwrap();
    // A refused change, a changed id or an unreadable time leave it.
    assert!(store::update_run(&p, |r| r.begin(0, &utc(0.1), &[])).is_err());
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
    // A held stretch's times too (Vernon 376 on #3324).
    let mut run = run_of(&plan, None);
    run.hold("yesterday");
    assert!(run.check().is_err());
    let mut run = run_of(&plan, None);
    run.hold(&utc(1.0));
    run.unhold("later");
    assert!(run.check().is_err());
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
    run.begin(1, &utc(1.0), &[]).unwrap();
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
    assert_eq!(next(&run, at(30.0), &[]), Next::Done);
}

#[test]
fn a_due_time_already_past_reads_after_the_step_before() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0]);
    // Step 3 holds until 24 h after winding, then runs on to 25 h.
    run.begin(2, &utc(2.0), &[]).unwrap();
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

/// A Positions Test's length leaves out the stand's turns: past it, the
/// row says how long so far, never "2:48 of 2:30" (#3871).
#[test]
fn a_row_never_counts_past_its_length() {
    let row = |elapsed_s| {
        words::row_state_utc(RowState::Now {
            elapsed_s,
            length_s: Some(150.0),
        })
    };
    assert_eq!(row(140.0), "2:20 of 2:30");
    assert_eq!(row(150.4), "2:30 of 2:30");
    assert_eq!(row(168.0), "2:48 so far");
}

/// A step that would start now waits for All Clear while the E-STOP holds
/// the stand, and says so; the steps after it say what they did (#3871).
#[test]
fn a_step_due_while_the_stand_is_held_waits_for_all_clear() {
    let hold = || Step::hold("CL", Some(H));
    let plan = Plan {
        name: "Holds".into(),
        steps: vec![hold(), hold(), hold()],
    };
    let mut run = run_of(&plan, None);
    let rows = |run: &Run, h| [0, 1, 2].map(|i| row_state(run, i, at(h)));
    run.hold(&utc(0.0));
    assert_eq!(
        rows(&run, 0.1),
        [
            Some(RowState::AfterAllClear),
            Some(RowState::After(1)),
            Some(RowState::After(2)),
        ]
    );
    run.unhold(&utc(0.2));
    assert_eq!(rows(&run, 0.3)[0], None);
    run.begin(0, &utc(0.3), &[]).unwrap();
    run.end(0, &utc(1.3), None).unwrap();
    assert_eq!(rows(&run, 1.3)[1], Some(RowState::After(1)));
    run.hold(&utc(1.3));
    assert_eq!(rows(&run, 1.4)[1], Some(RowState::AfterAllClear));
    assert_eq!(rows(&run, 1.4)[2], Some(RowState::After(2)));
    assert_eq!(words::row_state(RowState::AfterAllClear), "After All Clear");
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

/// Power cut: at the next launch the run is at the step it was running,
/// or waiting for; a run done or stopped by Stop Plan has none.
#[test]
fn a_cut_run_is_found_at_the_step_it_reached() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 2.0, 22.0]);
    // The app stopped at 23.0 h, waiting for step 4 (due at 24.0 h):
    // relaunched before it is due, or after.
    assert_eq!(cut_step(&run, at(23.5)), Some(3));
    assert_eq!(cut_step(&run, at(26.0)), Some(3));
    // A Hold a Position step running at the cut whose time is up by the
    // relaunch.
    let mut held = run_of(&plan, None);
    ran(&mut held, &[1.0, 2.0]);
    held.begin(2, &utc(2.0), &[]).unwrap();
    assert_eq!(next(&held, at(25.0), &[]), Next::End(2));
    assert_eq!(cut_step(&held, at(25.0)), Some(2));
    // A step running at the cut.
    let mut cut = run_of(&plan, None);
    ran(&mut cut, &[1.0]);
    cut.begin(1, &utc(1.0), &[]).unwrap();
    assert_eq!(cut_step(&cut, at(5.0)), Some(1));
    // Done, or stopped by Stop Plan: none.
    let mut done = run_of(&plan, None);
    ran(&mut done, &[1.0, 2.0, 22.0, 25.0, 40.0]);
    assert_eq!(cut_step(&done, at(41.0)), None);
    cut.stopped = Some(utc(6.0));
    assert_eq!(cut_step(&cut, at(7.0)), None);
}

/// A plan with three 12 h holds before a 24 Hours After step (Norm 184's
/// 12 + 12 + 12) after the Full Wind test it pairs with: the step can't
/// start before 36 h after winding.
fn held_three(hours: [f64; 3]) -> Plan {
    let hold = |h: f64| Step::hold("CL", Some(h * H));
    Plan {
        name: "Long Hold".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            hold(hours[0]),
            hold(hours[1]),
            hold(hours[2]),
            Step::positions_test(Wind::DayAfter),
        ],
    }
}

/// Steps before a 24 Hours After step that last over 24 h by their set
/// lengths push it later, and every place that shows its time says so,
/// whole (Hugh 155 on #3076): the pane's row before the start and while
/// it runs, and the sheet's line under it. The tests count, so 24 h of
/// holds after a Full Wind test push it too (#3429); a Run Down before it
/// still wins.
#[test]
fn holds_that_push_a_24_h_step_later_say_when_it_can_start() {
    let plan = held_three([12.0, 12.0, 12.0]);
    assert_eq!(set_before_h(&plan, 4), Some(36));
    let pushed = Some("After step 4, 36 h or more after winding".to_string());
    assert_eq!(row_before_start(&plan, 4).map(words::row_state), pushed);
    assert_eq!(
        words::holds_line(&plan, 4).as_deref(),
        Some("Starts 36 h or more after winding: the steps before it last 36 h")
    );
    // Running, until the step starts: the same words, never "Due".
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0, 12.0]);
    assert_eq!(
        row_state(&run, 4, at(13.0)).map(words::row_state_utc),
        pushed
    );
    // The other steps keep their words, and the sheet has no line for them.
    assert_eq!(set_before_h(&plan, 3), None);
    assert_eq!(words::holds_line(&plan, 3), None);
    // Whole hours, rounded down, keep "or more" true.
    let odd = held_three([12.0, 12.0, 12.8]);
    assert_eq!(set_before_h(&odd, 4), Some(36));

    // Exactly 24 h of holds, after the Full Wind test's 8 min.
    let level = held_three([12.0, 12.0, 0.0]);
    let level = Plan {
        steps: [&level.steps[..3], &level.steps[4..]].concat(),
        ..level
    };
    assert_eq!(set_before_h(&level, 3), Some(24));
    assert_eq!(
        row_before_start(&level, 3).map(words::row_state).as_deref(),
        Some("After step 3, 24 h or more after winding")
    );
    assert_eq!(
        words::holds_line(&level, 3).as_deref(),
        Some("Starts 24 h or more after winding: the steps before it last 24 h")
    );

    // A hold until 24 h after winding, begun after that, ends at once.
    let mut until = held_three([12.0, 12.0, 12.0]);
    until.steps[3] = Step::hold("CL", None);
    assert_eq!(set_before_s(&until, 4), 24.0 * H + 480.0);
    assert_eq!(set_before_h(&until, 4), Some(24));

    // A Run Down before it: it never starts, whatever the holds.
    let mut down = held_three([12.0, 12.0, 12.0]);
    down.steps
        .insert(4, Step::cycle(RunDownPositions::Current, Until::Stops));
    assert_eq!(
        row_before_start(&down, 5).map(words::row_state).as_deref(),
        Some("Never starts: the plan ends when the watch stops")
    );
}

/// A test's length counts before a 24 Hours After step (#3429): a Cycle
/// for 24 h after a 36 min 40 s Full Wind test ends 24.6 h after the
/// wind, and the step starts then, so its row never gives 24 h as its
/// time. The same Cycle until 24 h after winding ends at 24 h, and the
/// step is due then.
#[test]
fn a_test_before_a_day_long_cycle_pushes_a_24_h_step_later() {
    let plan = |until: Until| Plan {
        name: "Two Days".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind).timed(66.0, 300.0 + 2.0 / 3.0),
            Step::cycle(RunDownPositions::CycleSix, until),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let test_h = 6.0 * (66.0 + 300.0 + 2.0 / 3.0) / H;
    let rows = |plan: &Plan| {
        let mut run = run_of(plan, None);
        ran(&mut run, &[test_h]);
        run.begin(1, &utc(test_h), &[]).unwrap();
        [
            row_before_start(plan, 2).map(words::row_state_utc),
            row_state(&run, 2, at(12.0)).map(words::row_state_utc),
        ]
        .map(Option::unwrap)
    };
    // When the step after the Cycle starts, hours after the wind.
    let starts_h = |plan: &Plan| {
        let mut run = run_of(plan, None);
        ran(&mut run, &[test_h]);
        run.begin(1, &utc(test_h), &[]).unwrap();
        let mut h = test_h;
        loop {
            match next(&run, at(h), &[]) {
                Next::End(1) => run.end(1, &utc(h), None).unwrap(),
                Next::Start(2) => return h,
                _ => h += 0.01,
            }
        }
    };
    let long = plan(Until::ForH { h: 24.0 });
    assert_eq!(rows(&long), ["After step 2, 24 h or more after winding"; 2]);
    assert!(
        (starts_h(&long) - 24.61).abs() < 0.02,
        "{}",
        starts_h(&long)
    );

    let level = plan(Until::HoursAfterWind { h: 24.0 });
    assert_eq!(
        rows(&level),
        [
            "Due 24 h after winding",
            "Due 09:00 Thu, 24 h after winding"
        ]
    );
    assert!((starts_h(&level) - 24.0).abs() < 0.02);

    // The Full Wind test's own positions count: 23.5 h of Cycle passes
    // 24 h with six, not with one (#3705).
    let mut near = plan(Until::ForH { h: 23.5 });
    assert_eq!(set_before_h(&near, 2), Some(24));
    near.steps[0].set_positions(picks::kept(&[Position::CH]));
    assert_eq!(set_before_h(&near, 2), None);
    // A Cycle for a time after one until 24 h after winding adds to it.
    let mut after = level.clone();
    after.steps.insert(
        2,
        Step::cycle(RunDownPositions::CycleSix, Until::ForH { h: 12.0 }),
    );
    assert_eq!(set_before_h(&after, 3), Some(36));
    // A 24 Hours After test before another waits for its own time first:
    // 24 h, its 8 min, then an hour (Vernon 405 on #3469).
    let two = Plan {
        name: "Two After".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
            Step::cycle(RunDownPositions::CycleSix, Until::ForH { h: 1.0 }),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    assert_eq!(
        row_before_start(&two, 3).map(words::row_state).as_deref(),
        Some("After step 3, 25 h or more after winding")
    );
}

/// Stop Plan keeps the take the step running was making, and that step
/// reads stopped; a run stopped once can't be stopped again.
#[test]
fn stop_plan_keeps_the_running_steps_take() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    run.begin(1, &utc(1.0), &[]).unwrap();
    run.stop(&utc(1.5), Some("2026-12-09 10.00")).unwrap();
    assert_eq!(run.steps[1].take.as_deref(), Some("2026-12-09 10.00"));
    assert_eq!(run.steps[1].ended, None);
    assert_eq!(
        row_state(&run, 1, at(2.0))
            .map(words::row_state_utc)
            .as_deref(),
        Some("Stopped 10:30 · 30:00")
    );
    assert_eq!(next(&run, at(30.0), &[]), Next::Done);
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
    fs::create_dir_all(&d).unwrap();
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
    let day_after = Step::positions_test(Wind::DayAfter);
    let full = Step::positions_test(Wind::FullWind);
    let hold = |h: f64| Step::hold("DU", Some(h * H));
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
        Step::cycle(RunDownPositions::Current, Until::Stops),
        day_after.clone(),
    ]);
    assert_eq!(
        row_before_start(&down, 1).map(words::row_state).as_deref(),
        Some("Never starts: the plan ends when the watch stops")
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
/// held now, the six in their order, or the chosen ones in the order kept,
/// a repeat too, a stray code left out.
#[test]
fn a_run_down_choice_gives_its_positions_in_order() {
    let of = |p: RunDownPositions| p.positions(Position::H6);
    assert_eq!(of(RunDownPositions::Current), [Position::H6]);
    assert_eq!(of(RunDownPositions::CycleSix), Position::ALL);
    let chosen = RunDownPositions::Chosen(vec!["CL".into(), "DU".into(), "XX".into(), "CL".into()]);
    let codes: Vec<&str> = of(chosen).iter().map(|p| p.common()).collect();
    assert_eq!(codes, ["CL", "DU", "CL"]);
}

/// A plans file as main wrote it before #3705.
const KEPT_BEFORE: &str = r#"{"schema":"timegrapher.plans/1","plans":[{"name":"P","steps":[
    {"kind":"positions-test","wind":"full-wind","settle_s":30.0,"each_s":45.0},
    {"kind":"cycle","positions":"cycle-list","until":{"kind":"stops"},"settle_s":20.0,"each_s":60.0},
    {"kind":"cycle","positions":{"one":"CL"},"until":{"kind":"steady"},"settle_s":20.0,"each_s":60.0},
    {"kind":"cycle","positions":"cycle-six","until":{"kind":"steady"},"settle_s":20.0,"each_s":60.0},
    {"kind":"cycle","positions":{"chosen":["CL","DU","CL"]},"until":{"kind":"steady"},"settle_s":20.0,"each_s":60.0},
    {"kind":"cycle","positions":"current","until":{"kind":"steady"},"settle_s":20.0,"each_s":60.0},
    {"kind":"positions-test","wind":"24-hours-after","settle_s":20.0,"each_s":60.0}]}]}"#;

/// The positions each step of [`KEPT_BEFORE`] opens with, `list` in the
/// Positions Test's menu then; `again` in it the next time.
fn opened_with(name: &str, list: &[Position], again: &[Position]) -> Vec<Option<RunDownPositions>> {
    let d = scratch(name);
    fs::create_dir_all(&d).unwrap();
    let p = d.join(store::STORE_FILE);
    fs::write(&p, KEPT_BEFORE).unwrap();
    let first = PlanStore::open_at(&p, list).unwrap();
    let written = fs::read_to_string(&p).unwrap();
    assert_ne!(written, KEPT_BEFORE, "written into the steps");
    // The second opening changes nothing, whatever the pane holds by then.
    assert_eq!(PlanStore::open_at(&p, again).unwrap(), first);
    assert_eq!(fs::read_to_string(&p).unwrap(), written);
    let _ = fs::remove_dir_all(&d);
    let steps = &first.plans[0].steps;
    // Nothing else of a step moves.
    assert_eq!(steps[0].timings(), (30.0, 45.0));
    assert_eq!(steps[1].until(), Some(Until::Stops));
    steps.iter().map(|s| s.own_positions().cloned()).collect()
}

/// Each kind of positions a plan was kept with opens with positions of
/// its own (#3705): the Positions Test's list as it was then, typed angles
/// left out, and the six for none; the rest as they were.
#[test]
fn a_plan_kept_before_takes_the_positions_the_test_held_once() {
    let one = |c: &str| Some(RunDownPositions::One(c.into()));
    let chosen = |c: &[&str]| {
        Some(RunDownPositions::Chosen(
            c.iter().map(|c| c.to_string()).collect(),
        ))
    };
    let kept = [
        one("CL"),
        Some(RunDownPositions::CycleSix),
        chosen(&["CL", "DU", "CL"]),
        Some(RunDownPositions::Current),
        None,
    ];
    let typed = Position::parse("Wrist Out (tilt 30°, rotation 90°)").unwrap();
    assert!(typed.is_typed());
    for (name, list, expected) in [
        (
            "list-two",
            vec![Position::H3, typed, Position::CH],
            chosen(&["3H", "CH"]),
        ),
        ("list-one", vec![Position::H3], one("3H")),
        ("list-six", Position::ALL.to_vec(), kept[1].clone()),
        ("list-typed", vec![typed], kept[1].clone()),
    ] {
        let got = opened_with(name, &list, &[Position::CB]);
        assert_eq!(got[..2], [expected.clone(), expected], "{name}");
        assert_eq!(got[2..], kept, "{name}");
    }
}

/// A 24 Hours After step goes through the positions of the Full Wind step
/// before it, the last where there are two, and says which (#3705).
#[test]
fn a_24_hours_after_step_names_its_full_wind_step() {
    let mut plan = morning();
    assert_eq!(full_wind_step(&plan, 3), Some(0));
    let says = |plan: &Plan, i| words::positions_of_step(plan, i);
    assert_eq!(says(&plan, 3).as_deref(), Some("The positions of step 1"));
    assert_eq!(says(&plan, 0), None);
    plan.steps.insert(1, Step::positions_test(Wind::FullWind));
    assert_eq!(says(&plan, 4).as_deref(), Some("The positions of step 2"));
    plan.steps.drain(..2);
    assert_eq!(says(&plan, 2), None);
    assert!(needs_full_wind_before(&plan, 2));
}

/// The Power Reserve picker's item above its boxes names the position
/// held now.
#[test]
fn the_reserve_pickers_item_names_the_position_now() {
    assert_eq!(
        words::current_item(Position::H6, PositionNames::Crown),
        "Current Position Only (CL)"
    );
}

/// Start Plan's hover for a station's stand that can't turn the watch,
/// not set up (#3107).
#[test]
fn start_plan_says_why_the_stand_cant_turn_the_watch() {
    assert_eq!(
        words::STAND_NOT_SET_UP,
        "A plan turns the watch: set up this station's stand first, in Settings > Stations"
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

/// At the next launch: the cut is when the app
/// was last known to run the plan, the end of the sound a take of the run
/// holds where that is later than every time the run notes, never the
/// launch; the take named is the step under way's own, begun since it
/// began, not an earlier step's.
#[test]
fn a_launch_finds_where_and_when_a_run_was_cut_and_the_take_under_way() {
    let plan = morning();
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    run.begin(1, &utc(1.0), &[]).unwrap();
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

#[test]
fn duplicate_keeps_a_named_copy_after_the_plan_and_new_names_are_free() {
    let plan = |name: &str| Plan {
        name: name.into(),
        steps: vec![Step::dynamic_poise()],
    };
    let mut s = PlanStore::default();
    s.save(plan("Morning"), None).unwrap();
    s.save(plan("Evening"), None).unwrap();
    assert_eq!(s.duplicate("morning").as_deref(), Some("Morning copy"));
    assert_eq!(s.duplicate("Morning").as_deref(), Some("Morning copy 2"));
    let names: Vec<&str> = s.plans.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        ["Morning", "Morning copy 2", "Morning copy", "Evening"]
    );
    assert_eq!(s.plans[1].steps, s.plans[0].steps);
    assert_eq!(s.duplicate("Noon"), None);
    assert_eq!(s.free_name(words::NEW_PLAN_NAME), "New Plan");
    s.save(plan("new plan"), None).unwrap();
    assert_eq!(s.free_name(words::NEW_PLAN_NAME), "New Plan 2");
    assert_eq!(
        words::delete_question("Morning"),
        "Delete the plan \"Morning\"? Runs already made keep their own copy of it."
    );
}

/// A one-step plan of `step`, begun at the run's start.
fn begun(step: Step) -> Run {
    let plan = Plan {
        name: "One".into(),
        steps: vec![step],
    };
    let mut run = run_of(&plan, None);
    run.begin(0, &utc(0.0), &[]).unwrap();
    run
}

/// Seconds as hours.
fn s(secs: f64) -> f64 {
    secs / H
}

#[test]
fn a_hold_for_a_time_gets_the_held_stretch_back() {
    // Norm 245's test 1: an E-STOP at 1 h, held 5 min, then a 30 s settle.
    let mut run = begun(Step::hold("CL", Some(8.0 * H)));
    let left = |run: &Run, h: f64| words::row_state_utc(row_state(run, 0, at(h)).unwrap());
    let before = left(&run, 1.0);
    run.hold(&utc(1.0));
    assert_eq!(next(&run, at(9.0), &[]), Next::Running(0));
    assert_eq!(left(&run, 1.0 + s(200.0)), before);
    run.unhold(&utc(1.0 + s(330.0)));
    // Settling after All Clear, the time left stays as it was.
    assert_eq!(left(&run, 1.0 + s(310.0)), before);
    assert_eq!(left(&run, 1.0 + s(330.0)), before);
    let end = 8.0 + s(330.0);
    assert_eq!(next(&run, at(end - s(0.02)), &[]), Next::Running(0));
    assert_eq!(next(&run, at(end), &[]), Next::End(0));
    let Some(RowState::Now { elapsed_s, .. }) = row_state(&run, 0, at(end)) else {
        panic!("running");
    };
    assert!((elapsed_s - 8.0 * H).abs() < 0.02, "{elapsed_s}");
}

#[test]
fn set_up_that_changed_the_stand_measures_a_timed_hold_again_from_the_settle() {
    // Norm 258's test 3 on #3348: Hold 8 h, Set Up at 1 h for 5 min, the
    // stand's set-up changed: the step measures 8 h from the settle.
    let mut run = begun(Step::hold("CL", Some(8.0 * H)));
    run.hold(&utc(1.0));
    assert_eq!(run.hold_whole(0), Some(at(0.0)));
    run.unhold(&utc(1.0 + s(330.0)));
    assert_eq!(run.held.len(), 1);
    let end = 1.0 + s(330.0) + 8.0;
    assert_eq!(next(&run, at(end - s(0.02)), &[]), Next::Running(0));
    assert_eq!(next(&run, at(end), &[]), Next::End(0));
    // An earlier hold in the step is in this one: owed once.
    let mut run = begun(Step::hold("CL", Some(8.0 * H)));
    run.hold(&utc(0.5));
    run.unhold(&utc(0.5 + s(60.0)));
    run.hold(&utc(1.0));
    assert_eq!(run.hold_whole(0), Some(at(0.0)));
    run.unhold(&utc(1.0 + s(330.0)));
    assert_eq!(run.held.len(), 1);
    assert_eq!(next(&run, at(end - s(0.02)), &[]), Next::Running(0));
    assert_eq!(next(&run, at(end), &[]), Next::End(0));
    // "Until the watch" steps keep their clock, and nothing held, nothing
    // moves.
    let mut run = begun(Step::hold("CL", None));
    run.hold(&utc(10.0));
    assert_eq!(run.hold_whole(0), None);
    let mut run = begun(Step::hold("CL", Some(8.0 * H)));
    assert_eq!(run.hold_whole(0), None);
}

#[test]
fn a_hold_until_24_h_after_the_wind_keeps_its_time() {
    // Norm 245's test 2: held 5 min, the end doesn't move.
    let mut run = begun(Step::hold("CL", None));
    run.hold(&utc(10.0));
    run.unhold(&utc(10.0 + s(330.0)));
    assert_eq!(next(&run, at(24.0 - s(0.02)), &[]), Next::Running(0));
    assert_eq!(next(&run, at(24.0), &[]), Next::End(0));
    // The deadline passes while held: the step ends at the resume.
    let mut run = begun(Step::hold("CL", None));
    run.hold(&utc(23.9));
    assert_eq!(next(&run, at(24.5), &[]), Next::Running(0));
    run.unhold(&utc(24.6 + s(30.0)));
    assert_eq!(next(&run, at(24.6), &[]), Next::End(0));
}

#[test]
fn an_e_stop_in_the_settle_after_all_clear_is_the_same_stretch() {
    // Norm 245's test 9: pressed again 10 s into the settle, resumed 90 s
    // later: one stretch, 430 s, owed once.
    let mut run = begun(Step::hold("CL", Some(8.0 * H)));
    run.hold(&utc(1.0));
    run.unhold(&utc(1.0 + s(330.0)));
    run.hold(&utc(1.0 + s(310.0)));
    run.hold(&utc(1.0 + s(320.0)));
    run.unhold(&utc(1.0 + s(430.0)));
    assert_eq!(run.held.len(), 1);
    let end = 8.0 + s(430.0);
    assert_eq!(next(&run, at(end - s(0.02)), &[]), Next::Running(0));
    assert_eq!(next(&run, at(end), &[]), Next::End(0));
    // After the settle, a new press is a new stretch, kept in the file.
    run.hold(&utc(2.0));
    assert_eq!(run.held.len(), 2);
    let kept: Run = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
    assert_eq!(kept, run);
    assert_eq!(kept.check(), Ok(()));
}

#[test]
fn a_24_hours_after_step_due_while_held_starts_after_the_settle() {
    // Norm 245's test 10.
    let plan = Plan {
        name: "Two".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let mut run = run_of(&plan, None);
    ran(&mut run, &[1.0]);
    run.hold(&utc(23.5));
    let waits = |at_h: f64| Next::Wait {
        step: 1,
        at_unix: at(at_h),
    };
    assert_eq!(next(&run, at(24.5), &[]), waits(24.5));
    // All Clear at 24.75 h, its settle over at 25 h.
    run.unhold(&utc(25.0));
    assert_eq!(next(&run, at(24.75), &[]), waits(25.0));
    assert_eq!(next(&run, at(25.0), &[]), Next::Start(1));
}

/// A Cycle visit left out is kept with its step and read back; a run with
/// none is written without the key, so older builds still open it (#3415).
#[test]
fn a_visit_left_out_is_kept_with_its_step() {
    use crate::power_reserve::LeftOut;
    let mut step = StepRun::default();
    let clean = serde_json::to_string(&step).unwrap();
    assert!(!clean.contains("left_out"), "{clean}");
    step.left_out = vec![
        ("DD".into(), LeftOut::Moved),
        ("CD".into(), LeftOut::NotRead),
    ];
    let kept = serde_json::to_string(&step).unwrap();
    assert!(
        kept.contains(r#""left_out":[["DD","moved"],["CD","not_read"]]"#),
        "{kept}"
    );
    assert_eq!(serde_json::from_str::<StepRun>(&kept).unwrap(), step);
}

/// A measurement a test's stand slipped in is said on its row as measured
/// again, and a Cycle's visit as left out (#3855).
#[test]
fn a_tests_row_says_where_its_stand_turned_back() {
    use crate::power_reserve::LeftOut;
    let plan = Plan {
        name: "Rows".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::hold("DD", Some(1.0)),
        ],
    };
    let at = "2026-12-10T09:00:00.000Z";
    let mut run = Run::new("0123456789abcdef".into(), "w", &plan, at, None).unwrap();
    for i in 0..2 {
        run.leave_out(i, "DD", LeftOut::Moved).unwrap();
    }
    let lines = |i| words::left_out_lines(&run, i, PositionNames::HourDown);
    assert_eq!(
        lines(0),
        ["Turned back to measure Dial Down again: the stand moved during it"]
    );
    assert_eq!(
        lines(1),
        ["Left out a Dial Down visit: the stand moved during it"]
    );
}

/// A run whose watch went is not written, nor its folder made again
/// (#3989).
#[test]
fn a_run_of_a_watch_that_went_is_not_made_again() {
    let d = scratch("run-gone");
    let mut run = run_of(&morning(), None);
    run.id = store::new_run_id();
    assert!(store::create_run(&d, &run).is_err());
    assert!(!d.exists());
    fs::create_dir_all(&d).unwrap();
    let p = store::create_run(&d, &run).unwrap();
    fs::remove_dir_all(&d).unwrap();
    assert!(store::update_run(&p, |_| Ok(())).is_err());
    assert!(!d.exists(), "made again");
}

/// A test plan started while a virus scan holds its new file is kept all
/// the same (#4258). The run's own lock holds it back until the file is
/// held.
#[cfg(windows)]
#[test]
fn a_run_whose_new_file_is_held_for_a_moment_is_kept() {
    let d = scratch("run-held");
    fs::create_dir_all(&d).unwrap();
    let mut run = run_of(&morning(), None);
    run.id = store::new_run_id();
    let p = store::run_path(&d, &run.id).unwrap();
    let part = p.with_file_name(format!(".{}.json.part", run.id));
    let lock = crate::temp_lock::file("plan-run", &p).unwrap();
    std::thread::scope(|s| {
        let kept = s.spawn(|| store::create_run(&d, &run));
        while !part.exists() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let held = crate::library::tests::held_for_a_moment(&part);
        drop(lock);
        assert_eq!(kept.join().unwrap(), Ok(p.clone()));
        held.join().unwrap();
    });
    assert_eq!(store::load_run(&p).unwrap(), run);
    assert!(!part.exists());
    fs::remove_dir_all(&d).unwrap();
}

/// A run needs a Full Wind test's take until the 24 Hours After step it is
/// set against has ended; no other take, nor another run's (#4242).
#[test]
fn a_run_needs_its_full_wind_take_until_the_24_h_step_ends() {
    let plan = Plan {
        name: "Next Day".into(),
        steps: vec![
            Step::hold("DU", Some(1.0)),
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
            Step::positions_test(Wind::FullWind),
        ],
    };
    let at = "2026-12-10T09:00:00.000Z";
    let mut run = Run::new("0123456789abcdef".into(), "w", &plan, at, None).unwrap();
    let needs = |run: &Run| (0..4).map(|i| run.needs(&run.link(i))).collect::<Vec<_>>();
    assert_eq!(needs(&run), [false, true, false, false]);
    let elsewhere = PlanLink {
        run: "0f0f0f0f0f0f0f0f".into(),
        step: 2,
    };
    assert!(!run.needs(&elsewhere));
    for i in 0..3 {
        run.begin(i, at, &[]).unwrap();
        run.end(i, at, None).unwrap();
    }
    assert_eq!(needs(&run), [false; 4]);
}
