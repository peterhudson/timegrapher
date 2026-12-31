//! A test plan's Pause (#4789) as the app runs it: the sheet that says
//! what to do, Resume, the window asking for attention, and a plan left
//! paused coming back paused at the next launch. When a plan pauses, what
//! its words are and what counts from a new wind are core's
//! ([`plan::pause`]); while it is paused nothing listens and no step runs.

use super::plan_run::{plan_clock, Running};
use super::test_plan_pane::STEP_RESUME_HINT;
use super::*;
use std::path::PathBuf;
use timegrapher_core::plan::{self, pause, store, Run};

/// The sheet's width, points.
const SHEET_W: f32 = 400.0;
const LATER: &str = "Later";
const LATER_HINT: &str = "Close this; the plan stays paused";

/// What the sheet and the window still owe a pause under way.
#[derive(Clone, Copy, Default)]
pub(super) struct Shown {
    /// The sheet is open: neither Later nor Resume pressed yet.
    pub(super) sheet: bool,
    /// Its sheet is the one up, until answered: another station's waits.
    up: bool,
    /// The window is still to ask for attention.
    pub(super) attention: bool,
}

impl TimegrapherApp {
    /// Whether this bench's station has no stand to turn the watch.
    pub(super) fn plan_by_hand(&self) -> bool {
        self.station().stand.is_none()
    }

    /// What the plan on this bench says while it is paused, at `now`.
    pub(super) fn plan_paused_at(&self, now: f64) -> Option<pause::Says> {
        let run = &self.bench.test.plan_run.as_ref()?.run;
        pause::says(run, now, self.position_names, self.plan_by_hand())
    }

    pub(super) fn plan_paused(&self) -> Option<pause::Says> {
        self.plan_paused_at(plan_clock())
    }

    /// Step `i`, a Pause, begins at `now`: noted in the run with what a
    /// launch that finds it needs, and nothing listens.
    pub(super) fn begin_plan_pause(&mut self, i: usize, now: f64) {
        let at = plan_run::utc_of(now);
        let station = self.bench.station;
        let name = self.station_title(station);
        self.note_plan_step(i, now, |r, run| {
            run.begin(i, &at, &[])?;
            run.keep_paused(i, station, &name, &r.reads);
            Ok(())
        });
        if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.pause = Shown {
                sheet: true,
                attention: true,
                ..Shown::default()
            };
        }
        applog::info(&format!("test plan: step {} pauses it", i + 1));
        self.scan_library();
    }

    /// Resume: the pause ends, a new wind where it asks for a full one, and
    /// the next step starts.
    pub(super) fn plan_resume(&mut self) {
        self.plan_resume_at(plan_clock());
    }

    /// [`Self::plan_resume`] at `now`, Unix seconds.
    pub(super) fn plan_resume_at(&mut self, now: f64) {
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return;
        };
        let Some(i) = r.run.paused() else {
            return;
        };
        let dir = r.watch_dir().to_path_buf();
        // Not into a library being moved: pressed again once it is.
        if self.moving_refuses(&dir) {
            return;
        }
        let at = plan_run::utc_of(now);
        self.note_plan_step(i, now, |_, run| run.resume(&at));
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        r.pause = Shown::default();
        if r.run.stopped.is_some() {
            return;
        }
        let wound = r.run.plan.steps[i].is_full_wind_pause();
        applog::info("test plan resumed");
        if let Some(id) = self.plan_watch(&self.bench).filter(|_| wound) {
            // The plan's own watch, though another was picked meanwhile.
            self.watches_view
                .pick_behind(watches_view::Picked::watch(id));
            self.set_watch_wound(Some(now));
        }
        self.scan_library();
        self.plan_tick_at(now);
    }

    /// The step the plan's next listening is for, as it waits: past a
    /// pause, the step after it.
    pub(super) fn plan_next_step(&self) -> Option<usize> {
        let i = self.plan_step()?;
        let steps = &self.bench.test.plan_run.as_ref()?.run.plan.steps;
        (i..steps.len()).find(|&j| !steps[j].is_pause())
    }

    /// The sheet of the first bench whose plan is paused, the one on show
    /// before the others and the one up before it, until its Later (`esc` is one too) or its Resume:
    /// never over a question about the plan or its stand.
    pub(super) fn plan_pause_dialog(&mut self, ctx: &egui::Context, esc: bool) {
        let shown = self.shown_at;
        let first = std::iter::once(shown).chain((0..self.bench_count()).filter(|&i| i != shown));
        let mut open = None;
        let mut asks = false;
        for i in first {
            self.with_bench(i, |a| {
                asks |= a.asking_stand().is_some();
                let Some(r) = a.bench.test.plan_run.as_mut() else {
                    return;
                };
                if r.run.paused().is_none() {
                    r.pause = Shown::default();
                    return;
                }
                asks |= r.stop_ask;
                if std::mem::take(&mut r.pause.attention) && !ctx.input(|i| i.focused) {
                    let once = egui::UserAttentionType::Informational;
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(once));
                }
                if r.pause.sheet && (open.is_none() || r.pause.up) {
                    open = Some(i);
                }
            });
        }
        if let Some(i) = open.filter(|_| !asks) {
            self.with_bench(i, |a| {
                if let Some(r) = a.bench.test.plan_run.as_mut() {
                    r.pause.up = true;
                }
                a.plan_pause_sheet(ctx, esc);
            });
        }
    }

    /// The sheet of the plan paused on this bench.
    fn plan_pause_sheet(&mut self, ctx: &egui::Context, esc: bool) {
        let (Some(says), Some(r)) = (self.plan_paused(), self.bench.test.plan_run.as_ref()) else {
            return;
        };
        let of = format!("{} · {}", self.plan_watch_name(r), r.run.plan.name.trim());
        let mut choice = None;
        theme::sheet(egui::Id::new("plan paused")).show(ctx, |ui| {
            let pal = theme::pal(ui);
            ui.set_width(SHEET_W);
            let line = |ui: &mut egui::Ui, text: RichText| {
                ui.add(egui::Label::new(text).wrap());
            };
            line(ui, RichText::new(&says.title).font(theme::semibold(15.0)));
            line(ui, RichText::new(of).color(pal.text_secondary));
            ui.add_space(8.0);
            for todo in &says.todo {
                line(ui, RichText::new(todo).size(14.0).color(pal.text));
            }
            ui.add_space(8.0);
            for small in [&says.starts, &says.so_far] {
                let small = RichText::new(small).size(theme::CAPTION_PT);
                line(ui, small.color(pal.text_secondary));
            }
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Go, plan::words::RESUME, STEP_RESUME_HINT),
                    DialogButton::new(Role::Cancel, LATER, LATER_HINT),
                ],
            );
            if esc && theme::takes_keys(ctx, ui.layer_id()) {
                choice = Some(1);
            }
        });
        match choice {
            Some(0) => self.plan_resume(),
            Some(_) => {
                if let Some(r) = self.bench.test.plan_run.as_mut() {
                    r.pause = Shown::default();
                }
            }
            None => {}
        }
    }

    /// At launch: every run left paused in the library's watches is back on
    /// its station's bench, still paused since its pause began, the named
    /// exception to #3198's no Resume. One whose station has another's plan
    /// goes to a bench with none; with none free it stays in its file for
    /// the next launch. A copy that only reads the library runs none.
    pub(super) fn restore_paused_plans(&mut self) {
        self.restore_paused_plans_at(plan_clock());
    }

    /// [`Self::restore_paused_plans`] at `now`, Unix seconds.
    pub(super) fn restore_paused_plans_at(&mut self, now: f64) {
        let running = self.plans_running(now);
        let Some(l) = self.library.as_ref().ok().and_then(Option::as_ref) else {
            return;
        };
        if l.read_only.is_some() {
            return;
        }
        let left: Vec<(PathBuf, String, Run)> = (l.watches.iter())
            .flat_map(|e| e.plan_runs.iter().map(move |r| (e, r)))
            .filter(|(_, r)| r.paused().is_some() && !running.iter().any(|id| id == r.id()))
            .map(|(e, r)| (e.dir.clone(), e.watch.name.clone(), r.clone()))
            .collect();
        if left.is_empty() {
            return;
        }
        self.station_tabs_settled();
        for (dir, watch, run) in left {
            let kept = run.paused().and_then(|i| run.steps[i].paused.clone());
            let Some(b) = self.bench_for_paused(kept.as_ref()) else {
                continue;
            };
            let path = match store::run_path(&dir, run.id()) {
                Ok(p) => p,
                Err(e) => return self.error(e),
            };
            let mut r = Running::new(run, path, dir, watch);
            r.reads = kept.map(|k| k.reads).unwrap_or_default();
            r.pause.sheet = true;
            self.with_bench(b, |a| a.paused_plan_back(r, now));
        }
    }

    /// Run `r`, left paused, on this bench again at `now`.
    fn paused_plan_back(&mut self, r: Running, now: f64) {
        applog::info(&format!(
            "test plan \"{}\" is back, still paused",
            r.run.plan.name.trim()
        ));
        self.bench.test.plan = Some(r.run.plan.name.clone());
        let held = r.run.holding();
        self.bench.test.plan_run = Some(r);
        if let Some(id) = self.plan_watch(&self.bench) {
            self.watches_view
                .pick_behind(watches_view::Picked::watch(id));
            // The cards show its settings, as before the app closed.
            if let Some(w) = self.open_watch().map(|e| e.watch.clone()) {
                self.apply_watch(&w);
            }
        }
        // The E-STOP that held it went with the app.
        if held {
            self.plan_unhold(now, 0.0);
        }
        // Nothing listens until Resume, Listen at opening included.
        self.bench.recording.listen_pending = false;
    }

    /// The bench a run left paused goes back on: its station's, found by
    /// its name and place (`kept`), then by its name, then its place; else
    /// the first with no plan.
    fn bench_for_paused(&self, kept: Option<&pause::Kept>) -> Option<usize> {
        let free: Vec<usize> = (0..self.bench_count())
            .filter(|&b| {
                let bench = self.bench_at(b);
                !bench.take_only && bench.test.plan_run.is_none()
            })
            .collect();
        let station = |b: usize| self.bench_at(b).station;
        let fit = |b: &usize| {
            let named = kept.is_some_and(|k| self.station_title(station(*b)) == k.name);
            let placed = kept.is_some_and(|k| station(*b) == k.station);
            (!named, !placed, station(*b))
        };
        free.into_iter().min_by_key(fit)
    }
}

#[cfg(test)]
#[path = "plan_pause_tests.rs"]
mod tests;
