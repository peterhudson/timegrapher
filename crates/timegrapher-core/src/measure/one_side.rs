//! One side of a watch heard alone (#4355).

use super::skipped_places::one_sided;
use crate::beats::Beat;

/// Whether the beats of `beats` from `from_s` on, read at `bph`, are one
/// side's of a watch alone: the good ones are [`one_sided`], and those of
/// the side that holds most of them last a piece
/// ([`crate::timing::MIN_PIECE_S`]), fill two thirds of its places or more and
/// come regularly, by the test every run of beats takes
/// ([`crate::beats::NO_WATCH_JITTER_FRACTION`]). So the sounds of an empty stand, one-sided by
/// chance, are not a side, nor is something heard once in two oscillations
/// (the limit is a maths ruling on #4355).
///
/// Each beat of one side is numbered as a beat of a watch at half the rate,
/// so the one fit ([`crate::timing::fit`]), which needs both sides, reads
/// them. `beats` are in time order.
pub(crate) fn heard(beats: &[Beat], from_s: f64, bph: u32) -> bool {
    let beats = &beats[beats.partition_point(|b| b.time < from_s)..];
    let good: Vec<Beat> = beats.iter().filter(|b| b.is_good()).copied().collect();
    if !one_sided(&good) {
        return false;
    }
    let even = good.iter().filter(|b| b.index % 2 == 0).count();
    let side = i64::from(2 * even < good.len());
    comes(&good, side, bph, crate::beats::NO_WATCH_JITTER_FRACTION)
}

/// The length, in seconds, of the pieces [`both_heard`] judges. With 12 and
/// 15 s, noise on one side of a dying watch passed once each (Norm 263 on
/// #4424).
const PIECE_S: f64 = 20.0;

/// How long after one piece the next starts, seconds ([`both_heard`]).
const PIECE_STEP_S: f64 = 10.0;

/// Whether each side of a watch is heard, read at `bph`: in one piece of
/// [`PIECE_S`] of `beats`, one starting every [`PIECE_STEP_S`] from `from_s`
/// on, each side alone comes as [`heard`] asks of one, but scatters under
/// [`crate::beats::NOISE_DOUBT_FRACTION`] of a beat. The beats found in noise,
/// in the places of a silent side, mostly scatter by 1 to 3%, so under the 2%
/// of [`heard`] such noise could pass (Norm 263 on #4473).
/// The newest piece is judged before it is full. `judged` counts the full
/// pieces, which are not judged again as beats come in. `beats` are in time
/// order.
pub(crate) fn both_heard(beats: &[Beat], from_s: f64, bph: u32, judged: &mut u32) -> bool {
    let Some(last) = beats.last() else {
        return false;
    };
    loop {
        let start = from_s + f64::from(*judged) * PIECE_STEP_S;
        if last.time < start + crate::timing::MIN_PIECE_S {
            return false;
        }
        let at = |t: f64| beats.partition_point(|b| b.time < t);
        let piece = &beats[at(start)..at(start + PIECE_S)];
        let good: Vec<Beat> = piece.iter().filter(|b| b.is_good()).copied().collect();
        if (0..2).all(|side| comes(&good, side, bph, crate::beats::NOISE_DOUBT_FRACTION)) {
            return true;
        }
        if last.time < start + PIECE_S {
            return false;
        }
        *judged += 1;
    }
}

/// Whether those of the `good` beats on `side` (0 or 1) are a watch's, by
/// [`heard`]'s test of one side: their timing scatter is under `limit`, as a
/// share of a beat.
fn comes(good: &[Beat], side: i64, bph: u32, limit: f64) -> bool {
    let own: Vec<Beat> = (good.iter())
        .filter(|b| b.index.rem_euclid(2) == side)
        .map(|b| Beat {
            index: b.index.div_euclid(2),
            ..*b
        })
        .collect();
    let [first, .., last] = &own[..] else {
        return false;
    };
    let places = last.index - first.index + 1;
    crate::timing::spans_piece(first, last)
        && 3 * own.len() as i64 >= 2 * places
        && crate::timing::fit(&own, bph / 2)
            .and_then(|f| crate::beats::timing_scatter_fraction(Some(f.jitter_us), bph))
            .is_some_and(|scatter| scatter < limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 20 s at 28,800: the beats numbered as `of` keeps them, each off its
    /// time by what it gives, in beats.
    fn beats(of: impl Fn(i64) -> Option<f64>) -> Vec<Beat> {
        let beat = |i: i64| {
            of(i).map(|off| Beat {
                index: i,
                time: (i as f64 + off) * 0.125,
                quality: 5.0,
            })
        };
        (0..160).filter_map(beat).collect()
    }

    /// Any number from -0.5 to 0.5, no two beats alike.
    fn anywhere(i: i64) -> f64 {
        (i * 61 % 97) as f64 / 97.0 - 0.5
    }

    /// Either side alone is heard, with noise in a few of the other's
    /// places too, and with a quarter of its own beats missing.
    #[test]
    fn a_side_alone_is_heard() {
        for side in [0, 1] {
            let own = |i: i64| i.rem_euclid(2) == side;
            assert!(heard(&beats(|i| own(i).then_some(0.0)), 0.0, 28_800));
            let noisy = |i: i64| match own(i) {
                true => (i % 8 != side).then_some(0.0),
                false => (i % 14 == 1 - side).then(|| 0.4 * anywhere(i)),
            };
            assert!(heard(&beats(noisy), 0.0, 28_800));
        }
    }

    /// Both sides are heard once each has come for 10 s, however long noise
    /// filled one before; not with noise there still, nor after 5 s.
    #[test]
    fn both_sides_are_heard_once_each_comes() {
        let run = |back: i64, to: i64| -> Vec<Beat> {
            let off = |i: i64| match i % 2 == 1 && i < back {
                true => anywhere(i),
                false => 0.0,
            };
            let beat = |i: i64| Beat {
                index: i,
                time: (i as f64 + off(i)) * 0.125,
                quality: 5.0,
            };
            (0..to).map(beat).collect()
        };
        let both = |beats: &[Beat]| both_heard(beats, 0.0, 28_800, &mut 0);
        assert!(both(&run(0, 90)));
        assert!(!both(&run(0, 76)), "under 10 s");
        assert!(both(&run(4_800, 5_120)));
        assert!(!both(&run(4_800, 4_840)), "a side back for 5 s");
        assert!(!both(&run(4_800, 4_800)), "noise on one side");
        // Asked as the beats come in, each full piece is judged once.
        let (beats, mut judged) = (run(4_800, 4_800), 0);
        for to in (80..=4_800).step_by(80) {
            assert!(!both_heard(&beats[..to], 0.0, 28_800, &mut judged));
        }
        assert_eq!(judged, 58);
    }

    /// A clock ticking once a second, read at 14,400: every fourth place,
    /// with a few stray beats.
    #[test]
    fn a_clock_ticking_once_a_second_is_not_a_side_alone() {
        let ticks = |i: i64| (i % 4 == 0 || i % 30 == 2).then_some(0.0);
        let mut beats = beats(ticks);
        beats.iter_mut().for_each(|b| b.time *= 2.0);
        assert!(!heard(&beats, 0.0, 14_400));
    }

    /// Both sides, a side for under 10 s, a side with most of its beats
    /// missing, and sounds at any time are not one side heard.
    #[test]
    fn nothing_else_is_a_side_alone() {
        let even = |i: i64| i % 2 == 0;
        let not = |of: &dyn Fn(i64) -> Option<f64>, from_s| {
            assert!(!heard(&beats(of), from_s, 28_800));
        };
        not(&|_| Some(0.0), 0.0);
        not(&|i| even(i).then_some(0.0), 11.0);
        not(&|i| (i % 6 == 0).then_some(0.0), 0.0);
        not(&|i| even(i).then(|| anywhere(i)), 0.0);
        not(&|_| None, 0.0);
    }
}
