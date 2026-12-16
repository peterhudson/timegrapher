//! Automatic rate inference with alternating beat intervals (#477).
//!
//! Each band reads every rate at beat errors 0 to 9 ms on seed 1 on every
//! pull request; seeds 477 and 991 run on main only, in the `_on_main`
//! twins (Norm on #3212).

use timegrapher_core::beats::STANDARD_BPH;
use timegrapher_core::cores::on_every_core;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::{analyze, AnalysisConfig};

/// Seed 1, read on every pull request.
const PR_SEEDS: &[u64] = &[1];

/// The sweep's other seeds, read on main only.
const MAIN_SEEDS: &[u64] = &[477, 991];

fn sweep(rates: impl Iterator<Item = u32>, seeds: &'static [u64]) {
    // Every (rate, seed, beat error) read is its own; they run side by
    // side and come back in this order.
    let cases: Vec<(u32, u64, u32)> = rates
        .flat_map(|bph| {
            seeds
                .iter()
                .flat_map(move |&seed| (0..=9).map(move |error| (bph, seed, error)))
        })
        .collect();
    let wrong: Vec<String> = on_every_core(&cases, |&(bph, seed, error)| {
        let audio = generate(
            &SynthConfig {
                duration_s: 30.0,
                bph,
                beat_error_ms: error as f64,
                rate_s_per_day: 5.0,
                seed,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let summary = analyze(&audio, &AnalysisConfig::default()).summary;
        (summary.bph != bph)
            .then(|| format!("seed {seed}, {bph} bph, {error} ms: heard {}", summary.bph))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn slower() -> impl Iterator<Item = u32> {
    STANDARD_BPH
        .into_iter()
        .filter(|&b| (18_000..28_800).contains(&b))
}

fn faster() -> impl Iterator<Item = u32> {
    STANDARD_BPH.into_iter().filter(|&b| b >= 28_800)
}

fn vintage() -> impl Iterator<Item = u32> {
    [12_000, 14_400, 17_280].into_iter()
}

#[test]
fn slower_standard_rates_keep_their_rate_with_large_beat_error() {
    sweep(slower(), PR_SEEDS);
}

#[test]
fn faster_standard_rates_keep_their_rate_with_large_beat_error() {
    sweep(faster(), PR_SEEDS);
}

#[test]
fn vintage_standard_rates_keep_their_rate_with_large_beat_error() {
    sweep(vintage(), PR_SEEDS);
}

#[test]
fn slower_standard_rates_keep_their_rate_with_large_beat_error_on_main() {
    sweep(slower(), MAIN_SEEDS);
}

#[test]
fn faster_standard_rates_keep_their_rate_with_large_beat_error_on_main() {
    sweep(faster(), MAIN_SEEDS);
}

#[test]
fn vintage_standard_rates_keep_their_rate_with_large_beat_error_on_main() {
    sweep(vintage(), MAIN_SEEDS);
}
