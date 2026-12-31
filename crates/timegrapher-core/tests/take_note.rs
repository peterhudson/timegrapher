//! A take's note (#2222): read into `library::Take`, kept through a move,
//! a filing under a watch and Keep Analysis Only's plan, and written
//! without the take's kept reading being worked out again. One test,
//! because it sets `TIMEGRAPHER_CONFIG_DIR` (where readings are kept) for
//! the whole process.

use std::fs;
use std::path::Path;
use timegrapher_core::calibre_store::UserCalibres;
use timegrapher_core::library::{self, Library, Watch};
use timegrapher_core::take_note::Part;
use timegrapher_core::{analysis_take, audio, synth, take, take_note};

/// What a take recorded with no watch says of itself.
const RECORDED: &str = r#"{"watch": "", "started_utc": "2026-12-24T12:00:00.000Z",
    "lift_deg": 52.0, "bph": 28800, "position": "DU"}"#;

fn wav(p: &Path) {
    let cfg = synth::SynthConfig {
        duration_s: 45.0,
        rate_s_per_day: 10.0,
        ..Default::default()
    };
    audio::write_wav(p, &synth::generate(&cfg, |_| 270.0, |_| 0.0)).unwrap();
}

/// The notes of the takes of the watch called `name`, as the library
/// reads them now.
fn notes(lib: &mut Library, name: &str) -> Vec<Option<String>> {
    lib.scan();
    lib.find(name)
        .unwrap()
        .takes
        .iter()
        .map(|t| t.notes.clone())
        .collect()
}

#[test]
fn a_takes_note_is_read_kept_and_leaves_its_reading_kept() {
    let root = std::env::temp_dir().join(format!("tg-take-note-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("config")).unwrap();
    std::env::set_var("TIMEGRAPHER_CONFIG_DIR", root.join("config"));
    let from = root.join("2026-12-02 10.00");
    fs::create_dir_all(&from).unwrap();
    wav(&from.join("audio.wav"));
    fs::write(
        from.join(take::MANIFEST),
        "bph = 28800\nlift = 52\nsettle_s = 0\n\n[[recording]]\nfile = \".\"\n\
         position = \"DU\"\n",
    )
    .unwrap();
    let mut lib = Library::open_or_create(&root.join("Watches")).unwrap();
    let (a, b) = (Watch::new("Pepsi"), Watch::new("Explorer"));
    lib.add(&a).unwrap();
    lib.add(&b).unwrap();
    let (t, _) = lib.add_take(&from, &a.id, true).unwrap();
    // A take written before notes: none.
    assert_eq!(notes(&mut lib, "Pepsi"), [None]);

    // Its reading kept, then a note: the same reading stays kept, not
    // worked out again for an edit that changes nothing it reads.
    let reading = library::reading(&t).unwrap();
    assert!(library::kept_reading(&t).is_some());
    take_note::set_take_notes(&t, "New balance complete.\nRoom 21 °C").unwrap();
    assert_eq!(library::kept_reading(&t), Some(reading.clone()));
    assert_eq!(
        notes(&mut lib, "Pepsi"),
        [Some("New balance complete.\nRoom 21 °C".to_string())]
    );
    // So does a temperature typed in (#739).
    fs::write(t.join(take::RECORD), "{}").unwrap();
    let reading = library::reading(&t).unwrap();
    timegrapher_core::temperature::set_typed(&t, Some(22.5)).unwrap();
    assert_eq!(library::kept_reading(&t), Some(reading));
    // An edit that does change what it reads is still read again.
    timegrapher_core::full_wind::set_take_wind_h(&t, Some(2.0)).unwrap();
    assert_eq!(library::kept_reading(&t), None);
    // A note written then never makes that stale reading current again.
    take_note::set_take_notes(&t, "After Set Wind").unwrap();
    assert_eq!(library::kept_reading(&t), None);
    take_note::set_take_notes(&t, "New balance complete.\nRoom 21 °C").unwrap();

    // Its private note and photos leave its reading kept too, and are never
    // its note in the library (#4832).
    let reading = library::reading(&t).unwrap();
    let photo = root.join("Movement.JPG");
    fs::write(&photo, "photo").unwrap();
    let private = "For me only";
    take_note::set_words(&t, Part::Private, private, false).unwrap();
    for part in Part::BOTH {
        take_note::add_photos(&t, part, std::slice::from_ref(&photo)).unwrap();
    }
    assert_eq!(library::kept_reading(&t), Some(reading));
    assert_eq!(
        notes(&mut lib, "Pepsi"),
        [Some("New balance complete.\nRoom 21 °C".to_string())]
    );

    // Moved to another watch, and filed under it with its settings: the
    // note goes with the take.
    let moved = lib.move_take(&t, &b.id).unwrap();
    library::file_take_under(&moved, None, &b, &UserCalibres::default()).unwrap();
    assert_eq!(
        notes(&mut lib, "Explorer"),
        [Some("New balance complete.\nRoom 21 °C".to_string())]
    );
    assert_eq!(notes(&mut lib, "Pepsi"), Vec::<Option<String>>::new());

    // Keep Analysis Only writes the session file with the note in it.
    let plan = analysis_take::plan_keep(&moved, &UserCalibres::default()).unwrap();
    let (_, kept) = plan
        .companions
        .iter()
        .find(|(n, _)| n == take::MANIFEST)
        .unwrap();
    let m: timegrapher_core::session::Manifest =
        toml::from_str(std::str::from_utf8(kept).unwrap()).unwrap();
    assert_eq!(m.audio, Some(false));
    assert_eq!(
        take_note::take_notes(&m).as_deref(),
        Some("New balance complete.\nRoom 21 °C")
    );

    // And keeps the private note and every photo (#4832).
    let names: Vec<&str> = plan.companions.iter().map(|(n, _)| n.as_str()).collect();
    for kept in [
        "photos/Movement.JPG",
        "private/note.txt",
        "private/photos/Movement.JPG",
    ] {
        assert!(names.contains(&kept), "{kept}: {names:?}");
    }
    assert_eq!(
        take_note::read_words(&moved, Part::Private).unwrap(),
        private
    );

    // Sound found with a note beside it and no session file, as after a
    // crash: its note is read, and filed under a watch it is the take's.
    let found = root.join("found");
    fs::create_dir_all(&found).unwrap();
    fs::write(found.join(take::RECORD), RECORDED).unwrap();
    wav(&found.join("audio.wav"));
    take_note::set_words(&found, Part::Public, "Before the crash", true).unwrap();
    let (found, _) = lib.add_take(&found, &a.id, true).unwrap();
    let crashed = [Some("Before the crash".to_string())];
    assert_eq!(notes(&mut lib, "Pepsi"), crashed);
    library::file_take_under(&found, None, &a, &UserCalibres::default()).unwrap();
    assert_eq!(
        take_note::read_take_notes(&found).as_deref(),
        Some("Before the crash")
    );
    assert_eq!(notes(&mut lib, "Pepsi"), crashed);

    // An empty note removes it.
    take_note::set_take_notes(&moved, " ").unwrap();
    assert_eq!(notes(&mut lib, "Explorer"), [None]);
    drop(lib);
    let _ = fs::remove_dir_all(&root);
}
