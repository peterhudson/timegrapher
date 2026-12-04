//! The beat rate heard under the Rate figure (#2223, Hugh 124 and Norm
//! 149): where a rate is set, the line `Heard 17570 bph · −430 bph`, its
//! short form, or in the figure's hover, by the card's room.

use super::tests::themed;
use super::*;
use timegrapher_core::figure_text::{heard_hover_text, heard_line_short, heard_line_text};
use timegrapher_core::synth::{generate, SynthConfig};

/// A balance beating `sound` bph, `seconds` long, heard with the beat
/// rate set to `set`, or on Auto with none, and `rate` s/d off `sound`.
pub(super) fn balance(sound: u32, rate: f64, set: Option<u32>, seconds: f64) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = set;
    app.reset_session(48000, "syn".into());
    let cfg = SynthConfig {
        bph: sound,
        duration_s: seconds,
        rate_s_per_day: rate,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app.refresh_trend();
    app
}

/// Each text drawn on the bench `w` wide, with where it is, after
/// `pointer` (if any) has rested on a spot.
pub(super) fn drawn(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    w: f32,
    pointer: Option<egui::Pos2>,
) -> Vec<(String, egui::Rect)> {
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    app.bench.panes_view.readings_pinned = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, 800.0));
    let mut out = None;
    for pass in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events: pointer
                .filter(|_| pass > 0)
                .map(egui::Event::PointerMoved)
                .into_iter()
                .collect(),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.expect("drawn");
    // For the PR's pictures: each window drawn with nothing hovered.
    if let (Ok(d), None) = (std::env::var("SHOT_DIR"), pointer) {
        let svg = crate::export::svg(&out.shapes, screen, ctx.style().visuals.window_fill);
        let name = app.bench.take.bph.map_or("auto".into(), |b| b.to_string());
        std::fs::write(format!("{d}/heard-{name}-{w}.svg"), svg).unwrap();
    }
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// Whether `text` is drawn whole, as one shape.
fn shows(texts: &[(String, egui::Rect)], text: &str) -> bool {
    texts.iter().any(|t| t.0 == text)
}

/// Every text drawn, a line each.
fn all(texts: &[(String, egui::Rect)]) -> String {
    texts
        .iter()
        .map(|t| t.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The Rate figure's spot on the bench: where its figure is drawn.
fn rate_figure_at(texts: &[(String, egui::Rect)], r: &LiveReading) -> egui::Pos2 {
    let fig = readouts::rate_figure(r).expect("a rate");
    let fig = timegrapher_core::figure_text::true_minus(&fig);
    texts
        .iter()
        .find(|t| t.0 == fig)
        .unwrap_or_else(|| panic!("{fig} drawn in {}", all(texts)))
        .1
        .center()
}

/// A balance at 17,570 set to 18,000: at 2560 the whole line, at 1000
/// its short form, and at 800 none, its hover in the Rate figure's hover
/// (Hugh 124 on #2223). Each string whole, and the hover whole: the ±
/// by the one ± rule, the percent from the unrounded heard rate.
#[test]
fn the_heard_line_shows_by_the_cards_room() {
    let mut app = balance(17_570, 0.0, Some(18_000), 60.0);
    let r = app.reading().expect("a reading");
    let m = r.measured().expect("a beat rate heard");
    assert_eq!(m.whole(), 17_570.0, "{m:?}");
    let hover = heard_hover_text(&m, 18_000);
    let pm = if r.rate_error_s_per_day.is_some() {
        " ± 1"
    } else {
        ""
    };
    assert_eq!(
        hover,
        format!(
            "Beat rate heard: 17570{pm} bph, from the same beats as the rate. \
             430 bph below the 18000 bph set (2.4%)."
        )
    );
    let ctx = themed();
    let whole = "Heard 17570 bph · \u{2212}430 bph";
    let short = "Heard 17570 bph";
    for w in [2560.0, 1920.0] {
        let texts = drawn(&mut app, &ctx, w, None);
        assert!(shows(&texts, whole), "{w}: {}", all(&texts));
        let at = texts.iter().find(|t| t.0 == whole).expect("drawn").1;
        let shown = drawn(&mut app, &ctx, w, Some(at.center()));
        assert!(shows(&shown, &hover), "{w}: its hover: {}", all(&shown));
    }
    let texts = drawn(&mut app, &ctx, 1000.0, None);
    assert!(shows(&texts, short), "1000: {}", all(&texts));
    assert!(!shows(&texts, whole), "1000: {}", all(&texts));
    let texts = drawn(&mut app, &ctx, 800.0, None);
    assert!(
        !texts.iter().any(|t| t.0.starts_with("Heard ")),
        "800: {}",
        all(&texts)
    );
    let at = rate_figure_at(&texts, &r);
    let shown = drawn(&mut app, &ctx, 800.0, Some(at));
    assert!(
        shown.iter().any(|t| t.0.starts_with(&hover)),
        "800: the figure's hover starts with it: {}",
        all(&shown)
    );
}

/// No heard line on Auto, where the Beat Rate box gives the rate found
/// or heard, and none before a reading: nothing is filled in (Hugh 124
/// and Norm 149 on #2223).
#[test]
fn no_heard_line_on_auto_or_before_a_reading() {
    let ctx = themed();
    for (sound, set, seconds) in [
        (17_570, None, 60.0),
        (28_800, None, 60.0),
        (17_570, Some(18_000), 5.0),
    ] {
        let mut app = balance(sound, 0.0, set, seconds);
        for w in [2560.0, 1000.0] {
            let texts = drawn(&mut app, &ctx, w, None);
            assert!(
                !texts.iter().any(|t| t.0.starts_with("Heard ")),
                "{sound} at {set:?} over {seconds} s, {w}: {}",
                all(&texts)
            );
        }
    }
}

/// Norm 149's rows that give a rate (#2223), through the Rate card at
/// 2560: the line gives the whole heard rate and its offset, and where
/// the set rate disagrees, the chip names the same number.
#[test]
fn the_heard_line_and_the_chip_give_one_number() {
    let ctx = themed();
    for (sound, rate, set, heard, offset, chip) in [
        (17_570, 0.0, 18_000, 17_570, "\u{2212}430", true),
        (17_570, 0.0, 17_570, 17_570, "0", false),
        (17_570, 0.0, 17_571, 17_570, "\u{2212}1", false),
        (18_000, 0.0, 17_570, 18_000, "+430", true),
        (28_800, 2.0, 28_800, 28_801, "+1", false),
        (28_800, -2.0, 28_800, 28_799, "\u{2212}1", false),
        (28_800, -2174.0, 28_800, 28_075, "\u{2212}725", true),
    ] {
        let mut app = balance(sound, rate, Some(set), 60.0);
        let r = app.reading().expect("a reading");
        let texts = drawn(&mut app, &ctx, 2560.0, None);
        let line = format!("Heard {heard} bph · {offset} bph");
        assert!(
            shows(&texts, &line),
            "{sound} {rate:+} at {set}: {line} in {}",
            all(&texts)
        );
        let named = r.caveats.iter().find_map(|c| match c {
            Caveat::SetRateDisagrees { heard } => Some(*heard),
            _ => None,
        });
        assert_eq!(named, chip.then_some(heard), "{sound} at {set}: {r:?}");
        if chip {
            let words = format!("{heard} bph Heard");
            assert!(
                texts.iter().any(|t| t.0.contains(&words)),
                "{sound} at {set}: the chip {words} in {}",
                all(&texts)
            );
        }
    }
}

/// A typed 17,570 on a 17,570 balance reads 0.0 s/d and `· 0 bph`, and
/// set to 18,000 the same sound reads `· −430 bph` (Hugh 124, test 3).
#[test]
fn a_balance_at_its_own_rate_reads_none_off() {
    let ctx = themed();
    let mut app = balance(17_570, 0.0, Some(17_570), 60.0);
    let r = app.reading().expect("a reading");
    let rate = r.rate_s_per_day.expect("a rate");
    assert!(rate.abs() < 0.05, "{rate}");
    let texts = drawn(&mut app, &ctx, 2560.0, None);
    assert!(shows(&texts, "Heard 17570 bph · 0 bph"), "{}", all(&texts));
    let m = r.measured().expect("heard");
    assert_eq!(
        heard_hover_text(&m, 17_570),
        format!(
            "Beat rate heard: {}, from the same beats as the rate.",
            match r.rate_error_s_per_day {
                Some(_) => "17570 ± 1 bph",
                None => "17570 bph",
            }
        )
    );
}

/// With a clock correction, the heard rate is read from the corrected
/// rate the figure shows (Norm 149 on #2223, point 1: one clock), not
/// the rate on the card's clock.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn the_heard_line_is_on_the_figures_clock() {
    let ctx = themed();
    let mut app = balance(17_570, 0.0, Some(18_000), 60.0);
    let card = app.reading().and_then(|r| r.measured()).expect("heard");
    // 500 ppm: about 9 bph at 18,000.
    app.put_take_clock(
        Some(timegrapher_core::clock::ClockFit::fixed(500.0, 60.0)),
        Some("test".into()),
    );
    let r = app.reading().expect("a reading");
    let m = r.measured().expect("heard");
    assert!((m.whole() - card.whole()).abs() >= 5.0, "{m:?} {card:?}");
    let texts = drawn(&mut app, &ctx, 2560.0, None);
    let line = timegrapher_core::figure_text::true_minus(&heard_line_text(&m, 18_000));
    assert!(shows(&texts, &line), "{line}: {}", all(&texts));
    assert_eq!(heard_line_short(&m), format!("Heard {} bph", m.whole()));
}
