//! The Full Wind table of the Positions Test pane: which results it
//! gives, and its rows' order (#3003, #3097).

use super::*;
use crate::theme;

/// Saved results of a test of `ps`, begun at `began`.
fn kept(ps: &[Position], began: &str) -> FullWind {
    let row = |p: &Position| KeptRow {
        position: p.core().file_code().to_string(),
        rate_s_per_day: Some(3.0),
        amplitude_deg: Some(280.0),
        ..KeptRow::default()
    };
    let rows = serde_json::to_value(ps.iter().map(row).collect::<Vec<_>>()).unwrap();
    let json = serde_json::json!({
        "format": RESULTS_FORMAT, "began_utc": began, "began_unix": 1.0,
        "watch": "W", "calibre": "", "positions": rows,
    });
    FullWind::from_json(&json.to_string()).unwrap()
}

/// The pane's texts, top to bottom then left to right, with `earlier`
/// loaded and `saved` opened, over an empty This Take table or none.
fn drawn(earlier: Option<&FullWind>, saved: Option<&FullWind>, take: bool) -> Vec<String> {
    drawn_in(None, earlier, saved, take)
}

/// [`drawn`], with a test on the Bench in its phase.
fn drawn_in(
    run: Option<(&Test, Phase)>,
    earlier: Option<&FullWind>,
    saved: Option<&FullWind>,
    take: bool,
) -> Vec<String> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let (free, marks) = (FreeTable::default(), FreeMarks::default());
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 2000.0),
        )),
        ..Default::default()
    };
    let mut found = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let list = (List::Six, "Dial Up");
                pane(
                    ui,
                    run.map(|r| r.0),
                    run.map(|r| r.1),
                    earlier,
                    saved.map(|s| (s, &[None, None])),
                    take.then_some((&free, &marks)),
                    None,
                    20.0,
                    true,
                    None,
                    ("Current Position", false, [false; 3], false, list, None),
                );
            });
        });
        found = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((t.pos, t.galley.text().to_string())),
                _ => None,
            })
            .collect();
    }
    found.sort_by(|(a, _), (b, _)| (a.y.round(), a.x).partial_cmp(&(b.y.round(), b.x)).unwrap());
    found.into_iter().map(|(_, t)| t).collect()
}

/// The positions the last Full Wind table lists, top to bottom.
fn last_rows(texts: &[String]) -> Vec<Position> {
    let at = (texts.iter().rposition(|t| t == "Full Wind")).expect("a Full Wind table");
    let named = |t: &String| {
        (Position::ALL.into_iter())
            .chain(TEN_ORDER)
            .find(|&p| Kind::Positions.row_label(p.core()) == *t)
    };
    texts[at..].iter().filter_map(named).collect()
}

fn count(texts: &[String], what: &str) -> usize {
    texts.iter().filter(|t| *t == what).count()
}

/// Before the 24 hour half starts, the loaded full-wind table lists its
/// rows in the order the half will run them, so they stay where they are
/// as it starts (#3097): the six and the ten. Under a This Take table it
/// keeps that table's order, so the two read across (Hugh on #1853).
#[test]
fn the_loaded_full_wind_table_lists_the_order_the_half_will_run() {
    for order in [&ORDER[..], &TEN_ORDER[..]] {
        let full = kept(order, "2026-12-01T08:00:00.000Z");
        assert_eq!(last_rows(&drawn(Some(&full), None, false)), order);
        assert_eq!(Test::after(full).order(), order, "as the half runs");
    }
    let full = kept(&ORDER, "2026-12-01T08:00:00.000Z");
    let under: Vec<_> = cores(&last_rows(&drawn(Some(&full), None, true)));
    assert_eq!(under, card_order());
}

/// An opened 24 hour half shows the Full Wind table its run showed, from
/// the results saved with it, with no Remove: nothing is loaded (#3003).
#[test]
fn an_opened_half_shows_its_full_wind_table() {
    let full = kept(&ORDER, "2026-12-01T08:00:00.000Z");
    let half = FullWind {
        wind_h: Some(24.1),
        against: Some(Box::new(full.clone())),
        ..kept(&ORDER, "2026-12-02T08:06:00.000Z")
    };
    let texts = drawn(None, Some(&half), false);
    assert_eq!(count(&texts, "Full Wind Against 24.1 Hours"), 1);
    assert_eq!(count(&texts, "Full Wind"), 1, "{texts:?}");
    assert_eq!(count(&texts, "2026-12-01 08:00 UTC · W"), 1, "{texts:?}");
    assert_eq!(count(&texts, "Remove"), 0, "{texts:?}");
    assert_eq!(last_rows(&texts), ORDER);

    // The same results loaded for the next test too: one table, Remove on it.
    let texts = drawn(Some(&full), Some(&half), false);
    assert_eq!(
        (count(&texts, "Full Wind"), count(&texts, "Remove")),
        (1, 1)
    );

    // Others loaded: the half's own first, then those, with Remove.
    let next = kept(&ORDER, "2026-12-03T08:00:00.000Z");
    let texts = drawn(Some(&next), Some(&half), false);
    assert_eq!(
        (count(&texts, "Full Wind"), count(&texts, "Remove")),
        (2, 1)
    );
    let at = |t: &str| texts.iter().position(|x| x.starts_with(t)).unwrap();
    assert!(at("2026-12-01") < at("2026-12-03"), "{texts:?}");

    // A saved test of positions picked, set against nothing: none.
    let alone = kept(&ORDER, "2026-12-01T08:00:00.000Z");
    assert_eq!(count(&drawn(None, Some(&alone), false), "Full Wind"), 0);
}

/// While the half runs, the results it is set against can't be removed.
#[test]
fn a_running_halfs_full_wind_table_has_no_remove() {
    let full = kept(&ORDER, "2026-12-01T08:00:00.000Z");
    let half = Test::after(full.clone());
    for (phase, buttons) in [(Phase::Turn, 0), (Phase::Finished, 1)] {
        let texts = drawn_in(Some((&half, phase)), Some(&full), None, false);
        assert_eq!(count(&texts, "Full Wind"), 1, "{texts:?}");
        assert_eq!(count(&texts, "Remove"), buttons, "{texts:?}");
    }
}
