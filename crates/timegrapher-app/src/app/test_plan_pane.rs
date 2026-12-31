//! The Test Plan pane (#3062, pick 1A; A3): the plan picked, its steps
//! in order with where each stands, and the toolbar that picks, makes and
//! edits plans and sets one up on a clear Bench. Running a plan is A4's.
//!
//! Plans are kept app-wide, in core's store ([`plan::store::PlanStore`]),
//! so one plan runs on any watch; the plan picked is the bench's. Every
//! word and every step's state is core's ([`plan::words`],
//! [`plan::row_before_start`]); this lays them out.

use super::*;
use std::path::PathBuf;
use timegrapher_core::plan::{self, run_down, store::PlanStore, words, Plan};
use timegrapher_core::session::Position as CorePosition;

/// The window width under which a step's state moves under its settings
/// line, rather than at the row's right (the spec: at 2560 and 1000 it
/// sits at the right; below 1000 it moves under, never cut).
pub(super) const STATE_BESIDE_MIN_W: f32 = 1000.0;
/// The room a row gives its number, points, and the disc under the number
/// of the step running now, across.
const NUMBER_W: f32 = 40.0;
const DISC: f32 = 18.0;
/// The gap between a row's name and its state, points.
const STATE_GAP: f32 = 24.0;
/// A step's name, and its settings and state under it, points.
const NAME_PT: f32 = 14.0;
const SMALL_PT: f32 = 12.0;

/// The Plan menu's words with no plan picked.
const CHOOSE_A_PLAN: &str = "Choose a Plan";
/// New Test's hover, greyed, with no plan picked.
pub(super) const NO_PLAN: &str =
    "Choose a plan in the Plan menu first, or make one there with Edit Plans…";
/// The pane's words with no plan kept.
const NO_PLANS_KEPT: &str =
    "No plan kept yet. Choose Edit Plans… in the Plan menu to make one in Settings: its steps \
     run in turn on a stand, after one full wind.";

/// The plans kept, app-wide; why a card's last change wasn't kept, and
/// Delete Plan…'s question while it asks.
pub(super) struct Plans {
    /// Where they are kept (`plans.json` in the settings folder); none
    /// where there is no settings folder, and in tests until one is given.
    pub(super) path: Option<PathBuf>,
    /// As last read or written.
    pub(super) kept: Result<PlanStore, String>,
    /// Why the last change to the plan named first wasn't kept, shown
    /// under its card.
    pub(super) error: Option<(String, String)>,
    /// The plan Delete Plan… asks about, while it asks.
    pub(super) deleting: Option<String>,
    /// The app's Settle and Each Position, which a step kept before
    /// #3272 runs with ([`Plan::fill_timings`]).
    timings: (f64, f64),
    /// The positions the Positions Test held as the app opened: what a
    /// step kept before #3705 is given ([`PlanStore::open_at`]).
    pub(super) test_positions: Vec<CorePosition>,
}

impl Default for Plans {
    fn default() -> Self {
        Plans {
            path: None,
            kept: Ok(PlanStore::default()),
            error: None,
            deleting: None,
            timings: (
                timegrapher_core::take::SETTLE_S,
                timegrapher_core::plan::EACH_POSITION_S,
            ),
            test_positions: Vec::new(),
        }
    }
}

impl Plans {
    /// The plans at `path`, read now, a step kept before #3272 taking
    /// the app's Settle and Each Position, `timings`, and one kept before
    /// #3705 the Positions Test's, `test_positions`.
    pub(super) fn at(
        path: Option<PathBuf>,
        timings: (f64, f64),
        test_positions: Vec<CorePosition>,
    ) -> Plans {
        let mut p = Plans {
            path,
            timings,
            test_positions,
            ..Plans::default()
        };
        p.read();
        p
    }

    /// Read the plans again from where they are kept.
    pub(super) fn read(&mut self) {
        let read = (self.path.as_deref()).map_or_else(
            || Ok(PlanStore::default()),
            |p| PlanStore::open_at(p, &self.test_positions),
        );
        self.keep(read);
    }

    /// `store` as the plans kept, each step that keeps no Settle and Each
    /// Position of its own given the app's (Felix 64 on #3281).
    pub(super) fn keep(&mut self, store: Result<PlanStore, String>) {
        let (settle_s, each_s) = self.timings;
        self.kept = store.map(|mut s| {
            for p in &mut s.plans {
                p.fill_timings(settle_s, each_s);
            }
            s
        });
    }

    /// The app's Settle and Each Position now `timings`: the plans read
    /// again, so a step with none of its own takes them.
    pub(super) fn set_timings(&mut self, timings: (f64, f64)) {
        if self.timings != timings {
            self.timings = timings;
            self.read();
        }
    }

    /// The plans kept, in the Plan menu's order; none where they couldn't
    /// be read.
    pub(super) fn list(&self) -> &[Plan] {
        self.kept.as_ref().map_or(&[], |s| &s.plans)
    }
}

/// The Plan menu's last item: Settings › Test Plans, where plans are made
/// and changed (#3272).
const EDIT_PLANS: &str = "Edit Plans\u{2026}";

impl TimegrapherApp {
    /// The plans' steps that keep no Settle and Each Position of their
    /// own take the app's as they are now.
    pub(super) fn plans_follow_timings(&mut self) {
        let timings = self.plan_timings();
        self.plans.set_timings(timings);
    }

    /// The plan the bench's Test Plan pane shows: the one picked in its
    /// Plan menu, else the first kept.
    pub(super) fn plan_picked(&self) -> Option<&Plan> {
        let kept = self.plans.kept.as_ref().ok()?;
        self.bench
            .test
            .plan
            .as_deref()
            .and_then(|n| kept.get(n))
            .or_else(|| kept.plans.first())
    }

    /// The Plan menu's own text: the plan picked, but the one running where
    /// it is kept no more (#3871).
    pub(super) fn plan_menu_text(&self) -> Option<String> {
        let t = &self.bench.test;
        let kept = |n: &str| (self.plans.kept.as_ref()).is_ok_and(|s| s.get(n).is_some());
        let gone = (t.plan_run.as_ref())
            .filter(|_| self.plan_running() && !t.plan.as_deref().is_some_and(kept))
            .map(|r| r.run.plan.name.clone());
        gone.or_else(|| self.plan_picked().map(|p| p.name.clone()))
    }

    /// The pane's toolbar: Plan (with Edit Plans…), New Test or Cancel Test, and
    /// its "?".
    pub(super) fn plan_tools(&mut self, ui: &mut egui::Ui, title: &str) {
        self.plans_follow_timings();
        theme::pane_toolbar(ui, title, &help::TEST_PLAN, |ui| {
            self.plan_settings(ui);
        });
    }

    fn plan_settings(&mut self, ui: &mut egui::Ui) {
        let picked = self.plan_menu_text();
        let names: Vec<String> = self.plans.list().iter().map(|p| p.name.clone()).collect();
        let mut pick = None;
        let mut edit_plans = false;
        theme::tool_field(
            ui,
            "Plan",
            "The plan to run, from the plans kept on this computer; Edit Plans… changes them in Settings",
            |ui| {
                egui::ComboBox::from_id_salt(("test plan", names.len()))
                    .selected_text(picked.as_deref().unwrap_or(CHOOSE_A_PLAN))
                    .show_ui(ui, |ui| {
                        for n in &names {
                            if ui.selectable_label(picked.as_ref() == Some(n), n).clicked() {
                                pick = Some(n.clone());
                            }
                        }
                        if !names.is_empty() {
                            ui.separator();
                        }
                        if ui.selectable_label(false, EDIT_PLANS).clicked() {
                            edit_plans = true;
                        }
                    });
            },
        );
        if let Some(n) = pick {
            self.bench.test.plan = Some(n);
        }
        if edit_plans {
            self.open_settings(Tab::TestPlans);
        }
        let why = (picked.is_none().then_some(NO_PLAN)).or(self.new_test_why_not());
        let running = self.plan_running();
        if !self.test_listening() && !running {
            theme::bar_gap(ui);
            if self.ready_test() == Some(NewTake::TestPlan) {
                if theme::tool_word_button(
                    ui,
                    Icon::Cross,
                    "Cancel Test",
                    "Leave the plan set up, with nothing started or kept",
                    false,
                    None,
                ) {
                    self.leave_ready_test();
                }
            } else if theme::tool_word_button(
                ui,
                Icon::Plus,
                "New Test",
                "Set the plan up on a clear Bench, then press Start Plan on the Listen card",
                true,
                why,
            ) {
                self.new_take(NewTake::TestPlan, false);
            }
        }
    }

    /// The pane: the plan's title line, what to do before the start, and
    /// its steps.
    pub(super) fn plan_pane(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let names = self.position_names;
        let window_w = ui.ctx().content_rect().width();
        theme::scroll(egui::ScrollArea::vertical())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                if let Err(e) = &self.plans.kept {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("Couldn't read the plans kept: {e}"))
                                .color(pal.text_secondary),
                        )
                        .wrap(),
                    );
                    return;
                }
                if let Some(rows) = self.running_rows() {
                    match running_body(ui, &rows, window_w) {
                        Some(Press::Continue) => self.plan_continue(),
                        Some(Press::Resume) => self.plan_resume(),
                        None => {}
                    }
                    if self.run_down_offered() {
                        ui.add_space(8.0);
                        self.bench.test.run_down_asked = ui
                            .button(run_down::OPEN_RUN_DOWN)
                            .on_hover_text(run_down::OPEN_RUN_DOWN_HINT)
                            .clicked();
                    }
                    return;
                }
                let testing = self.test_listening();
                let ready = self.ready_test() == Some(NewTake::TestPlan);
                let cant = self.start_plan_why_not().filter(|_| !testing);
                let Some(p) = self.plan_picked() else {
                    ui.add(
                        egui::Label::new(RichText::new(NO_PLANS_KEPT).color(pal.text_secondary))
                            .wrap(),
                    );
                    return;
                };
                // Its steps as they run.
                let p = &p.laid_out();
                ui.add(
                    egui::Label::new(
                        RichText::new(words::plan_title(p))
                            .font(theme::semibold(15.0))
                            .color(pal.text),
                    )
                    .wrap(),
                );
                // What to do next, or why Start Plan can't yet: in plain
                // sight, not in its hover alone (#3530). Never to wind the
                // watch while a test runs, nor to press a Start Plan that
                // isn't there (#3431).
                match &cant {
                    Some(why) => {
                        theme::alert_label(ui, theme::Alert::Warning, why, true);
                    }
                    None => {
                        let next = match (testing, ready) {
                            (true, _) => words::TEST_RUNNING.to_string(),
                            (false, false) => words::BEFORE_NEW_TEST.to_string(),
                            (false, true) if self.plan_by_hand() => {
                                plan::pause::before_start_by_hand(p, names)
                            }
                            (false, true) => words::BEFORE_START.to_string(),
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(next).size(SMALL_PT).color(pal.text_secondary),
                            )
                            .wrap(),
                        );
                    }
                }
                ui.add_space(8.0);
                let rows: Vec<StepRow> = (0..p.steps.len())
                    .map(|i| StepRow {
                        name: words::step_name(&p.steps[i]).to_string(),
                        settings: words::settings_line(&p.steps[i], names),
                        state: plan::row_before_start(p, i).map(words::row_state),
                        mark: None,
                        now: false,
                        progress: None,
                        left_out: Vec::new(),
                        wraps: p.steps[i].is_pause(),
                    })
                    .collect();
                step_rows(ui, &rows, window_w);
            });
    }
}

/// One step's row as the pane lays it out: its name, its settings on the
/// small line under it, and its state.
pub(super) struct StepRow {
    pub(super) name: String,
    pub(super) settings: String,
    pub(super) state: Option<String>,
    /// While a plan runs: ✓ for a step done, in its number's place.
    pub(super) mark: Option<&'static str>,
    /// The step running now: its number is on a blue disc.
    pub(super) now: bool,
    /// The step running now, where its length is known: how far through.
    pub(super) progress: Option<f32>,
    /// The visits a Cycle left out, or the positions a test's stand turned
    /// back to, a line each, under its settings.
    pub(super) left_out: Vec<String>,
    /// Its settings are a message of any length, which wraps.
    pub(super) wraps: bool,
}

/// The pane while a plan runs, or once it has: its title line and its
/// rows, as [`TimegrapherApp::running_rows`] gives them.
pub(super) struct RunningRows {
    pub(super) title: String,
    /// Why the plan stopped on its own, kept under the title: the status
    /// bar's note goes once a save says something else (Walter 196 on
    /// #3095).
    pub(super) stopped_why: Option<String>,
    pub(super) rows: Vec<StepRow>,
    /// What the step under way waits for, and whether Continue ends it.
    pub(super) waits: Option<(String, bool)>,
    /// Whether that is a warning: the next step's stand or microphone isn't
    /// connected.
    pub(super) warns: bool,
    /// What to do while the plan is paused, with Resume beside it.
    pub(super) paused: Option<String>,
}

/// A button pressed in the pane while a plan runs.
enum Press {
    Continue,
    Resume,
}

/// A step done.
const DONE_MARK: &str = "✓";

impl TimegrapherApp {
    /// The run on this bench, its title line and each step's row, at now;
    /// none before Start Plan.
    pub(super) fn running_rows(&self) -> Option<RunningRows> {
        self.running_rows_at(plan_run::plan_clock())
    }

    pub(super) fn running_rows_at(&self, now: f64) -> Option<RunningRows> {
        let r = self.bench.test.plan_run.as_ref()?;
        let names = self.position_names;
        let steps = &r.run.plan.steps;
        let rows = (0..steps.len())
            .map(|i| {
                let state = plan::row_state(&r.run, i, now).map(|s| match s {
                    // A test's length is the app's: its positions, settled
                    // and measured.
                    plan::RowState::Now {
                        elapsed_s,
                        length_s: None,
                    } => plan::RowState::Now {
                        elapsed_s,
                        length_s: self.plan_test_length_s(i),
                    },
                    s => s,
                });
                let done = matches!(state, Some(plan::RowState::Done { .. }));
                let (now, progress) = match state {
                    Some(plan::RowState::Now {
                        elapsed_s,
                        length_s,
                    }) => (
                        true,
                        length_s
                            .filter(|l| *l > 0.0)
                            .map(|l| (elapsed_s / l).clamp(0.0, 1.0) as f32),
                    ),
                    Some(plan::RowState::Paused { .. }) => (true, None),
                    _ => (false, None),
                };
                StepRow {
                    name: words::step_name(&steps[i]).to_string(),
                    settings: words::settings_line(&steps[i], names),
                    state: state.map(words::row_state),
                    mark: done.then_some(DONE_MARK),
                    now,
                    progress,
                    left_out: words::left_out_lines(&r.run, i, names),
                    wraps: steps[i].is_pause(),
                }
            })
            .collect();
        Some(RunningRows {
            title: words::running_title(&r.run, self.plan_watch_name(r)),
            stopped_why: r.stopped_why().map(str::to_string),
            waits: self.plan_waits(),
            warns: self.plan_needs_gone().is_some(),
            paused: self.plan_paused_at(now).map(|s| s.line()),
            rows,
        })
    }
}

/// The pane's body while a plan runs: its title line, then its rows.
/// The running plan's title, why it stopped, what its step waits for with
/// Continue where that ends it, what to do while it is paused with Resume,
/// and its rows; the button pressed.
fn running_body(ui: &mut egui::Ui, rows: &RunningRows, window_w: f32) -> Option<Press> {
    let pal = theme::pal(ui);
    let mut pressed = None;
    ui.add(
        egui::Label::new(
            RichText::new(&rows.title)
                .font(theme::semibold(15.0))
                .color(pal.text),
        )
        .wrap(),
    );
    if let Some(why) = &rows.stopped_why {
        ui.add(egui::Label::new(RichText::new(why).color(pal.bad)).wrap());
    }
    if let Some((waits, continues)) = &rows.waits {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if rows.warns {
                theme::alert_label(ui, theme::Alert::Warning, waits, false);
            } else {
                ui.label(RichText::new(waits).color(pal.text));
            }
            if *continues
                && (ui.add(theme::primary(ui, CONTINUE)))
                    .on_hover_text(CONTINUE_HINT)
                    .clicked()
            {
                pressed = Some(Press::Continue);
            }
        });
    }
    if let Some(todo) = &rows.paused {
        ui.add_space(6.0);
        ui.label(RichText::new(todo).color(pal.text));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if (ui.add(theme::primary(ui, words::RESUME)))
                .on_hover_text(STEP_RESUME_HINT)
                .clicked()
            {
                pressed = Some(Press::Resume);
            }
        });
    }
    ui.add_space(8.0);
    step_rows(ui, &rows.rows, window_w);
    pressed
}

/// The button that ends a Cycle until Continue, and its hover.
pub(super) const CONTINUE: &str = "Continue";
pub(super) const CONTINUE_HINT: &str = "End this step and go on with the plan";
/// The hover of the button that ends a plan's pause.
pub(super) const STEP_RESUME_HINT: &str = "Start the plan's next step now";

/// Whether the rows' states sit at their right: in a window
/// [`STATE_BESIDE_MIN_W`] wide or wider, where the widest name and the
/// widest state both fit whole beside each other in `avail`; otherwise
/// each state goes under its settings line, so none is cut.
pub(super) fn state_beside(ui: &egui::Ui, rows: &[StepRow], avail: f32, window_w: f32) -> bool {
    let widest = |f: &dyn Fn(&StepRow) -> Vec<(&str, f32)>| {
        rows.iter()
            .flat_map(f)
            .map(|(t, pt)| text_w(ui, t, pt))
            .fold(0.0, f32::max)
    };
    // A pause's message may be long, and wraps.
    let name_w = widest(&|r| match r.wraps {
        true => vec![(&r.name, NAME_PT)],
        false => vec![(&r.name, NAME_PT), (&r.settings, SMALL_PT)],
    });
    let state_w = widest(&|r| r.state.iter().map(|s| (s.as_str(), SMALL_PT)).collect());
    window_w >= STATE_BESIDE_MIN_W && NUMBER_W + name_w + STATE_GAP + state_w <= avail
}

fn text_w(ui: &egui::Ui, text: &str, pt: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_string(),
            egui::FontId::proportional(pt),
            egui::Color32::WHITE,
        )
        .size()
        .x
}

/// A row's one mark: the step's number, white on a blue disc for the step
/// running now, or ✓ in its place once done.
fn step_number(ui: &mut egui::Ui, n: usize, r: &StepRow) {
    let pal = theme::pal(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(DISC), egui::Sense::hover());
    let text = RichText::new(r.mark.map_or_else(|| n.to_string(), str::to_string));
    let text = if r.now {
        ui.painter()
            .circle_filled(rect.center(), DISC / 2.0, pal.accent);
        text.font(theme::semibold(12.5)).color(pal.on_accent)
    } else {
        text.color(pal.text_secondary)
    };
    ui.put(rect, egui::Label::new(text).extend());
}

/// The steps, one row each: its number, then its name over its settings,
/// and its state at the right ([`state_beside`]) or under them, all
/// wrapping rather than cut.
fn step_rows(ui: &mut egui::Ui, rows: &[StepRow], window_w: f32) {
    let pal = theme::pal(ui);
    let avail = ui.available_width();
    let beside = state_beside(ui, rows, avail, window_w);
    let state_w = if beside {
        rows.iter()
            .filter_map(|r| r.state.as_deref())
            .map(|s| text_w(ui, s, SMALL_PT))
            .fold(0.0, f32::max)
    } else {
        0.0
    };
    for (i, r) in rows.iter().enumerate() {
        let fill = if i % 2 == 0 {
            ui.visuals().faint_bg_color
        } else {
            egui::Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(fill)
            .inner_margin(egui::Margin::symmetric(0, 6))
            .show(ui, |ui| {
                ui.set_width(avail);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(NUMBER_W, DISC),
                        egui::Layout::left_to_right(egui::Align::Min),
                        |ui| {
                            ui.add_space(6.0);
                            step_number(ui, i + 1, r);
                        },
                    );
                    let name_w =
                        (avail - NUMBER_W - if beside { STATE_GAP + state_w } else { 0.0 })
                            .max(1.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(name_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(name_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&r.name).size(NAME_PT).color(pal.text),
                                )
                                .wrap(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&r.settings)
                                        .size(SMALL_PT)
                                        .color(pal.text_secondary),
                                )
                                .wrap(),
                            );
                            if let (false, Some(s)) = (beside, &r.state) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s).size(SMALL_PT).color(pal.text_secondary),
                                    )
                                    .wrap(),
                                );
                                progress_bar(ui, r.progress, name_w);
                            }
                            for line in &r.left_out {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(line).size(SMALL_PT).color(pal.text),
                                    )
                                    .wrap(),
                                );
                            }
                        },
                    );
                    if let (true, Some(s)) = (beside, &r.state) {
                        ui.add_space(STATE_GAP);
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(s).size(SMALL_PT).color(pal.text_secondary),
                                )
                                .wrap(),
                            );
                            progress_bar(ui, r.progress, state_w);
                        });
                    }
                });
            });
    }
}

/// The running step's progress bar under its state, `w` wide.
fn progress_bar(ui: &mut egui::Ui, progress: Option<f32>, w: f32) {
    if let Some(f) = progress {
        let pal = theme::pal(ui);
        ui.add(
            egui::ProgressBar::new(f)
                .desired_width(w)
                .desired_height(4.0)
                .fill(pal.accent),
        );
    }
}

#[cfg(test)]
#[path = "test_plan_tests.rs"]
pub(super) mod tests;
