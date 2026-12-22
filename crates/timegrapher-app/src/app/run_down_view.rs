//! Open Run-Down (#3272 step 3, Hugh 199): an ended plan run's takes read
//! as one run-down off the window's thread (core [`run_down::read`]),
//! then shown in the Power Reserve pane, its hours placed from the wind,
//! and in the Isochronism pane, position by position.

use super::{Pane, TimegrapherApp};
use crate::reserve;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use timegrapher_core::plan::run_down::{self, RunDown};

/// Why a take the run-down is reading can't be moved or deleted.
pub(super) const RUN_DOWN_READING: &str =
    "This take is being read for the run-down. Wait for it to finish, then try again.";

/// The run-down asked for: being read, or read.
pub(super) enum RunDownView {
    Reading(Reading),
    Shown(Box<Shown>),
}

/// A run-down being read off the window's thread.
pub(super) struct Reading {
    rx: Receiver<Result<RunDown, String>>,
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
    pub(super) read: RunDown,
    pub(super) hours: Vec<timegrapher_core::power_reserve::Hour>,
    pub(super) placed: reserve::Placed,
}

impl Shown {
    fn of(read: RunDown) -> Shown {
        let hours = read.hours.iter().map(|p| p.hour.clone()).collect();
        let placed = reserve::Placed {
            spans: read.hours.iter().map(|p| (p.from_h, p.to_h)).collect(),
            labels: read.hours.iter().map(run_down::Placed::label).collect(),
        };
        Shown {
            read,
            hours,
            placed,
        }
    }
}

impl TimegrapherApp {
    /// Whether the Test Plan pane's run offers Open Run-Down: ended, with
    /// two or more takes the run-down reads.
    pub(super) fn run_down_offered(&self) -> bool {
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return false;
        };
        // A Cycle's results still waiting to be written (#2718) would
        // read as no Cycle: it waits for them (Felix 66 on #3295).
        let unwritten = (self.bench.test.reserve.as_ref()).is_some_and(|t| t.unwritten.is_some());
        !self.plan_running() && !unwritten && run_down::offered(&r.run.plan, &r.run)
    }

    /// Whether a run-down being read holds a take at or under `root` open
    /// (Felix 66 on #3295).
    pub(super) fn run_down_reading_under(&self, root: &Path) -> bool {
        match &self.bench.test.run_down {
            Some(RunDownView::Reading(r)) => r.takes.iter().any(|t| t.starts_with(root)),
            _ => false,
        }
    }

    /// Open Run-Down: read the run's takes off the window's thread, the
    /// Power Reserve pane brought into view on the next frame to say so
    /// (Hugh 199 on #3295; [`Self::run_down_follow`]).
    pub(super) fn open_run_down(&mut self, ctx: &eframe::egui::Context) {
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return;
        };
        let (dir, run) = (r.watch_dir().to_path_buf(), r.run.clone());
        let line = run_down::reading(&run.plan.name);
        let takes = run_down::take_dirs(&dir, &run.plan, &run);
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run_down::read(&dir, &run.plan, &run));
            ctx.request_repaint();
        });
        self.bench.test.run_down = Some(RunDownView::Reading(Reading {
            rx,
            line,
            takes,
            reveal: true,
        }));
    }

    /// Each frame, before the panes draw: the Power Reserve pane brought
    /// into view once Open Run-Down is pressed, and the read taken in
    /// whichever pane is in front, so its takes are let go once read.
    pub(super) fn run_down_follow(&mut self) {
        if let Some(RunDownView::Reading(r)) = &mut self.bench.test.run_down {
            if std::mem::take(&mut r.reveal) {
                self.reveal_pane(Pane::PowerReserve);
            }
        }
        self.run_down_shown();
    }

    /// The run-down on show, once read; a read that failed is said once.
    pub(super) fn run_down_shown(&mut self) -> Option<&Shown> {
        if let Some(RunDownView::Reading(r)) = &self.bench.test.run_down {
            match r.rx.try_recv() {
                Ok(Ok(read)) => {
                    self.bench.test.run_down = Some(RunDownView::Shown(Box::new(Shown::of(read))));
                }
                Ok(Err(e)) => {
                    self.bench.test.run_down = None;
                    self.message = Some((format!("Couldn't read the run-down: {e}"), true));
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
    pub(super) fn run_down_caption(&mut self) -> Option<&str> {
        self.run_down_shown();
        match self.bench.test.run_down.as_ref()? {
            RunDownView::Reading(r) => Some(&r.line),
            RunDownView::Shown(s) => Some(&s.read.hours_caption),
        }
    }

    /// The Isochronism pane's lines over the joined run: its caption, then
    /// the takes left out of it (Hugh 199 on #3295).
    pub(super) fn run_down_iso_lines(&self) -> Option<Vec<String>> {
        let s = self.run_down_read()?;
        Some(
            std::iter::once(s.read.caption.clone())
                .chain(s.read.notes.iter().cloned())
                .collect(),
        )
    }

    /// The Power Reserve pane on the run-down, where one is open: whether
    /// it drew it. While it is read, the pane says so and nothing else.
    pub(super) fn run_down_pane(&mut self, ui: &mut eframe::egui::Ui) -> bool {
        let shown = self.bench.panes_view.reserve_series;
        let Some(caption) = self.run_down_caption().map(str::to_string) else {
            return false;
        };
        let (hours, placed) = match self.run_down_read() {
            Some(s) => (&s.hours[..], Some(&s.placed)),
            None => (&[][..], None),
        };
        reserve::run_down_pane(ui, &caption, hours, placed, shown);
        true
    }
}
