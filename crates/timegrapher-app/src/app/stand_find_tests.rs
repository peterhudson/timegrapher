//! Find, from the pairing screen (#3220): each stand moves in turn while
//! the free microphones listen; a station listening is left out, its
//! stand never moved; "Couldn't tell", a fault, or two stands heard on
//! one microphone pair nothing; nothing else moves or listens while it
//! runs; and nothing is paired until Pair.
//!
//! Core's Find is the tests' own here: it answers from which simulated
//! microphone each stand is "on" (core's own tests check the hearing),
//! and notes what it was asked, so the tests see which stands moved and
//! which microphones listened.

use super::*;
use crate::app::input_meter::InputMeter;
use crate::app::stand_pairing::State;
use crate::app::stand_row::tests::{sim_stand, two_found};
use crate::app::tests::queued_capture;
use std::sync::Mutex;
use timegrapher_core::stand::find::{Doubt, Finding, Pairing};
use timegrapher_core::stand::pairing::WiggleFault;

/// The simulated controller a stand is on: "simulated controller 2, …".
pub(in crate::app) fn controller(id: &StandId) -> usize {
    let d = id.detail();
    let n = d.trim_start_matches("simulated controller ");
    n[..n.find(',').unwrap()].parse().unwrap()
}

/// Stand `n`'s own microphone: "on-n".
pub(in crate::app) fn on(n: usize) -> String {
    format!("on-{n}")
}

/// Pairs each stand with the microphone named for it ([`on`]); else
/// "Couldn't tell".
pub(in crate::app) fn heard_on(id: &StandId, mics: &[String]) -> Finding {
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
/// bench's), and the pairing screen open on the look's two stands: Stand
/// A on simulated controller 1, Stand B on 2.
pub(in crate::app) fn three(mics: [&str; 3], finder: Finder) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.add_station();
    app.add_station();
    app.bench.recording.device = Some(mics[0].into());
    for (s, mic) in app.stations.iter_mut().zip(mics).skip(1) {
        s.mic = Some(mic.into());
    }
    app.stands.find = Finds::with(finder);
    app.stands.pairing.open = true;
    app.stands_found(two_found());
    app
}

/// Wait for Find to end, as the window would draw on.
pub(in crate::app) fn finish(app: &mut TimegrapherApp) {
    let ctx = egui::Context::default();
    let until = Instant::now() + Duration::from_secs(20);
    while app.stands.find.running() {
        assert!(Instant::now() < until, "Find never ended");
        app.poll_find(&ctx);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Each tile's state.
fn states(app: &TimegrapherApp) -> Vec<State> {
    app.stands
        .pairing
        .tiles
        .iter()
        .map(|t| t.state.clone())
        .collect()
}

static PAIRS_ASKED: Asked = Mutex::new(Vec::new());

/// Stand A is heard on Station 3's microphone, Stand B on Station 1's:
/// each tile says so, nothing is paired until Pair, then each goes to
/// that station. The stands are asked one after the other, each with
/// every free station's microphone in order.
#[test]
fn each_stand_goes_to_the_station_that_hears_it_on_pair() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        PAIRS_ASKED
            .lock()
            .unwrap()
            .push((controller(id), mics.to_vec()));
        Ok(heard_on(id, mics).into())
    }
    let mut app = three([&on(2), "mic-x", &on(1)], finder);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    let mics = vec![on(2), "mic-x".into(), on(1)];
    assert_eq!(*PAIRS_ASKED.lock().unwrap(), [(1, mics.clone()), (2, mics)]);
    assert_eq!(
        states(&app),
        [
            State::Heard(Heard::On(Mic::Station(2))),
            State::Heard(Heard::On(Mic::Station(0)))
        ]
    );
    assert!(
        app.stations.iter().all(|s| s.stand.is_none()),
        "not before Pair"
    );
    // Stand B picked on Station 2 meanwhile, from its Stand menu.
    app.stations[1].stand = Some(sim_stand(2));
    app.pair_heard(false);
    assert_eq!(app.stations[2].stand, Some(sim_stand(1)));
    assert_eq!(app.stations[0].stand, Some(sim_stand(2)));
    assert_eq!(app.stations[1].stand, None, "one stand, one station");
    assert!(!app.stands.pairing.open);
    // Kept with the settings, as a stand picked from the menu is.
    let kept = app.stations_kept();
    assert_eq!(kept[2].stand, Some(sim_stand(1)));
}

static LISTENING_ASKED: Asked = Mutex::new(Vec::new());

/// Station 1 listens: Find never opens its microphone. While Find runs,
/// nothing else looks, sets a stand up, or starts to listen.
#[test]
fn a_station_listening_is_left_out_and_nothing_else_runs() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        LISTENING_ASKED
            .lock()
            .unwrap()
            .push((controller(id), mics.to_vec()));
        std::thread::sleep(Duration::from_millis(300));
        Ok(heard_on(id, mics).into())
    }
    let mut app = three(["mic-a", &on(2), "mic-c"], finder);
    let base = std::env::temp_dir().join(format!("otg-app-stand-find-{}", std::process::id()));
    let _tx = queued_capture(&mut app, &base);
    app.stations[2].stand = Some(sim_stand(1));
    app.find_pairs(&[1]);
    assert!(app.stands.find.running());
    let waits = Some("Wait for Find to finish");
    assert_eq!(app.look_refused().as_deref(), waits);
    assert_eq!(app.stand_move_refused(2).as_deref(), waits);
    assert_eq!(app.listen_refused().as_deref(), waits);
    finish(&mut app);
    assert_eq!(
        *LISTENING_ASKED.lock().unwrap(),
        [(2, vec![on(2)])],
        "only Stand B moved, and only the free microphone listened: not the \
         listening station's, nor one whose station has another stand"
    );
    assert_eq!(states(&app)[1], State::Heard(Heard::On(Mic::Station(1))));
    assert_eq!(app.listen_refused(), None);
    let _ = std::fs::remove_dir_all(base);
}

/// "Couldn't tell" and a fault pair nothing: the tile says why, and Pair
/// leaves the stations as they were.
#[test]
fn couldnt_tell_or_a_fault_pairs_nothing() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        match controller(id) {
            1 => Ok(heard_on(id, mics).into()),
            _ => Err(FindFault::Wiggle(WiggleFault {
                words: "the stand's controller isn't connected",
                detail: "Simulated controller 2 isn't connected".into(),
            })),
        }
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], finder);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    assert_eq!(
        states(&app),
        [
            State::Heard(Heard::CouldntTell),
            State::Heard(Heard::Fault(
                "Couldn't wiggle: the stand's controller isn't connected.".into()
            ))
        ]
    );
    assert_eq!(app.stands.pairing.tiles.len(), 2);
    app.pair_heard(false);
    assert!(app.stations.iter().all(|s| s.stand.is_none()));

    fn deaf(_: &StandId, _: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        Err(FindFault::Listen {
            input: 1,
            detail: "no input".into(),
        })
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], deaf);
    app.find_pairs(&[0]);
    finish(&mut app);
    assert_eq!(
        states(&app)[0],
        State::Heard(Heard::Fault(
            "Couldn't listen on Station 2's microphone.".into()
        ))
    );
}

/// A microphone Find left out (the computer's own analog input with
/// nothing plugged in, #3307) is only logged: the stand heard on another
/// microphone still gets it, and a station's microphone left out that
/// keeps no stand being checked costs nothing either.
#[test]
fn a_microphone_left_out_doesnt_stop_the_rest() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        let mut a: Answer = heard_on(id, mics).into();
        a.dropped = vec![(0, "it sent no sound in 5 s".into())];
        Ok(a)
    }
    let mut app = three(["mic-a", &on(1), &on(2)], finder);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    assert_eq!(
        states(&app),
        [
            State::Heard(Heard::On(Mic::Station(1))),
            State::Heard(Heard::On(Mic::Station(2)))
        ]
    );
}

/// A stand whose wiggle failed is heard on no microphone: the next stand,
/// heard on the first station's, still gets it (Vernon 305 on #3181).
#[test]
fn a_stand_that_couldnt_wiggle_takes_no_microphone_from_the_next() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        match controller(id) {
            1 => Err(FindFault::Wiggle(WiggleFault {
                words: "the stand's controller isn't connected",
                detail: "Simulated controller 1 isn't connected".into(),
            })),
            _ => Ok(heard_on(id, mics).into()),
        }
    }
    let mut app = three([&on(2), "mic-b", "mic-c"], finder);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    app.pair_heard(false);
    assert_eq!(app.stations[0].stand, Some(sim_stand(2)));
    assert_eq!(app.stations[1].stand, None);
    assert_eq!(app.stations[2].stand, None);
}

/// Both stands heard loudest on Station 2's microphone: one of them is
/// wrong, so neither is paired.
#[test]
fn two_stands_heard_on_one_microphone_pair_with_neither() {
    fn finder(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        let _ = id;
        Ok(heard_on(&sim_stand(1), mics).into())
    }
    let mut app = three(["mic-a", &on(1), "mic-c"], finder);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    assert_eq!(
        states(&app),
        [
            State::Heard(Heard::CouldntTell),
            State::Heard(Heard::CouldntTell)
        ]
    );
}

/// With no free microphone, Find moves nothing: the tiles stay as they
/// were, Find Pairs is greyed, and one line under it says why.
#[test]
fn find_needs_a_free_microphone() {
    fn never(_: &StandId, _: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        panic!("Find ran")
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], never);
    app.bench.recording.device = None;
    app.stations[1].mic = None;
    app.stations[2].mic = None;
    app.find_pairs(&[0]);
    assert!(!app.stands.find.running());
    assert_eq!(states(&app), [State::Ready, State::Ready]);
    let ctx = crate::app::tests::themed();
    let mut text = String::new();
    for _ in 0..2 {
        let out = ctx.run(crate::app::tests::screen(), |ctx| app.pairing_screen(ctx));
        text = crate::app::tests::painted_text(&out);
    }
    assert!(
        text.contains("No free microphone to listen on. Plug one in, or stop a watch's take."),
        "{text}"
    );
    assert_eq!(text.matches("No free microphone").count(), 1, "{text}");
}

/// Find's thread ends before a stand has answered: its tile says so and
/// nothing is paired.
#[test]
fn find_stopped_before_a_stand_moved_says_so() {
    fn broken(_: &StandId, _: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        panic!("the thread ended")
    }
    let mut app = three(["mic-a", "mic-b", "mic-c"], broken);
    app.find_pairs(&[0, 1]);
    finish(&mut app);
    let stopped = State::Heard(Heard::Fault("Find stopped before this stand moved.".into()));
    assert_eq!(states(&app), [stopped.clone(), stopped]);
}

/// While Find listens the stations stay as it found them: Remove Station
/// is refused (Walter 218). A station that still changed under it (its
/// microphone picked elsewhere, or the list shortened) is never paired,
/// and the app doesn't fall over.
#[test]
fn stations_that_change_while_find_listens_pair_nothing() {
    fn slow(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        std::thread::sleep(Duration::from_millis(300));
        Ok(heard_on(id, mics).into())
    }
    let mut app = three(["mic-a", &on(1), &on(2)], slow);
    app.find_pairs(&[0, 1]);
    app.remove_station(2);
    assert_eq!(app.stations.len(), 3, "removed while Find listened");
    // Changed anyway, by a path the page doesn't guard.
    app.stations[1].mic = Some("mic-other".into());
    app.stations.remove(2);
    app.station_removed(2);
    finish(&mut app);
    assert_eq!(
        states(&app),
        [
            State::Heard(Heard::Fault(
                "Station 2 changed while Find listened.".into()
            )),
            State::Heard(Heard::Fault(
                "Station 3 changed while Find listened.".into()
            ))
        ]
    );
    app.pair_heard(false);
    assert!(app.stations.iter().all(|s| s.stand.is_none()));
    app.remove_station(1);
    assert_eq!(app.stations.len(), 1, "removes again once Find ends");
}

/// Remove Station while Find listens touches nothing: no question, no
/// tab closed, a take listening keeps on (Vernon 350 on #3266). Once Find
/// ends it removes the station and its tab.
#[test]
fn remove_station_while_find_listens_closes_nothing() {
    fn slow(id: &StandId, mics: &[String], _: &Peaks) -> Result<Answer, FindFault> {
        std::thread::sleep(Duration::from_millis(300));
        Ok(heard_on(id, mics).into())
    }
    let mut app = three(["mic-a", &on(1), &on(2)], slow);
    app.station_tabs_settled();
    app.find_pairs(&[0, 1]);
    assert_eq!(
        app.remove_refused().as_deref(),
        Some("Wait for Find to finish")
    );
    app.remove_station_asked(2);
    assert_eq!(app.confirm, None, "nothing asked");
    assert_eq!((app.stations.len(), app.bench_count()), (3, 3));
    finish(&mut app);
    app.pair_heard(false);
    assert_eq!(app.remove_refused(), None);
    app.remove_station_asked(2);
    assert_eq!((app.stations.len(), app.bench_count()), (2, 2));
    app.remove_station_asked(1);
    assert_eq!(
        app.remove_refused().as_deref(),
        Some("The only station stays")
    );
    app.remove_station_asked(0);
    assert_eq!((app.stations.len(), app.bench_count()), (1, 1));
}

/// Find's microphones pass their sound on as it comes, and each block's
/// level is kept on the microphone's own meter, as the station cards'
/// meter keeps it: a lower peak just after a higher one doesn't replace
/// it (Walter 238).
#[test]
fn a_metered_microphone_passes_its_sound_on_and_keeps_its_peak() {
    let base = std::env::temp_dir().join(format!("otg-app-find-meter-{}", std::process::id()));
    let (c, tx) = crate::app::tests::quiet_input(&base);
    let peaks = Peaks::new(Mutex::new(vec![
        InputMeter::default(),
        InputMeter::default(),
    ]));
    let c = metered(c, peaks.clone(), 1);
    let block = |s: Vec<f32>| {
        capture::Event::Audio(capture::Block {
            samples: s,
            at: std::time::SystemTime::now(),
        })
    };
    tx.send(block(vec![0.0, -0.5, 0.25])).unwrap();
    tx.send(block(vec![0.1, -0.05])).unwrap();
    for want in [vec![0.0, -0.5, 0.25], vec![0.1, -0.05]] {
        match c.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            capture::Event::Audio(b) => assert_eq!(b.samples, want),
            e => panic!("{e:?}"),
        }
    }
    let p = peaks.lock().unwrap();
    assert_eq!(p[0].level.samples, 0, "the other meter heard nothing");
    assert!(
        (p[1].level.peak_dbfs + 6.0206).abs() < 1e-3,
        "held: {:?}",
        p[1].level
    );
    let _ = std::fs::remove_dir_all(base);
}

/// On the real path, each microphone feeds its own meter: two
/// microphones, the first at 0.5 and the second at 0.1, read −6.02 and
/// −20 dBFS on meters 0 and 1. The stand has no controller, so core's
/// wiggle fails after the quiet, about 5 s (Vernon 342).
#[test]
fn each_microphone_feeds_its_own_meter_on_the_real_path() {
    let base = std::env::temp_dir().join(format!("otg-app-find-own-meter-{}", std::process::id()));
    let (a, tx_a) = crate::app::tests::quiet_input(&base.join("a"));
    let (b, tx_b) = crate::app::tests::quiet_input(&base.join("b"));
    let block = |x: f32| {
        capture::Event::Audio(capture::Block {
            samples: vec![0.0, x, 0.0],
            at: std::time::SystemTime::now(),
        })
    };
    tx_a.send(block(0.5)).unwrap();
    tx_b.send(block(0.1)).unwrap();
    let opened = Mutex::new(vec![("mic-a".to_string(), a), ("mic-b".to_string(), b)]);
    let mics = ["mic-a".to_string(), "mic-b".to_string()];
    let peaks = Peaks::new(Mutex::new(vec![
        InputMeter::default(),
        InputMeter::default(),
    ]));
    let got = find_stand_with(&sim_stand(99), &mics, &peaks, &Default::default(), |m| {
        let mut o = opened.lock().unwrap();
        let k = o.iter().position(|(id, _)| id == m).unwrap();
        Ok(o.remove(k).1)
    });
    assert!(matches!(got, Err(FindFault::Wiggle(_))), "{got:?}");
    let p = peaks.lock().unwrap();
    assert!(
        (p[0].level.peak_dbfs + 6.0206).abs() < 1e-3,
        "{:?}",
        p[0].level
    );
    assert!(
        (p[1].level.peak_dbfs + 20.0).abs() < 1e-3,
        "{:?}",
        p[1].level
    );
    drop((tx_a, tx_b));
    let _ = std::fs::remove_dir_all(base);
}
