//! Settings › Stations as cards (#3240, Hugh 197's spec S2, the owner's
//! pick A): one card per station, in a grid, each with its own
//! microphone, level, stand, Reduce USB Whine and kept clock, so a
//! station is set up from Settings whichever tab is on show. Then Add
//! Station, and the clocks kept for microphones no station has.
//!
//! A station's level is its own input's: the bench listening for it,
//! swapped in as every bench's work is ([`TimegrapherApp::with_bench`]);
//! with no bench, its microphone's level control read on its own
//! ([`TimegrapherApp::with_station_input`]).

use super::settings_pane::{WHINE_HINT, WHINE_WORDS};
use super::*;

/// A card's least width: as many columns as fit at this, at most
/// [`MOST_COLUMNS`].
pub(super) const CARD_W: f32 = 440.0;
const MOST_COLUMNS: usize = 3;
/// Between cards, across and down.
const CARD_GAP: f32 = 20.0;
/// A card's inner margin, across and down.
pub(super) const CARD_PAD: f32 = 16.0;
const HEAD_PAD_Y: f32 = 12.0;
/// The station's icon in its card's header.
const HEAD_ICON: f32 = 32.0;
/// A station's name in its card's header.
const NAME_PT: f32 = 19.0;
/// From this card width up the colour dots sit beside the name; below,
/// under it.
const DOTS_BESIDE_W: f32 = 540.0;
/// The level meter's height.
const METER_H: f32 = 16.0;
/// The Input Level slider and its value, in a card.
const LEVEL_W: f32 = 240.0;
/// The stand drawing's side; [`STAND_BIG`] in a card [`STAND_BIG_W`] or
/// wider.
const STAND_SIDE: f32 = 92.0;
const STAND_BIG: f32 = 150.0;
const STAND_BIG_W: f32 = 700.0;
/// The Add Station tile's least height.
const ADD_TILE_H: f32 = 240.0;
/// The scale's marks under the meter, dBFS.
const SCALE_DB: [f64; 4] = [-60.0, -40.0, -20.0, 0.0];

impl TimegrapherApp {
    /// Settings › Stations: a card per station in a grid, then the Add
    /// Station tile in the next free cell, then the clocks kept for other
    /// microphones. While Find listens, the cards stay as it found them
    /// (Walter 218).
    pub(super) fn stations_page(&mut self, ui: &mut egui::Ui) {
        self.poll_stands(ui.ctx());
        let finding = self.find_listens_why();
        let room = ui.available_width();
        let cols = card_columns(room);
        let w = (room - CARD_GAP * (cols - 1) as f32) / cols as f32;
        let n = self.stations.len();
        let mut remove = None;
        for first in (0..=n).step_by(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CARD_GAP;
                for c in first..(first + cols).min(n + 1) {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        if c == n {
                            self.add_station_tile(ui, w, finding.as_deref());
                            return;
                        }
                        let drawn =
                            ui.add_enabled_ui(finding.is_none(), |ui| self.station_card(ui, c, w));
                        if drawn.inner {
                            remove = Some(c);
                        }
                    });
                }
            });
            ui.add_space(CARD_GAP);
        }
        if let Some(i) = remove {
            self.remove_station_asked(i);
        }
        self.other_clocks(ui);
    }

    /// Station `i`'s card, `w` wide: its header, then its microphone,
    /// level, stand, Reduce USB Whine and clock. True when Remove Station
    /// is pressed.
    fn station_card(&mut self, ui: &mut egui::Ui, i: usize, w: f32) -> bool {
        let mut remove = false;
        let card = egui::Frame::new()
            .fill(theme::panel_fill(ui))
            .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
            .show(ui, |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 0.0;
                let ears = self.card_header(ui, i, w);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(CARD_PAD as i8, 4))
                    .show(ui, |ui| {
                        ui.set_width(w - 2.0 * CARD_PAD);
                        theme::rows(ui, |g| remove = self.card_rows(g, i, w));
                    });
                ears
            });
        let rect = card.response.rect;
        // A click anywhere on it, its controls too, selects it (#3258);
        // not one on a menu open over it, nor on its headphones button,
        // which acts on its own click as it was drawn when pressed.
        let pressed = ui.input(|p| {
            p.pointer
                .primary_pressed()
                .then(|| p.pointer.interact_pos())
        });
        if let Some(at) = pressed.flatten() {
            let mine = rect.contains(at) && !card.inner.contains(at);
            if mine && ui.ctx().layer_id_at(at) == Some(ui.layer_id()) {
                self.select_card(i);
            }
        }
        // Its microphone just tapped: a ring in its colour (#3247), inside
        // the card. The only outline a card has (#3341).
        if self.card_heard(i) {
            ui.painter().rect_stroke(
                rect,
                theme::CARD_RADIUS,
                egui::Stroke::new(HEARD_RING, self.station_colour(ui, i)),
                egui::StrokeKind::Inside,
            );
        }
        remove
    }

    /// Station `i`'s header, tinted in its colour: its icon, its name to
    /// edit with a pencil after it, and what it is doing, its headphones
    /// button, and its colour dots, beside the name on a wide card, under
    /// it on a narrow one. Where its headphones button is.
    fn card_header(&mut self, ui: &mut egui::Ui, i: usize, w: f32) -> egui::Rect {
        let c = self.station_colour(ui, i);
        let top = egui::CornerRadius {
            nw: theme::CARD_RADIUS,
            ne: theme::CARD_RADIUS,
            sw: 0,
            se: 0,
        };
        let beside = w >= DOTS_BESIDE_W;
        let heard = self.card_heard(i);
        let mut ears = egui::Rect::NOTHING;
        egui::Frame::new()
            .fill(stations::tab_tint(ui, c))
            .corner_radius(top)
            .inner_margin(egui::Margin::symmetric(CARD_PAD as i8, HEAD_PAD_Y as i8))
            .show(ui, |ui| {
                ui.set_width(w - 2.0 * CARD_PAD);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    // On its tinted header the icon is in the text colour,
                    // not the station's, which fades into the tint (Hugh 205).
                    self.kind_icon(ui, i, theme::pal(ui).text);
                    let dots_w = stations::swatches_w(ui);
                    let name_w = match beside {
                        true => ui.available_width() - dots_w - 12.0,
                        false => ui.available_width(),
                    };
                    ui.vertical(|ui| {
                        ui.set_width(name_w);
                        ui.horizontal(|ui| {
                            self.card_name(ui, i, name_w - HEARD_TAG_W - EARS_W);
                            if heard {
                                heard_tag(ui, c);
                            }
                            // At the right end of the name's row (#3341).
                            let size = Vec2::new(ui.available_width(), EARS_H);
                            let rtl = egui::Layout::right_to_left(egui::Align::Center);
                            ui.allocate_ui_with_layout(size, rtl, |ui| {
                                ears = self.card_headphones(ui, i);
                            });
                        });
                        self.card_state(ui, i);
                    });
                    if beside {
                        self.station_swatches(ui, i);
                    }
                });
                if !beside {
                    ui.horizontal(|ui| {
                        ui.add_space(HEAD_ICON + 12.0);
                        self.station_swatches(ui, i);
                    });
                }
            });
        ears
    }

    /// Station `i`'s name to edit in `w`, and a pencil 6 pt after its text
    /// as drawn (#3258): a click there selects the whole name to type
    /// over. While the name is edited the field takes all of `w` and the
    /// pencil hides.
    fn card_name(&mut self, ui: &mut egui::Ui, i: usize, w: f32) {
        let id = ui.make_persistent_id(("station name", i));
        let hint = Station::named(i + 1).name;
        let editing = ui.memory(|m| m.has_focus(id));
        // The pencil clicked last frame: the whole name selected now.
        let select = id.with("select all");
        if ui.data_mut(|d| d.remove_temp::<bool>(select)).is_some() {
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::default(),
                    egui::text::CCursor::new(self.stations[i].name.chars().count()),
                )));
            state.store(ui.ctx(), id);
        }
        let shown = match self.stations[i].name.is_empty() {
            true => hint.clone(),
            false => self.stations[i].name.clone(),
        };
        let text_w = ui.fonts_mut(|f| {
            f.layout_no_wrap(shown, theme::display(NAME_PT), Color32::WHITE)
                .size()
                .x
        });
        let field_w = match editing {
            true => w,
            false => text_w.min(w - PENCIL_GAP - PENCIL).max(0.0),
        };
        // The name as it was when its edit began, kept for
        // `end_name_edit` (#3269).
        let before = self.stations[i].name.clone();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let r = ui
                .add(
                    egui::TextEdit::singleline(&mut self.stations[i].name)
                        .id(id)
                        .font(theme::display(NAME_PT))
                        .hint_text(&hint)
                        .frame(false)
                        .margin(egui::Margin::ZERO)
                        .desired_width(field_w),
                )
                .on_hover_text(NAME_HINT);
            if r.has_focus() && self.name_edit.as_ref().map(|e| e.1) != Some(id) {
                self.end_name_edit(|_| false);
                self.name_edit = Some((i, id, before));
            }
            if editing {
                return;
            }
            ui.add_space(PENCIL_GAP);
            let (pencil, p) = ui.allocate_exact_size(Vec2::splat(PENCIL), egui::Sense::click());
            crate::icons::draw(
                ui.painter(),
                pencil,
                theme::Icon::Pencil,
                theme::pal(ui).text_tertiary,
            );
            if p.on_hover_text(NAME_HINT).clicked() {
                ui.memory_mut(|m| m.request_focus(id));
                ui.data_mut(|d| d.insert_temp(select, true));
            }
            ui.add_space((w - field_w - PENCIL_GAP - PENCIL).max(0.0));
        });
    }

    /// What station `i` is doing, under its name: its bench listening,
    /// listening for this page alone (#3247), or not, with why its
    /// microphone didn't open in the hover.
    fn card_state(&mut self, ui: &mut egui::Ui, i: usize) {
        let words = |ui: &mut egui::Ui, w: &str| {
            ui.label(
                RichText::new(w)
                    .size(theme::CAPTION_PT)
                    .color(theme::pal(ui).text_secondary),
            )
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let r = match (self.station_listening(i), self.scope_listening(i)) {
                (true, _) => words(ui, "Listening"),
                (false, true) => {
                    theme::dot(ui, theme::pal(ui).live);
                    words(ui, LISTENING_FOR_SETTINGS).on_hover_text(LISTENING_FOR_SETTINGS_HINT)
                }
                // Why its own listen failed, in one sentence (#3306).
                (false, false) => match self.scope_fault(i).and_then(capture::error_cause) {
                    Some(cause) => words(ui, &format!("{NOT_LISTENING}: {cause}")),
                    None => words(ui, NOT_LISTENING),
                },
            };
            if let Some(why) = self.scope_fault(i) {
                r.on_hover_text(capture::explain_error(why));
            }
        });
    }

    /// Station `i`'s headphones button (#3341): lit, the accent behind a
    /// white glyph, on the card you hear (selected, the headphones on),
    /// a click stopping them; dim on the rest, a click selecting the card
    /// and hearing it. Greyed on a station with no microphone. Where it is.
    fn card_headphones(&mut self, ui: &mut egui::Ui, i: usize) -> egui::Rect {
        let pal = theme::pal(ui);
        let mic = self.station_mic(i).is_some();
        let selected = self.selected_card() == Some(i);
        let (rect, r) = ui.allocate_exact_size(
            Vec2::new(EARS_W, EARS_H),
            match mic {
                true => egui::Sense::click(),
                false => egui::Sense::hover(),
            },
        );
        let lit = mic && selected && self.bench.recording.hearing.on;
        if lit {
            ui.painter()
                .rect_filled(rect, theme::CONTROL_RADIUS, pal.accent);
        }
        let ink = match lit {
            true => Color32::WHITE,
            false => pal.text_tertiary,
        };
        let glyph = egui::Rect::from_center_size(rect.center(), Vec2::splat(EARS_GLYPH));
        crate::icons::draw(ui.painter(), glyph, theme::Icon::Headphones, ink);
        let hint = match (mic, lit) {
            (false, _) => "Choose this station's microphone first",
            (true, true) => HEADPHONES_ON_HINT,
            (true, false) => HEADPHONES_OFF_HINT,
        };
        if r.on_hover_text(hint).clicked() {
            self.select_card(i);
            let ears = &mut self.bench.recording.hearing;
            if lit || !ears.on {
                ears.switch();
            }
        }
        // Greyed, it is the card's like any other part.
        match mic {
            true => rect,
            false => egui::Rect::NOTHING,
        }
    }

    /// Station `i`'s icon in colour `c`, picked by the app
    /// ([`Self::station_icon`]); not a button (#3258).
    fn kind_icon(&self, ui: &mut egui::Ui, i: usize, c: Color32) {
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(HEAD_ICON), egui::Sense::hover());
        crate::icons::draw(ui.painter(), rect, self.station_icon(i), c);
        r.on_hover_text(match self.stations[i].stand.is_some() {
            true => PAIRED_HINT,
            false => UNPAIRED_HINT,
        });
    }

    /// Station `i`'s rows in its card `w` wide. True when Remove Station
    /// is pressed.
    fn card_rows(&mut self, g: &mut theme::Group<'_>, i: usize, w: f32) -> bool {
        self.card_microphone(g, i);
        self.with_station_input(i, |a, listening| a.card_level(g, listening));
        // A station that may get a stand keeps the Stand menu, which Pick
        // by Hand points to (#3220).
        let paired = self.stations[i].stand.is_some();
        if paired || self.stands_shown() {
            self.card_stand(g, i, w);
        }
        let key = self.card_whine_key(i);
        g.row(
            "Reduce USB Whine",
            theme::Caption::Text(WHINE_WORDS),
            WHINE_HINT,
            |ui| self.whine_control(ui, key),
        );
        g.whole(|ui| self.beat_view(ui, i, ui.available_width()));
        self.card_clock(g, i);
        self.card_remove(g)
    }

    /// Station `i`'s Microphone: its menu across the card, under it why
    /// its input won't open, or that it is opening.
    fn card_microphone(&mut self, g: &mut theme::Group<'_>, i: usize) {
        let shown = Some(i) == self.shown_station();
        // A bench's failure is older news while the card listens on
        // that input, or while the card's header says its own cause
        // (#3306, Hugh 205 on #3313).
        let own_cause = self.scope_fault(i).and_then(capture::error_cause);
        let fault = (self.bench_of_station(i))
            .and_then(|b| b.recording.input_fault.clone())
            .filter(|_| !self.scope_listening(i) && own_cause.is_none());
        let opening = shown && self.opening_input();
        let face = fault.as_deref().map(fault_face).unwrap_or_default();
        // An earlier failure isn't this opening's (#2733).
        let caption = match &fault {
            _ if opening => theme::Caption::Text(recording::opening::OPENING_TEXT),
            Some(f) => theme::Caption::Short(theme::Alert::Warning, &face, f),
            None => theme::Caption::Text(MIC_CAPTION),
        };
        g.row_under("Microphone", caption, MIC_HINT, |ui| match shown {
            true => self.input_menu(ui, ui.available_width(), true),
            false => self.station_menu(ui, ui.available_width(), true, i),
        });
    }

    /// The input as the bench's ([`Self::with_station_input`]), `listening`
    /// or not: its meter with the latest peak, Input Level, and Automatic
    /// Gain where the input has it.
    fn card_level(&mut self, g: &mut theme::Group<'_>, listening: bool) {
        self.refresh_gain();
        let clipping = listening && self.clipping();
        let peak = self.peak_text(listening);
        g.whole(|ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Level")
                        .size(theme::ROW_NAME_PT)
                        .color(theme::pal(ui).text),
                )
                .on_hover_text(PEAK_HINT);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(peak)
                            .size(theme::CAPTION_PT)
                            .color(theme::pal(ui).text_secondary),
                    );
                });
            });
            let w = ui.available_width();
            self.level_meter(ui, w, METER_H, listening)
                .on_hover_text(PEAK_HINT);
            meter_scale(ui, w);
            match clipping {
                true => {
                    theme::alert_label(ui, theme::Alert::Warning, CLIPPING_WORDS, true);
                }
                false => {
                    ui.label(
                        RichText::new(BAND_WORDS)
                            .size(theme::CAPTION_PT)
                            .color(theme::pal(ui).text_secondary),
                    );
                }
            }
        });
        let gain_error = self.bench.recording.meter.gain_error.clone();
        g.row(
            "Input Level",
            match &gain_error {
                Some(e) => theme::Caption::Alert(theme::Alert::Bad, e),
                None => theme::Caption::None,
            },
            LEVEL_HINT,
            |ui| self.level_control(ui, LEVEL_W),
        );
        if self.bench.recording.meter.agc_read.is_some() {
            let agc = self.agc_message();
            g.row(
                "Automatic Gain",
                // One line on the card, the whole warning in its hover
                // (Walter 236 on #3246).
                match agc.as_deref() {
                    Some(m) => theme::Caption::Alert(theme::Alert::Warning, m),
                    None => theme::Caption::Short(theme::Alert::Warning, AGC_SHORT, AGC_WARNING),
                },
                AGC_HINT,
                |ui| {
                    self.agc_control(ui);
                },
            );
        }
    }

    /// Run `f` with station `i`'s input as the bench's, and whether it is
    /// listening: the bench listening for it swapped in, as every bench's
    /// work is ([`Self::with_bench`]); with no bench, or its card listening
    /// for Settings on its own, the bench on show
    /// lent the station's microphone and that microphone's own level
    /// reading, kept between frames in `idle_levels`, and put back after.
    /// `f` reads and sets only the input's level and automatic gain.
    pub(super) fn with_station_input<R>(
        &mut self,
        i: usize,
        f: impl FnOnce(&mut Self, bool) -> R,
    ) -> R {
        let mut f = Some(f);
        // A card listening on its own microphone, its bench idle, reads
        // what it hears (Vernon 341).
        let bench = (0..self.bench_count()).find(|&t| self.bench_at(t).listens_for(i));
        if let Some(t) = bench.filter(|_| !self.scope_listening(i)) {
            let out = self.with_bench(t, |a| {
                let on = a.running();
                (f.take().expect("run once"))(a, on)
            });
            if let Some(out) = out {
                return out;
            }
        }
        // Its microphone as its card names it: a bench's own, for its
        // station.
        let mic = self.station_mic(i).map(str::to_string);
        let mut meter = self.idle_levels.remove(&mic).unwrap_or_default();
        std::mem::swap(&mut self.bench.recording.meter, &mut meter);
        let device = std::mem::replace(&mut self.bench.recording.device, mic.clone());
        let on = self.scope_listening(i);
        let out = (f.take().expect("run once"))(self, on);
        self.bench.recording.device = device;
        std::mem::swap(&mut self.bench.recording.meter, &mut meter);
        self.idle_levels.insert(mic, meter);
        out
    }

    /// Station `i`'s Stand: its stand drawn at 6 down once one is paired,
    /// then the stand's menu and Set Up… (the pairing screen's Pick by
    /// Hand picks here).
    fn card_stand(&mut self, g: &mut theme::Group<'_>, i: usize, w: f32) {
        if self.stations[i].stand.is_none() {
            self.stand_row(g, i);
            return;
        }
        let side = match w >= STAND_BIG_W {
            true => STAND_BIG,
            false => STAND_SIDE,
        };
        let rest = timegrapher_core::stand::setup::rest_pose();
        let pose = super::stand_drawing::Pose {
            rotation_deg: rest.rotation_deg,
            tilt_deg: rest.tilt_deg,
        };
        // The drawing at the left of the Stand row (Hugh 197 on #3246).
        g.whole(|ui| {
            ui.horizontal_top(|ui| {
                let drawings = &mut self.stands.card_drawings;
                if drawings.len() <= i {
                    drawings.resize_with(i + 1, || None);
                }
                let d = drawings[i]
                    .get_or_insert_with(|| super::stand_drawing::StandDrawing::new(ui.ctx()));
                // Always 6 down, so framed on that pose alone (Hugh 209 on #3326).
                d.show_still(ui, pose, Vec2::splat(side))
                    .on_hover_text("This station's stand at 6 down. Drag to turn the view.");
                ui.vertical(|ui| theme::rows(ui, |g| self.stand_row(g, i)));
            });
        });
    }

    /// Station `i`'s Clock: its microphone's clock as it is timed while its
    /// own bench listens, with Keep when offered; the clock kept for it,
    /// with Forget; or that none is kept yet. A card listening for
    /// Settings on its own times no clock (#3276).
    fn card_clock(&mut self, g: &mut theme::Group<'_>, i: usize) {
        let timing = (self.bench_tab_of_station(i))
            .and_then(|b| self.with_bench(b, |a| a.clock_timing()))
            .flatten();
        if let Some(t) = &timing {
            if settings_window::timing_row(g, t) {
                if let Some(b) = self.bench_tab_of_station(i) {
                    self.with_bench(b, Self::keep_clock);
                }
                self.kept_clocks = clockstore::ClockStore::load();
            }
        }
        if self.station_input(i).is_none() {
            g.whole(|ui| clock_words(ui, NO_MIC_CLOCK));
            return;
        }
        match self.station_kept(i) {
            Ok(Some(c)) => {
                if settings_window::kept_row(g, &c, "Clock", false) {
                    self.forget_ask = Some(c);
                }
            }
            Ok(None) if timing.is_none() => g.whole(|ui| clock_words(ui, NO_CLOCK)),
            Ok(None) => {}
            Err(words) => g.whole(|ui| clock_words(ui, &words)),
        }
    }

    /// A station's Remove Station, at the bottom right, while there is
    /// another station: greyed while [`Self::remove_refused`] says why.
    /// True when pressed.
    fn card_remove(&mut self, g: &mut theme::Group<'_>) -> bool {
        if self.stations.len() < 2 {
            return false;
        }
        let refused = self.remove_refused();
        g.whole(|ui| {
            // One button high: a right-to-left layout would take the
            // column's whole height, stretching the card.
            let size = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
            let rtl = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(size, rtl, |ui| {
                ui.add_enabled(refused.is_none(), theme::secondary(ui, "Remove Station"))
                    .on_hover_text(REMOVE_HINT)
                    .on_disabled_hover_text(refused.as_deref().unwrap_or_default())
                    .clicked()
            })
            .inner
        })
    }

    /// The Add Station tile, `w` wide: Add Station and Find Stands, greyed
    /// while Find listens (`finding`, why).
    fn add_station_tile(&mut self, ui: &mut egui::Ui, w: f32, finding: Option<&str>) {
        let pal = theme::pal(ui);
        let top = ui.cursor().min;
        let r = ui
            .vertical_centered(|ui| {
                ui.set_width(w);
                ui.set_min_height(ADD_TILE_H);
                ui.add_space(30.0);
                ui.label(RichText::new("+").size(40.0).color(pal.accent));
                ui.add_space(8.0);
                let add = ui
                    .add_enabled(finding.is_none(), theme::secondary(ui, "Add Station"))
                    .on_hover_text(ADD_STATION_HINT)
                    .on_disabled_hover_text(finding.unwrap_or(ADD_STATION_HINT));
                ui.add_space(8.0);
                ui.label(
                    RichText::new(ADD_STATION_WORDS)
                        .size(theme::CAPTION_PT)
                        .color(pal.text_secondary),
                );
                ui.add_space(14.0);
                self.find_stands_button(ui);
                ui.add_space(30.0);
                add.clicked()
            })
            .inner;
        let rect = egui::Rect::from_min_max(top, egui::pos2(top.x + w, ui.min_rect().bottom()));
        dashed_outline(ui.painter(), rect, pal.text_tertiary);
        if r {
            self.add_station();
        }
    }

    /// Under the grid, where microphones no station has have clocks kept:
    /// "Kept clocks of n other microphones ›", which opens their rows,
    /// each with Forget.
    fn other_clocks(&mut self, ui: &mut egui::Ui) {
        // Every kept clock but those a card shows, by the card's own rule
        // (`station_kept`): a clock kept by a name two inputs share shows
        // on no card, so it is listed here with its Forget (Vernon 340).
        let on_cards: Vec<clockstore::InputId> = (0..self.stations.len())
            .filter_map(|i| self.station_kept(i).ok().flatten())
            .map(|c| c.input())
            .collect();
        let Ok(store) = &self.kept_clocks else {
            return;
        };
        let names = self.kept_row_names();
        let others: Vec<(clockstore::DeviceClock, String)> = (store.devices.iter())
            .enumerate()
            .filter(|(_, c)| !on_cards.contains(&c.input()))
            .map(|(k, c)| (c.clone(), names.get(k).cloned().unwrap_or_default()))
            .collect();
        if others.is_empty() {
            return;
        }
        let id = egui::Id::new(OTHER_CLOCKS_OPEN);
        let mut open = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let words = other_clocks_words(others.len(), open);
        if ui
            .add(egui::Button::new(words).frame(false))
            .on_hover_text(OTHER_CLOCKS_HINT)
            .clicked()
        {
            open = !open;
            ui.ctx().data_mut(|d| d.insert_temp(id, open));
        }
        if !open {
            return;
        }
        let mut forget = None;
        theme::group_panel(ui, |g| {
            for (c, name) in &others {
                if settings_window::kept_row(g, c, name, false) {
                    forget = Some(c.clone());
                }
            }
        });
        if forget.is_some() {
            self.forget_ask = forget;
        }
    }

    /// Station `i`'s microphone as its clock is kept: the input its bench
    /// last listened to, as it was timed (the system default's own
    /// endpoint, say); else its microphone by its id, and its name as the
    /// system lists it.
    pub(super) fn station_input(&self, i: usize) -> Option<clockstore::InputId> {
        let heard = self
            .bench_of_station(i)
            .and_then(|b| b.recording.clock_track.as_ref());
        if let Some(t) = heard {
            return Some(t.input());
        }
        let id = self.station_mic(i)?;
        let name = (self.bench.recording.devices.iter())
            .find(|d| d.id == id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| id.strip_prefix("alsa:").unwrap_or(id).to_string());
        Some(clockstore::InputId {
            id: Some(id.to_string()),
            name,
        })
    }

    /// The clock kept for station `i`'s microphone
    /// ([`clockstore::ClockStore::for_input`]); why none is used when one
    /// kept by a name more than one input has can't be told apart (#2406),
    /// or the store can't be read.
    pub(super) fn station_kept(&self, i: usize) -> Result<Option<clockstore::DeviceClock>, String> {
        let Some(input) = self.station_input(i) else {
            return Ok(None);
        };
        match &self.kept_clocks {
            Ok(s) => match s.for_input(&input, self.has_twin(&input)) {
                clockstore::Kept::One(c) => Ok(Some(c.clone())),
                clockstore::Kept::Ambiguous => Err(clockstore::ambiguous_text(&input)),
                clockstore::Kept::None => Ok(None),
            },
            Err(e) => Err(format!("The kept corrections can't be read: {e}")),
        }
    }

    /// Where the bench listening for station `i` sits in tab order.
    fn bench_tab_of_station(&self, i: usize) -> Option<usize> {
        (0..self.bench_count()).find(|&t| self.bench_at(t).listens_for(i))
    }
}

/// The "Heard" tag beside a station's name, white on its colour `c`.
fn heard_tag(ui: &mut egui::Ui, c: Color32) {
    let font = egui::FontId::proportional(theme::CAPTION_PT);
    let text = ui.fonts_mut(|f| f.layout_no_wrap(HEARD.into(), font, Color32::WHITE));
    let size = text.size() + Vec2::new(16.0, 4.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, size.y / 2.0, c);
    let at = rect.center() - text.size() / 2.0;
    ui.painter().galley(at, text, Color32::WHITE);
}

/// The Microphone row's face for a fault `f` (Hugh 197, Vernon 340 on
/// #3246): its cause, as core words it ([`capture::error_cause`]); for a
/// fault with none, the app's lead sentence, "Can't open the input." or
/// "Input stopped.". The whole of `f` is the hover.
pub(super) fn fault_face(f: &str) -> String {
    capture::error_cause(f).unwrap_or_else(|| match f.find(". ") {
        Some(dot) => f[..=dot].to_string(),
        None => f.to_string(),
    })
}

/// How many cards sit across `room`: as many as fit [`CARD_W`] wide, from
/// one to [`MOST_COLUMNS`].
pub(super) fn card_columns(room: f32) -> usize {
    let fit = ((room + CARD_GAP) / (CARD_W + CARD_GAP)).floor() as usize;
    fit.clamp(1, MOST_COLUMNS)
}

/// "Kept clocks of n other microphones ›", "‹" once open.
fn other_clocks_words(n: usize, open: bool) -> String {
    let what = match n {
        1 => "Kept clock of 1 other microphone".to_string(),
        n => format!("Kept clocks of {n} other microphones"),
    };
    match open {
        true => format!("{what} ⌄"),
        false => format!("{what} ›"),
    }
}

/// A line of the Clock part's words, secondary.
fn clock_words(ui: &mut egui::Ui, words: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(words)
                .size(theme::CAPTION_PT)
                .color(theme::pal(ui).text_secondary),
        )
        .wrap(),
    );
}

/// The scale under the meter, `w` wide: −60 to 0 dBFS.
fn meter_scale(ui: &mut egui::Ui, w: f32) {
    let pal = theme::pal(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 16.0), egui::Sense::hover());
    let font = egui::FontId::proportional(theme::CAPTION_PT);
    for db in SCALE_DB {
        let x = rect.left() + rect.width() * ((db + 60.0) / 60.0) as f32;
        let align = match db {
            d if d == SCALE_DB[0] => egui::Align2::LEFT_TOP,
            d if d == SCALE_DB[SCALE_DB.len() - 1] => egui::Align2::RIGHT_TOP,
            _ => egui::Align2::CENTER_TOP,
        };
        let words = timegrapher_core::figure_text::true_minus(&format!("{db:.0}"));
        ui.painter().text(
            egui::pos2(x, rect.top()),
            align,
            words,
            font.clone(),
            pal.text_tertiary,
        );
    }
}

/// A dashed outline round `rect`, in `c`.
pub(super) fn dashed_outline(p: &egui::Painter, rect: egui::Rect, c: Color32) {
    let r = rect.shrink(1.0);
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ];
    for (k, a) in corners.iter().enumerate() {
        let line = [*a, corners[(k + 1) % corners.len()]];
        p.extend(egui::Shape::dashed_line(
            &line,
            egui::Stroke::new(1.5_f32, c),
            6.0,
            4.0,
        ));
    }
}

impl TimegrapherApp {
    /// The latest peak, "−11 dBFS", or a dash while not `listening`.
    pub(super) fn peak_text(&self, listening: bool) -> String {
        if !listening {
            return "–".into();
        }
        let peak = self.bench.recording.meter.level.peak_dbfs.max(-99.0);
        timegrapher_core::figure_text::true_minus(&format!("{peak:.0} dBFS"))
    }
}

/// The ring round a card whose microphone was just tapped, pt.
const HEARD_RING: f32 = 3.0;
/// Room kept beside the name for the Heard tag.
const HEARD_TAG_W: f32 = 64.0;
pub(super) const HEARD: &str = "Heard";
pub(super) const LISTENING_FOR_SETTINGS: &str = "Listening for Settings";
const LISTENING_FOR_SETTINGS_HINT: &str = "Listening while Stations is open, to show its level \
                                           and beat. Nothing is recorded or kept.";
const NAME_HINT: &str = "What this station is called, and its colour on its tab. Empty, it is \
                         called by its number. A name another station has isn't kept.";
const PAIRED_HINT: &str = "A paired servo stand: this station's watch is on it.";
const UNPAIRED_HINT: &str =
    "This station's microphone. Once a servo stand is paired here, the icon shows it.";
/// The pencil after a station's name, and the room before it (#3258).
const PENCIL: f32 = 14.0;
const PENCIL_GAP: f32 = 6.0;
/// Each card's headphones button, across and down, and its glyph (#3341).
const EARS_W: f32 = 22.0;
const EARS_H: f32 = 20.0;
const EARS_GLYPH: f32 = 14.0;
pub(super) const HEADPHONES_ON_HINT: &str = "You hear this station's microphone. Click to stop.";
pub(super) const HEADPHONES_OFF_HINT: &str =
    "Click to hear this station's microphone in the headphones.";
/// A card neither its bench nor itself listens on.
pub(super) const NOT_LISTENING: &str = "Not listening";
/// Every station's Microphone caption: each station listens in its own
/// bench's tab (#1862), so none is only kept for later.
pub(super) const MIC_CAPTION: &str = "The input the watch sits on.";
const MIC_HINT: &str = "The microphone this station's watch sits on. A microphone another \
                        station has is greyed out. Show Every Input, in the menu, lists every \
                        device the system offers.";
const ADD_STATION_HINT: &str =
    "Add a station for another watch, on the first microphone no station has yet";
const ADD_STATION_WORDS: &str = "For another watch, on the first microphone no station has.";
const REMOVE_HINT: &str = "Forget this station and close its tab, asking first while it \
                                      listens or holds sound not saved. Nothing saved is touched.";
pub(super) const SHOW_EVERY_INPUT: &str = "Show Every Input";
pub(super) const SHOW_EVERY_HINT: &str =
    "List every device the system offers in the microphone menu, with its id";
pub(super) const RESCAN: &str = "Rescan";
pub(super) const NO_CLOCK: &str = "No clock kept yet. It is timed while this station listens.";
const NO_MIC_CLOCK: &str = "Choose this station's microphone: its clock is timed while it \
                            listens.";
/// Where the list of other microphones' clocks keeps whether it is open.
pub(super) const OTHER_CLOCKS_OPEN: &str = "other clocks open";
const OTHER_CLOCKS_HINT: &str = "Clocks kept for microphones no station has, each with Forget";

#[cfg(test)]
#[path = "station_card_tests.rs"]
mod tests;
