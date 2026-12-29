//! Tests of the recorder (`recorder.rs`): saving, copies, breaks and
//! the clock log. Declared there as `recorder::tests`.

use super::*;
use std::time::Duration;

fn lock_info() -> SessionInfo {
    SessionInfo {
        watch: "Lock".into(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: None,
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    }
}

/// A folder being recorded into reads as in use, to this process and
/// any other; once finished, or its recorder gone without finishing,
/// it doesn't.
#[test]
fn a_recording_folder_is_in_use_only_while_recorded() {
    let parent = std::env::temp_dir().join(format!("tg-rec-lock-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parent);
    let r = Recorder::start(&parent, lock_info()).unwrap();
    let dir = r.dir().to_path_buf();
    assert!(in_use(&dir));
    let done = r.finish(None).unwrap();
    assert!(!in_use(&done));
    // The lock lives beside the folder, never in it, and goes on finish.
    assert!(!lock_path(&done).exists());
    assert!(fs::read_dir(&done).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".lock")));
    let _ = fs::remove_dir_all(&done);
    // Dropped without finishing (a crash, a recording fault): let go.
    let r = Recorder::start(&parent.join("again"), lock_info()).unwrap();
    let dir = r.dir().to_path_buf();
    drop(r);
    assert!(!in_use(&dir));
    remove_stale_lock(&dir);
    assert!(!lock_path(&dir).exists());
    let _ = fs::remove_dir_all(&parent);
}

/// A recorder unlocks its folder itself, finished or dropped, rather than
/// leave it to the file's close, after which Windows can hold the lock a
/// moment longer: a second handle on the lock's file stands in for that.
#[test]
fn a_recording_folder_is_unlocked_before_its_lock_is_closed() {
    let parent = std::env::temp_dir().join(format!("tg-rec-unlock-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parent);
    for finished in [true, false] {
        let r = Recorder::start(&parent.join(finished.to_string()), lock_info()).unwrap();
        let _lingers = r.lock.as_ref().unwrap().try_clone().unwrap();
        let other = File::open(lock_path(r.dir())).unwrap();
        assert!(other.try_lock().is_err(), "held while recorded");
        match finished {
            true => drop(r.finish(None).unwrap()),
            false => drop(r),
        }
        assert!(other.try_lock().is_ok(), "finished: {finished}");
    }
    let _ = fs::remove_dir_all(&parent);
}

/// A file of the user's own that has the lock's name keeps its words
/// through a recording (Vernon 425 on #4440); a lock left empty goes.
#[test]
fn holding_a_folder_keeps_a_file_of_the_locks_name() {
    let root = std::env::temp_dir().join(format!("tg-rec-hold-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let dir = root.join("One");
    fs::write(lock_path(&dir), "my note").unwrap();
    let held = hold(&dir).unwrap();
    assert!(in_use(&dir));
    let_go(&dir, Some(held));
    assert_eq!(fs::read_to_string(lock_path(&dir)).unwrap(), "my note");
    fs::write(lock_path(&dir), "").unwrap();
    let_go(&dir, hold(&dir));
    assert!(!lock_path(&dir).exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn two_takes_started_in_one_second_keep_their_own_folders() {
    // A Quick Listen stopped and started again within the second: the
    // first take's folder and files stay as they were.
    let parent = std::env::temp_dir().join(format!("tg-rec-same-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parent);
    let info = || SessionInfo {
        watch: "Same".into(),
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
    let block = |at| Block {
        samples: vec![0.25; 8000],
        at,
    };
    let (first, second) = loop {
        let mut a = Recorder::start(&parent, info()).unwrap();
        a.write(&block(SystemTime::now())).unwrap();
        let a = a.finish(None).unwrap();
        let kept: Vec<(std::ffi::OsString, Vec<u8>)> = fs::read_dir(&a)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (e.file_name(), fs::read(e.path()).unwrap())
            })
            .collect();
        let b = Recorder::start(&parent, info()).unwrap();
        if a.file_name().unwrap().to_string_lossy()[..19] == stamp_of(b.started_utc()) {
            break ((a, kept), b);
        }
        drop(b);
        let _ = fs::remove_dir_all(&parent);
    };
    let ((a, kept), b) = (first, second);
    assert_ne!(a, b.dir());
    assert_eq!(
        b.dir().file_name(),
        Some(format!("{}_2", a.file_name().unwrap().to_string_lossy()).as_ref())
    );
    for (name, bytes) in &kept {
        assert_eq!(&fs::read(a.join(name)).unwrap(), bytes, "{name:?}");
    }
    drop(b);
    let _ = fs::remove_dir_all(&parent);
}

#[test]
fn records_audio_clock_and_settings() {
    let parent = std::env::temp_dir().join(format!("tg-rec-{}", std::process::id()));
    let info = SessionInfo {
        watch: "Test 3235".into(),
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
    let mut r = Recorder::start(&parent, info).unwrap();
    let t0 = SystemTime::now();
    for k in 0..25 {
        let samples: Vec<f32> = (0..8000).map(|i| ((i + k) % 100) as f32 / 200.0).collect();
        r.write(&Block {
            samples,
            at: t0 + Duration::from_secs(k),
        })
        .unwrap();
    }
    // Readable while it carries on, after a flush, as a report cuts it.
    r.flush().unwrap();
    let now = crate::excerpt::cut(&r.segment_paths(), 20.0, 300.0).unwrap();
    assert_eq!(now.frames(), 5 * 8000);
    r.note("turned to DD").unwrap();
    let dir = r.finish(Some(serde_json::json!({"rate": 1.0}))).unwrap();
    let audio = crate::audio::load(&dir.join("audio-001.wav")).unwrap();
    assert_eq!(audio.samples.len(), 25 * 8000);
    assert!((audio.samples[3] - 3.0 / 200.0).abs() < 1e-4);
    let clock = fs::read_to_string(dir.join("clock.csv")).unwrap();
    let pairs = crate::clock::parse_log(&clock, 8000, 2).unwrap();
    // A line a second over the first 3 s of sound (the blocks at 0, 1
    // and 2 s), then every 10 s (12 and 22 s), and the end at 24 s.
    assert_eq!(pairs.len(), 6);
    assert!((pairs[1].0 - 2.0).abs() < 1e-9, "{:?}", pairs[1]);
    assert!((pairs[3].0 - 13.0).abs() < 1e-9, "{:?}", pairs[3]);
    let session = fs::read_to_string(dir.join("session.json")).unwrap();
    assert!(session.contains("\"position\": \"DU\""));
    // Never paused: no breaks key at all, as before there were breaks.
    assert!(!session.contains("breaks"), "{session}");
    assert!(session.contains("turned to DD"));
    assert!(dir
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_Test_3235_DU"));
    fs::remove_dir_all(&parent).unwrap();
}

pub(super) fn save_fixture(name: &str) -> (Recorder, PathBuf) {
    let base = std::env::temp_dir().join(format!("tg-save-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let info = SessionInfo {
        watch: "Save test".into(),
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
    let mut r = Recorder::start(&base.join("live"), info).unwrap();
    append_second(&mut r, 1);
    (r, base)
}

/// The takes folder of the watch in the folder `watch`, which is made.
pub(super) fn takes_of(watch: &Path) -> PathBuf {
    fs::create_dir_all(watch).unwrap();
    watch.join("takes")
}

/// Wait for the closed hours to be kept as FLAC, and `session.json` to
/// name them so.
fn settle(r: &mut Recorder) {
    if r.reap(true) {
        r.write_session(None, None).unwrap();
    }
}

pub(super) fn append_second(r: &mut Recorder, second: u64) {
    r.write(&Block {
        samples: vec![0.1; 8000],
        at: UNIX_EPOCH + Duration::from_secs(second),
    })
    .unwrap();
}

fn saved_bytes(dir: &Path) -> std::collections::BTreeMap<std::ffi::OsString, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.file_name(), fs::read(e.path()).unwrap())
        })
        .collect()
}

/// A take kept up to date while it records: each save into the copy
/// adds the sound since to the hour still being written, in place,
/// and the copy reads as the recording did at each save. The clock log
/// takes no line for the saves, so it reads as it would unsaved.
#[test]
fn a_streamed_save_adds_the_sound_since_in_place() {
    let (mut r, base) = save_fixture("streamed");
    let parent = base.join("saved");
    let mut lines = Vec::new();
    // The copy's file, by its identity on disk: the same file grown,
    // not a new one put in its place.
    let mut file_id = None;
    for second in 2..=20 {
        append_second(&mut r, second);
        let copy = r
            .begin_stream_save(&parent, "", None, &[])
            .unwrap()
            .write()
            .unwrap();
        r.note_saved(&copy);
        let wav = copy.dir.join("audio-001.wav");
        let (path, len) = r.grown.clone().expect("the open hour noted");
        assert_eq!(
            (path, len),
            (wav.clone(), fs::metadata(&wav).unwrap().len())
        );
        let saved = crate::audio::load(&wav).unwrap();
        assert_eq!(saved.samples.len() as u64, second * 8000, "at {second} s");
        // The same bytes as the recording's own hour at the save.
        r.flush().unwrap();
        let live = fs::read(r.dir().join("audio-001.wav")).unwrap();
        assert_eq!(fs::read(&wav).unwrap(), live, "at {second} s");
        let id = file_identity(&wav);
        assert_eq!(
            *file_id.get_or_insert(id),
            id,
            "grown in place at {second} s"
        );
        lines.push(fs::read_to_string(copy.dir.join("clock.csv")).unwrap());
    }
    // The copy's log is the recording's own, lines on its cadence only:
    // a line a second over the first 3 s, then every 10 s.
    let clock = lines.last().unwrap();
    let pairs = crate::clock::parse_log(clock, 8000, 2).unwrap();
    assert_eq!(pairs.len(), 4, "{clock}");
    // A copy changed behind the save's back is copied whole again.
    let wav = base
        .join("saved")
        .join(r.saved_name.clone().unwrap())
        .join("audio-001.wav");
    let mut f = fs::OpenOptions::new().append(true).open(&wav).unwrap();
    f.write_all(&[0; 7]).unwrap();
    drop(f);
    append_second(&mut r, 21);
    let copy = r
        .begin_stream_save(&parent, "", None, &[])
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&copy);
    r.flush().unwrap();
    assert_eq!(
        fs::read(&wav).unwrap(),
        fs::read(r.dir().join("audio-001.wav")).unwrap()
    );
    if let Some(id) = file_identity(&wav) {
        assert_ne!(Some(id), file_id.flatten(), "copied whole");
    }
    fs::remove_dir_all(&base).unwrap();
}

/// A copy moved (filed under a watch) and noted with
/// [`Recorder::copy_moved`] goes on growing in place where it is, and
/// Save Again saves into it there under its new name.
#[test]
fn a_moved_copy_goes_on_growing_where_it_is() {
    let (mut r, base) = save_fixture("moved");
    let stream = |r: &mut Recorder, parent: &Path| {
        let copy = r
            .begin_stream_save(parent, "", None, &[])
            .unwrap()
            .write()
            .unwrap();
        r.note_saved(&copy);
        copy.dir
    };
    append_second(&mut r, 2);
    let from = stream(&mut r, &base.join("unsorted"));
    let to = base.join("watch").join("moved take");
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::rename(&from, &to).unwrap();
    r.copy_moved(&from, &to);
    let wav = to.join("audio-001.wav");
    let id = file_identity(&wav);
    append_second(&mut r, 3);
    assert_eq!(stream(&mut r, to.parent().unwrap()), to);
    assert_eq!(file_identity(&wav), id, "grown in place");
    let saved = crate::audio::load(&wav).unwrap();
    assert_eq!(saved.samples.len(), 3 * 8000);
    fs::remove_dir_all(&base).unwrap();
}

/// Which file `p` is on disk (a new file put in its place is
/// another), where the system says: Windows may give a file put in
/// another's place the other's creation time.
fn file_identity(p: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(fs::metadata(p).unwrap().ino())
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        None
    }
}

/// A save copies the recording as it stood when it began, though the
/// recording carries on before the copy is written: more sound, a
/// clock line, and the file it was writing closed with its full length
/// in its header.
#[test]
fn a_save_copies_the_recording_as_it_stood_when_it_began() {
    let (mut r, base) = save_fixture("as-it-stood");
    append_second(&mut r, 2);
    let pending = r.begin_save(&base.join("saved"), "", None, &[]).unwrap();
    let clock_then = fs::read(r.dir().join("clock.csv")).unwrap();
    for second in 3..=14 {
        append_second(&mut r, second);
    }
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 20);
    r.flush().unwrap();
    let copy = pending.write().unwrap();
    r.note_saved(&copy);
    let first = crate::audio::load(&copy.dir.join("audio-001.wav")).unwrap();
    assert_eq!(first.samples.len(), 2 * 8000);
    assert!(!copy.dir.join("audio-002.wav").exists());
    assert_eq!(fs::read(copy.dir.join("clock.csv")).unwrap(), clock_then);
    // Save Again brings the same copy up to now.
    let again = r.save_copy(&base.join("saved"), "", None).unwrap();
    assert_eq!(again, copy.dir);
    // Closed by the pause since, the first hour is saved as FLAC, in
    // place of the WAV saved before.
    let first = crate::audio::load(&again.join("audio-001.flac")).unwrap();
    assert_eq!(first.samples.len(), 14 * 8000);
    assert!(!again.join("audio-001.wav").exists());
    let second = crate::audio::load(&again.join("audio-002.wav")).unwrap();
    assert_eq!(second.samples.len(), 8000);
    assert_eq!(
        fs::read(again.join("clock.csv")).unwrap(),
        fs::read(r.dir().join("clock.csv")).unwrap()
    );
    drop(r);
    let _ = fs::remove_dir_all(&base);
}

/// A save counts the bytes it copies: from 0, never down, to all of them,
/// an hour kept as FLAC by its WAV's. An hour already in the copy isn't
/// counted, nor, for a take recording into its folder, the sound there
/// (#4660).
#[test]
fn a_save_counts_the_bytes_it_copies() {
    let (mut r, base) = save_fixture("counted");
    for second in 2..=40 {
        append_second(&mut r, second);
    }
    r.flush().unwrap();
    let into = base.join("saved");
    let size = |r: &Recorder, f: &str| fs::metadata(r.dir().join(f)).unwrap().len();
    let write = |r: &mut Recorder, pending: PendingSave| {
        let count = pending.copied();
        assert_eq!(count.so_far().0, 0);
        let mut copy = None;
        let seen = crate::copied::seen_during(&count, || copy = Some(pending.write().unwrap()));
        assert!(seen.is_sorted(), "{seen:?}");
        r.note_saved(&copy.unwrap());
        let (done, all) = count.so_far();
        assert_eq!(done, all);
        all
    };
    // The hour being written, and the clock log.
    let first = r.begin_stream_save(&into, "", None, &[]).unwrap();
    let (wav, log) = (size(&r, "audio-001.wav"), size(&r, "clock.csv"));
    assert_eq!(write(&mut r, first), wav + log);
    // Only the sound since.
    append_second(&mut r, 41);
    let grown = r.begin_stream_save(&into, "", None, &[]).unwrap();
    let (more, log) = (size(&r, "audio-001.wav") - wav, size(&r, "clock.csv"));
    assert!(more > 0);
    assert_eq!(write(&mut r, grown), more + log);
    // Closed, it is written whole into another folder, as a FLAC.
    r.pause().unwrap();
    let elsewhere = r.begin_save(&base.join("other"), "", None, &[]).unwrap();
    let hour: u64 = elsewhere.files[0].len;
    let log = size(&r, "clock.csv");
    assert_eq!(write(&mut r, elsewhere), hour + log);
    // Saved there again, the hour is there already.
    let again = r.begin_save(&base.join("other"), "", None, &[]).unwrap();
    assert!(again.copied().so_far().1 > log);
    let log = size(&r, "clock.csv");
    assert_eq!(write(&mut r, again), log);
    drop(r);
    let _ = fs::remove_dir_all(&base);
}

/// A save begun while an hour is being written still copies it when a
/// pause keeps that hour as FLAC, its WAV gone, before the copy (#1409).
#[test]
fn a_save_copies_the_open_hour_though_it_is_kept_as_flac_before_the_copy() {
    let (mut r, base) = save_fixture("open-hour-converted");
    append_second(&mut r, 2);
    let pending = r.begin_save(&base.join("saved"), "", None, &[]).unwrap();
    for second in 3..=14 {
        append_second(&mut r, second);
    }
    r.pause().unwrap();
    let t = std::time::Instant::now();
    while !r.converting.iter().all(|(_, job)| job.is_finished()) {
        assert!(t.elapsed().as_secs() < 60, "the hour was not kept as FLAC");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!r.dir().join("audio-001.wav").exists());
    assert!(r.dir().join("audio-001.flac").exists());
    let copy = pending.write().unwrap();
    r.note_saved(&copy);
    let first = crate::audio::load(&copy.dir.join("audio-001.wav")).unwrap();
    assert_eq!(first.samples.len(), 2 * 8000);
    drop(r);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn failed_staging_and_installation_preserve_the_previous_copy_and_retry() {
    let files: &[(&str, &[u8])] = &[
        ("session.toml", b"old manifest"),
        ("positions-test.json", b"old results"),
    ];
    for step in [SaveStep::Stage, SaveStep::Install] {
        for failed_file in [
            "audio-001.wav",
            "clock.csv",
            "session.json",
            "session.toml",
            "positions-test.json",
        ] {
            let (mut r, base) = save_fixture(&format!("{step:?}-{failed_file}"));
            let parent = base.join("saved");
            let dest = r.save_copy_with_files(&parent, "", None, files).unwrap();
            fs::write(dest.join("owners-note.txt"), "keep this").unwrap();
            let old = saved_bytes(&dest);
            append_second(&mut r, 2);
            let newer: &[(&str, &[u8])] = &[
                ("session.toml", b"new manifest"),
                ("positions-test.json", b"new results"),
            ];
            let error = r
                .save_copy_using(&parent, "", None, newer, |at, path| {
                    if at == step && path.file_name().unwrap() == failed_file {
                        Err(io::Error::other("injected save failure"))
                    } else {
                        Ok(())
                    }
                })
                .unwrap_err();
            assert!(error.to_string().contains("injected save failure"));
            assert_eq!(saved_bytes(&dest), old, "{step:?} at {failed_file}");
            assert_eq!(
                fs::read_dir(&parent).unwrap().count(),
                1,
                "no abandoned staging"
            );
            let live: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(r.dir().join("session.json")).unwrap())
                    .unwrap();
            assert!(live["ended_utc"].is_null(), "live metadata stays open");
            assert_eq!(
                r.save_copy_with_files(&parent, "", None, newer).unwrap(),
                dest
            );
            assert_eq!(
                fs::read(dest.join("session.toml")).unwrap(),
                b"new manifest"
            );
            assert_eq!(
                fs::read(dest.join("positions-test.json")).unwrap(),
                b"new results"
            );
            assert_eq!(
                fs::read(dest.join("owners-note.txt")).unwrap(),
                b"keep this"
            );
            let wav = hound::WavReader::open(dest.join("audio-001.wav")).unwrap();
            assert_eq!(wav.duration(), 16000);
            drop(wav);
            drop(r);
            fs::remove_dir_all(base).unwrap();
        }
    }
}

/// A kill at any step of a save leaves the take a `session.json` it can be
/// read by: as each file goes in, and as a failed save is undone (#3849).
#[test]
fn a_take_saved_again_is_never_without_its_session_file() {
    let manifest = |b: &'static [u8]| [("session.toml", b)];
    for failed_file in [None, Some("session.json"), Some("session.toml")] {
        let failed_name = failed_file.unwrap_or("none");
        let (mut r, base) = save_fixture(&format!("never-without-{failed_name}"));
        let parent = base.join("saved");
        let dest = r
            .save_copy_with_files(&parent, "", None, &manifest(b"old"))
            .unwrap();
        let old = saved_bytes(&dest);
        append_second(&mut r, 2);
        let mut steps = Vec::new();
        let saved = r.save_copy_using(&parent, "", None, &manifest(b"new"), |step, path| {
            let there = fs::read(dest.join("session.json"));
            let readable =
                there.is_ok_and(|b| serde_json::from_slice::<serde_json::Value>(&b).is_ok());
            assert!(readable, "{step:?} of {}", path.display());
            steps.push(step);
            let name = path.file_name().and_then(|n| n.to_str());
            match step == SaveStep::Install && name == failed_file {
                true => Err(io::Error::other("injected save failure")),
                false => Ok(()),
            }
        });
        assert!(steps.contains(&SaveStep::Install));
        assert_eq!(saved.is_err(), failed_file.is_some());
        assert_eq!(steps.contains(&SaveStep::Restore), failed_file.is_some());
        assert_eq!(saved_bytes(&dest) == old, failed_file.is_some());
        drop(r);
        fs::remove_dir_all(base).unwrap();
    }
}

/// The old file is kept without being taken from its place, and one that
/// isn't there is said so.
#[test]
fn an_old_file_is_kept_in_both_places() {
    let (r, base) = save_fixture("keep-old");
    let (to, backup) = (base.join("to"), base.join("backup"));
    assert!(!keep_old(&to, &backup).unwrap());
    fs::write(&to, "old").unwrap();
    assert!(keep_old(&to, &backup).unwrap());
    // No link can be made over a file: a copy, as where a disk has none.
    fs::remove_file(&backup).unwrap();
    fs::write(&backup, "in the way").unwrap();
    assert!(keep_old(&to, &backup).unwrap());
    assert_eq!(fs::read(&backup).unwrap(), b"old");
    assert_eq!(fs::read(&to).unwrap(), b"old");
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_missing_recorded_segment_prevents_an_incomplete_copy() {
    let (mut r, base) = save_fixture("missing-segment");
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 62);
    settle(&mut r);
    let first = r.dir().join("audio-001.flac");
    let bytes = fs::read(&first).unwrap();
    // The first segment is closed, so this fault is portable to Windows.
    fs::remove_file(&first).unwrap();
    let parent = base.join("saved");
    assert!(r.save_copy(&parent, "", None).is_err());
    assert!(r.saved_name.is_none());
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
    fs::write(&first, &bytes).unwrap();
    let dest = r.save_copy(&parent, "", None).unwrap();
    assert_eq!(fs::read(dest.join("audio-001.flac")).unwrap(), bytes);
    assert_eq!(
        hound::WavReader::open(dest.join("audio-002.wav"))
            .unwrap()
            .duration(),
        8000
    );
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn failed_first_save_does_not_claim_a_copy_name_or_leave_a_partial_take() {
    let (mut r, base) = save_fixture("first");
    let parent = base.join("saved");
    let result = r.save_copy_using(&parent, "First", None, &[], |step, path| {
        if step == SaveStep::Install && path.file_name().unwrap() == "session.json" {
            Err(io::Error::other("injected first save failure"))
        } else {
            Ok(())
        }
    });
    assert!(result.is_err());
    assert!(r.saved_name.is_none());
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
    let dest = r.save_copy(&parent, "Retry", None).unwrap();
    assert!(dest
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .ends_with("_Retry"));
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn failed_rollback_keeps_recovery_files_and_reports_their_location() {
    let (mut r, base) = save_fixture("rollback");
    fs::create_dir(base.join("saved")).unwrap();
    let parent = base.join("saved").join("..").join("saved");
    let dest = r.save_copy(&parent, "", None).unwrap();
    let old_audio = fs::read(dest.join("audio-001.wav")).unwrap();
    append_second(&mut r, 2);
    let error = r
        .save_copy_using(&parent, "", None, &[], |step, path| {
            if (step == SaveStep::Install && path.file_name().unwrap() == "clock.csv")
                || (step == SaveStep::Restore && path.file_name().unwrap() == "audio-001.wav")
            {
                Err(io::Error::other("injected failure"))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
    let recovery = fs::read_dir(&parent)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".timegrapher-save-")
        })
        .unwrap();
    let message = error.to_string();
    assert!(message.contains("rollback failed"));
    let reported = PathBuf::from(
        message
            .split_once("; recovery files retained in ")
            .expect("the error must give the complete recovery path")
            .1,
    );
    assert!(
        reported.is_dir(),
        "reported recovery path is unusable: {message}"
    );
    // Windows' temp path can use RUNNER~1 while canonical paths use
    // runneradmin. Check identity, then read the exact reported location.
    assert_eq!(
        fs::canonicalize(&reported).unwrap(),
        fs::canonicalize(&recovery).unwrap(),
        "{message}; discovered recovery: {}",
        recovery.display()
    );
    assert_eq!(
        fs::canonicalize(reported.parent().unwrap()).unwrap(),
        fs::canonicalize(&parent).unwrap(),
        "{message}; expected save parent: {}",
        parent.display()
    );
    assert_eq!(
        fs::read(reported.join("backup/audio-001.wav")).unwrap(),
        old_audio
    );
    assert_eq!(
        reported.parent().unwrap().as_os_str(),
        parent.as_os_str(),
        "the recovery error must retain the caller's path spelling: {message}"
    );
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn saved_copy_retains_the_callers_relative_path() {
    let (mut r, base) = save_fixture("caller-path");
    // No process-wide current-directory change: exercise a relative caller
    // path even when the platform's temp directory already is canonical.
    let relative = PathBuf::from(format!("tg-save-relative-{}", std::process::id()));
    fs::create_dir_all(relative.join("saved")).unwrap();
    let parent = relative.join("saved").join("..").join("saved");
    let dest = r.save_copy(&parent, "", None).unwrap();
    assert_eq!(
        dest.as_os_str(),
        parent.join(r.saved_name.as_ref().unwrap()).as_os_str()
    );
    assert!(dest.join("session.json").is_file());
    append_second(&mut r, 2);
    let again = r
        .save_copy_using(&parent, "", None, &[], |_, path| {
            assert_eq!(path.parent().unwrap().as_os_str(), dest.as_os_str());
            Ok(())
        })
        .unwrap();
    assert_eq!(again.as_os_str(), dest.as_os_str());

    // Canonical identity checks must still work for relative paths. The
    // descendant destination does not yet exist; the ancestor does.
    let mut local = Recorder::start(&relative.join("live"), r.info.clone()).unwrap();
    let nested = local.dir().join("nested");
    assert!(!nested.join(local.copy_name("")).exists());
    assert!(local.save_copy(&nested, "", None).is_err());
    let live = local.dir().to_path_buf();
    local.note_copy(&live);
    assert!(local.save_copy(&relative.join("live"), "", None).is_err());
    local.note_copy(&relative.join("live"));
    assert!(local.save_copy(&relative, "", None).is_err());
    append_second(&mut local, 1);
    assert_eq!(local.duration_s(), 1.0);
    drop(local);
    drop(r);
    fs::remove_dir_all(relative).unwrap();
    fs::remove_dir_all(base).unwrap();
}

#[cfg(unix)]
#[test]
fn symlinked_parents_retain_spelling_without_bypassing_alias_checks() {
    let (mut r, base) = save_fixture("parent-alias");
    let real = base.join("saved");
    fs::create_dir(&real).unwrap();
    let alias = base.join("saved-alias");
    std::os::unix::fs::symlink(&real, &alias).unwrap();
    let dest = r.save_copy(&alias, "", None).unwrap();
    assert_eq!(dest.parent().unwrap().as_os_str(), alias.as_os_str());
    assert_eq!(
        fs::canonicalize(&dest).unwrap(),
        fs::canonicalize(real.join(dest.file_name().unwrap())).unwrap()
    );
    let live_alias = base.join("live-alias");
    std::os::unix::fs::symlink(r.dir(), &live_alias).unwrap();
    assert!(!live_alias.join(r.saved_name.as_ref().unwrap()).exists());
    let before = fs::read(r.dir().join("session.json")).unwrap();
    assert!(r.save_copy(&live_alias, "", None).is_err());
    assert_eq!(fs::read(r.dir().join("session.json")).unwrap(), before);
    append_second(&mut r, 2);
    assert_eq!(r.duration_s(), 2.0);
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn companion_names_cannot_replace_recorder_files_or_escape_the_take() {
    let (mut r, base) = save_fixture("names");
    for name in [
        "../outside",
        "folder/file",
        "folder\\file",
        "/absolute",
        "session.json",
        "SESSION.JSON",
        "clock.csv",
        "audio-999.wav",
        "file:stream",
    ] {
        assert!(
            r.save_copy_with_files(&base.join("saved"), "", None, &[(name, b"bad")])
                .is_err(),
            "{name}"
        );
    }
    assert!(r
        .save_copy_with_files(
            &base.join("saved"),
            "",
            None,
            &[("session.toml", b"one"), ("SESSION.TOML", b"two")]
        )
        .is_err());
    assert!(r.saved_name.is_none());
    assert!(!base.join("saved").exists());
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_copy_cannot_alias_the_live_recording() {
    let (mut r, base) = save_fixture("alias");
    let live = r.dir().to_path_buf();
    r.note_copy(&live);
    let before = fs::read(r.dir().join("session.json")).unwrap();
    let source_parent = r.dir().parent().unwrap().to_path_buf();
    assert_eq!(source_parent.join(r.saved_name.as_ref().unwrap()), r.dir());
    assert!(r.save_copy(&source_parent, "", None).is_err());
    let nested = r.dir().join("nested");
    assert!(r.save_copy(&nested, "", None).is_err());
    assert_eq!(fs::read(r.dir().join("session.json")).unwrap(), before);
    append_second(&mut r, 2);
    assert_eq!(r.duration_s(), 2.0);
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[cfg(unix)]
#[test]
fn a_symlinked_destination_cannot_alias_live_files() {
    let (mut r, base) = save_fixture("symlink-alias");
    let parent = base.join("saved");
    fs::create_dir_all(&parent).unwrap();
    let name = r.copy_name("");
    std::os::unix::fs::symlink(r.dir(), parent.join(name)).unwrap();
    let before = fs::read(r.dir().join("session.json")).unwrap();
    assert!(r.save_copy(&parent, "", None).is_err());
    assert_eq!(fs::read(r.dir().join("session.json")).unwrap(), before);
    append_second(&mut r, 2);
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

#[cfg(unix)]
#[test]
fn a_closed_saved_segment_cannot_link_back_to_live_audio() {
    let (mut r, base) = save_fixture("closed-symlink");
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 62);
    settle(&mut r);
    let parent = base.join("saved");
    let dest = r.save_copy(&parent, "", None).unwrap();
    let first = dest.join("audio-001.flac");
    let original = fs::read(&first).unwrap();
    fs::remove_file(&first).unwrap();
    std::os::unix::fs::symlink(r.dir().join("audio-001.flac"), &first).unwrap();
    let metadata = fs::read(dest.join("session.json")).unwrap();
    append_second(&mut r, 63);
    assert!(r.save_copy(&parent, "", None).is_err());
    assert_eq!(fs::read(dest.join("session.json")).unwrap(), metadata);
    // Repair the unsafe destination and retry; discarding scratch must
    // leave a self-contained saved take, not dangling links.
    fs::remove_file(&first).unwrap();
    fs::write(&first, &original).unwrap();
    r.save_copy(&parent, "", None).unwrap();
    let scratch = r.dir().to_path_buf();
    drop(r);
    fs::remove_dir_all(scratch).unwrap();
    assert_eq!(fs::read(&first).unwrap(), original);
    assert!(hound::WavReader::open(dest.join("audio-002.wav")).is_ok());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_take_of_a_few_seconds_has_a_clock_log_to_fit() {
    // Takes far shorter than the 10 s between clock lines, in blocks of
    // 0.1 s arriving a few ms apart from where they are due and one
    // 60 ms late: the clock fits from the log, in a copy saved while
    // listening and in the take when it stops, and corrects nothing.
    for (n, take_s) in [(0, 2.5), (1, 15.0)] {
        let base = std::env::temp_dir().join(format!("tg-short-{}-{n}", std::process::id()));
        let info = SessionInfo {
            watch: String::new(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: Some(28800),
            device: "test".into(),
            sample_rate: 8000,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        let mut r = Recorder::start(&base.join("tmp"), info).unwrap();
        let t0 = SystemTime::now();
        let blocks = (take_s * 10.0) as u64;
        for k in 0..blocks {
            let late_ms = if k == 15 { 60 } else { (k * 7) % 5 };
            r.write(&Block {
                samples: vec![0.1; 800],
                at: t0 + Duration::from_millis(100 * (k + 1) + late_ms),
            })
            .unwrap();
        }
        let fit = |dir: &Path| {
            let clock = fs::read_to_string(dir.join("clock.csv")).unwrap();
            let pairs = crate::clock::parse_log(&clock, 8000, 2).unwrap();
            let fit = crate::clock::ClockFit::for_rates(&pairs)
                .unwrap_or_else(|e| panic!("{take_s} s: {e}\n{clock}"));
            assert!(!fit.corrects(), "{take_s} s: {clock}");
            pairs.len()
        };
        let copy = r.save_copy(&base.join("saved"), "", None).unwrap();
        let lines = fit(&copy);
        let dir = r.finish(None).unwrap();
        assert_eq!(fit(&dir), lines);
        assert!(lines < crate::clock::MIN_POINTS, "{take_s} s: {lines}");
        if n == 0 {
            // Where each line falls: the first block (0.1 s of sound,
            // at 0.100 s), one a second after it (1.1 s at 1.100 s and
            // 2.1 s at 2.100 s), and the end (2.5 s at 2.503 s).
            let clock = fs::read_to_string(dir.join("clock.csv")).unwrap();
            let pairs = crate::clock::parse_log(&clock, 8000, 2).unwrap();
            let audio: Vec<f64> = pairs.iter().map(|q| q.0).collect();
            let host: Vec<f64> = pairs.iter().map(|q| q.1 - pairs[0].1).collect();
            for (got, want) in audio.iter().zip([0.1, 1.1, 2.1, 2.5]) {
                assert!((got - want).abs() < 1e-9, "{audio:?}");
            }
            for (got, want) in host.iter().zip([0.0, 1.0, 2.0, 2.403]) {
                assert!((got - want).abs() < 1e-6, "{host:?}");
            }
            assert_eq!(pairs.len(), 4, "{clock}");
        }
        std::fs::remove_dir_all(&base).ok();
    }
}

/// A computer busy for the first 5 of 11 minutes hands over blocks up to
/// 15 ms late, from a card that is right: the clock log takes the least
/// late block of each 10 s, so the card reads right (#3923). A pause still
/// has the last block before it and the first after it on the log, however
/// late they are, so its gap is measured as it was.
#[test]
fn a_busy_computer_does_not_tilt_the_clock_log() {
    let base = std::env::temp_dir().join(format!("tg-busy-{}", std::process::id()));
    let info = SessionInfo {
        watch: String::new(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28800),
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let mut r = Recorder::start(&base, info).unwrap();
    r.without_sound().unwrap();
    let t0 = SystemTime::now();
    // Blocks of 0.1 s; after the pause, one minute later.
    let write = |r: &mut Recorder, k: u64, late_us: u64, paused_s: u64| {
        r.write(&Block {
            samples: vec![0.1; 800],
            at: t0 + Duration::from_micros(100_000 * (k + 1) + late_us + paused_s * 1_000_000),
        })
        .unwrap();
    };
    for k in 0..6600 {
        // 0 to 15 ms, in no order.
        let late_us = if k < 3000 { (k * 7919) % 15_001 } else { 0 };
        write(&mut r, k, late_us, 0);
    }
    let read = |r: &Recorder| {
        let clock = fs::read_to_string(r.dir().join("clock.csv")).unwrap();
        crate::clock::parse_log(&clock, 8000, 2).unwrap()
    };
    let pairs = read(&r);
    let fit = crate::clock::ClockFit::for_rates(&pairs).unwrap();
    assert!(fit.ppm.abs() < 1.0, "{} ppm", fit.ppm);

    write(&mut r, 6600, 9_000, 0);
    r.pause().unwrap();
    write(&mut r, 6601, 12_000, 60);
    let after = read(&r);
    let ends: Vec<f64> = after[pairs.len()..].iter().map(|q| q.0).collect();
    assert_eq!(ends, [660.1, 660.2], "the lines either side of the pause");
    let gap = after[pairs.len() + 1].1 - after[pairs.len()].1;
    assert!((gap - 60.103).abs() < 1e-4, "{gap} s");
    std::fs::remove_dir_all(&base).ok();
}

/// The least late block of one 10 s can be its last and that of the next
/// its first, so two regular lines lie as close as the pair at a pause
/// (`clock::PAUSE_PAIR_S`). The computer's clock set 2 s on between two
/// such lines, no pause listed, is read as one break of 2 s, where it
/// fell (#3923).
#[test]
fn a_step_between_two_lines_a_block_apart_is_one_break() {
    let base = std::env::temp_dir().join(format!("tg-close-lines-{}", std::process::id()));
    let info = SessionInfo {
        watch: String::new(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28800),
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let mut r = Recorder::start(&base, info).unwrap();
    r.without_sound().unwrap();
    let t0 = SystemTime::now();
    // Blocks of 20 ms, all 5 ms late but those the lines before the step
    // are due at and the first after it.
    let step = 5100;
    for k in 0..10_000u64 {
        let due = k <= step && (k <= 100 && k % 50 == 0 || k % 500 == 100);
        let late_ms = if due || k == step + 1 { 0 } else { 5 };
        let set_on_ms = if k > step { 2000 } else { 0 };
        r.write(&Block {
            samples: vec![0.1; 160],
            at: t0 + Duration::from_millis(20 * (k + 1) + late_ms + set_on_ms),
        })
        .unwrap();
    }
    let clock = fs::read_to_string(r.dir().join("clock.csv")).unwrap();
    let pairs = crate::clock::parse_log(&clock, 8000, 2).unwrap();
    let step_s = 0.02 * (step + 1) as f64;
    let close = pairs
        .windows(2)
        .any(|w| (w[0].0 - step_s).abs() < 1e-6 && (w[1].0 - w[0].0 - 0.02).abs() < 1e-6);
    assert!(close, "two lines either side of the step: {clock}");
    let fit = crate::clock::ClockFit::for_rates(&pairs).unwrap();
    assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
    let b = fit.breaks[0];
    assert!((b.audio_s - step_s).abs() < 1.0, "{b:?}");
    assert!((b.gap_s - 2.0).abs() < 0.01, "{b:?}");
    assert!(fit.ppm.abs() < 20.0, "{} ppm", fit.ppm);
    std::fs::remove_dir_all(&base).ok();
}

/// Sound that came late gives the clock log no line until the break after
/// it (#3899), or a pause ends it; a crash's cut logs on as before.
#[test]
fn sound_that_came_late_writes_no_clock_line() {
    use crate::breaks::Live;
    let base = std::env::temp_dir().join(format!("tg-late-{}", std::process::id()));
    let info = SessionInfo {
        watch: String::new(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28800),
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let mut r = Recorder::start(&base, info).unwrap();
    let t0 = SystemTime::now();
    let mut blocks = 0;
    // `n` blocks of 0.1 s, and how many lines the log holds after them.
    let mut hear = |r: &mut Recorder, n: u64| {
        for _ in 0..n {
            blocks += 1;
            let at = t0 + Duration::from_millis(100 * blocks);
            let samples = vec![0.1; 800];
            r.write(&Block { samples, at }).unwrap();
        }
        fs::read_to_string(r.dir().join("clock.csv"))
            .unwrap()
            .lines()
            .count()
    };
    let start = hear(&mut r, 1);
    r.lost_at(&Live::Cut);
    assert_eq!(hear(&mut r, 1), start + 1, "after a crash");
    r.lost_at(&Live::Late);
    assert_eq!(hear(&mut r, 150), start + 1, "late sound");
    for told in [Live::Dropped(0.5), Live::Glitch, Live::Cut] {
        r.lost_at(&told);
        assert_eq!(hear(&mut r, 1), start + 1, "late sound after {told:?}");
    }
    r.lost_at(&Live::Break(34.0));
    assert_eq!(hear(&mut r, 1), start + 2, "after its break");
    r.lost_at(&Live::Late);
    hear(&mut r, 20);
    r.pause().unwrap();
    assert_eq!(hear(&mut r, 1), start + 3, "after a pause");
    let gaps: Vec<f64> = r.breaks.iter().map(|b| b.gap_s).collect();
    assert_eq!(gaps[..6], [0.0, 0.0, 0.5, 0.0, 0.0, 34.0]);
    drop(r);
    fs::remove_dir_all(base).unwrap();
}

/// Sound lost right at a pause, with no block between and in either order,
/// is one break of both, and a take paused before any sound begins at its
/// first frame: the time of day after them is never early (#3831).
#[test]
fn a_loss_beside_a_pause_keeps_the_pause() {
    let base = std::env::temp_dir().join(format!("tg-loss-pause-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let t0 = UNIX_EPOCH + Duration::from_secs(1_790_000_000);
    let block = |k: u64| Block {
        samples: vec![0.1; 8000],
        at: t0 + Duration::from_secs(k),
    };
    let start = |name: &str| {
        let info = SessionInfo {
            watch: String::new(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: Some(28800),
            device: "test".into(),
            sample_rate: 8000,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        Recorder::start(&base.join(name), info).unwrap()
    };
    // 60 s paused, and 5 s lost by the first block after.
    for (name, loss_first) in [("pause-loss", false), ("loss-pause", true)] {
        let mut r = start(name);
        r.write(&block(1)).unwrap();
        if loss_first {
            r.sound_lost(5.0);
        }
        r.pause().unwrap();
        r.resume("USB mic");
        if !loss_first {
            r.sound_lost(5.0);
        }
        r.write(&block(67)).unwrap();
        let gaps: Vec<_> = r.breaks().iter().map(|b| b.gap_s).collect();
        assert_eq!(gaps, [65.0], "{name}");
    }
    let mut r = start("before");
    r.pause().unwrap();
    r.resume("USB mic");
    r.write(&block(61)).unwrap();
    assert_eq!(r.breaks().len(), 0);
    assert_eq!(r.started_utc(), utc(t0 + Duration::from_secs(60)));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn pauses_and_saves_a_copy_while_recording() {
    let base = std::env::temp_dir().join(format!("tg-copy-{}", std::process::id()));
    let info = SessionInfo {
        watch: String::new(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28800),
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let mut r = Recorder::start(&base.join("tmp"), info).unwrap();
    let t0 = SystemTime::now();
    let block = |k: u64| Block {
        samples: vec![0.1; 8000],
        at: t0 + Duration::from_secs(k),
    };
    for k in 0..3 {
        r.write(&block(k)).unwrap();
    }
    r.pause().unwrap();
    // A minute later, listening again on another input.
    r.resume("USB mic");
    for k in 63..65 {
        r.write(&block(k)).unwrap();
    }
    settle(&mut r);
    let copy = r.save_copy(&base.join("saved"), "", None).unwrap();
    // Saved again: the file closed by the pause is not copied again
    // (a mark put in the saved copy stays), the open one is.
    let first = copy.join("audio-001.flac");
    let mut bytes = fs::read(&first).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&first, &bytes).unwrap();
    r.write(&block(65)).unwrap();
    assert_eq!(r.save_copy(&base.join("saved"), "", None).unwrap(), copy);
    assert_eq!(fs::read(&first).unwrap(), bytes);
    bytes[last] ^= 1;
    fs::write(&first, &bytes).unwrap();
    let load = |f: &str| crate::audio::load(&copy.join(f)).unwrap().samples.len();
    assert_eq!(load("audio-002.wav"), 3 * 8000);
    // The sound after the pause is in a file of its own.
    assert_eq!(
        (load("audio-001.flac"), load("audio-002.wav")),
        (3 * 8000, 3 * 8000)
    );
    let clock = fs::read_to_string(copy.join("clock.csv")).unwrap();
    let pairs = crate::clock::parse_log(&clock, 8000, 2).unwrap();
    // A line a second over the first 3 s (the last of them the last
    // block before the pause), the first block after it, and the last
    // block at each save; frames running on, no line made up across
    // the gap.
    let frames: Vec<u64> = clock
        .lines()
        .filter_map(|l| l.split(',').nth(1)?.parse().ok())
        .collect();
    assert_eq!(
        frames,
        [8000, 2 * 8000, 3 * 8000, 4 * 8000, 5 * 8000, 6 * 8000],
        "{clock}"
    );
    assert_eq!(pairs.len(), 6, "{clock}");
    let session = fs::read_to_string(copy.join("session.json")).unwrap();
    assert!(session.contains("paused"));
    let v: serde_json::Value = serde_json::from_str(&session).unwrap();
    let b = &v["breaks"][0];
    assert_eq!(b["frame"], 3 * 8000);
    assert_eq!(b["audio_s"], 3.0);
    assert_eq!(b["segment"], "audio-002.wav");
    assert_eq!(b["device"], "USB mic");
    // Last frame before at 2 s, first after at 63 - 1 = 62 s.
    assert!((b["gap_s"].as_f64().unwrap() - 60.0).abs() < 1e-6, "{b}");
    assert_eq!(b["utc"], utc(t0 + Duration::from_secs(62)));
    assert_eq!(v["breaks"].as_array().unwrap().len(), 1);
    // Recording carried on in the original folder, in the new file
    // (the block written before the second save).
    // A pause with no resume named still breaks, on the take's input.
    r.pause().unwrap();
    r.write(&block(90)).unwrap();
    assert_eq!(r.breaks().len(), 2);
    assert_eq!(r.breaks()[1].device, "test");
    assert_eq!(r.breaks()[1].segment, "audio-003.wav");
    let dir = r.finish(None).unwrap();
    // Each hour a pause closed is kept as FLAC; the last, never
    // paused, stays a WAV.
    let names = ["audio-001.flac", "audio-002.flac", "audio-003.wav"];
    let v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("session.json")).unwrap()).unwrap();
    assert_eq!(v["segments"], serde_json::json!(names));
    assert_eq!(v["breaks"][0]["segment"], "audio-002.flac");
    let total: usize = names
        .iter()
        .map(|f| crate::audio::load(&dir.join(f)).unwrap().samples.len())
        .sum();
    assert_eq!(total, 7 * 8000);
    fs::remove_dir_all(&base).unwrap();
}

/// A copy kept as its analysis alone holds every file of the recording
/// but its sound and the note of where it streams to (#4132), session.json
/// as a copy has it, and the required files, which take the place of a file of the same name; it is named as the
/// copy is, ending `_analysis`.
#[test]
fn an_analysis_copy_holds_all_but_the_sound() {
    let (mut r, base) = save_fixture("analysis-copy");
    fs::write(r.dir().join("notes.txt"), b"kept").unwrap();
    fs::write(r.dir().join("Report.txt"), b"old").unwrap();
    fs::write(r.dir().join(STREAMED_TO), b"/home/me/takes/one").unwrap();
    let (name, files) = r
        .analysis_copy_files("ETA 2824-2", None, &[("report.txt", b"new")])
        .unwrap();
    let name = name.to_string_lossy().into_owned();
    assert!(name.ends_with("_ETA_2824-2_analysis"), "{name}");
    assert!(name.contains("Save_test"), "{name}");
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [take::RECORD, take::CLOCK_LOG, "notes.txt", "report.txt"]
    );
    assert_eq!(files[2].1, b"kept");
    assert_eq!(files[3].1, b"new");
    let session: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
    assert_eq!(session["watch"], "Save test");
    drop(r);
    fs::remove_dir_all(&base).unwrap();
}

/// A plain companion name is saved beside the recording, and one the
/// live folder already holds is refused.
#[test]
fn a_plain_companion_file_is_saved_with_the_copy() {
    let (mut r, base) = save_fixture("companion");
    let copy = r
        .save_copy_with_files(&base.join("saved"), "", None, &[("session.toml", b"one")])
        .unwrap();
    assert_eq!(fs::read(copy.join("session.toml")).unwrap(), b"one");
    fs::write(r.dir().join("extra.txt"), b"live").unwrap();
    assert!(r
        .save_copy_with_files(&base.join("saved"), "", None, &[("extra.txt", b"x")])
        .is_err());
    drop(r);
    fs::remove_dir_all(&base).unwrap();
}

/// The audio file still being written when a save begins is copied
/// with its header as it was then, so the copy's header gives the
/// length of the sound it holds, not the length the live file has
/// grown to by the time the copy is written.
#[test]
fn a_copy_keeps_the_open_files_header_from_when_the_save_began() {
    let (mut r, base) = save_fixture("open-header");
    append_second(&mut r, 2);
    let pending = r.begin_save(&base.join("saved"), "", None, &[]).unwrap();
    for second in 3..=5 {
        append_second(&mut r, second);
    }
    r.flush().unwrap();
    let copy = pending.write().unwrap();
    let wav = hound::WavReader::open(copy.dir.join("audio-001.wav")).unwrap();
    assert_eq!(wav.duration(), 2 * 8000);
    drop(r);
    fs::remove_dir_all(&base).unwrap();
}

/// A save copies the other files the live folder holds beside the
/// sound and the clock log, and passes over a folder in it.
#[test]
fn a_save_copies_the_folders_other_files_and_passes_over_folders() {
    let (mut r, base) = save_fixture("other-files");
    fs::write(r.dir().join("notes.txt"), b"kept").unwrap();
    fs::create_dir_all(r.dir().join("photos")).unwrap();
    let copy = r.save_copy(&base.join("saved"), "", None).unwrap();
    assert_eq!(fs::read(copy.join("notes.txt")).unwrap(), b"kept");
    assert!(!copy.join("photos").exists());
    drop(r);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_closed_hour_is_kept_as_flac_and_named_so() {
    let (mut r, base) = save_fixture("kept-as-flac");
    append_second(&mut r, 2);
    r.pause().unwrap();
    let wav = crate::audio::load(&r.dir().join("audio-001.wav")).unwrap();
    r.resume("test");
    append_second(&mut r, 62);
    settle(&mut r);
    let dir = r.dir().to_path_buf();
    // The hour closed by the pause is its FLAC alone, the same samples.
    assert!(!dir.join("audio-001.wav").exists());
    assert!(!dir.join("audio-001.flac.part").exists());
    let flac = crate::audio::load(&dir.join("audio-001.flac")).unwrap();
    assert_eq!(flac.samples, wav.samples);
    assert_eq!(flac.samples.len(), 2 * 8000);
    let session = || -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join("session.json")).unwrap()).unwrap()
    };
    assert_eq!(
        session()["segments"],
        serde_json::json!(["audio-001.flac", "audio-002.wav"])
    );
    assert_eq!(session()["breaks"][0]["segment"], "audio-002.wav");
    // The folder reads as the take it is, its break where it was.
    let files = crate::recording_order::recordings_in(&dir, &[]).unwrap();
    let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap()).collect();
    assert_eq!(names, ["audio-001.flac", "audio-002.wav"]);
    let refs: Vec<&Path> = files.iter().map(|f| f.as_path()).collect();
    let found = crate::breaks::of_files(&refs, None, 8000);
    assert_eq!(found.unlisted, None);
    drop(r);
    fs::remove_dir_all(&base).unwrap();
}

#[cfg(unix)]
#[test]
fn a_save_holds_a_closed_wav_as_flac_and_leaves_no_wav_twin() {
    use std::os::unix::fs::MetadataExt;
    let (mut r, base) = save_fixture("save-as-flac");
    // Hours not yet kept as FLAC when the save begins.
    r.keep_flac = false;
    let parent = base.join("saved");
    let dest = r.save_copy(&parent, "", None).unwrap();
    assert!(dest.join("audio-001.wav").exists());
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 62);
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 64);
    assert_eq!(r.save_copy(&parent, "", None).unwrap(), dest);
    let scratch = r.dir().to_path_buf();
    let live = |n: &str| crate::audio::load(&scratch.join(n)).unwrap().samples;
    let saved = |n: &str| crate::audio::load(&dest.join(n)).unwrap().samples;
    // Each closed WAV is held as FLAC of the same samples, the WAV the
    // copy held before gone; the open one is a WAV.
    for n in ["audio-001", "audio-002"] {
        assert_eq!(saved(&format!("{n}.flac")), live(&format!("{n}.wav")));
        assert!(!dest.join(format!("{n}.wav")).exists());
    }
    assert_eq!(saved("audio-003.wav"), live("audio-003.wav"));
    let v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dest.join("session.json")).unwrap()).unwrap();
    assert_eq!(
        v["segments"],
        serde_json::json!(["audio-001.flac", "audio-002.flac", "audio-003.wav"])
    );
    assert_eq!(v["breaks"][0]["segment"], "audio-002.flac");
    assert_eq!(v["breaks"][1]["segment"], "audio-003.wav");
    // Saved again, a FLAC that holds its WAV's samples is left alone.
    let ino = fs::metadata(dest.join("audio-001.flac")).unwrap().ino();
    append_second(&mut r, 65);
    r.save_copy(&parent, "", None).unwrap();
    assert_eq!(
        fs::metadata(dest.join("audio-001.flac")).unwrap().ino(),
        ino
    );
    // One that does not is written again.
    fs::write(dest.join("audio-002.flac"), b"not the sound").unwrap();
    r.save_copy(&parent, "", None).unwrap();
    assert_eq!(saved("audio-002.flac"), live("audio-002.wav"));
    drop(r);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_save_while_an_hour_is_being_kept_as_flac_holds_it_whole() {
    let (mut r, base) = save_fixture("save-mid-swap");
    for second in 2..=30 {
        append_second(&mut r, second);
    }
    r.pause().unwrap();
    let wav = crate::audio::load(&r.dir().join("audio-001.wav")).unwrap();
    assert_eq!(wav.samples.len(), 30 * 8000);
    r.resume("test");
    append_second(&mut r, 90);
    // Begun at once, the save may find the hour a WAV, its FLAC, or
    // both; either way the copy holds its FLAC, whole.
    let pending = r.begin_save(&base.join("saved"), "", None, &[]).unwrap();
    settle(&mut r);
    let copy = pending.write().unwrap();
    let flac = crate::audio::load(&copy.dir.join("audio-001.flac")).unwrap();
    assert_eq!(flac.samples, wav.samples);
    assert!(!copy.dir.join("audio-001.wav").exists());
    let names: Vec<_> = fs::read_dir(&copy.dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("audio-"))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(names, ["audio-001.flac", "audio-002.wav"]);
    drop(r);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn an_hour_that_cannot_be_kept_as_flac_stays_a_whole_wav() {
    let (mut r, base) = save_fixture("flac-fails");
    append_second(&mut r, 2);
    let dir = r.dir().to_path_buf();
    // A folder where the FLAC is written first: the conversion fails.
    fs::create_dir(dir.join("audio-001.flac.part")).unwrap();
    r.pause().unwrap();
    let wav = crate::audio::load(&dir.join("audio-001.wav")).unwrap();
    assert_eq!(wav.samples.len(), 2 * 8000);
    r.resume("test");
    append_second(&mut r, 62);
    settle(&mut r);
    let whole = || {
        assert_eq!(
            crate::audio::load(&dir.join("audio-001.wav"))
                .unwrap()
                .samples,
            wav.samples
        );
        assert!(!dir.join("audio-001.flac").exists());
    };
    whole();
    let session = || -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join("session.json")).unwrap()).unwrap()
    };
    // Nothing was renamed, so session.json still names the WAV, with
    // the hour since, as each clock line writes it (#2412).
    assert_eq!(
        session()["segments"],
        serde_json::json!(["audio-001.wav", "audio-002.wav"])
    );
    assert_eq!(r.segments, ["audio-001.wav", "audio-002.wav"]);
    assert_eq!(r.breaks()[0].segment, "audio-002.wav");
    // A save still holds the hour, as FLAC of the same samples, and
    // leaves the recording's WAV as it was.
    let copy = r.save_copy(&base.join("saved"), "", None).unwrap();
    let saved = crate::audio::load(&copy.join("audio-001.flac")).unwrap();
    assert_eq!(saved.samples, wav.samples);
    whole();
    // Finished, the recording still names and holds the WAV.
    let done = r.finish(None).unwrap();
    assert_eq!(done, dir);
    whole();
    assert_eq!(
        session()["segments"],
        serde_json::json!(["audio-001.wav", "audio-002.wav"])
    );
    assert_eq!(session()["breaks"][0]["segment"], "audio-002.wav");
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_save_while_paused_holds_every_hour_as_flac() {
    let (mut r, base) = save_fixture("paused-save");
    append_second(&mut r, 2);
    r.pause().unwrap();
    // Paused, no hour is being written: the save holds them all as
    // FLAC, whether or not the last has been converted yet.
    let copy = r.save_copy(&base.join("saved"), "", None).unwrap();
    let names: Vec<_> = fs::read_dir(&copy)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("audio-"))
        .collect();
    assert_eq!(names, ["audio-001.flac"]);
    let saved = crate::audio::load(&copy.join("audio-001.flac")).unwrap();
    assert_eq!(saved.samples.len(), 2 * 8000);
    let v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(copy.join("session.json")).unwrap()).unwrap();
    assert_eq!(v["segments"], serde_json::json!(["audio-001.flac"]));
    // Listening again starts the next hour, as after any pause.
    r.resume("test");
    append_second(&mut r, 30);
    assert_eq!(r.segments.len(), 2);
    assert_eq!(r.breaks().len(), 1);
    // Paused before finishing, the last hour is kept as FLAC too.
    r.pause().unwrap();
    let dir = r.finish(None).unwrap();
    assert!(!dir.join("audio-002.wav").exists());
    assert_eq!(
        crate::audio::load(&dir.join("audio-002.flac"))
            .unwrap()
            .samples
            .len(),
        8000
    );
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_take_finished_as_flac_holds_every_hour_as_flac() {
    let (mut r, base) = save_fixture("finish-as-flac");
    append_second(&mut r, 2);
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 30);
    append_second(&mut r, 31);
    let dir = r.finish_as_flac(None).unwrap();
    let v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("session.json")).unwrap()).unwrap();
    assert_eq!(
        v["segments"],
        serde_json::json!(["audio-001.flac", "audio-002.flac"])
    );
    assert_eq!(v["breaks"][0]["segment"], "audio-002.flac");
    assert!(v["ended_utc"].is_string());
    let sounds: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("audio-"))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(sounds, ["audio-001.flac", "audio-002.flac"]);
    let len = |n: &str| crate::audio::load(&dir.join(n)).unwrap().samples.len();
    assert_eq!(
        (len("audio-001.flac"), len("audio-002.flac")),
        (2 * 8000, 2 * 8000)
    );
    assert!(!lock_path(&dir).exists());
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_saved_take_holding_wavs_is_kept_as_flac_and_named_so() {
    let (mut r, base) = save_fixture("saved-wavs");
    // Saved as takes were before hours were kept as FLAC.
    r.keep_flac = false;
    append_second(&mut r, 2);
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 30);
    let dir = r.finish(None).unwrap();
    let session = || fs::read_to_string(dir.join("session.json")).unwrap();
    let before = session();
    let samples = |n: &str| crate::audio::load(&dir.join(n)).unwrap().samples;
    let heard = [samples("audio-001.wav"), samples("audio-002.wav")];
    // A session folder holding it, as `timegrapher record` makes.
    let outer = base.join("live");
    assert_eq!(holding_wav(&outer), std::slice::from_ref(&dir));
    assert_eq!(holding_wav(&dir), std::slice::from_ref(&dir));
    assert_eq!(keep_saved_as_flac(&dir).unwrap(), 2);
    assert_eq!(samples("audio-001.flac"), heard[0]);
    assert_eq!(samples("audio-002.flac"), heard[1]);
    assert!(!dir.join("audio-001.wav").exists() && !dir.join("audio-002.wav").exists());
    // session.json is as it was but for the names.
    assert_eq!(
        session(),
        before
            .replace("\"audio-001.wav\"", "\"audio-001.flac\"")
            .replace("\"audio-002.wav\"", "\"audio-002.flac\"")
    );
    let v: serde_json::Value = serde_json::from_str(&session()).unwrap();
    assert_eq!(v["breaks"][0]["segment"], "audio-002.flac");
    // Nothing is left to do, and it reads as the take it was.
    assert!(holding_wav(&outer).is_empty());
    assert_eq!(keep_saved_as_flac(&dir).unwrap(), 0);
    let files = crate::recording_order::recordings_in(&dir, &[]).unwrap();
    let refs: Vec<&Path> = files.iter().map(|f| f.as_path()).collect();
    assert_eq!(crate::breaks::of_files(&refs, None, 8000).unlisted, None);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_saved_hour_kept_as_a_bloated_flac_is_written_again_in_its_place() {
    let (mut r, base) = save_fixture("saved-bloated");
    append_second(&mut r, 2);
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 30);
    let dir = r.finish_as_flac(None).unwrap();
    assert!(holding_wav(&dir).is_empty());
    // Its second hour as flacenc wrote some before each block was
    // checked: far bigger than its samples.
    let hour = dir.join("audio-002.flac");
    let samples = crate::flac::write_bloated(&hour);
    let session = || fs::read_to_string(dir.join("session.json")).unwrap();
    let before = session();
    let big = fs::metadata(&hour).unwrap().len();
    assert_eq!(holding_wav(&dir), std::slice::from_ref(&dir));
    assert_eq!(keep_saved_as_flac(&dir).unwrap(), 1);
    assert!(fs::metadata(&hour).unwrap().len() < big / 2);
    assert_eq!(
        crate::audio::load(&hour).unwrap().samples.len(),
        samples.len()
    );
    // The same file, name and session.json; nothing left to do.
    assert_eq!(session(), before);
    assert!(holding_wav(&dir).is_empty());
    assert_eq!(keep_saved_as_flac(&dir).unwrap(), 0);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_take_opened_while_its_hours_are_kept_stops_at_the_next_hour() {
    let (mut r, base) = save_fixture("saved-wavs-stopped");
    r.keep_flac = false;
    append_second(&mut r, 2);
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 30);
    let dir = r.finish(None).unwrap();
    // Opened after the first hour is kept.
    let asked = std::cell::Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };
    assert_eq!(keep_saved_as_flac_unless(&dir, &stop).unwrap(), 1);
    assert!(dir.join("audio-001.flac").exists() && dir.join("audio-002.wav").exists());
    // Half kept, its files are still the take's segments, in order,
    // and the rest is left for another time.
    let files = crate::recording_order::recordings_in(&dir, &[]).unwrap();
    let refs: Vec<&Path> = files.iter().map(|f| f.as_path()).collect();
    assert!(crate::breaks::are_take_segments(&refs));
    assert!(!crate::breaks::are_take_segments(&refs[1..]));
    assert_eq!(holding_wav(&dir), std::slice::from_ref(&dir));
    assert_eq!(keep_saved_as_flac(&dir).unwrap(), 1);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_saved_hour_that_cannot_be_kept_as_flac_stays_a_wav_and_is_said() {
    let (mut r, base) = save_fixture("saved-wav-fails");
    r.keep_flac = false;
    append_second(&mut r, 2);
    let dir = r.finish(None).unwrap();
    let before = fs::read(dir.join("session.json")).unwrap();
    let wav = fs::read(dir.join("audio-001.wav")).unwrap();
    fs::create_dir(dir.join("audio-001.flac.part")).unwrap();
    let e = keep_saved_as_flac(&dir).unwrap_err();
    assert!(e.contains("audio-001.wav"), "{e}");
    assert_eq!(fs::read(dir.join("audio-001.wav")).unwrap(), wav);
    assert!(!dir.join("audio-001.flac").exists());
    assert_eq!(fs::read(dir.join("session.json")).unwrap(), before);
    assert_eq!(holding_wav(&dir), std::slice::from_ref(&dir));
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_take_being_recorded_is_never_converted_from_under_its_recorder() {
    let (mut r, base) = save_fixture("saved-live");
    r.keep_flac = false;
    append_second(&mut r, 2);
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 30);
    r.note("turned to DD").unwrap();
    r.flush().unwrap();
    let dir = r.dir().to_path_buf();
    // Its session.json lists both hours as WAVs: one closed, one open.
    let v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("session.json")).unwrap()).unwrap();
    assert_eq!(
        v["segments"],
        serde_json::json!(["audio-001.wav", "audio-002.wav"])
    );
    let before = saved_bytes(&dir);
    assert!(holding_wav(&base.join("live")).is_empty());
    assert!(holding_wav(&dir).is_empty());
    assert_eq!(keep_saved_as_flac(&dir).unwrap(), 0);
    assert_eq!(saved_bytes(&dir), before);
    // The recording carries on into its open hour.
    append_second(&mut r, 31);
    let done = r.finish(None).unwrap();
    assert_eq!(
        crate::audio::load(&done.join("audio-002.wav"))
            .unwrap()
            .samples
            .len(),
        2 * 8000
    );
    // Finished, it is a saved take like any other.
    assert_eq!(holding_wav(&done), std::slice::from_ref(&done));
    assert_eq!(keep_saved_as_flac(&done).unwrap(), 2);
    fs::remove_dir_all(&base).unwrap();
}

/// The USB port a take's input is in is in its `session.json`, from the
/// start to the end, and is read back with the input (#4164).
#[test]
fn a_take_names_its_inputs_usb_port() {
    let (mut r, base) = save_fixture("usb-port");
    let session = |dir: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join(take::RECORD)).unwrap()).unwrap()
    };
    assert!(session(r.dir()).get("device_port").is_none());
    let port = "alsa:usb:1-2.3,DEV=0";
    r.on_usb_port(Some(port.into())).unwrap();
    assert_eq!(session(r.dir())["device_port"], port);
    r.pause().unwrap();
    let done = r.finish(None).unwrap();
    assert_eq!(session(&done)["device_port"], port);
    let (read, _) = crate::clockstore::recorded_device(&done.join("audio-001.wav")).unwrap();
    assert_eq!(read.port.as_deref(), Some(port));
    let _ = fs::remove_dir_all(&base);
}

/// A take names its input's endpoint id beside its name, so it is told
/// from another input of the same name when its clock correction is
/// looked up; a take with none (a file) leaves the key out (#2406).
#[test]
fn a_take_names_its_inputs_endpoint_beside_its_name() {
    let parent = std::env::temp_dir().join(format!("tg-rec-endpoint-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parent);
    let info = || SessionInfo {
        watch: "Endpoint".into(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: None,
        device: "USB Audio".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let session = |dir: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join(take::RECORD)).unwrap()).unwrap()
    };
    let mut r = Recorder::start(&parent, info()).unwrap();
    assert!(session(r.dir()).get("device_id").is_none());
    r.on_endpoint(Some("alsa:hw:CARD=Device_1,DEV=0".into()), true)
        .unwrap();
    let done = r.finish(None).unwrap();
    assert_eq!(
        session(&done)["device_id"],
        serde_json::json!("alsa:hw:CARD=Device_1,DEV=0")
    );
    assert_eq!(session(&done)["device_twin"], serde_json::json!(true));
    let (read, twin) = crate::clockstore::recorded_device(&done.join("audio-001.wav")).unwrap();
    assert_eq!(read.id.as_deref(), Some("alsa:hw:CARD=Device_1,DEV=0"));
    assert_eq!(read.name, "USB Audio");
    assert!(twin);
    let mut r = Recorder::start(&parent.join("file"), info()).unwrap();
    r.on_endpoint(None, false).unwrap();
    assert!(session(r.dir()).get("device_id").is_none());
    assert!(session(r.dir()).get("device_twin").is_none());
    let _ = fs::remove_dir_all(&parent);
}

/// Save Again into a take a note was written on since keeps the note,
/// though the session file the Bench saves has none (#2222).
#[test]
fn save_again_keeps_a_note_written_on_the_take() {
    let (mut r, base) = save_fixture("note");
    let parent = base.join("saved");
    let manifest: &[(&str, &[u8])] = &[(
        "session.toml",
        b"watch = \"Save test\"\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )];
    let dest = r.save_copy_with_files(&parent, "", None, manifest).unwrap();
    crate::take_note::set_take_notes(&dest, "Balance complete replaced").unwrap();
    append_second(&mut r, 2);
    let again = r.save_copy_with_files(&parent, "", None, manifest).unwrap();
    assert_eq!(again, dest);
    let text = fs::read_to_string(dest.join("session.toml")).unwrap();
    let m: crate::session::Manifest = toml::from_str(&text).unwrap();
    assert_eq!(
        m.notes.as_deref(),
        Some("Balance complete replaced"),
        "{text}"
    );
    assert_eq!(m.watch.as_deref(), Some("Save test"));
    // One that can't be read, and may hold a note, is left as it is: the
    // save is refused, naming it (#4004).
    let damaged = "notes = \"Balance complete replaced\"\nbph = [\n";
    fs::write(dest.join("session.toml"), damaged).unwrap();
    append_second(&mut r, 3);
    let e = r.save_copy_with_files(&parent, "", None, manifest);
    assert!(e.unwrap_err().to_string().contains("session.toml"));
    let kept = fs::read_to_string(dest.join("session.toml")).unwrap();
    assert_eq!(kept, damaged);
    drop(r);
    let _ = fs::remove_dir_all(&base);
}
