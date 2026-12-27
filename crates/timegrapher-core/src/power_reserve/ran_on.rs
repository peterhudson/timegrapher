//! Whether the watch ran on through a silence in its run (Norm 268 on
//! #4604). A file is read with the sound the watch made at its start, and
//! for a beat that keeps to a straight line. Near the end of a long run its
//! sound has changed and its rate wanders, and the reader may call no beat
//! good for half a minute with the watch still ticking. That is no stop.

use super::{Pause, PAUSE_S};
use crate::beats::{Beat, BEAT_WINDOW_S};

/// Seconds of good beats read either side of a silence for the watch's own
/// beat.
const BESIDE_S: f64 = 30.0;
/// The least share of the beats due in a silence, in every [`PAUSE_S`] of it,
/// that are found in step for the watch to have run on. A stopped watch
/// leaves few: most beats due aren't found at all, and noise found in their
/// place keeps no step.
const IN_STEP_SHARE: f64 = 0.25;

/// Whether the watch ran on through the silence `p` in its `beats` (in time
/// order), `beat_s` seconds apart as set: whether [`IN_STEP_SHARE`] of the
/// beats due in it were heard ([`Beat::is_tracked`]), good or not, each two
/// of the watch's own beats after another, to within [`BEAT_WINDOW_S`].
/// Two, as a side is in step with itself whatever the beat error.
pub(super) fn ran_on(beats: &[Beat], p: &Pause, beat_s: f64) -> bool {
    let at = |s: f64| beats.partition_point(|b| b.time < s);
    let (from, to) = (at(p.from_s), at(p.to_s));
    let beside = [
        &beats[at(p.from_s - BESIDE_S)..=from],
        &beats[to..at(p.to_s + BESIDE_S)],
    ];
    let Some(own_s) = own_beat_s(beside, beat_s) else {
        return false;
    };
    let heard: Vec<f64> = (beats[from..=to].iter())
        .filter(|b| b.is_tracked())
        .map(|b| b.time)
        .collect();
    let follows = |t: f64| {
        let due = t - 2.0 * own_s;
        let next = heard.partition_point(|&h| h <= due - BEAT_WINDOW_S);
        heard[next] < due + BEAT_WINDOW_S
    };
    let mut in_step = vec![p.from_s];
    in_step.extend(heard.iter().copied().filter(|&t| follows(t)));
    in_step.push(p.to_s);
    let least = (IN_STEP_SHARE * PAUSE_S / own_s).ceil() as usize;
    in_step.len() > least && (in_step.windows(least + 1)).all(|w| w[least] - w[0] < PAUSE_S)
}

/// The watch's own beat, seconds, from the good beats of the stretches
/// `beside` a silence: half the median step from one to the next of its
/// side, which neither its beat error nor a few beats found elsewhere move.
/// None with no such step.
fn own_beat_s(beside: [&[Beat]; 2], beat_s: f64) -> Option<f64> {
    let steps = beside.into_iter().flat_map(|beats| {
        let good: Vec<f64> = (beats.iter().filter(|b| b.is_good()))
            .map(|b| b.time)
            .collect();
        let step = |n: usize| (n..good.len()).map(move |i| (i, i - n));
        let pairs: Vec<(usize, usize)> = step(1).chain(step(2)).collect();
        (pairs.into_iter()).map(move |(b, a)| (good[b] - good[a]) / 2.0)
    });
    crate::dsp::median_of(steps.filter(|s| (s / beat_s - 1.0).abs() < 0.1))
}

#[cfg(test)]
#[path = "ran_on_tests.rs"]
mod tests;
