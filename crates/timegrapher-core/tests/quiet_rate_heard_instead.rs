//! A test position's "rate heard instead" hears a quiet watch by its
//! timing, as live does (#2712): [`rate_locked_in`] follows live's lock
//! by the signal figure and by the timing (Norm 72's path (b) on #2584)
//! over live's pass grid.

use std::path::PathBuf;
use timegrapher_core::analysis::AnalysisConfig;
use timegrapher_core::audio::{write_wav, Audio};
use timegrapher_core::stream::rate_locked_in;
use timegrapher_core::synth::{generate, SynthConfig};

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
