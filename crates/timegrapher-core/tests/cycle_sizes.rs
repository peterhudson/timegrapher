//! A found cycle's size against the swing really in the watch, on takes of
//! 17 minutes to an hour (#4395). The slow change taken off before the
//! search held part of the cycle, so a 6.0 s/d swing read 3.6 to 9.0.

use timegrapher_core::amplitude::AmplitudeWindow;
use timegrapher_core::beats::Beat;
use timegrapher_core::breaks::Break;
use timegrapher_core::longrun;
use timegrapher_core::longterm::{self, Grid, LongConfig};
use timegrapher_core::spectrum::amplitude_spectrum;
use timegrapher_core::steadiness::{self, Config, SeriesKind};
use timegrapher_core::stream::BeatLog;
use timegrapher_core::synth::Rng;

const SWING: f64 = 6.0;

/// A rate swing in s/d and an amplitude swing in degrees, peak to peak
/// alike, by period and phase.
struct Swing {
    size: f64,
    period: f64,
    phase: f64,
}

/// A 28,800 watch heard for `span` seconds: its rate and its amplitude each
/// hold every one of `swings`, on a rate that climbs 4 s/d and an amplitude
/// that falls 8° over the take where it is `sloping`, with 60 µs of timing
/// scatter and 1° of amplitude scatter. It loses `loses` s/d throughout.
fn watch(span: f64, swings: &[Swing], sloping: bool, loses: f64, seed: u64) -> BeatLog {
    let slope = if sloping { 1.0 } else { 0.0 };
    let turn = |w: &Swing| std::f64::consts::TAU / w.period;
    let mut noise = Rng::new(seed);
    let beats = (0..(span * 8.0) as i64)
        .map(|index| {
            let t = index as f64 * 0.125;
            let swung = |w: &Swing| {
                w.size / 2.0 / turn(w) * (w.phase.cos() - (turn(w) * t + w.phase).cos())
            };
            let gain = slope * (5.0 * t + 2.0 * t * t / span)
                + swings.iter().map(swung).sum::<f64>()
                - loses * t;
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
            let at = |w: &Swing| w.size / 2.0 * (turn(w) * (start_s + 1.0) + w.phase).sin();
            let deg = 270.0 - slope * 8.0 * start_s / span
                + swings.iter().map(at).sum::<f64>()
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
fn sizes_are_true(span: f64, period: f64, phase: f64, loses: f64) {
    let swing = Swing {
        size: SWING,
        period,
        phase,
    };
    let log = watch(span, &[swing], true, loses, 7 + (phase * 100.0) as u64);
    let cfg = LongConfig::default();
    let long = longrun::analyse_with_breaks(&log, None, &[], &cfg);
    // The search's fold, drawn beside the shape, holds the same swing.
    // Under 2 minutes its noise is up to a seventh of it.
    let line = &long.timing.components[0];
    let of = |pick: fn(f64, f64) -> f64, from: f64| {
        let profile = line.fold.profile.iter().copied();
        profile.filter(|v| v.is_finite()).fold(from, pick)
    };
    let drawn = (of(f64::max, f64::MIN) - of(f64::min, f64::MAX)) / line.peak_to_peak;
    assert!(
        period < 120.0 || (0.95..1.12).contains(&drawn),
        "{period} s in {span} s from {phase:.1}: the fold swings {drawn:.2} of the size"
    );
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
            sizes_are_true(span, period, phase, 0.0);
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

#[test]
fn a_cycles_size_is_its_swing_across_a_pause() {
    // Each piece has a slow change of its own, both times it is read.
    for span in [1260.0, 1800.0, 2700.0] {
        for eighth in 0..8 {
            let swing = Swing {
                size: SWING,
                period: 128.0,
                phase: std::f64::consts::FRAC_PI_4 * eighth as f64,
            };
            let mut log = watch(span, &[swing], true, 0.0, 20 + eighth);
            let audio_s = 0.4 * span;
            for b in log.beats.iter_mut().filter(|b| b.time > audio_s) {
                b.time += 0.03;
            }
            let after = |w: &&mut AmplitudeWindow| w.start_s >= audio_s;
            for w in log.amplitude_windows.iter_mut().filter(after) {
                w.even_deg = w.even_deg.map(|v| v + 15.0);
                w.odd_deg = w.odd_deg.map(|v| v + 15.0);
            }
            let pause = [Break {
                audio_s,
                gap_s: 0.6,
            }];
            let long = longrun::analyse_with_breaks(&log, None, &pause, &LongConfig::default());
            let size = long.rate_components[0].rate_swing_s_per_day;
            assert!(
                (size / SWING - 1.0).abs() < 0.03,
                "{span} s, {eighth}: {size:.2}"
            );
        }
    }
}

#[test]
fn a_cycles_size_is_its_swing_on_a_watch_far_off_its_rate() {
    // The search counts on the watch's own clock and the headline on the
    // readings': 300 s/d off, they part by a whole turn of a 40 s cycle in
    // 3 h 12 min. Sized at the search's period as it stands the headline
    // read 0.1 of 6.
    for loses in [300.0, -300.0] {
        sizes_are_true(11_520.0, 40.0, 0.4, loses);
    }
}

/// The tallest size within a bin or so of `period` in the spectrum of `g`,
/// read as `series --json` reads its own.
fn line(g: &Grid, period: f64) -> f64 {
    let sp = amplitude_spectrum(g, "", "", 1.0, 100_000).expect("a spectrum");
    let near = |p: f64| (1.0 / p - 1.0 / period).abs() * g.span() < 1.0;
    (sp.period_s.iter().zip(&sp.amplitude))
        .filter(|(p, _)| near(**p))
        .fold(0.0, |most, (_, a)| most.max(*a))
}

/// The rate's timing and the amplitude, as the spectra are drawn from them.
fn drawn(log: &BeatLog) -> [longterm::SeriesReport; 2] {
    let long = longrun::analyse_with_breaks(log, None, &[], &LongConfig::default());
    [long.timing, long.amplitude]
}

#[test]
fn a_named_cycle_keeps_its_size_in_the_spectrum() {
    // Against the spectrum of the same swing on a watch with no slow change,
    // none taken off: both lose the same between two bins (#4421).
    for (i, span) in [1020.0, 1210.0, 1500.0, 1800.0, 2400.0, 3600.0]
        .into_iter()
        .enumerate()
    {
        for (j, period) in [41.0, 60.0, 128.0, 240.0].into_iter().enumerate() {
            let phase = std::f64::consts::FRAC_PI_4 * ((3 * i + j) % 8) as f64;
            let swing = [Swing {
                size: SWING,
                period,
                phase,
            }];
            let seed = (10 * i + j) as u64;
            let level = drawn(&watch(span, &swing, false, 0.0, seed));
            let read = drawn(&watch(span, &swing, true, 0.0, seed));
            // 1° of scatter moves the amplitude's line by a few percent.
            for ((level, read), within) in level.iter().zip(&read).zip([0.03, 0.05]) {
                let (truth, got) = (line(&level.grid, period), line(&read.detrended, period));
                assert!(
                    (got / truth - 1.0).abs() < within,
                    "{period} s in {span} s from {phase:.1}: {got:.3e} for {truth:.3e}"
                );
            }
        }
    }
}
