//! Tests of the guided tests' step drawing (#2672): each of the 14
//! positions drawn as core's pose says, and the move into it shown only
//! while the test waits to be turned.

use super::*;
use crate::app::position::Names;
use timegrapher_core::pose::Face;

/// What one drawing painted: the tile, the texts, the filled polygons
/// with their fill, and the palette it drew with.
struct Painted {
    tile: Rect,
    texts: Vec<String>,
    polys: Vec<(Vec<Pos2>, Color32)>,
    pal: &'static theme::Palette,
}

fn paint(shown: (Position, Option<Turn>)) -> Painted {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut tile = Rect::NOTHING;
    let mut pal = None;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            pal = Some(theme::pal(ui));
            tile = draw(ui, shown);
        });
    });
    let mut texts = Vec::new();
    let mut polys = Vec::new();
    for c in &out.shapes {
        match &c.shape {
            Shape::Text(t) => texts.push(t.galley.text().to_string()),
            Shape::Path(p) if p.closed && p.fill != Color32::TRANSPARENT => {
                polys.push((p.points.clone(), p.fill));
            }
            _ => {}
        }
    }
    Painted {
        tile,
        texts,
        polys,
        pal: pal.expect("drawn"),
    }
}

/// The angle of `p` round `c`, degrees clockwise from straight up.
fn bearing(c: Pos2, p: Pos2) -> f64 {
    let d = p - c;
    f64::from(d.x.atan2(-d.y).to_degrees()).rem_euclid(360.0)
}

fn centre_of(points: &[Pos2]) -> Pos2 {
    let n = points.len() as f32;
    let sum = points.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2());
    (sum / n).to_pos2()
}

/// Every one of the 14 steps, the six of the Positions Test and the
/// eight of the Dynamic Poise test, is drawn as core's pose says: the
/// hour at the top written over it (none lying flat), the dial's numbers
/// only where the dial faces the watchmaker, and the crown on its side.
#[test]
fn each_of_the_fourteen_steps_draws_its_face_top_hour_and_crown() {
    let mut drawn = 0;
    for test in [Test::new(), Test::poise()] {
        for &p in test.order() {
            let seen = pose::pose(p.core());
            let got = paint((p, None));
            let at = format!("{:?} {p:?}", test.kind);
            // The hour at the top, alone at the tile's top.
            let tops: Vec<&String> = got.texts.iter().filter(|t| t.contains('H')).collect();
            match seen.top_code {
                Some(code) => assert_eq!(tops, [code], "{at}: {:?}", got.texts),
                None => assert!(tops.is_empty(), "{at}: {:?}", got.texts),
            }
            // The dial's 12 shows only with the dial facing.
            let dial = got.texts.iter().any(|t| t == "12");
            assert_eq!(dial, seen.face == Face::Dial, "{at}: {:?}", got.texts);
            // The crown: the watch's one four-cornered block in the
            // positions ink, on the side core names.
            let crowns: Vec<&Vec<Pos2>> = got
                .polys
                .iter()
                .filter(|(pts, fill)| pts.len() == 4 && *fill == got.pal.positions)
                .map(|(pts, _)| pts)
                .collect();
            assert_eq!(crowns.len(), 1, "{at}");
            let centre = watch_rect(got.tile).center();
            let deg = bearing(centre, centre_of(crowns[0]));
            let off = (deg - seen.crown_deg + 180.0).rem_euclid(360.0) - 180.0;
            assert!(
                off.abs() < 2.0,
                "{at}: crown at {deg:.1}°, core says {}",
                seen.crown_deg
            );
            drawn += 1;
        }
    }
    assert_eq!(drawn, 14);
}

/// The arrow's head: the one three-cornered fill in the accent.
fn heads(got: &Painted) -> Vec<Pos2> {
    got.polys
        .iter()
        .filter(|(pts, fill)| pts.len() == 3 && *fill == got.pal.accent)
        .map(|(pts, _)| pts[0])
        .collect()
}

/// Measuring, the drawing is the position under way and has no arrow;
/// waiting to be turned, it is the next position with the move into it,
/// and the last position measured has no next. The Complication Test,
/// in one position throughout, has no drawing.
#[test]
fn the_drawing_shows_the_next_position_and_its_move_only_while_turning() {
    let mut test = Test::new();
    test.step = 2;
    assert_eq!(
        shown(&test, Phase::Measuring(3.0)),
        Some((Position::CrownDown, None))
    );
    assert_eq!(
        shown(&test, Phase::Turn),
        Some((Position::CrownLeft, Some(Turn::Rotate { deg: 90.0 })))
    );
    test.step = 0;
    assert_eq!(
        shown(&test, Phase::Turn),
        Some((Position::DialDown, Some(Turn::TurnOver)))
    );
    test.step = 5;
    assert_eq!(
        shown(&test, Phase::Turn),
        Some((Position::CrownRight, None))
    );
    assert!(heads(&paint((Position::CrownDown, None))).is_empty());
    let complication = Test::complication(Position::DialUp);
    assert_eq!(shown(&complication, Phase::Measuring(1.0)), None);
    assert_eq!(shown(&complication, Phase::Turn), None);
}

/// Each Dynamic Poise turn is drawn clockwise, the way core turns it:
/// the arrow's head lies clockwise of where its arc starts, round the
/// watch's middle, on the side away from the crown.
#[test]
fn a_poise_turn_is_drawn_clockwise_away_from_the_crown() {
    let mut test = Test::poise();
    for step in 0..test.order().len() - 1 {
        test.step = step;
        let drawn = shown(&test, Phase::Turn).expect("a next stop");
        let got = paint(drawn);
        let tips = heads(&got);
        assert_eq!(tips.len(), 1, "step {step}");
        let centre = watch_rect(got.tile).center();
        let crown = pose::pose(drawn.0.core()).crown_deg;
        let tip = bearing(centre, tips[0]);
        // Half way round and 45° by turns, the arc centred opposite the
        // crown: the head ends half the turn on, clockwise of the far side.
        let turned = if step % 2 == 0 { 180.0 } else { 45.0 };
        assert_eq!(drawn.1, Some(Turn::Rotate { deg: turned }), "step {step}");
        let want = (crown + 180.0 + turned / 2.0).rem_euclid(360.0);
        let off = (tip - want + 180.0).rem_euclid(360.0) - 180.0;
        assert!(
            off.abs() < 4.0,
            "step {step}: head at {tip:.1}°, want {want:.1}°"
        );
    }
}

/// The step panel keeps the drawing in its own place at its left for
/// every step of both tests, and leaves it out of the Complication Test.
#[test]
fn the_step_panel_draws_the_watch_at_its_left() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    for (test, drawn) in [
        (Test::new(), true),
        (Test::poise(), true),
        (Test::complication(Position::DialUp), false),
    ] {
        let mut lefts = Vec::new();
        let mut test = test.timed(10.0, 30.0);
        for step in 0..test.order().len().max(1) {
            test.step = step;
            for phase in [Phase::Settling(5.0), Phase::Measuring(10.0), Phase::Turn] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 400.0))),
                    ..Default::default()
                };
                let mut pal = None;
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        pal = Some(theme::pal(ui));
                        super::super::banner(ui, &test, phase, None);
                    });
                });
                let card = pal.expect("drawn").card;
                let tile = out.shapes.iter().find_map(|c| match &c.shape {
                    Shape::Rect(r) if r.fill == card && r.rect.width() == SIZE => Some(r.rect),
                    _ => None,
                });
                assert_eq!(
                    tile.is_some(),
                    drawn,
                    "{:?} step {step} {phase:?}",
                    test.kind
                );
                lefts.extend(tile.map(|t| t.min));
            }
        }
        lefts.dedup();
        assert!(
            lefts.len() <= 1,
            "{:?}: the drawing moved: {lefts:?}",
            test.kind
        );
    }
}

/// Every arrow head, all three corners, clears the case ring round the
/// watch, for each move of both tests into an upright position (Walter on
/// #2819: the inner barb touched the ring).
#[test]
fn every_arrow_head_clears_the_case() {
    for mut test in [Test::new(), Test::poise()] {
        for step in 0..test.order().len() - 1 {
            test.step = step;
            let drawn = shown(&test, Phase::Turn).expect("a next position");
            if !drawn.0.core().is_vertical() {
                continue;
            }
            let got = paint(drawn);
            let watch = watch_rect(got.tile);
            // The case ring's outer edge: radius 40 and a 4.5 line on the
            // watch's 100 grid.
            let k = (watch.width() - 2.0 * WATCH_INSET) / 100.0;
            let ring = (40.0 + 4.5 / 2.0) * k;
            let corners: Vec<Pos2> = got
                .polys
                .iter()
                .filter(|(pts, fill)| pts.len() == 3 && *fill == got.pal.accent)
                .flat_map(|(pts, _)| pts.clone())
                .collect();
            assert_eq!(corners.len(), 3, "{:?} step {step}", test.kind);
            for c in corners {
                let r = (c - watch.center()).length();
                assert!(
                    r >= ring + 1.0,
                    "{:?} step {step}: a corner {r:.1} pt out, the ring to {ring:.1}",
                    test.kind
                );
            }
        }
    }
}

/// The step panel keeps one height through every step and phase of both
/// tests, at every width, the narrow ones where what happens next wraps
/// beside the drawing included (Walter on #2819: at 800 the Dynamic Poise
/// turn grew the panel by a line, so the pane under it jumped).
#[test]
fn the_step_panel_keeps_one_height_beside_the_drawing() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    for test in [Test::new(), Test::poise()] {
        let mut test = test.timed(20.0, 60.0);
        for w in [420.0, 500.0, 600.0, 700.0, 800.0, 1000.0, 1400.0, 2560.0] {
            let mut heights = Vec::new();
            for step in 0..test.order().len() {
                test.step = step;
                for phase in [
                    Phase::Settling(12.0),
                    Phase::Measuring(30.0),
                    Phase::Paused,
                    Phase::Turn,
                ] {
                    let mut h = 0.0;
                    for _ in 0..2 {
                        let input = egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, 400.0))),
                            ..Default::default()
                        };
                        let _ = ctx.run(input, |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                h = ui
                                    .scope(|ui| super::super::banner(ui, &test, phase, None))
                                    .response
                                    .rect
                                    .height();
                            });
                        });
                    }
                    heights.push((step, phase, h));
                }
            }
            let first = heights[0].2;
            for (step, phase, h) in &heights {
                assert!(
                    (h - first).abs() < 0.5,
                    "{:?} at {w}: step {step} {phase:?} is {h} pt, step 0 settling {first} pt",
                    test.kind
                );
            }
        }
    }
}

/// The Dynamic Poise step panel keeps its height with the amplitude so
/// far given at its first stop, the longest words for it included, as the
/// test settles, measures and is paused (#3604: Pause grew the panel, so
/// the table under it jumped), and gives it until the stop is paused.
#[test]
fn the_amplitude_so_far_never_grows_the_step_panel() {
    use timegrapher_core::poise::{amplitude_now_text, NULL_AMPLITUDE_DEG};
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let near = amplitude_now_text(NULL_AMPLITUDE_DEG, Some(10.0));
    let mut test = Test::poise().timed(20.0, 90.0);
    for names in Names::ALL {
        test.names = names;
        for w in (420..=1400).step_by(5) {
            let panel = |phase, note| {
                let mut h = 0.0;
                let mut said = false;
                for _ in 0..2 {
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(w as f32, 400.0),
                        )),
                        ..Default::default()
                    };
                    let out = ctx.run(input, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            h = ui
                                .scope(|ui| super::super::banner(ui, &test, phase, note))
                                .response
                                .rect
                                .height();
                        });
                    });
                    said = out.shapes.iter().any(|c| match &c.shape {
                        Shape::Text(t) => t.galley.text().contains("Amplitude now"),
                        _ => false,
                    });
                }
                (h, said)
            };
            let plain = panel(Phase::Measuring(30.0), None).0;
            for (phase, shows) in [
                (Phase::Settling(12.0), true),
                (Phase::Measuring(30.0), true),
                (Phase::Paused, false),
                (Phase::Held, false),
                (Phase::Moving, false),
            ] {
                let (h, said) = panel(phase, Some(near.as_str()));
                assert!(
                    (h - plain).abs() < 0.5,
                    "{names:?} at {w}: {phase:?} is {h} pt, with no amplitude {plain} pt"
                );
                assert_eq!(said, shows, "{phase:?}");
            }
        }
    }
}

/// The chips are drawn only where they leave the words beside them a
/// width that reads, 150 points (#3604: at 60, a column a word wide).
#[test]
fn the_chips_leave_the_words_beside_them_room() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let test = Test::poise().timed(20.0, 60.0);
    let (mut with, mut without) = (0, 0);
    for w in (420..=1000).step_by(10) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, 400.0))),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                super::super::banner(ui, &test, Phase::Measuring(30.0), None);
            });
        });
        let words = out.shapes.iter().find_map(|c| match &c.shape {
            Shape::Text(t) if t.galley.text().starts_with("Measuring") => Some(t.pos.x),
            _ => None,
        });
        let chip = out.shapes.iter().find_map(|c| match &c.shape {
            Shape::Rect(r) if r.rect.height() == 16.0 => Some(r.rect.left()),
            _ => None,
        });
        let Some(chip) = chip else {
            without += 1;
            continue;
        };
        with += 1;
        let room = chip - words.expect("the words");
        assert!(room >= 150.0, "at {w}: {room} points of words");
    }
    assert!(
        with > 0 && without > 0,
        "{with} with chips, {without} without"
    );
}

/// Every position has its chip in every phase and choice of names, its
/// words inside it and all of them inside the panel, or, in a panel too
/// narrow for them, none has (#2820, #3058, Walter 299 on #3597).
#[test]
fn the_step_panel_draws_every_chip_inside_it_or_none() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let tests: [fn() -> Test; 2] = [Test::new, Test::poise];
    let each = tests.into_iter().flat_map(|t| Names::ALL.map(|n| (t(), n)));
    for (test, names) in each {
        let mut test = test.timed(20.0, 60.0);
        test.names = names;
        for w in [300.0, 420.0, 700.0, 1000.0, 1900.0] {
            for phase in [
                Phase::Settling(12.0),
                Phase::Measuring(30.0),
                Phase::Paused,
                Phase::Turn,
            ] {
                let mut edge = 0.0;
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, 400.0))),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        edge = ui.max_rect().right();
                        super::super::banner(ui, &test, phase, None);
                    });
                });
                let chips: Vec<Rect> = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        Shape::Rect(r) if r.rect.height() == 16.0 => Some(r.rect),
                        _ => None,
                    })
                    .collect();
                let words: Vec<Rect> = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        Shape::Text(t) => Some(t.galley.rect.translate(t.pos.to_vec2())),
                        _ => None,
                    })
                    .filter(|r| chips.iter().any(|c| c.contains(r.center())))
                    .collect();
                let all = test.order().len();
                let at = format!("{:?} {names:?} at {w} {phase:?}: {chips:?}", test.kind);
                assert!(chips.len() == all || w < 700.0 && chips.is_empty(), "{at}");
                assert!(chips.iter().all(|r| r.right() <= edge), "{edge} {at}");
                assert_eq!(words.len(), chips.len(), "{at}");
                for (word, chip) in words.iter().zip(&chips) {
                    let inside = chip.shrink2(Vec2::new(3.0, 0.0)).x_range();
                    assert!(
                        inside.contains(word.left()) && inside.contains(word.right()),
                        "{word:?} {at}"
                    );
                }
            }
        }
    }
}

/// Over, up and flat each draw their arrow too, as the turns in the
/// plane do (Trevor on #2819: an arrow for the turns alone survived).
#[test]
fn turning_over_standing_up_and_laying_flat_each_draw_an_arrow() {
    let mut test = Test::new();
    test.step = 0;
    let over = shown(&test, Phase::Turn).expect("dial down next");
    assert_eq!(over.1, Some(Turn::TurnOver));
    test.step = 1;
    let up = shown(&test, Phase::Turn).expect("crown down next");
    assert_eq!(up.1, Some(Turn::StandUp));
    let flat = (Position::DialUp, Some(Turn::LayFlat));
    for drawn in [over, up, flat] {
        assert_eq!(heads(&paint(drawn)).len(), 1, "{drawn:?}");
        assert!(heads(&paint((drawn.0, None))).is_empty(), "{drawn:?}");
    }
}

/// Typed angles' name, as long as Add Angles takes (24 characters),
/// fills the tile centred and folds onto more lines, every line of it
/// inside the tile, never cut (Hugh 180).
#[test]
fn a_typed_name_of_24_characters_folds_inside_the_tile() {
    let name = "Crown Up Tilted 30 Right";
    assert_eq!(name.chars().count(), 24);
    let core = timegrapher_core::stop::Stop::typed(name, 30.0, 90.0)
        .ok()
        .and_then(|s| s.key())
        .expect("typed angles have a key");
    let p = Position::of_core(core).expect("an app position");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut tile = Rect::NOTHING;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| tile = draw(ui, (p, None)));
    });
    let texts: Vec<(String, Rect, usize)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
                t.galley.rows.len(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 1, "{texts:?}");
    let (text, rect, rows) = &texts[0];
    assert_eq!(text, name);
    assert!(*rows > 1, "folds: {rows} line");
    assert!(tile.contains_rect(*rect), "{rect:?} in {tile:?}");
    assert!(
        (rect.center().x - tile.center().x).abs() < 1.0,
        "{rect:?} centred in {tile:?}"
    );
}
