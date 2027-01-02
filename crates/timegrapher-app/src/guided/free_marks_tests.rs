//! A free take's rows say the settle under way, Ended in Settle or Not
//! marked, in This Take and the Dynamic Poise table alike (#2966).

use super::*;

/// Every text drawn by `draw` in a pane 1400 points wide, with its rect;
/// drawn twice, as the grids settle their widths on the second frame.
fn drawn(draw: impl Fn(&mut egui::Ui)) -> Vec<(String, egui::Rect)> {
    inked(draw, None)
        .into_iter()
        .map(|(t, r, _)| (t, r))
        .collect()
}

/// Every text drawn by `draw` in a pane 1400 points wide, with its rect
/// and ink, the pointer resting at `at` where given (hovers shown at
/// once); the last of three frames, as the grids settle their widths on
/// the second.
fn inked(
    draw: impl Fn(&mut egui::Ui),
    at: Option<egui::Pos2>,
) -> Vec<(String, egui::Rect, egui::Color32)> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut texts = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1400.0, 900.0),
            )),
            events: at.map(egui::Event::PointerMoved).into_iter().collect(),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(ui));
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => {
                    let ink = s
                        .galley
                        .job
                        .sections
                        .first()
                        .map(|x| x.format.color)
                        .filter(|c| *c != egui::Color32::PLACEHOLDER)
                        .unwrap_or(s.fallback_color);
                    Some((
                        s.galley.text().to_string(),
                        s.galley.rect.translate(s.pos.to_vec2()),
                        ink,
                    ))
                }
                _ => None,
            })
            .collect();
    }
    texts
}

/// The ink of the one text drawn saying `words`.
fn ink_of(texts: &[(String, egui::Rect, egui::Color32)], words: &str) -> egui::Color32 {
    let found: Vec<_> = texts.iter().filter(|t| t.0 == words).collect();
    assert_eq!(found.len(), 1, "{words}: {texts:?}");
    found[0].2
}

/// The palette the tables are drawn in.
fn palette() -> &'static theme::Palette {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    theme::palette(ctx.style().visuals.dark_mode)
}

/// How many texts drawn say `words`.
fn count(texts: &[(String, egui::Rect)], words: &str) -> usize {
    texts.iter().filter(|t| t.0 == words).count()
}

/// The rect of the one text drawn saying `words`.
fn rect_of(texts: &[(String, egui::Rect)], words: &str) -> egui::Rect {
    let found: Vec<_> = texts.iter().filter(|t| t.0 == words).collect();
    assert_eq!(found.len(), 1, "{words}: {texts:?}");
    found[0].1
}

/// A free take's This Take table: Dial Up read for a minute at +3.0 s/d,
/// 281° and 0.30 ms, the other five not marked.
fn dial_up_read() -> FreeTable {
    let rows = card_order()
        .into_iter()
        .map(|p| {
            let label = position_label(p);
            if p == session::Position::CH {
                let cell = FreeCell::Read(Some(3.0), Some(281.0), Some(0.30));
                (label, 60.0, cell, FigureSes::NONE)
            } else {
                (label, 0.0, FreeCell::NotMarked, FigureSes::NONE)
            }
        })
        .collect();
    FreeTable {
        estimate_note: None,
        rows,
        mean: [None; 3],
        largest: [None; 3],
        read: 1,
        extra: Vec::new(),
        six: TakeReadings(Vec::new()),
        upright: TakeReadings(Vec::new()),
        short: Vec::new(),
        beat_error_max: None,
        dvh: [None; 2],
        beat_error_note: None,
    }
}

/// `p` settling with `left_s` left, under a 30 s Settle.
fn settling(p: session::Position, left_s: f64) -> FreeMarks {
    FreeMarks {
        settling: Some((p, left_s)),
        uncounted: false,
        ended: Vec::new(),
        settle_s: 30.0,
        stand_notes: Vec::new(),
        opened_test: false,
    }
}

/// The position settling counts down in its Duration cell in core's
/// words; every other position not marked still says so. Without the
/// marks (as on main) it said "Not marked" too.
#[test]
fn this_take_counts_down_the_position_settling() {
    let t = dial_up_read();
    let left = 24.6;
    let cards = measure::Wait::Settling { left_s: left }.title();
    assert_eq!(cards, "Settling, 25 s");
    let m = settling(session::Position::CB, left);
    let texts = drawn(|ui| free_grid_marked(ui, &t, &m));
    assert_eq!(count(&texts, &cards), 1, "{texts:?}");
    assert_eq!(count(&texts, NOT_MARKED), 4, "{texts:?}");
    // Its row's name is not greyed, as one not marked is.
    assert_eq!(count(&texts, &position_label(session::Position::CB)), 1);
    let unmarked = drawn(|ui| free_grid_marked(ui, &t, &FreeMarks::default()));
    assert_eq!(count(&unmarked, NOT_MARKED), 5);
    assert_eq!(count(&unmarked, &cards), 0);
}

/// Back in a position read, its figures stay as they were and only its
/// Duration cell counts down, in place of its total.
#[test]
fn a_position_read_keeps_its_figures_while_it_settles_again() {
    let t = dial_up_read();
    let before = drawn(|ui| free_grid_marked(ui, &t, &FreeMarks::default()));
    let again = drawn(|ui| free_grid_marked(ui, &t, &settling(session::Position::CH, 4.2)));
    let figures = |texts: &[(String, egui::Rect)]| {
        let mut f: Vec<String> = texts
            .iter()
            .map(|t| t.0.clone())
            .filter(|s| s.starts_with('+') || s.starts_with("281") || s.starts_with("0.30"))
            .collect();
        f.sort();
        f
    };
    assert_eq!(figures(&again), figures(&before));
    assert_eq!(figures(&again).len(), 3, "{again:?}");
    assert_eq!(count(&again, "Settling, 5 s"), 1, "{again:?}");
    assert_eq!(count(&before, &table_duration(60.0)), 1, "{before:?}");
    assert_eq!(count(&again, &table_duration(60.0)), 0, "{again:?}");
}

/// A 45° stop is listed in the 45° block from its mark, with its
/// countdown, though core's table has no time for it yet.
#[test]
fn a_45_degree_stop_settling_is_listed_from_its_mark() {
    let t = dial_up_read();
    let stop = session::Position::HALF_HOURS
        .into_iter()
        .find(|p| !card_order().contains(p))
        .expect("a 45° stop");
    let extra = extra_rows(&t, &settling(stop, 12.0));
    assert_eq!(extra.len(), 1);
    assert_eq!(extra[0].0, position_label(stop));
    assert_eq!(extra[0].1, stop.common());
    let texts = drawn(|ui| free_grid_marked(ui, &t, &settling(stop, 12.0)));
    assert_eq!(count(&texts, "Settling, 12 s"), 1, "{texts:?}");
    // Not settling: not listed.
    assert!(extra_rows(&t, &FreeMarks::default()).is_empty());
    // One of the six settling adds no 45° row.
    assert!(extra_rows(&t, &settling(session::Position::CB, 12.0)).is_empty());
}

/// The 45° rows listed, in hour order: one listed already keeps its place
/// before or after the stop settling.
#[test]
fn the_45_degree_stop_settling_goes_in_hour_order() {
    let hours: Vec<_> = session::Position::HALF_HOURS
        .into_iter()
        .filter(|p| !card_order().contains(p))
        .collect();
    assert!(hours.len() >= 2, "{hours:?}");
    let mut t = dial_up_read();
    let read = FreeCell::Read(Some(1.0), Some(270.0), Some(0.2));
    t.extra = vec![(
        position_label(hours[0]),
        hours[0].common(),
        60.0,
        read,
        FigureSes::NONE,
    )];
    let codes: Vec<_> = extra_rows(&t, &settling(hours[1], 3.0))
        .iter()
        .map(|e| e.1)
        .collect();
    assert_eq!(codes, [hours[0].common(), hours[1].common()]);
    t.extra[0].0 = position_label(hours[1]);
    t.extra[0].1 = hours[1].common();
    let codes: Vec<_> = extra_rows(&t, &settling(hours[0], 3.0))
        .iter()
        .map(|e| e.1)
        .collect();
    assert_eq!(codes, [hours[0].common(), hours[1].common()]);
}

/// The Duration column is as wide before the countdown as while its
/// widest runs, so the Rate column does not move when it comes (measured
/// as `table_cols_tests` measure the columns). A long Settle, so the
/// countdown is wider than the column's least width.
#[test]
fn the_duration_column_does_not_jump_when_the_countdown_comes() {
    let t = dial_up_read();
    let settle_s = 600.0;
    let quiet = FreeMarks {
        settle_s,
        ..FreeMarks::default()
    };
    let widest = FreeMarks {
        settle_s,
        ..settling(session::Position::CB, settle_s)
    };
    let words = settling_cell(settle_s).0;
    let a = drawn(|ui| free_grid_marked(ui, &t, &quiet));
    let b = drawn(|ui| free_grid_marked(ui, &t, &widest));
    assert_eq!(count(&b, &words), 1, "{b:?}");
    assert_eq!(rect_of(&a, "Rate"), rect_of(&b, "Rate"));
    assert!(
        rect_of(&b, &words).right() <= rect_of(&b, "Rate").left(),
        "{b:?}"
    );
    // Without the widest countdown counted, the column would grow.
    let none = drawn(|ui| free_grid_marked(ui, &t, &FreeMarks::default()));
    assert!(rect_of(&none, "Rate").left() < rect_of(&a, "Rate").left());
}

/// The Dynamic Poise table with no test: a stop settling counts down,
/// one ended in its Settle says so, one marked under 10 s gives its time
/// and "Under 10 s", the rest say "Not marked", with a Duration column
/// though no stop is read.
#[test]
fn a_free_poise_table_says_each_stops_state() {
    let order = Kind::Poise.order();
    let (now, ended, short) = (order[0].core(), order[1].core(), order[2].core());
    let m = FreeMarks {
        settling: Some((now, 7.5)),
        uncounted: false,
        ended: vec![(10.0, 20.0, ended)],
        settle_s: 30.0,
        stand_notes: Vec::new(),
        opened_test: false,
    };
    let shorts = vec![(Kind::Poise.row_label(short), 6.0)];
    let t = free_poise_table(&[], (&shorts, &m));
    let texts = drawn(|ui| table_grid(ui, ("poise", Kind::Poise), &t, None, None));
    assert_eq!(count(&texts, "Duration"), 1, "{texts:?}");
    assert_eq!(count(&texts, "Settling, 8 s"), 1, "{texts:?}");
    assert_eq!(
        count(&texts, &timegrapher_core::take::ended_in_settle_cell()),
        1
    );
    assert_eq!(count(&texts, &table_duration(6.0)), 1, "{texts:?}");
    assert_eq!(count(&texts, UNDER_10_S), 1, "{texts:?}");
    assert_eq!(count(&texts, NOT_MARKED), order.len() - 3, "{texts:?}");
    // The table as on main, for a take with no marks: no Duration
    // column, and no words in the stops' rows.
    let plain = table(&[], Kind::Poise);
    let texts = drawn(|ui| table_grid(ui, ("poise", Kind::Poise), &plain, None, None));
    assert_eq!(count(&texts, "Duration"), 0, "{texts:?}");
    assert_eq!(count(&texts, NOT_MARKED), 0, "{texts:?}");
}

/// A guided test's row keeps its own word, "Settling…", and the table
/// none of a free take's.
#[test]
fn a_guided_tests_poise_table_is_unchanged() {
    let t = table(&[], Kind::Poise);
    let texts = drawn(|ui| {
        table_grid(
            ui,
            ("poise", Kind::Poise),
            &t,
            Some((Position::CrownUp, "Settling…")),
            None,
        )
    });
    assert_eq!(count(&texts, "Settling…"), 1, "{texts:?}");
    assert_eq!(count(&texts, NOT_MARKED), 0, "{texts:?}");
    assert!(!texts.iter().any(|t| t.0.starts_with("Settling, ")));
}

/// Which state a Dynamic Poise stop with no reading shows: settling first,
/// then marked under 10 s, then ended in its Settle, else not marked.
#[test]
fn a_poise_stops_state_is_the_first_that_holds() {
    let p = Kind::Poise.order()[0].core();
    let label = Kind::Poise.row_label(p);
    let mut m = FreeMarks {
        settling: Some((p, 3.0)),
        uncounted: false,
        ended: vec![(1.0, 2.0, p)],
        settle_s: 20.0,
        stand_notes: Vec::new(),
        opened_test: false,
    };
    assert_eq!(Unread::of(&m, &label, Some(5.0)), Unread::Settling(3.0));
    m.settling = None;
    assert_eq!(Unread::of(&m, &label, Some(5.0)), Unread::Short(5.0));
    assert_eq!(
        Unread::of(&m, &label, None),
        Unread::EndedInSettle(1.0, 2.0, 20.0)
    );
    m.ended.clear();
    assert_eq!(Unread::of(&m, &label, None), Unread::NotMarked);
    assert!(!m.upright_marked());
    m.settling = Some((session::Position::CH, 3.0));
    assert!(!m.upright_marked(), "Dial Up is no Dynamic Poise stop");
    m.settling = Some((p, 3.0));
    assert!(m.upright_marked());
    // Any other upright stop is too: settling, or ended in its Settle
    // (Vernon 291's mutant on #3148).
    let other = session::Position::H1h30;
    m.settling = Some((other, 3.0));
    assert!(m.upright_marked(), "1H30 settling");
    m.settling = None;
    m.ended = vec![(1.0, 2.0, other)];
    assert!(m.upright_marked(), "1H30 ended in its Settle");
}

/// One reading at the first Dynamic Poise stop, +4.0 s/d and 270°.
fn poise_stop_read() -> Vec<Reading> {
    let s = timegrapher_core::scenarios::all().remove(0);
    let log = timegrapher_core::scenarios::beat_log(&s, 7);
    let mut m = timegrapher_core::session::measure(&log, None, 0.0, log.duration_s);
    m.rate_s_per_day = Some(4.0);
    m.amplitude_deg = Some(270.0);
    vec![Reading {
        label: String::new(),
        position: Kind::Poise.order()[0].core(),
        wind_h: None,
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: 28_800,
        bph_set: None,
        bph_set_from: None,
        run: None,
        complication: None,
        measurement: m,
        cycles: Vec::new(),
        shape: None,
        reference: None,
        temperature: None,
    }]
}

/// A Dynamic Poise stop read and settling again keeps its figures, and
/// only its Duration cell counts down, in place of its time (Vernon 204,
/// ask 3).
#[test]
fn a_poise_stop_read_counts_down_as_it_settles_again() {
    let readings = poise_stop_read();
    let stop = readings[0].position;
    let draw = |m: &FreeMarks| {
        let t = free_poise_table(&readings, (&[], m));
        drawn(|ui| table_grid(ui, ("poise", Kind::Poise), &t, None, None))
    };
    let before = draw(&FreeMarks {
        settle_s: 30.0,
        ..FreeMarks::default()
    });
    let again = draw(&settling(stop, 9.2));
    let rate =
        |texts: &[(String, egui::Rect)]| texts.iter().filter(|t| t.0.starts_with("+4.0")).count();
    assert_eq!(rate(&before), 1, "{before:?}");
    assert_eq!(rate(&again), 1, "{again:?}");
    let time = table_duration(readings[0].duration_s);
    assert_eq!(count(&before, &time), 1, "{before:?}");
    assert_eq!(count(&again, &time), 0, "{again:?}");
    assert_eq!(count(&again, "Settling, 10 s"), 1, "{again:?}");
}

/// The Dynamic Poise table's Duration column is as wide before the
/// countdown as while its widest runs, so its Rate column does not move,
/// and the pane lays the table out as wide (rule 9; Vernon 204, ask 4).
/// With no Settle known, the column still holds each stop's words.
#[test]
fn the_poise_duration_column_does_not_jump_when_the_countdown_comes() {
    let stop = Kind::Poise.order()[0].core();
    let settle_s = 600.0;
    let quiet = FreeMarks {
        settle_s,
        ..FreeMarks::default()
    };
    let widest = FreeMarks {
        settle_s,
        ..settling(stop, settle_s)
    };
    let grid = |m: &FreeMarks| {
        let t = free_poise_table(&[], (&[], m));
        drawn(|ui| table_grid(ui, ("poise", Kind::Poise), &t, None, None))
    };
    let words = settling_cell(settle_s).0;
    let (a, b) = (grid(&quiet), grid(&widest));
    assert_eq!(count(&b, &words), 1, "{b:?}");
    assert_eq!(rect_of(&a, "Rate"), rect_of(&b, "Rate"));
    assert!(rect_of(&b, &words).right() <= rect_of(&b, "Rate").left());
    // Without the widest countdown counted, the column would grow.
    let none = grid(&FreeMarks::default());
    assert!(rect_of(&none, "Rate").left() < rect_of(&a, "Rate").left());
    // No Settle known: the countdown under way still fits.
    let unknown = FreeMarks {
        settle_s: 0.0,
        ..settling(stop, settle_s)
    };
    let c = grid(&unknown);
    assert!(rect_of(&c, &words).right() <= rect_of(&c, "Rate").left());
    assert!(rect_of(&none, "Rate").left() < rect_of(&c, "Rate").left());
    // The pane's widths: the same before the countdown and during, and
    // wider than with no marks. A Settle long enough that its countdown
    // is wider than the table's least width.
    let long = 1.0e12;
    let ws = |m: Option<&FreeMarks>| {
        let out = std::cell::RefCell::new(Vec::new());
        drawn(|ui| *out.borrow_mut() = poise_table_ws(ui, &[], None, m.map(|m| (&[][..], m))));
        out.into_inner()
    };
    let quiet = FreeMarks {
        settle_s: long,
        ..FreeMarks::default()
    };
    let widest = FreeMarks {
        settle_s: long,
        ..settling(stop, long)
    };
    assert_eq!(ws(Some(&quiet)), ws(Some(&widest)));
    assert!(ws(None)[0] < ws(Some(&quiet))[0], "{:?}", ws(None));
    // No Settle known: the stops' own words are measured.
    let unknown = FreeMarks {
        settle_s: 0.0,
        ..settling(stop, long)
    };
    assert!(ws(None)[0] < ws(Some(&unknown))[0], "{:?}", ws(None));
}

/// Inks (rules 1 and 6; Vernon 204, ask 5): in This Take the settling
/// row's name is in the text's ink and its countdown in the secondary;
/// one not marked has both greyed. In Dynamic Poise a settling stop's
/// name is in the text's ink, as is a read one's.
#[test]
fn a_settling_rows_name_is_not_greyed_and_its_count_is_secondary() {
    let pal = palette();
    let t = dial_up_read();
    let m = settling(session::Position::CB, 12.0);
    let texts = inked(|ui| free_grid_marked(ui, &t, &m), None);
    let dd = position_label(session::Position::CB);
    assert_eq!(ink_of(&texts, &dd), pal.text);
    assert_eq!(ink_of(&texts, "Settling, 12 s"), pal.text_secondary);
    let crown = position_label(session::Position::H9);
    assert_eq!(ink_of(&texts, &crown), pal.text_tertiary);
    let stop = Kind::Poise.order()[0].core();
    let p = free_poise_table(&[], (&[], &settling(stop, 12.0)));
    let texts = inked(
        |ui| table_grid(ui, ("poise", Kind::Poise), &p, None, None),
        None,
    );
    assert_eq!(ink_of(&texts, &Kind::Poise.row_label(stop)), pal.text);
    assert_eq!(ink_of(&texts, "Settling, 12 s"), pal.text_secondary);
    let other = Kind::Poise.order()[1].core();
    assert_eq!(
        ink_of(&texts, &Kind::Poise.row_label(other)),
        pal.text_tertiary
    );
}

/// Hovering This Take's countdown gives core's words on the wait, as the
/// cards' hover does (Vernon 204, ask 6).
#[test]
fn the_countdowns_hover_is_cores() {
    let t = dial_up_read();
    let left = 12.0;
    let m = settling(session::Position::CB, left);
    let (words, hover) = settling_cell(left);
    assert_eq!(hover, measure::Wait::Settling { left_s: left }.text());
    let at = rect_of(&drawn(|ui| free_grid_marked(ui, &t, &m)), &words).center();
    let texts = inked(|ui| free_grid_marked(ui, &t, &m), Some(at));
    assert!(texts.iter().any(|x| x.0 == hover), "{hover}: {texts:?}");
    // Away from it, no such hover.
    let texts = inked(|ui| free_grid_marked(ui, &t, &m), Some(egui::Pos2::ZERO));
    assert!(!texts.iter().any(|x| x.0 == hover), "{texts:?}");
}

/// While the stand turns or is held, the hover of a settling row says the
/// settle isn't counted yet, in This Take and in Dynamic Poise, in a stop
/// read before too; the row still shows the Settle (#3975).
#[test]
fn a_settle_not_counted_yet_says_so_on_hover() {
    let (left, stop) = (20.0, Kind::Poise.order()[0].core());
    let mark = |p| FreeMarks {
        uncounted: true,
        ..settling(p, left)
    };
    let words = settling_cell(left).0;
    let hovered = |draw: &dyn Fn(&mut egui::Ui)| {
        let at = rect_of(&drawn(draw), &words).center();
        let texts = inked(draw, Some(at));
        let said = |s: &str| texts.iter().any(|x| x.0 == s);
        assert!(said(measure::SETTLE_NOT_COUNTED), "{texts:?}");
        assert!(!said(&settling_cell(left).1), "{texts:?}");
    };
    let t = dial_up_read();
    let m = mark(session::Position::CB);
    hovered(&|ui| free_grid_marked(ui, &t, &m));
    let m = mark(stop);
    hovered(&|ui| poise_table(ui, &[], (&[], Some(&m))));
    let read = poise_stop_read();
    let m = mark(read[0].position);
    hovered(&|ui| poise_table(ui, &read, (&[], Some(&m))));
}

/// The stand's notes kept with a take show under This Take, after
/// core's, and none show for a take that kept none (#3053).
#[test]
fn this_take_shows_the_stand_notes_kept_with_it() {
    let t = dial_up_read();
    let note = "Dial Up (DU): the stand moved 2.5° while this position was measured, \
                more than the 1° a reading allows.";
    let m = FreeMarks {
        stand_notes: vec![note.into()],
        ..FreeMarks::default()
    };
    let shown = |m: &FreeMarks| {
        drawn(|ui| this_take_marked(ui, (&t, m), "Current Position"))
            .into_iter()
            .filter(|(s, _)| s.contains("the stand moved"))
            .map(|(s, _)| s)
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(&m), [note]);
    assert!(shown(&FreeMarks::default()).is_empty());
}

/// An opened test of ten: Dial Up, Crown Down and 7:30 Up at 5, 6 and
/// 7 s/d, Crown Left and 1:30 Up under 10 s, with a note of the stand's. The lines
/// beside its table average what the table does, over the ten; the table
/// has the short stops' words and the note; and a full-wind test under it
/// lists its rows in the same order, not the card's (Vernon 415 on #3606,
/// #1853).
#[test]
fn an_opened_test_of_ten_is_one_test_in_its_table_lines_and_full_wind() {
    use session::Position as P;
    let six = crate::guided::tests::six_readings();
    let at = |p: P, rate: f64| {
        let mut r = six[0].clone();
        r.position = p;
        r.label = p.common().into();
        r.measurement.rate_s_per_day = Some(rate);
        r
    };
    let mut t = dial_up_read();
    t.six = TakeReadings(vec![at(P::CH, 5.0), at(P::H9, 6.0)]);
    t.upright = TakeReadings(vec![at(P::H9, 6.0), at(P::H7h30, 7.0)]);
    let cell = FreeCell::Read(Some(7.0), None, None);
    let label = Kind::Positions.row_label(P::H7h30);
    let too_short = Kind::Positions.row_label(P::H1h30);
    let short_cell = FreeCell::Short;
    t.extra = vec![
        (label, P::H7h30.common(), 60.0, cell, FigureSes::NONE),
        (
            too_short,
            P::H1h30.common(),
            6.0,
            short_cell,
            FigureSes::NONE,
        ),
    ];
    let short = position_label(P::H6);
    for r in t.rows.iter_mut().filter(|r| r.0 == short) {
        (r.1, r.2) = (6.0, FreeCell::Short);
    }
    let marks = FreeMarks {
        stand_notes: vec!["the stand moved".into()],
        opened_test: true,
        ..FreeMarks::default()
    };
    let mut full = Test::new();
    full.readings = Some(six);
    let full = full.kept(&About::default()).expect("six read");
    let body = Body {
        test: None,
        phase: None,
        earlier: Some(&full),
        saved: None,
        cards: None,
        free: Some(&t),
        marks: Some(&marks),
        live: None,
        watch: true,
        note: None,
        card: "",
        ready: false,
        list: List::Ten,
        first: "",
        temperature: None,
    };
    let shown = opened_test_table(&t, &marks);
    assert_eq!(shown.mean_rate, Some(6.0));
    let lines = body.lines([true; 3]);
    let of_test = lines[0].averages.iter().find(|a| a.name == "Average");
    assert_eq!(of_test.map(|a| a.value), shown.mean_rate);

    let texts = drawn(|ui| {
        body.show(ui);
    });
    assert_eq!(count(&texts, UNDER_10_S), 2, "{texts:?}");
    assert_eq!(count(&texts, "the stand moved"), 1, "{texts:?}");
    let under = rect_of(&texts, "Full Wind").bottom();
    let y = |p: P| {
        let name = position_label(p);
        let below = texts.iter().filter(|x| x.0 == name && x.1.top() > under);
        below.map(|x| x.1.top()).next().expect("a full-wind row")
    };
    let order = [P::H9, P::H6, P::H3, P::H12].map(y);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
}

/// The Positions Test pane says the take's temperature once, in core's
/// words, under its table, and its CSV gives it for the position; with none
/// neither says anything, and with no table the pane doesn't (#739).
#[test]
fn the_pane_says_a_typed_temperature_once_under_its_table() {
    let table = dial_up_read();
    let marks = FreeMarks::default();
    let text = |line: Option<&str>, free: Option<(&FreeTable, &FreeMarks)>| {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let list = (List::Six, "Dial Up");
                let look = ("", false, [false; 3], false, list, line);
                pane(
                    ui, None, None, None, None, free, None, 20.0, false, None, look,
                );
            });
        });
        let words = out.shapes.iter().filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        });
        words.collect::<Vec<_>>()
    };
    let given = timegrapher_core::temperature::Temperature::typed(22.5);
    let line = given.unwrap().line();
    let said = text(Some(&line), Some((&table, &marks)));
    assert_eq!(said.iter().filter(|t| **t == line).count(), 1, "{said:?}");
    for quiet in [text(None, Some((&table, &marks))), text(Some(&line), None)] {
        assert!(
            !quiet.iter().any(|t| t.contains("Temperature")),
            "{quiet:?}"
        );
    }
    for temperature in [None, given] {
        let about = About {
            temperature: timegrapher_core::temperature::Given::one(temperature),
            ..Default::default()
        };
        let csv = kept_rows_text(&poise_stop_read(), Kind::Positions, &about, ',');
        assert_eq!(csv.contains(&line), temperature.is_some(), "{csv}");
    }
}
