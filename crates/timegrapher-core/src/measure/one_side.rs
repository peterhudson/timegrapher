//! One side of a watch heard alone (#4355).

use super::skipped_places::one_sided;
use crate::beats::Beat;

/// Whether the beats of `beats` from `from_s` on, read at `bph`, are one
/// side's of a watch alone: the good ones are [`one_sided`], and those of
/// the side that holds most of them last a piece
/// ([`crate::timing::MIN_PIECE_S`]), fill half its places or more and come
/// regularly, by the test every run of beats takes ([`super::regular_run`]).
/// So the sounds of an empty stand, one-sided by chance, are not a side.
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
        && 2 * own.len() as i64 >= places
        && super::regular_run(crate::timing::fit(&own, bph / 2).as_ref(), bph)
}
