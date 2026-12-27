//! The pairing screen (#3220): when it opens on its own, what each tile
//! says, and what Pair keeps. Find itself is `stand_find_tests.rs`'s.

use super::*;
use crate::app::e_stop::tests::{open_reads, press_esc, wait};
use crate::app::stand_find::tests::{finish, heard_on, on, three};
use crate::app::stand_find::{Finds, Peaks};
use crate::app::stand_row::tests::{sim_stand, two_found};
use crate::app::tests::{painted_text, queued_capture, themed};
use crate::settings::Tape;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use timegrapher_core::capture::InputDevice;
use timegrapher_core::stand::find::Finding;
use timegrapher_core::stand::find_run::{Answer, FindFault};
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
    app.stations[0].stand = stand;
    app.stands.pairing = Pairing::with(lister, rekey);
    app.stands.pairing.read_mics = mic.map(Into::into).into_iter().collect();
    app
}

/// One tick of the listing, as the window draws, whenever it is due; a
/// look the screen started is taken as ended.
fn tick(app: &mut TimegrapherApp) {
    app.stands.finding = None;
    app.stands.pairing.listed_at = None;
    app.pairing_tick(&egui::Context::default());
}

/// A USB microphone on card `Mic{n}`.
fn usb(n: usize) -> InputDevice {
    InputDevice {
        id: format!("alsa:hw:CARD=Mic{n},DEV=0"),
        name: format!("Mic{n}"),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    }
}

fn never(_: &StandId, _: &[String], _: &Peaks) -> Result<Answer, FindFault> {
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
            unkept: Vec::new(),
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
        let ports = PORTS.lock().unwrap().clone();
        Listed {
            ports: ports.clone(),
            unkept: ports,
            kept: vec![Kept::Missing; kept.len()],
        }
    }
    *PORTS.lock().unwrap() = vec!["/dev/ttyACM0".into()];
    let mut app = app_with(None, None, unkept, |_| Ok(None));
    tick(&mut app);
    assert!(app.stands.pairing.open, "opened at launch");
    app.stands.pairing.close();
    tick(&mut app);
    tick(&mut app);
    assert!(!app.stands.pairing.open, "Not Now holds");
    PORTS.lock().unwrap().push("/dev/ttyACM1".into());
    tick(&mut app);
    assert!(app.stands.pairing.open, "opened on the plug-in");
}

/// Closed once, the screen stays closed for the same controller at every
/// later start, and as it is unplugged and plugged in again. Another
/// controller still opens it.
#[test]
fn a_stand_asked_about_is_not_asked_about_at_the_next_start() {
    fn one(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: vec!["serial:A".into()],
            kept: vec![Kept::Missing; kept.len()],
        }
    }
    fn two(kept: &[StandId]) -> Listed {
        let mut l = one(kept);
        l.ports.push("/dev/ttyACM1".into());
        l.unkept.push("serial:B".into());
        l
    }
    let start = |settings: Option<Settings>, lister| {
        let mut app = app_with(None, None, lister, |_| Ok(None));
        if let Some(s) = settings {
            let text = serde_json::to_string(&s).unwrap();
            app.apply_settings(serde_json::from_str(&text).unwrap());
        }
        tick(&mut app);
        app
    };
    let mut first = start(None, one);
    assert!(first.stands.pairing.open, "asked about once");
    assert!(first.settings().stands_asked.is_empty(), "not closed yet");
    first.stands.pairing.close();
    let kept = first.settings();
    let mut again = start(Some(kept.clone()), one);
    assert!(!again.stands.pairing.open, "not at the next start");
    again.stands.pairing.lister = nothing_listed;
    tick(&mut again);
    again.stands.pairing.lister = one;
    tick(&mut again);
    assert!(!again.stands.pairing.open, "nor plugged in again");
    let mut other = start(Some(kept), two);
    assert!(other.stands.pairing.open, "another controller is new");
    other.stands.pairing.close();
    let asked = other.settings().stands_asked;
    assert!(asked.keys().eq(["serial:A", "serial:B"]), "{asked:?}");
}

/// A stand kept with a microphone that may be its twin's, as beside two
/// more USB microphones of one make: the screen opens for the Check once.
/// Closed, it stays closed at later starts, until the microphones have
/// changed places (#4657).
#[test]
fn a_check_of_a_microphone_is_asked_for_once_until_the_twins_change_places() {
    fn sure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Sure; kept.len()],
        }
    }
    let id = |n: usize| format!("alsa:hw:CARD={n},DEV=0");
    let start = |settings: Option<Settings>, port: &str| {
        let mut app = app_with(Some(&id(1)), Some(sim_stand(1)), sure, |_| Ok(None));
        app.add_station_on(Some(id(2)));
        app.stands.pairing.read_mics.push(id(2));
        if let Some(s) = settings {
            app.apply_settings(s);
        }
        app.devices = [1, 2]
            .map(|n| InputDevice {
                id: id(n),
                ..usb(n)
            })
            .into();
        app.stands.pairing.mic_ports.insert(id(1), port.into());
        assert!(app.mic_unsure(0));
        tick(&mut app);
        app
    };
    let (x, y) = ("alsa:usb:1-8,DEV=0", "alsa:usb:1-6,DEV=0");
    let closed = |mut app: TimegrapherApp| {
        assert!(app.stands.pairing.open);
        app.stands.pairing.close();
        assert!(app.mic_unsure(0), "closing says nothing of the pair");
        app.settings()
    };
    let at_x = closed(start(None, x));
    assert_eq!(at_x.stations[0].mic, Some(id(1)), "kept as it was read");
    let again = start(Some(at_x.clone()), x);
    assert!(!again.stands.pairing.open, "not at the next start");
    assert!(again.mic_unsure(0), "still said on its card");
    // Only the last closing counts.
    let at_y = closed(start(Some(at_x.clone()), y));
    closed(start(Some(at_y), x));
    // A port that can't be read is asked about at each start.
    let unread = closed(start(Some(at_x), &id(1)));
    closed(start(Some(unread), &id(1)));
}

/// A stand on a port that was busy was never shown, so closing the screen
/// doesn't count for it: it is asked about at the next start, and the
/// title doesn't say every stand is paired (#4673).
#[test]
fn a_stand_on_a_busy_port_is_asked_about_at_the_next_start() {
    fn two(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into(), "/dev/ttyACM1".into()],
            unkept: vec!["serial:A".into(), "serial:B".into()],
            kept: vec![Kept::Sure; kept.len()],
        }
    }
    let id = |n: usize| format!("alsa:hw:CARD={n},DEV=0");
    let mut app = app_with(Some(&id(1)), Some(sim_stand(1)), two, |_| Ok(None));
    app.add_station_on(Some(id(2)));
    app.stands.pairing.read_mics.push(id(2));
    app.devices = [1, 2]
        .map(|n| InputDevice {
            id: id(n),
            ..usb(n)
        })
        .into();
    let port = "alsa:usb:1-8,DEV=0";
    app.stands.pairing.mic_ports.insert(id(1), port.into());
    let asked = |app: &mut TimegrapherApp, stands: usize, unopened: &[&str]| {
        app.open_pairing();
        app.stands_found(Found {
            unopened: unopened.iter().map(|c| c.to_string()).collect(),
            ..found(stands)
        });
        let title = app.pairing_title();
        app.stands.pairing.close();
        let asked = app.settings().stands_asked;
        (title, asked.into_keys().collect::<Vec<_>>())
    };
    let check = sim_stand(1).detail();
    // The Check's stand wasn't found either: neither it nor B counts.
    let (title, keys) = asked(&mut app, 0, &["serial:B"]);
    assert_eq!(title, "Couldn't look for every stand");
    assert_eq!(keys, ["serial:A"]);
    app.stands.pairing.ports = None;
    tick(&mut app);
    assert!(app.stands.pairing.open, "asked about at the next start");
    // The Check is on the screen, and B's port still couldn't be opened.
    let (_, keys) = asked(&mut app, 1, &["serial:B"]);
    assert_eq!(keys, ["serial:A", &check]);
    let (_, keys) = asked(&mut app, 1, &[]);
    assert_eq!(keys, ["serial:A", "serial:B", &check]);
    // Closed for once, it stays so though its port is busy later.
    let (_, keys) = asked(&mut app, 1, &["serial:B"]);
    assert_eq!(keys, ["serial:A", "serial:B", &check]);
    app.stands.pairing.checks.clear();
    app.stands.pairing.open = true;
    app.stands_found(Found {
        unopened: vec!["serial:B".into()],
        ..found(1)
    });
    assert_eq!(app.pairing_title(), "Couldn't look for every stand");
}

/// A kept stand whose board may be a twin's could turn another watch, so
/// it is asked about at each start until Find has checked it.
#[test]
fn a_board_that_may_be_a_twins_is_asked_about_at_each_start() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    let mut first = app_with(None, Some(sim_stand(1)), unsure, |_| Ok(None));
    tick(&mut first);
    assert!(first.stands.pairing.open);
    first.stands.pairing.close();
    tick(&mut first);
    assert!(!first.stands.pairing.open, "Not Now holds");
    let mut again = app_with(None, None, unsure, |_| Ok(None));
    again.apply_settings(first.settings());
    tick(&mut again);
    assert!(again.stands.pairing.open);
}

/// The same with the app open: a hub with the stand and both microphones
/// is unplugged and plugged in again, and the twins have changed names.
#[test]
fn twins_that_change_places_while_the_app_is_open_are_asked_about() {
    use crate::app::recording::inputs::{PLUGGED_IN, PORTS};
    fn sure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Sure; kept.len()],
        }
    }
    let id = |n: usize| format!("alsa:hw:CARD={n},DEV=0");
    let (x, y) = ("alsa:usb:1-8,DEV=0", "alsa:usb:1-6,DEV=0");
    let plug = |a: &str, b: &str| {
        PLUGGED_IN.set(
            [1, 2]
                .map(|n| InputDevice {
                    id: id(n),
                    ..usb(n)
                })
                .into(),
        );
        PORTS.set(vec![(id(1), a.into()), (id(2), b.into())]);
    };
    plug(x, y);
    let mut app = app_with(Some(&id(1)), Some(sim_stand(1)), sure, |_| Ok(None));
    app.add_station_on(Some(id(2)));
    app.stands.pairing.read_mics.push(id(2));
    app.rescan();
    assert!(app.mic_unsure(0));
    tick(&mut app);
    assert!(app.stands.pairing.open, "asked at launch");
    app.stands.pairing.close();
    let replug = |app: &mut TimegrapherApp| {
        app.stands.pairing.lister = nothing_listed;
        tick(app);
        app.stands.pairing.lister = sure;
        tick(app);
    };
    replug(&mut app);
    assert!(!app.stands.pairing.open, "in the same ports: not again");
    plug(y, x);
    replug(&mut app);
    assert!(app.mic_unsure(0));
    assert!(app.stands.pairing.open, "in the other's port: asked again");
}

/// Microphones that changed places are asked about without listing the
/// inputs as the window draws: a sound system that doesn't answer would
/// hold the window, and its E-STOP, each time. The screen lists them once,
/// as it opens, and what it is closed for is what it then shows.
#[test]
fn a_moved_microphone_is_asked_about_without_listing_the_inputs() {
    use crate::app::recording::inputs::PORTS;
    static LISTED: Mutex<usize> = Mutex::new(0);
    fn sure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Sure; kept.len()],
        }
    }
    fn twins() -> Vec<InputDevice> {
        let on = |n: usize| InputDevice {
            id: format!("alsa:hw:CARD={n},DEV=0"),
            ..usb(n)
        };
        [1, 2].map(on).into()
    }
    let plug = |a: &str, b: &str| {
        let [one, two] = [0, 1].map(|n| twins()[n].id.clone());
        PORTS.set(vec![(one, a.into()), (two, b.into())]);
    };
    let (x, y) = ("alsa:usb:1-8,DEV=0", "alsa:usb:1-6,DEV=0");
    plug(x, y);
    let mics = twins().into_iter().map(|d| d.id).collect::<Vec<_>>();
    let mut app = app_with(Some(&mics[0]), Some(sim_stand(1)), sure, |_| Ok(None));
    app.add_station_on(Some(mics[1].clone()));
    app.stands.pairing.read_mics.push(mics[1].clone());
    app.inputs_listed(twins());
    app.stands.pairing.inputs = || {
        *LISTED.lock().unwrap() += 1;
        Away::answered(Some(twins()))
    };
    let replug = |app: &mut TimegrapherApp| {
        app.stands.pairing.lister = nothing_listed;
        tick(app);
        app.stands.pairing.lister = sure;
        tick(app);
    };
    replug(&mut app);
    assert!(app.stands.pairing.open);
    app.stands.pairing.close();
    // Moved, and no listing answers: the ticks don't ask for one, as
    // `rescan` would have emptied the list.
    plug(y, x);
    app.stands.pairing.asked = true;
    for _ in 0..3 {
        tick(&mut app);
    }
    assert_eq!(app.devices.len(), 2, "not listed by the ticks");
    assert_eq!(*LISTED.lock().unwrap(), 1, "only as the screen opened");
    // The stand is back before its microphone, whose port can't be read
    // yet: it is taken to be where it was, until it is back too.
    PORTS.set(Vec::new());
    replug(&mut app);
    assert!(!app.stands.pairing.open, "no microphone to ask about yet");
    plug(y, x);
    tick(&mut app);
    assert!(app.stands.pairing.open, "in the other's port: asked again");
    assert_eq!(*LISTED.lock().unwrap(), 2);
    app.stands.pairing.close();
    replug(&mut app);
    assert!(!app.stands.pairing.open, "closed for what it showed");
}

/// A sound system that doesn't answer: a listing of `usb(0)` to `usb(2)`
/// that waits until `LET` lets it go, or 20 s, counted in `BEGUN` and
/// `ENDED`.
fn hung() -> Listing {
    BEGUN.fetch_add(1, SeqCst);
    Away::run("hung listing", || {
        let began = std::time::Instant::now();
        while !LET.load(SeqCst) && began.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        ENDED.fetch_add(1, SeqCst);
        Some((0..3).map(usb).collect())
    })
}

static LET: AtomicBool = AtomicBool::new(false);
static BEGUN: AtomicUsize = AtomicUsize::new(0);
static ENDED: AtomicUsize = AtomicUsize::new(0);

/// With a sound system that doesn't answer, the window draws on and Esc
/// stops every stand at once, as the screen opens and while it is open
/// (#4675). The stands found wait for the first listing, so one isn't
/// paired with the only microphone known before it; and a listing begun
/// before Find isn't taken in while Find listens.
#[test]
fn esc_stops_every_stand_while_the_inputs_dont_answer() {
    fn slow(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        std::thread::sleep(std::time::Duration::from_millis(100));
        Ok(heard_on(id, mics).into())
    }
    let esc = |app: &mut TimegrapherApp| {
        open_reads(None);
        press_esc(app);
        assert!(app.e_stop.take().is_some(), "stopped");
    };
    let own = usb(0).id;
    let mut app = app_with(Some(&own), Some(sim_stand(9)), nothing_listed, |_| Ok(None));
    app.stands.find = Finds::with(slow);
    app.devices = vec![usb(0), usb(1)];
    app.stands.pairing.inputs = hung;
    app.open_pairing();
    app.stands.finding = None;
    app.stands_found(found(1));
    // Due again while it is under way: not begun twice.
    app.stands.pairing.inputs_at = None;
    let text = painted(&mut app);
    assert!(text.contains("Looking for stands…") && text.contains("Not Now"));
    assert_eq!(BEGUN.load(SeqCst), 1, "begun twice");
    assert!(app.stands.pairing.tiles.is_empty(), "not paired yet");
    esc(&mut app);
    assert_eq!(ENDED.load(SeqCst), 0, "the window waited for the inputs");

    LET.store(true, SeqCst);
    wait("never taken in", || {
        app.take_listing();
        app.stands.pairing.listing.is_none()
    });
    LET.store(false, SeqCst);
    assert_eq!(app.devices.len(), 3);
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Ready,
        "not paired"
    );

    // Listed again, as every 2 s.
    app.devices.pop();
    app.stands.pairing.inputs_at = None;
    assert!(painted(&mut app).contains("Find Pairs"));
    esc(&mut app);
    assert_eq!(ENDED.load(SeqCst), 1, "the window waited for the inputs");
    app.find_pairs(&[0]);
    assert!(app.stands.find.running());
    LET.store(true, SeqCst);
    wait("never listed", || ENDED.load(SeqCst) == 2);
    finish(&mut app);
    LET.store(false, SeqCst);
    painted(&mut app);
    assert_eq!(app.devices.len(), 2, "taken in though begun before Find");
}

/// A second controller plugged in while the screen's first listing of the
/// inputs is under way: the look began before it, so the screen never shows
/// it, and closing the screen doesn't count for it.
#[test]
fn a_controller_plugged_in_during_the_first_listing_is_asked_about() {
    fn one(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: vec!["serial:A".into()],
            kept: vec![Kept::Missing; kept.len()],
        }
    }
    fn two(kept: &[StandId]) -> Listed {
        let mut l = one(kept);
        l.ports.push("/dev/ttyACM1".into());
        l.unkept.push("serial:B".into());
        l
    }
    let mut app = app_with(None, None, one, |_| Ok(None));
    let (tx, rx) = std::sync::mpsc::channel();
    tick(&mut app);
    assert!(app.stands.pairing.open);
    app.stands.pairing.close();
    // Opened again with a sound system that takes a while.
    app.open_pairing();
    app.stands.pairing.opening = Some(one(&[]));
    app.stands.pairing.listing = Some(Away::on(rx));
    app.stands.finding = None;
    app.stands_found(found(1));
    app.stands.pairing.lister = two;
    tx.send(Some(vec![usb(1)])).unwrap();
    app.take_listing();
    assert_eq!(app.stands.pairing.tiles.len(), 1, "only the first is shown");
    app.stands.pairing.close();
    tick(&mut app);
    assert!(app.stands.pairing.open, "the second is asked about");
}

/// At launch the inputs aren't listed yet: the first check lists them, so
/// a doubted microphone is asked about, never kept as sure.
#[test]
fn a_doubted_microphone_is_asked_about_at_launch_before_any_listing() {
    use crate::app::recording::inputs::PLUGGED_IN;
    fn sure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Sure; kept.len()],
        }
    }
    let card = |n: usize| InputDevice {
        id: format!("alsa:hw:CARD={n},DEV=0"),
        ..usb(n)
    };
    let mut app = app_with(Some(&card(1).id), Some(sim_stand(1)), sure, |_| Ok(None));
    app.add_station_on(Some(card(2).id));
    app.bench.recording.devices_listed = false;
    PLUGGED_IN.set(vec![card(1), card(2)]);
    tick(&mut app);
    assert!(app.mic_unsure(0), "not kept as sure");
    assert!(app.stands.pairing.open);
}

/// Closed for one controller at one start and for another at the next: both
/// stay closed.
#[test]
fn each_controller_closed_for_stays_so() {
    fn on(key: &str, kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: vec![key.into()],
            kept: vec![Kept::Missing; kept.len()],
        }
    }
    let start = |s: Option<Settings>, lister: fn(&[StandId]) -> Listed| {
        let mut app = app_with(None, None, lister, |_| Ok(None));
        s.into_iter().for_each(|s| app.apply_settings(s));
        tick(&mut app);
        let opened = app.stands.pairing.open;
        app.stands.pairing.close();
        (opened, app.settings())
    };
    let (a, s) = start(None, |k| on("serial:A", k));
    let (b, s) = start(Some(s), |k| on("serial:B", k));
    let (again, _) = start(Some(s), |k| on("serial:A", k));
    assert_eq!((a, b, again), (true, true, false));
}

/// A board and a microphone both in doubt: the closed Check of the
/// microphone doesn't answer for the board.
#[test]
fn a_doubted_board_with_a_doubted_microphone_is_asked_about_at_each_start() {
    use crate::app::recording::inputs::{PLUGGED_IN, PORTS};
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    let id = |n: usize| format!("alsa:hw:CARD={n},DEV=0");
    PLUGGED_IN.set(
        [1, 2]
            .map(|n| InputDevice {
                id: id(n),
                ..usb(n)
            })
            .into(),
    );
    PORTS.set(
        [1, 2]
            .map(|n| (id(n), format!("alsa:usb:1-{n},DEV=0")))
            .into(),
    );
    let start = |s: Option<Settings>| {
        let mut app = app_with(Some(&id(1)), Some(sim_stand(1)), unsure, |_| Ok(None));
        app.add_station_on(Some(id(2)));
        app.stands.pairing.read_mics.push(id(2));
        s.into_iter().for_each(|s| app.apply_settings(s));
        app.rescan();
        assert!(app.mic_unsure(0));
        tick(&mut app);
        assert!(app.stands.pairing.open);
        app.stands.pairing.close();
        app.settings()
    };
    let closed = start(None);
    start(Some(closed));
}

/// Not Now (or Esc) and Pair Only each count as closing it.
#[test]
fn not_now_and_pair_only_close_it_for_later_starts() {
    fn one(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: vec!["serial:A".into()],
            kept: vec![Kept::Missing; kept.len()],
        }
    }
    for esc in [true, false] {
        let mut app = app_with(None, None, one, |_| Ok(None));
        tick(&mut app);
        assert!(app.stands.pairing.open);
        if esc {
            let ctx = themed();
            let key = egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            for events in [vec![], vec![key]] {
                let input = egui::RawInput { events, ..wide() };
                let _ = ctx.run(input, |ctx| app.pairing_screen(ctx));
            }
        } else {
            app.pair_heard(false);
        }
        assert!(!app.stands.pairing.open);
        let kept = app.settings().stands_asked;
        assert!(kept.keys().eq(["serial:A"]), "esc {esc}: {kept:?}");
    }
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
    assert!(app.stands.pairing.read_mics.is_empty(), "sure now");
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
            unkept: Vec::new(),
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    fn rekey(id: &StandId) -> Result<Option<StandId>, String> {
        CHECK_KEPT.lock().unwrap().push(id.clone());
        Ok(None)
    }
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        Ok(heard_on(id, mics).into())
    }
    let mut app = app_with(Some(&on(1)), Some(sim_stand(1)), unsure, rekey);
    app.stands.find = Finds::with(finder);
    tick(&mut app);
    assert!(app.stands.pairing.open);
    assert!(CHECK_KEPT.lock().unwrap().is_empty(), "not kept at launch");
    app.stands_found(found(1));
    let tile = &app.stands.pairing.tiles[0];
    assert_eq!((tile.check, &tile.state), (Some(0), &State::Ready));
    // Its station's stand, named by that station, not by its letter
    // (#3260).
    assert_eq!(tile.name, "Station 1's stand");
    let text = painted(&mut app);
    assert!(
        text.contains("Find which microphone hears Station 1's stand?"),
        "{text}"
    );
    app.find_pairs(&[0]);
    finish(&mut app);
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Heard(Heard::On(Mic::Station(0)))
    );
    app.pair_heard(false);
    assert_eq!(*CHECK_KEPT.lock().unwrap(), [sim_stand(1)]);
    assert_eq!(app.stations[0].stand, Some(sim_stand(1)));
    assert!(app.stands.pairing.read_mics.is_empty());
}

/// A Check whose own station's microphone was left out takes no
/// microphone from a new stand: both heard loudest on one free
/// microphone, the Check's tile says Find couldn't listen on its station's
/// microphone, and the new stand still pairs there (Vernon 372).
#[test]
fn a_check_left_without_its_microphone_takes_none_from_a_new_stand() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into(), "/dev/ttyACM1".into()],
            unkept: vec!["/dev/ttyACM1".into()],
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    fn finder(_: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        let free = mics.iter().position(|m| m.contains("Mic1")).unwrap();
        let own = mics.iter().position(|m| *m == on(1)).unwrap();
        let mut a: Answer = Finding::Paired(timegrapher_core::stand::find::Pairing {
            input: free,
            rise_db: 7.0,
            chance_db: 1.1,
            next: None,
        })
        .into();
        a.dropped = vec![(own, "it sent no sound in 5 s".into())];
        Ok(a)
    }
    let mut app = app_with(Some(&on(1)), Some(sim_stand(1)), unsure, |_| Ok(None));
    app.devices = vec![usb(1)];
    app.stands.find = Finds::with(finder);
    tick(&mut app);
    app.stands_found(found(2));
    assert_eq!(app.stands.pairing.tiles[0].check, Some(0));
    assert_eq!(app.stands.pairing.tiles[1].check, None);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Heard(Heard::Fault(
            "Couldn't listen on Station 1's microphone.".into()
        ))
    );
    assert_eq!(
        app.stands.pairing.tiles[1].state,
        State::Heard(Heard::On(Mic::Free("alsa:hw:CARD=Mic1,DEV=0".into())))
    );
}

/// A Check tile is a pair its station keeps already: before Find it
/// counts as paired, "1 of 1 paired", not "0 of 1" (#3307). Pair stays
/// off: nothing has been heard to keep.
#[test]
fn a_check_tile_counts_as_paired_before_find() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    let mut app = app_with(Some(&on(1)), Some(sim_stand(1)), unsure, |_| Ok(None));
    app.stands.find = Finds::with(never);
    tick(&mut app);
    app.stands_found(found(1));
    assert_eq!(app.stands.pairing.tiles[0].check, Some(0));
    assert_eq!(app.stands.pairing.paired(), 1);
    assert_eq!(app.stands.pairing.heard(), 0);
    let text = painted(&mut app);
    assert!(text.contains("1 of 1 paired"), "{text}");
    // Pair goes by what was heard: greyed with only the Check, drawn
    // plainly once Find hears it (Vernon 372).
    let greyed = [
        drawn_alpha(&mut app, "Pair Only"),
        drawn_alpha(&mut app, "Pair and Set Up"),
    ];
    app.pairing_heard(&sim_stand(1), Heard::On(Mic::Station(0)));
    let shown = [
        drawn_alpha(&mut app, "Pair Only"),
        drawn_alpha(&mut app, "Pair and Set Up"),
    ];
    for (g, s) in greyed.iter().zip(shown) {
        assert!(*g < s, "greyed {greyed:?}, shown {shown:?}");
    }
}

/// The Check tile's own station's microphone left out of Find (it sent
/// nothing): the tile says Find couldn't listen there, never "Couldn't
/// tell" or another microphone (#3307).
#[test]
fn a_check_whose_own_microphone_is_left_out_says_so() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        let mut a: Answer = heard_on(id, mics).into();
        a.dropped = vec![(0, "it sent no sound in 5 s".into())];
        Ok(a)
    }
    let mut app = app_with(Some(&on(1)), Some(sim_stand(1)), unsure, |_| Ok(None));
    app.stands.find = Finds::with(finder);
    tick(&mut app);
    app.stands_found(found(1));
    app.find_pairs(&[0]);
    finish(&mut app);
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Heard(Heard::Fault(
            "Couldn't listen on Station 1's microphone.".into()
        ))
    );
    // A fault tile already says why: no left-out line (Hugh 205).
    let text = painted(&mut app);
    assert!(!text.contains("Left out"), "{text}");
}

/// A station listening keeps its stand unmoved: its Check tile says so,
/// and Find Pairs leaves it.
#[test]
fn a_station_listening_is_not_moved() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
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
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.devices = vec![usb(1), usb(2)];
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
    fn by_card(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        let n = crate::app::stand_find::tests::controller(id);
        let renamed: Vec<String> = (mics.iter())
            .map(|m| m.replace(&format!("alsa:hw:CARD=Mic{n},DEV=0"), &on(n)))
            .collect();
        Ok(heard_on(id, &renamed).into())
    }
    app.stands.find = Finds::with(by_card);
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    // The names and colours the tiles show are the ones Pair gives.
    let shown: Vec<(String, Tape)> = app.new_station_names().collect();
    assert_eq!(shown[0].0, "Station 2");
    app.pair_heard(false);
    assert_eq!(
        [&shown[0], &shown[1]].map(|(n, t)| (n.clone(), Some(*t))),
        [1, 2].map(|i| (app.stations[i].name.clone(), app.stations[i].colour))
    );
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
    painted_at(app, wide())
}

/// The screen drawn in window `input`: the text it paints.
fn painted_at(app: &mut TimegrapherApp, input: egui::RawInput) -> String {
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        let out = ctx.run(input.clone(), |ctx| app.pairing_screen(ctx));
        text = painted_text(&out);
    }
    text
}

/// A Find that left a microphone out says so on the tile it heard, and
/// on the one it couldn't tell, so a pair to a neighbouring microphone is
/// never silent; the hover gives why (#3307, Hugh 205).
#[test]
fn a_tile_says_which_microphone_find_left_out() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        let mut a: Answer = heard_on(id, mics).into();
        a.dropped = vec![(0, "the device is busy".into())];
        Ok(a)
    }
    // Stand A heard on Station 2's microphone; Stand B on none.
    let mut app = three(["mic-a", &on(1), "mic-c"], finder);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    let text = painted(&mut app);
    let line = "Left out Station 1's microphone: it sent no sound.";
    assert_eq!(text.matches(line).count(), 2, "{text}");
    assert_eq!(
        crate::app::stand_find::left_out_line(&app.stands.pairing.tiles[0].left_out),
        Some((
            line.into(),
            "Station 1's microphone: This input is busy or missing. If the desktop sound server is running it is probably \
             holding it: choose the system default instead, or close what is using it. \
             Otherwise check the microphone is plugged in. (the device is busy)"
                .into()
        ))
    );
    // Wiggle Again clears it until Find answers again.
    app.stands.find = Finds::held();
    app.find_pairs(&[1]);
    assert!(app.stands.pairing.tiles[1].left_out.is_empty());
}

/// Two microphones left out: one line names both (#3307, Hugh 205).
#[test]
fn a_tile_names_every_microphone_find_left_out() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        let mut a: Answer = heard_on(id, mics).into();
        a.dropped = vec![
            (0, "it sent no sound in 5 s".into()),
            (2, "the device is busy".into()),
        ];
        Ok(a)
    }
    let mut app = three(["mic-a", &on(1), "mic-c"], finder);
    app.find_pairs(&[0]);
    finish(&mut app);
    assert_eq!(
        crate::app::stand_find::left_out_line(&app.stands.pairing.tiles[0].left_out),
        Some((
            "Left out Station 1's microphone, Station 3's microphone: they sent no sound.".into(),
            "Station 1's microphone: it sent no sound in 5 s\n\
             Station 3's microphone: This input is busy or missing. If the desktop sound server is running it is probably \
             holding it: choose the system default instead, or close what is using it. \
             Otherwise check the microphone is plugged in. (the device is busy)"
                .into()
        ))
    );
    let text = painted(&mut app);
    assert!(
        text.contains(
            "Left out Station 1's microphone, Station 3's microphone: they sent no sound."
        ),
        "{text}"
    );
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
    // Nothing to pair: no count of none, no greyed Pair, and a plain Close
    // (#3462).
    let text = painted(&mut app);
    for gone in ["0 of 0", "Pair Only", "Pair and Set Up", "Not Now"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    assert!(text.contains("Close"), "{text}");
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
            unkept: Vec::new(),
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
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        QUICK_ASKED
            .lock()
            .unwrap()
            .push((id.clone(), mics.to_vec()));
        Ok(heard_on(id, mics).into())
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

static PLUGGED: Mutex<Vec<InputDevice>> = Mutex::new(Vec::new());

/// A USB microphone plugged in while the screen is open is offered: the
/// inputs are listed again (Vernon 330 on #3235).
#[test]
fn a_microphone_plugged_in_while_the_screen_is_open_is_offered() {
    let mut app = app_with(None, None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(never);
    app.stands.pairing.inputs = || Away::answered(Some(PLUGGED.lock().unwrap().clone()));
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    painted(&mut app);
    assert!(app.pairing_mics().is_empty());
    PLUGGED.lock().unwrap().push(usb(1));
    app.stands.pairing.inputs_at = None;
    painted(&mut app);
    let ids: Vec<String> = app.pairing_mics().into_iter().map(|(_, id)| id).collect();
    assert_eq!(ids, ["alsa:hw:CARD=Mic1,DEV=0"]);
}

/// Always hears the stand on the first microphone offered.
fn first(_: &StandId, _: &[String], _: &Peaks) -> Result<Answer, FindFault> {
    Ok(Finding::Paired(timegrapher_core::stand::find::Pairing {
        input: 0,
        rise_db: 7.0,
        chance_db: 1.1,
        next: None,
    })
    .into())
}

/// Wiggle Again never pairs a second stand with a microphone another tile
/// was heard on: a free one or a station's (Vernon 330 on #3235).
#[test]
fn wiggle_again_leaves_out_a_microphone_another_tile_heard() {
    let mut app = app_with(None, None, |_| Listed::default(), |_| Ok(None));
    app.devices = vec![usb(1), usb(2)];
    app.stands.find = Finds::with(first);
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    let x = Mic::Free("alsa:hw:CARD=Mic1,DEV=0".into());
    app.pairing_heard(&sim_stand(1), Heard::On(x));
    app.pairing_heard(&sim_stand(2), Heard::CouldntTell);
    app.find_pairs(&[1]);
    finish(&mut app);
    assert_eq!(
        app.stands.pairing.tiles[1].state,
        State::Heard(Heard::On(Mic::Free("alsa:hw:CARD=Mic2,DEV=0".into())))
    );

    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.add_station_on(Some("mic-b".into()));
    app.stands.find = Finds::with(first);
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    app.pairing_heard(&sim_stand(1), Heard::On(Mic::Station(0)));
    app.pairing_heard(&sim_stand(2), Heard::CouldntTell);
    app.find_pairs(&[1]);
    finish(&mut app);
    assert_eq!(
        app.stands.pairing.tiles[1].state,
        State::Heard(Heard::On(Mic::Station(1)))
    );
}

static TWIN_KEPT: Mutex<Vec<StandId>> = Mutex::new(Vec::new());

/// A stand surely its own, but its microphone a card kept by number
/// beside another station's: the pair is unsure, so the screen opens with
/// a Check tile and the launch doesn't keep it again (Vernon 330).
#[test]
fn a_sure_stand_with_an_unsure_microphone_is_a_check() {
    fn sure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Sure; kept.len()],
        }
    }
    fn rekey(id: &StandId) -> Result<Option<StandId>, String> {
        TWIN_KEPT.lock().unwrap().push(id.clone());
        Ok(None)
    }
    let card = |n: usize| InputDevice {
        id: format!("alsa:hw:CARD={n},DEV=0"),
        name: "USB Audio".into(),
        ..usb(n)
    };
    let mut app = app_with(
        Some("alsa:hw:CARD=1,DEV=0"),
        Some(sim_stand(1)),
        sure,
        rekey,
    );
    app.devices = vec![card(1), card(2)];
    app.add_station_on(Some("alsa:hw:CARD=2,DEV=0".into()));
    app.stands
        .pairing
        .read_mics
        .push("alsa:hw:CARD=2,DEV=0".into());
    assert!(app.mic_unsure(0));
    tick(&mut app);
    assert!(app.stands.pairing.open);
    assert!(TWIN_KEPT.lock().unwrap().is_empty(), "not kept at launch");
    app.stands_found(found(1));
    assert_eq!(app.stands.pairing.tiles[0].check, Some(0));
}

/// The same where the microphone is first listed as the screen opens: the
/// screen asks about what that listing shows.
#[test]
fn a_microphone_first_listed_as_the_screen_opens_can_be_a_check() {
    fn sure(kept: &[StandId]) -> Listed {
        Listed {
            kept: vec![Kept::Sure; kept.len()],
            ..Listed::default()
        }
    }
    fn card(n: usize) -> InputDevice {
        InputDevice {
            id: format!("alsa:hw:CARD={n},DEV=0"),
            ..usb(n)
        }
    }
    let mut app = app_with(Some(&card(1).id), Some(sim_stand(1)), sure, |_| Ok(None));
    app.add_station_on(Some(card(2).id));
    app.stands.pairing.inputs = || Away::answered(Some(vec![card(1), card(2)]));
    assert!(!app.mic_unsure(0), "not listed yet");
    app.open_pairing();
    app.stands_found(found(1));
    assert_eq!(app.stands.pairing.tiles[0].check, Some(0));
}

/// A Check tile is never paired at once, even with one free microphone.
#[test]
fn a_check_tile_is_never_paired_at_once() {
    let mut app = app_with(
        Some("mic-a"),
        Some(sim_stand(1)),
        |_| Listed::default(),
        |_| Ok(None),
    );
    app.stands.pairing.open = true;
    app.stands.pairing.checks = vec![sim_stand(1)];
    // A free microphone on another station: still no pair without a Check.
    app.add_station_on(Some("mic-b".into()));
    app.stands_found(found(1));
    let tile = &app.stands.pairing.tiles[0];
    assert_eq!((tile.check, &tile.state), (Some(0), &State::Ready));
    // Its station's stand, named by that station, not by its letter
    // (#3260).
    assert_eq!(tile.name, "Station 1's stand");
    let text = painted(&mut app);
    assert!(
        text.contains("Find which microphone hears Station 1's stand?"),
        "{text}"
    );
    // The line naming its station has the station's mark (#3225).
    app.stations[0].colour = Some(crate::settings::Tape::Violet);
    let ctx = themed();
    let _ = ctx.run(wide(), |ctx| app.pairing_screen(ctx));
    let out = ctx.run(wide(), |ctx| app.pairing_screen(ctx));
    let violet = crate::app::stations::tape_in(crate::settings::Tape::Violet);
    let kept = "Kept by Station 1. Find Pairs checks it.";
    assert!(crate::app::stations::marked(&out, kept, violet));
    // At 800 wide a long name wraps beside the mark, and the tile keeps
    // its width (Hugh 204 on #3304).
    let narrow = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(800.0, 600.0),
        )),
        ..Default::default()
    };
    let drawn = |app: &mut TimegrapherApp| {
        let _ = ctx.run(narrow.clone(), |ctx| app.pairing_screen(ctx));
        ctx.run(narrow.clone(), |ctx| app.pairing_screen(ctx))
    };
    let right = |out: &egui::FullOutput| {
        (out.shapes.iter())
            .map(|c| c.shape.visual_bounding_rect().right())
            .fold(f32::MIN, f32::max)
    };
    let before = right(&drawn(&mut app));
    let long = "Weishi QC bench, left end of the second shelf";
    app.stations[0].name = long.into();
    let out = drawn(&mut app);
    let kept = format!("Kept by {long}. Find Pairs checks it.");
    let rows = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == kept => Some(t.galley.rows.len()),
            _ => None,
        })
        .expect("the long line");
    assert!(rows >= 2, "{rows} rows");
    assert_eq!(right(&out), before, "the tile kept its width");
    assert!(crate::app::stations::marked(&out, &kept, violet));
    // A tile whose station listens says so beside the station's mark
    // (Vernon 368 on #3304).
    app.stands.pairing.tiles[0].state = State::Listening(0);
    let out = drawn(&mut app);
    let listening = format!("{long} is listening.");
    assert!(crate::app::stations::marked(&out, &listening, violet));
}

/// Every station's microphone is offered to Find: no station is
/// skipped for its kind, as none has one (#3258).
#[test]
fn every_stations_microphone_is_offered() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    let c = app.add_station_on(Some("mic-c".into()));
    let mics: Vec<Mic> = app
        .find_mics(&[], false)
        .into_iter()
        .map(|(m, _)| m)
        .collect();
    assert_eq!(mics, [Mic::Station(0), Mic::Station(c)]);
}

/// Pair and Set Up sets up the first tile's stand first, then the next.
#[test]
fn pair_and_set_up_takes_the_stands_in_tile_order() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.add_station_on(Some("mic-b".into()));
    app.stands.pairing.open = true;
    app.stands_found(two_found());
    app.pairing_heard(&sim_stand(1), Heard::On(Mic::Station(1)));
    app.pairing_heard(&sim_stand(2), Heard::On(Mic::Station(0)));
    app.pair_heard(true);
    app.set_up_next(&egui::Context::default());
    assert_eq!(
        app.stands.pairing.set_up_next,
        [sim_stand(2)],
        "Stand A first"
    );
}

static LISTED_OPEN: Mutex<usize> = Mutex::new(0);

/// While the screen is open, the ports aren't listed.
#[test]
fn the_ports_are_not_listed_while_the_screen_is_open() {
    fn counted(kept: &[StandId]) -> Listed {
        *LISTED_OPEN.lock().unwrap() += 1;
        nothing_listed(kept)
    }
    let mut app = app_with(None, None, counted, |_| Ok(None));
    app.stands.pairing.open = true;
    tick(&mut app);
    assert_eq!(*LISTED_OPEN.lock().unwrap(), 0);
}

/// Stop and Find on a watch's take stops it, then finds its stand.
#[test]
fn stop_and_find_stops_the_take_then_finds() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    let mut app = app_with(Some(&on(1)), Some(sim_stand(1)), unsure, |_| Ok(None));
    app.stands.find = Finds::with(|id, mics, _| Ok(heard_on(id, mics).into()));
    let base = std::env::temp_dir().join(format!("otg-app-pairing-stop-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    tick(&mut app);
    app.stands_found(found(1));
    assert_eq!(app.stands.pairing.tiles[0].state, State::Listening(0));
    app.stop_and_find(0, 0);
    assert!(!app.station_listening(0));
    finish(&mut app);
    assert_eq!(
        app.stands.pairing.tiles[0].state,
        State::Heard(Heard::On(Mic::Station(0)))
    );
    let _ = std::fs::remove_dir_all(base);
}

/// A microphone read from the settings is unsure until a pair says so,
/// and written back exactly as it was read until then.
#[test]
fn a_microphone_read_back_is_kept_as_read_until_sure() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.add_station_on(Some("alsa:hw:CARD=X,DEV=0".into()));
    let kept = app.settings();
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(kept);
    assert!(back
        .stands
        .pairing
        .read_mics
        .iter()
        .any(|m| m == "alsa:hw:CARD=X,DEV=0"));
    assert_eq!(
        back.stations_kept()[1].mic.as_deref(),
        Some("alsa:hw:CARD=X,DEV=0")
    );
}

/// The first "Station N" no station is shown as: Station 1 with none, or
/// with a gap where Station 1 was removed.
#[test]
fn a_new_station_takes_the_first_free_number() {
    use crate::app::stations::next_station;
    assert_eq!(next_station(&[], &[]).name, "Station 1");
    let shown = ["Station 2".to_string()];
    assert_eq!(next_station(&shown, &[]).name, "Station 1");
    let shown = ["Station 1".to_string(), "Station 2".to_string()];
    assert_eq!(next_station(&shown, &[]).name, "Station 3");
}

/// The faded strength of the text `words` drawn on the screen.
fn drawn_alpha(app: &mut TimegrapherApp, words: &str) -> u8 {
    let ctx = themed();
    let mut alpha = None;
    for _ in 0..2 {
        let out = ctx.run(wide(), |ctx| app.pairing_screen(ctx));
        alpha = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                let colour = t.override_text_color.unwrap_or(t.fallback_color);
                Some((colour.a() as f32 * t.opacity_factor) as u8)
            }
            _ => None,
        });
    }
    alpha.unwrap_or_else(|| panic!("{words} not drawn"))
}

/// Wiggle Again is greyed when no microphone is free, here the only one
/// held by the other tile, and not once one is (Vernon 330).
#[test]
fn wiggle_again_is_greyed_with_no_free_microphone() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(never);
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    app.pairing_heard(&sim_stand(1), Heard::On(Mic::Station(0)));
    app.pairing_heard(&sim_stand(2), Heard::CouldntTell);
    assert!(app.pairing_mics().is_empty());
    let greyed = drawn_alpha(&mut app, "Wiggle Again");
    // A free microphone plugged in: the same button drawn plainly.
    app.devices = vec![usb(1)];
    assert!(!app.pairing_mics().is_empty());
    let shown = drawn_alpha(&mut app, "Wiggle Again");
    assert!(greyed < shown, "greyed {greyed}, shown {shown}");
}

static RELISTED: Mutex<usize> = Mutex::new(0);

/// While Find listens, the inputs aren't listed again: the microphones it
/// has open stay as they are (Vernon 330).
#[test]
fn the_inputs_are_not_listed_again_while_find_listens() {
    fn slow(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        std::thread::sleep(std::time::Duration::from_millis(300));
        Ok(heard_on(id, mics).into())
    }
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.find = Finds::with(slow);
    app.stands.pairing.inputs = || {
        *RELISTED.lock().unwrap() += 1;
        Away::answered(None)
    };
    app.stands.pairing.open = true;
    app.stands_found(found(2));
    app.find_pairs(&[0, 1]);
    assert!(app.stands.find.running());
    let before = *RELISTED.lock().unwrap();
    app.stands.pairing.inputs_at = None;
    painted(&mut app);
    assert_eq!(*RELISTED.lock().unwrap(), before);
    finish(&mut app);
}

/// A take's microphone stays picked even if a listing leaves it out.
#[test]
fn a_takes_microphone_is_kept_through_a_listing_without_it() {
    let mut app = app_with(Some("mic-a"), None, |_| Listed::default(), |_| Ok(None));
    app.stands.pairing.inputs = || Away::answered(Some(vec![usb(1)]));
    let base = std::env::temp_dir().join(format!("otg-app-pairing-relist-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    let own = Some(("own".to_string(), Some("mic-a".to_string())));
    app.bench.recording.unplugged = own;
    app.relist_inputs();
    assert_eq!(app.bench.recording.device.as_deref(), Some("mic-a"));
    assert_eq!(
        app.bench.recording.own_mic(),
        Some("own"),
        "stands in still"
    );
    let _ = std::fs::remove_dir_all(base);
}

/// Each text the screen paints in window `input`, with its top.
fn painted_tops(app: &mut TimegrapherApp, input: egui::RawInput) -> Vec<(String, f32)> {
    let ctx = themed();
    let mut tops = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(input.clone(), |ctx| app.pairing_screen(ctx));
        tops = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos.y)),
                _ => None,
            })
            .collect();
    }
    tops
}

/// While Find runs, at 1400 pt and over, a Listening strip above the
/// tiles shows every microphone it listens on, each with a meter to its
/// peak as Find hears it; the tiles keep one height. Narrower, and once
/// Find ends, there is no strip (Hugh 197 on #3250).
#[test]
fn the_listening_strip_shows_each_microphones_level_when_wide() {
    fn finder(id: &StandId, mics: &[String], peaks: &Peaks) -> Result<Answer, FindFault> {
        for (k, m) in peaks.lock().unwrap().iter_mut().enumerate() {
            m.hear(&[0.5 / (k + 1) as f32]);
        }
        std::thread::sleep(Duration::from_millis(500));
        Ok(heard_on(id, mics).into())
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], finder);
    let names: Vec<String> = (0..3).map(|i| app.station_title(i)).collect();
    app.find_pairs(&[0, 1]);
    let until = Instant::now() + Duration::from_secs(5);
    while app.stands.find.levels().iter().any(|(_, p)| p.is_none()) {
        assert!(Instant::now() < until, "no levels");
        std::thread::sleep(Duration::from_millis(5));
    }
    let levels = app.stands.find.levels();
    assert_eq!(levels.len(), 3);
    for (k, (name, peak)) in levels.iter().enumerate() {
        assert_eq!(*name, names[k]);
        let want = 20.0 * (0.5 / (k + 1) as f64).log10();
        assert!((peak.unwrap() - want).abs() < 1e-3, "{k}: {peak:?}");
    }
    let wide_tops = painted_tops(&mut app, wide());
    let top = |words: &str| {
        (wide_tops.iter())
            .find(|(t, _)| t == words)
            .map(|(_, y)| *y)
            .unwrap_or_else(|| panic!("no {words}: {wide_tops:?}"))
    };
    for n in &names {
        let at: Vec<f32> = (wide_tops.iter())
            .filter(|(t, _)| t == n)
            .map(|(_, y)| *y)
            .collect();
        assert_eq!(at.len(), 1, "{n} once: {wide_tops:?}");
        assert!(at[0] < top("Stand A"), "{n} above the tiles");
    }
    // Within the moving tile's wider outline (2 pt, the others 1 pt).
    assert!(
        (top("Wiggling…") - top("Waiting")).abs() <= 1.0,
        "the tiles keep one height: {wide_tops:?}"
    );
    let narrow = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1000.0, 800.0),
        )),
        ..Default::default()
    };
    let narrow_text = painted_at(&mut app, narrow);
    assert!(narrow_text.contains("Wiggling…"), "{narrow_text}");
    for n in &names {
        assert!(!narrow_text.contains(n.as_str()), "{n}: {narrow_text}");
    }
    finish(&mut app);
    assert!(app.stands.find.levels().is_empty(), "none once Find ends");
    let after = painted(&mut app);
    assert!(!after.contains("Finding which microphone"), "{after}");
}

/// Five microphones listening: the strip shows four a row, the fifth on
/// a row of its own below them (Vernon 342).
#[test]
fn the_listening_strip_wraps_after_four_microphones() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        std::thread::sleep(Duration::from_millis(300));
        Ok(heard_on(id, mics).into())
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], finder);
    for mic in ["mic-d", "mic-e"] {
        app.add_station();
        let last = app.stations.len() - 1;
        app.stations[last].mic = Some(mic.into());
    }
    let names: Vec<String> = (0..5).map(|i| app.station_title(i)).collect();
    app.find_pairs(&[0, 1]);
    assert_eq!(app.stands.find.levels().len(), 5);
    let tops = painted_tops(&mut app, wide());
    let y = |n: &str| {
        let at: Vec<f32> = (tops.iter())
            .filter(|(t, _)| t == n)
            .map(|(_, y)| *y)
            .collect();
        assert_eq!(at.len(), 1, "{n} once: {tops:?}");
        at[0]
    };
    for n in &names[1..4] {
        assert_eq!(y(n), y(&names[0]), "{n} on the first row");
    }
    assert!(
        y(&names[4]) > y(&names[0]) + 10.0,
        "the fifth below: {tops:?}"
    );
    finish(&mut app);
}

/// A meter with no peak, as one not listening, paints no bar: one filled
/// shape fewer than a meter with one, all else the same (Vernon 342).
#[test]
fn a_meter_with_no_peak_paints_no_bar() {
    let rects = |peak: Option<f64>| {
        let ctx = themed();
        let out = ctx.run(wide(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::app::settings_pane::level_bar(ui, 300.0, 10.0, peak);
            });
        });
        (out.shapes.iter())
            .filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT))
            .count()
    };
    assert_eq!(rects(None) + 1, rects(Some(-20.0)));
}

/// A long station name wraps in the headline and on its tile, before Find
/// and once heard: every word stays in the window, and Not Now where it
/// is with a short name (#3315).
#[test]
fn a_long_station_name_keeps_the_screen_in_the_window() {
    fn unsure(kept: &[StandId]) -> Listed {
        Listed {
            ports: vec!["/dev/ttyACM0".into()],
            unkept: Vec::new(),
            kept: vec![Kept::Unsure; kept.len()],
        }
    }
    let mut app = app_with(Some(&on(1)), Some(sim_stand(1)), unsure, |_| Ok(None));
    app.stands.find = Finds::with(never);
    tick(&mut app);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 900.0));
    let mut not_now = |name: &str, heard: bool| {
        app.stations[0].name = name.into();
        app.stands_found(found(1));
        if heard {
            app.pairing_heard(&sim_stand(1), Heard::On(Mic::Station(0)));
        }
        let ctx = themed();
        let mut out = None;
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(window),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| app.pairing_screen(ctx)));
        }
        let mut at = None;
        for c in &out.unwrap().shapes {
            let egui::Shape::Text(t) = &c.shape else {
                continue;
            };
            let r = t.galley.rect.translate(t.pos.to_vec2());
            let words = t.galley.text();
            assert!(window.contains_rect(r), "{name}: {words} at {r:?}");
            if words == "Not Now" {
                at = Some(r);
            }
        }
        at.expect("Not Now")
    };
    let long = "Weishi QC bench, left end of the second shelf by the window";
    for heard in [false, true] {
        assert_eq!(not_now(long, heard), not_now("Bench", heard), "{heard}");
    }
}
