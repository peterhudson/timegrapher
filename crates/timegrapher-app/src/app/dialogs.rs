//! The dialogs and notices: confirmations, the setup sheet, keeping a test, what Open asks, and the update, kept, crash and error notices.

use super::*;

pub(super) enum UpdateDialog {
    Checking,
    Message(String),
    Available,
}

/// Why a take just stopped has no run to save yet.
pub(super) const RUN_WAITS: &str = "The take is being read again at its new beat rate.";
/// Quit's button that lets go of what isn't saved.
pub(super) const QUIT_UNSAVED: &str = "Quit Without Saving";
/// As [`RUN_WAITS`], where another beat rate, set since and not saved, is let go.
const SAVED_RUN_WAITS: &str = "The take is being read again at the beat rate it was saved with.";

impl TimegrapherApp {
    /// The question before throwing away unsaved sound.
    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(what) = self.confirm.clone() else {
            self.bench.keeping.no_wait = false;
            self.back_to_picked_rate();
            return self.closing_dialog(ctx);
        };
        if what == Confirm::QuitNotes {
            return self.quit_notes_dialog(ctx);
        }
        // A save is being written (its Save… started it, or one before):
        // wait for it. Once nothing is left unsaved, carry on; otherwise
        // (it failed, and the status bar says why, or there is sound since)
        // ask as before.
        if self.confirm_waits(ctx) {
            return;
        }
        // Let go already, but for the run just waited for (#4498).
        let let_go = self.bench.keeping.let_go_bph.is_some();
        self.back_to_picked_rate();
        if let_go || !self.confirm_asks(&what) {
            self.confirm = None;
            return self.confirmed(what, ctx);
        }
        if let Confirm::CloseToListen(watch) = what {
            return self.close_to_listen_dialog(ctx, watch);
        }
        // With a change to save, that is asked first, the plan named with it.
        let plan = self.plan_running() && !self.line_pick_asks();
        if what == Confirm::CloseBench && (self.running() || plan) {
            return self.close_bench_dialog(ctx);
        }
        let mut choice = None;
        let metadata = self.metadata_unsaved();
        let masks = self.marks_unsaved();
        let fault = self
            .bench
            .session
            .recording_fault()
            .map(|f| f.description());
        // With the files at fault, or a note and no take, there is nothing
        // to save: carrying on is the default.
        let can_save = fault.is_none() && !self.note_alone();
        theme::sheet(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(360.0);
            let (title, text) = self.confirm_says(&what, fault.as_deref(), masks, metadata);
            ui.label(RichText::new(title).font(theme::semibold(15.0)));
            ui.add_space(4.0);
            ui.label(text);
            ui.add_space(8.0);
            {
                let save = self.save_button(masks);
                let go = self.let_go_button(&what, fault.is_some());
                let buttons: Vec<DialogButton> = if can_save {
                    vec![
                        DialogButton::new(Role::Default, save, ""),
                        DialogButton::new(Role::Destructive, go, ""),
                        DialogButton::new(Role::Cancel, "Cancel", ""),
                    ]
                } else {
                    vec![
                        DialogButton::new(Role::Default, go, ""),
                        DialogButton::new(Role::Cancel, "Cancel", ""),
                    ]
                };
                let skip = usize::from(!can_save);
                choice = theme::dialog_buttons(ui, &buttons).map(|i| i + skip);
            }
        });
        if choice == Some(0) && self.note_failed() {
            self.note_write_now();
        }
        match choice {
            Some(0) if !self.confirm_asks(&what) => {}
            Some(0) if !self.take_unsaved() && self.note_failed() => return,
            Some(0) if masks => {
                self.save_marks();
                if self.confirm_asks(&what) {
                    return; // saving failed
                }
            }
            Some(0) => {
                // Saved before: the rest goes to the same copy. A run that
                // keeps no sound is saved by ending it.
                if !self.kept_run_ends() {
                    self.save_again();
                }
                self.wait_for_kept();
                if self.bench.keeping.saving.is_some() {
                    return; // asked again, or carried on, once it is written
                }
                // The same question as above: a Quick Listen's sound waits
                // for the folder picked, rather than going before it shows.
                if self.confirm_asks(&what) {
                    return; // the folder dialog is open or was cancelled, or saving failed
                }
            }
            Some(1) => {
                self.may_let_go();
                if self.back_to_saved_rate() {
                    return; // carried on once its run is saved
                }
            }
            Some(_) => {
                self.confirm = None;
                self.station_removing = None;
                self.bench.test.guided_after_ask = None;
                return;
            }
            None => return,
        }
        self.confirm = None;
        self.confirmed(what, ctx);
    }

    /// The question's button that carries on without saving.
    fn let_go_button(&self, what: &Confirm, fault: bool) -> &'static str {
        match (fault, what) {
            (true, Confirm::Quit) => "Leave Files and Quit",
            (true, _) => "Leave Files and Continue",
            (
                false,
                Confirm::NewSession
                | Confirm::NewTake(_)
                | Confirm::PageTake(..)
                | Confirm::ReserveStart
                | Confirm::PickWatch(_)
                | Confirm::Open { .. }
                | Confirm::Microphone
                | Confirm::QuickListen
                | Confirm::CloseToListen(_),
            ) => "Don't Save",
            (false, Confirm::CloseBench) if !self.bench.take_only => REMOVE_UNSAVED.1,
            (false, Confirm::CloseBench) => "Close Without Saving",
            (false, Confirm::Quit | Confirm::QuitNotes) => QUIT_UNSAVED,
        }
    }

    /// The question's first button: "Save…" where it may ask for a folder.
    fn save_button(&self, masks: bool) -> &'static str {
        match masks || self.kept_running() || self.kept_waits() || self.note_failed() {
            true => "Save",
            false => "Save…",
        }
    }

    /// Whether `what` still asks before throwing away unsaved sound: one
    /// rule for showing the question and for carrying on after Save….
    pub(super) fn confirm_asks(&self, what: &Confirm) -> bool {
        match what {
            Confirm::PickWatch(_) | Confirm::ReserveStart | Confirm::PageTake(..) => {
                self.line_pick_asks()
            }
            Confirm::NewTake(kind) => self.new_take_asks(*kind),
            Confirm::CloseToListen(_) => self.listen_closes_opened(),
            Confirm::CloseBench => self.close_asks(),
            Confirm::Open { .. } | Confirm::Quit => {
                self.needs_save_confirmation() || self.note_alone()
            }
            _ => self.needs_save_confirmation(),
        }
    }

    /// The question's title and words. Remove Station has its own title
    /// while it closes the station's tab (Hugh 198), and names the station
    /// for a stopped Quick Listen, which goes with it (Hugh 211 on #3624).
    pub(super) fn confirm_says(
        &self,
        what: &Confirm,
        fault: Option<&str>,
        masks: bool,
        metadata: bool,
    ) -> (String, String) {
        let text = || {
            let note = self.note_lost_text().filter(|_| fault.is_none());
            let sound = self.take_unsaved() || self.unsaved_s() > 0.0;
            match (note, sound && !self.saves_as_it_stops()) {
                (Some(note), false) => note,
                (Some(note), true) => {
                    format!("{} {note}", self.confirm_text(fault, masks, metadata))
                }
                (None, _) => self.confirm_text(fault, masks, metadata),
            }
        };
        // The recording failed with its take saved, but for the seconds let
        // go unasked: there is nothing left to save, and the title doesn't
        // say so (#3868).
        let kept = (self.bench.session.recording_fault()).is_some_and(|f| f.saved.is_some())
            && !self.more_than_seconds_unsaved();
        let title = |t: &str| match kept {
            true => t.replace(" without saving", ""),
            false => t.to_string(),
        };
        // A take tab's × keeps the close words. Only Remove Station
        // closes a station's tab.
        if *what != Confirm::CloseBench || self.bench.take_only {
            return (title(confirm_title(what)), text());
        }
        match self.station_removing.and_then(|i| self.stations.get(i)) {
            Some(s) if fault.is_none() && !masks && self.quick_unsaved() => (
                REMOVE_QUICK_TITLE.to_string(),
                format!(
                    "{}'s Quick Listen of {} hasn't been saved and will be thrown away.",
                    s.name,
                    length_text(self.unsaved_s())
                ),
            ),
            _ => (title(REMOVE_UNSAVED.0), text() + self.remove_ends_plan()),
        }
    }

    /// What the question before throwing away unsaved sound says will be
    /// lost: the files' fault, the unsaved masks, or the sound and settings.
    pub(super) fn confirm_text(&self, fault: Option<&str>, masks: bool, metadata: bool) -> String {
        let unsaved = length_text(self.unsaved_s());
        let what = self.holds_word();
        // Quit's says first why the last save failed (#4660).
        let said = self.bench.keeping.save_said.as_ref();
        let why = said.filter(|_| self.confirm == Some(Confirm::Quit));
        let why = why.map_or_else(String::new, |(_, why)| {
            let why = plain_error(why);
            format!("The save failed: {}. ", why.trim_end_matches('.'))
        });
        let test = self.bench.test.guided.is_some() || self.bench.test.reserve.is_some();
        let into_unsorted = self.unsaved_held()
            && self.open_watch().is_none()
            && !test
            && self.watch_takes_dir().is_some();
        if let Some(fault) = fault {
            fault.to_string()
        } else if let Some(left) = self.rest_left_text() {
            left
        } else if masks {
            "Changes to the masked stretches or positions haven't been saved to the \
             recording's session file and will be thrown away."
                .to_string()
        } else if self.kept_waits() {
            format!("This test's {unsaved} of analysis hasn't been saved and will be thrown away.")
        } else if metadata && self.unsaved_s() <= 0.0 {
            format!("{why}Changes to this session's settings or position history haven't been saved and will be thrown away.")
        } else if metadata {
            format!("{why}This session's {unsaved} of {what} and changes to its settings or position history haven't been saved and will be thrown away.")
        } else if into_unsorted {
            format!(
                "{why}This Quick Listen's {unsaved} of sound hasn't been saved. Save… keeps it in \
                 Unsorted Takes; otherwise it is thrown away."
            )
        } else {
            format!("{why}This session's {unsaved} of {what} hasn't been saved and will be thrown away.")
        }
    }

    /// Listen over a recording opened with nothing unsaved: it closes,
    /// unchanged, once Close and Listen is pressed (#2108). `watch`: a
    /// take of the watch picked follows, else a Quick Listen.
    fn close_to_listen_dialog(&mut self, ctx: &egui::Context, watch: bool) {
        let mut choice = None;
        let text = self.close_to_listen_text(watch);
        theme::sheet(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(
                RichText::new(confirm_title(&Confirm::CloseToListen(watch)))
                    .font(theme::semibold(15.0)),
            );
            ui.add_space(4.0);
            ui.label(text);
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, "Close and Listen", ""),
                    DialogButton::new(Role::Cancel, "Cancel", ""),
                ],
            );
        });
        match choice {
            Some(0) => {
                self.confirm = None;
                self.confirmed(Confirm::CloseToListen(watch), ctx);
            }
            Some(_) => self.confirm = None,
            None => {}
        }
    }

    /// Remove Station on a station whose tab is recording (#3259): Stop
    /// and Remove stops it as quitting would, keeping a take recording
    /// into its folder and offering sound not yet kept back at the next
    /// start, then the tab and the station go. A take's own tab never
    /// records, so only Remove Station asks this.
    fn close_bench_dialog(&mut self, ctx: &egui::Context) {
        let mut choice = None;
        let text = self.close_bench_text();
        let title = match self.running() {
            true => CLOSE_BENCH_TITLE,
            false => REMOVE_PLAN_TITLE,
        };
        theme::sheet(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(title).font(theme::semibold(15.0)));
            ui.add_space(4.0);
            ui.label(text);
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Destructive, STOP_AND_REMOVE, ""),
                    DialogButton::new(Role::Cancel, "Cancel", ""),
                ],
            );
        });
        match choice {
            Some(0) => {
                self.confirm = None;
                self.close_bench_now(false);
            }
            Some(_) => {
                self.confirm = None;
                self.station_removing = None;
            }
            None => {}
        }
    }

    /// What the question before Remove Station closes a listening
    /// station's tab says: what Stop and Remove does with its sound, by [`Self::bench_exit`]'s own
    /// rule ([`Self::exit_keeps`]).
    pub(super) fn close_bench_text(&self) -> String {
        let name = self.tab_name(self.shown_at);
        let unsaved = length_text(self.unsaved_s());
        let kept = if self.kept_running() {
            let place = (self.open_watch()).map_or("Unsorted Takes", |e| e.watch.name.as_str());
            format!(" Its Power Reserve Test ends, and its analysis is kept in {place}.")
        } else if self.streams() && self.take_lags() {
            TAKE_NOT_SAVING.to_string()
        } else if self.streams() {
            " The take keeps all it has recorded.".to_string()
        } else if self.quick_unsaved() {
            " The Quick Listen sound hasn't been saved and will be thrown away.".to_string()
        } else if let Some(left) = self.rest_left_text() {
            format!(" {left}")
        } else if self.exit_keeps(false) {
            format!(" The {unsaved} of sound not saved is offered again at the next start.")
        } else if self.unsaved_s() > 0.0 {
            format!(" The {unsaved} of sound not saved will be thrown away.")
        } else {
            String::new()
        };
        let plan = self.remove_ends_plan();
        // One kept with sound offered back, or in its take, isn't lost.
        let alone = self.note_lost_text().filter(|_| self.note_alone());
        let plan = alone.map_or(plan.into(), |note| format!("{plan} {note}"));
        match self.plan_running() && !self.running() {
            true => format!("{name} is running a test plan.{plan}"),
            false => {
                format!("{name} is listening. Removing it stops it and closes its tab.{kept}{plan}")
            }
        }
    }

    /// What Remove Station's question adds while a plan runs there.
    fn remove_ends_plan(&self) -> &'static str {
        match self.plan_running() {
            true => REMOVE_ENDS_PLAN,
            false => "",
        }
    }

    /// What the question before Listen closes a recording opened says.
    pub(super) fn close_to_listen_text(&self, watch: bool) -> String {
        let name = self.take_on_show().map_or_else(
            || "The recording".into(),
            |p| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            },
        );
        let next = match self.open_watch().filter(|_| watch) {
            Some(w) => format!("a new take of {}", w.watch.name),
            None => "a Quick Listen".into(),
        };
        format!("“{name}” closes unchanged, and {next} starts on the microphone.")
    }

    /// Whether the question waits before it asks, drawn so: for a save being
    /// written, or for a run still being read again (#4087).
    fn confirm_waits(&mut self, ctx: &egui::Context) -> bool {
        if self.bench.keeping.saving.is_some() {
            self.confirm_saving_dialog(ctx);
        } else if self.saved_run_waits() {
            self.confirm_run_dialog(ctx);
        } else {
            return false;
        }
        true
    }

    /// [`Self::confirm_saving_dialog`], while a saved take's run is read
    /// again at the beat rate set after Stop ([`Self::saved_run_waits`]).
    fn confirm_run_dialog(&mut self, ctx: &egui::Context) {
        let mut choice = None;
        let (waits, stay) = match self.bench.keeping.let_go_bph {
            None => (RUN_WAITS, "Stay here; the read carries on"),
            Some(_) => (SAVED_RUN_WAITS, "Stay here, at the beat rate set since"),
        };
        theme::sheet(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0));
                ui.label(RichText::new("Reading the Run…").font(theme::semibold(15.0)));
            });
            ui.add_space(4.0);
            ui.label(format!("{waits} This carries on once its run is saved."));
            ui.add_space(8.0);
            let buttons = [
                DialogButton::new(
                    Role::Destructive,
                    "Don't Wait",
                    "Go on without this run in its take",
                ),
                DialogButton::new(Role::Cancel, "Cancel", stay),
            ];
            choice = theme::dialog_buttons(ui, &buttons);
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        match choice {
            // The question goes on: to ask about any other change, or by
            // itself.
            Some(0) => self.bench.keeping.no_wait = true,
            Some(_) => {
                self.confirm = None;
                self.station_removing = None;
                self.bench.test.guided_after_ask = None;
            }
            None => {}
        }
    }

    /// Do what the question before throwing away unsaved sound asked about.
    pub(super) fn confirmed(&mut self, what: Confirm, ctx: &egui::Context) {
        match what {
            Confirm::NewSession => self.new_session(),
            Confirm::NewTake(kind) => self.new_take(kind, true),
            Confirm::PageTake(kind, id) => self.page_take(kind, id),
            Confirm::ReserveStart => self.start_reserve_asked(true),
            Confirm::PickWatch(id) => {
                // Not asked while listening since #2107; were it, it stops.
                self.pause();
                self.line_pick(id, true)
            }
            Confirm::Open { path, no_watch } => self.open_recording_as(&path, false, no_watch),
            Confirm::Microphone => self.listen_after_ask(),
            Confirm::QuickListen => self.quick_listen(true),
            // Not asked: what else Listen asks about still is.
            Confirm::CloseToListen(true) => self.new_take(NewTake::Listen, false),
            Confirm::CloseToListen(false) => self.quick_listen(false),
            Confirm::Quit => {
                self.bench.keeping.quit_answered = Some(self.needs_save_confirmation());
                if !self.quit_asks_next() {
                    self.confirmed(Confirm::QuitNotes, ctx);
                }
            }
            Confirm::QuitNotes => {
                self.may_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Confirm::CloseBench => self.close_bench_now(true),
        }
    }

    /// Set Up the Microphone's third step: the input level, automatic
    /// gain where the input has it, and the peak meter against its band.
    fn setup_sheet_level(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        sheet_indent(ui, |ui| {
            sheet_field(ui, "Input Level", LEVEL_HINT, |ui| {
                let w = ui.available_width();
                self.level_control(ui, w);
            });
            if self.bench.recording.meter.agc_read.is_some() {
                sheet_field(ui, "Automatic Gain", AGC_HINT, |ui| {
                    ui.horizontal_top(|ui| {
                        self.agc_control(ui);
                        // Always there, so the switch moves nothing.
                        theme::alert_label(ui, theme::Alert::Warning, AGC_WARNING, true);
                    });
                });
            }
            sheet_field(ui, "Peak", PEAK_HINT, |ui| {
                let w = ui.available_width();
                self.peak_control(ui, w);
            });
            sheet_field(ui, "", PEAK_HINT, |ui| {
                ui.label(
                    RichText::new(BAND_WORDS)
                        .size(12.0)
                        .color(pal.text_secondary),
                );
            });
        });
    }

    /// Whether the window's go button can act: a recording just opened,
    /// or one going into a watch with everything `need` asks given.
    pub(super) fn open_ready(a: &OpenAsk, need: OpenNeed) -> bool {
        let into =
            (a.watch.is_some() && !a.new_watch) || (a.new_watch && !a.new_name.trim().is_empty());
        !a.add
            || (into
                && (!need.bph || a.bph.is_some())
                && (!need.position || a.position.is_some())
                && (!need.started || parse_local_minute(&a.started).is_some()))
    }

    /// The settings couldn't be read as the app opened (#4001): what it
    /// opened on, and where the old file is. A sheet, since listening
    /// clears the status bar's message, and before Set Up the Microphone,
    /// which settings started afresh would ask for.
    pub(super) fn settings_unread_dialog(&mut self, ctx: &egui::Context) {
        let Some(said) = &self.settings_unread else {
            return;
        };
        let mut ok = None;
        theme::sheet(egui::Id::new("settings unread")).show(ctx, |ui| {
            ui.set_width(360.0);
            let title = "Your settings couldn't be read";
            ui.label(RichText::new(title).font(theme::semibold(15.0)));
            ui.add_space(4.0);
            ui.label(said);
            ui.add_space(8.0);
            ok = theme::dialog_buttons(ui, &[DialogButton::new(Role::Default, "OK", "")]);
        });
        if ok.is_some() {
            self.settings_unread = None;
        }
    }

    /// The window Open asks in, while it is open.
    /// Set Up the Microphone, at the first launch: which microphone, and
    /// its level set against the watch on the stand, in three numbered
    /// steps, listening all the while so the meter moves. Done keeps
    /// listening; Not Now stops, and the sheet doesn't come back by itself.
    pub(super) fn setup_sheet_dialog(&mut self, ctx: &egui::Context) {
        // It sets up a station's microphone: not over a take's own tab.
        if !self.setup_sheet
            || self.bench.keeping.open_ask.is_some()
            || self.confirm.is_some()
            || self.settings_unread.is_some()
            || self.mic_refused().is_some()
        {
            return;
        }
        // Listen as soon as the sheet shows, once: a failure says why in
        // its status line, and choosing another microphone tries again.
        if !self.setup_tried && !self.running() {
            self.setup_tried = true;
            self.quick_listen(true);
        }
        self.refresh_gain();
        let before = self.bench.recording.device.clone();
        let (mut done, mut later) = (false, false);
        let modal = theme::sheet(egui::Id::new("set up the microphone")).show(ctx, |ui| {
            ui.set_width(SHEET_W);
            let pal = theme::pal(ui);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new("Set Up the Microphone").font(theme::semibold(16.0)));
            ui.add_space(4.0);
            sheet_step(ui, 1, "Choose the microphone the watch sits on");
            sheet_indent(ui, |ui| {
                // Show Every Input and Rescan are the menu's last items
                // (#3240).
                self.input_menu(ui, ui.available_width(), false);
            });
            ui.add_space(4.0);
            sheet_step(ui, 2, "Put a ticking watch on it");
            sheet_indent(ui, |ui| {
                ui.label(
                    RichText::new("The Peak meter below moves with each tick.")
                        .size(12.0)
                        .color(pal.text_secondary),
                );
            });
            ui.add_space(4.0);
            sheet_step(
                ui,
                3,
                "Set the Input Level so the peaks sit in the shaded band",
            );
            self.setup_sheet_level(ui);
            ui.add_space(4.0);
            self.sheet_status(ui);
            ui.add_space(8.0);
            (done, later) = setup_sheet_buttons(ui);
        });
        // A click outside presses Not Now.
        if modal.should_close() {
            later = true;
        }
        match sheet_pick(
            self.bench.recording.device != before,
            self.running(),
            self.bench.session.mic(),
        ) {
            SheetPick::Keep => {}
            // Another microphone chosen: listen to that one instead.
            SheetPick::Switch => {
                self.stop_listening();
                self.quick_listen(true);
            }
            // The last one failed to open: try the one just chosen, once.
            SheetPick::Try => self.quick_listen(true),
        }
        if done {
            self.setup_sheet = false;
            self.station_mut().mic_set_up = true;
            if !self.running() {
                self.quick_listen(true);
            }
        } else if later {
            self.setup_sheet = false;
            self.station_mut().setup_declined = true;
            self.message_past();
            if self.running() && self.bench.session.mic() {
                self.stop_listening();
            }
        }
    }

    /// The sheet's status line: a failure, the input opening, a warning
    /// such as clipping, the Live dot while listening, or "Not
    /// listening.". A failure is said whole (#2965). Its room is at least
    /// [`SHEET_STATUS_H`] and holds the longest failure the app words
    /// itself, an input busy or missing, so the buttons under it stay put;
    /// a longer reason from the system grows it.
    fn sheet_status(&self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let failure = match self.message_here() {
            Some((m, true)) => Some(m),
            _ => self.bench.recording.meter.gain_error.clone(),
        };
        let listening = self.running() && self.bench.session.mic();
        let w = ui.available_width();
        let font = egui::FontId::proportional(13.0);
        // The failure's width: the status line's, less its icon and the
        // gap after it.
        let text_w = w - 14.0 - 5.0;
        let tall = |t: &str| {
            ui.fonts_mut(|f| f.layout(t.to_string(), font.clone(), pal.text, text_w))
                .size()
                .y
        };
        let h =
            tall(&recording::open_failure_words(recording::UNPLUGGED_REASON)).max(SHEET_STATUS_H);
        ui.allocate_ui_with_layout(
            Vec2::new(w, h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(Vec2::new(w, h));
                if let Some(m) = failure {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                        theme::alert_icon(ui.painter(), rect, theme::Alert::Bad, pal);
                        ui.add(
                            egui::Label::new(RichText::new(m).font(font.clone()).color(pal.text))
                                .wrap(),
                        );
                    });
                } else if self.opening_input() {
                    // The main window's words, not "Not listening." (#2734).
                    ui.label(
                        RichText::new(recording::opening::OPENING_TEXT).color(pal.text_secondary),
                    );
                } else if listening && self.clipping() {
                    theme::alert_label(ui, theme::Alert::Warning, CLIPPING_WORDS, false);
                } else if let Some(m) = self.agc_message() {
                    theme::alert_label(ui, theme::Alert::Warning, &m, false);
                } else if listening {
                    ui.horizontal(|ui| {
                        theme::dot(ui, pal.live);
                        ui.label(
                            RichText::new(format!("Listening to {}.", self.picked_label()))
                                .color(pal.text_secondary),
                        );
                    });
                } else {
                    ui.label(RichText::new("Not listening.").color(pal.text_secondary));
                }
            },
        );
    }

    /// A test that ended with no watch picked: Keep in Unsorted, Keep in a
    /// Watch… or Throw Away.
    pub(super) fn test_keep_dialog(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.bench.test.test_keep else {
            return;
        };
        if self.watches_view.watch_form.is_some() || self.confirm.is_some() {
            return;
        }
        let watches: Vec<(String, String)> = match &self.library {
            Ok(Some(l)) if l.read_only.is_none() => l
                .watches
                .iter()
                .map(|e| (e.watch.id.clone(), e.watch.name.clone()))
                .collect(),
            _ => Vec::new(),
        };
        let name = match kind {
            // A guided test: the Positions Test or the Dynamic Poise Test.
            TestKeep::Positions => self
                .bench
                .test
                .guided
                .as_ref()
                .map_or("Positions Test", |t| t.kind.name()),
            TestKeep::PowerReserve => "Power Reserve Test",
        };
        let mut answer: TestKeepAnswer = None;
        let mut new = false;
        // At the top or foot of the window, whichever is clear of the
        // test's pane, over a light backdrop, so its results stay in view
        // while it asks.
        let id = egui::Id::new("keep the test");
        let pane = self.bench.panes_view.results_rects[match kind {
            TestKeep::Positions => 0,
            TestKeep::PowerReserve => 1,
        }];
        let screen = ctx.content_rect();
        let anchor = match pane {
            Some(r) if r.center().y < screen.center().y => {
                (egui::Align2::CENTER_BOTTOM, [0.0, -48.0])
            }
            _ => (egui::Align2::CENTER_TOP, [0.0, 48.0]),
        };
        let area = egui::Modal::default_area(id).anchor(anchor.0, anchor.1);
        theme::sheet(id)
            .area(area)
            .backdrop_color(egui::Color32::from_black_alpha(40))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                let pal = theme::pal(ui);
                ui.label(RichText::new(format!("Keep This {name}?")).font(theme::semibold(15.0)));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "No watch was picked, so this {name} isn't kept anywhere yet. Unsorted \
                     holds it until you file it under a watch or delete it."
                    ))
                    .color(pal.text_secondary),
                );
                ui.add_space(8.0);
                test_keep_buttons(ui, &watches, &mut answer, &mut new);
                // Return keeps it in Unsorted, the default.
                if answer.is_none()
                    && theme::dialog_keys(ui, &[DialogButton::new(Role::Default, "", "")]).is_some()
                {
                    answer = Some(Some(None));
                }
            });
        if new {
            self.keep_in_new_watch();
            return;
        }
        match answer {
            Some(Some(watch)) => {
                self.bench.test.test_keep = None;
                self.keep_test(kind, watch.as_deref());
            }
            Some(None) => {
                self.bench.test.test_keep = None;
                self.may_let_go();
                self.new_session();
            }
            None => {}
        }
    }

    /// Keep the test's take in the watch `watch`, or in Unsorted with none.
    pub(super) fn keep_test(&mut self, kind: TestKeep, watch: Option<&str>) {
        self.bench.test.test_keep = None;
        match (kind, watch) {
            (TestKeep::Positions, Some(id)) => self.keep_in_watch(id),
            (TestKeep::Positions, None) => {
                self.watches_view.pick(watches_view::Picked::UNSORTED);
                self.save_again();
            }
            (TestKeep::PowerReserve, watch) => {
                self.watches_view.pick(match watch {
                    Some(id) => watches_view::Picked::watch(id.to_string()),
                    None => watches_view::Picked::UNSORTED,
                });
                // The take is named for the watch it goes into.
                if let Some(e) = self.open_watch() {
                    self.bench.take.watch = e.watch.name.clone();
                }
                self.save_reserve();
            }
        }
    }

    pub(super) fn open_ask_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut a) = self.bench.keeping.open_ask.take() else {
            return;
        };
        let watches: Vec<(String, String)> = match &self.library {
            Ok(Some(l)) => l
                .watches
                .iter()
                .map(|e| (e.watch.id.clone(), e.watch.name.clone()))
                .collect(),
            _ => Vec::new(),
        };
        let need = self.open_need(&a);
        let asks = Self::open_asks(&a, need);
        let started = parse_local_minute(&a.started);
        let mut answer = None;
        let modal = theme::sheet(egui::Id::new("open question")).show(ctx, |ui| {
            ui.set_width(440.0);
            let pal = theme::pal(ui);
            let title = if a.keeping {
                format!("Keep \"{}\" in a Watch", file_name(&a.path))
            } else {
                format!("Open \"{}\"", file_name(&a.path))
            };
            ui.label(RichText::new(title).font(theme::semibold(15.0)));
            // Already on show: only keeping it is asked about.
            if !a.keeping {
                theme::segmented(
                    ui,
                    &mut a.add,
                    &[
                        (
                            true,
                            "Add to a Watch",
                            "Copy the recording into one of your watches, where it is kept with \
                         the watch's takes. The original stays where it is.",
                        ),
                        (
                            false,
                            "Just Open It",
                            "Open the recording where it is. It is not added to your watches, \
                         and no watch stays picked: Save, on the Listen card, keeps it in a \
                         watch later.",
                        ),
                    ],
                );
            }
            if a.add {
                open_ask_watch(ui, &mut a, &watches);
                if asks == OpenNeed::default() {
                    ui.label(
                        RichText::new("Its files and the watch say everything a take needs.")
                            .color(pal.text_secondary),
                    );
                } else {
                    ui.label(
                        RichText::new(
                            "Neither its files nor the watch say these, so they are saved \
                             with it:",
                        )
                        .color(pal.text_secondary),
                    );
                }
                open_ask_fields(ui, &mut a, asks, started.is_some());
            }
            if let Some(e) = &a.error {
                theme::alert_label(ui, theme::Alert::Bad, e, false);
            }
            ui.add_space(6.0);
            // A rate still being typed counts, so the button is there for
            // the click that ends the typing.
            let bph = fields::bph_typing(ui.ctx(), OPEN_BPH).unwrap_or(a.bph);
            let ready = Self::open_ready(&OpenAsk { bph, ..a.clone() }, need);
            let go = match (a.keeping, a.add) {
                (true, _) => "Keep",
                (false, true) => "Add and Open",
                (false, false) => "Open",
            };
            let cancel_hint = if a.keeping {
                "Close without keeping it"
            } else {
                "Close without opening anything"
            };
            if let Some(i) = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, go, "")
                        .enabled_unless(ready, "Fill in what is asked for first"),
                    DialogButton::new(Role::Cancel, "Cancel", cancel_hint),
                ],
            ) {
                answer = Some(i == 0);
            }
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer {
            Some(true) => self.answer_open_ask(a, need),
            Some(false) => self.keep_cancelled(),
            None => self.bench.keeping.open_ask = Some(a),
        }
    }

    /// Open `a`'s recording where it is, or add it to its watch first and
    /// open the take it makes there. A failed add leaves the question open,
    /// saying why.
    pub(super) fn answer_open_ask(&mut self, mut a: OpenAsk, need: OpenNeed) {
        if !a.add {
            self.bench.keeping.keep_back = None;
            return self.open_recording_as(&a.path, true, true);
        }
        match self.add_opened(&a, need) {
            Ok((take, id, fill_error)) => {
                self.bench.keeping.keep_back = None;
                self.pick_answered(watches_view::Picked::watch(id));
                match fill_error {
                    Some(e) => self.error(e),
                    None => self.info_msg(format!(
                        "Added \"{}\" to the watch's takes.",
                        file_name(&take)
                    )),
                }
                // Not opened over a plan's step begun since: that goes on
                // (#3642).
                if self.plan_step_under_way().is_none() {
                    self.open_recording(&take, true);
                }
            }
            Err(e) => {
                a.error = Some(e);
                self.bench.keeping.open_ask = Some(a);
            }
        }
    }

    /// Copy `a`'s recording into its watch (a new one made first, when
    /// asked for), with what `need` says is missing written into its
    /// session files. Returns the take, the watch's id, and why what was
    /// missing couldn't be written, when the take is in but that failed.
    fn add_opened(
        &mut self,
        a: &OpenAsk,
        need: OpenNeed,
    ) -> Result<(PathBuf, String, Option<String>), String> {
        let inner = take_folder(&a.path)?;
        let files = recordings_in(&inner)?;
        let started = if need.started {
            Some(recorder::utc(
                parse_local_minute(&a.started)
                    .ok_or("Write when it started as 2026-10-22 14:30.")?,
            ))
        } else {
            None
        };
        let fill = Fill {
            bph: if need.bph { a.bph } else { None },
            lift: need.lift.then_some((a.lift, a.lift_set)),
            position: if need.position { a.position } else { None },
            started_utc: started,
            duration_s: files.iter().filter_map(|f| audio_length(f)).sum(),
        };
        let new = a.new_watch.then(|| watch_of_take(a, &fill, &self.cal));
        let user = self.cal.user.clone();
        let lib = self.library_to_add_to()?;
        let id = if let Some(w) = new {
            lib.add(&w)?;
            w.id
        } else {
            a.watch.clone().ok_or("Choose a watch first.")?
        };
        let added = add_into(lib, a, &id, &inner, &files, &fill, &user);
        // A new watch made for a recording that couldn't be added is taken
        // back, so a second try can use its name (#1275).
        if added.is_err() && a.new_watch {
            let _ = lib.remove_empty(&id);
        }
        added
    }

    pub(super) fn poll_updates(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.bench.recording.check_pending) {
            self.updates.start(ctx, false);
        }
        let message = self.updates.poll();
        if matches!(self.update_dialog, Some(UpdateDialog::Checking)) && !self.updates.checking() {
            self.update_dialog =
                Some(message.map_or(UpdateDialog::Available, UpdateDialog::Message));
        }
    }

    /// A check from Help shows its progress and keeps its answer until closed.
    pub(super) fn show_update_dialog(&mut self, ctx: &egui::Context) {
        if self.update_dialog.is_none() {
            return;
        }
        let modal = theme::sheet(egui::Id::new("check for updates")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.shrink_height_to_current();
            match &self.update_dialog {
                Some(UpdateDialog::Checking) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Checking for Updates…");
                    });
                }
                Some(UpdateDialog::Message(message)) => {
                    ui.label(message);
                }
                Some(UpdateDialog::Available) => {
                    self.update_notice(ui);
                    return self.updates.notice.is_none();
                }
                None => return true,
            }
            ui.add_space(8.0);
            theme::dialog_buttons(ui, &[DialogButton::new(Role::Default, "Close", "")]).is_some()
        });
        if modal.inner || modal.should_close() {
            self.update_dialog = None;
        }
    }

    /// A newer release is published: its version and a button to its page.
    pub(super) fn update_notice(&mut self, ui: &mut egui::Ui) {
        let Some(r) = self.updates.notice.clone() else {
            return;
        };
        let (mut download, mut dismiss) = (false, false);
        notice(
            ui,
            None,
            &format!("Open Timegrapher {} is available", r.version),
            |ui| {
                dismiss = ui
                    .add(egui::Button::new("Dismiss").frame_when_inactive(false))
                    .on_hover_text("Hide this until the app starts again")
                    .clicked();
                download = ui
                    .add(theme::primary(ui, "Download"))
                    .on_hover_text(
                        "Open the release's page in your browser, to download it from. \
                     Nothing installs itself.",
                    )
                    .clicked();
            },
        );
        if download {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(crate::update::page(&r)));
        }
        if download || dismiss {
            self.updates.notice = None;
        }
        ui.add_space(theme::GAP - ui.spacing().item_spacing.y);
    }

    /// Move To… on the unsaved `what` in `dir`, into the folder `parent`
    /// picked; not into the Watches folder while it moves (#2718).
    pub(super) fn move_kept_into(&mut self, dir: &Path, parent: &Path, what: &str) {
        if self.moving_refuses(parent) {
            return;
        }
        match move_kept(dir, parent) {
            Ok(to) => {
                // Moved, it is a take of its own, a copy of none.
                let _ = std::fs::remove_file(to.join(timegrapher_core::recorder::STREAMED_TO));
                self.last_run.kept.retain(|k| k.dir != dir);
                self.info_msg(format!("Moved the unsaved {what} to {}.", to.display()));
            }
            Err(e) => self.error(e),
        }
    }

    /// Sound kept from an earlier session that was never saved: Open,
    /// Move To… or Delete…, one kept recording at a time.
    pub(super) fn kept_notice(&mut self, ui: &mut egui::Ui) {
        let Some(k) = self.last_run.kept.first().cloned() else {
            return;
        };
        if let Some(to) = k.streamed_to.clone().filter(|_| k.take_lacks.is_none()) {
            return self.streamed_notice(ui, &k, &to);
        }
        let (mut open, mut move_to, mut delete, mut later) = (false, false, false, false);
        let what = self.kept_lead(&k) + &k.notice();
        notice(ui, Some(theme::Alert::Warning), &what, |ui| {
            later = ui
                .add(egui::Button::new("Later").frame_when_inactive(false))
                .on_hover_text(LATER_HINT)
                .clicked();
            delete = ui
                .add(egui::Button::new("Delete…"))
                .on_hover_text(format!("Delete this {} for good. It asks first.", k.what()))
                .clicked();
            move_to = ui
                .add(egui::Button::new("Move To…"))
                .on_hover_text(
                    "Move the recording's folder into a folder you pick, to open again \
                     with Open Folder… whenever you like",
                )
                .clicked();
            open = ui
                .add(theme::primary(ui, "Open"))
                .on_hover_text(
                    "Analyse it here. It stays where it is and is offered again next time \
                     until it is moved or deleted.",
                )
                .clicked();
        });
        if open {
            self.open_kept(&k, &k.dir);
        } else if move_to {
            let title = format!("Move the Unsaved {} Into a Folder", k.what_title());
            let d = rfd::FileDialog::new().set_title(title);
            let what = k.what();
            let dir = k.dir.clone();
            self.pick(Picker::one(d, Pick::Folder, move |a, parent| {
                a.move_kept_into(&dir, &parent, what)
            }));
        } else if delete {
            self.last_run.kept_delete_ask = Some(k.dir.clone());
        } else if later {
            self.last_run.kept.remove(0);
        }
    }

    /// Sound kept from a take that was recording into its folder as it
    /// went when the app stopped: the take there holds all of it but its
    /// last few seconds, so this is a copy. Open the take, or delete the
    /// copy.
    fn streamed_notice(&mut self, ui: &mut egui::Ui, k: &KeptSound, to: &Path) {
        let (mut open, mut delete, mut later) = (false, false, false);
        let name = take_name(to);
        let lead = self.kept_lead(k);
        let what = format!(
            "{lead}The recording of \"{name}\" into its folder was cut off: the take \
             there holds all but its last few seconds. A copy with those seconds is \
             kept too, {}. Open the take, or delete the copy?",
            size_text(k.bytes),
        );
        notice(ui, Some(theme::Alert::Warning), &what, |ui| {
            later = ui
                .add(egui::Button::new("Later").frame_when_inactive(false))
                .on_hover_text(LATER_HINT)
                .clicked();
            delete = ui
                .add(egui::Button::new("Delete Copy…"))
                .on_hover_text("Delete the copy for good. It asks first.")
                .clicked();
            open = ui
                .add(theme::primary(ui, "Open Take"))
                .on_hover_text(format!("Open the take in {}", to.display()))
                .clicked();
        });
        // A take being moved is at neither place for a moment: looked at
        // then, it would be called gone.
        if (open || delete) && self.moving_refuses(to) {
            return;
        }
        if open {
            // Gone since: the notice says so now, and offers the sound (#4563).
            if !self.look_at_its_take(&k.dir) {
                self.open_kept(k, to);
            }
        } else if delete {
            self.look_at_its_take(&k.dir);
            self.last_run.kept_delete_ask = Some(k.dir.clone());
        } else if later {
            self.last_run.kept.remove(0);
        }
    }

    /// Delete… on kept sound asks first: it can't be got back.
    pub(super) fn kept_delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.last_run.kept_delete_ask.clone() else {
            return;
        };
        let mut choice = None;
        let modal = theme::sheet(egui::Id::new("delete kept sound")).show(ctx, |ui| {
            ui.set_width(380.0);
            let what = self
                .last_run
                .kept
                .iter()
                .find(|k| k.dir == dir)
                .map_or("sound", KeptSound::what);
            let title = format!("Delete the unsaved {what}?");
            ui.label(RichText::new(title).font(theme::semibold(15.0)));
            ui.add_space(4.0);
            // A copy of a take recording into its folder: the take keeps
            // all but its last few seconds. One rule, the notice's.
            let kept = self.last_run.kept.iter().find(|k| k.dir == dir);
            let copy = kept.is_some_and(|k| k.streamed_to.is_some());
            let lacks = kept.and_then(|k| k.take_lacks.as_ref());
            let partial = kept.is_some_and(|k| k.partial);
            let gone = if let Some(lacks) = lacks {
                format!("Its take {lacks}. This is the only copy of it, so it can't be got back.")
            } else if copy {
                "Its take keeps all of it but the last few seconds, which can't be got back.".into()
            } else if partial {
                "This last part was never saved anywhere else, so it can't be got back.".into()
            } else {
                "It was never saved anywhere else, so it can't be got back.".into()
            };
            // A copy's note is in its take.
            let note = match copy && lacks.is_none() {
                true => String::new(),
                false => notes_pane::deleted_with(&dir),
            };
            ui.label(gone + &note);
            ui.add_space(8.0);
            // Nothing that can't be got back is the default: Return does
            // nothing, and the button that throws it away is far from Cancel.
            if let Some(i) = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Destructive, "Delete", ""),
                    DialogButton::new(Role::Cancel, "Cancel", ""),
                ],
            ) {
                choice = Some(i == 0);
            }
        });
        if let Some(go) = yes_no(choice, &modal) {
            // Said yes to words no longer true: asked again in the true ones,
            // which a double click's second press comes too soon to have read.
            let again = ctx.input(|i| {
                let p = &i.pointer;
                p.button_double_clicked(egui::PointerButton::Primary)
                    || p.button_triple_clicked(egui::PointerButton::Primary)
            });
            if go && (self.look_at_its_take(&dir) || again) {
                return;
            }
            self.last_run.kept_delete_ask = None;
            if go {
                timegrapher_core::recorder::remove_stale_lock(&dir);
                match std::fs::remove_dir_all(&dir) {
                    Ok(()) => self.last_run.kept.retain(|k| k.dir != dir),
                    Err(e) => self.error(format!("Couldn't delete {}: {e}", dir.display())),
                }
            }
        }
    }

    /// After a crash, whether it closed the app or not (#3755): an offer to
    /// report it. The report is a GitHub issue the user opens with the crash
    /// record pasted in; nothing is sent from the app.
    pub(super) fn crash_notice(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.last_run.crash.clone() else {
            return;
        };
        let mut private = timegrapher_core::redact::Redactor::from_env();
        let text = applog::crash_text(&path, &mut private);
        let (mut report, mut show, mut dismiss) = (false, false, false);
        let notice = notice(
            ui,
            Some(theme::Alert::Warning),
            "Part of the app crashed last time. Make a report?",
            |ui| {
                dismiss = ui
                    .add(egui::Button::new("Dismiss").frame_when_inactive(false))
                    .on_hover_text("Don't ask about this crash again")
                    .clicked();
                show = ui
                    .add(egui::Button::new(if self.last_run.crash_shown {
                        "Hide the Record"
                    } else {
                        "Show the Record"
                    }))
                    .on_hover_text("What the app wrote down as it crashed")
                    .clicked();
                report = ui
                    .add(theme::primary(ui, "Make a Report…"))
                    .on_hover_text(
                        "Copy the crash record, without your user and computer names, and open a \
                         new bug report on GitHub to paste it into. Bug reports are public: read \
                         it before you submit it.",
                    )
                    .clicked();
            },
        );
        if self.last_run.crash_shown {
            // Placed under the notice by hand: the pop-over leaves no height
            // there, and egui would start it halfway back up the notice, over
            // its buttons (#3595).
            let below = notice.rect.height() + ui.spacing().item_spacing.y;
            let mut under = notice.rect.translate(Vec2::Y * below);
            under.set_height(200.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(under), |ui| {
                crate::theme::scroll(egui::ScrollArea::vertical())
                    .id_salt("crash-record")
                    .show(ui, |ui| {
                        let text = RichText::new(&text).monospace().small();
                        ui.add(egui::Label::new(text).selectable(true));
                    });
            });
        }
        if show {
            self.last_run.crash_shown = !self.last_run.crash_shown;
        }
        if report {
            ui.ctx().copy_text(text);
            ui.ctx().open_url(egui::OpenUrl::new_tab(BUG_REPORT_URL));
            self.info_msg(
                "The crash record is on the clipboard: paste it into the report that opened \
                 in your browser."
                    .into(),
            );
        }
        if report || dismiss {
            applog::mark_seen(&path);
            self.last_run.crash = None;
            self.last_run.crash_shown = false;
        }
    }

    /// A problem, where it can't be missed, with a way to put it away.
    pub(super) fn error_notice(&mut self, ui: &mut egui::Ui) {
        if self.setup_sheet {
            // The sheet says it.
            return;
        }
        let fault = self
            .bench
            .session
            .recording_fault()
            .map(|f| f.description());
        let m = match (&fault, &self.message_here()) {
            (Some(fault), Some((message, true))) => {
                let fault = plain_error(fault);
                if message.starts_with(&fault) {
                    message.clone()
                } else {
                    format!("{fault}\n{message}")
                }
            }
            (Some(fault), _) => fault.clone(),
            (None, Some((message, true))) => message.clone(),
            _ => return,
        };
        let mut dismiss = false;
        notice(ui, Some(theme::Alert::Bad), &m, |ui| {
            dismiss = fault.is_none()
                && ui
                    .add(egui::Button::new("Dismiss").frame_when_inactive(false))
                    .on_hover_text("Hide this message")
                    .clicked();
        });
        if dismiss {
            self.message_past();
        }
    }
}

/// A yes/no sheet's answer: the button picked, or No once the sheet is
/// closed any other way (a click outside it).
pub(super) fn yes_no<R>(choice: Option<bool>, modal: &egui::ModalResponse<R>) -> Option<bool> {
    choice.or_else(|| modal.should_close().then_some(false))
}

/// Later's hover on an unsaved take's notice, which goes on to the next.
const LATER_HINT: &str = "Leave it where it is: it is offered again at the next start";

/// The title of the question before Remove Station closes a listening
/// station's tab (Hugh 198).
pub(super) const CLOSE_BENCH_TITLE: &str = "Stop listening and remove this station?";
/// Its title for a station whose test plan runs, listening to nothing now.
const REMOVE_PLAN_TITLE: &str = "Stop the test plan and remove this station?";
/// What it says of a take whose folder is gone or whose last save failed
/// (#3897).
pub(super) const TAKE_NOT_SAVING: &str = " The take's folder doesn't hold all its sound. If it \
     can't be saved there now, it is offered again at the next start.";
/// What the question says a running plan loses.
const REMOVE_ENDS_PLAN: &str =
    " Its test plan ends: no more steps start, and every take made so far is kept.";
/// [`CLOSE_BENCH_TITLE`]'s destructive button.
pub(super) const STOP_AND_REMOVE: &str = "Stop and Remove";
/// The unsaved question's title and destructive button while Remove
/// Station closes the station's tab (Hugh 198).
pub(super) const REMOVE_UNSAVED: (&str, &str) = (
    "Remove this station without saving?",
    "Remove Without Saving",
);

/// The title in place of [`REMOVE_UNSAVED`]'s for a stopped Quick Listen
/// (Hugh 211 on #3624).
const REMOVE_QUICK_TITLE: &str = "Remove this station?";

/// The question before throwing away unsaved sound, for what was asked.
pub(super) fn confirm_title(what: &Confirm) -> &'static str {
    match what {
        Confirm::NewSession => "Start a new session?",
        Confirm::NewTake(_) | Confirm::PageTake(..) | Confirm::ReserveStart => {
            "Start a new take without saving?"
        }
        // A watch picked on the Watch line is the next take's.
        Confirm::PickWatch(_) => "Start a new take without saving?",
        Confirm::Quit | Confirm::QuitNotes => "Quit without saving?",
        Confirm::Open { .. } => "Open the recording without saving?",
        Confirm::Microphone | Confirm::QuickListen => "Start listening without saving?",
        Confirm::CloseToListen(_) => "Close the recording and listen?",
        Confirm::CloseBench => "Close this tab without saving?",
    }
}

/// What a microphone chosen in Set Up the Microphone asks for.
#[derive(Debug, PartialEq)]
enum SheetPick {
    Keep,
    Switch,
    Try,
}

/// A pick that `changed` the microphone switches to it while one is
/// listening, and tries it when nothing is, as after a failed first try
/// (#1889). With no new pick nothing is tried again, so a failed
/// microphone isn't reopened every frame; and a recording playing is left
/// to play.
fn sheet_pick(changed: bool, running: bool, mic: bool) -> SheetPick {
    match (changed, running, mic) {
        (false, _, _) | (true, true, false) => SheetPick::Keep,
        (true, true, true) => SheetPick::Switch,
        (true, false, _) => SheetPick::Try,
    }
}

/// Set Up the Microphone's Done and Not Now, with what follows beside
/// them; whether each was pressed.
fn setup_sheet_buttons(ui: &mut egui::Ui) -> (bool, bool) {
    let pal = theme::pal(ui);
    let (mut done, mut later) = (false, false);
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(w, 34.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            // Narrower than a dialog's, so the notes beside them
            // keep to a line each.
            let narrow = Vec2::new(64.0, 26.0);
            done = ui
                .add(theme::primary(ui, "Done").min_size(narrow))
                .on_hover_text("Keep listening to this microphone, with no watch picked")
                .clicked();
            later = ui
                .add(theme::secondary(ui, "Not Now").min_size(narrow))
                .on_hover_text(
                    "Stop listening and close this. Set up the microphone later in \
                     Settings > Stations.",
                )
                .clicked();
            // Return presses Done, the default, unless the microphone
            // drop-down was open: then the key is its (#2399).
            done |= theme::dialog_keys(ui, &[DialogButton::new(Role::Default, "", "")]).is_some();
            // What follows, in what is left at the left.
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for line in [
                    "From now on the app listens as soon as it opens.",
                    "Change these in Settings > Stations.",
                ] {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("• {line}"))
                                .size(11.0)
                                .color(pal.text_secondary),
                        )
                        .wrap(),
                    );
                }
            });
        },
    );
    (done, later)
}

/// The answer to Keep This Test?: `Some(Some(watch))` to keep it, in
/// Unsorted when `watch` is `None`; `Some(None)` to throw it away.
pub(super) type TestKeepAnswer = Option<Option<Option<String>>>;

/// Keep This Test?'s button row, as a dialog's (see
/// theme::dialog_buttons), with a menu of `watches` on Keep in a Watch…:
/// the default at the right, Throw Away at the far left. Sets `answer`,
/// or `new` when New Watch… is picked.
pub(super) fn test_keep_buttons(
    ui: &mut egui::Ui,
    watches: &[(String, String)],
    answer: &mut TestKeepAnswer,
    new: &mut bool,
) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(w, 26.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui
                .add(theme::primary(ui, "Keep in Unsorted"))
                .on_hover_text(
                    "Keep the take in Unsorted, in the Watches view, to file under \
                     a watch later",
                )
                .clicked()
            {
                *answer = Some(Some(None));
            }
            let keep = ui
                .add(theme::secondary(ui, "Keep in a Watch…"))
                .on_hover_text(
                    "Keep the take in one of your watches. It keeps the settings it \
                     ran with; the watch's own apply to its next take.",
                );
            egui::Popup::menu(&keep).show(|ui| {
                theme::long_menu(ui, |ui| {
                    for (id, name) in watches {
                        if theme::menu_name(ui, name, |ui, n| ui.button(n)).clicked() {
                            *answer = Some(Some(Some(id.clone())));
                        }
                    }
                    if !watches.is_empty() {
                        ui.separator();
                    }
                    if ui
                        .button("New Watch…")
                        .on_hover_text("Add a watch, and keep the take in it when you add it")
                        .clicked()
                    {
                        *new = true;
                    }
                });
            });
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if ui
                    .add(theme::destructive(ui, "Throw Away"))
                    .on_hover_text("Delete the take: its sound and its readings")
                    .clicked()
                {
                    *answer = Some(None);
                }
            });
        },
    );
}

/// What Open asks: the watch `a` is added to, from `watches`, or a new
/// watch's name.
pub(super) fn open_ask_watch(ui: &mut egui::Ui, a: &mut OpenAsk, watches: &[(String, String)]) {
    let shown = if a.new_watch {
        "New Watch…"
    } else {
        a.watch
            .as_ref()
            .and_then(|id| watches.iter().find(|(w, _)| w == id))
            .map_or("Choose a Watch", |(_, n)| n.as_str())
    };
    theme::row(
        ui,
        "Watch",
        Some("The watch the recording is added to"),
        |ui| {
            egui::ComboBox::from_id_salt(("open into watch", watches.len()))
                .width(ui.available_width())
                .truncate()
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (id, name) in watches {
                        let on = !a.new_watch && a.watch.as_ref() == Some(id);
                        let item = theme::menu_name(ui, name, |ui, n| ui.selectable_label(on, n));
                        if item.clicked() {
                            a.watch = Some(id.clone());
                            a.new_watch = false;
                        }
                    }
                    if ui.selectable_label(a.new_watch, "New Watch…").clicked() {
                        a.new_watch = true;
                    }
                });
        },
    );
    if a.new_watch {
        theme::row(
            ui,
            "Name",
            Some(
                "The new watch's name. Its other details can be added later \
                 with Edit… in the Watches view.",
            ),
            |ui| {
                ui.add(egui::TextEdit::singleline(&mut a.new_name).desired_width(f32::INFINITY));
            },
        );
    }
}

/// The Beat Rate field's name in what Open asks.
const OPEN_BPH: &str = "open bph";

/// What Open asks: what neither the files nor the watch say (`asks`), for
/// the take `a` makes; `started_ok` when its start time reads.
fn open_ask_fields(ui: &mut egui::Ui, a: &mut OpenAsk, asks: OpenNeed, started_ok: bool) {
    let pal = theme::pal(ui);
    if asks.bph {
        let set = theme::row(
            ui,
            "Beat Rate",
            Some("Beats per hour: type it, or pick a common one from the menu."),
            |ui| {
                let shown = match a.bph {
                    Some(b) => format!("{b} bph"),
                    None => "Choose a Beat Rate".into(),
                };
                let w = ui.available_width();
                fields::rate_field(ui, OPEN_BPH, a.bph, &shown, w, fields::bph_given_choices).1
            },
        );
        // Refused, none is set, so the dialog can't go on at the one before.
        if let Some(set) = set {
            a.bph_refused = set.as_ref().err().cloned();
            a.bph = set.ok().flatten();
        }
        // Gone once a good rate is typed, not at the press that ends the
        // typing: the button would move from under the mouse.
        if let Some(Some(_)) = fields::bph_typing(ui.ctx(), OPEN_BPH) {
            a.bph_refused = None;
        }
        if let Some(why) = &a.bph_refused {
            theme::alert_label(ui, theme::Alert::Bad, why, false);
        }
    }
    if asks.lift {
        let changed = theme::row(
            ui,
            "Lift Angle",
            Some(
                "The calibre's lift angle in degrees: type it and press Enter, or \
                 pick a common one from the menu. Amplitude depends on it.",
            ),
            |ui| {
                let x = fields::entry(
                    ui,
                    "open lift",
                    &mut a.lift,
                    timegrapher_core::input_domain::LIFT_RANGE_DEG,
                    &MS,
                    44.0,
                );
                ui.label("°");
                let y = fields::presets(ui, "open lift presets", &mut a.lift, &LIFTS, |v| {
                    format!("{}°", fields::plain(v))
                });
                x || y
            },
        );
        a.lift_set |= changed;
    }
    if asks.position {
        theme::row(
            ui,
            "Position",
            Some("The position the watch was in"),
            |ui| {
                let n = super::position::names(ui.ctx());
                egui::ComboBox::from_id_salt("open position")
                    .width(ui.available_width())
                    .selected_text(a.position.map_or("Choose a Position", |p| p.label_in(n)))
                    .show_ui(ui, |ui| {
                        for p in Position::TEN {
                            ui.selectable_value(&mut a.position, Some(p), p.label_in(n));
                        }
                    });
            },
        );
    }
    if asks.started {
        theme::row(
            ui,
            "Started",
            Some(
                "When the recording started, in this computer's time, as \
                 2026-10-22 14:30. Filled in from when its file was last written, \
                 less its length: correct it if the file was copied since.",
            ),
            |ui| {
                ui.add(egui::TextEdit::singleline(&mut a.started).desired_width(f32::INFINITY));
            },
        );
        if !started_ok {
            ui.label(
                RichText::new("Write it as 2026-10-22 14:30.")
                    .small()
                    .color(pal.text_secondary),
            );
        }
    }
}

/// Add `a`'s recording (`inner`, its sound `files`) into the watch `id` of
/// `lib`, with what `fill` gives written into its session files: the take,
/// the watch's id, and why what was missing couldn't be written.
fn add_into(
    lib: &mut library::Library,
    a: &OpenAsk,
    id: &str,
    inner: &Path,
    files: &[PathBuf],
    fill: &Fill,
    user: &timegrapher_core::calibre_store::UserCalibres,
) -> Result<(PathBuf, String, Option<String>), String> {
    let watch = lib
        .watches
        .iter()
        .find(|e| e.watch.id == id)
        .map(|e| e.watch.clone())
        .ok_or("That watch is no longer in your watches")?;
    if a.has.manifest {
        let dir = if inner.is_dir() {
            inner.to_path_buf()
        } else {
            inner
                .parent()
                .ok_or("The recording has no folder")?
                .to_path_buf()
        };
        let (take, _) = lib.add_take(&dir, id, true)?;
        let unsaved = library::recorded_manifest(&take, user).is_some();
        // The watch's settings by core's one rule for a take added, which
        // gives one never saved its session file too (#4469).
        let filed = match library::added_takes_settings(&take, &watch, user) {
            true => library::file_take_under(&take, None, &watch, user).map(|_| ()),
            false => Ok(()),
        };
        let mut filled = filed.and_then(|()| fill_take(&take, &watch, fill));
        if unsaved && fill.position.is_some() {
            filled = filled.and_then(|()| unmask_take(&take));
        }
        let filled = filled.err().map(|e| {
            format!(
                "The take is in the watch, but what it was missing couldn't be saved with it: {e}"
            )
        });
        lib.scan();
        return Ok((take, id.to_string(), filled));
    }
    let named = position_in_name(inner).or_else(|| files.first().and_then(|f| position_in_name(f)));
    let position = fill.position.or(named);
    let lift = fill.lift.or(watch.lift.map(|l| (l, true)));
    let m = Manifest {
        watch: Some(watch.name.clone()),
        calibre: watch.calibre.clone().filter(|c| !c.is_empty()),
        bph: fill.bph.or(watch.beat_rate()),
        lift: lift.map(|l| l.0),
        lift_known: lift.map(|l| l.1),
        recordings: vec![RecordingEntry {
            file: ".".into(),
            position: position.map(|p| p.code().into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let toml = toml::to_string_pretty(&m).map_err(|e| e.to_string())?;
    let dir_json = inner.is_dir().then(|| inner.join("session.json"));
    let json = with_start(dir_json.as_deref(), fill)?;
    let started = fill
        .started_utc
        .clone()
        .or_else(|| library::started_utc_in(inner))
        .unwrap_or_default();
    let minute = watches::local_minute(&started).unwrap_or_else(|| started.replace(':', "."));
    let name = library::take_name(
        &minute,
        &position
            .and_then(|p| timegrapher_core::session::Position::parse(p.code()))
            .into_iter()
            .collect::<Vec<_>>(),
    );
    let take = lib.add_recording(
        inner,
        id,
        &name,
        &[(MANIFEST, toml), ("session.json", json)],
    )?;
    Ok((take, id.to_string(), None))
}

/// A new watch made for `a`'s recording: named as asked, with the
/// calibre its files say, and the beat rate and lift its files say or that
/// were filled in for it (#1266). A lift left at the default is not the
/// watch's. Where the calibre table gives a beat rate or lift, that is the
/// watch's, as Edit… keeps it (`lift_row`, `bph_row`), and the take's own
/// is not copied.
fn watch_of_take(a: &OpenAsk, fill: &Fill, cal: &crate::calibre_ui::Calibres) -> library::Watch {
    let mut w = library::Watch::new(&a.new_name);
    w.calibre = a.has.calibre.clone();
    let lift = a
        .has
        .lift
        .or(fill.lift.filter(|&(_, set)| set).map(|(l, _)| l));
    (w.bph, w.lift) = cal.own_settings(
        w.calibre.as_deref().unwrap_or_default(),
        a.has.bph.or(fill.bph),
        lift,
    );
    w
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn a_microphone_chosen_after_a_failure_is_tried() {
        assert_eq!(
            sheet_pick(true, false, false),
            SheetPick::Try,
            "after a failure"
        );
        assert_eq!(sheet_pick(true, false, true), SheetPick::Try);
        assert_eq!(sheet_pick(true, true, true), SheetPick::Switch);
        assert_eq!(
            sheet_pick(true, true, false),
            SheetPick::Keep,
            "a file plays"
        );
        for (running, mic) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(
                sheet_pick(false, running, mic),
                SheetPick::Keep,
                "no new pick"
            );
        }
    }
}
