//! The Watches view and the watch line: the list beside the watch, the
//! line's menu, picking a watch over a take, and the card's fields.

use super::readouts::take_limits;
use super::tests::{hear_all, painted_text, screen, synthetic, themed};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// The Watches view is the Watches view's toolbar and content, moved
/// whole: everything the pane drew, the view draws, and the view adds
/// only the window's own frame (the menus, the mode switch and the
/// status bar). The pane icons and the readings cards are the Bench's
/// and don't show.
/// The Watches view per its design: in a wide window the list sits
/// beside the watch, whose side stops at about 1100 pt, with Takes
/// straight after New Take and Details and Photos after them; in a
/// narrow one the watch shows alone, with ‹ All Watches back to the
/// list.
#[test]
fn the_watches_view_puts_the_list_beside_the_watch_when_wide() {
    let base = std::env::temp_dir().join(format!("tg-app-wv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.join("Timegrapher Data")));
    for name in ["Rolex", "Pepsi"] {
        let mut w = library::Watch::new(name);
        w.notes = Some(String::new());
        app.watches_view.watch_form = Some(watches::Form {
            watch: w,
            new: true,
            error: None,
        });
        app.save_watch_form();
    }
    assert_eq!(
        app.open_watch().map(|e| e.watch.name.as_str()),
        Some("Pepsi")
    );
    let ctx = themed();
    let tops = |app: &mut TimegrapherApp, w: f32| {
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 900.0),
            )),
            ..Default::default()
        };
        let mut at: Vec<(String, egui::Rect)> = Vec::new();
        for _ in 0..3 {
            let out = ctx.run(input(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::Watch);
                    app.watch_pane(ui);
                });
            });
            at = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_string(), c.shape.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect();
        }
        at
    };
    let find =
        |at: &[(String, egui::Rect)], t: &str| at.iter().find(|(s, _)| s == t).map(|(_, r)| *r);
    let wide = tops(&mut app, 2560.0);
    for t in [
        "Rolex",
        "Pepsi",
        "New Take",
        "Takes",
        "Customer",
        "Edit Fields…",
        "Notes on This Watch",
        "Photos",
        "Edit…",
        "Add Photos…",
    ] {
        assert!(find(&wide, t).is_some(), "{t} not drawn: {wide:?}");
    }
    assert!(find(&wide, "All Watches").is_none());
    // The list, then the watch's details, then its takes (#4833).
    let (x, y) = (
        |t: &str| find(&wide, t).unwrap().left(),
        |t: &str| find(&wide, t).unwrap().top(),
    );
    assert!(y("Customer") < y("Notes on This Watch") && y("Notes on This Watch") < y("Photos"));
    assert!(y("New Take") < y("Takes"));
    assert!(x("Rolex") < x("Customer") && x("Customer") < x("New Take"));
    let details = find(&wide, "Add Photos…").unwrap().right();
    assert!(details < x("New Take"), "the details reach {details}");
    // Below the toolbar, whose ? is at the window's right.
    let page = wide.iter().filter(|(_, at)| at.top() > y("Edit…") - 30.0);
    let right = page.map(|(_, at)| at.right()).fold(0.0, f32::max);
    assert!(
        right <= WATCH_LIST_W + WATCH_DETAILS_W + 42.0 + WATCH_SIDE_MAX + 25.0 + TAKE_NOTE_MAX,
        "the watch's side reaches {right}"
    );
    // Added long ago, not just now, which opens it on its details.
    app.watches_view.side = None;
    let narrow = tops(&mut app, 800.0);
    assert!(
        find(&narrow, "Rolex").is_none(),
        "the list is hidden: {narrow:?}"
    );
    assert!(find(&narrow, "New Take").is_some());
    assert!(
        theme::tools_drawn(&ctx)
            .iter()
            .any(|k| k.contains("All Watches")),
        "{:?}",
        theme::tools_drawn(&ctx)
    );
    // Nothing on the Bench: New Take and Open are free.
    assert_eq!(app.watches_busy(), None);
    assert!(find(&wide, "Stop the take on the Bench first.").is_none());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_watches_view_is_the_watches_content_in_the_whole_window() {
    let base = std::env::temp_dir().join(format!("tg-app-view-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.join("Timegrapher Data")));
    let mut w = library::Watch::new("Pepsi");
    w.notes = Some(String::new());
    app.watches_view.watch_form = Some(watches::Form {
        watch: w,
        new: true,
        error: None,
    });
    app.save_watch_form();
    let ctx = themed();
    let wide = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(2560.0, 1440.0),
        )),
        ..Default::default()
    };
    let lines = |t: String| -> std::collections::BTreeSet<String> {
        t.lines().map(str::to_string).collect()
    };
    for listed in [false, true] {
        if listed {
            app.watches_view.list_for = Some(watches_view::Picked {
                watch: app.watches_view.watch_open.clone(),
                unsorted: false,
            });
        }
        let mut content = String::new();
        for _ in 0..3 {
            content = painted_text(&ctx.run(wide(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::Watch);
                    app.watch_pane(ui);
                });
            }));
        }
        let mut status = String::new();
        for _ in 0..2 {
            status = painted_text(&ctx.run(wide(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.status_bar(ui));
            }));
        }
        app.watches_view.view = View::Watches;
        let mut window = String::new();
        for _ in 0..3 {
            window = painted_text(&ctx.run(wide(), |ctx| app.panels(ctx)));
        }
        let (content, status, window) = (lines(content), lines(status), lines(window));
        let missing: Vec<_> = content.difference(&window).collect();
        assert!(missing.is_empty(), "lost {missing:?}");
        let frame: std::collections::BTreeSet<String> =
            ["File", "Edit", "View", "Watches", "Help", "Station 1", "+"]
                .map(str::to_string)
                .into_iter()
                .chain(status)
                .collect();
        let added: Vec<_> = window
            .difference(&content)
            .filter(|t| !frame.contains(*t))
            .collect();
        assert!(added.is_empty(), "added {added:?}");
        assert!(!window.contains("Analysis"), "pane icons shown");
        assert!(!window.contains("Average Over"), "cards shown");
        assert_eq!(app.watches_view.view, View::Watches, "the view stays put");
        app.watches_view.view = View::Bench;
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Find in Watches… shows the Watches view's list with the search
/// field ready to type in, what it held selected so typing replaces
/// it.
#[test]
fn find_in_watches_readies_the_search() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    app.watches_view.watch_search = "Pepsi".into();
    app.find_in_watches();
    assert_eq!(app.watches_view.view, View::Watches);
    assert!(app.list_shown());
    for _ in 0..2 {
        let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    }
    assert!(!app.watches_view.watch_search_focus);
    assert!(ctx.wants_keyboard_input(), "search field focused");
    let typed = egui::RawInput {
        events: vec![egui::Event::Text("S".into())],
        ..screen()
    };
    let _ = ctx.run(typed, |ctx| app.panels(ctx));
    assert_eq!(
        app.watches_view.watch_search, "S",
        "the old search was selected"
    );
}

impl TimegrapherApp {
    /// The lift angle and the beat rate on the Calibre card saved to its
    /// watch, as picking each there does.
    pub(super) fn save_card_to_watch(&mut self) {
        let (lift, bph) = (self.bench.take.lift_deg, self.bench.take.bph);
        self.save_to_watch(|w| (w.lift, w.bph) = (Some(lift), bph));
    }
}

/// A library in a folder of its own holding these watches, the first
/// with `calibre`, for the Watch line's tests.
fn line_app(tag: &str, names: &[&str], calibre: Option<&str>) -> (TimegrapherApp, PathBuf) {
    let base = std::env::temp_dir().join(format!("tg-app-line-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.join("Timegrapher Data")));
    for (i, name) in names.iter().enumerate() {
        let mut w = library::Watch::new(name);
        if i == 0 {
            w.calibre = calibre.map(str::to_string);
        }
        app.watches_view.watch_form = Some(watches::Form {
            watch: w,
            new: true,
            error: None,
        });
        app.save_watch_form();
    }
    // Saving a new watch picks it, on its details: start from No Watch.
    app.pick_unsorted();
    app.watches_view.side = None;
    (app, base)
}

fn watch_id(app: &TimegrapherApp, name: &str) -> String {
    match &app.library {
        Ok(Some(l)) => l
            .watches
            .iter()
            .find(|e| e.watch.name == name)
            .unwrap()
            .watch
            .id
            .clone(),
        _ => panic!("no library"),
    }
}

/// A watch clicked in the list, or added there with New Watch…, over a
/// Quick Listen still listening only shows its page (#3489, Hugh 211):
/// nothing is filed in it, asked or refused, and the Quick Listen goes
/// on, named as one. New Watch… from the Calibre card's title, and Keep
/// in a Watch, keep it in the watch, and it goes on (#2107). With nothing
/// listening, the watch is picked.
#[test]
fn a_watch_picked_or_added_over_a_quick_listen_keeps_it_listening() {
    let (mut app, base) = line_app("list-pick", &["Pepsi", "Seiko"], None);
    let pepsi = watch_id(&app, "Pepsi");
    let seiko = watch_id(&app, "Seiko");
    app.list_pick(pepsi.clone());
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    app.pick_unsorted();
    // A Quick Listen listening, with 30 s of sound not saved.
    let listen = |app: &mut TimegrapherApp, dir: &str| {
        assert!(app.quick_listen_ready(true));
        app.bench.session.listen();
        let tx = super::tests::queued_capture(app, &base);
        let info = app.info("Quick", 48000, 16);
        let mut r = Recorder::start(&base.join(dir), info).unwrap();
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 48000 * 30],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
        app.bench.session.recorder = Some(r);
        assert!(app.running() && app.quick_unsaved() && app.line_pick_asks());
        tx
    };
    let kept_in = |app: &TimegrapherApp, name: &str| {
        assert_eq!(app.confirm, None, "nothing asked");
        assert!(app.running(), "listening goes on");
        assert!(app.bench.session.recorder.is_some(), "its sound is kept");
        assert!(!app.bench.recording.quick_listen);
        assert_eq!(app.bench.take.watch, name);
        assert_eq!(
            app.open_watch().map(|e| e.watch.name.clone()).as_deref(),
            Some(name)
        );
        assert!(!app.list_shown(), "the watch's page shows");
    };
    // Only looked at: `name`'s page, over the Quick Listen as it was.
    let shows = |app: &TimegrapherApp, name: &str| {
        let page = app.open_group().expect("a page");
        assert_eq!(page.watch.name, name);
        assert!(page.takes.is_empty(), "nothing filed in {name}");
        assert!(!app.list_shown(), "{name}'s page shows");
        assert_eq!((&app.confirm, &app.message), (&None, &None));
        assert!(app.running() && app.bench.recording.quick_listen);
        assert_eq!(app.watches_view.picked(), watches_view::Picked::UNSORTED);
        assert_eq!((app.named_watch(), app.kept_take()), (None, false));
        assert!(app.status_words().starts_with("Quick Listen · No watch"));
    };
    let form = |app: &mut TimegrapherApp, name: &str| {
        app.watches_view.watch_form = Some(watches::Form {
            watch: library::Watch::new(name),
            new: true,
            error: None,
        });
        app.save_watch_form();
    };
    let _tx = listen(&mut app, "first");
    app.list_pick(pepsi.clone());
    shows(&app, "Pepsi");
    app.list_pick(seiko.clone());
    shows(&app, "Seiko");
    form(&mut app, "Speedy");
    shows(&app, "Speedy");
    // Back to the list, its row marked; then Unsorted Takes, where the
    // Quick Listen is.
    app.watches_view.list_for = Some(app.watches_view.shown());
    assert!(app.list_shown());
    app.unsorted_clicked();
    assert!(!app.list_shown());
    assert_eq!(app.watches_view.shown(), watches_view::Picked::UNSORTED);
    // Keep in a Watch, another's page on show: that watch's take from
    // now, and its page.
    app.list_pick(seiko.clone());
    app.keep_into(&pepsi);
    kept_in(&app, "Pepsi");
    assert_eq!(app.open_group().unwrap().watch.name, "Pepsi");
    // Another watch, over the watch's take: only its page.
    app.list_pick(seiko.clone());
    assert_eq!(app.open_group().unwrap().watch.name, "Seiko");
    assert_eq!(app.message, None, "nothing refused");
    kept_in(&app, "Pepsi");
    // Its own row, from the list: its page.
    app.watches_view.list_for = Some(app.watches_view.shown());
    assert!(app.list_shown());
    app.list_pick(pepsi);
    assert!(!app.list_shown() && app.message.is_none());
    assert_eq!(app.open_group().unwrap().watch.name, "Pepsi");
    // The title's New Watch… keeps a Quick Listen in the watch added.
    app.bench.recording.capture = None;
    let _tx = listen(&mut app, "second");
    app.list_pick(seiko);
    app.bench.recording.capture = None;
    // Another Quick Listen: the list shows, not the page looked at.
    let _tx = listen(&mut app, "third");
    assert!(app.list_shown());
    app.watches_view.new_watch_on_mic = true;
    form(&mut app, "Explorer");
    kept_in(&app, "Explorer");
    app.bench.recording.capture = None;
    drop(app);
    let _ = std::fs::remove_dir_all(base);
}

/// A page looked at while a watch's take is heard stays once it stops:
/// New Take there, or a take opened there, is the watch's shown, never
/// the one's heard before (#3489).
#[test]
fn new_take_after_a_stop_is_of_the_watch_whose_page_shows() {
    let (mut app, base) = line_app("look-then-take", &["Pepsi", "Seiko"], None);
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.list_pick(pepsi.clone());
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.list_pick(seiko.clone());
    assert_eq!(app.watches_view.watch_open, Some(pepsi.clone()));
    app.bench.recording.capture = None;
    assert_eq!(app.open_group().unwrap().watch.name, "Seiko", "it stays");
    app.new_take_on(NewTake::Positions, None);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    assert_eq!(app.watches_view.watch_open, Some(seiko.clone()));
    assert_eq!(app.bench.take.watch, "Seiko");
    // A click on the watch heard, once
    // stopped, shows that one again.
    app.list_pick(pepsi.clone());
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.list_pick(seiko.clone());
    app.bench.recording.capture = None;
    app.list_pick(pepsi.clone());
    assert_eq!(app.open_group().unwrap().watch.name, "Pepsi");
    drop(app);
    let _ = std::fs::remove_dir_all(base);
}

/// The page looked at while Pepsi's take is heard is what the Watches view
/// draws (#3489): side by side its row is the one marked; narrow, the page
/// shows alone, ‹ All Watches and Find in Watches go back to the list, and
/// the same row clicked again shows it once more.
#[test]
fn the_page_looked_at_is_what_the_watches_view_draws() {
    let (mut app, base) = line_app("look-drawn", &["Pepsi", "Seiko"], None);
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.list_pick(pepsi.clone());
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.list_pick(seiko.clone());
    app.watches_view.view = View::Watches;
    let ctx = themed();
    let mut time = 0.0;
    // Each text drawn and where, and the fills behind the rows.
    let mut draw = |app: &mut TimegrapherApp, w: f32, events: Vec<egui::Event>| {
        time += 0.25;
        let input = egui::RawInput {
            time: Some(time),
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, Pane::Watch);
                app.watch_pane(ui);
            });
        });
        let (mut texts, mut fills) = (Vec::new(), Vec::new());
        for c in &out.shapes {
            match &c.shape {
                egui::Shape::Text(t) => texts.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()).center(),
                )),
                egui::Shape::Rect(r) if r.rect.height() == 40.0 => {
                    fills.push((r.rect, r.fill));
                }
                _ => {}
            }
        }
        (texts, fills)
    };
    let has = |t: &[(String, egui::Pos2)], name: &str| t.iter().any(|(s, _)| s == name);

    for _ in 0..3 {
        draw(&mut app, 1600.0, Vec::new());
    }
    let (texts, fills) = draw(&mut app, 1600.0, Vec::new());
    let marked = |name: &str| {
        let at = texts.iter().find(|(s, _)| s == name).expect(name).1;
        fills.iter().any(|(r, _)| r.contains(at))
    };
    assert!(marked("Seiko") && !marked("Pepsi"), "{fills:?}");

    for _ in 0..3 {
        draw(&mut app, 800.0, Vec::new());
    }
    let page = |t: &[(String, egui::Pos2)]| {
        has(t, "Seiko") && has(t, "New Take") && has(t, "All Watches") && !has(t, "Pepsi")
    };
    let (texts, _) = draw(&mut app, 800.0, Vec::new());
    assert!(page(&texts), "{texts:?}");
    // Its way back says nothing of Listen, which doesn't take it.
    let back = texts.iter().find(|(s, _)| s == "All Watches").unwrap().1;
    draw(&mut app, 800.0, vec![egui::Event::PointerMoved(back)]);
    let hover = "Back to the list of watches, this one marked, the search kept";
    let said = (0..8).any(|_| has(&draw(&mut app, 800.0, Vec::new()).0, hover));
    assert!(said, "{hover}");
    let button = |pressed| egui::Event::PointerButton {
        pos: back,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    draw(&mut app, 800.0, vec![button(true), button(false)]);
    assert!(app.list_shown(), "‹ All Watches");
    let (texts, _) = draw(&mut app, 800.0, Vec::new());
    assert!(has(&texts, "Pepsi") && !has(&texts, "New Take"));
    app.list_pick(seiko.clone());
    assert!(!app.list_shown(), "the same row clicked again");
    app.find_in_watches();
    assert!(app.list_shown(), "Find in Watches");
    app.list_pick(seiko);
    draw(&mut app, 800.0, Vec::new());
    assert!(page(&draw(&mut app, 800.0, Vec::new()).0));
    assert_eq!(app.watches_view.watch_open, Some(pepsi));
    // A Quick Listen, as the app starts one at launch: no watch is picked.
    let seiko = watch_id(&app, "Seiko");
    app.watches_view.pick(watches_view::Picked::UNSORTED);
    app.list_pick(seiko);
    draw(&mut app, 800.0, Vec::new());
    assert!(page(&draw(&mut app, 800.0, Vec::new()).0));
    drop(app);
    let _ = std::fs::remove_dir_all(base);
}

/// Any pick ends the page looked at (#3489): Unsorted Takes clicked once
/// the Quick Listen stopped, and a recording from outside the Watches
/// folder kept in the watch already picked (Vernon 411).
#[test]
fn a_pick_ends_the_page_looked_at() {
    let (mut app, base) = line_app("look-ends", &["Pepsi", "Seiko"], None);
    let seiko = watch_id(&app, "Seiko");
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.list_pick(seiko);
    app.bench.recording.capture = None;
    app.unsorted_clicked();
    assert_eq!(app.watches_view.shown(), watches_view::Picked::UNSORTED);
    drop(app);

    let mut app = super::tests::opened_recording(&base.join("outside"), "a take.wav", 20.0);
    app.use_library(Some(base.join("Timegrapher Data")));
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.list_pick(pepsi.clone());
    assert!(app.shown_outside_watches());
    app.watches_view.look_at(watches_view::Picked::watch(seiko));
    app.keep_into(&pepsi);
    assert_eq!(app.open_group().unwrap().watch.name, "Pepsi");
    drop(app);
    let _ = std::fs::remove_dir_all(base);
}

/// A take opened from outside the Watches folder that names its own
/// watch keeps that name on the Calibre card's title and in the status
/// bar when another watch is picked or added (#3049). One that names none
/// takes the name of the watch picked for it (#1966).
#[test]
fn a_take_from_outside_keeps_its_own_watchs_name() {
    let base = std::env::temp_dir().join(format!("tg-app-own-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for (own, named) in [("YM42", ("YM42", false)), ("", ("Pepsi", true))] {
        let root = base.join(format!("Data{own}"));
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Pepsi")).unwrap();
        let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
        drop(lib);
        let mut app = super::tests::opened_recording(&base.join("outside"), "old take.wav", 20.0);
        app.use_library(Some(root));
        app.bench.take.watch = own.into();
        app.list_pick(pepsi.clone());
        assert!(app.shown_outside_watches(), "it stays on show");
        assert_eq!(app.watches_view.watch_open, Some(pepsi));
        assert_eq!(app.named_watch(), Some((named.0.into(), named.1)));
        let status = app.status_words();
        assert!(status.contains(&format!(" · {} · ", named.0)), "{status}");
        assert!(app.watch_line_hover().contains(named.0));
        assert_eq!(app.own_watch_add(), None);
    }
    let _ = std::fs::remove_dir_all(base);
}

/// A take on show moved back to Unsorted Takes goes there with the bench:
/// it names no watch, on the card, in the status bar or in its session
/// file, and the next Listen is a Quick Listen (#3506).
#[test]
fn a_take_on_show_moved_to_unsorted_takes_names_no_watch() {
    let base = std::env::temp_dir().join(format!("tg-app-unfile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Data");
    let mut lib = library::Library::create(&root).unwrap();
    let dir = lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let take = dir.join(library::TAKES).join("a take");
    let mut app = super::tests::opened_recording(&take, "take_part01-001.wav", 20.0);
    std::fs::write(take.join(MANIFEST), "watch = \"Pepsi\"\nbph = 28800\n").unwrap();
    app.bench.keeping.opened_path = take.display().to_string();
    app.bench.take.watch = "Pepsi".into();
    app.use_library(Some(root.clone()));
    app.watches_view
        .pick_again(watches_view::Picked::watch(pepsi));
    assert_eq!(app.named_watch(), Some(("Pepsi".into(), true)));
    // One that isn't on show goes alone.
    let other = dir.join(library::TAKES).join("another");
    std::fs::create_dir_all(&other).unwrap();
    app.move_take(&other, "");
    assert!(!other.exists() && !app.watches_view.quick_defaults);
    assert_eq!(app.named_watch(), Some(("Pepsi".into(), true)));
    app.move_take(&take, "");
    let to = root
        .join(library::UNSORTED)
        .join(library::TAKES)
        .join("a take");
    assert!(to.is_dir() && !take.exists(), "{:?}", app.message);
    assert_eq!(app.take_on_show(), Some(to.clone()));
    assert_eq!(app.watches_view.shown(), watches_view::Picked::UNSORTED);
    assert_eq!(app.named_watch(), None);
    assert!(app.watches_view.quick_defaults);
    assert_eq!(
        std::fs::read_to_string(to.join(MANIFEST)).unwrap(),
        "bph = 28800\n"
    );
    assert_eq!(
        app.message.as_ref().map(|(m, _)| m.as_str()),
        Some("Moved \"a take\" to Unsorted Takes.")
    );
    // Its session file can't be read: the reason is on a line of its own
    // (Hugh 211 on PR #3607).
    std::fs::write(to.join(MANIFEST), "watch = ").unwrap();
    let why = library::unname_take(&to, None, &app.cal.user).unwrap_err();
    app.unfiled(&to, None);
    assert_eq!(
        app.message.as_ref().map(|(m, _)| m.clone()),
        Some(format!(
            "\"a take\" is in Unsorted Takes, but still names its watch\n{why}"
        ))
    );
    let _ = std::fs::remove_dir_all(base);
}

/// List Shows is in the Watches toolbar only once there is a watch: every
/// watch has the same fields to choose from (#4833), and with none the
/// list has no row to show one on.
#[test]
fn list_shows_waits_for_a_watch() {
    for watches in [&["Pepsi"][..], &[]] {
        let (mut app, base) = line_app("list-shows-one", watches, None);
        let ctx = themed();
        for _ in 0..3 {
            let _ = ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::Watch);
                });
            });
        }
        let keys: Vec<_> = (theme::tools_drawn_at(&ctx).into_iter())
            .map(|(k, _)| k)
            .collect();
        assert!(keys.iter().any(|k| k == "Watches/Sort"), "{keys:?}");
        let there = keys.iter().any(|k| k == "Watches/List Shows");
        assert_eq!(there, !watches.is_empty(), "{keys:?}");
        let _ = std::fs::remove_dir_all(base);
    }
}

/// List Shows is kept between runs. One that isn't among the fields every
/// watch has shows as the calibre, the choice still kept.
#[test]
fn list_shows_is_kept_between_runs() {
    let (mut app, base) = line_app("list-shows", &["Pepsi"], None);
    app.watches_view.watch_list_shows = Some("Strap".into());
    assert_eq!(app.list_shows(), None, "Strap isn't in the list");
    if let Ok(Some(l)) = &mut app.library {
        l.add_field("Strap").unwrap();
    }
    assert_eq!(app.list_shows(), Some("Strap"));
    app.watches_view.watch_list_shows = Some("strap".into());
    assert_eq!(app.list_shows(), Some("Strap"), "whatever its capitals");
    app.watches_view.watch_list_shows = Some("Strap".into());
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(app.settings());
    assert_eq!(
        again.watches_view.watch_list_shows.as_deref(),
        Some("Strap")
    );
    let _ = std::fs::remove_dir_all(base);
}

/// What the Watch line's menu draws, in order.
pub(super) fn line_menu(app: &mut TimegrapherApp, rates_here: bool) -> Vec<String> {
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.watch_line_menu(ui, rates_here));
        }));
    }
    text.lines().map(str::to_string).collect()
}

/// The Calibre card's title menu: No Watch (Quick Listen), then the
/// watches under Recent, the newest take first, then New Watch… and
/// Find in Watches…. Quick Listen is no longer in the Watches menu.
#[test]
fn the_watch_line_menu_offers_no_watch_the_recent_watches_new_and_find() {
    let (mut app, base) = line_app("menu", &["Alpha", "Beta", "Gamma"], None);
    if let Ok(Some(l)) = &mut app.library {
        let take = |when: &str| library::Take {
            name: when.into(),
            bytes: 0,
            audio: true,
            incomplete: false,
            started_utc: Some(when.into()),
            named_start: None,
            duration_s: None,
            positions: Vec::new(),
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        for e in &mut l.watches {
            match e.watch.name.as_str() {
                "Gamma" => e.takes.push(take("2026-10-20T10:00:00Z")),
                "Beta" => e.takes.push(take("2026-10-24T10:00:00Z")),
                _ => {}
            }
        }
    }
    let menu = line_menu(&mut app, false);
    assert_eq!(
        menu,
        [
            format!("✓ {NO_WATCH}").as_str(),
            "Recent",
            "Beta",
            "Gamma",
            "Alpha",
            "New Watch…",
            "Find in Watches…"
        ],
    );
    let ctx = themed();
    let mut watches = String::new();
    for _ in 0..2 {
        watches = painted_text(&ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.watches_menu(ui));
        }));
    }
    assert!(!watches.contains("Quick Listen"), "{watches}");
    assert!(watches.contains("Find in Watches…"), "{watches}");
    app.pick_watch(&watch_id(&app, "Gamma"));
    assert_eq!(app.open_watch().unwrap().watch.name, "Gamma");
    let menu = line_menu(&mut app, false);
    assert_eq!(menu[0], NO_WATCH);
    assert!(menu.contains(&"✓ Gamma".to_string()), "{menu:?}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take from outside Watches that names its own watch adds Add to
/// Watches… above New Watch…, or Add This Take to the watch of that name
/// where Watches have one (#1628, Hugh's spec).
#[test]
fn the_watch_line_menu_offers_add_to_watches_for_a_takes_own_watch() {
    let (mut app, base) = line_app("own-menu", &["Pepsi"], None);
    let take = base.join("outside").join("2026-11-18 11.51");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(take.join("session.json"), "{}").unwrap();
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = take.display().to_string();
    let menu = line_menu(&mut app, false);
    assert!(!menu.iter().any(|l| l.starts_with("Add")), "{menu:?}");
    app.bench.take.watch = "Rolex Submariner 41mm".into();
    let menu = line_menu(&mut app, false);
    let at = menu.iter().position(|l| l == "Add to Watches…");
    assert_eq!(
        at.map(|i| menu[i + 1].as_str()),
        Some("New Watch…"),
        "{menu:?}"
    );
    let o = app.own_watch_add().unwrap();
    assert_eq!(
        take_add::own_watch_words(&o).1,
        "Make a watch named Rolex Submariner 41mm from this take's details, then copy the take \
         into it. The original stays where it is."
    );
    // The title's hover: the name in no watch of Watches (Hugh on #2857).
    let start = "Calibre: the watch on the microphone, ";
    let pick = ". Click to pick another, No Watch for a Quick Listen, or find one in Watches.";
    assert_eq!(
        app.watch_line_hover(),
        format!("{start}Rolex Submariner 41mm{pick}\n\nNamed in this take; not in your Watches")
    );
    app.bench.take.watch = "pepsi ".into();
    let menu = line_menu(&mut app, false);
    assert!(
        menu.contains(&"Add This Take to Pepsi".to_string()),
        "{menu:?}"
    );
    let o = app.own_watch_add().unwrap();
    assert_eq!(
        take_add::own_watch_words(&o).1,
        "Copy this take into Pepsi in your Watches. The original stays where it is."
    );
    // A watch of its name in Watches, this take not in it.
    assert_eq!(
        app.watch_line_hover(),
        format!(
            "{start}pepsi{pick}\n\nNamed in this take; Pepsi is in your Watches, but this \
             take isn't"
        )
    );
    // A watch open from Watches: no note.
    app.pick_watch(&watch_id(&app, "Pepsi"));
    assert_eq!(app.watch_line_hover(), format!("{start}Pepsi{pick}"));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// For a watch with no calibre on a card too narrow for its Beat Rate,
/// the beat rates head the title menu, the one in use ticked; a rate
/// picked there is the card's and saved to the watch.
#[test]
fn the_title_menu_leads_with_the_hidden_beat_rate_for_a_watch_with_no_calibre() {
    let (mut app, base) = line_app("rates", &["Seiko"], None);
    app.pick_watch(&watch_id(&app, "Seiko"));
    assert!(app.watch_sets_here());
    let menu = line_menu(&mut app, true);
    assert_eq!(
        menu[..4],
        [
            "Beat Rate (hidden at this width)",
            "✓ Auto",
            "Other Rates",
            NO_WATCH
        ]
    );
    app.bench.take.bph = Some(21600);
    let menu = line_menu(&mut app, true);
    assert_eq!(menu[1..3], ["✓ 21600 bph", "Auto"]);
    assert_eq!(
        line_menu(&mut app, false)[0],
        NO_WATCH,
        "only where it is hidden"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch picked on the Watch line while a stopped take is on show
/// puts the take away, so the card shows the watch picked at once:
/// its calibre, lift and beat rate, never the old take's.
#[test]
fn picking_on_the_watch_line_over_a_take_shows_the_watch_picked() {
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let (mut app, base) = line_app("over", &["Pepsi", "Seiko"], Some(&c.calibre));
    let seiko = watch_id(&app, "Seiko");
    if let Ok(Some(l)) = &mut app.library {
        let e = l.watches.iter().find(|e| e.watch.id == seiko).unwrap();
        let mut w = e.watch.clone();
        w.lift = Some(53.0);
        l.update(&w).unwrap();
    }
    // A take on show measured with other settings.
    let on_show = |app: &mut TimegrapherApp| {
        app.set_lift(56.0);
        app.change_bph(Some(19800));
        app.reset_session(48000, "syn".into());
        let audio = generate(
            &SynthConfig {
                duration_s: 4.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
        assert!(app.bench.recording.live.is_some() && !app.running());
    };
    on_show(&mut app);
    app.line_pick(Some(watch_id(&app, "Pepsi")), false);
    assert!(app.bench.recording.live.is_none(), "the take is put away");
    assert_eq!(app.bench.take.calibre, c.calibre);
    assert_eq!(app.bench.take.lift_deg, c.lift_angle_deg.unwrap());
    assert_eq!(app.bench.take.bph, c.bph);
    on_show(&mut app);
    app.line_pick(Some(seiko.clone()), false);
    assert!(app.bench.take.calibre.is_empty());
    assert_eq!((app.bench.take.lift_deg, app.bench.take.bph), (53.0, None));
    assert!(app.watch_sets_here());
    on_show(&mut app);
    app.line_pick(None, false);
    assert!(app.open_watch().is_none() && app.bench.recording.live.is_none());
    assert_eq!(
        (app.bench.take.lift_deg, app.bench.take.bph),
        (DEFAULT_LIFT_DEG, None)
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Unsaved sound, Quick Listen's included, is asked about before the
/// Watch line puts its take away: Cancel leaves everything as it was,
/// Don't Save picks the watch.
/// The status bar names a take with no watch as Quick Listen's, however
/// No Watch was reached: picked on the Watch line over a watch's take
/// that was put away, or there from the start.
#[test]
fn the_status_bar_names_no_watch_quick_listen_however_it_was_reached() {
    let (mut app, base) = line_app("status", &["Pepsi"], None);
    assert_eq!(app.status_words(), "Quick Listen · No watch · Not Started");
    let pepsi = watch_id(&app, "Pepsi");
    app.line_pick(Some(pepsi), false);
    assert_eq!(app.status_words(), "New Take · Pepsi · Not Started");
    // A take on show, put away by picking No Watch on the line.
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    app.line_pick(None, true);
    assert_eq!(app.status_words(), "Quick Listen · No watch · Not Started");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_watch_line_asks_before_putting_away_unsaved_sound() {
    let (mut app, base) = line_app("ask", &["Pepsi"], None);
    let pepsi = watch_id(&app, "Pepsi");
    app.bench.recording.quick_listen = true;
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.set_state(session::State::Listening);
    // Stopped as the Listen card's Stop does.
    app.stop_listening();
    app.wait_for_save();
    assert!(app.quick_unsaved() && !app.needs_save_confirmation());
    app.line_pick(Some(pepsi.clone()), false);
    assert_eq!(app.confirm, Some(Confirm::PickWatch(Some(pepsi.clone()))));
    // The question shows, and stays until answered.
    let ctx = themed();
    for _ in 0..2 {
        let _ = ctx.run(screen(), |ctx| app.confirm_dialog(ctx));
    }
    assert_eq!(app.confirm, Some(Confirm::PickWatch(Some(pepsi.clone()))));
    assert!(app.open_watch().is_none() && app.bench.session.recorder.is_some());
    // Cancel: nothing changes.
    app.confirm = None;
    assert!(app.open_watch().is_none() && app.bench.session.recorder.is_some());
    // Don't Save.
    app.line_pick(Some(pepsi), true);
    assert!(
        app.bench.session.recorder.is_none(),
        "the sound went, as answered"
    );
    assert_eq!(app.open_watch().unwrap().watch.name, "Pepsi");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The lift and beat rate set on the card are saved to a watch with no
/// calibre, as Edit Watch would, and never to one whose calibre sets
/// them.
#[test]
fn the_card_saves_its_lift_and_beat_rate_to_a_watch_with_no_calibre() {
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let (mut app, base) = line_app("save", &["Pepsi", "Seiko"], Some(&c.calibre));
    let saved = |name: &str| {
        let lib = library::Library::open(&base.join("Timegrapher Data")).unwrap();
        let w = lib.watches.iter().find(|e| e.watch.name == name).unwrap();
        (w.watch.lift, w.watch.bph)
    };
    app.pick_watch(&watch_id(&app, "Seiko"));
    app.set_lift(47.0);
    app.change_bph(Some(21600));
    app.save_card_to_watch();
    assert_eq!(saved("Seiko"), (Some(47.0), Some(21600)));
    app.pick_watch(&watch_id(&app, "Pepsi"));
    assert!(!app.watch_sets_here());
    let before = saved("Pepsi");
    app.bench.take.lift_deg = 44.0;
    app.save_card_to_watch();
    assert_eq!(saved("Pepsi"), before, "the calibre's to set");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The title is cut before its ⏷, never the ⏷, and the narrowest card
/// says No Watch.
#[test]
fn the_watch_line_cuts_the_name_and_keeps_its_arrow() {
    let (mut app, base) = line_app("cut", &["Seiko 6R15 Diver Bench Movement"], None);
    let ctx = themed();
    let title = |app: &mut TimegrapherApp, w: f32| {
        let mut text = String::new();
        for _ in 0..2 {
            text = painted_text(&ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.allocate_ui(Vec2::new(w, theme::TITLE_ROW_H), |ui| {
                        ui.set_max_width(w);
                        app.watch_line(ui, &[]);
                    });
                });
            }));
        }
        let line = text.lines().find(|l| l.ends_with('⏷'));
        line.unwrap_or_default().to_string()
    };
    assert_eq!(title(&mut app, 100.0), "No Watch ⏷");
    assert_eq!(title(&mut app, 230.0), format!("{NO_WATCH} ⏷"));
    app.pick_watch(&watch_id(&app, "Seiko 6R15 Diver Bench Movement"));
    let cut = title(&mut app, 100.0);
    assert!(cut.starts_with("Seiko") && cut.ends_with("… ⏷"), "{cut}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take opened from outside Watches names its own watch, from its
/// session file: the card's title names it as the status bar does, not
/// No Watch, and says it isn't in Watches (Hugh, on Walter's find).
#[test]
fn a_take_from_outside_watches_names_its_own_watch_on_the_card() {
    let (mut app, base) = line_app("own", &["Pepsi"], None);
    app.bench.take.watch = "Rolex Submariner 41mm".into();
    assert!(app.open_watch().is_none());
    assert_eq!(
        app.named_watch(),
        Some(("Rolex Submariner 41mm".to_string(), false))
    );
    assert!(app.status_words().contains("· Rolex Submariner 41mm ·"));
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui(Vec2::new(300.0, theme::TITLE_ROW_H), |ui| {
                    ui.set_max_width(300.0);
                    app.watch_line(ui, &[]);
                });
            });
        }));
    }
    let line = text.lines().find(|l| l.ends_with('⏷')).unwrap_or_default();
    assert_eq!(line, "Rolex Submariner 41mm ⏷");
    // A watch in Watches is named as one.
    app.pick_watch(&watch_id(&app, "Pepsi"));
    assert_eq!(app.named_watch(), Some(("Pepsi".to_string(), true)));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Settings gear is in the same place in both views: in Watches
/// the pane icons hide but keep their room.
#[test]
fn the_gear_stays_where_it_is_in_the_watches_view() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let wide = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(2560.0, 1440.0),
        )),
        ..Default::default()
    };
    let bar = |app: &mut TimegrapherApp| {
        let (mut right, mut text) = (0.0, String::new());
        for _ in 0..2 {
            text = painted_text(&ctx.run(wide(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.menu_bar(ui);
                    right = ui.min_rect().right();
                });
            }));
        }
        (right, text)
    };
    let (bench, shown) = bar(&mut app);
    app.watches_view.view = View::Watches;
    let (watches, hidden) = bar(&mut app);
    assert_eq!(bench, watches);
    assert!(shown.contains("Analysis") && !hidden.contains("Analysis"));
}

/// A layout saved while Watches was a pane comes back without it, the
/// rest as it was left.
#[test]
fn a_layout_saved_with_the_watches_pane_comes_back_without_it() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    let mut saved = app.settings();
    let mut panes = saved.view.panes.take().unwrap();
    add_missing(&mut panes, Pane::Watch);
    let w = panes.tiles.find_pane(&Pane::Watch).unwrap();
    assert!(panes.tiles.is_visible(w));
    saved.view.panes = Some(panes);
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(saved);
    assert!(again
        .bench
        .panes_view
        .panes
        .tiles
        .find_pane(&Pane::Watch)
        .is_none());
    assert!(layout_is_whole(&again.bench.panes_view.panes));
    assert!(
        pane_visible(&again.bench.panes_view.panes.tiles, Pane::Charts),
        "kept"
    );
}

/// A Quick Listen still on show when a watch is picked, as New Watch…
/// picks the watch it adds, is asked about before a take of that watch
/// starts: Listen asks, and a Power Reserve Test waits for it to be
/// saved or set aside.
#[test]
fn a_take_of_a_watch_asks_about_quick_listens_sound() {
    let base = std::env::temp_dir().join(format!("tg-app-quick-ask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = synthetic(5.0, 0.0);
    app.use_library(Some(root.clone()));
    app.bench.session.listen();
    let info = app.info("Quick", 48000, 16);
    let mut r = Recorder::start(&base.join("scratch"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 15],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    app.bench.recording.quick_listen = true;
    app.pick_watch(&pepsi);
    assert!(app.quick_unsaved(), "picking keeps the readings on show");
    // New Watch… then Add Watch shows the page of the watch it adds, and
    // the Bench keeps its own (#3577).
    app.watches_view.watch_form = Some(watches::Form {
        watch: library::Watch::new("Speedy"),
        new: true,
        error: None,
    });
    app.save_watch_form();
    assert_eq!(app.open_group().unwrap().watch.name, "Speedy");
    assert_eq!(app.watches_view.watch_open, Some(pepsi));
    assert!(
        app.quick_unsaved(),
        "the readings on show are Quick Listen's"
    );
    app.new_take(NewTake::Listen, false);
    assert_eq!(app.confirm, Some(Confirm::NewTake(NewTake::Listen)));
    // The question shows, rather than carrying on unasked.
    let ctx = themed();
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.confirm_dialog(ctx));
    }
    assert_eq!(app.confirm, Some(Confirm::NewTake(NewTake::Listen)));
    assert!(app.bench.session.recorder.is_some(), "nothing let go yet");
    app.confirm = None;
    app.start_reserve();
    assert!(app.bench.session.recorder.is_some() && app.bench.test.reserve.is_none());
    // Start Test asks the same question.
    assert_eq!(app.confirm, Some(Confirm::ReserveStart));
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.confirm_dialog(ctx));
    }
    assert_eq!(
        app.confirm,
        Some(Confirm::ReserveStart),
        "shown, not passed"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Quick Listen's sound that wasn't saved goes without a question at a
/// quit or a new take, and isn't kept to offer back.
#[test]
fn quick_listen_sound_goes_without_asking() {
    let base = std::env::temp_dir().join(format!("tg-app-quick-go-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = synthetic(5.0, 0.0);
    app.bench.session.listen();
    let info = app.info("Quick", 48000, 16);
    let mut r = Recorder::start(&base, info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    app.bench.recording.quick_listen = true;
    assert!(app.unsaved_s() > 5.0);
    assert!(!app.needs_save_confirmation());
    // "Not saved" says so, and promises no question (#3457).
    let says = |app: &TimegrapherApp| {
        let r = app.bench.session.recorder.as_ref().unwrap();
        app.recording_state(r, &theme::LIGHT).2
    };
    let goes = "Save keeps this Quick Listen. Quitting, New Session or listening \
                again throw it away without a question while it is 5 min or less.";
    assert_eq!(says(&app), goes);
    // It shows with the pointer on the words and on their dot.
    for on_dot in [false, true] {
        let ctx = themed();
        let mut at = None;
        let mut hovered = false;
        for i in 0..12 {
            let input = egui::RawInput {
                time: Some(f64::from(i) * 0.5),
                events: (at.filter(|_| i == 2).map(egui::Event::PointerMoved))
                    .into_iter()
                    .collect(),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.status_facts(ui));
            });
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    hovered |= t.galley.text() == goes;
                    if t.galley.text() == "Not saved" && at.is_none() {
                        let words = t.galley.rect.translate(t.pos.to_vec2());
                        at = Some(match on_dot {
                            true => words.left_center() - Vec2::X * 8.0,
                            false => words.center(),
                        });
                    }
                }
            }
        }
        assert!(hovered, "the hover, on the dot: {on_dot}");
    }
    app.bench.keeping.analysis_kept_to = Some((base.clone(), 20.0));
    assert_eq!(says(&app), goes, "its analysis kept");
    app.bench.keeping.analysis_kept_to = None;
    for what in [
        Confirm::Quit,
        Confirm::NewSession,
        Confirm::QuickListen,
        Confirm::NewTake(NewTake::Listen),
        Confirm::Open {
            path: base.clone(),
            no_watch: false,
        },
    ] {
        assert!(!app.confirm_asks(&what), "{what:?}");
    }
    app.bench.recording.quick_listen = false;
    assert!(app.needs_save_confirmation());
    assert!(says(&app).contains("New Session and quitting ask before"));
    app.bench.recording.quick_listen = true;
    eframe::App::on_exit(&mut app, None);
    assert!(kept_sounds(&base).is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

/// The Calibre card's controls stay inside their rows: the Calibre
/// pop-up on the figure row, and under it the lift alone on the
/// narrowest card, the beat rate beside it on a roomier one and on the
/// full card.
#[test]
fn the_calibre_controls_fit_a_narrow_card() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    let ctx = themed();
    let inner = |card: f32| card - 2.0 * f32::from(theme::CARD_PADDING);
    for w in [
        inner(CALIBRE_COMPACT_W),
        inner(CALIBRE_ROOMY_W),
        inner(CALIBRE_W),
    ] {
        let mut used = egui::Rect::NOTHING;
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let rect =
                        egui::Rect::from_min_size(ui.cursor().min, Vec2::new(w, theme::CONTROL_H));
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    child.spacing_mut().item_spacing.x = 8.0;
                    child.spacing_mut().interact_size.y = theme::CONTROL_H;
                    app.calibre_control(&mut child);
                    used = child.min_rect();
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect.translate(Vec2::new(0.0, 40.0)))
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    child.spacing_mut().item_spacing.x = 8.0;
                    child.spacing_mut().interact_size.y = theme::CONTROL_H;
                    app.rate_and_lift(&mut child);
                    let row = child.min_rect();
                    used = egui::Rect::from_min_size(
                        used.min,
                        Vec2::new(
                            used.width().max(row.width()),
                            used.height().max(row.height()),
                        ),
                    );
                });
            });
        }
        assert!(
            used.width() <= w + 0.5 && used.height() <= theme::CONTROL_H + 0.5,
            "{:?} in a {w} pt row",
            used.size()
        );
    }
}

/// Limits show in a chip, in Title Case, the first of them with how many
/// more; the whole sentences are its hover. Ones that bear on the take,
/// as a short stretch does, show once, in the status bar, and on no card
/// (#1975). Where the words would push a card's caption off it, the chip
/// gives how many limits there are.
#[test]
fn a_takes_limits_show_once_in_a_chip_with_the_whole_in_its_hover() {
    assert_eq!(chip_words("9 s of beats"), "9 s of Beats");
    assert_eq!(chip_words("3% clipped"), "3% Clipped");
    assert_eq!(chip_words("28800 bph heard"), "28800 bph Heard");
    assert_eq!(chip_words("sides named by count"), "Sides Named by Count");
    // Units and small words as written, "a" too (#4708).
    assert_eq!(
        chip_words("USB lines not used: card read 140 ppm off"),
        "USB Lines Not Used: Card Read 140 ppm Off"
    );
    assert_eq!(chip_words("not a standard rate"), "Not a Standard Rate");
    let ctx = themed();
    // Fewer seconds of beats than an analysis asks for: a limit on
    // every reading, said once for the take.
    let mut noise = synthetic(6.0, 0.0);
    let r = noise.reading().expect("a reading");
    let empty = r.amplitude_deg.is_none();
    let limits = take_limits(&r.caveats, noise.bench.take.lift_deg, r.beats_used, empty);
    assert!(!limits.is_empty(), "{:?}", r.caveats);
    let chip = match limits.len() {
        1 => chip_words(&limits[0].0),
        n => format!("{} +{}", chip_words(&limits[0].0), n - 1),
    };
    let mut drawn = |w: f32| {
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(w, 820.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
                        noise.status_bar(ui);
                    });
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let _ = noise.readouts(ui);
                    });
                },
            );
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        texts
    };
    let wide = drawn(1610.0);
    let shown = wide.iter().filter(|t| **t == chip).count();
    assert_eq!(shown, 1, "{chip}: {wide:?}");
    for caption in ["Rate", "Amplitude", "Beat Error"] {
        assert!(wide.iter().any(|t| t == caption), "{caption}: {wide:?}");
    }
    // Too narrow for the words beside the caption, they go to the
    // caption's hover: never a bare count.
    let narrow = drawn(800.0);
    let count = limits.len().to_string();
    assert!(!narrow.contains(&count), "{count}: {narrow:?}");
    assert!(narrow.iter().any(|t| t == "Rate"), "{narrow:?}");
}

/// Hiss with the beat rate set: a reading of whatever peaks there are,
/// with its limits named.
fn noisy_app() -> TimegrapherApp {
    let mut noise = TimegrapherApp::with_devices(Vec::new(), None);
    noise.bench.take.bph = Some(28_800);
    noise.reset_session(48000, "noise".into());
    let mut seed = 12_345_u32;
    let hiss: Vec<f32> = (0..48_000 * 20)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * 0.02 - 0.01
        })
        .collect();
    hear_all(noise.bench.recording.live.as_mut().unwrap(), &hiss);
    noise.poll();
    assert!(noise.reading().is_some_and(|r| !r.watch_heard));
    noise
}

/// The reading cards are one height at every width, whatever they
/// show: waiting, reading, settling, or with their limits named.
#[test]
fn the_cards_keep_their_height_whatever_they_show() {
    let ctx = themed();
    let height = |app: &TimegrapherApp, w: f32| {
        let mut h = 0.0;
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 820.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let top = ui.cursor().top();
                    let _ = app.readouts(ui);
                    h = ui.cursor().top() - top;
                });
            });
        }
        h
    };
    // A take opened.
    let waiting = synthetic(1.0, 0.0);
    assert!(waiting.reading().is_none_or(|r| r.rate_s_per_day.is_none()));
    let reading = synthetic(60.0, 0.0);
    assert!(reading.reading().is_some());
    let mut settling = synthetic(60.0, 0.0);
    settling
        .bench
        .session
        .load(&[(0.0, Position::DialUp), (55.0, Position::DialDown)], &[]);
    settling.bench.take.position = Position::DialDown;
    settling.bench.session.start_settle(55.0);
    let mut masked = synthetic(60.0, 0.0);
    masked.mask(5.0, 30.0);
    let noise = noisy_app();
    for w in [800.0, 1280.0, 1900.0] {
        let h = height(&waiting, w);
        assert_eq!(
            h,
            theme::READINGS_CARD_H + ctx.style().spacing.item_spacing.y
        );
        for app in [&reading, &settling, &masked, &noise] {
            assert_eq!(height(app, w), h, "at {w} pt wide");
        }
    }
}

/// The watch form's lift angle and beat rate are the calibre's where it
/// gives them, shown and not set; with no calibre both are set there,
/// the beat rate Auto until picked, and there is no Clear.
#[test]
fn the_watch_form_takes_lift_and_beat_rate_from_the_calibre_or_from_you() {
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let lift = c.lift_angle_deg.expect("its lift");
    let bph = c.bph.expect("its beat rate");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let drawn = |app: &mut TimegrapherApp| {
        let mut all = String::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                app.watch_form_dialog(ctx);
            });
            all = format!("{:?}", out.shapes);
        }
        all
    };
    let mut w = library::Watch::new("Diver");
    w.calibre = Some(c.calibre.clone());
    w.lift = Some(55.0);
    app.watches_view.watch_form = Some(watches::Form {
        watch: w,
        new: true,
        error: None,
    });
    let d = drawn(&mut app);
    let from = format!("{}° from the calibre", fields::plain(lift));
    assert!(d.contains(&from), "{d}");
    assert!(d.contains(&format!("{bph} bph from the calibre")), "{d}");
    assert!(!d.contains("Clear"), "{d}");
    let w = &app.watches_view.watch_form.as_ref().unwrap().watch;
    assert_eq!((w.lift, w.bph), (Some(lift), Some(bph)), "the calibre's");

    let mut bare = library::Watch::new("Pepsi");
    app.watches_view.watch_form = Some(watches::Form {
        watch: bare.clone(),
        new: true,
        error: None,
    });
    let d = drawn(&mut app);
    assert!(d.contains("52°") && d.contains("(default)"), "{d}");
    bare.lift = Some(48.0);
    app.watches_view.watch_form = Some(watches::Form {
        watch: bare,
        new: true,
        error: None,
    });
    let d = drawn(&mut app);
    assert!(d.contains("48°") && d.contains("\"Auto\""), "{d}");
    assert!(
        !d.contains("from the calibre") && !d.contains("Clear"),
        "{d}"
    );
}

/// With no watch picked, or a watch with no calibre, the Calibre card
/// asks for the beat rate and the lift angle under the Calibre pop-up;
/// a watch with a calibre the table knows names it instead.
#[test]
fn the_cards_ask_for_beat_rate_and_lift_only_without_a_calibre() {
    let base = std::env::temp_dir().join(format!("tg-app-cards-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let mut known = library::Watch::new("Diver");
    known.calibre = Some(c.calibre.clone());
    lib.add(&known).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let diver = lib.find("Diver").unwrap().watch.id.clone();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let ctx = themed();
    let drawn = |app: &mut TimegrapherApp| {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(CALIBRE_W - 2.0 * f32::from(theme::CARD_PADDING));
                ui.horizontal(|ui| app.calibre_control(ui));
                ui.horizontal(|ui| app.rate_and_lift(ui));
            });
        });
        // The lift angle's field: the one control a control's height.
        let field = out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Rect(r) => (r.rect.height() - theme::CONTROL_H).abs() < 0.5,
            _ => false,
        });
        format!("{:?}{}", out.shapes, if field { "LIFT FIELD" } else { "" })
    };
    // The beat rate's pop-up reads Auto, and the lift angle has its
    // field; a calibre's angle is a label.
    let asks = |d: &str| d.contains("\"Auto\"") && d.contains("LIFT FIELD");
    let none = drawn(&mut app);
    assert!(asks(&none) && none.contains("Not Set"), "{none}");
    app.pick_watch(&diver);
    let named = drawn(&mut app);
    assert!(!asks(&named), "{named}");
    assert!(named.contains(&c.calibre), "the calibre named: {named}");
    app.pick_watch(&pepsi);
    assert!(
        app.bench.take.calibre.is_empty(),
        "not the calibre of the watch before"
    );
    let bare = drawn(&mut app);
    assert!(asks(&bare), "{bare}");
    assert!(
        !bare.contains("Not Set"),
        "no calibre menu for a watch: {bare}"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Picking a watch or Unsorted Takes while listening is refused, and the
/// status bar says why; once a pick goes through after Stop, that
/// refusal is gone from the status bar (Walter). Another message stays.
#[test]
fn a_refused_pick_is_not_still_said_once_a_pick_works() {
    let base = std::env::temp_dir().join(format!("tg-app-pick-refused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    // Readings on show, as after a Quick Listen stopped.
    let mut app = synthetic(2.0, 0.0);
    app.use_library(Some(root));
    assert!(app.bench.recording.live.is_some());
    // A take of the microphone's, not one opened from a folder.
    app.bench.keeping.opened_path.clear();
    let said = |app: &TimegrapherApp| app.message.as_ref().map(|(m, _)| m.clone());
    for unsorted in [false, true] {
        app.bench.session.listen();
        let _tx = super::tests::queued_capture(&mut app, &base);
        assert!(app.running());
        let (pick, words): (&dyn Fn(&mut TimegrapherApp), _) = if unsorted {
            (
                &|a| a.pick_unsorted(),
                "Stop listening before picking Unsorted Takes.",
            )
        } else {
            (
                &|a| a.pick_watch(&pepsi),
                "Stop listening before picking another watch.",
            )
        };
        pick(&mut app);
        assert_eq!(said(&app).as_deref(), Some(words));
        app.bench.recording.capture = None;
        pick(&mut app);
        assert_eq!(said(&app), None, "the refusal no longer stands");
    }
    // Either refusal goes once the other pick works: Unsorted Takes
    // refused, then a watch picked, and the other way round (Trevor).
    for watch_after in [true, false] {
        app.bench.session.listen();
        let _tx = super::tests::queued_capture(&mut app, &base);
        if watch_after {
            app.pick_unsorted();
        } else {
            app.pick_watch(&pepsi);
        }
        assert!(said(&app).is_some_and(|m| m.starts_with("Stop listening before picking")));
        app.bench.recording.capture = None;
        if watch_after {
            app.pick_watch(&pepsi);
        } else {
            app.pick_unsorted();
        }
        assert_eq!(said(&app), None, "watch after: {watch_after}");
    }
    // A message that isn't a refusal is left alone.
    app.info_msg("Saved.".into());
    app.pick_watch(&pepsi);
    assert_eq!(said(&app).as_deref(), Some("Saved."));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Watch line's limits chip shortens as every card's does (#1810):
/// widening the card, a bare warning chip, then how many limits, then
/// the first limit and how many more; at every width a chip. The watch's
/// name keeps its whole width, and is cut only beside the bare chip
/// (Hugh, #1813), a short name and a long one alike.
#[test]
fn the_watch_lines_chip_shortens_as_the_cards_do() {
    let long = "Rolex Submariner Date 41mm";
    let (mut app, base) = line_app("chips", &["Pepsi", long], None);
    let limits = [
        ("28800 bph heard".to_string(), "Heard.".to_string()),
        ("lift angle not set".to_string(), "Lift.".to_string()),
    ];
    let ctx = themed();
    let drawn = |app: &mut TimegrapherApp, name: &str, w: f32| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.allocate_ui(Vec2::new(w, theme::TITLE_ROW_H), |ui| {
                        ui.set_max_width(w);
                        app.watch_line(ui, &limits);
                    });
                });
            }));
        }
        let out = out.expect("drawn");
        let text = painted_text(&out);
        let bare = out
            .shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::Path(p) if p.closed && p.points.len() == 3));
        let step = if text.lines().any(|l| l == "28800 bph Heard +1") {
            2
        } else if text.lines().any(|l| l == "2 limits") {
            1
        } else {
            assert!(bare, "no chip at {w}: {text}");
            0
        };
        // Some of the name, before its ⏷, at every width.
        let first = &name[..1];
        assert!(
            text.lines()
                .any(|l| l.ends_with(" ⏷") && l.starts_with(first)),
            "no title at {w}: {text}"
        );
        let whole = text.lines().any(|l| l == format!("{name} ⏷"));
        assert!(
            whole || step == 0,
            "{name} cut beside a worded chip at {w}: {text}"
        );
        step
    };
    for name in ["Pepsi", long] {
        app.pick_watch(&watch_id(&app, name));
        let steps: Vec<u8> = (0..=60)
            .map(|n| drawn(&mut app, name, 100.0 + 10.0 * n as f32))
            .collect();
        assert!(steps.windows(2).all(|p| p[0] <= p[1]), "{name}: {steps:?}");
        for step in 0..=2 {
            assert!(steps.contains(&step), "{name}: {steps:?}");
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The take the Bench records into is the one being written only while
/// its microphone runs: its row says Recording and its reading waits.
/// Stopped, the take is on show as any other, and its reading is asked
/// for (Trevor on #2032, #2027).
#[test]
fn a_take_is_recording_only_while_its_microphone_runs() {
    let (mut app, base) = super::tests::save_failure_fixture("recording-row");
    let _tx = super::tests::queued_capture(&mut app, &base);
    let dir = base
        .join("Pepsi")
        .join(library::TAKES)
        .join("2026-11-19 05.40");
    let metadata = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, dir.clone(), metadata);
    let take = library::Take {
        name: "2026-11-19 05.40".into(),
        bytes: 96_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(1.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let e = library::WatchEntry {
        dir: base.join("Pepsi"),
        watch: library::Watch::new("Pepsi"),
        takes: vec![take.clone()],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    assert_eq!(e.take_dir(&take), dir);
    let ctx = egui::Context::default();
    assert_eq!(app.takes_writing(), [watches::Recording::on_show(&dir)]);
    app.want_take_readings(&e, &ctx);
    assert_eq!(app.watches_view.take_readings.of(&dir), None);

    app.stop();
    assert!(app.bench.session.paused());
    assert_eq!(app.take_held(), Some(dir.clone()));
    assert!(app.takes_writing().is_empty());
    app.want_take_readings(&e, &ctx);
    assert!(app.watches_view.take_readings.of(&dir).is_some());
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// The takes of the watch picked now are read ahead of those of one
/// clicked before it, which wait, and go on once it has none waiting; a
/// Dynamic Poise Test's row too (#4271).
#[test]
fn the_takes_of_the_watch_picked_now_are_read_first() {
    let base = std::env::temp_dir().join(format!("tg-app-picked-first-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let take = |name: &str| library::Take {
        name: name.into(),
        bytes: 96_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(1.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    // The first's folder name starts with the picked one's.
    let [first, picked] = ["Pepsi 2", "Pepsi"].map(|name| {
        let e = library::WatchEntry {
            dir: base.join(name),
            watch: library::Watch::new(name),
            takes: ["1", "2", "3", "poise 1", "poise 2"].map(take).to_vec(),
            photos: Vec::new(),
            plan_runs: Vec::new(),
        };
        for t in &e.takes[3..] {
            let dir = e.take_dir(t);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(library::POISE_TEST_FILE),
                timegrapher_core::poise_test::Mark::new(None, None, Path::new("")).text(),
            )
            .unwrap();
        }
        e
    });
    let dir = |e: &library::WatchEntry, i: usize| e.take_dir(&e.takes[i]);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = egui::Context::default();
    // Hold the reading thread at the start of the first take.
    let now = app.watches_view.take_readings.now();
    let held = now.lock().unwrap();
    let settle = |app: &TimegrapherApp, done: &dyn Fn(&watches::TakeReadings) -> bool| {
        let began = Instant::now();
        while !done(&app.watches_view.take_readings) {
            assert!(began.elapsed().as_secs() < 30, "never queued");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    app.want_take_readings(&first, &ctx);
    settle(&app, &|r| {
        r.waits(&dir(&first, 2)) && !r.waits(&dir(&first, 0))
    });
    app.want_take_readings(&picked, &ctx);
    settle(&app, &|r| r.waits(&dir(&picked, 2)));
    // Each call starts one Dynamic Poise read, refused here at once, as
    // the takes have no session file.
    let poise = |app: &TimegrapherApp, e, i| {
        let row = app.watches_view.take_readings.poise().of(&dir(e, i));
        row == Some(&watches::PoiseRow::Reading)
    };
    assert!(poise(&app, &first, 4), "waits");
    assert!(!poise(&app, &picked, 3), "read first");
    let next = |app: &TimegrapherApp| app.watches_view.take_readings.take_next();
    assert_eq!(next(&app), Some(dir(&picked, 0)));
    // Back to the first, then the other again.
    app.want_take_readings(&first, &ctx);
    assert!(!poise(&app, &first, 4), "read first");
    assert_eq!(next(&app), Some(dir(&first, 1)));
    app.want_take_readings(&picked, &ctx);
    let rest: Vec<_> = (0..3).map(|_| next(&app).unwrap()).collect();
    let want = [dir(&picked, 1), dir(&picked, 2), dir(&first, 2)];
    assert_eq!(rest, want);
    drop(held);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take's session file edited at the same size while the window stays
/// open (lift 55 to 52, as Astra's run on #2410 did): the Watches list
/// is read again when the window comes back to the front, and the take's
/// row shows the reading core gives for it now, not the one before.
#[test]
fn an_edit_that_keeps_a_takes_size_shows_its_new_reading() {
    let base = std::env::temp_dir().join(format!("tg-app-same-size-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let dir = lib.add(&library::Watch::new("Pepsi")).unwrap();
    let id = lib.watches[0].watch.id.clone();
    drop(lib);
    let take = dir.join(library::TAKES).join("2026-11-27 14.00 Dial Up");
    std::fs::create_dir_all(&take).unwrap();
    let manifest = |lift: u32| {
        format!("bph = 28800\nlift = {lift}\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n")
    };
    std::fs::write(take.join(MANIFEST), manifest(55)).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 30.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&id);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let pane = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.reread_library_on_focus(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.watch_pane(ui));
        });
    };
    pane(&mut app, Vec::new());
    app.watches_view.take_readings.wait();
    let before = app.watches_view.take_readings.reading(&take).cloned();
    assert_eq!(before.as_ref(), library::reading(&take).ok().as_ref());
    let bytes = library::folder_bytes(&take);
    std::fs::write(take.join(MANIFEST), manifest(52)).unwrap();
    assert_eq!(
        library::folder_bytes(&take),
        bytes,
        "the edit keeps its size"
    );
    let now = library::reading(&take).unwrap();
    assert_ne!(
        Some(&now),
        before.as_ref(),
        "a lift of 52 reads another amplitude"
    );
    // The window back to the front reads the library again, and the take
    // with it.
    pane(&mut app, vec![egui::Event::WindowFocused(true)]);
    app.watches_view.take_readings.wait();
    assert_eq!(app.watches_view.take_readings.reading(&take), Some(&now));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Calibre card and its rate and lift, as drawn, in words.
fn card_words(app: &mut TimegrapherApp) -> String {
    let ctx = themed();
    let mut words = String::new();
    for _ in 0..2 {
        words = painted_text(&ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| app.calibre_control(ui));
                ui.horizontal(|ui| app.rate_and_lift(ui));
            });
        }));
    }
    words
}

/// A watch picked or added while a recording opened from outside the
/// Watches folder is on show stays there as it was measured (#1966): the
/// Calibre card shows the take's own settings, never "No Calibre" for a
/// watch just given one, and a lift set on it is the take's, not saved to
/// the watch (#2122).
#[test]
fn a_watch_picked_over_a_recording_from_outside_leaves_the_card_the_takes() {
    let base = std::env::temp_dir().join(format!("tg-app-card-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let mut daydate = library::Watch::new("DayDate 36");
    daydate.calibre = Some(c.calibre.clone());
    lib.add(&daydate).unwrap();
    let mut pepsi = library::Watch::new("Pepsi");
    pepsi.lift = Some(57.0);
    lib.add(&pepsi).unwrap();
    let daydate = lib.find("DayDate 36").unwrap().watch.id.clone();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let dir = base.join("outside");
    let mut app = super::tests::opened_recording(&dir, "old take.wav", 20.0);
    app.use_library(Some(root.clone()));
    assert!(app.shown_outside_watches() && app.bench.take.calibre.is_empty());
    let alone = card_words(&mut app);
    assert!(alone.contains("Not Set"), "{alone}");
    for id in [&daydate, &pepsi] {
        app.pick_watch(id);
        assert_eq!(app.watches_view.watch_open.as_ref(), Some(id));
        assert!(app.shown_outside_watches(), "the take stays on show");
        assert!(app.card_watch().is_none() && !app.watch_sets_here());
        let card = card_words(&mut app);
        assert!(!card.contains("No Calibre"), "{card}");
        assert!(card.contains("Not Set"), "the take's own calibre: {card}");
    }
    // A lift set on the card is the take's: Pepsi, with no calibre, keeps
    // its own.
    app.set_lift(55.0);
    app.save_card_to_watch();
    assert_eq!(app.open_watch().unwrap().watch.lift, Some(57.0));
    // A calibre picked on the card is the take's: its beat rate is the
    // take's, and the card keeps the take's Calibre pop-up and fields,
    // never the watch's calibre line.
    app.set_calibre(c.calibre.clone());
    assert_eq!(app.bench.take.bph, c.bph);
    assert!(app.take_shows_rate_and_lift());
    // Cleared, the lift goes back to the one assumed, not Pepsi's own.
    app.set_calibre(String::new());
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch clicked in the Watches list over a Quick Listen stopped: the
/// card shows the Quick Listen's own settings, never "No Calibre" for a
/// watch that has one, and a lift set on it isn't saved to the watch
/// (#3317), which is only looked at (#3565). The next take is the
/// watch's, and the card shows its calibre.
#[test]
fn a_watch_picked_over_a_stopped_quick_listen_leaves_the_card_the_takes() {
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    let (mut app, base) = line_app("card-quick", &["Pepsi", "Seiko"], Some(&c.calibre));
    assert!(app.quick_listen_ready(true));
    app.reset_session(48000, "syn".into());
    app.bench.session.listen();
    let info = app.info("Quick", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("scratch"), info).unwrap());
    for name in ["Pepsi", "Seiko"] {
        app.list_pick(watch_id(&app, name));
        assert_eq!(app.open_group().unwrap().watch.name, name);
        assert!(app.bench.recording.live.is_some(), "the take stays on show");
        let card = card_words(&mut app);
        assert!(!card.contains("No Calibre"), "{name}: {card}");
        assert!(card.contains("Not Set"), "{name}: {card}");
        app.set_lift(55.0);
        app.save_card_to_watch();
        assert_eq!(app.open_group().unwrap().watch.lift, None, "{name}");
        assert_eq!(app.open_watch().map(|e| &e.watch.name), None);
    }
    // Seiko, with no calibre, is said to have none once it is its take.
    app.line_pick(Some(watch_id(&app, "Seiko")), true);
    app.take_setup();
    assert!(card_words(&mut app).contains("No Calibre"));
    app.pick_watch(&watch_id(&app, "Pepsi"));
    app.take_setup();
    let card = card_words(&mut app);
    assert!(card.contains(&c.calibre), "{card}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Keep in a Watch > New Watch… starts its form with the take on show's
/// calibre, beat rate and lift angle, as Open Recording's New Watch…
/// does: a figure the calibre gives stays the calibre's, and a lift only
/// assumed is left unset (#2122).
#[test]
fn keep_in_a_new_watch_starts_with_the_takes_settings() {
    let dir = std::env::temp_dir().join(format!("tg-app-keep-fill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = super::tests::opened_recording(&dir, "dial up.wav", 20.0);
    let form = |app: &mut TimegrapherApp| {
        app.keep_in_new_watch();
        let w = app.watches_view.watch_form.take().expect("the form").watch;
        app.bench.keeping.keep_after_form = false;
        (w.calibre.unwrap_or_default(), w.bph, w.lift)
    };
    // Nothing set: the form starts empty, the lift assumed left unset.
    assert_eq!(form(&mut app), (String::new(), None, None));
    // A calibre the table gives both figures for: the calibre alone.
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    app.set_calibre(c.calibre.clone());
    assert_eq!(form(&mut app), (c.calibre.clone(), None, None));
    // No calibre, a beat rate and a lift set: both.
    app.set_calibre(String::new());
    app.set_lift(55.0);
    app.change_bph(Some(28800));
    assert_eq!(form(&mut app), (String::new(), Some(28800), Some(55.0)));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The beat rates head the title menu where the Calibre card's controls
/// row can't hold the Beat Rate field beside the lift, measured: for a
/// watch with no calibre, a rate heard fits the roomy row in its short
/// form, so its rates stay on the card; a row narrower than that hides
/// the field (Hugh 124 on #2952, Vernon 205 on #2979).
#[test]
fn the_title_menu_takes_the_rates_by_the_rows_room() {
    let (mut app, base) = line_app("room", &["Seiko"], None);
    app.pick_watch(&watch_id(&app, "Seiko"));
    app.reset_session(48000, "syn".into());
    let audio = generate(
        &SynthConfig {
            bph: 17_570,
            duration_s: 20.0,
            rate_s_per_day: 0.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    app.poll();
    assert!(app.watch_sets_here());
    let heard = app.bph_shown(app.auto_rate());
    assert!(heard.ends_with(" heard"), "{heard}");
    let ctx = themed();
    let at = |app: &TimegrapherApp, w: f32| {
        let mut here = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui(Vec2::new(w, 30.0), |ui| {
                    ui.set_max_width(w);
                    here = Some(app.rates_in_title_menu(ui));
                });
            });
        });
        here.expect("drawn")
    };
    assert!(at(&app, 150.0), "narrow");
    assert!(!at(&app, CALIBRE_ROOMY_W - 2.0 * 16.0), "the roomy row");
    assert!(!at(&app, 400.0), "wide");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// In a test with no watch picked, the Calibre card's title is No Watch,
/// as the status bar says No watch picked: a test is no Quick Listen
/// (#2127). Set up, running and waiting to be kept; then, the test left,
/// Quick Listen's own title again.
#[test]
fn a_test_with_no_watch_is_not_titled_quick_listen() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let title = |app: &mut TimegrapherApp| {
        let mut text = String::new();
        for _ in 0..2 {
            text = painted_text(&ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.watch_line(ui, &[]));
            }));
        }
        let line = text.lines().find(|l| l.ends_with('⏷'));
        line.unwrap_or_default().to_string()
    };
    let quick = format!("{NO_WATCH} ⏷");
    assert_eq!(title(&mut app), quick);
    app.new_take(NewTake::Positions, true);
    assert!(app.ready_test().is_some());
    assert_eq!(title(&mut app), "No Watch ⏷", "set up");
    app.leave_ready_test();
    assert_eq!(title(&mut app), quick, "left");
    let base = std::env::temp_dir().join(format!("otg-test-title-{}", std::process::id()));
    app.reset_session(48000, "a test".into());
    app.bench.session.listen();
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.bench.test.guided = Some(guided::Test::new());
    assert!(app.test_listening());
    assert_eq!(title(&mut app), "No Watch ⏷", "running");
    let _ = app.bench.session.stop(0.0);
    app.bench.test.test_keep = Some(TestKeep::Positions);
    assert_eq!(title(&mut app), "No Watch ⏷", "asked to be kept");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}
