//! Settings › General › Position Names (#1994): the choice is kept, and
//! the Current Position card, the tables and the chart lanes name the
//! positions in it.

use super::position::Names;
use super::tests::themed;
use super::*;

/// The choice is kept with the settings; a fresh app, and settings from
/// before there was a choice, name positions by the crown, as before.
#[test]
fn the_names_chosen_are_kept_and_the_crown_is_the_default() {
    let fresh = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(fresh.settings().position_names, Names::Crown);
    let old: Settings = serde_json::from_str(r#"{"hist_cumulative": true}"#).unwrap();
    assert_eq!(old.position_names, Names::Crown);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.position_names = Names::HourDown;
    let json = serde_json::to_string(&app.settings()).unwrap();
    assert!(json.contains(r#""position_names":"hour-down""#), "{json}");
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(serde_json::from_str(&json).unwrap());
    assert_eq!(again.position_names, Names::HourDown);
}

/// The texts one frame of the whole window draws at `w` × 800, each with
/// where it is drawn.
fn drawn(app: &mut TimegrapherApp, ctx: &egui::Context, w: f32) -> Vec<(String, egui::Rect)> {
    let mut found = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 800.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        found.clear();
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                found.push((t.galley.text().to_string(), t.visual_bounding_rect()));
            }
        }
    }
    found
}

/// In Hour Down the card's ten buttons read 9 Down … 4:30 Down, its name "Dial
/// Up" with "DU" and no crown code; every code is whole and clear of
/// the next on its row, the longest, 10:30 Down, included (#1994's width
/// check), at the narrowest window that has buttons.
#[test]
fn the_card_names_positions_as_chosen_and_each_code_fits() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.position_names = Names::HourDown;
    app.bench.test.ten_positions = true;
    // The narrowest of the_position_buttons_keep_their_size's widths with
    // buttons.
    let found = drawn(&mut app, &ctx, 1610.0);
    // A code can show twice, beside the name and on its button: the one
    // on the buttons' row of `row_of`.
    let at_row = |code: &str, row_of: &str| {
        let y = found
            .iter()
            .find(|(t, _)| t == row_of)
            .map(|(_, r)| r.center().y);
        let y = y.unwrap_or_else(|| panic!("{row_of}: {found:?}"));
        found
            .iter()
            .filter(|(t, _)| t == code)
            .map(|(_, r)| *r)
            .min_by(|a, b| {
                (a.center().y - y)
                    .abs()
                    .total_cmp(&(b.center().y - y).abs())
            })
            .unwrap_or_else(|| panic!("{code}: {found:?}"))
    };
    let six = ["DU", "DD", "9 Down", "3 Down", "12 Down", "6 Down"];
    let four = ["7:30 Down", "10:30 Down", "1:30 Down", "4:30 Down"];
    for (row, of) in [(&six[..], "9 Down"), (&four[..], "10:30 Down")] {
        for pair in row.windows(2) {
            let (a, b) = (at_row(pair[0], of), at_row(pair[1], of));
            assert!(
                (a.center().y - b.center().y).abs() < 1.0,
                "{pair:?} on one row"
            );
            assert!(b.left() - a.right() >= 8.0, "{pair:?} clear: {a:?} {b:?}");
        }
    }
    assert!(found.iter().any(|(t, _)| t == "Dial Up"), "{found:?}");
    for crown in ["CU", "CD", "CL", "CR", "DU · CH", "1H30"] {
        assert!(
            !found.iter().any(|(t, _)| t == crown),
            "{crown} in Hour Down: {found:?}"
        );
    }
}

/// A table row shows its label in the names chosen; the label it is
/// matched by stays core's, and a label of no position stays as it is.
#[test]
fn a_tables_rows_show_the_names_chosen() {
    use crate::guided::Kind;
    use timegrapher_core::session::Position as P;
    let positions = Kind::Positions.row_label(P::H3);
    assert_eq!(positions, "Crown Up (CU, 3H)");
    assert_eq!(
        Kind::Positions.shown_row(&positions, Names::HourDown),
        "9 Down"
    );
    assert_eq!(
        Kind::Positions.shown_row(&positions, Names::Crown),
        positions
    );
    let poise = Kind::Poise.row_label(P::H9);
    assert_eq!(poise, "Crown Down (9H)");
    assert_eq!(Kind::Poise.shown_row(&poise, Names::HourDown), "3 Down");
    assert_eq!(Kind::Poise.shown_row(&poise, Names::Crown), poise);
    assert_eq!(
        Kind::Positions.shown_row("Average", Names::Pendant),
        "Average"
    );
}

/// The window's position bands, the strip's track and the guided test's
/// words follow the choice; Crown's are as before.
#[test]
fn the_strip_and_a_tests_words_follow_the_choice() {
    assert_eq!(
        Position::relabel(Position::CrownUp.label(), Names::Pendant),
        "Pendant Up (PU)"
    );
    assert_eq!(
        Position::relabel(Position::CrownUp.label(), Names::Crown),
        Position::CrownUp.label()
    );
    assert_eq!(Position::relabel("Not Used", Names::HourDown), "Not Used");
    let mut test = crate::guided::Test::new();
    test.names = Names::HourUp;
    let first = (0..6).map(|i| test.step_name(i)).collect::<Vec<_>>();
    assert_eq!(
        first,
        ["Dial Up", "Dial Down", "9 Up", "6 Up", "3 Up", "12 Up"]
    );
    assert_eq!(test.step_code(2), "9H");
}

/// The lines under a table, written by core in Crown's labels, are drawn
/// in the names chosen: in Hour Down the largest beat error and a drop
/// note name "3 Down", and no "Crown" shows (Vernon on #1994).
#[test]
fn the_lines_under_a_table_follow_the_choice() {
    let ctx = themed();
    super::position::set_names(&ctx, Names::HourDown);
    let note = "Crown Down (CD, 9H), read from the drop, is left out.".to_string();
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            crate::guided::fact_lines(
                ui,
                (
                    Some("Largest beat error: 0.70 ms in Crown Down (CD, 9H)."),
                    [None, None],
                ),
                std::slice::from_ref(&note),
            );
        });
    });
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        texts.contains(&"Largest beat error: 0.70 ms in 3 Down.".to_string()),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"3 Down, read from the drop, is left out.".to_string()),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t.contains("Crown")), "{texts:?}");
}

/// The Compact Readings, the brush chip and a step's picture take their
/// code from the choice: in Hour Down 1H30 is "7:30 Down" everywhere.
#[test]
fn a_positions_code_in_hour_down_has_no_h() {
    for p in Position::TEN {
        let code = p.code_in(Names::HourDown);
        assert!(!code.contains('H'), "{p:?} {code}");
    }
    assert_eq!(Position::Up1h30.code_in(Names::HourDown), "7:30 Down");
}
