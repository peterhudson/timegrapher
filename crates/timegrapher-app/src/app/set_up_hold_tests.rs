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

/// Blocks of `samples` sent as the microphone sends them, a second at a
/// time, each heard and saved as listening takes it, and the test's frame
/// after each.
fn send(
    app: &mut TimegrapherApp,
    tx: &std::sync::mpsc::Sender<Event>,
    frames: &mut u64,
    samples: &[f32],
) {
    let ctx = egui::Context::default();
    for s in samples.chunks(48_000) {
        *frames += s.len() as u64;
        let at = std::time::Duration::from_nanos(*frames * 62_500 / 3);
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: s.to_vec(),
            at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000) + at,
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

/// A stand that turns at once, for [`a_test_whose_stand_set_up_left_not_set_up_stopped`].
struct Turns;

impl Drive for Turns {
    fn turn(&mut self, _to: Stop) -> Result<(), String> {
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
                0 => Ok(Box::new(Turns) as Box<dyn Drive>),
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
