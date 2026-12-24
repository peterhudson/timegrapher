//! Live on Auto after a watch is handled and put back (#3763).

use super::*;
use crate::synth::{generate, SynthConfig};

pub(super) const FS: usize = 48_000;

/// 60 s of a watch, `snr_db` over its noise.
fn watch_at(snr_db: f64, bph: u32, seed: u64, odd_gains: Option<[f64; 3]>) -> Vec<f32> {
    let cfg = SynthConfig {
        bph,
        duration_s: 60.0,
        rate_s_per_day: 0.0,
        snr_db,
        seed,
        odd_gains,
        ..Default::default()
    };
    generate(&cfg, |_| 280.0, |_| 0.0).samples
}

pub(super) fn watch(bph: u32, seed: u64) -> Vec<f32> {
    watch_at(30.0, bph, seed, None)
}

/// Even noise between -1 and 1.
pub(super) fn noise(seed: u64) -> impl FnMut() -> f32 {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 40) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

/// `x` with knocks beside it from 20 to 36 s.
fn knocked(x: &[f32], seed: u64) -> Vec<f32> {
    let (mut y, mut n) = (x.to_vec(), noise(seed + 9));
    // Some of them in time at 21,600: a rate is guessed, few of its beats
    // filled.
    for k in 0..96 {
        if n() < -0.1 {
            let at = 20 * FS + k * FS / 6;
            for (i, v) in y[at..at + 960].iter_mut().enumerate() {
                *v += n() * 1.6 * (-(i as f32) / 150.0).exp();
            }
        }
    }
    y
}

/// 8 s of a quiet stand, the last of them handling as a watch is set down.
pub(super) fn handling(seed: u64) -> Vec<f32> {
    let mut n = noise(seed);
    (0..8 * FS)
        .map(|i| n() * if i > 7 * FS { 0.17 } else { 0.02 })
        .collect()
}

/// Live after `sound`, with the rate set or on Auto, and each rate it was
/// locked on to in turn, with when, seconds.
pub(super) fn heard(sound: &[f32], set: Option<u32>) -> (LiveAnalyzer, Vec<(u32, f64)>) {
    let mut cfg = LiveConfig::default();
    cfg.analysis.bph = set;
    let mut live = LiveAnalyzer::new(FS as u32, cfg);
    let mut rates: Vec<(u32, f64)> = Vec::new();
    for b in sound.chunks(4800) {
        live.push(b);
        let now = live.bph().filter(|r| rates.last().map(|l| l.0) != Some(*r));
        rates.extend(now.map(|r| (r, live.duration_s())));
    }
    (live, rates)
}

pub(super) fn names(rates: &[(u32, f64)]) -> Vec<u32> {
    rates.iter().map(|r| r.0).collect()
}

/// Knocks as a watch is put down name Auto's first lock 14,400, and every
/// beat it finds there is good. Once the 10 s judged are the watch's alone,
/// its own rate is locked on to; before, 14,400 stayed for as long as it was
/// listened to (#3763). Lifted off and put back later in the listen, its
/// rate is the one named throughout: 14,400 waits, and knocks don't name it
/// for long enough (#3846). The same sound read as a file names 28,800.
/// (Seed 2's knocks no longer name 14,400, #3538.)
#[test]
fn a_watch_put_back_with_knocks_is_read_again_at_its_own_rate() {
    for seed in [1, 3, 4, 5] {
        let x = watch(28_800, seed);
        let handled = handling(seed);
        for (before, locks) in [(0, &[14_400, 28_800][..]), (20, &[28_800])] {
            let y = [&x[..before * FS], &handled[..], &x[..30 * FS]].concat();
            let (live, rates) = heard(&y, None);
            assert_eq!(names(&rates), locks, "{seed} after {before} s");
            // 10 s of the watch, within 10 s more, and a lock's window.
            let again = rates[locks.len() - 1].1 - (before + 8) as f64;
            assert!(again < 10.0 + 10.0 + 4.0, "{seed}: {again} s");
            let rate = live.reading(10.0).rate_s_per_day.unwrap();
            assert!(rate.abs() < 1.0, "{seed}: {rate} s/d");
            let file = crate::stream::locked_in_sound((&y, 0), FS as f64, &[], &Default::default());
            assert_eq!(file.map(|f| f.0), Some(28_800), "{seed}");
        }
    }
}

/// A slower watch after it, with no gap between them, is named, and no
/// rate is given across the change.
#[test]
fn a_second_watch_with_no_gap_is_named() {
    for seed in 1..=2 {
        let (a, b) = (watch(28_800, seed), watch(21_600, seed));
        let y = [&a[..30 * FS], &b[30 * FS..]].concat();
        let mut live = LiveAnalyzer::new(FS as u32, LiveConfig::default());
        for b in y.chunks(4800) {
            live.push(b);
            // Each watch keeps time: a rate off it is a mix of the two.
            let rate = live.reading(10.0).rate_s_per_day.unwrap_or(0.0);
            assert!(rate.abs() < 3.0, "{seed} at {}: {rate}", live.duration_s());
        }
        assert_eq!(live.bph(), Some(21_600), "{seed}");
    }
}

/// Knocks beside a watch that is not lifted fall in time at another rate
/// but fill few of its beats: the lock is kept.
#[test]
fn knocks_beside_a_watch_keep_its_lock() {
    for seed in 1..=3 {
        let y = knocked(&watch(28_800, seed), seed);
        assert_eq!(names(&heard(&y, None).1), [28_800], "{seed}");
    }
}

/// A watch at 14,400 with noise between its beats is never named at
/// twice its rate, and a rate set by hand is never let go.
#[test]
fn a_slow_watch_and_a_rate_set_stay() {
    for seed in 1..=2 {
        let slow = watch_at(20.0, 14_400, seed, None);
        assert_eq!(names(&heard(&slow, None).1), [14_400], "{seed}");
        let set = heard(&watch(28_800, seed), Some(14_400)).1;
        assert_eq!(names(&set), [14_400], "{seed}");
    }
}

/// A watch whose beats scatter by 1% or 1.5% is not heard by its timing but
/// by its sound, and shows its rate: this never takes it away.
#[test]
fn a_rate_shown_by_the_beats_sound_is_kept() {
    let x = watch(28_800, 2);
    let beat = FS / 8;
    let peak = (0..beat)
        .max_by(|&a, &b| x[a].abs().total_cmp(&x[b].abs()))
        .unwrap();
    for scatter in [0.01, 0.015] {
        // Each beat moved, cut in the quiet between two.
        let (mut y, mut n) = (x.clone(), noise(52));
        for k in 0..470 {
            let g = (0..12).map(|_| n()).sum::<f32>() / 2.0;
            let at = (peak + beat / 2) % beat + k * beat;
            let from = (at as f32 + 200.0 + g * scatter * beat as f32) as usize;
            y[at..at + beat].copy_from_slice(&x[from..from + beat]);
        }
        let mut live = LiveAnalyzer::new(FS as u32, LiveConfig::default());
        for b in y[..58 * FS].chunks(4800) {
            live.push(b);
            let t = live.duration_s();
            if t > 15.0 {
                assert_eq!(live.bph(), Some(28_800), "{scatter} at {t}");
                assert!(
                    live.reading(10.0).rate_s_per_day.is_some(),
                    "{scatter} at {t}"
                );
            }
        }
        assert!(!live.timing_hears_at(28_800, 57.0), "{scatter}");
    }
}

/// What lets the lock go, a condition at a time: 12 s of `after`, with no
/// beat found in it at the lock's 28,800.
#[test]
fn only_another_watch_lets_the_lock_go() {
    let locked = heard(&watch(28_800, 1)[..20 * FS], None).0;
    let asked = |after: &[f32], change: fn(&mut LiveAnalyzer)| {
        let mut live = locked.clone();
        let mut buf = live.buf.clone();
        buf.extend_from_slice(&after[..12 * FS]);
        change(&mut live);
        let bph = live.bph().unwrap();
        live.heard_at_another_rate(&buf, bph, 31.5)
    };
    let keep = |_: &mut LiveAnalyzer| {};
    let other = watch(21_600, 1);
    assert!(asked(&other, keep));
    // At twice the lock's rate too: 14,400 locked on in knocks.
    assert!(asked(&watch(28_800, 2), |l| l.bph = Some(14_400)));
    // The same watch, or one side of it gone quiet.
    assert!(!asked(&watch(28_800, 2), keep));
    assert!(!asked(&watch(14_400, 1), keep));
    // Beats that fit the rate guessed only 2,600 s/d off it, as two in
    // three of the watch's own can (19,800).
    let cfg = SynthConfig {
        bph: 19_800,
        rate_s_per_day: -2600.0,
        ..Default::default()
    };
    let off = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    assert!(!asked(&off, keep));
    // The lock's own watch heard through the 10 s judged.
    let mut both = heard(&watch(28_800, 1)[..34 * FS], None).0;
    assert!(both.timing_hears_at(28_800, 31.5));
    (both.other_rate_due, both.buf0) = (0.0, 20 * FS as u64);
    both.held_guess = Default::default();
    assert!(!both.heard_at_another_rate(&other[20 * FS..32 * FS], 28_800, 31.5));
    // A rate set, and a lock found, sound masked or silent within the 10 s.
    assert!(!asked(&other, |l| l.note_lock(25.0, &[])));
    assert!(!asked(&other, |l| l.cfg.analysis.bph = Some(28_800)));
    assert!(!asked(&other, |l| l.silence_to = Some(25.0)));
    assert!(!asked(&other, |l| l.masked.push((24.0, 25.0))));
    // No watch.
    let mut n = noise(3);
    let hiss: Vec<f32> = (0..12 * FS).map(|_| n() * 0.05).collect();
    assert!(!asked(&hiss, keep));
}
