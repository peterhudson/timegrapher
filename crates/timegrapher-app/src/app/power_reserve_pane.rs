//! The Power Reserve pane: its settings, and the test's start, tick, end and save.

use super::take_io::NO_SOUND;
use super::*;
use timegrapher_core::power_reserve::warmth;

/// The Power Reserve pane's Info button (#1528).
const RESERVE_INFO_HINT: &str = "Info: the run in full, where its take is kept, the beats' \
     pauses and what the grey cells mean.";

/// Hide Outliers' hover (#4520).
const HIDE_OUTLIERS_HINT: &str = "Scale each chart to the run, with hours far off it marked at \
     the chart's edge. Off, every hour is on the scale.";

/// A run's hours to be read, here or in the background.
pub(super) type ReadHours = Box<dyn FnOnce() -> Option<power_reserve::Results> + Send>;

/// A running test's hours just read, and how many of them no later round can
/// change, for one turned through several positions.
pub(super) type HoursSoFar = (Vec<power_reserve::Hour>, Option<u32>);

/// The beats, clock and breaks a run is read on.
type ReserveInputs = (
    BeatLog,
    Option<timegrapher_core::clock::ClockFit>,
    Vec<timegrapher_core::breaks::Break>,
);

impl TimegrapherApp {
    /// The Power Reserve pane's toolbar: its settings, its "?" naming the
    /// position card as captioned, and its Info button pinned at the right.
    pub(super) fn reserve_toolbar(&mut self, ui: &mut egui::Ui, title: &str) {
        let help = help::power_reserve(self.bench.test.position_card_title);
        let help: Vec<&str> = help.iter().map(String::as_str).collect();
        let mut info = self.bench.panes_view.reserve_info;
        let (hours, so_far) = self.reserve_hours_shown();
        let shown = self.bench.panes_view.reserve_shown();
        let outliers = reserve::has_outliers(hours, so_far, shown);
        let warm = warmth::logged(hours);
        theme::pane_toolbar_info(ui, title, &help, (&mut info, RESERVE_INFO_HINT), |ui| {
            // The quantities first, at the left, as on every pane that
            // plots them; all off leaves the table (#1852).
            steady::chart_switches(ui, &mut self.bench.panes_view.reserve_series);
            theme::tool_switch_unless(
                ui,
                theme::Icon::Temperature,
                theme::pal(ui).text_secondary,
                warmth::CHART.0,
                &mut self.bench.panes_view.reserve_temperature,
                warmth::CHART.2,
                (!warm).then_some(warmth::NONE),
            );
            theme::tool_switch_unless(
                ui,
                theme::Icon::HideOutliers,
                theme::pal(ui).accent,
                "Hide Outliers",
                &mut self.bench.panes_view.reserve_hide_outliers,
                HIDE_OUTLIERS_HINT,
                (!outliers).then_some("No hour here is far off the rest"),
            );
            theme::bar_gap(ui);
            self.reserve_settings(ui);
        });
        self.bench.panes_view.reserve_info = info;
    }

    /// The hours the pane shows, a run-down's, a run in progress's or an
    /// ended one's, and whether the run goes on.
    fn reserve_hours_shown(&self) -> (&[power_reserve::Hour], bool) {
        if self.bench.test.run_down.is_some() {
            return (self.run_down_read().map_or(&[], |s| &s.hours), false);
        }
        let t = self.bench.test.reserve.as_ref();
        match t.filter(|t| t.running()) {
            Some(t) => (&t.so_far, true),
            None => {
                let results = t.and_then(|t| t.results.as_ref());
                (results.map_or(&[], |r| &r.hours), false)
            }
        }
    }

    /// Whether the pane holds a Power Reserve Test, under way or ended,
    /// not a long take's run read as one ([`power_reserve::Source`]).
    pub(super) fn reserve_is_test(&self) -> bool {
        self.bench
            .test
            .reserve
            .as_ref()
            .is_some_and(|t| t.results.as_ref().is_none_or(|r| r.source.is_test()))
    }

    /// Whether a Power Reserve Test is under way, not yet ended.
    pub(super) fn reserve_running(&self) -> bool {
        self.bench
            .test
            .reserve
            .as_ref()
            .is_some_and(|t| t.running())
    }

    /// Where a Power Reserve Test keeps its take: the picked watch's
    /// takes, or the library's Unsorted with none picked.
    pub(super) fn reserve_takes_dir(&mut self) -> Result<PathBuf, String> {
        self.ensure_library();
        match &self.library {
            Ok(Some(l)) => {
                if let Some(why) = &l.read_only {
                    return Err(why.clone());
                }
                match self.open_watch() {
                    Some(e) => Ok(e.dir.join(library::TAKES)),
                    None => l.unsorted_dir(),
                }
            }
            Ok(None) => Err("There is no library".into()),
            Err(e) => Err(format!("The library can't be read: {e}")),
        }
    }

    /// Audio seconds to true seconds for the session: the input's clock
    /// as measured while listening, else its stored correction.
    pub(super) fn to_true(&self) -> impl Fn(f64) -> f64 + use<> {
        let fit = self
            .bench
            .recording
            .clock_track
            .as_ref()
            .and_then(|c| c.fit.clone())
            .or_else(|| {
                self.reading_clock(
                    self.bench
                        .recording
                        .live
                        .as_ref()
                        .map_or(0.0, |l| l.duration_s()),
                )
            });
        move |s| fit.as_ref().map_or(s, |f| f.map(s))
    }

    /// The Power Reserve pane's toolbar: the position it runs in (set on
    /// the Current Position card), the keeping, and Start Test.
    pub(super) fn reserve_settings(&mut self, ui: &mut egui::Ui) {
        let running = self.reserve_running();
        // With a stand, a Positions menu (#3062, pick 2A); without one,
        // the run's one position, as before. Not over a run-down, whose
        // takes ran where the plan turned them (Hugh 199 on #3295).
        if self.reserve_positions_shown() {
            if self.station().stand.is_some() {
                self.reserve_positions_menu(ui, running);
            } else {
                self.reserve_position_line(ui, running);
            }
            theme::bar_gap(ui);
        }
        self.reserve_keep_and_start(ui, running);
    }

    /// Whether the toolbar names the positions a test would run in: not
    /// while a run-down is open, reading or read.
    pub(super) fn reserve_positions_shown(&self) -> bool {
        self.bench.test.run_down.is_none()
    }

    /// Without a stand, the toolbar's line naming the one position the
    /// run is in, set on the Current Position card.
    fn reserve_position_line(&mut self, ui: &mut egui::Ui, running: bool) {
        let pal = theme::pal(ui);
        let (p, n) = (self.bench.take.position, self.position_names);
        let named = p.named(n);
        let card = self.bench.test.position_card_title;
        let words = if running {
            format!("Runs in {named}")
        } else if self.names_no_position() {
            format!("Runs in the position set on the {card} card")
        } else {
            format!("Runs in {named}, set on the {card} card")
        };
        // Counted among the row's controls, so what follows it folds in time.
        let line = egui::Label::new(RichText::new(words).color(pal.text_secondary));
        let hint = if running {
            "The one position the watch runs down in, from wind to stop. Stop Test to \
                 change it."
                .to_string()
        } else {
            format!(
                "The one position the watch runs down in, from wind to stop: the one set on \
                 the {} card (or its key) when Start Test is pressed.",
                self.bench.test.position_card_title
            )
        };
        theme::bar_item(ui, "Runs In", |ui| ui.add(line).on_hover_text(hint));
    }

    /// The Power Reserve pane's toolbar after its positions: the keeping,
    /// New Test or Cancel Test, and the results' buttons.
    fn reserve_keep_and_start(&mut self, ui: &mut egui::Ui, running: bool) {
        ui.add_enabled_ui(!running, |ui| {
            theme::tool_choice(
                ui,
                "Keep",
                "What the take keeps once the run ends",
                &mut self.bench.test.reserve_keep_sound,
                &[
                    (
                        true,
                        Icon::Wave,
                        "Keep Sound",
                        "Keep the run's sound in the take, to measure again later; about a \
                         third of a GB an hour",
                    ),
                    (
                        false,
                        Icon::Sheet,
                        "Analysis Only",
                        "Keep the take as its analysis only, tens of MB: every pane still \
                         reads it, but it can't be measured again. The sound is never \
                         saved: it is analysed as it comes in, and the analysis so far is \
                         kept on the disk every 10 minutes",
                    ),
                ],
            );
        });
        // Start Test and Stop Test… are on the Listen card; set up, Cancel
        // Test leaves the Bench as it was.
        if !running {
            theme::bar_gap(ui);
            if self.ready_test() == Some(NewTake::PowerReserve) {
                if theme::tool_word_button(
                    ui,
                    Icon::Cross,
                    "Cancel Test",
                    "Leave the test set up, with nothing started or kept",
                    false,
                    None,
                ) {
                    self.leave_ready_test();
                }
            } else if theme::tool_word_button(
                ui,
                Icon::Plus,
                "New Test",
                "Set a Power Reserve Test up on a clear Bench: wind the watch fully, set the \
                 position on the Position card, then press Start Test on the Listen card. It \
                 runs until the watch stops, keeping the computer awake.",
                true,
                self.new_test_why_not(),
            ) {
                self.new_take(NewTake::PowerReserve, false);
            }
        }
        self.reserve_results_buttons(ui);
    }

    /// Why there is no run to save as CSV or copy: a run-down on show is
    /// read from several takes, each with its own table (#3871).
    pub(super) fn no_run_table(&self) -> &'static str {
        match self.bench.test.run_down {
            Some(_) => "It works on one take at a time: open one of the run-down's takes",
            None => "No run ended yet",
        }
    }

    /// The Power Reserve settings' Save as CSV… and Copy, for the run that
    /// ended last.
    fn reserve_results_buttons(&mut self, ui: &mut egui::Ui) {
        let done = self
            .bench
            .test
            .reserve
            .as_ref()
            .and_then(|t| t.results.clone());
        let nothing = done.is_none().then(|| self.no_run_table());
        theme::bar_gap(ui);
        let watch = self.bench.take.watch.trim().to_string();
        if theme::tool_button(
            ui,
            Icon::SaveTable,
            "Save as CSV…",
            "Save the watch, the run and its hour-by-hour table as a CSV file a spreadsheet \
             opens",
            nothing,
        ) {
            if let Some(r) = &done {
                let d = reserve::csv_dialog(&self.guided_dir());
                let text = reserve::results_text(r, &watch, ',');
                self.save_text_as(d, "the Power Reserve Test", text);
            }
        }
        if theme::tool_word_button(
            ui,
            Icon::Copy,
            "Copy",
            "Copy the watch, the run and its hour-by-hour table with tabs between the columns, \
             to paste into a spreadsheet or a message",
            false,
            nothing,
        ) {
            if let Some(r) = &done {
                ui.ctx().copy_text(reserve::results_text(r, &watch, '\t'));
                self.info_msg("Copied the Power Reserve Test".to_string());
            }
        }
    }

    /// Begin a Power Reserve Test: a new microphone session in the
    /// Current Position card's position, kept in the watch's takes when it
    /// ends.
    #[cfg(test)]
    pub(super) fn start_reserve(&mut self) {
        self.start_reserve_asked(false);
    }

    /// [`Self::start_reserve`], `asked` once the question about unsaved
    /// sound has been answered.
    pub(super) fn start_reserve_asked(&mut self, asked: bool) {
        if let Err(e) = self.reserve_takes_dir() {
            return self.error(format!("A Power Reserve Test can't keep its take: {e}"));
        }
        // Quick Listen's sound too, listening or not: a test of a watch
        // isn't its sound. The same question as a new take's; listening
        // stops once it is answered.
        if !asked && self.line_pick_asks() {
            self.confirm = Some(Confirm::ReserveStart);
            return;
        }
        if self.running() {
            self.pause();
        }
        self.message_past();
        self.reserve_session();
        self.start_microphone();
        // Once the input has opened, off the frame (#2698).
        self.when_opened(|a| {
            if a.running() && a.bench.session.recorder.is_some() {
                a.begin_reserve();
            }
        });
    }

    /// A fresh microphone session for a Power Reserve Test, in the
    /// position the card and the pane named, even where it came from a
    /// take opened over listening's own.
    pub(super) fn reserve_session(&mut self) {
        let pos = self.bench.take.position;
        if self.bench.recording.live.is_some() || self.bench.session.recorder.is_some() {
            self.new_session();
        }
        self.bench.take.position = pos;
        self.bench.recording.input = Input::Microphone;
        // Never Quick Listen, whose sound can go without a question: a
        // test keeps its take.
        self.bench.recording.quick_listen = false;
    }

    /// The test itself, once its session is listening: in the position the
    /// card has now, which it then holds.
    pub(super) fn begin_reserve(&mut self) {
        self.test_places();
        // A Power Reserve Test begins at full wind.
        self.started_from_full_wind(true);
        let wind_h = self.take_wind_h();
        let pos = self.bench.take.position;
        let started = self
            .bench
            .session
            .recorder
            .as_ref()
            .map_or_else(String::new, |r| r.started_utc().to_string());
        let now = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s());
        if let Some(l) = self.bench.recording.live.as_mut() {
            let n = l.config().max_beats.max(reserve::RUN_BEATS_KEPT);
            l.set_max_beats(n);
        }
        // Analysis Only reads the sound as it comes and never writes it
        // (#1514); when it can't, the sound is kept, and that is said.
        let keep_sound = self.bench.test.reserve_keep_sound || !self.start_kept();
        let mut t = reserve::Test::new(pos, keep_sound, started, now);
        t.wind_h = wind_h;
        self.bench.test.reserve = Some(t);
        self.bench.test.reserve_read_s = now;
        self.bench.test.reserve_hours_s = f64::NEG_INFINITY;
        self.bench.test.reserve_reading = None;
        // Thrown away before a stand turns it anywhere, or in one position,
        // the watch is where the card has it now (#3447, #3667).
        if self.station().stand.is_some() {
            self.bench_before_at(self.card_has_watch_at());
        }
        // With a stand and a cycle, it turns the watch to the first
        // position, and the run begins there.
        self.reserve_stand_begins();
        applog::info(&format!(
            "power reserve test started in {}, {}",
            pos.code(),
            if keep_sound {
                "keeping the sound"
            } else {
                "keeping the analysis only"
            }
        ));
        self.reveal_begun(Pane::PowerReserve);
    }

    /// The bench's work whether it is drawn or not, behind another tab or
    /// with the window minimised (#3512): save and read the sound that has
    /// come in, see its saves end, move its test and its test plan on, and
    /// stop a take with no beat heard (Stop With No Beat). No part of it
    /// may wait for a frame. Called from [`crate::pump`]'s thread.
    pub(crate) fn pump(&mut self) -> usize {
        let taken = self.poll_for(super::PUMP_BUDGET);
        self.guided_follow();
        self.bench_frame(false);
        self.reserve_follow();
        self.no_beat_follow();
        taken
    }

    /// [`Self::reserve_follow`] from a frame of the window, which draws
    /// again each second while the test runs.
    pub(super) fn reserve_tick(&mut self, ctx: &egui::Context) {
        self.reserve_follow();
        if self.reserve_running() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Follow a running Power Reserve Test, whether its pane shows or
    /// not: read the beats every few seconds, and end it at the stop or
    /// the time limit. Called from the window's frames and from the
    /// listening thread's ([`Self::pump`]), so a window that isn't drawn
    /// (minimised, a locked screen) still ends the test (#1647).
    pub(super) fn reserve_follow(&mut self) {
        self.reserve_write_again();
        self.kept_follow();
        if !self.reserve_running() {
            self.reserve_stand_ends();
            return;
        }
        let Some(live) = self.bench.recording.live.as_ref() else {
            return;
        };
        let now = live.duration_s();
        // Its stand first: no beat is read until the watch is in the
        // cycle's first position.
        if self.reserve_stand_follow(now) || !self.reserve_running() {
            return;
        }
        if now - self.bench.test.reserve_read_s < 2.0 {
            return;
        }
        self.bench.test.reserve_read_s = now;
        let beat_s = self.reserve_beat_s();
        let Some(live) = self.bench.recording.live.as_ref() else {
            return;
        };
        let ended = self.bench.test.reserve.as_mut().and_then(|t| {
            t.without(live.lost());
            t.update(live.beats(), beat_s, now)
        });
        if ended.is_some() {
            self.end_reserve();
            return;
        }
        // A plan Cycle's run so far counts from the wind once its first
        // beat is heard, as its results will (Hugh 199 on #3291).
        let wind_s = self.plan_wind_s();
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.wind_s = wind_s;
        }
        self.cut_cycle();
        self.reserve_cycle_turn(now, beat_s);
        self.keep_cycle_so_far();
        self.reserve_hours_follow(now);
    }

    /// The running test's hours so far, about once a minute, the take's
    /// sound `now` seconds long: the settled hours kept, the newest measured
    /// again. Where the settled ones are too, as after a change of lift
    /// angle, all are read in the background, those before on show until
    /// then: read here they held the window for seconds (#4681).
    fn reserve_hours_follow(&mut self, now: f64) {
        if let Some((on, reading)) = self.bench.test.reserve_reading.take() {
            if !reading.is_finished() {
                self.bench.test.reserve_reading = Some((on, reading));
                return;
            }
            if on != self.reserve_reads_on().read_at() {
                // Changed again meanwhile: read again now.
                self.bench.test.reserve_hours_s = f64::NEG_INFINITY;
            } else if let Ok(hours) = reading.join() {
                self.bench.test.reserve_hours_s = now;
                self.reserve_hours_read(0, hours, on);
                return;
            }
        }
        if now - self.bench.test.reserve_hours_s < power_reserve::READ_AGAIN_S {
            return;
        }
        self.bench.test.reserve_hours_s = now;
        let at = self.reserve_reads_on().read_at();
        let Some((run, kept, settled)) = self.bench.test.reserve.as_ref().and_then(|t| {
            let run = (t.heard.first_s?, t.heard.last_s?);
            Some((run, t.settled_at(&at), t.settled_hours()))
        }) else {
            return;
        };
        // On core's grid of true hours, so a pause or a card running
        // fast or slow doesn't shift the hours measured again (#642).
        let Some(read) = self.reserve_hours_reader(run, kept) else {
            return;
        };
        if kept < settled {
            self.bench.test.reserve_reading = Some((at, std::thread::spawn(read)));
        } else {
            self.reserve_hours_read(kept, read(), at);
        }
    }

    /// The running test's hours from hour `kept` on were read at `at`.
    fn reserve_hours_read(
        &mut self,
        kept: u32,
        (fresh, settled): HoursSoFar,
        at: power_reserve::ReadAt,
    ) {
        let mut first_chart = false;
        if let Some(t) = self.bench.test.reserve.as_mut() {
            let whole = |t: &reserve::Test| t.so_far.iter().any(|h| h.whole());
            let had = whole(t);
            t.hours_read(kept, fresh, settled, at);
            // The first whole hour brings the charts: room for them, once.
            first_chart = !had && whole(t);
        }
        if first_chart {
            let h = self.bench.test.reserve.as_ref().map_or(0.0, |t| {
                reserve::run_h(&t.so_far, true, self.bench.panes_view.reserve_shown())
            });
            grow_row(
                &mut self.bench.panes_view.panes.tiles,
                Pane::PowerReserve,
                h,
            );
        }
    }

    /// One beat, seconds, as the running test's runs are read
    /// ([`reserve::Test::run_beat_s`]), its rates held from the session's
    /// locks first ([`reserve::Test::hold_bph`], #2496).
    fn reserve_beat_s(&mut self) -> f64 {
        let Some(t) = self.bench.test.reserve.as_mut() else {
            return power_reserve::beat_s(None);
        };
        if let Some(live) = self.bench.recording.live.as_ref() {
            t.over(live.floors());
            t.hold_bph(live.beats(), live.bph());
        }
        t.run_beat_s()
    }

    /// What a running Power Reserve Test is read on: its beats at the
    /// test's rate (else the input's), the clock measured while listening
    /// (else the input's stored correction) and the take's breaks. The
    /// chart's hours and a plan Cycle's visits read the same (Norm 246).
    /// An opened take, or one just stopped once its clock is read, is on the
    /// clock its cards are, never one left from listening (Norm 263 on #4069).
    pub(super) fn reserve_inputs(&self) -> Option<ReserveInputs> {
        self.reserve_inputs_of(self.bench.recording.live.as_ref()?)
    }

    /// [`Self::reserve_inputs`] from `live`'s beats.
    pub(super) fn reserve_inputs_of(&self, live: &LiveAnalyzer) -> Option<ReserveInputs> {
        let bph = self.bench.test.reserve.as_ref().and_then(|t| t.bph);
        let log = steady::hours_log(live, bph.or(live.bph()))?;
        let fit =
            (self.reserve_heard_clock().cloned()).or_else(|| self.reading_clock(log.duration_s));
        let breaks = self.reading_breaks(&log);
        Some((log, fit, breaks))
    }

    /// The stretches of the bench's clock with no sound in them
    /// ([`LiveAnalyzer::lost`]).
    fn sound_lost(&self) -> Vec<(f64, f64)> {
        let live = self.bench.recording.live.as_ref();
        live.map_or_else(Vec::new, |l| l.lost().to_vec())
    }

    /// The clock measured while listening, where the run is read on it.
    pub(super) fn reserve_heard_clock(&self) -> Option<&timegrapher_core::clock::ClockFit> {
        (self.bench.recording.clock_track.as_ref())
            .filter(|_| !self.reserve_on_cards_clock())
            .and_then(|c| c.fit.as_ref())
    }

    /// The running test's hours over the audio seconds `run`, from hour
    /// `from` on ([`power_reserve::hours_of_run`]), on the session's
    /// clock, breaks and masks, ready to read here or in the background;
    /// for one turned through several positions, how many of its hours no
    /// later round can change ([`power_reserve::rounds::Rounds::settled`]).
    pub(super) fn reserve_hours_reader(
        &self,
        run: (f64, f64),
        from: u32,
    ) -> Option<impl FnOnce() -> HoursSoFar + Send + 'static> {
        let (log, fit, breaks) = self.reserve_inputs()?;
        let masked = self.bench.take.masked.clone();
        let lost = self.sound_lost();
        let temperature = self.temperature_log().into_owned();
        let visits = self.reserve_visits().unwrap_or_default().to_vec();
        let t = self.bench.test.reserve.as_ref()?;
        let (cycle, pauses) = (t.cycle.clone(), t.heard.silences());
        Some(move || {
            let sound = power_reserve::Sound {
                log: &log,
                clock: fit.as_ref(),
                breaks: &breaks,
                masked: &masked,
                lost: &lost,
                temperature: &temperature,
            };
            let rounds = cycle.as_ref().and_then(|c| c.rounds(&pauses));
            let hours = power_reserve::hours_of_run(&sound, run, from, &visits, rounds.as_ref());
            (hours, rounds.map(|r| r.settled(&sound, run.0)))
        })
    }

    /// The Power Reserve pane's row as the pane is first shown: with a
    /// run already read (a long take's, read before the pane showed, or a
    /// plan's run-down, Hugh 213 on #3496), grown to show its charts and
    /// table, as an opened run's take is; with none, left as it is, for
    /// the panes beside it (#3501).
    pub(super) fn grow_reserve_row(&mut self) {
        let test = self.bench.test.reserve.as_ref();
        let own = test.and_then(|t| t.results.as_ref()).map(|r| &r.hours);
        if let Some(hours) = self.run_down_read().map(|s| &s.hours).or(own) {
            let h = reserve::run_h(hours, false, self.bench.panes_view.reserve_shown());
            grow_row(
                &mut self.bench.panes_view.panes.tiles,
                Pane::PowerReserve,
                h,
            );
        }
    }

    /// A take opened whole that isn't a Power Reserve Test: when core
    /// reads it as a run ([`power_reserve::from_long_take`]: six hours or
    /// more of the watch heard, in one position), the pane shows that run
    /// as it shows a test's, saying where it came from. Nothing is written
    /// into the take, and the pane stays where it is. Read here and now,
    /// as the tests read it; the window reads it in the background
    /// ([`Self::long_reserve_shown`], #1014).
    #[cfg(test)]
    pub(super) fn reserve_from_long_take(&mut self) {
        if let Some(read) = self.long_take_reader() {
            self.bench.test.reserve = read();
        }
    }

    /// The reading of [`Self::reserve_from_long_take`], ready to run here
    /// or in the background: none when the pane already has a test or
    /// there is no take.
    pub(super) fn long_take_reader(
        &self,
    ) -> Option<impl FnOnce() -> Option<reserve::Test> + Send + 'static> {
        if self.reserve_is_test() || self.bench.test.reserve_unread {
            return None;
        }
        let live = self.engine_shown()?.clone();
        let (take_clock, opened) = (
            self.clock_shown().clone(),
            self.bench.take.take_breaks.is_some(),
        );
        let (ppm, take_breaks) = (
            self.bench.recording.clock.as_ref().map(|c| c.ppm),
            self.bench.take.take_breaks.clone(),
        );
        let temperature = self.temperature_log().into_owned();
        let codes: Vec<&'static str> = self
            .bench
            .session
            .stretches()
            .iter()
            .map(|(_, p)| p.code())
            .collect();
        let codes = if codes.is_empty() {
            vec![self.bench.take.position.code()]
        } else {
            codes
        };
        // Its settlings left out as a mask is, as session reads the run
        // (#1233); the run still starts at its first beat, so the log
        // leaves out only the masks by hand.
        let (by_hand, settlings) = (self.bench.take.masked.clone(), self.engine_masked());
        let (position, sound) = (
            self.bench.take.position,
            self.bench.keeping.no_sound.is_none(),
        );
        // The take opened kept as its analysis alone, whose folder says how
        // (core `power_reserve::of_take`); none for one heard here.
        let take = self
            .bench
            .keeping
            .no_sound
            .as_ref()
            .map(|_| PathBuf::from(&self.bench.keeping.opened_path));
        // Heard here and still listening, the run read a minute ago, where
        // nothing it rests on has changed since.
        let same = self.running() && self.bench.results.bg.reserve_of == Some(self.bench.take.rev);
        let before = (self.bench.test.reserve.as_ref())
            .filter(|_| same)
            .and_then(|t| t.results.clone());
        Some(move || {
            let log = steady::log_masked(&live, &by_hand)?;
            let fit = reading_clock(take_clock.as_ref(), opened, ppm, log.duration_s);
            let breaks = steady::reading_breaks(take_breaks.unwrap_or_default(), &log);
            let heard = power_reserve::Sound {
                log: &log,
                clock: fit.as_ref(),
                breaks: &breaks,
                masked: &by_hand,
                lost: live.lost(),
                temperature: &temperature,
            };
            let r = match take.as_deref() {
                None => power_reserve::from_long_take_so_far(
                    &heard,
                    &settlings,
                    &codes,
                    before.as_ref(),
                ),
                take => power_reserve::of_take(take, &heard, &settlings, &codes, sound),
            }?;
            let position = Position::from_name(&r.position).unwrap_or(position);
            let mut t = reserve::Test::new(position, r.sound_kept, String::new(), 0.0);
            // A test the app stopped in: the pane says what is kept of it
            // (Walter 297 on #3886).
            t.saved = take.filter(|p| timegrapher_core::checkpoint::only(p));
            t.ending = Some(r.ending);
            t.results = Some(r);
            Some(t)
        })
    }

    /// The hours of a run kept before they were read over whole rounds
    /// ([`power_reserve::Results::hours_left_out`], #3430), read again
    /// from the opened take's beats, ready for the background, or those of
    /// an ended run whose lift angle, say, has changed since
    /// ([`Self::reserve_outdated`]), read as at its end: none when the
    /// pane's run has its hours. With sound gone from its take they can't
    /// be (#4254): those kept show at what they were read on, else none.
    pub(super) fn old_hours_reader(&self) -> Option<ReadHours> {
        let t = self.bench.test.reserve.as_ref()?;
        if self.reserve_outdated() {
            let mut r = t.results.clone()?;
            if let (true, Some(dir), Some(on)) = (t.off_sound, &t.saved, &t.kept_on) {
                let now = self.reserve_reads_on();
                r = power_reserve::read_in(dir).ok().flatten().unwrap_or(r);
                let at = r.read_at.clone().unwrap_or_else(|| on.read_at());
                if on.bph != now.bph || !r.reads_same(&at, &now.read_at()) {
                    r.leave_out(at);
                }
                return Some(Box::new(move || Some(r)));
            }
            let (log, fit, breaks) = self.reserve_inputs()?;
            let (masked, lost) = (self.bench.take.masked.clone(), self.sound_lost());
            let temperature = self.temperature_log().into_owned();
            return Some(Box::new(move || {
                r.read_hours(&power_reserve::Sound {
                    log: &log,
                    clock: fit.as_ref(),
                    breaks: &breaks,
                    masked: &masked,
                    lost: &lost,
                    temperature: &temperature,
                });
                Some(r)
            }));
        }
        if t.off_sound {
            return None;
        }
        let mut r = (t.results.clone()).filter(power_reserve::Results::hours_left_out)?;
        let live = self.bench.recording.live.clone()?;
        let take = &self.bench.take;
        let (take_clock, take_breaks) = (take.take_clock.clone(), take.take_breaks.clone());
        let ppm = self.bench.recording.clock.as_ref().map(|c| c.ppm);
        let masked = take.masked.clone();
        let temperature = self.temperature_log().into_owned();
        Some(Box::new(move || {
            let log = steady::log_masked(&live, &masked)?;
            let opened = take_breaks.is_some();
            let fit = reading_clock(take_clock.as_ref(), opened, ppm, log.duration_s);
            let breaks = steady::reading_breaks(take_breaks.unwrap_or_default(), &log);
            r.read_hours(&power_reserve::Sound {
                log: &log,
                clock: fit.as_ref(),
                breaks: &breaks,
                masked: &masked,
                lost: live.lost(),
                temperature: &temperature,
            });
            Some(r)
        }))
    }

    /// The test has ended: stop listening, keep the take in the watch's
    /// history with its results, and as its analysis only if so picked.
    pub(super) fn end_reserve(&mut self) {
        self.pause();
        // The results go into the take with its sound, through
        // `results_files`.
        self.finish_reserve();
        // Ended before any sound came: no take (#3861).
        if self.nothing_heard() {
            self.bench.recording.kept_live = Default::default();
            return;
        }
        // With no watch picked, asked where it goes before it is saved.
        if self.open_watch().is_none() {
            self.bench.test.test_keep = Some(TestKeep::PowerReserve);
            return;
        }
        self.save_reserve();
    }

    /// The plan ends the run under way, its step's Until met or the plan
    /// stopping on its own: not said to be stopped by hand (#3318).
    pub(super) fn plan_ends_reserve(&mut self) {
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.ending = Some(power_reserve::Ending::PlanEnded);
        }
        self.end_reserve();
    }

    /// The stand couldn't turn the watch back, so the run under way ends:
    /// not said to be stopped by hand (#3738).
    pub(super) fn stand_ends_reserve(&mut self) {
        self.reserve_ended_by(power_reserve::Ending::TurnBackFailed);
        self.end_reserve();
    }

    /// The ended test's results, hour by hour as `timegrapher session`
    /// reads each stretch, with room in the pane for its charts and table.
    pub(super) fn finish_reserve(&mut self) {
        self.reserve_stand_ends();
        if let Some(e) = self.bench.test.reserve.as_ref().and_then(|t| t.ending) {
            applog::info(&format!("power reserve test ended: {}", e.short()));
        }
        self.read_reserve();
        self.keep_cycle_results();
        // The watch ran down: its wind no longer holds (#2001).
        let t = self.bench.test.reserve.as_ref();
        let endings = t.map(|t| [t.results.as_ref().map(|r| r.ending), t.ending]);
        if (endings.into_iter().flatten().flatten()).any(power_reserve::Ending::found_stopped) {
            self.wind_let_down();
        }
    }

    /// The ended test's results read from the beats heard, on the settings
    /// and masks on show.
    pub(super) fn read_reserve(&mut self) {
        let (to_true, read_on) = (self.to_true(), self.reserve_reads_on());
        let Some(t) = self.bench.test.reserve.as_mut() else {
            return;
        };
        // The wind each read set once a beat was heard: Stop Plan lets the
        // step go before the run ends (Walter 251 on #3291).
        let wind_s = t.wind_s;
        let mut results = t.finish(to_true).cloned();
        if let Some(r) = results.as_mut() {
            if let Some((log, fit, breaks)) = self.reserve_inputs() {
                r.read_hours(&power_reserve::Sound {
                    log: &log,
                    clock: fit.as_ref(),
                    breaks: &breaks,
                    masked: &self.bench.take.masked,
                    lost: &self.sound_lost(),
                    temperature: &self.temperature_log(),
                });
            }
            r.wind_s = wind_s;
        }
        let h = results
            .as_ref()
            .map(|r| reserve::run_h(&r.hours, false, self.bench.panes_view.reserve_shown()));
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.results = results;
            t.read_on = Some(read_on);
        }
        if let Some(h) = h {
            grow_row(
                &mut self.bench.panes_view.panes.tiles,
                Pane::PowerReserve,
                h,
            );
        }
    }

    /// A failure ends the running test at its last beat heard: the beats
    /// heard up to it read as a tick reads them, so a stop found there is
    /// the watch's own, else `ending`, at least that long and never a stop
    /// of the watch. The one rule for a failed recording, a failed input
    /// (#1380, #1882) and a stand that can't turn the watch back (#3738).
    fn reserve_ended_by(&mut self, ending: power_reserve::Ending) {
        let beat_s = self.reserve_beat_s();
        let Some(t) = self.bench.test.reserve.as_mut() else {
            return;
        };
        if let Some(live) = self.bench.recording.live.as_ref() {
            t.without(live.lost());
            t.update(live.beats(), beat_s, live.duration_s());
        }
        if t.running() {
            t.ending = Some(ending);
        }
    }

    /// How long the input has sent nothing, seconds.
    fn input_quiet_s(&self) -> f64 {
        let r = &self.bench.recording;
        (r.audio_at.unwrap_or(r.opened_at).elapsed()).as_secs_f64()
    }

    /// Whether the input has sent nothing for over 3 s, or is gone.
    pub(super) fn input_quiet(&self) -> bool {
        self.bench.recording.gone.is_some() || self.input_quiet_s() > 3.0
    }

    /// Whether the live microphone has sent nothing for over 3 s and so has
    /// failed: a take waits a stall out first
    /// ([`Self::waits_out`], #2004, #4530). Once sound arrives again, the
    /// stall's message goes, as core gives no break for a late backlog
    /// with nothing lost (Felix on #2018).
    pub(super) fn mic_stalled(&mut self) -> bool {
        if !self.input_quiet() {
            if self.says_stall() {
                self.message = None;
            }
            // Its sound can come before the opening's answer is read (#4788).
            if self.bench.recording.again.take().is_some() {
                let n = self.bench.station + 1;
                applog::info(&format!(
                    "Station {n}: sound is coming from the input again"
                ));
            }
            return false;
        }
        self.on_mic() && !self.waits_out(self.input_quiet_s())
    }

    /// Whether the message on show is a stall this bench said: another
    /// station's stays until that one is heard or stops.
    pub(super) fn says_stall(&self) -> bool {
        self.stall_said() && self.message_from == Some(self.tab_of(&self.bench))
    }

    /// Whether the message on show is a stall's, whichever bench said it.
    fn stall_said(&self) -> bool {
        let said = self.message.as_ref().map(|m| m.0.as_str());
        let kinds = [(true, true), (true, false), (false, true), (false, false)];
        said.is_some_and(|m| kinds.iter().any(|&(t, gone)| m == stall_words(t, gone)))
    }

    /// What the status line says on this bench's own tab in place of
    /// another's stall: its own, where it waits one out too (#4791).
    pub(super) fn own_stall(&self) -> Option<String> {
        let own = self.stall_said() && !self.says_stall();
        (own && self.on_mic() && self.input_quiet())
            .then(|| self.waits_out_words(self.input_quiet_s()))?
    }

    /// Whether the bench's input is a microphone, no recording replayed.
    fn on_mic(&self) -> bool {
        let capture = self.bench.recording.capture.as_ref();
        capture.is_some_and(|c| !c.is_file)
    }

    /// Whether a take waits out an input that has sent nothing for
    /// `quiet_s`: a stall (the computer busy, a USB hiccup, a sound card
    /// gone silent) for as long as a watch is given without a beat
    /// ([`power_reserve::STOP_AFTER_S`]), saying so and opening the input
    /// again meanwhile, so one stall never ends a take of days (#4530). An
    /// input that never sent any sound isn't waited for, but in a Power
    /// Reserve Test. Any time lost is a break, as after a sleep; a
    /// late backlog is read as it is. The input has failed only past that
    /// (#2004).
    pub(super) fn waits_out(&mut self, quiet_s: f64) -> bool {
        let Some(words) = self.waits_out_words(quiet_s) else {
            return false;
        };
        // Once a stall, however many times the message is put back.
        if self.bench.recording.again.is_none() {
            applog::warn(&format!("Station {}: {words}", self.bench.station + 1));
        }
        self.open_silent_again();
        // Two silent stations don't take turns at the one message.
        if !self.stall_said() {
            self.say(words, false);
        }
        true
    }

    /// [`Self::waits_out`] in words; none where the input isn't waited for.
    fn waits_out_words(&self, quiet_s: f64) -> Option<String> {
        let test = self.reserve_running();
        let r = &self.bench.recording;
        let waited = (test || r.audio_at.is_some()) && quiet_s <= power_reserve::STOP_AFTER_S;
        waited.then(|| stall_words(test, r.gone.is_some()))
    }

    /// The live input ended while a Power Reserve Test ran (a microphone
    /// unplugged, no sound arriving, or its stream gone; each but the last
    /// says why as an input failure): the run ends there
    /// ([`Self::reserve_ended_by`],
    /// [`power_reserve::Ending::InputFailed`]), and its take is kept with
    /// its results as Stop keeps it (#1882). Whether it did: not for a
    /// recording opened (`was_file`), or with no test running.
    pub(super) fn reserve_input_failed(&mut self, was_file: bool) -> bool {
        if was_file || !self.reserve_running() {
            return false;
        }
        self.reserve_ended_by(power_reserve::Ending::InputFailed);
        self.end_reserve();
        true
    }

    /// The recording failed while a Power Reserve Test ran: the run ends
    /// there, read to its last beat heard, at least that long and never a
    /// stop of the watch ([`power_reserve::Ending::RecordingFailed`]). Its
    /// results go into the take it was recording into, when it was; the
    /// take keeps its sound, as no save can follow a failed recording
    /// (#1380).
    pub(super) fn reserve_failed(&mut self) {
        if !self.reserve_running() {
            return;
        }
        self.reserve_ended_by(power_reserve::Ending::RecordingFailed);
        let kept = self.kept_running();
        if let Some(t) = self.bench.test.reserve.as_mut() {
            // Nothing follows to keep it as its analysis alone: the take
            // keeps its sound, and says so; read as it came, its analysis
            // is kept all the same.
            t.keep_sound = !kept;
        }
        self.finish_reserve();
        if self.kept_running() {
            return self.save_reserve();
        }
        if let Some(take) = self.bench.session.saved_to().map(Path::to_path_buf) {
            self.write_reserve_into(take);
        }
    }

    /// Write the ended run's results into its take `take`; when that
    /// fails, tried again a minute later ([`Self::reserve_write_again`]).
    pub(super) fn write_reserve_into(&mut self, take: PathBuf) {
        let Some(t) = self.bench.test.reserve.as_mut() else {
            return;
        };
        let Some(r) = t.results.clone() else {
            (t.unwritten, t.owed) = (None, false);
            t.take_bph = t.read_on.as_ref().map(|on| on.bph);
            return;
        };
        self.write_run_into(take, r);
    }

    /// [`Self::write_reserve_into`] of `r`, the run as `take` has it. A copy
    /// being written elsewhere took the run before, so it is still owed (#4586).
    pub(super) fn write_run_into(&mut self, take: PathBuf, r: power_reserve::Results) {
        let copying = (self.bench.keeping.saving.as_ref()).is_some_and(|s| s.dest != take);
        let Some(t) = self.bench.test.reserve.as_mut() else {
            return;
        };
        t.unwritten = None;
        if !copying {
            (t.owed, t.new_run) = (false, false);
        }
        let r = r.on_sound(|s| self.bench.session.sound_of(s));
        match power_reserve::write(&take, &r) {
            Ok(()) => {
                t.saved = Some(take);
                t.take_bph = t.read_on.as_ref().map(|on| on.bph);
                self.scan_library();
            }
            Err(e) => {
                applog::error(&format!(
                    "the power reserve results couldn't be written into {}: {e}",
                    take.display()
                ));
                t.unwritten = Some((take, Instant::now()));
            }
        }
    }

    /// Results whose write failed, written again once a minute until
    /// they are; the window draws for each try with no input
    /// ([`Self::reserve_retry_in`], #1405).
    fn reserve_write_again(&mut self) {
        let Some((take, at)) = self
            .bench
            .test
            .reserve
            .as_ref()
            .and_then(|t| t.unwritten.clone())
        else {
            return;
        };
        if at.elapsed() >= STREAM_RETRY {
            self.write_reserve_into(take);
        }
    }

    /// Write now, on every bench, the results whose write failed: whether
    /// none waits any more.
    pub(super) fn reserve_written_now(&mut self) -> bool {
        self.any_bench(|a| {
            let waiting = |a: &Self| a.bench.test.reserve.as_ref()?.unwritten.clone();
            let (take, _) = waiting(a)?;
            a.write_reserve_into(take);
            waiting(a)
        })
        .is_none()
    }

    /// How long until the next try at results whose write failed, for
    /// the window to draw then on its own.
    pub(super) fn reserve_retry_in(&self) -> Option<std::time::Duration> {
        let (_, at) = self.bench.test.reserve.as_ref()?.unwritten.as_ref()?;
        Some(STREAM_RETRY.saturating_sub(at.elapsed()))
    }

    /// Save the ended Power Reserve Test's take, with its results, into
    /// the picked watch's takes or Unsorted.
    pub(super) fn save_reserve(&mut self) {
        let Some((takes, started)) = self.reserve_take_start() else {
            return;
        };
        // Read as it came: kept as its analysis alone.
        if self.kept_running() {
            return self.save_kept(library::power_reserve_take_dir(&takes, &started));
        }
        let name = library::power_reserve_take_name(&started);
        // Its folder is made as it is named, so no other take started
        // this minute is given it (#1862).
        if let Some(r) = self.bench.session.recorder.as_mut() {
            if let Err(e) = r.claim_first_copy(&takes, &name) {
                self.look_at_saved_copy();
                return self.error(format!("The test's take couldn't be kept: {e}"));
            }
        }
        self.save_into(&takes);
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.saving = self.bench.keeping.saving.is_some();
        }
        self.reserve_saved();
    }

    /// Where the ended test's take goes: the picked watch's takes or
    /// Unsorted, and the local minute it started, which names its own new
    /// folder there ([`library::power_reserve_take_name`]). None, said,
    /// when there is no library to keep it in.
    fn reserve_take_start(&mut self) -> Option<(PathBuf, String)> {
        let takes = match self.reserve_takes_dir() {
            Ok(d) => d,
            Err(e) => {
                self.look_at_saved_copy();
                self.error(format!("The test's take couldn't be kept: {e}"));
                return None;
            }
        };
        let r = self.bench.session.recorder.as_ref()?;
        let started = watches::local_minute(r.started_utc())
            .unwrap_or_else(|| r.started_utc().replace(':', "."));
        Some((takes, started))
    }

    /// Once the test's take is written: note where, and keep it as its
    /// analysis only if so picked.
    pub(super) fn reserve_saved(&mut self) {
        if self.bench.keeping.saving.is_some() {
            return;
        }
        let Some(t) = self.bench.test.reserve.as_mut().filter(|t| t.saving) else {
            return;
        };
        t.saving = false;
        let keep_sound = t.keep_sound;
        let Some(saved) = self.bench.session.saved_to().map(Path::to_path_buf) else {
            return;
        };
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.saved = Some(saved.clone());
        }
        self.scan_library();
        if !keep_sound {
            self.start_take_keep(saved);
        }
    }

    /// The Power Reserve pane: the run so far, or its result.
    pub(super) fn reserve_pane(&mut self, ui: &mut egui::Ui) {
        if self.run_down_pane(ui) {
            return;
        }
        let free = if self.bench.test.reserve.is_none() {
            self.reserve_takes_dir().ok().and_then(|d| {
                let have = reserve::free_bytes(&d)?;
                let rate = self
                    .bench
                    .recording
                    .capture
                    .as_ref()
                    .map_or(48_000, |c| c.sample_rate);
                Some((have, reserve::bytes_needed(rate)))
            })
        } else {
            None
        };
        let watch = self.bench.take.watch.trim().to_string();
        // Its charts at a readable height, never a sliver under the strip.
        let shown = self.bench.panes_view.reserve_shown();
        if let Some(least) = reserve::least_h(self.bench.test.reserve.as_ref(), shown) {
            let above = ui.cursor().top() - self.bench.panes_view.pane_top;
            self.bench
                .panes_view
                .pane_need
                .insert(Pane::PowerReserve, above + least);
        } else {
            self.bench.panes_view.pane_need.remove(&Pane::PowerReserve);
        }
        if self.first_reading_of_run() {
            theme::reading_line(ui, "Reading the run so far…");
            return;
        }
        let set_up = self.reserve_set_up_line(self.bench.test.position_card_title);
        reserve::pane_first(
            ui,
            self.bench.test.reserve.as_ref(),
            free,
            &watch,
            (self.ready_test() == Some(NewTake::PowerReserve), &set_up),
            (
                self.bench.panes_view.reserve_info,
                shown,
                self.bench.panes_view.reserve_hide_outliers,
            ),
        );
    }
}

/// What the status line says while a take, a Power Reserve Test's or not,
/// waits out a stall ([`TimegrapherApp::waits_out`]), or an input `gone`.
fn stall_words(test: bool, gone: bool) -> String {
    let what = if test { "test" } else { "take" };
    let (why, unless) = match gone {
        true => (capture::GONE_TEXT, "it isn't back in"),
        false => (NO_SOUND, "none comes for"),
    };
    format!(
        "{why} The {what} carries on, and ends if {unless} {}.",
        fields::duration(power_reserve::STOP_AFTER_S)
    )
}
