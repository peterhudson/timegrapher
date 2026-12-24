//! A Test Plan the app stopped in (#3198: no Resume), headless on the
//! test's own stand: the run file is left as a stopped app leaves it (a
//! step begun, not ended), and the next launch ends it where it got to,
//! as Stop Plan would have, so it opens as saved.

use super::*;
use crate::app::plan_run::tests::{bench, four_steps, Bench, H, T0};
use timegrapher_core::plan::{store, Plan, RowState, Step};

fn utc(unix: f64) -> String {
    plan_run::utc_of(unix)
}

/// `plan` left running in watch "W" as a stopped app leaves it: started
/// at `T0`, each of `ended` steps run in turn and ended at its time (in
/// hours from `T0`), the next begun at the last of them.
fn left_running(b: &mut Bench, plan: &Plan, ended: &[f64]) -> Run {
    let id = b.app.open_watch().unwrap().watch.id.clone();
    let mut run = Run::new(store::new_run_id(), &id, plan, &utc(T0), None).unwrap();
    let mut from = 0.0;
    for (i, &h) in ended.iter().enumerate() {
        run.begin(i, &utc(T0 + from * H), &[]).unwrap();
        let take = (i == 0).then_some("full wind");
        run.end(i, &utc(T0 + h * H), take).unwrap();
        from = h;
    }
    run.begin(ended.len(), &utc(T0 + from * H), &[]).unwrap();
    store::create_run(&b.watch_dir, &run).unwrap();
    b.app.scan_library();
    run
}

fn kept(b: &Bench, run: &Run) -> Run {
    store::load_run(&store::run_path(&b.watch_dir, run.id()).unwrap()).unwrap()
}

/// The launch ends the run at the cut, never at the launch, and nothing
/// runs; its row then says how far it got and when it stopped. A second
/// launch finds nothing more to end.
#[test]
fn a_cut_run_ends_at_launch_where_it_got_to() {
    let mut b = bench("cut-ends", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0, 1.5]);
    let now = T0 + 9.0 * H;
    b.app.stop_cut_short_plans_at(now);
    assert!(b.app.bench.test.plan_run.is_none());
    let kept = kept(&b, &run);
    assert_eq!(kept.stopped, Some(utc(T0 + 1.5 * H)));
    assert_eq!(
        plan::words::group_tags(&kept, false, now),
        "Stopped · 2 of 4 steps done"
    );
    assert_eq!(
        plan::row_state(&kept, 2, now, 6),
        Some(RowState::Stopped {
            stopped_unix: T0 + 1.5 * H,
            length_s: 0.0
        })
    );
    assert_eq!(plan::row_state(&kept, 3, now, 6), Some(RowState::NotRun));
    // Listed as saved.
    let Ok(Some(l)) = &b.app.library else {
        panic!("no library")
    };
    assert_eq!(l.find("W").unwrap().plan_runs, vec![kept.clone()]);
    b.app.stop_cut_short_plans_at(T0 + 10.0 * H);
    assert_eq!(self::kept(&b, &run), kept, "ended once");
}

/// A copy that only reads the library (another copy holds its lock, and
/// may be running the plan) leaves the run file as it was (Felix 52).
#[test]
fn a_copy_that_only_reads_the_library_never_touches_a_run() {
    let mut b = bench("cut-read-only", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0]);
    match &mut b.app.library {
        Ok(Some(l)) => l.read_only = Some("Another copy has it".into()),
        _ => panic!("no library"),
    }
    b.app.stop_cut_short_plans_at(T0 + 3.0 * H);
    assert_eq!(kept(&b, &run), run, "the run file is left as it was");
}

/// A copy running a plan that turns to another Watches folder lets go of
/// the old one, and the plan goes on there: the copy that takes that
/// folder over leaves the run as it was (Felix 88 on #3842).
#[test]
fn a_copy_that_takes_the_library_over_never_ends_a_run() {
    let mut b = bench("cut-take-over", &[four_steps()]);
    let run = left_running(&mut b, &four_steps(), &[1.0]);
    let mut other = TimegrapherApp::with_devices(Vec::new(), None);
    other.use_library(Some(b.base.join("Timegrapher Data")));
    let reads = |a: &TimegrapherApp| matches!(&a.library, Ok(Some(l)) if l.held_elsewhere());
    assert!(reads(&other));
    b.app.use_library(Some(b.base.join("Elsewhere")));
    let ctx = egui::Context::default();
    for _ in 0..2 {
        other.take_over_asked = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            other.take_over_library(ctx)
        });
    }
    assert!(!reads(&other), "taken over");
    assert_eq!(kept(&b, &run), run, "the run file is left as it was");
}

/// A one-step plan, an hour's hold, cut 12 s into its take: the take
/// records into its folder in the watch as it goes (every
/// `recorder::STREAM_EVERY_S` of sound, its session file naming the run),
/// so the cut leaves it there, linked. Gives the run, the take's folder
/// name and the end of its sound, Unix seconds.
fn hold_cut_with_its_take(tag: &str) -> (Bench, Run, String, f64) {
    let hold = Plan {
        name: "Hold It".into(),
        steps: vec![Step::hold("CL", Some(H))],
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
    // The app stops here, and launches again on the same Watches folder.
    // The stopped copy's unsaved sound goes; the take in the watch stays.
    let fresh = TimegrapherApp::with_devices(Vec::new(), None);
    let mut stopped = std::mem::replace(&mut b.app, fresh);
    stopped.bench.session.discard_recording();
    drop(stopped);
    b.input = None;
    b.app.use_library(Some(b.base.join("Timegrapher Data")));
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

/// The take under way at a cut is in the watch, linked: the launch keeps
/// it as the step's take and ends the run where its sound ends, whether
/// or not the hold's time ran out meanwhile (Norm 205 on #3160).
#[test]
fn the_take_under_way_at_a_cut_is_kept_and_the_run_ends_at_its_sound() {
    let (mut b, run, take, heard_to) = hold_cut_with_its_take("cut-streamed");
    b.app.stop_cut_short_plans_at(heard_to + 3.0 * H);
    let kept = kept(&b, &run);
    assert_eq!(kept.steps[0].take.as_deref(), Some(take.as_str()));
    assert_eq!(kept.stopped, Some(utc(heard_to)));
    assert_eq!(kept.steps[0].ended, None, "stopped, not done");
}
