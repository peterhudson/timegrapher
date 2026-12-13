//! A Test Plan the app stopped in (#3062, A7a; Norm 175 Q7): the
//! computer lost power, or the app was closed or crashed, while a plan
//! ran. At the next launch each such run is asked about in turn, in
//! core's words ([`plan::words::interrupted_prompt`]): Resume takes it up
//! again on the station picked, noting the cut in its run file
//! ([`plan::Run::resume`]); Not Now leaves it to the next launch; Stop
//! Plan ends it as Stop Plan does in a running app, at the cut, keeping
//! the take the step under way made.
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
    pub(super) found: Interrupted,
    watch_dir: PathBuf,
    watch_id: String,
    watch: String,
    /// The station Resume sets the plan up on: the prompt's Station menu,
    /// with more than one station. A run file doesn't keep its station
    /// (Hugh 171 on #3160).
    pub(super) station: usize,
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
    NotNow,
    StopPlan,
}

impl TimegrapherApp {
    /// At launch: every run kept in the library's watches that the app
    /// stopped in, to ask about in turn.
    pub(super) fn find_plan_cuts(&mut self) {
        self.find_plan_cuts_at(plan_run::plan_clock());
    }

    /// [`Self::find_plan_cuts`] at `now`, Unix seconds. A run some bench
    /// runs now is not one. A copy of the app that only reads the library
    /// (another copy holds its lock, and may be running the plan) asks
    /// about none: the next launch that holds the lock asks (Felix 52).
    pub(super) fn find_plan_cuts_at(&mut self, now: f64) {
        self.plan_cuts.clear();
        let running = self.plans_running(now);
        let Ok(Some(l)) = &self.library else {
            return;
        };
        if l.read_only.is_some() {
            return;
        }
        let station = self.plan_cut_station(now);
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
                            station,
                        })
                    })
            })
            .collect();
    }

    /// The station a resumed plan goes on, at first: the first that is
    /// free ([`Self::plan_cut_taken`]) and whose stand can turn the watch in
    /// a test, else the first whose stand can, else the one on show (Hugh
    /// 171 and code review on #3160).
    fn plan_cut_station(&self, now: f64) -> usize {
        let ready = |s: &Station| {
            s.stand
                .as_ref()
                .is_some_and(|st| stand_turn::unready(st).is_none())
        };
        let mut stations = self.stations.iter().enumerate();
        (stations.clone())
            .find(|(i, s)| ready(s) && !self.plan_cut_taken(*i, now))
            .or_else(|| stations.find(|(_, s)| ready(s)))
            .map_or(self.bench.station, |(i, _)| i)
    }

    /// Whether station `i` is taken at `now`, for Resume: its bench runs
    /// a plan, even one waiting for its next step, reads a take, or
    /// listens to anything but a Quick Listen. The launch's Listen When the
    /// App Opens starts a Quick Listen, which keeps nothing until asked,
    /// so Resume stops it (Walter 212 and code review on #3160).
    pub(super) fn plan_cut_taken(&self, i: usize, now: f64) -> bool {
        self.bench_of_station(i).is_some_and(|b| {
            b.test.plan_run.as_ref().is_some_and(|r| r.runs_at(now))
                || b.recording.batch.is_some()
                || b.running() && !b.recording.quick_listen
        })
    }

    /// The run asked about is answered: the next one is asked about,
    /// its Station menu starting at a free station, now that the last
    /// Resume may have taken one.
    fn next_plan_cut(&mut self, now: f64) {
        self.plan_cuts.remove(0);
        let station = self.plan_cut_station(now);
        if let Some(c) = self.plan_cuts.first_mut() {
            c.station = station;
        }
    }

    /// The prompt for the first run found, in core's words: "Test Plan
    /// "Morning Check" on Bench Watch was interrupted at step 2 of 5
    /// because the app wasn't running. The plan was still running at 03:00
    /// on 10 Dec."
    pub(super) fn plan_cut_prompt(&self) -> Option<String> {
        let c = self.plan_cuts.first()?;
        Some(words::interrupted_prompt(
            &c.run,
            &c.watch,
            c.found.step,
            c.found.at_unix,
        ))
    }

    /// Why Resume can't take up the first run found at `now`, if it
    /// can't, in this order: this computer's clock reads earlier than the
    /// prompt's time (Felix 42 on #3072); a Run Down was under way (A7b);
    /// the station picked already runs a plan, listens or reads a take (code review on
    /// #3160); the station picked has no stand, or one that can't turn the watch
    /// in a test, as for Start Plan.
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
        if self.plan_cut_taken(c.station, now) {
            return Some(words::STATION_BUSY);
        }
        let stand = self.stations.get(c.station).and_then(|s| s.stand.as_ref());
        let Some(stand) = stand else {
            return Some(words::NEEDS_STAND);
        };
        stand_turn::unready(stand).map(words::unready_hover)
    }

    /// Why Resume can't take up the cut run on its station's stand: a
    /// remaining Run Down has no named position to cycle through, or
    /// a remaining stop or turn between stops would leave the
    /// stand's operating range (Norm 200 on #3144,
    /// 7676648348 item 3). Resume is greyed by it too, and nothing moves.
    pub(super) fn plan_resume_off_range(&self) -> Option<String> {
        let c = self.plan_cuts.first()?;
        let stand = self.stations.get(c.station)?.stand.as_ref()?;
        let left = c.run.plan.steps.get(c.found.step..).unwrap_or_default();
        // Resume shows that station's bench, opening a new one with
        // the default Positions list if the station has no bench yet.
        let list = self
            .bench_of_station(c.station)
            .map(|b| b.test.positions_list)
            .unwrap_or_default();
        match self.plan_stops(left, list) {
            Ok(order) => stand_turn::order_refusal(stand, &order, self.position_names),
            Err(why) => Some(why.into()),
        }
    }

    /// Why Resume is greyed: [`Self::plan_resume_why_not`], else
    /// [`Self::plan_resume_off_range`].
    fn plan_resume_greyed(&self, now: f64) -> Option<String> {
        (self.plan_resume_why_not(now).map(String::from)).or_else(|| self.plan_resume_off_range())
    }

    /// The launch prompt, one run at a time: Resume, the default, Not
    /// Now, or Stop Plan, and with more than one station a Station menu
    /// (Hugh 171 on #3160). While Resume can't, it is greyed saying why,
    /// and a clock behind the prompt's time is said under the prompt too.
    pub(super) fn plan_cut_dialog(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.plan_cut_prompt() else {
            return;
        };
        let now = plan_run::plan_clock();
        let why_not = self.plan_resume_greyed(now);
        // A Station menu only with more than one station, as Test Plan's
        // New Take asks only then.
        let mut stations: Vec<(usize, String)> = Vec::new();
        if self.reserve_asks() {
            for s in 0..self.stations.len() {
                let label = format!("{} · {}", self.station_title(s), self.mic_label(s));
                stations.push((s, label));
            }
        }
        let mut station = self.plan_cuts.first().map_or(0, |c| c.station);
        let mut choice = None;
        theme::sheet(egui::Id::new("plan cut")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(prompt).font(theme::semibold(15.0)));
            if why_not.as_deref() == Some(words::CLOCK_BEHIND) {
                ui.add_space(4.0);
                ui.label(words::CLOCK_BEHIND);
            }
            if let Some((_, shown)) = stations.iter().find(|(s, _)| *s == station) {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Station");
                    egui::ComboBox::from_id_salt("plan cut station")
                        .selected_text(shown.as_str())
                        .show_ui(ui, |ui| {
                            for (s, label) in &stations {
                                ui.selectable_value(&mut station, *s, label.as_str());
                            }
                        });
                });
            }
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, words::RESUME, "")
                        .enabled_unless(why_not.is_none(), why_not.as_deref().unwrap_or_default()),
                    DialogButton::new(Role::Cancel, words::NOT_NOW, words::NOT_NOW_HOVER),
                    DialogButton::new(Role::Destructive, words::STOP_PLAN, ""),
                ],
            );
        });
        self.pick_plan_cut_station(station);
        match choice {
            Some(0) => self.resume_plan_cut_at(now),
            Some(1) => self.not_now_plan_cut(),
            Some(_) => self.stop_plan_cut(),
            None => {}
        }
    }

    /// The Station menu's pick for the run asked about.
    pub(super) fn pick_plan_cut_station(&mut self, s: usize) {
        if let Some(c) = self
            .plan_cuts
            .first_mut()
            .filter(|_| s < self.stations.len())
        {
            c.station = s;
        }
    }

    /// Not Now on the prompt: the run file is left as it is, and the next
    /// launch asks again.
    pub(super) fn not_now_plan_cut(&mut self) {
        self.plan_cut_chose(Choice::NotNow, plan_run::plan_clock());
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
        if choice == Choice::NotNow {
            return self.next_plan_cut(now);
        }
        if choice == Choice::Resume && self.plan_resume_greyed(now).is_some() {
            return;
        }
        // The lock went to another copy while the prompt was up: that
        // copy may be running the plan, so its run file is left alone,
        // saying why (Felix 52).
        if let Ok(Some(l)) = &self.library {
            if let Some(why) = l.read_only.clone() {
                return self.error(why);
            }
        }
        // Not into a library being moved: asked again once it is.
        if self.moving_refuses(&c.watch_dir) {
            return;
        }
        let path = match store::run_path(&c.watch_dir, c.run.id()) {
            Ok(p) => p,
            Err(e) => return self.error(format!("Couldn't find the plan's run file\n{e}")),
        };
        match choice {
            Choice::StopPlan => self.stop_cut_run(&c, &path),
            Choice::Resume => self.resume_cut_run(c, path, now),
            Choice::NotNow => {}
        }
    }

    /// Stop Plan on the prompt: the run ends at the cut, the step under
    /// way keeping the take it made, as Stop Plan keeps it in a running
    /// app.
    fn stop_cut_run(&mut self, c: &PlanCut, path: &std::path::Path) {
        let at = plan_run::utc_of(c.found.at_unix);
        let take = c.found.take.as_deref();
        if let Err(e) = store::update_run(path, |run| run.stop(&at, take)) {
            return self.error(format!("Couldn't note that the plan stopped\n{e}"));
        }
        applog::info(&format!(
            "test plan \"{}\" stopped after the app stopped",
            c.run.plan.name.trim()
        ));
        self.next_plan_cut(plan_run::plan_clock());
        self.scan_library();
    }

    /// Resume on the prompt: the station picked's bench shown, the watch
    /// picked and a Test Plan set up on it, as New Take › Test Plan does,
    /// then the cut noted and the run taken up. A bench that can't be set
    /// up, or the run's watch not picked (a take still being saved, its
    /// sound asked about first), leaves the prompt up, to try again.
    fn resume_cut_run(&mut self, c: PlanCut, path: PathBuf, now: f64) {
        if self.shown_station() != Some(c.station) {
            self.show_station(c.station);
        }
        // Listening at launch (Listen When the App Opens) stops first, as
        // New Take, asked, stops it: the watch can't be picked while it
        // listens, and the plan's takes would go nowhere (Walter 212 on
        // #3160).
        if self.running() {
            self.pause();
        }
        self.new_take(NewTake::TestPlan, true);
        self.pick_watch(&c.watch_id);
        self.new_take(NewTake::TestPlan, true);
        let picked = self.open_watch().is_some_and(|e| e.watch.id == c.watch_id);
        if !picked || self.ready_test() != Some(NewTake::TestPlan) {
            return;
        }
        let (at, resumed) = (plan_run::utc_of(c.found.at_unix), plan_run::utc_of(now));
        let run = match store::update_run(&path, |run| run.resume(&at, &resumed)) {
            Ok(run) => run,
            Err(e) => return self.error(format!("Couldn't resume the plan\n{e}")),
        };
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
        self.next_plan_cut(now);
    }
}

#[cfg(test)]
#[path = "plan_cut_tests.rs"]
mod tests;
