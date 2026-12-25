//! A dropout in the sound reads as no rate (#2405, Norm's ruling on it).
//! A synthetic watch at +5 s/d, 28,800 bph, 30 dB, with the sound set to
//! zero for a while at 30 s: `analyze`, `long` (through the CLI's take
//! path, `longrun::read_take` with the beat log's jumps) and `session` each
//! read the no-gap rate within 0.1 s/d, with its sign. Before the fix,
//! `analyze` and `long` fitted one line across the pause and read a 5.003 s
//! dropout as −2.77 s/d. Every reader takes its cuts from
//! `clean::Cuts::fit_cuts`.

use timegrapher_core::analysis::{analyze, lock_rate_of, AnalysisConfig};
use timegrapher_core::audio::Audio;
use timegrapher_core::beats::Beat;
use timegrapher_core::breaks::with_jumps;
use timegrapher_core::cores::on_every_core;
use timegrapher_core::longrun;
use timegrapher_core::longterm::LongConfig;
use timegrapher_core::measure::Caveat;
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, BeatLog, StreamConfig};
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
        .splice(at..at, std::iter::repeat_n(0.0, zeros));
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

/// The largest timing residual of the good beats, s.
fn widest(residuals: impl Iterator<Item = f64>) -> f64 {
    residuals
        .filter(|r| r.is_finite())
        .fold(0.0, |m, r| m.max(r.abs()))
}

/// The timing residuals restart from each piece's own fit after a pause:
/// on the issue's 5.003 s dropout, whose phase step (3 ms, under
/// `beats::JUMP_S`) a line across the pause would take in, no residual of
/// `analyze` nor any cell of `long`'s timing grid reaches 0.5 ms.
#[test]
fn residuals_start_again_after_a_pause() {
    let audio = take(5.003);
    let analysis = AnalysisConfig {
        bph: Some(BPH),
        ..Default::default()
    };
    let a = analyze(&audio, &analysis);
    let r = widest(a.residuals.iter().copied());
    assert!(r < 5e-4, "analyze: a residual of {:.2} ms", r * 1e3);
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
    );
    let g = widest(long.timing.grid.y.iter().copied());
    assert!(g < 5e-4, "long: a grid cell of {:.2} ms", g * 1e3);
}

/// `seconds` of beats at 28,800 bph from `start` s, numbered from `first`,
/// at `rate` s/d, the even ones `error_ms / 2` late and the odd ones as
/// early.
fn run(start: f64, first: i64, seconds: f64, rate: f64, error_ms: f64) -> Vec<Beat> {
    let period = timegrapher_core::timing::period_s(0.125, rate);
    (0..(seconds * 8.0) as i64)
        .map(|i| {
            let index = first + i;
            let side = if index % 2 == 0 { 1.0 } else { -1.0 };
            Beat {
                index,
                time: start + i as f64 * period + side * error_ms / 2000.0,
                quality: 1.0,
            }
        })
        .collect()
}

fn log(beats: Vec<Beat>, jumps: Vec<f64>) -> BeatLog {
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: beats.last().unwrap().time + 0.125,
        bph: BPH,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps,
        sided: vec![],
        by_count: vec![],
        snippets: vec![],
        sound_answers: Vec::new(),
    }
}

/// A beat error whose sign turns over across a pause of 5 s that no break
/// lists: `long` gives it as a size and Steadiness's
/// `longrun::beat_error_turns` says it turned, as across a listed break.
#[test]
fn the_beat_error_turns_across_a_pause_no_break_lists() {
    let mut beats = run(0.0, 0, 30.0, 0.0, 0.4);
    beats.extend(run(35.0, 280, 30.0, 0.0, -0.4));
    let log = log(beats, vec![]);
    assert!(longrun::beat_error_turns(&log, None, &[]));
    let long = longrun::read_take(&log, None, &[], false, Some(BPH), &LongConfig::default());
    assert!(
        long.caveats.contains(&Caveat::BeatErrorAsSize),
        "{:?}",
        long.caveats
    );
}

/// The lock's rate, over the first `beats::GUESS_SPAN_S` of beats
/// (`analysis::lock_rate_of`), is cut where the headline is: at a pause of
/// 2.5 s that leaves a 3 ms phase step (under `beats::JUMP_S`, so no jump),
/// and at a listed jump with a 5 ms step and no pause. Each reads the
/// watch's +10 s/d; a fit across either reads hundreds of s/d off.
#[test]
fn the_lock_rate_is_cut_at_a_pause_and_at_a_jump() {
    let rate = 10.0;
    let period = timegrapher_core::timing::period_s(0.125, rate);
    // 4 s of beats, then a pause of 20 beats and 3 ms.
    let mut paused = run(0.0, 0, 4.0, rate, 0.0);
    paused.extend(run(52.0 * period + 0.003, 52, 20.0, rate, 0.0));
    // 5 s of beats, then the next beat 5 ms late with no pause, a jump.
    let mut jumped = run(0.0, 0, 5.0, rate, 0.0);
    let at = 40.0 * period + 0.005;
    jumped.extend(run(at, 40, 20.0, rate, 0.0));
    for (what, log) in [
        ("pause", log(paused, vec![])),
        ("jump", log(jumped, vec![at])),
    ] {
        let r = lock_rate_of(&log).expect("a lock rate");
        assert!((r - rate).abs() < 0.5, "{what}: lock rate {r:+.2} s/d");
    }
}
