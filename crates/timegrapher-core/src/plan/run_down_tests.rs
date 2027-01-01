use super::*;
use crate::scenarios::{beat_log, Scenario};

/// Two hours a take, the amplitude falling 50° in each.
const TAKE_S: f64 = 7200.0;

/// Visits of `each_s`, the first `settle_s` of each unread, turning
/// through `positions` from the take's start.
fn visits(positions: &[&str], settle_s: f64, each_s: f64, end_s: f64) -> Vec<Visit> {
    let step = settle_s + each_s;
    (0..(end_s / step) as usize)
        .map(|k| {
            let from_s = k as f64 * step;
            Visit {
                position: positions[k % positions.len()].into(),
                from_s,
                measure_from_s: from_s + settle_s,
                to_s: Some(from_s + step),
                held: Vec::new(),
                left_out: None,
            }
        })
        .collect()
}

/// One step's take of a watch whose rate is `rate(amplitude)` and whose
/// amplitude is `amp(t)` in true seconds from its start, less `under` in
/// the positions named there; recorded on a card `ppm` fast, with that
/// card's clock.
fn take(
    step: usize,
    amp: impl Fn(f64) -> f64 + Send + Sync + Copy + 'static,
    rate: impl Fn(f64) -> f64 + Send + Sync + Copy + 'static,
    ppm: f64,
    visits: Vec<Visit>,
    under: (&'static str, f64),
) -> Take {
    // The amplitude each visit's position has at true time `t`.
    let at = {
        let visits = visits.clone();
        move |t: f64| {
            let low = visits
                .iter()
                .find(|v| v.from_s <= t && t < v.to_s.unwrap_or(f64::INFINITY))
                .is_some_and(|v| v.position == under.0);
            amp(t) - if low { under.1 } else { 0.0 }
        }
    };
    let at2 = at.clone();
    let s = Scenario {
        name: "run-down part",
        summary: "",
        expect: "",
        finds: &[],
        duration_s: TAKE_S,
        rate: Box::new(move |t| rate(at(t))),
        amplitude: Box::new(at2),
        beat_error: Box::new(|_| 0.4),
    };
    let mut log = beat_log(&s, step as u64 + 1);
    // On the card's clock: each true time read `ppm` fast.
    let clock = ClockFit::fixed(ppm, TAKE_S);
    let k = clock.map(TAKE_S) / TAKE_S;
    let audio = |t: f64| t / k;
    for b in &mut log.beats {
        b.time = audio(b.time);
    }
    for w in &mut log.amplitude_windows {
        w.start_s = audio(w.start_s);
        w.end_s = audio(w.end_s);
    }
    log.duration_s = audio(log.duration_s);
    let visits = visits
        .into_iter()
        .map(|v| Visit {
            from_s: audio(v.from_s),
            measure_from_s: audio(v.measure_from_s),
            to_s: v.to_s.map(audio),
            ..v
        })
        .collect();
    Take {
        step,
        log,
        breaks: Vec::new(),
        clock: Some(clock),
        visits,
        wind_h: None,
        hours: Vec::new(),
        mean_over: None,
        first_beat_h: 0.0,
        reserve_s: None,
    }
}

/// The slope a position's curve gives, s/d per degree, and its ±.
fn slope(p: &PositionIsochronism) -> (f64, f64) {
    let c = p.curve.as_ref().expect("a curve");
    (
        c.s_per_day_per_deg.expect("a slope"),
        c.s_per_day_per_deg_se.unwrap_or(0.0),
    )
}

/// Norm 246 (b), acceptance 1: two takes of one watch whose rate is r0 +
/// k (A − 250), on cards +20 and −15 ppm off, joined on their own clocks,
/// give back k within its ±, as one take holding both does.
#[test]
fn two_takes_joined_on_their_own_clocks_give_the_watchs_slope() {
    const K: f64 = 0.05;
    let law = |a: f64| 4.0 + K * (a - 250.0);
    let one = |t: f64| t;
    let du = |end| visits(&["DU"], 60.0, 600.0, end);
    let first = take(
        0,
        move |t| 300.0 - 50.0 * one(t) / TAKE_S,
        law,
        20.0,
        du(TAKE_S),
        ("", 0.0),
    );
    let second = take(
        2,
        |t| 240.0 - 50.0 * t / TAKE_S,
        law,
        -15.0,
        du(TAKE_S),
        ("", 0.0),
    );
    let iso = isochronism(&[first, second], crate::scenarios::BPH);
    assert!(iso.left_out.is_empty());
    let (k, se) = slope(&iso.by_position[0]);
    assert!(
        (k - K).abs() <= 3.0 * se + 0.005,
        "{k} ± {se}, the watch's {K}"
    );

    // One take holding both, on true time.
    let both = take(
        0,
        |t| 300.0 - 100.0 * t / TAKE_S,
        law,
        0.0,
        du(TAKE_S),
        ("", 0.0),
    );
    let (k_one, se_one) = slope(&isochronism(&[both], crate::scenarios::BPH).by_position[0]);
    assert!(
        (k - k_one).abs() <= 3.0 * (se + se_one) + 0.005,
        "joined {k}, one take {k_one}"
    );
}

/// Norm 246 (b), acceptance 2: Crown Left 30° under Dial Up at the same
/// rate reads flat in each position, where one curve over both would
/// read a slope that is only the positions' difference.
#[test]
fn positions_read_apart_keep_an_offset_out_of_the_slope() {
    let flat = |_: f64| 4.0;
    let du_cl = |end| visits(&["DU", "CL"], 60.0, 600.0, end);
    let takes = [
        take(
            0,
            |t| 280.0 - 10.0 * t / TAKE_S,
            flat,
            20.0,
            du_cl(TAKE_S),
            ("CL", 30.0),
        ),
        take(
            2,
            |t| 260.0 - 10.0 * t / TAKE_S,
            flat,
            -15.0,
            du_cl(TAKE_S),
            ("CL", 30.0),
        ),
    ];
    let iso = isochronism(&takes, crate::scenarios::BPH);
    let names: Vec<&str> = iso
        .by_position
        .iter()
        .map(|p| p.position.as_str())
        .collect();
    assert_eq!(names, ["DU", "CL"]);
    for p in &iso.by_position {
        let (k, se) = slope(p);
        assert!(
            k.abs() <= 3.0 * se + 0.01,
            "{} reads {k} ± {se}",
            p.position
        );
        assert!(p.walk.is_none(), "no walk over joined takes");
    }
    // Read as one position, the 30° drop at the same rate would not be
    // flat: the per-position read is what keeps it out.
    let mixed: Vec<Take> = takes
        .into_iter()
        .map(|mut t| {
            for v in &mut t.visits {
                v.position = "DU".into();
            }
            t
        })
        .collect();
    let curve = &isochronism(&mixed, crate::scenarios::BPH).by_position[0].curve;
    let c = curve.as_ref().expect("a mixed curve");
    let span = c.amplitude_to_deg - c.amplitude_from_deg;
    assert!(span.abs() > 30.0, "the mixed curve spans both: {span}");
}

/// Norm 246 (b), acceptance 3: a take read at another beat rate is left
/// out and named.
#[test]
fn a_take_at_another_rate_is_left_out_and_named() {
    let law = |_: f64| 4.0;
    let du = |end| visits(&["DU"], 60.0, 600.0, end);
    let mut other = take(1, |_| 270.0, law, 0.0, du(TAKE_S), ("", 0.0));
    other.log.bph = 21_600;
    let takes = [take(0, |_| 280.0, law, 0.0, du(TAKE_S), ("", 0.0)), other];
    let iso = isochronism(&takes, crate::scenarios::BPH);
    assert_eq!(iso.left_out, [1]);
    assert_eq!(
        left_out_words(&iso.left_out).as_deref(),
        Some("Step 2 is left out of the isochronism: its beat rate differs.")
    );
    assert_eq!(left_out_words(&[]), None);
    assert!(left_out_words(&[1, 3])
        .unwrap()
        .starts_with("Steps 2, 4 are"));
}

/// Norm 246 (a), acceptance 4: each take's hours are placed at its own
/// hours plus its wind, the first beat's offset counted; a take whose
/// wind isn't given is left out; the gap between takes stays a gap.
#[test]
fn hours_are_placed_at_their_hours_since_the_wind() {
    let hour = |h: u32, span_s: f64| Hour {
        hour: h,
        start_s: None,
        mean_of: None,
        span_s,
        rate_s_per_day: Some(4.0),
        amplitude_deg: Some(280.0),
        beat_error_ms: Some(0.4),
        beat_error_source: None,
        rate_se: None,
        amplitude_se: None,
        beat_error_se: None,
        temperature_c: None,
        caveats: Vec::new(),
        read_s: span_s,
        bph: None,
    };
    let with = |step, wind_h, first_beat_h, hours: Vec<Hour>| {
        let mut t = take(step, |_| 280.0, |_| 4.0, 0.0, Vec::new(), ("", 0.0));
        (t.wind_h, t.first_beat_h, t.hours) = (wind_h, first_beat_h, hours);
        t
    };
    let takes = [
        with(3, Some(24.6), 0.01, vec![hour(0, 3600.0), hour(1, 1800.0)]),
        with(1, Some(0.2), 0.0, vec![hour(0, 3600.0), hour(1, 3600.0)]),
        with(5, None, 0.0, vec![hour(0, 3600.0)]),
    ];
    let placed = placed_hours(&takes);
    let at: Vec<(usize, f64, f64)> = placed.iter().map(|p| (p.step, p.from_h, p.to_h)).collect();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert_eq!(at.len(), 4, "the take with no wind left out: {at:?}");
    assert!(at.iter().map(|a| a.0).eq([1, 1, 3, 3]), "in time order");
    assert!(near(at[0].1, 0.2) && near(at[1].2, 2.2));
    assert!(near(at[2].1, 24.61) && near(at[3].2, 26.11));
    assert!(at[2].1 > at[1].2, "the gap stays a gap");
    let label = |p: &Placed| p.label(PositionNames::HourDown);
    assert_eq!(label(&placed[1]), "1.2–2.2 h");
    // The steps differ: each hour says its own, the caption nothing.
    let of = |over: [Option<usize>; 3], codes: [&str; 3]| {
        let mut takes = [0, 1, 2].map(|i| with(i, Some(i as f64), 0.0, vec![hour(0, 3600.0)]));
        for ((t, k), code) in takes.iter_mut().zip(over).zip(codes) {
            (t.mean_over, t.visits) = (k, visits(&[code], 0.0, 1.0, 1.0));
        }
        let said: Vec<String> = placed_hours(&takes).iter().map(label).collect();
        (hours_caption("Run", &takes), said.join(", "))
    };
    let own = "0.0–1.0 h · DU, 1.0–2.0 h · 6 positions, 2.0–3.0 h · 3 Down";
    let mixed = of([None, Some(6), None], ["DU", "DU", "CD"]);
    assert_eq!(mixed, ("Run".into(), own.into()));
    let plain = "0.0–1.0 h, 1.0–2.0 h, 2.0–3.0 h";
    let six = of([Some(6); 3], ["DU", "DD", "CD"]);
    assert_eq!(six, ("Run · Mean of 6 positions".into(), plain.into()));
    assert_eq!(of([None; 3], ["DU"; 3]), ("Run".into(), plain.into()));
}

/// A Cycle is placed from its results' own time from the wind, not the
/// session file's tenth of an hour: Shane 11's two short Cycles, 198 s
/// and 383 s after it, both 0.1 h there (#3747).
#[test]
fn a_cycle_is_placed_from_the_exact_time_from_the_wind() {
    let near = |a: Option<f64>, s: f64| assert!((a.unwrap() * 3600.0 - s).abs() < 1e-6, "{a:?}");
    near(start_wind_h(Some(0.1), 198.2, 9.0 / 3600.0), 189.2);
    near(start_wind_h(Some(0.1), 383.4, 0.0), 383.4);
    // A test begun at full wind, or saved before it was kept.
    assert_eq!(start_wind_h(Some(0.1), 0.0, 0.01), Some(0.1));
    assert_eq!(start_wind_h(None, 198.2, 0.0), None);
}

/// The caption gives the plan, the takes and the time from the wind
/// (Hugh 199): a Cycle's power reserve of 41 h 12 min 30 s, never
/// rounded to a tenth before it is worded (Norm 250 on #3295, (b)).
#[test]
fn the_caption_says_the_run_is_joined() {
    let run = walk_run();
    let reserve = 41.0 * 3600.0 + 12.0 * 60.0 + 30.0;
    assert_eq!(
        caption("Morning Check", 6, run_s(&run, 1, Some(reserve))),
        "Run-down of Morning Check: 6 takes, 41 h 12 min from the wind"
    );
    assert_eq!(caption("One", 1, None), "Run-down of One: 1 take");
    assert_eq!(
        reading("Morning Check"),
        "Reading the run-down of Morning Check\u{2026}"
    );
}

/// A Cycle's take whose results file is there but can't be read is an
/// error, as opening the take says it, never read as a Positions Test;
/// only a missing file is none (Felix 66 on #3295).
#[test]
fn a_take_with_unreadable_results_is_an_error() {
    let dir = std::env::temp_dir().join(format!("otg-run-down-broken-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let m = toml::to_string(&crate::session::Manifest {
        recordings: vec![crate::session::RecordingEntry {
            file: ".".into(),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    std::fs::write(dir.join(crate::take::MANIFEST), m).unwrap();
    assert_eq!(power_reserve::read_in(&dir), Ok(None));
    std::fs::write(dir.join(power_reserve::FILE), "{ not json").unwrap();
    let e = open(1, &dir).err().expect("an error");
    assert!(
        e.starts_with("This take's Power Reserve results can't be read: "),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run ended by Stop Plan in its Cycle counts to that Cycle's own power
/// reserve, from the wind (Norm 250 on #3295, (a)); one cut without
/// results counts in whole seconds to its step's end, never "0 s" ((c),
/// Walter 256's run).
#[test]
fn the_caption_counts_true_seconds_from_the_wind() {
    let mut run = walk_run();
    run.steps[0].began = Some("2026-12-18T13:43:21Z".into());
    run.steps[0].ended = Some("2026-12-18T13:46:04Z".into());
    run.steps[1].began = Some("2026-12-18T13:46:04Z".into());
    run.stopped = Some("2026-12-18T13:49:40Z".into());
    // (a) Its Cycle's results: 163 s from the wind to its first beat, and
    // 215 s run.
    let cycled = run_s(&run, 1, Some(power_reserve::reserve_s(163.0, 215.0)));
    assert_eq!(
        caption("Run Walk", 2, cycled),
        "Run-down of Run Walk: 2 takes, 6 min 18 s from the wind"
    );
    // (c) No results: the Cycle's own end, else the Stop Plan.
    let stopped = caption("Run Walk", 2, run_s(&run, 1, None));
    assert_eq!(
        stopped,
        "Run-down of Run Walk: 2 takes, 6 min 19 s from the wind"
    );
    run.stopped = None;
    run.steps[1].ended = Some("2026-12-18T13:49:40Z".into());
    assert_eq!(
        caption("Run Walk", 1, run_s(&run, 1, None)),
        "Run-down of Run Walk: 1 take, 6 min 19 s from the wind"
    );
}

/// Walter 256's run: a Positions Test at full wind, then a Cycle until it
/// stops, wound at 13:43:21.
fn walk_run() -> Run {
    let plan = Plan {
        name: "Run Walk".into(),
        steps: vec![
            Step::positions_test(super::super::Wind::FullWind),
            Step::cycle(
                super::super::RunDownPositions::CycleSix,
                super::super::Until::Stops,
            ),
        ],
    };
    Run::new(
        "6c3ab5aa1dce68e1".into(),
        "w",
        &plan,
        "2026-12-18T13:43:21Z",
        None,
    )
    .unwrap()
}

/// A stretch the E-STOP held a Cycle's visit is read as nothing (Norm 250
/// on #3295): a visit held while its amplitude read 50° low and its rate
/// off gives the same curve as the visit read in two pieces around it.
#[test]
fn a_stretch_the_e_stop_held_is_left_out_of_the_curve() {
    let amp = |t: f64| {
        let base = 280.0 - 40.0 * t / TAKE_S;
        if (1500.0..1700.0).contains(&t) {
            base - 50.0
        } else {
            base
        }
    };
    // Off the watch's law only where held: what the stand's stop did.
    let rate = |a: f64| 4.0 + 0.05 * (a - 250.0) + if a < 235.0 { 30.0 } else { 0.0 };
    let du = visits(&["DU"], 60.0, 600.0, TAKE_S);
    let mut held = du.clone();
    // The third visit, 1320 s to 1980 s, read from 1380 s.
    held[2].held = vec![(1500.0, 1700.0)];
    let mut apart = du.clone();
    let third = apart.remove(2);
    apart.insert(
        2,
        Visit {
            measure_from_s: 1700.0,
            from_s: 1700.0,
            ..third.clone()
        },
    );
    apart.insert(
        2,
        Visit {
            to_s: Some(1500.0),
            ..third
        },
    );
    // The curve in full, as its debug print gives every figure.
    let read = |v: Vec<Visit>| {
        let t = take(0, amp, rate, 0.0, v, ("", 0.0));
        let c = isochronism(&[t], crate::scenarios::BPH).by_position[0]
            .curve
            .clone()
            .expect("a curve");
        format!("{c:?}")
    };
    let (with_held, in_pieces) = (read(held.clone()), read(apart));
    assert_eq!(with_held, in_pieces);
    // Read whole, the held stretch would bend it.
    held[2].held.clear();
    assert_ne!(read(held), in_pieces);
}

/// A plan of a Positions Test, a Cycle in Dial Up, a Positions Test, a
/// Cycle in Crown Left, a Dynamic Poise and the Cycle `last`, run, each
/// step's take named for its number.
fn mixed_run(last: RunDownPositions) -> Run {
    let one = |p: &str| {
        Step::cycle(
            RunDownPositions::One(p.into()),
            super::super::Until::ForH { h: 1.0 },
        )
    };
    let test = || Step::positions_test(super::super::Wind::FullWind);
    let plan = Plan {
        name: "Mixed".into(),
        steps: vec![
            test(),
            one("DU"),
            test(),
            one("CL"),
            Step::dynamic_poise(),
            Step::cycle(last, super::super::Until::Stops),
        ],
    };
    let mut run = Run::new(
        "6c3ab5aa1dce68e1".into(),
        "w",
        &plan,
        "2026-12-18T13:43:21Z",
        None,
    )
    .unwrap();
    for (i, s) in run.steps.iter_mut().enumerate() {
        s.take = Some(format!("take {}", i + 1));
    }
    run
}

/// The run-down reads the Cycles only, never a Positions Test's take or a
/// Dynamic Poise's (#3437); one Cycle's take opens no run-down and two do
/// (Hugh 199's rule).
#[test]
fn the_run_down_reads_the_cycles_only() {
    let mut run = mixed_run(RunDownPositions::CycleSix);
    let steps = |run: &Run| -> Vec<usize> {
        let read = read_steps(&run.plan, run);
        assert!(read.iter().all(|(i, t)| *t == format!("take {}", i + 1)));
        read.into_iter().map(|(i, _)| i).collect()
    };
    assert_eq!(steps(&run), [1, 3, 5]);
    assert!(offered(&run.plan, &run));
    run.steps[3].take = None;
    assert_eq!(steps(&run), [1, 5]);
    assert!(offered(&run.plan, &run), "two Cycles");
    run.steps[1].take = None;
    assert_eq!(steps(&run), [5]);
    assert!(
        !offered(&run.plan, &run),
        "one Cycle, beside two Positions Tests and a Dynamic Poise"
    );
}

/// What counts as a Cycle through several positions, read only with its
/// results (Vernon 411 on #3496).
#[test]
fn a_cycle_turns_through_two_positions_or_more() {
    let turned = |p: RunDownPositions| turns(&mixed_run(p).plan, 5);
    let chosen =
        |codes: &[&str]| RunDownPositions::Chosen(codes.iter().map(|c| c.to_string()).collect());
    assert!(!turned(RunDownPositions::Current));
    assert!(!turned(RunDownPositions::One("DU".into())));
    assert!(!turned(chosen(&["DU"])));
    assert!(turned(chosen(&["DU", "CL"])));
    assert!(turned(RunDownPositions::CycleSix));
    assert!(turned(RunDownPositions::CycleList));
}

/// A Cycle whose take is no longer in the watch's folder is left out and
/// named, as is one through several positions cut before its results were
/// written, whose session file names only the first; the rest are read,
/// and the caption counts them alone. Neither a Positions Test's take nor
/// a Dynamic Poise's is looked for (#3437).
#[test]
fn a_cycle_that_cant_be_read_is_named_and_the_rest_are_read() {
    let watch = std::env::temp_dir().join(format!("otg-run-down-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&watch);
    let cfg = crate::synth::SynthConfig {
        bph: 28_800,
        duration_s: 10.0,
        ..Default::default()
    };
    let audio = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0);
    let keep = |step: usize, position: &str| {
        let dir = watch
            .join(crate::library::TAKES)
            .join(format!("take {step}"));
        std::fs::create_dir_all(&dir).unwrap();
        crate::audio::write_wav(&dir.join("a.wav"), &audio).unwrap();
        let toml = format!(
            "bph = 28800\nplan_run = {{ run = '6c3ab5aa1dce68e1', step = {step} }}\n\n\
             [[recording]]\nfile = 'a.wav'\nposition = '{position}'\n"
        );
        std::fs::write(dir.join(take::MANIFEST), toml).unwrap();
    };
    keep(2, "DU");
    keep(4, "CL");
    let names =
        |r: &RunDown| -> Vec<String> { r.by_position.iter().map(|p| p.position.clone()).collect() };
    // The last Cycle's take gone. The one before it, with no results, ended
    // 3 h after the wind; the Dynamic Poise after it, not read, at 5 h.
    let mut run = mixed_run(RunDownPositions::CycleSix);
    run.steps[3].ended = Some("2026-12-18T16:43:21Z".into());
    run.steps[4].began = Some("2026-12-18T16:43:21Z".into());
    run.steps[4].ended = Some("2026-12-18T18:43:21Z".into());
    let r = read(&watch, &run.plan, &run).unwrap();
    assert_eq!(
        r.unread,
        ["Step 6 is left out: its take is no longer here."]
    );
    assert_eq!(
        r.caption,
        "Run-down of Mixed: 2 takes, 3 h 00 min from the wind"
    );
    assert_eq!(names(&r), ["DU", "CL"]);
    // There, but cut short: its beats never count as Dial Up's.
    keep(6, "DU");
    let r = read(&watch, &run.plan, &run).unwrap();
    assert_eq!(
        r.unread,
        ["Step 6 is left out: it was cut short before its positions were kept."]
    );
    assert!(
        r.caption.starts_with("Run-down of Mixed: 2 takes"),
        "{}",
        r.caption
    );
    // In one position, the session file's is its own: read.
    let run = mixed_run(RunDownPositions::One("DU".into()));
    let r = read(&watch, &run.plan, &run).unwrap();
    assert!(r.unread.is_empty(), "{:?}", r.unread);
    assert!(
        r.caption.starts_with("Run-down of Mixed: 3 takes"),
        "{}",
        r.caption
    );
    // Through several, read once its results are there.
    let results = serde_json::json!({
        "schema": power_reserve::SCHEMA, "started_utc": "2026-12-18T19:00:00Z",
        "position": "DU CL", "sound_kept": true, "ending": "stopped",
        "first_beat_s": 0.1, "last_beat_s": 9.0, "run_s": 8.9, "wind_s": 198.2,
        "cycle": {
            "positions": ["DU", "CL"], "settle_s": 1.0, "each_s": 4.0,
            "visits": visits(&["DU", "CL"], 1.0, 4.0, 10.0),
            "pause_positions": [], "stopped_in": "CL",
        },
    });
    let last = watch.join(crate::library::TAKES).join("take 6");
    std::fs::write(last.join(power_reserve::FILE), results.to_string()).unwrap();
    let run = mixed_run(RunDownPositions::CycleSix);
    let r = read(&watch, &run.plan, &run).unwrap();
    assert!(
        r.caption.starts_with("Run-down of Mixed: 3 takes"),
        "{} {:?}",
        r.caption,
        r.unread
    );
    // Its place in the run is by its results' exact time from the wind,
    // where the session file has one (#3747).
    let wind_h = || open(6, &last).unwrap().wind_h;
    assert_eq!(wind_h(), None);
    crate::full_wind::set_take_wind_h(&last, Some(0.1)).unwrap();
    assert!((wind_h().unwrap() * 3600.0 - 198.1).abs() < 1e-6);
    // All gone: opened, saying so, with no time from the wind.
    std::fs::remove_dir_all(&watch).unwrap();
    let r = read(&watch, &run.plan, &run).unwrap();
    assert_eq!(
        r.unread,
        ["Steps 2, 4, 6 are left out: their takes are no longer here."]
    );
    assert_eq!(r.caption, "Run-down of Mixed: 0 takes");
}

/// A take is read as a step only where its session file names this run and
/// this step (#3932): another run's take of the step's folder name, this
/// run's take of another step and a take naming no run are each left out
/// and said so, never read; the step's own take, moved away and back, is
/// read again, kept as its analysis alone too (#3875).
#[test]
fn a_take_of_the_steps_name_is_read_only_where_it_names_the_step() {
    let watch = std::env::temp_dir().join(format!("otg-run-down-own-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&watch);
    let takes = watch.join(crate::library::TAKES);
    let cfg = crate::synth::SynthConfig {
        bph: 28_800,
        duration_s: 10.0,
        ..Default::default()
    };
    let audio = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0);
    let keep = |dir: &Path, position: &str, link: Option<(&str, u32)>| {
        std::fs::create_dir_all(dir).unwrap();
        crate::audio::write_wav(&dir.join("a.wav"), &audio).unwrap();
        let link = link.map_or(String::new(), |(run, step)| {
            format!("plan_run = {{ run = '{run}', step = {step} }}\n")
        });
        let toml =
            format!("bph = 28800\n{link}\n[[recording]]\nfile = '.'\nposition = '{position}'\n");
        std::fs::write(dir.join(take::MANIFEST), toml).unwrap();
    };
    let run = mixed_run(RunDownPositions::One("DU".into()));
    let own = run.id().to_string();
    for (step, position) in [(2, "DU"), (4, "CL"), (6, "DU")] {
        let dir = takes.join(format!("take {step}"));
        keep(&dir, position, Some((&own, step)));
    }
    // What is left out, the takes counted, and whether Crown Left, only
    // step 4's, was read.
    let said = || {
        let r = read(&watch, &run.plan, &run).unwrap();
        let cl = r.by_position.iter().any(|p| p.position == "CL");
        let n = r.caption.trim_start_matches("Run-down of Mixed: ");
        (r.unread, n[..1].to_string(), cl)
    };
    let whole = (Vec::new(), "3".to_string(), true);
    assert_eq!(said(), whole);

    let four = takes.join("take 4");
    let away = watch.join("away");
    std::fs::rename(&four, &away).unwrap();
    let out = |why: &str| (vec![format!("Step 4 is {why}")], "2".to_string(), false);
    assert_eq!(said(), out("left out: its take is no longer here."));
    let others = [
        ("another run's", Some(("0f0f0f0f0f0f0f0f", 4))),
        ("another step's", Some((own.as_str(), 2))),
        ("no run's", None),
    ];
    for (whose, link) in others {
        keep(&four, "CL", link);
        assert_eq!(
            said(),
            out("left out: the take filed under its name wasn't made by this step."),
            "{whose}"
        );
        std::fs::remove_dir_all(&four).unwrap();
    }
    std::fs::rename(&away, &four).unwrap();
    assert_eq!(said(), whole);

    let plan = crate::analysis_take::plan_keep(&four, &Default::default()).unwrap();
    let kept = crate::analysis_take::write_kept(&four, &plan, serde_json::Value::Null, |_| {});
    std::fs::remove_dir_all(&four).unwrap();
    std::fs::rename(kept.unwrap(), &four).unwrap();
    assert_eq!(said(), whole, "kept as its analysis alone");
    let _ = std::fs::remove_dir_all(&watch);
}

/// The run is read at its last Cycle's rate, the take that ran down
/// (Vernon 363 on #3295, (c)).
#[test]
fn the_run_is_read_at_its_last_cycles_rate() {
    let hour: Hour = serde_json::from_str(
        r#"{"hour":0,"span_s":3600.0,"rate_s_per_day":null,"amplitude_deg":null,"beat_error_ms":null,"read_s":3600.0}"#,
    )
    .unwrap();
    let du = |end| visits(&["DU"], 60.0, 600.0, end);
    let cycle = |step, bph| {
        let mut t = take(step, |_| 270.0, |_| 4.0, 0.0, du(600.0), ("", 0.0));
        t.log.bph = bph;
        t.hours = vec![hour.clone()];
        t
    };
    let test = {
        let mut t = take(0, |_| 270.0, |_| 4.0, 0.0, du(600.0), ("", 0.0));
        t.log.bph = 36_000;
        t
    };
    let takes = [test, cycle(1, 28_800), cycle(2, 21_600)];
    assert_eq!(run_bph(&takes), Some(21_600));
    // With no Cycle, its first take's.
    assert_eq!(run_bph(&takes[..1]), Some(36_000));
}
