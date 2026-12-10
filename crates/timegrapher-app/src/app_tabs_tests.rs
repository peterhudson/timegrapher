//! The bench tab row (#1862, M8): "+" opens a station's tab by its
//! microphone, × closes a tab, asking first while it records, and a
//! closed tab's station keeps its layout.

use super::tests::{painted_text, quiet_input, themed};
use super::*;

/// Three inputs, a, b and c, listed; the first station on a.
fn three() -> TimegrapherApp {
    let device = |id: &str, name: &str| InputDevice {
        id: id.into(),
        name: name.into(),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let mut app = TimegrapherApp::with_devices(
        vec![
            device("coreaudio:a", "A Mic"),
            device("coreaudio:b", "B Mic"),
            device("coreaudio:c", "C Mic"),
        ],
        None,
    );
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("coreaudio:a".into());
    app
}

fn base(name: &str) -> PathBuf {
    let b = std::env::temp_dir().join(format!("otg-app-tabs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&b);
    b
}

/// The bench on show listening, its take recorded under `base`.
fn listening(app: &mut TimegrapherApp, base: &Path) {
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let (capture, _tx) = quiet_input(base);
    app.bench.recording.capture = Some(capture);
}

/// "+" acts on each microphone by who has it: the bench's own is greyed,
/// a station with no tab opens its tab, one no station has adds a
/// station on it. Either way the new tab shows.
#[test]
fn plus_opens_a_tab_by_its_microphone() {
    let mut app = three();
    app.add_station();
    app.stations[1].mic = Some("coreaudio:b".into());
    assert_eq!(app.plus_pick("coreaudio:a"), tabs::PlusPick::Held(0));
    assert_eq!(app.plus_pick("coreaudio:b"), tabs::PlusPick::Station(1));
    assert_eq!(
        app.plus_pick("coreaudio:c"),
        tabs::PlusPick::New("coreaudio:c".into())
    );
    app.plus_picked(tabs::PlusPick::Held(0));
    assert_eq!(app.bench_count(), 1, "a held microphone opens nothing");

    app.watches_view.view = View::Watches;
    app.plus_picked(app.plus_pick("coreaudio:b"));
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert_eq!(app.bench.station, 1);
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.plus_pick("coreaudio:b"), tabs::PlusPick::Held(1));

    app.plus_picked(app.plus_pick("coreaudio:c"));
    assert_eq!(app.stations.len(), 3);
    assert_eq!(app.stations[2].mic.as_deref(), Some("coreaudio:c"));
    assert_eq!(
        (app.bench_count(), app.shown_at, app.bench.station),
        (3, 2, 2)
    );
    assert_eq!(app.bench.recording.device.as_deref(), Some("coreaudio:c"));
    let names: Vec<String> = (0..3).map(|i| app.tab_name(i)).collect();
    assert_eq!(names, ["Station 1", "Station 2", "Station 3"]);
}

/// A tab pressed shows its bench; Watches shows the Watches view and
/// leaves the bench on show where it is.
#[test]
fn a_tab_pressed_shows_its_bench() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.tab_pressed(tabs::TabPress::Watches);
    assert_eq!((app.watches_view.view, app.shown_at), (View::Watches, 1));
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!((app.watches_view.view, app.shown_at), (View::Bench, 0));
    assert_eq!(app.bench.station, 0);
}

/// × on an idle tab closes it at once: the tab before it shows, and its
/// station keeps the layout it had for its next tab. The last tab stays.
#[test]
fn closing_an_idle_tab_keeps_its_stations_layout() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.plus_picked(app.plus_pick("coreaudio:c"));
    // Station 2's bench laid out its own way.
    app.tab_pressed(tabs::TabPress::Bench(1));
    app.bench.panes_view.show_readings = false;
    let laid = app.bench.panes_view.kept();
    app.tab_pressed(tabs::TabPress::Bench(2));
    app.close_tab(1);
    assert!(app.confirm.is_none(), "nothing to ask about");
    assert_eq!(app.bench_count(), 2);
    assert_eq!(app.shown_at, 0, "the tab before it shows");
    assert_eq!(app.bench_at(1).station, 2);
    let kept = app.stations[1].panes.clone().unwrap();
    assert_eq!(
        serde_json::to_value(&kept).unwrap(),
        serde_json::to_value(&laid).unwrap()
    );
    // Opened again, it comes back as it was.
    app.plus_picked(app.plus_pick("coreaudio:b"));
    assert!(!app.bench.panes_view.show_readings);

    // The first tab closed: the one after shows, and the first station's
    // layout is still what the settings keep for it.
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.bench.panes_view.readings_pinned = !app.bench.panes_view.readings_pinned;
    let first = app.bench.panes_view.kept();
    app.close_tab(0);
    assert_eq!((app.shown_at, app.bench.station), (0, 2));
    assert_eq!(
        serde_json::to_value(app.first_panes()).unwrap(),
        serde_json::to_value(&first).unwrap()
    );
    app.close_tab(1);
    app.close_tab(0);
    assert_eq!(app.bench_count(), 1, "the last tab stays");
}

/// × on a tab recording asks first and closes nothing until answered;
/// Stop and Close stops it, as quitting would, and the tab goes.
#[test]
fn closing_a_recording_tab_asks_first() {
    let b = base("ask");
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, &b);
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.close_tab(1);
    assert_eq!(app.confirm, Some(Confirm::CloseBench));
    assert_eq!(
        (app.bench_count(), app.shown_at),
        (2, 1),
        "shown, not closed"
    );
    assert!(app.confirm_asks(&Confirm::CloseBench));
    assert!(app
        .close_bench_text()
        .starts_with("Station 2 is listening. Closing its tab stops it."));
    app.confirm = None;
    app.close_bench_now(false);
    assert_eq!(app.bench_count(), 1);
    assert!(!app.any_running(), "its input stopped");
    let _ = std::fs::remove_dir_all(&b);
}

/// `heard` seconds more of silence into the bench on show's recorder.
fn hear(app: &mut TimegrapherApp, heard: usize) {
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * heard],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
}

/// The question before a listening tab closes says what Stop and Close
/// does with its sound, by the rule closing it follows: kept for the next
/// start past 5 s, thrown away at 5 s or less or from a Quick Listen, all
/// kept by a take recording into its folder.
#[test]
fn the_close_question_says_what_happens_to_the_sound() {
    let b = base("say");
    let mut app = three();
    let root = b.join("Timegrapher Data");
    std::fs::create_dir_all(&b).unwrap();
    drop(library::Library::create(&root).unwrap());
    app.use_library(Some(root));
    assert!(app.quick_listen_ready(true));
    listening(&mut app, &b);
    let lead = "Station 1 is listening. Closing its tab stops it.";
    app.bench.recording.quick_listen = false;
    assert_eq!(
        app.close_bench_text(),
        lead,
        "nothing heard: nothing to say"
    );
    hear(&mut app, 3);
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The 0:03 of sound not saved will be thrown away."),
    );
    assert!(!app.exit_keeps(false), "5 s or less is thrown away");
    hear(&mut app, 5);
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The 0:08 of sound not saved is offered again at the next start."),
    );
    assert!(app.exit_keeps(false));
    app.bench.recording.quick_listen = true;
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The Quick Listen sound hasn't been saved and will be thrown away."),
    );
    assert!(!app.exit_keeps(false));
    // Saved, a Quick Listen records into its take as it goes.
    app.save_again();
    app.wait_for_save();
    assert!(app.streams());
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The take keeps all it has recorded."),
    );
    app.close_bench_now(false);
    let _ = std::fs::remove_dir_all(&b);
}

/// A tab's hover names what it listens to, or its station's microphone,
/// or where to pick one: never the menu's "Choose a Microphone".
#[test]
fn a_tabs_hover_names_its_microphone_or_where_to_pick_one() {
    let mut app = three();
    app.add_station();
    app.stations[1].mic = None;
    app.add_bench(1);
    assert_eq!(
        app.tab_hint(1),
        "Pick Station 2's microphone in Settings › Stations. Not listening."
    );
    assert_eq!(app.tab_hint(0), "Station 1 on A Mic. Not listening.");
    let b = base("hint");
    listening(&mut app, &b);
    app.bench.recording.source_label = "A Mic".into();
    assert_eq!(app.tab_hint(0), "Station 1 is listening to A Mic.");
    app.stop();
    let _ = std::fs::remove_dir_all(&b);
}

/// The tab row draws Watches, each bench's tab by its station's name and
/// "+", in the window's top row.
#[test]
fn the_tab_row_names_each_bench() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.stations[1].name = "Datejust".into();
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&ctx.run(super::tests::screen(), |ctx| app.panels(ctx)));
    }
    for t in ["Watches", "Station 1", "Datejust", "+"] {
        assert!(text.lines().any(|l| l == t), "{t} missing: {text}");
    }
}

/// The top row's text, painted `wide` wide, with where each sits.
fn top_row(app: &mut TimegrapherApp, wide: f32) -> Vec<(String, egui::Rect)> {
    let ctx = themed();
    let mut rects: Vec<(String, egui::Rect)> = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(wide, 600.0),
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
    let file = rects.iter().find(|(t, _)| t == "File").expect("File").1;
    rects
        .into_iter()
        .filter(|(_, r)| (r.center().y - file.center().y).abs() < 3.0)
        .collect()
}

/// Every control on the top row is inside `wide`, with room after Tests
/// for the gear (an icon, so not in the text).
fn fits(row: &[(String, egui::Rect)], wide: f32) {
    let tests = row
        .iter()
        .find(|(t, _)| t.starts_with("Tests"))
        .unwrap_or_else(|| panic!("Tests missing: {row:?}"));
    assert!(tests.1.right() <= wide - 28.0, "Tests cut: {row:?}");
    for (t, r) in row {
        assert!(r.right() <= wide, "{t} off the window: {row:?}");
    }
}

/// At 800 wide, the app's narrowest, the top row keeps every control in
/// the window however many tabs there are: the tab names are cut to fit
/// (a long one more than a short), then the last tabs fold into a menu,
/// never the one on show. Wide, the names are whole and nothing folds.
#[test]
fn the_top_row_fits_800_wide_however_many_tabs() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.plus_picked(app.plus_pick("coreaudio:c"));
    let long = "Grandfather's Datejust";
    app.stations[2].name = long.into();
    let wide = top_row(&mut app, 1440.0);
    let whole = wide.iter().find(|(t, _)| t == long).expect("long name").1;
    assert!(!wide.iter().any(|(t, _)| t.contains("more")), "{wide:?}");
    let row = top_row(&mut app, 800.0);
    fits(&row, 800.0);
    let cut = row.iter().find(|(t, _)| t == long).expect("long name").1;
    assert!(cut.width() < whole.width() - 20.0, "cut: {row:?}");
    for _ in 0..3 {
        app.add_station();
        let s = app.stations.len() - 1;
        app.stations[s].mic = None;
        app.add_bench(s);
    }
    app.tab_pressed(tabs::TabPress::Bench(5));
    let row = top_row(&mut app, 800.0);
    fits(&row, 800.0);
    assert!(
        row.iter().any(|(t, _)| t.ends_with("more ⏷")),
        "folded: {row:?}"
    );
    let on_show = app.tab_name(app.shown_at);
    assert!(
        row.iter().any(|(t, _)| *t == on_show),
        "the tab on show stays: {row:?}"
    );
}

/// A closed tab's station keeps the microphone picked on its bench, so
/// + lists it as the station's and no other station is offered it.
#[test]
fn closing_a_tab_keeps_the_microphone_picked_on_it() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    *app.station_mic_mut(1) = Some("coreaudio:c".into());
    app.close_tab(1);
    assert_eq!(app.bench_count(), 1);
    assert_eq!(app.station_mic(1), Some("coreaudio:c"));
    assert_eq!(app.plus_pick("coreaudio:c"), tabs::PlusPick::Station(1));
    assert_eq!(
        app.plus_pick("coreaudio:b"),
        tabs::PlusPick::New("coreaudio:b".into())
    );
    assert_eq!(
        app.stations_kept()[1].mic.as_deref(),
        Some("coreaudio:c"),
        "the settings keep it"
    );
}
