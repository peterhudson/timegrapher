//! Opening takes: a take's calibre and settings, positions read once
//! settled, failed and refused opens, and manifests.

use super::tests::{reopened, synthetic, SETTLE_S};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// A take is read with its calibre's settings where its session file
/// gives none, as the Watches list and `session` read it.
#[test]
fn a_take_is_read_with_its_calibres_settings() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.cal
        .user
        .custom
        .push(timegrapher_core::calibre_store::CustomCalibre {
            name: "Test 21".into(),
            maker: None,
            aliases: Vec::new(),
            bph: Some(21600),
            lift_angle_deg: Some(49.0),
            escape_teeth: Some(21),
            escapement: None,
            wheels: Vec::new(),
            notes: None,
        });
    let read = |text: &str| {
        let m: Manifest = toml::from_str(text).unwrap();
        app.entry_settings(&m).stream.analysis
    };
    let entry = "\n[[recording]]\nfile = '.'\nposition = 'DU'\n";
    let a = read(&format!("calibre = 'Test 21'\n{entry}"));
    assert_eq!(a.escape_teeth, 21);
    assert_eq!(a.bph, Some(21600));
    // The session file's own figures come first.
    let a = read(&format!("calibre = 'Test 21'\nescape_teeth = 18\n{entry}"));
    assert_eq!(a.escape_teeth, 18);
    // No calibre, or one not known: core's 15 teeth.
    assert_eq!(read(entry).escape_teeth, 15);
    assert_eq!(
        read(&format!("calibre = 'Unknown'\n{entry}")).escape_teeth,
        15
    );
}

/// A take whose entries say how long each position settles, as
/// `timegrapher record` writes them, is read once each has settled, as
/// `session` reads it: the settling is marked, not read. The app's own
/// takes say `settle_s = 0`, so theirs read from their start.
#[test]
fn a_recorded_takes_positions_are_read_once_settled() {
    let text = "audio = true\nsettle_s = 30.0\n\n\
                [[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 0.0\nend_s = 90.0\n\n\
                [[recording]]\nfile = '.'\nposition = 'DD'\nstart_s = 90.0\nend_s = 180.0\n\
                measure_s = 40.0\n";
    let m: Manifest = toml::from_str(text).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (stretches, settles) = app.apply_manifest(&m, &m.recordings, None);
    assert_eq!(
        stretches,
        [(0.0, Position::DialUp), (90.0, Position::DialDown)]
    );
    assert_eq!(settles, [(0.0, 30.0), (90.0, 120.0)]);
    // Settled at once, as the app writes its own takes.
    let text = text.replace("settle_s = 30.0", "settle_s = 0.0");
    let m: Manifest = toml::from_str(&text).unwrap();
    let (_, settles) = app.apply_manifest(&m, &m.recordings, None);
    assert!(settles.is_empty(), "{settles:?}");
    // A take shorter than twice its settling settles to halfway, as
    // session reads it, once its length is known.
    let text = "audio = true\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n";
    let short: Manifest = toml::from_str(text).unwrap();
    let (_, settles) = app.apply_manifest(&short, &short.recordings, Some(25.0));
    assert_eq!(settles, [(0.0, 12.5)]);
    let (_, settles) = app.apply_manifest(&short, &short.recordings, None);
    assert_eq!(settles, [(0.0, timegrapher_core::take::SETTLE_S)]);
}

/// A take of one position whose session file gives no settling (one
/// made by `timegrapher record`) is read once settled, as `session`
/// reads it: its first 20 s are left out of its row.
#[test]
fn a_recorded_take_of_one_position_is_read_once_settled() {
    let dir = std::env::temp_dir().join(format!("tg-app-one-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 50.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    let app = reopened(&dir);
    assert_eq!(app.bench.session.settles(), [(0.0, 20.0)]);
    let spans = app
        .bench
        .session
        .settled_spans(app.bench.take.position, Position::DialUp);
    assert_eq!(spans.len(), 1, "{spans:?}");
    assert_eq!(spans[0].0, 20.0, "{spans:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take that fails to open leaves the take on show as it was, read
/// on its own clock and breaks.
#[test]
fn a_failed_open_leaves_the_takes_clock() {
    let base = std::env::temp_dir().join(format!("tg-app-failed-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let good = base.join("good");
    std::fs::create_dir_all(&good).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 30.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&good.join("audio-001.wav"), &audio).unwrap();
    std::fs::write(
        good.join(MANIFEST),
        "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    let mut app = reopened(&good);
    let breaks = app.bench.take.take_breaks.clone();
    assert!(breaks.is_some());
    // Sound that can't be read: found, then refused.
    let bad = base.join("bad");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("audio-001.wav"), b"not a wav").unwrap();
    std::fs::write(bad.join(MANIFEST), "[[recording]]\nfile = '.'\n").unwrap();
    app.start_batch(&bad);
    assert!(
        app.message.as_ref().is_some_and(|m| m.1),
        "{:?}",
        app.message
    );
    assert!(app.bench.recording.batch.is_none() && app.bench.recording.live.is_some());
    assert_eq!(app.bench.take.take_breaks, breaks);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take refused while it is read (here, a clock log of one line)
/// says why and leaves the window no longer opening.
#[test]
fn a_take_refused_while_read_is_no_longer_opening() {
    let base = std::env::temp_dir().join(format!("tg-app-refused-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &audio).unwrap();
    std::fs::write(base.join("clock.csv"), "1700000000.000000,0\n").unwrap();
    std::fs::write(
        base.join(MANIFEST),
        "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n\
         clock = 'clock.csv'\nsettle_s = 0.0\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(&base);
    assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
    assert_eq!(app.bench.session.state(), session::State::Analysing);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.bench.recording.batch.is_none());
    assert!(
        app.message
            .as_ref()
            .is_some_and(|m| m.1 && m.0.contains("need at least 2")),
        "{:?}",
        app.message
    );
    assert_eq!(app.bench.session.state(), session::State::Idle);
    let _ = std::fs::remove_dir_all(&base);
}

/// A cancelled opening leaves nothing opening: the window no longer says
/// Opening (#1220, Walter's find).
#[test]
fn a_cancelled_open_is_no_longer_opening_and_leaves_nothing() {
    let base = std::env::temp_dir().join(format!("tg-app-cancel-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 600.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let wav = base.join("long.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    std::fs::write(
        base.join(MANIFEST),
        "calibre = '3235'\nlift = 55.0\n\n[[recording]]\nfile = 'long.wav'\nposition = 'CD'\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let before = (app.status_words(), app.watch_setup());
    app.start_batch(&base);
    assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
    assert_eq!(app.state_words(), "Opening");
    assert_eq!(app.bench.take.calibre, "3235");
    app.cancel_open();
    for _ in 0..10 {
        app.poll();
    }
    assert!(app.bench.recording.batch.is_none());
    assert_ne!(app.state_words(), "Opening");
    assert!(
        !app.message.as_ref().is_some_and(|m| m.1),
        "{:?}",
        app.message
    );
    // Nothing of the take is left: the bar and the cards are as they were
    // before, and Save has nothing to keep (#1238).
    assert_eq!((app.status_words(), app.watch_setup()), before);
    assert!(
        app.bench.recording.source_label.is_empty(),
        "{}",
        app.bench.recording.source_label
    );
    assert!(!app.bench.session.allows(Action::Save));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take is opened whole as the command line opens it (core's
/// `take::whole_entry`), so one whose entries name two clock logs is
/// refused with core's reason, not read on the first entry's (#731).
#[test]
fn a_take_on_two_clock_logs_is_refused_as_the_command_line_refuses_it() {
    let base = std::env::temp_dir().join(format!("tg-app-two-clocks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &audio).unwrap();
    std::fs::write(
        base.join(MANIFEST),
        "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n\
         clock = 'a.csv'\nstart_s = 0.0\nend_s = 10.0\nsettle_s = 0.0\n\n\
         [[recording]]\nfile = '.'\nposition = 'DD'\nclock = 'b.csv'\nstart_s = 10.0\n\
         settle_s = 0.0\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(&base);
    assert!(app.bench.recording.batch.is_none());
    assert!(
        app.message
            .as_ref()
            .is_some_and(|m| m.1 && m.0.contains("2 clock logs")),
        "{:?}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Opening one recording of a folder of several reads that recording
/// alone, however its session file's entries spell its name (#731).
#[test]
fn one_recording_of_a_folder_is_read_alone_however_its_entries_spell_it() {
    let base = std::env::temp_dir().join(format!("tg-app-one-of-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    for name in ["audio-001.wav", "audio-002.wav"] {
        std::fs::write(base.join(name), b"").unwrap();
    }
    std::fs::write(
        base.join(MANIFEST),
        "bph = 28800\n\n[[recording]]\nfile = 'audio-001.wav'\nposition = 'DU'\n\n\
         [[recording]]\nfile = './audio-001.wav'\nposition = 'DD'\n",
    )
    .unwrap();
    let path = base.join("audio-001.wav");
    let manifest = read_manifest(&path).unwrap();
    assert_eq!(manifest.as_ref().map(|(_, e)| e.len()), Some(2));
    let (_, m) = take_entry(&path, manifest.as_ref()).unwrap();
    let files: Vec<&str> = m.recordings.iter().map(|e| e.file.as_str()).collect();
    assert_eq!(files, ["audio-001.wav", "audio-001.wav"]);
    let whole = timegrapher_core::take::whole_take(&m).unwrap();
    assert_eq!(whole.file, "audio-001.wav");
    let _ = std::fs::remove_dir_all(&base);
}

/// Guided elapsed-time endpoints use the recorder timeline even when
/// the watch never changes position and a pause spans an endpoint.
#[test]
fn positions_test_manifest_maps_paused_elapsed_time_to_recorded_sound() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-pause-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.session.listen();
    let info = app.info("test", 100, 16);
    app.bench.session.recorder = Some(Recorder::start(&base, info).unwrap());
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 60 * 100],
            at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(60),
        })
        .unwrap();
    app.bench.session.pause(60.0).unwrap().unwrap();
    app.bench.session.resume("test").unwrap();
    app.bench.session.resumed_at(120.0);
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 10 * 100],
            at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(130),
        })
        .unwrap();
    for (measure, end) in [(60.0, 60.0), (110.0, 70.0)] {
        let mut test = guided::Test::new().timed(20.0, measure);
        test.tick(0.0);
        test.tick(130.0);
        app.bench.test.guided = Some(test);
        let m = app.take_manifest();
        assert_eq!(m.recordings.len(), 1);
        assert_eq!(m.recordings[0].position.as_deref(), Some("DU"));
        assert_eq!(m.recordings[0].start_s, Some(20.0));
        assert_eq!(m.recordings[0].end_s, Some(end));
        // Its start is after the settling: nothing more to skip.
        assert_eq!(m.recordings[0].settle_s, Some(0.0));
    }
    app.bench.session.discard_recording();
}

/// A take saved during a Positions Test lists the test's own measured
/// stretches, so `timegrapher session` reads the seconds the table did.
#[test]
fn a_positions_test_take_lists_its_measured_stretches() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = synthetic(5.0, 0.0);
    app.bench.session.listen();
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("kept"), info).unwrap());
    let audio = generate(
        &SynthConfig {
            duration_s: 80.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: audio.samples,
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    let mut test = guided::Test::new();
    test.tick(0.0);
    test.tick(guided::SETTLE_S + guided::MEASURE_S);
    let next = test.advance(80.0).expect("a second position");
    app.bench
        .session
        .move_to(80.0, Position::DialUp, next)
        .unwrap();
    test.tick(80.0);
    test.tick(80.0 + guided::SETTLE_S + guided::MEASURE_S);
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 80 * 48000],
            at: std::time::SystemTime::now() + std::time::Duration::from_secs(80),
        })
        .unwrap();
    app.bench.test.guided = Some(test);
    let m = app.take_manifest();
    let got: Vec<_> = m
        .recordings
        .iter()
        .map(|e| (e.position.clone().unwrap(), e.start_s, e.end_s))
        .collect();
    assert_eq!(
        got,
        [
            ("DU".to_string(), Some(20.0), Some(80.0)),
            ("DD".to_string(), Some(100.0), Some(160.0)),
        ]
    );
    assert!(m.recordings.iter().all(|e| e.wind_h.is_none()), "full wind");
    // Finished, the session's folder keeps its results for the 24
    // hour half.
    app.bench.test.guided.as_mut().unwrap().readings = Some(Vec::new());
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let dir = app.bench.session.saved_to().unwrap().to_path_buf();
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap())
            .unwrap();
    assert_eq!(kept["format"], guided::RESULTS_FORMAT);
    // The 24 hour half's stretches carry the hours since full wind.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let full = guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        format: guided::RESULTS_FORMAT.into(),
        began_utc: String::new(),
        began_unix: now - 24.0 * 3600.0,
        watch: String::new(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: Vec::new(),
        stops: Vec::new(),
    };
    let mut half = guided::Test::after(full);
    half.tick(0.0);
    half.tick(guided::SETTLE_S + guided::MEASURE_S);
    app.bench.test.guided = Some(half);
    let m = app.take_manifest();
    assert_eq!(m.recordings.len(), 1);
    assert_eq!(m.recordings[0].wind_h, Some(24.0));
    let _ = std::fs::remove_dir_all(&base);
}

/// A saved take carries a session file with the watch, its calibre,
/// lift angle, beat rate and positions, and opening it takes them back.
#[test]
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn a_saved_take_brings_back_its_calibre_and_positions() {
    let base = std::env::temp_dir().join(format!("tg-app-sidecar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = synthetic(5.0, 0.0);
    app.bench.session.listen();
    app.bench.take.watch = "Test Watch".into();
    app.cal.user.put_custom(calibre_ui::custom(
        "Bench Calibre",
        [("escape wheel", 5.0), ("fourth wheel", 60.0)],
    ));
    app.bench.take.calibre = "Bench Calibre".into();
    app.set_lift(49.0);
    app.bench.take.bph = Some(28800);
    let audio = generate(
        &SynthConfig {
            duration_s: 90.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("kept"), info).unwrap());
    app.bench.session.set_settle_s(SETTLE_S);
    let third = audio.samples.len() / 3;
    // Each 30 s block arrives as its last frame is heard, as the
    // capture delivers sound, so the clock log reads as a real take's.
    let began = std::time::SystemTime::now();
    let moves = [
        (0, None),
        (1, Some((Position::DialUp, Position::DialDown))),
        (2, Some((Position::DialDown, Position::DialUp))),
    ];
    for (i, pos) in moves {
        if let Some((old, new)) = pos {
            let r = app.bench.session.recorder.as_mut().unwrap();
            r.note(&format!("position {}", new.code())).unwrap();
            app.bench
                .session
                .move_to(i as f64 * 30.0, old, new)
                .unwrap();
        }
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: audio.samples[i * third..(i + 1) * third].to_vec(),
            at: began + std::time::Duration::from_secs(30 * (i as u64 + 1)),
        })
        .unwrap();
    }
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app
        .bench
        .session
        .saved_to()
        .map(Path::to_path_buf)
        .expect("saved");
    let text = std::fs::read_to_string(saved.join(MANIFEST)).unwrap();
    let m: Manifest = toml::from_str(&text).unwrap();
    assert_eq!(m.calibre.as_deref(), Some("Bench Calibre"));
    assert_eq!(m.wheels.len(), 2, "{text}");
    let starts: Vec<_> = m.recordings.iter().map(|e| e.start_s).collect();
    // Each later position starts once it has settled.
    assert_eq!(starts, [Some(0.0), Some(40.0), Some(70.0)], "{text}");
    let ends: Vec<_> = m.recordings.iter().map(|e| e.end_s).collect();
    assert_eq!(ends, [Some(30.0), Some(60.0), None], "{text}");
    assert_eq!(m.recordings[2].end_s, None);
    // Each start is already after its settling, and the entry says so,
    // so `timegrapher session` skips nothing more: it reads the seconds
    // the app's table read.
    assert!(
        m.recordings.iter().all(|e| e.settle_s == Some(0.0)),
        "{text}"
    );
    // A mask in the settling gap after the first move is on every
    // entry, though inside none, and comes back when the file is read.
    app.set_masked(vec![(32.0, 38.0)]);
    let m2 = app.take_manifest();
    assert_eq!(m2.recordings.len(), 3);
    for r in &m2.recordings {
        assert_eq!(r.masked, [[32.0, 38.0]]);
    }
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.apply_manifest(&m2, &m2.recordings, None);
    assert_eq!(opened.bench.take.masked, [(32.0, 38.0)]);
    app.set_masked(Vec::new());
    // Nothing painted: nothing kept as recorded.
    assert!(m.recorded.is_empty(), "{text}");
    // Painted over the last stretch: what was recorded is kept under
    // it, in the sound's seconds, as the recordings are listed; then
    // painted back, it goes.
    app.bench
        .session
        .paint(75.0, 85.0, Position::CrownLeft, Position::DialUp, 90.0);
    let recorded: Vec<_> = app
        .take_manifest()
        .recorded
        .iter()
        .map(|r| (r.position.clone(), r.start_s, r.end_s))
        .collect();
    assert_eq!(
        recorded,
        [
            ("DU".to_string(), Some(0.0), Some(30.0)),
            ("DD".to_string(), Some(40.0), Some(60.0)),
            ("DU".to_string(), Some(70.0), None)
        ]
    );
    app.bench
        .session
        .paint(75.0, 85.0, Position::DialUp, Position::DialUp, 90.0);
    assert!(app.take_manifest().recorded.is_empty());

    // Opened on a fresh app, the take brings it all back.
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&saved);
    let t = Instant::now();
    while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(again.bench.recording.live.is_some(), "analysed");
    assert_eq!(again.bench.take.watch, "Test Watch");
    assert_eq!(again.bench.take.calibre, "Bench Calibre");
    // Not known there: added to its own calibres from the wheels.
    assert!(again
        .cal
        .find("Bench Calibre")
        .is_some_and(|e| e.is_custom()));
    assert_eq!(again.calibre_wheels().map(|w| w.len()), Some(2));
    assert_eq!(
        (again.bench.take.lift_deg, again.bench.take.bph),
        (49.0, Some(28800))
    );
    assert_eq!(
        again.bench.session.stretches(),
        [
            (0.0, Position::DialUp),
            (30.0, Position::DialDown),
            (60.0, Position::DialUp)
        ]
    );
    assert_eq!(again.bench.session.settles(), [(30.0, 40.0), (60.0, 70.0)]);
    assert_eq!(
        again.bench.recording.live.as_ref().unwrap().breaks(),
        &[30.0, 40.0, 60.0, 70.0]
    );
    assert_eq!(again.bench.take.position, Position::DialUp);
    // A recording with no session file opens as before.
    assert!(read_manifest(&base).unwrap().is_none());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn applicable_invalid_manifest_stops_actual_open_entrypoints_before_audio() {
    let root =
        std::env::temp_dir().join(format!("tg-invalid-manifest-open-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("watch.wav");
    // Deliberately not an audio file: manifest error must win over header error.
    std::fs::write(&path, []).unwrap();
    for (fields, field) in [
        ("bph=0", "bph"),
        ("lift=nan", "lift"),
        ("lift_angle=0", "lift"),
        ("escape_teeth=0", "escape_teeth"),
        ("card_ppm_fast=1000000", "card_ppm_fast"),
    ] {
        std::fs::write(
            root.join(MANIFEST),
            format!("{fields}\n[[recording]]\nfile=\"watch.wav\"\nposition=\"DU\"\n"),
        )
        .unwrap();
        for replay in [true, false] {
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            if replay {
                app.start_replay(&path);
            } else {
                app.start_batch(&path);
            }
            assert!(app.bench.recording.capture.is_none() && app.bench.recording.batch.is_none());
            let (message, error) = app.message.as_ref().unwrap();
            assert!(*error);
            assert!(
                message.contains(MANIFEST) && message.contains(&format!("{field}:")),
                "{replay}: {message}"
            );
        }
    }
    // Applicability cannot be established from a syntactically corrupt file.
    std::fs::write(root.join(MANIFEST), "not valid TOML [").unwrap();
    for replay in [true, false] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        if replay {
            app.start_replay(&path);
        } else {
            app.start_batch(&path);
        }
        assert!(app.bench.recording.capture.is_none() && app.bench.recording.batch.is_none());
        assert!(app
            .message
            .as_ref()
            .is_some_and(|(m, e)| *e && m.contains(MANIFEST)));
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn valid_absent_and_unrelated_manifests_keep_actual_open_paths() {
    use std::time::Duration;
    use timegrapher_core::audio;
    let root = std::env::temp_dir().join(format!("tg-valid-manifest-open-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("watch.wav");
    // Empty valid WAV: no acoustic signal or device; enough to admit each path.
    audio::write_wav(
        &path,
        &audio::Audio {
            samples: Vec::new(),
            sample_rate: 48000,
        },
    )
    .unwrap();
    let valid = "lift_angle=52\nlift_known=false\ncard_ppm_fast=0\n[[recording]]\nfile=\"watch.wav\"\nposition=\"DU\"\n";
    let unrelated = "bph=0\nlift=nan\n[[recording]]\nfile=\"other.wav\"\nposition=\"DU\"\n";
    for text in [None, Some(valid), Some(unrelated)] {
        let manifest = root.join(MANIFEST);
        match text {
            Some(text) => std::fs::write(&manifest, text).unwrap(),
            None => {
                let _ = std::fs::remove_file(&manifest);
            }
        }
        if text == Some(unrelated) {
            assert!(read_manifest(&path).unwrap().is_none());
        }
        // A folder reads its own manifest when it names its recording (#655).
        assert_eq!(read_manifest(&root).unwrap().is_some(), text == Some(valid));
        for replay in [true, false] {
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            if replay {
                app.start_replay(&path);
                let capture = app
                    .bench
                    .recording
                    .capture
                    .as_ref()
                    .expect("replay admitted");
                assert!(matches!(
                    capture.rx.recv_timeout(Duration::from_secs(5)),
                    Ok(Event::End)
                ));
            } else {
                app.start_batch(&path);
                let batch = app
                    .bench
                    .recording
                    .batch
                    .as_ref()
                    .expect("analysis admitted");
                // Completion (even a no-beats result) establishes that the
                // source reader closed before deleting the fixture.
                let _result = batch
                    .rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("empty batch completes");
            }
            assert!(!app.message.as_ref().is_some_and(|(_, error)| *error));
            assert_eq!(app.bench.take.lift_deg, 52.0);
            assert!(!app.lift_known());
            app.stop();
        }
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// A take of `seconds` of one watch at 28,800 bph, in a folder of its own
/// named `name`, with its session file.
fn one_position_take(name: &str, seconds: f64) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: seconds,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    dir
}

/// A take's readings are readied off the window's thread with its
/// engine (a long take's took a minute there, #726), and are the ones the
/// window would read itself.
#[test]
fn an_opened_takes_readings_are_readied_off_the_window() {
    let dir = one_position_take("readied", 40.0);
    let mut app = reopened(&dir);
    let readied = app.bench.results.trend.clone();
    assert!(readied.len() > 10, "{}", readied.len());
    assert_eq!(
        app.bench.results.trend_key,
        TrendKey {
            rev: app.bench.take.rev,
            average: app.bench.take.average_s.to_bits()
        }
    );
    app.rebuild_trend();
    assert_eq!(app.bench.results.trend, readied);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A setting changed while a take opens holds once it is in, as it would
/// if changed just after: the readings are read again on it.
#[test]
fn a_setting_changed_while_a_take_opens_holds() {
    let dir = one_position_take("changed-opening", 40.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(&dir);
    let was = app.bench.take.average_s;
    let now = if was == 2.0 { 4.0 } else { 2.0 };
    app.set_average(now);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The charts, not readied at the new setting, are read by the next
    // frames in the background (#1014).
    let ctx = egui::Context::default();
    let at_now = |a: &TimegrapherApp| TrendKey {
        rev: a.bench.take.rev,
        average: now.to_bits(),
    };
    while app.bench.results.trend_key != at_now(&app) && t.elapsed().as_secs() < 120 {
        app.take_reads_shown(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let live = app.bench.recording.live.as_ref().expect("opened");
    assert_eq!(live.config().profile_s, now);
    assert_eq!(app.bench.results.trend_key, at_now(&app));
    let shown = app.bench.results.trend.clone();
    app.rebuild_trend();
    assert_eq!(app.bench.results.trend, shown);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take opened from a folder of several sound files, whose session file
/// lists each file with its own position and masks in seconds into that
/// file, puts each where its file starts on the strip, as `session`
/// reads each file; masks saved go back to the file they are over, in its
/// own seconds (#1154).
#[test]
fn a_folder_takes_later_files_land_where_they_start() {
    let dir = std::env::temp_dir().join(format!("tg-folder-parts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Two files of 60 s each: the strip runs 0 to 120 s.
    let audio = timegrapher_core::audio::Audio {
        sample_rate: 100,
        samples: vec![0.0; 6000],
    };
    timegrapher_core::audio::write_wav(&dir.join("a.wav"), &audio).unwrap();
    timegrapher_core::audio::write_wav(&dir.join("b.wav"), &audio).unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "watch = 'W'\nbph = 28800\nlift = 52.0\n\n\
         [[recording]]\nfile = 'a.wav'\nposition = 'DU'\n\n\
         [[recording]]\nfile = 'b.wav'\nposition = 'DD'\nmasked = [[5.0, 10.0]]\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_recording(&dir, false);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        app.bench.session.stretches(),
        [(0.0, Position::DialUp), (60.0, Position::DialDown)]
    );
    // Each file settles over its own start, as session reads it.
    assert_eq!(app.bench.session.settles(), [(0.0, 20.0), (60.0, 80.0)]);
    assert_eq!(app.bench.take.masked, [(65.0, 70.0)]);
    // A mask across the join is kept by both files, each its part.
    app.mask(55.0, 62.0);
    app.save_marks();
    let saved: Manifest =
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
    let masks: Vec<(&str, Vec<[f64; 2]>)> = saved
        .recordings
        .iter()
        .map(|e| (e.file.as_str(), e.masked.clone()))
        .collect();
    assert_eq!(
        masks,
        [
            ("a.wav", vec![[55.0, 60.0]]),
            ("b.wav", vec![[0.0, 2.0], [5.0, 10.0]]),
        ]
    );
    // Opened again, the strip is as it was saved.
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.open_recording(&dir, false);
    let t = Instant::now();
    while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(again.bench.take.masked, [(55.0, 62.0), (65.0, 70.0)]);
    drop((app, again));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Opening a recording puts its watch's settings in place before reading
/// it. A calibre among them that changes the beat rate doesn't read the
/// take on show again: that was the take before, whose own calibre read
/// the next one again, and so on until the stack ran out (#1241).
#[test]
fn a_recording_opened_after_a_take_with_a_calibre_opens() {
    let base = std::env::temp_dir().join(format!("tg-app-after-calibre-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let take = base.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let synth = |s: f64| {
        generate(
            &SynthConfig {
                duration_s: s,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        )
    };
    timegrapher_core::audio::write_wav(&take.join("take.wav"), &synth(60.0)).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "calibre = '3235'\nbph = 28800\nlift = 55.0\nsettle_s = 5.0\n\n\
         [[recording]]\nfile = 'take.wav'\nposition = 'CU'\nend_s = 20.0\n\n\
         [[recording]]\nfile = 'take.wav'\nposition = 'CD'\nstart_s = 20.0\nend_s = 30.0\n\n\
         [[recording]]\nfile = 'take.wav'\nposition = 'CU'\nstart_s = 30.0\n\
         masked = [[15.0, 40.0]]\n",
    )
    .unwrap();
    let wav = base.join("plain.wav");
    timegrapher_core::audio::write_wav(&wav, &synth(30.0)).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let opened = |app: &mut TimegrapherApp, path: &std::path::Path| {
        app.open_recording(path, true);
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
        }
        assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    };
    opened(&mut app, &take);
    assert_eq!(app.bench.take.calibre, "3235");
    assert_eq!(app.bench.take.bph, Some(28800));
    opened(&mut app, &wav);
    assert_eq!(
        app.bench.recording.source_label, "plain.wav",
        "{:?}",
        app.message
    );
    // The plain file starts from Quick Listen's settings, not the take's.
    assert_eq!(app.bench.take.calibre, "");
    assert_eq!(app.bench.take.bph, None);
    // Listen putting the microphone's setup back over the take doesn't
    // read it again either.
    opened(&mut app, &take);
    app.stop();
    app.set_watch_setup(WatchSetup::default());
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    assert_eq!(app.bench.take.calibre, "");
    // Played through after the take, it is the one on show: the take
    // isn't read again behind it.
    opened(&mut app, &take);
    app.start_replay(&wav);
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    assert_eq!(
        app.bench.recording.source_label, "plain.wav",
        "{:?}",
        app.message
    );
    assert_eq!(app.bench.take.calibre, "");
    app.stop();
    let _ = std::fs::remove_dir_all(&base);
}

/// A take's own file opened after a plain one reads as it does opened
/// first: its watch on the status line and its calibre on the cards, with
/// nothing left of the file before's "No watch settings" (#1240, which
/// #1242's fix for the re-read loop also fixed).
#[test]
fn a_takes_file_opened_after_a_plain_one_names_its_watch() {
    let base = std::env::temp_dir().join(format!("tg-app-after-plain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let take = base.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let synth = |s: f64| {
        generate(
            &SynthConfig {
                duration_s: s,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        )
    };
    timegrapher_core::audio::write_wav(&take.join("take.wav"), &synth(30.0)).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "watch = 'Yacht-Master'\ncalibre = '3235'\nlift = 55.0\n\n\
         [[recording]]\nfile = 'take.wav'\nposition = 'CU'\n",
    )
    .unwrap();
    let wav = base.join("plain.wav");
    timegrapher_core::audio::write_wav(&wav, &synth(30.0)).unwrap();
    let opened = |app: &mut TimegrapherApp, path: &std::path::Path| {
        app.bench.recording.input = Input::File;
        app.open_recording(path, true);
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
        }
        assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
        (app.status_words(), app.watch_setup(), app.message.clone())
    };
    let mut fresh = TimegrapherApp::with_devices(Vec::new(), None);
    let first = opened(&mut fresh, &take.join("take.wav"));
    assert_eq!(first.0, "take.wav · Yacht-Master · Opened");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    opened(&mut app, &wav);
    assert_eq!(opened(&mut app, &take.join("take.wav")), first);
    let _ = std::fs::remove_dir_all(&base);
}

/// A save or load dialog starts in the folder the take was last saved
/// in, and in the save folder until it has been saved.
#[test]
fn a_dialog_starts_where_the_take_was_saved() {
    let mut app = synthetic(2.0, 0.0);
    assert_eq!(app.save_start(), PathBuf::from(&app.bench.keeping.save_dir));
    let saved = std::env::temp_dir().join("tg-app-saved-here").join("take");
    let metadata = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, saved.clone(), metadata);
    assert_eq!(app.save_start(), saved.parent().unwrap());
}

/// Open Recording… asks for a file and Open Folder… for a folder. What is
/// picked is opened, unless it is a take outside the library, which
/// asks first; a cancel opens nothing.
#[test]
fn what_opens_dialog_picks_is_opened_or_asked_about() {
    let take = one_position_take("picked", 3.0);
    let root = std::env::temp_dir().join(format!("tg-app-picked-lib-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    drop(library::Library::create(&root).unwrap());
    let answer = |app: TimegrapherApp, want: Pick, picked: Vec<PathBuf>| {
        let app = std::sync::Mutex::new(app);
        assert!(crate::pick::answer(&app, |_, pick| {
            assert_eq!(pick, want);
            picked
        }));
        app.into_inner().unwrap()
    };
    // Cancelled: nothing opens.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_from_menu(false);
    let app = answer(app, Pick::File, Vec::new());
    assert!(
        app.bench.recording.file_path.is_empty()
            && app.bench.recording.batch.is_none()
            && app.bench.keeping.open_ask.is_none()
    );
    // A recording already in the library: opened.
    let wav = root.join("audio-001.wav");
    std::fs::copy(take.join("audio-001.wav"), &wav).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.open_from_menu(false);
    let app = answer(app, Pick::File, vec![wav.clone()]);
    assert_eq!(app.bench.recording.file_path, wav.display().to_string());
    assert_eq!(app.bench.recording.input, Input::File);
    assert!(app.bench.keeping.open_ask.is_none());
    assert!(app.bench.recording.batch.is_some(), "it is being read");
    // Let go of the library, or the next copy finds it held.
    drop(app);
    // A take's folder outside the library: asked about before it opens.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.open_from_menu(true);
    let app = answer(app, Pick::Folder, vec![take.clone()]);
    assert_eq!(app.bench.recording.file_path, take.display().to_string());
    assert!(app.bench.keeping.open_ask.is_some());
    assert!(
        app.bench.recording.batch.is_none(),
        "nothing read until answered"
    );
    std::fs::remove_dir_all(take).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

/// A take whose session file gives a beat rate other than its calibre's
/// (the calibre edited since, or the file written outside the app) opens
/// at the file's rate, and the Watch line says the calibre beats at
/// another: the one way the app reaches that chip (Hugh, #1813). At
/// 1600 wide the line holds "1 limit" beside the watch's whole name,
/// where #1811 left only the bare chip.
#[test]
fn a_take_at_another_rate_than_its_calibre_says_so_on_the_watch_line() {
    let dir = one_position_take("calibre-rate", 40.0);
    std::fs::write(
        dir.join(MANIFEST),
        "watch = 'Pepsi'\ncalibre = 'Unitas 6497-2'\nbph = 28800\nlift = 52.0\n\n\
         [[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    let mut app = reopened(&dir);
    assert_eq!(app.bench.take.calibre, "Unitas 6497-2");
    assert_eq!(app.bench.take.bph, Some(28800));
    assert_eq!(app.cal.bph(&app.bench.take.calibre), Some(21600));
    let ctx = super::tests::themed();
    let mut text = String::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1600.0, 900.0),
            )),
            ..Default::default()
        };
        text = super::tests::painted_text(&ctx.run(input, |ctx| app.panels(ctx)));
    }
    assert!(
        text.lines().any(|l| l == "1 limit") && text.lines().any(|l| l == "Pepsi ⏷"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An analysis whose thread ends without answering is a failure, said in
/// the status line, not a window left saying Analysing (#1891).
#[test]
fn an_analysis_that_stops_without_answering_says_it_failed() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (tx, rx) = std::sync::mpsc::channel();
    app.bench.recording.batch = Some(Batch {
        rx,
        progress: Default::default(),
        cancel: Default::default(),
        duration_s: None,
        label: String::new(),
        started: Instant::now(),
        files: 1,
        first: String::new(),
        last: String::new(),
        stretches: Vec::new(),
        settles: Vec::new(),
        order_note: None,
    });
    app.poll_batch();
    assert!(app.bench.recording.batch.is_some(), "still analysing");
    drop(tx);
    app.poll_batch();
    assert!(app.bench.recording.batch.is_none(), "Analysing is down");
    let (said, bad) = app.message.clone().expect("a message");
    assert_eq!(said, "Analysis failed: it stopped part way");
    assert!(bad);
}

/// Keep in a Watch… and Open ask core's one import-path guard
/// (`library::not_already_in`, #1656) whether a recording is already in
/// the watches: one opened through a link into the Watches folder is in
/// them, so neither offers to add it (before, Keep in a Watch… offered it
/// and the add was then refused), and a folder holding the Watches
/// folder, with a recording of its own, can't be added either.
#[cfg(unix)]
#[test]
fn a_recording_reached_through_a_link_into_the_watches_is_not_offered_to_them() {
    let base = std::env::temp_dir().join(format!("tg-app-import-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    let takes = lib.find("Pepsi").unwrap().dir.join(library::TAKES);
    drop(lib);
    let lone = takes.join("2026-10-22 14.30").join("pepsi_DU.wav");
    std::fs::create_dir_all(lone.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&lone, spec).unwrap();
    for _ in 0..8000 {
        w.write_sample(0i16).unwrap();
    }
    w.finalize().unwrap();
    let link = base.join("Linked");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let through = link.join(lone.strip_prefix(&root).unwrap()).to_path_buf();
    assert!(through.is_file() && !through.starts_with(&root));
    // A recording of its own in the folder holding the Watches folder,
    // so Open would ask to add that folder if the guard missed it.
    std::fs::copy(&lone, base.join("loose_DU.wav")).unwrap();

    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.bench.recording.input = Input::File;
    for (opened, why) in [
        (&lone, "in the watches"),
        (&through, "in the watches through a link"),
        (&base, "holds the watches"),
    ] {
        app.bench.keeping.opened_path = opened.display().to_string();
        assert_eq!(app.addable_take(), None, "{why}");
        assert!(app.open_ask_for(opened).is_none(), "{why}");
    }
    // A recording outside them is still offered.
    let outside = base.join("outside").join("pepsi_DU.wav");
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::copy(&lone, &outside).unwrap();
    app.bench.keeping.opened_path = outside.display().to_string();
    assert_eq!(app.addable_take(), Some(outside.clone()));
    assert!(app.open_ask_for(&outside).is_some());
    let _ = std::fs::remove_dir_all(&base);
}

/// Sound never saved opens with the lift angle, beat rate and position
/// its session.json was heard with, not the defaults: a watch heard at
/// 55° reads its own amplitude, not 13° less at 52° (#2376).
#[test]
fn unsaved_sound_opens_with_the_watch_it_was_heard_with() {
    let base = std::env::temp_dir().join(format!("otg-app-recovered-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let cfg = SynthConfig {
        duration_s: 60.0,
        lift_deg: 55.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.lift_deg = 55.0;
    app.bench.take.bph = Some(cfg.bph);
    app.bench.take.position = Position::CrownLeft;
    let mut r = Recorder::start(&base, app.info("", audio.sample_rate, 16)).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: audio.samples.clone(),
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    r.flush().unwrap();
    let dir = r.dir().to_path_buf();
    // The app stopped without saving it: no session.toml, only the
    // recorder's own session.json.
    drop(r);
    drop(app);
    assert!(!dir.join(MANIFEST).exists());

    let mut next = TimegrapherApp::with_devices(Vec::new(), None);
    next.open_recording(&dir, true);
    let t = Instant::now();
    while next.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        next.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(next.bench.take.lift_deg, 55.0);
    assert!(next.lift_known());
    assert_eq!(next.bench.take.bph, Some(cfg.bph));
    assert_eq!(next.bench.take.position, Position::CrownLeft);
    // It opens as a saved take does, with no note of its own.
    assert_eq!(next.bench.keeping.open_note, None);
    assert_eq!(
        next.message.as_ref().map(|m| m.0.as_str()),
        Some("Analysed the whole recording. Drag the strip to look back.")
    );
    let amp = next
        .whole_take()
        .and_then(|w| w.m.amplitude_deg)
        .expect("an amplitude");
    assert!(
        (amp - 280.0).abs() < 5.0,
        "{amp}° read for 280° heard at 55°"
    );
    drop(next);
    let _ = std::fs::remove_dir_all(&base);
}

/// A recovered take opens at the position its session.json was last
/// heard in, over the folder name's start position; with none written,
/// the name's, else Dial Up; a lift that couldn't stand, 52° (#2376).
#[test]
fn a_recovered_take_opens_at_the_position_last_heard() {
    use timegrapher_core::recorder::RecordedSetup;
    let recorded = |position: Option<&str>| RecordedSetup {
        watch: String::new(),
        position: position.map(str::to_string),
        lift_deg: Some(55.0),
        bph: None,
        on_auto: true,
        calibre: None,
        escapement: None,
        first_position: None,
        moves: Vec::new(),
    };
    let opened = |r: RecordedSetup, name: &str| {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.put_recorded(r, &std::env::temp_dir().join(name));
        app
    };
    // Started Dial Up (the folder's name), moved to Crown Left.
    let app = opened(recorded(Some("CL")), "2026-11-26_10-00-00_DU");
    assert_eq!(app.bench.take.position, Position::CrownLeft);
    // None written, or one that isn't a position: the name's.
    for written in [None, Some("sideways")] {
        let app = opened(recorded(written), "2026-11-26_10-00-00_DD");
        assert_eq!(app.bench.take.position, Position::DialDown, "{written:?}");
    }
    let app = opened(recorded(None), "run");
    assert_eq!(app.bench.take.position, WatchSetup::default().position);
    let app = opened(
        RecordedSetup {
            lift_deg: None,
            ..recorded(None)
        },
        "run",
    );
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    assert_eq!(app.bench.keeping.open_note, None);
}

/// A recovered take whose session.json is older than #2397 names no first
/// position: its positions start in the folder name's (the recorder names
/// the folder after the position it started in), and with none there the
/// take is read whole, as before (#2397).
#[test]
fn a_recovered_take_with_no_first_position_starts_in_its_folders() {
    let base = std::env::temp_dir().join(format!("tg-recovered-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let notes = r#"[{"audio_s":30.0,"utc":"","text":"position DD"},
        {"audio_s":90.0,"utc":"","text":"position CU"}]"#;
    let file = format!(r#"{{"position":"CU","lift_deg":52.0,"notes":{notes}}}"#);
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let settle = app.bench.session.settle_len();
    let opened = |name: &str| {
        let dir = base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(timegrapher_core::take::RECORD), &file).unwrap();
        app.recorded_positions(&dir, Some(200.0))
    };
    let (stretches, settles) = opened("2026-11-26_10-00-00_CL");
    assert_eq!(
        stretches,
        [
            (0.0, Position::CrownLeft),
            (30.0, Position::DialDown),
            (90.0, Position::CrownUp)
        ]
    );
    assert_eq!(settles, [(30.0, 30.0 + settle), (90.0, 90.0 + settle)]);
    assert_eq!(opened("run"), Default::default());
    let _ = std::fs::remove_dir_all(&base);
}

/// A recovered take's calibre opens under the table's name for it now,
/// and its lift, the calibre's, is known, not assumed, even at 52°
/// (Vernon 73 on #2468).
#[test]
fn a_recovered_calibre_opens_under_its_name_now_with_its_lift_known() {
    use timegrapher_core::recorder::RecordedSetup;
    let c = timegrapher_core::calibres::all()
        .iter()
        .find(|c| !c.former_names.is_empty() && c.lift_angle_deg == Some(DEFAULT_LIFT_DEG))
        .expect("a renamed calibre in the table whose lift is the default");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let r = RecordedSetup {
        watch: String::new(),
        position: None,
        lift_deg: Some(DEFAULT_LIFT_DEG),
        bph: None,
        on_auto: true,
        calibre: Some(c.former_names[0].clone()),
        escapement: None,
        first_position: None,
        moves: Vec::new(),
    };
    app.put_recorded(r, &std::env::temp_dir().join("run"));
    assert_eq!(app.bench.take.calibre, c.calibre);
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    assert!(
        app.lift_known(),
        "the calibre's lift, not the default assumed"
    );
}

/// #3149: after Stop, sound the take still holds is not another minute
/// at the last position. Compare With must read the same 30 s as This Take.
#[test]
fn the_last_stop_of_a_stopped_positions_test_ends_where_measured() {
    let dir = one_position_take("last-stop", 187.0);
    let text = "bph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
                [[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 10.0\nend_s = 40.0\n\n\
                [[recording]]\nfile = '.'\nposition = 'DD'\nstart_s = 50.0\nend_s = 80.0\n\n\
                [[recording]]\nfile = '.'\nposition = 'CD'\nstart_s = 90.8\nend_s = 120.8\n";
    std::fs::write(dir.join(MANIFEST), text).unwrap();
    let m: Manifest = toml::from_str(text).unwrap();
    let app = reopened(&dir);
    let table = app.free_table(&egui::Context::default()).unwrap();
    let other = compare_take::table_of_take(&dir, &m, app.entry_settings(&m)).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    let last = core_session::Position::H9;
    let read = |t: &guided::FreeTable| {
        let r = t.six.0.iter().find(|r| r.position == last).unwrap();
        (r.duration_s, r.measurement.end_s)
    };
    assert_eq!([read(&table), read(&other)], [(30.0, 120.8); 2]);
    assert_eq!(table.six, other.six);
    assert_eq!(table.six.0.len(), 3);
    assert!(table.six.0.iter().all(|r| r.duration_s == 30.0));
}

/// The last dial stop of each Dynamic Poise order, with 0.6 s of sound
/// after its end. It comes first in the file. The row and the stretches
/// used by the dial agree.
#[test]
fn the_last_stop_of_each_poise_test_leaves_out_the_tail() {
    let dir = one_position_take("last-poise", 50.6);
    let mut durations = Vec::new();
    for n in [8, 12, 16] {
        let last = timegrapher_core::stop::Stop::poise(n)
            .unwrap()
            .last()
            .unwrap()
            .position()
            .unwrap();
        let text = format!(
            "bph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
             [[recording]]\nfile = '.'\nposition = '{}'\nstart_s = 20.0\nend_s = 50.0\n\n\
             [[recording]]\nfile = '.'\nposition = '9H'\nstart_s = 0.0\nend_s = 15.0\n",
            last.code()
        );
        std::fs::write(dir.join(MANIFEST), text).unwrap();
        let app = reopened(&dir);
        let table = app.free_table(&egui::Context::default()).unwrap();
        let row = table.upright.0.iter().find(|r| r.position == last).unwrap();
        let (p, from, to) = *app.heard_as_read().0.last().unwrap();
        assert_eq!((p, from), (last, 20.0));
        durations.push((row.duration_s, to));
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(durations, [(30.0, 50.0); 3]);
}

/// #2975: a single hand-written entry, with no test marks or position
/// changes. Without an end the entry still reads through the sound.
#[test]
fn the_last_stop_of_a_plain_take_keeps_its_optional_end() {
    let dir = one_position_take("last-plain", 40.0);
    for (end, seconds) in [("", 40.0), ("end_s = 25.0\n", 25.0)] {
        let text = format!(
            "bph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
             [[recording]]\nfile = '.'\nposition = '10H30'\n{end}"
        );
        std::fs::write(dir.join(MANIFEST), text).unwrap();
        let app = reopened(&dir);
        let table = app.free_table(&egui::Context::default()).unwrap();
        assert_eq!(table.upright.0[0].duration_s, seconds);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A take kept without its sound still has its own reading end.
#[test]
fn the_last_stop_of_a_take_kept_as_analysis_keeps_its_end() {
    let dir = one_position_take("last-kept", 40.0);
    let kept = dir.join("kept");
    std::fs::create_dir_all(&kept).unwrap();
    let wav = dir.join("audio-001.wav");
    let stored = analysis_take::measure(
        &[wav.as_path()],
        &timegrapher_core::stream::StreamConfig::default(),
        &[],
        serde_json::json!({"name": "timegrapher", "version": "test"}),
        |_| {},
    )
    .unwrap();
    analysis_take::write(&kept, &stored).unwrap();
    std::fs::write(
        kept.join(MANIFEST),
        "audio = false\nbph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
         [[recording]]\nfile = '.'\nposition = 'DU'\nend_s = 25.0\n",
    )
    .unwrap();
    let app = reopened(&kept);
    let table = app.free_table(&egui::Context::default()).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(table.six.0[0].duration_s, 25.0);
}

/// Saving painted positions and clearing them again both rewrite the
/// recording entries. Keep an explicit end even when they collapse to
/// one position, and leave an open end open.
#[test]
fn the_last_stop_of_a_painted_take_keeps_its_end_on_save() {
    let dir = one_position_take("paint-stop", 40.0);
    for (end, seconds) in [(None, 40.0), (Some(25.0), 25.0)] {
        let finish = end.map_or(String::new(), |t| format!("end_s = {t:.1}\n"));
        let text = format!(
            "bph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
             [[recording]]\nfile = '.'\nposition = 'DU'\n{finish}"
        );
        std::fs::write(dir.join(MANIFEST), text).unwrap();
        let mut app = reopened(&dir);
        app.bench.take.brush = Some(Position::CrownDown);
        app.paint_position(10.0, 15.0);
        for (count, duration) in [(3, seconds - 5.0), (1, seconds)] {
            assert!(app.marks_unsaved());
            app.save_marks();
            assert!(!app.marks_unsaved(), "{:?}", app.message);
            let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
            let m: Manifest = toml::from_str(&text).unwrap();
            assert_eq!(m.recordings.len(), count);
            assert_eq!(m.recordings.last().unwrap().end_s, end, "{text}");
            app = reopened(&dir);
            let table = app.free_table(&egui::Context::default()).unwrap();
            let other = compare_take::table_of_take(&dir, &m, app.entry_settings(&m)).unwrap();
            assert_eq!(table.six.0[0].duration_s, duration);
            assert_eq!(table.six, other.six);
            if count == 3 {
                app.remove_painting(12.0);
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A stroke beyond the measured sound does nothing. One across its end
/// splits the last position only there. The recording underneath and the
/// position painted over it keep the same, unrounded, limits.
#[test]
fn the_last_stop_of_a_brushed_take_stays_within_the_measured_time() {
    let dir = one_position_take("brush-stop", 40.0);
    std::fs::write(
        dir.join(MANIFEST),
        "bph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
         [[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 2.0\nmeasure_s = 23.375\n",
    )
    .unwrap();
    let mut app = reopened(&dir);
    app.bench.take.brush = Some(Position::CrownDown);
    app.paint_position(30.0, 35.0);
    assert!(!app.marks_unsaved());
    app.paint_position(15.0, 35.0);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let m: Manifest = toml::from_str(&text).unwrap();
    assert_eq!(m.recordings.len(), 2, "{text}");
    assert_eq!(m.recordings[0].start_s, Some(2.0));
    assert_eq!(m.recordings[1].end_s, Some(25.375));
    assert_eq!(m.recorded.len(), 1);
    assert_eq!(m.recorded[0].start_s, Some(2.0));
    assert_eq!(m.recorded[0].end_s, Some(25.375));
    app = reopened(&dir);
    let du = Position::DialUp.core();
    let cd = Position::CrownDown.core();
    assert_eq!(app.heard_as_read().0, [(du, 2.0, 15.0), (cd, 15.0, 25.375)]);
    app.remove_painting(20.0);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    assert_eq!(reopened(&dir).heard_as_read().0, [(du, 2.0, 25.375)]);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The track's edges also move with the brush off. A drag into the
/// unused sound can put the final change at the end, never past it.
#[test]
fn the_last_stop_of_a_take_limits_drags_on_the_track() {
    let dir = one_position_take("track-stop", 40.0);
    std::fs::write(
        dir.join(MANIFEST),
        "bph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
         [[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 2.0\nend_s = 15.0\n\n\
         [[recording]]\nfile = '.'\nposition = 'DD'\nstart_s = 17.0\nend_s = 25.375\n",
    )
    .unwrap();
    let mut app = reopened(&dir);
    app.apply_strip_input(
        crate::strip::StripInput {
            move_change: Some((15.0, 33.0)),
            ..Default::default()
        },
        40.0,
    );
    assert_eq!(app.bench.session.stretches()[1].0, 25.375);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let m: Manifest = toml::from_str(&text).unwrap();
    assert_eq!(m.recordings[0].end_s, Some(25.375));
    assert_eq!(m.recordings[1].start_s, Some(25.375));
    assert_eq!(m.recordings[1].end_s, Some(25.375));
    let app = reopened(&dir);
    assert_eq!(
        app.heard_as_read().0,
        [(Position::DialUp.core(), 2.0, 25.375)]
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// Save Marks copies the first entry for each painted stretch. Neither
/// that entry's duration nor the session's default may shorten a later
/// stop with its own measured end. Check both forms of session file.
#[test]
fn the_last_stop_of_an_edited_take_keeps_its_own_duration() {
    let dir = one_position_take("paint-measure", 40.0);
    let mut bounds = Vec::new();
    for entries in [
        "[[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 0.0\nmeasure_s = 5.0\n\n\
         [[recording]]\nfile = '.'\nposition = 'DD'\nstart_s = 10.0\nend_s = 30.0\n",
        "measure_s = 5.0\nrecording = [\n\
         { file = '.', position = 'DU', start_s = 0.0 },\n\
         { file = '.', position = 'DD', start_s = 10.0, end_s = 30.0, measure_s = 20.0 }]\n",
    ] {
        let text = format!("bph = 28800\nlift = 52.0\nsettle_s = 0.0\n{entries}");
        std::fs::write(dir.join(MANIFEST), text).unwrap();
        let mut app = reopened(&dir);
        app.bench.take.brush = Some(Position::CrownDown);
        app.paint_position(15.0, 20.0);
        app.save_marks();
        assert!(!app.marks_unsaved(), "{:?}", app.message);
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let m: Manifest = toml::from_str(&text).unwrap();
        let first = &m.recordings[0];
        let last = m.recordings.last().unwrap();
        let (_, entries) = timegrapher_core::take_context::entry_layout(&dir, &m, None).unwrap();
        let window = entries.last().unwrap().window.as_ref().unwrap();
        let spans = reopened(&dir).heard_as_read().0;
        let (pos, from, to) = *spans.last().unwrap();
        assert_eq!((pos, from), (Position::DialDown.core(), 20.0));
        bounds.push((first.end_s, last.end_s, window.to_s, to));
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(bounds, [(Some(5.0), Some(30.0), 30.0, 30.0); 2]);
}

/// The Position Brush and a change dragged along the track preview
/// exactly the sound that can be edited. A release beyond the measured
/// end keeps its full precision, and removal works only over the paint.
#[test]
fn position_edits_preview_only_the_measured_sound() {
    use super::tests::{painted_text, themed};
    use egui::PointerButton::{Primary, Secondary};
    let dir = one_position_take("preview-limit", 40.0);
    for (limit, stop) in [("end_s = 25.325\n", 25.325), ("", 35.0)] {
        let text = format!(
            "bph = 28800\nlift = 52.0\nsettle_s = 0.0\n\n\
             [[recording]]\nfile = '.'\nposition = 'DU'\n{limit}"
        );
        std::fs::write(dir.join(MANIFEST), text).unwrap();
        let mut app = reopened(&dir);
        app.bench.take.brush = Some(Position::CrownDown);
        app.bench.panes_view.strip.horizontal = true;
        app.bench.panes_view.overlays = [false; 3];
        app.bench.panes_view.strip.still = false;
        app.fit_strip();
        let ctx = themed();
        let frame = |app: &mut TimegrapherApp, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(900.0, 400.0),
                )),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
            })
        };
        frame(&mut app, vec![]);
        let out = frame(&mut app, vec![]);
        let lane = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Rect(r)
                    if r.rect == c.clip_rect
                        && r.rect.width() > 500.0
                        && r.rect.height() < 30.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("position track");
        let (end, span) = (app.strip_end_s(), app.bench.panes_view.strip.span_s);
        let x = |t: f64| lane.right() - ((end - t) / span) as f32 * lane.width();
        let strip = |t| egui::pos2(x(t), 200.0);
        let track = |t| egui::pos2(x(t), lane.center().y);
        let drag = |app: &mut TimegrapherApp, button, from: egui::Pos2, to| {
            let press = |pos, pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            };
            frame(app, vec![egui::Event::PointerMoved(from)]);
            frame(app, vec![press(from, true)]);
            frame(app, vec![egui::Event::PointerMoved(from.lerp(to, 0.5))]);
            let out = frame(app, vec![egui::Event::PointerMoved(to)]);
            frame(app, vec![press(to, false)]);
            out
        };
        if !limit.is_empty() {
            let out = drag(&mut app, Primary, strip(30.0), strip(35.0));
            assert!(!painted_text(&out).contains("CD 0:"));
            assert!(!app.marks_unsaved());
        }
        for (from, to) in [(15.0, 35.0), (35.0, 15.0)] {
            let out = drag(&mut app, Primary, strip(from), strip(to));
            let text = painted_text(&out);
            assert!(
                text.contains(&format!("CD 0:15 to {}", library::length_text(stop))),
                "{text}"
            );
            let painted = app.bench.session.painted_spans(app.bench.take.position);
            assert_eq!(painted[0].0, 15.0);
            if !limit.is_empty() {
                drag(&mut app, Secondary, track(33.0), track(33.0));
                assert!(app.bench.session.recorded().is_some());
            }
            drag(&mut app, Secondary, track(20.0), track(20.0));
            assert!(app.bench.session.recorded().is_none());
            assert_eq!(app.bench.take.position, Position::DialUp);
        }
        drag(&mut app, Primary, strip(15.0), strip(35.0));
        let out = drag(&mut app, Primary, track(15.0), track(33.0));
        let moved = stop.min(33.0);
        assert!(out.shapes.iter().any(|c| matches!(&c.shape,
            egui::Shape::LineSegment { points, .. } if c.clip_rect == lane &&
                points[0].x == points[1].x && (points[0].x - x(moved)).abs() < 0.1)));
        assert_eq!(app.bench.session.stretches()[1].0, moved);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[path = "app_position_edit_tests.rs"]
mod position_edits;
