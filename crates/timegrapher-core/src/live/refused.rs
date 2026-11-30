//! Passes refused under the signal figure before the timing could judge
//! a whole [`measure::SHORT_SPAN_S`], filled in once it hears the watch
//! (Norm 88 on #2696).

use super::*;

impl LiveAnalyzer {
    /// Where a pass heard by the timing alone (not `quick`) takes its
    /// beats from, before its own span `from` to `to`, to fill the passes
    /// refused since the last beat settled: only for beats a lock by the
    /// signal figure settled, and only where those passes were refused
    /// before the timing could judge a whole [`measure::SHORT_SPAN_S`]
    /// (a quick lock at a signal figure about [`MIN_SNR`], whose passes
    /// cross it to and fro). The timing now judged their peaks with the
    /// watch's, so the beats run on with no hole and no break (Norm 88 on
    /// #2696, 16 dB). Refused later, after the timing judged them, they
    /// stay a hole as ever. None where nothing is filled.
    pub(super) fn refused_to_fill(
        &self,
        quick: bool,
        from: f64,
        to: f64,
        beat: f64,
    ) -> Option<f64> {
        let last = self.beats.last()?;
        let judged_from = self.heard_cuts().look_back_from(to).max(0.0) + measure::SHORT_SPAN_S;
        let fill = !quick
            && self.quiet_passes > 0
            && !self.by_timing.last().is_some_and(|s| s.1 >= last.time)
            && self.settled_to < judged_from;
        let held_from = self.buf0 as f64 / self.fs + 0.25;
        fill.then(|| from.min((last.time + 0.5 * beat).max(held_from)))
    }

    /// The beats from `from` to `to` found again with the template in the
    /// sound held `buf` (from [`Self::refused_to_fill`]), taken as the
    /// timing's ([`Self::take_heard`]).
    pub(super) fn take_found_again(
        &mut self,
        buf: &[f32],
        bph: u32,
        (from, to): (f64, f64),
    ) -> bool {
        let Some(t) = &self.template else {
            return false;
        };
        let fs = self.fs;
        let first = (((from - 0.25) * fs).floor().max(0.0) as u64).max(self.buf0);
        let x = &buf[(first - self.buf0) as usize..];
        let off = first as f64 / fs;
        let env = envelope(x, fs, &self.cfg.analysis.envelope);
        let found = t.detect_after_at(&env, fs, bph, None, off).0;
        self.take_heard(x, &env, &found, off, (from, to), (bph, true))
    }
}
