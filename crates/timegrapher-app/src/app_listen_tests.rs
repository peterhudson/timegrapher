//! The Listen card's Stop and Listen button, which share one place,
//! and the Save menu beside it.

use super::tests::{queued_capture, save_failure_fixture};
use super::*;

/// A Quick Listen still heard is kept in a watch from Save's Keep in a
/// Watch without stopping (#743): listening goes on, the take is the
/// watch's from then, with its calibre, and Stop saves it into the watch.
#[test]
fn a_quick_listen_heard_is_kept_in_a_watch_and_goes_on() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let mut pepsi = library::Watch::new("Pepsi");
    pepsi.calibre = Some(c.calibre.clone());
    lib.add(&pepsi).unwrap();
    drop(lib);
    let takes = root.join("Pepsi").join(library::TAKES);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    assert!(app.quick_listen_ready(true));
    assert!(app.bench.take.calibre.is_empty());
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 5],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running() && app.bench.session.allows(Action::Save));
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut time = 0.0;
    let mut pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        time += 0.25;
        let input = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.save_menu(ui, 32.0));
        });
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()).center(),
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let click = |at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    };
    pass(&mut app, Vec::new());
    // The Save button at the panel's top left: its menu opens.
    pass(&mut app, click(egui::pos2(8.0 + 16.0, 8.0 + 16.0)));
    let drawn = pass(&mut app, Vec::new());
    let pepsi = drawn
        .iter()
        .find(|t| t.0 == "Pepsi")
        .unwrap_or_else(|| panic!("{drawn:?}"))
        .1;
    assert!(drawn.iter().any(|t| t.0 == "New Watch…"), "{drawn:?}");
    // Over the watch: what keeping it there does.
    let mut said = false;
    pass(&mut app, vec![egui::Event::PointerMoved(pepsi)]);
    for _ in 0..8 {
        let drawn = pass(&mut app, Vec::new());
        said |= drawn.iter().any(|t| t.0 == KEEP_HEARD_HINT);
    }
    assert!(said, "the hover says listening goes on");
    // A click on it: the take is Pepsi's, still heard, nothing saved yet.
    pass(&mut app, click(pepsi));
    pass(&mut app, Vec::new());
    assert!(app.running(), "listening goes on");
    assert!(!app.bench.recording.quick_listen && app.bench.take.watch == "Pepsi");
    assert_eq!(
        app.open_watch().map(|e| e.watch.name.as_str()),
        Some("Pepsi")
    );
    assert_eq!(app.bench.take.calibre, c.calibre);
    assert!(app.bench.session.saved_to().is_none());
    assert!(std::fs::read_dir(&takes).map_or(0, |d| d.count()) == 0);
    // Stop saves it into Pepsi, as a take of Pepsi.
    app.bench.recording.capture = None;
    app.stop_listening();
    app.wait_for_save();
    assert_eq!(std::fs::read_dir(&takes).map_or(0, |d| d.count()), 1);
    assert!(app
        .bench
        .session
        .saved_to()
        .is_some_and(|p| p.starts_with(&takes)));
    let _ = std::fs::remove_dir_all(&base);
}

/// Each text a frame draws, with its centre.
fn drawn_at(out: &egui::FullOutput) -> Vec<(String, egui::Pos2)> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()).center(),
            )),
            _ => None,
        })
        .collect()
}

/// A click at `at`, pressed and let go within one frame.
fn click_at(at: egui::Pos2) -> Vec<egui::Event> {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(at), button(true), button(false)]
}

/// The Watch line's menu keeps a Quick Listen still heard in the watch
/// picked there (#743, Trevor's HOLD): listening goes on, and the take is
/// that watch's.
#[test]
fn a_quick_listen_heard_is_kept_in_a_watch_from_the_watch_line() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-line-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running() && app.bench.recording.quick_listen);
    let ctx = theme_ctx();
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        drawn_at(&ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.watch_line_menu(ui, false));
        }))
    };
    pass(&mut app, Vec::new());
    let drawn = pass(&mut app, Vec::new());
    let at = drawn
        .iter()
        .find(|t| t.0 == "Pepsi")
        .unwrap_or_else(|| panic!("{drawn:?}"))
        .1;
    pass(&mut app, click_at(at));
    pass(&mut app, Vec::new());
    assert!(app.running(), "listening goes on");
    assert!(!app.bench.recording.quick_listen && app.bench.take.watch == "Pepsi");
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// A recording played and still heard goes into a watch only once it
/// ends: Save's Keep in a Watch items are greyed and say why, so a pick
/// is never a silent no-op (Trevor's HOLD: kept from before #743).
#[test]
fn keep_in_a_watch_waits_for_a_played_recording_to_end() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-played-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = base.join("empty-input.wav").display().to_string();
    assert!(app.running() && !app.bench.recording.quick_listen);
    assert!(app.addable_take().is_some());
    let ctx = theme_ctx();
    let mut time = 0.0;
    let mut pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        time += 0.25;
        let input = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        drawn_at(&ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.save_menu(ui, 32.0));
        }))
    };
    pass(&mut app, Vec::new());
    // The Save button at the panel's top left: its menu opens.
    pass(&mut app, click_at(egui::pos2(8.0 + 16.0, 8.0 + 16.0)));
    let drawn = pass(&mut app, Vec::new());
    let pepsi = drawn
        .iter()
        .find(|t| t.0 == "Pepsi")
        .unwrap_or_else(|| panic!("{drawn:?}"))
        .1;
    // Over the watch: greyed, it says why.
    let mut said = false;
    pass(&mut app, vec![egui::Event::PointerMoved(pepsi)]);
    for _ in 0..8 {
        let drawn = pass(&mut app, Vec::new());
        said |= drawn.iter().any(|t| t.0 == KEEP_AFTER_STOP);
    }
    assert!(said, "the hover says why");
    // A click on it keeps nothing and changes no watch.
    pass(&mut app, click_at(pepsi));
    pass(&mut app, Vec::new());
    assert!(app.watches_view.watch_open.is_none() && app.bench.keeping.keep_back.is_none());
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// A theme installed on a fresh context.
fn theme_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx
}

/// A take of a watch heard can't be moved to another watch: the Watch
/// line's other watches are greyed until Stop, and a pick there does
/// nothing.
#[test]
fn a_watchs_take_heard_keeps_its_watch() {
    let base = std::env::temp_dir().join(format!("tg-app-keep-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    lib.add(&library::Watch::new("Diver")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    let diver = lib.find("Diver").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running() && !app.bench.recording.quick_listen);
    app.line_pick(Some(diver.clone()), false);
    app.keep_in_watch(&diver);
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert_eq!(app.bench.take.watch, "Pepsi");
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// The Listen button's count starts at the frame after it first shows,
/// and a press counts only from [`LISTEN_SETTLE_S`] after that (#725).
#[test]
fn listen_counts_a_press_only_once_settled() {
    // First drawn with a press in it: aimed at Stop.
    let tap = listen_tap(None, 7.0, true);
    assert_eq!(tap, (f64::INFINITY, false));
    // The next frame ran long, and delivers a press made while it ran,
    // with Stop still on screen: the count starts, the press is Stop's.
    let tap = listen_tap(Some(tap), 8.0, true);
    assert_eq!(tap, (8.0, false));
    // A press just after: still not counted.
    let tap = listen_tap(Some(tap), 8.0 + LISTEN_SETTLE_S / 2.0, true);
    assert_eq!(tap, (8.0, false));
    // A press once settled arms it, and it stays armed to the release.
    let tap = listen_tap(Some(tap), 8.0 + LISTEN_SETTLE_S, true);
    assert_eq!(tap, (8.0, true));
    assert_eq!(listen_tap(Some(tap), 10.0, false), (8.0, true));
}

/// Taps on Stop while the app lags: the first stops, and the next, landing
/// on Listen in a long frame or a moment later, start nothing (#725).
#[test]
fn a_second_tap_on_stop_starts_nothing() {
    let (mut app, base) = save_failure_fixture("second-stop-tap");
    // No Watches folder to keep a take in, on every system: a counted tap
    // on Listen then says so, and never opens a folder in the real home.
    app.library = Err("none in this test".into());
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running() && app.bench.session.mic());
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut time = 0.0;
    let mut pass = |app: &mut TimegrapherApp, after: f64, events: Vec<egui::Event>| {
        time += after;
        let input = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.listen_buttons(ui, false));
        });
    };
    let at = egui::pos2(8.0 + LISTEN_BUTTON / 2.0, 8.0 + LISTEN_BUTTON / 2.0);
    let tap = || {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    };
    let quick = LISTEN_SETTLE_S / 5.0;
    pass(&mut app, quick, Vec::new());
    pass(&mut app, quick, tap());
    assert!(!app.running(), "the first tap stops");
    let stopped = (app.message.clone(), app.confirm.is_some());
    // Listen shows, and the frame after runs long, as a lagging app's
    // does: the second tap it delivers was made while Stop was on screen.
    pass(&mut app, quick, Vec::new());
    pass(&mut app, LISTEN_SETTLE_S * 2.0, tap());
    assert!(!app.running());
    assert_eq!((app.message.clone(), app.confirm.is_some()), stopped);
    // A third tap a moment later: still nothing.
    pass(&mut app, quick, tap());
    assert!(!app.running());
    assert_eq!((app.message.clone(), app.confirm.is_some()), stopped);
    // Once settled, a tap on Listen counts: it says why it can't listen.
    pass(&mut app, LISTEN_SETTLE_S, Vec::new());
    pass(&mut app, quick, tap());
    let said = app
        .message
        .as_ref()
        .map(|m| m.0.as_str())
        .unwrap_or_default();
    assert!(
        said.starts_with("Quick Listen can't keep its take"),
        "{said}"
    );
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen kept in Unsorted Takes records into it as it goes (Peter,
/// 5 Nov): each [`STREAM_EVERY_S`] more of sound is added to the take with
/// no Save Again, the Save menu says where it is saving and has no Save
/// Again, the status bar says it is saved, and Stop adds the last of it
/// with no question.
#[test]
fn a_kept_quick_listen_records_into_its_take() {
    let base = std::env::temp_dir().join(format!("tg-app-stream-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    let start = std::time::SystemTime::now();
    let mut heard = 0;
    let mut hear = |r: &mut Recorder, s: u64| {
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * s as usize],
            at: start + std::time::Duration::from_secs(heard),
        })
        .unwrap();
        heard += s;
    };
    hear(&mut r, 3);
    app.bench.session.recorder = Some(r);
    let _tx = queued_capture(&mut app, &base);
    // Not kept yet: nothing is saved as it goes.
    assert!(!app.streams());
    app.stream_tick();
    assert!(app.bench.keeping.saving.is_none());
    // Kept in Unsorted Takes, as the Save menu's Unsorted Takes does.
    assert!(app.saves_into_unsorted());
    app.save_again();
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let wav = take.join("audio-001.wav");
    let samples = |p: &std::path::Path| timegrapher_core::audio::load(p).unwrap().samples.len();
    assert_eq!(samples(&wav), 3 * 48000);
    assert!(
        app.streams(),
        "a kept Quick Listen heard records into its take"
    );
    assert_eq!(app.kept_place(), "Unsorted Takes");
    // Under STREAM_EVERY_S more: not yet.
    hear(app.bench.session.recorder.as_mut().unwrap(), 4);
    app.stream_tick();
    assert!(app.bench.keeping.saving.is_none());
    // Past it: the sound since is added, saying nothing.
    hear(app.bench.session.recorder.as_mut().unwrap(), 2);
    app.message = None;
    app.stream_tick();
    assert!(
        app.bench.keeping.saving.is_some(),
        "a save of the sound since"
    );
    app.wait_for_save();
    assert!(app.message.is_none(), "{:?}", app.message);
    assert_eq!(samples(&wav), 9 * 48000);
    assert_eq!(app.bench.session.saved_to(), Some(take.as_path()));
    assert!(app.unsaved_s() < 1.0);
    // Nothing to save again: File > Save is dimmed, saying where it saves.
    assert!(!app.menu_enabled(menus::MenuCommand::Save));
    // The status bar: saved, its hover saying where to.
    {
        let pal = theme::LIGHT;
        let r = app.bench.session.recorder.as_ref().unwrap();
        let (text, _, hover) = app.recording_state(r, &pal);
        assert_eq!(text, "Saved");
        assert!(hover.starts_with("Saving to Unsorted Takes:"), "{hover}");
    }
    // Stop adds the last of it, with no question.
    hear(app.bench.session.recorder.as_mut().unwrap(), 2);
    app.stop_listening();
    assert!(app.confirm.is_none());
    app.wait_for_save();
    assert!(!app.streams());
    assert!(!app.needs_save_confirmation());
    let flac = take.join("audio-001.flac");
    let kept = if flac.exists() { flac } else { wav };
    assert_eq!(samples(&kept), 11 * 48000);
    // #2052: the take deleted outside the app, the status bar drops
    // "Saved" once the window is back in front, and says Save keeps it.
    let state = |app: &TimegrapherApp| {
        let r = app.bench.session.recorder.as_ref().unwrap();
        let (text, _, hover) = app.recording_state(r, &theme::LIGHT);
        (text, hover)
    };
    assert_eq!(state(&app).0, "Saved");
    std::fs::remove_dir_all(&take).unwrap();
    let ctx = egui::Context::default();
    let back = egui::RawInput {
        events: vec![egui::Event::WindowFocused(true)],
        ..Default::default()
    };
    focus_mid_move_looks_at_nothing(&mut app, &base, &ctx, &back);
    let _ = ctx.run(back, |ctx| app.reread_library_on_focus(ctx));
    let (text, hover) = state(&app);
    assert_eq!(text, "Not saved");
    let again = "The take this sound was saved in no longer holds it. Save keeps it again.";
    assert_eq!(hover, again);
    let _ = std::fs::remove_dir_all(&base);
}

/// While the Watches folder moves, its files going is the move's own
/// removal: a focus looks at nothing there (#2664, Trevor 167 on #2725).
fn focus_mid_move_looks_at_nothing(
    app: &mut TimegrapherApp,
    root: &std::path::Path,
    ctx: &egui::Context,
    back: &egui::RawInput,
) {
    let (_tx, rx) = std::sync::mpsc::channel();
    app.library_moving = Some((root.to_path_buf(), rx));
    let _ = ctx.run(back.clone(), |ctx| app.reread_library_on_focus(ctx));
    app.library_moving = None;
    let r = app.bench.session.recorder.as_ref().unwrap();
    let (text, _, _) = app.recording_state(r, &theme::LIGHT);
    assert_eq!(text, "Saved", "not looked at mid-move");
}

/// A kept Quick Listen stopped keeps its sound in its take alone: the
/// session's own copy of the hour goes once it is kept as FLAC, and the
/// take reads whole (#2040). With the take deleted, Listen can't carry it
/// on, so it starts a new one.
#[test]
fn a_kept_quick_listen_stopped_keeps_its_sound_in_its_take_alone() {
    let (mut app, base, _capture) = listening("stopped-alone");
    let sounds = |d: &std::path::Path| {
        let mut v: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.starts_with("audio-"))
            .collect();
        v.sort();
        v
    };
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .keep_saved_hours_in_copy();
    app.save_again();
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(2, 3)).unwrap();
    let scratch = r.dir().to_path_buf();
    app.stop_listening();
    app.wait_for_save();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(std::time::Instant::now() < until, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(sounds(&scratch), Vec::<String>::new(), "no second copy");
    assert_eq!(sounds(&take), ["audio-001.flac"]);
    let flac = take.join("audio-001.flac");
    let heard = timegrapher_core::audio::load(&flac).unwrap().samples.len();
    assert_eq!(heard, 5 * 48000);
    assert!(app.saved_hours_reachable());
    // Stopped with the readings on show, as a Listen leaves it.
    app.bench.recording.live = Some(LiveAnalyzer::new(48_000, LiveConfig::default()));
    assert!(app.can_resume(), "carried on while its take is there");
    std::fs::remove_dir_all(&take).unwrap();
    assert!(!app.saved_hours_reachable());
    assert!(!app.can_resume());
    // Desmond on #2046: nor can it be saved anywhere, which says why.
    let other = base.join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    for save in [
        (|a: &mut TimegrapherApp, p: &std::path::Path| a.save_into(p)) as fn(&mut _, &_),
        |a, _| a.save_again(),
    ] {
        app.message = None;
        save(&mut app, &other);
        assert!(app.bench.keeping.saving.is_none());
        let said = app.message.as_ref().map(|m| m.0.as_str());
        let why = "This sound can't be saved\nIts earlier part was kept only in its take, \
                   and the take no longer holds it.";
        assert_eq!(said, Some(why));
        // Its first line fits the status bar whole (Hugh 4 on #2055).
        let short = super::readouts::error_short(why);
        assert_eq!(short, "This sound can't be saved…");
        // A refusal showing never has "Saved" beside it (Walter 11, #2052).
        let r = app.bench.session.recorder.as_ref().unwrap();
        let (text, _, hover) = app.recording_state(r, &theme::LIGHT);
        assert_eq!(text, "Can't be saved");
        let reason = "Its earlier part was kept only in its take, and the take no longer \
                      holds it.";
        assert_eq!(hover, reason);
    }
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    // Nor kept in a watch: the session stays a Quick Listen, saying why
    // once (Walter 7 on #2046).
    let pepsi = add_watch(&mut app, "Pepsi");
    app.message = None;
    app.keep_in_watch(&pepsi);
    assert!(app.bench.recording.quick_listen && app.watches_view.watch_open.is_none());
    assert!(app.bench.keeping.saving.is_none() && app.bench.keeping.after_save.is_empty());
    let said = app.message.as_ref().map(|m| m.0.as_str());
    let why = "This sound can't be saved\nIts earlier part was kept only in its take, \
               and the take no longer holds it.";
    assert_eq!(said, Some(why));
    assert_eq!(
        super::readouts::error_short(why),
        "This sound can't be saved…"
    );
    // Nor is New Watch…'s form opened to be filled in for nothing: the
    // refusal comes first (#2058).
    app.message = None;
    app.keep_in_new_watch();
    assert!(app.watches_view.watch_form.is_none() && !app.bench.keeping.keep_after_form);
    assert_eq!(app.message.as_ref().map(|m| m.0.as_str()), Some(why));
    let _ = std::fs::remove_dir_all(&base);
}

/// Trevor on #2046: the app stopped after an hour went to the take alone,
/// and the take was then deleted. What is left holds only the last part,
/// and the start notice, its Delete… and Open say so, not the whole take.
#[test]
fn sound_left_with_its_earlier_hours_gone_says_only_its_last_part_is_here() {
    let (mut app, base, _capture) = listening("partial-left");
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.keep_saved_hours_in_copy();
    r.pause().unwrap();
    app.save_again();
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(std::time::Instant::now() < until, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Carried on: 2 s more in the next hour, then the app stops.
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.resume("test");
    r.write(&silence(2, 10)).unwrap();
    r.flush().unwrap();
    let scratch = r.dir().to_path_buf();
    let left = base.join("after a crash");
    let copy = left.join(scratch.file_name().unwrap());
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(&scratch).unwrap().flatten() {
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), copy.join(e.file_name())).unwrap();
        }
    }
    std::fs::remove_dir_all(&take).unwrap();
    let kept = kept_sounds(&left);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].partial && kept[0].duration_s.is_none(), "{kept:?}");
    let notice = kept[0].notice();
    assert!(notice.contains("Only its last part is here"), "{notice}");
    assert!(!notice.contains(" long"), "{notice}");
    // And where the take is still there and lacks some of the sound.
    let mut full = kept[0].clone();
    full.streamed_to = Some(take.clone());
    full.take_lacks = Some("lacks 0:36 of its sound".into());
    let notice = full.notice();
    assert!(notice.contains("It holds only the last part"), "{notice}");
    app.last_run.kept = kept;
    let ctx = theme_ctx();
    let said = delete_says(&ctx, &mut app);
    assert!(
        said.iter()
            .any(|t| t.0.starts_with("This last part was never")),
        "{said:?}"
    );
    // Open reads what is there: the last 2 s.
    app.bench.recording.capture = None;
    app.open_recording(&copy, true);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let heard = app.bench.recording.live.as_ref().map(|l| l.duration_s());
    assert!(
        heard.is_some_and(|d| (d - 2.0).abs() < 0.5),
        "{heard:?} {:?}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen kept in Unsorted Takes with 9 s heard, its save into
/// the take of the last 6 s held part way, as a long copy would be, until
/// the sender returned sends (or 10 s pass); 2 s more heard since.
struct HeldSave {
    app: TimegrapherApp,
    base: PathBuf,
    take: PathBuf,
    go: std::sync::mpsc::Sender<()>,
    _capture: std::sync::mpsc::Sender<Event>,
}

/// Hold the save being written part way, as a long copy would be, until
/// the sender returned sends (or 10 s pass).
pub(super) fn hold_save(app: &mut TimegrapherApp) -> std::sync::mpsc::Sender<()> {
    let (go, held) = std::sync::mpsc::channel::<()>();
    let mut s = app
        .bench
        .keeping
        .saving
        .take()
        .expect("a save into the take");
    let copy = s.thread;
    s.thread = std::thread::spawn(move || {
        let _ = held.recv_timeout(std::time::Duration::from_secs(10));
        copy.join().unwrap()
    });
    app.bench.keeping.saving = Some(s);
    go
}

/// A Quick Listen heard for 3 s, its sound not yet kept.
pub(super) fn listening(name: &str) -> (TimegrapherApp, PathBuf, std::sync::mpsc::Sender<Event>) {
    let base = std::env::temp_dir().join(format!("tg-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&silence(3, 0)).unwrap();
    app.bench.session.recorder = Some(r);
    let capture = queued_capture(&mut app, &base);
    (app, base, capture)
}

/// `s` seconds of silence heard `at` seconds in.
pub(super) fn silence(s: u64, at: u64) -> timegrapher_core::capture::Block {
    timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * s as usize],
        at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_760_000_000 + at),
    }
}

/// A watch named `name` added to the Watches folder, by id.
fn add_watch(app: &mut TimegrapherApp, name: &str) -> String {
    match &mut app.library {
        Ok(Some(l)) => {
            l.add(&library::Watch::new(name)).unwrap();
            l.find(name).unwrap().watch.id.clone()
        }
        _ => unreachable!(),
    }
}

/// The folder a watch's takes are kept in.
fn takes_of(app: &TimegrapherApp, name: &str) -> PathBuf {
    match &app.library {
        Ok(Some(l)) => l.find(name).unwrap().dir.join(library::TAKES),
        _ => unreachable!(),
    }
}

/// The take folders in `dir`, none where it isn't there.
fn takes_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map_or(Vec::new(), |d| d.flatten().map(|e| e.path()).collect())
}

/// A lift angle picked for a Quick Listen saved in a folder, and not saved
/// there yet, stays when that folder is added to a watch, and Save Again
/// keeps it. With none picked the watch's is taken, also where only the
/// watch's own beat rate was picked (#4679).
#[test]
fn a_lift_picked_after_a_save_stays_when_the_take_is_added_to_a_watch() {
    type Pick = fn(&mut TimegrapherApp);
    let cases: [(&str, Pick, f64); 3] = [
        ("add-picked", |a| a.pick_lift(49.0), 49.0),
        ("add-bare", |_| (), 46.0),
        ("add-rate", |a| a.pick_bph(Some(28_800)), 46.0),
    ];
    for (tag, pick, want) in cases {
        let (mut app, base, _capture) = listening(tag);
        let mut tank = library::Watch::new("Tank");
        tank.calibre = Some("Own Movement".into());
        (tank.lift, tank.bph) = (Some(46.0), Some(28_800));
        let Ok(Some(lib)) = &mut app.library else {
            unreachable!()
        };
        lib.add(&tank).unwrap();
        app.stop_listening();
        app.save_into(&base.join("Elsewhere"));
        app.wait_for_save();
        pick(&mut app);
        let from = takes_in(&base.join("Elsewhere")).remove(0);
        app.start_take_add(from, tank.id.clone(), false);
        for save in [false, want == 49.0] {
            if save {
                app.save_again();
                app.wait_for_save();
            }
            let take = app.bench_take().unwrap();
            assert!(take.starts_with(takes_of(&app, "Tank")), "{tag}");
            let (m, _) = read_manifest(&take).unwrap().expect("a session file");
            assert_eq!((m.lift, m.lift_known), (Some(want), Some(true)), "{tag}");
            assert_eq!(app.bench.take.lift_deg, want, "{tag}: the card");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Quick Listen saved in a folder, stopped, then kept in a watch: the
/// take is in that watch, listed, its sound whole, and later saves go into
/// it there, while the folder's copy stays as it was saved (#4667). Asked
/// for while the folder's save is still written, and tried again after a
/// save into the watch that failed, it is the same.
#[test]
fn a_quick_listen_saved_in_a_folder_then_kept_in_a_watch_is_in_the_watch() {
    for (tag, waits, fails) in [
        ("folder-kept", true, false),
        ("folder-kept-at-once", false, false),
        ("folder-kept-again", true, true),
    ] {
        let (mut app, base, _capture) = listening(tag);
        let bravo = add_watch(&mut app, "Bravo");
        let takes = takes_of(&app, "Bravo");
        app.stop_listening();
        let folder = base.join("Elsewhere");
        app.save_into(&folder);
        if waits {
            app.wait_for_save();
        }
        if fails {
            let _ = std::fs::remove_dir_all(&takes);
            std::fs::write(&takes, "in the way").unwrap();
        }
        app.keep_in_watch(&bravo);
        app.wait_for_save();
        app.run_after_save();
        app.wait_for_save();
        if fails {
            assert!(app.message.as_ref().is_some_and(|m| m.1), "{tag}: said");
            std::fs::remove_file(&takes).unwrap();
            app.save_again();
            app.wait_for_save();
        }
        let copies = takes_in(&folder);
        assert_eq!(copies.len(), 1, "{tag}: {copies:?}");
        let (m, _) = read_manifest(&copies[0]).unwrap().expect("a session file");
        assert!(
            m.watch.is_none_or(|w| w.is_empty()),
            "{tag}: left as it was"
        );
        let kept = takes_in(&takes);
        assert_eq!(kept.len(), 1, "{tag}: {kept:?}");
        let (m, _) = read_manifest(&kept[0]).unwrap().expect("a session file");
        assert_eq!(m.watch.as_deref(), Some("Bravo"), "{tag}");
        assert_eq!(app.bench.session.saved_to(), Some(kept[0].as_path()));
        assert_eq!(app.open_watch().unwrap().takes.len(), 1, "{tag}: its row");
        for take in [&copies[0], &kept[0]] {
            let sound = recordings_in(take).unwrap();
            let heard = timegrapher_core::audio::load(&sound[0]).unwrap();
            assert_eq!(heard.samples.len(), 3 * 48000, "{tag}");
        }
        app.save_again();
        app.wait_for_save();
        assert_eq!(takes_in(&takes), kept, "{tag}: Save Again");
        // Save As elsewhere, once it is the watch's: Save Again goes there.
        let other = base.join("Other");
        app.save_into(&other);
        app.wait_for_save();
        app.save_again();
        app.wait_for_save();
        let at = app.bench.session.saved_to().unwrap();
        assert!(at.starts_with(&other), "{tag}: {}", at.display());
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The same kept while it is still heard: its sound goes into the watch
/// from then, all of it, not into the folder it was saved in (#4667).
#[test]
fn a_quick_listen_saved_in_a_folder_and_kept_as_it_is_heard_records_into_the_watch() {
    let (mut app, base, _capture) = listening("folder-heard");
    let bravo = add_watch(&mut app, "Bravo");
    let takes = takes_of(&app, "Bravo");
    let folder = base.join("Elsewhere");
    app.save_into(&folder);
    app.wait_for_save();
    app.keep_in_watch(&bravo);
    assert_eq!(app.kept_place(), "Bravo");
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(6, 3)).unwrap();
    app.stream_tick();
    app.wait_for_save();
    let seconds = |dir: &Path| {
        let sound = recordings_in(&takes_in(dir)[0]).unwrap();
        let heard = timegrapher_core::audio::load(&sound[0]).unwrap();
        heard.samples.len() / 48000
    };
    assert_eq!(takes_in(&takes).len(), 1, "{:?}", app.message);
    assert_eq!((seconds(&takes), seconds(&folder)), (9, 3));
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(2, 9)).unwrap();
    app.stop_listening();
    app.wait_for_save();
    assert_eq!(takes_in(&takes).len(), 1);
    assert_eq!((seconds(&takes), seconds(&folder)), (11, 3));
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch named `name`, with a calibre of its own and the lift angle `lift`,
/// added to the Watches folder.
fn add_set_watch(app: &mut TimegrapherApp, name: &str, lift: f64) -> library::Watch {
    let mut w = library::Watch::new(name);
    w.calibre = Some(format!("{name} Movement"));
    (w.lift, w.bph) = (Some(lift), Some(28_800));
    match &mut app.library {
        Ok(Some(l)) => l.add(&w).unwrap(),
        _ => unreachable!(),
    };
    w
}

/// What the session file of the one take in `takes` says of its watch,
/// calibre, lift angle and beat rate.
fn filed_as(takes: &Path) -> (String, String, Option<f64>, Option<u32>) {
    let takes = takes_in(takes);
    assert_eq!(takes.len(), 1, "{takes:?}");
    let (m, _) = read_manifest(&takes[0]).unwrap().expect("a session file");
    let (watch, calibre) = (m.watch.unwrap_or_default(), m.calibre.unwrap_or_default());
    (watch, calibre, m.lift, m.bph)
}

/// [`filed_as`] for a take read with all that `w` sets.
fn filed_under(w: &library::Watch) -> (String, String, Option<f64>, Option<u32>) {
    (w.name.clone(), w.calibre.clone().unwrap(), w.lift, w.bph)
}

/// The copy into a watch under way, ended as each frame polls for it.
fn copy_ends(app: &mut TimegrapherApp) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.bench.keeping.take_add.is_some() {
        assert!(std::time::Instant::now() < until, "the copy never ended");
        app.poll_take_add();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A Quick Listen saved in a folder, and that folder added to a watch while
/// it is still heard: the take in the watch has that watch's settings, on
/// the card and in its file, and after more is heard too (#4678).
#[test]
fn a_take_added_to_a_watch_while_heard_has_the_watchs_settings() {
    let (mut app, base, _capture) = listening("add-heard");
    let tank = add_set_watch(&mut app, "Tank", 46.0);
    let folder = base.join("Elsewhere");
    app.save_into(&folder);
    app.wait_for_save();
    app.start_take_add(takes_in(&folder).remove(0), tank.id.clone(), true);
    copy_ends(&mut app);
    let takes = takes_of(&app, "Tank");
    for more in [false, true] {
        if more {
            let r = app.bench.session.recorder.as_mut().unwrap();
            r.write(&silence(6, 3)).unwrap();
            app.stop_listening();
            app.save_again();
            app.wait_for_save();
            app.run_after_save();
            app.wait_for_save();
        }
        assert_eq!(filed_as(&takes), filed_under(&tank), "more heard: {more}");
        let on = &app.bench.take;
        assert_eq!((on.lift_deg, on.bph), (46.0, Some(28_800)), "{more}");
        assert_eq!(on.lift_context, (46.0, true), "{more}");
    }
    let sound = recordings_in(&takes_in(&takes)[0]).unwrap();
    let heard = timegrapher_core::audio::load(&sound[0]).unwrap();
    assert_eq!(heard.samples.len(), 9 * 48_000, "all of it");
    assert_eq!(filed_as(&folder).2, Some(DEFAULT_LIFT_DEG), "the original");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take saved in a folder that is being copied into Bravo is kept in Alpha
/// meanwhile, and the copy ends while the save into Alpha is written, or
/// once it failed: the take on show, and the one in Alpha, are Alpha's; the
/// copy is Bravo's (#4677). So too where it was to be moved to Bravo and is
/// left, in use, as the copy ends.
#[test]
fn a_take_kept_in_a_watch_while_copied_into_another_is_the_one_it_is_kept_in() {
    for (moves, fails) in [(false, false), (false, true), (true, false)] {
        let (mut app, base, _capture) = listening(&format!("two-watches-{moves}-{fails}"));
        let alpha = add_set_watch(&mut app, "Alpha", 44.0);
        let bravo = add_set_watch(&mut app, "Bravo", 46.0);
        let [in_alpha, in_bravo] = ["Alpha", "Bravo"].map(|w| takes_of(&app, w));
        app.stop_listening();
        let folder = base.join("Elsewhere");
        app.save_into(&folder);
        app.wait_for_save();
        let from = takes_in(&folder).remove(0);
        app.start_take_add(from.clone(), bravo.id.clone(), true);
        // As a move to another disk, which copies first.
        app.bench
            .keeping
            .take_add
            .as_mut()
            .unwrap()
            .plan
            .keep_original = !moves;
        if fails {
            let _ = std::fs::remove_dir_all(&in_alpha);
            std::fs::write(&in_alpha, "in the way").unwrap();
            app.keep_in_watch(&alpha.id);
            app.wait_for_save();
            assert!(app.message.as_ref().is_some_and(|m| m.1), "said");
            copy_ends(&mut app);
            std::fs::remove_file(&in_alpha).unwrap();
        } else {
            app.keep_in_watch(&alpha.id);
            let go = hold_save(&mut app);
            // Its earlier hours can be read from there, so it can't go.
            assert!(app.take_busy(&from, false).is_some());
            copy_ends(&mut app);
            assert!(app.take_busy(&from, false).is_some(), "still saved from");
            go.send(()).unwrap();
            app.wait_for_save();
        }
        assert!(from.is_dir(), "the original is left");
        assert_eq!(app.named_watch(), Some(("Alpha".into(), true)), "{fails}");
        app.save_again();
        app.wait_for_save();
        assert_eq!(filed_as(&in_alpha), filed_under(&alpha), "{fails}");
        assert_eq!(filed_as(&in_bravo), filed_under(&bravo), "{fails}");
        assert_eq!(app.bench.take.lift_deg, 44.0, "{fails}: the card");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take whose save into Alpha failed, its folder then copied into Alpha:
/// the copy is the one take of it there, and the next save goes into it.
#[test]
fn a_take_copied_into_the_watch_it_couldnt_be_saved_in_is_there_once() {
    let (mut app, base, _capture) = listening("copied-after-failing");
    let alpha = add_set_watch(&mut app, "Alpha", 44.0);
    let in_alpha = takes_of(&app, "Alpha");
    app.stop_listening();
    let folder = base.join("Elsewhere");
    app.save_into(&folder);
    app.wait_for_save();
    let _ = std::fs::remove_dir_all(&in_alpha);
    std::fs::write(&in_alpha, "in the way").unwrap();
    app.keep_in_watch(&alpha.id);
    app.wait_for_save();
    std::fs::remove_file(&in_alpha).unwrap();
    app.start_take_add(takes_in(&folder).remove(0), alpha.id.clone(), true);
    copy_ends(&mut app);
    app.save_again();
    app.wait_for_save();
    assert_eq!(filed_as(&in_alpha), filed_under(&alpha));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take saved in a folder that is being copied into Bravo is saved in
/// another folder as the copy ends: the take on show is the one in that
/// folder, no watch's.
#[test]
fn a_take_saved_elsewhere_while_copied_into_a_watch_is_no_watchs() {
    let (mut app, base, _capture) = listening("elsewhere-twice");
    let bravo = add_set_watch(&mut app, "Bravo", 46.0);
    let in_bravo = takes_of(&app, "Bravo");
    app.stop_listening();
    let [first, second] = ["First", "Second"].map(|f| base.join(f));
    app.save_into(&first);
    app.wait_for_save();
    app.start_take_add(takes_in(&first).remove(0), bravo.id.clone(), true);
    app.save_into(&second);
    let go = hold_save(&mut app);
    copy_ends(&mut app);
    go.send(()).unwrap();
    app.wait_for_save();
    assert_eq!(app.named_watch(), None);
    let on = app.bench.session.saved_to().expect("saved");
    assert!(on.starts_with(&second), "{}", on.display());
    assert_eq!(filed_as(&second).0, "");
    assert_eq!(filed_as(&in_bravo), filed_under(&bravo));
    let _ = std::fs::remove_dir_all(&base);
}

fn held_save(name: &str) -> HeldSave {
    let (mut app, base, capture) = listening(name);
    app.save_again();
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let rec = app.bench.session.recorder.as_mut().unwrap();
    rec.write(&silence(6, 3)).unwrap();
    app.stream_tick();
    assert_eq!(
        app.bench.keeping.saving.as_ref().map(|s| s.streamed),
        Some(Streamed::Yes)
    );
    let go = hold_save(&mut app);
    let rec = app.bench.session.recorder.as_mut().unwrap();
    rec.write(&silence(2, 9)).unwrap();
    HeldSave {
        app,
        base,
        take,
        go,
        _capture: capture,
    }
}

impl HeldSave {
    /// The seconds of sound in the take.
    fn take_s(&self) -> f64 {
        let flac = self.take.join("audio-001.flac");
        let wav = self.take.join("audio-001.wav");
        let kept = if flac.exists() { flac } else { wav };
        timegrapher_core::audio::load(&kept).unwrap().samples.len() as f64 / 48000.0
    }

    fn held(&self) -> bool {
        self.app
            .bench
            .keeping
            .saving
            .as_ref()
            .is_some_and(|s| s.streamed == Streamed::Yes)
    }

    /// Let the held save go, and wait until it is written.
    fn release(&mut self) {
        self.go.send(()).unwrap();
        while self.held() {
            self.app.poll_saving();
        }
    }
}

impl Drop for HeldSave {
    fn drop(&mut self) {
        let _ = self.go.send(());
        self.app.wait_for_save();
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// A Stop while a take's save into its folder is still being written (the
/// first can copy a whole hour) waits its turn, rather than the window
/// waiting on the copy (Vernon's point on #1201); once that save is
/// written, the Stop's save adds the rest, and an ask after it waits for
/// that too (Felix).
#[test]
fn a_stop_waits_its_turn_behind_a_save_into_its_take() {
    let mut h = held_save("stream-turn");
    h.app.stop_listening();
    assert!(h.held(), "the Stop didn't wait on the copy");
    assert_eq!(h.app.bench.keeping.after_save.len(), 1);
    assert!(
        h.app.saving_busy(),
        "nothing jumps the Stop waiting its turn"
    );
    // Closing the window waits for it too.
    h.app.bench.keeping.close_after_save = true;
    assert!(!h.app.closes_after_save());
    let opened = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let then = opened.clone();
    let open = move |_: &mut TimegrapherApp| then.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(h.app.behind_save(open));
    h.release();
    // Asks run on the window's frame, not the listening thread's.
    assert_eq!(h.app.bench.keeping.after_save.len(), 2);
    h.app.run_after_save();
    assert!(
        h.app.bench.keeping.saving.is_some(),
        "the Stop's save, once the other is written"
    );
    assert_eq!(
        h.app.bench.keeping.after_save.len(),
        1,
        "the next ask waits for it"
    );
    assert!(!h.app.closes_after_save());
    h.app.wait_for_save();
    h.app.run_after_save();
    assert!(h.app.bench.keeping.after_save.is_empty());
    assert!(opened.load(std::sync::atomic::Ordering::SeqCst));
    assert!(h.app.closes_after_save(), "{:?}", h.app.message);
    assert!(!h.app.needs_save_confirmation(), "{:?}", h.app.message);
    assert_eq!(h.take_s(), 11.0);
}

/// A save into the take failing after a Stop, as one still copying the
/// hour the pause then keeps as FLAC can on a slow machine, neither says
/// so nor keeps a quit open: the Stop's save that follows holds all the
/// sound (#1230, seen on Windows CI).
#[test]
fn a_save_into_the_take_failing_after_the_stop_leaves_it_to_the_stops_save() {
    let mut h = held_save("stream-lost");
    h.app.stop_listening();
    h.app.bench.keeping.close_after_save = true;
    let _ = h.go.send(());
    let mut s = h
        .app
        .bench
        .keeping
        .saving
        .take()
        .expect("the save into the take");
    let copy = s.thread;
    s.thread = std::thread::spawn(move || {
        let _ = copy.join();
        Err(std::io::Error::other("the hour was kept as FLAC"))
    });
    h.app.bench.keeping.saving = Some(s);
    h.app.wait_for_save();
    let said = h.app.message.clone();
    assert!(!said.is_some_and(|m| m.1), "the Stop's save answers for it");
    assert!(
        h.app.bench.keeping.stream_wait.is_none(),
        "nothing to try again"
    );
    h.app.run_after_save();
    assert!(h.app.bench.keeping.saving.is_some(), "the Stop's save");
    h.app.wait_for_save();
    h.app.run_after_save();
    assert!(h.app.closes_after_save(), "{:?}", h.app.message);
    assert!(!h.app.needs_save_confirmation(), "{:?}", h.app.message);
    assert_eq!(h.take_s(), 11.0);
}

/// A Stop while a Quick Listen's first save into Unsorted Takes is still
/// written waits for it, then saves the rest into the take (#1216, found
/// by Walter): it was refused, leaving the take short.
#[test]
fn a_stop_during_a_takes_first_save_saves_the_rest_after_it() {
    let base = std::env::temp_dir().join(format!("tg-app-first-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    let start = std::time::SystemTime::now();
    let block = |s: u64, at: u64| timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * s as usize],
        at: start + std::time::Duration::from_secs(at),
    };
    r.write(&block(3, 0)).unwrap();
    app.bench.session.recorder = Some(r);
    let _tx = queued_capture(&mut app, &base);
    // Kept in Unsorted Takes: the user's own save, held part way.
    app.save_again();
    assert_eq!(
        app.bench.keeping.saving.as_ref().map(|s| s.streamed),
        Some(Streamed::No)
    );
    let go = hold_save(&mut app);
    let rec = app.bench.session.recorder.as_mut().unwrap();
    rec.write(&block(2, 3)).unwrap();
    app.stop_listening();
    assert_eq!(
        app.bench.keeping.after_save.len(),
        1,
        "the Stop waits for the first save"
    );
    go.send(()).unwrap();
    while app.bench.keeping.saving.is_some() {
        app.poll_saving();
    }
    app.run_after_save();
    assert!(
        app.bench.keeping.saving.is_some(),
        "the Stop's save, once the first is written"
    );
    app.wait_for_save();
    assert!(app.unsaved_s() < 1.0, "{}", app.unsaved_s());
    assert!(!app.needs_save_confirmation());
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let flac = take.join("audio-001.flac");
    let kept = if flac.exists() {
        flac
    } else {
        take.join("audio-001.wav")
    };
    let samples = timegrapher_core::audio::load(&kept).unwrap().samples.len();
    assert_eq!(samples, 5 * 48000);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen kept in Unsorted Takes and then picked into a watch on
/// the Watch line is filed under it, after the save being written, and
/// records into its folder there; Unsorted Takes keeps nothing (#1217,
/// found by Walter).
#[test]
fn a_kept_quick_listen_picked_into_a_watch_is_filed_under_it() {
    let mut h = held_save("file-kept");
    let alpha = add_watch(&mut h.app, "Alpha");
    let unsorted = h.take.parent().unwrap().to_path_buf();
    // Picked while its save into Unsorted Takes is still written.
    h.app.line_pick(Some(alpha.clone()), false);
    assert!(h.app.open_watch().is_some_and(|w| w.watch.id == alpha));
    assert_eq!(
        h.app.bench.keeping.after_save.len(),
        1,
        "filed once the save is written"
    );
    h.release();
    h.app.run_after_save();
    let filed = h.app.bench.session.saved_to().expect("kept").to_path_buf();
    let watch_takes = takes_of(&h.app, "Alpha");
    assert_eq!(filed.parent(), Some(watch_takes.as_path()), "{filed:?}");
    assert!(!h.take.exists());
    assert_eq!(std::fs::read_dir(&unsorted).unwrap().count(), 0);
    // Its next saves go into it there, not into a new folder.
    h.take = filed.clone();
    h.app.save_again();
    h.app.wait_for_save();
    assert_eq!(h.app.bench.session.saved_to(), Some(filed.as_path()));
    assert_eq!(std::fs::read_dir(&watch_takes).unwrap().count(), 1);
    assert_eq!(h.take_s(), 11.0);
}

/// A watch picked while a Quick Listen's first save is still copying,
/// before the take has a folder, files it once the copy is written
/// (Walter's HOLD on #1229).
#[test]
fn a_quick_listen_picked_into_a_watch_during_its_first_save_is_filed_under_it() {
    let (mut app, base, _capture) = listening("file-first");
    let alpha = add_watch(&mut app, "Alpha");
    app.save_again();
    let go = hold_save(&mut app);
    assert_eq!(
        app.bench.session.saved_to(),
        None,
        "the first copy still written"
    );
    app.line_pick(Some(alpha), false);
    assert_eq!(
        app.bench.keeping.after_save.len(),
        1,
        "filed once the copy is written"
    );
    go.send(()).unwrap();
    app.wait_for_save();
    app.run_after_save();
    let filed = app.bench.session.saved_to().expect("kept").to_path_buf();
    assert_eq!(filed.parent(), Some(takes_of(&app, "Alpha").as_path()));
    let unsorted = match &app.library {
        Ok(Some(l)) => l.unsorted_dir().unwrap(),
        _ => unreachable!(),
    };
    assert_eq!(std::fs::read_dir(&unsorted).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take kept in one watch then another while a save into it is written
/// is filed under the last, with no error (Vernon's HOLD on #1229).
#[test]
fn two_watches_picked_during_a_save_file_the_take_under_the_last() {
    let mut h = held_save("file-twice");
    let alpha = add_watch(&mut h.app, "Alpha");
    let beta = add_watch(&mut h.app, "Beta");
    // Paused, so each Keep in a Watch picks again (one still heard keeps
    // the first watch picked).
    h.app.pause();
    h.app.keep_in_watch(&alpha);
    h.app.keep_in_watch(&beta);
    assert!(
        h.app.bench.keeping.after_save.len() >= 2,
        "both wait on the save"
    );
    h.release();
    while h.app.bench.keeping.saving.is_some() || !h.app.bench.keeping.after_save.is_empty() {
        h.app.wait_for_save();
        h.app.run_after_save();
    }
    assert!(
        !h.app.message.as_ref().is_some_and(|m| m.1),
        "{:?}",
        h.app.message
    );
    let filed = h.app.bench.session.saved_to().expect("kept").to_path_buf();
    assert_eq!(filed.parent(), Some(takes_of(&h.app, "Beta").as_path()));
    assert_eq!(h.app.bench.take.watch, "Beta");
    assert!(
        !takes_of(&h.app, "Alpha").exists()
            || std::fs::read_dir(takes_of(&h.app, "Alpha"))
                .unwrap()
                .count()
                == 0
    );
    h.take = filed.clone();
    assert_eq!(h.take_s(), 11.0);
    // Filed under a watch already, it stays there: only a take in
    // Unsorted Takes is filed.
    h.app.keep_in_watch(&alpha);
    h.app.wait_for_save();
    h.app.run_after_save();
    assert_eq!(h.app.bench.session.saved_to(), Some(filed.as_path()));
}

/// A take kept in Unsorted Takes, read for the Watches list, isn't moved
/// under the reading by Keep in a Watch: it is filed once that ends, under
/// the last watch asked for, the save made meanwhile and what it changed
/// kept (#4300).
#[test]
fn a_take_kept_in_a_watch_while_read_is_filed_once_read() {
    let (mut app, base, _capture) = listening("file-read");
    let alpha = add_watch(&mut app, "Alpha");
    let mut beta = library::Watch::new("Beta");
    beta.lift = Some(48.0);
    let Ok(Some(l)) = &mut app.library else {
        unreachable!()
    };
    l.add(&beta).unwrap();
    let beta = l.find("Beta").unwrap().watch.id.clone();
    app.save_again();
    app.wait_for_save();
    app.pause();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let name = file_name(&take);
    app.watches_view.take_readings.set_now(Some(take.clone()));
    let said = |app: &TimegrapherApp| app.message.clone().map(|m| m.0);
    app.keep_in_watch(&alpha);
    app.wait_for_save();
    app.message = None;
    app.keep_in_watch(&beta);
    assert!(app.bench.keeping.saving.is_some(), "saved where it is");
    assert_eq!(app.watches_view.filings_waiting.len(), 1, "the last");
    app.wait_for_save();
    // Changed since: filing it doesn't put the watch's own back.
    app.set_lift(44.0);
    app.save_again();
    app.wait_for_save();
    // Each save leaves the status bar saying what the take waits for.
    let waits = format!("\"{name}\" moves to Beta once its figures are read.");
    assert_eq!(said(&app), Some(waits));
    app.file_when_read(false);
    assert!(take.exists(), "not moved while it is read");
    assert!(app.repaint_every().is_some(), "draws on, to file it");

    app.watches_view.take_readings.set_now(None);
    super::keep_tests::one_window_frame(&mut app);
    assert!(app.watches_view.filings_waiting.is_empty() && !take.exists());
    let filed = app.bench.session.saved_to().expect("kept").to_path_buf();
    assert_eq!(filed.parent(), Some(takes_of(&app, "Beta").as_path()));
    assert!(!takes_of(&app, "Alpha").join(&name).exists());
    assert_eq!(said(&app), Some(format!("Filed \"{name}\" under Beta.")));
    let (m, _) = read_manifest(&filed).unwrap().expect("its session file");
    assert_eq!((m.watch.as_deref(), m.lift), (Some("Beta"), Some(44.0)));
    let _ = std::fs::remove_dir_all(&base);
}

/// Listened to again meanwhile, the take is still filed once read: only
/// the reading is waited for, not the listening. The app quit first files
/// it as it goes (#4300).
#[test]
fn a_take_to_be_filed_once_read_is_filed_while_heard_or_at_quit() {
    for quits in [false, true] {
        let (mut app, base, _capture) = listening(&format!("file-heard-{quits}"));
        let alpha = add_watch(&mut app, "Alpha");
        app.save_again();
        app.wait_for_save();
        let take = app.bench.session.saved_to().expect("kept").to_path_buf();
        app.watches_view.take_readings.set_now(Some(take.clone()));
        app.keep_in_watch(&alpha);
        assert_eq!(
            app.message.clone().map(|m| m.0),
            Some(format!(
                "\"{}\" moves to Alpha once its figures are read.",
                file_name(&take)
            ))
        );
        app.file_when_read(false);
        assert!(app.running() && take.exists());
        if quits {
            eframe::App::on_exit(&mut app, None);
        } else {
            app.watches_view.take_readings.set_now(None);
            app.file_when_read(false);
            assert!(app.running(), "listening goes on");
        }
        assert!(!take.exists(), "{:?}", app.message);
        let filed = takes_of(&app, "Alpha").join(file_name(&take));
        assert!(filed.join(MANIFEST).is_file(), "{:?}", app.message);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Quitting with a Stop waiting on a save into the take still saves the
/// take's last seconds (Trevor's HOLD on #1214).
#[test]
fn a_quit_with_a_stop_waiting_saves_the_last_seconds() {
    let mut h = held_save("stream-quit");
    h.app.stop_listening();
    assert_eq!(h.app.bench.keeping.after_save.len(), 1);
    let _ = h.go.send(());
    eframe::App::on_exit(&mut h.app, None);
    assert!(h.app.bench.keeping.after_save.is_empty());
    assert!(h.app.bench.keeping.saving.is_none());
    assert_eq!(h.take_s(), 11.0);
}

/// A plan run opens beside a save under way, which goes on (#4685), but not
/// while a take of its own is saved, whose files would be read half written
/// (Vernon 411 on #3496).
#[test]
fn a_run_opens_beside_a_save_unless_it_is_of_its_own_take() {
    use timegrapher_core::plan::{Plan, Run, RunDownPositions, Step, Until};
    let mut h = held_save("run-beside");
    let plan = Plan {
        name: "Morning Check".into(),
        steps: vec![Step::cycle(RunDownPositions::CycleSix, Until::Stops)],
    };
    let run = |id: &str| Run::new(id.into(), "w", &plan, "2026-12-11T08:00:00Z", None).unwrap();
    let mut own = run("0123456789abcdef");
    own.steps[0].take = Some(h.take.file_name().unwrap().to_string_lossy().into());
    let watch = h
        .take
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf();
    h.app.open_run(watch.clone(), own);
    assert!(h.held() && h.app.bench_count() == 1);
    let said = h.app.message.clone().expect("why").0;
    assert!(said.contains("still being saved"), "{said}");
    h.app.open_run(watch, run("fedcba9876543210"));
    assert!(h.app.bench.take_only && h.app.run_down_reading());
    let station = h.app.bench_at(0);
    assert!(station.running() && station.keeping.saving.is_some());
    h.app.show_bench(0);
    h.release();
}

/// Each ask that would wait on a save into the take waits its turn
/// instead (Trevor's HOLD on #1214).
#[test]
fn each_ask_waits_its_turn_behind_a_save_into_its_take() {
    let mut h = held_save("stream-asks");
    h.app.pause();
    let elsewhere = h.base.join("elsewhere.wav");
    type Ask = Box<dyn Fn(&mut TimegrapherApp)>;
    let asks: [(&str, Ask); 7] = [
        ("Save", Box::new(|a| a.save_again())),
        ("Save As", Box::new(|a| a.save_recording())),
        (
            "Open",
            Box::new(move |a| a.open_recording(&elsewhere, false)),
        ),
        ("Watch line", Box::new(|a| a.line_pick(None, true))),
        ("New Take", Box::new(|a| a.new_take(NewTake::Listen, true))),
        ("Watches list", Box::new(|a| a.list_pick("w".into()))),
        ("Quick Listen", Box::new(|a| a.quick_listen(true))),
    ];
    for (name, ask) in asks {
        h.app.bench.keeping.after_save.clear();
        let at = std::time::Instant::now();
        ask(&mut h.app);
        assert!(h.held(), "{name} waited on the copy");
        assert!(at.elapsed() < std::time::Duration::from_secs(5), "{name}");
        assert_eq!(
            h.app.bench.keeping.after_save.len(),
            1,
            "{name} waits its turn"
        );
    }
    h.app.bench.keeping.after_save.clear();
    h.release();
}

/// What the delete dialog for the first kept sound says.
fn delete_says(ctx: &egui::Context, app: &mut TimegrapherApp) -> Vec<(String, egui::Pos2)> {
    app.last_run.kept_delete_ask = Some(app.last_run.kept[0].dir.clone());
    let mut drawn = Vec::new();
    for _ in 0..2 {
        drawn = drawn_at(&ctx.run(egui::RawInput::default(), |ctx| app.kept_delete_dialog(ctx)));
    }
    app.last_run.kept_delete_ask = None;
    drawn
}

/// `file` as if written long ago, and when.
fn dated_long_ago(file: &Path) -> std::time::SystemTime {
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let f = std::fs::File::options().write(true).open(file).unwrap();
    f.set_modified(at).unwrap();
    at
}

fn modified(file: &Path) -> std::time::SystemTime {
    std::fs::metadata(file).unwrap().modified().unwrap()
}

/// A watch's own take records into its folder as it goes, from its first
/// [`STREAM_EVERY_S`] of sound, so a crash costs only seconds; a quit adds
/// the last of it with no question.
#[test]
fn a_watchs_take_records_into_its_folder_as_it_goes() {
    let base = std::env::temp_dir().join(format!("tg-app-stream-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let takes = root.join("Pepsi").join(library::TAKES);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 6],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    let _tx = queued_capture(&mut app, &base);
    assert!(app.streams() && !app.bench.recording.quick_listen);
    assert_eq!(app.kept_place(), "Pepsi");
    app.stream_tick();
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("saved as it goes");
    let take = take.to_path_buf();
    assert!(take.starts_with(&takes), "{}", take.display());
    let wav = take.join("audio-001.wav");
    assert_eq!(
        timegrapher_core::audio::load(&wav).unwrap().samples.len(),
        6 * 48000
    );
    assert!(app.message.is_none(), "{:?}", app.message);
    assert!(!app.needs_save_confirmation());
    // Walter's walk of #1201: after a crash, the next start knows the
    // sound left behind is a copy of this take, not sound never saved.
    let scratch = app.bench.session.recorder.as_ref().unwrap().dir();
    let scratch = scratch.to_path_buf();
    let note = timegrapher_core::recorder::STREAMED_TO;
    assert!(scratch.join(note).is_file());
    let written = dated_long_ago(&scratch.join(note));
    let save_more = |app: &mut TimegrapherApp| {
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 6],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        app.stream_tick();
        app.wait_for_save();
    };
    // A second save, with the note there: it isn't copied into the take.
    save_more(&mut app);
    assert_eq!(app.bench.session.saved_to(), Some(take.as_path()));
    assert!(!take.join(note).exists(), "the note stays out of the take");
    // Written over on a disk full by now, it would be left empty (#3868).
    assert_eq!(modified(&scratch.join(note)), written, "written once");
    // The take moved since: the note names where it is now.
    std::fs::write(scratch.join(note), "where it was").unwrap();
    save_more(&mut app);
    let left = base.join("after a crash");
    let copy = left.join(scratch.file_name().unwrap());
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(&scratch).unwrap().flatten() {
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), copy.join(e.file_name())).unwrap();
        }
    }
    let kept = kept_sounds(&left);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].streamed_to.as_deref(), Some(take.as_path()));
    // Its notice offers the take, not the copy as sound never saved.
    app.last_run.kept = kept;
    let ctx = theme_ctx();
    let mut drawn = Vec::new();
    for _ in 0..2 {
        drawn = drawn_at(&ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.kept_notice(ui));
        }));
    }
    assert!(drawn.iter().any(|t| t.0 == "Open Take"), "{drawn:?}");
    assert!(
        !drawn.iter().any(|t| t.0.contains("wasn't saved")),
        "{drawn:?}"
    );
    let said = delete_says(&ctx, &mut app);
    assert!(
        said.iter().any(|t| t.0.starts_with("Its take keeps")),
        "{said:?}"
    );
    // Vernon's HOLD: with the take gone, the copy is the only one, and
    // everything says so.
    std::fs::remove_dir_all(&take).unwrap();
    app.last_run.kept = kept_sounds(&left);
    assert_eq!(app.last_run.kept[0].streamed_to, None);
    let said = delete_says(&ctx, &mut app);
    assert!(
        said.iter()
            .any(|t| t.0.contains("never saved anywhere else")),
        "{said:?}"
    );
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test of a watch picked records into its folder as it
/// goes too, in the folder the test's end saves into, with no results file
/// until then: a crash 39 h in loses only seconds (Hugh, 5 Nov). Its end
/// saves into the same folder, with its results.
#[test]
fn a_power_reserve_test_records_into_its_folder_as_it_goes() {
    let base = std::env::temp_dir().join(format!("tg-app-stream-reserve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 6],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    let started = r.started_utc().to_string();
    app.bench.session.recorder = Some(r);
    let _tx = queued_capture(&mut app, &base);
    app.bench.test.reserve = Some(reserve::Test::new(
        app.bench.take.position,
        true,
        started,
        0.0,
    ));
    assert!(app.streams(), "a test of a watch picked records as it goes");
    app.stream_tick();
    app.wait_for_save();
    let take = app
        .bench
        .session
        .saved_to()
        .expect("saved as it goes")
        .to_path_buf();
    let name = take.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.ends_with(" Power Reserve"), "{name}");
    assert!(!take.join(timegrapher_core::power_reserve::FILE).exists());
    assert!(app.message.is_none(), "{:?}", app.message);
    // With no watch picked, the end asks where it goes: nothing until then.
    app.watches_view.watch_open = None;
    assert!(!app.streams());
    app.watches_view.watch_open = Some(pepsi.clone());
    // Its end saves into the same folder, and nothing more streams.
    app.end_reserve();
    app.wait_for_save();
    assert_eq!(app.bench.session.saved_to(), Some(take.as_path()));
    assert!(!app.streams());
    let _ = std::fs::remove_dir_all(&base);
}

/// Just Open It over a take of a watch still heard asks first, and lets
/// the watch go only once the open goes ahead: called off, the take keeps
/// its watch and is filed under it (Vernon's HOLD on #1247).
#[test]
fn just_open_it_called_off_leaves_the_watch_of_the_take_heard() {
    let (mut app, base, _capture) = listening("just-open-off");
    let alpha = add_watch(&mut app, "Alpha");
    // A take of Alpha's, still heard, 13 s of it not saved.
    app.watches_view.watch_open = Some(alpha.clone());
    app.bench.recording.quick_listen = false;
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(10, 3)).unwrap();
    assert!(app.needs_save_confirmation(), "{}", app.unsaved_s());
    let outside = base.join("outside").join("plain.wav");
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    let audio = timegrapher_core::synth::generate(
        &timegrapher_core::synth::SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&outside, &audio).unwrap();
    let mut a = app.open_ask_for(&outside).expect("asked");
    a.add = false;
    let need = app.open_need(&a);
    let setup_before = app.bench.take.mic_setup.clone();
    app.answer_open_ask(a, need);
    assert!(
        matches!(app.confirm, Some(Confirm::Open { no_watch: true, .. })),
        "asked before the sound heard goes"
    );
    // Called off: nothing changed.
    app.confirm = None;
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(alpha.as_str()));
    assert_eq!(app.bench.take.mic_setup, setup_before);
    assert!(app.running());
    // Asked again and answered: it opens with no watch picked.
    let mut a = app.open_ask_for(&outside).expect("asked");
    a.add = false;
    let need = app.open_need(&a);
    app.answer_open_ask(a, need);
    let Some(what) = app.confirm.take() else {
        panic!("asked")
    };
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut what = Some(what);
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        if let Some(w) = what.take() {
            app.confirmed(w, ctx);
        }
    });
    assert!(app.watches_view.watch_open.is_none() && !app.watches_view.unsorted_open);
    assert_eq!(app.bench.take.mic_setup, Some(WatchSetup::default()));
    let _ = std::fs::remove_dir_all(&base);
}

/// Settings > General > Run After Saving a Take runs once the take is
/// whole: not on a Save while listening, nor on the saves of a take
/// recording into its folder as it goes, which over a long take would run
/// it hundreds of times; on the Stop's save, once (Trevor on #1478).
#[cfg(not(windows))]
#[test]
fn the_command_set_runs_once_listening_stops_not_on_saves_as_it_goes() {
    let (mut app, base, _capture) = listening("after-save-gate");
    let log = base.join("ran.txt");
    app.after_save_command = format!(
        "printf '%s\\n' \"$TIMEGRAPHER_TAKE\" >> '{}'; true",
        log.display()
    );
    // A Save while listening: Streamed::No, but listening goes on.
    app.save_again();
    app.wait_for_save();
    assert!(app.running());
    let rec = app.bench.session.recorder.as_mut().unwrap();
    rec.write(&silence(6, 3)).unwrap();
    app.stream_tick();
    assert_eq!(
        app.bench.keeping.saving.as_ref().map(|s| s.streamed),
        Some(Streamed::Yes)
    );
    app.wait_for_save();
    app.stop_listening();
    app.run_after_save();
    app.wait_for_save();
    assert!(!app.running());
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let began = std::time::Instant::now();
    while !log.exists() && began.elapsed() < std::time::Duration::from_secs(20) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Any run of the earlier saves would have started first; give the
    // Stop's a moment to finish its line.
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!("{}\n", take.display()),
        "the command ran on a save other than the Stop's"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A kept Quick Listen recording into its take, 3 s heard, `before`
/// done to its recording first; and its take. The recording's own copy of
/// an hour the take holds goes once it is FLAC, at any moment: a test that
/// then deletes the take, and wants that copy, has `before` hold it (#3981).
pub(super) fn recording_into_its_take(
    name: &str,
    before: impl FnOnce(&mut Recorder),
) -> (
    TimegrapherApp,
    std::path::PathBuf,
    std::path::PathBuf,
    impl Sized,
) {
    let base = std::env::temp_dir().join(format!("tg-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.keep_saved_hours_in_copy();
    before(&mut r);
    r.write(&silence(3, 0)).unwrap();
    app.bench.session.recorder = Some(r);
    let tx = queued_capture(&mut app, &base);
    app.save_again();
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    assert!(app.streams());
    app.message = None;
    (app, base, take, tx)
}

/// The status bar's words and hover now.
fn status_now(app: &TimegrapherApp) -> (String, String) {
    let r = app.bench.session.recorder.as_ref().unwrap();
    let (text, _, hover) = app.recording_state(r, &theme::LIGHT);
    (text, hover)
}

/// The window back in front.
fn window_back(app: &mut TimegrapherApp) {
    let ctx = egui::Context::default();
    let back = egui::RawInput {
        events: vec![egui::Event::WindowFocused(true)],
        ..Default::default()
    };
    let _ = ctx.run(back, |ctx| app.reread_library_on_focus(ctx));
}

/// Hugh 4 on #2060: a take deleted outside the app while it is still
/// recorded into. Save is dimmed then, so the status bar doesn't send the
/// user to it: the take's next write puts it back whole, and then it is
/// "Saved" again, truly.
#[test]
fn a_take_deleted_while_recorded_into_is_put_back_by_its_next_write() {
    let (mut app, base, take, _tx) = recording_into_its_take("stream-gone", |_| {});
    assert_eq!(status_now(&app).0, "Saved");
    std::fs::remove_dir_all(&take).unwrap();
    window_back(&mut app);
    let (text, hover) = status_now(&app);
    assert_eq!(text, "Not saved");
    let again = "The take this sound is being saved in no longer holds it. The next few \
                 seconds of sound save it whole again.";
    assert_eq!(hover, again);
    assert!(
        !app.menu_enabled(menus::MenuCommand::Save),
        "Save is dimmed"
    );
    // The next write puts the whole take back: "Saved", and so it is.
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(6, 3)).unwrap();
    app.stream_tick();
    app.wait_for_save();
    assert!(app.message.is_none(), "{:?}", app.message);
    assert_eq!(status_now(&app).0, "Saved");
    let wav = take.join("audio-001.wav");
    let heard = timegrapher_core::audio::load(&wav).unwrap().samples.len();
    assert_eq!(heard, 9 * 48000, "the whole sound, from its start");
    // Felix on #2063: a streamed write failed (waiting a minute), then the
    // take deleted, every hour still here, and the window in front. A
    // minute on, the take is written back: streaming never stops quietly.
    app.bench.keeping.stream_wait = Some(std::time::Instant::now());
    std::fs::remove_dir_all(&take).unwrap();
    window_back(&mut app);
    assert_eq!(status_now(&app).0, "Not saved");
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(6, 9)).unwrap();
    app.stream_tick();
    assert!(app.bench.keeping.saving.is_none(), "a minute's wait first");
    let long_ago = std::time::Instant::now().checked_sub(2 * STREAM_RETRY);
    app.bench.keeping.stream_wait = long_ago;
    app.stream_tick();
    assert!(
        app.bench.keeping.saving.is_some(),
        "written back a minute on"
    );
    app.wait_for_save();
    assert_eq!(status_now(&app).0, "Saved");
    let heard = timegrapher_core::audio::load(&wav).unwrap().samples.len();
    assert_eq!(heard, 15 * 48000, "the whole sound again");
    let _ = std::fs::remove_dir_all(&base);
}

/// #3897, Felix 89: the folder a take records into goes and can't be made
/// again. Its station removed, or the app quit, listening or stopped first,
/// the recording's own copy is the only one, and the next start offers all
/// of it. The question says so.
#[test]
fn the_only_copy_of_a_take_is_offered_again() {
    type End = fn(&mut TimegrapherApp);
    let quit: End = |a| eframe::App::on_exit(a, None);
    let remove: End = |a| {
        a.add_station();
        a.station_tabs_settled();
        a.remove_station_asked(0);
        assert_eq!(a.confirm.take(), Some(Confirm::CloseBench), "asked");
        if a.running() {
            let said = a.close_bench_text();
            assert!(said.ends_with(dialogs::TAKE_NOT_SAVING), "{said}");
        } else {
            assert!(a.confirm_text(None, false, false).contains("0:06"));
        }
        a.close_bench_now(false);
        assert_eq!(a.stations.len(), 1, "removed");
    };
    let ends = [
        ("remove", remove, false),
        ("stop-remove", remove, true),
        ("quit", quit, false),
        ("stop-quit", quit, true),
    ];
    for (tag, end, stopped) in ends {
        let name = format!("only-copy-{tag}");
        let held = std::sync::Arc::new(());
        let hold = |r: &mut Recorder| r.hold_hours_for(&held);
        let (mut app, base, take, _tx) = recording_into_its_take(&name, hold);
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(3, 3)).unwrap();
        let takes = take.parent().unwrap();
        std::fs::remove_dir_all(takes).unwrap();
        std::fs::write(takes, "in its place").unwrap();
        if stopped {
            app.stop_listening();
            app.wait_for_save();
            assert!(app.line_pick_asks(), "{tag}: a new Listen asks first");
        }
        end(&mut app);
        let said = app.message.as_ref().map(|m| m.0.clone());
        assert!(said.is_some_and(|m| m.contains("failed")), "{tag}: said");
        let kept = unsaved::kept_sounds(&base.join("unsaved"));
        let lengths: Vec<_> = kept.iter().map(|k| k.duration_s).collect();
        assert_eq!(lengths, [Some(6.0)], "{tag}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #4060: a take whose folder can't be made says so in red until the save
/// tried again a minute later works; another message since stays.
#[test]
fn a_failed_saves_message_goes_once_a_save_works() {
    for other in [None, Some("said since")] {
        let held = std::sync::Arc::new(());
        let hold = |r: &mut Recorder| r.hold_hours_for(&held);
        let name = format!("said-until-{}", other.is_some());
        let (mut app, base, take, _tx) = recording_into_its_take(&name, hold);
        let takes = take.parent().unwrap();
        std::fs::remove_dir_all(takes).unwrap();
        std::fs::write(takes, "in its place").unwrap();
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(6, 3)).unwrap();
        app.stream_tick();
        app.wait_for_save();
        let said = app.message.clone().expect("said");
        assert!(
            said.1 && said.0.contains("Couldn't add the sound"),
            "{said:?}"
        );
        assert_eq!(status_now(&app).0, "Not saved");
        if let Some(m) = other {
            app.info_msg(m.into());
        }
        std::fs::remove_file(takes).unwrap();
        std::fs::create_dir_all(takes).unwrap();
        app.bench.keeping.stream_wait = std::time::Instant::now().checked_sub(2 * STREAM_RETRY);
        app.stream_tick();
        app.wait_for_save();
        assert_eq!(status_now(&app).0, "Saved");
        assert_eq!(app.message.as_ref().map(|m| m.0.as_str()), other);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #3897: so is a take deleted since it was saved whole and nobody has
/// looked, and one whose folder is there but whose last save failed, for
/// however little it lacks. One saved whole leaves nothing behind. A new
/// session nobody was asked about does the same.
#[test]
fn a_quit_keeps_what_the_take_lacks() {
    let cases = [("whole", 0), ("deleted", 1), ("last-save", 1)];
    for (n, (tag, kept)) in cases.into_iter().chain(cases).enumerate() {
        let name = format!("quit-lacks-{n}-{tag}");
        let held = std::sync::Arc::new(());
        let hold = |r: &mut Recorder| r.hold_hours_for(&held);
        let (mut app, base, take, _tx) = recording_into_its_take(&name, hold);
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(2, 3)).unwrap();
        if tag == "last-save" {
            // Its session file can't be put in place.
            std::fs::remove_file(take.join(MANIFEST)).unwrap();
            std::fs::create_dir_all(take.join(MANIFEST).join("in its place")).unwrap();
        }
        app.stop_listening();
        app.wait_for_save();
        let failed = app.message.as_ref().is_some_and(|m| m.0.contains("failed"));
        assert_eq!(failed, tag == "last-save", "{tag}: {:?}", app.message);
        if tag == "deleted" {
            std::fs::remove_dir_all(&take).unwrap();
        }
        match n < cases.len() {
            true => eframe::App::on_exit(&mut app, None),
            false => app.new_session(),
        }
        let found = unsaved::kept_sounds(&base.join("unsaved"));
        assert_eq!(found.len(), kept, "{name}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Vernon 416 on #3956: a new session begun while a take records into its
/// folder, or once it is paused, adds the seconds heard since its last
/// write, so its sound is there whole and nothing is offered back. Sound
/// the user said may go isn't added.
#[test]
fn a_new_session_adds_the_last_seconds_to_the_take() {
    for (tag, paused, said, whole_s) in [
        ("listening", false, false, 5.0),
        ("paused", true, false, 5.0),
        ("said", false, true, 3.0),
    ] {
        let name = format!("new-tail-{tag}");
        let (mut app, base, take, _tx) = recording_into_its_take(&name, |_| {});
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(2, 3)).unwrap();
        if paused {
            app.pause();
        }
        if said {
            app.may_let_go();
        }
        app.new_session();
        let found = unsaved::kept_sounds(&base.join("unsaved"));
        assert_eq!(found.len(), 0, "{tag}");
        let heard = unsaved::kept_sounds(take.parent().unwrap());
        let whole: Vec<_> = heard.iter().map(|k| k.duration_s).collect();
        assert_eq!(whole, [Some(whole_s)], "{tag}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #3957, Walter 299: a take recording into its folder isn't "Saved" once
/// a write into it failed, until one works.
#[test]
fn a_take_that_couldnt_be_added_to_is_not_saved() {
    let (mut app, base, take, _tx) = recording_into_its_take("stream-lags", |_| {});
    let manifest = take.join(MANIFEST);
    let aside = base.join("aside");
    timegrapher_core::recorder::rename_settled(&manifest, &aside).unwrap();
    std::fs::create_dir_all(manifest.join("in its place")).unwrap();
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(6, 300)).unwrap();
    app.stream_tick();
    app.wait_for_save();
    let (text, hover) = status_now(&app);
    assert_eq!(text, "Not saved", "{:?}", app.message);
    assert!(hover.starts_with("The last 0:06 isn't in "), "{hover}");
    std::fs::remove_dir_all(&manifest).unwrap();
    timegrapher_core::recorder::rename_settled(&aside, &manifest).unwrap();
    let long_ago = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(120));
    app.bench.keeping.stream_wait = long_ago;
    app.stream_tick();
    app.wait_for_save();
    assert_eq!(status_now(&app).0, "Saved", "{:?}", app.message);
    // Saved whole by another save, a Stop's say (Vernon 416 on #3985).
    app.bench.keeping.stream_wait = Some(std::time::Instant::now());
    app.save_again();
    app.wait_for_save();
    assert_eq!(status_now(&app).0, "Saved", "{:?}", app.message);
    // Nor does the next take start behind.
    app.bench.keeping.stream_wait = Some(std::time::Instant::now());
    app.reset_session(48000, String::new());
    assert!(!app.take_lags());
    let _ = std::fs::remove_dir_all(&base);
}

/// The whole Watches folder moved away while a take records into it: it
/// isn't made again, as one no later start can read. The status bar says
/// that the sound isn't saved, a Stop's save says why, and once the folder
/// is back the take is saved whole (#3989).
#[test]
fn a_watches_folder_moved_while_recording_is_not_made_again() {
    let (mut app, base, take, _tx) = recording_into_its_take("root-moved", |_| {});
    let (root, away) = (base.join("Timegrapher Data"), base.join("away"));
    // Windows moves no folder with an open file in it, as its lock is.
    if let Ok(Some(l)) = &mut app.library {
        l.unlock();
    }
    timegrapher_core::recorder::rename_settled(&root, &away).unwrap();
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(6, 300)).unwrap();
    app.stream_tick();
    app.wait_for_save();
    assert!(!root.exists(), "made again");
    let (text, hover) = status_now(&app);
    assert_eq!(text, "Not saved", "{:?}", app.message);
    assert!(hover.contains("tried again in a minute"), "{hover}");
    let said = app.message.take().unwrap().0;
    assert!(said.contains("isn't there any more"), "{said}");
    app.stop_listening();
    app.wait_for_save();
    assert!(!root.exists(), "made again at the Stop");
    assert_eq!(status_now(&app).0, "Not saved");
    let said = app.message.take().unwrap().0;
    assert!(said.starts_with("Saving the recording failed"), "{said}");
    timegrapher_core::recorder::rename_settled(&away, &root).unwrap();
    app.save_again();
    app.wait_for_save();
    assert!(!app.take_lags(), "{:?}", app.message);
    assert_eq!(app.unsaved_s(), 0.0);
    assert_eq!(app.bench.session.saved_to(), Some(take.as_path()));
    let kept = timegrapher_core::audio::load(&take.join("audio-001.wav")).unwrap();
    assert_eq!(kept.samples.len(), 9 * 48000, "the whole sound");
    let _ = std::fs::remove_dir_all(&base);
}

/// A Save… into another folder that fails, at once or part way, says so,
/// and the take stays saved in its own (Felix 88 on #4020).
#[test]
fn a_failed_save_elsewhere_leaves_the_take_saved() {
    let (mut app, base, take, _tx) = recording_into_its_take("elsewhere-fails", |_| {});
    app.save_into(&base.join("gone").join("away"));
    assert!(app.bench.keeping.saving.is_none());
    let said = app.message.take().unwrap().0;
    assert!(said.starts_with("Saving the recording failed"), "{said}");
    assert_eq!(status_now(&app).0, "Saved");
    let other = base.join("other").join("a take");
    app.save_failed(Streamed::No, &other, "no space left".into());
    assert_eq!(status_now(&app).0, "Saved");
    assert!(!app.take_lags());
    app.save_failed(Streamed::No, &take, "no space left".into());
    assert_eq!(status_now(&app).0, "Not saved");
    let _ = std::fs::remove_dir_all(&base);
}

/// #3897, Walter 299: the window closed on a take whose folder went a
/// moment before. Its last save fails, so the quit asks, and no answer is
/// taken as given: whatever ends the app then, the only copy stays.
#[test]
fn closing_on_a_take_whose_folder_went_asks_and_keeps_it() {
    for (more_s, asks) in [(1, false), (4, true)] {
        let name = format!("close-gone-{more_s}");
        let held = std::sync::Arc::new(());
        let hold = |r: &mut Recorder| r.hold_hours_for(&held);
        let (mut app, base, take, _tx) = recording_into_its_take(&name, hold);
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(more_s, 3)).unwrap();
        let takes = take.parent().unwrap();
        std::fs::remove_dir_all(takes).unwrap();
        std::fs::write(takes, "in its place").unwrap();
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut input = egui::RawInput::default();
            let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            root.events.push(egui::ViewportEvent::Close);
            let _ = ctx.run(input, |ctx| app.close_requests(ctx));
        }
        assert!(!app.running(), "{name}: stopped");
        let asked = (app.confirm == Some(Confirm::Quit), app.may_close);
        assert_eq!(asked, (asks, false), "{name}");
        eframe::App::on_exit(&mut app, None);
        let found = unsaved::kept_sounds(&base.join("unsaved"));
        let lengths: Vec<_> = found.iter().map(|k| k.duration_s).collect();
        assert_eq!(lengths, [Some((3 + more_s) as f64)], "{name}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #3897: a take gone since anyone looked is found gone only as its session
/// ends: by New Session, by another take opened or listened to, or by an
/// answer given while the take was there. Nobody was asked about the only
/// copy, so it stays; so does one known gone that nobody was asked about,
/// as a plan goes on to its next step (Felix 89). A take still there, or
/// known gone and answered, leaves nothing.
#[test]
fn a_take_found_gone_as_its_session_ends_is_kept() {
    type End = fn(&mut TimegrapherApp);
    let new: End = |a| a.new_session();
    let another: End = |a| a.reset_session(48000, "another".into());
    let quit: End = |a| a.bench_exit(true);
    let said: End = |a| {
        a.may_let_go();
        a.new_session()
    };
    // Whether the user was asked: then what they knew gone goes.
    let ends = [
        ("new", new, false),
        ("new-listening", new, false),
        ("another", another, false),
        ("said", said, true),
        ("quit", quit, true),
    ];
    for (tag, end, asked) in ends {
        let known_kept = usize::from(!asked);
        for (deleted, known, kept) in [
            (false, false, 0),
            (true, false, 1),
            (true, true, known_kept),
        ] {
            let name = format!("found-gone-{tag}-{deleted}-{known}");
            let held = std::sync::Arc::new(());
            let hold = |r: &mut Recorder| r.hold_hours_for(&held);
            let (mut app, base, take, _tx) = recording_into_its_take(&name, hold);
            if tag != "new-listening" {
                app.stop_listening();
                app.wait_for_save();
            }
            if deleted {
                std::fs::remove_dir_all(&take).unwrap();
            }
            if known {
                window_back(&mut app);
                assert_eq!(app.unsaved_s(), 3.0, "{name}");
            }
            end(&mut app);
            let found = unsaved::kept_sounds(&base.join("unsaved"));
            let lengths: Vec<_> = found.iter().map(|k| k.duration_s).collect();
            assert_eq!(lengths, vec![Some(3.0); kept], "{name}");
            let _ = std::fs::remove_dir_all(&base);
        }
    }
}

/// The same with an hour the take held alone: its next write is refused
/// rather than putting back part of it, the status bar says it can't be
/// saved, and the refusal isn't tried again every frame (#2060).
#[test]
fn a_take_deleted_with_its_hours_while_recorded_into_cant_be_saved() {
    let (mut app, base, take, _tx) = recording_into_its_take("stream-gone-hours", |r| {
        // An hour closed before the save: the take holds it alone after.
        r.write(&silence(2, 100)).unwrap();
        r.pause().unwrap();
        r.resume("test");
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(std::time::Instant::now() < until, "let go in time");
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(1, 200)).unwrap();
        app.stream_tick();
        app.wait_for_save();
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.saved_hours_reachable());
    let aside = base.join("aside");
    timegrapher_core::recorder::rename_settled(&take, &aside).unwrap();
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(6, 300)).unwrap();
    app.message = None;
    app.stream_tick();
    assert!(
        app.bench.keeping.saving.is_none() && app.bench.keeping.stream_wait.is_some(),
        "refused, then waits"
    );
    let why = "This sound can't be saved\nIts earlier part was kept only in its take, \
               and the take no longer holds it.";
    assert_eq!(app.message.as_ref().map(|m| m.0.as_str()), Some(why));
    let (text, hover) = status_now(&app);
    assert_eq!(text, "Can't be saved");
    let reason = "Its earlier part was kept only in its take, and the take no longer \
                  holds it.";
    assert_eq!(hover, reason);
    // Not again the next frame, nor once dismissed a minute on (#2061):
    // said once, the status bar saying it meanwhile.
    app.message = None;
    app.stream_tick();
    assert!(app.message.is_none(), "not refused every frame");
    let long_ago = std::time::Instant::now().checked_sub(2 * STREAM_RETRY);
    app.bench.keeping.stream_wait = Some(long_ago.unwrap());
    app.stream_tick();
    assert!(app.message.is_none(), "not refused again a minute on");
    assert_eq!(status_now(&app).0, "Can't be saved");
    // The take put back, and the window in front: written into again.
    timegrapher_core::recorder::rename_settled(&aside, &take).unwrap();
    window_back(&mut app);
    app.bench.keeping.stream_wait = Some(long_ago.unwrap());
    app.stream_tick();
    assert!(
        app.bench.keeping.saving.is_some(),
        "the take holds it again: written into"
    );
    app.wait_for_save();
    assert!(app.message.is_none(), "{:?}", app.message);
    assert_eq!(status_now(&app).0, "Saved");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take's folder moved while it is recorded into, an hour in it alone:
/// whatever the question before the rest of the sound goes is answered,
/// the rest is kept for the next start to offer back, and the question
/// says so and where the folder goes back to (#4033). Before, Don't Save
/// and Quit Without Saving deleted it, and nothing else could be pressed.
/// Put back, it saves, and an answer lets it go as ever.
#[test]
fn the_rest_of_a_take_moved_while_recorded_into_is_never_thrown_away() {
    type End = fn(&mut TimegrapherApp);
    let dont_save: End = |a| {
        a.may_let_go();
        a.reset_session(48000, "another".into())
    };
    let quit: End = |a| a.bench_exit(true);
    for (tag, end, back) in [
        ("dont-save", dont_save, false),
        ("quit", quit, false),
        ("back-dont-save", dont_save, true),
        ("back-quit", quit, true),
    ] {
        let (mut app, base, take, _tx) = recording_into_its_take(&format!("rest-{tag}"), |r| {
            r.write(&silence(2, 100)).unwrap();
            r.pause().unwrap();
            r.resume("test");
        });
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.bench.session.recorder.as_ref().unwrap().releasing() {
            assert!(std::time::Instant::now() < until, "let go in time");
            app.tidy_recording();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let aside = base.join("aside");
        timegrapher_core::recorder::rename_settled(&take, &aside).unwrap();
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(6, 300)).unwrap();
        app.stop_listening();
        app.wait_for_save();
        window_back(&mut app);
        assert!(app.needs_save_confirmation(), "{tag}: asked");
        // The rest isn't read as if it were the whole take (#4112).
        assert!(app.bench.results.bg.stop_read.is_none(), "{tag}: not read");
        let why = app.message.take().unwrap().0;
        assert!(why.contains("the take no longer holds it"), "{why}");
        let said = app.confirm_text(None, false, false);
        assert!(said.ends_with(&take.display().to_string()), "{said}");
        assert!(said.contains("is kept, and offered again"), "{said}");
        assert!(app.close_bench_text().contains(&said), "Remove Station");
        if back {
            timegrapher_core::recorder::rename_settled(&aside, &take).unwrap();
            window_back(&mut app);
            app.save_again();
            app.wait_for_save();
            assert!(!app.needs_save_confirmation(), "{:?}", app.message);
        }
        end(&mut app);
        let found = unsaved::kept_sounds(&base.join("unsaved"));
        let partial: Vec<_> = found.iter().map(|k| k.partial).collect();
        assert_eq!(partial, vec![true; usize::from(!back)], "{tag}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Quit asks about a take still recorded into whose folder has gone with
/// its earlier hour, from another tab as from its own, and before it is
/// stopped: Cancel leaves it going. Quit Without Saving then quits, and the
/// rest is kept. The folder still there, quitting saves it and asks
/// nothing (#4117).
#[test]
fn quit_asks_about_a_take_whose_folder_went_from_any_tab() {
    use super::benches_tests::{closes, quit_answer};
    for (tag, moved, away) in [
        ("other-tab", true, true),
        ("own-tab", true, false),
        ("still-there", false, true),
    ] {
        let (mut app, base, take, _tx) = recording_into_its_take(&format!("quit-{tag}"), |r| {
            r.write(&silence(2, 100)).unwrap();
            r.pause().unwrap();
            r.resume("test");
        });
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.bench.session.recorder.as_ref().unwrap().releasing() {
            assert!(std::time::Instant::now() < until, "let go in time");
            app.tidy_recording();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        app.add_station();
        assert_eq!(app.add_bench(1), Some(1));
        if away {
            app.show_bench(1);
        }
        // Moved a moment ago: nothing has looked at it since, and only a
        // second came after its last save.
        if moved {
            timegrapher_core::recorder::rename_settled(&take, &base.join("aside")).unwrap();
        }
        app.with_bench(0, |a| {
            let r = a.bench.session.recorder.as_mut().unwrap();
            r.write(&silence(1, 300)).unwrap();
        });
        assert_eq!(closes(&mut app), !moved, "{tag}");
        if moved {
            assert_eq!(app.shown_at, 0, "{tag}: its tab shown");
            assert!(app.streams(), "{tag}: still listening");
            let said = app.confirm_text(None, false, false);
            assert!(said.starts_with("This sound can't be saved now."), "{said}");
            assert!(!quit_answer(&mut app, "Cancel"));
            assert!(app.streams() && !app.may_close, "{tag}: Cancel");
            assert!(!closes(&mut app), "{tag}: asks again");
            assert!(quit_answer(&mut app, "Quit Without Saving"), "{tag}");
            assert!(app.may_close, "{tag}");
            assert!(closes(&mut app), "{tag}: one Quit is enough");
        }
        eframe::App::on_exit(&mut app, None);
        let found = unsaved::kept_sounds(&base.join("unsaved"));
        assert_eq!(found.len(), usize::from(moved), "{tag}: the rest");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A station listening on another tab is drawn by the second, so its lost
/// microphone shows with the pointer still (#4157).
#[test]
fn a_station_listening_on_another_tab_is_drawn_each_second() {
    let (mut app, base, _, tx) = recording_into_its_take("other-tab-drawn", |_| {});
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.show_bench(1);
    let second = std::time::Duration::from_secs(1);
    assert_eq!(app.repaint_every(), Some(second));
    app.with_bench(0, |a| a.stop());
    assert_ne!(app.repaint_every(), Some(second), "no longer listening");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// So too a take whose last save failed, with every second still here
/// (Felix 89 on #4067): asked about from any tab, before it is stopped.
/// Nobody asked, as a Mac's Cmd+Q goes, its sound is kept.
#[test]
fn quit_asks_about_a_take_whose_last_save_failed_from_any_tab() {
    use super::benches_tests::{closes, quit_answer};
    for (tag, away) in [("other-tab", true), ("own-tab", false)] {
        let (mut app, base, take, _tx) = recording_into_its_take(&format!("lag-{tag}"), |_| {});
        let takes = take.parent().unwrap();
        std::fs::remove_dir_all(takes).unwrap();
        std::fs::write(takes, "in its place").unwrap();
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(12, 300)).unwrap();
        app.stream_tick();
        app.wait_for_save();
        assert!(app.take_lags() && app.rest_left().is_none(), "{tag}");
        app.add_station();
        assert_eq!(app.add_bench(1), Some(1));
        if away {
            app.show_bench(1);
        }
        assert!(!closes(&mut app), "{tag}: asks");
        assert_eq!(app.shown_at, 0, "{tag}: its tab shown");
        assert!(!quit_answer(&mut app, "Cancel"));
        assert!(app.streams() && !app.may_close, "{tag}: Cancel");
        eframe::App::on_exit(&mut app, None);
        let found = unsaved::kept_sounds(&base.join("unsaved"));
        let lengths: Vec<_> = found.iter().map(|k| k.duration_s).collect();
        assert_eq!(lengths, [Some(15.0)], "{tag}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Its folder put back once the app has quit, the next start doesn't call
/// that rest a copy of a take that lacks it (Walter 303 on #4067).
#[test]
fn the_rest_of_a_take_put_back_after_quitting_is_no_spare_copy() {
    let (mut app, base, take, _tx) = recording_into_its_take("rest-back-later", |r| {
        r.write(&silence(2, 100)).unwrap();
        r.pause().unwrap();
        r.resume("test");
    });
    // As it goes, so the note of its take is written.
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(6, 200)).unwrap();
    app.stream_tick();
    app.wait_for_save();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(std::time::Instant::now() < until, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let left = base.join("unsaved");
    let note = timegrapher_core::recorder::STREAMED_TO;
    let dir = app.recording_dir().unwrap();
    assert!(dir.join(note).is_file(), "as it goes");
    let aside = base.join("aside");
    timegrapher_core::recorder::rename_settled(&take, &aside).unwrap();
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(30, 300)).unwrap();
    app.bench_exit(true);
    timegrapher_core::recorder::rename_settled(&aside, &take).unwrap();
    let back = kept_sounds(&left);
    assert_eq!(back[0].streamed_to.as_deref(), Some(take.as_path()));
    let said = back[0].notice();
    assert!(said.contains("the take there lacks 0:3"), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Its take holding every second, there is no rest to keep: the take moved
/// then, nothing says there is (#4033).
#[test]
fn a_take_moved_once_it_holds_every_second_leaves_no_rest() {
    let base = std::env::temp_dir().join(format!("otg-no-rest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let info = TimegrapherApp::with_devices(Vec::new(), None).info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.keep_saved_hours_in_copy();
    r.write(&silence(2, 100)).unwrap();
    r.pause().unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.session.listen();
    app.bench.session.recorder = Some(r);
    let take = base.join("saved");
    app.save_into(&take);
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("saved").to_path_buf();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(std::time::Instant::now() < until, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    timegrapher_core::recorder::rename_settled(&take, &base.join("aside")).unwrap();
    let r = app.bench.session.recorder.as_ref().unwrap();
    assert!(!r.hours_reachable(), "the take alone held it");
    assert_eq!(app.rest_left(), None);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Hugh 4 and Trevor on #2060: saved into another folder after an hour
/// went to the first take alone, the first take deleted leaves the sound
/// whole where it was saved last: "Saved", and saved again there with no
/// refusal.
#[test]
fn deleting_an_earlier_take_leaves_the_one_saved_last_saved() {
    let (mut app, base, first, _tx) = recording_into_its_take("saved-elsewhere", |r| {
        r.write(&silence(2, 100)).unwrap();
        r.pause().unwrap();
        r.resume("test");
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(std::time::Instant::now() < until, "let go in time");
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(1, 200)).unwrap();
        app.stream_tick();
        app.wait_for_save();
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Save As… into a folder of the user's own.
    let other = base.join("mine");
    std::fs::create_dir_all(&other).unwrap();
    app.save_into(&other);
    app.wait_for_save();
    let second = app.bench.session.saved_to().unwrap().to_path_buf();
    assert!(second.starts_with(&other));
    std::fs::remove_dir_all(&first).unwrap();
    window_back(&mut app);
    assert!(app.saved_hours_reachable());
    assert_eq!(status_now(&app).0, "Saved");
    // Saved again there, with nothing refused.
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(2, 300)).unwrap();
    app.message = None;
    app.save_again();
    assert!(app.bench.keeping.saving.is_some(), "{:?}", app.message);
    app.wait_for_save();
    assert!(
        app.message.as_ref().is_none_or(|m| !m.1),
        "{:?}",
        app.message
    );
    assert_eq!(app.bench.session.saved_to(), Some(second.as_path()));
    assert_eq!(status_now(&app).0, "Saved");
    let _ = std::fs::remove_dir_all(&base);
}

/// With a take recording and Settings open, a click where Stop shows
/// lands on Settings, which fills the window (#3240), and a click outside
/// it closes Settings and nothing else: the take goes on, as a click
/// outside any sheet does. The window behind is dimmed by the one sheet backdrop,
/// so Stop doesn't read as live. Once Settings is closed, Stop stops
/// (Hugh on #2045).
#[test]
fn a_click_on_stop_behind_settings_only_closes_settings() {
    let (mut app, base) = save_failure_fixture("stop-behind-settings");
    app.library = Err("none in this test".into());
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running() && app.bench.session.mic());
    app.open_settings(crate::settings_window::Tab::General);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut time = 0.0;
    let mut pass = |app: &mut TimegrapherApp, after: f64, events: Vec<egui::Event>| {
        time += after;
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.listen_buttons(ui, false));
            app.settings_window(ctx);
        })
    };
    let stop = egui::pos2(8.0 + LISTEN_BUTTON / 2.0, 8.0 + LISTEN_BUTTON / 2.0);
    let settled = LISTEN_SETTLE_S * 2.0;
    // The sheet's first frame only sizes it.
    pass(&mut app, settled, Vec::new());
    let out = pass(&mut app, settled, Vec::new());
    let dimmed = out.shapes.iter().any(|c| {
        matches!(&c.shape, egui::Shape::Rect(r)
            if r.fill == theme::SHEET_BACKDROP && r.rect.contains(stop))
    });
    assert!(dimmed, "Stop sits under the sheet backdrop");
    // Settings fills the window (#3240): a click where Stop shows lands on
    // the sheet, and one in the room around it, on the backdrop, closes
    // it. Neither stops the take.
    pass(&mut app, settled, click_at(stop));
    assert!(app.settings_tab.is_some(), "a click on the sheet closes it");
    assert!(app.running(), "the click on the sheet stops the take");
    pass(&mut app, settled, click_at(egui::pos2(4.0, 4.0)));
    assert!(app.settings_tab.is_none(), "the click closes Settings");
    assert!(app.running(), "and the take goes on");
    pass(&mut app, settled, Vec::new());
    pass(&mut app, settled, click_at(stop));
    assert!(!app.running(), "Stop, now in view, stops");
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// Listen is blue, and Stop is grey in its place, while the input opens
/// too: blue there only ever means press to start (#4733).
#[test]
fn listen_is_blue_and_stop_is_grey() {
    use super::recording::opening::HOLD_OPEN;
    let (mut app, base) = save_failure_fixture("stop-grey");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let fill = |app: &mut TimegrapherApp| {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.listen_buttons(ui, false));
        });
        let button = Vec2::splat(LISTEN_BUTTON);
        let first = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect.size() == button => Some(r.fill),
            _ => None,
        });
        first.expect("no button drawn")
    };
    let p = theme::DARK;
    assert_eq!(fill(&mut app), p.accent, "Listen");
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running() && app.bench.session.mic());
    assert_eq!(fill(&mut app), p.control, "Stop");
    app.bench.recording.capture = None;
    HOLD_OPEN.with(|h| h.set(true));
    app.quick_listen(false);
    assert!(app.opening_input(), "{:?}", app.message);
    assert_eq!(fill(&mut app), p.control, "Stop, as the input opens");
    HOLD_OPEN.with(|h| h.set(false));
    let _ = std::fs::remove_dir_all(&base);
}

/// For #2108's test: the recording in `base` opened, with `pepsi` (in
/// the library at `root`) picked when `watch`; Listen pressed, and the
/// question drawn: the app, what it says, and the context drawn in.
fn listen_pressed_over_opened(
    base: &Path,
    root: &Path,
    pepsi: &str,
    watch: bool,
) -> (TimegrapherApp, Vec<String>, egui::Context) {
    let ctx = theme_ctx();
    let mut app = super::tests::opened_recording(base, "ym42_DU.wav", 12.0);
    app.use_library(Some(root.to_path_buf()));
    if watch {
        // A recording from outside the Watches folder stays on show.
        app.pick_watch(pepsi);
        assert_eq!(app.open_watch().unwrap().watch.name, "Pepsi");
    }
    // An input that can't be opened: Listen is tried, never heard.
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("no such input".into());
    assert!(app.take_on_show().is_some() && !app.needs_save_confirmation());
    assert!(app.listen_closes_opened());
    let name = watch.then_some("Pepsi");
    assert!(app
        .listen_hint(name)
        .ends_with(listen_card::CLOSES_OPENED_HINT));
    let frame = |app: &mut TimegrapherApp, t: f64, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            time: Some(t),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.listen_go(ui, None));
        });
    };
    // Listen counts from the frame after it shows, then takes a press.
    frame(&mut app, 0.0, Vec::new());
    frame(&mut app, 1.0, Vec::new());
    let at = egui::pos2(8.0 + LISTEN_BUTTON / 2.0, 8.0 + LISTEN_BUTTON / 2.0);
    frame(&mut app, 2.0, click_at(at));
    assert_eq!(app.confirm, Some(Confirm::CloseToListen(watch)));
    assert!(
        !app.running() && app.take_on_show().is_some(),
        "nothing closed yet"
    );
    let mut said = Vec::new();
    for _ in 0..2 {
        said = drawn_at(&ctx.run(egui::RawInput::default(), |ctx| app.confirm_dialog(ctx)))
            .into_iter()
            .map(|t| t.0)
            .collect::<Vec<_>>();
    }
    assert_eq!(
        app.confirm,
        Some(Confirm::CloseToListen(watch)),
        "it waits for an answer"
    );
    (app, said, ctx)
}

/// Listen beside a recording opened, with nothing unsaved in it,
/// asks before closing it (#2108): its hover says so, the question
/// names the recording and what starts, waits for an answer, and Esc
/// (as Cancel) leaves the recording on show. Close and Listen closes it
/// and starts a Quick Listen, or with a watch picked a take of that
/// watch. With its masks changed, the question about throwing them away
/// is asked instead; with nothing opened, Listen asks nothing.
#[test]
fn listen_over_a_recording_opened_asks_before_closing_it() {
    let base = std::env::temp_dir().join(format!("tg-app-listen-opened-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    std::fs::create_dir_all(&base).unwrap();
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let key = |key| egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let next = [(false, "a Quick Listen"), (true, "a new take of Pepsi")];
    for (watch, starts) in next {
        let (mut app, said, ctx) = listen_pressed_over_opened(&base, &root, &pepsi, watch);
        let text =
            format!("“ym42_DU.wav” closes unchanged, and {starts} starts on the microphone.");
        for words in [
            "Close the recording and listen?",
            text.as_str(),
            "Close and Listen",
            "Cancel",
        ] {
            assert!(said.iter().any(|s| s == words), "{words}: {said:?}");
        }
        // Close and Listen (Return): the recording goes, and Listen
        // starts, Quick Listen's or the watch's.
        let _ = ctx.run(key(egui::Key::Enter), |ctx| app.confirm_dialog(ctx));
        assert_eq!(app.confirm, None, "{starts}");
        assert!(app.take_on_show().is_none(), "{starts}: closed");
        assert_eq!(app.bench.recording.input, Input::Microphone, "{starts}");
        assert_eq!(app.bench.recording.quick_listen, !watch, "{starts}");
        assert_eq!(
            app.open_watch().map(|e| e.watch.name.clone()),
            watch.then(|| "Pepsi".to_string()),
            "{starts}"
        );
    }
    // Cancel (Esc is the E-STOP alone, #3285): the recording stays on
    // show, nothing listens.
    let (mut app, _, ctx) = listen_pressed_over_opened(&base, &root, &pepsi, false);
    let out = ctx.run(egui::RawInput::default(), |ctx| app.confirm_dialog(ctx));
    let at = (drawn_at(&out).into_iter())
        .find(|(t, _)| t == "Cancel")
        .expect("Cancel drawn")
        .1;
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for events in [
        vec![egui::Event::PointerMoved(at)],
        vec![button(true)],
        vec![button(false)],
    ] {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.confirm_dialog(ctx));
    }
    assert_eq!(app.confirm, None);
    assert!(
        !app.running() && app.take_on_show().is_some(),
        "still on show"
    );
    // Masks changed: the question about throwing them away instead.
    app.bench.take.masked = vec![(3.0, 4.0)];
    assert!(app.needs_save_confirmation() && !app.listen_closes_opened());
    // Nothing opened: Listen asks nothing of its own, and says nothing.
    app.new_session();
    assert!(app.take_on_show().is_none() && !app.listen_closes_opened());
    assert!(!app
        .listen_hint(None)
        .contains(listen_card::CLOSES_OPENED_HINT));
    assert!(!app
        .listen_hint(Some("Pepsi"))
        .contains(listen_card::CLOSES_OPENED_HINT));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Beat Error card where a reading has figures but no beat error from
/// either edge: listening, it waits for the Tick and the Tock; once the
/// sound is over (stopped, or an opened take at its newest moment) no
/// more is coming, so it says the fact, "Tick and Tock Unclear", with
/// Hugh 5's hover (#2162). The words paint whole on a narrow card, full
/// and compact, never cut.
#[test]
fn the_tick_and_tock_are_unclear_once_the_sound_is_over() {
    use super::readouts::{beat_error_card_wait, figure_row};
    use timegrapher_core::measure::Wait;
    let app = super::tests::synthetic(30.0, 5.0);
    assert!(!app.running(), "heard and over");
    let mut r = app.reading().expect("a reading");
    r.beat_error_unlock_ms = None;
    r.beat_error_ms = None;
    let words = |w: Wait| Some((w.title(), w.text()));
    let unclear = beat_error_card_wait(None, Some(&r), true);
    assert_eq!(unclear, words(Wait::TickAndTockUnclear));
    assert_eq!(
        unclear.as_ref().map(|w| w.1.as_str()),
        Some("Beat error needs the Tick and the Tock told apart: they weren't told apart in this stretch.")
    );
    assert_eq!(
        beat_error_card_wait(None, Some(&r), false),
        words(Wait::TickAndTock),
        "listening, a wait"
    );
    let shared = ("Under 10 s Heard".to_string(), "why".to_string());
    assert_eq!(
        beat_error_card_wait(Some(&shared), Some(&r), true),
        Some(shared),
        "the cards' shared words first"
    );
    let unclear = unclear.expect("words");
    let ctx = super::tests::themed();
    for compact in [true, false] {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(120.0, 40.0));
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    figure_row(ui, rect, None, "ms", Some(&unclear), "", (compact, Some(2)));
                });
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let painted: String = texts
            .iter()
            .filter(|t| t.0 != "—")
            .map(|t| t.0.clone())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(painted, "Tick and Tock Unclear", "{compact}: {texts:?}");
        for t in &texts {
            assert!(t.1.right() <= rect.right() + 0.5, "{compact}: {t:?} is cut");
        }
    }
}

/// The Beat Error card takes the sound over from the cards' own rule: a
/// stopped take says "Tick and Tock Unclear", at its newest moment and
/// moved back alike, since no figure word on a take that is over is a
/// wait (Hugh 5 on #2162; Vernon 111's mutants; Hugh 210 on #3332).
#[test]
fn the_beat_error_card_knows_when_the_sound_is_over() {
    use timegrapher_core::measure::Wait;
    let dir = std::env::temp_dir().join(format!("tg-be-over-{}", std::process::id()));
    let mut app = super::tests::synthetic(30.0, 5.0);
    let mut r = app.reading().expect("a reading");
    r.beat_error_unlock_ms = None;
    r.beat_error_ms = None;
    let words = |w: Wait| Some((w.title(), w.text()));
    let over = app.beat_error_words(None, Some(&r));
    assert_eq!(over, words(Wait::TickAndTockUnclear), "stopped, at its end");
    app.bench.panes_view.strip_end = Some(15.0);
    let back = app.beat_error_words(None, Some(&r));
    assert_eq!(
        back,
        words(Wait::TickAndTockUnclear),
        "the strip moved back"
    );
    app.bench.panes_view.strip_end = None;
    app.bench.session.listen();
    let _input = super::tests::queued_capture(&mut app, &dir);
    assert!(app.running());
    let live = app.beat_error_words(None, Some(&r));
    assert_eq!(live, words(Wait::TickAndTock), "still listening, it waits");
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(dir);
}

/// The Current Position card's Settle line writes the length as the
/// Settle field does (#1960, #2128): "1 min" at 60 s, never "60 s".
#[test]
fn the_cards_settle_line_writes_its_length_as_the_field_does() {
    assert_eq!(
        position_card::settle_hint(60.0),
        "Each change of position settles for 1 min (Settle, on the Positions Test pane), \
         and those seconds are left out of the readings."
    );
    assert!(
        position_card::settle_hint(20.0).starts_with("Each change of position settles for 20 s (")
    );
}

/// A new session deletes sound never saved where the user said it may go,
/// by Don't Save or a test's Throw Away, where a test's stand failed before
/// it began, and a Quick Listen's; anything else over 5 s is kept for the
/// next start. An answer holds for the recording it was about alone (#3897).
#[test]
fn sound_the_user_let_go_is_not_offered_again() {
    type End = fn(&mut TimegrapherApp);
    let new: End = |a| a.new_session();
    let dont_save: End = |a| {
        a.confirm = Some(Confirm::NewSession);
        press_in(a, "Don't Save", |a, ctx| a.confirm_dialog(ctx));
    };
    let throw_away: End = |a| {
        a.bench.test.test_keep = Some(TestKeep::Positions);
        press_in(a, "Throw Away", |a, ctx| a.test_keep_dialog(ctx));
    };
    let before_begun: End = |a| a.stopped_before_begun("Cycle", "The stand stopped", false);
    let quick: End = |a| {
        a.bench.recording.quick_listen = true;
        a.new_session()
    };
    let another: End = |a| {
        let dir = std::path::PathBuf::from("another recording");
        a.bench.keeping.let_go = Some((dir, false));
        a.new_session()
    };
    for (tag, end, secs, kept) in [
        ("nobody asked", new, 6, 1),
        ("under 5 s", new, 4, 0),
        ("dont save", dont_save, 6, 0),
        ("throw away", throw_away, 6, 0),
        ("before begun", before_begun, 6, 0),
        ("quick listen", quick, 6, 0),
        ("another's answer", another, 6, 1),
    ] {
        let base = std::env::temp_dir().join(format!("tg-app-let-go-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.quick_listen = false;
        app.bench.session.listen();
        let mut r = Recorder::start(&base.join("unsaved"), app.info("", 48000, 16)).unwrap();
        r.write(&silence(secs, 0)).unwrap();
        app.bench.session.recorder = Some(r);
        app.bench
            .session
            .pause(f64::from(secs as u32))
            .unwrap()
            .unwrap();
        end(&mut app);
        assert!(app.bench.session.recorder.is_none(), "{tag}: a new session");
        let found = unsaved::kept_sounds(&base.join("unsaved"));
        assert_eq!(found.len(), kept, "{tag}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Press `button` in the dialog `draw` shows.
pub(super) fn press_in(
    app: &mut TimegrapherApp,
    button: &str,
    draw: impl Fn(&mut TimegrapherApp, &egui::Context),
) {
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
        let out = ctx.run(input, |ctx| draw(app, ctx));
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

/// A take saved by hand, with no watch open, takes the seconds heard since,
/// at a new session as at a quit: it is there whole, and nothing is offered
/// back. Quit Without Saving adds none (#3897).
#[test]
fn a_take_saved_by_hand_takes_its_last_seconds() {
    type End = fn(&mut TimegrapherApp);
    let new: End = |a| a.new_session();
    let quit: End = |a| eframe::App::on_exit(a, None);
    let declined: End = |a| a.bench_exit(true);
    for (tag, end, whole_s) in [
        ("new", new, 5.0),
        ("quit", quit, 5.0),
        ("no", declined, 3.0),
    ] {
        let (mut app, base, take, _tx) = recording_into_its_take(&format!("hand-{tag}"), |_| {});
        app.bench.recording.quick_listen = false;
        assert!(!app.kept_take() && app.bench.session.saved_to().is_some());
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(2, 3)).unwrap();
        app.pause();
        end(&mut app);
        assert!(
            unsaved::kept_sounds(&base.join("unsaved")).is_empty(),
            "{tag}"
        );
        let there = unsaved::kept_sounds(take.parent().unwrap());
        let whole: Vec<_> = there.iter().map(|k| k.duration_s).collect();
        assert_eq!(whole, [Some(whole_s)], "{tag}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take deleted in the Watches view whose last save had failed: the sound
/// it lacks goes with it (#3897).
#[test]
fn a_take_deleted_after_its_last_save_failed_leaves_nothing() {
    let (mut app, base, take, _tx) = recording_into_its_take("deleted-lacking", |_| {});
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(2, 3)).unwrap();
    // Its session file can't be put in place.
    std::fs::remove_file(take.join(MANIFEST)).unwrap();
    std::fs::create_dir_all(take.join(MANIFEST).join("in its place")).unwrap();
    app.stop_listening();
    app.wait_for_save();
    assert_eq!(app.unsaved_s(), 2.0);
    app.answer_take_ask(watches::Ask::Delete {
        take: take.clone(),
        bytes: 0,
    });
    assert!(app.bench.session.recorder.is_none());
    let found = unsaved::kept_sounds(&base.join("unsaved"));
    assert!(found.is_empty(), "{} left", found.len());
    let _ = std::fs::remove_dir_all(&base);
}

/// Seconds heard for a watch and never saved, too few to ask about, make no
/// take in it as a new session begins (#3897).
#[test]
fn a_new_session_saves_no_take_of_a_few_seconds_never_saved() {
    let (mut app, base, _take, _tx) = recording_into_its_take("few-never-saved", |_| {});
    let Ok(Some(lib)) = &mut app.library else {
        panic!("no library")
    };
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    app.stop_listening();
    app.wait_for_save();
    app.new_session();
    let pepsi = match &app.library {
        Ok(Some(l)) => l.watches[0].watch.id.clone(),
        _ => panic!(),
    };
    app.pick_watch(&pepsi);
    app.bench.recording.quick_listen = false;
    app.bench.session.listen();
    let mut r = Recorder::start(&base.join("unsaved"), app.info("", 48000, 16)).unwrap();
    r.write(&silence(3, 50)).unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.pause(3.0).unwrap().unwrap();
    assert!(app.kept_take() && app.bench.session.saved_to().is_none());
    app.new_session();
    let takes = base
        .join("Timegrapher Data")
        .join("Pepsi")
        .join(library::TAKES);
    let made = std::fs::read_dir(&takes).map_or(0, |d| d.count());
    assert_eq!(made, 0);
    assert!(unsaved::kept_sounds(&base.join("unsaved")).is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
