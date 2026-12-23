//! `analyze`'s `overall.jitter_us` is how far single beats stray, the
//! median within 10 s windows, as its `jitter_us` is: never the scatter
//! about one line through the take, which holds the drift of the rate
//! (#3638, Norm 263).

use timegrapher_core::analysis::{reads_better, Summary};
use timegrapher_core::audio::Audio;
use timegrapher_core::cores::on_every_core;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::{analyze, AnalysisConfig};

/// `duration_s` of a watch at `bph` whose rate falls `falls` s/d over it.
fn watch(bph: u32, duration_s: f64, falls: f64, snr_db: f64) -> Audio {
    let cfg = SynthConfig {
        duration_s,
        bph,
        snr_db,
        ..Default::default()
    };
    generate(&cfg, |_| 270.0, |t| -falls * t / duration_s)
}

fn read(audio: &Audio, bph: u32) -> Summary {
    let cfg = AnalysisConfig {
        bph: Some(bph),
        ..Default::default()
    };
    analyze(audio, &cfg).summary
}

fn overall_jitter(s: &Summary) -> f64 {
    s.overall.expect("a fit").jitter_us
}

/// A falling rate leaves the figure where a steady watch has it, and of
/// two reads that keep every beat the one with less scatter wins, though
/// its rate falls more.
#[test]
fn a_falling_rate_is_not_jitter() {
    let takes = [
        (28_800, 0.0, 30.0),
        (28_800, 20.0, 30.0),
        (21_600, 19.0, 14.0),
    ];
    let reads = on_every_core(&takes, |&(bph, falls, snr_db)| {
        read(&watch(bph, 120.0, falls, snr_db), bph)
    });
    for s in &reads {
        assert_eq!(Some(overall_jitter(s)), s.jitter_us);
    }
    let [steady, falling, rough] = &reads[..] else {
        panic!("three reads");
    };
    let (a, b) = (overall_jitter(steady), overall_jitter(falling));
    assert!(b < 1.5 * a, "{b} µs falling, {a} µs steady");
    assert!(overall_jitter(rough) > 1.5 * b, "{}", overall_jitter(rough));
    assert!(reads_better(falling, rough) && !reads_better(rough, falling));
}
