//! A watch beating at another rate than the one it is read at is no
//! watch at that rate, though every few places of the grid hold one of
//! its beats (#2656, #2843); a rate set far from the watch's says the
//! rate heard on a take's reading too (#2338).

use std::path::{Path, PathBuf};
use timegrapher_core::analysis::AnalysisConfig;
use timegrapher_core::audio::{write_wav, Audio};
use timegrapher_core::measure::{no_watch_reason_in, Caveat, NoWatchReason};
use timegrapher_core::session::{self, Manifest, RecordingEntry};
use timegrapher_core::stream::{analyze_file, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::{self, EntrySettings, Given};

/// A synth watch at `bph`, `snr_db`, its noise from `seed`, `duration_s`
/// long, running `rate` s/d.
fn watch(bph: u32, snr_db: f64, seed: u64, duration_s: f64, rate: f64) -> Audio {
    let c = SynthConfig {
        duration_s,
        bph,
        snr_db,
        seed,
        rate_s_per_day: rate,
        ..Default::default()
    };
    generate(&c, |_| 280.0, |_| 0.0)
}

/// A folder of its own for `tag`, empty.
fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-skipped-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `audio` read at the set rate `bph` from 5 s to its end, as a take's
/// reading reads it.
fn read_at(audio: &Audio, bph: u32, tag: &str) -> session::Measurement {
    let dir = folder(tag);
    let p = dir.join("take.wav");
    write_wav(&p, audio).unwrap();
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(bph);
    let log = analyze_file(&p, &cfg, |_| {}).unwrap();
    let mut m = session::measure(&log, None, 5.0, log.duration_s);
    m.judge_lock(Some(bph), &log);
    std::fs::remove_dir_all(&dir).ok();
    m
}

/// A watch read at another standard rate whose grid every few places
/// holds one of its beats (Norm 66 on #2656: 3:4, 4:5 and 4:3) is no
/// watch at that rate: the beats skip places, so no rate, amplitude or
/// beat error is given. Before, 21,600 read at a set 28,800 was heard as
/// a watch at +5 s/d with a beat error from every fourth place.
#[test]
fn a_watch_read_at_another_standard_rate_is_no_watch() {
    for (bph, set) in [(21_600, 28_800), (14_400, 18_000), (28_800, 21_600)] {
        let m = read_at(
            &watch(bph, 26.0, 1, 60.0, 5.0),
            set,
            &format!("{bph}-{set}"),
        );
        assert!(!m.watch_heard, "{bph} read at {set}");
        assert_eq!(
            no_watch_reason_in(&m.caveats),
            Some(NoWatchReason::SkipsPlaces),
            "{bph} read at {set}"
        );
        assert_eq!(
            (m.rate_s_per_day, m.beat_error_ms, m.amplitude_deg),
            (None, None, None),
            "{bph} read at {set}"
        );
        // `analyze` gives the same verdict on the same sound.
        let cfg = AnalysisConfig {
            bph: Some(set),
            ..Default::default()
        };
        let a = timegrapher_core::analysis::analyze(&watch(bph, 26.0, 1, 60.0, 5.0), &cfg);
        assert!(!a.summary.watch_heard, "analyze: {bph} read at {set}");
    }
}

/// The same watches read at their own rate, set or on Auto, and across
/// the signal levels a watch is heard at, skip no place: the rule moves
/// no reading of a watch at the rate it is read at.
#[test]
fn a_watch_read_at_its_own_rate_skips_no_place() {
    for bph in [14_400, 18_000, 21_600, 28_800, 36_000] {
        for snr_db in [12.0, 30.0] {
            let m = read_at(
                &watch(bph, snr_db, 2, 40.0, 5.0),
                bph,
                &format!("own-{bph}-{snr_db}"),
            );
            assert!(m.watch_heard, "{bph} at {snr_db} dB");
            assert!(m.rate_s_per_day.is_some(), "{bph} at {snr_db} dB");
        }
    }
}

/// A Positions Test take on Auto whose Dial Up is a 28,800 watch and
/// whose Crown Up is a 21,600 one at 13 to 16 dB (Walter 137 on #2843):
/// Crown Up gives no figures and names the rate heard, as #2448 does for
/// a position with no watch at the take's rate. Before, at 15 and 16 dB
/// it read +4.9 s/d with a 12.50 ms beat error (one 28,800 half-period).
#[test]
fn a_position_at_another_rate_names_the_rate_heard() {
    for snr_db in [13.0, 15.0, 16.0] {
        let dir = folder(&format!("positions-{snr_db}"));
        let mut a = watch(28_800, 30.0, 1, 83.4, 5.0);
        a.samples
            .extend(watch(21_600, snr_db, 1, 83.4, 5.0).samples);
        write_wav(&dir.join("take.wav"), &a).unwrap();
        let entry = |position: &str, start_s: f64, end_s: f64| RecordingEntry {
            file: "take.wav".into(),
            position: Some(position.into()),
            start_s: Some(start_s),
            end_s: Some(end_s),
            ..Default::default()
        };
        let m = Manifest {
            recordings: vec![entry("DU", 20.0, 80.0), entry("CU", 103.4, 163.4)],
            ..Default::default()
        };
        let s = EntrySettings {
            stream: take::stream_settings(&m, None, Given::default()),
            card_clock: false,
            settle_s: None,
        };
        let read = |e: &RecordingEntry| {
            take::measure_entry(&dir, &m, e, &s, |_| Ok(None), |_| Ok(None))
                .unwrap()
                .measurement
        };
        let du = read(&m.recordings[0]);
        assert!(du.watch_heard && du.rate_s_per_day.is_some(), "{snr_db} dB");
        let cu = read(&m.recordings[1]);
        assert!(!cu.watch_heard, "{snr_db} dB");
        assert_eq!(
            (cu.rate_s_per_day, cu.beat_error_ms),
            (None, None),
            "{snr_db} dB"
        );
        assert!(
            cu.caveats
                .contains(&Caveat::OtherRateHeard { heard: 21_600 }),
            "{snr_db} dB: {:?}",
            cu.caveats
        );
        assert_eq!(
            session::no_regular_beat_in(&cu, None),
            "Heard at 21600 bph, not at the test's beat rate"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// A rate set out of reach of the watch's (18,000 set; the watch beats
/// at 17,571, read at it −2,059 s/d, #2338) says the beat rate heard on
/// a take's reading, as `analyze` says it: the caveat
/// `set_rate_disagrees`, which the app shows in its status bar. The s/d
/// read at the set rate stays (Norm 73 on #2326). At the watch's own
/// rate it says nothing.
#[test]
fn a_takes_reading_says_a_set_rate_disagrees() {
    let off = read_at(&watch(18_000, 30.0, 1, 40.0, -2059.0), 18_000, "disagrees");
    assert!(off.watch_heard);
    assert!(
        off.rate_s_per_day.is_some_and(|r| (r + 2059.0).abs() < 5.0),
        "{:?}",
        off.rate_s_per_day
    );
    assert!(
        off.caveats
            .contains(&Caveat::SetRateDisagrees { heard: 17_571 }),
        "{:?}",
        off.caveats
    );
    let own = read_at(&watch(18_000, 30.0, 1, 40.0, 5.0), 18_000, "agrees");
    assert!(!own
        .caveats
        .iter()
        .any(|c| matches!(c, Caveat::SetRateDisagrees { .. })));
    // A take's entry read at a rate set in its session file says it too.
    let dir = folder("disagrees-entry");
    write_wav(
        &dir.join("take.wav"),
        &watch(18_000, 30.0, 1, 40.0, -2059.0),
    )
    .unwrap();
    let m = Manifest {
        bph: Some(18_000),
        recordings: vec![RecordingEntry {
            file: "take.wav".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let s = EntrySettings {
        stream: take::stream_settings(&m, None, Given::default()),
        card_clock: false,
        settle_s: Some(0.0),
    };
    let read = take::measure_entry(&dir, &m, &m.recordings[0], &s, |_| Ok(None), |_| Ok(None))
        .unwrap()
        .measurement;
    assert!(
        read.caveats
            .contains(&Caveat::SetRateDisagrees { heard: 17_571 }),
        "{:?}",
        read.caveats
    );
    std::fs::remove_dir_all(&dir).ok();
    let _: &Path = &dir;
}

/// The reason's words, said where the figures would be and under them,
/// say the beats were regular and fall on only some places, never the
/// timing scatter; its JSON reason is `skips_places`.
#[test]
fn skipped_places_are_worded_as_regular_beats_at_another_rate() {
    use timegrapher_core::measure::no_watch_text;
    let r = NoWatchReason::SkipsPlaces;
    assert_eq!(
        no_watch_text(r, Some(299.0), Some(28_800)),
        "No regular beat found at this beat rate (the beats found fall on only some of its \
         places, as a watch beating at another rate does)"
    );
    let why = r.why_text().unwrap();
    assert!(why.contains("only some of the beat rate's places"), "{why}");
    assert!(!why.contains("scatter"), "{why}");
    assert_eq!(serde_json::to_value(r).unwrap(), "skips_places");
}
