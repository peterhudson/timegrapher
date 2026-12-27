use super::super::heard;
use super::*;
use crate::beats::JUMP_QUALITY;

const STEP: f64 = 0.125;
/// A beat the reader heard but took for another sound
/// ([`Beat::is_tracked`]).
const NOT_GOOD: f32 = f32::from_bits(JUMP_QUALITY.to_bits() - 1);

/// A watch `gain` fast with 6 ms of beat error, its beats from `from` to
/// `to` (counted from 0), all of quality `quality`.
fn watch(from: i64, to: i64, gain: f64, quality: f32) -> Vec<Beat> {
    let time = |k: i64| k as f64 * STEP * (1.0 - gain) + 0.003 * (k % 2) as f64;
    let beat = |index| Beat {
        index,
        time: time(index),
        quality,
    };
    (from..to).map(beat).collect()
}

/// `beats` moved by `by` seconds.
fn moved(beats: Vec<Beat>, by: f64) -> Vec<Beat> {
    let on = |b: Beat| Beat {
        time: b.time + by,
        ..b
    };
    beats.into_iter().map(on).collect()
}

/// `beats` each moved by up to `most_s` either way, a fixed pseudo-random
/// amount.
fn scattered(beats: Vec<Beat>, most_s: f64) -> Vec<Beat> {
    let by = |k: i64| {
        let x = (k as f64 * 12.9898).sin() * 43_758.545_3;
        (x - x.floor() - 0.5) * 2.0 * most_s
    };
    let on = |b: Beat| Beat {
        time: b.time + by(b.index),
        ..b
    };
    beats.into_iter().map(on).collect()
}

/// How many stops on the way are listed of a watch `gain` fast heard for
/// 60 s, then `gap` for 40 s, then heard again `late_s` out of step.
fn stops(gain: f64, gap: Vec<Beat>, late_s: f64) -> usize {
    let mut b = watch(0, 480, gain, 1.0);
    b.extend(gap);
    b.extend(moved(watch(800, 1200, gain, 1.0), late_s));
    heard(&b, STEP).pauses.len()
}

/// 40 s with no good beat but half of the watch's found, six in a row and
/// then six missed or found 11.5 ms early, as the 65 h take has them near
/// its end, is no stop, at its beat rate or 2,500 s/d off it. With three in
/// twelve found, too few keep step to say it ran (#4604).
#[test]
fn a_silence_the_watch_ran_on_through_is_no_stop() {
    for gain in [0.0, 2500.0 / 86_400.0, -2500.0 / 86_400.0] {
        let found = |of_12: i64, early: bool| {
            let gap = watch(480, 800, gain, NOT_GOOD).into_iter();
            let (on, off): (Vec<Beat>, Vec<Beat>) = gap.partition(|b| b.index % 12 < of_12);
            let mut all = on;
            if early {
                all.extend(moved(off, -0.0115));
            }
            all.sort_by(|a, b| a.time.total_cmp(&b.time));
            all
        };
        assert_eq!(
            stops(gain, found(6, false), 0.0),
            0,
            "{gain}: the rest missed"
        );
        assert_eq!(
            stops(gain, found(6, true), 0.0),
            0,
            "{gain}: the rest early"
        );
        assert_eq!(stops(gain, found(3, false), 0.0), 1, "{gain}: too few");
    }
}

/// A watch about to stop wanders off any straight line, each beat still in
/// step with the one before it: the Day-Date's last hour had eight silences
/// so, each called a stop.
#[test]
fn a_wandering_watch_that_ticks_on_has_not_stopped() {
    let wave = |b: Beat| Beat {
        time: b.time + 0.030 * (b.time / 12.0 * std::f64::consts::TAU).sin(),
        ..b
    };
    let gap = watch(480, 800, 0.0, NOT_GOOD).into_iter().map(wave);
    assert_eq!(stops(0.0, scattered(gap.collect(), 0.0005), 0.0), 0);
}

/// A watch that stopped is said to have, wherever in the beat it starts
/// again: its silence empty, or with noise found in every beat's place, as
/// far off it as the reader looks.
#[test]
fn a_watch_that_stopped_and_came_back_is_a_stop() {
    for late_ms in (0..125).step_by(5) {
        let late_s = f64::from(late_ms) * 1e-3;
        assert_eq!(stops(0.0, vec![], late_s), 1, "{late_ms} ms");
        let noise = scattered(watch(480, 800, 0.0, NOT_GOOD), 0.0125);
        assert_eq!(stops(0.0, noise, late_s), 1, "{late_ms} ms, in noise");
    }
}

/// A watch the reader lost for a while and then stopped did stop, though it
/// starts again in step: every 30 s of the silence is asked, not the whole.
#[test]
fn a_stop_after_a_stretch_not_heard_well_is_a_stop() {
    let ran_s = |s: f64| watch(480, 480 + (s / STEP) as i64, 0.0, NOT_GOOD);
    assert_eq!(stops(0.0, ran_s(12.0), 0.0), 1, "28 s with none");
    assert_eq!(stops(0.0, ran_s(25.0), 0.0), 0, "15 s with none");
}

/// The watch's own beat is read after a silence as well as before it: eight
/// good matches 8% off the beat between two silences don't make the second a
/// stop.
#[test]
fn a_silence_after_a_few_beats_found_elsewhere_is_no_stop() {
    let elsewhere = (800..808).map(|index| Beat {
        index,
        time: 100.0 + (index - 800) as f64 * STEP * 0.92,
        quality: 1.0,
    });
    let mut b = watch(0, 480, 0.0, 1.0);
    b.extend(watch(480, 800, 0.0, NOT_GOOD));
    b.extend(elsewhere);
    b.extend(watch(808, 1128, 0.0, NOT_GOOD));
    b.extend(watch(1128, 1500, 0.0, 1.0));
    assert_eq!(heard(&b, STEP).pauses.len(), 0);
}

/// Poor matches aren't the watch, though they come in step.
#[test]
fn poor_matches_in_a_silence_leave_it_a_stop() {
    assert_eq!(stops(0.0, watch(480, 800, 0.0, 0.3), 0.0), 1);
}
