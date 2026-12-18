//! The Listen card: the position card, Listen and Stop, the Save menu, the watch and calibre lines, rate and lift, and getting a new take ready.

use super::*;
use timegrapher_core::set_rate::AutoRate;

/// Start Plan's hover (#3062, A4).
const START_PLAN_HINT: &str =
    "Start the plan: the watch counts as fully wound now, and each step runs in turn on the stand";
/// Stop Plan…'s hover.
const STOP_PLAN_HINT: &str = "End the plan now, keeping every step's take: asks first";

/// The gap between the 10 card's rows: its title, name and wind, and its
/// two rows of buttons, points (Hugh on #1745).
pub(super) const POSITION_TEN_GAP: f32 = 3.0;
/// Added to Listen's hover over a recording opened (#2108).
pub(super) const CLOSES_OPENED_HINT: &str =
    " Over a recording opened, it asks first, since listening closes the recording.";
/// Stop's hover while the input opens (#2735).
pub(super) const OPENING_STOP_HINT: &str = "Stop opening the microphone. Nothing is listened to.";
/// The size of the 10 card's position name, points.
pub(super) const POSITION_NAME_TEN_PT: f32 = 15.0;
/// The size of the 6 card's position name, points.
const POSITION_NAME_PT: f32 = 17.0;
/// The size of typed angles' name on every Current Position card,
/// points: fixed, folding by width, never shrunk to fit (Hugh 180).
const TYPED_NAME_PT: f32 = 13.0;

impl TimegrapherApp {
    /// The controls on the readings' cards, each in the rows its card
    /// left for it.
    pub(super) fn card_controls(&mut self, ui: &mut egui::Ui, out: &Readouts) {
        for &(slot, rect) in &out.slots {
            // A child of its own, not a scope: a scope would move the
            // row's cursor back up to the foot of what it drew, and the
            // panes below would be laid over the cards.
            let mut ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("card controls", slot))
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.spacing_mut().interact_size.y = theme::CONTROL_H;
            match slot {
                Slot::Position => self.position_card(&mut ui, out.position_compact),
                Slot::Listen => self.listen_buttons(&mut ui, out.listen_compact),
                Slot::WatchLine => self.watch_line(&mut ui, &out.calibre_limits),
                Slot::Calibre => self.calibre_control(&mut ui),
                Slot::RateAndLift => self.rate_and_lift(&mut ui),
            }
        }
    }

    /// Whether the Position card sets the position: while listening or
    /// stopped (paused, so a stand can turn the watch before the take
    /// carries on or after it, #3255), or before anything is on show, and
    /// never during a test, which sets it itself. An opened take's
    /// positions are its history.
    pub(super) fn position_editable(&self) -> bool {
        // A test not yet ended, running or stopped, sets it; one ended
        // (its readings in) leaves it to the card.
        let testing = self.guided_running() || self.reserve_running();
        !testing && (self.bench.session.mic() || self.bench.recording.live.is_none())
    }

    /// Why the Position card's buttons can't be pressed now.
    pub(super) fn position_lock_words(&self) -> &'static str {
        if self.reserve_cycled() {
            self.reserve_cycle_lock_words()
        } else if self.reserve_running() {
            "A Power Reserve Test runs in this one position: Stop Test to change it."
        } else if self.guided_running() {
            "The test sets the position."
        } else {
            "Shown, not set here: an opened take's positions are kept as they were."
        }
    }

    /// The position the Position card shows: the one set while it can be
    /// set, else the take's at the moment the readings show.
    pub(super) fn shown_position(&self) -> Position {
        // A run the stand turns: where it holds the watch now.
        if let Some(p) = self.reserve_cycle_here() {
            return p;
        }
        // After Stop, the next take's, picked on the card.
        if let Some(p) = self.bench.take.next_position {
            return p;
        }
        if self.position_editable() || self.running() {
            return self.bench.take.position;
        }
        // An ended cycled run: where the stand left the watch.
        if let Some(p) = self.reserve_cycle_left() {
            return p;
        }
        let at = self.latest_s();
        self.bench
            .session
            .stretches()
            .into_iter()
            .take_while(|&(t, _)| t <= at + 1e-6)
            .last()
            .map_or(self.bench.take.position, |(_, p)| p)
    }

    /// The readings cards' height: [`theme::READINGS_CARD_H`], or taller
    /// at 10 positions, where the Current Position card's name line and
    /// the picture centred on it need room between its title and its two
    /// rows of buttons (Hugh on #1745). Every card in the row takes it.
    pub(super) fn readings_card_h(&self, ctx: &egui::Context) -> f32 {
        // Button rows past the card's own, as last drawn (#3254).
        let more: f32 = ctx
            .data(|d| d.get_temp(egui::Id::new(ROWS_PAST)))
            .unwrap_or(0.0);
        if !self.card_ten() {
            return theme::READINGS_CARD_H + more;
        }
        let name = ctx.fonts_mut(|f| f.row_height(&theme::semibold(POSITION_NAME_TEN_PT)));
        let text = name.max(POSITION_PIC_TEN);
        // The title row as last drawn, its 6 | 10 switch's frame included.
        let past: f32 = ctx
            .data(|d| d.get_temp(egui::Id::new(TITLE_PAST)))
            .unwrap_or(0.0);
        let need = 2.0 * f32::from(theme::CARD_PADDING)
            + theme::TITLE_ROW_H
            + past
            + text
            + 2.0 * POSITION_ROW_TEN
            + 3.0 * POSITION_TEN_GAP
            + more;
        need.max(theme::READINGS_CARD_H)
    }

    /// The Current Position card, in `ui`'s rect inside its padding: the
    /// watch as it lies at the left, its caption and name beside it, and
    /// the six buttons, DU to CR, across the foot, the current one teal,
    /// each with a bar filling as that position is heard. At 10 (the 6 | 10
    /// in its title row), a smaller picture with the name on one line, and
    /// the four 45° stops in a second row of buttons. On a compact card,
    /// the picture smaller, the code beside it, and one pop-up instead of
    /// the buttons. The buttons set the position in a free live take; on a
    /// take on show or during a test they only show it.
    pub(super) fn position_card(&mut self, ui: &mut egui::Ui, compact: bool) {
        self.bench.test.position_card_title = if compact {
            "Position"
        } else {
            "Current Position"
        };
        let pal = theme::pal(ui);
        let here = self.shown_position();
        let mut rows = CardRows::of(ui.max_rect().expand(f32::from(theme::CARD_PADDING)));
        let settle = settle_hint(self.bench.session.settle_len());
        // Held by the E-STOP, its line in place of the codes (#3285).
        let codes = match self.held_here() {
            true => e_stop::HELD_LINE.to_string(),
            false => position_codes(here, self.position_names),
        };
        let ten = self.card_ten();
        // The six buttons' tracks, wrapped to more rows where their codes
        // need it (Hugh 197 on #3254); the card's rows above them shift up.
        let six = position_tracks(
            rows.controls,
            position_rows(
                ui.painter(),
                rows.controls.width(),
                &Position::ALL,
                self.position_names,
            ),
            POSITION_TEN_GAP,
        );
        if compact {
            note_rows_past(ui, 0.0);
        } else if !ten {
            note_rows_past(ui, rows.controls.top() - six[0].top());
            rows.controls = six[0].union(rows.controls);
        }
        let side = if compact {
            POSITION_PIC_COMPACT
        } else if ten {
            POSITION_PIC_TEN
        } else {
            POSITION_PIC
        };
        let pic = if ten && !compact {
            // Under the title row, which runs the card's width.
            egui::Rect::from_min_size(
                egui::pos2(rows.inner.left(), rows.title.bottom() + 6.0),
                Vec2::splat(side),
            )
        } else {
            // Under the title row, which runs the card's width for its
            // 6 | 10, centred between it and the buttons.
            let mid = (rows.title.bottom() + rows.controls.top()) / 2.0;
            egui::Rect::from_min_size(
                egui::pos2(rows.inner.left(), mid - side / 2.0),
                Vec2::splat(side),
            )
        };
        if !ten || compact {
            self.position_picture(ui, pic, &settle);
        }
        let painter = ui.painter().clone();
        if compact {
            return self.position_card_compact(ui, &rows, pic, &codes, &settle);
        }
        if ten {
            return self.position_card_ten(ui, &rows, pic, &codes, &settle);
        }
        self.position_caption(ui, rows.title);
        self.position_lines(ui, &rows, pic, &codes);
        // The six buttons, a segmented control across the card.
        for track in &six {
            painter.rect_filled(
                *track,
                egui::CornerRadius::same(theme::CONTROL_RADIUS),
                pal.control,
            );
        }
        let picked = self.position_buttons(ui, &[(&six, &Position::ALL)], &settle);
        if let Some(p) = picked {
            if p != self.shown_position() {
                self.pick_position(p);
            }
        }
    }

    /// The watch as it lies, in `pic`, saying on hover where it is and
    /// how a change settles.
    fn position_picture(&self, ui: &mut egui::Ui, pic: egui::Rect, settle: &str) {
        let pal = theme::pal(ui);
        let here = self.shown_position();
        // Typed angles have no such picture: the hover names them.
        if let Some(lying) = here.lying() {
            crate::icons::watch(ui.painter(), pic, lying, pal.positions, pal.text, pal.card);
        }
        ui.interact(pic, ui.id().with("position picture"), egui::Sense::hover())
            .on_hover_text(if self.position_editable() {
                format!(
                    "{}. {POSITION_HINT} {settle}",
                    here.label_in(self.position_names)
                )
            } else {
                format!(
                    "{}: {} {settle}",
                    here.label_in(self.position_names),
                    self.position_lock_words()
                )
            });
    }

    /// The Current Position card's name at 6, beside the picture `pic`,
    /// and both its `codes` under it, centred between the title and the
    /// buttons.
    fn position_lines(&mut self, ui: &mut egui::Ui, rows: &CardRows, pic: egui::Rect, codes: &str) {
        let here = self.shown_position();
        paint_position_lines(ui, rows, pic, (here, self.position_names), codes);
    }

    /// The Current Position card at 10: the title row across the card,
    /// the picture `pic` under it with the name and code on one line, and
    /// two rows of buttons, the six then the four 45° stops in hour order.
    fn position_card_ten(
        &mut self,
        ui: &mut egui::Ui,
        rows: &CardRows,
        pic: egui::Rect,
        codes: &str,
        settle: &str,
    ) {
        let pal = theme::pal(ui);
        let here = self.shown_position();
        // The title row as drawn: its 6 | 10 switch's frame runs past it.
        let title = self.position_caption(ui, rows.title).union(rows.title);
        // How far, for the card's height ([`Self::readings_card_h`]).
        let past = (title.bottom() - rows.title.bottom()).max(0.0);
        let id = egui::Id::new(TITLE_PAST);
        if ui.data(|d| d.get_temp::<f32>(id)) != Some(past) {
            ui.data_mut(|d| d.insert_temp(id, past));
            ui.ctx().request_repaint();
        }
        let foot = rows.controls.bottom();
        let row = |bottom: f32| {
            egui::Rect::from_min_max(
                egui::pos2(rows.inner.left(), bottom - POSITION_ROW_TEN),
                egui::pos2(rows.inner.right(), bottom),
            )
        };
        // Each set's rows, wrapped where their codes need it (Hugh 197 on
        // #3254): the 45° stops at the foot, the six above them.
        let width = rows.inner.width();
        let lines = |ps: &[Position]| position_rows(ui.painter(), width, ps, self.position_names);
        let (n_six, n_four) = (lines(&Position::ALL), lines(&Position::HALF_HOURS));
        let fours = position_tracks(row(foot), n_four, POSITION_TEN_GAP);
        let sixes = position_tracks(
            row(fours[0].top() - POSITION_TEN_GAP),
            n_six,
            POSITION_TEN_GAP,
        );
        note_rows_past(
            ui,
            (n_six + n_four - 2) as f32 * (POSITION_ROW_TEN + POSITION_TEN_GAP),
        );
        let first = sixes[0];
        // The name and code on one line, centred between the title and the
        // buttons and clear of both by the gap between the buttons' two
        // rows; the card is tall enough for it ([`Self::readings_card_h`]).
        // Typed angles have no picture: their name takes its room too.
        let left = if here.is_typed() {
            pic.left()
        } else {
            pic.right() + 10.0
        };
        let (top, clear) = (
            title.bottom() + POSITION_TEN_GAP,
            first.top() - POSITION_TEN_GAP,
        );
        let line = egui::Rect::from_x_y_ranges(left..=rows.inner.right(), top..=clear);
        // The name, then its code beside it where both fit the line's
        // width; else the code under the name, each folding onto another
        // line, never cut (Hugh 180: typed angles' names run long).
        let room = line.width();
        let painter = ui.painter().clone();
        let named = here.name_in(self.position_names);
        let code_font = egui::FontId::proportional(12.0);
        let one = painter.layout_no_wrap(codes.to_string(), code_font.clone(), pal.text_secondary);
        let under = painter.layout(codes.to_string(), code_font, pal.text_secondary, room);
        let pt = if here.is_typed() {
            TYPED_NAME_PT
        } else {
            POSITION_NAME_TEN_PT
        };
        let name = painter.layout(named.to_string(), theme::semibold(pt), pal.text, room);
        let beside = name.rows.len() == 1 && name.size().x + 8.0 + one.size().x <= room;
        let codes = if beside { one } else { under };
        let high = if beside {
            name.size().y
        } else {
            name.size().y + codes.size().y
        };
        let name_top = (line.center().y - high / 2.0).max(top);
        // The picture centred on the name (Hugh), kept clear of the title
        // and the buttons.
        let mid = (name_top + high / 2.0)
            .min(clear - pic.height() / 2.0)
            .max(top + pic.height() / 2.0);
        self.position_picture(
            ui,
            pic.translate(Vec2::new(0.0, mid - pic.center().y)),
            settle,
        );
        let at = egui::pos2(line.left(), name_top);
        let name_size = name.size();
        let codes_at = if beside {
            egui::pos2(
                at.x + name_size.x + 8.0,
                at.y + name_size.y / 2.0 + 1.0 - codes.size().y / 2.0,
            )
        } else {
            at + Vec2::new(0.0, name_size.y)
        };
        painter.galley(at, name, pal.text);
        painter.galley(codes_at, codes, pal.text_secondary);
        for track in sixes.iter().chain(&fours) {
            ui.painter().rect_filled(
                *track,
                egui::CornerRadius::same(theme::CONTROL_RADIUS),
                pal.control,
            );
        }
        let picked = self.position_buttons(
            ui,
            &[(&sixes, &Position::ALL), (&fours, &Position::HALF_HOURS)],
            settle,
        );
        if let Some(p) = picked {
            if p != self.shown_position() {
                self.pick_position(p);
            }
        }
    }

    /// A compact card's code for the position shown, beside the picture
    /// `pic` from `x`, in `ink`, a word a line where it is wider than
    /// `room`, and set smaller where a word is still wider or the lines too
    /// tall, so a 45° stop's longer code ("10H30", "10:30 Down") fits
    /// whole: where it is drawn.
    fn position_code_compact(
        &self,
        painter: &egui::Painter,
        rows: &CardRows,
        (x, room): (f32, f32),
        pic: egui::Rect,
        ink: egui::Color32,
    ) -> egui::Rect {
        let code = self.shown_position().code_in(self.position_names);
        // Hour Down's code is words, "10:30 Down": a line each where they
        // fit so, before any is set smaller (#3137).
        let laid = |pt: f32| painter.layout(code.to_string(), theme::semibold(pt), ink, room);
        let widest = code
            .split(' ')
            .map(|w| {
                painter
                    .layout_no_wrap(w.to_string(), theme::semibold(20.0), ink)
                    .size()
                    .x
            })
            .fold(0.0, f32::max);
        let full = laid(20.0);
        let high = rows.figure.height();
        let shrink = (room / widest).min(high / full.size().y).min(1.0);
        let galley = if shrink < 1.0 {
            laid(20.0 * shrink)
        } else {
            full
        };
        let at = egui::pos2(x, pic.center().y - galley.size().y / 2.0);
        let drawn = egui::Rect::from_min_size(at, galley.size());
        painter.with_clip_rect(rows.figure).galley(at, galley, ink);
        drawn
    }

    /// The card's caption in `rect`, with its 6 | 10 switch and help at
    /// the right.
    fn position_caption(&mut self, ui: &mut egui::Ui, rect: egui::Rect) -> egui::Rect {
        let mut ten = self.card_ten();
        let mut switched = false;
        let held = self.shown_position().is_half_hour();
        let six_hint = if held {
            "The six standard positions: held at 10 while a 45° stop is current"
        } else {
            "The six standard positions"
        };
        let drawn = caption_row(ui, rect, self.bench.test.position_card_title, |ui| {
            // Laid right to left from the help, so given 10 first to read
            // 6 | 10.
            switched = theme::segmented_in_title(
                ui,
                &mut ten,
                &[
                    (true, "10", "The six and the four 45° stops, 1H30 to 10H30"),
                    (false, "6", six_hint),
                ],
            );
        });
        // A 45° stop on show keeps the card at 10 until it is left.
        if switched && (ten || !held) {
            self.bench.test.ten_positions = ten;
            self.note_settings();
        }
        drawn
    }

    /// The Current Position card on a compact card: the two-letter code
    /// beside the picture `pic`, and one pop-up of the six where the
    /// position can be set.
    fn position_card_compact(
        &mut self,
        ui: &mut egui::Ui,
        rows: &CardRows,
        pic: egui::Rect,
        codes: &str,
        settle: &str,
    ) {
        let pal = theme::pal(ui);
        let here = self.shown_position();
        let editable = self.position_editable();
        let painter = ui.painter().clone();
        compact_caption(ui, rows.title, self.bench.test.position_card_title);
        // The code beside the picture, the name in its hover: a name
        // doesn't fit a compact card whole. A 45° stop's longer code
        // ("10H30") is set smaller to fit whole.
        let x = pic.right() + 8.0;
        let room = rows.figure.right() - x;
        // Typed angles have no code and no picture: their name in the
        // picture's room and the code's, folding onto more lines as it
        // needs, never cut or shrunk to nothing (Hugh 180).
        let code = if here.is_typed() {
            let name = painter.layout(
                here.name_in(self.position_names).to_string(),
                theme::semibold(TYPED_NAME_PT),
                pal.text,
                rows.figure.right() - pic.left(),
            );
            let at = egui::pos2(pic.left(), pic.center().y - name.size().y / 2.0);
            let drawn = egui::Rect::from_min_size(at, name.size());
            painter.galley(at, name, pal.text);
            drawn
        } else {
            self.position_code_compact(&painter, rows, (x, room), pic, pal.text)
        };
        ui.interact(code, ui.id().with("position code"), egui::Sense::hover())
            .on_hover_text(with_also(
                super::position::with_codes(here.name_in(self.position_names), codes),
                here.also_in(self.position_names),
            ));
        // The six or ten in one pop-up; their keys still pick them. Where
        // the position can't be set (a take on show, a test running),
        // no pop-up: the code beside the picture says it all.
        if self.held_here() {
            return self.held_button(ui, rows.controls);
        }
        if !editable {
            return;
        }
        let mut picked = here;
        let offered = Position::offered(self.card_ten());
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("position menu")
                .max_rect(rows.controls)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.spacing_mut().interact_size.y = theme::CONTROL_H;
        child
            .add_enabled_ui(editable, |ui| {
                // The code is beside the picture already: the pop-up
                // says what it does instead.
                // Tall enough for all ten: egui's default height shows six
                // and hides the 45° stops below a scroll (Walter, #1491).
                egui::ComboBox::from_id_salt("position")
                    .width(ui.available_width())
                    .height(f32::INFINITY)
                    .selected_text("Set")
                    .show_ui(ui, |ui| {
                        for &p in offered {
                            let key =
                                format!("{} · key {}", p.named(self.position_names), p.key_name());
                            ui.selectable_value(&mut picked, p, key);
                        }
                    })
                    .response
            })
            .inner
            .on_hover_text({
                // Hour Down has no code beside its name: the name says it.
                let codes = if codes.is_empty() {
                    here.name_in(self.position_names)
                } else {
                    codes
                };
                if editable {
                    format!("{codes}. {POSITION_HINT} {settle}")
                } else {
                    format!("{codes}: {}", self.position_lock_words())
                }
            });
        if picked != here {
            self.pick_position(picked);
        }
    }

    /// The position buttons across the Current Position card's tracks,
    /// each set of positions spread evenly along its own tracks, each with
    /// a bar filling as that position is heard; the one clicked, where the
    /// position can be set.
    fn position_buttons(
        &self,
        ui: &mut egui::Ui,
        sets: &[(&[egui::Rect], &[Position])],
        settle: &str,
    ) -> Option<Position> {
        // Held by the E-STOP: one red button across them opens All Clear
        // (#3285).
        if self.held_here() {
            let all = (sets.iter())
                .flat_map(|&(tracks, _)| tracks.iter())
                .fold(egui::Rect::NOTHING, |a, &t| a.union(t));
            self.held_button(ui, all);
            return None;
        }
        let buttons = sets
            .iter()
            .flat_map(|&(tracks, ps)| position_button_rects(tracks, ps));
        let mut picked = None;
        for (p, r) in buttons {
            if self.position_button(ui, p, r, settle) {
                picked = Some(p);
            }
        }
        picked
    }

    /// One position button in `r`, and whether it was clicked.
    fn position_button(&self, ui: &mut egui::Ui, p: Position, r: egui::Rect, settle: &str) -> bool {
        let pal = theme::pal(ui);
        let here = self.shown_position();
        let editable = self.position_editable();
        let painter = ui.painter().clone();
        {
            let sense = if editable {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let resp = ui.interact(r, ui.id().with(("position", p.code())), sense);
            let on = p == here;
            let fill = if on {
                pal.positions
            } else if editable && resp.hovered() {
                pal.control_hover
            } else {
                Color32::TRANSPARENT
            };
            let ink = if on {
                theme::ON_TEAL
            } else if editable {
                pal.text
            } else {
                pal.text_tertiary
            };
            // A bar along the foot, filling as the position is heard, full
            // at the Positions Test's Measure time; the code centred above
            // it, clear of it (#1752).
            let heard = self.recorded_in(p);
            let full = heard / self.bench.test.guided_measure_s;
            // Thin and low, so a wrapped row's full-size code stays clear
            // of it (Walter 241 on #3254).
            let bar = egui::Rect::from_min_max(
                egui::pos2(r.left() + 4.0, r.bottom() - 3.0),
                egui::pos2(r.right() - 4.0, r.bottom() - 1.0),
            );
            let live = self.bench.recording.live.is_some();
            let code_y = if live {
                (r.top() + bar.top()) / 2.0
            } else {
                r.center().y - 1.0
            };
            paint_position_face(
                &painter,
                r,
                fill,
                (p.code_in(self.position_names), ink, code_y),
            );
            if live {
                // A faint full-length track, so a part fill reads as progress.
                let fill_ink = if on { ink } else { pal.positions };
                painter.rect_filled(bar, 1.5, fill_ink.gamma_multiply(0.2));
                let mut done = bar;
                done.set_width(bar.width() * full.min(1.0) as f32);
                painter.rect_filled(done, 1.5, fill_ink);
            }
            let tip = format!(
                "{} · key {}. {} heard, settled and not masked; the bar is full at Each \
                 Position's {} (Positions Test)",
                super::position::with_codes(
                    p.name_in(self.position_names),
                    &position_codes(p, self.position_names).replace(" · ", ", ")
                ),
                p.key_name(),
                fields::duration(heard.floor()),
                fields::duration(self.bench.test.guided_measure_s)
            );
            let tip = with_also(tip, p.also_in(self.position_names));
            let resp = if editable {
                resp.on_hover_text(format!("{tip}. {settle}"))
            } else {
                resp.on_hover_text(format!("{tip}. {}", self.position_lock_words()))
            };
            resp.clicked()
        }
    }

    /// The take's length as the Listen card and the strip's Listen hover
    /// give it: its sound so far ([`timegrapher_core::take_length`], #2351).
    pub(super) fn take_length_text(&self) -> String {
        timegrapher_core::take_length::length_text(self.heard_s())
    }

    /// The Listen card's rows under its caption: Listen or Stop and Save,
    /// with the take's length and state beside them, then Average Over and
    /// Wind side by side (#1915). On a compact card, the length goes in
    /// Listen's hover.
    pub(super) fn listen_buttons(&mut self, ui: &mut egui::Ui, compact: bool) {
        let area = ui.max_rect();
        let length = self.take_length_text();
        let state = self.state_words();
        let top = egui::Rect::from_min_size(area.min, Vec2::new(area.width(), theme::FIGURE_ROW_H));
        let foot = egui::Rect::from_min_max(
            egui::pos2(area.left(), area.bottom() - theme::CONTROL_H),
            area.max,
        );
        let mut buttons = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("listen buttons")
                .max_rect(top)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        buttons.spacing_mut().item_spacing.x = LISTEN_GAP;
        let ui_b = &mut buttons;
        let length_hint = format!("\n\n{length} · {state}");
        self.listen_go(ui_b, compact.then_some(length_hint.as_str()));
        let icons = self.listen_icons();
        if icons.save {
            self.save_menu(ui_b, LISTEN_BUTTON);
        }
        if icons.headphones {
            self.headphones(ui_b);
        }
        if !compact {
            listen_length(ui_b, top, &length, state);
        }
        self.listen_fields(ui, foot);
    }

    /// Which icons the Listen card holds after Listen or Stop: the one
    /// rule for what `listen_buttons` draws and how wide `readouts` lays
    /// the card. Keyed on the mode, never on the take's state, so the
    /// card keeps its width from Listen through Stop (Hugh 115 on #2863).
    /// - Save: on the microphone only in Quick Listen (a watch's take
    ///   saves itself as it goes, and a test's at its end); on a
    ///   recording opened, as before, unless a test plays it.
    /// - The headphones: whenever the sound is the microphone's (Quick
    ///   Listen, a watch's take or a test), never on a recording opened
    ///   (#2236).
    pub(super) fn listen_icons(&self) -> ListenIcons {
        let testing = self.ready_test().is_some() || self.test_listening();
        let mic = self.bench.recording.input == Input::Microphone;
        let quick = self.bench.recording.quick_listen;
        let save = !testing
            && if mic {
                quick
            } else {
                !self.bench.session.mic() || quick
            };
        ListenIcons {
            save,
            headphones: mic,
        }
    }

    /// The headphones icon: a click hears the microphone on the output
    /// and at the volume set in Settings > General > Headphones, or
    /// stops it (#2236).
    fn headphones(&mut self, ui_b: &mut egui::Ui) {
        let pal = theme::pal(ui_b);
        let now = self.mic_heard_now();
        let hearing = &mut self.bench.recording.hearing;
        hearing.list_outputs(false);
        let output = hearing.output_label(hearing.output.as_deref());
        let hint = hearing_hint(hearing.on, now, &output, hearing.percent());
        if theme::icon_button(
            ui_b,
            Icon::Headphones,
            LISTEN_BUTTON,
            8,
            pal.accent,
            false,
            hearing.on,
        )
        .on_hover_text(hint)
        .clicked()
        {
            hearing.switch();
        }
    }

    /// Whether the take on show is listening, stopped or opened.
    pub(super) fn state_words(&self) -> &'static str {
        match self.bench.session.state() {
            session::State::Idle if self.ready_test().is_some() => "Ready",
            session::State::Idle => "Not Started",
            session::State::Listening => "Listening",
            session::State::Paused { .. } => "Stopped",
            // Only tests play a recording through as if live.
            session::State::Replaying => "Listening",
            session::State::ReplayStopped => "Stopped",
            session::State::Analysing => "Opening",
            session::State::Analysed => "Opened",
        }
    }

    /// Listen's one button: Stop while the input opens, Start Test for a
    /// test ready to start, Stop Test… during one, Stop while listening,
    /// else Listen, a take of the
    /// watch picked or a Quick Listen. The Listen card and the readings
    /// strip both draw it; `length_hint` adds the take's length to its
    /// hover where it isn't shown beside it.
    pub(super) fn listen_go(&mut self, ui_b: &mut egui::Ui, length_hint: Option<&str>) {
        let pal = theme::pal(ui_b);
        let word = |ui: &mut egui::Ui, b: egui::Button<'_>| {
            ui.add(b.min_size(Vec2::new(0.0, LISTEN_BUTTON)))
        };
        let was_listen = self.bench.recording.listen_tap.take();
        if self.opening_input() {
            // However long the sound system takes to open the input, Stop
            // lets the opening go (#2735).
            let mut hint = OPENING_STOP_HINT.to_string();
            if let Some(h) = length_hint {
                hint += h;
            }
            if theme::icon_button(ui_b, Icon::Stop, LISTEN_BUTTON, 8, pal.accent, true, false)
                .on_hover_text(hint)
                .clicked()
            {
                self.stop_opening();
            }
        } else if self.plan_running() {
            self.listen_stop_plan(ui_b);
        } else if self.ready_test() == Some(NewTake::TestPlan) {
            self.listen_start_plan(ui_b);
        } else if let Some(kind) = self.ready_test() {
            self.listen_start_test(ui_b, kind, length_hint);
        } else if self.test_listening() {
            let mut hint = "End the test now, keeping what it measured: asks first".to_string();
            if let Some(h) = length_hint {
                hint += h;
            }
            if word(ui_b, theme::secondary(ui_b, "Stop Test…"))
                .on_hover_text(hint)
                .clicked()
            {
                self.bench.test.stop_test_ask = true;
            }
        } else if self.running() && self.bench.session.mic() {
            let mut hint = STOP_HINT.to_string();
            if let Some(h) = length_hint {
                hint += h;
            }
            if theme::icon_button(ui_b, Icon::Stop, LISTEN_BUTTON, 8, pal.accent, true, false)
                .on_hover_text(hint)
                .clicked()
            {
                self.stop_listening();
            }
        } else {
            // With a watch picked, a take of it; else Quick Listen.
            let watch = self.open_watch().map(|e| e.watch.name.clone());
            let mut hint = self.listen_hint(watch.as_deref());
            let closes = self.listen_closes_opened();
            if let Some(h) = length_hint {
                hint += h;
            }
            let (now, pressed) = ui_b.input(|i| (i.time, i.pointer.any_pressed()));
            let tap = listen_tap(was_listen, now, pressed);
            self.bench.recording.listen_tap = Some(tap);
            if tap.0.is_infinite() {
                ui_b.ctx().request_repaint(); // so the count starts unprompted
            }
            let armed = tap.1;
            let refused = self.listen_refused();
            let listen = ui_b
                .add_enabled_ui(
                    !self.running() && self.bench.recording.batch.is_none() && refused.is_none(),
                    |ui| {
                        theme::icon_button(
                            ui,
                            Icon::Listen,
                            LISTEN_BUTTON,
                            8,
                            pal.accent,
                            true,
                            false,
                        )
                    },
                )
                .inner
                .on_hover_text(hint);
            // A take's own tab, or a watch another station listens to,
            // says why it doesn't listen.
            let listen = match refused {
                Some(why) => listen.on_disabled_hover_text(why),
                None => listen,
            };
            if listen.clicked() && armed {
                if closes {
                    // A ▶ beside a recording opened reads as playing it:
                    // closing it is asked about first (#2108).
                    self.confirm = Some(Confirm::CloseToListen(watch.is_some()));
                } else if watch.is_some() {
                    self.new_take(NewTake::Listen, false);
                } else {
                    // Asks only about what isn't Quick Listen's: changed
                    // masks on a recording opened, a watch's unsaved
                    // details.
                    self.quick_listen(false);
                }
            }
        }
    }

    /// The Listen card's Start Plan, for a test plan set up (#3062):
    /// greyed, saying why, where it can't start ([`Self::start_plan_why_not`]).
    fn listen_start_plan(&mut self, ui_b: &mut egui::Ui) {
        let why = self.start_plan_why_not();
        let pressed = ui_b
            .add_enabled_ui(why.is_none(), |ui| {
                ui.add(theme::primary(ui, "Start Plan").min_size(Vec2::new(0.0, LISTEN_BUTTON)))
            })
            .inner
            .on_hover_text(START_PLAN_HINT)
            .on_disabled_hover_text(why.unwrap_or_default())
            .clicked();
        if pressed {
            self.start_plan();
        }
    }

    /// The Listen card's Stop Plan… while a plan runs: asks first.
    fn listen_stop_plan(&mut self, ui_b: &mut egui::Ui) {
        let word = theme::secondary(ui_b, "Stop Plan…").min_size(Vec2::new(0.0, LISTEN_BUTTON));
        if ui_b.add(word).on_hover_text(STOP_PLAN_HINT).clicked() {
            if let Some(r) = self.bench.test.plan_run.as_mut() {
                r.stop_ask = true;
            }
        }
    }

    /// The Listen card's Start Test, for the test of `kind` ready to
    /// start; `length_hint` adds the take's length to its hover on a
    /// compact card.
    fn listen_start_test(&mut self, ui_b: &mut egui::Ui, kind: NewTake, length_hint: Option<&str>) {
        // The one place a take starts, test or not.
        let name = kind.name();
        let why = self.start_test_why_not();
        let mut hint = if let Some(g) = kind.guided() {
            match (g, g.order().first()) {
                (guided::Kind::Positions, Some(first)) => {
                    format!(
                        "Start the {name}, from {}",
                        first.name_in(self.position_names)
                    )
                }
                (_, Some(first)) => format!(
                    "Start the {name}, from {}",
                    first.label_in(self.position_names)
                ),
                (_, None) => format!(
                    "Start the {name} in the position on the {} card, with the \
                     complication off",
                    self.bench.test.position_card_title
                ),
            }
        } else {
            format!(
                "Start the {name} in the position on the {} card and run until the watch \
                 stops, keeping the computer awake. A closed lid or Sleep from a menu still \
                 stops the computer; a laptop is best left on mains power.",
                self.bench.test.position_card_title
            )
        };
        if let Some(h) = length_hint {
            hint += h;
        }
        let b = theme::primary(ui_b, "Start Test");
        let r = ui_b
            .add_enabled_ui(why.is_none(), |ui| {
                ui.add(b.min_size(Vec2::new(0.0, LISTEN_BUTTON)))
            })
            .inner;
        if r.on_hover_text(hint)
            .on_disabled_hover_text(why.unwrap_or_default())
            .clicked()
        {
            self.start_ready_test();
        }
    }

    /// The Listen card's foot row: Average Over and Wind side by side
    /// (Hugh on #1915), in the widest of their forms that fits `foot`
    /// whole ([`field_forms`]): never cut, nor set smaller. Wind before a
    /// take is the watch's, set from its menu; from a take's start, and
    /// for a take opened, the take's own, in the same box, read-only.
    fn listen_fields(&mut self, ui: &mut egui::Ui, foot: egui::Rect) {
        let pal = theme::pal(ui);
        let field = self.wind_field();
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("listen fields")
                .max_rect(foot)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 8.0;
        row.spacing_mut().interact_size.y = theme::CONTROL_H;
        let avg_now = fields::duration(self.bench.take.average_s);
        let form = fit_form(&row, &avg_now, &field.words, foot.width());
        if !form.arrows {
            row.spacing_mut().icon_width = 0.0;
            row.spacing_mut().icon_spacing = 0.0;
            // The narrowest card: the boxes' sides give up what the row
            // lacks, so both keep inside the card's padding (#2565).
            let pad = arrowless_pad(&row, &form, &avg_now, &field.words, foot.width());
            row.spacing_mut().button_padding.x = pad;
        }
        let arrows = |b: egui::ComboBox| {
            if form.arrows {
                b
            } else {
                b.icon(|_, _, _, _| {})
            }
        };
        let label = |ui: &mut egui::Ui, text: &str| {
            ui.label(
                RichText::new(text)
                    .size(FIELD_LABEL_PT)
                    .color(pal.text_secondary),
            );
        };
        if form.labels {
            label(&mut row, AVERAGE_LABEL);
        }
        let mut avg = self.bench.take.average_s;
        let avg_text = form.average(&avg_now);
        arrows(egui::ComboBox::from_id_salt("card average"))
            .width(combo_w(&row, &avg_text))
            .selected_text(avg_text)
            .show_ui(&mut row, |ui| {
                for a in AVERAGES {
                    ui.selectable_value(&mut avg, a, fields::duration(a));
                }
            })
            .response
            .on_hover_text(if form.arrows {
                format!("Average Over: {AVERAGE_REACH}")
            } else {
                // No arrow says it's a menu (Hugh on #1915).
                format!("Average Over: {avg_now}. Click to change. {AVERAGE_REACH}")
            });
        if avg != self.bench.take.average_s {
            self.set_average(avg);
        }
        if form.labels {
            label(&mut row, timegrapher_core::reading_text::WIND_FIELD);
        }
        let colour = if field.given {
            pal.text
        } else {
            pal.text_secondary
        };
        let mut picked = None;
        row.add_enabled_ui(field.settable, |ui| {
            // Open while its hours are typed: a pick closes it.
            arrows(egui::ComboBox::from_id_salt("card wind"))
                .width(ui.available_width())
                .selected_text(RichText::new(form.wind(&field.words)).color(colour))
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| picked = self.wind_menu(ui))
                .response
        })
        .inner
        .on_hover_text(if form.arrows || field.says_click {
            field.hover.clone()
        } else {
            format!("{} {WIND_CLICK}", field.hover)
        })
        .on_disabled_hover_text(&field.hover);
        if let Some(p) = picked {
            self.pick_wind(p);
        }
    }

    /// Save: what is on show kept in a watch, or as a take in a folder.
    /// Whether the Save menu offers Unsorted Takes: a Quick Listen not
    /// saved yet goes there, as File > Save puts it.
    pub(super) fn saves_into_unsorted(&self) -> bool {
        self.bench.recording.quick_listen
            && self.bench.session.saved_to().is_none()
            && self.watch_takes_dir().is_some()
    }

    pub(super) fn save_menu(&mut self, ui: &mut egui::Ui, size: f32) {
        let pal = theme::pal(ui);
        let can = self.bench.session.allows(Action::Save) && !self.saving_asked();
        // A take recording into its folder: the icon says where, and there
        // is no Save Again.
        let recording_in = self.streams().then(|| self.kept_place());
        // The watch with the newest take first.
        let watches: Vec<(String, String)> = match &self.library {
            Ok(Some(l)) if l.read_only.is_none() => self.recent_watches(),
            _ => Vec::new(),
        };
        let into_watch = self.addable_take().is_some() || self.bench.recording.quick_listen;
        let into_unsorted = can && self.saves_into_unsorted();
        let listening = self.running();
        // A take opened with painting or masks changed: kept in its folder.
        let changes = self.marks_unsaved();
        let mut picked = None;
        let (mut new, mut folder, mut unsorted, mut marks) = (false, false, false, false);
        ui.add_enabled_ui(can || changes || self.addable_take().is_some(), |ui| {
            let button = theme::icon_button(
                ui,
                Icon::Save,
                size,
                8,
                pal.accent,
                false,
                recording_in.is_some(),
            );
            let saved = self.bench.session.saved_to().is_some();
            egui::Popup::menu(&button)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                .show(|ui| {
                    // Each item on one line, the menu as wide as its
                    // longest: a watch's name broke at its hyphen (#2129).
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    if changes {
                        if ui
                            .button("Save Changes")
                            .on_hover_text(SAVE_MARKS_HINT)
                            .clicked()
                        {
                            marks = true;
                        }
                        // Only above an item: the menu never ends on a line.
                        if into_unsorted || into_watch || can {
                            ui.separator();
                        }
                    }
                    if into_unsorted {
                        if ui
                            .button("Unsorted Takes")
                            .on_hover_text(
                                "Keep this in Unsorted Takes, in the Watches view, to file \
                                 under a watch later",
                            )
                            .clicked()
                        {
                            unsorted = true;
                        }
                        ui.separator();
                    }
                    if into_watch {
                        // A Quick Listen heard is kept in one and goes on.
                        let keeps = !listening || self.bench.recording.quick_listen;
                        let heard = (listening && self.bench.recording.quick_listen)
                            .then_some(KEEP_HEARD_HINT);
                        save_menu_watches(ui, &watches, keeps, heard, can, &mut picked, &mut new);
                    }
                    if let Some(place) = &recording_in {
                        saving_to(ui, place);
                    }
                    if can
                        && recording_in.is_none()
                        && ui
                            .button(if saved {
                                "Save Again"
                            } else {
                                "Save in a Folder…"
                            })
                            .on_hover_text(SAVE_HINT)
                            .clicked()
                    {
                        folder = true;
                    }
                });
            save_icon_hover(button, recording_in.as_deref())
                .on_disabled_hover_text("Nothing to save yet, or a save is under way");
        });
        if marks {
            self.save_marks();
        }
        if let Some(id) = picked {
            self.keep_into(&id);
        }
        if unsorted {
            self.save_again();
        }
        if new {
            self.keep_in_new_watch();
        }
        if folder {
            // Save Again into the folder saved to before; else ask where.
            if self.bench.session.saved_to().is_some() {
                self.save_again();
            } else {
                self.save_recording();
            }
        }
    }

    /// The Calibre card's title: the watch on the microphone, or No Watch
    /// (Quick Listen), with ▾, the one place on the Bench that says which
    /// watch a take is of. Its menu picks No Watch, a recent watch, a new
    /// one, or finds one in Watches. The card's limits and its "?" (still
    /// "Calibre") are at the right.
    pub(super) fn watch_line(&mut self, ui: &mut egui::Ui, limits: &[(String, String)]) {
        let pal = theme::pal(ui);
        // The card at its narrowest (800 × 600): the title a step smaller,
        // No Watch without its "(Quick Listen)".
        let narrow = ui.available_width() < NARROW_TITLE_W;
        // A watch with no calibre whose Beat Rate field is hidden for
        // width: the beat rates head this menu.
        let rates_here = self.rates_in_title_menu(ui);
        // The take's own watch where it isn't in Watches, as the status
        // bar names it (Hugh).
        let named = self.named_watch();
        let name = named
            .as_ref()
            .map_or_else(|| NO_WATCH.to_string(), |w| w.0.clone());
        let title = match named {
            None if narrow => NO_WATCH_SHORT,
            _ => name.as_str(),
        };
        let hover = self.watch_line_hover();
        let font = theme::semibold(if narrow { 12.0 } else { 13.0 });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            theme::help(ui, "Calibre", &help::CALIBRE);
            if !limits.is_empty() {
                let sentences: Vec<String> = limits.iter().map(|l| l.1.clone()).collect();
                // Shortened as every card's limits are (#1810), in what the
                // watch's whole name leaves (Hugh, #1813); the bare chip
                // where nothing else fits, the name cut only then.
                let name_w = ui.fonts_mut(|f| {
                    f.layout_no_wrap(format!("{title} ⏷"), font.clone(), pal.text_secondary)
                        .size()
                        .x
                });
                let room = ui.available_width() - ui.spacing().item_spacing.x - name_w;
                let text = readouts::limits_chip_words(limits, |w| theme::chip_w(ui, w) <= room);
                theme::chip(ui, &text, "Calibre", &sentences, ui.available_width());
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                // Level with the other cards' captions: no padding, and
                // only the title row's height, not a control's.
                ui.spacing_mut().button_padding = Vec2::new(0.0, 0.0);
                ui.spacing_mut().interact_size.y = theme::TITLE_ROW_H;
                // The name is cut, never the ⏷.
                let title = elide(ui, title, " ⏷", &font, ui.available_width());
                let button = ui
                    .add(
                        egui::Button::new(
                            RichText::new(title).font(font).color(pal.text_secondary),
                        )
                        .frame_when_inactive(false),
                    )
                    .on_hover_text(hover);
                egui::Popup::menu(&button)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                    .show(|ui| self.watch_line_menu(ui, rates_here));
            });
        });
    }

    /// The Calibre card's title hover: the watch on the microphone, and
    /// for a take's own watch not open from Watches, whether Watches hold
    /// a watch of that name (core's [`library::Library::find`], Hugh on
    /// #2857).
    pub(super) fn watch_line_hover(&self) -> String {
        let named = self.named_watch();
        let name = named.as_ref().map_or(NO_WATCH, |w| w.0.as_str());
        let note = match &named {
            Some((n, false)) => {
                let found = match &self.library {
                    Ok(Some(l)) => l.find(n).map(|e| e.watch.name.clone()),
                    _ => None,
                };
                match found {
                    Some(n) => format!(
                        "\n\nNamed in this take; {n} is in your Watches, but this take isn't"
                    ),
                    None => "\n\nNamed in this take; not in your Watches".to_string(),
                }
            }
            _ => String::new(),
        };
        format!(
            "Calibre: the watch on the microphone, {name}. Click to pick another, No Watch for \
             a Quick Listen, or find one in Watches.{note}"
        )
    }

    /// The Watch line's menu: No Watch (Quick Listen), up to five recent
    /// watches, Add to Watches… for a take's own watch not in them, New
    /// Watch… and Find in Watches…. Another watch can't be
    /// picked while listening: the readings so far are of this one.
    pub(super) fn watch_line_menu(&mut self, ui: &mut egui::Ui, rates_here: bool) {
        let pal = theme::pal(ui);
        // As wide as its longest line, not the title's button.
        ui.set_min_width(WATCH_MENU_W);
        if rates_here {
            ui.label(
                RichText::new("Beat Rate (hidden at this width)")
                    .small()
                    .color(pal.text_tertiary),
            )
            .on_hover_text(format!(
                "{} Widen the window to type a rate.",
                self.bph_hint()
            ));
            // Short, as the menu is the watch's: the rate set, Auto, and
            // the other standard rates one level down.
            let mut bph = self.bench.take.bph;
            let item = |ui: &mut egui::Ui, bph: &mut Option<u32>, v: Option<u32>, words: &str| {
                let r = theme::menu_item(ui, v == self.bench.take.bph, words);
                if r.clicked() {
                    *bph = v;
                }
                r
            };
            if let Some(b) = self.bench.take.bph {
                item(ui, &mut bph, Some(b), &format!("{b} bph"));
            }
            item(ui, &mut bph, None, "Auto").on_hover_text("Found from the first seconds of beats");
            ui.menu_button("Other Rates", |ui| {
                for b in STANDARD_BPH
                    .into_iter()
                    .filter(|&b| Some(b) != self.bench.take.bph)
                {
                    item(ui, &mut bph, Some(b), &format!("{b} bph"));
                }
            });
            if bph != self.bench.take.bph {
                self.change_bph(bph);
                self.save_card_to_watch();
            }
            ui.separator();
        }
        let free = !self.running();
        // A Quick Listen heard can still be given its watch.
        let keeps = free || self.bench.recording.quick_listen;
        if !free {
            // Said once, above what it dims, so no hint covers a row.
            ui.label(
                RichText::new(if keeps {
                    "Keep this take in a watch: listening goes on"
                } else {
                    "Stop listening to pick another watch"
                })
                .small()
                .color(pal.text_tertiary),
            );
        }
        // Not ticked for a take's own watch that isn't in Watches.
        let none = self.named_watch().is_none();
        if ui
            .add_enabled_ui(free, |ui| theme::menu_item(ui, none, NO_WATCH))
            .inner
            .on_hover_text(QUICK_LISTEN_HINT)
            .clicked()
        {
            self.line_pick(None, false);
        }
        let recent = self.recent_watches();
        if !recent.is_empty() {
            ui.separator();
            ui.label(RichText::new("Recent").small().color(pal.text_tertiary));
        }
        for (id, name) in recent.into_iter().take(RECENT_WATCHES) {
            let on = self.watches_view.watch_open.as_deref() == Some(id.as_str());
            if ui
                .add_enabled_ui(keeps, |ui| theme::menu_item(ui, on, &name))
                .inner
                .on_hover_text(if free {
                    "Listen and the tests take this watch, saved into it"
                } else {
                    KEEP_HEARD_HINT
                })
                .clicked()
            {
                self.line_pick(Some(id), false);
            }
        }
        ui.separator();
        // A take from outside Watches that names its own watch (#1628).
        self.own_watch_item(ui);
        if ui
            .button("New Watch…")
            .on_hover_text("Add a watch: its name, calibre, lift angle and beat rate")
            .clicked()
        {
            self.open_new_watch_form();
            self.watches_view.new_watch_on_mic = true;
        }
        if ui
            .button("Find in Watches…")
            .on_hover_text("Show the Watches view with its search field ready to type in")
            .clicked()
        {
            self.find_in_watches();
        }
    }

    /// A watch, or No Watch (`None`), picked on the Watch line: the watch
    /// on the microphone, so a take on show is put away first and the card
    /// shows the watch picked at once. Unsaved sound is asked about first,
    /// Quick Listen's too: sound never goes without a question here.
    pub(super) fn line_pick(&mut self, id: Option<String>, asked: bool) {
        if self.running() {
            // A Quick Listen heard is kept in the watch, and goes on.
            if let Some(id) = id.filter(|_| self.bench.recording.quick_listen) {
                self.keep_in_watch(&id);
            }
            return;
        }
        let again = id.clone();
        if self.behind_save(move |a| a.line_pick(again, asked)) || self.saving_busy() {
            return;
        }
        // A recording opened from outside the Watches folder stays, as it
        // was measured, to be kept in the watch picked (#1966).
        let keeps = id.is_some() && self.shown_outside_watches();
        if !keeps && (self.bench.recording.live.is_some() || self.bench.session.recorder.is_some())
        {
            if !asked && self.line_pick_asks() {
                self.confirm = Some(Confirm::PickWatch(id));
                return;
            }
            self.new_session();
        }
        match id {
            Some(id) => self.pick_watch(&id),
            None => self.pick_unsorted(),
        }
    }

    /// Whether the Watch line asks before putting the take on show away:
    /// what any new take asks about, and Quick Listen's unsaved sound too.
    pub(super) fn line_pick_asks(&self) -> bool {
        self.needs_save_confirmation() || self.quick_unsaved() && self.unsaved_s() > 5.0
    }

    /// The library's watches, the one with the newest take first.
    fn recent_watches(&self) -> Vec<(String, String)> {
        match &self.library {
            Ok(Some(l)) => watches::shown(l, "", watches::Sort::LastTake)
                .into_iter()
                .map(|e| (e.watch.id.clone(), e.watch.name.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The Calibre card's figure row: the Calibre pop-up, or a watch's
    /// calibre named where the watch sets it. Where the controls row is
    /// too narrow for the beat rate beside the lift, the beat rates sit in a
    /// Beat Rate submenu of the Calibre menu, or for a watch with no calibre
    /// head the title's menu.
    pub(super) fn calibre_control(&mut self, ui: &mut egui::Ui) {
        if !self.take_shows_rate_and_lift() {
            return self.calibre_line(ui);
        }
        let pal = theme::pal(ui);
        if self.card_watch().is_some() {
            // A watch's calibre is the watch's to set.
            calibre_figure(ui, "No Calibre", pal.text_tertiary).on_hover_text(
                "This watch has no calibre the table knows. Edit… on the watch sets it, and \
                 with it the beat rate and lift angle.",
            );
            return;
        }
        let heard = self.bph_heard();
        let auto = self.auto_rate();
        // The rate Manage Calibres… starts its table at.
        let rate = match self.bench.take.bph {
            Some(b) => Some((b, "the beat rate set on the Calibre card")),
            None => heard.map(|b| (b, "the rate found from the beats")),
        };
        let current = self.bench.take.calibre.clone();
        let mut bph = self.bench.take.bph;
        let picked = if self.rate_words_here(ui).is_some() || self.bph_set_by_calibre() {
            self.cal.picker(ui, &current, rate)
        } else {
            // Too narrow for both under the picker: the lift keeps the
            // controls row, since Auto finds the beat rate and nothing
            // finds the lift, and the beat rates go in a submenu here.
            let how = self.bph_hint();
            let mut first = |ui: &mut egui::Ui| {
                let found = rate_row_words(bph, auto);
                // One row under the search, its rates in a submenu, so the
                // field and the calibres keep the menu's room at 800 wide.
                ui.separator();
                ui.menu_button(found, |ui| {
                    // A beat rate picked closes the menu, as a calibre does.
                    let was = bph;
                    fields::bph_choices(ui, &mut bph, true);
                    if bph != was {
                        ui.close();
                    }
                })
                .response
                .on_hover_text(how.as_str());
            };
            self.cal
                .picker_with(ui, &current, rate, "Not Set", Some(&mut first))
        };
        if let Some(p) = picked {
            self.pick_calibre(p);
        } else if bph != self.bench.take.bph {
            self.change_bph(bph);
        }
    }

    /// A calibre picked on the Calibre card. The one already named,
    /// picked again over a take read on Auto or at another rate, reads the
    /// take at its beat rate, as its chip says (Hugh 65 on #2432).
    pub(super) fn pick_calibre(&mut self, name: String) {
        let again = self.cal.current_name(&name) == self.bench.take.calibre;
        let rate = self.cal.bph(&self.bench.take.calibre);
        match rate.filter(|_| again && !self.read_at_calibre_rate()) {
            Some(cb) => {
                self.cal.remember(&self.bench.take.calibre.clone());
                self.change_bph(Some(cb));
                self.note_settings();
            }
            None => self.set_calibre(name),
        }
    }

    /// Whether the calibre sets the beat rate: a watch's calibre the
    /// table knows, or a calibre picked whose beat rate it gives, where
    /// the take is read at that rate. A take read on Auto, or at another
    /// rate, over a calibre picked shows the Beat Rate pop-up (Hugh 65 on
    /// #2432).
    pub(super) fn bph_set_by_calibre(&self) -> bool {
        !self.take_shows_rate_and_lift() || self.read_at_calibre_rate()
    }

    /// Whether the take is read at its calibre's beat rate: the calibre
    /// gives one, and it is the rate set.
    pub(super) fn read_at_calibre_rate(&self) -> bool {
        self.cal
            .bph(&self.bench.take.calibre)
            .is_some_and(|cb| self.bench.take.bph == Some(cb))
    }

    /// How the reading shown came by its beat rate on Auto, in core's one
    /// rule ([`AutoRate::of`], as the session header has it): found, or
    /// heard off every standard rate; none with no watch heard.
    pub(super) fn auto_rate(&self) -> Option<AutoRate> {
        self.card_reading()
            .and_then(|r| AutoRate::of(&r.caveats, r.watch_heard, r.bph))
    }

    /// The calibre's beat rate, where the take is read at another, with
    /// how it is read: "read at 18000 bph", or on Auto "read on Auto:
    /// 17571 bph heard" (Hugh 65 on #2432). None at the calibre's rate, on
    /// Auto at the rate found equal to it, or with no watch heard.
    pub(super) fn calibre_rate_not_read_at(&self) -> Option<(u32, String)> {
        let cb = self.cal.bph(&self.bench.take.calibre)?;
        match (self.bench.take.bph, self.auto_rate()) {
            (Some(b), _) => (b != cb).then(|| (cb, format!("read at {b} bph"))),
            (None, Some(a)) => {
                (a != AutoRate::Found(cb)).then(|| (cb, format!("read on Auto: {}", a.text())))
            }
            (None, None) => None,
        }
    }

    /// What a take read on Auto says of its beat rate (Hugh 65 on #2432):
    /// the calibre's rate where it gives one, then "This take is read on
    /// Auto", with the rate found or heard. None where a rate is set.
    pub(super) fn read_on_auto_words(&self) -> Option<String> {
        if self.bench.take.bph.is_some() {
            return None;
        }
        let calibre = &self.bench.take.calibre;
        let beats = self
            .cal
            .bph(calibre)
            .map(|cb| format!("The {calibre} beats at {cb} bph. "))
            .unwrap_or_default();
        Some(match self.auto_rate() {
            Some(a) => format!("{beats}This take is read on Auto: {}.", a.text()),
            None => format!("{beats}This take is read on Auto."),
        })
    }

    /// What the beat rate's pop-up is, for its hover. A rate heard on Auto
    /// off every standard rate is named as the take reads it
    /// ([`Self::read_on_auto_words`]), since the box may give it without
    /// "Auto" (Hugh 124 on #2952, Walter 169 on #2979).
    pub(super) fn bph_hint(&self) -> String {
        const SET_IT: &str = "Type a rate, or pick one with ⏷, to set it.";
        let heard = self.bph_heard();
        match (self.bench.take.bph, heard, self.auto_rate()) {
            (Some(_), _, _) => "Beats per hour, set here, so the readings use it rather than \
                                finding it from the beats. Auto finds it again."
                .to_string(),
            (None, _, Some(AutoRate::Heard(_))) => {
                format!("{} {SET_IT}", self.read_on_auto_words().unwrap_or_default())
            }
            (None, Some(_), _) => "Beats per hour: Auto, found from the first seconds of beats \
                                   as the nearest standard rate. Type a rate, or pick one with \
                                   ⏷, to set it, for a watch that beats at an unusual rate or \
                                   runs far off."
                .to_string(),
            (None, None, _) => {
                format!(
                    "Beats per hour: Auto finds it from the first few seconds of beats. {SET_IT}"
                )
            }
        }
    }

    /// The beat rate found by listening, as the reading shown has it,
    /// and only where that reading hears a watch: the verdict that blanks
    /// its rate blanks its beat rate. With no watch heard, the rate the
    /// engine last listened at is not a finding (Norm, #1972).
    pub(super) fn bph_heard(&self) -> Option<u32> {
        self.card_reading()
            .filter(|r| r.watch_heard)
            .and_then(|r| r.bph)
    }

    /// The beat rate in the Calibre card's row, in words that say whether
    /// it was found or set; `auto` is how Auto came by it
    /// ([`Self::auto_rate`]).
    pub(super) fn bph_shown(&self, auto: Option<AutoRate>) -> String {
        match self.bph_parts(auto) {
            (Some(how), rate) if rate.is_empty() => how.to_string(),
            (Some(how), rate) => format!("{how} {rate}"),
            (None, rate) => rate,
        }
    }

    /// [`Self::bph_shown`] in its two parts: how the rate was come by,
    /// "Auto" for one found by listening, and the rate itself: "28800"
    /// found, "17571 heard" off every standard rate, or "18000 bph" set
    /// (empty on Auto with no watch heard). A take on Auto says Auto,
    /// whatever its calibre (Hugh 65 on #2432). The readings strip writes
    /// the rate alone where it is narrow (#1526).
    pub(super) fn bph_parts(&self, auto: Option<AutoRate>) -> (Option<&'static str>, String) {
        const AUTO: &str = "Auto";
        match (self.bench.take.bph, auto) {
            (Some(b), _) => (None, format!("{b} bph")),
            (None, Some(AutoRate::Found(b))) => (Some(AUTO), b.to_string()),
            (None, Some(a)) => (Some(AUTO), format!("{} {}", a.figure(), a.word())),
            (None, None) => (Some(AUTO), String::new()),
        }
    }

    /// The Calibre card's controls row: the lift angle, then the beat
    /// rate, each as text where the calibre sets it. Where the row is too
    /// narrow for both, the lift alone (nothing finds it, while Auto finds
    /// the beat rate), the beat rates in a submenu of the Calibre menu.
    pub(super) fn rate_and_lift(&mut self, ui: &mut egui::Ui) {
        let rate_words = self.rate_words_here(ui);
        let both = rate_words.is_some();
        let watch_sets = !self.take_shows_rate_and_lift();
        let calibre = self.bench.take.calibre.clone();
        let set_by = move |what: &str| {
            if watch_sets {
                format!("The watch's calibre sets the {what}. Edit… on the watch changes it.")
            } else {
                format!(
                    "The {calibre} calibre sets the {what}. Set Calibre to Not Set to set another."
                )
            }
        };
        // The beat rate in words that say whether it was found or set, in
        // the room it takes at the end of the row.
        let bph_set = self.bph_set_by_calibre();
        let shown = rate_words.clone().unwrap_or_default();
        let lift_w = if both {
            ui.available_width() - self.rate_box_w(ui, &shown) - ui.spacing().item_spacing.x
        } else {
            ui.available_width()
        };
        // A watch with no calibre keeps what is set here.
        let saved_to = match self.card_watch() {
            Some(e) if self.watch_sets_here() => format!(" Saved to {}.", e.watch.name),
            _ => String::new(),
        };
        // A calibre whose escapement isn't measured yet says so in place
        // of the lift angle: the short tag, the sentence and its source
        // in the hover (#1872).
        if let Some((_, why)) = self.escapement_unsupported() {
            let tag = timegrapher_core::calibres::Escapement::TAG.to_string();
            card_fact(ui, "", tag, &why, lift_w);
        } else if self.lift_settable() {
            let mut tail = saved_to.clone();
            if !both && !self.bph_set_by_calibre() && self.watch_sets_here() {
                tail += " Beat Rate is hidden at this width: it heads the menu on the card's \
                         title.";
            }
            self.lift_field(ui, lift_w, &tail);
        } else {
            card_fact(
                ui,
                "Lift",
                format!("{}°", fields::plain(self.bench.take.lift_deg)),
                &set_by("lift angle"),
                lift_w,
            );
        }
        if !both {
            return;
        }
        if bph_set {
            // A watch's calibre on Auto doesn't set the rate (#2432).
            let hover = self
                .read_on_auto_words()
                .unwrap_or_else(|| set_by("beat rate"));
            card_fact(ui, "", shown, &hover, ui.available_width());
            return;
        }
        // The rest of the row, so it ends on the card's right edge as the
        // Calibre pop-up does.
        let (resp, set) =
            fields::bph_field(ui, "bph", self.bench.take.bph, &shown, ui.available_width());
        resp.on_hover_text(format!("{}{saved_to}", self.bph_hint()));
        match set {
            Some(Ok(bph)) if bph != self.bench.take.bph => {
                self.change_bph(bph);
                self.save_card_to_watch();
            }
            // Refused: the box puts back its rate, the status bar says why.
            Some(Err(why)) => self.error(why),
            _ => {}
        }
    }

    /// The beat rate's words where the Calibre card's controls row holds
    /// them beside the lift, else None: the card's narrow form, the rate
    /// heading the Calibre menu. The lift gets the room for its value and
    /// ▾ first, measured; then the rate's words, longest first:
    /// `Auto 17571 heard`, then `17571 heard` (Hugh 124 on #2952). Never
    /// cut, never a smaller font.
    pub(super) fn rate_words_here(&self, ui: &mut egui::Ui) -> Option<String> {
        let row = ui.available_width();
        let lift = show_degrees(self.bench.take.lift_deg);
        let lift_w = words_w(ui, "Lift") + 4.0 + words_w(ui, &lift) + fields::COMBO_CHROME_W;
        let room = row - lift_w - ui.spacing().item_spacing.x;
        let auto = self.auto_rate();
        let full = self.bph_shown(auto);
        // Only a rate heard on Auto has a short form: its "heard" says how
        // it was come by. A bare "28800" would read as set (Hugh 132 on
        // #2979).
        let short = match (self.bench.take.bph, auto) {
            (None, Some(a @ AutoRate::Heard(_))) => Some(format!("{} {}", a.figure(), a.word())),
            _ => None,
        };
        let forms: Vec<String> = std::iter::once(full).chain(short).collect();
        // A rate the calibre sets that doesn't fit leaves the row, as
        // before: never cutting the lift (Vernon 205 on #2979).
        forms.into_iter().find(|w| self.rate_box_w(ui, w) <= room)
    }

    /// Whether the beat rates head the card title's menu: a watch with no
    /// calibre whose Beat Rate field the controls row can't hold.
    pub(super) fn rates_in_title_menu(&self, ui: &mut egui::Ui) -> bool {
        self.rate_words_here(ui).is_none() && self.watch_sets_here() && !self.bph_set_by_calibre()
    }

    /// The room the beat rate's box takes for `words`: as wide as them,
    /// as text where the calibre sets the rate, else as the field, never
    /// narrower than the widest rate typed, so a bare "Auto" shows every
    /// digit as it is typed (Walter 164 on #2950).
    fn rate_box_w(&self, ui: &mut egui::Ui, words: &str) -> f32 {
        if self.bph_set_by_calibre() {
            return words_w(ui, words) + 4.0;
        }
        let widest = format!("{} bph", timegrapher_core::input_domain::BPH_RANGE.end());
        words_w(ui, words).max(words_w(ui, &widest)) + fields::COMBO_CHROME_W
    }

    /// Whether the card's Lift and Beat Rate belong to the watch picked: a
    /// watch with no calibre the table knows, so what is set here is
    /// saved to it, as Edit Watch would.
    pub(super) fn watch_sets_here(&self) -> bool {
        self.card_watch().is_some() && self.cal.find(&self.bench.take.calibre).is_none()
    }

    /// The watch whose calibre, lift and beat rate the Calibre card
    /// shows: the watch picked, unless the take on show is a recording
    /// opened from outside the Watches folder. That stays as it was
    /// measured until it is kept in the watch (#1966), so the card shows
    /// the take's own settings and saves nothing to the watch (#2122).
    pub(super) fn card_watch(&self) -> Option<&library::WatchEntry> {
        self.open_watch().filter(|_| !self.shown_outside_watches())
    }

    /// The card's lift angle and beat rate saved to the watch picked, when
    /// they are its to keep (see [`Self::watch_sets_here`]).
    pub(super) fn save_card_to_watch(&mut self) {
        if !self.watch_sets_here() {
            return;
        }
        let Some(mut w) = self.open_watch().map(|e| e.watch.clone()) else {
            return;
        };
        if w.lift == Some(self.bench.take.lift_deg) && w.bph == self.bench.take.bph {
            return;
        }
        w.lift = Some(self.bench.take.lift_deg);
        w.bph = self.bench.take.bph;
        let saved = match &mut self.library {
            Ok(Some(lib)) => lib.update(&w),
            _ => Err("there is no Watches folder".into()),
        };
        if let Err(e) = saved {
            self.error(format!("Couldn't save to {}: {e}", w.name));
        }
    }

    /// A new take of the watch picked: a new session on the microphone,
    /// asking first when there is unsaved sound, then listening, or the
    /// Positions Test or the Power Reserve Test.
    pub(super) fn new_take(&mut self, kind: NewTake, asked: bool) {
        // A test is set up over a Quick Listen still listening, which
        // stops once its sound is asked about; never over a test.
        let over =
            kind == NewTake::Listen || self.test_listening() || !self.bench.recording.quick_listen;
        if self.refuse_mic()
            || self.behind_save(move |a| a.new_take(kind, asked))
            || self.saving_busy()
            || (self.running() && over)
            || self.opening_input()
        {
            return;
        }
        if !asked && self.new_take_asks(kind) {
            self.confirm = Some(Confirm::NewTake(kind));
            return;
        }
        if self.running() {
            self.pause();
        }
        self.take_setup();
        match kind {
            NewTake::Listen => {
                self.leave_ready_test();
                self.start_microphone();
            }
            NewTake::Positions
            | NewTake::Poise
            | NewTake::Complication
            | NewTake::PowerReserve
            | NewTake::TestPlan => self.get_ready(kind),
        }
    }

    /// Set a test up on the clear Bench: its pane shown, the Position
    /// card live, waiting for Start Test on the Listen card.
    fn get_ready(&mut self, kind: NewTake) {
        self.note_bench_before();
        self.bench.test.test_ready = Some(kind);
        self.message = None;
        self.watches_view.view = View::Bench;
        // Start Test is on the Listen card, in the readings: shown, so the
        // test set up can be started without the View menu (#2383).
        self.bench.panes_view.show_readings = true;
        if kind == NewTake::Positions {
            // Where the test begins.
            self.set_position(guided::ORDER[0]);
            self.bench.test.guided_earlier_for = None;
            self.find_full_wind();
            self.reveal_pane(Pane::PositionsTest);
        } else if kind == NewTake::Poise {
            // The card shows the eight with its buttons for them (Hugh's
            // spec): at 10 from here on, until switched back.
            self.bench.test.ten_positions = true;
            self.set_position(guided::POISE_ORDER[0]);
            self.reveal_pane(Pane::DynamicPoise);
        } else if kind == NewTake::Complication {
            // In the position the card shows: set it there first.
            self.reveal_pane(Pane::Complication);
        } else if kind == NewTake::TestPlan {
            // A plan set up anew: the run shown before is let go. Its
            // steps' timings were put back as each ended or it stopped.
            self.bench.test.plan_run = None;
            self.bench.test.run_down = None;
            self.reveal_pane(Pane::TestPlan);
        } else {
            self.reveal_pane(Pane::PowerReserve);
        }
    }

    /// Leave the test set up, with nothing started: the full-wind test
    /// picked or loaded for it goes too, so it isn't shown on the Bench
    /// after.
    pub(super) fn leave_ready_test(&mut self) {
        // Set up only, never begun: the card goes back as it was.
        if self.ready_test().is_some() {
            self.bench_back(false);
        }
        self.bench.test.test_ready = None;
        self.set_compare_with(None, false);
        self.bench.test.guided_choices.clear();
        self.bench.test.guided_earlier_for = None;
    }

    /// The test set up and waiting for Start Test, while the Bench stays
    /// clear.
    pub(super) fn ready_test(&self) -> Option<NewTake> {
        self.bench.test.test_ready.filter(|_| {
            self.bench.recording.live.is_none()
                && !self.running()
                && self.bench.recording.batch.is_none()
        })
    }

    /// Whether a test is under way and listening: the Listen card's Stop
    /// asks first.
    pub(super) fn test_listening(&self) -> bool {
        self.running() && (self.guided_running() || self.reserve_running())
    }

    /// Why Start Test can't start the test set up, if it can't.
    pub(super) fn start_test_why_not(&self) -> Option<String> {
        // A take still being read to compare with: Start waits for its
        // result, never taking the one it replaces (#2411).
        if let Some(r) = self
            .bench
            .test
            .compare_take
            .as_ref()
            .filter(|_| self.ready_test() == Some(NewTake::Positions))
        {
            return Some(format!("Reading {} to compare with…", r.name));
        }
        // A cycle with no named position to turn to (Hugh 167 on #3114).
        if self.ready_test() == Some(NewTake::PowerReserve) && self.reserve_positions_blocked() {
            return Some(reserve_cycle::NO_NAMED_STOP.into());
        }
        let w = self.open_watch()?;
        if self.ready_test() != Some(NewTake::Positions)
            || !self.bench.test.guided_after
            || self.bench.test.guided_earlier.is_some()
        {
            return None;
        }
        Some(if self.bench.test.guided_choices.is_empty() {
            format!(
                "{} has no Full Wind Positions Test from {}.",
                w.watch.name,
                guided::full_wind_ago()
            )
        } else {
            "Pick the full-wind test to compare with, in Compare With.".to_string()
        })
    }

    /// Start the test set up, from the Listen card's Start Test.
    pub(super) fn start_ready_test(&mut self) {
        let Some(kind) = self.ready_test() else {
            return;
        };
        // A plan is started by Start Plan, which the runner brings (A4).
        if kind == NewTake::TestPlan {
            return;
        }
        self.find_full_wind();
        if self.start_test_why_not().is_some() {
            return;
        }
        self.bench.test.test_ready = None;
        match kind {
            NewTake::Positions => self.start_guided(self.bench.test.guided_earlier.clone()),
            NewTake::Poise => self.start_poise(),
            NewTake::Complication => self.start_complication(),
            _ => self.start_reserve_asked(true),
        }
        if self.opening_input() {
            // Stop while it opens sets the test up again (#2735).
            self.bench.test.ready_while_opening = Some(kind);
        }
    }

    /// For a watch set up for 24 Hours After, the full-wind tests from
    /// [`guided::FULL_WIND_HOURS`] ago kept in its takes, for the next
    /// Positions Test to be set against the one picked. Searched again
    /// only when the watch, Wind, the minute or its takes have changed
    /// since; a pick no longer among them is dropped. With no watch, the
    /// half is what Load Full Wind… loads.
    pub(super) fn find_full_wind(&mut self) {
        self.find_full_wind_at(guided::unix_now());
    }

    /// [`Self::find_full_wind`] at `now`, Unix seconds.
    pub(super) fn find_full_wind_at(&mut self, now: f64) {
        // For a test set up, and wherever Compare With shows, a test done
        // or none set up yet included (#1714).
        if self.bench.test.test_ready != Some(NewTake::Positions) && !self.compare_with_shown() {
            return;
        }
        let dir = self.open_watch().map(|e| e.dir.join(library::TAKES));
        let changed = dir
            .as_ref()
            .and_then(|d| std::fs::metadata(d).ok())
            .and_then(|m| m.modified().ok());
        let mut takes: Vec<std::ffi::OsString> = dir
            .as_ref()
            .and_then(|d| std::fs::read_dir(d).ok())
            .map(|r| r.flatten().map(|e| e.file_name()).collect())
            .unwrap_or_default();
        takes.sort();
        let key = (
            self.watches_view.watch_open.clone(),
            self.bench.test.guided_after,
            (now / 60.0).floor() as i64,
            changed,
            takes,
        );
        if self.bench.test.guided_earlier_for.as_ref() == Some(&key) {
            return;
        }
        // Another watch, or Wind changed: nothing picked carries over.
        let same = self
            .bench
            .test
            .guided_earlier_for
            .as_ref()
            .is_some_and(|k| (&k.0, k.1) == (&key.0, key.1));
        self.bench.test.guided_earlier_for = Some(key);
        self.bench.test.guided_choices = match dir {
            Some(dir) if self.bench.test.guided_after => guided::full_winds_in(&dir, now),
            _ => Vec::new(),
        };
        let from_file = self.bench.test.guided_earlier_file;
        let listed = |e: &guided::FullWind| self.bench.test.guided_choices.contains(e);
        if !same {
            // Another watch: a take still being read for the last goes.
            self.set_compare_with(None, false);
        } else if !(from_file || self.bench.test.guided_earlier.as_ref().is_some_and(listed)) {
            self.bench.test.guided_earlier = None;
            self.bench.test.guided_earlier_file = false;
        }
    }

    /// How long until the full-wind search should run again, at the next
    /// minute after `now` (Unix seconds), while a Positions Test waits on
    /// one: an idle Bench draws nothing, so without this a full-wind test
    /// reaching its 12 hour mark, or a take added or removed, is seen only
    /// when the mouse moves.
    pub(super) fn full_wind_recheck(&self, now: f64) -> Option<Duration> {
        (self.ready_test() == Some(NewTake::Positions) || self.compare_with_shown())
            .then_some(())
            .filter(|_| self.bench.test.guided_after && self.open_watch().is_some())
            .map(|_| Duration::from_secs_f64(60.0 - now.rem_euclid(60.0) + 0.05))
    }

    /// Whether the Positions Test's toolbar shows Compare With: a watch
    /// set for 24 Hours After, no Positions Test under way.
    pub(super) fn compare_with_shown(&self) -> bool {
        self.bench.test.guided_after && self.open_watch().is_some() && !self.guided_running()
    }

    /// Listen's hover: a take of the watch picked (`watch`) or a Quick
    /// Listen, and over a recording opened that it asks first (#2108).
    pub(super) fn listen_hint(&self, watch: Option<&str>) -> String {
        let mut hint = match watch {
            Some(name) => format!(
                "Listen to {name}: a new take, saved into it as it goes. For a Quick \
                 Listen with no watch, pick No Watch (Quick Listen) on the Calibre \
                 card's title."
            ),
            None => QUICK_LISTEN_HINT.to_string(),
        };
        if self.listen_closes_opened() {
            hint += CLOSES_OPENED_HINT;
        }
        hint
    }

    /// Whether Listen closes a recording opened, with nothing unsaved in
    /// it, and so asks first (#2108). With changes unsaved, the question
    /// about throwing them away is asked instead.
    pub(super) fn listen_closes_opened(&self) -> bool {
        self.take_on_show().is_some() && !self.needs_save_confirmation()
    }

    /// Whether a new take of `kind` asks first: a take of a watch, or a
    /// test set up, asks about Quick Listen's sound too, as picking a
    /// watch does, as it isn't that take's sound (#2328). Only listening
    /// again with no watch lets it go unasked.
    pub(super) fn new_take_asks(&self, kind: NewTake) -> bool {
        if self.open_watch().is_some() || kind != NewTake::Listen {
            self.line_pick_asks()
        } else {
            self.needs_save_confirmation()
        }
    }

    /// What a new take starts from: an empty session and the open watch's
    /// details. Opens no input, so tests can check it.
    pub(super) fn take_setup(&mut self) {
        if self.bench.recording.live.is_some() || self.bench.session.recorder.is_some() {
            self.new_session();
        }
        if let Some(w) = self.open_watch().map(|e| e.watch.clone()) {
            // The watch's details over what the microphone had before a
            // recording was opened.
            if let Some(s) = self.bench.take.mic_setup.take() {
                self.set_watch_setup(s);
            }
            self.bench.recording.quick_listen = false;
            self.apply_watch(&w);
        }
        self.bench.recording.input = Input::Microphone;
    }

    /// Save the unsaved Quick Listen take into the watch `id`, as a take of
    /// it: the watch is picked, and the take named after it.
    pub(super) fn keep_in_watch(&mut self, id: &str) {
        // A Quick Listen still heard goes on: it is the watch's take from
        // now, saved into it as it goes.
        let heard = self.running();
        if heard && !self.bench.recording.quick_listen {
            return;
        }
        // Its earlier hours gone with its take: nothing can be kept, so the
        // session isn't made the watch's either (Walter 7 on #2046).
        if self.refuse_hours_gone() {
            return;
        }
        let Some(name) = (match &self.library {
            Ok(Some(l)) => l.watches.iter().find(|e| e.watch.id == id),
            _ => None,
        })
        .map(|e| e.watch.name.clone()) else {
            return;
        };
        self.watches_view.watch_open = Some(id.to_string());
        self.watches_view.unsorted_open = false;
        self.bench.recording.quick_listen = false;
        self.bench.take.watch = name;
        if let Some(w) = self.open_watch().map(|e| e.watch.clone()) {
            self.take_watch_details(&w);
        }
        self.note_settings();
        // Kept in Unsorted Takes already: filed under the watch (#1217).
        self.file_kept_take();
        if !heard {
            self.save_again();
        }
    }

    /// File the take being heard or just heard, if it is kept in Unsorted
    /// Takes, under the watch picked, once any save into it is written; its
    /// next save goes into it there. Both are read when it runs, so a
    /// later pick, or a move already made, wins (#1229).
    fn file_kept_take(&mut self) {
        if self.behind_save(|a| a.file_kept_take()) {
            return;
        }
        let (Ok(Some(l)), Some(take), Some(id)) = (
            &mut self.library,
            self.bench.session.saved_to(),
            self.watches_view.watch_open.as_deref(),
        ) else {
            return;
        };
        if !l.is_unsorted(take) {
            return;
        }
        let take = take.to_path_buf();
        match l.move_take(&take, id) {
            Ok(to) => self.take_moved(&take, &to),
            Err(e) => self.error(format!("The take couldn't be filed under its watch: {e}")),
        }
    }

    /// A take kept in, or opened from, the watch `w` without a calibre of
    /// its own takes the watch's:
    /// - the calibre, and with it the calibre's lift angle and wheels;
    /// - the watch's own lift angle, where the calibre gives none;
    /// - the calibre's beat rate, else the watch's, unless the take was
    ///   heard at another.
    ///
    /// The readings on show are read again at the new lift, not cleared.
    pub(super) fn take_watch_details(&mut self, w: &library::Watch) {
        if let Some(c) = w.calibre.clone().filter(|c| !c.is_empty()) {
            self.set_calibre(c);
        }
        if let Some(l) = self.cal.lift(&self.bench.take.calibre).or(w.lift) {
            if l != self.bench.take.lift_deg {
                self.set_lift(l);
            }
            self.bench.take.lift_context = (l, true);
        }
        let bph = self.cal.bph(&self.bench.take.calibre).or(w.beat_rate());
        let heard = self.bench.recording.live.as_ref().and_then(|l| l.bph());
        if bph.is_some() && heard.is_none_or(|h| Some(h) == bph) {
            self.put_bph(bph);
        }
    }

    /// Whether the cards offer Beat Rate and Lift Angle: when the
    /// take's watch has no calibre the table knows, or no watch is picked.
    /// Whether the lift angle can be typed: not when a watch's calibre or
    /// a calibre picked in Quick Listen sets it.
    pub(super) fn lift_settable(&self) -> bool {
        self.take_shows_rate_and_lift() && self.cal.lift(&self.bench.take.calibre).is_none()
    }

    pub(super) fn take_shows_rate_and_lift(&self) -> bool {
        self.card_watch().is_none() || self.cal.find(&self.bench.take.calibre).is_none()
    }

    /// The lift angle field on the Calibre card, `w` wide, `tail` added to
    /// its hover: where it is saved, and what the row hides.
    fn lift_field(&mut self, ui: &mut egui::Ui, w: f32, tail: &str) {
        let mut lift = self.bench.take.lift_deg;
        let (resp, changed) = fields::combo(
            ui,
            "lift",
            &mut lift,
            timegrapher_core::input_domain::LIFT_RANGE_DEG,
            &DEGREES,
            &LIFTS,
            show_degrees,
            "Lift",
            w,
        );
        resp.on_hover_text(format!("{}{tail}", self.lift_hover()));
        if changed {
            self.set_lift(lift);
            self.save_card_to_watch();
        }
    }

    /// The Lift field's hover, before what it adds about saving: how to
    /// set a known lift, else why the lift on show is assumed (#2569).
    pub(super) fn lift_hover(&self) -> String {
        if self.lift_known() {
            "The lift angle: type it, or pick one with ⏷.".to_string()
        } else {
            lift_hint(&self.bench.take.calibre, self.bench.take.lift_deg)
        }
    }

    /// The calibre's escapement when Timegrapher doesn't measure it yet
    /// (#1872): the sentence, and with its source for the hover. None for
    /// a co-axial, read for in beta (#2313), whose lift angle is set as
    /// a lever's is.
    pub(super) fn escapement_unsupported(&self) -> Option<(String, String)> {
        self.escapement_said()
            .filter(|_| self.calibre_escapement_read_for().is_none())
    }

    /// What the calibre's escapement, when not a Swiss lever, says
    /// (core's `calibres::Escapement::sentence`): the sentence, and with
    /// its source for the hover.
    fn escapement_said(&self) -> Option<(String, String)> {
        let x = self.cal.find(&self.bench.take.calibre)?.escapement()?;
        let sentence = x.sentence();
        let why = format!("{sentence}\n\nSource: {}", x.source);
        Some((sentence, why))
    }

    /// The escapement the calibre's row says Timegrapher reads it for.
    fn calibre_escapement_read_for(&self) -> Option<timegrapher_core::escapement::Escapement> {
        self.cal
            .find(&self.bench.take.calibre)?
            .escapement()?
            .read_for()
    }

    /// One line for a watch's calibre and what it sets: the beat rate and
    /// the lift angle.
    fn calibre_line(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let (line, hover) = self.calibre_line_words();
        calibre_figure(ui, &line, pal.text).on_hover_text(hover);
    }

    /// [`Self::calibre_line`]'s line and hover.
    pub(super) fn calibre_line_words(&self) -> (String, String) {
        let calibre = &self.bench.take.calibre;
        // The beat rate and lift show on their own cards: the name is enough,
        // on one line cut short where the card is narrow, so the card keeps
        // its height. A calibre whose beat rate isn't the one the take is
        // read at says its own beside the name, as the chip decides, the
        // whole sentence in the hover.
        let other = self.calibre_rate_not_read_at();
        let line = match &other {
            Some((cb, _)) => format!("{calibre} is {cb} bph"),
            None => calibre.clone(),
        };
        let lift = fields::plain(self.bench.take.lift_deg);
        let mut hover = match (self.bench.take.bph, self.read_on_auto_words()) {
            (Some(b), _) => {
                let set = format!(
                    "{calibre}: {b} bph, lift {lift}°. The watch's calibre sets the beat rate \
                     and lift angle. Edit… on the watch changes them."
                );
                match other {
                    Some((cb, _)) => format!(
                        "The {calibre} beats at {cb} bph, but this watch beats at {b}.\n\n{set}"
                    ),
                    None => set,
                }
            }
            // On Auto the calibre sets the lift angle alone (Hugh 65 on
            // #2432).
            (None, auto) => format!(
                "{}\n\nThe watch's calibre sets the lift angle: {lift}°. Edit… on the watch \
                 changes it.",
                auto.unwrap_or_default()
            ),
        };
        if let Some((sentence, _)) = self.escapement_said() {
            hover = format!("{sentence}\n\n{hover}");
        }
        (line, hover)
    }

    /// The position picked: a new stretch, noted in the recording.
    pub(super) fn change_position(&mut self, pos: Position) {
        if self.refuse_faulted_recording() {
            return;
        }
        if self.reserve_running() && pos != self.bench.take.position {
            self.info_msg(
                "A Power Reserve Test runs in one position: stop the test to change it.".into(),
            );
            return;
        }
        self.set_position(pos);
        // A 45° stop turns the card to 10, so it has a button for it.
        self.bench.test.ten_positions |= pos.is_half_hour();
        if let Some(r) = self.bench.session.recorder.as_mut() {
            // moved_to keeps the change in memory before writing
            // session.json, so it is written next time even if this write
            // fails; the last good file stays as it was (#1639).
            let noted = r.moved_to(pos.code());
            self.bench.session.note_metadata_change();
            if let Err(e) = noted {
                self.session_write_failed(&e);
            }
        }
        self.note_settings();
    }

    /// Put the watch in a new position. Listening (or paused), the session
    /// carries on with a new stretch: the strip keeps its beats and marks
    /// the stretch, and the readings, the profile, the distributions and the
    /// steadiness tests take only the beats in the new position.
    pub(super) fn set_position(&mut self, pos: Position) {
        let old = self.bench.take.position;
        applog::info(&format!("position {} to {}", old.code(), pos.code()));
        self.bench.take.position = pos;
        let going = self.bench.session.allows(Action::Move);
        if let (Some(l), true) = (self.bench.recording.live.as_mut(), going) {
            l.new_stretch();
            let at = l.duration_s();
            let _ = self.bench.session.move_to(at, old, pos);
            self.bench.take.rev.breaks += 1;
        }
    }

    /// Seconds of settling still to come now: after a move, or in a
    /// guided test's opening settle, which no move starts. One answer for
    /// the readings, the cards, the signal and the strip (Trevor on
    /// #2036).
    pub(super) fn settling_left(&self) -> Option<f64> {
        self.settle_left_at(self.latest_s())
    }

    /// When stopped inside the settle after a move: when that move was,
    /// the end of the position before it.
    pub(super) fn stopped_in_settle(&self) -> Option<f64> {
        if self.running() {
            return None;
        }
        let t = self.latest_s();
        self.bench
            .session
            .settles()
            .into_iter()
            .find(|s| t >= s.0 && t < s.1)
            .map(|s| s.0)
    }

    /// The stretches in the position the watch is in now, which the
    /// profile, the distributions and the steadiness tests are made over.
    pub(super) fn current_spans(&self) -> Vec<(f64, f64)> {
        self.bench.session.current_spans(self.bench.take.position)
    }

    /// The seconds heard so far in position `p`, settled and not masked,
    /// in a live take or the take on show: what each position button's
    /// bar fills with.
    pub(super) fn recorded_in(&self, p: Position) -> f64 {
        if self.bench.recording.live.is_none() {
            return 0.0;
        }
        let end = self.latest_s();
        let masked = timegrapher_core::session::masked_spans(
            &self
                .bench
                .take
                .masked
                .iter()
                .map(|&(a, b)| [a, b])
                .collect::<Vec<_>>(),
        );
        self.bench
            .session
            .settled_spans(self.bench.take.position, p)
            .into_iter()
            .map(|(a, b)| (a.max(0.0), b.min(end)))
            .filter(|(a, b)| a < b)
            .map(|(a, b)| b - a - timegrapher_core::session::masked_within(&masked, a, b))
            .sum::<f64>()
            .max(0.0)
    }

    /// Whether a reading ending at `t` comes from the position the watch is
    /// in now. Many readings read [`Session::in_position_test`] once.
    #[cfg(test)]
    pub(super) fn in_position(&self, t: f64) -> bool {
        self.bench.session.in_position(t, self.bench.take.position)
    }

    /// The stretches to mark on the strip and the charts, once there is
    /// more than one or a Positions Test has begun: start, end and the
    /// position's name.
    pub(super) fn position_bands(&self) -> Vec<(f64, f64, &'static str)> {
        let n = self.position_names;
        let bands: Vec<_> = self
            .bench
            .session
            .position_bands(self.bench.take.position)
            .into_iter()
            .map(|(a, b, l)| (a, b, Position::relabel(l, n)))
            .collect();
        if bands.is_empty() && self.in_test() {
            return self
                .bench
                .session
                .position_spans(self.bench.take.position)
                .into_iter()
                .map(|(a, b, p)| (a.max(0.0), b, p.label_in(self.position_names)))
                .collect();
        }
        bands
    }

    /// Whether the strip and charts mark a Positions Test's phases: from
    /// its start until the next test or a new session.
    pub(super) fn in_test(&self) -> bool {
        !self.bench.test.guided_unused.is_empty() || !self.bench.test.guided_measured.is_empty()
    }

    /// Whether the app asks to keep the computer awake while listening:
    /// Keep Awake on, or a Power Reserve Test running with it off.
    pub(super) fn asks_awake(&self) -> bool {
        self.keep_awake || self.reserve_running()
    }

    /// What is wrong with keeping the computer awake or taking sound in
    /// the background, for Keep Awake's caption.
    /// One plain line for the caption, and what the system said, for the
    /// row's hover.
    pub(super) fn awake_words(&self) -> Option<(String, String)> {
        if let Some(e) = &self.pump_fault {
            return Some((
                "Not kept awake, and sound is taken only while the window shows.".into(),
                format!("The thread that does both didn't start: {e}"),
            ));
        }
        // Said whenever the app asks, a Power Reserve Test with the
        // switch off included.
        match (self.asks_awake(), &self.awake_fault) {
            (true, Some(e)) => Some((
                "Not being kept awake: the system didn't allow it.".into(),
                format!("What the system said: {e}"),
            )),
            _ => None,
        }
    }

    /// The train the Steadiness tests name cycles after, when a calibre is
    /// picked; `None` leaves them to the beat rate's usual wheels.
    pub(super) fn calibre_wheels(&self) -> Option<Vec<Wheel>> {
        self.cal.wheels(&self.bench.take.calibre)
    }

    /// The picked calibre's meshes, marked beside its wheels.
    pub(super) fn calibre_meshes(&self) -> Vec<timegrapher_core::train::MeshLine> {
        self.cal.meshes(&self.bench.take.calibre)
    }

    /// Pick a calibre: its lift angle, where the list or the user gives
    /// one, and its wheels for naming the cycles Steadiness finds.
    pub(super) fn set_calibre(&mut self, name: String) {
        // A take saved before the table renamed its calibre.
        let name = self.cal.current_name(&name);
        // Recent is what the app was last set to, even set again.
        self.cal.remember(&name);
        if name == self.bench.take.calibre {
            return;
        }
        self.put_calibre(name);
        if let Some(l) = self.cal.lift(&self.bench.take.calibre) {
            self.set_lift(l);
            self.bench.take.lift_context = (l, true);
        } else if self.bench.take.calibre.is_empty()
            || self.bench.take.lift_deg == self.bench.take.lift_context.0
        {
            // No calibre, or one with no lift of its own: not the last
            // calibre's lift, kept as if known (#1877). The open watch's
            // own lift, else the default lift angle, assumed, as Quick
            // Listen starts. A lift typed by hand differs from the one the
            // last calibre gave, and stays.
            let own = self.card_watch().and_then(|e| e.watch.lift);
            let l = own.unwrap_or(DEFAULT_LIFT_DEG);
            if self.bench.take.lift_deg != l {
                self.set_lift(l);
            }
            self.bench.take.lift_context = (l, own.is_some());
        }
        // In Quick Listen, the calibre's beat rate, else Auto again with
        // none picked; a watch's own beat rate stays the watch's.
        let bph = self.cal.bph(&self.bench.take.calibre);
        if self.card_watch().is_none()
            && (bph.is_some() || self.bench.take.calibre.is_empty())
            && bph != self.bench.take.bph
        {
            self.change_bph(bph);
        }
        // Into the take's session.json, for sound never saved (#2396).
        self.note_settings();
    }
}

/// The Beat Rate row heading the Calibre menu where the card is narrow:
/// the rate set, "Beat Rate: 18000 bph", or on Auto how it was come by
/// ([`AutoRate`]), "Beat Rate: Auto, 17571 heard" (Hugh 65 on #2432).
pub(super) fn rate_row_words(bph: Option<u32>, auto: Option<AutoRate>) -> String {
    match (bph, auto) {
        (Some(b), _) => format!("Beat Rate: {b} bph"),
        (None, Some(a)) => format!("Beat Rate: Auto, {} {}", a.figure(), a.word()),
        (None, None) => "Beat Rate: Auto".to_string(),
    }
}

/// The Lift card's hover while the lift `lift_deg` is assumed. The
/// default: with no calibre, or with one the table gives no lift for
/// (Hugh on #1913). Any other assumed lift, such as an opened take's
/// `lift = 36` with `lift_known = false`, in core's words for it (#2569).
pub(super) fn lift_hint(calibre: &str, lift_deg: f64) -> String {
    let d = DEFAULT_LIFT_DEG;
    if lift_deg != d {
        let assumed = Caveat::LiftUnknown.long(Some(lift_deg)).unwrap_or_default();
        let ask = if calibre.is_empty() {
            "Type the calibre's lift angle, pick one, or pick the calibre above it.".to_string()
        } else {
            format!("Type the {calibre}'s lift angle, or pick one.")
        };
        format!("{assumed} {ask}")
    } else if calibre.is_empty() {
        format!(
            "No calibre or lift angle is set, so every amplitude is worked out from the default \
             {d:.0}°. Type the calibre's lift angle, pick one, or pick the calibre above it."
        )
    } else {
        format!(
            "The table has no lift angle for {calibre}, so every amplitude is worked out from \
             the default {d:.0}°. Type its lift angle, or pick one."
        )
    }
}

/// The Current Position card's caption and its "?" in a title row.
/// The compact card's caption in `rect`, with its help at the right: no
/// 6 | 10 there, the pop-up offers what the full card's switch set.
fn compact_caption(ui: &mut egui::Ui, rect: egui::Rect, caption: &str) {
    caption_row(ui, rect, caption, |_| {});
}

/// The memory of how far the 10 card's title row, as drawn, runs past
/// its row, points.
const TITLE_PAST: &str = "position title past its row";
/// The id of how much taller the position buttons' rows made the card
/// than its own rows, points, as last drawn (Hugh 197 on #3254).
const ROWS_PAST: &str = "position rows past the card's";

/// The arrowless Wind box's hover, saying what a click does.
const WIND_CLICK: &str = "Click to set the wind.";

/// Average Over's label, in the Listen card's widest form.
const AVERAGE_LABEL: &str = "Average Over";

/// One form of the Listen card's foot row, widest first (Hugh on #1915).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FieldForm {
    /// "Average Over" and "Wind" as labels outside their boxes.
    pub labels: bool,
    /// Average Over's box says "Avg" itself.
    pub avg: bool,
    /// How much of the wind the Wind box says.
    pub wind: WindForm,
    /// The boxes draw their arrows: not in the compact card's last form.
    pub arrows: bool,
}

/// How much of the wind the Wind box says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum WindForm {
    /// Beside its label: "Full 2.0 h ago".
    Value,
    /// "Wind: full 2.0 h ago".
    Labelled,
    /// "Wind 2.0 h", "Wind —".
    Short,
    /// "Wind" alone, the hours in its hover.
    Name,
}

/// The foot row's forms, widest first: Hugh's three steps on #1915, then
/// "Wind" alone and the average without "Avg" for the narrowest cards,
/// where even the third doesn't fit, and last the same two boxes without
/// their arrows for the compact card.
pub(super) const FIELD_FORMS: [FieldForm; 6] = [
    FieldForm {
        labels: true,
        avg: false,
        wind: WindForm::Value,
        arrows: true,
    },
    FieldForm {
        labels: false,
        avg: true,
        wind: WindForm::Labelled,
        arrows: true,
    },
    FieldForm {
        labels: false,
        avg: true,
        wind: WindForm::Short,
        arrows: true,
    },
    FieldForm {
        labels: false,
        avg: true,
        wind: WindForm::Name,
        arrows: true,
    },
    FieldForm {
        labels: false,
        avg: false,
        wind: WindForm::Name,
        arrows: true,
    },
    FieldForm {
        labels: false,
        avg: false,
        wind: WindForm::Name,
        arrows: false,
    },
];

impl FieldForm {
    /// Average Over's box's words, for the average `now` ("10 s").
    pub(super) fn average(self, now: &str) -> String {
        if self.avg {
            format!("Avg {now}")
        } else {
            now.to_string()
        }
    }

    /// The Wind box's words.
    pub(super) fn wind(self, w: &timegrapher_core::reading_text::WindFieldWords) -> String {
        match self.wind {
            WindForm::Value => w.value.clone(),
            WindForm::Labelled => w.labelled.clone(),
            WindForm::Short => w.short.clone(),
            WindForm::Name => timegrapher_core::reading_text::WIND_FIELD.to_string(),
        }
    }
}

/// The widest of [`FIELD_FORMS`] whose row fits `room` whole, measured
/// in `ui`'s style; the narrowest where none does.
pub(super) fn fit_form(
    ui: &egui::Ui,
    avg_now: &str,
    wind: &timegrapher_core::reading_text::WindFieldWords,
    room: f32,
) -> FieldForm {
    let gap = ui.spacing().item_spacing.x;
    let label = |t: &str| text_w(ui, t, egui::FontId::proportional(FIELD_LABEL_PT)) + gap;
    let need = |f: FieldForm| {
        let labels = if f.labels {
            label(AVERAGE_LABEL) + label(timegrapher_core::reading_text::WIND_FIELD)
        } else {
            0.0
        };
        let arrow = if f.arrows {
            0.0
        } else {
            2.0 * (ui.spacing().icon_width + ui.spacing().icon_spacing)
        };
        labels + combo_w(ui, &f.average(avg_now)) + gap + combo_w(ui, &f.wind(wind)) - arrow
    };
    FIELD_FORMS
        .into_iter()
        .find(|f| need(*f) <= room)
        .unwrap_or(FIELD_FORMS[FIELD_FORMS.len() - 1])
}

/// The least padding either side of an arrowless box's words, points:
/// the narrowest Listen card's boxes keep this much at the least.
const ARROWLESS_PAD_MIN: f32 = 4.0;

/// The padding either side of the words in `form`'s two arrowless boxes
/// (`ui` set up without arrows) so the row fits `room` whole: `ui`'s own
/// where it fits, else what the room leaves, down to
/// [`ARROWLESS_PAD_MIN`] (#2565).
fn arrowless_pad(
    ui: &egui::Ui,
    form: &FieldForm,
    avg_now: &str,
    wind: &timegrapher_core::reading_text::WindFieldWords,
    room: f32,
) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let words =
        text_w(ui, &form.average(avg_now), font.clone()) + text_w(ui, &form.wind(wind), font);
    let spare = room - ui.spacing().item_spacing.x - words;
    (spare / 4.0).clamp(
        ARROWLESS_PAD_MIN,
        ui.spacing().button_padding.x.max(ARROWLESS_PAD_MIN),
    )
}

/// The width of a box saying `text` in `ui`'s style: its words in the
/// body font, its padding and its arrow.
fn combo_w(ui: &egui::Ui, text: &str) -> f32 {
    let s = ui.spacing();
    let words = text_w(ui, text, egui::TextStyle::Body.resolve(ui.style()));
    words + 2.0 * s.button_padding.x + s.icon_width + s.icon_spacing
}

/// `text`'s width in `font`.
fn text_w(ui: &egui::Ui, text: &str, font: egui::FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.into(), font, egui::Color32::WHITE)
        .size()
        .x
}

/// The Listen card's fields' labels, points.
const FIELD_LABEL_PT: f32 = 13.0;

/// A position card's caption in `rect`: its help at the right, then
/// `beside` (right to left), then the caption from the left. Gives what
/// it drew, which may run past `rect`.
fn caption_row(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    caption: &str,
    beside: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
    let pal = theme::pal(ui);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("position title")
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    theme::help(&mut child, caption, &help::POSITION);
    beside(&mut child);
    child.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(caption)
                    .font(theme::semibold(13.0))
                    .color(pal.text_secondary),
            )
            .truncate(),
        );
    });
    child.min_rect()
}

/// The Listen card's take length, live while listening, and its state,
/// after the buttons in `top`.
fn listen_length(ui_b: &mut egui::Ui, top: egui::Rect, length: &str, state: &str) {
    let pal = theme::pal(ui_b);
    // The take's length, live while listening, and its state.
    ui_b.add_space(4.0);
    let at = ui_b.cursor().min.x;
    let words = egui::Rect::from_min_max(egui::pos2(at, top.top()), top.max);
    let clip = ui_b.painter().with_clip_rect(words);
    clip.text(
        egui::pos2(at, top.center().y + 1.0),
        egui::Align2::LEFT_BOTTOM,
        length,
        egui::FontId::proportional(15.0),
        pal.text,
    );
    clip.text(
        egui::pos2(at, top.center().y + 2.0),
        egui::Align2::LEFT_TOP,
        state,
        egui::FontId::proportional(12.0),
        pal.text_secondary,
    );
    ui_b.interact(words, ui_b.id().with("take length"), egui::Sense::hover())
        .on_hover_text(
            "The take's length: the sound heard so far while listening, or the whole \
             take opened",
        );
}

/// The icons the Listen card holds after Listen or Stop
/// ([`TimegrapherApp::listen_icons`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ListenIcons {
    pub(super) save: bool,
    pub(super) headphones: bool,
}

impl ListenIcons {
    /// Three icons in all: the card is laid wider at its compact steps.
    pub(super) fn three(self) -> bool {
        self.save && self.headphones
    }
}

/// The headphones icon's hover (Hugh on #2236): off, what a click does
/// and the speakers' warning; on with a microphone listening (`now`,
/// [`TimegrapherApp::mic_heard_now`]), how to stop; on with none, when it
/// will be heard (Hugh 115 on #2863). `output` is what the Output menu
/// calls it ([`super::recording::hearing::Headphones::output_label`]).
pub(super) fn hearing_hint(on: bool, now: bool, output: &str, percent: u32) -> String {
    if on && now {
        format!("Hearing the microphone on {output}, at {percent}%. Click to stop.")
    } else if on {
        format!(
            "You'll hear the microphone on {output}, at {percent}%, when you listen. Click to \
             turn it off."
        )
    } else {
        format!(
            "Hear the microphone on {output}, at {percent}%. Speakers near the microphone are \
             heard too: use headphones."
        )
    }
}

/// The Save menu's "Saving to" line: one line, the menu as wide as it
/// needs, never wrapped and spread across the menu's width.
fn saving_to(ui: &mut egui::Ui, place: &str) {
    let pal = theme::pal(ui);
    ui.add(
        egui::Label::new(RichText::new(format!("Saving to {place}")).color(pal.text_secondary))
            .wrap_mode(egui::TextWrapMode::Extend),
    )
    .on_hover_text(RECORDING_IN_HINT);
}

/// The Save icon's hover: where a take recording into its folder is
/// saving, else what Save does.
fn save_icon_hover(button: egui::Response, recording_in: Option<&str>) -> egui::Response {
    match recording_in {
        Some(place) => button.on_hover_text(format!("Saving to {place}: {RECORDING_IN_HINT}")),
        None => button.on_hover_text(
            "Save: keep this in one of your watches, as a take of it, or as a take in a folder \
             you choose",
        ),
    }
}

/// The Save menu's Keep in a Watch: each of `watches`, then New Watch…,
/// greyed unless the take `keeps` (it has ended, or is a Quick Listen,
/// which goes on as the watch's take), and a line under them
/// when Save in a Folder… follows (`can`). `heard` is the watches' hover
/// while a Quick Listen still heard is kept in one. Sets `picked` or `new`.
fn save_menu_watches(
    ui: &mut egui::Ui,
    watches: &[(String, String)],
    keeps: bool,
    heard: Option<&str>,
    can: bool,
    picked: &mut Option<String>,
    new: &mut bool,
) {
    let pal = theme::pal(ui);
    ui.label(
        RichText::new("Keep in a Watch")
            .small()
            .color(pal.text_secondary),
    );
    // A recording played goes into a watch once it ends: greyed, saying
    // so, while it is heard.
    for (id, name) in watches {
        let b = ui.add_enabled(keeps, egui::Button::new(name));
        let b = match heard {
            Some(h) => b.on_hover_text(h),
            None => b,
        };
        if b.on_disabled_hover_text(KEEP_AFTER_STOP).clicked() {
            *picked = Some(id.clone());
        }
    }
    if ui
        .add_enabled(keeps, egui::Button::new("New Watch…"))
        .on_hover_text("Add a watch, and keep this in it when you add it")
        .on_disabled_hover_text(KEEP_AFTER_STOP)
        .clicked()
    {
        *new = true;
    }
    // Only above an item: the menu never ends on a line.
    if can {
        ui.separator();
    }
}

/// A fact in the Calibre card's controls row, `w` wide: its `label`
/// (none when empty) and `value`, both with `why` in their hover.
fn card_fact(ui: &mut egui::Ui, label: &str, value: String, why: &str, w: f32) {
    let pal = theme::pal(ui);
    ui.allocate_ui_with_layout(
        Vec2::new(w, theme::CONTROL_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.set_min_width(w);
            if !label.is_empty() {
                ui.label(RichText::new(label).size(13.0).color(pal.text_secondary))
                    .on_hover_text(why);
            }
            ui.add(egui::Label::new(RichText::new(value).size(13.0)).truncate())
                .on_hover_text(why);
        },
    );
}

/// The Current Position card's name at 6 for `here` in `names`, beside
/// the picture `pic`, and its `codes` under it, centred between the title
/// and the buttons: the card's, and each Position Names preview's in
/// Settings (#3240).
fn paint_position_lines(
    ui: &egui::Ui,
    rows: &CardRows,
    pic: egui::Rect,
    (here, names): (Position, super::position::Names),
    codes: &str,
) {
    let pal = theme::pal(ui);
    // Typed angles have no picture: their name takes its room too.
    let x = if here.is_typed() {
        pic.left()
    } else {
        pic.right() + theme::GAP
    };
    let fig = egui::Rect::from_x_y_ranges(
        x..=rows.inner.right(),
        rows.title.bottom()..=rows.controls.top(),
    );
    // Each folds onto another line where it is wider than the room,
    // never cut; typed angles' name at its own fixed size (Hugh 180).
    let pt = if here.is_typed() {
        TYPED_NAME_PT
    } else {
        POSITION_NAME_PT
    };
    let painter = ui.painter();
    let codes = painter.layout(
        codes.to_string(),
        egui::FontId::proportional(12.0),
        pal.text_secondary,
        fig.width(),
    );
    let name = painter.layout(
        here.name_in(names).to_string(),
        theme::semibold(pt),
        pal.text,
        fig.width(),
    );
    // No codes line where the name is all (Hour Down, #3137).
    let codes_h = if codes.is_empty() {
        0.0
    } else {
        codes.size().y
    };
    let high = name.size().y + codes_h;
    let top = egui::pos2(fig.left(), (fig.center().y - high / 2.0).max(fig.top()));
    let name_h = name.size().y;
    painter.galley(top, name, pal.text);
    painter.galley(top + Vec2::new(0.0, name_h), codes, pal.text_secondary);
}

/// The Current Position card at 6 in `card`, showing the watch crown up
/// in `names`, drawn as the card is ([`paint_position_lines`], the
/// watch's picture, the six buttons) but not to be pressed: Settings'
/// Position Names preview (Hugh 197 on #3240).
pub(super) fn position_preview(ui: &egui::Ui, card: egui::Rect, names: super::position::Names) {
    let pal = theme::pal(ui);
    let painter = ui.painter();
    painter.rect_filled(card, egui::CornerRadius::same(theme::CARD_RADIUS), pal.card);
    let mut rows = CardRows::of(card);
    let here = Position::CrownUp;
    // The six wrapped as the card wraps them (Hugh 197 on #3254).
    let n = position_rows(painter, rows.controls.width(), &Position::ALL, names);
    let tracks = position_tracks(rows.controls, n, POSITION_TEN_GAP);
    rows.controls = tracks[0].union(rows.controls);
    painter.text(
        rows.title.left_center(),
        egui::Align2::LEFT_CENTER,
        "Current Position",
        theme::semibold(13.0),
        pal.text_secondary,
    );
    let mid = (rows.title.bottom() + rows.controls.top()) / 2.0;
    let pic = egui::Rect::from_min_size(
        egui::pos2(rows.inner.left(), mid - POSITION_PIC / 2.0),
        Vec2::splat(POSITION_PIC),
    );
    if let Some(lying) = here.lying() {
        crate::icons::watch(painter, pic, lying, pal.positions, pal.text, pal.card);
    }
    paint_position_lines(ui, &rows, pic, (here, names), &position_codes(here, names));
    let radius = egui::CornerRadius::same(theme::CONTROL_RADIUS);
    for track in &tracks {
        painter.rect_filled(*track, radius, pal.control);
    }
    for (p, r) in position_button_rects(&tracks, &Position::ALL) {
        let (fill, ink) = match p == here {
            true => (pal.positions, theme::ON_TEAL),
            false => (Color32::TRANSPARENT, pal.text),
        };
        paint_position_face(
            painter,
            r,
            fill,
            (p.code_in(names), ink, r.center().y - 1.0),
        );
    }
}

/// Keeps how much taller the position buttons' rows make the card,
/// `past`, for [`TimegrapherApp::readings_card_h`], drawing again when it
/// changes.
fn note_rows_past(ui: &egui::Ui, past: f32) {
    let id = egui::Id::new(ROWS_PAST);
    if ui.data(|d| d.get_temp::<f32>(id)) != Some(past) {
        ui.data_mut(|d| d.insert_temp(id, past));
        ui.ctx().request_repaint();
    }
}

/// How much taller the six buttons' rows make a Current Position card
/// `card_w` wide in `names` than its own rows, points: none where they fit
/// one row (Hugh 197 on #3254).
pub(super) fn six_rows_past(
    painter: &egui::Painter,
    card_w: f32,
    names: super::position::Names,
) -> f32 {
    let width = card_w - 2.0 * f32::from(theme::CARD_PADDING);
    let n = position_rows(painter, width, &Position::ALL, names);
    (n - 1) as f32 * (theme::CONTROL_H + POSITION_TEN_GAP)
}

/// A position button's code size, points: never smaller (Hugh 197 on
/// #3254).
pub(super) const POSITION_CODE_PT: f32 = 12.0;
/// Room each side of a position button's code, points.
const POSITION_CODE_PAD: f32 = 6.0;

/// How many rows `ps`' buttons take on a track `width` wide in `names`:
/// one where every code fits its share at [`POSITION_CODE_PT`], as
/// before; else as few as let the widest code fit, never set smaller, as
/// Hour Down's "12 Down" needs (Hugh 197 on #3254).
fn position_rows(
    painter: &egui::Painter,
    width: f32,
    ps: &[Position],
    names: super::position::Names,
) -> usize {
    let font = egui::FontId::proportional(POSITION_CODE_PT);
    let widest = ps
        .iter()
        .map(|p| {
            let code = p.code_in(names).to_string();
            painter
                .layout_no_wrap(code, font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let fits = |per_row: usize| widest + 2.0 * POSITION_CODE_PAD <= (width - 4.0) / per_row as f32;
    (1..=ps.len())
        .find(|&rows| fits(ps.len().div_ceil(rows)))
        .unwrap_or(ps.len())
}

/// The tracks for `rows` rows of buttons, the last at `foot` and the
/// others above it `gap` apart, top first.
fn position_tracks(foot: egui::Rect, rows: usize, gap: f32) -> Vec<egui::Rect> {
    (0..rows)
        .rev()
        .map(|i| foot.translate(Vec2::new(0.0, -(i as f32) * (foot.height() + gap))))
        .collect()
}

/// Each of `ps`' buttons along `tracks` in turn, as many to a track as
/// share them evenly, each the same width: the card's and its preview's.
fn position_button_rects<'a>(
    tracks: &'a [egui::Rect],
    ps: &'a [Position],
) -> impl Iterator<Item = (Position, egui::Rect)> + 'a {
    let per_row = ps.len().div_ceil(tracks.len().max(1));
    ps.iter().enumerate().map(move |(n, &p)| {
        let track = tracks[n / per_row];
        let w = (track.width() - 4.0) / per_row as f32;
        let r = egui::Rect::from_min_size(
            egui::pos2(
                track.left() + 2.0 + w * (n % per_row) as f32,
                track.top() + 2.0,
            ),
            Vec2::new(w, track.height() - 4.0),
        )
        .shrink2(Vec2::new(1.0, 0.0));
        (p, r)
    })
}

/// A position button's face in `r`: its `fill`, and its `code` in `ink`
/// centred at `code_y`, at [`POSITION_CODE_PT`].
fn paint_position_face(
    painter: &egui::Painter,
    r: egui::Rect,
    fill: Color32,
    (code, ink, code_y): (&str, Color32, f32),
) {
    painter.rect_filled(r, egui::CornerRadius::same(theme::CONTROL_RADIUS - 1), fill);
    painter.text(
        egui::pos2(r.center().x, code_y),
        egui::Align2::CENTER_CENTER,
        code,
        egui::FontId::proportional(POSITION_CODE_PT),
        ink,
    );
}

/// The codes the card gives a position: in Crown, its code with
/// Witschi's beside it, "CL · 6H", or one, "1H30", where the common code
/// is Witschi's; another choice's alone, "3H" (#1994); none in Hour Down
/// upright, whose code is its name (#3137).
fn position_codes(p: Position, names: super::position::Names) -> String {
    // Typed angles' name is the line above: the angles alone (Hugh 180).
    if let Position::Typed(t) = p {
        t.angle_words()
    } else if names != super::position::Names::Crown {
        p.code_beside(names).unwrap_or_default().to_string()
    } else if p.code() == p.witschi() {
        p.code().to_string()
    } else {
        format!("{} · {}", p.code(), p.witschi())
    }
}

/// A hover's text with a position's other names after it, where it has
/// any (#1994).
fn with_also(text: String, also: &str) -> String {
    if also.is_empty() {
        text
    } else {
        format!("{text}. {also}")
    }
}

/// The Current Position card's Settle line, the length as the Settle
/// field writes it (core `figure_text::duration_text`, #2128).
pub(super) fn settle_hint(settle_s: f64) -> String {
    format!(
        "Each change of position settles for {} (Settle, on the Positions Test pane), \
         and those seconds are left out of the readings.",
        timegrapher_core::figure_text::duration_text(settle_s)
    )
}

/// The width of `words` in the Calibre card's controls font.
fn words_w(ui: &mut egui::Ui, words: &str) -> f32 {
    let color = theme::pal(ui).text;
    ui.fonts_mut(|f| {
        f.layout_no_wrap(words.to_string(), egui::FontId::proportional(13.0), color)
            .size()
            .x
    })
}
