//! The picked take's note in the Watches view (#4832, #4833): written in the
//! column beside the takes, through the app's own window, and its first line
//! in the take's row.

use super::*;
use crate::app::plus_menu_tests::a_take;
use crate::app::tests::painted_text;
use crate::app::typed_fields_tests::{picked, Window};
use crate::app::watch_details_tests::drawn;
use crate::watches::{takes_table, TakeAction, TakeReadings, TakesContext};
use timegrapher_core::library::{Take, WatchEntry};
use timegrapher_core::take_note;

/// The Watches view on Pepsi, whose takes are "first", with no note, and
/// "second", with "Oiled"; Unsorted Takes has one too.
struct Pepsi {
    w: Window,
    base: PathBuf,
    first: PathBuf,
    second: PathBuf,
}

impl Drop for Pepsi {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// How each take's row starts.
const FIRST: &str = "2026-12-01 09:00";
const SECOND: &str = "2026-12-02 09:00";
const HINT: &str = "Work done, what you saw, the room: anything the figures can't say";

impl Pepsi {
    fn new(tag: &str, wide: f32) -> Self {
        let base = std::env::temp_dir().join(format!("otg-note-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Watches");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Pepsi")).unwrap();
        let e = lib.find("Pepsi").unwrap();
        let (id, takes) = (e.watch.id.clone(), e.dir.join(library::TAKES));
        let [first, second] =
            ["2026-12-01 09.00 Dial Up", "2026-12-02 09.00 Dial Up"].map(|name| takes.join(name));
        a_take(&first);
        a_take(&second);
        a_take(&lib.unsorted_dir().unwrap().join("2026-11-30 10.15 Dial Up"));
        take_note::set_take_notes(&second, "Oiled").unwrap();
        drop(lib);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        app.watches_view.view = View::Watches;
        app.pick_watch(&id);
        let mut w = Window::new(app);
        w.wide = wide;
        w.settle();
        Pepsi {
            w,
            base,
            first,
            second,
        }
    }

    /// The box of the note: the field farthest right.
    fn note_box(&mut self) -> usize {
        let left = |f: &(egui::Id, egui::Rect)| f.1.left() as i32;
        let fields = self.w.fields();
        let last = (0..fields.len()).max_by_key(|&i| left(&fields[i]));
        last.expect("a field")
    }

    fn shows(&mut self) -> String {
        let i = self.note_box();
        self.w.shows(i)
    }

    fn types(&mut self, words: &str) {
        let i = self.note_box();
        self.w.type_in(i, words);
    }

    /// Add Photos… pressed under the note, and one picked once `meanwhile` is
    /// done with the dialog open.
    fn adds_a_photo(&mut self, meanwhile: impl FnOnce(&mut TimegrapherApp)) {
        let photo = self.base.join("Dial.jpg");
        std::fs::write(&photo, "a photo").unwrap();
        let out = self.w.frame(Vec::new());
        let buttons = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Add Photos…" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        });
        // The watch's own has one too, left of it.
        let at = buttons.max_by(|a, b| a.x.total_cmp(&b.x));
        self.w.click(at.expect("Add Photos…"));
        picked(&mut self.w.app, photo, meanwhile);
    }

    fn lines(&mut self) -> Vec<String> {
        let out = self.w.frame(Vec::new());
        painted_text(&out).lines().map(String::from).collect()
    }

    fn draws(&mut self, words: &str) -> bool {
        self.lines().iter().any(|l| l == words)
    }

    /// Frames till the note on `take` is `want`: the list may be reading the
    /// take, which it waits for.
    fn until(&mut self, take: &Path, want: Option<&str>) {
        let began = Instant::now();
        while take_note::read_take_notes(take).as_deref() != want {
            assert!(began.elapsed().as_secs() < 30, "{want:?} isn't written");
            self.w.frame(Vec::new());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Every take's figures read, none still asked for, so that nothing holds
    /// one.
    fn read(&mut self) {
        let began = Instant::now();
        let takes = [self.first.clone(), self.second.clone()];
        self.w.settle();
        while takes
            .iter()
            .any(|t| self.w.app.watches_view.take_readings.asked_under(t))
        {
            assert!(began.elapsed().as_secs() < 30, "still reading");
            self.w.frame(Vec::new());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// The picked take's note is beside the takes: what is typed in it is that
/// take's, its first line in its row, also when another take is picked the
/// next moment. Emptied, it goes. With no take picked there is no box.
#[test]
fn the_picked_takes_note_is_written_beside_the_takes() {
    let mut p = Pepsi::new("beside", 1900.0);
    assert!(p.draws("Pick a take to see its note."));
    assert!(!p.draws(HINT));
    p.w.click_words(FIRST);
    assert!(p.draws(HINT) && !p.draws("Pick a take to see its note."));
    p.types("New mainspring.\nLoud room");
    p.w.click_words(SECOND);
    assert_eq!(p.shows(), "Oiled");
    let (first, second) = (p.first.clone(), p.second.clone());
    p.until(&first, Some("New mainspring.\nLoud room"));
    assert_eq!(
        take_note::read_take_notes(&second).as_deref(),
        Some("Oiled")
    );
    assert!(p.draws("New mainspring."), "the row's line");
    p.types(" ");
    p.w.click_words(FIRST);
    p.until(&second, None);
    assert_eq!(p.shows(), "New mainspring.\nLoud room");
}

/// Note… on a take picks it and puts the cursor at the end of its note,
/// wherever the note is drawn. Where it takes turns with the takes, a click
/// on a take stays on them.
#[test]
fn note_in_the_menu_goes_to_the_takes_note() {
    for wide in [1900.0, 1500.0, 1000.0, 800.0] {
        let mut p = Pepsi::new("menu", wide);
        p.w.click_words(FIRST);
        assert_eq!(p.draws(HINT), wide == 1900.0, "{wide}");
        assert!(p.draws(SECOND), "{wide}: still on the takes");
        let take = p.second.clone();
        p.w.app.take_action(Some(TakeAction::Note(take.clone())));
        p.w.settle();
        assert_eq!(p.shows(), "Oiled", "{wide}");
        p.w.frame(vec![egui::Event::Text(", then wound".into())]);
        p.until(&take, Some("Oiled, then wound"));
        assert!(!p.w.app.watches_view.note_asked);
    }
}

/// The note stands beside the takes where both have their least width, and
/// gives way before the details do; Unsorted Takes, with no details, has
/// room for it sooner.
#[test]
fn the_note_gives_way_first() {
    let mut p = Pepsi::new("fold", 1900.0);
    p.w.click_words(FIRST);
    let ctx = crate::app::tests::themed();
    let least = WATCH_LIST_W
        + (17.0 + WATCH_DETAILS_W)
        + (25.0 + WATCH_TAKES_LEAST)
        + (25.0 + TAKE_NOTE_LEAST);
    let parts = |app: &mut TimegrapherApp, wide: f32| {
        let words = painted_text(&drawn(app, &ctx, wide));
        ["Customer", "New Take", HINT, "Details", "Takes 2", "Note"]
            .map(|t| words.lines().any(|l| l == t))
    };
    let app = &mut p.w.app;
    let all = [true, true, true, false, false, false];
    assert_eq!(parts(app, 2560.0), all);
    assert_eq!(parts(app, least), all);
    let turns = [true, true, false, false, true, true];
    assert_eq!(parts(app, least - 1.0), turns);
    let folded = [false, true, false, true, true, true];
    // The room the details leave isn't given to the note.
    let details = least - 25.0 - TAKE_NOTE_LEAST;
    assert_eq!(parts(app, details), turns);
    assert_eq!(parts(app, details - 1.0), folded);
    assert_eq!(parts(app, 1000.0), folded);
    assert_eq!(parts(app, 800.0), folded);
    app.watches_view.side = Some((app.watches_view.shown(), Side::Note));
    let note = [false, false, true, true, true, true];
    assert_eq!(parts(app, 800.0), note);
    assert_eq!(parts(app, 1000.0), note);
    // The details have room again, and the note is still the one picked.
    let turned = [true, false, true, false, true, true];
    assert_eq!(parts(app, least - 1.0), turned);
    assert_eq!(parts(app, least), all);
    // Unsorted Takes opens on its takes.
    app.pick_unsorted();
    let least = least - WATCH_DETAILS_W - 25.0;
    let parts = |app: &mut TimegrapherApp, wide: f32| {
        let words = painted_text(&drawn(app, &ctx, wide));
        ["Pick a take to see its note.", "Details", "Takes 1"]
            .map(|t| words.lines().any(|l| l == t))
    };
    assert_eq!(parts(app, least), [true, false, false]);
    assert_eq!(parts(app, least - 1.0), [false, false, true]);
    app.watches_view.side = Some((app.watches_view.shown(), Side::Note));
    assert_eq!(parts(app, least - 1.0), [true, false, true]);
}

/// Words typed while the take can't be written wait, and are written once it
/// can be: its sound being removed, or the Watches folder moved (#2718).
#[test]
fn words_wait_till_the_take_is_free() {
    type Hold = fn(&mut Pepsi);
    let ways: [(&str, Hold, Hold); 2] = [
        (
            "its sound being removed",
            |p| {
                // Its sender lives on, or the save would be over.
                let (tx, rx) = std::sync::mpsc::channel();
                std::mem::forget(tx);
                let save = AnalysisSave {
                    rx,
                    progress: Default::default(),
                    cancel: Default::default(),
                    total_s: 1.0,
                };
                let take = p.first.clone();
                p.w.app.bench.keeping.take_keep = Some((take, String::new(), save));
            },
            |p| p.w.app.bench.keeping.take_keep = None,
        ),
        (
            "the Watches folder moving",
            |p| {
                let (tx, rx) = std::sync::mpsc::channel();
                std::mem::forget(tx);
                p.w.app.library_moving = Some((p.base.clone(), rx));
            },
            |p| p.w.app.library_moving = None,
        ),
    ];
    for (how, hold, free) in ways {
        let mut p = Pepsi::new("held", 1900.0);
        p.read();
        p.w.click_words(FIRST);
        hold(&mut p);
        p.types("Serviced");
        // Another take picked: they wait off the screen too.
        for to in [None, Some(SECOND)] {
            if let Some(row) = to {
                p.w.click_words(row);
            }
            p.w.settle();
            assert_eq!(take_note::read_take_notes(&p.first), None, "{how}");
        }
        p.w.click_words(FIRST);
        assert_eq!(p.shows(), "Serviced", "{how}");
        free(&mut p);
        let take = p.first.clone();
        p.until(&take, Some("Serviced"));
    }
}

/// A note that can't be written says so once and stays in its box, and is
/// written once it can be.
#[test]
fn a_note_that_cant_be_written_says_so_and_stays() {
    let mut p = Pepsi::new("failed", 1900.0);
    p.read();
    p.w.click_words(FIRST);
    let take = p.first.clone();
    let away = p.base.join("away");
    std::fs::rename(&take, &away).unwrap();
    p.types("Serviced");
    let search = 0;
    p.w.click_field(search);
    let (said, bad) = p.w.app.message.take().expect("said");
    assert!(
        said.starts_with("Couldn't save the take's note: "),
        "{said}"
    );
    assert!(bad);
    // Long enough for it to be tried again.
    std::thread::sleep(Duration::from_millis(1100));
    p.w.settle();
    assert_eq!(p.w.app.message, None, "said once");
    assert_eq!(p.shows(), "Serviced");
    let _ = std::fs::remove_dir_all(&take);
    std::fs::rename(&away, &take).unwrap();
    p.until(&take, Some("Serviced"));
}

/// Quit asks about words typed in Watches that couldn't be written, also
/// once another take is picked (#4862): Cancel keeps them, Save writes them
/// once it can, and only Quit Without Saving lets them go.
#[test]
fn quit_asks_about_a_note_that_cant_be_written() {
    let mut p = Pepsi::new("quit", 1900.0);
    p.read();
    p.w.click_words(FIRST);
    let file = p.first.join(MANIFEST);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, "not a session file [").unwrap();
    p.types("Serviced");
    let lost = "The note of \"2026-12-01 09.00 Dial Up\" couldn't be written to the take and will \
                be thrown away.";
    let asks = |p: &mut Pepsi| {
        assert!(p.w.app.quit_asks_next());
        p.w.settle();
        let drawn = p.lines().join(" ");
        assert!(drawn.contains(lost), "{drawn}");
    };
    for to in [FIRST, SECOND] {
        p.w.click_words(to);
        asks(&mut p);
        p.w.click_words("Cancel");
        assert!(p.w.app.confirm.is_none() && !p.w.app.may_close);
    }
    asks(&mut p);
    p.w.click_words("Save");
    assert!(
        p.w.app.confirm.is_some() && !p.w.app.may_close,
        "still can't"
    );
    p.w.click_words("Quit Without Saving");
    assert!(std::mem::take(&mut p.w.app.may_close));
    asks(&mut p);
    std::fs::write(&file, text).unwrap();
    p.w.click_words("Save");
    p.w.settle();
    assert!(p.w.app.may_close && p.w.app.confirm.is_none());
    let there = take_note::read_take_notes(&p.first);
    assert_eq!(there.as_deref(), Some("Serviced"));
    assert!(!p.w.app.quit_asks_next(), "nothing to ask");
}

/// Quit asks about a tab's own first, then about the note no tab has; also
/// about words typed just now, not yet tried.
#[test]
fn quit_asks_about_the_bench_then_the_note() {
    let mut p = Pepsi::new("both", 1900.0);
    p.read();
    p.w.click_words(FIRST);
    std::fs::write(p.first.join(MANIFEST), "not a session file [").unwrap();
    let photo = p.base.join("Dial.jpg");
    std::fs::write(&photo, "a photo").unwrap();
    p.w.app.watches_view.view = View::Bench;
    p.w.app.notes_drawn = true;
    assert!(p.w.app.drop_photos(&[photo]), "the Bench's");
    p.w.app.watches_view.view = View::Watches;
    p.w.settle();
    p.types("Serviced");
    for next in [Confirm::Quit, Confirm::QuitNotes] {
        assert!(p.w.app.confirm.is_some() || p.w.app.quit_asks_next());
        assert_eq!(p.w.app.confirm, Some(next));
        assert!(!p.w.app.may_close);
        p.w.settle();
        p.w.click_words("Quit Without Saving");
    }
    assert!(p.w.app.may_close);
}

/// A take deleted with words just typed on it takes them with it: nothing
/// says they couldn't be saved.
#[test]
fn a_take_deleted_takes_its_note() {
    let mut p = Pepsi::new("deleted", 1900.0);
    p.read();
    p.w.click_words(FIRST);
    p.types("Serviced");
    let (take, bytes) = (p.first.clone(), 0);
    p.w.app
        .answer_take_ask(watches::Ask::Delete { take, bytes });
    assert!(!p.first.exists());
    // Long enough for the words to be due.
    std::thread::sleep(Duration::from_millis(1100));
    p.w.settle();
    let (said, _) = p.w.app.message.clone().expect("said");
    assert!(said.starts_with("Deleted "), "{said}");
    assert!(!p.first.exists());
}

/// Words just typed are kept as the app closes, and go with the take as it
/// is moved.
#[test]
fn words_just_typed_are_kept_as_the_app_closes_and_as_the_take_moves() {
    let mut p = Pepsi::new("closes", 1900.0);
    p.read();
    p.w.click_words(FIRST);
    p.types("Serviced");
    assert_eq!(take_note::read_take_notes(&p.first), None, "typing");
    eframe::App::on_exit(&mut p.w.app, None);
    assert_eq!(
        take_note::read_take_notes(&p.first).as_deref(),
        Some("Serviced")
    );

    let mut p = Pepsi::new("moves", 1900.0);
    p.read();
    p.w.click_words(FIRST);
    p.types("Serviced");
    let take = p.first.clone();
    p.w.app.move_take(&take, "");
    assert!(!take.exists());
    let Ok(Some(l)) = &p.w.app.library else {
        panic!("no library")
    };
    let to = l.unsorted_dir().unwrap().join(take.file_name().unwrap());
    p.until(&to, Some("Serviced"));
}

/// Photos dropped on the window go on the picked take, and one is deleted
/// from it once that is asked. With no take picked they are no note's.
#[test]
fn photos_go_on_the_picked_take() {
    let mut p = Pepsi::new("photos", 1900.0);
    p.read();
    let photo = p.base.join("Dial.jpg");
    std::fs::write(&photo, "a photo").unwrap();
    let dropped = [photo.clone()];
    p.w.settle();
    assert!(!p.w.app.drop_photos(&dropped));
    p.w.click_words(FIRST);
    assert!(p.w.app.drop_photos(&dropped));
    p.w.settle();
    let there = take_note::photos(&p.first);
    assert_eq!(there.len(), 1, "{:?}", p.w.app.message);
    assert!(photo.is_file());
    assert!(take_note::photos(&p.second).is_empty());
    assert!(!p.w.app.note_alone(), "not the Bench's");
    let ask = watches::Ask::DeleteTakePhoto {
        photo: there[0].clone(),
    };
    p.w.app.answer_take_ask(ask);
    assert!(take_note::photos(&p.first).is_empty());
}

/// The note is read again with the watches, as the CLI may have changed it;
/// words typed since stay.
#[test]
fn the_note_is_read_again_but_never_over_words_typed() {
    let mut p = Pepsi::new("again", 1900.0);
    p.read();
    p.w.click_words(SECOND);
    take_note::set_take_notes(&p.second, "By the CLI").unwrap();
    p.w.app.scan_library();
    assert_eq!(p.shows(), "By the CLI");
    p.types("Serviced");
    p.w.app.scan_library();
    p.w.settle();
    assert_eq!(p.shows(), "Serviced");
    let take = p.second.clone();
    p.until(&take, Some("Serviced"));
}

/// A photo dropped on the Bench's Notes pane is the Bench's, whatever take
/// is picked in Watches.
#[test]
fn a_photo_dropped_on_the_bench_is_not_the_picked_takes() {
    let mut p = Pepsi::new("bench-drop", 1900.0);
    p.read();
    p.w.click_words(FIRST);
    let photo = p.base.join("Dial.jpg");
    std::fs::write(&photo, "a photo").unwrap();
    p.w.app.watches_view.view = View::Bench;
    p.w.app.notes_drawn = true;
    assert!(p.w.app.drop_photos(&[photo]));
    assert!(p.w.app.note_alone(), "the Bench's, kept for its next take");
    p.w.app.note_tick();
    assert!(take_note::photos(&p.first).is_empty());
}

/// A copy of the app that can only read the watches shows the note and takes
/// nothing typed.
#[test]
fn a_copy_that_can_only_read_shows_the_note() {
    let mut p = Pepsi::new("read-only", 1900.0);
    p.read();
    if let Ok(Some(l)) = &mut p.w.app.library {
        l.read_only = Some("Another copy has them".into());
    }
    p.w.click_words(SECOND);
    // In its row and in its box.
    let shown = |p: &mut Pepsi| p.lines().iter().filter(|l| *l == "Oiled").count();
    assert_eq!(shown(&mut p), 2);
    p.types("Changed");
    p.w.settle();
    assert_eq!(shown(&mut p), 2);
    assert_eq!(
        take_note::read_take_notes(&p.second).as_deref(),
        Some("Oiled")
    );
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
        also: &[],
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

/// A take with a note shows its first line under its figures, cut short with
/// "…" where the table is narrower, at 2560, 1000 and 800 points wide; the
/// next take's row starts below it. A take with none keeps one line.
#[test]
fn a_takes_row_has_the_first_line_of_its_note() {
    let first = "Balance complete replaced: the old hairspring no longer breathed \
                 concentrically. Demagnetised after, and set to 52° lift. Room 21 °C, \
                 watch wound fully an hour before, then left dial up.";
    let note = format!("{first}\nTimed again the next day.");
    let e = WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: library::Watch::new("Pepsi"),
        takes: vec![
            take("2026-10-27 09.30", Some(&note)),
            take("2026-10-27 09.10", None),
        ],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    for w in [2560.0, 1000.0, 800.0] {
        let texts = painted(&e, w);
        let here = texts.iter().find(|t| t.0 == first);
        let (_, n) = here.unwrap_or_else(|| panic!("{w}: {texts:?}"));
        assert!(!texts.iter().any(|t| t.0.contains("Timed again")));
        assert!(n.right() <= w && n.height() < 20.0, "{w}: {n:?}");
        let rows: Vec<_> = texts.iter().filter(|t| t.0 == "DU").map(|t| t.1).collect();
        assert_eq!(rows.len(), 2, "{w}: {texts:?}");
        assert!(n.top() >= rows[0].bottom() - 1.0, "{w}: under its figures");
        assert!(rows[1].top() >= n.bottom(), "{w}: the next row below it");
    }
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

/// Photos picked go to the take where it is by then, if it moved while the
/// dialog was open, and of one deleted meanwhile it is said that they don't
/// (#4863).
#[test]
fn photos_picked_follow_a_take_that_moves() {
    let mut p = Pepsi::new("photos-move", 1900.0);
    p.read();
    let (first, second) = (p.first.clone(), p.second.clone());
    p.w.click_words(FIRST);
    p.adds_a_photo(|app| app.move_take(&first, ""));
    assert!(!first.exists());
    let Ok(Some(l)) = &p.w.app.library else {
        panic!("no library")
    };
    let to = l.unsorted_dir().unwrap().join(first.file_name().unwrap());
    let began = Instant::now();
    while take_note::photos(&to).is_empty() {
        assert!(began.elapsed().as_secs() < 30, "{:?}", p.w.app.message);
        p.w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(take_note::photos(&second).is_empty());

    // The move has the list read again, and a take being read isn't deleted.
    p.w.click_words(SECOND);
    p.read();
    p.adds_a_photo(|app| {
        app.answer_take_ask(watches::Ask::Delete {
            take: second.clone(),
            bytes: 0,
        })
    });
    let said = p.w.app.message.as_ref().unwrap().0.clone();
    assert!(said.contains("weren't added"), "{said}");
    assert!(!second.exists());
}
