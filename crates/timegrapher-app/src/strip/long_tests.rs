//! A strip days long costs a frame no more than a short one: what it draws
//! is held to what it can show, and stands while the paper has hardly
//! moved (#4240).

use super::lines::{column_s, most, runs_thinned, thinned};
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
    assert!(long.0 as f64 <= most(860.0), "{long:?} against {short:?}");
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
    assert!(kept.len() as f64 <= most(860.0), "{}", kept.len());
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
/// of a point, and are placed again past that, or when beats on show are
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
    // A quarter of a point is about 21 s.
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
