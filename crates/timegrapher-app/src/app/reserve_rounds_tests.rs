//! A cycled Power Reserve run's hours through the app's own running and
//! ended run (#3430, Norm 263's acceptance 5 and 11): the mean of its
//! positions, nothing of the turns and Settles in them, and an old
//! take's stored hours never shown.

use super::*;

/// The watch's streams, one for each amplitude and rate it runs at, taken
/// up from one to the next at the same point of its beat.
pub(super) struct Watch {
    /// Its own seconds so far.
    ran_s: f64,
    /// Dial Up (CH), Crown Left (6H), then a turn or a Settle: 200° and +60 s/d.
    streams: [(f64, Vec<f32>); 3],
}

impl Watch {
    pub(super) fn new(secs: usize) -> Watch {
        let stream = |deg: f64, rate: f64| {
            let cfg = SynthConfig {
                duration_s: secs as f64 + 5.0,
                bph: 21_600,
                rate_s_per_day: 0.0,
                ..Default::default()
            };
            let ticks = generate(&cfg, |_| deg, |_| rate).samples;
            (1.0 + rate / 86_400.0, ticks)
        };
        Watch {
            ran_s: 0.0,
            streams: [stream(290.0, 6.0), stream(250.0, -6.0), stream(200.0, 60.0)],
        }
    }

    /// Its next second, in stream `k`.
    pub(super) fn second(&mut self, k: usize) -> Vec<f32> {
        let (fast, ticks) = &self.streams[k];
        let from = (self.ran_s / fast * 48_000.0).round() as usize;
        self.ran_s += fast;
        ticks[from..from + 48_000].to_vec()
    }
}

/// Which stream the watch is heard on now: its position's while its visit
/// is measured, the turn's otherwise. A second the Settle ends in is heard
/// in the position whole.
pub(super) fn heard_in(app: &TimegrapherApp) -> usize {
    let now = app.heard_s();
    let visits = app.reserve_visits().unwrap_or_default();
    match visits.last() {
        Some(v) if v.to_s.is_none() && now + 1.0 > v.measure_from_s => {
            usize::from(v.position != "DU")
        }
        _ => 2,
    }
}

/// The running test's hours, read again now, as the next minute would.
pub(super) fn hours_now(b: &mut Bench) -> Vec<core_reserve::Hour> {
    b.app.bench.test.reserve_read_s = f64::NEG_INFINITY;
    b.app.bench.test.reserve_hours_s = f64::NEG_INFINITY;
    b.app.reserve_follow();
    b.app.bench.test.reserve.as_ref().unwrap().so_far.clone()
}

/// The run's figures so far or ended: 270°, 0 s/d, in its one hour.
fn the_mean(hours: &[core_reserve::Hour], when: &str) {
    let [h] = hours else {
        panic!("{when}: {} hours", hours.len());
    };
    let (a, r) = (h.amplitude_deg.unwrap(), h.rate_s_per_day.unwrap());
    assert!((a - 270.0).abs() < 2.0, "{when}: {a}°");
    assert!(r.abs() < 1.0, "{when}: {r} s/d");
}

/// A silence noise covers in the running test's first visit drops its round
/// from the hours, `live` without it (#4793).
fn noise_in_the_first_visit(b: &mut Bench, live: &[core_reserve::Hour]) {
    let from_s = b.app.reserve_visits().unwrap()[0].measure_from_s;
    let heard = |app: &mut TimegrapherApp, hidden| {
        let heard = &mut app.bench.test.reserve.as_mut().unwrap().heard;
        heard.hidden = hidden;
        (heard.first_s.unwrap(), heard.last_s.unwrap())
    };
    let noise = core_reserve::Pause {
        from_s: from_s + 1.0,
        to_s: from_s + 11.0,
    };
    let run = heard(&mut b.app, vec![noise]);
    let (hidden, _) = b.app.reserve_hours_reader(run, 0).expect("its beats")();
    heard(&mut b.app, Vec::new());
    let rounds = |hours: &[core_reserve::Hour]| hours[0].mean_of.unwrap().rounds;
    assert_eq!(rounds(&hidden) + 1, rounds(live));
}

/// Heard at 200° and +60 s/d in every turn and Settle, a run through two
/// positions reads their mean while it runs and once it has ended. Its
/// file marks its hours; without the mark, as a file kept before, the
/// take opens with none of them and reads them again from its beats, and
/// the file stays as it was, a mask saved into the take included.
#[test]
fn a_cycled_run_reads_its_positions_mean_running_ended_and_opened() {
    let plan = Plan {
        name: "Two Down".into(),
        steps: vec![Step::cycle(
            RunDownPositions::Chosen(vec!["CH".into(), "6H".into()]),
            plan::Until::Stops,
        )
        .timed(5.0, 15.0)],
    };
    let mut b = bench("rounds", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the cycle began", |a| a.reserve_running());
    const SECS: usize = 125;
    let mut watch = Watch::new(SECS);
    let tx = b.input.clone().unwrap();
    for k in 0..SECS {
        let samples = watch.second(heard_in(&b.app));
        let at = b.clock + std::time::Duration::from_secs(k as u64);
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
        b.app.bench.recording.audio_at = Some(Instant::now());
        b.app.reserve_follow();
        b.app.plan_tick_at(T0 + k as f64);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    let live = hours_now(&mut b);
    let t = b.app.bench.test.reserve.as_ref().unwrap();
    assert!(t.running());
    the_mean(&live, "running");
    assert_eq!(t.settled_hours(), 0, "its hour can gain rounds yet");
    let said = crate::reserve::run_title(t);
    assert!(said.ends_with("Mean of 2 positions"), "{said}");
    noise_in_the_first_visit(&mut b, &live);

    b.app.stop_plan_at(T0 + 200.0);
    b.until_within(T0 + 200.0, "the cycle kept its take", 120, |a| {
        let r = &a.bench.test.plan_run.as_ref().unwrap().run;
        r.steps[0].take.is_some()
    });
    let ended = run_down_results(&b, 0);
    the_mean(&ended.hours, "ended");
    assert_eq!(
        ended.hours_read,
        Some(core_reserve::rounds::HoursRead::WholeRounds)
    );

    // An old take: no mark, and the figure the issue reported.
    let mut old = ended.clone();
    old.hours_read = None;
    old.hours[0].amplitude_deg = Some(279.6);
    let take = b.run().steps[0].take.clone().unwrap();
    let dir = b.watch_dir.join(library::TAKES).join(take);
    let file = dir.join(core_reserve::FILE);
    std::fs::write(&file, old.to_json()).unwrap();
    b.app.open_recording(&dir, false);
    let shown = |a: &TimegrapherApp| {
        let t = a.bench.test.reserve.as_ref().unwrap();
        t.results.as_ref().unwrap().hours.clone()
    };
    assert!(shown(&b.app).is_empty(), "left out until read again");
    let opened = |a: &TimegrapherApp| a.bench.recording.batch.is_none();
    b.until_within(T0 + 300.0, "the take opened", 120, opened);
    let read = b.app.old_hours_reader().expect("its hours to read")();
    b.app.old_hours_read(read.expect("the take's beats"));
    the_mean(&shown(&b.app), "opened");
    assert!(b.app.old_hours_reader().is_none(), "read once");

    // Saving a mask into it, all an opened take can have saved, writes
    // its session file alone.
    let app = &mut b.app;
    assert!(app.bench.session.recorder.is_none() && !app.can_save_analysis());
    app.bench.take.masked = vec![(20.0, 25.0)];
    assert!(app.marks_unsaved());
    app.save_marks();
    assert!(!app.marks_unsaved(), "the mask saved");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old.to_json());
}
