//! A watch's sound late in a long run, read with the template its first
//! sound gave (#4616). The fixture `ym42_DU_65h_late.flac` is cut from the
//! corpus take ym42_DU_65h (CC0): the first 47 s of its first file, joined
//! to 48 s of its 57th, from 235 s in.

use timegrapher_core::audio::load;
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, BeatLog, StreamConfig};

/// Where the late sound starts in the fixture, seconds: at the end of the
/// first chunk.
const LATE_S: f64 = 47.0;

/// Left out after the join, seconds: the watch's phase steps there.
const JOIN_S: f64 = 3.0;

/// The late chunk reads as the same sound does alone: nearly every beat
/// found, and its rate. With the first chunk's template alone about a third
/// were found good, and no rate was read.
#[test]
fn a_long_runs_later_hours_keep_their_beats_and_their_rate() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ym42_DU_65h_late.flac");
    let a = load(&path).unwrap();
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(28_800);
    cfg.analysis.amplitude.lift_deg = 55.0;
    let from = (LATE_S * f64::from(a.sample_rate)) as usize;
    let run = analyze_samples(&a.samples, a.sample_rate, &cfg);
    let alone = analyze_samples(&a.samples[from..], a.sample_rate, &cfg);
    // The good beats of those due and the rate of a log from `at` on.
    let late = |log: &BeatLog, at: f64| {
        let beats = log.beats.iter().filter(|b| b.is_good() && b.time >= at);
        let m = session::measure(log, None, at, log.duration_s);
        (
            beats.count() as f64 / ((log.duration_s - at) * 8.0),
            m.rate_s_per_day.expect("a rate"),
        )
    };
    let (found, rate) = late(&run, LATE_S + JOIN_S);
    let (_, own_rate) = late(&alone, JOIN_S);
    assert!(found >= 0.98, "{found} of the beats due");
    assert!((rate - own_rate).abs() <= 0.3, "{rate}, alone {own_rate}");
}
