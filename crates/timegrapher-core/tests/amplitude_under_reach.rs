//! A swing under what the unlock search reaches gives no amplitude, never
//! a high one (#2874).
//!
//! The long unlock search reaches the unlock down to 100° × lift / 70
//! (`amplitude::min_amplitude_deg`, 74.3° at a 52° lift). Under that the
//! unlock lies before the search, and the search took the next sound, the
//! impulse: a synthetic 65° watch read 116° with ± 1° and no caveat. Where
//! both sides hold a sound before the search, apart from the one the
//! search took and agreeing with each other, the sides are read from those
//! sounds, which the gate culls: no amplitude, and the out-of-range
//! caveat.

use std::path::PathBuf;
use timegrapher_core::analysis::analyze;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::Caveat;
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

fn audio(bph: u32, amplitude_deg: f64) -> timegrapher_core::audio::Audio {
    let cfg = SynthConfig {
        duration_s: 40.0,
        bph,
        ..Default::default()
    };
    generate(&cfg, |_| amplitude_deg, |_| 0.0)
}

fn stream_cfg(bph: u32) -> StreamConfig {
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(bph);
    cfg
}

fn out_of_range(caveats: &[Caveat]) -> bool {
    caveats
        .iter()
        .any(|c| matches!(c, Caveat::AmplitudeOutOfRange { .. }))
}

/// The amplitude the saved take's reading, `analyze` and live give for a
/// synthetic watch at `bph` swinging `amplitude_deg` at the default 52°
/// lift, and whether each says the amplitude is out of range.
fn readings(bph: u32, amplitude_deg: f64) -> [(&'static str, Option<f64>, bool); 3] {
    let a = audio(bph, amplitude_deg);
    let cfg = stream_cfg(bph);
    let log = analyze_samples(&a.samples, a.sample_rate, &cfg);
    let m = session::measure(&log, None, 0.0, log.duration_s);
    let s = analyze(&a, &cfg.analysis).summary;
    let live = LiveConfig {
        analysis: cfg.analysis.clone(),
        ..Default::default()
    };
    let r = LiveAnalyzer::from_log(log, live).reading(20.0);
    [
        ("session", m.amplitude_deg, out_of_range(&m.caveats)),
        ("analyze", s.amplitude_deg, out_of_range(&s.caveats)),
        ("live", r.amplitude_deg, out_of_range(&r.caveats)),
    ]
}

/// Swings under the search's reach (74.3° at 52°) read 107° to 121° on
/// main at 28,800 bph, and alike at other rates: now every reader gives
/// none and says it is out of range.
#[test]
fn a_swing_under_the_search_s_reach_gives_no_amplitude() {
    for (bph, amp) in [
        (28_800, 60.0),
        (28_800, 65.0),
        (28_800, 68.0),
        (28_800, 72.0),
        (18_000, 65.0),
        (36_000, 65.0),
    ] {
        for (who, read, said) in readings(bph, amp) {
            assert_eq!(read, None, "{who}: {bph} bph at {amp}°");
            assert!(said, "{who}: {bph} bph at {amp}° says out of range");
        }
    }
}

/// Just over the reach, and well over it, the reading is the swing, and
/// nothing is said of a range.
#[test]
fn a_swing_within_the_search_s_reach_reads_as_before() {
    for (bph, amp) in [
        (28_800, 76.0),
        (28_800, 90.0),
        (18_000, 76.0),
        (36_000, 76.0),
    ] {
        for (who, read, said) in readings(bph, amp) {
            let read = read.unwrap_or_else(|| panic!("{who}: {bph} bph at {amp}°"));
            assert!(
                (read - amp).abs() < 1.0,
                "{who}: {bph} bph at {amp}°: {read}"
            );
            assert!(!said, "{who}: {bph} bph at {amp}°");
        }
    }
}

/// A real near-stop take: the Yacht-Master's last 40 min, lift 55°, whose
/// first 10 min swing about 80° to 88°, at the reach (78.6°). Its Tick
/// holds a faint second sound about 38 ms before the drop, before the
/// search, where its Tock holds none: one side alone is not taken for the
/// unlock, so both sides keep their reading. Runs where
/// `TIMEGRAPHER_CORPUS` is set.
#[test]
fn a_sound_before_the_search_on_one_side_alone_keeps_the_reading() {
    let Some(root) = std::env::var_os("TIMEGRAPHER_CORPUS").map(PathBuf::from) else {
        assert!(
            std::env::var_os("TIMEGRAPHER_REQUIRE_CORPUS").is_none(),
            "TIMEGRAPHER_CORPUS is not set"
        );
        eprintln!("SKIP one side before the search: TIMEGRAPHER_CORPUS not set");
        return;
    };
    let path = root
        .join("takes")
        .join("ym42_DU_65h_excerpt_dying")
        .join("take_part01-001.flac");
    let mut a = timegrapher_core::audio::load(&path).unwrap();
    a.samples.truncate(120 * a.sample_rate as usize);
    let mut cfg = stream_cfg(28_800);
    cfg.analysis.amplitude.lift_deg = 55.0;
    let log = analyze_samples(&a.samples, a.sample_rate, &cfg);
    let two_sided = log
        .amplitude_windows
        .iter()
        .filter(|w| w.even_deg.is_some() && w.odd_deg.is_some())
        .count();
    let m = session::measure(&log, None, 0.0, log.duration_s);
    let read = m.amplitude_deg.expect("an amplitude");
    assert!((78.0..92.0).contains(&read), "{read}");
    assert!(two_sided >= 20, "{two_sided} windows read both sides");
}
