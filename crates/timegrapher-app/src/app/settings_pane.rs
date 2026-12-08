//! The Settings window and the input level controls: the gear, the level meter and gain, the microphone, general and calibre pages, and the take settings they write.

use super::*;
use timegrapher_core::figure_text::true_minus;

impl TimegrapherApp {
    /// Open the Settings window at `tab`, reading the kept clocks afresh.
    pub(super) fn open_settings(&mut self, tab: Tab) {
        self.cal.drop_rate_preset();
        self.kept_clocks = clockstore::ClockStore::load();
        self.read_library();
        self.settings_tab = Some(tab);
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

    /// The level meter: a grey bar to the latest peak over a grey band
    /// between the plain reference marks at -10 and -6 dBFS. Clipping is
    /// said in words, not by colour.
    fn meter(&self, ui: &mut egui::Ui, width: f32, height: f32) -> egui::Response {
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
        if self.running() {
            let peak = self.bench.recording.meter.level.peak_dbfs.max(-60.0);
            let frac = ((peak + 60.0) / 60.0).clamp(0.0, 1.0) as f32;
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
        self.bench
            .recording
            .device
            .clone()
            .unwrap_or_else(|| "default".into())
    }

    /// The selected input's automatic gain switch, read back, after
    /// turning it on or off first with `set`. `None` when the input has no
    /// switch the app can reach: the sound card's mixer on Linux, the USB
    /// microphone itself on macOS.
    fn input_agc(&self, set: Option<bool>) -> Option<Result<bool, String>> {
        if cfg!(windows) {
            // The input by the name the system gives it, the system
            // default's when none is picked; Windows sets the one input.
            let name = self
                .bench
                .recording
                .devices
                .iter()
                .find(|d| match &self.bench.recording.device {
                    Some(id) => &d.id == id,
                    None => d.is_default,
                })
                .map(|d| d.name.clone())?;
            let first =
                |r: Result<Vec<mixer::EndpointAgc>, String>| r.map(|v| v.into_iter().next());
            let found = match first(mixer::endpoint_agc(Some(&name), None)) {
                Ok(Some(f)) => f,
                Ok(None) => return None,
                Err(e) => return Some(Err(e)),
            };
            return Some(match set {
                Some(want) if found.before != Some(want) => {
                    match first(mixer::endpoint_agc(Some(&name), Some(want))) {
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
            let label = capture::choices(&self.bench.recording.devices)
                .into_iter()
                .find(|c| Some(&c.id) == self.bench.recording.device.as_ref())
                .map(|c| c.label);
            let read = |list: Result<Vec<mixer::UsbAgc>, String>| {
                usb_agc_for(list.ok()?, label.as_deref())
            };
            let found = read(mixer::usb_agc(None))?;
            let now = found.before;
            return Some(match set {
                // Over USB the request reaches every USB microphone's
                // switch, so it goes only when this input's needs it.
                Some(want) if now != Some(want) => match read(mixer::usb_agc(Some(want))) {
                    Some(mixer::UsbAgc { error: Some(e), .. }) => Err(e),
                    Some(mixer::UsbAgc { after: Some(v), .. }) => Ok(v),
                    _ => Err("the microphone didn't say whether it changed".into()),
                },
                _ => now.ok_or_else(|| {
                    found
                        .error
                        .unwrap_or_else(|| "the microphone didn't answer".into())
                }),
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
        let want = self.agc_on.contains(&self.agc_key());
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
                        let r = percent_slider(ui, &mut pct, w, LEVEL_HINT);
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

    /// The input Reduce USB Whine is kept for (#3015): the open input's
    /// endpoint id, else the one picked in the menu, else the system
    /// default's own, so the choice follows the device itself.
    pub(super) fn whine_key(&self) -> String {
        let rec = &self.bench.recording;
        rec.capture
            .as_ref()
            .and_then(|c| c.device_id.clone())
            .or_else(|| rec.device.clone())
            .or_else(|| {
                (rec.devices.iter())
                    .find(|d| d.is_default)
                    .map(|d| d.id.clone())
            })
            .unwrap_or_else(|| "default".into())
    }

    /// Whether the input is set to Reduce USB Whine.
    pub(super) fn whine_wanted(&self) -> bool {
        self.usb_whine_on.contains(&self.whine_key())
    }

    /// Hear the open input through the USB whine filter where it is set
    /// to: at once, faded, whatever the take's readings use.
    pub(super) fn apply_whine_to_hearing(&self) {
        if let Some(c) = &self.bench.recording.capture {
            c.set_usb_whine(self.whine_wanted());
        }
    }

    /// The Reduce USB Whine switch, kept for the input ([`Self::whine_key`]).
    fn whine_control(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let key = self.whine_key();
        let mut on = self.usb_whine_on.contains(&key);
        let r = theme::switch(ui, &mut on).on_hover_text(WHINE_HINT);
        if r.changed() {
            self.usb_whine_on.retain(|k| k != &key);
            if on {
                self.usb_whine_on.push(key);
            }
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
        let key = self.agc_key();
        let mut on = self.agc_on.contains(&key);
        if theme::switch(ui, &mut on).on_hover_text(AGC_HINT).changed() {
            self.agc_on.retain(|k| k != &key);
            if on {
                self.agc_on.push(key);
            }
            self.apply_agc();
        }
        true
    }

    /// What the microphone says of its automatic gain, where it isn't
    /// what was asked.
    pub(super) fn agc_message(&self) -> Option<String> {
        let now = self.bench.recording.meter.agc_read?;
        let on = self.agc_on.contains(&self.agc_key());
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
            self.meter(ui, (w - 72.0).max(60.0), 8.0)
                .on_hover_text(PEAK_HINT);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 18.0), egui::Sense::hover());
            ui.painter().text(
                rect.right_center(),
                egui::Align2::RIGHT_CENTER,
                self.peak_words(),
                egui::FontId::proportional(13.0),
                pal.text_secondary,
            );
        });
    }

    /// The latest peak, "−11 dBFS", or a dash while nothing is heard.
    fn peak_words(&self) -> String {
        if self.running() {
            let peak = self.bench.recording.meter.level.peak_dbfs.max(-99.0);
            true_minus(&format!("{peak:.0} dBFS"))
        } else {
            "–".into()
        }
    }

    /// The Settings window, when open, over everything else. Manage
    /// Calibres… opens it at Calibres.
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.cal.manager_open) {
            self.open_settings(Tab::Calibres);
            self.cal.apply_rate_preset();
        }
        self.poll_library_move(ctx);
        let Some(mut tab) = self.settings_tab else {
            return;
        };
        let screen = ctx.content_rect();
        let size = Vec2::new(
            (screen.width() - 24.0).clamp(320.0, 1100.0),
            (screen.height() - 64.0).clamp(240.0, SETTINGS_MAX_H),
        );
        let mut done = false;
        let modal = theme::sheet(egui::Id::new("settings")).show(ctx, |ui| {
            ui.set_width(size.x);
            ui.set_height(size.y);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Settings").strong().size(16.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(theme::primary(ui, "Done"))
                        .on_hover_text("Close Settings")
                        .clicked()
                    {
                        done = true;
                    }
                });
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                let h = ui.available_height();
                let down = egui::Layout::top_down(egui::Align::Min);
                let side = settings_window::sidebar_w(ui, SETTINGS_SIDEBAR_W);
                ui.allocate_ui_with_layout(Vec2::new(side, h), down, |ui| {
                    ui.set_min_size(Vec2::new(side, h));
                    settings_window::sidebar(ui, &mut tab);
                });
                ui.separator();
                let rest = Vec2::new(ui.available_width(), h);
                ui.allocate_ui_with_layout(rest, down, |ui| {
                    ui.set_min_size(rest);
                    self.settings_category(ui, tab);
                });
            });
        });
        self.settings_last = tab;
        self.settings_tab = (!done && !modal.should_close()).then_some(tab);
        self.forget_dialog(ctx);
        self.library_move_dialog(ctx);
    }

    /// The category picked in Settings, under its name.
    fn settings_category(&mut self, ui: &mut egui::Ui, tab: Tab) {
        let name = settings_window::TABS
            .iter()
            .find(|t| t.0 == tab)
            .map_or("", |t| t.2);
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).strong().size(16.0));
            match tab {
                Tab::Microphone => {
                    theme::help(ui, "Microphone", help::MICROPHONE);
                }
                Tab::QuartzCorrection => {
                    theme::help(ui, "Quartz Correction", settings_window::QUARTZ_HELP);
                }
                Tab::WatchesFolder => {
                    theme::help(ui, "Watches Folder", settings_window::LIBRARY_HELP);
                }
                Tab::Calibres => {
                    // New Custom Calibre…, the page's one action, is at the
                    // right of the search over the table.
                    theme::help(ui, "Calibres", calibre_ui::MANAGE_HELP);
                }
                Tab::General => {}
            }
        });
        ui.add_space(6.0);
        match tab {
            Tab::General => settings_page(ui, "general settings", |ui| {
                self.general_settings(ui);
            }),
            Tab::Microphone => settings_page(ui, "microphone settings", |ui| {
                self.microphone_page(ui);
            }),
            Tab::QuartzCorrection => settings_page(ui, "quartz correction settings", |ui| {
                let listening = self.listening_kept();
                let names = self.kept_row_names();
                let timing = self.clock_timing();
                match settings_window::quartz_section(
                    ui,
                    &self.kept_clocks,
                    &names,
                    listening.as_ref(),
                    timing.as_ref(),
                ) {
                    Some(settings_window::QuartzAct::Forget(kept)) => {
                        self.forget_ask = Some(kept);
                    }
                    Some(settings_window::QuartzAct::Keep) => {
                        self.keep_clock();
                        self.kept_clocks = clockstore::ClockStore::load();
                    }
                    None => {}
                }
            }),
            Tab::WatchesFolder => settings_page(ui, "watches folder settings", |ui| {
                let root = self.library_root();
                let refused = self.move_refusal();
                let act = settings_window::library_section(
                    ui,
                    root.as_deref(),
                    &self.library,
                    self.bench
                        .keeping
                        .library_moving
                        .as_ref()
                        .map(|(to, _)| to.as_path()),
                    self.library_dir.is_some(),
                    self.take_writing().as_deref(),
                    refused,
                );
                if let Some(act) = act {
                    self.library_action(act);
                }
            }),
            Tab::Calibres => {
                let current = self.bench.take.calibre.clone();
                let out = self.cal.contents(ui, &current, env!("CARGO_PKG_VERSION"));
                let name = out.name.clone();
                self.calibre_changed(&name, out.change);
            }
        }
    }

    /// Settings > Microphone's groups: the microphone, its level, then
    /// Hearing (#2236). Quartz Correction is a page of its own (#2965).
    pub(super) fn microphone_page(&mut self, ui: &mut egui::Ui) {
        self.refresh_gain();
        let input_fault = self.bench.recording.input_fault.clone();
        let opening = self.opening_input();
        theme::group(ui, "Microphone", None, |g| {
            let hint = "The microphone to listen to. Show Every Input lists every device the \
                        system offers.";
            // The menu on its own line, the group's width, whatever the
            // device: a long name moves nothing.
            // An earlier failure isn't this opening's (#2733).
            let caption = match &input_fault {
                _ if opening => theme::Caption::Text(recording::opening::OPENING_TEXT),
                Some(f) => theme::Caption::Alert(theme::Alert::Warning, f),
                None => theme::Caption::Text("The input the watch sits on."),
            };
            g.row_under("Microphone", caption, hint, |ui| {
                self.input_menu(ui, ui.available_width(), true);
            });
            g.row(
                "Reduce USB Whine",
                theme::Caption::Text(WHINE_WORDS),
                WHINE_HINT,
                |ui| self.whine_control(ui),
            );
            let hint = "List every device the system offers in the microphone menu, with its id";
            g.row(
                "Show Every Input",
                theme::Caption::Text("Lists every device the system offers, with its id."),
                hint,
                |ui| theme::switch(ui, &mut self.bench.recording.all_inputs).on_hover_text(hint),
            );
        });
        let gain_error = self.bench.recording.meter.gain_error.clone();
        let agc = self.agc_message();
        let clipping = self.running() && self.clipping();
        theme::group(ui, "Level", None, |g| {
            g.row(
                "Input Level",
                match &gain_error {
                    Some(e) => theme::Caption::Alert(theme::Alert::Bad, e),
                    None => theme::Caption::Text("Set it so the peaks sit in the shaded band."),
                },
                LEVEL_HINT,
                |ui| {
                    self.level_control(ui, 240.0);
                },
            );
            if self.bench.recording.meter.agc_read.is_some() {
                g.row(
                    "Automatic Gain",
                    theme::Caption::Alert(
                        theme::Alert::Warning,
                        agc.as_deref().unwrap_or(AGC_WARNING),
                    ),
                    AGC_HINT,
                    |ui| {
                        self.agc_control(ui);
                    },
                );
            }
            g.row(
                "Peak",
                if clipping {
                    theme::Caption::Alert(theme::Alert::Warning, CLIPPING_WORDS)
                } else {
                    theme::Caption::Text(BAND_WORDS)
                },
                PEAK_HINT,
                |ui| {
                    self.peak_control(ui, 240.0);
                },
            );
        });
        self.hearing_group(ui);
    }

    /// Settings > Microphone > Hearing (Hugh on #2236): the output the
    /// microphone is heard on, and how loud. The Listen card's headphones
    /// icon switches it.
    pub(super) fn hearing_group(&mut self, ui: &mut egui::Ui) {
        let hearing = &mut self.bench.recording.hearing;
        hearing.list_outputs(false);
        theme::group(ui, "Hearing", None, |g| {
            g.row_under(
                "Output",
                theme::Caption::Text(SPEAKERS_WORDS),
                OUTPUT_HINT,
                |ui| {
                    output_menu(ui, hearing, ui.available_width());
                },
            );
            g.row(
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

    /// Settings › General › Position Names (#1994): which of four
    /// conventions names the positions on screen and in reports. Saved
    /// takes keep their stable codes whichever is chosen.
    fn position_names_row(&mut self, ui: &mut egui::Ui) {
        use super::position::Names;
        let hints: Vec<String> = Names::ALL
            .iter()
            .map(|n| format!("{}.", n.example()))
            .collect();
        let choices: Vec<(Names, &str, &str)> = Names::ALL
            .iter()
            .zip(&hints)
            .map(|(n, h)| (*n, n.title(), h.as_str()))
            .collect();
        let caption = format!(
            "{}. Saved takes keep the same codes whichever is chosen.",
            self.position_names.example()
        );
        let hint = "How positions are named on the card, in the tables, charts and strip, \
                    and in reports. Every name is still understood when typed, and a \
                    position's hover gives its other names.";
        theme::group(ui, "Positions", None, |g| {
            g.row(
                "Position Names",
                theme::Caption::Text(&caption),
                hint,
                |ui| {
                    theme::segmented(ui, &mut self.position_names, &choices);
                },
            );
        });
        super::position::set_names(ui.ctx(), self.position_names);
    }

    /// Settings' General section: how the app looks, listening, and
    /// whether it asks about updates, as grouped rows.
    pub(super) fn general_settings(&mut self, ui: &mut egui::Ui) {
        let mut t = ui.ctx().options(|o| o.theme_preference);
        theme::group(ui, "Appearance", None, |g| {
            g.row(
                "Appearance",
                theme::Caption::Text("Auto follows the system's light or dark mode."),
                "How the app looks: light, dark, or as the system is set",
                |ui| {
                    theme::segmented(
                        ui,
                        &mut t,
                        &[
                            (
                                egui::ThemePreference::System,
                                "Auto",
                                "Follow the system's light or dark setting",
                            ),
                            (egui::ThemePreference::Light, "Light", "Always light"),
                            (egui::ThemePreference::Dark, "Dark", "Always dark"),
                        ],
                    );
                },
            );
        });
        if t != ui.ctx().options(|o| o.theme_preference) {
            ui.ctx().set_theme(t);
            self.theme = t;
        }
        self.position_names_row(ui);
        let awake = self.awake_words();
        theme::group(ui, "Listening", None, |g| {
            let hint = "Start listening to the microphone as soon as the app opens, for the \
                        watch on the stand. Off, Listen on the Listen card starts it.";
            g.row(
                "Listen When the App Opens",
                theme::Caption::Text("Off: press Listen on the Listen card to start."),
                hint,
                |ui| theme::switch(ui, &mut self.listen_at_open).on_hover_text(hint),
            );
            let mut hint = "While listening, stop the computer going to sleep on its own, so \
                            a long take isn't cut short. The screen can still lock and switch \
                            off."
                .to_string();
            if let Some((_, said)) = &awake {
                hint = format!("{hint}\n\n{said}");
            }
            let hint = hint.as_str();
            g.row(
                "Keep Awake",
                match &awake {
                    Some((w, _)) => theme::Caption::Alert(theme::Alert::Warning, w),
                    None if self.keep_awake => theme::Caption::Text(
                        "While listening, the computer doesn't sleep on its own. The screen \
                         can still lock.",
                    ),
                    None => theme::Caption::Text(
                        "Off: the computer can sleep while listening, except in a Power \
                         Reserve Test.",
                    ),
                },
                hint,
                |ui| theme::switch(ui, &mut self.keep_awake).on_hover_text(hint),
            );
            self.no_beat_row(g);
        });
        theme::group(ui, "After Saving", None, |g| {
            let hint = "A command of your own, run each time a take is saved with listening \
                        stopped: for another program that keeps your takes, such as a \
                        shop's records. The take's folder is added as its last argument and \
                        is in TIMEGRAPHER_TAKE. What it exits with, a failure included, \
                        goes only to the app's log. Empty runs nothing.";
            g.row_under(
                "Run After Saving a Take",
                theme::Caption::Text("The take's folder is added as the last argument."),
                hint,
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.after_save_command)
                            .hint_text("No command")
                            .desired_width(f32::INFINITY),
                    )
                    .on_hover_text(hint)
                },
            );
        });
        theme::group(ui, "Updates", None, |g| {
            let hint =
                "Ask GitHub whether a newer Open Timegrapher is published each time the app \
                        starts, and say so if there is. It sends no account or identifier, and \
                        nothing installs itself. Help > Check for Updates… asks now.";
            g.row(
                "Check for Updates at Start",
                theme::Caption::Text(
                    "Asks GitHub once per start. Sends no account or identifier; installs \
                     nothing.",
                ),
                hint,
                |ui| theme::switch(ui, &mut self.check_at_start).on_hover_text(hint),
            );
        });
    }

    /// Settings > General > Listening > Stop With No Beat (#1934): its
    /// switch, then its minutes box, dimmed while the switch is off.
    fn no_beat_row(&mut self, g: &mut theme::Group<'_>) {
        let (hint, caption) = no_beat_words(self.no_beat_stop, self.no_beat_stop_min);
        let hint = hint.as_str();
        g.row(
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

    /// The input listening, with the clock kept for it in the list as
    /// last read ([`clockstore::ClockStore::for_input`]).
    pub(super) fn listening_kept(&self) -> Option<settings_window::Listening> {
        let input = self.bench.recording.clock_track.as_ref()?.input();
        let kept = match &self.kept_clocks {
            Ok(s) => s.for_input(&input, self.has_twin(&input)),
            Err(_) => clockstore::Kept::None,
        };
        Some(settings_window::Listening {
            kept: kept.clock().cloned(),
            ambiguous: kept == clockstore::Kept::Ambiguous,
            input,
        })
    }

    /// How Quartz Correction names each kept clock, in the list's order:
    /// where kept clocks share a name, as the microphone menu names its
    /// input when that is listed and its label is the menu's only one,
    /// else by its id or "(by name)" ([`clockstore::ClockStore::label`]).
    pub(super) fn kept_row_names(&self) -> Vec<String> {
        let Ok(store) = &self.kept_clocks else {
            return Vec::new();
        };
        let menu = capture::choices(&self.bench.recording.devices);
        let named = |label: &str| menu.iter().filter(|m| m.label == label).count() == 1;
        let row = |c: &clockstore::DeviceClock| {
            let label = store.label(c);
            let listed =
                c.id.as_ref()
                    .and_then(|id| menu.iter().find(|m| &m.id == id));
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
                // The microphone session in hand, listening or stopped,
                // loses its True Clock too.
                if self
                    .bench
                    .recording
                    .clock
                    .as_ref()
                    .is_some_and(|c| c.input() == kept.input())
                {
                    self.put_input_clock(None);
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

    /// Act on what was changed for the calibre `name`: only this watch's
    /// calibre moves anything outside the list.
    fn calibre_changed(&mut self, name: &str, change: calibre_ui::Change) {
        if name.is_empty() || name != self.bench.take.calibre {
            return;
        }
        if let Some(n) = change.renamed {
            self.put_calibre(n.clone());
            self.cal.recent.retain(|r| r != name);
            self.cal.remember(&n);
        }
        if change.deleted {
            self.cal.recent.retain(|r| r != name);
            self.set_calibre(String::new());
        }
        if let Some(l) = change.lift {
            self.set_lift(l);
            self.bench.take.lift_context = (l, true);
        }
        // The calibre's wheels changed: the steadiness tests name them
        // afresh.
        if change.wheels {
            self.bench.take.rev.settings += 1;
        }
    }

    /// How core reads a take opened with session file `m`: at the beat
    /// rate and lift angle on show (the session file's, or what Read Again
    /// was asked for), whether that lift is known, and the escape teeth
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
        let calibre = self
            .cal
            .find(&self.bench.take.calibre)
            .and_then(|e| e.escapement())
            .and_then(|x| x.read_for());
        timegrapher_core::escapement::Escapement::setting(self.bench.take.escapement_set, calibre)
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
        }
    }

    pub(super) fn set_lift(&mut self, lift: f64) {
        self.put_lift(lift);
        if let Some(l) = self.bench.recording.live.as_mut() {
            l.set_lift(lift);
        }
        // Changed by hand: the charts and the guided test follow at once.
        self.refresh_trend();
        self.reread_guided();
        self.note_settings();
    }

    pub(super) fn put_lift(&mut self, lift: f64) {
        if lift != self.bench.take.lift_deg {
            self.bench.take.lift_deg = lift;
            self.bench.take.rev.settings += 1;
        }
    }

    pub(super) fn put_calibre(&mut self, name: String) {
        if name != self.bench.take.calibre {
            self.bench.take.calibre = name;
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
        if self.session.recording_fault().is_some() {
            return;
        }
        // The watch settings only; `set_info` keeps the device's.
        let info = self.info("", 0, 0);
        // Kept in memory and written next time if this write fails; the
        // last good session.json stays as it was (#1639).
        let written = self.session.recorder.as_mut().map(|r| r.set_info(info));
        if let Some(Err(e)) = written {
            self.session_write_failed(&e);
        }
    }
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

/// Settings > Microphone > Hearing's Output caption, and the warning in
/// the headphones icon's hover (Hugh on #2236).
pub(super) const WHINE_WORDS: &str =
    "Headphones hear the reduction once Listen finds the whine. Readings use it from the next Listen.";
const WHINE_HINT: &str = "Reduces steady high-pitched noise from some USB watch stands";
const SPEAKERS_WORDS: &str = "Speakers near the microphone are heard too: use headphones.";
const OUTPUT_HINT: &str = "Where you hear the microphone";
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

/// A slider from 0 to 100% on whole steps, in a row `w` wide with room
/// for its value beside it: Input Level's and Volume's.
fn percent_slider<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    pct: &mut N,
    w: f32,
    hint: &str,
) -> egui::Response {
    ui.spacing_mut().slider_width = (w - 64.0).max(60.0);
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
    if percent_slider(ui, &mut pct, w, VOLUME_HINT).changed() {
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
            "Listening stops by itself {} min after the last beat heard, never before the \
             first.",
            power_reserve::no_beat_stop_min(min)
        )
    } else {
        "Off: listening goes on until you press Stop.".to_string()
    };
    (hint, caption)
}
