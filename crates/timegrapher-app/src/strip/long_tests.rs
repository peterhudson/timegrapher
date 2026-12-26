//! A strip days long costs a frame no more than a short one: what it draws
//! is held to what it can show, and stands while the paper has hardly
//! moved (#4240).

use super::lines::{column_s, runs_thinned, thinned};
use super::*;

/// Readings every half second for `hours`, each a little off the last.
fn readings(hours: f64) -> Vec<[f64; 2]> {
    (0..(hours * 7200.0) as i64)
        .map(|i| [i as f64 * 0.5, 280.0 + (i * 7 % 40) as f64 / 10.0])
        .collect()
}

/// One frame of a strip `span_s` long whose paper ends at `end`: how many
/// points of lines and how many dots it hands over to be drawn.
fn drawn(
    ctx: &egui::Context,
    beats: &[Beat],
    (span_s, end): (f64, f64),
    extras: &Extras,
) -> (usize, Vec<Pos2>) {
    let view = StripView {
        half_width_ms: 10.0,
        span_s,
        horizontal: true,
        still: false,
        clock: false,
    };
    let anchor = Anchor::centre_on(&beats[..8], 0.125, 8);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0))),
        ..Default::default()
    };
    let size = Vec2::new(860.0, 360.0);
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            draw_strip(ui, beats, 0.125, anchor, end, &view, extras, size);
        });
    });
    let (mut line, mut dots) = (0, Vec::new());
    for c in &out.shapes {
        match &c.shape {
            egui::Shape::Path(p) => line += p.points.len(),
            egui::Shape::Circle(c) => dots.push(c.center),
            _ => {}
        }
    }
    (line, dots)
}

fn beats(hours: f64) -> Vec<Beat> {
    (0..(hours * 28_800.0) as i64)
        .map(|index| Beat {
            index,
            time: index as f64 * 0.125,
            quality: 1.0,
        })
        .collect()
}

fn amplitude(points: Vec<[f64; 2]>) -> [Overlay; 1] {
    [Overlay {
        name: "Amplitude",
        short: "Amp.",
        unit: "°",
        color: Color32::WHITE,
        min_span: 10.0,
        points,
    }]
}

/// 65 hours of beats and readings give the window no more than a few
/// times what a 30 minute strip does, where it once gave 130 times.
#[test]
fn a_strip_of_65_hours_draws_little_more_than_one_of_30_minutes() {
    let ctx = egui::Context::default();
    let count = |hours: f64, thin: bool| {
        let span = hours * 3600.0;
        let mut points = readings(hours);
        if thin {
            points = thinned(&points, column_s(span, 860.0));
        }
        let overlays = amplitude(points);
        let extras = Extras {
            overlays: &overlays,
            thinned: thin,
            ..Extras::default()
        };
        let (line, dots) = drawn(&ctx, &beats(hours), (span, span), &extras);
        (line, dots.len())
    };
    let short = count(0.5, false);
    let long = count(65.0, true);
    assert!(short.0 > 3000, "{short:?}");
    assert!(long.0 <= 860 * 16, "{long:?} against {short:?}");
    assert!(long.1 <= 2 * short.1, "{long:?} against {short:?}");
}

/// In each column the lowest and the highest reading stay, so one odd
/// reading among hours still shows, and so do the first and the last.
#[test]
fn thinned_keeps_every_columns_lowest_and_highest() {
    let mut points = readings(49.0);
    points[100_003][1] = 361.0;
    points[200_007][1] = 12.0;
    let column = column_s(49.0 * 3600.0, 860.0);
    let kept = thinned(&points, column);
    assert!(kept.len() <= 860 * 16, "{}", kept.len());
    assert!(kept.contains(&points[100_003]) && kept.contains(&points[200_007]));
    assert_eq!(kept.first(), points.first());
    assert_eq!(kept.last(), points.last());
    let reach = |points: &[[f64; 2]]| {
        let mut by = std::collections::BTreeMap::new();
        for p in points {
            let e = by
                .entry((p[0] / column) as i64)
                .or_insert((f64::INFINITY, f64::NEG_INFINITY));
            *e = (e.0.min(p[1]), e.1.max(p[1]));
        }
        by
    };
    assert_eq!(reach(&kept), reach(&points));
    assert!(kept.windows(2).all(|w| w[0][0] < w[1][0]));
}

/// A stretch with no reading, and one read with no value, break the line
/// thinned where they break it whole.
#[test]
fn a_thinned_line_breaks_where_the_whole_one_does() {
    let mut points = readings(10.0);
    points.drain(20_000..26_000);
    for p in &mut points[40_000..41_000] {
        p[1] = f64::NAN;
    }
    let end = 10.0 * 3600.0;
    let ends = |runs: Vec<Vec<[f64; 2]>>| -> Vec<([f64; 2], [f64; 2])> {
        runs.iter().map(|r| (r[0], r[r.len() - 1])).collect()
    };
    let whole = ends(lines::runs(&points, 0.0, end));
    assert_eq!(whole.len(), 3);
    let thin = thinned(&points, column_s(end, 860.0));
    assert_eq!(ends(runs_thinned(&thin, 0.0, end)), whole);
}

/// Listening, the dots stand while the paper moves by less than a quarter
/// of a pixel, and are placed again past that, or when beats on show are
/// read again. A short strip's are placed for every beat.
#[test]
fn dots_stand_until_the_paper_has_moved_enough_to_see() {
    let ctx = egui::Context::default();
    let beats = beats(20.0);
    let at = |past_gen| Extras {
        past_gen: Some(past_gen),
        beats_gen: Some(1),
        ..Extras::default()
    };
    let (span, end) = (19.0 * 3600.0, 19.0 * 3600.0);
    // A quarter of a pixel is about 21 s.
    let (_, first) = drawn(&ctx, &beats, (span, end), &at(1));
    let (_, soon) = drawn(&ctx, &beats, (span + 10.0, end + 10.0), &at(1));
    assert_eq!(first, soon);
    let (_, later) = drawn(&ctx, &beats, (span + 60.0, end + 60.0), &at(1));
    assert_ne!(first, later);
    let mut moved = beats.clone();
    for b in &mut moved[100_000..200_000] {
        b.time += 0.003;
    }
    let (_, read_again) = drawn(&ctx, &moved, (span + 60.0, end + 60.0), &at(2));
    assert_ne!(later, read_again);
    let (_, short) = drawn(&ctx, &beats, (60.0, 100.0), &at(2));
    let (_, next) = drawn(&ctx, &beats, (60.0, 100.2), &at(2));
    assert_ne!(short, next);
}

/// Two days of readings that wander and jump, some far out, as a real
/// watch's do.
fn wandering(hours: f64) -> Vec<[f64; 2]> {
    let mut seed = 1_u64;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 20_001) as f64 / 10_000.0 - 1.0
    };
    let (mut near, mut n) = (0.0, 0);
    let mut points = readings(hours);
    for p in &mut points {
        // Each reading shares most of its beats with the one before.
        near = 0.95 * near + noise();
        n += 1;
        let odd = if n % 9_973 == 0 { 25.0 * noise() } else { 0.0 };
        p[1] = 285.0 - p[0] / 3000.0 + 1.6 * near + odd;
    }
    points
}

/// Where reading `p` lies on a strip 900 by 400 points that is `span` s
/// long.
fn place(p: &[f64; 2], span: f64) -> egui::Vec2 {
    let y = 1.0 - (p[1] - 185.0) / 135.0;
    Vec2::new((p[0] / span * 900.0) as f32, (y * 400.0) as f32)
}

/// The ink of the lines `runs` on that strip, on a screen
/// of `scale` pixels to a point: how many pixels wide it is, and each
/// pixel's cover, 0 to 255, row by row.
fn ink(span: f64, scale: f32, runs: &[Vec<[f64; 2]>]) -> (usize, Vec<u8>) {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(scale);
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0));
    let shapes = runs.iter().map(|run| {
        let line = run.iter().map(|p| place(p, span).to_pos2()).collect();
        egui::epaint::ClippedShape {
            clip_rect: r,
            shape: egui::Shape::line(line, Stroke::new(1.6_f32, Color32::WHITE)),
        }
    });
    let shapes = shapes.collect();
    let wide = (r.width() * scale) as usize;
    let high = (r.height() * scale) as usize;
    let mut cover = vec![0.0_f32; wide * high];
    for p in ctx.tessellate(shapes, scale) {
        let egui::epaint::Primitive::Mesh(m) = p.primitive else {
            continue;
        };
        for tri in m.indices.chunks(3) {
            let v = [0, 1, 2].map(|k| m.vertices[tri[k] as usize]);
            fill(&mut cover, wide, scale, v);
        }
    }
    (
        wide,
        cover.iter().map(|c| (c * 255.0).round() as u8).collect(),
    )
}

/// Lay the triangle `v` on the pixels of `cover` whose middles it holds,
/// as a graphics card does.
fn fill(cover: &mut [f32], wide: usize, scale: f32, v: [egui::epaint::Vertex; 3]) {
    let [a, b, c] = v.map(|v| (v.pos.to_vec2() * scale).to_pos2());
    let cross = |o: Pos2, p: Pos2, q: Pos2| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let area = cross(a, b, c);
    if area == 0.0 {
        return;
    }
    let least = |f: fn(Pos2) -> f32| f(a).min(f(b)).min(f(c)).floor().max(0.0) as usize;
    let most = |f: fn(Pos2) -> f32| f(a).max(f(b)).max(f(c)).ceil().max(0.0) as usize;
    let high = cover.len() / wide;
    for y in least(|p| p.y)..most(|p| p.y).min(high) {
        for x in least(|p| p.x)..most(|p| p.x).min(wide) {
            let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            let share = [
                cross(b, c, p) / area,
                cross(c, a, p) / area,
                cross(a, b, p) / area,
            ];
            if share.iter().all(|s| *s >= 0.0) {
                let alpha: f32 = (share.iter().zip(&v))
                    .map(|(s, v)| s * f32::from(v.color.a()) / 255.0)
                    .sum();
                let under = &mut cover[y * wide + x];
                *under = alpha + *under * (1.0 - alpha);
            }
        }
    }
}

/// Two days of readings thinned show in every column of the screen's pixels
/// all the range the readings there have, as drawn whole, and as solid, on
/// a screen of one or two pixels to a point (Peter on #4240).
#[test]
fn every_pixel_of_a_thinned_line_shows_its_readings_whole_range() {
    let hours = 49.0;
    let span = hours * 3600.0;
    let points = wandering(hours);
    for scale in [1.0_f32, 2.0] {
        let thin = thinned(&points, column_s(span, 900.0 * f64::from(scale)));
        assert!(thin.len() * 10 < points.len(), "{}", thin.len());
        let (wide, whole) = ink(span, scale, &lines::runs(&points, 0.0, span));
        let (_, thin) = ink(span, scale, &runs_thinned(&thin, 0.0, span));
        let mut range = vec![(f32::INFINITY, f32::NEG_INFINITY); wide];
        for p in &points {
            let at = place(p, span) * scale;
            let r = &mut range[at.x as usize];
            *r = (r.0.min(at.y), r.1.max(at.y));
        }
        for (x, (top, bottom)) in range.into_iter().enumerate() {
            for drawn in [&whole, &thin] {
                let gap = (top.ceil() as usize..bottom.floor() as usize)
                    .find(|y| drawn[y * wide + x] < 200);
                assert_eq!(gap, None, "column {x} of {top} to {bottom}, scale {scale}");
            }
        }
        let differ = whole.iter().zip(&thin);
        let differ = differ.filter(|(a, b)| a.abs_diff(**b) > 64).count();
        let inked = whole.iter().filter(|i| **i > 127).count();
        assert!(differ * 50 < inked, "{differ} pixels of {inked} differ");
    }
}

/// One reading missing in every nine breaks the whole line too shortly to
/// see, so it doesn't break the thinned one, which then would hold every
/// reading (#4264).
#[test]
fn breaks_too_short_to_see_are_thinned_too() {
    let mut points = readings(49.0);
    let mut i = 0;
    points.retain(|_| {
        i += 1;
        i % 9 != 0
    });
    let thin = thinned(&points, column_s(49.0 * 3600.0, 860.0));
    assert!(thin.len() <= 860 * 16, "{}", thin.len());
    assert!(thin.iter().all(|p| p[1].is_finite()));
}

/// A thinned line is painted whole, though what is left of its readings is
/// unevenly spaced.
#[test]
fn a_thinned_line_is_painted_without_holes() {
    let ctx = egui::Context::default();
    let span = 49.0 * 3600.0;
    let overlays = amplitude(thinned(&readings(49.0), column_s(span, 860.0)));
    let painted = |overlays: &[Overlay]| {
        let extras = Extras {
            overlays,
            thinned: true,
            ..Extras::default()
        };
        drawn(&ctx, &beats(1.0), (span, span), &extras).0
    };
    assert_eq!(painted(&overlays) - painted(&[]), overlays[0].points.len());
}
