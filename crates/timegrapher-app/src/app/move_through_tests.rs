//! A whole-sphere Positions Test on the Bench (#3064), with a stand of the
//! test's own in core's place: its pick, its limits, its move-through, and
//! its rounds from the first position to the take opened again.

use super::*;
use crate::app::card_turn::tests::{follow_until_let_go, idle};
use crate::app::not_known::tests::{opened, Heard};
use crate::app::stand_turn::tests::{
    begun, open_fakes, open_fakes_failing_at, open_fakes_holding, ready, Log, OPENER, OUT_OF_REACH,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use timegrapher_core::session::Position as Stand;
use timegrapher_core::sphere::SphereTable;
use timegrapher_core::stop::Stop;
use timegrapher_core::synth::{generate, SynthConfig};

const SIZE: SphereSize = SphereSize::P26;

/// The stops the move-through goes to, and back to 6 Down, as the stand's
/// log has them.
fn turns(stops: &[Stop]) -> Vec<String> {
    // Leaning ones without their angles, as the stand's log has them.
    let code = |s: &Stop| {
        let code = s.key().unwrap().code();
        format!("turn {}", code.split(" (").next().unwrap())
    };
    stops.iter().map(code).collect()
}

fn way() -> Vec<String> {
    let mut way = SIZE.move_through();
    way.extend(SIZE.stops().into_iter().next());
    turns(&way)
}

/// Where in the move-through [`named`] is.
const NAMED: usize = 10;

/// A position of the move-through with a name, as the stand's fakes fail
/// or hold at only those.
fn named() -> Stand {
    let stop = &SIZE.move_through()[NAMED];
    assert!(stop.position().is_some(), "{stop:?}");
    stop.key().unwrap()
}

/// A Positions Test set up with a whole-sphere test picked, its stand's
/// answers logged.
fn set_up(open: impl Fn(&Log)) -> (TimegrapherApp, Log) {
    let (mut app, log) = ready(NewTake::Positions, open);
    app.stands.lister = |ids| {
        ids.iter()
            .map(crate::app::card_turn::tests::found)
            .collect()
    };
    app.bench.test.test_sphere = Some(SIZE);
    assert_eq!(app.next_sphere(), Some(SIZE));
    (app, log)
}

/// Start Test sends the stand to every position once, in order of
/// rotation, then to 6 Down, with nothing listening; there it waits, and
/// Start Listening begins round 1.
#[test]
fn start_test_goes_to_every_position_then_waits_at_6_down() {
    let (mut app, log) = set_up(open_fakes);
    app.start_ready_test();
    assert!(app.moving_through() && !app.position_editable());
    let why = app.start_test_why_not();
    assert_eq!(why.as_deref(), Some(STILL_MOVING), "Start Listening waits");
    follow_until_let_go(&mut app, None);
    app.follow_move_through();
    assert_eq!(*log.lock().unwrap(), way());
    assert!(app.bench.recording.live.is_none(), "nothing listened to");
    assert!(app.move_through().is_some_and(|m| m.done && m.been == 26));
    assert_eq!(app.ready_test(), Some(NewTake::Positions), "waits");
    assert_eq!(app.shown_position(), Position::CrownRight, "6 Down");
    assert_eq!(app.start_test_why_not(), None);
    let _gone = begun(&mut app, "sphere-listen");
    assert!(app.move_through().is_none());
    let test = app.positions_test().expect("round 1");
    assert_eq!(test.sphere_size(), Some(SIZE));
    assert_eq!(test.order().len(), 52);
}

/// Skip, from the start, goes straight to round 1: the stand ends the turn
/// under way, so its position stays known, and goes nowhere else of the
/// move-through.
#[test]
fn skip_goes_straight_to_round_1() {
    let held = Arc::new(AtomicBool::new(false));
    let (mut app, log) = set_up(|log| open_fakes_holding(log, named(), &held));
    app.start_ready_test();
    wait(&mut app, "never got there", |a| {
        a.move_through().unwrap().been == NAMED
    });
    let to = Position::of_core(named()).unwrap();
    assert_eq!(app.shown_position(), to, "the card says where it goes");
    use crate::app::recording::opening::HOLD_OPEN;
    HOLD_OPEN.with(|h| h.set(true));
    let arrives = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        held.store(true, Ordering::SeqCst);
    });
    app.skip_move_through();
    assert!(app.moving_through(), "the turn under way isn't cut short");
    wait(&mut app, "never skipped", |a| a.move_through().is_none());
    arrives.join().unwrap();
    assert_eq!(app.shown_position(), to, "where the turn ended");
    assert!(!app.position_not_known());
    HOLD_OPEN.with(|h| h.set(false));
    assert!(app.move_through().is_none() && app.bench.test.card_turn.is_none());
    assert_eq!(app.bench.test.ready_while_opening, Some(NewTake::Positions));
    assert_eq!(log.lock().unwrap()[..], way()[..=NAMED]);
}

/// Start Test while the Current Position card's stand still turns lets that
/// stand go before the move-through opens it, as its port opens once, and
/// knows the watch where that turn began.
#[test]
fn start_test_lets_the_cards_turn_go_first() {
    let held = Arc::new(AtomicBool::new(false));
    let (mut app, log) = set_up(|log| open_fakes_holding(log, named(), &held));
    // Each stand open has the log: one more of it is one more open.
    let opens = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (seen, kept) = (Arc::clone(&opens), Arc::clone(&log));
    let open = OPENER.with(|o| o.borrow_mut().take()).unwrap();
    OPENER.with(|o| {
        *o.borrow_mut() = Some(Arc::new(move || {
            seen.lock().unwrap().push(Arc::strong_count(&kept));
            open()
        }));
    });
    let was = app.shown_position();
    app.pick_position(Position::of_core(named()).unwrap());
    wait(&mut app, "never turned", |_| {
        !log.lock().unwrap().is_empty()
    });
    let arrives = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        held.store(true, Ordering::SeqCst);
    });
    app.start_ready_test();
    assert!(app.moving_through(), "{:?}", app.message);
    assert_eq!(app.card_has_watch_at(), was);
    wait(&mut app, "never opened", |_| {
        opens.lock().unwrap().len() == 2
    });
    arrives.join().unwrap();
    let opens = opens.lock().unwrap().clone();
    assert_eq!(opens[0], opens[1], "one open at a time");
}

/// After an E-STOP in the move-through, All Clear leaves it to the banner
/// to say where the stand goes.
#[test]
fn all_clear_in_the_move_through_names_no_other_position() {
    let held = Arc::new(AtomicBool::new(false));
    let (mut app, _) = set_up(|log| open_fakes_holding(log, named(), &held));
    app.start_ready_test();
    wait(&mut app, "never got there", |a| {
        a.move_through().unwrap().been == NAMED
    });
    app.e_stop();
    held.store(true, Ordering::SeqCst);
    wait(&mut app, "never held", |a| {
        a.bench_stands().iter().any(|s| s.held_at.is_some())
    });
    assert!(app.message.is_some(), "held");
    app.all_clear();
    assert!(app.message.is_none(), "{:?}", app.message);
    assert!(app.moving_through(), "it goes on");
}

/// Frames until `done`.
fn wait(app: &mut TimegrapherApp, never: &str, done: impl Fn(&mut TimegrapherApp) -> bool) {
    let began = std::time::Instant::now();
    while !done(app) {
        assert!(began.elapsed().as_secs() < 60, "{never}");
        app.follow_card_turn();
        app.follow_move_through();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// A stand whose limits leave a position out moves nothing: Start Test is
/// greyed and says which.
#[test]
fn a_position_out_of_reach_moves_nothing() {
    let (mut app, log) = set_up(open_fakes);
    let why = "the stand can't reach 4 Down".to_string();
    OUT_OF_REACH.with(|r| *r.borrow_mut() = Some(why));
    let said = app.start_test_why_not();
    assert_eq!(said.as_deref(), Some("The stand can't reach 4 Down"));
    app.start_ready_test();
    assert!(app.move_through().is_none() && app.bench.test.card_turn.is_none());
    // The six positions are another test's.
    app.bench.test.test_sphere = None;
    assert_eq!(app.start_test_why_not(), None);
    OUT_OF_REACH.with(|r| *r.borrow_mut() = None);
    assert!(log.lock().unwrap().is_empty());
}

/// A turn that fails ends the move-through with its reason said, and the
/// test still set up; Cancel Test ends it and the stand's turn with it.
#[test]
fn a_failed_turn_and_cancel_test_end_the_move_through() {
    let (mut app, log) = set_up(|log| open_fakes_failing_at(log, named()));
    app.start_ready_test();
    follow_until_let_go(&mut app, None);
    app.follow_move_through();
    assert!(app.move_through().is_none());
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    assert!(
        app.message.as_ref().is_some_and(|m| m.1),
        "{:?}",
        app.message
    );
    assert!(log.lock().unwrap().len() <= NAMED + 1);

    let held = Arc::new(AtomicBool::new(false));
    let (mut app, _) = set_up(|log| open_fakes_holding(log, named(), &held));
    app.start_ready_test();
    held.store(true, Ordering::SeqCst);
    app.leave_ready_test();
    assert!(app.move_through().is_none() && app.bench.test.card_turn.is_none());
    assert!(app.ready_test().is_none() && app.position_editable());
}

/// The pick is the next test's only at a station with a stand, at full
/// wind, and never a plan's; it is kept in the settings beside the
/// positions picked.
#[test]
fn the_pick_needs_a_stand_and_full_wind_and_is_kept() {
    let (mut app, _) = set_up(open_fakes);
    let named = |app: &TimegrapherApp| app.next_list();
    assert_eq!(named(&app), (guided::List::Sphere(SIZE), false));
    let kept = serde_json::to_string(&app.settings()).unwrap();
    assert!(kept.contains(r#""test_sphere":26"#), "{kept}");
    let other = kept.replace(r#""test_sphere":26"#, r#""test_sphere":27"#);
    let other: Settings = serde_json::from_str(&other).unwrap();
    assert_eq!(other.test_sphere, None, "a size this build doesn't know");
    let back: Settings = serde_json::from_str(&kept).unwrap();
    assert_eq!(back.test_sphere, Some(SIZE));

    app.bench.test.guided_after = true;
    assert_eq!(app.next_sphere(), None, "24 Hours After");
    app.bench.test.guided_after = false;
    app.station_mut().stand = None;
    assert_eq!(app.next_sphere(), None, "no stand");
    assert_eq!(named(&app).0, guided::List::Six, "the positions picked");
}

/// A click on the last text drawn `words` in the Positions menu, which
/// its button opens.
fn click_menu(app: &mut TimegrapherApp, ctx: &egui::Context, words: &str) {
    click_in(app, ctx, words, |app, ui| app.positions_list(ui, false));
}

/// A click on the last text drawn `words` in what `draw` draws, and every
/// text drawn after it.
fn click_in(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    words: &str,
    draw: fn(&mut TimegrapherApp, &mut egui::Ui),
) -> Vec<String> {
    let mut frame = |events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                [1000.0, 700.0].into(),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
        })
    };
    frame(vec![]);
    let at = (frame(vec![]).shapes.iter().rev())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{words:?} isn't drawn"));
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
        frame(vec![e]);
    }
    let texts = frame(vec![]).shapes;
    (texts.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// The Positions menu opens with the test set up, and no longer once the
/// stand goes through the positions of the size picked.
#[test]
fn the_menu_is_fixed_in_the_move_through() {
    let held = Arc::new(AtomicBool::new(false));
    let (mut app, _) = set_up(|log| open_fakes_holding(log, named(), &held));
    let opens = |app: &mut TimegrapherApp| {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let drawn = click_in(app, &ctx, "26", TimegrapherApp::positions_settings);
        drawn.iter().any(|t| t == "50 Positions")
    };
    assert!(opens(&mut app));
    app.start_ready_test();
    assert!(app.moving_through());
    assert!(!opens(&mut app));
    held.store(true, Ordering::SeqCst);
}

/// Cancel Test part way through the move-through leaves the card where the
/// stand last had the watch, not where it was going.
#[test]
fn cancel_test_part_way_leaves_the_card_where_the_watch_was() {
    let held = Arc::new(AtomicBool::new(false));
    let (mut app, _) = set_up(|log| open_fakes_holding(log, named(), &held));
    app.start_ready_test();
    wait(&mut app, "never got there", |a| {
        a.move_through().unwrap().been == NAMED
    });
    assert_eq!(app.shown_position().core(), named(), "going there");
    let arrives = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        held.store(true, Ordering::SeqCst);
    });
    app.leave_ready_test();
    arrives.join().unwrap();
    let last = SIZE.move_through()[NAMED - 1].key().unwrap();
    assert_eq!(app.shown_position().core(), last);
}

/// A size clicked in the menu is the next test; a position ticked there goes
/// back to positions picked by hand.
#[test]
fn the_menu_picks_a_sphere_and_a_tick_goes_back() {
    let (mut app, _) = set_up(open_fakes);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    app.bench.test.test_sphere = None;
    click_menu(&mut app, &ctx, "6");
    click_menu(&mut app, &ctx, "50 Positions");
    assert_eq!(app.next_sphere(), Some(SphereSize::P50));
    // The menu stays open between two picks.
    click_menu(&mut app, &ctx, "Dial Up");
    assert_eq!(app.next_sphere(), None);
    assert_eq!(app.next_positions().0, [Position::DialUp]);
}

const SETTLE: f64 = 1.0;
/// Well over the 10 s a rate needs.
const EACH: f64 = 13.0;
/// The rate changes this much an hour, s/d.
const DRIFT: f64 = 36.0;

/// A whole-sphere test, each position at a rate of its own on a watch that
/// drifts, heard until `visits` are measured and part of the next, or to its
/// own end.
fn heard(tag: &str, visits: Option<usize>) -> Heard {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    app.list_stands();
    app.bench.take.bph = Some(28_800);
    app.bench.take.position = Position::CrownLeft;
    app.bench.test.test_sphere = Some(SIZE);
    let mut b = Heard::from(app, tag);
    b.app.bench.session.set_settle_s(SETTLE);
    b.app.bench.test.guided_measure_s = EACH;
    b.app.begin_guided_test(guided::Kind::Positions, None, true);
    let order: Vec<Stand> = SIZE.stops().iter().filter_map(Stop::key).collect();
    while let Some(test) = (b.app.bench.test.guided.as_ref()).filter(|t| t.readings.is_none()) {
        if test.stand_moving {
            // The sound of the turn, which is read for no position.
            b.hears(0.25);
            b.app.follow_stand();
            std::thread::sleep(std::time::Duration::from_millis(5));
            continue;
        }
        let (step, measured) = (test.step, test.stretches().len());
        if measured > step {
            b.hears(0.25);
            b.app.guided_follow();
            b.app.follow_stand();
            continue;
        }
        let last = visits == Some(measured);
        let p = order
            .iter()
            .position(|k| *k == test.position().core())
            .unwrap();
        // Every second visit a little off, and the last of round 2 by far
        // more.
        let slipped = match step {
            51 => 25.0,
            26..51 => 4.0 - 8.0 * (p % 2) as f64,
            _ => 0.0,
        };
        let now = b.now();
        let rate = 3.0 * p as f64 + slipped + DRIFT * now / 3600.0;
        let cfg = SynthConfig {
            duration_s: if last { 6.0 } else { SETTLE + EACH + 0.5 },
            ..Default::default()
        };
        b.hears_sound(&generate(&cfg, |_| 280.0, |_| rate).samples);
        if last {
            b.app.stop_test();
            break;
        }
        b.app.guided_follow();
        b.app.follow_stand();
    }
    b
}

/// Wait for what Stop and a save read again.
fn read_through(app: &mut TimegrapherApp) {
    let began = std::time::Instant::now();
    while app.stop_read_waits().is_some()
        || app.results_reading()
        || app.bench.recording.batch.is_some()
        || (app.bench.test.guided.as_ref()).is_some_and(guided::Test::reads_saved)
    {
        assert!(began.elapsed().as_secs() < 300, "never read");
        app.poll();
        app.poll_stop_read();
        app.guided_tick(&egui::Context::default());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Every figure of `t` as its copy gives it.
fn figures(t: &SphereTable) -> Vec<String> {
    let signed = |v: Option<f64>| v.map_or("—".into(), |v| format!("{v:.1}"));
    let mut all = vec![format!("{:?}", t.sphere_note), t.drift.clone()];
    all.extend(
        t.summary()
            .iter()
            .map(|(n, f)| format!("{n} {}", f.map(signed).join(" "))),
    );
    all.extend(t.rows.iter().map(|r| {
        let f = r.figures.map(|f| {
            [f.1, f.2, f.3.map(|b| b * 10.0), f.5.rate]
                .map(signed)
                .join(" ")
        });
        format!("{} {f:?}", r.position.code())
    }));
    all
}

/// The whole test through its rounds: the third visits asked once, as
/// round 2 ends, for the position whose two visits differ, here the one
/// round 2 ended in, so the watch isn't moved between two visits; one
/// recording a visit in the take all the same; and the take opened again
/// shows the live test's figures, from its file, read again from its sound
/// by another engine, and as an ordinary test where the file says nothing
/// of a sphere.
#[test]
fn a_test_through_its_rounds_opens_with_its_own_figures() {
    let mut b = heard("sphere-rounds", None);
    let slipped = SIZE.two_rounds()[51].key().unwrap();
    let test = b.app.bench.test.guided.as_ref().unwrap();
    let visited: Vec<Stand> = test.stretches().iter().map(|s| s.0.core()).collect();
    assert!(visited.len() > 52, "{visited:?}");
    let third = &visited[52..];
    assert_eq!(third, [slipped], "where round 2 ended");
    // The stand slipped in one visit of round 2.
    let flagged = visited[30];
    let moved = timegrapher_core::stand::note::Fault::Moved {
        deg: 2.0,
        allowed_deg: 1.0,
    };
    let test = b.app.bench.test.guided.as_mut().unwrap();
    test.note_stand(30, moved.clone());
    read_through(&mut b.app);
    let (at, manifest) = b.saved("kept");
    read_through(&mut b.app);
    let live = b
        .app
        .bench
        .test
        .guided
        .as_ref()
        .unwrap()
        .sphere_table()
        .unwrap();
    assert_eq!(live.rows.iter().filter(|r| r.figures.is_some()).count(), 26);
    assert!(
        live.drift.starts_with("Corrected for a drift of +"),
        "{}",
        live.drift
    );
    assert!(live.sphere_average[0].is_some() && live.sphere_note.is_none());
    let listed: Vec<_> = (manifest.recordings.iter())
        .map(|r| Stand::parse(r.position.as_deref().unwrap()).unwrap())
        .collect();
    assert_eq!(listed, visited, "one recording a visit, in time order");

    let shown = |at: &Path| {
        let mut app = opened(at);
        read_through(&mut app);
        app.positions_saved().cloned().expect("its own table")
    };
    let kept = shown(&at);
    assert_eq!((kept.positions.len(), kept.stops.len()), (26, 26));
    assert_eq!(kept.format, guided::RESULTS_FORMAT);
    let notes = |f: &guided::FullWind| {
        let of = |r: &guided::KeptRow| {
            let p = Stand::parse(&r.position).unwrap();
            r.stand_notes
                .iter()
                .map(move |n| (p, n.fault.clone()))
                .collect::<Vec<_>>()
        };
        f.positions.iter().flat_map(of).collect::<Vec<_>>()
    };
    assert_eq!(notes(&kept), [(flagged, moved)], "in its position's row");
    let table = kept.sphere_table().unwrap();
    let (n, averages, _) = crate::watches::test_summary(&kept);
    let [rate, amplitude] = table.sphere_average;
    assert_eq!((n, averages), (26, [rate, amplitude, None]), "in Watches");
    assert_eq!(figures(&kept.sphere_table().unwrap()), figures(&live));

    // Another engine's figures, read again from the sound.
    let file = at.join(guided::RESULTS_FILE);
    let text = std::fs::read_to_string(&file).unwrap();
    let mut old = kept.clone();
    old.engine = Some("1.0.0+0".into());
    for row in &mut old.positions {
        row.rate_s_per_day = None;
    }
    let whole = old.sphere.as_mut().unwrap();
    whole.drift_s_per_day_per_hour = None;
    whole.sphere_average_s_per_day = None;
    std::fs::write(&file, old.to_json()).unwrap();
    let again = shown(&at);
    assert_eq!(again.engine, guided::engine());
    assert_eq!(notes(&again), notes(&kept));
    assert_eq!(figures(&again.sphere_table().unwrap()), figures(&live));

    // No test 24 hours after is set against it, from Watches or its file.
    let takes = at.parent().unwrap();
    let mut other = idle();
    assert_eq!(guided::full_winds(takes).count(), 0);
    assert_eq!(other.read_full_wind(&file), None);
    let said = other.message.as_ref().unwrap();
    assert!(said.0.contains("runs at full wind only"), "{said:?}");

    // A build that doesn't know the key, or the size.
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["sphere"]["positions"] = 200.into();
    std::fs::write(&file, json.to_string()).unwrap();
    assert_eq!(shown(&at).sphere, None);
    json.as_object_mut().unwrap().remove("sphere");
    std::fs::write(&file, json.to_string()).unwrap();
    assert_eq!(guided::full_winds(takes).count(), 1, "as any other test");
    assert!(other.read_full_wind(&file).is_some());
    let plain = shown(&at);
    assert_eq!(
        (&plain.positions, &plain.stops),
        (&kept.positions, &kept.stops)
    );
}

/// Stopped in either round, the test keeps what it measured: the figures
/// on show stay, and its take opens with them.
#[test]
fn a_test_stopped_in_any_round_keeps_what_it_measured() {
    for visits in [3, 28] {
        let mut b = heard(&format!("sphere-stop-{visits}"), Some(visits));
        read_through(&mut b.app);
        let (at, manifest) = b.saved("kept");
        read_through(&mut b.app);
        let test = b.app.bench.test.guided.as_ref().unwrap();
        assert_eq!(test.stretches().len(), visits);
        let live = test.sphere_table().unwrap();
        let read = live.rows.iter().filter(|r| r.figures.is_some()).count();
        assert_eq!(read, visits.min(26), "{visits}");
        let uncorrected = live.drift.starts_with("Not corrected for drift");
        assert!(uncorrected, "{}", live.drift);
        assert!(manifest.recordings.len() >= visits);
        let mut app = opened(&at);
        read_through(&mut app);
        let kept = app.positions_saved().and_then(|s| s.sphere_table());
        assert_eq!(figures(&kept.expect("its own table")), figures(&live));
    }
}
