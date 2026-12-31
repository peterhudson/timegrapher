//! The row of the position being worked on now, washed in the position
//! teal at 10% in every position table (Hugh 129's spec on #2967, point
//! 5): the guided test's table, This Take's, and the Dynamic Poise
//! table; on that row only, and none when nothing is worked on.

use super::*;
use crate::position_lanes;

/// `draw` twice with `now` kept as the position worked on: the texts
/// with their places, and the rects filled with the wash.
fn washed(
    now: Option<session::Position>,
    draw: impl Fn(&mut egui::Ui),
) -> (Vec<(String, egui::Rect)>, Vec<egui::Rect>) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut out = (Vec::new(), Vec::new());
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1400.0, 900.0),
            )),
            ..Default::default()
        };
        let frame = ctx.run(input, |ctx| {
            position_lanes::set_now(ctx, now);
            egui::CentralPanel::default().show(ctx, |ui| draw(ui));
        });
        // Either theme's, whichever the context starts in.
        let wash = [false, true].map(|d| position_lanes::wash(theme::palette(d)));
        out = (
            frame
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect(),
            frame
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r) if wash.contains(&r.fill) => Some(r.rect),
                    _ => None,
                })
                .collect(),
        );
    }
    out
}

/// The one wash drawn, on the row named `name`, and on no other row's
/// name.
fn on_row_only(texts: &[(String, egui::Rect)], washes: &[egui::Rect], name: &str) {
    assert_eq!(washes.len(), 1, "one wash: {washes:?}");
    let w = washes[0];
    let at = |t: &str| {
        texts
            .iter()
            .find(|x| x.0 == t)
            .unwrap_or_else(|| panic!("{t} in {texts:?}"))
            .1
    };
    assert!(w.contains(at(name).center()), "{name}: {w:?} {texts:?}");
    let others = texts
        .iter()
        .filter(|t| t.0 != name && t.1.left() < w.left() + 40.0)
        .filter(|t| w.contains(t.1.center()))
        .count();
    assert_eq!(others, 0, "the wash covers one row: {texts:?}");
}

fn shown(kind: Kind, p: session::Position) -> String {
    kind.shown_row(&kind.row_label(p), crate::app::position::Names::default())
}

/// A Positions Test settling and measuring: its step's row washed; turning
/// between steps, or with nothing worked on, no wash.
#[test]
fn a_guided_tests_row_is_washed_while_it_settles_and_measures() {
    let mut test = Test::new().timed(20.0, 60.0);
    test.tick(0.0);
    let here = test.position().core();
    for (at, worked) in [(5.0, true), (30.0, true)] {
        let phase = test.tick(at);
        let now = position_lanes::worked_on(true, Some((here, Some(phase))), here);
        assert_eq!(now.is_some(), worked, "{phase:?}");
        let (texts, washes) = washed(now, |ui| test_table(ui, &test, Some(phase), None));
        on_row_only(&texts, &washes, &shown(Kind::Positions, here));
    }
    let (_, washes) = washed(None, |ui| test_table(ui, &test, None, None));
    assert!(washes.is_empty(), "{washes:?}");
}

/// A running Dynamic Poise test's word is in the row of the stop it is at,
/// wherever that row is (#4359): "Settling…" and "Measuring…" in the row
/// washed, "Reading…" in the stop's just measured, and "Turning…" in the
/// next one's.
#[test]
fn a_poise_tests_word_is_in_the_row_of_the_stop_it_is_at() {
    let one = &crate::guided::tests::six_readings()[0];
    let read = |p: &Position| {
        let mut r = one.clone();
        (r.position, r.label) = (p.core(), p.code().into());
        r
    };
    let mut test = Test::poise().timed(20.0, 60.0);
    for step in 0..POISE_ORDER.len() {
        test.done = POISE_ORDER[..step].iter().map(read).collect();
        let start = 100.0 * step as f64;
        let word_at = |test: &Test, phase, word: &str, p: Position| {
            let (texts, _) = washed(None, |ui| test_table(ui, test, Some(phase), None));
            let y = |t: &str| {
                let all: Vec<_> = texts.iter().filter(|x| x.0 == t).collect();
                assert_eq!(all.len(), 1, "one {t:?} at step {step}: {texts:?}");
                all[0].1.center().y
            };
            let row = y(&shown(Kind::Poise, p.core()));
            assert!((y(word) - row).abs() < 2.0, "{word} at {p:?}: {texts:?}");
        };
        let here = POISE_ORDER[step];
        for (after, word) in [(5.0, "Settling…"), (30.0, "Measuring…")] {
            let phase = test.tick(start + after);
            word_at(&test, phase, word, here);
        }
        assert_eq!(test.tick(start + 90.0), Phase::Turn);
        word_at(&test, Phase::Turn, "Reading…", here);
        if let Some(&next) = POISE_ORDER.get(step + 1) {
            test.done.push(read(&here));
            word_at(&test, Phase::Moving, "Turning…", next);
            test.advance(start + 100.0);
        }
    }
}

/// The Dynamic Poise table washes the stop worked on, read or not.
#[test]
fn the_poise_tables_stop_worked_on_is_washed() {
    let stops = session::Position::UPRIGHT;
    for p in [stops[0], stops[5]] {
        let (texts, washes) = washed(Some(p), |ui| poise_table(ui, &[], (&[], None)));
        on_row_only(&texts, &washes, &shown(Kind::Poise, p));
    }
    let (_, washes) = washed(None, |ui| poise_table(ui, &[], (&[], None)));
    assert!(washes.is_empty(), "{washes:?}");
}

/// This Take's table washes the Current Position's row in a free take,
/// one of the six or a 45° stop after the Average rows.
#[test]
fn this_takes_current_position_is_washed() {
    let cell = FreeCell::Read(Some(-12.3), Some(281.0), Some(0.30));
    let rows = card_order()
        .into_iter()
        .map(|p| {
            (
                p.common().to_string(),
                60.0,
                cell.clone(),
                FigureSes::default(),
            )
        })
        .collect();
    let stop = session::Position::UPRIGHT[1];
    let t = FreeTable {
        estimate_note: None,
        rows,
        mean: [Some(-12.3), Some(281.0), Some(0.30)],
        largest: [Some(0.0); 3],
        read: 6,
        extra: vec![(
            stop.common().to_string(),
            stop.common(),
            60.0,
            cell.clone(),
            FigureSes::default(),
        )],
        six: TakeReadings(Vec::new()),
        upright: TakeReadings(Vec::new()),
        short: Vec::new(),
        beat_error_max: None,
        dvh: [None; 2],
        beat_error_note: None,
    };
    let names = crate::app::position::Names::default();
    for p in [card_order()[2], stop] {
        let (texts, washes) = washed(Some(p), |ui| free_grid(ui, &t));
        on_row_only(
            &texts,
            &washes,
            &Kind::Positions.shown_row(p.common(), names),
        );
    }
    let (_, washes) = washed(None, |ui| free_grid(ui, &t));
    assert!(washes.is_empty(), "{washes:?}");
}

/// A 45° stop settling, listed from its mark before core reads it
/// (#2966), is the row washed (merging #2976 into #2984).
#[test]
fn a_settling_stop_listed_from_its_mark_is_washed() {
    let cell = FreeCell::Read(Some(-12.3), Some(281.0), Some(0.30));
    let rows = card_order()
        .into_iter()
        .map(|p| {
            (
                p.common().to_string(),
                60.0,
                cell.clone(),
                FigureSes::default(),
            )
        })
        .collect();
    let t = FreeTable {
        estimate_note: None,
        rows,
        mean: [Some(-12.3), Some(281.0), Some(0.30)],
        largest: [Some(0.0); 3],
        read: 6,
        extra: Vec::new(),
        six: TakeReadings(Vec::new()),
        upright: TakeReadings(Vec::new()),
        short: Vec::new(),
        beat_error_max: None,
        dvh: [None; 2],
        beat_error_note: None,
    };
    let stop = session::Position::HALF_HOURS[2];
    let marks = FreeMarks {
        settling: Some((stop, 7.5)),
        uncounted: false,
        ended: Vec::new(),
        settle_s: 20.0,
        stand_notes: Vec::new(),
        opened_test: false,
    };
    // Two positions read, and no figure both give: no Average row above the
    // stop (#3598).
    let mut apart = t.clone();
    for (i, r) in apart.rows.iter_mut().enumerate() {
        r.2 = match i {
            0 => FreeCell::Read(Some(-12.3), None, None),
            1 => FreeCell::Read(None, Some(281.0), None),
            _ => FreeCell::NotMarked,
        };
    }
    (apart.mean[2], apart.read) = (None, 2);
    let names = crate::app::position::Names::default();
    for t in [t, apart] {
        let (texts, washes) = washed(Some(stop), |ui| free_grid_marked(ui, &t, &marks));
        on_row_only(
            &texts,
            &washes,
            &Kind::Positions.shown_row(&position_label(stop), names),
        );
    }
}

/// Held by the E-STOP while the watch is turned by hand, "Held" is in the
/// next position's row, as the one before has its figures; held while a
/// position settles or is measured, or before it is read, in its own.
#[test]
fn held_is_in_the_row_of_the_position_not_yet_read() {
    let mut one = crate::guided::tests::six_readings()[0].clone();
    for new in [Test::poise as fn() -> Test, Test::new] {
        for (measured, read) in [(false, false), (true, false), (true, true)] {
            let mut test = new().timed(20.0, 60.0);
            let here = test.position();
            test.tick(0.0);
            if measured {
                assert_eq!(test.tick(90.0), Phase::Turn);
            }
            if read {
                (one.position, one.label) = (here.core(), here.code().into());
                test.done.push(one.clone());
            }
            test.hold(95.0);
            let phase = test.tick(96.0);
            assert_eq!(phase, Phase::Held);
            let (texts, _) = washed(None, |ui| test_table(ui, &test, Some(phase), None));
            let y = |t: &str| {
                let all: Vec<_> = texts.iter().filter(|x| x.0 == t).collect();
                assert_eq!(all.len(), 1, "one {t:?}, {:?}: {texts:?}", test.kind);
                all[0].1.center().y
            };
            let next = test.next_position().expect("a second position");
            let at = if read { next } else { here };
            let row = y(&shown(test.kind, at.core()));
            assert!((y("Held") - row).abs() < 2.0, "at {at:?}: {texts:?}");
        }
    }
}

/// What is worked on: nothing unless sound comes in; a test's step only
/// while it settles or measures; a free take's Current Position.
#[test]
fn the_position_worked_on_follows_the_test_or_the_card() {
    let [a, b] = [session::Position::UPRIGHT[0], session::Position::UPRIGHT[2]];
    let w = position_lanes::worked_on;
    assert_eq!(w(false, None, a), None, "an opened take");
    assert_eq!(w(false, Some((b, Some(Phase::Measuring(3.0)))), a), None);
    assert_eq!(w(true, None, a), Some(a), "a free take listening");
    assert_eq!(w(true, Some((b, Some(Phase::Settling(3.0)))), a), Some(b));
    assert_eq!(w(true, Some((b, Some(Phase::Measuring(3.0)))), a), Some(b));
    for between in [Phase::Turn, Phase::Paused, Phase::Finished] {
        assert_eq!(w(true, Some((b, Some(between))), a), None, "{between:?}");
    }
    assert_eq!(w(true, Some((b, None)), a), None, "another pane's test");
}

/// With nothing worked on, a table's stripes are egui's own, on the odd
/// rows; the washed row takes the wash in place of its stripe or its
/// plain ground, and the rest keep theirs (Vernon 208 on #2984).
#[test]
fn the_stripes_stay_on_the_odd_rows() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let style = ui.style().clone();
            let stripe = Some(style.visuals.faint_bg_color);
            let plain = position_lanes::row_colours(ui, None);
            for row in 0..8 {
                assert_eq!(plain(row, &style), stripe.filter(|_| row % 2 == 1), "{row}");
            }
            let wash = Some(position_lanes::wash(theme::pal(ui)));
            for washed in [2, 3] {
                let colours = position_lanes::row_colours(ui, Some(washed));
                for row in 0..8 {
                    let want = if row == washed {
                        wash
                    } else {
                        stripe.filter(|_| row % 2 == 1)
                    };
                    assert_eq!(colours(row, &style), want, "{washed} {row}");
                }
            }
        });
    });
}
