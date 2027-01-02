//! The Notes pane (#4832): words and photos follow the take they were
//! written for, and none are dropped.

use super::*;
use crate::app::tests::{painted_text, themed};
use crate::app::typed_fields_tests::picked;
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

/// The window drawn once with `events`; its shapes.
fn frame(ctx: &egui::Context, app: &mut TimegrapherApp, events: Vec<Event>) -> egui::FullOutput {
    let input = egui::RawInput {
        events,
        ..crate::app::tests::screen()
    };
    ctx.run(input, |ctx| app.panels(ctx))
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Click in the empty box, found by its hint.
fn click_in_box(ctx: &egui::Context, app: &mut TimegrapherApp) {
    for _ in 0..3 {
        frame(ctx, app, vec![]);
    }
    let out = frame(ctx, app, vec![]);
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
        frame(ctx, app, vec![Event::PointerMoved(at), press]);
    }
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

    // Changed elsewhere, as by the CLI, it is read again.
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
    const LINES: &str = "Runs fast.\nOn the wrist";
    let mut b = Bench::new("quick");
    assert!(b.app.quick_listen_ready(true));
    b.hears("live", 20);
    b.app.note_tick();
    assert!(b.app.quick_unsaved() && !b.app.needs_save_confirmation());
    b.types(LINES);
    let photo = b.photo("Dial.png");
    b.app.add_note_photos(&[photo]);
    b.later(2);
    // What a crash now would leave, and Move To… of it.
    let live = b.app.recording_dir().unwrap();
    assert_eq!(take_note::read_words(&live).unwrap(), LINES);
    let left = b.base.join("left");
    unsaved::copy_tree(&live, &left).unwrap();
    let mine = b.base.join("mine");
    std::fs::create_dir(&mine).unwrap();
    let moved = move_kept(&left, &mine).unwrap();
    assert_eq!(take_note::read_words(&moved).unwrap(), LINES);
    assert_eq!(names(&moved), ["Dial.png"]);

    b.app.stop_listening();
    b.app.wait_for_save();
    assert!(!b.app.quick_unsaved() && b.app.needs_save_confirmation());
    let (_, text) = b.app.confirm_says(&Confirm::NewSession, None, false, false);
    assert!(
        text.ends_with(" Its note and photos are kept or thrown away with it."),
        "{text}"
    );
    b.app.save_again();
    b.app.wait_for_save();
    b.app.note_tick();
    assert_eq!(in_file(&b.saved()).as_deref(), Some(LINES));
    assert_eq!(names(&b.saved()), ["Dial.png"]);
    assert!(!b.app.needs_save_confirmation());
}

/// After a crash the next start's Open shows the note, its lines as typed,
/// and keeping the sound in a watch keeps them, with the photos.
#[test]
fn a_note_left_by_a_crash_is_kept_with_its_sound() {
    const LINES: &str = "Oiled.\n\nHairspring levelled";
    let mut b = Bench::new("crash");
    assert!(b.app.quick_listen_ready(true));
    b.hears("live", 20);
    b.app.note_tick();
    b.types(LINES);
    let photo = b.photo("Dial.png");
    b.app.add_note_photos(&[photo]);
    b.later(2);
    b.app
        .bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .flush()
        .unwrap();
    let left = b.base.join("scratch").join("live");
    unsaved::copy_tree(&b.app.recording_dir().unwrap(), &left).unwrap();
    timegrapher_core::recorder::remove_stale_lock(&left);
    assert_eq!(deleted_with(&left), " Its note and photos go with it.");

    // The app that stopped no longer holds the Watches folder.
    b.app.use_library(None);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(b.base.join("Timegrapher Data")));
    let k = unsaved::kept_sounds(left.parent().unwrap()).remove(0);
    app.last_run.kept = vec![k.clone()];
    app.open_kept(&k, &k.dir);
    crate::app::take_tab_tests::read_whole(&mut app);
    app.note_tick();
    assert_eq!(app.bench.note.words, LINES);
    app.keep_into(&b.pepsi);
    let ask = app.watches_view.take_ask.take().expect("copy or move it");
    app.answer_take_ask(ask);
    while app.bench.keeping.take_add.is_some() {
        app.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    crate::app::take_tab_tests::read_whole(&mut app);
    app.note_tick();
    let take = PathBuf::from(&app.bench.keeping.opened_path);
    assert!(take.starts_with(b.base.join("Timegrapher Data")));
    assert_eq!(in_file(&take).as_deref(), Some(LINES));
    assert_eq!(names(&take), ["Dial.png"]);
    assert_eq!(app.bench.note.words, LINES);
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

/// A take just saved, for a report to be made of.
fn with_a_take(name: &str) -> (Bench, PathBuf) {
    let mut b = Bench::new(name);
    let watch = b.pepsi.clone();
    b.app.pick_watch(&watch);
    b.hears("live", 20);
    b.stops();
    let take = b.saved();
    (b, take)
}

/// A report of `take` asked for, and the first look at whether it can start.
fn asks_for_a_report(b: &mut Bench, take: &Path) {
    let report = timegrapher_core::watch_report::store::Template::new("Summary");
    let to = b.base.join("report.pdf");
    b.app.start_watch_report(PathBuf::from(take), to, report);
    b.app.make_watch_reports();
}

fn report_ends(b: &mut Bench, take: &Path) {
    let began = Instant::now();
    while b.app.report_reading_under(take) {
        assert!(began.elapsed().as_secs() < 60, "waits for ever");
        std::thread::sleep(Duration::from_millis(10));
        b.app.make_watch_reports();
    }
}

/// A watch report asked for as the last words are typed waits for them, and
/// for what holds the take, before it reads the take (#1866): whether the
/// take is still on its bench, its note is the Watches view's, or neither
/// has it any more.
#[test]
fn a_report_has_the_last_words_typed() {
    for (off_bench, picked) in [(false, false), (true, true), (true, false)] {
        let (mut b, take) = with_a_take("report");
        let (_tx, rx) = std::sync::mpsc::channel::<Result<PathBuf, String>>();
        let held = AnalysisSave {
            rx,
            progress: Default::default(),
            cancel: Default::default(),
            total_s: 1.0,
        };
        if off_bench {
            b.app.new_session();
            b.app.note_tick();
        }
        b.app.bench.keeping.take_keep = Some((take.clone(), String::new(), held));
        b.app.with_note_of(&take, |a| {
            let n = &mut a.bench.note;
            n.words = "New mainspring".into();
            (n.dirty, n.typed) = (true, Some(Instant::now()));
        });
        if off_bench && !picked {
            let other = b.base.join("other");
            b.app.with_note_of(&other, |_| {});
        }
        assert_eq!(b.app.watches_view.note.waits(), picked);
        assert_eq!(b.app.notes_owed.len(), usize::from(off_bench && !picked));
        asks_for_a_report(&mut b, &take);
        assert_eq!(in_file(&take), None);
        b.app.bench.keeping.take_keep = None;
        // Now it starts, and the words are in the file it reads.
        b.app.make_watch_reports();
        assert_eq!(in_file(&take).as_deref(), Some("New mainspring"));
        report_ends(&mut b, &take);
    }
}

/// A report of several takes waits for what holds any of them, for the words
/// typed on it and for what it lacks to be saved, not only the newest's, and
/// has its photos.
#[test]
fn a_report_of_several_waits_for_each_of_them() {
    let (mut b, take) = with_a_take("report-several");
    let newest = b.base.join("2026-12-31 09.00 Dial Up");
    crate::app::plus_menu_tests::a_take(&newest);
    std::fs::create_dir_all(take.join("photos")).unwrap();
    (image::RgbImage::new(20, 40).save(take.join("photos/Dial.png"))).unwrap();
    let (_tx, rx) = std::sync::mpsc::channel::<Result<PathBuf, String>>();
    let held = AnalysisSave {
        rx,
        progress: Default::default(),
        cancel: Default::default(),
        total_s: 1.0,
    };
    b.app.bench.keeping.take_keep = Some((take.clone(), String::new(), held));
    b.app.with_note_of(&take, |a| {
        let n = &mut a.bench.note;
        n.words = "New mainspring".into();
        (n.dirty, n.typed) = (true, Some(Instant::now()));
    });
    let of = crate::watches::ReportOf {
        takes: [newest, take.clone()].to_vec(),
        left_out: 0,
    };
    let mut report = timegrapher_core::watch_report::store::Template::new("Summary");
    report.take_photos = true;
    let to = b.base.join("report.pdf");
    b.app
        .start_watch_report(of.clone(), to.clone(), report.clone());
    b.app.make_watch_reports();
    assert_eq!(in_file(&take), None);
    b.app.bench.keeping.take_keep = None;
    b.app.make_watch_reports();
    assert_eq!(in_file(&take).as_deref(), Some("New mainspring"));
    report_ends(&mut b, &take);
    let pdf = std::fs::read(&to).unwrap();
    assert!(pdf.windows(6).any(|w| w == b"/Image"), "its photo");

    // A lift angle not saved yet is in the file before the report reads it.
    b.app.set_lift(44.0);
    assert!(b.app.metadata_unsaved());
    std::fs::remove_file(&to).unwrap();
    b.app.start_watch_report(of, to.clone(), report);
    for _ in 0..200 {
        b.app.make_watch_reports();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!to.exists() && b.app.report_reading_under(&take), "waits");
    b.app.wait_for_save();
    report_ends(&mut b, &take);
    assert!(!b.app.metadata_unsaved() && to.is_file());
}

/// Saving JSON immediately after typing writes the note before the worker
/// reads the saved take, rather than leaving its last words out.
#[test]
fn a_positions_json_save_has_the_last_words_typed() {
    let take = crate::app::opened_test_tests::take("json-note", &[("DU", 28_800)], true);
    let output = take.with_extension("json");
    let _ = std::fs::remove_file(&output);
    let mut app = crate::app::tests::reopened(&take);
    app.free_table(&egui::Context::default()).expect("a table");
    app.note_tick();
    let words = "New mainspring";
    let n = &mut app.bench.note;
    n.words = words.into();
    (n.dirty, n.typed) = (true, Some(Instant::now()));
    assert_eq!(in_file(&take), None);
    assert_eq!(app.no_positions_json_export(true), None);
    app.positions_json_asked();
    let app = std::sync::Mutex::new(app);
    assert!(crate::pick::answer(&app, |_, pick| {
        assert_eq!(pick, Pick::Save);
        vec![output.clone()]
    }));
    let mut app = app.into_inner().unwrap();
    let until = Instant::now() + Duration::from_secs(60);
    while app.bench.keeping.positions_json.is_some() {
        assert!(Instant::now() < until, "waits for ever");
        app.poll_positions_json();
        std::thread::sleep(Duration::from_millis(5));
    }
    let document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&output).unwrap()).unwrap();
    assert_eq!(document["notes"], words);
    assert_eq!(in_file(&take).as_deref(), Some(words));
    let _ = std::fs::remove_file(output);
    let _ = std::fs::remove_dir_all(take);
}

/// A photo that can't be put in the take doesn't keep a report of it
/// waiting, and is still there to be tried again.
#[test]
fn a_report_does_not_wait_for_a_note_that_cant_be_written() {
    let (mut b, take) = with_a_take("unwritten");
    std::fs::write(take.join("photos"), "in the way").unwrap();
    b.app.bench.note.adding = vec![b.photo("Dial.png")];
    asks_for_a_report(&mut b, &take);
    report_ends(&mut b, &take);
    assert!(b.app.bench.note.waits());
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
    click_in_box(&ctx, &mut b.app);
    assert!(ctx.wants_keyboard_input());
    let before = (b.app.bench.panes_view.kept(), b.app.running());
    for k in [
        egui::Key::Space,
        egui::Key::S,
        egui::Key::ArrowLeft,
        egui::Key::ArrowRight,
    ] {
        let key = key(k, egui::Modifiers::NONE);
        let text = match k {
            egui::Key::Space => vec![Event::Text(" ".into())],
            egui::Key::S => vec![Event::Text("s".into())],
            _ => vec![],
        };
        frame(&ctx, &mut b.app, std::iter::once(key).chain(text).collect());
    }
    assert_eq!(b.app.bench.note.words, " s");
    assert_eq!((b.app.bench.panes_view.kept(), b.app.running()), before);
}

/// Undo in the box stays in the note on show: it never brings back what was
/// typed on the take before.
#[test]
fn undo_stays_in_its_own_note() {
    let mut b = Bench::new("undo");
    let watch = b.pepsi.clone();
    b.app.pick_watch(&watch);
    b.app.bench.panes_view.tucks = Default::default();
    b.app.show_pane(Pane::Notes, true);
    let ctx = themed();
    let undo = || key(egui::Key::Z, egui::Modifiers::COMMAND);
    click_in_box(&ctx, &mut b.app);
    frame(&ctx, &mut b.app, vec![Event::Text("Oiled".into())]);
    frame(&ctx, &mut b.app, vec![undo()]);
    assert_eq!(b.app.bench.note.words, "", "it undoes its own");
    frame(&ctx, &mut b.app, vec![Event::Text("Oiled".into())]);
    b.hears("live-1", 20);
    b.stops();
    let first = b.saved();
    // Left long enough to be a step Undo goes back to.
    for _ in 0..90 {
        frame(&ctx, &mut b.app, vec![]);
    }
    b.app.new_session();
    b.app.note_tick();
    click_in_box(&ctx, &mut b.app);
    frame(&ctx, &mut b.app, vec![undo()]);
    assert_eq!(b.app.bench.note.words, "");
    assert_eq!(in_file(&first).as_deref(), Some("Oiled"));
}

/// The box keeps the keyboard while the take is saved and the watches are
/// read again: what is typed next goes on after it.
#[test]
fn typing_goes_on_as_the_watches_are_read_again() {
    let mut b = Bench::new("typing");
    let watch = b.pepsi.clone();
    b.app.pick_watch(&watch);
    b.app.bench.panes_view.tucks = Default::default();
    b.app.show_pane(Pane::Notes, true);
    let ctx = themed();
    b.hears("live", 20);
    click_in_box(&ctx, &mut b.app);
    b.app.stop_listening();
    frame(&ctx, &mut b.app, vec![Event::Text("Oiled".into())]);
    b.app.wait_for_save();
    b.later(2);
    assert_eq!(in_file(&b.saved()).as_deref(), Some("Oiled"));
    b.app.scan_library();
    frame(&ctx, &mut b.app, vec![Event::Text(", then wound".into())]);
    frame(&ctx, &mut b.app, vec![]);
    assert_eq!(b.app.bench.note.words, "Oiled, then wound");
    b.later(2);
    assert_eq!(in_file(&b.saved()).as_deref(), Some("Oiled, then wound"));
}

/// A take whose read failed (#4061) shows its note and takes words, kept
/// as the next beat rate reads it.
#[test]
fn a_take_that_cant_be_read_keeps_its_note() {
    let mut b = Bench::new("unread");
    let take = b.base.join("take");
    crate::take_readings::clock_take(&take, 8000);
    take_note::set_words(&take, "Oiled", false).unwrap();
    assert!(b.app.start_batch(&take));
    b.app.bench.recording.batch.as_mut().unwrap().rx = std::sync::mpsc::channel().1;
    b.app.poll();
    assert_eq!(b.app.bench.take_not_read().as_ref(), Some(&take));
    b.app.note_tick();
    assert_eq!(b.app.bench.note.words, "Oiled");
    b.types("Oiled, too quiet to read");
    b.app.change_bph(Some(18_000));
    crate::app::take_tab_tests::read_whole(&mut b.app);
    b.later(2);
    assert_eq!(b.app.bench.note.words, "Oiled, too quiet to read");
    assert_eq!(
        take_note::read_words(&take).unwrap(),
        "Oiled, too quiet to read"
    );
}

/// The picked take's note in Watches and the Bench's are one note: words not
/// written yet go with the take into the tab it is opened in, and what is
/// typed there or in Watches is the same.
#[test]
fn watches_and_the_bench_have_one_note() {
    let mut b = Bench::new("one");
    let take = b.base.join("take");
    crate::take_readings::clock_take(&take, 8000);
    let type_in_watches = |b: &mut Bench, words: &str| {
        b.app.with_note_of(&take, |a| {
            let n = &mut a.bench.note;
            n.words = words.into();
            (n.dirty, n.typed) = (true, Some(Instant::now()));
        });
    };
    type_in_watches(&mut b, "Oiled");
    b.app.note_tick();
    assert_eq!(b.app.watches_view.note.words, "Oiled");
    assert_eq!(in_file(&take), None, "still typing");
    b.app.open_recording(&take, false);
    b.app.note_tick();
    assert_eq!(b.app.bench.note.words, "Oiled");
    assert!(b.app.watches_view.note.home.is_none());
    type_in_watches(&mut b, "Oiled, then wound");
    assert_eq!(b.app.bench.note.words, "Oiled, then wound");
    assert!(b.app.watches_view.note.home.is_none(), "no second note");
    crate::app::take_tab_tests::read_whole(&mut b.app);
    b.later(2);
    assert_eq!(in_file(&take).as_deref(), Some("Oiled, then wound"));
    // On a tab behind the one on show too.
    let i = b.app.add_take_bench(&b.base.join("other"));
    b.app.show_bench(i);
    type_in_watches(&mut b, "Oiled");
    assert_eq!(b.app.bench_at(0).note.words, "Oiled");
    assert!(b.app.bench.note.words.is_empty());
}

/// A photo gone since it was picked is said and let go of, and the next
/// failure is said too: one that can't be copied, which Quit asks about
/// while the take records, and about nothing else of it.
#[test]
fn a_photo_that_cant_be_copied_is_said() {
    let (mut app, base, take, _tx) =
        crate::app::listen_tests::recording_into_its_take("note-photo", |_| {});
    app.note_tick();
    assert!(!app.quit_loses());
    app.bench.note.adding = vec![base.join("Gone.png")];
    app.note_tick();
    let said = app.message.take().unwrap().0;
    assert!(said.contains("isn't there any more"), "{said}");
    assert!(!app.note_failed() && !app.quit_loses());
    // A file stands where the photos go.
    std::fs::write(take.join("photos"), "").unwrap();
    std::fs::write(base.join("Dial.png"), "a photo").unwrap();
    app.bench.note.adding = vec![base.join("Dial.png")];
    app.note_tick();
    assert!(app.message.is_some() && app.streams());
    assert!(app.quit_loses());
    let (_, text) = app.confirm_says(&Confirm::Quit, None, false, false);
    let want = "The photos couldn't be written to the take and will be thrown away.";
    assert_eq!(text, want);
    // Words already in the take aren't named.
    app.bench.note.words = "Oiled".into();
    app.bench.note.dirty = true;
    assert!(app.quit_loses());
    assert_eq!(take_note::read_words(&take).unwrap(), "Oiled");
    let (_, text) = app.confirm_says(&Confirm::Quit, None, false, false);
    assert_eq!(text, want);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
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

/// Photos picked in the pane go on the take they were asked for: the next
/// one, one whose first sound came while the dialog was open, and one saved
/// meanwhile, before another began (#4863).
#[test]
fn photos_picked_in_the_pane_go_on_their_take() {
    let mut b = Bench::new("picked");
    let [side, dial, back] = ["Side.jpg", "Dial.jpg", "Back.jpg"].map(|n| b.photo(n));
    let watch = b.pepsi.clone();
    b.app.pick_watch(&watch);
    b.app.ask_photos(None);
    picked(&mut b.app, side, |_| {});
    b.app.ask_photos(None);
    b.hears("live", 20);
    b.app.note_tick();
    picked(&mut b.app, dial, |_| {});
    b.app.ask_photos(b.app.bench.note.home.clone());
    b.stops();
    let first = b.saved();
    assert_eq!(names(&first), ["Dial.jpg", "Side.jpg"]);

    b.app.new_session();
    b.hears("next", 20);
    b.app.note_tick();
    picked(&mut b.app, back, |_| {});
    b.app.note_tick();
    b.stops();
    assert_ne!(b.saved(), first);
    assert_eq!(names(&first), ["Back.jpg", "Dial.jpg", "Side.jpg"]);
    assert!(names(&b.saved()).is_empty());
}
