//! Whether a regular beat found at the beat rate read at is a watch
//! beating at another rate (#2656, #2843), split from `measure` by
//! concern.
//!
//! A 21,600 bph watch read at 28,800 beats 3 times in the time of 4 of
//! the 28,800 grid's beats, so every fourth place on the grid holds one
//! of its beats exactly. Those beats are regular, and their fit reads the
//! watch's own rate, so the timing scatter alone hears a watch at
//! 28,800. On each side (Tick or Tock), though, the watch's beats come
//! back to the same places only every few oscillations, and the places
//! between hold none of its beats, or only noise. A watch beating at the
//! rate read at sounds alike at every oscillation.

use crate::beats::Beat;

/// The longest cycle looked for, in oscillations: 5, the 4:5 of two
/// standard rates (14,400 to 18,000, 17,280 to 21,600, 28,800 to 36,000).
/// The standard rates in small ratios are 1:2, 2:3, 3:4 and 4:5, so every
/// pair of them repeats within 5 oscillations of one side.
pub const LONGEST_CYCLE: i64 = 5;

/// The fewest beats, on average, each place in a cycle must hold for a
/// side to be judged: a side with fewer is not judged at that cycle.
pub const LEAST_BEATS_PER_PLACE: usize = 5;

/// The share of the best place's median beat quality
/// ([`Beat::quality`]) under which a place holds none of a watch's beats.
/// A watch's own beats keep the same quality at every oscillation: their
/// places differ by sampling alone. Noise found where the watch does not
/// beat matches the beat template at well under half a beat's quality.
pub const PLACE_QUALITY_SHARE: f64 = 0.5;

/// Whether the beats of `beats` from `from_s` on fall on only some of the
/// places of the beat rate they were found at: on either side, at some
/// cycle of 2 to [`LONGEST_CYCLE`] oscillations, the median quality of
/// the good beats ([`Beat::is_good`]) at one place of the cycle is under
/// [`PLACE_QUALITY_SHARE`] of the best place's, a place with no good beat
/// counting as quality 0. Each beat's side and oscillation come from its
/// number ([`Beat::index`]). A side is judged at a cycle only where it
/// holds [`LEAST_BEATS_PER_PLACE`] good beats per place. `beats` are in time order. The one rule every
/// reader's verdict takes ([`super::no_watch_reason_of`]).
pub fn skips_places(beats: &[Beat], from_s: f64) -> bool {
    // In time order, so a live reading's look back is read alone.
    let beats = &beats[beats.partition_point(|b| b.time < from_s)..];
    (0..2).any(|side| {
        let on_side: Vec<&Beat> = beats
            .iter()
            .filter(|b| b.is_good() && b.index.rem_euclid(2) == side)
            .collect();
        (2..=LONGEST_CYCLE).any(|cycle| skips_at(&on_side, cycle))
    })
}

/// Whether one side's beats, `side`, skip a place of a `cycle` of
/// oscillations ([`skips_places`]).
fn skips_at(side: &[&Beat], cycle: i64) -> bool {
    let places = usize::try_from(cycle).unwrap_or(usize::MAX);
    if side.len() < LEAST_BEATS_PER_PLACE.saturating_mul(places) {
        return false;
    }
    let medians: Vec<f64> = (0..cycle)
        .map(|place| {
            crate::dsp::median_of(
                side.iter()
                    .filter(|b| b.index.div_euclid(2).rem_euclid(cycle) == place)
                    .map(|b| f64::from(b.quality)),
            )
            .unwrap_or(0.0)
        })
        .collect();
    let best = medians.iter().copied().fold(0.0, f64::max);
    best > 0.0 && medians.iter().any(|&m| m < PLACE_QUALITY_SHARE * best)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A beat numbered `index` at the 28,800 grid's place, `quality`.
    fn beat(index: i64, quality: f32) -> Beat {
        Beat {
            index,
            time: index as f64 * 0.125,
            quality,
        }
    }

    /// Every beat of a watch at the rate read at, each place alike: no
    /// place is skipped, at any quality, nor with a third of the beats
    /// lost at random.
    #[test]
    fn a_watch_at_the_rate_read_at_skips_no_place() {
        let all: Vec<Beat> = (0..480).map(|i| beat(i, 1.0)).collect();
        assert!(!skips_places(&all, 0.0));
        // A third of the beats lost at random, as to noise.
        let mut x: u64 = 7;
        let some: Vec<Beat> = (0..480)
            .filter(|_| {
                x = x
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                !(x >> 33).is_multiple_of(3)
            })
            .map(|i| beat(i, 0.8))
            .collect();
        assert!(!skips_places(&some, 0.0));
    }

    /// A watch beating 3 times to the grid's 4 (21,600 read at 28,800)
    /// leaves places with no beat; with noise found there instead, at a
    /// third of the beats' quality, the places are skipped all the same.
    #[test]
    fn a_watch_at_another_rate_skips_places() {
        let on = |i: i64| matches!(i.rem_euclid(4), 1 | 2);
        let alone: Vec<Beat> = (0..480).filter(|&i| on(i)).map(|i| beat(i, 1.0)).collect();
        assert!(skips_places(&alone, 0.0));
        let noisy: Vec<Beat> = (0..480)
            .map(|i| beat(i, if on(i) { 1.5 } else { 0.5 }))
            .collect();
        assert!(skips_places(&noisy, 0.0));
    }

    /// The 4:5 ratio, a cycle of 5 oscillations, is looked for; beats
    /// before `from_s` are not judged; too few beats per place are not
    /// judged either.
    #[test]
    fn the_cycle_the_beats_and_the_start_are_as_given() {
        let five: Vec<Beat> = (0..600)
            .filter(|i: &i64| i.div_euclid(2).rem_euclid(5) < 2)
            .map(|i| beat(i, 1.0))
            .collect();
        assert!(skips_places(&five, 0.0));
        // A watch at the rate read at for 25 s, then one at another rate.
        let mut late: Vec<Beat> = (0..200).map(|i| beat(i, 1.0)).collect();
        late.extend((200..680).filter(|i| i % 4 == 1).map(|i| beat(i, 1.0)));
        assert!(!skips_places(&late, 0.0));
        assert!(skips_places(&late, 200.0 * 0.125));
        let few: Vec<Beat> = (0..36)
            .filter(|i| i % 4 == 1)
            .map(|i| beat(i, 1.0))
            .collect();
        assert!(!skips_places(&few, 0.0));
    }
}
