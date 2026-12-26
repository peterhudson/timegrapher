//! A test position's "rate heard instead" hears a quiet watch by its
//! timing, as live does (#2712): [`rate_locked_in`] follows live's lock
//! by the signal figure and by the timing (Norm 72's path (b) on #2584)
//! over live's pass grid.

use std::path::PathBuf;
use timegrapher_core::analysis::AnalysisConfig;
use timegrapher_core::audio::{write_wav, Audio};
use timegrapher_core::stream::{rate_locked_in, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::heard_at_other_rate;

/// The synth watch at `bph` and `snr_db`, its noise drawn from `seed`,
/// `duration_s` long.
fn watch(bph: u32, snr_db: f64, seed: u64, duration_s: f64) -> Audio {
    let c = SynthConfig {
        duration_s,
        bph,
        snr_db,
        seed,
        ..Default::default()
    };
    generate(&c, |_| 280.0, |_| 0.0)
}

/// `audio` written to a temporary file of its own, named for `tag`.
fn written(audio: &Audio, tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("otg-rate-heard-{tag}-{}.wav", std::process::id()));
    write_wav(&p, audio).unwrap();
    p
}

/// The rate listening locks on to in seconds `span` of `audio`, with
/// `masked` stretches left out.
fn locked(audio: &Audio, span: (f64, f64), masked: &[(f64, f64)], tag: &str) -> Option<u32> {
    let p = written(audio, tag);
    let r = rate_locked_in(
        std::slice::from_ref(&p),
        span,
        masked,
        &AnalysisConfig::default(),
    );
    std::fs::remove_file(&p).ok();
    r.unwrap()
}

/// A watch at 12 and 14 dB, under the signal figure a pass locks on by,
/// is heard at its rate by its timing, as live hears it (#2712). Before,
/// only a pass's signal figure counted, and no rate was heard.
#[test]
fn a_quiet_watch_is_heard_at_its_rate_by_its_timing() {
    for (bph, snr_db) in [(21_600, 12.0), (21_600, 14.0), (28_800, 12.0)] {
        for seed in 1..=2 {
            let a = watch(bph, snr_db, seed, 30.0);
            let tag = format!("quiet-{bph}-{snr_db}-{seed}");
            assert_eq!(
                locked(&a, (10.0, 30.0), &[], &tag),
                Some(bph),
                "{bph} bph at {snr_db} dB, seed {seed}"
            );
        }
    }
}

/// The timing judges no peaks across a mask: a 14 dB watch masked for a
/// second in the middle of 18 s, so neither side holds the 10 s the
/// timing judges, is heard at no rate; the same 18 s unmasked is.
#[test]
fn the_timing_judges_no_peaks_across_a_mask() {
    let a = watch(21_600, 14.0, 1, 30.0);
    assert_eq!(locked(&a, (10.0, 28.0), &[], "unmasked"), Some(21_600));
    assert_eq!(locked(&a, (10.0, 28.0), &[(18.5, 19.5)], "masked"), None);
}

/// After a mask, the rate a quiet pass reads its peaks at is guessed
/// over the sound after it only: a loud watch at 18,000 bph masked, then
/// a 14 dB one at 21,600 for 15 s, is heard at 21,600.
#[test]
fn a_quiet_watch_after_a_mask_is_guessed_from_the_sound_after_it() {
    let mut a = watch(18_000, 40.0, 1, 10.0);
    a.samples.extend(watch(21_600, 14.0, 1, 15.0).samples);
    assert_eq!(
        locked(&a, (0.0, 25.0), &[(0.0, 10.0)], "after-mask"),
        Some(21_600)
    );
}

/// Once locked on, the passes read their quiet peaks at the rate locked
/// on to, as live stays locked on, not at a fresh guess: a 9 dB watch
/// at 21,600 that live locks on to at 25 s is not named at 43,200, which
/// its timing also fits where a 10 s guess names it.
#[test]
fn a_quiet_watch_is_not_named_at_twice_its_rate_after_the_lock() {
    let a = watch(21_600, 9.0, 2, 40.0);
    assert_eq!(locked(&a, (10.0, 40.0), &[], "held"), Some(21_600));
}

/// The lock is let go after live's quiet time
/// (`live::QUIET_LET_GO_S`), as live lets it go (Norm 124 on #2842): a
/// loud watch at 18,000 bph for 10 s, then a 14 dB one at 21,600 for
/// 40 s, is named at 21,600, the rate live locks on to most often. Held
/// for ever, the first watch's lock read the second's peaks at 18,000.
#[test]
fn a_lock_is_let_go_for_a_quiet_watch_at_another_rate() {
    for seed in 1..=3 {
        let mut a = watch(18_000, 40.0, seed, 10.0);
        a.samples.extend(watch(21_600, 14.0, seed, 40.0).samples);
        let tag = format!("let-go-{seed}");
        assert_eq!(
            locked(&a, (0.0, 50.0), &[], &tag),
            Some(21_600),
            "seed {seed}"
        );
    }
}

/// A file's read on Auto keeps its own question, whether any pass locks
/// at the rate read at, with no lock held (Trevor 224 on #2842): a 13 dB
/// watch at 21,600 whose timing a pass also hears at 43,200 keeps its
/// rate, not guessed. Held there, the 43,200 lock stuck for all 40 s.
#[test]
fn a_files_read_on_auto_holds_no_lock() {
    let a = watch(21_600, 13.0, 6, 40.0);
    let s = timegrapher_core::stream::StreamConfig::default();
    let r = timegrapher_core::stream::analyze_samples(&a.samples, a.sample_rate, &s);
    assert_eq!(r.bph, 21_600);
    assert!(!r.rate_guessed);
}

/// A quiet watch at 21,600, 6 s of silence, then a quiet one at 28,800:
/// the first watch's lock is let go in the silence, so the second is
/// heard at its own rate and, heard in more passes, named (Trevor 224 on
/// #2842). Held for ever, the second watch's peaks were read at 21,600.
#[test]
fn a_quiet_watch_after_a_silence_is_heard_at_its_own_rate() {
    let mut a = watch(21_600, 14.0, 1, 15.0);
    a.samples
        .extend(std::iter::repeat_n(0.0, 6 * a.sample_rate as usize));
    a.samples.extend(watch(28_800, 14.0, 1, 25.0).samples);
    assert_eq!(locked(&a, (0.0, 46.0), &[], "after-silence"), Some(28_800));
}

/// Each pass counts once, at the rate it locked on to: a loud watch at
/// 18,000 for 12 s, whose passes lock by the signal figure and are heard
/// by the timing too, then a 14 dB watch at 21,600 for 36 s, heard in
/// more passes, is named at 21,600. Counted twice, the loud watch's
/// passes outnumbered it.
#[test]
fn each_pass_counts_once() {
    let mut a = watch(18_000, 40.0, 1, 12.0);
    a.samples.extend(watch(21_600, 14.0, 1, 36.0).samples);
    assert_eq!(locked(&a, (0.0, 48.0), &[], "once"), Some(21_600));
}

/// The passes before a mask count: a 14 dB watch for 15 s, then silence
/// masked where it starts, is heard at its rate in the passes before it.
#[test]
fn the_passes_before_a_mask_count() {
    let mut a = watch(21_600, 14.0, 1, 15.0);
    a.samples
        .extend(std::iter::repeat_n(0.0, 10 * a.sample_rate as usize));
    assert_eq!(
        locked(&a, (0.0, 25.0), &[(15.0, 16.0)], "before-mask"),
        Some(21_600)
    );
}

/// Where the timing also fits twice a 21,600 watch's rate (#2846), a
/// position's stretch, which starts at the Settle time, never names
/// 43,200 (Norm 124 on #2842). Read from the file's first sample, see
/// [`a_quiet_watch_is_never_named_at_twice_its_rate`].
#[test]
fn a_positions_stretch_never_names_twice_the_rate() {
    for (snr_db, seed) in [(11.0, 3), (12.0, 6), (13.0, 6)] {
        let a = watch(21_600, snr_db, seed, 40.0);
        let tag = format!("twice-{snr_db}-{seed}");
        let r = locked(&a, (20.0, 40.0), &[], &tag);
        assert!(
            r.is_none() || r == Some(21_600),
            "{snr_db} dB, seed {seed}: {r:?}"
        );
    }
}

/// The timing hears a watch whose peaks fill one side's slots only at
/// half the rate (#2846): read from the file's first sample, the three
/// 21,600 watches Norm 124 accepted as partings on #2842 are named at
/// 21,600, not 43,200.
#[test]
fn a_quiet_watch_is_never_named_at_twice_its_rate() {
    for (bph, snr_db, seed) in [(21_600, 11.0, 3), (21_600, 12.0, 6), (21_600, 13.0, 6)] {
        let a = watch(bph, snr_db, seed, 40.0);
        let tag = format!("never-twice-{bph}-{snr_db}-{seed}");
        assert_eq!(
            locked(&a, (0.0, 40.0), &[], &tag),
            Some(bph),
            "{bph} bph at {snr_db} dB, seed {seed}"
        );
    }
}

/// Nor does a stretch of a quiet watch whose 10 s guess once named twice
/// its rate (#2914): each names the watch's rate or none, wherever it
/// starts.
#[test]
fn a_quiet_stretch_is_named_at_its_rate_or_none() {
    for (bph, snr_db, seed) in [(21_600, 10.0, 2), (18_000, 11.0, 1), (21_600, 10.0, 3)] {
        let a = watch(bph, snr_db, seed, 40.0);
        for from in [0.0, 10.0, 20.0] {
            let tag = format!("stretch-{bph}-{snr_db}-{seed}-{from}");
            let r = locked(&a, (from, 40.0), &[], &tag);
            assert!(
                r.is_none() || r == Some(bph),
                "{bph} bph at {snr_db} dB, seed {seed}, from {from} s: {r:?}"
            );
        }
    }
}

/// A watch at the rate set, one side of it lost in noise, sounds like one
/// at half that rate, so a quiet one's half is not named beside it, nor any
/// whole fraction (Norm 262 on #3538). Set to a rate it can't be half of,
/// the same sound is named.
#[test]
fn a_whole_fraction_of_the_rate_set_is_not_named() {
    let mut c = SynthConfig {
        duration_s: 40.0,
        bph: 28_800,
        snr_db: 10.0,
        seed: 4,
        ..Default::default()
    };
    c.odd_gains = Some(c.sounds.map(|s| s.gain * 0.5));
    let p = written(&generate(&c, |_| 280.0, |_| 0.0), "fraction");
    let named = |bph| {
        let mut stream = StreamConfig::default();
        stream.analysis.bph = Some(bph);
        heard_at_other_rate(std::slice::from_ref(&p), (0.0, 40.0), &[], &stream)
    };
    let got = [28_800, 25_200].map(named);
    std::fs::remove_file(&p).ok();
    assert_eq!(got, [None, Some(14_400)]);
}

/// Listened for, half the rate set is named where the sound is loud. A take
/// whose reading says every second beat is heard isn't asked (#4472).
#[test]
fn a_loud_watch_at_half_the_rate_set_is_named() {
    let p = written(&watch(14_400, 30.0, 1, 40.0), "loud-half");
    let mut stream = StreamConfig::default();
    stream.analysis.bph = Some(28_800);
    let got = heard_at_other_rate(std::slice::from_ref(&p), (0.0, 40.0), &[], &stream);
    std::fs::remove_file(&p).ok();
    assert_eq!(got, Some(14_400));
}
