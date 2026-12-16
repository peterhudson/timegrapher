//! The Current Position card turning a paired stand (#3236), with a stand
//! of the test's own in core's place.

use super::*;
use crate::app::stand_turn::tests::{open_fakes, open_fakes_failing_at, open_fakes_holding, Log};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use timegrapher_core::session::Position as CorePosition;
use timegrapher_core::stand::turn::Unready;

/// A bench whose station has a stand paired.
fn paired() -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let stand: StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
    app
}

/// Follow the card's stand, as frames would, until it is let go.
fn follow_until_let_go(app: &mut TimegrapherApp) {
    let began = Instant::now();
    while app.bench.test.card_turn.is_some() {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the stand never answered"
        );
        app.follow_card_turn();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A position picked on the card turns the paired stand there, and the
/// card takes it only once the stand has got there; then the stand is
/// let go.
#[test]
fn a_position_picked_turns_the_paired_stand_there() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = paired();
    let before = app.bench.take.position;
    assert_ne!(before, Position::CrownDown);
    app.pick_position(Position::CrownDown);
    // Still turning: the card stays where the watch is.
    for _ in 0..20 {
        app.follow_card_turn();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.bench.take.position, before, "not there yet");
    assert!(app.bench.test.card_turn.is_some());
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app);
    assert_eq!(app.bench.take.position, Position::CrownDown);
    assert_eq!(*log.lock().unwrap(), ["turn 9H"]);
}

/// Two picked one after the other: the stand turns to each in order, and
/// the card ends at the last.
#[test]
fn positions_picked_in_turn_are_turned_to_in_order() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = paired();
    app.pick_position(Position::CrownUp);
    app.pick_position(Position::DialDown);
    follow_until_let_go(&mut app);
    assert_eq!(app.bench.take.position, Position::DialDown);
    assert_eq!(*log.lock().unwrap(), ["turn 3H", "turn CB"]);
}

/// A turn the stand can't make says why, and the card stays where the
/// watch is.
#[test]
fn a_turn_the_stand_cant_make_leaves_the_card_where_it_was() {
    let log = Log::default();
    open_fakes_failing_at(&log, CorePosition::H9);
    let mut app = paired();
    let before = app.bench.take.position;
    app.pick_position(Position::CrownDown);
    follow_until_let_go(&mut app);
    assert_eq!(app.bench.take.position, before);
    let (said, error) = app.message.clone().unwrap();
    assert!(error);
    assert!(said.contains("couldn't turn the watch"), "{said}");
}

/// With no stand paired the card takes the position at once, as before:
/// nothing is opened.
#[test]
fn with_no_stand_the_card_takes_the_position_at_once() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_position(Position::CrownDown);
    assert_eq!(app.bench.take.position, Position::CrownDown);
    assert!(app.bench.test.card_turn.is_none());
    assert!(log.lock().unwrap().is_empty());
}

/// A stand not set up turns nothing: the card takes the position at
/// once, the watch turned by hand.
#[test]
fn a_stand_not_set_up_leaves_the_turn_to_the_hand() {
    let log = Log::default();
    open_fakes(&log);
    stand_turn::tests::UNREADY.with(|u| u.set(Some(Unready::NotSetUp)));
    let mut app = paired();
    app.pick_position(Position::CrownDown);
    stand_turn::tests::UNREADY.with(|u| u.set(None));
    assert_eq!(app.bench.take.position, Position::CrownDown);
    assert!(app.bench.test.card_turn.is_none());
    assert!(log.lock().unwrap().is_empty());
}

/// A test begun on the bench stops the card's turn under way at the
/// next frame, and the card turns nothing more while it runs.
#[test]
fn a_test_begun_stops_the_cards_turn() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = paired();
    let before = app.bench.take.position;
    app.pick_position(Position::CrownDown);
    assert!(app.bench.test.card_turn.is_some());
    // The fake waits on the release to stop; set it before the stand is
    // let go, which waits for its thread.
    release.store(true, Ordering::Relaxed);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    app.follow_card_turn();
    assert!(app.bench.test.card_turn.is_none());
    assert_eq!(app.bench.take.position, before, "stopped, not taken");
    app.pick_position(Position::CrownUp);
    assert!(app.bench.test.card_turn.is_none(), "the test's stand");
}
