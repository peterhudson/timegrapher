//! The Notes pane (#4832): words and photos follow the take they were
//! written for, and none are dropped.

use super::*;
use crate::app::tests::{painted_text, themed};
use egui::Event;

/// A library with the watch Pepsi, and the app on it.
struct Bench {
    app: TimegrapherApp,
    base: PathBuf,
    pepsi: String,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

impl Bench {
    fn new(name: &str) -> Bench {
        let base = std::env::temp_dir().join(format!("tg-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Pepsi")).unwrap();
        let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
        drop(lib);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        Bench { app, base, pepsi }
    }

    /// Listen, and `secs` of sound heard, into the folder `dir`.
    fn hears(&mut self, dir: &str, secs: usize) {
        self.app.bench.session.listen();
        let info = self.app.info("", 48000, 16);
        let r = Recorder::start(&self.base.join(dir), info).unwrap();
        self.app.bench.session.recorder = Some(r);
        self.more(secs);
    }

    fn more(&mut self, secs: usize) {
        let r = self.app.bench.session.recorder.as_mut().unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * secs],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
    }

    fn types(&mut self, words: &str) {
        let n = &mut self.app.bench.note;
        n.words = words.into();
        (n.dirty, n.typed) = (true, Some(Instant::now()));
    }

    /// A frame `secs` after the last key and the last try.
    fn later(&mut self, secs: u64) {
        let n = &mut self.app.bench.note;
        for at in n.typed.iter_mut().chain(&mut n.failed) {
            *at -= Duration::from_secs(secs);
        }
        self.app.note_tick();
    }

    fn photo(&self, name: &str) -> PathBuf {
        let p = self.base.join(name);
        std::fs::write(&p, format!("a photo, {name}")).unwrap();
        p
    }

    fn stops(&mut self) {
        self.app.stop_listening();
        self.app.wait_for_save();
        self.app.note_tick();
    }

    fn saved(&self) -> PathBuf {
        self.app.bench.session.saved_to().expect("saved").into()
    }
}

fn names(take: &Path) -> Vec<String> {
    take_note::photos(take)
        .iter()
        .map(|p| file_name(p))
        .collect()
}

fn in_file(take: &Path) -> Option<String> {
    take_note::read_take_notes(take)
}

/// Words and a photo from before Listen go with the take of the watch that
/// starts next, words typed as it runs with them, and the next take starts
/// with none.
#[test]
fn what_is_written_before_listen_goes_with_the_next_take() {
    let mut b = Bench::new("before");
    let watch = b.pepsi.clone();
    b.app.pick_watch(&watch);
    b.types("New mainspring");
    let photo = b.photo("Movement.jpg");
    b.app.add_note_photos(std::slice::from_ref(&photo));
    b.later(9);
    assert!(b.app.note_alone() && !b.app.note_unsaved());
    b.hears("live-1", 20);
    b.app.note_tick();
    assert!(!b.app.note_alone());
    b.types("New mainspring.\nLoud room");
    b.stops();
    let first = b.saved();
    assert_eq!(
        in_file(&first).as_deref(),
        Some("New mainspring.\nLoud room")
    );
    assert_eq!(names(&first), ["Movement.jpg"]);
    assert!(photo.is_file(), "the person's own file stays");
    assert!(!b.app.needs_save_confirmation());
    // Its row in Watches shows it.
    let Ok(Some(lib)) = &b.app.library else {
        panic!("a library")
    };
    let row = &lib.find("Pepsi").unwrap().takes[0];
    assert_eq!(row.notes.as_deref(), Some("New mainspring.\nLoud room"));

    // Changed elsewhere, Take Note or the CLI, it is read again.
    take_note::set_take_notes(&first, "Changed").unwrap();
    b.app.scan_library();
    assert_eq!(b.app.bench.note.words, "Changed");
    b.app.new_session();
    b.app.note_tick();
    assert!(!b.app.bench.note.has_any(), "a new take's box is empty");
    b.hears("live-2", 20);
    b.stops();
    assert_ne!(b.saved(), first);
    assert_eq!(in_file(&b.saved()), None);
    assert_eq!(in_file(&first).as_deref(), Some("Changed"));
}

/// A Quick Listen's note is kept beside its sound, so a crash brings it
/// back with it, asks before it goes, and goes along with Save.
#[test]
fn a_quick_listens_note_goes_with_its_sound() {
    let mut b = Bench::new("quick");
    assert!(b.app.quick_listen_ready(true));
    b.hears("live", 20);
    b.app.note_tick();
    assert!(b.app.quick_unsaved() && !b.app.needs_save_confirmation());
    b.types("Runs fast on the wrist");
    let photo = b.photo("Dial.png");
    b.app.add_note_photos(&[photo]);
    b.later(2);
    // What a crash now would leave, and Move To… of it.
    let live = b.app.recording_dir().unwrap();
    assert_eq!(
        take_note::read_words(&live).unwrap(),
        "Runs fast on the wrist"
    );
    let left = b.base.join("left");
    unsaved::copy_tree(&live, &left).unwrap();
    let mine = b.base.join("mine");
    std::fs::create_dir(&mine).unwrap();
    let moved = move_kept(&left, &mine).unwrap();
    assert_eq!(
        take_note::read_words(&moved).unwrap(),
        "Runs fast on the wrist"
    );
    assert_eq!(names(&moved), ["Dial.png"]);

    b.app.stop_listening();
    b.app.wait_for_save();
    assert!(!b.app.quick_unsaved() && b.app.needs_save_confirmation());
    let (_, text) = b.app.confirm_says(&Confirm::NewSession, None, false, false);
    assert!(text.ends_with(" Its note and photos go with it."), "{text}");
    b.app.save_again();
    b.app.wait_for_save();
    b.app.note_tick();
    assert_eq!(
        in_file(&b.saved()).as_deref(),
        Some("Runs fast on the wrist")
    );
    assert_eq!(names(&b.saved()), ["Dial.png"]);
    assert!(!b.app.needs_save_confirmation());
}

/// Words typed while the take is being saved wait and are written after;
/// one that can't be written says so once and is tried again.
#[test]
fn words_that_cant_be_written_yet_are_kept() {
    let mut b = Bench::new("held");
    let watch = b.pepsi.clone();
    b.app.pick_watch(&watch);
    b.hears("live", 20);
    b.stops();
    let take = b.saved();
    let file = take.join(MANIFEST);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, "not a session file [").unwrap();
    b.types("Oiled");
    b.later(2);
    let said = b.app.message.clone().unwrap().0;
    assert!(
        said.starts_with("Couldn't save the take's note: "),
        "{said}"
    );
    assert!(b.app.note_failed() && b.app.needs_save_confirmation());
    let (_, text_said) = b.app.confirm_says(&Confirm::Quit, None, false, false);
    let want = "The note couldn't be written to the take and will be thrown away.";
    assert_eq!(text_said, want);
    // Another take on the bench meanwhile: it is still owed.
    b.app.new_session();
    b.app.note_tick();
    assert!(b.app.bench.note.words.is_empty());
    assert_eq!(b.app.notes_owed.len(), 1);
    std::fs::write(&file, text).unwrap();
    b.app.notes_owed[0].failed = None;
    b.app.note_tick();
    assert_eq!(in_file(&take).as_deref(), Some("Oiled"));
    assert!(b.app.notes_owed.is_empty());

    // Held by a save of it: nothing is tried, and nothing said.
    let (tx, rx) = std::sync::mpsc::channel::<Result<PathBuf, String>>();
    b.hears("live-2", 20);
    b.stops();
    let take = b.saved();
    b.types("Oiled twice");
    let held = AnalysisSave {
        rx,
        progress: Default::default(),
        cancel: Default::default(),
        total_s: 1.0,
    };
    b.app.bench.keeping.take_keep = Some((take.clone(), String::new(), held));
    b.later(2);
    assert_eq!(in_file(&take), None);
    drop(tx);
    b.app.bench.keeping.take_keep = None;
    b.app.note_tick();
    assert_eq!(in_file(&take).as_deref(), Some("Oiled twice"));
}

/// A note and no take: Quit, closing its tab and opening a recording over
/// it ask, with nothing to save; Listen and New Session don't, and keep it.
#[test]
fn a_note_with_no_take_is_asked_about() {
    let mut b = Bench::new("alone");
    b.types("For the next one");
    b.app.note_tick();
    assert!(b.app.quit_loses() && b.app.close_asks());
    assert!(b.app.confirm_asks(&Confirm::Quit));
    assert!(!b.app.confirm_asks(&Confirm::NewSession));
    assert!(!b.app.confirm_asks(&Confirm::NewTake(NewTake::Listen)));
    b.app.confirm = Some(Confirm::Quit);
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&ctx.run(crate::app::tests::screen(), |ctx| {
            b.app.panels(ctx);
            b.app.confirm_dialog(ctx);
        }));
    }
    let text = text.replace('\n', " ");
    let want = "There is no take yet to keep the note with, so it will be thrown away.";
    assert!(
        text.contains(want) && text.contains("Quit Without Saving"),
        "{text}"
    );
    b.app.confirm = None;
    b.app.new_session();
    b.app.note_tick();
    assert_eq!(b.app.bench.note.words, "For the next one");
}

/// Quitting writes what was typed just before, and a photo let go before
/// it was copied leaves the person's file.
#[test]
fn quitting_writes_the_last_words() {
    let mut b = Bench::new("quit");
    let watch = b.pepsi.clone();
    b.app.pick_watch(&watch);
    let photo = b.photo("Mine.jpg");
    b.app.add_note_photos(std::slice::from_ref(&photo));
    b.app.bench.note.adding.clear();
    b.hears("live", 20);
    b.stops();
    let take = b.saved();
    b.types("Last words");
    b.app.may_close = true;
    eframe::App::on_exit(&mut b.app, None);
    assert_eq!(in_file(&take).as_deref(), Some("Last words"));
    assert!(photo.is_file() && names(&take).is_empty());
}

/// While the box has the keys, no plain key does anything else: letters,
/// space, arrows and Return go into the words.
#[test]
fn the_box_keeps_plain_keys() {
    let mut b = Bench::new("keys");
    b.app.bench.panes_view.tucks = Default::default();
    b.app.show_pane(Pane::Notes, true);
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp, events: Vec<Event>| {
        let input = egui::RawInput {
            events,
            ..crate::app::tests::screen()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    for _ in 0..3 {
        let _ = frame(&mut b.app, vec![]);
    }
    let out = frame(&mut b.app, vec![]);
    let hint = out.shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text().starts_with("Work done") => Some(t.pos),
        _ => None,
    });
    let at = hint.expect("the empty box says what goes in it") + Vec2::splat(4.0);
    for pressed in [true, false] {
        let press = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = frame(&mut b.app, vec![Event::PointerMoved(at), press]);
    }
    assert!(ctx.wants_keyboard_input());
    let before = (b.app.bench.panes_view.kept(), b.app.running());
    for k in [
        egui::Key::Space,
        egui::Key::S,
        egui::Key::ArrowLeft,
        egui::Key::ArrowRight,
    ] {
        let key = Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let text = match k {
            egui::Key::Space => vec![Event::Text(" ".into())],
            egui::Key::S => vec![Event::Text("s".into())],
            _ => vec![],
        };
        let _ = frame(&mut b.app, std::iter::once(key).chain(text).collect());
    }
    assert_eq!(b.app.bench.note.words, " s");
    assert_eq!((b.app.bench.panes_view.kept(), b.app.running()), before);
}

/// Photos dropped on the window go on the note while its pane is drawn,
/// and open as anything else does while it isn't.
#[test]
fn photos_dropped_go_on_the_note() {
    let mut b = Bench::new("drop");
    let photos = [b.photo("a.jpg"), b.photo("b.HEIC")];
    assert!(!b.app.drop_photos(&photos), "tucked away");
    b.app.bench.panes_view.tucks = Default::default();
    b.app.show_pane(Pane::Notes, true);
    let ctx = themed();
    for _ in 0..3 {
        let _ = ctx.run(crate::app::tests::screen(), |ctx| b.app.panels(ctx));
    }
    assert!(!b
        .app
        .drop_photos(&[photos[0].clone(), b.base.join("x.wav")]));
    let _ = ctx.run(crate::app::tests::screen(), |ctx| b.app.panels(ctx));
    assert!(b.app.drop_photos(&photos));
    assert_eq!(b.app.bench.note.adding, photos);
}
