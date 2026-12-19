//! A station's live view (#3247): the Heard rule, the whine countdown's
//! words, and the beat read through the switch.

use super::*;
use crate::synth::{generate, SynthConfig};
use std::f64::consts::TAU;

const FS: u32 = 48_000;
/// The 10 ms blocks inputs commonly send.
const BLOCK: usize = 480;

/// A synthetic watch at 28,800 bph, `seconds` long, its loudest beat
/// near −20 dBFS.
fn watch(seconds: f64) -> Vec<f32> {
    let cfg = SynthConfig {
        sample_rate: FS,
        duration_s: seconds,
        snr_db: 50.0,
        ..Default::default()
    };
    let x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    x.iter().map(|v| v * 0.2).collect()
}

/// Quiet noise near −60 dBFS, `seconds` long.
fn hush(seconds: f64) -> Vec<f32> {
    let mut rng = crate::synth::Rng::new(7);
    (0..(seconds * f64::from(FS)) as usize)
        .map(|_| (0.0003 * rng.normal()) as f32)
        .collect()
}

/// `x` with a tap at `at` seconds: 20 ms of a loud click.
fn tapped(mut x: Vec<f32>, at: f64, level: f32) -> Vec<f32> {
    let from = (at * f64::from(FS)) as usize;
    for (k, v) in x[from..from + 960].iter_mut().enumerate() {
        *v += level * (TAU * 3000.0 * k as f64 / f64::from(FS)).sin() as f32;
    }
    x
}

/// Whether Heard was on after each block of `x`.
fn heard_by_block(x: &[f32]) -> Vec<bool> {
    let mut w = TapWatch::new(FS);
    x.chunks(BLOCK)
        .map(|b| {
            w.push(b);
            w.heard()
        })
        .collect()
}

/// The block holding time `t`.
fn block_at(t: f64) -> usize {
    (t * f64::from(FS)) as usize / BLOCK
}

#[test]
fn a_tap_on_a_ticking_watch_is_heard_for_a_second_and_a_half() {
    let heard = heard_by_block(&tapped(watch(8.0), 5.0, 0.95));
    assert!(
        !heard[..block_at(5.0)].iter().any(|&h| h),
        "heard before it"
    );
    assert!(heard[block_at(5.02)], "the tap");
    assert!(heard[block_at(6.4)], "held");
    assert!(!heard[block_at(6.7)], "let go after 1.5 s");
}

/// The synthetic watch with its loudest beat at the gain target.
fn watch_at_target(seconds: f64) -> Vec<f32> {
    let x = watch(seconds);
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let to = 10f64.powf(crate::diagnose::TARGET_PEAK_DBFS / 20.0) as f32;
    x.iter().map(|v| v * to / peak).collect()
}

#[test]
fn a_full_scale_tap_on_a_watch_at_the_gain_target_is_heard() {
    let mut x = watch_at_target(8.0);
    let from = 5 * FS as usize;
    for (k, v) in x[from..from + 960].iter_mut().enumerate() {
        *v = if k % 2 == 0 { 1.0 } else { -1.0 };
    }
    let heard = heard_by_block(&x);
    assert!(
        !heard[..block_at(5.0)].iter().any(|&h| h),
        "heard before it"
    );
    assert!(heard[block_at(5.02)], "the tap");
    assert!(
        !heard_by_block(&watch_at_target(20.0)).iter().any(|&h| h),
        "the watch alone"
    );
}

/// `x` with 20 ms of a full-scale tap at 5 s, as on the gain target above.
fn full_scale_tap(x: Vec<f32>) -> Vec<f32> {
    full_scale_tap_at(x, 5.0)
}

/// `x` with 20 ms of a full-scale tap at `at` seconds.
fn full_scale_tap_at(mut x: Vec<f32>, at: f64) -> Vec<f32> {
    let from = (at * f64::from(FS)) as usize;
    for (k, v) in x[from..from + 960].iter_mut().enumerate() {
        *v = if k % 2 == 0 { 1.0 } else { -1.0 };
    }
    x
}

/// The synthetic watch scaled so the median of its [`PEAK_S`] stretches'
/// peaks is `dbfs`, clipped at full scale.
fn watch_with_median_peak(seconds: f64, dbfs: f64) -> Vec<f32> {
    let x = watch(seconds);
    let stretch = (PEAK_S * f64::from(FS)) as usize;
    let mut peaks: Vec<f64> = x
        .chunks_exact(stretch)
        .map(|c| f64::from(c.iter().fold(0.0f32, |m, v| m.max(v.abs()))))
        .collect();
    let gain = 10f64.powf(dbfs / 20.0) / crate::dsp::median(&mut peaks);
    x.iter()
        .map(|&v| (f64::from(v) * gain).clamp(-1.0, 1.0) as f32)
        .collect()
}

/// A watch whose beats peak near full scale (−2 dBFS, the station on
/// #3337) still leaves room for a tap's energy, though not its peak.
#[test]
fn a_full_scale_tap_on_a_watch_peaking_at_minus_2_dbfs_is_heard() {
    let heard = heard_by_block(&full_scale_tap(watch_with_median_peak(8.0, -2.0)));
    assert!(
        !heard[..block_at(5.0)].iter().any(|&h| h),
        "heard before it"
    );
    assert!(heard[block_at(5.02)], "the tap");
    assert!(
        !heard_by_block(&watch_with_median_peak(20.0, -2.0))
            .iter()
            .any(|&h| h),
        "the watch alone"
    );
}

/// Whether Heard was on after each block of `x`, pushed `block` samples
/// at a time, with the sample each block ends at.
fn heard_in_blocks(x: &[f32], block: usize) -> Vec<(usize, bool)> {
    let mut w = TapWatch::new(FS);
    let mut end = 0;
    x.chunks(block)
        .map(|b| {
            w.push(b);
            end += b.len();
            (end, w.heard())
        })
        .collect()
}

/// The figure is the same whatever block size the input sends: the
/// window carries across blocks (a 1-sample block) and the block's figure
/// is its loudest window, not its last (a 100 ms block). Vernon 382.
#[test]
fn a_tap_is_heard_whatever_the_block_size() {
    let at = (5.003 * f64::from(FS)) as usize;
    let tapped = full_scale_tap_at(watch_with_median_peak(8.0, -2.0), 5.003);
    let alone = watch_with_median_peak(20.0, -2.0);
    for block in [1, 4_800] {
        let heard = heard_in_blocks(&tapped, block);
        assert!(
            !heard.iter().any(|&(end, h)| end <= at && h),
            "{block}: heard before it"
        );
        assert!(
            heard.iter().any(|&(end, h)| end <= at + 4_800 && h),
            "{block}: the tap"
        );
        assert!(
            !heard_in_blocks(&alone, block).iter().any(|&(_, h)| h),
            "{block}: the watch alone"
        );
    }
}

/// The floor reads the block's peak, not its energy: a click peaking near
/// −26 dBFS, its loudest 50 ms near −33 dB, is Heard. Vernon 382.
#[test]
fn the_floor_reads_a_clicks_peak_not_its_energy() {
    let heard = heard_by_block(&tapped(hush(6.0), 3.0, 0.05));
    assert!(heard[block_at(3.02)]);
}

/// The loudest mean square over [`TAP_WINDOW_S`] of `x` at any sample in
/// `from..to`, dB, read here apart from [`TapWatch`].
fn energy_db(x: &[f32], from: usize, to: usize) -> f64 {
    let w = (TAP_WINDOW_S * f64::from(FS)).round() as usize;
    let mut sum = vec![0.0f64; x.len() + 1];
    for (i, &v) in x.iter().enumerate() {
        sum[i + 1] = sum[i] + f64::from(v) * f64::from(v);
    }
    let top = (from..to)
        .map(|i| sum[i + 1] - sum[(i + 1).saturating_sub(w)])
        .fold(0.0, f64::max);
    10.0 * (top / w as f64).log10()
}

/// The synthetic watch with a 20 ms, 3 kHz tap at 5 s whose loudest
/// [`TAP_WINDOW_S`] stands `over` dB over the median of the four
/// [`PEAK_S`] stretches before it, each read by [`energy_db`].
fn watch_tapped_over(over: f64) -> Vec<f32> {
    let x = watch(8.0);
    let s = (PEAK_S * f64::from(FS)) as usize;
    let mut stretches: Vec<f64> = (6..10).map(|k| energy_db(&x, k * s, (k + 1) * s)).collect();
    let median = crate::dsp::median(&mut stretches);
    let (from, to) = (10 * s, 10 * s + (0.07 * f64::from(FS)) as usize);
    let over_at = |level: f32| energy_db(&tapped(x.clone(), 5.0, level), from, to) - median;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..30 {
        let mid = 0.5 * (lo + hi);
        match over_at(mid) < over {
            true => lo = mid,
            false => hi = mid,
        }
    }
    assert!((over_at(hi) - over).abs() < 0.05);
    tapped(x, 5.0, hi)
}

/// The 6 dB step is on the energy scale (10·log10 of the mean square):
/// a tap 7.5 dB over is Heard and one 4.5 dB over is not. Vernon 382.
#[test]
fn the_step_is_6_db_of_energy() {
    let heard = heard_by_block(&watch_tapped_over(7.5));
    assert!(
        !heard[..block_at(5.0)].iter().any(|&h| h),
        "heard before it"
    );
    assert!(
        heard[block_at(5.0)..block_at(5.07)].iter().any(|&h| h),
        "7.5 dB over"
    );
    assert!(
        !heard_by_block(&watch_tapped_over(4.5)).iter().any(|&h| h),
        "4.5 dB over"
    );
}

#[test]
fn a_steady_ticking_watch_is_never_heard() {
    let heard = heard_by_block(&watch(20.0));
    assert!(!heard.iter().any(|&h| h));
}

#[test]
fn silence_is_never_heard_and_a_tap_in_it_is() {
    assert!(!heard_by_block(&hush(10.0)).iter().any(|&h| h));
    let heard = heard_by_block(&tapped(hush(6.0), 3.0, 0.1));
    assert!(heard[block_at(3.02)]);
}

#[test]
fn a_click_under_the_floor_is_not_heard() {
    // −34 dBFS: 30 dB over the quiet, under −30 dBFS.
    let heard = heard_by_block(&tapped(hush(6.0), 3.0, 0.02));
    assert!(!heard.iter().any(|&h| h));
}

#[test]
fn nothing_is_heard_before_two_seconds_of_peaks() {
    let heard = heard_by_block(&tapped(hush(3.0), 1.0, 0.5));
    assert!(!heard.iter().any(|&h| h));
}

#[test]
fn the_countdown_words() {
    assert_eq!(
        whine_words(Whine::Off, true),
        "Its beat, live. A USB whine would show as ripples before the unlock."
    );
    assert_eq!(
        whine_words(Whine::Off, false),
        "Its beat, live. A USB whine would show as ripples along the floor."
    );
    assert_eq!(
        whine_words(Whine::Finding(10), true),
        "Finding the whine · 10 s"
    );
    // Only where the filter read a whine is it named as there.
    assert_eq!(
        whine_words(Whine::Reduced, true),
        "✓ Whine reduced. Its beat, live, without it."
    );
    assert_eq!(
        whine_words(Whine::NotFound, true),
        "No whine found on this input. Its beat, live."
    );
    assert_eq!(whine_done(10.0), 0.0);
    assert_eq!(whine_done(5.0), 0.5);
    assert_eq!(whine_done(0.0), 1.0);
}

/// `x` with the USB lines at 1 to 8 kHz, each `level` peak.
fn whined(mut x: Vec<f32>, level: f64) -> Vec<f32> {
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / f64::from(FS);
        let w: f64 = (1..=8)
            .map(|k| level * (TAU * f64::from(k) * 1000.0 * t + f64::from(k)).sin())
            .sum();
        *v += w as f32;
    }
    x
}

/// A scope fed `x` in blocks, the switch turned on after `on_at` s.
fn fed(x: &[f32], on_at: Option<f64>) -> Scope {
    let mut s = Scope::new(FS, false);
    for (k, b) in x.chunks(BLOCK).enumerate() {
        if on_at.is_some_and(|t| k == block_at(t)) {
            s.set_whine(true);
        }
        s.push(b);
    }
    s
}

#[test]
fn the_whine_counts_down_from_ten_seconds_then_is_reduced() {
    let x = whined(watch(30.0), 0.003);
    let mut s = Scope::new(FS, false);
    let mut seen = Vec::new();
    for (k, b) in x.chunks(BLOCK).enumerate() {
        if k == block_at(4.0) {
            s.set_whine(true);
        }
        s.push(b);
        seen.push(s.whine().0);
    }
    assert_eq!(seen[block_at(3.9)], Whine::Off);
    assert_eq!(seen[block_at(4.0)], Whine::Finding(10));
    assert_eq!(seen[block_at(9.5)], Whine::Finding(5));
    assert_eq!(*seen.last().unwrap(), Whine::Reduced);
}

/// The r the filter found is given for the headphones once it is
/// Reduced, and none while it is off or before (#3271).
#[test]
fn the_whine_ratio_is_given_once_the_whine_is_reduced() {
    let x = whined(watch(30.0), 0.003);
    let mut s = Scope::new(FS, false);
    let mut before = Vec::new();
    for (k, b) in x.chunks(BLOCK).enumerate() {
        if k == block_at(4.0) {
            s.set_whine(true);
        }
        s.push(b);
        if k < block_at(5.0) {
            before.push(s.whine_ratio());
        }
    }
    assert!(before.iter().all(Option::is_none), "{before:?}");
    assert_eq!(s.whine().0, Whine::Reduced);
    let r = s.whine_ratio().expect("a ratio");
    assert!(r > 0.0);
    s.set_whine(false);
    assert_eq!(s.whine_ratio(), None);
}

#[test]
fn no_whine_is_found_on_a_watch_alone() {
    let s = fed(&watch(16.0), Some(2.0));
    assert_eq!(s.whine(), (Whine::NotFound, 0.0));
}

#[test]
fn a_ticking_watch_shows_its_tick_in_db_and_silence_none() {
    let s = fed(&watch(10.0), None);
    let b = s.tick_db().expect("a beat");
    assert!(b.step_ms > 0.0);
    assert_eq!(b.db.iter().copied().fold(f32::MIN, f32::max), 0.0);
    assert!(b.db.iter().all(|&v| v >= FLOOR_DB));
    // The unlock the engine read, on the trace and before its peak.
    let span = b.step_ms * (b.db.len() - 1) as f64;
    let at = b.unlock_at_ms.expect("an unlock");
    let peak = b.db.iter().position(|&v| v == 0.0).unwrap() as f64 * b.step_ms;
    assert!(at > 0.0 && at < peak && peak <= span, "{at} {peak} {span}");
    assert!(fed(&hush(10.0), None).tick_db().is_none());
}

#[test]
fn a_point_far_under_the_peak_is_held_at_the_floor() {
    // A quiet bench: one point 80 dB under the peak (Vernon 341).
    let mut s = fed(&watch(10.0), None);
    let p = s.shown.as_mut().expect("a beat");
    let top = p.median.iter().copied().fold(0.0f32, f32::max);
    p.median[0] = top * 1e-4;
    assert_eq!(s.tick_db().unwrap().db[0], FLOOR_DB);
}

#[test]
fn turning_the_filter_off_shows_the_beat_as_it_came_at_once() {
    let x = whined(watch(30.0), 0.002);
    let mut s = fed(&x, Some(2.0));
    assert_eq!(s.whine().0, Whine::Reduced);
    let floor = |s: &Scope| {
        let db = s.tick_db().unwrap().db;
        db[..40].iter().copied().fold(f32::MIN, f32::max)
    };
    let filtered = floor(&s);
    s.set_whine(false);
    assert_eq!(s.whine().0, Whine::Off);
    assert!(
        floor(&s) > filtered + 3.0,
        "the whine before the unlock: {} off, {filtered} on",
        floor(&s)
    );
}
