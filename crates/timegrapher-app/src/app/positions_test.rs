//! The Positions Test pane: its settings, and the test's start, tick and end.

use super::*;

impl TimegrapherApp {
    /// The guided test that began at `began` runs to the end of the last
    /// stretch it marked: noted in the session, so a Settle changed later
    /// leaves its settling as it read it (#1956).
    fn note_test_span(&mut self, began: Option<f64>) {
        let Some(began) = began else { return };
        let end = self
            .bench
            .test
            .guided_measured
            .iter()
            .map(|m| m.1)
            .chain(self.bench.test.guided_unused.iter().map(|u| u.1))
            .fold(began, f64::max);
        self.bench.session.note_test(began, end);
    }

    /// Begin the Positions Test, listening first if need be, with the
    /// watch dial up: just after winding, or as the 24 hour half after the
    /// full-wind test `half`.
    pub(super) fn start_guided(&mut self, half: Option<guided::FullWind>) {
        self.start_guided_test(guided::Kind::Positions, half);
    }

    /// Begin the Dynamic Poise test, as the Positions Test begins, from
    /// the first of its eight upright stops, with the card at 10.
    pub(super) fn start_poise(&mut self) {
        self.bench.test.ten_positions = true;
        self.start_guided_test(guided::Kind::Poise, None);
    }

    /// Begin the Complication Test, as the Positions Test begins, in the
    /// position the card shows, with the complication off.
    pub(super) fn start_complication(&mut self) {
        self.start_guided_test(guided::Kind::Complication, None);
    }

    /// Begin the guided test of `kind`; `half` is the Positions Test's
    /// full-wind test for its 24 hour half.
    pub(super) fn start_guided_test(&mut self, kind: guided::Kind, half: Option<guided::FullWind>) {
        // One test to a take: after one, a new take (asking first about
        // sound not saved), never the stopped one carried on.
        if self.bench.test.guided.is_some() && !self.running() {
            return self.new_take(NewTake::of(kind), false);
        }
        // A test is never Quick Listen: its sound is saved or asked about,
        // not let go, even when it follows Quick Listen or runs on from it.
        self.bench.recording.quick_listen = false;
        // Whether this Start begins the take, or runs on in one listening.
        let fresh = !self.running() && !self.can_resume();
        if !self.running() {
            if self.can_resume() {
                self.resume_microphone();
            } else {
                self.start_microphone();
                if self.confirm == Some(Confirm::Microphone) {
                    // The test begins once the masks are answered for.
                    self.bench.test.guided_after_ask = Some((kind, half));
                    return;
                }
            }
        }
        // The test begins once the input has opened, off the frame (#2698).
        self.when_opened(move |a| a.begin_guided_test(kind, half, fresh));
    }

    /// The guided test of `kind` (with `half`, as [`Self::start_guided_test`])
    /// begins on the input listening; `fresh` when this Start began the
    /// take. Nothing when the input didn't open.
    pub(super) fn begin_guided_test(
        &mut self,
        kind: guided::Kind,
        half: Option<guided::FullWind>,
        fresh: bool,
    ) {
        if !self.running() {
            return;
        }
        // The list this test runs: a 24 hour half its full-wind test's.
        let list = half
            .as_ref()
            .map_or(self.bench.test.positions_list, guided::FullWind::list);
        let test = match (kind, half.clone()) {
            (guided::Kind::Poise, _) => guided::Test::poise(),
            (guided::Kind::Complication, _) => guided::Test::complication(self.bench.take.position),
            (_, Some(full)) => guided::Test::after(full),
            (_, None) if list == guided::List::Mine => {
                // My List with typed angles needs a stand to turn to them
                // (step A1d2): its choice is greyed without one, so only a
                // list or station changed under it gets here.
                let stand = self.station().stand.is_some();
                let test = guided::Test::of_stops(&self.my_list.stops);
                let (Some(t), None) = (test, self.my_list.lack(stand)) else {
                    let lack = self.my_list.lack(stand).unwrap_or(my_list::Lack::Empty);
                    self.info_msg(lack.not_started().to_string());
                    return;
                };
                t
            }
            (_, None) => guided::Test::of_list(list),
        };
        // A list with a 45° stop puts them on the card's ten (Hugh 159:
        // the test's own list, not the menu's).
        if kind == guided::Kind::Positions
            && !test.order().iter().all(|p| guided::ORDER.contains(p))
        {
            self.bench.test.ten_positions = true;
        }
        let stand = self.station().stand.is_some();
        self.test_places(stand && kind != guided::Kind::Complication);
        // Thrown away before the stand gets anywhere, the watch is where
        // the card has it now (#3447).
        if self.station().stand.is_some() {
            self.bench_before_at(self.card_has_watch_at());
        }
        // The Complication Test stays where the card is; the others begin
        // at their first stop.
        if kind != guided::Kind::Complication {
            if let Some(&first) = test.order().first() {
                if self.bench.take.position != first {
                    self.change_position(first);
                }
            }
        }
        // The Positions Test's full-wind step begins at full wind.
        if kind == guided::Kind::Positions && half.is_none() {
            self.started_from_full_wind(fresh);
        }
        // A Dynamic Poise Test keeps its Wind and Compare With, and at
        // Full Wind begins at full wind too (#2672).
        if kind == guided::Kind::Poise {
            self.poise_started(fresh);
        }
        self.bench.test.guided = Some(test.timed(
            self.bench.session.settle_len(),
            self.bench.test.guided_measure_s,
        ));
        // A stand picked for the station turns the watch (#3030).
        self.stand_begins_test();
        // By hand, on a take listening behind: from the sound of this Start.
        let late = self.late_by_hand_s();
        let from = self.heard_now().filter(|_| late > 0.0);
        if let (Some(t), Some(now)) = (self.bench.test.guided.as_mut(), from) {
            t.begins_at(now + late);
        }
        self.bench.test.positions_take = true;
        self.bench.test.guided_unused.clear();
        self.bench.test.guided_measured.clear();
        self.mask_engine();
        self.reveal_pane(match kind {
            guided::Kind::Positions => Pane::PositionsTest,
            guided::Kind::Poise => Pane::DynamicPoise,
            guided::Kind::Complication => Pane::Complication,
        });
    }

    /// Stop Test… answered Stop Test: the test ends now, keeping what it
    /// measured, as its natural end does.
    pub(super) fn stop_test(&mut self) {
        self.bench.test.stop_test_ask = false;
        let now = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s());
        if self.reserve_running() {
            if let Some(t) = self.bench.test.reserve.as_mut() {
                t.stop();
            }
            self.end_reserve();
        } else if self.guided_running() {
            self.end_guided(now, false);
        }
    }

    /// The question Stop Test… on the Listen card asks once: Keep
    /// Measuring, the default, or Stop Test, keeping what was measured.
    pub(super) fn stop_test_dialog(&mut self, ctx: &egui::Context) {
        if !self.bench.test.stop_test_ask {
            return;
        }
        if !self.test_listening() {
            self.bench.test.stop_test_ask = false;
            return;
        }
        let kept = match self.open_watch() {
            Some(e) => format!(" in {}", e.watch.name),
            None => String::new(),
        };
        let (title, body) = if self.reserve_running() {
            let run = self
                .bench
                .test
                .reserve
                .as_ref()
                .map_or(0.0, |t| t.run_so_far_s());
            (
                "Stop the Power Reserve Test?".to_string(),
                format!(
                    "The run so far, {} from the first beat heard, is kept{kept}. Its run time \
                     then says it was stopped by hand.",
                    power_reserve::run_text(run)
                ),
            )
        } else {
            let test = self.bench.test.guided.as_ref();
            let name = test.map_or("Positions Test", |t| t.kind.name());
            (
                format!("Stop the {name}?"),
                test.map_or_else(
                    || format!("The take so far is kept{kept}."),
                    |t| kept_so_far(t, &kept),
                ),
            )
        };
        let mut choice = None;
        theme::sheet(egui::Id::new("stop test")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(title).font(theme::semibold(15.0)));
            ui.add_space(4.0);
            ui.label(body);
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, "Keep Measuring", ""),
                    DialogButton::new(Role::Destructive, "Stop Test", ""),
                ],
            );
        });
        match choice {
            Some(0) => self.bench.test.stop_test_ask = false,
            Some(_) => self.stop_test(),
            None => {}
        }
    }

    /// Move the Positions Test on with the sound, whether its pane shows
    /// or not: read each position as it is measured, and keep what the
    /// strip marks.
    pub(super) fn guided_tick(&mut self, ctx: &egui::Context) {
        if self.guided_follow() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// [`Self::guided_tick`] with no window to draw, as the listening
    /// thread follows a test ([`Self::pump`]). Whether its phase
    /// counts, so shows a new time soon.
    pub(super) fn guided_follow(&mut self) -> bool {
        self.note_take_carries_on();
        let Some(now) = self.bench.recording.live.as_ref().map(|l| l.duration_s()) else {
            return false;
        };
        let ppm = self.reading_clock(now).map(|c| c.ppm);
        let Some(test) = self.bench.test.guided.as_mut() else {
            return false;
        };
        let phase = test.tick(now);
        let live = self.bench.recording.live.as_ref();
        let settled = live.map_or(0.0, |l| l.settled_s());
        let switch = live.and_then(|l| l.template_switch_s());
        let another_clock = test.read_on_another_clock(ppm);
        if test.needs_reading() || test.read_after(switch) || another_clock {
            if let Some(log) = self.guided_log() {
                let clock = self.reading_clock(log.duration_s);
                if let Some(test) = self.bench.test.guided.as_mut() {
                    test.bph_set = self
                        .bench
                        .recording
                        .live
                        .as_ref()
                        .and_then(|l| l.config().analysis.bph);
                    test.lift_deg = Some(self.bench.take.lift_deg);
                    let masked = &self.bench.take.masked;
                    test.read_on(&log, clock.as_ref(), masked, settled, switch);
                }
            }
        }
        let Some(test) = self.bench.test.guided.as_mut() else {
            return false;
        };
        self.bench.test.guided_unused = test.unused(now);
        self.bench.test.guided_measured = test.measured(now);
        let began = test.began_s();
        // The sixth position measured and read: the test ends by itself,
        // stops listening and keeps its take, as Stop does.
        let done =
            phase == guided::Phase::Turn && test.next_position().is_none() && !test.needs_reading();
        self.note_test_span(began);
        // The test's settlings leave the readings as a move's do.
        self.mask_engine();
        self.cut_test_settle(now);
        if done && self.running() {
            self.end_guided(now, true);
        }
        matches!(
            phase,
            guided::Phase::Settling(_)
                | guided::Phase::Measuring(_)
                | guided::Phase::Paused
                | guided::Phase::Held
                | guided::Phase::Moving
        )
    }

    /// The Positions Test ended at `now`, all six measured (`whole`) or
    /// stopped part way: the positions measured stay in the table, read
    /// together, and listening stops as at Stop, keeping the take.
    fn end_guided(&mut self, now: f64, whole: bool) {
        // Read at the rate its positions were measured at (#2375).
        let log = self.guided_log();
        // The stand stops where it is, torque off.
        self.stand_test_ended();
        let Some(mut test) = self.bench.test.guided.take() else {
            return;
        };
        if whole {
            test.advance(now);
        } else {
            test.stop(now);
        }
        match log {
            Some(log) => {
                let clock = self.reading_clock(log.duration_s);
                test.bph_set = self
                    .bench
                    .recording
                    .live
                    .as_ref()
                    .and_then(|l| l.config().analysis.bph);
                test.lift_deg = Some(self.bench.take.lift_deg);
                test.finish(&log, clock.as_ref(), &self.bench.take.masked);
                // Read again from its sound as saved, as `timegrapher
                // session` reads it, once its take is saved (#1958).
                test.saved_read = guided::SavedRead::Pending;
            }
            // No beat to read the stretches by: the test ends all the same,
            // keeping the positions already read (#1888).
            None => test.end_unread(),
        }
        self.bench.test.guided_unused = test.unused(now);
        self.bench.test.guided_measured = test.measured(now);
        let began = test.began_s();
        self.note_test_span(began);
        self.bench.test.guided = Some(test);
        self.mask_engine();
        self.stop_listening();
    }

    /// The watch and how it is read, for the test's saved and copied
    /// results.
    pub(super) fn guided_about(&self) -> guided::About {
        guided::About {
            watch: self.bench.take.watch.trim().to_string(),
            calibre: self.bench.take.calibre.clone(),
            bph: self.bench.take.bph.or_else(|| self.guided_bph()),
            lift_angle_deg: self.bench.take.lift_deg,
            names: self.position_names,
        }
    }

    /// The beat rate the guided test on the Bench reads its positions at
    /// (#2375): the rate set, else the one its first position was read
    /// at, so a rate heard later (another watch on the stand while the
    /// test waits to be turned, time it doesn't use) never reads again a
    /// position measured before. Before any is read, the rate heard now.
    pub(super) fn guided_bph(&self) -> Option<u32> {
        let live = self.bench.recording.live.as_ref();
        live.and_then(|l| l.config().analysis.bph)
            .or_else(|| self.tested_bph())
            .or_else(|| live.and_then(|l| l.bph()))
    }

    /// The beat rate the guided test's first position was read at; none
    /// with no test, or before one is read.
    pub(super) fn tested_bph(&self) -> Option<u32> {
        let test = self.bench.test.guided.as_ref()?;
        test.readings_so_far().first().map(|r| r.bph)
    }

    /// The take's beats as the guided test on the Bench reads them: at
    /// [`Self::guided_bph`], not the rate heard now (#2375).
    pub(super) fn guided_log(&self) -> Option<BeatLog> {
        steady::log_of_at(self.bench.recording.live.as_ref()?, self.guided_bph())
    }

    /// A guided test's take opened from `dir`: a 24 hour half's saved
    /// results, so its pane shows the run's table and comparison again,
    /// or a test of My List's, whose stops (typed angles among them) only
    /// its own table has rows for (#3062 step A1d2, Walter 213 on #2348);
    /// and the test's marks, so its strip shows it as it ran (#1957).
    /// Results the take isn't read as any more are read again first
    /// ([`results_again`], #3696).
    pub(super) fn load_saved_test(&mut self, dir: &Path) {
        self.bench.test.guided_saved = std::fs::read_to_string(dir.join(guided::RESULTS_FILE))
            .ok()
            .and_then(|t| guided::FullWind::from_json(&t).ok())
            .filter(|f| f.against.is_some() || f.list() == guided::List::Mine);
        self.bench.results.bg.results_again = None;
        if self.bench.test.guided_saved.is_some() && results_again::outdated(dir) {
            self.bench.test.guided_saved = None;
            self.read_results_again(dir);
        }
        self.load_test_marks(dir);
    }

    /// The Positions Test, if that is the guided test on the Bench.
    pub(super) fn positions_test(&self) -> Option<&guided::Test> {
        self.bench
            .test
            .guided
            .as_ref()
            .filter(|t| t.kind == guided::Kind::Positions)
    }

    /// Whether a Positions Test is under way, not yet finished.
    pub(super) fn guided_running(&self) -> bool {
        self.bench
            .test
            .guided
            .as_ref()
            .is_some_and(|t| t.readings.is_none())
    }

    /// Where the test's files are offered first: beside the saved take,
    /// or the folder Save offers.
    pub(super) fn guided_dir(&self) -> PathBuf {
        self.bench
            .session
            .saved_to()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from(&self.bench.keeping.save_dir))
    }

    /// The Positions Test pane's toolbar: start the test, load the
    /// full-wind results for the 24 hour half, the times in each
    /// position, and saving or copying the results.
    pub(super) fn positions_settings(&mut self, ui: &mut egui::Ui) {
        let running = self.guided_running();
        // The quantities first, at the left, always there, as on every
        // pane that plots them (design guide section 9, #1852): with no
        // gap after them, so the row still fits at 1000 pt.
        crate::steady::chart_switches(ui, &mut self.bench.panes_view.positions_series);
        // While it runs, the step panel and the Listen card carry its
        // buttons; set up, Cancel Test leaves the Bench as it was.
        if !running {
            theme::keep_next(ui);
            if self.ready_test() == Some(NewTake::Positions) {
                if theme::tool_word_button(
                    ui,
                    Icon::Back,
                    "Cancel Test",
                    "Leave the test set up, with nothing started or kept",
                    false,
                    None,
                ) {
                    self.leave_ready_test();
                }
            } else if theme::tool_word_button(
                ui,
                Icon::Listen,
                "New Test",
                &format!(
                    "Set a Positions Test up on a clear Bench: wind the watch, then press Start \
                     Test on the Listen card. It begins in Dial Up and leads the watch through \
                     the {} positions.",
                    self.next_list().0.name().to_lowercase()
                ),
                true,
                self.new_test_why_not(),
            ) {
                self.new_take(NewTake::Positions, false);
            }
        }
        // The Positions menu beside New Test, with no gap of its own, so
        // the row keeps to 1000 pt (Hugh 159).
        self.positions_list(ui, running);
        theme::bar_gap(ui);
        self.positions_wind(ui, running);
        theme::bar_gap(ui);
        self.positions_lengths(ui, running, ("Each Position", guided::Kind::Positions));
        self.positions_results(ui);
    }

    /// How many stops the Positions Test's list has, My List's unnamed
    /// ones too: what a plan step's planned length counts.
    pub(super) fn positions_list_n(&self) -> usize {
        match self.bench.test.positions_list {
            guided::List::Mine => self.my_list.stops.len(),
            l => l.order().len(),
        }
    }

    /// The list the next Positions Test runs, and whether it is a 24
    /// hour half's, which runs the list of its full-wind test (Hugh 159):
    /// the half is set whenever one is to compare with, as Start Test
    /// begins it. While one runs, its own list.
    pub(super) fn next_list(&self) -> (guided::List, bool) {
        // A Positions Test running: its own list (Walter 195).
        if let Some(t) = self
            .bench
            .test
            .guided
            .as_ref()
            .filter(|t| t.kind == guided::Kind::Positions && t.readings.is_none())
        {
            return (t.list(), t.full.is_some());
        }
        // Full-wind results are the next test's half only where they are
        // compared with: with a watch, in 24 Hours After alone; a pick
        // left showing in Full Wind runs nothing against it (Walter 195).
        let half = self
            .bench
            .test
            .guided_earlier
            .as_ref()
            .filter(|_| self.bench.test.guided_after || self.open_watch().is_none());
        match half {
            Some(full) => (full.list(), true),
            None => (self.bench.test.positions_list, false),
        }
    }

    /// The name of the stop the next Positions Test begins in: its
    /// list's first, My List's too (Walter 204). Empty where My List
    /// can't run, as no test is set up then.
    pub(super) fn next_first_stop(&self) -> &'static str {
        let names = self.position_names;
        let first = match self.next_list().0 {
            guided::List::Mine => {
                guided::Test::of_stops(&self.my_list.stops).and_then(|t| t.order().first().copied())
            }
            list => list.order().first().copied(),
        };
        first.map_or("", |p| p.name_in(names))
    }

    /// The Positions menu's button: the next list's 6 or 10, My List with
    /// the count of the stops it runs: a running test's, a 24 hour half's
    /// kept stops, else My List's now (Hugh 168).
    pub(super) fn positions_menu_label(&self) -> String {
        let (list, half) = self.next_list();
        if list != guided::List::Mine {
            return list.digits().to_string();
        }
        let running = (self.bench.test.guided.as_ref())
            .filter(|t| t.kind == guided::Kind::Positions && t.readings.is_none())
            .map(|t| t.order().len());
        let kept = (self.bench.test.guided_earlier.as_ref())
            .filter(|_| half)
            .map(|f| f.stops.len());
        my_list::name_of(running.or(kept).unwrap_or(self.my_list.stops.len()))
    }

    /// The Positions Test settings' Positions menu (#3062, steps A1b and
    /// A1c): the six, the ten or My List, the next test measures, then
    /// Edit My List…. Fixed while one runs; greyed for a 24 hour half,
    /// showing the list of the full-wind test it is set against. My List
    /// is greyed while it can't run ([`my_list::MyList::why_not`]).
    fn positions_list(&mut self, ui: &mut egui::Ui, running: bool) {
        let (mut pick, after) = self.next_list();
        let why = if running { FIXED_IN_TEST } else { AFTER_LIST };
        let names = self.position_names;
        let mine = my_list::name_of(self.my_list.stops.len());
        let shown = self.positions_menu_label();
        let mut edit = false;
        let mut menu = |ui: &mut egui::Ui| {
            // Its words 4 pt in from its sides, as the 6 | 10 switch's
            // were, so the row keeps to 1000 pt (Hugh 159).
            ui.spacing_mut().button_padding.x = MENU_PAD;
            egui::ComboBox::from_id_salt("positions list")
                .selected_text(shown.as_str())
                // As wide as its words and arrow, never cut (Hugh 168).
                .width(0.0)
                .wrap_mode(egui::TextWrapMode::Extend)
                .show_ui(ui, |ui| {
                    for l in guided::List::ALL {
                        ui.selectable_value(&mut pick, l, l.digits())
                            .on_hover_text(l.hint(names));
                    }
                    let stand = self.station().stand.is_some();
                    let can = self.my_list.why_not(stand).is_none();
                    let hint = self.my_list.hint(names, stand);
                    ui.add_enabled_ui(can, |ui| {
                        ui.selectable_value(&mut pick, guided::List::Mine, &mine)
                            .on_hover_text(&hint)
                            .on_disabled_hover_text(&hint);
                    });
                    ui.separator();
                    edit = ui
                        .button("Edit My List\u{2026}")
                        .on_hover_text("Change the stops of My List, and their order")
                        .clicked();
                })
                .response
                .on_hover_text(LIST_HINT);
        };
        ui.add_enabled_ui(!running && !after, |ui| {
            // No label in the row; named where it folds under "…".
            theme::bar_item(ui, "Positions", |ui| {
                if theme::in_toolbar(ui) {
                    menu(ui);
                } else {
                    theme::row(ui, "Positions", Some(LIST_HINT), menu);
                }
            });
        })
        .response
        .on_disabled_hover_text(why);
        if !after {
            self.bench.test.positions_list = pick;
        }
        if edit {
            self.edit_my_list();
        }
    }

    /// The Positions Test settings' Wind choice (Full Wind or 24 Hours After)
    /// with Compare With, or, with no watch open, Load Full Wind….
    fn positions_wind(&mut self, ui: &mut egui::Ui, running: bool) {
        if self.open_watch().is_some() {
            let was = self.bench.test.guided_after;
            ui.add_enabled_ui(!running, |ui| {
                theme::tool_choice(
                    ui,
                    "Wind",
                    &format!(
                        "When the test is run: just after a full wind, or 24 hours after it, \
                         set against the watch's full-wind test from {}",
                        guided::full_wind_ago()
                    ),
                    &mut self.bench.test.guided_after,
                    &[
                        (
                            false,
                            Icon::BarrelIn,
                            "Full Wind",
                            "Just after winding the watch fully",
                        ),
                        (
                            true,
                            Icon::Barrel24,
                            "24 Hours After",
                            "24 hours after the full-wind test, the watch neither wound nor \
                             worn since: set against that test, picked in Compare With",
                        ),
                    ],
                );
            })
            .response
            .on_disabled_hover_text(FIXED_IN_TEST);
            if self.bench.test.guided_after != was {
                self.find_full_wind();
            }
            if self.compare_with_shown() {
                theme::bar_gap(ui);
                self.compare_with(ui);
            }
        } else if !running {
            let load_hint = format!(
                "For the test 24 hours after winding: load the results saved from the test just \
                 after it ({} in a saved session's folder, or the file Save Results for 24 \
                 Hours… wrote). The next test is then set against them.",
                guided::RESULTS_FILE
            );
            if theme::tool_word_button(
                ui,
                Icon::BarrelIn,
                "Load Full Wind…",
                &load_hint,
                false,
                None,
            ) {
                self.load_earlier();
            }
        }
    }

    /// The Positions Test settings' Settle and Each Position fields.
    /// The Settle and the measuring time every guided test shares: one
    /// value each, so a change in one pane changes it in all (Peter, #1577).
    /// `each` names the measuring time in this pane: "Each Position", or the
    /// Complication Test's "Each Stretch".
    ///
    /// With a take on show and no test on the Bench, they say how that
    /// take was read, never that the app's settings made it (Hugh, #1733):
    /// a guided test's take gives its own Settle and measuring time as
    /// words, so neither is changed there ([`Self::recorded_settle`],
    /// #2263); on a plain take Settle stays live, as it reads the take
    /// again.
    pub(super) fn positions_lengths(
        &mut self,
        ui: &mut egui::Ui,
        running: bool,
        (each, kind): (&str, guided::Kind),
    ) {
        let recorded = self.recorded_lengths(ui.ctx(), kind);
        let settle_hint = if self.bench.test.guided.is_none() && self.take_on_show().is_some() {
            "How this take is read. Change it to read the take again."
        } else {
            "Seconds the watch is left to settle after every change of position, in any take \
             and in every guided test, before its beats are read. They show faint on the \
             strip and are left out of every reading. Every guided test shares it."
        };
        let words = |ui: &mut egui::Ui, words: String| {
            let pal = theme::pal(ui);
            ui.label(RichText::new(words).color(pal.text_secondary));
        };
        let settled = self.recorded_settle();
        let settle_hint = if settled.is_some() {
            "How long the watch settled after each turn in this take."
        } else {
            settle_hint
        };
        theme::tool_field(ui, "Settle", settle_hint, |ui| {
            if let Some(settled) = settled {
                return words(ui, settled);
            }
            ui.add_enabled_ui(!running, |ui| {
                let mut v = self.bench.session.settle_read();
                let a = fields::entry(ui, "settle", &mut v, guided::SETTLE_RANGE, &DURATION, 48.0);
                let b = fields::presets(ui, "settle-presets", &mut v, &SETTLES, fields::duration);
                if a || b {
                    // Every settle band redraws, and the table with it.
                    self.bench.session.resettle(v);
                    self.positions_moved(self.bench.take.position);
                }
            })
            .response
            .on_disabled_hover_text(FIXED_IN_TEST);
        });
        if let Some(recorded) = recorded {
            theme::tool_field(ui, each, &recorded_hint(each), |ui| words(ui, recorded));
            return;
        }
        theme::tool_field(
            ui,
            each,
            "Used by the guided tests only: how long each measures a position, or a \
             Complication Test's stretch. Every guided test shares it. Longer brings the \
             rate's ± down; a minute gives about half a second a day.",
            |ui| {
                ui.add_enabled_ui(!running, |ui| {
                    let mut v = self.bench.test.guided_measure_s;
                    let a = fields::entry(
                        ui,
                        "measure",
                        &mut v,
                        guided::MEASURE_RANGE,
                        &DURATION,
                        48.0,
                    );
                    let b =
                        fields::presets(ui, "measure-presets", &mut v, &MEASURES, fields::duration);
                    if a || b {
                        self.bench.test.guided_measure_s = v;
                    }
                })
                .response
                .on_disabled_hover_text(FIXED_IN_TEST);
            },
        );
    }

    /// With a guided test's take on show and no test on the Bench, how
    /// long each of its positions was read, as the `kind` of pane's table gives it, so the
    /// two never disagree (Walter on #1843): the Complication Test's own
    /// stretches on its pane, else the This Take table's. One length to
    /// the second, or "1 to 2 min" where they differ (Hugh, #1733). None
    /// until the table is read, or with nothing read, the fields then
    /// staying the app's.
    pub(super) fn recorded_lengths(
        &self,
        ctx: &egui::Context,
        kind: guided::Kind,
    ) -> Option<String> {
        if self.bench.test.guided.is_some() || self.take_on_show().is_none() {
            return None;
        }
        let lengths: Vec<f64> = if kind == guided::Kind::Complication {
            let t = self.bench.test.complication_saved.as_ref()?;
            t.stretches().iter().map(|s| s.2 - s.1).collect()
        } else if !self.bench.test.positions_take {
            // A plain take: the toolbar keeps the settings, for the next
            // test; its lengths are in the table's Duration (Hugh on
            // #1969: a 67 h take showed "67:29:10" as Each Position).
            return None;
        } else {
            let t = self.free_table_shown(ctx)?;
            t.six
                .0
                .iter()
                .chain(&t.upright.0)
                .map(|r| r.duration_s)
                .collect()
        };
        lengths_words(&lengths)
    }

    /// With a guided test's take on show and no test on the Bench, how
    /// long the watch settled before each stretch the test measured, by
    /// the marks it kept: a dash where it kept none (a take from before
    /// #1957). The field is words there, never one to change: a new Settle
    /// would cut into what the test measured, and Save would keep that
    /// (#2263). None on a plain take.
    pub(super) fn recorded_settle(&self) -> Option<String> {
        let test = &self.bench.test;
        let tests_take =
            self.marks_opened() || test.positions_take || test.complication_saved.is_some();
        if test.guided.is_some() || self.take_on_show().is_none() || !tests_take {
            return None;
        }
        // Each stretch measured, by the last settling before it.
        let settled = |&(from, _): &(f64, f64)| {
            (test.guided_unused.iter().rev())
                .find(|u| u.2 == guided::SETTLING && u.0 < from)
                .map(|u| u.1 - u.0)
        };
        let lengths: Vec<f64> = test.guided_measured.iter().filter_map(settled).collect();
        Some(lengths_words(&lengths).unwrap_or_else(|| "—".into()))
    }

    /// The Positions Test settings' Save as CSV…, Save as Text…, Copy and
    /// Save Results for 24 Hours…. The first three write the table the
    /// pane shows: the test's, an opened 24 hour half's saved results
    /// (#1706), or an opened take's This Take (#1660).
    /// Whether the pane has figures: the test's so far, kept or saved.
    fn positions_measured(&self, ctx: &egui::Context) -> bool {
        match self.positions_test() {
            Some(t) => !t.readings_so_far().is_empty(),
            None => self.positions_kept(ctx).is_some() || self.positions_saved().is_some(),
        }
    }

    fn positions_results(&mut self, ui: &mut egui::Ui) {
        let kept = self.positions_kept(ui.ctx());
        let saved = self.positions_saved().cloned();
        let nothing = (!self.positions_measured(ui.ctx())).then_some("Nothing measured yet");
        theme::bar_gap(ui);
        let about = self.guided_about();
        if theme::tool_button(
            ui,
            Icon::SaveTable,
            "Save as CSV…",
            "Save the watch, its calibre, the table, the means and the differences as a CSV \
             file a spreadsheet opens",
            nothing,
        ) {
            if let Some(file) = self.positions_csv_file(ui.ctx()) {
                let d =
                    guided::csv_dialog(guided::Kind::Positions, &about.watch, &self.guided_dir());
                self.save_text_as(d, "the Positions Test", file);
            }
        }
        if theme::tool_button(
            ui,
            Icon::SaveTable,
            "Save as Text…",
            "Save the watch, how it was read, the table and the notes under it as a plain-text \
             report to keep, print or send",
            nothing,
        ) {
            self.save_test_text(
                &about,
                guided::Kind::Positions,
                saved.as_ref(),
                kept.as_deref(),
            );
        }
        if theme::tool_word_button(
            ui,
            Icon::Copy,
            "Copy",
            "Copy the watch, its calibre and the table with tabs between the columns, to paste \
             into a spreadsheet or a message",
            false,
            nothing,
        ) {
            if let Some(text) = self.positions_export(ui.ctx(), '\t') {
                ui.ctx().copy_text(text);
                self.info_msg("Copied the Positions Test table".to_string());
            }
        }
        // Only a full-wind test's results are for the 24 hour half, and
        // only when it read a position (#1911).
        let kept = (nothing.is_none())
            .then(|| self.bench.test.guided.as_ref().and_then(|t| t.kept(&about)))
            .flatten();
        if let Some(k) = kept.filter(|k| k.wind_h.is_none()) {
            let hint = format!(
                "Save these results to load when you run the test again 24 hours after winding. \
                 Saving the session keeps them too, as {} in its folder.",
                guided::RESULTS_FILE
            );
            if theme::tool_word_button(
                ui,
                Icon::Barrel24,
                "Save Results for 24 Hours…",
                &hint,
                false,
                None,
            ) {
                let d = guided::results_dialog(&k, &self.guided_dir());
                self.save_text_as(d, "the Positions Test's results", k.to_json());
            }
        }
    }

    /// The table the pane shows as core `csv_report` writes it, fields
    /// split by `sep`: the test's, an opened 24 hour half's saved results
    /// (#1706), or an opened take's This Take (#1660). Copy takes it as
    /// it is; None when nothing is measured.
    pub(super) fn positions_export(&self, ctx: &egui::Context, sep: char) -> Option<String> {
        let about = self.guided_about();
        if let Some(t) = self.positions_test() {
            return Some(guided::export_text(t, &about, sep));
        }
        if let Some(s) = self.positions_saved() {
            return Some(guided::saved_export_text(s, &about, sep));
        }
        let kept = self.positions_kept(ctx)?;
        Some(guided::kept_rows_text(
            &kept,
            guided::Kind::Positions,
            &about,
            sep,
        ))
    }

    /// What Save as CSV… writes: [`Self::positions_export`] with commas,
    /// opening with a byte-order mark so a spreadsheet reads it as UTF-8
    /// (core `csv_report::file_text`, #2851).
    pub(super) fn positions_csv_file(&self, ctx: &egui::Context) -> Option<String> {
        self.positions_export(ctx, ',')
            .map(|t| timegrapher_core::csv_report::file_text(&t))
    }

    /// An opened 24 hour half's or My List test's saved results, as the
    /// pane shows them with no test on the Bench (#1706, #3062).
    pub(super) fn positions_saved(&self) -> Option<&guided::FullWind> {
        self.bench
            .test
            .guided_saved
            .as_ref()
            .filter(|_| self.bench.test.guided.is_none())
    }

    /// An opened take's six positions as the pane's This Take shows them,
    /// with no test on the Bench and no saved 24 hour half on show: None
    /// when none was read.
    pub(super) fn positions_kept(
        &self,
        ctx: &egui::Context,
    ) -> Option<Vec<timegrapher_core::session::Reading>> {
        let saved = self.bench.test.guided_saved.is_some() || self.results_reading();
        if self.bench.test.guided.is_some() || saved {
            return None;
        }
        self.free_table_shown(ctx)
            .map(|t| match self.opened_test() {
                true => guided::opened_readings(&t),
                false => t.six.0,
            })
            .filter(|k| !k.is_empty())
    }

    /// Whether the take on show is a Positions Test's, opened again: its
    /// table and exports are the test's, not This Take's (#2348).
    pub(super) fn opened_test(&self) -> bool {
        self.bench.test.positions_take && self.bench.test.guided.is_none() && !self.running()
    }

    /// Save as Text…: the plain-text report (core `text_report`) of the
    /// test of this `kind`, an opened 24 hour half's `saved_test` results,
    /// or an opened take's `kept` readings, to a file the person picks:
    /// the Positions Test's and Dynamic Poise's.
    pub(super) fn save_test_text(
        &mut self,
        about: &guided::About,
        kind: guided::Kind,
        saved_test: Option<&guided::FullWind>,
        kept: Option<&[timegrapher_core::session::Reading]>,
    ) {
        let dir = self.guided_dir();
        // The take's name, which starts with when it began: as saved, or
        // as opened; before it is saved, the test's own start, named the
        // same way.
        let saved = self
            .bench
            .session
            .saved_to()
            .map(Path::to_path_buf)
            .or_else(|| self.take_on_show())
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        let lift_known = self.lift_known();
        let test = self.bench.test.guided.as_ref().filter(|t| t.kind == kind);
        let text = match (test, saved_test, kept) {
            (Some(t), ..) => {
                let take = saved.unwrap_or_else(|| guided::began_name(t));
                guided::report_text(t, about, lift_known, Some(&take))
            }
            (None, Some(s), _) => Some(guided::saved_report_text(
                s,
                about,
                lift_known,
                saved.as_deref(),
            )),
            (None, None, Some(k)) => {
                guided::kept_report_text(k, kind, about, lift_known, saved.as_deref())
            }
            _ => None,
        };
        let Some(text) = text else { return };
        let d = guided::text_dialog(kind, &about.watch, &dir);
        self.save_text_as(d, "the text report", text);
    }

    /// The Positions Test pane: the banner and the tables, and what its
    /// buttons ask for.
    /// The pane's toolbar, with the Info toggle pinned at its right.
    pub(super) fn positions_tools(&mut self, ui: &mut egui::Ui, title: &str) {
        let mut info = self.bench.panes_view.positions_info;
        let hint = "Info: how the table for a take is read";
        theme::pane_toolbar_info(ui, title, &help::POSITIONS_TEST, (&mut info, hint), |ui| {
            self.positions_settings(ui);
            self.export_button(ui, Pane::PositionsTest);
        });
        self.bench.panes_view.positions_info = info;
    }

    /// Keep for this frame's tables and pictures the position being
    /// worked on now (Hugh 129 on #2967): the guided test's step while its
    /// `phase` (in this pane's test) settles or measures, else the Current
    /// Position of a free take while it listens.
    pub(super) fn note_worked_on(&self, ctx: &egui::Context, phase: Option<guided::Phase>) {
        let test = self
            .bench
            .test
            .guided
            .as_ref()
            .map(|t| (t.position().core(), phase));
        let free = self.shown_position().core();
        let listening = self.running() && !self.never_placed();
        let now = crate::position_lanes::worked_on(listening, test, free);
        crate::position_lanes::set_now(ctx, now);
    }

    pub(super) fn positions_pane(&mut self, ui: &mut egui::Ui) {
        self.bench.panes_view.results_rects[0] = Some(ui.max_rect());
        let now = self.bench.recording.live.as_ref().map(|l| l.duration_s());
        // A Dynamic Poise test is its own pane's: this one shows only how
        // the Positions Test runs.
        let ours = |t: &guided::Test| t.kind == guided::Kind::Positions;
        let phase = match (self.bench.test.guided.as_mut().filter(|t| ours(t)), now) {
            (Some(t), Some(now)) => Some(t.tick(now)),
            _ => None,
        };
        let phase = self.shown_phase(phase);
        self.note_worked_on(
            ui.ctx(),
            phase.filter(|_| self.bench.test.guided.as_ref().is_some_and(ours)),
        );
        let free = if self.bench.test.guided.is_none() && !self.results_reading() {
            self.free_table_shown(ui.ctx())
        } else {
            None
        };
        // A take on show being read again: that alone, not the words for
        // a pane with no take.
        let reading = self.free_table_reading() || self.results_reading();
        if self.bench.test.guided.is_none() && free.is_none() && reading {
            theme::reading_line(ui, "Reading the take…");
            return;
        }
        let live = match phase {
            Some(guided::Phase::Measuring(_)) => self.guided_live(ui.ctx()),
            _ => None,
        };
        // Set up as the 24 hours after half with no full-wind test to set
        // it against: said here, and Start Test waits.
        let note = self.start_test_why_not();
        let marks = free
            .as_ref()
            .map(|f| self.free_marks(f))
            .unwrap_or_default();
        let action = guided::pane(
            ui,
            self.bench.test.guided.as_ref().filter(|t| ours(t)),
            phase,
            self.bench.test.guided_earlier.as_ref(),
            self.bench.test.guided_saved.as_ref(),
            free.as_ref().map(|f| (f, &marks)),
            live.as_ref(),
            self.bench.session.settle_len(),
            self.open_watch().is_some(),
            note.as_deref(),
            (
                self.bench.test.position_card_title,
                self.bench.panes_view.positions_info,
                self.bench.panes_view.positions_series,
                self.ready_test() == Some(NewTake::Positions),
                (self.next_list().0, self.next_first_stop()),
            ),
        );
        if let Some(action) = action {
            self.positions_pane_action(action, now);
        }
    }

    /// A button in the Positions Test pane, the take's latest second
    /// `now` where one listens: Clear lets the full-wind test go, a take
    /// still being read for it included, and 24 Hours After with it; the
    /// rest are the test's own ([`Self::apply_guided_action`]).
    pub(super) fn positions_pane_action(&mut self, action: guided::Action, now: Option<f64>) {
        if action == guided::Action::ClearEarlier {
            self.set_compare_with(None, false);
            self.bench.test.guided_after = false;
            return;
        }
        let Some(now) = now else { return };
        self.apply_guided_action(action, now);
    }

    /// A guided test's banner button, from either test's pane (#1563):
    /// the step it asks for, then the strip's not-used and measured
    /// stretches and the mask follow the test.
    pub(super) fn apply_guided_action(&mut self, action: guided::Action, now: f64) {
        let (late, by_hand) = (self.late_s(), self.late_by_hand_s());
        let Some(mut test) = self.bench.test.guided.take() else {
            return;
        };
        // The sound from before this press is still to come. A stand's
        // arrival has waited for its own, but it turns for Next alone
        // (Norm 262 on #3710).
        let pressed = now + late;
        match action {
            // Noted in the take like a position picked by hand, so its
            // session.json follows the test. After the last stop there is
            // no Next: the test ends by itself.
            guided::Action::Next => {
                if let Some(p) = test.advance(now + by_hand) {
                    self.change_position(p);
                }
            }
            // Ended whole: listening carries on to measure the last
            // position again (#3012).
            guided::Action::Redo if test.last_again().is_some() => {
                self.bench.test.guided = Some(test);
                return self.measure_last_again();
            }
            guided::Action::Redo => test.redo(pressed),
            guided::Action::Pause => test.pause(now),
            guided::Action::Resume => test.resume(pressed),
            guided::Action::ClearEarlier => {}
        }
        self.put_test_back(test, now);
    }

    /// `test` back on the Bench at `now`, the strip's not-used and
    /// measured stretches and the mask following it.
    fn put_test_back(&mut self, test: guided::Test, now: f64) {
        self.bench.test.guided_unused = test.unused(now);
        self.bench.test.guided_measured = test.measured(now);
        let began = test.began_s();
        self.note_test_span(began);
        self.bench.test.guided = Some(test);
        self.mask_engine();
    }

    /// Whether the take a guided test on the Bench ran in can carry on
    /// listening, noted on the test for its banner each frame, before the
    /// panes draw (#3012).
    fn note_take_carries_on(&mut self) {
        let on = self.can_resume();
        if let Some(t) = self.bench.test.guided.as_mut() {
            t.take_carries_on = on;
        }
    }

    /// Restart on a test that ended whole (#3012): listening carries on
    /// in its take, as Listen carries on a paused one, and once the input
    /// has opened the test measures its last position again. Nothing
    /// changes when the input doesn't open.
    pub(super) fn measure_last_again(&mut self) {
        if !self.can_resume() {
            return;
        }
        self.resume_microphone();
        self.when_opened(Self::last_again_opened);
    }

    /// The input opened for [`Self::measure_last_again`]: the test's last
    /// position settles and is measured again from now.
    fn last_again_opened(&mut self) {
        if !self.running() {
            return;
        }
        let Some(now) = self.bench.recording.live.as_ref().map(|l| l.duration_s()) else {
            return;
        };
        let Some(mut test) = self.bench.test.guided.take() else {
            return;
        };
        if test.measure_last_again(now) {
            // Where the watch goes back to, noted in the take as a move.
            let p = test.position();
            if self.bench.take.position != p {
                self.change_position(p);
            }
        }
        self.put_test_back(test, now);
    }
}

/// `lengths` in one: to the second, or "1 to 2 min" where they differ.
/// None with none.
fn lengths_words(lengths: &[f64]) -> Option<String> {
    let least = lengths.iter().map(|l| l.round()).reduce(f64::min)?;
    let most = lengths.iter().map(|l| l.round()).reduce(f64::max)?;
    Some(fields::duration_range(least, most))
}

/// The greyed measuring field's hover, in that pane's word: "How long
/// each stretch was recorded in this take." under Each Stretch (Hugh on
/// #1843).
pub(super) fn recorded_hint(each: &str) -> String {
    let what = each.strip_prefix("Each ").unwrap_or(each).to_lowercase();
    format!("How long each {what} was recorded in this take.")
}

/// What Stop Test keeps of the guided test `t`, kept in `kept` (" in" a
/// watch, or nothing): each position measured, read or not; the
/// Complication Test's stretches by name, and that a stop before its
/// last Off leaves no On less Off (#2384).
pub(super) fn kept_so_far(t: &guided::Test, kept: &str) -> String {
    let n = t.stretches().len();
    if t.kind != guided::Kind::Complication {
        return match n {
            0 => format!("The take so far is kept{kept}, with no position measured yet."),
            1 => format!("The 1 position measured so far is kept{kept}."),
            n => format!("The {n} positions measured so far are kept{kept}."),
        };
    }
    let names: Vec<&str> = (0..n).map(|i| t.step_code(i)).collect();
    let names = names.join(", ");
    let what = match n {
        0 => format!("The take so far is kept{kept}, with no stretch measured yet."),
        1 => format!("The 1 stretch measured so far ({names}) is kept{kept}."),
        n => format!("The {n} stretches measured so far ({names}) are kept{kept}."),
    };
    match n < timegrapher_core::complication::ORDER.len() {
        true => format!(
            "{what} {} is worked out only once the last Off is measured.",
            timegrapher_core::complication::DIFFERENCE_NAME
        ),
        false => what,
    }
}

/// The Positions menu's button's padding beside its words, points.
const MENU_PAD: f32 = 4.0;

/// What the Positions menu is.
const LIST_HINT: &str = "Which positions the next Positions Test measures, in order";

/// Why the Positions menu is greyed for 24 Hours After.
const AFTER_LIST: &str =
    "24 Hours After measures the positions of the full-wind test it is set against.";
