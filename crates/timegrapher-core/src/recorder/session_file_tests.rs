//! A take's own files kept safe while it records: `session.json`
//! written whole (#1639), and Save Again never writing through a link
//! (#1640).

use super::*;

/// A note whose `session.json` can't be put in place returns the error,
/// leaves no half file beside it, and is kept in memory: the next write
/// that can, writes it.
#[test]
fn a_session_write_that_fails_leaves_no_half_file_and_keeps_the_note() {
    let parent = std::env::temp_dir().join(format!("tg-rec-session-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parent);
    let info = SessionInfo {
        watch: "Depth".into(),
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
    let record = r.dir().join(take::RECORD);
    r.note("position DU").unwrap();
    let before = fs::read(&record).unwrap();
    assert!(!before.is_empty());
    // A folder in session.json's place: the move into place fails.
    fs::remove_file(&record).unwrap();
    fs::create_dir_all(record.join("held")).unwrap();
    assert!(r.note("position CL").is_err());
    assert!(record.join("held").is_dir(), "what was there stays");
    let names = |d: &Path| -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        v.sort();
        v
    };
    assert!(names(r.dir()).is_empty(), "{:?}", names(r.dir()));
    // Once it can be written, both notes are in it.
    fs::remove_dir_all(&record).unwrap();
    r.note("position CR").unwrap();
    let text = fs::read_to_string(&record).unwrap();
    for n in ["position DU", "position CL", "position CR"] {
        assert!(text.contains(n), "{n} in {text}");
    }
    drop(r);
    let _ = fs::remove_dir_all(&parent);
}

/// Save Again grows the copy's hour in place, but not through a link put
/// in its place: the save is refused and the WAV the link points at is
/// left as it was, where it had grown by the new sound (#1640).
#[cfg(unix)]
#[test]
fn save_again_writes_through_no_link_in_the_copy() {
    let (mut r, base) = super::tests::save_fixture("link");
    let save = |r: &mut Recorder| -> io::Result<PathBuf> {
        let copy = r.begin_stream_save(&base, "", None, &[])?.write()?;
        r.note_saved(&copy);
        Ok(copy.dir)
    };
    super::tests::append_second(&mut r, 2);
    let copy = save(&mut r).unwrap();
    let wav = copy.join("audio-001.wav");
    let other = base.join("other.wav");
    fs::copy(&wav, &other).unwrap();
    let before = fs::read(&other).unwrap();
    fs::remove_file(&wav).unwrap();
    std::os::unix::fs::symlink(&other, &wav).unwrap();
    super::tests::append_second(&mut r, 3);
    assert!(save(&mut r).is_err());
    assert_eq!(
        fs::read(&other).unwrap(),
        before,
        "the other WAV is untouched"
    );
    drop(r);
    let _ = fs::remove_dir_all(&base);
}

/// A copy is named after the start time, the watch and the calibre as
/// they are when it is saved, with no position however the watch
/// moved, and is saved again in the same place.
#[test]
fn a_copy_is_named_after_the_watch_and_calibre() {
    let base = std::env::temp_dir().join(format!("tg-moved-{}", std::process::id()));
    let info = SessionInfo {
        watch: "Test Watch".into(),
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
    let block = Block {
        samples: vec![0.1; 8000],
        at: SystemTime::now(),
    };
    r.write(&block).unwrap();
    r.note("position DD").unwrap();
    let mut info = r.info().clone();
    info.watch = "Sea Dweller".into();
    info.position = "DD".into();
    r.set_info(info).unwrap();
    let first = r
        .save_copy(&base.join("saved"), "ETA 2824-2", None)
        .unwrap();
    let name = first.file_name().unwrap().to_str().unwrap().to_string();
    assert!(name.ends_with("_Sea_Dweller_ETA_2824-2"), "{name}");
    assert_eq!(name.len(), "2026-10-08T21-04-05".len() + 23, "{name}");
    r.note("position CL").unwrap();
    assert_eq!(
        r.save_copy(&base.join("saved"), "Other", None).unwrap(),
        first
    );
    std::fs::remove_dir_all(&base).ok();
}

/// A take given a watch once it had begun: its copies, with its sound or
/// as its analysis alone, say what it was recorded with before, whatever
/// watch it is given next, and mark a beat rate, or Auto, set since; the
/// recording's own file says what is set now (#4344).
#[test]
fn a_copy_says_what_the_take_was_recorded_with_before_it_was_given_a_watch() {
    let parent = std::env::temp_dir().join(format!("otg-rec-before-watch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parent);
    let info = |watch: &str, lift_deg, bph, calibre: &str| SessionInfo {
        watch: watch.into(),
        position: "DU".into(),
        lift_deg,
        bph,
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: calibre.into(),
        escapement: None,
    };
    let block = || Block {
        samples: vec![0.1; 8000],
        at: SystemTime::now(),
    };
    let says = |bytes: &[u8]| {
        let v: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        let keys = ["watch", "lift_deg", "calibre", "bph", "bph_from_watch"];
        keys.map(|k| v.get(k).cloned().unwrap_or("left out".into()))
    };
    let both = |r: &mut Recorder| {
        let copy = r.save_copy(&parent.join("saved"), "", None).unwrap();
        let sound = says(&fs::read(copy.join(take::RECORD)).unwrap());
        let (_, files) = r.analysis_copy_files("", None, &[]).unwrap();
        let alone = files.iter().find(|(n, _)| n == take::RECORD).unwrap();
        assert_eq!(says(&alone.1), sound);
        sound
    };
    let out = || serde_json::Value::from("left out");
    let null = serde_json::Value::Null;

    // On Auto, with no watch.
    let mut r = Recorder::start(&parent, info("", 52.0, None, "")).unwrap();
    r.write(&block()).unwrap();
    let recorded = ["".into(), 52.0.into(), out(), null.clone(), out()];
    assert_eq!(both(&mut r), recorded);
    let given = info("Pepsi", 55.0, Some(28_800), "Rolex 3235");
    r.set_info(given).unwrap();
    let marked = ["".into(), 52.0.into(), out(), null.clone(), true.into()];
    assert_eq!(both(&mut r), marked);
    let turned = SessionInfo {
        position: "DD".into(),
        ..info("Pepsi", 55.0, Some(28_800), "Rolex 3235")
    };
    r.set_info(turned).unwrap();
    let copy = r.save_copy(&parent.join("saved"), "", None).unwrap();
    let position = crate::recorder::recorded_setup(&copy).unwrap().position;
    assert_eq!(position.as_deref(), Some("DD"), "where it is now");
    let own = says(&fs::read(r.dir().join(take::RECORD)).unwrap());
    let set = ["Pepsi".into(), 55.0.into(), "Rolex 3235".into()];
    assert_eq!((&own[..3], &own[3]), (&set[..], &28_800.into()));
    r.set_info(info("Diver", 44.0, None, "")).unwrap();
    assert_eq!(both(&mut r), recorded, "back on Auto");
    drop(r);

    // Begun on a watch, at a set rate, its lift angle set as it is heard.
    let mut r = Recorder::start(&parent, info("Tank", 52.0, Some(21_600), "")).unwrap();
    r.set_info(info("Tank", 50.0, Some(21_600), "")).unwrap();
    r.write(&block()).unwrap();
    r.set_info(info("Pepsi", 55.0, Some(28_800), "Rolex 3235"))
        .unwrap();
    let begun = ["Tank".into(), 50.0.into(), out(), 21_600.into(), out()];
    assert_eq!(both(&mut r), begun);
    r.set_info(info("Pepsi", 55.0, None, "Rolex 3235")).unwrap();
    let auto = ["Tank".into(), 50.0.into(), out(), null, false.into()];
    assert_eq!(both(&mut r), auto, "Auto picked since");
    drop(r);
    let _ = fs::remove_dir_all(&parent);
}

/// What a take's next save would say it was recorded with is what that save
/// says (#4360): begun on no watch or on one, picked since, and given a watch.
#[test]
fn what_a_copy_would_say_is_what_it_says() {
    let parent = std::env::temp_dir().join(format!("otg-rec-would-say-{}", std::process::id()));
    let _ = fs::remove_dir_all(&parent);
    let info = |watch: &str, lift_deg, bph, calibre: &str| SessionInfo {
        watch: watch.into(),
        position: "DU".into(),
        lift_deg,
        bph,
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: calibre.into(),
        escapement: None,
    };
    for begun in ["", "Tank"] {
        let mut r = Recorder::start(&parent, info(begun, 52.0, None, "")).unwrap();
        r.write(&Block {
            samples: vec![0.1; 8000],
            at: SystemTime::now(),
        })
        .unwrap();
        for set in [
            info(begun, 52.0, None, ""),
            info(begun, 47.0, None, "ETA 2824-2"),
            info("Pepsi", 55.0, Some(28_800), "Rolex 3235"),
        ] {
            let watch = set.watch.clone();
            r.set_info(set).unwrap();
            let would = r.copy_setup();
            let copy = r.save_copy(&parent.join("saved"), "", None).unwrap();
            let says = crate::recorder::recorded_setup(&copy).unwrap();
            assert_eq!(would, says, "{begun}, {watch}");
        }
        assert_eq!(r.copy_setup().lift_deg, Some(47.0), "before Pepsi's");
    }
    let _ = fs::remove_dir_all(&parent);
}

/// A temperature typed in for a take is in its `session.json` and in every
/// copy written since, whatever else is set or saved after it, and gone
/// from both once it is cleared (#739).
#[test]
fn a_typed_temperature_is_in_every_copy_until_it_is_cleared() {
    use crate::temperature::{of_take, set_typed, Temperature};
    let (mut r, base) = tests::save_fixture("temperature");
    let text = |d: &Path| fs::read_to_string(d.join(take::RECORD)).unwrap();
    assert!(!text(r.dir()).contains("temperature"), "none is left out");
    r.set_typed_temperature_c(Some(22.5));
    let watch = tests::takes_of(&base.join("watch"));
    let copy = r.save_copy(&watch, "", None).unwrap();
    assert_eq!(of_take(&copy), Temperature::typed(22.5));
    // Changed on the copy too, then a lift set and saved again.
    r.set_typed_temperature_c(Some(23.0));
    set_typed(&copy, Some(23.0)).unwrap();
    let mut info = r.info.clone();
    info.lift_deg = 53.0;
    r.set_info(info).unwrap();
    assert_eq!(of_take(r.dir()), Temperature::typed(23.0));
    assert_eq!(r.save_copy(&watch, "", None).unwrap(), copy);
    assert_eq!(of_take(&copy), Temperature::typed(23.0));
    r.set_typed_temperature_c(None);
    r.save_copy(&watch, "", None).unwrap();
    assert!(!text(&copy).contains("temperature"), "{}", text(&copy));
    drop(r);
    let _ = fs::remove_dir_all(&base);
}
