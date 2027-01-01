//! Panes tucked away as tabs on the window's left, right and bottom edges
//! (#4802). The pointer resting on a tab, or a click on it, brings its
//! pane out over the others, which never move for it.
//!
//! A tucked pane is hidden in the tiles, where it keeps its place, and is
//! drawn only while it is out.

use super::*;
use egui::{pos2, Rect};
use serde::{Deserialize, Serialize};

/// How deep an edge's tabs are, points.
const TAB: f32 = 28.0;
/// How far they reach into the window's own margin round the panes, so
/// they take less of the panes' room. What is left beyond them is within
/// egui's reach of a widget (`interact_radius`), so a pointer at the
/// window's very edge is on them.
const REACH: f32 = 8.0;
/// Between the panes and an edge's tabs, as between panes.
const GAP: f32 = 8.0;
/// Between one tab and the next.
const TAB_GAP: f32 = 4.0;
/// A tab's length with its icon alone, and with its name, beside the name.
const ICON_TAB: f32 = 30.0;
const NAMED_TAB: f32 = 42.0;
/// The bar over a pane that is out: its name and its pin.
const HEAD: f32 = 28.0;
/// How long the pointer rests on a tab before its pane comes out, and how
/// long after it leaves both the pane goes back, seconds.
const OUT_AFTER_S: f64 = 0.3;
const BACK_AFTER_S: f64 = 0.4;
/// The part of the panes' width a pane first comes out over from a side,
/// and of their height from the bottom.
const FIRST_W: f32 = 0.4;
const FIRST_H: f32 = 0.45;
/// What a pane that is out always leaves of the panes under it, points.
const LEAVES: f32 = 40.0;

/// An edge of the window panes are tucked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    Left,
    Right,
    Bottom,
}

/// A pane tucked away, as the settings keep it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tucked {
    pub pane: Pane,
    pub edge: Edge,
    /// The width (at the bottom, the height) it was dragged to, points.
    pub size: Option<f32>,
    /// Its tab shows: the pane isn't hidden by its icon or View.
    pub shown: bool,
}

impl Tucked {
    /// The Notes pane where it starts: on the right (#4832).
    pub const NOTES: Tucked = Tucked {
        pane: Pane::Notes,
        edge: Edge::Right,
        size: None,
        shown: true,
    };
}

/// The pane that is out.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Out {
    pane: Pane,
    /// By a click: until its tab is clicked again.
    held: bool,
    /// When the pointer left it and its tab.
    left: Option<f64>,
}

/// A bench's tucked panes.
#[derive(Debug, Default)]
pub(super) struct Tucks {
    kept: Vec<Tucked>,
    out: Option<Out>,
    /// The tab under the pointer, and since when; never old enough to
    /// bring its pane out just after a click put it away.
    over: Option<(Pane, f64)>,
    /// The pane whose – was clicked as the tabs were drawn.
    pub(super) asked: Option<Pane>,
}

impl Edge {
    pub(super) const ALL: [Edge; 3] = [Edge::Left, Edge::Right, Edge::Bottom];

    pub(super) fn at_side(self) -> bool {
        self != Edge::Bottom
    }

    /// The edge a tab let go at `p` is tucked at: `p` past the panes in
    /// `room`, in the window's margin or among the edge's own tabs. Nearer
    /// in, the tab docks among the others ([`super::edge_dock`]).
    fn at(p: egui::Pos2, room: Rect) -> Option<Edge> {
        let deep = Edge::ALL.map(|e| e.depth(p, room));
        let (edge, d) = (Edge::ALL.into_iter().zip(deep)).min_by(|a, b| a.1.total_cmp(&b.1))?;
        (p.y >= room.top() && d < 0.0).then_some(edge)
    }

    /// The edge nearest a pane at `row` among the panes in `room`: a side
    /// before the bottom, but the bottom for one across the whole width.
    fn nearest(row: Rect, room: Rect) -> Edge {
        let far = [
            row.left() - room.left(),
            room.right() - row.right(),
            room.bottom() - row.bottom(),
        ]
        .map(f32::round);
        match far {
            [l, r, _] if l <= 0.0 && r <= 0.0 => Edge::Bottom,
            [l, r, b] if l <= r && l <= b => Edge::Left,
            [_, r, b] if r <= b => Edge::Right,
            _ => Edge::Bottom,
        }
    }

    /// The strip of `bench` its tabs sit in.
    fn strip(self, bench: Rect) -> Rect {
        let b = bench;
        match self {
            Edge::Left => {
                Rect::from_x_y_ranges(b.left() - REACH..=b.left() - REACH + TAB, b.y_range())
            }
            Edge::Right => {
                Rect::from_x_y_ranges(b.right() + REACH - TAB..=b.right() + REACH, b.y_range())
            }
            Edge::Bottom => {
                Rect::from_x_y_ranges(b.x_range(), b.bottom() + REACH - TAB..=b.bottom() + REACH)
            }
        }
    }

    /// Where a pane `size` wide (at the bottom, high) comes out over the
    /// panes in `room`.
    pub(super) fn out(self, room: Rect, size: f32) -> Rect {
        let mut r = room;
        match self {
            Edge::Left => r.max.x = r.min.x + size,
            Edge::Right => r.min.x = r.max.x - size,
            Edge::Bottom => r.min.y = r.max.y - size,
        }
        r
    }

    /// How far `p` is in from this edge of `room`.
    pub(super) fn depth(self, p: egui::Pos2, room: Rect) -> f32 {
        match self {
            Edge::Left => p.x - room.left(),
            Edge::Right => room.right() - p.x,
            Edge::Bottom => room.bottom() - p.y,
        }
    }

    /// The inner edge of `rect`, a pane out from this one: what a drag
    /// takes hold of.
    fn handle(self, rect: Rect) -> Rect {
        let mut r = rect;
        match self {
            Edge::Left => r.min.x = r.max.x,
            Edge::Right => r.max.x = r.min.x,
            Edge::Bottom => r.max.y = r.min.y,
        }
        r.expand(3.0)
    }
}

impl Tucked {
    /// How wide (at the bottom, how high) it comes out over `room`: as it
    /// was dragged, no less than `least` and never over all of it.
    fn size_in(&self, room: Rect, least: f32) -> f32 {
        let (all, first) = match self.edge.at_side() {
            true => (room.width(), FIRST_W),
            false => (room.height(), FIRST_H),
        };
        let size = self.size.unwrap_or(all * first);
        size.max(least).min(all - LEAVES)
    }
}

impl Tucks {
    /// The panes `kept` tucked in the settings, each hidden in `tiles` and
    /// none twice.
    pub(super) fn from_kept(kept: Vec<Tucked>, tiles: &mut Tiles<Pane>) -> Self {
        let mut t = Self::default();
        for k in kept {
            if tiles.find_pane(&k.pane).is_some() && t.of(k.pane).is_none() {
                set_pane_visible(tiles, k.pane, false);
                t.kept.push(k);
            }
        }
        t
    }

    /// The tucked panes of a layout never changed: Notes, on the right.
    pub(super) fn starting() -> Self {
        let mut t = Self::default();
        t.tuck_notes();
        t
    }

    /// The Notes pane, hidden among the panes, tucked where it starts.
    pub(super) fn tuck_notes(&mut self) {
        if self.of(Pane::Notes).is_none() {
            self.kept.push(Tucked::NOTES);
        }
    }

    pub(super) fn kept(&self) -> Vec<Tucked> {
        self.kept.clone()
    }

    fn of(&self, pane: Pane) -> Option<&Tucked> {
        self.kept.iter().find(|t| t.pane == pane)
    }

    /// Whether `pane` has its tab on an edge.
    pub(super) fn has_tab(&self, pane: Pane) -> bool {
        self.of(pane).is_some_and(|t| t.shown)
    }

    /// The edge `pane` is out from.
    pub(super) fn out_from(&self, pane: Pane) -> Option<Edge> {
        self.out.filter(|o| o.pane == pane)?;
        self.of(pane).map(|t| t.edge)
    }

    /// Show or hide a tucked `pane`'s tab; false if it isn't tucked.
    pub(super) fn show(&mut self, pane: Pane, on: bool) -> bool {
        let Some(t) = self.kept.iter_mut().find(|t| t.pane == pane) else {
            return false;
        };
        t.shown = on;
        self.out = self.out.filter(|o| on || o.pane != pane);
        true
    }

    /// Hold a tucked `pane` out, as a click on its tab does; false if it
    /// isn't tucked.
    pub(super) fn hold_out(&mut self, pane: Pane) -> bool {
        let tucked = self.show(pane, true);
        if tucked {
            self.out = Some(Out {
                pane,
                held: true,
                left: None,
            });
        }
        tucked
    }

    /// Bring a tucked `pane` out, unless it is, to go back by itself.
    pub(super) fn come_out(&mut self, pane: Pane) {
        if self.has_tab(pane) && self.out_from(pane).is_none() {
            self.out = Some(Out {
                pane,
                held: false,
                left: None,
            });
        }
    }

    /// `pane` tucked at `edge`, from the panes or from another edge. Its
    /// size stays from one side to the other.
    fn tuck(&mut self, pane: Pane, edge: Edge) {
        let was = self.of(pane).copied();
        self.take_out(pane);
        self.kept.push(Tucked {
            pane,
            edge,
            size: was
                .filter(|w| w.edge.at_side() == edge.at_side())
                .and_then(|w| w.size),
            shown: true,
        });
        // Its tab may land under the pointer that let it go.
        self.over = Some((pane, f64::INFINITY));
    }

    fn take_out(&mut self, pane: Pane) {
        self.kept.retain(|t| t.pane != pane);
        self.out = self.out.filter(|o| o.pane != pane);
    }

    /// The tabs at `edge`, in order.
    fn at(&self, edge: Edge) -> Vec<Pane> {
        (self.kept.iter())
            .filter(|t| t.shown && t.edge == edge)
            .map(|t| t.pane)
            .collect()
    }

    /// The panes' room in `bench`, clear of the edges with tabs.
    fn room(&self, bench: Rect) -> Rect {
        let mut r = bench;
        let deep = |e| match self.at(e).is_empty() {
            true => 0.0,
            false => TAB - REACH + GAP,
        };
        r.min.x += deep(Edge::Left);
        r.max.x -= deep(Edge::Right);
        r.max.y -= deep(Edge::Bottom);
        r
    }

    /// The pointer `over` a tab, or on none: its pane comes out once it
    /// has rested there, unless a button is down or a pane is held out.
    fn rest(&mut self, ctx: &egui::Context, over: Option<Pane>) {
        let (now, down) = ctx.input(|i| (i.time, i.pointer.any_down()));
        let Some(pane) = over.filter(|_| !down) else {
            self.over = None;
            return;
        };
        let since = self.over.filter(|o| o.0 == pane).map_or(now, |o| o.1);
        self.over = Some((pane, since));
        if self.out.is_some_and(|o| o.held || o.pane == pane) {
            return;
        }
        if now - since < OUT_AFTER_S {
            repaint_in(ctx, since + OUT_AFTER_S - now);
        } else {
            self.come_out(pane);
        }
    }

    /// A click on `pane`'s tab: held out, or put away if it was held.
    fn click(&mut self, pane: Pane) {
        if self.out.is_some_and(|o| o.held && o.pane == pane) {
            self.out = None;
            self.over = Some((pane, f64::INFINITY));
        } else {
            self.hold_out(pane);
        }
    }

    /// The pane that is out goes back once the pointer has been `away`
    /// from it and its tab a while, unless it is held.
    fn leave(&mut self, ctx: &egui::Context, away: bool) {
        let Some(out) = self.out.as_mut().filter(|o| !o.held) else {
            return;
        };
        if !away {
            out.left = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let left = *out.left.get_or_insert(now);
        if now - left < BACK_AFTER_S {
            repaint_in(ctx, left + BACK_AFTER_S - now);
        } else {
            self.out = None;
        }
    }
}

fn repaint_in(ctx: &egui::Context, s: f64) {
    if s.is_finite() {
        ctx.request_repaint_after(Duration::from_secs_f64(s.max(0.0)));
    }
}

/// The edge the pointer is at, past the panes in `room` or past the window.
fn edge_under(ctx: &egui::Context, room: Rect) -> Option<Edge> {
    Edge::at(ctx.input(|i| i.pointer.interact_pos())?, room)
}

impl TimegrapherApp {
    fn tucks(&mut self) -> &mut Tucks {
        &mut self.bench.panes_view.tucks
    }

    /// The panes, with the tucked ones' tabs along the window's edges and
    /// the one that is out over them.
    pub(super) fn dock_ui(&mut self, ui: &mut egui::Ui) {
        let bench = ui.available_rect_before_wrap();
        let over = self.edge_tabs(ui, bench);
        let room = self.tucks().room(bench);
        let mut inner = ui.new_child(egui::UiBuilder::new().id_salt("panes").max_rect(room));
        let tiles = &self.bench.panes_view.panes.tiles;
        if !Pane::ALL.iter().any(|&p| pane_visible(tiles, p)) {
            // In the middle, its lines not stretched to one width.
            let middle = egui::Layout::centered_and_justified(egui::Direction::TopDown)
                .with_cross_justify(false);
            inner.with_layout(middle, |ui| {
                ui.label(RichText::new(ALL_TUCKED).size(15.0).weak());
            });
        }
        self.tiles_ui(&mut inner, bench);
        ui.advance_cursor_after_rect(bench);
        self.tucked_out(ui, room, over);
    }

    /// The edge a pane's tab, dragged from the panes, would be tucked at,
    /// marked.
    pub(super) fn tuck_under(
        &self,
        ui: &egui::Ui,
        dragged: Option<Pane>,
        bench: Rect,
    ) -> Option<(Pane, Edge)> {
        let room = self.bench.panes_view.tucks.room(bench);
        let at = dragged.zip(edge_under(ui.ctx(), room));
        if let Some((_, edge)) = at {
            dock::mark_drop(ui, edge.strip(bench));
        }
        at
    }

    /// Tuck `pane` away at `edge`. Its place among the panes stays its own.
    pub(super) fn tuck(&mut self, pane: Pane, edge: Edge) {
        self.undrag(pane);
        set_pane_visible(&mut self.bench.panes_view.panes.tiles, pane, false);
        self.tucks().tuck(pane, edge);
    }

    /// The pane whose – was clicked, tucked at the edge nearest it.
    pub(super) fn tuck_asked(&mut self, room: Rect) {
        let Some(pane) = self.tucks().asked.take() else {
            return;
        };
        // Its tab row's place: one behind another tab has none of its own.
        let tiles = &self.bench.panes_view.panes.tiles;
        let row = (tiles.find_pane(&pane)).and_then(|id| tiles.rect(tiles.parent_of(id)?));
        let edge = row.map_or(Edge::Bottom, |r| Edge::nearest(r, room));
        self.tuck(pane, edge);
    }

    /// Bring the pane of a test that begins forward. One tucked away stays
    /// so where a plan went on to the test by itself, with nobody pressing
    /// anything.
    pub(super) fn reveal_begun(&mut self, pane: Pane) {
        let by_itself = self.plan_step_under_way().is_some_and(|i| i > 0);
        if !(by_itself && self.tucks().show(pane, true)) {
            self.reveal_pane(pane);
        }
    }

    /// Put a tucked `pane` back among the others, where it was.
    fn put_back(&mut self, pane: Pane) {
        self.tucks().take_out(pane);
        self.reveal_pane(pane);
    }

    /// The tabs along `bench`'s edges, and what the pointer does to them.
    /// Returns the tab under it.
    fn edge_tabs(&mut self, ui: &mut egui::Ui, bench: Rect) -> Option<Pane> {
        let room = self.tucks().room(bench);
        let (mut over, mut clicked, mut moved) = (None, None, None);
        for edge in Edge::ALL {
            let panes = self.tucks().at(edge);
            for (pane, rect, named) in tab_places(ui, &panes, edge, bench, room) {
                let out = self.tucks().out_from(pane).is_some();
                let r = edge_tab(ui, pane, (edge, rect), named, out);
                // A tab just put here isn't hovered in its first frame, and
                // must not count as rested on afresh in its second.
                let put = self.tucks().over == Some((pane, f64::INFINITY));
                let reach = ui.style().interaction.interact_radius;
                let on_it = |p| r.rect.expand(reach).contains(p);
                if r.hovered() || put && ui.ctx().pointer_hover_pos().is_some_and(on_it) {
                    over = Some(pane);
                }
                if r.clicked() {
                    clicked = Some(pane);
                }
                if r.dragged() || r.drag_stopped() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    let to = edge_under(ui.ctx(), room).filter(|&to| to != edge);
                    if let Some(to) = to {
                        dock::mark_drop(ui, to.strip(bench));
                    }
                    if r.drag_stopped() && !e_stop::drag_let_go(ui.ctx()) {
                        moved = to.map(|to| (pane, to));
                    }
                }
            }
        }
        self.tucks().rest(ui.ctx(), over);
        if let Some(pane) = clicked {
            self.tucks().click(pane);
        }
        if let Some((pane, to)) = moved {
            self.tuck(pane, to);
        }
        over
    }

    /// The pane that is out, over the panes in `room`; `over` is the tab
    /// under the pointer.
    fn tucked_out(&mut self, ui: &egui::Ui, room: Rect, over: Option<Pane>) {
        let Some(t) = (self.tucks().out).and_then(|o| self.tucks().of(o.pane).copied()) else {
            return;
        };
        let least = match t.edge.at_side() {
            true => MIN_PANE_W,
            // Its toolbar and one plot, where it has said what they need.
            false => (self.bench.panes_view.pane_need.get(&t.pane))
                .map_or(MIN_PANE_H, |need| (need + HEAD).max(MIN_PANE_H)),
        };
        let rect = t.edge.out(room, t.size_in(room, least));
        let ctx = ui.ctx();
        let id = egui::Id::new("tucked pane out");
        let layer = egui::LayerId::new(egui::Order::Middle, id);
        egui::Area::new(id)
            .order(layer.order)
            .fixed_pos(rect.min)
            // Drawn at `rect`, not moved for the size it had.
            .constrain(false)
            .show(ctx, |ui| {
                ui.advance_cursor_after_rect(rect);
                // The area's first pass only measures it.
                if !ui.is_sizing_pass() {
                    self.tucked_pane(ui, &t, rect);
                    self.tucked_resize(ui, &t, rect, room);
                }
            });
        // Not while a menu opened from it is open, a field in it is being
        // typed in, or its picture is being saved.
        let typing = (ctx.memory(|m| m.focused()))
            .and_then(|f| ctx.read_response(f))
            .is_some_and(|r| r.layer_id == layer && ctx.wants_keyboard_input());
        let saving = (self.bench.panes_view.export.as_ref()).is_some_and(|e| e.pane == t.pane);
        let on_it = |p| rect.expand(4.0).contains(p);
        let away = over != Some(t.pane)
            && !ctx.pointer_hover_pos().is_some_and(on_it)
            && !ctx.input(|i| i.pointer.any_down())
            && !egui::Popup::is_any_open(ctx)
            && !typing
            && !saving;
        self.tucks().leave(ctx, away);
    }

    /// `t` drawn in `rect`: its name and its pin, and the pane under them.
    fn tucked_pane(&mut self, ui: &mut egui::Ui, t: &Tucked, rect: Rect) {
        use egui_tiles::Behavior as _;
        let pal = theme::pal(ui);
        // Nothing under it hears the pointer.
        ui.interact(rect, ui.id().with("under"), egui::Sense::click_and_drag());
        let radius = egui::CornerRadius::same(theme::CARD_RADIUS);
        let edge = egui::Stroke::new(1.0_f32, pal.separator);
        ui.painter()
            .add(ui.visuals().popup_shadow.as_shape(rect, radius));
        ui.painter()
            .rect(rect, radius, pal.window, edge, egui::StrokeKind::Outside);
        let (head, body) = rect.split_top_bottom_at_y(rect.top() + HEAD);
        ui.painter().text(
            head.left_center() + Vec2::new(12.0, 0.0),
            egui::Align2::LEFT_CENTER,
            t.pane.title(),
            theme::semibold(12.5),
            pal.text,
        );
        let mut tools = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("tucked tools")
                .max_rect(head.shrink2(Vec2::new(6.0, 1.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let pin = theme::icon_tool(&mut tools, Icon::Pin).on_hover_text(PIN_HINT);
        let mut pane = t.pane;
        let in_body = egui::UiBuilder::new().id_salt(pane).max_rect(body);
        let mut child = ui.new_child(in_body);
        child.set_clip_rect(body.intersect(ui.clip_rect()));
        let _ = dock::PaneBehavior::new(self).pane_ui(&mut child, TileId::from_u64(0), &mut pane);
        if pin.clicked() {
            self.put_back(pane);
        }
    }

    /// The inner edge of `t`, out in `rect`: dragged, it sizes the pane.
    fn tucked_resize(&mut self, ui: &egui::Ui, t: &Tucked, rect: Rect, room: Rect) {
        let handle = t.edge.handle(rect);
        let r = ui
            .interact(handle, ui.id().with("size"), egui::Sense::drag())
            .on_hover_and_drag_cursor(match t.edge.at_side() {
                true => egui::CursorIcon::ResizeHorizontal,
                false => egui::CursorIcon::ResizeVertical,
            });
        let state = match (r.dragged(), r.hovered()) {
            (true, _) => egui_tiles::ResizeState::Dragging,
            (_, true) => egui_tiles::ResizeState::Hovering,
            _ => egui_tiles::ResizeState::Idle,
        };
        let line = handle.shrink(3.0);
        ui.painter()
            .line_segment([line.min, line.max], dock::resize_line(ui.style(), state));
        let at = r.interact_pointer_pos().filter(|_| r.dragged());
        let mine = |k: &&mut Tucked| k.pane == t.pane;
        if let (Some(p), Some(k)) = (at, self.tucks().kept.iter_mut().find(mine)) {
            k.size = Some(t.edge.depth(p, room));
        }
    }
}

/// Where the panes would be, with every one on show tucked away.
const ALL_TUCKED: &str = "Every pane on show is tucked away. Rest the pointer on a tab at the \
     window's edge to see one, or click the tab to hold it out.";

/// What a tucked pane's pin does.
const PIN_HINT: &str = "Put this pane back among the others";

/// Where the tabs of `panes` at `edge` go, and whether they are named: by
/// their icons alone where the edge is too short for the names, and closer
/// yet where it is too short for the icons.
fn tab_places(
    ui: &egui::Ui,
    panes: &[Pane],
    edge: Edge,
    bench: Rect,
    room: Rect,
) -> Vec<(Pane, Rect, bool)> {
    let strip = edge.strip(bench);
    // Beside the panes' cards, clear of the row their tabs are in.
    let along = match edge.at_side() {
        true => egui::Rangef::new(room.top() + TAB_BAR_H, room.bottom()),
        false => room.x_range(),
    };
    let names = |p: &Pane| tab_name(ui, *p).size().x + NAMED_TAB;
    let mut long: Vec<f32> = panes.iter().map(names).collect();
    let each = along.span() / panes.len().max(1) as f32;
    let named = long.iter().map(|l| l + TAB_GAP).sum::<f32>() <= along.span();
    if !named {
        long.fill(ICON_TAB.min(each - TAB_GAP));
    }
    let mut from = along.min;
    let place = |(&pane, long): (&Pane, f32)| {
        let run = egui::Rangef::new(from, from + long);
        from = run.max + TAB_GAP;
        let rect = match edge.at_side() {
            true => Rect::from_x_y_ranges(strip.x_range(), run),
            false => Rect::from_x_y_ranges(run, strip.y_range()),
        };
        (pane, rect, named)
    };
    panes.iter().zip(long).map(place).collect()
}

fn tab_name(ui: &egui::Ui, pane: Pane) -> std::sync::Arc<egui::Galley> {
    let ink = Color32::PLACEHOLDER;
    ui.painter()
        .layout_no_wrap(pane.title().into(), theme::semibold(12.5), ink)
}

/// A tucked pane's tab: its icon and, `named`, its name, turned a quarter
/// at a side to read down the right edge and up the left. Lit while its
/// pane is `out`.
fn edge_tab(
    ui: &egui::Ui,
    pane: Pane,
    (edge, rect): (Edge, Rect),
    named: bool,
    out: bool,
) -> egui::Response {
    let pal = theme::pal(ui);
    let id = egui::Id::new(("tucked tab", pane));
    let mut r = ui
        .interact(rect, id, egui::Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let role = egui::WidgetType::Button;
    r.widget_info(|| egui::WidgetInfo::selected(role, true, out, pane.title()));
    let radius = egui::CornerRadius::same(theme::CONTROL_RADIUS);
    let (fill, ink) = match (out, r.hovered()) {
        (true, _) => (pal.accent.gamma_multiply(0.14), pal.accent),
        (_, true) => (pal.control_hover, pal.text_secondary),
        _ => (pal.card, pal.text_secondary),
    };
    ui.painter().rect_filled(rect, radius, pal.card);
    ui.painter().rect_filled(rect, radius, fill);
    let (half, name) = (ICON_TAB / 2.0, ICON_TAB - 1.0);
    let quarter = std::f32::consts::FRAC_PI_2;
    let (icon, at, angle) = match edge {
        _ if !named => (rect.center(), None, 0.0),
        Edge::Bottom => (
            pos2(rect.left() + half, rect.center().y),
            Some(pos2(rect.left() + name, rect.center().y)),
            0.0,
        ),
        Edge::Right => (
            pos2(rect.center().x, rect.top() + half),
            Some(pos2(rect.center().x, rect.top() + name)),
            quarter,
        ),
        Edge::Left => (
            pos2(rect.center().x, rect.bottom() - half),
            Some(pos2(rect.center().x, rect.bottom() - name)),
            -quarter,
        ),
    };
    crate::icons::draw(
        ui.painter(),
        Rect::from_center_size(icon, Vec2::splat(18.0)),
        pane_icon(pane),
        ink,
    );
    match at {
        Some(at) => {
            let name = tab_name(ui, pane);
            // From the middle of the name's start, turned with it.
            let up = egui::emath::Rot2::from_angle(angle) * Vec2::new(0.0, name.size().y / 2.0);
            let shape = egui::epaint::TextShape::new(at - up, name, ink).with_angle(angle);
            ui.painter().add(shape);
        }
        None => r = r.on_hover_text(pane.title()),
    }
    r
}

#[cfg(test)]
#[path = "tucked_tests.rs"]
mod tests;
