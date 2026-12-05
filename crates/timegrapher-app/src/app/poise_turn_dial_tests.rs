//! The Dynamic Poise dial turned to the stop being measured (#1993): as
//! drawn, as sized, and as the app follows a take.

use super::*;
use crate::app::position::Position as AppPosition;
use timegrapher_core::position_names::PositionNames;

/// The dial drawn in a 600 pt square with the turn `turn` kept, at time
/// `now`: each text, its box and its angle, and each point's dot.
fn drawn_turned(
    pic: &Picture<'_>,
    turn: DialTurn,
    now: f64,
) -> (Vec<(String, egui::Rect, f32)>, Vec<egui::Pos2>) {
    let ctx = egui::Context::default();
    turn.put(&ctx);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(600.0));
    let input = egui::RawInput {
        screen_rect: Some(rect),
        time: Some(now),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                draw_dial(ui, rect, pic);
            });
    });
    let mut texts = Vec::new();
    let mut circles = Vec::new();
    for c in &out.shapes {
        match &c.shape {
            egui::Shape::Text(t) => texts.push((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
                t.angle,
            )),
            egui::Shape::Circle(k) if k.radius == DOT_R => circles.push(k.center),
            _ => {}
        }
    }
    (texts, circles)
}

/// A picture of one point at each upright stop, the rate rising round the
/// face, so each dot is at its own place.
fn eight_points() -> Picture<'static> {
    Picture {
        points: Stop::UPRIGHT
            .iter()
            .enumerate()
            .map(|(i, p)| (p.top_deg().unwrap(), i as f64, None))
            .collect(),
        fit: None,
        mean: None,
        facts: None,
        other: None,
        this_hollow: false,
        hover: None,
    }
}

/// At each upright stop the dial, turned, has that stop's hour name and
/// its dot straight above the middle, at core's `top_deg`, and every word
/// upright (#1993: the case and points turn, text stays upright).
#[test]
fn each_stop_turned_to_is_drawn_at_the_top_with_its_words_upright() {
    let pic = eight_points();
    let hour = |p: &Stop| hour_short_in(p.top_deg().unwrap(), PositionNames::Crown);
    for stop in Stop::UPRIGHT {
        let mut turn = DialTurn::default();
        turn.follow(Some(stop), 0.0);
        let (texts, dots) = drawn_turned(&pic, turn, 10.0);
        let name = hour(&stop);
        let names: Vec<&(String, egui::Rect, f32)> = texts
            .iter()
            .filter(|(t, _, _)| Stop::UPRIGHT.iter().any(|p| hour(p) == *t))
            .collect();
        assert_eq!(names.len(), 8, "{texts:?}");
        let highest = names
            .iter()
            .min_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y))
            .unwrap();
        assert_eq!(highest.0, name, "{stop:?}");
        assert!((highest.1.center().x - 300.0).abs() < 1.0, "{highest:?}");
        assert!(texts.iter().all(|(_, _, a)| *a == 0.0), "words upright");
        // This stop's dot on the spoke straight up from the middle.
        assert_eq!(dots.len(), 8, "{dots:?}");
        let up = dots
            .iter()
            .filter(|d| (d.x - 300.0).abs() < 0.01 && d.y < 300.0)
            .count();
        assert_eq!(up, 1, "{stop:?}: {dots:?}");
    }
}

/// With 12H at the top the dial is drawn at the size it was before it
/// could turn: down to the lugs' tips, out to 3H's name past the crown.
#[test]
fn with_twelve_at_the_top_the_case_reaches_as_before() {
    let case = poise_case::case(1.0);
    let tall = case
        .shapes
        .iter()
        .flatten()
        .map(|p| p[1].abs())
        .fold(0.0, f64::max);
    let (n, step) = hours();
    let wide = (0..n)
        .filter_map(|i| poise_case::label_r(i as f64 * step, 1.0))
        .fold(poise_case::reach(1.0), f64::max);
    assert_eq!(case_reach(0.0), (tall as f32, wide as f32));
    // Turned a quarter, the crown's way is up and down: tall and wide
    // swap their places, near enough.
    let (t9, w9) = case_reach(270.0);
    assert!(t9 >= wide as f32 - 1e-4, "{t9} {wide}");
    assert!(w9 >= tall as f32 - 1e-4, "{w9} {tall}");
}

/// The app follows the take: opened, a take of 9H then 7H30 then lying
/// dial up turns the dial to 7H30, its upright stop last read, not to
/// 12H for the flat stop at its end; a take all at 9H, to 9H (#1993).
#[test]
fn an_opened_take_turns_the_dial_to_its_upright_stop_last_read() {
    let stops = [
        AppPosition::CrownDown,
        AppPosition::Up7h30,
        AppPosition::DialUp,
    ];
    let (app, base) = crate::app::poise_tests::saved_and_opened("dial-turn", &stops);
    let ctx = egui::Context::default();
    app.dial_follows(&ctx);
    let turn = DialTurn::get(&ctx);
    let top = turn.top(1.0e6).rem_euclid(360.0);
    assert!((top - 225.0).abs() < 1e-9, "{top}");
    let _ = std::fs::remove_dir_all(&base);
    // A take in one stop, which has no change of position kept: that stop.
    let (app, base) =
        crate::app::poise_tests::saved_and_opened("dial-turn1", &[AppPosition::CrownDown]);
    let ctx = egui::Context::default();
    app.dial_follows(&ctx);
    let top = DialTurn::get(&ctx).top(1.0e6).rem_euclid(360.0);
    assert!((top - 270.0).abs() < 1e-9, "{top}");
    let _ = std::fs::remove_dir_all(&base);
}
