//! No timing scatter of half a beat or more is stated as a figure (Norm
//! on #2117): an opened take of a watch that has stopped read "No regular
//! beat found (timing scatter 461.9 ms)" at Average Over 10 s, longer than
//! a beat. The peaks it found came every ~49 ms, then every ~125 ms, and a
//! window across the change fits one line through both spacings: its
//! residuals measure the miscount, not timing. Runs on the corpus where
//! `TIMEGRAPHER_CORPUS` is set.

use std::path::PathBuf;
use timegrapher_core::analysis::AnalysisConfig;
use timegrapher_core::beats::{
    no_regular_beat_text, timing_scatter_fraction, NO_BEAT_KEPT_TEXT, SCATTER_STATED_MAX_FRACTION,
    STANDARD_BPH,
};
use timegrapher_core::live::{LiveAnalyzer, LiveConfig, AVERAGES};
use timegrapher_core::measure::{no_watch_reason_in, no_watch_text, NoWatchReason};
use timegrapher_core::stream::{analyze_file, BeatLog, StreamConfig};

/// The sentence as it was before the bound: every scatter stated.
fn unbounded(jitter_us: Option<f64>, bph_set: Option<u32>) -> String {
    let j = jitter_us.filter(|j| j.is_finite());
    no_regular_beat_text(j, bph_set.and_then(|b| timing_scatter_fraction(j, b)))
}

/// Half a beat, µs, at `bph_set` or, on Auto, at the slowest standard rate.
fn half_beat_us(bph_set: Option<u32>) -> f64 {
    let bph = bph_set.unwrap_or(*STANDARD_BPH.iter().min().unwrap());
    SCATTER_STATED_MAX_FRACTION * 3.6e9 / bph as f64
}

#[test]
fn the_bound_is_half_a_beat_at_the_rate_set_or_at_every_rate() {
    let at = |j: f64, bph| no_watch_text(NoWatchReason::Scatter, Some(j), bph);
    // 28,800 bph: a beat is 125 ms.
    assert_eq!(
        at(62_400.0, Some(28_800)),
        "No regular beat found (timing scatter 62.4 ms, 49.9% of a beat)"
    );
    assert_eq!(
        NO_BEAT_KEPT_TEXT,
        "No regular beat found (the beats found are too scattered to time)"
    );
    assert_eq!(at(62_500.0, Some(28_800)), NO_BEAT_KEPT_TEXT);
    assert_eq!(at(461_900.0, Some(28_800)), NO_BEAT_KEPT_TEXT);
    // Auto: half a beat at 12,000 bph, the slowest, is 150 ms.
    assert_eq!(
        at(149_900.0, None),
        "No regular beat found (timing scatter 149.9 ms)"
    );
    assert_eq!(at(150_000.0, None), NO_BEAT_KEPT_TEXT);
    assert_eq!(at(461_900.0, None), NO_BEAT_KEPT_TEXT);
    // Under the bound the sentence is as before; with no scatter too.
    assert_eq!(
        at(8_600.0, Some(28_800)),
        unbounded(Some(8_600.0), Some(28_800))
    );
    assert_eq!(
        no_watch_text(NoWatchReason::Scatter, None, Some(28_800)),
        unbounded(None, Some(28_800))
    );
}

/// The takes: the watch's last minute and the sound after it stopped,
/// and the empty stand.
const FILES: [(&str, &str); 4] = [
    ("ym42_DU_65h_excerpt_dying", "take_part01-004.flac"),
    ("ym42_DU_65h_excerpt_dying", "take_part01-005.flac"),
    ("ym42_DU_65h_excerpt_emptystand", "take_part01-001.flac"),
    ("ym42_DU_65h_excerpt_emptystand", "take_part01-002.flac"),
];

fn opened(root: &std::path::Path, take: &str, file: &str, bph: Option<u32>) -> BeatLog {
    let cfg = StreamConfig {
        analysis: AnalysisConfig {
            bph,
            ..Default::default()
        },
        ..Default::default()
    };
    analyze_file(&root.join("takes").join(take).join(file), &cfg, |_| {}).unwrap()
}

/// Opened at its rate set (28,800, as its take says) and on Auto, at every
/// Average Over and every second: no figure stated at half a beat or more,
/// and every other no-watch sentence as before. File 005 at 10 s states
/// 461.9 ms on main (Shane on #2117).
#[test]
fn an_opened_take_states_no_scatter_of_half_a_beat_or_more() {
    let Some(root) = std::env::var_os("TIMEGRAPHER_CORPUS").map(PathBuf::from) else {
        assert!(
            std::env::var_os("TIMEGRAPHER_REQUIRE_CORPUS").is_none(),
            "TIMEGRAPHER_CORPUS is not set"
        );
        eprintln!("SKIP scatter stated: TIMEGRAPHER_CORPUS not set");
        return;
    };
    for (take, file) in FILES {
        for bph in [Some(28_800), None] {
            let log = opened(&root, take, file, bph);
            let cfg = LiveConfig {
                analysis: AnalysisConfig {
                    bph,
                    ..Default::default()
                },
                ..Default::default()
            };
            let live = LiveAnalyzer::from_log(log.clone(), cfg);
            let (mut said, mut withheld) = (0, 0);
            for average_s in AVERAGES {
                for t in 1..=log.duration_s.floor() as u32 {
                    let r = live.reading_at(t as f64, average_s);
                    let Some(reason) = no_watch_reason_in(&r.caveats) else {
                        continue;
                    };
                    let text = no_watch_text(reason, r.jitter_us, r.bph_set);
                    let at = format!("{take}/{file} {bph:?} at {t} s, Average {average_s} s");
                    if reason != NoWatchReason::Scatter {
                        continue;
                    }
                    said += 1;
                    match r.jitter_us.filter(|j| j.is_finite()) {
                        Some(j) if j >= half_beat_us(r.bph_set) => {
                            withheld += 1;
                            assert_eq!(text, NO_BEAT_KEPT_TEXT, "{at}");
                        }
                        j => assert_eq!(text, unbounded(j, r.bph_set), "{at}"),
                    }
                }
            }
            eprintln!("{take}/{file} {bph:?}: {said} no-watch readings, {withheld} withheld");
            assert!(said > 0, "{take}/{file}: no no-watch reading");
        }
    }
}
