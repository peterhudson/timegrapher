//! The results tables' columns hold their cells (Hugh 119 on #2085).

use super::*;

/// The worst usual cells, with their ±s: a two-digit rate, a two-digit
/// amplitude ± and a beat error to the hundredth.
const RATE_CELL: &str = "\u{2212}12.3 ± 1.2";
const AMP_CELL: &str = "281 ± 12";
const BE_CELL: &str = "0.30 ± 0.12";
const WORST: FigureSes = FigureSes {
    rate: Some(1.15),
    amplitude: Some(11.5),
    beat_error: Some(0.115),
};

/// Every text drawn by `draw` in a pane `w` wide, with its rect; drawn
/// twice, as the grids settle their widths on the second frame.
fn drawn_at(w: f32, draw: impl Fn(&mut egui::Ui)) -> Vec<(String, egui::Rect)> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut texts = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(ui));
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.rect.translate(s.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

/// No cell in a row overlaps the next, and each worst cell ends at its
/// heading's right edge (to a point).
fn assert_held(texts: &[(String, egui::Rect)], what: &str) {
    let find = |want: &str| {
        texts
            .iter()
            .find(|t| t.0 == want)
            .map(|t| t.1)
            .unwrap_or_else(|| panic!("{what}: {want} in {texts:?}"))
    };
    for (cell, head) in [
        (RATE_CELL, "Rate"),
        (AMP_CELL, "Amplitude"),
        (BE_CELL, "Beat Error"),
    ] {
        let (c, h) = (find(cell), find(head));
        assert!(
            (c.right() - h.right()).abs() <= 1.0,
            "{what}: {cell} ends at {} under {head} ending at {}",
            c.right(),
            h.right()
        );
    }
    let y = find(RATE_CELL).center().y;
    let mut row: Vec<_> = texts
        .iter()
        .filter(|t| (t.1.center().y - y).abs() < 1.0 && !t.0.is_empty())
        .collect();
    row.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    assert!(row.len() >= 4, "{what}: {row:?}");
    for pair in row.windows(2) {
        assert!(
            pair[0].1.right() <= pair[1].1.left(),
            "{what}: {:?} runs into {:?}",
            pair[0],
            pair[1]
        );
    }
}

/// A table of `kind` with two rows of the worst cells.
fn worst_table(kind: Kind) -> Table {
    let mut t = table(&[], kind);
    let labels = kind.order()[..2].iter().map(|p| kind.row_label(p.core()));
    t.rows = labels
        .map(|l| (l, Some(-12.3), Some(0.0), Some(281.0), Some(0.30)))
        .collect();
    t.pms = vec![WORST; 2];
    t.mean_rate = Some(-12.3);
    t.mean_amplitude = Some(281.0);
    t.mean_beat_error = Some(0.30);
    t.mean_over = [2, 2];
    if kind == Kind::Poise {
        t.durations = vec![60.0; 2];
    }
    t
}

/// The Positions and Dynamic Poise tables at full width, and the Dynamic
/// Poise table tight at 600 px, which a 900 to 1000 px window gives it.
#[test]
fn a_figure_with_its_pm_keeps_to_its_column() {
    let [rate, amp, be] = [
        with_pm(Some(-12.3), WORST.rate, RATE, true),
        with_pm(Some(281.0), WORST.amplitude, AMPLITUDE, false),
        with_pm(Some(0.30), WORST.beat_error, BEAT_ERROR, false),
    ];
    assert_eq!([rate, amp, be], [RATE_CELL, AMP_CELL, BE_CELL]);
    for (kind, w) in [
        (Kind::Positions, 1400.0),
        (Kind::Poise, 1400.0),
        (Kind::Poise, 600.0),
    ] {
        let t = worst_table(kind);
        let texts = drawn_at(w, |ui| table_grid(ui, ("t", kind), &t, None, None));
        assert_held(&texts, &format!("{kind:?} at {w}"));
    }
}

/// The This Take table's figure columns hold the same cells.
#[test]
fn a_free_takes_figure_with_its_pm_keeps_to_its_column() {
    let cell = FreeCell::Read(Some(-12.3), Some(281.0), Some(0.30));
    let rows = Kind::Positions.order()[..2]
        .iter()
        .map(|p| (p.core().common().to_string(), 60.0, cell.clone(), WORST))
        .collect();
    let t = FreeTable {
        estimate_note: None,
        rows,
        mean: [Some(-12.3), Some(281.0), Some(0.30)],
        largest: [Some(0.0); 3],
        read: 2,
        extra: Vec::new(),
        six: TakeReadings(Vec::new()),
        upright: TakeReadings(Vec::new()),
        short: Vec::new(),
        beat_error_max: None,
        dvh: [None; 2],
        beat_error_note: None,
    };
    for w in [1400.0, 600.0] {
        let texts = drawn_at(w, |ui| free_grid(ui, &t));
        assert_held(&texts, &format!("This Take at {w}"));
    }
}

/// The Dynamic Poise pane tries the table's measured widths, so a table
/// of wider cells is never squeezed under its own figures: each width is
/// the drawn table's, to a point.
#[test]
fn the_poise_tables_widths_are_its_drawn_ones() {
    let t = worst_table(Kind::Poise);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    for tight in [false, true] {
        let mut drawn = 0.0;
        let mut want = 0.0;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1400.0, 900.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    want = cols(ui, (&t, Kind::Poise), None, tight).width();
                    // The tight table where the pane gives it a point less
                    // than its full width.
                    let full = cols(ui, (&t, Kind::Poise), None, false).width();
                    let w = if tight { full - 1.0 } else { full };
                    ui.allocate_ui(Vec2::new(w, 900.0), |ui| {
                        ui.set_max_width(w);
                        let r = ui
                            .scope(|ui| table_grid(ui, ("t", Kind::Poise), &t, None, None))
                            .response
                            .rect;
                        drawn = r.width();
                    });
                });
            });
        }
        assert!(
            (drawn - want).abs() <= 1.0,
            "tight {tight}: drawn {drawn}, measured {want}"
        );
    }
}

/// An opened take's reading of one position at -12.3 s/d, 281° and
/// 0.30 ms from the unlock, with the worst usual ±s as its confidence.
fn worst_reading() -> session::Measurement {
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: 60.0,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: Vec::new(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let mut m = session::measure(&log, None, 0.0, 60.0);
    m.rate_s_per_day = Some(-12.3);
    m.amplitude_deg = Some(281.0);
    m.beat_error_unlock_ms = Some(0.30);
    m.beat_error_ms = Some(0.30);
    m.beat_error_source = Some(session::BeatErrorSource::Unlock);
    m.confidence = Some(timegrapher_core::confidence::Confidence::new(
        WORST.rate,
        WORST.amplitude,
        WORST.beat_error,
    ));
    m
}

/// An opened or free take's This Take table, made from core's table by
/// [`free_table`]: a read position's Rate, Amplitude and Beat Error
/// cells are core's figures with its reading's own ±s (Vernon 180 on
/// #2085), and they keep to their columns.
#[test]
fn an_opened_takes_row_writes_its_readings_pms() {
    let m = worst_reading();
    let se = FigureSes::of(&m);
    assert_eq!(se, WORST);
    let rows = session::Position::ALL
        .iter()
        .map(|&p| session::PositionRow {
            position: p,
            duration_s: if p == session::Position::CH {
                60.0
            } else {
                0.0
            },
            measurement: (p == session::Position::CH).then(|| m.clone()),
        })
        .collect();
    let core = session::PositionsTable {
        rows,
        indices: session::sourced_indices(Some(0.0), &[]),
    };
    let t = free_table(
        &core,
        TakeReadings(Vec::new()),
        (TakeReadings(Vec::new()), &[]),
    );
    let texts = drawn_at(1400.0, |ui| free_grid(ui, &t));
    for cell in [
        with_pm(m.rate_s_per_day, se.rate, RATE, true),
        with_pm(m.amplitude_deg, se.amplitude, AMPLITUDE, false),
        with_pm(m.beat_error(), se.beat_error, BEAT_ERROR, false),
    ] {
        assert!(texts.iter().any(|t| t.0 == cell), "{cell} in {texts:?}");
    }
    assert_held(&texts, "This Take from core's table");
}

/// A co-axial's amplitude is said to be an estimate once, and a lever's
/// never, by a guided test's table, a Complication Test's text, and This
/// Take where only a 45° stop was measured (#4226, Vernon 420).
#[test]
fn each_table_says_a_co_axials_amplitude_is_an_estimate() {
    use timegrapher_core::measure::COAXIAL_ESTIMATE_LONG as SAID;
    for (caveats, n) in [
        (vec![timegrapher_core::measure::Caveat::CoaxialEstimate], 1),
        (Vec::new(), 0),
    ] {
        let mut readings = crate::guided::tests::six_readings();
        for r in &mut readings {
            r.measurement.caveats = caveats.clone();
        }
        let notes = table(&readings, Kind::Positions).notes;
        assert_eq!(notes.iter().filter(|x| *x == SAID).count(), n, "{notes:?}");

        let m = readings.remove(0).measurement;
        let mut on = crate::guided::tests::unread(Test::complication(Position::DialUp));
        let steps = on.order().len();
        // Each stretch after the last, as core's `change` asks.
        let length = m.end_s - m.start_s;
        let stretch = |i| {
            let mut m = m.clone();
            m.start_s += i as f64 * length;
            m.end_s += i as f64 * length;
            (2.0, 28_800, m)
        };
        assert!(on.finish_saved((0..steps).map(stretch).collect()));
        let text = complication_text(&on, ',');
        assert_eq!(text.matches(SAID).count(), n, "{text}");

        let core = session::PositionsTable {
            rows: Vec::new(),
            indices: session::sourced_indices(None, &[]),
        };
        let stop = session::PositionRow {
            position: session::Position::H1h30,
            duration_s: 60.0,
            measurement: Some(m),
        };
        let none = || TakeReadings(Vec::new());
        let t = free_table(&core, none(), (none(), &[stop]));
        assert_eq!(t.estimate_note, (n == 1).then_some(SAID));
    }
}

/// The This Take table gives the lines the This Test table gives under
/// it (#2917), from core's values over the take's positions: the
/// largest beat error with its position's ± (from the unlock, never the
/// larger drop row), vertical less horizontal, then the note on the row
/// those figures leave out, under the largest.
#[test]
fn this_take_gives_the_lines_this_test_gives() {
    use session::{BeatErrorSource as S, Position as P};
    let read = |rate: f64, be: f64, s: S| {
        let mut m = worst_reading();
        m.rate_s_per_day = Some(rate);
        m.beat_error_unlock_ms = (s == S::Unlock).then_some(be);
        m.beat_error_ms = Some(be);
        m.beat_error_source = Some(s);
        m
    };
    let of = |p| match p {
        P::CH => Some(read(2.0, 0.20, S::Unlock)),
        P::CB => Some(read(4.0, 0.90, S::Drop)),
        P::H6 => Some(read(-1.0, 0.70, S::Unlock)),
        P::H3 => Some(read(0.0, 0.50, S::Unlock)),
        _ => None,
    };
    let rows: Vec<session::PositionRow> = P::ALL
        .iter()
        .map(|&p| session::PositionRow {
            position: p,
            duration_s: if of(p).is_some() { 60.0 } else { 0.0 },
            measurement: of(p),
        })
        .collect();
    let figures: Vec<_> = rows
        .iter()
        .filter_map(|r| Some(session::sourced(r.position, r.measurement.as_ref()?)))
        .collect();
    let core = session::PositionsTable {
        rows,
        indices: session::sourced_indices(None, &figures),
    };
    let t = free_table(
        &core,
        TakeReadings(Vec::new()),
        (TakeReadings(Vec::new()), &[]),
    );
    let texts = drawn_at(1400.0, |ui| this_take(ui, &t, "Current Position"));
    let top = |s: &str| {
        texts
            .iter()
            .find(|t| t.0 == s)
            .map(|t| t.1.top())
            .unwrap_or_else(|| panic!("{s} in {texts:?}"))
    };
    // Crown Left's 0.70 from the unlock, with its reading's ±; Dial
    // Down's 0.90 from the drop is left out.
    let pm = with_pm(Some(0.70), WORST.beat_error, BEAT_ERROR, false);
    let largest = top(&format!(
        "Largest beat error: {pm} ms in Crown Left (CL, 6H)."
    ));
    // Crown Up and Crown Left's mean rate less Dial Up and Dial Down's:
    // −0.5 − 3.0.
    top("Vertical less horizontal: \u{2212}3.5 s/d in rate, 0° in amplitude.");
    let note = texts
        .iter()
        .find(|t| {
            t.0.contains("Dial Down (DD), read from the drop, is left out.")
        })
        .unwrap_or_else(|| panic!("the note in {texts:?}"));
    assert!(largest < note.1.top(), "{texts:?}");
}

/// With every rate withheld the Average row is still drawn, for the
/// amplitudes, in a test's table and in This Take's (#3598); with one
/// amplitude it is not.
#[test]
fn an_average_row_with_no_rate_is_drawn() {
    let average = |texts: Vec<(String, egui::Rect)>| {
        let y = texts.iter().find(|t| t.0 == "Average")?.1.center().y;
        let on = |t: &&(String, egui::Rect)| (t.1.center().y - y).abs() < 1.0;
        Some(texts.iter().filter(on).any(|t| t.0 == "281"))
    };
    for of in [1, 2] {
        let drawn = (of == 2).then_some(true);
        for kind in [Kind::Positions, Kind::Poise] {
            let mut t = worst_table(kind);
            for r in &mut t.rows {
                (r.1, r.2) = (None, None);
            }
            (t.mean_rate, t.mean_beat_error, t.mean_over) = (None, None, [0, of]);
            let texts = drawn_at(1400.0, |ui| table_grid(ui, ("t", kind), &t, None, None));
            assert_eq!(average(texts), drawn, "{kind:?} over {of}");
        }
        let t = FreeTable {
            estimate_note: None,
            rows: ["DU", "DD"]
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let cell = FreeCell::Read(None, (i < of).then_some(281.0), None);
                    (p.to_string(), 60.0, cell, FigureSes::NONE)
                })
                .collect(),
            mean: [None, Some(281.0), None],
            largest: [None; 3],
            read: 2,
            extra: Vec::new(),
            six: TakeReadings(Vec::new()),
            upright: TakeReadings(Vec::new()),
            short: Vec::new(),
            beat_error_max: None,
            dvh: [None; 2],
            beat_error_note: None,
        };
        let texts = drawn_at(1400.0, |ui| free_grid(ui, &t));
        assert_eq!(average(texts), drawn, "This Take over {of}");
    }
}
