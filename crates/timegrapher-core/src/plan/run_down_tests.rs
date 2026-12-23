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
        span_s,
        rate_s_per_day: Some(4.0),
        amplitude_deg: Some(280.0),
        beat_error_ms: Some(0.4),
        beat_error_source: None,
        rate_se: None,
        amplitude_se: None,
        beat_error_se: None,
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
    assert_eq!(placed[1].label(), "1.2–2.2 h");
}

/// The caption gives the plan, the takes and the time from the wind
/// (Hugh 199): a Cycle's power reserve of 41 h 12 min 30 s, never
/// rounded to a tenth before it is worded (Norm 250 on #3295, (b)).
#[test]
fn the_caption_says_the_run_is_joined() {
    let run = walk_run();
    let reserve = 41.0 * 3600.0 + 12.0 * 60.0 + 30.0;
    assert_eq!(
        caption("Morning Check", 6, run_s(&run, Some(reserve))),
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
/// reserve, from the wind (Norm 250 on #3295, (a)); a run whose last take
/// is a Positions Test counts in whole seconds to its end, never "0 s"
/// ((c), Walter 256's run).
#[test]
fn the_caption_counts_true_seconds_from_the_wind() {
    let mut run = walk_run();
    run.steps[0].began = Some("2026-12-18T13:43:21Z".into());
    run.steps[0].ended = Some("2026-12-18T13:46:04Z".into());
    run.steps[1].began = Some("2026-12-18T13:46:04Z".into());
    run.stopped = Some("2026-12-18T13:49:40Z".into());
    // (a) Its Cycle's results: 163 s from the wind to its first beat, and
    // 215 s run.
    let cycled = run_s(&run, Some(power_reserve::reserve_s(163.0, 215.0)));
    assert_eq!(
        caption("Run Walk", 2, cycled),
        "Run-down of Run Walk: 2 takes, 6 min 18 s from the wind"
    );
    // (c) No Cycle results: the last step's end, else the Stop Plan.
    let stopped = caption("Run Walk", 2, run_s(&run, None));
    assert_eq!(
        stopped,
        "Run-down of Run Walk: 2 takes, 6 min 19 s from the wind"
    );
    run.steps.truncate(1);
    run.stopped = None;
    run.steps[0].ended = Some("2026-12-18T13:49:40Z".into());
    assert_eq!(
        caption("Run Walk", 1, run_s(&run, None)),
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

/// A run of a Positions Test, a Dynamic Poise and a Cycle, each with a
/// take: the run-down reads the test and the Cycle, never the poise's
/// stops (Vernon 363 on #3295, (a)); one take read offers no button and
/// two do ((b), Hugh 199's rule).
#[test]
fn the_run_down_reads_every_take_but_a_dynamic_poises() {
    let plan = Plan {
        name: "Three".into(),
        steps: vec![
            Step::positions_test(super::super::Wind::FullWind),
            Step::dynamic_poise(),
            Step::cycle(
                super::super::RunDownPositions::CycleSix,
                super::super::Until::Stops,
            ),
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
    assert!(!offered(&plan, &run), "no take yet");
    run.steps[1].take = Some("poise".into());
    run.steps[2].take = Some("cycle".into());
    assert_eq!(read_steps(&plan, &run), [(2, "cycle".to_string())]);
    assert!(
        !offered(&plan, &run),
        "a Cycle and a Dynamic Poise: one take read"
    );
    run.steps[0].take = Some("test".into());
    assert_eq!(
        read_steps(&plan, &run),
        [(0, "test".to_string()), (2, "cycle".to_string())]
    );
    assert!(offered(&plan, &run), "two takes read");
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
