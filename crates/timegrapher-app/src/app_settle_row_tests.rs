//! A free take's row of the position settling counts down its Settle in
//! This Take and the Dynamic Poise table, with the cards' own count, and
//! hands over to the climbing duration (#2966).

use super::tests::{painted_text, queued_capture, screen, themed};
use super::*;
use timegrapher_core::measure::Wait;
use timegrapher_core::synth::{generate, SynthConfig};

/// Listening `secs` s to a watch in Dial Up, Settle 30 s.
fn listening(
    base: &std::path::Path,
    secs: f64,
) -> (
    TimegrapherApp,
    std::sync::mpsc::Sender<timegrapher_core::capture::Event>,
) {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "settle-row".into());
    let tx = queued_capture(&mut app, base);
    app.bench.session.set_settle_s(30.0);
    app.bench.session.listen();
    push(&mut app, secs);
    (app, tx)
}

/// `secs` s more of the watch heard.
fn push(app: &mut TimegrapherApp, secs: f64) {
    let cfg = SynthConfig {
        duration_s: secs,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().expect("live");
    audio.samples.chunks(960).for_each(|b| {
        live.push(b);
    });
}

/// The Positions Test table read afresh now, the last one let go.
fn read_afresh(app: &TimegrapherApp, ctx: &egui::Context) -> guided::FreeTable {
    *app.bench.results.free_table.borrow_mut() = None;
    *app.bench.results.free_job.borrow_mut() = None;
    app.free_table(ctx).expect("a table")
}

/// The row named `label`'s cell in `t`.
fn cell(t: &guided::FreeTable, label: &str) -> guided::FreeCell {
    t.rows.iter().find(|r| r.0 == label).expect(label).2.clone()
}

/// Every text `draw` paints in the window.
fn painted(app: &mut TimegrapherApp, draw: impl Fn(&mut TimegrapherApp, &mut egui::Ui)) -> String {
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        let out = ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
        });
        text = painted_text(&out);
    }
    text
}

/// 5 s into a 30 s Settle on Dial Down, its row's Duration cell is the
/// cards' title in the same frame, from the one count; Dial Up, the
/// position before the move, has none, and every position never marked
/// still says "Not marked". On main, Dial Down said "Not marked" too.
#[test]
fn a_free_takes_row_counts_down_with_the_cards() {
    let base = std::env::temp_dir().join(format!("otg-settle-row-{}", std::process::id()));
    let (mut app, tx) = listening(&base, 8.1);
    app.change_position(Position::DialDown);
    push(&mut app, 5.0);
    let ctx = egui::Context::default();
    let t = app.free_table(&ctx).expect("a table");
    let m = app.free_marks(&t);
    let (p, left) = m.settling.expect("settling");
    assert_eq!(p, Position::DialDown.core());
    assert_eq!(Some(left), app.settle_count());
    let (cards, _) = app.waiting(None).expect("the cards wait");
    assert_eq!(Wait::Settling { left_s: left }.title(), cards);
    assert_eq!(cards, "Settling, 25 s");
    let dd = guided::position_label(Position::DialDown.core());
    let du = guided::position_label(Position::DialUp.core());
    assert_eq!(m.left_in(guided::Kind::Positions, &dd), Some(left));
    assert_eq!(m.left_in(guided::Kind::Positions, &du), None);
    assert_eq!(cell(&t, &dd), guided::FreeCell::NotMarked);
    // As the window draws it.
    let text = painted(&mut app, |app, ui| app.positions_pane(ui));
    assert!(text.lines().any(|l| l == cards), "{text}");
    assert_eq!(
        text.lines().filter(|l| *l == "Not marked").count(),
        4,
        "{text}"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Over, by the sound and the last beat, but with the table on show read
/// before the settle's end, the row says the settle's last second, never
/// "Not marked"; the next table read gives it its time, and the count
/// goes.
#[test]
fn the_row_keeps_its_last_second_until_the_table_gives_it_time() {
    let base = std::env::temp_dir().join(format!("otg-settle-hand-{}", std::process::id()));
    let (mut app, tx) = listening(&base, 8.1);
    app.change_position(Position::DialDown);
    push(&mut app, 5.0);
    let ctx = egui::Context::default();
    let during = app.free_table(&ctx).expect("a table");
    push(&mut app, 30.0);
    assert_eq!(app.settle_count(), None, "over");
    let m = app.free_marks(&during);
    assert_eq!(m.settling, Some((Position::DialDown.core(), 1.0)));
    assert_eq!(Wait::Settling { left_s: 1.0 }.title(), "Settling, 1 s");
    let after = read_afresh(&app, &ctx);
    let dd = guided::position_label(Position::DialDown.core());
    assert_ne!(cell(&after, &dd), guided::FreeCell::NotMarked);
    assert_eq!(app.free_marks(&after).settling, None);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Stopped inside the settle: no countdown; the row ended in its Settle,
/// as before. A guided test's rows say their own phase: no countdown
/// either.
#[test]
fn no_countdown_once_stopped_or_in_a_guided_test() {
    let base = std::env::temp_dir().join(format!("otg-settle-stop-{}", std::process::id()));
    let (mut app, tx) = listening(&base, 8.1);
    app.change_position(Position::DialDown);
    push(&mut app, 5.0);
    let ctx = egui::Context::default();
    app.bench.test.guided = Some(guided::Test::new());
    let t = read_afresh(&app, &ctx);
    assert_eq!(app.free_marks(&t).settling, None, "guided");
    app.bench.test.guided = None;
    app.bench.recording.capture = None;
    let t = read_afresh(&app, &ctx);
    assert_eq!(app.free_marks(&t).settling, None, "stopped");
    let dd = guided::position_label(Position::DialDown.core());
    assert!(
        matches!(cell(&t, &dd), guided::FreeCell::EndedInSettle(..)),
        "{t:?}"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// The Dynamic Poise pane with no test: from the first upright stop
/// marked its table shows, the stop settling counts down with the cards,
/// and the stops never marked say so. On main it showed no table until a
/// stop was read.
#[test]
fn the_poise_table_counts_down_from_the_first_mark() {
    let base = std::env::temp_dir().join(format!("otg-settle-poise-{}", std::process::id()));
    let (mut app, tx) = listening(&base, 8.1);
    app.change_position(Position::CrownUp);
    push(&mut app, 5.0);
    let (cards, _) = app.waiting(None).expect("the cards wait");
    let text = painted(&mut app, |app, ui| app.poise_pane(ui));
    assert!(text.lines().any(|l| l == cards), "{cards}: {text}");
    let stops = guided::Kind::Poise.order().len();
    assert_eq!(
        text.lines().filter(|l| *l == "Not marked").count(),
        stops - 1,
        "{text}"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Back in a position already read, once its settle is over by the sound
/// but before the next table read, its row shows its total again, not
/// the last second: core's table already gives it time (rule 3; Vernon
/// 204, ask 1).
#[test]
fn back_in_a_read_position_its_total_comes_back_when_the_settle_ends() {
    let base = std::env::temp_dir().join(format!("otg-settle-back-{}", std::process::id()));
    let (mut app, tx) = listening(&base, 70.0);
    app.change_position(Position::DialDown);
    push(&mut app, 5.0);
    app.change_position(Position::DialUp);
    push(&mut app, 5.0);
    let ctx = egui::Context::default();
    let during = read_afresh(&app, &ctx);
    let du = guided::position_label(Position::DialUp.core());
    assert!(
        matches!(cell(&during, &du), guided::FreeCell::Read(..)),
        "{during:?}"
    );
    let m = app.free_marks(&during);
    assert_eq!(m.settling.map(|s| s.0), Some(Position::DialUp.core()));
    push(&mut app, 30.0);
    assert_eq!(app.settle_count(), None, "over");
    assert_eq!(app.free_marks(&during).settling, None);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// The Dynamic Poise table shows from the first upright stop marked
/// whatever came of it (Vernon 204, ask 2): moved on within its Settle,
/// the stop says "Ended in Settle"; moved on under 10 s after it, the
/// stop gives its time and "Under 10 s".
#[test]
fn the_poise_table_shows_for_a_stop_ended_in_settle_or_under_10_s() {
    let base = std::env::temp_dir().join(format!("otg-settle-ended-{}", std::process::id()));
    let (mut app, tx) = listening(&base, 8.1);
    app.change_position(Position::CrownUp);
    push(&mut app, 15.0);
    app.change_position(Position::DialUp);
    push(&mut app, 2.0);
    let ctx = egui::Context::default();
    let _ = read_afresh(&app, &ctx);
    let text = painted(&mut app, |app, ui| app.poise_pane(ui));
    let ended = timegrapher_core::take::ended_in_settle_cell();
    assert!(text.lines().any(|l| l == ended), "{text}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);

    let base = std::env::temp_dir().join(format!("otg-settle-short-{}", std::process::id()));
    let (mut app, tx) = listening(&base, 8.1);
    app.change_position(Position::CrownUp);
    push(&mut app, 35.0);
    app.change_position(Position::DialUp);
    push(&mut app, 2.0);
    let _ = read_afresh(&app, &ctx);
    let text = painted(&mut app, |app, ui| app.poise_pane(ui));
    assert!(text.lines().any(|l| l == guided::UNDER_10_S), "{text}");
    assert!(!text.lines().any(|l| l == ended), "{text}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// The reading cards' word at each of `secs` further seconds of the watch
/// at `bph`, or of silence for none; with no word, the figure shown.
fn words(app: &mut TimegrapherApp, bph: Option<u32>, secs: usize) -> Vec<String> {
    let cfg = SynthConfig {
        duration_s: secs as f64,
        bph: bph.unwrap_or(28_800),
        ..Default::default()
    };
    let mut sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    if bph.is_none() {
        sound.fill(0.0);
    }
    (sound.chunks(48_000))
        .map(|second| {
            let live = app.bench.recording.live.as_mut().expect("live");
            second.chunks(4_800).for_each(|b| {
                live.push(b);
            });
            live.read_as_file_now();
            let shown = app.shown_on_cards();
            let figure = shown.and_then(|r| r.rate_s_per_day.or(r.amplitude_deg));
            let word = app.cards_unheard().map(|w| w.0);
            word.unwrap_or_else(|| format!("{figure:?}"))
        })
        .collect()
}

/// #4090: a watch that falls silent in the Settle after a move is waited
/// for from 2 s after the Settle's end, and no figure is given meanwhile;
/// moved again in it, the later Settle's end counts; beats back later never
/// say Settling again.
#[test]
fn a_watch_silent_since_its_settle_is_waited_for() {
    let waits = |w: &[String]| w.iter().all(|w| w == Wait::NoBeats.title().as_str());
    let settles = |w: &[String]| w.iter().all(|w| w.starts_with("Settling, "));
    for (heard, again) in [(0, false), (1, false), (15, false), (1, true)] {
        let tag = format!("otg-settle-silent-{heard}-{again}-{}", std::process::id());
        let base = std::env::temp_dir().join(tag);
        let (mut app, tx) = listening(&base, 12.0);
        app.bench.session.set_settle_s(20.0);
        app.change_position(Position::DialDown);
        words(&mut app, Some(28_800), heard);
        let mut settling = 21 - heard;
        if again {
            assert!(settles(&words(&mut app, None, 10)));
            app.change_position(Position::CrownUp);
            settling = 21;
        }
        let said = words(&mut app, None, settling);
        assert!(settles(&said), "{heard} s heard, {again}: {said:?}");
        assert_eq!(said.last().unwrap(), "Settling, 1 s");
        let strip = |a: &TimegrapherApp| a.strip_note_shown(false, &[], false, 0.0);
        assert_eq!(strip(&app), None, "its band says Settling");
        let said = words(&mut app, None, 60);
        assert!(waits(&said), "{heard} s heard, {again}: {said:?}");
        assert_eq!(strip(&app).as_deref(), Some("Waiting for Beats."));
        // Stopped, the settle is asked at the newest beat, as it was.
        let capture = app.bench.recording.capture.take();
        assert_eq!(app.settling_left(), app.settle_left_at(app.latest_s()));
        assert_eq!(app.settling_left().is_some(), heard > 0);
        app.bench.recording.capture = capture;
        let said = words(&mut app, Some(28_800), 5);
        assert!(!said.iter().any(|w| w.starts_with("Settling")), "{said:?}");
        drop(tx);
        let _ = std::fs::remove_dir_all(base);
    }
}

/// #4090: a watch heard on through its Settle is never waited for, fast or
/// slow: its newest beat lags the sound by less.
#[test]
fn a_watch_heard_through_its_settle_is_never_waited_for() {
    for bph in [12_000, 28_800] {
        let base = std::env::temp_dir().join(format!("otg-settle-on-{bph}-{}", std::process::id()));
        let (mut app, tx) = listening(&base, 0.0);
        app.bench.session.set_settle_s(20.0);
        app.change_position(Position::DialDown);
        let said = words(&mut app, Some(bph), 26);
        let waited = Wait::NoBeats.title();
        assert!(!said.contains(&waited.to_string()), "{bph}: {said:?}");
        assert!(
            said[..19].iter().all(|w| w.starts_with("Settling, ")),
            "{said:?}"
        );
        drop(tx);
        let _ = std::fs::remove_dir_all(base);
    }
}
