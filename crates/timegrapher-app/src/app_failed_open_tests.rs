//! A take that can't be opened leaves the one on show as it was: its
//! masks, positions, settings and whether it has changes to save (#3422).

use super::tests::{
    opened_recording, queued_capture, quiet_input, reopened, save_failure_fixture, synthetic,
};
use super::*;

/// The take on show: its marks, their saved copy, its settings, and what
/// the tools and notes beside them say.
fn on_show(app: &TimegrapherApp) -> String {
    let t = &app.bench.take;
    format!(
        "{:#?}",
        (
            (&t.masked, &t.opened_masks, t.masking, t.brush),
            (app.positions_now(), &t.opened_positions),
            (app.watch_setup(), t.usb_whine, &t.plan_link, &t.stand_notes),
            (&t.pending_recorded, &t.carried_positions, &t.take_breaks),
            (&app.bench.keeping.opened_path, &app.bench.keeping.open_note),
            (&app.bench.recording.file_path, app.take_on_show()),
            (app.marks_unsaved(), &app.watches_view.watch_open),
        )
    )
}

/// A take of 12 s in `dir`, dial up then crown up, 2 to 4 s masked.
fn good_take(dir: &Path) -> PathBuf {
    let _ = opened_recording(dir, "audio-001.wav", 12.0);
    let entry = |rest: &str| format!("[[recording]]\nfile = \"audio-001.wav\"\n{rest}\n");
    std::fs::write(
        dir.join(MANIFEST),
        format!(
            "watch = \"Mine\"\nlift = 48.0\nbph = 28800\n\n{}{}",
            entry("position = \"DU\"\nend_s = 6.0\nsettle_s = 0.0\nmasked = [[2.0, 4.0]]"),
            entry("position = \"CU\"\nstart_s = 6.0\nsettle_s = 0.0"),
        ),
    )
    .unwrap();
    dir.join("audio-001.wav")
}

/// A folder that can't be opened: `sound` or `wav` in it, and `toml`.
fn bad_take(dir: &Path, sound: Result<&Path, &[u8]>, toml: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let to = dir.join("audio-001.wav");
    match sound {
        Ok(from) => drop(std::fs::copy(from, to).unwrap()),
        Err(bytes) => std::fs::write(to, bytes).unwrap(),
    }
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    dir.to_path_buf()
}

/// Takes that can't be opened, and what is wrong with each.
fn bad_takes(base: &Path, sound: &Path) -> Vec<(&'static str, PathBuf)> {
    let take = |what: &'static str, sound: Result<&Path, &[u8]>, toml: &str| {
        (what, bad_take(&base.join(what), sound, toml))
    };
    let whole = "[[recording]]\nfile = \".\"\n";
    let good = Ok(sound);
    // Kept as its analysis alone, then its beats deleted.
    let kept = bad_take(&base.join("to keep"), good, whole);
    let plan = timegrapher_core::analysis_take::plan_keep(&kept, &Default::default()).unwrap();
    let kept = analysis_take::write_kept(&kept, &plan, serde_json::Value::Null, |_| {}).unwrap();
    std::fs::remove_file(kept.join(analysis_take::DIR).join(analysis_take::BEATS)).unwrap();
    let clocks = "[[recording]]\nfile = \".\"\nclock = \"a.tsv\"\nend_s = 6.0\n\n\
                  [[recording]]\nfile = \".\"\nclock = \"b.tsv\"\nstart_s = 6.0\n";
    vec![
        take("broken file", Err(b"not a wav"), whole),
        take("bad session file", good, "[[recording]\n"),
        take("two clock logs", good, clocks),
        take(
            "missing clock log",
            good,
            &format!("{whole}clock = \"clock.tsv\"\n"),
        ),
        ("missing beats", kept),
        ("no file", base.join("gone").join("audio-001.wav")),
    ]
}

/// Whatever is wrong with the take asked for, the one on show stays as it
/// was, over a take with nothing to save and over one masked and painted
/// since, which Save then saves whole.
#[test]
fn a_take_that_cant_be_opened_leaves_the_one_on_show() {
    let base = std::env::temp_dir().join(format!("otg-failed-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let good = base.join("good");
    let sound = good_take(&good);
    let bad = bad_takes(&base, &sound);
    let mut app = reopened(&good);
    app.watches_view.watch_open = Some("Mine".into());
    for unsaved in [false, true] {
        if unsaved {
            app.mask(8.0, 9.0);
            app.bench.take.brush = Some(Position::CrownLeft);
            app.paint_position(4.0, 5.0);
        }
        assert_eq!(app.marks_unsaved(), unsaved);
        let before = on_show(&app);
        for (what, bad) in &bad {
            app.bench.recording.file_path = bad.display().to_string();
            app.open_recording_as(bad, false, true);
            assert!(app.bench.recording.batch.is_none(), "{what} is being read");
            assert!(app.message.as_ref().is_some_and(|m| m.1), "{what}");
            assert_eq!(on_show(&app), before, "{what}");
        }
    }
    app.save_marks();
    let (_, entries) = read_manifest(&good).unwrap().unwrap();
    assert_eq!(entries[0].masked, [[2.0, 4.0], [8.0, 9.0]]);
    assert!(entries.iter().any(|e| e.position.as_deref() == Some("CL")));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take that fails only once it is read, its clock log no clock log,
/// leaves nothing of the one before it to save into its folder, and
/// nothing of its own to the next: paint across where its entries met is
/// one stretch there (Vernon 411 on #3526).
#[test]
fn a_take_that_fails_while_it_is_read_has_nothing_to_save() {
    let base = std::env::temp_dir().join(format!("otg-failed-read-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let good = base.join("good");
    let sound = good_take(&good);
    let toml = "[[recording]]\nfile = \".\"\nposition = \"DU\"\nclock = \"clock.tsv\"\n\
                end_s = 6.0\n\n[[recording]]\nfile = \".\"\nposition = \"CU\"\n\
                clock = \"clock.tsv\"\nstart_s = 6.0\nwind_h = 24.0\n";
    let bad = bad_take(&base.join("bad"), Ok(&sound), toml);
    std::fs::write(bad.join("clock.tsv"), "nothing\n").unwrap();
    let mut app = reopened(&good);
    app.open_recording(&bad, false);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    assert!(
        app.message.as_ref().is_some_and(|m| m.1),
        "{:?}",
        app.message
    );
    assert!(!app.marks_unsaved());
    let alone = base.join("alone.wav");
    std::fs::copy(&sound, &alone).unwrap();
    app.open_recording(&alone, false);
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    app.bench.take.brush = Some(Position::CrownLeft);
    app.paint_position(4.0, 8.0);
    let shown = app.bench.session.stretches();
    assert_eq!(shown.len(), 3, "{shown:?}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Over a microphone session the same: its masks stay, and it is what is
/// on show, not set aside for a recording that never opened.
#[test]
fn a_take_that_cant_be_opened_leaves_the_microphones_session() {
    let mut app = synthetic(10.0, 0.0);
    app.bench.session.listen();
    let _ = app.bench.session.pause(10.0);
    app.mask(4.0, 6.0);
    app.open_picked(PathBuf::from("/nowhere/take.wav"));
    assert!(
        app.message.as_ref().is_some_and(|m| m.1),
        "{:?}",
        app.message
    );
    assert_eq!(app.bench.take.masked, [(4.0, 6.0)]);
    assert!(app.bench.session.mic() && !app.mic_session_set_aside());
}

/// Picked while the microphone is still opening, a take that can't be
/// opened leaves the session that then listens on show (Vernon 411 on
/// #3526).
#[test]
fn a_take_that_cant_be_opened_leaves_the_microphone_opening() {
    use super::recording::opening::HOLD_OPEN;
    let base = std::env::temp_dir().join(format!("otg-failed-opening-{}", std::process::id()));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    HOLD_OPEN.with(|h| h.set(true));
    app.start_microphone();
    HOLD_OPEN.with(|h| h.set(false));
    assert!(app.opening_input());
    app.open_picked(PathBuf::from("/nowhere/take.wav"));
    assert!(app.message.as_ref().is_some_and(|m| m.1));
    let (capture, _tx) = quiet_input(&base);
    app.opened_with(capture);
    assert!(app.running(), "{:?}", app.message);
    app.stop();
    assert!(app.bench.recording.input == Input::Microphone);
    assert!(!app.mic_session_set_aside());
    let _ = std::fs::remove_dir_all(&base);
}

/// The take the bench is recording into is stopped before its files are
/// checked, as they are not whole until then: here they never are.
#[test]
fn opening_the_take_being_recorded_stops_it_first() {
    let (mut app, base) = save_failure_fixture("open-held");
    let _tx = queued_capture(&mut app, &base);
    let held = bad_take(&base.join("held"), Err(b"not yet"), "");
    let metadata = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, held.clone(), metadata);
    // Another take that can't be opened leaves it recording.
    app.open_recording(&base.join("other"), false);
    assert!(app.running());
    app.open_recording(&held, false);
    assert!(!app.running());
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// Open's question closed without opening anything leaves what is on
/// show as it was: a stopped microphone session on the strip (#3576), and
/// an opened take, its sound still read from its own files.
#[test]
fn a_question_closed_leaves_what_is_on_show() {
    let base = std::env::temp_dir().join(format!("otg-open-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let good = base.join("good");
    good_take(&good);
    let other = base.join("other");
    good_take(&other);
    let root = base.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    let ctx = super::tests::themed();
    let outside = || egui::RawInput {
        events: std::iter::once(egui::Event::PointerMoved(egui::pos2(1.0, 1.0)))
            .chain([true, false].map(|pressed| egui::Event::PointerButton {
                pos: egui::pos2(1.0, 1.0),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }))
            .collect(),
        ..Default::default()
    };
    let cancel = |app: &mut TimegrapherApp| {
        app.open_picked(other.clone());
        assert!(app.bench.keeping.open_ask.is_some(), "asked");
        for input in [Default::default(), Default::default(), outside()] {
            let _ = ctx.run(input, |ctx| app.open_ask_dialog(ctx));
        }
        assert!(app.bench.keeping.open_ask.is_none(), "closed");
    };

    let mut app = synthetic(10.0, 0.0);
    app.use_library(Some(root.clone()));
    app.bench.session.listen();
    let _ = app.bench.session.pause(10.0);
    cancel(&mut app);
    assert!(app.bench.session.mic() && !app.mic_session_set_aside());
    drop(app);

    let mut app = reopened(&good);
    app.use_library(Some(root.clone()));
    let (before, files) = (on_show(&app), app.opened_files());
    assert!(!files.is_empty());
    cancel(&mut app);
    assert_eq!(on_show(&app), before);
    assert_eq!(app.opened_files(), files);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take opened from Watches over unsaved sound asks first, and Cancel
/// there leaves the microphone's session on the strip too (#3576).
#[test]
fn a_take_of_watches_asked_about_leaves_the_microphones_session() {
    let (mut app, base) = save_failure_fixture("open-asked");
    for at in 2..20 {
        super::tests::append_save_test_second(&mut app, at);
    }
    let _ = app.bench.session.pause(19.0);
    app.take_action(Some(watches::TakeAction::Open(base.join("take"))));
    assert!(matches!(app.confirm, Some(Confirm::Open { .. })));
    assert!(app.bench.session.mic() && !app.mic_session_set_aside());
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// A mask painted on the recording on show while the microphone opens is
/// asked about before listening lets it go, and what waited on the
/// microphone waits for the answer (#4025).
#[test]
fn a_mask_painted_while_the_microphone_opens_is_asked_about() {
    use super::recording::opening::HOLD_OPEN;
    let base = std::env::temp_dir().join(format!("otg-mask-opening-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = opened_recording(&base, "a_DU.wav", 30.0);
    HOLD_OPEN.with(|h| h.set(true));
    app.start_microphone();
    app.when_opened(|a| a.info_msg("what waited".into()));
    app.bench.test.ready_while_opening = Some(NewTake::Positions);
    assert!(app.opening_input() && app.confirm.is_none());
    app.mask(10.0, 14.0);
    let (capture, _tx) = quiet_input(&base);
    app.opened_with(capture);
    assert_eq!(app.confirm, Some(Confirm::Microphone));
    assert!(!app.running() && !app.opening_input() && app.marks_unsaved());
    assert_eq!(app.bench.take.masked, [(10.0, 14.0)]);
    assert_eq!(app.message, None);
    // The test whose Start Test waited is set up again, for Cancel.
    assert_eq!(app.bench.test.test_ready, Some(NewTake::Positions));
    // Don't Save: it opens again, and listens.
    app.confirm = None;
    app.listen_after_ask();
    assert_eq!(app.bench.test.test_ready, None);
    let (capture, _tx) = quiet_input(&base);
    app.opened_with(capture);
    HOLD_OPEN.with(|h| h.set(false));
    assert!(app.running() && app.confirm.is_none());
    assert_eq!(app.bench.take.masked, []);
    assert_eq!(app.message.as_ref().unwrap().0, "what waited");
    app.stop_listening();
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// An unsaved take found at the start, opened over unsaved sound, asks
/// first, and leaves the microphone's session on the strip too (#3576).
#[test]
fn an_unsaved_take_asked_about_leaves_the_microphones_session() {
    let (mut app, base) = save_failure_fixture("kept-asked");
    for at in 2..20 {
        super::tests::append_save_test_second(&mut app, at);
    }
    let _ = app.bench.session.pause(19.0);
    let k = super::unsaved::KeptSound {
        dir: base.join("take"),
        started: None,
        duration_s: None,
        bytes: 0,
        streamed_to: None,
        parts: false,
        partial: false,
        device_id: None,
    };
    app.last_run.kept.push(k.clone());
    app.open_kept(&k, &k.dir);
    assert!(matches!(app.confirm, Some(Confirm::Open { .. })));
    assert!(app.bench.session.mic() && !app.mic_session_set_aside());
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}
