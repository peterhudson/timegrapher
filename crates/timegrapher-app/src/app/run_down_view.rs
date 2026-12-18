//! Open Run-Down (#3272 step 3, Hugh 199): an ended plan run's takes read
//! as one run-down off the window's thread (core [`run_down::read`]),
//! then shown in the Power Reserve pane, its hours placed from the wind,
//! and in the Isochronism pane, position by position.

use super::TimegrapherApp;
use crate::reserve;
use std::sync::mpsc::{channel, Receiver};
use timegrapher_core::plan::run_down::{self, RunDown};

/// The run-down asked for: being read, or read.
pub(super) enum RunDownView {
    Reading(Receiver<Result<RunDown, String>>),
    Shown(Box<Shown>),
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
        !self.plan_running() && run_down::offered(&r.run.plan, &r.run)
    }

    /// Open Run-Down: read the run's takes off the window's thread.
    pub(super) fn open_run_down(&mut self, ctx: &eframe::egui::Context) {
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return;
        };
        let (dir, run) = (r.watch_dir().to_path_buf(), r.run.clone());
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run_down::read(&dir, &run.plan, &run));
            ctx.request_repaint();
        });
        self.bench.test.run_down = Some(RunDownView::Reading(rx));
    }

    /// The run-down on show, once read; a read that failed is said once.
    pub(super) fn run_down_shown(&mut self) -> Option<&Shown> {
        if let Some(RunDownView::Reading(rx)) = &self.bench.test.run_down {
            match rx.try_recv() {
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

    /// The Power Reserve pane on the run-down, where one is open: whether
    /// it drew it.
    pub(super) fn run_down_pane(&mut self, ui: &mut eframe::egui::Ui) -> bool {
        let shown = self.bench.panes_view.reserve_series;
        let Some(s) = self.run_down_shown() else {
            return false;
        };
        reserve::run_down_pane(
            ui,
            (&s.read.caption, &s.read.notes),
            &s.hours,
            &s.placed,
            shown,
        );
        true
    }
}
