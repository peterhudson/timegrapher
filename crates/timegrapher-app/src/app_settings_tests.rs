//! Settings and the sheets: asking for a microphone, status lines and
//! row captions, moving the library, the clock store, and recent calibres.

use super::paper_strip::strip_step;
use super::tests::{
    opened_recording, painted_text, save_failure_fixture, screen, synthetic, themed,
};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// The first launch asks which microphone; once one is set up (or has
/// opened), every launch starts Quick Listen, unless Listen When the
/// App Opens is off. A recording asked for opens instead.
#[test]
fn the_app_asks_for_a_microphone_once_then_opens_listening() {
    let launch = |s: Settings| {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.apply_settings(s);
        app.at_launch();
        (app.setup_sheet, app.bench.recording.listen_pending)
    };
    assert_eq!(launch(Settings::default()), (true, false), "first launch");
    let set_up = Settings {
        mic_set_up: true,
        ..Settings::default()
    };
    assert_eq!(launch(set_up.clone()), (false, true));
    assert_eq!(
        launch(Settings {
            listen_at_open: false,
            ..set_up.clone()
        }),
        (false, false)
    );
    // Not Now: the sheet doesn't come back, and the app doesn't listen
    // by itself until a microphone is set up.
    assert_eq!(
        launch(Settings {
            setup_declined: true,
            ..Settings::default()
        }),
        (false, false),
        "after Not Now"
    );
    let mut opening = TimegrapherApp::with_devices(Vec::new(), None);
    opening.apply_settings(set_up);
    opening.bench.recording.input = Input::File;
    opening.at_launch();
    assert!(!opening.setup_sheet && !opening.bench.recording.listen_pending);
}

/// Where each text is painted, its top left.
fn painted_at(out: &egui::FullOutput) -> Vec<(String, egui::Pos2)> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
            _ => None,
        })
        .collect()
}

/// Set Up the Microphone's status line holds a failure in its own two
/// lines: the buttons below it don't move, and the failure is said
/// there, not in a paragraph under the controls. Before anything
/// starts it says "Not listening.".
#[test]
fn the_sheets_status_line_holds_a_failure_without_moving_the_buttons() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.setup_sheet = true;
    // Already tried: a test never opens an input.
    app.setup_tried = true;
    let draw = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..3 {
            out = Some(ctx.run(screen(), |ctx| app.setup_sheet_dialog(ctx)));
        }
        painted_at(&out.unwrap())
    };
    let quiet = draw(&mut app);
    let at = |drawn: &[(String, egui::Pos2)], t: &str| {
        drawn
            .iter()
            .find(|(s, _)| s == t)
            .map(|d| d.1)
            .unwrap_or_else(|| panic!("no {t}: {drawn:?}"))
    };
    assert!(quiet.iter().any(|(t, _)| t == "Not listening."));
    app.message = Some((
        "Can't open the input. This input is busy or missing. If the desktop sound \
         server is running it is probably holding it: choose the system default instead, \
         or close what is using it. Otherwise check the microphone is plugged in. (The \
         requested device is no longer available. For example, it has been unplugged.)"
            .into(),
        true,
    ));
    let failed = draw(&mut app);
    assert!(failed
        .iter()
        .any(|(t, _)| t.starts_with("Can't open the input")));
    assert!(!failed.iter().any(|(t, _)| t == "Not listening."));
    for button in ["Done", "Not Now"] {
        assert_eq!(at(&quiet, button), at(&failed, button), "{button} moved");
    }
    assert!(app.setup_sheet, "still open");
}

/// #2399: in Set Up the Microphone, Return with the microphone
/// drop-down open belongs to the drop-down and never presses Done
/// behind it. With nothing open, Return is Done.
#[test]
fn return_in_the_sheets_microphone_menu_stays_in_the_menu() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(
        vec![InputDevice {
            id: "coreaudio:desk".into(),
            name: "Desk Microphone".into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        }],
        None,
    );
    app.setup_sheet = true;
    // Already tried, and Done's listen fails at once: a test never
    // opens an input.
    app.setup_tried = true;
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("no such input".into());
    let drawn = |out: &egui::FullOutput, words: &str| {
        painted_at(out)
            .into_iter()
            .find(|(t, _)| t == words)
            .map(|(_, at)| at)
    };
    let run = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput { events, ..screen() };
        ctx.run(input, |ctx| {
            app.setup_sheet_dialog(ctx);
            theme::popups_above_dialogs(ctx);
        })
    };
    let key = |k| {
        let e = |pressed| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        };
        vec![e(true), e(false)]
    };
    for _ in 0..3 {
        run(&mut app, vec![]);
    }
    let out = run(&mut app, vec![]);
    let at = drawn(&out, &app.picked_label()).expect("the microphone menu") + Vec2::new(4.0, 6.0);
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    run(&mut app, vec![egui::Event::PointerMoved(at)]);
    run(&mut app, vec![press(true)]);
    run(&mut app, vec![press(false)]);
    run(&mut app, vec![]);
    let out = run(&mut app, vec![]);
    assert!(
        drawn(&out, "Desk Microphone").is_some(),
        "menu open: {:?}",
        painted_at(&out)
    );
    run(&mut app, key(egui::Key::Enter));
    run(&mut app, vec![]);
    assert!(app.setup_sheet, "Return in the menu shut the sheet");
    assert!(!app.station().mic_set_up, "Return in the menu pressed Done");
    // Its button again closes only the menu (Esc is the E-STOP alone,
    // #3285); then Return, with nothing open, is Done.
    run(&mut app, vec![press(true)]);
    run(&mut app, vec![press(false)]);
    let out = run(&mut app, vec![]);
    assert!(app.setup_sheet, "closing the menu shut the sheet");
    assert!(drawn(&out, "Desk Microphone").is_none(), "menu still open");
    run(&mut app, vec![]);
    run(&mut app, key(egui::Key::Enter));
    assert!(
        !app.setup_sheet && app.station().mic_set_up,
        "Return with nothing open is Done"
    );
    assert!(!app.running(), "the sheet opened an input");
}

/// A message about a setting takes its row's caption: Keep Awake's
/// fault replaces "The computer doesn't sleep…", and the rows below it
/// stay put.
#[test]
fn a_settings_message_takes_its_rows_caption() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    // Tall and wide enough for the whole page, in two columns (#3240).
    let tall = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(2560.0, 1440.0),
        )),
        ..Default::default()
    };
    let draw = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(tall.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.general_settings(ui));
            }));
        }
        painted_at(&out.unwrap())
    };
    let fine = draw(&mut app);
    app.keep_awake = true;
    // As a desktop with no session bus says it: plain words in the
    // caption, on one line, and the system's own words in the hover.
    app.awake_fault = Some(
        "Failed to connect to address `unix:path=/run/user/0/bus`: No such file or \
         directory (os error 2)"
            .into(),
    );
    let fault = draw(&mut app);
    let y = |drawn: &[(String, egui::Pos2)], t: &str| {
        drawn
            .iter()
            .find(|(s, _)| s == t)
            .map(|d| d.1.y)
            .unwrap_or_else(|| panic!("no {t}: {drawn:?}"))
    };
    assert!(fault
        .iter()
        .any(|(t, _)| t == "Not being kept awake: the system didn't allow it."));
    assert!(!fault.iter().any(|(t, _)| t.contains("unix:path")));
    assert!(!fault
        .iter()
        .any(|(t, _)| t == "The computer doesn't sleep while listening."));
    assert_eq!(
        y(&fine, "Check for Updates at Start"),
        y(&fault, "Check for Updates at Start")
    );
    for title in ["Appearance", "Listening", "More"] {
        assert!(fine.iter().any(|(t, _)| t == title), "{title}");
    }
}

/// A screen tall enough for all of General: Position Names is two
/// tiles across below 1600 pt wide (#3240), so Listening sits lower.
fn tall() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1280.0, 1200.0),
        )),
        ..Default::default()
    }
}

/// Keep Awake's caption follows its switch (#2382): off, it never says
/// the computer is held awake; a Power Reserve Test, which holds it with
/// the switch off, still says when the system refuses.
#[test]
fn keep_awakes_caption_follows_its_switch() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let draw = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(tall(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.general_settings(ui));
            }));
        }
        painted_at(&out.unwrap())
    };
    let on = "The computer doesn't sleep while listening.";
    let off = "Off: the computer can sleep, except in a Power Reserve Test.";
    let refused = "Not being kept awake: the system didn't allow it.";
    let says = |drawn: &[(String, egui::Pos2)], t: &str| drawn.iter().any(|(s, _)| s == t);
    app.keep_awake = true;
    let drawn = draw(&mut app);
    assert!(says(&drawn, on) && !says(&drawn, off), "{drawn:?}");
    app.keep_awake = false;
    let drawn = draw(&mut app);
    assert!(says(&drawn, off) && !says(&drawn, on), "{drawn:?}");
    // A refusal left from before the switch went off isn't this switch's.
    app.awake_fault = Some("no session bus".into());
    let drawn = draw(&mut app);
    assert!(says(&drawn, off) && !says(&drawn, refused), "{drawn:?}");
    app.bench.test.reserve = Some(reserve::Test::new(
        Position::CrownLeft,
        false,
        "2026-10-22T16:15:00Z".into(),
        0.0,
    ));
    let drawn = draw(&mut app);
    assert!(says(&drawn, refused) && !says(&drawn, on), "{drawn:?}");
}

/// An input that won't open says so in the Microphone row's caption: its
/// cause in one short line whole (#2965), the app's whole words in its
/// hover (Hugh 197, Vernon 340 on #3246), and the row below starts under
/// it.
#[test]
fn an_input_that_wont_open_says_so_in_its_rows_caption() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let draw = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
            }));
        }
        painted_at(&out.unwrap())
    };
    let fine = draw(&mut app);
    assert!(fine
        .iter()
        .any(|(t, _)| t == "The input the watch sits on."));
    let m = super::recording::open_failure_words(
        "A backend-specific error has occurred: ALSA function 'snd_pcm_open' failed with \
         error 'Connection refused (111)'",
    );
    let m = m.as_str();
    app.bench.recording.input_fault = Some(m.into());
    let failed = draw(&mut app);
    // The ALSA refusal's own cause, not another's.
    let short = "The sound card refused this input.";
    assert_eq!(super::station_card::fault_face(m), short);
    assert!(m.starts_with("Can't open the input. The sound card refused"));
    assert!(failed.iter().any(|(t, _)| t == short), "{failed:?}");
    assert!(
        !failed.iter().any(|(t, _)| t.contains("busy")),
        "{failed:?}"
    );
    assert!(!failed.iter().any(|(t, _)| t == m), "{failed:?}");
    assert!(!failed
        .iter()
        .any(|(t, _)| t == "The input the watch sits on."));
    let y = |drawn: &[(String, egui::Pos2)]| {
        drawn
            .iter()
            .find(|(s, _)| s == "Level")
            .map(|d| d.1.y)
            .unwrap()
    };
    // The fault's bottom: its galley, painted whole.
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
    });
    let bottom = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == short => {
                assert!(!t.galley.elided, "cut with \"…\"");
                Some(t.pos.y + t.galley.size().y)
            }
            _ => None,
        })
        .unwrap();
    assert!(y(&failed) >= bottom, "{} < {bottom}", y(&failed));
    assert!(y(&failed) >= y(&fine));
    // Held over the line, the hover shows the whole words.
    let at = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == short => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        })
        .unwrap();
    let mut whole = false;
    for k in 0..20 {
        let input = egui::RawInput {
            time: Some(f64::from(k) * 0.1),
            events: match k {
                0 => vec![egui::Event::PointerMoved(at)],
                _ => vec![],
            },
            ..screen()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
        });
        whole |= out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Text(t) => t.galley.text() == m,
            _ => false,
        });
    }
    assert!(whole, "the whole fault in the hover");
}

/// The panes start below the readings' cards, whatever the cards'
/// controls take: with a watch picked the Calibre card names the
/// calibre rather than offering its menu.
#[test]
fn the_panes_start_below_the_cards_and_their_controls() {
    let base = std::env::temp_dir().join(format!("tg-app-below-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let ctx = themed();
    let check = |app: &mut TimegrapherApp| {
        let mut top_of = std::collections::HashMap::new();
        let mut bottom_of = std::collections::HashMap::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1000.0, 700.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            top_of.clear();
            bottom_of.clear();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    let r = c.shape.visual_bounding_rect();
                    let k = t.galley.text().to_string();
                    // The first drawn of a text: the cards come before
                    // the panes (the Position Brush shows a code too).
                    top_of.entry(k.clone()).or_insert(r.top());
                    bottom_of.entry(k).or_insert(r.bottom());
                }
            }
        }
        let pane = top_of["Paper Strip"];
        // The Calibre card's controls: the Calibre pop-up (or a
        // watch's word for it) and the beat rate's pop-up under it.
        let calibre = ["Not Set", "No Calibre"]
            .into_iter()
            .find(|k| bottom_of.contains_key(*k))
            .expect("the calibre");
        for control in ["Dial Up", calibre, "Auto"] {
            assert!(
                bottom_of[control] < pane,
                "{control} ends at {} under the panes at {pane}",
                bottom_of[control]
            );
        }
    };
    check(&mut app);
    app.pick_watch(&pepsi);
    check(&mut app);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The app opens on Quick Listen, whose sound goes without a question;
/// a Positions Test started after it, with no watch picked, is not
/// Quick Listen, so its take is never let go unasked. (A Power Reserve
/// Test clears the same flag before it opens the microphone.)
#[test]
fn a_test_after_quick_listen_is_not_quick_listen() {
    let base = std::env::temp_dir().join(format!("tg-app-test-ql-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = opened_recording(&base, "a.wav", 12.0);
    // Changed masks make the test ask before it opens an input, so no
    // input is opened here.
    app.mask(2.0, 5.0);
    app.bench.recording.quick_listen = true;
    app.start_guided(None);
    assert!(matches!(app.confirm, Some(Confirm::Microphone)));
    assert!(!app.bench.recording.quick_listen);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The status bar names `take` and its watch, then how listening stands.
fn status_names(app: &TimegrapherApp, take: &str) {
    assert_eq!(
        app.status_words(),
        format!("{take} · {}", app.state_words())
    );
}

/// A Positions Test or Power Reserve Test that ends with no watch
/// picked asks where it goes: Keep in Unsorted, Keep in a Watch… or
/// Throw Away. Quick Listen's sound still goes without a question.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn a_test_with_no_watch_asks_where_it_goes() {
    let base = std::env::temp_dir().join(format!("tg-app-test-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    // A take as Stop leaves it, with no input opened.
    let take = |app: &mut TimegrapherApp, n: usize| {
        app.new_session();
        app.bench.session.listen();
        let info = app.info("test", 48000, 16);
        let mut r = Recorder::start(&base.join(format!("unsaved-{n}")), info).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 5],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        app.bench.session.recorder = Some(r);
    };
    let takes_in = |dir: PathBuf| std::fs::read_dir(dir).map_or(0, |d| d.count());
    let unsorted = root.join(library::UNSORTED).join(library::TAKES);
    let in_pepsi = root.join("Pepsi").join(library::TAKES);

    // Quick Listen: no question.
    take(&mut app, 0);
    app.bench.recording.quick_listen = true;
    app.stop_listening();
    assert_eq!(app.bench.test.test_keep, None);
    status_names(&app, "Quick Listen · No watch");

    // A Positions Test: asked, with the three answers on show.
    take(&mut app, 1);
    app.bench.recording.quick_listen = false;
    app.bench.test.positions_take = true;
    app.stop_listening();
    assert_eq!(app.bench.test.test_keep, Some(TestKeep::Positions));
    // Asked about, it is the test's take, not Quick Listen's (#2003).
    status_names(&app, "Positions Test · No watch picked");
    let ctx = themed();
    assert!(app.confirm.is_none() && app.watches_view.watch_form.is_none());
    let mut drawn = String::new();
    // Clear of the test's pane, top or foot, leaving its table in view.
    let full = screen().screen_rect.unwrap();
    let (upper, lower) = full.split_top_bottom_at_fraction(0.5);
    for (pane, clear) in [(lower, upper), (upper, lower)] {
        app.bench.panes_view.results_rects[0] = Some(pane.shrink(8.0));
        let mut title = None;
        for _ in 0..3 {
            let out = ctx.run(screen(), |ctx| app.test_keep_dialog(ctx));
            drawn = painted_text(&out);
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    if t.galley.text() == "Keep This Positions Test?" {
                        title = Some(c.shape.visual_bounding_rect());
                    }
                }
            }
        }
        let title = title.expect("the sheet's title");
        assert!(
            clear.contains_rect(title),
            "the sheet's title at {title:?}, the pane at {pane:?}"
        );
    }
    for t in [
        "Keep This Positions Test?",
        "Keep in Unsorted",
        "Keep in a Watch…",
        "Throw Away",
    ] {
        assert!(drawn.contains(t), "{t}: {drawn}");
    }
    // Keep in Unsorted.
    app.keep_test(TestKeep::Positions, None);
    app.wait_for_save();
    assert_eq!(app.bench.test.test_keep, None);
    assert_eq!(takes_in(unsorted.clone()), 1);

    // Keep in a Watch: Pepsi.
    take(&mut app, 2);
    app.bench.test.positions_take = true;
    app.watches_view.watch_open = None;
    app.stop_listening();
    assert_eq!(app.bench.test.test_keep, Some(TestKeep::Positions));
    app.keep_test(TestKeep::Positions, Some(&pepsi));
    app.wait_for_save();
    assert_eq!(takes_in(in_pepsi.clone()), 1);

    // Throw Away: nothing kept, nothing left to ask about.
    take(&mut app, 3);
    app.bench.test.positions_take = true;
    app.watches_view.watch_open = None;
    app.stop_listening();
    assert_eq!(app.bench.test.test_keep, Some(TestKeep::Positions));
    app.new_session();
    assert_eq!(app.bench.test.test_keep, None);
    assert!(!app.needs_save_confirmation());
    assert_eq!(takes_in(unsorted.clone()), 1);
    assert_eq!(takes_in(in_pepsi.clone()), 1);

    // A Power Reserve Test with no watch: asked before it is saved,
    // then kept in Unsorted.
    take(&mut app, 4);
    app.watches_view.watch_open = None;
    let started = app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .started_utc()
        .to_string();
    app.bench.test.reserve = Some(reserve::Test::new(Position::DialUp, true, started, 0.0));
    app.stop_listening();
    assert_eq!(app.bench.test.test_keep, Some(TestKeep::PowerReserve));
    // Still the test's take (this fixture keeps Pepsi's name from the
    // take kept before, so only the test's name is checked here).
    assert!(
        app.status_words().starts_with("Power Reserve Test · "),
        "{}",
        app.status_words()
    );
    assert_eq!(takes_in(unsorted.clone()), 1, "not saved before the answer");
    app.keep_test(TestKeep::PowerReserve, None);
    app.wait_for_save();
    assert_eq!(takes_in(unsorted.clone()), 2);

    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_paper_strip_is_the_largest_area_at_1000_by_700() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let mut top_of = std::collections::HashMap::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1000.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                let r = c.shape.visual_bounding_rect();
                top_of.insert(t.galley.text().to_string(), r.top());
            }
        }
    }
    let cards = top_of["Paper Strip"] - top_of["Beat Error"];
    let strip = top_of["Tick Tock Profile"] - top_of["Paper Strip"];
    let profile = top_of[&app.status_words()] - top_of["Tick Tock Profile"];
    assert!(
        strip > cards && strip > profile,
        "the strip {strip} against the cards {cards} and the profile {profile}"
    );
    // The profile keeps about a third of the room below the cards.
    assert!(
        profile > (strip + profile) * 0.38,
        "the profile {profile} against the strip {strip}"
    );
    // Each toolbar keeps to one row, from its first control to its last
    // (or its "…" menu, when the pane is too narrow for them all).
    let tools = theme::tools_drawn_at(&ctx);
    let row = |p: Pane| {
        let ys: Vec<f32> = tools
            .iter()
            .filter(|(k, _)| k.starts_with(&format!("{}/", p.title())))
            .map(|(_, r)| r.center().y)
            .collect();
        ys.len() > 1 && ys.iter().all(|y| (y - ys[0]).abs() < 4.0)
    };
    assert!(row(Pane::Strip), "{tools:?}");
    assert!(row(Pane::Sound), "{tools:?}");
}

/// A chart's scale holds every point, a glitch too.
#[test]
fn the_scale_holds_every_point() {
    let mut pts: Vec<[f64; 2]> = (0..60).map(|i| [i as f64, 5.0 + (i % 5) as f64]).collect();
    pts.extend((60..66).map(|i| [i as f64, 800.0]));
    let (lo, hi) = data_range(&pts).unwrap();
    assert!(lo < 5.0 && hi > 800.0, "{lo} {hi}");
    assert_eq!(data_range(&[]), None);
    let (lo, hi) = data_range(&[[0.0, 3.0]]).unwrap();
    assert!(lo < 3.0 && hi > 3.0);
}

#[test]
fn tick_and_tock_amplitude_dash_over_their_own_colours() {
    let pal = theme::palette(true);
    let key = chart_key([false, true, false], pal);
    assert_eq!(key[0], ("Average Amplitude", pal.trace_amplitude, None));
    assert_eq!(key[1], ("From Tick", pal.trace_amplitude, Some(pal.tick)));
    assert_eq!(key[2], ("From Tock", pal.trace_amplitude, Some(pal.tock)));
    assert_eq!(key.len(), 3);
    // The key follows the charts shown: none for the rate alone.
    assert!(chart_key([true, false, false], pal).is_empty());
    assert_eq!(chart_key([true; 3], pal).len(), 5);
}

#[test]
fn a_chart_labels_no_time_before_the_start() {
    let r = -30.0..=600.0;
    assert_eq!(chart_time_label(-30.0, 60.0, &r), "");
    assert_eq!(chart_time_label(0.0, 60.0, &r), "0:00");
    assert_eq!(chart_time_label(120.0, 60.0, &r), "2:00");
    // Marks under a second apart don't repeat a label.
    let r = 9.0..=10.0;
    assert_eq!(chart_time_label(9.2, 0.2, &r), "0:09.2");
    assert_eq!(chart_time_label(9.4, 0.2, &r), "0:09.4");
}

/// A move of the Watches folder that fails says why under its button too,
/// not only in the status bar behind Settings, until another is pressed
/// (#3908).
#[test]
fn a_failed_move_is_said_under_its_button() {
    let base = std::env::temp_dir().join(format!("tg-app-move-failed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, full) = (base.join("here"), base.join("full"));
    drop(library::Library::create(&root).unwrap());
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("notes.txt"), "mine").unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.open_settings(Tab::General);
    let ctx = themed();
    let text = |app: &mut TimegrapherApp| {
        // A window tall enough for the whole page.
        let input = egui::RawInput::default;
        let _ = ctx.run(input(), |ctx| app.settings_window(ctx));
        let out = ctx.run(input(), |ctx| app.settings_window(ctx));
        format!("{:?}", out.shapes)
    };
    app.move_library(root.clone(), full);
    let t = Instant::now();
    while app.library_moving.is_some() && t.elapsed().as_secs() < 30 {
        app.poll_library_move(&ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(library::Library::is_library(&root), "left where it was");
    let failed = "Your watches couldn't be moved: ";
    let drawn = text(&mut app);
    assert!(drawn.contains(failed), "{drawn}");
    // Pressed again, and refused for a take being read: no folder is asked.
    app.watches_view.take_readings.set_now(Some(root.join("t")));
    app.library_action(settings_window::LibraryAction::Move);
    app.watches_view.take_readings.set_now(None);
    assert!(!text(&mut app).contains(failed));
    // Nor is it there when Settings is opened again.
    app.library_move_failed = Some(failed.into());
    app.open_settings(Tab::General);
    assert!(!text(&mut app).contains(failed));
    // A move that left something behind says so there too, and so does one
    // that stopped.
    for left in [Some("Some of it is still there."), None] {
        let (tx, rx) = std::sync::mpsc::channel();
        app.library_moving = Some((root.clone(), rx));
        if let Some(why) = left {
            tx.send(Ok(Some(why.into()))).unwrap();
        }
        drop(tx);
        app.poll_library_move(&ctx);
        let why = left.unwrap_or("Moving your watches stopped without finishing.");
        assert!(text(&mut app).contains(why), "{why}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Settings' Library section reads the library at the folder chosen,
/// draws what it holds, moves it and keeps using it where it went,
/// and the choice is kept between runs.
#[test]
fn settings_moves_the_library_and_keeps_its_place() {
    let base = std::env::temp_dir().join(format!("tg-app-library-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("here").join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.open_settings(Tab::General);
    assert_eq!(
        app.library
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .watches
            .len(),
        1
    );
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let text = |ctx: &egui::Context, app: &mut TimegrapherApp| {
        let mut all = String::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
            all = format!("{:?}", out.shapes);
        }
        all
    };
    let drawn = text(&ctx, &mut app);
    assert!(drawn.contains("1 watch · 0 takes"), "{drawn}");
    assert!(drawn.contains("Move Watches…") && drawn.contains("Use the Default"));
    // The Watches folder is a group of General, under the three tabs;
    // nothing is called Library, and the kept clocks are on Stations
    // (#3240), not here.
    for name in ["General", "Stations", "Calibres", "Watches Folder"] {
        assert!(drawn.contains(name), "{name} not drawn: {drawn}");
    }
    assert!(
        !drawn.contains("Library") && !drawn.contains("None kept for"),
        "{drawn}"
    );
    assert!(!drawn.contains("Sound Card Clock"), "{drawn}");
    // While another copy holds them, this one can only read them, and says so.
    assert!(drawn.contains("can only read them"), "{drawn}");
    drop(lib);
    app.read_library();
    assert!(!text(&ctx, &mut app).contains("can only read them"));
    // Opening Settings again reads it afresh, and this copy's own lock
    // is no other copy.
    app.open_settings(Tab::General);
    assert!(!text(&ctx, &mut app).contains("can only read them"));

    // A refused Move Watches… is said under its button, in Settings, not
    // in the status bar behind its backdrop; it goes once the cause has
    // passed (#2640).
    let take = root.join(library::UNSORTED).join(library::TAKES).join("t");
    app.watches_view.take_readings.set_now(Some(take));
    app.library_action(settings_window::LibraryAction::Move);
    assert!(app.message.is_none(), "{:?}", app.message);
    let refused = "can't move while takes in it are being read";
    let drawn = text(&ctx, &mut app);
    assert!(drawn.contains(refused), "{drawn}");
    app.watches_view.take_readings.set_now(None);
    assert!(!text(&ctx, &mut app).contains(refused));
    assert!(!app.bench.keeping.move_refused);

    // Move it into another folder, and it is used there.
    let to = base.join("there").join("Timegrapher Data");
    app.bench.keeping.library_move_ask = Some(to.clone());
    let asked = text(&ctx, &mut app);
    assert!(asked.contains("Move your watches to"), "{asked}");
    app.bench.keeping.library_move_ask = None;
    app.move_library(root.clone(), to.clone());
    let t = Instant::now();
    while app.library_moving.is_some() && t.elapsed().as_secs() < 30 {
        app.poll_library_move(&ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.library_dir.as_deref(), Some(to.as_path()));
    assert!(!root.exists() && library::Library::is_library(&to));
    assert_eq!(
        app.library
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .watches
            .len(),
        1
    );
    assert_eq!(app.settings().library.as_deref(), Some(to.as_path()));
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(app.settings());
    assert_eq!(again.library_root().as_deref(), Some(to.as_path()));

    // A folder chosen with no library yet has one made there at once: one
    // without, later, is a drive that isn't there (#4261).
    app.use_library(Some(base.join("empty")));
    assert!(matches!(app.library, Ok(Some(_))));
    assert!(library::Library::is_library(&base.join("empty")));
    let _ = std::fs::remove_dir_all(&base);
}

/// The Rate's hover names where an opened take's clock came from in
/// core's words: its clock log, its USB lines or the correction kept
/// for its input.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn the_rate_hover_names_where_a_takes_clock_came_from() {
    use timegrapher_core::take::{clock_source_text, ClockFrom};
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let clock = timegrapher_core::clock::ClockFit::fixed(-18.9, 600.0);
    let usb = "from 12 USB lines in the recording, 0.1 ppm apart";
    let kept = "stored for 'USB Mic', 2026-10-20T10:00:00Z";
    let log = std::path::Path::new("take/clock.log");
    for from in [ClockFrom::Log, ClockFrom::Usb, ClockFrom::Correction] {
        let source = clock_source_text(from, Some(usb), Some(kept), Some(log));
        app.put_take_clock(Some(clock.clone()), Some(source.clone()));
        let words = app.true_clock_words(0.0).unwrap();
        assert!(
            words.contains(&format!("18.9 ppm slow, {source},")),
            "{words}"
        );
    }
    // The USB lines set the rate over a log kept for its breaks: core's
    // words for both, and what the log measured.
    let mut rated = clock.clone();
    rated.rate_from_usb(-18.9);
    let source = clock_source_text(ClockFrom::LogRatedByUsb, Some(usb), None, Some(log));
    app.put_take_clock(Some(rated.clone()), Some(source.clone()));
    let words = app.true_clock_words(0.0).unwrap();
    let note = rated.withheld.unwrap().note();
    assert!(
        words.contains(&format!("18.9 ppm slow, {source},")) && words.contains(&note[1..]),
        "{words}"
    );
}

/// Settings lists each kept clock; Forget removes that one from the
/// file the command line reads, and the input listening loses its
/// True Clock with it. Manage Calibres… opens Settings at Calibres.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn settings_forgets_a_kept_clock() {
    const MARKER: &str = "TIMEGRAPHER_FORGET_TEST_CHILD";
    if std::env::var_os(MARKER).is_none() {
        let root = std::env::temp_dir().join(format!("tg-app-forget-clock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut store = clockstore::ClockStore::default();
        for (device, ppm) in [("USB Mic", -12.5), ("Built-in", 3.0)] {
            store.set(clockstore::DeviceClock::from_fit(
                device,
                &timegrapher_core::clock::ClockFit::fixed(ppm, 1500.0),
                "2026-10-20T10:00:00Z".into(),
                "measure",
            ));
        }
        store.save_to(&root.join("clocks.json")).unwrap();
        // Isolate the config environment in a child test process.
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!(
                    "{}::settings_forgets_a_kept_clock",
                    module_path!().split_once("::").unwrap().1
                ),
                "--nocapture",
            ])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        let left = clockstore::ClockStore::load_from(&root.join("clocks.json")).unwrap();
        let names: Vec<&str> = left.devices.iter().map(|d| d.device.as_str()).collect();
        assert_eq!(names, ["Built-in"]);
        std::fs::remove_dir_all(root).unwrap();
        return;
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.clock = clockstore::ClockStore::load()
        .unwrap()
        .get("USB Mic")
        .cloned();
    assert!(app.bench.recording.clock.is_some());
    app.open_settings(Tab::Stations);
    let listed = app.kept_clocks.as_ref().unwrap();
    assert_eq!(listed.devices.len(), 2);
    assert_eq!(
        settings_window::error_words(listed.get("USB Mic").unwrap()),
        "12.5 ppm slow, +1.08 s/d on every rate"
    );
    // The window draws both, each with its Forget, under the station's
    // card: no station has their inputs (#3240).
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(super::station_card::OTHER_CLOCKS_OPEN), true));
    // A window is measured on its first frame and drawn from the next.
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
    let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
    let text = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        text.iter().any(|t| t == "USB Mic") && text.iter().any(|t| t == "Built-in"),
        "{text:?}"
    );
    assert_eq!(
        text.iter().filter(|t| *t == "Forget").count(),
        2,
        "{text:?}"
    );
    // Kept per input: the input listening's clock is on its station's
    // card, the other's under the cards.
    app.bench.recording.clock_track = Some(ClockTrack {
        device: "USB Mic".into(),
        id: None,
        port: None,
        shown: "USB Mic".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: None,
    });
    let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
    let text: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        text.iter().any(|t| t == "Clock") && text.iter().any(|t| t == "Built-in"),
        "{text:?}"
    );
    assert!(!text.iter().any(|t| t == "USB Mic"), "{text:?}");
    assert!(
        text.iter().any(|t| t.starts_with("12.5 ppm slow, "))
            && text.iter().any(|t| t.starts_with("3.0 ppm fast, ")),
        "{text:?}"
    );
    // An input listening with none kept says so on its card.
    app.bench.recording.clock_track.as_mut().unwrap().device = "Line In".into();
    let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
    let said = out.shapes.iter().any(|s| match &s.shape {
        egui::Shape::Text(t) => t.galley.text().starts_with("No clock kept yet."),
        _ => false,
    });
    assert!(said, "the input listening with no correction kept says so");
    app.bench.recording.clock_track = None;
    // Forget asks first, saying what is lost; nothing goes until it is
    // confirmed.
    let usb = app.kept_clocks.as_ref().unwrap().get("USB Mic").cloned();
    app.forget_ask = usb.clone();
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
    let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
    let asked = out.shapes.iter().any(|s| match &s.shape {
        egui::Shape::Text(t) => {
            t.galley.text()
                == "Forget the clock kept for \"USB Mic\", 12.5 ppm slow, measured 2026-10-20?"
        }
        _ => false,
    });
    assert!(asked, "the question names the input, its error and its day");
    assert!(app.bench.recording.clock.is_some() && app.forget_ask.is_some());
    assert_eq!(app.kept_clocks.as_ref().unwrap().devices.len(), 2);
    app.forget_ask = None;
    app.forget_clock(&usb.unwrap());
    assert!(
        app.bench.recording.clock.is_none(),
        "the input listening loses its True Clock"
    );
    assert_eq!(app.kept_clocks.as_ref().unwrap().devices.len(), 1);
    assert!(!app.message.as_ref().unwrap().1);
    // Manage Calibres… opens Settings at Calibres, and Settings opens
    // where it was left.
    app.settings_tab = None;
    app.cal.open_manager("");
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
    assert_eq!(app.settings_tab, Some(Tab::Calibres));
    assert!(!app.cal.manager_open);
    app.settings_tab = None;
    app.open_settings(app.settings_last);
    assert_eq!(app.settings_tab, Some(Tab::Calibres));
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn invalid_clock_store_blocks_fresh_listening_and_keep_without_hardware() {
    const MARKER: &str = "TIMEGRAPHER_CLOCK_STORE_TEST_CHILD";
    if std::env::var_os(MARKER).is_none() {
        let root =
            std::env::temp_dir().join(format!("tg-app-invalid-clock-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let original = r#"{"schema":"timegrapher.clocks/2","devices":[{"device":"USB","ppm":1000000,"ppm_sd":null,"span_s":0,"measured_utc":"legacy","source":"set"}]}"#;
        std::fs::write(root.join("clocks.json"), original).unwrap();
        // Isolate the config environment in a child test process, not parallel app tests.
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!(
                    "{}::invalid_clock_store_blocks_fresh_listening_and_keep_without_hardware",
                    module_path!().split_once("::").unwrap().1
                ),
                "--nocapture",
            ])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "child must execute the actual entrypoint test"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("clocks.json")).unwrap(),
            original
        );
        std::fs::remove_dir_all(root).unwrap();
        return;
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48_000, "retained context".into());
    let old = clockstore::DeviceClock::from_fit(
        "old",
        &timegrapher_core::clock::ClockFit::fixed(12.0, 60.0),
        "legacy".into(),
        "set",
    );
    app.bench.recording.clock = Some(old.clone());
    app.bench.recording.devices_listed = false;
    app.start_microphone();
    assert!(app.bench.recording.capture.is_none() && app.bench.recording.batch.is_none());
    assert!(app.devices.is_empty());
    assert!(
        !app.bench.recording.devices_listed,
        "invalid store must prevent device enumeration"
    );
    assert_eq!(app.bench.recording.clock, Some(old.clone()));
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().sample_rate(),
        48_000
    );
    let (message, error) = app.message.as_ref().unwrap();
    assert!(
        *error && message.contains("clocks.json") && message.contains("ppm"),
        "{message}"
    );
    app.bench.recording.clock_track = Some(ClockTrack {
        device: "USB".into(),
        id: None,
        port: None,
        shown: "USB".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: Some(timegrapher_core::clock::ClockFit::fixed(20.0, 1200.0)),
    });
    app.keep_clock();
    assert_eq!(app.bench.recording.clock, Some(old));
    let (message, error) = app.message.as_ref().unwrap();
    assert!(
        *error && message.contains("couldn't be kept") && message.contains("ppm"),
        "{message}"
    );
}

/// In Quick Listen a calibre picked sets the beat rate and, where the
/// table gives one, the lift angle, both then shown as text; Not Set
/// puts back Auto and the default lift angle.
#[test]
fn a_calibre_picked_sets_the_beat_rate_and_not_set_puts_back_auto() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.bench.take.bph, None);
    app.set_calibre("ETA 2824-2".into());
    let bph = app
        .cal
        .bph(&app.bench.take.calibre)
        .expect("the 2824-2's beat rate");
    assert_eq!(app.bench.take.bph, Some(bph));
    assert!(app.bph_set_by_calibre());
    if let Some(l) = app.cal.lift(&app.bench.take.calibre) {
        assert_eq!(app.bench.take.lift_deg, l);
        assert!(!app.lift_settable());
    }
    app.set_calibre(String::new());
    assert_eq!(app.bench.take.bph, None);
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    assert!(!app.bph_set_by_calibre() && app.lift_settable());
}

#[test]
fn the_input_clock_is_offered_after_twenty_minutes() {
    // A card 20 ppm slow: 48,000 frames arrive every 1.00002 s of
    // the computer's time, in blocks of a tenth of a second.
    let mut t = ClockTrack {
        device: "Test Mic".into(),
        id: None,
        port: None,
        shown: "Test Mic".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: None,
    };
    use std::time::Duration;
    let start = std::time::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let mut audio = 0.0;
    while audio < CLOCK_MEASURE_S - 1.0 {
        audio += 0.1;
        t.push(4_800, start + Duration::from_secs_f64(audio * 1.000_02));
    }
    assert!(t.fit.is_none(), "nothing offered before 20 minutes");
    while audio < CLOCK_MEASURE_S + 1.0 {
        audio += 0.1;
        t.push(4_800, start + Duration::from_secs_f64(audio * 1.000_02));
    }
    let f = t.fit.as_ref().expect("timed at 20 minutes");
    assert!((f.ppm + 20.0).abs() < 0.5, "{} ppm", f.ppm);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.clock_track = Some(t);
    assert!(app.clock_measured().is_some());
    assert!(app.clock_offer().is_some(), "offered with none kept");
    // One kept for the same name: offered again only when it is more
    // than a couple of ppm away, as when another card answers to it.
    let kept = |ppm: f64| clockstore::DeviceClock {
        device: "Test Mic".into(),
        id: None,
        port: None,
        ppm,
        ppm_sd: Some(0.1),
        span_s: 1200.0,
        measured_utc: "2026-10-12T20:00:00Z".into(),
        source: "measure".into(),
    };
    app.bench.recording.clock = Some(kept(-21.0));
    assert!(app.clock_offer().is_none(), "the kept clock agrees");
    app.bench.recording.clock = Some(kept(14.0));
    assert!(app.clock_offer().is_some(), "the kept clock is 34 ppm off");
    assert_eq!(day_of("2026-10-12T20:00:00Z"), "2026-10-12");
}

/// One Average Over, on the Listen card, for the readings and every
/// pane: a pane's own time, saved by an older app, is read and left
/// out.
#[test]
fn one_average_over_sets_every_pane() {
    let mut app = synthetic(40.0, 0.0);
    app.set_average(30.0);
    assert!(!app.bench.results.trend.is_empty());
    assert!(app.bench.results.trend.last().unwrap().t > 30.0);
    let mut s = app.settings();
    let mut json = serde_json::to_value(&s).unwrap();
    json["pane_average"] = serde_json::json!([["Charts", 5.0]]);
    s = serde_json::from_value(json).unwrap();
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(s);
    assert_eq!(back.bench.take.average_s, 30.0);
}

#[test]
fn a_long_take_still_draws_over_a_short_strip() {
    // Opened whole, a take over 5 h 33 min keeps a reading only every
    // take/4000 s, more than 5 s apart: thinned here to the 6.7 s of
    // the 7 h 28 min Pepsi take, the strip works out its own.
    let mut app = synthetic(40.0, 20.0);
    let thin = |app: &mut TimegrapherApp| {
        let step = 26_880.0 / timegrapher_core::live::TREND_POINTS;
        let mut t = 0.0;
        let mut thin = Vec::new();
        while t <= 40.0 {
            if let Some(p) = app.bench.results.trend.iter().find(|p| p.t >= t) {
                thin.push(*p);
            }
            t += step;
        }
        app.bench.results.trend = thin;
    };
    thin(&mut app);
    let (pts, spacing) = app.strip_trend(5.0, 40.0, app.bench.take.average_s);
    assert_eq!(spacing, strip_step(35.0));
    assert!(pts.len() >= 60, "{} points", pts.len());
    assert!(pts.iter().filter(|p| p.rate_s_per_day.is_some()).count() >= 40);
    // A new lift angle works the strip's readings out again, so the
    // amplitude line follows it at once.
    let amplitude = |pts: &[TrendPoint]| pts.iter().find_map(|p| p.amplitude_deg).unwrap();
    let before = amplitude(&pts);
    app.set_lift(app.bench.take.lift_deg + 10.0);
    thin(&mut app);
    let (pts, _) = app.strip_trend(5.0, 40.0, app.bench.take.average_s);
    assert!(amplitude(&pts) != before, "amplitude {before} kept");
    // The kept run serves when it is fine enough.
    let mut app = synthetic(40.0, 20.0);
    let kept = app.bench.results.trend.len();
    let (pts, _) = app.strip_trend(0.0, 40.0, app.bench.take.average_s);
    assert!(app.bench.results.strip_points.is_none());
    assert!(pts.len() <= kept);
}

/// Listening, the strip's own readings are worked out again once a step
/// of new sound is in, not for every block of it: while the run is too
/// sparse to serve (a long take after the watch stops), that was 70
/// readings on every frame (#1825). Stopped, every bit of sound counts,
/// so the last heard reads as the saved take does (Trevor on #1828).
#[test]
fn the_strips_own_readings_wait_for_a_whole_step_of_sound() {
    let mut app = synthetic(40.0, 20.0);
    let base = std::env::temp_dir().join(format!("tg-strip-step-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let _tx = super::tests::queued_capture(&mut app, &base);
    assert!(app.running());
    let step = 26_880.0 / timegrapher_core::live::TREND_POINTS;
    let mut t = 0.0;
    let mut thin = Vec::new();
    while t <= 40.0 {
        if let Some(p) = app.bench.results.trend.iter().find(|p| p.t >= t) {
            thin.push(*p);
        }
        t += step;
    }
    app.bench.results.trend = thin;
    let block = |app: &mut TimegrapherApp, n: usize| {
        for _ in 0..n {
            app.bench.recording.live.as_mut().unwrap().push(&[0.0; 960]);
        }
    };
    let (pts, _) = app.strip_trend(5.0, 40.0, app.bench.take.average_s);
    let key = app
        .bench
        .results
        .strip_points
        .as_ref()
        .expect("worked out")
        .0;
    // A block of 20 ms: the same step, the same readings, not worked out.
    block(&mut app, 1);
    app.bench.results.strip_points.as_mut().unwrap().1.clear();
    let (again, _) = app.strip_trend(5.0, 40.0, app.bench.take.average_s);
    assert_eq!(app.bench.results.strip_points.as_ref().unwrap().0, key);
    assert!(again.is_empty(), "worked out again within a step");
    // A whole step more: worked out again, as many readings as before.
    block(&mut app, 30);
    let (fresh, _) = app.strip_trend(5.0, 40.0, app.bench.take.average_s);
    assert_ne!(app.bench.results.strip_points.as_ref().unwrap().0, key);
    assert_eq!(fresh.len(), pts.len());
    // Stopped: a block within the step is worked out at once.
    app.bench.recording.capture = None;
    let _ = app.strip_trend(5.0, 40.0, app.bench.take.average_s);
    let key = app.bench.results.strip_points.as_ref().unwrap().0;
    block(&mut app, 1);
    let _ = app.strip_trend(5.0, 40.0, app.bench.take.average_s);
    assert_ne!(
        app.bench.results.strip_points.as_ref().unwrap().0,
        key,
        "stopped"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A stopped take's charts are read again off the window's thread too: on
/// a long one the read held every station for seconds (#3535). The old run
/// stays, at its own Average Over, until the new one takes its place whole,
/// and the status bar says so once that has taken half a second.
#[test]
fn a_stopped_takes_charts_are_read_again_in_the_background() {
    let ctx = themed();
    let bar = |app: &mut TimegrapherApp| -> Vec<String> {
        let size = egui::vec2(1600.0, 60.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.status_bar(ui));
        });
        let texts = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        });
        texts.collect()
    };
    let says = |app: &mut TimegrapherApp| bar(app).iter().any(|t| t == "Redrawing the charts…");
    type Change = fn(&mut TimegrapherApp);
    let changes: [(&str, Change); 4] = [
        ("Average Over", |a| a.set_average(20.0)),
        ("lift angle", |a| a.set_lift(48.0)),
        ("position", |a| a.positions_moved(Position::CrownUp)),
        ("mask", |a| a.set_masked(vec![(10.0, 15.0)])),
    ];
    for (what, change) in changes {
        let mut app = synthetic(40.0, 20.0);
        assert!(!app.running());
        app.refresh_trend_shown(&ctx);
        assert!(app.trend_current(), "{what}");
        let (before, was) = (app.bench.results.trend.clone(), app.charted_average_s());
        change(&mut app);
        app.refresh_trend_shown(&ctx);
        assert_eq!(app.bench.results.trend, before, "{what}: read here");
        assert_eq!(app.charted_average_s(), was, "{what}");
        // Drawn once first: loading the fonts takes its own time.
        bar(&mut app);
        let job = app.bench.results.bg.trend.as_mut().expect(what);
        job.asked = Instant::now();
        assert!(!says(&mut app), "{what}: said at once");
        let job = app.bench.results.bg.trend.as_mut().expect(what);
        job.asked -= Duration::from_millis(500);
        assert!(says(&mut app), "{what}: not said");
        let start = Instant::now();
        while app.bench.results.bg.trend.is_some() {
            assert!(start.elapsed() < Duration::from_secs(60), "never read");
            std::thread::sleep(Duration::from_millis(10));
            app.refresh_trend_shown(&ctx);
        }
        assert!(!says(&mut app), "{what}: still said");
        assert_eq!(app.charted_average_s(), app.bench.take.average_s, "{what}");
        let live = app.bench.recording.live.as_ref().unwrap();
        let fresh = live.trend(app.bench.take.average_s);
        assert_eq!(app.bench.results.trend, fresh, "{what}");
        assert!(app.trend_current(), "{what}");
    }
}

/// A run to be read again after a stop keeps the Average Over it was read
/// at, so one changed before that read lands never names the old points;
/// the stop's own read says nothing in the status bar (Norm on #3535).
#[test]
fn a_new_average_after_a_stop_never_names_the_old_points() {
    let ctx = themed();
    let mut app = synthetic(40.0, 20.0);
    app.refresh_trend_shown(&ctx);
    let was = app.charted_average_s();
    app.read_run_again();
    app.refresh_trend_shown(&ctx);
    assert!(app.bench.results.bg.trend.is_some());
    assert_eq!(app.charts_behind(), None);
    app.set_average(2.0 * was);
    app.refresh_trend_shown(&ctx);
    assert_eq!(app.charted_average_s(), was);
    assert_eq!(app.heard().average_s, was);
    assert!(app.charts_behind().is_some());
}

/// Until the run at a new Average Over lands, everything read off the old
/// one goes by the average it was read at: the strip's faint beats, the
/// charts' scale and what they say with nothing to draw (Vernon on #3535).
#[test]
fn the_old_points_are_drawn_at_the_average_they_were_read_at() {
    let ctx = themed();
    let mut app = synthetic(40.0, 20.0);
    let was = app.bench.take.average_s;
    for p in &mut app.bench.results.trend {
        p.heard = p.t >= 25.0;
    }
    let faint = app.strip_unheard();
    assert_eq!(faint.len(), 1, "{faint:?}");
    app.set_average(2.0 * was);
    app.refresh_trend_shown(&ctx);
    assert!(app.bench.results.bg.trend.is_some());
    assert_eq!(app.strip_unheard(), faint);
    let _ = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.charts_pane(ui));
    });
    let scaled = &app.bench.panes_view.chart_average_drawn;
    assert!(!scaled.is_empty());
    assert!(scaled.values().all(|&a| a == was), "{scaled:?}");

    // No reading covers a whole minute of a 40 s take.
    let mut app = synthetic(40.0, 20.0);
    app.set_average(60.0);
    app.refresh_trend();
    let line = app.charts_waiting().expect("nothing to draw");
    assert!(line.contains("whole 1 min Average Over"), "{line}");
    app.set_average(10.0);
    assert_eq!(app.charts_waiting(), Some(line));
}

/// Nothing drawn yet, the charts' first run is not drawn again: the status
/// bar doesn't say so (Hugh on #3535).
#[test]
fn a_takes_first_run_is_not_said_to_be_drawn_again() {
    let ctx = themed();
    let mut app = synthetic(40.0, 20.0);
    app.bench.results.trend.clear();
    app.set_average(20.0);
    app.refresh_trend_shown(&ctx);
    assert!(app.bench.results.bg.trend.is_some());
    assert_eq!(app.charts_behind(), None);
}

/// Listening, a step more of sound works out only the strip's newest
/// readings: the ones before stand, and are what working every one out
/// again gives. All of a 30 s window's again on every frame held the
/// window of a slow computer for good (#3494).
#[test]
fn a_step_of_sound_works_out_only_the_strips_newest_readings() {
    let (mut app, base, _tx) = listening_with_a_sparse_run("new");
    let average_s = app.bench.take.average_s;
    let (first, step) = app.strip_trend(70.0, 100.0, average_s);
    // Marked, so one worked out again shows.
    for (p, _) in &mut app.bench.results.strip_points.as_mut().unwrap().1 {
        p.amplitude_deg = Some(-1.0);
    }
    let live = app.bench.recording.live.as_mut().unwrap();
    live.push(&vec![0.0; (step * f64::from(live.sample_rate())) as usize]);
    let (next, _) = app.strip_trend(70.0 + step, 100.0 + step, average_s);
    let stood = |p: &&TrendPoint| p.amplitude_deg == Some(-1.0);
    let again = next.iter().filter(|p| !stood(p)).count();
    // Those within 5 s of the newest, every half second.
    assert!((1..=11).contains(&again), "{again} of {}", next.len());
    assert!(next.iter().rev().take(again).all(|p| !stood(&p)));
    assert!(next.len() >= first.len());
    // Unmarked, the run is what working every one out again gives.
    app.bench.results.strip_points = None;
    let _ = app.strip_trend(70.0, 100.0, average_s);
    let _ = strip_a_step_on(&mut app, average_s);
    let _ = std::fs::remove_dir_all(&base);
}

/// A guided test that begins lets go of the settlings of the one before,
/// which moves nothing the strip's key holds: the readings kept over them
/// are worked out again all the same (Norm on #3559).
#[test]
fn the_strips_readings_follow_the_masks_a_test_lets_go_of() {
    let (mut app, base, _tx) = listening_with_a_sparse_run("masks");
    app.bench.test.guided_unused = vec![(70.0, 80.0, guided::SETTLING)];
    app.mask_engine();
    let average_s = app.bench.take.average_s;
    let (settling, _) = app.strip_trend(70.0, 100.0, average_s);
    let blank = |pts: &[TrendPoint]| pts.iter().filter(|p| p.rate_s_per_day.is_none()).count();
    assert!(blank(&settling) > 10, "nothing read in the settling");
    let rev = app.bench.take.rev;
    app.start_guided_test(guided::Kind::Complication, None);
    assert!(app.bench.test.guided.is_some(), "begun");
    assert_eq!(app.bench.take.rev, rev);
    let live = app.bench.recording.live.as_ref().unwrap();
    assert!(live.masked().is_empty(), "let go of");
    let whole = strip_a_step_on(&mut app, average_s);
    assert!(blank(&whole) < blank(&settling));
    let _ = std::fs::remove_dir_all(&base);
}

/// The strip's kept readings are left for new ones when the clock they are
/// shown on changes, or Average Over.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn the_strips_readings_follow_the_clock_and_the_average() {
    let (mut app, base, _tx) = listening_with_a_sparse_run("clock");
    let average_s = app.bench.take.average_s;
    let (before, _) = app.strip_trend(70.0, 100.0, average_s);
    let clock = timegrapher_core::clock::ClockFit::fixed(50.0, 40.0);
    app.put_take_clock(Some(clock), None);
    let whole = strip_a_step_on(&mut app, average_s);
    let rate = |pts: &[TrendPoint]| pts[20].rate_s_per_day.unwrap();
    assert!(
        (rate(&whole) - rate(&before)).abs() > 1.0,
        "the clock tells"
    );
    // Both short enough to rest on one look back, so only the average
    // tells their readings apart.
    let _ = app.strip_trend(70.0, 100.0, 5.0);
    let _ = strip_a_step_on(&mut app, 2.0);
    let _ = std::fs::remove_dir_all(&base);
}

/// 100 s of a synthetic watch opened from its file, and the same just
/// stopped, each with no run for the strip.
fn opened_and_just_stopped(name: &str) -> [(TimegrapherApp, PathBuf); 2] {
    let cfg = SynthConfig {
        duration_s: 100.0,
        rate_s_per_day: 20.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let base = |how: &str| {
        let dir = std::env::temp_dir().join(format!("otg-{name}-{how}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    };
    let (dir, live) = (base("opened"), base("stopped"));
    let file = dir.join("take.wav");
    timegrapher_core::audio::write_wav(&file, &audio).unwrap();
    let opened = super::tests::reopened(&file);
    assert!(opened.stopped_take().is_none());
    let stopped = super::whole_tests::stopped_listened(&live, &audio, |_| {});
    let mut both = [(opened, dir), (stopped, live)];
    for (app, _) in &mut both {
        assert!(!app.running());
        app.bench.results.trend.clear();
    }
    both
}

/// Dragged back a step, a stopped or opened take works out only the one
/// reading come into view: the others stand, and are what working every
/// one out again gives. All of the window's again at each step left the
/// strip of a long take jerking behind the mouse (#4295).
#[test]
fn dragged_back_a_stopped_take_keeps_the_readings_still_in_view() {
    for (mut app, dir) in opened_and_just_stopped("dragged") {
        let average_s = app.bench.take.average_s;
        let (first, step) = app.strip_trend(60.0, 85.0, average_s);
        // Marked, so one worked out again shows.
        for (p, _) in &mut app.bench.results.strip_points.as_mut().unwrap().1 {
            p.amplitude_deg = Some(-1.0);
        }
        let (back, _) = app.strip_trend(60.0 - step, 85.0 - step, average_s);
        assert_eq!(back.len(), first.len());
        assert_ne!(back[0].amplitude_deg, Some(-1.0));
        assert!(back[1..].iter().all(|p| p.amplitude_deg == Some(-1.0)));
        // Unmarked, they are what working every one out again gives.
        app.bench.results.strip_points = None;
        let _ = app.strip_trend(60.0, 85.0, average_s);
        let (kept, _) = app.strip_trend(60.0 - step, 85.0 - step, average_s);
        app.bench.results.strip_points = None;
        let (fresh, _) = app.strip_trend(60.0 - step, 85.0 - step, average_s);
        assert_eq!(kept, fresh);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Whatever the readings rest on, changed between two steps of a drag, on
/// a take opened and one just stopped: the strip shows the new ones at
/// once, and again once the take is read at it, never one kept from before
/// (#4295).
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn each_change_to_a_stopped_take_shows_on_the_strip_at_once() {
    type Change = (&'static str, fn(&mut TimegrapherApp));
    let changes: [Change; 8] = [
        ("Average Over", |a| a.set_average(20.0)),
        ("lift angle", |a| a.set_lift(45.0)),
        ("mask", |a| a.set_masked(vec![(65.0, 72.0)])),
        ("mask off", |a| a.set_masked(Vec::new())),
        ("clock", |a| {
            let clock = timegrapher_core::clock::ClockFit::fixed(50.0, 40.0);
            a.put_take_clock(Some(clock), None);
        }),
        ("Length", |a| a.bench.panes_view.strip.span_s = 250.0),
        ("calibre", |a| a.set_calibre("ETA 2892-A2".into())),
        ("beat rate", |a| a.change_bph(Some(21_600))),
    ];
    for (mut app, dir) in opened_and_just_stopped("changed") {
        app.bench.panes_view.strip.span_s = 25.0;
        // The strip's readings a step of a drag further back, which are
        // what working every one out again gives.
        let mut end = 90.0;
        let mut drag = |app: &mut TimegrapherApp, name: &str| {
            app.bench.results.trend.clear();
            end -= 1.0;
            let from = end - app.bench.panes_view.strip.span_s;
            let average_s = app.bench.take.average_s;
            let kept = app.strip_trend(from, end, average_s);
            app.bench.results.strip_points = None;
            let fresh = app.strip_trend(from, end, average_s);
            assert_eq!(format!("{kept:?}"), format!("{fresh:?}"), "{name}");
            fresh
        };
        let mut was = drag(&mut app, "as read");
        for (name, change) in changes {
            // A stopped take's clock comes with its own read.
            if name == "clock" && app.stopped_take().is_some() {
                continue;
            }
            change(&mut app);
            drag(&mut app, name);
            let start = Instant::now();
            loop {
                app.poll();
                app.poll_stop_read();
                if app.bench.recording.batch.is_none() && app.stop_read_waits().is_none() {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(120), "{name}");
                std::thread::sleep(Duration::from_millis(5));
            }
            let now = drag(&mut app, name);
            let same = |p: &TrendPoint| was.0.iter().any(|w| w == p);
            let moved = now.0.iter().any(|p| p.t > 64.0 && !same(p));
            assert!(moved || now.1 != was.1, "{name} moves nothing here");
            was = now;
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Listening for 100 s of a synthetic watch, with no run for the strip.
fn listening_with_a_sparse_run(name: &str) -> (TimegrapherApp, std::path::PathBuf, impl Sized) {
    let mut app = synthetic(100.0, 20.0);
    let base = std::env::temp_dir().join(format!("tg-strip-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let tx = super::tests::queued_capture(&mut app, &base);
    assert!(app.running());
    app.bench.results.trend.clear();
    (app, base, tx)
}

/// The strip's readings from 70 to 100 s after a step more of sound, which
/// are what working every one out again gives.
fn strip_a_step_on(app: &mut TimegrapherApp, average_s: f64) -> Vec<TrendPoint> {
    let step = strip_step(30.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    live.push(&vec![0.0; (step * f64::from(live.sample_rate())) as usize]);
    // Without the "±", which the strip draws none of.
    let read = |app: &mut TimegrapherApp| {
        let (mut pts, _) = app.strip_trend(70.0 + step, 100.0 + step, average_s);
        for p in &mut pts {
            p.rate_error_s_per_day = None;
            p.amplitude_error_deg = None;
            p.beat_error_unlock_error_ms = None;
        }
        pts
    };
    let kept = read(app);
    app.bench.results.strip_points = None;
    let whole = read(app);
    assert_eq!(kept, whole);
    whole
}

/// Listening, the charts' run is read again off the window's thread when
/// what it rests on changes: a long take's 4,000 readings held the window
/// and the listening (#1825). The run on show stays until the new one
/// comes, and the readings heard after the sound it was read on follow it.
#[test]
fn listening_the_charts_are_read_again_in_the_background() {
    let mut app = synthetic(40.0, 20.0);
    let base = std::env::temp_dir().join(format!("tg-trend-bg-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let _tx = super::tests::queued_capture(&mut app, &base);
    assert!(app.running());
    let ctx = themed();
    app.refresh_trend_shown(&ctx);
    let before = app.bench.results.trend.clone();
    // Neither the setting, polling nor the frame reads the run here.
    let average_s = app.bench.take.average_s;
    app.set_average(2.0 * average_s);
    assert_eq!(
        app.bench.results.trend, before,
        "read as Average Over was set"
    );
    app.poll();
    assert_eq!(
        app.bench.results.trend, before,
        "read on the polling thread"
    );
    app.refresh_trend_shown(&ctx);
    assert!(app.bench.results.bg.trend.is_some());
    assert_eq!(
        app.bench.results.trend, before,
        "read on the window's thread"
    );
    // A reading heard meanwhile, after the sound the run is read on.
    let late = TrendPoint::of(
        1e6,
        &app.bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .reading_at(40.0, 1.0),
    );
    app.bench.results.trend.push(late);
    let start = Instant::now();
    while app.bench.results.bg.trend.is_some() {
        assert!(start.elapsed() < Duration::from_secs(60), "never read");
        std::thread::sleep(Duration::from_millis(10));
        app.refresh_trend_shown(&ctx);
    }
    let fresh = app
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .trend(app.bench.take.average_s);
    assert_eq!(
        app.bench.results.trend[..app.bench.results.trend.len() - 1],
        fresh[..]
    );
    assert_eq!(app.bench.results.trend.last(), Some(&late));
    let _ = std::fs::remove_dir_all(&base);
}

/// Worked out again while listening (a new Average Over, say), the run
/// is sparse up to then and dense since. Its average spacing looks fine
/// enough, but the strip still draws the stretch before rather than leave
/// it blank until a small scroll fills it (a 58 h Quick Listen, 12 Nov).
#[test]
fn a_run_read_again_while_listening_leaves_no_blank_on_the_strip() {
    let mut app = synthetic(80.0, 20.0);
    // One reading every 18 s up to 50 s (a long take's run is sparser
    // still), every reading read live since.
    let sparse: Vec<TrendPoint> = [7.0, 25.0, 43.0]
        .iter()
        .filter_map(|&t| app.bench.results.trend.iter().find(|p| p.t >= t).copied())
        .collect();
    app.bench.results.trend.retain(|p| p.t >= 50.0);
    app.bench.results.trend.splice(0..0, sparse);
    let (pts, _) = app.strip_trend(15.0, 80.0, app.bench.take.average_s);
    let drawn = |a: f64, b: f64| {
        pts.iter()
            .filter(|p| p.t >= a && p.t < b && p.rate_s_per_day.is_some())
            .count()
    };
    assert!(
        drawn(20.0, 48.0) >= 40,
        "{} readings before 48 s",
        drawn(20.0, 48.0)
    );
    assert!(drawn(50.0, 80.0) >= 40);
    // The run read live throughout serves as it is, the window reaching
    // past the take's ends too.
    let mut app = synthetic(80.0, 20.0);
    let _ = app.strip_trend(15.0, 80.0, app.bench.take.average_s);
    assert!(app.bench.results.strip_points.is_none());
    let _ = app.strip_trend(-20.0, 100.0, app.bench.take.average_s);
    assert!(app.bench.results.strip_points.is_none());
    // At half-second steps the line is a second: a hole just under it
    // serves, one just over is worked out afresh.
    let live = app.bench.results.trend.clone();
    for (hole, fresh) in [(0.95, false), (1.05, true)] {
        let mut trend = live.clone();
        let i = trend.iter().position(|p| p.t >= 60.0).unwrap();
        trend.remove(i);
        trend[i].t = trend[i - 1].t + hole;
        app.bench.results.trend = trend;
        app.bench.results.strip_points = None;
        let _ = app.strip_trend(15.0, 80.0, app.bench.take.average_s);
        assert_eq!(
            app.bench.results.strip_points.is_some(),
            fresh,
            "a hole of {hole} s"
        );
    }
}

/// A Positions Test reads nothing while the watch settles after each
/// move, so the run read live has a gap there. That is no hole for the
/// strip to fill: it draws the run as it is, rather than work its own
/// readings out on every frame of a live take in Fit (#1937).
#[test]
fn a_settling_leaves_the_strip_drawing_the_run_read_live() {
    let mut app = synthetic(80.0, 20.0);
    app.bench
        .results
        .trend
        .retain(|p| !(40.0..55.0).contains(&p.t));
    let _ = app.strip_trend(-5.0, 80.0, app.bench.take.average_s);
    assert!(
        app.bench.results.strip_points.is_some(),
        "a gap with no settling"
    );
    app.bench.results.strip_points = None;
    app.bench.session.load(
        &[(0.0, Position::DialUp), (40.0, Position::DialDown)],
        &[(40.0, 55.0)],
    );
    let _ = app.strip_trend(-5.0, 80.0, app.bench.take.average_s);
    assert!(
        app.bench.results.strip_points.is_none(),
        "a settling taken for a hole"
    );
}

/// In Fit the strip's window grows with the take on every frame. The
/// readings it works out for itself stay where they were as it does,
/// rather than move a little each frame and make the lines dance
/// (#1937); and there are a few hundred of them at any length.
#[test]
fn the_strips_own_readings_stay_put_as_fit_grows() {
    for span in [35.0, 199.0, 201.0, 1000.0, 7200.0, 86_400.0, 3e6] {
        let n = span / strip_step(span);
        assert!(
            (200.0..=400.0).contains(&n) || strip_step(span) == 0.5,
            "{span}: {n}"
        );
        assert_eq!((strip_step(span) / 0.5).log2().fract(), 0.0, "{span}");
    }
    let mut app = synthetic(260.0, 20.0);
    // As sparse as a long take's run opened whole, so the strip works
    // out its own.
    app.bench.results.trend = app
        .bench
        .results
        .trend
        .iter()
        .step_by(14)
        .copied()
        .collect();
    let times = |pts: &[TrendPoint]| pts.iter().map(|p| p.t.to_bits()).collect::<Vec<_>>();
    let (a, step) = app.strip_trend(-5.0, 250.0, app.bench.take.average_s);
    let (b, again) = app.strip_trend(-5.0, 250.4, app.bench.take.average_s);
    assert_eq!(step, again);
    assert!(a.len() > 200, "{} readings", a.len());
    assert_eq!(times(&a), times(&b[..a.len()]));
    assert_eq!(a, b[..a.len()]);
}

/// Recent is the six calibres the app was last set to, by a menu pick,
/// a watch opened or a take saved: the latest first, none twice, kept
/// across restarts.
#[test]
fn recent_follows_what_the_app_was_set_to() {
    let names: Vec<String> = timegrapher_core::calibres::all()
        .iter()
        .take(8)
        .map(|c| c.calibre.clone())
        .collect();
    let (mut app, base) = save_failure_fixture("recent");
    // Menu picks: the latest first.
    for n in &names[..3] {
        app.set_calibre(n.clone());
    }
    assert_eq!(
        app.cal
            .recent
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [names[2].as_str(), names[1].as_str(), names[0].as_str()]
    );
    // Set again to a calibre already there: it moves to the front, once.
    app.set_calibre(names[0].clone());
    assert_eq!(
        app.cal
            .recent
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [names[0].as_str(), names[2].as_str(), names[1].as_str()]
    );
    app.set_calibre(names[0].clone());
    assert_eq!(
        app.cal
            .recent
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [names[0].as_str(), names[2].as_str(), names[1].as_str()]
    );
    // A watch opened sets its calibre.
    let mut w = library::Watch::new("Bench");
    w.calibre = Some(names[3].clone());
    app.apply_watch(&w);
    assert_eq!(app.cal.recent[0], names[3]);
    // A take saved puts its calibre first, though nothing else set it.
    app.cal.recent.retain(|r| r != names[3].as_str());
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    assert_eq!(app.cal.recent[0], names[3]);
    // Six at most, the oldest going first; Not Set is never one.
    for n in &names[4..] {
        app.set_calibre(n.clone());
    }
    app.set_calibre(String::new());
    assert_eq!(app.cal.recent.len(), calibre_ui::RECENT);
    assert_eq!(
        app.cal
            .recent
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            names[7].as_str(),
            names[6].as_str(),
            names[5].as_str(),
            names[4].as_str(),
            names[3].as_str(),
            names[0].as_str()
        ]
    );
    // Kept across restarts, with the Settings category last left on.
    app.settings_last = Tab::Calibres;
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(app.settings());
    assert_eq!(again.cal.recent, app.cal.recent);
    assert_eq!(again.settings_last, Tab::Calibres);
    app.new_session();
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn a_take_saved_under_a_former_calibre_name_picks_the_new_one() {
    let c = timegrapher_core::calibres::all()
        .iter()
        .find(|c| !c.former_names.is_empty())
        .expect("a renamed calibre in the table");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_calibre(c.former_names[0].clone());
    assert_eq!(app.bench.take.calibre, c.calibre);
    assert_eq!(app.cal.recent.first(), Some(&c.calibre));
}

/// The kept clock reads at the clock's place, 0.1 ppm, as the timed one
/// beside it does, and so does how far apart the two are (#1271, #1470).
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn a_kept_clocks_decimals_follow_its_plus_minus() {
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let kept = clockstore::DeviceClock {
        device: "Test Mic".into(),
        id: None,
        port: None,
        ppm: 0.84,
        ppm_sd: Some(0.06),
        span_s: 1200.0,
        measured_utc: "2026-10-12T20:00:00Z".into(),
        source: "measure".into(),
    };
    let words = app.clock_words(None, Some(&kept));
    assert_eq!(words.value, "0.8 ppm fast");
    assert!(words.hint.contains("runs 0.8 ppm fast ("), "{}", words.hint);
    let mut timed = timegrapher_core::clock::ClockFit::fixed(1.2, 1200.0);
    timed.ppm_sd = 0.05;
    let words = app.clock_words(Some(&timed), Some(&kept));
    assert_eq!(words.value, "1.2 ppm fast");
    assert!(
        words.hint.contains("runs 0.8 ppm fast, kept 2026-10-12")
            && words
                .hint
                .contains("This timing is 0.4 ppm from it, less than 0.1 seconds per day"),
        "{}",
        words.hint
    );
    // One typed in has no ±: it reads at the clock's base.
    let typed = clockstore::DeviceClock {
        ppm_sd: None,
        ppm: -12.34,
        ..kept
    };
    assert_eq!(app.clock_words(None, Some(&typed)).value, "12.3 ppm slow");
}

/// The strip's width reads as typed (250, ±250 ms, ±2 s, 1,5 s) and as
/// its field shows it, whatever the case; what isn't a number reads as
/// nothing.
#[test]
fn the_strip_width_reads_as_typed_or_as_shown() {
    assert_eq!(parse_width("250"), Some(250.0));
    assert_eq!(parse_width(" ±250 ms "), Some(250.0));
    assert_eq!(parse_width("±250 MS"), Some(250.0));
    assert_eq!(parse_width("±2 s"), Some(2000.0));
    assert_eq!(parse_width(" ±2 s "), Some(2000.0));
    assert_eq!(parse_width("2S"), Some(2000.0));
    assert_eq!(parse_width("1,5 s"), Some(1500.0));
    assert_eq!(parse_width("wide"), None);
    for ms in [0.5, 250.0, 2000.0, 60_000.0] {
        assert_eq!(parse_width(&width_label(ms)), Some(ms), "{ms}");
    }
}

/// Stop With No Beat (#1934): on at 10 min to begin with, kept across
/// launches, the minutes kept from 10 to 60; its row's caption follows
/// the switch and names the minutes used, each string whole.
#[test]
fn stop_with_no_beat_is_on_at_ten_minutes_and_kept_from_ten_to_sixty() {
    let s = Settings::default();
    assert!(s.no_beat_stop);
    assert_eq!(s.no_beat_stop_min, 10);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(app.no_beat_stop);
    assert_eq!(app.no_beat_stop_min, 10);
    for (asked, kept) in [(5, 10), (10, 10), (25, 25), (60, 60), (90, 60)] {
        app.apply_settings(Settings {
            no_beat_stop: false,
            no_beat_stop_min: asked,
            ..Settings::default()
        });
        assert!(!app.settings().no_beat_stop);
        assert_eq!(app.settings().no_beat_stop_min, kept, "{asked}");
        let (_, caption) = super::settings_pane::no_beat_words(true, asked);
        assert_eq!(
            caption,
            format!("Stops {kept} min after the last beat heard.")
        );
    }
    let (hint, off) = super::settings_pane::no_beat_words(false, 10);
    assert_eq!(off, "Off: listening goes on until you press Stop.");
    assert_eq!(
        hint,
        "Stop listening by itself once no beat has been heard for this long, as Stop would, so \
         a take left running after the watch stops doesn't record hours of nothing. Never \
         before a first beat. From 10 to 60 min. Positions and Power Reserve Tests keep their \
         own rules."
    );
    // Drawn in Settings > General > Listening, its caption following the
    // switch.
    let ctx = themed();
    let draw = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(tall(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.general_settings(ui));
            }));
        }
        painted_at(&out.unwrap())
    };
    let says = |drawn: &[(String, egui::Pos2)], t: &str| drawn.iter().any(|(s, _)| s == t);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let on = "Stops 10 min after the last beat heard.";
    let drawn = draw(&mut app);
    assert!(says(&drawn, "Stop With No Beat"), "{drawn:?}");
    assert!(says(&drawn, on) && !says(&drawn, &off), "{drawn:?}");
    app.no_beat_stop = false;
    let drawn = draw(&mut app);
    assert!(says(&drawn, &off) && !says(&drawn, on), "{drawn:?}");
}

/// Stop With No Beat watches only a take listening to the microphone:
/// never a Power Reserve Test or a Positions Test, set at 10 or 60
/// (#1934); a long take's run read as a Power Reserve run is watched.
#[test]
fn stop_with_no_beat_leaves_the_tests_to_their_own_rules() {
    let base = std::env::temp_dir().join(format!("tg-app-nobeat-tests-{}", std::process::id()));
    for min in [10, 60] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.no_beat_stop_min = min;
        app.bench.session.listen();
        let _tx = super::tests::queued_capture(&mut app, &base);
        assert!(app.no_beat_applies(), "a plain take listening");
        app.no_beat_stop = false;
        assert!(!app.no_beat_applies(), "switched off");
        app.no_beat_stop = true;
        let mut long = reserve::Test::new(Position::DialUp, true, String::new(), 0.0);
        long.results = reserve::finished_run(7).results.map(|mut r| {
            r.source = power_reserve::Source::LongTake;
            r
        });
        app.bench.test.reserve = Some(long);
        assert!(app.no_beat_applies(), "a long take's run read as one");
        app.bench.test.reserve = Some(reserve::Test::new(
            Position::DialUp,
            true,
            String::new(),
            0.0,
        ));
        assert!(!app.no_beat_applies(), "a Power Reserve Test, at {min}");
        app.bench.test.reserve = None;
        app.bench.test.positions_take = true;
        assert!(!app.no_beat_applies(), "a Positions Test, at {min}");
        app.bench.test.positions_take = false;
        app.bench.recording.capture.as_mut().unwrap().is_file = true;
        assert!(!app.no_beat_applies(), "a file played through");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The Positions Test's positions are kept in the settings, the six where
/// they keep none or this build can't read them, every other setting
/// kept (#3705; Felix 45 on #3091).
#[test]
fn the_tests_positions_are_kept_in_the_settings() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.bench.test.test_positions, RunDownPositions::CycleSix);
    let two = RunDownPositions::Chosen(vec!["CB".into(), "10H30".into()]);
    app.bench.test.test_positions = two.clone();
    app.bench.test.ten_positions = true;
    let mut json = serde_json::to_value(app.settings()).unwrap();
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(serde_json::from_value(json.clone()).unwrap());
    assert_eq!(back.bench.test.test_positions, two);
    json["test_positions"] = serde_json::json!({"from-a-later-build": 3});
    back.apply_settings(serde_json::from_value(json.clone()).unwrap());
    assert_eq!(back.bench.test.test_positions, RunDownPositions::CycleSix);
    assert!(back.bench.test.ten_positions, "the rest kept");
    json.as_object_mut().unwrap().remove("test_positions");
    back.bench.test.test_positions = two;
    back.apply_settings(serde_json::from_value(json).unwrap());
    assert_eq!(back.bench.test.test_positions, RunDownPositions::CycleSix);
}

/// Settings at Calibres is wide, the calibre beside the table and a
/// Jewels column, from a 1600-wide window, and not at 1599 (#3240).
#[test]
fn calibres_is_wide_from_a_1600_window() {
    let wide = |w: f32| {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_settings(Tab::Calibres);
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut all = String::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, 1000.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.settings_window(ctx));
            all = format!("{:?}", out.shapes);
        }
        all.contains("Jewels")
    };
    assert!(wide(1600.0));
    assert!(!wide(1599.0));
}

/// The app keeps its settings in its own file too, and opens on them with
/// nothing in eframe's; where none could be read it says so (#4001).
#[test]
fn the_apps_own_settings_file_is_kept_and_opened() {
    use bench_layout_tests::Kept;
    let dir = std::env::temp_dir().join(format!("otg-own-settings-{}", std::process::id()));
    let file = dir.join("settings.json");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.settings_file = Some(file.clone());
    app.bench.test.ten_positions = true;
    eframe::App::save(&mut app, &mut Kept(None));
    let kept = crate::settings_file::open(Some(&Kept(None)), Some(file.clone()), None);
    let back = TimegrapherApp::opened(None, kept);
    assert!(back.bench.test.ten_positions && back.settings_unread.is_none());
    assert_eq!(back.settings_file, Some(file.clone()));
    std::fs::write(&file, "").unwrap();
    let kept = crate::settings_file::open(Some(&Kept(None)), Some(file), None);
    let mut back = TimegrapherApp::opened(None, kept);
    // Said before Set Up the Microphone asks, which waits for OK.
    (back.setup_sheet, back.setup_tried) = (true, true);
    let ctx = themed();
    let mut drawn = |keys: Vec<egui::Event>| {
        let input = egui::RawInput {
            events: keys,
            ..screen()
        };
        let mut frame = eframe::Frame::_new_kittest();
        let out = ctx.run(input, |ctx| eframe::App::update(&mut back, ctx, &mut frame));
        let texts: Vec<String> = painted_at(&out).into_iter().map(|(t, _)| t).collect();
        texts.join("|")
    };
    drawn(Vec::new());
    let said = drawn(Vec::new());
    assert!(said.contains("Your settings couldn't be read"), "{said}");
    assert!(said.contains("settings unread "), "{said}");
    assert!(!said.contains("Set Up the Microphone"), "{said}");
    drawn(vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    drawn(Vec::new());
    let after = drawn(Vec::new());
    assert!(!after.contains("couldn't be read"), "{after}");
    assert!(after.contains("Set Up the Microphone"), "{after}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// While the settings can't be saved the status bar says so, and why once
/// clicked; it goes with the first save that works (#4057).
#[test]
fn settings_that_cannot_be_saved_are_said_until_they_are() {
    use bench_layout_tests::Kept;
    let dir = std::env::temp_dir().join(format!("otg-refused-settings-{}", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    std::fs::write(&dir, "in its folder's place").unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.settings_file = Some(dir.join("settings.json"));
    let ctx = themed();
    let bar = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput { events, ..screen() };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.status_notices(ui));
        });
        painted_at(&out)
    };
    let chip = "Settings Not Saved…";
    let shown = |drawn: &[(String, egui::Pos2)], s: &str| drawn.iter().any(|(t, _)| t.contains(s));
    assert!(!shown(&bar(&mut app, Vec::new()), chip));
    eframe::App::save(&mut app, &mut Kept(None));
    let drawn = bar(&mut app, Vec::new());
    let pos = drawn.iter().find(|(t, _)| t == chip).expect("said").1 + Vec2::splat(4.0);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    bar(
        &mut app,
        vec![egui::Event::PointerMoved(pos), button(true), button(false)],
    );
    bar(&mut app, Vec::new());
    let drawn = bar(&mut app, Vec::new());
    assert!(
        shown(&drawn, "may be missing at the next start"),
        "{drawn:?}"
    );
    std::fs::remove_file(&dir).unwrap();
    eframe::App::save(&mut app, &mut Kept(None));
    assert!(!shown(&bar(&mut app, Vec::new()), chip), "saved since");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The app open twice: what each copy changed is there at the next start,
/// whichever quits last (#4027).
#[test]
fn two_copies_of_the_app_keep_each_others_settings() {
    use bench_layout_tests::Kept;
    let dir = std::env::temp_dir().join(format!("otg-two-copies-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("settings.json");
    let opened = || {
        let kept = crate::settings_file::open(Some(&Kept(None)), Some(file.clone()), None);
        TimegrapherApp::opened(None, kept)
    };
    eframe::App::save(&mut opened(), &mut Kept(None));
    let (mut one, mut two) = (opened(), opened());
    one.add_station();
    eframe::App::save(&mut one, &mut Kept(None));
    two.no_beat_stop_min = 17;
    for app in [&mut two, &mut one] {
        eframe::App::save(app, &mut Kept(None));
    }
    let next = opened();
    assert_eq!((next.stations.len(), next.no_beat_stop_min), (2, 17));
    // Nor does a copy's next save put back what the other changed: what a
    // save took in from the file is no change of its own (Vernon 421 on
    // #4555).
    one.no_beat_stop_min = 23;
    eframe::App::save(&mut one, &mut Kept(None));
    eframe::App::save(&mut two, &mut Kept(None));
    let next = opened();
    assert_eq!((next.stations.len(), next.no_beat_stop_min), (2, 23));
    let _ = std::fs::remove_dir_all(&dir);
}

/// #4036: the Watches folder moved, a station added or removed, or
/// Settings closed is saved with that frame, not with the first one drawn
/// 30 s on; a frame that changes none of them saves nothing.
#[test]
fn a_moved_watches_folder_or_a_new_station_is_saved_at_once() {
    use bench_layout_tests::Kept;
    /// Holds what it was given, and gives back only what is flushed.
    struct Disk(Kept, Kept);
    impl eframe::Storage for Disk {
        fn get_string(&self, key: &str) -> Option<String> {
            self.1.get_string(key)
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.set_string(key, value);
        }
        fn flush(&mut self) {
            self.1 = Kept(self.0 .0.clone());
        }
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut saved = |change: fn(&mut TimegrapherApp)| -> Option<Settings> {
        change(&mut app);
        let mut disk = Disk(Kept(None), Kept(None));
        app.save_settings_that_cannot_wait(Some(&mut disk));
        crate::settings::load(&disk)
    };
    assert!(saved(|_| {}).is_none(), "the first frame");
    let moved = saved(|a| a.library_dir = Some("/moved/Watches".into())).unwrap();
    assert_eq!(moved.library, Some("/moved/Watches".into()));
    assert_eq!(saved(|a| a.add_station()).unwrap().stations.len(), 2);
    // One station alone is kept without a list, as v1.2 reads it.
    assert!(saved(|a| a.remove_station(1)).unwrap().stations.is_empty());
    assert!(saved(|a| a.settings_tab = Some(a.settings_last)).is_none());
    assert!(saved(|_| {}).is_none(), "Settings open");
    assert!(saved(|a| a.settings_tab = None).is_some());
    assert!(saved(|_| {}).is_none());
    // Each frame of the window looks. (eframe gives a test's frame no
    // storage, so what is saved is asked of the look itself, above.)
    app.settings_were = None;
    super::keep_tests::one_window_frame(&mut app);
    assert!(app.settings_were.is_some());
}

/// A key goes to the window on top and to nothing behind it (#4230):
/// Return in Settings, opened over Edit Watch, neither saves nor closes
/// the form, and a menu's shortcut runs nothing behind a sheet.
#[test]
fn a_key_never_reaches_the_window_behind_the_one_on_top() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    (app.setup_sheet, app.setup_tried) = (false, true);
    let ctx = themed();
    let run = |app: &mut TimegrapherApp, key: Option<(egui::Key, egui::Modifiers)>| {
        let input = egui::RawInput {
            events: key
                .map(|(key, modifiers)| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                })
                .into_iter()
                .collect(),
            modifiers: key.map_or(egui::Modifiers::NONE, |k| k.1),
            ..screen()
        };
        let mut frame = eframe::Frame::_new_kittest();
        ctx.run(input, |ctx| eframe::App::update(app, ctx, &mut frame))
    };
    let enter = Some((egui::Key::Enter, egui::Modifiers::NONE));
    let watches = Some((egui::Key::Num2, egui::Modifiers::COMMAND));
    // Nothing can be saved here: a Save asked for leaves its error.
    app.watches_view.watch_form = Some(watches::Form {
        watch: library::Watch::new("Reverso"),
        new: true,
        error: None,
    });
    let saved = |app: &TimegrapherApp| match &app.watches_view.watch_form {
        Some(f) => f.error.is_some(),
        None => true,
    };
    run(&mut app, None);
    run(&mut app, None);
    app.open_settings(app.settings_last);
    for _ in 0..3 {
        run(&mut app, None);
    }
    run(&mut app, enter);
    run(&mut app, None);
    assert!(app.settings_tab.is_some(), "Settings stays");
    assert!(!saved(&app), "Return in Settings saved the form behind it");
    app.settings_tab = None;
    run(&mut app, None);
    run(&mut app, None);
    let view = app.watches_view.view;
    assert!(view == View::Bench);
    run(&mut app, watches);
    assert!(app.watches_view.view == view, "the view behind changed");
    let quit = Some((egui::Key::Q, egui::Modifiers::COMMAND));
    let asked = run(&mut app, quit).viewport_output;
    let closes = |v: &egui::ViewportOutput| v.commands.contains(&egui::ViewportCommand::Close);
    assert!(asked.values().any(closes), "Quit works everywhere");
    run(&mut app, enter);
    assert!(saved(&app), "Return on the form itself is Save");
    app.watches_view.watch_form = None;
    run(&mut app, None);
    run(&mut app, None);
    run(&mut app, watches);
    assert!(app.watches_view.view == View::Watches, "nothing on top");
}

/// A beat rate typed on the Calibre card and not entered is kept when a
/// sheet opens over it, as when anywhere else is clicked (Felix 91 on
/// #4251).
#[test]
fn a_beat_rate_typed_is_kept_when_a_sheet_opens_over_it() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    (app.setup_sheet, app.setup_tried) = (false, true);
    let ctx = themed();
    let run = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput { events, ..screen() };
        let mut frame = eframe::Frame::_new_kittest();
        let _ = ctx.run(input, |ctx| eframe::App::update(app, ctx, &mut frame));
    };
    run(&mut app, vec![]);
    ctx.memory_mut(|m| m.request_focus(crate::fields::bph_field_id("bph")));
    run(&mut app, vec![]);
    run(&mut app, vec![]);
    run(&mut app, vec![egui::Event::Text("21600".into())]);
    assert_eq!(app.bench.take.bph, None, "not entered yet");
    app.setup_sheet = true;
    for _ in 0..3 {
        run(&mut app, vec![]);
    }
    assert_eq!(app.bench.take.bph, Some(21_600));
    assert!(!ctx.wants_keyboard_input(), "typing goes on behind");
}

/// #4507: a setting another copy saves while this one is starting stays,
/// where this one changed nothing.
#[test]
fn a_setting_saved_while_a_copy_starts_stays() {
    use crate::settings_file::{open, save};
    use bench_layout_tests::Kept;
    let dir = std::env::temp_dir().join(format!("otg-starting-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let f = dir.join("settings.json");
    let mut disk = Kept(None);
    let mut s = Settings {
        no_beat_stop_min: 10,
        ..Settings::default()
    };
    save(&mut disk, Some(&f), &s).unwrap();
    let starting = open(None, Some(f.clone()), None);
    s.no_beat_stop_min = 60;
    save(&mut disk, Some(&f), &s).unwrap();
    let mut app = TimegrapherApp::opened(None, starting);
    eframe::App::save(&mut app, &mut disk);
    let kept = open(None, Some(f.clone()), None).settings.unwrap();
    assert_eq!(kept.no_beat_stop_min, 60);
    // Opened on newer ones than the file's, those are this copy's change.
    let mut newer = open(None, Some(f.clone()), None);
    newer.settings.as_mut().unwrap().no_beat_stop_min = 20;
    let mut app = TimegrapherApp::opened(None, newer);
    eframe::App::save(&mut app, &mut disk);
    let kept = open(None, Some(f), None).settings.unwrap();
    assert_eq!(kept.no_beat_stop_min, 20);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #4506: coming back to the window reads the calibres again: one another
/// copy renamed meanwhile has its new name. A field being typed in isn't
/// taken away: they wait for its change.
#[test]
fn calibres_changed_in_another_copy_show_on_coming_back() {
    let dir = std::env::temp_dir().join(format!("otg-cal-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let open = || calibre_ui::Calibres::open(Some(dir.join("calibres.json")));
    let mut other = open().user;
    other.put_custom(calibre_ui::custom("Grandad", []));
    other.save(&dir.join("calibres.json")).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.cal = open();
    let there = |app: &TimegrapherApp, name: &str| app.cal.find(name).is_some();
    other.rename_custom("Grandad", "New Name");
    other.save(&dir.join("calibres.json")).unwrap();
    let mut frame = |events: Vec<egui::Event>, typing: bool| {
        let ctx = egui::Context::default();
        if typing {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("a field")));
        }
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            // The field, there while it is typed in.
            ctx.memory_mut(|m| {
                m.interested_in_focus(egui::Id::new("a field"), egui::LayerId::background())
            });
            app.reread_library_on_focus(ctx);
        });
        (there(&app, "Grandad"), there(&app, "New Name"))
    };
    let back = vec![egui::Event::WindowFocused(true)];
    assert_eq!(frame(vec![], false), (true, false));
    assert_eq!(frame(back.clone(), true), (true, false), "a field typed in");
    assert_eq!(frame(back, false), (false, true));
    let _ = std::fs::remove_dir_all(&dir);
}
