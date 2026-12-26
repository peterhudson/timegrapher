//! Names on the lines a plot marks (a Profile's edges, a calibre's
//! wheels): where each name goes and how it is drawn, by one set of rules
//! for every plot. Names sit in a lane outside the plot, on the side the
//! lines come from, each centred on its line; a name that would touch
//! another goes a row out, sliding along with a leader where that row is
//! taken. On a short plot they go inside, along its top. Strong names (a
//! wheel, an edge) are placed first, faint ones (a wheel's ×2, a reference
//! period) after. This is layout, not a value worked out from the sound,
//! so it lives in the app.

use crate::theme;
use eframe::egui::{self, Color32};
use std::sync::Arc;

/// One row of names in a lane, points tall.
pub const ROW_H: f32 = timegrapher_core::chart_scale::NAME_ROW_H as f32;
/// The pitch of a lane's second row: a row and the clear space kept
/// between two names, so a name a row out never reads as part of the name
/// under it (#1764).
pub const ROW_OUT: f32 = timegrapher_core::chart_scale::NAME_ROW_OUT as f32;
/// A lane of names at its fullest: two rows.
pub const LANE: f32 = ROW_H + ROW_OUT;
/// The short gap between the plot and its nearest row of names, so each
/// line or leader shows outside the plot before it reaches its name.
pub const LANE_GAP: f32 = timegrapher_core::chart_scale::NAME_LANE_GAP as f32;
/// The room kept between two names in a row: a word space and more, so
/// two names side by side never read as one phrase.
pub const NAME_GAP: f32 = timegrapher_core::chart_scale::NAME_GAP as f32;
/// How far an overlap must start or end before a name changes row, or a
/// plot's height passes a limit before its names move, so they don't hop
/// between frames.
pub const HYSTERESIS: f32 = timegrapher_core::chart_scale::NAME_HYSTERESIS as f32;
/// A plot shorter than this takes its names inside, along its top.
pub const SHORT_PLOT: f32 = 100.0;
/// Inside a short plot, the row of names' gap below the plot's top.
pub const INSIDE_TOP: f32 = 4.0;
/// The names' type size.
pub(crate) const NAME_SIZE: f32 = 11.5;
/// From one line of a name to the next, where a name is broken a word to
/// a line.
const NAME_LINE_H: f32 = timegrapher_core::chart_scale::NAME_LINE_H as f32;

/// How strongly a line is named: a wheel or an edge is strong, a wheel's
/// ×2 or a reference period faint. Strong names are placed first, and are
/// semibold in the text colour; faint ones regular in the secondary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    Strong,
    Faint,
}

/// The order names are placed in: core's
/// ([`timegrapher_core::chart_scale::lane_order`]).
fn order(names: &[(f32, f32, Rank)]) -> Vec<usize> {
    timegrapher_core::chart_scale::lane_order(&core_names(names))
}

/// Names as core's lane rules take them: centre, width, whether faint.
fn core_names(names: &[(f32, f32, Rank)]) -> Vec<(f64, f64, bool)> {
    names
        .iter()
        .map(|&(x, w, r)| (f64::from(x), f64::from(w), r == Rank::Faint))
        .collect()
}

/// Where each name in a lane goes: `names` are each one's centre (its
/// line's x), width and rank; `was` is the row each was in last frame.
/// Each name is centred on its line, kept within `left..right`, and goes
/// one row further out where it would come within [`NAME_GAP`] of a name
/// already in the first row; where the second row is taken there too, it
/// slides right of the name there (drawn with an angled leader). Returns
/// each name's left edge and row, in the order given.
pub fn place(names: &[(f32, f32, Rank)], left: f32, right: f32, was: &[u8]) -> Vec<(f32, u8)> {
    // Core's rule, which the CLI's report draws by too.
    let names = core_names(names);
    timegrapher_core::chart_scale::lane_place(&names, f64::from(left), f64::from(right), was)
        .into_iter()
        .map(|(a, row)| (a as f32, row))
        .collect()
}

/// Where the names in a lane of one row go: `names` are each one's centre
/// (its line's x), width and rank. Each is centred on its line within
/// `left..right`; one that would come within [`NAME_GAP`] of a name
/// already placed slides along past it (drawn with an angled leader), to
/// the right where there is room, else to the left. Each name's left
/// edge, in the order given.
pub fn place_row(names: &[(f32, f32, Rank)], left: f32, right: f32) -> Vec<f32> {
    // Core's rule, which the CLI's report draws by too.
    let names = core_names(names);
    timegrapher_core::chart_scale::lane_place_row(&names, f64::from(left), f64::from(right))
        .into_iter()
        .map(|a| a as f32)
        .collect()
}

/// Where the names go inside a short plot, one row along its top: `names`
/// are each one's line x, width and rank. Each is centred on its line
/// within the plot; one that would touch the facts box (the span of x
/// `facts`) starts or ends at its line instead, on the side away from the
/// box, or isn't named if its line is under the box; one that would come
/// within [`NAME_GAP`] of a name already placed isn't named (its line's
/// hover names it). Where the trace crosses its row there (`clear` says
/// whether a span of x is clear of it), it ends at its line on the left,
/// else starts at it on the right, whichever is clear; with neither, it
/// isn't named rather than sit on the trace. A name beside its line never
/// covers another line, where it would read as that line's name. Each
/// name's left edge, or none, in the order given.
pub fn inside(
    names: &[(f32, f32, Rank)],
    left: f32,
    right: f32,
    facts: (f32, f32),
    clear: &dyn Fn(f32, f32) -> bool,
) -> Vec<Option<f32>> {
    let mut placed: Vec<(f32, f32)> = Vec::new();
    let near = |placed: &[(f32, f32)], a: f32, w: f32| {
        placed
            .iter()
            .any(|&(s, e)| a - 3.0 < e + NAME_GAP && a + w + 3.0 + NAME_GAP > s)
    };
    let on_facts = |a: f32, w: f32| a + w + 3.0 > facts.0 - 4.0 && a - 3.0 < facts.1 + 4.0;
    // Over another line, its box hiding it.
    let on_line = |a: f32, w: f32, own: f32| {
        names
            .iter()
            .any(|&(x, _, _)| x != own && x > a - 5.0 && x < a + w + 5.0)
    };
    let mut out = vec![None; names.len()];
    for i in order(names) {
        let (x, w, _) = names[i];
        let mut at = (x - w / 2.0).clamp(left + 4.0, (right - 4.0 - w).max(left + 4.0));
        if on_facts(at, w) {
            // Beside its line, away from the box; its line under the box,
            // unnamed rather than over the facts (its line's hover names
            // it).
            match [x + 4.0, x - w - 4.0].into_iter().find(|&a| {
                !on_facts(a, w)
                    && !on_line(a, w, x)
                    && a - 3.0 >= left + 1.0
                    && a + w + 3.0 <= right - 1.0
            }) {
                Some(a) => at = a,
                None => continue,
            }
        }
        if !clear(at - 3.0, at + w + 3.0) {
            let fits = |a: f32| {
                a - 3.0 >= left + 1.0
                    && !near(&placed, a, w)
                    && a + w + 3.0 <= right - 1.0
                    && !on_facts(a, w)
                    && !on_line(a, w, x)
                    && clear(a - 3.0, a + w + 3.0)
            };
            match [x - w - 5.0, x + 5.0].into_iter().find(|&a| fits(a)) {
                Some(a) => at = a,
                None => continue,
            }
        }
        if near(&placed, at, w) {
            continue;
        }
        placed.push((at - 3.0, at + w + 3.0));
        out[i] = Some(at);
    }
    out
}

/// Whether a plot `h` tall is short, so its names go inside it: under
/// [`SHORT_PLOT`], with [`HYSTERESIS`] either way so it doesn't flip as
/// the pane is dragged. `id` keeps what it was last frame.
pub fn short(ui: &egui::Ui, id: egui::Id, h: f32) -> bool {
    let was = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let short = h < if was {
        SHORT_PLOT + HYSTERESIS
    } else {
        SHORT_PLOT - HYSTERESIS
    };
    ui.data_mut(|d| d.insert_temp(id, short));
    short
}

/// How many rows a lane's names took last frame (kept under `id`): one,
/// or two where names crowded. A lane is only as tall as that, so a plot
/// keeps what a second row isn't using (#1764).
pub fn rows_taken(ui: &egui::Ui, id: egui::Id) -> u8 {
    1 + rows_were(ui, id).into_iter().max().unwrap_or(0).min(1)
}

/// The height of a lane of `rows` rows: the first row, and a second a
/// full line further out ([`ROW_OUT`]).
pub fn lane_h(rows: u8) -> f32 {
    ROW_H + f32::from(rows.saturating_sub(1)) * ROW_OUT
}

/// How far row `row` of a lane stands off the plot's edge.
pub fn row_off(row: u8) -> f32 {
    LANE_GAP + f32::from(row) * ROW_OUT
}

/// The rows a lane's names took last frame, kept under `id`.
pub fn rows_were(ui: &egui::Ui, id: egui::Id) -> Vec<u8> {
    ui.data(|d| d.get_temp(id)).unwrap_or_default()
}

/// Keep the rows a lane's names took, for the next frame.
pub fn keep_rows(ui: &egui::Ui, id: egui::Id, placed: &[(f32, u8)]) {
    ui.data_mut(|d| d.insert_temp(id, placed.iter().map(|p| p.1).collect::<Vec<u8>>()));
}

/// A name laid out in its rank's type: strong semibold in the text
/// colour, faint regular in the secondary; `italic` for a Profile's
/// sounds.
pub fn galley(ui: &egui::Ui, name: &str, rank: Rank, italic: bool) -> Arc<egui::Galley> {
    let pal = theme::pal(ui);
    let (font_id, color) = match rank {
        Rank::Strong => (theme::semibold(NAME_SIZE), pal.text),
        Rank::Faint => (egui::FontId::proportional(NAME_SIZE), pal.text_secondary),
    };
    let mut job = egui::text::LayoutJob::single_section(
        name.to_string(),
        egui::TextFormat {
            font_id,
            color,
            italics: italic,
            // A name a word to a line keeps its lines close (#1764).
            line_height: Some(NAME_LINE_H),
            ..Default::default()
        },
    );
    // A name broken at its words keeps every line (#1764).
    job.wrap.max_rows = name.lines().count().max(1);
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The name `g` in a lane, at `rect`, as plain text: under it, a patch
/// of the pane's own colour hides any leader that would cross it, and
/// shows nothing else.
pub fn paint_lane_name(
    ui: &egui::Ui,
    painter: &egui::Painter,
    rect: egui::Rect,
    g: Arc<egui::Galley>,
) {
    painter.rect_filled(rect.expand(2.0), 2.0, theme::pal(ui).card);
    painter.galley(rect.min, g, Color32::PLACEHOLDER);
}

/// The rectangle of a name `w` wide at `left`, inside a short plot along
/// its top.
pub fn inside_rect(frame: egui::Rect, left: f32, w: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(left - 3.0, frame.top() + INSIDE_TOP),
        egui::vec2(w + 6.0, ROW_H),
    )
}

/// The shapes of a name `g` inside a short plot, its left edge at `left`
/// in `rect`: its box of `fill` (80% of the plot's background, so the grid
/// shows faintly) and the name.
pub fn inside_name(
    rect: egui::Rect,
    left: f32,
    g: Arc<egui::Galley>,
    fill: Color32,
) -> [egui::Shape; 2] {
    let p = egui::pos2(left, rect.center().y - g.size().y / 2.0);
    [
        egui::Shape::rect_filled(rect, 3.0, fill),
        egui::Shape::galley(p, g, Color32::PLACEHOLDER),
    ]
}

/// Whether the trace (`tops`, plot coordinates) stays below the row of
/// names inside a short plot from screen x `a` to `b`.
pub fn row_clear(t: &egui_plot::PlotTransform, tops: &[[f64; 2]], a: f32, b: f32) -> bool {
    let row_foot = t.frame().top() + INSIDE_TOP + ROW_H;
    tops.iter()
        .map(|p| (t.position_from_point_x(p[0]), t.position_from_point_y(p[1])))
        .filter(|(x, _)| (a..=b).contains(x))
        .all(|(_, y)| y > row_foot + 1.0)
}

/// A line and its name as one hover target, saying `text`.
pub fn hover(ui: &egui::Ui, id: egui::Id, hit: egui::Rect, text: impl Into<egui::WidgetText>) {
    ui.interact(hit, id, egui::Sense::hover())
        .on_hover_text(text);
}

/// A line down a plot, named: where it runs (screen x), its name, rank and
/// colour, and what its hover says.
pub struct Named {
    pub x: f32,
    pub name: String,
    pub rank: Rank,
    pub ink: Color32,
    pub hover: String,
}

/// Lines down a plot (`frame`), named in a lane of two rows above it, as
/// [`place`] places them: each name joined to its line by a short stroke
/// of the line's colour through the gap above the plot, with an angled
/// leader where it had to slide. The lines themselves are the plot's,
/// drawn under its trace. `id` keeps the rows the names took.
pub fn lane_above(ui: &egui::Ui, frame: egui::Rect, lines: &[Named], id: egui::Id) {
    lane(ui, frame, lines, id, None);
}

/// As [`lane_above`], in a lane of one row: a name that would touch
/// another slides along the row ([`place_row`]). For a plot that names
/// only a few lines, such as the Scope's two edges.
pub fn lane_above_one(ui: &egui::Ui, frame: egui::Rect, lines: &[Named], id: egui::Id) {
    lane(ui, frame, lines, id, Some(place_row));
}

/// As [`lane_above_one`], with core's
/// [`timegrapher_core::chart_scale::lane_stack`] along the row: the names
/// keep their lines' order, so no two leaders cross, each run that would
/// touch sitting where its names are nearest their lines. For a few
/// reference lines that can sit within a name's width of each other, such
/// as a Positions Test's three averages (Hugh on #1785).
pub fn lane_above_stack(ui: &egui::Ui, frame: egui::Rect, lines: &[Named], id: egui::Id) {
    lane(ui, frame, lines, id, Some(place_stack));
}

/// Each name's left edge in one row by core's `lane_stack` (see
/// [`lane_above_stack`]).
fn place_stack(names: &[(f32, f32, Rank)], left: f32, right: f32) -> Vec<f32> {
    timegrapher_core::chart_scale::lane_stack(&core_names(names), f64::from(left), f64::from(right))
        .into_iter()
        .map(|a| a as f32)
        .collect()
}

/// How a lane of one row places its names: each one's centre, width and
/// rank, within `left..right`, to each one's left edge.
type RowRule = fn(&[(f32, f32, Rank)], f32, f32) -> Vec<f32>;

/// The lines in `frame`, each with its name laid out and where it goes in
/// a lane: its left edge and row, in two rows ([`place`], the rows kept
/// under `id`) or, with `one`, in one by that rule.
fn laid_out<'a>(
    ui: &egui::Ui,
    frame: egui::Rect,
    lines: &'a [Named],
    id: egui::Id,
    one: Option<RowRule>,
) -> Vec<(&'a Named, Arc<egui::Galley>, f32, u8)> {
    let lines: Vec<&Named> = lines
        .iter()
        .filter(|l| l.x >= frame.left() && l.x <= frame.right())
        .collect();
    let galleys: Vec<_> = lines
        .iter()
        .map(|l| galley(ui, &l.name, l.rank, false))
        .collect();
    let names: Vec<(f32, f32, Rank)> = lines
        .iter()
        .zip(&galleys)
        .map(|(l, g)| (l.x, g.size().x, l.rank))
        .collect();
    // Within the part of the plot on screen, the patch under each name
    // included, so no name is cut at an edge.
    let seen = frame
        .intersect(ui.clip_rect())
        .shrink2(egui::vec2(2.0, 0.0));
    let placed = if let Some(rule) = one {
        rule(&names, seen.left(), seen.right())
            .into_iter()
            .map(|a| (a, 0))
            .collect()
    } else {
        let placed = place(&names, seen.left(), seen.right(), &rows_were(ui, id));
        keep_rows(ui, id, &placed);
        placed
    };
    lines
        .into_iter()
        .zip(galleys)
        .zip(placed)
        .map(|((l, g), (left, row))| (l, g, left, row))
        .collect()
}

/// Each named line's hover, its line and name together, and then the
/// names, each on its patch over the leaders.
fn hover_and_paint(
    ui: &egui::Ui,
    painter: &egui::Painter,
    frame: egui::Rect,
    id: egui::Id,
    named: Vec<(&Named, egui::Rect, Arc<egui::Galley>)>,
) {
    // A name and its line are two targets, not the box round both, which
    // reached over the next name in a lane of two rows (#1986). The names
    // sit in the lane above the plot, so no line's strip reaches one.
    for (l, rect, _) in &named {
        let line = egui::Rect::from_x_y_ranges(l.x - 3.0..=l.x + 3.0, frame.top()..=frame.bottom());
        hover(ui, id.with(("line", &l.name)), line, &l.hover);
        hover(ui, id.with(("name", &l.name)), *rect, &l.hover);
    }
    for (_, rect, g) in named {
        paint_lane_name(ui, painter, rect, g);
    }
}

fn lane(ui: &egui::Ui, frame: egui::Rect, lines: &[Named], id: egui::Id, one: Option<RowRule>) {
    let painter = ui.painter_at(frame.expand2(egui::vec2(0.0, LANE + LANE_GAP + 2.0)));
    let mut named = Vec::new();
    for (l, g, left, row) in laid_out(ui, frame, lines, id, one) {
        let off = row_off(row);
        let rect = egui::Rect::from_min_size(
            egui::pos2(left, frame.top() - off - ROW_H),
            egui::vec2(g.size().x, ROW_H),
        );
        let centre = rect.center().x;
        let mut pts = vec![egui::pos2(centre, frame.top() - off - 1.0)];
        if (centre - l.x).abs() > 1.0 {
            pts.push(egui::pos2(l.x, frame.top() - LANE_GAP / 2.0));
        }
        pts.push(egui::pos2(l.x, frame.top()));
        painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0_f32, l.ink)));
        named.push((l, rect, g));
    }
    hover_and_paint(ui, &painter, frame, id, named);
}

/// The room a lane of one row under a plot's axis labels takes.
pub const BELOW: f32 = LANE_GAP + ROW_H;

/// Lines down a plot (`frame`), named in a lane of one row under its axis
/// labels, which end at `under` (#1764): each name centred on its line,
/// sliding along the row with an angled leader where it would touch
/// another ([`place_row`]), never a row further out. Each line runs on
/// down past the labels to its name, in its own dashes. `id` keys the
/// hovers.
pub fn lane_below(ui: &egui::Ui, frame: egui::Rect, under: f32, lines: &[Named], id: egui::Id) {
    let top = under + LANE_GAP / 2.0;
    let painter = ui.painter_at(egui::Rect::from_x_y_ranges(
        frame.x_range(),
        frame.bottom()..=top + ROW_H + 2.0,
    ));
    let mut named = Vec::new();
    for (l, g, left, _) in laid_out(ui, frame, lines, id, Some(place_row)) {
        let rect = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(g.size().x, ROW_H));
        let down = [egui::pos2(l.x, frame.bottom()), egui::pos2(l.x, under)];
        let stroke = egui::Stroke::new(1.0_f32, l.ink);
        painter.extend(egui::Shape::dashed_line(&down, stroke, 4.0, 4.0));
        painter.line_segment([down[1], egui::pos2(rect.center().x, top)], stroke);
        named.push((l, rect, g));
    }
    hover_and_paint(ui, &painter, frame, id, named);
}

/// Names inside a short plot along its top, as a plot item so they sit
/// over the plot's lines and under its trace, each on a box: `names` are
/// each one's line (plot x), name and rank; `tops` is the trace, which a
/// name keeps clear of. The lines are the plot's own.
pub struct InsideNames {
    pub base: egui_plot::PlotItemBase,
    pub names: Vec<(f64, String, Rank)>,
    pub tops: Vec<[f64; 2]>,
    pub fill: Color32,
}

impl InsideNames {
    /// Each name's line (screen x), name, rank and laid-out text, those
    /// inside the plot, and where [`inside`] puts each.
    fn placed(
        &self,
        ui: &egui::Ui,
        t: &egui_plot::PlotTransform,
    ) -> Vec<(f32, String, Option<f32>, Arc<egui::Galley>)> {
        inside_placed(ui, t, &self.names, &self.tops)
    }
}

/// Where the names inside a short plot go (see [`InsideNames`]): each
/// one inside the plot, its line's screen x, name, left edge or none, and
/// laid-out text.
pub fn inside_placed(
    ui: &egui::Ui,
    t: &egui_plot::PlotTransform,
    names: &[(f64, String, Rank)],
    tops: &[[f64; 2]],
) -> Vec<(f32, String, Option<f32>, Arc<egui::Galley>)> {
    let frame = *t.frame();
    let named: Vec<(f32, &String, Rank, Arc<egui::Galley>)> = names
        .iter()
        .map(|(v, n, r)| (t.position_from_point_x(*v), n, *r, galley(ui, n, *r, false)))
        .filter(|n| n.0 >= frame.left() && n.0 <= frame.right())
        .collect();
    let spans: Vec<(f32, f32, Rank)> = named.iter().map(|n| (n.0, n.3.size().x, n.2)).collect();
    let at = inside(
        &spans,
        frame.left(),
        frame.right(),
        (f32::NEG_INFINITY, f32::NEG_INFINITY),
        &|a, b| row_clear(t, tops, a, b),
    );
    named
        .into_iter()
        .zip(at)
        .map(|((x, n, _, g), a)| (x, n.clone(), a, g))
        .collect()
}

/// The hovers of lines named inside a short plot (`placed` as
/// [`inside_placed`] gives them): each line, and its name where it has
/// one, says `hover` for its name. A name and its line are two targets,
/// not the box round both, and over a name only that name's hover shows,
/// never a line's that runs through it too (#1986).
pub fn inside_hovers(
    ui: &egui::Ui,
    frame: egui::Rect,
    placed: &[(f32, String, Option<f32>, Arc<egui::Galley>)],
    hover_of: &dyn Fn(&str) -> String,
    id: egui::Id,
) {
    let names: Vec<(egui::Rect, &String)> = placed
        .iter()
        .filter_map(|(_, name, at, g)| at.map(|a| (inside_rect(frame, a, g.size().x), name)))
        .collect();
    let on_name = ui
        .ctx()
        .pointer_hover_pos()
        .is_some_and(|p| names.iter().any(|(r, _)| r.contains(p)));
    if !on_name {
        for (x, name, _, _) in placed {
            let line = egui::Rect::from_x_y_ranges(x - 3.0..=x + 3.0, frame.top()..=frame.bottom());
            hover(ui, id.with(("line", name)), line, hover_of(name));
        }
    }
    for (r, name) in names {
        hover(ui, id.with(("name", name)), r, hover_of(name));
    }
}

impl egui_plot::PlotItem for InsideNames {
    fn shapes(
        &self,
        ui: &egui::Ui,
        transform: &egui_plot::PlotTransform,
        shapes: &mut Vec<egui::Shape>,
    ) {
        let frame = *transform.frame();
        for (_, _, at, g) in self.placed(ui, transform) {
            if let Some(a) = at {
                shapes.extend(inside_name(
                    inside_rect(frame, a, g.size().x),
                    a,
                    g,
                    self.fill,
                ));
            }
        }
    }

    fn initialize(&mut self, _x_range: std::ops::RangeInclusive<f64>) {}

    fn color(&self) -> Color32 {
        Color32::TRANSPARENT
    }

    fn geometry(&self) -> egui_plot::PlotGeometry<'_> {
        egui_plot::PlotGeometry::None
    }

    fn bounds(&self) -> egui_plot::PlotBounds {
        egui_plot::PlotBounds::NOTHING
    }

    fn base(&self) -> &egui_plot::PlotItemBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut egui_plot::PlotItemBase {
        &mut self.base
    }
}

pub use timegrapher_core::steady_views::title_case;

/// The length of the tick that joins a line across a map to its name.
const TICK: f32 = 4.0;
/// From the map's edge to its names: the tick, then the room a leader
/// takes to reach a name that slid.
const SIDE_GAP: f32 = TICK + 8.0;

/// Where names level with lines across a plot go, in a column beside it
/// (core's [`timegrapher_core::chart_scale::lane_stack`], #1764): `names`
/// are each one's line's y, its height and rank. They keep their lines'
/// order with core's `NAME_CLEAR` between any two, a strong name holding
/// its line, within `top..bottom`. Each name's top, in the order given.
pub fn stack(names: &[(f32, f32, Rank)], top: f32, bottom: f32) -> Vec<f32> {
    let names: Vec<(f64, f64, bool)> = names
        .iter()
        .map(|&(y, h, r)| (f64::from(y), f64::from(h), r == Rank::Faint))
        .collect();
    timegrapher_core::chart_scale::lane_stack(&names, f64::from(top), f64::from(bottom))
        .into_iter()
        .map(|y| y as f32)
        .collect()
}

/// Whether each of `names` (as [`stack`] takes them) has a place in a
/// column `room` tall: where they don't all fit, some are left out so the
/// rest are whole (#4347). A faint name goes before a strong one, and of
/// those the one whose neighbours' lines are nearest each other, so the
/// lines still named are spread over the plot.
fn fitting(names: &[(f32, f32, Rank)], room: f32) -> Vec<bool> {
    let clear = timegrapher_core::chart_scale::NAME_CLEAR as f32;
    let mut kept: Vec<usize> = (0..names.len()).collect();
    kept.sort_by(|&a, &b| names[a].0.total_cmp(&names[b].0));
    while kept.iter().map(|&i| names[i].1 + clear).sum::<f32>() - clear > room {
        // The first and the last have a neighbour on one side only.
        let y = |k: Option<usize>| k.and_then(|k| kept.get(k)).map(|&i| names[i].0);
        let apart = |k: usize| match (y(k.checked_sub(1)), y(Some(k + 1))) {
            (Some(a), Some(b)) => b - a,
            _ => f32::INFINITY,
        };
        let strong = |k: usize| names[kept[k]].2 == Rank::Strong;
        let out = (0..kept.len()).min_by(|&a, &b| {
            let by_rank = strong(a).cmp(&strong(b));
            by_rank.then(apart(a).total_cmp(&apart(b)))
        });
        let Some(out) = out else { break };
        kept.remove(out);
    }
    (0..names.len()).map(|i| kept.contains(&i)).collect()
}

/// A line across a plot, named: where it runs (screen y), its short
/// name, rank and colour, and what its hover says.
pub struct Across {
    pub y: f32,
    pub name: String,
    pub rank: Rank,
    pub ink: Color32,
    pub hover: String,
}

/// The room the names of `lines` take beside a plot: the tick, the
/// widest name (its widest line, for a name a word to a line) and the
/// scroll bar. Kept the same whatever stretch the plot shows, so the plot
/// doesn't change width as its lines come and go.
pub fn side_width(ui: &egui::Ui, names: &[(String, Rank)]) -> f32 {
    let widest = names
        .iter()
        .map(|(n, r)| galley(ui, n, *r, false).size().x)
        .fold(0.0, f32::max);
    if widest > 0.0 {
        // The pane's scroll bar floats over its right edge: kept clear of
        // it, so no name is cut there (Hugh, Walter on #1774).
        let bar = ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_outer_margin;
        SIDE_GAP + widest + 4.0 + bar
    } else {
        0.0
    }
}

/// Lines across a plot (`frame`), named in a column right of it, as
/// [`stack`] places them: each name joined to its line by a short tick of
/// the line's colour, with an angled leader where it had to slide.
/// Where the column can't hold every name, some are left out ([`fitting`])
/// and only their lines' hovers name them.
/// Nothing is drawn over the plot itself. `id` keys the hovers, each the
/// line and its name together. Whether the pointer is on one, so the plot
/// can leave out its own hover there.
pub fn lane_right(ui: &egui::Ui, frame: egui::Rect, lines: &[Across], id: egui::Id) -> bool {
    // Each line on the map with its name laid out.
    let (lines, galleys): (Vec<&Across>, Vec<_>) = lines
        .iter()
        .filter(|l| (frame.top()..=frame.bottom()).contains(&l.y))
        .map(|l| (l, galley(ui, &l.name, l.rank, false)))
        .unzip();
    let names: Vec<_> = (lines.iter().zip(&galleys))
        .map(|(l, g)| (l.y, g.size().y, l.rank))
        .collect();
    let mut on = false;
    // Nor past the pane's top, where a name would be cut (#4347).
    let top = (frame.top() - ROW_H / 2.0).max(ui.max_rect().top());
    let bottom = frame.bottom() + ROW_H / 2.0;
    let named = fitting(&names, bottom - top);
    let shown: Vec<_> = (names.iter().zip(&named))
        .filter_map(|(n, &shown)| shown.then_some(*n))
        .collect();
    // Names of several lines, the gap between names clear (#1764).
    let mut tops = stack(&shown, top, bottom).into_iter();
    let right = frame.right();
    let painter = ui.painter_at(egui::Rect::from_min_max(
        egui::pos2(right, frame.top() - ROW_H),
        egui::pos2(ui.max_rect().right(), frame.bottom() + ROW_H),
    ));
    for ((l, g), named) in lines.iter().zip(galleys).zip(named) {
        // The line runs the map's width, so its hover opens by the pointer
        // rather than under the target's left end.
        let mut hit = egui::Rect::from_x_y_ranges(frame.left()..=right, l.y - 3.0..=l.y + 3.0);
        if let Some(top) = named.then(|| tops.next()).flatten() {
            let y = top + g.size().y / 2.0;
            let mut pts = vec![egui::pos2(right, l.y), egui::pos2(right + TICK, l.y)];
            pts.push(egui::pos2(right + SIDE_GAP - 2.0, y));
            painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0_f32, l.ink)));
            let rect = egui::Rect::from_min_size(egui::pos2(right + SIDE_GAP, top), g.size());
            painter.galley(rect.min, g, Color32::PLACEHOLDER);
            hit = hit.union(rect);
        }
        let r = ui.interact(hit, id.with(("line", &l.name)), egui::Sense::hover());
        on |= r.hovered();
        r.on_hover_text_at_pointer(&l.hover);
    }
    on
}

/// How far a note beside a point stands off from it, each way, points.
const NOTE_OFF: f32 = 8.0;

/// The places a note `size` big may take beside a point (`dot`, screen),
/// in the order they are tried: above right, above left, below right,
/// below left, then up a row at a time, right and left, to the plot's
/// `top`.
pub fn beside_spots(dot: egui::Pos2, size: egui::Vec2, top: f32) -> Vec<egui::Rect> {
    let (w, h) = (size.x, size.y);
    let at = |dx: f32, dy: f32| egui::Rect::from_min_size(dot + egui::vec2(dx, dy), size);
    let (right, left) = (NOTE_OFF, -NOTE_OFF - w);
    let (above, below) = (-NOTE_OFF - h, NOTE_OFF);
    let mut spots = vec![
        at(right, above),
        at(left, above),
        at(right, below),
        at(left, below),
    ];
    let mut up = above - ROW_H;
    while dot.y + up >= top {
        spots.extend([at(right, up), at(left, up)]);
        up -= ROW_H;
    }
    spots
}

/// Whether a trace (`pts`, screen) crosses `r`: any of its segments
/// passes through it, clipped as Liang and Barsky do.
pub fn crosses(r: egui::Rect, pts: &[egui::Pos2]) -> bool {
    let through = |a: egui::Pos2, b: egui::Pos2| {
        let d = b - a;
        let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
        for (p, q) in [
            (-d.x, a.x - r.left()),
            (d.x, r.right() - a.x),
            (-d.y, a.y - r.top()),
            (d.y, r.bottom() - a.y),
        ] {
            if p == 0.0 {
                if q < 0.0 {
                    return false;
                }
            } else {
                let t = q / p;
                if p < 0.0 {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
            }
        }
        t0 <= t1
    };
    match pts {
        [] => false,
        [p] => r.contains(*p),
        _ => pts.windows(2).any(|s| through(s[0], s[1])),
    }
}

/// Which of `spots` a note takes: the one it took last frame (`was`)
/// while that is still `clear`, so it doesn't hop as the trace moves a
/// little, else the first that is; none where none is.
pub fn beside_place(
    spots: &[egui::Rect],
    clear: &dyn Fn(egui::Rect) -> bool,
    was: Option<u8>,
) -> Option<u8> {
    if was.is_some_and(|w| spots.get(w as usize).is_some_and(|r| clear(*r))) {
        return was;
    }
    (0..spots.len()).find(|&i| clear(spots[i])).map(|i| i as u8)
}

/// The room a note beside a point takes above it: its row and its
/// stand-off, and a little air.
const NOTE_ROOM: f32 = NOTE_OFF + ROW_H + 2.0 * NOTE_PAD + 4.0;

/// The room round a note's text on its plate, a short facts box's
/// (`fact_box::FACT_PAD_SHORT`), so no gridline under the plate runs
/// through the text (#1528).
pub const NOTE_PAD: f32 = crate::fact_box::FACT_PAD_SHORT;

/// The top of a plot's y range (from `lo`, at least `top`) that leaves a
/// note's room clear above the trace's highest point (at `y`) on a plot
/// `h` points tall, so a note always has a row the trace doesn't cross:
/// a plot's tallest peak would otherwise touch its top.
pub fn room_above(lo: f64, y: f64, top: f64, h: f32) -> f64 {
    let r = f64::from(NOTE_ROOM / h.max(2.0 * NOTE_ROOM));
    top.max((y - lo * r) / (1.0 - r))
}

/// A marked point's note (a plot's tallest peak, the lag a series
/// repeats at, the period found), drawn over the plot after it is shown:
/// the dot (`at`, plot coordinates) stays on the trace, and the note goes
/// on a plate of `fill` (80% of the plot's background), padded and
/// rounded as a facts box is, in the nearest
/// clear space [`beside_place`] finds, joined to the dot by a thin
/// leader. Clear is inside the plot, not crossed by the trace (`trace`,
/// plot coordinates) and off `avoid` (other notes on the plot, screen).
/// On a `short` plot, or where nothing is clear, the note is the dot's
/// hover. `id` keeps the place it took. The plate's place, where drawn,
/// so a later note can keep off it.
#[allow(clippy::too_many_arguments)]
pub fn beside(
    ui: &egui::Ui,
    t: &egui_plot::PlotTransform,
    at: [f64; 2],
    note: &str,
    trace: &[[f64; 2]],
    avoid: &[egui::Rect],
    fill: Color32,
    short: bool,
    id: egui::Id,
) -> Option<egui::Rect> {
    let text = theme::pal(ui).text;
    beside_lines(ui, t, (&[at], note, text), &[trace], avoid, fill, short, id).map(|(r, _)| r)
}

/// [`beside`] for a plot of several lines (`lines`, each in plot
/// coordinates), none of which may cross the note or its leader, written
/// in `colour` (`note`: its candidate points, nearest first, its words and
/// colour). The note takes the first point with a clear place, so a
/// line's name can sit along the line where its end has no room. A
/// leader is short ([`LEADER_MAX`]) and crosses no line and no note in
/// `avoid`. The plate's place and its leader's ends (screen), where
/// drawn; else the first point's hover.
#[allow(clippy::too_many_arguments)]
pub fn beside_lines(
    ui: &egui::Ui,
    t: &egui_plot::PlotTransform,
    note: (&[[f64; 2]], &str, Color32),
    lines: &[&[[f64; 2]]],
    avoid: &[egui::Rect],
    fill: Color32,
    short: bool,
    id: egui::Id,
) -> Option<(egui::Rect, [egui::Pos2; 2])> {
    beside_reaching(ui, t, note, (lines, avoid), fill, (short, false), id)
}

/// [`beside_lines`] that, where no point has a clear place within a short
/// leader, takes one anywhere in the plot clear of the lines, its leader
/// as long as it needs and free to cross a line (a dashed threshold's
/// name on a narrow plot crowded by its trace, Walter 124 on #2793).
#[allow(clippy::too_many_arguments)]
pub fn beside_lines_far(
    ui: &egui::Ui,
    t: &egui_plot::PlotTransform,
    note: (&[[f64; 2]], &str, Color32),
    lines: &[&[[f64; 2]]],
    avoid: &[egui::Rect],
    fill: Color32,
    id: egui::Id,
) -> Option<(egui::Rect, [egui::Pos2; 2])> {
    beside_reaching(ui, t, note, (lines, avoid), fill, (false, true), id)
}

/// [`beside_lines`], and with `far` [`beside_lines_far`].
fn beside_reaching(
    ui: &egui::Ui,
    t: &egui_plot::PlotTransform,
    (ats, note, colour): (&[[f64; 2]], &str, Color32),
    (lines, avoid): (&[&[[f64; 2]]], &[egui::Rect]),
    fill: Color32,
    (short, far): (bool, bool),
    id: egui::Id,
) -> Option<(egui::Rect, [egui::Pos2; 2])> {
    let frame = *t.frame();
    let to_screen = |p: &[f64; 2]| t.position_from_point(&egui_plot::PlotPoint::new(p[0], p[1]));
    let dots: Vec<egui::Pos2> = ats
        .iter()
        .map(to_screen)
        .filter(|d| frame.contains(*d))
        .collect();
    let first = *dots.first()?;
    let pal = theme::pal(ui);
    let mut job = egui::text::LayoutJob::single_section(
        note.to_string(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(NAME_SIZE),
            color: colour,
            ..Default::default()
        },
    );
    // A row for each line the note is written in (a name broken in two
    // for a narrow plot, #2789).
    let rows = note.lines().count().max(1);
    job.wrap.max_rows = rows;
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let size = egui::vec2(
        g.size().x + 2.0 * NOTE_PAD,
        ROW_H * rows as f32 + 2.0 * NOTE_PAD,
    );
    let screen: Vec<Vec<egui::Pos2>> = lines
        .iter()
        .map(|l| l.iter().map(to_screen).collect())
        .collect();
    let inner = frame.shrink(1.0);
    // Clear: inside the plot, off every line, its leader short and
    // crossing no line, and neither on another note.
    // Reaching far, the leader may be long and cross a line.
    let clear = |dot: egui::Pos2, r: egui::Rect, reach: bool| {
        let near = r.clamp(dot);
        let from = leader_start(dot, near);
        inner.contains_rect(r)
            && (reach || dot.distance(near) <= LEADER_MAX)
            && !screen.iter().any(|pts| {
                crosses(r.expand(2.0), pts)
                    || (!reach
                        && pts
                            .windows(2)
                            .any(|s| segments_cross([from, near], [s[0], s[1]])))
            })
            && !avoid
                .iter()
                .any(|a| a.intersects(r) || crosses(*a, &[from, near]))
    };
    let was = ui.data(|d| d.get_temp::<Option<(u8, u8)>>(id)).flatten();
    let place = if short {
        None
    } else {
        let at = |i: usize, reach: bool| {
            let spots = note_spots(dots[i], size, frame);
            let held = was.filter(|w| usize::from(w.0) == i).map(|w| w.1);
            beside_place(&spots, &|r| clear(dots[i], r, reach), held).map(|k| (i as u8, k))
        };
        // The point it took last frame while still clear there, so it
        // doesn't hop; else the first point with a clear place; reaching
        // far, only once no point has one near.
        let search = |reach: bool| {
            was.and_then(|w| {
                (usize::from(w.0) < dots.len())
                    .then(|| at(usize::from(w.0), reach))
                    .flatten()
            })
            .or_else(|| (0..dots.len()).find_map(|i| at(i, reach)))
        };
        search(false).or_else(|| far.then(|| search(true)).flatten())
    };
    ui.data_mut(|d| d.insert_temp(id, place));
    let Some((i, k)) = place else {
        let hit = egui::Rect::from_center_size(first, egui::vec2(12.0, 12.0));
        hover(ui, id.with("hover"), hit, note);
        return None;
    };
    let dot = dots[usize::from(i)];
    let rect = note_spots(dot, size, frame)[usize::from(k)];
    let painter = ui.painter_at(frame);
    // The leader, from the dot's edge to the plate's nearest point.
    let near = rect.clamp(dot);
    if dot.distance(near) > LEADER_GAP {
        painter.line_segment(
            [leader_start(dot, near), near],
            egui::Stroke::new(1.0_f32, pal.text_secondary),
        );
    }
    painter.rect_filled(rect, crate::fact_box::FACT_RADIUS, fill);
    painter.galley(
        egui::pos2(rect.left() + NOTE_PAD, rect.center().y - g.size().y / 2.0),
        g,
        Color32::PLACEHOLDER,
    );
    Some((rect, [dot, near]))
}

/// The places a note `size` big may take beside `dot` on a plot of
/// `frame`, nearest first: [`beside_spots`]' places, and level with the
/// dot right and left, and down a row at a time to the plot's foot, all
/// in order of how far the plate stands from the dot, so a note sits as
/// close to its point as it can.
fn note_spots(dot: egui::Pos2, size: egui::Vec2, frame: egui::Rect) -> Vec<egui::Rect> {
    let at = |dx: f32, dy: f32| egui::Rect::from_min_size(dot + egui::vec2(dx, dy), size);
    let inner = frame.shrink(1.0);
    // Across: right, left, centred, and slid in against either edge.
    let across = [
        NOTE_OFF,
        -NOTE_OFF - size.x,
        -size.x / 2.0,
        inner.right() - size.x - dot.x,
        inner.left() - dot.x,
    ];
    let mut rows = vec![-size.y / 2.0];
    let mut off = NOTE_OFF;
    while dot.y - off - size.y >= frame.top() || dot.y + off + size.y <= frame.bottom() {
        rows.extend([-off - size.y, off]);
        off += ROW_H;
    }
    let mut rest: Vec<egui::Rect> = rows
        .iter()
        .flat_map(|&dy| across.iter().map(move |&dx| at(dx, dy)))
        .collect();
    rest.sort_by(|a, b| a.distance_to_pos(dot).total_cmp(&b.distance_to_pos(dot)));
    // The four next to the dot first, as [`beside_spots`] gives them;
    // the rest nearest first.
    let mut spots: Vec<egui::Rect> = beside_spots(dot, size, frame.top())
        .into_iter()
        .take(4)
        .collect();
    spots.extend(rest);
    spots
}

/// The longest leader a note may have, points: its own row and two more,
/// so a note sits by its point, never across the plot from it (Walter
/// on #2359: leaders of 230 px ran side by side).
pub const LEADER_MAX: f32 = 3.0 * NOTE_ROOM;

/// How far a leader stands off its dot, points.
const LEADER_GAP: f32 = 4.0;

/// Where a leader from `dot` to `near` starts: [`LEADER_GAP`] off the
/// dot, so the line the dot sits on doesn't count as crossing it.
fn leader_start(dot: egui::Pos2, near: egui::Pos2) -> egui::Pos2 {
    let d = near - dot;
    if d.length() > LEADER_GAP {
        dot + d.normalized() * LEADER_GAP
    } else {
        near
    }
}

/// Whether the segments `a` and `b` cross or touch.
pub fn segments_cross(a: [egui::Pos2; 2], b: [egui::Pos2; 2]) -> bool {
    let side =
        |p: egui::Pos2, q: egui::Pos2, r: egui::Pos2| (q - p).x * (r - p).y - (q - p).y * (r - p).x;
    let (d1, d2) = (side(b[0], b[1], a[0]), side(b[0], b[1], a[1]));
    let (d3, d4) = (side(a[0], a[1], b[0]), side(a[0], a[1], b[1]));
    if a[0] == a[1] {
        return false;
    }
    (d1 * d2 <= 0.0) && (d3 * d4 <= 0.0) && !(d1 == 0.0 && d2 == 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The clear space between two names one above another (#1764).
    const NAME_CLEAR: f32 = timegrapher_core::chart_scale::NAME_CLEAR as f32;
    use timegrapher_core::steady_views::wheel_short;

    const S: Rank = Rank::Strong;
    const F: Rank = Rank::Faint;

    /// The cases in marks_cases.json, which the MCP view's tests run on
    /// its copy of these rules too: each gives the places these rules
    /// give.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "over the limit before it was set; split it (architecture guide, section 12)"
    )]
    fn the_shared_cases_place_as_given() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("marks_cases.json")).expect("marks_cases.json");
        let f = |v: &serde_json::Value| v.as_f64().expect("a number") as f32;
        let names = |c: &serde_json::Value| -> Vec<(f32, f32, Rank)> {
            c["names"]
                .as_array()
                .expect("names")
                .iter()
                .map(|n| {
                    let rank = if n[2] == "faint" { F } else { S };
                    (f(&n[0]), f(&n[1]), rank)
                })
                .collect()
        };
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
        let list = |k: &str| cases[k].as_array().expect(k).clone();
        for c in list("place") {
            let was: Vec<u8> = c["was"]
                .as_array()
                .expect("was")
                .iter()
                .map(|r| r.as_u64().expect("a row") as u8)
                .collect();
            let got = place(&names(&c), f(&c["left"]), f(&c["right"]), &was);
            let want = c["at"].as_array().expect("at");
            assert_eq!(got.len(), want.len(), "{}", c["case"]);
            for (g, w) in got.iter().zip(want) {
                assert!(
                    close(g.0, f(&w[0])) && u64::from(g.1) == w[1],
                    "{}: {got:?}",
                    c["case"]
                );
            }
        }
        for c in list("place_row") {
            let got = place_row(&names(&c), f(&c["left"]), f(&c["right"]));
            let want: Vec<f32> = c["at"].as_array().expect("at").iter().map(f).collect();
            assert!(
                got.len() == want.len() && got.iter().zip(&want).all(|(g, w)| close(*g, *w)),
                "{}: {got:?}",
                c["case"]
            );
        }
        for c in list("inside") {
            let facts = match c["facts"].as_array() {
                Some(b) => (f(&b[0]), f(&b[1])),
                None => (f32::NEG_INFINITY, f32::NEG_INFINITY),
            };
            let trace: Vec<(f32, f32)> = c["trace"]
                .as_array()
                .expect("trace")
                .iter()
                .map(|s| (f(&s[0]), f(&s[1])))
                .collect();
            let clear = |a: f32, b: f32| trace.iter().all(|&(lo, hi)| b < lo || a > hi);
            let got = inside(&names(&c), f(&c["left"]), f(&c["right"]), facts, &clear);
            let want: Vec<Option<f32>> = c["at"]
                .as_array()
                .expect("at")
                .iter()
                .map(|v| v.as_f64().map(|v| v as f32))
                .collect();
            assert!(
                got.len() == want.len()
                    && got.iter().zip(&want).all(|(g, w)| match (g, w) {
                        (Some(g), Some(w)) => close(*g, *w),
                        (None, None) => true,
                        _ => false,
                    }),
                "{}: {got:?}",
                c["case"]
            );
        }
        // A note beside a point: places as [left, top, right, bottom].
        let pos = |v: &serde_json::Value| egui::pos2(f(&v[0]), f(&v[1]));
        let rect = |v: &serde_json::Value| {
            egui::Rect::from_min_max(
                egui::pos2(f(&v[0]), f(&v[1])),
                egui::pos2(f(&v[2]), f(&v[3])),
            )
        };
        for c in list("beside_spots") {
            let got = beside_spots(pos(&c["dot"]), pos(&c["size"]).to_vec2(), f(&c["top"]));
            let want: Vec<egui::Rect> = c["spots"]
                .as_array()
                .expect("spots")
                .iter()
                .map(rect)
                .collect();
            assert!(
                got.len() == want.len()
                    && got.iter().zip(&want).all(|(g, w)| {
                        close(g.left(), w.left())
                            && close(g.top(), w.top())
                            && close(g.right(), w.right())
                            && close(g.bottom(), w.bottom())
                    }),
                "{}: {got:?}",
                c["case"]
            );
        }
        for c in list("crosses") {
            let trace: Vec<egui::Pos2> = c["trace"]
                .as_array()
                .expect("trace")
                .iter()
                .map(pos)
                .collect();
            let want = c["crosses"].as_bool().expect("crosses");
            assert_eq!(crosses(rect(&c["place"]), &trace), want, "{}", c["case"]);
        }
        for c in list("beside_place") {
            let clear: Vec<bool> = c["clear"]
                .as_array()
                .expect("clear")
                .iter()
                .map(|b| b.as_bool().expect("a flag"))
                .collect();
            // Each place stands for its index along x, so `clear` can tell
            // them apart.
            let spots: Vec<egui::Rect> = (0..clear.len())
                .map(|i| egui::Rect::from_min_size(egui::pos2(i as f32, 0.0), egui::vec2(0.5, 1.0)))
                .collect();
            let is_clear = |r: egui::Rect| clear[r.left() as usize];
            let was = c["was"].as_u64().map(|w| w as u8);
            let want = c["at"].as_u64().map(|w| w as u8);
            assert_eq!(beside_place(&spots, &is_clear, was), want, "{}", c["case"]);
        }
        for c in list("room_above") {
            let n = |k: &str| c[k].as_f64().expect(k);
            let got = room_above(n("lo"), n("y"), n("top"), f(&c["h"]));
            assert!((got - n("at")).abs() < 1e-5, "{}: {got}", c["case"]);
        }
    }

    /// Names in a lane: centred on their marks, out a row where they would
    /// touch, slid along where the second row is taken, inside the plot,
    /// and kept in their row while an overlap is within the hysteresis.
    #[test]
    fn names_that_crowd_move_out_a_row() {
        // Apart: all in the first row, centred.
        let p = place(&[(100.0, 40.0, S), (300.0, 40.0, S)], 0.0, 500.0, &[]);
        assert_eq!(p, vec![(80.0, 0), (280.0, 0)]);
        // Peak would touch Drop: out a row, still centred on its line.
        let p = place(&[(100.0, 40.0, S), (130.0, 40.0, S)], 0.0, 500.0, &[]);
        assert_eq!(p, vec![(80.0, 0), (110.0, 1)]);
        // Three together: the third slides right of the second's name.
        let p = place(
            &[(100.0, 40.0, S), (110.0, 40.0, S), (120.0, 40.0, S)],
            0.0,
            500.0,
            &[],
        );
        assert_eq!(p[2].1, 1);
        assert!(p[2].0 >= p[1].0 + 40.0 + NAME_GAP - 1e-3, "{p:?}");
        // Kept inside the plot's width.
        let p = place(&[(5.0, 40.0, S), (495.0, 40.0, S)], 0.0, 500.0, &[]);
        assert_eq!(p, vec![(0.0, 0), (460.0, 0)]);
        // A word space apart is too close: two names side by side would
        // read as one phrase.
        let p = place(&[(100.0, 40.0, S), (147.0, 40.0, S)], 0.0, 500.0, &[]);
        assert_eq!(p[1].1, 1, "{p:?}");
        // Within the hysteresis a name stays in the row it was in: here
        // the gap is 1 pt more than NAME_GAP.
        let near = [(100.0, 40.0, S), (141.0 + NAME_GAP, 40.0, S)];
        assert_eq!(place(&near, 0.0, 500.0, &[0, 0])[1].1, 0);
        assert_eq!(place(&near, 0.0, 500.0, &[0, 1])[1].1, 1);
    }

    /// A strong name keeps the row nearest the plot: a faint one left of
    /// it that would touch it goes a row out, though it comes first left
    /// to right. Two faint names apart from the strong ones stay in.
    #[test]
    fn strong_names_are_placed_first() {
        // Third Wheel ×2 at 180, Third Wheel at 220: the wheel's name keeps
        // the first row, centred; the ×2's goes out, centred too.
        let p = place(&[(180.0, 60.0, F), (220.0, 60.0, S)], 0.0, 500.0, &[]);
        assert_eq!(p, vec![(150.0, 1), (190.0, 0)]);
        // All strong, the left one would have kept the row.
        let p = place(&[(180.0, 60.0, S), (220.0, 60.0, S)], 0.0, 500.0, &[]);
        assert_eq!(p, vec![(150.0, 0), (190.0, 1)]);
        // Far apart, every name in the first row.
        let p = place(
            &[(50.0, 40.0, F), (200.0, 40.0, S), (400.0, 40.0, F)],
            0.0,
            500.0,
            &[],
        );
        assert!(p.iter().all(|q| q.1 == 0), "{p:?}");
        // A faint name out a row slides past a name already there.
        let p = place(
            &[(100.0, 40.0, S), (110.0, 40.0, S), (120.0, 40.0, F)],
            0.0,
            500.0,
            &[],
        );
        assert_eq!(p[1], (90.0, 1));
        assert_eq!(p[2], (142.0, 1));
    }

    /// Inside a short plot the names are one row: centred on their lines;
    /// Unlock right of its line where the facts box has the corner; Peak
    /// unnamed where it would crowd Drop (its line's hover names it).
    #[test]
    fn a_short_plots_edge_names_keep_one_row() {
        let at = inside(
            &[(400.0, 40.0, S), (700.0, 30.0, S), (900.0, 30.0, S)],
            0.0,
            1000.0,
            (0.0, 200.0),
            &|_, _| true,
        );
        assert_eq!(at, vec![Some(380.0), Some(685.0), Some(885.0)]);
        // Unlock under the facts box: it starts at its line, right of it.
        let at = inside(&[(210.0, 40.0, S)], 0.0, 1000.0, (0.0, 200.0), &|_, _| true);
        assert_eq!(at, vec![Some(214.0)]);
        // Its line under the box: unnamed, the facts left clear.
        let at = inside(&[(150.0, 40.0, S)], 0.0, 1000.0, (0.0, 200.0), &|_, _| true);
        assert_eq!(at, vec![None]);
        // Peak 15 pt after Drop: not named.
        let at = inside(
            &[(700.0, 30.0, S), (715.0, 30.0, S)],
            0.0,
            1000.0,
            (0.0, 0.0),
            &|_, _| true,
        );
        assert_eq!(at, vec![Some(685.0), None]);
    }

    /// Where the trace crosses a name's row at its line, the name ends at
    /// the line on the left if that is clear, else starts at it on the
    /// right; crossed on both sides, it isn't named (its line's hover
    /// names it) rather than sit on the trace. Beside a facts box in the
    /// right corner, it goes left of its line.
    #[test]
    fn a_short_plots_name_takes_a_clear_side() {
        let names = [(700.0, 30.0, S)];
        // The trace in the row from `lo` to `hi`.
        let crossing = |lo: f32, hi: f32| move |a: f32, b: f32| b < lo || a > hi;
        let at = inside(&names, 0.0, 1000.0, (0.0, 0.0), &crossing(660.0, 700.0));
        assert_eq!(at, vec![Some(705.0)], "right of its line");
        let at = inside(&names, 0.0, 1000.0, (0.0, 0.0), &crossing(700.0, 760.0));
        assert_eq!(at, vec![Some(665.0)], "left of its line");
        let at = inside(&names, 0.0, 1000.0, (0.0, 0.0), &|_, _| false);
        assert_eq!(
            at,
            vec![None],
            "crossed both sides: unnamed, not on the trace"
        );
        // The facts box in the right corner: a name it would touch ends at
        // its line, left of it, away from the box.
        let at = inside(
            &[(790.0, 30.0, S)],
            0.0,
            1000.0,
            (800.0, 1000.0),
            &|_, _| true,
        );
        assert_eq!(at, vec![Some(756.0)]);
        // Drop crossed on both sides is unnamed; Peak, 20 pt after it and
        // crossed at its line and on its right, isn't named left of its
        // line over Drop's, where it would read as Drop's name.
        let at = inside(
            &[(700.0, 30.0, S), (720.0, 20.0, S)],
            0.0,
            1000.0,
            (0.0, 0.0),
            &|a, b| b < 684.0 || (a > 690.0 && b < 722.0) || a > 736.0,
        );
        assert_eq!(at, vec![None, None]);
        // 60 pt after it, clear of Drop's line, it is.
        let at = inside(
            &[(700.0, 30.0, S), (760.0, 20.0, S)],
            0.0,
            1000.0,
            (0.0, 0.0),
            &|a, b| b < 684.0 || (a > 690.0 && b < 705.0) || (a > 712.0 && b < 760.0) || a > 775.0,
        );
        assert_eq!(at, vec![None, Some(735.0)]);
    }

    /// Inside a short plot strong names are placed first: a faint name
    /// that would crowd a strong one is the one left unnamed, though it
    /// comes first left to right.
    #[test]
    fn inside_a_short_plot_the_strong_name_keeps_its_place() {
        let none = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        let at = inside(
            &[(200.0, 60.0, F), (240.0, 60.0, S)],
            0.0,
            1000.0,
            none,
            &|_, _| true,
        );
        assert_eq!(at, vec![None, Some(210.0)]);
        let at = inside(
            &[(100.0, 60.0, F), (240.0, 60.0, S)],
            0.0,
            1000.0,
            none,
            &|_, _| true,
        );
        assert_eq!(at, vec![Some(70.0), Some(210.0)]);
    }

    /// A lane is one row until a name goes a row out; the second row
    /// then stands a full line clear of the first, so a name a row out
    /// never reads as part of the one under it (#1764).
    #[test]
    fn a_second_row_stands_a_full_line_clear() {
        assert_eq!(lane_h(1), ROW_H);
        assert_eq!(lane_h(2), LANE);
        assert_eq!(row_off(1) - row_off(0) - ROW_H, NAME_CLEAR);
    }

    /// Names beside a map go where core's column rule puts them: a
    /// wheel's on its line, a mesh's making way with the gap clear, in
    /// their lines' order (#1764).
    #[test]
    fn names_beside_a_map_keep_a_clear_gap() {
        let at = stack(
            &[(100.0, 26.0, Rank::Strong), (110.0, 39.0, Rank::Faint)],
            0.0,
            400.0,
        );
        assert!((at[0] - 87.0).abs() < 1.0, "{at:?}");
        assert!((at[1] - (at[0] + 26.0 + NAME_CLEAR)).abs() < 1e-3, "{at:?}");
    }

    #[test]
    fn wheels_have_short_names_for_the_maps() {
        assert_eq!(wheel_short("centre wheel"), "2nd Wheel");
        assert_eq!(wheel_short("fourth wheel"), "4th Wheel");
        assert_eq!(wheel_short("escape wheel"), "Esc Wheel");
        assert_eq!(wheel_short("barrel"), "Barrel");
        assert_eq!(wheel_short("great wheel"), "Great Wheel");
        assert_eq!(title_case("escape wheel"), "Escape Wheel");
    }

    /// A lane of one row: names centred on their lines; one that would
    /// touch slides past the name there, right where it fits, else left.
    #[test]
    fn in_a_lane_of_one_row_a_crowding_name_slides_along() {
        // Apart: both centred.
        assert_eq!(
            place_row(&[(100.0, 40.0, S), (300.0, 40.0, S)], 0.0, 500.0),
            vec![80.0, 280.0]
        );
        // Drop 20 pt right of Unlock: it slides right, a gap past it.
        assert_eq!(
            place_row(&[(100.0, 40.0, S), (120.0, 40.0, S)], 0.0, 500.0),
            vec![80.0, 132.0]
        );
        // At the right edge there's no room to its right: it goes left.
        assert_eq!(
            place_row(&[(470.0, 40.0, S), (490.0, 40.0, S)], 0.0, 500.0),
            vec![450.0, 398.0]
        );
    }

    /// A note beside a point: tried above right first, then round the
    /// point and a row up; never where the trace crosses it; and kept
    /// where it was while that stays clear, though an earlier place has
    /// come clear.
    #[test]
    fn a_point_note_goes_in_the_nearest_clear_space_and_stays() {
        let dot = egui::pos2(100.0, 100.0);
        let size = egui::vec2(40.0, ROW_H);
        let spots = beside_spots(dot, size, 0.0);
        assert_eq!(spots[0].min, egui::pos2(108.0, 100.0 - 8.0 - ROW_H));
        assert_eq!(spots[1].max.x, 92.0);
        assert_eq!(spots[2].min, egui::pos2(108.0, 108.0));
        assert_eq!(spots[3].min.y, 108.0);
        assert_eq!(spots[4].min.y, spots[0].min.y - ROW_H);
        // Up a row at a time, right and left, as far as the plot's top.
        assert_eq!(spots.len(), 4 + 2 * 5);
        assert!(spots[13].min.y >= 0.0);

        // A trace rising to the right through the dot crosses above right
        // and below left; the note goes above left.
        let trace = [egui::pos2(0.0, 200.0), dot, egui::pos2(200.0, 0.0)];
        assert!(crosses(spots[0], &trace));
        assert!(!crosses(spots[1], &trace));
        assert!(crosses(spots[3], &trace));
        let clear = |r: egui::Rect| !crosses(r, &trace);
        assert_eq!(beside_place(&spots, &clear, None), Some(1));

        // Taken below right last frame and still clear there: it stays.
        assert_eq!(beside_place(&spots, &clear, Some(2)), Some(2));
        // Where the trace now crosses its place, it moves.
        assert_eq!(beside_place(&spots, &clear, Some(0)), Some(1));
        // Nowhere clear: none, and the note is the dot's hover.
        assert_eq!(beside_place(&spots, &|_| false, Some(1)), None);
    }

    /// A trace crosses a note's place only where one of its segments
    /// passes through it, not where it passes by.
    #[test]
    fn a_trace_crosses_a_place_only_through_it() {
        let r = egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(20.0, 20.0));
        let by = [egui::pos2(0.0, 25.0), egui::pos2(30.0, 25.0)];
        let through = [egui::pos2(0.0, 15.0), egui::pos2(30.0, 15.0)];
        let corner = [egui::pos2(0.0, 0.0), egui::pos2(30.0, 30.0)];
        let flat_inside = [egui::pos2(12.0, 12.0), egui::pos2(18.0, 12.0)];
        assert!(!crosses(r, &by));
        assert!(crosses(r, &through));
        assert!(crosses(r, &corner));
        assert!(crosses(r, &flat_inside));
        assert!(!crosses(r, &[]));
    }

    /// A plot keeps a note's room above its marked point: the point sits
    /// that far below the top, and a top already higher stays.
    #[test]
    fn a_plot_keeps_room_above_its_marked_point() {
        let top = room_above(0.0, 10.0, 10.3, 200.0);
        let px = (top - 10.0) / top * 200.0;
        assert!((px - f64::from(NOTE_ROOM)).abs() < 1e-3, "{px}");
        assert_eq!(room_above(0.0, 10.0, 20.0, 200.0), 20.0);
    }

    /// What a pointer held at `at` for a few frames shows: every text
    /// painted, tooltips among them, with `draw` drawing the hovers.
    fn shown_at(at: egui::Pos2, draw: &dyn Fn(&mut egui::Ui)) -> Vec<String> {
        fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        for i in 0..6 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 400.0),
                )),
                events: if i == 0 {
                    vec![egui::Event::PointerMoved(at)]
                } else {
                    Vec::new()
                },
                time: Some(f64::from(i) + 1.0),
                ..Default::default()
            };
            let o = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui));
            });
            out.clear();
            o.shapes.iter().for_each(|c| texts(&c.shape, &mut out));
        }
        out.retain(|t| t.ends_with(" says"));
        out
    }

    /// In a short plot, over a name that another line runs through, only
    /// the name's hover shows; along that line, away from the name, the
    /// line's (#1986). Main's box round a line and its name took both over
    /// the name.
    #[test]
    fn over_a_name_a_line_runs_through_only_the_names_hover_shows() {
        let frame = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(600.0, 200.0));
        let id = egui::Id::new("names");
        // The mesh named at 90, the wheel's line at 95 through the mesh's
        // name, the wheel's name further on.
        let inside = |ui: &mut egui::Ui| {
            let g = |n: &str| {
                ui.painter()
                    .layout_no_wrap(n.into(), egui::FontId::default(), Color32::WHITE)
            };
            let placed = vec![
                (60.0, "Mesh".to_string(), Some(90.0), g("Mesh")),
                (95.0, "Wheel".to_string(), Some(300.0), g("Wheel")),
            ];
            inside_hovers(ui, frame, &placed, &|n| format!("{n} says"), id);
        };
        let name = inside_rect(frame, 90.0, 10.0);
        let on_name = egui::pos2(95.0, name.center().y);
        assert!(name.contains(on_name));
        assert_eq!(shown_at(on_name, &inside), ["Mesh says"]);
        assert_eq!(shown_at(egui::pos2(95.0, 180.0), &inside), ["Wheel says"]);
    }

    /// A note's leader never runs over another note: where the first
    /// place's plate is clear but its leader crosses another note, the
    /// note takes the next place (#2129).
    #[test]
    fn a_leader_keeps_off_another_note() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let frame = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
        let t = egui_plot::PlotTransform::new(
            frame,
            egui_plot::PlotBounds::from_min_max([0.0, 0.0], [400.0, 300.0]),
            egui::Vec2b::new(false, false),
        );
        let place = |avoid: &[egui::Rect]| {
            let mut out = None;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let colour = crate::theme::pal(ui).text;
                    let id = egui::Id::new(("leader", avoid.len()));
                    out = beside_lines(
                        ui,
                        &t,
                        (&[[200.0, 150.0]], "a note", colour),
                        &[],
                        avoid,
                        Color32::BLACK,
                        false,
                        id,
                    );
                });
            });
            out.expect("placed")
        };
        let dot = t.position_from_point(&egui_plot::PlotPoint::new(200.0, 150.0));
        // Alone: above right, its leader running up and right.
        let (plate, _) = place(&[]);
        assert!(plate.left() > dot.x && plate.bottom() < dot.y, "{plate:?}");
        // Another note on that leader only, clear of the plate.
        let other = egui::Rect::from_min_size(dot + egui::vec2(3.0, -5.0), egui::vec2(2.0, 2.0));
        assert!(!other.intersects(plate));
        let (moved, leader) = place(&[other]);
        assert!(!crosses(other, &leader), "{leader:?} over {other:?}");
        assert!(moved.right() < dot.x, "{moved:?}");
    }

    /// A note along a line keeps the point it took last frame while it
    /// is still clear there, though an earlier point is clear too, so
    /// the line's name doesn't hop from frame to frame.
    #[test]
    fn a_note_along_a_line_keeps_last_frames_point() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let frame = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
        let t = egui_plot::PlotTransform::new(
            frame,
            egui_plot::PlotBounds::from_min_max([0.0, 0.0], [400.0, 300.0]),
            egui::Vec2b::new(false, false),
        );
        let ats = [[100.0, 150.0], [300.0, 150.0]];
        let id = egui::Id::new("along");
        let place = || {
            let mut out = None;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let colour = crate::theme::pal(ui).text;
                    out = beside_lines(
                        ui,
                        &t,
                        (&ats, "a line", colour),
                        &[],
                        &[],
                        Color32::BLACK,
                        false,
                        id,
                    );
                });
            });
            out.expect("placed").0
        };
        let half = t
            .position_from_point(&egui_plot::PlotPoint::new(200.0, 150.0))
            .x;
        // Nothing held: the first point.
        assert!(place().right() < half);
        // The second point held from last frame and still clear: it stays.
        ctx.data_mut(|d| d.insert_temp(id, Some((1u8, 0u8))));
        assert!(place().left() > half);
        assert!(place().left() > half, "kept on the next frame too");
        // A held point no longer on the line: back to the first.
        ctx.data_mut(|d| d.insert_temp(id, Some((5u8, 0u8))));
        assert!(place().right() < half);
    }

    /// A name reaches far, its leader long and over lines, only where no
    /// point has a clear place near: in a mesh of lines around its one
    /// point it sits past the mesh, though the short reach draws nothing
    /// there; given a second point with room, it takes that one with a
    /// short leader (Trevor 197 on #2793).
    #[test]
    fn a_name_reaches_far_only_where_no_point_has_room_near() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let frame = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 300.0));
        let t = egui_plot::PlotTransform::new(
            frame,
            egui_plot::PlotBounds::from_min_max([0.0, 0.0], [700.0, 300.0]),
            egui::Vec2b::new(false, false),
        );
        // A mesh 6 apart reaching past the longest short leader on each
        // side of (150, 150), across the plot's height.
        let reach = f64::from(LEADER_MAX) + 20.0;
        let (lo, hi) = (150.0 - reach, 150.0 + reach);
        let steps = (2.0 * reach / 6.0) as usize;
        let mut mesh: Vec<Vec<[f64; 2]>> = (0..=steps)
            .map(|k| lo + 6.0 * k as f64)
            .map(|x| vec![[x, 0.0], [x, 300.0]])
            .collect();
        mesh.extend((0..=50).map(|k| vec![[lo, 6.0 * f64::from(k)], [hi, 6.0 * f64::from(k)]]));
        let lines: Vec<&[[f64; 2]]> = mesh.iter().map(Vec::as_slice).collect();
        let place = |ats: &[[f64; 2]], far: bool| {
            let mut out = None;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let colour = crate::theme::pal(ui).text;
                    let id = egui::Id::new(("far", ats.len(), far));
                    let note = (ats, "a name", colour);
                    out = if far {
                        beside_lines_far(ui, &t, note, &lines, &[], Color32::BLACK, id)
                    } else {
                        beside_lines(ui, &t, note, &lines, &[], Color32::BLACK, false, id)
                    };
                });
            });
            out
        };
        let screen = |x: f64| t.position_from_point_x(x);
        let caught = [[150.0, 150.0]];
        assert!(place(&caught, false).is_none(), "no short place");
        let (plate, [dot, near]) = place(&caught, true).expect("reached far");
        assert!(plate.left() > screen(hi), "{plate:?} past the mesh");
        assert!(dot.distance(near) > LEADER_MAX, "{dot:?} to {near:?}");
        // A second point clear of the mesh: near it, its leader short.
        let (plate, [dot, near]) = place(&[[150.0, 150.0], [600.0, 150.0]], true).expect("near");
        assert!(
            plate.left() > screen(500.0),
            "{plate:?} by the second point"
        );
        assert!(dot.distance(near) <= LEADER_MAX);
    }

    /// Two segments cross where they pass through or touch each other,
    /// not where they lie apart, side by side, or along one line.
    #[test]
    fn segments_cross_only_where_they_meet() {
        let p = egui::pos2;
        let x = [p(0.0, 10.0), p(10.0, 0.0)];
        assert!(segments_cross([p(0.0, 0.0), p(10.0, 10.0)], x));
        // Touching at an end counts.
        assert!(segments_cross(
            [p(0.0, 0.0), p(10.0, 0.0)],
            [p(10.0, 0.0), p(10.0, 10.0)]
        ));
        // Apart, though their lines would meet past an end: either way
        // round, and either one short.
        assert!(!segments_cross([p(0.0, 0.0), p(4.0, 4.0)], x));
        assert!(!segments_cross(x, [p(6.0, 6.0), p(9.0, 9.0)]));
        assert!(!segments_cross([p(6.0, 6.0), p(9.0, 9.0)], x));
        // Side by side.
        assert!(!segments_cross(
            [p(0.0, 0.0), p(10.0, 0.0)],
            [p(0.0, 5.0), p(10.0, 5.0)]
        ));
        // Along one line.
        assert!(!segments_cross(
            [p(0.0, 0.0), p(10.0, 0.0)],
            [p(5.0, 0.0), p(15.0, 0.0)]
        ));
        // A leader of no length crosses nothing.
        assert!(!segments_cross([p(5.0, 5.0), p(5.0, 5.0)], x));
    }

    /// Where names don't all fit, the one among the most crowded lines goes
    /// first, a faint one before a strong one; a column just tall enough
    /// for them all holds them all (#4347).
    #[test]
    fn the_names_left_out_are_where_lines_crowd() {
        let at = |ys: [f32; 5], ranks: [Rank; 5]| [0, 1, 2, 3, 4].map(|i| (ys[i], 12.0, ranks[i]));
        let all = 5.0 * 12.0 + 4.0 * NAME_CLEAR;
        let crowded = at([0.0, 100.0, 120.0, 135.0, 300.0], [S; 5]);
        assert_eq!(fitting(&crowded, all), [true; 5]);
        let four = [true, true, false, true, true];
        assert_eq!(fitting(&crowded, all - 1.0), four);
        // Whatever order they come in.
        let turned = at([300.0, 135.0, 0.0, 120.0, 100.0], [S; 5]);
        assert_eq!(fitting(&turned, all - 1.0), [true, true, true, false, true]);
        let faint = at([0.0, 100.0, 120.0, 135.0, 300.0], [F, S, S, S, S]);
        assert_eq!(fitting(&faint, all - 1.0), [false, true, true, true, true]);
    }

    /// The pointer on a line whose name was left out still says it (#4347).
    #[test]
    fn a_line_left_unnamed_is_named_by_its_hover() {
        let frame = egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(300.0, 40.0));
        let ys = [45.0, 60.0, 75.0];
        let lines = ys.map(|y| Across {
            y,
            name: format!("Name {y}"),
            rank: S,
            ink: Color32::WHITE,
            hover: format!("Hover {y}"),
        });
        for y in ys {
            let ctx = egui::Context::default();
            crate::theme::install(&ctx);
            ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
            let mut said = String::new();
            for n in 0..6 {
                let input = egui::RawInput {
                    time: Some(f64::from(n)),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 200.0),
                    )),
                    events: vec![egui::Event::PointerMoved(egui::pos2(150.0, y))],
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        lane_right(ui, frame, &lines, egui::Id::new("lane"));
                    });
                });
                said = String::new();
                for c in &out.shapes {
                    if let egui::Shape::Text(t) = &c.shape {
                        said += t.galley.text();
                        said += "|";
                    }
                }
            }
            assert!(!said.contains("Name 60"), "{y}: {said}");
            assert!(said.contains(&format!("Hover {y}")), "{y}: {said}");
        }
    }
}
