use super::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("tg-take-note-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const FILE: &str = "# kept as typed\nwatch = \"Pepsi\"\nbph = 28800\n\n\
                    [[recording]]\nfile = \".\"\nposition = \"DU\"\nwind_h = 3.0\n";

fn manifest(dir: &Path) -> Manifest {
    toml::from_str(&std::fs::read_to_string(dir.join(take::MANIFEST)).unwrap()).unwrap()
}

/// A note is set, changed and removed in the session file's top-level
/// `notes`, the rest of the file and its comment kept as they were.
#[test]
fn a_note_is_set_changed_and_removed_the_rest_kept() {
    let dir = scratch("round");
    let file = dir.join(take::MANIFEST);
    std::fs::write(&file, FILE).unwrap();
    set_take_notes(&dir, "New DD3235 balance complete.\nRoom 21 °C, \"dry\"").unwrap();
    let m = manifest(&dir);
    assert_eq!(
        take_notes(&m).as_deref(),
        Some("New DD3235 balance complete.\nRoom 21 °C, \"dry\"")
    );
    // Top-level, never inside the recording's table.
    assert_eq!(m.recordings.len(), 1);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("# kept as typed\n"), "{text}");
    assert!(
        text.find("notes =").unwrap() < text.find("[[recording]]").unwrap(),
        "{text}"
    );
    assert_eq!(m.watch.as_deref(), Some("Pepsi"));
    assert_eq!(m.bph, Some(28800));
    assert_eq!(m.recordings[0].wind_h, Some(3.0));
    set_take_notes(&dir, "Demagnetised").unwrap();
    assert_eq!(take_notes(&manifest(&dir)).as_deref(), Some("Demagnetised"));
    // Empty, or only spaces and new lines: the key goes.
    for empty in ["", "  \n\t "] {
        set_take_notes(&dir, "something").unwrap();
        set_take_notes(&dir, empty).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("notes"), "{empty:?}: {text}");
        assert_eq!(text, FILE, "{empty:?}: the file is as it was");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A note of only spaces in a file reads as no note.
#[test]
fn a_blank_note_reads_as_none() {
    let mut m = Manifest::default();
    assert_eq!(take_notes(&m), None);
    m.notes = Some(" \n ".into());
    assert_eq!(take_notes(&m), None);
    m.notes = Some(" kept as typed ".into());
    assert_eq!(take_notes(&m).as_deref(), Some(" kept as typed "));
}

/// A take with no session file, or one that can't be read, gives an
/// error naming the file, and nothing is written.
#[test]
fn a_take_without_a_readable_session_file_is_refused() {
    let dir = scratch("refused");
    let e = set_take_notes(&dir, "x").unwrap_err();
    assert!(e.contains("session.toml"), "{e}");
    assert!(!dir.join(take::MANIFEST).exists());
    std::fs::write(dir.join(take::MANIFEST), "bph = [").unwrap();
    let e = set_take_notes(&dir, "x").unwrap_err();
    assert!(e.contains("session.toml"), "{e}");
    assert_eq!(
        std::fs::read_to_string(dir.join(take::MANIFEST)).unwrap(),
        "bph = ["
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save into a take with a note, from a session file with none, keeps
/// the note; one that gives its own note, or a take with none, is
/// written as it is.
#[test]
fn a_save_carries_the_takes_note() {
    let dest = scratch("carried");
    let new = b"watch = \"Pepsi\"\n\n[[recording]]\nfile = \".\"\nposition = \"DD\"\n";
    // No session file there yet, then one with no note.
    assert_eq!(carried(&dest, new).unwrap(), new.to_vec());
    std::fs::write(dest.join(take::MANIFEST), FILE).unwrap();
    assert_eq!(carried(&dest, new).unwrap(), new.to_vec());
    set_take_notes(&dest, "Serviced").unwrap();
    let out = String::from_utf8(carried(&dest, new).unwrap()).unwrap();
    let m: Manifest = toml::from_str(&out).unwrap();
    assert_eq!(take_notes(&m).as_deref(), Some("Serviced"));
    assert_eq!(m.recordings[0].position.as_deref(), Some("DD"));
    let own = b"notes = \"its own\"\n";
    assert_eq!(carried(&dest, own).unwrap(), own.to_vec());
    let _ = std::fs::remove_dir_all(&dest);
}

/// A save into a take whose session file is there but can't be read is
/// refused, naming the file, so the note in it is never lost (#4004).
#[test]
fn a_save_over_a_session_file_it_cant_read_is_refused() {
    let dest = scratch("carried-unread");
    let file = dest.join(take::MANIFEST);
    let new = b"watch = \"Pepsi\"\n";
    for unread in [
        &b"notes = \"Serviced\"\nbph = [\n"[..],
        b"notes = \"\xff\"\n",
    ] {
        std::fs::write(&file, unread).unwrap();
        let e = carried(&dest, new).unwrap_err().to_string();
        assert!(e.contains(&file.display().to_string()), "{e}");
        assert_eq!(e, e.trim_end(), "more is said after it on the same line");
    }
    // One cut short with no note in it has none to lose.
    std::fs::write(&file, "[rec").unwrap();
    assert_eq!(carried(&dest, new).unwrap(), new.to_vec());
    // One with keys this version doesn't know keeps its note.
    std::fs::write(&file, "notes = \"Serviced\"\nlater = 1\n").unwrap();
    let out = String::from_utf8(carried(&dest, new).unwrap()).unwrap();
    assert!(out.contains("notes = \"Serviced\""), "{out}");
    let _ = std::fs::remove_dir_all(&dest);
}
