//! Keeping takes: the Watches pane, keeping a recording or a Quick Listen
//! in a watch, moving and deleting takes, and a quit that can't ask.

use super::tests::{hear_all, synthetic};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// Quitting without the close being asked first (on macOS, Cmd+Q and
/// Quit in the app menu or the Dock) keeps the unsaved sound, and the
/// next start offers it back; a quit the user answered throws it away
/// as before. A folder another copy is recording into is never offered.
/// The Watches view lists the library's watches, adds one (making
/// the library for the first), shows a watch's details and takes, and
/// Save… then saves into that watch with no question.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn the_watches_pane_adds_a_watch_and_saves_its_takes_into_it() {
    let base = std::env::temp_dir().join(format!("tg-app-watches-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut app = synthetic(5.0, 0.0);
    app.use_library(Some(root.clone()));
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let pane = |ctx: &egui::Context, app: &mut TimegrapherApp| {
        let mut all = String::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::Watch);
                    app.watch_pane(ui);
                });
                app.watch_form_dialog(ctx);
            });
            all = format!("{:?} {:?}", out.shapes, theme::tools_drawn(ctx));
        }
        all
    };
    let drawn = pane(&ctx, &mut app);
    assert!(
        drawn.contains("No watches yet") && drawn.contains("New Watch…"),
        "{drawn}"
    );
    // A folder chosen is made at once: one without a library, later, is a
    // drive that isn't there (#4261).
    assert!(library::Library::is_library(&root));

    let mut w = library::Watch::new("Pepsi");
    w.lift = Some(53.0);
    w.bph = Some(28800);
    w.notes = Some(String::new());
    app.watches_view.watch_form = Some(watches::Form {
        watch: w,
        new: true,
        error: None,
    });
    let form = pane(&ctx, &mut app);
    for t in ["New Watch", "Add Watch", "Lift Angle"] {
        assert!(form.contains(t), "{t}: {form}");
    }
    assert!(!form.contains("Archived"), "no Archived mark: {form}");
    // Nothing on show: the new watch's details are the next take's.
    // (Readings on show keep theirs: see
    // a_recording_on_show_is_kept_in_a_new_watch_with_its_charts.)
    app.new_session();
    app.save_watch_form();
    assert!(app.watches_view.watch_form.is_none());
    assert!(library::Library::is_library(&root));
    assert_eq!(
        (
            app.bench.take.watch.as_str(),
            app.bench.take.lift_deg,
            app.bench.take.bph
        ),
        ("Pepsi", 53.0, Some(28800))
    );
    let drawn = pane(&ctx, &mut app);
    for t in [
        "Pepsi",
        "No takes yet",
        "New Take",
        "Edit…",
        "Add Photos…",
        "Listen",
        "Positions Test",
        "Power Reserve Test",
    ] {
        assert!(drawn.contains(t), "{t}: {drawn}");
    }
    assert_eq!(app.status_words(), "New Take · Pepsi · Not Started");

    // Save… with the watch picked saves into it, named by its start.
    let scratch = base.join("unsaved");
    app.bench.session.listen();
    let info = app.info("Pepsi", 48000, 16);
    let mut r = Recorder::start(&scratch, info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    let started = watches::local_minute(r.started_utc()).unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    app.save_again();
    app.wait_for_save();
    let takes = root.join("Pepsi").join(library::TAKES);
    let saved: Vec<PathBuf> = std::fs::read_dir(&takes)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(saved.len(), 1, "{saved:?}");
    let name = saved[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with(&started), "{name}");
    assert!(saved[0].join(MANIFEST).is_file());
    assert_eq!(app.bench.session.saved_to(), Some(saved[0].as_path()));
    let drawn = pane(&ctx, &mut app);
    // Its row says when it started, as its folder's name does.
    let row = watches::started_words(&app.open_group().unwrap().takes[0]);
    assert!(drawn.contains(&row), "{row}: {drawn}");
    // Save Again saves into the same take.
    app.save_again();
    app.wait_for_save();
    assert_eq!(std::fs::read_dir(&takes).unwrap().count(), 1);

    // The list says so; a name already in use is refused.
    app.watches_view.watch_open = None;
    let drawn = pane(&ctx, &mut app);
    assert!(drawn.contains("1 take"), "{drawn}");
    app.watches_view.watch_form = Some(watches::Form {
        watch: library::Watch::new("pepsi"),
        new: true,
        error: None,
    });
    app.save_watch_form();
    let refused = app
        .watches_view
        .watch_form
        .as_ref()
        .and_then(|f| f.error.clone());
    assert!(refused.is_some_and(|e| e.contains("already")));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose sound is open while it is read for the Watches list
/// isn't moved, renamed or deleted until it is done (Windows refuses
/// to while a file in it is open): the app says to wait.
#[test]
fn a_take_being_read_for_the_list_waits_to_be_moved() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let take = std::env::temp_dir().join("Takes").join("2026-10-20 14.32");
    assert_eq!(app.take_busy(&take, false), None);
    app.watches_view.take_readings.set_now(Some(take.clone()));
    for keep in [false, true] {
        let why = app.take_busy(&take, keep).unwrap();
        assert!(why.contains("being read for the Watches list"), "{why}");
    }
    app.watches_view
        .take_readings
        .set_now(Some(take.with_file_name("another")));
    assert_eq!(app.take_busy(&take, false), None);
}

/// A Watches folder under `base` with two watches, Daytona and
/// Reverso, and a 60 s take of Daytona's: the folder, the take, and the
/// two watches' ids.
fn daytona_and_reverso(base: &Path) -> (PathBuf, PathBuf, [String; 2]) {
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let daytona = lib.add(&library::Watch::new("Daytona")).unwrap();
    lib.add(&library::Watch::new("Reverso")).unwrap();
    let ids = ["Daytona", "Reverso"].map(|n| lib.find(n).unwrap().watch.id.clone());
    drop(lib);
    let take = daytona.join(library::TAKES).join("2026-12-17 09.50");
    std::fs::create_dir_all(&take).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "watch = \"Daytona\"\nbph = 28800\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    (root, take, ids)
}

/// One frame of the whole window, through the app's own update.
pub(super) fn one_window_frame(app: &mut TimegrapherApp) {
    let ctx = super::tests::themed();
    let mut frame = eframe::Frame::_new_kittest();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(1920.0, 1080.0),
            )),
            ..Default::default()
        },
        |ctx| eframe::App::update(app, ctx, &mut frame),
    );
}

/// Whether the Tick Tock Profile at `end` shows, once worked out.
fn profile_shows(app: &mut TimegrapherApp, end: f64) -> bool {
    let t = Instant::now();
    loop {
        if app.profiles_at(end).profiles.iter().any(Option::is_some) {
            return true;
        }
        if t.elapsed().as_secs() > 30 {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A take moved to another watch while it is read for the Watches list
/// isn't refused for good: the app says it moves once its figures are
/// read, and moves it once nothing that ends by itself holds it, an
/// analysis started meanwhile included (#3311, Walter 262 on #3312).
#[test]
fn a_take_moved_while_read_for_the_list_moves_once_read() {
    let base = std::env::temp_dir().join(format!("tg-app-move-read-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, take, [daytona_id, reverso]) = daytona_and_reverso(&base);
    let at = root
        .join("Reverso")
        .join(library::TAKES)
        .join("2026-12-17 09.50");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.watches_view.take_readings.set_now(Some(take.clone()));
    app.move_take(&take, "");
    assert_eq!(
        app.message.as_ref().map(|(m, _)| m.as_str()),
        Some("\"2026-12-17 09.50\" moves to Unsorted Takes once its figures are read.")
    );
    // The last watch asked for is the one it goes to.
    app.move_take(&take, &reverso);
    assert!(take.exists() && !at.exists(), "not moved while it is read");
    assert_eq!(
        app.message.as_ref().map(|(m, _)| m.as_str()),
        Some("\"2026-12-17 09.50\" moves to Reverso once its figures are read.")
    );
    // Opened meanwhile: when the list's read ends, the analysis still
    // holds it, and the move waits for that too, saying nothing new.
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
    app.watches_view.take_readings.set_now(None);
    app.message = None;
    app.move_when_read();
    assert!(take.exists() && app.message.is_none());
    assert!(!app.watches_view.moves_waiting.is_empty(), "still waits");
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        app.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    // The Tick Tock Profile's sound is being read from the take as it
    // moves, and that read is cut short (here, its answer: no profile).
    let end = app.strip_end_s();
    let (tx, rx) = std::sync::mpsc::channel();
    app.bench.results.sound_job = Some((
        super::result_keys::SoundKey::now(end, app.bench.take.rev),
        rx,
    ));
    // So is the Scope's, which answers that it couldn't read the sound.
    let (scope_tx, scope_rx) = std::sync::mpsc::channel();
    app.bench.results.scope_job = Some(scope_rx);
    // The window's next frame moves it.
    one_window_frame(&mut app);
    assert!(!take.exists() && at.exists(), "moved once analysed");
    assert!(app.watches_view.moves_waiting.is_empty());
    let _ = tx.send([None, None]);
    let _ = scope_tx.send(super::result_keys::ScopeRead {
        take: app.bench.take.rev.opens,
        from: 0.0,
        to: end,
        got: Err("the take moved".into()),
    });
    // The Scope reads it again from where the take is now.
    app.poll_scope_job();
    assert_eq!(
        app.scope_cut(1.0, 2.0).and_then(|c| c.1).as_deref(),
        Some("Reading the sound from the recording…")
    );
    // It is read again from where the take is now: the profile shows.
    assert!(profile_shows(&mut app, end));

    // Played when the read ends, which only the person can end: the move
    // is dropped, and a warning names it (Hugh 205 on #3312).
    app.watches_view.take_readings.set_now(Some(at.clone()));
    app.move_take(&at, &daytona_id);
    let (capture, _tx) = super::tests::quiet_input(&base);
    app.bench.recording.capture = Some(capture);
    app.bench.keeping.opened_path = at.join("take_part01-001.wav").display().to_string();
    app.watches_view.take_readings.set_now(None);
    app.move_when_read();
    assert!(app.watches_view.moves_waiting.is_empty());
    assert_eq!(
        app.message.clone(),
        Some((
            "\"2026-12-17 09.50\" didn't move to Daytona. This take is being played. Press \
             Stop first."
                .to_string(),
            true
        ))
    );
    assert!(at.exists(), "stays put");
    app.bench.recording.capture = None;
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Watches folder doesn't move while a take in it is being read for
/// the list: on Windows a folder with its sound open can't be renamed,
/// so the move would turn into a full copy. It is refused where it is
/// asked for and again where it starts; a take read elsewhere doesn't
/// hold it (#2576).
#[test]
fn the_watches_folder_waits_while_a_take_in_it_is_read() {
    let base = std::env::temp_dir().join(format!("tg-app-move-reading-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let take = root
        .join(library::UNSORTED)
        .join(library::TAKES)
        .join("2026-10-20 14.32");
    app.watches_view.take_readings.set_now(Some(take));
    // Said under Move Watches…, not in the status bar (#2640).
    let waits = Some(library_folder::READING_INSIDE);
    app.library_action(settings_window::LibraryAction::Move);
    assert!(!app.picking(), "no folder asked for");
    assert_eq!(app.move_refusal(), waits);
    app.bench.keeping.move_refused = false;
    let to = base.join("Elsewhere");
    app.move_library(root.clone(), to.clone());
    assert!(app.library_moving.is_none());
    assert_eq!(app.move_refusal(), waits);
    assert!(root.is_dir() && !to.exists());
    // A take read outside the Watches folder doesn't hold it.
    app.watches_view
        .take_readings
        .set_now(Some(base.join("Opened").join("2026-10-20 14.32")));
    app.library_action(settings_window::LibraryAction::Move);
    assert!(app.picking(), "{:?}", app.message);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take's row in the Watches list shows the figures core's
/// `library::reading` gives for that take, worked out from its sound:
/// the app's path to them, not only a reading handed to the table.
#[test]
fn a_takes_row_shows_its_own_reading_from_core() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-app-take-reading-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let dir = lib.add(&library::Watch::new("Pepsi")).unwrap();
    let id = lib.watches[0].watch.id.clone();
    drop(lib);
    // A take as the app saves one: 40 s of a watch 10 s/d fast at
    // 270°, its session file, and other figures in session.json.
    let take = dir.join(library::TAKES).join("2026-10-20 14.32 Dial Up");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "bph = 28800\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 40.0,
            rate_s_per_day: 10.0,
            beat_error_ms: 0.6,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        take.join("session.json"),
        r#"{"started_utc":"2026-10-20T21:32:00Z","duration_s":40.0,
            "result":{"rate_s_per_day":4.2,"amplitude_deg":285.0,"beat_error_unlock_ms":-0.6}}"#,
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&id);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let pane = |app: &mut TimegrapherApp| {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.watch_pane(ui));
        });
        format!("{:?}", out.shapes)
    };
    pane(&mut app);
    app.watches_view.take_readings.wait();
    let drawn = pane(&mut app);
    let want = library::reading(&take).unwrap();
    assert_eq!(app.watches_view.take_readings.reading(&take), Some(&want));
    let t = app.open_watch().unwrap().takes[0].clone();
    let cells = watches::take_cells(&t, None, Some(&want), position::Names::Crown);
    for c in &cells[3..6] {
        assert!(!c.is_empty() && drawn.contains(c.as_str()), "{c}: {drawn}");
    }
    // Not the figures the take was saved with.
    assert!(!cells[3..6].contains(&"+4.2".to_string()), "{cells:?}");
    // A report written into the take's folder (as `timegrapher
    // session` leaves one) changes its size but not what its reading
    // reads: the figures stay on show while it is asked again.
    let report = take.join(timegrapher_core::take::REPORT_DIR);
    std::fs::create_dir_all(&report).unwrap();
    std::fs::write(report.join("summary.json"), "{}").unwrap();
    let Ok(Some(l)) = &mut app.library else {
        panic!("no library")
    };
    l.scan();
    let at = l.readings_revision();
    app.watches_view.take_readings.want(&take, &at, &ctx);
    assert_eq!(app.watches_view.take_readings.reading(&take), Some(&want));
    app.watches_view.take_readings.wait();
    assert_eq!(app.watches_view.take_readings.reading(&take), Some(&want));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch's photos lead its row in the list and show as a strip in
/// its details, read in the background; one that can't be read says
/// so by name. Delete… asks, then deletes only that photo.
#[test]
fn a_watchs_photos_show_as_thumbnails_and_one_can_be_deleted() {
    let base = std::env::temp_dir().join(format!("tg-app-photos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let dir = lib.add(&library::Watch::new("Pepsi")).unwrap();
    let id = lib.watches[0].watch.id.clone();
    let data = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join("photos");
    let broken = base.join("broken.jpg");
    std::fs::write(&broken, b"not a photo").unwrap();
    lib.add_photos(&id, &[data.join("plain.heic"), broken])
        .unwrap();
    drop(lib);
    let photos = dir.join(library::PHOTOS);
    let (good, bad) = (photos.join("plain.heic"), photos.join("broken.jpg"));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let pane = |ctx: &egui::Context, app: &mut TimegrapherApp| {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, Pane::Watch);
                app.watch_pane(ui);
            });
            app.take_ask_dialog(ctx);
        });
        format!("{:?} {:?}", out.shapes, theme::tools_drawn(ctx))
    };
    // The list asks for the first photo (by name: broken.jpg) only.
    pane(&ctx, &mut app);
    app.pick_watch(&id);
    let ready = |app: &mut TimegrapherApp, p: &Path| {
        matches!(
            app.watches_view.thumbs.get(&ctx, p),
            photos::Thumb::Ready(_)
        )
    };
    let failed = |app: &mut TimegrapherApp, p: &Path| {
        matches!(
            app.watches_view.thumbs.get(&ctx, p),
            photos::Thumb::Failed(_)
        )
    };
    for _ in 0..200 {
        pane(&ctx, &mut app);
        if ready(&mut app, &good) && failed(&mut app, &bad) {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(ready(&mut app, &good) && failed(&mut app, &bad));
    let drawn = pane(&ctx, &mut app);
    for t in ["Add Photos…", "broken.jpg", "Can't be shown"] {
        assert!(drawn.contains(t), "{t}: {drawn}");
    }
    app.watches_view.take_ask = Some(watches::Ask::DeletePhoto { photo: bad.clone() });
    pane(&ctx, &mut app);
    let asked = pane(&ctx, &mut app);
    assert!(asked.contains("Delete \\\"broken.jpg\\\"?"), "{asked}");
    let ask = app.watches_view.take_ask.take().unwrap();
    app.answer_take_ask(ask);
    assert!(!bad.exists() && good.exists());
    assert_eq!(app.open_watch().unwrap().photos, [good]);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn open_adds_a_recording_to_a_watch_asking_only_for_what_is_missing() {
    let base = std::env::temp_dir().join(format!("tg-app-open-into-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let wav = |p: &Path| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(p, spec).unwrap();
        for _ in 0..8000 {
            w.write_sample(0i16).unwrap();
        }
        w.finalize().unwrap();
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);

    // No sound in it: refused as it opens, never asked where it goes (#4685).
    let photo = base.join("photos").join("my watch.jpg");
    std::fs::create_dir_all(photo.parent().unwrap()).unwrap();
    std::fs::write(&photo, "a photo").unwrap();
    assert!(app.open_ask_for(&photo).is_none());
    assert!(app.open_ask_for(photo.parent().unwrap()).is_none());

    // A lone file: its position is in its name, the rest is asked for.
    let lone = base.join("outside").join("pepsi_DU.wav");
    wav(&lone);
    let mut a = app.open_ask_for(&lone).unwrap();
    assert!(a.add && a.watch.as_deref() == Some(pepsi.as_str()));
    let need = app.open_need(&a);
    assert_eq!(
        need,
        OpenNeed {
            bph: true,
            lift: true,
            position: false,
            started: true
        }
    );
    let ctx = egui::Context::default();
    theme::install(&ctx);
    app.bench.keeping.open_ask = Some(a.clone());
    let mut text = String::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| app.open_ask_dialog(ctx));
        text = format!("{:?}", out.shapes);
    }
    for asked in ["Beat Rate", "Lift Angle", "Started", "Add and Open"] {
        assert!(text.contains(asked), "{asked}");
    }
    assert!(!text.contains("Choose a Position"));
    app.bench.keeping.open_ask = None;
    a.bph = Some(21600);
    a.started = "2026-10-22 14:30".into();
    app.answer_open_ask(a, need);
    assert!(app.bench.keeping.open_ask.is_none());
    let Ok(Some(lib)) = &app.library else {
        panic!()
    };
    let takes = &lib.find("Pepsi").unwrap().takes;
    assert_eq!(takes.len(), 1);
    assert!(takes[0].name.starts_with("2026-10-22 14.30"));
    let take = lib.find("Pepsi").unwrap().take_dir(&takes[0]);
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(take.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!((m.bph, m.lift_known), (Some(21600), Some(false)));
    assert_eq!(m.watch.as_deref(), Some("Pepsi"));
    assert_eq!(m.recordings[0].position.as_deref(), Some("DU"));
    assert!(takes[0].started_utc.is_some() && take.join("pepsi_DU.wav").is_file());
    assert!(lone.is_file());

    // A take folder: only what its session file leaves out is written,
    // and the rest of the file is kept as it was.
    let folder = base.join("outside take");
    wav(&folder.join("take_part01-001.wav"));
    std::fs::write(
        folder.join(MANIFEST),
        "# by hand\nlift = 50.0\n\n[[recording]]\nfile = \"take_part01-001.wav\"\n",
    )
    .unwrap();
    let mut a = app.open_ask_for(&folder).unwrap();
    let need = app.open_need(&a);
    assert_eq!(
        need,
        OpenNeed {
            bph: true,
            lift: false,
            position: true,
            started: true
        }
    );
    a.bph = Some(28800);
    a.position = Some(Position::CrownLeft);
    a.started = "2026-10-22 15:00".into();
    app.answer_open_ask(a, need);
    let Ok(Some(lib)) = &app.library else {
        panic!()
    };
    let entry = lib.find("Pepsi").unwrap();
    assert_eq!(entry.takes.len(), 2);
    let take = entry.dir.join("takes").join("outside take");
    let text = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    assert!(text.starts_with("# by hand"));
    let m: Manifest = toml::from_str(&text).unwrap();
    assert_eq!((m.bph, m.lift), (Some(28800), Some(50.0)));
    assert_eq!(m.recordings[0].position.as_deref(), Some("CL"));
    assert!(library::started_utc_in(&take).is_some());
    // What is in the watches already opens straight away.
    assert!(app.open_ask_for(&take).is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// Keep in a Watch… of a recording on show asks only what the take
/// on show doesn't say: not its position, beat rate or lift angle,
/// which are written with it. And Keep stays greyed out until what is
/// asked is given, for an existing watch as for a new one.
#[test]
fn keeping_a_recording_asks_only_what_is_not_on_show() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-shown-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    // No position in its name, no session file: nothing it says.
    let lone = base.join("outside").join("bench.wav");
    std::fs::create_dir_all(lone.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&lone, spec).unwrap();
    for _ in 0..8000 {
        w.write_sample(0i16).unwrap();
    }
    w.finalize().unwrap();
    let mut app = synthetic(5.0, 0.0);
    app.use_library(Some(root.clone()));
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = lone.display().to_string();
    app.bench.take.position = Position::CrownLeft;
    app.bench.take.bph = Some(28800);
    app.bench.take.lift_deg = 50.0;

    // Opening it from outside asks for all of it, and Add and Open
    // waits for it even with a watch picked.
    let mut a = app.open_ask_for(&lone).unwrap();
    a.watch = Some(pepsi.clone());
    a.new_watch = false;
    a.add = true;
    // Its start, guessed from the file, left out to see it asked for.
    a.started.clear();
    let need = app.open_need(&a);
    assert!(need.bph && need.position && need.started);
    assert!(!TimegrapherApp::open_ready(&a, need));
    a.bph = Some(21600);
    a.position = Some(Position::DialUp);
    assert!(!TimegrapherApp::open_ready(&a, need));
    a.started = "2026-10-22 14:30".into();
    assert!(TimegrapherApp::open_ready(&a, need));

    // Keep in a Watch: only when it started is asked (guessed from
    // the file, to be checked).
    app.keep_into(&pepsi);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut text = String::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| app.open_ask_dialog(ctx));
        text = format!("{:?}", out.shapes);
    }
    assert!(text.contains("Started"), "{text}");
    for not_asked in ["Choose a Position", "Choose a Beat Rate", "Lift Angle"] {
        assert!(!text.contains(not_asked), "{not_asked}");
    }
    // The watch shows while asked; a click outside (as Cancel; Esc is
    // the E-STOP alone, #3285) puts back what was picked before, here no
    // watch.
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    let at = egui::pos2(1.0, 1.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let outside = egui::RawInput {
        events: vec![egui::Event::PointerMoved(at), button(true), button(false)],
        ..Default::default()
    };
    let _ = ctx.run(outside, |ctx| app.open_ask_dialog(ctx));
    assert!(app.bench.keeping.open_ask.is_none());
    assert_eq!(app.watches_view.watch_open, None);
    app.keep_into(&pepsi);
    let mut a = app
        .bench
        .keeping
        .open_ask
        .take()
        .expect("asked when it started");
    a.started.clear();
    assert!(!TimegrapherApp::open_ready(&a, app.open_need(&a)));
    a.started = "2026-10-22 14:30".into();
    let need = app.open_need(&a);
    assert!(TimegrapherApp::open_ready(&a, need));
    app.answer_open_ask(a, need);
    let Ok(Some(lib)) = &app.library else {
        panic!()
    };
    let e = lib.find("Pepsi").unwrap();
    let take = e.take_dir(&e.takes[0]);
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(take.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!((m.bph, m.lift), (Some(28800), Some(50.0)));
    assert_eq!(m.recordings[0].position.as_deref(), Some("CL"));
    let _ = std::fs::remove_dir_all(&base);
}

/// One part of a take of several, opened alone, is kept in a watch
/// alone, with what is on show; a take of one part goes in whole.
#[test]
fn one_part_of_a_take_is_kept_alone() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-part-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let take = base.join("outside").join("run");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(take.join("session.json"), "{}").unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let part = |n: usize| {
        let p = take.join(format!("run_part{n:02}.wav"));
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        for _ in 0..8000 {
            w.write_sample(0i16).unwrap();
        }
        w.finalize().unwrap();
        p
    };
    let first = part(1);
    let mut app = synthetic(5.0, 0.0);
    app.use_library(Some(root.clone()));
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = first.display().to_string();
    // Alone in its folder, the take goes in whole.
    app.keep_into(&pepsi);
    assert!(
        matches!(&app.watches_view.take_ask, Some(watches::Ask::Add { from, .. }) if *from == take),
        "{:?}",
        app.watches_view.take_ask
    );
    app.watches_view.take_ask = None;
    // One of two: it goes in alone, asked as a recording.
    part(2);
    app.keep_into(&pepsi);
    assert!(
        app.watches_view.take_ask.is_none(),
        "{:?}",
        app.watches_view.take_ask
    );
    let shown = app.bench.keeping.open_ask.as_ref().map(|a| a.path.clone());
    assert!(shown.is_none() || shown == Some(first.clone()), "{shown:?}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_recording_on_show_is_kept_in_a_new_watch_with_its_charts() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let lone = base.join("outside").join("meteorite_DU.wav");
    std::fs::create_dir_all(lone.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&lone, spec).unwrap();
    for _ in 0..8000 {
        w.write_sample(0i16).unwrap();
    }
    w.finalize().unwrap();
    // A recording opened from outside the watches, its readings on show.
    let mut app = synthetic(5.0, 0.0);
    app.use_library(Some(root.clone()));
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = lone.display().to_string();
    let shown = (
        app.bench.results.trend.len(),
        app.bench.take.bph,
        app.bench.take.lift_deg,
        app.bench.take.watch.clone(),
    );
    assert!(shown.0 > 0);
    assert_eq!(app.addable_take(), Some(lone.clone()));

    // Keep in a Watch… > New Watch…, filled in, then Done.
    app.keep_in_new_watch();
    let f = app.watches_view.watch_form.as_mut().unwrap();
    f.watch.name = "Meteorite".into();
    f.watch.bph = Some(21600);
    f.watch.lift = Some(50.0);
    app.save_watch_form();
    assert!(app.watches_view.watch_form.is_none() && !app.bench.keeping.keep_after_form);
    // The readings on show keep the settings they were measured with.
    assert_eq!(
        (
            app.bench.results.trend.len(),
            app.bench.take.bph,
            app.bench.take.lift_deg,
            app.bench.take.watch.clone()
        ),
        shown
    );
    let id = app.open_watch().unwrap().watch.id.clone();
    // Then it goes into the new watch, asking only what neither says.
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut text = String::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| app.open_ask_dialog(ctx));
        text = format!("{:?}", out.shapes);
    }
    assert!(
        text.contains("Keep \\\"meteorite_DU.wav\\\" in a Watch"),
        "{text}"
    );
    assert!(
        text.contains("Started") && !text.contains("Just Open It"),
        "{text}"
    );
    let mut a = app
        .bench
        .keeping
        .open_ask
        .take()
        .expect("asked what is missing");
    assert!(a.add && !a.new_watch && a.watch.as_deref() == Some(id.as_str()));
    a.started = "2026-10-23 10:50".into();
    let need = app.open_need(&a);
    app.answer_open_ask(a, need);
    let Ok(Some(lib)) = &app.library else {
        panic!()
    };
    let e = lib.find("Meteorite").unwrap();
    assert_eq!(e.takes.len(), 1);
    let take = e.take_dir(&e.takes[0]);
    assert!(take.join("meteorite_DU.wav").is_file() && lone.is_file());
    assert!(Path::new(&app.bench.keeping.opened_path).starts_with(&root));
    assert_eq!(app.addable_take(), None);

    // File > New Session lets go of the recording: a new take follows.
    app.new_session();
    assert!(
        app.bench.recording.input == Input::Microphone && app.bench.keeping.opened_path.is_empty()
    );
    assert_eq!(app.status_words(), "New Take · Meteorite · Not Started");
    // And the watch's settings apply to it (set up as New Take does,
    // without opening a real input).
    app.take_setup();
    assert_eq!(
        (
            app.bench.take.watch.as_str(),
            app.bench.take.bph,
            app.bench.take.lift_deg
        ),
        ("Meteorite", Some(21600), 50.0)
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn quick_listen_keeps_its_take_in_unsorted_until_filed() {
    let base = std::env::temp_dir().join(format!("tg-app-quick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    assert_eq!(app.bench.take.watch, "Pepsi");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let pane = |ctx: &egui::Context, app: &mut TimegrapherApp| {
        let mut all = String::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::Watch);
                    app.watch_pane(ui);
                });
            });
            all = format!("{:?} {:?}", out.shapes, theme::tools_drawn(ctx));
        }
        all
    };
    // A session with 20 s of sound not yet saved, paused.
    let record = |app: &mut TimegrapherApp, scratch: &Path| {
        app.bench.session.listen();
        let info = app.info("", 48000, 16);
        let mut r = Recorder::start(scratch, info).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 20],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        app.bench.session.recorder = Some(r);
        app.bench.session.set_state(session::State::Paused {
            since: Instant::now(),
        });
    };
    record(&mut app, &base.join("unsaved-1"));
    assert!(!app.quick_listen_ready(false));
    assert!(matches!(app.confirm, Some(Confirm::QuickListen)));
    assert!(
        !app.bench.recording.quick_listen && app.watches_view.watch_open.is_some(),
        "nothing yet"
    );
    // Answered (no input is opened here: the test touches no device).
    app.confirm = None;
    assert!(app.quick_listen_ready(true));
    assert!(
        app.bench.session.recorder.is_none(),
        "the unsaved session went"
    );
    assert!(
        app.bench.recording.quick_listen
            && app.watches_view.unsorted_open
            && app.watches_view.watch_open.is_none()
    );
    assert_eq!(app.bench.take.watch, "");
    assert!(!app.running());
    // The list, Unsorted Takes marked; its row shows its takes.
    assert!(app.list_shown());
    let drawn = pane(&ctx, &mut app);
    for t in ["Unsorted Takes", "Quick Listen, no watch", "Pepsi"] {
        assert!(drawn.contains(t), "{t}: {drawn}");
    }
    app.watches_view.list_for = None;
    let drawn = pane(&ctx, &mut app);
    for t in ["Unsorted Takes", "No takes here", "Takes"] {
        assert!(drawn.contains(t), "{t}: {drawn}");
    }

    // Stop keeps nothing; Save… saves the take into Unsorted, and a
    // Stop after that adds the sound since to it.
    record(&mut app, &base.join("unsaved-2"));
    app.stop_listening();
    app.wait_for_save();
    let unsorted = root.join(library::UNSORTED).join(library::TAKES);
    let none = std::fs::read_dir(&unsorted).map_or(0, |d| d.count());
    assert_eq!(none, 0, "a Quick Listen take isn't kept at Stop");
    // Nor asked about: it goes without a question unless saved.
    assert!(!app.needs_save_confirmation());
    assert!(app.quick_unsaved());
    // The Listen card's Save offers Unsorted Takes until it is saved.
    assert!(app.saves_into_unsorted());
    app.save_again();
    app.wait_for_save();
    let saved: Vec<PathBuf> = std::fs::read_dir(&unsorted)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert_eq!(app.bench.session.saved_to(), Some(saved[0].as_path()));
    assert!(!app.saves_into_unsorted());
    assert!(!app.needs_save_confirmation());
    app.stop_listening();
    app.wait_for_save();
    assert_eq!(std::fs::read_dir(&unsorted).unwrap().count(), 1);
    let name = file_name(&saved[0]);
    let drawn = pane(&ctx, &mut app);
    let row = watches::started_words(&app.open_group().unwrap().takes[0]);
    assert!(drawn.contains(&row), "{row}: {drawn}");

    // The list shows Unsorted at its top, with Quick Listen.
    app.watches_view.unsorted_open = false;
    let drawn = pane(&ctx, &mut app);
    for t in ["Unsorted Takes", "Quick Listen, no watch · 1 take", "Pepsi"] {
        assert!(drawn.contains(t), "{t}: {drawn}");
    }
    app.watches_view.unsorted_open = true;
    let e = app.open_group().unwrap();
    assert!(e.watch.id.is_empty() && e.takes.len() == 1);

    // Filed under Pepsi while stopped: Save Again follows it there.
    app.watches_view.take_readings.wait();
    app.move_take(&saved[0], &pepsi);
    let filed = root.join("Pepsi").join(library::TAKES).join(&name);
    assert!(filed.join(MANIFEST).is_file() && !saved[0].exists());
    assert!(app
        .message
        .as_ref()
        .is_some_and(|(m, _)| m.contains("Filed") && m.contains("Pepsi")));
    assert_eq!(app.bench.session.saved_to(), Some(filed.as_path()));
    // The Bench and Watches go with it to Pepsi (#1978): Unsorted is left
    // empty, and Pepsi shows the take.
    assert_eq!(app.bench.take.watch, "Pepsi");
    let e = app.open_group().unwrap();
    assert_eq!(e.watch.name, "Pepsi");
    assert!(
        e.takes.iter().any(|t| e.take_dir(t) == filed),
        "{:?}",
        e.takes
    );
    // Deleted while the stopped session is saved into it: the session
    // lets go of it first, rather than refusing.
    app.answer_take_ask(watches::Ask::Delete {
        take: filed.clone(),
        bytes: 0,
    });
    assert!(!filed.exists(), "{:?}", app.message);
    assert_eq!(app.bench.session.saved_to(), None);

    // Unsorted Takes shows its takes at once, not a list left over.
    app.watches_view.list_for = Some(watches_view::Picked::UNSORTED);
    app.pick_unsorted();
    assert!(!app.list_shown());

    // Picking a watch ends Quick Listen: Save… saves into the watch.
    app.watches_view.list_for = Some(watches_view::Picked::UNSORTED);
    app.pick_watch(&pepsi);
    assert!(!app.bench.recording.quick_listen && !app.watches_view.unsorted_open);
    assert!(app.watches_view.list_for.is_none());
    assert_eq!(
        app.watch_takes_dir(),
        Some(root.join("Pepsi").join(library::TAKES))
    );
    // Nothing is asked, so its name promises no question (#3505).
    let save = |app: &TimegrapherApp| app.menu_name(menus::MenuCommand::Save);
    assert_eq!(save(&app), Some("Save"));
    assert_eq!(app.save_as_off_hint(), "Save once first");
    app.watches_view.watch_open = None;
    assert_eq!(app.watch_takes_dir(), None, "no watch: Save… asks where");
    assert_eq!(save(&app), Some("Save…"));
    app.bench.recording.quick_listen = true;
    assert_eq!(save(&app), Some("Save"), "into Unsorted");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take kept at Stop, then moved to another watch while stopped: the
/// Bench names that watch, and the take is still saved, so the status bar
/// says "Saved" and Listen asks nothing; an edit made after still shows
/// as unsaved (#3043).
#[test]
fn a_saved_take_moved_to_another_watch_is_still_saved() {
    let base = std::env::temp_dir().join(format!("tg-app-3043-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("YM42")).unwrap();
    lib.add(&library::Watch::new("Other")).unwrap();
    let id = |name: &str| lib.find(name).unwrap().watch.id.clone();
    let (ym42, other) = (id("YM42"), id("Other"));
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&ym42);
    // 20 s of sound as a run would keep it (no device is opened).
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    // Stopped as a run's Stop leaves it (no device to release here).
    app.bench.session.pause(20.0).unwrap().unwrap();
    app.stop_listening();
    app.wait_for_save();
    app.poll();
    assert!(app.bench.session.paused() && !app.streams());
    let state = |app: &TimegrapherApp| {
        let r = app.bench.session.recorder.as_ref().expect("the recorder");
        app.recording_state(r, &theme::LIGHT).0
    };
    let kept = app
        .bench
        .session
        .saved_to()
        .expect("kept at Stop")
        .to_path_buf();
    assert_eq!(state(&app), "Saved");
    assert!(!app.needs_save_confirmation());

    app.watches_view.take_readings.wait();
    app.move_take(&kept, &other);
    app.poll();
    let moved = root
        .join("Other")
        .join(library::TAKES)
        .join(file_name(&kept));
    assert_eq!(app.bench.session.saved_to(), Some(moved.as_path()));
    assert_eq!(app.bench.take.watch, "Other");
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(moved.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(m.watch.as_deref(), Some("Other"));
    assert_eq!(state(&app), "Saved", "{:?}", app.message);
    assert!(
        !app.metadata_unsaved(),
        "nothing was changed after the move"
    );
    assert!(!app.needs_save_confirmation(), "Listen asks nothing");

    // An edit after the move still shows as unsaved.
    app.bench.take.calibre = "Another".into();
    assert_eq!(state(&app), "Settings not saved");
    assert!(app.needs_save_confirmation());
    // Moved back with that edit unsaved: the move saves only the watch,
    // so the edit still shows.
    app.watches_view.take_readings.wait();
    app.move_take(&moved, &ym42);
    app.poll();
    assert_eq!(app.bench.take.watch, "YM42");
    assert_eq!(state(&app), "Settings not saved");
    app.bench.take.calibre = String::new();
    assert_eq!(state(&app), "Saved");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of the watch picked is saved into it at Stop; New Take asks
/// before unsaved sound goes; Keep in a Watch… saves a Quick Listen
/// take into the watch picked from its menu.
#[test]
fn a_watchs_take_is_kept_at_stop_and_quick_listen_is_kept_in_a_watch() {
    let base = std::env::temp_dir().join(format!("tg-app-new-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let takes = root.join("Pepsi").join(library::TAKES);
    let count = || std::fs::read_dir(&takes).map_or(0, |d| d.count());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    // 20 s of sound as a run would keep it (no device is opened).
    let record = |app: &mut TimegrapherApp, scratch: &Path| {
        app.bench.session.listen();
        let info = app.info("", 48000, 16);
        let mut r = Recorder::start(scratch, info).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 20],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        app.bench.session.recorder = Some(r);
    };
    app.pick_watch(&pepsi);
    record(&mut app, &base.join("unsaved-1"));
    app.stop_listening();
    app.wait_for_save();
    assert_eq!(count(), 1, "kept in the watch at Stop");
    assert!(!app.needs_save_confirmation());

    // Quick Listen: nothing kept at Stop, and nothing asked: a new take
    // lets it go.
    app.confirm = None;
    assert!(app.quick_listen_ready(true));
    record(&mut app, &base.join("unsaved-2"));
    app.stop_listening();
    app.wait_for_save();
    assert_eq!(count(), 1);
    assert!(!app.needs_save_confirmation() && app.quick_unsaved());
    assert!(
        app.bench.session.recorder.is_some(),
        "until something replaces it"
    );
    // Keep in a Watch… saves it into Pepsi, as a take of Pepsi.
    app.keep_in_watch(&pepsi);
    app.wait_for_save();
    assert_eq!(count(), 2);
    assert!(
        !app.bench.recording.quick_listen
            && app.watches_view.watch_open.as_deref() == Some(pepsi.as_str())
    );
    assert_eq!(app.bench.take.watch, "Pepsi");
    assert!(!app.needs_save_confirmation());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen take kept in a watch is saved with the watch's
/// calibre, lift angle and beat rate; a take an older app kept there
/// without them opens with the watch's.
#[test]
fn a_take_kept_in_a_watch_takes_the_watchs_calibre() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-cal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let mut diver = library::Watch::new("Diver");
    diver.calibre = Some(c.calibre.clone());
    diver.lift = Some(55.0);
    lib.add(&diver).unwrap();
    let id = lib.find("Diver").unwrap().watch.id.clone();
    drop(lib);
    let takes = root.join("Diver").join(library::TAKES);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    assert!(app.quick_listen_ready(true));
    assert!(app.bench.take.calibre.is_empty() && app.bench.take.bph.is_none());
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.stop_listening();
    app.wait_for_save();
    app.keep_in_watch(&id);
    app.wait_for_save();
    let take = std::fs::read_dir(&takes)
        .unwrap()
        .next()
        .expect("a take in the watch")
        .unwrap()
        .path();
    let (m, _) = read_manifest(&take).unwrap().expect("its session file");
    assert_eq!(m.calibre.as_deref(), Some(c.calibre.as_str()));
    // The calibre's lift angle over the watch's own, where it gives one.
    let lift = c.lift_angle_deg.expect("the table gives the 2824-2's lift");
    assert_ne!(lift, 55.0);
    assert_eq!(m.lift, Some(lift));
    assert_eq!(m.bph, c.bph);
    drop(app);

    // One kept without them opens with the watch's.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let bare = Manifest {
        lift: Some(DEFAULT_LIFT_DEG),
        ..Default::default()
    };
    app.apply_manifest(&bare, &[], None);
    app.watch_fills_in(&take, &bare);
    assert_eq!(app.bench.take.calibre, c.calibre);
    assert_eq!(app.bench.take.lift_deg, lift);
    assert_eq!(app.bench.take.bph, c.bph);
    // A take outside the library keeps what its file says.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.apply_manifest(&bare, &[], None);
    app.watch_fills_in(&base.join("elsewhere"), &bare);
    assert!(app.bench.take.calibre.is_empty() && app.bench.take.bph.is_none());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch's takes are kept as their analysis alone, moved
/// and deleted from the Watches view, and a take from outside is added
/// to a watch; the recording opened follows a take that moves.
#[test]
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn a_watchs_takes_are_kept_moved_deleted_and_added() {
    let base = std::env::temp_dir().join(format!("tg-app-take-ops-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let a = lib.add(&library::Watch::new("Pepsi")).unwrap();
    // Daytona has its own lift and beat rate: a take kept as its analysis
    // alone, moved there, keeps those it was measured with (#1283).
    let mut daytona = library::Watch::new("Daytona");
    daytona.lift = Some(49.0);
    daytona.bph = Some(21600);
    lib.add(&daytona).unwrap();
    drop(lib);
    // A take with its sound, as the app saves one.
    let take_at = |dir: &Path| {
        std::fs::create_dir_all(dir).unwrap();
        let audio = generate(
            &SynthConfig {
                duration_s: 40.0,
                rate_s_per_day: 4.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        timegrapher_core::audio::write_wav(&dir.join("take_part01-001.wav"), &audio).unwrap();
        std::fs::write(
            dir.join(MANIFEST),
            "# kept as written\nwatch = \"Pepsi\"\nbph = 28800\nlift = 52\n\n[[recording]]\nfile = \".\"\n\
             position = \"DU\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("session.json"),
            r#"{"started_utc":"2026-10-20T17:00:00Z","duration_s":40.0}"#,
        )
        .unwrap();
    };
    let take = a.join(library::TAKES).join("2026-10-20 10.00 Dial Up");
    take_at(&take);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let pepsi = app
        .library
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .find("Pepsi")
        .unwrap();
    let daytona_id = app
        .library
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .find("Daytona")
        .unwrap()
        .watch
        .id
        .clone();
    let pepsi_id = pepsi.watch.id.clone();
    app.pick_watch(&pepsi_id);

    // Keep Analysis Only: the sound goes only once the analysis is in place.
    app.watches_view.take_readings.wait();
    let before = folder_size(&take);
    app.start_take_keep(take.clone());
    // Only the person ends it: a move waiting for the take is dropped (#3311).
    assert!(app.take_refusal(&take, false).is_some_and(|r| !r.ends));
    let t = Instant::now();
    while app.bench.keeping.take_keep.is_some() && t.elapsed().as_secs() < 120 {
        app.poll_take_keep();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(app.bench.keeping.take_keep.is_none(), "it finished");
    assert!(analysis_take::is_analysis_only(&take), "{:?}", app.message);
    // Its size now and before, whichever is larger (#3046).
    let sizes = format!(
        "It now uses {} (was {}).",
        size_text(folder_size(&take)),
        size_text(before)
    );
    let said = &app.message.as_ref().unwrap().0;
    assert!(said.ends_with(&sizes), "{said}");
    assert!(!take.join("take_part01-001.wav").exists());
    let toml = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    assert!(
        toml.contains("# kept as written") && toml.contains("audio = false"),
        "{toml}"
    );
    assert!(take.join("session.json").is_file());
    let e = app.open_watch().unwrap();
    assert!(!e.takes[0].audio && !e.takes[0].incomplete);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.watch_side(ui));
    });
    assert!(format!("{:?}", out.shapes).contains("Analysis Only"));
    // A click picks the take without opening it.
    app.take_action(Some(watches::TakeAction::Pick(take.clone())));
    assert_eq!(app.bench.keeping.take_picked.as_ref(), Some(&take));
    assert!(app.bench.recording.batch.is_none() && app.bench.recording.live.is_none());
    // Its opened analysis reads back.
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    assert!(app.bench.recording.batch.is_some());
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        app.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some());
    assert_eq!(app.take_on_show().as_ref(), Some(&take));
    // Opened again while on show, it is not read again.
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    assert!(app.bench.recording.batch.is_none());

    let name = file_name(&take);

    // Moved to Daytona, then deleted there.
    app.watches_view.take_readings.wait();
    app.move_take(&take, &daytona_id);
    let d = root.join("Daytona").join(library::TAKES).join(&name);
    assert!(d.is_dir() && !take.exists());
    assert_eq!(Path::new(&app.bench.keeping.opened_path), d);
    // On show, it is Daytona's now: the Bench's card and the status line
    // name it (#1280).
    assert_eq!(
        app.watches_view.watch_open.as_deref(),
        Some(daytona_id.as_str())
    );
    assert_eq!(app.bench.take.watch, "Daytona");
    assert!(
        app.status_words().contains("· Daytona ·"),
        "{}",
        app.status_words()
    );
    // Its session file names Daytona too, and, its sound gone, keeps the
    // lift and beat rate it was measured with (#1283).
    let toml = std::fs::read_to_string(d.join(MANIFEST)).unwrap();
    assert!(
        toml.contains("watch = \"Daytona\"")
            && !toml.contains("Pepsi")
            && toml.contains("# kept as written")
            && toml.contains("bph = 28800")
            && toml.contains("lift = 52"),
        "{toml}"
    );
    app.answer_take_ask(watches::Ask::Delete {
        take: d.clone(),
        bytes: 0,
    });
    assert!(!d.exists());
    // The take was on show: the window is empty again, as at the start.
    assert!(app.bench.recording.live.is_none() && app.bench.keeping.opened_path.is_empty());
    assert!(app.take_on_show().is_none());
    // Set for Daytona's next take, as Listen sets it: its calibre, lift
    // and beat rate on the card, and no Quick Listen in the status (#1981).
    let w = app.open_watch().unwrap().watch.clone();
    assert_eq!(
        (
            app.bench.take.watch.as_str(),
            app.bench.recording.quick_listen
        ),
        ("Daytona", false)
    );
    assert_eq!(
        app.bench.take.calibre,
        w.calibre.clone().unwrap_or_default()
    );
    let lift = app.cal.lift(&app.bench.take.calibre).or(w.lift);
    let bph = app.cal.bph(&app.bench.take.calibre).or(w.bph);
    assert_eq!(
        (app.bench.take.lift_deg, app.bench.take.bph),
        (lift.unwrap_or(DEFAULT_LIFT_DEG), bph)
    );
    assert!(
        !app.status_words().contains("Quick Listen"),
        "{}",
        app.status_words()
    );

    // A take from outside, opened, is added by a move.
    let outside = base.join("From a USB Stick");
    take_at(&outside);
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = outside.display().to_string();
    assert_eq!(app.addable_take(), Some(outside.clone()));
    // Not while another copy of the app holds the Watches folder (Vernon
    // on #2857).
    if let Ok(Some(l)) = &mut app.library {
        l.read_only = Some("Another copy of the app has it open".into());
    }
    assert_eq!(app.addable_take(), None);
    if let Ok(Some(l)) = &mut app.library {
        l.read_only = None;
    }
    app.answer_take_ask(watches::Ask::Add {
        from: outside.clone(),
        watch: Some(pepsi_id.clone()),
        keep_original: false,
    });
    let added = a.join(library::TAKES).join("From a USB Stick");
    assert!(added.join("take_part01-001.wav").is_file() && !outside.exists());
    assert_eq!(Path::new(&app.bench.keeping.opened_path), added);
    assert_eq!(app.addable_take(), None);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The take on show, filed from Unsorted Takes under a watch: the Bench
/// leaves Unsorted Takes for that watch and the status line names it
/// (#1280).
#[test]
fn the_take_on_show_filed_from_unsorted_takes_the_bench_to_its_watch() {
    let base = std::env::temp_dir().join(format!("tg-app-file-shown-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    let take = lib.unsorted_dir().unwrap().join("2026-10-20 10.00 Dial Up");
    drop(lib);
    std::fs::create_dir_all(&take).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "bph = 28800\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_unsorted();
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        app.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(app.take_on_show().as_ref(), Some(&take));
    assert!(app.watches_view.unsorted_open && app.watches_view.watch_open.is_none());

    app.watches_view.take_readings.wait();
    app.move_take(&take, &pepsi);
    assert!(!app.watches_view.unsorted_open);
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert_eq!(app.bench.take.watch, "Pepsi");
    assert!(
        app.status_words().contains("· Pepsi ·"),
        "{}",
        app.status_words()
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen kept in Unsorted Takes, still on the Bench, filed under
/// a watch: the Bench and the status line follow it to that watch, and it
/// is read again with the watch's lift (#1978).
#[test]
fn a_quick_listen_kept_then_filed_takes_the_bench_to_its_watch() {
    let (mut app, base) = super::tests::save_failure_fixture("file-kept");
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut ym = library::Watch::new("Yacht-Master 42");
    ym.lift = Some(55.0);
    lib.add(&ym).unwrap();
    let id = lib.find("Yacht-Master 42").unwrap().watch.id.clone();
    let unsorted = lib.unsorted_dir().unwrap();
    drop(lib);
    app.use_library(Some(root.clone()));
    app.pick_unsorted();
    for at in 2..12 {
        super::tests::append_save_test_second(&mut app, at);
    }
    app.save_into(&unsorted);
    app.wait_for_save();
    let kept = app.bench.session.saved_to().expect("kept").to_path_buf();
    assert!(app.take_on_show().is_none(), "the session's own take");
    app.watches_view.take_readings.wait();
    app.move_take(&kept, &id);
    assert!(!app.watches_view.unsorted_open, "{:?}", app.message);
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(id.as_str()));
    assert_eq!(app.bench.take.watch, "Yacht-Master 42");
    assert!(
        app.status_words().contains("Yacht-Master 42") && !app.status_words().contains("No watch"),
        "{}",
        app.status_words()
    );
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        app.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        app.bench.take.lift_deg, 55.0,
        "read again with its watch's lift"
    );
    // The status line names the take by its folder, not New Take
    // (Walter on #1999).
    let name = file_name(&kept);
    assert!(
        app.status_words().contains(&name) && !app.status_words().contains("New Take"),
        "{}",
        app.status_words()
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take moved to a watch takes the calibre, lift angle and beat rate
/// that watch has set, the calibre's own where the table gives them, and
/// is read again with them when it is on show; what the watch leaves
/// unset stays as recorded (#1283, Peter's call).
#[test]
fn a_moved_take_takes_its_new_watchs_settings() {
    let base = std::env::temp_dir().join(format!("tg-app-move-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let pepsi = lib.add(&library::Watch::new("Pepsi")).unwrap();
    let mut eta = library::Watch::new("Explorer");
    eta.calibre = Some("ETA 2824-2".into());
    lib.add(&eta).unwrap();
    let mut own = library::Watch::new("Own");
    own.lift = Some(49.0);
    own.bph = Some(21600);
    lib.add(&own).unwrap();
    let id = |name: &str| lib.find(name).unwrap().watch.id.clone();
    let (eta_id, own_id) = (id("Explorer"), id("Own"));
    drop(lib);
    let take = pepsi.join(library::TAKES).join("2026-10-20 10.00 Dial Up");
    std::fs::create_dir_all(&take).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "# kept as written\nwatch = \"Pepsi\"\ncalibre = \"Old\"\nbph = 28800\nlift = 52\n\
         lift_known = false\n\n[wheels]\nthird = 450.0\n\n[[recording]]\nfile = \".\"\n\
         position = \"DU\"\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let open = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    open(&mut app);
    assert_eq!(app.bench.take.lift_deg, 52.0);

    // Into a watch of a calibre the table knows: its lift and beat rate.
    app.watches_view.take_readings.wait();
    app.move_take(&take, &eta_id);
    let at = root
        .join("Explorer")
        .join(library::TAKES)
        .join(file_name(&take));
    let (lift, bph) = (
        app.cal.lift("ETA 2824-2").unwrap(),
        app.cal.bph("ETA 2824-2").unwrap(),
    );
    let m: Manifest = toml::from_str(&std::fs::read_to_string(at.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(m.watch.as_deref(), Some("Explorer"));
    assert_eq!(m.calibre.as_deref(), Some("ETA 2824-2"));
    assert_eq!(
        (m.lift, m.lift_known, m.bph),
        (Some(lift), Some(true), Some(bph))
    );
    assert!(m.wheels.is_empty(), "the old calibre's wheels go with it");
    assert!(std::fs::read_to_string(at.join(MANIFEST))
        .unwrap()
        .contains("# kept as written"));
    // On show, it is read again with them.
    assert!(app.bench.recording.batch.is_some(), "read again");
    open(&mut app);
    assert_eq!(app.take_on_show().as_ref(), Some(&at));
    assert_eq!(app.bench.take.lift_deg, lift);

    // Into a watch of its own lift and beat rate and no calibre: those
    // two, and the calibre stays.
    app.watches_view.take_readings.wait();
    app.move_take(&at, &own_id);
    let at = root.join("Own").join(library::TAKES).join(file_name(&take));
    let m: Manifest = toml::from_str(&std::fs::read_to_string(at.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(m.watch.as_deref(), Some("Own"));
    assert_eq!(m.calibre.as_deref(), Some("ETA 2824-2"));
    assert_eq!((m.lift, m.bph), (Some(49.0), Some(21600)));
    open(&mut app);
    assert_eq!(app.bench.take.lift_deg, 49.0);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take on show moved to a wrong watch and back, or on to Unsorted
/// Takes, is read again as it was recorded, not with the wrong watch's
/// calibre, lift angle and beat rate (#4268); so is one with a mask not
/// saved yet, which stays.
#[test]
fn a_take_moved_by_mistake_and_back_is_read_as_recorded() {
    let base = std::env::temp_dir().join(format!("tg-app-move-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let tank = lib.add(&library::Watch::new("Tank")).unwrap();
    let mut wrong = library::Watch::new("Wrong");
    wrong.calibre = Some("Rolex 3235".into());
    lib.add(&wrong).unwrap();
    let mut slim = library::Watch::new("Slim");
    slim.lift = Some(41.0);
    lib.add(&slim).unwrap();
    let id = |name: &str| lib.find(name).unwrap().watch.id.clone();
    let (tank_id, wrong_id, slim_id) = (id("Tank"), id("Wrong"), id("Slim"));
    drop(lib);
    let take = tank.join(library::TAKES).join("a take");
    let mut app = super::tests::opened_recording(&take, "take_part01-001.wav", 20.0);
    std::fs::write(
        take.join(MANIFEST),
        "watch = \"Tank\"\nlift = 52.0\nlift_known = false\n\n[[recording]]\nfile = \".\"\n\
         position = \"DU\"\n",
    )
    .unwrap();
    std::fs::write(
        take.join(timegrapher_core::take::RECORD),
        r#"{"watch": "Tank", "lift_deg": 52.0, "bph": null, "first_position": "DU"}"#,
    )
    .unwrap();
    app.use_library(Some(root.clone()));
    let read = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        app.watches_view.take_readings.wait();
        let take = &app.bench.take;
        let known = app.lift_known();
        (take.calibre.clone(), take.lift_deg, known, take.bph)
    };
    // Read again: its files were written since.
    app.open_recording(&take, true);
    let first = read(&mut app);
    assert_eq!(first, (String::new(), 52.0, false, None));
    let wrongs = ("Rolex 3235".to_string(), 55.0, true, Some(28_800));
    for (back, mask) in [(&tank_id[..], false), ("", false), (&tank_id[..], true)] {
        let on_show = app.take_on_show().unwrap();
        app.move_take(&on_show, &wrong_id);
        assert_eq!(read(&mut app), wrongs, "{back}");
        if mask {
            app.set_masked(vec![(5.0, 6.0)]);
            assert!(app.marks_unsaved());
        }
        let on_show = app.take_on_show().unwrap();
        app.move_take(&on_show, back);
        assert_eq!(read(&mut app), first, "{back} {mask}");
        assert_eq!(app.marks_unsaved(), mask);
    }
    // With Auto's guess for its file's beat rate: on Auto still, in a watch
    // with a lift angle alone.
    let on_show = app.take_on_show().unwrap();
    let file = on_show.join(MANIFEST);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("bph = 28800\n{text}")).unwrap();
    app.move_take(&on_show, &slim_id);
    assert_eq!(read(&mut app), (String::new(), 41.0, true, None));
    assert!(app.marks_unsaved());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose lift its session file says wasn't known, moved to a
/// watch of that same lift: the lift is the watch's now, so known, and
/// the take is read again (#1283).
#[test]
fn a_moved_takes_lift_becomes_known_from_its_watch() {
    let cal = crate::calibre_ui::Calibres::open(None);
    let mut w = library::Watch::new("Own");
    w.lift = Some(52.0);
    let mut doc: toml_edit::DocumentMut = "lift = 52\nlift_known = false\n".parse().unwrap();
    assert!(library::settings_of(&mut doc, &w, &cal.user));
    assert_eq!(doc.get("lift_known").and_then(|i| i.as_bool()), Some(true));
    // Already so: nothing changes, and nothing is read again.
    assert!(!library::settings_of(&mut doc, &w, &cal.user));
}

/// A watch whose calibre's rate, or its own, is outside 12,000 to 72,000
/// bph files a take with no `bph`, so the take opens on Auto (#2224).
#[test]
fn a_watch_rate_outside_the_range_files_a_take_on_auto() {
    let cal = crate::calibre_ui::Calibres::open(None);
    let mut iwc = library::Watch::new("IWC");
    iwc.calibre = Some("IWC 9520".into());
    let mut own = library::Watch::new("Own");
    own.bph = Some(10_800);
    for w in [&iwc, &own] {
        assert_eq!(cal.watch_bph(w), None, "{}", w.name);
        let mut doc = toml_edit::DocumentMut::new();
        library::settings_of(&mut doc, w, &cal.user);
        assert!(doc.get("bph").is_none(), "{}: {doc}", w.name);
    }
    assert_eq!(cal.bph("IWC 9520"), None);
    assert_eq!(cal.bph("IWC 9520 (18,000 bph, 40°)"), Some(18_000));
}

/// A recording opened from outside the Watches folder stays on show, as
/// it was measured, when a watch is picked in Watches, picked on the
/// Watch line, or added: to be kept in it next (#1966).
#[test]
fn picking_or_adding_a_watch_keeps_a_recording_opened_from_outside() {
    let base = std::env::temp_dir().join(format!("tg-app-pick-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let file = base.join("outside").join("old take.wav");
    let mut app = super::tests::opened_recording(file.parent().unwrap(), "old take.wav", 20.0);
    app.use_library(Some(root.clone()));
    app.change_position(Position::DialDown);
    let shown = app.take_on_show().expect("on show");
    assert!(app.shown_outside_watches());
    // Picked in Watches.
    app.pick_watch(&pepsi);
    assert_eq!(app.take_on_show(), Some(shown.clone()));
    assert!(app.bench.recording.live.is_some());
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    // Picked on the Watch line: nothing asked, nothing put away, and the
    // position stays.
    drop(app);
    let mut app = super::tests::opened_recording(file.parent().unwrap(), "old take.wav", 20.0);
    app.use_library(Some(root.clone()));
    app.change_position(Position::DialDown);
    app.line_pick(Some(pepsi.clone()), false);
    assert!(app.confirm.is_none());
    assert_eq!(app.take_on_show(), Some(shown.clone()));
    assert_eq!(app.bench.take.position, Position::DialDown);
    // Added with New Watch…: picked, and the take stays.
    let Ok(Some(lib)) = &mut app.library else {
        panic!("no library");
    };
    lib.add(&library::Watch::new("DayDate 36")).unwrap();
    let daydate = lib.find("DayDate 36").unwrap().watch.id.clone();
    app.pick_watch(&daydate);
    assert_eq!(app.take_on_show(), Some(shown));
    assert_eq!(
        app.watches_view.watch_open.as_deref(),
        Some(daydate.as_str())
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Picking another watch in the Watches list with a take on show: the
/// take is put away, as Unsorted Takes and the Watch line do, so the
/// Bench never names a watch the take isn't in; picking its own watch
/// keeps it, and marks not yet saved are asked about first (#1303).
#[test]
fn picking_another_watch_puts_the_take_on_show_away() {
    let base = std::env::temp_dir().join(format!("tg-app-pick-away-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let pepsi = lib.add(&library::Watch::new("Pepsi")).unwrap();
    lib.add(&library::Watch::new("Daytona")).unwrap();
    let id = |name: &str| lib.find(name).unwrap().watch.id.clone();
    let (pepsi_id, daytona_id) = (id("Pepsi"), id("Daytona"));
    drop(lib);
    let take = pepsi.join(library::TAKES).join("2026-10-20 10.00 Dial Up");
    std::fs::create_dir_all(&take).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "watch = \"Pepsi\"\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let open = |app: &mut TimegrapherApp| {
        app.pick_watch(&pepsi_id);
        app.take_action(Some(watches::TakeAction::Open(take.clone())));
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(app.take_on_show().as_ref(), Some(&take));
    };
    // Its own watch: it stays.
    open(&mut app);
    app.pick_watch(&pepsi_id);
    assert_eq!(app.take_on_show().as_ref(), Some(&take));
    // Another: it is put away, and the Bench names the one picked.
    app.pick_watch(&daytona_id);
    assert!(app.take_on_show().is_none() && app.bench.recording.live.is_none());
    assert_eq!(app.bench.take.watch, "Daytona");
    assert!(
        app.status_words().contains("Daytona"),
        "{}",
        app.status_words()
    );
    // With its marks not yet saved, they are asked about first, as the
    // Watch line asks; until then the take and its own watch stay named.
    open(&mut app);
    app.bench.take.brush = Some(Position::DialDown);
    app.paint_position(0.0, 5.0);
    assert!(app.needs_save_confirmation());
    // Its own watch: nothing to ask, and it stays.
    app.pick_watch(&pepsi_id);
    assert!(app.confirm.is_none());
    assert_eq!(app.take_on_show().as_ref(), Some(&take));
    app.pick_watch(&daytona_id);
    assert!(matches!(&app.confirm, Some(Confirm::PickWatch(Some(i))) if *i == daytona_id));
    assert_eq!(app.take_on_show().as_ref(), Some(&take));
    assert_eq!(
        app.watches_view.watch_open.as_deref(),
        Some(pepsi_id.as_str())
    );
    assert!(
        app.status_words().contains("Pepsi") && !app.status_words().contains("Daytona"),
        "{}",
        app.status_words()
    );
    // Don't Save: it goes, and Daytona is picked.
    app.confirm = None;
    app.line_pick(Some(daytona_id.clone()), true);
    assert!(app.take_on_show().is_none());
    assert_eq!(app.bench.take.watch, "Daytona");

    // A take from Unsorted Takes, in no watch: picking one puts it away too.
    let unsorted = root
        .join(library::UNSORTED)
        .join(library::TAKES)
        .join("2026-10-21 10.00 Dial Up");
    std::fs::create_dir_all(&unsorted).unwrap();
    for f in ["take_part01-001.wav", MANIFEST] {
        std::fs::copy(take.join(f), unsorted.join(f)).unwrap();
    }
    app.use_library(Some(root.clone()));
    app.pick_unsorted();
    app.take_action(Some(watches::TakeAction::Open(unsorted.clone())));
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        app.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(app.take_on_show().as_ref(), Some(&unsorted));
    app.pick_watch(&pepsi_id);
    assert!(app.take_on_show().is_none());
    assert_eq!(app.bench.take.watch, "Pepsi");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take with no session.toml, filed under a watch: it moves without an
/// error, and no session.toml is made for it (#1283).
#[test]
fn a_take_with_no_session_toml_is_filed_without_one() {
    let base = std::env::temp_dir().join(format!("tg-app-file-bare-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    let take = lib.unsorted_dir().unwrap().join("2026-10-20 10.00 Dial Up");
    drop(lib);
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join("session.json"),
        r#"{"started_utc":"2026-10-20T17:00:00Z","duration_s":40.0}"#,
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.watches_view.take_readings.wait();
    app.move_take(&take, &pepsi);
    let filed = root
        .join("Pepsi")
        .join(library::TAKES)
        .join(file_name(&take));
    assert!(filed.join("session.json").is_file() && !take.exists());
    assert!(
        app.message
            .as_ref()
            .is_some_and(|(m, error)| !error && m.contains("Filed")),
        "{:?}",
        app.message
    );
    assert!(!filed.join(MANIFEST).exists());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_quit_that_cannot_ask_keeps_unsaved_sound_to_offer_back() {
    let base = std::env::temp_dir().join(format!("tg-app-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let listening = |base: &Path| {
        let mut app = synthetic(5.0, 0.0);
        app.bench.session.listen();
        let info = app.info("Kept", 48000, 16);
        let mut r = Recorder::start(base, info).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 20],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        let dir = r.dir().to_path_buf();
        app.bench.session.recorder = Some(r);
        app.bench.session.set_state(session::State::Paused {
            since: Instant::now(),
        });
        (app, dir)
    };
    let (mut app, dir) = listening(&base);
    // Being recorded into, it is not offered.
    assert!(kept_sounds(&base).is_empty());
    eframe::App::on_exit(&mut app, None);
    let kept = kept_sounds(&base);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].dir, dir);
    assert!((kept[0].duration_s.unwrap() - 20.0).abs() < 0.5, "{kept:?}");
    let about: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("session.json")).unwrap()).unwrap();
    let local = watches::local_minute(about["started_utc"].as_str().unwrap());
    assert!(local.is_some());
    assert_eq!(kept[0].started, local, "in this computer's time: {kept:?}");
    assert!(kept[0].bytes > 48000 * 2 * 19);

    // The next start says so, with the ways to keep it.
    let mut next = TimegrapherApp::with_devices(Vec::new(), None);
    next.last_run.kept = kept;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut drawn = String::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| next.kept_notice(ui));
        });
        drawn = format!("{:?}", out.shapes);
    }
    assert!(drawn.contains("wasn't saved"), "{drawn}");
    for b in ["Open", "Move To…", "Delete…", "Later"] {
        assert!(drawn.contains(b), "{b}");
    }
    // Open reads it as a recording.
    next.open_recording(&dir, true);
    let t = Instant::now();
    while next.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        next.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    let live = next.bench.recording.live.as_ref().expect("opened");
    assert!(
        (live.duration_s() - 20.0).abs() < 0.5,
        "{}",
        live.duration_s()
    );
    drop(next);
    // Move To… puts the folder where the user says.
    let mine = base.join("mine");
    std::fs::create_dir_all(&mine).unwrap();
    let moved = move_kept(&dir, &mine).unwrap();
    assert!(!dir.exists() && moved.join("audio-001.wav").is_file());
    assert!(kept_sounds(&base).is_empty());

    // A quit the user answered ("Quit Without Saving") throws it away.
    let (mut app, dir) = listening(&base);
    app.bench.keeping.quit_answered = Some(true);
    app.may_close = true;
    eframe::App::on_exit(&mut app, None);
    assert!(!dir.exists());
    let _ = std::fs::remove_dir_all(&base);
}

/// A position as a word of its own in a file's name, and only one.
#[test]
fn positions_are_read_from_file_names() {
    let p = |n: &str| position_in_name(Path::new(n));
    assert_eq!(p("reverso_DU_01.flac"), Some(Position::DialUp));
    assert_eq!(p("/x/ym42_dd_30min/ym42-cl.wav"), Some(Position::CrownLeft));
    assert_eq!(p("ducks.flac"), None);
    assert_eq!(p("du_then_dd.flac"), None);
    // The hour codes, in capitals: the 45° stops have no other.
    assert_eq!(p("ym42_7H30_48000.wav"), Some(Position::Up7h30));
    assert_eq!(p("rolex_6H.wav"), Some(Position::CrownLeft));
    assert_eq!(p("run_12h.flac"), None);
}

/// Wait for the analysis being kept, then for the take being opened.
fn wait_for_jobs(app: &mut TimegrapherApp) {
    let t = Instant::now();
    while (app.bench.keeping.analysis_save.is_some() || app.bench.recording.batch.is_some())
        && t.elapsed().as_secs() < 180
    {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        app.bench.keeping.analysis_save.is_none() && app.bench.recording.batch.is_none(),
        "still working"
    );
}

/// A short session on an input with a kept clock correction opens on it,
/// its clock log too short to replace it, whether saved with its sound or
/// kept as its analysis alone (#3623).
#[test]
fn a_short_session_saved_either_way_opens_on_the_kept_correction() {
    use timegrapher_core::clockstore;
    const MARKER: &str = "TG_SHORT_SESSION_CLOCK";
    if std::env::var_os(MARKER).is_none() {
        let root = std::env::temp_dir().join(format!("tg-app-short-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let fit = timegrapher_core::take::clock(None, 0, 0, None, Some(-20.0), 1500.0);
        let fit = fit.unwrap().unwrap();
        let mut store = clockstore::ClockStore::default();
        store.set(clockstore::DeviceClock::from_fit(
            "test",
            &fit,
            "2026-10-20T10:00:00Z".into(),
            "measure",
        ));
        store.save_to(&root.join("clocks.json")).unwrap();
        // The kept clocks are read from the settings folder: one of its own,
        // in a child test process.
        let path = module_path!().split_once("::").unwrap().1;
        let name = "a_short_session_saved_either_way_opens_on_the_kept_correction";
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{path}::{name}"), "--nocapture"])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out}\n{err}");
        assert!(out.contains("1 passed"), "{out}");
        std::fs::remove_dir_all(root).unwrap();
        return;
    }
    let base = std::path::PathBuf::from(std::env::var_os("TIMEGRAPHER_CONFIG_DIR").unwrap());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let cfg = SynthConfig {
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let info = app.info("test", 48000, 16);
    let mut recorder = Recorder::start(&base.join("live"), info).unwrap();
    let began = std::time::SystemTime::now();
    for (k, second) in audio.samples.chunks(48000).enumerate() {
        let block = timegrapher_core::capture::Block {
            samples: second.to_vec(),
            at: began + std::time::Duration::from_secs(k as u64 + 1),
        };
        recorder.write(&block).unwrap();
    }
    app.bench.session.recorder = Some(recorder);
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    // File > Save Analysis Only, then the same session with its sound.
    app.start_analysis_save(&base.join("kept"));
    wait_for_jobs(&mut app);
    let (kept, _) = app.bench.keeping.analysis_kept_to.clone().expect("kept");
    app.save_into(&base.join("full"));
    app.wait_for_save();
    let full = app.bench.session.saved_to().expect("saved").to_path_buf();
    for (dir, sound) in [(kept, false), (full, true)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.start_batch(&dir);
        wait_for_jobs(&mut app);
        assert_eq!(app.bench.keeping.no_sound.is_none(), sound);
        let clock = app.bench.take.take_clock.as_ref().expect("a clock");
        assert_eq!(clock.withheld.map(|w| w.reason), Some("few_entries"));
        assert_eq!(app.take_rate_ppm(), Some(-20.0), "sound: {sound}");
    }
}

/// A session kept as its analysis alone has no sound in it, and opens
/// with the same beats, readings and charts as the take with its sound,
/// the Tick Tock profiles it kept, and no Replay or waveform.
#[test]
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn a_session_kept_as_its_analysis_opens_as_the_sound_does() {
    let base = std::env::temp_dir().join(format!("tg-app-analysis-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let audio = generate(
        &SynthConfig {
            duration_s: 60.0,
            beat_error_ms: 0.6,
            odd_gains: Some([0.9, 0.25, 1.0]),
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    // A second of sound at a time, each arriving as its last frame is
    // heard, as the capture delivers it, so the clock log reads as a
    // real take's does.
    let began = std::time::SystemTime::now();
    for (k, second) in audio.samples.chunks(48000).enumerate() {
        let block = timegrapher_core::capture::Block {
            samples: second.to_vec(),
            at: began + std::time::Duration::from_secs(k as u64 + 1),
        };
        app.bench
            .session
            .recorder
            .as_mut()
            .unwrap()
            .write(&block)
            .unwrap();
    }
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    app.bench.take.masked = vec![(30.0, 32.0)];
    // A calibre with its own escape teeth: the kept analysis is read with
    // them, as the take is opened (#1324).
    app.cal
        .user
        .custom
        .push(timegrapher_core::calibre_store::CustomCalibre {
            name: "Test 21".into(),
            maker: None,
            aliases: Vec::new(),
            bph: Some(28800),
            lift_angle_deg: None,
            escape_teeth: Some(21),
            escapement: None,
            wheels: Vec::new(),
            notes: None,
        });
    app.bench.take.calibre = "Test 21".into();
    assert!(app.can_save_analysis());
    app.start_analysis_save(&base.join("kept"));
    assert!(app.analysis_save_busy(), "nothing else while it reads");
    wait_for_jobs(&mut app);
    assert!(
        !app.message.as_ref().is_some_and(|m| m.1),
        "{:?}",
        app.message
    );
    let (kept, _) = app.bench.keeping.analysis_kept_to.clone().expect("kept");
    assert!(
        app.bench.session.saved_to().is_none(),
        "the sound isn't saved"
    );
    assert!(
        file_name(&kept).ends_with("_analysis"),
        "{}",
        kept.display()
    );
    assert!(analysis_take::is_analysis_only(&kept));
    assert!(recordings_in(&kept).is_err(), "no sound in it");
    let header = analysis_take::read(&kept).unwrap().header;
    assert_eq!(header.settings["escape_teeth"], 21);
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(kept.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(m.audio, Some(false));
    assert!(kept.join("session.json").is_file() && kept.join("clock.csv").is_file());
    // The same session with its sound, to compare.
    app.save_into(&base.join("full"));
    app.wait_for_save();
    let full = app
        .bench
        .session
        .saved_to()
        .map(Path::to_path_buf)
        .expect("saved");
    let open = |path: &Path| {
        let mut a = TimegrapherApp::with_devices(Vec::new(), None);
        a.start_batch(path);
        wait_for_jobs(&mut a);
        a
    };
    let (mut a, b) = (open(&kept), open(&full));
    assert!(a.bench.keeping.no_sound.is_some() && b.bench.keeping.no_sound.is_none());
    assert_eq!(a.bench.take.masked, b.bench.take.masked);
    assert_eq!(a.bench.take.masked, vec![(30.0, 32.0)]);
    let (la, lb) = (
        a.bench.recording.live.as_ref().unwrap(),
        b.bench.recording.live.as_ref().unwrap(),
    );
    assert_eq!(la.beats().len(), lb.beats().len());
    assert_eq!(la.amplitude_windows().len(), lb.amplitude_windows().len());
    let (ra, rb) = (la.reading(20.0), lb.reading(20.0));
    let close = |x: Option<f64>, y: Option<f64>, tol: f64| match (x, y) {
        (Some(x), Some(y)) => (x - y).abs() <= tol,
        (None, None) => true,
        _ => false,
    };
    assert!(
        close(ra.rate_s_per_day, rb.rate_s_per_day, 0.05),
        "{ra:?} {rb:?}"
    );
    assert!(close(ra.amplitude_deg, rb.amplitude_deg, 1e-9));
    assert!(close(ra.beat_error_ms, rb.beat_error_ms, 0.001));
    assert_eq!(a.bench.results.trend.len(), b.bench.results.trend.len());
    // The profiles kept for each 2 seconds stand in for the sound.
    let k = a.bench.keeping.no_sound.as_deref().expect("kept");
    assert!(k.len() >= 29, "{}", k.len());
    assert!(k
        .iter()
        .all(|p| p.sides[0].is_some() && p.sides[1].is_some()));
    // Moved back, the Tick Tock Profile averages those in the Average
    // Over window, and says so (#979).
    a.bench.take.average_s = 10.0;
    let shown = a.profiles_at(20.0);
    let hover = shown.hover.expect("what it is made of");
    assert!(
        hover.contains("Tick: average of 5 2 s profiles, 0:10 to 0:20"),
        "{hover}"
    );
    assert!(hover.contains("Tock: average of 5 2 s profiles"), "{hover}");
    assert!(hover.contains("Band: range of the 2 s bands"), "{hover}");
    assert!(shown.line.is_none() && shown.profiles.iter().all(Option::is_some));
    assert_eq!(shown.band, crate::profiles::BAND_AVERAGED);
    // A break in the window leaves out the stretch it falls in.
    a.bench.take.take_breaks = Some(vec![timegrapher_core::breaks::Break {
        audio_s: 15.0,
        gap_s: 0.0,
    }]);
    let hover = a.profiles_at(20.0).hover.expect("what it is made of");
    assert!(
        hover.contains("Tick: average of 4 2 s profiles, 0:10 to 0:20"),
        "{hover}"
    );
    a.bench.take.take_breaks = None;
    // One stretch is the 2 s profile, not an average of one.
    a.bench.take.average_s = 2.0;
    let hover = a.profiles_at(20.0).hover.expect("what it is made of");
    assert!(
        hover.contains("Tick: the 2 s profile, 0:18 to 0:20"),
        "{hover}"
    );
    // Off the 2 s grid, too (Walter).
    let hover = a.profiles_at(19.3).hover.expect("what it is made of");
    assert!(
        hover.contains("Tick: the 2 s profile, 0:18 to 0:20"),
        "{hover}"
    );
    // A masked moment is masked, as with the sound.
    let shown = a.profiles_at(31.0);
    assert!(shown.masked && shown.profiles.iter().all(Option::is_none));
    assert_eq!(shown.line.as_deref(), Some("Masked at 0:31"));
    // Masks changed on it are saved into its session file, which still
    // says it has no sound.
    a.bench.take.masked = vec![(30.0, 32.0), (50.0, 52.0)];
    a.save_marks();
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(kept.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(m.audio, Some(false));
    assert_eq!(m.recordings[0].masked, vec![[30.0, 32.0], [50.0, 52.0]]);
    // The folder it was kept in opens it too.
    assert_eq!(take_folder(&base.join("kept")).unwrap(), kept);
    // A session file saying no sound needs the analysis to read, as
    // `timegrapher session` needs it: refused with the sound beside it
    // or without.
    let odd = base.join("odd");
    std::fs::create_dir_all(&odd).unwrap();
    for f in std::fs::read_dir(&full).unwrap() {
        let f = f.unwrap().path();
        if f.is_file() {
            std::fs::copy(&f, odd.join(f.file_name().unwrap())).unwrap();
        }
    }
    let text = std::fs::read_to_string(odd.join(MANIFEST)).unwrap();
    std::fs::write(odd.join(MANIFEST), format!("audio = false\n{text}")).unwrap();
    let mut d = TimegrapherApp::with_devices(Vec::new(), None);
    d.open_recording(&odd, false);
    let (msg, error) = d.message.clone().unwrap();
    assert!(error && msg.contains("audio = false"), "{msg}");
    // Opened through the folder it sits in, refused before the take on
    // show loses its masks.
    let nest = base.join("nest").join("odd");
    std::fs::create_dir_all(&nest).unwrap();
    for f in std::fs::read_dir(&odd).unwrap() {
        let f = f.unwrap().path();
        std::fs::copy(&f, nest.join(f.file_name().unwrap())).unwrap();
    }
    a.open_recording(&base.join("nest"), false);
    let (msg, error) = a.message.clone().unwrap();
    assert!(error && msg.contains("audio = false"), "{msg}");
    assert_eq!(a.bench.take.masked, vec![(30.0, 32.0), (50.0, 52.0)]);
    for f in recordings_in(&odd).unwrap() {
        std::fs::remove_file(f).unwrap();
    }
    let mut d = TimegrapherApp::with_devices(Vec::new(), None);
    d.open_recording(&odd, false);
    let (msg, error) = d.message.clone().unwrap();
    assert!(error && msg.contains("audio = false"), "{msg}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A library at `base/Timegrapher Data` holding one watch with one take
/// whose `session.json` names a WAV hour, as saved before hours were kept
/// as FLAC: the take's folder and the WAV's samples as read back.
fn wav_library(tag: &str) -> (PathBuf, PathBuf, PathBuf, Vec<f32>) {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-app-keep-wavs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let dir = lib.add(&library::Watch::new("Pepsi")).unwrap();
    drop(lib);
    let take = dir.join(library::TAKES).join("2026-10-20 14.32 Dial Up");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "bph = 28800\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 5.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("audio-001.wav"), &audio).unwrap();
    let heard = timegrapher_core::audio::load(&take.join("audio-001.wav"))
        .unwrap()
        .samples;
    std::fs::write(
        take.join("session.json"),
        r#"{"started_utc":"2026-10-20T21:32:00Z","duration_s":5.0,"segments":["audio-001.wav"]}"#,
    )
    .unwrap();
    (base, root, take, heard)
}

/// Poll the keeping of saved WAVs until it ends, for at most 30 s.
fn wav_keep_ends(app: &mut TimegrapherApp) {
    let until = Instant::now() + std::time::Duration::from_secs(30);
    while app.wav_keep.is_some() && Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.poll_wav_keep();
    }
    assert!(app.wav_keep.is_none(), "ended within 30 s");
}

/// At start-up a saved take whose hour is still a WAV (saved before hours
/// were kept as FLAC, #503) is kept as FLAC in the background: the status
/// bar says so while it works, and the library is read again after, its
/// session.json naming the FLAC.
#[test]
fn saved_wav_hours_are_kept_as_flac_at_start_up() {
    let (base, root, take, heard) = wav_library("ok");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.keep_saved_wavs();
    let words = app.wav_keep.as_ref().expect("one take to keep").words();
    assert!(words.starts_with("Keeping saved takes as FLAC:"), "{words}");
    assert!(words.ends_with("of 1"), "{words}");
    // The library doesn't move while its takes are being converted in
    // place (Duncan's note on #1120).
    app.library_action(settings_window::LibraryAction::Move);
    assert!(app.bench.keeping.library_move_ask.is_none());
    // Said under Move Watches…, not in the status bar (#2640).
    assert_eq!(app.move_refusal(), Some(library_folder::WAV_KEEP_WAIT));
    assert!(app.message.is_none());
    wav_keep_ends(&mut app);
    assert!(take.join("audio-001.flac").is_file());
    assert!(!take.join("audio-001.wav").exists());
    let session = std::fs::read_to_string(take.join("session.json")).unwrap();
    assert!(session.contains("\"audio-001.flac\""), "{session}");
    assert_eq!(
        timegrapher_core::audio::load(&take.join("audio-001.flac"))
            .unwrap()
            .samples,
        heard
    );
    assert!(app.message.is_none(), "{:?}", app.message);
    // The library is read again: its take's size is the FLAC's.
    let lib = app.library.as_ref().unwrap().as_ref().unwrap();
    let flac = std::fs::metadata(take.join("audio-001.flac"))
        .unwrap()
        .len();
    assert!(lib.watches[0].takes[0].bytes >= flac);
    // Nothing is left to do on the next start.
    app.keep_saved_wavs();
    assert!(app.wav_keep.is_none());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The take on show is never converted from under its analysis: its
/// hours stay WAVs, for the next start (Peter's 65 h take, #503).
#[test]
fn the_take_on_show_keeps_its_wavs_for_another_time() {
    let (base, root, take, _) = wav_library("open");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.bench.keeping.opened_path = take.display().to_string();
    app.bench.session.set_state(session::State::Analysed);
    app.keep_saved_wavs();
    wav_keep_ends(&mut app);
    assert!(take.join("audio-001.wav").is_file());
    assert!(!take.join("audio-001.flac").exists());
    assert!(app.message.is_none(), "{:?}", app.message);
    // A session folder on show holds the take: it is left too (Trevor).
    app.bench.keeping.opened_path = take.parent().unwrap().display().to_string();
    app.keep_saved_wavs();
    wav_keep_ends(&mut app);
    assert!(take.join("audio-001.wav").is_file());
    assert!(!take.join("audio-001.flac").exists());
    // Closed, the next start keeps it.
    app.bench.session.set_state(session::State::Idle);
    app.keep_saved_wavs();
    wav_keep_ends(&mut app);
    assert!(take.join("audio-001.flac").is_file());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The take the session saves into is left alone too, recording or
/// stopped: Save Again writes its session file from memory, naming the
/// WAV, so its hours are never converted under it (#1988).
#[test]
fn the_take_saved_into_keeps_its_wavs_for_another_time() {
    let (base, root, take, _) = wav_library("held");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let metadata = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(5.0, take.clone(), metadata);
    assert_eq!(app.take_on_show(), None);
    app.keep_saved_wavs();
    assert!(app.wav_keep.is_some(), "one take to keep");
    wav_keep_ends(&mut app);
    assert!(take.join("audio-001.wav").is_file());
    assert!(!take.join("audio-001.flac").exists());
    assert!(app.message.is_none(), "{:?}", app.message);
    // Let go of, the next start keeps it.
    app.new_session();
    app.keep_saved_wavs();
    wav_keep_ends(&mut app);
    assert!(take.join("audio-001.flac").is_file());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// With another copy of the app holding the library (read-only here),
/// nothing is converted: that copy does it, and two never convert the
/// same hour at once.
#[test]
fn a_library_another_copy_has_keeps_its_wavs() {
    let (base, root, take, _) = wav_library("other");
    let other = library::Library::open(&root).unwrap();
    assert!(other.read_only.is_none());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let lib = app.library.as_ref().unwrap().as_ref().unwrap();
    assert!(lib.read_only.is_some(), "another copy has it");
    app.keep_saved_wavs();
    assert!(app.wav_keep.is_none());
    assert!(take.join("audio-001.wav").is_file());
    assert!(!take.join("audio-001.flac").exists());
    drop((app, other));
    let _ = std::fs::remove_dir_all(&base);
}

/// An hour that can't be kept as FLAC stays a whole WAV, and the status
/// line names it; the session file still names the WAV.
#[test]
fn an_hour_that_cant_be_kept_as_flac_stays_a_wav_and_is_named() {
    let (base, root, take, _) = wav_library("bad");
    // Not a sound file under its WAV name.
    std::fs::write(take.join("audio-001.wav"), b"not a wav").unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.keep_saved_wavs();
    assert!(app.wav_keep.is_some());
    wav_keep_ends(&mut app);
    let (m, bad) = app.message.clone().expect("the failure said");
    assert!(bad && m.contains("audio-001.wav"), "{m}");
    assert_eq!(
        std::fs::read(take.join("audio-001.wav")).unwrap(),
        b"not a wav"
    );
    let session = std::fs::read_to_string(take.join("session.json")).unwrap();
    assert!(session.contains("\"audio-001.wav\""), "{session}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Just Open It opens a recording from outside the watches as no watch's
/// take: the watch picked is let go, so the status line and the cards
/// name the take's own watch, and the next take is a Quick Listen's.
#[test]
fn just_open_it_lets_the_watch_picked_go() {
    let base = std::env::temp_dir().join(format!("tg-app-just-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Alpha")).unwrap();
    let alpha = lib.find("Alpha").unwrap().watch.id.clone();
    drop(lib);
    let take = base.join("outside take");
    std::fs::create_dir_all(&take).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take.wav"), &audio).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "watch = 'Yacht-Master'\ncalibre = '3235'\nbph = 28800\nlift = 55.0\n\n\
         [[recording]]\nfile = 'take.wav'\nposition = 'CR'\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&alpha);
    // As Open's dialog does (`open_take_tab`).
    app.bench.recording.input = Input::File;
    let mut a = app.open_ask_for(&take).expect("asked");
    a.add = false;
    let need = app.open_need(&a);
    app.answer_open_ask(a, need);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    assert!(app.watches_view.watch_open.is_none() && !app.watches_view.unsorted_open);
    assert_eq!(app.status_words(), "outside take · Yacht-Master · Opened");
    assert_eq!(app.bench.take.calibre, "3235");
    // The next take starts from Quick Listen's settings, not Alpha's.
    app.new_session();
    assert_eq!(app.watch_setup(), WatchSetup::default());
    let _ = std::fs::remove_dir_all(&base);
}

/// A new watch made while adding a take starts with what the take says
/// of its calibre, beat rate and lift, so the two agree (#1266). Where the
/// calibre table gives a beat rate or lift, the watch takes the table's,
/// as Edit… keeps it, not the take's (Vernon on #1273).
#[test]
fn a_new_watch_made_for_a_take_takes_its_calibre_beat_rate_and_lift() {
    let known = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let table_lift = known.lift_angle_deg.expect("a lift for the 2824-2");
    for (n, calibre) in ["Unlisted 1", known.calibre.as_str()]
        .into_iter()
        .enumerate()
    {
        let base =
            std::env::temp_dir().join(format!("tg-app-new-for-take-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        library::Library::create(&root).unwrap();
        let take = base.join("outside take");
        std::fs::create_dir_all(&take).unwrap();
        let audio = generate(
            &SynthConfig {
                duration_s: 20.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        timegrapher_core::audio::write_wav(&take.join("take.wav"), &audio).unwrap();
        std::fs::write(
            take.join(MANIFEST),
            format!(
                "calibre = '{calibre}'\nbph = 28800\nlift = 55.0\n\n\
                 [[recording]]\nfile = 'take.wav'\nposition = 'DU'\n"
            ),
        )
        .unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        app.bench.recording.input = Input::File;
        let mut a = app.open_ask_for(&take).expect("asked");
        a.add = true;
        a.new_watch = true;
        a.new_name = "YM42 roam".into();
        a.started = "2026-10-22 14:30".into();
        let need = app.open_need(&a);
        app.answer_open_ask(a, need);
        assert!(
            app.bench.keeping.open_ask.is_none(),
            "added: {:?}",
            app.bench
                .keeping
                .open_ask
                .as_ref()
                .and_then(|a| a.error.clone())
        );
        let lib = library::Library::open(&root).unwrap();
        let w = &lib.find("YM42 roam").expect("the new watch").watch;
        assert_eq!(w.calibre.as_deref(), Some(calibre));
        // What a Listen on the watch, and its Edit…, start with.
        if n == 0 {
            assert_eq!((w.bph, w.lift), (Some(28800), Some(55.0)));
            assert_eq!(app.cal.watch_lift(w), Some(55.0));
            assert_eq!(app.cal.watch_bph(w), Some(28800));
        } else {
            assert_eq!(
                (w.bph, w.lift),
                (None, None),
                "the table's, not stored twice"
            );
            assert_eq!(app.cal.watch_lift(w), Some(table_lift));
            assert_eq!(app.cal.watch_bph(w), known.bph);
        }
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A New Watch made for a recording that can't be added is taken back, so
/// it isn't left empty in the watches and a second try can use its name
/// (#1275).
#[cfg(unix)]
#[test]
fn a_new_watch_for_a_recording_that_cant_be_added_is_taken_back() {
    let base = std::env::temp_dir().join(format!("tg-app-add-undo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    library::Library::create(&root).unwrap();
    let take = base.join("outside take");
    std::fs::create_dir_all(&take).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take.wav"), &audio).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "bph = 28800\nlift = 55.0\n\n[[recording]]\nfile = 'take.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    // A link in the take, which can't be copied.
    let link = take.join("notes.txt");
    std::os::unix::fs::symlink(take.join("take.wav"), &link).unwrap();
    // Two watches already there with no takes: one with nothing in it,
    // one with a photo.
    let mut lib = library::Library::open(&root).unwrap();
    lib.add(&library::Watch::new("Alpha")).unwrap();
    let pictured = lib.add(&library::Watch::new("Pictured")).unwrap();
    std::fs::write(pictured.join(library::PHOTOS).join("dial.jpg"), b"jpeg").unwrap();
    let alpha = lib.find("Alpha").unwrap().watch.id.clone();
    let photo = lib.find("Pictured").unwrap().watch.id.clone();
    // One with a photo is never taken back.
    let err = lib.remove_empty(&photo).unwrap_err();
    assert!(err.contains("has takes or photos"), "{err}");
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.bench.recording.input = Input::File;
    // A failed add into a watch already there leaves it, empty or not.
    let mut a = app.open_ask_for(&take).expect("asked");
    a.add = true;
    a.new_watch = false;
    a.watch = Some(alpha);
    a.started = "2026-10-22 14:30".into();
    let need = app.open_need(&a);
    app.answer_open_ask(a, need);
    let asked = app.bench.keeping.open_ask.as_ref();
    assert!(asked.is_some_and(|a| a.error.is_some()));
    app.bench.keeping.open_ask = None;
    let ask = |app: &TimegrapherApp| {
        let mut a = app.open_ask_for(&take).expect("asked");
        a.add = true;
        a.new_watch = true;
        a.new_name = "YM42 roam".into();
        a.started = "2026-10-22 14:30".into();
        a
    };
    let a = ask(&app);
    let need = app.open_need(&a);
    app.answer_open_ask(a, need);
    let asked = app.bench.keeping.open_ask.as_ref();
    let why = asked.and_then(|a| a.error.clone());
    assert!(
        why.as_deref().is_some_and(|w| w.contains("link")),
        "{why:?}"
    );
    let names = |root: &Path| -> Vec<String> {
        library::Library::open(root)
            .unwrap()
            .watches
            .iter()
            .map(|e| e.watch.name.clone())
            .collect()
    };
    assert_eq!(
        names(&root),
        ["Alpha", "Pictured"],
        "only the new one taken back"
    );
    // Fixed, the same name is free to try again.
    std::fs::remove_file(&link).unwrap();
    // As the question does, still open with the reason in it.
    let mut a = app
        .bench
        .keeping
        .open_ask
        .take()
        .expect("the question stays open");
    a.error = None;
    let need = app.open_need(&a);
    app.answer_open_ask(a, need);
    assert!(
        app.bench.keeping.open_ask.is_none(),
        "{:?}",
        app.bench
            .keeping
            .open_ask
            .as_ref()
            .and_then(|a| a.error.clone())
    );
    assert_eq!(names(&root), ["Alpha", "Pictured", "YM42 roam"]);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Open's question guesses when a recording started from when its file
/// was last written, less its length, to the minute in this computer's
/// time; the minute typed back reads as that time. A minute that isn't
/// one reads as nothing, and no files give no guess.
#[test]
fn an_open_guesses_the_start_from_the_files_time_less_its_length() {
    let dir = std::env::temp_dir().join(format!("tg-app-started-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("take.wav");
    let audio = generate(
        &SynthConfig {
            duration_s: 90.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let ended = parse_local_minute(" 2026-10-22 14:31 ").expect("a minute");
    std::fs::File::options()
        .write(true)
        .open(&wav)
        .unwrap()
        .set_modified(ended)
        .unwrap();
    let guess = started_guess(std::slice::from_ref(&wav)).expect("guessed");
    assert_eq!(
        guess.format("%Y-%m-%d %H:%M:%S").to_string(),
        "2026-10-22 14:29:30"
    );
    assert_eq!(
        parse_local_minute(&guess.format("%Y-%m-%d %H:%M").to_string()),
        parse_local_minute("2026-10-22 14:29")
    );
    // Of several files, the first started the take.
    let later = dir.join("later.wav");
    timegrapher_core::audio::write_wav(&later, &audio).unwrap();
    let two = [wav.clone(), later];
    assert_eq!(started_guess(&two), Some(guess));
    assert!(parse_local_minute("2026-10-22").is_none());
    assert!(parse_local_minute("22 Oct 2026 14:30").is_none());
    assert!(started_guess(&[]).is_none());
    assert!(started_guess(&[dir.join("gone.wav")]).is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A take's size on its row counts every file in its folder, in folders
/// inside it too; a folder that can't be read counts as nothing.
#[test]
fn a_takes_size_counts_every_file_inside_it() {
    let dir = std::env::temp_dir().join(format!("tg-app-folder-size-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inner").join("deeper")).unwrap();
    std::fs::write(dir.join("a"), [0u8; 10]).unwrap();
    std::fs::write(dir.join("inner").join("b"), [0u8; 200]).unwrap();
    std::fs::write(dir.join("inner").join("deeper").join("c"), [0u8; 3000]).unwrap();
    assert_eq!(folder_size(&dir), 3210);
    assert_eq!(folder_size(&dir.join("inner")), 3200);
    assert_eq!(folder_size(&dir.join("missing")), 0);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Keep Analysis Only keeps every file of the take that isn't its sound,
/// subfolders too (#1323), and reads the sound as core reads the take: a
/// session file that names only its calibre is read at the calibre's
/// beat rate, lift and teeth (#1324). Read at 52° instead of the
/// calibre's 59°, a watch at 108° reads 95°: the kept windows read 108°.
#[test]
fn keep_analysis_only_keeps_subfolders_and_the_calibres_settings() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-nested-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let watch = lib.add(&library::Watch::new("Explorer")).unwrap();
    drop(lib);
    let take = watch.join(library::TAKES).join("2026-11-07 06.00 Dial Up");
    std::fs::create_dir_all(take.join("report/older")).unwrap();
    std::fs::create_dir_all(take.join("lift52")).unwrap();
    std::fs::write(take.join("report/notes.txt"), "kept by hand").unwrap();
    std::fs::write(take.join("report/older/a.txt"), "older").unwrap();
    std::fs::write(take.join("lift52/session.toml"), "lift = 52\n").unwrap();
    std::fs::write(take.join("clock.csv"), "").unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "calibre = \"Test 59\"\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 40.0,
            lift_deg: 59.0,
            ..Default::default()
        },
        |_| 108.0,
        |_| 0.0,
    );
    let wav = take.join("take_part01-001.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();

    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.cal
        .user
        .custom
        .push(timegrapher_core::calibre_store::CustomCalibre {
            name: "Test 59".into(),
            maker: None,
            aliases: Vec::new(),
            bph: Some(28800),
            lift_angle_deg: Some(59.0),
            escapement: None,
            escape_teeth: Some(20),
            wheels: Vec::new(),
            notes: None,
        });
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(take.join(MANIFEST)).unwrap()).unwrap();
    let a = app.keep_config(&m).analysis;
    assert_eq!(
        (a.bph, a.amplitude.lift_deg, a.lift_known, a.escape_teeth),
        (Some(28800), 59.0, true, 20)
    );
    app.use_library(Some(root));
    app.start_take_keep(take.clone());
    let t = Instant::now();
    while app.bench.keeping.take_keep.is_some() && t.elapsed().as_secs() < 120 {
        app.poll_take_keep();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(analysis_take::is_analysis_only(&take), "{:?}", app.message);
    assert!(!wav.exists());
    for (file, text) in [
        ("report/notes.txt", "kept by hand"),
        ("report/older/a.txt", "older"),
        ("lift52/session.toml", "lift = 52\n"),
        ("clock.csv", ""),
    ] {
        assert_eq!(
            std::fs::read_to_string(take.join(file)).ok().as_deref(),
            Some(text),
            "{file}"
        );
    }
    let stored = analysis_take::read(&take).unwrap();
    assert_eq!(stored.header.lift_deg, 59.0);
    assert_eq!(stored.header.bph, 28800);
    let kept = stored
        .log
        .amplitude_windows
        .iter()
        .filter(|w| w.even_deg.is_some())
        .count();
    assert!(kept > 0, "no amplitude window kept");
    let median = timegrapher_core::dsp::median_of(
        stored
            .log
            .amplitude_windows
            .iter()
            .filter_map(|w| w.even_deg),
    )
    .expect("an amplitude");
    assert!((median - 108.0).abs() < 5.0, "read at 59°: {median}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Sound left at the top of a take beside its FLAC is the same sound and
/// goes with it, and sound in a subfolder, which isn't the take's own,
/// is refused before anything changes: no sound is ever kept with an
/// analysis (#1323, Norm).
#[test]
fn keep_analysis_only_keeps_no_sound() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-sound-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let watch = lib.add(&library::Watch::new("Explorer")).unwrap();
    drop(lib);
    let take = watch.join(library::TAKES).join("2026-11-07 06.00 Dial Up");
    std::fs::create_dir_all(take.join("parts")).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let wav = take.join("take_part01-001.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let nested = take.join("parts/audio-001.wav");
    timegrapher_core::audio::write_wav(&nested, &audio).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    let keep = |app: &mut TimegrapherApp| {
        app.start_take_keep(take.clone());
        let t = Instant::now();
        while app.bench.keeping.take_keep.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    keep(&mut app);
    assert!(
        format!("{:?}", app.message).contains("audio-001.wav"),
        "{:?}",
        app.message
    );
    assert!(wav.exists() && nested.exists() && !analysis_take::is_analysis_only(&take));
    // The subfolder's sound moved out; the top WAV kept as FLAC, the WAV
    // left beside it.
    std::fs::remove_dir_all(take.join("parts")).unwrap();
    let flac = timegrapher_core::flac::flac_path(&wav);
    timegrapher_core::flac::encode_wav(&wav, &flac).unwrap();
    keep(&mut app);
    assert!(analysis_take::is_analysis_only(&take), "{:?}", app.message);
    assert!(!wav.exists() && !flac.exists());
    let left: Vec<_> = walk(&take)
        .into_iter()
        .filter(|p| timegrapher_core::take::is_sound(p))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Every file under `dir`, subfolders too.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// A take holding anything Keep Analysis Only can't keep, such as a
/// link, is refused before anything changes (#1323).
#[cfg(unix)]
#[test]
fn keep_analysis_only_refuses_a_take_with_a_link() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let watch = lib.add(&library::Watch::new("Explorer")).unwrap();
    drop(lib);
    let take = watch.join(library::TAKES).join("2026-11-07 06.00 Dial Up");
    std::fs::create_dir_all(take.join("report")).unwrap();
    std::fs::write(base.join("elsewhere.txt"), "outside").unwrap();
    std::os::unix::fs::symlink(base.join("elsewhere.txt"), take.join("report/link.txt")).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let audio = generate(&SynthConfig::default(), |_| 280.0, |_| 0.0);
    let wav = take.join("take_part01-001.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.start_take_keep(take.clone());
    assert!(app.bench.keeping.take_keep.is_none());
    assert!(
        format!("{:?}", app.message).contains("link.txt"),
        "{:?}",
        app.message
    );
    assert!(wav.exists() && !analysis_take::is_analysis_only(&take));
    assert!(take.join("report/link.txt").exists());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take another program adds while the app has the Watches folder open
/// (`timegrapher watches add-take`, which may add without the lock) is
/// listed once the window comes back to the front, without a restart.
#[test]
fn a_take_added_from_outside_shows_when_the_window_is_back_in_front() {
    let base = std::env::temp_dir().join(format!("tg-app-take-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let takes = |app: &TimegrapherApp| match &app.library {
        Ok(Some(l)) => l.find("Pepsi").unwrap().takes.len(),
        _ => unreachable!(),
    };
    assert_eq!(takes(&app), 0);
    // Another program, while the app holds the lock.
    let from = base.join("outside take");
    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(from.join(MANIFEST), "[[recording]]\nfile = \".\"\n").unwrap();
    let mut other = library::Library::open_to_add(&root).unwrap();
    assert!(other.read_only.is_some(), "the app holds the lock");
    let id = other.find("Pepsi").unwrap().watch.id.clone();
    let watch = |lib: &mut library::Library| lib.update(&library::Watch::new("x"));
    assert!(watch(&mut other).is_err(), "nothing but a take is added");
    other.add_take(&from, &id, true).unwrap();
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.reread_library_on_focus(ctx)
    });
    assert_eq!(
        takes(&app),
        0,
        "not read again while the window stays in front"
    );
    let back = egui::RawInput {
        events: vec![egui::Event::WindowFocused(true)],
        ..Default::default()
    };
    let _ = ctx.run(back, |ctx| app.reread_library_on_focus(ctx));
    assert_eq!(takes(&app), 1);
    let _ = std::fs::remove_dir_all(&base);
}

/// Stop judges the newest amplitude chunk at once, as a read of the take
/// judges its last (#1738, Trevor on #1800): a side too faint against the
/// same side's in its chunk, which listening withholds only once the
/// chunk closes, is withheld when listening stops.
#[test]
fn a_stop_withholds_the_faint_sides_of_the_open_chunk() {
    let base = std::env::temp_dir().join(format!("tg-stop-settle-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    // The swing smeared inside each 2 s window from 60 s on, as in core's
    // equivalence test; the take stops 170 s in, in the chunk from 141 s.
    let cfg = SynthConfig {
        duration_s: 170.0,
        snr_db: 26.0,
        seed: 1738,
        ..Default::default()
    };
    let swing = |t: f64| {
        if (60.0..150.0).contains(&t) {
            200.0 + 60.0 * (t * 1.7).sin()
        } else {
            270.0
        }
    };
    let audio = generate(&cfg, swing, |_| 0.0);
    for b in audio.samples.chunks(4800) {
        app.bench.recording.live.as_mut().unwrap().push(b);
    }
    let faint_from = |app: &TimegrapherApp, from_s: f64| {
        let live = app.bench.recording.live.as_ref().unwrap();
        let wins = live.amplitude_windows().iter();
        wins.filter(|w| w.start_s >= from_s && w.faint_withheld().contains(&true))
            .count()
    };
    assert_eq!(faint_from(&app, 141.0), 0, "not judged while listening");
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.pause();
    assert!(faint_from(&app, 141.0) > 0, "judged at the stop");
    let _ = std::fs::remove_dir_all(base);
}

/// A test not finished is left as it is by Save Analysis Only, with no
/// note (Trevor on #2080).
#[test]
fn an_unfinished_test_is_not_read_from_its_kept_analysis() {
    let base = std::env::temp_dir().join(format!("tg-app-2070-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let audio = generate(
        &SynthConfig {
            duration_s: 30.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let began = std::time::SystemTime::now();
    for (k, second) in audio.samples.chunks(48000).enumerate() {
        let block = timegrapher_core::capture::Block {
            samples: second.to_vec(),
            at: began + std::time::Duration::from_secs(k as u64 + 1),
        };
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&block).unwrap();
    }
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    app.bench.test.guided = Some(guided::Test::poise());
    assert!(app.can_save_analysis());
    app.start_analysis_save(&base.join("unfinished"));
    wait_for_jobs(&mut app);
    assert!(
        app.bench.keeping.analysis_kept_to.is_some(),
        "{:?}",
        app.message
    );
    let t = app.bench.test.guided.as_ref().unwrap();
    assert_eq!(t.saved_read, guided::SavedRead::NotRead);
    assert_eq!(t.saved_read_note(), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// A test's take kept with Save Analysis Only… is kept: a new session
/// after it leaves the wind its Start set, not the one before (#2001,
/// Trevor on #2136).
#[test]
fn a_test_kept_as_its_analysis_keeps_its_starts_wind() {
    use super::wind::WindPick;
    let base = std::env::temp_dir().join(format!("tg-app-wind-analysis-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let audio = generate(
        &SynthConfig {
            duration_s: 30.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let began = std::time::SystemTime::now();
    for (k, second) in audio.samples.chunks(48000).enumerate() {
        let block = timegrapher_core::capture::Block {
            samples: second.to_vec(),
            at: began + std::time::Duration::from_secs(k as u64 + 1),
        };
        app.bench
            .session
            .recorder
            .as_mut()
            .unwrap()
            .write(&block)
            .unwrap();
    }
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    app.pick_wind(WindPick::HoursAgo(5.0));
    app.started_from_full_wind(false);
    assert!(app.can_save_analysis());
    app.start_analysis_save(&base.join("kept"));
    wait_for_jobs(&mut app);
    assert!(
        app.bench.keeping.analysis_kept_to.is_some(),
        "{:?}",
        app.message
    );
    app.new_session();
    assert_eq!(app.wind_field().words.value, "Full 0.0 h ago");
    let _ = std::fs::remove_dir_all(&base);
}

/// A Stop read that fails says so, in Hugh's words, and the cards read
/// the live engine, as before (#2164).
#[test]
fn a_stop_read_that_fails_says_so() {
    let base = std::env::temp_dir().join(format!("tg-app-stop-fails-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    for (k, samples) in audio.samples.chunks(960).enumerate() {
        let at =
            std::time::UNIX_EPOCH + std::time::Duration::from_micros(3_000_000 + k as u64 * 20_000);
        let samples = samples.to_vec();
        tx.send(timegrapher_core::capture::Event::Audio(
            timegrapher_core::capture::Block { samples, at },
        ))
        .unwrap();
    }
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.stop();
    assert!(app.stop_read_waits().is_some(), "the take stopped is read");
    app.break_stop_read();
    app.poll_stop_read();
    assert_eq!(
        app.message,
        Some((
            "The take stopped couldn't be analysed whole\nThe cards show the figures heard \
             while listening (it stopped part way). Saved and opened again, the take may read \
             differently."
                .to_string(),
            true
        ))
    );
    assert!(app.stop_read_waits().is_none() && app.stopped_take().is_none());
    assert!(
        app.card_reading().is_some(),
        "the cards read live, as before"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A take stopped before any of its sound was written has nothing to
/// read, and ends with nothing said (#3060).
#[test]
fn a_take_stopped_before_any_sound_ends_quietly() {
    let base = std::env::temp_dir().join(format!("tg-app-stop-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.stop();
    assert!(app.bench.session.paused());
    assert!(
        app.message.as_ref().is_none_or(|m| !m.1),
        "{:?}",
        app.message
    );
    assert!(app.stop_read_waits().is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// After a crash with several stations listening every unsaved take is
/// offered (#3453): the status bar counts them, each notice says how many
/// are left and which station recorded it, and Later goes on to the next.
/// So does the notice of a take that was recording into its own folder.
#[test]
fn later_goes_on_to_the_next_unsaved_take() {
    later_goes_on(false);
    later_goes_on(true);
}

fn later_goes_on(streamed: bool) {
    let base = std::env::temp_dir().join(format!(
        "tg-app-later-next-{streamed}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    for (i, mic) in ["coreaudio:a", "coreaudio:b"].into_iter().enumerate() {
        app.stations[i].mic = Some(mic.into());
        // Not by the microphone's id: Windows takes no ":" in a name.
        let own = base.join(i.to_string());
        let mut r = Recorder::start(&own, app.info("Kept", 48000, 16)).unwrap();
        r.on_endpoint(Some(mic.into()), false).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 6],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        r.flush().unwrap();
        drop(r);
        app.last_run.kept.extend(kept_sounds(&own));
    }
    if streamed {
        for k in &mut app.last_run.kept {
            k.streamed_to = Some(base.join("Take"));
        }
    }
    let dirs: Vec<PathBuf> = (app.last_run.kept.iter()).map(|k| k.dir.clone()).collect();
    assert_eq!(dirs.len(), 2);
    let ctx = super::tests::themed();
    let mut time = 0.0;
    let mut draw = |app: &mut TimegrapherApp, at: Option<egui::Pos2>| {
        time += 0.25;
        let mut events = Vec::new();
        if let Some(pos) = at {
            events.push(egui::Event::PointerMoved(pos));
            events.extend([true, false].map(|pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }));
        }
        let input = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.status_notices(ui);
                app.kept_notice(ui);
            });
        });
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => {
                    let r = t.galley.rect.translate(t.pos.to_vec2());
                    Some((t.galley.text().to_string(), r.center()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let has = |drawn: &[(String, egui::Pos2)], w: &str| {
        assert!(drawn.iter().any(|t| t.0.contains(w)), "{w}: {drawn:?}");
    };
    draw(&mut app, None);
    let drawn = draw(&mut app, None);
    has(&drawn, "2 Unsaved Takes Found…");
    has(
        &drawn,
        "2 unsaved takes were found. This one was recorded on Station 1. ",
    );
    let later = drawn.iter().find(|t| t.0 == "Later").unwrap().1;
    draw(&mut app, Some(later));
    let left = app.last_run.kept.iter();
    assert_eq!(left.map(|k| &k.dir).collect::<Vec<_>>(), [&dirs[1]]);
    draw(&mut app, None);
    let drawn = draw(&mut app, None);
    has(&drawn, "Unsaved Take Found…");
    let notice = match streamed {
        true => "The recording of \"Take\" into its folder was cut off",
        false => "Sound from an earlier session",
    };
    has(
        &drawn,
        &format!("This take was recorded on Station 2. {notice}"),
    );
    let later = drawn.iter().find(|t| t.0 == "Later").unwrap().1;
    draw(&mut app, Some(later));
    assert!(app.last_run.kept.is_empty());
    assert!(dirs.iter().all(|d| d.is_dir()), "all still on the disk");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take that couldn't be written for a while before the app stopped
/// lacks far more than its last few seconds (#4032): the copy left is then
/// offered as the only one, with what the take lacks, never as sound the
/// take holds.
#[test]
fn a_copy_that_holds_far_more_than_its_take_is_offered_as_the_only_one() {
    let base = std::env::temp_dir().join(format!("tg-app-longer-copy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let record = |at: PathBuf, secs: usize| {
        let mut r = Recorder::start(&at, app.info("Kept", 8000, 16)).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 8000 * secs],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        r.flush().unwrap();
        r.dir().to_path_buf()
    };
    let note = timegrapher_core::recorder::STREAMED_TO;
    let left = |take_s: usize| {
        let take = record(base.join(format!("take {take_s}")), take_s);
        let own = base.join(format!("left {take_s}"));
        let copy = record(own.clone(), 52);
        std::fs::write(copy.join(note), take.to_string_lossy().as_bytes()).unwrap();
        // One recording: the take names the same start.
        std::fs::copy(copy.join("session.json"), take.join("session.json")).unwrap();
        kept_sounds(&own)
    };
    let (short, whole) = (left(16), left(48));
    let ctx = super::tests::themed();
    let drawn = |app: &mut TimegrapherApp, ask: bool| {
        app.last_run.kept_delete_ask = ask.then(|| app.last_run.kept[0].dir.clone());
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| match ask {
                    true => app.kept_delete_dialog(ctx),
                    false => app.kept_notice(ui),
                });
            });
            texts = (out.shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        app.last_run.kept_delete_ask = None;
        texts.join("\n")
    };
    app.last_run.kept = whole;
    let said = drawn(&mut app, false);
    assert!(
        said.contains("holds all but its last few seconds"),
        "{said}"
    );
    assert!(said.contains("Open Take"), "{said}");

    app.last_run.kept = short;
    let copy = app.last_run.kept[0].dir.clone();
    let said = drawn(&mut app, false);
    assert!(
        said.contains("the take there lacks 0:36 of its sound"),
        "{said}"
    );
    assert!(said.contains("kept here, 0:52 long"), "{said}");
    for wrong in [
        "last few seconds",
        "only the last part",
        "Open Take",
        "Delete Copy",
    ] {
        assert!(!said.contains(wrong), "{wrong}: {said}");
    }
    let said = drawn(&mut app, true);
    assert!(said.contains("Its take lacks 0:36 of its sound"), "{said}");
    assert!(!said.contains("last few seconds"), "{said}");
    // A copy whose sound can't be read is never taken for one of a whole
    // take.
    let own = base.join("left 48");
    let copy_48 = kept_sounds(&own).remove(0).dir;
    std::fs::write(copy_48.join("audio-001.wav"), "torn").unwrap();
    assert_eq!(
        kept_sounds(&own)[0].take_lacks.as_deref(),
        Some("may lack some of its sound")
    );
    // Moved, it is no longer the copy of a take.
    let own = base.join("my own");
    std::fs::create_dir_all(&own).unwrap();
    app.move_kept_into(&copy, &own, "sound");
    assert!(app.last_run.kept.is_empty(), "{:?}", app.message);
    let moved = own.join(copy.file_name().unwrap());
    assert!(moved.join("audio-001.wav").is_file());
    assert!(!moved.join(note).exists());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The words drawn in the unsaved takes' notice, or in the question before
/// one is deleted while that is open, `button` pressed in it where given.
fn kept_says(app: &mut TimegrapherApp, button: Option<&str>) -> String {
    let ctx = super::tests::themed();
    let (mut at, mut words) = (None, Vec::new());
    let last = if button == Some("Delete") { 4 } else { 3 };
    for frame in 0..=last {
        let mut events = Vec::new();
        if let Some(pos) = at.filter(|_| frame >= 3) {
            events.push(egui::Event::PointerMoved(pos));
            events.extend([true, false].map(|pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }));
        }
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                match app.last_run.kept_delete_ask.is_some() {
                    true => app.kept_delete_dialog(ctx),
                    false => app.kept_notice(ui),
                }
            });
        });
        if frame >= 3 {
            continue;
        }
        words.clear();
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                words.push(t.galley.text().to_string());
                if Some(t.galley.text()) == button {
                    at = Some(t.galley.rect.translate(t.pos.to_vec2()).center());
                }
            }
        }
    }
    assert!(button.is_none() || at.is_some(), "no {button:?}: {words:?}");
    words.join("\n")
}

/// 52 s left by a crash in `base`, noted as recording into its take, which
/// holds all of it: what is left, and the take.
fn left_with_its_take(app: &TimegrapherApp, base: &Path) -> (PathBuf, PathBuf) {
    left_in(&base.join("unsaved"), app, &base.join("watch"))
}

/// [`left_with_its_take`], the sound left in `unsaved` and its take in the
/// folder `takes`.
fn left_in(unsaved: &Path, app: &TimegrapherApp, takes: &Path) -> (PathBuf, PathBuf) {
    let mut r = Recorder::start(unsaved, app.info("A", 8000, 16)).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.1; 8000 * 52],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    r.flush().unwrap();
    let take = r.save_copy(takes, "", None).unwrap();
    let left = r.dir().to_path_buf();
    let note = timegrapher_core::recorder::STREAMED_TO;
    std::fs::write(left.join(note), take.to_string_lossy().as_bytes()).unwrap();
    (left, take)
}

/// Put another recording as long as it in place of the one in `take`.
fn put_another_take(take: &Path) {
    let json = take.join("session.json");
    let mut about: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    about["started_utc"] = "2025-01-01T00:00:00Z".into();
    std::fs::write(&json, about.to_string()).unwrap();
}

/// The take is looked at again as Delete Copy and Delete are pressed
/// (#4493): gone, or another recording in its place, since the start or
/// since the question opened, the question says that this is the only copy,
/// and Delete pressed under words no longer true deletes nothing, by a double
/// click either (Walter 307 on #4531).
#[test]
fn an_unsaved_copy_whose_take_has_gone_is_never_called_a_copy() {
    let gone: fn(&Path) = |take| std::fs::remove_dir_all(take).unwrap();
    for (case, (lose, at_question)) in [
        (gone, false),
        (put_another_take, false),
        (gone, true),
        (put_another_take, true),
    ]
    .into_iter()
    .enumerate()
    {
        let base =
            std::env::temp_dir().join(format!("otg-only-copy-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (left, take) = left_with_its_take(&app, &base);
        app.last_run.kept = kept_sounds(&base.join("unsaved"));
        if !at_question {
            lose(&take);
        }
        kept_says(&mut app, Some("Delete Copy…"));
        if at_question {
            let said = kept_says(&mut app, None);
            assert!(said.contains("Its take keeps all of it but"), "{said}");
            lose(&take);
            kept_says(&mut app, Some("Delete"));
            assert!(left.is_dir(), "case {case}: deleted under the old words");
        }
        let said = kept_says(&mut app, None);
        assert!(said.contains("never saved anywhere else"), "{case}: {said}");
        assert!(!said.contains("last few seconds"), "{case}: {said}");
        // Pressed under the true words, it goes.
        kept_says(&mut app, Some("Delete"));
        assert!(!left.exists() && app.last_run.kept.is_empty(), "{case}");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The take's sound cut short on disk, its header still giving all of it
/// (#4728): the unsaved sound is the only whole recording, and is never
/// called a copy, at the start or under the question already open.
#[test]
fn unsaved_sound_whose_take_is_cut_short_is_never_called_a_copy() {
    let base = std::env::temp_dir().join(format!("otg-cut-short-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (left, take) = left_with_its_take(&app, &base);
    app.last_run.kept = kept_sounds(&base.join("unsaved"));
    kept_says(&mut app, Some("Delete Copy…"));
    let sound = take.join("audio-001.wav");
    let whole = std::fs::metadata(&sound).unwrap().len();
    let file = std::fs::OpenOptions::new().write(true).open(&sound);
    file.unwrap().set_len(whole / 4).unwrap();
    kept_says(&mut app, Some("Delete"));
    assert!(left.is_dir(), "deleted under the old words");
    let said = kept_says(&mut app, None);
    assert!(said.contains("may lack some of its sound"), "{said}");
    assert!(said.contains("This is the only copy of it"), "{said}");
    app.last_run.kept_delete_ask = None;
    app.last_run.kept = kept_sounds(&base.join("unsaved"));
    let said = kept_says(&mut app, None);
    assert!(said.contains("may lack some of its sound"), "{said}");
    assert!(!said.contains("Delete Copy"), "{said}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take moved in the app, to another watch or with the whole Watches
/// folder, is still the one the unsaved sound is a copy of (#4532): in the
/// notice, in the question, and at the next start, Later pressed or not.
#[test]
fn an_unsaved_copy_follows_its_take_moved_in_the_app() {
    let base = std::env::temp_dir().join(format!("otg-copy-follows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Kermit")).unwrap();
    lib.add(&library::Watch::new("Other")).unwrap();
    let takes = lib.find("Kermit").unwrap().dir.join("takes");
    let other = lib.find("Other").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (left, take) = left_in(&scratch_dir(), &app, &takes);
    app.use_library(Some(root.clone()));
    // Other tests leave sound in the same folder: this one's alone.
    let start = |app: &mut TimegrapherApp| {
        app.last_run.kept = kept_sounds(&scratch_dir());
        app.last_run.kept.retain(|k| k.dir == left);
        assert_eq!(app.last_run.kept.len(), 1);
    };
    let is_a_copy = |app: &mut TimegrapherApp, when: &str| {
        let said = kept_says(app, Some("Delete Copy…"));
        assert!(
            said.contains("all but its last few seconds"),
            "{when}: {said}"
        );
        let said = kept_says(app, None);
        assert!(
            said.contains("Its take keeps all of it but"),
            "{when}: {said}"
        );
        app.last_run.kept_delete_ask = None;
    };
    start(&mut app);
    app.move_take(&take, &other);
    assert!(!take.exists(), "{:?}", app.message);
    is_a_copy(&mut app, "moved to another watch");
    start(&mut app);
    is_a_copy(&mut app, "at the next start");
    // Later, then the whole folder moved.
    kept_says(&mut app, Some("Later"));
    assert!(app.last_run.kept.is_empty());
    let moved = base.join("Moved");
    app.library = Ok(None);
    std::fs::rename(&root, &moved).unwrap();
    // Looked at before the move is noted, as another copy of the app
    // starting just then does (#4725).
    start(&mut app);
    assert!(app.last_run.kept[0].streamed_to.is_none());
    app.paths_moved(&root, &moved);
    start(&mut app);
    is_a_copy(&mut app, "the Watches folder moved");
    let now = app.last_run.kept[0].streamed_to.clone().unwrap();
    assert!(now.starts_with(&moved), "{}", now.display());
    drop(app);
    let _ = std::fs::remove_dir_all(&left);
    let _ = std::fs::remove_dir_all(&base);
}

/// The take deleted in Watches, or its sound removed there: the notice says
/// so at once. Gone some other way since the start, Open Take opens nothing,
/// gives no error, and the notice then says so (#4563).
#[test]
fn an_unsaved_copy_whose_take_is_deleted_is_offered_as_never_saved() {
    let in_watches: fn(&mut TimegrapherApp, &Path) = |app, take| {
        app.answer_take_ask(watches::Ask::Delete {
            take: take.to_path_buf(),
            bytes: 0,
        });
        assert!(!take.exists(), "{:?}", app.message);
    };
    let sound_removed: fn(&mut TimegrapherApp, &Path) = |app, take| {
        std::fs::write(take.join(MANIFEST), "[[recording]]\nfile = \".\"\n").unwrap();
        app.start_take_keep(take.to_path_buf());
        while app.bench.keeping.take_keep.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll_take_keep();
        }
        let (said, _) = app.message.clone().unwrap();
        assert!(said.starts_with("Removed the sound"), "{said}");
    };
    let elsewhere: fn(&mut TimegrapherApp, &Path) = |app, take| {
        std::fs::remove_dir_all(take).unwrap();
        app.message = None;
        kept_says(app, Some("Open Take"));
        assert!(app.message.is_none(), "{:?}", app.message);
    };
    let never = "Sound from an earlier session wasn't saved";
    for (case, (lose, words)) in [
        (in_watches, never),
        (sound_removed, "the take there lacks 0:52 of its sound"),
        (elsewhere, never),
    ]
    .into_iter()
    .enumerate()
    {
        let base =
            std::env::temp_dir().join(format!("otg-take-deleted-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Kermit")).unwrap();
        let takes = lib.find("Kermit").unwrap().dir.join("takes");
        drop(lib);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (left, take) = left_in(&base.join("unsaved"), &app, &takes);
        app.use_library(Some(root));
        app.last_run.kept = kept_sounds(&base.join("unsaved"));
        let said = kept_says(&mut app, None);
        assert!(said.contains("Open Take"), "{case}: {said}");
        // Another's sound offered first is no reason not to look at this one's.
        let first = case < 2;
        if first {
            let other = base.join("other");
            left_in(&other, &app, &base.join("elsewhere"));
            app.last_run.kept.splice(0..0, kept_sounds(&other));
        }
        lose(&mut app, &take);
        if first {
            let other = app.last_run.kept.remove(0);
            assert!(other.streamed_to.is_some() && other.take_lacks.is_none());
        }
        let said = kept_says(&mut app, None);
        assert!(said.contains(words), "{case}: {said}");
        assert!(!said.contains("Open Take"), "{case}: {said}");
        assert!(left.is_dir());
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The Watches folder being moved, a take in it is for a moment at neither
/// place: Open Take and Delete Copy… wait for the move, and the sound is
/// still known as a copy once it ends and at the next start (Felix 91 on
/// #4569).
#[test]
fn an_unsaved_copys_take_is_not_looked_for_while_it_is_moved() {
    let base = std::env::temp_dir().join(format!("otg-copy-moving-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, moved) = (base.join("Timegrapher Data"), base.join("Moved"));
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Kermit")).unwrap();
    let takes = lib.find("Kermit").unwrap().dir.join("takes");
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (left, _) = left_in(&scratch_dir(), &app, &takes);
    app.use_library(Some(root.clone()));
    // Other tests leave sound in the same folder: this one's alone.
    let start = |app: &mut TimegrapherApp| {
        app.last_run.kept = kept_sounds(&scratch_dir());
        app.last_run.kept.retain(|k| k.dir == left);
        assert_eq!(app.last_run.kept.len(), 1);
    };
    start(&mut app);
    let (tx, rx) = std::sync::mpsc::channel();
    app.library_moving = Some((moved.clone(), rx));
    // Windows moves no folder with an open file in it, as its lock is.
    if let Ok(Some(l)) = &mut app.library {
        l.unlock();
    }
    timegrapher_core::recorder::rename_settled(&root, &moved).unwrap();
    for button in ["Open Take", "Delete Copy…"] {
        app.message = None;
        kept_says(&mut app, Some(button));
        let said = app.message.as_ref().map(|m| m.0.as_str());
        assert!(said.is_some_and(|m| m.contains("moved")), "{said:?}");
        assert!(app.last_run.kept_delete_ask.is_none());
    }
    app.look_at_their_takes();
    tx.send(Ok(None)).unwrap();
    app.poll_library_move(&egui::Context::default());
    for when in ["moved", "at the next start"] {
        let said = kept_says(&mut app, None);
        assert!(said.contains("Open Take"), "{when}: {said}");
        let now = app.last_run.kept[0].streamed_to.clone().unwrap();
        assert!(now.starts_with(&moved), "{when}: {}", now.display());
        start(&mut app);
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&left);
    let _ = std::fs::remove_dir_all(&base);
}

/// Another recording in the take's place before the app starts (#4493):
/// what is left is offered as sound never saved, from the first. A take
/// whose `session.json` can't tell is never said to hold it.
#[test]
fn another_recording_in_the_takes_place_is_not_its_take() {
    let base = std::env::temp_dir().join(format!("otg-other-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (_, take) = left_with_its_take(&app, &base);
    let left = |app: &mut TimegrapherApp| {
        app.last_run.kept = kept_sounds(&base.join("unsaved"));
        kept_says(app, None)
    };
    assert!(left(&mut app).contains("Delete Copy…"));
    let json = take.join("session.json");
    let own = std::fs::read(&json).unwrap();
    std::fs::write(&json, "torn").unwrap();
    let said = left(&mut app);
    assert!(said.contains("may lack some of its sound"), "{said}");
    std::fs::write(&json, own).unwrap();
    assert!(left(&mut app).contains("Delete Copy…"));
    put_another_take(&take);
    let said = left(&mut app);
    assert!(said.contains("wasn't saved"), "{said}");
    assert!(!said.contains("Delete Copy…"), "{said}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// An unsaved take's notice names no station where the take gives no
/// input, though a station has none set either, or with one station
/// (#3453).
#[test]
fn an_unsaved_take_names_no_station_it_cannot_tell() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    app.stations[0].mic = None;
    app.stations[1].mic = Some("coreaudio:b".into());
    let mut k = KeptSound {
        dir: PathBuf::new(),
        started: None,
        duration_s: None,
        bytes: 0,
        streamed_to: None,
        take_lacks: None,
        parts: false,
        partial: false,
        device_id: Some("coreaudio:b".into()),
    };
    assert_eq!(app.kept_lead(&k), "This take was recorded on Station 2. ");
    k.device_id = None;
    assert_eq!(app.kept_lead(&k), "");
    app.stations.remove(0);
    k.device_id = Some("coreaudio:b".into());
    assert_eq!(app.kept_lead(&k), "");
}

/// Press `button` in the unsaved take's notice.
fn press_kept(app: &mut TimegrapherApp, button: &str) {
    let ctx = super::tests::themed();
    let mut at = None;
    for frame in 0..4 {
        let mut events = Vec::new();
        if let Some(pos) = at.filter(|_| frame == 3) {
            events.push(egui::Event::PointerMoved(pos));
            events.extend([true, false].map(|pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }));
        }
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.kept_notice(ui));
        });
        if frame < 3 {
            at = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == button => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            });
            assert!(frame == 0 || at.is_some(), "no {button}");
        }
    }
}

/// The unsaved takes found at launch, and the crash an earlier run ended
/// with, are offered in the status bar of every station's tab (#3685).
#[test]
fn what_an_earlier_run_left_is_offered_on_every_tab() {
    let base = std::env::temp_dir().join(format!("tg-app-kept-tabs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    for i in ["a", "b"] {
        let own = base.join(i);
        let mut r = Recorder::start(&own, app.info("Kept", 48000, 16)).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 6],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        r.flush().unwrap();
        drop(r);
        app.last_run.kept.extend(kept_sounds(&own));
    }
    app.last_run.crash = Some(base.join("crash.txt"));
    app.add_station();
    let ctx = super::tests::themed();
    let offered = |app: &mut TimegrapherApp| {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.status_notices(ui));
        });
        let texts: Vec<String> = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        ["2 Unsaved Takes Found…", "Crashed Last Time…"]
            .map(|words| texts.iter().any(|t| t == words))
    };
    for station in [0, 1, 0] {
        app.show_station(station);
        assert_eq!(app.bench.station, station);
        assert_eq!(offered(&mut app), [true; 2], "station {station}");
    }
    // Later on one tab lets go of it on both.
    app.show_station(1);
    press_kept(&mut app, "Later");
    assert_eq!(app.last_run.kept.len(), 1);
    app.show_station(0);
    assert_eq!(offered(&mut app), [false, true]);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// An unsaved take opens on the tab of the station that recorded it, and
/// the takes still to look at go with it; with no station on its
/// microphone, or while that station listens, it opens on the one
/// showing. A station with sound of its own not saved asks first, on its
/// own tab (#3532).
#[test]
fn an_unsaved_take_opens_on_the_station_that_recorded_it() {
    let base = std::env::temp_dir().join(format!("tg-app-open-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    for (i, mic) in [(1, "coreaudio:b"), (0, "coreaudio:a")] {
        app.stations[i].mic = Some(mic.into());
        app.show_station(i);
        app.bench.recording.device = Some(mic.into());
    }
    assert_eq!(app.bench_count(), 2);
    for (i, mic) in (["coreaudio:b", "coreaudio:gone", "coreaudio:a"].into_iter()).enumerate() {
        let own = base.join(i.to_string());
        let mut r = Recorder::start(&own, app.info("Kept", 48000, 16)).unwrap();
        r.on_endpoint(Some(mic.into()), false).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 6],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        r.flush().unwrap();
        drop(r);
        app.last_run.kept.extend(kept_sounds(&own));
    }
    // The first was recording into its take as it went.
    let first = app.last_run.kept[0].dir.clone();
    let take = base.join("take");
    unsaved::copy_tree(&first, &take).unwrap();
    let note = first.join(timegrapher_core::recorder::STREAMED_TO);
    std::fs::write(note, take.to_string_lossy().as_bytes()).unwrap();
    app.last_run.kept[0].streamed_to = Some(take.clone());
    let kept = app.last_run.kept.clone();
    assert_eq!(kept.len(), 3);
    let path = |app: &TimegrapherApp| app.bench.recording.file_path.clone();
    let shown = |app: &TimegrapherApp| app.bench.station;
    let before = path(&app);

    press_kept(&mut app, "Open Take");
    assert_eq!(shown(&app), 1, "Station 2 recorded it");
    assert_eq!(path(&app), take.display().to_string());
    super::take_tab_tests::read_whole(&mut app);
    assert_eq!(app.last_run.kept, kept[1..], "the rest go with it");
    let left = app.bench_at(0);
    assert_eq!(left.recording.file_path, before, "Station 1 is as it was");

    press_kept(&mut app, "Open");
    assert_eq!(shown(&app), 1, "no station has its microphone");
    assert_eq!(path(&app), kept[1].dir.display().to_string());
    super::take_tab_tests::read_whole(&mut app);

    // Station 1 has sound of its own not saved.
    app.show_bench(0);
    app.bench.session.listen();
    let mut r = Recorder::start(&base.join("own"), app.info("Own", 48000, 16)).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 6],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.recording.quick_listen = false;
    assert!(app.needs_save_confirmation());
    // While it listens it is left at it, and the take opens here.
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.show_bench(1);
    let offered = app.last_run.kept.clone();
    press_kept(&mut app, "Open");
    assert_eq!(shown(&app), 1, "Station 1 listens");
    assert!(app.bench_at(0).running());
    app.show_bench(0);
    app.bench.recording.capture = None;
    app.show_bench(1);
    // Let go here, or it would show on this tab, which has it (#3943).
    app.new_session();
    app.last_run.kept = offered;
    press_kept(&mut app, "Open");
    assert_eq!(shown(&app), 0);
    assert!(
        matches!(&app.confirm, Some(Confirm::Open { path, .. }) if *path == kept[2].dir),
        "{:?}",
        app.confirm
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch whose file can't be read is not in the list, so a line there
/// names it, whether it is the only one or not, and is gone once the file
/// is put right (#4038).
#[test]
fn a_watch_that_cant_be_read_is_named_in_the_list() {
    let base = std::env::temp_dir().join(format!("tg-app-unread-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let file = (lib.add(&library::Watch::new("Alpha")).unwrap()).join(library::WATCH_FILE);
    let good = std::fs::read(&file).unwrap();
    std::fs::write(&file, "").unwrap();
    drop(lib);
    let mut app = synthetic(5.0, 0.0);
    app.use_library(Some(root.clone()));
    let ctx = super::tests::themed();
    let drawn = |app: &mut TimegrapherApp| {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.watch_pane(ui));
        });
        format!("{:?}", out.shapes)
    };
    let line = "Alpha can't be read";
    let alone = drawn(&mut app);
    assert!(alone.contains(line), "{alone}");
    assert!(!alone.contains("No watches yet"), "{alone}");
    let Ok(Some(lib)) = &mut app.library else {
        panic!("a library");
    };
    lib.add(&library::Watch::new("Beta")).unwrap();
    let both = drawn(&mut app);
    assert!(both.contains(line) && both.contains("Beta"), "{both}");
    // A search hides no line: what can't be read can't be searched.
    app.watches_view.watch_search = "Beta".into();
    assert!(drawn(&mut app).contains(line));
    app.watches_view.watch_search.clear();
    std::fs::write(&file, good).unwrap();
    app.scan_library();
    let right = drawn(&mut app);
    assert!(right.contains("Alpha") && !right.contains(line), "{right}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Open on an unsaved take's notice leaves Watches for the tab that shows
/// the take (#3992).
#[test]
fn an_unsaved_take_opened_from_watches_shows_its_tab() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let k = KeptSound {
        dir: std::env::temp_dir().join("otg-unsaved-from-watches-none"),
        started: None,
        duration_s: None,
        bytes: 0,
        streamed_to: None,
        take_lacks: None,
        parts: false,
        partial: false,
        device_id: None,
    };
    app.last_run.kept.push(k.clone());
    app.watches_view.view = View::Watches;
    app.open_kept(&k, &k.dir);
    assert_eq!(app.watches_view.view, View::Bench);
}

/// A Quick Listen left by a crash, opened from its notice and added to a
/// watch from the Save menu, copied or moved, is that watch's take: its row
/// has its positions and its figures, and it is read with the watch's lift
/// angle and beat rate, on the Bench too (#4398).
#[test]
fn an_unsaved_take_added_to_a_watch_has_its_settings_and_a_row() {
    let base = std::env::temp_dir().join(format!("otg-app-add-unsaved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut tank = library::Watch::new("Tank");
    (tank.lift, tank.bph) = (Some(48.0), Some(21_600));
    lib.add(&tank).unwrap();
    let plain = library::Watch::new("Plain");
    lib.add(&plain).unwrap();
    drop(lib);
    let cfg = SynthConfig {
        bph: 21_600,
        lift_deg: 48.0,
        duration_s: 150.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 284.0, |_| 0.0);
    // A watch that sets nothing too: the take has its clock log from then on.
    for (to, keep_original) in [(&tank, true), (&tank, false), (&plain, true)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let own = base.join(format!("scratch-{}-{keep_original}", to.name));
        let mut r = Recorder::start(&own, app.info("", audio.sample_rate, 16)).unwrap();
        let start = std::time::SystemTime::now();
        for (i, samples) in (0..).zip(audio.samples.chunks(audio.sample_rate as usize)) {
            if i == 75 {
                r.note("position CU").unwrap();
            }
            r.write(&timegrapher_core::capture::Block {
                samples: samples.to_vec(),
                // The sound card is 200 ppm (17 s/d) off the computer's clock.
                at: start + Duration::from_secs(i + 1).mul_f64(1.0002),
            })
            .unwrap();
        }
        r.flush().unwrap();
        drop(r);
        app.last_run.kept = kept_sounds(&own);
        press_kept(&mut app, "Open");
        super::take_tab_tests::read_whole(&mut app);
        assert_eq!((app.bench.take.lift_deg, app.bench.take.bph), (52.0, None));

        app.keep_into(&to.id);
        let Some(watches::Ask::Add { from, watch, .. }) = app.watches_view.take_ask.take() else {
            panic!("not asked");
        };
        app.answer_take_ask(watches::Ask::Add {
            from,
            watch,
            keep_original,
        });
        let t = Instant::now();
        while app.bench.keeping.take_add.is_some() && t.elapsed().as_secs() < 60 {
            app.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        let said = app.message.clone().unwrap().0;
        super::take_tab_tests::read_whole(&mut app);
        assert!(said.starts_with("Added \""), "{said}");
        let take = PathBuf::from(&app.bench.keeping.opened_path);
        let Ok(Some(lib)) = &app.library else {
            panic!("a library");
        };
        let e = lib.watch_of(&take).expect("the watch's take is on show");
        let row = e.takes.iter().find(|t| e.take_dir(t) == take).unwrap();
        assert_eq!(row.positions, ["DU", "CU"]);
        let shown = app.whole_take().expect("figures on the Bench").m;
        let row = library::reading(&take).expect("figures in its row");
        let bench = shown.rate_s_per_day.unwrap();
        let row_rate = row.rate_s_per_day.unwrap();
        assert!((bench - row_rate).abs() < 1.0, "{bench} {row_rate}");
        assert!(row_rate < -10.0, "read on its clock log: {row_rate}");
        let set = (app.bench.take.lift_deg, app.bench.take.bph);
        if to.lift.is_some() {
            assert_eq!(set, (48.0, Some(21_600)));
            for amp in [shown.amplitude_deg.unwrap(), row.amplitude_deg.unwrap()] {
                assert!((amp - 284.0).abs() < 3.0, "{amp}");
            }
        } else {
            assert_eq!(set, (52.0, None));
        }
        assert_eq!(row.position.as_deref(), Some("CU"));
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen left by a crash that moved, opened with Open Folder… and
/// put in a watch by its question: the take has the positions it was moved
/// through, and is asked only what neither its session.json nor the watch
/// says (#4469). One saved with only an assumed lift angle takes the watch's.
#[test]
fn a_take_put_in_a_watch_by_opens_question_keeps_its_positions() {
    let base = std::env::temp_dir().join(format!("otg-app-ask-moved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut tank = library::Watch::new("Tank");
    tank.calibre = Some("Own Movement".into());
    (tank.lift, tank.bph) = (Some(48.0), Some(21_600));
    let plain = library::Watch::new("Plain");
    lib.add(&tank).unwrap();
    lib.add(&plain).unwrap();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    let mut r = Recorder::start(&base.join("unsaved"), app.info("", 48_000, 16)).unwrap();
    let start = std::time::SystemTime::now();
    for s in 1..=90 {
        if s == 46 {
            r.note("position CU").unwrap();
        }
        let at = start + Duration::from_secs(s);
        let samples = vec![0.0; 48_000];
        r.write(&timegrapher_core::capture::Block { samples, at })
            .unwrap();
    }
    r.flush().unwrap();
    let unsaved = r.dir().to_path_buf();
    drop(r);
    let saved = base.join("saved");
    std::fs::create_dir_all(&saved).unwrap();
    let sound = timegrapher_core::audio::Audio {
        samples: vec![0.0; 48_000],
        sample_rate: 48_000,
    };
    timegrapher_core::audio::write_wav(&saved.join("audio-001.wav"), &sound).unwrap();
    let says =
        "lift = 52.0\nlift_known = false\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    std::fs::write(saved.join(MANIFEST), says).unwrap();
    let moved: &[&str] = &["DU", "CU"];
    for (from, to, asks, lift, positions) in [
        (&unsaved, &tank, false, (48.0, true), moved),
        (&unsaved, &plain, true, (52.0, false), moved),
        (&saved, &tank, false, (48.0, true), &["DU"]),
    ] {
        let tag = format!("{} into {}", file_name(from), to.name);
        let mut a = app.open_ask_for(from).expect("asked");
        (a.add, a.new_watch, a.watch) = (true, false, Some(to.id.clone()));
        a.started = "2026-10-22 14:30".into();
        let need = app.open_need(&a);
        let want = OpenNeed {
            bph: asks,
            lift: asks,
            position: false,
            started: from == &saved,
        };
        assert_eq!(need, want, "{tag}");
        a.bph = Some(21_600);
        app.answer_open_ask(a, need);
        assert!(app.bench.keeping.open_ask.is_none(), "{tag}");
        let take = PathBuf::from(&app.bench.keeping.opened_path);
        let Ok(Some(lib)) = &app.library else {
            panic!("a library");
        };
        let e = lib.watch_of(&take).expect("in the watch");
        assert_eq!(e.watch.id, to.id, "{tag}");
        let row = e.takes.iter().find(|t| e.take_dir(t) == take).unwrap();
        assert_eq!(row.positions, positions, "{tag}");
        let (m, _) = read_manifest(&take).unwrap().expect("a session file");
        let set = (m.lift.unwrap(), m.lift_known.unwrap());
        assert_eq!((set, m.bph), (lift, Some(21_600)), "{tag}");
        assert_eq!(m.watch.as_deref(), Some(to.name.as_str()), "{tag}");
        // The beat rate stands though the take was recorded on Auto.
        assert!(!timegrapher_core::set_rate::recorded_on_auto(&take));
        if positions == moved {
            let spans: Vec<_> = (m.recordings.iter().map(|e| (e.start_s, e.end_s))).collect();
            let moves = [
                (Some(0.0), Some(45.0)),
                (Some(45.0 + timegrapher_core::take::SETTLE_S), None),
            ];
            assert_eq!(spans, moves, "{tag}");
        }
        app.stop_listening();
        super::take_tab_tests::read_whole(&mut app);
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen left by a crash that was heard where nobody knew, put in a
/// watch by the question **Open Folder…** asks: all of it is read in the
/// position answered there.
#[test]
fn a_position_answered_as_an_unsaved_take_is_added_is_read() {
    let base = std::env::temp_dir().join(format!("otg-app-ask-nowhere-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut tank = library::Watch::new("Tank");
    (tank.lift, tank.bph) = (Some(48.0), Some(21_600));
    lib.add(&tank).unwrap();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    // Begun in no position, so its folder isn't named by one.
    let mut info = app.info("", 48_000, 16);
    info.position.clear();
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.not_known_from(0.0).unwrap();
    let start = std::time::SystemTime::now();
    for s in 1..=60 {
        let at = start + Duration::from_secs(s);
        let samples = vec![0.0; 48_000];
        r.write(&timegrapher_core::capture::Block { samples, at })
            .unwrap();
    }
    r.flush().unwrap();
    let mut a = app.open_ask_for(r.dir()).expect("asked");
    drop(r);
    (a.add, a.new_watch, a.watch) = (true, false, Some(tank.id.clone()));
    let need = app.open_need(&a);
    assert!(need.position);
    a.position = Some(Position::CrownLeft);
    app.answer_open_ask(a, need);
    let take = PathBuf::from(&app.bench.keeping.opened_path);
    let (m, _) = read_manifest(&take).unwrap().expect("a session file");
    let read: Vec<_> = (m.recordings.iter())
        .map(|e| (e.position.as_deref(), e.masked.len()))
        .collect();
    assert_eq!(read, [(Some("CL"), 0)]);
    app.stop_listening();
    super::take_tab_tests::read_whole(&mut app);
    assert_eq!(app.bench.take.masked, [], "the take on show");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take saved with no calibre, its settings left out or as the app saves a
/// Quick Listen's, added to a watch that has one: the card, its file and its
/// row in Watches are read with that watch's settings at once, as it opens
/// from there (#4647). One that names its own calibre keeps its own.
#[test]
fn a_take_that_names_no_calibre_is_read_as_its_watchs_once_added() {
    let base = std::env::temp_dir().join(format!("otg-app-add-bare-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut tank = library::Watch::new("Tank");
    tank.calibre = Some("Own Movement".into());
    (tank.lift, tank.bph) = (Some(46.0), Some(28_800));
    lib.add(&tank).unwrap();
    drop(lib);
    let cfg = SynthConfig {
        lift_deg: 46.0,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 250.0, |_| 0.0);
    let quick = "lift = 52.0\nlift_known = false\n";
    let named = "calibre = \"Another\"\nlift = 50.0\nbph = 28800\n";
    for (i, (says, keep_original)) in [("", true), ("", false), (quick, true), (named, true)]
        .into_iter()
        .enumerate()
    {
        let from = base.join(format!("take {i}"));
        std::fs::create_dir_all(&from).unwrap();
        timegrapher_core::audio::write_wav(&from.join("audio-001.wav"), &audio).unwrap();
        let text = format!("{says}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n");
        std::fs::write(from.join(MANIFEST), text).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        app.open_recording(&from, false);
        super::take_tab_tests::read_whole(&mut app);
        app.start_take_add(from, tank.id.clone(), keep_original);
        let t = Instant::now();
        while app.bench.keeping.take_add.is_some() && t.elapsed().as_secs() < 60 {
            app.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        let (calibre, lift) = match says == named {
            true => ("Another", 50.0),
            false => ("Own Movement", 46.0),
        };
        let take = PathBuf::from(&app.bench.keeping.opened_path);
        assert!(take.starts_with(&root), "{i}: {:?}", app.message);
        for opened_again in [false, true] {
            if opened_again {
                app.open_recording(&take, false);
            }
            super::take_tab_tests::read_whole(&mut app);
            let on = &app.bench.take;
            let set = (on.calibre.as_str(), on.lift_deg, on.bph);
            assert_eq!(set, (calibre, lift, Some(28_800)), "{i} {opened_again}");
            let card = app.whole_take().expect("figures").m.amplitude_deg.unwrap();
            let row = library::reading(&take).unwrap().amplitude_deg.unwrap();
            assert!((card - row).abs() < 1.0, "{i} {opened_again}: {card} {row}");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A lift angle, a beat rate or a calibre picked on the cards for a take
/// outside Watches, then the take added to a watch: the pick stays, on the
/// card, in the take's file and in its row, not the watch's (#4679), where
/// the watch has a calibre and where it has none.
#[test]
fn a_pick_not_saved_yet_stays_when_the_take_is_added_to_a_watch() {
    let base = std::env::temp_dir().join(format!("otg-app-add-pick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut tank = library::Watch::new("Tank");
    tank.calibre = Some("Own Movement".into());
    (tank.lift, tank.bph) = (Some(46.0), Some(28_800));
    let mut plain = library::Watch::new("Plain");
    plain.lift = Some(46.0);
    lib.add(&tank).unwrap();
    lib.add(&plain).unwrap();
    drop(lib);
    let audio = generate(&SynthConfig::default(), |_| 250.0, |_| 0.0);
    type Pick = fn(&mut TimegrapherApp);
    let picks: [(&str, Pick, _); 3] = [
        ("lift", |a| a.pick_lift(49.0), ("", 49.0, 28_800)),
        ("rate", |a| a.pick_bph(Some(21_600)), ("", 52.0, 21_600)),
        (
            "calibre",
            |a| a.pick_calibre("ETA 2824-2".into()),
            ("ETA 2824-2", 50.0, 28_800),
        ),
    ];
    let add = |app: &mut TimegrapherApp, w: &library::Watch, from: &Path| {
        app.start_take_add(from.to_path_buf(), w.id.clone(), true);
        let t = Instant::now();
        while app.bench.keeping.take_add.is_some() && t.elapsed().as_secs() < 60 {
            app.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let cases = [(&tank, 46.0), (&plain, 52.0)];
    let cases = cases.iter().flat_map(|c| picks.map(|p| (c, p)));
    for (&(w, bare), (what, pick, want)) in cases {
        let what = &format!("{what}, {}", w.name);
        let from = base.join(what);
        std::fs::create_dir_all(&from).unwrap();
        timegrapher_core::audio::write_wav(&from.join("audio-001.wav"), &audio).unwrap();
        let text = "bph = 28800\nlift = 52.0\nlift_known = false\n\n\
                    [[recording]]\nfile = \".\"\nposition = \"DU\"\n";
        std::fs::write(from.join(MANIFEST), text).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        app.open_recording(&from, false);
        super::take_tab_tests::read_whole(&mut app);
        pick(&mut app);
        super::take_tab_tests::read_whole(&mut app);
        let now = |app: &TimegrapherApp| {
            let t = &app.bench.take;
            (t.calibre.clone(), t.lift_deg, t.bph.unwrap())
        };
        let want = (want.0.to_string(), want.1, want.2);
        assert_eq!(now(&app), want, "{what}: picked");
        add(&mut app, w, &from);
        super::take_tab_tests::read_whole(&mut app);
        assert_eq!(now(&app), want, "{what}: {:?}", app.message);
        let take = PathBuf::from(&app.bench.keeping.opened_path);
        assert!(take.starts_with(&root), "{what}: {:?}", app.message);
        let (m, _) = read_manifest(&take).unwrap().expect("a session file");
        let file = (
            m.calibre.unwrap_or_default(),
            m.lift.unwrap(),
            m.bph.unwrap(),
        );
        assert_eq!(file, want, "{what}: the file");
        let amp = |r: Option<f64>| r.map(f64::round);
        let card = app.whole_take().and_then(|s| s.m.amplitude_deg);
        let row = library::reading(&take).unwrap().amplitude_deg;
        assert_eq!(amp(card), amp(row), "{what}: its row");
        let was = std::fs::read_to_string(from.join(MANIFEST)).unwrap();
        assert_eq!(was, text, "{what}: the original");
        // Another take, not on show, added: nothing picked goes into it.
        let other = base.join(format!("{what}, another"));
        std::fs::rename(&from, &other).unwrap();
        add(&mut app, w, &other);
        let other = take.with_file_name(other.file_name().unwrap());
        let (m, _) = read_manifest(&other).unwrap().expect("a session file");
        assert_eq!(m.lift, Some(bare), "{what}: another take");
        assert_eq!(now(&app), want, "{what}: still on show");
        if w.calibre.is_none() {
            app.open_recording(&take, false);
            super::take_tab_tests::read_whole(&mut app);
            assert_eq!(now(&app), want, "{what}: opened again");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A folder of takes added to a watch, a lift angle picked for the one of
/// them on show: the pick goes into the folder's file and each take's, as
/// they are read alike, and none is the watch's. Where one of them has a
/// lift angle or a beat rate of its own, all stay as they are (#4679).
#[test]
fn a_pick_goes_into_each_take_of_a_folder_added_to_a_watch() {
    let base = std::env::temp_dir().join(format!("otg-app-add-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut tank = library::Watch::new("Tank");
    tank.calibre = Some("Own Movement".into());
    (tank.lift, tank.bph) = (Some(46.0), Some(28_800));
    lib.add(&tank).unwrap();
    drop(lib);
    let audio = generate(&SynthConfig::default(), |_| 250.0, |_| 0.0);
    let bare = "bph = 28800\nlift = 52.0\nlift_known = false\n";
    let own_rate = "bph = 21600\nlift = 52.0\nlift_known = false\n";
    for (name, own, want) in [
        ("bare", bare, [49.0; 3]),
        ("own lift", "lift = 44.0\n", [52.0, 52.0, 44.0]),
        ("own rate", own_rate, [52.0; 3]),
    ] {
        let from = base.join(name);
        let list = "\n[[recording]]\nfile = \"a\"\n\n[[recording]]\nfile = \"b\"\n";
        for (take, says) in [("a", bare), ("b", own)] {
            let dir = from.join(take);
            std::fs::create_dir_all(&dir).unwrap();
            timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
            let text = format!("{says}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n");
            std::fs::write(dir.join(MANIFEST), text).unwrap();
        }
        std::fs::write(from.join(MANIFEST), format!("{bare}{list}")).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        app.open_recording(&from.join("a"), false);
        super::take_tab_tests::read_whole(&mut app);
        app.pick_lift(49.0);
        app.start_take_add(from, tank.id.clone(), false);
        super::take_tab_tests::read_whole(&mut app);
        let a = PathBuf::from(&app.bench.keeping.opened_path);
        assert!(a.starts_with(&root), "{name}: {:?}", app.message);
        let dir = a.parent().unwrap();
        let lifts = [dir.to_path_buf(), dir.join("a"), dir.join("b")].map(|d| {
            let text = std::fs::read_to_string(d.join(MANIFEST)).unwrap();
            toml::from_str::<Manifest>(&text).unwrap().lift.unwrap()
        });
        assert_eq!(lifts, want, "{name}");
        assert_eq!(app.bench.take.lift_deg, 49.0, "{name}: the card");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A folder of two takes added to a watch, a lift angle picked for the one
/// on show, whose file gives a beat rate: the other, whose file gives none,
/// gets the lift angle and stays on Auto (#4692). A beat rate picked too goes
/// into both.
#[test]
fn a_take_with_no_beat_rate_stays_on_auto_when_its_folder_is_added_to_a_watch() {
    let base = std::env::temp_dir().join(format!("otg-app-add-auto-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut tank = library::Watch::new("Tank");
    tank.calibre = Some("Own Movement".into());
    (tank.lift, tank.bph) = (Some(46.0), Some(28_800));
    lib.add(&tank).unwrap();
    drop(lib);
    let audio = generate(&SynthConfig::default(), |_| 250.0, |_| 0.0);
    let bare = "lift = 52.0\nlift_known = false\n";
    for (name, rate, want) in [
        ("lift", None, [None, Some(21_600), None]),
        ("lift and rate", Some(18_000), [Some(18_000); 3]),
    ] {
        let from = base.join(name);
        for (take, says) in [("a", "bph = 21600\n"), ("b", "")] {
            let dir = from.join(take);
            std::fs::create_dir_all(&dir).unwrap();
            timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
            let text = format!("{says}{bare}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n");
            std::fs::write(dir.join(MANIFEST), text).unwrap();
        }
        let list = "\n[[recording]]\nfile = \"a\"\n\n[[recording]]\nfile = \"b\"\n";
        std::fs::write(from.join(MANIFEST), format!("{bare}{list}")).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        app.open_recording(&from.join("a"), false);
        super::take_tab_tests::read_whole(&mut app);
        if rate.is_some() {
            app.pick_bph(rate);
            super::take_tab_tests::read_whole(&mut app);
        }
        app.pick_lift(49.0);
        app.start_take_add(from, tank.id.clone(), false);
        super::take_tab_tests::read_whole(&mut app);
        let a = PathBuf::from(&app.bench.keeping.opened_path);
        assert!(a.starts_with(&root), "{name}: {:?}", app.message);
        let dir = a.parent().unwrap();
        let files = [dir.to_path_buf(), dir.join("a"), dir.join("b")].map(|d| {
            let text = std::fs::read_to_string(d.join(MANIFEST)).unwrap();
            toml::from_str::<Manifest>(&text).unwrap()
        });
        assert_eq!(files.each_ref().map(|m| m.lift), [Some(49.0); 3], "{name}");
        assert_eq!(files.each_ref().map(|m| m.bph), want, "{name}");
        assert_eq!(app.bench.take.bph, want[1], "{name}: the card");
    }
    let _ = std::fs::remove_dir_all(&base);
}
