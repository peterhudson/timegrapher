//! Hovering the Dynamic Poise table and its picture (#2175): a stop's
//! row rings its point on the plot and the dial, and a point outlines
//! its row, as in the Positions Test.

use super::tests::{three_stops, Case};
use super::*;

/// One frame's shapes from `poise_body` drawing `case`, the pointer at
/// `at`, after enough frames for a hover to be kept and drawn; with the
/// stop the pane keeps hovered.
fn hovered(case: &Case<'_>, at: Option<egui::Pos2>) -> (Vec<egui::Shape>, Option<Stop>) {
    along(case, &[at; 3])
}

/// `poise_body` drawing `case` one frame for each place of the pointer in
/// `path` (none: the pointer gone), in one window, an event sent only
/// where it moves: the last frame's
/// shapes, and the stop then kept hovered.
fn along(case: &Case<'_>, path: &[Option<egui::Pos2>]) -> (Vec<egui::Shape>, Option<Stop>) {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let mut out = None;
    let mut was = None;
    for (i, &at) in path.iter().enumerate() {
        // An event only where the pointer moves, as a window sends them.
        let moved = i == 0 || at != was;
        was = at;
        let event = at.map_or(egui::Event::PointerGone, egui::Event::PointerMoved);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, case.size)),
            events: moved.then_some(event).into_iter().collect(),
            ..Default::default()
        };
        let frame = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                poise_body(
                    ui,
                    (case.test, None, None),
                    (case.kept, &[], case.kept.is_some()),
                    None,
                    (case.view, case.info, None),
                    ((20.0, 60.0), case.compared, false),
                );
            });
        });
        out = Some(frame);
    }
    let out = out.expect("a frame");
    let at = path.last().copied().flatten();
    // A picture for review, where asked for: the pane as hovered.
    if let (Ok(d), Some(at)) = (std::env::var("SHOT_DIR"), at) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, case.size);
        let back = ctx.style().visuals.window_fill;
        let svg = crate::export::svg(&out.shapes, screen, back);
        let views = case.view.map(|v| u8::from(v).to_string()).concat();
        let name = format!(
            "{d}/poise-hover-{views}-{}-{:.0}-{:.0}.svg",
            case.size.x, at.x, at.y
        );
        std::fs::write(name, svg).expect("the picture written");
    }
    let shapes = out.shapes.into_iter().map(|c| c.shape).collect();
    let hover = ctx.data(|d| d.get_temp::<Option<Stop>>(guided::poise_hover_ids().0));
    (shapes, hover.flatten())
}

/// The centres of the points drawn: circles a point's size, but for
/// the keys', each just left of its words on their line.
fn dots(shapes: &[egui::Shape]) -> Vec<egui::Pos2> {
    let words: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) => Some(t.galley.rect.translate(t.pos.to_vec2())),
            _ => None,
        })
        .collect();
    let keyed = |c: egui::Pos2| {
        words
            .iter()
            .any(|w| w.y_range().contains(c.y) && (0.0..20.0).contains(&(w.left() - c.x)))
    };
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Circle(c) if c.radius == DOT_R => Some(c.center),
            _ => None,
        })
        .filter(|&c| !keyed(c))
        .collect()
}

/// The centres of the hover's rings drawn.
fn rings(shapes: &[egui::Shape]) -> Vec<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Circle(c) if c.radius == RING_R => Some(c.center),
            _ => None,
        })
        .collect()
}

/// The outlines drawn round a row: unfilled rectangles with a stroke.
fn outlines(shapes: &[egui::Shape]) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r)
                if r.fill == egui::Color32::TRANSPARENT && r.stroke.width > 0.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

/// The place of the stop's name in the table's first column.
fn row_name(shapes: &[egui::Shape], stop: Stop) -> egui::Rect {
    let names = crate::app::position::Names::default();
    let name = guided::Kind::Poise.shown_row(&guided::Kind::Poise.row_label(stop), names);
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap_or_else(|| panic!("{name:?} in the table"))
}

/// Hovering a stop's row rings its point on the plot and on the dial,
/// and that stop's alone; with the pointer off the table and the picture
/// nothing is ringed (#2175).
#[test]
fn hovering_a_row_rings_its_point_on_the_plot_and_the_dial() {
    let stops = three_stops();
    let case = Case {
        size: Vec2::new(1000.0, 900.0),
        ..Case::new([true, true, false], Some(&stops))
    };
    let (still, none) = hovered(&case, None);
    assert_eq!(none, None);
    assert!(rings(&still).is_empty(), "{:?}", rings(&still));
    let points = dots(&still);
    assert_eq!(points.len(), 2 * stops.len(), "{points:?}");
    for r in &stops {
        let row = row_name(&still, r.position);
        let (shapes, hover) = hovered(&case, Some(row.center()));
        assert_eq!(hover, Some(r.position), "{:?}", r.position);
        let ringed = rings(&shapes);
        // One ring on the plot and one on the dial, each round a point.
        assert_eq!(ringed.len(), 2, "{:?}: {ringed:?}", r.position);
        for c in &ringed {
            assert!(points.contains(c), "{:?}: {c:?} not a point", r.position);
        }
        // The other stops' rows ring other points.
        let other = stops
            .iter()
            .find(|o| o.position != r.position)
            .expect("two");
        let (theirs, _) = hovered(&case, Some(row_name(&still, other.position).center()));
        assert!(
            rings(&theirs).iter().all(|c| !ringed.contains(c)),
            "{:?} and {:?} ring the same point",
            r.position,
            other.position
        );
    }
}

/// Hovering a point on the plot, or on the dial, outlines its stop's row
/// in the table, and keeps the stop hovered so the point is ringed too
/// (#2175).
#[test]
fn hovering_a_point_on_the_plot_or_the_dial_outlines_its_row() {
    let stops = three_stops();
    for view in [[true, false, false], [false, true, false]] {
        let case = Case {
            size: Vec2::new(1000.0, 900.0),
            ..Case::new(view, Some(&stops))
        };
        let (still, _) = hovered(&case, None);
        let points = dots(&still);
        assert_eq!(points.len(), stops.len(), "{view:?}: {points:?}");
        let mut seen = Vec::new();
        for p in points {
            let (shapes, hover) = hovered(&case, Some(p));
            let stop = hover.unwrap_or_else(|| panic!("{view:?}: nothing at {p:?}"));
            assert_eq!(rings(&shapes), [p], "{view:?}: {stop:?}");
            let row = row_name(&shapes, stop);
            let outlined = outlines(&shapes);
            let round: Vec<_> = outlined.iter().filter(|o| o.contains_rect(row)).collect();
            assert_eq!(
                round.len(),
                1,
                "{view:?}: {stop:?} row {row:?} in {outlined:?}"
            );
            seen.push(stop);
        }
        // Each point its own stop's.
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), stops.len(), "{view:?}: {seen:?}");
    }
}

/// With a test set against this one, hovering a stop's row in the two
/// tests' table rings both tests' points at that stop, and hovering
/// either point outlines that row (#2175).
#[test]
fn with_two_tests_a_row_rings_both_tests_points_at_its_stop() {
    let stops = three_stops();
    let mut faster = three_stops();
    for r in &mut faster {
        r.measurement.rate_s_per_day = Some(9.0);
    }
    let other = poise_compare::Other {
        readings: faster,
        wind_h: None,
        marked: None,
    };
    let compared = poise_compare::compared(&stops, (None, None), Some(other)).expect("compared");
    let case = Case {
        compared: Some(&compared),
        ..Case::new([true, false, false], Some(&stops))
    };
    let (still, _) = hovered(&case, None);
    let points = dots(&still);
    assert_eq!(points.len(), 2 * stops.len(), "{points:?}");
    for r in &stops {
        let row = row_name(&still, r.position);
        let (shapes, hover) = hovered(&case, Some(row.center()));
        assert_eq!(hover, Some(r.position), "{:?}", r.position);
        let ringed = rings(&shapes);
        assert_eq!(ringed.len(), 2, "{:?}: {ringed:?}", r.position);
        assert!(ringed.iter().all(|c| points.contains(c)), "{ringed:?}");
        // One above the other: the same stop's two rates.
        assert_eq!(ringed[0].x, ringed[1].x, "{ringed:?}");
        for &p in &ringed {
            let (shapes, back) = hovered(&case, Some(p));
            assert_eq!(back, Some(r.position), "{p:?}");
            let row = row_name(&shapes, r.position);
            let round = outlines(&shapes)
                .into_iter()
                .filter(|o| o.contains_rect(row))
                .count();
            assert_eq!(round, 1, "{:?} at {p:?}", r.position);
        }
    }
}

/// The pointer moved off a row to the pane's empty corner, off the table
/// and the picture: no row stays outlined, no point ringed, nothing kept
/// hovered (Vernon 198 on #2959).
#[test]
fn leaving_a_row_clears_the_hover() {
    let stops = three_stops();
    let case = Case {
        size: Vec2::new(1000.0, 900.0),
        ..Case::new([true, true, false], Some(&stops))
    };
    let (still, ..) = hovered(&case, None);
    let row = row_name(&still, stops[0].position).center();
    let corner = egui::pos2(5.0, case.size.y - 5.0);
    let path = [
        Some(row),
        Some(row),
        Some(row),
        Some(corner),
        Some(corner),
        Some(corner),
    ];
    let (shapes, hover) = along(&case, &path);
    assert_eq!(hover, None);
    assert!(rings(&shapes).is_empty(), "{:?}", rings(&shapes));
    assert!(outlines(&shapes).is_empty(), "{:?}", outlines(&shapes));
}

/// The pointer in the pane but off the pictures hovers nothing: under the
/// table with the Plot alone, and in a corner of the Dial's square,
/// outside its outer ring, with the Dial alone (Vernon 198 on #2959).
#[test]
fn the_pointer_off_the_pictures_hovers_no_stop() {
    let stops = three_stops();
    let plot = Case {
        size: Vec2::new(1000.0, 900.0),
        ..Case::new([true, false, false], Some(&stops))
    };
    let under = egui::pos2(100.0, plot.size.y - 50.0);
    let (shapes, hover) = hovered(&plot, Some(under));
    assert_eq!(hover, None);
    assert!(rings(&shapes).is_empty() && outlines(&shapes).is_empty());
    let dial = Case {
        view: [false, true, false],
        ..plot
    };
    let (still, _) = hovered(&dial, None);
    // The key sits in the dial's square's top right, past the rings.
    let key = text_rect(&still, "Further out");
    let corner = key.left_bottom() + Vec2::new(0.0, 12.0);
    let (shapes, hover) = hovered(&dial, Some(corner));
    assert_eq!(hover, None, "{corner:?}");
    assert!(rings(&shapes).is_empty());
}

/// 12H is drawn at both ends of the plot: the pointer on its right-hand
/// point hovers 12H and rings both its points (Vernon 198 on #2959).
#[test]
fn twelve_hours_right_hand_point_hovers_twelve_hours() {
    let mut stops = three_stops();
    let twelve = Stop::UPRIGHT[6];
    assert_eq!(twelve.top_deg(), Some(0.0));
    stops[0].position = twelve;
    let case = Case {
        size: Vec2::new(1000.0, 900.0),
        ..Case::new([true, false, false], Some(&stops))
    };
    let (still, _) = hovered(&case, None);
    let points = dots(&still);
    assert_eq!(points.len(), stops.len() + 1, "{points:?}");
    let right = points
        .iter()
        .copied()
        .max_by(|a, b| a.x.total_cmp(&b.x))
        .expect("a point");
    let (shapes, hover) = hovered(&case, Some(right));
    assert_eq!(hover, Some(twelve));
    let ringed = rings(&shapes);
    assert_eq!(ringed.len(), 2, "{ringed:?}");
    assert!(ringed.contains(&right), "{ringed:?}");
}

/// The place of the first text drawn that starts `starts`.
fn text_rect(shapes: &[egui::Shape], starts: &str) -> egui::Rect {
    shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text().starts_with(starts) => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{starts:?} drawn"))
}
