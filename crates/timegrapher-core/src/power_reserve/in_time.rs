//! Where a watch being listened to last kept time (#4738). Beats that make
//! runs are not always a watch's: once it has stopped, a click every
//! millisecond over a quiet floor, as a USB microphone makes, gives listening
//! a peak near every beat due, and a stopped watch's test went on.

use super::{RUN_BEATS, STOP_AFTER_S};
use crate::beats::{Beat, NO_WATCH_JITTER_FRACTION};
use crate::measure::{RATE_WINDOW_S, RATE_WINDOW_STEP_S};

/// Seconds of sound listened to with runs of beats and none in time that end
/// a test: they are noise. A watch still heard under talk, knocks or noise
/// was out of time for 155 s at most (Norm 268 on #4738).
pub(super) const OUT_OF_TIME_S: f64 = STOP_AFTER_S;
/// The timing scatter in a window, as a share of the beat, from which none of
/// its beats is in time: the one a verdict calls noise.
const OUT_OF_TIME_FRACTION: f64 = NO_WATCH_JITTER_FRACTION;

/// The last beat a watch keeps time with in `beats` (in time order), at
/// `beat_s` seconds a beat, looking back from `to_s` over the whole windows
/// that end after `after_s`: None with no such beat in them, as with a beat
/// rate set wrong. The windows are those every verdict on a watch is judged
/// in, 10 s long and one every 5 s.
pub(super) fn last_in_time(beats: &[Beat], beat_s: f64, after_s: f64, to_s: f64) -> Option<f64> {
    let ends = (2..=(to_s / RATE_WINDOW_STEP_S) as u64).rev();
    ends.map(|n| n as f64 * RATE_WINDOW_STEP_S)
        .take_while(|&end| end > after_s)
        .find_map(|end| {
            let at = |s: f64| beats.partition_point(|b| b.time < s);
            in_time(&beats[at(end - RATE_WINDOW_S)..at(end)], beat_s)
        })
}

/// The last beat of the watch heard in one window's `beats`: the last its
/// fit keeps, where they scatter about it by less than
/// [`OUT_OF_TIME_FRACTION`], or the last of its last run where no fit can
/// say, as with one side heard alone. None where no watch is heard.
fn in_time(beats: &[Beat], beat_s: f64) -> Option<f64> {
    if beats.iter().filter(|b| b.is_good()).count() < RUN_BEATS {
        return None;
    }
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
