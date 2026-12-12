//! A Test Plan the app stopped in (#3062, A7a; Norm 175 Q7): the
//! computer lost power, or the app was closed or crashed, while a plan
//! ran. At the next launch each such run is asked about in turn, in
//! core's words ([`plan::words::interrupted_prompt`]): Resume takes it up
//! again on this bench, noting the cut in its run file
//! ([`plan::Run::resume`]); Stop Plan ends it as Stop Plan does in a
//! running app, at the cut, keeping the take the step under way made.
//!
//! Where and when the run was cut, and which take was under way, are
//! core's ([`plan::interrupted`]). A Run Down under way at the cut can't
//! be resumed yet: carrying it on in its own take across the break is
//! step A7b.

use super::*;
use std::path::PathBuf;
use timegrapher_core::plan::{self, store, words, Interrupted, Run, Step};

/// A run the app stopped in, as the launch found it, with where it is
/// kept.
#[derive(Clone, Debug)]
pub(super) struct PlanCut {
    run: Run,
    found: Interrupted,
    watch_dir: PathBuf,
    watch_id: String,
    watch: String,
}

/// A run taken up again, its cut noted in its file: what the bench needs
/// to run it ([`TimegrapherApp::resume_run_at`]).
pub(super) struct Resumed {
    pub(super) run: Run,
    pub(super) path: PathBuf,
    pub(super) watch_dir: PathBuf,
    pub(super) watch: String,
    /// The take the step under way made before the cut, and when it was
    /// last heard, Unix seconds.
    pub(super) cut_take: Option<String>,
    pub(super) cut_at: f64,
}

/// What the prompt's buttons do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Choice {
    Resume,
    StopPlan,
}

impl TimegrapherApp {
    /// At launch: every run kept in the library's watches that the app
    /// stopped in, to ask about in turn.
    pub(super) fn find_plan_cuts(&mut self) {
        self.find_plan_cuts_at(plan_run::plan_clock());
    }

    /// [`Self::find_plan_cuts`] at `now`, Unix seconds. A run some bench
    /// runs now is not one.
    pub(super) fn find_plan_cuts_at(&mut self, now: f64) {
        let running = self.plans_running(now);
        let Ok(Some(l)) = &self.library else {
            return;
        };
        self.plan_cuts = (l.watches.iter())
            .flat_map(|e| {
                e.plan_runs
                    .iter()
                    .filter(|r| !running.iter().any(|id| id == r.id()))
                    .filter_map(move |r| {
                        Some(PlanCut {
                            found: plan::interrupted(r, &e.takes, now)?,
                            run: r.clone(),
                            watch_dir: e.dir.clone(),
                            watch_id: e.watch.id.clone(),
                            watch: e.watch.name.clone(),
                        })
                    })
            })
            .collect();
    }

    /// The prompt for the first run found, in core's words: "Test Plan
    /// "Morning Check" was interrupted at step 2 of 5, 10 Dec 03:00: the
    /// app wasn't running."
    pub(super) fn plan_cut_prompt(&self) -> Option<String> {
        let c = self.plan_cuts.first()?;
        Some(words::interrupted_prompt(
            &c.run,
            c.found.step,
            c.found.at_unix,
        ))
    }

    /// Why Resume can't take up the first run found at `now`, if it
    /// can't, in this order: this computer's clock reads earlier than the
    /// cut (Felix 42 on #3072); a Run Down was under way (A7b); the
    /// station has no stand, or one that can't turn the watch in a test,
    /// as for Start Plan.
    pub(super) fn plan_resume_why_not(&self, now: f64) -> Option<&'static str> {
        let c = self.plan_cuts.first()?;
        if now < c.found.at_unix {
            return Some(words::CLOCK_BEHIND);
        }
        let s = &c.run.steps[c.found.step];
        let run_down = matches!(c.run.plan.steps[c.found.step], Step::RunDown { .. });
        if run_down && s.began.is_some() && s.ended.is_none() {
            return Some(words::RESUME_RUN_DOWN_NOT_YET);
        }
        let Some(stand) = &self.station().stand else {
            return Some(words::NEEDS_STAND);
        };
        stand_turn::unready(stand).map(words::unready_hover)
    }

    /// The launch prompt, one run at a time: Resume, the default, or Stop
    /// Plan. While Resume can't, it is greyed saying why, and a clock
    /// behind the cut is said under the prompt too.
    pub(super) fn plan_cut_dialog(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.plan_cut_prompt() else {
            return;
        };
        let now = plan_run::plan_clock();
        let why_not = self.plan_resume_why_not(now);
        let mut choice = None;
        theme::sheet(egui::Id::new("plan cut")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(prompt).font(theme::semibold(15.0)));
            if why_not == Some(words::CLOCK_BEHIND) {
                ui.add_space(4.0);
                ui.label(words::CLOCK_BEHIND);
            }
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, words::RESUME, "")
                        .enabled_unless(why_not.is_none(), why_not.unwrap_or_default()),
                    DialogButton::new(Role::Destructive, words::STOP_PLAN, ""),
                ],
            );
        });
        match choice {
            Some(0) => self.resume_plan_cut_at(now),
            Some(_) => self.stop_plan_cut(),
            None => {}
        }
    }

    /// Resume on the prompt at `now`.
    pub(super) fn resume_plan_cut_at(&mut self, now: f64) {
        self.plan_cut_chose(Choice::Resume, now);
    }

    /// Stop Plan on the prompt.
    pub(super) fn stop_plan_cut(&mut self) {
        self.plan_cut_chose(Choice::StopPlan, plan_run::plan_clock());
    }

    fn plan_cut_chose(&mut self, choice: Choice, now: f64) {
        let Some(c) = self.plan_cuts.first().cloned() else {
            return;
        };
        if choice == Choice::Resume && self.plan_resume_why_not(now).is_some() {
            return;
        }
        // Not into a library being moved: asked again once it is.
        if self.moving_refuses(&c.watch_dir) {
            return;
        }
        let path = match store::run_path(&c.watch_dir, c.run.id()) {
            Ok(p) => p,
            Err(e) => return self.error(format!("Couldn't note the plan's stop: {e}")),
        };
        match choice {
            Choice::StopPlan => self.stop_cut_run(&c, &path),
            Choice::Resume => self.resume_cut_run(c, path, now),
        }
    }

    /// Stop Plan on the prompt: the run ends at the cut, the step under
    /// way keeping the take it made, as Stop Plan keeps it in a running
    /// app.
    fn stop_cut_run(&mut self, c: &PlanCut, path: &std::path::Path) {
        let at = plan_run::utc_of(c.found.at_unix);
        let take = c.found.take.as_deref();
        if let Err(e) = store::update_run(path, |run| run.stop(&at, take)) {
            return self.error(format!("Couldn't note that the plan stopped: {e}"));
        }
        applog::info(&format!(
            "test plan \"{}\" stopped after the app stopped",
            c.run.plan.name.trim()
        ));
        self.plan_cuts.remove(0);
        self.scan_library();
    }

    /// Resume on the prompt: the watch picked and a Test Plan set up on
    /// the bench, as New Take › Test Plan does, then the cut noted and the
    /// run taken up. A bench that can't be set up (a take still being
    /// saved) leaves the prompt up, to try again.
    fn resume_cut_run(&mut self, c: PlanCut, path: PathBuf, now: f64) {
        self.pick_watch(&c.watch_id);
        self.new_take(NewTake::TestPlan, true);
        if self.ready_test() != Some(NewTake::TestPlan) {
            return;
        }
        let (at, resumed) = (plan_run::utc_of(c.found.at_unix), plan_run::utc_of(now));
        let run = match store::update_run(&path, |run| run.resume(&at, &resumed)) {
            Ok(run) => run,
            Err(e) => return self.error(format!("Couldn't resume the plan: {e}")),
        };
        self.plan_cuts.remove(0);
        self.resume_run_at(
            Resumed {
                run,
                path,
                watch_dir: c.watch_dir,
                watch: c.watch,
                cut_take: c.found.take,
                cut_at: c.found.at_unix,
            },
            now,
        );
    }
}

#[cfg(test)]
#[path = "plan_cut_tests.rs"]
mod tests;
