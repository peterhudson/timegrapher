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
    drawn_turned_in(pic, turn, now, 600.0)
}

/// [`drawn_turned`] in a square `side` points across.
fn drawn_turned_in(
    pic: &Picture<'_>,
    turn: DialTurn,
    now: f64,
    side: f32,
) -> (Vec<(String, egui::Rect, f32)>, Vec<egui::Pos2>) {
    let (shapes, _) = drawn_dial(pic, turn, (now, Vec2::splat(side)), None);
    texts_and_dots(&shapes)
}

/// The dial drawn in a rect `size` across at the origin, with the turn
/// `turn` kept, at time `now` and the pointer at `pointer`: every shape,
/// and the stop under the pointer.
fn drawn_dial(
    pic: &Picture<'_>,
    turn: DialTurn,
    (now, size): (f64, Vec2),
    pointer: Option<egui::Pos2>,
) -> (Vec<egui::epaint::ClippedShape>, Option<Stop>) {
    drawn_dial_in(pic, turn, (now, size), pointer, PositionNames::Crown)
}

/// [`drawn_dial`] with the positions named in `names`.
fn drawn_dial_in(
    pic: &Picture<'_>,
    turn: DialTurn,
    (now, size): (f64, Vec2),
    pointer: Option<egui::Pos2>,
    names: PositionNames,
) -> (Vec<egui::epaint::ClippedShape>, Option<Stop>) {
    let ctx = egui::Context::default();
    turn.put(&ctx);
    crate::app::position::set_names(&ctx, names);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut under = None;
    let mut out = None;
    // A second frame, so the pointer moved in the first is hovering.
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            time: Some(now),
            events: pointer.map(egui::Event::PointerMoved).into_iter().collect(),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    under = draw_dial(ui, rect, pic);
                });
        }));
    }
    (out.expect("drawn").shapes, under)
}

/// Each text drawn, its box and its angle; and each point's dot.
fn texts_and_dots(
    shapes: &[egui::epaint::ClippedShape],
) -> (Vec<(String, egui::Rect, f32)>, Vec<egui::Pos2>) {
    let mut texts = Vec::new();
    let mut circles = Vec::new();
    for c in shapes {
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
        ring: None,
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
        turn.follow(0, stop.top_deg(), 0.0);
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

/// In Hour Down the case turns as in the other names, but each stop is
/// drawn at the hour that names it: turned to a stop, its Down name is the
/// lowest and its dot straight below the middle, at the bottom of the
/// watch (#3014: at 3 Down, "3 Down" beside the 3 o'clock, not the 9).
#[test]
fn in_hour_down_each_stop_turned_to_is_marked_at_the_bottom() {
    let pic = eight_points();
    let names = PositionNames::HourDown;
    let hour = |p: &Stop| hour_short_in(p.top_deg().unwrap(), names);
    for stop in Stop::UPRIGHT {
        let (shapes, _) = drawn_dial_in(
            &pic,
            turned_to(stop),
            (10.0, Vec2::splat(600.0)),
            None,
            names,
        );
        let (texts, dots) = texts_and_dots(&shapes);
        let named: Vec<&(String, egui::Rect, f32)> = texts
            .iter()
            .filter(|(t, _, _)| Stop::UPRIGHT.iter().any(|p| hour(p) == *t))
            .collect();
        assert_eq!(named.len(), 8, "{texts:?}");
        let lowest = named
            .iter()
            .max_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y))
            .unwrap();
        assert_eq!(lowest.0, hour(&stop), "{stop:?}");
        assert!((lowest.1.center().x - 300.0).abs() < 1.0, "{lowest:?}");
        // This stop's dot is the one on the spoke straight down; its rate,
        // the stop's index in eight_points, sets how far out it is.
        let down: Vec<&egui::Pos2> = dots
            .iter()
            .filter(|d| (d.x - 300.0).abs() < 0.01 && d.y > 300.0)
            .collect();
        assert_eq!(down.len(), 1, "{stop:?}: {dots:?}");
        let up: Vec<&egui::Pos2> = dots
            .iter()
            .filter(|d| (d.x - 300.0).abs() < 0.01 && d.y < 300.0)
            .collect();
        assert_eq!(up.len(), 1, "{stop:?}: {dots:?}");
        let i = Stop::UPRIGHT.iter().position(|p| *p == stop).unwrap();
        let opposite = (i + 4) % 8;
        // Further out when faster: the rate rises with the index.
        assert_eq!(
            (down[0].y - 300.0) > (300.0 - up[0].y),
            i > opposite,
            "{stop:?}: {down:?} {up:?}"
        );
    }
}

/// The name at the crown, lit, as drawn with 12H at the top: its text's
/// box. In `names`, with `lit` the stop being worked on.
fn lit_name_at_crown(names: PositionNames, lit: Stop) -> egui::Rect {
    let pic = eight_points();
    let ctx = egui::Context::default();
    DialTurn::default().put(&ctx);
    crate::app::position::set_names(&ctx, names);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(600.0));
    let mut out = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            time: Some(10.0),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            crate::position_lanes::set_now(ctx, Some(lit));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    draw_dial(ui, rect, &pic);
                });
        }));
    }
    let (texts, _) = texts_and_dots(&out.expect("drawn").shapes);
    let name = hour_short_in(lit.top_deg().unwrap(), names);
    texts
        .into_iter()
        .find(|(t, _, _)| *t == name)
        .map(|(_, r, _)| r)
        .unwrap_or_else(|| panic!("{name} drawn"))
}

/// In Hour Down the name at the crown, 3 Down, lit, sits where Crown's lit 3H
/// does: past the crown and pushed out along the crown's spoke, never on
/// it (Vernon 218 on #3016: placed by the hour it is drawn at, #3014).
#[test]
fn in_hour_down_the_lit_name_at_the_crown_sits_where_crowns_does() {
    let down = lit_name_at_crown(PositionNames::HourDown, Stop::H9);
    let crown = lit_name_at_crown(PositionNames::Crown, Stop::H3);
    assert!(
        down.center().distance(crown.center()) < 0.01,
        "{down:?} {crown:?}"
    );
}

/// In Hour Down, turned to 3 Down (9H at the top), the pointer below the
/// middle names 3 Down, the stop drawn there, and above it 9 Down (#3014).
#[test]
fn in_hour_down_the_pointer_names_the_stop_drawn_under_it() {
    let pic = eight_points();
    let at = |p: egui::Pos2| {
        drawn_dial_in(
            &pic,
            turned_to(Stop::H9),
            (10.0, Vec2::splat(600.0)),
            Some(p),
            PositionNames::HourDown,
        )
        .1
    };
    assert_eq!(at(egui::pos2(300.0, 360.0)), Some(Stop::H9));
    assert_eq!(at(egui::pos2(300.0, 240.0)), Some(Stop::H3));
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
    let _ = app.free_table(&ctx);
    app.dial_follows(&ctx);
    let turn = DialTurn::get(&ctx);
    let top = turn.top(1.0e6).rem_euclid(360.0);
    assert!((top - 225.0).abs() < 1e-9, "{top}");
    let _ = std::fs::remove_dir_all(&base);
    // A take in one stop, which has no change of position kept: that stop.
    let (app, base) =
        crate::app::poise_tests::saved_and_opened("dial-turn1", &[AppPosition::CrownDown]);
    let ctx = egui::Context::default();
    let _ = app.free_table(&ctx);
    app.dial_follows(&ctx);
    let top = DialTurn::get(&ctx).top(1.0e6).rem_euclid(360.0);
    assert!((top - 270.0).abs() < 1e-9, "{top}");
    let _ = std::fs::remove_dir_all(&base);
}

/// `saved` opened on `app`'s Bench as a saved take is opened.
fn open_on(app: &mut TimegrapherApp, saved: &std::path::Path) {
    app.start_batch(saved);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
    // Its table read now, as the window has it once read in the
    // background.
    let _ = app.free_table(&egui::Context::default());
}

/// The turn follows the take on the Bench, in one window (Hugh 136): a
/// take at 9H turns the dial to 9H; a take then opened that lay dial up
/// throughout turns it back to 12H; and after Turn to 12H at the Top, a
/// new take at 9H turns it to 9H again.
#[test]
fn the_dial_follows_the_take_on_the_bench() {
    let (nine, nine_base) =
        crate::app::poise_tests::saved_and_opened("dial-take9", &[AppPosition::CrownDown]);
    let (flat, flat_base) =
        crate::app::poise_tests::saved_and_opened("dial-takeDU", &[AppPosition::DialUp]);
    drop((nine, flat));
    let kept = |base: &std::path::Path| {
        let dir = std::fs::read_dir(base.join("saved")).expect("saved");
        dir.flatten().next().expect("one take").path()
    };
    let (nine_at, flat_at) = (kept(&nine_base), kept(&flat_base));
    let ctx = egui::Context::default();
    let top = |ctx: &egui::Context| DialTurn::get(ctx).top(1.0e6).rem_euclid(360.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    open_on(&mut app, &nine_at);
    app.dial_follows(&ctx);
    assert!((top(&ctx) - 270.0).abs() < 1e-9, "(a) {}", top(&ctx));
    open_on(&mut app, &flat_at);
    app.dial_follows(&ctx);
    assert!(top(&ctx) < 1e-9, "(b) {}", top(&ctx));
    open_on(&mut app, &nine_at);
    app.dial_follows(&ctx);
    let mut turn = DialTurn::get(&ctx);
    turn.turn_to_twelve(0.0);
    turn.put(&ctx);
    assert!(top(&ctx) < 1e-9, "reset {}", top(&ctx));
    open_on(&mut app, &nine_at);
    app.dial_follows(&ctx);
    assert!((top(&ctx) - 270.0).abs() < 1e-9, "(c) {}", top(&ctx));
    let _ = std::fs::remove_dir_all(&nine_base);
    let _ = std::fs::remove_dir_all(&flat_base);
}

/// Turned to each stop, at several sizes, a ring's number keeps the
/// names' clear gap from every hour's name (Hugh 136: at 10H30 the outer
/// ring's "0" sat on "6H"), and its backing never covers another number's
/// (Walter 174: before a wave the numbers run near level and lost their
/// minus signs).
#[test]
fn turned_ring_numbers_keep_clear_of_the_names_and_each_other() {
    let names: Vec<String> = Stop::UPRIGHT
        .iter()
        .map(|p| hour_short_in(p.top_deg().unwrap(), PositionNames::Crown))
        .collect();
    let first_two = Picture {
        points: vec![(270.0, -30.0, None), (225.0, -42.0, None)],
        ..eight_points()
    };
    // And a fitted test, its numbers on the slowest bearing: at 280 pt
    // turned to 7H30, its "10" sat a point off a name.
    let readings = super::tests::heavy_at_4h30(170.0);
    let fit = guided::poise_fit(&readings);
    let fitted = Picture {
        points: poise_picture::points(&readings),
        fit: fit.as_ref(),
        mean: guided::poise_mean(&readings),
        ..eight_points()
    };
    let pics = [eight_points(), first_two, fitted];
    let sides = [600.0, 420.0, 320.0, 280.0, 260.0];
    let mut drawn = 0;
    for (pic, side) in pics.iter().flat_map(|p| sides.map(|s| (p, s))) {
        for stop in Stop::UPRIGHT {
            let mut turn = DialTurn::default();
            turn.follow(0, stop.top_deg(), 0.0);
            let (texts, _) = drawn_turned_in(pic, turn, 10.0, side);
            let name_boxes: Vec<egui::Rect> = texts
                .iter()
                .filter(|(t, _, _)| names.contains(t))
                .map(|(_, r, _)| r.expand(NAME_CLEAR))
                .collect();
            let numbers: Vec<egui::Rect> = texts
                .iter()
                .filter(|(t, _, _)| t.replace('\u{2212}', "-").parse::<f64>().is_ok())
                .map(|(_, r, _)| r.expand(BACKING))
                .collect();
            drawn += numbers.len();
            for (i, n) in numbers.iter().enumerate() {
                assert!(
                    !name_boxes.iter().any(|b| b.intersects(*n)),
                    "{stop:?}: number {n:?} by a name: {texts:?}"
                );
                assert!(
                    !numbers[..i].iter().any(|m| m.intersects(*n)),
                    "{stop:?}: numbers overlap: {texts:?}"
                );
            }
        }
    }
    assert!(drawn > 100, "{drawn} numbers drawn");
}

/// Turned to each stop, the lit name at the top, out along its spoke in
/// its teal box, stays inside a short pane's Dial (Walter 174: at 3H the
/// lit "3H" past the crown was drawn above the room).
#[test]
fn the_lit_name_at_the_top_fits_a_short_dial() {
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 320.0));
    for stop in Stop::UPRIGHT {
        let top = stop.top_deg().unwrap();
        let outer = dial_ring_at(rect, top);
        let dial = Dial {
            centre: rect.center(),
            inner: outer * 0.15,
            outer,
            scale: (0.0, 1.0, 1.0),
            top,
            from_top: 0.0,
        };
        let name = hour_name_box(&dial, top, Vec2::new(30.0, LABEL_H));
        let lit_top = name.top() - crate::position_lanes::LIT_PAD_Y - LIT_OUT;
        assert!(lit_top >= rect.top(), "{stop:?}: {lit_top} {name:?}");
    }
}

/// A take of 9H then 3H, 22 s each, opened: 3H is too short to read, so
/// the Dial rests at 9H, the stop last read, as core's `top_deg` for the
/// MCP view gives (Norm 158), not at 3H, the stop last heard.
#[test]
fn an_opened_take_passes_over_a_last_stop_too_short_to_read() {
    let stops = [AppPosition::CrownDown, AppPosition::CrownUp];
    let (app, base) =
        crate::app::poise_tests::saved_and_opened_after("dial-short", &stops, 22.0, |_| {});
    let ctx = egui::Context::default();
    let read = app
        .free_table(&ctx)
        .map(|t| t.upright.0)
        .unwrap_or_default();
    let read_at: Vec<_> = read.iter().map(|r| r.position).collect();
    assert_eq!(
        read_at,
        [timegrapher_core::session::Position::H9],
        "{read_at:?}"
    );
    app.dial_follows(&ctx);
    let top = DialTurn::get(&ctx).top(1.0e6).rem_euclid(360.0);
    assert!((top - 270.0).abs() < 1e-9, "{top}");
    assert_eq!(poise_picture::rest_top_deg(&read), Some(270.0));
    let _ = std::fs::remove_dir_all(&base);
}

/// The turn kept after a turn to `stop` is over.
fn turned_to(stop: Stop) -> DialTurn {
    let mut turn = DialTurn::default();
    turn.follow(0, stop.top_deg(), 0.0);
    turn
}

/// Turned to 9H at the top, the pointer straight above the middle names
/// 9H, the stop drawn there, not 12H (Vernon 214, mutant 6).
#[test]
fn the_pointer_names_the_stop_drawn_under_it_when_turned() {
    let pic = eight_points();
    let above = egui::pos2(300.0, 240.0);
    let (_, under) = drawn_dial(
        &pic,
        turned_to(Stop::H9),
        (10.0, Vec2::splat(600.0)),
        Some(above),
    );
    assert_eq!(under, Some(Stop::H9));
    let (_, under) = drawn_dial(
        &pic,
        DialTurn::default(),
        (10.0, Vec2::splat(600.0)),
        Some(above),
    );
    assert_eq!(under, Some(Stop::H12));
}

/// The crown's knurl lines as drawn, each line's middle.
fn knurl_drawn(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Pos2> {
    let knurl = poise_case::KNURL_LINE_PX as f32;
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.width == knurl => {
                Some(points[0].lerp(points[1], 0.5))
            }
            _ => None,
        })
        .collect()
}

/// Turned to 9H at the top (crown down), the drawn case's crown lies
/// below the middle; with 12H at the top, right of it (Vernon 214,
/// mutant 8).
#[test]
fn the_case_is_drawn_turned_with_the_dial() {
    let pic = eight_points();
    let size = Vec2::splat(600.0);
    let (shapes, _) = drawn_dial(&pic, turned_to(Stop::H9), (10.0, size), None);
    let knurl = knurl_drawn(&shapes);
    assert!(!knurl.is_empty());
    assert!(
        knurl
            .iter()
            .all(|p| p.y > 400.0 && (p.x - 300.0).abs() < 40.0),
        "{knurl:?}"
    );
    let (shapes, _) = drawn_dial(&pic, DialTurn::default(), (10.0, size), None);
    let knurl = knurl_drawn(&shapes);
    assert!(
        knurl
            .iter()
            .all(|p| p.x > 400.0 && (p.y - 300.0).abs() < 40.0),
        "{knurl:?}"
    );
}

/// At each of the eight tops, in a short wide pane where the turned case
/// is taller than the 12H ring allows, the case's outline lies inside the
/// Dial's rect (Vernon 214, mutant 7).
#[test]
fn the_turned_case_fits_inside_the_dial() {
    let pic = eight_points();
    let size = Vec2::new(900.0, 320.0);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let line = 2.0 * poise_case::CASE_LINE_PX as f32;
    for stop in Stop::UPRIGHT {
        let (shapes, _) = drawn_dial(&pic, turned_to(stop), (10.0, size), None);
        let outline: Vec<egui::Pos2> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Path(p) if p.closed && p.stroke.width == line => {
                    Some(p.points.clone())
                }
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!outline.is_empty(), "{stop:?}");
        assert!(
            outline.iter().all(|p| rect.contains(*p)),
            "{stop:?}: {:?}",
            outline
                .iter()
                .filter(|p| !rect.contains(**p))
                .collect::<Vec<_>>()
        );
    }
}

/// Listening, the Dial turns to the Position card's stop: Crown Up, 3H
/// at the top (Vernon 214, mutant 9).
#[test]
fn listening_the_dial_turns_to_the_cards_stop() {
    let base = std::env::temp_dir().join(format!("tg-app-dial-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::new(
        48_000,
        timegrapher_core::live::LiveConfig::default(),
    ));
    let _tx = crate::app::tests::queued_capture(&mut app, &base);
    app.set_position(AppPosition::CrownUp);
    assert!(app.running());
    let ctx = egui::Context::default();
    app.dial_follows(&ctx);
    let top = DialTurn::get(&ctx).top(1.0e6).rem_euclid(360.0);
    assert!((top - 90.0).abs() < 1e-9, "{top}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of 3H, 9H, then 3H again, opened: as heard, the Dial rests at
/// 3H. With all but 5 s of that last 3H masked, too little of it to read,
/// it rests at 9H, the stop last read, though 3H's row is still read from
/// its first time (Max 130: core's rule over each stretch heard).
#[test]
fn an_opened_take_passes_over_a_stop_heard_again_too_short() {
    use timegrapher_core::session::Position as P;
    let stops = [
        AppPosition::CrownUp,
        AppPosition::CrownDown,
        AppPosition::CrownUp,
    ];
    let (mut app, base) =
        crate::app::poise_tests::saved_and_opened_after("dial-again", &stops, 30.0, |_| {});
    let top = |app: &TimegrapherApp| {
        let ctx = egui::Context::default();
        let read = app
            .free_table(&ctx)
            .map(|t| t.upright.0)
            .unwrap_or_default();
        let mut read_at: Vec<P> = read.iter().map(|r| r.position).collect();
        read_at.sort_by(|a, b| a.top_deg().partial_cmp(&b.top_deg()).unwrap());
        assert_eq!(read_at, [P::H3, P::H9], "{read_at:?}");
        app.dial_follows(&ctx);
        DialTurn::get(&ctx).top(1.0e6).rem_euclid(360.0)
    };
    let heard = top(&app);
    assert!((heard - 90.0).abs() < 1e-9, "{heard}");
    let end = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.put_masked(vec![(end - 25.0, end)]);
    let cut = top(&app);
    assert!((cut - 270.0).abs() < 1e-9, "{cut}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Clearing the Bench turns the Dial back to 12H at the top: a take at
/// 9H opened turns it to 9H, and New Session, with no take left, back to
/// 12H (Hugh 136's ask 1; Vernon 214).
#[test]
fn clearing_the_bench_turns_the_dial_back_to_twelve() {
    let (mut app, base) =
        crate::app::poise_tests::saved_and_opened("dial-clear", &[AppPosition::CrownDown]);
    let ctx = egui::Context::default();
    let _ = app.free_table(&ctx);
    app.dial_follows(&ctx);
    let top = |ctx: &egui::Context| DialTurn::get(ctx).top(1.0e6).rem_euclid(360.0);
    assert!((top(&ctx) - 270.0).abs() < 1e-9, "{}", top(&ctx));
    app.new_session();
    assert!(app.bench.recording.live.is_none());
    app.dial_follows(&ctx);
    assert!(top(&ctx) < 1e-9, "{}", top(&ctx));
    let _ = std::fs::remove_dir_all(&base);
}

/// Each text drawn on the Plot (`plot`) or the Dial of `pic` in a 600 pt
/// square, with `lit` the stop being worked on, in `names`.
fn drawn_lit(
    pic: &Picture<'_>,
    plot: bool,
    names: PositionNames,
    lit: Stop,
) -> Vec<(String, egui::Rect, f32)> {
    let ctx = egui::Context::default();
    DialTurn::default().put(&ctx);
    crate::app::position::set_names(&ctx, names);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(600.0));
    let mut out = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            time: Some(10.0),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            crate::position_lanes::set_now(ctx, Some(lit));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    if plot {
                        draw_plot(ui, rect, pic);
                    } else {
                        draw_dial(ui, rect, pic);
                    }
                });
        }));
    }
    texts_and_dots(&out.expect("drawn").shapes).0
}

/// A 12 or 16 stop test at a dial stop between the 45° hours (8H, 8H15)
/// has that stop's own name drawn on the Plot and on the Dial, in the
/// names chosen, and none while a 45° hour is read, which is lit as it
/// was (Vernon 291 on #3148, Hugh 129 on #2967).
#[test]
fn a_dial_stop_being_read_is_named_on_the_plot_and_the_dial() {
    let pic = eight_points();
    for (quarters, names) in [
        (32, PositionNames::Crown),
        (33, PositionNames::Crown),
        (33, PositionNames::HourDown),
    ] {
        let stop = Stop::at_quarters(quarters);
        let name = AppPosition::of_core(stop)
            .expect("a dial stop")
            .code_in(names);
        for plot in [false, true] {
            let texts = drawn_lit(&pic, plot, names, stop);
            assert_eq!(
                texts.iter().filter(|(t, _, _)| t == name).count(),
                1,
                "plot {plot}, {name}: {texts:?}"
            );
        }
    }
    // At 7H30, a 45° hour, nothing more is drawn than the hours' names.
    for plot in [false, true] {
        let at_hour = drawn_lit(&pic, plot, PositionNames::Crown, Stop::at_quarters(30));
        let between = drawn_lit(&pic, plot, PositionNames::Crown, Stop::at_quarters(32));
        assert_eq!(at_hour.len() + 1, between.len(), "plot {plot}");
    }
}

/// At the Plot's least width the Hour Down hours crowd: the half hours'
/// names go, the whole hours' stay, and none overlaps (Hugh 197, Vernon
/// 346 on #3254).
#[test]
fn the_plots_half_hours_give_way_at_its_least_width() {
    let pic = eight_points();
    let ctx = egui::Context::default();
    crate::app::position::set_names(&ctx, PositionNames::HourDown);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(PICTURE_MIN_W, 270.0));
    let mut out = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::splat(600.0),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    draw_plot(ui, rect, &pic);
                });
        }));
    }
    let texts = texts_and_dots(&out.expect("drawn").shapes).0;
    let has = |t: &str| texts.iter().any(|x| x.0 == t);
    for whole in ["6", "9", "12", "3"] {
        assert!(has(whole), "{whole}: {texts:?}");
    }
    for half in ["7:30", "10:30", "1:30", "4:30"] {
        assert!(!has(half), "{half}: {texts:?}");
    }
    let mut axis: Vec<egui::Rect> = texts
        .iter()
        .filter(|t| ["6", "9", "12", "3"].contains(&t.0.as_str()))
        .map(|t| t.1)
        .collect();
    axis.sort_by(|a, b| a.left().total_cmp(&b.left()));
    for pair in axis.windows(2) {
        assert!(pair[0].right() < pair[1].left(), "{pair:?}");
    }
}
