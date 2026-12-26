//! What Auto says of a rate it only guessed: noise is not read as a watch
//! at it (#3894), and a watch with one quiet side is not halved (#4051).

use timegrapher_core::analysis::{analyze, AnalysisConfig, Summary};
use timegrapher_core::audio::Audio;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::{no_watch_reason_in, NoWatchReason};
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, Rng, SynthConfig};

const FS: u32 = 48_000;

/// `seconds` of Gaussian noise that swells by `swell` of itself, `hz`
/// times a second.
fn noise(seed: u64, seconds: usize, (swell, hz): (f64, f64)) -> Audio {
    let mut rng = Rng::new(seed);
    let at = |k: usize| 1.0 + swell * (std::f64::consts::TAU * hz * k as f64 / FS as f64).sin();
    let samples = (0..seconds * FS as usize)
        .map(|k| (0.01 * rng.normal() * at(k)) as f32)
        .collect();
    Audio {
        samples,
        sample_rate: FS,
    }
}

fn read(audio: &Audio, bph: Option<u32>) -> Summary {
    let cfg = AnalysisConfig {
        bph,
        ..Default::default()
    };
    analyze(audio, &cfg).summary
}

/// The log of `audio` read on Auto, its rate a guess, opened.
fn opened(audio: &Audio) -> LiveAnalyzer {
    let log = analyze_samples(&audio.samples, FS, &StreamConfig::default());
    assert!(log.rate_guessed);
    LiveAnalyzer::from_log(log, LiveConfig::default())
}

/// 11 s of noise whose best rate of all scatters under 2% of a beat, and
/// so was read as a watch: none on Auto, by `analyze` and opened. With
/// that rate set it is judged as it was.
#[test]
fn a_clip_of_noise_is_no_watch_at_the_rate_guessed_from_it() {
    for seed in [10, 28, 262, 382] {
        let clip = noise(seed, 11, (0.0, 1.0));
        let s = read(&clip, None);
        assert!(s.rate_guessed && !s.watch_heard, "seed {seed}");
        let why = Some(NoWatchReason::RateGuessed);
        assert_eq!(no_watch_reason_in(&s.caveats), why, "seed {seed}");
        assert!(s.rate_s_per_day.is_none() && s.amplitude_deg.is_none());
        assert!(read(&clip, Some(s.bph)).watch_heard, "seed {seed}, set");
        let take = opened(&clip);
        let r = take.reading_at(take.duration_s(), 10.0);
        assert_eq!(no_watch_reason_in(&r.caveats), why, "seed {seed}, opened");
        assert_eq!(take.bph(), None, "seed {seed}, opened");
    }
}

/// The same clips as `session` reads a take: no watch at the rate guessed,
/// and one where the log says listening locked on (Vernon 406 on #4115).
#[test]
fn a_sessions_reading_of_noise_is_no_watch_at_a_guessed_rate() {
    for seed in [10, 28, 262, 382] {
        let clip = noise(seed, 11, (0.0, 1.0));
        let mut log = analyze_samples(&clip.samples, FS, &StreamConfig::default());
        assert!(log.rate_guessed);
        let m = session::measure(&log, None, 0.0, 11.0);
        let why = Some(NoWatchReason::RateGuessed);
        assert_eq!(no_watch_reason_in(&m.caveats), why, "seed {seed}");
        assert!(!m.watch_heard && m.rate_s_per_day.is_none(), "seed {seed}");
        log.rate_guessed = false;
        let m = session::measure(&log, None, 0.0, 11.0);
        assert!(m.watch_heard, "seed {seed}, locked");
    }
}

/// A reading with no timing scatter at all, in a guessed take, was a watch
/// by its beats' sound alone: it is none.
#[test]
fn a_guessed_reading_with_no_scatter_is_no_watch() {
    for seed in [16, 30, 45] {
        let take = opened(&noise(seed, 30, (0.4, 3.0)));
        let r = take.reading_at(12.0, 10.0);
        assert_eq!(r.jitter_us, None, "seed {seed}");
        let why = no_watch_reason_in(&r.caveats);
        assert_eq!(why, Some(NoWatchReason::RateGuessed), "seed {seed}");
    }
}

/// A steady watch too quiet for listening to lock on to is still heard at
/// its own rate, by `analyze` and opened.
#[test]
fn a_steady_quiet_watch_is_heard_at_a_guessed_rate() {
    for (bph, snr_db, seed) in [
        (18_000, 10.0, 1),
        (21_600, 10.0, 4),
        (28_800, 9.0, 4),
        (28_800, 10.0, 3),
    ] {
        let c = SynthConfig {
            bph,
            snr_db,
            seed,
            duration_s: 15.0,
            ..Default::default()
        };
        let audio = generate(&c, |_| 280.0, |_| 0.0);
        let s = read(&audio, None);
        assert!(s.rate_guessed && s.watch_heard, "{bph} bph, seed {seed}");
        assert_eq!(s.bph, bph, "seed {seed}");
        let take = opened(&audio);
        let r = take.reading_at(take.duration_s(), 10.0);
        assert!(r.watch_heard, "{bph} bph, seed {seed}, opened");
        assert_eq!(take.bph(), Some(bph), "seed {seed}, opened");
    }
}

/// A clean watch with one side 12 dB quieter reads at its own rate, not
/// half of it, and nothing is said against that rate set by hand.
#[test]
fn a_watch_with_one_side_12_db_down_reads_at_its_own_rate() {
    for bph in [28_800, 36_000] {
        for seed in 1..=4 {
            let mut c = SynthConfig {
                bph,
                snr_db: 30.0,
                seed,
                duration_s: 20.0,
                beat_error_ms: 0.56,
                ..Default::default()
            };
            c.odd_gains = Some(c.sounds.map(|s| s.gain * 0.25));
            let audio = generate(&c, |_| 265.0, |_| 0.0);
            let s = read(&audio, None);
            assert!(s.watch_heard, "{bph} bph, seed {seed}");
            assert_eq!(s.bph, bph, "seed {seed}");
            assert_eq!(read(&audio, Some(bph)).bph_heard, None, "seed {seed}, set");
        }
    }
}
