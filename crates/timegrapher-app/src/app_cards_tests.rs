//! Calibres, settings and layouts, the readings cards and their fields,
//! the icon bar, and the keys that pick a position or a view.

use super::tests::{painted_text, screen, synthetic, themed};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

#[test]
fn a_calibre_names_the_wheels_and_a_typed_one_is_kept() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(app.calibre_wheels().is_none());
    // From the table: its train, and its lift angle where it has one.
    let c = timegrapher_core::calibres::find("2824-2").expect("ETA 2824-2 in the table");
    app.set_calibre(c.calibre.clone());
    let wheels = app.calibre_wheels().expect("wheels");
    assert_eq!(wheels.len(), c.wheels.len());
    if let Some(l) = c.lift_angle_deg {
        assert_eq!(app.bench.take.lift_deg, l);
    }
    // Typed in: tidied for the tests; the recent picks are kept with
    // the settings, the calibre itself in the user calibre file.
    app.cal.user.put_custom(calibre_ui::custom(
        "Bench Watch",
        [
            ("escape wheel", 5.0),
            ("fourth wheel", 60.0),
            ("centre wheel", 3600.0),
            (" Third Wheel ", 450.0),
            ("", 10.0),
        ],
    ));
    app.set_calibre("Bench Watch".into());
    let wheels = app.calibre_wheels().expect("wheels");
    assert_eq!(wheels.len(), 4, "the unnamed wheel is left out");
    assert!(wheels.iter().any(|w| w.name == "third wheel"));
    let mut next = TimegrapherApp::with_devices(Vec::new(), None);
    next.apply_settings(app.settings());
    assert_eq!(
        next.cal.recent,
        ["Bench Watch".to_string(), c.calibre.clone()]
    );
    assert!(app.settings().custom_calibres.is_empty());
    // The pick itself is about the watch on the stand, so it isn't kept.
    assert!(next.bench.take.calibre.is_empty());
}

#[test]
fn unsaved_legacy_calibres_remain_in_app_settings() {
    let root = std::env::temp_dir().join(format!(
        "tg-app-legacy-calibre-protection-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("calibres.json");
    let original = b"unreadable original catalogue";
    std::fs::write(&path, original).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.cal = calibre_ui::Calibres::open(Some(path.clone()));
    let mut settings = Settings::default();
    settings
        .custom_calibres
        .push(crate::settings::CustomCalibre {
            name: "Legacy Bench".into(),
            wheels: vec![crate::settings::CustomWheel {
                name: " Third Wheel ".into(),
                period_s: 450.0,
            }],
        });
    let originals = settings.custom_calibres.clone();
    app.apply_settings(settings);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    // Actual app settings serialization preserves the original legacy form,
    // rather than only its normalized, temporary catalogue entry.
    let json = serde_json::to_string(&app.settings()).unwrap();
    let persisted: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(persisted.custom_calibres, originals);
    let mut next = TimegrapherApp::with_devices(Vec::new(), None);
    next.apply_settings(persisted.clone()); // no persistent path
    assert_eq!(next.settings().custom_calibres, originals);
    assert!(next.cal.find("Legacy Bench").is_some());
    // A new instance can load a repaired path and finish the migration.
    std::fs::remove_file(&path).unwrap();
    let mut repaired = TimegrapherApp::with_devices(Vec::new(), None);
    repaired.cal = calibre_ui::Calibres::open(Some(path.clone()));
    repaired.apply_settings(persisted);
    assert!(repaired.settings().custom_calibres.is_empty());
    assert!(calibre_ui::Calibres::open(Some(path))
        .find("Legacy Bench")
        .is_some());
    std::fs::remove_dir_all(root).unwrap();
}

/// A first start, with nothing saved, has the strip across and laid
/// out above the charts, as Across lays it out.
#[test]
fn a_first_start_lays_the_strip_across() {
    let fresh = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(fresh.bench.panes_view.strip.horizontal);
    // The first row or column above the strip: a column (the strip
    // over the charts) for Across, a row for Down.
    let holder = |t: &Tree<Pane>| {
        let mut id = t.tiles.find_pane(&Pane::Strip)?;
        loop {
            id = t.tiles.parent_of(id)?;
            if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) =
                t.tiles.get(id)
            {
                return Some(l.dir);
            }
        }
    };
    assert_eq!(
        holder(&fresh.bench.panes_view.panes),
        holder(&default_layout(true))
    );
    assert_ne!(
        holder(&fresh.bench.panes_view.panes),
        holder(&default_layout(false))
    );
}

#[test]
fn settings_come_back_as_they_were_left() {
    // A fresh app opens with the defaults the settings describe.
    let fresh = TimegrapherApp::with_devices(Vec::new(), None);
    let mut first = fresh.settings();
    first.view.panes = None;
    assert_eq!(
        serde_json::to_value(&first).unwrap(),
        serde_json::to_value(Settings::default()).unwrap()
    );
    // Change a few views, keep them, and open a new app with them.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    // Down, now that Across is the default: a saved Down stays.
    app.bench.panes_view.strip.horizontal = false;
    app.relayout(false);
    app.bench.panes_view.show_readings = false;
    app.bench.panes_view.sound_opts.scale = profiles::Scale::Decibels;
    app.bench.panes_view.hist_cumulative = true;
    app.watches_view.folded.insert("Window".into());
    set_pane_visible(
        &mut app.bench.panes_view.panes.tiles,
        Pane::Distributions,
        true,
    );
    app.set_average(30.0);
    let json = serde_json::to_string(&app.settings()).unwrap();
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(serde_json::from_str(&json).unwrap());
    assert!(!again.bench.panes_view.strip.horizontal);
    assert!(!again.bench.panes_view.show_readings);
    assert_eq!(
        again.bench.panes_view.sound_opts.scale,
        profiles::Scale::Decibels
    );
    assert!(again.bench.panes_view.hist_cumulative);
    assert!(again.watches_view.folded.contains("Window"));
    assert_eq!(again.bench.take.average_s, 30.0);
    assert!(pane_visible(
        &again.bench.panes_view.panes.tiles,
        Pane::Distributions
    ));
    // Settings from an older app, with fields missing, fill in the rest.
    let old: Settings = serde_json::from_str(r#"{"hist_cumulative": true}"#).unwrap();
    assert!(old.view.hist_cumulative && old.view.rate_line);
    // A layout missing panes is set aside for the starting one.
    let mut broken = app.settings();
    let mut tiles = Tiles::default();
    let only = tiles.insert_pane(Pane::Strip);
    broken.view.panes = Some(Tree::new("panes", only, tiles));
    again.apply_settings(broken);
    assert!(layout_is_whole(&again.bench.panes_view.panes));
    // A layout from before the Steadiness pane keeps its arrangement
    // and gains the pane as a tab beside the profile.
    let mut before = app.settings();
    let mut tree = app.bench.panes_view.panes.clone();
    let id = tree.tiles.find_pane(&Pane::SteadyReadings).unwrap();
    let tabs = tree.tiles.parent_of(id).unwrap();
    if let Some(egui_tiles::Tile::Container(c)) = tree.tiles.get_mut(tabs) {
        c.remove_child(id);
    }
    tree.tiles.remove(id);
    assert!(!layout_is_whole(&tree));
    before.view.panes = Some(tree);
    again.bench.panes_view.strip.horizontal = true;
    again.apply_settings(before);
    assert!(layout_is_whole(&again.bench.panes_view.panes));
    assert!(
        !again.bench.panes_view.strip.horizontal,
        "the saved arrangement was kept"
    );
    let sound = again
        .bench
        .panes_view
        .panes
        .tiles
        .find_pane(&Pane::Sound)
        .unwrap();
    let steady = again
        .bench
        .panes_view
        .panes
        .tiles
        .find_pane(&Pane::SteadyReadings)
        .unwrap();
    assert_eq!(
        again.bench.panes_view.panes.tiles.parent_of(sound),
        again.bench.panes_view.panes.tiles.parent_of(steady)
    );
}

/// Every word one frame of the whole window draws, at `w` × 800.
fn window_texts(app: &mut TimegrapherApp, ctx: &egui::Context, w: f32) -> Vec<String> {
    let mut texts = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 800.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        texts.clear();
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                texts.push(t.galley.text().to_string());
            }
        }
    }
    texts
}

/// The app opens on Quick Listen's layout: the readings, the Paper
/// Strip with its Rate Line and Parallel Guides, and the Tick Tock
/// Profile with the Scope behind it. Every other pane is hidden, there
/// is no Take or Microphone pane, and Watches is a view, not a pane.
#[test]
fn the_app_opens_on_the_quick_listen_layout() {
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let shown: Vec<Pane> = Pane::ALL
        .into_iter()
        .filter(|&p| pane_visible(&app.bench.panes_view.panes.tiles, p))
        .collect();
    assert_eq!(shown, [Pane::Strip, Pane::Sound, Pane::Scope]);
    assert!(app
        .bench
        .panes_view
        .panes
        .tiles
        .find_pane(&Pane::Watch)
        .is_none());
    assert!(app.bench.panes_view.rate_line && app.bench.panes_view.rate_guides);
    // The Scope shares the profile's tabs, behind it.
    let sound = app
        .bench
        .panes_view
        .panes
        .tiles
        .find_pane(&Pane::Sound)
        .unwrap();
    let scope = app
        .bench
        .panes_view
        .panes
        .tiles
        .find_pane(&Pane::Scope)
        .unwrap();
    let tabs = app.bench.panes_view.panes.tiles.parent_of(sound).unwrap();
    assert_eq!(
        app.bench.panes_view.panes.tiles.parent_of(scope),
        Some(tabs)
    );
    let Some(egui_tiles::Container::Tabs(t)) = app.bench.panes_view.panes.tiles.get_container(tabs)
    else {
        panic!("the profile sits in tabs");
    };
    assert_eq!(t.active, Some(sound));
    // A pane saved as Microphone by an older app reads back as one the
    // app has, so the rest of the settings aren't lost with it.
    let old: Pane = serde_json::from_str("\"Microphone\"").unwrap();
    assert_eq!(old, Pane::Watch);
}

/// A pane too short for every reading's plot draws the first ones at a
/// readable height and names the rest; a tall one draws them all.
#[test]
fn a_short_pane_names_the_plots_it_has_no_room_for() {
    let run = |height: f32| {
        let ctx = egui::Context::default();
        let mut drawn = Vec::new();
        let mut fit = [false; 3];
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(800.0, height),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    fit = stacked(ui, [true; 3], (STACKED_MIN_H, false), |ui, k, _| {
                        drawn.push((k, ui.max_rect().height()));
                    });
                });
            },
        );
        (drawn, painted_text(&out), fit)
    };
    // What it says it drew, for the key, is what it drew.
    let (drawn, text, fit) = run(140.0);
    assert_eq!(fit, [true, false, false]);
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert!(drawn[0].1 >= STACKED_MIN_H, "{drawn:?}");
    assert!(
        text.contains("Amplitude and Beat Error not shown: no room"),
        "{text}"
    );
    let (drawn, text, fit) = run(600.0);
    assert_eq!(fit, [true; 3]);
    assert_eq!(drawn.len(), 3, "{drawn:?}");
    assert!(!text.contains("not shown"), "{text}");
}

/// Settings from before the charts and the distributions were one pane
/// each still read: each old chart is the Charts pane, each old
/// distribution the Distributions pane, the old charts' Match Strip is
/// left, and the layout starts afresh with one of each, hidden, while
/// the other settings are kept.
#[test]
fn an_old_layout_with_a_pane_for_each_chart_reads_back() {
    for (name, pane) in [
        ("Rate", Pane::Charts),
        ("Amplitude", Pane::Charts),
        ("BeatError", Pane::Charts),
        ("RateHistogram", Pane::Distributions),
        ("AmplitudeHistogram", Pane::Distributions),
        ("BeatErrorHistogram", Pane::Distributions),
    ] {
        let old: Pane = serde_json::from_str(&format!("\"{name}\"")).unwrap();
        assert_eq!(old, pane, "{name}");
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.panes_view.hist_cumulative = true;
    // An older app's file, naming a chart and a distribution the old
    // way, with Match Strip on.
    let json = serde_json::to_string(&app.settings()).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let tree = serde_json::to_string(&value["panes"])
        .unwrap()
        .replacen("\"Charts\"", "\"Rate\"", 1)
        .replacen("\"Distributions\"", "\"AmplitudeHistogram\"", 1);
    value["panes"] = serde_json::from_str(&tree).unwrap();
    value["layout"] = 2.into();
    value["span_of_strip"] = true.into();
    value.as_object_mut().unwrap().remove("chart_series");
    let old: Settings = serde_json::from_value(value).unwrap();
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(old);
    assert!(back.bench.panes_view.hist_cumulative, "the rest is kept");
    assert_eq!(back.bench.panes_view.chart_series, RATE_ONLY);
    for p in [Pane::Charts, Pane::Distributions] {
        let n = back
            .bench
            .panes_view
            .panes
            .tiles
            .tiles()
            .filter(|t| matches!(t, egui_tiles::Tile::Pane(q) if *q == p))
            .count();
        assert_eq!(n, 1, "{p:?}");
        assert!(
            !pane_visible(&back.bench.panes_view.panes.tiles, p),
            "{p:?}"
        );
    }
    // Each pane's readings come back as they were left.
    app.bench.panes_view.chart_series = [false, true, false];
    app.bench.panes_view.dist_series = [true, false, true];
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(app.settings());
    assert_eq!(again.bench.panes_view.chart_series, [false, true, false]);
    assert_eq!(again.bench.panes_view.dist_series, [true, false, true]);
}

/// A layout saved before Quick Listen's starts afresh once; one saved
/// since comes back as it was left.
#[test]
fn an_old_layout_starts_afresh_on_the_quick_listen_layout() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    let mut before = app.settings();
    assert_eq!(before.view.layout, LAYOUT);
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(before.clone());
    assert!(
        pane_visible(&again.bench.panes_view.panes.tiles, Pane::Charts),
        "kept"
    );
    // A file from before the version was kept reads as the oldest.
    let none: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(none.view.layout, 0);
    before.view.layout = LAYOUT - 1;
    let mut old = TimegrapherApp::with_devices(Vec::new(), None);
    old.apply_settings(before);
    assert!(
        !pane_visible(&old.bench.panes_view.panes.tiles, Pane::Charts),
        "afresh"
    );
}

/// The position menu opened at 6, then the card switched to 10: the menu
/// opens with all ten in sight, the 45° stops too (#3661).
#[test]
fn the_position_menu_shows_all_ten_after_six() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(2560.0, 1440.0),
            )),
            events,
            ..Default::default()
        };
        let mut found = Vec::new();
        for c in ctx.run(input, |ctx| app.panels(ctx)).shapes {
            if let egui::Shape::Text(t) = &c.shape {
                let r = t.visual_bounding_rect();
                if c.clip_rect.contains(r.center()) {
                    found.push((t.galley.text().to_string(), r.center()));
                }
            }
        }
        found
    };
    let menu = |app: &mut TimegrapherApp| {
        frame(app, Vec::new());
        let found = frame(app, Vec::new());
        // The picker's own name, under the card's.
        let at = (found.iter().filter(|(t, _)| t == "Dial Up"))
            .map(|f| f.1)
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        let click = |app: &mut TimegrapherApp| {
            for pressed in [true, false] {
                let click = egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                };
                frame(app, vec![egui::Event::PointerMoved(at), click]);
            }
            frame(app, Vec::new());
            frame(app, Vec::new())
        };
        let open = click(app);
        click(app);
        let labels = Position::offered(true)
            .iter()
            .map(|p| p.label_in(app.position_names));
        labels.filter(|l| open.iter().any(|(t, _)| t == l)).count()
    };
    assert_eq!(menu(&mut app), 6);
    app.bench.test.ten_positions = true;
    assert_eq!(menu(&mut app), 10);
}

/// The Current Position card (card B, #3286): where the window has room
/// for every card's full form (1610), the name beside the picture and
/// one picker, ‹ name ▾ › on one row under it, no button for each
/// position. Narrower (1000, 800), the card is captioned Position, with
/// nothing beside the picture and the menu alone, naming the position
/// (Hugh 200 on #3290). Either way every card
/// of the row stays inside the window with the Calibre card's caption
/// whole.
#[test]
fn the_position_card_has_one_picker() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let rects = |app: &mut TimegrapherApp, w: f32| {
        let mut found = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            found.clear();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    found.push((t.galley.text().to_string(), t.visual_bounding_rect()));
                }
            }
        }
        found
    };
    let at = |found: &[(String, egui::Rect)], text: &str| {
        found
            .iter()
            .find(|(t, _)| t == text)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("{text}: {found:?}"))
    };
    for (w, buttons, caption) in [
        (1610.0, true, "Current Position"),
        (1000.0, false, "Position"),
        (800.0, false, "Position"),
    ] {
        let found = rects(&mut app, w);
        at(&found, caption);
        if buttons {
            let name = at(&found, "Dial Up");
            let (back, on) = (at(&found, "‹"), at(&found, "›"));
            assert!((back.center().y - on.center().y).abs() < 1.0, "{w}");
            assert!(
                back.center().y > name.center().y + 10.0,
                "{w}: under the name"
            );
            let picker: Vec<_> = found.iter().filter(|(t, _)| t == "Dial Up").collect();
            assert_eq!(picker.len(), 2, "{w}: the name and the picker's: {found:?}");
        } else {
            assert!(!found.iter().any(|(t, _)| t == "‹"), "{w}: {found:?}");
            at(&found, "Dial Up");
        }
        assert!(!found.iter().any(|(t, _)| t == "CR"), "{w}: {found:?}");
        // The Calibre card's title, its Watch line.
        let calibre = found
            .iter()
            .find(|(t, _)| t.starts_with(NO_WATCH_SHORT))
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("the Watch line: {found:?}"));
        assert!(calibre.right() <= w - 12.0, "{w}: {calibre:?}");
    }
}

#[test]
fn the_calibre_cards_fields_end_on_one_right_edge() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    for w in [1000.0, 1280.0, 1610.0, 2560.0] {
        let (mut texts, mut frames) = (Vec::new(), Vec::new());
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 900.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            texts.clear();
            frames.clear();
            for c in &out.shapes {
                match &c.shape {
                    egui::Shape::Text(t) => {
                        texts.push((t.galley.text().to_string(), t.visual_bounding_rect()))
                    }
                    egui::Shape::Rect(r) => frames.push(r.rect),
                    _ => {}
                }
            }
        }
        // The smallest frame round each field's words.
        let field = |words: &str| {
            let at = texts
                .iter()
                .find(|(t, _)| t == words)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("{w}: {words}: {texts:?}"));
            frames
                .iter()
                .filter(|r| r.contains(at) && r.height() < 40.0)
                .min_by(|a, b| a.area().total_cmp(&b.area()))
                .copied()
                .unwrap_or_else(|| panic!("{w}: no frame round {words}"))
        };
        let (calibre, bph) = (field("Not Set"), field("Auto"));
        assert!(bph.top() > calibre.bottom(), "{w}: {calibre:?} {bph:?}");
        assert!(
            (bph.right() - calibre.right()).abs() < 0.5,
            "{w}: Auto ends at {} where Not Set ends at {}",
            bph.right(),
            calibre.right()
        );
    }
}

/// The Current Position card sets the position only while it can:
/// before anything is on show its picker can be used; with a take on
/// show it only names the position, as history. Either way the card
/// names the position, and compact names it once, in the menu, with
/// nothing beside the picture (Hugh 200 on #3290).
#[test]
fn the_position_card_only_shows_a_takes_position() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(app.position_editable());
    let texts = window_texts(&mut app, &ctx, 1610.0);
    assert!(texts.iter().any(|t| t == "Current Position"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Dial Up"), "{texts:?}");
    let mut app = synthetic(20.0, 0.0);
    assert!(!app.position_editable());
    let texts = window_texts(&mut app, &ctx, 1610.0);
    assert!(texts.iter().any(|t| t == "Dial Up"), "{texts:?}");
    let texts = window_texts(&mut app, &ctx, 1000.0);
    assert!(texts.iter().any(|t| t == "Position"), "{texts:?}");
    // The cards are drawn before the panes; the Paper Strip's Position
    // Brush shows a code of its own.
    let cards = || texts.iter().take_while(|t| *t != "Paper Strip");
    assert_eq!(cards().filter(|t| *t == "Dial Up").count(), 1, "{texts:?}");
    assert!(!cards().any(|t| t == "DU"), "{texts:?}");
    for gone in ["Dial", "Up"] {
        assert!(!texts.iter().any(|t| t == gone), "{gone}: {texts:?}");
    }
}

/// The card's 6 | 10 (#1473, Hugh's spec): clicking 10 sets it, and 6
/// sets it back; the card keeps its height (#3286). A 45° stop on show
/// keeps the card at 10 even with the switch at 6, and is named.
#[test]
fn the_position_card_turns_to_ten_and_back() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let mut texts = Vec::new();
        for events in [events, Vec::new(), Vec::new()] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1610.0, 800.0),
                )),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()).center(),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        texts
    };
    let at = |texts: &[(String, egui::Pos2)], words: &str| {
        texts.iter().find(|(t, _)| t == words).map(|(_, p)| *p)
    };
    let six = frame(&mut app, Vec::new());
    assert!(!app.bench.test.ten_positions);
    let ten = at(&six, "10").expect("the 6 | 10 switch");
    let click = |pos| {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(pos), button(true), button(false)]
    };
    let texts = frame(&mut app, click(ten));
    assert!(app.bench.test.ten_positions, "10 clicked");
    // Back to 6.
    // The switch's 6, left of its 10 so it reads 6 | 10: the picture has a
    // 6 of its own.
    let ten_at = at(&texts, "10").expect("the 10");
    let six_at = texts
        .iter()
        .filter(|(t, p)| {
            t == "6" && (p.y - ten_at.y).abs() < 4.0 && p.x < ten_at.x && ten_at.x - p.x < 40.0
        })
        .map(|(_, p)| *p)
        .next()
        .expect("the 6");
    let _ = frame(&mut app, click(six_at));
    assert!(!app.bench.test.ten_positions);
    // A 45° stop on show keeps the card at 10, and names it.
    app.set_position(Position::Up4h30);
    let texts = frame(&mut app, Vec::new());
    assert!(
        !app.bench.test.ten_positions,
        "showing it doesn't change the setting"
    );
    assert!(app.card_ten());
    assert!(at(&texts, "4:30 Up").is_some(), "{texts:?}");
}

/// Each position's second code is Witschi's: the hour that points up
/// standing, CH and CB lying flat; and the picture turns the watch so
/// that hour is at the top.
#[test]
fn each_position_has_witschis_code_and_its_hour_up() {
    use crate::icons::Lying;
    let pairs: Vec<(&str, &str)> = Position::ALL
        .iter()
        .map(|p| (p.code(), p.witschi()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("DU", "CH"),
            ("DD", "CB"),
            ("CU", "3H"),
            ("CD", "9H"),
            ("CL", "6H"),
            ("CR", "12H")
        ]
    );
    let halves: Vec<(&str, &str, &str)> = Position::TEN[6..]
        .iter()
        .map(|p| (p.code(), p.witschi(), p.label()))
        .collect();
    assert_eq!(
        halves,
        [
            ("1H30", "1H30", "1:30 Up (1H30)"),
            ("4H30", "4H30", "4:30 Up (4H30)"),
            ("7H30", "7H30", "7:30 Up (7H30)"),
            ("10H30", "10H30", "10:30 Up (10H30)")
        ]
    );
    // The picture turns the hour at the top up: 30° an hour.
    for p in Position::TEN {
        match p.lying().expect("a named position has its picture") {
            Lying::Top(deg) => {
                let (h, half) = p
                    .witschi()
                    .split_once('H')
                    .map(|(h, m)| (h.parse::<f32>().unwrap() % 12.0, m == "30"))
                    .unwrap();
                assert_eq!(deg, 30.0 * h + if half { 15.0 } else { 0.0 }, "{p:?}");
            }
            Lying::DialUp => assert_eq!(p, Position::DialUp),
            Lying::DialDown => assert_eq!(p, Position::DialDown),
        }
        assert_eq!(Position::of_core(p.core()), Some(p));
        assert_eq!(Position::from_name(p.code()), Some(p));
    }
}

/// Every pane has one place in the icon bar's groups: the core panes
/// with Watches first, Analysis (the charts, the distributions, the
/// Steadiness views and Isochronism) and Tests. At 1280 points, with one
/// station, every icon fits beside the menus and the tab row
/// (Watches, the station's tab, +); at 1000 and narrower, the largest group, Analysis, folds into
/// a menu (the top of the window spec, #1000), and the Tests still show:
/// as icons at 1000, folded too at 760.
#[test]
fn every_pane_has_one_place_in_the_icon_bar() {
    let mut all: Vec<Pane> = [&Pane::CORE[..], &Pane::ANALYSIS, &Pane::TESTS].concat();
    assert_eq!(Pane::CORE[0], Pane::Strip);
    assert!(!Pane::ALL.contains(&Pane::Watch), "Watches is a view");
    assert!(Pane::ANALYSIS.contains(&Pane::Isochronism));
    assert_eq!(Pane::ANALYSIS[..2], [Pane::Charts, Pane::Distributions]);
    assert_eq!(all.len(), Pane::ALL.len());
    all.sort();
    all.dedup();
    assert_eq!(all.len(), Pane::ALL.len());
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    // At 1280 points every icon fits, with the Charts and
    // Distributions groups gone into Analysis.
    let mid = window_texts(&mut app, &ctx, 1280.0);
    assert!(mid.iter().any(|t| t == "Analysis"), "{mid:?}");
    assert!(mid.iter().any(|t| t == "Tests"), "{mid:?}");
    // No group folded (the Watch line's ⏷ aside).
    let folded = |t: &String| t.contains('⏷') && !t.starts_with(NO_WATCH_SHORT);
    assert!(!mid.iter().any(folded), "{mid:?}");
    for w in [1000.0, 760.0] {
        let narrow = window_texts(&mut app, &ctx, w);
        assert!(
            narrow
                .iter()
                .any(|t| t.starts_with("Analysis") && t.contains('⏷')),
            "{w}: {narrow:?}"
        );
        assert!(
            narrow.iter().any(|t| t.starts_with("Tests")),
            "{w}: {narrow:?}"
        );
    }
    // At 1000 points the Tests keep their icons; at 760 they fold too.
    let mut at = |w| window_texts(&mut app, &ctx, w);
    assert!(at(1000.0).iter().any(|t| t == "Tests"));
    assert!(at(760.0).iter().any(|t| t == "Tests ⏷"));
    let wide = window_texts(&mut app, &ctx, 2000.0);
    assert!(wide.iter().any(|t| t == "Analysis"), "{wide:?}");
}

/// Readings, in the View menu and as the first icon in the bar, hides
/// and shows the cards.
#[test]
fn readings_hides_the_cards() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let shown = window_texts(&mut app, &ctx, 1440.0);
    assert!(shown.iter().any(|t| t == "Listen"), "{shown:?}");
    app.bench.panes_view.show_readings = false;
    let hidden = window_texts(&mut app, &ctx, 1440.0);
    for card in ["Current Position", "Listen", "Beat Rate"] {
        assert!(!hidden.iter().any(|t| t == card), "{card}: {hidden:?}");
    }
}

/// Unsorted Takes puts the app back in Quick Listen: no watch, no
/// calibre, the default lift angle and the beat rate found from the
/// beats; with readings on show they keep their settings until the
/// next Listen. ‹ All Watches shows the list with the watch picked
/// still picked and its row marked.
#[test]
fn unsorted_takes_goes_back_to_quick_listen() {
    let base = std::env::temp_dir().join(format!("tg-app-test-unsorted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut w = library::Watch::new("Pepsi");
    w.lift = Some(55.0);
    w.bph = Some(21600);
    lib.add(&w).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.set_calibre("ETA 2824-2".into());
    app.set_lift(55.0);
    assert_eq!(app.bench.take.bph, Some(21600));

    // ‹ All Watches: the list, Pepsi still picked.
    app.watches_view.list_for = Some(watches_view::Picked {
        watch: app.watches_view.watch_open.clone(),
        unsorted: false,
    });
    assert!(app.list_shown());
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));

    app.pick_unsorted();
    assert!(!app.list_shown(), "Unsorted Takes on show");
    assert!(app.watches_view.watch_open.is_none() && app.watches_view.unsorted_open);
    assert!(app.bench.take.calibre.is_empty() && app.bench.take.watch.is_empty());
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    assert!(!app.lift_known());
    assert_eq!(app.bench.take.bph, None);

    // With readings on show, the settings wait for the next Listen.
    drop(app);
    let mut shown = synthetic(15.0, 0.0);
    shown.use_library(Some(root.clone()));
    shown.set_lift(55.0);
    shown.pick_unsorted();
    assert_eq!(
        shown.bench.take.lift_deg, 55.0,
        "the readings keep their lift"
    );
    assert!(shown.watches_view.quick_defaults);
    assert!(shown.quick_listen_ready(true));
    assert_eq!(shown.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    assert!(!shown.watches_view.quick_defaults);
    drop(shown);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch an older version marked Archived is listed and offered
/// like any other, and saving it in the form clears the mark.
#[test]
fn an_archived_watch_is_listed_and_saving_clears_the_mark() {
    let base = std::env::temp_dir().join(format!("tg-app-test-archived-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut w = library::Watch::new("Old Seiko");
    w.archived = true;
    lib.add(&w).unwrap();
    let id = lib.find("Old Seiko").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let watch = {
        let Ok(Some(l)) = &app.library else {
            panic!("no library")
        };
        let listed = watches::shown(l, "", app.watches_view.watch_sort);
        assert_eq!(listed.len(), 1, "the archived watch is listed");
        l.find("Old Seiko").unwrap().watch.clone()
    };
    app.pick_watch(&id);
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(id.as_str()));
    app.watches_view.watch_form = Some(watches::Form {
        watch,
        new: false,
        error: None,
    });
    app.save_watch_form();
    let again = library::Library::open(&root).unwrap();
    assert!(!again.find("Old Seiko").unwrap().watch.archived);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Two minutes of beats at 28,800 bph from a watch gaining `gain`
/// (a fraction: 1e-4 is 8.64 s a day), as a take's log.
fn gaining_log(gain: f64) -> BeatLog {
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 120.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..960)
            .map(|index| timegrapher_core::beats::Beat {
                index,
                time: index as f64 / 8.0 * (1.0 - gain),
                quality: 1.0,
            })
            .collect(),
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    }
}

/// A take opened shows whole: Fit along the strip, and the narrowest
/// listed width that holds every beat, with Auto-Centre off or on.
#[test]
fn an_opened_take_fits_the_strip() {
    for follow in [false, true] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.panes_view.follow = follow;
        app.bench.panes_view.strip.set_span(10.0);
        app.bench.panes_view.strip.set_half_width(1.0);
        // 12 ms gained over the two minutes.
        app.show_log(gaining_log(1e-4), "gaining".into(), vec![], vec![]);
        assert!((app.bench.panes_view.strip.span_s - app.latest_s()).abs() < 1e-9);
        assert!(app.bench.panes_view.strip.span_s > 119.0);
        let half = app.bench.panes_view.strip.half_width_ms;
        // Centred, the spread is ±6 ms; kept on the newest beats, it
        // reaches 12 ms on one side.
        assert_eq!(half, if follow { 20.0 } else { 10.0 }, "follow {follow}");
        let live = app.bench.recording.live.as_ref().unwrap();
        let anchor = app.bench.recording.anchor.unwrap();
        for b in live.beats() {
            let lead = anchor.lead_ms(b, 0.125);
            assert!(lead.abs() < half, "{lead} outside ±{half}");
        }
        // Listen goes back to the strip as it was, each of width and
        // length unless it was set by hand since, which stays (Hugh).
        assert_eq!(
            (app.live_view().span_s, app.live_view().half_width_ms),
            (10.0, 1.0)
        );
        app.bench.panes_view.strip.set_half_width(5.0);
        assert_eq!(
            (app.live_view().span_s, app.live_view().half_width_ms),
            (10.0, 5.0)
        );
    }
}

/// A test or a new take set up after an opened take starts from the
/// person's own Width and Length from before the take was opened, not
/// the take's fitted view (Walter, Hugh); one of them set by hand while
/// the take was on show stays as set.
#[test]
fn a_new_test_starts_from_the_strip_as_it_was_before_the_open() {
    // How each case starts: a test, Take Setup's Listen, or the Listen
    // button straight on the take; and what the person set by hand.
    let (test, setup, listen) = (Some(true), Some(false), None);
    for (kind, start, width, span) in [
        (NewTake::Positions, test, None, None),
        (NewTake::PowerReserve, test, None, None),
        (NewTake::Positions, test, Some(250.0), None),
        (NewTake::Positions, test, None, Some(60.0)),
        (NewTake::Listen, setup, None, None),
        (NewTake::Listen, listen, None, None),
    ] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.panes_view.strip.set_span(30.0);
        app.bench.panes_view.strip.set_half_width(10.0);
        let mut fit = app.bench.panes_view.strip_fit;
        app.show_log(gaining_log(1e-4), "gaining".into(), vec![], vec![]);
        assert!(
            app.bench.panes_view.strip.span_s > 119.0,
            "fitted to the take"
        );
        if let Some(w) = width {
            app.bench.panes_view.strip.set_half_width(w);
        }
        if let Some(s) = span {
            app.bench.panes_view.strip.set_span(s);
            fit = app.bench.panes_view.strip_fit;
        }
        match start {
            Some(true) => {
                app.new_take(kind, true);
                assert_eq!(app.ready_test(), Some(kind));
            }
            Some(false) => app.take_setup(),
            None => app.start_microphone(),
        }
        let case = format!("{kind:?} {start:?}, by hand {width:?} {span:?}");
        // The take's pair is gone: a later test has nothing stale to restore.
        assert!(app.bench.panes_view.live_strip.is_none(), "{case}");
        assert_eq!(
            (
                app.bench.panes_view.strip.span_s,
                app.bench.panes_view.strip.half_width_ms,
                app.bench.panes_view.strip_fit
            ),
            (span.unwrap_or(30.0), width.unwrap_or(10.0), fit),
            "{case}"
        );
    }
}

/// A watch's take on show, then Unsorted Takes: the take is put away
/// and the settings go back to Quick Listen's, not by chance.
#[test]
fn unsorted_takes_after_a_watch_take_resets_the_settings() {
    let base =
        std::env::temp_dir().join(format!("tg-app-test-unsorted-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut w = library::Watch::new("Pepsi");
    w.lift = Some(55.0);
    w.bph = Some(28800);
    lib.add(&w).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.set_calibre("ETA 2824-2".into());
    app.show_log(gaining_log(0.0), "take".into(), vec![], vec![]);
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = base.join("take.flac").display().to_string();
    assert!(app.take_on_show().is_some());
    assert_eq!(app.bench.take.bph, Some(28800));

    app.pick_unsorted();
    assert!(app.take_on_show().is_none(), "the watch's take is put away");
    assert!(app.bench.recording.live.is_none());
    assert!(app.bench.take.calibre.is_empty());
    assert_eq!(app.bench.take.bph, None);
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    assert!(!app.watches_view.quick_defaults);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A new beat rate reads the take on show again at that rate, with
/// the settings as they are now, not as the take saved them.
#[test]
fn a_new_beat_rate_reads_the_take_again() {
    let dir = std::env::temp_dir().join(format!("tg-app-test-reread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let take = dir.join("take.wav");
    timegrapher_core::audio::write_wav(&take, &audio).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let finish = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    app.start_batch(&take);
    finish(&mut app);
    assert!(app.take_on_show().is_some());
    app.set_lift(49.0);
    app.change_bph(Some(21600));
    assert!(app.bench.recording.batch.is_some(), "read again");
    finish(&mut app);
    assert!(
        app.take_on_show().is_some(),
        "still on show, no Open needed"
    );
    assert_eq!(app.bench.take.bph, Some(21600));
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().bph(),
        Some(21600)
    );
    assert_eq!(app.bench.take.lift_deg, 49.0, "the settings as they were");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The readings' cards carry what a take needs: the position, Listen
/// and Save with the take's length (on the card from 1000 up; in its
/// title row below that, the reading cards keeping their captions
/// whole) and Average Over on a card of their own, the lift angle, and the beat rate's menu with the calibre: in
/// full where the window has room (1610), one control each where it
/// hasn't (1000). Nothing says Take, Pause or Resume, and no Replay is
/// offered.
#[test]
fn the_readings_cards_carry_the_take_controls() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    for w in [800.0, 1000.0, 1610.0] {
        let texts = window_texts(&mut app, &ctx, w);
        // The Calibre card's title is its Watch line, No Watch while
        // none is picked.
        let line = if w > 800.0 {
            format!("{NO_WATCH} ⏷")
        } else {
            format!("{NO_WATCH_SHORT} ⏷")
        };
        let mut wants = vec![
            "Dial Up",
            "Listen",
            "Not Set",
            "Watches",
            "Lift",
            line.as_str(),
        ];
        if w > 800.0 {
            // At 800 the beat rate heads the Calibre menu, and the lift
            // has the row: nothing finds the lift, Auto finds the rate.
            wants.push("Auto");
        }
        // The take's length shows at every width, and the reading cards
        // keep their captions whole beside it, at 800 without their "?"
        // (Hugh on #1954), never cut.
        wants.extend(["0:00", "Rate", "Amplitude", "Beat Error"]);
        if w <= 800.0 {
            // The compact Listen card's foot: the average and Wind,
            // short (Hugh on #1915).
            wants.extend(["Position", "10 s", "Wind"]);
        }
        if w > 1000.0 {
            wants.extend([
                "Current Position",
                "Dial Up",
                "‹",
                "›",
                "0:00",
                "Not Started",
                // Listen widened for Wind's third form (Hugh on #1915).
                "Avg 10 s",
                "Wind —",
                "Auto",
            ]);
        } else if w > 800.0 {
            // The take's length in the compact Listen card's title row,
            // Average Over's pop-up saying what it is, and the beat
            // rate beside the lift on the Calibre card.
            wants.extend(["Position", "10 s", "Wind", "Auto"]);
        }
        for want in wants {
            assert!(texts.iter().any(|t| t == want), "{want} at {w}: {texts:?}");
        }
        // No beats yet: the profile's level axis has no marks.
        assert!(!texts.iter().any(|t| t.starts_with("0.0000")), "{texts:?}");
        for gone in [
            "Input Clock",
            "Beat Rate",
            "Take",
            "New Take",
            "Pause",
            "Resume",
            "Replay",
            "Microphone",
        ] {
            assert!(!texts.iter().any(|t| t == gone), "{gone} at {w}: {texts:?}");
        }
        assert!(
            texts
                .iter()
                .any(|t| t.starts_with("Quick Listen · No watch · ")),
            "the status line: {texts:?}"
        );
    }
}

/// A reading with limits keeps its card's caption whole on the
/// narrowest window: a limit with no room for its chip beside the
/// caption is in the caption's hover.
#[test]
fn a_readings_limits_never_cut_its_caption() {
    let mut app = synthetic(6.0, 0.0);
    let r = app.reading().expect("a reading");
    assert!(!r.caveats.is_empty(), "6 s of beats is short");
    let ctx = themed();
    app.bench.session.listen();
    for w in [740.0, 760.0, 780.0, 800.0, 1000.0] {
        let texts = window_texts(&mut app, &ctx, w);
        for caption in ["Rate", "Amplitude", "Beat Error"] {
            // Whole, or by its short name on a narrow card (#1061).
            let short = timegrapher_core::steady_views::short_name(caption).unwrap_or(caption);
            assert!(
                texts.iter().any(|t| t == caption || t == short),
                "{caption} at {w}: {texts:?}"
            );
        }
    }
}

/// Left to right the cards read Position, Calibre, Listen, Rate,
/// Amplitude, Beat Error, at every width.
#[test]
fn the_cards_read_position_calibre_listen_then_the_readings() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    for w in [800.0, 1000.0, 1610.0] {
        let mut xs = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            xs.clear();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    xs.push((t.galley.text().to_string(), t.pos.x));
                }
            }
        }
        let at = |caption: &str| {
            xs.iter()
                .find(|(t, _)| t == caption)
                .map(|&(_, x)| x)
                .unwrap_or_else(|| panic!("{caption} at {w}: {xs:?}"))
        };
        let position = if w > 1000.0 {
            "Current Position"
        } else {
            "Position"
        };
        // The Calibre card's title is its Watch line.
        let line = if w > 800.0 {
            format!("{NO_WATCH} ⏷")
        } else {
            format!("{NO_WATCH_SHORT} ⏷")
        };
        let order = [
            position,
            line.as_str(),
            "Listen",
            "Rate",
            "Amplitude",
            "Beat Error",
        ];
        for pair in order.windows(2) {
            assert!(at(pair[0]) < at(pair[1]), "{pair:?} at {w}");
        }
    }
}

/// Cmd + arrows (Ctrl + arrows off a Mac) step the cursor in Hugh 200's
/// order, → and ↓ forward, ← and ↑ back, wrapping; Enter sets its pick
/// at once (#3286). At 10 the 45° stops come between.
#[test]
fn cmd_arrows_step_the_cursor_in_order_and_enter_sets_it() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    app.set_position(Position::DialUp);
    let cmd = egui::Modifiers::COMMAND;
    let stepped = |app: &mut TimegrapherApp, key| {
        let _ = ctx.run(key_frame(key, cmd), |ctx| app.panels(ctx));
        app.bench.test.cursor.expect("the cursor is out").at
    };
    use Position::*;
    let six = [DialDown, CrownRight, CrownUp, CrownLeft, CrownDown, DialUp];
    for (n, want) in six.into_iter().enumerate() {
        let key = if n % 2 == 0 {
            egui::Key::ArrowRight
        } else {
            egui::Key::ArrowDown
        };
        assert_eq!(stepped(&mut app, key), want, "step {n}");
    }
    assert_eq!(stepped(&mut app, egui::Key::ArrowLeft), CrownDown, "back");
    assert_eq!(stepped(&mut app, egui::Key::ArrowUp), CrownLeft, "back");
    assert_eq!(app.bench.take.position, DialUp, "nothing set yet");
    let _ = ctx.run(key_frame(egui::Key::Enter, egui::Modifiers::NONE), |ctx| {
        app.panels(ctx)
    });
    assert_eq!(app.bench.take.position, CrownLeft, "Enter sets it");
    assert_eq!(app.bench.test.cursor, None);
    app.bench.test.ten_positions = true;
    app.set_position(Position::DialDown);
    let ten = [
        CrownRight, Up1h30, CrownUp, Up4h30, CrownLeft, Up7h30, CrownDown, Up10h30, DialUp,
    ];
    for want in ten {
        assert_eq!(stepped(&mut app, egui::Key::ArrowRight), want);
    }
}

/// The cursor's pick is set 1.5 s after its last step, and not before;
/// the picker flashes from 1 s. Each step starts the wait again
/// (#3286).
#[test]
fn the_cursors_pick_is_set_at_one_and_a_half_seconds() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    app.set_position(Position::DialUp);
    let at = |time: f64, events: Vec<egui::Event>| egui::RawInput {
        time: Some(time),
        events,
        ..screen()
    };
    let cmd_right = key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND).events;
    let _ = ctx.run(at(10.0, Vec::new()), |ctx| app.panels(ctx));
    let _ = ctx.run(at(10.0, cmd_right.clone()), |ctx| app.panels(ctx));
    let _ = ctx.run(at(11.0, cmd_right), |ctx| app.panels(ctx));
    assert_eq!(
        app.bench.test.cursor.map(|c| c.at),
        Some(Position::CrownRight)
    );
    let _ = ctx.run(at(12.45, Vec::new()), |ctx| app.panels(ctx));
    assert_eq!(
        app.bench.take.position,
        Position::DialUp,
        "1.45 s after the last step"
    );
    let _ = ctx.run(at(12.5, Vec::new()), |ctx| app.panels(ctx));
    assert_eq!(
        app.bench.take.position,
        Position::CrownRight,
        "set at 1.5 s"
    );
    assert_eq!(app.bench.test.cursor, None);
}

/// The ten v1.0 keys (U, D and the hour digits) are gone: none moves the
/// watch (#3286).
#[test]
fn the_old_position_keys_do_nothing() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let start = app.bench.take.position;
    use egui::Key;
    for key in [
        Key::U,
        Key::D,
        Key::Num0,
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num6,
        Key::Num7,
        Key::Num9,
    ] {
        let _ = ctx.run(key_frame(key, egui::Modifiers::NONE), |ctx| app.panels(ctx));
        assert_eq!(app.bench.take.position, start, "{key:?}");
        assert_eq!(app.bench.test.cursor, None, "{key:?}");
    }
}

/// While a text field has the keyboard, Cmd + arrows and Enter are the
/// field's: the cursor stays in (#3286).
#[test]
fn the_cursor_waits_while_a_field_is_typed_in() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let start = app.bench.take.position;
    let mut text = String::new();
    let mut frame = |app: &mut TimegrapherApp, input| {
        let _ = ctx.run(input, |ctx| {
            egui::Window::new("field").show(ctx, |ui| {
                ui.text_edit_singleline(&mut text).request_focus();
            });
            app.panels(ctx);
        });
    };
    frame(&mut app, screen());
    frame(&mut app, screen());
    frame(
        &mut app,
        key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND),
    );
    frame(&mut app, key_frame(egui::Key::Enter, egui::Modifiers::NONE));
    assert_eq!(app.bench.test.cursor, None);
    assert_eq!(app.bench.take.position, start);
}

/// Walter's walk of #1194: with New Watch open and no field typed in,
/// the cursor's keys change nothing behind the dialog.
#[test]
fn the_cursor_waits_behind_a_dialog() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    app.watches_view.watch_form = Some(crate::watches::Form {
        watch: timegrapher_core::library::Watch::new("Test"),
        new: true,
        error: None,
    });
    let start = app.bench.take.position;
    let frame = |app: &mut TimegrapherApp, input| {
        let _ = ctx.run(input, |ctx| {
            app.panels(ctx);
            app.watch_form_dialog(ctx);
        });
    };
    frame(&mut app, screen());
    frame(&mut app, screen());
    frame(
        &mut app,
        key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND),
    );
    assert_eq!(app.bench.test.cursor, None, "no cursor behind the dialog");
    assert!(
        app.watches_view.watch_form.is_some(),
        "the dialog stays open"
    );
    assert_eq!(
        app.bench.take.position, start,
        "a key moved the watch behind the dialog"
    );
    // Closed, the key works again.
    app.watches_view.watch_form = None;
    frame(&mut app, screen());
    frame(&mut app, screen());
    frame(
        &mut app,
        key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND),
    );
    frame(&mut app, key_frame(egui::Key::Enter, egui::Modifiers::NONE));
    assert_ne!(app.bench.take.position, start);
}

/// A key press, alone or with modifiers held, for one frame.
fn key_frame(key: egui::Key, modifiers: egui::Modifiers) -> egui::RawInput {
    let press = |pressed| egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    egui::RawInput {
        modifiers,
        events: vec![press(true), press(false)],
        ..screen()
    }
}

/// Cmd+1 and Cmd+2 pick the view and never move the watch; in Watches
/// the cursor's keys move nothing either. The app opens on the Bench.
#[test]
fn cmd_1_and_2_pick_the_view_and_never_the_position() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    assert_eq!(app.watches_view.view, View::Bench);
    let start = app.bench.take.position;
    let press = |app: &mut TimegrapherApp, key, m| {
        let _ = ctx.run(key_frame(key, m), |ctx| app.panels(ctx));
    };
    press(&mut app, egui::Key::Num2, egui::Modifiers::COMMAND);
    assert_eq!(
        (app.watches_view.view, app.bench.take.position),
        (View::Watches, start)
    );
    press(&mut app, egui::Key::ArrowRight, egui::Modifiers::COMMAND);
    press(&mut app, egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.bench.take.position, start, "no positions in Watches");
    assert_eq!(app.bench.test.cursor, None);
    press(&mut app, egui::Key::Num1, egui::Modifiers::COMMAND);
    assert_eq!(
        (app.watches_view.view, app.bench.take.position),
        (View::Bench, start)
    );
}

/// The top of the window is one row (#1000): the menus, the tab row
/// (#1862, M8) and the pane icons share it, and the readings start
/// right under it. In Watches the view's toolbar is at the top of its
/// card, under that row.
#[test]
fn the_menus_switch_and_icons_share_one_row() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let at = |app: &mut TimegrapherApp| {
        let mut rects: Vec<(String, egui::Rect)> = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1440.0, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            rects = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect();
        }
        rects
    };
    let find = |rects: &[(String, egui::Rect)], text: &str| {
        rects
            .iter()
            .find(|(t, _)| t == text)
            .map(|r| r.1)
            .unwrap_or_else(|| panic!("{text}: {rects:?}"))
    };
    let bench = at(&mut app);
    let file = find(&bench, "File");
    for t in ["Station 1", "Watches", "Analysis", "Tests"] {
        let r = find(&bench, t);
        assert!(
            (r.center().y - file.center().y).abs() < 3.0,
            "{t}: {r:?} {file:?}"
        );
    }
    // The readings' titles sit just under the one row.
    let listen = find(&bench, "Listen");
    assert!(listen.top() < file.bottom() + 40.0, "{listen:?} {file:?}");
    app.watches_view.view = View::Watches;
    let watches = at(&mut app);
    let file = find(&watches, "File");
    let sort = find(&watches, "Sort");
    assert!(sort.top() > file.bottom(), "{sort:?} {file:?}");
    assert!(sort.top() < file.bottom() + 40.0, "{sort:?} {file:?}");
}

/// A menu item and its shortcut run one command, in either menu bar:
/// Cmd+, opens Settings as Settings… does, and a dimmed item does
/// nothing, from its shortcut or chosen.
#[test]
fn a_menu_item_and_its_shortcut_run_one_command() {
    use super::menus::MenuCommand;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    assert_eq!(app.settings_tab, None);
    let _ = ctx.run(
        key_frame(egui::Key::Comma, egui::Modifiers::COMMAND),
        |ctx| app.panels(ctx),
    );
    assert!(app.settings_tab.is_some());
    // Nothing is masked: Remove All Masks… is dimmed and asks nothing.
    assert!(!app.menu_enabled(MenuCommand::RemoveMasks));
    app.run_menu_command(&ctx, MenuCommand::RemoveMasks);
    assert!(!app.bench.take.remove_masks_asked);
    // Panes are the Bench's: in Watches their items are dimmed.
    app.watches_view.view = View::Watches;
    let shown = app.bench.panes_view.show_readings;
    app.run_menu_command(&ctx, MenuCommand::Readings);
    assert_eq!(app.bench.panes_view.show_readings, shown);
    app.watches_view.view = View::Bench;
    app.run_menu_command(&ctx, MenuCommand::Readings);
    assert_eq!(app.bench.panes_view.show_readings, !shown);
    assert_eq!(app.menu_checked(MenuCommand::Readings), !shown);
}

/// Unpinned, the readings are a strip: the position, the watch, the
/// take's length and the three figures, none of the cards' controls. A
/// click on it opens the full cards over the panes, which don't move;
/// Esc closes them. The pin puts the cards back in the layout, and is
/// kept; View ▸ Readings hides the strip too.
#[test]
fn the_readings_strip_opens_its_cards_over_the_panes() {
    let mut app = synthetic(40.0, 5.0);
    let ctx = themed();
    let pointer = |at: egui::Pos2, down: bool| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut events = vec![egui::Event::PointerMoved(at)];
        if down {
            events.extend([button(true), button(false)]);
        }
        events
    };
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput { events, ..screen() };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        let strip_tools = theme::tools_drawn_at(&ctx)
            .into_iter()
            .find(|(k, _)| k.starts_with("Paper Strip/"))
            .map(|(_, r)| r);
        (super::tests::painted_text(&out), strip_tools)
    };
    pass(&mut app, Vec::new());
    let (pinned, at_pinned) = pass(&mut app, Vec::new());
    assert!(
        pinned.contains("10 s") && pinned.contains("Wind"),
        "{pinned}"
    );
    // The pin, at the row's right end, unpins them.
    let pin = egui::pos2(1280.0 - 33.0, 66.0);
    pass(&mut app, pointer(pin, true));
    assert!(app.menu_checked(super::menus::MenuCommand::CompactReadings));
    pass(&mut app, pointer(pin, false));
    let (strip, at_closed) = pass(&mut app, Vec::new());
    for gone in ["Wind", "Lift"] {
        assert!(!strip.contains(gone), "{gone} in the strip: {strip}");
    }
    for shown in ["Dial Up", "Rate", "s/d", "ms", "52° · Auto 28800"] {
        assert!(strip.contains(shown), "{shown} not in the strip: {strip}");
    }
    let (closed, pinned_at) = (at_closed.unwrap(), at_pinned.unwrap());
    assert!(
        closed.top() < pinned_at.top(),
        "the strip is shorter than the cards"
    );
    // A click on the strip's Rate opens the cards over the panes.
    let rate = egui::pos2(closed.center().x, 70.0);
    pass(&mut app, pointer(rate, true));
    let (open, at_open) = pass(&mut app, pointer(rate, false));
    assert!(open.contains("Wind"), "{open}");
    assert_eq!(at_open, Some(closed), "the panes stay where they were");
    // The pointer leaving closes them (Esc is the E-STOP alone, #3285).
    pass(
        &mut app,
        vec![egui::Event::PointerMoved(egui::pos2(640.0, 700.0))],
    );
    let (shut, _) = pass(&mut app, Vec::new());
    assert!(!shut.contains("Wind"), "{shut}");
    // The pin is kept.
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(app.settings());
    assert!(!back.bench.panes_view.readings_pinned);
    // View ▸ Readings hides the strip.
    app.bench.panes_view.show_readings = false;
    pass(&mut app, Vec::new());
    let (hidden, _) = pass(&mut app, Vec::new());
    assert!(!hidden.contains("52° · Auto 28800"), "{hidden}");
}

/// Walter's walk of #1491: with the switch stored at 6 and a 45° stop
/// current, the compact card's menu offers all ten, the current one among
/// them, each by its label (#3286).
#[test]
fn the_compact_pop_up_offers_ten_while_a_45_degree_stop_is_current() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let _ = window_texts(&mut app, &ctx, 1610.0);
    app.set_position(Position::Up4h30);
    // The switch put back at 6 by hand: the 45° stop still holds ten.
    app.bench.test.ten_positions = false;
    let run = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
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
    let _ = run(&mut app, Vec::new());
    let texts = run(&mut app, Vec::new());
    // The menu names the current position; the cards are drawn before
    // the panes.
    let shown = Position::Up4h30.name_in(app.position_names);
    let set = texts
        .iter()
        .take_while(|(t, _)| t != "Paper Strip")
        .filter(|(t, _)| *t == shown)
        .map(|(_, p)| *p)
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("the menu");
    let button = |pressed| egui::Event::PointerButton {
        pos: set,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = run(
        &mut app,
        vec![egui::Event::PointerMoved(set), button(true), button(false)],
    );
    let _ = run(&mut app, Vec::new());
    // Each item inside the pop-up's clip, none scrolled out of view:
    // egui still emits a clipped item's text.
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| app.panels(ctx));
    let labels: Vec<&str> = Position::TEN.iter().map(|p| p.label()).collect();
    let items: Vec<(String, bool, egui::Pos2)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if labels.contains(&t.galley.text()) => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                let seen = c.clip_rect.contains_rect(r);
                Some((t.galley.text().to_string(), seen, r.center()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(items.len(), 10, "{items:?}");
    assert!(items.iter().all(|(_, seen, _)| *seen), "{items:?}");
    assert!(
        items.iter().any(|(t, ..)| t == "4:30 Up (4H30)"),
        "{items:?}"
    );
    // A pick from the menu is set at once, with no wait (#3286).
    let (_, _, at) = (items.iter())
        .find(|(t, ..)| t == "1:30 Up (1H30)")
        .expect("1:30 Up");
    let button = |pressed| egui::Event::PointerButton {
        pos: *at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = run(
        &mut app,
        vec![egui::Event::PointerMoved(*at), button(true), button(false)],
    );
    assert_eq!(app.bench.take.position, Position::Up1h30);
    assert_eq!(app.bench.test.cursor, None);
}

/// With no watch, every width of the readings strip's watch cell keeps
/// the lift angle beside the beat rate, the narrowest too, the angle
/// first, and the narrowest the beat rate without "Auto " (Peter, #1526;
/// Hugh): a watchmaker checks both at a glance.
#[test]
fn the_strip_keeps_the_lift_beside_the_beat_rate_with_no_watch() {
    let app = synthetic(40.0, 5.0);
    assert!(app.open_watch().is_none());
    let (angle, _, bare) = app.watch_facts();
    for choice in app.watch_pieces() {
        let words: Vec<&str> = choice.iter().map(|(w, _, _)| w.as_str()).collect();
        let text = words.join(" ");
        let a = text.find(&angle).expect("the lift angle at every width");
        let b = text.find(&bare).expect("the beat rate at every width");
        assert!(a < b, "the angle comes first: {text}");
        assert!(
            choice.iter().all(|(_, size, _)| *size >= 13.0),
            "one type size: {text}"
        );
    }
    let narrowest = app.watch_pieces().pop().unwrap();
    assert_eq!(narrowest[1].0, bare, "the narrowest gives the rate alone");
}

/// The beat rate's two parts: "Auto" for a rate found by listening, then
/// the rate, which the strip writes alone where it is narrow (#1526); off
/// every standard rate, the rate heard (Hugh 65 on #2432), with or without
/// a calibre, whose rate a take on Auto is not read at.
#[test]
fn a_found_beat_rate_is_auto_then_the_rate() {
    use timegrapher_core::set_rate::AutoRate::{Found, Heard};
    let mut app = synthetic(40.0, 5.0);
    app.bench.take.bph = None;
    let auto = |rate: &str| (Some("Auto"), rate.to_string());
    let heard = Some(Heard(17_571.4));
    for calibre in ["", "Audemars Piguet 2121"] {
        app.bench.take.calibre = calibre.into();
        assert!(!app.bph_set_by_calibre(), "{calibre}");
        assert_eq!(app.bph_parts(Some(Found(18000))), auto("18000"));
        assert_eq!(app.bph_shown(Some(Found(18000))), "Auto 18000");
        assert_eq!(app.bph_parts(heard), auto("17571 heard"));
        assert_eq!(app.bph_shown(heard), "Auto 17571 heard");
        assert_eq!(app.bph_parts(None), auto(""));
        assert_eq!(app.bph_shown(None), "Auto");
    }
    // The Beat Rate row heading the Calibre menu where the card is narrow.
    let row = listen_card::rate_row_words;
    assert_eq!(row(None, None), "Beat Rate: Auto");
    assert_eq!(
        row(None, Some(Found(18000))),
        "Beat Rate: Auto, 18000 found"
    );
    assert_eq!(row(None, heard), "Beat Rate: Auto, 17571 heard");
    assert_eq!(row(Some(18000), heard), "Beat Rate: 18000 bph");
    // Read at the calibre's rate, the calibre sets it.
    app.bench.take.bph = Some(19800);
    assert!(app.bph_set_by_calibre());
    assert_eq!(app.bph_shown(heard), "19800 bph");
    app.bench.take.calibre.clear();
    app.bench.take.bph = Some(21600);
    let set = (None, "21600 bph".to_string());
    assert_eq!(app.bph_parts(Some(Found(28800))), set);
}

/// With no watch, hovering the strip's watch cell shows one tooltip: the
/// calibre, lift angle and beat rate in full, then what a click does,
/// never the strip's tooltip on top of a second one (Hugh, #1526).
#[test]
fn the_strip_watch_cell_shows_one_tooltip() {
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.readings_pinned = false;
    let ctx = themed();
    // A second a frame, so a still pointer is past the hover's delay.
    let mut time = 0.0;
    let mut pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            time: Some(time),
            ..screen()
        };
        time += 1.0;
        let out = ctx.run(input, |ctx| app.panels(ctx));
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    pass(&mut app, Vec::new());
    let (angle, _, _) = app.watch_facts();
    let at = pass(&mut app, Vec::new())
        .into_iter()
        .find(|(t, _)| t.starts_with(&angle))
        .map(|(_, p)| p + egui::vec2(4.0, 6.0))
        .expect("the watch cell's lift angle");
    pass(&mut app, vec![egui::Event::PointerMoved(at)]);
    pass(&mut app, Vec::new());
    let shown = pass(&mut app, Vec::new());
    let tips: Vec<&String> = shown
        .iter()
        .map(|(t, _)| t)
        .filter(|t| t.contains("Open the readings' cards"))
        .collect();
    assert_eq!(tips.len(), 1, "one tooltip: {tips:?}");
    assert!(tips[0].contains(&app.watch_detail()), "{tips:?}");
    let details = shown
        .iter()
        .filter(|(t, _)| t.contains(&app.watch_detail()))
        .count();
    assert_eq!(details, 1, "the full facts once");
}

/// The beat rate found is that of the reading shown, where it hears a
/// watch (Norm, #1972): 20 s of the empty stand's noise, then a watch.
/// The newest reading hears it, "Auto 28800"; the strip moved back into
/// the noise reads "Auto" alone, though the engine and the reading there
/// still carry the rate it listens at.
#[test]
fn the_beat_rate_found_comes_from_the_reading_shown() {
    use timegrapher_core::synth::{generate, noise_rms, Rng, SynthConfig, SCALE};
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "stand, then a watch".into());
    let rms = noise_rms(SynthConfig::default().snr_db) * SCALE;
    let mut rng = Rng::new(1);
    let mut sound: Vec<f32> = (0..20 * 48000)
        .map(|_| (rms * rng.normal()) as f32)
        .collect();
    let watch = SynthConfig {
        duration_s: 40.0,
        ..Default::default()
    };
    sound.extend(generate(&watch, |_| 280.0, |_| 0.0).samples);
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in sound.chunks(960) {
        live.push(b);
    }
    app.poll();
    assert_eq!(app.watch_facts().1, "Auto 28800");
    // A calibre that beats at another rate says so beside a watch heard,
    // on Auto (Hugh 65 on #2432); read at its rate, nothing.
    app.bench.take.calibre = "Hangzhou HZ2B00A".into();
    let cb = app.cal.bph("Hangzhou HZ2B00A").unwrap();
    assert_eq!(
        app.calibre_chips(),
        vec![(
            format!("Hangzhou HZ2B00A is {cb} bph"),
            format!(
                "The Hangzhou HZ2B00A beats at {cb} bph. This take is read on Auto: 28800 bph \
                 found. Pick the calibre again to read the take at {cb} bph."
            )
        )]
    );
    app.bench.take.bph = Some(18000);
    assert_eq!(
        app.calibre_chips()[0].1,
        format!(
            "The Hangzhou HZ2B00A beats at {cb} bph. This take is read at 18000 bph. Pick the \
             calibre again to read the take at {cb} bph."
        )
    );
    app.bench.take.bph = Some(cb);
    assert!(app.calibre_chips().is_empty(), "read at the calibre's rate");
    app.bench.take.bph = None;
    // On Auto, found at the calibre's own rate: no chip, the bare name.
    app.bench.take.calibre = "ETA 2824-2".into();
    assert_eq!(app.cal.bph("ETA 2824-2"), Some(28800));
    assert!(
        app.calibre_chips().is_empty(),
        "found at the calibre's rate"
    );
    assert_eq!(app.calibre_line_words().0, "ETA 2824-2");
    app.bench.take.calibre.clear();
    app.bench.panes_view.strip_end = Some(15.0);
    let r = app.card_reading().unwrap();
    assert!(!r.watch_heard, "{} s: {:?}", r.time_s, r.caveats);
    assert_eq!(r.bph, Some(28800), "the rate listened at");
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().bph(),
        Some(28800)
    );
    assert_eq!(app.bph_heard(), None);
    assert_eq!(app.watch_facts().1, "Auto");
    app.bench.take.calibre = "Hangzhou HZ2B00A".into();
    assert!(app.calibre_chips().is_empty(), "no watch heard to differ");
}

/// At 800 wide, early in a take, while its short-span chip shows, no
/// reading card's caption is cut to "…": each is drawn whole, as laid
/// out, not only as asked for (#2007, beyond #1954).
#[test]
fn no_reading_caption_is_cut_at_800_early_in_a_take() {
    let mut app = synthetic(6.0, 0.0);
    app.bench.session.listen();
    let ctx = themed();
    for w in [800.0, 1000.0] {
        let mut shown = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            shown = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => {
                        Some(t.galley.rows.iter().map(|r| r.text()).collect::<String>())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        for caption in ["Rate", "Amplitude", "Beat Error"] {
            assert!(
                shown.iter().any(|t| t == caption),
                "{caption} at {w}: {shown:?}"
            );
        }
    }
}

/// A short Listen that hears nothing, stopped (#2181): the beat rate
/// reads "Auto", never "Auto 0", while it listens and once the take
/// stopped is read whole. The input sends digital silence, as one the
/// app may not use yet does. No beats means no rate, and 0 bph is not a
/// beat rate.
#[test]
fn a_silent_listen_stopped_reads_auto_not_auto_0() {
    a_listen_stopped_reads_auto("silent-listen", |_| vec![0.0; 960]);
}

/// 5 s of quiet hiss, stopped (#2548): a rate guessed from noise is no
/// rate heard, so the beat rate reads "Auto" while it listens and once
/// the Stop read is in, never "Auto 72000" (Norm on #2548).
#[test]
fn a_hiss_listen_stopped_reads_auto_not_a_guessed_rate() {
    let mut seed: u64 = 0x2548;
    a_listen_stopped_reads_auto("hiss-listen", move |_| {
        (0..960)
            .map(|_| {
                // xorshift64*: uniform hiss of ±0.001.
                seed ^= seed >> 12;
                seed ^= seed << 25;
                seed ^= seed >> 27;
                let u =
                    (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64;
                (0.001 * (2.0 * u - 1.0)) as f32
            })
            .collect()
    });
}

/// A 5 s Listen of the blocks `block` gives, stopped: the beat rate
/// reads "Auto", alone, while it listens and once the take stopped is
/// read whole.
fn a_listen_stopped_reads_auto(name: &str, mut block: impl FnMut(u64) -> Vec<f32>) {
    use super::tests::{queued_capture, save_failure_fixture};
    let (mut app, base) = save_failure_fixture(name);
    let tx = queued_capture(&mut app, &base);
    // 5 s after the fixture's first second, as Shane's 4 to 6 s.
    for k in 0..250_u64 {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: block(k),
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k),
        }))
        .unwrap();
    }
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    let ctx = themed();
    let auto = |app: &mut TimegrapherApp, when: &str| {
        assert_eq!(app.bph_heard(), None, "{when}");
        assert_eq!(app.watch_facts().1, "Auto", "{when}");
        let texts = window_texts(app, &ctx, 1610.0);
        assert!(texts.iter().any(|t| t == "Auto"), "{when}: {texts:?}");
        assert!(
            !texts.iter().any(|t| t.starts_with("Auto ") || t == "0 bph"),
            "{when}: {texts:?}"
        );
    };
    auto(&mut app, "listening");
    app.stop_listening();
    let t = Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(t.elapsed().as_secs() < 60, "the Stop read");
        std::thread::sleep(Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(
        app.stopped_take().is_some(),
        "the take stopped is read whole: {:?}",
        app.message
    );
    auto(&mut app, "stopped");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch whose calibre the table knows, on Auto, says so in its
/// calibre line's hover, and not that the calibre sets the beat rate
/// (Hugh 65 on #2432); read at the calibre's rate, today's words.
#[test]
fn a_watchs_calibre_line_on_auto_says_auto() {
    let base = std::env::temp_dir().join(format!("tg-calibre-line-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut w = library::Watch::new("Royal Oak");
    w.calibre = Some("Audemars Piguet 2121".into());
    lib.add(&w).unwrap();
    let id = lib.find("Royal Oak").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&id);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(app.bench.take.bph, Some(19800));
    assert_eq!(app.read_on_auto_words(), None, "a rate is set");
    assert_eq!(
        app.calibre_line_words(),
        (
            "Audemars Piguet 2121".to_string(),
            "Audemars Piguet 2121: 19800 bph, lift 56°. The watch's calibre sets the beat rate \
             and lift angle. Edit… on the watch changes them."
                .to_string()
        )
    );
    app.bench.take.bph = None;
    assert_eq!(
        app.calibre_line_words().1,
        "The Audemars Piguet 2121 beats at 19800 bph. This take is read on Auto.\n\nThe \
         watch's calibre sets the lift angle: 56°. Edit… on the watch changes it."
    );
    assert_eq!(
        app.read_on_auto_words().unwrap(),
        "The Audemars Piguet 2121 beats at 19800 bph. This take is read on Auto."
    );
    // The Rate and Lift row's fact on Auto with no watch heard: Auto,
    // never the calibre's rate (Hugh 65's nit 1).
    assert!(
        app.bph_set_by_calibre(),
        "the watch's calibre: text, not a pop-up"
    );
    assert_eq!(
        app.bph_parts(app.auto_rate()),
        (Some("Auto"), String::new())
    );
    assert_eq!(app.bph_shown(app.auto_rate()), "Auto");
}

/// A card that says "No Beats Heard" draws no sparkline, as the cards of a
/// reading with no watch in it draw none: a watch heard for a minute,
/// then 20 s of silence, then the watch again, with the strip moved back
/// into the silence, leaves the heard seconds in the sparklines' minute,
/// but the cards draw none of them (#2627).
#[test]
fn a_card_that_says_no_beats_heard_draws_no_sparkline() {
    let ctx = themed();
    let mut app = synthetic(60.0, 20.0);
    let again = generate(
        &SynthConfig {
            duration_s: 20.0,
            rate_s_per_day: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let live = app.bench.recording.live.as_mut().expect("live");
    for _ in 0..20 * 50 {
        live.push(&[0.0_f32; 960]);
    }
    for b in again.samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app.refresh_trend();
    // The strip's newest edge in the silence, as the cards then read it.
    app.bench.panes_view.strip_end = Some(75.0);
    assert!(!app.running());
    let r = app.card_reading().expect("a reading");
    assert!(r.no_beat(), "{r:?}");
    // The sparklines' own seconds still hold the heard minute's rates.
    let rates = app
        .spark_trend(&r)
        .iter()
        .filter(|p| p.heard && p.rate_s_per_day.is_some())
        .count();
    assert!(rates >= 2, "{rates}");
    let (text, traced) = trace_colours_painted(&app, &ctx);
    assert_eq!(
        super::readouts_tests::painted(&text, "No Beats"),
        3,
        "{text}"
    );
    assert_eq!(super::readouts_tests::painted(&text, "Heard"), 3, "{text}");
    assert_eq!(traced, [false; 3], "trace shapes: {text}");
    // At the newest edge, the watch heard again: each card draws its own.
    app.bench.panes_view.strip_end = None;
    assert!(!app.card_reading().expect("a reading").no_beat());
    let (text, traced) = trace_colours_painted(&app, &ctx);
    assert_eq!(traced, [true; 3], "trace shapes: {text}");
}

/// The reading cards painted once: their text, and whether a line or dot
/// in each trace colour (Rate, Amplitude, Beat Error) was drawn.
fn trace_colours_painted(app: &TimegrapherApp, ctx: &egui::Context) -> (String, [bool; 3]) {
    let mut drawn = Vec::new();
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let pal = theme::pal(ui);
            drawn = vec![pal.trace_rate, pal.trace_amplitude, pal.trace_beat_error];
            let _ = app.readouts(ui);
        });
    });
    let traced = std::array::from_fn(|i| {
        out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Path(p) => p.stroke.color == egui::epaint::ColorMode::Solid(drawn[i]),
            egui::Shape::Circle(c) => c.fill == drawn[i],
            _ => false,
        })
    });
    (painted_text(&out), traced)
}

/// A reading heard as no watch for `reason`: beats found (a beat rate,
/// beats used), none a watch's.
fn no_watch_reading(
    reason: timegrapher_core::measure::NoWatchReason,
) -> timegrapher_core::live::LiveReading {
    use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
    let mut r = LiveAnalyzer::new(48_000, LiveConfig::default()).reading(2.0);
    r.bph = Some(28_800);
    r.beats_used = 80;
    r.watch_heard = false;
    r.finding_beat = false;
    r.jitter_us = Some(900.0);
    r.caveats = vec![timegrapher_core::measure::Caveat::NoWatch { reason }];
    r
}

/// No regular beat because the beats' sound shows no unlock or drop
/// (#2119): the cards' hover, as the cards take it, explains that reason,
/// not the timing scatter, which is another verdict.
#[test]
fn the_cards_no_watch_hover_explains_its_own_reason() {
    use timegrapher_core::measure::{NoWatchReason, NO_WATCH_TITLE};
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let r = no_watch_reading(NoWatchReason::NoBeatSound);
    let why = NoWatchReason::NoBeatSound.why_text().expect("a reason");
    let (_, heard, unheard) = app.cards_state(Some(r));
    assert!(!heard);
    assert_eq!(
        unheard,
        Some((
            NO_WATCH_TITLE.to_string(),
            format!(
                "No regular beat found (neither the Tick's nor the Tock's sound shows an \
                 unlock or a drop).\n\n{why}"
            )
        ))
    );
}

/// A watch that stops (#3375): a reading whose fitted beats stop early in
/// its window reads No Regular Beat on every card, never a bare unit, and
/// its hover gives Hugh 211's sentence word for word.
#[test]
fn a_watch_that_stops_reads_no_regular_beat_on_the_cards() {
    use timegrapher_core::measure::{NoWatchReason, NO_WATCH_TITLE};
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut r = no_watch_reading(NoWatchReason::StopsEarly);
    r.fit_waiting = true;
    let (_, heard, unheard) = app.cards_state(Some(r));
    assert!(!heard);
    let (title, hover) = unheard.expect("words in the figures' place");
    assert_eq!(title, NO_WATCH_TITLE);
    assert!(
        hover.starts_with("No regular beat found (too few beats to time).\n\n"),
        "{hover}"
    );
    assert!(
        hover.contains(
            "The beats heard stop early in this window, as when a watch stops or is lifted \
             off the stand."
        ),
        "{hover}"
    );
}

/// The strip's no-watch card (#2119): its hover explains its own line's
/// reason, none for a run too short, whose line says it all (Hugh on
/// #2311); under it, a stopped take speaks of the whole take, a
/// microphone take too, which Stop leaves paused (Walter 117 on #2776).
#[test]
fn the_strip_no_watch_card_explains_its_own_reason() {
    use super::readouts::no_watch_below;
    use timegrapher_core::measure::{Caveat, NoWatchReason};
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let card = |app: &TimegrapherApp, reason| app.no_watch_words(Some(&no_watch_reading(reason)));
    let (line, below, hover) = card(&app, NoWatchReason::NoBeatSound);
    assert_eq!(
        line,
        "No regular beat found (neither the Tick's nor the Tock's sound shows an unlock or \
         a drop)"
    );
    assert_eq!(below, no_watch_below(false));
    assert_eq!(hover, NoWatchReason::NoBeatSound.why_text());
    assert!(hover.is_some());
    let (_, _, hover) = card(&app, NoWatchReason::Scatter);
    assert_eq!(hover, NoWatchReason::Scatter.why_text());
    let (line, _, hover) = card(&app, NoWatchReason::TooShort);
    assert!(line.contains("no run of them lasted"), "{line}");
    assert_eq!(hover, None);
    app.bench.session.listen();
    app.bench
        .session
        .pause(0.0)
        .expect("a listening take stops as a pause")
        .expect("no recorder to close");
    assert!(app.bench.session.paused() && !app.running());
    let (_, below, _) = card(&app, NoWatchReason::NoBeatSound);
    assert_eq!(below, no_watch_below(false));
    // Heard at another rate than the one set: the Calibre card's rate
    // doesn't read a stopped take, so nothing says to set it (#3743).
    let mut other = no_watch_reading(NoWatchReason::Scatter);
    other
        .caveats
        .push(Caveat::SetRateDisagrees { heard: 28_800 });
    let (line, below, _) = app.no_watch_words(Some(&other));
    assert_eq!(line, "Heard at 28800 bph, not at the beat rate set");
    assert_eq!(below, no_watch_below(false));
    // Listening: the sound so far, as more can come.
    let base = std::env::temp_dir().join(format!("tg-no-watch-card-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "listening".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    assert!(app.running());
    let (_, below, _) = card(&app, NoWatchReason::NoBeatSound);
    assert_eq!(below, no_watch_below(true));
    // Heard at another rate than the one set, it says what to do, as
    // waiting won't help (#3743).
    let (line, below, _) = app.no_watch_words(Some(&other));
    assert_eq!(line, "Heard at 28800 bph, not at the beat rate set");
    assert_eq!(
        below,
        "To read it, set the beat rate to 28800 on the Calibre card, or check that the \
         right watch is picked there."
    );
    let _ = std::fs::remove_dir_all(base);
}

/// An opened recording whose beats scatter like noise (#2119): the
/// strip's no-watch card speaks of the whole recording, as nothing more
/// will come, never of "the sound so far"; listening, it still says what
/// comes once a regular beat is found.
#[test]
fn an_opened_recording_with_no_regular_beat_is_not_read_so_far() {
    use super::readouts::no_watch_below;
    use timegrapher_core::beats::Beat;
    use timegrapher_core::measure::{self, NoWatchReason};
    let ctx = themed();
    let mut app = synthetic(30.0, 5.0);
    let mut seed = 2_119_u32;
    let beats = (0..480_i64)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let jitter = ((seed >> 8) as f64 / (1 << 24) as f64 - 0.5) * 0.03;
            Beat {
                index: i,
                time: 0.5 + i as f64 * 0.125 + jitter,
                quality: 1.0,
            }
        })
        .collect();
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: 61.0,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::from_log(
        log,
        timegrapher_core::live::LiveConfig::default(),
    ));
    app.bench.results.trend.clear();
    assert!(!app.running());
    assert!(app.no_watch_yet());
    let r = app.reading().expect("a reading");
    assert_eq!(
        measure::no_watch_reason_in(&r.caveats),
        Some(NoWatchReason::Scatter)
    );
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.no_watch(ui));
    });
    let said = painted_text(&out).replace('\n', " ");
    assert!(
        said.contains("No regular beat found (timing scatter"),
        "{said}"
    );
    assert!(said.contains(no_watch_below(false)), "{said}");
    assert!(!said.contains("so far"), "{said}");
    assert_eq!(
        no_watch_below(false),
        "No regular beat was found anywhere in this take, so it has no readings or charts."
    );
    assert!(no_watch_below(true).contains("so far"));
}

/// The note over the strip's faint dots says "yet" only while listening:
/// once stopped or opened it speaks of the whole take (#2777).
#[test]
fn the_faint_dots_note_of_a_take_that_is_over_never_says_yet() {
    let mut app = synthetic(30.0, 5.0);
    let live = app.bench.recording.live.as_ref().unwrap();
    let dots = live.beats()[..3].to_vec();
    assert!(!app.running());
    let note = |app: &TimegrapherApp| app.strip_note_shown(true, &dots, false, 30.0);
    assert_eq!(
        note(&app).as_deref(),
        Some(
            "No regular beat was found anywhere in this take. The faint dots are sounds that \
             might be beats."
        )
    );
    let beating = app.strip_note_shown(false, &dots, false, 30.0);
    assert_eq!(beating, None, "nothing over a strip with a regular beat");
    let base = std::env::temp_dir().join(format!("tg-faint-dots-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let heard = app.bench.recording.live.take();
    app.reset_session(48000, "listening".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.bench.recording.live = heard;
    assert!(app.running());
    assert_eq!(
        note(&app).as_deref(),
        Some("No regular beat found yet. The faint dots are sounds that might be beats.")
    );
    let _ = std::fs::remove_dir_all(base);
}

/// Listening, with `secs` of a watch heard: the last beat a little before
/// the end of the sound.
fn listening_to_a_watch(
    base: &std::path::Path,
    secs: f64,
) -> (
    TimegrapherApp,
    std::sync::mpsc::Sender<timegrapher_core::capture::Event>,
) {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "settle-count".into());
    let tx = super::tests::queued_capture(&mut app, base);
    let cfg = SynthConfig {
        duration_s: secs,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().expect("live");
    audio.samples.chunks(960).for_each(|b| {
        live.push(b);
    });
    let sound = live.duration_s();
    assert!(app.latest_s() < sound, "the last beat lags the sound");
    app.bench.session.set_settle_s(10.0);
    (app, tx)
}

/// A Positions Test's opening 10 s settle, started at the sound's end,
/// counts from "10 s" on the cards and in its pane alike, though the
/// last beat lags the sound: counted from the last beat it said "11 s"
/// (#2152; Walter on #2051).
#[test]
fn a_ten_second_settle_counts_from_ten() {
    use timegrapher_core::measure::Wait;
    let base = std::env::temp_dir().join(format!("tg-settle-ten-{}", std::process::id()));
    let (mut app, tx) = listening_to_a_watch(&base, 8.1);
    let sound = app
        .bench
        .recording
        .live
        .as_ref()
        .expect("live")
        .duration_s();
    let mut test = guided::Test::new().timed(10.0, 60.0);
    let ticked = test.tick(sound);
    app.bench.test.guided = Some(test);
    let (title, _) = app.waiting(None).expect("a wait");
    assert_eq!(title, "Settling, 10 s");
    let Some(guided::Phase::Settling(pane)) = app.shown_phase(Some(ticked)) else {
        panic!("settling");
    };
    assert_eq!(Wait::Settling { left_s: pane }.title(), title);
    assert!((pane - 10.0).abs() < 1e-9, "{pane}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// After a move, the cards count the settle by the sound, the clock the
/// move settles on, not to the last beat; over by the sound, they say no
/// more than its last second while the last beat catches up (#2152).
#[test]
fn a_moves_settle_counts_by_the_sound() {
    let base = std::env::temp_dir().join(format!("tg-settle-move-{}", std::process::id()));
    let (mut app, tx) = listening_to_a_watch(&base, 8.1);
    let live = app.bench.recording.live.as_mut().expect("live");
    live.new_stretch();
    let at = live.duration_s();
    app.bench.session.start_settle(at);
    let cfg = SynthConfig {
        duration_s: 12.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let (first, rest) = audio.samples.split_at(3 * 48_000);
    let push = |app: &mut TimegrapherApp, x: &[f32]| {
        let live = app.bench.recording.live.as_mut().expect("live");
        x.chunks(960).for_each(|b| {
            live.push(b);
        });
    };
    push(&mut app, first);
    let sound = app
        .bench
        .recording
        .live
        .as_ref()
        .expect("live")
        .duration_s();
    let by_sound = app.settle_left_at(sound).expect("settling by the sound");
    let by_beat = app.settling_left().expect("settling by the last beat");
    assert!(by_beat > by_sound, "{by_beat} after {by_sound}");
    assert_eq!(app.settle_count(), Some(by_sound));
    // Not listening, the count is the last beat's, as the readings are.
    let capture = app.bench.recording.capture.take();
    assert_eq!(app.settle_count(), Some(by_beat));
    app.bench.recording.capture = capture;
    let (_, over) = rest.split_at(rest.len() - 48_000 * 2);
    push(&mut app, &rest[..rest.len() - over.len()]);
    let sound = app
        .bench
        .recording
        .live
        .as_ref()
        .expect("live")
        .duration_s();
    assert!(sound >= at + 10.0, "{sound}");
    // Over by the sound, not yet by the last beat: the last second.
    assert!(app.settling_left().is_some(), "{}", app.latest_s());
    let last = app.settle_count().expect("still counted");
    let words = timegrapher_core::measure::Wait::Settling { left_s: last }.title();
    assert_eq!(words, "Settling, 1 s");

    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Typed angles on the Current Position card (Hugh 180): their name,
/// then under it their angles alone, "tilt 30°, rotation 90°", never
/// the name twice; at 6 and at 10, wide and narrow, and compact, every
/// line drawn whole inside its clip, folding where it doesn't fit.
#[test]
fn the_position_card_gives_typed_angles_name_then_angles_whole() {
    let ctx = themed();
    let name = "Crown Up Tilted 30 Right";
    let core = timegrapher_core::stop::Stop::typed(name, 30.0, 90.0)
        .ok()
        .and_then(|s| s.key())
        .expect("typed angles have a key");
    let typed = Position::of_core(core).expect("an app position");
    for ten in [false, true] {
        for w in [1610.0, 1280.0, 1000.0, 800.0] {
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.bench.take.position = typed;
            app.bench.test.ten_positions = ten;
            let mut drawn = Vec::new();
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(w, 800.0),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| app.panels(ctx));
                drawn = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(t) => Some((
                            t.galley.text().to_string(),
                            t.galley.rect.translate(t.pos.to_vec2()),
                            c.clip_rect,
                        )),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            let at = format!("ten {ten} at {w}");
            let compact = drawn.iter().any(|(t, ..)| t == "Position");
            let (_, rect, clip) = drawn
                .iter()
                .find(|(t, ..)| t == name)
                .unwrap_or_else(|| panic!("{at}: the name, whole: {drawn:?}"));
            assert!(
                clip.contains_rect(rect.shrink(0.5)),
                "{at}: name {rect:?} cut by {clip:?}"
            );
            let clear = |of: &str, rect: egui::Rect| {
                for (t, r, _) in &drawn {
                    assert!(
                        t == of || !r.shrink(0.5).intersects(rect.shrink(0.5)),
                        "{at}: {of} {rect:?} over {t} {r:?}"
                    );
                }
            };
            clear(name, *rect);
            assert!(
                !drawn.iter().any(|(t, ..)| t.contains("(tilt 30°")),
                "{at}: {drawn:?}"
            );
            if compact {
                continue;
            }
            let (_, rect, clip) = drawn
                .iter()
                .find(|(t, ..)| t == "tilt 30°, rotation 90°")
                .unwrap_or_else(|| panic!("{at}: the angles, whole: {drawn:?}"));
            assert!(
                clip.contains_rect(rect.shrink(0.5)),
                "{at}: angles {rect:?} cut by {clip:?}"
            );
            clear("tilt 30°, rotation 90°", *rect);
        }
    }
}

/// A cursor's wait ends with the bench on show: stepped just before
/// another bench is shown, nothing is set on coming back, however long
/// after (Vernon 360 on #3290).
#[test]
fn a_cursor_left_on_a_bench_is_never_set_on_coming_back() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    let ctx = themed();
    app.set_position(Position::DialUp);
    let at = |time: f64, events: Vec<egui::Event>| egui::RawInput {
        time: Some(time),
        events,
        ..screen()
    };
    let cmd_right = key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND).events;
    let _ = ctx.run(at(10.0, Vec::new()), |ctx| app.panels(ctx));
    let _ = ctx.run(at(10.0, cmd_right), |ctx| app.panels(ctx));
    assert!(app.bench.test.cursor.is_some());
    app.show_bench(1);
    app.show_bench(0);
    let _ = ctx.run(at(61.0, Vec::new()), |ctx| app.panels(ctx));
    assert_eq!(app.bench.take.position, Position::DialUp);
    assert_eq!(app.bench.test.cursor, None);
}

/// Where the position can't be set (a take on show), Cmd + arrows and
/// Enter set nothing and leave no cursor (Vernon 360 on #3290).
#[test]
fn the_cursor_sets_nothing_on_a_take_on_show() {
    let mut app = synthetic(20.0, 0.0);
    assert!(!app.position_editable());
    let ctx = themed();
    let start = app.bench.take.position;
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    let cmd_right = key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND);
    let _ = ctx.run(cmd_right, |ctx| app.panels(ctx));
    assert_eq!(app.bench.test.cursor, None);
    let enter = key_frame(egui::Key::Enter, egui::Modifiers::NONE);
    let _ = ctx.run(enter, |ctx| app.panels(ctx));
    assert_eq!(app.bench.take.position, start);
    assert_eq!(app.bench.test.cursor, None);
}

/// The E-STOP drops the cursor: a step still waiting never lands on a
/// held stand (Hugh 200 on #3290).
#[test]
fn the_e_stop_drops_a_waiting_step() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(crate::app::stand_row::tests::sim_stand(1));
    let ctx = themed();
    app.set_position(Position::DialUp);
    let at = |time: f64, events: Vec<egui::Event>| egui::RawInput {
        time: Some(time),
        events,
        ..screen()
    };
    let cmd_right = key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND).events;
    let _ = ctx.run(at(10.0, Vec::new()), |ctx| app.panels(ctx));
    let _ = ctx.run(at(10.0, cmd_right), |ctx| app.panels(ctx));
    assert!(app.bench.test.cursor.is_some());
    app.e_stop();
    assert_eq!(app.bench.test.cursor, None);
    let _ = ctx.run(at(20.0, Vec::new()), |ctx| app.panels(ctx));
    assert_eq!(app.bench.take.position, Position::DialUp);
}

/// One frame at `time` with `events`, its texts and their rects, in
/// the order drawn.
fn timed_texts(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    time: f64,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    let input = egui::RawInput {
        time: Some(time),
        events,
        ..screen()
    };
    let out = ctx.run(input, |ctx| app.panels(ctx));
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// A click at `at`: the pointer there, pressed and let go.
fn click_events(at: egui::Pos2) -> Vec<egui::Event> {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(at), button(true), button(false)]
}

/// The cursor's keys are Cmd + arrows and a plain Enter alone: a plain →
/// steps no cursor, and Shift + Enter sets no pick (Vernon 360 on
/// #3290). Plain arrows are other panes' keys.
#[test]
fn plain_arrows_and_shift_enter_leave_the_cursor_alone() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    app.set_position(Position::DialUp);
    let at = |time: f64, events: Vec<egui::Event>| egui::RawInput {
        time: Some(time),
        events,
        ..screen()
    };
    let key = |k, m| key_frame(k, m).events;
    let _ = ctx.run(at(10.0, Vec::new()), |ctx| app.panels(ctx));
    let plain = key(egui::Key::ArrowRight, egui::Modifiers::NONE);
    let _ = ctx.run(at(10.0, plain), |ctx| app.panels(ctx));
    assert_eq!(app.bench.test.cursor, None, "a plain → steps nothing");
    let cmd_right = key(egui::Key::ArrowRight, egui::Modifiers::COMMAND);
    let _ = ctx.run(at(10.1, cmd_right), |ctx| app.panels(ctx));
    assert!(app.bench.test.cursor.is_some());
    let shift_enter = key(egui::Key::Enter, egui::Modifiers::SHIFT);
    let _ = ctx.run(at(10.2, shift_enter), |ctx| app.panels(ctx));
    assert_eq!(app.bench.take.position, Position::DialUp, "Shift + Enter");
    assert!(app.bench.test.cursor.is_some(), "still waiting");
}

/// The 6 | 10 switch drops the cursor: at 10, stepped to 1:30 Up, then
/// switched to 6, nothing is set when the wait would have ended (Vernon
/// 360 on #3290).
#[test]
fn the_six_ten_switch_drops_the_cursor() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    app.bench.test.ten_positions = true;
    app.set_position(Position::CrownRight);
    let _ = timed_texts(&mut app, &ctx, 10.0, Vec::new());
    let cmd_right = key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND).events;
    let texts = timed_texts(&mut app, &ctx, 10.0, cmd_right);
    assert_eq!(app.bench.test.cursor.map(|c| c.at), Some(Position::Up1h30));
    let ten = (texts.iter())
        .find(|(t, _)| t == "10")
        .map(|(_, r)| *r)
        .expect("the switch's 10");
    let six = (texts.iter())
        .filter(|(t, r)| t == "6" && (r.center().y - ten.center().y).abs() < 2.0)
        .map(|(_, r)| r.center())
        .next()
        .expect("the switch's 6");
    let _ = timed_texts(&mut app, &ctx, 10.2, click_events(six));
    assert!(!app.bench.test.ten_positions, "switched to 6");
    assert_eq!(app.bench.test.cursor, None);
    let _ = timed_texts(&mut app, &ctx, 12.0, Vec::new());
    assert_eq!(app.bench.take.position, Position::CrownRight);
    assert!(!app.bench.test.ten_positions, "still at 6");
}

/// A pick from the menu drops the cursor: stepped to Dial Down, then
/// Crown Left picked from the menu, Crown Left is set at once and is
/// still the position when the wait would have ended, so a stand turns
/// once (Vernon 360 on #3290).
#[test]
fn a_menu_pick_drops_the_cursor() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    app.set_position(Position::DialUp);
    let names = app.position_names;
    let _ = timed_texts(&mut app, &ctx, 10.0, Vec::new());
    let cmd_right = key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND).events;
    let texts = timed_texts(&mut app, &ctx, 10.0, cmd_right);
    assert_eq!(
        app.bench.test.cursor.map(|c| c.at),
        Some(Position::DialDown)
    );
    // The cards are drawn before the panes; the menu names the cursor.
    let menu = (texts.iter())
        .take_while(|(t, _)| t != "Paper Strip")
        .filter(|(t, _)| *t == Position::DialDown.name_in(names))
        .map(|(_, r)| r.center())
        .last()
        .expect("the menu");
    let _ = timed_texts(&mut app, &ctx, 10.1, click_events(menu));
    let texts = timed_texts(&mut app, &ctx, 10.2, Vec::new());
    let item = (texts.iter())
        .filter(|(t, _)| *t == Position::CrownLeft.label_in(names))
        .map(|(_, r)| r.center())
        .next_back()
        .expect("the menu's Crown Left");
    let _ = timed_texts(&mut app, &ctx, 10.3, click_events(item));
    assert_eq!(app.bench.take.position, Position::CrownLeft, "set at once");
    assert_eq!(app.bench.test.cursor, None);
    let _ = timed_texts(&mut app, &ctx, 12.0, Vec::new());
    assert_eq!(app.bench.take.position, Position::CrownLeft);
}

/// With a 45° stop on show and the switch at 6, the card offers ten, and
/// the cursor steps in the ten order: from 4:30 Up, Cmd + → goes to
/// Crown Left (Vernon 360 on #3290).
#[test]
fn the_cursor_steps_the_ten_while_a_45_degree_stop_is_on_show() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    app.set_position(Position::Up4h30);
    app.bench.test.ten_positions = false;
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    let cmd_right = key_frame(egui::Key::ArrowRight, egui::Modifiers::COMMAND);
    let _ = ctx.run(cmd_right, |ctx| app.panels(ctx));
    assert_eq!(
        app.bench.test.cursor.map(|c| c.at),
        Some(Position::CrownLeft)
    );
}

/// On a compact card nothing is drawn beside the picture: the picker
/// names the position, at the control size, "10:30 Down" in Hour Down,
/// not its code set smaller (Hugh 200 on #3290).
#[test]
fn the_compact_card_names_the_position_in_its_picker_alone() {
    use timegrapher_core::position_names::PositionNames;
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.position_names = PositionNames::HourDown;
    let p = Position::offered(true)
        .iter()
        .copied()
        .find(|p| p.code_in(PositionNames::HourDown) == "10:30 Down")
        .expect("10:30 Down");
    app.set_position(p);
    let mut drawn = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 600.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        drawn = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text().contains("10:30") => Some((
                    t.galley.text().to_string(),
                    t.galley.job.sections[0].format.font_id.size,
                )),
                _ => None,
            })
            .collect();
    }
    let control = ctx.style().text_styles[&egui::TextStyle::Button].size;
    assert_eq!(drawn, [("10:30 Down".to_string(), control)]);
}
