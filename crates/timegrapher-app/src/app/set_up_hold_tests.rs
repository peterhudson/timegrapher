//! Set Up during a take (#3348): Hugh 211's spec and Norm 258's
//! acceptance tests 1, 2, 4 and 7 (tests 3 and 5 are a plan's, in
//! `plan_run_tests.rs`), and the hand-off of the stand's port: a test's
//! stand lends it before Set Up opens, and opens it afresh as Set Up
//! closes, to turn back where the take is held.

use super::*;
use crate::app::e_stop::tests::{hear, heard, listening, open_reads, press_esc, wait, GIVES_UP};
use crate::app::stand_row::tests::sim_stand;
use crate::app::stand_turn::tests::{OPENER, UNREADY};
use crate::app::stand_turn::{Drive, TestStand};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use timegrapher_core::stand::pairing::{FoundStand, StandId};
use timegrapher_core::stand::setup;
use timegrapher_core::stop::Stop;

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

/// `app`'s stands connected and set up.
pub(in crate::app) fn connected(app: &mut TimegrapherApp) {
    app.stands.lister = all_connected;
    app.stands.connected = None;
    app.list_stands();
}

/// Core's Set Up kept something, as Match does (core's
/// `set_up_changed_the_stand_only_where_it_kept_something`): its thread
/// sets the sheet's flag after each step.
pub(in crate::app) fn set_up_kept(app: &TimegrapherApp) {
    let s = app.stands.setup.as_ref().expect("Set Up open");
    s.changed.store(true, Ordering::Relaxed);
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
    assert_eq!(
        app.set_up_refused(0).as_deref(),
        Some("Wait for Set Up to close")
    );
    app.stands.hold.as_mut().unwrap().back = Some(false);
    assert_eq!(
        app.set_up_refused(0).as_deref(),
        Some("Wait for Station 1's stand to turn back")
    );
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
    // Matched again 1° away.
    set_up_kept(&app);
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
    wait("the stand never turned back", || {
        app.set_up_hold_follow(&ctx);
        !app.held_here()
    });
    assert_eq!(app.bench.take.masked, [(pressed, cleared)]);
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

/// One test's stand port: what was done to it, and how many have it
/// open now.
#[derive(Default)]
struct Bus {
    log: Mutex<Vec<String>>,
    open: AtomicUsize,
}

impl Bus {
    fn push(&self, what: impl Into<String>) {
        self.log.lock().unwrap().push(what.into());
    }

    fn open_now(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }
}

/// A stand whose port opens for one at a time, as a TTY or COM port
/// does (Michael 27 on #3348): a second open is refused while one is.
struct Exclusive {
    log: Arc<Bus>,
    /// A first turn that runs until this is set: then it stops part way
    /// (`true`, as an E-STOP stops core's move) or arrives.
    slow: Option<Slowly>,
}

/// A turn that runs until its flag is set, then stops part way or
/// arrives.
type Slowly = (Arc<AtomicBool>, bool);

impl Exclusive {
    fn open(log: &Arc<Bus>) -> Result<Box<dyn Drive>, String> {
        Exclusive::open_slow(log, None)
    }

    fn open_slow(log: &Arc<Bus>, slow: Option<Slowly>) -> Result<Box<dyn Drive>, String> {
        if log.open.fetch_add(1, Ordering::SeqCst) > 0 {
            log.open.fetch_sub(1, Ordering::SeqCst);
            return Err("the port is busy".into());
        }
        log.push("open");
        Ok(Box::new(Exclusive {
            log: Arc::clone(log),
            slow,
        }))
    }
}

/// Stands opened by this test's opener, each open taking the next of
/// `slow` (none once they run out), logged to `log`.
fn exclusive_opener(log: &Arc<Bus>, slow: Vec<Option<Slowly>>) {
    let log = Arc::clone(log);
    let slow = Arc::new(Mutex::new(std::collections::VecDeque::from(slow)));
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let next = slow.lock().unwrap().pop_front().flatten();
            Exclusive::open_slow(&log, next)
        }))
    });
}

/// The opens, closes and turns logged, in order.
fn port_log(log: &Arc<Bus>) -> Vec<String> {
    (log.log.lock().unwrap().iter())
        .filter(|l| l.starts_with("turn") || *l == "open" || *l == "close" || *l == "stopped")
        .cloned()
        .collect()
}

impl Drop for Exclusive {
    fn drop(&mut self) {
        self.log.push("close");
        self.log.open.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Drive for Exclusive {
    fn turn(&mut self, to: Stop) -> Result<(), String> {
        let name = to.short_in(Default::default());
        self.log.push(format!("turn {name}"));
        if let Some((go, stops)) = self.slow.take() {
            let began = std::time::Instant::now();
            while !go.load(Ordering::SeqCst) && began.elapsed() < GIVES_UP {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            if stops {
                self.log.push("stopped");
                return Err("stopped".into());
            }
        }
        Ok(())
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn reading_ends(&mut self) -> Option<timegrapher_core::stand::note::Fault> {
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
    fn details(&mut self) -> Result<timegrapher_core::stand::bench::Details, String> {
        self.log.push("details");
        Ok(timegrapher_core::stand::bench::sim_details())
    }
}

/// Michael 27 on #3348: a test holding its stand's port open lends it
/// before Set Up opens, so Set Up's own open is never refused busy. As
/// Set Up closes, the stand is opened afresh by the one opener and turns
/// back to where the test had it, and only then does the test resume.
#[test]
fn a_tests_stand_lends_its_port_to_set_up_and_turns_back_after() {
    let log = Arc::new(Bus::default());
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
    assert_eq!(log.open_now(), 1);
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    wait("Set Up never opened", || {
        app.set_up_hold_follow(&ctx);
        app.stands.setup.is_some()
    });
    assert_eq!(log.open_now(), 0, "the port was lent first");
    // Set Up opens the port itself now.
    let set_ups = Exclusive::open(&log).expect("Set Up's open refused busy");
    drop(set_ups);
    hear(&mut app, 3);
    close_set_up(&mut app, &ctx);
    assert_eq!(log.open_now(), 1, "opened afresh");
    let turns: Vec<String> = port_log(&log);
    let f = first.as_str();
    assert_eq!(
        turns,
        ["open", f, "close", "open", "close", "open", f],
        "lent, Set Up's open, then opened afresh and turned back"
    );
    assert!(!app.held_here());
    app.bench.test.stand = None;
    assert_eq!(log.open_now(), 0);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Set Up closed and the window not drawn after, as with the screen
/// locked: the listening thread's turns alone take the test's stand back
/// and let the test go on (#3555).
#[test]
fn a_stand_turns_back_after_set_up_with_no_frames() {
    let log = Arc::new(Bus::default());
    exclusive_opener(&log, vec![]);
    let (mut app, _gone) = listening("set-up-no-frames");
    connected(&mut app);
    let first = test_stand_turning(&mut app);
    arrived(&mut app, "the first turn never arrived");
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    set_up_opened(&mut app, &ctx);
    app.stands.setup = None;
    wait("the stand never turned back", || {
        app.pump_bench(0);
        app.stands.hold.is_none()
    });
    let f = first.as_str();
    assert_eq!(port_log(&log), ["open", f, "close", "open", f]);
    assert!(!app.held_here(), "the test goes on");
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// With nothing of a test's holding the stand (a Quick Listen), the
/// Current Position card's turn takes it back to the card's position
/// once Set Up closes, masked, settled from its arrival.
#[test]
fn a_quick_listen_s_stand_turns_back_to_the_card() {
    let log = Arc::new(Bus::default());
    let opener = Arc::clone(&log);
    OPENER.with(|o| *o.borrow_mut() = Some(Arc::new(move || Exclusive::open(&opener))));
    let (mut app, _gone) = listening("set-up-card");
    connected(&mut app);
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    assert!(app.stands.setup.is_some());
    hear(&mut app, 3);
    let to = app.shown_position();
    close_set_up(&mut app, &ctx);
    assert!(!app.held_here() && app.bench.test.card_turn.is_none());
    let name = Stop::from(to.core()).short_in(Default::default());
    assert!(
        log.log.lock().unwrap().contains(&format!("turn {name}")),
        "{:?}",
        log.log.lock().unwrap()
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// A Positions Test (Settle 0.5 s, 60 s each position) whose stand turns
/// to its first position: that turn's log line.
fn test_stand_turning(app: &mut TimegrapherApp) -> String {
    let t = guided::Test::new().timed(0.5, 60.0);
    let first = format!("turn {}", t.this_stop().short_in(Default::default()));
    app.bench.test.guided = Some(t);
    let stand = app.open_test_stand(sim_stand(1), Default::default());
    app.test_stand_turns(stand);
    first
}

/// What listens in one position, Dial Down, with no stand of its own
/// open (#3625).
#[derive(Clone, Copy, Debug, PartialEq)]
enum InOne {
    QuickListen,
    Complication,
    PowerReserve,
}

const IN_ONE: [InOne; 3] = [InOne::QuickListen, InOne::Complication, InOne::PowerReserve];

impl InOne {
    /// Listening, 20 s heard, the stand set up: a test measuring from its
    /// start, settling 0.5 s, 60 s a stretch.
    fn listens(self, tag: &str) -> (TimegrapherApp, impl Drop) {
        let (mut app, gone) = listening(&format!("{tag}-{self:?}"));
        connected(&mut app);
        app.bench.take.position = Position::DialDown;
        match self {
            InOne::QuickListen => {}
            InOne::Complication => {
                let mut t = guided::Test::complication(Position::DialDown).timed(0.5, 60.0);
                assert_eq!(t.tick(5.0), guided::Phase::Settling(0.5));
                assert!(matches!(t.tick(heard(&app)), guided::Phase::Measuring(_)));
                app.bench.test.guided = Some(t);
            }
            InOne::PowerReserve => {
                let t = crate::reserve::Test::new(Position::DialDown, true, String::new(), 0.0);
                app.bench.test.reserve = Some(t);
            }
        }
        (app, gone)
    }

    /// How long after the stand is back the mask runs: a guided test's own
    /// settle, owed back to it; the others settle after the mask.
    fn owed_s(self) -> f64 {
        match self {
            InOne::Complication => 0.5,
            _ => 0.0,
        }
    }

    fn goes_on(self, app: &TimegrapherApp) -> bool {
        app.running()
            && match self {
                InOne::QuickListen => true,
                InOne::Complication => app.guided_running(),
                InOne::PowerReserve => app.reserve_running(),
            }
    }
}

/// The frames that follow until nothing holds the stand.
fn resumes(app: &mut TimegrapherApp, ctx: &egui::Context) {
    wait("held for good", || {
        app.set_up_hold_follow(ctx);
        app.follow_card_turn();
        !app.held_here()
    });
}

/// `n` turns to Dial Down logged.
fn turned_down(log: &Arc<Bus>, n: usize) -> bool {
    let to = format!(
        "turn {}",
        Stop::from(Position::DialDown.core()).short_in(Default::default())
    );
    port_log(log).iter().filter(|l| **l == to).count() == n
}

/// #3625: Set Up closed during a Quick Listen, or a test that opened no
/// stand, turns the stand back to the card's position before anything
/// counts: one mask from the click to its arrival, settled from there,
/// and the test goes on.
#[test]
fn what_listens_in_one_position_turns_back_before_it_goes_on() {
    for kind in IN_ONE {
        let log = Arc::new(Bus::default());
        let back = Arc::new(AtomicBool::new(false));
        exclusive_opener(&log, vec![Some((Arc::clone(&back), false))]);
        let (mut app, _gone) = kind.listens("in-one");
        let ctx = egui::Context::default();
        let pressed = heard(&app);
        set_up_opened(&mut app, &ctx);
        hear(&mut app, 2);
        app.stands.setup = None;
        app.set_up_hold_follow(&ctx);
        wait("it never turned back", || turned_down(&log, 1));
        // Turning: held and settling, and the card says so, its Stop at
        // hand.
        hear(&mut app, 3);
        app.set_up_hold_follow(&ctx);
        app.follow_card_turn();
        assert!(app.held_here() && kind.goes_on(&app), "{kind:?}");
        assert!(app.bench.take.masked.is_empty(), "{kind:?}: resumed early");
        let said = |a: &TimegrapherApp| a.message.as_ref().map(|m| m.0.clone());
        let down = Position::DialDown.name_in(app.position_names);
        let turning = timegrapher_core::plan::words::card_turning(down);
        assert_eq!(said(&app), Some(turning), "{kind:?}");
        let doing = app.stand_doing();
        assert_eq!(
            doing,
            Some(super::super::position_card::StandDoing::Turning)
        );
        let returned = heard(&app);
        back.store(true, Ordering::SeqCst);
        resumes(&mut app, &ctx);
        let to = returned + kind.owed_s();
        assert_eq!(app.bench.take.masked, [(pressed, to)], "{kind:?}");
        let settle = app.bench.session.settles().last().copied().unwrap();
        assert!(settle.0 <= returned && settle.1 > returned, "{settle:?}");
        assert!(kind.goes_on(&app), "{kind:?}");
        assert_eq!(app.shown_position(), Position::DialDown);
        assert!(turned_down(&log, 1) && log.open_now() == 0, "let go");
        assert_eq!(said(&app), None, "{kind:?}");
        OPENER.with(|o| *o.borrow_mut() = None);
    }
}

/// #3625: Esc inside Set Up, Set Up closed, then All Clear: its row says
/// the stand turns back first, and it does before anything counts.
#[test]
fn all_clear_turns_the_watch_back_first_in_one_position() {
    for kind in IN_ONE {
        let log = Arc::new(Bus::default());
        exclusive_opener(&log, Vec::new());
        let (mut app, _gone) = kind.listens("in-one-esc");
        let ctx = egui::Context::default();
        let pressed = heard(&app);
        set_up_opened(&mut app, &ctx);
        press_esc(&mut app);
        app.stands.setup = None;
        app.set_up_hold_follow(&ctx);
        hear(&mut app, 2);
        app.set_up_hold_follow(&ctx);
        app.follow_card_turn();
        assert!(app.held_here() && turned_down(&log, 0), "held");
        let _ = ctx.run(Default::default(), |ctx| app.all_clear_dialog(ctx));
        let row = app.row_words(0).unwrap();
        let down = Position::DialDown.name_in(app.position_names);
        assert_eq!(row.at, format!("Not yet at {down}"));
        let says = match kind {
            InOne::QuickListen => format!("Current Position: turns back to {down}"),
            InOne::Complication => {
                format!("Complication Test: turns back to {down}, then settles")
            }
            InOne::PowerReserve => {
                format!("Power Reserve Test: turns back to {down}, then settles")
            }
        };
        assert_eq!(row.resumes, says);
        app.all_clear();
        assert!(app.held_here(), "{kind:?}: held while it turns back");
        resumes(&mut app, &ctx);
        assert!(turned_down(&log, 1), "{:?}", port_log(&log));
        let to = heard(&app) + kind.owed_s();
        assert_eq!(app.bench.take.masked, [(pressed, to)], "{kind:?}");
        assert!(kind.goes_on(&app), "{kind:?}");
        OPENER.with(|o| *o.borrow_mut() = None);
    }
}

/// #3625: Esc as the card's stand turns back: it stops, the row says where
/// it isn't yet, and All Clear finishes the turn before anything counts.
#[test]
fn esc_as_the_cards_stand_turns_back_waits_for_all_clear() {
    let log = Arc::new(Bus::default());
    let cut = Arc::new(AtomicBool::new(false));
    exclusive_opener(&log, vec![Some((Arc::clone(&cut), true))]);
    let (mut app, _gone) = InOne::PowerReserve.listens("in-one-cut");
    let ctx = egui::Context::default();
    let pressed = heard(&app);
    set_up_opened(&mut app, &ctx);
    app.stands.setup = None;
    app.set_up_hold_follow(&ctx);
    wait("it never turned back", || turned_down(&log, 1));
    press_esc(&mut app);
    cut.store(true, Ordering::SeqCst);
    wait("not read back", || {
        app.set_up_hold_follow(&ctx);
        app.follow_card_turn();
        app.row_words(0).unwrap().known
    });
    hear(&mut app, 2);
    let row = app.row_words(0).unwrap();
    let down = Position::DialDown.name_in(app.position_names);
    assert_eq!(row.at, format!("Not yet at {down}"));
    assert_eq!(
        row.resumes,
        format!("Power Reserve Test: finishes the turn to {down}, then settles")
    );
    assert!(app.held_here() && app.bench.take.masked.is_empty());
    app.all_clear();
    resumes(&mut app, &ctx);
    assert!(turned_down(&log, 2), "{:?}", port_log(&log));
    assert_eq!(app.bench.take.masked, [(pressed, heard(&app))]);
    assert!(app.reserve_running());
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3625: a stand that can't turn the watch back leaves it in no position
/// anyone named, so what listens stops, saying why, and nothing from Set
/// Up's click on counts for the card's position.
#[test]
fn a_stand_that_cant_turn_back_stops_what_listens() {
    let why = "the port is gone";
    for kind in IN_ONE {
        OPENER.with(|o| *o.borrow_mut() = Some(Arc::new(move || Err(why.into()))));
        let (mut app, _gone) = kind.listens("in-one-fails");
        let ctx = egui::Context::default();
        let pressed = heard(&app);
        set_up_opened(&mut app, &ctx);
        hear(&mut app, 2);
        app.stands.setup = None;
        resumes(&mut app, &ctx);
        assert!(!kind.goes_on(&app) && !app.running(), "{kind:?}");
        let said = match kind {
            InOne::QuickListen => "The stand couldn't turn the watch\nThe port is gone.",
            InOne::Complication => {
                "The Complication Test stopped\nThe stand couldn't turn the watch: the port is gone."
            }
            InOne::PowerReserve => {
                "The Power Reserve Test stopped\nThe stand couldn't turn the watch: the port is \
                 gone."
            }
        };
        assert_eq!(app.message.as_ref().unwrap().0, said, "{kind:?}");
        // A test that measured no stretch whole keeps no take at all.
        if kind != InOne::Complication {
            assert_eq!(app.bench.take.masked, [(pressed, heard(&app))], "{kind:?}");
        }
        assert!(app.bench.test.card_turn.is_none());
        OPENER.with(|o| *o.borrow_mut() = None);
    }
}

/// Hugh 211 on #3625: Set Up closed on a stand never set up. Where it sent
/// no servo a move, the watch is where the hand put it: what listens goes
/// on, and the status bar says why the stand turns nothing. Where it sent
/// one, a test stops, and a plain Listen goes on masked, its position not
/// known, until a pick says where the watch is (#3657).
#[test]
fn a_stand_never_set_up_stops_a_test_only_once_set_up_moved_it() {
    use timegrapher_core::plan::words;
    let why = "the stand isn't set up yet";
    for kind in IN_ONE {
        for moved in [false, true] {
            OPENER.with(|o| *o.borrow_mut() = Some(Arc::new(move || Err(why.into()))));
            let (mut app, _gone) = kind.listens(&format!("never-set-up-{moved}"));
            UNREADY.with(|u| u.set(true));
            let ctx = egui::Context::default();
            set_up_opened(&mut app, &ctx);
            let s = app.stands.setup.take().unwrap();
            s.moved.store(moved, Ordering::Relaxed);
            drop(s);
            resumes(&mut app, &ctx);
            let stops = moved && kind != InOne::QuickListen;
            assert_eq!(kind.goes_on(&app), !stops, "{kind:?}");
            // Nobody stopped the run (#3738).
            let ended = app.bench.test.reserve.as_ref().and_then(|t| t.ending);
            let by_stand = timegrapher_core::power_reserve::Ending::TurnBackFailed;
            let is = (stops && kind == InOne::PowerReserve).then_some(by_stand);
            assert_eq!(ended, is, "{kind:?}");
            let said = app.message.as_ref().map(|m| m.0.clone()).unwrap();
            match stops {
                true => assert!(said.contains(&format!("{why}.")), "{kind:?}: {said}"),
                false => assert_eq!(said, words::CARD_NOT_SET_UP, "{kind:?}"),
            }
            UNREADY.with(|u| u.set(false));
            OPENER.with(|o| *o.borrow_mut() = None);
        }
    }
}

/// Hugh 211 on #3657: a plain Listen whose stand Set Up moved and left not
/// set up goes on, masked from Set Up's click with no gap, after an E-STOP
/// inside Set Up too. The card names no position until a pick says where
/// the watch is, and nothing turns.
#[test]
fn a_listen_goes_on_not_known_once_set_up_moved_a_stand_and_left_it_not_set_up() {
    for esc in [false, true] {
        let log = Arc::new(Bus::default());
        exclusive_opener(&log, Vec::new());
        let (mut app, _gone) = InOne::QuickListen.listens(&format!("left-moved-{esc}"));
        let ctx = egui::Context::default();
        let pressed = heard(&app);
        set_up_opened(&mut app, &ctx);
        if esc {
            press_esc(&mut app);
        }
        UNREADY.with(|u| u.set(true));
        let s = app.stands.setup.take().unwrap();
        s.moved.store(true, Ordering::Relaxed);
        drop(s);
        hear(&mut app, 2);
        app.set_up_hold_follow(&ctx);
        if esc {
            assert!(app.held_here(), "not until All Clear");
            app.follow_not_known();
            wait("not read back", || {
                app.e_stop_follow();
                app.row_words(0).unwrap().known
            });
            // The row names no position the card doesn't.
            let row = app.row_words(0).unwrap();
            assert!(app.position_not_known());
            assert_eq!(row.at, crate::app::e_stop::NOT_KNOWN);
            app.all_clear();
        }
        resumes(&mut app, &ctx);
        assert!(app.running() && app.bench.test.card_turn.is_none());
        assert_eq!(app.not_known_open(), Some(heard(&app)), "a gap");
        hear(&mut app, 3);
        app.follow_not_known();
        assert!(app.position_not_known());
        assert_eq!(app.masked_drawn(), [(pressed, heard(&app))]);

        app.pick_position(Position::CrownLeft);
        app.follow_not_known();
        let known = heard(&app);
        hear(&mut app, 3);
        assert!(app.running() && !app.position_not_known());
        assert_eq!(app.shown_position(), Position::CrownLeft);
        assert_eq!(app.masked_drawn(), [(pressed, known)]);
        let turned = port_log(&log).iter().any(|l| l.starts_with("turn "));
        assert!(!turned, "{:?}", port_log(&log));
        UNREADY.with(|u| u.set(false));
        OPENER.with(|o| *o.borrow_mut() = None);
    }
}

/// Hugh 211 on #3625, for a stand set up: Set Up that sent no servo a move
/// and kept nothing turns nothing back, unplugged since or not, and the
/// take goes on in its position. One that kept new zeros without a move
/// turns back by them.
#[test]
fn a_look_into_set_up_that_moved_nothing_lets_what_listens_go_on() {
    use timegrapher_core::plan::words;
    for kind in IN_ONE {
        for (plugged, changed) in [(true, false), (false, false), (true, true)] {
            let log = Arc::new(Bus::default());
            exclusive_opener(&log, Vec::new());
            let (mut app, _gone) = kind.listens(&format!("look-{plugged}-{changed}"));
            app.stand_motion(&app.station().stand.clone().unwrap())
                .set_lost(false);
            let ctx = egui::Context::default();
            set_up_opened(&mut app, &ctx);
            let s = app.stands.setup.take().unwrap();
            s.moved.store(false, Ordering::Relaxed);
            s.changed.store(changed, Ordering::Relaxed);
            drop(s);
            if !plugged {
                app.stands.lister = |_| Vec::new();
            }
            resumes(&mut app, &ctx);
            app.follow_not_known();
            assert!(kind.goes_on(&app), "{kind:?}");
            assert!(turned_down(&log, usize::from(changed)), "{kind:?}");
            assert_eq!(app.shown_position(), Position::DialDown);
            assert!(!app.position_not_known() && app.not_known_open().is_none());
            let said = app.message.as_ref().map(|m| m.0.clone());
            let why = (!plugged).then(|| words::CARD_NOT_CONNECTED.to_string());
            assert_eq!(said, why, "{kind:?}");
            OPENER.with(|o| *o.borrow_mut() = None);
        }
    }
}

/// A cycled run whose stand failed goes on in no named position, so Set Up
/// then turns nothing back for it (#3625).
#[test]
fn a_run_in_no_named_position_is_not_turned_back() {
    let log = Arc::new(Bus::default());
    exclusive_opener(&log, Vec::new());
    let (mut app, _gone) = InOne::PowerReserve.listens("in-none");
    app.bench.test.reserve_stand = Some(crate::app::reserve_cycle::ReserveStand::failed());
    let ctx = egui::Context::default();
    set_up_opened(&mut app, &ctx);
    app.stands.setup = None;
    resumes(&mut app, &ctx);
    assert!(turned_down(&log, 0) && app.reserve_running());
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// All Clear on a stand Set Up had that is now unplugged: its row doesn't
/// offer to listen on in a position the watch isn't in.
#[test]
fn an_unplugged_stand_to_turn_back_says_resume_stops() {
    let log = Arc::new(Bus::default());
    exclusive_opener(&log, Vec::new());
    let (mut app, _gone) = InOne::QuickListen.listens("in-one-unplugged");
    let ctx = egui::Context::default();
    set_up_opened(&mut app, &ctx);
    press_esc(&mut app);
    app.stands.setup = None;
    app.set_up_hold_follow(&ctx);
    open_reads(Some("no such port"));
    crate::app::e_stop::tests::UNPLUGGED.with(|u| u.set(true));
    // Read, then seen to be unplugged.
    for _ in 0..2 {
        let _ = ctx.run(Default::default(), |ctx| app.all_clear_dialog(ctx));
    }
    let row = app.row_words(0).unwrap();
    crate::app::e_stop::tests::UNPLUGGED.with(|u| u.set(false));
    assert_eq!(row.resumes, crate::app::e_stop::LET_GO_BACK);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Until the test's stand has arrived where it was sent.
fn arrived(app: &mut TimegrapherApp, what: &str) {
    wait(what, || {
        app.follow_stand();
        !app.bench.test.guided.as_ref().unwrap().stand_moving
    });
}

/// Set Up… pressed on station 0, and the frames until it opens.
fn set_up_opened(app: &mut TimegrapherApp, ctx: &egui::Context) {
    set_up(app, ctx);
    wait("Set Up never opened", || {
        app.set_up_hold_follow(ctx);
        app.stands.setup.is_some()
    });
}

/// Vernon 388 on #3351: Esc inside Set Up, then All Clear while Set Up is
/// still open. Set Up still holds the stand: no mask ends, nothing
/// resumes, until Set Up closes; then one span, from Set Up's click.
#[test]
fn all_clear_with_set_up_still_open_waits_for_it_to_close() {
    open_reads(None);
    let (mut app, _gone) = listening("set-up-all-clear-open");
    connected(&mut app);
    let ctx = egui::Context::default();
    let pressed = heard(&app);
    set_up(&mut app, &ctx);
    hear(&mut app, 5);
    press_esc(&mut app);
    hear(&mut app, 5);
    app.all_clear();
    assert!(app.e_stop.is_none(), "the E-STOP is cleared");
    assert!(
        app.set_up_holds(0) && app.held_here(),
        "Set Up still holds it"
    );
    assert_eq!(app.bench.test.e_stop_from, Some(pressed), "the span open");
    assert_eq!(app.bench.take.masked, []);
    hear(&mut app, 5);
    let closed = heard(&app);
    close_set_up(&mut app, &ctx);
    assert!(!app.held_here());
    let masked = &app.bench.take.masked;
    assert!(
        masked.len() == 1 && masked[0].0 == pressed && masked[0].1 >= closed,
        "one span, from the click to the resume: {masked:?}"
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 388 on #3351: Set Up opened while the test's stand is part way
/// through a turn. The turn stops, the port is lent; as Set Up closes the
/// stand is opened afresh and finishes the turn, and arrives.
#[test]
fn a_stand_lent_part_way_through_a_turn_finishes_it_after_set_up() {
    let log = Arc::new(Bus::default());
    let go = Arc::new(AtomicBool::new(false));
    exclusive_opener(&log, vec![Some((Arc::clone(&go), true))]);
    let (mut app, _gone) = listening("set-up-mid-turn");
    connected(&mut app);
    let first = test_stand_turning(&mut app);
    wait("the first turn never started", || {
        port_log(&log).contains(&first)
    });
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    // The hold stops core's move part way.
    go.store(true, Ordering::SeqCst);
    wait("Set Up never opened", || {
        app.set_up_hold_follow(&ctx);
        app.stands.setup.is_some()
    });
    assert_eq!(log.open_now(), 0, "lent");
    close_set_up(&mut app, &ctx);
    arrived(&mut app, "the turn never finished");
    let f = first.as_str();
    assert_eq!(
        port_log(&log),
        ["open", f, "stopped", "close", "open", f],
        "opened afresh, then the turn finished"
    );
    let t = app.bench.test.guided.as_ref().unwrap();
    assert_eq!(t.stand_fault, None);
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 388 on #3351: a test's stand opened while Set Up holds its
/// station (a plan's next step, say) opens no port until Set Up closes:
/// Set Up's own open isn't refused, and the turn comes after the close.
#[test]
fn a_stand_opened_while_set_up_holds_waits_for_it_to_close() {
    let log = Arc::new(Bus::default());
    exclusive_opener(&log, Vec::new());
    let (mut app, _gone) = listening("set-up-opened-meanwhile");
    connected(&mut app);
    let ctx = egui::Context::default();
    set_up_opened(&mut app, &ctx);
    let set_ups = Exclusive::open(&log).expect("Set Up's open");
    let first = test_stand_turning(&mut app);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(log.open_now(), 1, "only Set Up has the port");
    assert_eq!(port_log(&log), ["open"]);
    drop(set_ups);
    close_set_up(&mut app, &ctx);
    arrived(&mut app, "the turn never came");
    assert_eq!(port_log(&log), ["open", "close", "open", first.as_str()]);
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 388 on #3351: Esc inside Set Up with a test's stand lent, Set
/// Up closed, then All Clear. The stand is opened afresh and turns back
/// first; the mask ends at the settle after it arrives, not at the press.
#[test]
fn all_clear_after_esc_in_set_up_turns_the_lent_stand_back_first() {
    let log = Arc::new(Bus::default());
    let back = Arc::new(AtomicBool::new(false));
    exclusive_opener(&log, vec![None, Some((Arc::clone(&back), false))]);
    let (mut app, _gone) = listening("set-up-esc-all-clear");
    connected(&mut app);
    let first = test_stand_turning(&mut app);
    arrived(&mut app, "the first turn never arrived");
    let ctx = egui::Context::default();
    let pressed = heard(&app);
    set_up_opened(&mut app, &ctx);
    press_esc(&mut app);
    hear(&mut app, 3);
    app.stands.setup = None;
    app.set_up_hold_follow(&ctx);
    assert!(
        app.stands.hold.is_none() && app.held_here(),
        "held to All Clear"
    );
    assert_eq!(log.open_now(), 0, "still lent");
    app.all_clear();
    assert!(app.held_here(), "held while it turns back");
    hear(&mut app, 4);
    app.set_up_hold_follow(&ctx);
    assert!(app.stands.hold.is_some(), "still turning back");
    let returned = heard(&app);
    back.store(true, Ordering::SeqCst);
    wait("the stand never turned back", || {
        app.set_up_hold_follow(&ctx);
        app.stands.hold.is_none()
    });
    assert!(!app.held_here());
    let f = first.as_str();
    assert_eq!(port_log(&log), ["open", f, "close", "open", f]);
    assert_eq!(app.bench.take.masked, [(pressed, returned + 0.5)]);
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 416: Esc while a test's stand turns back after Set Up closed,
/// or after an All Clear, then All Clear: it finishes the turn back and
/// only then resumes, the whole stretch one mask. Nothing resumes while
/// the E-STOP holds it, and it isn't held for good.
#[test]
fn esc_as_the_stand_turns_back_waits_for_all_clear_and_finishes() {
    for after_all_clear in [false, true] {
        let log = Arc::new(Bus::default());
        let cut = Arc::new(AtomicBool::new(false));
        // The turn there; the turn back, which Esc cuts; then the turn
        // back again, on the same port.
        exclusive_opener(&log, vec![None, Some((Arc::clone(&cut), true))]);
        let (mut app, _gone) = listening("set-up-esc-turning-back");
        connected(&mut app);
        let first = test_stand_turning(&mut app);
        arrived(&mut app, "the first turn never arrived");
        let ctx = egui::Context::default();
        let pressed = heard(&app);
        set_up_opened(&mut app, &ctx);
        if after_all_clear {
            press_esc(&mut app);
        }
        hear(&mut app, 2);
        app.stands.setup = None;
        app.set_up_hold_follow(&ctx);
        if after_all_clear {
            app.all_clear();
        }
        let turns = |n: usize| port_log(&log).iter().filter(|l| **l == first).count() == n;
        wait("it never turned back", || turns(2));
        press_esc(&mut app);
        cut.store(true, Ordering::SeqCst);
        wait("the turn back went on", || {
            port_log(&log).last().is_some_and(|l| l == "stopped")
        });
        hear(&mut app, 3);
        for _ in 0..20 {
            app.set_up_hold_follow(&ctx);
            app.follow_stand();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(turns(2) && app.held_here(), "held until All Clear");
        assert_eq!(app.bench.take.masked, [], "nothing resumed");
        let row = app.row_words(0).unwrap();
        let name = guided::Test::new().this_stop().words_in(app.position_names);
        assert_eq!(row.at, format!("Not yet at {name}"));
        assert!(row.known, "read back by its bench");
        app.all_clear();
        assert!(app.held_here(), "held while it turns back");
        wait("held for good after All Clear", || {
            app.set_up_hold_follow(&ctx);
            app.follow_stand();
            !app.held_here()
        });
        assert!(turns(3), "the turn back finished: {:?}", port_log(&log));
        assert_eq!(app.bench.take.masked, [(pressed, heard(&app) + 0.5)]);
        app.bench.test.stand = None;
        OPENER.with(|o| *o.borrow_mut() = None);
    }
}

/// Vernon 416: Esc just as the stand has turned back, before the frame
/// that resumes it: nothing resumes until All Clear, and then at once.
#[test]
fn esc_as_the_stand_has_turned_back_waits_for_all_clear() {
    let log = Arc::new(Bus::default());
    let back = Arc::new(AtomicBool::new(false));
    exclusive_opener(&log, vec![None, Some((Arc::clone(&back), false))]);
    let (mut app, _gone) = listening("set-up-esc-turned-back");
    connected(&mut app);
    test_stand_turning(&mut app);
    arrived(&mut app, "the first turn never arrived");
    let ctx = egui::Context::default();
    let pressed = heard(&app);
    set_up_opened(&mut app, &ctx);
    app.stands.setup = None;
    app.set_up_hold_follow(&ctx);
    assert!(app.stands.hold.is_some(), "turning back");
    back.store(true, Ordering::SeqCst);
    wait("it never turned back", || {
        !app.bench_stands().iter().any(|s| s.returning())
    });
    press_esc(&mut app);
    hear(&mut app, 2);
    app.set_up_hold_follow(&ctx);
    assert_eq!(app.bench.take.masked, [], "resumed while held");
    app.all_clear();
    app.set_up_hold_follow(&ctx);
    assert!(!app.held_here());
    assert_eq!(app.bench.take.masked, [(pressed, heard(&app) + 0.5)]);
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Two stations' stands, each lent to Set Up under one E-STOP, then
/// cleared together: each measurement stays held, its mask open, until
/// its own stand has turned back, whichever is back first.
#[test]
fn two_stands_cleared_together_each_wait_for_their_own_turn_back() {
    for first_back in [0, 1] {
        let logs = [Arc::new(Bus::default()), Arc::new(Bus::default())];
        let back = [(); 2].map(|()| Arc::new(AtomicBool::new(false)));
        let (mut app, _gone) = listening("set-up-two-lent");
        let (mut other, _other_gone) = listening("set-up-two-lent-other");
        other.bench.station = 1;
        app.stations.push(crate::settings::Station::named(2));
        app.stations[1].stand = Some(sim_stand(2));
        app.hidden.push(std::mem::replace(
            &mut other.bench,
            TimegrapherApp::with_devices(Vec::new(), None).bench,
        ));
        connected(&mut app);
        for b in 0..2 {
            // Each bench's stand keeps the opener it was opened with.
            let slow = vec![None, Some((Arc::clone(&back[b]), false))];
            exclusive_opener(&logs[b], slow);
            app.with_bench(b, |a| {
                test_stand_turning(a);
                arrived(a, "the first turn never arrived");
            });
        }
        open_reads(None);
        let ctx = egui::Context::default();
        press_esc(&mut app);
        for i in 0..2 {
            app.set_up_held_stand(&ctx, i);
            wait("Set Up never opened", || {
                app.set_up_hold_follow(&ctx);
                app.stands.setup.is_some()
            });
            app.stands.setup = None;
            app.set_up_hold_follow(&ctx);
        }
        app.all_clear();
        let held = |a: &mut TimegrapherApp, b: usize| {
            for _ in 0..20 {
                a.set_up_hold_follow(&ctx);
                for b in 0..2 {
                    a.with_bench(b, |a| a.follow_stand());
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            a.with_bench(b, |a| (a.held_here(), a.bench.take.masked.len()))
        };
        for (b, log) in logs.iter().enumerate() {
            wait("a stand never turned back", || port_log(log).len() == 5);
            assert_eq!(
                held(&mut app, b),
                Some((true, 0)),
                "station {b} still turns"
            );
        }
        let last = 1 - first_back;
        back[first_back].store(true, Ordering::SeqCst);
        wait("the first back never resumed", || {
            held(&mut app, first_back) == Some((false, 1))
        });
        assert_eq!(
            held(&mut app, last),
            Some((true, 0)),
            "resumed with the other"
        );
        back[last].store(true, Ordering::SeqCst);
        wait("the last never resumed", || {
            held(&mut app, last) == Some((false, 1))
        });
        for b in 0..2 {
            app.with_bench(b, |a| a.bench.test.stand = None);
        }
        OPENER.with(|o| *o.borrow_mut() = None);
    }
}

/// Vernon 416: two stands, each lent to Set Up under one E-STOP and
/// cleared together, Esc pressed as both turn back, then only one
/// cleared. The other's Set Up… opens though the first still turns back,
/// whichever it is; the first resumes by itself meanwhile, and the other
/// at its own All Clear. No station goes, and no other Set Up opens,
/// while a stand turns back.
#[test]
fn a_held_stand_can_be_set_up_while_another_turns_back() {
    for first in [0, 1] {
        let last = 1 - first;
        let logs = [Arc::new(Bus::default()), Arc::new(Bus::default())];
        let cut = [(); 2].map(|()| Arc::new(AtomicBool::new(false)));
        let (mut app, _gone) = listening("set-up-one-cleared");
        let (mut other, _other_gone) = listening("set-up-one-cleared-other");
        other.bench.station = 1;
        app.stations.push(crate::settings::Station::named(2));
        app.stations[1].stand = Some(sim_stand(2));
        app.hidden.push(std::mem::replace(
            &mut other.bench,
            TimegrapherApp::with_devices(Vec::new(), None).bench,
        ));
        connected(&mut app);
        for b in 0..2 {
            // There; then the turn back, which Esc cuts.
            exclusive_opener(&logs[b], vec![None, Some((Arc::clone(&cut[b]), true))]);
            app.with_bench(b, |a| {
                test_stand_turning(a);
                arrived(a, "the first turn never arrived");
            });
        }
        open_reads(None);
        let ctx = egui::Context::default();
        let set_up_opens = |app: &mut TimegrapherApp, i: usize| {
            app.set_up_held_stand(&ctx, i);
            wait("Set Up never opened", || {
                app.set_up_hold_follow(&ctx);
                app.stands.setup.is_some()
            });
        };
        let follow = |app: &mut TimegrapherApp| {
            app.set_up_hold_follow(&ctx);
            for b in 0..2 {
                app.with_bench(b, |a| a.follow_stand());
            }
        };
        press_esc(&mut app);
        for i in 0..2 {
            set_up_opens(&mut app, i);
            app.stands.setup = None;
            app.set_up_hold_follow(&ctx);
        }
        app.all_clear();
        for log in &logs {
            wait("a stand never turned back", || port_log(log).len() == 5);
        }
        press_esc(&mut app);
        for (cut, log) in cut.iter().zip(&logs) {
            cut.store(true, Ordering::SeqCst);
            wait("a turn back went on", || {
                port_log(log).last().is_some_and(|l| l == "stopped")
            });
        }
        // Only the first is cleared: it turns back again.
        app.e_stop.as_mut().unwrap().rows[last].tick = false;
        app.all_clear();
        assert!(app.e_stop_holds(last) && !app.e_stop_holds(first));
        assert!(app.set_up_turns_back(first), "it turns back again");
        set_up_opens(&mut app, last);
        // Not held, its held stretch masked: its measurement goes on.
        let resumed = |a: &mut TimegrapherApp, b| {
            a.with_bench(b, |a| !a.held_here() && a.bench.take.masked.len() == 1) == Some(true)
        };
        wait("the first never resumed", || {
            follow(&mut app);
            resumed(&mut app, first)
        });
        assert!(app.stands.setup.is_some(), "Set Up stays open");
        app.stands.setup = None;
        app.set_up_hold_follow(&ctx);
        app.e_stop.as_mut().unwrap().rows[0].tick = true;
        app.all_clear();
        assert!(app.e_stop.is_none());
        wait("the last never resumed", || {
            follow(&mut app);
            resumed(&mut app, last)
        });
        for b in 0..2 {
            app.with_bench(b, |a| a.bench.test.stand = None);
        }
        OPENER.with(|o| *o.borrow_mut() = None);
    }
}

/// Vernon 416: Esc as a stand turns back beside another, its Set Up
/// opened again, then All Clear while Set Up is open: Set Up has its
/// port, so nothing opens or turns it until Set Up closes.
#[test]
fn all_clear_leaves_a_stand_set_up_again_alone() {
    let log = Arc::new(Bus::default());
    let cut = Arc::new(AtomicBool::new(false));
    exclusive_opener(&log, vec![None, Some((Arc::clone(&cut), true))]);
    let (mut app, _gone) = listening("set-up-again-all-clear");
    connected(&mut app);
    test_stand_turning(&mut app);
    arrived(&mut app, "the first turn never arrived");
    let ctx = egui::Context::default();
    set_up_opened(&mut app, &ctx);
    app.stands.setup = None;
    app.set_up_hold_follow(&ctx);
    wait("it never turned back", || port_log(&log).len() == 5);
    // Beside another stand's hold, as when two are cleared together.
    let turning = app.stands.hold.take().expect("turning back");
    app.stands.backs.push(turning);
    press_esc(&mut app);
    cut.store(true, Ordering::SeqCst);
    wait("the turn back went on", || {
        port_log(&log).last().is_some_and(|l| l == "stopped")
    });
    app.set_up_held_stand(&ctx, 0);
    wait("Set Up never opened", || {
        app.set_up_hold_follow(&ctx);
        app.stands.setup.is_some()
    });
    let lent = port_log(&log);
    app.all_clear();
    for _ in 0..50 {
        app.set_up_hold_follow(&ctx);
        app.follow_stand();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(port_log(&log), lent, "Set Up has the port");
    assert!(app.held_here(), "held until Set Up closes");
    close_set_up(&mut app, &ctx);
    assert!(!app.held_here());
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3420: no station goes while Set Up holds a stand, or while one turns
/// back after it, kept by its station's place; nor does another Set Up
/// open. And the held span opens for one turning back beside another.
#[test]
fn a_stand_set_up_holds_or_turns_back_keeps_every_station() {
    open_reads(None);
    let (mut app, _gone) = listening("set-up-keeps-stations");
    app.stations.push(crate::settings::Station::named(2));
    connected(&mut app);
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    app.stands.setup = None;
    let kept = |app: &mut TimegrapherApp, why: &str| {
        assert_eq!(app.remove_refused().as_deref(), Some(why));
        assert_eq!(app.set_up_refused(0).as_deref(), Some(why));
        app.remove_station(1);
        assert_eq!(app.stations.len(), 2, "{why}");
    };
    kept(&mut app, "Wait for Set Up to close");
    let mut h = app.stands.hold.take().unwrap();
    h.back = Some(false);
    app.stands.backs.push(h);
    kept(&mut app, "Wait for Station 1's stand to turn back");
    // Listening began again meanwhile.
    app.bench.test.e_stop_from = None;
    app.e_stop_if_pressed();
    assert!(app.bench.test.e_stop_from.is_some(), "the held span");
    app.stands.backs.clear();
    app.remove_station(1);
    assert_eq!(app.stations.len(), 1);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 388 on #3351: Set Up closed while its thread still has its end
/// of the changed flag (finishing its last move, its port still open):
/// the stand isn't released or opened again until that thread has ended.
#[test]
fn the_stand_reopens_only_once_set_up_s_thread_has_ended() {
    let log = Arc::new(Bus::default());
    exclusive_opener(&log, Vec::new());
    let (mut app, _gone) = listening("set-up-thread-ends");
    connected(&mut app);
    test_stand_turning(&mut app);
    arrived(&mut app, "the first turn never arrived");
    let ctx = egui::Context::default();
    set_up_opened(&mut app, &ctx);
    let thread = Arc::clone(&app.stands.setup.as_ref().unwrap().changed);
    let set_ups = Exclusive::open(&log).expect("Set Up's open");
    app.stands.setup = None;
    for _ in 0..20 {
        app.set_up_hold_follow(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(app.stands.hold.is_some() && app.held_here(), "still held");
    assert_eq!(log.open_now(), 1, "only Set Up's port");
    assert!(app.bench.test.stand.as_ref().unwrap().lent(), "still lent");
    drop(set_ups);
    drop(thread);
    close_set_up(&mut app, &ctx);
    assert_eq!(log.open_now(), 1, "opened afresh");
    assert!(!app.held_here());
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Blocks of `samples` sent as the microphone sends them, a second at a
/// time, each heard and saved as listening takes it, and the test's frame
/// after each.
fn send(
    app: &mut TimegrapherApp,
    tx: &std::sync::mpsc::Sender<Event>,
    frames: &mut u64,
    samples: &[f32],
) {
    // An hour on, so however slow the machine no sound is late (#3710).
    static START: std::sync::OnceLock<std::time::SystemTime> = std::sync::OnceLock::new();
    let hour = std::time::Duration::from_secs(3600);
    let start = *START.get_or_init(|| std::time::SystemTime::now() + hour);
    let ctx = egui::Context::default();
    for s in samples.chunks(48_000) {
        *frames += s.len() as u64;
        let at = std::time::Duration::from_nanos(*frames * 62_500 / 3);
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: s.to_vec(),
            at: start + at,
        }))
        .unwrap();
        let want = *frames as f64 / 48_000.0;
        let t = std::time::Instant::now();
        while heard(app) < want - 1e-6 && t.elapsed().as_secs() < 30 {
            app.poll();
        }
        app.guided_tick(&ctx);
    }
}

/// `secs` of a watch at `rate` s/d.
fn watch(secs: f64, rate: f64) -> Vec<f32> {
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        duration_s: secs,
        rate_s_per_day: rate,
        ..Default::default()
    };
    generate(&cfg, |_| 280.0, |_| 0.0).samples
}

/// Norm 258 test 6 (on #3351): a Positions Test's Dial Down held part way
/// by a Set Up that changed the stand. Its mask reaches back over sound
/// the live engine already read, to where Dial Down began to be measured.
/// The take saved and opened again has the same mask and the same
/// figures for each position as live had; and Dial Down's figures are
/// those of the sound after the settle alone: the watch ran 30 s/d fast
/// before Set Up and on time after, and Dial Down reads on time.
#[test]
fn a_take_held_by_a_set_up_that_changed_the_stand_reads_the_same_opened() {
    open_reads(None);
    let base = std::env::temp_dir().join(format!("otg-set-up-saved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = crate::app::tests::synthetic(0.0, 0.0);
    app.bench.take.bph = Some(28_800);
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let tx = crate::app::tests::queued_capture(&mut app, &base);
    app.bench.test.guided = Some(guided::Test::new().timed(2.0, 20.0));
    app.bench.test.guided_measure_s = 20.0;
    app.bench.session.set_settle_s(2.0);
    app.bench.session.set_state(session::State::Listening);
    let mut frames = 0u64;
    // Dial Up: settled to 2 s, measured to 22 s; Next at 25 s.
    send(&mut app, &tx, &mut frames, &watch(25.0, 30.0));
    app.apply_guided_action(guided::Action::Next, heard(&app));
    // Dial Down measured from 27 s; Set Up at 33 s.
    send(&mut app, &tx, &mut frames, &watch(8.0, 30.0));
    app.stations[0].stand = Some(sim_stand(1));
    connected(&mut app);
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    assert!(app.set_up_holds(0), "held for Set Up");
    set_up_kept(&app);
    let after = watch(29.0, 0.0);
    send(&mut app, &tx, &mut frames, &after[..4 * 48_000]);
    app.stands.setup = None;
    wait("the stand never turned back", || {
        app.set_up_hold_follow(&ctx);
        app.follow_card_turn();
        app.stands.hold.is_none() && app.bench.test.card_turn.is_none()
    });
    send(&mut app, &tx, &mut frames, &after[4 * 48_000..]);
    app.stop_test();
    let masked = app.bench.take.masked.clone();
    assert_eq!(masked.len(), 1, "{masked:?}");
    assert!(
        (masked[0].0 - 27.0).abs() < 0.05 && masked[0].1 > 37.0,
        "from where Dial Down began to be measured: {masked:?}"
    );
    let live = app.free_table(&ctx).expect("a live table");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.bench.session.set_settle_s(2.0);
    again.start_batch(&saved);
    let t = std::time::Instant::now();
    while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(again.bench.take.masked, masked, "the mask, opened");
    let opened = again.free_table(&ctx).expect("an opened table");
    let row = |t: &guided::FreeTable, label: &str| {
        let r = t.rows.iter().find(|r| r.0 == label).expect(label);
        match r.2 {
            guided::FreeCell::Read(Some(rate), Some(amp), _) => (r.1, rate, amp),
            ref c => panic!("{label}: {c:?}"),
        }
    };
    for label in ["Dial Up (DU)", "Dial Down (DD)"] {
        let (l, o) = (row(&live, label), row(&opened, label));
        // Rate and amplitude read again from the saved sound; the time
        // in each, which the table counts from the marks, isn't compared.
        assert!(
            (l.1 - o.1).abs() < 0.05 && (l.2 - o.2).abs() < 1.0,
            "{label}: live {l:?}, opened {o:?}"
        );
        eprintln!("{label}: live {l:?}, opened {o:?}");
    }
    assert!((row(&live, "Dial Up (DU)").1 - 30.0).abs() < 1.0);
    let dd = row(&live, "Dial Down (DD)");
    assert!(dd.1.abs() < 1.0, "only the sound after the settle: {dd:?}");
    drop(tx);
    OPENER.with(|o| *o.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&base);
}

/// A stand that turns at once, for [`a_test_whose_stand_set_up_left_not_set_up_stopped`];
/// one that refuses every reading's start, when `refuses`.
struct Turns {
    refuses: bool,
}

/// Why [`Turns`] refuses a reading's start, as core words it.
const NOT_THERE: &str = "the stand's tilt servo is at +2.5°, more than 2° from 0° where this \
                         position holds it, so no reading starts";

impl Drive for Turns {
    fn turn(&mut self, _to: Stop) -> Result<(), String> {
        Ok(())
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        match self.refuses {
            true => Err(NOT_THERE.into()),
            false => Ok(()),
        }
    }
    fn reading_ends(&mut self) -> Option<timegrapher_core::stand::note::Fault> {
        None
    }
    fn confirmed(&self) -> bool {
        true
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        Ok(setup::rest_pose())
    }
    fn confirm(&mut self) {}
}

/// Hugh 211 on #3357 (Walter 278's walk of #3351): Which Motor answered
/// another way and Set Up closed at Match leaves the stand not set up, so
/// the Positions Test it held part way through its first position stops
/// by the stand-failed rule, keeping nothing. Part of a position was
/// measured, so it says it stopped, not that it stopped before it began.
/// (One that measured nothing still says "before it began":
/// `stand_turn_tests::a_reading_the_stand_refuses_to_start_keeps_nothing`.)
#[test]
fn a_test_whose_stand_set_up_left_not_set_up_stopped() {
    let why = "the stand isn't set up yet: Set Up gives both its servos their zeros and limits";
    let opens = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&opens);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            match counted.fetch_add(1, Ordering::SeqCst) {
                0 => Ok(Box::new(Turns { refuses: false }) as Box<dyn Drive>),
                _ => Err(why.into()),
            }
        }))
    });
    let (mut app, _gone) = listening("set-up-not-set-up");
    connected(&mut app);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 60.0));
    let stand = TestStand::open(sim_stand(1), app.position_names, Default::default());
    app.test_stand_turns(stand);
    wait("the first turn never arrived", || {
        app.follow_stand();
        !app.bench.test.guided.as_ref().unwrap().stand_moving
    });
    hear(&mut app, 3);
    app.follow_stand();
    let now = heard(&app);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(
        matches!(t.tick(now), guided::Phase::Measuring(s) if s > 1.0),
        "measuring its first position"
    );
    assert!(t.stretches().is_empty() && t.measured_any());
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    wait("Set Up never opened", || {
        app.set_up_hold_follow(&ctx);
        app.stands.setup.is_some()
    });
    hear(&mut app, 2);
    app.stands.setup = None;
    wait("the test never stopped", || {
        app.set_up_hold_follow(&ctx);
        app.follow_stand();
        app.bench.test.guided.is_none()
    });
    assert_eq!(
        app.message.as_ref().map(|m| m.0.clone()),
        Some(format!(
            "The Positions Test stopped\nThe stand couldn't turn the watch: {why}."
        ))
    );
    assert!(
        opens.load(Ordering::SeqCst) >= 2,
        "opened afresh at the close"
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// The Stand pane's Details (#3342) of a stand still lent after Set Up
/// closed under the E-STOP: its port is free, so the read opens it just
/// for that and closes it, never "Set Up has it".
#[test]
fn details_of_a_stand_lent_under_the_e_stop_open_it_for_the_read() {
    let log = Arc::new(Bus::default());
    exclusive_opener(&log, Vec::new());
    let (mut app, _gone) = listening("set-up-lent-details");
    connected(&mut app);
    test_stand_turning(&mut app);
    arrived(&mut app, "the first turn never arrived");
    let ctx = egui::Context::default();
    set_up_opened(&mut app, &ctx);
    press_esc(&mut app);
    app.stands.setup = None;
    app.set_up_hold_follow(&ctx);
    let stand = app.bench.test.stand.as_mut().unwrap();
    assert!(stand.lent(), "still lent until All Clear");
    assert!(stand.ask_details());
    let mut got = None;
    wait("no Details came", || {
        got = app.bench.test.stand.as_mut().unwrap().take_details();
        got.is_some()
    });
    assert!(got.unwrap().is_ok());
    assert_eq!(log.open_now(), 0, "closed again after the read");
    assert_eq!(&port_log(&log)[2..], ["close", "open", "close"]);
    app.bench.test.stand = None;
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Hugh 211 on #3386: the first position measures about 2.5 s, a Set Up
/// that changed the stand gives that time up (it measures again from the
/// settle), and then the stand refuses the reading's start. Time was
/// measured, so the test says it stopped, not that it stopped before it
/// began, though nothing is kept.
#[test]
fn a_test_measured_then_given_up_then_refused_stopped() {
    let opens = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&opens);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            let refuses = counted.fetch_add(1, Ordering::SeqCst) > 0;
            Ok(Box::new(Turns { refuses }) as Box<dyn Drive>)
        }))
    });
    let (mut app, _gone) = listening("set-up-given-up-refused");
    connected(&mut app);
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 60.0));
    let stand = TestStand::open(sim_stand(1), app.position_names, Default::default());
    app.test_stand_turns(stand);
    wait("the first turn never arrived", || {
        app.follow_stand();
        !app.bench.test.guided.as_ref().unwrap().stand_moving
    });
    hear(&mut app, 3);
    app.follow_stand();
    let now = heard(&app);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(
        matches!(t.tick(now), guided::Phase::Measuring(s) if s > 1.0),
        "measuring its first position"
    );
    let ctx = egui::Context::default();
    set_up(&mut app, &ctx);
    wait("Set Up never opened", || {
        app.set_up_hold_follow(&ctx);
        app.stands.setup.is_some()
    });
    // Matched again 1° away: the time measured is given up.
    set_up_kept(&app);
    hear(&mut app, 2);
    app.stands.setup = None;
    let mut heard_s = 0;
    wait("the test never stopped", || {
        if heard_s < 20 {
            hear(&mut app, 1);
            heard_s += 1;
        }
        app.set_up_hold_follow(&ctx);
        app.follow_stand();
        app.bench.test.guided.is_none()
    });
    assert_eq!(
        app.message.as_ref().map(|m| m.0.clone()),
        Some(format!(
            "The Positions Test stopped\nThe stand couldn't turn the watch: {NOT_THERE}."
        ))
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 416 on #3587: a stand turning back, alone or beside another's
/// Set Up, keeps its closed Set Up's flag, and quitting waits for neither.
#[test]
fn quitting_waits_for_no_stand_turning_back() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut turning_back = |station| {
        let changed = Arc::new(AtomicBool::new(true));
        app.stands.set_ups.push(Arc::downgrade(&changed));
        SetUpHold {
            station,
            opening: None,
            changed: Some(changed),
            moved: None,
            back: Some(false),
        }
    };
    let (alone, beside) = (turning_back(0), turning_back(1));
    app.stands.hold = Some(alone);
    app.stands.backs.push(beside);
    let ending = app.stop_stands_to_quit();
    let waits: Vec<usize> = ending.iter().map(|f| f.strong_count()).collect();
    assert_eq!(waits, [0, 0]);
}
