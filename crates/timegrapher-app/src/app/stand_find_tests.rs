//! Find Each Stand's Microphone: each stand the look found moves in turn
//! while the free stations' microphones listen; the station Find hears it
//! on gets it; a station listening is left out, its stand never moved;
//! "Couldn't tell", a fault, or two stands heard on one microphone pair
//! nothing; and nothing else moves or listens while it runs.
//!
//! Core's Find is the tests' own here: it answers from which simulated
//! microphone each stand is "on" (core's own tests check the hearing),
//! and notes what it was asked, so the tests see which stands moved and
//! which microphones listened.

use super::*;
use crate::app::stand_row::tests::{click_last, sim_stand, two_found};
use crate::app::tests::{painted_text, queued_capture, screen, themed};
use std::sync::Mutex;
use timegrapher_core::stand::find::{Doubt, Pairing};
use timegrapher_core::stand::pairing::{Found, WiggleFault};

/// The simulated controller a stand is on: "simulated controller 2, …".
fn controller(id: &StandId) -> usize {
    let d = id.detail();
    let n = d.trim_start_matches("simulated controller ");
    n[..n.find(',').unwrap()].parse().unwrap()
}

/// Stand `n`'s own microphone: "on-n".
fn on(n: usize) -> String {
    format!("on-{n}")
}

/// Pairs each stand with the microphone named for it ([`on`]); else
/// "Couldn't tell".
fn heard_on(id: &StandId, mics: &[String]) -> Finding {
    match mics.iter().position(|m| *m == on(controller(id))) {
        Some(input) => Finding::Paired(Pairing {
            input,
            rise_db: 7.0,
            chance_db: 1.1,
            next: None,
        }),
        None => Finding::CouldntTell(Doubt::NotHeard {
            input: 0,
            rise_db: 0.4,
            chance_db: 1.1,
        }),
    }
}

/// What each test's Find was asked: the stand, the microphones.
type Asked = Mutex<Vec<(usize, Vec<String>)>>;

/// An app with three stations, their microphones `mics` (the first the
/// bench's), and the look's two stands found: Stand A on simulated
/// controller 1, Stand B on 2.
fn three(mics: [&str; 3], finder: Finder) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.add_station();
    app.add_station();
    app.bench.recording.device = Some(mics[0].into());
    for (s, mic) in app.stations.iter_mut().zip(mics).skip(1) {
        s.mic = Some(mic.into());
    }
    app.stands_found(two_found());
    app.stands.find = Finds::with(finder);
    app
}

/// Wait for Find to end, as the window would draw on.
fn finish(app: &mut TimegrapherApp) {
    let ctx = egui::Context::default();
    let until = Instant::now() + Duration::from_secs(20);
    while app.stands.find.running() {
        assert!(Instant::now() < until, "Find never ended");
        app.poll_find(&ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

static PAIRS_ASKED: Asked = Mutex::new(Vec::new());

/// Stand A is heard on Station 3's microphone, Stand B on Station 1's:
/// each goes to that station, Stand B off Station 2 where it was kept,
/// and the page says so. The stands are asked one after the other, each
/// with every station's microphone in order.
#[test]
fn each_stand_goes_to_the_station_that_hears_it() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        PAIRS_ASKED
            .lock()
            .unwrap()
            .push((controller(id), mics.to_vec()));
        Ok(heard_on(id, mics))
    }
    let mut app = three([&on(2), "mic-x", &on(1)], finder);
    app.stations[1].stand = Some(sim_stand(2));
    assert_eq!(app.find_refused(), None);
    app.find_microphones();
    finish(&mut app);
    let mics = vec![on(2), "mic-x".into(), on(1)];
    assert_eq!(*PAIRS_ASKED.lock().unwrap(), [(1, mics.clone()), (2, mics)]);
    assert_eq!(app.stations[2].stand, Some(sim_stand(1)));
    assert_eq!(app.stations[0].stand, Some(sim_stand(2)));
    assert_eq!(app.stations[1].stand, None, "one stand, one station");
    assert_eq!(
        app.find_said(),
        [
            "Stand A: paired with Station 3.",
            "Stand B: paired with Station 1."
        ]
    );
    // Kept with the settings, as a stand picked from the menu is.
    let kept = app.stations_kept();
    assert_eq!(kept[2].stand, Some(sim_stand(1)));
}

static LISTENING_ASKED: Asked = Mutex::new(Vec::new());

/// Station 1 listens and keeps Stand A: Find never opens its microphone
/// and never moves its stand, and says so. While Find runs, nothing else
/// moves a stand, looks, or starts to listen.
#[test]
fn a_station_listening_is_left_out_and_its_stand_never_moves() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        LISTENING_ASKED
            .lock()
            .unwrap()
            .push((controller(id), mics.to_vec()));
        std::thread::sleep(Duration::from_millis(300));
        Ok(heard_on(id, mics))
    }
    let mut app = three(["mic-a", &on(2), "mic-c"], finder);
    app.stations[0].stand = Some(sim_stand(1));
    app.stations[2].stand = Some(sim_stand(2));
    let base = std::env::temp_dir().join(format!("otg-app-stand-find-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    assert_eq!(app.find_stations(), [1, 2]);
    app.find_microphones();
    assert!(app.stands.find.running());
    assert_eq!(app.find_said(), ["Listening for Stand B…"]);
    assert_eq!(app.find_refused(), Some("Finding now"));
    let waits = Some("Wait for Find Each Stand's Microphone to finish");
    assert_eq!(app.look_refused(), waits);
    assert_eq!(app.wiggle_refused(2), waits);
    assert_eq!(app.listen_refused().as_deref(), waits);
    finish(&mut app);
    assert_eq!(
        *LISTENING_ASKED.lock().unwrap(),
        [(2, vec![on(2), "mic-c".into()])],
        "only Stand B moved, and only the free microphones listened"
    );
    assert_eq!(app.stations[0].stand, Some(sim_stand(1)));
    assert_eq!(app.stations[1].stand, Some(sim_stand(2)));
    assert_eq!(app.stations[2].stand, None);
    assert_eq!(
        app.find_said(),
        [
            "Stand B: paired with Station 2.",
            "Stand A wasn't moved: Station 1 is listening."
        ]
    );
    assert_eq!(app.listen_refused(), None);
    let _ = std::fs::remove_dir_all(base);
}

/// "Couldn't tell" pairs nothing and leaves a stand where it was kept; a
/// stand that didn't wiggle or a microphone that didn't listen says which.
#[test]
fn couldnt_tell_or_a_fault_pairs_nothing() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        match controller(id) {
            1 => Ok(heard_on(id, mics)),
            _ => Err(FindFault::Wiggle(WiggleFault {
                words: "the stand's controller isn't connected",
                detail: "Simulated controller 2 isn't connected".into(),
            })),
        }
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], finder);
    app.stations[1].stand = Some(sim_stand(1));
    app.find_microphones();
    finish(&mut app);
    assert_eq!(app.stations[1].stand, Some(sim_stand(1)), "kept as it was");
    assert_eq!(app.stations[0].stand, None);
    assert_eq!(app.stations[2].stand, None);
    assert_eq!(
        app.find_said(),
        [
            "Couldn't tell which microphone hears Stand A. Use Wiggle.",
            "Couldn't wiggle Stand B: the stand's controller isn't connected."
        ]
    );

    fn deaf(_: &StandId, _: &[String]) -> Result<Finding, FindFault> {
        Err(FindFault::Listen {
            input: 1,
            detail: "no input".into(),
        })
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], deaf);
    app.find_microphones();
    finish(&mut app);
    assert_eq!(
        app.find_said()[0],
        "Couldn't listen for Stand A on Station 2's microphone."
    );
    assert!(app.stations.iter().all(|s| s.stand.is_none()));
}

/// A stand whose wiggle failed is heard on no microphone: the next stand,
/// heard on the first station's, still gets it (Vernon 305 on #3181).
#[test]
fn a_stand_that_couldnt_wiggle_takes_no_microphone_from_the_next() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        match controller(id) {
            1 => Err(FindFault::Wiggle(WiggleFault {
                words: "the stand's controller isn't connected",
                detail: "Simulated controller 1 isn't connected".into(),
            })),
            _ => Ok(heard_on(id, mics)),
        }
    }
    let mut app = three([&on(2), "mic-b", "mic-c"], finder);
    app.find_microphones();
    finish(&mut app);
    assert_eq!(app.stations[0].stand, Some(sim_stand(2)));
    assert_eq!(app.stations[1].stand, None);
    assert_eq!(app.stations[2].stand, None);
    assert_eq!(
        app.find_said(),
        [
            "Couldn't wiggle Stand A: the stand's controller isn't connected.",
            "Stand B: paired with Station 1."
        ]
    );
}

/// Both stands heard loudest on Station 2's microphone: one of them is
/// wrong, so neither is paired.
#[test]
fn two_stands_heard_on_one_microphone_pair_with_neither() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        let _ = id;
        Ok(heard_on(&sim_stand(1), mics))
    }
    let mut app = three(["mic-a", &on(1), "mic-c"], finder);
    app.find_microphones();
    finish(&mut app);
    assert!(app.stations.iter().all(|s| s.stand.is_none()));
    assert_eq!(
        app.find_said(),
        [
            "Couldn't tell which microphone hears Stand A. Use Wiggle.",
            "Couldn't tell which microphone hears Stand B. Use Wiggle."
        ]
    );
}

/// Find waits for a free microphone and a stand it may move, and for a
/// look, a wiggle or Set Up to end.
#[test]
fn find_needs_a_free_microphone_and_a_stand_to_move() {
    fn never(_: &StandId, _: &[String]) -> Result<Finding, FindFault> {
        panic!("Find ran")
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], never);
    app.bench.recording.device = None;
    app.stations[1].mic = None;
    app.stations[2].mic = None;
    // No station has a microphone picked (a fresh install on the system
    // default): nothing is listening, so say what to do (Hugh 184).
    assert_eq!(
        app.find_refused(),
        Some("Pick a station's Microphone first")
    );
    app.find_microphones();
    assert!(!app.stands.find.running());
    // The one station with a microphone is listening.
    let base = std::env::temp_dir().join(format!("otg-app-find-free-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.device = Some("mic-a".into());
    assert_eq!(
        app.find_refused(),
        Some("No free microphone: every station with one is listening")
    );
    app.find_microphones();
    assert!(!app.stands.find.running());
    let _ = std::fs::remove_dir_all(base);
    app.stations[1].mic = Some("mic-b".into());
    assert_eq!(app.find_refused(), None);
    let (_tx, rx) = std::sync::mpsc::channel();
    app.stands.finding = Some(rx);
    assert_eq!(app.find_refused(), Some("Looking for stands now"));
    app.stands.finding = None;
    app.stands_found(Found::default());
    assert_eq!(
        app.find_refused(),
        Some("No stand to move: each stand found is on a station that is listening")
    );
}

/// The button shows once a look has found a stand, and a press starts
/// Find; before a look the page is as it was.
#[test]
fn the_button_shows_once_a_look_found_a_stand() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        Ok(heard_on(id, mics))
    }
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.settings_tab = Some(crate::settings_window::Tab::Stations);
    let out = ctx.run(screen(), |ctx| app.settings_window(ctx));
    assert!(!painted_text(&out).contains("Find Each Stand's Microphone"));
    // One station, so the page fits the test's screen.
    let mut app = three([&on(1), "mic-b", "mic-c"], finder);
    app.remove_station(2);
    app.remove_station(1);
    app.settings_tab = Some(crate::settings_window::Tab::Stations);
    click_last(&mut app, &ctx, "Find Each Stand's Microphone");
    finish(&mut app);
    assert_eq!(app.stations[0].stand, Some(sim_stand(1)));
    let out = ctx.run(screen(), |ctx| app.settings_window(ctx));
    assert!(
        painted_text(&out).contains("Stand A: paired with Station 1."),
        "{}",
        painted_text(&out)
    );
}

/// The hover says Find gives a stand only to a microphone that clearly
/// hears it loudest (Hugh 184).
#[test]
fn the_hover_says_what_find_does() {
    assert_eq!(
        FIND_HINT,
        "Turn each stand a few degrees and back, one at a time, and give it to the station \
         whose microphone clearly hears it loudest. A station listening is left out."
    );
}

/// Find's thread ends before a stand has answered: the line says so and
/// nothing is paired.
#[test]
fn find_stopped_before_a_stand_moved_says_so() {
    fn broken(_: &StandId, _: &[String]) -> Result<Finding, FindFault> {
        panic!("the thread ended")
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], broken);
    app.find_microphones();
    finish(&mut app);
    assert_eq!(
        app.find_said(),
        [
            "Find stopped before Stand A moved.",
            "Find stopped before Stand B moved."
        ]
    );
    assert!(app.stations.iter().all(|s| s.stand.is_none()));
}

/// Find's lines go when they may no longer be true: when a Stand is
/// picked by hand, and when a look starts and may name the stands afresh
/// (Hugh 184).
#[test]
fn finds_lines_clear_on_a_pick_or_a_look() {
    fn finder(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        Ok(heard_on(id, mics))
    }
    let ctx = themed();
    let mut app = three([&on(1), "mic-b", "mic-c"], finder);
    app.remove_station(2);
    app.remove_station(1);
    app.settings_tab = Some(crate::settings_window::Tab::Stations);
    app.find_microphones();
    finish(&mut app);
    assert_eq!(app.find_said()[0], "Stand A: paired with Station 1.");
    // A pick by hand: Stand A's menu, then No Stand.
    click_last(&mut app, &ctx, "Stand A");
    let out = click_last(&mut app, &ctx, "No Stand");
    assert_eq!(app.stations[0].stand, None);
    assert!(app.find_said().is_empty(), "{:?}", app.find_said());
    assert!(!painted_text(&out).contains("paired with"));
    // A look.
    app.find_microphones();
    finish(&mut app);
    assert!(!app.find_said().is_empty());
    app.look_for_stands();
    assert!(app.find_said().is_empty(), "{:?}", app.find_said());
}

/// While Find listens the stations stay as it found them: Remove Station
/// is refused (Walter 218). A station that still changed under it (its
/// microphone picked elsewhere, or the list shortened) is never paired,
/// and the app doesn't fall over.
#[test]
fn stations_that_change_while_find_listens_pair_nothing() {
    fn slow(id: &StandId, mics: &[String]) -> Result<Finding, FindFault> {
        std::thread::sleep(Duration::from_millis(300));
        Ok(heard_on(id, mics))
    }
    let mut app = three(["mic-a", &on(1), &on(2)], slow);
    app.find_microphones();
    app.remove_station(2);
    assert_eq!(app.stations.len(), 3, "removed while Find listened");
    // Changed anyway, by a path the page doesn't guard.
    app.stations[1].mic = Some("mic-other".into());
    app.stations.remove(2);
    app.station_removed(2);
    finish(&mut app);
    assert!(app.stations.iter().all(|s| s.stand.is_none()));
    assert_eq!(
        app.find_said(),
        [
            "Couldn't pair Stand A: Station 2 changed while Find listened.",
            "Couldn't pair Stand B: Station 3 changed while Find listened."
        ]
    );
    app.remove_station(1);
    assert_eq!(app.stations.len(), 1, "removes again once Find ends");
}
