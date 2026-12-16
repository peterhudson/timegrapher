//! The Stand row: a stand picked from the menu is the station's and is
//! kept by its identity; one stand serves one station; Wiggle only for a
//! stand connected, one at a time, never while the station listens; and
//! the row says where its stand is.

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

/// A stand Station 1 has is greyed in Station 2's menu: clicked, Station
/// 2 still has none.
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
    click_last(&mut app, &ctx, "No Stand");
    click_last(&mut app, &ctx, "Stand A");
    assert_eq!(app.stations[1].stand, None);
}

/// Wiggle needs the station's stand connected, waits for any stand
/// moving, and never moves a station listening.
#[test]
fn wiggle_is_one_stand_at_a_time_and_never_while_listening() {
    let mut app = two_stations();
    assert!(app.wiggle_refused(1).is_some(), "no stand");
    app.stations[1].stand = Some(sim_stand(9));
    assert!(app.wiggle_refused(1).is_some(), "not connected");
    app.stations[1].stand = Some(sim_stand(2));
    assert_eq!(app.wiggle_refused(1), None);
    // Another stand moving.
    let (_tx, rx) = mpsc::channel();
    app.stands.wiggling = Some((sim_stand(1), rx));
    assert!(app.wiggle_refused(1).is_some());
    app.wiggle_stand(1);
    let moving = app.stands.wiggling.as_ref().map(|(id, _)| id.clone());
    assert_eq!(moving, Some(sim_stand(1)), "the other kept moving alone");
    // No look while a stand moves, and no wiggle while a look runs: each
    // opens the port, which opens for one at a time (Vernon 239).
    assert_eq!(app.look_refused(), Some("Wait for the stand to stop"));
    app.look_for_stands();
    assert!(app.stands.finding.is_none(), "looked while a stand moved");
    app.stands.wiggling = None;
    let (_found_tx, found_rx) = mpsc::channel();
    app.stands.finding = Some(found_rx);
    assert_eq!(
        app.wiggle_refused(1),
        Some("Wait for Look for Stands to finish")
    );
    app.wiggle_stand(1);
    assert!(app.stands.wiggling.is_none(), "wiggled while a look ran");
    app.stands.finding = None;
    // The bench's station listening.
    app.stations[0].stand = Some(sim_stand(1));
    assert_eq!(app.wiggle_refused(0), None);
    let base = std::env::temp_dir().join(format!("otg-app-stand-row-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    assert_eq!(
        app.wiggle_refused(0),
        Some("Stop Listen first: a stand doesn't move while its station listens")
    );
    app.wiggle_stand(0);
    assert!(app.stands.wiggling.is_none());
    // Said under the row too, not only on a hover over the greyed buttons
    // (#3216).
    assert!(
        (app.stand_caption(0).0)
            .ends_with(" Stop Listen first: a stand doesn't move while its station listens."),
        "{:?}",
        app.stand_caption(0)
    );
    assert_eq!(
        app.wiggle_refused(1),
        None,
        "another station's stand still can"
    );
    let _ = std::fs::remove_dir_all(base);
}

/// The row says where its stand is: not connected, with which it is;
/// wiggling; why a wiggle failed, for that stand only, in a few words
/// (Walter 182).
#[test]
fn the_row_says_where_its_stand_is() {
    let mut app = two_stations();
    assert_eq!(app.stand_label(1), "No Stand");
    app.stations[1].stand = Some(sim_stand(1));
    assert_eq!(app.stand_label(1), "Stand A");
    assert_eq!(app.stand_caption(1), ("Not set up yet.".into(), false));
    app.stations[1].stand = Some(sim_stand(9));
    assert_eq!(app.stand_label(1), "Kept Stand (not connected)");
    assert_eq!(
        app.stand_caption(1),
        (
            "Not connected: simulated controller 9, servos on bus IDs 1 and 2.".into(),
            true
        )
    );
    app.stations[1].stand = Some(sim_stand(1));
    let (_tx, rx) = mpsc::channel();
    app.stands.wiggling = Some((sim_stand(1), rx));
    assert_eq!(app.stand_caption(1).0, "Wiggling…");
    let fault = WiggleFault {
        words: "the stands' settings can't be read.",
        detail: "/x/stands.json: expected ident at line 1 column 2".into(),
    };
    app.wiggled(sim_stand(1), Err(fault));
    assert_eq!(
        app.stand_caption(1),
        (
            "Couldn't wiggle: the stands' settings can't be read.".into(),
            true
        )
    );
    // Another press clears the failure while it wiggles (Vernon 239).
    app.wiggle_stand(1);
    assert_eq!(app.stand_caption(1).0, "Wiggling…");
    app.stations[0].stand = Some(sim_stand(2));
    assert_eq!(app.stand_caption(0), ("Set up.".into(), false));
    // Before any look or listing, a stand kept is named as kept; listed,
    // connected or not.
    let mut fresh = TimegrapherApp::with_devices(Vec::new(), None);
    fresh.stations[0].stand = Some(sim_stand(1));
    assert_eq!(fresh.stand_label(0), "Kept Stand");
    let listed = |set_up| FoundStand {
        id: sim_stand(1),
        name: "Kept Stand".into(),
        detail: String::new(),
        set_up,
    };
    fresh.stands.connected = Some(vec![listed(true)]);
    assert_eq!(fresh.stand_label(0), "Kept Stand");
    assert_eq!(fresh.stand_caption(0), ("Set up.".into(), false));
    assert_eq!(
        fresh.wiggle_refused(0),
        None,
        "a kept stand connected wiggles"
    );
    fresh.stands.connected = Some(Vec::new());
    assert_eq!(fresh.stand_label(0), "Kept Stand (not connected)");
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
/// Look for Stands beside Add Station; a stand found brings the rows.
/// Look for Stands stays, the one place a look starts, and says what the
/// look found, "No stand found." and why (Hugh 146, Walter 182).
#[test]
fn without_a_stand_the_rows_wait_behind_look_for_stands() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.settings_tab = Some(Tab::Stations);
    let text = draw(&ctx, &mut app);
    assert!(!text.lines().any(|l| l == "Stand"), "{text}");
    assert!(text.lines().any(|l| l == "Look for Stands"), "{text}");
    assert!(!text.contains("No stand found."), "before a look: {text}");
    let rescans = text.matches("Rescan").count();
    app.stands_found(Found {
        notes: vec!["No servo answers on /dev/ttyACM0.".into()],
        ..Found::default()
    });
    let text = draw(&ctx, &mut app);
    assert!(!text.lines().any(|l| l == "Stand"), "{text}");
    let said: Vec<_> = text
        .lines()
        .skip_while(|l| *l != "Look for Stands")
        .skip(1)
        .take(2)
        .collect();
    assert_eq!(
        said,
        ["No stand found.", "No servo answers on /dev/ttyACM0."],
        "{text}"
    );
    app.stands_found(two_found());
    let text = draw(&ctx, &mut app);
    assert!(text.lines().any(|l| l == "Stand"), "{text}");
    assert!(text.lines().any(|l| l == "Look for Stands"), "{text}");
    assert!(!text.contains("No stand found."), "{text}");
    assert!(text.contains("No servo answers on /dev/ttyACM0."), "{text}");
    assert_eq!(
        text.matches("Rescan").count(),
        rescans,
        "only the microphone's Rescan: {text}"
    );
    // A stand kept but not found still shows its row, to say so.
    app.stations[0].stand = Some(sim_stand(9));
    app.stands_found(Found::default());
    let text = draw(&ctx, &mut app);
    assert!(text.contains("Kept Stand (not connected)"), "{text}");
}

/// Drawing the page, with a stand kept, looks for no stands and opens no
/// port: only a press of Look for Stands does (Hugh 146). The kept stand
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
    assert!(text.contains("Kept Stand (not connected)"), "{text}");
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
    assert!(text.lines().any(|l| l == "Kept Stand"), "{text}");
    assert!(!text.contains("not connected"), "{text}");
    assert_eq!(plugged.wiggle_refused(0), None);
    click_last(&mut app, &ctx, "Look for Stands");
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
