//! The Listen card: Listen and Stop, the Save menu, the watch and calibre lines, rate and lift, and getting a new take ready.

use super::*;
use timegrapher_core::set_rate::AutoRate;

/// Start Plan's hover (#3062, A4).
const START_PLAN_HINT: &str =
    "Start the plan: the watch counts as fully wound now, and each step runs in turn on the stand";
/// Stop Plan…'s hover.
const STOP_PLAN_HINT: &str = "End the plan now, keeping every step's take: asks first";

/// Added to Listen's hover over a recording opened (#2108).
pub(super) const CLOSES_OPENED_HINT: &str =
    " Over a recording opened, it asks first, since listening closes the recording.";
/// Stop's hover while the input opens (#2735).
pub(super) const OPENING_STOP_HINT: &str = "Stop opening the microphone. Nothing is listened to.";

/// The Position card's hover while a plan runs, a Cycle of its own too.
pub(super) const PLAN_SETS_POSITION: &str = "The test plan sets the position.";

/// Listen's one button, `draw`n in the same place under the same id
/// whatever it says, so the keyboard stays on it as Listen becomes Stop
/// (#4485).
fn go_button(
    ui: &mut egui::Ui,
    enabled: bool,
    draw: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    ui.add_enabled_ui(enabled, draw).inner
}

/// A [`go_button`] that is a word, as tall as its icons.
fn words(b: egui::Button<'_>) -> egui::Button<'_> {
    b.min_size(Vec2::new(0.0, LISTEN_BUTTON))
}

/// Whether a [`go_button`] was pressed: by a key held down only once, as
/// it would start and stop by turns.
fn pressed(go: &egui::Response) -> bool {
    let repeats = |e: &egui::Event| match e {
        egui::Event::Key { key, repeat, .. } => *repeat && theme::GO_KEYS.contains(key),
        _ => false,
    };
    go.clicked() && !go.ctx.input(|i| i.events.iter().any(repeats))
}

impl TimegrapherApp {
    /// The controls on the readings' cards, each in the rows its card
    /// left for it.
    pub(super) fn card_controls(&mut self, ui: &mut egui::Ui, out: &Readouts) {
        for &(slot, rect) in &out.slots {
            // A child of its own, not a scope: a scope would move the
            // row's cursor back up to the foot of what it drew, and the
            // panes below would be laid over the cards.
            let mut ui = ui.new_child(
                readouts::card_child(ui, ("card controls", slot))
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
        // A plan sets it from its start to its end, between its steps too
        // (#3486).
        // A test whose input still opens has it already (#3629).
        let testing = self.guided_running()
            || self.reserve_running()
            || self.plan_running()
            || self.bench.test.ready_while_opening.is_some()
            || self.move_through().is_some();
        !testing && !self.opened_position()
    }

    /// Whether the position on the card is an opened take's, its history:
    /// not the bench's own, which a stand may hold.
    pub(super) fn opened_position(&self) -> bool {
        !self.bench.session.mic() && self.bench.recording.live.is_some()
    }

    /// Whether the position on the card is a running plan's: never a
    /// recording's opened while the plan waits, which is its history.
    fn plan_holds_position(&self) -> bool {
        self.plan_running() && !self.opened_position()
    }

    /// Why the Position card's buttons can't be pressed now.
    pub(super) fn position_lock_words(&self) -> &'static str {
        if self.reserve_cycled() {
            self.reserve_cycle_lock_words()
        } else if self.reserve_running() {
            "A Power Reserve Test runs in this one position: Stop Test to change it."
        } else if self.guided_running()
            || self.bench.test.ready_while_opening.is_some()
            || self.move_through().is_some()
        {
            "The test sets the position."
        } else if self.plan_holds_position() {
            PLAN_SETS_POSITION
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
        let opening =
            self.bench.test.ready_while_opening.is_some() || self.move_through().is_some();
        if self.position_editable() || opening || self.running() || self.plan_holds_position() {
            return self.bench.take.position;
        }
        // An ended cycled run: where the stand left the watch.
        if let Some(p) = self.reserve_cycle_left() {
            return p;
        }
        if let Some(p) = self.opened_settling_in() {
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

    /// The take's length as the Listen card and the strip's Listen hover
    /// give it: its sound so far ([`timegrapher_core::take_length`], #2351),
    /// or, while a take opens, the whole length its file gives (#2129).
    pub(super) fn take_length_text(&self) -> String {
        let opening = self.bench.recording.batch.as_ref();
        let length = opening.and_then(|b| b.duration_s);
        timegrapher_core::take_length::length_text(length.unwrap_or_else(|| self.heard_s()))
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
        // The temperature's field only where the length and it both show
        // whole: else its choices are in the Wind menu (#739).
        let field_w = self.temperature_w(ui_b);
        let has_field = !compact && {
            let words = length_w(ui_b, &length, state);
            ui_b.cursor().min.x + words + LISTEN_GAP + field_w <= top.right()
        };
        if !compact {
            let mut words = top;
            if has_field {
                words.max.x -= field_w + LISTEN_GAP;
            }
            listen_length(ui_b, words, &length, state);
        }
        if has_field {
            self.temperature_field(ui, top);
        }
        self.listen_fields(ui, foot, !has_field);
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
        let quick = self.holds_quick_listen();
        let save = !testing
            && if mic {
                quick
            } else {
                !self.bench.session.mic() || quick
            };
        ListenIcons {
            save,
            words: testing || self.plan_running(),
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
        // Blue is for starting only: Stop is grey, as Stop Test… is.
        let icon = |icon, starts| {
            move |ui: &mut egui::Ui| {
                theme::icon_button(ui, icon, LISTEN_BUTTON, 8, pal.accent, starts, false)
            }
        };
        let was_listen = self.bench.recording.listen_tap.take();
        if self.opening_input() {
            // However long the sound system takes to open the input, Stop
            // lets the opening go (#2735).
            let mut hint = OPENING_STOP_HINT.to_string();
            if let Some(h) = length_hint {
                hint += h;
            }
            if pressed(&go_button(ui_b, true, icon(Icon::Stop, false)).on_hover_text(hint)) {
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
            let stop = go_button(ui_b, true, |ui| {
                ui.add(words(theme::secondary(ui, "Stop Test…")))
            });
            if pressed(&stop.on_hover_text(hint)) {
                self.bench.test.stop_test_ask = true;
            }
        } else if self.running() && self.bench.session.mic() {
            let mut hint = STOP_HINT.to_string();
            if let Some(h) = length_hint {
                hint += h;
            }
            if pressed(&go_button(ui_b, true, icon(Icon::Stop, false)).on_hover_text(hint)) {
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
            let press = ui_b.input(|i| {
                i.pointer.any_pressed() || theme::GO_KEYS.iter().any(|k| i.key_pressed(*k))
            });
            let tap = listen_tap(was_listen, ui_b.input(|i| i.time), press);
            self.bench.recording.listen_tap = Some(tap);
            if tap.0.is_infinite() {
                ui_b.ctx().request_repaint(); // so the count starts unprompted
            }
            let armed = tap.1;
            let refused = self.listen_refused();
            let can = !self.running() && self.bench.recording.batch.is_none() && refused.is_none();
            let listen = go_button(ui_b, can, icon(Icon::Record, true)).on_hover_text(hint);
            // A take's own tab, or a watch another station listens to,
            // says why it doesn't listen.
            let listen = match refused {
                Some(why) => listen.on_disabled_hover_text(why),
                None => listen,
            };
            if pressed(&listen) && armed {
                // So a log tells a press from a start by itself (#4788).
                applog::info("Listen pressed");
                if closes {
                    // Listen beside a recording opened can read as playing
                    // it: closing it is asked about first (#2108).
                    self.confirm = Some(Confirm::CloseToListen(watch.is_some()));
                } else if watch.is_some() {
                    self.new_take(NewTake::Listen, false);
                } else {
                    // Asks about what isn't Quick Listen's (changed masks on
                    // a recording opened, a watch's unsaved details), and
                    // about one longer than 5 min (#4788).
                    self.quick_listen(false);
                }
            }
        }
    }

    /// The Listen card's Start Plan, for a test plan set up (#3062):
    /// greyed, saying why, where it can't start ([`Self::start_plan_why_not`]).
    fn listen_start_plan(&mut self, ui_b: &mut egui::Ui) {
        let why = self.start_plan_why_not();
        let start = go_button(ui_b, why.is_none(), |ui| {
            ui.add(words(theme::primary(ui, "Start Plan")))
        })
        .on_hover_text(START_PLAN_HINT)
        .on_disabled_hover_text(why.unwrap_or_default());
        if pressed(&start) {
            self.start_plan();
        }
    }

    /// The Listen card's Stop Plan… while a plan runs: asks first.
    fn listen_stop_plan(&mut self, ui_b: &mut egui::Ui) {
        let stop = go_button(ui_b, true, |ui| {
            ui.add(words(theme::secondary(ui, "Stop Plan…")))
        });
        if pressed(&stop.on_hover_text(STOP_PLAN_HINT)) {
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
                (guided::Kind::Positions, _) if self.next_sphere().is_some() => {
                    match self.move_through() {
                        Some(_) => format!("Begin round 1 of the {name}"),
                        None => format!(
                            "The stand goes to every position once, without listening, before \
                             the {name}"
                        ),
                    }
                }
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
        let go = match self.move_through() {
            Some(_) => "Start Listening",
            None => "Start Test",
        };
        let start = go_button(ui_b, why.is_none(), |ui| {
            ui.add(words(theme::primary(ui, go)))
        })
        .on_hover_text(hint)
        .on_disabled_hover_text(why.unwrap_or_default());
        if pressed(&start) {
            self.start_ready_test();
        }
    }

    /// The Listen card's foot row: Average Over and Wind side by side
    /// (Hugh on #1915), in the widest of their forms that fits `foot`
    /// whole ([`field_forms`]): never cut, nor set smaller. Wind before a
    /// take is the watch's, set from its menu; from a take's start, and
    /// for a take opened, the take's own, in the same box, read-only.
    /// With `temperature`, the Wind menu ends with the temperature's choices.
    fn listen_fields(&mut self, ui: &mut egui::Ui, foot: egui::Rect, temperature: bool) {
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
        let also = if temperature {
            self.temperature_hover()
        } else {
            String::new()
        };
        let rows = temperature.then(|| self.temperature_first_row().is_some());
        let whole = row.ctx().content_rect().height();
        row.add_enabled_ui(field.settable || temperature, |ui| {
            // Open while its hours are typed: a pick closes it.
            // One for each set of rows, as egui keeps a menu's height.
            let menu = arrows(egui::ComboBox::from_id_salt(("card wind", rows)))
                .width(ui.available_width())
                .height(whole)
                .selected_text(RichText::new(form.wind(&field.words)).color(colour))
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| {
                    ui.add_enabled_ui(field.settable, |ui| picked = self.wind_menu(ui));
                    if temperature {
                        self.temperature_in_wind(ui);
                    }
                });
            if menu.inner.is_none() {
                self.bench.take.wind.ago = None;
                if temperature {
                    self.bench.take.temperature.edit = None;
                }
            }
            menu.response
        })
        .inner
        .on_hover_text(if form.arrows || field.says_click || !field.settable {
            format!("{}{also}", field.hover)
        } else {
            format!("{} {WIND_CLICK}{also}", field.hover)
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
        self.holds_quick_listen()
            && self.bench.session.saved_to().is_none()
            && self.watch_takes_dir().is_some()
    }

    /// Keep in a Watch's rows, the watch with the newest take first. A Quick
    /// Listen still heard can't go into a watch another station listens to.
    fn keep_rows(&self) -> Vec<KeepRow> {
        let heard = self.running() && self.bench.recording.quick_listen;
        match &self.library {
            Ok(Some(l)) if l.read_only.is_none() => self.recent_watches(),
            _ => Vec::new(),
        }
        .into_iter()
        .map(|(id, name)| KeepRow {
            taken: self.taken_why(&id).filter(|_| heard),
            id,
            name,
        })
        .collect()
    }

    /// Why what is on show can't go into any watch yet: it is being copied
    /// into one (#4829), or is a recording still played. A Quick Listen heard
    /// is kept in one and goes on.
    pub(super) fn keep_waits(&self) -> Option<String> {
        if self.addable_take().is_some() && self.bench.keeping.take_add.is_some() {
            return Some(self.adding_already());
        }
        (self.running() && !self.bench.recording.quick_listen).then(|| KEEP_AFTER_STOP.into())
    }

    pub(super) fn save_menu(&mut self, ui: &mut egui::Ui, size: f32) {
        let pal = theme::pal(ui);
        let can = self.bench.session.allows(Action::Save) && !self.saving_asked();
        // A take recording into its folder: the icon says where, and there
        // is no Save Again.
        let recording_in = self.streams().then(|| self.kept_place());
        let watches = self.keep_rows();
        let into_watch = self.addable_take().is_some() || self.holds_quick_listen();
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
                    theme::long_menu(ui, |ui| {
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
                            let waits = self.keep_waits();
                            let heard = (listening && self.bench.recording.quick_listen)
                                .then_some(KEEP_HEARD_HINT);
                            let (at, add) = (&mut picked, &mut new);
                            save_menu_watches(ui, &watches, waits.as_deref(), heard, can, at, add);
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
        // No Watch without its "(Quick Listen)"; so too in a test, which
        // is no Quick Listen (#2127).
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
            None if narrow || self.in_a_test() => NO_WATCH_SHORT,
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

    /// The beat rates that head the title's menu where the Beat Rate field
    /// is hidden for width.
    fn title_rates(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        if let Some(why) = self.rate_kept() {
            let shown = format!("Beat Rate: {}", self.bph_shown(self.auto_rate()));
            ui.label(RichText::new(shown).small().color(pal.text_tertiary))
                .on_hover_text(why);
            return;
        }
        ui.label(
            RichText::new("Beat Rate (hidden at this width)")
                .small()
                .color(pal.text_tertiary),
        )
        .on_hover_text(self.bph_menu_hint());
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
            self.pick_bph(bph);
        }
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
            self.title_rates(ui);
            ui.separator();
        }
        let plan = self.plan_running();
        let free = !self.running() && !plan;
        // A Quick Listen heard can still be given its watch.
        let keeps = free || !plan && self.bench.recording.quick_listen;
        if !free {
            // Said once, above what it dims, so no hint covers a row.
            ui.label(
                RichText::new(if keeps {
                    "Keep this take in a watch: listening goes on"
                } else if plan {
                    "Stop the test plan to pick another watch"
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
            // Another station listens to it: a take still heard can't be
            // kept in it. With none heard it can be picked, not listened to.
            let taken = self.taken_why(&id);
            let can = keeps && (free || taken.is_none());
            let hover = taken.as_deref().unwrap_or(if free {
                "Listen and the tests take this watch, saved into it"
            } else {
                KEEP_HEARD_HINT
            });
            let item = ui
                .add_enabled_ui(can, |ui| theme::menu_item(ui, on, &name))
                .inner
                .on_hover_text(hover);
            let item = match taken.as_deref().filter(|_| keeps) {
                Some(why) => item.on_disabled_hover_text(why),
                None => item,
            };
            if item.clicked() {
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
        // A plan's takes are its own watch's (#3642).
        if self.plan_running() {
            return;
        }
        let again = id.clone();
        if self.behind_save(move |a| a.line_pick(again, asked)) || self.saving_busy() {
            return;
        }
        // A recording opened from outside the Watches folder stays, as it
        // was measured, to be kept in the watch picked (#1966).
        let keeps = id.is_some() && self.shown_outside_watches();
        // One whose read failed is put away as a take on show is (#4061).
        let holds = self.bench.recording.live.is_some()
            || self.bench.session.recorder.is_some()
            || self.bench.take_not_read().is_some();
        if !keeps && holds {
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
    /// Closing a tab asks the same ([`Self::close_asks`]).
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
        let kept = self.rate_kept();
        let picked = if self.rate_words_here(ui).is_some() || self.bph_set_by_calibre() {
            self.cal.picker(ui, &current, rate)
        } else {
            // Too narrow for both under the picker: the lift keeps the
            // controls row, since Auto finds the beat rate and nothing
            // finds the lift, and the beat rates go in a submenu here.
            let mut first = |ui: &mut egui::Ui| {
                let found = rate_row_words(bph, auto);
                // One row under the search, its rates in a submenu, so the
                // field and the calibres keep the menu's room at 800 wide.
                ui.separator();
                ui.add_enabled_ui(kept.is_none(), |ui| {
                    ui.menu_button(found, |ui| {
                        // A beat rate picked closes the menu, as a calibre does.
                        let was = bph;
                        fields::bph_choices(ui, &mut bph, true);
                        if bph != was {
                            ui.close();
                        }
                    })
                    .response
                    .on_disabled_hover_text(kept.unwrap_or_default());
                });
            };
            self.cal
                .picker_with(ui, &current, rate, "Not Set", Some(&mut first))
        };
        if let Some(p) = picked {
            self.pick_calibre(p);
        } else if bph != self.bench.take.bph {
            self.pick_bph(bph);
        }
    }

    /// A calibre picked on the Calibre card. The one already named,
    /// picked again over a take read on Auto or at another rate, reads the
    /// take at its beat rate, as its chip says (Hugh 65 on #2432). A take
    /// opened from the Watches folder keeps it, with the lift angle and
    /// beat rate it brings (#4225).
    pub(super) fn pick_calibre(&mut self, name: String) {
        if self.pick_waits("calibre") {
            return;
        }
        // Its beat rate or escapement can need the sound read again.
        let opened = self.take_on_show().filter(|_| self.rate_kept().is_none());
        if opened.is_some_and(|t| self.sound_unread("calibre", &t)) {
            return;
        }
        let was = self.bench.take.bph;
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
        let calibre = self.bench.take.calibre.clone();
        let bph = self.bench.take.bph;
        let pick = library::TakePick {
            calibre: Some(&calibre),
            lift: Some((self.bench.take.lift_deg, self.lift_known())),
            bph: (bph.is_some() || was.is_some()).then_some(bph),
        };
        self.keep_pick_in_take("calibre", pick);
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
    /// heard off every standard rate. At the end of a take stopped or
    /// opened where no watch is heard, how its whole reading did (#2889),
    /// which has figures of its own beside the picker; none with no watch
    /// heard.
    pub(super) fn auto_rate(&self) -> Option<AutoRate> {
        let at_card = self
            .card_reading()
            .and_then(|r| AutoRate::of(&r.caveats, r.watch_heard, r.bph));
        if at_card.is_some() || self.bench.panes_view.strip_end.is_some() {
            return at_card;
        }
        let whole = self.whole_read()?.ok()??.m;
        let bph = self.engine_read().and_then(|l| l.bph());
        AutoRate::of(&whole.caveats, whole.heard_as_watch(), bph)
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

    /// What the beat rate's pop-up is, for its hover: what the rate is
    /// ([`Self::bph_facts`]), then how to set one.
    pub(super) fn bph_hint(&self) -> String {
        const SET_IT: &str = "Type a rate, or pick one with ⏷, to set it";
        let facts = self.bph_facts();
        match (self.bench.take.bph, self.auto_rate()) {
            (Some(_), _) => facts,
            (None, Some(AutoRate::Found(_))) => format!(
                "{facts} {SET_IT}, for a watch that beats at an unusual rate or runs far off."
            ),
            _ => format!("{facts} {SET_IT}."),
        }
    }

    /// The beat rate's hover where its box is hidden for width and the
    /// rates are in a menu (#2983).
    fn bph_menu_hint(&self) -> String {
        format!(
            "{} Pick a rate below, or widen the window to type one.",
            self.bph_facts()
        )
    }

    /// How the take came by its beat rate, set or on Auto. A rate heard on
    /// Auto off every standard rate is named as the take reads it
    /// ([`Self::read_on_auto_words`]), since the box may give it without
    /// "Auto" (Hugh 124 on #2952, Walter 169 on #2979).
    fn bph_facts(&self) -> String {
        match (self.bench.take.bph, self.auto_rate()) {
            (Some(_), _) => "Beats per hour, set here, so the readings use it rather than \
                                finding it from the beats. Auto finds it again."
                .to_string(),
            (None, Some(AutoRate::Heard(_))) => self.read_on_auto_words().unwrap_or_default(),
            (None, Some(AutoRate::Found(_))) => {
                "Beats per hour: Auto, found from the first seconds of beats \
                                   as the nearest standard rate."
                    .to_string()
            }
            (None, None) => {
                "Beats per hour: Auto finds it from the first few seconds of beats.".to_string()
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
        if let Some(why) = self.rate_kept() {
            card_fact(ui, "", shown, why, ui.available_width());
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
                self.pick_bph(bph);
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
    /// shows: the watch picked, unless the take opened isn't one of its
    /// takes. A recording from outside the Watches folder stays as it was
    /// measured until it is kept in the watch (#1966), so the card shows
    /// the take's own settings and saves nothing to the watch (#2122), and
    /// another watch's take never changes this one (#3662).
    pub(super) fn card_watch(&self) -> Option<&library::WatchEntry> {
        let picked = self.open_watch()?;
        let (Some(take), Ok(Some(l))) = (self.take_on_show(), &self.library) else {
            return Some(picked);
        };
        (l.owner_of(&take)?.watch.id == picked.watch.id).then_some(picked)
    }

    /// The beat rate picked on the Calibre card: the take's on show, and
    /// the watch's where the card sets it, its lift angle left as it is
    /// (#4200). A take opened from the Watches folder keeps it, unless it
    /// can't be read at it (#4225).
    pub(super) fn pick_bph(&mut self, bph: Option<u32>) {
        if self.pick_waits("beat rate") {
            return;
        }
        if !self.bph_changed(bph) {
            return;
        }
        self.save_to_watch(|w| w.bph = bph);
        if self.bench.take.bph == bph {
            let pick = library::TakePick {
                bph: Some(bph),
                ..Default::default()
            };
            self.keep_pick_in_take("beat rate", pick);
        }
    }

    /// What the card sets saved to the watch picked by `set`, when it is
    /// the watch's to keep (see [`Self::watch_sets_here`]).
    pub(super) fn save_to_watch(&mut self, set: impl FnOnce(&mut library::Watch)) {
        if !self.watch_sets_here() {
            return;
        }
        let Some(was) = self.open_watch().map(|e| e.watch.clone()) else {
            return;
        };
        let mut w = was.clone();
        set(&mut w);
        if (w.lift, w.bph) == (was.lift, was.bph) {
            return;
        }
        let saved = match &mut self.library {
            Ok(Some(lib)) => lib.update(&w),
            _ => Err("there is no Watches folder".into()),
        };
        match saved {
            Ok(()) => self.watch_changed(&w),
            Err(e) => self.error(format!("Couldn't save to {}: {e}", w.name)),
        }
    }

    /// A new take of the watch picked: a new session on the microphone,
    /// asking first when there is unsaved sound, then listening, or the
    /// Positions Test or the Power Reserve Test.
    pub(super) fn new_take(&mut self, kind: NewTake, asked: bool) {
        if self.refuse_mic()
            || self.behind_save(move |a| a.new_take(kind, asked))
            || self.saving_busy()
            || (kind == NewTake::Listen && self.running())
            || self.holds_the_bench()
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

    /// Whether the Bench listens to a take no test is set up over: a test
    /// goes over a Quick Listen alone, which stops once its sound is asked
    /// about.
    pub(super) fn holds_the_bench(&self) -> bool {
        self.running() && (self.test_listening() || !self.bench.recording.quick_listen)
    }

    /// Set a test up on the clear Bench: its pane shown, the Position
    /// card live, waiting for Start Test on the Listen card.
    fn get_ready(&mut self, kind: NewTake) {
        self.note_bench_before();
        self.bench.test.test_ready = Some(kind);
        self.message_past();
        self.watches_view.view = View::Bench;
        // Start Test is on the Listen card, in the readings: shown, so the
        // test set up can be started without the View menu (#2383).
        self.bench.panes_view.show_readings = true;
        // Where the test begins: the watch is put there by hand now. A
        // stand turns it there at Start Test, so until then the card and
        // the Stand pane say where it is (#3446).
        let by_hand = self.station().stand.is_none();
        if kind == NewTake::Positions {
            if by_hand {
                self.set_position(guided::ORDER[0]);
            }
            self.bench.test.guided_earlier_for = None;
            self.find_full_wind();
            self.reveal_pane(Pane::PositionsTest);
        } else if kind == NewTake::Poise {
            // The card shows the eight with its buttons for them (Hugh's
            // spec): at 10 from here on, until switched back.
            self.bench.test.ten_positions = true;
            if by_hand {
                self.set_position(guided::POISE_ORDER[0]);
            }
            self.reveal_pane(Pane::DynamicPoise);
        } else if kind == NewTake::Complication {
            // In the position the card shows: set it there first.
            self.reveal_pane(Pane::Complication);
        } else if kind == NewTake::TestPlan {
            // A plan set up anew: the run shown before is let go. Its
            // steps' timings were put back as each ended or it stopped.
            self.write_stop_again();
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
        // Set up only, never begun: the card goes back as it was. With a
        // stand it was never moved for the test, only picked since.
        if self.ready_test().is_some() {
            if self.station().stand.is_some() {
                // Its move-through left part way: where the stand last was.
                self.bench_before_at(self.card_has_watch_at());
            }
            if self.move_through().is_some() {
                self.card_turn_stops();
            }
            self.bench_back(false);
        }
        self.bench.test.test_ready = None;
        self.bench.test.move_through = None;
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
        // Held by the E-STOP: nothing is measured or turned before All
        // Clear, as for a position picked (#3458).
        let held = (self.shown_station()).is_some_and(|i| self.e_stop_holds(i));
        if held && self.ready_test().is_some() {
            return Some(stand_row::HELD_FIRST.into());
        }
        // A test in one position opens no stand: the card's turns the
        // watch there first, else the test would measure it part way
        // (#3629). The others stop it and turn the watch themselves.
        let stays = match self.ready_test() {
            Some(NewTake::Complication) => true,
            Some(NewTake::PowerReserve) => {
                self.bench.test.reserve_positions == RunDownPositions::Current
            }
            _ => false,
        };
        if stays && self.bench.test.card_turn.is_some() {
            return Some(self.wait_for_turn(self.bench.station));
        }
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
        if self.ready_test() == Some(NewTake::Positions) && self.next_has_typed() {
            return Some(positions_test::TYPED_GONE.into());
        }
        if self.ready_test() == Some(NewTake::Positions) {
            if self.moving_through() {
                return Some(move_through::STILL_MOVING.into());
            }
            if let Some(why) = self.sphere_out_of_reach() {
                return Some(why);
            }
        }
        if let Some(why) = self.not_known_start(self.ready_test()) {
            return Some(why);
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
        // A whole-sphere test's stand goes through its positions first.
        match (kind, self.next_sphere(), self.move_through()) {
            (NewTake::Positions, Some(size), None) => self.begin_move_through(size),
            (NewTake::Positions, _, Some(_)) => self.end_move_through(),
            _ => self.begin_ready_test(kind),
        }
    }

    /// The test set up of `kind` begins, listening.
    pub(super) fn begin_ready_test(&mut self, kind: NewTake) {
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
        let listed =
            |e: &guided::FullWind| (self.bench.test.guided_choices.iter()).any(|c| c.same_test(e));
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
        if heard && !self.bench.recording.quick_listen || self.plan_step_under_way().is_some() {
            return;
        }
        // One watch, one station listening (#3109, #3451).
        if let Some(why) = self.taken_why(id).filter(|_| heard) {
            return self.info_msg(why);
        }
        if self.says_taken() {
            self.message = None;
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
        self.pick_with_wind(id);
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
    /// Takes, under the watch picked, once any save into it is written and
    /// nothing reads it ([`Self::file_take`]); its next save goes into it
    /// there. Both are read when it runs, so a later pick, or a move
    /// already made, wins (#1229).
    fn file_kept_take(&mut self) {
        if self.behind_save(|a| a.file_kept_take()) {
            return;
        }
        let (Ok(Some(l)), Some(take), Some(id)) = (
            &self.library,
            self.bench.session.saved_to(),
            self.watches_view.watch_open.clone(),
        ) else {
            return;
        };
        if !l.is_unsorted(take) {
            return;
        }
        let take = take.to_path_buf();
        self.file_take(&take, &id);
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
            self.pick_lift(lift);
        }
    }

    /// The lift angle picked on the Calibre card: the take's on show, the
    /// watch's where the card sets it, its beat rate left as it is, and
    /// kept in the session file of a take opened from the Watches folder
    /// (#4190).
    pub(super) fn pick_lift(&mut self, lift: f64) {
        if self.pick_waits("lift angle") {
            return;
        }
        self.set_lift(lift);
        self.save_to_watch(|w| w.lift = Some(lift));
        let pick = library::TakePick {
            lift: Some((self.bench.take.lift_deg, self.lift_known())),
            ..Default::default()
        };
        self.keep_pick_in_take("lift angle", pick);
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
        if self.first_placed(pos) {
            return;
        }
        self.bench.take.position = pos;
        let late = self.late_by_hand_s();
        let going = self.bench.session.allows(Action::Move);
        if let (Some(l), true) = (self.bench.recording.live.as_mut(), going) {
            l.new_stretch();
            let at = l.duration_s();
            let _ = self.bench.session.move_to(at, old, pos);
            // Sound from before the move is still to come: none of it read.
            if late > 0.0 {
                self.bench.session.settle_after_turn(at, at + late);
                self.mask_turn(Some(at), Some(at + late));
            }
            self.settles_changed();
        }
    }

    /// Seconds of settling still to come now: after a move, or in a
    /// guided test's opening settle, which no move starts. One answer for
    /// the readings, the cards, the signal and the strip (Trevor on
    /// #2036). Over, with no beat heard past it, once the sound is
    /// [`timegrapher_core::clean::GAP_S`] past its end, longer than a
    /// watch's newest beat lags the sound (#4090).
    pub(super) fn settling_left(&self) -> Option<f64> {
        let at = self.settle_asked_s();
        let left = self.settle_left_at(at)?;
        let silent = self.running()
            && self.heard_s() >= at + left + timegrapher_core::clean::GAP_S
            && self.settle_left_at(self.heard_s()).is_none();
        (!silent).then_some(left)
    }

    /// The second the settle now is asked at: the newest beat, or, while
    /// listening, the start of a settle begun since it (#3816, #4090).
    pub(super) fn settle_asked_s(&self) -> f64 {
        let latest = self.latest_s();
        if !self.running() {
            return latest;
        }
        let move_s = self.bench.session.settles().last().map(|s| s.0);
        let turn_s = self.cycle_settles(self.heard_s()).last().map(|s| s.0);
        [move_s, turn_s]
            .into_iter()
            .flatten()
            .fold(latest, f64::max)
    }

    /// When stopped inside the settle after a move: when that move was,
    /// the end of the position before it. On a cycled run, the turn from
    /// the last position read (#3681).
    pub(super) fn stopped_in_settle(&self) -> Option<f64> {
        if self.running() {
            return None;
        }
        let t = self.latest_s();
        if let Some(visits) = self.reserve_visits() {
            // In a turn, or the Settle after one that failed (#3484).
            let lost = self.cycle_lost().filter(|s| t >= s.0 && t < s.1);
            return lost
                .map(|s| s.0)
                .or_else(|| timegrapher_core::power_reserve::cycle::read_before_settle(visits, t));
        }
        // A test's by its marks, so its take opened says so too (#4406).
        self.settles_apart()
            .into_iter()
            .find(|s| t >= s.0 && t < s.1)
            .map(|s| s.0)
    }

    /// The stretches in the position the watch is in now, which the
    /// profile, the distributions and the steadiness tests are made over.
    pub(super) fn current_spans(&self) -> Vec<(f64, f64)> {
        // A cycled run is one stretch, named where it began, wherever the
        // stand left the watch (#3872).
        let first = self.bench.session.stretches().first().map(|s| s.1);
        let first = first.filter(|_| self.reserve_visits().is_some());
        let at = first.unwrap_or(self.bench.take.position);
        self.bench.session.current_spans(at)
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
                format!("The thread that does both {e}"),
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
pub(super) fn combo_w(ui: &egui::Ui, text: &str) -> f32 {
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

/// The take's length on the Listen card, points.
const LENGTH_PT: f32 = 15.0;
/// Its state under it.
const STATE_PT: f32 = 12.0;
/// The gap before both.
const LENGTH_GAP: f32 = 4.0;

/// The room [`listen_length`] needs for `length` and `state` whole: at
/// least that of a take under 100 h, not started, so it is the same from a
/// take's start to its end.
fn length_w(ui: &egui::Ui, length: &str, state: &str) -> f32 {
    let w = |t: &str, pt| text_w(ui, t, egui::FontId::proportional(pt));
    [
        (length, LENGTH_PT),
        ("00:00:00", LENGTH_PT),
        (state, STATE_PT),
        ("Not Started", STATE_PT),
    ]
    .map(|(t, pt)| w(t, pt))
    .into_iter()
    .fold(0.0, f32::max)
        + LENGTH_GAP
}

/// The Listen card's take length, live while listening, and its state,
/// after the buttons in `top`.
fn listen_length(ui_b: &mut egui::Ui, top: egui::Rect, length: &str, state: &str) {
    let pal = theme::pal(ui_b);
    // The take's length, live while listening, and its state.
    ui_b.add_space(LENGTH_GAP);
    let at = ui_b.cursor().min.x;
    let words = egui::Rect::from_min_max(egui::pos2(at, top.top()), top.max);
    let clip = ui_b.painter().with_clip_rect(words);
    clip.text(
        egui::pos2(at, top.center().y + 1.0),
        egui::Align2::LEFT_BOTTOM,
        length,
        egui::FontId::proportional(LENGTH_PT),
        pal.text,
    );
    clip.text(
        egui::pos2(at, top.center().y + 2.0),
        egui::Align2::LEFT_TOP,
        state,
        egui::FontId::proportional(STATE_PT),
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
    /// Listen or Stop is a button in words, a test's or a plan's ("Start
    /// Test", "Stop Plan…"), about two icons wide.
    pub(super) words: bool,
    pub(super) headphones: bool,
}

impl ListenIcons {
    /// Three icons in all, or as much with a button in words (#3488): the
    /// card is laid wider at its compact steps.
    pub(super) fn three(self) -> bool {
        (self.save || self.words) && self.headphones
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

/// A watch in the Save menu's Keep in a Watch.
struct KeepRow {
    id: String,
    name: String,
    /// Why the take can't be kept in it now, if it can't: greyed.
    taken: Option<String>,
}

/// The Save menu's Keep in a Watch: each of `watches`, then New Watch…,
/// greyed where the take `waits`, saying why (a recording still played, or a
/// take being copied into a watch), and a line under them
/// when Save in a Folder… follows (`can`). `heard` is the watches' hover
/// while a Quick Listen still heard is kept in one. Sets `picked` or `new`.
fn save_menu_watches(
    ui: &mut egui::Ui,
    watches: &[KeepRow],
    waits: Option<&str>,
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
    for KeepRow { id, name, taken } in watches {
        let b = theme::menu_name(ui, name, |ui, n| {
            ui.add_enabled(waits.is_none() && taken.is_none(), egui::Button::new(n))
        });
        let b = match heard {
            Some(h) => b.on_hover_text(h),
            None => b,
        };
        let why = waits.or(taken.as_deref()).unwrap_or_default();
        if b.on_disabled_hover_text(why).clicked() {
            *picked = Some(id.clone());
        }
    }
    if ui
        .add_enabled(waits.is_none(), egui::Button::new("New Watch…"))
        .on_hover_text("Add a watch, and keep this in it when you add it")
        .on_disabled_hover_text(waits.unwrap_or_default())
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

/// The width of `words` in the Calibre card's controls font.
fn words_w(ui: &mut egui::Ui, words: &str) -> f32 {
    let color = theme::pal(ui).text;
    ui.fonts_mut(|f| {
        f.layout_no_wrap(words.to_string(), egui::FontId::proportional(13.0), color)
            .size()
            .x
    })
}
