//! Pointer interaction on the paper strip.

use super::*;

impl Frame<'_> {
    /// The time at `p`, kept on the strip and at or after the take's
    /// start: nothing is before second 0 (Hugh on #2559).
    fn at(&self, p: Option<Pos2>) -> Option<f64> {
        let first = self.oldest.max(0.0).min(self.g.end);
        p.map(|p| self.g.time_at(p).clamp(first, self.g.end))
    }

    /// A change of position on the track within reach of `p`: its time.
    fn change_near(&self, p: Pos2) -> Option<f64> {
        if !self.lane.expand(2.0).contains(p) {
            return None;
        }
        let along = |q: Pos2| if self.view.horizontal { q.x } else { q.y };
        self.extras
            .track
            .iter()
            .skip(1)
            .map(|s| s.0)
            .map(|t| (t, (along(self.g.pos(0.0, t)) - along(p)).abs()))
            .filter(|c| c.1 <= EDGE_REACH)
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|c| c.0)
    }

    /// Over a settle band on the track: what it says on hover.
    fn band_at(&self, p: Pos2) -> Option<String> {
        if !self.lane.contains(p) {
            return None;
        }
        let t = self.g.time_at(p);
        self.extras.track.iter().find_map(|&(a, b, name, _)| {
            let (s0, s1) = settle_band(a, b, self.extras.settles)?;
            (t >= s0 && t < s1).then(|| band_hover(a, b, (s0, s1), name, self.extras.ended))
        })
    }

    /// Over a painted stretch on the track: the time there.
    fn painted_at(&self, p: Pos2) -> Option<f64> {
        let t = self.g.time_at(p);
        (self.lane.contains(p)
            && self
                .extras
                .painted
                .iter()
                .any(|&(a, b)| t >= a && t < self.extras.position_end.through(b)))
        .then_some(t)
    }

    /// The two-way arrow along the time axis.
    fn resize_cursor(&self, ui: &egui::Ui) {
        ui.ctx().set_cursor_icon(if self.view.horizontal {
            egui::CursorIcon::ResizeHorizontal
        } else {
            egui::CursorIcon::ResizeVertical
        });
    }

    /// What the mouse did to the strip, into `input`, and what a drag on
    /// it is doing.
    pub(super) fn pointer(
        &self,
        ui: &egui::Ui,
        resp: &egui::Response,
        input: &mut StripInput,
    ) -> Drags {
        let extras = self.extras;
        let mut drags = Drags {
            moving_change: self.change_drag(ui, resp),
            ..Default::default()
        };
        self.pan_and_zoom(ui, resp, input, drags.moving_change.is_some());
        self.hover(resp, input);
        if let Some(was) = drags.moving_change {
            let now = self.at(resp.interact_pointer_pos());
            drags.change_now = now.map(|t| {
                extras
                    .position_end
                    .edit_time(t, extras.latest_beat.unwrap_or(self.take_end))
            });
            if resp.drag_stopped_by(egui::PointerButton::Primary) {
                input.move_change = now.map(|t| (was, t));
                ui.data_mut(|d| d.remove::<f64>(resp.id.with("change-edge")));
            }
            self.resize_cursor(ui);
        } else if let (Some(_), false) = (extras.brush, extras.masking) {
            drags.painting_now = self.brush_drag(ui, resp, input);
        } else if extras.masking {
            self.mask_drag(ui, resp, input, &mut drags);
        } else if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp
            .hover_pos()
            .is_some_and(|p| self.change_near(p).is_some())
        {
            self.resize_cursor(ui);
        }
        drags
    }

    /// A drag that begins on a change of position in the track moves it,
    /// whatever tool is on, unless the Mask tool has a masked edge there.
    /// The change being moved, where it was.
    fn change_drag(&self, ui: &egui::Ui, resp: &egui::Response) -> Option<f64> {
        let change_id = resp.id.with("change-edge");
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            if let Some(p) = origin.or(resp.interact_pointer_pos()) {
                let mask_edge =
                    self.extras.masking && edge_near(self.extras.masked, p, &self.g).is_some();
                if let Some(t) = self.change_near(p).filter(|_| !mask_edge) {
                    ui.data_mut(|d| d.insert_temp(change_id, t));
                }
            }
        }
        ui.data(|d| d.get_temp(change_id))
    }

    /// A drag moves the strip; with the Mask tool or the Position Brush
    /// on, or a change being moved, the left button does that and the
    /// right one still moves it. The wheel or a swipe pans time, as a
    /// drag does; Cmd (Mac) or Ctrl with the wheel, or a pinch, zooms time
    /// about the pointer; Alt with the wheel zooms the width. A double
    /// click resets it.
    fn pan_and_zoom(
        &self,
        ui: &egui::Ui,
        resp: &egui::Response,
        input: &mut StripInput,
        moving_change: bool,
    ) {
        let (r, view, g) = (self.g.r, self.view, &self.g);
        let tool = self.extras.masking || self.extras.brush.is_some() || moving_change;
        let mut d = if tool && !resp.dragged_by(egui::PointerButton::Secondary) {
            Vec2::ZERO
        } else {
            resp.drag_delta()
        };
        if resp.hovered() {
            let (scroll, zoom, alt) =
                ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.alt));
            let wheel = scroll.x + scroll.y;
            if wheel != 0.0 && alt {
                // Alt and the wheel zoom the width.
                input.width_factor = (-wheel as f64 * 0.003).exp();
            } else if view.horizontal {
                // Either way the wheel or a swipe goes, along time.
                d.x += wheel;
            } else {
                d.y += wheel;
            }
            if zoom != 1.0 {
                input.span_factor = 1.0 / zoom as f64;
                // Still paper zooms about the pen: a time's place on it
                // is its place in its lap, which a new Length moves.
                input.zoom_at = resp
                    .hover_pos()
                    .filter(|p| r.contains(*p) && g.sweep == Sweep::Moving)
                    .map(|p| g.time_at(p));
            }
        }
        if view.horizontal {
            input.time_shift_s = -(d.x / r.width().max(1.0)) as f64 * view.span_s;
            input.lead_shift_ms = -(d.y / (r.height() / 2.0).max(1.0)) as f64 * view.half_width_ms;
        } else {
            input.time_shift_s = (d.y / r.height().max(1.0)) as f64 * view.span_s;
            input.lead_shift_ms = (d.x / (r.width() / 2.0).max(1.0)) as f64 * view.half_width_ms;
        }
        input.reset = resp.double_clicked();
    }

    /// Over a settle band on the track, what it is and how long, whatever
    /// word fits it; over a painted stretch, the painting and the way back.
    /// A right click on a painted stretch in the track's lane takes the
    /// painting off; anywhere else, on a masked stretch, it brings that
    /// back, Mask on or off.
    fn hover(&self, resp: &egui::Response, input: &mut StripInput) {
        if let Some(said) = resp.hover_pos().and_then(|p| self.band_at(p)) {
            resp.clone().on_hover_text_at_pointer(said);
        } else if resp.hover_pos().and_then(|p| self.painted_at(p)).is_some() {
            resp.clone().on_hover_text_at_pointer(
                "Painted with the Position Brush. Right-click to remove the painting and bring \
                 back the positions recorded.",
            );
        }
        input.hover_t = self.at(resp.hover_pos().filter(|p| self.g.r.contains(*p)));
        if resp.secondary_clicked() {
            match resp.interact_pointer_pos().and_then(|p| self.painted_at(p)) {
                Some(t) => input.unpaint_at = Some(t),
                None => input.unmask_at = self.at(resp.interact_pointer_pos()),
            }
        }
    }

    /// The Position Brush: where a drag began, kept between frames. The
    /// stretch it covers so far.
    fn brush_drag(
        &self,
        ui: &egui::Ui,
        resp: &egui::Response,
        input: &mut StripInput,
    ) -> Option<(f64, f64)> {
        let id = resp.id.with("paint-from");
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            if let Some(t) = self.at(origin.or(resp.interact_pointer_pos())) {
                ui.data_mut(|d| d.insert_temp(id, t));
            }
        }
        let from: Option<f64> = ui.data(|d| d.get_temp(id));
        let drag = from
            .zip(self.at(resp.interact_pointer_pos()))
            .map(|(a, b)| (a.min(b), a.max(b)));
        let latest = self.extras.latest_beat.unwrap_or(self.take_end);
        let painting_now = drag.and_then(|(a, b)| self.extras.position_end.brush(a, b, latest));
        if resp.drag_stopped_by(egui::PointerButton::Primary) {
            // Keep both raw times so release sees the same contact as preview.
            input.paint = painting_now.and(drag);
            ui.data_mut(|d| d.remove::<f64>(id));
        }
        let on_change = resp
            .hover_pos()
            .is_some_and(|p| self.change_near(p).is_some());
        if resp.dragged_by(egui::PointerButton::Secondary) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp.hovered() && on_change {
            self.resize_cursor(ui);
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        painting_now
    }

    /// The Mask tool: where a drag began, kept between frames. A drag that
    /// begins on the edge of a masked stretch moves that edge instead. The
    /// stretch it covers so far, and the masked stretch being reshaped, go
    /// in `drags`.
    fn mask_drag(
        &self,
        ui: &egui::Ui,
        resp: &egui::Response,
        input: &mut StripInput,
        drags: &mut Drags,
    ) {
        let (masked, g) = (self.extras.masked, &self.g);
        let mut masking_now = None;
        let mut reshaping = None;
        let id = resp.id.with("mask-from");
        let edge_id = resp.id.with("mask-edge");
        if resp.drag_started_by(egui::PointerButton::Primary) {
            // Where the button went down: a drag only starts once the
            // pointer has moved a few points on, past an edge's reach.
            let origin = ui.input(|i| i.pointer.press_origin());
            if let Some(p) = origin.or(resp.interact_pointer_pos()) {
                match edge_near(masked, p, g) {
                    Some(e) => ui.data_mut(|d| d.insert_temp(edge_id, e)),
                    None => {
                        if let Some(t) = self.at(Some(p)) {
                            ui.data_mut(|d| d.insert_temp(id, t));
                        }
                    }
                }
            }
        }
        let from: Option<f64> = ui.data(|d| d.get_temp(id));
        let edge: Option<(f64, f64, bool)> = ui.data(|d| d.get_temp(edge_id));
        let now = self.at(resp.interact_pointer_pos());
        if let (Some(a), Some(b)) = (from, now) {
            masking_now = Some((a.min(b), a.max(b)));
        }
        if let (Some((a, b, start)), Some(t)) = (edge, now) {
            // The other edge stays put; dragging past it turns the
            // stretch round.
            let fixed = if start { b } else { a };
            reshaping = Some((a, b));
            masking_now = Some((fixed.min(t), fixed.max(t)));
        }
        if resp.drag_stopped_by(egui::PointerButton::Primary) {
            match (edge, masking_now) {
                (Some((a, b, _)), Some(new)) => input.reshape = Some(((a, b), new)),
                _ => input.mask = masking_now,
            }
            ui.data_mut(|d| {
                d.remove::<f64>(id);
                d.remove::<(f64, f64, bool)>(edge_id);
            });
        } else if resp.clicked() {
            input.unmask_at = now;
        }
        let on_edge = resp
            .hover_pos()
            .is_some_and(|p| edge_near(masked, p, g).is_some() || self.change_near(p).is_some());
        if resp.dragged_by(egui::PointerButton::Secondary) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp.hovered() && (on_edge || edge.is_some()) {
            self.resize_cursor(ui);
        } else if resp.hovered() {
            // A cross for a new mask, unlike the edge's two-way arrow on
            // every system: on a Mac the column and two-way arrows look
            // the same.
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        drags.masking_now = masking_now;
        drags.reshaping = reshaping;
    }
}
