//! A found cycle's size against the swing really in the watch, on takes of
//! 17 minutes to an hour (#4395). The slow change taken off before the
//! search held part of the cycle, so a 6.0 s/d swing read 3.6 to 9.0.

use timegrapher_core::amplitude::AmplitudeWindow;
use timegrapher_core::beats::Beat;
use timegrapher_core::longrun;
use timegrapher_core::longterm::LongConfig;
use timegrapher_core::steadiness::{self, Config, SeriesKind};
use timegrapher_core::stream::BeatLog;
use timegrapher_core::synth::Rng;

const SWING: f64 = 6.0;

/// A 28,800 watch heard for `span` seconds: its rate and its amplitude each
/// swing by [`SWING`] every `period` seconds from `phase`, on a rate that
/// climbs 4 s/d and an amplitude that falls 8° over the take, with 60 µs of
/// timing scatter and 1° of amplitude scatter.
fn watch(span: f64, period: f64, phase: f64, seed: u64) -> BeatLog {
    let turn = std::f64::consts::TAU / period;
    let half = SWING / 2.0;
    let mut noise = Rng::new(seed);
    let beats = (0..(span * 8.0) as i64)
        .map(|index| {
            let t = index as f64 * 0.125;
            let gain = 5.0 * t + 2.0 * t * t / span
                - half / turn * ((turn * t + phase).cos() - phase.cos());
            Beat {
                index,
                quality: 1.0,
                time: 0.05 + t - gain / 86_400.0 + 60e-6 * noise.normal(),
            }
        })
        .collect();
    let amplitude_windows = (0..(span / 2.0) as usize)
        .map(|i| {
            let start_s = i as f64 * 2.0;
            let deg = 270.0 - 8.0 * start_s / span
                + half * (turn * (start_s + 1.0) + phase).sin()
                + noise.normal();
            AmplitudeWindow {
                start_s,
                end_s: start_s + 2.0,
                even_deg: Some(deg),
                odd_deg: Some(deg),
                beat_error_ms: Some(0.1),
                beat_error_unlock_ms: Some(0.1),
                even_unlock_ms: None,
                odd_unlock_ms: None,
                even_drop_ms: None,
                odd_drop_ms: None,
                extra: None,
                sound_1: [0.0; 2],
            }
        })
        .collect();
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: vec![],
        sample_rate: 48_000,
        duration_s: span,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows,
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: vec![],
        sound_answers: vec![],
    }
}

/// Every size stated of the `period` cycle, by the search and by the
/// headline, against the swing there. The headline's is the swing in 10 s
/// rate readings, which hold (sin x / x)² of it, x = 5π / period: 5.7 of
/// 6.0 at 40 s.
fn sizes_are_true(span: f64, period: f64, phase: f64) {
    let log = watch(span, period, phase, 7 + (phase * 100.0) as u64);
    let cfg = LongConfig::default();
    let long = longrun::analyse_with_breaks(&log, None, &[], &cfg);
    let read = steadiness::check(&log, None, &long, &cfg, &Config::default());
    for s in &read.series {
        let x = 5.0 * std::f64::consts::PI / period;
        let (held, within) = match s.series {
            SeriesKind::Rate => ((x.sin() / x).powi(2), 0.035),
            // 1° of scatter is a third of a 3° sine.
            SeriesKind::Amplitude => (1.0, 0.08),
            _ => continue,
        };
        let what = format!("{:?}, {period} s in {span} s from {phase:.1}", s.series);
        let line = s
            .period
            .as_ref()
            .unwrap_or_else(|| panic!("{what}: no line"));
        let cycle = s
            .cycle
            .as_ref()
            .unwrap_or_else(|| panic!("{what}: no cycle"));
        for (by, at, size, truth) in [
            ("search", line.period_s, line.peak_to_peak, SWING),
            ("headline", cycle.period_s, cycle.peak_to_peak, SWING * held),
        ] {
            assert!((at / period - 1.0).abs() < 0.03, "{what}, {by}: at {at} s");
            assert!(
                (size / truth - 1.0).abs() < within,
                "{what}, {by}: {size:.2} for {truth:.2}"
            );
        }
    }
}

/// 40.11 s has its second harmonic at the edge of what 10 s readings show.
const PERIODS: [f64; 6] = [40.0, 40.11, 45.0, 60.0, 120.0, 240.0];

/// Each period at two opposite-handed places in its turn.
fn all_true(span: f64) {
    for (i, &period) in PERIODS.iter().enumerate() {
        for quarter in [0, 1] {
            let phase = std::f64::consts::FRAC_PI_4 * (i + 2 * quarter) as f64;
            sizes_are_true(span, period, phase);
        }
    }
}

#[test]
fn a_cycles_size_is_its_swing_on_17_minutes() {
    all_true(1020.0);
}

#[test]
fn a_cycles_size_is_its_swing_on_26_minutes() {
    all_true(1560.0);
}

#[test]
fn a_cycles_size_is_its_swing_on_an_hour() {
    all_true(3600.0);
}
