//! A take's session file keeps the stand's note on the stretch it was
//! on when its positions are saved again (#3053).

use super::*;

/// Positions saved over a take whose first entry a motorised stand
/// flagged: the note stays with every stretch that overlaps its sound,
/// whatever position is painted there (Felix 60), and is never copied to
/// the others with the rest of the first entry.
#[test]
fn a_stand_note_stays_on_its_stretch_when_positions_are_saved() {
    let dir = std::env::temp_dir().join(format!("otg-stand-note-paint-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\
         stand_note = \"DU moved\"\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n",
    )
    .unwrap();
    let painted: Entries = vec![
        (None, Some(20.0), "DU".into()),
        (Some(20.0), Some(40.0), "CU".into()),
        (Some(40.0), None, "DD".into()),
    ];
    save_marks_to_take(&take, &[], Some(&painted), &[]).unwrap();
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
    let kept: Vec<(String, Option<String>)> = (m.recordings.iter())
        .map(|e| (e.position.clone().unwrap(), e.stand_note.clone()))
        .collect();
    assert_eq!(
        kept,
        [
            ("DU".into(), Some("DU moved".into())),
            ("CU".into(), Some("DU moved".into())),
            ("DD".into(), None),
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// One flagged reading painted over in several stretches sits on each
/// of them, but every reader shows its note once (Vernon 310); a stretch
/// painted over two flagged readings keeps both notes, one to a line, and
/// each reads back on its own.
#[test]
fn a_painted_flagged_reading_shows_its_note_once() {
    let dir = std::env::temp_dir().join(format!("otg-stand-note-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    let saved = |manifest: &str, painted: Entries| -> Manifest {
        std::fs::write(dir.join(MANIFEST), manifest).unwrap();
        save_marks_to_take(&take, &[], Some(&painted), &[]).unwrap();
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap()
    };
    let m = saved(
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\
         stand_note = \"DU moved\"\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n",
        vec![
            (None, Some(10.0), "DU".into()),
            (Some(10.0), Some(20.0), "CU".into()),
            (Some(20.0), Some(40.0), "DU".into()),
            (Some(40.0), None, "DD".into()),
        ],
    );
    let on: Vec<Option<&str>> = (m.recordings.iter())
        .map(|e| e.stand_note.as_deref())
        .collect();
    assert_eq!(
        on,
        [Some("DU moved"), Some("DU moved"), Some("DU moved"), None]
    );
    assert_eq!(m.stand_notes(), ["DU moved"]);
    // Opened again, This Take has it once.
    let mut app = crate::app::tests::synthetic(5.0, 0.0);
    app.apply_manifest(&m, &m.recordings, None);
    assert_eq!(app.bench.take.stand_notes, ["DU moved"]);
    // One stretch over two flagged readings: both notes, each once.
    let m = saved(
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\
         stand_note = \"DU moved\"\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n\
         stand_note = \"DD moved\"\n",
        vec![(None, None, "CU".into())],
    );
    assert_eq!(
        m.recordings[0].stand_note.as_deref(),
        Some("DU moved\nDD moved")
    );
    assert_eq!(m.stand_notes(), ["DU moved", "DD moved"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A flagged reading's stretch that starts inside the take and runs to
/// its end notes only the stretches it overlaps: DU before it keeps none
/// (Vernon 310, M3).
#[test]
fn a_stand_note_starting_late_stays_off_the_stretch_before_it() {
    let dir = std::env::temp_dir().join(format!("otg-stand-note-late-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n\
         stand_note = \"DD moved\"\n",
    )
    .unwrap();
    let painted: Entries = vec![
        (None, Some(10.0), "DU".into()),
        (Some(10.0), None, "DD".into()),
    ];
    save_marks_to_take(&take, &[], Some(&painted), &[]).unwrap();
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
    let on: Vec<Option<&str>> = (m.recordings.iter())
        .map(|e| e.stand_note.as_deref())
        .collect();
    assert_eq!(on, [None, Some("DD moved")]);
    let _ = std::fs::remove_dir_all(&dir);
}
