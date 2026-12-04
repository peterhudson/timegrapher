//! A watch that stops, as on a run-down, has no beats missing in the
//! quiet after it (#2856): the beats expected are counted to its last
//! beat, so 40 s of beats in 1:15 of sound are all found, not 53%:
//! read from the file, and live once the take is stopped.

use timegrapher_core::analysis::{analyze, AnalysisConfig};
use timegrapher_core::audio::Audio;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::Caveat;
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// A synthetic balance beating at +5 s/d for `beating_s`, then digital
/// zeros for `quiet_s`.
fn run_down(beating_s: f64, quiet_s: f64) -> Audio {
    let cfg = SynthConfig {
        duration_s: beating_s,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let zeros = (quiet_s * audio.sample_rate as f64) as usize;
    audio.samples.extend(std::iter::repeat_n(0.0, zeros));
    audio
}

fn missing(c: &[Caveat]) -> bool {
    c.iter().any(|c| matches!(c, Caveat::BeatsMissing { .. }))
}

#[test]
fn a_watch_that_stopped_has_no_beats_missing_after_it() {
    for bph in [None, Some(28_800)] {
        let a = analyze(
            &run_down(40.0, 35.0),
            &AnalysisConfig {
                bph,
                ..Default::default()
            },
        );
        let s = &a.summary;
        assert!(s.watch_heard, "{bph:?}");
        assert!(
            s.beats_found_fraction >= 0.95,
            "{bph:?}: {}",
            s.beats_found_fraction
        );
        assert!(!s.doubts.beats_missing, "{bph:?}");
        assert!(!missing(&s.caveats), "{bph:?}: {:?}", s.caveats);
    }
}

#[test]
fn a_watch_beating_to_the_end_counts_the_same() {
    let a = analyze(&run_down(40.0, 0.0), &AnalysisConfig::default());
    let s = &a.summary;
    assert!(
        (s.beats_found_fraction - 1.0).abs() < 0.01,
        "{}",
        s.beats_found_fraction
    );
    assert!(!missing(&s.caveats), "{:?}", s.caveats);
}

/// Live, stopped at the take's end (`at_whole_end`): the whole take's
/// beats are all found, as `analyze` finds them.
#[test]
fn a_stopped_live_take_has_no_beats_missing_after_the_watch() {
    let audio = run_down(40.0, 35.0);
    let analysis = AnalysisConfig::default();
    let mut l = LiveAnalyzer::new(
        audio.sample_rate,
        LiveConfig {
            analysis: analysis.clone(),
            ..Default::default()
        },
    );
    for c in audio.samples.chunks(4800) {
        l.push(c);
    }
    let end = l.duration_s();
    let log = analyze_samples(
        &audio.samples,
        audio.sample_rate,
        &StreamConfig {
            analysis,
            ..Default::default()
        },
    );
    let span = [(0.0, log.duration_s)];
    let whole = session::measure_together(&log, None, &[], &[], (&span, &span)).unwrap();
    assert!(!missing(&whole.caveats), "whole: {:?}", whole.caveats);
    let r = l.reading_at(end, end).at_whole_end(&whole, end);
    assert!(r.whole_take, "{r:?}");
    assert!(!missing(&r.caveats), "{:?}", r.caveats);
}
