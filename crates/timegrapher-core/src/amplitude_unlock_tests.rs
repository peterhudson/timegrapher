//! A faint sound before the unlock gives no figure (#1704, #1707, #1788),
//! and healthy sides that differ are kept (#1709).

use super::*;
use crate::escapement::Escapement;

/// A sound: its start and end, seconds before the drop, and its level.
type Sound = (f64, f64, f32);

const LIFT: f64 = 53.0;
const OSC_S: f64 = 0.25;

const FS: f64 = 48_000.0;
const SECS: f64 = 30.0;

/// The envelope and beats of 30 s of a 28,800 bph watch: each beat's
/// `sounds` for its side (0 Tick, 1 Tock) and 2 s window, and its drop at
/// 1, over a floor of 0.016 ± 0.002 of seeded noise. The envelope and the
/// generator are #1704's and #1707's, fixed there before their one run.
fn watch(seed: u64, sounds: impl Fn(usize, usize) -> Vec<Sound>) -> (Vec<f32>, Vec<Beat>) {
    let (fs, period, secs) = (FS, OSC_S / 2.0, SECS);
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
    (env, beats)
}

/// [`watch`]'s 2 s windows at a 53° lift, as the stream reads them for
/// `escapement`: one chunk, screened.
fn windows_for(
    escapement: Escapement,
    seed: u64,
    sounds: impl Fn(usize, usize) -> Vec<Sound>,
) -> Vec<AmplitudeWindow> {
    let (env, beats) = watch(seed, sounds);
    let cfg = AmplitudeConfig {
        lift_deg: LIFT,
        escapement,
        ..Default::default()
    };
    let span = (2.0, 0.0, SECS - 0.5);
    let mut w = windows_between_at(&env, FS, &beats, [OSC_S; 2], span, &cfg);
    withhold_faint_by_chunk(&mut w, |_| 0);
    reject_side_outliers(&mut w, OUTLIER_SPAN_S, escapement);
    assert!(w.len() >= 13, "{} windows", w.len());
    w
}

/// [`windows_for`] a Swiss lever.
fn windows(seed: u64, sounds: impl Fn(usize, usize) -> Vec<Sound>) -> Vec<AmplitudeWindow> {
    windows_for(Escapement::SwissLever, seed, sounds)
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

/// Each side reads its unlock at `ms` before its drop, within 3°.
fn both_read(w: &AmplitudeWindow, ms: [f64; 2]) {
    for (a, ms) in [w.even_deg, w.odd_deg].into_iter().zip(ms) {
        let want = amplitude_deg(ms / 1000.0, OSC_S, LIFT);
        assert!(a.is_some_and(|a| (a - want).abs() < 3.0), "{ms} ms: {w:?}");
    }
    assert!(w.mean().is_some() && !w.side_misread(), "{w:?}");
}

/// Both sides are withheld whole: no amplitude, no edges kept to read
/// again, no sound 1 for the chunk's median, and no unlock beat error.
fn both_withheld(w: &AmplitudeWindow) {
    assert_eq!(
        (w.even_deg, w.odd_deg, w.mean()),
        (None, None, None),
        "{w:?}"
    );
    assert_eq!(edges_found(w), [None, None], "{w:?}");
    assert_eq!([w.sound_1_of(0), w.sound_1_of(1)], [None, None], "{w:?}");
    assert_eq!(
        (w.outliers(), w.beat_error_unlock_ms),
        ([None; 2], None),
        "{w:?}"
    );
    assert!(w.side_misread(), "{w:?}");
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
/// where the Tick's does. Neither side is given: the same evidence fits
/// either being wrong ([`an_unlock_lost_on_one_side_gives_neither_side`]),
/// and the reason is that the sides disagree, not that no unlock was found.
#[test]
fn a_faint_bump_before_one_sides_unlock_is_not_read_as_it() {
    for on in [0, 1] {
        let w = windows(1704, |side, _| {
            bumped(usize::from(side == on), (0.0165, 0.0145, 0.05))
        });
        w.iter().for_each(both_withheld);
        let refs: Vec<&AmplitudeWindow> = w.iter().collect();
        let why = crate::session::window_figures(&refs, false).drop_why();
        assert_eq!(why, crate::measure::DropWhy::SidesDisagree);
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

/// A loud sound across the end of the 3 ms a longer template's floor is
/// read on, so its rise isn't seen, is not taken over the unlock at 13 ms:
/// on the Tock alone where the long template starts its search (30.4 ms),
/// and on both sides where the look-back starts its own (43.7 ms).
#[test]
fn a_longer_templates_sound_already_up_is_not_read_as_the_unlock() {
    let quiet_ends = |pre_s: f64| pre_s - FLOOR_S;
    for (start, tick_too) in [
        (quiet_ends(template_pre_s(OSC_S)), false),
        (quiet_ends(look_back_pre_s(OSC_S)), true),
    ] {
        let w = windows(1792, |side, _| {
            let mut s = beat();
            if side == 1 || tick_too {
                s.insert(0, (start + 0.001, start - 0.001, 0.2));
            }
            s
        });
        for w in &w {
            both_read(w, [13.0; 2]);
            assert!(w.beat_error_unlock_ms.is_some(), "{start}: {w:?}");
        }
    }
}

/// A misread window counts among those whose sides were found: one with
/// one withheld on its times is no majority of four, and is one of three.
#[test]
fn a_misread_window_is_one_of_those_whose_sides_were_found() {
    let mut w = windows(1793, |_, _| beat());
    w.truncate(4);
    w.iter_mut().for_each(|w| w.beat_error_unlock_ms = None);
    withhold_sides(&mut w[0]);
    let misread = windows(1704, |side, _| bumped(side, (0.0165, 0.0145, 0.05)));
    both_withheld(&misread[0]);
    w[1] = misread[0].clone();
    let why = |w: &[AmplitudeWindow]| {
        let refs: Vec<&AmplitudeWindow> = w.iter().collect();
        crate::session::window_figures(&refs, false).drop_why()
    };
    assert_eq!(why(&w), crate::measure::DropWhy::UnlockNotFound);
    assert_eq!(why(&w[..3]), crate::measure::DropWhy::SidesDisagree);
}

/// #1704's setup in the Tick Tock Profile: the Tock has no unlock and no
/// amplitude, and keeps its drop, its peak and sound 3.
#[test]
fn a_profile_keeps_the_drop_where_the_unlocks_rise_is_not_seen() {
    let (env, beats) = watch(1703, |side, _| bumped(side, (0.0184, 0.016, 0.05)));
    let cfg = AmplitudeConfig {
        lift_deg: LIFT,
        ..Default::default()
    };
    let w = UnlockWindow::SHORT;
    let [tick, tock] = crate::profile::profiles(&env, FS, &beats, OSC_S, 0.0, 28.0, &cfg, w)
        .map(|p| p.expect("a profile"));
    assert!((tick.unlock_ms.unwrap() + 13.0).abs() < 0.1, "{tick:?}");
    assert_eq!((tock.unlock_ms, tock.amplitude_deg), (None, None));
    assert_eq!((tock.sound1_ms, tock.sound2_ms), (None, None));
    for (a, b) in [
        (tick.drop_ms, tock.drop_ms),
        (tick.peak_ms, tock.peak_ms),
        (tick.sound3_ms, tock.sound3_ms),
    ] {
        assert!((a.unwrap() - b.unwrap()).abs() < 0.05, "{a:?} {b:?}");
    }
}

/// The unlock's rise is seen where only one of the two samples at the
/// start of its search is over half its height: a sound that rises right
/// there, and one that ends there before the unlock rises.
#[test]
fn an_unlock_that_rises_as_the_search_starts_is_seen() {
    let quiet = (FLOOR_S * FS) as usize;
    let origin = 960;
    let read = |sounds: &[(usize, usize)]| {
        let mut t = vec![0.0f32; 1200];
        for &(from, to) in sounds {
            t[from..to].fill(0.3);
        }
        t[origin..origin + 15].fill(1.0);
        edges(&t, FS, origin, 0.02).expect("edges")
    };
    for (sounds, seen, rise) in [
        (&[(quiet, quiet + 15)][..], true, quiet),
        (&[(quiet - 1, quiet + 15)][..], false, quiet),
        (
            &[(quiet - 15, quiet), (quiet + 30, quiet + 45)][..],
            true,
            quiet + 30,
        ),
    ] {
        let e = read(sounds);
        assert_eq!(e.unlock_seen, seen, "{sounds:?}: {e:?}");
        assert!((e.unlock - rise as f64).abs() <= 1.0, "{sounds:?}: {e:?}");
        assert!((e.drop - origin as f64).abs() <= 1.0, "{sounds:?}: {e:?}");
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
            both_read(w, ms);
            assert!(w.beat_error_unlock_ms.is_some(), "{between}: {w:?}");
        }
    }
}

/// A side at 13 ms whose unlock is faint, against one at `other` ms, and a
/// louder sound at `at` ms on the first: the window is withheld only where
/// the two lie over 15% apart and the louder sound where the other side
/// unlocked, within 15% either way, stands over 1/0.28 times as high above
/// the floor.
#[test]
fn a_faint_unlock_is_judged_by_a_louder_sound_at_the_other_sides() {
    let faint = 0.06;
    for (other, faint, louder, withheld) in [
        // 10% apart, then 20%.
        (11.8, faint, vec![sound(11.8, 0.28)], false),
        (10.6, faint, vec![sound(10.6, 0.28)], true),
        // The louder sound 10% before the other side's unlock, and after.
        (10.0, faint, vec![sound(11.0, 0.28)], true),
        (10.0, faint, vec![sound(9.0, 0.28)], true),
        // Its impulse, well after the other side's unlock; and nothing
        // there but the other side's own unlock.
        (10.0, faint, vec![sound(7.0, 0.4)], false),
        (10.0, faint, vec![], false),
        // A loud click ahead of the search, on the template's floor.
        (10.0, faint, vec![sound(32.0, 0.4)], false),
        // 0.285 as high over the floor of 0.016, 0.27 with it left on.
        (10.0, 0.097, vec![sound(10.0, 0.3)], false),
    ] {
        for long in [0, 1] {
            let w = windows(1791, |side, _| {
                if side != long {
                    return vec![sound(other, 0.28)];
                }
                let mut s = vec![sound(13.0, faint)];
                s.extend(louder.clone());
                s
            });
            let ms = if long == 0 {
                [13.0, other]
            } else {
                [other, 13.0]
            };
            for w in &w {
                match withheld {
                    true => both_withheld(w),
                    false => both_read(w, ms),
                }
            }
        }
    }
}

/// A co-axial's sides end on different events, so where one unlocks says
/// nothing about the other: sides 20% apart, the longer one faint with a
/// louder sound at the other's place, are both kept.
#[test]
fn a_co_axials_sides_are_not_judged_by_each_other() {
    let w = windows_for(Escapement::CoAxial, 1791, |side, _| match side {
        0 => vec![sound(13.0, 0.06), sound(10.6, 0.28)],
        _ => vec![sound(10.6, 0.28)],
    });
    for w in &w {
        assert!(!w.side_misread() && w.found_both(), "{w:?}");
        both_read(w, [13.0, 10.6]);
    }
}

/// The other way it can happen: the Tock's faint unlock is lost in four
/// windows and its loud impulse read for it, so the louder sound where the
/// Tock's edge lies is the Tick's impulse too. Both sides are at 264°; the
/// Tock would read 367° there. Which side is wrong can't be told, so
/// neither is given (Norm's case on #3517).
#[test]
fn an_unlock_lost_on_one_side_gives_neither_side() {
    let lost = |i: usize| (4..8).contains(&i);
    let w = windows(1790, |side, i| {
        let impulse = sound(0.72 * 8.0, 0.26);
        if side == 1 && lost(i) {
            return vec![impulse];
        }
        vec![sound(8.0, 0.06), impulse]
    });
    for (i, w) in w.iter().enumerate() {
        if lost(i) {
            assert_eq!(
                (w.even_deg, w.odd_deg, w.mean()),
                (None, None, None),
                "{i}: {w:?}"
            );
            assert_eq!(w.beat_error_unlock_ms, None, "{i}: {w:?}");
        } else {
            both_read(w, [8.0, 8.0]);
        }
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
            w.iter().for_each(|w| both_read(w, ms));
        }
    }
}

/// A beat that unlocks 10 ms before the drop and has a louder impulse at 7,
/// with a dip to 0.55 of the unlock between them, and on side `on` a faint
/// sound `level` high from 12.6 ms up to its unlock (#4527).
fn faint_first(side: usize, on: usize, level: f32) -> Vec<Sound> {
    let mut s = vec![sound(10.0, 0.28), (0.0097, 0.007, 0.16), sound(7.0, 0.5)];
    if side == on {
        s.insert(0, (0.0126, 0.01, level));
    }
    s
}

/// #4527: a faint sound 2.6 ms before one side's unlock, a ninth to a
/// fifth as loud, was read as that unlock, so nearly every window was
/// withheld and the Tick Tock Profile marked it. Both sides show an unlock
/// 10 ms before the drop and a louder impulse after it, so the unlock is
/// read.
#[test]
fn a_faint_sound_before_an_unlock_with_its_impulse_is_read_past() {
    for (on, level) in [0, 1]
        .into_iter()
        .flat_map(|on| [0.03, 0.045, 0.06].map(|l| (on, l)))
    {
        for w in windows(4527, |side, _| faint_first(side, on, level)) {
            both_read(&w, [10.0; 2]);
            assert!(w.beat_error_unlock_ms.unwrap().abs() < 0.1, "{w:?}");
        }
        let (env, beats) = watch(4527, |side, _| faint_first(side, on, level));
        let cfg = AmplitudeConfig {
            lift_deg: LIFT,
            ..Default::default()
        };
        let w = UnlockWindow::SHORT;
        let unlock = |p: &crate::profile::TickProfile| p.unlock_ms.expect("an unlock");
        let sides = crate::profile::profiles(&env, FS, &beats, OSC_S, 0.0, 28.0, &cfg, w);
        for p in sides.iter().flatten() {
            assert!((unlock(p) + 10.0).abs() < 0.1, "{on}: {p:?}");
        }
        // Kept without its sound, and averaged again.
        let kept = [2.0, 4.0].map(|end_s| crate::analysis_take::StretchProfiles {
            end_s,
            sides: sides.clone(),
            signal: None,
        });
        let at = crate::profile::profile_at(&kept, (4.0, 4.0), &[], &[], &beats, OSC_S, &cfg);
        let crate::profile::ProfileAt::Averaged(sides) = at else {
            panic!("{at:?}");
        };
        for s in sides.iter().map(|s| s.as_ref().expect("a side")) {
            assert!((unlock(&s.profile) + 10.0).abs() < 0.2, "{on}: {s:?}");
        }
    }
}

/// Whether a side is read past a faint sound on the long templates of
/// [`watch`]'s beats.
fn read_past(sounds: impl Fn(usize, usize) -> Vec<Sound>) -> bool {
    let (env, beats) = watch(4528, sounds);
    let (cfg, w) = (AmplitudeConfig::default(), UnlockWindow::long(OSC_S));
    let side = |even| trimmed_template_from(&env, FS, &good_side_times(&beats, even), w.pre_s);
    let sides = [side(true), side(false)];
    let t = sides.each_ref().map(Option::as_deref);
    onset_shares(t, FS, w.origin(FS), &cfg) != [cfg.onset_fraction; 2]
}

/// Where the evidence for that is short, neither side is given, as before:
/// one side, either one, has no louder impulse after its unlock; what is read
/// next on the longer side is not where the other side unlocks.
#[test]
fn a_faint_sound_is_not_read_past_without_the_evidence() {
    let impulse = vec![
        (0.007, 0.0064, 0.4),
        (0.0064, 0.0056, 0.342),
        (0.0056, 0.0050, 0.5),
    ];
    for (long, short) in [
        (faint_first(0, 0, 0.045), vec![sound(10.0, 0.28)]),
        (
            vec![(0.0126, 0.01, 0.045), sound(10.0, 0.28)],
            faint_first(1, 0, 0.045),
        ),
        (
            vec![
                (0.014, 0.0134, 0.045),
                (0.0122, 0.0116, 0.1),
                sound(10.0, 0.28),
                sound(7.0, 0.5),
            ],
            faint_first(1, 0, 0.045),
        ),
        // The Tock lost its faint unlock and read its impulse, in two parts
        // with a dip to 0.85 of the first: what is loud where the Tock reads
        // is the impulse (Norm 262's ruling, which holds the 0.75).
        ([vec![sound(10.0, 0.05)], impulse.clone()].concat(), impulse),
    ] {
        let sounds = |side: usize, _| [&long, &short][side].clone();
        windows(4528, sounds).iter().for_each(both_withheld);
        assert!(!read_past(sounds));
    }
}

/// In a chunk read past a faint sound, a window where the other side's unlock
/// is missing reads that side's impulse, and gives neither side: what the
/// longer side read there is not faint, so only the chunk tells (#4527).
#[test]
fn a_window_without_an_unlock_gives_neither_side_in_a_chunk_read_past_one() {
    let w = windows(4530, |side, window| {
        let mut s = faint_first(side, 0, 0.045);
        if side == 1 && window == 5 {
            s.drain(..2);
        }
        s
    });
    for (k, w) in w.iter().enumerate() {
        match k {
            5 => both_withheld(w),
            _ => both_read(w, [10.0; 2]),
        }
    }
}

/// The unlock read past the faint sound is that side's guide too: from a
/// guide on the faint sound a window's search starts 15.6 ms before the
/// drop, and a knock there, before the unlock's own search, was read as it.
#[test]
fn a_knock_before_a_faint_sound_read_past_is_not_searched() {
    let w = windows(4532, |side, window| {
        let mut s = faint_first(side, 0, 0.045);
        if side == 0 && window == 5 {
            s.insert(0, (0.0148, 0.0142, 0.1));
        }
        s
    });
    w.iter().for_each(|w| both_read(w, [10.0; 2]));
}

/// Only the side with the faint sound is read for a louder one: the other's
/// unlock may be fainter than that, and is still found.
#[test]
fn the_other_sides_faint_unlock_is_read_beside_one_read_past() {
    let w = windows(4531, |side, _| match side {
        0 => faint_first(0, 0, 0.045),
        _ => vec![sound(10.0, 0.065), (0.0097, 0.007, 0.035), sound(7.0, 0.5)],
    });
    w.iter().for_each(|w| both_read(w, [10.0; 2]));
}

/// A template judges no faint sound where its own times can't be trusted:
/// its first sound is already up where the search starts, or its drop is not
/// apart from a louder sound just before it.
#[test]
fn a_template_without_a_sure_unlock_and_drop_reads_nothing_past() {
    let start = template_pre_s(OSC_S) - FLOOR_S;
    let up = (start + 0.0005, start - 0.002, 0.045);
    let not_apart = [(0.0012, 0.0009, 1.3), (0.0009, 0.0, 0.7)];
    let beat = |side: usize| faint_first(side, 0, 0.045);
    assert!(read_past(|side, _| beat(side)));
    assert!(!read_past(|side, _| match side {
        0 => [vec![up], faint_first(0, 1, 0.045)].concat(),
        _ => beat(1),
    }));
    for on in [0, 1] {
        assert!(!read_past(|side, _| {
            let mut s = beat(side);
            s.extend(not_apart.iter().filter(|_| side == on));
            s
        }));
    }
}

/// A co-axial's sides are not judged by each other: its faint sound stays.
#[test]
fn a_co_axials_faint_sound_is_not_read_past() {
    for w in windows_for(Escapement::CoAxial, 4529, |side, _| {
        faint_first(side, 0, 0.045)
    }) {
        both_read(&w, [12.6, 10.0]);
    }
}
