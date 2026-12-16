//! The pairing screen (#3220): when it opens on its own, what each tile
//! says, and what Pair keeps. Find itself is `stand_find_tests.rs`'s.

use super::*;
use crate::app::stand_find::tests::{finish, heard_on, on};
use crate::app::stand_find::Finds;
use crate::app::stand_row::tests::{sim_stand, two_found};
use crate::app::tests::{painted_text, queued_capture, themed};
use std::sync::Mutex;
use timegrapher_core::capture::InputDevice;
use timegrapher_core::stand::find::Finding;
use timegrapher_core::stand::find_run::FindFault;
use timegrapher_core::stand::pairing::{Found, FoundStand};

/// `n` stands found: Stand A on simulated controller 1, and so on.
fn found(n: usize) -> Found {
    let stand = |k: usize| FoundStand {
        id: sim_stand(k),
        name: format!("Stand {}", (b'A' + k as u8 - 1) as char),
        detail: sim_stand(k).detail(),
        set_up: false,
    };
    Found {
        stands: (1..=n).map(stand).collect(),
        ..Found::default()
    }
}

/// One station, the bench's, on microphone `mic`, keeping `stand`; the
/// ports listed by `lister`; the stands kept again by `rekey`.
fn app_with(
    mic: Option<&str>,
    stand: Option<StandId>,
    lister: fn(&[StandId]) -> Listed,
    rekey: fn(&StandId) -> Result<Option<StandId>, String>,
) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = mic.map(Into::into);
    app.stations[0].kept_as = mic.map(Into::into);
    app.stations[0].stand = stand;
    app.stands.pairing = Pairing::with(lister, rekey);
    app
}

/// One tick of the listing, as the window draws, whenever it is due; a
/// look the screen started is taken as ended.
fn tick(app: &mut TimegrapherApp) {
    app.stands.finding = None;
    app.stands.pairing.listed_at = None;
    app.pairing_tick(&egui::Context::default());
}

fn never(_: &StandId, _: &[String]) -> Result<Finding, FindFault> {
    panic!("Find ran")
}

static SURE_KEPT: Mutex<Vec<StandId>> = Mutex::new(Vec::new());

/// At launch, with each kept stand surely the board it was kept as, the
/// screen doesn't open, and the pair is kept by where it is plugged in.
#[test]
fn a_launch_with_every_pair_sure_opens_nothing_and_keeps_them_again() {
    fn sure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: false,
            kept: vec![Kept::Sure; kept.len()],
        }
    }
    fn rekey(id: &StandId) -> Result<Option<StandId>, String> {
        SURE_KEPT.lock().unwrap().push(id.clone());
        Ok(Some(sim_stand(7)))
    }
    let mut app = app_with(None, Some(sim_stand(1)), sure, rekey);
    tick(&mut app);
    assert!(!app.stands.pairing.open);
    assert_eq!(*SURE_KEPT.lock().unwrap(), [sim_stand(1)]);
    assert_eq!(
        app.stations[0].stand,
        Some(sim_stand(7)),
        "kept by its new key"
    );
    tick(&mut app);
    assert_eq!(
        SURE_KEPT.lock().unwrap().len(),
        1,
        "kept again once, at launch"
    );
}

static PORTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A stand no station keeps, plugged in, opens the screen once. Not Now
/// closes it until another stand is plugged in.
#[test]
fn an_unkept_stand_opens_the_screen_once_until_the_next_plug_in() {
    fn unkept(kept: &[StandId]) -> Listed {
        Listed {
            ports: PORTS.lock().unwrap().clone(),
            unkept: true,
            kept: vec![Kept::Missing; kept.len()],
        }
    }
    *PORTS.lock().unwrap() = vec!["/dev/ttyACM0".into()];
    let mut app = app_with(None, None, unkept, |_| Ok(None));
    tick(&mut app);
    assert!(app.stands.pairing.open, "opened at launch");
    app.stands.pairing.open = false;
    tick(&mut app);
    tick(&mut app);
    assert!(!app.stands.pairing.open, "Not Now holds");
    PORTS.lock().unwrap().push("/dev/ttyACM1".into());
    tick(&mut app);
    assert!(app.stands.pairing.open, "opened on the plug-in");
}

/// One free microphone and one stand: paired at once, nothing moved.
#[test]
fn one_microphone_and_one_stand_pair_with_no_move() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(never);
    app.stands.pairing.open = true;
    app.stands_found(found(1));
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Heard(Heard::On(Mic::Station(0)))
    );
    assert!(!app.stands.find.running());
    app.pair_heard(false);
    assert_eq!(app.stations[0].stand, Some(sim_stand(1)));
    assert_eq!(app.stations[0].kept_as, None, "sure now");
}

/// The one microphone listening (Listen When the App Opens) still takes
/// the one stand at once: pairing them moves nothing and opens nothing
/// (Walter 231 on #3235).
#[test]
fn one_microphone_listening_and_one_stand_still_pair_at_once() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(never);
    let base = std::env::temp_dir().join(format!("otg-app-pairing-one-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    assert!(app.station_listening(0));
    app.stands.pairing.open = true;
    app.stands_found(found(1));
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Heard(Heard::On(Mic::Station(0)))
    );
    app.pair_heard(false);
    assert_eq!(app.stations[0].stand, Some(sim_stand(1)));
    let _ = std::fs::remove_dir_all(base);
}

static CHECK_KEPT: Mutex<Vec<StandId>> = Mutex::new(Vec::new());

/// A kept stand that may be a twin's shows as a Check tile and is never
/// used silently; Find hearing it on its own station's microphone makes
/// the pair sure, and it is kept again.
#[test]
fn an_unsure_pair_shows_check_until_find_hears_it_on_its_station() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into(), "/dev/ttyACM1".into()],
            unkept: false,
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    fn rekey(id: &StandId) -> Result<Option<StandId>, String> {
        CHECK_KEPT.lock().unwrap().push(id.clone());
        Ok(None)
    }
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        Ok(heard_on(id, mics))
    }
    let mut app = app_with(Some(&on(1)), Some(sim_stand(1)), unsure, rekey);
    app.stands.find = Finds::with(finder);
    tick(&mut app);
    assert!(app.stands.pairing.open);
    assert!(CHECK_KEPT.lock().unwrap().is_empty(), "not kept at launch");
    app.stands_found(found(1));
    let tile = &app.stands.pairing.tiles[0];
    assert_eq!((tile.check, &tile.state), (Some(0), &State::Ready));
    app.find_pairs(&[0]);
    finish(&mut app);
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Heard(Heard::On(Mic::Station(0)))
    );
    app.pair_heard(false);
    assert_eq!(*CHECK_KEPT.lock().unwrap(), [sim_stand(1)]);
    assert_eq!(app.stations[0].stand, Some(sim_stand(1)));
    assert_eq!(app.stations[0].kept_as, None);
}

/// A station listening keeps its stand unmoved: its Check tile says so,
/// and Find Pairs leaves it.
#[test]
fn a_station_listening_is_not_moved() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: false,
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    let mut app = app_with(Some("mic-a"), Some(sim_stand(1)), unsure, |_| Ok(None));
    app.stands.find = Finds::with(never);
    let base = std::env::temp_dir().join(format!("otg-app-pairing-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    tick(&mut app);
    app.stands_found(found(1));
    assert_eq!(app.stands.pairing.tiles[0].state, State::Listening(0));
    let _ = std::fs::remove_dir_all(base);
}

/// A microphone no station has that hears a stand gets a new station.
#[test]
fn a_microphone_no_station_has_gets_a_new_station() {
    let usb = |n: usize| InputDevice {
        id: format!("alsa:hw:CARD=Mic{n},DEV=0"),
        name: format!("Mic{n}"),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.bench.recording.devices = vec![usb(1), usb(2)];
    // The microphones heard_on pairs each stand with: none is a station's.
    let ids: Vec<String> = app
        .find_mics(&[], false)
        .into_iter()
        .map(|(_, id)| id)
        .collect();
    assert_eq!(
        ids,
        [
            "mic-a",
            "alsa:hw:CARD=Mic1,DEV=0",
            "alsa:hw:CARD=Mic2,DEV=0"
        ]
    );
    fn by_card(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        let n = crate::app::stand_find::tests::controller(id);
        let renamed: Vec<String> = (mics.iter())
            .map(|m| m.replace(&format!("alsa:hw:CARD=Mic{n},DEV=0"), &on(n)))
            .collect();
        Ok(heard_on(id, &renamed))
    }
    app.stands.find = Finds::with(by_card);
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    app.pair_heard(false);
    assert_eq!(app.stations.len(), 3);
    assert_eq!(app.stations[1].stand, Some(sim_stand(1)));
    assert_eq!(app.stations[2].stand, Some(sim_stand(2)));
    assert_eq!(
        app.stations[1].mic.as_deref(),
        Some("alsa:hw:CARD=Mic1,DEV=0")
    );
    assert_ne!(app.stations[1].colour, app.stations[2].colour);
}

/// Pair and Set Up opens Settings › Stations and sets up each stand newly
/// paired, in turn.
#[test]
fn pair_and_set_up_queues_each_new_pair() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.add_station_on(Some("mic-b".into()));
    app.stands.pairing.open = true;
    app.stands_found(two_found());
    app.pairing_heard(&sim_stand(1), Heard::On(Mic::Station(1)));
    app.pairing_heard(&sim_stand(2), Heard::On(Mic::Station(0)));
    app.pair_heard(true);
    assert!(!app.stands.pairing.open);
    assert_eq!(app.settings_tab, Some(Tab::Stations));
    assert_eq!(app.stands.pairing.set_up_next, [sim_stand(1), sim_stand(2)]);
}

/// The screen drawn at 2560 by 1440: the text it paints.
fn painted(app: &mut TimegrapherApp) -> String {
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        let out = ctx.run(wide(), |ctx| app.pairing_screen(ctx));
        text = painted_text(&out);
    }
    text
}

/// Any count of stands: the title counts the stands to pair, and each has
/// a tile (Hugh 194 on #3235).
#[test]
fn the_screen_takes_any_count_of_stands() {
    for (n, title, ask) in [
        (1, "Stand to pair", "Find which microphone hears Stand A?"),
        (
            2,
            "2 stands to pair",
            "Find which microphone hears each stand?",
        ),
        (
            4,
            "4 stands to pair",
            "Find which microphone hears each stand?",
        ),
    ] {
        let mut app = app_with(None, None, |_| Listed::default(), |_| Ok(None));
        app.stands.find = Finds::with(never);
        app.stands.pairing.open = true;
        app.stands_found(found(n));
        assert_eq!(app.pairing_title(), title);
        let text = painted(&mut app);
        assert!(text.contains(title), "{n}: {text}");
        assert!(text.contains(ask), "{n}: {text}");
        assert_eq!(text.matches("Not paired yet.").count(), n, "{text}");
        assert!(text.contains("Find Pairs"), "{text}");
        assert!(text.contains(&format!("0 of {n} paired")), "{text}");
    }
}

/// With no tile, the title says why: the look still running, no stand
/// found (with the look's notes), or every stand plugged in paired.
#[test]
fn with_no_tile_the_title_says_why() {
    let mut app = app_with(None, None, |_| Listed::default(), |_| Ok(None));
    app.stands.pairing.open = true;
    let (_tx, rx) = std::sync::mpsc::channel();
    app.stands.finding = Some(rx);
    assert_eq!(app.pairing_title(), "Looking for stands…");
    let text = painted(&mut app);
    assert!(text.contains("Looking for stands…"), "{text}");
    assert!(!text.contains("Find which"), "{text}");
    app.stands_found(Found {
        notes: vec!["No servo answers on /dev/ttyACM0.".into()],
        ..Found::default()
    });
    assert_eq!(app.pairing_title(), "No stand found");
    let text = painted(&mut app);
    assert!(text.contains("No stand found"), "{text}");
    assert!(text.contains("No servo answers on /dev/ttyACM0."), "{text}");
    app.stations[0].stand = Some(sim_stand(1));
    app.stands_found(found(1));
    assert_eq!(app.pairing_title(), "Every stand plugged in is paired");
    assert!(painted(&mut app).contains("Every stand plugged in is paired"));
}

/// Pick by Hand keeps the stands heard, then opens Settings › Stations
/// for the one that couldn't be told (Hugh 194).
#[test]
fn pick_by_hand_keeps_the_stands_heard() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.add_station_on(Some("mic-b".into()));
    app.stands.pairing.open = true;
    app.stands_found(found(3));
    app.pairing_heard(&sim_stand(1), Heard::On(Mic::Station(1)));
    app.pairing_heard(&sim_stand(2), Heard::On(Mic::Station(0)));
    app.pairing_heard(&sim_stand(3), Heard::CouldntTell);
    app.pick_by_hand();
    assert_eq!(app.stations[1].stand, Some(sim_stand(1)));
    assert_eq!(app.stations[0].stand, Some(sim_stand(2)));
    assert!(!app.stands.pairing.open);
    assert_eq!(app.settings_tab, Some(Tab::Stations));
}

/// A stand on simulated controller `n`, servos on bus IDs 3 and 4.
fn sim_stand_34(n: usize) -> StandId {
    serde_json::from_str(&format!(
        r#"{{"controller":{{"sim":{n}}},"bus_ids":[3,4]}}"#
    ))
    .unwrap()
}

/// Two stands on one board, one pair sure and one not: once the sure one
/// is kept by its board's new key, the other station's stand moves to it
/// too, so it stays set up (Felix 67 on #3235).
#[test]
fn every_station_on_a_board_kept_again_moves_with_it() {
    fn one_sure(kept: &[StandId]) -> Listed {
        let mut kept = vec![Kept::Unsure; kept.len()];
        kept[0] = Kept::Sure;
        Listed {
            ports: vec!["/dev/ttyUSB0".into()],
            unkept: false,
            kept,
        }
    }
    fn rekey(id: &StandId) -> Result<Option<StandId>, String> {
        assert_eq!(*id, sim_stand(1));
        Ok(Some(sim_stand(7)))
    }
    let mut app = app_with(None, Some(sim_stand(1)), one_sure, rekey);
    app.add_station_on(None);
    app.stations[1].stand = Some(sim_stand_34(1));
    tick(&mut app);
    assert_eq!(app.stations[0].stand, Some(sim_stand(7)));
    assert_eq!(app.stations[1].stand, Some(sim_stand_34(7)));
}

/// A 2560 by 1440 window.
fn wide() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(2560.0, 1440.0),
        )),
        ..Default::default()
    }
}

static QUICK_ASKED: Mutex<Vec<(StandId, Vec<String>)>> = Mutex::new(Vec::new());

/// Two stands, and the only microphone in a Quick Listen: Find Pairs stops
/// it, then asks both stands on that microphone (Hugh 194 on #3235).
#[test]
fn find_pairs_stops_a_quick_listen_then_finds() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        QUICK_ASKED
            .lock()
            .unwrap()
            .push((id.clone(), mics.to_vec()));
        Ok(heard_on(id, mics))
    }
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(finder);
    let base = std::env::temp_dir().join(format!("otg-app-pairing-quick-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.quick_listen = true;
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    assert!(!painted(&mut app).contains("No free microphone"));
    app.find_pairs(&[0, 1]);
    assert!(!app.station_listening(0), "the Quick Listen stopped");
    finish(&mut app);
    let mic = vec!["mic-a".to_string()];
    assert_eq!(
        *QUICK_ASKED.lock().unwrap(),
        [(sim_stand(1), mic.clone()), (sim_stand(2), mic)]
    );
    let _ = std::fs::remove_dir_all(base);
}

/// The same with a watch's take: nothing stops, Find Pairs is greyed, and
/// the line says why (Hugh 194 on #3235).
#[test]
fn a_watchs_take_is_never_stopped_for_find() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(never);
    let base = std::env::temp_dir().join(format!("otg-app-pairing-take-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.quick_listen = false;
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    let text = painted(&mut app);
    assert!(
        text.contains("No free microphone to listen on. Plug one in, or stop a watch's take."),
        "{text}"
    );
    app.find_pairs(&[0, 1]);
    assert!(app.station_listening(0), "the take goes on");
    assert!(!app.stands.find.running());
    assert_eq!(app.stands.pairing.tiles[0].state, State::Ready);
    let _ = std::fs::remove_dir_all(base);
}

/// One microphone in a Quick Listen, one stand: Pair and Set Up stops the
/// Quick Listen and opens Set Up (Walter 231 on #3235).
#[test]
fn pair_and_set_up_stops_a_quick_listen_to_set_up() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(never);
    let base = std::env::temp_dir().join(format!("otg-app-pairing-setup-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.quick_listen = true;
    app.stands.pairing.open = true;
    app.stands_found(found(1));
    app.pair_heard(true);
    app.set_up_next(&egui::Context::default());
    assert!(!app.station_listening(0), "the Quick Listen stopped");
    assert!(app.stands.setup.is_some(), "Set Up opened");
    let _ = std::fs::remove_dir_all(base);
}
