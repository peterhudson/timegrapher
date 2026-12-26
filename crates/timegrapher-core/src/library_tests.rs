use super::*;

/// A take's listed beat error keeps the Bench card's two decimals, so a
/// good watch's 0.04 ms is never "0.0" and 0.06 never "0.1" (#1267);
/// rate and amplitude at theirs, a rate that rounds to zero unsigned.
#[test]
fn a_takes_figures_keep_the_cards_decimals() {
    assert_eq!(
        figure_texts(Some(-0.04), Some(271.6), Some(-0.04)),
        [Some("0.0".into()), Some("272".into()), Some("0.04".into())]
    );
    assert_eq!(
        figure_texts(Some(2.0), None, Some(0.06)),
        [Some("+2.0".into()), None, Some("0.06".into())]
    );
    // With their units, those it has, for every surface that lists them.
    assert_eq!(
        figure_words(Some(2.0), None, Some(0.06)),
        ["+2.0 s/d", "0.06 ms"]
    );
    assert_eq!(
        figure_words(Some(-12.8), Some(220.0), None),
        ["-12.8 s/d", "220°"]
    );
}

/// A take's reading is kept until what it reads changes: a report
/// written into the take's folder keeps it; a changed session file,
/// kept analysis or sound in a folder of its own doesn't.
#[test]
fn a_takes_reading_stamp_is_what_the_reading_reads() {
    let dir = std::env::temp_dir().join(format!("tg-reading-stamp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("parts")).unwrap();
    fs::write(dir.join("session.toml"), "bph = 28800\n").unwrap();
    fs::write(dir.join("parts").join("audio-001.wav"), [0u8; 64]).unwrap();
    let first = reading_stamp(&dir);
    let whole = stamp(&dir);
    let report = dir.join(crate::take::REPORT_DIR);
    fs::create_dir_all(&report).unwrap();
    fs::write(report.join("summary.json"), "{}").unwrap();
    assert_eq!(reading_stamp(&dir), first);
    assert_ne!(stamp(&dir), whole, "the take's own stamp counts the report");
    fs::write(dir.join("parts").join("audio-001.wav"), [0u8; 96]).unwrap();
    let sound = reading_stamp(&dir);
    assert_ne!(sound, first, "sound in a folder of its own");
    fs::create_dir_all(dir.join(crate::analysis_take::DIR)).unwrap();
    fs::write(
        dir.join(crate::analysis_take::DIR).join("beats.bin"),
        [1u8; 8],
    )
    .unwrap();
    let analysis = reading_stamp(&dir);
    assert_ne!(analysis, sound);
    fs::write(dir.join("session.toml"), "bph = 21600\nlift = 52\n").unwrap();
    assert_ne!(reading_stamp(&dir), analysis);
    let _ = fs::remove_dir_all(&dir);
}

/// Sound written over with other sound of the same size and time changes
/// what a kept reading is checked against (#2742); the stamp asked while
/// the app draws reads no sound, so it stays.
#[test]
fn a_reading_stamp_sees_sound_written_over_at_the_same_size_and_time() {
    let dir = scratch("sound-stamp");
    fs::create_dir_all(&dir).unwrap();
    let sound = dir.join("audio-001.wav");
    // Longer than the spans read of it: a change all through it is seen.
    let size = 2 * usize::try_from(HASHED_UP_TO * crate::beat_cache::SPANS).unwrap();
    fs::write(&sound, vec![1u8; size]).unwrap();
    let when = fs::metadata(&sound).unwrap().modified().unwrap();
    let (kept, drawn) = (reading_stamp(&dir), take_stamp(&dir));
    let (linked, folder) = (path_stamp(&sound), path_stamp(&dir));
    fs::write(&sound, vec![2u8; size]).unwrap();
    let f = fs::File::options().write(true).open(&sound).unwrap();
    f.set_modified(when).unwrap();
    drop(f);
    assert_ne!(reading_stamp(&dir), kept);
    assert_ne!(path_stamp(&sound), linked, "named from outside the take");
    assert_ne!(path_stamp(&dir), folder, "its folder named from outside");
    assert_eq!(take_stamp(&dir), drawn);
    let _ = fs::remove_dir_all(&dir);
}

/// A take's reading stamp changes when a file in it is renamed, and when
/// a file too big to hash is rewritten at another size with its modified
/// time set back; a sound folder linked from outside the take changes
/// its stamp when a file in it does (#2409).
#[test]
fn a_reading_stamp_sees_a_rename_a_new_size_and_a_linked_folder() {
    let root = std::env::temp_dir().join(format!("tg-file-stamp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dir = root.join("take");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.wav"), [0u8; 64]).unwrap();
    let before = reading_stamp(&dir);
    fs::rename(dir.join("a.wav"), dir.join("b.wav")).unwrap();
    assert_ne!(reading_stamp(&dir), before, "a renamed file");

    let big = dir.join("b.wav");
    let size = usize::try_from(HASHED_UP_TO).unwrap() + 1;
    fs::write(&big, vec![0u8; size]).unwrap();
    let when = fs::metadata(&big).unwrap().modified().unwrap();
    let before = reading_stamp(&dir);
    fs::write(&big, vec![0u8; size + 1]).unwrap();
    fs::File::options()
        .write(true)
        .open(&big)
        .unwrap()
        .set_modified(when)
        .unwrap();
    assert_ne!(reading_stamp(&dir), before, "a new size at the old time");

    let linked = root.join("sound");
    fs::create_dir_all(&linked).unwrap();
    fs::write(linked.join("part-001.wav"), [0u8; 64]).unwrap();
    let before = path_stamp(&linked).expect("a folder that is there");
    fs::write(linked.join("part-001.wav"), [0u8; 96]).unwrap();
    assert_ne!(
        path_stamp(&linked).unwrap(),
        before,
        "a file in a linked folder"
    );
    let _ = fs::remove_dir_all(&root);
}

/// A take whose unlock is never found reads its beat error from the
/// drop, as `session` reads it, and so does the reading the app kept
/// for it at its end.
#[test]
fn a_take_whose_unlock_is_never_found_reads_the_drops_beat_error() {
    let dir = std::env::temp_dir().join(format!("tg-unlock-unheard-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    crate::audio::write_wav(
        &dir.join("audio-001.wav"),
        &crate::synth::unlock_unheard(60.0, 0.8),
    )
    .unwrap();
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    let (r, _) = measure_take(&dir).unwrap();
    let be = r.beat_error_ms.expect("the drop's beat error");
    assert!((be - 0.8).abs() < 0.05, "{be}");
    fs::write(
        dir.join("session.json"),
        r#"{"result":{"rate_s_per_day":3.5,"amplitude_deg":null,"beat_error_ms":-0.4,"beat_error_unlock_ms":null}}"#,
    )
    .unwrap();
    let a = read_take(&dir, 0).unwrap().at_end.unwrap();
    assert_eq!(a.beat_error_ms, Some(-0.4));
    let _ = fs::remove_dir_all(&dir);
}

/// A take with no run of 10 s between its masks gives its row no figure at
/// all, as its cards show none, though `session` reads an amplitude in it;
/// with one run long enough, all three (Norm 262 on #3698).
#[test]
fn a_take_with_no_run_to_fit_has_no_figure_in_its_row() {
    let dir = std::env::temp_dir().join(format!("tg-row-no-run-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cfg = crate::synth::SynthConfig {
        duration_s: 16.0,
        ..Default::default()
    };
    let sound = crate::synth::generate(&cfg, |_| 270.0, |_| 0.0);
    crate::audio::write_wav(&dir.join("audio-001.wav"), &sound).unwrap();
    let row = |masked: &str| {
        let entry = format!("file = 'audio-001.wav'\nposition = 'DU'\nsettle_s = 0\n{masked}");
        let text = format!("bph = 28800\n\n[[recording]]\n{entry}");
        fs::write(dir.join("session.toml"), text).unwrap();
        let (r, _) = measure_take(&dir).unwrap();
        assert!(r.watch_heard, "{masked}: {r:?}");
        let source = r.beat_error_source.is_some();
        assert_eq!(source, r.beat_error_ms.is_some());
        [r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms].map(|v| v.is_some())
    };
    assert_eq!(row("masked = [[4.0, 7.0]]\n"), [false; 3]);
    assert_eq!(row("masked = [[1.0, 4.0]]\n"), [true; 3]);
    let _ = fs::remove_dir_all(&dir);
}

/// A write that another writer's file beside it can't reach: one
/// still holding the shared `.tmp` name open (as each save once did)
/// writes into that file, never into the one just put in place, and
/// a write leaves no file of its own behind (#872).
#[test]
fn an_atomic_write_has_a_file_of_its_own() {
    let dir = std::env::temp_dir().join(format!("tg-write-atomic-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("clocks.json");
    let mut other = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(p.with_extension("tmp"))
        .unwrap();
    write_atomic(&p, b"{\"whole\": true}\n").unwrap();
    std::io::Write::write_all(&mut other, b"{\"half").unwrap();
    drop(other);
    let kept = fs::read(&p).unwrap();
    let left: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(kept, b"{\"whole\": true}\n");
    assert!(
        left.iter().all(|n| n == "clocks.json" || n == "clocks.tmp"),
        "{left:?}"
    );
}

/// A kept reading holds the very correction it was read with: one
/// that changes while the take is read (here the store gives another
/// from the one the reading used) is never kept beside it, so the next
/// look sees the change and reads the take again (audit F1 review).
#[test]
fn a_kept_reading_holds_the_correction_it_was_read_with() {
    let dir = std::env::temp_dir().join(format!("tg-reading-used-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    crate::audio::write_wav(
        &dir.join("audio-001.wav"),
        &crate::synth::generate(
            &crate::synth::SynthConfig {
                duration_s: 40.0,
                rate_s_per_day: 5.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        ),
    )
    .unwrap();
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    let used = (50.0, "used by the reading".to_string());
    let (r, kept) = measure_take_with(&dir, |_, _| Ok(Some(used.clone()))).unwrap();
    let now = outside(&dir, kept.first.as_deref()).unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert!(r.calibrated, "{r:?}");
    assert!(kept.first.is_some(), "the correction was asked for");
    assert_eq!(kept.correction, Some(used));
    assert_ne!(now, kept, "a different correction now: read it again");
}

/// A take's facts give the readings it ended on, but not for a test:
/// a Positions Test's or a Power Reserve Test's last window doesn't
/// stand for the test.
#[test]
fn a_tests_facts_leave_out_its_last_window() {
    let t = Take {
        name: "t".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(120.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: Some(AtEnd {
            rate_s_per_day: Some(3.5),
            amplitude_deg: Some(281.0),
            beat_error_ms: Some(-0.4),
            rate_corrected_s_per_day: None,
        }),
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
    };
    assert_eq!(
        t.facts(None),
        ["Dial Up", "2:00", "+3.5 s/d", "281°", "0.40 ms"]
    );
    assert_eq!(
        t.facts(Some(TakeTest::Positions)),
        ["Positions Test", "Dial Up", "2:00"]
    );
    // A Dynamic Poise Test's take names its test and its stops as its pane
    // does, with no one stop's figures as the test's (#2002).
    let poise = Take {
        positions: vec!["9H".into(), "7H30".into()],
        ..t.clone()
    };
    assert_eq!(
        poise.facts(Some(TakeTest::Poise)),
        ["Dynamic Poise Test", "9H, 7H30", "2:00"]
    );
    let r = Take {
        power_reserve: Some(crate::power_reserve::Summary {
            run_s: 5400.0,
            wind_s: 0.0,
            ending: crate::power_reserve::Ending::Stopped,
            position: "DU".into(),
        }),
        ..t
    };
    assert_eq!(r.facts(None), ["Power Reserve 1 h 30 min", "Dial Up"]);
    // A plan Cycle's take gives its power reserve from the plan's wind
    // (#3272; Vernon 361 on #3291).
    let mut cycled = r.clone();
    if let Some(p) = cycled.power_reserve.as_mut() {
        p.wind_s = 23.2 * 3600.0;
    }
    assert_eq!(cycled.facts(None), ["Power Reserve 24 h 42 min", "Dial Up"]);
}

#[test]
fn a_recording_without_a_session_file_is_added_as_a_new_take() {
    let root = scratch("add-recording");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&Watch::new("Pepsi")).unwrap();
    let id = lib.find("Pepsi").unwrap().watch.id.clone();
    let outside = scratch("add-recording-outside");
    fs::create_dir_all(&outside).unwrap();
    let file = outside.join("pepsi_DU.flac");
    fs::write(&file, vec![0u8; 100]).unwrap();
    let written = [
        (
            "session.toml",
            "bph = 28800\n\n[[recording]]\nfile = \".\"\n".to_string(),
        ),
        (
            "session.json",
            "{\"started_utc\": \"2026-10-22T17:00:00Z\"}".to_string(),
        ),
    ];
    let to = lib
        .add_recording(&file, &id, "2026-10-22 10.00 Dial Up", &written)
        .unwrap();
    assert_eq!(to.file_name().unwrap(), "2026-10-22 10.00 Dial Up");
    assert!(to.join("pepsi_DU.flac").is_file() && file.is_file());
    let takes = &lib.find("Pepsi").unwrap().takes;
    assert_eq!(takes.len(), 1);
    assert_eq!(
        takes[0].started_utc.as_deref(),
        Some("2026-10-22T17:00:00Z")
    );
    assert!(!takes[0].incomplete);
    // A folder is copied whole, under a name of its own.
    let again = lib.add_recording(&outside, &id, "2026-10-22 10.00 Dial Up", &written);
    assert!(again.unwrap().join("pepsi_DU.flac").is_file());
    assert_eq!(lib.find("Pepsi").unwrap().takes.len(), 2);
    assert!(lib
        .add_recording(&to, &id, "x", &written)
        .unwrap_err()
        .contains("already in"));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-library-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

/// A standard take folder: a manifest naming `files`, the ones in
/// `present` written, and a session.json.
fn take(dir: &Path, files: &[(&str, &str)], present: usize, started: &str) {
    fs::create_dir_all(dir).unwrap();
    let mut toml = String::from("watch = \"YM42\"\nbph = 28800\n");
    for (f, p) in files {
        toml += &format!("\n[[recording]]\nfile = \"{f}\"\nposition = \"{p}\"\n");
    }
    fs::write(dir.join("session.toml"), toml).unwrap();
    for (f, _) in &files[..present] {
        fs::write(dir.join(f), vec![0u8; 1000]).unwrap();
    }
    fs::write(
        dir.join("session.json"),
        format!(
            r#"{{"started_utc":"{started}","duration_s":120.0,
                "result":{{"rate_s_per_day":3.5,"amplitude_deg":281.0,"beat_error_unlock_ms":-0.4}}}}"#
        ),
    )
    .unwrap();
}

/// Only a watch with nothing in it is taken back (#1275).
#[test]
fn only_an_empty_watch_is_taken_back() {
    let base = scratch("remove-empty");
    let root = base.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&Watch::new("Empty")).unwrap();
    lib.add(&Watch::new("Kept")).unwrap();
    let id = |lib: &Library, n: &str| lib.find(n).unwrap().watch.id.clone();
    let src = base.join("outside");
    take(&src, &[("a.wav", "DU")], 1, "2026-10-22T14:30:00Z");
    let kept = id(&lib, "Kept");
    lib.add_take(&src, &kept, true).unwrap();
    let err = lib.remove_empty(&kept).unwrap_err();
    assert!(err.contains("has takes or photos"), "{err}");
    let empty = id(&lib, "Empty");
    lib.remove_empty(&empty).unwrap();
    assert!(lib.find("Empty").is_none() && lib.find("Kept").is_some());
    assert!(lib.remove_empty(&empty).is_err(), "gone already");
    // An unreadable takes folder (a file in its place) is not empty.
    lib.add(&Watch::new("Unread")).unwrap();
    let (unread, dir) = (id(&lib, "Unread"), lib.find("Unread").unwrap().dir.clone());
    fs::remove_dir_all(dir.join(TAKES)).unwrap();
    fs::write(dir.join(TAKES), "not a folder").unwrap();
    let err = lib.remove_empty(&unread).unwrap_err();
    assert!(err.contains("has takes or photos"), "{err}");
    assert!(dir.join(TAKES).is_file(), "the folder is kept");
    fs::remove_dir_all(base).unwrap();
}

/// A watch with a test plan's run in it is not empty: Remove never takes
/// the run with it (Felix 41 on #3068).
#[test]
fn a_watch_with_a_plan_run_is_not_taken_back() {
    let base = scratch("remove-runs");
    let root = base.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&Watch::new("Planned")).unwrap();
    let w = lib.find("Planned").unwrap();
    let (id, dir) = (w.watch.id.clone(), w.dir.clone());
    let runs = dir.join(crate::plan::store::RUNS);
    fs::create_dir_all(&runs).unwrap();
    fs::write(runs.join("0123456789abcdef.json"), "{}").unwrap();
    let err = lib.remove_empty(&id).unwrap_err();
    assert_eq!(err, "\"Planned\" has test plan runs in it");
    assert!(runs.is_dir(), "the run is kept");
    fs::remove_dir_all(runs).unwrap();
    lib.remove_empty(&id).unwrap();
    fs::remove_dir_all(base).unwrap();
}

/// A take folder's name gives its start when it begins as the app and
/// `timegrapher record` name a take, on a real minute (#1272).
#[test]
fn a_takes_folder_name_gives_its_start() {
    assert_eq!(
        named_start("2026-11-06 18.30 Dial Up").as_deref(),
        Some("2026-11-06T18:30")
    );
    assert_eq!(
        named_start("2028-02-29 00.00").as_deref(),
        Some("2028-02-29T00:00")
    );
    // Every 400th year is a leap year, though a century (#1300).
    assert_eq!(
        named_start("2000-02-29 10.00").as_deref(),
        Some("2000-02-29T10:00")
    );
    for name in [
        "ym42 copied",
        "2026-11-0",
        "2026-13-06 18.30",
        "2026-02-29 18.30",
        "2100-02-29 10.00",
        "2026-11-00 10.00",
        "2026-04-31 18.30",
        "2026-11-06 24.00",
        "2026-11-06 18.60",
        "2026-11-06 18:30",
        "2026/11/06 18.30",
        "2026-11-06 1a.30",
    ] {
        assert_eq!(named_start(name), None, "{name}");
    }
}

/// A take with no `session.json` takes its place, newest first, by the
/// start its folder's name gives, in this computer's time, and counts as
/// the watch's last take (#4266). Those with no start at all are last, by
/// name.
#[test]
fn a_take_with_only_a_named_start_is_in_order() {
    let root = scratch("named-order");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap().join(TAKES);
    let utc = |minute: u32| {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 7, 30).unwrap();
        let t = day.and_hms_opt(16, minute, 0).unwrap();
        let t = t.and_local_timezone(chrono::Local).unwrap().to_utc();
        t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    };
    // Names that would sort otherwise.
    for (name, started) in [
        ("a after", Some(utc(8))),
        ("2026-07-30 16.07 Dial Up", None),
        ("z before", Some(utc(6))),
        ("yy copied", None),
        ("zz copied", None),
    ] {
        let d = dir.join(name);
        take(
            &d,
            &[("take.flac", "DU")],
            1,
            started.as_deref().unwrap_or(""),
        );
        if started.is_none() {
            fs::remove_file(d.join("session.json")).unwrap();
        }
    }
    lib.scan();
    let names = |lib: &Library| -> Vec<String> {
        lib.watches[0]
            .takes
            .iter()
            .map(|t| t.name.clone())
            .collect()
    };
    let order = [
        "a after",
        "2026-07-30 16.07 Dial Up",
        "z before",
        "zz copied",
        "yy copied",
    ];
    assert_eq!(names(&lib), order);
    fs::remove_dir_all(dir.join("a after")).unwrap();
    lib.scan();
    let last = lib.watches[0].last_start().unwrap();
    let last = last.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    assert_eq!(last, utc(7), "the named one is the last");
    // The name's time is the zone's own, 7 hours west here, not UTC.
    let west = chrono::FixedOffset::west_opt(7 * 3600).unwrap();
    let start = lib.watches[0].takes[0].start_in(&west).unwrap();
    assert_eq!(start.to_rfc3339(), "2026-07-30T23:07:00+00:00");
    fs::remove_dir_all(&root).unwrap();
}

/// The last part of a take whose first hours are gone is as long as the
/// sound left, not as the whole take its `session.json` still tells of
/// (#4227). With every hour there, or no sound kept, that file says.
#[test]
fn the_last_part_of_a_take_is_as_long_as_its_sound() {
    let dir = scratch("last-part");
    fs::create_dir_all(dir.join("analysis")).unwrap();
    let hour = |i: usize| dir.join(format!("audio-00{i}.wav"));
    for (i, s) in [(1, 30.0), (2, 15.25), (3, 4.0)] {
        let samples = vec![0.0; (8000.0 * s) as usize];
        let sample_rate = 8000;
        crate::audio::write_wav(
            &hour(i),
            &crate::audio::Audio {
                samples,
                sample_rate,
            },
        )
        .unwrap();
    }
    let entries = "[[recording]]\nfile = '.'\nposition = 'DU'\nend_s = 9.0\n\
                   [[recording]]\nfile = '.'\nposition = 'DD'\nstart_s = 9.0\n";
    fs::write(dir.join("session.toml"), entries).unwrap();
    let listed = r#"["audio-001.wav", "audio-002.wav", "audio-003.wav"]"#;
    let record = format!(r#"{{"duration_s": 49.5, "segments": {listed}}}"#);
    fs::write(dir.join("session.json"), record).unwrap();
    let long = || read_take(&dir, 0).unwrap().duration_s;
    assert_eq!(long(), Some(49.5));
    fs::remove_file(hour(1)).unwrap();
    assert_eq!(long(), Some(19.25));
    fs::remove_file(hour(2)).unwrap();
    assert_eq!(long(), Some(4.0));
    fs::write(
        dir.join("session.toml"),
        format!("audio = false\n{entries}"),
    )
    .unwrap();
    assert_eq!(long(), Some(49.5));
    let _ = fs::remove_dir_all(&dir);
}

/// A take copied in by hand, with no `session.json`, still has a
/// length: its sound's, from the files' headers, over every file the
/// manifest lists (#1272). When it started stays unknown, never
/// guessed; a `session.json` that says how long wins.
#[test]
fn a_take_copied_in_without_its_record_is_as_long_as_its_sound() {
    let dir = scratch("no-record");
    fs::create_dir_all(dir.join("hours")).unwrap();
    let audio = |s: f64| crate::audio::Audio {
        samples: vec![0.0; (8000.0 * s) as usize],
        sample_rate: 8000,
    };
    crate::audio::write_wav(&dir.join("take.wav"), &audio(90.0)).unwrap();
    crate::audio::write_wav(&dir.join("hours/audio-001.wav"), &audio(30.0)).unwrap();
    crate::audio::write_wav(&dir.join("hours/audio-002.wav"), &audio(15.25)).unwrap();
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = 'take.wav'\nposition = 'DU'\n\
         \n[[recording]]\nfile = 'hours'\nposition = 'DD'\n",
    )
    .unwrap();
    let t = read_take(&dir, 0).unwrap();
    assert_eq!(t.started_utc, None);
    // Its folder isn't named as a take: no start from it either.
    assert_eq!(t.named_start, None);
    assert_eq!(t.duration_s, Some(135.25));
    assert_eq!(t.facts(None), ["Dial Up, Dial Down", "2:15"]);
    // One file split into two entries, each a stretch of it, is one
    // sound: its length counts once.
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = 'take.wav'\nposition = 'DU'\nend_s = 40.0\n\
         \n[[recording]]\nfile = 'take.wav'\nposition = 'DD'\nstart_s = 40.0\n\
         \n[[recording]]\nfile = 'hours'\nposition = 'CU'\n",
    )
    .unwrap();
    assert_eq!(read_take(&dir, 0).unwrap().duration_s, Some(135.25));
    fs::write(dir.join("session.json"), r#"{"duration_s":140.0}"#).unwrap();
    assert_eq!(read_take(&dir, 0).unwrap().duration_s, Some(140.0));
    // Sound whose headers hold no samples gives no length, not 0:00
    // (#1300).
    fs::remove_file(dir.join("session.json")).unwrap();
    let empty = dir.join("empty");
    fs::create_dir_all(&empty).unwrap();
    crate::audio::write_wav(&empty.join("take.wav"), &audio(0.0)).unwrap();
    fs::write(
        empty.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = 'take.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    assert_eq!(read_take(&empty, 0).unwrap().duration_s, None);
    fs::write(dir.join("session.json"), r#"{"duration_s":140.0}"#).unwrap();
    // One whose sound isn't all there has no length to give.
    fs::remove_file(dir.join("session.json")).unwrap();
    fs::remove_file(dir.join("take.wav")).unwrap();
    let t = read_take(&dir, 0).unwrap();
    assert!(t.incomplete && t.duration_s.is_none(), "{t:?}");
    // A folder named as the app names a take gives its start, until a
    // session.json records one.
    let named = dir.join("2026-11-06 18.30 Dial Up");
    fs::create_dir_all(&named).unwrap();
    crate::audio::write_wav(&named.join("take.wav"), &audio(60.0)).unwrap();
    fs::write(
        named.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = 'take.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    let t = read_take(&named, 0).unwrap();
    assert_eq!(t.named_start.as_deref(), Some("2026-11-06T18:30"));
    assert_eq!(t.duration_s, Some(60.0));
    fs::write(
        named.join("session.json"),
        r#"{"started_utc":"2026-11-07T01:30:00Z"}"#,
    )
    .unwrap();
    let t = read_take(&named, 0).unwrap();
    assert_eq!(t.started_utc.as_deref(), Some("2026-11-07T01:30:00Z"));
    assert_eq!(t.named_start, None);
    let _ = fs::remove_dir_all(&dir);
}

/// The rate a take keeps is as heard; its clock log corrects it, as
/// reading the take does, and without a log it stays as heard.
#[test]
fn a_takes_rate_at_its_end_is_corrected_from_its_clock_log() {
    let dir = scratch("clock-log");
    fs::create_dir_all(&dir).unwrap();
    let audio = crate::audio::Audio {
        samples: vec![0.0; 8000 * 120],
        sample_rate: 8000,
    };
    crate::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    // The card's clock 50 ppm off the computer's.
    let mut log = String::from("unix_s,frames\n");
    for k in 0..13 {
        let audio_s = 10.0 * k as f64;
        log += &format!(
            "{:.6},{}\n",
            1_700_000_000.0 + audio_s * (1.0 + 50e-6),
            (audio_s * 8000.0) as u64
        );
    }
    fs::write(dir.join("clock.csv"), log).unwrap();
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = '.'\nposition = 'DU'\nclock = 'clock.csv'\n",
    )
    .unwrap();
    fs::write(
        dir.join("session.json"),
        r#"{"result":{"rate_s_per_day":3.5,"amplitude_deg":281.0,"beat_error_unlock_ms":-0.4}}"#,
    )
    .unwrap();
    let a = read_take(&dir, 0).unwrap().at_end.unwrap();
    assert_eq!(a.rate_s_per_day, Some(3.5));
    let fit = crate::take::clock_of_files(
        &dir,
        Some("clock.csv"),
        &[dir.join("audio-001.wav")],
        None,
        None,
    )
    .unwrap()
    .unwrap();
    assert!((fit.ppm.abs() - 50.0).abs() < 0.5, "{}", fit.ppm);
    let want = crate::clockstore::correct_rate(3.5, fit.ppm);
    assert_eq!(a.rate_corrected_s_per_day, Some(want));
    assert!((want - 3.5).abs() > 4.0, "{want}");
    assert_eq!(a.rate(), Some(want));
    // A log that can't be read leaves the rate as heard.
    fs::write(dir.join("clock.csv"), "unix_s,frames\n").unwrap();
    let a = read_take(&dir, 0).unwrap().at_end.unwrap();
    assert_eq!(a.rate_corrected_s_per_day, None);
    assert_eq!(a.rate(), Some(3.5));
}

/// A take whose recording carries USB lines keeps its rate corrected
/// by them, not by its clock log, which then only places breaks: as
/// reading the take and `timegrapher series` do.
/// A take in `dir` whose minute of sound carries USB lines from a card
/// 20 ppm slow, with a clock log that would correct on its own at 50 ppm
/// and an end rate of 3.5 s/d.
fn usb_take(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let fs_hz = 48_000u32;
    let n = fs_hz as usize * 60;
    // Quiet noise, and USB lines at 5, 6 and 7 kHz from a card 20 ppm
    // slow.
    let mut s = 7u64;
    let mut samples: Vec<f32> = (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (((s >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 0.02) as f32
        })
        .collect();
    for (f, a) in [(5000.0, 0.002), (6000.0, 0.003), (7000.0, 0.002)] {
        let f = f * (1.0 + 20e-6);
        for (i, v) in samples.iter_mut().enumerate() {
            *v += (a * (std::f64::consts::TAU * f * i as f64 / fs_hz as f64).sin()) as f32;
        }
    }
    let audio = crate::audio::Audio {
        samples,
        sample_rate: fs_hz,
    };
    crate::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    // A log that would correct on its own, at 50 ppm.
    let mut log = String::from("unix_s,frames\n");
    for k in 0..13 {
        let audio_s = 5.0 * k as f64;
        log += &format!(
            "{:.6},{}\n",
            1_700_000_000.0 + audio_s * (1.0 + 50e-6),
            (audio_s * fs_hz as f64) as u64
        );
    }
    fs::write(dir.join("clock.csv"), log).unwrap();
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = '.'\nposition = 'DU'\nclock = 'clock.csv'\n",
    )
    .unwrap();
    fs::write(
        dir.join("session.json"),
        r#"{"result":{"rate_s_per_day":3.5,"amplitude_deg":281.0,"beat_error_unlock_ms":-0.4}}"#,
    )
    .unwrap();
}

#[test]
fn a_takes_usb_lines_set_its_rate_over_its_clock_log() {
    let dir = scratch("usb-lines");
    usb_take(&dir);
    let a = read_take(&dir, 0).unwrap().at_end.unwrap();
    let usb = crate::clock::usb_lines(&[dir.join("audio-001.wav")])
        .unwrap()
        .expect("lines found");
    assert!((usb.ppm + 20.0).abs() < 0.5, "{}", usb.ppm);
    // Core's reading of them, for every surface, is the same.
    let files = [dir.join("audio-001.wav")];
    assert_eq!(crate::take::usb(&files).unwrap(), Some(usb));
    let want = crate::clockstore::correct_rate(3.5, usb.ppm);
    assert_eq!(a.rate_corrected_s_per_day, Some(want));
    // Without a clock log the USB lines still set it, as reading the
    // take does.
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    let a = read_take(&dir, 0).unwrap().at_end.unwrap();
    assert_eq!(a.rate_corrected_s_per_day, Some(want));
}

/// The library row reads a take's USB lines across its parts (#2991): a
/// take whose first part is under 30 s, its break listed, has the lines
/// of both, and the cache keys on every part and the `session.json`
/// whose breaks cut them, not the first part alone.
#[test]
fn a_takes_row_reads_the_usb_lines_of_every_part() {
    let dir = scratch("usb-parts");
    usb_take(&dir);
    let whole = crate::audio::load(&dir.join("audio-001.wav")).unwrap();
    let cut = 12 * whole.sample_rate as usize;
    for (name, part) in [
        ("audio-001.wav", &whole.samples[..cut]),
        ("audio-002.wav", &whole.samples[cut..]),
    ] {
        let a = crate::audio::Audio {
            samples: part.to_vec(),
            sample_rate: whole.sample_rate,
        };
        crate::audio::write_wav(&dir.join(name), &a).unwrap();
    }
    fs::write(
        dir.join("session.json"),
        format!(
            r#"{{"segments":["audio-001.wav","audio-002.wav"],"breaks":[{{"audio_s":12.0,"frame":{cut},"gap_s":0.0}}]}}"#
        ),
    )
    .unwrap();
    let files = [dir.join("audio-001.wav"), dir.join("audio-002.wav")];
    assert_eq!(crate::clock::usb_lines(&files[..1]).unwrap(), None);
    let usb = usb_read(&files).expect("the lines of both parts");
    assert!((usb.ppm + 20.0).abs() < 0.5, "{}", usb.ppm);
    assert_eq!(usb_seen(&files), Some(Some(usb)));
    let key: Vec<PathBuf> = usb_key(&files).unwrap().into_iter().map(|k| k.0).collect();
    assert_eq!(
        key,
        [files[0].clone(), files[1].clone(), dir.join("session.json")]
    );
    // The first part alone is another read, with no lines.
    assert_eq!(usb_read(&files[..1]), None);
}

/// The end rate a take's USB lines correct, as [`usb_take`] makes it.
fn usb_take_rate(dir: &Path) -> f64 {
    let usb = crate::clock::usb_lines(&[dir.join("audio-001.wav")])
        .unwrap()
        .expect("lines found");
    crate::clockstore::correct_rate(3.5, usb.ppm)
}

/// The app's scans leave a take's clock for later, so the frame doesn't
/// wait on its sound (#2413): the take keeps its rate as heard, and is
/// listed as unread until its USB lines are read on a thread of its own.
/// A scan after that gives the take the corrected rate a scan that reads
/// the clock at once gives, and the cache keeps it.
#[test]
fn a_scan_can_leave_a_takes_clock_for_later() {
    let root = scratch("clocks-later");
    Library::create(&root).unwrap();
    let dir = root.join(UNSORTED).join(TAKES).join("t");
    usb_take(&dir);
    let mut lib = Library::open(&root).unwrap();
    let a = lib.unsorted.takes[0].at_end.clone().unwrap();
    assert_eq!(a.rate_s_per_day, Some(3.5));
    assert_eq!(a.rate_corrected_s_per_day, None);
    assert_eq!(lib.clocks_unread(), std::slice::from_ref(&dir));
    // Unread, it is read again at each scan until its clock is read.
    lib.scan();
    assert_eq!(lib.clocks_unread(), std::slice::from_ref(&dir));
    read_clock(&dir);
    lib.scan();
    let want = usb_take_rate(&dir);
    let a = lib.unsorted.takes[0].at_end.clone().unwrap();
    assert_eq!(a.rate_corrected_s_per_day, Some(want));
    assert!(lib.clocks_unread().is_empty());
    let cache: Cache = serde_json::from_slice(&fs::read(root.join(CACHE_FILE)).unwrap()).unwrap();
    assert!(cache.clocks_unread.is_empty());
    let kept = &cache.takes.values().next().unwrap().1;
    assert_eq!(
        kept.at_end.as_ref().unwrap().rate_corrected_s_per_day,
        Some(want)
    );
    let _ = fs::remove_dir_all(&root);
}

/// Opened to read only, as the command line lists it, the library leaves
/// the takes' clocks for later too: reading them all took minutes before
/// `watches list` said a word (#4431).
#[test]
fn a_library_only_read_leaves_the_clocks_for_later() {
    let root = scratch("clocks-later-cli");
    Library::create(&root).unwrap();
    let dir = root.join(UNSORTED).join(TAKES).join("t");
    usb_take(&dir);
    let mut lib = Library::read(&root).unwrap();
    assert_eq!(lib.clocks_unread(), std::slice::from_ref(&dir));
    read_clock(&dir);
    lib.scan();
    let a = lib.unsorted.takes[0].at_end.clone().unwrap();
    assert_eq!(a.rate_corrected_s_per_day, Some(usb_take_rate(&dir)));
    assert!(lib.clocks_unread().is_empty());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_library_lists_its_watches_and_their_takes() {
    let root = scratch("lists");
    let mut lib = Library::create(&root).unwrap();
    assert!(lib.watches.is_empty());
    let mut w = Watch::new("Yacht-Master 42 replica");
    w.calibre = Some("Dandong 3235".into());
    w.bph = Some(28800);
    w.fields.push(Field {
        label: "Serial Number".into(),
        kind: FieldKind::Text,
        value: "X123".into(),
    });
    let dir = lib.add(&w).unwrap();
    assert_eq!(file_name(&dir), "Yacht-Master 42 replica");
    let takes = dir.join(TAKES);
    take(
        &takes.join("2026-10-20 14.32 Dial Up"),
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-20T21:32:00Z",
    );
    take(
        &takes.join("2026-10-21 09.10"),
        &[
            ("take_part01-001.flac", "DU"),
            ("take_part02-001.flac", "DD"),
        ],
        1,
        "2026-10-21T16:10:00Z",
    );
    fs::write(dir.join(PHOTOS).join("dial.jpg"), b"jpeg").unwrap();
    fs::write(dir.join(PHOTOS).join("notes.txt"), b"not a photo").unwrap();
    lib.scan();
    let e = &lib.watches[0];
    assert_eq!(e.watch, w);
    assert_eq!(e.photos, [dir.join(PHOTOS).join("dial.jpg")]);
    let names: Vec<&str> = e.takes.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["2026-10-21 09.10", "2026-10-20 14.32 Dial Up"]);
    // The six-position take is missing its second file.
    assert!(e.takes[0].incomplete);
    assert!(!e.takes[1].incomplete);
    assert_eq!(e.takes[0].positions, ["DU", "DD"]);
    let one = &e.takes[1];
    assert!(one.audio);
    assert_eq!(one.duration_s, Some(120.0));
    assert_eq!(
        one.at_end,
        Some(AtEnd {
            rate_s_per_day: Some(3.5),
            amplitude_deg: Some(281.0),
            beat_error_ms: Some(-0.4),
            rate_corrected_s_per_day: None,
        })
    );
    let file_bytes = |t: &str| -> u64 {
        fs::read_dir(takes.join(t))
            .unwrap()
            .map(|e| e.unwrap().metadata().unwrap().len())
            .sum()
    };
    assert_eq!(one.bytes, file_bytes("2026-10-20 14.32 Dial Up"));
    assert_eq!(
        lib.bytes(),
        file_bytes("2026-10-20 14.32 Dial Up") + file_bytes("2026-10-21 09.10")
    );
    // Found again from the folders alone, after the library is moved.
    let moved = scratch("lists-moved");
    let takes = lib.watches[0].takes.clone();
    lib.unlock();
    move_library(&root, &moved).unwrap();
    assert!(!root.exists());
    let again = Library::open(&moved).unwrap();
    assert_eq!(again.watches[0].watch, w);
    assert_eq!(again.watches[0].takes, takes);
    let _ = fs::remove_dir_all(&moved);
}

#[test]
fn a_take_kept_as_analysis_only_reads_as_such() {
    let root = scratch("analysis-only");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    let t = dir.join(TAKES).join("2026-10-22 22.00 Dial Up");
    take(
        &t,
        &[("take_part01-001.flac", "DU")],
        0,
        "2026-10-23T05:00:00Z",
    );
    let toml = fs::read_to_string(t.join("session.toml")).unwrap();
    fs::write(t.join("session.toml"), format!("audio = false\n{toml}")).unwrap();
    lib.scan();
    let k = &lib.watches[0].takes[0];
    assert!(!k.audio);
    // Without its analysis/ folder it is incomplete; with it, whole,
    // though its sound files are gone.
    assert!(k.incomplete);
    fs::create_dir(t.join("analysis")).unwrap();
    lib.scan();
    assert!(!lib.watches[0].takes[0].incomplete);
    // Its length, with no session.json to give it, is the analysis's.
    // A header that doesn't read as the analysis gives none.
    let _ = fs::remove_file(t.join("session.json"));
    let header = t.join("analysis").join("analysis.json");
    fs::write(&header, r#"{"duration_s": 3600.0}"#).unwrap();
    lib.scan();
    assert_eq!(lib.watches[0].takes[0].duration_s, None);
    let log = crate::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: 3600.0,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: Vec::new(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let stored = crate::analysis_take::from_log(
        log,
        &crate::stream::StreamConfig::default(),
        2,
        serde_json::Value::Null,
    );
    crate::analysis_take::write(&t, &stored).unwrap();
    lib.scan();
    assert_eq!(lib.watches[0].takes[0].duration_s, Some(3600.0));
    // A layout from a newer version gives none either. Its name is
    // longer, so the take's fingerprint changes even when the rewrite
    // lands within the same modified-time tick.
    let text = fs::read_to_string(&header).unwrap();
    fs::write(
        &header,
        text.replace(crate::analysis_take::FORMAT, "timegrapher.analysis/99"),
    )
    .unwrap();
    lib.scan();
    assert_eq!(lib.watches[0].takes[0].duration_s, None);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_cache_is_used_until_a_take_changes() {
    let root = scratch("cache");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Daytona")).unwrap();
    let t = dir.join(TAKES).join("2026-10-20 10.00 Dial Up");
    take(
        &t,
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-20T17:00:00Z",
    );
    // A take whose clock isn't read is read again at every scan.
    read_clock(&t);
    lib.scan();
    assert!(root.join(CACHE_FILE).is_file());
    // A cache entry is trusted while the take's files are unchanged...
    let cache = fs::read_to_string(root.join(CACHE_FILE)).unwrap();
    fs::write(root.join(CACHE_FILE), cache.replace("3.5", "9.5")).unwrap();
    lib.scan();
    let rate = |l: &Library| {
        l.watches[0].takes[0]
            .at_end
            .as_ref()
            .unwrap()
            .rate_s_per_day
    };
    assert_eq!(rate(&lib), Some(9.5));
    // ...and read afresh when they change.
    fs::write(t.join("clock.csv"), "x\n").unwrap();
    lib.scan();
    assert_eq!(rate(&lib), Some(3.5));
    // A cache that is gone or unreadable is made again.
    fs::write(root.join(CACHE_FILE), "not json").unwrap();
    lib.scan();
    assert_eq!(rate(&lib), Some(3.5));
    // A cache an earlier build wrote, in an older format, is not used.
    lib.scan();
    let cache = fs::read_to_string(root.join(CACHE_FILE)).unwrap();
    let want = format!("\"format\":{CACHE_FORMAT}");
    assert!(cache.contains(&want), "{cache}");
    let old = cache.replace("3.5", "9.5").replace(&want, "\"format\":1");
    fs::write(root.join(CACHE_FILE), old).unwrap();
    lib.scan();
    assert_eq!(rate(&lib), Some(3.5));
    // Nor one from the build before USB lines corrected a take's rate.
    let cache = fs::read_to_string(root.join(CACHE_FILE)).unwrap();
    let old = cache.replace("3.5", "9.5").replace(&want, "\"format\":2");
    fs::write(root.join(CACHE_FILE), old).unwrap();
    lib.scan();
    assert_eq!(rate(&lib), Some(3.5));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn names_are_unique_and_folders_safe_everywhere() {
    let root = scratch("names");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&Watch::new("Seiko 5")).unwrap();
    assert!(lib.add(&Watch::new("  seiko 5 ")).is_err());
    assert!(lib.add(&Watch::new("   ")).is_err());
    // Another name that cleans to the same folder gets a number.
    let a = lib.add(&Watch::new("Omega: 321")).unwrap();
    let b = lib.add(&Watch::new("Omega? 321")).unwrap();
    assert_eq!(file_name(&a), "Omega- 321");
    assert_eq!(file_name(&b), "Omega- 321 2");
    assert_eq!(lib.find("omega? 321").unwrap().watch.name, "Omega? 321");
    // Renaming a watch keeps its folder; taking another's name is refused.
    let mut w = lib.find("Omega: 321").unwrap().watch.clone();
    w.name = "Speedmaster".into();
    lib.update(&w).unwrap();
    assert_eq!(lib.find("Speedmaster").unwrap().dir, a);
    w.name = "Seiko 5".into();
    assert!(lib.update(&w).is_err());
    assert_eq!(folder_name("CON"), "CON_");
    assert_eq!(folder_name("lpt1.txt"), "lpt1_.txt");
    assert_eq!(folder_name("Com2"), "Com2_");
    assert_eq!(folder_name("COM¹"), "COM¹_");
    assert_eq!(folder_name("CONSOLE"), "CONSOLE");
    assert_eq!(folder_name("COM10"), "COM10");
    assert_eq!(folder_name("Tudor..."), "Tudor");
    assert_eq!(folder_name("a/b\\c\u{7}"), "a-b-c-");
    assert_eq!(folder_name(""), "Watch");
    assert_eq!(folder_name(&"x".repeat(300)).len(), 100);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_library_is_made_only_in_an_empty_folder_and_read_by_its_version() {
    let root = scratch("create");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("something.txt"), "x").unwrap();
    assert!(Library::create(&root).is_err());
    assert!(Library::open(&root)
        .unwrap_err()
        .contains("not an Open Timegrapher Watches folder"));
    assert!(Library::open_or_create(&root).is_err());
    fs::remove_file(root.join("something.txt")).unwrap();
    Library::open_or_create(&root).unwrap();
    fs::write(root.join(LIBRARY_FILE), "format = 99\n").unwrap();
    assert!(Library::open(&root).unwrap_err().contains("newer version"));
    // A move never lands on files already there.
    let other = scratch("create-other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("keep.txt"), "x").unwrap();
    fs::write(root.join(LIBRARY_FILE), "format = 1\n").unwrap();
    assert!(move_library(&root, &other).is_err());
    assert!(move_library(&root, &root.join("inside")).is_err());
    // Nor inside itself by way of a link to it.
    #[cfg(unix)]
    {
        let link = scratch("create-link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        // Lexically outside the library, so only the links followed
        // find it inside.
        let refused = move_library(&root, &link.join("inside")).unwrap_err();
        assert!(refused.contains("inside itself"), "{refused}");
        let _ = fs::remove_file(&link);
    }
    assert!(Library::is_library(&root) && other.join("keep.txt").is_file());
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&other);
}

/// Onto another disk the library is copied, checked, and only then
/// removed, its library.toml first.
#[test]
fn a_move_onto_another_disk_copies_then_removes() {
    let root = scratch("across");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    take(
        &dir.join(TAKES).join("2026-10-20 10.00 Dial Up"),
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-20T17:00:00Z",
    );
    // A read-only file is copied, and stays read-only.
    let locked = dir.join(PHOTOS).join("dial.jpg");
    fs::write(&locked, b"jpeg").unwrap();
    let mut ro = fs::metadata(&locked).unwrap().permissions();
    ro.set_readonly(true);
    fs::set_permissions(&locked, ro).unwrap();
    // An old file keeps its modification time.
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    let notes = dir.join("notes.txt");
    fs::write(&notes, b"serviced").unwrap();
    fs::File::options()
        .write(true)
        .open(&notes)
        .unwrap()
        .set_modified(old)
        .unwrap();
    lib.scan();
    let takes = lib.watches[0].takes.clone();
    drop(lib);
    let to = scratch("across-to");
    // Removing a read-only file fails on Windows; the whole library is
    // at `to` either way.
    let moved = copy_across(&root, &to, None).unwrap();
    let notes = to.join(file_name(&dir)).join("notes.txt");
    assert_eq!(fs::metadata(&notes).unwrap().modified().unwrap(), old);
    // The lock is not copied.
    assert!(!to.join(LOCK_FILE).exists());
    let copy = to.join(file_name(&dir)).join(PHOTOS).join("dial.jpg");
    assert_eq!(fs::read(&copy).unwrap(), b"jpeg");
    assert!(fs::metadata(&copy).unwrap().permissions().readonly());
    if cfg!(windows) {
        if moved.is_some() {
            let mut rw = fs::metadata(&locked).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            rw.set_readonly(false);
            fs::set_permissions(&locked, rw).unwrap();
            let _ = fs::remove_dir_all(&root);
        }
    } else {
        assert_eq!(moved, None);
    }
    assert!(!root.exists());
    let moved = Library::open(&to).unwrap();
    assert_eq!(moved.watches[0].takes, takes);
    let _ = fs::remove_dir_all(&to);
}

/// A link, or a special file such as a named pipe (which would never
/// finish reading) or a socket, stops a copy onto another disk; the copy is removed and the library left.
#[cfg(unix)]
#[test]
fn a_move_onto_another_disk_refuses_links_and_special_files() {
    let root = scratch("special");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    drop(lib);
    let outside = scratch("special-outside");
    fs::write(&outside, b"not the library's").unwrap();
    let link = dir.join(PHOTOS).join("dial.jpg");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    let to = scratch("special-to");
    let refused = copy_across(&root, &to, None).unwrap_err();
    assert!(refused.contains("link or a special file"), "{refused}");
    assert!(!to.exists());
    assert!(Library::is_library(&root) && link.is_symlink());
    fs::remove_file(&link).unwrap();
    // A socket, made without starting a program (a program started
    // while another test drops a lock would hold it a moment).
    let socket = std::os::unix::net::UnixListener::bind(dir.join("socket")).unwrap();
    let refused = copy_across(&root, &to, None).unwrap_err();
    assert!(refused.contains("link or a special file"), "{refused}");
    assert!(!to.exists());
    drop(socket);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_file(&outside);
}

/// A take whose session file names its whole folder, as the app's own
/// takes do, is complete while the folder holds its sound.
#[test]
fn a_take_naming_its_folder_is_complete_with_its_sound() {
    let root = scratch("folder-entry");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    let t = dir.join(TAKES).join("2026-10-22 09.15");
    take(&t, &[(".", "DU")], 0, "2026-10-22T16:15:00Z");
    lib.scan();
    assert!(lib.watches[0].takes[0].incomplete, "no sound yet");
    fs::write(t.join("take_part01-001.flac"), vec![0u8; 1000]).unwrap();
    lib.scan();
    assert!(!lib.watches[0].takes[0].incomplete);
    let _ = fs::remove_dir_all(&root);
}

/// Reading a library to list it (the command line) takes no lock and
/// writes nothing, so it neither shuts out the app nor is shut out.
#[test]
fn a_library_read_to_list_it_takes_no_lock_and_writes_nothing() {
    let root = scratch("read");
    let mut app = Library::create(&root).unwrap();
    let dir = app.add(&Watch::new("Pepsi")).unwrap();
    take(
        &dir.join(TAKES).join("2026-10-22 09.15"),
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-22T16:15:00Z",
    );
    let _ = fs::remove_file(root.join(CACHE_FILE));
    let mut listed = Library::read(&root).unwrap();
    assert_eq!(listed.watches[0].takes.len(), 1);
    assert!(listed.read_only.is_some());
    assert!(!root.join(CACHE_FILE).exists(), "the cache is left alone");
    assert!(listed.add(&Watch::new("Daytona")).is_err());
    // The app, which has it open, still changes it; and a copy opened
    // while the command line reads it is not made read-only.
    app.add(&Watch::new("Daytona")).unwrap();
    drop(app);
    let reopened = Library::open(&root).unwrap();
    assert_eq!(reopened.read_only, None);
    listed.scan();
    assert_eq!(listed.watches.len(), 2);
    drop(reopened);
    let _ = fs::remove_dir_all(&root);
}

/// A take made with Quick Listen is listed in Unsorted, counted in
/// the library's size, can be renamed or deleted there, and is filed
/// under a watch by a move. No watch can take Unsorted's name, and a
/// folder called Unsorted that holds a watch is left to it.
#[test]
fn photos_are_copied_in_under_free_names_and_deleted_one_at_a_time() {
    let root = scratch("photos");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    let id = lib.watches[0].watch.id.clone();
    let from = root.join("from phone");
    fs::create_dir_all(&from).unwrap();
    let a = from.join("IMG_0001.HEIC");
    let b = from.join("dial.jpg");
    fs::write(&a, b"heic").unwrap();
    fs::write(&b, b"jpeg").unwrap();
    let added = lib.add_photos(&id, &[a.clone(), b.clone()]).unwrap();
    let photos = dir.join(PHOTOS);
    assert_eq!(
        added,
        [photos.join("IMG_0001.HEIC"), photos.join("dial.jpg")]
    );
    // The same again: numbered, the first copies untouched.
    let again = lib.add_photos(&id, std::slice::from_ref(&b)).unwrap();
    assert_eq!(again, [photos.join("dial 2.jpg")]);
    assert_eq!(fs::read(&again[0]).unwrap(), b"jpeg");
    assert_eq!(
        lib.watches[0].photos,
        [
            photos.join("IMG_0001.HEIC"),
            photos.join("dial 2.jpg"),
            photos.join("dial.jpg")
        ]
    );
    // Not a photo, or a watch that's gone: nothing is copied.
    let txt = from.join("notes.txt");
    fs::write(&txt, b"x").unwrap();
    assert!(lib.add_photos(&id, &[b.clone(), txt]).is_err());
    assert!(lib.add_photos("gone", std::slice::from_ref(&b)).is_err());
    // One that can't be copied: the one before it is taken out again
    // (#4269).
    let gone = from.join("gone.jpg");
    let err = lib.add_photos(&id, &[b.clone(), gone.clone()]).unwrap_err();
    assert!(
        err.starts_with(&format!("Copying {}: ", gone.display())),
        "{err}"
    );
    assert!(!err.contains("still in"), "{err}");
    assert_eq!(lib.watches[0].photos.len(), 3);
    assert_eq!(fs::read_dir(&photos).unwrap().count(), 3);
    // Deleting: only the library's own photos.
    assert!(lib.delete_photo(&b).is_err());
    assert!(b.exists());
    lib.delete_photo(&photos.join("dial.jpg")).unwrap();
    assert_eq!(lib.watches[0].photos.len(), 2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn quick_listen_takes_wait_in_unsorted_until_filed() {
    let root = scratch("unsorted");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    let unsorted = lib.unsorted_dir().unwrap();
    assert_eq!(unsorted, root.join(UNSORTED).join(TAKES));
    let t = unsorted.join("2026-10-22 09.15 Dial Up");
    take(
        &t,
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-22T16:15:00Z",
    );
    let u = unsorted.join("2026-10-22 09.40");
    take(
        &u,
        &[("take_part01-001.flac", "DD")],
        1,
        "2026-10-22T16:40:00Z",
    );
    lib.scan();
    let names: Vec<&str> = lib.unsorted.takes.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["2026-10-22 09.40", "2026-10-22 09.15 Dial Up"]);
    assert_eq!(lib.unsorted.take_dir(&lib.unsorted.takes[1]), t);
    assert_eq!(lib.watches.len(), 1);
    assert!(lib.bytes() >= lib.unsorted.bytes() && lib.unsorted.bytes() > 0);
    assert!(lib.is_unsorted(&t) && lib.watch_of(&t).is_none());
    // The cache keeps Unsorted's takes too.
    let cache = fs::read_to_string(root.join(CACHE_FILE)).unwrap();
    assert!(cache.contains("Unsorted/takes/2026-10-22 09.15 Dial Up"));

    let filed = lib.move_take(&t, &pepsi).unwrap();
    assert_eq!(lib.watch_of(&filed).unwrap().watch.name, "Pepsi");
    assert_eq!(lib.find("Pepsi").unwrap().takes.len(), 1);
    lib.delete_take(&u).unwrap();
    assert!(lib.unsorted.takes.is_empty());
    // Nothing can be moved into Unsorted by its empty id.
    assert!(lib.move_take(&filed, "").is_err());

    for name in ["Unsorted", " unsorted ", "UNSORTED.", "Unsorted?"] {
        let refused = lib.add(&Watch::new(name));
        if name == "Unsorted?" {
            // A different folder: "Unsorted-".
            assert!(refused.is_ok(), "{name}");
            continue;
        }
        assert!(refused.unwrap_err().contains("Quick Listen"), "{name}");
    }
    let mut w = lib.find("Pepsi").unwrap().watch.clone();
    w.name = "unsorted".into();
    assert!(lib.update(&w).unwrap_err().contains("Quick Listen"));

    // A watch someone made by hand in a folder called Unsorted.
    Watch::new("By Hand").write(&root.join(UNSORTED)).unwrap();
    lib.scan();
    assert!(lib.find("By Hand").is_some());
    assert!(lib.unsorted.takes.is_empty());
    assert!(lib.unsorted_dir().unwrap_err().contains("holds a watch"));
    let _ = fs::remove_dir_all(&root);
}

/// A take can be moved to another watch and deleted; a take
/// from outside is added by a copy or a move; a kept take replaces
/// the take it was kept from. None of it in a library open elsewhere.
#[test]
fn takes_are_moved_deleted_added_and_replaced() {
    let root = scratch("take-ops");
    let mut lib = Library::create(&root).unwrap();
    let a = lib.add(&Watch::new("Pepsi")).unwrap();
    let b = lib.add(&Watch::new("Daytona")).unwrap();
    let b_id = lib.find("Daytona").unwrap().watch.id.clone();
    let t = a.join(TAKES).join("2026-10-20 10.00 Dial Up");
    take(
        &t,
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-20T17:00:00Z",
    );
    lib.scan();
    assert_eq!(lib.watch_of(&t).unwrap().dir, a);

    // Move into Daytona, then delete there.
    let moved = lib.move_take(&t, &b_id).unwrap();
    assert_eq!(moved, b.join(TAKES).join("2026-10-20 10.00 Dial Up"));
    assert!(!t.exists());
    assert_eq!(lib.find("Daytona").unwrap().takes.len(), 1);
    lib.delete_take(&moved).unwrap();
    assert!(!moved.exists() && lib.find("Daytona").unwrap().takes.is_empty());
    assert!(lib.delete_take(&root.join("elsewhere")).is_err());

    // Added from outside: a copy keeps the original, a move doesn't.
    let outside = scratch("take-ops-outside");
    take(
        &outside,
        &[("take_part01-001.flac", "CL")],
        1,
        "2026-10-22T17:00:00Z",
    );
    let (copy, left) = lib.add_take(&outside, &b_id, true).unwrap();
    assert_eq!(left, None);
    assert!(outside.join("session.toml").is_file() && copy.join("session.toml").is_file());
    let (second, _) = lib.add_take(&outside, &b_id, false).unwrap();
    assert!(!outside.exists());
    assert_ne!(copy, second);
    assert_eq!(lib.find("Daytona").unwrap().takes.len(), 2);
    assert!(lib
        .add_take(&copy, &b_id, true)
        .unwrap_err()
        .contains("already in"));
    assert!(lib
        .add_take(&root, &b_id, true)
        .unwrap_err()
        .contains("not a take"));

    // A kept take replaces the one it was kept from, under its name.
    let kept = second.with_file_name(".kept");
    fs::create_dir_all(kept.join(crate::analysis_take::DIR)).unwrap();
    fs::write(
        kept.join(crate::analysis_take::DIR)
            .join(crate::analysis_take::HEADER),
        "{}",
    )
    .unwrap();
    fs::write(kept.join("session.toml"), "audio = false\n").unwrap();
    assert!(lib
        .put_kept(&second, &kept, &take_stamp(&second))
        .unwrap()
        .is_none());
    assert!(crate::analysis_take::is_analysis_only(&second));
    assert!(!kept.exists());
    assert_eq!(fs::read_dir(b.join(TAKES)).unwrap().count(), 2);

    // A second copy of the app changes none of it.
    let mut other = Library::open(&root).unwrap();
    assert!(other.delete_take(&copy).is_err() && copy.exists());
    drop(lib);
    let _ = fs::remove_dir_all(&root);
}

/// The second copy of the app to open a library can only read it, and
/// a library open elsewhere is not moved.
#[test]
fn a_second_copy_of_the_app_opens_the_library_read_only() {
    let root = scratch("second");
    let mut first = Library::create(&root).unwrap();
    assert_eq!(first.read_only, None);
    first.add(&Watch::new("Pepsi")).unwrap();
    let mut second = Library::open(&root).unwrap();
    let why = second.read_only.clone().unwrap();
    assert!(why.contains("Another copy"), "{why}");
    assert_eq!(second.watches.len(), 1);
    assert_eq!(second.add(&Watch::new("Daytona")).unwrap_err(), why);
    let mut w = second.watches[0].watch.clone();
    w.notes = Some("changed".into());
    assert!(second.update(&w).is_err());
    // Not even its cache.
    fs::remove_file(root.join(CACHE_FILE)).unwrap();
    second.scan();
    assert!(!root.join(CACHE_FILE).exists());
    let to = scratch("second-to");
    let refused = move_library(&root, &to).unwrap_err();
    assert!(refused.contains("Another copy"), "{refused}");
    assert!(Library::is_library(&root) && !to.exists());
    // Once the first lets go, the next to open it may change it.
    drop(first);
    drop(second);
    let mut third = Library::open(&root).unwrap();
    assert_eq!(third.read_only, None);
    third.add(&Watch::new("Daytona")).unwrap();
    third.unlock();
    assert!(third.read_only.is_some());
    move_library(&root, &to).unwrap_or_else(|e| panic!("{e}"));
    assert!(Library::is_library(&to));
    let _ = fs::remove_dir_all(&to);
}

#[test]
fn a_take_is_named_by_its_start_and_its_one_position() {
    assert_eq!(
        take_name("2026-10-20 14.32", &[Position::CH]),
        "2026-10-20 14.32 Dial Up"
    );
    assert_eq!(
        take_name("2026-10-20 18.05", &[Position::H6, Position::H6]),
        "2026-10-20 18.05 Crown Left"
    );
    assert_eq!(
        take_name("2026-10-21 09.10", &[Position::CH, Position::CB]),
        "2026-10-21 09.10"
    );
    assert_eq!(take_name("2026-10-21 09.10", &[]), "2026-10-21 09.10");
}

#[test]
fn watch_toml_reads_as_a_person_wrote_it() {
    let w: Watch = toml::from_str(
        r#"
id = "0123456789abcdef"
name = "Pepsi"
calibre = "Rolex 3285"
bph = 28800
archived = true

[[field]]
label = "Purchase Price"
kind = "money"
value = "£9,000"
"#,
    )
    .unwrap();
    assert!(w.archived && w.lift.is_none());
    assert_eq!(w.fields[0].kind, FieldKind::Money);
    let back: Watch = toml::from_str(&toml::to_string_pretty(&w).unwrap()).unwrap();
    assert_eq!(back, w);
    assert_ne!(Watch::new("a").id, Watch::new("a").id);
}

#[test]
fn sizes_and_lengths_read_as_the_app_shows_them() {
    assert_eq!(size_text(40), "40 bytes");
    assert_eq!(size_text(912_400), "912 kB");
    assert_eq!(size_text(58_300_000), "58.3 MB");
    assert_eq!(size_text(7_700_000_000), "7.7 GB");
    assert_eq!(length_text(245.0), "4:05");
    assert_eq!(length_text(5400.0), "1:30:00");
}

/// A signed figure reads as the app's pane writes it: a figure that
/// rounds to zero takes no sign, either way.
#[test]
fn a_signed_figure_takes_no_sign_at_zero() {
    assert_eq!(signed_text(1.24, 1), "+1.2");
    assert_eq!(signed_text(-1.24, 1), "-1.2");
    assert_eq!(signed_text(-0.04, 1), "0.0");
    assert_eq!(signed_text(0.04, 1), "0.0");
    assert_eq!(signed_text(-0.4, 0), "0");
    assert_eq!(signed_text(0.0, 2), "0.00");
    assert_eq!(signed_text(-0.006, 2), "-0.01");
}

/// A figure keeps its own sign, but one that rounds to zero has no
/// minus, whatever its decimals (#815).
#[test]
fn a_fixed_figure_has_no_minus_at_zero() {
    assert_eq!(fixed_text(1.24, 1), "1.2");
    assert_eq!(fixed_text(-1.24, 1), "-1.2");
    assert_eq!(fixed_text(-0.04, 1), "0.0");
    assert_eq!(fixed_text(-0.0, 1), "0.0");
    assert_eq!(fixed_text(-0.4, 0), "0");
    assert_eq!(fixed_text(-0.004, 2), "0.00");
    assert_eq!(fixed_text(-0.006, 2), "-0.01");
    assert_eq!(fixed_text(-10.0, 0), "-10");
}

/// A take listed with its own reading shows that reading's figures, as
/// the card would; with none, or for a test, it shows no figures. A
/// position the take names in its own words keeps them, and how a take
/// was kept or cut short is said last.
#[test]
fn a_takes_facts_read_show_its_own_reading() {
    let t = Take {
        name: "t".into(),
        bytes: 0,
        audio: false,
        incomplete: true,
        started_utc: None,
        named_start: None,
        duration_s: Some(3725.0),
        positions: vec!["DU".into(), "Crown Left at 45°".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
    };
    let reading = Reading {
        position: Some("DU".into()),
        rate_s_per_day: Some(-2.04),
        calibrated: true,
        amplitude_deg: Some(265.4),
        beat_error_ms: Some(0.06),
        beat_error_source: Some(crate::session::BeatErrorSource::Unlock),
        caveats: Vec::new(),
        watch_heard: true,
    };
    let named = ["Dial Up, Crown Left at 45°", "1:02:05"];
    let kept = ["Analysis Only", "Incomplete"];
    assert_eq!(
        t.facts_read(None, Some(&reading)),
        [&named[..], &["-2.0 s/d", "265°", "0.06 ms"], &kept[..]].concat()
    );
    assert_eq!(t.facts_read(None, None), [&named[..], &kept[..]].concat());
    assert_eq!(
        t.facts_read(Some(TakeTest::Positions), Some(&reading)),
        [&["Positions Test"], &named[..], &kept[..]].concat()
    );
    // A Power Reserve run the watch didn't end says how it ended.
    let run = Take {
        power_reserve: Some(crate::power_reserve::Summary {
            run_s: 5400.0,
            wind_s: 0.0,
            ending: crate::power_reserve::Ending::ByHand,
            position: "DU".into(),
        }),
        audio: true,
        incomplete: false,
        positions: vec!["DU".into()],
        ..t
    };
    assert_eq!(
        run.facts_read(None, Some(&reading)),
        [
            "Power Reserve 1 h 30 min",
            "Stopped by hand while the watch still ran",
            "Dial Up"
        ]
    );
}

/// A watch's folder copied by hand is a watch of its own (#4260): each
/// change goes to the folder it was made on, the id stays the first
/// watch's whatever the copy is called, and reading them writes nothing
/// into either's file.
#[test]
fn a_copied_watch_folder_is_a_watch_of_its_own() {
    let root = scratch("copied-watch");
    let mut lib = Library::create(&root).unwrap();
    let first = Watch::new("Submariner");
    let dir = lib.add(&first).unwrap();
    let text = fs::read_to_string(dir.join(WATCH_FILE)).unwrap();
    // One copy's name is shorter and before the first's, one's after it.
    let copies = ["A", "Submariner copy"].map(|n| root.join(n));
    for (d, name) in copies.iter().zip(["Submariner", "No Date"]) {
        fs::create_dir_all(d).unwrap();
        fs::write(d.join(WATCH_FILE), text.replace("Submariner", name)).unwrap();
    }
    let files =
        || [&dir, &copies[0], &copies[1]].map(|d| fs::read_to_string(d.join(WATCH_FILE)).unwrap());
    let before = files();
    let watch_in = |lib: &Library, d: &Path| {
        let e = lib.watches.iter().find(|e| e.dir == d).unwrap();
        e.watch.clone()
    };
    lib.scan();
    let ids = |lib: &Library| [&dir, &copies[0], &copies[1]].map(|d| watch_in(lib, d).id);
    let had = ids(&lib);
    assert_eq!(had[0], first.id);
    assert!(had[1] != had[0] && had[2] != had[0] && had[1] != had[2]);
    lib.scan();
    assert_eq!(ids(&lib), had);
    assert_eq!(ids(&Library::read(&root).unwrap()), had);
    assert_eq!(files(), before);
    // Two of one name: neither is picked by it.
    let why = lib.named("submariner").unwrap_err();
    assert!(
        why.contains("\"A\"") && why.contains("\"Submariner\""),
        "{why}"
    );
    // Changed under the name it shares, and under its own.
    for (d, notes) in [(&copies[0], "the backup"), (&copies[1], "polished")] {
        let mut w = watch_in(&lib, d);
        w.notes = Some(notes.into());
        lib.update(&w).unwrap();
        assert_eq!(watch_in(&lib, d).notes.as_deref(), Some(notes));
        assert_eq!(Watch::read(d).unwrap().id, w.id);
    }
    assert_eq!(files()[0], before[0]);
    assert_eq!(ids(&lib), had);
    let mut w = watch_in(&lib, &copies[1]);
    w.name = "submariner".into();
    assert!(lib.update(&w).unwrap_err().contains("already a watch"));
}

/// A watch renamed in the app keeps its id when its folder, which keeps
/// the first name, is then copied to one of the new name (#4260).
#[test]
fn a_renamed_watch_keeps_its_id_from_a_copy_of_the_new_name() {
    let root = scratch("copied-renamed");
    let mut lib = Library::create(&root).unwrap();
    let mut first = Watch::new("Submariner");
    let dir = lib.add(&first).unwrap();
    first.name = "Diver".into();
    lib.update(&first).unwrap();
    let copy = root.join("Diver");
    fs::create_dir_all(&copy).unwrap();
    fs::copy(dir.join(WATCH_FILE), copy.join(WATCH_FILE)).unwrap();
    lib.scan();
    let with_id = lib.watches.iter().find(|e| e.watch.id == first.id);
    assert_eq!(with_id.unwrap().dir, dir);
}

/// The id a copy shares never moves to it, so a change made on the first
/// watch is never written over the copy's file: not while the first's file
/// can't be read, not once its folder is gone (#4260). A folder renamed by
/// hand is still its watch.
#[test]
fn a_copy_never_takes_the_id_of_the_watch_it_was_copied_from() {
    let root = scratch("copied-unread");
    let mut lib = Library::create(&root).unwrap();
    let first = Watch::new("Submariner");
    let dir = lib.add(&first).unwrap();
    let copy = root.join("Submariner copy");
    fs::create_dir_all(&copy).unwrap();
    let text = fs::read_to_string(dir.join(WATCH_FILE)).unwrap();
    fs::write(copy.join(WATCH_FILE), &text).unwrap();
    lib.scan();
    let id_in = |lib: &Library, d: &Path| {
        let e = lib.watches.iter().find(|e| e.dir == d).unwrap();
        e.watch.id.clone()
    };
    let copy_id = id_in(&lib, &copy);
    fs::write(dir.join(WATCH_FILE), "name = [").unwrap();
    // A copy first seen meanwhile is one too.
    let late = root.join("Sub");
    fs::create_dir_all(&late).unwrap();
    fs::write(late.join(WATCH_FILE), &text).unwrap();
    lib.scan();
    assert_eq!(id_in(&lib, &copy), copy_id);
    assert_ne!(id_in(&lib, &late), first.id);
    assert!(lib.update(&first).is_err());
    fs::write(dir.join(WATCH_FILE), &text).unwrap();
    lib.scan();
    assert_eq!(id_in(&lib, &dir), first.id);
    let mut noted = first.clone();
    noted.notes = Some("polished".into());
    lib.update(&noted).unwrap();
    assert_eq!(Watch::read(&dir).unwrap(), noted);
    let renamed = root.join("Diver");
    fs::rename(&dir, &renamed).unwrap();
    lib.scan();
    assert_eq!(id_in(&lib, &renamed), first.id);
    fs::remove_dir_all(&renamed).unwrap();
    lib.scan();
    assert_eq!(id_in(&lib, &copy), copy_id);
    assert!(lib.update(&first).is_err());
    assert_eq!(fs::read_to_string(copy.join(WATCH_FILE)).unwrap(), text);
}

/// With no scan from before the copy to go by, the id is the watch's
/// whose folder is named from its name, else has the shortest name, as a
/// copy's adds to it (#4260).
#[test]
fn a_copy_first_seen_with_its_original_leaves_it_the_id() {
    let cases = [("A", "Submariner"), ("Copy of Submariner", "Diver")];
    for (i, (copied, name)) in cases.into_iter().enumerate() {
        let root = scratch(&format!("copied-unseen-{i}"));
        let mut lib = Library::create(&root).unwrap();
        let mut first = Watch::new("Submariner");
        let dir = lib.add(&first).unwrap();
        first.name = name.into();
        lib.update(&first).unwrap();
        let copy = root.join(copied);
        fs::create_dir_all(&copy).unwrap();
        fs::copy(dir.join(WATCH_FILE), copy.join(WATCH_FILE)).unwrap();
        fs::remove_file(root.join(CACHE_FILE)).unwrap();
        lib.scan();
        let with_id = lib.watches.iter().find(|e| e.watch.id == first.id);
        assert_eq!(with_id.unwrap().dir, dir, "{copied}");
    }
}

/// A watch's folder without its `watch.toml`, and a take's without its
/// session files, are named with what can't be read, not left out without
/// a word (#4432). A folder with no sound in it is passed over, and so are
/// Unsorted, which has no `watch.toml`, and a session being recorded, whose
/// `session.toml` is written as `record` ends.
#[test]
fn a_folder_without_its_file_is_listed_as_unreadable() {
    let root = scratch("missing-files");
    let mut lib = Library::create(&root).unwrap();
    let wav = [("audio-001.wav", "DU")];
    let add = |lib: &mut Library, name: &str| lib.add(&Watch::new(name)).unwrap();
    let pepsi = add(&mut lib, "Pepsi");
    let pictured = add(&mut lib, "Pictured");
    let empty = add(&mut lib, "Empty");
    let good = add(&mut lib, "Seiko").join(TAKES);
    let at = "2026-10-20T17:00:00Z";
    take(&pepsi.join(TAKES).join("one"), &wav, 1, at);
    fs::write(pictured.join(PHOTOS).join("dial.jpg"), b"jpeg").unwrap();
    for w in [&pepsi, &pictured, &empty] {
        fs::remove_file(w.join(WATCH_FILE)).unwrap();
    }
    let bare = good.join("bare");
    take(&bare, &wav, 1, at);
    for f in [take::MANIFEST, take::RECORD] {
        fs::remove_file(bare.join(f)).unwrap();
    }
    // As `timegrapher record` leaves a session it was stopped in.
    let session = good.join("session");
    take(&session.join("DU"), &wav, 1, at);
    fs::create_dir_all(good.join("nothing")).unwrap();
    take(&good.join("whole"), &wav, 1, at);
    take(&root.join(UNSORTED).join(TAKES).join("t"), &wav, 1, at);
    fs::create_dir_all(good.join("pictures").join("dial")).unwrap();
    // One `record` holds, its sound over and its session.toml not written.
    take(&good.join("now").join("DU"), &wav, 1, at);
    let lock = crate::recorder::hold(&good.join("now")).unwrap();
    lib.scan();
    let mut found: Vec<_> = lib.unreadable.iter().map(|u| (&*u.name, &*u.why)).collect();
    found.sort_unstable();
    let gone = |d: &Path, f: &str| format!("{}: the file is missing", d.join(f).display());
    let want = [
        ("Pepsi", &*gone(&pepsi, WATCH_FILE)),
        ("Pictured", &*gone(&pictured, WATCH_FILE)),
        ("Seiko, bare", &*gone(&bare, take::MANIFEST)),
        ("Seiko, session", &*gone(&session, take::MANIFEST)),
    ];
    assert_eq!(found, want);
    assert_eq!(lib.watches.len(), 1);
    assert_eq!(lib.watches[0].takes.len(), 1);
    assert_eq!(lib.unsorted.takes.len(), 1);
    // Named by hand, it is not said to be missing.
    let why = lib.named("pepsi").unwrap_err();
    assert!(why.contains("is there but can't be read"), "{why}");
    drop(lock);
    let _ = fs::remove_dir_all(&root);
}

/// A watch or take the library can't read is listed as unreadable, with
/// the file and what is wrong with it, not left out without a word; the
/// rest are listed as before.
#[test]
fn what_cant_be_read_is_listed_as_unreadable() {
    let root = scratch("unreadable");
    let mut lib = Library::create(&root).unwrap();
    let good = lib.add(&Watch::new("Pepsi")).unwrap();
    let nameless = lib.add(&Watch::new("Daytona")).unwrap();
    let broken = lib.add(&Watch::new("Explorer II")).unwrap();
    fs::write(nameless.join(WATCH_FILE), "id = \"x\"\nname = \"  \"\n").unwrap();
    fs::write(broken.join(WATCH_FILE), "name = [").unwrap();
    take(
        &good.join(TAKES).join("2026-10-20 10.00 Dial Up"),
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-20T17:00:00Z",
    );
    let bad = good.join(TAKES).join("2026-10-21 10.00 Dial Down");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join(take::MANIFEST), "[[recording]\n").unwrap();
    lib.scan();
    let names: Vec<_> = lib.watches.iter().map(|e| e.watch.name.as_str()).collect();
    assert_eq!(names, ["Pepsi"]);
    assert_eq!(lib.watches[0].takes.len(), 1);
    let mut found: Vec<_> = lib.unreadable.iter().map(|u| (&*u.name, &u.dir)).collect();
    found.sort();
    let want = [
        ("Daytona", &nameless),
        ("Explorer II", &broken),
        ("Pepsi, 2026-10-21 10.00 Dial Down", &bad),
    ];
    assert_eq!(found, want);
    let said: Vec<_> = lib.unreadable.iter().map(|u| u.why.clone()).collect();
    assert!(said.iter().any(|e| e.contains("the watch has no name")
        && e.contains(&nameless.join(WATCH_FILE).display().to_string())));
    assert!(said
        .iter()
        .any(|e| e.contains(&broken.join(WATCH_FILE).display().to_string())));
    assert!(said
        .iter()
        .any(|e| e.contains(&bad.join(take::MANIFEST).display().to_string())));
    // Put right, each is listed again, and nothing is left said.
    fs::write(bad.join(take::MANIFEST), "bph = 28800\n").unwrap();
    fs::remove_dir_all(&nameless).unwrap();
    fs::remove_dir_all(&broken).unwrap();
    lib.scan();
    assert!(lib.unreadable.is_empty(), "{:?}", lib.unreadable);
    assert_eq!(lib.watches[0].takes.len(), 2);
    let _ = fs::remove_dir_all(&root);
}

/// Only a kept take beside the take, in this library, replaces it; the
/// take is left as it was otherwise. A Positions Test's take is known by
/// the results it keeps.
#[test]
fn only_a_kept_take_beside_it_replaces_a_take() {
    let root = scratch("replace-refused");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    let t = dir.join(TAKES).join("2026-10-20 10.00 Dial Up");
    take(
        &t,
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-20T17:00:00Z",
    );
    lib.scan();
    let kept_at = |p: &Path| {
        fs::create_dir_all(p.join(crate::analysis_take::DIR)).unwrap();
        fs::write(
            p.join(crate::analysis_take::DIR)
                .join(crate::analysis_take::HEADER),
            "{}",
        )
        .unwrap();
        fs::write(p.join("session.toml"), "audio = false\n").unwrap();
    };
    let elsewhere = scratch("replace-refused-elsewhere");
    kept_at(&elsewhere);
    let not_kept = t.with_file_name(".not-kept");
    fs::create_dir_all(&not_kept).unwrap();
    for kept in [&elsewhere, &not_kept] {
        let e = lib.put_kept(&t, kept, &take_stamp(&t)).unwrap_err();
        assert!(e.contains("is not a kept take beside it"), "{e}");
        assert!(t.join("take_part01-001.flac").is_file() && kept.exists());
    }
    // So is a take changed since it was read, its session file or its
    // sound, and one put in its place: nothing of it is deleted (#4094).
    let session = fs::read_to_string(t.join("session.toml")).unwrap();
    let whole = crate::analysis_take::kept_beside(&t);
    let changes: [&dyn Fn(); 3] = [
        &|| fs::write(t.join("session.toml"), format!("{session}# Noted.\n")).unwrap(),
        &|| fs::write(t.join("take_part01-001.flac"), "other sound").unwrap(),
        &|| {
            fs::rename(&t, elsewhere.join("moved")).unwrap();
            take(&t, &[("other.flac", "DD")], 1, "2026-10-21T17:00:00Z");
        },
    ];
    for change in changes {
        let read = take_stamp(&t);
        kept_at(&whole);
        change();
        let now = reading_stamp(&t);
        let e = lib.put_kept(&t, &whole, &read).unwrap_err();
        assert!(e.contains("while its sound was read"), "{e}");
        assert!(reading_stamp(&t) == now && !whole.exists());
    }
    fs::remove_dir_all(&t).unwrap();
    fs::rename(elsewhere.join("moved"), &t).unwrap();
    // A take outside the library is refused though its kept take is
    // beside it, and neither is touched.
    let outside = elsewhere.join("2026-10-20 10.00 Dial Up");
    take(
        &outside,
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-20T17:00:00Z",
    );
    let beside = elsewhere.join(".kept");
    kept_at(&beside);
    let e = lib
        .put_kept(&outside, &beside, &take_stamp(&outside))
        .unwrap_err();
    assert!(e.contains("is not a take of these watches"), "{e}");
    assert!(outside.join("take_part01-001.flac").is_file() && beside.exists());
    assert!(!is_positions_test(&t));
    assert_eq!(take_test(&t), None);
    fs::write(
        t.join(POISE_TEST_FILE),
        crate::poise_test::Mark::new(None, None, std::path::Path::new("")).text(),
    )
    .unwrap();
    assert!(is_poise_test(&t) && !is_positions_test(&t));
    assert_eq!(take_test(&t), Some(TakeTest::Poise));
    fs::remove_file(t.join(POISE_TEST_FILE)).unwrap();
    fs::write(t.join(POSITIONS_TEST_FILE), "{}").unwrap();
    assert!(is_positions_test(&t));
    assert_eq!(take_test(&t), Some(TakeTest::Positions));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&elsewhere);
}

/// Which positions a take's Positions Test was of, from its results file:
/// its `stops`, or the six or ten by the positions read; a stop only a
/// later build knows reads as none, and a file that can't be read is
/// refused, not taken for the six (#3727).
#[test]
fn a_takes_test_says_which_positions_it_was_of() {
    use crate::session::Position::{H1h30, CB};
    let dir = std::env::temp_dir().join(format!("otg-lib-test-list-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(positions_test_list(&dir), Ok(None));
    let list = |text: &str| {
        fs::write(dir.join(POSITIONS_TEST_FILE), text).unwrap();
        positions_test_list(&dir)
    };
    let picked = r#"{"positions": [{"position": "DD"}], "stops": ["CB", "1H30"]}"#;
    assert_eq!(list(picked), Ok(Some(vec![CB, H1h30])));
    let six = r#"{"positions": [{"position": "DD"}, {"position": "CR"}]}"#;
    assert_eq!(list(six), Ok(Some(Position::ALL.to_vec())));
    let later = r#"{"positions": [{"position": "DD"}], "stops": [{"spiral": 1}]}"#;
    assert_eq!(list(later), Ok(Some(Position::ALL.to_vec())));
    assert_eq!(list("{}"), Ok(None));
    let refused = list("{").unwrap_err();
    assert!(refused.contains(POSITIONS_TEST_FILE), "{refused}");
    let _ = fs::remove_dir_all(&dir);
}

/// Two programs adding a take of one name to one watch at once (the app,
/// and the command line adding while the app is open) each put theirs
/// together in a folder of its own, and the second in gets the next free
/// name, so neither clears or overwrites the other's (Vernon on #1487).
#[test]
fn two_adds_of_one_name_never_meet() {
    let takes = std::env::temp_dir().join(format!("tg-two-adds-{}", std::process::id()));
    let _ = fs::remove_dir_all(&takes);
    fs::create_dir_all(&takes).unwrap();
    let to = unused_dir(&takes, "2026-11-12 10.00 Dial Up");
    let (a, b) = (staging(&takes, &to), staging(&takes, &to));
    assert_ne!(a, b);
    for (s, who) in [(&a, "app"), (&b, "cli")] {
        let inner = begin_staging(s).unwrap();
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join("session.toml"), who).unwrap();
    }
    let first = move_in(&a, &takes, "2026-11-12 10.00 Dial Up", to.clone()).unwrap();
    let second = move_in(&b, &takes, "2026-11-12 10.00 Dial Up", to.clone()).unwrap();
    assert_eq!(first, to);
    assert_eq!(second, takes.join("2026-11-12 10.00 Dial Up 2"));
    assert_eq!(
        fs::read_to_string(first.join("session.toml")).unwrap(),
        "app"
    );
    assert_eq!(
        fs::read_to_string(second.join("session.toml")).unwrap(),
        "cli"
    );
    // Each staging folder goes once its take is in.
    assert!(!a.exists() && !b.exists());
    let _ = fs::remove_dir_all(&takes);
}

/// A picked calibre's figures are the watch's, and only a figure it
/// doesn't give is set by hand (#1555: the app's form and `watches edit`
/// both take this rule).
#[test]
fn a_calibre_gives_its_lift_and_beat_rate_and_only_the_rest_is_set_by_hand() {
    let mut w = Watch::new("Pepsi");
    w.lift = Some(50.0);
    w.bph = Some(21_600);
    let both = FromCalibre {
        lift: Some(52.0),
        bph: Some(28_800),
    };
    w.pick_calibre(" ETA 2824-2 ", both, FromCalibre::default());
    assert_eq!(w.calibre.as_deref(), Some("ETA 2824-2"));
    assert_eq!((w.lift, w.bph), (Some(52.0), Some(28_800)));
    let e = w.set_lift(49.0, both).unwrap_err();
    assert!(e.contains("calibre gives the lift angle (52°)"), "{e}");
    let e = w.set_bph(Some(21_600), both).unwrap_err();
    assert!(e.contains("calibre gives the beat rate (28800 bph)"), "{e}");
    assert_eq!((w.lift, w.bph), (Some(52.0), Some(28_800)));
    // A calibre giving only its beat rate leaves the lift angle the
    // watch's own, to set by hand, in range.
    let bph_only = FromCalibre {
        lift: None,
        bph: Some(18_000),
    };
    w.pick_calibre("Unitas 6497", bph_only, both);
    // The lift the last calibre gave went with it: not kept as the
    // watch's own (#1877).
    assert_eq!((w.lift, w.bph), (None, Some(18_000)));
    w.set_lift(44.0, bph_only).unwrap();
    assert_eq!(w.lift, Some(44.0));
    assert!(w.set_lift(120.0, bph_only).is_err());
    assert_eq!(w.lift, Some(44.0));
    // No calibre: both are the watch's, and the beat rate can go back
    // to being found from the sound.
    w.pick_calibre("", FromCalibre::default(), bph_only);
    assert!(w.calibre.is_none());
    w.set_bph(None, FromCalibre::default()).unwrap();
    assert_eq!((w.lift, w.bph), (Some(44.0), None));
    // Figures set by hand give way to a calibre picked after them.
    w.hold_calibre(both);
    assert_eq!((w.lift, w.bph), (Some(52.0), Some(28_800)));
}

/// A calibre with no lift picked after one that gave a lift leaves the
/// watch none of its own; a lift set by hand in between is the watch's,
/// and stays. The beat rate likewise (Norm on #1913).
#[test]
fn a_calibre_with_no_lift_leaves_the_last_calibres_behind() {
    let eta = FromCalibre {
        lift: Some(50.0),
        bph: Some(28_800),
    };
    let none = FromCalibre::default();
    let mut w = Watch::new("Pepsi");
    w.pick_calibre("ETA 2824-2", eta, none);
    assert_eq!((w.lift, w.bph), (Some(50.0), Some(28_800)));
    w.pick_calibre("Audemars Piguet 4401", none, eta);
    assert_eq!((w.lift, w.bph), (None, None));
    // Set by hand between: the watch's own, kept.
    w.pick_calibre("ETA 2824-2", eta, none);
    w.pick_calibre("", none, eta);
    w.set_lift(48.0, none).unwrap();
    w.set_bph(Some(21_600), none).unwrap();
    w.pick_calibre("Audemars Piguet 4401", none, none);
    assert_eq!((w.lift, w.bph), (Some(48.0), Some(21_600)));
}

/// The engine a kept reading names is this build's version as it is and
/// the first 8 hex digits of core's source hash (#1521).
#[test]
fn the_engine_is_this_versions_and_a_short_source_hash() {
    let (version, source) = super::engine();
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
    assert_eq!(source.len(), 8, "{source}");
    assert!(source.chars().all(|c| c.is_ascii_hexdigit()), "{source}");
    assert!(super::ENGINE.starts_with(&format!("{version}+{source}")));
}

/// Whichever step of an atomic write fails (the bytes, onto the disk, or
/// into place), the file is as it was and no new file is left beside it
/// (#1639).
#[test]
fn a_failed_atomic_write_leaves_the_file_as_it_was() {
    use super::{write_atomic_with, AtomicSteps};
    let dir = std::env::temp_dir().join(format!("tg-write-fails-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("session.json");
    write_atomic(&p, b"{\"before\": true}\n").unwrap();
    let fail_write = AtomicSteps {
        write: |f, b| {
            std::io::Write::write_all(f, &b[..b.len() / 2])?;
            Err(std::io::Error::new(
                std::io::ErrorKind::FileTooLarge,
                "full",
            ))
        },
        sync: fs::File::sync_all,
        rename: crate::recorder::rename_settled,
    };
    let fail_sync = AtomicSteps {
        write: |f, b| std::io::Write::write_all(f, b),
        sync: |_| Err(std::io::Error::other("no sync")),
        rename: crate::recorder::rename_settled,
    };
    let fail_rename = AtomicSteps {
        write: |f, b| std::io::Write::write_all(f, b),
        sync: fs::File::sync_all,
        rename: |_, _| Err(std::io::Error::other("no rename")),
    };
    for (what, steps) in [
        ("write", &fail_write),
        ("sync", &fail_sync),
        ("rename", &fail_rename),
    ] {
        let e = write_atomic_with(&p, b"{\"after\": true}\n", steps).unwrap_err();
        assert!(e.contains("session.json"), "{what}: {e}");
        assert_eq!(fs::read(&p).unwrap(), b"{\"before\": true}\n", "{what}");
        let left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["session.json"], "{what}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A folder that holds the watches folder is refused by both imports
/// before anything is staged, through a link too: the copy would be made
/// inside what it copies (#1642). A folder inside it is refused as
/// before, and the folder is left as it was.
#[test]
fn a_folder_holding_the_watches_is_not_added() {
    let base = scratch("overlap");
    let outer = base.join("outer");
    let root = outer.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&Watch::new("Pepsi")).unwrap();
    let id = lib.find("Pepsi").unwrap().watch.id.clone();
    take(&outer, &[("a.wav", "DU")], 1, "2026-10-22T14:30:00Z");
    let written = [("session.toml", "bph = 28800\n".to_string())];
    // Both are take folders, so the overlap is what refuses them.
    take(&base, &[("b.wav", "DD")], 1, "2026-10-22T14:30:00Z");
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut tried = vec![outer.clone(), base.clone()];
    #[cfg(unix)]
    {
        let link = base.join("link");
        std::os::unix::fs::symlink(&outer, &link).unwrap();
        tried.push(link);
    }
    for from in &tried {
        let e = lib.add_take(from, &id, true).unwrap_err();
        assert!(
            e.contains("holds your watches folder"),
            "{}: {e}",
            from.display()
        );
        let e = lib.add_recording(from, &id, "x", &written).unwrap_err();
        assert!(
            e.contains("holds your watches folder"),
            "{}: {e}",
            from.display()
        );
    }
    let pepsi = lib.find("Pepsi").unwrap().dir.clone();
    let e = lib.add_recording(&pepsi, &id, "x", &written).unwrap_err();
    assert!(e.contains("already in your watches"), "{e}");
    let takes = pepsi.join(TAKES);
    let left: Vec<_> = fs::read_dir(&takes)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "nothing staged: {left:?}");
    assert!(outer.join("a.wav").is_file());
    let _ = fs::remove_dir_all(&base);
}

thread_local! {
    /// Which of [`failing`]'s moves and deletes fail, counted from 1 in
    /// the order they run, and how many have run (#1890).
    static FAIL: std::cell::RefCell<(Vec<usize>, usize)> = const { std::cell::RefCell::new((Vec::new(), 0)) };
}

/// A take kept as its analysis alone at `p`.
fn kept_at(p: &Path) {
    fs::create_dir_all(p.join(crate::analysis_take::DIR)).unwrap();
    fs::write(
        p.join(crate::analysis_take::DIR)
            .join(crate::analysis_take::HEADER),
        "{}",
    )
    .unwrap();
    fs::write(p.join("session.toml"), "audio = false\n").unwrap();
}

/// Moves and deletes that fail where [`FAIL`] says.
fn failing() -> super::SwapSteps {
    fn step() -> std::io::Result<()> {
        FAIL.with(|f| {
            let mut f = f.borrow_mut();
            f.1 += 1;
            if f.0.contains(&f.1) {
                Err(std::io::Error::other("held open"))
            } else {
                Ok(())
            }
        })
    }
    super::SwapSteps {
        rename: |a, b| step().and_then(|()| fs::rename(a, b)),
        remove_all: |p| step().and_then(|()| fs::remove_dir_all(p)),
    }
}

/// Keep Analysis Only with each of its moves and deletes failing in turn,
/// and the move back failing too: the sound is never lost, an error that
/// leaves it aside names the folder, the kept analysis stays until the
/// take is back in place, and a retry never deletes the only copy (#1890).
#[test]
fn a_failed_swap_never_loses_the_sound_or_hides_where_it_is() {
    let root = scratch("swap-fails");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("DayDate")).unwrap();
    let t = dir.join(TAKES).join("2026-11-13 22.45 Dial Up");
    let aside = t.with_file_name(".2026-11-13 22.45 Dial Up.with-sound");
    let kept = crate::analysis_take::kept_beside(&t);
    let fresh = |lib: &mut Library| {
        let _ = fs::remove_dir_all(&t);
        let _ = fs::remove_dir_all(&aside);
        let _ = fs::remove_dir_all(&kept);
        take(
            &t,
            &[("take_part01-001.flac", "DU")],
            1,
            "2026-11-14T05:45:12Z",
        );
        kept_at(&kept);
        lib.scan();
    };
    let sound = |p: &Path| p.join("take_part01-001.flac").is_file();
    let run = |lib: &mut Library, fail: &[usize]| {
        FAIL.with(|f| *f.borrow_mut() = (fail.to_vec(), 0));
        lib.put_kept_with(&t, &kept, &take_stamp(&t), &failing())
    };

    // Steps: 1 the take aside, 2 the kept take in, 3 the old sound deleted.
    // Moving the take aside fails: nothing moved, the kept take removed.
    fresh(&mut lib);
    let e = run(&mut lib, &[1]).unwrap_err();
    assert!(e.contains("aside"), "{e}");
    assert!(sound(&t) && !aside.exists() && !kept.exists());

    // Putting the kept take in fails (step 2) and the take moves back
    // (step 3): as it was, the kept take removed.
    fresh(&mut lib);
    let e = run(&mut lib, &[2]).unwrap_err();
    assert!(e.starts_with("Putting the kept take in place"), "{e}");
    assert!(sound(&t) && !aside.exists() && !kept.exists());

    // Both fail: the sound is aside and the error says where; the kept
    // analysis stays.
    fresh(&mut lib);
    let e = run(&mut lib, &[2, 3]).unwrap_err();
    assert!(e.contains(&aside.display().to_string()), "{e}");
    assert!(e.contains(&kept.display().to_string()), "{e}");
    // It ends on the step to take, as a sentence of its own.
    let step = format!("Move {} back to {}.", aside.display(), t.display());
    assert!(e.ends_with(&step), "{e}");
    assert!(!t.exists() && sound(&aside) && kept.exists());
    // A retry deletes nothing and names the folder again.
    let e = lib.put_kept(&t, &kept, &take_stamp(&t)).unwrap_err();
    assert!(e.contains(&aside.display().to_string()), "{e}");
    assert!(
        e.ends_with(&format!("Move that folder back to {} first.", t.display())),
        "{e}"
    );
    assert!(sound(&aside) && kept.exists());
    // Moved back by hand, the swap goes through.
    fs::rename(&aside, &t).unwrap();
    lib.scan();
    assert_eq!(lib.put_kept(&t, &kept, &take_stamp(&t)).unwrap(), None);
    assert!(crate::analysis_take::is_analysis_only(&t) && !aside.exists() && !kept.exists());

    // Deleting the old sound fails: the kept take is in place, and what's
    // left is named.
    fresh(&mut lib);
    let left = run(&mut lib, &[3]).unwrap().unwrap();
    assert!(left.contains(&aside.display().to_string()), "{left}");
    assert!(crate::analysis_take::is_analysis_only(&t) && sound(&aside));

    // That leftover is deleted first next time (step 1); if it can't be,
    // nothing else is touched.
    let _ = fs::remove_dir_all(&t);
    take(
        &t,
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-11-14T05:45:12Z",
    );
    kept_at(&kept);
    lib.scan();
    let e = run(&mut lib, &[1]).unwrap_err();
    assert!(e.contains("left from an earlier try"), "{e}");
    assert!(sound(&t) && sound(&aside) && !kept.exists());
    kept_at(&kept);
    assert_eq!(run(&mut lib, &[]).unwrap(), None);
    assert!(crate::analysis_take::is_analysis_only(&t) && !aside.exists() && !kept.exists());
    let _ = fs::remove_dir_all(&root);
}

/// Every surface shows a date ISO, in this computer's time: the date and
/// minute, or the day alone (Hugh on #1981).
#[test]
fn dates_show_iso_in_local_time() {
    let utc = "2026-11-18T19:56:00Z";
    let local = chrono::DateTime::parse_from_rfc3339(utc)
        .unwrap()
        .with_timezone(&chrono::Local);
    assert_eq!(
        date_time_text(utc),
        Some(local.format("%Y-%m-%d %H:%M").to_string())
    );
    assert_eq!(date_text(utc), Some(local.format("%Y-%m-%d").to_string()));
    assert!(date_time_text(utc)
        .unwrap()
        .starts_with(&date_text(utc).unwrap()));
    assert_eq!(date_text("18 Nov 2026"), None);
}

/// A take is copied into a watch only where the disk has room for it and
/// [`add::ADD_SPARE_BYTES`] over; what isn't known is tried (#1970).
#[test]
fn a_take_is_copied_in_only_where_there_is_room() {
    let gb = 1_000_000_000;
    assert_eq!(no_room(gb, None), None);
    assert_eq!(no_room(gb, Some(2 * gb + 1)), None);
    assert_eq!(no_room(gb, Some(2 * gb)), None);
    let why = no_room(11_219_200_000, Some(5 * gb)).unwrap();
    assert!(why.contains("11.2 GB") && why.contains("5.0 GB"), "{why}");
    assert_eq!(
        why,
        "there isn't room for it. It needs 11.2 GB, and the disk has 5.0 GB free with 1.0 GB \
         kept spare. Make room on the disk first, or, if the take is already on that disk, \
         move it in rather than copy it."
    );
    assert!(no_room(u64::MAX, Some(u64::MAX - 1)).is_some());
    assert!(free_bytes(&std::env::temp_dir()).is_some_and(|b| b > 0));
}

/// A copy into a watch tells its progress; stopped, nothing of it is
/// kept and the original is as it was; let run, it is in the watch
/// (#1970).
#[test]
fn a_take_copied_in_tells_its_progress_and_can_be_stopped() {
    use std::sync::atomic::AtomicBool;
    let root = scratch("add-copy");
    let mut lib = Library::create(&root).unwrap();
    let w = lib.add(&Watch::new("Pepsi")).unwrap();
    let id = lib.find("Pepsi").unwrap().watch.id.clone();
    let outside = scratch("add-copy-outside");
    take(
        &outside,
        &[("take_part01-001.flac", "DU")],
        1,
        "2026-10-22T17:00:00Z",
    );
    // Over one copy buffer, so it is told more than once.
    fs::write(outside.join("take_part01-001.flac"), vec![7u8; 3 << 20]).unwrap();
    let all = folder_bytes(&outside);

    let plan = lib.plan_add(&outside, &id, true).unwrap();
    assert_eq!((plan.bytes, plan.moved()), (all, None));
    let takes = w.join(TAKES);
    let leftovers = || {
        fs::read_dir(&takes)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(add::ADDING))
            .count()
    };
    let stop = AtomicBool::new(true);
    let stopped = copy_add(&plan, &mut |_| {}, &stop);
    assert!(stopped.is_err());
    assert_eq!(leftovers(), 0);
    assert!(lib.finish_add(&plan, stopped).is_err());
    assert_eq!(folder_bytes(&outside), all);
    assert!(lib.find("Pepsi").unwrap().takes.is_empty());

    let mut told = vec![];
    let go = AtomicBool::new(false);
    let copied = copy_add(&plan, &mut |n| told.push(n), &go);
    assert!(told.len() >= 3 && told.windows(2).all(|p| p[0] < p[1]));
    assert_eq!(told.last(), Some(&all));
    let (to, left) = lib.finish_add(&plan, copied).unwrap();
    assert_eq!((left, leftovers()), (None, 0));
    assert_eq!(folder_bytes(&to), all);
    assert!(outside.is_dir());
    assert_eq!(lib.find("Pepsi").unwrap().takes.len(), 1);
    drop(lib);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}

/// A copy into a watch left part way (the app closed, the computer
/// stopped) is cleared when the library is next opened once an hour has
/// gone; a copy under way, or another's folder, is left alone (#1970).
#[test]
fn a_copy_left_part_way_is_cleared_when_stale() {
    let root = scratch("add-stale");
    let mut lib = Library::create(&root).unwrap();
    let takes = lib.add(&Watch::new("Pepsi")).unwrap().join(TAKES);
    let made = |name: &str| {
        let d = takes.join(name);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("take_part01-001.flac"), b"part").unwrap();
        d
    };
    let old = made(&format!("{}Old-1", add::ADDING));
    let fresh = made(&format!("{}Fresh-2", add::ADDING));
    let mine = made("Dial Up");
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(STALE_ADD_S + 60);
    for p in [&old.join("take_part01-001.flac"), &old, &mine] {
        last_changed(p, then);
    }
    // Read only, a second copy of the app clears nothing.
    drop(Library::open(&root).unwrap());
    assert!(old.is_dir());
    drop(lib);
    let lib = Library::open(&root).unwrap();
    assert!(!old.exists());
    assert!(fresh.is_dir() && mine.is_dir());
    drop(lib);
    let _ = fs::remove_dir_all(&root);
}

/// Every file and folder in `dir`, and `dir`, last changed at `t`.
fn all_last_changed(dir: &Path, t: std::time::SystemTime) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.file_type().unwrap().is_dir() {
            all_last_changed(&e.path(), t);
        } else {
            last_changed(&e.path(), t);
        }
    }
    last_changed(dir, t);
}

/// A take added from a folder whose name starts with a dot, the
/// clearing's own ".adding-" among them, copied or moved, is filed under
/// a visible name, listed, and survives the library's next opens once
/// over an hour old: with a move, it is the only copy (#2402).
#[test]
fn a_take_added_from_a_dot_named_folder_is_listed_and_never_cleared() {
    for (i, source) in [".adding-reference", ".reference"].iter().enumerate() {
        for keep in [true, false] {
            let root = scratch(&format!("add-dot-{i}-{keep}"));
            let mut lib = Library::create(&root).unwrap();
            lib.add(&Watch::new("Audit")).unwrap();
            let id = lib.find("Audit").unwrap().watch.id.clone();
            let outside = scratch(&format!("add-dot-outside-{i}-{keep}"));
            let from = outside.join(source);
            take(&from, &[("take.flac", "DU")], 1, "2026-10-22T17:00:00Z");
            let (to, left) = lib.add_take(&from, &id, keep).unwrap();
            assert_eq!(left, None);
            let name = file_name(&to);
            assert!(!name.starts_with('.'), "{source} filed as {name}");
            assert_eq!(from.is_dir(), keep);
            assert_eq!(lib.find("Audit").unwrap().takes.len(), 1, "{source}");
            let then =
                std::time::SystemTime::now() - std::time::Duration::from_secs(STALE_ADD_S + 60);
            all_last_changed(&to, then);
            drop(lib);
            let lib = Library::open(&root).unwrap();
            drop(lib);
            let lib = Library::open(&root).unwrap();
            assert_eq!(fs::read(to.join("take.flac")).unwrap(), vec![0u8; 1000]);
            assert_eq!(lib.find("Audit").unwrap().takes.len(), 1, "{source}");
            drop(lib);
            let _ = fs::remove_dir_all(&root);
            let _ = fs::remove_dir_all(&outside);
        }
    }
    assert_eq!(take_folder_name("..."), "Take");
    assert_eq!(take_folder_name(".adding-reference"), "adding-reference");
}

/// A recording added under a name starting with a dot, the clearing's
/// own ".adding-" among them, is filed under a visible name, listed, and
/// survives the library's next opens once over an hour old (#2402).
#[test]
fn a_recording_added_under_a_dot_name_is_listed_and_never_cleared() {
    let root = scratch("add-recording-dot");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&Watch::new("Audit")).unwrap();
    let id = lib.find("Audit").unwrap().watch.id.clone();
    let outside = scratch("add-recording-dot-outside");
    fs::create_dir_all(&outside).unwrap();
    let file = outside.join("audit_DU.flac");
    fs::write(&file, vec![0u8; 100]).unwrap();
    let written = [
        (
            "session.toml",
            "bph = 28800\n\n[[recording]]\nfile = \".\"\n".to_string(),
        ),
        (
            "session.json",
            "{\"started_utc\": \"2026-10-22T17:00:00Z\"}".to_string(),
        ),
    ];
    let name = format!("{}x", add::ADDING);
    let to = lib.add_recording(&file, &id, &name, &written).unwrap();
    assert_eq!(file_name(&to), "adding-x");
    assert_eq!(lib.find("Audit").unwrap().takes.len(), 1);
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(STALE_ADD_S + 60);
    all_last_changed(&to, then);
    drop(lib);
    drop(Library::open(&root).unwrap());
    let lib = Library::open(&root).unwrap();
    assert_eq!(fs::read(to.join("audit_DU.flac")).unwrap(), vec![0u8; 100]);
    assert_eq!(lib.find("Audit").unwrap().takes.len(), 1);
    drop(lib);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}

/// A take an earlier version filed as ".adding-…" (it kept the
/// original's name) holds its session file in the folder itself, unlike
/// a staging folder: the clearing of stale adds keeps it, while a stale
/// staging folder, its copy inside, goes (#2402).
#[test]
fn a_hidden_take_from_an_earlier_version_is_kept_on_upgrade() {
    let root = scratch("add-legacy");
    let lib = Library::create(&root).unwrap();
    drop(lib);
    let mut lib = Library::open(&root).unwrap();
    let takes = lib.add(&Watch::new("Audit")).unwrap().join(TAKES);
    let filed = takes.join(format!("{}reference", add::ADDING));
    take(&filed, &[("take.flac", "DU")], 1, "2026-10-22T17:00:00Z");
    let staged = staging(&takes, &takes.join("Dial Up"));
    let inner = begin_staging(&staged).unwrap();
    take(&inner, &[("take.flac", "DU")], 1, "2026-10-22T17:00:00Z");
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(STALE_ADD_S + 60);
    all_last_changed(&filed, then);
    all_last_changed(&staged, then);
    drop(lib);
    let lib = Library::open(&root).unwrap();
    assert_eq!(fs::read(filed.join("take.flac")).unwrap(), vec![0u8; 1000]);
    assert!(!staged.exists());
    drop(lib);
    let _ = fs::remove_dir_all(&root);
}

/// A watch named with a leading dot gets a visible folder and is listed;
/// one an earlier version filed in a hidden folder is listed too (#2403).
#[test]
fn a_dot_named_watch_is_listed() {
    let root = scratch("dot-watch");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new(".reference")).unwrap();
    assert_eq!(file_name(&dir), "reference");
    assert_eq!(lib.find(".reference").unwrap().watch.name, ".reference");
    let old = root.join(".old");
    fs::create_dir_all(old.join(TAKES)).unwrap();
    Watch::new(".old").write(&old).unwrap();
    lib.scan();
    assert_eq!(lib.find(".old").unwrap().dir, old);
    assert_eq!(lib.watches.len(), 2);
    assert_eq!(folder_name(". .reference"), "reference");
    assert_eq!(folder_name("..."), "Watch");
    assert!(lib.add(&Watch::new(".Unsorted")).is_err());
    drop(lib);
    let _ = fs::remove_dir_all(&root);
}

/// Set when the file or folder `p` last changed. Windows opens a folder
/// only with backup semantics, and sets a time only through a handle that
/// may write attributes.
fn last_changed(p: &Path, t: std::time::SystemTime) {
    let mut o = fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_BACKUP_SEMANTICS
        o.write(true).custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    o.read(true);
    o.open(p).unwrap().set_modified(t).unwrap();
}

/// Sound in `parts` files of `part_s` seconds each, end to end as one
/// recording (the watch at the rate the part gives, s/d), written into
/// `dir` as `audio-001.wav` and on, and a session file listing each as
/// an entry in the position the part gives, with no lift: what a take
/// kept as one file every few minutes is.
pub(crate) fn files_end_to_end(dir: &Path, part_s: f64, parts: &[(&str, f64)]) {
    let rates: Vec<f64> = parts.iter().map(|p| p.1).collect();
    let n = rates.len();
    let audio = crate::synth::generate(
        &crate::synth::SynthConfig {
            duration_s: part_s * n as f64,
            rate_s_per_day: 0.0,
            ..Default::default()
        },
        |_| 270.0,
        |t| rates[((t / part_s) as usize).min(n - 1)],
    );
    let per = (part_s * f64::from(audio.sample_rate)) as usize;
    let mut session = "bph = 28800\n".to_string();
    for (i, (position, _)) in parts.iter().enumerate() {
        let name = format!("audio-{:03}.wav", i + 1);
        let end = ((i + 1) * per).min(audio.samples.len());
        let part = crate::audio::Audio {
            samples: audio.samples[i * per..end].to_vec(),
            sample_rate: audio.sample_rate,
        };
        crate::audio::write_wav(&dir.join(&name), &part).unwrap();
        session.push_str(&format!(
            "\n[[recording]]\nfile = '{name}'\nposition = '{position}'\n"
        ));
    }
    fs::write(dir.join("session.toml"), session).unwrap();
}

/// A fresh, empty folder for a test take.
fn take_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A take listed as one file every ten minutes in one position, as a
/// take kept from such files is, reads that whole position, as the Bench
/// does, never its last file alone (#2121), with the caveats a reading of
/// one entry carries (here the lift not given); another position listed
/// after it is the take's last position, read alone.
#[test]
fn a_take_of_many_files_in_one_position_reads_them_all() {
    let dir = take_dir("reading-files");
    // Fast at first, then on time: the rate the watch settles to.
    files_end_to_end(&dir, 90.0, &[("DU", 40.0), ("DU", 0.0)]);
    let (whole, _) = measure_take(&dir).unwrap();
    // Moved to Dial Down for the second file: that position alone.
    files_end_to_end(&dir, 90.0, &[("DU", 40.0), ("DD", 0.0)]);
    let (alone, _) = measure_take(&dir).unwrap();
    let _ = fs::remove_dir_all(&dir);
    let rate = whole.rate_s_per_day.expect("a rate");
    assert_eq!(whole.position.as_deref(), Some("DU"));
    assert!(
        rate > 10.0 && rate < 30.0,
        "both files read together: {rate}"
    );
    let rate = alone.rate_s_per_day.expect("a rate");
    assert_eq!(alone.position.as_deref(), Some("DD"));
    assert!(rate.abs() < 3.0, "the last position alone: {rate}");
    for r in [&whole, &alone] {
        assert!(
            r.caveats.contains(&crate::measure::Caveat::LiftUnknown),
            "{:?}",
            r.caveats
        );
    }
}

/// A take back in a position it was in before reads both its stretches
/// there, the other position and the settling after it left out: the
/// watch moved to Dial Down at +200 s/d between two stretches on time
/// reads on time (#2121, Trevor).
#[test]
fn a_position_read_whole_leaves_out_what_lies_between_its_stretches() {
    use crate::take_context::{Masks, TakeContext};
    let dir = take_dir("reading-holes");
    files_end_to_end(&dir, 60.0, &[("DU", 0.0), ("DD", 200.0), ("DU", 0.0)]);
    let m = manifest_of(&dir).unwrap();
    let settings = crate::take::EntrySettings {
        stream: crate::take::stream_settings(&m, None, crate::take::Given::default()),
        card_clock: false,
        settle_s: None,
    };
    let (ctx, _) = TakeContext::open(
        &dir,
        &m,
        settings,
        Masks::Cut,
        |_| Ok(None),
        |_| Ok(None),
        |_, _| {},
    )
    .unwrap();
    let spans = ctx.spans_in(&m, Position::parse("DU").unwrap());
    let (r, _) = measure_take(&dir).unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert!(spans[0].1 <= 60.0 + 1e-6, "{spans:?}");
    // The second stretch in Dial Up settles after the move back.
    assert!(spans[1].0 > 120.0 + 1.0, "{spans:?}");
    let rate = r.rate_s_per_day.expect("a rate");
    assert_eq!(r.position.as_deref(), Some("DU"));
    assert!(rate.abs() < 3.0, "Dial Down left out: {rate}");
}

/// A position read whole keeps beside its reading the correction that
/// read asked for, for the take's first file, not the one asked for its
/// last entry alone (#2121, Trevor).
#[test]
fn a_position_read_whole_keeps_the_correction_it_was_read_with() {
    let dir = take_dir("reading-files-used");
    files_end_to_end(&dir, 60.0, &[("DU", 5.0), ("DU", 5.0)]);
    let (r, kept) = measure_take_with(&dir, |_, first| {
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        Ok(Some((50.0, name)))
    })
    .unwrap();
    let _ = fs::remove_dir_all(&dir);
    assert!(r.calibrated, "{r:?}");
    assert_eq!(kept.correction, Some((50.0, "audio-001.wav".to_string())));
    assert!(
        kept.first
            .as_deref()
            .is_some_and(|f| f.ends_with("audio-001.wav")),
        "{:?}",
        kept.first
    );
}

/// A take's folder is made as its name is picked, in one step: a name
/// whose folder is already there, even empty (another take named it a
/// moment before), is never given again (#1862).
#[test]
fn a_new_folder_is_made_as_its_name_is_picked() {
    let takes = std::env::temp_dir().join(format!("tg-make-unused-{}", std::process::id()));
    let _ = fs::remove_dir_all(&takes);
    let first = make_unused_dir(&takes, "2026-11-25 06.52").unwrap();
    assert_eq!(first, takes.join("2026-11-25 06.52"));
    assert!(first.is_dir());
    assert_eq!(fs::read_dir(&first).unwrap().count(), 0);
    let second = make_unused_dir(&takes, "2026-11-25 06.52").unwrap();
    assert_eq!(second, takes.join("2026-11-25 06.52 2"));
    assert!(second.is_dir());
    // A file of that name is taken too.
    fs::write(takes.join("2026-11-25 06.52 3"), "").unwrap();
    assert_eq!(
        make_unused_dir(&takes, "2026-11-25 06.52").unwrap(),
        takes.join("2026-11-25 06.52 4")
    );
    let _ = fs::remove_dir_all(&takes);
}

/// The one import-path guard (#1656) the app asks too, before a watches
/// folder exists: a path under a watches folder not made yet is in it,
/// one beside it is not, and one holding it is refused. A take folder is
/// one with a session file or a recorder's session.json, and nothing else.
#[test]
fn the_import_guard_and_take_test_are_one_rule() {
    let base = scratch("import-rule");
    let root = base.join("Timegrapher Data");
    assert!(!root.exists());
    let inside = root.join("Pepsi").join(TAKES).join("t");
    let e = not_already_in(&inside, &root).unwrap_err();
    assert!(e.contains("is already in your watches"), "{e}");
    assert!(not_already_in(&root, &root).is_err());
    assert!(not_already_in(&base.join("Timegrapher Data 2"), &root).is_ok());
    let e = not_already_in(&base, &root).unwrap_err();
    assert!(e.contains("holds your watches folder"), "{e}");

    let dir = base.join("take");
    fs::create_dir_all(&dir).unwrap();
    assert!(!is_take_folder(&dir));
    fs::write(dir.join("a.wav"), b"").unwrap();
    assert!(!is_take_folder(&dir));
    fs::create_dir(dir.join(take::MANIFEST)).unwrap();
    assert!(!is_take_folder(&dir), "a folder named session.toml");
    fs::remove_dir(dir.join(take::MANIFEST)).unwrap();
    for name in [take::MANIFEST, take::RECORD] {
        fs::write(dir.join(name), b"").unwrap();
        assert!(is_take_folder(&dir), "{name}");
        fs::remove_file(dir.join(name)).unwrap();
    }
    let _ = fs::remove_dir_all(&base);
}

/// The import guard follows a link in the watches folder's own path too:
/// a path inside the real folder is in the watches named through a link,
/// and a path through the link is in the real one (Trevor 36 on #2286).
#[cfg(unix)]
#[test]
fn the_import_guard_follows_a_link_to_the_watches_folder() {
    let base = scratch("import-root-link");
    let root = base.join("Timegrapher Data");
    let inside = root.join("Pepsi").join(TAKES).join("t");
    fs::create_dir_all(&inside).unwrap();
    let link = base.join("Linked Data");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let e = not_already_in(&inside, &link).unwrap_err();
    assert!(e.contains("is already in your watches"), "{e}");
    let through = link.join("Pepsi").join(TAKES).join("t");
    assert!(not_already_in(&through, &root).is_err());
    let e = not_already_in(&base, &link).unwrap_err();
    assert!(e.contains("holds your watches folder"), "{e}");
    assert!(not_already_in(&base.join("elsewhere"), &link).is_ok());
    let _ = fs::remove_dir_all(&base);
}

/// A watch file giving a beat rate outside 12,000 to 72,000 bph (edited
/// by hand) is read, not refused: the rate is set aside and the watch is
/// read on Auto (Norm on #2224).
#[test]
fn a_watch_rate_outside_the_range_is_set_aside() {
    let dir = std::env::temp_dir().join(format!("tg-watch-bph-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(WATCH_FILE),
        "id = \"0123456789abcdef\"\nname = \"Old clock\"\nbph = 10800\n",
    )
    .unwrap();
    let w = Watch::read(&dir).unwrap();
    assert_eq!(w.bph, Some(10_800));
    assert_eq!(w.beat_rate(), None);
    assert_eq!(w.bph_set_aside(), Some(10_800));
    for b in [12_000, 17_570, 72_000] {
        let w = Watch {
            bph: Some(b),
            ..Watch::new("In range")
        };
        assert_eq!((w.beat_rate(), w.bph_set_aside()), (Some(b), None), "{b}");
    }
    let mut w = Watch::new("Typed");
    assert!(w.set_bph(Some(10_800), FromCalibre::default()).is_err());
    assert_eq!(w.bph, None);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A take being recorded now (its lock held, [`crate::recorder::in_use`])
/// is not renamed, moved, deleted or replaced: each is refused with
/// nothing changed, and goes ahead once the recording is finished (#2553).
#[test]
fn a_take_being_recorded_is_not_renamed_moved_deleted_or_replaced() {
    use crate::recorder::{Recorder, SessionInfo};
    let root = scratch("take-recording");
    let mut lib = Library::create(&root).unwrap();
    let a = lib.add(&Watch::new("Pepsi")).unwrap();
    lib.add(&Watch::new("Daytona")).unwrap();
    let b_id = lib.find("Daytona").unwrap().watch.id.clone();
    let info = SessionInfo {
        watch: "Pepsi".into(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: None,
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let r = Recorder::start(&a.join(TAKES), info).unwrap();
    let t = r.dir().to_path_buf();
    lib.scan();
    assert!(crate::recorder::in_use(&t) && lib.watch_of(&t).is_some());
    let files = |d: &Path| {
        let mut f: Vec<_> = fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        f.sort();
        f
    };
    let before = files(&t);
    let refused = |e: String| assert!(e.contains("is being recorded now"), "{e}");
    refused(lib.move_take(&t, &b_id).unwrap_err());
    refused(lib.delete_take(&t).unwrap_err());
    let kept = crate::analysis_take::kept_beside(&t);
    fs::create_dir_all(kept.join(crate::analysis_take::DIR)).unwrap();
    fs::write(
        kept.join(crate::analysis_take::DIR)
            .join(crate::analysis_take::HEADER),
        "{}",
    )
    .unwrap();
    fs::write(kept.join("session.toml"), "audio = false\n").unwrap();
    refused(lib.put_kept(&t, &kept, &take_stamp(&t)).unwrap_err());
    assert!(!crate::analysis_take::is_analysis_only(&t));
    assert_eq!(files(&t), before);
    assert!(lib.find("Daytona").unwrap().takes.is_empty());
    let _ = fs::remove_dir_all(&kept);

    // Finished, it is a take like any other.
    let t = r.finish(None).unwrap();
    assert!(!crate::recorder::in_use(&t));
    let moved = lib.move_take(&t, &b_id).unwrap();
    assert!(!t.exists() && moved.is_dir());
    let _ = fs::remove_dir_all(&root);
}

/// A recording that never finished (a crash) leaves its empty lock file
/// beside its take: moving, deleting or replacing the take takes the file
/// with it, and one already left with no take next to it doesn't
/// keep a watch from being taken back. A held lock and a `.lock` file with
/// something in it both do (#2580).
#[test]
fn a_crashed_recordings_lock_file_goes_with_its_take() {
    use crate::recorder::{Recorder, SessionInfo};
    let root = scratch("stale-lock");
    let mut lib = Library::create(&root).unwrap();
    let a = lib.add(&Watch::new("Pepsi")).unwrap().join(TAKES);
    let b = lib.add(&Watch::new("Daytona")).unwrap().join(TAKES);
    let id = |lib: &Library, n: &str| lib.find(n).unwrap().watch.id.clone();
    let (a_id, b_id) = (id(&lib, "Pepsi"), id(&lib, "Daytona"));
    let locks = |takes: &Path| {
        fs::read_dir(takes)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().extension() == Some("lock".as_ref()))
            .count()
    };
    let crashed = |lib: &mut Library| {
        let info = SessionInfo {
            watch: "Pepsi".into(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: None,
            device: "test".into(),
            sample_rate: 8000,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        let r = Recorder::start(&a, info).unwrap();
        let t = r.dir().to_path_buf();
        drop(r);
        assert_eq!(locks(&a), 1, "let go unfinished, it leaves its lock file");
        lib.scan();
        t
    };

    let t = crashed(&mut lib);
    let t = lib.move_take(&t, &b_id).unwrap();
    assert_eq!((locks(&a), locks(&b)), (0, 0), "moved");
    lib.delete_take(&t).unwrap();

    let t = crashed(&mut lib);
    let kept = crate::analysis_take::kept_beside(&t);
    let analysis = kept.join(crate::analysis_take::DIR);
    fs::create_dir_all(&analysis).unwrap();
    fs::write(analysis.join(crate::analysis_take::HEADER), "{}").unwrap();
    fs::write(kept.join("session.toml"), "audio = false\n").unwrap();
    assert_eq!(lib.put_kept(&t, &kept, &take_stamp(&t)).unwrap(), None);
    assert_eq!(locks(&a), 0, "replaced");
    lib.delete_take(&t).unwrap();

    let t = crashed(&mut lib);
    lib.delete_take(&t).unwrap();
    assert_eq!(locks(&a), 0, "deleted");

    // One someone wrote in is not the recorder's: it stays (Vernon 411 on
    // #3442).
    let one = a.join("One");
    fs::create_dir_all(&one).unwrap();
    fs::write(one.join("audio-001.wav"), [0u8; 64]).unwrap();
    let note = a.join("One.lock");
    fs::write(&note, "a note of someone's").unwrap();
    lib.scan();
    let two = lib.move_take(&one, &b_id).unwrap();
    assert_eq!(fs::read_to_string(&note).unwrap(), "a note of someone's");
    fs::remove_file(&note).unwrap();
    lib.delete_take(&two).unwrap();

    // Left by an earlier version, with no take next to it.
    let left = a.join("2026-10-22_Pepsi_DU.lock");
    let refused = |lib: &mut Library| {
        let err = lib.remove_empty(&a_id).unwrap_err();
        assert!(err.contains("has takes or photos"), "{err}");
        assert!(left.exists());
    };
    fs::write(&left, "a note of someone's").unwrap();
    refused(&mut lib);
    let held = fs::File::create(&left).unwrap();
    held.try_lock().unwrap();
    refused(&mut lib);
    drop(held);
    let notes = a.join("notes.txt");
    fs::write(&notes, "").unwrap();
    refused(&mut lib);
    fs::remove_file(&notes).unwrap();
    lib.remove_empty(&a_id).unwrap();
    assert!(lib.find("Pepsi").is_none() && !left.exists());
    let _ = fs::remove_dir_all(&root);
}

/// A take's start is read one way (#2647): the folder reader the app and
/// Compare With call says what the library's listing of the take says,
/// and nothing when session.json is missing, unreadable, has no
/// `started_utc` or holds it as something other than text.
#[test]
fn a_takes_start_is_read_one_way() {
    let dir = scratch("started-utc");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = 'take.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    assert_eq!(started_utc_in(&dir), None);
    for (json, started) in [
        (
            r#"{"started_utc":"2026-11-07T01:30:00Z"}"#,
            Some("2026-11-07T01:30:00Z"),
        ),
        (r#"{"duration_s":60.0}"#, None),
        (r#"{"started_utc":17}"#, None),
        ("not json", None),
    ] {
        fs::write(dir.join("session.json"), json).unwrap();
        assert_eq!(started_utc_in(&dir).as_deref(), started, "{json}");
        let listed = read_take(&dir, 0).unwrap().started_utc;
        assert_eq!(listed.as_deref(), started, "{json}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A take read beside another (#2879, Norm 144 on #2909): its own beat
/// rate and escapement, never the Bench's, and the lift of the take on
/// show when it is of the same watch, by its folder (a watch renamed
/// since) or its session file's name; a take of another watch, or of no
/// watch named, keeps its own lift.
#[test]
fn a_take_read_beside_another_takes_the_lift_on_show_only_for_the_same_watch() {
    use crate::escapement::Escapement;
    let m = Manifest {
        watch: Some("Pepsi".into()),
        bph: Some(21_600),
        lift: Some(49.0),
        lift_known: Some(true),
        escapement: Some(Escapement::CoAxial),
        ..Default::default()
    };
    let watch_dir = Path::new("/lib/Pepsi");
    let on_show = |watch, watch_dir, known| OnShow {
        watch,
        watch_dir,
        lift_deg: 52.0,
        lift_known: known,
    };
    let read = |dir: &str, s: OnShow| {
        let a = beside_settings(Path::new(dir), &m, &s)
            .unwrap()
            .stream
            .analysis;
        (
            a.bph,
            a.amplitude.escapement,
            a.amplitude.lift_deg,
            a.lift_known,
        )
    };
    let own = own_settings(&m).unwrap().stream.analysis;
    assert_eq!((own.amplitude.lift_deg, own.lift_known), (49.0, true));
    let at = |lift, known| (Some(21_600), Escapement::CoAxial, lift, known);
    for (dir, s, want) in [
        // Named the same, wherever it is kept.
        ("/x/t", on_show("Pepsi", None, false), at(52.0, false)),
        ("/x/t", on_show(" Pepsi ", None, true), at(52.0, true)),
        // In the watch's folder, though named otherwise (renamed since).
        (
            "/lib/Pepsi/takes/t",
            on_show("Coke", Some(watch_dir), true),
            at(52.0, true),
        ),
        // Another watch, by name and folder: its own lift.
        (
            "/x/t",
            on_show("Coke", Some(watch_dir), true),
            at(49.0, true),
        ),
        (
            "/lib/Pepsi2/t",
            on_show("Coke", Some(watch_dir), false),
            at(49.0, true),
        ),
        // No watch named on show: nothing in common.
        ("/x/t", on_show("", None, false), at(49.0, true)),
    ] {
        assert_eq!(read(dir, s), want, "{dir} {s:?}");
    }
    // No watch named in the take either.
    let unnamed = Manifest {
        watch: None,
        ..m.clone()
    };
    let a = beside_settings(Path::new("/x/t"), &unnamed, &on_show("", None, false))
        .unwrap()
        .stream
        .analysis;
    assert_eq!(a.amplitude.lift_deg, 49.0);
    // A take kept with an empty name (`record --watch ""`), nothing named
    // on show: no watch in common, its own lift (Vernon 185).
    for named in ["", " "] {
        let blank = Manifest {
            watch: Some(named.into()),
            ..m.clone()
        };
        let a = beside_settings(Path::new("/x/t"), &blank, &on_show("", None, false))
            .unwrap()
            .stream
            .analysis;
        assert_eq!(
            (a.amplitude.lift_deg, a.lift_known),
            (49.0, true),
            "{named:?}"
        );
    }
}

/// The scan reads the stand's notes from a take's `session.json` (#3801),
/// and those an older take keeps on its session file's entries (#3053):
/// the Takes list tags the take from them. The same take with the key
/// taken out has none.
#[test]
fn a_take_keeps_the_stand_notes_its_files_give() {
    let dir = std::env::temp_dir().join(format!("otg-lib-stand-notes-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let note = "Dial Down (DD): the stand moved 2.5° while this position was measured, \
                more than the 1° a reading allows.";
    let flagged = format!(
        "[[recording]]\nfile = \".\"\nposition = \"DU\"\nend_s = 20.0\n\n\
         [[recording]]\nfile = \".\"\nposition = \"DD\"\nstart_s = 20.0\n\
         stand_note = \"{note}\"\n"
    );
    fs::write(dir.join("session.toml"), &flagged).unwrap();
    let words = |t: &Take| note::words(&t.stand_notes, |p| p.common().into());
    assert_eq!(words(&read_take(&dir, 0).unwrap()), [note]);
    let clean = flagged.replace(&format!("stand_note = \"{note}\"\n"), "");
    fs::write(dir.join("session.toml"), clean).unwrap();
    assert!(read_take(&dir, 0).unwrap().stand_notes.is_empty());
    let about = r#"{"stand_notes": [{"position": "DD", "fault": "left_limits"}]}"#;
    fs::write(dir.join("session.json"), about).unwrap();
    assert_eq!(
        words(&read_take(&dir, 0).unwrap()),
        ["DD: the stand left its limits while this position was measured."]
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A take whose Power Reserve results can't be read is listed as Power
/// Reserve with no position and no figures, never as a take of the first
/// position its session file names (Walter 299 on #3752): a turned run
/// whose visits can't be placed, and a damaged file.
#[test]
fn a_run_that_cant_be_read_is_listed_with_no_position_or_figures() {
    use crate::power_reserve::{cycle::Cycle, write, Ending, Heard, Results, FILE};
    let dir = scratch("refused").join("2026-12-23 10.00 Power Reserve");
    take(&dir, &[("a.flac", "DU")], 1, "2026-12-23T18:00:00Z");
    let mut c = Cycle::start(&[Position::CH, Position::CB], 6.0, 20.0, 0.0).unwrap();
    c.turned(26.0, 27.0);
    let heard = Heard {
        first_s: Some(0.0),
        last_s: Some(90.0),
        ..Heard::default()
    };
    let mut r = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    c.keep(&mut r);
    write(&dir, &r).unwrap();
    let mut about: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(take::RECORD)).unwrap()).unwrap();
    let mut lists = |gap: serde_json::Value| {
        about["breaks"] = serde_json::json!([{ "frame": 10, "audio_s": 1.0, "gap_s": gap }]);
        fs::write(dir.join(take::RECORD), about.to_string()).unwrap();
        read_take(&dir, 0).unwrap()
    };
    let t = lists(serde_json::json!(40.0));
    assert!(t.power_reserve.is_some() && t.is_power_reserve(), "{t:?}");
    let refused = lists(serde_json::Value::Null);
    fs::write(dir.join(FILE), "{").unwrap();
    for t in [refused, lists(serde_json::json!(40.0))] {
        assert!(t.power_reserve.is_none() && t.is_power_reserve(), "{t:?}");
        assert!(t.positions.is_empty() && t.at_end.is_some(), "{t:?}");
        let facts = t.facts(None);
        assert_eq!(facts[..2], ["Power Reserve", "Its results can't be read"]);
        assert!(!facts.join(" ").contains("s/d"), "{facts:?}");
    }
    let _ = fs::remove_dir_all(dir.parent().unwrap());
}

/// A Complication Test's take is known by its session file's stretches,
/// Off, On and Off again, or those done when it was stopped: its facts
/// name the test and give no figures (#3652). One that lists none of them
/// is an ordinary take.
#[test]
fn a_complication_tests_take_names_its_test() {
    let dir = std::env::temp_dir().join(format!("tg-complication-take-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    take(&dir, &[("a.wav", "DU")], 1, "2026-12-23T11:00:00Z");
    let listed = |stretches: &[&str]| {
        let mut toml = String::from("bph = 28800\n");
        for (i, c) in stretches.iter().enumerate() {
            let (a, b) = (i * 60 + 10, i * 60 + 60);
            toml += &format!(
                "\n[[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\n\
                 start_s = {a}\nend_s = {b}\ncomplication = \"{c}\"\n"
            );
        }
        fs::write(dir.join("session.toml"), toml).unwrap();
        read_take(&dir, 0).unwrap()
    };
    use crate::complication::Saved;
    for (stretches, saved) in [
        (&["off", "on", "off"][..], Saved::Whole),
        (&["off", "on"], Saved::Part),
        (&["off"], Saved::Part),
    ] {
        let t = listed(stretches);
        assert_eq!(t.complication_test, Some(saved), "{stretches:?}");
        assert_eq!(t.test(&dir), Some(TakeTest::Complication));
        let facts = t.facts(t.test(&dir));
        assert_eq!(facts, ["Complication Test", "Dial Up", "2:00"]);
    }
    let plain = "bph = 28800\n\n[[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\n";
    fs::write(dir.join("session.toml"), plain).unwrap();
    let t = read_take(&dir, 0).unwrap();
    assert_eq!((t.complication_test, t.test(&dir)), (None, None));
    let _ = fs::remove_dir_all(&dir);
}

/// A watch whose file is damaged is said to be there and why it can't be
/// read, by the name its folder has; a name no folder has is said to be
/// missing with the folders it might be in. A take that can't be read is no
/// such folder (#4076).
#[test]
fn a_damaged_watch_asked_for_by_name_is_not_said_to_be_missing() {
    let root = scratch("named-unread");
    let mut lib = Library::create(&root).unwrap();
    let good = lib.add(&Watch::new("Pepsi")).unwrap();
    let bad = good.join(TAKES).join("2026-10-21 10.00 Dial Down");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join(take::MANIFEST), "[[recording]\n").unwrap();
    lib.scan();
    assert_eq!(lib.named(" pepsi ").unwrap().dir, good);
    let none = format!("there is no watch called \"Diver\" in {}", root.display());
    assert_eq!(lib.named("Diver").unwrap_err(), none);

    let broken = lib.add(&Watch::new("Diver 1/2")).unwrap();
    fs::write(broken.join(WATCH_FILE), "name = [").unwrap();
    lib.scan();
    let why = lib.named("diver 1/2 ").unwrap_err();
    assert!(
        why.starts_with("\"diver 1/2\" is there but can't be read: ")
            && why.contains(&broken.join(WATCH_FILE).display().to_string()),
        "{why}"
    );
    let folder = broken.file_name().unwrap().to_string_lossy();
    assert_eq!(
        lib.named("Diver").unwrap_err(),
        format!("{none}, unless it is one that can't be read: {folder}")
    );
    let _ = fs::remove_dir_all(&root);
}

/// The file `p` held open as a virus scan holds one just written, so
/// Windows moves neither it nor its folder, and let go of after 0.3 s.
#[cfg(windows)]
pub(crate) fn held_for_a_moment(p: &Path) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_SHARE_READ and FILE_SHARE_WRITE, not FILE_SHARE_DELETE.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(p)
        .unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(held);
    })
}

/// A library with one watch, and beside it a take from outside with one
/// file of sound: what the tests of a file held open move (#4258). Gives
/// the scratch folder, the library, the watch's id and the take.
#[cfg(windows)]
fn to_be_held(name: &str) -> (PathBuf, Library, String, PathBuf) {
    let base = scratch(name);
    let mut lib = Library::create(&base.join("Watches")).unwrap();
    lib.add(&Watch::new("DayDate")).unwrap();
    let id = lib.watches[0].watch.id.clone();
    let t = base.join("2026-11-13 22.45 Dial Up");
    take(&t, &[(HELD, "DU")], 1, "2026-11-14T05:45:12Z");
    (base, lib, id, t)
}

/// The sound file of [`to_be_held`]'s take.
#[cfg(windows)]
const HELD: &str = "take_part01-001.flac";

/// When the file `p` was made: a move keeps it, a copy is made anew.
#[cfg(windows)]
fn made(p: &Path) -> std::time::SystemTime {
    fs::metadata(p).unwrap().created().unwrap()
}

/// A take added by moving it in while a virus scan holds its sound is
/// moved, with no copy to make (#4258).
#[cfg(windows)]
#[test]
fn a_take_held_for_a_moment_is_moved_in_not_copied() {
    let (base, mut lib, id, t) = to_be_held("held-add");
    let held = held_for_a_moment(&t.join(HELD));
    let plan = lib.plan_add(&t, &id, false).unwrap();
    held.join().unwrap();
    assert!(plan.moved().is_some_and(|to| to.join(HELD).is_file()));
    drop(lib);
    fs::remove_dir_all(&base).unwrap();
}

/// A take moved to a watch, or back to Unsorted Takes, while a virus scan
/// holds its sound is moved (#4258).
#[cfg(windows)]
#[test]
fn a_take_held_for_a_moment_moves_to_another_watch() {
    let (base, mut lib, id, t) = to_be_held("held-move");
    let (t, _) = lib.add_take(&t, &id, true).unwrap();
    let held = held_for_a_moment(&t.join(HELD));
    let to = lib.unfile_take(&t).unwrap();
    held.join().unwrap();
    assert!(to.join(HELD).is_file() && !t.exists());
    drop(lib);
    fs::remove_dir_all(&base).unwrap();
}

/// The Watches folder moved while a virus scan holds a file in it is
/// moved, not copied (#4258).
#[cfg(windows)]
#[test]
fn a_watches_folder_held_for_a_moment_is_moved_not_copied() {
    let (base, mut lib, id, t) = to_be_held("held-library");
    let (t, _) = lib.add_take(&t, &id, true).unwrap();
    let (root, to) = (lib.root.clone(), base.join("Moved"));
    let at = to.join(t.strip_prefix(&root).unwrap());
    drop(lib);
    let first = made(&t.join(HELD));
    let held = held_for_a_moment(&t.join(HELD));
    assert_eq!(move_library(&root, &to), Ok(None));
    held.join().unwrap();
    assert_eq!(made(&at.join(HELD)), first);
    fs::remove_dir_all(&base).unwrap();
}

/// Keep Analysis Only while a virus scan holds the take's sound goes
/// through (#4258).
#[cfg(windows)]
#[test]
fn a_take_held_for_a_moment_is_kept_as_its_analysis() {
    let (base, mut lib, id, t) = to_be_held("held-kept");
    let (t, _) = lib.add_take(&t, &id, true).unwrap();
    let kept = crate::analysis_take::kept_beside(&t);
    kept_at(&kept);
    let held = held_for_a_moment(&t.join(HELD));
    assert_eq!(lib.put_kept(&t, &kept, &take_stamp(&t)), Ok(None));
    held.join().unwrap();
    assert!(crate::analysis_take::is_analysis_only(&t) && !kept.exists());
    drop(lib);
    fs::remove_dir_all(&base).unwrap();
}
