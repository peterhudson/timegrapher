//! Passes refused under the signal figure before the timing could judge
//! a whole [`measure::SHORT_SPAN_S`], filled in once it hears the watch
//! (Norm 88 on #2696).

use super::*;

/// How far off a whole number of beats a beat may lie and still run on
/// the count: a quarter of a beat. Further off, the watch's phase moved
/// across a hole, so [`LiveAnalyzer::take_heard`] makes a jump there and
/// [`LiveAnalyzer::window_fill`] does not fill.
pub(super) const ON_COUNT_BEATS: f64 = 0.25;

impl LiveAnalyzer {
    /// Where a pass takes its beats from, before its own span `from` to
    /// `to`, to fill the passes refused since the last beat settled: only
    /// for beats a lock by the signal figure settled, and only where those
    /// passes were refused
    /// before the timing could judge a whole [`measure::SHORT_SPAN_S`]
    /// (a quick lock at a signal figure about [`MIN_SNR`], whose passes
    /// cross it to and fro). Heard by the timing alone, it
    /// judged their peaks with the watch's, and they are found again in
    /// the sound held; heard by the signal figure, its window heard them,
    /// and they are taken from it. So the beats run on with no hole and no
    /// break (Norm 88 on #2696, 16 dB). Refused later, after the timing
    /// judged them, they stay a hole as ever. None where nothing is
    /// filled.
    pub(super) fn refused_to_fill(&self, from: f64, to: f64, beat: f64) -> Option<f64> {
        let last = self.beats.last()?;
        let judged_from = self.pass_cuts(to).look_back_from(to).max(0.0) + measure::SHORT_SPAN_S;
        let fill = self.quiet_passes > 0
            && !self.by_timing.last().is_some_and(|s| s.1 >= last.time)
            && self.settled_to < judged_from;
        let held_from = self.buf0 as f64 / self.fs + 0.25;
        fill.then(|| from.min((last.time + SAME_BEAT_BEATS * beat).max(held_from)))
    }

    /// Where a pass takes its window's beats from, `fill` (from
    /// [`Self::refused_to_fill`]) or its own span's start `from`: the fill
    /// only where the window's first beat in it runs on from the last beat
    /// settled, within [`FILLED_GAP_BEATS`] and on the count. A window
    /// reaching back over silence finds no watch there, so its first beat
    /// in the fill is a peak of nothing, and the pass takes its own span as
    /// before (a watch heard again after a dropout).
    pub(super) fn window_fill(
        &self,
        fill: Option<f64>,
        local: &[Beat],
        (off, from, to): (f64, f64, f64),
        beat: f64,
    ) -> f64 {
        let Some(fill) = fill.map(|f| f.max(off + 0.25)).filter(|&f| f < from) else {
            return from;
        };
        let last = self.beats.last();
        let runs_on = beats::anchor_of(local, off, fill, to, last, beat).is_none_or(|i| {
            let t = local[i].time + off;
            let (_, count_off) = beats::count_on(t, last, beat);
            last.is_none_or(|l| t - l.time <= FILLED_GAP_BEATS * beat)
                && count_off.abs() <= ON_COUNT_BEATS
        });
        if runs_on {
            fill
        } else {
            from
        }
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
        let found = t
            .read_for(self.cfg.analysis.amplitude.escapement)
            .detect_after_at(&env, fs, bph, None, off)
            .0;
        let taken = self.take_heard(x, &env, &found, (off, None), (from, to), (bph, true));
        if taken {
            self.taken_late.push((from, to));
        }
        taken
    }

    /// Whether a reading ending at `end_s` reaches into beats taken only
    /// after it, a lock by the timing's or refused passes filled: live as
    /// it came had none of them then, so stopped gives no figures there
    /// either (Norm 88 on #2696).
    pub(super) fn taken_after(&self, end_s: f64) -> bool {
        self.taken_late
            .iter()
            .any(|&(from, at)| from < end_s && at > end_s)
    }
}
