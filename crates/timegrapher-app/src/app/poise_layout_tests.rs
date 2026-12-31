//! The Dynamic Poise pane laid out as Hugh 129's spec on #2967 asks:
//! the words over the pictures on one left edge, the headline level with
//! the table's header, one caption line, the Dial and the Balance at one
//! size on one centre line, the balance's controls in the toolbar and
//! none under its drawing, and the stop worked on lit on the Dial.

use super::poise_balance::{balance_tools, BalanceIn};
use super::tests::three_stops;
use super::*;
use timegrapher_core::poise_balance::{Balance, Kind};
use timegrapher_core::session::{Position as Core, Reading};

/// Eight upright stops of a wave 20 s/d each way, fastest with 3H at
/// the top, at 270°: core names a heavy spot.
fn eight() -> Vec<Reading> {
    eight_fastest(90.0)
}

/// [`eight`], fastest at `top`, degrees round from 12H.
fn eight_fastest(top: f64) -> Vec<Reading> {
    let one = three_stops().remove(0);
    Core::UPRIGHT
        .iter()
        .map(|&position| {
            let a = position.top_deg().unwrap_or_default();
            let mut r = one.clone();
            r.position = position;
            r.measurement.rate_s_per_day = Some(5.0 + 20.0 * (a - top).to_radians().cos());
            r
        })
        .collect()
}

fn balance(kind: Kind) -> BalanceIn {
    let mut b = Balance::new(kind);
    if kind.has_screws() {
        b.set_count(6).expect("six screws");
    }
    BalanceIn {
        balance: Some(b),
        from_calibre: None,
        correction: None,
        trial: None,
        can_trial: Err("Keep the test first".into()),
    }
}

/// One frame's shapes of `poise_body` in a pane `size`, the views `view`
/// on, the kept take `kept`, its balance `input`, and the stop `now`
/// worked on.
fn body(
    size: Vec2,
    view: [bool; 3],
    kept: &[Reading],
    input: Option<&BalanceIn>,
    now: Option<Core>,
) -> Vec<egui::Shape> {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let mut shapes = Vec::new();
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            crate::position_lanes::set_now(ctx, now);
            egui::CentralPanel::default().show(ctx, |ui| {
                poise_body(
                    ui,
                    (None, None, None),
                    (Some(kept), &[], true),
                    None,
                    (view, false, input),
                    ((20.0, 60.0), None, false),
                );
            });
        });
        shapes = out.shapes.into_iter().map(|c| c.shape).collect();
    }
    shapes
}

fn texts(shapes: &[egui::Shape]) -> Vec<(String, egui::Rect, egui::Color32)> {
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
                t.fallback_color,
            )),
            _ => None,
        })
        .collect()
}

fn at(texts: &[(String, egui::Rect, egui::Color32)], starts: &str) -> egui::Rect {
    texts
        .iter()
        .find(|t| t.0.starts_with(starts))
        .unwrap_or_else(|| {
            panic!(
                "{starts} in {:?}",
                texts.iter().map(|t| &t.0).collect::<Vec<_>>()
            )
        })
        .1
}

/// The bezels drawn: circles filled with the window's colour, each
/// centre and radius.
fn bezels(shapes: &[egui::Shape]) -> Vec<(egui::Pos2, f32)> {
    let window = [false, true].map(|d| theme::palette(d).window);
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Circle(c) if window.contains(&c.fill) && c.stroke.width > 0.0 => {
                Some((c.center, c.radius))
            }
            _ => None,
        })
        .collect()
}

const WIDE: Vec2 = Vec2::new(2400.0, 1300.0);

/// Wherever the fitted wave is fastest, the Plot's key covers none of it
/// (#3908): it sat over the top of one fastest near 10H30.
#[test]
fn the_plots_key_covers_none_of_the_wave() {
    for top in (0..16).map(|i| f64::from(i) * 22.5) {
        for size in [Vec2::new(1400.0, 900.0), Vec2::new(1000.0, 620.0)] {
            let shapes = body(size, [true, false, false], &eight_fastest(top), None, None);
            let t = texts(&shapes);
            let key = at(&t, "Upright positions (8)").union(at(&t, "Fitted wave"));
            // Its dot and line too, left of its words.
            let key = key.with_min_x(key.left() - 20.0);
            let wave = (shapes.iter())
                .filter_map(|s| match s {
                    egui::Shape::Path(p) => Some(&p.points),
                    _ => None,
                })
                .max_by_key(|p| p.len())
                .expect("the wave");
            assert!(wave.len() > 50, "{} points", wave.len());
            let under = wave.iter().find(|p| key.contains(**p));
            assert_eq!(under, None, "fastest at {top}, {size:?}, key {key:?}");
            // And stays between the plot's own sides.
            let (left, right) = (wave[0].x, wave[wave.len() - 1].x);
            assert!(
                left < key.left() && key.right() < right,
                "fastest at {top}, {size:?}, key {key:?} in {left} to {right}"
            );
        }
    }
}

/// The headline, the facts row and the pictures' captions: one left edge
/// for the words, their top level with the table's header, the captions
/// on one line, each centred over its picture.
#[test]
fn the_words_share_one_edge_and_the_captions_one_line() {
    let kept = eight();
    let fit = guided::poise_fit(&kept).expect("a fit");
    let input = balance(Kind::PlainRim);
    let shapes = body(WIDE, [false, true, true], &kept, Some(&input), None);
    let t = texts(&shapes);
    let head = at(&t, &screen(&fit.short_text));
    let heavy = at(&t, "Heavy spot");
    assert!(
        (head.left() - heavy.left()).abs() < 0.5,
        "{head:?} {heavy:?}"
    );
    assert!(heavy.top() > head.bottom(), "under the headline");
    let header = at(&t, "Rate");
    assert!(
        (head.top() - header.top()).abs() < 0.5,
        "{head:?} {header:?}"
    );
    let (dial, back) = (at(&t, DIAL_KEY), at(&t, poise_balance::TITLE));
    assert!(
        (dial.center().y - back.center().y).abs() < 0.5,
        "{dial:?} {back:?}"
    );
    assert!(dial.top() > heavy.bottom(), "under the words");
    let cases = bezels(&shapes);
    assert_eq!(cases.len(), 2, "{cases:?}");
    for (caption, (centre, _)) in [dial, back].iter().zip(&cases) {
        assert!(
            (caption.center().x - centre.x).abs() < 1.0,
            "{caption:?} {centre:?}"
        );
    }
    // Nothing else of the pictures says "No heavy spot named".
    assert!(!t.iter().any(|x| x.0.contains("No heavy spot named")));
}

/// Side by side, and one over the other on a narrow pane, the Dial's
/// case and the Balance's are one size, and side by side on one centre
/// line.
#[test]
fn the_dial_and_the_balance_are_drawn_at_one_size() {
    let kept = eight();
    let input = balance(Kind::Screws);
    for (size, side) in [(WIDE, true), (Vec2::new(1000.0, 900.0), false)] {
        let shapes = body(size, [false, true, true], &kept, Some(&input), None);
        let cases = bezels(&shapes);
        assert_eq!(cases.len(), 2, "{size:?}: {cases:?}");
        let [(a, ra), (b, rb)] = [cases[0], cases[1]];
        assert!((ra - rb).abs() < 0.01, "{size:?}: {ra} {rb}");
        if side {
            assert!((a.y - b.y).abs() < 0.5, "{a:?} {b:?}");
        } else {
            assert!((a.x - b.x).abs() < 0.5, "stacked: {a:?} {b:?}");
        }
    }
}

/// With no heavy spot named, the balance drawing says nothing of it: the
/// Heavy spot row does (Hugh 129 on #2967, one fact, one place).
#[test]
fn the_balance_never_repeats_that_no_heavy_spot_is_named() {
    let kept = three_stops();
    let input = balance(Kind::Screws);
    let shapes = body(WIDE, [false, false, true], &kept, Some(&input), None);
    let t = texts(&shapes);
    assert!(
        !t.iter().any(|x| x.0.contains("No heavy spot named")),
        "{t:?}"
    );
    assert!(t.iter().any(|x| x.0 == poise_balance::TITLE));
}

/// Nothing of the balance's controls is drawn in the pane's body: they
/// are the toolbar's.
#[test]
fn nothing_is_drawn_under_the_balance() {
    let kept = eight();
    let input = balance(Kind::Screws);
    let shapes = body(WIDE, [true, true, true], &kept, Some(&input), None);
    let t = texts(&shapes);
    for w in ["Screws", "Screw Count", "Record Trial…", "Plain Rim"] {
        assert!(!t.iter().any(|x| x.0 == w), "{w} in the body");
    }
}

/// The toolbar's balance controls: Balance, then the count for a kind
/// with screws, then Record Trial…; none without a watch's balance.
#[test]
fn the_toolbar_holds_the_balance_then_record_trial() {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let drawn = |input: &BalanceIn| {
        let mut t = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| balance_tools(ui, input));
                });
            });
            t = texts(&out.shapes.into_iter().map(|c| c.shape).collect::<Vec<_>>());
        }
        t
    };
    let plain = drawn(&balance(Kind::PlainRim));
    let x = |t: &[(String, egui::Rect, egui::Color32)], w: &str| at(t, w).left();
    assert!(x(&plain, "Balance") < x(&plain, "Plain Rim"));
    assert!(x(&plain, "Plain Rim") < x(&plain, "Record Trial…"));
    assert!(!plain.iter().any(|t| t.0 == "Screw Count"));
    let screws = drawn(&balance(Kind::Screws));
    assert!(x(&screws, "Balance") < x(&screws, "Screw Count"));
    assert!(x(&screws, "Screw Count") < x(&screws, "Record Trial…"));
    let none = drawn(&BalanceIn {
        balance: None,
        ..balance(Kind::PlainRim)
    });
    assert!(none.is_empty(), "{none:?}");
}

/// The stop worked on has its hour name lit on the Dial: on the teal, in
/// the teal's text colour, and no other.
#[test]
fn the_dials_lit_hour_follows_the_stop_worked_on() {
    let kept = eight();
    let teals = [false, true].map(|d| theme::palette(d).positions);
    for stop in [Core::UPRIGHT[0], Core::UPRIGHT[3]] {
        let shapes = body(WIDE, [false, true, false], &kept, None, Some(stop));
        let lit: Vec<String> = texts(&shapes)
            .into_iter()
            .filter(|t| t.2 == ON_TEAL)
            .map(|t| t.0)
            .collect();
        let name = poise::hour_code(stop.top_deg().expect("upright")).to_string();
        assert_eq!(lit, vec![name.clone()], "{stop:?}");
        let teal = shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Rect(r) if teals.contains(&r.fill)))
            .count();
        assert_eq!(teal, 1, "{name}");
    }
    let shapes = body(WIDE, [false, true, false], &kept, None, None);
    assert!(!texts(&shapes).iter().any(|t| t.2 == ON_TEAL));
}

/// A lit hour name's teal box keeps clear of the watch case, the crown
/// above all, on narrow panes as on wide (Walter 171 on #2984): no edge
/// of any case outline runs into the box.
#[test]
fn the_lit_hour_keeps_clear_of_the_case() {
    let kept = eight();
    let teals = [false, true].map(|d| theme::palette(d).positions);
    for size in [Vec2::new(1000.0, 700.0), Vec2::new(800.0, 700.0), WIDE] {
        for stop in Core::UPRIGHT {
            let shapes = body(size, [false, true, false], &kept, None, Some(stop));
            let lit = shapes
                .iter()
                .find_map(|s| match s {
                    egui::Shape::Rect(r) if teals.contains(&r.fill) => Some(r.rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{size:?} {stop:?}: nothing lit"));
            for s in &shapes {
                let egui::Shape::Path(p) = s else { continue };
                if !p.closed {
                    continue;
                }
                let n = p.points.len();
                for i in 0..n {
                    let (a, b) = (p.points[i], p.points[(i + 1) % n]);
                    for k in 0..=20 {
                        let q = a + (b - a) * (k as f32 / 20.0);
                        assert!(
                            !lit.contains(q),
                            "{size:?} {stop:?}: the lit box {lit:?} meets the case at {q:?}"
                        );
                    }
                }
            }
        }
    }
}

/// The stop worked on has its hour label lit under the Plot, as on the
/// Dial: a teal box, its words in the teal's text colour, no other label
/// lit; 12H at both ends of the plot (Vernon 208 on #2984).
#[test]
fn the_plots_lit_hour_follows_the_stop_worked_on() {
    let kept = eight();
    let teals = [false, true].map(|d| theme::palette(d).positions);
    for stop in [Core::UPRIGHT[1], Core::UPRIGHT[6]] {
        let shapes = body(WIDE, [true, false, false], &kept, None, Some(stop));
        let lit: Vec<String> = texts(&shapes)
            .into_iter()
            .filter(|t| t.2 == ON_TEAL)
            .map(|t| t.0)
            .collect();
        let name = poise::hour_code(stop.top_deg().expect("upright")).to_string();
        // 12H is at both ends of the plot, so lit at both.
        let ends = if name == "12H" { 2 } else { 1 };
        assert_eq!(lit, vec![name.clone(); ends], "{stop:?}");
        let teal = shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Rect(r) if teals.contains(&r.fill)))
            .count();
        assert_eq!(teal, ends, "{name}");
    }
    let shapes = body(WIDE, [true, false, false], &kept, None, None);
    assert!(!texts(&shapes).iter().any(|t| t.2 == ON_TEAL));
}

/// With two tests the table has two header rows: the wash is on the row
/// of the stop worked on, not the one over it (Vernon 208 on #2984).
#[test]
fn the_compare_tables_wash_is_on_the_stops_row() {
    let kept = eight();
    let wash = [false, true].map(|d| crate::position_lanes::wash(theme::palette(d)));
    let names = super::super::position::Names::default();
    for stop in [Core::UPRIGHT[0], Core::UPRIGHT[3], Core::UPRIGHT[7]] {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1400.0, 900.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(raw, |ctx| {
                crate::position_lanes::set_now(ctx, Some(stop));
                egui::CentralPanel::default().show(ctx, |ui| {
                    poise_compare::compare_table(ui, [&kept, &kept]);
                });
            });
            shapes = out.shapes.into_iter().map(|c| c.shape).collect();
        }
        let washes: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if wash.contains(&r.fill) => Some(r.rect),
                _ => None,
            })
            .collect();
        assert_eq!(washes.len(), 1, "{stop:?}: {washes:?}");
        let row = guided::Kind::Poise.shown_row(&guided::Kind::Poise.row_label(stop), names);
        let t = texts(&shapes);
        let label = at(&t, &row);
        assert!(
            washes[0].contains(label.center()),
            "{row}: {washes:?} {label:?}"
        );
    }
}

/// Record Trial…, a button of words alone: its text and the button's
/// padding wide, with no room kept for an icon (Vernon 208 on #2984).
#[test]
fn a_words_button_keeps_no_room_for_an_icon() {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let controls = [false, true].map(|d| theme::palette(d).control);
    let mut shapes = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| theme::tool_words_button(ui, "Record Trial…", "hint", None));
            });
        });
        shapes = out.shapes.into_iter().map(|c| c.shape).collect::<Vec<_>>();
    }
    let t = texts(&shapes);
    let words = at(&t, "Record Trial…");
    let button = shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Rect(r)
                if controls.contains(&r.fill) && r.rect.contains(words.center()) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("the button");
    assert!(
        (words.left() - button.left() - 8.0).abs() < 0.5,
        "{words:?} {button:?}"
    );
    assert!(
        (button.right() - words.right() - 8.0).abs() < 0.5,
        "{words:?} {button:?}"
    );
}

/// The pictures stay put when a fit comes and the Heavy spot row with
/// it: the row's room is kept from the start (Vernon 208 on #2984).
#[test]
fn the_pictures_stay_put_when_the_heavy_spot_row_comes() {
    let before = body(WIDE, [false, true, false], &three_stops(), None, None);
    let after = body(WIDE, [false, true, false], &eight(), None, None);
    let top = |s: &[egui::Shape]| at(&texts(s), DIAL_KEY).top();
    assert!(!texts(&before).iter().any(|t| t.0 == "Heavy spot"));
    assert!(texts(&after).iter().any(|t| t.0 == "Heavy spot"));
    assert!(
        (top(&before) - top(&after)).abs() < 0.5,
        "{} {}",
        top(&before),
        top(&after)
    );
}

/// One stop's figures are no average beside the other test's either
/// (#3598).
#[test]
fn the_compare_table_averages_no_single_stop() {
    let kept = eight();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let row = |n: usize| {
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    poise_compare::compare_table(ui, [&kept[..n], &kept[..n]]);
                });
            });
            shapes = out.shapes.into_iter().map(|c| c.shape).collect();
        }
        let t = texts(&shapes);
        let y = at(&t, poise_picture::AVERAGE).center().y;
        let on = t.iter().filter(|t| (t.1.center().y - y).abs() < 1.0);
        on.filter(|t| t.0.chars().any(|c| c.is_ascii_digit()))
            .count()
    };
    assert_eq!([row(1), row(2)], [0, 4]);
}

/// Two tests compared list their stops round the dial, as one test's
/// table does, not in the order run (#4359).
#[test]
fn the_compare_tables_rows_go_round_the_dial() {
    let kept = eight();
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            poise_compare::compare_table(ui, [&kept, &kept]);
        });
    });
    let shapes: Vec<_> = out.shapes.into_iter().map(|c| c.shape).collect();
    let t = texts(&shapes);
    let rows = guided::Kind::Poise.rows().iter();
    let labels = rows.map(|p| guided::Kind::Poise.row_label(p.core()));
    let y: Vec<f32> = labels.map(|l| at(&t, &l).center().y).collect();
    assert!(y.is_sorted_by(|a, b| a < b), "{y:?}");
}
