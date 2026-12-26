use super::*;
use timegrapher_core::steadiness::PositionIsochronism;

/// Ten positions, each a colour and marker no other has.
#[test]
fn no_two_of_ten_positions_look_alike() {
    for dark in [false, true] {
        let set = theme::palette(dark).position_series;
        let looks: Vec<_> = (0..MARKERS.len())
            .map(|i| (set[i % set.len()], MARKERS[i]))
            .collect();
        for (i, a) in looks.iter().enumerate() {
            for b in &looks[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}

/// The key wraps between entries, each whole on a line.
#[test]
fn the_key_wraps_between_entries() {
    assert_eq!(lines_for(&[], 10.0, 100.0), 1);
    assert_eq!(lines_for(&[40.0, 40.0], 10.0, 90.0), 1);
    assert_eq!(lines_for(&[40.0, 40.0], 10.0, 89.0), 2);
    assert_eq!(lines_for(&[40.0, 40.0, 40.0], 10.0, 90.0), 2);
    // One wider than the room still takes one line.
    assert_eq!(lines_for(&[200.0], 10.0, 90.0), 1);
}

/// A span over every one given; none with none.
#[test]
fn the_shared_span_covers_every_position() {
    assert_eq!(
        union([(200.0, 250.0), (180.0, 230.0)].into_iter()),
        Some((180.0, 250.0))
    );
    assert_eq!(union(std::iter::empty()), None);
}

/// One position's reading with a walk through `points` (hours,
/// amplitude, rate, thin), a visit each.
fn read_with(points: &[(f64, f64, f64, bool)]) -> PositionIsochronism {
    use timegrapher_core::walk::{IsochronismWalk, WalkPoint};
    PositionIsochronism {
        position: "DU".into(),
        visits: points.len(),
        curve: Err(timegrapher_core::steadiness::IsoShort::Short {
            readings: 0,
            full_steps: 0,
        }),
        walk: Some(IsochronismWalk {
            bin_s: 3600.0,
            points: points
                .iter()
                .map(|&(h, a, r, thin)| WalkPoint {
                    t_s: h * 3600.0,
                    rate_s_per_day: r,
                    amplitude_deg: a,
                    readings: 12,
                    amp_windows: 60,
                    rate_slots: 12,
                    amp_slots: 60,
                    thin,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
    }
}

fn row(read: &PositionIsochronism) -> PositionRow<'_> {
    PositionRow {
        name: "Dial Up".into(),
        read,
        walk: read
            .walk
            .as_ref()
            .and_then(timegrapher_core::steady_views::walk_view),
    }
}

/// The Walk's key says what a faded dot is when any position has one,
/// and nothing of it when none has; and counts the dots off the plot
/// against its axes, nothing when all are on it (Hugh 181).
#[test]
fn the_walk_key_names_thin_and_off_scale_dots() {
    let full = read_with(&[
        (0.0, 260.0, 2.0, false),
        (1.0, 250.0, 1.0, false),
        (2.0, 240.0, 0.0, false),
    ]);
    let thin = read_with(&[
        (0.0, 260.0, 2.0, false),
        (1.0, 250.0, 1.0, true),
        (2.0, 240.0, 0.0, false),
    ]);
    let wide = Some(((200.0, 300.0), (-10.0, 10.0)));
    let narrow = Some(((245.0, 300.0), (-10.0, 10.0)));
    assert_eq!(walk_notes(&[row(&full)], wide), Notes::default());
    assert_eq!(
        walk_notes(&[row(&full), row(&thin)], wide).thin,
        Some(walk_thin_key())
    );
    // One dot of each walk, at 240°, is left of 245°.
    let off = walk_notes(&[row(&full), row(&thin)], narrow).off;
    assert!(
        off.as_deref().is_some_and(|t| t.ends_with(": 2")),
        "{off:?}"
    );
    assert_eq!(walk_notes(&[row(&full), row(&thin)], wide).off, None);
    // In the key row after the positions, the thin key with its markers.
    let notes = walk_notes(&[row(&thin)], narrow);
    let keyed = entries(&[row(&thin)], true, notes);
    assert_eq!(keyed[0], Entry::Position(0, "Dial Up".into()));
    assert_eq!(keyed[1], Entry::Thin(walk_thin_key()));
    assert!(
        matches!(&keyed[2], Entry::Words(t) if t.ends_with(": 1")),
        "{keyed:?}"
    );
    // The Curve's key has no notes.
    assert_eq!(entries(&[row(&thin)], false, Notes::default()).len(), 1);
}

/// One position's reading with a curve of `bins` (amplitude, median
/// rate).
fn read_curve(code: &str, bins: &[(f64, f64)]) -> PositionIsochronism {
    use timegrapher_core::steadiness::{AmplitudeBin, IsochronismCurve};
    PositionIsochronism {
        position: code.into(),
        visits: 2,
        curve: Ok(IsochronismCurve {
            step_s: 10.0,
            bin_deg: 2.0,
            bins: bins
                .iter()
                .map(|&(a, r)| AmplitudeBin {
                    amplitude_deg: a,
                    readings: 12,
                    rate_s_per_day: r,
                    rate_q25: r - 1.0,
                    rate_q75: r + 1.0,
                    from_h: 0.0,
                    to_h: 1.0,
                    from_wind_h: None,
                    to_wind_h: None,
                })
                .collect(),
            amplitude_from_deg: 0.0,
            amplitude_to_deg: 0.0,
            s_per_day_per_deg: None,
            s_per_day_per_deg_se: None,
            rate_change_s_per_day: None,
            reliability: None,
            headline: String::new(),
        }),
        walk: None,
    }
}

/// The positions' marks in one step are set apart by 5 pt, centred on
/// the step, shrunk so they span no more than 60% of a narrow step.
#[test]
fn marks_in_one_step_are_set_apart_within_it() {
    assert_eq!(set_apart(1, 40.0), [0.0]);
    assert_eq!(set_apart(2, 40.0), [-2.5, 2.5]);
    assert_eq!(set_apart(3, 40.0), [-5.0, 0.0, 5.0]);
    // Six in a 10 pt step: 0.6 × 10 / 5 = 1.2 pt apart, 6 pt in all.
    let six = set_apart(6, 10.0);
    assert!((six[5] - six[0] - 6.0).abs() < 1e-4, "{six:?}");
    assert!((six[0] + six[5]).abs() < 1e-4);
}

/// Two positions with a bin in the same step, on an 800 pt plot: drawn
/// at two different x, both inside that step, and the hover at each mark
/// names its own position (Hugh 181 on #3163).
#[test]
fn two_positions_in_one_step_draw_apart_and_hover_their_own() {
    let t = PlotTransform::new(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0)),
        egui_plot::PlotBounds::from_min_max([230.0, -10.0], [262.0, 10.0]),
        egui::Vec2b::new(false, false),
    );
    let a = read_curve("CL", &[(246.0, 1.0)]);
    let b = read_curve("DU", &[(246.0, 1.0)]);
    let rows = [
        PositionRow {
            name: "Crown Left".into(),
            read: &a,
            walk: None,
        },
        PositionRow {
            name: "Dial Up".into(),
            read: &b,
            walk: None,
        },
    ];
    let shift = shifts(2, 2.0, &t);
    let x = |dx: f64| t.position_from_point(&PlotPoint::new(246.0 + dx, 1.0));
    let (xa, xb) = (x(shift[0]), x(shift[1]));
    assert!(xb.x - xa.x > 4.0, "{xa:?} {xb:?}");
    let (lo, hi) = (x(-1.0).x, x(1.0).x);
    for p in [xa, xb] {
        assert!(p.x > lo && p.x < hi, "{p:?} outside {lo}..{hi}");
    }
    let named = |at: Pos2| nearest_bin(&rows, &shift, &t, at).map(|(r, _)| r.name.clone());
    assert_eq!(named(xa).as_deref(), Some("Crown Left"));
    assert_eq!(named(xb).as_deref(), Some("Dial Up"));
}

/// The amplitude axis takes in every position's walk as well as its
/// curve, so a visit wider than the curves stays on the plot.
#[test]
fn the_shared_amplitude_takes_in_walks() {
    let mut a = read_curve("CL", &[(250.0, 1.0), (252.0, 1.0), (254.0, 1.0)]);
    a.walk = read_with(&[
        (0.0, 280.0, 1.0, false),
        (1.0, 265.0, 1.0, false),
        (2.0, 230.0, 1.0, false),
    ])
    .walk;
    let curve_only = shared_amp(&[PositionRow {
        name: "Crown Left".into(),
        read: &a,
        walk: None,
    }])
    .unwrap();
    let both = shared_amp(&[row(&a)]).unwrap();
    assert!(
        both.0 < curve_only.0 && both.1 > curve_only.1,
        "{both:?} vs {curve_only:?}"
    );
    assert!(both.0 <= 230.0 && both.1 >= 280.0, "{both:?}");
}

/// An 800 by 400 pt plot from 230° to 262° and -10 to +10 s/d.
fn plot_800() -> PlotTransform {
    PlotTransform::new(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0)),
        egui_plot::PlotBounds::from_min_max([230.0, -10.0], [262.0, 10.0]),
        egui::Vec2b::new(false, false),
    )
}

/// A walk's thin dot, and the steps to it, are drawn faded; its other
/// dots in the position's full colour (Vernon 297 on #3163).
#[test]
fn a_thin_dot_is_drawn_faded_and_the_others_full() {
    let read = read_with(&[
        (0.0, 258.0, 2.0, false),
        (1.0, 250.0, 1.0, true),
        (2.0, 240.0, 0.0, false),
    ]);
    let view = timegrapher_core::steady_views::walk_view(read.walk.as_ref().unwrap()).unwrap();
    let t = plot_800();
    let colour = Color32::from_rgb(200, 40, 40);
    let ctx = egui::Context::default();
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            paint_walk(ui, &t, &view, (colour, MarkerShape::Circle));
        });
    });
    let (mut full, mut faded) = (0, 0);
    for s in &out.shapes {
        match &s.shape {
            egui::Shape::Circle(c) if c.fill == colour => full += 1,
            egui::Shape::Circle(c) if c.fill == colour.gamma_multiply(THIN_ALPHA) => faded += 1,
            _ => {}
        }
    }
    assert_eq!((full, faded), (2, 1));
}

/// A dot off the plot gives no hover, even with the pointer at the
/// frame's edge beside it; one on the plot does (Vernon 297 on #3163).
#[test]
fn a_dot_off_the_plot_gives_no_hover() {
    let read = read_with(&[
        (0.0, 229.9, 0.0, false),
        (1.0, 240.0, 0.0, false),
        (2.0, 250.0, 0.0, false),
    ]);
    let rows = [row(&read)];
    let t = plot_800();
    let at = |a: f64| t.position_from_point(&PlotPoint::new(a, 0.0));
    let edge = egui::pos2(t.frame().left(), at(229.9).y);
    assert!(at(229.9).distance(edge) <= HOVER_PX, "not beside the edge");
    assert!(nearest_dot(&rows, &t, edge).is_none());
    let on = nearest_dot(&rows, &t, at(240.0)).map(|(_, d)| d.amplitude_deg);
    assert_eq!(on, Some(240.0));
}

/// The key's last line is whole inside the pane, on one line and at
/// every width it wraps at (#4287).
#[test]
fn the_wrapped_key_is_inside_the_pane() {
    let read = PositionIsochronism {
        curve: Ok(crate::isochronism::tests::run_down()),
        ..read_with(&[
            (0.0, 260.0, 2.0, false),
            (1.0, 250.0, 1.0, false),
            (2.0, 240.0, 0.0, false),
        ])
    };
    for view in [View::Curve, View::Walk] {
        for (n, w) in (0..10).flat_map(|k| [1, 6, 10].map(|n| (n, 400.0 + 10.0 * k as f32))) {
            let rows: Vec<_> = (0..n).map(|_| row(&read)).collect();
            let (foot, pane) =
                crate::isochronism::tests::last_line((w, 350.0), |u| super::ui(u, &rows, view));
            assert!(foot <= pane, "{view:?} {n} at {w}: {foot} past {pane}");
        }
    }
}

/// Each entry of the key is whole on one line at every width, its marker
/// level with its words, and the lines are as many as the room set aside for them (#4340).
#[test]
fn a_position_and_its_name_stay_on_one_line_of_the_key() {
    let read = read_with(&[
        (0.0, 260.0, 2.0, false),
        (1.0, 250.0, 1.0, true),
        (2.0, 240.0, 0.0, false),
    ]);
    let rows: Vec<_> = (0..6).map(|_| row(&read)).collect();
    let keyed = entries(&rows, true, walk_notes(&rows, None));
    for w in 200..900 {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w as f32, 300.0),
            )),
            ..Default::default()
        };
        let mut room = 0.0;
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                room = key_lines(ui, &keyed);
                key(ui, &keyed);
            });
        });
        let mut tops = Vec::new();
        let mut mark = 0.0;
        for c in &out.shapes {
            let y = c.shape.visual_bounding_rect().center().y;
            if let egui::Shape::Text(t) = &c.shape {
                assert!((y - mark).abs() < 3.0, "{w}: {:?}", t.galley.text());
                assert_eq!(t.galley.rows.len(), 1, "{w}: {:?}", t.galley.text());
                tops.push(t.pos.y.round() as i32);
            } else {
                mark = y;
            }
        }
        assert_eq!(tops.len(), keyed.len(), "{w}");
        tops.dedup();
        assert_eq!(tops.len() as f32, room, "{w}: {tops:?}");
    }
}
