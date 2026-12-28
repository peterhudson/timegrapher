//! A recording whose program stopped without finishing it (#2412,
//! #2431): its `session.json` says about as much as the sound on disk,
//! and recovery reads the rest from the sound.

use super::*;

fn info(rate: u32) -> SessionInfo {
    SessionInfo {
        watch: "Depth".into(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: None,
        device: "test".into(),
        sample_rate: rate,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    }
}

fn block(rate: u32, seconds: u64, at_s: u64) -> Block {
    Block {
        samples: vec![0.25; (rate as u64 * seconds) as usize],
        at: UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000 + at_s),
    }
}

fn parent(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("tg-rec-ondisk-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    p
}

/// The program stops as a kill stops it: nothing more is written (no
/// buffer flushed, no `Drop`), and the system lets go of its lock.
fn killed(mut r: Recorder) -> PathBuf {
    let dir = r.dir().to_path_buf();
    drop(r.lock.take());
    std::mem::forget(r);
    dir
}

fn record(dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(dir.join(take::RECORD)).unwrap()).unwrap()
}

/// Stopped before its first hour closed (Roland's repro on #2412: 120 s
/// heard, `session.json` said 0 s and no hours): `session.json` is at
/// most a clock line behind the sound, and recovery brings it up to the
/// sound on disk, which Open reads too.
#[test]
fn a_take_stopped_in_its_first_hour_says_about_its_length() {
    let parent = parent("first");
    let mut r = Recorder::start(&parent, info(8000)).unwrap();
    for s in 1..=120 {
        r.write(&block(8000, 1, s)).unwrap();
    }
    let dir = killed(r);
    let said = record(&dir);
    let said_s = said["duration_s"].as_f64().unwrap();
    assert!(said_s >= 120.0 - CLOCK_EVERY_S, "{said}");
    assert_eq!(said["segments"], serde_json::json!(["audio-001.wav"]));
    let on_disk = sound_on_disk_s(&dir).expect("the sound's length");
    assert!(on_disk >= said_s && on_disk <= 120.0, "{on_disk}");
    assert_eq!(mend_stopped(&dir).unwrap(), Some(on_disk));
    assert_eq!(record(&dir)["duration_s"].as_f64(), Some(on_disk));
    // What it was written with stays.
    assert_eq!(record(&dir)["watch"], "Depth");
    // Mended, it is left as it is.
    let before = fs::read(dir.join(take::RECORD)).unwrap();
    assert_eq!(mend_stopped(&dir).unwrap(), Some(on_disk));
    assert_eq!(fs::read(dir.join(take::RECORD)).unwrap(), before);
    let _ = fs::remove_dir_all(&parent);
}

/// Stopped seconds into its second hour, before `session.json` was
/// written again: recovery counts and lists the new hour too.
#[test]
fn a_take_stopped_just_after_a_new_hour_counts_that_hour() {
    let parent = parent("rollover");
    let mut r = Recorder::start(&parent, info(100)).unwrap();
    r.keep_flac = false;
    for s in 1..=SEGMENT_S / 10 {
        r.write(&block(100, 10, s * 10)).unwrap();
    }
    r.write(&block(100, 5, SEGMENT_S + 5)).unwrap();
    // As the app does to read it while it records.
    r.flush().unwrap();
    let dir = killed(r);
    let said = record(&dir);
    assert_eq!(
        said["duration_s"].as_f64(),
        Some(SEGMENT_S as f64),
        "{said}"
    );
    assert_eq!(said["segments"], serde_json::json!(["audio-001.wav"]));
    let length = SEGMENT_S as f64 + 5.0;
    assert_eq!(sound_on_disk_s(&dir), Some(length));
    assert_eq!(mend_stopped(&dir).unwrap(), Some(length));
    let mended = record(&dir);
    assert_eq!(mended["duration_s"].as_f64(), Some(length));
    assert_eq!(
        mended["segments"],
        serde_json::json!(["audio-001.wav", "audio-002.wav"])
    );
    let _ = fs::remove_dir_all(&parent);
}

/// Stopped in the first moment of its second hour, whose file is still
/// empty (#4373): that file is left out, and the hour before it reads. An
/// empty file its `session.json` lists, or with sound after it, or with no
/// such list to tell by, may be sound lost, so is not left out unsaid.
#[test]
fn a_take_stopped_as_a_new_hour_begins_reads_without_its_empty_file() {
    let parent = parent("begun");
    let mut r = Recorder::start(&parent, info(100)).unwrap();
    r.keep_flac = false;
    for s in 1..=SEGMENT_S / 10 {
        r.write(&block(100, 10, s * 10)).unwrap();
    }
    let mut first = block(100, 1, SEGMENT_S + 1);
    first.samples.truncate(10);
    r.write(&first).unwrap();
    let dir = killed(r);
    let (whole, empty) = (dir.join("audio-001.wav"), dir.join("audio-002.wav"));
    assert_eq!(fs::metadata(&empty).unwrap().len(), 0);

    let read = || crate::take_path::recordings_in(&dir).unwrap();
    assert_eq!(read(), std::slice::from_ref(&whole));
    let take = parent.join("take");
    fs::create_dir_all(&take).unwrap();
    fs::copy(&whole, take.join("audio-001.wav")).unwrap();
    fs::copy(dir.join(take::RECORD), take.join(take::RECORD)).unwrap();
    assert_eq!(sound_not_in(&dir, &take), NotIn::Seconds);
    assert_eq!(mend_stopped(&dir).unwrap(), Some(SEGMENT_S as f64));
    let mut about = record(&dir);
    assert_eq!(about["segments"], serde_json::json!(["audio-001.wav"]));

    let later = dir.join("audio-003.wav");
    fs::copy(&whole, &later).unwrap();
    assert_eq!(read(), [whole.clone(), empty.clone(), later.clone()]);
    fs::remove_file(&later).unwrap();
    about["segments"] = serde_json::json!(["audio-001.wav", "audio-002.wav"]);
    fs::write(dir.join(take::RECORD), about.to_string()).unwrap();
    let both = [whole, empty];
    assert_eq!(read(), both);
    assert_eq!(sound_on_disk_s(&dir), None);
    // With no list to tell by, it may be an hour lost as it was copied.
    for unsaid in ["", "{", "{}"] {
        fs::write(dir.join(take::RECORD), unsaid).unwrap();
        assert_eq!(read(), both, "{unsaid:?}");
    }
    fs::remove_file(dir.join(take::RECORD)).unwrap();
    assert_eq!(read(), both);
    let _ = fs::remove_dir_all(&parent);
}

/// A recording kept as its analysis alone has no sound to read a length
/// from, but its `session.json` still follows it as it goes.
#[test]
fn a_take_without_its_sound_still_says_its_length_as_it_goes() {
    let parent = parent("nosound");
    let mut r = Recorder::start(&parent, info(8000)).unwrap();
    r.without_sound().unwrap();
    for s in 1..=60 {
        r.write(&block(8000, 1, s)).unwrap();
    }
    let dir = killed(r);
    let said_s = record(&dir)["duration_s"].as_f64().unwrap();
    assert!(said_s >= 60.0 - CLOCK_EVERY_S, "{said_s}");
    assert_eq!(sound_on_disk_s(&dir), None);
    let before = fs::read(dir.join(take::RECORD)).unwrap();
    assert_eq!(mend_stopped(&dir).unwrap(), None);
    assert_eq!(fs::read(dir.join(take::RECORD)).unwrap(), before);
    let _ = fs::remove_dir_all(&parent);
}

/// No length when an hour `session.json` lists is not in the folder
/// (kept in its take alone, #2040), rather than a short one; and a folder
/// being recorded into is never written by recovery.
#[test]
fn recovery_gives_no_short_length_and_leaves_a_live_take_alone() {
    let parent = parent("missing");
    let mut r = Recorder::start(&parent, info(8000)).unwrap();
    for s in 1..=30 {
        r.write(&block(8000, 1, s)).unwrap();
    }
    let dir = r.dir().to_path_buf();
    let before = fs::read(dir.join(take::RECORD)).unwrap();
    // Recorded into still: its length, but nothing written.
    assert!(mend_stopped(&dir).unwrap().is_some());
    assert_eq!(fs::read(dir.join(take::RECORD)).unwrap(), before);
    let dir = killed(r);
    let mut about = record(&dir);
    about["segments"] = serde_json::json!(["audio-000.flac", "audio-001.wav"]);
    fs::write(dir.join(take::RECORD), about.to_string()).unwrap();
    let before = fs::read(dir.join(take::RECORD)).unwrap();
    assert_eq!(sound_on_disk_s(&dir), None);
    assert_eq!(mend_stopped(&dir).unwrap(), None);
    assert_eq!(fs::read(dir.join(take::RECORD)).unwrap(), before);
    let _ = fs::remove_dir_all(&parent);
}

/// Stopped while paused, after its hour was kept as FLAC but before
/// `session.json` was written again, so it names the WAV that is gone:
/// recovery reads the FLAC for it and lists that hour once.
#[test]
fn a_take_stopped_after_its_hour_was_kept_as_flac_lists_it_once() {
    let parent = parent("paused-flac");
    let mut r = Recorder::start(&parent, info(8000)).unwrap();
    for s in 1..=30 {
        r.write(&block(8000, 1, s)).unwrap();
    }
    r.pause().unwrap();
    let dir = r.dir().to_path_buf();
    // The hour is kept as FLAC on its own thread; not yet taken in.
    let t = std::time::Instant::now();
    while dir.join("audio-001.wav").exists() && t.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(dir.join("audio-001.flac").is_file());
    let dir = killed(r);
    assert_eq!(
        record(&dir)["segments"],
        serde_json::json!(["audio-001.wav"])
    );
    assert_eq!(sound_on_disk_s(&dir), Some(30.0));
    assert_eq!(mend_stopped(&dir).unwrap(), Some(30.0));
    let mended = record(&dir);
    assert_eq!(mended["duration_s"].as_f64(), Some(30.0));
    assert_eq!(mended["segments"], serde_json::json!(["audio-001.wav"]));
    let _ = fs::remove_dir_all(&parent);
}

/// A clock line whose `session.json` can't be written goes on recording
/// the sound; the next one that can, writes it.
#[test]
fn a_failed_session_write_at_a_clock_line_keeps_recording() {
    let parent = parent("write-fails");
    let mut r = Recorder::start(&parent, info(8000)).unwrap();
    for s in 1..=10 {
        r.write(&block(8000, 1, s)).unwrap();
    }
    let record_path = r.dir().join(take::RECORD);
    // A folder in session.json's place: the move into place fails.
    fs::remove_file(&record_path).unwrap();
    fs::create_dir_all(record_path.join("held")).unwrap();
    for s in 11..=40 {
        r.write(&block(8000, 1, s)).unwrap();
    }
    assert!(record_path.join("held").is_dir());
    fs::remove_dir_all(&record_path).unwrap();
    for s in 41..=50 {
        r.write(&block(8000, 1, s)).unwrap();
    }
    let dir = killed(r);
    let said_s = record(&dir)["duration_s"].as_f64().unwrap();
    assert!(said_s >= 50.0 - CLOCK_EVERY_S, "{said_s}");
    assert!(sound_on_disk_s(&dir).unwrap() >= said_s);
    let _ = fs::remove_dir_all(&parent);
}

/// A take that couldn't be written for a while lacks far more than its
/// last few seconds (#4032): each hour left in the recording folder is
/// measured against the same hour in the take, as its WAV or its FLAC, an
/// hour kept in the take alone counting for nothing.
#[test]
fn what_the_take_lacks_is_measured_hour_by_hour() {
    let parent = parent("not-in");
    let wav = |dir: &str, name: &str, seconds: usize| {
        let dir = parent.join(dir);
        fs::create_dir_all(&dir).unwrap();
        let sound = crate::audio::Audio {
            sample_rate: 8000,
            samples: vec![0.25; 8000 * seconds],
        };
        crate::audio::write_wav(&dir.join(name), &sound).unwrap();
        dir
    };
    // The first hour is in the take alone (#2040).
    let left = wav("left", "audio-002.wav", 60);
    let listed = serde_json::json!({"started_utc": "2026-12-22T10:00:00Z",
        "segments": ["audio-001.wav", "audio-002.wav"]});
    fs::write(left.join(take::RECORD), listed.to_string()).unwrap();
    let take = wav("take", "audio-001.wav", 90);
    fs::write(take.join(take::RECORD), listed.to_string()).unwrap();
    assert_eq!(sound_not_in(&left, &take), NotIn::Lacks(60.0));
    wav("take", "audio-002.wav", 20);
    assert_eq!(sound_not_in(&left, &take), NotIn::Lacks(40.0));
    wav("take", "audio-002.wav", 55);
    assert_eq!(sound_not_in(&left, &take), NotIn::Seconds);
    // The take longer than what was left lacks nothing.
    wav("take", "audio-002.wav", 70);
    assert_eq!(sound_not_in(&left, &take), NotIn::Seconds);
    // Kept as FLAC on either side, it is the same hour.
    for dir in [&take, &left] {
        let w = dir.join("audio-002.wav");
        crate::flac::encode_wav(&w, &crate::flac::flac_path(&w)).unwrap();
        fs::remove_file(&w).unwrap();
        assert_eq!(sound_not_in(&left, &take), NotIn::Seconds, "{dir:?}");
    }
    // As long as it, but another recording, or not said to be this one
    // (#4493).
    let other = serde_json::json!({"started_utc": "2026-12-22T10:00:01Z"});
    fs::write(take.join(take::RECORD), other.to_string()).unwrap();
    assert_eq!(sound_not_in(&left, &take), NotIn::Unknown);
    assert!(is_another_take(&left, &take));
    fs::remove_file(take.join(take::RECORD)).unwrap();
    assert_eq!(sound_not_in(&left, &take), NotIn::Unknown);
    assert!(!is_another_take(&left, &take), "it can't be told");
    fs::write(take.join(take::RECORD), listed.to_string()).unwrap();
    assert_eq!(sound_not_in(&left, &take), NotIn::Seconds);
    // Sound left that can't be read is never said to be in the take.
    fs::write(left.join("audio-002.flac"), "torn").unwrap();
    assert_eq!(sound_not_in(&left, &take), NotIn::Unknown);
    let _ = fs::remove_dir_all(&parent);
}

/// A take's file cut short on disk still has its whole length in its header
/// (#4728): the sound left is not said to be in it, as WAV or as FLAC,
/// wherever it is cut, and is again once the file is whole.
#[test]
fn a_take_whose_file_is_cut_short_is_not_said_to_hold_the_sound() {
    let parent = parent("cut-short");
    let (left, take) = (parent.join("left"), parent.join("take"));
    let started = serde_json::json!({"started_utc": "2026-12-22T10:00:00Z"});
    for dir in [&left, &take] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(take::RECORD), started.to_string()).unwrap();
    }
    // Under 128 blocks of 4,096 samples, over that, and over 2,048 of them:
    // a block's number takes one, two and three bytes.
    for seconds in [52, 200, 1100] {
        let sound = crate::audio::Audio {
            sample_rate: 8000,
            samples: (0..8000 * seconds)
                .map(|i| (i as f32 * 0.37).sin() * 0.25)
                .collect(),
        };
        let wav = left.join("audio-001.wav");
        crate::audio::write_wav(&wav, &sound).unwrap();
        let flac = crate::flac::flac_path(&wav);
        crate::flac::encode_wav(&wav, &flac).unwrap();
        let flac_bytes = fs::read(&flac).unwrap();
        fs::remove_file(&flac).unwrap();
        for (name, whole) in [
            ("audio-001.wav", fs::read(&wav).unwrap()),
            ("audio-001.flac", flac_bytes),
        ] {
            let there = take.join(name);
            for cut in [
                whole.len() / 4,
                whole.len() * 7 / 10,
                whole.len() * 9 / 10,
                30,
                0,
            ] {
                fs::write(&there, &whole[..cut]).unwrap();
                let said = sound_not_in(&left, &take);
                assert_eq!(said, NotIn::Unknown, "{name}, {seconds} s to {cut} bytes");
            }
            // A WAV cut by its last sample alone, 2 bytes, can be told.
            if name.ends_with(".wav") {
                fs::write(&there, &whole[..whole.len() - 2]).unwrap();
                assert_eq!(sound_not_in(&left, &take), NotIn::Unknown);
            }
            fs::write(&there, &whole).unwrap();
            let said = sound_not_in(&left, &take);
            assert_eq!(said, NotIn::Seconds, "{name}, {seconds} s whole");
            fs::remove_file(&there).unwrap();
        }
    }
    let _ = fs::remove_dir_all(&parent);
}

/// The first hours of a take gone with it (#4167): what was kept of its
/// positions counts from the first sound still there, once, however often
/// it is looked at. An hour gone from between two, nobody can say.
#[test]
fn positions_count_from_the_first_sound_left() {
    let parent = parent("gone-before");
    let mut r = Recorder::start(&parent, info(8000)).unwrap();
    for (part, paused) in [(1..=20, true), (21..=30, true), (31..=40, false)] {
        for s in part {
            r.write(&block(8000, 1, s)).unwrap();
            match s {
                15 => r.moved_to("DD").unwrap(),
                26 => r.moved_to("CU").unwrap(),
                _ => {}
            }
        }
        if paused {
            r.pause().unwrap();
            r.resume("test");
        }
    }
    r.flush().unwrap();
    let _ = r.finish_as_flac(None).unwrap();
    let dir = fs::read_dir(&parent).unwrap().next().unwrap().unwrap();
    let dir = dir.path();
    let entry = |position: &str, from: f64, to: f64| crate::session::RecordingEntry {
        file: ".".into(),
        position: Some(position.into()),
        start_s: Some(from),
        end_s: Some(to),
        masked: vec![[5.0, 6.0], [18.0, 22.0]],
        ..Default::default()
    };
    let m = crate::session::Manifest {
        recordings: vec![entry("DU", 2.0, 14.0), entry("DD", 17.0, 25.0)],
        ..Default::default()
    };
    let file = dir.join(take::MANIFEST);
    fs::write(&file, SO_FAR.to_string() + &toml::to_string(&m).unwrap()).unwrap();
    let whole = fs::read(&file).unwrap();
    let setup = || {
        let r = recorded_setup(&dir).unwrap();
        (r.first_position.unwrap(), r.moves)
    };
    let moves = |m: &[(f64, &str)]| -> Vec<_> { m.iter().map(|m| (m.0, m.1.into())).collect() };
    mend_positions(&dir).unwrap();
    assert_eq!(fs::read(&file).unwrap(), whole, "all of it is there");
    let all = moves(&[(15.0, "DD"), (26.0, "CU")]);
    assert_eq!(setup(), ("DU".into(), all));

    fs::remove_file(dir.join("audio-001.flac")).unwrap();
    assert_eq!(gone_before_s(&dir), Some(20.0));
    assert_eq!(setup(), ("DD".into(), moves(&[(6.0, "CU")])));
    for _ in 0..2 {
        mend_positions(&dir).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        let m: crate::session::Manifest = toml::from_str(&text).unwrap();
        let [e] = &m.recordings[..] else {
            panic!("{text}")
        };
        assert_eq!(e.position.as_deref(), Some("DD"));
        assert_eq!((e.start_s, e.end_s), (Some(0.0), Some(5.0)));
        assert_eq!(e.masked, [[0.0, 2.0]]);
    }

    // None of its positions left: the moves alone say where it was.
    fs::write(&file, &whole).unwrap();
    fs::rename(dir.join("audio-002.flac"), dir.join("2")).unwrap();
    assert_eq!(gone_before_s(&dir), Some(30.0));
    mend_positions(&dir).unwrap();
    assert!(!file.exists());
    assert_eq!(setup(), ("CU".into(), Vec::new()));

    fs::write(&file, &whole).unwrap();
    fs::rename(dir.join("2"), dir.join("audio-001.flac")).unwrap();
    assert_eq!(gone_before_s(&dir), None);
    mend_positions(&dir).unwrap();
    assert!(!file.exists());
    assert!(recorded_setup(&dir).unwrap().unplaced());
    let _ = fs::remove_dir_all(&parent);
}

/// An hour starts an hour after the one before, or where the pause that
/// closed that one early was; sound lost within an hour starts none. A
/// test's hours since full wind, where given, are those where the sound
/// left begins (#4220).
#[test]
fn the_hours_gone_are_counted_by_their_length() {
    let dir = parent("gone-hours");
    fs::create_dir_all(&dir).unwrap();
    let name = |i: usize| format!("audio-00{i}.wav");
    let at = |i: usize, s: u64| serde_json::json!({"segment": name(i), "frame": 8000 * s});
    let about = serde_json::json!({
        "sample_rate": 8000,
        "segments": [name(1), name(2), name(3), name(4)],
        "breaks": [at(1, 50), at(2, 4000), at(3, 5000), at(3, 5100)],
    });
    fs::write(dir.join(take::RECORD), about.to_string()).unwrap();
    for (left, gone_s) in [(4, 8600.0), (3, 5000.0), (2, 3600.0), (1, 0.0)] {
        fs::write(dir.join(name(left)), "").unwrap();
        assert_eq!(gone_before_s(&dir), Some(gone_s), "from {left} on");
        if left == 3 {
            let entry = |wind_h| crate::session::RecordingEntry {
                file: ".".into(),
                wind_h,
                ..Default::default()
            };
            let mut m = crate::session::Manifest {
                recordings: vec![entry(Some(2.0)), entry(None)],
                ..Default::default()
            };
            let file = dir.join(take::MANIFEST);
            fs::write(&file, SO_FAR.to_string() + &toml::to_string(&m).unwrap()).unwrap();
            mend_positions(&dir).unwrap();
            m = toml::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
            let wind: Vec<_> = m.recordings.iter().map(|e| e.wind_h).collect();
            assert_eq!(wind, [Some(3.4), None]);
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

/// With an hour gone from its middle, a saved take keeps its positions up to
/// there and gives none after (#4254); with its first gone, it gives none
/// (#4495). Those of a take with all its sound, an hour of it kept as FLAC,
/// of one kept without its sound, of one stretch with no times, and of a
/// session file written of the sound left all stay as they are listed.
#[test]
fn positions_after_an_hour_gone_from_the_middle_are_not_known() {
    let dir = parent("middle-gone");
    fs::create_dir_all(&dir).unwrap();
    let name = |i: usize| format!("audio-00{i}.wav");
    let about = serde_json::json!({
        "sample_rate": 8000,
        "segments": [name(1), name(2), name(3), name(4)],
        "breaks": [{"segment": name(3), "frame": 8000 * 5000}],
    });
    fs::write(dir.join(take::RECORD), about.to_string()).unwrap();
    let write = |first: &str, list: &[(&str, &str)]| {
        let mut text = first.to_string();
        for (position, times) in list {
            text += &format!("[[recording]]\nfile = \".\"\nposition = \"{position}\"\n{times}\n");
        }
        let under = "[[recorded]]\nposition = \"CR\"\nstart_s = ";
        text += &format!("{under}100.0\nend_s = 6000.0\n{under}5500.0\n");
        fs::write(dir.join(take::MANIFEST), text).unwrap();
    };
    let four = [
        ("DU", "end_s = 3000.0"),
        ("DD", "start_s = 3000.0\nend_s = 5200.0"),
        ("CU", "start_s = 5200.0\nend_s = 9000.0"),
        ("CD", "start_s = 9000.0"),
    ];
    let read = || {
        let (m, entries) = crate::take_path::take_of(&dir).unwrap().unwrap();
        let listed = take::listed_positions(&m, &entries, 12_000.0);
        let mut to: Vec<_> = listed
            .iter()
            .map(|l| (l.3.common(), l.2.unwrap()))
            .collect();
        to.extend(m.recorded.iter().map(|r| ("under", r.end_s.unwrap_or(0.0))));
        to
    };
    let all = [
        ("DU", 3000.0),
        ("DD", 5200.0),
        ("CU", 9000.0),
        ("CD", 12_000.0),
        ("under", 6000.0),
        ("under", 0.0),
    ];
    let here = |files: &[String]| {
        for i in 1..=4 {
            let _ = fs::remove_file(dir.join(name(i)));
            let _ = fs::remove_file(dir.join(as_flac(&name(i))));
        }
        for f in files {
            fs::write(dir.join(f), "").unwrap();
        }
    };
    write("", &four);
    here(&[name(1), as_flac(&name(2)), name(3), name(4)]);
    assert_eq!(read(), all);
    here(&[name(1), name(2), name(4)]);
    let to = [("DU", 3000.0), ("DD", 5000.0), ("under", 5000.0)];
    assert_eq!(read(), to);
    here(&[name(1), name(4)]);
    let to = [("DU", 3000.0), ("DD", 3600.0), ("under", 3600.0)];
    assert_eq!(read(), to);
    let kept = crate::analysis_take::plan_keep(&dir, &Default::default());
    assert_eq!(kept.err().as_deref(), Some(SOUND_GONE));
    here(&[name(2), name(4)]);
    assert_eq!(read(), [], "its first gone too");
    write(OF_SOUND_LEFT, &four);
    assert_eq!(read(), all, "written of the sound left");
    // Its mark stays through an edit to any key, its first one too.
    write("watch = \"A\"\n", &four);
    let file = dir.join(take::MANIFEST);
    let text = of_sound_left(&dir, fs::read_to_string(&file).unwrap());
    fs::write(&file, &text).unwrap();
    crate::library::unname_take(&dir, None, &Default::default()).unwrap();
    assert_eq!(read(), all, "moved to Unsorted Takes");
    let text = fs::read_to_string(&file).unwrap();
    assert!(!text.contains("watch") && of_sound_left(&dir, text.clone()) == text);
    write("audio = false\n", &four);
    assert_eq!(read(), all, "kept without its sound");
    write("", &[("CD", "")]);
    assert_eq!(read()[0], all[3], "one stretch");
    write("", &four);
    here(&[name(3), name(4)]);
    assert_eq!(read(), [], "its first two gone");
    write(OF_SOUND_LEFT, &four);
    assert_eq!(read(), all, "its last part, a crash's");
    write("", &four);
    here(&[]);
    assert_eq!(read(), all);
    let _ = fs::remove_dir_all(&dir);
}

/// A take of one stretch with a time or a mask past an hour that is gone is
/// read up to there, not on the sound that moved up into them (#4496); one
/// whose times all lie before it, or that has none, is read whole. With only
/// its last hour gone nothing moved.
#[test]
fn one_stretch_is_read_only_to_where_its_times_hold() {
    let dir = parent("one-stretch");
    fs::create_dir_all(&dir).unwrap();
    let name = |i: usize| format!("audio-00{i}.wav");
    let about = serde_json::json!({
        "sample_rate": 8000,
        "segments": [name(1), name(2), name(3)],
    });
    fs::write(dir.join(take::RECORD), about.to_string()).unwrap();
    // Each stretch's times, and to where it holds with each hour gone.
    let whole = [None; 3];
    let moved = [Some(0.0), Some(3600.0), None];
    for (times, holds) in [
        ("", whole),
        ("start_s = 2.0", [Some(0.0), None, None]),
        ("masked = [[5.0, 9.0]]", [Some(0.0), None, None]),
        ("start_s = 4000.0", moved),
        ("end_s = 4000.0", moved),
        ("masked = [[5.0, 9.0], [3500.0, 3700.0]]", moved),
    ] {
        let text = format!("[[recording]]\nfile = \".\"\nposition = \"DU\"\n{times}\n");
        fs::write(dir.join(take::MANIFEST), text).unwrap();
        for (gone, to_s) in holds.into_iter().enumerate() {
            for i in 1..=3 {
                let _ = fs::remove_file(dir.join(name(i)));
                if i != gone + 1 {
                    fs::write(dir.join(name(i)), "").unwrap();
                }
            }
            let m = crate::library::manifest_of(&dir).unwrap();
            let e = &m.recordings[0];
            assert_eq!(m.placed_to_s, to_s, "{times}, {} gone", gone + 1);
            let none = to_s.is_some_and(|to| e.start_s.unwrap_or(0.0) >= to);
            assert_eq!(m.sound_gone(e), none, "{times}, {} gone", gone + 1);
            assert!(to_s.is_none_or(|to| none || e.end_s.unwrap() <= to));
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

/// The last part of a take that was never saved, moved into a watch with no
/// session file or with a guided test's brought to it, says its times count
/// over the sound left, so its positions are read there (#4167, #4495); one
/// saved whole, its first file gone since, is told no such thing.
#[test]
fn a_crashed_takes_last_part_keeps_its_positions_in_a_watch() {
    let parent = parent("part-moved");
    let mut r = Recorder::start(&parent, info(8000)).unwrap();
    for i in 0..3 {
        if i > 0 {
            r.pause().unwrap();
            r.resume("test");
        }
        r.write(&block(8000, 10, 10 * (i as u64 + 1))).unwrap();
        r.moved_to(["DD", "CU", "CD"][i]).unwrap();
    }
    let dir = r.finish_as_flac(None).unwrap();
    fs::remove_file(dir.join("audio-001.flac")).unwrap();
    let file = dir.join(take::MANIFEST);
    let read = || {
        let m = crate::library::manifest_of(&dir).unwrap();
        assert_eq!(m.placed_to_s, None);
        let codes = m.recordings.iter().map(|e| e.position.clone().unwrap());
        codes.collect::<Vec<_>>()
    };
    let watch = crate::library::Watch::new("A");
    crate::library::file_take_under(&dir, None, &watch, &Default::default()).unwrap();
    assert_eq!(read()[0], "DD", "from the moves noted");

    let text = "[[recording]]\nfile = \".\"\nposition = \"DU\"\nend_s = 9.0\n\
                [[recording]]\nfile = \".\"\nposition = \"DD\"\nstart_s = 12.0\nend_s = 19.0\n\
                [[recording]]\nfile = \".\"\nposition = \"CU\"\nstart_s = 22.0\nend_s = 29.0\n";
    fs::write(&file, SO_FAR.to_string() + text).unwrap();
    mend_positions(&dir).unwrap();
    crate::library::file_take_under(&dir, None, &watch, &Default::default()).unwrap();
    assert_eq!(read(), ["DD", "CU"], "from its session file");

    // One saved whole, its first file gone since, isn't told so by a move.
    fs::write(&file, text).unwrap();
    let other = crate::library::Watch::new("B");
    crate::library::file_take_under(&dir, None, &other, &Default::default()).unwrap();
    let moved = fs::read_to_string(&file).unwrap();
    assert!(moved != text && !moved.contains(OF_SOUND_LEFT), "{moved}");
    let m = crate::library::manifest_of(&dir).unwrap();
    assert_eq!(m.placed_to_s, Some(0.0));
    let _ = fs::remove_dir_all(&parent);
}
