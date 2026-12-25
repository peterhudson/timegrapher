//! Whether the swing lies under what the unlock search reaches, live
//! (#2822). A saved read judges it on the templates of a chunk's every
//! beat ([`Extra::under_reach`]). A live pass holds about 10 s of sound,
//! too few beats to show both unlocks in noise, so each window's own
//! templates are kept for a chunk's length and judged together.

use super::*;
use crate::amplitude::{reach_template, swing_under_reach};
use std::collections::VecDeque;

/// One amplitude window's templates: where it starts, seconds, and for
/// each side (even, odd) its beats and their template, where it has any.
#[derive(Debug, Clone)]
struct Part {
    start_s: f64,
    sides: [Option<(usize, Vec<f32>)>; 2],
}

/// The latest windows' templates, a chunk's length of them, oldest first.
#[derive(Debug, Clone, Default)]
pub(super) struct Reach {
    parts: VecDeque<Part>,
}

impl Reach {
    /// The sides change places from `t` seconds on, as the windows' do.
    pub(super) fn swap_sides_from(&mut self, t: f64) {
        for p in self.parts.iter_mut().filter(|p| p.start_s >= t) {
            p.sides.swap(0, 1);
        }
    }

    /// The mean of side `k`'s templates, each weighted by its beats.
    fn template(&self, k: usize) -> Option<Vec<f32>> {
        let sides = || self.parts.iter().filter_map(|p| p.sides[k].as_ref());
        let len = sides().next()?.1.len();
        let mut n = 0;
        let mut sum = vec![0.0; len];
        for (beats, t) in sides().filter(|s| s.1.len() == len) {
            n += beats;
            for (s, x) in sum.iter_mut().zip(t) {
                *s += *beats as f32 * x;
            }
        }
        sum.iter_mut().for_each(|s| *s /= n as f32);
        Some(sum)
    }
}

impl LiveAnalyzer {
    /// Take in the windows from `new` on, found on `env` (starting `off`
    /// seconds in) from the beats `numbered`, at the oscillation `osc_s`.
    /// Where the templates of the latest [`crate::stream::CHUNK_S`] put
    /// both sides' unlocks before the search, every window they are of is
    /// under its reach, as a saved read says of its chunk's.
    pub(super) fn judge_reach(
        &mut self,
        new: usize,
        env: &[f32],
        numbered: &[Beat],
        (off, osc_s): (f64, f64),
    ) {
        for w in &self.amp[new..] {
            let (a, b) = (w.start_s - off, w.end_s - off);
            let win = &numbered[numbered.partition_point(|x| x.time < a)
                ..numbered.partition_point(|x| x.time < b)];
            self.reach.parts.push_back(Part {
                start_s: w.start_s,
                sides: [true, false].map(|even| reach_template(env, self.fs, win, even, osc_s)),
            });
        }
        let Some(end_s) = self.amp.last().map(|w| w.end_s) else {
            return;
        };
        // Only this watch's, of windows still kept.
        let since = self.rate_since().max(end_s - crate::stream::CHUNK_S);
        let amp = &mut self.amp;
        let at = |amp: &[AmplitudeWindow], s: f64| {
            let i = amp.partition_point(|w| w.start_s < s);
            (amp.get(i)).is_some_and(|w| w.start_s == s).then_some(i)
        };
        let parts = &mut self.reach.parts;
        parts.retain(|p| p.start_s >= since && at(amp, p.start_s).is_some());
        let (Some(even), Some(odd)) = (self.reach.template(0), self.reach.template(1)) else {
            return;
        };
        if swing_under_reach([&even, &odd], self.fs, osc_s, &self.cfg.analysis.amplitude) {
            for p in &self.reach.parts {
                if let Some(i) = at(amp, p.start_s) {
                    amp[i].edit_extra(|x| x.under_reach = true);
                }
            }
        }
    }
}
