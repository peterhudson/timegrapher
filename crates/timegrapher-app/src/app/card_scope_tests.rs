//! Each station card's live view (#3247): which microphones listen, and
//! what the card shows of what they hear.

use super::*;
use crate::app::tests::{painted_text, quiet_input, themed};
use std::cell::RefCell;
use std::sync::mpsc::Sender;
use timegrapher_core::capture::{Block, Event, InputDevice};
use timegrapher_core::synth::{generate, SynthConfig};

thread_local! {
    /// The microphones a card opened, in order, and what each hears.
    static OPENED: RefCell<Vec<(String, Sender<Event>)>> = const { RefCell::new(Vec::new()) };
}

/// Each microphone asked for opened as an input whose sound the test
/// sends ([`OPENED`]).
fn test_open(mic: &str) -> recording::inputs::OpenAway {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("otg-card-scope-{}-{n}", std::process::id()));
    let (c, tx) = quiet_input(&base);
    OPENED.with(|o| o.borrow_mut().push((mic.to_string(), tx)));
    Away::answered(Ok(c))
}

fn opened() -> Vec<String> {
    OPENED.with(|o| o.borrow().iter().map(|(m, _)| m.clone()).collect())
}

/// Send `x` to the input opened for `mic`, in 10 ms blocks.
fn hear(mic: &str, x: &[f32]) {
    OPENED.with(|o| {
        let o = o.borrow();
        send(
            &o.iter().rev().find(|(m, _)| m == mic).expect("opened").1,
            x,
        );
    });
}

/// `x` down `tx` in 10 ms blocks, stamped 10 ms apart.
fn send(tx: &Sender<Event>, x: &[f32]) {
    for (k, b) in x.chunks(480).enumerate() {
        let block = Block {
            samples: b.to_vec(),
            at: std::time::UNIX_EPOCH + std::time::Duration::from_millis(1000 + 10 * k as u64),
        };
        tx.send(Event::Audio(block)).unwrap();
    }
}

/// Inputs a, b and c listed; Station 1 on a, Station 2 on b, Station 3
/// with none chosen; Settings open at Stations, cards opened by the test.
fn bench_of_three() -> TimegrapherApp {
    OPENED.with(|o| o.borrow_mut().clear());
    let device = |id: &str| InputDevice {
        id: id.into(),
        name: id.into(),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let mut app = TimegrapherApp::with_devices(
        vec![
            device("coreaudio:a"),
            device("coreaudio:b"),
            device("coreaudio:c"),
        ],
        None,
    );
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("coreaudio:a".into());
    app.add_station_on(Some("coreaudio:b".into()));
    app.add_station_on(None);
    app.scopes.opener = test_open;
    app.settings_tab = Some(Tab::Stations);
    app
}

/// `n` frames of the Settings window, 1000 by 900; the last's output.
fn shown(app: &mut TimegrapherApp, ctx: &egui::Context, n: usize) -> egui::FullOutput {
    shown_at(app, ctx, n, 1000.0)
}

/// `n` frames of the Settings window, `w` wide; the last's output.
fn shown_at(app: &mut TimegrapherApp, ctx: &egui::Context, n: usize, w: f32) -> egui::FullOutput {
    let mut out = None;
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 900.0),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.settings_window(ctx)));
    }
    out.unwrap()
}

/// A synthetic watch at 28,800 bph, `seconds` long, near −20 dBFS.
fn watch(seconds: f64) -> Vec<f32> {
    let cfg = SynthConfig {
        duration_s: seconds,
        snr_db: 50.0,
        ..Default::default()
    };
    let x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    x.iter().map(|v| v * 0.2).collect()
}

/// `x` with a full-scale 20 ms tap at `at` s.
fn tapped(mut x: Vec<f32>, at: f64) -> Vec<f32> {
    let from = (at * 48_000.0) as usize;
    for (k, v) in x[from..from + 960].iter_mut().enumerate() {
        *v += 0.9 * (k as f32 * 0.4).sin();
    }
    x
}

/// The beat view's least height, pt (Hugh 197's spec on #3247).
const LEAST_H: f32 = 96.0;

/// The least painted rect holding `words`' middle: the view they're in.
fn rect_round(out: &egui::FullOutput, words: &str) -> egui::Rect {
    let at = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{words}: {}", painted_text(out)));
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect.contains(at) => Some(r.rect),
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .expect("a view round it")
}

#[test]
fn only_the_stations_chosen_microphones_listen_and_only_while_stations_is_open() {
    let ctx = themed();
    let mut app = bench_of_three();
    shown(&mut app, &ctx, 2);
    // c is offered, but no station has it; Station 3 has none.
    assert_eq!(opened(), ["coreaudio:a", "coreaudio:b"]);
    assert!(app.scope_listening(0) && app.scope_listening(1));
    assert!(!app.scope_listening(2));
    let text = painted_text(&shown(&mut app, &ctx, 1));
    assert_eq!(
        text.matches(super::station_card::LISTENING_FOR_SETTINGS)
            .count(),
        2,
        "{text}"
    );
    // Another page, then Settings closed: every one let go.
    app.settings_tab = Some(Tab::General);
    shown(&mut app, &ctx, 1);
    assert!(!app.scope_listening(0) && !app.scope_listening(1));
    app.settings_tab = None;
    shown(&mut app, &ctx, 1);
    assert!(app.scopes.cards.is_empty());
    assert_eq!(opened().len(), 2, "nothing opened with the page shut");
}

#[test]
fn a_station_whose_bench_listens_is_fed_its_benchs_sound() {
    let ctx = themed();
    let mut app = bench_of_three();
    let base = std::env::temp_dir().join(format!("otg-card-scope-bench-{}", std::process::id()));
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let (capture, tx) = quiet_input(&base);
    app.bench.recording.capture = Some(capture);
    app.bench.recording.opened_at = std::time::Instant::now();
    shown(&mut app, &ctx, 2);
    assert_eq!(opened(), ["coreaudio:b"], "Station 1's bench has a");
    // Its bench's microphone tapped: its card hears it through the take.
    send(&tx, &tapped(watch(4.0), 3.0));
    for _ in 0..50 {
        app.poll();
    }
    shown(&mut app, &ctx, 1);
    assert!(app.card_heard(0) && !app.card_heard(1));
    assert_eq!(opened(), ["coreaudio:b"], "nothing opened again");
    let _ = std::fs::remove_dir_all(&base);
}

/// The one Heard ring is stroked inside a card's own filled rect.
fn ring_on_card(out: &egui::FullOutput) {
    let rings: Vec<&egui::epaint::RectShape> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.stroke.width == 3.0 => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(rings.len(), 1, "{rings:?}");
    assert_eq!(rings[0].stroke_kind, egui::StrokeKind::Inside);
    let card = (out.shapes.iter()).any(|c| {
        matches!(&c.shape, egui::Shape::Rect(r)
            if r.rect == rings[0].rect && r.fill != egui::Color32::TRANSPARENT)
    });
    assert!(card, "the ring is the card's own rect");
}

#[test]
fn a_tapped_microphone_rings_its_card_alone_and_says_heard() {
    let ctx = themed();
    let mut app = bench_of_three();
    shown(&mut app, &ctx, 1);
    hear("coreaudio:b", &tapped(watch(4.0), 3.0));
    // a hears a steady tone 20 dB under full scale.
    let tone: Vec<f32> = (0..4 * 48_000)
        .map(|k| 0.1 * (std::f32::consts::TAU * k as f32 / 48.0).sin())
        .collect();
    hear("coreaudio:a", &tone);
    let out = shown(&mut app, &ctx, 1);
    assert!(app.card_heard(1) && !app.card_heard(0));
    let text = painted_text(&out);
    assert_eq!(
        text.matches(super::station_card::HEARD).count(),
        1,
        "{text}"
    );
    // One ring, round the card that says Heard (Vernon 341).
    let rings: Vec<egui::Rect> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.stroke.width == 3.0 => Some(r.rect),
            _ => None,
        })
        .collect();
    let tag = rect_round(&out, super::station_card::HEARD);
    assert!(rings.len() == 1 && rings[0].contains_rect(tag), "{rings:?}");
    // Drawn on the card's own rect, inside it, whether the card is
    // selected or not: no outline to clear (#3341).
    assert_eq!(app.selected_card(), Some(0));
    ring_on_card(&out);
    app.select_card(1);
    ring_on_card(&shown(&mut app, &ctx, 1));
    // Each card's meter reads its own microphone.
    let peak = app.with_station_input(0, |a, on| a.peak_text(on));
    assert_eq!(peak, "−20 dBFS");
}

#[test]
fn the_beat_shows_with_the_whine_countdown_and_none_says_what_to_do() {
    let ctx = themed();
    let mut app = bench_of_three();
    app.usb_whine_on = vec!["coreaudio:b".into()];
    shown(&mut app, &ctx, 1);
    hear("coreaudio:b", &watch(8.0));
    let out = shown(&mut app, &ctx, 1);
    let text = painted_text(&out);
    assert!(app.scope_of(1).and_then(Scope::tick_db).is_some(), "{text}");
    // Its Unlock marked, from the unlock the engine read (Hugh 197).
    let unlock = app
        .scope_of(1)
        .and_then(Scope::tick_db)
        .unwrap()
        .unlock_at_ms;
    assert!(unlock.is_some());
    assert_eq!(text.matches(UNLOCK).count(), 1, "{text}");
    // 8 s of sound since the switch: 2 s left of its first block, said
    // under the beat, never over it (Walter 237).
    let finding = station_scope::whine_words(Whine::Finding(2), true);
    let text_rect = |words: &str| {
        (out.shapes.iter())
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == words => Some(t.visual_bounding_rect()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{words}: {text}"))
    };
    // The beat view: the least painted rect holding its Unlock's name.
    let unlock_at = text_rect(UNLOCK).center();
    let beat = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect.contains(unlock_at) => Some(r.rect),
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .expect("the beat view");
    assert!(beat.height() >= LEAST_H, "{beat:?}");
    let line = text_rect(&finding);
    assert!(line.top() >= beat.bottom(), "{line:?} over {beat:?}");
    // Station 1 hears nothing yet: what to do, in the beat's place.
    // Station 3 has no microphone: no beat view at all (Hugh 197).
    assert_eq!(text.matches(NO_BEAT).count(), 1, "Station 1 alone: {text}");
}

/// A beat found on a card moves nothing under it: the room is kept while
/// there is none (#3455).
#[test]
fn a_beat_found_moves_nothing_on_the_page() {
    let ctx = themed();
    let mut app = bench_of_three();
    let place = |out: &egui::FullOutput, words: &str| -> Vec<egui::Pos2> {
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == words => Some(t.pos),
                _ => None,
            })
            .collect()
    };
    // Station 1's and 2's Remove Station; 3's is below the window.
    let under = ["Remove Station", "Add Station"];
    let out = shown(&mut app, &ctx, 2);
    let before = under.map(|w| place(&out, w));
    assert_eq!(before.each_ref().map(Vec::len), [2, 1]);
    hear("coreaudio:a", &watch(8.0));
    let out = shown(&mut app, &ctx, 2);
    assert_eq!(place(&out, UNLOCK).len(), 1, "{}", painted_text(&out));
    assert_eq!(under.map(|w| place(&out, w)), before);
}

#[test]
fn the_beat_view_is_at_least_96_pt_tall_on_a_card_in_a_1000_window() {
    let ctx = themed();
    let mut app = bench_of_three();
    let out = shown(&mut app, &ctx, 2);
    let text_at = |words: &str| {
        (out.shapes.iter())
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == words => Some(t.pos.y),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{words}: {}", painted_text(&out)))
    };
    // The no-beat words sit in the middle of the view, at least half its
    // least height below the whine's caption.
    let gap = text_at(NO_BEAT) - text_at(super::settings_pane::WHINE_WORDS);
    assert!(gap >= LEAST_H / 2.0, "{gap}");
}

#[test]
fn the_narrowest_card_still_gives_its_beat_96_pt() {
    // Side by side, cards are never under CARD_W, so the beat's quarter
    // of the width is its least height too (Vernon 341).
    let inner = super::station_card::CARD_W - 2.0 * super::settings_cards::CARD_PAD;
    assert!(beat_h(inner) >= LEAST_H, "{}", beat_h(inner));
}

#[test]
fn switching_the_whine_on_with_the_page_open_starts_its_countdown() {
    let ctx = themed();
    let mut app = bench_of_three();
    shown(&mut app, &ctx, 1);
    hear("coreaudio:b", &watch(4.0));
    shown(&mut app, &ctx, 1);
    app.usb_whine_on = vec!["coreaudio:b".into()];
    shown(&mut app, &ctx, 1);
    hear("coreaudio:b", &watch(3.0));
    let text = painted_text(&shown(&mut app, &ctx, 1));
    let finding = station_scope::whine_words(Whine::Finding(7), true);
    assert!(text.contains(&finding), "{text}");
}

/// With the headphones on, Stations open hears the selected card's
/// microphone: its bench's while its station listens, else the card's
/// own; Done goes back to the bench on show's (#3258).
#[test]
fn the_headphones_hear_the_selected_card_and_go_back_on_done() {
    use super::recording::hearing::Heard;
    let ctx = themed();
    let mut app = bench_of_three();
    let base = std::env::temp_dir().join(format!("otg-card-ears-{}", std::process::id()));
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let (capture, _tx) = quiet_input(&base);
    app.bench.recording.capture = Some(capture);
    app.bench.recording.hearing.on = true;
    let opens = || super::recording::hearing::OPENS.with(std::cell::Cell::get);
    app.settings_tab = None;
    shown(&mut app, &ctx, 1);
    app.tend_hearing();
    let before = opens();
    assert_eq!(app.heard_from(), Some(Heard::Bench(0)));
    // Opened on the tab on show's card: the same microphone, not opened
    // again.
    app.settings_tab = Some(Tab::Stations);
    shown(&mut app, &ctx, 2);
    app.tend_hearing();
    assert_eq!(app.heard_from(), Some(Heard::Bench(0)));
    assert_eq!(opens(), before);
    // Station 2 selected: its card's own microphone.
    app.select_card(1);
    app.tend_hearing();
    assert_eq!(app.heard_from(), Some(Heard::Card(1)));
    assert!(app.bench.recording.hearing.playing());
    assert_eq!(opens(), before + 1);
    // Station 3 has none: nothing heard.
    app.select_card(2);
    app.tend_hearing();
    assert_eq!(app.heard_from(), None);
    assert!(!app.bench.recording.hearing.playing());
    // Done: the bench on show again.
    app.settings_tab = None;
    shown(&mut app, &ctx, 1);
    app.tend_hearing();
    assert_eq!(app.heard_from(), Some(Heard::Bench(0)));
    assert!(app.bench.recording.hearing.playing());
    assert_eq!(opens(), before + 2);
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// A station listening in a tab not on show: selecting its card hears
/// that tab's bench, though the tab on show isn't listening (#3258,
/// Vernon 352's M8).
#[test]
fn the_selected_card_hears_its_station_listening_in_another_tab() {
    use super::recording::hearing::Heard;
    let ctx = themed();
    let mut app = bench_of_three();
    assert_eq!(app.add_bench(1), Some(1));
    let base = std::env::temp_dir().join(format!("otg-card-ears-tab-{}", std::process::id()));
    app.with_bench(1, |a| {
        a.reset_session(48000, "test".into());
        a.bench.session.listen();
        a.bench.session.recorder =
            Some(Recorder::start(&base.join("live"), a.info("test", 48000, 16)).unwrap());
        a.bench.recording.capture = Some(quiet_input(&base).0);
    });
    app.bench.recording.hearing.on = true;
    shown(&mut app, &ctx, 2);
    assert_eq!(app.selected_card(), Some(0));
    app.select_card(1);
    app.tend_hearing();
    assert_eq!(app.heard_from(), Some(Heard::Bench(1)));
    assert!(
        app.bench.recording.hearing.playing(),
        "not hearing the tab's bench"
    );
    app.with_bench(1, |a| a.bench.recording.capture = None);
    let _ = std::fs::remove_dir_all(&base);
}

/// A station whose tab stopped listening is heard by its card's own
/// listen, not its stopped bench (#3258, Vernon 352's M9).
#[test]
fn a_stopped_bench_leaves_its_card_heard_by_its_own_listen() {
    use super::recording::hearing::Heard;
    let ctx = themed();
    let mut app = bench_of_three();
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    assert!(app.bench.session.mic() && !app.running());
    app.bench.recording.hearing.on = true;
    shown(&mut app, &ctx, 2);
    assert!(app.scope_listening(0));
    app.tend_hearing();
    assert_eq!(app.heard_from(), Some(Heard::Card(0)));
    assert!(app.bench.recording.hearing.playing());
}

/// `x` with the USB lines at 1 to 8 kHz, each `level` peak.
fn whined(mut x: Vec<f32>, level: f64) -> Vec<f32> {
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / 48_000.0;
        let w: f64 = (1..=8)
            .map(|k| level * (std::f64::consts::TAU * f64::from(k) * 1000.0 * t).sin())
            .sum();
        *v += w as f32;
    }
    x
}

/// A card's own listen is heard as its Reduce USB Whine switch says,
/// following it when flipped, and the whine its scope found (Hugh 198 on
/// #3271): filtered with the switch on, as it came with it off.
#[test]
fn a_cards_own_listen_is_heard_through_its_whine_switch() {
    let ctx = themed();
    let mut app = bench_of_three();
    app.usb_whine_on = vec!["coreaudio:b".into()];
    shown(&mut app, &ctx, 2);
    let heard = |app: &TimegrapherApp, i| app.scopes.own(i).expect("listening").usb_whine();
    assert_eq!(heard(&app, 1), (true, None), "on, still finding");
    assert_eq!(heard(&app, 0), (false, None));
    hear("coreaudio:b", &whined(watch(30.0), 0.003));
    shown(&mut app, &ctx, 1);
    let r = heard(&app, 1).1.expect("the whine found is followed");
    assert!(heard(&app, 1).0 && r > 0.0);
    // Flipped off: heard as it came.
    app.usb_whine_on.clear();
    shown(&mut app, &ctx, 1);
    assert!(!heard(&app, 1).0);
    // And on again.
    app.usb_whine_on = vec!["coreaudio:b".into()];
    shown(&mut app, &ctx, 1);
    assert!(heard(&app, 1).0);
}

#[test]
fn find_listening_lets_every_card_go() {
    let ctx = themed();
    let mut app = bench_of_three();
    shown(&mut app, &ctx, 2);
    assert!(app.scope_listening(0) && app.scope_listening(1));
    // Find listening: drawn without Find's own poll, which would end it.
    app.stands.find = super::stand_find::Finds::held();
    app.follow_scopes(&ctx);
    assert!(!app.scope_listening(0) && !app.scope_listening(1));
    assert_eq!(opened().len(), 2, "nothing opened while Find listens");
    app.stands.find = Default::default();
    shown(&mut app, &ctx, 2);
    assert!(app.scope_listening(0) && app.scope_listening(1));
}

/// A card listening for Settings on its own times no clock: Station 1's
/// bench, on show, times a's clock; Station 2's card, on b, still says
/// none is kept, and never names a (#3276).
#[test]
fn a_card_listening_on_its_own_shows_no_other_benchs_clock_timing() {
    let ctx = themed();
    let mut app = bench_of_three();
    let base = std::env::temp_dir().join(format!("otg-card-scope-clock-{}", std::process::id()));
    app.reset_session(48_000, "test".into());
    app.bench.session.listen();
    let (capture, _tx) = quiet_input(&base);
    app.bench.recording.capture = Some(capture);
    app.bench.recording.clock_track = Some(ClockTrack {
        device: "coreaudio:a".into(),
        id: Some("coreaudio:a".into()),
        port: None,
        shown: "coreaudio:a".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: None,
    });
    let text = painted_text(&shown(&mut app, &ctx, 3));
    assert!(app.scope_listening(1), "{text}");
    assert_eq!(text.matches("Timing \"coreaudio:a\"").count(), 1, "{text}");
    assert!(!text.contains("Timing \"coreaudio:b\""), "{text}");
    assert_eq!(
        text.matches(super::station_card::NO_CLOCK).count(),
        1,
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

thread_local! {
    /// How many more opens [`flaky_open`] fails.
    static FAILS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How a held input fails to open (ALSA's words).
const BUSY: &str = "Device or resource busy";

/// As [`test_open`], once [`FAILS`] opens have failed as a busy input.
fn flaky_open(mic: &str) -> recording::inputs::OpenAway {
    match FAILS.with(|f| f.replace(f.get().saturating_sub(1))) {
        0 => test_open(mic),
        _ => Away::answered(Err(BUSY.to_string())),
    }
}

/// A card whose microphone failed to open says why, and listens once a
/// later try opens it, the page never left (#3306).
#[test]
fn a_card_whose_microphone_failed_tries_again_while_the_page_is_open() {
    let ctx = themed();
    let mut app = bench_of_three();
    app.scopes.opener = flaky_open;
    FAILS.with(|f| f.set(2));
    shown(&mut app, &ctx, 3);
    assert!(!app.scope_listening(0) && !app.scope_listening(1));
    let cause = capture::error_cause(app.scope_fault(1).expect("a fault")).expect("its cause");
    let text = painted_text(&shown(&mut app, &ctx, 1));
    let words = format!("{}: {cause}", super::station_card::NOT_LISTENING);
    assert_eq!(text.matches(&words).count(), 2, "{text}");
    assert!(opened().is_empty(), "no try again before RETRY_S");
    // RETRY_S gone by: each card tries again, and listens.
    for c in app.scopes.cards.iter_mut().flatten() {
        let retry = std::time::Duration::from_secs_f64(station_scope::RETRY_S);
        c.failed_at = c.failed_at.map(|t| t - retry);
    }
    let text = painted_text(&shown(&mut app, &ctx, 2));
    assert_eq!(opened(), ["coreaudio:a", "coreaudio:b"]);
    assert!(app.scope_listening(0) && app.scope_listening(1));
    assert!(app.scope_fault(1).is_none());
    let listening = super::station_card::LISTENING_FOR_SETTINGS;
    assert_eq!(text.matches(listening).count(), 2, "{text}");
}

/// A bench's earlier failure isn't shown under Microphone while the card
/// listens on that input (#3306).
#[test]
fn a_benchs_old_fault_goes_while_its_card_listens() {
    let ctx = themed();
    let mut app = bench_of_three();
    let fault = format!(
        "Can't open the input. {}",
        capture::no_input_error(Some("a"))
    );
    app.bench.recording.input_fault = Some(fault.clone());
    let text = painted_text(&shown(&mut app, &ctx, 2));
    assert!(app.scope_listening(0));
    let face = super::station_card::fault_face(&fault);
    assert!(!text.contains(&face), "{text}");
    let caption = super::station_card::MIC_CAPTION;
    assert_eq!(text.matches(caption).count(), 3, "{text}");
}

/// A bench's fault and its card's own on the same input: the header says
/// the card's cause, and Microphone doesn't say it again (Hugh 205 on
/// #3313).
#[test]
fn a_cards_own_fault_takes_the_benchs_place() {
    let ctx = themed();
    let mut app = bench_of_three();
    app.scopes.opener = flaky_open;
    FAILS.with(|f| f.set(2));
    let fault = format!(
        "Can't open the input. {}",
        capture::no_input_error(Some("a"))
    );
    app.bench.recording.input_fault = Some(fault.clone());
    let text = painted_text(&shown(&mut app, &ctx, 2));
    assert!(app.scope_fault(0).is_some() && !app.scope_listening(0));
    let cause = capture::error_cause(BUSY).expect("its cause");
    let words = format!("{}: {cause}", super::station_card::NOT_LISTENING);
    assert_eq!(text.matches(&words).count(), 2, "{text}");
    let face = super::station_card::fault_face(&fault);
    assert!(!text.contains(&face), "{text}");
    let caption = super::station_card::MIC_CAPTION;
    assert_eq!(text.matches(caption).count(), 3, "{text}");
}

/// A card whose open failed, then its bench listens: its old failure
/// goes, so "Listening" carries no hover of it (Vernon 370 on #3313).
#[test]
fn a_cards_failure_goes_once_its_bench_listens() {
    let ctx = themed();
    let mut app = bench_of_three();
    app.scopes.opener = flaky_open;
    FAILS.with(|f| f.set(1));
    shown(&mut app, &ctx, 1);
    assert!(app.scope_fault(0).is_some(), "Station 1's card failed");
    let base = std::env::temp_dir().join(format!("otg-card-scope-fail-{}", std::process::id()));
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let (capture, _tx) = quiet_input(&base);
    app.bench.recording.capture = Some(capture);
    app.bench.recording.opened_at = std::time::Instant::now();
    shown(&mut app, &ctx, 1);
    assert!(app.station_listening(0));
    assert!(app.scope_fault(0).is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// An input that errors while its card listens (a microphone pulled
/// with the page open): the header says why, and the card opens it again
/// after RETRY_S, not every frame (Vernon 370 on #3313).
#[test]
fn a_card_whose_input_errors_tries_again_after_retry() {
    let ctx = themed();
    let mut app = bench_of_three();
    shown(&mut app, &ctx, 1);
    assert!(app.scope_listening(1));
    OPENED.with(|o| {
        let o = o.borrow();
        let tx = &o
            .iter()
            .find(|(m, _)| m == "coreaudio:b")
            .expect("opened")
            .1;
        tx.send(Event::Error(BUSY.to_string())).unwrap();
    });
    let text = painted_text(&shown(&mut app, &ctx, 3));
    assert!(!app.scope_listening(1));
    let cause = capture::error_cause(BUSY).expect("its cause");
    let words = format!("{}: {cause}", super::station_card::NOT_LISTENING);
    assert_eq!(text.matches(&words).count(), 1, "{text}");
    assert_eq!(opened().len(), 2, "no try again before RETRY_S");
    let card = app.scopes.cards[1].as_mut().expect("its card");
    let retry = std::time::Duration::from_secs_f64(station_scope::RETRY_S);
    card.failed_at = card.failed_at.map(|t| t - retry);
    shown(&mut app, &ctx, 1);
    assert_eq!(opened(), ["coreaudio:a", "coreaudio:b", "coreaudio:b"]);
    assert!(app.scope_listening(1) && app.scope_fault(1).is_none());
}
