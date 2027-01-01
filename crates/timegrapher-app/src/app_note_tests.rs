//! Note… on a take in Watches (#2222): the Take Note window writes the
//! note through core, and the take's row shows it under its figures,
//! wrapped in full.

use super::*;
use crate::watches::{takes_table, TakeAction, TakeReadings, TakesContext};
use timegrapher_core::library::{Take, WatchEntry};

/// An app with a library holding the watch "Pepsi", picked, in `base`,
/// and a take in `base` outside it, with a session file.
fn with_take(tag: &str) -> (TimegrapherApp, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("tg-app-note-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let id = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&id);
    let take = base.join("2026-12-02 10.00");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join(timegrapher_core::take::MANIFEST),
        "watch = \"Pepsi\"\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    (app, base, take)
}

fn note_of(take: &Path) -> Option<String> {
    timegrapher_core::take_note::read_take_notes(take)
}

/// Note… opens the window on the take's note; Save writes it, an empty
/// one removes it, and the window opens again on what was saved.
#[test]
fn the_take_note_window_writes_the_note() {
    let (mut app, base, take) = with_take("write");
    app.take_action(Some(TakeAction::Note(take.clone())));
    let f = app.watches_view.take_note.clone().unwrap();
    assert_eq!((f.take.as_path(), f.text.as_str()), (take.as_path(), ""));
    app.save_take_note(&take, "Balance complete replaced.\nRoom 21 °C");
    assert_eq!(
        note_of(&take).as_deref(),
        Some("Balance complete replaced.\nRoom 21 °C")
    );
    // No message on success: the row shows it.
    assert!(
        app.message.as_ref().is_none_or(|(_, e)| !e),
        "{:?}",
        app.message
    );
    app.take_action(Some(TakeAction::Note(take.clone())));
    assert_eq!(
        app.watches_view.take_note.as_ref().unwrap().text,
        "Balance complete replaced.\nRoom 21 °C"
    );
    app.save_take_note(&take, "");
    assert_eq!(note_of(&take), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose sound is being removed is refused, in the status bar,
/// and nothing is written; a write that fails says so in Hugh's words.
#[test]
fn a_note_is_refused_on_a_take_being_kept_and_a_failed_write_says_so() {
    let (mut app, base, take) = with_take("refused");
    app.bench.keeping.take_keep = Some((
        take.clone(),
        String::new(),
        AnalysisSave {
            rx: std::sync::mpsc::channel().1,
            progress: Default::default(),
            cancel: Default::default(),
            total_s: 1.0,
        },
    ));
    app.take_action(Some(TakeAction::Note(take.clone())));
    assert!(app.watches_view.take_note.is_none());
    app.save_take_note(&take, "Serviced");
    assert_eq!(note_of(&take), None);
    assert!(app
        .message
        .as_ref()
        .is_some_and(|(m, e)| *e && m.contains("being removed")));
    // Refused, the window's text stays to be saved later.
    app.watches_view.take_note = Some(crate::take_note::NoteForm::new(take.clone(), Some("Oiled")));
    app.save_note_form();
    let form = app.watches_view.take_note.as_ref();
    assert_eq!(form.map(|f| f.text.as_str()), Some("Oiled"));
    app.bench.keeping.take_keep = None;
    app.save_note_form();
    assert!(app.watches_view.take_note.is_none());
    assert_eq!(note_of(&take).as_deref(), Some("Oiled"));
    // No session file to write the note into.
    let gone = base.join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    app.save_take_note(&gone, "Serviced");
    let (m, e) = app.message.clone().unwrap();
    assert!(e);
    let file = gone.join(timegrapher_core::take::MANIFEST);
    assert!(
        m.starts_with(&format!(
            "Couldn't save the take's note: {}: ",
            file.display()
        )),
        "{m}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// While the Watches folder is being moved, a note is refused with the
/// move's words and the take's session file is left as it is: written
/// then, it would land in the old folder after the copy (#2718).
#[test]
fn a_note_is_refused_while_the_watches_folder_moves() {
    let (mut app, base, take) = with_take("moving");
    let file = take.join(timegrapher_core::take::MANIFEST);
    let before = std::fs::read(&file).unwrap();
    let (_tx, rx) = std::sync::mpsc::channel();
    app.library_moving = Some((base.clone(), rx));
    app.save_take_note(&take, "Serviced");
    app.library_moving = None;
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(
        app.message.as_ref().map(|(m, _)| m.as_str()),
        Some(super::super::library_folder::MOVING_NOW)
    );
    let _ = std::fs::remove_dir_all(&base);
}

fn take(name: &str, notes: Option<&str>) -> Take {
    Take {
        name: name.into(),
        bytes: 1_400_000,
        audio: true,
        incomplete: false,
        started_utc: Some("2026-10-27T12:30:00Z".into()),
        named_start: None,
        duration_s: Some(60.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: notes.map(Into::into),
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    }
}

/// The texts the takes table paints at `w` points wide, with where.
fn painted(e: &WatchEntry, w: f32) -> Vec<(String, egui::Rect)> {
    let readings = TakeReadings::default();
    let cx = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        on_show: None,
        held: None,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let mut texts = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w, 1200.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                takes_table(ui, e, &cx);
            });
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.rect.translate(s.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

/// A take with a note shows it whole as a second line under its
/// figures, wrapped inside the table at 2560, 1000 and 800 points wide,
/// never cut with "…"; the next take's row starts below it. A take with
/// none keeps one line.
#[test]
fn a_takes_note_is_a_second_line_wrapped_in_full() {
    let note = "Balance complete replaced: the old hairspring no longer breathed \
                concentrically. Demagnetised after, and set to 52° lift. Room 21 °C, \
                watch wound fully an hour before.";
    let e = WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: library::Watch::new("Pepsi"),
        takes: vec![
            take("2026-10-27 09.30", Some(note)),
            take("2026-10-27 09.10", None),
        ],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    let mut heights = Vec::new();
    for w in [2560.0, 1000.0, 800.0] {
        let texts = painted(&e, w);
        let (_, n) = texts
            .iter()
            .find(|t| t.0 == note)
            .unwrap_or_else(|| panic!("{w}: {texts:?}"));
        assert!(!texts.iter().any(|t| t.0.contains(note) && t.0 != note));
        assert!(n.right() <= w, "{w}: {n:?}");
        let rows: Vec<_> = texts.iter().filter(|t| t.0 == "DU").map(|t| t.1).collect();
        assert_eq!(rows.len(), 2, "{w}: {texts:?}");
        assert!(n.top() >= rows[0].bottom() - 1.0, "{w}: under its figures");
        assert!(rows[1].top() >= n.bottom(), "{w}: the next row below it");
        heights.push(n.height());
    }
    // The narrower, the more lines: wrapped, never cut.
    assert!(heights[2] > heights[0], "{heights:?}");
    // Without a note, rows are one line apart (24 points and the gap
    // between widgets), as before.
    let plain = WatchEntry {
        takes: vec![
            take("2026-10-27 09.30", None),
            take("2026-10-27 09.10", None),
        ],
        ..e
    };
    let texts = painted(&plain, 1000.0);
    let rows: Vec<_> = texts.iter().filter(|t| t.0 == "DU").map(|t| t.1).collect();
    assert!(rows[1].top() - rows[0].top() < 24.0 + 8.0, "{rows:?}");
}
