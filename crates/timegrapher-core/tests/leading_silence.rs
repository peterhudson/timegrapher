//! A recording that starts before the watch is placed (#476): silence,
//! or a low noise, before the watch reads as the watch alone does, with
//! the rate found or set.

use timegrapher_core::audio::Audio;
use timegrapher_core::beats::Beat;
use timegrapher_core::cores::on_every_core;
use timegrapher_core::stream::{analyze_samples, BeatLog, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::timing::fit;
use timegrapher_core::{analyze, AnalysisConfig};

/// 70 s of a watch at `bph`, +5 s/d and 270°, with its first `ramp_s`
/// rising from silence in level.
fn watch(bph: u32, ramp_s: f64) -> Audio {
    let mut a = generate(
        &SynthConfig {
            duration_s: 70.0,
            bph,
            rate_s_per_day: 5.0,
            beat_error_ms: 0.4,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    let fs = a.sample_rate as f64;
    for (i, v) in a.samples.iter_mut().enumerate() {
        let t = i as f64 / fs;
        if t < ramp_s {
            *v *= (t / ramp_s) as f32;
        }
    }
    a
}

/// `lead_s` of a noise at `noise` RMS (0: digital silence), then `a`.
fn after_lead(a: &Audio, lead_s: f64, noise: f32) -> Audio {
    let n = (lead_s * a.sample_rate as f64) as usize;
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut uniform = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    };
    // A sum of four uniforms, near a normal; its RMS is 1/sqrt(3).
    let mut samples: Vec<f32> = (0..n)
        .map(|_| noise * 3f32.sqrt() * (0..4).map(|_| uniform()).sum::<f32>())
        .collect();
    samples.extend_from_slice(&a.samples);
    Audio {
        samples,
        sample_rate: a.sample_rate,
    }
}

/// The watch's own noise floor, RMS: the median sample size over 0.6745.
fn floor(a: &Audio) -> f32 {
    let mut v: Vec<f32> = a.samples.iter().map(|s| s.abs()).collect();
    v.sort_by(f32::total_cmp);
    v[v.len() / 2] / 0.6745
}

/// The recording with a lead reads as the watch alone: the same rate
/// found, and the same readings within a little of the beats' own scatter.
fn reads_as_alone(alone: &Audio, led: &Audio, bph: Option<u32>, what: &str) {
    let cfg = AnalysisConfig {
        bph,
        ..Default::default()
    };
    let want = analyze(alone, &cfg).summary;
    let got = analyze(led, &cfg).summary;
    assert!(want.watch_heard, "{what}: the watch alone is heard");
    assert!(got.watch_heard, "{what}: {:?}", got.caveats);
    assert_eq!(got.bph, want.bph, "{what}");
    assert_eq!(got.bph_heard, None, "{what}: {:?}", got.caveats);
    let near = |a: Option<f64>, b: Option<f64>, tol: f64, name: &str| {
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!((a - b).abs() <= tol, "{what}: {name} {a} against {b}");
    };
    near(got.rate_s_per_day, want.rate_s_per_day, 0.05, "rate");
    near(got.amplitude_deg, want.amplitude_deg, 0.5, "amplitude");
    near(
        got.overall.as_ref().and_then(|f| f.beat_error_ms),
        want.overall.as_ref().and_then(|f| f.beat_error_ms),
        0.02,
        "beat error",
    );
}

#[test]
fn digital_silence_before_the_watch_is_passed_over() {
    // Each watch is made once per rate; the cases, in the same order, run
    // over the machine's cores.
    let alone = on_every_core(&[21_600, 28_800], |&bph| (bph, watch(bph, 0.0)));
    let cases = [0, 1].map(|w| {
        [5.0, 49.0, 60.0].map(|lead_s| [None, Some(alone[w].0)].map(|set| (w, lead_s, set)))
    });
    on_every_core(cases.as_flattened().as_flattened(), |&(w, lead_s, set)| {
        let (bph, alone) = &alone[w];
        let led = after_lead(alone, lead_s, 0.0);
        reads_as_alone(
            alone,
            &led,
            set,
            &format!("{bph} bph, {lead_s} s, set {set:?}"),
        );
    });
}

/// The watch's stretch of a recording with a noise before it reads as
/// the watch alone over the same stretch: the beats found there give the
/// same rate and beat error, and the amplitude windows the same amplitude.
/// The noise's own beats stay in the whole recording's reading, and where
/// the watch is first heard in a later chunk its first beat is a jump, so
/// no beat count runs across.
fn stretch_reads_as_alone(alone: &Audio, led: &Audio, lead_s: f64, bph: Option<u32>, what: &str) {
    let cfg = AnalysisConfig {
        bph,
        ..Default::default()
    };
    let rate = analyze(alone, &cfg).summary.bph;
    assert_eq!(analyze(led, &cfg).summary.bph, rate, "{what}");
    let stream = StreamConfig {
        analysis: AnalysisConfig {
            bph: Some(rate),
            ..cfg
        },
        ..Default::default()
    };
    let want = analyze_samples(&alone.samples, alone.sample_rate, &stream);
    let got = analyze_samples(&led.samples, led.sample_rate, &stream);
    // From 2 s into the watch, past the jump, to its end.
    let (from, to) = (2.0, alone.duration() - 1.0);
    let beats = |log: &BeatLog, shift: f64| -> Vec<Beat> {
        log.beats
            .iter()
            .filter(|b| b.time - shift >= from && b.time - shift < to)
            .map(|b| Beat {
                time: b.time - shift,
                ..*b
            })
            .collect()
    };
    let amplitude = |log: &BeatLog, shift: f64| -> f64 {
        let v: Vec<f64> = log
            .amplitude_windows
            .iter()
            .filter(|w| w.start_s - shift >= from && w.end_s - shift < to)
            .filter_map(|w| w.mean())
            .collect();
        v.iter().sum::<f64>() / v.len() as f64
    };
    let w = fit(&beats(&want, 0.0), rate).unwrap();
    let g = fit(&beats(&got, lead_s), rate).unwrap();
    assert!(
        (w.rate_s_per_day - g.rate_s_per_day).abs() <= 0.05,
        "{what}: rate {} against {}",
        g.rate_s_per_day,
        w.rate_s_per_day
    );
    let (wb, gb) = (w.beat_error_ms.unwrap(), g.beat_error_ms.unwrap());
    assert!(
        (wb - gb).abs() <= 0.02,
        "{what}: beat error {gb} against {wb}"
    );
    let (wa, ga) = (amplitude(&want, 0.0), amplitude(&got, lead_s));
    assert!(
        (wa - ga).abs() <= 0.5,
        "{what}: amplitude {ga} against {wa}"
    );
}

#[test]
fn a_low_noise_before_the_watch_leaves_the_watch_read_as_alone() {
    let alone = watch(21_600, 0.0);
    let noise = 0.5 * floor(&alone);
    // The cases, in the same order, run over the machine's cores.
    let cases = [5.0, 49.0].map(|lead_s| [None, Some(21_600)].map(|set| (lead_s, set)));
    on_every_core(cases.as_flattened(), |&(lead_s, set)| {
        let led = after_lead(&alone, lead_s, noise);
        stretch_reads_as_alone(
            &alone,
            &led,
            lead_s,
            set,
            &format!("noise, {lead_s} s, set {set:?}"),
        );
    });
}

#[test]
fn a_watch_rising_in_level_after_silence_reads_as_alone() {
    let alone = watch(21_600, 20.0);
    // The cases run over the machine's cores.
    on_every_core(&[5.0, 49.0], |&lead_s| {
        let led = after_lead(&alone, lead_s, 0.0);
        reads_as_alone(&alone, &led, None, &format!("ramp, {lead_s} s"));
    });
}

/// A low noise before the watch inside the first stretch read at once is
/// passed over like silence: the beats are looked for from where the sound
/// starts, so none is found in the noise and the whole recording reads as
/// the watch alone.
#[test]
fn a_short_low_noise_before_the_watch_gives_no_beats() {
    let alone = watch(21_600, 0.0);
    let noise = 0.5 * floor(&alone);
    let lead_s = 5.0;
    let led = after_lead(&alone, lead_s, noise);
    let log = analyze_samples(&led.samples, led.sample_rate, &StreamConfig::default());
    let early: Vec<f64> = log
        .beats
        .iter()
        .map(|b| b.time)
        .filter(|&t| t < lead_s - 0.2)
        .collect();
    assert!(early.is_empty(), "beats in the noise: {early:?}");
    reads_as_alone(&alone, &led, None, "short noise");
}

/// Norm 120's case on #2836: a clean watch (28,800 bph, +5.0 s/d, 16 dB,
/// 24 s) after 1.25 to 2.5 s of exact zeros was read as no watch (Auto
/// guessed 72,000 bph), where with no silence, or 1, 3, 4 or 5 s of it, it
/// was read at +5.0 s/d. The read now starts where the sound does, not at
/// the start of the 1 s stretch the silence ends in.
#[test]
fn a_watch_after_a_short_digital_silence_is_heard() {
    let w = generate(
        &SynthConfig {
            duration_s: 24.0,
            snr_db: 16.0,
            seed: 1,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let own_rate = SynthConfig::default().rate_s_per_day;
    for zeros_s in [0.0, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
        let led = after_lead(&w, zeros_s, 0.0);
        let s = analyze(&led, &AnalysisConfig::default()).summary;
        assert!(s.watch_heard, "{zeros_s} s of zeros: {:?}", s.caveats);
        assert_eq!(s.bph, 28_800, "{zeros_s} s of zeros");
        let rate = s.rate_s_per_day.expect("a rate");
        assert!(
            (rate - own_rate).abs() < 0.1,
            "{zeros_s} s of zeros: {rate}"
        );
    }
}

/// Trevor 231's case on #2881: a clean watch (28,800 bph, +5.0 s/d, 24 s)
/// after half a second or so of a low noise was not heard at 16 dB (Auto
/// guessed 72,000) and, at 30 dB, not heard or read +82.84 s/d. The read
/// started at the start of the 1 s stretch the noise ends in; it now
/// starts 0.1 s before the watch's first beat.
#[test]
fn a_watch_after_a_short_low_noise_is_heard() {
    let own_rate = SynthConfig::default().rate_s_per_day;
    for snr_db in [16.0, 30.0] {
        let w = generate(
            &SynthConfig {
                duration_s: 24.0,
                snr_db,
                seed: 1,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let noise = 0.03 * floor(&w);
        for lead_s in [0.25, 0.5, 0.75, 1.3] {
            let what = format!("{snr_db} dB, {lead_s} s of noise");
            let s = analyze(&after_lead(&w, lead_s, noise), &AnalysisConfig::default()).summary;
            assert!(s.watch_heard, "{what}: {:?}", s.caveats);
            assert_eq!(s.bph, 28_800, "{what}");
            let rate = s.rate_s_per_day.expect("a rate");
            assert!((rate - own_rate).abs() < 0.1, "{what}: {rate}");
        }
    }
}

/// Norm 147's case on #2937: a watch set down on the stand while the
/// recording runs, its level rising from silence over its first 0.5 to
/// 2 s (28,800 bph, +5.0 s/d, 24 and 40 s, 16 and 20 dB), was not heard:
/// Auto guessed 72,000 bph from the rise. Read whole and as a stream it
/// is heard at its own rate, as with no fade.
#[test]
fn a_watch_fading_in_as_it_is_set_down_is_heard() {
    let own_rate = SynthConfig::default().rate_s_per_day;
    let cases = [24.0, 40.0].map(|duration_s| {
        [16.0, 20.0].map(|snr_db| [0.5, 1.0, 2.0].map(|ramp_s| (duration_s, snr_db, ramp_s)))
    });
    on_every_core(
        cases.as_flattened().as_flattened(),
        |&(duration_s, snr_db, ramp_s)| {
            let what = format!("{duration_s} s, {snr_db} dB, {ramp_s} s fade");
            let mut a = generate(
                &SynthConfig {
                    duration_s,
                    snr_db,
                    seed: 1,
                    ..Default::default()
                },
                |_| 280.0,
                |_| 0.0,
            );
            let fs = a.sample_rate as f64;
            for (i, v) in a.samples.iter_mut().enumerate() {
                *v *= (i as f64 / fs / ramp_s).min(1.0) as f32;
            }
            let s = analyze(&a, &AnalysisConfig::default()).summary;
            assert!(s.watch_heard, "{what}: {:?}", s.caveats);
            assert_eq!(s.bph, 28_800, "{what}");
            let rate = s.rate_s_per_day.expect("a rate");
            assert!((rate - own_rate).abs() < 0.1, "{what}: {rate}");
            let log = analyze_samples(&a.samples, a.sample_rate, &StreamConfig::default());
            assert_eq!(log.bph, 28_800, "{what}: stream");
        },
    );
}
