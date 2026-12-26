//! The Isochronism pane for a run-down turned through positions on a stand
//! (#3062 step A6): one Curve and one Walk for each position, from core's
//! [`isochronism_by_position`](timegrapher_core::steadiness::isochronism_by_position),
//! each position in a colour and a marker of its own, named in a key row
//! under the plot and never on it (#1507), all on one amplitude axis
//! shared by both views. Nothing compares the positions: the curves
//! together are the comparison (Norm 175). Nothing is computed here.

use super::{
    axes, axis_names, chart_plot, curve_bounds, dot_at, info_open, info_panel, key_row_h, name_row,
    note, room, shaped, walk_bounds, Frame, Span, View, GUTTER, GUTTER_PAD, HOVER_PX, THIN_ALPHA,
};
use crate::strength;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, RichText, Stroke};
use egui_plot::{Line, MarkerShape, PlotPoint, PlotTransform, Points};
use timegrapher_core::figure_text::{fixed_text, true_minus};
use timegrapher_core::steadiness::{AmplitudeBin, PositionIsochronism};
use timegrapher_core::steady_views::{
    iso_bin_hover, iso_position_hover, iso_position_info, iso_position_key, walk_off_scale,
    walk_thin_key, WalkDot, WalkView, ISO_BY_POSITION, ISO_POSITIONS_ABOUT, ISO_POSITIONS_NONE,
    ISO_POSITIONS_WALK, ISO_TITLE, ISO_WALK_BY_POSITION,
};

/// One position as the pane draws it: its name in the user's Position
/// Names, core's reading, and its walk as core's card draws it.
pub struct PositionRow<'a> {
    pub name: String,
    pub read: &'a PositionIsochronism,
    pub walk: Option<WalkView>,
}

/// Each position's marker, in the order positions were first measured:
/// with [`theme::position_series`], so no two positions look alike in
/// colour or shape, colour never alone (the ten named positions at most).
pub const MARKERS: [MarkerShape; 10] = [
    MarkerShape::Circle,
    MarkerShape::Square,
    MarkerShape::Diamond,
    MarkerShape::Up,
    MarkerShape::Down,
    MarkerShape::Cross,
    MarkerShape::Plus,
    MarkerShape::Asterisk,
    MarkerShape::Left,
    MarkerShape::Right,
];

/// The `i`th position's colour and marker.
fn style(ui: &egui::Ui, i: usize) -> (Color32, MarkerShape) {
    (theme::position_series(ui, i), MARKERS[i % MARKERS.len()])
}

/// Draw the pane for a cycled run-down's `rows`, in `view`.
pub fn ui(ui: &mut egui::Ui, rows: &[PositionRow<'_>], view: View) {
    let walking = view == View::Walk;
    title_line(ui, walking);
    let frame = Frame {
        amp: shared_amp(rows),
        gutter: gutter(ui, rows),
    };
    let paras = info_paras(rows, walking);
    theme::with_info(
        ui,
        info_open(ui.ctx()),
        egui::Id::new("isochronism info"),
        |ui, h| info_panel(ui, &paras, false, h),
        |ui| {
            if rows.is_empty() {
                return note(ui, ISO_POSITIONS_NONE);
            }
            let h = room(ui);
            match view {
                View::Curve => curves(ui, rows, h, frame),
                View::Walk => walks(ui, rows, h, frame),
            }
        },
    );
}

/// The title line: [`ISO_TITLE`] and what the view draws for each
/// position.
fn title_line(ui: &mut egui::Ui, walking: bool) {
    let pal = theme::pal(ui);
    let what = if walking {
        ISO_WALK_BY_POSITION
    } else {
        ISO_BY_POSITION
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(theme::caption(ISO_TITLE).color(pal.text));
        ui.label(
            RichText::new(format!("  ·  {what}"))
                .small()
                .color(pal.text),
        );
    });
}

/// "i": what the pane shows, then each position's visits and finding.
fn info_paras(rows: &[PositionRow<'_>], walking: bool) -> Vec<String> {
    let mut paras = vec![ISO_POSITIONS_ABOUT.to_string()];
    if walking {
        paras.push(ISO_POSITIONS_WALK.to_string());
    }
    paras.extend(rows.iter().map(|r| iso_position_info(&r.name, r.read)));
    paras
}

/// One amplitude range for every position's curve and walk.
fn shared_amp(rows: &[PositionRow<'_>]) -> Option<Span> {
    let spans = rows.iter().flat_map(|r| {
        let curve = r.read.curve.as_ref().ok().and_then(curve_bounds);
        let walk = r.walk.as_ref().map(|w| walk_bounds(w).0);
        curve.map(|c| c.0).into_iter().chain(walk)
    });
    union(spans)
}

/// The span covering every one of `spans`, none without one.
fn union(spans: impl Iterator<Item = Span>) -> Option<Span> {
    spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// The rate axis's width for either view: room for the widest label at
/// the round ends of every position's rate range, never under [`GUTTER`].
fn gutter(ui: &egui::Ui, rows: &[PositionRow<'_>]) -> f32 {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let width = |text: String| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(text, body.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    [curve_rates(rows), walk_rates(rows)]
        .into_iter()
        .flatten()
        .flat_map(|s| {
            let (lo, hi) = super::round_axis(s).0;
            [lo, hi]
        })
        .map(|v| width(true_minus(&fixed_text(v, 1))))
        .fold(GUTTER, |g, w| g.max(w + GUTTER_PAD))
}

/// The rate range every position's curve spans.
fn curve_rates(rows: &[PositionRow<'_>]) -> Option<Span> {
    union(rows.iter().filter_map(|r| {
        let c = r.read.curve.as_ref().ok()?;
        curve_bounds(c).map(|b| b.1)
    }))
}

/// The rate range every position's walk spans.
fn walk_rates(rows: &[PositionRow<'_>]) -> Option<Span> {
    union(
        rows.iter()
            .filter_map(|r| r.walk.as_ref().map(|w| walk_bounds(w).1)),
    )
}

/// Every position's curve on one plot: each bin's middle half and its
/// median, in the position's colour and marker.
fn curves(ui: &mut egui::Ui, rows: &[PositionRow<'_>], h: f32, frame: Frame) {
    let (Some(x), Some(y)) = (frame.amp, curve_rates(rows)) else {
        return key(ui, &entries(rows, false, Notes::default()));
    };
    let pal = theme::pal(ui);
    let (x, y, grid) = axes(x, y);
    let (head, foot) = (name_row(ui), name_row(ui));
    let keyed = entries(rows, false, Notes::default());
    let keys = key_lines(ui, &keyed);
    let (h, centre) = shaped(ui, h - head - foot - keys * key_row_h(ui), frame.gutter);
    ui.add_space(centre + head);
    let styles: Vec<_> = (0..rows.len()).map(|i| style(ui, i)).collect();
    let step_deg = rows
        .iter()
        .find_map(|r| r.read.curve.as_ref().ok().map(|c| c.bin_deg))
        .unwrap_or(timegrapher_core::steadiness::ISO_BIN_DEG);
    let resp =
        chart_plot("isochronism by position", &grid, (h, frame.gutter), x, y).show(ui, |p| {
            grid.draw(p, pal);
            let shift = shifts(rows.len(), step_deg, p.transform());
            for ((r, &(colour, shape)), dx) in rows.iter().zip(&styles).zip(shift) {
                if let Ok(c) = &r.read.curve {
                    curve_items(p, &c.bins, &r.name, (colour, shape), dx);
                }
            }
        });
    axis_names(ui, resp.response.rect, *resp.transform.frame());
    let at = ui
        .ctx()
        .pointer_hover_pos()
        .filter(|_| resp.response.hovered());
    let shift = shifts(rows.len(), step_deg, &resp.transform);
    if let Some((r, b)) = at.and_then(|at| nearest_bin(rows, &shift, &resp.transform, at)) {
        let text = iso_position_hover(&r.name, &iso_bin_hover(b));
        resp.response.on_hover_text_at_pointer(text);
    }
    ui.add_space(foot);
    key(ui, &keyed);
}

/// One position's bars and medians in its `(colour, marker)`, each set
/// `dx` degrees from its step's middle ([`shifts`]).
fn curve_items(
    p: &mut egui_plot::PlotUi,
    bins: &[AmplitudeBin],
    name: &str,
    (colour, shape): (Color32, MarkerShape),
    dx: f64,
) {
    for b in bins {
        let a = b.amplitude_deg + dx;
        p.line(
            Line::new(name, vec![[a, b.rate_q25], [a, b.rate_q75]])
                .color(colour)
                .width(strength::DATA_W),
        );
    }
    p.points(
        Points::new(
            name,
            bins.iter()
                .map(|b| [b.amplitude_deg + dx, b.rate_s_per_day])
                .collect::<Vec<_>>(),
        )
        .color(colour)
        .shape(shape)
        .filled(true)
        .radius(MARKER_R),
    );
}

/// How far apart the positions' marks in one step are drawn, points
/// (Hugh 181).
const SET_APART_PT: f32 = 5.0;
/// The most of a step's width the set-apart marks span, so none crosses
/// into the next step.
const SET_APART_SHARE: f32 = 0.6;

/// Each of `n` positions' offset within a step `step_pt` wide on screen,
/// points, in first-measured order: `(i − (n−1)/2) × gap`, the gap
/// [`SET_APART_PT`] or less, so the marks span at most
/// [`SET_APART_SHARE`] of the step (Hugh 181 on #3163).
fn set_apart(n: usize, step_pt: f32) -> Vec<f32> {
    let spaces = n.saturating_sub(1) as f32;
    let gap = if spaces > 0.0 {
        SET_APART_PT.min(SET_APART_SHARE * step_pt / spaces)
    } else {
        0.0
    };
    (0..n).map(|i| (i as f32 - spaces / 2.0) * gap).collect()
}

/// [`set_apart`] in degrees of amplitude on the plot `t`, for `n`
/// positions in steps of `step_deg`: worked out from the plot each frame,
/// so it holds at every width.
fn shifts(n: usize, step_deg: f64, t: &PlotTransform) -> Vec<f64> {
    let per_deg = t.dpos_dvalue_x();
    set_apart(n, (step_deg * per_deg) as f32)
        .into_iter()
        .map(|pt| f64::from(pt) / per_deg)
        .collect()
}

/// A position marker's radius on the plot, points.
const MARKER_R: f32 = 3.5;

/// The bin nearest the pointer `at` among every position's, where it is
/// drawn (each position `shift`ed, degrees), within [`HOVER_PX`], with
/// its position: its hover keeps the step's true amplitude.
fn nearest_bin<'r, 'a>(
    rows: &'r [PositionRow<'a>],
    shift: &[f64],
    t: &PlotTransform,
    at: Pos2,
) -> Option<(&'r PositionRow<'a>, &'a AmplitudeBin)> {
    rows.iter()
        .zip(shift)
        .filter_map(|(r, &dx)| Some((r, dx, r.read.curve.as_ref().ok()?)))
        .flat_map(|(r, dx, c)| c.bins.iter().map(move |b| (r, dx, b)))
        .map(|(r, dx, b)| {
            let p = t.position_from_point(&PlotPoint::new(b.amplitude_deg + dx, b.rate_s_per_day));
            (r, b, p.distance(at))
        })
        .filter(|&(_, _, d)| d <= HOVER_PX)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(r, b, _)| (r, b))
}

/// Every position's walk on one plot: a dot for each visit in the
/// position's colour and marker, its visits joined in order where core
/// joins them; a thin dot, and a step to or from it, faded.
fn walks(ui: &mut egui::Ui, rows: &[PositionRow<'_>], h: f32, frame: Frame) {
    let (Some(x), Some(y)) = (frame.amp, walk_rates(rows)) else {
        return key(ui, &entries(rows, true, walk_notes(rows, None)));
    };
    let pal = theme::pal(ui);
    let (x, y, grid) = axes(x, y);
    let (head, foot) = (name_row(ui), name_row(ui));
    let keyed = entries(rows, true, walk_notes(rows, Some((x, y))));
    let keys = key_lines(ui, &keyed);
    let (h, centre) = shaped(ui, h - head - foot - keys * key_row_h(ui), frame.gutter);
    ui.add_space(centre + head);
    let resp = chart_plot(
        "isochronism walk by position",
        &grid,
        (h, frame.gutter),
        x,
        y,
    )
    .show(ui, |p| grid.draw(p, pal));
    for (i, r) in rows.iter().enumerate() {
        if let Some(w) = &r.walk {
            paint_walk(ui, &resp.transform, w, style(ui, i));
        }
    }
    axis_names(ui, resp.response.rect, *resp.transform.frame());
    let at = ui
        .ctx()
        .pointer_hover_pos()
        .filter(|_| resp.response.hovered());
    if let Some((r, d)) = at.and_then(|at| nearest_dot(rows, &resp.transform, at)) {
        let text = iso_position_hover(&r.name, &true_minus(&d.hover));
        resp.response.on_hover_text_at_pointer(text);
    }
    ui.add_space(foot);
    key(ui, &keyed);
}

/// One position's walk: the steps between its joined visits, then its
/// dots, the thin ones first and faded, each stopped at the frame.
fn paint_walk(
    ui: &egui::Ui,
    t: &PlotTransform,
    w: &WalkView,
    (colour, shape): (Color32, MarkerShape),
) {
    let faint = |thin: bool| {
        if thin {
            colour.gamma_multiply(THIN_ALPHA)
        } else {
            colour
        }
    };
    let pos = |p: [f64; 2]| t.position_from_point(&PlotPoint::new(p[0], p[1]));
    let frame = *t.frame();
    let lines = ui.painter().with_clip_rect(frame);
    for pair in w.dots.windows(2).filter(|p| p[1].joined) {
        let thin = pair[0].thin || pair[1].thin;
        lines.line_segment(
            [pos(dot_at(&pair[0])), pos(dot_at(&pair[1]))],
            Stroke::new(strength::DATA_W, faint(thin)),
        );
    }
    let p = ui.painter().with_clip_rect(frame.expand(8.0));
    let mut order: Vec<_> = w.dots.iter().collect();
    order.sort_by_key(|d| !d.thin);
    for d in order {
        marker(&p, pos(dot_at(d)), shape, faint(d.thin));
    }
}

/// The dot nearest the pointer among every position's walk, within
/// [`HOVER_PX`], with its position.
fn nearest_dot<'r, 'a>(
    rows: &'r [PositionRow<'a>],
    t: &PlotTransform,
    at: Pos2,
) -> Option<(
    &'r PositionRow<'a>,
    &'r timegrapher_core::steady_views::WalkDot,
)> {
    rows.iter()
        .filter_map(|r| Some((r, r.walk.as_ref()?)))
        .flat_map(|(r, w)| w.dots.iter().map(move |d| (r, d)))
        .filter(|(_, d)| {
            t.frame()
                .contains(t.position_from_point(&PlotPoint::new(d.amplitude_deg, d.rate_s_per_day)))
        })
        .map(|(r, d)| {
            let p = t.position_from_point(&PlotPoint::new(d.amplitude_deg, d.rate_s_per_day));
            (r, d, p.distance(at))
        })
        .filter(|&(_, _, d)| d <= HOVER_PX)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(r, d, _)| (r, d))
}

/// A position's marker drawn at `at`, as the plot draws its points.
fn marker(p: &egui::Painter, at: Pos2, shape: MarkerShape, colour: Color32) {
    let r = MARKER_R;
    let stroke = Stroke::new(1.5_f32, colour);
    let v = |x: f32, y: f32| at + egui::vec2(x, y);
    match shape {
        MarkerShape::Circle => {
            p.circle_filled(at, r, colour);
        }
        MarkerShape::Square => {
            p.rect_filled(
                egui::Rect::from_center_size(at, egui::vec2(1.8 * r, 1.8 * r)),
                0.0,
                colour,
            );
        }
        MarkerShape::Diamond => {
            p.add(egui::Shape::convex_polygon(
                vec![v(0.0, -r), v(r, 0.0), v(0.0, r), v(-r, 0.0)],
                colour,
                Stroke::NONE,
            ));
        }
        MarkerShape::Up | MarkerShape::Down | MarkerShape::Left | MarkerShape::Right => {
            let pts = match shape {
                MarkerShape::Up => vec![v(0.0, -r), v(r, 0.8 * r), v(-r, 0.8 * r)],
                MarkerShape::Down => vec![v(0.0, r), v(-r, -0.8 * r), v(r, -0.8 * r)],
                MarkerShape::Left => vec![v(-r, 0.0), v(0.8 * r, -r), v(0.8 * r, r)],
                _ => vec![v(r, 0.0), v(-0.8 * r, r), v(-0.8 * r, -r)],
            };
            p.add(egui::Shape::convex_polygon(pts, colour, Stroke::NONE));
        }
        MarkerShape::Cross => {
            p.line_segment([v(-r, -r), v(r, r)], stroke);
            p.line_segment([v(-r, r), v(r, -r)], stroke);
        }
        MarkerShape::Plus => {
            p.line_segment([v(-r, 0.0), v(r, 0.0)], stroke);
            p.line_segment([v(0.0, -r), v(0.0, r)], stroke);
        }
        MarkerShape::Asterisk => {
            for deg in [0.0_f32, 60.0, 120.0] {
                let a = deg.to_radians();
                let d = egui::vec2(a.sin(), -a.cos()) * r;
                p.line_segment([at - d, at + d], stroke);
            }
        }
    }
}

/// What the Walk's key row adds after the positions, as the single walk
/// has them: what a faded dot means, and how many dots fall off the plot.
#[derive(Debug, Default, PartialEq)]
struct Notes {
    /// Core's [`walk_thin_key`], when any position has a thin dot.
    thin: Option<String>,
    /// Core's [`walk_off_scale`] over every position's dots.
    off: Option<String>,
}

/// The Walk's [`Notes`]: the thin key when any position's walk has one,
/// and, given the plot's axes `(x, y)`, its dots off them.
fn walk_notes(rows: &[PositionRow<'_>], axes: Option<(Span, Span)>) -> Notes {
    let walks = || rows.iter().filter_map(|r| r.walk.as_ref());
    let thin = walks()
        .find_map(|w| w.thin_key.as_ref())
        .map(|_| walk_thin_key());
    let off = axes.and_then(|(x, y)| {
        let dots: Vec<WalkDot> = walks().flat_map(|w| w.dots.iter().cloned()).collect();
        walk_off_scale(&dots, x, y)
    });
    Notes { thin, off }
}

/// One entry of the key row.
#[derive(Debug, PartialEq)]
enum Entry {
    /// The `i`th position's marker and words ([`iso_position_key`]).
    Position(usize, String),
    /// A full marker beside a faded one, then what a faded dot is.
    Thin(String),
    /// Words alone.
    Words(String),
}

impl Entry {
    fn text(&self) -> &str {
        match self {
            Entry::Position(_, t) | Entry::Thin(t) | Entry::Words(t) => t,
        }
    }

    /// The room drawn before its words, points.
    fn mark_w(&self) -> f32 {
        match self {
            Entry::Position(..) => KEY_MARK_W,
            Entry::Thin(_) => KEY_THIN_W,
            Entry::Words(_) => 0.0,
        }
    }
}

/// The key row's entries: each position's name, or that it has none yet
/// ([`iso_position_key`]), then the Walk's `notes`.
fn entries(rows: &[PositionRow<'_>], walking: bool, notes: Notes) -> Vec<Entry> {
    let mut out: Vec<Entry> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let drawn = if walking {
                r.walk.is_some()
            } else {
                r.read.curve.is_ok()
            };
            Entry::Position(i, iso_position_key(&r.name, drawn, walking))
        })
        .collect();
    out.extend(notes.thin.map(Entry::Thin));
    out.extend(notes.off.map(Entry::Words));
    out
}

/// The room before a key entry's words for its marker, points.
const KEY_MARK_W: f32 = 12.0;
/// The room before the thin key's words for its two markers, points.
const KEY_THIN_W: f32 = 22.0;
/// The gap between key entries, points.
const KEY_GAP: f32 = 14.0;

/// How wide each key entry is, its marker and its words together, points.
fn key_widths(ui: &egui::Ui, entries: &[Entry]) -> Vec<f32> {
    let font = egui::TextStyle::Small.resolve(ui.style());
    entries
        .iter()
        .map(|e| {
            let t = e.text().to_string();
            let w = ui.fonts_mut(|f| f.layout_no_wrap(t, font.clone(), Color32::WHITE).size().x);
            e.mark_w() + ui.spacing().item_spacing.x + w
        })
        .collect()
}

/// The room for a line of the key, points: the pane's width less one, for
/// what egui's rounding of each entry's place adds up to along a line.
fn key_room(ui: &egui::Ui) -> f32 {
    ui.available_width() - 1.0
}

/// How many lines the key row takes at the pane's width: never cut, it
/// wraps between entries.
fn key_lines(ui: &egui::Ui, entries: &[Entry]) -> f32 {
    lines_for(&key_widths(ui, entries), KEY_GAP, key_room(ui)) as f32
}

/// How many lines entries `widths` wide take in `room` ([`line_starts`]).
fn lines_for(widths: &[f32], gap: f32, room: f32) -> usize {
    let starts = line_starts(widths, gap, room);
    1 + starts.into_iter().filter(|&s| s).count()
}

/// Whether each of the entries `widths` wide starts a new line in `room`,
/// `gap` between them on a line, each whole on one line.
fn line_starts(widths: &[f32], gap: f32, room: f32) -> Vec<bool> {
    let mut x = 0.0;
    widths
        .iter()
        .map(|&w| {
            let new = x > 0.0 && x + gap + w > room;
            x = if new || x == 0.0 { w } else { x + gap + w };
            new
        })
        .collect()
}

/// The key row: each position's marker in its colour, then its name in
/// the text colour; then, in the Walk, a full marker beside a faded one
/// with what a faded dot is, and the dots off the plot; wrapping between
/// entries.
fn key(ui: &mut egui::Ui, entries: &[Entry]) {
    let starts = line_starts(&key_widths(ui, entries), KEY_GAP, key_room(ui));
    // A row for each line: one row left to wrap breaks a name at its
    // space (#4340).
    let mut from = 0;
    for to in 1..=entries.len() {
        if starts.get(to).copied().unwrap_or(true) {
            key_line(ui, &entries[from..to]);
            from = to;
        }
    }
}

/// One line of the key row.
fn key_line(ui: &mut egui::Ui, entries: &[Entry]) {
    let pal = theme::pal(ui);
    ui.horizontal_wrapped(|ui| {
        for (k, e) in entries.iter().enumerate() {
            if k > 0 {
                ui.add_space(KEY_GAP - ui.spacing().item_spacing.x);
            }
            if e.mark_w() > 0.0 {
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(e.mark_w(), 12.0), egui::Sense::hover());
                match e {
                    Entry::Position(i, _) => {
                        let (colour, shape) = style(ui, *i);
                        marker(ui.painter(), r.center(), shape, colour);
                    }
                    _ => {
                        let c = pal.text_secondary;
                        let at = |dx: f32| r.left_center() + egui::vec2(dx, 0.0);
                        marker(ui.painter(), at(MARKER_R), MarkerShape::Circle, c);
                        let faint = c.gamma_multiply(THIN_ALPHA);
                        marker(
                            ui.painter(),
                            at(e.mark_w() - MARKER_R),
                            MarkerShape::Circle,
                            faint,
                        );
                    }
                }
            }
            ui.label(RichText::new(e.text()).small().color(pal.text_secondary));
        }
    });
}

#[cfg(test)]
#[path = "isochronism_positions_tests.rs"]
mod tests;
