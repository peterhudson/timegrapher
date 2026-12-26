//! The Current Position card turning a paired stand (#3236), with a stand
//! of the test's own in core's place.

use super::*;
use crate::app::stand_turn::tests::{
    open_fakes, open_fakes_failing_at, open_fakes_failing_once, open_fakes_holding,
    open_fakes_unconfirmed, Log,
};
use crate::app::tests::{queued_capture, synthetic};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use timegrapher_core::recorder::Recorder;
use timegrapher_core::session::Position as CorePosition;
use timegrapher_core::stand::pairing::{self, StandId};

/// `app` with a stand paired to its station.
pub(in crate::app) fn paired(mut app: TimegrapherApp) -> TimegrapherApp {
    let stand: StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
    // Its controller plugged in, as the ports list it.
    app.stands.lister = |ids| ids.iter().map(found).collect();
    app
}

/// Stand `id` as the ports list it, set up.
pub(in crate::app) fn found(id: &StandId) -> pairing::FoundStand {
    pairing::FoundStand {
        id: id.clone(),
        name: "Stand A".into(),
        detail: String::new(),
        set_up: true,
    }
}

pub(in crate::app) fn idle() -> TimegrapherApp {
    paired(TimegrapherApp::with_devices(Vec::new(), None))
}

/// A bench listening, 20 s heard, its stand paired; the input held open
/// and its folder gone at the end of a test.
fn listening(base: &str) -> (TimegrapherApp, impl Drop) {
    let dir = std::env::temp_dir().join(format!("otg-card-turn-{base}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = paired(synthetic(20.0, 0.0));
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &dir);
    (app, Gone(tx, dir))
}

struct Gone<T>(T, std::path::PathBuf);

impl<T> Drop for Gone<T> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn heard(app: &TimegrapherApp) -> f64 {
    app.bench.recording.live.as_ref().unwrap().duration_s()
}

/// The engine leaves out every settling there is now (#3740).
pub(in crate::app) fn settles_left_out(app: &TimegrapherApp) {
    let live = app.bench.recording.live.as_ref().unwrap();
    assert_eq!(live.masked(), app.engine_masked());
}

/// Follow the card's stand at `now`, as frames would, until it is let go.
pub(in crate::app) fn follow_until_let_go(app: &mut TimegrapherApp, now: Option<f64>) {
    let began = Instant::now();
    while app.bench.test.card_turn.is_some() {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the stand never answered"
        );
        app.follow_card_turn_at(now);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A pick while listening: the card takes the position at the pick, so
/// the old stretch ends where the turn begins; the stand turns there.
/// The turn is masked, hatched on the strip as it goes, and the watch
/// settles from the arrival, not the pick (#3265), so nothing heard while
/// it turns counts for either position (Norm 230 on #3237). The status
/// bar says the stand is turning until it is there.
#[test]
fn a_pick_ends_the_stretch_at_the_click_and_settles_from_arrival() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let (mut app, _gone) = listening("pick");
    let click = heard(&app);
    app.pick_position(Position::CrownDown);
    assert_eq!(app.bench.take.position, Position::CrownDown, "at the click");
    let moves = app.bench.session.stretches();
    assert_eq!(moves.last().map(|s| s.0), Some(click), "{moves:?}");
    settles_left_out(&app);
    let turning = "The stand is turning the watch to Crown Down".to_string();
    for _ in 0..20 {
        app.follow_card_turn_at(Some(click + 5.0));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.bench.test.card_turn.is_some(), "still turning");
    assert!(app.repaint_every().is_some(), "drawn on as it turns");
    assert_eq!(app.message, Some((turning, false)), "said while it turns");
    let drawn = app.masked_drawn_at(Some(click + 5.0));
    assert_eq!(drawn, [(click, click + 5.0)], "hatched as it turns");
    assert!(app.bench.take.masked.is_empty(), "kept once there");
    let arrived = click + 12.0;
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, Some(arrived));
    assert_eq!(app.bench.take.masked, [(click, arrived)], "the turn masked");
    let settles = app.bench.session.settles();
    assert!(
        settles.iter().all(|s| s.0 < click || s.0 >= arrived),
        "no settling marked while it turns: {settles:?}"
    );
    let last = settles.last().copied().unwrap();
    assert_eq!(last.0, arrived, "settles from arrival");
    assert!(last.1 > arrived);
    settles_left_out(&app);
    assert_eq!(app.message, None, "gone once there");
    assert_eq!(*log.lock().unwrap(), ["turn 9H"]);
}

/// Two picked one after the other while listening: the turn to each is
/// masked, and the watch settles only from the last arrival (#3265).
#[test]
fn turns_in_turn_are_masked_and_settled_from_the_last() {
    let log = Log::default();
    open_fakes(&log);
    let (mut app, _gone) = listening("in-turn");
    let click = heard(&app);
    app.pick_position(Position::CrownUp);
    app.pick_position(Position::DialDown);
    let arrived = click + 9.0;
    follow_until_let_go(&mut app, Some(arrived));
    assert_eq!(app.bench.take.masked, [(click, arrived)]);
    let settles = app.bench.session.settles();
    assert!(
        settles.iter().all(|s| s.0 < click || s.0 >= arrived),
        "{settles:?}"
    );
    assert_eq!(settles.last().map(|s| s.0), Some(arrived));
}

/// A second pick heard later, while the stand still turns to the first:
/// the mask runs from the first pick, on across the first arrival, to
/// the last arrival, and the watch settles only from there (#3265, Norm
/// 240 and Vernon 354 on #3275).
#[test]
fn a_later_pick_keeps_the_turn_masked_from_the_first() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::CB, &release);
    let (mut app, _gone) = listening("later");
    let click = heard(&app);
    app.pick_position(Position::CrownUp);
    // Two seconds more heard before the second pick.
    let live = app.bench.recording.live.as_mut().unwrap();
    live.push(&vec![0.0; 2 * live.sample_rate() as usize]);
    let second = heard(&app);
    assert!((second - (click + 2.0)).abs() < 1e-6, "{second}");
    app.pick_position(Position::DialDown);
    // At the first position at click + 5, on to the second.
    let began = Instant::now();
    while app.bench.test.card_turn.as_ref().unwrap().asked.len() > 1 {
        assert!(began.elapsed() < Duration::from_secs(5), "never there");
        app.follow_card_turn_at(Some(click + 5.0));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.bench.take.masked, [(click, click + 5.0)]);
    let drawn = app.masked_drawn_at(Some(click + 7.0));
    assert_eq!(
        drawn,
        [(click, click + 7.0)],
        "one hatch, one label (#3296)"
    );
    let arrived = click + 9.0;
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, Some(arrived));
    assert_eq!(app.bench.take.masked, [(click, arrived)]);
    let settles = app.bench.session.settles();
    assert!(
        settles.iter().all(|s| s.0 < click || s.0 >= arrived),
        "{settles:?}"
    );
    assert_eq!(settles.last().map(|s| s.0), Some(arrived));
    assert_eq!(*log.lock().unwrap(), ["turn 3H", "turn CB"]);
}

/// Two picked one after the other: the stand turns to each in order, and
/// the card ends at the last.
#[test]
fn positions_picked_in_turn_are_turned_to_in_order() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    app.pick_position(Position::CrownUp);
    app.pick_position(Position::DialDown);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.bench.take.position, Position::DialDown);
    assert_eq!(*log.lock().unwrap(), ["turn 3H", "turn CB"]);
    assert_eq!(app.repaint_every(), None, "nothing left to draw for");
}

/// The starting position picked again while the stand turns away from
/// it is turned back to, not dropped (Norm 230 on #3237).
#[test]
fn the_start_picked_again_while_turning_is_turned_back_to() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H3, &release);
    let mut app = idle();
    let start = app.bench.take.position;
    assert_ne!(start, Position::CrownUp);
    app.pick_position(Position::CrownUp);
    app.pick_position(start);
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.bench.take.position, start);
    let back = format!("turn {}", start.core().code());
    assert_eq!(*log.lock().unwrap(), ["turn 3H".to_string(), back]);
}

/// A turn the stand can't make says why and stops listening, so nothing
/// heard after it is named for a position.
#[test]
fn a_turn_the_stand_cant_make_stops_listening() {
    let log = Log::default();
    open_fakes_failing_at(&log, CorePosition::H9);
    let (mut app, _gone) = listening("fails");
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.stand_motion(&id).set_lost(false);
    assert!(app.running());
    app.pick_position(Position::CrownDown);
    let click = heard(&app);
    let now = click + 3.0;
    follow_until_let_go(&mut app, Some(now));
    assert!(!app.running(), "listening stopped");
    assert_eq!(app.bench.take.masked, [(click, now)], "the turn masked");
    // The stopped take keeps no visit to the pick (#3515); the stand
    // stopped who knows where, so the card, and the next take, name no
    // position (#3448, #3449).
    assert_eq!(app.bench.take.position, Position::DialUp);
    assert_eq!(app.shown_position(), Position::DialUp);
    assert!(app.position_not_known(), "the card names none (#3449)");
    let (said, error) = app.message.clone().unwrap();
    assert!(error);
    // The status bar shows the first line, the hover both.
    assert_eq!(
        said,
        "The stand couldn't turn the watch\nThe stand's tilt servo is outside its limits."
    );
    app.take_setup();
    assert_eq!(app.bench.take.position, Position::DialUp, "the next take's");
}

/// #3742: a stand unplugged as it turns stops a kept take, and the save
/// that follows doesn't cover why: it is said under it. With no error to
/// read, the save is said alone, as ever.
#[test]
fn the_save_after_a_failed_turn_doesnt_cover_why_it_stopped() {
    let log = Log::default();
    open_fakes_failing_at(&log, CorePosition::H9);
    let (mut app, _gone) = listening("save-after-fault");
    let kept = std::env::temp_dir().join(format!("otg-after-fault-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&kept);
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.stand_motion(&id).set_lost(false);
    let mut r = Recorder::start(&kept.join("new"), app.info("test", 8000, 16)).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 8000],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    // A Quick Listen take saved once: Stop saves it again by itself.
    app.bench.recording.quick_listen = true;
    app.save_into(&kept.join("saved"));
    app.wait_for_save();
    let said = |a: &TimegrapherApp| a.message.clone().unwrap();
    assert!(said(&app).0.starts_with("Saved ") && !said(&app).1);
    assert!(app.kept_take() && app.running());

    app.pick_position(Position::CrownDown);
    let now = heard(&app) + 3.0;
    follow_until_let_go(&mut app, Some(now));
    assert!(!app.running(), "listening stopped");
    let why = said(&app);
    assert!(why.1 && why.0.starts_with("The stand couldn't turn the watch\n"));
    assert!(app.bench.keeping.saving.is_some(), "saving as it stopped");
    app.wait_for_save();
    let (all, error) = said(&app);
    assert!(error, "still red: {all}");
    let saved = all.strip_prefix(&format!("{}\n", why.0));
    assert!(saved.is_some_and(|s| s.starts_with("Saved ")), "{all}");
    // Saved again, it is said once, not a line more each time.
    app.save_into(&kept.join("saved"));
    app.wait_for_save();
    assert_eq!(said(&app), (all, true));
    // A save that failed is put right by the next: nothing of it stays.
    app.save_failed(Streamed::No, &kept, "No space left".into());
    assert!(said(&app).1);
    app.save_into(&kept.join("saved"));
    app.wait_for_save();
    let (all, error) = said(&app);
    assert!(!error && all.starts_with("Saved "), "{all}");
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&kept);
}

/// The turning line goes once the stand is there only if it is still the
/// one shown: a message since stays.
#[test]
fn a_message_since_the_turn_began_stays() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = idle();
    app.pick_position(Position::CrownDown);
    app.info_msg("something else".into());
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.message, Some(("something else".into(), false)));
}

/// With no stand paired the card takes the position at once, as before:
/// nothing is opened, nothing said.
#[test]
fn with_no_stand_the_card_takes_the_position_at_once() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.pick_position(Position::CrownDown);
    assert_eq!(app.bench.take.position, Position::CrownDown);
    assert!(app.bench.test.card_turn.is_none());
    assert!(log.lock().unwrap().is_empty());
    assert_eq!(app.message, None);
}

/// A stand not set up turns nothing: the card takes
/// the position at once, the watch turned by hand, and the status bar
/// says why, as information (Hugh 195 on #3237).
#[test]
fn a_stand_not_set_up_leaves_the_turn_to_the_hand() {
    let said = "The stand didn't turn the watch: set it up first, in Settings > Stations";
    let log = Log::default();
    open_fakes(&log);
    stand_turn::tests::UNREADY.with(|u| u.set(true));
    let mut app = idle();
    app.pick_position(Position::CrownDown);
    stand_turn::tests::UNREADY.with(|u| u.set(false));
    assert_eq!(app.bench.take.position, Position::CrownDown);
    assert!(app.bench.test.card_turn.is_none());
    assert!(log.lock().unwrap().is_empty());
    assert_eq!(app.message, Some((said.to_string(), false)));
}

/// A test begun on the bench stops the card's turn under way at the
/// next frame, and the card turns nothing more while it runs.
#[test]
fn a_test_begun_stops_the_cards_turn() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = idle();
    app.pick_position(Position::CrownDown);
    assert!(app.bench.test.card_turn.is_some());
    // The fake waits on the release to stop; set it before the stand is
    // let go, which waits for its thread.
    release.store(true, Ordering::Relaxed);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    app.follow_card_turn_at(None);
    assert!(app.bench.test.card_turn.is_none());
    app.pick_position(Position::CrownUp);
    assert!(app.bench.test.card_turn.is_none(), "the test's stand");
}

/// A test in one position opens no stand of its own, so its Start waits
/// for the card's turn to end, else it would measure the watch part way
/// (#3629). A test the stand turns itself doesn't wait.
#[test]
fn a_test_in_one_position_waits_for_the_cards_turn() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = idle();
    app.bench.test.reserve_positions = timegrapher_core::plan::RunDownPositions::Current;
    app.pick_position(Position::CrownDown);
    let waits = Some("Wait for Station 1's stand to stop turning the watch");
    for kind in [NewTake::Complication, NewTake::PowerReserve] {
        app.bench.test.test_ready = Some(kind);
        assert_eq!(app.start_test_why_not().as_deref(), waits, "{kind:?}");
        app.start_ready_test();
        assert!(app.ready_test().is_some() && app.bench.test.card_turn.is_some());
    }
    app.bench.test.test_ready = Some(NewTake::Poise);
    assert_eq!(app.start_test_why_not(), None, "it turns the stand itself");
    app.bench.test.test_ready = Some(NewTake::PowerReserve);
    app.bench.test.reserve_positions = timegrapher_core::plan::RunDownPositions::CycleSix;
    assert_eq!(app.start_test_why_not(), None, "a cycle does too");
    release.store(true, Ordering::Relaxed);
    app.bench.test.reserve_positions = timegrapher_core::plan::RunDownPositions::Current;
    let began = Instant::now();
    while app.bench.test.card_turn.is_some() {
        assert!(began.elapsed() < Duration::from_secs(5), "never arrived");
        app.follow_card_turn();
    }
    for kind in [NewTake::Complication, NewTake::PowerReserve] {
        app.bench.test.test_ready = Some(kind);
        assert_eq!(app.start_test_why_not(), None, "{kind:?}");
    }
}

/// From Start Test until its input has opened, the card can't be picked,
/// as it can't once the test runs: a pick then would turn the stand under
/// it (#3629).
#[test]
fn a_test_whose_input_opens_has_the_position() {
    let mut app = idle();
    app.bench.take.position = Position::DialDown;
    assert!(app.position_editable());
    app.bench.test.ready_while_opening = Some(NewTake::Complication);
    assert!(!app.position_editable());
    assert_eq!(app.position_lock_words(), "The test sets the position.");
    assert_eq!(app.shown_position(), Position::DialDown);
}

/// A paired stand whose controller isn't connected turns nothing: the
/// card takes the position at once, as by hand, and the status bar says
/// why (Vernon 332 on #3237).
#[test]
fn a_stand_not_connected_leaves_the_turn_to_the_hand() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    // Unplugged, the Stations page never opened since launch (Walter 232).
    assert!(app.stands.connected.is_none());
    app.stands.lister = |_| Vec::new();
    app.pick_position(Position::CrownDown);
    assert_eq!(app.bench.take.position, Position::CrownDown);
    assert!(app.bench.test.card_turn.is_none());
    assert!(log.lock().unwrap().is_empty());
    let said = "The stand didn't turn the watch: it isn't connected".to_string();
    assert_eq!(app.message, Some((said, false)));
}

/// While the card's stand turns, no stand move or Set Up opens its port; and
/// a pick while a look runs leaves the turn to the hand (a port opens for
/// one at a time, Vernon 332 on #3237).
#[test]
fn the_card_and_the_stations_page_never_hold_the_stand_at_once() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    assert_eq!(app.stand_move_refused(0).as_deref(), None);
    app.pick_position(Position::CrownDown);
    assert!(app.bench.test.card_turn.is_some(), "connected: it turns");
    assert!(
        app.repaint_every().is_some(),
        "drawn on as it turns, not listening"
    );
    // Naming the station whose stand turns (Hugh 197 on #3246).
    let waits = Some("Wait for Station 1's stand to stop turning the watch");
    assert_eq!(app.stand_move_refused(0).as_deref(), waits);
    assert_eq!(app.look_refused().as_deref(), waits);
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.stand_move_refused(0).as_deref(), None);
    assert_eq!(app.look_refused().as_deref(), None);
    let (_tx, rx) = std::sync::mpsc::channel();
    app.stands.finding = Some(rx);
    app.pick_position(Position::CrownUp);
    assert_eq!(app.bench.take.position, Position::CrownUp);
    assert!(app.bench.test.card_turn.is_none(), "a look has the ports");
    assert_eq!(*log.lock().unwrap(), ["turn 9H"]);
}

/// A recording fault refuses the pick, and nothing turns.
#[test]
fn a_pick_a_recording_fault_refuses_turns_nothing() {
    let log = Log::default();
    open_fakes(&log);
    let (app, base) = crate::app::tests::save_failure_fixture("card-turn");
    let mut app = paired(app);
    let _tx = crate::app::save_tests::queue_segment_open_failure(&mut app, &base);
    app.poll();
    assert!(app.bench.session.recording_fault().is_some());
    let before = app.bench.take.position;
    app.pick_position(Position::CrownDown);
    assert_eq!(app.bench.take.position, before);
    assert!(app.bench.test.card_turn.is_none());
    assert!(log.lock().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test begun, or a plan holding a position, has the
/// stand: the card's turn under way stops, and a pick turns nothing.
#[test]
fn a_run_or_a_plan_has_the_stand() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = idle();
    app.pick_position(Position::CrownDown);
    assert!(app.bench.test.card_turn.is_some());
    release.store(true, Ordering::Relaxed);
    app.bench.test.reserve = Some(crate::reserve::Test::new(
        Position::CrownDown,
        true,
        String::new(),
        0.0,
    ));
    assert!(app.reserve_running());
    app.follow_card_turn_at(None);
    assert!(app.bench.test.card_turn.is_none(), "the run's stand");

    use crate::app::plan_run::tests::{bench, H, T0};
    use timegrapher_core::plan::{Plan, Step};
    let hold = Plan {
        name: "Hold".into(),
        steps: vec![Step::hold("CL", Some(H))],
    };
    let mut b = bench("card-turn", &[hold]);
    b.app.start_plan_at(T0);
    b.until(T0, "listening in CL", |a| a.running());
    let turned = b.log.lock().unwrap().len();
    assert!(b.app.plan_running() && !b.app.guided_running());
    b.app.card_turn_picked_by_hand(Position::CrownUp);
    assert_eq!(b.log.lock().unwrap().len(), turned, "no turn");
}

impl TimegrapherApp {
    /// Pick `p` on the card and check nothing took the stand.
    fn card_turn_picked_by_hand(&mut self, p: Position) {
        self.pick_position(p);
        assert!(self.bench.test.card_turn.is_none());
    }
}

/// A turn longer than the Settle: the settling since the pick lasts until
/// the stand is there, live, so the readings leave it out as it goes
/// (Norm 230 on #3237); once there, the turn is masked and settled from
/// the arrival, and a Settle set afresh doesn't reopen it (#3265).
#[test]
fn a_turn_longer_than_the_settle_is_settled_throughout() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let (mut app, _gone) = listening("long");
    app.bench.session.set_settle_s(10.0);
    let click = heard(&app);
    app.pick_position(Position::CrownDown);
    // Turning past the Settle: still settling.
    for t in [click + 5.0, click + 10.0, click + 14.0] {
        app.follow_card_turn_at(Some(t));
        let open = app.bench.session.settles().last().copied().unwrap();
        assert!(open.0 == click && open.1 > t, "settling at {t}: {open:?}");
        settles_left_out(&app);
    }
    let arrived = click + 15.0;
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, Some(arrived));
    let tail = |app: &TimegrapherApp| app.bench.session.settles().last().copied();
    assert_eq!(app.bench.take.masked, [(click, arrived)]);
    assert_eq!(tail(&app), Some((arrived, arrived + 10.0)));
    app.bench.session.resettle(30.0);
    assert_eq!(tail(&app), Some((arrived, arrived + 30.0)), "longer");
    assert_eq!(
        app.bench.take.masked,
        [(click, arrived)],
        "the turn stays masked"
    );
}

/// Settles cut short by a move by hand are redrawn as before: only one
/// cut by a stand's arrival keeps its end (Norm 230 on #3237).
#[test]
fn a_settle_cut_by_a_move_is_redrawn_as_before() {
    let (mut app, _gone) = listening("redraw");
    let session = &mut app.bench.session;
    session.set_settle_s(20.0);
    session
        .move_to(30.0, Position::DialUp, Position::CrownUp)
        .unwrap();
    session
        .move_to(45.0, Position::CrownUp, Position::CrownDown)
        .unwrap();
    session.resettle(10.0);
    let s = session.settles();
    assert_eq!(s[s.len() - 2..], [(30.0, 40.0), (45.0, 55.0)]);
}

/// Each opener lets the card's turn go before it opens the stand, in the
/// same call, not at the next frame: a port opens for one at a time
/// (Vernon 332 on #3237).
#[test]
fn every_opener_lets_the_cards_turn_go_first() {
    use crate::app::plan_run::tests::{bench, H, T0};
    use timegrapher_core::plan::{Plan, RunDownPositions, Step};
    let log = Log::default();
    open_fakes(&log);
    // A test begun.
    let mut app = idle();
    app.pick_position(Position::CrownDown);
    assert!(app.bench.test.card_turn.is_some());
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    app.stand_begins_test();
    assert!(app.bench.test.card_turn.is_none(), "test");
    assert!(app.bench.test.stand.is_some());
    // A run turning the watch through its positions.
    let mut app = idle();
    app.pick_position(Position::CrownDown);
    app.bench.test.reserve_positions = RunDownPositions::CycleSix;
    app.reserve_stand_begins();
    assert!(app.bench.test.card_turn.is_none(), "run");
    assert!(app.bench.test.reserve_stand.is_some());
    // A plan's Cycle, as its run begins.
    let hold = Plan {
        name: "Hold".into(),
        steps: vec![Step::hold("CL", Some(H))],
    };
    let mut b = bench("card-opener", &[hold]);
    b.app.stands.lister = |ids| ids.iter().map(found).collect();
    b.app.pick_position(Position::CrownDown);
    assert!(b.app.bench.test.card_turn.is_some());
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    assert!(b.app.bench.test.card_turn.is_none(), "plan");
}

/// Set Up or a Find has the stand: a pick takes the position
/// and turns nothing (Vernon 332 on #3237).
#[test]
fn set_up_or_a_find_has_the_stand() {
    let log = Log::default();
    open_fakes(&log);
    let holders: [fn(&mut TimegrapherApp); 2] = [
        |app| app.stands.setup = Some(stand_setup::StandSetup::opening("t")),
        |app| app.stands.find = stand_find::Finds::held(),
    ];
    for (n, hold) in holders.iter().enumerate() {
        let mut app = idle();
        hold(&mut app);
        app.pick_position(Position::CrownDown);
        assert_eq!(app.bench.take.position, Position::CrownDown, "{n}");
        assert!(app.bench.test.card_turn.is_none(), "{n}");
    }
    assert!(log.lock().unwrap().is_empty());
}

/// Under a painting, the recorded settling starts at the arrival too,
/// and the turn's mask is the take's, painting or not, so the take kept
/// or the painting removed doesn't read the turn (Vernon 332 on #3237,
/// #3265).
#[test]
fn a_long_turn_is_settled_under_a_painting_too() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let (mut app, _gone) = listening("painted");
    app.bench.session.set_settle_s(10.0);
    let click = heard(&app);
    let now = app.bench.take.position;
    app.bench
        .session
        .paint(0.0, 5.0, Position::DialDown, now, click);
    assert!(app.bench.session.recorded().is_some());
    app.pick_position(Position::CrownDown);
    app.follow_card_turn_at(Some(click + 14.0));
    let arrived = click + 15.0;
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, Some(arrived));
    let (_, settles) = app.bench.session.recorded().unwrap();
    assert!(
        settles.iter().all(|s| s.0 < click || s.0 >= arrived),
        "{settles:?}"
    );
    assert_eq!(settles.last(), Some(&(arrived, arrived + 10.0)));
    assert_eq!(app.bench.take.masked, [(click, arrived)]);
}

/// A stand not yet confirmed: the card's first turn waits for the person
/// on the confirm sheet ([`TimegrapherApp::asking_stand`]), and Yes turns
/// it; No turns nothing and lets the card's stand go (Walter 232 on
/// #3237).
#[test]
fn the_cards_first_turn_asks_whether_the_stand_matches() {
    for yes in [true, false] {
        let log = Log::default();
        open_fakes_unconfirmed(&log);
        let mut app = idle();
        app.bench.take.position = Position::DialUp;
        app.pick_position(Position::CrownDown);
        let began = Instant::now();
        while app.asking_stand().is_none() {
            assert!(began.elapsed() < Duration::from_secs(5), "never asked");
            app.follow_card_turn_at(None);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(*log.lock().unwrap(), ["read"], "nothing turned yet");
        app.asking_stand().unwrap().confirm(yes);
        follow_until_let_go(&mut app, None);
        let turned = if yes {
            vec!["read", "confirmed", "turn 9H"]
        } else {
            vec!["read"]
        };
        assert_eq!(*log.lock().unwrap(), turned, "yes: {yes}");
        assert!(app.asking_stand().is_none());
        let kept = if yes {
            Position::CrownDown
        } else {
            Position::DialUp
        };
        assert_eq!(app.bench.take.position, kept, "yes: {yes}");
        if !yes {
            let (said, error) = app.message.clone().unwrap();
            assert!(
                error && said.contains("doesn't match its drawing"),
                "{said}"
            );
            assert!(said.ends_with("The card is back at Dial Up."), "{said}");
        }
    }
}

/// #3459: while the app asks whether the stand matches its drawing,
/// nothing says it turns: not the card, the Stand pane or the status bar.
/// Once the person says it matches, all do. The cards count no settle
/// that can't end before it is there (#3279).
#[test]
fn nothing_says_the_stand_turns_while_it_asks() {
    use position_card::StandDoing;
    use timegrapher_core::measure::Wait;
    let log = Log::default();
    open_fakes_unconfirmed(&log);
    let (mut app, _gone) = listening("asks");
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.stand_motion(&id).set_lost(true);
    let now = Some(heard(&app));
    app.pick_position(Position::CrownDown);
    let began = Instant::now();
    while app.asking_stand().is_none() {
        assert!(began.elapsed() < Duration::from_secs(5), "never asked");
        app.follow_card_turn_at(now);
        std::thread::sleep(Duration::from_millis(1));
    }
    crate::app::e_stop::tests::hear(&mut app, 2);
    let now = Some(heard(&app));
    app.follow_card_turn_at(now);
    assert_eq!(app.stand_doing(), Some(StandDoing::NotKnown));
    assert_eq!(app.position_sub_line(), None);
    assert_eq!(app.message, None);
    let waits = |a: &TimegrapherApp| a.cards_unheard().map(|w| w.0);
    let masked = [Wait::Masked.title(), Wait::PositionNotKnown.title()];
    assert!(masked.contains(&waits(&app).unwrap()), "{:?}", waits(&app));

    app.stand_matches();
    assert_eq!(app.stand_doing(), Some(StandDoing::Turning));
    let said = app.message.clone().unwrap().0;
    assert_eq!(said, "The stand is turning the watch to Crown Down");
    assert!(masked.contains(&waits(&app).unwrap()), "{:?}", waits(&app));
    // This Take's row shows the whole Settle while it turns, and its hover
    // no count (#3975).
    let table = app.free_table(&egui::Context::default()).expect("a table");
    let row = |a: &TimegrapherApp| {
        let m = a.free_marks(&table);
        let left = m.settling.expect("settling").1;
        (left, m.settling_hover(left))
    };
    let whole = app.bench.session.settle_len();
    assert_eq!(
        row(&app),
        (whole, timegrapher_core::measure::SETTLE_NOT_COUNTED.into())
    );
    follow_until_let_go(&mut app, now);
    assert_eq!(app.message, None);
    crate::app::e_stop::tests::hear(&mut app, 1);
    let (left, hover) = row(&app);
    assert_eq!(hover, Wait::Settling { left_s: left }.text());
    let settling = waits(&app).unwrap();
    assert!(settling.starts_with("Settling, "), "{settling}");
}

/// A card turn that fails while not listening puts the card back to where
/// the watch was last known to be, before the pick or at the last arrival,
/// and says so in the person's names, so a Listen started next is named
/// for where the watch is (Walter 232, Hugh 197 on #3237).
#[test]
fn a_turn_failed_not_listening_puts_the_card_back() {
    use timegrapher_core::position_names::PositionNames;
    let cases = [
        (PositionNames::Crown, "Crown Up"),
        (PositionNames::HourDown, "9 Down"),
    ];
    for (names, crown_up) in cases {
        for part_way in [false, true] {
            let log = Log::default();
            open_fakes_failing_at(&log, CorePosition::H9);
            let mut app = idle();
            app.position_names = names;
            app.bench.take.position = Position::CrownUp;
            if part_way {
                app.bench.take.position = Position::DialUp;
                app.pick_position(Position::CrownUp);
            }
            app.pick_position(Position::CrownDown);
            assert_eq!(app.bench.take.position, Position::CrownDown);
            follow_until_let_go(&mut app, None);
            assert_eq!(app.bench.take.position, Position::CrownUp, "{part_way}");
            let (said, error) = app.message.clone().unwrap();
            assert!(error && said.starts_with("The stand couldn't turn the watch\n"));
            let back = format!(". The card is back at {crown_up}.");
            assert!(said.ends_with(&back), "{said}");
        }
    }
}

/// "No, Open Set Up" on the card's first turn opens Set Up even when the
/// dialog runs before the card's stand has been let go: Set Up waits for
/// it, as for listening (Vernon 339 on #3237).
#[test]
fn set_up_after_the_cards_no_waits_for_its_stand_to_go() {
    let log = Log::default();
    open_fakes_unconfirmed(&log);
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    let ctx = crate::app::tests::themed();
    app.pick_position(Position::CrownDown);
    let began = Instant::now();
    while app.asking_stand().is_none() {
        assert!(began.elapsed() < Duration::from_secs(5), "never asked");
        app.follow_card_turn_at(None);
        std::thread::sleep(Duration::from_millis(1));
    }
    app.asking_stand().unwrap().confirm(false);
    let station = app.bench.station;
    app.stands.set_up_again = Some(station);
    let _ = ctx.run(crate::app::tests::screen(), |ctx| {
        app.stand_confirm_dialog(ctx)
    });
    assert_eq!(app.stands.set_up_again, Some(station), "kept");
    assert!(app.stands.setup.is_none());
    follow_until_let_go(&mut app, None);
    let _ = ctx.run(crate::app::tests::screen(), |ctx| {
        app.stand_confirm_dialog(ctx)
    });
    assert_eq!(app.stands.set_up_again, None);
    assert!(app.stands.setup.is_some(), "Set Up opened");
}

/// After Stop, the card's cursor still turns the stand, so the watch can be
/// put in place for the next take (#3255). The pick is the next take's:
/// nothing is noted in the stopped take, never heard there (Walter 243 on
/// #3263), and the next take starts in it. A test not yet ended, stopped
/// too, still sets the position itself: its cursor sets nothing and turns
/// nothing.
#[test]
fn a_stopped_take_still_turns_the_stand_from_the_card() {
    let log = Log::default();
    open_fakes(&log);
    let (mut app, _gone) = listening("stopped");
    app.stop_listening();
    assert!(!app.running() && app.bench.session.paused(), "stopped");
    let ctx = crate::app::tests::themed();
    // Picked as Cmd + arrows and Enter pick it: the cursor stepped
    // there, then set at once.
    let key = |app: &mut TimegrapherApp, p: Position| {
        app.bench.test.cursor = app
            .position_editable()
            .then_some(super::position_card::Cursor {
                at: p,
                since_s: 0.0,
            });
        let enter = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(enter, |ctx| app.position_cursor(ctx));
    };
    app.watches_view.view = View::Bench;
    let before = app.bench.take.position;
    assert_ne!(before, Position::CrownDown);
    let history = app.bench.session.stretches();
    let saved = app.save_metadata();
    assert!(app.can_resume(), "a stopped take could carry on");
    key(&mut app, Position::CrownDown);
    assert_eq!(app.shown_position(), Position::CrownDown, "on the card");
    follow_until_let_go(&mut app, None);
    assert_eq!(*log.lock().unwrap(), ["turn 9H"]);
    assert_eq!(app.shown_position(), Position::CrownDown, "there");
    assert_eq!(app.bench.take.position, before, "the stopped take's");
    assert_eq!(app.bench.session.stretches(), history, "nothing noted");
    assert!(app.save_metadata() == saved, "nothing to save");
    // Nor carries on (a test's Restart): the watch has been turned, even
    // when turned back to where the take was heard (Norm 238).
    assert!(!app.can_resume(), "the pick is for a new take");
    key(&mut app, before);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.shown_position(), before, "turned back");
    assert!(!app.can_resume(), "turned twice, still a new take");
    key(&mut app, Position::CrownDown);
    follow_until_let_go(&mut app, None);
    let turns = log.lock().unwrap().clone();
    assert_eq!(turns.len(), 3, "{turns:?}");
    assert_eq!(turns[2], "turn 9H", "{turns:?}");

    app.bench.test.guided = Some(guided::Test::poise());
    key(&mut app, Position::CrownLeft);
    assert_eq!(app.shown_position(), Position::CrownDown, "the test's");
    assert_eq!(app.position_lock_words(), "The test sets the position.");
    assert!(app.bench.test.card_turn.is_none());
    assert_eq!(log.lock().unwrap().len(), 3, "nothing turned");

    // The next take starts where the stand put the watch.
    app.take_setup();
    assert_eq!(
        app.bench.take.position,
        Position::CrownDown,
        "the new take's"
    );
    assert_eq!(app.bench.take.next_position, None);
}

/// A pick held after Stop goes when a take is opened: the card shows the
/// opened take's own position (Vernon 348 on #3263), never as held by the
/// stand, which holds another (#3560), and the microphone's setup kept for
/// the next take has the pick (Walter 243).
#[test]
fn a_take_opened_after_a_stopped_pick_shows_its_own_position() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let log = Log::default();
    open_fakes(&log);
    let (mut app, _gone) = listening("opened");
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.stop_listening();
    let before = app.bench.take.position;
    assert_ne!(before, Position::CrownDown);
    app.pick_position(Position::CrownDown);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.shown_position(), Position::CrownDown, "held");
    let held = Some(position_card::HELD_LINE.to_string());
    assert_eq!(app.position_sub_line(), held);
    let cfg = SynthConfig {
        duration_s: 5.0,
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("otg-card-opened-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("opened.wav");
    timegrapher_core::audio::write_wav(&wav, &generate(&cfg, |_| 280.0, |_| 0.0)).unwrap();
    app.start_batch(&wav);
    assert_eq!(app.bench.take.next_position, None, "let go");
    assert_eq!(
        app.shown_position(),
        app.bench.take.position,
        "the take's own"
    );
    assert_ne!(app.shown_position(), Position::CrownDown);
    assert_eq!(app.position_sub_line(), None, "opening");
    let began = Instant::now();
    while app.bench.recording.batch.is_some() {
        assert!(began.elapsed() < Duration::from_secs(60), "never opened");
        app.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
    assert_eq!(app.position_sub_line(), None, "opened");
    let doing = Some(position_card::StandDoing::Held);
    assert_eq!(app.stand_doing(), doing, "the stand still holds it");
    // The next take starts where the stand put the watch (Walter 243).
    let kept = app.bench.take.mic_setup.as_ref().map(|s| s.position);
    assert_eq!(kept, Some(Position::CrownDown), "the next take's");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The stand's state for the card's line and the Stand pane, one rule
/// (Vernon 360 on #3290): a set-up stand nothing has turned yet this run
/// isn't known; once a turn arrives it holds the watch; once a pick finds
/// it unplugged, it is not connected: the card shows no line and the
/// pane says so, drawing nothing.
#[test]
fn an_unplugged_stand_is_not_known_to_hold_the_watch() {
    let log = Log::default();
    open_fakes(&log);
    let ctx = crate::app::tests::themed();
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    assert_eq!(app.stand_doing(), Some(position_card::StandDoing::NotKnown));
    assert_eq!(app.position_sub_line(), None);
    app.pick_position(Position::CrownUp);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.stand_doing(), Some(position_card::StandDoing::Held));
    assert_eq!(
        app.position_sub_line().as_deref(),
        Some(position_card::HELD_LINE)
    );
    app.stands.lister = |_| Vec::new();
    app.pick_position(Position::CrownDown);
    assert_eq!(
        app.stand_doing(),
        Some(position_card::StandDoing::NotConnected)
    );
    assert_eq!(app.position_sub_line(), None);
    let texts = pane_texts(&mut app, &ctx);
    assert!(texts.iter().any(|t| t == "Not connected"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Still")), "{texts:?}");
}

/// The texts one frame of the Stand pane draws.
pub(in crate::app) fn pane_texts(app: &mut TimegrapherApp, ctx: &egui::Context) -> Vec<String> {
    let out = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.stand_pane(ui));
    });
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// A card turn that fails leaves the stand where nobody knows; the next
/// one that arrives holds the watch again (Vernon 360 on #3290).
#[test]
fn a_failed_turn_leaves_the_stand_not_known() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_failing_once(&log, CorePosition::H9, &release);
    let (mut app, _gone) = listening("lost");
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.pick_position(Position::CrownDown);
    assert_eq!(app.stand_doing(), Some(position_card::StandDoing::Turning));
    assert_eq!(app.position_sub_line().as_deref(), Some("Turning"));
    release.store(true, Ordering::Relaxed);
    let now = heard(&app) + 3.0;
    follow_until_let_go(&mut app, Some(now));
    assert_eq!(app.stand_doing(), Some(position_card::StandDoing::NotKnown));
    assert_eq!(app.position_sub_line(), None);
    // Set up, its turn failed: how to have it drawn (Hugh 211 on #3449).
    let texts = pane_texts(&mut app, &crate::app::tests::themed());
    let pane = timegrapher_core::stand::position_not_known::PANE;
    assert!(texts.iter().any(|t| t == pane), "{texts:?}");
}

/// The stand's own thread has ended the turn, and no frame has taken that
/// in yet: the card still says Turning, not a word for where it ended
/// before its take has stopped (#3511).
#[test]
fn a_turn_ended_reads_turning_until_its_end_is_taken_in() {
    let log = Log::default();
    open_fakes_failing_at(&log, CorePosition::H9);
    for (to, after) in [
        (Position::CrownUp, position_card::StandDoing::Held),
        (Position::CrownDown, position_card::StandDoing::NotKnown),
    ] {
        let mut app = idle();
        let id = app.station().stand.clone().unwrap();
        app.stands.connected = Some(vec![found(&id)]);
        app.pick_position(to);
        let began = Instant::now();
        while app.stands.motions[&id].moving() {
            assert!(began.elapsed() < Duration::from_secs(60), "never ended");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(app.stand_doing(), Some(position_card::StandDoing::Turning));
        follow_until_let_go(&mut app, None);
        assert_eq!(app.stand_doing(), Some(after));
    }
}

/// Out at launch, plugged in since: the card's pick lists it afresh, so
/// once it turns and arrives it holds the watch, not "Not connected"
/// (Vernon 360 on #3290).
#[test]
fn a_stand_plugged_in_after_launch_holds_the_watch_once_turned() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    app.stands.connected = Some(Vec::new());
    assert_eq!(
        app.stand_doing(),
        Some(position_card::StandDoing::NotConnected)
    );
    app.pick_position(Position::CrownUp);
    follow_until_let_go(&mut app, None);
    assert_eq!(app.stand_doing(), Some(position_card::StandDoing::Held));
    assert_eq!(app.set_up_refused(app.bench.station), None);
}

/// While the card's stand turns, the picker row is the red Stop Esc, the
/// E-STOP (Hugh 200's card B on #3290); once there, the picker is back.
#[test]
fn the_picker_is_stop_esc_while_the_stand_turns() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let ctx = crate::app::tests::themed();
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.pick_position(Position::CrownDown);
    let frame = |app: &mut TimegrapherApp| {
        let out = ctx.run(crate::app::tests::screen(), |ctx| app.panels(ctx));
        crate::app::tests::painted_text(&out)
    };
    frame(&mut app);
    let turning = frame(&mut app);
    assert!(turning.contains("Stop  Esc"), "{turning}");
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, None);
    frame(&mut app);
    let there = frame(&mut app);
    assert!(!there.contains("Stop  Esc"), "{there}");
}

/// The red Stop  Esc clicked is the E-STOP, and All Clear says the Stop
/// button stopped it, not Esc (Hugh 200 on #3290).
#[test]
fn all_clear_says_the_stop_button_stopped_it() {
    let log = Log::default();
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let ctx = crate::app::tests::themed();
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.pick_position(Position::CrownDown);
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..crate::app::tests::screen()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    frame(&mut app, Vec::new());
    let out = frame(&mut app, Vec::new());
    let at = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Stop  Esc" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("Stop  Esc drawn");
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(
        &mut app,
        vec![egui::Event::PointerMoved(at), button(true), button(false)],
    );
    release.store(true, Ordering::Relaxed);
    let e = app.e_stop.as_mut().expect("the E-STOP");
    e.open = true;
    let when = e.at.clone();
    let sheet = |app: &mut TimegrapherApp| {
        ctx.run(crate::app::tests::screen(), |ctx| app.all_clear_dialog(ctx))
    };
    sheet(&mut app);
    let shown = crate::app::tests::painted_text(&sheet(&mut app));
    let want = format!(
        "Stopped at {when} by the Stop button. Each stand stopped where it was and won't move \
         until it's resumed. Untick any stand to keep it held."
    );
    assert!(shown.contains(&want), "{shown}");
}

/// Vernon 416 on #3587: quitting stops a stand the card turns on a hidden
/// bench before anything is saved, not once the app is dropped.
#[test]
fn quitting_stops_a_card_turn_on_a_hidden_bench_first() {
    let mut app = idle();
    app.add_station();
    app.add_bench(1).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let hidden = 1 - app.shown_at;
    let stand = stand_turn::TestStand::with(Arc::clone(&stop), Default::default(), || {
        Err("no stand here".into())
    });
    app.with_bench(hidden, |a| {
        a.bench.test.card_turn = Some(CardTurn {
            stand,
            asked: [Asked {
                p: Position::CrownDown,
                picked: None,
            }]
            .into(),
            at: Position::CrownUp,
            from: None,
            back: false,
        });
    });
    app.stop_stands_to_quit();
    assert!(stop.load(Ordering::SeqCst), "told to stop");
}

/// #3449: Set Up finished leaves the stand at 6 down, so the card takes
/// that and the stand is known, on every bench of its station; a take
/// stopped before keeps its own position, the next one having the
/// stand's; one opened over the microphone's keeps its own too.
#[test]
fn set_up_finished_puts_the_card_at_6_down() {
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.stand_motion(&id).set_lost(true);
    assert_eq!(app.bench.take.position, Position::DialUp);
    app.card_at_set_up_end(&id);
    assert_eq!(app.shown_position(), Position::CrownRight);
    assert_eq!(app.stand_doing(), Some(position_card::StandDoing::Held));

    let (mut app, _gone) = listening("set-up-end");
    let was = app.bench.take.position;
    app.card_at_set_up_end(&id);
    assert_eq!(app.shown_position(), was, "listening: it turns back");
    app.stop_listening();
    app.card_at_set_up_end(&id);
    assert_eq!(app.shown_position(), Position::CrownRight);
    assert_eq!(app.bench.take.position, was, "the stopped take's");

    let mut app = idle();
    app.bench.take.mic_setup = Some(app.watch_setup());
    app.card_at_set_up_end(&id);
    assert_eq!(
        app.bench.take.position,
        Position::DialUp,
        "the opened take's"
    );
    let kept = app.bench.take.mic_setup.as_ref().map(|s| s.position);
    assert_eq!(kept, Some(Position::CrownRight), "the next take's");

    // A take in a tab of its own is no station's: its card stays.
    let mut app = idle();
    let own = app.add_take_bench(std::path::Path::new("a take"));
    app.card_at_set_up_end(&id);
    assert_eq!(app.shown_position(), Position::CrownRight, "the station's");
    assert_eq!(app.bench_at(own).take.position, Position::DialUp);

    // Another stand's Set Up is nothing to this station's card.
    let other: StandId =
        serde_json::from_str(r#"{"controller":{"sim":2},"bus_ids":[1,2]}"#).unwrap();
    let mut app = idle();
    app.card_at_set_up_end(&other);
    assert_eq!(app.shown_position(), Position::DialUp);
}

/// Stopped while the stand turns, which then fails: the settling it began
/// goes with its visit, for the engine too (#3740).
#[test]
fn a_turn_failed_after_stop_leaves_no_settling_behind() {
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_failing_once(&Log::default(), CorePosition::H9, &release);
    let (mut app, _gone) = listening("stopped-turning");
    let click = heard(&app);
    app.pick_position(Position::CrownDown);
    let live = app.bench.recording.live.as_mut().unwrap();
    live.push(&[0.0; 48000]);
    app.stop_listening();
    assert!(app.bench.test.card_turn.is_some(), "still turning");
    release.store(true, Ordering::Relaxed);
    follow_until_let_go(&mut app, Some(click + 1.0));
    assert!(app.bench.session.settles().iter().all(|s| s.0 < click));
    settles_left_out(&app);
}

/// #3515: a stand that can't get to a pick leaves the take no visit to
/// it, live or in its file: only the visits the stand made stay. The
/// seconds it tried in are masked.
#[test]
fn a_take_keeps_no_visit_to_a_position_the_stand_never_reached() {
    let log = Log::default();
    open_fakes_failing_at(&log, CorePosition::H9);
    let (mut app, _gone) = listening("no-visit");
    let kept = std::env::temp_dir().join(format!("otg-no-visit-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&kept);
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.stand_motion(&id).set_lost(false);
    let mut r = Recorder::start(&kept, app.info("test", 8000, 16)).unwrap();
    let second = |r: &mut Recorder| {
        r.write(&timegrapher_core::capture::Block {
            samples: vec![0.0; 8000],
            at: std::time::SystemTime::now(),
        })
        .unwrap();
    };
    second(&mut r);
    let dir = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    let click = heard(&app);
    // Crown Up is reached, then Crown Down, asked while it turned, isn't,
    // nor Dial Down after it.
    app.pick_position(Position::CrownUp);
    second(app.bench.session.recorder.as_mut().unwrap());
    let live = app.bench.recording.live.as_mut().unwrap();
    live.push(&[0.0; 48000]);
    let later = heard(&app);
    assert!(later > click);
    app.pick_position(Position::CrownDown);
    let live = app.bench.recording.live.as_mut().unwrap();
    live.push(&[0.0; 48000]);
    app.pick_position(Position::DialDown);
    follow_until_let_go(&mut app, Some(later + 3.0));
    assert!(!app.running());
    let visits = app.bench.session.stretches();
    assert_eq!(
        visits,
        [(0.0, Position::DialUp), (click, Position::CrownUp)]
    );
    let settles = app.bench.session.settles();
    assert!(settles.iter().all(|s| s.0 < later), "{settles:?}");
    settles_left_out(&app);
    assert_eq!(app.bench.take.position, Position::CrownUp);
    assert_eq!(app.shown_position(), Position::CrownUp);
    assert_eq!(app.bench.take.masked, [(click, later + 3.0)]);
    let file = timegrapher_core::recorder::recorded_setup(&dir).unwrap();
    assert_eq!(file.moves, [(1.0, "CU".to_string())]);
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&kept);
}

/// The stand has arrived and the sound up to then is still to come: the
/// status bar no longer says it turns, nor, held there by the E-STOP and
/// let go, that it is held (Walter 299 on #3710).
#[test]
fn the_status_bar_says_no_turn_once_the_stand_is_there() {
    for held in [false, true] {
        let log = Log::default();
        let release = Arc::new(AtomicBool::new(false));
        open_fakes_holding(&log, CorePosition::H9, &release);
        let (mut app, _gone) = listening(&format!("there-{held}"));
        let now = Some(heard(&app));
        app.pick_position(Position::CrownDown);
        let said = |a: &TimegrapherApp| a.message.as_ref().map(|m| m.0.clone());
        let turning = "The stand is turning the watch to Crown Down";
        let stand = |a: &mut TimegrapherApp| {
            let s = a.bench.test.card_turn.as_mut().unwrap().stand_mut();
            s.catching_up()
        };
        let behind = Instant::now();
        app.bench_stands()[0].hears(Some(behind));
        app.follow_card_turn_at(now);
        assert_eq!(said(&app).as_deref(), Some(turning));
        release.store(true, Ordering::Relaxed);
        while !stand(&mut app) {
            std::thread::sleep(Duration::from_millis(1));
        }
        app.follow_card_turn_at(now);
        assert!(app.bench.test.card_turn.is_some(), "waits for the sound");
        assert_eq!(said(&app), None);
        if held {
            app.e_stop();
            assert_eq!(said(&app).as_deref(), Some(e_stop::HELD_LINE));
            app.follow_card_turn_at(now);
            assert_eq!(said(&app).as_deref(), Some(e_stop::HELD_LINE));
            app.all_clear();
            assert_eq!(said(&app), None);
            // The sound since is still from before the turn: it settles
            // only once that is in.
            app.follow_card_turn_at(now);
            assert!(app.bench.test.card_turn.is_some(), "waits again");
            app.bench_stands()[0].hears(Some(Instant::now()));
            app.follow_card_turn_at(now);
            assert!(app.bench.test.card_turn.is_none());
        }
    }
}

/// A stand arrives while listening runs behind, and the sound it waits for
/// never comes, as listening stops, or as the stand is let go: it is there
/// all the same, not turning for ever.
#[test]
fn the_sound_stops_coming_as_the_stand_arrives() {
    for stops in [true, false] {
        let log = Log::default();
        let release = Arc::new(AtomicBool::new(false));
        open_fakes_holding(&log, CorePosition::H9, &release);
        let (mut app, _gone) = listening(&format!("sound-stops-{stops}"));
        app.pick_position(Position::CrownDown);
        let stand = app.card_test_stand().unwrap();
        let behind = Instant::now();
        stand.hears(Some(behind));
        let id = app.station().stand.clone().unwrap();
        let motion = app.stand_motion(&id);
        release.store(true, Ordering::Relaxed);
        let began = Instant::now();
        while !motion.unheard() {
            assert!(began.elapsed() < Duration::from_secs(5), "never arrived");
            std::thread::sleep(Duration::from_millis(1));
        }
        app.follow_card_turn();
        assert!(app.bench.test.card_turn.is_some() && motion.moving());
        if stops {
            app.stop_listening();
            app.poll_for(Duration::ZERO);
            app.follow_card_turn();
            assert!(app.bench.test.card_turn.is_none());
        } else {
            let stand = app.card_test_stand().unwrap();
            stand.let_go();
            assert!(!motion.moving(), "let go");
            stand.hears(Some(behind));
        }
        assert!(!motion.moving(), "stops {stops}");
        assert_eq!(app.shown_position(), Position::CrownDown);
    }
}

/// What is heard as the watch moves, and how much sound is still to come.
const HEARD: f64 = 20.0;
const LATE: f64 = 50.0;

/// A test measuring as listening runs behind, its stand, where the station
/// has one, open and still.
fn test_under_way(a: &mut TimegrapherApp) {
    a.bench.test.guided = Some(crate::guided::Test::new().timed(1.0, 2.0));
    a.bench.test.guided.as_mut().unwrap().tick(HEARD - 1.0);
    if let Some(id) = a.station().stand.clone() {
        let motion = a.stand_motion(&id);
        a.bench.test.stand = Some(a.open_test_stand(id, motion));
        assert_eq!(a.late_by_hand_s(), 0.0);
    }
}

fn paused_and_resumed(a: &mut TimegrapherApp) {
    test_under_way(a);
    a.apply_guided_action(crate::guided::Action::Pause, HEARD);
    a.apply_guided_action(crate::guided::Action::Resume, HEARD);
}

fn restarted(a: &mut TimegrapherApp) {
    test_under_way(a);
    a.apply_guided_action(crate::guided::Action::Redo, HEARD);
}

/// Listening behind, the sound still to come is from before the watch
/// moved: however it came to a new position, or was held, none of that
/// sound is read there (#3710).
#[test]
fn no_late_sound_is_read_in_a_new_position() {
    // By hand, or held and let go at rest: what's still to come is masked
    // or settles at once.
    type Way = fn(&mut TimegrapherApp);
    let by_hand: [(&str, bool, Way); 11] = [
        ("a pick, no stand", false, |a| {
            a.pick_position(Position::CrownDown)
        }),
        ("a pick, its stand not connected", true, |a| {
            a.stands.lister = |_| Vec::new();
            a.pick_position(Position::CrownDown);
        }),
        ("its stand not known, said by hand", true, |a| {
            let id = a.station().stand.clone().unwrap();
            a.stand_motion(&id).set_lost(true);
            a.list_stands();
            a.not_known_from(5.0);
            assert_eq!(a.not_known_open(), Some(5.0));
            a.stands.lister = |_| Vec::new();
            a.pick_position(a.bench.take.position);
            assert_eq!(a.not_known_open(), None);
        }),
        ("Resume, the stand at rest", true, |a| {
            a.e_stop();
            a.held_span();
            assert!(a.held_here());
            a.all_clear();
            assert!(!a.held_here());
        }),
        ("a test started", false, |a| {
            a.pick_position(Position::CrownDown);
            a.bench.recording.behind = Instant::now().checked_sub(Duration::from_secs(50));
            a.begin_guided_test(crate::guided::Kind::Positions, None, false);
        }),
        ("a test started where the card is", false, |a| {
            a.begin_guided_test(crate::guided::Kind::Positions, None, false);
        }),
        ("a test's next position", false, |a| {
            a.bench.test.guided = Some(crate::guided::Test::new().timed(1.0, 2.0));
            let t = a.bench.test.guided.as_mut().unwrap();
            t.tick(10.0);
            t.tick(HEARD);
            a.apply_guided_action(crate::guided::Action::Next, HEARD);
        }),
        ("a test paused and resumed", false, paused_and_resumed),
        ("a test restarted", false, restarted),
        (
            "a stand's test paused and resumed",
            true,
            paused_and_resumed,
        ),
        ("a stand's test restarted", true, restarted),
    ];
    for (k, (way, stand, act)) in by_hand.into_iter().enumerate() {
        let log = Log::default();
        open_fakes(&log);
        let (mut app, _gone) = listening(&format!("late-{k}"));
        if !stand {
            app.station_mut().stand = None;
        }
        assert_eq!(heard(&app), HEARD);
        app.bench.recording.behind = Instant::now().checked_sub(Duration::from_secs(50));
        act(&mut app);
        let mut spans = app.bench.take.masked.clone();
        match app.bench.test.guided.as_mut() {
            Some(t) => {
                // The frame of the press.
                t.tick(HEARD);
                assert!(matches!(
                    t.tick(HEARD + LATE),
                    crate::guided::Phase::Settling(_)
                ));
                spans.extend([HEARD, HEARD + LATE].map(|s| (s, t.settling_left(s).unwrap() + s)));
            }
            None => spans.extend(app.bench.session.settles()),
        }
        assert!(
            covers(spans.clone(), HEARD, HEARD + LATE + 1.0),
            "{way}: {spans:?}"
        );
    }
}

/// The same turned by the stand: it waits for the sound of its arrival,
/// however often it is stopped, or lent to Set Up, meanwhile.
#[test]
fn no_late_sound_is_read_where_the_stand_turned_the_watch() {
    for (k, way) in ["a pick", "stopped there", "Set Up opened there"]
        .iter()
        .enumerate()
    {
        let log = Log::default();
        let release = Arc::new(AtomicBool::new(true));
        open_fakes_holding(&log, CorePosition::H9, &release);
        let (mut app, _gone) = listening(&format!("late-stand-{k}"));
        app.pick_position(Position::CrownDown);
        let behind = Instant::now() - Duration::from_secs(50);
        app.bench_stands()[0].hears(Some(behind));
        app.bench.recording.behind = Some(behind);
        let there = |a: &mut TimegrapherApp| {
            let began = Instant::now();
            while !a.bench_stands()[0].catching_up() {
                assert!(began.elapsed() < Duration::from_secs(5), "never there");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        there(&mut app);
        if k > 0 {
            app.e_stop();
            // Read where it stopped, for All Clear, the sound still behind.
            let began = Instant::now();
            while app.bench_held_at().is_none() {
                assert!(began.elapsed() < Duration::from_secs(5), "never read");
                app.follow_card_turn_at(Some(HEARD));
                std::thread::sleep(Duration::from_millis(1));
            }
            if k == 2 {
                app.bench_stands()[0].lend();
                let began = Instant::now();
                while !app.bench_stands()[0].lent() {
                    assert!(began.elapsed() < Duration::from_secs(5), "never lent");
                    std::thread::sleep(Duration::from_millis(1));
                }
                release.store(false, Ordering::Relaxed);
            }
            let held = Instant::now();
            app.all_clear();
            // Nor is sound from while it was held read, and the arrival
            // from before is no answer to the turn back.
            app.bench_stands()[0].hears(Some(held));
            app.follow_card_turn_at(Some(HEARD));
            assert!(app.bench.test.card_turn.is_some(), "{way}: let go");
            release.store(true, Ordering::Relaxed);
            there(&mut app);
        }
        for s in [21.0, 45.0, 69.0] {
            app.follow_card_turn_at(Some(s));
            assert!(app.bench.test.card_turn.is_some(), "{way}: waits at {s}");
        }
        app.bench_stands()[0].hears(Some(Instant::now()));
        app.follow_card_turn_at(Some(HEARD + LATE));
        assert!(app.bench.test.card_turn.is_none(), "{way}");
        let mut spans = app.bench.take.masked.clone();
        spans.extend(app.bench.session.settles());
        assert!(
            covers(spans.clone(), HEARD, HEARD + LATE + 1.0),
            "{way}: {spans:?}"
        );
    }
}

/// Whether `spans` leave nothing between `from` and `to`.
fn covers(mut spans: Vec<(f64, f64)>, from: f64, to: f64) -> bool {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let reach = |at: f64, s: &(f64, f64)| if s.0 <= at { at.max(s.1) } else { at };
    spans.iter().fold(from, reach) >= to
}

/// How late the listening is, from the blocks taken in: none once the
/// queue is empty, unless the gap rule holds some of them; none for a
/// recording replayed, heard long ago; none once stopped or opened anew.
#[test]
fn listening_is_late_only_while_sound_waits() {
    use timegrapher_core::capture::{Block, Event};
    let (mut app, _gone) = listening("late-s");
    let ago = std::time::SystemTime::now() - Duration::from_secs(60);
    let send = |a: &mut TimegrapherApp, at: &[u64]| {
        let (tx, rx) = std::sync::mpsc::channel();
        a.bench.recording.capture.as_mut().unwrap().rx = rx;
        for &k in at {
            let block = Block {
                samples: vec![0.0; 48_000],
                at: ago + Duration::from_secs(k),
            };
            tx.send(Event::Audio(block)).unwrap();
        }
        tx
    };
    let all = Duration::from_secs(20);
    let tx = send(&mut app, &[0, 1, 2, 3]);
    assert_eq!(app.late_s(), 0.0);
    app.poll_for(Duration::ZERO);
    assert!(app.late_s() > 45.0, "{}", app.late_s());
    app.poll_for(all);
    assert_eq!(app.late_s(), 0.0);
    drop(tx);
    // Held, as 5 s are missing before it: late from when it came.
    let tx = send(&mut app, &[9]);
    app.poll_for(all);
    assert!(app.bench.recording.behind.is_some(), "held");
    drop(tx);
    // Late already, a held block changes nothing.
    app.bench.recording.behind = Instant::now().checked_sub(Duration::from_secs(50));
    let tx = send(&mut app, &[10, 11]);
    app.poll_for(Duration::ZERO);
    assert!(app.late_s() > 45.0, "{}", app.late_s());
    drop(tx);
    app.bench.recording.input_opened();
    assert_eq!(app.late_s(), 0.0);
    app.bench.recording.capture.as_mut().unwrap().is_file = true;
    let _tx = send(&mut app, &[0, 1, 2, 3]);
    app.poll_for(Duration::ZERO);
    assert_eq!(app.late_s(), 0.0, "a recording");
    app.bench.recording.behind = Instant::now().checked_sub(Duration::from_secs(50));
    app.stop_listening();
    assert_eq!(app.late_s(), 0.0, "stopped");
}

/// A position picked just after the computer woke, while the gap rule
/// still holds the sound to tell how much was lost: the turn, by hand or by
/// the stand, is placed after the lost time and what came before the pick,
/// and the Settle counts from there (#4003).
#[test]
fn a_pick_while_lost_time_is_worked_out_settles_after_it() {
    use timegrapher_core::capture::{Block, Event};
    for by_stand in [false, true] {
        let log = Log::default();
        open_fakes(&log);
        let mut app = match by_stand {
            true => idle(),
            false => TimegrapherApp::with_devices(Vec::new(), None),
        };
        let dir =
            std::env::temp_dir().join(format!("otg-pick-held-{by_stand}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        app.bench.recording.quick_listen = true;
        app.reset_session(48_000, "held".into());
        app.bench.session.set_settle_s(10.0);
        app.bench.session.listen();
        let info = app.info("held", 48_000, 16);
        app.bench.session.recorder = Some(Recorder::start(&dir.join("live"), info).unwrap());
        let tx = queued_capture(&mut app, &dir);
        // 30 s heard, 20 s asleep, and 1 s heard since, still held.
        let start = std::time::SystemTime::now() - Duration::from_secs(51);
        let send = |k: u64| {
            let at =
                start + Duration::from_millis(20 * (k + 1) + if k < 1500 { 0 } else { 20_000 });
            let samples = vec![0.0; 960];
            tx.send(Event::Audio(Block { at, samples })).unwrap();
        };
        (0..1500).for_each(send);
        while app.poll_for(Duration::from_secs(60)) > 0 {}
        (1500..1550).for_each(send);
        app.poll();
        assert!(app.bench.recording.gaps.as_ref().unwrap().holds());
        assert!((heard(&app) - 30.0).abs() < 1e-3);
        app.pick_position(Position::CrownDown);
        for k in 1550..3000 {
            if k < 1625 {
                std::thread::sleep(Duration::from_millis(20));
            }
            send(k);
            app.poll();
        }
        while app.poll_for(Duration::from_secs(60)) > 0 {}
        app.poll();
        assert!((heard(&app) - 80.0).abs() < 1e-3, "{}", heard(&app));
        assert_eq!(app.bench.take.position, Position::CrownDown);
        let spans = app.engine_masked();
        assert!(covers(spans.clone(), 30.0, 60.9), "{by_stand}: {spans:?}");
        assert!(!covers(spans.clone(), 30.0, 66.0), "{by_stand}: {spans:?}");
        drop(app);
        std::fs::remove_dir_all(dir).ok();
    }
}

/// While the app asks whether the stand matches its drawing, the card names
/// no position and holds nothing, though the stand was known before: it is
/// not yet where the card's turn goes (#3992).
#[test]
fn while_a_known_stand_asks_the_card_names_no_position() {
    let log = Log::default();
    open_fakes_unconfirmed(&log);
    let (mut app, _gone) = listening("asks-known");
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    app.stand_motion(&id).set_lost(false);
    let now = Some(heard(&app));
    app.pick_position(Position::CrownDown);
    let began = Instant::now();
    while app.asking_stand().is_none() {
        assert!(began.elapsed() < Duration::from_secs(5), "never asked");
        app.follow_card_turn_at(now);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.known_position_name(), "Not known");
    assert_eq!(app.position_sub_line(), None);
    // Over an opened take the card still names the take's position.
    let mic = std::mem::take(&mut app.bench.session);
    app.bench.session.replay();
    assert!(app.stand_asks() && !app.names_no_position());
    app.bench.session = mic;
    app.stand_matches();
    follow_until_let_go(&mut app, now);
    assert_eq!(app.known_position_name(), "Crown Down");
    let held = Some(position_card::HELD_LINE.to_string());
    assert_eq!(app.position_sub_line(), held);
}

/// The E-STOP over a take opened from another position: the card doesn't
/// say the take's is held, and All Clear names where the stand is (#3992).
#[test]
fn an_opened_takes_position_is_never_held_by_the_e_stop() {
    crate::app::e_stop::tests::open_reads(None);
    let mut app = paired(synthetic(20.0, 0.0));
    let id = app.station().stand.clone().unwrap();
    app.stands.connected = Some(vec![found(&id)]);
    let motion = app.stand_motion(&id);
    motion.starts(Some(&CorePosition::H9.into()));
    motion.ended(true);
    assert!(app.opened_position());
    assert_ne!(app.shown_position(), Position::CrownDown);
    app.e_stop();
    assert_eq!(app.position_sub_line(), None);
    assert_eq!(app.row_words(0).unwrap().at, "Crown Down");
}

/// What one station's bench says is led by its name on every other tab,
/// and by none on its own (#3992).
#[test]
fn a_message_on_another_tab_names_its_station() {
    let mut app = idle();
    app.add_station();
    app.add_bench(1).unwrap();
    app.show_bench(0);
    let here = |a: &TimegrapherApp| a.message_here().unwrap();
    app.with_bench(1, |a| a.stand_error("The Positions Test stopped.".into()));
    let stopped = "Station 2: The Positions Test stopped.";
    assert_eq!(here(&app), (stopped.to_string(), true));
    // Another station's save under it names its own.
    app.done_msg("Saved.".into());
    let both = format!("{stopped}\nStation 1: Saved.");
    assert_eq!(here(&app), (both, true));
    app.show_bench(1);
    let own = "The Positions Test stopped.\nStation 1: Saved.";
    assert_eq!(here(&app).0, own);
    app.info_msg("Saved.".into());
    assert_eq!(here(&app), ("Saved.".to_string(), false));
    app.show_bench(0);
    assert_eq!(here(&app).0, "Station 2: Saved.");
    // Words that begin with the name say it once.
    let crash = "Station 2 still records after a crash at 10:00.";
    app.with_bench(1, |a| a.error(crash.into()));
    assert_eq!(here(&app).0, crash);
    // Renamed since, it is still its own tab's, and led by the new name.
    app.info_msg("Saved.".into());
    app.stations[0].name = "Bravo".into();
    assert_eq!(here(&app).0, "Saved.");
    app.show_bench(1);
    assert_eq!(here(&app).0, "Bravo: Saved.");
    // Its station removed, it names none; one before it removed, it follows.
    app.message_from = Some(super::tabs::TabOf::default());
    app.station_removed(0);
    assert_eq!(app.message_from, None);
    // A take's own tab keeps its name.
    let take = super::tabs::TabOf {
        take: Some("Dial Up".into()),
        ..Default::default()
    };
    app.message_from = Some(take.clone());
    app.station_removed(0);
    assert_eq!(app.message_from, Some(take));
    let second = super::tabs::TabOf {
        station: 1,
        ..Default::default()
    };
    app.message_from = Some(second);
    app.station_removed(0);
    assert_eq!(app.message_from, Some(super::tabs::TabOf::default()));
}

/// Why a station's listening stopped by itself stays on its own tab
/// through what other stations say, until something is done there (#4372).
#[test]
fn why_a_station_stopped_stays_on_its_own_tab() {
    let base = std::env::temp_dir().join(format!("otg-4372-{}", std::process::id()));
    let mut app = idle();
    for i in 1..3 {
        app.add_station();
        app.add_bench(i).unwrap();
    }
    app.show_bench(2);
    let here = |a: &TimegrapherApp| a.message_here().unwrap();
    // Two microphones go at once, a hub pulled out, by the input itself.
    let went = |a: &mut TimegrapherApp| {
        a.reset_session(48_000, "mic".into());
        a.bench.session.listen();
        let tx = queued_capture(a, &base);
        tx.send(capture::Event::Error("unplugged".into())).unwrap();
        a.poll_for(Duration::from_secs(1));
        assert!(!a.running());
        a.bench.recording.input_fault.clone().unwrap()
    };
    let why = app.with_bench(0, went).unwrap();
    assert_eq!(app.with_bench(1, went), Some(why.clone()));
    assert_eq!(here(&app), (format!("Station 2: {why}"), true));
    app.show_bench(0);
    assert_eq!(here(&app), (format!("{why}\nStation 2: {why}"), true));
    // A third says something of its own, and the notice is still there.
    app.with_bench(2, |a| a.info_msg("Fell behind.".into()));
    assert_eq!(
        here(&app),
        (format!("{why}\nStation 3: Fell behind."), true)
    );
    app.show_bench(1);
    assert_eq!(
        here(&app),
        (format!("{why}\nStation 3: Fell behind."), true)
    );
    app.show_bench(2);
    assert_eq!(here(&app), ("Fell behind.".to_string(), false));
    // A station's own save, said after another's message, keeps it.
    app.with_bench(0, |a| a.done_msg("Saved.".into()));
    assert_eq!(here(&app), (format!("Station 1: {why}\nSaved."), true));
    // Another station's start clears its own alone.
    app.with_bench(1, |a| a.message_past());
    app.show_bench(1);
    assert_eq!(app.message_here(), None);
    app.show_bench(0);
    assert_eq!(here(&app), (why, true));
    // What is said or done on its own tab takes its place.
    app.new_session();
    assert_eq!(app.message_here(), None);
    // Stop With No Beat's words stay too, on the one line they show on.
    let quiet = ("Stopped listening. No beat heard.".to_string(), false);
    app.bench.stopped_why = Some(quiet.clone());
    app.with_bench(2, |a| a.info_msg("Saved.".into()));
    assert_eq!(
        here(&app),
        (format!("{} Station 3: Saved.", quiet.0), false)
    );
    app.info_msg("Hid Trace.".into());
    assert_eq!(here(&app), ("Hid Trace.".to_string(), false));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take that couldn't be opened leaves no tab, so its error names none.
#[test]
fn a_take_that_doesnt_open_names_no_tab() {
    let bad = std::env::temp_dir().join(format!("otg-bad-{}.wav", std::process::id()));
    std::fs::write(&bad, b"no sound").unwrap();
    let mut app = idle();
    app.open_take_tab(bad.clone());
    assert_eq!(app.bench_count(), 1);
    let said = app.message_here().unwrap().0;
    assert!(said.starts_with("Can't read "), "{said}");
    std::fs::remove_file(bad).ok();
}
