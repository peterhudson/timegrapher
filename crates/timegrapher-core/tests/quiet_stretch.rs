//! A watch turned to a position where it sounds much quieter, in a take
//! read from its saved sound (#2921): each position is read on its own
//! typical beat, and noise after a watch is still no watch.

use std::path::PathBuf;
use timegrapher_core::breaks::with_jumps;
use timegrapher_core::session::{measure_with_breaks, Measurement};
use timegrapher_core::stream::{analyze_samples, BeatLog, StreamConfig};
use timegrapher_core::synth::{generate, Rng, SynthConfig};

const FS: u32 = 48_000;

fn watch(bph: u32, duration_s: f64, rate: f64, seed: u64) -> Vec<f32> {
    let cfg = SynthConfig {
        bph,
        duration_s,
        rate_s_per_day: rate,
        seed,
        ..Default::default()
    };
    generate(&cfg, |_| 270.0, |_| 0.0).samples
}

/// The log of `first` then `then` read as one sound at `bph`, and `then`'s
/// reading from 5 s after it starts.
fn read(bph: u32, first: &[f32], then: &[f32]) -> (BeatLog, Measurement) {
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(bph);
    let log = analyze_samples(&[first, then].concat(), FS, &cfg);
    let (from, to) = (first.len(), first.len() + then.len());
    let at = |n: usize| n as f64 / f64::from(FS);
    let breaks = with_jumps(vec![], &log.jumps);
    let m = measure_with_breaks(&log, None, &breaks, at(from) + 5.0, at(to));
    (log, m)
}

/// Every beat of a position of 20 s at a quarter of the loudness of the one
/// before it was found, and marked poor against the loud ones, so it had
/// no rate.
#[test]
fn a_position_much_quieter_than_the_one_before_it_is_read() {
    for (quiet, rate) in [(0.25, -60.0), (0.15, 40.0)] {
        let loud = watch(28_800, 25.0, 10.0, 1);
        let then: Vec<f32> = watch(28_800, 20.0, rate, 2)
            .iter()
            .map(|v| v * quiet)
            .collect();
        let (_, m) = read(28_800, &loud, &then);
        let got = m
            .rate_s_per_day
            .unwrap_or_else(|| panic!("{quiet}: no rate"));
        assert!((got - rate).abs() < 1.0, "{quiet}: {got} for {rate}");
        assert!(m.beats_fitted >= 115, "{quiet}: {} of 120", m.beats_fitted);
    }
}

/// `s` seconds of noise, each sample up to `level`.
fn noise(s: u32, level: f32, seed: u64) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let sample = |_| level * (2.0 * rng.next_f64() - 1.0) as f32;
    (0..s * FS).map(sample).collect()
}

/// Noise after a watch is taken away keeps no time, however quiet it is
/// beside the watch: no beat in it is good, and it has no rate.
#[test]
fn noise_after_a_watch_is_no_quiet_position() {
    for bph in [18_000, 28_800] {
        let first = watch(bph, 25.0, 10.0, 1);
        for seed in 0..3 {
            let (log, m) = read(bph, &first, &noise(20, 0.01, seed));
            assert!(!m.watch_heard && m.rate_s_per_day.is_none(), "{seed}");
            let good = log.beats.iter().filter(|b| b.time > 26.0 && b.is_good());
            assert_eq!(good.count(), 0, "{bph}, {seed}");
        }
    }
}

/// Two positions of one real watch, 25 s each, the second of another sound
/// and quieter: read after the first it has the rate it has read alone.
/// Runs where `TIMEGRAPHER_CORPUS` is set.
#[test]
fn a_real_watchs_next_position_reads_as_it_does_alone() {
    let Some(root) = std::env::var_os("TIMEGRAPHER_CORPUS").map(PathBuf::from) else {
        assert!(
            std::env::var_os("TIMEGRAPHER_REQUIRE_CORPUS").is_none(),
            "TIMEGRAPHER_CORPUS is not set"
        );
        eprintln!("SKIP the next position: TIMEGRAPHER_CORPUS not set");
        return;
    };
    let cut = |take: &str| {
        let path = root.join("takes").join(take).join("take_part01-001.flac");
        let a = timegrapher_core::audio::load(&path).unwrap();
        assert_eq!(a.sample_rate, FS);
        let at = |s: usize| s * FS as usize;
        a.samples[at(60)..at(85)].to_vec()
    };
    let (down, up) = (cut("ym42_DD_30min"), cut("ym42_DU_25min_newstand"));
    let rate = |first: &[f32]| {
        let (_, m) = read(28_800, first, &up);
        m.rate_s_per_day.expect("a rate")
    };
    let (after, alone) = (rate(&down), rate(&[]));
    assert!((after - alone).abs() < 1.0, "{after}, {alone} alone");
}
