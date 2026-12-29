//! Where a watch being listened to last kept time (#4738). Beats that make
//! runs are not always a watch's: once it has stopped, a click every
//! millisecond over a quiet floor, as a USB microphone makes, gives listening
//! a peak near every beat due, and a stopped watch's test went on.

use super::{RUN_BEATS, STOP_AFTER_S};
use crate::beats::{Beat, NO_WATCH_JITTER_FRACTION};
use crate::measure::{RATE_WINDOW_S, RATE_WINDOW_STEP_S};

/// Seconds of sound listened to with runs of beats and none in time that end
/// a test: they are noise. A watch still heard under talk, knocks or noise
/// was out of time for 240 s at most (#4738).
pub(super) const OUT_OF_TIME_S: f64 = STOP_AFTER_S;
/// The timing scatter in a window, as a share of the beat, from which none of
/// its beats is in time: the one a verdict calls noise.
const OUT_OF_TIME_FRACTION: f64 = NO_WATCH_JITTER_FRACTION;

/// What the windows looked at so far hold: those every verdict on a watch is
/// judged in, 10 s long and one every 5 s.
#[derive(Debug, Clone, Default)]
pub(super) struct Looked {
    /// The last beat a watch kept time with: None with no such beat, as with
    /// a beat rate set wrong.
    in_time_s: Option<f64>,
    /// The last beat in a window that holds beats enough to judge and no
    /// watch. A silence is no such window, nor one the watch comes back in.
    noise_s: f64,
    /// How far they have been looked through, audio seconds.
    to_s: f64,
}

impl Looked {
    /// Look on through the whole windows of `beats` (in time order), at
    /// `beat_s` seconds a beat, that end by `to_s`, the newest first.
    pub(super) fn on(&mut self, beats: &[Beat], beat_s: f64, to_s: f64) {
        let mut noise_s = None;
        for n in (2..=(to_s / RATE_WINDOW_STEP_S) as u64).rev() {
            let end = n as f64 * RATE_WINDOW_STEP_S;
            if end <= self.to_s {
                break;
            }
            let at = |s: f64| beats.partition_point(|b| b.time < s);
            let window = &beats[at(end - RATE_WINDOW_S)..at(end)];
            if window.iter().filter(|b| b.is_good()).count() < RUN_BEATS {
                continue;
            }
            if let Some(t) = in_time(window, beat_s) {
                self.in_time_s = Some(t);
                break;
            }
            noise_s = noise_s.or(window.last().map(|b| b.time));
        }
        self.noise_s = noise_s.unwrap_or(self.noise_s);
        self.to_s = to_s;
    }

    /// The last beat in time, where noise has gone on for [`OUT_OF_TIME_S`]
    /// since, `listened_s` giving the sound listened to between two times.
    pub(super) fn left(&self, listened_s: impl Fn(f64, f64) -> f64) -> Option<f64> {
        (self.in_time_s).filter(|&t| listened_s(t, self.noise_s) >= OUT_OF_TIME_S)
    }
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
