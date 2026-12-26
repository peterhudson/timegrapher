//! In a take of two or more stretches each one is read by itself, and only
//! if it holds 10 s after its Settle, less masked time: the same for
//! `session`'s entries and the app's table (Norm 263 on #3006).

use std::path::PathBuf;
use timegrapher_core::session::{
    self, Manifest, Measurement, Position, RecordingEntry, POSITION_MIN_S,
};
use timegrapher_core::stream::BeatLog;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::{self, EntryError, EntrySettings, Given, NoReading};

/// 130 s of a watch in a folder of its own named for `tag`.
fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-short-stop-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let c = SynthConfig {
        duration_s: 130.0,
        ..Default::default()
    };
    let audio = generate(&c, |_| 280.0, |_| 5.0);
    timegrapher_core::audio::write_wav(&d.join("take.wav"), &audio).unwrap();
    d
}

/// The stretch `from` to `to` in `position`, settled 20 s, `masked` out.
fn stop(position: &str, (from, to): (f64, f64), masked: &[[f64; 2]]) -> RecordingEntry {
    RecordingEntry {
        file: "take.wav".into(),
        position: Some(position.into()),
        start_s: Some(from),
        end_s: Some(to),
        settle_s: Some(20.0),
        masked: masked.to_vec(),
        ..Default::default()
    }
}

/// Each of `stops` as `session` reads it: its reading, or why it
/// has none; and the take's beats.
fn read(tag: &str, stops: Vec<RecordingEntry>) -> (Vec<Result<Measurement, String>>, BeatLog) {
    let dir = folder(tag);
    let m = Manifest {
        bph: Some(28_800),
        recordings: stops,
        ..Default::default()
    };
    let s = EntrySettings {
        stream: take::stream_settings(&m, None, Given::default()),
        card_clock: false,
        settle_s: None,
    };
    let each = (m.recordings.iter())
        .map(
            |e| match take::measure_entry(&dir, &m, e, &s, |_| Ok(None), |_| Ok(None)) {
                Ok(r) => Ok(r.measurement),
                Err(EntryError::NoReading(why @ NoReading::Short { .. })) => Err(why.to_string()),
                Err(e) => panic!("{e:?}"),
            },
        )
        .collect();
    let log =
        timegrapher_core::stream::analyze_file(&dir.join("take.wav"), &s.stream, |_| {}).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    (each, log)
}

/// The app's row for 6H, marked over `spans` in a take that has a stop of
/// Dial Up too: its seconds and reading.
fn row(log: &BeatLog, masked: &[(f64, f64)], spans: &[(f64, f64)]) -> (f64, Option<Measurement>) {
    let mut marked = vec![(Position::CH, 90.0, 115.0)];
    marked.extend(spans.iter().map(|s| (Position::H6, s.0, s.1)));
    let mut rows = session::position_rows(
        &[Position::H6],
        (log, None, &[], masked),
        &[],
        &marked,
        POSITION_MIN_S,
    );
    let row = rows.remove(0);
    (row.duration_s, row.measurement)
}

/// A stop ended 5 s after its Settle is left out, saying its seconds; so
/// is one of 9.9 s, and one of 14 s with 5 s masked. One of 10 s is read,
/// and one of 14 s with 4 s masked. The app's row agrees each time.
#[test]
fn a_stop_is_read_from_ten_seconds_after_its_settle() {
    let none: &[[f64; 2]] = &[];
    for (tag, held, masked, says) in [
        ("5", 5.0, none, Some("5 s")),
        ("9.9", 9.9, none, Some("9.9 s")),
        // Never "10 s", the least it misses.
        ("9.96", 9.96, none, Some("9.9 s")),
        ("10", 10.0, none, None),
        ("mask5", 14.0, &[[64.0, 69.0]], Some("9 s")),
        ("mask4", 14.0, &[[64.0, 68.0]], None),
    ] {
        let stops = vec![
            stop("DU", (0.0, 40.0), &[]),
            stop("6H", (40.0, 60.0 + held), masked),
        ];
        let (each, log) = read(tag, stops);
        assert!(each[0].is_ok(), "{tag}: Dial Up is read");
        let cut: Vec<(f64, f64)> = masked.iter().map(|m| (m[0], m[1])).collect();
        let (_, app) = row(&log, &cut, &[(60.0, 60.0 + held)]);
        assert_eq!(app.is_none(), says.is_some(), "{tag}: the app's row");
        match says {
            Some(s) => assert_eq!(
                each[1].as_ref().unwrap_err(),
                &format!("{s} measured after settling, 10 s needed"),
            ),
            None => assert!(each[1].is_ok(), "{tag}: {:?}", each[1]),
        }
    }
}

/// One stop visited twice for 6 s is not read, on either surface: the two
/// are never added up. After a visit of 60 s, one of 6 s changes nothing.
#[test]
fn two_short_visits_are_not_added_up() {
    let twice = vec![
        stop("6H", (0.0, 26.0), &[]),
        stop("DU", (26.0, 60.0), &[]),
        stop("6H", (60.0, 86.0), &[]),
    ];
    let (each, log) = read("twice", twice);
    assert!(
        each[0].is_err() && each[1].is_ok() && each[2].is_err(),
        "{each:?}"
    );
    let (held_s, twice) = row(&log, &[], &[(20.0, 26.0), (80.0, 86.0)]);
    assert!(held_s == 6.0 && twice.is_none(), "{held_s}: {twice:?}");
    let long = row(&log, &[], &[(20.0, 80.0)]);
    assert!(long.1.as_ref().is_some_and(|m| m.rate_s_per_day.is_some()));
    let both = row(&log, &[], &[(20.0, 80.0), (120.0, 126.0)]);
    assert_eq!(format!("{both:?}"), format!("{long:?}"), "to the bit");
}

/// A recording of its own, one stretch, is no test's stop: a short one
/// reads as it did.
#[test]
fn a_recording_of_its_own_is_read_short() {
    let (each, _) = read("alone", vec![stop("6H", (40.0, 65.0), &[])]);
    assert!(each[0].is_ok(), "{each:?}");
}

/// 9.9 s of seconds taken from a session file are a hair under 9.9, and
/// say 9.9 s, not 9.8 s (Norm 263 on #3606).
#[test]
fn a_short_stop_says_its_seconds_as_the_file_gives_them() {
    let measured_s = 244.2 - 229.3 - 5.0;
    assert!(measured_s < 9.9);
    let why = timegrapher_core::take::NoReading::Short {
        measured_s,
        length_s: 14.9,
    };
    assert_eq!(
        why.to_string(),
        "9.9 s measured after settling, 10 s needed"
    );
}
