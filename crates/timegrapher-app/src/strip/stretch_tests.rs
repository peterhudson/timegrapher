//! A position stretch on the strip's track that is too narrow for its
//! name (Hugh 197 on #3254).

use super::*;

/// A stretch too narrow for its name shows its tag, the hour alone in
/// Hour Down ("9"); narrower still it shows nothing, and its hover
/// names it in words (Hugh 197 on #3254).
#[test]
fn a_narrow_stretch_is_tagged_or_named_on_hover() {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let view = StripView {
        half_width_ms: 10.0,
        span_s: 100.0,
        horizontal: true,
        still: false,
        clock: false,
    };
    let track = [
        (0.0, 40.0, "Crown Up (CU, 3H)", "CU"),
        (40.0, 43.0, "9 Down", "9"),
        (43.0, 44.0, "12 Down", "12"),
        (44.0, f64::INFINITY, "6 Down", "6"),
    ];
    let extras = Extras {
        track: &track,
        ..Default::default()
    };
    let frame = |events: Vec<egui::Event>| {
        let mut hover_t = None;
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let got = draw_strip(
                        ui,
                        &[],
                        0.125,
                        None,
                        100.0,
                        &view,
                        &extras,
                        Vec2::new(860.0, 360.0),
                    );
                    hover_t = got.hover_t;
                });
            },
        );
        let texts: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        (texts, hover_t)
    };
    let texts = frame(vec![]).0;
    let has = |texts: &[String], t: &str| texts.iter().any(|x| x == t);
    assert!(has(&texts, "9") && !has(&texts, "9 Down"), "{texts:?}");
    assert!(!has(&texts, "12") && !has(&texts, "12 Down"), "{texts:?}");
    // Where 43.5 s is, across the strip.
    let moved = |x: f32, y: f32| egui::Event::PointerMoved(Pos2::new(x, y));
    let x = (60..860)
        .step_by(2)
        .map(|x| x as f32)
        .find(|&x| frame(vec![moved(x, 200.0)]).1.is_some_and(|t| t >= 43.5))
        .expect("43.5 s is on the strip");
    // Somewhere down the strip is the track: its hover names the stretch.
    let named = (0..400).step_by(4).any(|y| {
        frame(vec![moved(x, y as f32)]);
        has(&frame(vec![moved(x, y as f32)]).0, "12 Down")
    });
    assert!(named, "the untagged stretch is named on hover");
}
