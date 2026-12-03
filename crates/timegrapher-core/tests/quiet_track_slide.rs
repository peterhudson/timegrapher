//! The file read's tracker walked through the noise off a quiet watch's
//! count (#2720, cause 2), and a watch after a short digital silence at a
//! file's start (#2836).

use timegrapher_core::analysis::{analyze, AnalysisConfig};
use timegrapher_core::audio::Audio;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// The synth watch's own rate, s/d ([`SynthConfig`]'s default).
const SYNTH_RATE: f64 = 5.0;

/// The #2696 floor margins about the watch's own rate, s/d: over 10 s and
/// more on 32 beats or more, and otherwise (Norm 88 on #2696).
const FLOOR_RATE_MARGIN: f64 = 2.0;
const FLOOR_SHORT_MARGIN: f64 = 200.0;
const SHORT_FIT_BEATS: usize = 32;

fn watch(duration_s: f64, snr_db: f64, seed: u64) -> Audio {
    generate(
        &SynthConfig {
            duration_s,
            snr_db,
            seed,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    )
}

/// Norm 117's cases on #2720: at 10 dB (seed 8) and 10.5 dB (seed 2) the
/// tracker walked off the watch through the noise and came back a beat or
/// two off its count, with no jump, and a fit took the walk as rate
/// (+1,404 s/d at 49 s over 10 s; +331.6 s/d at 40 s over 60 s). Opened, on
/// Auto and set, every heard reading at each second over 10, 30 and 60 s
/// reads the watch within the floor margins, or gives no figures.
#[test]
fn a_track_walked_off_the_count_gives_no_rate_from_the_walk() {
    let mut off = Vec::new();
    for (snr_db, seed) in [(10.0, 8), (10.5, 2)] {
        let a = watch(60.0, snr_db, seed);
        for bph in [None, Some(28_800)] {
            let mut s = StreamConfig::default();
            s.analysis.bph = bph;
            let log = analyze_samples(&a.samples, a.sample_rate, &s);
            let mut c = LiveConfig::default();
            c.analysis.bph = bph;
            let opened = LiveAnalyzer::from_log(log, c);
            for t in 1..=60 {
                for avg in [10.0, 30.0, 60.0] {
                    let r = opened.reading_at(t as f64, avg);
                    let heard =
                        r.watch_heard && r.listening.is_none() && r.rate_s_per_day.is_some();
                    let margin = if r.beats_used >= SHORT_FIT_BEATS {
                        FLOOR_RATE_MARGIN
                    } else {
                        FLOOR_SHORT_MARGIN
                    };
                    let wrong = r.bph != Some(28_800)
                        || r.rate_s_per_day
                            .is_none_or(|v| (v - SYNTH_RATE).abs() > margin);
                    if heard && wrong {
                        off.push(format!(
                            "{snr_db} dB seed {seed} {bph:?} {t} s/{avg} s: {:?} {:?} on {} beats",
                            r.bph, r.rate_s_per_day, r.beats_used
                        ));
                    }
                }
            }
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// Norm 120's case on #2836: a clean watch (16 dB, 24 s) after 1.25 to
/// 2.5 s of exact zeros was read as no watch (Auto guessed 72,000 bph),
/// where with no silence, or 1, 3, 4 or 5 s of it, it is read at +5.0 s/d.
#[test]
fn a_watch_after_a_short_digital_silence_is_heard() {
    let w = watch(24.0, 16.0, 1);
    for zeros_s in [0.0, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
        let mut samples = vec![0.0f32; (zeros_s * w.sample_rate as f64) as usize];
        samples.extend_from_slice(&w.samples);
        let audio = Audio {
            samples,
            sample_rate: w.sample_rate,
        };
        let s = analyze(&audio, &AnalysisConfig::default()).summary;
        assert!(s.watch_heard, "{zeros_s} s of zeros: {:?}", s.caveats);
        assert_eq!(s.bph, 28_800, "{zeros_s} s of zeros");
        let rate = s.rate_s_per_day.expect("a rate");
        assert!(
            (rate - SYNTH_RATE).abs() < 0.1,
            "{zeros_s} s of zeros: {rate}"
        );
    }
}
