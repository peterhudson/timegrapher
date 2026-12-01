//! A dropout shorter than a pause still cuts the fit (#2739): beats are
//! numbered on across it by the nearest whole count, so where listening
//! stopped for part of a beat one fit straight across reads the phase step
//! as rate.
use timegrapher_core::{
    analysis::{analyze, AnalysisConfig},
    audio::Audio,
    beats::Beat,
    breaks::with_jumps,
    clean::{Cuts, COUNT_GAP_S, GAP_S},
    live::{LiveAnalyzer, LiveConfig},
    longrun,
    longterm::LongConfig,
    session,
    stream::{analyze_samples, StreamConfig},
    synth::{generate, SynthConfig},
    timing,
};

/// 45 s of a watch at +10.0 s/d, 28,800 bph, 30 dB, with `gap_s` of
/// digital silence put in at 30 s: its samples and sample rate.
fn with_dropout(gap_s: f64) -> (Vec<f32>, u32) {
    let cfg = SynthConfig {
        duration_s: 45.0,
        rate_s_per_day: 10.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 270.0, |_| 0.0);
    let at = (30.0 * f64::from(audio.sample_rate)) as usize;
    let silence = (gap_s * f64::from(audio.sample_rate)) as usize;
    let mut samples = audio.samples[..at].to_vec();
    samples.extend(std::iter::repeat_n(0.0f32, silence));
    samples.extend_from_slice(&audio.samples[at..]);
    (samples, audio.sample_rate)
}

/// [`with_dropout`] read whole by `session`, `analyze` and `long` (through
/// the CLI's take path, `longrun::read_take` with the log's jumps), each
/// on Auto: their rates, in that order.
fn rates(gap_s: f64) -> [f64; 3] {
    let (samples, sample_rate) = with_dropout(gap_s);
    let log = analyze_samples(&samples, sample_rate, &StreamConfig::default());
    let session = session::measure(&log, None, 0.0, log.duration_s).rate_s_per_day;
    let audio = Audio {
        samples,
        sample_rate,
    };
    let analyzed = analyze(&audio, &AnalysisConfig::default())
        .summary
        .rate_s_per_day;
    let breaks = with_jumps(vec![], &log.jumps);
    let long = longrun::read_take(&log, None, &breaks, false, None, &LongConfig::default())
        .overall
        .map(|f| f.rate_s_per_day);
    [session, analyzed, long].map(|r| r.expect("a rate"))
}

/// Live listening restarts its run after the dropout: pushed in 0.1 s
/// blocks, every 10 s reading given from 33 s on is within 3 s/d of the
/// watch's rate, and from 38 s on (8 s after the restart) within 0.1,
/// where one run across the 3 ms step read −10.7 to −33.5 from 33 to 39 s.
/// Just after the restart the run holds a few beats and reads loosely.
#[test]
fn live_reads_the_watch_rate_after_a_short_dropout() {
    let (samples, sample_rate) = with_dropout(1.503);
    let mut live = LiveAnalyzer::new(sample_rate, LiveConfig::default());
    let second = sample_rate as usize;
    for (s, chunk) in samples.chunks(second).enumerate() {
        for block in chunk.chunks(second / 10) {
            live.push(block);
        }
        let t = s + 1;
        if !(33..=45).contains(&t) {
            continue;
        }
        let rate = live.reading(10.0).rate_s_per_day;
        let within = if t >= 38 { 0.1 } else { 3.0 };
        assert!(
            rate.is_none_or(|r| (r - 10.0).abs() < within),
            "at {t} s the 10 s reading is {rate:?}"
        );
        if t >= 38 {
            assert!(rate.is_some(), "at {t} s no 10 s reading");
        }
    }
}

/// Every reader of a saved take (#2429): `session`, `analyze` and `long`
/// each read the watch's +10.0 s/d within 0.1 across the dropout, as with
/// none (#2405 brought `analyze` and `long` onto `Cuts::fit_cuts`).
#[test]
fn a_dropout_shorter_than_a_pause_reads_the_no_gap_rate() {
    let readers = ["session", "analyze", "long"];
    let [clean, ..] = rates(0.0);
    for (reader, rate) in readers.iter().zip(rates(0.0)) {
        assert!((rate - 10.0).abs() < 0.1, "no gap, {reader}: {rate}");
    }
    // 1.003 s and 1.503 s leave a step of about 3 ms, under the jump
    // search's 4 ms; 2.503 s is a pause.
    for gap in [1.003, 1.503, 2.503] {
        for (reader, rate) in readers.iter().zip(rates(gap)) {
            assert!(
                (rate - clean).abs() < 0.1 && (rate - 10.0).abs() < 0.1,
                "{gap} s dropout, {reader}: {rate:+.3} s/d against {clean:+.3}"
            );
        }
    }
}

fn beat(time: f64, quality: f32) -> Beat {
    Beat {
        index: 0,
        time,
        quality,
    }
}

#[test]
fn the_count_is_cut_after_more_than_count_gap_s_with_no_good_beat() {
    const { assert!(COUNT_GAP_S < GAP_S) };
    let cuts = Cuts::none();
    let at = COUNT_GAP_S + 0.001;
    let found = cuts.fit_cuts(&[beat(0.0, 1.0), beat(at, 1.0)]);
    assert_eq!(found.len(), 1);
    assert!(found[0] > 0.0 && found[0] < at, "{found:?}");
    assert!(cuts
        .fit_cuts(&[beat(0.0, 1.0), beat(COUNT_GAP_S, 1.0)])
        .is_empty());
    // Poor beats found in the noise do not bridge it, as they bridge no
    // fit (the fit times from good beats alone).
    let bridged = [
        beat(0.0, 1.0),
        beat(0.4, 0.1),
        beat(0.8, 0.1),
        beat(at, 1.0),
    ];
    assert_eq!(cuts.fit_cuts(&bridged).len(), 1);
}

/// The fit over cut beats: a run with a 3 ms step after 1.5 s with no
/// beat reads its own rate, where one fit across reads the step.
#[test]
fn a_step_across_a_short_dropout_is_not_read_as_rate() {
    let period = timing::period_s(0.125, 10.0);
    let mut beats: Vec<Beat> = (0..240)
        .map(|i| Beat {
            index: i,
            time: i as f64 * period,
            quality: 1.0,
        })
        .collect();
    let resume = beats.last().unwrap().time + 13.0 * period + 0.003;
    beats.extend((0..120).map(|i| Beat {
        index: 252 + i,
        time: resume + i as f64 * period,
        quality: 1.0,
    }));
    let across = timing::fit(&beats, 28_800).unwrap().rate_s_per_day;
    assert!(
        (across - 10.0).abs() > 1.0,
        "the step is read as rate: {across}"
    );
    let cut = Cuts::none().fit_cuts(&beats);
    let rate = timing::fit_pieces(&beats, 28_800, &cut)
        .unwrap()
        .rate_s_per_day;
    assert!((rate - 10.0).abs() < 1e-6, "{rate}");
}
