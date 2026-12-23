//! A take Stopped within a second or two, whose clock log is too short to
//! fit (#2334).

use std::path::Path;
use timegrapher_core::clock::{self, ClockError, ClockFit};
use timegrapher_core::recorder::CLOCK_EARLY_S;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::{clock, open_files, read_clock, ClockFrom, EntrySettings};

/// Two clock log lines a second apart, the card on time.
fn two_lines() -> String {
    "unix_s,frames\n1790000000.0,0\n1790000001.0,48000\n".to_string()
}

/// A take Stopped within a second or two has two clock lines, too few to
/// fit: it reads on the card's clock, as one with no log, and opens with
/// no fault. Over a longer take, two lines are a fault.
#[test]
fn a_take_too_short_for_its_clock_log_reads_on_the_card_clock() {
    let two = two_lines();
    let pairs = clock::parse_log(&two, 48_000, 2).unwrap();
    assert!(matches!(
        ClockFit::for_rates(&pairs),
        Err(ClockError::TooFewPoints(2))
    ));
    for usb in [None, Some(12.0)] {
        for short in [0.3, 1.0, CLOCK_EARLY_S] {
            let fit = clock(Some(&two), 48_000, 2, usb, None, short);
            assert!(fit.unwrap().is_none(), "{usb:?} at {short} s");
        }
        let long = clock(Some(&two), 48_000, 2, usb, None, CLOCK_EARLY_S + 0.5);
        assert_eq!(
            long.unwrap_err(),
            "clock log has 2 usable entries; need 3",
            "{usb:?}"
        );
    }
    let read = read_clock(
        (Some(&two), Some(Path::new("/somewhere/clock.csv"))),
        (48_000, 2),
        1.0,
        || Ok(None),
        || Ok(None),
    )
    .unwrap();
    assert!(read.fit.is_none() && read.from.is_none() && read.source.is_none());
}

/// Such a take from an input with a known correction reads on that, as one
/// with no log does, and its source names no log (#3623).
#[test]
fn a_take_too_short_for_its_clock_log_takes_a_known_correction() {
    let two = two_lines();
    let read = read_clock(
        (Some(&two), Some(Path::new("take/clock.csv"))),
        (48_000, 2),
        1.0,
        || Ok(None),
        || Ok(Some((-20.0, "stored".into()))),
    )
    .unwrap();
    assert!(read.fit.unwrap().corrects());
    assert_eq!(read.from, Some(ClockFrom::Correction));
    assert_eq!(read.ppm, Some(-20.0));
    assert_eq!(read.source.as_deref(), Some("stored"));
    let fit = clock(Some(&two), 48_000, 2, None, Some(-20.0), 1.0).unwrap();
    assert_eq!(fit.unwrap().ppm, -20.0);
}

/// Whether a known correction is wanted is judged once the take's own
/// breaks are on its clock (#3623): a break it lists can leave a log that
/// passed unsure, and the reverse, and then the rate, its source and what
/// the log measured all follow the last fit.
#[test]
fn an_opened_take_judges_its_clock_log_after_its_listed_breaks() {
    let dir = std::env::temp_dir().join(format!("tg-judged-breaks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = SynthConfig {
        duration_s: 200.0,
        ..SynthConfig::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let wav = dir.join("audio-001.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let log = dir.join("clock.csv");
    // 20 lines, 10 s apart, each late by `late` seconds.
    let lines = |late: &dyn Fn(usize) -> f64| {
        let mut text = String::from("audio_s,unix_s\n");
        for i in 0..20 {
            let at = 10.0 * i as f64;
            text += &format!("{at},{:.6}\n", 1_790_000_000.0 + at + late(i));
        }
        text
    };
    let corrects = |text: &str| {
        let pairs = clock::parse_log(text, audio.sample_rate, 2).unwrap();
        ClockFit::for_rates(&pairs).unwrap().corrects()
    };
    let open = |text: &str, breaks: &str| {
        std::fs::write(&log, text).unwrap();
        let json = format!(
            r#"{{"segments": ["audio-001.wav"], "breaks": [{breaks}], "duration_s": 200}}"#
        );
        std::fs::write(dir.join("session.json"), json).unwrap();
        let s = EntrySettings {
            stream: Default::default(),
            card_clock: false,
            settle_s: None,
        };
        let known = |_: &Path| Ok(Some((-20.0, "stored".to_string())));
        let files = [wav.clone()];
        open_files(&files, Some(&log), &s, |_| Ok(None), known, |_, _| {}).unwrap()
    };
    let short_break = r#"{"audio_s": 95.0, "gap_s": 0.0}"#;

    // 4 ms either way, line by line: sure as one line, not as two halves.
    let jitter = lines(&|i| if i % 2 == 0 { 0.004 } else { -0.004 });
    assert!(corrects(&jitter));
    let whole = open(&jitter, "");
    assert_eq!(whole.clock_from, Some(ClockFrom::Log));
    assert_eq!(whole.clock_ppm, None);
    let cut = open(&jitter, short_break);
    assert_eq!(cut.clock_from, Some(ClockFrom::LogRatedByCorrection));
    assert_eq!(cut.clock_ppm, Some(-20.0));
    assert_eq!(
        cut.clock_source.as_deref(),
        Some("stored; clock log clock.csv for its breaks")
    );
    let fit = cut.clock.unwrap();
    assert!(fit.corrects());
    assert_eq!(fit.ppm, -20.0);
    assert_eq!(fit.withheld.unwrap().reason, "unsure");

    // A step of 0.2 s there: unsure as one line, sure once it is cut.
    let stepped = lines(&|i| if i < 10 { 0.0 } else { 0.2 });
    assert!(!corrects(&stepped));
    let whole = open(&stepped, "");
    assert_eq!(whole.clock_from, Some(ClockFrom::LogRatedByCorrection));
    let cut = open(&stepped, short_break);
    assert_eq!(cut.clock_from, Some(ClockFrom::Log));
    assert_eq!(cut.clock_ppm, None);
    let fit = cut.clock.unwrap();
    assert!(fit.withheld.is_none() && fit.ppm.abs() < 1.0, "{fit:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}
