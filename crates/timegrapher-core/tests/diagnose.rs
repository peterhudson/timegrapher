//! The microphone checks on synthetic recordings with known conditions.

use timegrapher_core::audio::Audio;
use timegrapher_core::diagnose::{self, check, DiagnoseConfig, IssueCode};
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::{analysis, measure};

/// A clean watch over 12 s: past the 10 s a reading needs, under which
/// there is no verdict and no figures (#2333).
fn watch(snr_db: f64) -> Audio {
    let cfg = SynthConfig {
        duration_s: 12.0,
        snr_db,
        ..Default::default()
    };
    generate(&cfg, |_| 270.0, |_| 0.0)
}

fn scaled(mut a: Audio, gain: f32) -> Audio {
    for v in a.samples.iter_mut() {
        *v = (*v * gain).clamp(-1.0, 1.0);
    }
    a
}

fn codes(a: &Audio) -> Vec<IssueCode> {
    let c = check(a, &DiagnoseConfig::default());
    println!("{c:#?}");
    c.issues.iter().map(|i| i.code).collect()
}

#[test]
fn a_clean_signal_has_no_conditions() {
    let a = watch(40.0);
    let c = check(&a, &DiagnoseConfig::default());
    assert!(c.issues.is_empty(), "{:?}", c.issues);
    assert_eq!(c.bph, 28800);
    assert!(c.beats_found as f64 > 0.9 * c.beats_expected as f64);
    assert!(c.tick_to_noise_db.unwrap() > 25.0);
    assert!(c.gap_rise_db.unwrap().abs() < 1.5);
    assert!((c.rate_s_per_day.unwrap() - 5.0).abs() < 1.0);
}

#[test]
fn clipping_is_found_and_turned_down() {
    let a = scaled(watch(40.0), 6.0);
    let c = check(&a, &DiagnoseConfig::default());
    assert!(c.has(IssueCode::Clipping), "{:?}", c.issues);
    assert!(c.suggested_gain_change_db.unwrap() < 0.0);
}

#[test]
fn analogue_clipping_below_full_scale_is_found() {
    // Clipped at 0.7 before the converter: flat tops below full scale.
    let mut a = scaled(watch(40.0), 6.0);
    for v in a.samples.iter_mut() {
        *v = v.clamp(-0.7, 0.7);
    }
    assert!(codes(&a).contains(&IssueCode::Clipping));
}

#[test]
fn peaks_within_a_few_db_of_full_scale_are_hot() {
    // The live run on the C-Media at full gain: peak about -3 dBFS.
    let a = watch(40.0);
    let peak = a.samples.iter().fold(0f32, |m, v| m.max(v.abs()));
    let a = scaled(a, 0.7 / peak);
    let c = check(&a, &DiagnoseConfig::default());
    assert!(c.has(IssueCode::Hot), "{:?}", c.issues);
    assert!(!c.has(IssueCode::Clipping));
    let change = c.suggested_gain_change_db.unwrap();
    assert!((-8.0..=-6.0).contains(&change), "{change}");
}

#[test]
fn quiet_signal_asks_for_more_gain() {
    let a = scaled(watch(40.0), 0.01);
    let c = check(&a, &DiagnoseConfig::default());
    assert!(c.has(IssueCode::TooQuiet), "{:?}", c.issues);
    assert!(c.suggested_gain_change_db.unwrap() > 20.0);
}

#[test]
fn silence_and_noise_only() {
    let silent = Audio {
        samples: vec![0.0; 48000 * 3],
        sample_rate: 48000,
    };
    assert!(codes(&silent).contains(&IssueCode::Silent));
    // Over the 10 s a verdict needs: under it there is none either way,
    // so no NoTicks condition (#2333).
    let mut rng = timegrapher_core::synth::Rng::new(3);
    let noise = Audio {
        samples: (0..48000 * 12)
            .map(|_| (0.05 * rng.normal()) as f32)
            .collect(),
        sample_rate: 48000,
    };
    assert!(codes(&noise).contains(&IssueCode::NoTicks));
}

/// The signal above noise is reported as a figure, and under 3× the
/// condition is named.
#[test]
fn signal_above_noise_is_a_figure() {
    let cfg = DiagnoseConfig::default();
    // The same figures the bands were drawn at: 3 to 5× at 16 dB, 5 to
    // 10× at 21 dB, 10× and above at 40 dB.
    for (snr, lo, hi) in [
        (16.0, 3.0, 5.0),
        (21.0, 5.0, 10.0),
        (40.0, 10.0, f64::INFINITY),
    ] {
        let c = check(&watch(snr), &cfg);
        let x = c.signal_x.unwrap();
        assert!((lo..hi).contains(&x), "{snr} dB: {x}");
        assert!(!c.has(IssueCode::NoTicks), "{snr}: {:?}", c.issues);
    }
    let none = check(&watch(11.0), &cfg);
    assert!(none.has(IssueCode::NoTicks), "{:?}", none.signal_x);
}

/// An empty stand is named by `analyze`'s verdict, not by the signal
/// figure: a real one reads past 3× (the corpus take `silence_empty_stand`,
/// 2.5 to 3.1× in 10 s checks, peaks 30 dB over its RMS), so under-3×
/// alone would miss it. Clicks at random times over a quiet hiss read past
/// 3× here too, and the check still says no regular beat was found, never
/// that ticks are there but faint (#2595).
#[test]
fn a_clicky_empty_stand_reads_over_3x_and_is_no_regular_beat() {
    let cfg = DiagnoseConfig::default();
    for seed in [3, 7, 11] {
        let mut rng = timegrapher_core::synth::Rng::new(seed);
        let fs = 48000.0;
        let n = 48000 * 12;
        let mut s: Vec<f64> = (0..n).map(|_| 0.005 * rng.normal()).collect();
        // 20 clicks a second at random times, each a 3 ms decaying burst.
        for _ in 0..240 {
            let at = (rng.next_f64() * (n - 2000) as f64) as usize;
            let level = 0.02 * (0.5 + rng.next_f64());
            for (j, v) in s[at..at + 1500].iter_mut().enumerate() {
                *v += level * (-(j as f64) / fs / 0.003).exp() * rng.normal();
            }
        }
        let a = Audio {
            samples: s.iter().map(|&v| v as f32).collect(),
            sample_rate: 48000,
        };
        let c = check(&a, &cfg);
        let x = c.signal_x.unwrap();
        assert!(x >= diagnose::NO_TICKS_SIGNAL_X, "seed {seed}: {x}");
        assert!(!c.watch_heard, "seed {seed}");
        let no_ticks: Vec<_> = c
            .issues
            .iter()
            .filter(|i| i.code == IssueCode::NoTicks)
            .collect();
        assert_eq!(no_ticks.len(), 1, "seed {seed}: {:?}", c.issues);
        assert!(
            no_ticks[0].title.starts_with("No regular beat found"),
            "seed {seed}: {}",
            no_ticks[0].title
        );
    }
}

#[test]
fn automatic_gain_is_suspected() {
    // Automatic gain: after each tick the gain drops and recovers
    // through the gap, so the background swells before the next tick.
    let mut a = watch(30.0);
    let fs = a.sample_rate as f64;
    let beat = 0.125;
    for (i, v) in a.samples.iter_mut().enumerate() {
        let t = i as f64 / fs;
        let phase = ((t - 0.05) / beat).rem_euclid(1.0);
        let g = 0.2 + 0.8 * phase;
        *v *= g as f32;
    }
    assert!(codes(&a).contains(&IssueCode::AgcSuspected));
}

/// The check counts and times the beats every reading does, by core's one
/// good-beat rule ([`timegrapher_core::beats::Beat::is_good`]), not a cut
/// of its own (#506).
#[test]
fn the_check_keeps_the_beats_every_reading_keeps() {
    use timegrapher_core::{beats, dsp};
    // Noisy enough that some beats sit between the 0.4 cut and a 0.5 one.
    let a = generate(
        &SynthConfig {
            duration_s: 30.0,
            snr_db: 3.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    let cfg = DiagnoseConfig::default();
    let c = check(&a, &cfg);
    let fs = a.sample_rate as f64;
    let env = dsp::envelope(&a.samples, fs, &cfg.analysis.envelope);
    let (found, _) = beats::detect(&env, fs, c.bph);
    let between = found
        .iter()
        .filter(|b| b.is_good() && b.quality < 0.5)
        .count();
    assert!(
        between > 0,
        "no beat between the two cuts to tell them apart"
    );
    assert_eq!(c.beats_found, found.iter().filter(|b| b.is_good()).count());
}

/// A watch whose beats are found, half or more of them, but whose ticks
/// barely stand over the noise is named `no_ticks` for its faint signal,
/// the test that fired, and the title says so, not its timing scatter
/// (#772). At 10 dB `analyze` still hears the watch, so faint is the only
/// test that fires; at 0 dB it hears none and names that instead (#2091).
#[test]
fn a_faint_watch_is_named_for_its_signal_not_its_timing() {
    let a = generate(
        &SynthConfig {
            duration_s: 30.0,
            snr_db: 10.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    let c = check(&a, &DiagnoseConfig::default());
    let x = c.signal_x.expect("a signal figure");
    assert!(x < 3.0, "signal {x}");
    assert!(c.watch_heard, "{c:?}");
    assert!(c.beats_found * 2 >= c.beats_expected, "{c:?}");
    let i = c
        .issues
        .iter()
        .find(|i| i.code == IssueCode::NoTicks)
        .expect("no_ticks");
    assert_eq!(
        i.title,
        format!("Ticks too faint over the noise (signal {x:.1}×, under 3×)")
    );
    assert!(
        i.evidence.ends_with(&format!("signal {x:.1}×")),
        "{}",
        i.evidence
    );
}

/// A watch timed over the start of the take and then nearly lost, so under
/// half the beats expected are found, is no regular beat as `analyze`
/// finds it, in its words, whether its signal stands over the noise or is
/// faint too, and no readings are given: the doctor has no beat-count test
/// of its own (Norm on #2091; #772 named the count before).
#[test]
fn a_watch_with_few_beats_is_named_for_them_faint_or_not() {
    for (keep_s, faint) in [(10.0, false), (4.0, true)] {
        let mut a = generate(
            &SynthConfig {
                duration_s: 30.0,
                snr_db: 0.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let k = (keep_s * f64::from(a.sample_rate)) as usize;
        for v in a.samples[k..].iter_mut() {
            *v *= 0.02;
        }
        let c = check(&a, &DiagnoseConfig::default());
        assert!(c.beats_found > 0, "{keep_s} s: {c:?}");
        assert!(c.beats_found * 2 < c.beats_expected, "{keep_s} s: {c:?}");
        let x = c.signal_x.expect("a signal figure");
        assert_eq!(x < 3.0, faint, "{keep_s} s: signal {x}");
        let s = analysis::analyze(&a, &analysis::AnalysisConfig::default()).summary;
        assert!(!s.watch_heard, "{keep_s} s");
        let reason = measure::no_watch_reason_in(&s.caveats).unwrap_or_default();
        let i = c
            .issues
            .iter()
            .find(|i| i.code == IssueCode::NoTicks)
            .expect("no_ticks");
        assert_eq!(
            i.title,
            measure::no_watch_text(reason, s.jitter_us, s.bph_set),
            "{keep_s} s"
        );
        assert_eq!(
            (c.rate_s_per_day, c.beat_error_ms),
            (None, None),
            "{keep_s} s"
        );
    }
}

/// A watch heard for 12 s of a 30 s take, the rest exact zeros: the
/// signal figure is the 12 s of watch's own, within 5%, read over its
/// sound (#2816), not one over a vanishing floor (it read 3e305, #784),
/// and the evidence says so.
#[test]
fn digital_silence_gives_no_signal_figure() {
    let mut a = generate(
        &SynthConfig {
            duration_s: 30.0,
            snr_db: 30.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    let k = (12.0 * f64::from(a.sample_rate)) as usize;
    for v in a.samples[k..].iter_mut() {
        *v = 0.0;
    }
    let c = check(&a, &DiagnoseConfig::default());
    let mut own = a.clone();
    own.samples.truncate(k);
    let own_x = check(&own, &DiagnoseConfig::default())
        .signal_x
        .expect("the watch's own figure");
    let x = c.signal_x.expect("a figure");
    assert!((x / own_x - 1.0).abs() <= 0.05, "{x} vs {own_x}: {c:?}");
    // The 12 s of watch are heard, as `analyze` hears them (#2091): at
    // their own figure the ticks are not called faint (#784), so no
    // `no_ticks`, and the watch's readings are given.
    assert!(c.watch_heard, "{c:?}");
    assert!(!c.has(IssueCode::NoTicks), "{:?}", c.issues);
    assert!(
        c.rate_s_per_day.is_some() && c.beat_error_ms.is_some(),
        "{c:?}"
    );
}

/// Exact zeros, then 12 s of a watch at 30 dB: the signal figure is the
/// watch's own, within 5%, and its ticks are not called faint. The beats
/// placed in the silence have no peak, and the silence is no floor
/// (#2816); they once read 2.2× and `no_ticks` after 10 s of zeros.
#[test]
fn zeros_before_a_watch_leave_its_signal_figure() {
    let own_of = || {
        generate(
            &SynthConfig {
                duration_s: 12.0,
                snr_db: 30.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        )
    };
    let own = check(&own_of(), &DiagnoseConfig::default());
    let own_x = own.signal_x.expect("the watch's own figure");
    for zeros_s in [10.0, 18.0] {
        let mut a = own_of();
        let n = (zeros_s * f64::from(a.sample_rate)) as usize;
        let mut samples = vec![0.0_f32; n];
        samples.extend_from_slice(&a.samples);
        a.samples = samples;
        let c = check(&a, &DiagnoseConfig::default());
        let x = c.signal_x.expect("a figure");
        assert!(
            (x / own_x - 1.0).abs() <= 0.05,
            "{zeros_s} s: {x} vs {own_x}"
        );
        assert!(!c.has(IssueCode::NoTicks), "{zeros_s} s: {:?}", c.issues);
        assert!(c.watch_heard, "{zeros_s} s: {c:?}");
    }
}
