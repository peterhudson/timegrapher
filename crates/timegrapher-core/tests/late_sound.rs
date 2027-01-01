//! A watch's sound late in a long run, read with the template its first
//! sound gave (#4616). The fixture `ym42_DU_65h_late.flac` is cut from the
//! corpus take ym42_DU_65h (CC0): the first 47 s of its first file, joined
//! to 48 s of its 57th, from 235 s in. `ym42_DU_65h_side.flac` is another
//! 47 s of the 57th, from 2,404 s in.

use timegrapher_core::audio::load;
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, BeatLog, StreamConfig};

/// Where the late sound starts in the fixture, seconds: at the end of the
/// first chunk.
const LATE_S: f64 = 47.0;

const FS: u32 = 48_000;

/// Left out after the join, seconds: the watch's phase steps there.
const JOIN_S: f64 = 3.0;

/// The late chunk reads as the same sound does alone: nearly every beat
/// found, and its rate. With the first chunk's template alone about a third
/// were found good, and no rate was read.
#[test]
fn a_long_runs_later_hours_keep_their_beats_and_their_rate() {
    let sound = fixture("late");
    let (first, late) = sound.split_at(late_at());
    reads_as_alone(first, late);
}

/// So does one whose one side is timed about 15 ms early with the first
/// chunk's template (#4655). Under half its beats were found good there,
/// and no beat error was read.
#[test]
fn a_long_runs_later_hours_keep_both_sides_on_their_drop() {
    let apart = reads_as_alone(&fixture("late")[..late_at()], &fixture("side"));
    assert!(apart[0].abs() > 0.3, "{apart:?}");
    let by = (apart[0].abs() - apart[1].abs()).abs();
    assert!(by <= 0.1, "ms from the drop, and alone: {apart:?}");
}

fn fixture(name: &str) -> Vec<f32> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/ym42_DU_65h_{name}.flac"));
    let a = load(&path).unwrap();
    assert_eq!(a.sample_rate, FS);
    a.samples
}

fn late_at() -> usize {
    (LATE_S * f64::from(FS)) as usize
}

/// `late` read after `first` has its beats and its rate as alone; its beat
/// error from the drop is given, and the one it has alone, ms.
fn reads_as_alone(first: &[f32], late: &[f32]) -> [f64; 2] {
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(28_800);
    cfg.analysis.amplitude.lift_deg = 55.0;
    let run = analyze_samples(&[first, late].concat(), FS, &cfg);
    let alone = analyze_samples(late, FS, &cfg);
    // The good beats of those due, the rate and the drop's beat error of a
    // log from `at` on.
    let read = |log: &BeatLog, at: f64| {
        let beats = log.beats.iter().filter(|b| b.is_good() && b.time >= at);
        let m = session::measure(log, None, at, log.duration_s);
        (
            beats.count() as f64 / ((log.duration_s - at) * 8.0),
            m.rate_s_per_day.expect("a rate"),
            m.beat_error_ms,
        )
    };
    let (found, rate, apart) = read(&run, LATE_S + JOIN_S);
    let (_, own_rate, own_apart) = read(&alone, JOIN_S);
    assert!(found >= 0.98, "{found} of the beats due");
    assert!((rate - own_rate).abs() <= 0.3, "{rate}, alone {own_rate}");
    [apart, own_apart].map(|ms| ms.expect("a beat error"))
}
