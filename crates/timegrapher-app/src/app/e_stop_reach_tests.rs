//! The E-STOP reaches every stand, and All Clear is always reachable:
//! a stand whose station's menu says No Stand, one on a hidden bench, the
//! one Find Pairs moves, and Set Up waiting to open all stop (#3416,
//! #3417); a stand not plugged in can be let go (#3444); one still being
//! read back can't be ticked, and only the last press's read counts
//! (#3419); no station goes while a stand is held (#3420); and a test
//! begun while held says the turn it will make (#3458).

use super::tests::{open_reads, press_esc, wait, UNPLUGGED};
use super::*;
use crate::app::set_up_hold::tests::connected;
use crate::app::stand_find::tests::{finish, on, three};
use crate::app::stand_find::{Finds, Heard, Mic};
use crate::app::stand_pairing::State;
use crate::app::stand_row::tests::{click_last, sim_stand, two_found};
use crate::app::stand_row::HELD_FIRST;
use crate::app::stand_turn::tests::OPENER;
use crate::app::stand_turn::Drive;
use crate::app::tests::{painted_text, screen, themed};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use timegrapher_core::stand::note::Fault;
use timegrapher_core::stand::setup;
use timegrapher_core::stop::Stop;

/// What one read-back gives.
type OneRead = Result<(), String>;

/// A stand in a test that turns until `stop` is set, as a long move
/// core's stop ends part way. Its `n`th read-back waits for
/// `reads[n - 1]`, where there is one, and gives it.
#[derive(Clone, Default)]
struct Stand {
    stop: Arc<AtomicBool>,
    log: Arc<Mutex<Vec<String>>>,
    reads: Arc<Mutex<Vec<Option<OneRead>>>>,
}

impl Stand {
    fn log(&self, what: &str) {
        self.log.lock().unwrap().push(what.into());
    }
    fn logged(&self, what: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|l| *l == what)
            .count()
    }
    /// The stand as the app opens it, the test's bench holding it.
    fn opened(&self) -> TestStand {
        let s = self.clone();
        TestStand::with(Arc::clone(&self.stop), Default::default(), move || {
            Ok(Box::new(s))
        })
    }
}

impl Drive for Stand {
    fn turn(&mut self, _: Stop) -> Result<(), String> {
        self.log("turn");
        let began = Instant::now();
        while !self.stop.load(Ordering::SeqCst) {
            if began.elapsed() > Duration::from_secs(20) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.log("stopped");
        Err("stopped".into())
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn reading_ends(&mut self) -> Option<Fault> {
        None
    }
    fn confirmed(&self) -> bool {
        true
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        self.log("read");
        let n = self.logged("read") - 1;
        let began = Instant::now();
        let read = loop {
            if began.elapsed() > Duration::from_secs(5) {
                break Err("the test never answered".into());
            }
            match self.reads.lock().unwrap().get(n) {
                None => break Ok(()),
                Some(Some(r)) => break r.clone(),
                Some(None) => {}
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        read.map(|()| setup::Pose {
            tilt_deg: 0.0,
            rotation_deg: 0.0,
        })
    }
    fn confirm(&mut self) {}
}

/// The test's own stands are gone, and plugged in, for the next test on
/// this thread, however this one ends.
struct Undo;
impl Drop for Undo {
    fn drop(&mut self) {
        OPENER.with(|o| *o.borrow_mut() = None);
        UNPLUGGED.with(|u| u.set(false));
    }
}

fn app_with_stand() -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app
}

/// The All Clear sheet drawn after `events`: what it paints.
fn sheet(app: &mut TimegrapherApp, events: Vec<egui::Event>) -> egui::FullOutput {
    let ctx = app_ctx(app);
    let mut out = None;
    for events in [events, Vec::new()] {
        let input = egui::RawInput { events, ..screen() };
        out = Some(ctx.run(input, |ctx| app.all_clear_dialog(ctx)));
    }
    out.unwrap()
}

thread_local! {
    static CTX: egui::Context = themed();
}

/// This test's one egui context, the sheet opened on it.
fn app_ctx(app: &mut TimegrapherApp) -> egui::Context {
    if let Some(e) = app.e_stop.as_mut() {
        e.open = true;
    }
    CTX.with(egui::Context::clone)
}

/// The sheet, its button or box at the text `words` clicked.
fn click(app: &mut TimegrapherApp, words: &str) {
    sheet(app, Vec::new());
    let out = sheet(app, Vec::new());
    let at = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {words}: {}", painted_text(&out)));
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    sheet(
        app,
        vec![egui::Event::PointerMoved(at), button(true), button(false)],
    );
}

/// #3416: a stand a test turns stops at Esc though its station's menu
/// says No Stand by then, no other station has a stand, and its bench is
/// hidden or shown; and it can be given the All Clear.
#[test]
fn esc_stops_a_stand_its_station_no_longer_has() {
    let _undo = Undo;
    for (hidden, other) in [(false, false), (true, false), (true, true)] {
        open_reads(None);
        let mut app = app_with_stand();
        let stand = Stand::default();
        app.bench.test.guided = Some(guided::Test::new());
        app.test_stand_turns(stand.opened());
        wait("the stand never began", || stand.logged("turn") == 1);
        app.stations[0].stand = None;
        if hidden {
            app.add_station();
            let b = (0..app.bench_count()).find(|&b| app.bench_at(b).station == 1);
            let b = match b {
                Some(b) => b,
                None => app.add_bench(1).unwrap(),
            };
            app.show_bench(b);
        }
        if other {
            app.stations[1].stand = Some(sim_stand(2));
        }
        press_esc(&mut app);
        wait("the stand went on turning", || stand.logged("stopped") == 1);
        assert!(app.e_stop_holds(0), "hidden {hidden}, other {other}");
        assert_eq!(app.e_stop_holds(1), other);
        let b = app.bench_index_of(0).unwrap();
        wait("never read back", || {
            app.with_bench(b, |a| {
                a.bench.recording.live = None;
                for s in a.bench_stands() {
                    s.answer();
                }
            });
            app.row_words(0).unwrap().known
        });
        sheet(&mut app, Vec::new());
        click(&mut app, &resume_button(1 + usize::from(other)));
        assert!(app.e_stop.is_none(), "all cleared");
        // The turn goes on, so the test lets the stand go.
        stand.stop.store(true, Ordering::SeqCst);
        app.with_bench(b, |a| a.bench.test.stand = None);
    }
}

/// #3416: the Stand menu does nothing while a test has the stand, nor
/// while the E-STOP holds one, and opens again after.
#[test]
fn the_stand_menu_is_greyed_while_its_stand_is_in_use_or_held() {
    let _undo = Undo;
    open_reads(None);
    let ctx = themed();
    let mut app = app_with_stand();
    app.bench.recording.devices_listed = true;
    app.stands_found(two_found());
    app.settings_tab = Some(crate::settings_window::Tab::Stations);
    let label = "This station's stand";
    let opens = |app: &mut TimegrapherApp| {
        let out = click_last(app, &ctx, label);
        painted_text(&out).lines().any(|l| l == "No Stand")
    };
    let stand = Stand::default();
    app.bench.test.stand = Some(stand.opened());
    assert!(!opens(&mut app), "in use");
    app.bench.test.stand = None;
    press_esc(&mut app);
    assert!(!opens(&mut app), "held");
    assert_eq!(app.stand_pick_refused(0).as_deref(), Some(HELD_FIRST));
    assert_eq!(app.stations[0].stand, Some(sim_stand(1)));
    app.all_clear();
    assert_eq!(app.stand_pick_refused(0), None);
    assert!(opens(&mut app), "free again");
}

/// #3416: Esc while Set Up waits for a test's stand to be lent: Set Up
/// doesn't open after it, and the stand stays held until All Clear.
#[test]
fn esc_while_set_up_waits_to_open_keeps_it_closed() {
    let _undo = Undo;
    open_reads(None);
    let mut app = app_with_stand();
    connected(&mut app);
    let stand = Stand {
        reads: Arc::new(Mutex::new(vec![None])),
        ..Default::default()
    };
    app.bench.test.stand = Some(stand.opened());
    let ctx = themed();
    app.hold_for_set_up(&ctx, 0, false);
    assert!(app.stands.setup.is_none() && app.stands.hold.is_some());
    press_esc(&mut app);
    stand.reads.lock().unwrap()[0] = Some(Ok(()));
    wait("never lent", || app.bench_stands().iter().all(|s| s.lent()));
    app.set_up_hold_follow(&ctx);
    assert!(app.stands.setup.is_none(), "Set Up opened after Esc");
    assert!(app.e_stop_holds(0));
    app.bench.test.stand = None;
}

/// The stands a [`stopping`] Find was asked to move.
type Moved = Arc<Mutex<Vec<StandId>>>;

/// A Find that hears each stand on the first microphone, but only once
/// it is stopped, or `go` is set: it says so in `moved`.
fn stopping(moved: &Moved, go: &Arc<AtomicBool>) -> Finds {
    let (moved, go) = (Arc::clone(moved), Arc::clone(go));
    Finds::stoppable(move |id, _, _, stop| {
        moved.lock().unwrap().push(id.clone());
        let began = Instant::now();
        while !stop.load(Ordering::SeqCst) && !go.load(Ordering::SeqCst) {
            assert!(began.elapsed() < Duration::from_secs(20), "never stopped");
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(crate::app::stand_find::tests::heard_on(id, &[on(1), on(2)]).into())
    })
}

/// #3417: Esc in Find Pairs, with no station paired yet or with one: the
/// stand moving is told to stop, the next never moves, nothing it heard
/// is kept, and the stands wait for Find Pairs again, which finds them.
#[test]
fn esc_stops_find_pairs_and_the_next_stand_never_moves() {
    let _undo = Undo;
    for paired in [false, true] {
        open_reads(None);
        let (moved, go) = (Moved::default(), Arc::new(AtomicBool::new(false)));
        let mut app = three([&on(1), &on(2), "mic-c"], |_, _, _| unreachable!());
        app.stands.find = stopping(&moved, &go);
        if paired {
            app.stations[2].stand = Some(sim_stand(3));
        }
        app.stand_motion(&sim_stand(1)).set_lost(false);
        app.find_pairs(&[0, 1]);
        wait("Find never began", || !moved.lock().unwrap().is_empty());
        press_esc(&mut app);
        assert_eq!(
            app.stands.find.moving(),
            None,
            "nothing moves from the press"
        );
        assert!(app.stand_motion(&sim_stand(1)).lost());
        finish(&mut app);
        assert_eq!(*moved.lock().unwrap(), [sim_stand(1)], "the next one moved");
        let tiles = |a: &TimegrapherApp| -> Vec<State> {
            (a.stands.pairing.tiles.iter())
                .map(|t| t.state.clone())
                .collect()
        };
        assert_eq!(tiles(&app), [State::Ready, State::Ready]);
        app.pair_heard(false);
        assert_eq!(app.stations[0].stand, None, "paired from a stopped search");
        app.stands.pairing.open = true;
        app.stands_found(two_found());
        assert_eq!(app.e_stop.is_some(), paired, "held where one is paired");
        if paired {
            // Held: Find Pairs moves nothing until All Clear.
            app.find_pairs(&[0, 1]);
            assert!(!app.stands.find.running());
            assert_eq!(tiles(&app), [State::Ready, State::Ready]);
            assert_eq!(app.look_refused().as_deref(), Some(HELD_FIRST));
            app.all_clear();
        }
        go.store(true, Ordering::SeqCst);
        app.find_pairs(&[0, 1]);
        finish(&mut app);
        let heard = |i| State::Heard(Heard::On(Mic::Station(i)));
        assert_eq!(tiles(&app), [heard(0), heard(1)]);
    }
}

/// #3417: the pairing screen says the E-STOP stopped Find Pairs, and
/// while a stand is held, how to reach All Clear, which it covers.
#[test]
fn the_pairing_screen_says_the_e_stop_stopped_it() {
    let _undo = Undo;
    open_reads(None);
    let (moved, go) = (Moved::default(), Arc::new(AtomicBool::new(false)));
    let mut app = three([&on(1), &on(2), "mic-c"], |_, _, _| unreachable!());
    app.stands.find = stopping(&moved, &go);
    app.find_pairs(&[0, 1]);
    press_esc(&mut app);
    finish(&mut app);
    let ctx = themed();
    let painted = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(screen(), |ctx| app.pairing_screen(ctx)));
        }
        painted_text(&out.unwrap()).replace('\n', " ")
    };
    let text = painted(&mut app);
    assert!(text.contains("The E-STOP stopped Find Pairs"), "{text}");
    app.stations[2].stand = Some(sim_stand(3));
    press_esc(&mut app);
    let text = painted(&mut app);
    assert!(
        text.contains("Held by E-STOP. To find pairs, click Not Now, then All Clear…"),
        "{text}"
    );
}

/// #3444: a held stand that isn't plugged in says so and can be let go,
/// so its station listens again; plugged in again while held, it is read
/// back afresh.
#[test]
fn a_stand_not_plugged_in_can_be_let_go() {
    let _undo = Undo;
    open_reads(Some("no such port"));
    UNPLUGGED.with(|u| u.set(true));
    let mut app = app_with_stand();
    press_esc(&mut app);
    let text = painted_text(&sheet(&mut app, Vec::new())).replace('\n', " ");
    assert!(text.contains(NOT_CONNECTED), "{text}");
    let line = "It can't turn. Plug it in, or click Resume to go on listening without it.";
    assert!(text.contains(line), "{text}");
    assert!(!text.contains(SET_UP), "{text}");
    let w = app.row_words(0).unwrap();
    assert!(!w.known && w.unplugged);
    // Plugged in again: read afresh, at the next listing of the ports.
    open_reads(None);
    UNPLUGGED.with(|u| u.set(false));
    sheet(&mut app, Vec::new());
    assert!(app.row_words(0).unwrap().unplugged, "listed every 2 s only");
    app.e_stop.as_mut().unwrap().listed = None;
    sheet(&mut app, Vec::new());
    assert!(app.row_words(0).unwrap().known);
    // Unplugged at the next press: let go.
    open_reads(Some("no such port"));
    UNPLUGGED.with(|u| u.set(true));
    press_esc(&mut app);
    click(&mut app, &resume_button(1));
    assert!(app.e_stop.is_none() && !app.held_here(), "let go");
}

/// #3444: a test's stand unplugged while held is read on a fresh port
/// once it is plugged in again, as its thread's own port is dead.
#[test]
fn a_tests_stand_plugged_in_again_is_read_on_a_fresh_port() {
    let _undo = Undo;
    open_reads(None);
    UNPLUGGED.with(|u| u.set(true));
    let mut app = app_with_stand();
    let stand = Stand {
        reads: Arc::new(Mutex::new(vec![Some(Err("the port is gone".into())); 9])),
        ..Default::default()
    };
    app.bench.test.stand = Some(stand.opened());
    press_esc(&mut app);
    let words = |a: &mut TimegrapherApp| {
        for s in a.bench_stands() {
            s.answer();
        }
        a.e_stop_follow();
        a.row_words(0).unwrap()
    };
    wait("never said to be unplugged", || words(&mut app).unplugged);
    UNPLUGGED.with(|u| u.set(false));
    app.e_stop.as_mut().unwrap().listed = None;
    wait("never read again", || words(&mut app).known);
    // Unplugged again at the next press: the read before it says nothing
    // of where the stand is now (Vernon 416).
    open_reads(Some("the port is gone again"));
    UNPLUGGED.with(|u| u.set(true));
    press_esc(&mut app);
    assert!(app.bench_stands().iter().all(|s| s.lent()));
    wait("its thread never answered", || {
        words(&mut app);
        app.bench_stands().iter().all(|s| s.held_at.is_some())
    });
    let w = words(&mut app);
    assert!(!w.known && w.unplugged, "not read since the press: {w:?}");
    app.bench.test.stand = None;
}

/// #3444: a held station with no stand by now has nothing to read: its
/// row can be let go.
#[test]
fn a_held_station_with_no_stand_now_can_be_let_go() {
    let _undo = Undo;
    open_reads(Some("no such port"));
    let mut app = app_with_stand();
    press_esc(&mut app);
    assert!(!app.row_words(0).unwrap().can_go());
    app.stations[0].stand = None;
    click(&mut app, &resume_button(1));
    assert!(app.e_stop.is_none());
}

/// #3419: a row still being read back says so and can't be ticked or
/// resumed; once read, it is ticked. A read under way at a second press
/// isn't taken: the stand is read again.
#[test]
fn a_row_can_be_ticked_only_once_the_last_press_is_read_back() {
    let _undo = Undo;
    open_reads(None);
    let mut app = app_with_stand();
    press_esc(&mut app);
    let (tx, rx) = mpsc::channel();
    app.e_stop.as_mut().unwrap().rows[0].read = Some(Read::Reading(rx));
    let text = painted_text(&sheet(&mut app, Vec::new()));
    assert!(text.contains(READING), "{text}");
    assert!(!text.contains(SET_UP), "{text}");
    let w = app.row_words(0).unwrap();
    assert!(!w.known && w.at.is_empty(), "{w:?}");
    click(&mut app, &resume_button(0));
    assert!(app.e_stop_holds(0), "resumed unread");
    // Pressed again: the first read's answer isn't this press's.
    open_reads(Some("moved by hand"));
    press_esc(&mut app);
    assert!(app.row_words(0).unwrap().reading);
    tx.send(Ok(())).unwrap();
    sheet(&mut app, Vec::new());
    let w = app.row_words(0).unwrap();
    assert_eq!((w.known, w.at.as_str()), (false, NOT_KNOWN));
    open_reads(None);
    press_esc(&mut app);
    app.e_stop.as_mut().unwrap().rows[0].tick = true;
    click(&mut app, &resume_button(1));
    assert!(app.e_stop.is_none(), "read, ticked and resumed");
}

/// #3419: the same for a test's stand: its first press's answer, come
/// after the second press, isn't taken.
#[test]
fn a_tests_stand_answers_only_the_last_press() {
    let stand = Stand {
        reads: Arc::new(Mutex::new(vec![None, None])),
        ..Default::default()
    };
    let mut s = stand.opened();
    s.hold();
    wait("never read", || stand.logged("read") == 1);
    s.hold();
    stand.reads.lock().unwrap()[0] = Some(Ok(()));
    wait("never read again", || stand.logged("read") == 2);
    s.answer();
    assert!(s.held_at.is_none(), "the first press's answer");
    stand.reads.lock().unwrap()[1] = Some(Err("gone".into()));
    wait("never answered", || {
        s.answer();
        s.held_at.is_some()
    });
    assert_eq!(s.held_at.as_ref().unwrap().read, Err("gone".into()));
}

/// #3420: no station is removed while a stand is held, from its button
/// or from the question already asked, and its tab stays too; All Clear
/// still draws.
#[test]
fn no_station_is_removed_while_a_stand_is_held() {
    let _undo = Undo;
    open_reads(None);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    app.station_tabs_settled();
    app.stations[1].stand = Some(sim_stand(1));
    let tabs = app.bench_count();
    // Asked before Esc, answered after.
    app.show_bench(0);
    app.station_removing = Some(0);
    press_esc(&mut app);
    app.close_bench_now(true);
    assert_eq!((app.stations.len(), app.bench_count()), (2, tabs));
    assert_eq!(app.remove_refused().as_deref(), Some(HELD_FIRST));
    app.remove_station_asked(0);
    app.remove_station(0);
    assert_eq!((app.stations.len(), app.bench_count()), (2, tabs));
    let text = painted_text(&sheet(&mut app, Vec::new()));
    assert!(text.contains("Station 2"), "{text}");
    app.all_clear();
    assert_eq!(app.remove_refused(), None);
}

/// #3458: Start Test is refused while its station's stand is held, and
/// one begun as Esc was pressed says the turn Resume will make, not that
/// the stand is there.
#[test]
fn a_test_begun_while_held_says_the_turn_it_will_make() {
    let _undo = Undo;
    open_reads(None);
    let mut app = app_with_stand();
    app.bench.test.test_ready = Some(NewTake::Positions);
    press_esc(&mut app);
    assert_eq!(app.start_test_why_not().as_deref(), Some(HELD_FIRST));
    app.start_ready_test();
    assert!(app.bench.test.guided.is_none(), "started while held");
    app.bench.test.guided = Some(guided::Test::new());
    let stand = Stand::default();
    let opened = app.held_if_stopped(stand.opened());
    app.test_stand_turns(opened);
    let to = Stop::from(guided::ORDER[0].core()).words_in(app.position_names);
    app.set_position(guided::ORDER[0]);
    wait("the row never says the turn", || {
        for s in app.bench_stands() {
            s.answer();
        }
        app.row_words(0).unwrap().at == not_yet_at(&to)
    });
    let w = app.row_words(0).unwrap();
    let finishes = format!("finishes the turn to {to}");
    assert!(w.known && w.resumes.contains(&finishes), "{w:?}");
    assert_eq!(stand.logged("turn"), 0, "turned while held");
    app.bench.test.stand = None;
}

/// #3416: one Esc stops the stands turning on two benches.
#[test]
fn one_esc_stops_two_stands_turning_on_two_benches() {
    let _undo = Undo;
    open_reads(None);
    let mut app = app_with_stand();
    app.add_station();
    app.stations[1].stand = Some(sim_stand(2));
    if app.bench_count() < 2 {
        app.add_bench(1).unwrap();
    }
    let stands = [Stand::default(), Stand::default()];
    for (b, stand) in stands.iter().enumerate() {
        app.with_bench(b, |a| {
            a.bench.test.guided = Some(guided::Test::new());
            a.test_stand_turns(stand.opened());
        });
        wait("a stand never began", || stand.logged("turn") == 1);
    }
    press_esc(&mut app);
    for stand in &stands {
        wait("a stand went on turning", || stand.logged("stopped") == 1);
    }
    for b in 0..2 {
        app.with_bench(b, |a| a.bench.test.stand = None);
    }
}

/// A held stand's port opens for one at a time: while Set Up, a hold for
/// it, a look for stands or Find may have it, it isn't read back; once
/// they are done, it is.
#[test]
fn a_held_stand_is_read_back_only_once_its_port_is_free() {
    let _undo = Undo;
    open_reads(None);
    let (began, go) = (Moved::default(), Arc::new(AtomicBool::new(false)));
    let mut app = three([&on(1), &on(2), "mic-c"], |_, _, _| unreachable!());
    // A Find part way through a stand, which takes its time to stop.
    let (tell, wait_for) = (Arc::clone(&began), Arc::clone(&go));
    app.stands.find = Finds::stoppable(move |id, _, _, _| {
        tell.lock().unwrap().push(id.clone());
        wait("the test never let Find end", || {
            wait_for.load(Ordering::SeqCst)
        });
        Ok(crate::app::stand_find::tests::heard_on(id, &[]).into())
    });
    app.stations[2].stand = Some(sim_stand(3));
    let read = |app: &mut TimegrapherApp| {
        app.e_stop.as_mut().unwrap().rows[0].read = None;
        app.e_stop_follow();
        app.row_words(0).unwrap().known
    };
    app.find_pairs(&[0]);
    wait("Find never began", || !began.lock().unwrap().is_empty());
    press_esc(&mut app);
    assert!(app.stands.find.running());
    assert!(!read(&mut app), "read while Find has it");
    go.store(true, Ordering::SeqCst);
    finish(&mut app);
    assert!(read(&mut app), "Find ended");
    app.stands.setup = Some(crate::app::stand_setup::StandSetup::opening("Station 3"));
    assert!(!read(&mut app), "read while Set Up has it");
    app.stands.setup = None;
    assert!(read(&mut app), "Set Up closed");
    app.stands.finding = Some(mpsc::channel().1);
    assert!(!read(&mut app), "read during a look");
    app.stands.finding = None;
    let ctx = themed();
    app.hold_for_set_up(&ctx, 2, false);
    app.stands.setup = None;
    assert!(app.stands.hold.is_some());
    assert!(!read(&mut app), "read while held for Set Up");
    app.stands.hold = None;
    assert!(read(&mut app), "free again");
}
