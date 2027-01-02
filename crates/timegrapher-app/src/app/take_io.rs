//! Listening and saving: the microphone, the session and its unsaved state, saving takes and analysis, opening and replaying recordings, the whole-take analysis, and the poll that feeds the live view.

use super::recording::opening::OpenFor;
use super::to_open::{to_open, Kept, ToOpen};
use super::*;
pub(super) use timegrapher_core::recording_order::order_warning;
use timegrapher_core::stand::note::{self, StandNote};
use timegrapher_core::take_context::{EntryWindow, FilePart};
use timegrapher_core::temperature::log::Log;

/// An ask that goes ahead once the save being written is done
/// ([`TimegrapherApp::behind_save`]).
pub(super) type AfterSave = Box<dyn FnOnce(&mut TimegrapherApp) + Send>;

/// What an ask waiting behind a save says.
pub(super) const GOES_AHEAD: &str = "Saving into its take: this goes ahead once it is written.";

/// Of an input that is open and sends nothing.
pub(super) const NO_SOUND: &str = "No sound is arriving from this input.";

/// What the app says as its input ends on the error `e`.
fn input_stopped(e: &str) -> String {
    format!("Input stopped. {}", capture::explain_error(e))
}

/// The moment `at` on the app's own clock, which a computer asleep may
/// stop.
fn instant_of(at: std::time::SystemTime) -> Option<Instant> {
    let now = Instant::now();
    match at.elapsed() {
        Ok(ago) => now.checked_sub(ago),
        Err(ahead) => now.checked_add(ahead.duration()),
    }
}

impl TimegrapherApp {
    pub(super) fn live_config(&self) -> LiveConfig {
        config_for(&self.open_inputs(&[], &[]))
    }

    /// What a take opening now rests on: its positions as its session
    /// file gives them (`stretches`, `settles`), or as they were for one
    /// read again at a new beat rate.
    fn inputs_for(&self, stretches: &[(f64, Position)], settles: &[(f64, f64)]) -> OpenInputs {
        match &self.bench.take.carried_positions {
            Some((now, ..)) => self.open_inputs(&now.0 .0, &now.0 .1),
            None => self.open_inputs(stretches, settles),
        }
    }

    /// What a take opening now rests on, its positions beginning at
    /// `stretches` with `settles` before their readings, a cycled run's
    /// own settling with them.
    pub(super) fn open_inputs(
        &self,
        stretches: &[(f64, Position)],
        settles: &[(f64, f64)],
    ) -> OpenInputs {
        let cycled = self.cycle_settles(f64::MAX);
        OpenInputs {
            bph: self.bench.take.bph,
            lift_deg: self.bench.take.lift_deg,
            lift_known: self.lift_known(),
            escapement: self.escapement(),
            usb_whine: self.bench.take.usb_whine,
            average_s: self.bench.take.average_s,
            masked: self.bench.take.masked.clone(),
            changes: (stretches.iter().map(|s| s.0))
                .chain(cycled.iter().map(|s| s.0))
                .collect(),
            settles: [settles, &cycled].concat(),
        }
    }

    /// Seconds of beats the tick and tock sound covers: the averaging time,
    /// so it describes the same beats as the readings, up to the engine's
    /// limit.
    pub(super) fn sound_span(&self) -> f64 {
        profile_span_s(self.bench.take.average_s)
    }

    /// A new averaging time, for the readings and every pane: the readings
    /// over the whole session are worked out again in the background
    /// ([`Self::refresh_trend_shown`]), and the tick and tock sound follows it.
    pub(super) fn set_average(&mut self, seconds: f64) {
        self.bench.take.average_s = seconds;
        let span = self.sound_span();
        if let Some(l) = self.bench.recording.live.as_mut() {
            l.set_profile_span(span);
        }
        // The sound kept so far covered the old span.
        self.bench.results.sound_at = None;
    }

    /// Clear every run of readings, for a new session or a change that
    /// makes them all out of date; new readings fill them again.
    pub(super) fn clear_trends(&mut self) {
        self.bench.results.strip_points = None;
        self.bench.results.trend.clear();
        self.bench.results.trend_run += 1;
        self.bench.results.trend_read_to = None;
    }

    pub(super) fn info(&self, device: &str, sample_rate: u32, bits: u16) -> SessionInfo {
        SessionInfo {
            watch: self.bench.take.watch.clone(),
            position: self.position_code(),
            lift_deg: self.bench.take.lift_deg,
            bph: self.bench.take.bph,
            device: device.into(),
            sample_rate,
            bits,
            software: format!("timegrapher-app {}", env!("CARGO_PKG_VERSION")),
            calibre: self.bench.take.calibre.clone(),
            escapement: self.escapement_kept(),
        }
    }

    pub(super) fn reset_session(&mut self, sample_rate: u32, label: String) {
        // Never throw away the sound a save is still copying.
        self.wait_for_save();
        self.take_thrown_away();
        self.let_go_of_sound();
        self.bench.session.clear();
        self.bench.recording.due.clear();
        self.bench.recording.crashes = None;
        self.put_input_clock(None);
        self.bench.recording.live = Some(
            LiveAnalyzer::new(sample_rate, self.live_config())
                .with_figures_as_file()
                .finding_whine(),
        );
        self.take_gets_wind();
        self.take_gets_temperature();
        self.bench.recording.take_no += 1;
        self.bench.recording.live_usb = Some(live_usb::LiveUsb::new(sample_rate));
        self.bench.recording.source_label = label;
        self.bench.panes_view.gutter_fresh = true;
        self.bench.recording.anchor = None;
        self.clear_trends();
        self.bench.panes_view.strip_end = None;
        self.bench.recording.meter.level = Level::of(&[]);
        self.bench.recording.meter.clipped_at = None;
        self.bench.stopped_why = None;
        // What a plan's last wait couldn't save is still to be read.
        self.message = (self.bench.test.plan_run.as_mut()).and_then(|r| r.not_kept.take());
        self.bench.take.not_known = None;
        self.let_sound_and_test_go();
        self.bench.test.guided_unused.clear();
        self.bench.test.guided_measured.clear();
        // Its masks, once nothing of the last test's is left.
        self.mask_engine();
        self.bench.take.rev.new_take();
    }

    /// The sound heard and kept, and the guided test, let go: for a new
    /// session or a take read afresh.
    fn let_sound_and_test_go(&mut self) {
        self.bench.results.sound_history.clear();
        // The Positions Test table of the take before, and any still being
        // read of it: gone with its sound, so no pane waits on it (#2329).
        *self.bench.results.free_job.borrow_mut() = None;
        *self.bench.results.free_table.borrow_mut() = None;
        self.bench.results.free_fits.take();
        self.bench.keeping.stream_wait = None;
        self.bench.keeping.save_said = None;
        self.bench.keeping.test_kept = None;
        self.bench.keeping.no_sound = None;
        self.bench.keeping.analysis_kept_to = None;
        self.bench.test.guided = None;
        self.bench.test.stand = None;
        self.bench.test.reserve = None;
        self.bench.test.reserve_unread = false;
        // A run-down open is the run's, not the take's to come or opened
        // (#3272; Vernon 363 on #3295).
        self.bench.test.run_down = None;
        self.bench.results.bg.reserve_live = None;
        self.bench.results.bg.reserve_live_s = 0.0;
        self.bench.no_beat = Default::default();
    }

    /// A take about to be read from its file: analysing, with nothing of
    /// the live engine before it.
    fn read_afresh(&mut self) {
        self.bench.session.analyse();
        (self.bench.recording.live, self.bench.recording.live_usb) = (None, None);
        self.take_wind_goes();
        self.take_temperature_goes();
        // A take opened has its own positions: a pick held for the next
        // take goes (Vernon 348 on #3263).
        self.bench.take.next_position = None;
        // Nothing of the take before's clock carries over, whichever
        // way this one is kept; a take that fails to open leaves it.
        self.put_take_clock(None, None);
        self.put_take_breaks(None, None);
    }

    /// Listen, the masks on the recording on show saved or let go: and
    /// begin the Positions Test when that is what asked. They stay on show
    /// until listening starts, so a microphone that fails to open leaves
    /// them to save.
    pub(super) fn listen_after_ask(&mut self) {
        self.bench.take.masks_let_go = true;
        match self.bench.test.guided_after_ask.take() {
            Some((kind, half)) => self.start_guided_test(kind, half),
            None => self.start_microphone(),
        }
        self.bench.take.masks_let_go = false;
    }

    /// Listen to the microphone: carry on the paused session if there is
    /// one, else start a new one.
    pub(super) fn start_microphone(&mut self) {
        let let_go = std::mem::take(&mut self.bench.take.masks_let_go);
        if self.refuse_mic()
            || self.opening_input()
            || self.refuse_faulted_recording()
            || self.analysis_save_busy()
        {
            return;
        }
        // A save being written carries on through a resume, but not a new
        // session, which throws away the sound it copies.
        if !self.can_resume() && self.saving_busy() {
            return;
        }
        // Listening replaces the recording on show: changed masks on it
        // are asked about first.
        if !let_go && self.marks_unsaved() {
            self.confirm = Some(Confirm::Microphone);
            return;
        }
        if self.can_resume() {
            self.ensure_devices();
            return self.resume_microphone();
        }
        // A take's fitted view is for the take: listening goes back to the
        // strip as it was.
        self.restore_live_strip();
        let clocks = match clockstore::ClockStore::load() {
            Ok(s) => s,
            Err(e) => return self.error(format!("Can't load the input's clock correction: {e}")),
        };
        clocks.left_out.iter().for_each(|why| applog::warn(why));
        self.ensure_devices();
        self.stop();
        if let Some(s) = self.bench.take.mic_setup.take() {
            self.set_watch_setup(s);
        }
        self.open_input_for(None, OpenFor::Start(clocks));
    }

    /// A microphone session that is paused and can carry on: not once a
    /// position is picked on the card for the next take, the stand having
    /// turned the watch from where the take was heard (Vernon 348 on #3263).
    pub(super) fn can_resume(&self) -> bool {
        self.bench.take.next_position.is_none()
            && self.bench.session.allows(Action::Resume)
            && self.bench.recording.live.is_some()
            && !self.running()
            && self.saved_hours_reachable()
    }

    /// Let go of the input. Done on a thread of its own with a short
    /// wait: an input whose sound server died can hang as it closes, and
    /// the window must not hang with it.
    pub(super) fn release_capture(&mut self) {
        // The take or test no longer carries on.
        if self.says_stall() {
            self.message = None;
        }
        if let Some(c) = self.bench.recording.capture.take() {
            if !drop_within(c, RELEASE_WAIT) {
                applog::warn("the input didn't close in time; carrying on without it");
            }
        }
    }

    /// The events a live input has already sent and the window hasn't
    /// taken yet, as listening takes them: what core's gap rule lets
    /// through is due ([`Self::take_due`]). Returns why the input failed, if
    /// it did. A replayed file is left as it was.
    fn queued_blocks(&mut self) -> Option<CaptureFailure> {
        let mut failure = None;
        // Taken faster than a live input sends, so this ends.
        while let Some(cap) = self.bench.recording.capture.as_ref().filter(|c| !c.is_file) {
            let event = match cap.rx.try_recv() {
                Err(TryRecvError::Empty) => break,
                event => event,
            };
            let (came, ended, fail) = self.input_event(event, false);
            self.bench.recording.due.extend(came);
            if fail.is_some() {
                failure = fail;
            }
            if ended {
                break;
            }
        }
        failure
    }

    /// Stop listening for now, keeping everything.
    pub(super) fn pause(&mut self) {
        if self.bench.recording.capture.is_none() {
            return;
        }
        // The sound the input sent, and what core's gap rule holds, is the take's (#873).
        // It is taken in at once and read whole at the stop, so no read as a
        // file runs on it meanwhile (#2813).
        let reads = |a: &mut Self, held| {
            if let Some(l) = a.bench.recording.live.as_mut() {
                l.hold_reads_as_file(held);
            }
        };
        reads(self, true);
        let failure = self.queued_blocks();
        let held = self.finish_gaps();
        self.bench.recording.due.extend(held);
        let taken = self.take_all_due();
        reads(self, false);
        if let Err(CaptureFailure::Recording(e)) = taken {
            return self.recording_failed(e);
        }
        self.release_capture();
        self.close_held_span();
        self.bench
            .recording
            .live
            .iter_mut()
            .for_each(|l| l.settle());
        // Kept in the take's file with the pause, for every read of it
        // (#3450): a position test's, the rate its positions were measured at.
        let longest = (self.bench.recording.live.as_ref())
            .and_then(|l| l.rate_heard_longest())
            .map(|l| self.tested_bph().unwrap_or(l));
        if let Some(r) = self.bench.session.recorder.as_mut() {
            r.heard_longest(longest);
        }
        self.keep_stopped_sound();
        self.read_run_again();
        if self.bench.session.mic() {
            applog::info("microphone stopped and released");
            let now = self
                .bench
                .recording
                .live
                .as_ref()
                .map_or(0.0, |l| l.duration_s());
            if let Ok(Err(e)) = self.bench.session.pause(now) {
                return self
                    .recording_failed(format!("Couldn't close the kept sound at the pause: {e}"));
            }
        }
        // The cards read the take as opening its saved take does (#2151).
        self.start_stop_read();
        // An input that failed just before the pause says so, as listening
        // would have.
        if let Some(CaptureFailure::Input(error)) = failure {
            self.bench.recording.input_fault = Some(error.clone());
            self.error(error);
        }
    }

    /// Stop: pause, and with a watch picked save the take into it (or the
    /// sound since into the take saved before). A Quick Listen take isn't
    /// kept until Keep in a Watch… or Save….
    pub(super) fn stop_listening(&mut self) {
        // Stop during a Power Reserve Test ends the test, which keeps its take.
        if self.reserve_running() {
            if let Some(t) = self.bench.test.reserve.as_mut() {
                t.stop();
            }
            return self.end_reserve();
        }
        self.pause();
        self.note_typed();
        if self.nothing_heard() {
            return;
        }
        // A Positions Test with no watch picked: asked where it goes.
        if self.bench.test.positions_take
            && self.open_watch().is_none()
            && self.bench.session.saved_to().is_none()
            && self.bench.session.allows(Action::Save)
        {
            self.bench.test.test_keep = Some(TestKeep::Positions);
            return;
        }
        // Never a folder dialog at a Stop: only where Save… needs none.
        // A Quick Listen take kept already takes the sound since too, and
        // one whose first save is still written is kept once it is (#1216).
        let kept = |a: &mut Self| {
            if a.kept_take() {
                a.save_again();
            }
        };
        if self.behind_save(kept) {
            return;
        }
        if self.kept_take() {
            self.save_again();
        }
    }

    /// Whether the session stopped before any sound came: there is nothing
    /// to keep as a take (#3861).
    pub(super) fn nothing_heard(&self) -> bool {
        let r = self.bench.session.recorder.as_ref();
        self.bench.session.saved_to().is_none() && r.is_some_and(|r| r.duration_s() <= 0.0)
    }

    /// Whether the take on the microphone is kept, so Stop saves it with
    /// no question and, while listening, its sound is added to its folder
    /// as it comes ([`TimegrapherApp::stream_tick`]): a Quick Listen take
    /// once saved, or a watch's own take.
    pub(super) fn kept_take(&self) -> bool {
        let into_watch = if self.bench.recording.quick_listen {
            self.bench.session.saved_to().is_some()
        } else {
            self.open_watch().is_some()
        };
        let quiet = self.bench.session.saved_to().is_some() || self.watch_takes_dir().is_some();
        into_watch && quiet && self.bench.session.allows(Action::Save)
    }

    /// Whether the take being heard records into its folder as it goes: a
    /// kept take ([`TimegrapherApp::kept_take`]) while the microphone is
    /// listening, a Positions or Power Reserve Test's of a watch picked
    /// too (its results are written as it ends). A test with no watch
    /// picked is asked where it goes as it ends, so it has no folder until
    /// then; its sound is kept here meanwhile, offered back after a crash.
    pub(super) fn streams(&self) -> bool {
        self.bench.session.mic()
            && self.bench.session.state() == session::State::Listening
            && self.bench.session.recording_fault().is_none()
            && self.kept_take()
            && !self.kept_running()
    }

    /// Whether the take is behind on its saves: its folder gone, or the last
    /// write into it failed, so its sound or its results aren't all there.
    pub(super) fn take_lags(&self) -> bool {
        self.saved_copy_gone() || self.bench.keeping.stream_wait.is_some()
    }

    /// Whether a take recording into its folder couldn't be written, all its
    /// sound still here, and is tried again in a minute.
    pub(super) fn save_waits(&self) -> bool {
        self.bench.keeping.stream_wait.is_some() && self.streams() && self.saved_hours_reachable()
    }

    /// A save the user asked for being written: one of a take recording
    /// into its folder as it goes doesn't count, as it is waited for.
    pub(super) fn saving_asked(&self) -> bool {
        let saving = &self.bench.keeping.saving;
        saving.as_ref().is_some_and(|s| s.streamed == Streamed::No)
    }

    /// Where a take recording into its folder is kept, as the Save icon
    /// says it: Unsorted Takes, the watch's name, or the folder's.
    pub(super) fn kept_place(&self) -> String {
        if let Some(e) = self.open_watch() {
            return e.watch.name.clone();
        }
        let parent = self.bench.session.saved_to().and_then(Path::parent);
        let unsorted = match &self.library {
            Ok(Some(l)) => l.unsorted_dir().ok(),
            _ => None,
        };
        match parent {
            Some(p) if unsorted.as_deref() == Some(p) => "Unsorted Takes".to_string(),
            Some(p) => p.file_name().map_or_else(
                || p.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            None => String::new(),
        }
    }

    /// Carry on listening after a pause, in the same session.
    pub(super) fn resume_microphone(&mut self) {
        if self.refuse_mic()
            || self.opening_input()
            || self.refuse_faulted_recording()
            || self.analysis_save_busy()
        {
            return;
        }
        let rate = self.paused_rate();
        self.open_input_for(rate, OpenFor::Resume);
    }

    /// Why the paused session can't carry on with `input` (shown in the
    /// microphone menu as `shown`) opened at `sample_rate`: another sample
    /// rate, or another input (by endpoint id where both are known, so a
    /// twin of the same name is another too, #2406), whose clock
    /// correction and clock measurement aren't this session's.
    pub(super) fn resume_refusal(
        &self,
        input: &clockstore::InputId,
        shown: &str,
        sample_rate: u32,
    ) -> Option<String> {
        let rate = self.paused_rate();
        if Some(sample_rate) != rate {
            return Some(format!(
                "The microphone opened at {sample_rate} Hz this time, not the {} Hz this session \
                 was listening at, so it can't carry on. Press New Session to start again.",
                rate.unwrap_or_default()
            ));
        }
        let track = self.bench.recording.clock_track.as_ref()?;
        let first = &track.shown;
        (!track.input().same(input)).then(|| match first.as_str() == shown {
            // Twins the menu names alike (#2406).
            true => format!(
                "This session was listening to another input named {first}, and its sound is \
                 timed by that input's clock, so it can't carry on with this one. Choose the \
                 other {first} to carry on, or press New Session to start again with this one."
            ),
            false => format!(
                "This session was listening to {first}, and its sound is timed by that input's \
                 clock, so it can't carry on with {shown}. Choose {first} to carry on, or press \
                 New Session to start again with {shown}."
            ),
        })
    }

    /// A new take: nothing of it masked, painted or read from a file yet.
    pub(super) fn no_marks_yet(&mut self) {
        self.put_masked(Vec::new());
        self.bench.take.pick_unread = false;
        self.bench.take.opened_masks = None;
        self.bench.take.file_marks = None;
        self.bench.take.opened_positions = None;
        self.put_take_clock(None, None);
        self.put_take_breaks(None, None);
        self.bench.take.masking = false;
        self.bench.take.brush = None;
    }

    /// Clear everything for the next watch or position. Listening to the
    /// microphone carries on in the new session.
    pub(super) fn new_session(&mut self) {
        if self.analysis_save_busy() || self.saving_busy() {
            return;
        }
        // An input still opening counts: its session is the one cleared.
        let listening = (self.running() && self.bench.session.mic()) || self.opening_input();
        let close_error = self.stop_to_let_go();
        self.take_thrown_away();
        self.let_go_of_sound();
        self.bench.session.clear();
        self.bench.recording.live = None;
        self.take_wind_goes();
        self.take_temperature_goes();
        self.bench.recording.take_no += 1;
        // The position picked after Stop is the new take's.
        if let Some(p) = self.bench.take.next_position.take() {
            self.bench.take.position = p;
        }
        self.restore_live_strip();
        self.bench.take.not_known = None;
        self.no_marks_yet();
        self.bench.take.plan_link = None;
        self.bench.take.stand_notes.clear();
        self.clear_trends();
        self.let_sound_and_test_go();
        self.bench.test.positions_take = false;
        self.bench.test.guided_saved = None;
        self.bench.results.bg.results_again = None;
        self.bench.test.complication_saved = None;
        self.bench.test.test_keep = None;
        self.bench.test.guided_unused.clear();
        self.bench.test.guided_measured.clear();
        self.mask_engine();
        self.bench.recording.source_label.clear();
        // The recording opened goes too: what follows is a new take.
        if self.bench.recording.input == Input::File {
            self.bench.recording.input = Input::Microphone;
            self.bench.keeping.opened_path.clear();
            if let Some(s) = self.bench.take.mic_setup.take() {
                self.set_watch_setup(s);
            }
        }
        if listening && close_error.is_none() {
            self.start_microphone();
        } else if !self.bench.recording.quick_listen {
            // The next take is of the watch picked.
            if let Some(w) = self.open_watch().map(|e| e.watch.clone()) {
                self.apply_watch(&w);
            }
        }
        if close_error.is_some() {
            self.message = close_error;
        }
    }

    /// Unsaved sound that a new session would throw away, seconds.
    pub(super) fn unsaved_s(&self) -> f64 {
        self.bench.session.unsaved_s()
    }

    /// Memory-only saved-edit inputs. Continuing audio must not make a short
    /// tail look like a settings edit by extending a clipped position range.
    pub(super) fn save_metadata(&self) -> session::Metadata {
        let guided = self.bench.test.guided.as_ref();
        let guided_ranges = guided.map_or_else(Vec::new, |t| t.stretches().to_vec());
        let guided_wind_h = (!guided_ranges.is_empty())
            .then(|| guided.and_then(|t| t.wind_h()))
            .flatten();
        let mut about = self.guided_about();
        // Auto detection may evolve with sound. Track the selected setting,
        // while save_into still writes the effective BPH as before.
        about.bph = self.bench.take.bph;
        session::Metadata {
            // session.json retains the raw name; manifest/results trim theirs.
            watch: self.bench.take.watch.clone(),
            calibre: self.bench.take.calibre.clone(),
            position: self.position_code(),
            bph: self.bench.take.bph,
            lift_deg: self.bench.take.lift_deg,
            lift_known: self.lift_known(),
            escapement: self.escapement_kept(),
            wheels: self
                .cal
                .custom_wheels(&self.bench.take.calibre)
                .unwrap_or_default()
                .into_iter()
                .collect(),
            guided_ranges,
            guided_wind_h,
            full_wind: guided.and_then(|t| t.kept(&about)),
            masked: self.bench.take.masked.clone(),
        }
    }

    pub(super) fn metadata_unsaved(&self) -> bool {
        self.bench.session.saved_to().is_some()
            && self.bench.session.metadata_changed(&self.save_metadata())
    }

    /// Keep the existing sound threshold; metadata edits have no duration.
    /// A saved take whose run is still to be read again asks too: letting it
    /// go would leave the take without it (#4087).
    pub(super) fn needs_save_confirmation(&self) -> bool {
        self.take_unsaved() || self.note_unsaved()
    }

    /// The same, of all but the take's note.
    pub(super) fn take_unsaved(&self) -> bool {
        self.bench.session.recording_fault().is_some()
            || !self.quick_unsaved()
                && (self.more_than_seconds_unsaved() || self.metadata_unsaved())
            || self.marks_unsaved()
            || self.saved_run_waits()
    }

    /// Ask before quitting about the next tab that would lose something and
    /// has no answer yet, showing it: the one on show first, then the others
    /// by the same rule (#4091). A take recording into its folder isn't asked
    /// about while its saves work: quitting stops it and saves it whole. One
    /// whose last save failed, or whose folder has gone, is (#4117). Returns
    /// whether it asks.
    pub(super) fn quit_asks_next(&mut self) -> bool {
        let shown = self.shown_at;
        let loses = |a: &mut Self| a.bench.keeping.quit_answered.is_none() && a.quit_loses();
        if !loses(self) {
            let other = (0..self.bench_count())
                .find(|&i| i != shown && self.with_bench(i, loses) == Some(true));
            let Some(i) = other else {
                return self.quit_asks_of_notes();
            };
            self.show_bench(i);
        }
        self.watches_view.view = View::Bench;
        self.confirm = Some(Confirm::Quit);
        true
    }

    /// Whether the tab on show records a take that quitting saves whole.
    pub(super) fn saves_as_it_stops(&self) -> bool {
        self.streams() && !self.take_lags() && self.rest_left().is_none()
    }

    /// Whether quitting now would lose something of the tab on show, by the
    /// rule of [`Self::quit_asks_next`].
    pub(super) fn quit_loses(&mut self) -> bool {
        if self.saves_as_it_stops() {
            self.note_try();
            return self.note_failed();
        }
        if self.streams() && !self.take_lags() {
            // Gone since anyone looked: none of its sound is saved.
            self.look_at_saved_copy();
        }
        self.note_try();
        self.needs_save_confirmation() || self.note_alone()
    }

    /// Whether more is unsaved than the last seconds let go unasked.
    pub(super) fn more_than_seconds_unsaved(&self) -> bool {
        session::more_than_seconds(self.unsaved_s())
    }

    /// Unsaved sound from Quick Listen goes without a question: listening
    /// again, opening a recording or quitting lets it go. Save keeps it. One
    /// longer than [`session::QUICK_ASKS_S`] asks (#4788). A
    /// take of a watch, or picking one, asks, and so
    /// does one with a note. One whose last save failed was to be kept, so it isn't let go so (#4660, #4749).
    pub(super) fn quick_unsaved(&self) -> bool {
        self.bench.recording.quick_listen
            && self.bench.session.mic()
            && self.bench.session.saved_to().is_none()
            && self.bench.keeping.save_said.is_none()
            && self.unsaved_s() <= session::QUICK_ASKS_S
            && !self.note_unsaved()
    }

    /// A recording opened from disk whose masked stretches or positions
    /// have changed since it was opened or last saved to.
    pub(super) fn marks_unsaved(&self) -> bool {
        self.masks_changed() || self.positions_changed()
    }

    /// A recording opened from disk whose masked stretches have changed
    /// since it was opened or last saved to.
    pub(super) fn masks_changed(&self) -> bool {
        let t = &self.bench.take;
        !self.bench.session.mic() && t.opened_masks.as_ref().is_some_and(|m| *m != t.masked)
    }

    /// A recording opened from disk whose positions have been painted
    /// since it was opened or last saved to.
    fn positions_changed(&self) -> bool {
        !self.bench.session.mic()
            && self
                .bench
                .take
                .opened_positions
                .as_ref()
                .is_some_and(|p| *p != self.positions_now())
    }

    /// The positions of the recording opened from disk as its session
    /// file lists them: one entry per stretch in one position, from the
    /// end of its settling to the next change, in seconds into the
    /// recording; one with no times while the watch stayed put.
    pub(super) fn opened_entries(&self) -> Entries {
        entries_of(
            &self.bench.session.position_spans(self.bench.take.position),
            &self.bench.session.settles(),
        )
    }

    /// The positions shown and their settling, and those kept under them
    /// ([`crate::session::Session::under`]), as the session has them now; while the take is read
    /// again, when the session has none, those to be put back (#4072).
    pub(super) fn positions_now(&self) -> Layers {
        if let Some((now, ..)) = &self.bench.take.carried_positions {
            return now.clone();
        }
        (
            (self.bench.session.stretches(), self.bench.session.settles()),
            self.bench.session.under(),
            self.bench.session.ends().clone(),
        )
    }

    /// The Settle set on the take on show since it opened
    /// ([`crate::session::Session::settle_reset`]); while it is read again,
    /// the one to be put back, as [`Self::positions_now`] has it.
    pub(super) fn settle_reset_now(&self) -> Option<f64> {
        match &self.bench.take.carried_positions {
            Some((_, _, set)) => *set,
            None => self.bench.session.settle_reset(),
        }
    }

    /// The take on show read again, the Settle set on it before, `s`, is its
    /// Settle still (#4443); one set while it was read is set on it now.
    fn put_settle_back(&mut self, s: f64) {
        let set = self.bench.session.settle_len();
        if set == s {
            return self.bench.session.keep_settle_reset();
        }
        self.bench.session.resettle(set);
        self.positions_moved(self.bench.take.position);
    }

    /// The positions as recorded under the painting of the recording
    /// opened from disk, as [`Self::opened_entries`] lists those shown;
    /// empty while nothing painted shows.
    fn opened_recorded(&self) -> Vec<RecordedPosition> {
        let Some(recorded) = self.bench.session.recorded() else {
            return Vec::new();
        };
        entries_in(&recorded, self.bench.session.ends().0)
            .into_iter()
            .map(|(start_s, end_s, position)| RecordedPosition {
                position,
                start_s,
                end_s,
                file: None,
            })
            .collect()
    }

    /// Save the masked stretches of the recording opened from disk to its
    /// session file, so they come back when it is opened again. A take's
    /// session file keeps everything else it says, comments too, and only
    /// its `masked` changes on the entries for what was opened. A lone file,
    /// or a folder with no session file, gets a new one, as a take
    /// recorded here with the same settings would have, which makes its
    /// folder a take; refused where the folder holds other recordings, and
    /// in a Watches folder this copy of the app can only read (#3426).
    /// Masks another copy added or removed since it was opened are added
    /// and removed here too; positions changed in both are refused (#3999).
    /// Refused too while a copy of the take is being made, which would lack
    /// them ([`Self::copying`]).
    pub(super) fn save_marks(&mut self) {
        let path = PathBuf::from(&self.bench.keeping.opened_path);
        if self.moving_refuses(&path) {
            return;
        }
        // Read again, its positions aren't back yet (#4072).
        let reading = (self.bench.take.carried_positions.is_some()).then(|| {
            match self.bench.recording.batch.is_some() {
                true => "this take is being read again. Save again once that is done.",
                false => "this take couldn't be read again, so it isn't on show. Open it again.",
            }
        });
        let why = reading.map(String::from).or_else(|| {
            let why = self.any_bench(|a| a.copying(&path))?;
            Some(format!("{why}. Save again once that is done."))
        });
        if let Some(why) = why {
            return self.error(format!("The changes are not saved yet: {why}"));
        }
        let theirs = match self.only_reads(&path) {
            None => self.marks_changed_since(&path),
            Some(_) => None,
        };
        let repainted = theirs
            .as_ref()
            .is_some_and(|(was, now)| !was.same_positions(now));
        if repainted && self.positions_changed() {
            return self.error(
                "Couldn't save the positions: another copy of the app changed this take's \
                 positions after it was opened here. Open the take again to see them, then \
                 paint yours."
                    .into(),
            );
        }
        if let Some((was, now)) = &theirs {
            self.set_masked(now.masks_onto(was, &self.bench.take.masked));
        }
        let masked: Vec<[f64; 2]> = self
            .bench
            .take
            .masked
            .iter()
            .map(|&(a, b)| [a, b])
            .collect();
        let positions = self.positions_changed().then(|| self.opened_entries());
        let what = match (self.masks_changed(), positions.is_some()) {
            (true, true) => "the masked stretches and the positions",
            (false, true) => "the positions",
            _ => "the masked stretches",
        };
        let saved = match self
            .only_reads(&path)
            .map_or_else(|| read_manifest(&path), Err)
        {
            Ok(Some(_)) => {
                save_marks_to_take(&path, &masked, positions.as_ref(), &self.opened_recorded())
            }
            Ok(None) => self.new_take_file(&path, &masked),
            Err(e) => Err(e),
        };
        match saved {
            Ok(file) => {
                if positions.is_some() {
                    self.keep_settle_set(&path);
                }
                self.bench.take.opened_masks = Some(self.bench.take.masked.clone());
                self.bench.take.opened_positions = Some(self.positions_now());
                if self.bench.test.guided.is_none() {
                    self.load_saved_results(take_dir(&path).unwrap_or(&path));
                }
                // Where their positions are to be read, the reading takes them
                // up: not before, or a take that can't be read has its next
                // save over them (#3999).
                self.bench.take.file_marks = marks_in(&path).map(|now| match &theirs {
                    Some((was, _)) if repainted => now.with_positions_of(was),
                    _ => now,
                });
                let kept = match theirs {
                    Some(_) => " What another copy of the app changed there is kept too.",
                    None => "",
                };
                let said = format!("Saved {what} to {}.{kept}", file.display());
                // Its positions are read with the take.
                if repainted {
                    self.read_again_saying(&path, said);
                } else {
                    self.info_msg(said);
                }
                // A take in a watch: its row in the Watches view reads what
                // was saved.
                self.scan_library();
            }
            Err(e) => self.error(format!("Couldn't save {what}: {e}")),
        }
    }

    /// The take on show, opened from the Watches folder: it keeps a lift
    /// angle, beat rate or calibre picked for it. A recording from outside
    /// stays as it was measured until it is kept in a watch (#1966).
    fn keeps_picks(&self) -> Option<PathBuf> {
        let (take, root) = (self.take_on_show()?, self.watches_root()?);
        library::not_already_in(&take, &root)
            .is_err()
            .then_some(take)
    }

    /// Whether `what`, such as "lift angle", can't be picked for the
    /// moment, which is said: the take that keeps it is moving, or being
    /// copied. The card keeps its own, so the same one can be picked again
    /// (Felix 88 on #4210).
    pub(super) fn pick_waits(&mut self, what: &str) -> bool {
        let Some(take) = self.keeps_picks() else {
            return false;
        };
        if self.moving_refuses(&take) {
            return true;
        }
        let why = self.any_bench(|a| a.copying(&take));
        if let Some(why) = why {
            self.error(format!(
                "The {what} can't change yet: {why}. Pick it again once that is done."
            ));
        }
        why.is_some()
    }

    /// `pick` written to the take that keeps it, so it reopens and its row
    /// reads with it, and to the other takes of its session, whose tabs
    /// follow it. One no session file lists opens without that file, which
    /// is another recording's or missing, so it is said not to be kept
    /// (#4510). So is one whose sound is gone since it was opened, and each
    /// other take of the session that couldn't get it (#4606).
    pub(super) fn keep_pick_in_take(&mut self, what: &str, pick: library::TakePick) {
        let Some(take) = self.keeps_picks() else {
            return;
        };
        let kept = match (self.only_reads(&take), take_dir(&take)) {
            (Some(why), _) => Err(why),
            (None, Some(dir)) => read_manifest(&take).and_then(|m| match m {
                Some(_) => library::keep_take_pick(dir, &pick, &self.cal.user),
                None => Err(match to_open(&take, true) {
                    Ok(_) => "no session.toml in its folder lists it, so it will open again \
                              without the pick."
                        .into(),
                    Err(why) => format!("its sound can't be read. {why}"),
                }),
            }),
            (None, None) => return,
        };
        match kept {
            Ok(library::PickKept { dirs, left_out }) => {
                let shown = self.shown_at;
                let mut unread = Vec::new();
                for i in (0..self.bench_count()).filter(|&i| i != shown) {
                    let why = self.with_bench(i, |a| a.follow_pick(&dirs, &pick));
                    unread.extend(why.flatten().map(|why| (self.tab_name(i), why)));
                }
                self.say_not_everywhere(what, &left_out, &unread);
                self.scan_library();
            }
            Err(e) => self.error(format!("Couldn't save the {what} to the take: {e}")),
        }
    }

    /// `pick`, made on another tab and written to the session files in
    /// `dirs`, put on this bench where its take is read from one of them
    /// (#4499). For another escapement the take is read again once it is on
    /// show ([`Self::keep_escapement`]). One that needs the sound read again
    /// while that can't be is not followed, and the answer is why (#4565).
    fn follow_pick(&mut self, dirs: &[PathBuf], pick: &library::TakePick) -> Option<String> {
        use timegrapher_core::take_path::shares_marks;
        let take = self.take_on_show().or_else(|| self.bench.take_not_read())?;
        if !dirs.iter().any(|d| shares_marks(d, &take)) {
            return None;
        }
        let rate = pick.bph.is_some_and(|b| b != self.bench.take.bph);
        let escapement = (pick.calibre).is_some_and(|c| self.calibre_changes_escapement(c));
        if rate || escapement {
            if let Err(why) = to_open(&take, self.in_watches(&take)) {
                self.bench.take.pick_unread = true;
                return Some(why);
            }
        }
        if let Some(c) = pick.calibre {
            self.put_calibre(c.to_string());
        }
        if let Some((lift, known)) = pick.lift {
            self.set_lift(lift);
            self.bench.take.lift_context = (lift, known);
        }
        if let Some(bph) = pick.bph.filter(|&b| b != self.bench.take.bph) {
            self.bph_changed(bph);
        }
        None
    }

    /// Why nothing can be saved into the take at `path` for the moment: the
    /// bench is copying it into a watch or keeping its analysis only, from
    /// its session file as it was at the start, and may then delete it
    /// (#3998, #4022).
    fn copying(&self, path: &Path) -> Option<&'static str> {
        use timegrapher_core::take_path::shares_marks;
        let k = &self.bench.keeping;
        if (k.take_add.as_ref()).is_some_and(|a| shares_marks(a.from(), path)) {
            return Some("this take is being copied into a watch");
        }
        let kept = k.take_keep.as_ref();
        kept.is_some_and(|(t, ..)| shares_marks(t, path))
            .then_some("this take's sound is being removed")
    }

    /// The marks of the take opened from `path`, as its session file held
    /// them when it was opened or last saved to and as it holds them now,
    /// where they differ: another copy of the app saved some since.
    fn marks_changed_since(&self, path: &Path) -> Option<(FileMarks, FileMarks)> {
        let was = self.bench.take.file_marks.clone()?;
        let now = marks_in(path)?;
        (was != now).then_some((was, now))
    }

    /// Show the marks another copy of the app saved in the take on show
    /// since it was opened, once this copy can change the Watches folder.
    /// Marks changed here too stay as they are: Save puts both together. A
    /// take not read here that another tab has since is left to that tab.
    pub(super) fn show_marks_saved_elsewhere(&mut self) {
        let path = PathBuf::from(&self.bench.keeping.opened_path);
        if self.bench.session.mic() || path.as_os_str().is_empty() || self.marks_unsaved() {
            return;
        }
        if self.bench.take_not_read().is_some() && self.take_to_read_again().is_none() {
            return;
        }
        let Some((was, now)) = self.marks_changed_since(&path) else {
            return;
        };
        let said = format!(
            "\"{}\" now shows the masks and positions another copy of the app saved in it.",
            capture_label(&path)
        );
        if self.bench.recording.batch.is_some() || !was.same_positions(&now) {
            return self.read_again_saying(&path, said);
        }
        self.set_masked(now.masks.clone());
        self.bench.take.opened_masks = Some(self.bench.take.masked.clone());
        self.bench.take.file_marks = Some(now);
        self.info_msg(said);
    }

    /// Read the take at `path` again, saying `said` now and still once it
    /// is read. Where it can't be, the reason stays.
    fn read_again_saying(&mut self, path: &Path, said: String) {
        if self.start_batch(path) {
            self.add_open_note(&said);
            self.info_msg(said);
        }
    }

    /// Keep a Settle set anew with the take at `path`, its positions saved.
    /// No reading rests on it, so a `session.json` that can't be read or
    /// written is left as it is, which goes to the log (Felix 89 on #4018).
    fn keep_settle_set(&self, path: &Path) {
        let set = self.bench.session.settle_reset().zip(take_dir(path));
        let kept = set.map(|(s, dir)| timegrapher_core::recorder::keep_settle(dir, s));
        if let Some(Err(e)) = kept {
            applog::warn(&format!("the take's Settle wasn't kept: {e}"));
        }
    }

    /// A new session file for `path`, a lone file or a folder with none,
    /// listing it with `masked`: what saving a take recorded here writes.
    fn new_take_file(&self, path: &Path, masked: &[[f64; 2]]) -> Result<PathBuf, String> {
        // The whole folder, as the recorder lists a take's sound: a lone
        // file is the whole of its folder's take (see `lists`).
        let dir = take_dir(path)
            .ok_or_else(|| format!("{} has no folder", path.display()))?
            .to_path_buf();
        let file = ".".to_string();
        let target = dir.join(MANIFEST);
        if target.exists() {
            return Err(format!(
                "{} doesn't list {}, so it is left as it is.",
                target.display(),
                capture_label(path)
            ));
        }
        if !path.is_dir() {
            let others = recordings_in(&dir)?
                .into_iter()
                .filter(|f| f.file_name() != path.file_name())
                .count();
            if others > 0 {
                return Err(format!(
                    "saving them makes {} a take of {} alone, but it holds {others} other {}. \
                     Move the recording into a folder of its own first.",
                    dir.display(),
                    capture_label(path),
                    if others == 1 {
                        "recording"
                    } else {
                        "recordings"
                    }
                ));
            }
        }
        let mut m = self.manifest_header();
        let named = (self.opened_entries().into_iter()).map(|(a, b, code)| (a, b, Some(code)));
        // In no position anybody knew, it is listed all the same, so its
        // masks are kept (#3449).
        let unplaced = self.bench.session.unplaced().then_some((None, None, None));
        m.recordings = named
            .chain(unplaced)
            .map(|(start_s, end_s, position)| RecordingEntry {
                file: file.clone(),
                position,
                start_s,
                end_s,
                settle_s: Some(0.0),
                masked: masked.to_vec(),
                ..Default::default()
            })
            .collect();
        m.recorded = self.opened_recorded();
        m.notes = timegrapher_core::take_note::kept_beside(&dir);
        let text = toml::to_string_pretty(&m).map_err(|e| e.to_string())?;
        write_replacing(
            &target,
            &timegrapher_core::recorder::of_sound_left(&dir, text),
        )?;
        timegrapher_core::take_note::put_in_file(&dir)?;
        Ok(target)
    }

    /// Save Again: the sound so far into the take saved before, with no
    /// question. The first time, and once a take saved in a folder is kept
    /// in a watch ([`Self::saved_before_its_watch`]), Save… saves into the
    /// watch picked in the Watches view, else asks where.
    pub(super) fn save_again(&mut self) {
        self.save_again_as(Streamed::No);
    }

    /// [`TimegrapherApp::save_again`], or a save of a take recording into
    /// its folder as it goes, which says nothing when it is done.
    pub(super) fn save_again_as(&mut self, streamed: Streamed) {
        if self.behind_save(move |a| a.save_again_as(streamed)) {
            return;
        }
        if self.refuse_faulted_recording() || self.saving_busy() {
            return;
        }
        if self.kept_waits() {
            return self.write_kept_again();
        }
        if let Some(take) = self.kept_without_sound() {
            return self.save_kept_changes(&take);
        }
        let into = (self.bench.session.saved_to()).filter(|_| !self.saved_before_its_watch());
        match into.and_then(|p| p.parent()) {
            Some(parent) => {
                let parent = parent.to_path_buf();
                self.save_into_as(&parent, streamed);
                // Into a take in a watch, its row then reads what was saved
                // (a take recording into its folder: at the end).
                if let Some(s) = &mut self.bench.keeping.saving {
                    s.rescan = streamed == Streamed::No;
                }
            }
            None => match self.watch_takes_dir() {
                Some(takes) => self.save_into_watch(&takes, streamed),
                None => self.save_recording(),
            },
        }
    }

    /// Whether the session was saved as no watch's, in a folder outside the
    /// watch picked, and is that watch's since ([`Self::keep_in_watch`]):
    /// its next save goes into the watch, and the folder's copy stays as it
    /// was (#4667). One in Unsorted Takes is filed instead
    /// ([`Self::file_take`]).
    fn saved_before_its_watch(&self) -> bool {
        let session = &self.bench.session;
        let (Ok(Some(l)), Some(w), Some(at)) =
            (&self.library, self.open_watch(), session.saved_to())
        else {
            return false;
        };
        let theirs = |e: &library::WatchEntry| e.watch.id == w.watch.id;
        l.read_only.is_none()
            && self.bench.take.watch == w.watch.name
            && (session.saved_settings()).is_some_and(|s| s.watch.is_empty())
            && !l.is_unsorted(at)
            && !l.owner_of(at).is_some_and(theirs)
    }

    /// Save the session as a new take in a watch's `takes`, named by when
    /// it started (in this computer's time). Not by its position: the
    /// folder is named at its first save, and a take kept live may go on
    /// into others; it is never renamed under a sync tool (Felix on
    /// #1980). Its positions are in its session file and its row.
    fn save_into_watch(&mut self, takes: &Path, streamed: Streamed) {
        let test = self.reserve_is_test();
        let Some(r) = self.bench.session.recorder.as_mut() else {
            return;
        };
        let started = watches::local_minute(r.started_utc())
            .unwrap_or_else(|| r.started_utc().replace(':', "."));
        // A Power Reserve Test's take is named as the test names it at
        // its end, so that save lands in the same folder.
        let name = if test {
            library::power_reserve_take_name(&started)
        } else {
            started
        };
        // The take's folder is made as it is named, so no other take
        // started this minute is given it (#1862).
        if let Err(e) = r.claim_first_copy(takes, &name) {
            self.look_at_saved_copy();
            let said = "Saving the recording failed\nThe take's folder couldn't be made";
            let why = format!("the take's folder couldn't be made: {e}");
            return self.save_error(format!("{said}: {e}"), why);
        }
        self.save_into_as(takes, streamed);
        if let Some(s) = &mut self.bench.keeping.saving {
            s.rescan = true;
        }
    }

    /// Save a copy of the session's sound so far, with its clock log and
    /// settings, in a folder the user picks. Listening carries on.
    pub(super) fn save_recording(&mut self) {
        if self.behind_save(Self::save_recording) {
            return;
        }
        if self.refuse_faulted_recording() || self.saving_busy() {
            return;
        }
        let mut d = rfd::FileDialog::new()
            .set_title("Choose Where to Save (the Take Gets Its Own Folder Inside)");
        let start = self.save_start();
        if start.is_dir() {
            d = d.set_directory(&start);
        }
        self.pick(Picker::one(d, Pick::Folder, |a, parent| {
            a.save_into(&parent)
        }));
    }

    /// Save the session's sound so far into a take in `parent`. The copy
    /// is written on a thread of its own ([`Saving`]): listening carries
    /// on, and the window with it.
    pub(super) fn save_into(&mut self, parent: &Path) {
        self.save_into_as(parent, Streamed::No);
    }

    fn save_into_as(&mut self, parent: &Path, streamed: Streamed) {
        if self.refuse_faulted_recording()
            || self.refuse_hours_gone()
            || self.saving_busy()
            || self.moving_refuses(parent)
        {
            return;
        }
        self.wait_for_so_far();
        self.reserve_read_now();
        let metadata = self.bench.session.metadata_snapshot(self.save_metadata());
        // Prepare all required metadata before starting the saved-copy update.
        let prepared = (|| -> Result<_, String> {
            let result = self
                .reading()
                .map(serde_json::to_value)
                .transpose()
                .map_err(|e| format!("Couldn't prepare the saved reading: {e}"))?;
            let manifest = toml::to_string_pretty(&self.take_manifest())
                .map_err(|e| format!("Couldn't prepare {MANIFEST}: {e}"))?;
            // A take recording into its folder has its test's results as
            // it ends, never part way, but a cycled run's so far
            // (`keep_cycle_so_far`), copied with its sound.
            let kept = match streamed {
                Streamed::No => self.results_files()?,
                Streamed::Yes => Vec::new(),
            };
            Ok((result, manifest, kept))
        })();
        let (result, manifest, kept) = match prepared {
            Ok(p) => p,
            Err(e) => return self.error(e),
        };
        // The watch's name as it is now, for session.json and the folder.
        self.note_settings();
        self.keep_stand_notes();
        self.drop_test_so_far();
        let Some(r) = self.bench.session.recorder.as_mut() else {
            return;
        };
        // `hidden` is every other bench, whichever this one is.
        let others = &self.hidden;
        r.leave_earlier_copies(|copy| others.iter().any(|b| b.has_take(copy).is_some()));
        let secs = r.duration_s();
        // An ended run's results, in place of its run so far.
        if kept.iter().any(|(n, _)| *n == power_reserve::FILE) {
            let _ = std::fs::remove_file(r.dir().join(power_reserve::FILE));
        }
        let mut files = vec![(MANIFEST, manifest.as_bytes())];
        files.extend(kept.iter().map(|(n, b)| (*n, b.as_slice())));
        // With no new full-wind result (including a 24-hour half), preserve
        // the earlier result file for comparison, as Save Again always has.
        let begun = match streamed {
            Streamed::No => r.begin_save(parent, &self.bench.take.calibre, result.as_ref(), &files),
            Streamed::Yes => {
                r.begin_stream_save(parent, &self.bench.take.calibre, result.as_ref(), &files)
            }
        };
        let pending = match begun {
            Ok(p) => p,
            Err(e) => {
                let own = (self.bench.session.saved_to()).filter(|t| t.parent() == Some(parent));
                let into = own.unwrap_or(parent);
                let into = into.to_path_buf();
                return self.save_failed(streamed, &into, e.to_string());
            }
        };
        // A saved take's calibre is among the recent ones.
        let c = self.bench.take.calibre.clone();
        self.cal.remember(&c);
        let dest = pending.dest().to_path_buf();
        self.bench.keeping.copied = pending.copied();
        let spawned = std::thread::Builder::new()
            .name("saving".into())
            .spawn(move || pending.write());
        match spawned {
            Ok(thread) => {
                if let (Streamed::No, Some(t)) = (streamed, self.bench.test.reserve.as_mut()) {
                    t.take_bph = t.read_on.as_ref().map(|on| on.bph);
                }
                self.bench.keeping.saving = Some(Saving {
                    thread,
                    dest,
                    parent: parent.to_path_buf(),
                    secs,
                    metadata,
                    rescan: false,
                    streamed,
                })
            }
            Err(e) => self.save_error(format!("Saving the recording failed: {e}"), e.to_string()),
        }
    }

    /// The take's results files, written beside its session.toml by both
    /// Save… and Save Analysis Only…: the positions test's, the Dynamic
    /// Poise Test's mark and the power reserve test's, when there are: a save
    /// calls [`Self::reserve_read_now`] first (#4058).
    pub(super) fn results_files(&self) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
        let about = self.guided_about();
        let mut files = Vec::new();
        let guided = self.bench.test.guided.as_ref();
        if let Some(mut k) = guided.and_then(|t| t.kept_so_far(&about)) {
            // A mask changed reads the test again, so its figures are on these.
            results_again::note_masks(&mut k, &self.take_manifest());
            let text = serde_json::to_string_pretty(&k)
                .map_err(|e| format!("Couldn't prepare {}: {e}", guided::RESULTS_FILE))?;
            files.push((guided::RESULTS_FILE, (text + "\n").into_bytes()));
        }
        // A Dynamic Poise Test's take is marked as one, so its row names the
        // test and never one stop's figures (#2002).
        let poise = |t: &guided::Test| t.kind == guided::Kind::Poise && t.has_results();
        if guided.is_some_and(poise) {
            // With its Wind and the test it was set against (#2672).
            files.push((library::POISE_TEST_FILE, self.poise_mark().text().into()));
        }
        // A long take's run read as one is never written into the take. A
        // running test's is its run so far (#4191); a cycled one's is a file
        // beside its sound already.
        let run = self.bench.test.reserve.as_ref().and_then(|t| {
            if t.running() && t.cycle.is_none() {
                return t.run_so_far(None, self.to_true());
            }
            t.results.clone()
        });
        if let Some(r) = run.filter(|r| r.source.is_test()) {
            let r = r.on_sound(|s| self.bench.session.sound_of(s));
            files.push((power_reserve::FILE, r.to_json().into_bytes()));
        }
        files.extend(self.test_marks_file());
        Ok(files)
    }

    /// While a save is being written, say so and refuse what would start
    /// another or throw the sound it is copying away.
    pub(super) fn saving_busy(&mut self) -> bool {
        // Asks waiting on a save go first: this one never jumps them.
        if !self.bench.keeping.after_save.is_empty() {
            self.info_msg("Saving into its take: wait until it is written.".into());
            return true;
        }
        // A take recording into its folder: its few seconds are written
        // first, then what was asked for goes ahead.
        let saving = &self.bench.keeping.saving;
        if saving.as_ref().is_some_and(|s| s.streamed == Streamed::Yes) {
            self.wait_for_save();
        }
        if self.bench.keeping.saving.is_none() {
            return false;
        }
        self.info_msg(
            "Saving: the sound so far is being copied into its take, so wait until it is done."
                .into(),
        );
        true
    }

    /// Whether `then` waits for a save into a take that is still being
    /// written (the first can copy a whole hour), the user's own or one of
    /// a take recording into its folder: it goes ahead once that is done,
    /// in the order asked, and the window carries on meanwhile rather than
    /// waiting on the copy, or refusing (#1216).
    pub(super) fn behind_save(&mut self, then: impl FnOnce(&mut Self) + Send + 'static) -> bool {
        if self.bench.keeping.after_save.is_empty() && self.bench.keeping.saving.is_none() {
            return false;
        }
        self.bench.keeping.after_save.push(Box::new(then));
        self.info_msg(GOES_AHEAD.into());
        true
    }

    /// The save being written, once it is done.
    pub(super) fn poll_saving(&mut self) {
        let saving = &self.bench.keeping.saving;
        if saving.as_ref().is_some_and(|s| s.thread.is_finished()) {
            self.wait_for_save();
        }
    }

    /// Wait for the save being written, if there is one, and say how it
    /// went.
    pub(super) fn wait_for_save(&mut self) {
        let Some(s) = self.bench.keeping.saving.take() else {
            return;
        };
        match s.thread.join() {
            Ok(Ok(copy)) => {
                self.bench.keeping.stream_wait = None;
                if let Some(r) = self.bench.session.recorder.as_mut() {
                    r.note_saved(&copy);
                    // Where the take is recording into, for the next start
                    // after a crash: the sound left here is there already.
                    if s.streamed == Streamed::Yes {
                        note_streamed(r.dir(), &copy.dir);
                    }
                }
                if s.streamed == Streamed::No {
                    let said = self.filing_waits(&copy.dir).unwrap_or_else(|| {
                        format!(
                            "Saved {} of sound in {}",
                            length_text(s.secs),
                            copy.dir.display()
                        )
                    });
                    self.done_msg(said);
                }
                // Why an earlier save of it failed holds no longer (#4060).
                let said = self.bench.keeping.save_said.take().map(|(said, _)| said);
                if said.is_some() && said.as_ref() == self.message.as_ref().map(|(m, _)| m) {
                    self.message = None;
                }
                self.bench.keeping.save_dir = s.parent.display().to_string();
                self.note_saved_in(&copy.dir);
                // A take saved with listening stopped is whole: the command
                // the user set runs on it. A take saving into its folder as
                // it goes isn't yet.
                if s.streamed == Streamed::No && !self.running() {
                    self.run_after_save_command(&copy.dir);
                }
                self.read_test_again(&copy.dir, s.streamed);
                self.bench.session.mark_saved(s.secs, copy.dir, s.metadata);
                self.reserve_write_owed();
                if s.rescan {
                    self.scan_library();
                }
            }
            Ok(Err(e)) => self.save_failed(s.streamed, &s.dest, e.to_string()),
            Err(_) => self.save_failed(s.streamed, &s.dest, "it stopped part way".into()),
        }
    }

    /// Settings > General > Run After Saving a Take, on the take saved in
    /// `dir`. Only a command that can't be started at all (no shell) says
    /// so here; one that fails, a mistyped one included, shows only in the
    /// app's log.
    pub(super) fn run_after_save_command(&mut self, dir: &Path) {
        if let Err(e) = crate::after_save::run(&self.after_save_command, dir) {
            self.error(format!(
                "The command set to run after saving couldn't be started: {e}"
            ));
        }
    }

    /// What was asked while a take's save into its folder was written,
    /// in the order asked, once no save is. One that starts a save of its
    /// own (a Stop's) holds the rest until that is written too.
    pub(super) fn run_after_save(&mut self) {
        while self.bench.keeping.saving.is_none() && !self.bench.keeping.after_save.is_empty() {
            let mut rest = std::mem::take(&mut self.bench.keeping.after_save);
            rest.remove(0)(self);
            rest.append(&mut self.bench.keeping.after_save);
            self.bench.keeping.after_save = rest;
        }
    }

    /// A save that failed says so. A take recording into its folder tries
    /// again a minute later, its sound kept here meanwhile; a quit waiting
    /// on the save stays open. Once the take is stopped, its Stop's save
    /// waiting its turn holds all its sound, so it alone answers for the
    /// take and the quit: the pause can take the hour from under a copy
    /// still under way (#1230).
    pub(super) fn save_failed(&mut self, streamed: Streamed, dest: &Path, e: String) {
        if streamed == Streamed::Yes && !self.running() && !self.bench.keeping.after_save.is_empty()
        {
            return applog::info(&format!(
                "a save into {} failed after the Stop, whose save follows: {e}",
                dest.display()
            ));
        }
        self.look_at_saved_copy();
        // A move waiting for it is off, or its message would hide this one.
        (self.watches_view.moves_waiting).retain(|(take, _)| !dest.starts_with(take));
        if streamed == Streamed::Yes {
            // The promise holds only while the take records: once its
            // recording has failed, nothing is tried again (#1380).
            if self.bench.session.recording_fault().is_some() {
                self.stay_open();
                return self.error(format!(
                    "Couldn't add the sound to {}: {e}. The sound not yet added is kept in \
                     the recovery folder.",
                    dest.display()
                ));
            }
            self.bench.keeping.stream_wait = Some(Instant::now());
            let said = format!(
                "Couldn't add the sound to {}: {e}. It is kept here, and tried again in a \
                 minute.",
                dest.display()
            );
            return self.save_error(said, e);
        }
        // A copy elsewhere that failed takes nothing from the take.
        if (self.bench.session.saved_to()).is_none_or(|t| t == dest) {
            self.bench.keeping.stream_wait = Some(Instant::now());
        }
        self.keep_cycle_results();
        self.save_error(format!("Saving the recording failed: {e}"), e)
    }

    /// Open Report a Problem with the sound the app has: the live
    /// session's, or the recording open.
    pub(super) fn open_report(&mut self) {
        // A take opened from outside Watches can name a watch of its own.
        timegrapher_core::redact::know_watch(&self.bench.take.watch);
        let shown = report::Shown {
            bph: self.bench.take.bph,
            lift_deg: self.bench.take.lift_deg,
            app: serde_json::json!({
                "reading": self.reading(),
                "showing": self.bench.recording.source_label,
                "watch": self.bench.take.watch.trim(),
                "calibre": self.bench.take.calibre,
                "position": self.reported_position(),
                "bph_set": self.bench.take.bph,
                "lift_deg": self.bench.take.lift_deg,
                "averaging_s": self.bench.take.average_s,
                "at_s": self.latest_s(),
                // Stretches masked out on the strip, in the session's
                // seconds, so an analysis of the excerpt can leave them out too.
                "masked": self.bench.take.masked,
            }),
        };
        let source = self.report_source();
        self.report.show(report::Kind::Bug, source, shown);
    }

    fn report_source(&mut self) -> Option<report::Source> {
        if self.bench.session.mic() {
            let r = self.bench.session.recorder.as_mut()?;
            let _ = r.flush();
            let total = r.duration_s();
            let about = std::fs::read_to_string(r.dir().join("session.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            return (total >= 1.0).then(|| report::Source {
                files: r.segment_paths(),
                total_s: total,
                name: "this session".into(),
                live: true,
                end_s: total,
                about,
                cfg: None,
                kept: None,
            });
        }
        let path = PathBuf::from(self.bench.recording.file_path.trim());
        if self.bench.recording.file_path.trim().is_empty() || !path.exists() {
            return None;
        }
        let manifest = read_manifest(&path).ok().flatten();
        if checkpoint::is_kept(&path) {
            return Some(report::Source {
                files: Vec::new(),
                total_s: 0.0,
                name: capture_label(&path),
                live: false,
                end_s: 0.0,
                about: serde_json::Value::Null,
                cfg: None,
                kept: Some(path),
            });
        }
        // How the take was read, so its beats come from what was found.
        let cfg = take_entry(&path, manifest.as_ref())
            .ok()
            .map(|o| self.entry_settings(&o.1).stream);
        let files = recordings_in(&path).ok()?;
        let mut total = 0.0;
        for f in &files {
            let i = timegrapher_core::audio::info(f).ok()?;
            total += i.frames? as f64 / i.sample_rate as f64;
        }
        // The five minutes up to the strip's newest edge, when the strip
        // has been moved back; else the start.
        let end = match self.bench.panes_view.strip_end {
            Some(_) if self.bench.recording.live.is_some() => self.strip_end_s(),
            _ => report::SPAN_S,
        }
        .clamp(report::SPAN_S.min(total), total);
        let about = std::fs::read_to_string(
            if path.is_dir() {
                path.clone()
            } else {
                path.parent()?.to_path_buf()
            }
            .join(MANIFEST),
        )
        .map(serde_json::Value::String)
        .unwrap_or_default();
        Some(report::Source {
            files,
            total_s: total,
            name: capture_label(&path),
            live: false,
            end_s: end,
            about,
            cfg,
            kept: None,
        })
    }

    /// The session file for the take being kept: the watch, its calibre
    /// (with the wheels of a custom one), the lift angle and beat rate, and
    /// one entry per stretch in one position, in seconds into the sound
    /// saved, which `timegrapher session` reads as well. Each entry starts
    /// once its position has settled, and says `settle_s = 0` so that
    /// nothing is skipped twice: the command line reads the seconds the
    /// app's table read.
    pub(super) fn take_manifest(&self) -> Manifest {
        let mut m = self.manifest_header();
        // The stretches masked out, in the saved sound's own time. Every
        // entry lists them all, so each comes back when the take is
        // opened, even one in a settling gap; `timegrapher session`
        // counts only the part inside an entry's stretch. One still open
        // (the stand turning, held or not known where) is masked so far.
        let before = self.before_first_turned();
        let masked = timegrapher_core::session::with_holes(&self.masked_drawn(), before.as_slice());
        let masked: Vec<[f64; 2]> = masked
            .into_iter()
            .filter_map(|(a, b)| {
                Some([
                    self.bench.session.audio_of(a)?,
                    self.bench.session.audio_of(b)?,
                ])
            })
            .filter(|m| m[1] > m[0])
            .collect();
        // The positions in the saved sound's own time (the sound leaves
        // out the pauses the session's clock counts), and the wind (#1665).
        let wind_h = self.entry_wind_h();
        m.recordings = self
            .bench
            .session
            .take_ranges()
            .into_iter()
            .map(|(start_s, end_s, code)| RecordingEntry {
                file: ".".into(),
                position: self.listed_code(code),
                wind_h,
                clock: Some("clock.csv".into()),
                start_s,
                end_s,
                settle_s: Some(0.0),
                masked: masked.clone(),
                ..Default::default()
            })
            .collect();
        // A Positions Test's own stretches (after its settling, for its
        // measuring time), so `timegrapher session` reads the seconds its
        // table showed.
        // A Complication Test's stretches say which is Off and which On,
        // so its results come back when the take is opened (#1620).
        let step = |i: usize| {
            self.bench
                .test
                .guided
                .as_ref()
                .filter(|t| t.kind == guided::Kind::Complication)
                .and_then(|_| timegrapher_core::complication::ORDER.get(i))
                .map(|s| s.saved_name().to_string())
        };
        let test: Vec<RecordingEntry> = self
            .bench
            .test
            .guided
            .as_ref()
            .map_or(&[][..], |t| t.stretches())
            .iter()
            .enumerate()
            .filter_map(|(i, &(pos, from, to))| {
                let (start_s, end_s) = (
                    self.bench.session.audio_of(from)?,
                    self.bench.session.audio_of(to)?,
                );
                Some(RecordingEntry {
                    complication: step(i),
                    file: ".".into(),
                    position: Some(pos.code().to_string()),
                    wind_h,
                    clock: Some("clock.csv".into()),
                    start_s: Some(start_s),
                    end_s: Some(end_s),
                    settle_s: Some(0.0),
                    masked: masked.clone(),
                    ..Default::default()
                })
            })
            .collect();
        if test.is_empty() {
            // What was recorded under any painting, in the sound's time.
            m.recorded = self
                .bench
                .session
                .recorded_ranges()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(start_s, end_s, code)| {
                    Some(RecordedPosition {
                        position: self.listed_code(code)?,
                        start_s,
                        end_s,
                        file: None,
                    })
                })
                .collect();
        } else {
            m.recordings = test;
        }
        m
    }

    /// Give the recorder the readings the test's stand flagged, so the
    /// copy about to be saved keeps them in its `session.json` (#3053), in
    /// seconds into its sound as [`Self::take_manifest`]'s entries.
    pub(super) fn keep_stand_notes(&mut self) {
        let Some(test) = &self.bench.test.guided else {
            return;
        };
        let stretches = test.stretches().iter().enumerate();
        let notes = stretches
            .filter_map(|(i, &(_, from, to))| {
                Some(StandNote {
                    start_s: Some(self.bench.session.audio_of(from)?),
                    end_s: Some(self.bench.session.audio_of(to)?),
                    ..test.stand_flag(i)?
                })
            })
            .collect();
        if let Some(r) = &mut self.bench.session.recorder {
            r.set_stand_notes(notes);
        }
    }

    /// What a take's session file says about the watch: its name, calibre
    /// (with the wheels and escapement of a custom one), beat rate and lift
    /// angle, and whether that lift was chosen or assumed.
    pub(super) fn manifest_header(&self) -> Manifest {
        let mut m = Manifest {
            watch: (!self.bench.take.watch.trim().is_empty())
                .then(|| self.bench.take.watch.trim().to_string()),
            calibre: (!self.bench.take.calibre.is_empty()).then(|| self.bench.take.calibre.clone()),
            // On Auto, a guided test's take names the rate its positions
            // were measured at, not the one heard at the save (#2375).
            bph: self.bench.take.bph.or_else(|| self.guided_bph()),
            lift: Some(self.bench.take.lift_deg),
            lift_known: Some(self.lift_known()),
            escapement: self.escapement_kept(),
            usb_whine: (!self.bench.take.usb_whine.is_off()).then_some(self.bench.take.usb_whine),
            plan_run: self.bench.take.plan_link.clone(),
            ..Default::default()
        };
        if let Some(w) = self.cal.custom_wheels(&self.bench.take.calibre) {
            m.wheels = w.into_iter().collect();
        }
        m
    }

    /// A take opened: a Positions Test's known by `positions-test.json`
    /// beside it, and a Power Reserve Test's results back from
    /// `power-reserve.json`, so its pane shows the run.
    pub(super) fn load_reserve(&mut self, path: &Path) {
        let dir = take_dir(path).unwrap_or(path);
        self.bench.test.positions_take = timegrapher_core::library::is_positions_test(dir);
        self.load_saved_test(dir);
        self.load_saved_complication(dir);
        // A test's take opens on its results.
        if self.bench.test.positions_take {
            self.reveal_pane(Pane::PositionsTest);
        }
        let mut r = match power_reserve::read_in(dir) {
            Ok(Some(r)) => r,
            Ok(None) => return,
            Err(e) => {
                self.bench.test.reserve_unread = true;
                return self.error(e);
            }
        };
        // A cycled run names several positions there: it began in its
        // first visit's (Felix 39 on #3066).
        let first = (r.cycle.as_ref()).and_then(|c| c.visits.first());
        let named = first.map_or(r.position.as_str(), |v| v.position.as_str());
        let position = Position::from_name(named).unwrap_or(self.bench.take.position);
        // Moved to a watch with another lift angle or escapement, or saved
        // with other masks: its hours are read again once the take's beats
        // are in ([`reserve_again`], #4289, #4342), but for a take with
        // sound gone.
        let now = power_reserve::ReadAt {
            lift_deg: self.bench.take.lift_deg,
            escapement: self.escapement(),
            masked: self.bench.take.masked.clone(),
        };
        let off_sound = timegrapher_core::recorder::sound_gone_at_s(dir).is_some();
        let hours_due = r.to_read_again(Some(&now), off_sound);
        let mut t = reserve::Test::new(position, r.sound_kept, r.started_utc.clone(), 0.0);
        t.ending = Some(r.ending);
        t.saved = Some(dir.to_path_buf());
        t.hours_due = hours_due;
        t.off_sound = off_sound;
        let h = reserve::run_h(&r.hours, false, self.bench.panes_view.reserve_shown());
        t.results = Some(r);
        self.bench.test.reserve = Some(t);
        self.reserve_cycle_card();
        self.reveal_pane(Pane::PowerReserve);
        // The run's charts and table, not the line before a test.
        grow_row(
            &mut self.bench.panes_view.panes.tiles,
            Pane::PowerReserve,
            h,
        );
    }

    /// Take what a session file says about a recording: the watch, its
    /// calibre (a custom one is added to the custom calibres from its wheels),
    /// the lift angle and beat rate. Returns the positions it lists through
    /// the recording, oldest first, and the settling before each: a gap
    /// between one position's end and the next one's start. An open of a
    /// take puts it in place with [`Self::apply_take_manifest`]; the tests
    /// ask it here.
    #[cfg(test)]
    pub(super) fn apply_manifest(
        &mut self,
        m: &Manifest,
        entries: &[RecordingEntry],
        duration_s: Option<f64>,
    ) -> (Stretches, Vec<(f64, f64)>) {
        self.apply_manifest_placed(m, entries, duration_s, None)
    }

    /// [`Self::apply_manifest_placed`] for the take opened at `path`, the
    /// one way every open of a take puts its session file in place (a
    /// folder of sound files, one file, a take kept as its analysis):
    /// then on Auto where it was recorded on Auto, as every reader of the
    /// take reads it (core's `set_rate::read_as_recorded`, Peter on
    /// #2357). Its session file's beat rate was then Auto's guess, and its
    /// calibre's not the one chosen. Nothing is given at open, so
    /// core's `set_rate::recorded_on_auto` alone decides here.
    fn apply_take_manifest(
        &mut self,
        path: &Path,
        m: &Manifest,
        entries: &[RecordingEntry],
        duration_s: Option<f64>,
        layout: Option<&[EntryWindow]>,
    ) -> (Stretches, Vec<(f64, f64)>) {
        let out = self.apply_manifest_placed(m, entries, duration_s, layout);
        let dir = timegrapher_core::take_path::folder(path);
        // Under the take's table again (#3053).
        let notes = dir.map(note::in_folder).unwrap_or_default();
        self.bench.take.stand_notes.extend(notes);
        self.bench.take.pending_settle_s = dir.and_then(timegrapher_core::recorder::settle_kept);
        if dir.is_some_and(timegrapher_core::set_rate::recorded_on_auto) {
            self.put_bph(None);
        }
        out
    }

    /// What the session file of the take opened from `path` says it is read
    /// with now, in place of what the bench has.
    pub(super) fn put_file_settings(&mut self, path: &Path) {
        let Ok(Some((m, _))) = timegrapher_core::take_path::take_of(path) else {
            return;
        };
        self.set_watch_setup(WatchSetup {
            watch: self.bench.take.watch.clone(),
            position: self.bench.take.position,
            ..Default::default()
        });
        self.put_manifest_settings(&m);
        let dir = timegrapher_core::take_path::folder(path);
        if dir.is_some_and(timegrapher_core::set_rate::recorded_on_auto) {
            self.put_bph(None);
        }
    }

    /// The calibre, escapement, filter, lift angle and beat rate the session
    /// file `m` gives, put on the bench.
    fn put_manifest_settings(&mut self, m: &Manifest) {
        if let Some(c) = &m.calibre {
            let wheels: Vec<(String, f64)> =
                m.wheels.iter().map(|(n, &p)| (n.clone(), p)).collect();
            if self.cal.adopt(c, &wheels) {
                self.cal.adopt_escapement(c, m.escapement);
            }
            self.set_calibre(c.clone());
        }
        // The file's own escapement, outranking the calibre's (#2313).
        self.bench.take.escapement_set = m.escapement;
        // Read through the filter it was recorded with (#3015).
        self.bench.take.usb_whine = m.usb_whine.unwrap_or_default();
        if m.lift.is_some() {
            // The lift by core's one rule, as `session` reads it (#2232):
            // a supplied lift stands, an assumed one gives way to the
            // calibre's, and an older file's is read by #685.
            let cal = m
                .calibre
                .as_deref()
                .and_then(|n| timegrapher_core::take::calibre_named(n, &self.cal.user));
            let lift = timegrapher_core::take::lift_setting(None, Some(m), cal.as_ref());
            self.set_lift(lift.lift_deg);
            self.bench.take.lift_context = (lift.lift_deg, lift.known);
        }
        if m.bph.is_some() {
            self.put_bph(m.bph);
        }
    }

    /// [`Self::apply_manifest`] for a take opened from a folder of several
    /// sound files, `layout` (core's [`folder_layout`], one window per
    /// entry) placing each on the strip: an entry for one of them gives its
    /// positions, settling and masks in seconds into its own file, so each
    /// is moved to where that file starts (#1154).
    pub(super) fn apply_manifest_placed(
        &mut self,
        m: &Manifest,
        entries: &[RecordingEntry],
        duration_s: Option<f64>,
        layout: Option<&[EntryWindow]>,
    ) -> (Stretches, Vec<(f64, f64)>) {
        if let Some(w) = &m.watch {
            self.bench.take.watch = w.clone();
        }
        // Saved again, a plan's take still names its run.
        self.bench.take.plan_link = m.plan_run.clone();
        // The readings a stand flagged, as takes kept them before #3191;
        // `apply_take_manifest` adds those kept now.
        self.bench.take.stand_notes = note::in_entries(entries);
        self.put_manifest_settings(m);
        self.put_masked(manifest_masks(entries, layout));
        self.bench.take.opened_masks = Some(self.bench.take.masked.clone());
        // Read again with the marks on show carried over: those are still
        // of the file as it was first opened.
        if self.bench.take.reread_with.is_none() {
            self.bench.take.file_marks = Some(FileMarks::of(entries, layout));
        }
        let (out, settles) = manifest_positions(m, entries, duration_s, layout);
        // What was recorded under any painting, loaded with the positions.
        self.bench.take.pending_recorded = recorded_of(m);
        self.bench.take.pending_joins = session_marks::joins(m, entries, layout);
        self.bench.take.pending_ends = ends_of(listed_in(m, entries, duration_s, layout), m);
        if let Some(&(_, p)) = out.first() {
            self.bench.take.position = p;
        }
        (out, settles)
    }

    /// A take in a watch whose session file names no calibre (one kept
    /// from Quick Listen by an older app) opens with the watch's details.
    pub(super) fn watch_fills_in(&mut self, take: &Path, m: &Manifest) {
        let w = match &self.library {
            Ok(Some(l)) => l.watch_of(take).map(|e| e.watch.clone()),
            _ => None,
        };
        if let Some(w) = w.filter(|w| library::watch_fills_in(m, w)) {
            self.take_watch_details(&w);
        }
    }

    /// Open a recording, analysed whole. With `ask`, unsaved sound from a
    /// microphone session is not thrown away without asking first.
    pub(super) fn open_recording(&mut self, path: &Path, ask: bool) {
        self.open_recording_as(path, ask, false);
    }

    /// Open a recording as `open_recording` does; with `no_watch`, no
    /// watch stays picked once it opens (Just Open It). Asked for by the
    /// user (`ask`), a take another tab has shows that tab instead.
    pub(super) fn open_recording_as(&mut self, path: &Path, ask: bool, no_watch: bool) {
        let p = match &self.library {
            Ok(Some(l)) => library::named_in(&l.root, path),
            _ => path.to_path_buf(),
        };
        let path = p.clone();
        let path = path.as_path();
        if ask && self.goes_to_its_tab(path) {
            return self.kept_opened();
        }
        // Once the save is written, this may be a tab not on show, and the
        // take opened in another meanwhile: then no tab turns (#3943).
        let after_save = move |a: &mut Self| match a.hidden.iter().any(|b| b.has_take(&p).is_some())
        {
            true => a.info_msg(format!("\"{}\" is already open.", capture_label(&p))),
            false => a.open_recording_as(&p, ask, no_watch),
        };
        if self.behind_save(after_save) {
            return;
        }
        if self.analysis_save_busy() || self.saving_busy() {
            return;
        }
        if ask
            && (self.note_alone()
                || (self.bench.session.mic() || self.marks_unsaved())
                    && self.needs_save_confirmation())
        {
            self.confirm = Some(Confirm::Open {
                path: path.to_path_buf(),
                no_watch,
            });
            return;
        }
        if self.start_batch(path) {
            self.pick_owner(no_watch);
        }
    }

    /// Pick the watch the take just opened is of, or Unsorted Takes,
    /// whatever was picked: the bar, the cards and Watches name it alike,
    /// and what is set on the cards goes to it, never to another (#3662).
    /// Not before it opens, so a take still heard keeps its watch if the
    /// open is called off. Sound found unsaved is of the watch it was
    /// heard with, or of none. Any other recording from outside stays to
    /// be kept in the watch picked (#1966), but with `no_watch` none stays
    /// picked, and the next Listen is a Quick Listen (Hugh).
    pub(super) fn pick_owner(&mut self, no_watch: bool) {
        let (Some(take), Ok(Some(l))) = (self.take_on_show(), &self.library) else {
            return;
        };
        let unsaved = timegrapher_core::recorder::recorded_setup(&take);
        let heard_with = |name: &str| {
            let mut named = (l.watches.iter()).filter(|e| e.watch.name == name);
            named.next().filter(|_| named.next().is_none())
        };
        let own = match (l.owner_of(&take), &unsaved) {
            (Some(e), _) if e.watch.id.is_empty() => watches_view::Picked::UNSORTED,
            (Some(e), _) => watches_view::Picked::watch(e.watch.id.clone()),
            (None, _) if no_watch => watches_view::Picked::NOTHING,
            (None, Some(setup)) => {
                // A saved take's session file says whose it is now (#4344).
                let now = read_manifest(&take).ok().flatten();
                let now = now.and_then(|(m, _)| m.watch).filter(|w| !w.is_empty());
                heard_with(now.as_ref().unwrap_or(&setup.watch))
                    .map_or(watches_view::Picked::NOTHING, |e| {
                        watches_view::Picked::watch(e.watch.id.clone())
                    })
            }
            (None, None) => return,
        };
        if self.watches_view.is_picked(&own) {
            return;
        }
        match own.watch {
            // Its next take is one of the watch.
            Some(_) => self.bench.recording.quick_listen = false,
            None => self.bench.take.mic_setup = Some(WatchSetup::default()),
        }
        self.watches_view.pick(own);
    }

    /// Play a recording through as if live, at its own speed. The app
    /// offers no replay; tests use it to feed the live path from a file
    /// without opening an input.
    #[cfg(test)]
    pub(super) fn start_replay(&mut self, path: &Path) {
        self.start_replay_at(path, 1.0);
    }

    /// Play a recording through as if live, `speed` times its own. A
    /// folder plays its files one after the other in the order it is
    /// analysed in, with the watch from its session file when it has one.
    #[cfg(test)]
    pub(super) fn start_replay_at(&mut self, path: &Path, speed: f32) {
        // Its settings read nothing again, as an open's don't (#1241).
        let outer = std::mem::replace(&mut self.bench.recording.opening, true);
        self.replay_at(path, speed);
        self.bench.recording.opening = outer;
    }

    #[cfg(test)]
    fn replay_at(&mut self, path: &Path, speed: f32) {
        // Refused before anything on show is stopped or its masks cleared.
        if let Some(why) = no_analysis_to_read(path) {
            return self.open_failed(why);
        }
        if let Ok(inner) = take_folder(path) {
            if checkpoint::is_kept(&inner) {
                return self.open_failed(format!(
                    "{} has had its sound removed, so it can't be played again. Open shows \
                     its readings.",
                    capture_label(&inner)
                ));
            }
            if let Some(why) = no_analysis_to_read(&inner) {
                return self.open_failed(why);
            }
        }
        self.stop();
        self.bench.take.pending_recorded = None;
        self.bench.take.pending_ends = Default::default();
        self.put_take_clock(None, None);
        self.put_take_breaks(None, None);
        self.put_masked(Vec::new());
        self.bench.take.masking = false;
        self.bench.take.brush = None;
        let inner = match take_folder(path) {
            Ok(p) => p,
            Err(e) => return self.open_failed(e),
        };
        let path = inner.as_path();
        // Reject a relevant invalid manifest before opening audio or a worker.
        let manifest = match read_manifest(path) {
            Ok(manifest) => manifest,
            Err(e) => return self.open_failed(e),
        };
        let files = match recordings_in(path) {
            Ok(f) => f,
            Err(e) => return self.open_failed(e),
        };
        let started = if path.is_dir() {
            let label = match files.len() {
                1 => format!("{} (1 file)", capture_label(path)),
                n => format!("{} ({n} files)", capture_label(path)),
            };
            capture::replay_files(&files, label)
        } else {
            capture::replay_file(path)
        };
        match started {
            Ok(c) => {
                let (stretches, settles) = match manifest {
                    Some((m, entries)) => {
                        self.keep_mic_setup();
                        self.set_watch_setup(WatchSetup::default());
                        self.bench.keeping.open_note = None;
                        let layout = folder_layout(path, &m, &entries);
                        let windows = layout.as_ref().map(|l| l.1.as_slice());
                        self.apply_take_manifest(path, &m, &entries, None, windows)
                    }
                    None => {
                        self.fresh_setup(path, &files);
                        Default::default()
                    }
                };
                if let Some(n) = order_warning(&files) {
                    self.bench.keeping.open_note =
                        Some(match self.bench.keeping.open_note.take() {
                            Some(o) => format!("{o} {n}"),
                            None => n,
                        });
                }
                if self.bench.recording.file_path.trim() != path.display().to_string() {
                    self.bench.recording.file_path = path.display().to_string();
                }
                self.reset_session(c.sample_rate, c.label.clone());
                self.bench.session.replay();
                self.bench.session.load(&stretches, &settles);
                let ends = std::mem::take(&mut self.bench.take.pending_ends);
                self.bench.session.load_ends(ends);
                if let Some((s, t)) = self.bench.take.pending_recorded.take() {
                    self.bench
                        .session
                        .load_recorded(&s, &t, self.bench.take.position);
                }
                if let (Some(live), Some(breaks)) = (
                    self.bench.recording.live.as_mut(),
                    self.bench.session.replay_breaks(),
                ) {
                    live.set_breaks(breaks);
                }
                self.mask_engine();
                self.bench.keeping.opened_path = path.display().to_string();
                c.set_speed(speed);
                self.bench.recording.capture = Some(c);
                if let Some(n) = self.bench.keeping.open_note.take() {
                    self.info_msg(n);
                }
            }
            Err(e) => self.open_failed(format!("Can't read {}: {e}", path.display())),
        }
    }

    /// A recording couldn't be opened: say why, and put the path box back
    /// to the one still shown.
    fn open_failed(&mut self, e: String) {
        self.error(e);
        if !self.bench.keeping.opened_path.is_empty() {
            self.bench.recording.file_path = self.bench.keeping.opened_path.clone();
        }
    }

    /// The microphone's watch set aside, the first time a recording is
    /// opened over it: in a pick held after Stop, where the stand turned
    /// the watch, for the next take (Walter 243 on #3263).
    fn keep_mic_setup(&mut self) {
        if self.bench.take.mic_setup.is_none() {
            let mut setup = self.watch_setup();
            setup.position = self.bench.take.next_position.unwrap_or(setup.position);
            self.bench.take.mic_setup = Some(setup);
        }
    }

    /// A recording with no session file starts from the defaults, never
    /// the last take's watch, with its position from the file's name when
    /// it carries one (reverso_DU_…), and a note saying so. Sound that
    /// was never saved starts from the watch it was heard with (#2376).
    fn fresh_setup(&mut self, path: &Path, files: &[PathBuf]) {
        self.bench.take.opened_masks = Some(Vec::new());
        self.bench.take.file_marks = Some(FileMarks::default());
        // No take of a plan's, nor flagged by a stand, whatever was on show
        // before (#3968).
        self.bench.take.plan_link = None;
        self.bench.take.stand_notes.clear();
        // No session file: read as the sound came (#3015).
        self.bench.take.usb_whine = Default::default();
        self.keep_mic_setup();
        if let Some(r) = timegrapher_core::recorder::recorded_setup(path) {
            // Cut off with its position not known: masked from there, as it
            // was when it was heard, a mask only a save writes (#3449).
            if let Some(end) = timegrapher_core::take_length::of_files(files) {
                self.put_masked(r.not_known(end));
                self.bench.take.opened_masks = Some(self.bench.take.masked.clone());
            }
            let lost = r.unplaced() && timegrapher_core::recorder::gone_before_s(path).is_none();
            self.put_recorded(r, path);
            if lost {
                self.add_open_note(
                    "Some of its sound is gone from the middle, so its positions aren't known.",
                );
            }
            return;
        }
        self.set_watch_setup(WatchSetup::default());
        let from_name =
            position_in_name(path).or_else(|| files.first().and_then(|f| position_in_name(f)));
        if let Some(p) = from_name {
            self.bench.take.position = p;
        }
        // Said as it opened: read again with the settings on show, they
        // aren't these any more (#4598).
        let first = self.bench.take.reread_with.is_none();
        self.bench.keeping.open_note = first.then(|| match from_name {
            Some(p) => format!(
                "No watch settings in the file: Calibre Not Set, Lift {DEFAULT_LIFT_DEG}°, \
                 {} from the file name.",
                p.label_in(self.position_names)
            ),
            None => format!(
                "No watch settings in the file: Calibre Not Set, Lift {DEFAULT_LIFT_DEG}°, \
                 Dial Up."
            ),
        });
    }

    pub(super) fn watch_setup(&self) -> WatchSetup {
        WatchSetup {
            watch: self.bench.take.watch.clone(),
            calibre: self.bench.take.calibre.clone(),
            escapement_set: self.bench.take.escapement_set,
            lift_deg: self.bench.take.lift_deg,
            lift_context: self.bench.take.lift_context,
            bph: self.bench.take.bph,
            auto_picked: self.bench.take.auto_picked,
            position: self.bench.take.position,
        }
    }

    /// Put a whole watch setup in place. Its beat rate is put with it, so
    /// a calibre in it reads nothing on show again (#1241).
    pub(super) fn set_watch_setup(&mut self, s: WatchSetup) {
        self.bench.take.watch = s.watch;
        let outer = std::mem::replace(&mut self.bench.recording.opening, true);
        self.set_calibre(s.calibre);
        self.bench.take.escapement_set = s.escapement_set;
        self.bench.recording.opening = outer;
        self.put_lift(s.lift_deg);
        self.bench.take.lift_context = s.lift_context;
        self.put_bph(s.bph);
        self.bench.take.auto_picked = s.auto_picked;
        self.bench.take.position = s.position;
    }

    /// Open `path`, read whole; false, saying why, when it can't be
    /// opened, with what is on show left as it was.
    pub(super) fn start_batch(&mut self, path: &Path) -> bool {
        self.analyse_whole(path, None)
    }

    /// Analyse `path` whole, as [`Self::start_batch`] does. Without a
    /// session file it starts from `carried`, else from the defaults. The
    /// settings it puts in place for it read nothing again, since it is
    /// about to be read with them.
    pub(super) fn analyse_whole(&mut self, path: &Path, carried: Option<WatchSetup>) -> bool {
        // The take still being recorded is closed first, to be read whole.
        let held = self.take_held().filter(|_| self.running());
        let mut close_error = None;
        if held.is_some_and(|h| take_folder(path).is_ok_and(|p| p.starts_with(h))) {
            close_error = self.stop_to_let_go();
        }
        // Refused before anything on show is stopped or changed (#3422).
        let take = match to_open(path, self.in_watches(path)) {
            Ok(t) => t,
            Err(e) => {
                self.open_failed(match close_error {
                    Some((closing, _)) => format!("{closing} {e}"),
                    None => e,
                });
                return false;
            }
        };
        let close_error = close_error.or_else(|| self.stop_to_let_go());
        let outer = std::mem::replace(&mut self.bench.recording.opening, true);
        self.open_whole(take, carried);
        self.bench.recording.opening = outer;
        if close_error.is_some() {
            self.message = close_error;
        }
        true
    }

    fn open_whole(&mut self, take: ToOpen, carried: Option<WatchSetup>) {
        let carried_masks = self.clear_for_open(carried.is_some());
        let path = take.path.as_path();
        // On show from here on, not while the open is still asked about:
        // Cancel leaves what is on show as it was (#3576).
        self.bench.recording.input = Input::File;
        let (manifest, opening) = (take.manifest, take.opening);
        if self.bench.recording.file_path.trim() != path.display().to_string() {
            self.bench.recording.file_path = path.display().to_string();
        }
        let (files, info) = match take.kept {
            Kept::Sound(files, info) => (files, info),
            Kept::Analysis(header, note) => {
                return self.open_analysis_only(path, manifest, opening, *header, note)
            }
        };
        let order_note = order_warning(&files);
        // What the take's session file says: the watch, calibre, lift
        // angle, beat rate and positions, before the analysis uses them.
        // Nothing carries over from the take before.
        self.open_setup(manifest.is_some(), carried, path, &files);
        let mut recordings = Vec::new();
        let (stretches, settles) = match manifest {
            Some((m, entries)) => {
                let length = info.frames.map(|f| f as f64 / f64::from(info.sample_rate));
                let layout = folder_layout(path, &m, &entries);
                recordings = recordings_in_layout(path, &entries, &layout);
                let length = length.filter(|_| files.len() == 1);
                let windows = layout.as_ref().map(|l| l.1.as_slice());
                let out = self.apply_take_manifest(path, &m, &entries, length, windows);
                self.watch_fills_in(path, &m);
                if let Some(to) = m.placed_to_s {
                    self.add_open_note(timegrapher_core::recorder::SOUND_GONE);
                    // Nor are the masks after that of what is on the strip.
                    let masked = self.bench.take.masked.iter().filter(|m| m.0 < to);
                    self.put_masked(masked.map(|m| (m.0, m.1.min(to))).collect());
                    self.bench.take.opened_masks = Some(self.bench.take.masked.clone());
                    // Not one of its positions known, it is in none but
                    // where it is painted.
                    if out.0.is_empty() {
                        self.bench.take.pending_ends = (Some(f64::NEG_INFINITY), Vec::new());
                    }
                    let end = timegrapher_core::take_length::of_files(&files);
                    if let Some(end) = end.filter(|_| out.0.is_empty()) {
                        self.put_masked(vec![(0.0, end)]);
                        self.bench.take.opened_masks = Some(self.bench.take.masked.clone());
                    }
                }
                out
            }
            None => {
                let length = info.frames.map(|f| f as f64 / f64::from(info.sample_rate));
                self.recorded_positions(path, length)
            }
        };
        // Read again for a new beat rate: the settings as they were, not
        // as the take saved them.
        if let Some(s) = self.bench.take.reread_with.take() {
            self.set_watch_setup(s);
        }
        if let Some(m) = carried_masks {
            self.put_masked(m);
        }
        if let Some(n) = &order_note {
            self.add_open_note(n);
        }
        if let Some(n) = session_marks::not_used(path, &files) {
            self.add_open_note(&n);
        }
        let label = take_label(path, files.len());
        let settings = self.shown_entry_settings(&opening.1);
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let name = |p: &PathBuf| capture_label(p);
        let (count, first, last) = (files.len(), name(&files[0]), name(&files[files.len() - 1]));
        let inputs = self.inputs_for(&stretches, &settles);
        open_in_background(
            opening,
            settings,
            tx,
            progress.clone(),
            cancel.clone(),
            None,
            inputs,
        );
        self.bench.keeping.opened_path = path.display().to_string();
        self.reset_session(info.sample_rate, label.clone());
        self.load_reserve(path);
        self.read_afresh();
        self.bench.take.recordings = recordings;
        self.bench.recording.batch = Some(Batch {
            rx,
            progress,
            cancel,
            duration_s: info.frames.map(|f| f as f64 / info.sample_rate as f64),
            label,
            started: Instant::now(),
            files: count,
            first,
            last,
            stretches,
            settles,
            order_note,
        });
    }

    /// Clear what the take before marked, before opening another. Masks
    /// carried with the settings (`carried`) come back once it opens; they
    /// are returned.
    fn clear_for_open(&mut self, carried: bool) -> Option<Vec<(f64, f64)>> {
        if self.bench.take.reread_with.is_none() {
            self.bench.take.pick_unread = false;
            self.bench.take.carried_positions = None;
            // Nor are its saved positions the next take's, should that
            // one fail while it is read.
            self.bench.take.opened_positions = None;
        }
        self.bench.take.pending_recorded = None;
        self.bench.take.pending_joins.clear();
        self.bench.take.pending_settle_s = None;
        self.bench.take.pending_ends = Default::default();
        // Masks carried with the settings stay; anything else opened
        // starts with what its session file masks.
        let carried_masks = carried.then(|| self.bench.take.masked.clone());
        self.put_masked(Vec::new());
        if carried_masks.is_none() {
            self.bench.take.masking = false;
            self.bench.take.brush = None;
        }
        carried_masks
    }

    /// The watch setup an opened take starts from: what its session file
    /// says (applied after this), else `carried`, else fresh defaults.
    fn open_setup(
        &mut self,
        has_manifest: bool,
        carried: Option<WatchSetup>,
        path: &Path,
        files: &[PathBuf],
    ) {
        if !has_manifest {
            match carried {
                Some(s) => {
                    self.keep_mic_setup();
                    self.set_watch_setup(s);
                    self.bench.keeping.open_note = None;
                }
                None => self.fresh_setup(path, files),
            }
        } else {
            self.keep_mic_setup();
            self.set_watch_setup(WatchSetup::default());
            self.bench.keeping.open_note = None;
        }
    }

    /// Add `n` to the note shown about the take just opened.
    fn add_open_note(&mut self, n: &str) {
        self.bench.keeping.open_note = Some(match self.bench.keeping.open_note.take() {
            Some(o) => format!("{o} {n}"),
            None => n.to_string(),
        });
    }

    /// Open a take kept as its analysis alone: its beats, amplitude
    /// windows and profiles read from `analysis/` in the background, then
    /// shown as an analysed recording is.
    fn open_analysis_only(
        &mut self,
        path: &Path,
        manifest: Option<(Manifest, Vec<RecordingEntry>)>,
        opening: (PathBuf, Manifest),
        header: analysis_take::Header,
        note: Option<String>,
    ) {
        self.keep_mic_setup();
        self.set_watch_setup(WatchSetup::default());
        self.bench.keeping.open_note = note;
        let (m, entries) = manifest.unwrap_or_default();
        let (stretches, settles) =
            self.apply_take_manifest(path, &m, &entries, Some(header.duration_s), None);
        self.watch_fills_in(path, &m);
        // A rate set where its beats were read at another, by an earlier
        // version or a move to a watch: the one they were read at (#4079).
        if self.bench.take.bph.is_some() {
            self.put_bph(Some(header.bph));
        }
        let label = self.kept_label(path, &capture_label(path));
        // Its beats, its own clock log with its USB lines' figure as
        // measured when it was kept, and the breaks its session.json
        // lists, read by core as `timegrapher session` reads such a take.
        let settings = self.shown_entry_settings(&opening.1);
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let duration_s = header.duration_s;
        let inputs = self.inputs_for(&stretches, &settles);
        open_in_background(
            opening,
            settings,
            tx,
            progress.clone(),
            cancel.clone(),
            Some(duration_s),
            inputs,
        );
        self.bench.keeping.opened_path = path.display().to_string();
        self.reset_session(header.sample_rate, label.clone());
        self.load_reserve(path);
        self.bench.keeping.no_sound = Some(Vec::new());
        self.read_afresh();
        self.bench.recording.batch = Some(Batch {
            rx,
            progress,
            cancel,
            duration_s: Some(duration_s),
            label,
            started: Instant::now(),
            files: 0,
            first: String::new(),
            last: String::new(),
            stretches,
            settles,
            order_note: None,
        });
    }

    /// Stop listening, and any analysis under way. A
    /// microphone session pauses, so it can carry on or be saved.
    pub(super) fn stop(&mut self) {
        if self
            .bench
            .recording
            .capture
            .as_ref()
            .is_some_and(|c| !c.is_file)
        {
            self.pause();
        } else if matches!(
            self.bench.session.state(),
            session::State::Replaying | session::State::Analysing
        ) {
            let now = self
                .bench
                .recording
                .live
                .as_ref()
                .map_or(0.0, |l| l.duration_s());
            let _ = self.bench.session.stop(now);
        }
        self.drop_opening();
        self.release_capture();
        self.bench.recording.batch = None;
    }

    /// [`Self::stop`] what is about to be let go. A failed close leaves
    /// files behind: what it says is given back, to be shown once what
    /// comes next is in place (#3522); none where the recording had failed
    /// before, and said so then. A take in its folder takes its last
    /// seconds first, as at a quit, unless the user said they may go
    /// (Vernon 416 on #3956).
    pub(super) fn stop_to_let_go(&mut self) -> Option<(String, bool)> {
        self.message_past();
        self.stop();
        if !self.said_may_go() {
            self.save_last_seconds();
        }
        let failed = self.bench.session.recording_fault().is_some();
        self.message.clone().filter(|_| failed)
    }

    /// Add the seconds a stopped take lacks to where it was saved, by hand
    /// too, and wait: never to one known gone, nor a first save (#3897).
    pub(super) fn save_last_seconds(&mut self) {
        let saved = self.bench.session.saved_to().is_some();
        if saved && self.unsaved_s() > 0.0 && !self.saved_copy_gone() {
            self.save_again();
            self.wait_for_save();
        }
    }

    /// Cancel the opening under way: nothing is opened, and the window no
    /// longer says Opening (#1220).
    pub(super) fn cancel_open(&mut self) {
        // Nothing of the take is left: the watch's setup from before the
        // open comes back, and there is no take to save (#1238).
        self.bench.recording.input = Input::File;
        self.new_session();
    }

    pub(super) fn error(&mut self, m: String) {
        applog::error(&m);
        self.say(plain_error(&m), true);
    }

    /// Put `m` on the status bar as said by the bench on show, or by the
    /// one the app works on now ([`Self::with_bench`]).
    pub(super) fn say(&mut self, m: String, error: bool) {
        self.message = Some((m, error));
        self.message_from = Some(self.tab_of(&self.bench));
        self.bench.stopped_why = None;
    }

    /// Whatever the status bar said is past, why the bench stopped too.
    pub(super) fn message_past(&mut self) {
        self.message = None;
        self.bench.stopped_why = None;
    }

    /// The message as the tab on show reads it: one that another tab's
    /// bench said is led by that tab's name, "Bravo: Saved…" (#3992), and
    /// comes after why this tab's bench stopped by itself (#4372). Two
    /// waiting for their microphones each give their own (#4791).
    pub(super) fn message_here(&self) -> Option<(String, bool)> {
        let own = self.tab_of(&self.bench);
        let own_said = self.message_from.as_ref() == Some(&own);
        let said = self.message.clone().map(|(m, error)| {
            let from = (self.message_from.as_ref())
                .filter(|_| !own_said)
                .map(|f| self.name_of(f))
                .filter(|f| !m.starts_with(f.as_str()));
            (from.map_or(m.clone(), |f| format!("{f}: {m}")), error)
        });
        let said = self.own_stall().map(|m| (m, false)).or(said);
        let Some(why) = self.bench.stopped_why.clone() else {
            return said;
        };
        match said {
            Some(said) if own_said && said.0.starts_with(&why.0) => Some(said),
            Some(said) => Some(said_after(why, said)),
            None => Some(why),
        }
    }

    pub(super) fn info_msg(&mut self, m: String) {
        applog::info(&m);
        self.say(m, false);
    }

    /// Say why the bench's take couldn't be saved, until a save of it works.
    pub(super) fn save_error(&mut self, m: String, why: String) {
        self.error(m);
        self.bench.keeping.save_said = self.message.as_ref().map(|(m, _)| (m.clone(), why));
        self.quit_save_failed |= self.stay_open();
    }

    /// Say that a stand's or the input's failure stopped what listened,
    /// and why, or that a test plan stopped (#4158), or that the reading crashed as listening ended (#4097).
    pub(super) fn stand_error(&mut self, m: String) {
        self.error(m);
        self.bench.stopped_why = self.message.clone();
    }

    /// Say that the take is saved, or its test read again. Why a bench
    /// stopped by itself ([`bench::Bench::stopped_why`]) stays while it is
    /// on the status bar, or was said by this bench, `m` after it in place
    /// of any such line before (#3742). Any other message goes: a save that
    /// works puts right the one that failed.
    pub(super) fn done_msg(&mut self, m: String) {
        let own = self.tab_of(&self.bench);
        let here = self.bench.stopped_why.clone();
        let shown = (self.benches())
            .find(|b| self.message_from.as_ref() == Some(&self.tab_of(b)))
            .and_then(|b| b.stopped_why.clone())
            .filter(|(why, _)| (self.message.as_ref()).is_some_and(|(all, _)| all.starts_with(why)))
            .zip(self.message_from.clone());
        self.info_msg(m.clone());
        self.bench.stopped_why = here.clone();
        if let Some((why, from)) = shown.or(here.zip(Some(own.clone()))) {
            // Another tab's line under it names its own tab.
            let m = match from == own {
                true => m,
                false => format!("{}: {m}", self.name_of(&own)),
            };
            self.message = Some(said_after(why, (m, false)));
            self.message_from = Some(from);
        }
    }

    pub(super) fn refuse_faulted_recording(&mut self) -> bool {
        if let Some(fault) = self.bench.session.recording_fault() {
            self.error(fault.description());
            true
        } else {
            false
        }
    }

    /// The recording failed (a full disk, say): listening stops, its sound
    /// is left for recovery, and the take can't be saved again. A Power
    /// Reserve Test running ends there, its results kept with that ending;
    /// a save into the take's folder that failed before isn't tried again,
    /// and the take's row in Watches reads what its folder holds (#1380).
    pub(super) fn recording_failed(&mut self, reason: String) {
        // Release the input before attempting any remaining close/flush work.
        self.release_capture();
        let now = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s());
        if self.bench.session.state() == session::State::Listening {
            // Most often the same full disk again: for the log alone.
            if let Ok(Err(e)) = self.bench.session.pause(now) {
                applog::info(&format!("closing the kept sound also failed: {e}"));
            }
        }
        self.bench.session.recording_failed(now, reason);
        self.bench.keeping.stream_wait = None;
        self.reserve_failed();
        if self.guided_running() {
            self.stop_test();
        }
        self.scan_library();
        if let Some(fault) = self.bench.session.recording_fault() {
            applog::info(&format!(
                "recording failed; its files stay in {}",
                fault.recovery_dir.display()
            ));
            self.error(fault.description());
        }
    }

    /// Take in whatever audio has arrived.
    pub(super) fn poll(&mut self) {
        self.bench_frame(true);
        self.poll_wav_keep();
    }

    /// One block of a capture, or a break core's gap rule found before the
    /// next: saved and read.
    pub(super) fn take_live(&mut self, l: Live) -> Result<(), CaptureFailure> {
        let counts = &mut self.bench.recording.counts;
        match &l {
            Live::Block(b) => counts.arrived(b.at),
            Live::Late | Live::Cut => {}
            Live::Break(_) | Live::Dropped(_) | Live::Glitch => counts.broke(l.lost_s()),
        }
        let taken = self.take_block(l);
        self.follow_rebuild();
        taken
    }

    fn take_block(&mut self, l: Live) -> Result<(), CaptureFailure> {
        let card = self.scope_card();
        let (Some(cap), Some(live)) = (
            self.bench.recording.capture.as_ref(),
            self.bench.recording.live.as_mut(),
        ) else {
            return Ok(());
        };
        // Late sound starts with a break of no time lost, said with the
        // one at its end.
        let gap = l.lost_s();
        let said = match l {
            Live::Break(_) => Some(break_text(gap, false)),
            Live::Dropped(_) => Some(break_text(gap, true)),
            Live::Glitch => Some(timegrapher_core::breaks::GLITCH_TEXT.to_string()),
            Live::Block(_) | Live::Late | Live::Cut => None,
        };
        let b = match l {
            Live::Block(b) => b,
            Live::Break(_) | Live::Dropped(_) | Live::Late | Live::Cut | Live::Glitch => {
                // The computer slept or the input stalled: carry on, as
                // after a pause, with the time between out, in the same
                // file (#2605).
                if let Ok(Err(e)) = self.bench.session.pause_here(live.duration_s()) {
                    return Err(CaptureFailure::Recording(e.to_string()));
                }
                if self.bench.session.resume(&cap.label).is_ok() {
                    if let Some(r) = self.bench.session.recorder.as_mut() {
                        r.lost_at(&l);
                    }
                    // A take kept as its analysis reads its USB lines on
                    // each side of the break apart, as a saved one (#2991).
                    self.bench.recording.kept_live.cut();
                    live.skip(gap);
                    self.bench.session.resumed_at(live.duration_s());
                }
                if let Some(t) = self.bench.recording.clock_track.as_mut() {
                    t.restart(live.sample_rate());
                }
                self.mask_engine();
                if let Some(m) = said {
                    applog::warn(&m);
                    self.say(m, false);
                }
                return Ok(());
            }
        };
        kept_analysis::keep_block(
            &mut self.bench.session,
            &self.bench.recording.kept_live,
            &b,
            live.bph(),
        )?;
        let clock = self.bench.recording.clock_track.as_mut();
        let timing = clock.and_then(|t| t.push(b.samples.len(), b.at));
        if let (Some(u), Some(timing)) = (self.bench.recording.live_usb.as_mut(), timing) {
            u.timed(timing);
        }
        self.bench.recording.meter.hear(&b.samples);
        self.scopes.hear(card, cap.sample_rate, &b.samples);
        (self.bench.recording.live_usb.iter_mut()).for_each(|u| u.push(&b.samples));
        cap.set_usb_whine_ratio(live.whine_ratio());
        // Never stalled for the figures read as a file (#1987): a sped-up
        // replay's catch up when the template is built again, or on Stop.
        #[cfg(test)]
        super::crash::crash_if_asked();
        if live.push(&b.samples) {
            // A jump the beats' timing shows is found a second
            // or two after it: the points read since reached
            // across it, so they go.
            let jumps = live.jumps();
            if jumps != self.bench.recording.jumps_seen.as_slice() {
                let recent = live.duration_s() - 10.0;
                let new = jumps
                    .iter()
                    .copied()
                    .filter(|j| *j > recent && !self.bench.recording.jumps_seen.contains(j))
                    .reduce(f64::min);
                if let Some(j) = new {
                    // So does a run read meanwhile, which reaches across it.
                    self.bench.results.let_go_past(j);
                }
                self.bench.recording.jumps_seen = jumps.to_vec();
            }
            // While the watch settles after a move nothing is
            // read; then the readings start afresh.
            match self.bench.session.settling_now(live.duration_s()) {
                Some(true) => return Ok(()),
                Some(false) => {
                    live.new_stretch();
                    return Ok(());
                }
                None => {}
            }
            let r = live.reading(self.bench.take.average_s);
            if !self.bench.session.replay_reading_allowed(r.time_s) {
                return Ok(());
            }
            // Until a new read as a file lands, a reading keeps its time,
            // and the first to land goes back to that read's end: it takes
            // the place of those from there on, as with two at one time the
            // charts' lines took the steps beside them for gaps (#3683).
            // The run is in time order, so those are its last.
            // Once the window reads the run again on each read, none is
            // added beside it ([`Self::refresh_trend_shown`]).
            if !live.reads_as_file() || self.bench.results.trend_read_to.is_none() {
                let trend = &mut self.bench.results.trend;
                while trend.pop_if(|p| p.t >= r.time_s).is_some() {}
                trend.push(TrendPoint::of(r.time_s, &r));
            }
            let p = live.tick_profiles();
            let sound = &mut self.bench.results.sound_history;
            let due = sound.last().is_none_or(|h| r.time_s - h.0 >= SOUND_EVERY_S);
            if due && p.iter().any(Option::is_some) {
                let kept = scope_panes::Kept {
                    span_s: profile_span_s(self.bench.take.average_s),
                    sides: p.clone(),
                };
                sound.push((r.time_s, kept));
                scope_panes::thin_sound(sound);
            }
        }
        Ok(())
    }

    /// The Tick Tock Profile at a stop while the figures are read as a
    /// file: cut from that read's beats ([`LiveAnalyzer::settle`]), kept
    /// in place of live's own there, so the stopped Profile and cards read
    /// one sound (#3197).
    fn keep_stopped_sound(&mut self) {
        let Some(l) = self.bench.recording.live.as_ref() else {
            return;
        };
        let p = l.tick_profiles().clone();
        if !l.reads_as_file() || p.iter().all(Option::is_none) {
            return;
        }
        // Kept at the strip's last beat, where the pane looks when the
        // strip is not fitted, and at the reading's end, where it looks
        // when it is: they differ when the sound ends before the take.
        let t = l.reading(self.bench.take.average_s).time_s;
        let last = timegrapher_core::beats::last_strip_beat_s(l.beats()).map_or(t, |b| b.min(t));
        let sound = &mut self.bench.results.sound_history;
        sound.retain(|h| h.0 < last);
        let kept = scope_panes::Kept {
            span_s: profile_span_s(self.bench.take.average_s),
            sides: p,
        };
        if last < t {
            sound.push((last, kept.clone()));
        }
        sound.push((t, kept));
    }

    /// Save and read the sound that has come in, for up to `budget`, so a
    /// backlog never holds up the window for long. Returns the blocks of
    /// sound taken.
    pub(super) fn poll_for(&mut self, budget: Duration) -> usize {
        let started = Instant::now();
        // After a while with nothing run, the input gets the usual grace
        // before it counts as quiet.
        if self.bench.recording.polled_at.elapsed() > Duration::from_secs(2)
            && self.bench.recording.audio_at.is_some()
        {
            self.bench.recording.audio_at = Some(started);
        }
        self.bench.recording.polled_at = started;
        // The charts are read in the background, from the frame
        // ([`Self::refresh_trend_shown`]), listening too (#1825).
        let (taken, ended, failure) = self.take_blocks(started, budget);
        self.capture_outcome(ended, failure);

        self.note_lock();

        self.poll_analysis_save();
        self.poll_saving();
        self.tidy_recording();
        self.stream_tick();
        self.keep_test_so_far(false);
        self.poll_batch();

        self.hold_anchor();
        taken
    }

    /// One event from the input, as listening takes it: what core's gap
    /// rule lets through, whether the input ended, and why it failed, if it
    /// did. A live input's blocks go through the gap rule, which lets each
    /// through once no break before it is in doubt (#689).
    fn input_event(
        &mut self,
        event: Result<Event, TryRecvError>,
        is_file: bool,
    ) -> (Vec<Live>, bool, Option<CaptureFailure>) {
        let stopped = |e: &str| Some(CaptureFailure::Input(input_stopped(e)));
        match event {
            Ok(Event::Audio(b)) if is_file => (vec![Live::Block(b)], false, None),
            Ok(Event::Audio(b)) => {
                let rate = self
                    .bench
                    .recording
                    .live
                    .as_ref()
                    .map_or(1, |l| l.sample_rate());
                let lives = self
                    .bench
                    .recording
                    .gaps
                    .get_or_insert_with(|| GapWatch::new(rate))
                    .push(b);
                (lives, false, None)
            }
            // Only a live input drops sound (#483): a break, never spliced.
            Ok(Event::Lost(frames)) => {
                let rate = self
                    .bench
                    .recording
                    .live
                    .as_ref()
                    .map_or(1, |l| l.sample_rate());
                let lives = self
                    .bench
                    .recording
                    .gaps
                    .get_or_insert_with(|| GapWatch::new(rate))
                    .lost(frames);
                (lives, false, None)
            }
            // A glitch the input carries on after (#1046): a break, never
            // a stop.
            Ok(Event::Glitch) => {
                let rate = self
                    .bench
                    .recording
                    .live
                    .as_ref()
                    .map_or(1, |l| l.sample_rate());
                let lives = self
                    .bench
                    .recording
                    .gaps
                    .get_or_insert_with(|| GapWatch::new(rate))
                    .glitch();
                (lives, false, None)
            }
            Ok(Event::Error(e)) if is_file => (Vec::new(), false, stopped(&e)),
            // One that was heard may come back: waited for as a silent one
            // is ([`Self::waits_out`], #4788).
            Ok(Event::Error(e))
                if capture::is_gone(&e) && self.bench.recording.audio_at.is_some() =>
            {
                applog::warn(&format!("Station {}: {e}", self.bench.station + 1));
                self.bench.recording.gone = Some(e);
                (Vec::new(), false, None)
            }
            Ok(Event::Error(e)) => (self.finish_gaps(), true, stopped(&e)),
            Ok(Event::End) | Err(_) => (self.finish_gaps(), true, None),
        }
    }

    /// What core's gap rule still holds, let through at the input's end.
    fn finish_gaps(&mut self) -> Vec<Live> {
        self.bench
            .recording
            .gaps
            .as_mut()
            .map(GapWatch::finish)
            .unwrap_or_default()
    }

    /// Take in what core's gap rule let through, each off the list as it is
    /// taken: a crash in one leaves the rest for the next block's turn, or for
    /// the stop (#3755).
    pub(super) fn take_due(&mut self) -> Result<(), CaptureFailure> {
        while let Some(l) = self.bench.recording.due.pop_front() {
            self.take_live(l)?;
        }
        Ok(())
    }

    /// Take the blocks the input has sent, for up to `budget` once one is
    /// taken, through core's gap rule for a live input. Returns how many were
    /// taken, whether the input ended and why it failed, if it did.
    fn take_blocks(
        &mut self,
        started: Instant,
        budget: Duration,
    ) -> (usize, bool, Option<CaptureFailure>) {
        let mut taken = 0;
        let mut ended = false;
        let mut failure = None;
        // Up to when the sound sent is taken in: a stand's arrival waits
        // for the sound up to it ([`stand_turn::TestStand::hears`]). None
        // while no block gets past the gap rule: an input gone quiet says
        // nothing of now (Norm 262 on #3710).
        let mut heard_to = None;
        // The same for a watch moved by hand ([`Self::late_s`]).
        let (mut last, mut emptied) = (None, false);
        while self.bench.recording.live.is_some() {
            let Some(cap) = self.bench.recording.capture.as_ref() else {
                break;
            };
            if taken > 0 && started.elapsed() > budget {
                break;
            }
            let is_file = cap.is_file;
            let asked = Instant::now();
            let event = match cap.rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    heard_to = heard_to.map(|t: Instant| t.max(asked));
                    emptied = true;
                    break;
                }
                event => event,
            };
            let audio = matches!(event, Ok(Event::Audio(_)));
            taken += usize::from(audio);
            let (came, end, fail) = self.input_event(event, is_file);
            ended |= end;
            if fail.is_some() {
                failure = fail;
            }
            // Held by the gap rule, it isn't in, nor is what comes after.
            heard_to = heard_to.filter(|_| !audio);
            for l in &came {
                if let Live::Block(b) = l {
                    heard_to = instant_of(b.at).or(heard_to);
                    // A recording replayed was heard long ago.
                    last = heard_to.filter(|_| !is_file);
                }
            }
            self.bench.recording.due.extend(came);
            if let Err(e) = self.take_due() {
                failure = Some(e);
                break;
            }
            if audio {
                // Heard, though core's gap rule may hold it a while. Stamped
                // once taken in: the seconds the app spends saving and
                // reading a block are never the input's quiet (#2137).
                self.bench.recording.audio_at = Some(Instant::now());
                self.bench.recording.gone = None;
            }
            if ended {
                break;
            }
        }
        // A microphone that opened but sends nothing.
        if failure.is_none() && self.mic_stalled() {
            let gone = self.bench.recording.gone.take();
            let why = gone.map_or(NO_SOUND.to_string(), |e| input_stopped(&e));
            failure = Some(CaptureFailure::Input(why));
            ended = true;
        }
        let r = &mut self.bench.recording;
        let held = r.gaps.as_ref().is_some_and(GapWatch::holds);
        r.behind = match emptied && !held {
            true => None,
            false => last.or(r.behind).or(held.then_some(started)),
        };
        // Held after a rise, what was lost before it is behind too, and a
        // stand that arrives now waits for it (#4003).
        let since = r.gaps.as_ref().and_then(GapWatch::held_since);
        if let Some(since) = since.and_then(instant_of) {
            let r = &mut self.bench.recording;
            r.behind = r.behind.map(|b| b.min(since));
            heard_to = r.behind;
        }
        if heard_to.is_some() || !self.running() {
            for s in self.bench_stands() {
                s.hears(heard_to);
            }
        }
        (taken, ended, failure)
    }

    /// How many seconds of sound already sent are still to be taken in: what
    /// is heard next is from before now, so a watch moved now by hand, or
    /// held until now, settles only after them (#3710). 0 where listening
    /// keeps up.
    pub(super) fn late_s(&self) -> f64 {
        let behind = self.bench.recording.behind.filter(|_| self.running());
        behind.map_or(0.0, |t| t.elapsed().as_secs_f64())
    }

    /// [`Self::late_s`] for a watch moved by hand: none where the bench's
    /// stand moves it, its arrival waiting for the sound
    /// ([`stand_turn::TestStand::hears`]).
    pub(super) fn late_by_hand_s(&mut self) -> f64 {
        match self.bench_stands().is_empty() {
            true => self.late_s(),
            false => 0.0,
        }
    }

    /// The input, open all along, gave no sound: it ends as failed.
    pub(super) fn input_silent(&mut self) {
        self.capture_outcome(true, Some(CaptureFailure::Input(NO_SOUND.to_string())));
    }

    /// Stop when the input ended and say why it failed, if it did.
    fn capture_outcome(&mut self, ended: bool, failure: Option<CaptureFailure>) {
        if let Some(CaptureFailure::Recording(error)) = failure {
            self.recording_failed(error);
        } else {
            let was_file = self
                .bench
                .recording
                .capture
                .as_ref()
                .is_some_and(|c| c.is_file);
            if ended && !self.reserve_input_failed(was_file) {
                // A guided test ends as at Stop Test: its banner can't go
                // on over an input that is gone (#4138).
                if !was_file && self.guided_running() {
                    self.stop_test();
                }
                self.stop();
                if was_file {
                    self.info_msg("End of the recording.".into());
                }
            }
            if let Some(CaptureFailure::Input(error)) = failure {
                // Settings > Stations says why listening stopped.
                self.bench.recording.input_fault = Some(error.clone());
                // A close error during stop is a recording fault in its own
                // right, even when the input failure triggered the stop.
                let message = match self.bench.session.recording_fault() {
                    Some(fault) => format!("{}\n{error}", fault.description()),
                    None => error,
                };
                // A test it ended is saved, and that doesn't cover why.
                self.stand_error(message);
            }
        }
    }

    /// Beat lock gained or lost, for the log.
    fn note_lock(&mut self) {
        let bph = self.bench.recording.live.as_ref().and_then(|l| l.bph());
        if bph != self.bench.take.locked_bph && self.bench.recording.capture.is_some() {
            match bph {
                Some(b) => applog::info(&format!("locked on to the beat at {b} beats per hour")),
                None => applog::warn("lost the beat"),
            }
        }
        self.bench.take.locked_bph = bph;
    }

    /// Show a recording opened whole once its analysis is done.
    pub(super) fn poll_batch(&mut self) {
        let mut done = None;
        if let Some(b) = &self.bench.recording.batch {
            match b.rx.try_recv() {
                Ok(r) => done = Some(r),
                Err(TryRecvError::Empty) => {}
                // The analysis thread ended without an answer: a failure,
                // not a cancel, so the window isn't left saying Analysing
                // (#1891).
                Err(TryRecvError::Disconnected) => done = Some(Err("it stopped part way".into())),
            }
        }
        if let Some(r) = done {
            let (label, stretches, settles) = self
                .bench
                .recording
                .batch
                .take()
                .map(|b| (b.label.clone(), b.stretches.clone(), b.settles.clone()))
                .unwrap_or_default();
            match r {
                Ok(Some(o)) => {
                    let Opened {
                        mut live,
                        inputs,
                        trend,
                        clock,
                        clock_source,
                        usb_not_used,
                        breaks,
                        unlisted,
                        temperature,
                        profiles,
                        unkept: _,
                    } = o;
                    self.put_take_clock(clock, clock_source);
                    self.bench.take.take_usb_not_used = usb_not_used;
                    self.put_take_breaks(Some(breaks), unlisted);
                    self.bench.take.take_temperature = temperature;
                    // Read again at a new beat rate: the positions as they were.
                    let carried = self.bench.take.carried_positions.take();
                    let (stretches, settles) = match &carried {
                        Some((now, ..)) => {
                            self.bench.take.pending_recorded = now.1.clone();
                            self.bench.take.pending_ends = now.2.clone();
                            now.0.clone()
                        }
                        None => (stretches, settles),
                    };
                    self.end_test_marks(live.duration_s());
                    // The readings readied with the engine, unless what
                    // they rest on changed while the take opened.
                    let now = self.open_inputs(&stretches, &settles);
                    let breaks = self.bench.take.take_breaks.clone().unwrap_or_default();
                    let trend = if now == inputs {
                        Some(trend)
                    } else {
                        retune(&mut live, &inputs, &now, &breaks);
                        None
                    };
                    self.show_engine(live, trend, label, stretches, settles);
                    if let Some((_, opened, settle_set)) = carried {
                        self.bench.take.opened_positions = opened;
                        if let Some(s) = settle_set {
                            self.put_settle_back(s);
                        }
                    }
                    // A take with no sound shows the profiles it kept,
                    // averaged over the Average Over window (#979).
                    if let Some(k) = profiles {
                        self.bench.keeping.no_sound = Some(k);
                    }
                    self.kept_opened();
                }
                Ok(None) => {}
                Err(e) => {
                    // Nothing opened: end the opening, so the window
                    // isn't left saying Opening.
                    let _ = self.bench.session.stop(0.0);
                    self.error(format!("Analysis failed: {e}"));
                }
            }
        }
    }

    /// Keep the strip anchored: centre on the first beats, then hold.
    fn hold_anchor(&mut self) {
        if self.bench.recording.anchor.is_none() {
            if let Some(live) = &self.bench.recording.live {
                let beats = live.beats();
                if beats.len() >= 16 {
                    if let Some(bph) = live.bph_at(beats[15].time) {
                        self.bench.recording.anchor = Anchor::centre_on_true(
                            &beats[..16],
                            3600.0 / bph as f64,
                            16,
                            self.bench.take.take_breaks.as_deref().unwrap_or_default(),
                            self.take_rate_clock(),
                        );
                    }
                }
            }
        }
    }

    /// Show a take's beats, `log`, read on the window's thread.
    #[cfg(test)]
    pub(super) fn show_log(
        &mut self,
        log: BeatLog,
        label: String,
        stretches: Vec<(f64, Position)>,
        settles: Vec<(f64, f64)>,
    ) {
        self.land_log(log, label, stretches, settles);
        // Read here what the window reads in the background.
        self.refresh_trend();
        self.bench.results.bg.reserve = None;
        self.reserve_from_long_take();
        self.bench.results.bg.reserve_of = Some(self.bench.take.rev);
    }

    /// Show a take's beats, `log`, as an opened take lands whose readings
    /// weren't readied with its engine: what rests on them is left to
    /// the window's next frames.
    #[cfg(test)]
    pub(super) fn land_log(
        &mut self,
        log: BeatLog,
        label: String,
        stretches: Vec<(f64, Position)>,
        settles: Vec<(f64, f64)>,
    ) {
        let inputs = self.open_inputs(&stretches, &settles);
        let breaks = self.bench.take.take_breaks.as_deref().unwrap_or_default();
        let live = ready_engine(log, &inputs, breaks, self.take_rate_clock());
        self.show_engine(live, None, label, stretches, settles);
    }

    /// Show an opened take's engine, `live` (readied by [`ready_engine`]),
    /// with its readings at the averaging time when they were readied
    /// with it (`trend`), else read here.
    fn show_engine(
        &mut self,
        live: LiveAnalyzer,
        trend: Option<Vec<TrendPoint>>,
        label: String,
        stretches: Vec<(f64, Position)>,
        settles: Vec<(f64, f64)>,
    ) {
        let recorded = self.bench.take.pending_recorded.take();
        let ends = std::mem::take(&mut self.bench.take.pending_ends);
        self.bench.take.position = load_positions(
            &mut self.bench.session,
            &stretches,
            &settles,
            (recorded, ends),
            live.duration_s(),
            self.bench.take.position,
        );
        let kept = self.bench.take.pending_settle_s.take();
        let length_s = live.duration_s();
        (self.bench.session).load_turns(&self.bench.take.masked, kept, length_s);
        let joins = std::mem::take(&mut self.bench.take.pending_joins);
        self.bench.session.set_joins(joins);
        self.place_test_marks();
        self.reserve_cycle_card();
        self.bench.take.opened_positions = Some(self.positions_now());
        // An opened take is never listened to again (only a paused
        // Listen resumes), so it never looks for the whine (Vernon 228).
        self.bench.recording.live = Some(live);
        self.opened_not_known(stretches.is_empty());
        self.bench.recording.take_no += 1;
        // The opened take's labels, not those drawn while it opened
        // (Walter's HOLD on #1239).
        self.bench.panes_view.gutter_fresh = true;
        self.bench.take.rev.new_take();
        // Readings not readied with the engine are read in the
        // background by the next frame (#1014).
        match trend {
            Some(points) => self.put_trend(points),
            None => {
                (self.bench.results.trend, self.bench.results.strip_points) = (Vec::new(), None);
                self.bench.results.trend_run += 1;
            }
        }
        self.bench.recording.source_label = label;
        self.bench.recording.anchor = None;
        self.bench.panes_view.strip_end = None;
        self.fit_take();
        // A long take that isn't a test: its run, read as one in the
        // background.
        self.bench.results.bg.reserve = Some(None);
        let done = if self.bench.keeping.no_sound.is_some() {
            "Opened the analysis kept without its sound: the readings, charts and tests are as \
             they were measured, and the Scope needs the sound. Drag the strip to look \
             back."
        } else {
            "Analysed the whole recording. Drag the strip to look back."
        };
        let note = self.bench.keeping.open_note.take();
        // An error said as it opened stays until it is read (#3522), and a
        // note on the take goes with it.
        if let Some((said, true)) = &self.message {
            if let Some(n) = note {
                self.error(format!("{said} {n}"));
            }
            return applog::info(done);
        }
        // The note first: the status bar cuts a long message at its end.
        self.info_msg(match note {
            Some(n) => format!("{n} {done}"),
            None => done.to_string(),
        });
    }
}

/// The recordings in `path` in the order they are read, and their sound's
/// format with the frames of all of them together.
pub(super) fn recordings_info(
    path: &Path,
) -> Result<(Vec<PathBuf>, timegrapher_core::audio::AudioInfo), String> {
    let files = recordings_in(path)?;
    let mut info = match timegrapher_core::audio::info(&files[0]) {
        Ok(i) => i,
        Err(e) => return Err(format!("Can't read {}: {e}", files[0].display())),
    };
    for f in &files[1..] {
        match timegrapher_core::audio::info(f) {
            Ok(i) => info.frames = info.frames.zip(i.frames).map(|(a, b)| a + b),
            Err(e) => return Err(format!("Can't read {}: {e}", f.display())),
        }
    }
    Ok((files, info))
}

/// Note in the recording folder `dir` the take it records into as it goes,
/// `take`. Written once: written over on a full disk it would be left
/// empty, and the next start would call the sound never saved (#3868).
fn note_streamed(dir: &Path, take: &Path) {
    let note = dir.join(timegrapher_core::recorder::STREAMED_TO);
    let take = take.to_string_lossy();
    if std::fs::read(&note).ok().as_deref() != Some(take.as_bytes()) {
        let _ = std::fs::write(note, take.as_bytes());
    }
}

/// The take noted in the recording folder `dir` ([`note_streamed`]).
fn noted_take(dir: &Path) -> Option<PathBuf> {
    let note = std::fs::read_to_string(dir.join(timegrapher_core::recorder::STREAMED_TO)).ok()?;
    Some(PathBuf::from(note.trim()))
}

/// Bring the note in the recording folder `dir` along with the folder the
/// app moved from `from` to `to`, where the take it names was in it
/// (#4532). Whether it was. Written whole, so a full disk leaves the old one.
pub(super) fn note_moved(dir: &Path, from: &Path, to: &Path) -> bool {
    let Some(take) = noted_take(dir) else {
        return false;
    };
    let Ok(rest) = take.strip_prefix(from) else {
        return false;
    };
    // Joined to nothing, a path would gain a "/" at its end.
    let now = match rest.as_os_str().is_empty() {
        true => to.to_path_buf(),
        false => to.join(rest),
    };
    let note = dir.join(timegrapher_core::recorder::STREAMED_TO);
    if let Err(e) = library::write_atomic(&note, now.to_string_lossy().as_bytes()) {
        applog::warn(&format!("couldn't note where a take moved to: {e}"));
    }
    true
}

/// The take kept sound in `dir` was recording into as it went, which
/// holds all of it but its last few seconds. A take moved or deleted
/// since, another put in its place or not, leaves this the only copy, kept
/// as sound never saved. The note stays: a take not there may be on its way
/// to another place, which the note is then given (#4725).
pub(super) fn streamed_to(dir: &Path) -> Option<PathBuf> {
    noted_take(dir).filter(|t| t.is_dir() && !timegrapher_core::recorder::is_another_take(dir, t))
}

/// A take opened from the folder `path` of several sound files, with its
/// session file `m` and that file's `entries` for the folder, laid out by
/// core (`take_context::entry_layout`): each sound file's place on the
/// strip, those no entry is for too (#4575), and each entry's window there,
/// one per entry (#1154), one for the whole folder over all of it. None for
/// a lone file, a folder of one, one core can't lay out, or one whose
/// every entry is [`for_the_folder`].
pub(super) fn folder_layout(
    path: &Path,
    m: &Manifest,
    entries: &[RecordingEntry],
) -> Option<(Vec<FilePart>, Vec<EntryWindow>)> {
    if !path.is_dir() || entries.iter().all(for_the_folder) {
        return None;
    }
    // Entries for one file alone would be laid out over that file: one for
    // the folder has all it holds laid out.
    let folder = RecordingEntry {
        file: ".".into(),
        ..Default::default()
    };
    let listed = Manifest {
        recordings: entries.iter().cloned().chain([folder]).collect(),
        ..m.clone()
    };
    let (files, mut windows) =
        timegrapher_core::take_context::entry_layout(path, &listed, None).ok()?;
    windows.pop();
    (files.len() > 1 && windows.len() == entries.len()).then_some((files, windows))
}

/// Whether `e` is an entry for the take's whole folder.
fn for_the_folder(e: &RecordingEntry) -> bool {
    timegrapher_core::take::names_whole_folder(&e.file)
}

/// The recordings a take opened from the folder `path` is joined from, by
/// core over its [`folder_layout`]; none for a take that is one.
fn recordings_in_layout(
    path: &Path,
    entries: &[RecordingEntry],
    layout: &Option<(Vec<FilePart>, Vec<EntryWindow>)>,
) -> Vec<timegrapher_core::session::Recording> {
    layout.as_ref().map_or_else(Vec::new, |(files, windows)| {
        timegrapher_core::take_context::recordings(path, entries, files, windows)
    })
}

/// The name an opened take shows with: a folder says how many files.
fn take_label(path: &Path, count: usize) -> String {
    if path.is_dir() {
        match count {
            1 => format!("{} (1 file)", capture_label(path)),
            n => format!("{} ({n} files)", capture_label(path)),
        }
    } else {
        capture_label(path)
    }
}

/// A take opened by core's `TakeContext::open`, for the window: its
/// engine readied from its beats on what the window had when the opening
/// started (`inputs`), with the readings over it, its clock and breaks,
/// and for a take kept as its analysis alone, the Tick Tock profiles it
/// kept. Readied off the window's thread, as reading a long take's
/// readings takes a while.
#[derive(Debug)]
pub(super) struct Opened {
    pub(super) live: LiveAnalyzer,
    pub(super) inputs: OpenInputs,
    trend: Vec<TrendPoint>,
    pub(super) clock: Option<timegrapher_core::clock::ClockFit>,
    /// Where the clock came from, in core's words.
    pub(super) clock_source: Option<String>,
    /// Its USB lines, when core keeps them out of its clock (#2298).
    pub(super) usb_not_used: Option<timegrapher_core::usbclock::UsbClock>,
    pub(super) breaks: Vec<timegrapher_core::breaks::Break>,
    pub(super) unlisted: Option<timegrapher_core::breaks::Unlisted>,
    /// The temperature logged with it.
    temperature: Log,
    profiles: Option<Vec<analysis_take::StretchProfiles>>,
    /// The beats as the sound gave them, when it was still being written:
    /// the Stop read's, for its saved copy to keep (#2167).
    pub(super) unkept: Option<timegrapher_core::beat_cache::Unkept>,
}

/// What an opened take's engine and first readings rest on: taken from
/// the window when the opening starts, so they can be readied off its
/// thread, and again when the take arrives, to check they still hold.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct OpenInputs {
    pub(super) bph: Option<u32>,
    pub(super) lift_deg: f64,
    pub(super) lift_known: bool,
    /// The escapement read for (#2313).
    pub(super) escapement: timegrapher_core::escapement::Escapement,
    /// The filter the beats are read through (#3015).
    pub(super) usb_whine: timegrapher_core::whine::UsbWhine,
    pub(super) average_s: f64,
    pub(super) masked: Vec<(f64, f64)>,
    /// Where each position began, and the settling before each one's
    /// readings.
    pub(super) changes: Vec<f64>,
    pub(super) settles: Vec<(f64, f64)>,
}

/// The engine for settings `i`.
fn config_for(i: &OpenInputs) -> LiveConfig {
    let mut c = LiveConfig::default();
    c.analysis.bph = i.bph;
    c.analysis.amplitude.lift_deg = i.lift_deg;
    c.analysis.lift_known = i.lift_known;
    c.analysis.amplitude.escapement = i.escapement;
    c.analysis.usb_whine = i.usb_whine;
    c.profile_s = profile_span_s(i.average_s);
    // Every beat of as long as the strip can show, a power reserve
    // run's limit, rather than the engine's day: a take listened to
    // for longer keeps its first hours on the strip and the charts.
    c.max_beats = c.max_beats.max(reserve::RUN_BEATS_KEPT);
    c
}

/// An opened take's engine, from its beat log on `i`, with the take's
/// `breaks` and the `clock` that corrects its rates: no reading fits
/// across one of the take's breaks, a move or a settling's end (core's
/// cuts, as the CLI's trend reads them). The same off the window's thread
/// and on it.
pub(super) fn ready_engine(
    log: BeatLog,
    i: &OpenInputs,
    breaks: &[timegrapher_core::breaks::Break],
    clock: Option<&timegrapher_core::clock::ClockFit>,
) -> LiveAnalyzer {
    // Core's one set-up of a take's readings, as `series` and `analyze
    // --trend` read their heard flags (Norm on #2480). The new engine's
    // first sight of the take's clock; after this only put_take_clock
    // gives it one.
    let cuts = timegrapher_core::heard_read::Cuts {
        breaks,
        changes: &i.changes,
        settles: &i.settles,
        masked: &i.masked,
    };
    timegrapher_core::heard_read::reading_engine(log, config_for(i), cuts, clock)
}

/// `live`, readied on `was`, brought to what changed by `now` while its
/// take opened, as a change just after it opened would be: each setting
/// that changed, by the engine's own setter.
pub(super) fn retune(
    live: &mut LiveAnalyzer,
    was: &OpenInputs,
    now: &OpenInputs,
    breaks: &[timegrapher_core::breaks::Break],
) {
    if now.bph != was.bph {
        live.set_bph(now.bph);
    }
    if now.lift_deg != was.lift_deg {
        live.set_lift(now.lift_deg);
    }
    if now.lift_known != was.lift_known {
        // The window says the clock every frame.
        live.set_known(now.lift_known, false);
    }
    if now.average_s != was.average_s {
        live.set_profile_span(profile_span_s(now.average_s));
    }
    if (&now.changes, &now.settles) != (&was.changes, &was.settles) {
        live.set_breaks(timegrapher_core::take::reading_cuts(
            breaks,
            &now.changes,
            &now.settles,
        ));
    }
    if (&now.masked, &now.settles) != (&was.masked, &was.settles) {
        live.set_masked_and_holes(&now.masked, &now.settles);
    }
}

/// What the take masked out, as the strip shows it: in its seconds, each
/// entry's moved to where its file starts in `layout`, if laid out.
pub(super) fn manifest_masks(
    entries: &[RecordingEntry],
    layout: Option<&[EntryWindow]>,
) -> Vec<(f64, f64)> {
    let offset = |i: usize| layout.map_or(0.0, |w| w[i].offset_s);
    let masked =
        timegrapher_core::take_context::masks_in_take(entries, (0..entries.len()).map(offset));
    timegrapher_core::session::masked_spans(&masked)
}

/// The changes of position and settling the session file `m` lists for
/// `entries`, as the strip shows them while a take opens. Each entry is
/// read once the watch has settled, from core's window for it, as
/// `session` reads it: the app's own takes say `settle_s = 0`, a recorded
/// one its settling, and a take shorter than twice its settling settles
/// to halfway. Its length is known for a take of one sound file, and for
/// each file of a folder take laid out by core (`layout`); otherwise each
/// entry runs to its end.
#[expect(
    clippy::disallowed_methods,
    reason = "the strip shows the session file's positions as the take starts to open, before its TakeContext arrives, laid by core's folder layout"
)]
pub(super) fn manifest_positions(
    m: &Manifest,
    entries: &[RecordingEntry],
    duration_s: Option<f64>,
    layout: Option<&[EntryWindow]>,
) -> (Stretches, Vec<(f64, f64)>) {
    timegrapher_core::take::positions_of(listed_in(m, entries, duration_s, layout).into_iter())
}

/// The positions the session file `m` lists for `entries`, as
/// [`manifest_positions`] reads them.
#[expect(
    clippy::disallowed_methods,
    reason = "the strip shows the session file's positions as the take starts to open, before its TakeContext arrives, laid by core's folder layout"
)]
pub(super) fn listed_in(
    m: &Manifest,
    entries: &[RecordingEntry],
    duration_s: Option<f64>,
    layout: Option<&[EntryWindow]>,
) -> Vec<timegrapher_core::take::ListedPosition<Position>> {
    let listed = match layout {
        Some(windows) => timegrapher_core::take_context::listed_positions(m, entries, windows),
        None => {
            let one_file = entries.windows(2).all(|w| w[0].file == w[1].file);
            let length = duration_s.filter(|_| one_file).unwrap_or(f64::INFINITY);
            timegrapher_core::take::listed_positions(m, entries, length)
        }
    };
    listed
        .into_iter()
        .filter_map(|(start, from, to, p, carried)| {
            Some((start, from, to, Position::of_core(p)?, carried))
        })
        .collect()
}

/// Where the positions the session file `m` lists stop being read (core
/// `take::read_to`): as shown (`listed`), and as recorded under any
/// painting. Painted on past that, the stretch between them is read.
pub(super) fn ends_of<P>(
    listed: Vec<timegrapher_core::take::ListedPosition<P>>,
    m: &Manifest,
) -> crate::session::Ends {
    use timegrapher_core::take::read_to;
    let shown = read_to(listed.into_iter());
    let to = shown.unwrap_or(f64::INFINITY);
    match read_to(recorded_listed(m).into_iter()) {
        Some(end) if end < to => (Some(end), vec![(end, to)]),
        _ => (shown, Vec::new()),
    }
}

/// `ends` of a take `length_s` long: none where it is read to its end,
/// which files added up can put a rounding away from its length.
fn ends_within(ends: crate::session::Ends, length_s: f64) -> crate::session::Ends {
    match ends.0 {
        Some(end) if end < length_s - timegrapher_core::clean::EDGE_S => ends,
        _ => Default::default(),
    }
}

/// What a take's session file `m` says was recorded under its painting,
/// as changes and settling; None when nothing was painted.
#[expect(
    clippy::disallowed_methods,
    reason = "the positions recorded under painting are the app's own record"
)]
pub(super) fn recorded_of(m: &Manifest) -> Option<Positions> {
    (!m.recorded.is_empty())
        .then(|| timegrapher_core::take::positions_of(recorded_listed(m).into_iter()))
}

/// The positions the session file `m` says were recorded under its
/// painting; empty when nothing was painted.
fn recorded_listed(m: &Manifest) -> Vec<timegrapher_core::take::ListedPosition<Position>> {
    (m.recorded.iter())
        .filter_map(|r| {
            let p = Position::from_name(&r.position)?;
            let start = r.start_s.unwrap_or(0.0);
            Some((start, start, r.end_s, p, false))
        })
        .collect()
}

/// Load an opened take's positions into `session`: the changes and
/// settling its session file gives (`stretches`, `settles`), what was
/// recorded under its painting (`recorded`) and where they stop being
/// read (`ends`, [`ends_of`] them) in its `length_s`, the watch in `now`
/// until then. The position the watch is in after. The one load for the window
/// (`show_engine`) and for Compare With reading another take
/// ([`super::compare_take`]), so both settle the same stretches (Norm on
/// #1853).
pub(super) fn load_positions(
    session: &mut crate::session::Session,
    stretches: &[(f64, Position)],
    settles: &[(f64, f64)],
    (recorded, ends): (Option<Positions>, crate::session::Ends),
    length_s: f64,
    now: Position,
) -> Position {
    let ends = ends_within(ends, length_s);
    session.load(&[], &[]);
    session.analysed();
    // A take of one position settles too, unless its session file
    // says it was read from its start to its end.
    if stretches.len() > 1 || !settles.is_empty() || ends.0.is_some() {
        session.load(stretches, settles);
        session.load_ends(ends);
    }
    let now = session.stretches().last().map_or(now, |&(_, p)| p);
    if let Some((s, t)) = recorded {
        session.load_recorded(&s, &t, now);
    }
    now
}

/// Open the take `opening` ([`take_entry`]) with core's
/// `TakeContext::open`, its masks kept as data for the window to cut, on a
/// thread of its own, sending what it read to `tx`: `progress` holds
/// the seconds of sound read (for a take kept as its analysis alone, its
/// length `kept_s` once read) and setting `cancel` stops it, sending
/// nothing. Its engine and readings are readied there too, on `inputs`.
pub(super) fn open_in_background(
    opening: (PathBuf, Manifest),
    settings: timegrapher_core::take::EntrySettings,
    tx: std::sync::mpsc::Sender<Result<Option<Opened>, String>>,
    progress: std::sync::Arc<std::sync::atomic::AtomicU64>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    kept_s: Option<f64>,
    inputs: OpenInputs,
) {
    use std::sync::atomic::Ordering::Relaxed;
    use timegrapher_core::take;
    std::thread::spawn(move || {
        let (base, m) = opening;
        // A cancel unwinds out of the analysis from its progress report
        // (resume_unwind runs no panic hook, so nothing is printed).
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            timegrapher_core::take_context::TakeContext::open(
                &base,
                &m,
                settings,
                timegrapher_core::take_context::Masks::Kept,
                take::usb,
                |first| take::correction_for(&m, first, None, None),
                |s, _| {
                    progress.store(s.to_bits(), Relaxed);
                    if cancel.load(Relaxed) {
                        std::panic::resume_unwind(Box::new(Cancelled));
                    }
                },
            )
        }));
        match r {
            Ok(r) => {
                if let Some(s) = kept_s {
                    progress.store(s.to_bits(), Relaxed);
                }
                let _ = tx.send(r.map(|(o, log)| {
                    let clock = TimegrapherApp::rate_clock(&o.clock);
                    let live = ready_engine(log, &inputs, &o.breaks, clock);
                    let trend = live.trend(inputs.average_s);
                    Some(Opened {
                        live,
                        inputs,
                        trend,
                        clock: o.clock,
                        clock_source: o.clock_source,
                        usb_not_used: o.usb_not_used,
                        breaks: o.breaks,
                        unlisted: o.unlisted,
                        temperature: o.temperature,
                        profiles: o.profiles,
                        unkept: o.unkept,
                    })
                }));
            }
            Err(e) if e.is::<Cancelled>() => {}
            Err(e) => std::panic::resume_unwind(e),
        }
    });
}

/// The status bar's `why` with `said` after it: on one line, or under it
/// where either is an error, whose notice has the room.
fn said_after((why, bad): (String, bool), (said, error): (String, bool)) -> (String, bool) {
    let gap = if bad || error { '\n' } else { ' ' };
    (format!("{why}{gap}{said}"), bad || error)
}

/// What listening says about a break core's gap rule found: sound the
/// input dropped (#483), or a jump in its timestamps.
fn break_text(gap: f64, dropped: bool) -> String {
    if dropped {
        let lost = timegrapher_core::breaks::lost_text(gap);
        format!(
            "{lost} of sound was lost while the app was busy. It is left \
             out as a break."
        )
    } else {
        format!(
            "The sound's timestamps jumped by {}, as they do when the \
             computer sleeps or the input stalls. The jump is left out of \
             the take as a break, and listening carries on.",
            fields::duration(gap.round())
        )
    }
}
