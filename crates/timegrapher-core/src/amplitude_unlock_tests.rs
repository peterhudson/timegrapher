//! A faint sound before the unlock is never read as it (#1704, #1707,
//! #1788), and healthy sides that differ are kept (#1709).

use super::*;
use crate::escapement::Escapement;

/// A sound: its start and end, seconds before the drop, and its level.
type Sound = (f64, f64, f32);

const LIFT: f64 = 53.0;
const OSC_S: f64 = 0.25;

/// 2 s windows over 30 s of a 28,800 bph watch at a 53° lift, as the stream
/// reads them (one chunk, screened for a Swiss lever): each beat's `sounds`
/// for its side (0 Tick, 1 Tock) and window, and its drop at 1, over a
/// floor of 0.016 ± 0.002 of seeded noise. The envelope and the generator
/// are #1704's and #1707's, fixed there before their one run.
fn windows(seed: u64, sounds: impl Fn(usize, usize) -> Vec<Sound>) -> Vec<AmplitudeWindow> {
    let (fs, period, secs) = (48_000.0, OSC_S / 2.0, 30.0);
    let mut state = seed;
    let mut env: Vec<f32> = (0..((secs + 0.5) * fs) as usize)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            0.016 + 0.004 * ((state >> 40) as f32 / (1u64 << 24) as f32 - 0.5)
        })
        .collect();
    let at = |t: f64| (t * fs).round() as usize;
    let mut beats = Vec::new();
    for k in 0..(secs / period) as i64 - 2 {
        let t = 0.1 + k as f64 * period;
        for (from, to, level) in sounds((k % 2) as usize, (t / 2.0) as usize) {
            env[at(t - from)..at(t - to)].fill(level);
        }
        env[at(t)..at(t + 0.0003)].fill(1.0);
        beats.push(Beat {
            index: k,
            time: t,
            quality: 1.0,
        });
    }
    let cfg = AmplitudeConfig {
        lift_deg: LIFT,
        ..Default::default()
    };
    let span = (2.0, 0.0, secs - 0.5);
    let mut w = windows_between_at(&env, fs, &beats, [OSC_S; 2], span, &cfg);
    withhold_faint_by_chunk(&mut w, |_| 0);
    reject_side_outliers(&mut w, OUTLIER_SPAN_S, Escapement::SwissLever);
    assert!(w.len() >= 13, "{} windows", w.len());
    w
}

/// A sound 0.3 ms long starting `ms` before the drop.
fn sound(ms: f64, level: f32) -> Sound {
    (ms / 1000.0, ms / 1000.0 - 0.0003, level)
}

/// The unlock 13 ms before the drop and the fainter impulse at 9.1 ms.
fn beat() -> Vec<Sound> {
    vec![sound(13.0, 0.28), sound(9.1, 0.06)]
}

/// [`beat`], and on the Tock `bump` before it.
fn bumped(side: usize, bump: Sound) -> Vec<Sound> {
    let mut s = beat();
    if side == 1 {
        s.insert(0, bump);
    }
    s
}

/// The Tick reads its unlock 13 ms before the drop, within 3°, and the
/// Tock is withheld whole: no amplitude, no edges kept to read again and no
/// unlock beat error.
fn tock_withheld(w: &AmplitudeWindow) {
    let want = amplitude_deg(0.013, OSC_S, LIFT);
    assert!((w.even_deg.unwrap() - want).abs() < 3.0, "{w:?}");
    assert_eq!(
        (w.odd_deg, w.odd_unlock_ms, w.odd_drop_ms),
        (None, None, None),
        "{w:?}"
    );
    assert_eq!((w.culled(), w.outliers()), ([None; 2], [None; 2]), "{w:?}");
    assert_eq!((w.mean(), w.beat_error_unlock_ms), (None, None), "{w:?}");
}

/// #1707: a bump a twentieth of the drop's height, 16.5 to 14.5 ms before
/// it on the Tock alone, was read as the Tock's unlock: 129° against 163°
/// and a 3.5 ms unlock beat error, their times' ratio (1.27) inside what a
/// healthy watch shows. The unlock after it is five times as loud and lies
/// where the Tick's does.
#[test]
fn a_faint_bump_before_one_sides_unlock_is_not_read_as_it() {
    for w in windows(1704, |side, _| bumped(side, (0.0165, 0.0145, 0.05))) {
        tock_withheld(&w);
    }
}

/// #1704: the same bump from 18.4 to 16 ms stands across the end of the
/// 3 ms the floor is read on, so no rise into it is seen. Its edge was
/// drawn from two samples of its flat top, to −∞.
#[test]
fn a_sound_already_up_where_the_search_starts_has_no_edge() {
    for w in windows(1703, |side, _| bumped(side, (0.0184, 0.016, 0.05))) {
        tock_withheld(&w);
    }
}

/// #1788: a buzz a fifth as loud as the Tock's unlock drifts across the
/// search through 9 of the windows, as a mains hum against the beat does. It
/// is what the Tock reads in most of them, so it set the chunk's median
/// height and [`FAINT_SOUND_MAX_SHARE`] passed it. No window gives a beat
/// error from it, and every window without it is read.
#[test]
fn a_buzz_drifting_past_one_sides_unlock_gives_no_beat_error() {
    let buzz = |i: usize| (3..12).contains(&i);
    let w = windows(1788, |side, i| {
        if !buzz(i) {
            return beat();
        }
        let from = 0.0155 + 0.0002 * (i - 3) as f64;
        // Every 8.3 ms, so one lies across the long template's floor.
        let mut s = bumped(side, (from, from - 0.002, 0.05));
        if side == 1 {
            s.extend([1.0, 2.0].map(|n| (from + n / 120.0, from + n / 120.0 - 0.002, 0.05)));
        }
        s
    });
    for (i, w) in w.iter().enumerate() {
        match w.beat_error_unlock_ms {
            Some(be) => assert!(be.abs() < 0.1, "{i}: {w:?}"),
            None => assert!(buzz(i), "{i}: {w:?}"),
        }
        assert_eq!(w.mean().is_none(), buzz(i), "{i}: {w:?}");
    }
}

/// Two sides 25% apart, each on its own unlock with nothing louder where
/// the other's lies, are both kept: a healthy watch's sides reach a ratio
/// of 1.30 ([`SIDES_DISAGREE_RATIO`]), and the times alone cull nothing
/// under 1.4. Nor does a louder sound there that the unlock stands at 0.7
/// or 0.39 of, as a healthy unlock does of its impulse
/// (eta2824_holder_DU_30min).
#[test]
fn sides_that_differ_are_kept_unless_the_unlock_is_faint() {
    for between in [0.06, 0.4, 0.7] {
        let ms = [13.0, 10.4];
        let w = windows(1789, |side, _| {
            let mut s = vec![sound(ms[side], 0.28)];
            if side == 0 {
                s.push(sound(ms[1], between));
            }
            s
        });
        for w in &w {
            for (a, ms) in [w.even_deg, w.odd_deg].into_iter().zip(ms) {
                let want = amplitude_deg(ms / 1000.0, OSC_S, LIFT);
                assert!((a.unwrap() - want).abs() < 3.0, "{between}: {w:?}");
            }
            assert!(w.beat_error_unlock_ms.is_some(), "{between}: {w:?}");
        }
    }
}

/// The other way it can happen: the Tock's faint unlock is lost and its
/// loud impulse read for it, so the louder sound where the Tock's edge lies
/// is the Tick's impulse too. Which side is wrong can't be told, and the
/// window gives no beat error and no amplitude rather than 2.2 ms.
#[test]
fn an_unlock_lost_on_one_side_gives_no_beat_error() {
    for w in windows(1790, |side, _| {
        let impulse = sound(0.72 * 8.0, 0.26);
        match side {
            0 => vec![sound(8.0, 0.06), impulse],
            _ => vec![impulse],
        }
    }) {
        assert_eq!((w.mean(), w.beat_error_unlock_ms), (None, None), "{w:?}");
    }
}

/// #1709: the sides are read on 20 ms templates unless both unlocks lie
/// past [`short_reach_s`], 14 ms. Sides that straddle it read right there:
/// two that agree, one of them inside 14 ms, put the other under 16.3 ms,
/// and the template's search starts at 17. A loud and a faint unlock, each
/// way round.
#[test]
fn sides_that_straddle_the_short_reach_are_both_read() {
    for ms in [[13.8, 14.6], [14.6, 13.8], [13.9, 16.0], [16.0, 13.9]] {
        for (unlock, impulse) in [(0.28, 0.06), (0.06, 0.26)] {
            let w = windows(1709, |side, _| {
                vec![sound(ms[side], unlock), sound(0.72 * ms[side], impulse)]
            });
            for w in &w {
                for (a, ms) in [w.even_deg, w.odd_deg].into_iter().zip(ms) {
                    let want = amplitude_deg(ms / 1000.0, OSC_S, LIFT);
                    assert!((a.unwrap() - want).abs() < 3.0, "{ms} ms: {w:?}");
                }
            }
        }
    }
}
