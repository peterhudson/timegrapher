//! A Test Plan the app stopped in (#3062, A7a), headless on the test's own
//! stand: the run file is left as a stopped app leaves it (a step begun,
//! not ended), the launch finds it and asks in core's words, and Resume
//! or Stop Plan take it up or end it.

use super::*;
use crate::app::plan_run::tests::{bench, four_steps, full_wind, Bench, H, T0};
use timegrapher_core::plan::{store, Plan, RunDownPositions, Step, Wind};

fn utc(unix: f64) -> String {
    plan_run::utc_of(unix)
}

/// `plan` left running in watch "W" as a stopped app leaves it: started
/// at `T0`, each of `ended` steps run in turn and ended at its time (in
/// hours from `T0`), the next begun at the last of them.
fn left_running(b: &mut Bench, plan: &Plan, ended: &[f64]) -> Run {
    left_running_from(b, plan, ended, None)
}

/// [`left_running`], the last step begun at `begun_h` where given, and
/// step 1's take named "full wind".
fn left_running_from(b: &mut Bench, plan: &Plan, ended: &[f64], begun_h: Option<f64>) -> Run {
    let id = b.app.open_watch().unwrap().watch.id.clone();
    let mut run = Run::new(store::new_run_id(), &id, plan, &utc(T0), None).unwrap();
    let mut from = 0.0;
    for (i, &h) in ended.iter().enumerate() {
        run.begin(i, &utc(T0 + from * H)).unwrap();
        let take = (i == 0).then_some("full wind");
        run.end(i, &utc(T0 + h * H), take).unwrap();
        from = h;
    }
    let begun = begun_h.unwrap_or(from);
    run.begin(ended.len(), &utc(T0 + begun * H)).unwrap();
    store::create_run(&b.watch_dir, &run).unwrap();
    b.app.scan_library();
    run
}

fn kept(b: &Bench, run: &Run) -> Run {
    store::load_run(&store::run_path(&b.watch_dir, run.id()).unwrap()).unwrap()
}

/// The prompt names the plan, the step and the cut, never the launch's
/// time; Resume measures the guided test under way again from the resume
/// in a new take, its hours since full wind counted from there (Norm 175
/// Q5 and Q7), and the cut is kept in the run file.
#[test]
fn a_plan_cut_in_a_test_is_asked_about_at_launch_and_resumes_measuring_again() {
    let mut b = bench("cut-test", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[]);
    let now = T0 + 2.0 * H;
    b.app.find_plan_cuts_at(now);
    assert_eq!(
        b.app.plan_cut_prompt().as_deref(),
        Some(plan::words::interrupted_prompt(&run, 0, T0).as_str())
    );
    assert!(b
        .app
        .plan_cut_prompt()
        .unwrap()
        .starts_with("Test Plan \"Bench Check\" was interrupted at step 1 of 4, "));
    assert_eq!(b.app.plan_resume_why_not(now), None);
    b.app.resume_plan_cut_at(now);
    assert_eq!(b.app.plan_cut_prompt(), None, "asked once");
    assert!(b.app.plan_running_at(now), "{:?}", b.app.message);
    let file = std::fs::read_to_string(store::run_path(&b.watch_dir, run.id()).unwrap()).unwrap();
    assert!(file.contains("\"cuts\""), "{file}");
    assert_eq!(b.run().restarted_unix(0), Some(now));
    b.end_test(0, now + 60.0);
    let link = b.kept_take(0);
    assert_eq!(link, b.run().link(0));
    // The plan goes on to its next step.
    b.until(now + 120.0, "step 2 began", |a| {
        a.bench.test.plan_run.as_ref().unwrap().run.steps[1]
            .began
            .is_some()
    });
}

/// Stop Plan on the prompt ends the run at the cut, never at the launch,
/// and nothing runs.
#[test]
fn stop_plan_on_the_prompt_ends_the_run_at_the_cut() {
    let mut b = bench("cut-stop", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0, 1.5]);
    b.app.find_plan_cuts_at(T0 + 9.0 * H);
    b.app.stop_plan_cut();
    assert_eq!(b.app.plan_cut_prompt(), None);
    assert!(b.app.bench.test.plan_run.is_none());
    let kept = kept(&b, &run);
    assert_eq!(kept.stopped, Some(utc(T0 + 1.5 * H)));
    // Once stopped, a launch finds nothing to ask.
    b.app.find_plan_cuts_at(T0 + 10.0 * H);
    assert_eq!(b.app.plan_cut_prompt(), None);
}

/// A hold under way at the cut whose time ran out in the break ends where
/// it was last heard; the plan then waits for its 24 Hours After step.
#[test]
fn a_hold_whose_time_ran_out_in_the_break_ends_at_the_cut() {
    let mut b = bench("cut-hold", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0, 1.5]);
    let now = T0 + 5.0 * H;
    b.app.find_plan_cuts_at(now);
    b.app.resume_plan_cut_at(now);
    let r = b.run().clone();
    assert_eq!(r.steps[2].ended, Some(utc(T0 + 1.5 * H)));
    assert_eq!(
        plan::next(&r, now),
        plan::Next::Wait {
            step: 3,
            at_unix: T0 + 24.0 * H
        }
    );
    assert!(b.app.plan_running_at(now));
    assert!(b.turns().is_empty(), "no turn for a hold already over");
    assert_eq!(kept(&b, &run).steps[2].ended, r.steps[2].ended);
}

/// A computer whose clock reads earlier than the cut can't resume (Felix
/// 42 on #3072): Resume greyed saying so, the run file left as it was,
/// Stop Plan still there.
#[test]
fn a_clock_behind_the_cut_refuses_resume_and_leaves_the_run() {
    let mut b = bench("cut-clock", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0]);
    let now = T0 + 0.5 * H;
    b.app.find_plan_cuts_at(now);
    assert!(b.app.plan_cut_prompt().is_some());
    assert_eq!(
        b.app.plan_resume_why_not(now),
        Some(plan::words::CLOCK_BEHIND)
    );
    b.app.resume_plan_cut_at(now);
    assert!(b.app.bench.test.plan_run.is_none());
    assert!(b.app.plan_cut_prompt().is_some(), "still asked");
    assert_eq!(kept(&b, &run), run);
    b.app.stop_plan_cut();
    assert!(kept(&b, &run).stopped.is_some());
}

/// A Run Down under way at the cut isn't resumed yet (A7b), and a station
/// with no stand can't resume any plan, as Start Plan can't start one.
#[test]
fn resume_is_greyed_for_a_run_down_and_without_a_stand() {
    let plan = Plan {
        name: "Run It Down".into(),
        steps: vec![
            Step::PositionsTest {
                wind: Wind::FullWind,
            },
            Step::RunDown {
                positions: RunDownPositions::Current,
            },
        ],
    };
    let mut b = bench("cut-reserve", std::slice::from_ref(&plan));
    left_running(&mut b, &plan, &[1.0]);
    let now = T0 + 3.0 * H;
    b.app.find_plan_cuts_at(now);
    assert_eq!(
        b.app.plan_resume_why_not(now),
        Some(plan::words::RESUME_RUN_DOWN_NOT_YET)
    );
    b.app.resume_plan_cut_at(now);
    assert!(b.app.bench.test.plan_run.is_none());
    b.app.stop_plan_cut();

    let mut b = bench("cut-stand", &[four_steps()]);
    left_running(&mut b, &four_steps(), &[]);
    b.app.station_mut().stand = None;
    b.app.find_plan_cuts_at(now);
    assert_eq!(
        b.app.plan_resume_why_not(now),
        Some(plan::words::NEEDS_STAND)
    );
}

/// A 24 Hours After test under way at the cut is measured again at the
/// resume with its true hours since full wind, never 24.0 (Norm 175 Q5
/// and Q7), set against the run's own full-wind test.
#[test]
fn a_24_hours_after_test_cut_part_way_runs_again_at_its_true_wind() {
    let mut b = bench("cut-day", &[four_steps()]);
    left_running_from(&mut b, &four_steps(), &[1.0, 1.5, 2.5], Some(24.0));
    let dir = b.watch_dir.join(library::TAKES).join("full wind");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(guided::RESULTS_FILE), full_wind(T0).to_json()).unwrap();
    let now = T0 + 26.0 * H;
    b.app.find_plan_cuts_at(now);
    assert!(b
        .app
        .plan_cut_prompt()
        .unwrap()
        .contains("interrupted at step 4 of 4, "));
    b.app.resume_plan_cut_at(now);
    b.until(now, "the 24 h test began again", |a| a.guided_running());
    let test = b.app.bench.test.guided.as_ref().unwrap();
    assert!(test.full.is_some(), "set against the run's full wind");
    assert_eq!(
        test.wind_h(),
        Some(26.0),
        "hours from the wind to the resume"
    );
    b.end_test(3, now + 60.0);
    assert_eq!(b.kept_take(3), b.run().link(3));
}
