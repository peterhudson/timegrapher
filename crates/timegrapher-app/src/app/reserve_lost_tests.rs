//! A cycled run whose app loses sound (#3729, Norm 262): the visit runs
//! later by what was lost, and the loss is no stop of the watch. Its take
//! opens with every visit where it was heard, by a file kept before #3735
//! too.

use super::reserve_rounds_tests::{heard_in, hours_now, Watch};
use super::*;
use timegrapher_core::measure::Caveat;
use timegrapher_core::power_reserve::Visit;

/// A visit of 5 s of Settle and 20 s measured that loses 40 s of sound
/// part way turns once it has measured its 20 s, and the next one, losing
/// more than the ten minutes that end a run, does the same: no stop is
/// listed and the run goes on.
#[test]
fn a_visit_that_loses_sound_is_still_measured_whole() {
    let chosen = ["DU", "DD"].map(String::from).to_vec();
    let cycle = Step::cycle(
        RunDownPositions::Chosen(chosen),
        plan::Until::ForH { h: 5.0 },
    );
    let plan = Plan {
        name: "Lost".into(),
        steps: vec![cycle.timed(5.0, 20.0)],
    };
    let mut b = bench("lost-sound", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 15, 0, T0);
    for (heard_s, lost_s) in [(15, 40), (43, 700)] {
        let tx = b.input.as_ref().unwrap();
        tx.send(Event::Lost(48_000 * lost_s)).unwrap();
        hear_run_on(&mut b, heard_s, 28, 0, T0 + 100.0);
    }
    let live = b.app.bench.recording.live.as_ref().unwrap();
    assert_eq!(live.lost(), [(15.0, 55.0), (83.0, 783.0)]);
    let visits = b.app.reserve_visits().unwrap();
    let codes: Vec<_> = visits.iter().map(|v| v.position.as_str()).collect();
    assert_eq!(codes, ["DU", "DD", "DU"]);
    // Read every two seconds, so a turn starts within two of its due.
    for (v, lost_s) in visits.iter().zip([40.0, 700.0]) {
        let heard_s = v.to_s.unwrap() - v.measure_from_s - lost_s;
        assert!((20.0..=23.0).contains(&heard_s), "{heard_s} s in {v:?}");
    }
    let t = b.app.bench.test.reserve.as_ref().unwrap();
    assert!(t.running() && t.heard.pauses.is_empty(), "{:?}", t.heard);
}

/// Sound lost before a turn that failed (#3714, Felix 88): the run on the
/// bench leaves that turn out where it was heard, and its take, 40 s
/// shorter, leaves out the same sound.
#[test]
fn a_turn_that_failed_after_sound_was_lost_is_left_out_where_it_was() {
    let mut b = bench("lost-turn-failed", &[run_down_only()]);
    open_fakes_failing_at(&b.log, CorePosition::H9);
    b.timings(10.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run-down began", |a| a.reserve_running());
    hear_run(&mut b, 15, 0, T0);
    let tx = b.input.as_ref().unwrap();
    tx.send(Event::Lost(48_000 * 40)).unwrap();
    // Two visits of 10 s of Settle and 20 s measured, and the Settle after.
    hear_run_on(&mut b, 15, 70, 0, T0 + 100.0);
    let (from, to) = b.app.cycle_lost().expect("the turn to CD failed");
    assert!(from > 100.0 && b.app.heard_s() > to, "{from} to {to}");
    b.app.stop_plan_at(T0 + 600.0);
    b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
    assert_eq!(b.app.cycle_lost(), Some((from, to)), "still on the bench");
    let kept = run_down_results(&b, 0).cycle.unwrap();
    let (a, z) = kept.lost_s.unwrap();
    assert_eq!(Some(a), kept.visits[1].to_s);
    for (kept_s, heard_s) in [(a, from), (z, to)] {
        assert!((heard_s - kept_s - 40.0).abs() < 1e-3, "{kept_s} {heard_s}");
    }
    // Read just stopped, it leaves out what its take does (#3865).
    let read = |a: &TimegrapherApp| a.stopped_take().is_some();
    b.until_within(T0 + 600.0, "the stopped run was read", 120, read);
    let at_stop = b.app.stopped_take().unwrap().live.masked().to_vec();
    // The whole take too, wherever the stand left the watch (#3872).
    let whole_at_stop = b.app.whole_take().expect("read whole at Stop").m;
    let (opened, _) = opened_again(&b);
    let in_take = opened.bench.recording.live.as_ref().unwrap().masked();
    let near = |(x, y): (&(f64, f64), &(f64, f64))| (x.0 - y.0).abs().max((x.1 - y.1).abs()) < 1e-3;
    assert!(
        at_stop.len() == in_take.len() && at_stop.iter().zip(in_take).all(near),
        "{at_stop:?} {in_take:?}"
    );
    let settling = opened.strip_settles();
    let shaded = |s: &(f64, f64, &str)| s.0 <= a && (s.1 - z).abs() < 1e-6;
    assert!(settling.iter().any(shaded), "{settling:?}");
    // Its whole reading leaves its turns and settlings out too (#3832).
    let live = opened.bench.recording.live.as_ref().unwrap();
    let left_out = opened.cycle_settles(f64::MAX);
    let inside = |t: f64| timegrapher_core::session::in_mask(&left_out, t);
    let outside = live.beats().iter().filter(|b| !inside(b.time)).count();
    let whole = opened.whole_take().expect("the run read whole").m;
    assert_eq!(whole.beats, outside);
    assert_eq!(whole_at_stop.beats, outside);
    // Nor is an amplitude read with a turn's or settling's beats at its edge.
    let clear = |w: &&timegrapher_core::amplitude::AmplitudeWindow| {
        (left_out.iter()).all(|&(a, z)| w.end_s <= a || w.start_s >= z)
    };
    let clear = live.amplitude_windows().iter().filter(clear).count();
    assert_eq!(whole.amplitude_windows, clear);
}

/// An input that fails just after sound was lost, before the run is read
/// again: the loss is no pause and no stop of the watch. The run waits for
/// where to keep it, and a crash then opens it with its visits where they
/// were heard, though more sound was lost in the first.
#[test]
fn a_run_whose_input_fails_after_a_loss_opens_as_it_ended() {
    let mut b = bench("lost-failed", &[]);
    b.timings(5.0, 20.0);
    b.app.new_take(NewTake::PowerReserve, false);
    b.app.watches_view.watch_open = None;
    b.app.bench.test.reserve_positions = RunDownPositions::CycleSix;
    b.app.start_reserve_asked(true);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 15, 0, T0);
    let tx = b.input.as_ref().unwrap();
    tx.send(Event::Lost(48_000 * 70)).unwrap();
    hear_run_on(&mut b, 15, 28, 0, T0 + 100.0);
    let heard = b.app.reserve_visits().unwrap().to_vec();
    assert_eq!(heard.len(), 2, "{heard:?}");
    b.app.bench.recording.live.as_mut().unwrap().skip(700.0);
    assert!(b.app.reserve_input_failed(false));
    let results = |a: &TimegrapherApp| {
        let t = a.bench.test.reserve.as_ref().expect("the run");
        t.results.clone().expect("its results")
    };
    let ended = results(&b.app);
    assert_eq!(ended.ending, core_reserve::Ending::InputFailed);
    assert!(ended.pauses.is_empty(), "{:?}", ended.pauses);

    let kept = b.app.bench.session.recorder.as_ref().unwrap().dir();
    let written = std::fs::read_to_string(kept.join(core_reserve::FILE)).unwrap();
    let app = opened_after_a_crash(kept, &b.base.join("crashed"));
    let opened = results(&app);
    assert_eq!(opened.to_json(), written, "on the sound's clock already");
    assert_eq!(opened.ending, ended.ending);
    let from = |v: &[Visit]| v[1].measure_from_s;
    let moved = from(&heard) - from(&opened.cycle.unwrap().visits);
    assert!((moved - 70.0).abs() < 0.01, "moved by {moved} s");
}

/// In one position each 20 s is read as one stretch, and the one
/// that lost sound isn't whole, which the plan's rules pass over.
#[test]
fn a_plans_stretch_in_one_position_that_lost_sound_is_not_whole() {
    let cycle = Step::cycle(RunDownPositions::One("CH".into()), plan::Until::Continue);
    let plan = Plan {
        name: "Lost".into(),
        steps: vec![cycle.timed(5.0, 20.0)],
    };
    let mut b = bench("lost-one", &[plan]);
    b.app.start_plan_at(T0);
    b.run_held_for(5.0, 20.0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 30, 0, T0);
    let tx = b.input.as_ref().unwrap();
    tx.send(Event::Lost(48_000 * 8)).unwrap();
    hear_run_on(&mut b, 30, 45, 0, T0 + 100.0);
    let reads = b.app.plan_reads(T0 + 100.0);
    let whole: Vec<bool> = reads.iter().map(|r| r.whole).collect();
    assert_eq!(whole, [true, false, true], "{reads:?}");
}

/// Each position's seconds measured and its amplitude, as This Take has
/// them: Dial Up, then Crown Left.
fn read(app: &TimegrapherApp) -> [(f64, f64); 2] {
    let table = app.free_table(&egui::Context::default()).unwrap();
    [CorePosition::CH, CorePosition::H6].map(|p| {
        let label = guided::position_label(p);
        let row = table.rows.iter().find(|r| r.0 == label).unwrap();
        let guided::FreeCell::Read(_, Some(amplitude), _) = row.2 else {
            panic!("{label}: {:?}", row.2);
        };
        (row.1, amplitude)
    })
}

/// The hour of a run whose two whole rounds hold four visits of 19 to 23 s
/// heard: Read is those alone, no beat is missing from them, and nothing in
/// them was masked by hand (#4796).
fn read_as_heard(hours: &[core_reserve::Hour], when: &str) {
    let [h] = hours else {
        panic!("{when}: {hours:?}");
    };
    assert_eq!(h.mean_of.unwrap().rounds, 2, "{when}");
    assert!((76.0..=92.0).contains(&h.read_s), "{when}: {h:?}");
    let wrong = |c: &Caveat| matches!(c, Caveat::BeatsMissing { .. } | Caveat::Masked { .. });
    assert!(!h.caveats.iter().any(wrong), "{when}: {h:?}");
}

/// The ended run's `hours` read so too, and read again at another lift angle
/// before its take is opened.
fn read_again_as_heard(b: &mut Bench, hours: &[core_reserve::Hour]) {
    read_as_heard(hours, "ended");
    b.app.set_lift(b.app.bench.take.lift_deg - 2.0);
    let read = b.app.old_hours_reader().expect("its hours to read");
    let again = read().unwrap().hours;
    assert_ne!(again[0].amplitude_deg, hours[0].amplitude_deg);
    read_as_heard(&again, "ended, at another lift angle");
    b.app.set_lift(b.app.bench.take.lift_deg + 2.0);
}

/// The watch, 290 degrees in Dial Up, 250 in Crown Left and 200 between, is
/// heard in its place in each while sound is lost in a visit, in a Settle
/// and in a turn: running, in its take opened, in one kept before #3735,
/// and in the one a crash leaves.
#[test]
fn a_run_that_lost_sound_opens_with_each_visit_where_it_was_heard() {
    let cycle = Step::cycle(
        RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]),
        plan::Until::ForH { h: 5.0 },
    );
    let plan = Plan {
        name: "Lost".into(),
        steps: vec![cycle.timed(5.0, 20.0)],
    };
    let mut b = bench("lost-opened", &[plan]);
    // The second turn to Crown Left arrives once its sound is lost.
    let arrives = Arc::new(AtomicBool::new(true));
    open_fakes_holding(&b.log, CorePosition::H6, &arrives);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    let mut watch = Watch::new(200);
    let tx = b.input.clone().unwrap();
    let mut lost: Vec<&str> = Vec::new();
    let mut k = 0;
    let visits = |b: &Bench| b.app.reserve_visits().unwrap_or_default().to_vec();
    while visits(&b).len() < 6 {
        assert!(k < 190, "{lost:?} {:?}", visits(&b));
        let v = visits(&b);
        let now = b.app.heard_s();
        let turning = b.turns().len() > v.len();
        let next = v.last().and_then(|at| match (v.len(), lost.len()) {
            (1, 0) if now > at.measure_from_s + 8.0 => Some("measuring"),
            (3, 1) if now > at.from_s + 1.0 => Some("settling"),
            (3, 2) if turning => Some("turning"),
            _ => None,
        });
        if let Some(when) = next {
            lost.push(when);
            tx.send(Event::Lost(48_000 * 70)).unwrap();
            arrives.store(when != "settling", Ordering::Relaxed);
        }
        let samples = watch.second(heard_in(&b.app));
        let at = b.clock + std::time::Duration::from_secs(k);
        let block = timegrapher_core::capture::Block { samples, at };
        tx.send(Event::Audio(block)).unwrap();
        for _ in 0..500 {
            b.app.poll_for(std::time::Duration::from_millis(50));
            if b.app.heard_s() >= now + 0.9 {
                break;
            }
        }
        b.app.bench.recording.audio_at = Some(Instant::now());
        b.app.reserve_follow();
        b.app.plan_tick_at(T0 + k as f64);
        std::thread::sleep(std::time::Duration::from_millis(3));
        k += 1;
    }
    assert_eq!(lost, ["measuring", "settling", "turning"]);
    let right = |rows: [(f64, f64); 2], when: &str| {
        // Three visits in Dial Up and two in Crown Left.
        for ((heard_s, amplitude), (n, was)) in rows.into_iter().zip([(3.0, 290.0), (2.0, 250.0)]) {
            assert!((amplitude - was).abs() < 2.0, "{when}: {rows:?}");
            let each = heard_s / n;
            assert!((19.0..=23.0).contains(&each), "{when}: {rows:?}");
        }
    };
    right(read(&b.app), "running");
    read_as_heard(&hours_now(&mut b), "running");
    let heard = visits(&b);
    let ran_on = b.app.bench.test.reserve.as_ref().unwrap().heard.clone();

    // What a crash now would leave.
    b.app.wait_for_so_far();
    b.app.keep_cycle_so_far();
    b.app.wait_for_so_far();
    let rec = b.app.bench.session.recorder.as_mut().unwrap();
    rec.flush().unwrap();
    let kept = rec.dir().to_path_buf();
    let crashed = opened_after_a_crash(&kept, &b.base.join("crashed"));
    right(read(&crashed), "crashed");

    b.app.stop_plan_at(T0 + 900.0);
    b.until_within(T0 + 900.0, "the cycle kept its take", 120, step_kept);
    let results = run_down_results(&b, 0);
    let spans = |v: &[Visit]| -> Vec<f64> {
        let closed = v.iter().filter_map(|v| Some(v.to_s? - v.measure_from_s));
        closed.collect()
    };
    let kept = spans(&results.cycle.as_ref().unwrap().visits);
    assert!(kept.iter().all(|s| (19.0..=23.0).contains(s)), "{kept:?}");
    assert!(spans(&heard)[0] > 90.0, "heard on a clock that ran on");
    assert_eq!(results.hours[0].span_s, results.run_s);
    read_again_as_heard(&mut b, &results.hours);

    let take = b.run().steps[0].take.clone().unwrap();
    let dir = b.watch_dir.join(library::TAKES).join(take);
    let open = |b: &mut Bench| {
        b.app.open_recording(&dir, false);
        let opened = |a: &TimegrapherApp| a.bench.recording.batch.is_none();
        b.until_within(T0 + 900.0, "the take opened", 120, opened);
        read(&b.app)
    };
    right(open(&mut b), "opened");

    // As the app kept it before: on the clock it was heard on, unmarked.
    let mut old = results.clone();
    old.times = None;
    (old.first_beat_s, old.last_beat_s) = (ran_on.first_s.unwrap(), ran_on.last_s.unwrap());
    old.cycle.as_mut().unwrap().visits = heard;
    let file = dir.join(core_reserve::FILE);
    std::fs::write(&file, old.to_json()).unwrap();
    right(open(&mut b), "kept before");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old.to_json());
}

/// Two positions of about 20 s after a Settle of 11 or 13 s, with no sound
/// lost: the whole take reads every beat between the turns and settlings,
/// and the first position is no noise before the watch (#3969).
#[test]
fn a_runs_whole_take_keeps_its_first_position() {
    for settle_s in [11.0, 13.0] {
        let mut b = bench(&format!("first-{settle_s}"), &[run_down_only()]);
        b.timings(settle_s, 20.0);
        b.app.start_plan_at(T0);
        b.until(T0, "the run-down began", |a| a.reserve_running());
        hear_run(&mut b, 90, 0, T0);
        b.app.stop_plan_at(T0 + 600.0);
        b.until_within(T0 + 600.0, "the run-down kept its take", 120, step_kept);
        let (opened, _) = opened_again(&b);
        let left_out = opened.cycle_settles(f64::MAX);
        let inside = |t: f64| timegrapher_core::session::in_mask(&left_out, t);
        let live = opened.bench.recording.live.as_ref().unwrap();
        let outside = live.beats().iter().filter(|b| !inside(b.time)).count();
        let whole = opened.whole_take().expect("the run read whole").m;
        assert_eq!(whole.beats, outside, "{settle_s} s: {left_out:?}");
    }
}
