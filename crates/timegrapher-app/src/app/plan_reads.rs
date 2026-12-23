//! The visits a running plan's rules read (#3272): each whole visit of a
//! Cycle under way, from its run's beats at the run's test rate
//! ([`until::spans`], [`until::Kept`]), and each position of a
//! Positions Test once its step ends. Core decides on them
//! ([`plan::next`]); nothing here compares a figure with a number.

use super::*;
use timegrapher_core::plan::{until, RunDownPositions, Step};
use timegrapher_core::power_reserve::cycle::Cycle;
use timegrapher_core::session::Position as CorePosition;

/// The Cycle under way's reads: its step, the figures kept of its closed
/// visits, each measured once (#3407), and the reads made of them.
pub(super) struct LiveReads {
    step: usize,
    kept: until::Kept,
    pub(super) reads: Vec<until::Read>,
}

/// The Cycle step under way, as its visits are read.
struct CycleStep {
    i: usize,
    /// Its Settle and Each Position, seconds.
    timings: (f64, f64),
    /// The positions a round visits.
    positions: Vec<CorePosition>,
    /// Whether it stays at the position the watch was in as it began.
    current: bool,
}

impl TimegrapherApp {
    /// The reads of the plan running on this bench at `now`: those of the
    /// steps ended, then the Cycle under way's whole visits so far.
    pub(super) fn plan_reads(&mut self, now: f64) -> Vec<until::Read> {
        self.refresh_live_reads(now);
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return Vec::new();
        };
        let live = r.live_reads.as_ref().map(|l| l.reads.as_slice());
        r.reads.iter().chain(live.unwrap_or(&[])).copied().collect()
    }

    /// The Cycle under way's reads with the visits its run has closed since
    /// they were last made, and those a mask, a break or the watch's
    /// settings changed since.
    fn refresh_live_reads(&mut self, now: f64) {
        let Some(CycleStep {
            i,
            timings: (settle_s, each_s),
            positions,
            current,
        }) = self.cycle_under_way()
        else {
            return;
        };
        let Some(t) = self.bench.test.reserve.as_ref() else {
            return;
        };
        // At the current position no stand turns the watch, so the run
        // keeps no visits: it is one, from where it began (#3423).
        let whole_run =
            (current.then(|| Cycle::start(&positions, settle_s, each_s, t.began_s))).flatten();
        let Some(c) = t.cycle.as_ref().or(whole_run.as_ref()) else {
            return;
        };
        let k = positions.len();
        // A stand's visit is read as far as the stand was last read in
        // place (#3415); with no stand's visits, to now.
        let end = (t.cycle.as_ref()).map_or(t.now_s, |c| c.read_to(t.now_s));
        let spans = until::spans(c.visits(), k, each_s, &t.heard.pauses, end);
        let Some(live) = self.bench.recording.live.as_ref() else {
            return;
        };
        let Some(bph) = t.bph.or(live.bph()) else {
            return;
        };
        let watch = &live.config().analysis.amplitude;
        let listed = self.bench.take.take_breaks.clone().unwrap_or_default();
        // With the input closed no pass is left to time a beat again.
        let final_s = match self.running() {
            true => live.final_s(),
            false => live.settled_s(),
        };
        let from = until::ReadFrom {
            past_gen: live.past_gen(),
            past_since: live.past_since(),
            bph,
            lift_deg: watch.lift_deg,
            escapement: watch.escapement,
            breaks: steady::live_breaks(listed, live),
            masked: self.bench.take.masked.clone(),
        };
        let at_unix = |x: f64| now - (t.now_s - x);
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        let of_step = r.live_reads.take().filter(|l| l.step == i);
        let mut l = of_step.unwrap_or(LiveReads {
            step: i,
            kept: until::Kept::default(),
            reads: Vec::new(),
        });
        let log = || steady::log_of_at(live, Some(bph));
        let had = l.kept.visits().len();
        // Read again too when a visit kept is one no more, as when Set Up
        // changed the stand in it (Norm 263 on #3600).
        if l.kept.read(&spans, final_s, from, log) > 0 || l.kept.visits().len() < had {
            l.reads = (l.kept.visits().iter())
                .filter_map(|(s, (amplitude_deg, rate_s_per_day))| {
                    Some(until::Read {
                        step: i,
                        position: CorePosition::parse(&s.position)?,
                        visit_unix: at_unix(s.visit_s),
                        from_unix: at_unix(s.from_s),
                        to_unix: at_unix(s.to_s),
                        amplitude_deg: *amplitude_deg,
                        rate_s_per_day: *rate_s_per_day,
                        whole: s.whole,
                    })
                })
                .collect();
        }
        r.live_reads = Some(l);
    }

    /// The Cycle step run as the Power Reserve Test now, where its visits
    /// are read: not one until the watch stops, whose Until reads none and
    /// which no step follows (Norm 263 on #3469).
    fn cycle_under_way(&self) -> Option<CycleStep> {
        let r = self.bench.test.plan_run.as_ref()?;
        let i = r
            .run
            .steps
            .iter()
            .position(|s| s.began.is_some() && s.ended.is_none())?;
        let step = r.run.plan.steps.get(i)?;
        let Step::Cycle {
            positions, until, ..
        } = step
        else {
            return None;
        };
        let read = !step.holds() && *until != until::Until::Stops;
        read.then(|| CycleStep {
            i,
            timings: step.timings(),
            positions: r.run.positions(i),
            current: *positions == RunDownPositions::Current,
        })
    }

    /// Step `i` ended: its reads kept for the steps after it, a Cycle's
    /// from its run, a Positions Test's from its positions measured.
    pub(super) fn keep_step_reads(&mut self, i: usize, now: f64) {
        let tested: Vec<until::Read> =
            match (self.bench.test.guided.as_ref(), self.plan_step_kind(i)) {
                (Some(g), Some(Step::PositionsTest { .. })) => {
                    let heard = self.heard_s();
                    let at_unix = |x: f64| now - (heard - x);
                    let settle = g.settle_s;
                    (g.stretches().iter().zip(g.readings_so_far()))
                        .map(|(&(_, from, to), reading)| until::Read {
                            step: i,
                            position: reading.position,
                            visit_unix: at_unix(from - settle),
                            from_unix: at_unix(from),
                            to_unix: at_unix(to),
                            amplitude_deg: reading.measurement.amplitude_deg,
                            rate_s_per_day: reading.measurement.rate_s_per_day,
                            whole: true,
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        let live = r.live_reads.take().filter(|l| l.step == i);
        r.reads.extend(live.map(|l| l.reads).unwrap_or_default());
        r.reads.extend(tested);
    }

    fn plan_step_kind(&self, i: usize) -> Option<Step> {
        let r = self.bench.test.plan_run.as_ref()?;
        r.run.plan.steps.get(i).cloned()
    }
}
