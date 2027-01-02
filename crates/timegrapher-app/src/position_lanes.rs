//! The Positions Test's charts (#1729, Hugh's layout, Peter's approval of
//! 14 Nov): core's position line for each measure, stacked, each on its
//! own value axis. The value runs along the bottom; each position is a
//! dot on a lane of its own, named in the position's teal, the lanes in
//! two groups, Horizontal then Vertical. The three averages are grey
//! dashed lines named above the plot by the rule every named line in the
//! app follows. On a test after full wind, each position's full-wind
//! figure is a hollow dot with an arrow to this test's where the two
//! compare, and a key says which is which. No position is ever joined to another (Norm's chart
//! rule). The hovered position is ringed in every chart, and its figure
//! is in each chart's title row.

use crate::marks::{self, Named, Rank};
use crate::steady::series_colour;
use crate::strength::{self, Grid, Strength};
use crate::theme;
use eframe::egui;
use timegrapher_core::position_line::{kept_axis, pm_bar, test_lines, PositionLine};
use timegrapher_core::session::{Position, PositionGroup, ReadOn, SourcedFigures};

/// The height of each chart's title row, points.
const TITLE_H: f32 = 18.0;
/// The least height of a lane, points; lanes grow to fill the pane up to
/// [`LANE_MAX_H`].
const LANE_H: f32 = 15.0;
const LANE_MAX_H: f32 = 24.0;
/// The gap between the Horizontal and the Vertical lanes, in lanes.
const GROUP_GAP: f32 = 0.8;
/// The height under each chart for its values, points.
const AXIS_H: f32 = 20.0;
/// The gap between one chart's axis and the next one's title row, points.
const CHART_GAP: f32 = 16.0;
/// A dot's radius, and the hover's ring round it, points.
const DOT_R: f32 = 4.5;
const RING_R: f32 = 7.5;
/// The gap between the group names, the codes and the plot, points.
const NAME_GAP: f32 = 10.0;
/// The room right of the plot for the last tick's half label and the
/// unit after it, points.
const UNIT_W: f32 = 52.0;

/// Where the pane keeps the hovered position, from the table or a chart,
/// for the next frame to draw.
pub fn hover_id() -> egui::Id {
    egui::Id::new("positions hover")
}

/// Where a pane keeps the position being worked on now, for its tables'
/// wash and its pictures' lit names (Hugh 129 on #2967, point 5): set by
/// the pane each frame before it draws them ([`set_now`]).
fn now_id() -> egui::Id {
    egui::Id::new("position worked on now")
}

/// The position being worked on now, for this frame's tables and
/// pictures: a guided test's step while it settles or is measured, else
/// a free take's Current Position while it listens ([`worked_on`]).
pub fn set_now(ctx: &egui::Context, now: Option<Position>) {
    ctx.data_mut(|d| d.insert_temp(now_id(), now));
}

/// The position [`set_now`] kept for this frame, if any.
pub fn now(ctx: &egui::Context) -> Option<Position> {
    ctx.data(|d| d.get_temp::<Option<Position>>(now_id()))
        .flatten()
}

/// The position being worked on (Hugh 129's spec on #2967): with sound
/// coming in (`listening`), a guided test's step while it settles or is
/// measured, never between steps; with no test, the free take's Current
/// Position (`free`). Nothing on an opened take or when not listening.
pub fn worked_on(
    listening: bool,
    test: Option<(Position, Option<crate::guided::Phase>)>,
    free: Position,
) -> Option<Position> {
    use crate::guided::Phase;
    if !listening {
        return None;
    }
    match test {
        Some((p, Some(Phase::Settling(_) | Phase::Measuring(_)))) => Some(p),
        Some(_) => None,
        None => Some(free),
    }
}

/// The light share of the position teal a row being worked on is washed
/// in: at 10% the light theme's grey text keeps 4.6:1 (Hugh 129 on
/// #2967).
pub const WASH: f32 = 0.10;

/// The wash itself: the position teal at [`WASH`].
pub fn wash(pal: &theme::Palette) -> egui::Color32 {
    pal.positions.gamma_multiply(WASH)
}

/// The room round a lit name inside its teal, points across and down.
const LIT_PAD_X: f32 = 3.0;
pub(crate) const LIT_PAD_Y: f32 = 1.0;

/// A position's name lit as the Current Position card lights its button
/// (Hugh 129 on #2967): solid position teal behind it, [`theme::ON_TEAL`]
/// text. Gives the teal's rect.
pub fn lit_galley(
    painter: &egui::Painter,
    at: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
    pal: &theme::Palette,
) -> egui::Rect {
    let text = egui::Rect::from_min_size(at, galley.size());
    let back = text.expand2(egui::vec2(LIT_PAD_X, LIT_PAD_Y));
    painter.rect_filled(
        back,
        egui::CornerRadius::same(theme::CONTROL_RADIUS - 2),
        pal.positions,
    );
    painter.galley(at, galley, theme::ON_TEAL);
    back
}

/// A grid's row colours: the striping every table has, but the grid row
/// `washed` (counted from the grid's first row, its header) washed in the
/// position teal in place of its stripe, never over it.
pub fn row_colours(
    ui: &egui::Ui,
    washed: Option<usize>,
) -> impl Fn(usize, &egui::Style) -> Option<egui::Color32> + Send + Sync + 'static {
    let wash = wash(theme::pal(ui));
    move |row, style| {
        if Some(row) == washed {
            Some(wash)
        } else {
            (row % 2 == 1).then_some(style.visuals.faint_bg_color)
        }
    }
}

/// Where a table puts the position whose row is under the pointer this
/// frame.
pub fn table_hover_id() -> egui::Id {
    egui::Id::new("positions table hover")
}

/// Where the pane keeps its tables' widest width, for the next frame.
fn table_w_id() -> egui::Id {
    egui::Id::new("positions tables width")
}

/// A table of the pane `w` wide: the pane's body is as wide as its widest
/// table, so the charts beside it never cut one off.
pub fn note_table_w(ui: &egui::Ui, w: f32) {
    ui.data_mut(|d| {
        let was: f32 = d.get_temp(table_w_id()).unwrap_or_default();
        d.insert_temp(table_w_id(), was.max(w));
    });
}

/// A table's position rows: the hovered position's row outlined (#1729),
/// and the row under the pointer kept for the pane. `codes` are each
/// row's position, `tops` each row's top and then the foot of the last,
/// across `x`, `gap` between rows.
pub fn table_rows(
    ui: &egui::Ui,
    (x, gap): (egui::Rangef, f32),
    codes: &[&'static str],
    tops: &[f32],
) {
    rows_hovered(ui, (x, gap), (codes, tops), (hover_id(), table_hover_id()));
}

/// [`table_rows`] for any pane's rows: each keyed by `codes`, the hovered
/// key read from `hover` and the key under the pointer kept in `table`.
pub fn rows_hovered<K>(
    ui: &egui::Ui,
    (x, gap): (egui::Rangef, f32),
    (codes, tops): (&[K], &[f32]),
    (hover, table): (egui::Id, egui::Id),
) where
    K: Copy + PartialEq + Send + Sync + 'static,
{
    let pal = theme::pal(ui);
    let half = gap / 2.0;
    let hover: Option<K> = ui.data(|d| d.get_temp(hover)).flatten();
    let rows: Vec<(K, egui::Rect)> = codes
        .iter()
        .zip(tops.windows(2))
        .map(|(&c, w)| {
            let y = egui::Rangef::new(w[0] - half, w[1] - half);
            (c, egui::Rect::from_x_y_ranges(x.expand(4.0), y))
        })
        .collect();
    if let Some((_, r)) = rows.iter().find(|(c, _)| Some(*c) == hover) {
        ui.painter().rect_stroke(
            *r,
            egui::CornerRadius::same(2),
            egui::Stroke::new(1.0_f32, pal.text_secondary),
            egui::StrokeKind::Inside,
        );
    }
    let Some(pointer) = ui.ctx().pointer_hover_pos() else {
        return;
    };
    if !theme::pointer_on(ui.ctx(), ui.layer_id(), ui.clip_rect()) {
        return;
    }
    if let Some((c, _)) = rows.iter().find(|(_, r)| r.contains(pointer)) {
        ui.data_mut(|d| d.insert_temp(table, Some(*c)));
    }
}

/// A pane's frame starts with no table row under the pointer: the
/// tables' [`rows_hovered`] put one in `table` as they draw.
pub fn no_row_hovered<K>(ui: &egui::Ui, table: egui::Id)
where
    K: Copy + Send + Sync + 'static,
{
    ui.data_mut(|d| d.insert_temp(table, None::<K>));
}

/// A pane's frame ends by keeping in `hover`, for the next frame to
/// draw, the key whose table row is under the pointer, else the one
/// under it on the pane's `chart` (#1729, #2175): the one merge every
/// test pane with a table and a picture uses. Repaints when it changes.
pub fn keep_hovered<K>(ui: &egui::Ui, (hover, table): (egui::Id, egui::Id), chart: Option<K>)
where
    K: Copy + PartialEq + Send + Sync + 'static,
{
    let (was, row) = ui.data(|d| {
        (
            d.get_temp::<Option<K>>(hover).flatten(),
            d.get_temp::<Option<K>>(table).flatten(),
        )
    });
    let now = row.or(chart);
    if now != was {
        ui.data_mut(|d| d.insert_temp(hover, now));
        ui.ctx().request_repaint();
    }
}

/// `lines` on the axes their charts drew last frame, each kept while it
/// still frames the line's values (core's [`kept_axis`], #2346), so a
/// figure read again a tenth off never moves its chart's axis.
fn kept(ui: &egui::Ui, lines: &[PositionLine]) -> Vec<PositionLine> {
    lines
        .iter()
        .map(|line| {
            let id = egui::Id::new(("positions axis", line.title));
            let held: Option<[f64; 3]> = ui.data(|d| d.get_temp(id)).flatten();
            let mut line = line.clone();
            if let Some(extent) = line.extent {
                line.axis = kept_axis(line.series, held, &extent);
            }
            ui.data_mut(|d| d.insert_temp(id, line.axis));
            line
        })
        .collect()
}

/// The pane's `body` (its tables and notes) in the scroll `area`, with
/// the charts of `lines` beside it, or above it where the pane is too
/// narrow for both (#1729); the position hovered in either marked in
/// both. `head` is drawn over whichever comes first, scrolling with it.
/// Gives what the body gave.
pub fn beside<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    lines: &[PositionLine],
    head: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    // Its bars take room of their own, never over a row (#3908).
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    let lines = kept(ui, lines);
    let refs: Vec<&PositionLine> = lines.iter().collect();
    let hover: Option<&'static str> = ui.data(|d| d.get_temp(hover_id())).flatten();
    no_row_hovered::<&'static str>(ui, table_hover_id());
    let room = ui.available_rect_before_wrap();
    // As wide as last frame's widest table, then measured again.
    let widest: f32 = ui.data(|d| d.get_temp(table_w_id())).unwrap_or_default();
    ui.data_mut(|d| d.insert_temp(table_w_id(), 0.0_f32));
    let body_w = crate::guided::TABLE_W.max(widest) + ui.spacing().scroll.allocated_width();
    let gap = 2.0 * theme::GAP;
    let (out, at) = if refs.is_empty() {
        (
            area.show(ui, |ui| {
                head(ui);
                body(ui)
            })
            .inner,
            None,
        )
    } else if room.width() - body_w - gap >= crate::reserve::CHARTS_MIN_W {
        // The table at its own width, scrolling alone; the charts the
        // pane's height, or their least in a column that scrolls.
        let split = room.left() + body_w;
        let left = egui::Rect::from_x_y_ranges(room.left()..=split, room.y_range());
        let column = egui::Rect::from_x_y_ranges(split + gap..=room.right(), room.y_range());
        let out = ui
            .scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
                area.show(ui, |ui| {
                    head(ui);
                    body(ui)
                })
                .inner
            })
            .inner;
        let high = column.height().max(read_h(&refs));
        let at = ui
            .scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                crate::theme::scroll(egui::ScrollArea::vertical())
                    .id_salt("positions charts scroll")
                    .auto_shrink([false, false])
                    .max_height(column.height())
                    .show(ui, |ui| {
                        let bar = if high > column.height() {
                            ui.spacing().scroll.allocated_width()
                        } else {
                            0.0
                        };
                        let size = egui::vec2(ui.available_width() - bar, high);
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        stack(ui, rect, &refs, hover)
                    })
                    .inner
            })
            .inner;
        ui.allocate_rect(room, egui::Sense::hover());
        (out, at)
    } else {
        area.show(ui, |ui| {
            head(ui);
            let size = egui::vec2(ui.available_width(), read_h(&refs));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let at = stack(ui, rect, &refs, hover);
            ui.add_space(theme::GAP);
            (body(ui), at)
        })
        .inner
    };
    keep_hovered(ui, (hover_id(), table_hover_id()), at);
    out
}

/// A test's figures and the list it ran, as core's [`test_lines`] takes
/// them.
pub type Listed<'a> = (&'a [SourcedFigures], &'a [Position]);

/// The position lines the pane draws, one for each measure `shown` that
/// has a figure: core's [`test_lines`] for this test's `figures` of its
/// list at `wind_h`, the 45° stops in `more`, and the full-wind test's
/// `full` of its own list, with what the two were read on, each state its
/// table's (Norm 203 on #3150).
/// Their lanes go in the table's order after ([`in_rows_order`]).
pub fn lines(
    figures: Listed,
    more: &[SourcedFigures],
    (wind_h, full): (Option<f64>, Option<(Listed, &[ReadOn; 2])>),
    shown: [bool; 3],
) -> Vec<PositionLine> {
    let full = full.map(|((f, list), on)| (f, list, on));
    let all = test_lines(wind_h, figures, more, full);
    [all.rate, all.amplitude, all.beat_error]
        .into_iter()
        .zip(shown)
        .filter(|(l, on)| *on && l.axis.is_some())
        .map(|(l, _)| l)
        .collect()
}

/// `lines` with their lanes in the order of `rows`, those of the table
/// beside them: a test's as it ran, or the card's (#3694). Each group is
/// kept together, and a stop not in `rows` goes after them in core's
/// order (Hugh on #1864).
pub fn in_rows_order(mut lines: Vec<PositionLine>, rows: &[Position]) -> Vec<PositionLine> {
    let at = |code: &str| rows.iter().position(|p| p.common() == code);
    for line in &mut lines {
        // A stable sort, so stops not in the rows keep core's order.
        line.lanes.sort_by_key(|l| {
            (
                PositionGroup::ALL.iter().position(|g| *g == l.group),
                at(l.position).is_none(),
                at(l.position),
            )
        });
    }
    lines
}

/// Each lane's place down the plot, in lanes from the top: the
/// Horizontal lanes, a gap, then the Vertical ones.
fn lane_ys(line: &PositionLine) -> Vec<f64> {
    let mut y = 0.0;
    let mut last = None;
    line.lanes
        .iter()
        .map(|l| {
            if last.is_some_and(|g| g != l.group) {
                y += f64::from(GROUP_GAP);
            }
            last = Some(l.group);
            let at = y;
            y += 1.0;
            at
        })
        .collect()
}

/// A chart's height in lanes, its half lane above and below included.
fn lanes_tall(line: &PositionLine) -> f64 {
    lane_ys(line).last().map_or(1.0, |y| y + 1.0)
}

/// The height of a chart's parts other than its lanes, points: its title
/// row, the names over its plot and its values under it.
fn chrome_h() -> f32 {
    TITLE_H + marks::ROW_H + marks::LANE_GAP + AXIS_H
}

/// The height `lines` need to read well, stacked.
pub fn read_h(lines: &[&PositionLine]) -> f32 {
    let n = lines.len() as f32;
    lines
        .iter()
        .map(|l| chrome_h() + lanes_tall(l) as f32 * LANE_H)
        .sum::<f32>()
        + (n - 1.0).max(0.0) * CHART_GAP
}

/// The names positions are shown in (#1994).
fn names(ui: &egui::Ui) -> crate::app::position::Names {
    crate::app::position::names(ui.ctx())
}

/// A lane's code, core's stable one (DU, CU, 1H30), as shown in `names`:
/// "9 Down" in Hour Down.
fn shown_code(code: &str, names: crate::app::position::Names) -> String {
    timegrapher_core::session::Position::parse(code)
        .map_or_else(|| code.to_string(), |p| p.short_in(names))
}

/// The group names' and the codes' column widths, the same for every
/// chart so their plots line up.
fn name_widths(ui: &egui::Ui, lines: &[&PositionLine]) -> (f32, f32) {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let wide = |t: &str, f: &egui::FontId| {
        ui.fonts_mut(|fo| {
            fo.layout_no_wrap(t.to_string(), f.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    let groups = PositionGroup::ALL
        .iter()
        .map(|g| wide(g.name(), &body))
        .fold(0.0, f32::max);
    let codes = lines
        .iter()
        .flat_map(|l| &l.lanes)
        .map(|l| wide(&shown_code(l.position, names(ui)), &small))
        .fold(0.0, f32::max);
    (groups, codes)
}

/// The charts in `rect`, stacked, the position `hover` ringed in each.
/// Gives the position under the pointer, if any.
pub fn stack(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    lines: &[&PositionLine],
    hover: Option<&str>,
) -> Option<&'static str> {
    let (groups_w, codes_w) = name_widths(ui, lines);
    let gutter = groups_w + NAME_GAP + codes_w + NAME_GAP / 2.0;
    // The lanes grow to share the height, up to a limit, so a short test
    // doesn't stretch thin across a tall pane.
    let tall: f64 = lines.iter().map(|l| lanes_tall(l)).sum();
    let n = lines.len() as f32;
    let spare = rect.height() - n * chrome_h() - (n - 1.0).max(0.0) * CHART_GAP;
    let lane_h = (spare / tall as f32).clamp(LANE_H, LANE_MAX_H);
    let mut top = rect.top();
    let mut under = None;
    let keyed = lines.iter().position(|l| l.key.is_some());
    for (i, line) in lines.iter().enumerate() {
        let h = chrome_h() + lanes_tall(line) as f32 * lane_h;
        let area = egui::Rect::from_x_y_ranges(rect.x_range(), top..=top + h);
        let at = one(
            ui,
            area,
            line,
            (gutter, groups_w, lane_h),
            hover,
            (i == 0, keyed == Some(i)),
        );
        under = under.or(at);
        top += h + CHART_GAP;
    }
    under
}

/// One chart in `area`: its title row, the averages' names, the lanes
/// and their names, and the values under it. The `first` chart names the
/// hovered position in its title row, and the `keyed` one holds the key. Gives the
/// position under the pointer.
fn one(
    ui: &mut egui::Ui,
    area: egui::Rect,
    line: &PositionLine,
    (gutter, groups_w, lane_h): (f32, f32, f32),
    hover: Option<&str>,
    (first, keyed): (bool, bool),
) -> Option<&'static str> {
    let [lo, hi, step] = line.axis?;
    let pal = theme::pal(ui);
    let ink = series_colour(line.series, pal);
    let title = egui::Rect::from_x_y_ranges(area.x_range(), area.top()..=area.top() + TITLE_H);
    let plot_top = title.bottom() + marks::ROW_H + marks::LANE_GAP;
    let tall = lanes_tall(line);
    let plot_rect = egui::Rect::from_x_y_ranges(
        area.left() + gutter..=area.right() - UNIT_W,
        plot_top..=plot_top + tall as f32 * lane_h + AXIS_H,
    );
    let ys = lane_ys(line);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(plot_rect));
    let resp = plot(&mut child, line, (lo, hi, step), tall);
    let t = resp.transform;
    let frame = *t.frame();
    let at = |v: f64, y: f64| t.position_from_point(&egui_plot::PlotPoint::new(v, -y));
    let painter = ui.painter_at(frame.expand(RING_R + 1.0));
    for (l, &y) in line.lanes.iter().zip(&ys) {
        let Some(v) = l.value else { continue };
        let now = at(v, y);
        // The ± as a bar through the dot along the value axis, as the
        // Dynamic Poise picture draws its points' (#2085).
        if let Some([lo, hi]) = pm_bar(line.series, l) {
            let bar = [at(lo, y), at(hi, y)];
            painter.line_segment(bar, egui::Stroke::new(theme::PM_BAR_W, ink));
        }
        if let Some(w) = l.full_wind {
            let was = at(w, y);
            arrow(&painter, was, now, ink);
            painter.circle(was, DOT_R - 0.75, pal.card, egui::Stroke::new(1.5_f32, ink));
        }
        painter.circle_filled(now, DOT_R, ink);
        if hover == Some(l.position) {
            painter.circle_stroke(now, RING_R, egui::Stroke::new(1.5_f32, pal.text));
        }
    }
    lane_names(ui, frame, line, &ys, (groups_w, lane_h, area.left()));
    let named: Vec<Named> = line
        .averages
        .iter()
        .map(|a| Named {
            x: at(a.value, 0.0).x,
            name: a.name.to_string(),
            rank: Rank::Faint,
            ink: strength::colour(Strength::CallOut, pal),
            hover: a.hover.clone(),
        })
        .collect();
    marks::lane_above_stack(
        ui,
        frame,
        &named,
        ui.id().with(("position averages", line.title)),
    );
    title_row(ui, title, line, hover, (first, keyed));
    // The unit at the value axis's right end (Hugh's rule 7), clear of
    // the last tick's label, which is centred on the end.
    let signed = line.series == timegrapher_core::steadiness::SeriesKind::Rate;
    let last = crate::hour_steps::tick_label(signed, hi, step);
    let half = ui
        .painter()
        .layout_no_wrap(last, egui::TextStyle::Body.resolve(ui.style()), pal.text)
        .size()
        .x
        / 2.0;
    ui.painter().text(
        egui::pos2(frame.right() + half + 6.0, frame.bottom() + AXIS_H / 2.0),
        egui::Align2::LEFT_CENTER,
        line.unit,
        egui::TextStyle::Small.resolve(ui.style()),
        pal.text_secondary,
    );
    // The position under the pointer: the lane nearest it, over the plot
    // or its names.
    let pointer = ui.ctx().pointer_hover_pos()?;
    let lanes = egui::Rect::from_x_y_ranges(area.left()..=frame.right(), frame.y_range());
    if !lanes.contains(pointer) || !theme::pointer_on(ui.ctx(), ui.layer_id(), ui.clip_rect()) {
        return None;
    }
    let y = -t.value_from_position(pointer).y;
    line.lanes
        .iter()
        .zip(&ys)
        .min_by(|a, b| (a.1 - y).abs().total_cmp(&(b.1 - y).abs()))
        .map(|(l, _)| l.position)
}

/// The plot: the value axis along the bottom and the averages' dashed
/// lines; the dots are painted over it.
fn plot(
    ui: &mut egui::Ui,
    line: &PositionLine,
    (lo, hi, step): (f64, f64, f64),
    tall: f64,
) -> egui_plot::PlotResponse<()> {
    use egui_plot::{Plot, VLine};
    let pal = theme::pal(ui);
    let signed = line.series == timegrapher_core::steadiness::SeriesKind::Rate;
    // A grid line along each lane, as the mock draws them.
    let lanes: Vec<egui_plot::GridMark> = lane_ys(line)
        .into_iter()
        .map(|y| egui_plot::GridMark {
            value: -y,
            step_size: 1.0,
        })
        .collect();
    let grid = Grid::new(
        move |g| crate::hour_steps::value_marks(g, Some([lo, hi, step]), &[80.0, 60.0]),
        move |_| lanes.clone(),
    );
    let plot = grid
        .on(Plot::new(("position line", line.title)))
        .height(ui.available_height())
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .show_x(false)
        .show_y(false)
        .show_axes([true, false])
        .default_x_bounds(lo, hi)
        .default_y_bounds(-tall + 0.5, 0.5)
        .x_axis_formatter(move |m, _| crate::hour_steps::tick_label(signed, m.value, m.step_size));
    plot.show(ui, |p| {
        grid.draw(p, pal);
        for a in &line.averages {
            p.vline(
                VLine::new(a.name, a.value)
                    .color(strength::colour(Strength::CallOut, pal))
                    .width(strength::CALL_OUT_W)
                    .style(strength::dashed()),
            );
        }
    })
}

/// An arrow from `from` to the dot at `to`, ending at the dot's edge.
fn arrow(painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2, ink: egui::Color32) {
    let d = to - from;
    let len = d.length();
    if len < 2.0 * DOT_R + 6.0 {
        return;
    }
    let dir = d / len;
    let tip = to - dir * (DOT_R + 1.0);
    let start = from + dir * DOT_R;
    let side = egui::vec2(-dir.y, dir.x) * 3.5;
    painter.line_segment([start, tip - dir * 5.0], egui::Stroke::new(1.0_f32, ink));
    painter.add(egui::Shape::convex_polygon(
        vec![tip, tip - dir * 6.0 + side, tip - dir * 6.0 - side],
        ink,
        egui::Stroke::NONE,
    ));
}

/// Each lane's code in the position's teal beside the plot, and each
/// group's name at its first lane, from `left`.
fn lane_names(
    ui: &egui::Ui,
    frame: egui::Rect,
    line: &PositionLine,
    ys: &[f64],
    (groups_w, lane_h, left): (f32, f32, f32),
) {
    let pal = theme::pal(ui);
    let painter = ui.painter();
    let top = frame.top() + lane_h / 2.0;
    let mut last = None;
    // The lane of the position being worked on now lit (Hugh 129 on #2967).
    let now = now(ui.ctx()).map(|p| p.common());
    for (l, &y) in line.lanes.iter().zip(ys) {
        let at = top + y as f32 * lane_h;
        let code = shown_code(l.position, names(ui));
        let font = egui::TextStyle::Small.resolve(ui.style());
        let name_at = egui::pos2(left + groups_w + NAME_GAP, at);
        if now == Some(l.position) {
            let galley = painter.layout_no_wrap(code, font, theme::ON_TEAL);
            let min = egui::Align2::LEFT_CENTER
                .anchor_size(name_at, galley.size())
                .min;
            lit_galley(painter, min, galley, pal);
        } else {
            painter.text(
                name_at,
                egui::Align2::LEFT_CENTER,
                code,
                font,
                pal.positions,
            );
        }
        if last != Some(l.group) {
            painter.text(
                egui::pos2(left, at),
                egui::Align2::LEFT_CENTER,
                l.group.name(),
                egui::TextStyle::Body.resolve(ui.style()),
                pal.text_secondary,
            );
        }
        last = Some(l.group);
    }
}

/// A chart's title row in `band`: its name over the lanes' names,
/// the hovered position's figure after it in its colour (named in the
/// `first` chart), and in the `keyed` chart, the first with a comparison,
/// the key at the right.
fn title_row(
    ui: &egui::Ui,
    band: egui::Rect,
    line: &PositionLine,
    hover: Option<&str>,
    (first, keyed): (bool, bool),
) {
    let pal = theme::pal(ui);
    let ink = series_colour(line.series, pal);
    let painter = ui.painter().with_clip_rect(band);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let y = band.center().y;
    let name = painter.text(
        egui::pos2(band.left(), y),
        egui::Align2::LEFT_CENTER,
        line.title,
        font.clone(),
        pal.text_secondary,
    );
    if let Some(l) = hover.and_then(|h| line.lanes.iter().find(|l| l.position == h)) {
        // The name once, in the first chart's title (Hugh on #1785).
        let words = if first {
            l.named_in(names(ui)).hover
        } else {
            l.figures.clone()
        };
        painter.text(
            egui::pos2(name.right() + 8.0, y),
            egui::Align2::LEFT_CENTER,
            words,
            font.clone(),
            ink,
        );
    }
    let Some([solid, hollow]) = line.key.filter(|_| keyed) else {
        return;
    };
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut x = band.right();
    for (words, filled) in [(hollow, false), (solid, true)] {
        let r = painter.text(
            egui::pos2(x, y),
            egui::Align2::RIGHT_CENTER,
            words,
            small.clone(),
            pal.text_secondary,
        );
        let dot = egui::pos2(r.left() - DOT_R - 4.0, y);
        if filled {
            painter.circle_filled(dot, DOT_R, ink);
        } else {
            painter.circle(dot, DOT_R - 0.75, pal.card, egui::Stroke::new(1.5_f32, ink));
        }
        x = dot.x - DOT_R - 16.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::session::{FigureSes, Position, StateIndices};
    use timegrapher_core::steadiness::SeriesKind;

    fn state(rates: &[(Position, f64)]) -> StateIndices {
        let figures: Vec<_> = rates
            .iter()
            .map(|&(p, r)| (p, Some(r), Some(300.0), Some(0.1), None, FigureSes::NONE))
            .collect();
        timegrapher_core::session::sourced_indices_over(None, &figures, &Position::TEN)
    }

    /// This Take's charts list their lanes in the order the table beside
    /// them lists its rows, the card's (DU DD CU CD CL CR), not core's
    /// Witschi order (CD CL CU CR), the 45° stops after the six (Walter,
    /// Hugh on #1864).
    #[test]
    fn the_charts_list_the_positions_as_the_tables_do() {
        use timegrapher_core::session::Position as P;
        let figure = |p: P, r: f64| -> SourcedFigures {
            (p, Some(r), Some(280.0), Some(0.2), None, FigureSes::NONE)
        };
        // In core's own order, as a take gives them.
        let six: Vec<SourcedFigures> = P::ALL
            .iter()
            .enumerate()
            .map(|(i, &p)| figure(p, i as f64))
            .collect();
        let more: Vec<SourcedFigures> = P::HALF_HOURS.iter().map(|&p| figure(p, 1.0)).collect();
        let card = crate::guided::card_order();
        let table: Vec<&str> = card.iter().map(|p| p.common()).collect();
        assert_eq!(table, ["DU", "DD", "CU", "CD", "CL", "CR"]);
        let lines = lines((&six, &P::ALL), &more, (None, None), [true; 3]);
        for line in in_rows_order(lines, &card) {
            let lanes: Vec<&str> = line.lanes.iter().map(|l| l.position).collect();
            assert_eq!(lanes[..6], table[..], "{lanes:?}");
            let stops: Vec<&str> = P::HALF_HOURS.iter().map(|p| p.common()).collect();
            assert_eq!(lanes[6..], stops[..], "{lanes:?}");
            // The groups stay whole: Horizontal, then Vertical.
            assert!(
                line.lanes
                    .windows(2)
                    .all(|w| w[0].group == w[1].group || w[0].group == PositionGroup::Horizontal),
                "{lanes:?}"
            );
        }
    }

    /// The pane keeps each chart's axis from frame to frame while it
    /// frames the figures: an amplitude read 199.0° then 199.1°, where a
    /// fresh axis re-centres, draws on one axis (#2346); a figure that
    /// would leave it moves it.
    #[test]
    fn a_chart_keeps_its_axis_as_its_figure_moves_a_tenth() {
        let amp = |a: f64| {
            let figures = [(
                Position::CH,
                Some(2.0),
                Some(a),
                Some(0.1),
                None,
                FigureSes::NONE,
            )];
            let s = timegrapher_core::session::sourced_indices_over(None, &figures, &Position::TEN);
            timegrapher_core::position_line::position_line(&s, None, SeriesKind::Amplitude)
        };
        let reads = [199.0, 199.1, 199.0, 199.1, 199.0];
        assert_ne!(amp(199.0).axis, amp(199.1).axis, "a fresh axis flips");
        let ctx = egui::Context::default();
        let mut drawn = Vec::new();
        for a in reads.into_iter().chain([230.0]) {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    drawn.push(kept(ui, &[amp(a)])[0].axis.expect("an axis"));
                });
            });
        }
        let far = drawn.pop().expect("the far read");
        assert!(drawn.iter().all(|a| *a == drawn[0]), "{drawn:?}");
        assert_eq!(Some(drawn[0]), amp(199.0).axis, "the first frame's own");
        assert!(far[0] < 230.0 && 230.0 < far[1], "{far:?}");
    }

    /// The pane itself keeps each of its three charts' axes, each by its
    /// own measure, frame to frame: rate, amplitude and beat error each
    /// read a tenth (a hundredth of a ms) either side of where a fresh
    /// axis moves draw on their first frame's axes throughout (Vernon on
    /// #2772).
    #[test]
    fn the_pane_keeps_each_charts_axis_by_its_own_measure() {
        let read = |k: u32| {
            let t = f64::from(k % 2);
            let figures = [(
                Position::CH,
                Some(17.0 + 0.1 * t),
                Some(199.0 + 0.1 * t),
                Some(0.3 + 0.01 * t),
                Some(timegrapher_core::session::BeatErrorSource::Unlock),
                FigureSes::NONE,
            )];
            let s = timegrapher_core::session::sourced_indices_over(None, &figures, &Position::TEN);
            [
                SeriesKind::Rate,
                SeriesKind::Amplitude,
                SeriesKind::BeatError,
            ]
            .map(|kind| timegrapher_core::position_line::position_line(&s, None, kind))
        };
        let first = read(0);
        for (a, b) in first.iter().zip(read(1).iter()) {
            assert_ne!(a.axis, b.axis, "{:?}: a fresh axis flips", a.series);
        }
        let ctx = egui::Context::default();
        for k in 0..6 {
            let lines = read(k);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    beside(
                        ui,
                        theme::scroll(egui::ScrollArea::vertical()),
                        &lines,
                        |_| (),
                        |_| (),
                    );
                });
            });
            for line in &first {
                let id = egui::Id::new(("positions axis", line.title));
                let drawn: Option<[f64; 3]> = ctx.data(|d| d.get_temp(id)).flatten();
                assert_eq!(drawn, line.axis, "{:?} at frame {k}", line.series);
            }
        }
    }

    /// A lane's ± is drawn as a bar through its dot along the value axis,
    /// in the measure's colour, 2·pm long on the axis's scale (#2085); a
    /// lane with none draws no bar.
    #[test]
    fn a_lanes_pm_is_a_bar_through_its_dot() {
        let figures = |pm: Option<f64>| -> Vec<SourcedFigures> {
            let ses = FigureSes {
                rate: pm,
                ..FigureSes::NONE
            };
            vec![
                (Position::CH, Some(2.0), Some(280.0), None, None, ses),
                (
                    Position::CB,
                    Some(6.0),
                    Some(280.0),
                    None,
                    None,
                    FigureSes::NONE,
                ),
            ]
        };
        // The bars in the rate's ink, and the dots' centres.
        let drawn = |pm: Option<f64>| {
            let lines = lines(
                (&figures(pm), &Position::ALL),
                &[],
                (None, None),
                [true, false, false],
            );
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 700.0));
            let mut out = None;
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                out = Some(ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        beside(
                            ui,
                            theme::scroll(egui::ScrollArea::vertical()),
                            &lines,
                            |_| (),
                            |_| (),
                        );
                    });
                }));
            }
            let ink = theme::palette(ctx.style().visuals.dark_mode).trace_rate;
            let shapes = out.unwrap().shapes;
            let bars: Vec<[egui::Pos2; 2]> = shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if stroke.color == ink && stroke.width == theme::PM_BAR_W =>
                    {
                        Some(*points)
                    }
                    _ => None,
                })
                .collect();
            let dots: Vec<egui::Pos2> = shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Circle(k) if k.fill == ink => Some(k.center),
                    _ => None,
                })
                .collect();
            (bars, dots, lines[0].axis)
        };
        let (none, dots, _) = drawn(None);
        assert!(none.is_empty(), "no ±, no bar");
        assert_eq!(dots.len(), 2, "{dots:?}");
        let (one, dots, axis) = drawn(Some(0.5));
        let (two, _, axis2) = drawn(Some(1.0));
        assert_eq!(axis, axis2, "the same axis for both");
        assert_eq!((one.len(), two.len()), (1, 1), "{one:?} {two:?}");
        let [a, b] = one[0];
        assert!(
            (a.y - b.y).abs() < 1e-3,
            "along the value axis: {a:?} {b:?}"
        );
        let mid = egui::pos2((a.x + b.x) / 2.0, a.y);
        assert!(
            dots.iter().any(|d| d.distance(mid) < 0.5),
            "through a dot: {mid:?} {dots:?}"
        );
        // Twice the ± draws twice the bar, on the same scale.
        let len = |[a, b]: [egui::Pos2; 2]| (b.x - a.x).abs();
        let ratio = len(two[0]) / len(one[0]);
        assert!((ratio - 2.0).abs() < 0.01, "{ratio}");
    }

    /// The lanes go Horizontal then Vertical, with a gap between the
    /// groups, a lane apart within each.
    #[test]
    fn the_groups_have_a_gap_between_them() {
        let s = state(&[
            (Position::CH, 1.0),
            (Position::CB, 2.0),
            (Position::H3, 3.0),
            (Position::H6, 4.0),
        ]);
        let line = timegrapher_core::position_line::position_line(&s, None, SeriesKind::Rate);
        let ys = lane_ys(&line);
        let gap = f64::from(GROUP_GAP);
        assert_eq!(ys, vec![0.0, 1.0, 2.0 + gap, 3.0 + gap]);
        assert_eq!(lanes_tall(&line), 4.0 + gap);
    }
}

#[cfg(test)]
#[path = "position_lanes_tests.rs"]
mod pane_tests;
