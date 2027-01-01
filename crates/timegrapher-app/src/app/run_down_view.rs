//! An ended plan run's Cycle takes read as one run-down off the window's
//! thread (core [`run_down::read`]), then shown in the Power Reserve pane,
//! its hours placed from the wind, and in the Isochronism pane, position
//! by position (#3272 step 3, Hugh 199). Opened by Open Run-Down in the
//! Test Plan pane, or Open on the run's row in Watches (#3437).

use super::bench::Bench;
use super::watches_view::Picked;
use super::{Pane, TimegrapherApp, View};
use crate::reserve;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use timegrapher_core::library::Library;
use timegrapher_core::plan::run_down::{self, RunDown};
use timegrapher_core::plan::Run;
use timegrapher_core::position_names::PositionNames;

/// Why a take the run-down is reading can't be moved or deleted.
pub(super) const RUN_DOWN_READING: &str =
    "This take is being read for the run-down. Wait for it to finish, then try again.";

/// Why a run can't be opened while a Cycle's results can't be written.
const RESULTS_UNWRITTEN: &str = "The run can't be opened yet\n\
     The last Power Reserve results couldn't be written into their take. Check the disk, then try again.";

/// Why a run can't be opened while a take of it is being saved.
const RUN_SAVING: &str =
    "A take of this run is still being saved. Wait for that, then open the run again.";

/// The run-down asked for: being read, or read.
pub(super) enum RunDownView {
    Reading(Reading),
    Shown(Box<Shown>),
}

impl RunDownView {
    /// The plan run, by name: a take's own tab showing it is named for it.
    pub(super) fn plan(&self) -> &str {
        match self {
            RunDownView::Reading(r) => &r.plan,
            RunDownView::Shown(s) => &s.plan,
        }
    }

    /// The run's id.
    fn run(&self) -> &str {
        match self {
            RunDownView::Reading(r) => &r.id,
            RunDownView::Shown(s) => &s.id,
        }
    }
}

/// A run-down being read off the window's thread.
pub(super) struct Reading {
    rx: Receiver<Result<RunDown, String>>,
    plan: String,
    id: String,
    /// What the Power Reserve pane says meanwhile ([`run_down::reading`]).
    pub(super) line: String,
    /// The takes it holds open till it is read ([`run_down::take_dirs`]).
    takes: Vec<PathBuf>,
    /// The Power Reserve pane still to be brought into view: on the next
    /// frame, since a tab chosen while the panes draw is drawn over
    /// (Walter 256 on #3295).
    reveal: bool,
}

/// A run-down read, as the Power Reserve pane draws it.
pub(super) struct Shown {
    plan: String,
    id: String,
    pub(super) read: RunDown,
    pub(super) hours: Vec<timegrapher_core::power_reserve::Hour>,
}

impl Shown {
    fn of(plan: String, id: String, read: RunDown) -> Shown {
        let hours = read.hours.iter().map(|p| p.hour.clone()).collect();
        Shown {
            plan,
            id,
            read,
            hours,
        }
    }

    /// Its hours' places and words, their positions in `names`.
    fn placed(&self, names: PositionNames) -> reserve::Placed {
        let at = &self.read.hours;
        reserve::Placed {
            spans: at.iter().map(|p| (p.from_h, p.to_h)).collect(),
            labels: at.iter().map(|p| p.label(names)).collect(),
        }
    }
}

impl TimegrapherApp {
    /// Whether the Test Plan pane's run offers Open Run-Down: ended, with
    /// two or more Cycle takes.
    pub(super) fn run_down_offered(&self) -> bool {
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return false;
        };
        !self.plan_running() && run_down::offered(&r.run.plan, &r.run)
    }

    /// Whether a run-down being read holds a take at or under `root` open
    /// (Felix 66 on #3295).
    pub(super) fn run_down_reading_under(&self, root: &Path) -> bool {
        match &self.bench.test.run_down {
            Some(RunDownView::Reading(r)) => r.takes.iter().any(|t| t.starts_with(root)),
            _ => false,
        }
    }

    /// Open Run-Down in the Test Plan pane: the run it shows.
    pub(super) fn open_run_down(&mut self) {
        if let Some(r) = self.bench.test.plan_run.as_ref() {
            let (dir, run) = (r.watch_dir().to_path_buf(), r.run.clone());
            self.open_run(dir, run);
        }
    }

    /// Open the ended run `run`, kept in the watch folder `dir`, as one
    /// run-down in a tab of its own (#4685), or again in the tab that has
    /// it, as a take of it may have been masked since (Vernon 425 on #4704):
    /// the run's takes read off the window's thread, the Power Reserve pane
    /// brought into view on the next frame to say so (Hugh 199 on #3295;
    /// [`Self::run_down_follow`]).
    pub(super) fn open_run(&mut self, dir: PathBuf, run: Run) {
        let id = run.id();
        let open = (0..self.bench_count()).find(|&i| {
            let r = self.bench_at(i).test.run_down.as_ref();
            r.is_some_and(|r| r.run() == id)
        });
        if let Some(i) = open {
            self.show_bench(i);
            self.watches_view.view = View::Bench;
            if self.run_down_reading() {
                return;
            }
        }
        let takes = run_down::take_dirs(&dir, &run.plan, &run);
        let saving = |a: &mut Self| takes.iter().any(|t| a.saving_into(t)).then_some(());
        if self.any_bench(saving).is_some() {
            return self.info_msg(RUN_SAVING.into());
        }
        // A Cycle's results still waiting to be written (#2718) would be
        // left out of its take as read (Felix 66 on #3295).
        if !self.reserve_written_now() {
            return self.error(RESULTS_UNWRITTEN.into());
        }
        if open.is_none() {
            self.show_new_take_tab(&dir);
        }
        // Its watch may be only looked at in Watches, another picked.
        let of = |l: &Library| {
            let e = l.watches.iter().find(|e| e.dir == dir)?;
            Some(e.watch.id.clone())
        };
        if let Some(id) = (self.library.as_ref().ok()).and_then(|l| l.as_ref().and_then(of)) {
            self.pick_shown(Picked::watch(id));
        }
        let (plan, id) = (run.plan.name.clone(), id.to_string());
        let line = run_down::reading(&plan);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(run_down::read(&dir, &run.plan, &run));
        });
        self.bench.test.run_down = Some(RunDownView::Reading(Reading {
            rx,
            plan,
            id,
            line,
            takes,
            reveal: true,
        }));
    }

    /// Whether a run-down is being read.
    pub(super) fn run_down_reading(&self) -> bool {
        reading(&self.bench)
    }

    /// Whether any bench's run-down is being read: a take asked to move
    /// meanwhile goes once it is, whichever tab shows (#3695).
    pub(super) fn run_down_reading_anywhere(&self) -> bool {
        self.benches().any(reading)
    }

    /// Each frame, before the panes draw: the Power Reserve pane brought
    /// into view once a run is opened, and the read taken in whichever
    /// pane is in front, so its takes are let go once read; then the
    /// Isochronism pane, the plot asked for (#3437), their row grown to
    /// show it.
    pub(super) fn run_down_follow(&mut self) {
        if let Some(RunDownView::Reading(r)) = &mut self.bench.test.run_down {
            if std::mem::take(&mut r.reveal) {
                self.reveal_pane(Pane::PowerReserve);
            }
        }
        let was_reading = self.run_down_reading();
        if self.run_down_shown().is_some() && was_reading {
            self.grow_reserve_row();
            self.reveal_pane(Pane::Isochronism);
        }
    }

    /// The run-down on show, once read; a read that failed is said once.
    pub(super) fn run_down_shown(&mut self) -> Option<&Shown> {
        if let Some(RunDownView::Reading(r)) = &self.bench.test.run_down {
            match r.rx.try_recv() {
                Ok(Ok(read)) => {
                    let (plan, id) = (r.plan.clone(), r.id.clone());
                    self.bench.test.run_down =
                        Some(RunDownView::Shown(Box::new(Shown::of(plan, id, read))));
                }
                Ok(Err(e)) => {
                    self.bench.test.run_down = None;
                    self.say(format!("Couldn't read the run-down: {e}"), true);
                }
                Err(_) => return None,
            }
        }
        match &self.bench.test.run_down {
            Some(RunDownView::Shown(s)) => Some(s),
            _ => None,
        }
    }

    /// The run-down read and on show, as the Isochronism pane reads it.
    pub(super) fn run_down_read(&self) -> Option<&Shown> {
        match &self.bench.test.run_down {
            Some(RunDownView::Shown(s)) => Some(s),
            _ => None,
        }
    }

    /// The Power Reserve pane's caption while a run-down is open: core's
    /// reading line until it is read, then its caption over its hours.
    pub(super) fn run_down_caption(&self) -> Option<&str> {
        match self.bench.test.run_down.as_ref()? {
            RunDownView::Reading(r) => Some(&r.line),
            RunDownView::Shown(s) => Some(&s.read.hours_caption),
        }
    }

    /// The Isochronism pane's lines over the joined run: its caption, then
    /// the takes left out of it (Hugh 199 on #3295); core's reading line
    /// alone until it is read (Hugh 213 on #3496).
    pub(super) fn run_down_iso_lines(&self) -> Option<Vec<String>> {
        let Some(s) = self.run_down_read() else {
            return Some(vec![self.run_down_caption()?.to_string()]);
        };
        let left_out = s.read.unread.iter().chain(&s.read.other_rate);
        Some(
            std::iter::once(&s.read.caption)
                .chain(left_out)
                .cloned()
                .collect(),
        )
    }

    /// The Power Reserve pane on the run-down, where one is open: whether
    /// it drew it. While it is read, the pane says so and nothing else.
    pub(super) fn run_down_pane(&mut self, ui: &mut eframe::egui::Ui) -> bool {
        let v = &self.bench.panes_view;
        let charts = (v.reserve_shown(), v.reserve_hide_outliers);
        let Some(caption) = self.run_down_caption().map(str::to_string) else {
            return false;
        };
        let names = super::position::names(ui.ctx());
        let (unread, hours, placed) = match self.run_down_read() {
            Some(s) => (&s.read.unread[..], &s.hours[..], Some(s.placed(names))),
            None => (&[][..], &[][..], None),
        };
        reserve::run_down_pane(ui, &caption, unread, hours, placed.as_ref(), charts);
        true
    }
}

/// Whether `b`'s run-down is being read.
fn reading(b: &Bench) -> bool {
    matches!(b.test.run_down, Some(RunDownView::Reading(_)))
}

#[cfg(test)]
#[path = "run_down_view_tests.rs"]
mod tests;
