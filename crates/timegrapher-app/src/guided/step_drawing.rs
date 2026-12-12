//! The step drawing in a guided test's step panel (#2672, Hugh's spec
//! amendment, section 8): the watch as the watchmaker should see it for
//! the position under way, or, while the test waits to be turned, for the
//! next one, with an arrow for the move. The face seen, the hour at the
//! top, the crown's side and the move are core's
//! ([`timegrapher_core::pose`]); this only draws them, in a place of its
//! own at the panel's left that never moves.

use super::{Kind, Phase, Test};
use crate::app::Position;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use timegrapher_core::pose::{self, Turn};

/// The drawing's tile, a square this many points a side.
pub(crate) const SIZE: f32 = 72.0;
/// The room at the tile's top for the hour at the top, points.
const LABEL_H: f32 = 13.0;
/// How far the watch sits inside its square, points: room between the
/// case and the arrow round it (Walter on #2819).
pub(crate) const WATCH_INSET: f32 = 3.0;

/// What the drawing shows for `test` in `phase`: the position, and the
/// move into it while the test waits to be turned. `None` for the
/// Complication Test, which stays in one position.
pub(crate) fn shown(test: &Test, phase: Phase) -> Option<(Position, Option<Turn>)> {
    if test.kind == Kind::Complication {
        return None;
    }
    let here = test.position();
    // No arrow to or from typed angles: no hand turn reaches them, and
    // a picture of one would show another pose.
    let turn = |next: Position| {
        (!here.is_typed() && !next.is_typed())
            .then(|| pose::turn(here.core(), next.core()))
            .flatten()
    };
    match (phase, test.next_position()) {
        (Phase::Turn, Some(next)) => Some((next, turn(next))),
        // The stand turning it on from a position measured, as the user
        // would.
        (Phase::Moving, Some(next)) if test.stretches().len() > test.step => {
            Some((next, turn(next)))
        }
        _ => Some((here, None)),
    }
}

/// The tile, its hour at the top, the watch and any arrow, at the
/// cursor; `SIZE` points square. Returns the tile.
pub(crate) fn draw(ui: &mut egui::Ui, (p, turn): (Position, Option<Turn>)) -> Rect {
    let pal = theme::pal(ui);
    let (tile, _) = ui.allocate_exact_size(Vec2::splat(SIZE), egui::Sense::hover());
    let painter = ui.painter_at(tile);
    painter.rect_filled(tile, 6.0, pal.card);
    let seen = pose::pose(p.core());
    // The hour at the top, or in Hour Down the position's own name, which
    // has no H (#1994).
    let names = crate::app::position::names(ui.ctx());
    // Typed angles have no picture: their name over the whole tile,
    // centred, folding onto as many lines as it needs (Hugh 180; Add
    // Angles keeps a name to core's `NAME_MAX_CHARS` characters).
    if p.is_typed() {
        let mut job = egui::text::LayoutJob::simple(
            p.name_in(names).to_string(),
            theme::semibold(10.5),
            pal.positions,
            SIZE - 2.0 * WATCH_INSET,
        );
        job.halign = egui::Align::Center;
        let name = painter.layout_job(job);
        let at = Pos2::new(tile.center().x, tile.center().y - name.size().y / 2.0);
        painter.galley(at, name, pal.positions);
        return tile;
    }
    let tag = match names {
        crate::app::position::Names::HourDown => seen.top_code.map(|_| p.code_in(names)),
        _ => seen.top_code,
    };
    if let Some(code) = tag {
        painter.text(
            Pos2::new(tile.center().x, tile.top() + 2.0),
            egui::Align2::CENTER_TOP,
            code,
            theme::semibold(10.5),
            pal.positions,
        );
    }
    let watch = watch_rect(tile);
    // Typed angles have no such picture: the step's words give them.
    if let Some(lying) = p.lying() {
        crate::icons::watch(
            &painter,
            watch.shrink(WATCH_INSET),
            lying,
            pal.positions,
            pal.text,
            pal.card,
        );
    }
    if let Some(t) = turn {
        arrow(&painter, watch, seen.crown_deg, t, pal.accent);
    }
    tile
}

/// The square the watch is drawn in: under the hour at the top.
pub(crate) fn watch_rect(tile: Rect) -> Rect {
    let side = SIZE - LABEL_H - 2.0;
    Rect::from_center_size(
        Pos2::new(tile.center().x, tile.top() + LABEL_H + 1.0 + side / 2.0),
        Vec2::splat(side),
    )
}

/// The point at `deg` clockwise from the top of `r`'s centre, `frac` of
/// its half side out.
fn round(r: Rect, deg: f32, frac: f32) -> Pos2 {
    let a = (deg - 90.0).to_radians();
    r.center() + Vec2::new(a.cos(), a.sin()) * (frac * r.width() / 2.0)
}

/// The move into this position, round the watch in `r`: a turn in its
/// own plane as an arc that far round, on the side away from the crown at
/// `crown_deg`, its head the way it turned; over, up or flat as a half
/// loop up the left side.
fn arrow(painter: &egui::Painter, r: Rect, crown_deg: f64, turn: Turn, ink: Color32) {
    let w = 1.6_f32;
    let (points, head_dir): (Vec<Pos2>, Vec2) = match turn {
        Turn::Rotate { deg } => {
            let sweep = deg as f32;
            let mid = crown_deg as f32 + 180.0;
            let (a0, a1) = (mid - sweep / 2.0, mid + sweep / 2.0);
            let n = 16;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| round(r, a0 + (a1 - a0) * i as f32 / n as f32, 0.96))
                .collect();
            let dir = pts[n] - pts[n - 1];
            (pts, dir)
        }
        Turn::TurnOver | Turn::StandUp | Turn::LayFlat => {
            let (top, bottom) = (r.top() + 0.2 * r.height(), r.bottom() - 0.15 * r.height());
            let n = 16;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / n as f32;
                    Pos2::new(
                        r.left() + 0.06 * r.width() - 0.1 * r.width() * a.sin(),
                        bottom + (top - bottom) * (1.0 - a.cos()) / 2.0,
                    )
                })
                .collect();
            let dir = pts[n] - pts[n - 1];
            (pts, dir)
        }
    };
    let tip = *points.last().unwrap_or(&r.center());
    painter.add(Shape::line(points, Stroke::new(w, ink)));
    let d = head_dir.normalized();
    let side = Vec2::new(-d.y, d.x);
    let len = 5.0;
    painter.add(Shape::convex_polygon(
        vec![
            tip + d * 1.5,
            tip - d * len + side * len * 0.6,
            tip - d * len - side * len * 0.6,
        ],
        ink,
        Stroke::NONE,
    ));
}

#[cfg(test)]
#[path = "step_drawing_tests.rs"]
mod tests;
