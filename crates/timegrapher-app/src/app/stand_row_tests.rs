//! The Stand row: a stand picked from the menu is the station's and is
//! kept by its identity; one stand serves one station; Wiggle only for a
//! stand connected, one at a time, never while the station listens; and
//! the row says where its stand is.

use super::*;
use crate::app::tests::{painted_text, queued_capture, screen, themed};
use crate::settings_window::Tab;

/// A stand on simulated controller `n`, servos on bus IDs 1 and 2, as a
/// station keeps it.
fn sim_stand(n: usize) -> StandId {
    serde_json::from_str(&format!(
        r#"{{"controller":{{"sim":{n}}},"bus_ids":[1,2]}}"#
    ))
    .unwrap()
}

/// What a look found: Stand A and Stand B, on simulated controllers 1
/// and 2, the second set up.
fn two_found() -> Found {
    let found = |n: usize, set_up| FoundStand {
        id: sim_stand(n),
        name: format!("Stand {}", if n == 1 { "A" } else { "B" }),
        detail: sim_stand(n).detail(),
        set_up,
    };
    Found {
        stands: vec![found(1, false), found(2, true)],
        notes: vec!["No servo answers on /dev/ttyACM0.".into()],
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
fn click_last(app: &mut TimegrapherApp, ctx: &egui::Context, words: &str) -> egui::FullOutput {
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
    app.stands.wiggling = None;
    // The bench's station listening.
    app.stations[0].stand = Some(sim_stand(1));
    assert_eq!(app.wiggle_refused(0), None);
    let base = std::env::temp_dir().join(format!("otg-app-stand-row-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    assert_eq!(
        app.wiggle_refused(0),
        Some("Not while this station listens")
    );
    app.wiggle_stand(0);
    assert!(app.stands.wiggling.is_none());
    assert_eq!(
        app.wiggle_refused(1),
        None,
        "another station's stand still can"
    );
    let _ = std::fs::remove_dir_all(base);
}

/// The row says where its stand is: not connected, with which it is;
/// wiggling; why a wiggle failed, for that stand only.
#[test]
fn the_row_says_where_its_stand_is() {
    let mut app = two_stations();
    assert_eq!(app.stand_label(1), "No Stand");
    app.stations[1].stand = Some(sim_stand(1));
    assert_eq!(app.stand_label(1), "Stand A");
    assert_eq!(app.stand_caption(1), ("Not set up yet.".into(), false));
    app.stations[1].stand = Some(sim_stand(9));
    assert_eq!(app.stand_label(1), "The Stand Kept (not connected)");
    let (words, warn) = app.stand_caption(1);
    assert!(warn && words.contains("simulated controller 9"), "{words}");
    app.stations[1].stand = Some(sim_stand(1));
    let (_tx, rx) = mpsc::channel();
    app.stands.wiggling = Some((sim_stand(1), rx));
    assert_eq!(app.stand_caption(1).0, "Wiggling…");
    app.wiggled(sim_stand(1), Err("no servo answers to bus ID 2".into()));
    assert_eq!(
        app.stand_caption(1),
        (
            "Couldn't wiggle: no servo answers to bus ID 2.".into(),
            true
        )
    );
    app.stations[0].stand = Some(sim_stand(2));
    assert_eq!(app.stand_caption(0), ("Set up.".into(), false));
    // Before any look, a stand kept is named as kept.
    let mut fresh = TimegrapherApp::with_devices(Vec::new(), None);
    fresh.stations[0].stand = Some(sim_stand(1));
    assert_eq!(fresh.stand_label(0), "The Stand Kept");
}

/// With no stand found and none kept, the page is as before stands, with
/// Look for Stands beside Add Station; a stand found brings the rows.
#[test]
fn without_a_stand_the_rows_wait_behind_look_for_stands() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.stands_found(Found::default());
    app.settings_tab = Some(Tab::Stations);
    let draw = |app: &mut TimegrapherApp| {
        let mut out = ctx.run(screen(), |ctx| app.settings_window(ctx));
        for _ in 0..2 {
            out = ctx.run(screen(), |ctx| app.settings_window(ctx));
        }
        painted_text(&out)
    };
    let text = draw(&mut app);
    assert!(!text.lines().any(|l| l == "Stand"), "{text}");
    assert!(text.lines().any(|l| l == "Look for Stands"), "{text}");
    app.stands_found(two_found());
    let text = draw(&mut app);
    assert!(text.lines().any(|l| l == "Stand"), "{text}");
    assert!(!text.contains("Look for Stands"), "{text}");
    // A stand kept but not found still shows its row, to say so.
    app.stations[0].stand = Some(sim_stand(9));
    app.stands_found(Found::default());
    let text = draw(&mut app);
    assert!(text.contains("The Stand Kept (not connected)"), "{text}");
}
