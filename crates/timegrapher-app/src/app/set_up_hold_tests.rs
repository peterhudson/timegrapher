//! Set Up during a take (#3348): Hugh 211's spec and Norm 258's
//! acceptance tests 1, 2, 4 and 7 (tests 3 and 5 are a plan's, in
//! `plan_run_tests.rs`), and the hand-off of the stand's port: a test's
//! stand lends it before Set Up opens, and opens it afresh as Set Up
//! closes, to turn back where the take is held.

use super::*;
use crate::app::e_stop::tests::{hear, heard, listening, open_reads, press_esc, wait};
use crate::app::stand_row::tests::sim_stand;
use crate::app::stand_turn::tests::OPENER;
use crate::app::stand_turn::{Drive, TestStand};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use timegrapher_core::stand::pairing::FoundStand;
use timegrapher_core::stand::setup;
use timegrapher_core::stop::Stop;

thread_local! {
    /// The set-up each stand's settings keep, as [`kept_here`] reads it.
    pub(in crate::app) static KEPT: std::cell::RefCell<Option<String>> =
        std::cell::RefCell::new(Some("zero 2048".into()));
}

/// The stand's kept set-up, as this thread's test sets it.
pub(in crate::app) fn kept_here(_: &StandId) -> Option<String> {
    KEPT.with(|k| k.borrow().clone())
}

/// Every kept stand listed as connected and set up.
fn all_connected(ids: &[StandId]) -> Vec<FoundStand> {
    (ids.iter())
        .map(|id| FoundStand {
            id: id.clone(),
            name: "Stand A".into(),
            detail: String::new(),
            set_up: true,
        })
        .collect()
}

/// `app`'s stands connected, set up, their set-up read from [`KEPT`].
pub(in crate::app) fn connected(app: &mut TimegrapherApp) {
    app.stands.lister = all_connected;
    app.stands.connected = None;
    app.list_stands();
    app.stands.kept = kept_here;
    KEPT.with(|k| *k.borrow_mut() = Some("zero 2048".into()));
}

/// Set Up… pressed on station 0.
fn set_up(app: &mut TimegrapherApp, ctx: &egui::Context) {
    app.set_up_stand(ctx, 0);
}

/// Set Up closed, and the frames that follow until the stand has turned
/// back and resumed.
fn close_set_up(app: &mut TimegrapherApp, ctx: &egui::Context) {
    app.stands.setup = None;
    app.set_up_hold_follow(ctx);
    wait("the stand never turned back", || {
        app.set_up_hold_follow(ctx);
        app.stands.hold.is_none()
    });
}

/// A Positions Test, settling 0.5 s and measuring 60 s each position,
/// measuring its first position from 5.5 s.
fn measuring() -> guided::Test {
    let mut t = guided::Test::new().timed(0.5, 60.0);
    assert_eq!(t.tick(5.0), guided::Phase::Settling(0.5));
    t
}

/// Set Up… is no longer greyed for listening; its other refusals stay,
/// and the Stand row no longer tells the person to stop listening.
#[test]
fn set_up_opens_while_the_station_listens() {
    open_reads(None);
    let (mut app, _gone) = listening("set-up-opens");
    connected(&mut app);
    assert!(app.running());
    assert_eq!(app.set_up_refused(0).as_deref(), None);
    assert_eq!(app.stand_caption(0), ("Set up.".into(), false));
    let ctx = egui::Context::default();
    let pressed = heard(&app);
    set_up(&mut app, &ctx);
    assert!(app.stands.setup.is_some(), "Set Up opened");
    assert!(app.set_up_holds(0) && app.held_here());
    assert!(app.running(), "the take keeps recording");
    assert!(app.e_stop.is_none(), "no E-STOP chip or All Clear sheet");
    assert_eq!(
        app.bench.test.e_stop_from,
        Some(pressed),
        "held from the click"
    );
    // The refusals that stay.
    assert_eq!(
        app.set_up_refused(0).as_deref(),
        Some("Another stand is being set up")
    );
    app.stands.setup = None;
    app.stands.hold = None;
    app.stands.finding = Some(std::sync::mpsc::channel().1);
    assert_eq!(
        app.set_up_refused(0).as_deref(),
        Some("Wait while the app looks for stands")
    );
    app.stands.finding = None;
    app.stations[0].stand = Some(sim_stand(9));
    app.stands.lister = |_| Vec::new();
    app.stands.connected = Some(Vec::new());
    assert_eq!(
        app.set_up_refused(0).as_deref(),
        Some("Pick a stand that is connected")
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 258 test 1: Set Up opened while a Positions Test measures, the
/// stand's set-up unchanged. The test is held, not paused; at Set Up's
/// close it settles, then measures the time it had left, and the held
/// stretch, from the click to that settle's end, is masked: one span.
#[test]
fn set_up_unchanged_gives_the_held_stretch_back() {
    open_reads(None);
    let (mut app, _gone) = listening("set-up-unchanged");
    connected(&mut app);
    app.bench.test.guided = Some(measuring());
    let pressed = heard(&app);
    let before = app.bench.test.guided.as_mut().unwrap().tick(pressed);
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(t.is_held() && !t.is_paused());
    hear(&mut app, 20);
    let closed = heard(&app);
    close_set_up(&mut app, &ctx);
    let settled = closed + 0.5;
    assert_eq!(app.bench.take.masked, [(pressed, settled)]);
    assert!(!app.held_here());
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(matches!(t.tick(closed + 0.2), guided::Phase::Settling(_)));
    let after = t.tick(settled);
    let (guided::Phase::Measuring(a), guided::Phase::Measuring(b)) = (before, after) else {
        panic!("{before:?} {after:?}");
    };
    assert!((a - b).abs() < 1e-9, "{a} then {b}");
    let end = settled + (60.0 - a);
    assert!(matches!(t.tick(end - 0.01), guided::Phase::Measuring(_)));
    assert_eq!(t.tick(end + 0.01), guided::Phase::Turn);
    let &(_, from, to) = t.stretches().last().unwrap();
    assert!((to - from - (settled - pressed) - 60.0).abs() < 1e-9);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 258 test 2: Set Up changed the stand's zero while the second
/// position was measured. That position measures its full time again
/// from the settle after Set Up, nothing of it before the click counted
/// (the take masks it, from where it began to be measured); the first
/// position keeps its stretch.
#[test]
fn set_up_that_changed_the_stand_measures_the_position_again() {
    open_reads(None);
    let (mut app, _gone) = listening("set-up-changed");
    connected(&mut app);
    let mut t = guided::Test::new().timed(0.5, 8.0);
    assert_eq!(t.tick(0.0), guided::Phase::Settling(0.5));
    assert_eq!(t.tick(8.6), guided::Phase::Turn);
    assert!(t.advance(15.0).is_some());
    assert!(matches!(t.tick(15.6), guided::Phase::Measuring(_)));
    let first = t.stretches()[0];
    app.bench.test.guided = Some(t);
    let pressed = heard(&app);
    assert!(pressed > 15.5 && pressed < 23.5, "{pressed}");
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    hear(&mut app, 20);
    // Match moved the zero.
    KEPT.with(|k| *k.borrow_mut() = Some("zero 2059".into()));
    let closed = heard(&app);
    close_set_up(&mut app, &ctx);
    let settled = closed + 0.5;
    assert_eq!(
        app.bench.take.masked,
        [(15.5, settled)],
        "from where it began to be measured"
    );
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.stretches()[0], first, "the first position keeps its own");
    assert!(matches!(t.tick(settled - 0.1), guided::Phase::Settling(_)));
    assert!(matches!(
        t.tick(settled + 7.99),
        guided::Phase::Measuring(_)
    ));
    assert_eq!(t.tick(settled + 8.01), guided::Phase::Turn);
    assert!(!app.bench.test.set_up_changed, "used once");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 258 test 4: Esc inside Set Up is the E-STOP for every stand; Set
/// Up closed leaves the stand held, and All Clear masks one span, counted
/// once.
#[test]
fn esc_inside_set_up_is_the_e_stop_and_one_span() {
    open_reads(None);
    let (mut app, _gone) = listening("set-up-esc");
    connected(&mut app);
    let ctx = egui::Context::default();
    let pressed = heard(&app);
    set_up(&mut app, &ctx);
    hear(&mut app, 5);
    press_esc(&mut app);
    assert!(app.e_stop_holds(0), "Esc in Set Up stops every stand");
    assert_eq!(app.bench.test.e_stop_from, Some(pressed), "the same span");
    hear(&mut app, 5);
    app.stands.setup = None;
    app.set_up_hold_follow(&ctx);
    assert!(
        app.stands.hold.is_none() && app.held_here(),
        "held until All Clear"
    );
    hear(&mut app, 5);
    let cleared = heard(&app);
    app.all_clear();
    assert_eq!(app.bench.take.masked, [(pressed, cleared)]);
    assert!(!app.held_here());
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 258 test 7: two stations listening; Set Up on one holds only
/// that one. The other's take, mask and test clock are untouched.
#[test]
fn set_up_on_one_station_leaves_the_other_alone() {
    open_reads(None);
    let (mut app, _gone) = listening("set-up-two");
    let (mut other, _other_gone) = listening("set-up-two-other");
    other.bench.station = 1;
    app.stations.push(crate::settings::Station::named(2));
    app.stations[1].stand = Some(sim_stand(2));
    app.hidden.push(std::mem::replace(
        &mut other.bench,
        TimegrapherApp::with_devices(Vec::new(), None).bench,
    ));
    connected(&mut app);
    app.with_bench(1, |a| a.bench.test.guided = Some(measuring()));
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    hear(&mut app, 10);
    let other = |a: &mut TimegrapherApp| {
        a.with_bench(1, |a| {
            let t = a.bench.test.guided.as_ref().unwrap();
            (a.held_here(), a.bench.test.e_stop_from, t.is_held())
        })
    };
    assert_eq!(other(&mut app), Some((false, None, false)));
    close_set_up(&mut app, &ctx);
    let masked = app.with_bench(1, |a| a.bench.take.masked.clone());
    assert_eq!(masked, Some(Vec::new()));
    assert_eq!(other(&mut app), Some((false, None, false)));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Ports open now, across this test's stands.
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// A stand whose port opens for one at a time, as a TTY or COM port
/// does (Michael 27 on #3348): a second open is refused while one is.
struct Exclusive {
    log: Arc<Mutex<Vec<String>>>,
}

impl Exclusive {
    fn open(log: &Arc<Mutex<Vec<String>>>) -> Result<Box<dyn Drive>, String> {
        if OPEN.fetch_add(1, Ordering::SeqCst) > 0 {
            OPEN.fetch_sub(1, Ordering::SeqCst);
            return Err("the port is busy".into());
        }
        log.lock().unwrap().push("open".into());
        Ok(Box::new(Exclusive {
            log: Arc::clone(log),
        }))
    }
}

impl Drop for Exclusive {
    fn drop(&mut self) {
        self.log.lock().unwrap().push("close".into());
        OPEN.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Drive for Exclusive {
    fn turn(&mut self, to: Stop) -> Result<(), String> {
        let name = to.short_in(Default::default());
        self.log.lock().unwrap().push(format!("turn {name}"));
        Ok(())
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn reading_ends(&mut self, _label: &str) -> Option<String> {
        None
    }
    fn confirmed(&self) -> bool {
        true
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        Ok(setup::Pose {
            tilt_deg: 0.0,
            rotation_deg: 0.0,
        })
    }
    fn confirm(&mut self) {}
}

/// Michael 27 on #3348: a test holding its stand's port open lends it
/// before Set Up opens, so Set Up's own open is never refused busy. As
/// Set Up closes, the stand is opened afresh by the one opener and turns
/// back to where the test had it, and only then does the test resume.
#[test]
fn a_tests_stand_lends_its_port_to_set_up_and_turns_back_after() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let opener = Arc::clone(&log);
    OPENER.with(|o| *o.borrow_mut() = Some(Arc::new(move || Exclusive::open(&opener))));
    let (mut app, _gone) = listening("set-up-lends");
    connected(&mut app);
    let t = guided::Test::new().timed(0.5, 60.0);
    let first = format!("turn {}", t.this_stop().short_in(Default::default()));
    app.bench.test.guided = Some(t);
    let names = app.position_names;
    let stand = TestStand::open(sim_stand(1), names, Default::default());
    app.test_stand_turns(stand);
    wait("the first turn never arrived", || {
        app.follow_stand();
        !app.bench.test.guided.as_ref().unwrap().stand_moving
    });
    assert_eq!(OPEN.load(Ordering::SeqCst), 1);
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    wait("Set Up never opened", || {
        app.set_up_hold_follow(&ctx);
        app.stands.setup.is_some()
    });
    assert_eq!(OPEN.load(Ordering::SeqCst), 0, "the port was lent first");
    // Set Up opens the port itself now.
    let set_ups = Exclusive::open(&log).expect("Set Up's open refused busy");
    drop(set_ups);
    hear(&mut app, 3);
    close_set_up(&mut app, &ctx);
    assert_eq!(OPEN.load(Ordering::SeqCst), 1, "opened afresh");
    let turns: Vec<String> = (log.lock().unwrap().iter())
        .filter(|l| l.starts_with("turn") || *l == "open" || *l == "close")
        .cloned()
        .collect();
    let f = first.as_str();
    assert_eq!(
        turns,
        ["open", f, "close", "open", "close", "open", f],
        "lent, Set Up's open, then opened afresh and turned back"
    );
    assert!(!app.held_here());
    app.bench.test.stand = None;
    assert_eq!(OPEN.load(Ordering::SeqCst), 0);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// With nothing of a test's holding the stand (a Quick Listen), the
/// Current Position card's turn takes it back to the card's position
/// once Set Up closes, masked, settled from its arrival.
#[test]
fn a_quick_listen_s_stand_turns_back_to_the_card() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let opener = Arc::clone(&log);
    OPENER.with(|o| *o.borrow_mut() = Some(Arc::new(move || Exclusive::open(&opener))));
    let (mut app, _gone) = listening("set-up-card");
    connected(&mut app);
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    assert!(app.stands.setup.is_some());
    hear(&mut app, 3);
    close_set_up(&mut app, &ctx);
    assert!(app.bench.test.card_turn.is_some(), "the card turns it back");
    let to = app.shown_position();
    wait("the card's turn never arrived", || {
        app.follow_card_turn();
        app.bench.test.card_turn.is_none()
    });
    let name = Stop::from(to.core()).short_in(Default::default());
    assert!(
        log.lock().unwrap().contains(&format!("turn {name}")),
        "{:?}",
        log.lock().unwrap()
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}
