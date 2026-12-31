//! The dock: the panes' tiles, their tab rows and the tab rows' arrows.

use super::*;
use egui_tiles::{Container, Tile};

impl TimegrapherApp {
    /// The panes' tiles, drawn, each tab row kept to panes (#2213). A tab
    /// let go on an edge of `bench` tucks its pane there (#4802), and one
    /// just inside the edge takes that side (#4803).
    pub(super) fn tiles_ui(&mut self, ui: &mut egui::Ui, bench: egui::Rect) {
        let room = ui.max_rect();
        let mut panes =
            std::mem::replace(&mut self.bench.panes_view.panes, Tree::empty("panes-swap"));
        repair_tabs(&mut panes);
        mend_tabs(&mut panes, None);
        let need = self.bench.panes_view.pane_need.clone();
        keep_room(
            &mut panes.tiles,
            |p| need.get(&p).copied(),
            &self.bench.panes_view.panes_dragged,
        );
        let before = shares_of(&panes.tiles);
        // The tile a drop in this frame lets go of: egui_tiles still names
        // it until the frame ends.
        let dragged = panes.dragged_id(ui.ctx());
        let pane = dragged.and_then(|id| match panes.tiles.get(id) {
            Some(Tile::Pane(p)) => Some(*p),
            _ => None,
        });
        let tuck = self.tuck_under(ui, pane, bench);
        let at = dragged.zip(ui.input(|i| i.pointer.interact_pos()));
        let landing = at.filter(|_| tuck.is_none()).and_then(|(id, p)| {
            let tab = |id| ui.ctx().data(|d| d.get_temp(tab_rect_id(id)));
            edge_dock::landing(&panes, id, p, room, tab, |p| need.get(&p).copied())
        });
        if let Some(place) = landing.as_ref().and_then(|l| l.mark) {
            mark_drop(ui, place);
        }
        let dropped = ui.input(|i| i.pointer.any_released());
        let ours = tuck.is_some() || landing.is_some();
        // The tiles as they were, for egui_tiles drops the tab in them too.
        let kept = (ours && dropped).then(|| panes.clone());
        let mut behavior = PaneBehavior::new(self);
        behavior.ours = ours;
        panes.ui(&mut behavior, ui);
        panes = kept.unwrap_or(panes);
        // Shares changed while drawn were dragged by hand: they stand.
        for (id, s) in shares_of(&panes.tiles) {
            if before.get(&id).is_some_and(|b| *b != s) {
                self.bench.panes_view.panes_dragged.insert(id);
            }
        }
        let dropped = dropped && !e_stop::drag_let_go(ui.ctx());
        if let Some(l) = landing.filter(|_| dropped) {
            panes = l.tree;
            // A line a pane joins shares its room out afresh.
            if let Some(line) = l.line {
                self.bench.panes_view.panes_dragged.remove(&line);
            }
        }
        mend_tabs(&mut panes, dragged);
        self.bench.panes_view.panes = panes;
        if let Some((pane, edge)) = tuck.filter(|_| dropped) {
            self.tuck(pane, edge);
        }
        self.tuck_asked(room);
        // It shows another tab, which would take these panes while they
        // were out of the bench (Walter 305 on #4704).
        if std::mem::take(&mut self.bench.test.run_down_asked) {
            self.open_run_down();
        }
    }

    /// A "Hid …" note goes once its pane shows again (#3367).
    pub(super) fn drop_hid_note(&mut self) {
        let tiles = &self.bench.panes_view.panes.tiles;
        let shown = |(m, error): &(String, bool)| {
            !error && (Pane::ALL.iter()).any(|&p| *m == hid_note(p) && pane_visible(tiles, p))
        };
        if self.message.as_ref().is_some_and(shown) {
            self.message = None;
        }
    }
}

/// What the status line says when a tab's × hides its pane: the View menu
/// is on the bar at every width, its icon not always (#3367).
pub(super) fn hid_note(pane: Pane) -> String {
    format!("Hid {}. {} brings it back.", pane.title(), view_path(pane))
}

/// A pane's tab, hovered: what the × does and where View brings it back.
fn tab_hover(pane: Pane) -> String {
    format!(
        "Drag a tab to move the pane, or beside another to show both. The × hides it; \
         {} brings it back.",
        view_path(pane)
    )
}

/// Where the View menu lists a pane, as the menu nests it: the Analysis
/// panes under their own submenu.
fn view_path(pane: Pane) -> String {
    if Pane::ANALYSIS.contains(&pane) {
        format!("View › Analysis › {}", pane.title())
    } else {
        format!("View › {}", pane.title())
    }
}

/// A tab row holding a row of panes, or tabs of its own, mended to the
/// place the drop's preview showed (#2213). egui_tiles splits the pane a
/// tab is dropped on in place: in a tab row that also holds hidden panes
/// the split stays a tab of that row, titled "Vertical", "Horizontal" or
/// "Tabs", and only one of it and the row's other tabs shows at a time.
pub(super) fn mend_tabs(tree: &mut Tree<Pane>, dropped: Option<TileId>) {
    // One at a time, as each mend can leave the next to find; never
    // more than there are tiles.
    for _ in 0..tree.tiles.len() {
        let found = tree.tiles.iter().find_map(|(&id, tile)| match tile {
            Tile::Container(Container::Tabs(tabs)) => tabs
                .children
                .iter()
                .position(|&c| tree.tiles.get_container(c).is_some())
                .map(|i| (id, i)),
            _ => None,
        });
        let Some((row, at)) = found else {
            return;
        };
        if !mend_row(tree, row, at, dropped) {
            return;
        }
    }
}

/// Mend the tab row `row`'s tab `at`, a container: whether it could.
fn mend_row(tree: &mut Tree<Pane>, row: TileId, at: usize, dropped: Option<TileId>) -> bool {
    let tiles = &tree.tiles;
    let Some(Tile::Container(Container::Tabs(tabs))) = tiles.get(row) else {
        return false;
    };
    let inner = tabs.children[at];
    let others_shown = tabs
        .children
        .iter()
        .any(|&c| c != inner && tiles.is_visible(c));
    let parent = tiles.parent_of(row);
    match tiles.get(inner).cloned() {
        // Tabs dropped into tabs: theirs join the row in their place. The
        // row shows the tab dropped, or the one the inner tabs showed if
        // they were shown, and otherwise keeps the tab it showed.
        Some(Tile::Container(Container::Tabs(t))) => {
            tree.tiles.remove(inner);
            if let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get_mut(row) {
                tabs.children.splice(at..=at, t.children.iter().copied());
                let into = dropped.filter(|d| t.children.contains(d));
                if into.is_some() {
                    tabs.active = into;
                } else if tabs.active == Some(inner) {
                    tabs.active = t.active.or_else(|| t.children.first().copied());
                }
            }
            true
        }
        Some(Tile::Container(Container::Linear(line))) => {
            let into = dropped.filter(|d| line.children.contains(d));
            let pane = match into {
                Some(d) if line.children.len() == 2 => line.children.iter().find(|&&c| c != d),
                _ if !others_shown => line.children.first(),
                _ => None,
            }
            .copied();
            let Some(pane) = pane else {
                // The row wrapped round a line of panes, as dropped on
                // the whole layout: the line keeps its place, and what
                // else the row holds follows it, as a drop past its end.
                if let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get_mut(row) {
                    tabs.children.remove(at);
                    if tabs.active == Some(inner) {
                        tabs.active = dropped
                            .filter(|d| tabs.children.contains(d))
                            .or_else(|| tabs.children.first().copied());
                    }
                }
                put_in_place(tree, parent, row, inner);
                let empty = tree.tiles.get_container(row).is_none_or(|c| c.is_empty());
                if empty {
                    tree.tiles.remove(row);
                } else if let Some(Tile::Container(Container::Linear(line))) =
                    tree.tiles.get_mut(inner)
                {
                    line.add_child(row);
                }
                return true;
            };
            // A drop beside a pane of the row: the split takes the row's
            // place, and the row the pane's place in the split, its
            // hidden panes still beside the pane.
            if let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get_mut(row) {
                tabs.children[at] = pane;
                if tabs.active == Some(inner) {
                    tabs.active = Some(pane);
                }
            }
            put_in_place(tree, parent, row, inner);
            if let Some(Tile::Container(Container::Linear(line))) = tree.tiles.get_mut(inner) {
                for c in &mut line.children {
                    if *c == pane {
                        *c = row;
                    }
                }
                line.shares.replace_with(pane, row);
            }
            true
        }
        _ => false,
    }
}

/// `new` in `old`'s place in `parent`, or as the root.
pub(super) fn put_in_place(
    tree: &mut Tree<Pane>,
    parent: Option<TileId>,
    old: TileId,
    new: TileId,
) {
    let Some(parent) = parent else {
        tree.root = Some(new);
        return;
    };
    match tree.tiles.get_mut(parent) {
        Some(Tile::Container(Container::Linear(line))) => {
            for c in &mut line.children {
                if *c == old {
                    *c = new;
                }
            }
            line.shares.replace_with(old, new);
        }
        Some(Tile::Container(Container::Tabs(tabs))) => {
            for c in &mut tabs.children {
                if *c == old {
                    *c = new;
                }
            }
            if tabs.active == Some(old) {
                tabs.active = Some(new);
            }
        }
        _ => {}
    }
}

pub(super) struct PaneBehavior<'a> {
    pub(super) app: &'a mut TimegrapherApp,
    /// The tab row being drawn, set before its tabs are.
    pub(super) row: Option<TabRow>,
    /// The tab dragged is at an edge of the panes, where the app finds its
    /// place and marks it: egui_tiles marks none.
    pub(super) ours: bool,
}

/// A tab row too long for its width: its two arrows stay in their places,
/// greyed at the row's ends, so nothing slides under the pointer.
#[derive(Clone, Copy)]
pub(super) struct TabRow {
    container: TileId,
    first: Option<TileId>,
    last: Option<TileId>,
    /// Room before the first tab and after the last, which keeps the row's
    /// own arrows drawn at its ends.
    lead: f32,
    trail: f32,
    /// The left and right arrows' places.
    slots: [egui::Rect; 2],
    /// Whether each arrow has further to go.
    can: [bool; 2],
    /// How far a click moves the row.
    step: f32,
    /// The row's own arrow buttons' width.
    arrow: f32,
    layer: egui::LayerId,
    drawn: bool,
}

impl<'a> PaneBehavior<'a> {
    pub(super) fn new(app: &'a mut TimegrapherApp) -> Self {
        let (row, ours) = (None, false);
        PaneBehavior { app, row, ours }
    }

    /// The – beside a tab's ×, which is at `close`: it tucks the tab's
    /// pane away.
    fn tuck_button(&mut self, ui: &egui::Ui, id: egui::Id, close: egui::Rect, pane: Pane) {
        use egui_tiles::Behavior as _;
        let r = ui
            .interact(
                close.translate(Vec2::new(-TUCK_W, 0.0)),
                id.with("tuck"),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::Default)
            .on_hover_text(TUCK_HINT);
        let visuals = ui.style().interact(&r);
        let line = r.rect.shrink(self.close_button_inner_margin());
        let line = line.expand(visuals.expansion);
        ui.painter()
            .line_segment([line.left_center(), line.right_center()], visuals.fg_stroke);
        if r.clicked() {
            self.app.bench.panes_view.tucks.asked = Some(pane);
        }
    }

    /// egui_tiles' default tab (its `Behavior::tab_ui`, 0.14), which an
    /// override can't call.
    fn plain_tab(
        &mut self,
        tiles: &mut Tiles<Pane>,
        ui: &mut egui::Ui,
        id: egui::Id,
        tile_id: TileId,
        state: &egui_tiles::TabState,
    ) -> egui::Response {
        use egui_tiles::Behavior as _;
        let text = self.tab_title_for_tile(tiles, tile_id);
        let close_btn_size = Vec2::splat(self.close_button_outer_size());
        let close_btn_left_padding = 4.0;
        let font_id = egui::TextStyle::Button.resolve(ui.style());
        let galley = text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, font_id);
        let x_margin = self.tab_title_spacing(ui.visuals());
        let button_width = galley.size().x
            + 2.0 * x_margin
            + f32::from(state.closable) * (close_btn_left_padding + close_btn_size.x + TUCK_W);
        let (_, tab_rect) = ui.allocate_space(Vec2::new(button_width, ui.available_height()));
        let tab_response = ui
            .interact(tab_rect, id, egui::Sense::click_and_drag())
            .on_hover_cursor(self.tab_hover_cursor_icon());
        // A gap where a tab is dragged from.
        if ui.is_rect_visible(tab_rect) && !state.is_being_dragged {
            let bg_color = self.tab_bg_color(ui.visuals(), tiles, tile_id, state);
            let stroke = self.tab_outline_stroke(ui.visuals(), tiles, tile_id, state);
            ui.painter().rect(
                tab_rect.shrink(0.5),
                0.0,
                bg_color,
                stroke,
                egui::StrokeKind::Inside,
            );
            if state.active {
                // The tab joins the pane below it.
                ui.painter().hline(
                    tab_rect.x_range(),
                    tab_rect.bottom(),
                    egui::Stroke::new(stroke.width + 1.0, bg_color),
                );
            }
            let text_color = self.tab_text_color(ui.visuals(), tiles, tile_id, state);
            let text_position = egui::Align2::LEFT_CENTER
                .align_size_within_rect(galley.size(), tab_rect.shrink(x_margin))
                .min;
            ui.painter().galley(text_position, galley, text_color);
            if state.closable {
                let close_btn_rect = egui::Align2::RIGHT_CENTER
                    .align_size_within_rect(close_btn_size, tab_rect.shrink(x_margin));
                let close_btn_id = ui.auto_id_with("tab_close_btn");
                let close_btn_response = ui
                    .interact(close_btn_rect, close_btn_id, egui::Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Default);
                let visuals = ui.style().interact(&close_btn_response);
                let rect = close_btn_rect
                    .shrink(self.close_button_inner_margin())
                    .expand(visuals.expansion);
                let stroke = visuals.fg_stroke;
                ui.painter()
                    .line_segment([rect.left_top(), rect.right_bottom()], stroke);
                ui.painter()
                    .line_segment([rect.right_top(), rect.left_bottom()], stroke);
                if let Some(&Tile::Pane(p)) = tiles.get(tile_id) {
                    self.tuck_button(ui, id, close_btn_rect, p);
                }
                if close_btn_response.clicked() && self.on_tab_close(tiles, tile_id) {
                    tiles.remove(tile_id);
                }
            }
        }
        self.on_tab_button(tiles, tile_id, tab_response)
    }
}

impl egui_tiles::Behavior<Pane> for PaneBehavior<'_> {
    /// Each pane is a card under its tab.
    fn pane_ui(&mut self, ui: &mut egui::Ui, _tile: TileId, pane: &mut Pane) -> UiResponse {
        let pal = theme::pal(ui);
        let rect = ui.max_rect();
        self.app.bench.panes_view.pane_top = rect.top();
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(theme::CARD_RADIUS), pal.card);
        let inner = rect.shrink2(Vec2::new(8.0, 6.0));
        // Saving the pane as a picture: its name in place of its toolbar,
        // and what it paints kept for an SVG.
        let exporting = self
            .app
            .bench
            .panes_view
            .export
            .as_ref()
            .is_some_and(|e| e.pane == *pane);
        let layer = ui.layer_id();
        let first = ui
            .ctx()
            .graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            if exporting {
                self.app.export_heading(ui, *pane);
                ui.add_space(4.0);
            } else if self.app.pane_tools(ui, *pane) {
                ui.add_space(4.0);
            }
            // A plot with no room to be read: one line in its place, never
            // a sliver.
            if self.app.too_short(ui, *pane) {
                return;
            }
            let (drawing, title) = (Instant::now(), pane.title());
            match pane {
                Pane::Watch => self.app.watch_pane(ui),
                Pane::Strip => self.app.strip_pane(ui),
                Pane::Sound => self.app.sound_pane(ui),
                p if p.steady_view().is_some() => self
                    .app
                    .steady_pane(ui, p.steady_view().unwrap_or_default()),
                Pane::Isochronism => self.app.isochronism_pane(ui),
                Pane::PositionsTest => self.app.positions_pane(ui),
                Pane::DynamicPoise => self.app.poise_pane(ui),
                Pane::Complication => self.app.complication_pane(ui),
                Pane::TestPlan => self.app.plan_pane(ui),
                Pane::Stand => self.app.stand_pane(ui),
                Pane::PowerReserve => {
                    self.app.bench.panes_view.results_rects[1] = Some(ui.max_rect());
                    self.app.reserve_pane(ui)
                }
                Pane::Scope => self.app.scope_pane(ui),
                Pane::Distributions => self.app.distributions_pane(ui),
                Pane::Charts => self.app.charts_pane(ui),
                _ => {}
            }
            crate::pump::part(title, drawing);
        });
        if exporting {
            let shapes = ui.ctx().graphics(|g| {
                g.get(layer)
                    .map(|l| l.all_entries().skip(first).cloned().collect())
                    .unwrap_or_default()
            });
            self.app
                .pane_drawn_for_export(ui.ctx(), inner, shapes, pal.card);
        }
        UiResponse::None
    }

    /// A pane averaging over a time of its own names it.
    fn tab_title_for_pane(&mut self, pane: &Pane) -> egui::WidgetText {
        RichText::new(pane.title())
            .font(theme::semibold(12.5))
            .into()
    }

    fn is_tab_closable(&self, tiles: &Tiles<Pane>, tile_id: TileId) -> bool {
        matches!(tiles.get(tile_id), Some(egui_tiles::Tile::Pane(_)))
    }

    /// Closing a tab hides the pane instead of removing it, so the Panes
    /// list can bring it back in the same place.
    fn on_tab_close(&mut self, tiles: &mut Tiles<Pane>, tile_id: TileId) -> bool {
        if let Some(egui_tiles::Tile::Pane(p)) = tiles.get(tile_id) {
            let p = *p;
            set_pane_visible(tiles, p, false);
            self.app.info_msg(hid_note(p));
        }
        false
    }

    /// No pane squeezed to a sliver on a short window: the Paper Strip,
    /// the main view, keeps room to read under the cards.
    fn min_size(&self) -> f32 {
        PANE_MIN_H
    }

    fn simplification_options(&self) -> SimplificationOptions {
        TIDY
    }

    // The tabs sit on the window like captions over their cards, with no
    // bar or outline of their own.
    fn tab_bar_color(&self, visuals: &egui::Visuals) -> Color32 {
        theme::palette(visuals.dark_mode).window
    }

    /// The selected tab takes the card's colour, joined to the card below
    /// it like a folder's tab.
    fn tab_bg_color(
        &self,
        visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        state: &egui_tiles::TabState,
    ) -> Color32 {
        let p = theme::palette(visuals.dark_mode);
        if state.active {
            p.card
        } else {
            p.window
        }
    }

    fn on_tab_button(
        &mut self,
        tiles: &Tiles<Pane>,
        tile_id: TileId,
        button_response: egui::Response,
    ) -> egui::Response {
        // Where each tab was drawn, for the tab row to scroll to one just
        // picked.
        let rect = button_response.rect;
        button_response
            .ctx
            .data_mut(|d| d.insert_temp(tab_rect_id(tile_id), rect));
        let Some(egui_tiles::Tile::Pane(p)) = tiles.get(tile_id) else {
            return button_response;
        };
        button_response.on_hover_text(tab_hover(*p))
    }

    fn drag_preview_stroke(&self, visuals: &egui::Visuals) -> egui::Stroke {
        match self.ours {
            true => egui::Stroke::NONE,
            false => drop_marks(visuals).0,
        }
    }

    fn drag_preview_color(&self, visuals: &egui::Visuals) -> Color32 {
        match self.ours {
            true => Color32::TRANSPARENT,
            false => drop_marks(visuals).1,
        }
    }

    fn tab_outline_stroke(
        &self,
        _visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        _state: &egui_tiles::TabState,
    ) -> egui::Stroke {
        egui::Stroke::NONE
    }

    /// Scroll the tab row to a tab just picked, by its tab or by its icon,
    /// that is out of its view, from where the tabs were last drawn. A row
    /// too long for its width keeps both arrows in their places, greyed at
    /// its ends.
    fn top_bar_right_ui(
        &mut self,
        tiles: &Tiles<Pane>,
        ui: &mut egui::Ui,
        tile_id: TileId,
        tabs: &egui_tiles::Tabs,
        scroll_offset: &mut f32,
    ) {
        self.row = None;
        let shown: Vec<TileId> = tabs
            .children
            .iter()
            .copied()
            .filter(|&c| tiles.is_visible(c))
            .collect();
        let rects: Vec<Option<egui::Rect>> = ui
            .ctx()
            .data(|d| shown.iter().map(|&c| d.get_temp(tab_rect_id(c))).collect());
        let tabs_w: f32 = rects.iter().flatten().map(|r| r.width()).sum();
        // The row's own arrows: buttons of at least 20 points and a gap,
        // which it counts as 20. It draws the left one once scrolled past
        // 20 points, the right one while there is more to its right; room
        // before the first tab and after the last keeps both drawn at the
        // ends.
        let gap = ui.spacing().item_spacing.x;
        let glyph = ui.fonts_mut(|f| {
            f.layout_no_wrap(
                "⏴".into(),
                egui::TextStyle::Button.resolve(ui.style()),
                Color32::WHITE,
            )
            .size()
            .x
        });
        let arrow = (glyph + 2.0 * ui.spacing().button_padding.x).max(TAB_ARROW);
        let (counted, slot) = (TAB_ARROW + gap, arrow + gap);
        let (lead, trail) = (slot, 2.0 * slot - counted + 1.0);
        let avail = ui.available_width();
        let over_key = egui::Id::new(("tab row over", tile_id));
        let step_key = egui::Id::new(("tab row step", tile_id));
        let (was, step) = ui.ctx().data_mut(|d| {
            (
                d.get_temp::<bool>(over_key).unwrap_or(false),
                d.remove_temp::<f32>(step_key),
            )
        });
        let over = tabs_w + lead + trail > avail + 0.1;
        ui.ctx().data_mut(|d| d.insert_temp(over_key, over));
        if !over {
            *scroll_offset = 0.0;
            return;
        }
        let view = avail - 2.0 * slot;
        let (least, most) = (lead, (lead + tabs_w - view).max(lead));
        let mut off = scroll_offset.max(least);
        let pick_key = egui::Id::new(("tab picked", tile_id));
        if let Some(step) = step {
            off += step;
            // An arrow's click ends any move toward a tab just picked.
            if let Some(active) = tabs.active {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(pick_key, (active, TAB_REVEAL_TRIES)));
            }
        } else if let Some(active) = tabs.active {
            let shown_before = ui.ctx().data(|d| d.get_temp::<(TileId, u8)>(pick_key));
            let tries = match shown_before {
                Some((t, n)) if t == active => n,
                _ => 0,
            };
            // A tab new to the row has no place yet: the next frame. Moved
            // a frame at a time, from where it was last drawn, until it is
            // whole in view between the arrows.
            let rect = shown
                .iter()
                .position(|&c| c == active)
                .and_then(|i| rects[i]);
            if let (true, Some(rect)) = (tries < TAB_REVEAL_TRIES, rect) {
                let row = ui.max_rect();
                let (left, right) = (row.left() + slot, row.right() - slot);
                let done = if rect.right() > right + 0.5 {
                    off += rect.right() - right;
                    tries + 1
                } else if rect.left() < left - 0.5 {
                    off -= left - rect.left();
                    tries + 1
                } else {
                    TAB_REVEAL_TRIES
                };
                ui.ctx()
                    .data_mut(|d| d.insert_temp(pick_key, (active, done)));
                ui.ctx().request_repaint();
            }
        }
        let off = off.clamp(least, most);
        // The row moves itself a slot when its left arrow first shows.
        *scroll_offset = if was { off } else { (off - counted).max(20.5) };
        let row = ui.max_rect();
        self.row = Some(TabRow {
            container: tile_id,
            first: shown.first().copied(),
            last: shown.last().copied(),
            lead,
            trail,
            slots: [
                egui::Rect::from_min_max(row.min, egui::pos2(row.left() + slot, row.bottom())),
                egui::Rect::from_min_max(egui::pos2(row.right() - slot, row.top()), row.max),
            ],
            can: [off > least + 0.5, off < most - 0.5],
            step: (view / 3.0).max(20.0),
            arrow,
            layer: ui.layer_id(),
            drawn: false,
        });
    }

    /// egui_tiles' own tab, with room before the first and after the last
    /// of a long row, and the row's arrows drawn over its own.
    fn tab_ui(
        &mut self,
        tiles: &mut Tiles<Pane>,
        ui: &mut egui::Ui,
        id: egui::Id,
        tile_id: TileId,
        state: &egui_tiles::TabState,
    ) -> egui::Response {
        if let Some(row) = self.row.as_mut().filter(|r| !r.drawn) {
            row.drawn = true;
            tab_row_arrows(ui.ctx(), *row);
        }
        let row = self.row;
        if let Some(row) = row.filter(|r| r.first == Some(tile_id)) {
            ui.add_space(row.lead);
        }
        let response = self.plain_tab(tiles, ui, id, tile_id, state);
        if let Some(row) = row.filter(|r| r.last == Some(tile_id)) {
            ui.add_space(row.trail);
        }
        response
    }

    fn tab_bar_hline_stroke(&self, _visuals: &egui::Visuals) -> egui::Stroke {
        egui::Stroke::NONE
    }

    fn tab_text_color(
        &self,
        visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        state: &egui_tiles::TabState,
    ) -> Color32 {
        let p = theme::palette(visuals.dark_mode);
        if state.active {
            p.text
        } else {
            p.text_tertiary
        }
    }

    fn tab_bar_height(&self, _style: &egui::Style) -> f32 {
        TAB_BAR_H
    }

    fn gap_width(&self, _style: &egui::Style) -> f32 {
        8.0
    }

    fn resize_stroke(
        &self,
        style: &egui::Style,
        resize_state: egui_tiles::ResizeState,
    ) -> egui::Stroke {
        resize_line(style, resize_state)
    }
}

/// The line along an edge a drag would resize, or is resizing.
pub(super) fn resize_line(style: &egui::Style, state: egui_tiles::ResizeState) -> egui::Stroke {
    let accent = theme::palette(style.visuals.dark_mode).accent;
    match state {
        egui_tiles::ResizeState::Idle => egui::Stroke::NONE,
        egui_tiles::ResizeState::Hovering => egui::Stroke::new(2.0_f32, accent.gamma_multiply(0.6)),
        egui_tiles::ResizeState::Dragging => egui::Stroke::new(2.0_f32, accent),
    }
}

/// Where a dragged pane will land: its outline and its fill. egui_tiles
/// draws it in the selection stroke's colour, white in both themes: clear
/// on dark, lost on light. Light mode draws it in the accent instead
/// (#3262).
pub(super) fn drop_marks(visuals: &egui::Visuals) -> (egui::Stroke, Color32) {
    if visuals.dark_mode {
        let stroke = visuals.selection.stroke;
        (stroke, stroke.color.gamma_multiply(0.5))
    } else {
        let accent = theme::LIGHT.accent;
        (
            egui::Stroke::new(2.0_f32, accent),
            accent.gamma_multiply(0.25),
        )
    }
}

/// Mark `place` as where what is dragged would land, over the panes.
pub(super) fn mark_drop(ui: &egui::Ui, place: egui::Rect) {
    let (stroke, fill) = drop_marks(ui.visuals());
    let over = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop here"));
    ui.ctx().layer_painter(over).rect(
        place,
        egui::CornerRadius::same(theme::CONTROL_RADIUS),
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );
}

/// Where a tab was last drawn is kept under this.
fn tab_rect_id(tile: TileId) -> egui::Id {
    egui::Id::new(("tab rect", tile))
}

/// How egui_tiles tidies the tiles: every pane in a tab row, even alone.
pub(super) const TIDY: SimplificationOptions = SimplificationOptions {
    prune_empty_tabs: true,
    prune_single_child_tabs: true,
    prune_empty_containers: true,
    prune_single_child_containers: true,
    all_panes_must_have_tabs: true,
    join_nested_linear_containers: true,
};

/// The room a tab's – takes, beside its ×, and what it does.
const TUCK_W: f32 = 18.0;
const TUCK_HINT: &str = "Tuck this pane away as a tab on the window's edge";

/// Frames a tab just picked is moved toward the tab row's view.
const TAB_REVEAL_TRIES: u8 = 8;

/// egui_tiles' tab row arrow, points.
const TAB_ARROW: f32 = 20.0;

/// A long tab row's two arrows, in fixed places over the row's own, which
/// they keep from being clicked: greyed where the row has no further to go.
fn tab_row_arrows(ctx: &egui::Context, row: TabRow) {
    let p = theme::palette(ctx.style().visuals.dark_mode);
    for (side, (glyph, sign)) in [("⏴", -1.0_f32), ("⏵", 1.0)].into_iter().enumerate() {
        let rect = row.slots[side];
        let ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::new(("tab arrow ui", row.container, side)),
            egui::UiBuilder::new().layer_id(row.layer).max_rect(rect),
        );
        let can = row.can[side];
        let response = ui.interact(
            rect,
            egui::Id::new(("tab arrow", row.container, side)),
            egui::Sense::click(),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, p.window);
        let button = egui::Rect::from_center_size(
            egui::pos2(
                if side == 0 {
                    rect.left() + row.arrow / 2.0
                } else {
                    rect.right() - row.arrow / 2.0
                },
                rect.center().y,
            ),
            Vec2::new(row.arrow, TAB_ARROW),
        );
        if can && response.hovered() {
            painter.rect_filled(button, 4.0, p.control_hover);
        }
        let colour = if can {
            p.text_secondary
        } else {
            p.text_tertiary.gamma_multiply(0.45)
        };
        painter.text(
            button.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            egui::TextStyle::Button.resolve(&ctx.style()),
            colour,
        );
        let response = response.on_hover_text(match (side, can) {
            (0, true) => "Scroll the tabs to the left.",
            (_, true) => "Scroll the tabs to the right.",
            (0, false) => "The first tab is in view.",
            _ => "The last tab is in view.",
        });
        if can && response.clicked() {
            ctx.data_mut(|d| {
                d.insert_temp(
                    egui::Id::new(("tab row step", row.container)),
                    sign * row.step,
                )
            });
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod drop_preview_tests {
    use super::*;
    use egui_tiles::Behavior as _;

    fn drawn(dark: bool) -> (egui::Stroke, Color32, egui::Visuals) {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let theme = if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        let visuals = ctx.style_of(theme).visuals.clone();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let b = PaneBehavior::new(&mut app);
        (
            b.drag_preview_stroke(&visuals),
            b.drag_preview_color(&visuals),
            visuals,
        )
    }

    /// Light mode's drop preview stands out from the card under it (#3262):
    /// the white selection stroke it had was 1:1.
    #[test]
    fn the_light_drop_preview_stands_out_from_the_card() {
        let (stroke, _, _) = drawn(false);
        assert!(theme::contrast(stroke.color, theme::LIGHT.card) > 3.0);
    }

    /// Dark mode's drop preview is egui_tiles' own.
    #[test]
    fn the_dark_drop_preview_is_egui_tiles_own() {
        let (stroke, fill, v) = drawn(true);
        assert_eq!(stroke, v.selection.stroke);
        assert_eq!(fill, v.selection.stroke.color.gamma_multiply(0.5));
    }
}

#[cfg(test)]
mod hid_note_tests {
    use super::*;
    use egui_tiles::Behavior as _;

    const NOTE: &str = "Hid Power Reserve. View › Power Reserve brings it back.";

    /// The bench on show with `pane` showing, then hidden by its tab's ×.
    fn closed(app: &mut TimegrapherApp, pane: Pane) {
        app.show_pane(pane, true);
        let mut tree = std::mem::replace(&mut app.bench.panes_view.panes, Tree::empty("t"));
        let id = tree.tiles.find_pane(&pane).unwrap();
        let mut b = PaneBehavior::new(app);
        assert!(!b.on_tab_close(&mut tree.tiles, id));
        app.bench.panes_view.panes = tree;
        assert!(!pane_visible(&app.bench.panes_view.panes.tiles, pane));
    }

    fn note(app: &TimegrapherApp) -> Option<&str> {
        app.message.as_ref().map(|(m, _)| m.as_str())
    }

    /// The note names the View menu item, the one place on the bar at
    /// every width, and goes once the pane shows again.
    #[test]
    fn a_hid_note_names_view_and_goes_when_its_pane_shows_again() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        closed(&mut app, Pane::PowerReserve);
        assert_eq!(note(&app), Some(NOTE));
        app.show_pane(Pane::PowerReserve, true);
        assert_eq!(note(&app), None);
    }

    /// Showing the pane on another station clears it too: the note is the
    /// window's, not a bench's.
    #[test]
    fn a_hid_note_goes_when_its_pane_shows_on_another_station() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.add_station();
        assert_eq!(app.add_bench(1), Some(1));
        closed(&mut app, Pane::PowerReserve);
        app.with_bench(1, |a| a.show_pane(Pane::PowerReserve, true));
        assert_eq!(note(&app), None);
    }

    /// Another pane showing, or Reset Panes leaving it hidden, keeps it.
    #[test]
    fn a_hid_note_stays_while_its_pane_is_hidden() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        closed(&mut app, Pane::PowerReserve);
        app.show_pane(Pane::Isochronism, true);
        app.run_menu_command(&egui::Context::default(), menus::MenuCommand::ResetPanes);
        assert_eq!(note(&app), Some(NOTE));
    }

    /// An Analysis pane's note follows the View menu into its submenu.
    #[test]
    fn an_analysis_panes_note_names_the_analysis_submenu() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        closed(&mut app, Pane::Isochronism);
        assert_eq!(
            note(&app),
            Some("Hid Isochronism. View › Analysis › Isochronism brings it back.")
        );
    }

    /// A tab's hover names the same place as the note, Analysis panes in
    /// their submenu.
    #[test]
    fn a_tabs_hover_names_where_view_lists_its_pane() {
        let drag = "Drag a tab to move the pane, or beside another to show both. The × hides it; ";
        assert_eq!(
            tab_hover(Pane::Isochronism),
            format!("{drag}View › Analysis › Isochronism brings it back.")
        );
        assert_eq!(
            tab_hover(Pane::Strip),
            format!("{drag}View › Paper Strip brings it back.")
        );
    }

    /// Reset Panes shows a pane hidden by its ×, and its note goes.
    #[test]
    fn reset_panes_clears_the_note_of_a_pane_it_shows() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        closed(&mut app, Pane::Strip);
        assert!(note(&app).is_some());
        app.run_menu_command(&egui::Context::default(), menus::MenuCommand::ResetPanes);
        assert_eq!(note(&app), None);
    }
}
