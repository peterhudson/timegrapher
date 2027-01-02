//! The E-STOP and All Clear (#3285): Esc is caught before egui reads the
//! input and does nothing else; it stops a stand's turn part way and
//! holds it, with nothing more asked of it, until All Clear finishes the
//! turn; an unticked stand stays held; a stand that can't be read back
//! can't be resumed; the held stretch is masked.

use super::*;
use crate::app::stand_row::tests::sim_stand;
use crate::app::stand_turn::tests::OPENER;
use crate::app::stand_turn::Drive;
use crate::app::tests::{hear_all, queued_capture, screen, synthetic, themed};
use crate::settings::Station;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use timegrapher_core::stand::note::Fault;
use timegrapher_core::stand::setup;
use timegrapher_core::stop::Stop;

type Log = Arc<Mutex<Vec<String>>>;

thread_local! {
    /// The test's stands aren't plugged in.
    pub(in crate::app) static UNPLUGGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How long a test waits for what another thread does: long, for on a busy
/// machine an answer has taken 14 s (#4866).
pub(in crate::app) const WAIT: Duration = Duration::from_secs(60);

/// A test stand's move that nothing stops ends by itself after this, well
/// past [`WAIT`]: a stop is what ends it, not the time.
pub(in crate::app) const GIVES_UP: Duration = Duration::from_secs(120);

/// A stand in a test: its first turn runs until `stop` is set, as a long
/// move core stops part way; the rest arrive at once. Its read-back
/// fails with `unread` when set.
struct Slow {
    log: Log,
    stop: Arc<AtomicBool>,
    first: bool,
    unread: Option<String>,
    /// Not yet said to match its drawing: it asks first.
    unconfirmed: bool,
}

impl Drive for Slow {
    fn turn(&mut self, to: Stop) -> Result<(), String> {
        let name = to.short_in(Default::default());
        self.log.lock().unwrap().push(format!("turn {name}"));
        if std::mem::take(&mut self.first) {
            let began = Instant::now();
            while !self.stop.load(Ordering::Relaxed) && began.elapsed() < GIVES_UP {
                std::thread::sleep(Duration::from_millis(1));
            }
            self.log.lock().unwrap().push("stopped".into());
            return Err("stopped".into());
        }
        Ok(())
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn reading_ends(&mut self) -> Option<Fault> {
        None
    }
    fn confirmed(&self) -> bool {
        !self.unconfirmed
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        match &self.unread {
            Some(why) => Err(why.clone()),
            None => Ok(setup::Pose {
                tilt_deg: 0.0,
                rotation_deg: 0.0,
            }),
        }
    }
    fn confirm(&mut self) {
        self.unconfirmed = false;
    }
}

fn esc(pressed: bool) -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Waits until `done`, [`WAIT`] at most, or fails with `what`.
pub(in crate::app) fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(began.elapsed() < WAIT, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Stands opened on this thread, the E-STOP's read-backs among them,
/// read back as `unread` says.
pub(in crate::app) fn open_reads(unread: Option<&str>) {
    let unread = unread.map(str::to_string);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            Ok(Box::new(Slow {
                log: Log::default(),
                stop: Arc::new(AtomicBool::new(true)),
                first: false,
                unread: unread.clone(),
                unconfirmed: false,
            }) as Box<dyn Drive>)
        }));
    });
}

/// Esc is taken out of the input before egui reads it, pressed or let
/// go, and the rest is left as it was.
#[test]
fn esc_is_taken_out_of_the_input_before_egui_reads_it() {
    let a = egui::Event::Text("a".into());
    let mut raw = egui::RawInput {
        events: vec![esc(true), a.clone(), esc(false)],
        ..Default::default()
    };
    assert!(catch_esc(&mut raw));
    assert_eq!(raw.events, vec![a.clone()]);
    let mut raw = egui::RawInput {
        events: vec![esc(false), a.clone()],
        ..Default::default()
    };
    assert!(!catch_esc(&mut raw), "only a press stops");
    assert_eq!(raw.events, vec![a]);
}

/// The window runs the app through the listening shell: Esc reaches the
/// E-STOP through it too, taken out before egui reads it (Walter 253 on
/// #3289).
#[test]
fn the_window_s_shell_passes_esc_to_the_e_stop() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    let mut shell = crate::pump::Shell::new(app);
    let mut raw = egui::RawInput {
        events: vec![esc(true), esc(false)],
        ..Default::default()
    };
    eframe::App::raw_input_hook(&mut shell, &egui::Context::default(), &mut raw);
    assert!(raw.events.is_empty(), "egui never sees Esc");
    let mut app = shell.app();
    open_reads(None);
    app.e_stop_if_pressed();
    assert!(app.e_stop.is_some(), "the stand is held");
    drop(app);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Esc with no stand paired anywhere does nothing.
#[test]
fn esc_with_no_stand_does_nothing() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    esc_frame(
        &mut app,
        &ctx,
        egui::RawInput {
            events: vec![esc(true)],
            ..screen()
        },
        |_, _| {},
    );
    assert!(app.e_stop.is_none());
}

/// Esc in an open dialog (Settings, and All Clear itself), a focused
/// field and with the Brush in hand changes none of them (#3285): it
/// never reaches egui.
#[test]
fn esc_changes_no_dialog_field_or_tool() {
    let ctx = themed();
    let mut app = synthetic(20.0, 0.0);
    app.bench.take.brush = Some(Position::CrownLeft);
    for events in [vec![], vec![esc(true), esc(false)], vec![]] {
        let raw = egui::RawInput { events, ..screen() };
        esc_frame(&mut app, &ctx, raw, |a, ctx| a.panels(ctx));
    }
    assert_eq!(app.bench.take.brush, Some(Position::CrownLeft));
    app.bench.take.masking = true;
    esc_frame(
        &mut app,
        &ctx,
        egui::RawInput {
            events: vec![esc(true)],
            ..screen()
        },
        |a, ctx| a.panels(ctx),
    );
    assert!(app.bench.take.masking);
    app.open_settings(Tab::Stations);
    for events in [vec![], vec![esc(true), esc(false)], vec![]] {
        let raw = egui::RawInput { events, ..screen() };
        esc_frame(&mut app, &ctx, raw, |a, ctx| a.settings_window(ctx));
    }
    assert!(app.settings_tab.is_some(), "Settings stays open");
    // A focused field keeps its focus and what was typed.
    let id = egui::Id::new("e-stop field");
    let mut value = 28800.0;
    const NUMBER: crate::fields::Format = crate::fields::Format {
        show: crate::fields::plain,
        parse: crate::fields::parse_number,
    };
    let field = |app: &mut TimegrapherApp, events: Vec<egui::Event>, value: &mut f64| {
        let raw = egui::RawInput { events, ..screen() };
        esc_frame(app, &ctx, raw, |_, ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::fields::entry_at(ui, id, value, 0.0..=72000.0, &NUMBER, 70.0);
            });
        });
    };
    field(&mut app, vec![], &mut value);
    ctx.memory_mut(|m| m.request_focus(id));
    field(&mut app, vec![], &mut value);
    field(&mut app, vec![egui::Event::Text("1".into())], &mut value);
    field(&mut app, vec![esc(true), esc(false)], &mut value);
    assert!(ctx.memory(|m| m.has_focus(id)), "the field keeps its focus");
    assert_eq!(value, 28800.0, "nothing committed");
}

/// Esc while the stand turns the watch for a Positions Test: the move
/// stops part way and the stand is held, the test waiting, not stopped,
/// and nothing more is asked of the stand; the stand is read back. All
/// Clear finishes the turn, and the test goes on.
#[test]
fn esc_holds_a_turn_under_way_until_all_clear_finishes_it() {
    let dir = std::env::temp_dir().join(format!("otg-e-stop-turn-{}", std::process::id()));
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &dir);
    app.stations[0].stand = Some(sim_stand(1));
    app.bench.test.guided = Some(guided::Test::new().timed(0.5, 2.0));
    let log = Log::default();
    let stop = Arc::new(AtomicBool::new(false));
    let slow = Slow {
        log: Arc::clone(&log),
        stop: Arc::clone(&stop),
        first: true,
        unread: None,
        unconfirmed: false,
    };
    app.test_stand_turns(TestStand::with(stop, Default::default(), move || {
        Ok(Box::new(slow))
    }));
    wait("the stand never began", || !log.lock().unwrap().is_empty());
    let ctx = themed();
    let raw = egui::RawInput {
        events: vec![esc(true)],
        ..screen()
    };
    esc_frame(&mut app, &ctx, raw, |_, _| {});
    wait("the move went on", || log.lock().unwrap().len() == 2);
    wait("never read back", || {
        app.follow_stand();
        (app.bench.test.stand.as_ref()).is_some_and(|s| s.held_at.is_some())
    });
    let test = app.bench.test.guided.as_ref().unwrap();
    assert!(
        test.stand_moving && test.stand_fault.is_none(),
        "held, not failed"
    );
    assert!(app.guided_running(), "the test waits");
    assert!(app.held_here());
    let first = guided::ORDER[0];
    let w = app.row_words(0).unwrap();
    let to = Stop::from(first.core()).words_in(app.position_names);
    assert!(w.known);
    assert!(w.at.ends_with(&format!("and {to}")), "{w:?}");
    assert_eq!(
        w.resumes,
        format!("Positions Test: finishes the turn to {to}, then settles")
    );
    // Held: nothing more is asked, however long.
    std::thread::sleep(Duration::from_millis(60));
    app.follow_stand();
    assert_eq!(log.lock().unwrap().len(), 2);
    app.all_clear();
    assert!(app.e_stop.is_none() && !app.held_here());
    wait("the turn never finished", || {
        app.follow_stand();
        !app.bench.test.guided.as_ref().unwrap().stand_moving
    });
    let turn = format!(
        "turn {}",
        Stop::from(first.core()).short_in(Default::default())
    );
    assert_eq!(
        *log.lock().unwrap(),
        [turn.as_str(), "stopped", turn.as_str()]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two stations held, one unticked: All Clear resumes the other, and the
/// unticked one stays held, the chip saying so.
#[test]
fn an_unticked_stand_stays_held() {
    open_reads(None);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations = vec![Station::named(1), Station::named(2)];
    app.stations[0].stand = Some(sim_stand(1));
    app.stations[1].stand = Some(sim_stand(2));
    app.e_stop();
    let rows: Vec<usize> = app
        .e_stop
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.station)
        .collect();
    assert_eq!(rows, [0, 1]);
    assert_eq!(chip(2), "E-STOP: 2 stands held · All Clear…");
    let w = app.row_words(1).unwrap();
    assert_eq!((w.resumes.as_str(), w.known), (FREE, true));
    app.e_stop.as_mut().unwrap().rows[1].tick = false;
    app.all_clear();
    assert!(!app.e_stop_holds(0));
    assert!(app.e_stop_holds(1), "kept held");
    assert_eq!(chip(1), "E-STOP: 1 stand held · All Clear…");
    // Esc again holds the first again; it never resumes anything.
    app.e_stop();
    assert!(app.e_stop_holds(0) && app.e_stop_holds(1));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// A stand that can't be read back is "Not known": its row can't be
/// ticked, and says why, with Set Up.
#[test]
fn a_stand_not_read_back_cant_be_resumed() {
    open_reads(Some("no answer from bus ID 1"));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.e_stop();
    app.e_stop.as_mut().unwrap().open = true;
    let _ = ctx.run(screen(), |ctx| app.all_clear_dialog(ctx));
    // Esc doesn't close it: it is the E-STOP.
    let raw = egui::RawInput {
        events: vec![esc(true), esc(false)],
        ..screen()
    };
    esc_frame(&mut app, &ctx, raw, |a, ctx| a.all_clear_dialog(ctx));
    assert!(app.e_stop.as_ref().unwrap().open, "Esc closed All Clear");
    let out = ctx.run(screen(), |ctx| app.all_clear_dialog(ctx));
    let w = app.row_words(0).unwrap();
    assert_eq!(w.at, NOT_KNOWN);
    assert_eq!(w.resumes, unknown_line("no answer from bus ID 1"));
    assert!(!w.known && !app.e_stop.as_ref().unwrap().rows[0].tick);
    let text = format!("{:?}", out.shapes);
    for words in [TITLE, SET_UP, KEEP_ALL, "Resume 0 Stands", FOOT] {
        assert!(text.contains(words), "{words}");
    }
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// The held stretch, from the E-STOP to All Clear, is masked in the take.
#[test]
fn all_clear_masks_the_held_stretch() {
    let mut app = synthetic(20.0, 0.0);
    app.stations[0].stand = Some(sim_stand(1));
    open_reads(None);
    app.e_stop();
    app.bench.test.e_stop_from = Some(5.0);
    let now = app.bench.recording.live.as_ref().unwrap().duration_s();
    assert_eq!(app.e_stop_masked(), Some((5.0, now)));
    app.all_clear();
    assert!(
        app.bench.take.masked.contains(&(5.0, now)),
        "{:?}",
        app.bench.take.masked
    );
    assert_eq!(app.bench.test.e_stop_from, None);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// A bench listening, 20 s heard, a stand paired to its station; the
/// input held open and its folder gone at the end of a test.
pub(in crate::app) fn listening(base: &str) -> (TimegrapherApp, impl Drop) {
    let dir = std::env::temp_dir().join(format!("otg-e-stop-{base}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = synthetic(20.0, 0.0);
    app.stations[0].stand = Some(sim_stand(1));
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &dir);
    (app, Gone(tx, dir))
}

pub(in crate::app) struct Gone<T>(T, std::path::PathBuf);

impl<T> Drop for Gone<T> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

pub(in crate::app) fn heard(app: &TimegrapherApp) -> f64 {
    app.bench.recording.live.as_ref().unwrap().duration_s()
}

/// `s` seconds more of the watch heard, then a frame's start.
pub(in crate::app) fn hear(app: &mut TimegrapherApp, s: usize) {
    use timegrapher_core::synth::{generate, SynthConfig};
    if s > 0 {
        let cfg = SynthConfig {
            duration_s: s as f64,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    }
    app.e_stop_if_pressed();
}

/// Esc pressed as a frame takes it in.
pub(in crate::app) fn press_esc(app: &mut TimegrapherApp) {
    let mut raw = egui::RawInput {
        events: vec![esc(true), esc(false)],
        ..Default::default()
    };
    app.catch_esc(&mut raw);
    app.e_stop_if_pressed();
}

/// Norm 247 test A: Esc while listening, then 30 s held. Nothing heard
/// while held counts: the watch settles from the press throughout. At
/// All Clear the held stretch is masked and the watch settles from
/// there, with a break, so only the beats after that settle count.
#[test]
fn nothing_heard_while_held_counts_and_all_clear_settles_from_there() {
    open_reads(None);
    let (mut app, _gone) = listening("held");
    let pressed = heard(&app);
    press_esc(&mut app);
    assert_eq!(app.bench.test.e_stop_from, Some(pressed), "a real Esc");
    for _ in 0..30 {
        hear(&mut app, 1);
        let now = heard(&app);
        let open = app.bench.session.settles().last().copied().unwrap();
        assert!(open.0 == pressed && open.1 > now, "at {now}: {open:?}");
        assert!(app.settling_left().is_some(), "the card reads nothing held");
    }
    let cleared = heard(&app);
    let breaks = app.bench.take.rev.breaks;
    app.all_clear();
    assert_eq!(app.bench.take.masked, [(pressed, cleared)]);
    let settles = app.bench.session.settles();
    assert!(
        settles.iter().all(|s| s.0 < pressed || s.0 >= cleared),
        "{settles:?}"
    );
    let len = app.bench.session.settle_len();
    assert_eq!(settles.last().copied(), Some((cleared, cleared + len)));
    assert_eq!(app.bench.take.rev.breaks, breaks + 1, "a break");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 247 test B: listening stopped while held saves the take with the
/// held stretch masked, and the span goes with it. A new take on that
/// station is held from its start, and All Clear masks only its own.
#[test]
fn a_take_stopped_while_held_is_masked_and_the_next_is_held_from_its_start() {
    open_reads(None);
    let (mut app, _gone) = listening("stopped");
    let pressed = heard(&app);
    press_esc(&mut app);
    hear(&mut app, 5);
    let end = heard(&app);
    app.stop_listening();
    assert!(!app.running());
    assert_eq!(app.bench.take.masked, [(pressed, end)], "saved masked");
    assert_eq!(app.bench.test.e_stop_from, None, "the span went with it");
    // A new take on the held station: held from its start.
    app.reset_session(48000, "next".into());
    let dir = std::env::temp_dir().join(format!("otg-e-stop-next-{}", std::process::id()));
    let _next = Gone(queued_capture(&mut app, &dir), dir);
    app.bench.session.listen();
    hear(&mut app, 0);
    let start = heard(&app);
    assert_eq!(app.bench.test.e_stop_from, Some(start));
    hear(&mut app, 30);
    let cleared = heard(&app);
    app.all_clear();
    assert_eq!(app.bench.take.masked, [(start, cleared)], "its own only");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 247 test C: a Power Reserve run held mid-visit, not turning: at
/// All Clear the watch settles for a Settle from there, with a break, so
/// no run crosses the held stretch.
#[test]
fn a_power_reserve_run_held_mid_visit_settles_from_all_clear() {
    open_reads(None);
    let (mut app, _gone) = listening("reserve");
    app.bench.test.reserve = Some(crate::reserve::Test::new(
        Position::DialUp,
        true,
        String::new(),
        0.0,
    ));
    assert!(app.reserve_running());
    let pressed = heard(&app);
    press_esc(&mut app);
    hear(&mut app, 10);
    let cleared = heard(&app);
    let breaks = app.bench.take.rev.breaks;
    app.all_clear();
    assert_eq!(app.bench.take.masked, [(pressed, cleared)]);
    let len = app.bench.session.settle_len();
    let last = app.bench.session.settles().last().copied();
    assert_eq!(last, Some((cleared, cleared + len)));
    assert_eq!(app.bench.take.rev.breaks, breaks + 1, "a break");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Walter 253 on #3289: a card's turn stopped part way reads between
/// where the card's turn began and where it was going, and the status
/// bar says it is held, not turning; at All Clear it says turning again.
#[test]
fn a_card_turn_stopped_part_way_reads_between_its_two_ends() {
    card_turn_stopped_part_way(false);
}

/// Walter 254, #3294: the same with the E-STOP pressed while the person
/// is asked whether the stand matches its drawing, before it turns: All
/// Clear names both ends and what resumes, not "nothing to resume".
#[test]
fn a_card_turn_stopped_while_asked_names_its_two_ends() {
    card_turn_stopped_part_way(true);
}

fn card_turn_stopped_part_way(unconfirmed: bool) {
    let log = Log::default();
    let stop = Arc::new(AtomicBool::new(false));
    {
        let (log, stop) = (Arc::clone(&log), Arc::clone(&stop));
        OPENER.with(|o| {
            *o.borrow_mut() = Some(Arc::new(move || {
                Ok(Box::new(Slow {
                    log: Arc::clone(&log),
                    stop: Arc::clone(&stop),
                    first: true,
                    unread: None,
                    unconfirmed,
                }) as Box<dyn Drive>)
            }))
        });
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.stands.lister = |ids| {
        (ids.iter())
            .map(|id| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand A".into(),
                detail: String::new(),
                set_up: true,
            })
            .collect()
    };
    let was = app.shown_position();
    let to = Position::TEN.into_iter().find(|p| *p != was).unwrap();
    app.pick_position(to);
    assert!(app.bench.test.card_turn.is_some(), "the card turns");
    if unconfirmed {
        let stand = |a: &mut TimegrapherApp| {
            a.bench
                .test
                .card_turn
                .as_mut()
                .unwrap()
                .stand_mut()
                .asking()
        };
        wait("never asked", || {
            app.follow_card_turn();
            stand(&mut app)
        });
        press_esc(&mut app);
        let card = app.bench.test.card_turn.as_mut().unwrap();
        card.stand_mut().confirm(true);
    } else {
        wait("the stand never began", || !log.lock().unwrap().is_empty());
        press_esc(&mut app);
    }
    // Core's stop, as the stand's own flag.
    stop.store(true, Ordering::Relaxed);
    wait("never read back", || {
        app.follow_card_turn();
        (app.bench_stands().iter()).any(|s| s.held_at.is_some())
    });
    let names = app.position_names;
    let w = app.row_words(0).unwrap();
    let to_words = Stop::from(to.core()).words_in(names);
    let ends = between(was.name_in(names), &to_words);
    assert_eq!(w.at, ends);
    assert_eq!(
        w.resumes,
        format!("Current Position: finishes the turn to {to_words}")
    );
    let said = |a: &TimegrapherApp| a.message.as_ref().map(|(m, _)| m.clone());
    assert_eq!(said(&app).as_deref(), Some(HELD_LINE), "not turning");
    app.all_clear();
    let turning = timegrapher_core::plan::words::card_turning(to.name_in(names));
    assert_eq!(said(&app), Some(turning));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Walter 253 on #3289: a stand that couldn't be read back is read back
/// again once Set Up closes, however Set Up was opened, and can resume.
#[test]
fn a_stand_not_known_is_read_back_again_when_set_up_closes() {
    open_reads(Some("the stand isn't set up yet"));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.e_stop();
    app.e_stop_follow();
    assert!(!app.row_words(0).unwrap().known);
    // Set Up open (from the row, or before the E-STOP), then closed, the
    // stand set up.
    app.e_stop.as_mut().unwrap().set_up_open = true;
    open_reads(None);
    app.e_stop_follow();
    app.e_stop_follow();
    let w = app.row_words(0).unwrap();
    assert!(w.known, "{w:?}");
    assert!(app.e_stop.as_ref().unwrap().rows[0].tick, "ticked again");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 245 point 2 on #3285 (Vernon 359 ask 3 on #3289): a test held
/// while measuring isn't paused but held; at All Clear it settles for its
/// own Settle, then measures the time it had left: the time measured just
/// before the press is the time measured just after that settle, and the
/// held stretch, to the settle's end, is masked.
#[test]
fn a_test_held_while_measuring_measures_the_time_it_had_left() {
    open_reads(None);
    let (mut app, _gone) = listening("owed");
    let mut t = guided::Test::new().timed(0.5, 60.0);
    assert_eq!(t.tick(5.0), guided::Phase::Settling(0.5));
    app.bench.test.guided = Some(t);
    let pressed = heard(&app);
    let before = app.bench.test.guided.as_mut().unwrap().tick(pressed);
    press_esc(&mut app);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(t.is_held() && !t.is_paused());
    assert_eq!(t.tick(pressed + 5.0), guided::Phase::Held);
    hear(&mut app, 20);
    let cleared = heard(&app);
    app.all_clear();
    let settled = cleared + 0.5;
    assert_eq!(app.bench.take.masked, [(pressed, settled)]);
    let t = app.bench.test.guided.as_mut().unwrap();
    assert!(!t.is_held());
    assert!(matches!(t.tick(cleared + 0.2), guided::Phase::Settling(_)));
    let after = t.tick(settled);
    let (guided::Phase::Measuring(a), guided::Phase::Measuring(b)) = (before, after) else {
        panic!("{before:?} {after:?}");
    };
    assert!((a - b).abs() < 1e-9, "{a} then {b}");
    // It ends the held stretch's length later, measuring 60 s outside it.
    let end = settled + (60.0 - a);
    assert!(matches!(t.tick(end - 0.01), guided::Phase::Measuring(_)));
    assert_eq!(t.tick(end + 0.01), guided::Phase::Turn);
    let &(_, from, to) = t.stretches().last().unwrap();
    assert!((to - from - (settled - pressed) - 60.0).abs() < 1e-9);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 359 ask 4: a test whose stand is turning isn't held: its turn
/// is, and finishes at All Clear.
#[test]
fn a_test_whose_stand_turns_is_not_held() {
    open_reads(None);
    let (mut app, _gone) = listening("turning");
    let mut t = guided::Test::new().timed(0.5, 60.0);
    t.stand_moving = true;
    app.bench.test.guided = Some(t);
    press_esc(&mut app);
    let t = app.bench.test.guided.as_ref().unwrap();
    assert!(!t.is_held() && !t.is_paused());
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Stands opened on this thread note each turn to `log`, arriving at
/// once.
fn open_logging(log: &Log) {
    let log = Arc::clone(log);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            Ok(Box::new(Slow {
                log: Arc::clone(&log),
                stop: Arc::new(AtomicBool::new(true)),
                first: false,
                unread: None,
                unconfirmed: false,
            }) as Box<dyn Drive>)
        }))
    });
}

/// Vernon 359 ask 5: a stand opened while its station is held is held
/// at once: nothing turns until All Clear.
#[test]
fn a_stand_opened_while_held_turns_nothing_until_all_clear() {
    let log = Log::default();
    open_logging(&log);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.e_stop();
    assert!(app.held_here());
    let names = app.position_names;
    let mut s = app.held_if_stopped(TestStand::open(sim_stand(1), names, Default::default()));
    s.turn(Stop::from(Position::DialUp.core()));
    std::thread::sleep(Duration::from_millis(100));
    assert!(log.lock().unwrap().is_empty(), "turned while held");
    s.release();
    wait("never turned after All Clear", || {
        !log.lock().unwrap().is_empty()
    });
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 359 ask 6: a position picked on the card while held turns
/// nothing, and the status bar says why.
#[test]
fn a_pick_while_held_turns_nothing() {
    let log = Log::default();
    open_logging(&log);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.stands.lister = |ids| {
        (ids.iter())
            .map(|id| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand A".into(),
                detail: String::new(),
                set_up: true,
            })
            .collect()
    };
    app.e_stop();
    let was = app.shown_position();
    let to = Position::TEN.into_iter().find(|p| *p != was).unwrap();
    app.pick_position(to);
    assert!(app.bench.test.card_turn.is_none(), "a turn asked");
    assert_eq!(app.shown_position(), was);
    let said = app.message.as_ref().map(|(m, _)| m.as_str());
    assert_eq!(said, Some(HELD_LINE));
    std::thread::sleep(Duration::from_millis(50));
    assert!(log.lock().unwrap().is_empty());
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 359 ask 7: held, the Current Position card draws the red
/// All Clear button in place of its position controls, wide or narrow;
/// not held, it doesn't.
#[test]
fn the_card_draws_the_held_button_in_place_of_its_controls() {
    open_reads(None);
    let ctx = themed();
    for w in [1280.0, 700.0] {
        let (mut app, _gone) = listening(&format!("card-{w}"));
        let draw = |app: &mut TimegrapherApp| {
            let mut out = None;
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, 820.0),
                    )),
                    ..Default::default()
                };
                out = Some(ctx.run(input, |ctx| app.panels(ctx)));
            }
            crate::app::tests::painted_text(&out.unwrap())
        };
        assert!(!draw(&mut app).contains(HELD_BUTTON), "not held, at {w}");
        press_esc(&mut app);
        assert!(draw(&mut app).contains(HELD_BUTTON), "held, at {w}");
    }
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 359 ask 2: a stand let go while held (Stop Test), then
/// released, turns nothing.
#[test]
fn a_stand_let_go_while_held_never_turns() {
    let log = Log::default();
    open_logging(&log);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.e_stop();
    let names = app.position_names;
    let mut s = app.held_if_stopped(TestStand::open(sim_stand(1), names, Default::default()));
    s.turn(Stop::from(Position::DialUp.core()));
    s.let_go();
    s.release();
    drop(s);
    assert!(log.lock().unwrap().is_empty(), "turned after Stop Test");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 359 ask 9: while held, the card's strip hatches the held
/// stretch as it grows, before All Clear.
#[test]
fn the_strip_hatches_the_held_stretch_while_held() {
    open_reads(None);
    let (mut app, _gone) = listening("hatch");
    let pressed = heard(&app);
    press_esc(&mut app);
    hear(&mut app, 5);
    let now = heard(&app);
    assert!(
        app.bench.take.masked.is_empty(),
        "not masked until All Clear"
    );
    assert!(
        app.masked_drawn().contains(&(pressed, now)),
        "{:?}",
        app.masked_drawn()
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3296 (Walter 254): a turn masked up to the E-STOP and the hold that
/// follows are one hatched stretch, with one "Masked" (Hugh 200: no
/// label of the hold's own).
#[test]
fn a_turn_masked_into_the_hold_is_one_hatched_stretch() {
    open_reads(None);
    let (mut app, _gone) = listening("joined");
    hear(&mut app, 3);
    let pressed = heard(&app);
    app.bench.take.masked = vec![(pressed - 2.0, pressed + 1.0)];
    press_esc(&mut app);
    hear(&mut app, 5);
    let now = heard(&app);
    assert_eq!(app.masked_drawn(), [(pressed - 2.0, now)]);
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Two held stations: the first couldn't be read back, the second was,
/// and is unticked to stay held.
fn one_known_one_not() -> TimegrapherApp {
    open_reads(Some("the stand isn't set up yet"));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.e_stop();
    app.e_stop_follow();
    app.stations.push(Station {
        stand: Some(sim_stand(2)),
        ..Default::default()
    });
    app.e_stop.as_mut().unwrap().rows.push(Row {
        station: 1,
        tick: false,
        read: Some(Read::Done(Ok(()))),
        unplugged: None,
    });
    open_reads(None);
    app
}

fn reading(app: &TimegrapherApp, row: usize) -> bool {
    let r = &app.e_stop.as_ref().unwrap().rows[row];
    matches!(r.read, Some(Read::Reading(_)))
}

/// Vernon 359 asks 10 and 11: while Set Up is open nothing is read back;
/// as it closes, only the stand not known is, the known one keeping its
/// read and tick.
#[test]
fn only_a_stand_not_known_is_read_back_and_only_as_set_up_closes() {
    let mut app = one_known_one_not();
    app.stands.setup = Some(crate::app::stand_setup::StandSetup::opening("Set Up"));
    for _ in 0..3 {
        app.e_stop_follow();
        assert!(!reading(&app, 0) && !reading(&app, 1), "read while open");
        let r = &app.e_stop.as_ref().unwrap().rows[0];
        assert!(matches!(r.read, Some(Read::Done(Err(_)))));
    }
    app.stands.setup = None;
    app.e_stop.as_mut().unwrap().set_up_open = true;
    app.e_stop_follow();
    let e = app.e_stop.as_ref().unwrap();
    assert!(
        matches!(e.rows[0].read, Some(Read::Done(Ok(())))),
        "the unknown one read back"
    );
    assert!(e.rows[0].tick);
    assert!(matches!(e.rows[1].read, Some(Read::Done(Ok(())))));
    assert!(!e.rows[1].tick, "the known one keeps its untick");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Walter 299 on #3687: a stand not known is read back as the sheet opens,
/// so one turned by hand meanwhile shows where it is. And with the sheet
/// closed and nobody at the window, frames still come, for a stand plugged
/// in again to be let go.
#[test]
fn a_held_stand_is_followed_with_the_sheet_closed_and_read_as_it_opens() {
    let mut app = one_known_one_not();
    let ctx = themed();
    let shown =
        |app: &mut TimegrapherApp| ctx.run(Default::default(), |ctx| app.all_clear_dialog(ctx));
    let mut wait = Duration::ZERO;
    for _ in 0..4 {
        let out = shown(&mut app);
        wait = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    }
    assert!(wait <= Duration::from_secs(2), "{wait:?}");
    let read = |app: &TimegrapherApp| {
        let r = &app.e_stop.as_ref().unwrap().rows[0].read;
        matches!(r, Some(Read::Done(Ok(()))))
    };
    assert!(!read(&app), "not read while closed");
    // Its port not free, it goes on saying why it isn't known.
    app.stands.finding = Some(mpsc::channel().1);
    app.e_stop.as_mut().unwrap().open = true;
    shown(&mut app);
    let known = app.row_words(0).unwrap();
    assert!(known.unknown(), "read during a look");
    app.stands.finding = None;
    app.e_stop.as_mut().unwrap().open = false;
    shown(&mut app);
    app.e_stop.as_mut().unwrap().open = true;
    shown(&mut app);
    assert!(read(&app));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Hugh 200 on #3290: All Clear's Set Up… on a row not known opens Set
/// Up for the held stand, though every other stand move is refused while
/// it is held (#3293); the stand stays held until All Clear.
#[test]
fn all_clears_set_up_opens_for_a_held_stand_not_known() {
    open_reads(Some("the stand isn't set up yet"));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands_found(crate::app::stand_row::tests::two_found());
    app.stations[0].stand = Some(sim_stand(1));
    app.e_stop();
    app.e_stop_follow();
    assert!(!app.row_words(0).unwrap().known);
    // Elsewhere, Set Up is refused while held.
    app.set_up_stand(&ctx, 0);
    assert!(app.stands.setup.is_none());
    app.e_stop.as_mut().unwrap().open = true;
    let sheet = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput { events, ..screen() };
        ctx.run(input, |ctx| app.all_clear_dialog(ctx))
    };
    sheet(&mut app, Vec::new());
    let out = sheet(&mut app, Vec::new());
    let at = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == SET_UP => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("the row's Set Up…");
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    sheet(
        &mut app,
        vec![egui::Event::PointerMoved(at), button(true), button(false)],
    );
    assert!(app.stands.setup.is_some(), "Set Up opened");
    assert!(app.e_stop_holds(0), "still held");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 245 point 4 on #3285: a cycled Power Reserve run held mid-visit
/// owes the visit the held stretch, to the end of its settle after All
/// Clear, and names no position inside it.
#[test]
fn a_cycled_visit_held_mid_visit_is_owed_its_time() {
    use timegrapher_core::power_reserve::cycle::Cycle;
    open_reads(None);
    let (mut app, _gone) = listening("cycle");
    let mut t = crate::reserve::Test::new(Position::DialUp, true, String::new(), 0.0);
    let (du, dd) = (Position::DialUp.core(), Position::DialDown.core());
    t.cycle = Cycle::start(&[du, dd], 10.0, 600.0, 0.0);
    app.bench.test.reserve = Some(t);
    let pressed = heard(&app);
    press_esc(&mut app);
    let cycle = |a: &TimegrapherApp| a.bench.test.reserve.as_ref().unwrap().cycle.clone();
    assert!(cycle(&app).unwrap().is_held());
    hear(&mut app, 5);
    let cleared = heard(&app);
    app.all_clear();
    let c = cycle(&app).unwrap();
    assert!(!c.is_held());
    let settled = cleared + 10.0;
    assert_eq!(c.visits()[0].held, [(pressed, settled)]);
    assert!(app.bench.take.masked.contains(&(pressed, settled)));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Walter 255 and Norm 249 on #3292: a test held while settling settles
/// its own Settle after All Clear, counting down once, then measures.
#[test]
fn a_test_held_while_settling_settles_once_after_all_clear() {
    open_reads(None);
    let (mut app, _gone) = listening("settling");
    let mut t = guided::Test::new().timed(20.0, 60.0);
    let began = heard(&app);
    assert_eq!(t.tick(began), guided::Phase::Settling(20.0));
    app.bench.test.guided = Some(t);
    hear(&mut app, 5);
    press_esc(&mut app);
    hear(&mut app, 10);
    let cleared = heard(&app);
    app.all_clear();
    let t = app.bench.test.guided.as_mut().unwrap();
    assert_eq!(t.settling_left(cleared), Some(20.0));
    let left: Vec<f64> = (0..20)
        .map(|s| t.settling_left(cleared + s as f64).unwrap())
        .collect();
    assert!(left.windows(2).all(|w| w[1] < w[0]), "{left:?}");
    assert_eq!(t.tick(cleared + 20.0), guided::Phase::Measuring(0.0));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3298 (Walter 257): nothing is read in the hold while held, as after
/// All Clear, when it is masked.
#[test]
fn nothing_is_read_in_the_hold_while_held() {
    open_reads(None);
    let (mut app, _gone) = listening("unread");
    hear(&mut app, 10);
    let pressed = heard(&app);
    press_esc(&mut app);
    hear(&mut app, 30);
    let read_in = |app: &TimegrapherApp, a: f64, b: f64| {
        let live = app.bench.recording.live.as_ref().unwrap();
        (live.trend(app.bench.take.average_s).into_iter())
            .filter(|p| p.t > a && p.t <= b)
            .filter(|p| p.amplitude_deg.is_some() || p.rate_s_per_day.is_some())
            .count()
    };
    let now = heard(&app);
    assert_eq!(read_in(&app, pressed + 1.0, now), 0, "read while held");
    app.all_clear();
    assert_eq!(read_in(&app, pressed + 1.0, now), 0, "read after All Clear");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 365 on #3299: after All Clear the engine reads again, the
/// hold's open mask gone, even with no sound heard since the press.
#[test]
fn the_engine_reads_again_after_all_clear() {
    open_reads(None);
    let (mut app, _gone) = listening("again");
    hear(&mut app, 10);
    press_esc(&mut app);
    hear(&mut app, 0);
    let cleared = heard(&app);
    app.all_clear();
    hear(&mut app, 60);
    let live = app.bench.recording.live.as_ref().unwrap();
    let read = (live.trend(app.bench.take.average_s).into_iter())
        .filter(|p| p.t > cleared + 30.0)
        .filter(|p| p.amplitude_deg.is_some())
        .count();
    assert!(read > 0, "nothing read after All Clear");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3300 (Walter 258): stopped while held, the cards say the end is
/// masked, as the Tick Tock Profile does, not that no beats were heard.
#[test]
fn stopped_while_held_the_cards_say_masked() {
    use timegrapher_core::measure::Wait;
    open_reads(None);
    let (mut app, _gone) = listening("stopheld");
    hear(&mut app, 28);
    let pressed = heard(&app);
    press_esc(&mut app);
    hear(&mut app, 30);
    app.stop();
    let masked = Some((Wait::Masked.title(), Wait::Masked.text()));
    let r = app.card_reading();
    assert_eq!(app.waiting(r.as_ref()), masked);
    // The strip moved back into the hold: Masked, not a settle counted
    // inside it (Walter 260 on #3302).
    for back in [5.0, 17.0, 28.0] {
        app.bench.panes_view.strip_end = Some(pressed + 30.0 - back);
        let r = app.card_reading();
        assert_eq!(app.waiting(r.as_ref()), masked, "{back} s back");
    }
    // Before the press, the cards read that moment's figures, not the
    // newest moment's Masked (Vernon 367 ask 3).
    app.bench.panes_view.strip_end = Some(pressed - 5.0);
    let r = app.card_reading();
    assert_eq!(app.waiting(r.as_ref()), None, "5 s before the press");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3460, #3821: live and held, the cards say Masked, as the strip does,
/// for as long as it is held: no settle counted down again and again.
/// After All Clear they count it once.
#[test]
fn live_and_held_the_cards_say_masked_then_count_one_settle() {
    use timegrapher_core::measure::Wait;
    open_reads(None);
    let (mut app, _gone) = listening("liveheld");
    hear(&mut app, 28);
    press_esc(&mut app);
    let title = |a: &TimegrapherApp| a.cards_unheard().expect("a wait").0;
    let table = app.free_table(&egui::Context::default()).expect("a table");
    for _ in 0..30 {
        hear(&mut app, 1);
        assert_eq!(title(&app), Wait::Masked.title());
        let m = app.free_marks(&table);
        let whole = app.bench.session.settle_len();
        assert_eq!(m.settling.map(|r| r.1), Some(whole));
        // Its hover promises no reading in so many seconds (#3975).
        assert_eq!(
            m.settling_hover(whole),
            timegrapher_core::measure::SETTLE_NOT_COUNTED
        );
    }
    app.all_clear();
    hear(&mut app, 1);
    let m = app.free_marks(&table);
    let left = m.settling.expect("settling").1;
    assert_eq!(
        m.settling_hover(left),
        Wait::Settling { left_s: left }.text()
    );
    let mut left = f64::INFINITY;
    while let Some(now) = app.settle_count() {
        assert!(now < left, "{now} s after {left} s");
        assert!(title(&app).starts_with("Settling, "), "{}", title(&app));
        left = now;
        hear(&mut app, 1);
    }
    assert!(left <= 1.5, "to its end: {left} s");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3609: one Esc stops all twice, as it is read and at the frame's end,
/// and is logged once; the next, after All Clear, again.
#[test]
fn one_esc_is_logged_once() {
    let logged = || {
        crate::applog::SAID.with(|s| {
            (s.borrow().iter())
                .filter(|l| l.contains("E-STOP:"))
                .count()
        })
    };
    open_reads(None);
    let (mut app, _gone) = listening("loggedonce");
    for presses in 1..3 {
        press_esc(&mut app);
        app.e_stop_over_the_frame(true);
        assert_eq!(logged(), presses);
        app.all_clear();
    }
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Still listening after All Clear, the strip moved back into the old
/// hold: Masked (Vernon 367 ask 2).
#[test]
fn listening_on_the_cards_say_masked_back_in_the_hold() {
    use timegrapher_core::measure::Wait;
    open_reads(None);
    let (mut app, _gone) = listening("backhold");
    hear(&mut app, 28);
    let pressed = heard(&app);
    press_esc(&mut app);
    hear(&mut app, 10);
    app.all_clear();
    hear(&mut app, 40);
    let masked = Some((Wait::Masked.title(), Wait::Masked.text()));
    app.bench.panes_view.strip_end = Some(pressed + 5.0);
    let r = app.card_reading();
    assert_eq!(app.waiting(r.as_ref()), masked);
    // A move's settle masked by hand, looked back on while listening:
    // Masked, not the settle counted inside the mask.
    let moved = heard(&app);
    app.bench.session.start_settle(moved);
    app.set_masked(vec![(moved, moved + 10.0)]);
    hear(&mut app, 30);
    app.bench.panes_view.strip_end = Some(moved + 5.0);
    let r = app.card_reading();
    assert_eq!(app.waiting(r.as_ref()), masked, "in a masked settle");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Each All Clear row names one station: its mark before its name
/// (#3225).
#[test]
fn each_all_clear_row_marks_its_station() {
    open_reads(Some("no answer from bus ID 1"));
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app.stations[0].colour = Some(crate::settings::Tape::Violet);
    app.e_stop();
    app.e_stop.as_mut().unwrap().open = true;
    let _ = ctx.run(screen(), |ctx| app.all_clear_dialog(ctx));
    let out = ctx.run(screen(), |ctx| app.all_clear_dialog(ctx));
    let violet = crate::app::stations::tape_in(crate::settings::Tape::Violet);
    let name = app.station_title(0);
    assert!(crate::app::stations::marked(&out, &name, violet));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3303 (Walter 260): stopped while held, the status bar has no chip
/// saying the beats span too little: the moment is masked, not short.
#[test]
fn stopped_while_held_no_short_span_chip() {
    open_reads(None);
    let (mut app, _gone) = listening("nochip");
    hear(&mut app, 28);
    press_esc(&mut app);
    hear(&mut app, 30);
    app.stop();
    let limits = app.status_limits();
    assert!(
        !limits.iter().any(|(w, _)| w.contains("of beats")),
        "{limits:?}"
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3305 (Walter 260): Esc after a turn has settled, then Stop while
/// held: the stretch read before the press stays the position's, not
/// Settling, and its readings stay.
#[test]
fn stopped_while_held_the_time_read_before_stays_the_positions() {
    let log = Log::default();
    open_logging(&log);
    let (mut app, _gone) = listening("before");
    app.stands.lister = |ids| {
        (ids.iter())
            .map(|id| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand A".into(),
                detail: String::new(),
                set_up: true,
            })
            .collect()
    };
    hear(&mut app, 25);
    let was = app.shown_position();
    let to = Position::TEN.into_iter().find(|p| *p != was).unwrap();
    app.pick_position(to);
    hear(&mut app, 6);
    wait("never arrived", || {
        app.follow_card_turn();
        app.bench.test.card_turn.is_none()
    });
    let arrived = heard(&app);
    hear(&mut app, 60);
    let pressed = heard(&app);
    press_esc(&mut app);
    hear(&mut app, 10);
    app.stop();
    let settle = app.bench.session.settle_len();
    assert!(
        app.ended_in_settle().is_empty(),
        "{:?}",
        app.ended_in_settle()
    );
    let settles = app.strip_settles();
    assert!(
        settles
            .iter()
            .all(|s| s.1 <= arrived + settle + 1e-6 || s.0 >= pressed),
        "{settles:?}"
    );
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Norm 256 on #3328: Esc while the arrival's settle still runs, then
/// Stop: nothing was read before the press, so the stretch still ended
/// in settle.
#[test]
fn esc_inside_the_arrivals_settle_then_stop_still_ended_in_settle() {
    let log = Log::default();
    open_logging(&log);
    let (mut app, _gone) = listening("inside");
    app.stands.lister = |ids| {
        (ids.iter())
            .map(|id| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand A".into(),
                detail: String::new(),
                set_up: true,
            })
            .collect()
    };
    hear(&mut app, 25);
    let was = app.shown_position();
    let to = Position::TEN.into_iter().find(|p| *p != was).unwrap();
    app.pick_position(to);
    hear(&mut app, 6);
    wait("never arrived", || {
        app.follow_card_turn();
        app.bench.test.card_turn.is_none()
    });
    let settle = app.bench.session.settle_len();
    hear(&mut app, (settle / 2.0) as usize);
    press_esc(&mut app);
    hear(&mut app, 10);
    app.stop();
    let ended = app.ended_in_settle();
    assert!(ended.iter().any(|e| e.2 == to), "{ended:?}");
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Vernon 379 on #3328: Esc, Stop while held, All Clear, then listening
/// again: the hold's settle went with the hold, and so did its end, so
/// live reads from the resume, as the strip draws it.
#[test]
fn listening_again_after_a_stop_while_held_reads_from_the_resume() {
    open_reads(None);
    let (mut app, _gone) = listening("again");
    hear(&mut app, 28);
    press_esc(&mut app);
    hear(&mut app, 5);
    app.stop();
    let agree = |app: &TimegrapherApp, t: f64| {
        let s = &app.bench.session;
        assert_eq!(
            s.settle_to().is_some_and(|to| t < to),
            s.settling_at(t),
            "at {t}: settle_to {:?}, settles {:?}",
            s.settle_to(),
            s.settles()
        );
    };
    agree(&app, heard(&app));
    app.all_clear();
    app.bench.session.resume("test").unwrap();
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(2.0);
    app.bench.session.resumed_at(live.duration_s());
    hear(&mut app, 5);
    agree(&app, heard(&app));
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3329 (Walter 272): a stopped take, the strip moved back into a stand
/// turn's masked stretch: the cards say Masked, not Listening, even where
/// the reading is still within its first seconds after a break.
#[test]
fn a_stopped_take_moved_back_into_a_turn_says_masked() {
    use timegrapher_core::measure::Wait;
    let log = Log::default();
    open_logging(&log);
    let (mut app, _gone) = listening("turnback");
    app.stands.lister = |ids| {
        (ids.iter())
            .map(|id| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand A".into(),
                detail: String::new(),
                set_up: true,
            })
            .collect()
    };
    hear(&mut app, 25);
    let turned = heard(&app);
    let was = app.shown_position();
    let to = Position::TEN.into_iter().find(|p| *p != was).unwrap();
    app.pick_position(to);
    hear(&mut app, 30);
    wait("never arrived", || {
        app.follow_card_turn();
        app.bench.test.card_turn.is_none()
    });
    hear(&mut app, 40);
    app.stop();
    let masked = Some((Wait::Masked.title(), Wait::Masked.text()));
    for back in [5.0, 15.0, 29.0] {
        app.bench.panes_view.strip_end = Some(turned + back);
        let r = app.card_reading();
        assert_eq!(app.cards_state(r).2, masked, "{back} s into the turn");
    }
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// #3359 (Hugh 211): turning, the card's red button reads Stop Esc;
/// held, All Clear…; each on one line, whole, inside the same rect, at
/// 800, 1000 and 2560 wide.
#[test]
fn the_cards_red_button_keeps_one_line_and_one_width() {
    for (w, h) in [(800.0, 820.0), (1000.0, 820.0), (2560.0, 1440.0)] {
        let stop = Arc::new(AtomicBool::new(false));
        let log = Log::default();
        {
            let (log, stop) = (Arc::clone(&log), Arc::clone(&stop));
            OPENER.with(|o| {
                *o.borrow_mut() = Some(Arc::new(move || {
                    Ok(Box::new(Slow {
                        log: Arc::clone(&log),
                        stop: Arc::clone(&stop),
                        first: true,
                        unread: None,
                        unconfirmed: false,
                    }) as Box<dyn Drive>)
                }))
            });
        }
        let (mut app, _gone) = listening(&format!("width-{w}"));
        app.stands.lister = |ids| {
            (ids.iter())
                .map(|id| timegrapher_core::stand::pairing::FoundStand {
                    id: id.clone(),
                    name: "Stand A".into(),
                    detail: String::new(),
                    set_up: true,
                })
                .collect()
        };
        let was = app.shown_position();
        let to = Position::TEN.into_iter().find(|p| *p != was).unwrap();
        app.pick_position(to);
        wait("the stand never began", || {
            app.follow_card_turn();
            !log.lock().unwrap().is_empty()
        });
        let ctx = themed();
        let turning = red_button(&mut app, &ctx, (w, h), super::position_card::STOP_BUTTON);
        press_esc(&mut app);
        stop.store(true, Ordering::Relaxed);
        let held = red_button(&mut app, &ctx, (w, h), HELD_BUTTON);
        assert_eq!(turning.width(), held.width(), "at {w}");
    }
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// The red button drawn around `label` in the whole window at `size`,
/// after checking the label is laid out whole on one line inside it.
fn red_button(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    size: (f32, f32),
    label: &str,
) -> egui::Rect {
    let mut out = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(size.0, size.1),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let shapes = out.unwrap().shapes;
    let text = (shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {label} at {}", size.0));
    let rows = &text.galley.rows;
    assert_eq!(rows.len(), 1, "{label} wraps at {}", size.0);
    let glyphs: String = rows[0].glyphs.iter().map(|g| g.chr).collect();
    assert_eq!(glyphs, label, "{label} cut at {}", size.0);
    let bounds = text.galley.rect.translate(text.pos.to_vec2());
    let red = theme::palette(ctx.style().visuals.dark_mode).bad;
    (shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == red && r.rect.contains_rect(bounds) => Some(r.rect),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{label} outside its red rect at {}", size.0))
}

/// #3359 (Vernon 392 ask 2): words too wide for the red button's rect,
/// as a longer translation or a zoomed card, stay on one line, cut with
/// "…", never wrapped.
#[test]
fn a_red_button_too_narrow_for_its_words_cuts_them_on_one_line() {
    let ctx = themed();
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(40.0, 24.0));
            super::position_card::red_button(ui, rect, HELD_BUTTON);
        });
    });
    let text = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == HELD_BUTTON => Some(t.clone()),
            _ => None,
        })
        .expect("the button's words");
    let rows = &text.galley.rows;
    assert_eq!(rows.len(), 1, "wrapped");
    let shown: String = rows[0].glyphs.iter().map(|g| g.chr).collect();
    assert!(
        shown.ends_with('…') && shown != HELD_BUTTON,
        "not cut: {shown}"
    );
}
