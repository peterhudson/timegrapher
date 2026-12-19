//! The Stand row: a stand picked from the menu is the station's and is
//! kept by its identity; one stand serves one station; a stand moves (Set
//! Up) only connected, one at a time, never while the station listens;
//! and the row says where its stand is.

use super::*;
use crate::app::tests::{painted_text, queued_capture, screen, themed};
use crate::settings_window::Tab;

/// A stand on simulated controller `n`, servos on bus IDs 1 and 2, as a
/// station keeps it.
pub(in crate::app) fn sim_stand(n: usize) -> StandId {
    serde_json::from_str(&format!(
        r#"{{"controller":{{"sim":{n}}},"bus_ids":[1,2]}}"#
    ))
    .unwrap()
}

/// What a look found: Stand A and Stand B, on simulated controllers 1
/// and 2, the second set up.
pub(in crate::app) fn two_found() -> Found {
    let found = |n: usize, set_up| FoundStand {
        id: sim_stand(n),
        name: format!("Stand {}", if n == 1 { "A" } else { "B" }),
        detail: sim_stand(n).detail(),
        set_up,
    };
    Found {
        stands: vec![found(1, false), found(2, true)],
        notes: vec!["No servo answers on /dev/ttyACM0.".into()],
        faults: Vec::new(),
    }
}

/// An app with two stations and the two stands found.
fn two_stations() -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.add_station();
    app.stands_found(two_found());
    app
}

/// Draw Settings › Stations and click the last text `words` painted,
/// then let the page settle.
pub(in crate::app) fn click_last(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    words: &str,
) -> egui::FullOutput {
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput { events, ..screen() };
        ctx.run(input, |ctx| app.settings_window(ctx))
    };
    let mut out = frame(app, vec![]);
    for _ in 0..2 {
        out = frame(app, vec![]);
    }
    let at = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => Some(t.pos + Vec2::new(4.0, 4.0)),
            _ => None,
        })
        .next_back()
        .unwrap_or_else(|| panic!("no {words}: {}", painted_text(&out)));
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
        frame(app, vec![e]);
    }
    frame(app, vec![]);
    frame(app, vec![])
}

/// Station 2 picks Stand B from its menu: it is Station 2's, named in the
/// menu, and the settings keep it by its controller and servos, so it
/// comes back after a restart.
#[test]
fn a_stand_picked_from_the_menu_is_the_stations_and_is_kept() {
    let ctx = themed();
    let mut app = two_stations();
    app.settings_tab = Some(Tab::Stations);
    click_last(&mut app, &ctx, "No Stand");
    let out = click_last(&mut app, &ctx, "Stand B");
    assert_eq!(app.stations[1].stand, Some(sim_stand(2)));
    assert_eq!(app.stations[0].stand, None);
    assert!(
        painted_text(&out).contains("Set up."),
        "{}",
        painted_text(&out)
    );
    let kept = app.settings();
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(kept);
    assert_eq!(back.stations[1].stand, Some(sim_stand(2)));
}

/// One station by its number with a stand is written as a station, or
/// the keys from before Stations would lose its stand.
#[test]
fn one_station_with_a_stand_keeps_it() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    let kept = app.settings();
    assert_eq!(kept.stations.len(), 1);
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(kept);
    assert_eq!(back.stations[0].stand, Some(sim_stand(1)));
}

/// A stand Station 1 has is greyed in Station 2's menu, named by Station
/// 1 (#3260): clicked, Station 2 still has none. A stand no station has
/// keeps its letter.
#[test]
fn a_stand_another_station_has_is_greyed() {
    let ctx = themed();
    let mut app = two_stations();
    app.stations[0].stand = Some(sim_stand(1));
    app.settings_tab = Some(Tab::Stations);
    assert_eq!(
        app.stand_held_by(&sim_stand(1), 1).as_deref(),
        Some("Station 1")
    );
    assert_eq!(app.stand_held_by(&sim_stand(1), 0), None, "its own");
    let open = click_last(&mut app, &ctx, "No Stand");
    let text = painted_text(&open);
    assert!(text.lines().any(|l| l == "Station 1's stand"), "{text}");
    assert!(text.lines().any(|l| l == "Stand B"), "{text}");
    assert!(!text.lines().any(|l| l == "Stand A"), "{text}");
    click_last(&mut app, &ctx, "Station 1's stand");
    assert_eq!(app.stations[1].stand, None);
}

/// #3260: a station's own stand is "This station's stand" in its menu,
/// both when picked and in the list, and Set Up and its messages name it
/// by the station; the letters go.
#[test]
fn a_paired_stand_goes_by_its_station() {
    let ctx = themed();
    let mut app = two_stations();
    app.stations[1].name = "Bench Left".into();
    app.stations[1].stand = Some(sim_stand(2));
    app.settings_tab = Some(Tab::Stations);
    assert_eq!(app.stand_label(1), "This station's stand");
    assert_eq!(app.stand_called(1), "Bench Left's stand");
    // Station 2's menu open: its own stand by that name, Station 1's
    // free one by its letter.
    let out = click_last(&mut app, &ctx, "This station's stand");
    let text = painted_text(&out);
    assert_eq!(
        text.lines()
            .filter(|l| *l == "This station's stand")
            .count(),
        2,
        "picked and listed: {text}"
    );
    assert!(text.lines().any(|l| l == "Stand A"), "{text}");
    assert!(!text.lines().any(|l| l == "Stand B"), "{text}");
}

/// A stand moves (Set Up) only connected, never while a look runs (it
/// opens the port, which opens for one at a time, Vernon 239), and never
/// while its station listens.
#[test]
fn a_stand_moves_only_connected_and_never_while_listening() {
    let mut app = two_stations();
    assert!(app.stand_move_refused(1).is_some(), "no stand");
    app.stations[1].stand = Some(sim_stand(9));
    assert!(app.stand_move_refused(1).is_some(), "not connected");
    app.stations[1].stand = Some(sim_stand(2));
    assert_eq!(app.stand_move_refused(1).as_deref(), None);
    let (_found_tx, found_rx) = mpsc::channel();
    app.stands.finding = Some(found_rx);
    assert_eq!(
        app.stand_move_refused(1).as_deref(),
        Some("Wait while the app looks for stands")
    );
    app.stands.finding = None;
    // The bench's station listening.
    app.stations[0].stand = Some(sim_stand(1));
    assert_eq!(app.stand_move_refused(0).as_deref(), None);
    let base = std::env::temp_dir().join(format!("otg-app-stand-row-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    assert_eq!(
        app.stand_move_refused(0).as_deref(),
        Some("Stop Listen first: a stand doesn't move while its station listens")
    );
    // Said under the row too, not only on a hover over the greyed button
    // (#3216).
    assert!(
        (app.stand_caption(0).0)
            .ends_with(" Stop Listen first: a stand doesn't move while its station listens."),
        "{:?}",
        app.stand_caption(0)
    );
    assert_eq!(
        app.stand_move_refused(1).as_deref(),
        None,
        "another station's stand still can"
    );
    let _ = std::fs::remove_dir_all(base);
}

/// The row says where its stand is: not connected, with which it is
/// (Walter 182).
#[test]
fn the_row_says_where_its_stand_is() {
    let mut app = two_stations();
    assert_eq!(app.stand_label(1), "No Stand");
    app.stations[1].stand = Some(sim_stand(1));
    assert_eq!(app.stand_label(1), "This station's stand");
    assert_eq!(app.stand_caption(1), ("Not set up yet.".into(), false));
    app.stations[1].stand = Some(sim_stand(9));
    assert_eq!(app.stand_label(1), "This station's stand (not connected)");
    assert_eq!(
        app.stand_caption(1),
        (
            "Not connected: simulated controller 9, servos on bus IDs 1 and 2.".into(),
            true
        )
    );
    app.stations[0].stand = Some(sim_stand(2));
    assert_eq!(app.stand_caption(0), ("Set up.".into(), false));
    // Before any look or listing, a stand kept is named by its station
    // (#3260); listed, connected or not.
    let mut fresh = TimegrapherApp::with_devices(Vec::new(), None);
    fresh.stations[0].stand = Some(sim_stand(1));
    assert_eq!(fresh.stand_label(0), "This station's stand");
    let listed = |set_up| FoundStand {
        id: sim_stand(1),
        name: "Kept Stand".into(),
        detail: String::new(),
        set_up,
    };
    fresh.stands.connected = Some(vec![listed(true)]);
    assert_eq!(fresh.stand_label(0), "This station's stand");
    assert_eq!(fresh.stand_caption(0), ("Set up.".into(), false));
    assert_eq!(
        fresh.stand_move_refused(0).as_deref(),
        None,
        "a kept stand connected can be set up"
    );
    fresh.stands.connected = Some(Vec::new());
    assert_eq!(fresh.stand_label(0), "This station's stand (not connected)");
}

/// Draw Settings › Stations three times and give the text painted.
fn draw(ctx: &egui::Context, app: &mut TimegrapherApp) -> String {
    let mut out = ctx.run(screen(), |ctx| app.settings_window(ctx));
    for _ in 0..2 {
        out = ctx.run(screen(), |ctx| app.settings_window(ctx));
    }
    painted_text(&out)
}

/// With no stand found and none kept, the page is as before stands, with
/// Find Stands beside Add Station; a stand found brings the rows. What a
/// look says goes on the pairing screen, not here (#3220).
#[test]
fn without_a_stand_the_rows_wait_behind_find_stands() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.settings_tab = Some(Tab::Stations);
    let text = draw(&ctx, &mut app);
    assert!(!text.lines().any(|l| l == "Stand"), "{text}");
    assert!(text.lines().any(|l| l == "Find Stands"), "{text}");
    for gone in ["Look for Stands", "Find Each Stand's Microphone", "Wiggle"] {
        assert!(!text.lines().any(|l| l == gone), "{gone}: {text}");
    }
    let rescans = text.matches("Rescan").count();
    app.stands_found(two_found());
    let text = draw(&ctx, &mut app);
    assert!(text.lines().any(|l| l == "Stand"), "{text}");
    assert!(text.lines().any(|l| l == "Find Stands"), "{text}");
    assert!(!text.lines().any(|l| l == "Wiggle"), "{text}");
    assert_eq!(
        text.matches("Rescan").count(),
        rescans,
        "only the microphone's Rescan: {text}"
    );
    // A stand kept but not found still shows its row, to say so.
    app.stations[0].stand = Some(sim_stand(9));
    app.stands_found(Found::default());
    let text = draw(&ctx, &mut app);
    assert!(
        text.contains("This station's stand (not connected)"),
        "{text}"
    );
}

/// Drawing the page, with a stand kept, looks for no stands and opens no
/// port: only a press of Find Stands does (Hugh 146), which opens the
/// pairing screen (#3220). The kept stand
/// is listed as connected or not, which opens nothing.
#[test]
fn the_page_looks_only_when_asked() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.stations[0].stand = Some(sim_stand(9));
    app.settings_tab = Some(Tab::Stations);
    let text = draw(&ctx, &mut app);
    assert!(app.stands.finding.is_none() && app.stands.found.is_none());
    assert_eq!(app.stands.connected, Some(Vec::new()), "listed");
    assert!(
        text.contains("This station's stand (not connected)"),
        "{text}"
    );
    // Its controller plugged in, as the ports list it: kept, connected.
    let mut plugged = TimegrapherApp::with_devices(Vec::new(), None);
    plugged.bench.recording.devices_listed = true;
    plugged.stations[0].stand = Some(sim_stand(1));
    plugged.settings_tab = Some(Tab::Stations);
    plugged.stands.lister = |ids| {
        (ids.iter())
            .map(|id| FoundStand {
                id: id.clone(),
                name: "Kept Stand".into(),
                detail: String::new(),
                set_up: false,
            })
            .collect()
    };
    let text = draw(&ctx, &mut plugged);
    assert!(text.lines().any(|l| l == "This station's stand"), "{text}");
    assert!(!text.contains("not connected"), "{text}");
    assert_eq!(plugged.stand_move_refused(0).as_deref(), None);
    click_last(&mut app, &ctx, "Find Stands");
    assert!(app.stands.pairing.open, "a press opens the pairing screen");
    assert!(
        app.stands.finding.is_some() || app.stands.found.is_some(),
        "a press looks"
    );
}

/// A settings file whose stand this build can't read (a controller kind
/// added later, three bus IDs) loads every other setting and station, the
/// unreadable stands as none (Felix 36).
#[test]
fn an_unreadable_stand_costs_nothing_else() {
    let mut app = two_stations();
    app.stations[0].name = "Bench".into();
    app.stations[1].stand = Some(sim_stand(2));
    app.keep_awake = false;
    let mut v = serde_json::to_value(app.settings()).unwrap();
    let stations = v["stations"].as_array_mut().unwrap();
    stations[0]["stand"] = serde_json::json!({"controller": {"usb": "X"}, "bus_ids": [1, 2]});
    stations[1]["stand"] = serde_json::json!({"controller": {"sim": 2}, "bus_ids": [2, 1, 3]});
    let text = serde_json::to_string(&v).unwrap();
    let kept: Settings = serde_json::from_str(&text).expect("loads");
    assert_eq!(kept.stations.len(), 2);
    assert_eq!(kept.stations[0].name, "Bench");
    assert_eq!(kept.stations[0].stand, None);
    assert_eq!(kept.stations[1].stand, None);
    assert!(!kept.keep_awake);
}

/// A station card's stand never moves (always 6 down), so its picture is
/// framed on that pose alone and fills the card, not on the stand's whole
/// reach as moving pictures are (Hugh 209 on #3326).
#[test]
fn a_cards_stand_is_framed_on_its_own_pose() {
    let ctx = themed();
    let mut app = two_stations();
    app.settings_tab = Some(Tab::Stations);
    app.stations[0].stand = Some(sim_stand(2));
    let _ = draw(&ctx, &mut app);
    let d = (app.stands.card_drawings.first())
        .and_then(Option::as_ref)
        .expect("the card draws its stand");
    assert_eq!(d.asked_still(), Some(true));
}
