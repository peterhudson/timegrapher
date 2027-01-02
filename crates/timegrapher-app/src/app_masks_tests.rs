//! Masks and marks: masked stretches, the position brush, painting on a
//! take and saving what was painted, and averages across a mask.

use super::tests::{
    opened_recording, painted_text, queued_capture, reopened, screen, synthetic, themed,
};
use super::*;
use std::time::{Duration, Instant};
use timegrapher_core::synth::{generate, SynthConfig};

#[test]
fn fit_shows_the_whole_session() {
    let mut app = synthetic(40.0, 0.0);
    app.bench.panes_view.strip_end = Some(10.0);
    app.fit_strip();
    assert!(app.bench.panes_view.strip_fit);
    assert_eq!(app.bench.panes_view.strip_end, None);
    // The whole session: to the take's end, its newest reading or beat,
    // as the charts under the strip end (#1256).
    let end = app.take_span().unwrap().1;
    assert!((app.bench.panes_view.strip.span_s - end).abs() < 1e-9);
    assert!(end >= app.latest_s() && app.latest_s() > 35.0);
}

/// Painting on a take opened lights Save, whose menu offers Save
/// Changes first, and the status bar says the changes aren't saved.
#[test]
fn painting_on_an_opened_take_lights_save() {
    let base = std::env::temp_dir().join(format!("tg-app-paint-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = opened_recording(&base, "reverso_DU.wav", 30.0);
    app.bench.take.brush = Some(Position::CrownLeft);
    app.paint_position(10.0, 20.0);
    assert!(app.marks_unsaved());
    let ctx = themed();
    let status = ctx.run(screen(), |ctx| {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| app.status_bar(ui));
    });
    assert!(painted_text(&status).contains("Changes not saved"));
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
    pass(&mut app, click(egui::pos2(8.0 + 16.0, 8.0 + 16.0)));
    let drawn = pass(&mut app, Vec::new());
    let at = drawn
        .iter()
        .find(|t| t.0 == "Save Changes")
        .unwrap_or_else(|| panic!("{drawn:?}"))
        .1;
    pass(&mut app, click(at));
    pass(&mut app, Vec::new());
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    let _ = std::fs::remove_dir_all(&base);
}

/// After a Positions Test, Start a New Test starts a new take, asking
/// first about sound not saved; it never carries on the stopped one.
#[test]
fn a_new_test_after_one_is_a_new_take() {
    let base = std::env::temp_dir().join(format!("tg-app-new-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    app.bench.test.guided = Some(guided::Test::new());
    app.bench.test.positions_take = true;
    assert!(app.can_resume());
    app.start_guided(None);
    assert!(!app.running(), "the stopped take isn't carried on");
    assert!(matches!(
        app.confirm,
        Some(Confirm::NewTake(NewTake::Positions))
    ));
    assert!(
        app.bench.test.guided.is_some(),
        "nothing let go before the answer"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Masks on a lone recording are asked about, and saved to a new
/// session file that makes its folder a take, written as a take
/// recorded here with the same settings would be; they come back when
/// it is opened again.
#[test]
fn masks_on_a_lone_recording_are_saved_beside_it() {
    let base = std::env::temp_dir().join(format!("tg-app-mask-lone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = opened_recording(&base, "reverso_DD.wav", 30.0);
    assert!(!app.needs_save_confirmation(), "nothing changed yet");
    app.mask(10.0, 14.0);
    assert!(app.marks_unsaved());
    app.open_recording(&base.join("reverso_DD.wav"), true);
    assert!(
        matches!(app.confirm, Some(Confirm::Open { .. })),
        "asked first"
    );
    app.confirm = None;
    app.save_marks();
    assert!(!app.marks_unsaved());
    let text = std::fs::read_to_string(base.join(MANIFEST)).unwrap();
    let m: Manifest = toml::from_str(&text).unwrap();
    // What the recorder writes for a take with these settings: the
    // default lift is written as assumed, not chosen.
    let mut want = app.manifest_header();
    want.recordings = vec![RecordingEntry {
        file: ".".into(),
        position: Some("DD".into()),
        settle_s: Some(0.0),
        masked: vec![[10.0, 14.0]],
        ..Default::default()
    }];
    assert_eq!(text, toml::to_string_pretty(&want).unwrap());
    assert_eq!(m.lift_known, Some(false));
    assert_eq!(m.calibre, None);
    // The app reads the folder, and the file in it, as a take.
    for open in [base.clone(), base.join("reverso_DD.wav")] {
        let again = reopened(&open);
        assert_eq!(again.bench.take.masked, [(10.0, 14.0)]);
        assert_eq!(again.bench.take.position, Position::DialDown);
        assert!(!again.needs_save_confirmation());
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Starting the microphone, or a Positions Test, over a recording whose
/// masks changed asks first, and keeps them until listening starts.
#[test]
fn listening_asks_before_unsaved_masks_go() {
    let base = std::env::temp_dir().join(format!("tg-app-mask-mic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = opened_recording(&base, "a.wav", 12.0);
    app.mask(2.0, 5.0);
    app.start_microphone();
    assert!(matches!(app.confirm, Some(Confirm::Microphone)));
    assert_eq!(app.bench.take.masked, [(2.0, 5.0)], "nothing let go yet");
    // A Positions Test asked for waits on the same answer.
    app.confirm = None;
    app.start_guided(None);
    assert!(matches!(app.confirm, Some(Confirm::Microphone)));
    assert_eq!(
        app.bench.test.guided_after_ask,
        Some((guided::Kind::Positions, None))
    );
    // Answered, with an input that can't be opened: the masks stay on
    // show, still to save.
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("no such input".into());
    app.confirm = None;
    app.listen_after_ask();
    assert!(!app.running());
    assert_eq!(app.bench.take.masked, [(2.0, 5.0)]);
    assert!(app.marks_unsaved());
    assert_eq!(app.bench.test.guided_after_ask, None);
    assert!(!app.bench.take.masks_let_go);
    let _ = std::fs::remove_dir_all(&base);
}

/// A lone recording beside others isn't made a take of: saving its
/// masks is refused and nothing is written.
#[test]
fn masks_are_not_saved_into_a_folder_of_other_recordings() {
    let base = std::env::temp_dir().join(format!("tg-app-mask-others-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    opened_recording(&base, "a.wav", 12.0);
    let mut app = opened_recording(&base, "b.wav", 12.0);
    app.mask(2.0, 5.0);
    app.save_marks();
    assert!(app.marks_unsaved(), "still unsaved");
    assert!(!base.join(MANIFEST).exists());
    let said = app
        .message
        .as_ref()
        .map(|m| m.0.clone())
        .unwrap_or_default();
    assert!(said.contains("1 other recording"), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Saving masks to a take changes only `masked` on the entries for what
/// was opened: comments, keys this app doesn't read and other entries
/// stay, and the file still reads as the take it was.
#[test]
fn masks_saved_to_a_take_leave_the_rest_of_its_file() {
    let base = std::env::temp_dir().join(format!("tg-app-mask-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let original = "# A hand-written note\n\
        watch = \"Test\"\n\
        lift = 52.0\n\
        owner = \"kept\" # and its note\n\n\
        [[recording]]\n\
        file = \"take.wav\"\n\
        position = \"CU\"\n\
        masked = [[1.0, 2.0]]\n\n\
        [[recording]]\n\
        file = \"other.wav\"\n\
        position = \"CD\"\n";
    std::fs::write(base.join(MANIFEST), original).unwrap();
    let mut app = opened_recording(&base, "take.wav", 20.0);
    assert_eq!(app.bench.take.masked, [(1.0, 2.0)]);
    app.mask(6.0, 9.5);
    app.save_marks();
    assert!(!app.marks_unsaved());
    let text = std::fs::read_to_string(base.join(MANIFEST)).unwrap();
    assert_eq!(
        text,
        original.replace("[[1.0, 2.0]]", "[[1.0, 2.0], [6.0, 9.5]]"),
        "only the masks changed"
    );
    let (_, entries) = read_manifest(&base.join("take.wav")).unwrap().unwrap();
    assert_eq!(entries[0].masked, [[1.0, 2.0], [6.0, 9.5]]);
    // Every mask brought back: the key goes.
    app.set_masked(Vec::new());
    app.save_marks();
    let text = std::fs::read_to_string(base.join(MANIFEST)).unwrap();
    assert_eq!(text, original.replace("masked = [[1.0, 2.0]]\n", ""));
    assert!(!base.join(".session.toml.saving").exists());
    let _ = std::fs::remove_dir_all(&base);
}

/// The Position Brush on a recording opened from disk: a stretch
/// painted is asked about before it goes, and Save puts one entry per
/// stretch in its session file in place of the entries for what was
/// opened, each keeping the rest of what the first said; the take opens
/// with them again. Comments, keys this app doesn't read and the other
/// recording's entry stay.
/// Positions painted on a take in a watch and saved show in the
/// Watches view's row for it at once.
#[test]
fn a_painted_take_in_a_watch_shows_what_was_saved() {
    let base = std::env::temp_dir().join(format!("tg-app-paint-row-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    drop(lib);
    let take = root
        .join("Pepsi")
        .join(library::TAKES)
        .join("2026-10-25 10.00 Dial Up");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "lift = 52.0\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let mut app = opened_recording(&take, "take.wav", 80.0);
    app.use_library(Some(root.clone()));
    let positions = |app: &TimegrapherApp| match &app.library {
        Ok(Some(l)) => l.find("Pepsi").unwrap().takes[0].positions.clone(),
        _ => panic!("no library"),
    };
    assert_eq!(positions(&app), ["DU"]);
    app.bench.take.brush = Some(Position::CrownUp);
    app.paint_position(10.04, 40.0);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    // The take now starts in CU: the Dial Up entry before it is empty
    // (10.0 to 10.0), reads nothing and is not one of its positions; Dial
    // Up comes back after 40 s (Norm on #1980, Vernon on #2021).
    assert_eq!(positions(&app), ["CU", "DU"]);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn positions_painted_on_a_take_are_saved_to_it() {
    let base = std::env::temp_dir().join(format!("tg-app-paint-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let original = "# A hand-written note\n\
        watch = \"Test\"\n\
        lift = 52.0\n\n\
        [[recording]]\n\
        file = \"take.wav\"\n\
        position = \"DU\"\n\
        notes = \"kept\" # and its note\n\n\
        [[recording]]\n\
        file = \"other.wav\"\n\
        position = \"CD\"\n";
    std::fs::write(base.join(MANIFEST), original).unwrap();
    let mut app = opened_recording(&base, "take.wav", 80.0);
    assert_eq!(app.bench.take.position, Position::DialUp);
    assert!(!app.marks_unsaved());
    app.bench.take.brush = Some(Position::CrownUp);
    app.paint_position(10.04, 40.0);
    assert!(app.marks_unsaved());
    assert_eq!(
        app.bench.take.position,
        Position::DialUp,
        "Dial Up again after it"
    );
    assert_eq!(
        app.bench.session.stretches(),
        [
            (0.0, Position::DialUp),
            (10.0, Position::CrownUp),
            (40.0, Position::DialUp)
        ]
    );
    // The readings are cut at each change: none reaches across one.
    let breaks = app.bench.recording.live.as_ref().unwrap().breaks().to_vec();
    assert!(
        breaks.contains(&10.0) && breaks.contains(&40.0),
        "{breaks:?}"
    );
    app.open_recording(&base.join("take.wav"), true);
    assert!(
        matches!(app.confirm, Some(Confirm::Open { .. })),
        "asked first"
    );
    app.confirm = None;
    app.save_marks();
    assert!(!app.marks_unsaved());
    let text = std::fs::read_to_string(base.join(MANIFEST)).unwrap();
    let entry = |pos: &str, times: &str, comment: bool| {
        format!(
            "[[recording]]\nfile = \"take.wav\"\nposition = \"{pos}\"\nnotes = \"kept\"{}\n{times}\n",
            if comment { " # and its note" } else { "" }
        )
    };
    // Painted, so nothing settles at either edge; what was recorded,
    // Dial Up throughout, is kept under it. The take's own settling
    // at its start is cut where the paint begins (the design guide's
    // mark 51), so its Dial Up before the paint is all settling and
    // nothing of it is read.
    let want = format!(
        "# A hand-written note\nwatch = \"Test\"\nlift = 52.0\n\n{}\n{}\n{}\n\
         [[recording]]\nfile = \"other.wav\"\nposition = \"CD\"\n\n\
         [[recorded]]\nfile = \"take.wav\"\nposition = \"DU\"\nstart_s = 20.0\n",
        entry("DU", "start_s = 10.0\nend_s = 10.0\nsettle_s = 0.0", true),
        entry("CU", "start_s = 10.0\nend_s = 40.0\nsettle_s = 0.0", false),
        entry("DU", "start_s = 40.0\nsettle_s = 0.0", false),
    );
    assert_eq!(text, want);
    // That Dial Up has nothing to read, which every surface leaves
    // out of the take's readings rather than failing on it.
    let saved: Manifest = toml::from_str(&text).unwrap();
    let read: Vec<bool> = saved
        .recordings
        .iter()
        .filter(|e| e.file == "take.wav")
        .map(timegrapher_core::take::reads_nothing)
        .collect();
    assert_eq!(read, [true, false, false]);
    let mut again = reopened(&base.join("take.wav"));
    assert_eq!(
        again.bench.session.stretches(),
        app.bench.session.stretches()
    );
    assert_eq!(again.bench.session.settles(), app.bench.session.settles());
    assert_eq!(
        again.bench.session.painted_spans(again.bench.take.position),
        [(10.0, 40.0, Position::CrownUp)]
    );
    assert!(!again.marks_unsaved());
    // Remove Painting, opened again: Dial Up throughout with the settling
    // it began with, as recorded, and saved so, with nothing kept under it.
    again.remove_painting(20.0);
    assert_eq!(again.bench.session.stretches(), [(0.0, Position::DialUp)]);
    assert_eq!(again.bench.session.settles(), [(0.0, 20.0)]);
    assert!(again.marks_unsaved());
    again.save_marks();
    let text = std::fs::read_to_string(base.join(MANIFEST)).unwrap();
    assert!(text.contains("start_s = 20.0"), "{text}");
    assert!(!text.contains("[[recorded]]"), "{text}");
    assert_eq!(text.matches("take.wav").count(), 1, "{text}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Two recordings of one folder, each opened by itself and painted, keep
/// what was recorded under each: painted one after the other, or both open
/// at once (#3961). Remove Painting on one brings its own positions back
/// and leaves the other's record. A list that names no recording, as files
/// had it before, is still each's.
#[test]
fn two_recordings_of_a_folder_keep_their_own_recorded_positions() {
    use Position::{CrownUp, DialDown, DialUp};
    let base = std::env::temp_dir().join(format!("otg-two-recorded-{}", std::process::id()));
    let start = |tag: &str, more: &str| {
        let dir = base.join(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let entry =
            |f: &str, p: &str| format!("[[recording]]\nfile = \"{f}\"\nposition = \"{p}\"\n\n");
        let text = entry("du.wav", "DU") + &entry("dd.wav", "DD") + more;
        std::fs::write(dir.join(MANIFEST), text).unwrap();
        for f in ["du.wav", "dd.wav"] {
            drop(opened_recording(&dir, f, 40.0));
        }
        dir
    };
    let paint = |app: &mut TimegrapherApp| {
        app.bench.take.brush = Some(CrownUp);
        app.paint_position(24.0, 30.0);
        app.save_marks();
        assert!(!app.marks_unsaved(), "{:?}", app.message);
    };
    let recorded = |dir: &Path| {
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let m: Manifest = toml::from_str(&text).unwrap();
        let mut each: Vec<_> = (m.recorded.into_iter())
            .map(|r| (r.file.unwrap_or_default(), r.position, r.start_s))
            .collect();
        each.sort_by(|a, b| a.0.cmp(&b.0));
        each
    };
    let of = |f: &str, p: &str| (f.to_string(), p.to_string(), Some(20.0));
    let both = [of("dd.wav", "DD"), of("du.wav", "DU")];
    for at_once in [false, true] {
        let dir = start(&format!("two-{at_once}"), "");
        let mut du = reopened(&dir.join("du.wav"));
        let early = at_once.then(|| reopened(&dir.join("dd.wav")));
        paint(&mut du);
        let mut dd = early.unwrap_or_else(|| reopened(&dir.join("dd.wav")));
        assert_eq!(dd.bench.session.recorded(), None, "not painted");
        paint(&mut dd);
        assert_eq!(recorded(&dir), both, "{at_once}");
        for (f, was) in [("du.wav", DialUp), ("dd.wav", DialDown)] {
            let mut again = reopened(&dir.join(f));
            assert_eq!(
                again.bench.session.stretches(),
                [(0.0, was), (24.0, CrownUp), (30.0, was)]
            );
            again.remove_painting(26.0);
            assert_eq!(again.bench.session.stretches(), [(0.0, was)]);
            assert_eq!(again.bench.session.settles(), [(0.0, 20.0)]);
            if f == "dd.wav" {
                again.save_marks();
            }
        }
        assert_eq!(recorded(&dir), both[1..], "{at_once}");
    }
    let dir = start(
        "before",
        // dd.wav listed twice, as a recording of two positions is.
        "[[recording]]\nfile = \"dd.wav\"\nposition = \"CU\"\nstart_s = 35.0\n\n\
         [[recorded]]\nposition = \"DD\"\nstart_s = 20.0\n",
    );
    paint(&mut reopened(&dir.join("du.wav")));
    let named = recorded(&dir);
    assert_eq!(named[0], of("dd.wav", "DD"));
    assert!(named[1..].iter().all(|r| r.0 == "du.wav"), "{named:?}");
    // Where the session file lists one recording it is named nowhere, so
    // builds from before this one read it.
    let one = base.join("one");
    std::fs::create_dir_all(&one).unwrap();
    let text = "[[recording]]\nfile = \"du.wav\"\nposition = \"DU\"\n";
    std::fs::write(one.join(MANIFEST), text).unwrap();
    drop(opened_recording(&one, "du.wav", 40.0));
    paint(&mut reopened(&one.join("du.wav")));
    assert_eq!(recorded(&one), [of("", "DU")]);
    let _ = std::fs::remove_dir_all(&base);
}

/// A change of position dragged moves with its settling; painting to
/// the newest beat puts the watch in that position from then on; the
/// brush is put down by the Mask tool, never by Esc (the E-STOP alone,
/// #3285), and isn't offered
/// during a Positions Test.
#[test]
fn the_position_brush_paints_and_moves_changes() {
    let mut app = synthetic(60.0, 0.0);
    app.bench.take.brush = Some(Position::CrownLeft);
    app.paint_position(20.0, 30.0);
    app.move_position_change(20.0, 15.0);
    assert_eq!(
        app.bench.session.stretches()[1],
        (15.0, Position::CrownLeft)
    );
    assert!(
        app.bench.session.settles().is_empty(),
        "painting starts no settling"
    );
    let latest = app.latest_s();
    app.paint_position(40.0, latest - 0.5);
    assert_eq!(app.bench.take.position, Position::CrownLeft, "to the end");
    assert_eq!(
        app.bench.session.stretches().last(),
        Some(&(40.0, Position::CrownLeft))
    );
    // Esc is the E-STOP alone (#3285): it puts neither tool down.
    let ctx = themed();
    let esc = |pressed| egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    };
    let esc_frame = |app: &mut TimegrapherApp| {
        let _ = crate::app::e_stop::esc_frame(
            app,
            &ctx,
            egui::RawInput {
                events: vec![esc(true), esc(false)],
                ..Default::default()
            },
            |a, ctx| a.panels(ctx),
        );
    };
    esc_frame(&mut app);
    assert_eq!(app.bench.take.brush, Some(Position::CrownLeft));
    app.bench.take.brush = None;
    app.bench.take.masking = true;
    esc_frame(&mut app);
    assert!(app.bench.take.masking, "Esc leaves Mask in hand");
    // Picking the Mask tool puts it down too.
    app.bench.take.brush = Some(Position::DialUp);
    app.bench.take.masking = true;
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            theme::pane_toolbar(ui, "Paper Strip", &[], |ui| app.strip_settings(ui))
        });
    });
    assert_eq!(app.bench.take.brush, None);
    assert!(app.bench.take.masking);
    // Not during a Positions Test.
    app.bench.take.masking = false;
    app.bench.take.brush = Some(Position::DialUp);
    app.bench.test.guided_measured = vec![(0.0, 10.0)];
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            theme::pane_toolbar(ui, "Paper Strip", &[], |ui| app.strip_settings(ui))
        });
    });
    assert_eq!(app.bench.take.brush, None);
}

/// Full-wind results loaded from a file stay while the test waits, the
/// minutes passing, with no watch as with a watch's own tests on offer.
#[test]
fn results_loaded_from_a_file_stay_while_the_test_waits() {
    let full = guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        format: guided::RESULTS_FORMAT.to_string(),
        began_utc: "2026-10-25T09:00:00.000Z".into(),
        began_unix: 1_792_918_800.0,
        watch: "Pepsi".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: vec![guided::KeptRow {
            position: "DU".into(),
            rate_s_per_day: Some(4.0),
            amplitude_deg: None,
            beat_error_ms: None,
            beat_error_source: None,
            ses: timegrapher_core::session::FigureSes::NONE,
            stand_notes: Vec::new(),
            masked: Vec::new(),
            correction: None,
            clock_corrected: None,
        }],
        stops: Vec::new(),
        sphere: None,
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.new_take(NewTake::Positions, false);
    let now = guided::unix_now();
    app.find_full_wind_at(now);
    // As Load Full Wind… leaves it.
    app.bench.test.guided_earlier = Some(full.clone());
    app.bench.test.guided_earlier_file = true;
    for later in [60.0, 120.0, 3600.0] {
        app.find_full_wind_at(now + later);
        assert_eq!(
            app.bench.test.guided_earlier.as_ref(),
            Some(&full),
            "{later} s on"
        );
    }
}

/// Cancel Test leaves nothing of the test set up: the full-wind
/// results loaded for it, with no watch, are gone from the Bench.
#[test]
fn a_cancelled_test_leaves_no_full_wind_results() {
    let full = guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        format: guided::RESULTS_FORMAT.to_string(),
        began_utc: "2026-10-25T09:00:00.000Z".into(),
        began_unix: 1_792_918_800.0,
        watch: "Daytona".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: Vec::new(),
        stops: Vec::new(),
        sphere: None,
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.new_take(NewTake::Positions, false);
    app.find_full_wind_at(guided::unix_now());
    app.bench.test.guided_earlier = Some(full.clone());
    app.bench.test.guided_earlier_file = true;
    app.leave_ready_test();
    assert_eq!(app.bench.test.test_ready, None);
    assert_eq!(app.bench.test.guided_earlier, None);
    assert!(!app.bench.test.guided_earlier_file);
    // Set up again, it starts with nothing loaded.
    app.new_take(NewTake::Positions, false);
    app.find_full_wind_at(guided::unix_now());
    assert_eq!(app.bench.test.guided_earlier, None);
}

/// Load Full Wind… reads the results the test just after
/// winding saved, and the next test runs set against them; a file
/// that isn't such results says so and loads nothing.
#[test]
fn full_wind_results_load_and_the_next_test_is_set_against_them() {
    let base = std::env::temp_dir().join(format!("tg-app-full-wind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let full = guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        format: guided::RESULTS_FORMAT.to_string(),
        began_utc: "2026-10-25T09:00:00.000Z".into(),
        began_unix: 1_792_918_800.0,
        watch: "Pepsi".into(),
        calibre: "ETA 2824-2".into(),
        bph: Some(28_800),
        lift_angle_deg: Some(52.0),
        settle_s: Some(10.0),
        measure_s: Some(60.0),
        positions: ["DU", "DD", "CD", "CL", "CU", "CR"]
            .into_iter()
            .map(|p| guided::KeptRow {
                position: p.into(),
                rate_s_per_day: Some(4.0),
                amplitude_deg: Some(290.0),
                beat_error_ms: Some(0.3),
                beat_error_source: Some(timegrapher_core::session::BeatErrorSource::Unlock),
                ses: timegrapher_core::session::FigureSes::NONE,
                stand_notes: Vec::new(),
                masked: Vec::new(),
                correction: None,
                clock_corrected: None,
            })
            .collect(),
        stops: Vec::new(),
        sphere: None,
    };
    let path = base.join(guided::RESULTS_FILE);
    std::fs::write(&path, full.to_json()).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let read = app.read_full_wind(&path);
    assert_eq!(read.as_ref(), Some(&full));
    // Not results: said, and nothing loaded.
    let bad = base.join("other.json");
    std::fs::write(&bad, "{}").unwrap();
    assert!(app.read_full_wind(&bad).is_none());
    assert!(app
        .message
        .as_ref()
        .is_some_and(|(m, error)| *error && m.contains("other.json")));
    // Loaded through Load Full Wind…'s dialog: a file that isn't
    // results loads nothing, then the results load, from a file.
    for (pick, loaded) in [(bad, false), (path, true)] {
        app.load_earlier();
        let held = std::sync::Mutex::new(app);
        assert!(crate::pick::answer(&held, |_, p| {
            assert_eq!(p, Pick::File);
            vec![pick]
        }));
        app = held.into_inner().unwrap();
        assert_eq!(app.bench.test.guided_earlier.is_some(), loaded);
        assert_eq!(app.bench.test.guided_earlier_file, loaded);
    }
    assert_eq!(app.bench.test.guided_earlier, read);
    // With no watch, no Compare With names it: the status bar does (#2911).
    let loaded = format!("Loaded {} as the Full Wind table", guided::RESULTS_FILE);
    let said = app.message.as_ref().map(|m| m.0.as_str());
    assert!(said.is_some_and(|m| m.starts_with(&loaded)), "{said:?}");
    // Loaded, the next test runs against them.
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &base);
    app.start_guided(app.bench.test.guided_earlier.clone());
    let test = app.bench.test.guided.as_ref().expect("the test runs");
    assert_eq!(test.full.as_ref().map(|f| &f.0), Some(&full));
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// A Positions Test's take, run here or opened later, takes no
/// Position Brush: the test set its positions. Another take opened
/// takes it again.
#[test]
fn a_positions_test_take_takes_no_brush() {
    let mut app = synthetic(60.0, 0.0);
    let ctx = themed();
    let draw = |app: &mut TimegrapherApp| {
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                theme::pane_toolbar(ui, "Paper Strip", &[], |ui| app.strip_settings(ui))
            });
        });
    };
    let dir = std::env::temp_dir().join(format!("tg-app-positions-brush-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.flac");
    // A plain take: the brush stays in the hand.
    app.load_reserve(&take);
    assert!(!app.bench.test.positions_take);
    app.bench.take.brush = Some(Position::DialUp);
    draw(&mut app);
    assert_eq!(app.bench.take.brush, Some(Position::DialUp));
    // A Positions Test's results beside it: put down, and greyed.
    std::fs::write(dir.join(guided::RESULTS_FILE), "{}").unwrap();
    app.load_reserve(&take);
    assert!(app.bench.test.positions_take);
    assert!(!app.in_test(), "the test itself is over");
    draw(&mut app);
    assert_eq!(app.bench.take.brush, None);
    assert!(
        app.bench.test.guided_saved.is_none(),
        "not a 24 hour half's"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A 24 hour half's take opens on its saved results, which go when
/// another take opens, as does a test of My List's; a full-wind test of
/// the six's results bring none back.
#[test]
fn an_opened_24_hour_half_brings_back_its_results() {
    let mut app = synthetic(60.0, 0.0);
    let dir = std::env::temp_dir().join(format!("tg-app-24h-reopen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let full = guided::FullWind {
        format: guided::RESULTS_FORMAT.into(),
        began_utc: String::new(),
        began_unix: 1_794_470_400.0,
        watch: "Pepsi".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: vec![guided::KeptRow {
            position: "DU".into(),
            rate_s_per_day: Some(4.0),
            amplitude_deg: None,
            beat_error_ms: None,
            beat_error_source: None,
            ses: timegrapher_core::session::FigureSes::NONE,
            stand_notes: Vec::new(),
            masked: Vec::new(),
            correction: None,
            clock_corrected: None,
        }],
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        stops: Vec::new(),
        sphere: None,
    };
    let half = guided::FullWind {
        wind_h: Some(24.0),
        against: Some(Box::new(full.clone())),
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        ..full.clone()
    };
    let take = dir.join("take.flac");
    std::fs::write(dir.join(guided::RESULTS_FILE), half.to_json()).unwrap();
    app.load_reserve(&take);
    assert!(app.bench.test.positions_take);
    assert_eq!(app.bench.test.guided_saved.as_ref(), Some(&half));
    std::fs::write(dir.join(guided::RESULTS_FILE), full.to_json()).unwrap();
    app.load_reserve(&take);
    assert!(app.bench.test.positions_take);
    assert_eq!(app.bench.test.guided_saved, None);
    // A test of My List's results come back, with its typed angles' row,
    // which This Take over the six has none for (#3062 step A1d2, Walter
    // 213 on #2348).
    let wrist = timegrapher_core::stop::Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    let mine = guided::FullWind {
        positions: vec![
            full.positions[0].clone(),
            guided::KeptRow {
                position: "Wrist Out (tilt 30°, rotation 90°)".into(),
                ..full.positions[0].clone()
            },
        ],
        stops: vec![Position::DialUp.core().into(), wrist.clone()],
        ..full.clone()
    };
    std::fs::write(dir.join(guided::RESULTS_FILE), mine.to_json()).unwrap();
    app.load_reserve(&take);
    assert_eq!(app.bench.test.guided_saved.as_ref(), Some(&mine));
    assert_eq!(app.positions_saved(), Some(&mine));
    let order = guided::kept_table(&mine).order;
    assert_eq!(order.len(), 2);
    assert_eq!(order[1].core(), wrist.key().unwrap());
    // Load Full Wind… takes no 24 hour half.
    let file = dir.join("half.json");
    std::fs::write(&file, half.to_json()).unwrap();
    assert!(app.read_full_wind(&file).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Position Brush is put down and greyed while a Power Reserve
/// Test runs, as for a Positions Test: the run keeps one position.
#[test]
fn the_brush_waits_for_a_power_reserve_run() {
    let mut app = synthetic(60.0, 0.0);
    let ctx = themed();
    let draw = |app: &mut TimegrapherApp| {
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                theme::pane_toolbar(ui, "Paper Strip", &[], |ui| app.strip_settings(ui))
            });
        });
    };
    app.bench.take.brush = Some(Position::DialUp);
    draw(&mut app);
    assert_eq!(app.bench.take.brush, Some(Position::DialUp));
    let mut t = reserve::Test::new(Position::DialUp, true, String::new(), 0.0);
    let beats: Vec<timegrapher_core::beats::Beat> = (0..100)
        .map(|i| timegrapher_core::beats::Beat {
            index: i,
            time: 1.0 + i as f64 * 0.125,
            quality: 1.0,
        })
        .collect();
    t.update(&beats, 0.125, 20.0);
    app.bench.test.reserve = Some(t);
    assert!(app.reserve_running());
    draw(&mut app);
    assert_eq!(app.bench.take.brush, None);
    app.bench.take.brush = Some(Position::CrownUp);
    draw(&mut app);
    assert_eq!(
        app.bench.take.brush, None,
        "it stays down while the run goes on"
    );
}

/// After a masked stretch the charts stay empty until a whole
/// averaging time has been heard again: no reading over the few beats
/// just past the mask, and no line drawn across it.
#[test]
fn readings_resume_a_whole_average_after_a_mask() {
    let mut app = synthetic(60.0, 0.0);
    app.mask(20.0, 30.0);
    // As the next frame reads them.
    app.refresh_trend();
    let after: Vec<_> = app
        .bench
        .results
        .trend
        .iter()
        .filter(|p| p.t > 20.0 && p.rate_s_per_day.is_some())
        .map(|p| p.t)
        .collect();
    assert!(!after.is_empty());
    assert!(
        after
            .iter()
            .all(|&t| t >= 30.0 + app.bench.take.average_s - 1e-9),
        "{after:?}"
    );
    let points: Vec<[f64; 2]> = app
        .bench
        .results
        .trend
        .iter()
        .filter_map(|p| Some([p.t, p.rate_s_per_day?]))
        .collect();
    let parts = segments(&points);
    assert_eq!(parts.len(), 2, "one line each side of the mask");
    // A reading that ends just as the mask begins holds none of it (#3970).
    assert!(parts[0].last().unwrap()[0] <= 20.0);
}

/// On a slow beat (12,000 bph) and a short average the beats' span falls up to a
/// beat short of the averaging time; that still counts as covered, so
/// clean readings aren't left off the chart.
#[test]
fn slow_beats_fill_a_short_average() {
    let cfg = SynthConfig {
        duration_s: 30.0,
        bph: 12000,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut live = LiveAnalyzer::new(audio.sample_rate, LiveConfig::default());
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    let points = live.trend(2.0);
    // The last point, at the newest sound, isn't settled yet.
    let end = live.duration_s() - 1.0;
    let late: Vec<_> = points.iter().filter(|p| p.t > 8.0 && p.t < end).collect();
    assert!(!late.is_empty());
    // None left off that the engine read.
    let left_off: Vec<f64> = late
        .iter()
        .filter(|p| {
            p.rate_s_per_day.is_none() && live.reading_at(p.t, 2.0).rate_s_per_day.is_some()
        })
        .map(|p| p.t)
        .collect();
    assert!(left_off.is_empty(), "{left_off:?} of {}", late.len());
}

#[test]
fn a_line_breaks_where_its_points_stop() {
    let pts = [[0.0, 1.0], [1.0, 1.0], [2.0, 1.0], [10.0, 1.0], [11.0, 1.0]];
    let parts = segments(&pts);
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[1], [[10.0, 1.0], [11.0, 1.0]]);
    assert_eq!(segments(&[]).len(), 0);
}

/// A take listened to for more than a day keeps its first hours: the
/// app keeps as many beats as a power reserve run does (a 26 h take at
/// 28,800 bph lost its first 1 h 40 min to the engine's day), and the
/// strip can be that long.
#[test]
fn a_long_take_keeps_its_first_hours() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let kept = app.live_config().max_beats;
    assert!(kept >= reserve::RUN_BEATS_KEPT);
    assert!(kept as f64 >= 80.0 * 3600.0 * 8.0, "{kept}");
    app.bench.panes_view.strip.set_span(26.0 * 3600.0);
    assert_eq!(app.bench.panes_view.strip.span_s, 26.0 * 3600.0);
    app.bench.panes_view.strip.set_span(1e9);
    assert_eq!(app.bench.panes_view.strip.span_s, power_reserve::LIMIT_S);
}

/// Masks that leave one or two readings: no line crosses one, on the
/// charts or over the strip, and the pointer in one reads no figure, while
/// at a reading left it reads that one (#4388).
#[test]
fn no_line_or_figure_crosses_a_mask_that_leaves_two_readings() {
    let mut app = synthetic(180.0, 12.0);
    app.set_average(30.0);
    let pal = &theme::DARK;
    for (masks, left) in [
        (vec![(28.5, 180.0)], 1),
        (vec![(28.5, 75.0), (105.0, 180.0)], 2),
    ] {
        app.set_masked(masks);
        app.refresh_trend();
        let trend = app.bench.results.trend.clone();
        for reading in steady::SERIES {
            let (lines, ..) = charts::chart_lines(reading, 30.0, pal);
            let drawn = app.chart_drawn(reading, &lines, Some((0.0, 180.0)), 900.0);
            for (l, runs) in lines.iter().zip(&drawn.runs) {
                // One of beat error's two lines has none.
                assert!(runs.iter().all(|r| r.len() == 1), "{}: {runs:?}", l.name);
                assert!([0, left].contains(&runs.len()), "{}: {runs:?}", l.name);
                let at = |x| value_at(&charts::around(&trend, x, l.of), x);
                assert_eq!(at(60.0), None, "{}", l.name);
                for r in runs {
                    assert_eq!(at(r[0][0]), Some(r[0][1]), "{}", l.name);
                }
            }
            assert!(drawn.runs.iter().any(|r| r.len() == left), "{reading:?}");
        }
        app.bench.panes_view.overlays = [true; 3];
        let (lines, thinned) = app.strip_lines((0.0, 180.0), 900.0, pal);
        assert!(!thinned && lines.len() >= 3);
        for l in lines.iter() {
            let runs = strip::lines::runs(&l.points, 0.0, 180.0);
            assert!(runs.is_empty(), "{}: {runs:?}", l.name);
        }
    }
}

/// A reading left alone by a mask is drawn as a dot, and the pointer on the
/// dot reads it on every chart, not only at its very time, which a mouse
/// hardly hits; in the rest of the mask it reads nothing (#4453).
#[test]
fn the_pointer_on_a_reading_left_alone_reads_it() {
    let mut app = synthetic(180.0, 12.0);
    app.set_average(30.0);
    app.bench.panes_view.chart_series = [true; 3];
    app.set_masked(vec![(28.5, 180.0)]);
    app.refresh_trend();
    let ctx = themed();
    let mut pass = |at: Option<egui::Pos2>| {
        let mut out = egui::FullOutput::default();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280.0, 700.0),
                )),
                events: vec![at.map_or(egui::Event::PointerGone, egui::Event::PointerMoved)],
                ..Default::default()
            };
            out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.charts_pane(ui));
            });
        }
        out
    };
    let figures = |out: &egui::FullOutput| {
        let text = painted_text(out);
        [" s/d", "°", " ms"].map(|unit| text.lines().filter(|l| l.ends_with(unit)).count())
    };
    let away = pass(None);
    // Larger ones are the key's marks.
    let dot = |c: &egui::epaint::ClippedShape| match &c.shape {
        egui::Shape::Circle(d) if (2.0..2.9).contains(&d.radius) => Some(d.center),
        _ => None,
    };
    let dots: Vec<_> = away.shapes.iter().filter_map(dot).collect();
    assert_eq!(dots.len(), 3, "a dot on each chart");
    let none = figures(&away);
    let mut read = |at| {
        let now = figures(&pass(Some(at)));
        [0, 1, 2].map(|k| now[k] - none[k] > 0)
    };
    for dot in dots {
        for off in [-2.0, -1.0, 0.0, 1.0, 2.0] {
            assert_eq!(read(dot + Vec2::new(off, 0.0)), [true; 3], "{off} from it");
        }
        for off in [-8.0, -5.0, 5.0, 8.0, 400.0] {
            assert_eq!(read(dot + Vec2::new(off, 0.0)), [false; 3], "{off} from it");
        }
    }
}

/// Of two dots the pointer is on, the nearer is read; a line's own readings
/// are no dots.
#[test]
fn the_nearer_of_two_dots_is_read() {
    let line = vec![[4.0, 1.0], [4.5, 1.0]];
    let runs = vec![vec![[1.0, 1.0]], vec![[2.0, 1.0]], line];
    assert_eq!(charts::dot_at(&runs, 1.4, 1.0), Some(1.0));
    assert_eq!(charts::dot_at(&runs, 1.6, 1.0), Some(2.0));
    assert_eq!(charts::dot_at(&runs, 3.8, 1.0), None);
}

/// A long take's charts worked out again keep a reading every 20 s or
/// so, and those read live since come every half second: the line runs
/// on through both, and the value under the pointer is found in both,
/// where the line used to break at every one of the sparse readings.
#[test]
fn a_line_runs_on_where_its_spacing_changes() {
    let mut pts: Vec<[f64; 2]> = (0..4000).map(|i| [i as f64 * 20.0, 1.0]).collect();
    let t0 = pts.last().unwrap()[0];
    pts.extend((1..20_000).map(|i| [t0 + i as f64 * 0.5, 2.0]));
    assert_eq!(segments(&pts).len(), 1);
    assert_eq!(value_at(&pts, 1009.0), Some(1.0));
    assert_eq!(value_at(&pts, t0 + 100.2), Some(2.0));
    // A stretch with nothing read is still a gap, in either.
    let holed: Vec<[f64; 2]> = pts
        .iter()
        .copied()
        .filter(|p| !(1000.0..1100.0).contains(&p[0]))
        .collect();
    assert_eq!(segments(&holed).len(), 2);
    assert_eq!(value_at(&holed, 1050.0), None);
}

/// Masked stretches are saved in the take's own seconds, which leave
/// out pauses, and come back from its session file on the strip.
#[test]
fn masked_stretches_are_saved_with_the_take() {
    let base = std::env::temp_dir().join(format!("tg-app-masked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.session.listen();
    let info = app.info("test", 100, 16);
    app.bench.session.recorder = Some(Recorder::start(&base, info).unwrap());
    let write = |app: &mut TimegrapherApp, s: usize, at: u64| {
        app.bench
            .session
            .recorder
            .as_mut()
            .unwrap()
            .write(&timegrapher_core::capture::Block {
                samples: vec![0.0; s * 100],
                at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(at),
            })
            .unwrap();
    };
    write(&mut app, 60, 60);
    app.bench.session.pause(60.0).unwrap().unwrap();
    app.bench.session.resume("test").unwrap();
    app.bench.session.resumed_at(120.0);
    write(&mut app, 10, 130);
    let before = app.save_metadata();
    app.set_masked(vec![(125.0, 128.0), (10.0, 20.0)]);
    assert_ne!(app.save_metadata(), before, "masking is an edit to save");
    let m = app.take_manifest();
    // Every entry lists every mask, so none is lost outside a stretch.
    assert!(!m.recordings.is_empty());
    for r in &m.recordings {
        assert_eq!(r.masked, [[10.0, 20.0], [65.0, 68.0]]);
    }
    let text = toml::to_string_pretty(&m).unwrap();
    let again: Manifest = toml::from_str(&text).unwrap();
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.apply_manifest(&again, &again.recordings, None);
    assert_eq!(opened.bench.take.masked, [(10.0, 20.0), (65.0, 68.0)]);
    // Nothing masked: no masked line in the file.
    app.set_masked(Vec::new());
    assert!(!toml::to_string_pretty(&app.take_manifest())
        .unwrap()
        .contains("masked"));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of `hours` beating at 28,800 bph, with a 2 s amplitude window
/// every 2 s, as a take kept as its analysis opens.
pub(super) fn long_log(hours: f64) -> BeatLog {
    let duration_s = hours * 3600.0;
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..(duration_s * 8.0) as i64)
            .map(|index| timegrapher_core::beats::Beat {
                index,
                time: index as f64 / 8.0 * (1.0 - 5e-5) + 3e-4 * (index % 2) as f64,
                quality: 1.0,
            })
            .collect(),
        amplitude_windows: (0..(duration_s / 2.0) as usize)
            .map(|k| timegrapher_core::amplitude::AmplitudeWindow {
                start_s: k as f64 * 2.0,
                end_s: k as f64 * 2.0 + 2.0,
                even_deg: Some(280.0 - k as f64 * 0.01),
                odd_deg: Some(278.0 - k as f64 * 0.01),
                beat_error_ms: Some(0.3),
                beat_error_unlock_ms: Some(0.3),
                even_unlock_ms: None,
                odd_unlock_ms: None,
                even_drop_ms: None,
                odd_drop_ms: None,
                extra: None,
                sound_1: [f32::NAN; 2],
            })
            .collect(),
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    }
}

/// A mask on a take on show is read again off the window's thread: the
/// frame after it reads none of the charts, the whole take or the
/// Positions table there, the charts keep their run until the new one
/// comes, and what comes is what reading them here gives (#978).
#[test]
fn a_mask_on_a_take_on_show_is_read_in_the_background() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let stretches = vec![(0.0, Position::DialUp)];
    app.show_log(long_log(0.5), "long".into(), stretches, vec![]);
    let ctx = themed();
    let shown = |app: &mut TimegrapherApp| {
        app.refresh_trend_shown(&ctx);
        (app.whole_take_shown(&ctx), app.free_table_shown(&ctx))
    };
    let settled = |app: &mut TimegrapherApp| {
        let start = Instant::now();
        loop {
            if let (Some(w), Some(t)) = shown(app) {
                if app.bench.results.bg.trend.is_none() {
                    return (w, t);
                }
            }
            assert!(start.elapsed() < Duration::from_secs(300), "never read");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let (w, _) = settled(&mut app);
    let before = app.bench.results.trend.clone();
    app.mask(600.0, 700.0);
    // Polling for sound reads none of them either.
    app.poll();
    assert_eq!(
        app.bench.results.trend, before,
        "polling leaves the charts to the background"
    );
    // The frame after the mask: the charts and the table are under way,
    // and the whole take waits for the charts, which say where its watch
    // was last heard; none is read here.
    let (whole, table) = shown(&mut app);
    assert!(whole.is_none() && table.is_none());
    assert!(app.bench.results.bg.trend.is_some());
    assert!(app.bench.results.whole_job.borrow().is_none());
    assert!(app.free_table_reading());
    assert_eq!(
        app.bench.results.trend, before,
        "the charts keep their run meanwhile"
    );
    let (w2, t2) = settled(&mut app);
    assert_ne!(format!("{:?}", w.m), format!("{:?}", w2.m));
    // What came is what reading them here and now gives.
    let trend = app.bench.results.trend.clone();
    assert_ne!(trend, before);
    app.bench.results.trend_key.rev = Revision::default();
    app.refresh_trend();
    assert_eq!(app.bench.results.trend, trend);
    *app.bench.results.whole_take.borrow_mut() = None;
    *app.bench.results.free_table.borrow_mut() = None;
    let now = app.whole_take().unwrap();
    assert_eq!(format!("{:?}", now.m), format!("{:?}", w2.m));
    assert_eq!(now.span, w2.span);
    assert_eq!(app.free_table(&ctx), Some(t2));
}

/// A take opened with masks in its session file keeps the beats under
/// them: the window cuts a mask, so clearing it brings them back without
/// reading the take again (core's `TakeContext::open` with the masks kept
/// as data, #294 step 5).
#[test]
fn a_masked_stretch_keeps_its_beats_when_opened() {
    let base = std::env::temp_dir().join(format!("tg-app-mask-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(
        base.join(MANIFEST),
        "lift = 52.0\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"CU\"\n\
         masked = [[5.0, 10.0]]\n",
    )
    .unwrap();
    let mut app = opened_recording(&base, "take.wav", 20.0);
    assert_eq!(app.bench.take.masked, [(5.0, 10.0)]);
    let under = |app: &TimegrapherApp| {
        let live = app.bench.recording.live.as_ref().unwrap();
        live.beats()
            .iter()
            .filter(|b| (5.0..10.0).contains(&b.time))
            .count()
    };
    // 28,800 beats an hour: 40 in the 5 s masked.
    assert!(under(&app) > 30, "{}", under(&app));
    app.set_masked(Vec::new());
    assert!(under(&app) > 30, "{}", under(&app));
    let _ = std::fs::remove_dir_all(&base);
}

/// An opened take's settling is left out of the engine's readings as a
/// mask is, beside the masks by hand and never among them, the same
/// settling the strip shades (#1233).
#[test]
fn a_settling_is_left_out_of_an_opened_takes_readings() {
    let base = std::env::temp_dir().join(format!("tg-app-settle-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(
        base.join(MANIFEST),
        "lift = 52.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nstart_s = 0\nend_s = 10\nsettle_s = 0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 10\nsettle_s = 4\n",
    )
    .unwrap();
    let mut app = opened_recording(&base, "take.wav", 20.0);
    assert_eq!(app.bench.session.settles(), [(10.0, 14.0)]);
    assert!(app
        .strip_settles()
        .iter()
        .any(|s| (s.0, s.1) == (10.0, 14.0)));
    let engine =
        |app: &TimegrapherApp| app.bench.recording.live.as_ref().unwrap().masked().to_vec();
    assert!(
        app.bench.take.masked.is_empty(),
        "a settling is no mask by hand"
    );
    assert_eq!(engine(&app), [(10.0, 14.0)]);
    app.set_masked(vec![(2.0, 3.0)]);
    assert_eq!(app.bench.take.masked, [(2.0, 3.0)]);
    assert_eq!(engine(&app), [(2.0, 3.0), (10.0, 14.0)]);
    // Only the mask by hand is called masked, never the settling (#2182).
    let masked = |app: &TimegrapherApp, end_s: f64, over_s: f64| {
        let live = app.bench.recording.live.as_ref().unwrap();
        let found = live.reading_at(end_s, over_s).caveats;
        found.into_iter().find_map(|c| match c {
            timegrapher_core::measure::Caveat::Masked { seconds } => Some(seconds),
            _ => None,
        })
    };
    assert_eq!(masked(&app, 20.0, 20.0), Some(1.0));
    assert_eq!(masked(&app, 20.0, 10.0), None);
    app.refresh_trend();
    assert!(
        app.bench
            .results
            .trend
            .iter()
            .all(|p| !(10.0..14.0).contains(&p.t) || p.rate_s_per_day.is_none()),
        "nothing read in the settling"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Painted over where two entries that say different things meet, a
/// stretch is cut there at once, as Save writes it, so what shows before
/// Save shows when the take is opened again (Walter 297 on #3526).
/// Entries that say the same are one stretch, before and after.
#[test]
fn paint_over_two_entries_shows_as_it_is_saved() {
    use Position::{CrownUp, DialDown, DialUp};
    let base = std::env::temp_dir().join(format!("tg-app-paint-joins-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for (second, apart) in [("24.0", true), ("0.0", false)] {
        let dir = base.join(second);
        std::fs::create_dir_all(&dir).unwrap();
        let entry = |rest: &str| format!("[[recording]]\nfile = \"take.wav\"\n{rest}\n");
        let toml = entry("position = \"DU\"\nend_s = 40.0\nsettle_s = 0.0\nwind_h = 0.0")
            + &entry(&format!(
                "position = \"DD\"\nstart_s = 40.0\nsettle_s = 0.0\nwind_h = {second}"
            ));
        std::fs::write(dir.join(MANIFEST), toml).unwrap();
        let mut app = opened_recording(&dir, "take.wav", 80.0);
        app.bench.take.brush = Some(CrownUp);
        app.paint_position(30.0, 50.0);
        let shown = app.bench.session.stretches();
        let mut want = vec![(0.0, DialUp), (30.0, CrownUp), (50.0, DialDown)];
        if apart {
            want.insert(2, (40.0, CrownUp));
        }
        assert_eq!(shown, want);
        let breaks = app.bench.recording.live.as_ref().unwrap().breaks().to_vec();
        assert_eq!(breaks.contains(&40.0), apart, "{breaks:?}");
        app.save_marks();
        assert!(!app.marks_unsaved(), "{:?}", app.message);
        let again = reopened(&dir.join("take.wav"));
        assert_eq!(again.bench.session.stretches(), shown);
        // Dragged across the join and taken off again, as if never painted.
        app.move_position_change(30.0, 45.0);
        app.move_position_change(45.0, 35.0);
        want[1].0 = 35.0;
        assert_eq!(app.bench.session.stretches(), want);
        app.remove_painting(45.0);
        assert_eq!(
            app.bench.session.stretches(),
            [(0.0, DialUp), (40.0, DialDown)]
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A 15 s take with 3 s masked, or 3 s silent, `left` s before its end,
/// at `average`, stopped and opened: what its cards say in their figures'
/// place, the same on both, with no figure beside it; none where they
/// show figures.
fn cards_near_the_end(
    dir: &Path,
    (bph, silent, left): (u32, bool, f64),
    averages: &[f64],
) -> Vec<Option<String>> {
    use super::whole_tests::{opened_take, stopped_listened};
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let cfg = SynthConfig {
        bph,
        duration_s: 15.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 270.0, |_| 5.0);
    let (from, to) = (12.0 - left, 15.0 - left);
    if silent {
        audio.samples[(from * 48e3) as usize..(to * 48e3) as usize].fill(0.0);
    }
    let mut stopped = stopped_listened(dir, &audio, |_| {});
    let mut opened = opened_take(&dir.join("live"));
    if !silent {
        stopped.mask(from, to);
        stopped.poll_stop_read();
        opened.mask(from, to);
    }
    let says = |app: &mut TimegrapherApp, average: f64| {
        app.bench.take.average_s = average;
        assert!(app.whole_take().is_some());
        let r = app.card_reading().expect("a reading");
        let words = app.cards_unheard().map(|w| w.0);
        let figures = [r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms];
        let at = format!("{bph} silent {silent}, {left} s left, over {average} s");
        assert_eq!(words.is_none(), figures[0].is_some(), "{at}: {r:?}");
        assert!(words.is_none() || figures == [None; 3], "{at}: {r:?}");
        words
    };
    let mut each = Vec::new();
    for &average in averages {
        let words = says(&mut stopped, average);
        let same = says(&mut opened, average);
        assert_eq!(same, words, "{bph} {silent} {left} {average}");
        each.push(words);
    }
    let _ = std::fs::remove_dir_all(dir);
    each
}

/// Beats with no run of 10 s between a mask or a break and the take's end
/// say so on every card, with no figure beside it, never "No Beats
/// Heard"; where a run is fitted, the figures stand (Norm 262 and Hugh
/// 215 on #3698). A silence keeps "No Regular Beat" where it said it.
#[test]
fn beats_with_no_run_to_fit_say_so_with_no_figure_beside_them() {
    use timegrapher_core::measure::Wait;
    let base = std::env::temp_dir().join(format!("tg-no-run-{}", std::process::id()));
    let few = Some(Wait::NoRun.title());
    let irregular = Some("No Regular Beat".to_string());
    for bph in [21_600, 28_800] {
        let cards = |silent, left| cards_near_the_end(&base, (bph, silent, left), &[10.0, 30.0]);
        assert_eq!(cards(false, 0.5), [few.clone(), None]);
        for left in [2.0, 3.5] {
            assert_eq!(cards(false, left), [few.clone(), few.clone()], "{left}");
            assert_eq!(cards(true, left), [irregular.clone(), few.clone()]);
        }
        for left in [5.0, 9.0] {
            assert_eq!(cards(false, left), [None, few.clone()], "{left}");
        }
        assert_eq!(cards(true, 9.0), [None, few.clone()]);
        assert_eq!(cards(false, 11.0), [None, None]);
    }
}

/// A mask with only silence after it to the take's end is no run cut
/// short: the cards never say so there (Norm 262 on #3698).
#[test]
fn silence_after_a_mask_is_not_too_few_beats_in_a_row() {
    let base = std::env::temp_dir().join(format!("tg-mask-silence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 21_600,
        duration_s: 40.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 270.0, |_| 5.0);
    audio.samples[25 * 48_000..].fill(0.0);
    let mut app = super::whole_tests::stopped_listened(&base, &audio, |_| {});
    app.mask(20.0, 25.0);
    app.poll_stop_read();
    for average in [10.0, 30.0] {
        app.bench.take.average_s = average;
        assert!(app.whole_take().is_some());
        let words = app.cards_unheard().map(|w| w.0);
        assert_eq!(words.as_deref(), Some("No Beats Heard"), "{average}");
        assert_eq!(app.card_reading().and_then(|r| r.amplitude_deg), None);
    }
    let _ = std::fs::remove_dir_all(base);
}

/// The same with only 3 s of silence after the mask: under 10 s of it is
/// silence too, not a mask that leaves too few beats (#4420).
#[test]
fn a_few_seconds_of_silence_after_a_mask_are_no_beats_heard() {
    let base = std::env::temp_dir().join(format!("tg-mask-3s-silence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 21_600,
        duration_s: 28.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 270.0, |_| 5.0);
    audio.samples[25 * 48_000..].fill(0.0);
    let mut app = super::whole_tests::stopped_listened(&base, &audio, |_| {});
    app.mask(20.0, 25.0);
    app.poll_stop_read();
    app.bench.take.average_s = 10.0;
    assert!(app.whole_take().is_some());
    let words = app.cards_unheard().map(|w| w.0);
    assert_eq!(words.as_deref(), Some("No Beats Heard"));
    let _ = std::fs::remove_dir_all(base);
}

/// A take of `seconds` in Unsorted Takes of a new Watches folder, opened
/// by this copy of the app: the scratch folder, the Watches folder and the
/// take's.
fn take_in_watches(label: &str, seconds: f64) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("tg-app-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    let take = (root.join(library::UNSORTED))
        .join(library::TAKES)
        .join("run");
    std::fs::create_dir_all(&take).unwrap();
    let cfg = SynthConfig {
        duration_s: seconds,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("take.wav"), &audio).unwrap();
    let file = "lift = 52.0\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n\
                masked = [[2.0, 4.0]]\n";
    std::fs::write(take.join(MANIFEST), file).unwrap();
    (base, root, take)
}

fn opened_in(root: &Path, take: &Path) -> TimegrapherApp {
    let mut app = reopened(take);
    app.use_library(Some(root.to_owned()));
    app
}

/// A lift angle, beat rate or calibre picked on one take of a session is
/// written to its other takes too, so a tab open on one of those reads with
/// it, as it does opened again, a mask not saved there kept (#4499). A take
/// of no such session stays as it was.
#[test]
fn a_pick_on_one_take_of_a_session_shows_on_its_other_tabs() {
    let (base, root, take) = take_in_watches("session-pick", 42.0);
    let [du, dd] = ["DU", "DD"].map(|p| take.join(p));
    let alone = take.with_file_name("alone");
    let entry = |file: &str, p: &str| {
        format!("[[recording]]\nfile = \"{file}\"\nposition = \"{p}\"\nsettle_s = 0.0\n")
    };
    let head = "lift = 52.0\nbph = 28800\n";
    for (dir, p) in [(&du, "DU"), (&dd, "DD"), (&alone, "DU")] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::copy(take.join("take.wav"), dir.join("take.wav")).unwrap();
        std::fs::write(dir.join(MANIFEST), format!("{head}{}", entry(".", p))).unwrap();
        let about = r#"{"lift_deg":52.0,"bph":28800}"#;
        std::fs::write(dir.join("session.json"), about).unwrap();
    }
    std::fs::remove_file(take.join("take.wav")).unwrap();
    let both = entry("DU", "DU") + &entry("DD", "DD");
    std::fs::write(take.join(MANIFEST), format!("{head}{both}")).unwrap();

    let mut app = opened_in(&root, &du);
    app.mask(30.0, 34.0);
    for t in [&alone, &dd] {
        app.open_take_tab(t.clone());
        read_whole(&mut app);
    }
    let settle = |app: &mut TimegrapherApp| {
        app.keep_escapement();
        read_whole(app);
    };
    let shown = |app: &TimegrapherApp| {
        let read = app.bench.recording.live.as_ref().unwrap().config();
        let read = &read.analysis;
        (
            (app.bench.take.calibre.clone(), app.lift_known()),
            (read.bph, read.amplitude.lift_deg, read.amplitude.escapement),
            // Worked out again from the old lift's, its last bit can differ.
            app.card_reading()
                .and_then(|r| r.amplitude_deg)
                .map(|a| (a * 1e6).round()),
        )
    };
    type Pick = (&'static str, fn(&mut TimegrapherApp));
    let picks: [Pick; 5] = [
        ("lift", |a| a.pick_lift(44.0)),
        ("beat rate", |a| a.pick_bph(Some(21_600))),
        ("Auto", |a| a.pick_bph(None)),
        ("co-axial", |a| a.pick_calibre("Omega 3861".into())),
        ("a known 52", |a| {
            let mut all = timegrapher_core::calibres::all().iter();
            let c = all.find(|c| a.cal.lift(&c.calibre) == Some(DEFAULT_LIFT_DEG));
            a.pick_calibre(c.unwrap().calibre.clone());
        }),
    ];
    let first = shown(&reopened(&alone));
    let mut before = first.clone();
    for (what, pick) in picks {
        app.tab_pressed(tabs::TabPress::Bench(2));
        assert_eq!(app.take_on_show(), Some(dd.clone()));
        pick(&mut app);
        settle(&mut app);
        app.tab_pressed(tabs::TabPress::Bench(0));
        settle(&mut app);
        assert_eq!(app.take_on_show(), Some(du.clone()));
        assert!(app.marks_unsaved(), "{what}: its mask kept");
        let now = shown(&app);
        assert_ne!(now, before, "{what}");
        let mut fresh = reopened(&du);
        settle(&mut fresh);
        fresh.mask(30.0, 34.0);
        assert_eq!(now, shown(&fresh), "{what}");
        before = now;
    }
    app.tab_pressed(tabs::TabPress::Bench(1));
    assert_eq!(app.take_on_show(), Some(alone));
    assert_eq!(shown(&app), first, "of no session");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A session of three takes of 30 s in Unsorted Takes, as `timegrapher
/// record` makes them, at 28,800 bph and 52°: the scratch folder, the
/// Watches folder and the takes'.
fn session_in_watches(label: &str) -> (PathBuf, PathBuf, [PathBuf; 3]) {
    let names = ["DU", "LU", "DD"];
    let (base, root, take) = take_in_watches(label, 30.0);
    let mut session = "lift = 52.0\nbph = 28800\n".to_string();
    for p in names {
        let dir = take.join(p);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(take.join("take.wav"), dir.join("take.wav")).unwrap();
        let own = format!("[[recording]]\nfile = \".\"\nposition = \"{p}\"\n");
        std::fs::write(
            dir.join(MANIFEST),
            format!("lift = 52.0\nbph = 28800\n{own}"),
        )
        .unwrap();
        std::fs::write(dir.join("session.json"), r#"{"bph":28800}"#).unwrap();
        session += &own.replace("\".\"", &format!("\"{p}\""));
    }
    std::fs::remove_file(take.join("take.wav")).unwrap();
    std::fs::write(take.join(MANIFEST), session).unwrap();
    (base, root, names.map(|p| take.join(p)))
}

/// The sound of `take` moved out of its folder, to where it says.
fn sound_away(take: &Path) -> PathBuf {
    let to = take.with_extension("wav-away");
    std::fs::rename(take.join("take.wav"), &to).unwrap();
    to
}

/// The status bar says that `tabs` are still at the old `what`.
#[track_caller]
fn says_still_old(app: &TimegrapherApp, tabs: &str, what: &str) {
    let (said, error) = app.message_here().expect("said");
    let words = format!(
        "{tabs}: still at the old {what}, as the sound can't be read. Open again once the \
         sound is back.\n"
    );
    assert!(error && said.starts_with(&words), "{said}");
}

/// The next frame, and what it reads.
fn next_frame(app: &mut TimegrapherApp) {
    app.keep_escapement();
    read_whole(app);
}

/// A pick that needs the sound read again, on one take of a session while
/// the sound of others is away: the status bar names their tabs, which stay
/// whole at the old one, and doesn't ask for the pick again. Opened again
/// with the sound back, they show the new one (#4565).
#[test]
fn a_pick_another_tabs_missing_sound_keeps_from_it_is_said_of_that_tab() {
    let (base, root, [du, lu, dd]) = session_in_watches("session-unread");
    let mut app = opened_in(&root, &du);
    for t in [&lu, &dd] {
        app.open_take_tab(t.clone());
        read_whole(&mut app);
    }
    let old = |app: &TimegrapherApp| {
        let t = &app.bench.take;
        assert_eq!((t.bph, t.calibre.as_str()), (Some(28_800), ""));
        assert_eq!(t.lift_deg, 52.0);
        assert!(app
            .card_reading()
            .is_some_and(|r| r.rate_s_per_day.is_some()));
    };

    // One tab's sound away: the tab after it follows, and the words stay.
    let du_away = sound_away(&du);
    app.pick_bph(Some(21_600));
    says_still_old(&app, "Station 1", "beat rate");
    next_frame(&mut app);
    says_still_old(&app, "Station 1", "beat rate");
    app.tab_pressed(tabs::TabPress::Bench(1));
    assert_eq!(app.bench.take.bph, Some(21_600), "its sound is there");
    read_whole(&mut app);
    app.tab_pressed(tabs::TabPress::Bench(0));
    says_still_old(&app, "Station 1", "beat rate");
    old(&app);
    std::fs::rename(&du_away, du.join("take.wav")).unwrap();
    assert_eq!(reopened(&du).bench.take.bph, Some(21_600));
    let du_away = sound_away(&du);
    // Back at the old rate, all three agree.
    app.tab_pressed(tabs::TabPress::Bench(2));
    app.pick_bph(Some(28_800));
    assert!(!app
        .message
        .clone()
        .is_some_and(|m| m.0.contains("still at")));
    next_frame(&mut app);

    // A co-axial's escapement needs the sound too, at the same beat rate.
    app.tab_pressed(tabs::TabPress::Bench(1));
    read_whole(&mut app);
    app.tab_pressed(tabs::TabPress::Bench(2));
    let lu_away = sound_away(&lu);
    let coaxial = "Omega 2500B";
    app.pick_calibre(coaxial.into());
    says_still_old(&app, "Station 1, LU", "calibre");
    next_frame(&mut app);
    says_still_old(&app, "Station 1, LU", "calibre");
    for tab in [0, 1] {
        app.tab_pressed(tabs::TabPress::Bench(tab));
        app.message = None;
        next_frame(&mut app);
        assert_eq!(app.message, None, "nothing tried on each frame");
        old(&app);
    }
    // Opened again with the sound back, from any tab, each is read again.
    type Open = fn(&mut TimegrapherApp, PathBuf);
    let opens: [(_, _, _, Open); 2] = [
        (&du, du_away, 0, |a, t| {
            a.take_action(Some(watches::TakeAction::Open(t)))
        }),
        (&lu, lu_away, 2, |a, t| a.open_take_tab(t)),
    ];
    for (t, from, tab, open) in opens {
        std::fs::rename(from, t.join("take.wav")).unwrap();
        app.tab_pressed(tabs::TabPress::Bench(tab));
        open(&mut app, t.clone());
        read_whole(&mut app);
        assert_eq!(app.take_on_show().as_ref(), Some(t));
        assert_eq!(app.bench.take.calibre, coaxial);
        assert!(!app.bench.take.pick_unread);
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The escapement a take's own session file gives counts in what a calibre
/// changes, and the words go once a later pick gets through to that tab,
/// though the tab in use isn't read again for it (Vernon 412 on #4607).
#[test]
fn a_tab_named_as_left_behind_is_not_once_a_later_pick_gets_through() {
    let (base, root, [du, lu, _]) = session_in_watches("session-own-escapement");
    let file = du.join(MANIFEST);
    let own = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("escapement = \"co-axial\"\n{own}")).unwrap();
    let mut app = opened_in(&root, &du);
    app.open_take_tab(lu);
    read_whole(&mut app);
    let away = sound_away(&du);
    app.pick_calibre("ETA 2824-2".into());
    says_still_old(&app, "Station 1", "calibre");
    next_frame(&mut app);
    app.pick_calibre("Omega 2500B".into());
    next_frame(&mut app);
    app.pick_calibre("ETA 2824-2".into());
    next_frame(&mut app);
    says_still_old(&app, "Station 1", "calibre");
    std::fs::rename(away, du.join("take.wav")).unwrap();
    app.pick_calibre("ETA 2892-A2".into());
    assert_eq!(app.message, None);
    // The mark is that take's, not a new one's on its tab.
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert!(app.bench.take.pick_unread);
    app.new_session();
    assert!(!app.bench.take.pick_unread);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of the session whose folder is away, or has lost its session
/// file, can't get a pick made on another: the status bar names it, also
/// once the take in use is read again, and beside a tab left at the old one.
/// Once a pick of that kind reaches every take, it is no longer said (#4606).
#[test]
fn a_pick_a_take_of_the_session_cannot_get_is_said_naming_it() {
    let (base, root, [du, lu, dd]) = session_in_watches("session-folder-away");
    let mut app = opened_in(&root, &du);
    app.open_take_tab(lu.clone());
    read_whole(&mut app);
    let said = |app: &TimegrapherApp, words: &str| {
        let (said, error) = app.message_here().expect("said");
        assert!(error && said.starts_with(words), "{said}");
    };
    let away = base.join("DU away");
    std::fs::rename(&du, &away).unwrap();

    app.pick_bph(Some(21_600));
    let words = "Couldn't save the beat rate to \"DU\", in the same session: its session.toml \
                 can't be found, so it will open again without the pick.";
    said(&app, words);
    next_frame(&mut app);
    said(&app, words);
    assert_eq!(reopened(&dd).bench.take.bph, Some(21_600));
    std::fs::rename(&away, &du).unwrap();
    assert_eq!(reopened(&du).bench.take.bph, Some(28_800), "as said");

    // Another kind of pick getting through doesn't unsay it; the same does.
    app.pick_lift(44.0);
    said(&app, words);
    app.pick_bph(Some(28_800));
    next_frame(&mut app);
    let file = dd.join(MANIFEST);
    let own = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    app.pick_lift(45.0);
    said(&app, "Couldn't save the lift angle to \"DD\", in the same");
    std::fs::write(&file, own).unwrap();
    app.pick_lift(46.0);
    assert_eq!(app.message, None);

    // With a tab whose sound is away: both are said, and stay.
    app.open_take_tab(dd.clone());
    read_whole(&mut app);
    app.tab_pressed(tabs::TabPress::Bench(1));
    sound_away(&dd);
    std::fs::rename(&du, &away).unwrap();
    app.pick_calibre("Omega 2500B".into());
    next_frame(&mut app);
    said(
        &app,
        "Couldn't save the calibre to \"DU\", in the same session",
    );
    let both = app.message_here().unwrap().0;
    assert!(both.contains("the pick. DD: still at the old calibre, as"));
    std::fs::rename(&dd, base.join("DD away")).unwrap();
    app.pick_calibre("ETA 2824-2".into());
    let two = "Couldn't save the calibre to \"DU\", \"DD\", in the same session: their \
               session.toml can't be found, so they will open again without the pick.";
    said(&app, two);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

fn masks_on_disk(take: &Path) -> Vec<[f64; 2]> {
    let (_, entries) = read_manifest(take).unwrap().unwrap();
    entries[0].masked.clone()
}

/// `app` once it has found the Watches folder let go of twice running.
fn taken_over(app: &mut TimegrapherApp) {
    let ctx = egui::Context::default();
    for _ in 0..2 {
        app.take_over_asked = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.take_over_library(ctx));
    }
    assert!(matches!(&app.library, Ok(Some(l)) if l.read_only.is_none()));
}

/// Read until the take being opened is on show.
fn read_whole(app: &mut TimegrapherApp) {
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
}

/// Masks can't be saved on a take while Keep Analysis Only reads its
/// sound, on any tab: the status bar says why, they stay unsaved, and
/// they are saved into the kept take once it is done (#3998).
#[test]
fn masks_wait_while_only_the_analysis_is_kept() {
    let (base, root, take) = take_in_watches("mask-in-keep", 30.0);
    let mut app = opened_in(&root, &take);
    app.answer_take_ask(watches::Ask::Keep {
        take: take.clone(),
        bytes: 0,
        sound: 0,
    });
    assert!(app.bench.keeping.take_keep.is_some(), "{:?}", app.message);
    let before = std::fs::read(take.join(MANIFEST)).unwrap();
    app.mask(10.0, 12.0);
    app.save_marks();
    let (said, error) = app.message.clone().unwrap();
    assert!(error && said.contains("sound is being removed"), "{said}");
    assert!(app.marks_unsaved());
    assert_eq!(std::fs::read(take.join(MANIFEST)).unwrap(), before);
    let t = Instant::now();
    while app.bench.keeping.take_keep.is_some() && t.elapsed().as_secs() < 120 {
        app.poll_take_keep();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!take.join("take.wav").exists(), "{:?}", app.message);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    assert_eq!(masks_on_disk(&take), [[2.0, 4.0], [10.0, 12.0]]);
    let _ = std::fs::remove_dir_all(&base);
}

/// The same while a take from outside is copied into a watch: a mask is
/// refused, then saved into the watch's copy, the original as it was
/// (#4022).
#[test]
fn masks_wait_while_their_take_is_copied_into_a_watch() {
    let (base, root, take) = take_in_watches("mask-in-copy", 30.0);
    let from = base.join("outside");
    timegrapher_core::recorder::rename_settled(&take, &from).unwrap();
    let mut lib = library::Library::open(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let id = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = opened_in(&root, &from);
    app.start_take_add(from.clone(), id, true);
    assert!(app.bench.keeping.take_add.is_some(), "{:?}", app.message);
    let before = std::fs::read(from.join(MANIFEST)).unwrap();
    app.mask(10.0, 12.0);
    app.save_marks();
    let (said, error) = app.message.clone().unwrap();
    assert!(error && said.contains("copied into a watch"), "{said}");
    assert!(app.marks_unsaved());
    let t = Instant::now();
    while app.bench.keeping.take_add.is_some() && t.elapsed().as_secs() < 120 {
        app.poll_take_add();
        std::thread::sleep(Duration::from_millis(10));
    }
    let copy = PathBuf::from(&app.bench.keeping.opened_path);
    assert!(copy.starts_with(&root), "{copy:?}, {:?}", app.message);
    assert!(app.marks_unsaved(), "not counted as saved");
    app.save_marks();
    assert_eq!(masks_on_disk(&copy), [[2.0, 4.0], [10.0, 12.0]]);
    assert_eq!(std::fs::read(from.join(MANIFEST)).unwrap(), before);
    let _ = std::fs::remove_dir_all(&base);
}

/// Two copies of the app have a take open, and the one that could save
/// ends. The other, with nothing changed on it, shows what was saved,
/// masks and positions, on a tab not on show too (#3999).
#[test]
fn a_copy_that_takes_over_shows_what_the_other_saved() {
    let (base, root, take) = take_in_watches("marks-shown", 30.0);
    let mut a = opened_in(&root, &take);
    let mut b = opened_in(&root, &take);
    let mut c = TimegrapherApp::with_devices(Vec::new(), None);
    c.use_library(Some(root.clone()));
    c.open_take_tab(take.clone());
    read_whole(&mut c);
    c.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!((c.bench_count(), c.shown_at), (2, 0));
    a.set_masked(vec![(10.0, 12.0)]);
    a.save_marks();
    assert!(!a.marks_unsaved(), "{:?}", a.message);
    drop(a);
    taken_over(&mut b);
    assert_eq!(b.bench.take.masked, [(10.0, 12.0)]);
    assert!(!b.marks_unsaved() && b.bench.recording.batch.is_none());
    b.bench.take.brush = Some(Position::CrownUp);
    b.paint_position(15.0, 30.0);
    b.save_marks();
    assert!(!b.marks_unsaved(), "{:?}", b.message);
    // What it showed at the takeover is not another's any more.
    assert!(!b.message.clone().unwrap().0.contains("another copy"));
    let painted = b.bench.session.stretches();
    drop(b);
    taken_over(&mut c);
    assert!(c
        .with_bench(1, |c| {
            read_whole(c);
            let (said, _) = c.message.clone().unwrap();
            assert!(said.contains("another copy of the app saved"), "{said}");
            assert_eq!(c.bench.take.masked, [(10.0, 12.0)]);
            assert_eq!(c.bench.session.stretches(), painted);
            assert!(!c.marks_unsaved());
        })
        .is_some());
    drop(c);
    let _ = std::fs::remove_dir_all(&base);
}

/// Marks changed in both copies: Save keeps the masks each added, and those
/// each brought back stay brought back. Positions painted in both are
/// refused with the reason and stay unsaved, nothing written (#3999).
#[test]
fn a_save_after_a_takeover_keeps_what_the_other_copy_saved() {
    let (base, root, take) = take_in_watches("marks-joined", 30.0);
    let mut a = opened_in(&root, &take);
    let mut b = opened_in(&root, &take);
    let mut c = opened_in(&root, &take);
    let mut d = opened_in(&root, &take);
    d.set_masked(vec![(25.0, 26.0)]);
    b.set_masked(vec![(2.0, 4.0), (20.0, 22.0)]);
    c.bench.take.brush = Some(Position::CrownDown);
    c.paint_position(15.0, 30.0);
    a.set_masked(vec![(10.0, 12.0)]);
    a.save_marks();
    drop(a);
    taken_over(&mut b);
    assert!(b.marks_unsaved(), "its own stay as they are");
    b.save_marks();
    let (said, error) = b.message.clone().unwrap();
    assert!(!error && said.contains("another copy"), "{said}");
    assert!(!b.marks_unsaved());
    assert_eq!(masks_on_disk(&take), [[10.0, 12.0], [20.0, 22.0]]);
    // Its next save has nothing of another's to say.
    b.bench.take.brush = Some(Position::CrownUp);
    b.paint_position(15.0, 30.0);
    b.save_marks();
    assert!(!b.message.clone().unwrap().0.contains("another copy"));
    let painted = b.bench.session.stretches();
    drop(b);
    taken_over(&mut c);
    let before = std::fs::read(take.join(MANIFEST)).unwrap();
    c.save_marks();
    let (said, error) = c.message.clone().unwrap();
    assert!(
        error && said.contains("Couldn't save the positions"),
        "{said}"
    );
    assert!(c.marks_unsaved());
    assert_eq!(std::fs::read(take.join(MANIFEST)).unwrap(), before);
    drop(c);
    // Only its masks changed: the positions saved since are read, and what
    // it said of them is still said after.
    taken_over(&mut d);
    d.save_marks();
    read_whole(&mut d);
    let (said, error) = d.message.clone().unwrap();
    assert!(!error && said.contains("another copy"), "{said}");
    assert_eq!(d.bench.session.stretches(), painted);
    assert!(!d.marks_unsaved());
    assert_eq!(
        masks_on_disk(&take),
        [[10.0, 12.0], [20.0, 22.0], [25.0, 26.0]]
    );
    drop(d);
    let _ = std::fs::remove_dir_all(&base);
}

/// Read again at another beat rate after the other copy saved: what is on
/// show is still the file as it was first opened, so a Save after the
/// takeover keeps the other copy's mask with its own (#3999).
#[test]
fn a_take_read_again_before_the_takeover_keeps_the_other_copys_masks() {
    let (base, root, take) = take_in_watches("marks-reread", 30.0);
    let mut a = opened_in(&root, &take);
    let mut b = opened_in(&root, &take);
    a.set_masked(vec![(10.0, 12.0)]);
    a.save_marks();
    assert!(!a.marks_unsaved(), "{:?}", a.message);
    drop(a);
    b.change_bph(Some(21600));
    assert!(b.bench.recording.batch.is_some(), "{:?}", b.message);
    read_whole(&mut b);
    b.set_masked(vec![(2.0, 4.0), (20.0, 22.0)]);
    taken_over(&mut b);
    b.save_marks();
    assert!(!b.marks_unsaved(), "{:?}", b.message);
    assert_eq!(masks_on_disk(&take), [[10.0, 12.0], [20.0, 22.0]]);
    drop(b);
    let _ = std::fs::remove_dir_all(&base);
}

/// A recording with no session file, open in both copies: the first save
/// makes one, and the other copy's Save after the takeover keeps the mask
/// in it (#3999).
#[test]
fn a_session_file_the_other_copy_made_keeps_its_masks() {
    let (base, root, take) = take_in_watches("marks-first-file", 30.0);
    std::fs::remove_file(take.join(MANIFEST)).unwrap();
    let mut a = opened_in(&root, &take);
    let mut b = opened_in(&root, &take);
    a.set_masked(vec![(10.0, 12.0)]);
    a.save_marks();
    assert!(!a.marks_unsaved(), "{:?}", a.message);
    drop(a);
    b.set_masked(vec![(20.0, 22.0)]);
    taken_over(&mut b);
    b.save_marks();
    read_whole(&mut b);
    assert!(!b.marks_unsaved(), "{:?}", b.message);
    assert_eq!(masks_on_disk(&take), [[10.0, 12.0], [20.0, 22.0]]);
    drop(b);
    let _ = std::fs::remove_dir_all(&base);
}

/// Where the take can't be read again after a Save beside the other copy's
/// positions, those are still not the ones on show: positions painted here
/// next are refused, never written over them (#3999).
#[test]
fn a_save_that_cant_read_the_take_again_keeps_the_other_copys_positions() {
    let (base, root, take) = take_in_watches("marks-unread", 30.0);
    let mut a = opened_in(&root, &take);
    let mut b = opened_in(&root, &take);
    a.bench.take.brush = Some(Position::CrownUp);
    a.paint_position(15.0, 30.0);
    a.save_marks();
    assert!(!a.marks_unsaved(), "{:?}", a.message);
    drop(a);
    b.set_masked(vec![(20.0, 22.0)]);
    taken_over(&mut b);
    // Its sound is out of reach for a moment.
    let away = base.join("away.wav");
    timegrapher_core::recorder::rename_settled(&take.join("take.wav"), &away).unwrap();
    b.save_marks();
    assert!(b.bench.recording.batch.is_none(), "{:?}", b.message);
    assert_eq!(masks_on_disk(&take)[..1], [[20.0, 22.0]]);
    // Its own mask, taken out again, goes from the file too.
    b.set_masked(Vec::new());
    b.save_marks();
    assert!(masks_on_disk(&take).is_empty());
    timegrapher_core::recorder::rename_settled(&away, &take.join("take.wav")).unwrap();
    let before = std::fs::read(take.join(MANIFEST)).unwrap();
    b.bench.take.brush = Some(Position::CrownDown);
    b.paint_position(0.0, 10.0);
    b.save_marks();
    let (said, error) = b.message.clone().unwrap();
    assert!(error && said.contains("another copy"), "{said}");
    assert_eq!(std::fs::read(take.join(MANIFEST)).unwrap(), before);
    drop(b);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take read again at another beat rate has nothing to save for that, and
/// a Save before the reading ends is refused: its positions, and those
/// painted before it, are there after it, however often the rate was
/// changed (#4072).
#[test]
fn a_save_while_a_take_is_read_again_keeps_its_positions() {
    let (base, root, take) = take_in_watches("marks-reading", 30.0);
    let mut app = opened_in(&root, &take);
    app.bench.take.brush = Some(Position::CrownUp);
    app.paint_position(15.0, 30.0);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    let saved = || std::fs::read(take.join(MANIFEST)).unwrap();
    let (before, shown) = (saved(), app.bench.session.stretches());
    assert_eq!(shown.len(), 2);
    app.change_bph(Some(21600));
    app.change_bph(Some(18000));
    assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
    assert!(!app.marks_unsaved(), "a new rate is nothing to save");
    app.save_marks();
    let (said, error) = app.message.clone().unwrap();
    assert!(error && said.contains("being read again"), "{said}");
    read_whole(&mut app);
    assert_eq!((saved(), app.bench.session.stretches()), (before, shown));
    assert!(!app.marks_unsaved());

    // Painted before the rate is changed: still to save, during and after.
    app.bench.take.brush = Some(Position::CrownDown);
    app.paint_position(20.0, 30.0);
    let shown = app.bench.session.stretches();
    app.change_bph(None);
    assert!(app.marks_unsaved());
    read_whole(&mut app);
    assert_eq!(app.bench.session.stretches(), shown);

    // A reading that was cancelled leaves nothing on show to save.
    let before = saved();
    app.change_bph(Some(21600));
    app.bench.recording.batch = None;
    app.save_marks();
    let (said, error) = app.message.clone().unwrap();
    assert!(error && said.contains("Open it again"), "{said}");
    assert_eq!(saved(), before);
    app.change_bph(None);
    read_whole(&mut app);
    assert_eq!(app.bench.session.stretches(), shown);

    // One that can't be read again stays on show, and can be saved.
    let (sound, away) = (take.join("take.wav"), base.join("away.wav"));
    timegrapher_core::recorder::rename_settled(&sound, &away).unwrap();
    app.change_bph(Some(21600));
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    timegrapher_core::recorder::rename_settled(&away, &sound).unwrap();
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    drop(app);
    let app = opened_in(&root, &take);
    assert_eq!(app.bench.session.stretches(), shown);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of 30 s: Dial Up, then Crown Up from 15 s.
fn two_position_take(name: &str) -> PathBuf {
    let take = std::env::temp_dir().join(format!("tg-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&take);
    std::fs::create_dir_all(&take).unwrap();
    let cfg = SynthConfig {
        duration_s: 30.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("take.wav"), &audio).unwrap();
    let file = "lift = 52.0\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\nend_s = 15.0\n\n\
                [[recording]]\nfile = \".\"\nposition = \"CU\"\nstart_s = 15.0\n";
    std::fs::write(take.join(MANIFEST), file).unwrap();
    take
}

/// The beat rate changed again while the take is read for the first change (#4078).
#[test]
fn two_rate_changes_keep_the_positions() {
    let take = two_position_take("two-rates");
    let mut app = reopened(&take);
    let before = app.positions_now();
    app.change_bph(Some(21600));
    assert!(app.bench.recording.batch.is_some());
    app.change_bph(Some(28800));
    read_whole(&mut app);
    let _ = std::fs::remove_dir_all(&take);
    assert_eq!(app.positions_now(), before);
    assert!(!app.marks_unsaved());
}

/// The beat rate changed while a dragged change cuts a settling short: it is
/// whole again once the change is dragged back, with nothing to save (#4378).
#[test]
fn a_rate_change_keeps_a_settling_cut_by_a_drag() {
    let take = two_position_take("cut-settling");
    let file = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    let settled = file.replace("end_s = 15.0", "settle_s = 6.0\nend_s = 15.0");
    std::fs::write(take.join(MANIFEST), settled + "settle_s = 0.0\n").unwrap();
    let mut app = reopened(&take);
    let before = app.positions_now();
    assert_eq!(app.bench.session.settles()[0], (0.0, 6.0));
    app.move_position_change(15.0, 4.0);
    assert_eq!(app.bench.session.settles()[0], (0.0, 4.0));
    app.change_bph(Some(21600));
    read_whole(&mut app);
    let _ = std::fs::remove_dir_all(&take);
    app.move_position_change(4.0, 15.0);
    assert_eq!(app.positions_now(), before);
    assert!(!app.marks_unsaved());
}

/// The lift angle changed: nothing is reset, nothing counts as changed.
#[test]
fn a_lift_change_keeps_the_positions() {
    let take = two_position_take("lift");
    let mut app = reopened(&take);
    let before = app.positions_now();
    app.set_lift(48.0);
    let _ = std::fs::remove_dir_all(&take);
    assert_eq!(app.positions_now(), before);
    assert!(!app.marks_unsaved());
}

/// A reading that is refused (the sound is gone for now) leaves no
/// positions carried.
#[test]
fn a_refused_reading_leaves_nothing_carried() {
    let take = two_position_take("refused");
    let mut app = reopened(&take);
    timegrapher_core::recorder::rename_settled(&take.join("take.wav"), &take.join("take.gone"))
        .unwrap();
    app.change_bph(Some(21600));
    let _ = std::fs::remove_dir_all(&take);
    assert!(app.bench.recording.batch.is_none());
    assert!(app.bench.take.carried_positions.is_none());
}

/// The second change refused while the first is still being read.
#[test]
fn a_second_change_refused_keeps_the_positions() {
    let take = two_position_take("second-refused");
    let mut app = reopened(&take);
    // Painted and not saved, so not to be had from the file.
    app.bench.take.brush = Some(Position::CrownDown);
    app.paint_position(20.0, 30.0);
    let before = app.positions_now();
    app.change_bph(Some(21600));
    // Its sound stays where it is: the first reading may not have it yet.
    let file = std::fs::read(take.join(MANIFEST)).unwrap();
    std::fs::write(take.join(MANIFEST), "[[").unwrap();
    app.change_bph(Some(28800));
    std::fs::write(take.join(MANIFEST), file).unwrap();
    assert!(app.bench.recording.batch.is_some());
    read_whole(&mut app);
    let _ = std::fs::remove_dir_all(&take);
    assert_eq!(app.positions_now(), before, "{:?}", app.message);
    assert!(app.marks_unsaved());
}

/// The beat rate changed while the take is still opening: it has the
/// positions of its session file, and those painted next are to be saved
/// (#4078).
#[test]
fn a_rate_change_while_a_take_opens_keeps_its_positions() {
    let take = two_position_take("opening-rate");
    let mut app = reopened(&take);
    let before = app.positions_now();
    assert!(app.start_batch(&take));
    app.change_bph(Some(21600));
    assert!(app.bench.recording.batch.is_some());
    read_whole(&mut app);
    assert_eq!(app.positions_now(), before);
    assert!(!app.marks_unsaved());
    app.bench.take.brush = Some(Position::CrownDown);
    app.paint_position(20.0, 30.0);
    assert!(app.marks_unsaved());
    let _ = std::fs::remove_dir_all(&take);
}

/// A recording saved into A, then into B, goes back into A only while A is
/// as it left it (#4494): a mask saved there since from the take's own tab
/// stays, and the recording is saved beside it.
#[test]
fn a_mask_saved_in_an_earlier_copy_stays_when_saved_there_again() {
    mask_in_an_earlier_copy("back-to-a", false);
}

/// The same with that tab closed before the save, so only the copy's
/// changed session file tells of the mask (#4567).
#[test]
fn a_mask_saved_in_an_earlier_copy_since_closed_stays() {
    mask_in_an_earlier_copy("back-to-closed-a", true);
}

/// A recording saved into A, B and A again, with a mask saved in the first
/// from a tab of its own, `closed` before that last save or not.
fn mask_in_an_earlier_copy(tag: &str, closed: bool) {
    let (mut app, base) = super::tests::save_failure_fixture(tag);
    for i in 2..=25 {
        super::tests::append_save_test_second(&mut app, i);
    }
    app.bench.session.pause(25.0).unwrap().unwrap();
    let (a, b) = (base.join("A"), base.join("B"));
    let save = |app: &mut TimegrapherApp, into: &Path| {
        app.save_into(into);
        app.wait_for_save();
        app.bench.session.saved_to().unwrap().to_path_buf()
    };
    let first = save(&mut app, &a);
    let second = save(&mut app, &b);
    // Nothing changed there since: the same take again.
    assert_eq!(save(&mut app, &a), first);
    assert_eq!(save(&mut app, &b), second);
    app.open_take_tab(first.clone());
    read_whole(&mut app);
    app.mask(10.0, 16.0);
    app.save_marks();
    assert_eq!(masks_on_disk(&first), [[10.0, 16.0]], "{:?}", app.message);
    if closed {
        let its = app.shown_at;
        app.tab_pressed(tabs::TabPress::Close(its));
        assert_eq!(app.bench_count(), 1, "its tab is closed");
    }
    app.tab_pressed(tabs::TabPress::Bench(0));
    let beside = save(&mut app, &a);
    assert_eq!(masks_on_disk(&first), [[10.0, 16.0]]);
    assert_eq!(beside.parent(), first.parent());
    assert_ne!(beside, first);
    assert!(beside.join("audio-001.wav").is_file() || beside.join("audio-001.flac").is_file());
    // It goes on into that one.
    assert_eq!(save(&mut app, &a), beside);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// An earlier copy open in a tab of its own is not saved into, though
/// nothing is marked there yet (Vernon 424 on #4531): a mask made there
/// after would go with the next Save Again.
#[test]
fn an_earlier_copy_open_in_its_own_tab_is_not_saved_into() {
    let (mut app, base) = super::tests::save_failure_fixture("open-a");
    for i in 2..=25 {
        super::tests::append_save_test_second(&mut app, i);
    }
    app.bench.session.pause(25.0).unwrap().unwrap();
    let (a, b) = (base.join("A"), base.join("B"));
    let save = |app: &mut TimegrapherApp, into: &Path| {
        app.save_into(into);
        app.wait_for_save();
        app.bench.session.saved_to().unwrap().to_path_buf()
    };
    let first = save(&mut app, &a);
    save(&mut app, &b);
    app.open_take_tab(first.clone());
    read_whole(&mut app);
    let its_tab = app.shown_at;
    app.tab_pressed(tabs::TabPress::Bench(0));
    let beside = save(&mut app, &a);
    app.tab_pressed(tabs::TabPress::Bench(its_tab));
    app.mask(10.0, 16.0);
    app.save_marks();
    assert_eq!(masks_on_disk(&first), [[10.0, 16.0]], "{:?}", app.message);
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!(save(&mut app, &a), beside);
    assert_eq!(masks_on_disk(&first), [[10.0, 16.0]]);
    assert_ne!(beside, first);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}
