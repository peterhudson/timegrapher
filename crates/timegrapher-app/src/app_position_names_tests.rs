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

/// In Hour Down the card's ten buttons read 9 Down … 4:30 Down, its name
/// "Dial Up" with "DU" and no crown code. The buttons keep their normal
/// size and wrap to more rows instead (Hugh 197 on #3254): DU, DD, 9 Down
/// over 3 Down, 12 Down, 6 Down, and the 45° stops two to a row; every
/// code is at the buttons' size, whole, clear of the next on its row, and
/// no row is wider than the card, at 2560 and at the narrowest window
/// that has buttons.
#[test]
fn the_card_names_positions_as_chosen_and_each_code_fits() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.position_names = Names::HourDown;
    app.bench.test.ten_positions = true;
    let rows: [&[&str]; 4] = [
        &["DU", "DD", "9 Down"],
        &["3 Down", "12 Down", "6 Down"],
        &["7:30 Down", "10:30 Down"],
        &["1:30 Down", "4:30 Down"],
    ];
    // The narrowest of the_position_buttons_keep_their_size's widths with
    // buttons, and the design width.
    for w in [1610.0, 2560.0] {
        let found = sized(&mut app, &ctx, w);
        let title = found
            .iter()
            .find(|(t, _, _)| t == "Current Position")
            .map(|(_, r, _)| *r)
            .unwrap_or_else(|| panic!("the card's title: {found:?}"));
        let card_left = title.left() - f32::from(theme::CARD_PADDING);
        let card_right = card_left + super::POSITION_W;
        // A code shows on its button, the lowest of its kind in the card's
        // column: a name above can read the same, and the chart beside the
        // card has its own lanes.
        let button = |code: &str| {
            found
                .iter()
                .filter(|(t, r, _)| {
                    t == code && r.center().x < card_right + super::POSITION_W / 2.0
                })
                .max_by(|a, b| a.1.center().y.total_cmp(&b.1.center().y))
                .map(|(_, r, pt)| (*r, *pt))
                .unwrap_or_else(|| panic!("{code} at {w}: {found:?}"))
        };
        let mut row_y = Vec::new();
        for row in rows {
            let y = button(row[0]).0.center().y;
            for code in row {
                let (r, pt) = button(code);
                assert_eq!(pt, super::listen_card::POSITION_CODE_PT, "{code} at {w}");
                assert!((r.center().y - y).abs() < 1.0, "{row:?} on one row at {w}");
                assert!(
                    r.left() >= card_left && r.right() <= card_right,
                    "{code} inside the card at {w}: {r:?}, {card_left}..{card_right}"
                );
            }
            for pair in row.windows(2) {
                let (a, b) = (button(pair[0]).0, button(pair[1]).0);
                assert!(b.left() - a.right() >= 8.0, "{pair:?} clear: {a:?} {b:?}");
            }
            row_y.push(y);
        }
        assert!(row_y.windows(2).all(|p| p[1] > p[0] + 10.0), "{row_y:?}");
        assert!(found.iter().any(|(t, _, _)| t == "Dial Up"), "{found:?}");
        for crown in ["CU", "CD", "CL", "CR", "DU · CH", "1H30"] {
            assert!(
                !found.iter().any(|(t, _, _)| t == crown),
                "{crown} in Hour Down: {found:?}"
            );
        }
    }
}

/// In Hour Down at 2560 the six-button card is taller than a readings
/// card by its wrapped row, so the rows don't run up into the name above
/// them (Vernon 346 on #3254).
#[test]
fn the_card_grows_by_its_wrapped_row() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.position_names = Names::HourDown;
    let found = sized(&mut app, &ctx, 2560.0);
    assert_eq!(
        app.readings_card_h(&ctx),
        theme::READINGS_CARD_H + theme::CONTROL_H + super::listen_card::POSITION_TEN_GAP
    );
    let at = |t: &str| {
        found
            .iter()
            .filter(|(x, _, _)| x == t)
            .map(|(_, r, _)| *r)
            .max_by(|a, b| a.center().y.total_cmp(&b.center().y))
            .unwrap_or_else(|| panic!("{t}: {found:?}"))
    };
    let (name, top_row) = (at("Dial Up"), at("9 Down"));
    assert!(name.bottom() < top_row.top(), "{name:?} over {top_row:?}");
}

/// The strip's track as the app builds it names a stretch by its label and
/// tags it by core's tag: "9" for 9 Down (Vernon 346 on #3254).
#[test]
fn the_strip_track_is_tagged_by_the_hour_alone() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.position_names = Names::HourDown;
    app.bench.take.position = Position::CrownUp;
    let (track, _) = app.strip_tracks();
    assert_eq!((track[0].2, track[0].3), ("9 Down", "9"));
}

/// The texts one frame of the whole window draws at `w` × 800, each with
/// where it is drawn and the size it is set at, points.
fn sized(app: &mut TimegrapherApp, ctx: &egui::Context, w: f32) -> Vec<(String, egui::Rect, f32)> {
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
                let pt = t
                    .galley
                    .job
                    .sections
                    .first()
                    .map_or(0.0, |s| s.format.font_id.size);
                found.push((t.galley.text().to_string(), t.visual_bounding_rect(), pt));
            }
        }
    }
    found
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
