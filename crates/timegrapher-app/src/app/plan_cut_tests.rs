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
        Some(plan::words::interrupted_prompt(&run, "W", 0, T0).as_str())
    );
    assert!(b
        .app
        .plan_cut_prompt()
        .unwrap()
        .starts_with("Test Plan \"Bench Check\" on W was interrupted at step 1 of 4 because "));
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

/// The hold was interrupted. The later run-down needs the list of the
/// station picked for Resume, even while a different bench is on show.
#[test]
fn a_run_down_cycle_off_the_range_greys_resume_on_the_picked_station() {
    use crate::app::plan_run::tests::{hold_then_run_down, nine_down_off_range};
    let plan = hold_then_run_down(RunDownPositions::CycleList);
    let mut b = bench("cut-run-down-range", std::slice::from_ref(&plan));
    let run = left_running(&mut b, &plan, &[]);
    let refused = nine_down_off_range(&mut b.app);
    b.app.bench.test.positions_list = guided::List::Mine;
    b.app.my_list.stops = vec![Position::DialUp.core().into()];
    b.app.add_station();
    b.app.stations[1].stand = b.app.station().stand.clone();
    let now = T0 + 60.0;
    b.app.find_plan_cuts_at(now);
    b.app.pick_plan_cut_station(0);
    assert_eq!(b.app.plan_resume_greyed(now), None);
    b.app.pick_plan_cut_station(1);
    assert_eq!(b.app.plan_resume_greyed(now).as_deref(), Some(refused));
    b.app.resume_plan_cut_at(now);
    assert_eq!(kept(&b, &run), run);
    assert!(b.app.plan_cut_prompt().is_some());
    assert!(b.app.bench.test.plan_run.is_none());
}

/// Resume, like Start Plan, needs a named position for a run-down
/// cycling My List on its station. The interruption stays kept.
#[test]
fn a_run_down_cycle_needs_a_named_position_on_the_station_picked_for_resume() {
    let plan = crate::app::plan_run::tests::hold_then_run_down(RunDownPositions::CycleList);
    let mut b = bench("cut-run-down-unnamed", std::slice::from_ref(&plan));
    let run = left_running(&mut b, &plan, &[]);
    b.app.bench.test.positions_list = guided::List::Mine;
    b.app.my_list.stops = vec![timegrapher_core::stop::Stop::typed("Side", 30.0, 60.0).unwrap()];
    b.app.add_station();
    b.app.stations[1].stand = b.app.station().stand.clone();
    let now = T0 + 60.0;
    b.app.find_plan_cuts_at(now);
    b.app.pick_plan_cut_station(1);
    assert_eq!(b.app.plan_resume_greyed(now), None);
    b.app.pick_plan_cut_station(0);
    assert_eq!(
        b.app.plan_resume_greyed(now).as_deref(),
        Some("My List has no named position for the stand to turn the watch to")
    );
    b.app.resume_plan_cut_at(now);
    assert_eq!(kept(&b, &run), run);
    assert!(b.app.plan_cut_prompt().is_some());
    assert!(b.app.bench.test.plan_run.is_none());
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
        .contains("interrupted at step 4 of 4 because "));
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

/// A copy of the app that only reads the library (another copy holds its
/// lock, and may be running the plan) asks about no run; and a prompt
/// already up when the lock goes writes nothing to the run file (Felix 52
/// on #3160).
#[test]
fn a_copy_that_only_reads_the_library_never_touches_a_run() {
    let mut b = bench("cut-read-only", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0]);
    let now = T0 + 3.0 * H;
    let why = "Another copy of the app has the Watches folder open".to_string();
    let lock = |a: &mut TimegrapherApp, on: Option<String>| match &mut a.library {
        Ok(Some(l)) => l.read_only = on,
        _ => panic!("no library"),
    };
    lock(&mut b.app, Some(why.clone()));
    b.app.find_plan_cuts_at(now);
    assert_eq!(
        b.app.plan_cut_prompt(),
        None,
        "no prompt in a read-only copy"
    );
    // Found while it held the lock, then lost it with the prompt up.
    lock(&mut b.app, None);
    b.app.find_plan_cuts_at(now);
    assert!(b.app.plan_cut_prompt().is_some());
    lock(&mut b.app, Some(why.clone()));
    b.app.stop_plan_cut();
    b.app.resume_plan_cut_at(now);
    assert_eq!(kept(&b, &run), run, "the run file is left as it was");
    assert!(b.app.bench.test.plan_run.is_none());
    assert_eq!(b.app.message.clone().unwrap().0, why);
}

/// A one-step plan, an hour's hold, cut 12 s into its take: the take
/// records into its folder in the watch as it goes (every
/// `recorder::STREAM_EVERY_S` of sound, its session file naming the run),
/// so the cut leaves it there, linked. Gives the run, the take's folder
/// name and the end of its sound, Unix seconds.
fn hold_cut_with_its_take(tag: &str) -> (Bench, Run, String, f64) {
    let hold = Plan {
        name: "Hold It".into(),
        steps: vec![Step::HoldAPosition {
            position: "CL".into(),
            for_s: Some(H),
        }],
    };
    let mut b = bench(tag, std::slice::from_ref(&hold));
    b.app.start_plan_at(T0);
    b.until(T0, "the hold listens", |a| a.running());
    let tx = b.input.clone().expect("the hold's input");
    let start = std::time::SystemTime::now();
    for k in 0..12u64 {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: vec![0.0; 48_000],
            at: start + std::time::Duration::from_secs(k),
        }))
        .unwrap();
        let to = b.app.heard_s() + 0.9;
        for _ in 0..500 {
            b.app.poll_for(std::time::Duration::from_millis(50));
            if b.app.heard_s() >= to {
                break;
            }
        }
    }
    b.app.wait_for_save();
    let run = b.run().clone();
    // The app stops here, and launches again on the same Watches folder,
    // its station's stand as before. The stopped copy's unsaved sound goes;
    // the take in the watch stays.
    let stand = b.app.station().stand.clone();
    let fresh = TimegrapherApp::with_devices(Vec::new(), None);
    let mut stopped = std::mem::replace(&mut b.app, fresh);
    stopped.bench.session.discard_recording();
    drop(stopped);
    b.input = None;
    b.app.use_library(Some(b.base.join("Timegrapher Data")));
    b.app.station_mut().stand = stand;
    let Ok(Some(l)) = &b.app.library else {
        panic!("no library")
    };
    let t = (l.watches[0].takes.iter())
        .find(|t| t.plan_run == Some(run.link(0)))
        .expect("the take under way, in the watch");
    assert!(t.duration_s.unwrap() >= 5.0, "{:?}", t.duration_s);
    let started = timegrapher_core::full_wind::unix_of_utc(t.started_utc.as_deref().unwrap());
    let heard_to = started.unwrap() + t.duration_s.unwrap();
    let name = t.name.clone();
    (b, run, name, heard_to)
}

/// The take under way at a cut is in the watch, linked: the launch finds
/// it, its sound's end is the prompt's time, and Stop Plan keeps it as the
/// step's take (Norm 205 on #3160).
#[test]
fn the_take_under_way_at_a_cut_is_found_in_the_watch_and_kept() {
    let (mut b, run, take, heard_to) = hold_cut_with_its_take("cut-streamed");
    b.app.find_plan_cuts_at(heard_to + 3.0 * H);
    let c = b.app.plan_cuts.first().expect("found").clone();
    assert_eq!(c.found.take.as_deref(), Some(take.as_str()));
    assert!(
        (c.found.at_unix - heard_to).abs() < 1e-6,
        "the prompt's time is the sound's end"
    );
    b.app.stop_plan_cut();
    let kept = kept(&b, &run);
    assert_eq!(kept.steps[0].take.as_deref(), Some(take.as_str()));
    assert_eq!(kept.stopped, Some(utc(heard_to)));
}

/// A hold whose time ran out in the break ends where its take was last
/// heard, with that take (Norm 205 on #3160).
#[test]
fn a_hold_ended_in_the_break_keeps_its_take_and_ends_at_its_sound() {
    let (mut b, run, take, heard_to) = hold_cut_with_its_take("cut-streamed-hold");
    let now = heard_to + 3.0 * H;
    b.app.find_plan_cuts_at(now);
    assert_eq!(b.app.plan_resume_why_not(now), None);
    b.app.resume_plan_cut_at(now);
    assert_eq!(
        b.app.plan_cut_prompt(),
        None,
        "{:?} {:?}",
        b.app.message,
        b.app.ready_test()
    );
    let kept = kept(&b, &run);
    assert_eq!(kept.steps[0].ended, Some(utc(heard_to)));
    assert_eq!(kept.steps[0].take.as_deref(), Some(take.as_str()));
}

/// Not Now leaves the run file as it is, and the next launch asks again;
/// with two stations Resume goes on the one whose stand can turn the
/// watch, and its greying follows the station picked (Hugh 171 on #3160).
#[test]
fn not_now_leaves_the_run_and_the_station_menu_picks_the_stand() {
    let mut b = bench("cut-not-now", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0]);
    let now = T0 + 3.0 * H;
    b.app.find_plan_cuts_at(now);
    b.app.not_now_plan_cut();
    assert_eq!(b.app.plan_cut_prompt(), None);
    assert_eq!(kept(&b, &run), run);
    b.app.find_plan_cuts_at(now);
    assert!(b.app.plan_cut_prompt().is_some(), "asked again");
    // The stand on a second station, none on the one on show.
    let stand = b.app.station().stand.clone();
    b.app.add_station();
    b.app.stations[1].stand = stand;
    b.app.station_mut().stand = None;
    b.app.find_plan_cuts_at(now);
    assert_eq!(b.app.plan_cuts[0].station, 1);
    assert_eq!(b.app.plan_resume_why_not(now), None);
    b.app.pick_plan_cut_station(0);
    assert_eq!(
        b.app.plan_resume_why_not(now),
        Some(plan::words::NEEDS_STAND)
    );
}

/// With Listen When the App Opens, the app listens behind the prompt:
/// Resume stops that first, so the run's watch is picked and the resumed
/// step's take is kept in it, naming the run (Walter 212 on #3160).
#[test]
fn resume_from_an_app_listening_at_launch_keeps_the_take_in_the_watch() {
    let mut b = bench("cut-listening", &[four_steps()]);
    let w = b.app.open_watch().unwrap().watch.id.clone();
    left_running(&mut b, &four_steps(), &[]);
    let now = T0 + 2.0 * H;
    // As launch leaves it: no watch picked, Quick Listen listening.
    b.app.watches_view.watch_open = None;
    b.app.quick_listen(false);
    b.until(now, "listening at launch", |a| a.running());
    assert!(b.app.open_watch().is_none());
    b.app.find_plan_cuts_at(now);
    b.app.resume_plan_cut_at(now);
    assert_eq!(b.app.plan_cut_prompt(), None, "{:?}", b.app.message);
    let id = b.app.open_watch().map(|e| e.watch.id.clone());
    assert_eq!(id.as_deref(), Some(w.as_str()), "the run's watch picked");
    b.end_test(0, now + 60.0);
    assert_eq!(b.kept_take(0), b.run().link(0));
}

/// Two runs left running in one library, on one station: once the
/// first is resumed and measuring, the second's Resume is greyed saying
/// why, and pressing it changes nothing: the first plan still runs its
/// test, and the second's run file is as it was (code review on #3160).
#[test]
fn a_second_resume_on_a_station_running_a_plan_is_greyed_and_does_nothing() {
    let mut b = bench("cut-two-one-station", &[four_steps()]);
    let one = left_running(&mut b, &four_steps(), &[]);
    let two = left_running(&mut b, &four_steps(), &[]);
    let now = T0 + 2.0 * H;
    b.app.find_plan_cuts_at(now);
    assert_eq!(b.app.plan_cuts.len(), 2);
    b.app.resume_plan_cut_at(now);
    b.until(now, "measuring", |a| a.guided_running());
    let first = b.app.plans_running(now);
    assert_eq!(first.len(), 1);
    let (first_id, second) = if first[0] == one.id() {
        (one.id(), &two)
    } else {
        (two.id(), &one)
    };
    assert_eq!(b.app.plan_cuts.len(), 1);
    assert_eq!(b.app.plan_cuts[0].station, 0, "no free station to start at");
    assert_eq!(
        b.app.plan_resume_why_not(now),
        Some(
            "This station is already running a plan, listening or reading a take. \
             Not Now asks again at the next launch."
        )
    );
    b.app.resume_plan_cut_at(now);
    assert_eq!(b.app.plan_cuts.len(), 1, "the prompt stays up");
    assert!(
        b.app.guided_running(),
        "the first plan's test still measures"
    );
    assert_eq!(b.app.plans_running(now), vec![first_id.to_string()]);
    assert_eq!(kept(&b, second), *second, "the second run file untouched");
    let step = &kept(
        &b,
        &store::load_run(&store::run_path(&b.watch_dir, first_id).unwrap()).unwrap(),
    )
    .steps[0];
    assert!(
        step.began.is_some() && step.ended.is_none(),
        "step 1 still measured"
    );
}

/// With a second station holding a ready stand, the second prompt's
/// Station menu starts there, and Resume runs it there: both plans run
/// (code review on #3160).
#[test]
fn a_second_resume_starts_at_a_free_station_and_both_plans_run() {
    let mut b = bench("cut-two-stations", &[four_steps()]);
    let one = left_running(&mut b, &four_steps(), &[]);
    let two = left_running(&mut b, &four_steps(), &[]);
    let stand = b.app.station().stand.clone();
    b.app.add_station();
    b.app.stations[1].stand = stand;
    let now = T0 + 2.0 * H;
    b.app.find_plan_cuts_at(now);
    assert_eq!(b.app.plan_cuts[0].station, 0);
    b.app.resume_plan_cut_at(now);
    assert_eq!(b.app.plans_running(now).len(), 1, "{:?}", b.app.message);
    assert_eq!(b.app.plan_cuts[0].station, 1, "starts at the free station");
    assert_eq!(b.app.plan_resume_why_not(now), None);
    b.app.resume_plan_cut_at(now);
    assert_eq!(b.app.plan_cut_prompt(), None, "{:?}", b.app.message);
    let mut running = b.app.plans_running(now);
    running.sort();
    let mut both = vec![one.id().to_string(), two.id().to_string()];
    both.sort();
    assert_eq!(running, both);
}
