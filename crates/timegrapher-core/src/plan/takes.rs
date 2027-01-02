//! A watch's takes as its Takes list lays them out (#3062, A8): each
//! plan run's takes under one row, every other take on its own. The one
//! rule for which takes go together; the app draws what it gives.
//!
//! A take is in a run's group when its session file names the run
//! ([`super::PlanLink`]) and the watch's folder keeps that run's file
//! ([`super::store::load_runs`]). A take that names a run the folder
//! lacks (moved in from another watch, or added) or whose file can't be
//! read is listed on its own, never as an error (Felix 41 on #3068).

use super::Run;
use crate::library::WatchEntry;

/// One row of the Takes list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TakesRow {
    /// The take at this index of [`WatchEntry::takes`].
    Take(usize),
    /// A plan run's row, with its takes under it.
    Plan(PlanGroup),
}

/// A plan run's row: the run's index in [`WatchEntry::plan_runs`], and its
/// takes' indices in [`WatchEntry::takes`], in step order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanGroup {
    pub run: usize,
    pub takes: Vec<usize>,
}

impl PlanGroup {
    /// The run this group is.
    pub fn run<'a>(&self, e: &'a WatchEntry) -> &'a Run {
        &e.plan_runs[self.run]
    }
}

/// The Takes list's rows for `e`, its takes newest first as the scan
/// gives them: a run's row stands where its newest take would, so a plan
/// running is at the top; its takes go under it in step order (then by
/// start, for two of one step), never again on their own.
pub fn rows(e: &WatchEntry) -> Vec<TakesRow> {
    let run_of = |i: usize| -> Option<usize> {
        let link = e.takes[i].plan_run.as_ref()?;
        e.plan_runs.iter().position(|r| r.id() == link.run)
    };
    let mut rows: Vec<TakesRow> = Vec::new();
    for i in 0..e.takes.len() {
        let Some(run) = run_of(i) else {
            rows.push(TakesRow::Take(i));
            continue;
        };
        let at = rows
            .iter()
            .position(|r| matches!(r, TakesRow::Plan(g) if g.run == run));
        match at {
            Some(k) => {
                if let TakesRow::Plan(g) = &mut rows[k] {
                    g.takes.push(i);
                }
            }
            None => rows.push(TakesRow::Plan(PlanGroup {
                run,
                takes: vec![i],
            })),
        }
    }
    for r in &mut rows {
        if let TakesRow::Plan(g) = r {
            let step = |i: &usize| e.takes[*i].plan_run.as_ref().map_or(0, |l| l.step);
            // Takes come newest first, so reversing before the stable
            // sort puts two of one step in the order they started.
            g.takes.reverse();
            g.takes.sort_by_key(step);
        }
    }
    rows
}

/// The takes of `e` that the rows `picked` are of, by their places in
/// [`WatchEntry::takes`], newest first and each once: a take's row, by its
/// folder, is that take, and a plan run's, by the run's file, all of its.
pub fn covered(e: &WatchEntry, picked: &[std::path::PathBuf]) -> Vec<usize> {
    let is = |p: &std::path::Path| picked.iter().any(|x| x == p);
    let mut of: Vec<usize> = Vec::new();
    for row in rows(e) {
        let (whole, takes) = match row {
            TakesRow::Take(i) => (false, vec![i]),
            TakesRow::Plan(g) => {
                let file = super::store::run_path(&e.dir, g.run(e).id());
                (file.is_ok_and(|f| is(&f)), g.takes)
            }
        };
        of.extend((takes.into_iter()).filter(|&i| whole || is(&e.take_dir(&e.takes[i]))));
    }
    of.sort_unstable();
    of
}

#[cfg(test)]
#[path = "takes_tests.rs"]
mod tests;
