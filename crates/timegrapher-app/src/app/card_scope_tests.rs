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
        let tx = &o.iter().rev().find(|(m, _)| m == mic).expect("opened").1;
        for b in x.chunks(480) {
            let block = Block {
                samples: b.to_vec(),
                at: std::time::SystemTime::now(),
            };
            tx.send(Event::Audio(block)).unwrap();
        }
    });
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
    let mut out = None;
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1000.0, 900.0),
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
    let (capture, _tx) = quiet_input(&base);
    app.bench.recording.capture = Some(capture);
    shown(&mut app, &ctx, 2);
    assert_eq!(opened(), ["coreaudio:b"], "Station 1's bench has a");
    app.scopes.hear(app.scope_card(), 48_000, &watch(1.0));
    assert!(
        app.scope_of(0).is_some(),
        "the bench's sound reached its card"
    );
}

#[test]
fn a_tapped_microphone_rings_its_card_alone_and_says_heard() {
    let ctx = themed();
    let mut app = bench_of_three();
    shown(&mut app, &ctx, 1);
    let mut x = watch(4.0);
    for (k, v) in x[3 * 48_000..3 * 48_000 + 960].iter_mut().enumerate() {
        *v += 0.9 * (k as f32 * 0.4).sin();
    }
    hear("coreaudio:b", &x);
    hear("coreaudio:a", &watch(4.0));
    let out = shown(&mut app, &ctx, 1);
    assert!(app.card_heard(1) && !app.card_heard(0));
    let text = painted_text(&out);
    assert_eq!(
        text.matches(super::station_card::HEARD).count(),
        1,
        "{text}"
    );
    // The meter moves with what the card heard, not a dash.
    assert!(app.with_station_input(1, |a, on| on && a.peak_text(on) != "–"));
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
    assert!(beat.height() >= BEAT_MIN_H, "{beat:?}");
    let line = text_rect(&finding);
    assert!(line.top() >= beat.bottom(), "{line:?} over {beat:?}");
    // Station 1 hears nothing yet: what to do, in the beat's place.
    // Station 3 has no microphone: no beat view at all (Hugh 197).
    assert_eq!(text.matches(NO_BEAT).count(), 1, "Station 1 alone: {text}");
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
    assert!(gap >= BEAT_MIN_H / 2.0, "{gap}");
}
