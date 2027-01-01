//! The Settings window and the input level controls: the gear, the level meter and gain, the microphone, general and calibre pages, and the take settings they write.

use super::*;

impl TimegrapherApp {
    /// Open the Settings window at `tab`, reading the kept clocks afresh.
    pub(super) fn open_settings(&mut self, tab: Tab) {
        self.cal.drop_rate_preset();
        self.kept_clocks = clockstore::ClockStore::load();
        self.read_library();
        self.library_move_failed = None;
        self.watches_view.fields_refused = None;
        self.settings_tab = Some(tab);
    }

    /// Save the settings now where the Watches folder or the stations
    /// changed, or Settings closed, since the last frame. eframe's own
    /// save comes only with a frame drawn 30 s after its last one: an app
    /// left alone after Move Watches and then ended lost where they are
    /// (#4036).
    pub(super) fn save_settings_that_cannot_wait(
        &mut self,
        storage: Option<&mut (dyn eframe::Storage + 'static)>,
    ) {
        let now = (
            self.library_dir.clone(),
            self.stations.len(),
            self.settings_tab.is_some(),
        );
        let save = self.settings_were.as_ref().is_some_and(|were| {
            let closed = were.2 && !now.2;
            closed || (&were.0, were.1) != (&now.0, now.1)
        });
        self.settings_were = Some(now);
        if let Some(storage) = storage.filter(|_| save) {
            eframe::App::save(self, storage);
            storage.flush();
        }
    }

    /// The gear at the end of the icon bar, in both views: Settings.
    pub(super) fn settings_gear(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        if theme::icon_toggle(
            ui,
            theme::Icon::Settings,
            self.settings_tab.is_some(),
            pal.accent,
        )
        .on_hover_text("Settings: how the app looks, the calibres and each input's kept clock")
        .clicked()
        {
            self.open_settings(self.settings_last);
        }
    }

    pub(super) fn clipping(&self) -> bool {
        self.bench
            .recording
            .meter
            .clipped_at
            .is_some_and(|t| t.elapsed().as_secs_f64() < 3.0)
    }

    /// The level meter: a grey bar to the latest peak, while `listening`.
    pub(super) fn level_meter(
        &self,
        ui: &mut egui::Ui,
        width: f32,
        height: f32,
        listening: bool,
    ) -> egui::Response {
        let peak = listening.then_some(self.bench.recording.meter.level.peak_dbfs);
        level_bar(ui, width, height, peak)
    }

    /// Find the selected input's level control, and read its level off
    /// the frame (#2736). The automatic gain switch is read from the
    /// card's own mixer, which answers while a sound server is stuck.
    fn read_gain(&mut self) {
        self.bench.recording.meter.gain_device = self.bench.recording.device.clone();
        // Before the inputs are listed, the system default's level control:
        // reading a mixer does not open the input.
        let id = match (
            &self.bench.recording.device,
            self.bench.recording.devices_listed,
        ) {
            (Some(d), _) => Some(d.as_str()),
            (None, false) => Some("default"),
            (None, true) => None,
        };
        let gain = id.and_then(InputGain::for_device);
        let meter = &mut self.bench.recording.meter;
        if meter.gain != gain {
            // Another control: the last one's level isn't this one's.
            meter.gain_state = None;
        }
        meter.gain = gain;
        self.read_level(None);
        self.bench.recording.meter.agc_read = self.input_agc(None).and_then(Result::ok);
    }

    /// Read the level of the input's level control off the frame, setting
    /// it to `set` (from 0 to 1) first when asked; a read still under way
    /// is let go. With no level control, there is no level.
    pub(super) fn read_level(&mut self, set: Option<f64>) {
        let meter = &mut self.bench.recording.meter;
        if set.is_some() && meter.gain_reading.is_some() {
            // One set at a time: this one goes once the one under way
            // answers.
            meter.gain_set_next = set;
            return;
        }
        meter.gain_set_next = None;
        meter.gain_read_at = Instant::now();
        meter.gain_reading = meter.gain.clone().map(|g| input_meter::gain_away(g, set));
        if meter.gain_reading.is_none() {
            meter.gain_state = None;
        }
        self.take_level();
    }

    /// The level read off the frame, once it has answered.
    pub(super) fn take_level(&mut self) {
        let meter = &mut self.bench.recording.meter;
        let Some(answer) = meter.gain_reading.as_ref().and_then(|a| a.answer()) else {
            return;
        };
        meter.gain_reading = None;
        meter.gain_read_at = Instant::now();
        match answer {
            Ok(done) => {
                if let Some(set) = done.set {
                    meter.gain_error = set.err();
                }
                // With a set waiting, this answer is older than the level
                // asked for: the slider keeps that (Trevor 187).
                if meter.gain_set_next.is_none() {
                    meter.gain_state = done.state;
                }
            }
            Err(e) => {
                applog::error(&format!("the input level wasn't read: {e}"));
                meter.gain_state = None;
            }
        }
        if let Some(level) = meter.gain_set_next.take() {
            self.read_level(Some(level));
        }
    }

    /// The key Settings keeps the selected input's automatic gain under.
    fn agc_key(&self) -> String {
        let device = self.bench.recording.device.as_deref();
        self.switch_key(device.unwrap_or("default"))
    }

    /// What the input `id`'s switches (Automatic Gain, Reduce USB Whine)
    /// are kept under: its USB port where it has one, as its station's
    /// microphone is, so they stay with it whatever its card is called
    /// (#4144).
    pub(super) fn switch_key(&self, id: &str) -> String {
        self.stands.pairing.mic_kept(id, true)
    }

    /// Whether `on` has the input `key` ([`Self::switch_key`]), kept by
    /// its port or, in older settings, by its card's name.
    fn has_key(&self, on: &[String], key: &str) -> bool {
        on.iter().any(|k| self.switch_key(k) == key)
    }

    /// Put the input `key` in `on`, or take it out.
    fn put_key(&self, on: &mut Vec<String>, key: String, put: bool) {
        on.retain(|k| self.switch_key(k) != key);
        on.extend(put.then_some(key));
    }

    /// Whether the input `key` is set to Reduce USB Whine.
    pub(super) fn whine_on(&self, key: &str) -> bool {
        self.has_key(&self.usb_whine_on, key)
    }

    /// Whether the selected input's Automatic Gain is left on.
    pub(super) fn agc_wanted(&self) -> bool {
        self.has_key(&self.agc_on, &self.agc_key())
    }

    /// The selected input's automatic gain switch, read back, after
    /// turning it on or off first with `set`. `None` when the input has no
    /// switch the app can reach: the sound card's mixer on Linux, the USB
    /// microphone itself on macOS.
    fn input_agc(&self, set: Option<bool>) -> Option<Result<bool, String>> {
        if cfg!(windows) {
            // The input by its id, the system default's when none is picked:
            // another's name can hold this one's (#4169).
            let id = self
                .devices
                .iter()
                .find(|d| match &self.bench.recording.device {
                    Some(id) => &d.id == id,
                    None => d.is_default,
                })
                .map(|d| d.id.clone())?;
            let first =
                |r: Result<Vec<mixer::EndpointAgc>, String>| r.map(|v| v.into_iter().next());
            let found = match first(mixer::endpoint_agc(Some(&id), None)) {
                Ok(Some(f)) => f,
                Ok(None) => return None,
                Err(e) => return Some(Err(e)),
            };
            return Some(match set {
                Some(want) if found.before != Some(want) => {
                    match first(mixer::endpoint_agc(Some(&id), Some(want))) {
                        Ok(Some(mixer::EndpointAgc { error: Some(e), .. })) | Err(e) => Err(e),
                        Ok(Some(mixer::EndpointAgc { after: Some(v), .. })) => Ok(v),
                        _ => Err("the input didn't say whether it changed".into()),
                    }
                }
                _ => found.before.ok_or_else(|| {
                    found
                        .error
                        .unwrap_or_else(|| "the input didn't answer".into())
                }),
            });
        }
        if cfg!(target_os = "macos") {
            let rec = &self.bench.recording;
            let found = usb_agc_of(
                mixer::usb_agc(None, None).ok()?,
                &self.devices,
                rec.device.as_deref(),
            )?;
            let (Some(now), Some(at)) = (found.before, found.location) else {
                let why = found.error;
                return Some(Err(
                    why.unwrap_or_else(|| "the microphone didn't answer".into())
                ));
            };
            return Some(match set {
                // Sent to this input's microphone alone: another station's
                // keeps its own.
                Some(want) if now != want => {
                    let sent = mixer::usb_agc(Some(at), Some(want));
                    match sent.map(|v| v.into_iter().next()) {
                        Ok(Some(mixer::UsbAgc { error: Some(e), .. })) | Err(e) => Err(e),
                        Ok(Some(mixer::UsbAgc { after: Some(v), .. })) => Ok(v),
                        _ => Err("the microphone didn't say whether it changed".into()),
                    }
                }
                _ => Ok(now),
            });
        }
        let g = self.bench.recording.meter.gain.as_ref()?;
        g.agc()?;
        if let Some(want) = set {
            if let Err(e) = g.set_agc(want) {
                return Some(Err(e));
            }
        }
        g.agc().map(Ok)
    }

    /// Turn the selected input's automatic gain off, or leave it on where
    /// Settings says so: each time the app opens the input, since a stand
    /// turns it back on when it is plugged in.
    pub(super) fn apply_agc(&mut self) {
        let want = self.agc_wanted();
        if self.bench.recording.meter.gain_device != self.bench.recording.device {
            self.read_gain();
        }
        match self.input_agc(Some(want)) {
            Some(Ok(now)) => {
                self.bench.recording.meter.agc_read = Some(now);
                applog::info(&format!(
                    "automatic gain {}",
                    if now { "on" } else { "off" }
                ));
            }
            Some(Err(e)) => {
                self.bench.recording.meter.agc_read = None;
                self.bench.recording.meter.gain_error = Some(format!(
                    "Couldn't turn the microphone's automatic gain {}: {e}",
                    if want { "on" } else { "off" }
                ));
            }
            None => self.bench.recording.meter.agc_read = None,
        }
    }

    /// Read the picked input's level afresh when it changed or has not
    /// been read for a while, off the frame; a read under way is waited
    /// on, not asked again (#2736).
    pub(super) fn refresh_gain(&mut self) {
        self.take_level();
        let every = if self.running() { 2.0 } else { 10.0 };
        let meter = &self.bench.recording.meter;
        if meter.gain_device != self.bench.recording.device
            || (meter.gain_reading.is_none() && meter.gain_read_at.elapsed().as_secs_f64() > every)
        {
            self.read_gain();
        }
    }

    /// Whether the input's level is being read off the frame.
    pub(super) fn reading_level(&self) -> bool {
        self.bench.recording.meter.gain_reading.is_some()
    }

    /// The Input Level slider and its value, `w` wide; where the system
    /// sets the level, "Not adjustable here" (or, on macOS and Windows,
    /// the way to the system's own page), at the same height.
    pub(super) fn level_control(&mut self, ui: &mut egui::Ui, w: f32) {
        let pal = theme::pal(ui);
        let h = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(
            Vec2::new(w, h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(w, h));
                match (
                    self.bench.recording.meter.gain.clone(),
                    self.bench.recording.meter.gain_state.clone(),
                ) {
                    (Some(_), Some(st)) => {
                        // On the slider's whole steps: 0.55 * 100 isn't one,
                        // and the slider would snap it and say it changed
                        // with no touch (Walter 115).
                        let mut pct = (st.level * 100.0).round();
                        // The slider is its fixed length unless its value is
                        // too long for the room after it ("7/16 (+10.4 dB)"):
                        // then it gives way, so the control never passes `w`,
                        // nor pushes its card and Settings wider (#3335).
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let value_w = ui.fonts_mut(|f| {
                            f.layout_no_wrap(st.text.clone(), font, pal.text_secondary)
                                .size()
                                .x
                        });
                        let slider_w = (w - 64.0).min(w - value_w - ui.spacing().item_spacing.x);
                        let r = percent_slider(ui, &mut pct, slider_w, LEVEL_HINT);
                        ui.label(RichText::new(&st.text).color(pal.text_secondary));
                        // Set once the drag ends, or on a click or key, not on
                        // every pixel; on its whole steps, it changes only on
                        // a touch. Off the frame, as it is read (#2736).
                        if (r.changed() && !r.dragged()) || r.drag_stopped() {
                            applog::info(&format!("input level set to {pct:.0}%"));
                            self.read_level(Some(pct / 100.0));
                        }
                        if r.changed() {
                            if let Some(s) = self.bench.recording.meter.gain_state.as_mut() {
                                s.level = pct / 100.0;
                            }
                        }
                    }
                    _ if cfg!(any(target_os = "macos", target_os = "windows")) => {
                        // The system sets it: open the system's own page.
                        if ui
                            .button("Open Sound Settings…")
                            .on_hover_text(SOUND_SETTINGS_HINT)
                            .clicked()
                        {
                            self.bench.recording.meter.gain_error = open_sound_settings()
                                .err()
                                .map(|e| format!("Couldn't open the sound settings: {e}"));
                        }
                    }
                    _ => {
                        ui.label(RichText::new("Not adjustable here").color(pal.text_secondary))
                            .on_hover_text(LEVEL_HINT);
                    }
                }
            },
        );
    }

    /// The input Reduce USB Whine is kept for (#3015): the open input,
    /// else the one picked in the menu, else the system default's own, so
    /// the choice follows the device itself ([`Self::switch_key`]).
    pub(super) fn whine_key(&self) -> String {
        let rec = &self.bench.recording;
        let default = || self.devices.iter().find(|d| d.is_default);
        let open = rec.capture.as_ref().and_then(|c| c.device_id.as_deref());
        let id = open
            .or(rec.device.as_deref())
            .or_else(|| default().map(|d| d.id.as_str()));
        self.switch_key(id.unwrap_or("default"))
    }

    /// Whether the input is set to Reduce USB Whine.
    pub(super) fn whine_wanted(&self) -> bool {
        self.whine_on(&self.whine_key())
    }

    /// Hear the open input through the USB whine filter where it is set
    /// to: at once, faded, whatever the take's readings use.
    pub(super) fn apply_whine_to_hearing(&self) {
        if let Some(c) = &self.bench.recording.capture {
            c.set_usb_whine(self.whine_wanted());
        }
    }

    /// What station `i`'s Reduce USB Whine says in its caption's place:
    /// that the take it listens to isn't read the way the switch now shows
    /// (#3230). A take is read one way, start to end, as it was when its
    /// Listen began. None while they agree, or with no take listening.
    pub(super) fn whine_differs(&self, i: usize) -> Option<&'static str> {
        let b = self.bench_of_station(i).filter(|b| b.running())?;
        let on = self.whine_on(&self.card_whine_key(i)?);
        match (on, b.take.usb_whine.is_off()) {
            (true, true) => Some(READ_WITHOUT),
            (false, false) => Some(READ_WITH),
            _ => None,
        }
    }

    /// The Reduce USB Whine switch, kept for the input `key`: the bench's
    /// ([`Self::whine_key`]) or another station's microphone. Off and
    /// greyed for a station with none chosen.
    pub(super) fn whine_control(
        &mut self,
        ui: &mut egui::Ui,
        key: Option<String>,
    ) -> egui::Response {
        let Some(key) = key else {
            let mut off = false;
            return ui
                .add_enabled_ui(false, |ui| theme::switch(ui, &mut off))
                .inner
                .on_disabled_hover_text("Choose this station's microphone first");
        };
        let mut on = self.whine_on(&key);
        let r = theme::switch(ui, &mut on).on_hover_text(WHINE_HINT);
        if r.changed() {
            let mut all = std::mem::take(&mut self.usb_whine_on);
            self.put_key(&mut all, key, on);
            self.usb_whine_on = all;
            applog::info(&format!(
                "reduce USB whine {}",
                if on { "on" } else { "off" }
            ));
            self.apply_whine_to_hearing();
        }
        r
    }

    /// The Automatic Gain switch, for an input whose own automatic gain
    /// the app can reach; false (and nothing drawn) for any other.
    pub(super) fn agc_control(&mut self, ui: &mut egui::Ui) -> bool {
        if self.bench.recording.meter.agc_read.is_none() {
            return false;
        }
        let mut on = self.agc_wanted();
        if theme::switch(ui, &mut on).on_hover_text(AGC_HINT).changed() {
            let mut all = std::mem::take(&mut self.agc_on);
            self.put_key(&mut all, self.agc_key(), on);
            self.agc_on = all;
            self.apply_agc();
        }
        true
    }

    /// What the microphone says of its automatic gain, where it isn't
    /// what was asked.
    pub(super) fn agc_message(&self) -> Option<String> {
        let now = self.bench.recording.meter.agc_read?;
        let on = self.agc_wanted();
        (now != on).then(|| {
            format!(
                "The microphone reports its automatic gain {}.",
                if now { "on" } else { "off" }
            )
        })
    }

    /// The Peak meter, `w` wide, and its dBFS after it.
    pub(super) fn peak_control(&self, ui: &mut egui::Ui, w: f32) {
        let pal = theme::pal(ui);
        ui.horizontal(|ui| {
            self.level_meter(ui, (w - 72.0).max(60.0), 8.0, self.running())
                .on_hover_text(PEAK_HINT);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 18.0), egui::Sense::hover());
            ui.painter().text(
                rect.right_center(),
                egui::Align2::RIGHT_CENTER,
                self.peak_text(self.running()),
                egui::FontId::proportional(13.0),
                pal.text_secondary,
            );
        });
    }

    /// The Settings window, when open, over everything else. Manage
    /// Calibres… opens it at Calibres.
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.cal.manager_open) {
            self.open_settings(Tab::Calibres);
            self.cal.apply_rate_preset();
        }
        self.poll_library_move(ctx);
        self.end_name_edit(|id| ctx.memory(|m| m.has_focus(id)));
        // Find ends and pairs with Settings closed too.
        self.poll_find(ctx);
        self.set_up_next(ctx);
        let Some(mut tab) = self.settings_tab else {
            // Set Up shows over Settings: closed with it, it lets its
            // stand go. The cards stop listening.
            self.stands.setup = None;
            self.follow_scopes(ctx);
            return;
        };
        // The cards hear their microphones before they are drawn.
        self.follow_scopes(ctx);
        // The window filled as Set Up fills it, one inset for both.
        let window = ctx.content_rect();
        let inner = window.shrink(theme::inset(window.width()));
        let frame = egui::Frame::popup(&ctx.style()).inner_margin(egui::Margin::same(20));
        let room = inner.size() - frame.total_margin().sum();
        let mut done = false;
        let modal = theme::sheet(egui::Id::new("settings"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_size(room);
                ui.set_max_size(room);
                done = settings_header(ui, &mut tab, room.x);
                ui.separator();
                ui.add_space(8.0);
                // The page has the room left and no more: whatever it
                // draws, the sheet is the same size on every tab (#3335).
                let page = ui.available_rect_before_wrap();
                ui.advance_cursor_after_rect(page);
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(page));
                self.settings_category(&mut ui, tab);
            });
        self.settings_last = tab;
        self.settings_tab = (!done && !modal.should_close()).then_some(tab);
        self.forget_dialog(ctx);
        self.library_move_dialog(ctx);
        self.stand_setup_dialog(ctx);
    }

    /// The page picked in Settings.
    fn settings_category(&mut self, ui: &mut egui::Ui, tab: Tab) {
        match tab {
            Tab::General => settings_page(ui, "general settings", |ui| {
                self.general_settings(ui);
            }),
            // A card per station, each with its own clock (#3240).
            Tab::Stations => settings_page(ui, "stations settings", |ui| {
                self.stations_page(ui);
            }),
            // A card per plan (#3272).
            Tab::TestPlans => settings_page(ui, "test plans settings", |ui| {
                self.plans_page(ui);
            }),
            // The shop's card, then one per report (#1866).
            Tab::Reports => settings_page(ui, "reports settings", |ui| {
                self.reports_page(ui);
            }),
            Tab::Calibres => {
                let current = self.bench.take.calibre.clone();
                let out = self.cal.contents(ui, &current, env!("CARGO_PKG_VERSION"));
                let name = out.name.clone();
                self.calibre_changed(&name, &out.change);
            }
        }
    }

    /// Settings › General › Headphones (Hugh on #2236; moved, #3240):
    /// the output the station on show is heard on, and how loud: one
    /// choice for the app. The Listen card's headphones icon switches it.
    pub(super) fn hearing_group(&mut self, ui: &mut egui::Ui) {
        let hearing = &mut self.bench.recording.hearing;
        hearing.group_shown(ui.ctx().cumulative_pass_nr());
        theme::wide_group(ui, "Headphones", None, |g| {
            // As wide as the output's name needs, at the right of its row.
            let shown = hearing.output_label(hearing.output.as_deref());
            let font = egui::TextStyle::Button.resolve(g.ui.style());
            let named =
                g.ui.fonts_mut(|f| f.layout_no_wrap(shown, font, egui::Color32::WHITE).size().x);
            let menu_w = named + g.ui.spacing().icon_width + OUTPUT_MENU_PAD;
            g.icon_row(
                theme::Icon::Headphones,
                "Output",
                theme::Caption::Text(HEARD_WORDS),
                OUTPUT_HINT,
                |ui| {
                    output_menu(ui, hearing, menu_w);
                },
            );
            g.icon_row(
                theme::Icon::Wave,
                "Volume",
                theme::Caption::Text("How loud you hear it. The readings don't change."),
                VOLUME_HINT,
                |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(240.0, ui.spacing().interact_size.y),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| volume_control(ui, hearing, 240.0),
                    );
                },
            );
        });
    }

    /// Forget asks first, saying what is lost: the kept clock took 20
    /// minutes or more of listening to measure.
    fn forget_dialog(&mut self, ctx: &egui::Context) {
        let Some(asked) = self.forget_ask.clone() else {
            return;
        };
        let store = self.kept_clocks.as_ref().ok();
        let device = self.kept_row_name(&asked);
        let kept = store
            .and_then(|s| s.devices.iter().find(|d| d.input() == asked.input()))
            .cloned();
        let mut choice = None;
        let modal = theme::sheet(egui::Id::new("forget clock")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(
                RichText::new(match &kept {
                    Some(c) => format!(
                        "Forget the clock kept for \"{device}\", {}, measured {}?",
                        timegrapher_core::clock::ppm_words(c.ppm, c.ppm_sd),
                        day_of(&c.measured_utc)
                    ),
                    None => format!("Forget the clock kept for \"{device}\"?"),
                })
                .font(theme::semibold(15.0)),
            );
            ui.add_space(4.0);
            ui.label(
                "Rates from this input are then read on its own clock, uncorrected, here, on \
                 the command line and in the MCP server. In the app, getting it back takes 20 \
                 minutes or more of listening and Keep.",
            );
            ui.add_space(8.0);
            // Nothing that can't be got back is the default: Return does
            // nothing, and the button that throws it away is far from Cancel.
            if let Some(i) = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Destructive, "Forget", ""),
                    DialogButton::new(Role::Cancel, "Cancel", ""),
                ],
            ) {
                choice = Some(i == 0);
            }
        });
        if let Some(go) = dialogs::yes_no(choice, &modal) {
            self.forget_ask = None;
            if go {
                self.forget_clock(&asked);
            }
        }
    }

    /// Settings > General > Listening > Stop With No Beat (#1934): its
    /// switch, then its minutes box, dimmed while the switch is off.
    pub(super) fn no_beat_row(&mut self, g: &mut theme::Group<'_>) {
        let (hint, caption) = no_beat_words(self.no_beat_stop, self.no_beat_stop_min);
        let hint = hint.as_str();
        g.icon_row(
            theme::Icon::Stop,
            "Stop With No Beat",
            theme::Caption::Text(&caption),
            hint,
            |ui| {
                theme::switch(ui, &mut self.no_beat_stop).on_hover_text(hint);
                let mut min = self.no_beat_stop_min;
                ui.add_enabled(
                    self.no_beat_stop,
                    egui::DragValue::new(&mut min)
                        .range(power_reserve::NO_BEAT_STOP_MIN)
                        .speed(0.2),
                )
                .on_hover_text(hint)
                .on_disabled_hover_text(hint);
                self.no_beat_stop_min = power_reserve::no_beat_stop_min(min);
                ui.label("min");
            },
        );
    }

    /// How Quartz Correction names each kept clock, in the list's order:
    /// where kept clocks share a name, as the microphone menu names its
    /// input when that is listed and its label is the menu's only one,
    /// else by its id or "(by name)" ([`clockstore::ClockStore::label`]).
    pub(super) fn kept_row_names(&self) -> Vec<String> {
        let Ok(store) = &self.kept_clocks else {
            return Vec::new();
        };
        let menu = capture::choices(&self.devices);
        let named = |label: &str| menu.iter().filter(|m| m.label == label).count() == 1;
        let row = |c: &clockstore::DeviceClock| {
            let label = store.label(c);
            // By its USB port where it has one: its card may be called
            // what a twin's was when this was kept (#4164). One with none
            // isn't named as an input that has one of its own.
            let is = |m: &&capture::InputChoice| {
                let port = Some(self.switch_key(&m.id));
                let of_port = store.devices.iter().any(|d| d.port == port);
                match &c.port {
                    Some(_) => c.port == port,
                    None => c.id.as_ref() == Some(&m.id) && !of_port,
                }
            };
            let listed = menu.iter().find(is);
            match listed {
                Some(m) if label != c.device && named(&m.label) => m.label.clone(),
                _ => label,
            }
        };
        store.devices.iter().map(row).collect()
    }

    /// How Quartz Correction names the kept clock `kept` (its row's name,
    /// [`Self::kept_row_names`]), for Forget's question and status line.
    pub(super) fn kept_row_name(&self, kept: &clockstore::DeviceClock) -> String {
        let Ok(store) = &self.kept_clocks else {
            return kept.device.clone();
        };
        let at = store.devices.iter().position(|d| d.input() == kept.input());
        at.and_then(|i| self.kept_row_names().get(i).cloned())
            .unwrap_or_else(|| store.label(kept))
    }

    /// Forget the kept clock `kept`: its input's rates are read on its own
    /// clock again, here and for the command line and the MCP server.
    pub(super) fn forget_clock(&mut self, kept: &clockstore::DeviceClock) {
        let device = self.kept_row_name(kept);
        let forgot = clockstore::ClockStore::update(|s| {
            s.remove_input(kept);
            Ok(())
        });
        match forgot {
            Ok(((), s, _)) => {
                // Every microphone session in hand, listening or stopped,
                // on show or not, loses its True Clock too (#3428).
                for i in 0..self.bench_count() {
                    self.with_bench(i, |a| {
                        let clock = a.bench.recording.clock.as_ref();
                        if clock.is_some_and(|c| c.input() == kept.input()) {
                            a.put_input_clock(None);
                        }
                    });
                }
                self.kept_clocks = Ok(s);
                self.info_msg(format!(
                    "Forgot the clock kept for \"{device}\": its rates are read on its own \
                     clock again."
                ));
            }
            Err(e) => {
                self.kept_clocks = clockstore::ClockStore::load();
                self.error(format!(
                    "The clock kept for \"{device}\" couldn't be forgotten: {e}"
                ));
            }
        }
    }

    /// Act on what was changed for the calibre `name`: a custom one renamed
    /// or deleted is followed in every watch of it (core
    /// `Library::follow_calibre`, #3556), its takes keeping its escapement
    /// (`Library::keep_escapements`, #4263), and in Edit Watch where it is open
    /// (#4204), then on every bench set to it.
    pub(super) fn calibre_changed(&mut self, name: &str, change: &calibre_ui::Change) {
        if let (Some(was), Ok(Some(lib))) = (&change.was, &mut self.library) {
            let takes = lib.keep_escapements(was);
            let failed = lib.follow_calibre(was, change.renamed.as_deref());
            let said = [not_followed_words(&failed), not_kept_words(&takes)];
            let said: Vec<String> = said.into_iter().flatten().collect();
            if !said.is_empty() {
                self.error(said.join("\n"));
            }
        }
        if let (Some(was), Some(f)) = (&change.was, &mut self.watches_view.watch_form) {
            f.watch.follow_calibre(was, change.renamed.as_deref());
        }
        self.any_bench(|a| {
            a.bench_calibre_changed(name, change);
            None::<()>
        });
    }

    fn bench_calibre_changed(&mut self, name: &str, change: &calibre_ui::Change) {
        if name.is_empty() || name != self.bench.take.calibre {
            return;
        }
        if change.escapement {
            // The take on show follows it, whatever it was saved with.
            self.bench.take.escapement_set = None;
            self.note_settings();
        }
        if let Some(n) = &change.renamed {
            let set = self.bench.take.escapement_set;
            self.put_calibre(n.clone());
            self.bench.take.escapement_set = set;
            self.cal.recent.retain(|r| r != name);
            self.cal.remember(n);
            self.note_settings();
        }
        if change.deleted {
            self.cal.recent.retain(|r| r != name);
            self.set_calibre(String::new());
        }
        if let Some(l) = change.lift {
            self.set_lift(l);
            self.bench.take.lift_context = (l, true);
        }
        let taken = self.has_a_take();
        // One out of range is set aside, as when the calibre is picked.
        if let Some(b) = change
            .bph
            .and_then(|_| self.cal.bph(name))
            .filter(|_| !taken)
        {
            self.change_bph(Some(b));
        }
        // The calibre's wheels changed: the steadiness tests name them
        // afresh.
        if change.wheels {
            self.bench.take.rev.settings += 1;
        }
    }

    /// Whether a take is on this bench, heard or opened, its read failed
    /// too: it keeps the beat rate it is read at (#4202).
    fn has_a_take(&self) -> bool {
        self.bench.recording.live.is_some()
            || self.take_on_show().is_some()
            || self.bench.take_not_read().is_some()
    }

    /// Calibres changed in another copy of the app were taken in, on coming
    /// back to the window or by a change made here: every bench set to one
    /// of them follows it (#4592).
    pub(super) fn follow_other_copies(&mut self) {
        let Some(was) = self.cal.before_others.take() else {
            return;
        };
        self.any_bench(|a| {
            a.follow_calibre(&was);
            None::<()>
        });
    }

    /// What this bench's calibre gives now, put on it where it had what the
    /// calibre gave in `was`, or its watch where the calibre gave none: its
    /// lift angle, its beat rate with no take on the bench, and its wheels.
    /// One picked by hand stays, and so does the session file's own lift, as
    /// it would with the take opened again.
    fn follow_calibre(&mut self, was: &timegrapher_core::calibre_store::UserCalibres) {
        use timegrapher_core::{set_rate::calibre_rate, take::calibre_named};
        let name = &self.bench.take.calibre;
        let was = calibre_named(name, was);
        let Some(now) = calibre_named(name, &self.cal.user) else {
            return;
        };
        let own = self
            .card_watch()
            .map(|e| (e.watch.lift, e.watch.beat_rate()));
        let (own_lift, own_bph) = own.unwrap_or_default();
        let before = was.as_ref().and_then(|c| c.lift_angle_deg);
        let at_it = before.or(own_lift) == Some(self.bench.take.lift_deg)
            || before.is_none() && !self.lift_known();
        if let Some(l) = now
            .lift_angle_deg
            .filter(|&l| Some(l) != before && at_it && !self.file_gives_lift())
        {
            self.set_lift(l);
            self.bench.take.lift_context = (l, true);
        }
        let before = was.as_ref().and_then(calibre_rate);
        let at_it = before.or(own_bph) == self.bench.take.bph && !self.has_a_take();
        if let Some(b) = calibre_rate(&now).filter(|&b| Some(b) != before && at_it) {
            self.change_bph(Some(b));
        }
        let wheels = |c: &timegrapher_core::take::Calibre| {
            let turns = c.wheels.iter().map(|w| (w.name.clone(), w.period_s));
            (turns.collect::<Vec<_>>(), c.meshes.clone())
        };
        if was.as_ref().map(wheels) != Some(wheels(&now)) {
            self.bench.take.rev.settings += 1;
        }
    }

    /// The take on this bench, opened, its read failed too, or saved into.
    pub(super) fn bench_take(&self) -> Option<PathBuf> {
        (self.take_on_show())
            .or_else(|| self.bench.take_not_read())
            .or_else(|| self.take_held())
    }

    /// Whether the session file of this bench's take, opened or saved into,
    /// gives a lift angle of its own that outranks its calibre's (core
    /// `take::lift_setting`). One that names another calibre, or none, was
    /// read at the calibre's.
    fn file_gives_lift(&self) -> bool {
        use timegrapher_core::take;
        let file = self
            .bench_take()
            .and_then(|p| timegrapher_core::take_path::take_of(&p).ok()?);
        file.is_some_and(|(m, _)| {
            let named = m.calibre.as_deref().unwrap_or_default();
            let cal = take::calibre_named(named, &self.cal.user);
            self.cal.current_name(named) == self.bench.take.calibre
                && take::lift_setting(None, Some(&m), cal.as_ref()).from == take::SettingFrom::Take
        })
    }

    /// How core reads a take opened with session file `m`: at the beat
    /// rate and lift angle on show (the session file's, or what Read Again
    /// was asked for, Auto too), whether that lift is known, and the escape teeth
    /// as `take::stream_settings` gives them.
    pub(super) fn entry_settings(&self, m: &Manifest) -> timegrapher_core::take::EntrySettings {
        use timegrapher_core::take;
        let given = take::Given {
            bph: self.bench.take.bph,
            lift_deg: Some(self.bench.take.lift_deg),
        };
        // The take's calibre, from the user's calibres as the Watches list
        // and `session` find it, for what its session file doesn't give.
        let cal = m
            .calibre
            .as_deref()
            .and_then(|n| take::calibre_named(n, &self.cal.user));
        let mut stream = take::stream_settings(m, cal.as_ref(), given);
        stream.analysis.lift_known = self.lift_known();
        // Auto picked is a choice of its own, not nothing picked (#3741).
        if self.bench.take.auto_picked && given.bph.is_none() {
            (stream.analysis.bph, stream.analysis.bph_from) = (None, None);
        }
        take::EntrySettings {
            stream,
            card_clock: false,
            settle_s: None,
        }
    }

    /// The take on show, for a take read beside it (core
    /// `library::beside_settings`, #2879): the watch on the Bench, the
    /// folder `watch_dir` of the watch its takes are listed from, and the
    /// lift on show with whether it is known.
    pub(super) fn on_show<'a>(&'a self, watch_dir: Option<&'a Path>) -> library::OnShow<'a> {
        library::OnShow {
            watch: &self.bench.take.watch,
            watch_dir,
            lift_deg: self.bench.take.lift_deg,
            lift_known: self.lift_known(),
        }
    }

    /// [`Self::entry_settings`] for the take being opened to go on show,
    /// read for the escapement on show ([`Self::escapement`], core's one
    /// rule `Escapement::setting`) as it is for the lift and beat rate on
    /// show: a take read again for a calibre picked over it lands read for
    /// that calibre's escapement, not its session file's (#2600). A take
    /// read beside the one on show, such as a Full Wind compare take, is
    /// read with its own escapement (core `library::beside_settings`,
    /// #2879; Norm 69).
    pub(super) fn shown_entry_settings(
        &self,
        m: &Manifest,
    ) -> timegrapher_core::take::EntrySettings {
        let mut settings = self.entry_settings(m);
        settings.stream.analysis.amplitude.escapement = self.escapement();
        settings
    }

    /// Restore known/assumed context only for the value it described. Numeric
    /// edits and reverts keep the existing default-angle inference; this does
    /// not introduce a new way to explicitly confirm an unchanged 52° in UI.
    pub(super) fn lift_known(&self) -> bool {
        if self.bench.take.lift_deg == self.bench.take.lift_context.0 {
            self.bench.take.lift_context.1
        } else {
            self.bench.take.lift_deg != DEFAULT_LIFT_DEG
        }
    }

    /// The escapement the take on show is read for, by core's one rule
    /// (`Escapement::setting`, #2313): its session file's, else its
    /// calibre's where Open Timegrapher reads for it, else the Swiss lever.
    pub(super) fn escapement(&self) -> timegrapher_core::escapement::Escapement {
        timegrapher_core::escapement::Escapement::setting(
            self.bench.take.escapement_set,
            self.calibre_escapement(&self.bench.take.calibre),
        )
    }

    fn calibre_escapement(&self, name: &str) -> Option<timegrapher_core::escapement::Escapement> {
        self.cal.find(name)?.escapement()?.read_for()
    }

    /// Whether the take on show would be read for another escapement with
    /// the calibre `name` ([`Self::put_calibre`]).
    pub(super) fn calibre_changes_escapement(&self, name: &str) -> bool {
        use timegrapher_core::escapement::Escapement;
        name != self.bench.take.calibre
            && Escapement::setting(None, self.calibre_escapement(name)) != self.escapement()
    }

    /// The escapement the take on show's session files keep: its own, else
    /// one its calibre gives that can't be looked up for good (core
    /// `Escapement::kept`, #4263).
    pub(super) fn escapement_kept(&self) -> Option<timegrapher_core::escapement::Escapement> {
        self.bench.take.escapement_set.or_else(|| {
            timegrapher_core::escapement::Escapement::kept(
                &self.bench.take.calibre,
                self.calibre_escapement(&self.bench.take.calibre),
            )
        })
    }

    /// The engine listening, or holding the take on show, read for
    /// [`Self::escapement`] (#2313): a co-axial calibre picked, or put
    /// back, while listening reads every reading for it. Each frame, as
    /// what the readings rest on is. A take opened and on show is read
    /// again for it, as for a new beat rate, since its beats are found
    /// for the escapement (#2600). While a reading of it is under way there
    /// is no engine, so it is let land, and the frame after reads it again
    /// if the escapement on show has changed since. Listening, the engine
    /// reads on for it,
    /// and as what the readings rest on has changed, every result kept
    /// from the old escapement, the whole take beside the cards included,
    /// is read again.
    pub(super) fn keep_escapement(&mut self) {
        let escapement = self.escapement();
        let Some(l) = &self.bench.recording.live else {
            return;
        };
        if l.config().analysis.amplitude.escapement == escapement {
            return;
        }
        let shown = (!self.running() && !self.bench.recording.opening)
            .then(|| self.take_on_show())
            .flatten();
        if let Some(take) = shown {
            return self.read_on_show_again(&take);
        }
        if let Some(l) = &mut self.bench.recording.live {
            l.set_escapement(escapement);
            self.bench.take.rev.settings += 1;
            self.reread_finished_test();
        }
    }

    pub(super) fn set_lift(&mut self, lift: f64) {
        self.put_lift(lift);
        if let Some(l) = self.bench.recording.live.as_mut() {
            l.set_lift(lift);
        }
        // The Stop read's engine too, before a table is worked out from it
        // or a save writes its figures (#4195).
        self.poll_stop_read();
        // The guided test follows at once, the charts once they are read
        // again in the background ([`Self::refresh_trend_shown`]).
        self.reread_guided();
        self.note_settings();
    }

    pub(super) fn put_lift(&mut self, lift: f64) {
        if lift != self.bench.take.lift_deg {
            self.bench.take.lift_deg = lift;
            self.bench.take.rev.settings += 1;
        }
    }

    /// Another calibre: the take is read for its escapement, not the last
    /// one's the take was saved with.
    pub(super) fn put_calibre(&mut self, name: String) {
        if name != self.bench.take.calibre {
            self.bench.take.calibre = name;
            self.bench.take.escapement_set = None;
            self.bench.take.rev.settings += 1;
        }
    }

    pub(super) fn put_bph(&mut self, bph: Option<u32>) {
        if bph != self.bench.take.bph {
            self.bench.take.bph = bph;
            self.bench.take.rev.settings += 1;
        }
    }

    /// The take's own clock and where it came from, in core's words.
    /// USB lines said not used belong to the clock before, so they go
    /// with it; an opened take puts its own back after (#2298).
    pub(super) fn put_take_clock(
        &mut self,
        clock: Option<timegrapher_core::clock::ClockFit>,
        source: Option<String>,
    ) {
        self.bench.take.take_clock = clock;
        self.bench.take.take_clock_source = source;
        self.bench.take.take_usb_not_used = None;
        if let Some(l) = self.bench.recording.live.as_mut() {
            l.set_rate_clock(Self::rate_clock(&self.bench.take.take_clock));
        }
        self.bench.take.rev.clock += 1;
    }

    /// The clock kept for the input listened to.
    pub(super) fn put_input_clock(&mut self, clock: Option<clockstore::DeviceClock>) {
        self.bench.recording.clock = clock;
        self.bench.take.rev.clock += 1;
    }

    pub(super) fn put_take_breaks(
        &mut self,
        breaks: Option<Vec<timegrapher_core::breaks::Break>>,
        unlisted: Option<timegrapher_core::breaks::Unlisted>,
    ) {
        if breaks.is_none() {
            self.bench.take.recordings = Vec::new();
            self.bench.take.take_temperature = Default::default();
        }
        self.bench.take.take_breaks = breaks;
        self.bench.take.take_unlisted = unlisted;
        self.bench.take.rev.breaks += 1;
    }

    pub(super) fn put_masked(&mut self, masked: Vec<(f64, f64)>) {
        if masked != self.bench.take.masked {
            self.bench.take.masked = masked;
            self.bench.take.rev.masks += 1;
        }
    }

    /// A note or setting the recorder kept in memory but couldn't write
    /// to session.json; `finish` writes it at the latest (#1639).
    pub(super) fn session_write_failed(&mut self, e: &dyn std::fmt::Display) {
        self.error(format!(
            "The take's session file couldn't be written ({e}). The change is kept, \
             and goes into the file with the next change or when the take stops."
        ));
    }

    pub(super) fn note_settings(&mut self) {
        if self.bench.session.recording_fault().is_some() {
            return;
        }
        // The watch settings only; `set_info` keeps the device's.
        let info = self.info("", 0, 0);
        let settle_s = self.settle_taken_with();
        let wind_h = self.wind_h_from_watch();
        let typed_c = self.typed_temperature_c();
        let sensor = self.temperature_sensor();
        // Kept in memory and written next time if this write fails; the
        // last good session.json stays as it was (#1639).
        let written = self.bench.session.recorder.as_mut().map(|r| {
            r.set_settle_s(settle_s);
            r.set_wind_h_from_watch(wind_h);
            r.set_typed_temperature_c(typed_c);
            r.log_temperature(sensor);
            r.set_info(info)
        });
        if let Some(Err(e)) = written {
            self.session_write_failed(&e);
        }
    }

    /// The Settle the take on show is taken with: its test's own, or its
    /// cycled run's, which the pane's can differ from by the time the take
    /// is saved; else the pane's.
    fn settle_taken_with(&self) -> f64 {
        let test = &self.bench.test;
        let cycle = test.reserve.as_ref().and_then(|t| t.cycle.as_ref());
        (test.guided.as_ref().map(|t| t.settle_s))
            .or_else(|| cycle.map(|c| c.settle_s()))
            .unwrap_or_else(|| self.bench.session.settle_read())
    }
}

/// What the status bar says of the watches a calibre renamed or deleted
/// couldn't be followed in, each with why: the watches, then each reason
/// once on a line of its own (Hugh 211 on #3556). None where there is none.
fn not_followed_words(failed: &[(String, String)]) -> Option<String> {
    let names: Vec<&str> = failed.iter().map(|f| f.0.as_str()).collect();
    let words = match names[..] {
        [] => return None,
        [one] => format!("Couldn't update {one}'s calibre"),
        _ => format!(
            "Couldn't update the calibre of {} watches: {}",
            names.len(),
            names.join(", ")
        ),
    };
    Some(with_reasons(words, failed))
}

/// What the status bar says of the watches, or Unsorted Takes, with a take
/// that couldn't be given the escapement of its co-axial calibre, renamed
/// or deleted (#4263), as [`not_followed_words`] does. None where there is
/// none.
fn not_kept_words(failed: &[(String, String)]) -> Option<String> {
    let place = |name: &str| match name {
        timegrapher_core::library::UNSORTED => "Unsorted Takes".to_string(),
        _ => name.to_string(),
    };
    let places: Vec<String> = failed.iter().map(|f| place(&f.0)).collect();
    let words = format!(
        "Couldn't keep every take a co-axial's in {}",
        places.join(", ")
    );
    (!failed.is_empty()).then(|| with_reasons(words, failed))
}

/// `words`, then each reason in `failed` once on a line of its own.
fn with_reasons(mut words: String, failed: &[(String, String)]) -> String {
    let mut said: Vec<&str> = Vec::new();
    for (_, why) in failed {
        if !said.contains(&why.as_str()) {
            said.push(why);
            words.push('\n');
            words.push_str(why);
        }
    }
    words
}

/// Settings' header, `w` wide: its title at the left (left out below
/// [`theme::SHEET_NARROW`]), the tabs in the middle, the page's "?" and
/// Done at the right. True when Done is pressed.
fn settings_header(ui: &mut egui::Ui, tab: &mut Tab, w: f32) -> bool {
    use egui::{Align, Layout};
    let mut done = false;
    let h = 34.0;
    let (row, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    if ui.ctx().content_rect().width() >= theme::SHEET_NARROW {
        put_in(ui, row, Layout::left_to_right(Align::Center), &mut |ui| {
            ui.label(RichText::new("Settings").strong().size(17.0));
        });
    }
    // The tabs in the middle, at the width they took last frame.
    let id = egui::Id::new("settings tabs w");
    let was: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
    let middle = egui::Rect::from_center_size(row.center(), Vec2::new(was, h));
    let mut took = was;
    put_in(
        ui,
        middle,
        Layout::left_to_right(Align::Center),
        &mut |ui| {
            took = settings_window::tab_bar(ui, tab).1;
        },
    );
    if (took - was).abs() > TABS_W_MOVED {
        ui.ctx().data_mut(|d| d.insert_temp(id, took));
        ui.ctx().request_repaint();
    }
    put_in(ui, row, Layout::right_to_left(Align::Center), &mut |ui| {
        if ui
            .add(theme::primary(ui, "Done"))
            .on_hover_text("Close Settings")
            .clicked()
        {
            done = true;
        }
        match *tab {
            Tab::Stations => {
                theme::help(ui, "Stations", help::STATIONS);
            }
            Tab::Calibres => {
                theme::help(ui, "Calibres", calibre_ui::MANAGE_HELP);
            }
            Tab::TestPlans => {
                theme::help(ui, "Test Plans", &help::TEST_PLAN);
            }
            Tab::Reports => {
                theme::help(ui, "Reports", help::REPORTS);
            }
            Tab::General => {}
        }
    });
    done
}

/// How far the tabs' width can move before they are laid again.
const TABS_W_MOVED: f32 = 0.5;

/// `add` laid out as `layout` in `rect`.
fn put_in(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    layout: egui::Layout,
    add: &mut dyn FnMut(&mut egui::Ui),
) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    add(&mut child);
}

/// A Settings page, `salt` its scroll's name: it scrolls only on a
/// screen too short for it (#2965). How tall its content is and how tall
/// the room it has are kept as [`SettingsFit`], for the tests.
fn settings_page(ui: &mut egui::Ui, salt: &str, add: impl FnOnce(&mut egui::Ui)) {
    let out = crate::theme::scroll(egui::ScrollArea::vertical())
        .id_salt(salt)
        .auto_shrink([false, true])
        .show(ui, add);
    let fit = SettingsFit {
        content_h: out.content_size.y,
        room_h: out.inner_rect.height(),
    };
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(SETTINGS_FIT), fit));
}

/// Where a Settings page keeps its [`SettingsFit`] in the context.
pub(super) const SETTINGS_FIT: &str = "settings page fit";

/// The last Settings page drawn: its content's height and its room's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SettingsFit {
    pub(super) content_h: f32,
    pub(super) room_h: f32,
}

/// The Reduce USB Whine caption, and the warning in the headphones
/// icon's hover (Hugh on #2236).
pub(super) const WHINE_WORDS: &str = "Lowers a USB stand's 1 kHz whine.";
/// In its place, the switch changed since the take's Listen (Hugh 211 on
/// #3230).
const READ_WITHOUT: &str = "This take is read without it. Stop, then Listen, to read with it.";
const READ_WITH: &str = "This take is read with it. Stop, then Listen, to read without it.";
/// When it is heard and read, in the hover (Hugh 197 on #3246).
pub(super) const WHINE_HINT: &str = "Reduces steady high-pitched noise from some USB watch \
                                     stands. Headphones hear the reduction once Listen finds \
                                     the whine. Readings use it from the next Listen.";
/// Room in the Output menu beside its name and arrow.
const OUTPUT_MENU_PAD: f32 = 24.0;

/// Settings › General › Headphones' Output caption (#3240).
const HEARD_WORDS: &str = "You hear the station on show.";
const OUTPUT_HINT: &str = "Where you hear the microphone of the station on show. Speakers near \
                           the microphone are heard too: use headphones.";
const VOLUME_HINT: &str = "How loud you hear the microphone";

/// The Output menu, `w` wide: the system's own output, then each other
/// offered by core's rule for the Microphone menu too. A pick moves the
/// sound heard now to it.
fn output_menu(ui: &mut egui::Ui, hearing: &mut recording::hearing::Headphones, w: f32) {
    let mut picked = hearing.output.clone();
    let shown = hearing.output_label(picked.as_deref());
    let ids = hearing.menu();
    let r = egui::ComboBox::from_id_salt("hearing output")
        .selected_text(shown)
        .width(w.max(60.0))
        // Whole, never cut with "…" (Hugh 115 on #2863).
        .wrap_mode(egui::TextWrapMode::Wrap)
        .show_ui(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            for id in ids {
                let label = hearing.output_label(id.as_deref());
                ui.selectable_value(&mut picked, id, label);
            }
        });
    r.response.on_hover_text(OUTPUT_HINT);
    hearing.menu_shown(r.inner.is_some());
    hearing.set_output(picked);
}

/// A slider from 0 to 100% on whole steps, `slider_w` wide (60 at
/// least), its value to go beside it: Input Level's and Volume's.
fn percent_slider<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    pct: &mut N,
    slider_w: f32,
    hint: &str,
) -> egui::Response {
    ui.spacing_mut().slider_width = slider_w.max(60.0);
    ui.add(
        egui::Slider::new(pct, N::from_f64(0.0)..=N::from_f64(100.0))
            .show_value(false)
            .step_by(1.0),
    )
    .on_hover_text(hint)
}

/// The Volume slider from 0 to 100% and its value beside it, `w` wide.
/// On the slider's whole steps, so it never snaps a value and says it
/// changed with no touch (Walter 115).
fn volume_control(ui: &mut egui::Ui, hearing: &mut recording::hearing::Headphones, w: f32) {
    let pal = theme::pal(ui);
    let mut pct = hearing.percent() as f32;
    if percent_slider(ui, &mut pct, w - 64.0, VOLUME_HINT).changed() {
        hearing.set_percent(pct);
    }
    ui.label(RichText::new(format!("{}%", hearing.percent())).color(pal.text_secondary));
}

/// Stop With No Beat's hover hint and caption (#1934), with it switched
/// `on` and set to `min` minutes: the caption names the minutes used.
pub(super) fn no_beat_words(on: bool, min: u32) -> (String, String) {
    let range = power_reserve::NO_BEAT_STOP_MIN;
    let hint = format!(
        "Stop listening by itself once no beat has been heard for this long, as Stop would, \
         so a take left running after the watch stops doesn't record hours of nothing. Never \
         before a first beat. From {} to {} min. Positions and Power Reserve Tests keep their \
         own rules.",
        range.start(),
        range.end()
    );
    let caption = if on {
        format!(
            "Stops {} min after the last beat heard.",
            power_reserve::no_beat_stop_min(min)
        )
    } else {
        "Off: listening goes on until you press Stop.".to_string()
    };
    (hint, caption)
}

/// A level meter, `width` by `height`: a grey bar to `peak` (dBFS), if
/// any, over a grey band between the plain reference marks at -10 and -6
/// dBFS. Clipping is said in words, not by colour.
pub(super) fn level_bar(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    peak: Option<f64>,
) -> egui::Response {
    let pal = theme::pal(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let r = height / 2.0;
    let p = ui.painter();
    p.rect_filled(rect, r, pal.control);
    // The band between the reference marks, shaded.
    let at = |db: f64| rect.left() + rect.width() * ((db + 60.0) / 60.0) as f32;
    p.rect_filled(
        egui::Rect::from_x_y_ranges(
            at(REFERENCE_DBFS[0])..=at(REFERENCE_DBFS[1]),
            rect.y_range(),
        ),
        0.0,
        pal.text_tertiary.gamma_multiply(0.35),
    );
    if let Some(peak) = peak {
        let frac = ((peak.max(-60.0) + 60.0) / 60.0).clamp(0.0, 1.0) as f32;
        let mut fill = rect;
        fill.set_width((rect.width() * frac).max(height));
        p.rect_filled(fill, r, pal.text_secondary);
    }
    for db in REFERENCE_DBFS {
        let x = rect.left() + rect.width() * ((db + 60.0) / 60.0) as f32;
        p.line_segment(
            [
                egui::pos2(x, rect.top() - 2.0),
                egui::pos2(x, rect.bottom() + 2.0),
            ],
            egui::Stroke::new(1.5_f32, pal.text_tertiary),
        );
    }
    resp
}
