//! Masks and marks: hiding stretches of a take, the brush, and painted positions.

use super::*;

impl TimegrapherApp {
    /// How many stretches are masked and how long they add up to, after a
    /// space, for the Mask tool's hover; nothing when none is.
    pub(super) fn masked_words(&self) -> String {
        if self.bench.take.masked.is_empty() {
            return String::new();
        }
        let total: f64 = self.bench.take.masked.iter().map(|m| m.1 - m.0).sum();
        let n = self.bench.take.masked.len();
        format!(
            " {n} {} masked, {} in all.",
            if n == 1 { "stretch" } else { "stretches" },
            length_text(total)
        )
    }

    /// Edit ▸ Remove All Masks' question: every masked stretch back into
    /// the readings, once the user says so.
    pub(super) fn remove_masks_dialog(&mut self, ctx: &egui::Context) {
        if !self.bench.take.remove_masks_asked {
            return;
        }
        let mut choice = None;
        theme::sheet(egui::Id::new("remove-masks")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new("Remove all masks?").font(theme::semibold(15.0)));
            ui.add_space(4.0);
            ui.label(format!(
                "Every masked stretch goes back into the readings.{}",
                self.masked_words()
            ));
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, "Remove All Masks", ""),
                    DialogButton::new(Role::Cancel, "Cancel", ""),
                ],
            )
            .map(|i| i == 0);
        });
        if let Some(yes) = choice {
            self.bench.take.remove_masks_asked = false;
            if yes {
                self.set_masked(Vec::new());
            }
        }
    }

    /// Mask out the stretches `spans` (start and end in the session's
    /// seconds) in place of those masked before: the readings, the charts
    /// and the steadiness tests are worked out again without them.
    pub(super) fn set_masked(&mut self, spans: Vec<(f64, f64)>) {
        // What was heard before the stand's position was known stays
        // masked, whatever else changes (#3449).
        let not_known = self.bench.take.not_known.map(|n| [n.from, n.to]);
        let pairs: Vec<[f64; 2]> = (spans.iter().map(|&(a, b)| [a, b]))
            .chain(not_known.filter(|n| n[1] > n[0]))
            .collect();
        self.put_masked(timegrapher_core::session::masked_spans(&pairs));
        if !self.bench.session.mic() {
            self.opened_not_known(self.bench.session.unplaced());
        }
        self.mask_engine();
        // The Stop read's engine too, before a profile is worked out from
        // it for these masks (#3373).
        self.poll_stop_read();
        self.reread_guided();
        // The charts are read again for the next frame, a take on show's
        // in the background ([`Self::refresh_trend_shown`]).
    }

    /// The guided test's stretches read again from the take as it now
    /// is, after its masks or its lift change: the test on the Bench
    /// (Positions, Complication or Dynamic Poise) at once, an opened
    /// take's Complication Test when next shown. Other views read from
    /// the same beats, so they agree (#1645).
    pub(super) fn reread_guided(&mut self) {
        if let Some(log) = self.guided_log() {
            let clock = self.reading_clock(log.duration_s);
            let live = self.bench.recording.live.as_ref();
            let settled = live.map_or(f64::INFINITY, |l| l.settled_s());
            if let Some(test) = self.bench.test.guided.as_mut() {
                test.lift_deg = Some(self.bench.take.lift_deg);
                test.reread(&log, clock.as_ref(), &self.bench.take.masked, settled);
            }
        }
        if let Some(t) = self.bench.test.complication_saved.as_mut() {
            t.readings = None;
        }
    }

    /// The beat rate or escapement on show changed: a finished test's
    /// stretches are read again on it, from its saved take, or, not saved,
    /// from the beats heard at it. Where those went with the old rate, once
    /// the stopped take is read at the new one (#4188).
    pub(super) fn reread_finished_test(&mut self) {
        let Some(live) = self.bench.recording.live.as_ref() else {
            return;
        };
        let bph = live.config().analysis.bph;
        let heard = !self.running() && !live.beats().is_empty();
        // On Auto, the rate heard now, not the one the test was read at.
        let log = (heard.then(|| steady::log_of_at(live, bph.or(live.bph())))).flatten();
        let settled = live.settled_s();
        let clock = log.as_ref().and_then(|l| self.reading_clock(l.duration_s));
        let test = self.bench.test.guided.as_mut();
        let Some(test) = test.filter(|t| t.readings.is_some()) else {
            return;
        };
        test.bph_set = bph;
        if test.ask_saved_read() {
            return;
        }
        if let Some(log) = log {
            test.lift_deg = Some(self.bench.take.lift_deg);
            test.reread(&log, clock.as_ref(), &self.bench.take.masked, settled);
        }
    }

    /// A test ended at Stop, not yet read from its saved take: read again on
    /// the clock the stopped take is now on, as its Rate card is (#3885).
    pub(super) fn reread_ended_test(&mut self) {
        let ended = self.bench.test.guided.as_ref();
        if ended.is_some_and(|t| t.saved_read == guided::SavedRead::Pending) {
            self.reread_guided();
        }
    }

    /// Add the stretch from `a` to `b` to those masked; one under half a
    /// second, a slip of the mouse, is left alone.
    pub(super) fn mask(&mut self, a: f64, b: f64) {
        let (a, b) = (a.min(b).max(0.0), a.max(b).min(self.latest_s().max(0.0)));
        if b - a < 0.5 {
            return;
        }
        let mut v = self.bench.take.masked.clone();
        v.push((a, b));
        self.set_masked(v);
    }

    /// Move the edges of the masked stretch `was` to those of `now`; one
    /// left under half a second is brought back. Stretches it now
    /// overlaps join it.
    pub(super) fn reshape_mask(&mut self, was: (f64, f64), now: (f64, f64)) {
        let Some(i) = self.bench.take.masked.iter().position(|&m| m == was) else {
            return;
        };
        let mut v = self.bench.take.masked.clone();
        v.remove(i);
        let (a, b) = (now.0.max(0.0), now.1.min(self.latest_s().max(0.0)));
        if b - a >= 0.5 {
            v.push((a, b));
        }
        self.set_masked(v);
    }

    /// The Position Brush's menu button in the Paper Strip toolbar: its
    /// position's code on a teal swatch, and a menu of the six positions, then Stop
    /// Painting while it is on. In the toolbar's "…" menu, a menu of the
    /// same.
    pub(super) fn brush_control(&mut self, ui: &mut egui::Ui, live: bool) {
        let pal = theme::pal(ui);
        let test = self.in_test();
        let why_not = if !live {
            Some("Nothing to paint yet. Listen, or open a recording.")
        } else if test && self.guided_running() {
            Some("Not during a Positions Test: the test sets each position.")
        } else if self.reserve_running() {
            Some("Not during a Power Reserve Test: it runs in one position.")
        } else if test || self.bench.test.positions_take {
            Some(POSITIONS_TAKE_PAINT)
        } else if self.bench.test.reserve_unread {
            Some(UNREAD_PAINT)
        } else {
            None
        };
        if why_not.is_some() {
            self.bench.take.brush = None;
        }
        let shown = self.bench.take.brush.unwrap_or(self.bench.take.position);
        ui.add_enabled_ui(why_not.is_none(), |ui| {
            if !theme::in_toolbar(ui) {
                ui.menu_button("Position Brush", |ui| self.brush_items(ui, pal))
                    .response
                    .on_hover_text(BRUSH_HINT)
                    .on_disabled_hover_text(why_not.unwrap_or_default());
                return;
            }
            let font = egui::FontId::proportional(12.0);
            let code = ui.painter().layout_no_wrap(
                shown.code_in(self.position_names).to_string(),
                font,
                theme::ON_TEAL,
            );
            let w = 4.0 + 18.0 + 4.0 + 3.0 + code.size().x + 3.0 + 4.0 + 10.0 + 4.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), egui::Sense::click());
            let on = self.bench.take.brush.is_some();
            let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
            let radius = egui::CornerRadius::same(theme::CONTROL_RADIUS);
            if on {
                ui.painter().rect(
                    rect.shrink(0.5),
                    radius,
                    pal.positions.gamma_multiply(0.16),
                    egui::Stroke::new(1.0_f32, pal.positions.gamma_multiply(0.45)),
                    egui::StrokeKind::Inside,
                );
            } else if resp.hovered() || open {
                ui.painter().rect_filled(rect, radius, pal.control_hover);
            }
            let enabled = ui.is_enabled();
            let ink = if on {
                pal.positions
            } else {
                pal.text_tertiary.gamma_multiply(0.75)
            };
            let icon = egui::Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::splat(18.0));
            crate::icons::draw(ui.painter(), icon, Icon::Highlighter, ink);
            // The code in dark text on a teal swatch.
            let code_at = egui::Pos2::new(
                icon.right() + 4.0 + 3.0,
                rect.center().y - code.size().y / 2.0,
            );
            let swatch =
                egui::Rect::from_min_size(code_at, code.size()).expand2(Vec2::new(3.0, 1.0));
            let fade = if enabled { 1.0 } else { 0.4 };
            ui.painter()
                .rect_filled(swatch, 3.0, pal.positions.gamma_multiply(fade));
            ui.painter()
                .galley(code_at, code, theme::ON_TEAL.gamma_multiply(fade));
            // The ▾, drawn as the pop-ups' is.
            let c = egui::Pos2::new(rect.right() - 9.0, rect.center().y + 1.0);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    c + Vec2::new(-3.5, -1.75),
                    c + Vec2::new(3.5, -1.75),
                    c + Vec2::new(0.0, 1.75),
                ],
                if enabled { pal.text } else { pal.text_tertiary },
                egui::Stroke::NONE,
            ));
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Checkbox,
                    enabled,
                    on,
                    "Position Brush",
                )
            });
            let resp = resp
                .on_hover_text(format!("Position Brush: {BRUSH_HINT}"))
                .on_disabled_hover_text(format!("Position Brush: {}", why_not.unwrap_or_default()));
            egui::Popup::menu(&resp).show(|ui| self.brush_items(ui, pal));
        });
    }

    /// The Position Brush menu: each position as its code on a teal swatch
    /// and its name, and Stop Painting while one is in use.
    fn brush_items(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        let font = egui::FontId::proportional(13.0);
        let widths = Position::TEN.map(|p| {
            ui.painter()
                .layout_no_wrap(
                    p.code_in(self.position_names).to_string(),
                    font.clone(),
                    pal.text,
                )
                .size()
                .x
        });
        // The names in a column of their own after the codes.
        let column = widths.iter().copied().fold(0.0, f32::max);
        for (p, w) in Position::TEN.into_iter().zip(widths) {
            let mut job = egui::text::LayoutJob::default();
            // The code in dark text on a teal swatch, readable in both
            // themes.
            job.append(
                p.code_in(self.position_names),
                0.0,
                egui::TextFormat {
                    background: pal.positions,
                    ..egui::TextFormat::simple(font.clone(), theme::ON_TEAL)
                },
            );
            // No name after a code that is the name (Hour Down, #3137).
            let name = match p.code_beside(self.position_names) {
                Some(_) => p.name_in(self.position_names),
                None => "",
            };
            job.append(
                name,
                8.0 + column - w,
                egui::TextFormat::simple(font.clone(), pal.text),
            );
            // The one in use framed, its code still readable.
            let picked = self.bench.take.brush == Some(p);
            if ui
                .add(egui::Button::new(job).frame_when_inactive(picked))
                .on_hover_text(format!(
                    "Drag along the strip to mark a stretch {}",
                    p.name_in(self.position_names)
                ))
                .clicked()
            {
                self.bench.take.brush = Some(p);
                self.bench.test.ten_positions |= p.is_half_hour();
                self.bench.take.masking = false;
                ui.close();
            }
        }
        if self.bench.take.brush.is_some() {
            ui.separator();
            if ui
                .add(egui::Button::new("Stop Painting").wrap_mode(egui::TextWrapMode::Extend))
                .clicked()
            {
                self.bench.take.brush = None;
                ui.close();
            }
        }
    }

    /// Set the stretch from `a` to `b` to the Position Brush's position;
    /// one under half a second, a slip of the mouse, is left alone. A
    /// stretch reaching the newest beat (within a second) puts the watch
    /// in that position from then on.
    pub(super) fn paint_position(&mut self, a: f64, b: f64) {
        let Some(pos) = self.bench.take.brush else {
            return;
        };
        let latest = self.latest_s().max(0.0);
        let (a, mut b) = (a.min(b).max(0.0), a.max(b).min(latest));
        // To a tenth of a second: finer than a pointer can place it.
        let (a, b0) = (tenth(a), tenth(b));
        b = b0.min(latest);
        if b - a < 0.5 {
            return;
        }
        if b >= latest - 1.0 {
            b = latest;
        }
        let now = self
            .bench
            .session
            .paint(a, b, pos, self.bench.take.position, latest);
        self.positions_moved(now);
    }

    /// Take the painting off the painted stretch over `t`: the positions
    /// recorded there come back, with their changes and settling.
    pub(super) fn remove_painting(&mut self, t: f64) {
        let latest = self.latest_s().max(0.0);
        if let Some(now) = self
            .bench
            .session
            .remove_painting(t, self.bench.take.position, latest)
        {
            self.positions_moved(now);
        }
    }

    /// Move the change of position at `was` to `now`.
    pub(super) fn move_position_change(&mut self, was: f64, now: f64) {
        let latest = self.latest_s().max(0.0);
        let at = self
            .bench
            .session
            .move_change(was, tenth(now), self.bench.take.position, latest);
        self.positions_moved(at);
    }

    /// The positions changed by hand, the watch now in `now`: the
    /// readings are cut at each change and settling again, and the
    /// charts, the steadiness tests and the Positions Test table worked
    /// out afresh.
    pub(super) fn positions_moved(&mut self, now: Position) {
        self.bench.take.position = now;
        let cycled = self.cycle_settles(f64::MAX);
        if let Some(live) = self.bench.recording.live.as_mut() {
            let heard = live.duration_s();
            let stretches = self.bench.session.stretches();
            let mut breaks: Vec<f64> = stretches
                .iter()
                .skip(1)
                .map(|s| s.0)
                .chain(self.bench.session.settles().iter().map(|s| s.1))
                .chain(cycled.iter().flat_map(|&(a, b)| [a, b]))
                .filter(|&t| t <= heard)
                .collect();
            breaks.sort_by(f64::total_cmp);
            breaks.dedup();
            live.set_breaks(breaks);
        }
        self.settles_changed();
    }

    /// A settling began, moved or went: the engine leaves it out from now
    /// on, not only once something else masks it again (#3740), and what
    /// was read is read again.
    pub(super) fn settles_changed(&mut self) {
        self.mask_engine();
        self.bench.take.rev.breaks += 1;
    }

    /// The engine's masks: those by hand with each settling left out as a
    /// mask is ([`timegrapher_core::session::with_holes`]), the settlings
    /// the strip shades, so no reading falls where the watch was just
    /// handled (#1233). While the E-STOP holds, from its press on: the
    /// hold is masked when it ends, so nothing in it is read before then
    /// either (#3298); so too from where the stand's position isn't known
    /// (#3449).
    pub(super) fn engine_masked(&self) -> Vec<(f64, f64)> {
        let mut by_hand = self.bench.take.masked.clone();
        by_hand.extend(self.bench.test.e_stop_from.map(|from| (from, f64::MAX)));
        by_hand.extend(self.not_known_open().map(|from| (from, f64::MAX)));
        by_hand.extend(self.test_turning().map(|from| (from, f64::MAX)));
        timegrapher_core::session::with_holes(&by_hand, &self.settlings(f64::MAX))
    }

    /// Every settling, merged: each move's in the session, a Positions
    /// Test's own in its unused time and a cycled run's, the turn under
    /// way running to `open_to`. What the engine culls and the strip
    /// shades as settling, one list (Hugh, Norm, #1233); the time before
    /// the test began, or that it didn't use, is read as any listening is.
    pub(super) fn settlings(&self, open_to: f64) -> Vec<(f64, f64)> {
        let test = (self.bench.test.guided_unused.iter())
            .filter(|s| s.2 == crate::guided::SETTLING)
            .map(|&(a, b, _)| (a, b));
        let all: Vec<(f64, f64)> = (self.bench.session.settles().into_iter())
            .chain(test)
            .chain(self.cycle_settles(open_to))
            .collect();
        timegrapher_core::session::with_holes(&[], &all)
    }

    /// Give the engine its masks ([`Self::engine_masked`]).
    pub(super) fn mask_engine(&mut self) {
        let masked = self.engine_masked();
        if let Some(live) = self.bench.recording.live.as_mut() {
            live.set_masked(&masked);
        }
    }

    /// Bring back the masked stretch over `t`, if there is one.
    pub(super) fn unmask_at(&mut self, t: f64) {
        let v: Vec<(f64, f64)> = self
            .bench
            .take
            .masked
            .iter()
            .copied()
            .filter(|&(a, b)| !(t >= a && t <= b))
            .collect();
        if v.len() != self.bench.take.masked.len() {
            self.set_masked(v);
        }
    }
}
