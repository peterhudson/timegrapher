//! Where a watch being listened to last kept time (#4738). Beats that make
//! runs are not always a watch's: once it has stopped, a click every
//! millisecond over a quiet floor, as a USB microphone makes, gives listening
//! a peak near every beat due, and a stopped watch's test went on. And where
//! louder sound since may hide it (#4750): ten minutes of a fan or a vacuum
//! cleaner over a running watch ended its test as if it had stopped.

use super::{RUN_BEATS, STOP_AFTER_S};
use crate::beats::{Beat, NO_WATCH_JITTER_FRACTION};
use crate::measure::{RATE_WINDOW_S, RATE_WINDOW_STEP_S};

/// How many times louder than while the watch was in time a sound may hide
/// it: its floor ([`crate::live::LiveAnalyzer::floors`]) over the median of
/// theirs. A real room is over it 0.6% of the time, and the least rise that
/// hid a watch for ten minutes was 1.3 times (Norm 268's ruling on #4750).
const LOUDER: f32 = 1.25;
/// The windows looked back over from the last in time: ten minutes heard.
const LOOK_BACK: usize = (STOP_AFTER_S / RATE_WINDOW_STEP_S) as usize;
/// The share of those the watch is in time in, from which beats out of time
/// after it are none of its own. One heard so well was in time in 84% or
/// more; one so deep in noise that it is then out of time for ten minutes,
/// though it runs, in 10% at most (#4750).
const HELD_SHARE: f64 = 0.5;
/// The timing scatter in a window, as a share of the beat, from which none of
/// its beats is in time: the one a verdict calls noise.
const OUT_OF_TIME_FRACTION: f64 = NO_WATCH_JITTER_FRACTION;

/// What the windows looked at so far hold: those every verdict on a watch is
/// judged in, 10 s long and one every 5 s.
#[derive(Debug, Clone, Default)]
pub(super) struct Looked {
    /// The last window a watch kept time in: None with no such window, as
    /// with a beat rate set wrong.
    in_time: Option<InTime>,
    /// The louder stretches passed before it ([`InTime::louder`]), each
    /// judged by the last window in time before it.
    passed: Vec<(f64, f64)>,
    /// The last beat in a window that holds beats enough to judge and no
    /// watch. A silence is no such window, nor one the watch comes back in.
    noise_s: f64,
    /// How far they have been looked through, audio seconds.
    to_s: f64,
}

/// The last window a watch kept time in.
#[derive(Debug, Clone)]
struct InTime {
    /// The step it ends at, and its last beat, audio seconds.
    n: u64,
    last_s: f64,
    /// The median floor of the windows in time in the ten minutes up to it.
    floor: f32,
    /// Whether they are [`HELD_SHARE`] of those ten minutes or more.
    held: bool,
}

impl Looked {
    /// Look on through the whole windows of `beats` (in time order), at
    /// `beat_s` seconds a beat, that end by `to_s`, the sound having the
    /// `floors` given.
    pub(super) fn on(&mut self, beats: &[Beat], beat_s: f64, to_s: f64, floors: &[f32]) {
        let step = |s: f64| (s / RATE_WINDOW_STEP_S) as u64;
        // The last in time of those looked at now.
        let mut newest: Option<(u64, f64)> = None;
        for n in step(self.to_s).max(1) + 1..=step(to_s) {
            let window = window(beats, n as f64 * RATE_WINDOW_STEP_S);
            if !judged(window) {
                continue;
            }
            let Some(last_s) = in_time(window, beat_s) else {
                self.noise_s = window.last().map_or(self.noise_s, |b| b.time);
                continue;
            };
            let was = newest.map(|w| w.0).or(self.in_time.as_ref().map(|w| w.n));
            if was.is_some_and(|was| was + 1 < n) {
                if let Some(w) = newest {
                    self.in_time = Some(InTime::of(beats, beat_s, w, floors));
                }
                if let Some(w) = &self.in_time {
                    w.louder(
                        &floors[..floors.len().min(n as usize - 1)],
                        w.last_s,
                        &mut self.passed,
                    );
                }
            }
            newest = Some((n, last_s));
        }
        if let Some(w) = newest {
            self.in_time = Some(InTime::of(beats, beat_s, w, floors));
        }
        self.to_s = self.to_s.max(to_s);
    }

    /// The last beat in time, where the watch was held well up to it and
    /// noise has gone on for [`STOP_AFTER_S`] since, `counted_s` giving the
    /// sound that counts towards a stop between two times.
    pub(super) fn left(&self, counted_s: impl Fn(f64, f64) -> f64) -> Option<f64> {
        let last = self.in_time.as_ref().filter(|w| w.held)?.last_s;
        (counted_s(last, self.noise_s) >= STOP_AFTER_S).then_some(last)
    }

    /// The last beat in time.
    pub(super) fn last_s(&self) -> Option<f64> {
        self.in_time.as_ref().map(|w| w.last_s)
    }

    /// Each stretch whose sound may hide the watch: those passed, and those
    /// since the last window in time, or since the last beat heard,
    /// `last_s`, if sooner. None with nothing to compare with.
    pub(super) fn covered(&self, floors: &[f32], last_s: Option<f64>) -> Vec<(f64, f64)> {
        let Some(w) = &self.in_time else {
            return Vec::new();
        };
        // Noise can keep time in a window by chance, with no beats in a run.
        let since_s = last_s.map_or(w.end_s(), |l| l.min(w.end_s()));
        let passed = self.passed.iter().filter(|p| p.0 < since_s);
        let mut out = passed.map(|&(a, b)| (a, b.min(since_s))).collect();
        w.louder(floors, since_s, &mut out);
        out
    }
}

impl InTime {
    /// The window that ends at step `n`, its watch's last beat at `last_s`.
    fn of(beats: &[Beat], beat_s: f64, (n, last_s): (u64, f64), floors: &[f32]) -> InTime {
        let steps = floors.iter().enumerate().take(n as usize - 1).rev();
        let heard = steps.filter(|f| !f.1.is_nan()).take(LOOK_BACK);
        let mut held: Vec<f32> = heard
            .filter(|(i, _)| {
                let window = window(beats, (i + 2) as f64 * RATE_WINDOW_STEP_S);
                judged(window) && in_time(window, beat_s).is_some()
            })
            .map(|(_, &floor)| floor)
            .collect();
        InTime {
            n,
            last_s,
            held: held.len() as f64 >= HELD_SHARE * LOOK_BACK as f64,
            floor: crate::dsp::median_f32(&mut held),
        }
    }

    fn end_s(&self) -> f64 {
        self.n as f64 * RATE_WINDOW_STEP_S
    }

    /// Add to `out` each stretch from `since_s` on whose sound may hide the
    /// watch: over [`LOUDER`] times the floor it was in time over.
    fn louder(&self, floors: &[f32], since_s: f64, out: &mut Vec<(f64, f64)>) {
        if self.floor.is_nan() || self.floor <= 0.0 {
            return;
        }
        let since = ((since_s / RATE_WINDOW_STEP_S) as usize).saturating_sub(1);
        let floors = floors.iter().enumerate().skip(since);
        for (i, _) in floors.filter(|f| *f.1 > LOUDER * self.floor) {
            let from = i as f64 * RATE_WINDOW_STEP_S;
            let (from, to) = (from.max(since_s), from + RATE_WINDOW_S);
            match out.last_mut().filter(|l| l.1 >= from) {
                Some(l) => l.1 = to.max(l.1),
                None => out.push((from, to)),
            }
        }
    }
}

/// The beats of the window that ends at `end_s`.
fn window(beats: &[Beat], end_s: f64) -> &[Beat] {
    let at = |s: f64| beats.partition_point(|b| b.time < s);
    &beats[at(end_s - RATE_WINDOW_S)..at(end_s)]
}

/// Whether a window's `beats` are enough to judge.
fn judged(beats: &[Beat]) -> bool {
    beats.iter().filter(|b| b.is_good()).count() >= RUN_BEATS
}

/// The last beat of the watch heard in one window's `beats`: the last its
/// fit keeps, where they scatter about it by less than
/// [`OUT_OF_TIME_FRACTION`], or the last of its last run where no fit can
/// say, as with one side heard alone. None where no watch is heard.
fn in_time(beats: &[Beat], beat_s: f64) -> Option<f64> {
    let bph = (3600.0 / beat_s).round() as u32;
    let Some(fit) = crate::timing::fit(beats, bph) else {
        return super::heard(beats, beat_s).last_s;
    };
    let kept = crate::timing::fit_keeps(beats)?;
    let last = kept.iter().rposition(|&k| k)?;
    (fit.jitter_us * 1e-6 < OUT_OF_TIME_FRACTION * beat_s).then(|| beats[last].time)
}

#[cfg(test)]
#[path = "in_time_tests.rs"]
mod tests;
