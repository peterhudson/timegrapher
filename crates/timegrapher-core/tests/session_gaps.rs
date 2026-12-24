//! An unlisted loss of beats cuts a saved fit just as it cuts a live fit.
use timegrapher_core::{
    beats::Beat,
    clean::Cuts,
    clock::ClockFit,
    live::{LiveAnalyzer, LiveConfig},
    session,
    stream::BeatLog,
    timing,
};

#[test]
fn live_and_saved_share_the_strict_gap_boundary() {
    let cuts = Cuts::none();
    // Poor beats: the pause rule alone. Between good beats the count is
    // cut sooner, at `clean::COUNT_GAP_S` (#2739; tests/short_dropout.rs).
    for gap in [1.999, 2.0, 2.001] {
        let beats = [0.0, gap].map(|time| Beat {
            index: 0,
            time,
            quality: 0.1,
        });
        let saved = cuts.fit_cuts(&beats);
        let live = cuts.run_cut(&beats, 0.0, 3.0);
        if gap > 2.0 {
            assert_eq!(saved, [live]);
            assert!(live > 0.0 && live < gap);
        } else {
            assert!(saved.is_empty());
            assert_eq!(live, f64::NEG_INFINITY);
        }
    }
    assert!(cuts.fit_cuts(&[]).is_empty());
    for gap in [0.999, 1.0, 1.001] {
        let beats = [0.0, gap].map(|time| Beat {
            index: 0,
            time,
            quality: 1.0,
        });
        let saved = cuts.fit_cuts(&beats);
        let live = cuts.run_cut(&beats, 0.0, 3.0);
        if gap > 1.0 {
            assert_eq!(saved, [live]);
            assert!(live > 0.0 && live < gap);
        } else {
            assert!(saved.is_empty());
            assert_eq!(live, f64::NEG_INFINITY);
        }
    }
}

fn run(start: f64, first: i64, seconds: usize, rate: f64, error_ms: f64) -> Vec<Beat> {
    let period = timing::period_s(0.125, rate);
    (0..seconds * 8)
        .map(|i| {
            let index = first + i as i64;
            Beat {
                index,
                time: start
                    + i as f64 * period
                    + if index % 2 == 0 {
                        error_ms / 2000.0
                    } else {
                        -error_ms / 2000.0
                    },
                quality: 1.0,
            }
        })
        .collect()
}

fn log(beats: Vec<Beat>) -> BeatLog {
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: beats.last().unwrap().time + 0.125,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: vec![],
        sound_answers: Vec::new(),
    }
}

#[test]
fn saved_fit_pools_unlisted_runs_without_fitting_across_the_gap() {
    let first = run(0.0, 0, 30, 8.0, 0.4);
    let second = run(38.09, 240, 45, -12.0, -0.4);
    let a = timing::fit(&first, 28_800).unwrap();
    let b = timing::fit(&second, 28_800).unwrap();
    let n = (a.beats_used + b.beats_used) as f64;
    let expected =
        (a.rate_s_per_day * a.beats_used as f64 + b.rate_s_per_day * b.beats_used as f64) / n;
    let log = log([first, second].concat());
    let reading = session::measure(&log, None, 0.0, log.duration_s);
    assert!(
        (reading.rate_s_per_day.unwrap() - expected).abs() < 1e-6,
        "{reading:?}; expected {expected}"
    );
    assert!(
        (reading.beat_error_ms.unwrap() - 0.4).abs() < 1e-6,
        "{reading:?}"
    );
    assert!(reading
        .caveats
        .contains(&timegrapher_core::measure::Caveat::BeatErrorAsSize));
    let live = LiveAnalyzer::from_log(log.clone(), LiveConfig::default()).reading(120.0);
    let last = session::measure(&log, None, 38.0, log.duration_s);
    assert!((live.rate_s_per_day.unwrap() - last.rate_s_per_day.unwrap()).abs() < 1e-6);
}

#[test]
fn a_short_isolated_tail_does_not_bias_the_saved_rate() {
    let log = log([run(0.0, 0, 30, 8.0, 0.4), run(38.09, 240, 5, -200.0, 0.4)].concat());
    let reading = session::measure(&log, None, 0.0, log.duration_s);
    assert!(
        (reading.rate_s_per_day.unwrap() - 8.0).abs() < 1e-6,
        "{reading:?}"
    );
}

#[test]
fn unlisted_gaps_are_cut_on_the_readings_clock() {
    let log = log([run(0.0, 0, 30, 8.0, 0.4), run(38.09, 240, 30, 8.0, 0.4)].concat());
    let clock = ClockFit::fixed(50.0, log.duration_s);
    let first = session::measure(&log, Some(&clock), 0.0, 30.0);
    let whole = session::measure(&log, Some(&clock), 0.0, log.duration_s);
    assert!(
        (first.rate_s_per_day.unwrap() - whole.rate_s_per_day.unwrap()).abs() < 1e-6,
        "{whole:?}"
    );
    // A mask and a listed pause still use their original boundaries.
    let gaps = [timegrapher_core::breaks::Break {
        audio_s: 38.09,
        gap_s: 60.0,
    }];
    let masked = session::measure_masked(
        &log,
        Some(&clock),
        &gaps,
        &[(12.0, 15.0)],
        0.0,
        log.duration_s,
    );
    assert!((first.rate_s_per_day.unwrap() - masked.rate_s_per_day.unwrap()).abs() < 1e-6);
}

/// A pause before a reading and a mask elsewhere in the take leave its span
/// of beats as it is: the mask was taken off on true time, 100 s late, and
/// the reading said "0 s of beats" (#3550). A mask inside it is taken off
/// once, pause or no pause; so with a step in the clock log at 150 s that
/// no pause explains, which was counted as beats.
#[test]
fn a_mask_elsewhere_takes_nothing_off_a_reading_after_a_pause() {
    use timegrapher_core::measure::Caveat;
    let log = log(run(0.0, 0, 400, 8.0, 0.4));
    let pause = [timegrapher_core::breaks::Break {
        audio_s: 100.0,
        gap_s: 100.0,
    }];
    let pairs: Vec<(f64, f64)> = (0..=40)
        .map(|i| f64::from(i) * 10.0)
        .map(|t| (t, 1.79e9 + t + if t > 150.0 { 100.0 } else { 0.0 }))
        .collect();
    let stepped = ClockFit::new(&pairs).unwrap();
    let span = |clock, breaks: &[_], masked: &[(f64, f64)]| {
        let m = session::measure_masked(&log, clock, breaks, masked, 120.0, 180.0);
        m.caveats.iter().find_map(|c| match c {
            Caveat::ShortSpan { span_s } => Some(span_s.round()),
            _ => None,
        })
    };
    for (clock, breaks) in [(None, &[][..]), (None, &pause), (Some(&stepped), &[])] {
        assert_eq!(span(clock, breaks, &[]), None);
        assert_eq!(span(clock, breaks, &[(200.0, 300.0)]), None);
        assert_eq!(span(clock, breaks, &[(125.0, 175.0)]), Some(10.0));
    }
}
