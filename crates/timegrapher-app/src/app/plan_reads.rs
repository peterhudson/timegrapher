//! The visits a running plan's rules read (#3272): each whole visit of a
//! Cycle under way, from its run's beats at the run's test rate
//! ([`until::spans`], [`until::figures`]), and each position of a
//! Positions Test once its step ends. Core decides on them
//! ([`plan::next`]); nothing here compares a figure with a number.

use super::*;
use timegrapher_core::plan::{until, Step};
use timegrapher_core::session::Position as CorePosition;

/// What the Cycle under way's reads were made from: its step, how many
/// spans it had closed, and the take's masks then. A mask added later
/// changes a closed visit's figure, so the reads are made again (Vernon
/// 357).
pub(super) type LiveKey = (usize, usize, Vec<(f64, f64)>);

impl TimegrapherApp {
    /// The reads of the plan running on this bench at `now`: those of the
    /// steps ended, then the Cycle under way's whole visits so far.
    pub(super) fn plan_reads(&mut self, now: f64) -> Vec<until::Read> {
        self.refresh_live_reads(now);
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return Vec::new();
        };
        let live = r.live_reads.as_ref().map(|(_, v)| v.as_slice());
        r.reads.iter().chain(live.unwrap_or(&[])).copied().collect()
    }

    /// The Cycle under way's reads made again where its run has closed a
    /// span since they were last made.
    fn refresh_live_reads(&mut self, now: f64) {
        let Some((i, each_s, k)) = self.cycle_under_way() else {
            return;
        };
        let Some(t) = self.bench.test.reserve.as_ref() else {
            return;
        };
        let Some(c) = t.cycle.as_ref() else {
            return;
        };
        let end = c.read_to(t.now_s);
        let spans = until::spans(c.visits(), k, each_s, &t.heard.pauses, end);
        let key: LiveKey = (i, spans.len(), self.bench.take.masked.clone());
        let made = (self.bench.test.plan_run.as_ref())
            .and_then(|r| r.live_reads.as_ref())
            .is_some_and(|(k, _)| *k == key);
        if made {
            return;
        }
        let at_unix = |x: f64| now - (t.now_s - x);
        let Some((log, clock, breaks)) = self.reserve_inputs() else {
            return;
        };
        let masked = &self.bench.take.masked;
        let reads: Vec<until::Read> = (spans.iter())
            .filter_map(|s| {
                let (amplitude_deg, rate_s_per_day) =
                    until::figures(&log, clock.as_ref(), &breaks, masked, s);
                Some(until::Read {
                    step: i,
                    position: CorePosition::parse(&s.position)?,
                    visit_unix: at_unix(s.visit_s),
                    from_unix: at_unix(s.from_s),
                    to_unix: at_unix(s.to_s),
                    amplitude_deg,
                    rate_s_per_day,
                    whole: s.whole,
                })
            })
            .collect();
        if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.live_reads = Some((key, reads));
        }
    }

    /// The Cycle step run as the Power Reserve Test now, its Each
    /// Position and how many positions a round visits.
    fn cycle_under_way(&self) -> Option<(usize, f64, usize)> {
        let r = self.bench.test.plan_run.as_ref()?;
        let i = r
            .run
            .steps
            .iter()
            .position(|s| s.began.is_some() && s.ended.is_none())?;
        let step = r.run.plan.steps.get(i)?;
        if !matches!(step, Step::Cycle { .. }) || step.holds() {
            return None;
        }
        Some((i, step.timings().1, r.run.positions(i).len()))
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
        let live = r.live_reads.take().filter(|((s, _, _), _)| *s == i);
        r.reads.extend(live.map(|(_, v)| v).unwrap_or_default());
        r.reads.extend(tested);
    }

    fn plan_step_kind(&self, i: usize) -> Option<Step> {
        let r = self.bench.test.plan_run.as_ref()?;
        r.run.plan.steps.get(i).cloned()
    }
}
