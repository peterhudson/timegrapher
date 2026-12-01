//! A dropout in the sound reads as no rate (#2405, Norm's ruling on it).
//! A synthetic watch at +5 s/d, 28,800 bph, 30 dB, with the sound set to
//! zero for a while at 30 s: `analyze`, `long` (through the CLI's take
//! path, `longrun::read_take` with the beat log's jumps) and `session` each
//! read the no-gap rate within 0.1 s/d, with its sign. Before the fix,
//! `analyze` and `long` fitted one line across the pause and read a 5.003 s
//! dropout as −2.77 s/d. Every reader takes its cuts from
//! `clean::Cuts::fit_cuts`.

use timegrapher_core::analysis::{analyze, AnalysisConfig};
use timegrapher_core::audio::Audio;
use timegrapher_core::breaks::with_jumps;
use timegrapher_core::cores::on_every_core;
use timegrapher_core::longrun;
use timegrapher_core::longterm::LongConfig;
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

const BPH: u32 = 28_800;
const RATE: f64 = 5.0;
/// Norm's margin on #2405: every reader within 0.1 s/d of the no-gap rate.
const MARGIN: f64 = 0.1;

/// The issue's watch, with `gap_s` of zeros put in at 30 s (none at 0).
fn take(gap_s: f64) -> Audio {
    let mut audio = generate(
        &SynthConfig {
            bph: BPH,
            duration_s: 45.0,
            rate_s_per_day: RATE,
            snr_db: 30.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    let fs = audio.sample_rate as f64;
    let at = (30.0 * fs) as usize;
    let zeros = (gap_s * fs).round() as usize;
    audio
        .samples
        .splice(at..at, std::iter::repeat(0.0).take(zeros));
    audio
}

/// The rate each reader gives: analyze, long, session.
fn rates(audio: &Audio) -> [Option<f64>; 3] {
    let analysis = AnalysisConfig {
        bph: Some(BPH),
        ..Default::default()
    };
    let analyzed = analyze(audio, &analysis).summary.rate_s_per_day;
    let log = analyze_samples(
        &audio.samples,
        audio.sample_rate,
        &StreamConfig {
            analysis,
            ..Default::default()
        },
    );
    let breaks = with_jumps(vec![], &log.jumps);
    let long = longrun::read_take(
        &log,
        None,
        &breaks,
        false,
        Some(BPH),
        &LongConfig::default(),
    )
    .overall
    .map(|f| f.rate_s_per_day);
    let session = session::measure(&log, None, 0.0, log.duration_s).rate_s_per_day;
    [analyzed, long, session]
}

#[test]
fn a_dropout_reads_the_no_gap_rate_in_every_reader() {
    let no_gap = rates(&take(0.0));
    for r in no_gap {
        let r = r.expect("the no-gap take gives a rate");
        assert!((r - RATE).abs() < MARGIN, "no gap: {r}");
    }
    // 5.003 s (the issue's), 5.000 s (exactly 40 beats) and 2.503 s.
    let gaps = [5.003, 5.0, 2.503];
    let read = on_every_core(&gaps, |&gap| rates(&take(gap)));
    for (gap, got) in gaps.iter().zip(read) {
        for (reader, (r, base)) in ["analyze", "long", "session"]
            .iter()
            .zip(got.iter().zip(no_gap))
        {
            let (r, base) = (r.expect("a rate"), base.unwrap());
            assert!(
                (r - base).abs() < MARGIN && r.signum() == base.signum(),
                "{gap} s dropout, {reader}: {r:+.3} s/d against {base:+.3} with no gap"
            );
        }
    }
}
