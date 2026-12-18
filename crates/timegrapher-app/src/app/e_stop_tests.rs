//! The E-STOP and All Clear (#3285): Esc is caught before egui reads the
//! input and does nothing else; it stops a stand's turn part way and
//! holds it, with nothing more asked of it, until All Clear finishes the
//! turn; an unticked stand stays held; a stand that can't be read back
//! can't be resumed; the held stretch is masked.

use super::*;
use crate::app::stand_row::tests::sim_stand;
use crate::app::stand_turn::tests::OPENER;
use crate::app::stand_turn::Drive;
use crate::app::tests::{queued_capture, screen, synthetic, themed};
use crate::settings::Station;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use timegrapher_core::stand::setup;
use timegrapher_core::stop::Stop;

type Log = Arc<Mutex<Vec<String>>>;

/// A stand in a test: its first turn runs until `stop` is set, as a long
/// move core stops part way; the rest arrive at once. Its read-back
/// fails with `unread` when set.
struct Slow {
    log: Log,
    stop: Arc<AtomicBool>,
    first: bool,
    unread: Option<String>,
}

impl Drive for Slow {
    fn turn(&mut self, to: Stop) -> Result<(), String> {
        let name = to.short_in(Default::default());
        self.log.lock().unwrap().push(format!("turn {name}"));
        if std::mem::take(&mut self.first) {
            let began = Instant::now();
            while !self.stop.load(Ordering::Relaxed) && began.elapsed() < Duration::from_secs(20) {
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
    fn reading_ends(&mut self, _label: &str) -> Option<String> {
        None
    }
    fn confirmed(&self) -> bool {
        true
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
    fn confirm(&mut self) {}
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

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(began.elapsed() < Duration::from_secs(5), "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Stands opened on this thread, the E-STOP's read-backs among them,
/// read back as `unread` says.
fn open_reads(unread: Option<&str>) {
    let unread = unread.map(str::to_string);
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            Ok(Box::new(Slow {
                log: Log::default(),
                stop: Arc::new(AtomicBool::new(true)),
                first: false,
                unread: unread.clone(),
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
    };
    app.test_stand_turns(TestStand::with(stop, move || Ok(Box::new(slow))));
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
