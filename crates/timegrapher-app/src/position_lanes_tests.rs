//! The Positions Test pane with its charts (#1729): beside the table, the
//! averages named, a 24 hour half's full-wind figures keyed, and the
//! hovered position marked in the table and every chart.

use crate::guided::{pane, FullWind, KeptRow, List, RESULTS_FORMAT};
use crate::theme;
use eframe::egui;

/// A full-wind test of the six and its 24 hour half set against it.
fn halves() -> FullWind {
    let row = |position: &str, rate: f64, amp: f64, be: f64| KeptRow {
        position: position.into(),
        rate_s_per_day: Some(rate),
        amplitude_deg: Some(amp),
        beat_error_ms: Some(be),
        beat_error_source: Some(timegrapher_core::session::BeatErrorSource::Unlock),
        ses: timegrapher_core::session::FigureSes::NONE,
        stand_notes: Vec::new(),
        masked: Vec::new(),
        correction: None,
        clock_corrected: Some(true),
    };
    let full = FullWind {
        format: RESULTS_FORMAT.into(),
        began_utc: "2026-11-12T08:00:00.000Z".into(),
        began_unix: 1_794_470_400.0,
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        settle_s: None,
        measure_s: None,
        positions: vec![
            row("DU", 12.2, 300.0, 0.03),
            row("DD", 10.0, 304.0, 0.04),
            row("CD", 11.6, 306.0, 0.04),
            row("CL", 10.6, 304.0, 0.03),
            row("CU", 8.6, 302.0, 0.04),
            row("CR", 11.1, 303.0, 0.05),
        ],
        wind_h: None,
        against: None,
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        stops: Vec::new(),
    };
    FullWind {
        began_unix: full.began_unix + 24.1 * 3600.0,
        positions: vec![
            row("DU", 11.8, 333.0, 0.03),
            row("DD", 10.8, 326.0, 0.04),
            row("CD", 11.9, 334.0, 0.04),
            row("CL", 11.0, 326.0, 0.03),
            row("CU", 10.2, 328.0, 0.04),
            row("CR", 10.4, 327.0, 0.05),
        ],
        wind_h: Some(24.1),
        against: Some(Box::new(full.clone())),
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        ..full
    }
}

/// The pane's texts and their places, at `size`, with the pointer at
/// `pointer`, after a few frames; and the shapes, for a picture.
fn drawn(
    saved: &FullWind,
    size: egui::Vec2,
    pointer: Option<egui::Pos2>,
    dark: bool,
) -> (Vec<(String, egui::Rect)>, egui::FullOutput, egui::Color32) {
    drawn_along(saved, size, &[pointer; 4], dark)
}

/// [`drawn`] one frame for each place of the pointer in `path`, in one
/// window.
fn drawn_along(
    saved: &FullWind,
    size: egui::Vec2,
    path: &[Option<egui::Pos2>],
    dark: bool,
) -> (Vec<(String, egui::Rect)>, egui::FullOutput, egui::Color32) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut out = None;
    for &pointer in path {
        let mut input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        if let Some(p) = pointer {
            input.events.push(egui::Event::PointerMoved(p));
        }
        out = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                pane(
                    ui,
                    None,
                    None,
                    None,
                    Some((saved, &[None, None])),
                    None,
                    None,
                    20.0,
                    true,
                    None,
                    (
                        "Current Position",
                        false,
                        [true; 3],
                        false,
                        (List::Six, "Dial Up"),
                        None,
                    ),
                );
            });
        }));
    }
    let out = out.unwrap();
    let texts = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect();
    (texts, out, ctx.style().visuals.panel_fill)
}

fn find<'a>(texts: &'a [(String, egui::Rect)], want: &str) -> Vec<&'a egui::Rect> {
    texts
        .iter()
        .filter(|(t, _)| t == want)
        .map(|(_, r)| r)
        .collect()
}

/// At a wide window the three charts sit right of the table, each with
/// its lanes named in two groups, its averages named over it and its
/// unit at its axis's end; the 24 hour half's charts carry the key.
#[test]
fn the_charts_sit_beside_the_table_with_their_lanes_and_averages() {
    let saved = halves();
    for (dark, w) in [(true, 2000.0), (false, 1600.0), (true, 1280.0)] {
        let size = egui::vec2(w, 820.0);
        let (texts, out, back) = drawn(&saved, size, None, dark);
        let table = find(&texts, "Crown Up (CU, 3H)");
        let table_right = table.first().expect("the table").right();
        for title in ["Rate", "Amplitude", "Beat Error"] {
            let t = find(&texts, title);
            assert!(
                t.iter().any(|r| r.left() > table_right),
                "{w}: {title} chart right of the table: {t:?}"
            );
        }
        // Each chart names its groups and its six lanes.
        for name in ["Horizontal", "Vertical", "DU", "DD", "CD", "CL", "CU", "CR"] {
            let n = find(&texts, name)
                .iter()
                .filter(|r| r.left() > table_right)
                .count();
            if std::env::var("SHOT_DIR").is_err() {
                assert!(n >= 3, "{w}: {name} in every chart, {n}");
            }
        }
        // The three averages over each chart, and the unit at its end.
        assert!(find(&texts, "Average").len() >= 3, "{w}");
        for unit in ["s/d", "°", "ms"] {
            assert!(
                find(&texts, unit).iter().any(|r| r.left() > table_right),
                "{w}: {unit}"
            );
        }
        // A 24 hour half: the key, once.
        assert_eq!(find(&texts, "This test").len(), 1, "{w}");
        assert_eq!(find(&texts, "Full wind test").len(), 1, "{w}");
        if let Ok(d) = std::env::var("SHOT_DIR") {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let svg = crate::export::svg(&out.shapes, screen, back);
            let theme = if dark { "dark" } else { "light" };
            std::fs::write(format!("{d}/positions-{theme}-{w}.svg"), svg).unwrap();
        }
    }
}

/// A test's charts list their lanes in the order of the table beside
/// them, the test's own, which the card's isn't: a saved six and a
/// saved ten (#3694).
#[test]
fn a_tests_charts_list_its_positions_in_its_tables_order() {
    let six = halves();
    let mut ten = FullWind {
        wind_h: None,
        against: None,
        ..six.clone()
    };
    for (i, code) in [(3, "7H30"), (5, "4H30"), (7, "1H30"), (9, "10H30")] {
        let mut row = ten.positions[2].clone();
        row.position = code.into();
        ten.positions.insert(i, row);
    }
    let size = egui::vec2(2000.0, 1200.0);
    for saved in [six, ten] {
        let ran: Vec<&str> = saved
            .positions
            .iter()
            .map(|k| k.position.as_str())
            .collect();
        let (texts, ..) = drawn(&saved, size, None, true);
        let top = |code: &str| {
            let lane = find(&texts, code).into_iter().map(|r| r.top());
            lane.reduce(f32::min).unwrap_or_else(|| panic!("no {code}"))
        };
        let mut lanes = ran.clone();
        lanes.sort_by(|a, b| top(a).total_cmp(&top(b)));
        assert_eq!(lanes, ran);
    }
}

/// Hovering a position's row in the table names it in the first chart's
/// title row with its figures, and rings its dot in each chart.
#[test]
fn a_hovered_row_names_its_position_in_the_charts() {
    let saved = halves();
    let size = egui::vec2(2000.0, 820.0);
    let (texts, ..) = drawn(&saved, size, None, true);
    let row = **find(&texts, "Crown Up (CU, 3H)").first().expect("row");
    let (texts, out, back) = drawn(&saved, size, Some(row.center()), true);
    let want = "Crown Up (CU, 3H) +10.2 s/d (Full wind test +8.6 s/d)";
    assert!(
        texts.iter().any(|(t, _)| t == want),
        "{want} in {:?}",
        texts.iter().map(|t| &t.0).collect::<Vec<_>>()
    );
    let amp = "328° (Full wind test 302°)";
    assert_eq!(
        find(&texts, amp).len(),
        1,
        "its amplitude with the full-wind test"
    );
    if let Ok(d) = std::env::var("SHOT_DIR") {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        std::fs::write(
            format!("{d}/positions-hover-dark-2000.svg"),
            crate::export::svg(&out.shapes, screen, back),
        )
        .unwrap();
    }
}

/// The outlines drawn round a row: unfilled rectangles with a stroke.
fn outlines(out: &egui::FullOutput) -> Vec<egui::Rect> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == egui::Color32::TRANSPARENT && r.stroke.width > 0.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

/// The pointer on a chart's lane outlines that position's row in the
/// table (#1729); moved off the table and the charts to the pane's empty
/// corner, no row stays outlined and no chart names one (Vernon 198 on
/// #2959).
#[test]
fn a_hovered_lane_outlines_its_row_and_leaving_clears_it() {
    let saved = halves();
    // Tall enough that the corner is under every table, the Full Wind
    // one too.
    let size = egui::vec2(2000.0, 1200.0);
    let (texts, still, _) = drawn(&saved, size, None, true);
    assert!(outlines(&still).is_empty(), "{:?}", outlines(&still));
    let row = **find(&texts, "Crown Up (CU, 3H)").first().expect("row");
    // CU's lane, by its name beside the first chart's plot.
    let lane = **find(&texts, "CU").first().expect("CU's lane");
    assert!(
        lane.left() > row.right(),
        "{lane:?} is a chart's, not the table's"
    );
    let (_, out, _) = drawn(&saved, size, Some(lane.center()), true);
    let round: Vec<_> = outlines(&out)
        .into_iter()
        .filter(|o| o.contains_rect(row))
        .collect();
    assert_eq!(round.len(), 1, "CU's row outlined: {:?}", outlines(&out));
    let corner = egui::pos2(5.0, size.y - 5.0);
    let path = [
        Some(row.center()),
        Some(row.center()),
        Some(corner),
        Some(corner),
    ];
    let (texts, out, _) = drawn_along(&saved, size, &path, true);
    assert!(outlines(&out).is_empty(), "{:?}", outlines(&out));
    assert!(
        !texts
            .iter()
            .any(|(t, _)| t.starts_with("Crown Up (CU, 3H) +")),
        "no chart names CU"
    );
}

/// Too narrow for both, the charts go over the table.
#[test]
fn a_narrow_pane_puts_the_charts_over_the_table() {
    let saved = halves();
    let (texts, ..) = drawn(&saved, egui::vec2(800.0, 1400.0), None, true);
    let rate = **find(&texts, "Rate").first().expect("rate chart");
    let row = **find(&texts, "Crown Up (CU, 3H)").first().expect("row");
    assert!(rate.bottom() < row.top(), "{rate:?} over {row:?}");
}

/// Too narrow for the table too, the bar along the pane's foot is under
/// the rows, never over one (#3908).
#[test]
fn the_bar_at_the_foot_is_never_over_a_row() {
    let size = egui::vec2(400.0, 700.0);
    let over = Some(egui::pos2(200.0, 600.0));
    let (_, out, _) = drawn(&halves(), size, over, true);
    let rows = (out.shapes.iter())
        .find(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "Average"))
        .expect("a table")
        .clip_rect;
    let bar = out.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Rect(r) => r.rect.top() >= rows.bottom() && r.rect.width() > 40.0,
        _ => false,
    });
    assert!(bar, "no bar under the rows, which end at {}", rows.bottom());
}

/// The averages' names on every chart, at the narrowest pane that still
/// puts the charts beside the table (320 pt of chart, about) and at 1280:
/// no two overlap, where three averages within a name's width of each
/// other once hid one under another (Hugh on #1785).
#[test]
fn the_averages_names_never_overlap() {
    let saved = halves();
    let beside = |w: f32| {
        let (texts, ..) = drawn(&saved, egui::vec2(w, 820.0), None, true);
        let rate = **find(&texts, "Rate").first().expect("rate chart");
        let row = **find(&texts, "Crown Up (CU, 3H)").first().expect("row");
        (rate.left() > row.right(), texts)
    };
    // The narrowest width beside, to within 4 px.
    let (mut lo, mut hi) = (800.0_f32, 1280.0_f32);
    assert!(beside(hi).0 && !beside(lo).0);
    while hi - lo > 4.0 {
        let mid = (lo + hi) / 2.0;
        if beside(mid).0 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    for w in [hi, 1280.0] {
        let (_, texts) = beside(w);
        let names: Vec<&egui::Rect> = ["Average", "Horizontal", "Vertical"]
            .iter()
            .flat_map(|n| find(&texts, n))
            .collect();
        assert!(names.len() >= 9, "{w}: {names:?}");
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                assert!(!a.intersects(**b), "{w}: {a:?} overlaps {b:?}");
            }
        }
    }
}

/// The position worked on has its lane's code lit on every chart, and no
/// other lane's (Hugh 129 on #2967, Vernon 208 on #2984).
#[test]
fn the_lane_worked_on_is_lit_in_every_chart() {
    use timegrapher_core::session::Position;
    let saved = halves();
    let lit = |now: Option<Position>| {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(2000.0, 1000.0));
        let mut out = None;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| {
                crate::position_lanes::set_now(ctx, now);
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane(
                        ui,
                        None,
                        None,
                        None,
                        Some((&saved, &[None, None])),
                        None,
                        None,
                        20.0,
                        true,
                        None,
                        (
                            "Current Position",
                            false,
                            [true; 3],
                            false,
                            (List::Six, "Dial Up"),
                            None,
                        ),
                    );
                });
            }));
        }
        out.unwrap()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.fallback_color == theme::ON_TEAL => {
                    Some(t.galley.text().to_string())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let cu = lit(Some(Position::H3));
    assert!(cu.len() >= 3, "a lit code on each chart: {cu:?}");
    assert!(cu.iter().all(|c| c == "CU"), "{cu:?}");
    assert!(lit(None).is_empty());
}

/// Where no rate compares, the Rate chart has no full-wind figures and the
/// first chart that has them, Amplitude, holds the key that says which dot
/// is which (#4890).
#[test]
fn the_key_is_on_the_first_chart_with_full_wind_figures() {
    let size = egui::vec2(2000.0, 820.0);
    let key = |saved: &FullWind| {
        let (texts, ..) = drawn(saved, size, None, true);
        let [key] = find(&texts, "Full wind test")[..] else {
            panic!("one key");
        };
        // The charts are right of the table, which has an Amplitude too.
        let title = find(&texts, "Amplitude").into_iter();
        let title = title.max_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
        (key.center().y, title.center().y)
    };
    let mut saved = halves();
    let (y, amplitude) = key(&saved);
    assert!(y < amplitude - 50.0, "on the Rate chart: {y} {amplitude}");
    for k in &mut saved.positions {
        k.clock_corrected = Some(false);
    }
    let (y, amplitude) = key(&saved);
    assert!((y - amplitude).abs() < 2.0, "{y} {amplitude}");

    let (texts, ..) = drawn(&saved, size, None, true);
    let row = **find(&texts, "Crown Up (CU, 3H)").first().expect("row");
    let (texts, ..) = drawn(&saved, size, Some(row.center()), true);
    assert_eq!(find(&texts, "Crown Up (CU, 3H) +10.2 s/d").len(), 1);
    assert_eq!(find(&texts, "328° (Full wind test 302°)").len(), 1);
}
