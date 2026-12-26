//! Listening to a watch with one side silent (#4355).

use super::*;
use crate::synth::{generate, SynthConfig};

/// A watch at `bph`, `to_s` long, with Tock silent from `from_s` to
/// `back_s`, and only the noise left in its place, seeded by `seed`.
pub(super) fn tock_silent(
    bph: u32,
    (snr_db, seed): (f64, u64),
    (from_s, back_s, to_s): (f64, f64, f64),
) -> Vec<f32> {
    let heard = |gain: f64| {
        let mut watch = SynthConfig {
            duration_s: to_s,
            bph,
            snr_db,
            seed,
            ..Default::default()
        };
        watch.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&watch, |_| 280.0, |_| 0.0).samples
    };
    let mut samples = heard(1.0);
    let hush = heard(0.0);
    let at = |t: f64| (t * 48_000.0) as usize;
    for i in at(from_s)..at(back_s) {
        // The first beat falls at 0.05 s.
        let beat = (i as f64 / 48_000.0 - 0.05) * f64::from(bph) / 3600.0;
        if beat.round() % 2.0 != 0.0 {
            samples[i] = hush[i];
        }
    }
    samples
}

/// Tock silent from 40 s to 130 s: from 24 s after, every reading says one
/// side is heard, at every Average Over, never a wait or no beats, and has
/// no figures; once Tock is back its figures are too. At 18,000 the beats
/// lost to noise in this sound cut the run, where live waited for a beat it
/// already heard, and in the 28,800 one at 20 dB some readings have no
/// figures though live waits for nothing.
#[test]
fn one_side_alone_is_said_until_the_other_is_back() {
    for (bph, sound, to_s) in [
        (18_000, (20.0, 7), 160.0),
        (28_800, (20.0, 4), 130.0),
        (28_800, (25.0, 7), 160.0),
    ] {
        let samples = tock_silent(bph, sound, (40.0, 130.0, to_s));
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = Some(bph);
        let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
        for (k, chunk) in samples.chunks(4 * 48_000).enumerate() {
            live.push(chunk);
            live.read_as_file_now();
            let t = 4.0 * (k + 1) as f64;
            for average_s in [2.0, 20.0, 60.0] {
                let r = live.reading_at(live.duration_s(), average_s);
                let reason = measure::no_watch_reason_in(&r.caveats);
                let at = format!("{bph} bph at {t} s over {average_s} s: {r:?}");
                let one_side = reason == Some(NoWatchReason::EverySecondBeat);
                if t <= 40.0 {
                    assert!(!one_side, "{at}");
                } else if (64.0..=130.0).contains(&t) && r.rate_s_per_day.is_none() {
                    assert!(one_side && !r.watch_heard && !r.finding_beat, "{at}");
                    assert!(!r.no_beat() && !r.fit_waiting, "{at}");
                    assert!(r.amplitude_deg.is_none(), "{at}");
                } else if t >= 156.0 {
                    assert!(r.rate_s_per_day.is_some() && !one_side, "{at}");
                }
                // Over 60 s it still reaches both sides at first.
                if (104.0..=130.0).contains(&t) || ((64.0..=130.0).contains(&t) && average_s < 60.0)
                {
                    assert!(one_side, "{at}");
                }
            }
        }
    }
}

/// A file with one side alone says so too, not timing scatter.
#[test]
fn a_file_with_one_side_alone_says_so() {
    let samples = tock_silent(21_600, (25.0, 7), (0.0, 30.0, 30.0));
    let audio = crate::audio::Audio {
        samples,
        sample_rate: 48_000,
    };
    let cfg = crate::analysis::AnalysisConfig {
        bph: Some(21_600),
        ..Default::default()
    };
    let a = crate::analysis::analyze(&audio, &cfg);
    let reason = measure::no_watch_reason_in(&a.summary.caveats);
    assert_eq!(
        reason,
        Some(NoWatchReason::EverySecondBeat),
        "{:?}",
        a.summary
    );
}

/// The rate named and the reason of no watch, in `r`.
fn named(r: &LiveReading) -> (Option<u32>, Option<NoWatchReason>) {
    let heard = r.caveats.iter().find_map(|c| match c {
        Caveat::SetRateDisagrees { heard } => Some(*heard),
        _ => None,
    });
    (heard, measure::no_watch_reason_in(&r.caveats))
}

/// `samples` listened to at `set`: every 4 s from 16 s, over each Average
/// Over, `check` is asked.
fn listened(samples: &[f32], set: u32, mut check: impl FnMut(&LiveReading, &str)) {
    let mut cfg = LiveConfig::default();
    cfg.analysis.bph = Some(set);
    let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
    for chunk in samples.chunks(4 * 48_000) {
        live.push(chunk);
        live.read_as_file_now();
        let t = live.duration_s();
        for average_s in [2.0, 20.0, 60.0].into_iter().filter(|_| t >= 16.0) {
            let r = live.reading_at(t, average_s);
            check(&r, &format!("at {set}, {t} s over {average_s} s: {r:?}"));
        }
    }
}

/// A 28,800 watch at a set 17,280 is named, never said to be one side,
/// though its beats can be one side's. One at half the rate set gives the
/// very beats of a watch at that rate with a side lost, so it may be said
/// so, but no rate not its own is ever named, and its own still is where
/// the beat is being found, as a 17,280 watch at 36,000 (Norm 263 on
/// #4413).
#[test]
fn a_watch_at_another_rate_is_never_named_wrong() {
    for (bph, set) in [
        (21_600, 43_200),
        (28_800, 17_280),
        (14_400, 28_800),
        (17_280, 36_000),
    ] {
        let watch = SynthConfig {
            duration_s: 40.0,
            bph,
            snr_db: 25.0,
            seed: 1,
            ..Default::default()
        };
        let samples = generate(&watch, |_| 280.0, |_| 0.0).samples;
        let mut its_own = 0;
        listened(&samples, set, |r, at| {
            let (heard, reason) = named(r);
            its_own += usize::from(heard == Some(bph));
            if set != 17_280 {
                assert!(heard.is_none_or(|h| h == bph), "{at}");
            } else {
                assert_eq!(heard, Some(bph), "{at}");
                assert_ne!(reason, Some(NoWatchReason::EverySecondBeat), "{at}");
            }
        });
        assert!(its_own > 0 || set == 2 * bph, "{bph} at {set}: never named");
    }
}

/// A 28,800 watch, Tock silent from the start to 60 s and again from 100 s
/// to `to_s`.
fn tock_back_for_40_s(sound: (f64, u64), to_s: f64) -> Vec<f32> {
    let mut samples = tock_silent(28_800, sound, (0.0, 60.0, to_s));
    let again = tock_silent(28_800, sound, (100.0, to_s, to_s));
    samples.truncate(80 * 48_000);
    samples.extend(&again[80 * 48_000..]);
    samples
}

/// The rate guessed at the lock from one side alone, the other silent from
/// the start: once both are heard it is named no more, nor when a side falls
/// silent again (#4424).
#[test]
fn a_side_back_names_no_other_rate() {
    for sound in [(20.0, 4), (25.0, 7), (30.0, 1)] {
        let samples = tock_back_for_40_s(sound, 140.0);
        let (mut figures, mut one_side) = (0, 0);
        listened(&samples, 28_800, |r, at| {
            if r.time_s >= 80.0 {
                let (heard, reason) = named(r);
                assert_eq!(heard, None, "{at}");
                figures += usize::from(r.rate_s_per_day.is_some());
                one_side += usize::from(reason == Some(NoWatchReason::EverySecondBeat));
            }
        });
        assert!(figures > 0 && one_side > 0, "{figures} {one_side}");
    }
}

/// The same sound as a file, read whole, names no other rate either.
#[test]
fn a_file_with_a_side_back_names_no_other_rate() {
    for sound in [(20.0, 4), (25.0, 7), (30.0, 1)] {
        let audio = crate::audio::Audio {
            samples: tock_silent(28_800, sound, (0.0, 60.0, 140.0)),
            sample_rate: 48_000,
        };
        let cfg = crate::analysis::AnalysisConfig {
            bph: Some(28_800),
            ..Default::default()
        };
        let s = crate::analysis::analyze(&audio, &cfg).summary;
        assert!(s.rate_s_per_day.is_some(), "{sound:?}: {s:?}");
        assert_eq!(s.bph_heard, None, "{sound:?}: {s:?}");
    }
}

/// A 14,400 watch in noise, read whole at a set 28,800, keeps its name: the
/// noise found in the side it leaves empty is not a side heard (Norm 263 on
/// #4473).
#[test]
fn a_file_at_half_the_rate_set_in_noise_stays_named() {
    for seed in [7, 8, 10, 11, 12] {
        let watch = SynthConfig {
            duration_s: 70.0,
            bph: 14_400,
            snr_db: 12.0,
            beat_error_ms: 0.6,
            seed,
            ..Default::default()
        };
        let cfg = crate::analysis::AnalysisConfig {
            bph: Some(28_800),
            ..Default::default()
        };
        let audio = generate(&watch, |_| 270.0, |_| 0.0);
        let s = crate::analysis::analyze(&audio, &cfg).summary;
        assert_eq!(s.bph_heard, Some(14_400), "seed {seed}: {s:?}");
    }
}

/// A 14,400 watch at a set 28,800 keeps its name: at 12 dB it is locked on
/// to at its own rate, both its sides heard, and at 15 dB noise fills the
/// side it leaves empty (Norm 263 on #4424).
#[test]
fn a_watch_at_half_the_rate_set_stays_named() {
    for (snr_db, seed, locked) in [(12.0, 1, 14_400), (15.0, 3, 28_800)] {
        let watch = SynthConfig {
            duration_s: 60.0,
            bph: 14_400,
            snr_db,
            seed,
            ..Default::default()
        };
        let samples = generate(&watch, |_| 280.0, |_| 0.0).samples;
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = Some(28_800);
        let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
        for chunk in samples.chunks(4 * 48_000) {
            live.push(chunk);
            let t = live.duration_s();
            if t >= 12.0 {
                let r = live.reading_at(t, 20.0);
                assert_eq!(live.lock_bph_at(t), Some(locked), "{snr_db} dB at {t} s");
                assert_eq!(named(&r).0, Some(14_400), "{snr_db} dB at {t} s: {r:?}");
            }
        }
    }
}

/// A watch at the rate set, one side silent from the start: the rate
/// guessed at the lock is then made from that one side, and is never named
/// once every second beat is said (Norm 263 on #4413).
#[test]
fn a_side_silent_from_the_start_names_no_other_rate() {
    let samples = tock_silent(28_800, (25.0, 7), (0.0, 60.0, 60.0));
    let mut said = 0;
    listened(&samples, 28_800, |r, at| {
        let (heard, reason) = named(r);
        if reason == Some(NoWatchReason::EverySecondBeat) {
            assert_eq!(heard, None, "{at}");
            said += 1;
        }
    });
    assert!(said > 0, "never said");
}

/// A side heard whole beside one in five of the other's beats, as another
/// rate's fall, skips places: that verdict is kept, no side said alone,
/// though the whole side comes regularly and no other rate is heard (#4462).
#[test]
fn places_skipped_are_not_said_to_be_one_side() {
    let whole = tock_silent(28_800, (25.0, 7), (0.0, 0.0, 80.0));
    let mut samples = tock_silent(28_800, (25.0, 7), (40.0, 80.0, 80.0));
    for (i, s) in samples.iter_mut().enumerate() {
        // The first beat falls at 0.05 s.
        let beat = ((i as f64 / 48_000.0 - 0.05) * 8.0).round();
        if beat % 10.0 == 1.0 {
            *s = whole[i];
        }
    }
    let mut skipped = 0;
    listened(&samples, 28_800, |r, at| {
        let (heard, reason) = named(r);
        if r.time_s >= 72.0 && at.contains("over 20 s") {
            assert_eq!(
                (heard, reason),
                (None, Some(NoWatchReason::SkipsPlaces)),
                "{at}"
            );
            skipped += 1;
        }
    });
    assert_eq!(skipped, 3);
}
