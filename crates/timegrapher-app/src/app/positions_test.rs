//! The Positions Test pane: its settings, and the test's start, tick and end.

use super::*;

#[path = "positions_json_export.rs"]
mod positions_json_export;

/// A background read and export of the saved take.
pub(super) struct PositionsJsonSave {
    folder: PathBuf,
    path: PathBuf,
    chosen_path: PathBuf,
    work: crate::away::Away<Result<(), String>>,
}
impl PositionsJsonSave {
    /// Either end of the save is held, including another name for its
    /// folder (the picker may have reached it through a symlink).
    pub(super) fn holds_take(&self, take: &Path) -> bool {
        let holds = |p: &Path| self.folder.starts_with(p) || self.path.starts_with(p);
        holds(take) || take.canonicalize().is_ok_and(|p| holds(&p))
    }
}
use timegrapher_core::plan::{picks, RunDownPositions};
use timegrapher_core::session::Position as CorePosition;

/// New Test's and Start Test's hover, greyed, for the 24 hour half of a
/// test made with typed angles, before #3705 took them out.
pub(super) const TYPED_GONE: &str = "This test has typed angles, which are no longer measured";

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
        // A plan's step has its own positions, never the pane's (#3705).
        let test = match (kind, half.clone()) {
            (guided::Kind::Poise, _) => guided::Test::poise(),
            (guided::Kind::Complication, _) => guided::Test::complication(self.bench.take.position),
            (_, Some(full)) => guided::Test::after(full),
            (_, None) => guided::Test::of_positions(
                &(self.plan_step_positions()).unwrap_or_else(|| self.test_positions()),
            ),
        };
        // A list with a 45° stop puts them on the card's ten (Hugh 159:
        // the test's own list, not the menu's).
        if kind == guided::Kind::Positions
            && !test.order().iter().all(|p| guided::ORDER.contains(p))
        {
            self.bench.test.ten_positions = true;
        }
        self.test_places();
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
        self.reveal_begun(match kind {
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
            let run = (self.bench.test.reserve.as_ref()).and_then(|t| t.run_kept_s());
            (
                "Stop the Power Reserve Test?".to_string(),
                match run {
                    Some(run) => format!(
                        "The run so far, {} from the first beat heard to the last, is kept{kept}. \
                         Its run time then says it was stopped by hand.",
                        power_reserve::run_text(run)
                    ),
                    None => format!("The take so far is kept{kept}. It has no run yet."),
                },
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
        let again = test.read_on_another_clock(ppm) || test.read_beside_given_up();
        if test.needs_reading() || test.read_after(switch) || again {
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
        // The last position measured and read, or no beat heard to read any
        // by (#3870): the test ends by itself, stops listening and keeps
        // its take, as Stop does.
        let last = phase == guided::Phase::Turn && test.next_position().is_none();
        let done = last && (!test.needs_reading() || self.guided_bph().is_none());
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
            unread: Vec::new(),
            temperature: self.temperature_given(),
        }
    }

    /// [`Self::guided_about`] with why each position of the `kind` table on
    /// show has no figures, for what is saved and copied with no test on
    /// the Bench: the lines under an opened test's table, or those of the
    /// positions an opened take's left out (#4323). A test on the Bench has
    /// its own.
    pub(super) fn about_shown(&self, ctx: &egui::Context, kind: guided::Kind) -> guided::About {
        let mut about = self.guided_about();
        let table = (self.free_table_shown(ctx)).filter(|_| self.bench.test.guided.is_none());
        if let Some(t) = table {
            let saved = self.positions_saved();
            about.unread = match saved.filter(|_| kind == guided::Kind::Positions) {
                Some(s) => guided::saved_test_notes(s, &t),
                None => guided::left_out_lines(&self.marked_unread(&t), kind, self.opened_test()),
            };
        }
        about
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
    /// or a test of positions picked, whose stops (typed angles too, in one
    /// made before #3705) only its own table has rows for (Walter 213 on
    /// #2348);
    /// and the test's marks, so its strip shows it as it ran (#1957).
    /// Results the take isn't read as any more are read again first
    /// ([`results_again`], #3696).
    pub(super) fn load_saved_test(&mut self, dir: &Path) {
        self.load_saved_results(dir);
        self.saved_test_wind(dir);
        self.load_test_marks(dir);
    }

    /// Its results alone, as its take is read now: once masks are saved
    /// into it too (#4223).
    pub(super) fn load_saved_results(&mut self, dir: &Path) {
        self.bench.test.guided_saved = std::fs::read_to_string(dir.join(guided::RESULTS_FILE))
            .ok()
            .and_then(|t| guided::FullWind::from_json(&t).ok())
            .filter(|f| f.against.is_some() || !f.stops.is_empty());
        self.bench.results.bg.results_again = None;
        self.bench.results.bg.results_on_auto = false;
        self.bench.results.bg.results_as_kept = true;
        if self.bench.test.guided_saved.is_some() && results_again::outdated(dir) {
            self.bench.test.guided_saved = None;
            // At what is on show for an opened take: a beat rate or Auto
            // just picked is written to the take only after this starts.
            let opened = !self.bench.keeping.opened_path.is_empty();
            let at = opened.then(|| self.at_on_show());
            self.read_results_again(dir, at);
        }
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
                &format!(
                    "Set a Positions Test up on a clear Bench: wind the watch, then press Start \
                     Test on the Listen card. It begins in {} and leads the watch through {}.",
                    self.next_first_stop(),
                    self.next_list().0.positions()
                ),
                true,
                (self.new_test_why_not()).or(self.next_has_typed().then_some(TYPED_GONE)),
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

    /// The positions the Positions Test's picker holds.
    pub(super) fn test_positions(&self) -> Vec<CorePosition> {
        self.bench.test.test_positions.picked()
    }

    /// The positions of the plan's Positions Test step under way: its own.
    fn plan_step_positions(&self) -> Option<Vec<CorePosition>> {
        let i = self.plan_step_under_way()?;
        let run = &self.bench.test.plan_run.as_ref()?.run;
        run.plan.steps[i]
            .own_positions()
            .map(RunDownPositions::picked)
    }

    /// The positions the next Positions Test runs, and whether it is a 24
    /// hour half's, which runs its full-wind test's (Hugh 159): the half
    /// is set whenever one is to compare with, as Start Test begins it.
    /// While one runs, its own.
    pub(super) fn next_positions(&self) -> (Vec<Position>, bool) {
        // A Positions Test running: its own (Walter 195).
        if let Some(t) = self.positions_test().filter(|t| t.readings.is_none()) {
            return (t.order().to_vec(), t.full.is_some());
        }
        match self.next_half() {
            Some(full) => (guided::kept_order(full), true),
            None => {
                let ps = self.test_positions();
                (
                    ps.into_iter().filter_map(Position::of_core).collect(),
                    false,
                )
            }
        }
    }

    /// The full-wind results the next Positions Test is set against: only
    /// where they are compared with, so with a watch in 24 Hours After
    /// alone; a pick left showing in Full Wind runs nothing against it
    /// (Walter 195).
    fn next_half(&self) -> Option<&guided::FullWind> {
        (self.bench.test.guided_earlier.as_ref())
            .filter(|_| self.bench.test.guided_after || self.open_watch().is_none())
    }

    /// Whether the next test is the 24 hour half of one with typed angles.
    pub(super) fn next_has_typed(&self) -> bool {
        (self.next_half()).is_some_and(|f| f.stops.iter().any(|s| s.position().is_none()))
    }

    /// The set the next Positions Test runs, for the words that name it,
    /// and whether it is a 24 hour half's ([`Self::next_positions`]).
    pub(super) fn next_list(&self) -> (guided::List, bool) {
        let (ps, half) = self.next_positions();
        (guided::List::of(&ps), half)
    }

    /// The name of the position the next Positions Test begins in.
    pub(super) fn next_first_stop(&self) -> &'static str {
        let first = self.next_positions().0.first().copied();
        first.map_or("", |p| p.name_in(self.position_names))
    }

    /// The Positions Test settings' positions picker (#3705): its button
    /// their count, so the row keeps to 1000 pt (Hugh 159). Fixed while a
    /// test runs; greyed for a 24 hour half, showing the positions of the
    /// full-wind test it is set against.
    fn positions_list(&mut self, ui: &mut egui::Ui, running: bool) {
        let (next, after) = self.next_positions();
        let ps: Vec<CorePosition> = next.iter().map(|p| p.core()).collect();
        let names = self.position_names;
        let why = if running { FIXED_IN_TEST } else { AFTER_LIST };
        let shown = ps.len().to_string();
        let hover = format!("{LIST_HINT}. {}", picks::hover(&ps, names));
        let mut picked = None;
        let mut menu = |ui: &mut egui::Ui| {
            // Its words 4 pt in from its sides (Hugh 159).
            ui.spacing_mut().button_padding.x = MENU_PAD;
            let id = egui::Id::new("positions list");
            picked = position_picker::picker(ui, id, (&shown, &hover), (&ps, names), |_| {});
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
        .on_disabled_hover_text(format!("{} {why}", picks::hover(&ps, names)));
        if let Some(ps) = picked.filter(|_| !after) {
            self.bench.test.test_positions = picks::kept(&ps);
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
    /// stretches on its pane, what a Positions Test's own figures beside it
    /// were measured over ([`Self::kept_lengths`]), else the This Take table's. One length to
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
            self.stretch_lengths(self.bench.test.complication_saved.as_ref()?)
        } else if !self.bench.test.positions_take && !self.opened_poise_test() {
            // A plain take: the toolbar keeps the settings, for the next
            // test; its lengths are in the table's Duration (Hugh on
            // #1969: a 67 h take showed "67:29:10" as Each Position).
            return None;
        } else if let Some(kept) = self.kept_lengths(kind) {
            kept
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

    /// How long each stretch of the opened Complication Test `t` is read,
    /// less what is masked now: one that holds no reading has no length, as
    /// a position's (#4419).
    pub(super) fn stretch_lengths(&self, t: &guided::Test) -> Vec<f64> {
        use timegrapher_core::session::{holds_reading, settled_s, POSITION_MIN_S};
        (t.stretches().iter())
            .map(|s| settled_s(&self.bench.take.masked, s.1, s.2))
            .filter(|&held| holds_reading(held, POSITION_MIN_S))
            .collect()
    }

    /// Beside a Positions Test's own figures, how long each was measured
    /// over, which a change moves only once it is saved, as it does them
    /// (#4326, #4390). Those it kept: by the marks it kept, less what was
    /// masked then, as some of that sound can be gone since (#4336). Read
    /// again, or with no marks kept: by the take as it is saved, where a
    /// position with no figures, dashes in its row, has no length.
    fn kept_lengths(&self, kind: guided::Kind) -> Option<Vec<f64>> {
        let full = (self.positions_saved()).filter(|_| kind == guided::Kind::Positions)?;
        let bg = &self.bench.results.bg;
        let marked = bg.results_as_kept && !self.bench.test.guided_measured.is_empty();
        let Some((marks, ..)) = bg.opened_marks.as_ref().filter(|_| marked) else {
            return self.lengths_as_saved(&full.positions);
        };
        let lengths = marks
            .measured
            .iter()
            .zip(&full.positions)
            .map(|(&(a, b), row)| {
                let masked = timegrapher_core::session::masked_spans(&row.masked);
                timegrapher_core::session::settled_s(&masked, a, b)
            });
        Some(lengths.collect())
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
        Some(lengths_words(&self.settled_lengths()).unwrap_or_else(|| "—".into()))
    }

    /// How long the watch settled before each stretch measured, by the
    /// marks an opened take's test kept: none where it kept none.
    pub(super) fn settled_lengths(&self) -> Vec<f64> {
        let test = &self.bench.test;
        // Each stretch measured, by the last settling before it.
        let settled = |&(from, _): &(f64, f64)| {
            (test.guided_unused.iter().rev())
                .find(|u| u.2 == guided::SETTLING && u.0 < from)
                .map(|u| u.1 - u.0)
        };
        test.guided_measured.iter().filter_map(settled).collect()
    }

    /// The Settle of what is on show, for words that give one: an opened
    /// test's by its marks, to the second as [`Self::recorded_settle`]
    /// has it, the middle one where they differ. Its session's settlings
    /// hold the wait before each Start too, so [`Session::settle_read`]
    /// is for a take whose marks give none (#4369).
    pub(super) fn settle_shown(&self) -> f64 {
        let opened = self.bench.test.guided.is_none() && self.take_on_show().is_some();
        let mut kept = match opened {
            true => self.settled_lengths(),
            false => Vec::new(),
        };
        kept.sort_by(f64::total_cmp);
        (kept.get(kept.len() / 2)).map_or_else(|| self.bench.session.settle_read(), |s| s.round())
    }

    /// When an opened take's test began, seconds into the take, by the
    /// marks it kept: the first after the time before it.
    pub(super) fn opened_test_began_s(&self) -> Option<f64> {
        let test = &self.bench.test;
        let measured = test.guided_measured.first()?.0;
        let marks = test.guided_unused.iter();
        let first = marks.filter(|u| u.2 != guided::BEFORE_TEST).map(|u| u.0);
        Some(first.fold(measured, f64::min))
    }

    /// Whether the pane has figures: the test's so far, kept or saved.
    fn positions_measured(&self, ctx: &egui::Context) -> bool {
        match self.positions_test() {
            Some(t) => !t.readings_so_far().is_empty(),
            None => self.positions_kept(ctx).is_some() || self.positions_saved().is_some(),
        }
    }

    /// Save Results and Copy: the files and table on show, except JSON,
    /// which reads the saved take itself.
    fn positions_results(&mut self, ui: &mut egui::Ui) {
        let measured = self.positions_measured(ui.ctx());
        if self.positions_saved().is_some() {
            // Starts the read of its reasons, which the buttons wait for.
            let _ = self.free_table_shown(ui.ctx());
        }
        let nothing = self.no_export(measured);
        theme::bar_gap(ui);
        self.positions_save_menu(ui, measured, nothing);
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
    }

    /// One compact control in the toolbar, or a submenu under its … menu.
    fn positions_save_menu(&mut self, ui: &mut egui::Ui, measured: bool, nothing: Option<&str>) {
        const LABEL: &str = "Save Results";
        const HINT: &str =
            "Save Results: Save the results to a file, for a spreadsheet, a report or another \
             program";
        theme::note_icon(ui, Icon::SaveTable, LABEL);
        theme::bar_item(ui, LABEL, |ui| {
            let disabled = nothing.map(|reason| format!("{LABEL}: {reason}"));
            ui.add_enabled_ui(nothing.is_none(), |ui| {
                if !theme::in_toolbar(ui) {
                    ui.menu_button(LABEL, |ui| self.positions_save_items(ui, measured))
                        .response
                        .on_hover_text(HINT)
                        .on_disabled_hover_text(disabled.as_deref().unwrap_or_default());
                    return;
                }
                let pal = theme::pal(ui);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(40.0, 26.0), egui::Sense::click());
                let open =
                    egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
                if resp.hovered() || open {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(theme::CONTROL_RADIUS),
                        pal.control_hover,
                    );
                }
                let enabled = ui.is_enabled();
                let ink = if enabled {
                    pal.text_secondary
                } else {
                    pal.text_tertiary
                };
                let icon =
                    egui::Rect::from_min_size(rect.min + Vec2::splat(4.0), Vec2::splat(18.0));
                crate::icons::draw(ui.painter(), icon, Icon::SaveTable, ink);
                theme::small_menu_arrow(ui, rect);
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, LABEL)
                });
                let resp = resp
                    .on_hover_text(HINT)
                    .on_disabled_hover_text(disabled.as_deref().unwrap_or_default());
                egui::Popup::menu(&resp).show(|ui| self.positions_save_items(ui, measured));
            });
        });
    }

    /// The same items in either form of Save Results. The empty test has
    /// no 24-hour result, and the other items still have their own reasons.
    pub(super) fn positions_save_items(&mut self, ui: &mut egui::Ui, measured: bool) {
        let nothing = self.no_export(measured);
        let about = self.guided_about();
        let kind = guided::Kind::Positions;
        if save_result_item(
            ui,
            "Save as CSV…",
            "Save the watch, its calibre, the table, the means and the differences as a CSV \
             file a spreadsheet opens",
            nothing,
        ) {
            if let Some(file) = self.positions_csv_file(ui.ctx()) {
                let take = self.test_take_name(kind);
                let dir = self.guided_dir();
                let d = guided::csv_dialog(kind, &about.watch, take.as_deref(), &dir);
                self.save_text_as(d, "the Positions Test", file);
            }
        }
        if save_result_item(
            ui,
            "Save as Text…",
            "Save the watch, how it was read, the table and the notes under it as a plain-text \
             report to keep, print or send",
            nothing,
        ) {
            let kept = self.positions_kept(ui.ctx());
            let saved = self.positions_saved().cloned();
            self.save_test_text(
                &self.about_shown(ui.ctx(), kind),
                kind,
                saved.as_ref(),
                kept.as_deref(),
            );
        }
        if save_result_item(
            ui,
            "Save as JSON…",
            "Save the saved take's measurements and session details for another program to read. \
             The file can hold the owner's name, your notes and folder paths on this computer.",
            self.no_positions_json_export(measured),
        ) {
            self.positions_json_asked();
        }
        // Only a full-wind test's results are for the 24 hour half, and
        // only when it read a position (#1911).
        let kept = measured
            .then(|| self.bench.test.guided.as_ref().and_then(|t| t.kept(&about)))
            .flatten();
        if let Some(k) = kept.filter(|k| k.wind_h.is_none()) {
            ui.separator();
            let hint = format!(
                "Save these results to load when you run the test again 24 hours after winding. \
                 Saving the session keeps them too, as {} in its folder.",
                guided::RESULTS_FILE
            );
            if save_result_item(ui, "Save Results for 24 Hours…", &hint, nothing) {
                let d = guided::results_dialog(&k, &self.guided_dir());
                self.save_text_as(d, "the Positions Test's results", k.to_json());
            }
        }
    }

    /// Why a guided test's table can't be saved or copied: nothing
    /// `measured`, or its figures being read from its saved take, so that
    /// none leaves the app that the next moment replaces (#4166).
    pub(super) fn no_export(&self, measured: bool) -> Option<&'static str> {
        let test = self.bench.test.guided.as_ref();
        if !measured {
            return Some("Nothing measured yet");
        }
        // An opened test's reasons are read from its take, once that is
        // analysed.
        let opening = self.bench.session.state() == session::State::Analysing;
        let notes = self.positions_saved().is_some() && (opening || self.free_table_reading());
        (notes || test.is_some_and(guided::Test::reads_saved))
            .then_some("Analysing the saved take: wait for its figures")
    }

    fn positions_json_folder(&self) -> Option<PathBuf> {
        self.take_held()
            .or_else(|| {
                self.take_on_show()
                    .and_then(|p| compare_take::take_dir_of(&p))
            })
            .filter(|dir| dir.join(MANIFEST).is_file())
    }

    /// JSON describes the saved take, not measurements still in memory.
    pub(super) fn no_positions_json_export(&self, measured: bool) -> Option<&'static str> {
        if self.bench.keeping.positions_json.is_some() {
            return Some("Reading the saved take to save JSON…");
        }
        if let Some(why) = self.no_export(measured) {
            return Some(why);
        }
        if self.running() {
            return Some("Stop and save the take first: JSON is written from the saved take");
        }
        let Some(folder) = self.positions_json_folder() else {
            return Some("Save the take first: JSON is written from the saved take");
        };
        // A JSON destination can be anywhere, including inside either
        // name of a moving library. No JSON save starts during a move.
        if self.library_moving.is_some() {
            return Some("Wait for the Watches folder to finish moving");
        }
        if self.bench.keeping.saving.is_some()
            || self.bench.keeping.analysis_save.is_some()
            || self.bench.keeping.take_keep.is_some()
        {
            return Some("Wait for the take to finish saving");
        }
        if self.unsaved_s() > 0.0 || self.metadata_unsaved() || self.marks_unsaved() {
            return Some("Save the changes to the take first: JSON is written from the saved take");
        }
        if !self.positions_json_settings_match(&folder) {
            return Some(
                "The settings differ from the saved take's: JSON is written from the saved take",
            );
        }
        None
    }

    /// The saved session's reading settings must still be those of the
    /// pane. An opened take outside Watches does not save a setting pick.
    fn positions_json_settings_match(&self, folder: &Path) -> bool {
        use timegrapher_core::{set_rate, take};
        let Ok(Some((saved, _))) = read_manifest(folder) else {
            return false;
        };
        let now = self.settings_now();
        let calibre = saved
            .calibre
            .as_deref()
            .and_then(|n| take::calibre_named(n, &self.cal.user));
        // The plain session command's own precedence, including a take
        // recorded on Auto or kept as analysis alone.
        let mut read = take::stream_settings(&saved, calibre.as_ref(), take::Given::default());
        set_rate::read_as_recorded(folder, &mut read.analysis);
        let named = saved
            .calibre
            .as_deref()
            .filter(|name| !name.is_empty())
            .map(|name| self.cal.current_name(name));
        now.calibre == named
            && now.bph == read.analysis.bph
            && now.lift == Some(read.analysis.amplitude.lift_deg)
            && now.lift_known == Some(read.analysis.lift_known)
            && self.escapement() == read.analysis.amplitude.escapement
            && now.usb_whine.unwrap_or_default() == read.analysis.usb_whine
    }

    pub(super) fn positions_json_asked(&mut self) {
        let Some(folder) = self.positions_json_folder() else {
            return;
        };
        if self.no_positions_json_export(true).is_some() {
            return;
        }
        let take_no = self.bench.recording.take_no;
        let kind = guided::Kind::Positions;
        let name = guided::save_file_name(
            kind,
            &self.guided_about().watch,
            self.test_take_name(kind).as_deref(),
            "json",
        );
        let dialog = rfd::FileDialog::new()
            .set_title("Save the Positions Test as JSON")
            .set_file_name(name)
            .set_directory(self.guided_dir())
            .add_filter("JSON", &["json"]);
        self.pick(Picker::one(dialog, Pick::Save, move |a, path| {
            if a.bench.recording.take_no != take_no
                || a.positions_json_folder().as_ref() != Some(&folder)
                || a.no_positions_json_export(true).is_some()
            {
                a.info_msg("The take has changed. Save it and try exporting JSON again.".into());
                return;
            }
            a.notes_try();
            let folder = match folder.canonicalize() {
                Ok(folder) => folder,
                Err(e) => return a.error(format!("The saved take could not be opened: {e}")),
            };
            let chosen_path = path;
            let path = match positions_json_export::outside_take(&folder, &chosen_path) {
                Ok(path) => path,
                Err(why) => return a.error(why),
            };
            let output = path.clone();
            let software = report::software();
            a.bench.keeping.positions_json = Some(PositionsJsonSave {
                folder: folder.clone(),
                path,
                chosen_path,
                work: crate::away::Away::run("positions JSON", move || {
                    positions_json_export::write_saved_positions_json(&folder, &output, software)
                }),
            });
            a.info_msg("Reading the saved take to save JSON…".into());
        }));
    }

    pub(super) fn poll_positions_json(&mut self) {
        let Some(saved) = self.bench.keeping.positions_json.as_ref() else {
            return;
        };
        let Some(answer) = saved.work.answer() else {
            return;
        };
        let path = saved.chosen_path.display().to_string();
        self.bench.keeping.positions_json = None;
        match answer.and_then(|result| result) {
            Ok(()) => self.info_msg(format!("Saved the Positions Test as JSON to {path}")),
            Err(why) => {
                self.stay_open();
                self.error(format!("Couldn't save the Positions Test as JSON: {why}"));
            }
        }
    }

    /// The table the pane shows as core `csv_report` writes it, fields
    /// split by `sep`: the test's, an opened 24 hour half's saved results
    /// (#1706), or an opened take's This Take (#1660). Copy takes it as
    /// it is; None when nothing is measured.
    pub(super) fn positions_export(&self, ctx: &egui::Context, sep: char) -> Option<String> {
        let about = self.about_shown(ctx, guided::Kind::Positions);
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

    /// An opened 24 hour half's saved results, or those of a test of
    /// positions picked, as the pane shows them with no test on the Bench
    /// (#1706, #3062): none at a lift angle no longer on show (#4211).
    pub(super) fn positions_saved(&self) -> Option<&guided::FullWind> {
        self.bench
            .test
            .guided_saved
            .as_ref()
            .filter(|_| self.bench.test.guided.is_none() && !self.results_at_old_settings())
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

    /// The name of the take the test of this `kind` on show is in, which
    /// starts with when it began: as saved, or as opened; before it is
    /// saved, the test's own start, named the same way.
    pub(super) fn test_take_name(&self, kind: guided::Kind) -> Option<String> {
        let saved = (self.bench.session.saved_to().map(Path::to_path_buf))
            .or_else(|| self.take_on_show())
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        let test = self.bench.test.guided.as_ref().filter(|t| t.kind == kind);
        saved.or_else(|| test.map(guided::began_name))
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
        let take = self.test_take_name(kind);
        let take = take.as_deref();
        let lift_known = self.lift_known();
        let test = self.bench.test.guided.as_ref().filter(|t| t.kind == kind);
        let text = match (test, saved_test, kept) {
            (Some(t), ..) => guided::report_text(t, about, lift_known, take),
            (None, Some(s), _) => Some(guided::saved_report_text(s, about, lift_known, take)),
            (None, None, Some(k)) => guided::kept_report_text(k, kind, about, lift_known, take),
            _ => None,
        };
        let Some(text) = text else { return };
        let d = guided::text_dialog(kind, &about.watch, take, &dir);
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
        if self.bench.keeping.positions_json.is_some() {
            theme::reading_line(ui, "Reading the saved take to save JSON…");
        }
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
        let line = self.temperature().map(|t| t.line());
        let action = guided::pane(
            ui,
            self.bench.test.guided.as_ref().filter(|t| ours(t)),
            phase,
            self.bench.test.guided_earlier.as_ref(),
            self.bench.test.guided_saved.as_ref(),
            free.as_ref().map(|f| (f, &marks)),
            live.as_ref(),
            self.settle_shown(),
            self.open_watch().is_some(),
            note.as_deref(),
            (
                self.bench.test.position_card_title,
                self.bench.panes_view.positions_info,
                self.bench.panes_view.positions_series,
                self.ready_test() == Some(NewTake::Positions),
                (self.next_list().0, self.next_first_stop()),
                line.as_deref(),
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
        // The sound from before this press is still to come. A stand's Next
        // is given as it arrives, once its sound is in (Norm 262 on #3710).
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
    /// panes draw (#3012). Not while a plan runs: its step is over, and a
    /// position measured again hours into the wait would count as measured
    /// at full wind (#4246).
    fn note_take_carries_on(&mut self) {
        let on = self.can_resume() && !self.plan_running();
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

/// A Save Results menu item, with the same enabled and disabled hints as
/// the old toolbar controls.
fn save_result_item(ui: &mut egui::Ui, label: &str, hint: &str, why: Option<&str>) -> bool {
    let clicked = ui
        .add_enabled(why.is_none(), egui::Button::new(label))
        .on_hover_text(format!("{label}: {hint}"))
        .on_disabled_hover_text(format!("{label}: {}", why.unwrap_or_default()))
        .clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// The Positions menu's button's padding beside its words, points.
const MENU_PAD: f32 = 4.0;

/// What the Positions menu is.
const LIST_HINT: &str = "Which positions the next Positions Test measures";

/// Why the Positions menu is greyed for 24 Hours After.
const AFTER_LIST: &str =
    "24 Hours After measures the positions of the full-wind test it is set against.";

#[cfg(test)]
mod json_export_tests {
    use super::*;

    /// The picker lets the app carry on; if it opens another take, the old
    /// request must write nothing when the picker is answered.
    #[test]
    fn changing_the_take_during_the_json_picker_writes_nothing() {
        let first =
            crate::app::opened_test_tests::take("json-picker-first", &[("DU", 28_800)], true);
        let second =
            crate::app::opened_test_tests::take("json-picker-second", &[("DU", 28_800)], true);
        let output = first.with_extension("json");
        let _ = std::fs::remove_file(&output);
        let mut app = crate::app::tests::reopened(&first);
        app.free_table(&egui::Context::default()).expect("a table");
        assert_eq!(app.no_positions_json_export(true), None);
        app.positions_json_asked();
        let app = std::sync::Mutex::new(app);
        assert!(crate::pick::answer(&app, |_, pick| {
            assert_eq!(pick, Pick::Save);
            let mut a = app.lock().unwrap();
            a.start_batch(&second);
            let until = Instant::now() + Duration::from_secs(60);
            while a.bench.recording.batch.is_some() {
                assert!(Instant::now() < until, "waits for ever");
                a.poll();
                std::thread::sleep(Duration::from_millis(5));
            }
            a.free_table(&egui::Context::default()).expect("a table");
            assert_eq!(a.positions_json_folder().as_deref(), Some(second.as_path()));
            assert_eq!(a.no_positions_json_export(true), None);
            vec![output.clone()]
        }));
        let mut app = app.into_inner().unwrap();
        // Also collect a worker if the refusal has regressed: do not race
        // the assertion that nothing was written.
        let until = Instant::now() + Duration::from_secs(60);
        while app.bench.keeping.positions_json.is_some() {
            assert!(Instant::now() < until, "waits for ever");
            app.poll_positions_json();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!output.exists());
        assert_eq!(
            app.message_here(),
            Some((
                "The take has changed. Save it and try exporting JSON again.".into(),
                false
            ))
        );
        let _ = std::fs::remove_dir_all(first);
        let _ = std::fs::remove_dir_all(second);
    }

    /// A failed JSON export cancels a close that is waiting for it, and
    /// the app says why rather than closing without the requested file.
    #[test]
    fn a_json_save_that_fails_while_closing_keeps_the_app_open() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (done, work) = std::sync::mpsc::channel();
        app.bench.keeping.positions_json = Some(PositionsJsonSave {
            folder: PathBuf::from("synthetic-take"),
            path: PathBuf::from("synthetic.json"),
            chosen_path: PathBuf::from("synthetic.json"),
            work: crate::away::Away::on(work),
        });
        let ctx = crate::app::tests::themed();
        let out = crate::app::closing_tests::close_waits(&mut app, &ctx);
        let said = crate::app::tests::painted_text(&out);
        assert!(
            said.contains("closes once the Positions Test is exported"),
            "{said}"
        );
        done.send(Err("No space left on device".into())).unwrap();
        let (closes, _) = crate::app::closing_tests::goes_on(&mut app, &ctx);
        assert!(!closes && !app.may_close);
        assert!(app.written().is_none());
        assert_eq!(
            app.message_here(),
            Some((
                "Couldn't save the Positions Test as JSON: No space left on device".into(),
                true
            ))
        );
    }

    #[test]
    fn a_json_save_holds_its_take_until_it_finishes() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let folder = PathBuf::from("synthetic-library/watch/take");
        let (done, work) = std::sync::mpsc::channel();
        app.bench.keeping.positions_json = Some(PositionsJsonSave {
            folder: folder.clone(),
            path: PathBuf::from("elsewhere/result.json"),
            chosen_path: PathBuf::from("elsewhere/result.json"),
            work: crate::away::Away::on(work),
        });
        for keep in [false, true] {
            let held = app.take_refusal(&folder, keep).expect("the take is held");
            assert!(held.ends, "the read ends by itself");
            assert!(held.why.contains("JSON"));
        }
        assert!(app
            .take_busy(Path::new("synthetic-library/watch/other"), false)
            .is_none());
        done.send(Ok(())).unwrap();
        app.poll_positions_json();
        assert!(app.take_busy(&folder, false).is_none());
    }

    #[test]
    fn moving_the_library_waits_for_json_even_from_a_take_outside_it() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (done, work) = std::sync::mpsc::channel();
        app.bench.keeping.positions_json = Some(PositionsJsonSave {
            folder: PathBuf::from("elsewhere/take"),
            path: PathBuf::from("synthetic-library/result.json"),
            chosen_path: PathBuf::from("synthetic-library/result.json"),
            work: crate::away::Away::on(work),
        });
        let root = Path::new("synthetic-library");
        assert!(app.move_wait(root).expect("move waits").contains("JSON"));
        done.send(Ok(())).unwrap();
        app.poll_positions_json();
        assert!(app.move_wait(root).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_json_save_holds_both_folders_through_an_alias() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("otg-json-alias-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let source = base.join("source");
        let other = base.join("other");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let source_alias = base.join("source-alias");
        let other_alias = base.join("other-alias");
        symlink(&source, &source_alias).unwrap();
        symlink(&other, &other_alias).unwrap();
        let output =
            positions_json_export::outside_take(&source_alias, &other_alias.join("result.json"))
                .unwrap();
        assert_eq!(
            output.parent(),
            Some(other.canonicalize().unwrap().as_path())
        );
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (_done, work) = std::sync::mpsc::channel();
        app.bench.keeping.positions_json = Some(PositionsJsonSave {
            folder: source_alias.canonicalize().unwrap(),
            path: output,
            chosen_path: other_alias.join("result.json"),
            work: crate::away::Away::on(work),
        });
        for take in [&source_alias, &other_alias, &source, &other] {
            assert!(app.take_refusal(take, false).expect("held").ends);
        }
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_refused_json_close_clears_station_removal() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (_done, work) = std::sync::mpsc::channel();
        app.bench.keeping.positions_json = Some(PositionsJsonSave {
            folder: PathBuf::from("synthetic-take"),
            path: PathBuf::from("synthetic.json"),
            chosen_path: PathBuf::from("synthetic.json"),
            work: crate::away::Away::on(work),
        });
        app.station_removing = Some(1);
        app.close_bench_now(false);
        assert!(app.station_removing.is_none());
        assert!(app.bench.keeping.positions_json.is_some());
    }

    #[test]
    fn the_export_keeps_its_tab_and_repaints_even_when_hidden() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (done, work) = std::sync::mpsc::channel();
        app.bench.keeping.positions_json = Some(PositionsJsonSave {
            folder: PathBuf::from("synthetic-take"),
            path: PathBuf::from("synthetic.json"),
            chosen_path: PathBuf::from("synthetic.json"),
            work: crate::away::Away::on(work),
        });
        app.bench.take_only = true;
        app.add_station();
        assert_eq!(app.add_bench(1), Some(1));
        app.close_tab(0);
        assert_eq!(app.bench_count(), 2);
        assert!(app.bench.keeping.positions_json.is_some());
        app.show_bench(1);
        assert_eq!(app.written(), Some((closing::Written::Json, None)));
        assert!(app.repaint_every().is_some());
        done.send(Ok(())).unwrap();
        app.with_bench(0, |a| a.poll_positions_json());
        assert!(app.written().is_none());
        app.close_tab(0);
        assert_eq!(app.bench_count(), 1);
    }
}
