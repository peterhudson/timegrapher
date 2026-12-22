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
/// The standard rates in small ratios are 1:2, 2:3, 3:4, 4:5 and 5:6
/// (18,000 to 21,600), so every pair of them repeats within 5
/// oscillations of one side.
pub const LONGEST_CYCLE: i64 = 5;

/// The fewest beats, on average, each place in a cycle must hold for a
/// side to be judged: a side with fewer is not judged at that cycle.
pub const LEAST_BEATS_PER_PLACE: usize = 5;

/// The share of the best place's weight under which a place holds none
/// of a watch's beats: a place's weight is its count of good beats times
/// their median quality ([`Beat::quality`]). A watch's own beats fall at
/// every place alike, as many and as clear, and differ by sampling alone.
/// Where it beats at another rate, the places between hold none of its
/// beats, or noise found there instead: fewer good beats, of lower
/// quality, so the weight falls on both counts.
pub const PLACE_WEIGHT_SHARE: f64 = 0.35;

/// How far, in standard deviations, a place's count of good beats must
/// fall short of the fullest place's for its shortfall to be more than
/// chance: the difference of two counts, whose spread is at most the
/// square root of their sum. A watch at the rate read at loses beats to
/// noise at every place alike; a few beats per place differ by chance.
pub const SHORT_BY_SD: f64 = 2.5;

/// How many of a live lock's newest beats are asked whether they fall on
/// every place ([`holds_every_place`]), a little over 4 min at 28,800 bph:
/// at 2,000 no made-up watch at another rate was taken for one at the rate
/// read at, down to 60% of its beats found among noise, bar 19,800 at
/// 28,800, which is at any length (Norm 263 on #3553). The newest, since a
/// lock's first seconds can hold a stand's turn or a hand.
pub const LIVE_BEATS: usize = 2_000;

/// Whether the beats of `beats` from `from_s` on fall on only some of the
/// places of the beat rate they were found at: both sides skip a place at
/// some cycle of 2 to [`LONGEST_CYCLE`] oscillations, or one side skips
/// half the places of a cycle or more, and more than a sound once a
/// second beside a watch at the rate read at, as a clock on the bench,
/// could empty there: it falls at one place of a cycle of 2 to 5 on one
/// side, which at 14,400 bph is half a cycle of 2 and 2 of a cycle of 4
/// (Vernon 183 on #2904). A side
/// skips a place where that place
/// both weighs under [`PLACE_WEIGHT_SHARE`] of the heaviest place, and
/// holds fewer good beats ([`Beat::is_good`]) than the fullest place by
/// [`SHORT_BY_SD`] standard deviations or more (Norm 142 on #2904: no
/// false alarm on a watch at the rate read at, down to 6 dB). Each beat's
/// side and oscillation come from its number ([`Beat::index`]). A side is
/// judged at a cycle only where it holds [`LEAST_BEATS_PER_PLACE`] good
/// beats per place. `beats` are in time order. The one rule every
/// reader's verdict takes ([`super::no_watch_reason_of`]).
pub fn skips_places(beats: &[Beat], from_s: f64) -> bool {
    // In time order, so a live reading's look back is read alone.
    let beats = &beats[beats.partition_point(|b| b.time < from_s)..];
    let sides: [Vec<&Beat>; 2] = [0, 1].map(|side| {
        beats
            .iter()
            .filter(|b| b.is_good() && b.index.rem_euclid(2) == side)
            .collect()
    });
    let judged = sides.map(|side| {
        (2..=LONGEST_CYCLE)
            .filter_map(|c| skipped_at(&side, c).map(|n| (n, c)))
            .collect::<Vec<_>>()
    });
    let skips = |s: usize| judged[s].iter().any(|&(n, _)| n > 0);
    // A side alone where it skips half a cycle's places or more, and more
    // than a sound once a second could empty there (`ticks_in`): at
    // 14,400 bph such a sound, a clock's, empties one place of a cycle of
    // 2 on one side, half of it, and 2 of a cycle of 4.
    let ticks = |c: i64| ticks_in(beats, c);
    let alone = |s: usize| {
        judged[s]
            .iter()
            .any(|&(n, c)| 2 * n >= places(c) && n > ticks(c))
    };
    skips(0) && skips(1) || alone(0) || alone(1)
}

/// Whether the beats of `beats` from `from_s` on are known to fall on
/// every place of the beat rate they were found at: on both sides enough
/// good beats to judge every cycle ([`LEAST_BEATS_PER_PLACE`] per place
/// at [`LONGEST_CYCLE`]), and no place skipped ([`skips_places`]). Only
/// then is a fit at that rate the watch's own beats, whose rate is a
/// measurement (Norm 142 on #2904, #2918).
pub fn holds_every_place(beats: &[Beat], from_s: f64) -> bool {
    let from = &beats[beats.partition_point(|b| b.time < from_s)..];
    let least = LEAST_BEATS_PER_PLACE.saturating_mul(places(LONGEST_CYCLE));
    let enough = |side: i64| {
        from.iter()
            .filter(|b| b.is_good() && b.index.rem_euclid(2) == side)
            .count()
            >= least
    };
    enough(0) && enough(1) && !skips_places(beats, from_s)
}

/// How many places of a `cycle` of oscillations a sound once a second,
/// as a clock's, can empty on one side: the whole seconds the cycle lasts
/// where it lasts a whole number of them, to within a standard rate's
/// reach ([`crate::timing::in_standard_reach`]), so the sound falls at
/// the same places every cycle; none where it does not, and it moves
/// across them. The oscillation is read from the first and last of
/// `beats` and their numbers ([`Beat::index`]), 2 beats to one.
fn ticks_in(beats: &[Beat], cycle: i64) -> usize {
    let (Some(a), Some(b)) = (beats.first(), beats.last()) else {
        return 0;
    };
    let steps = b.index - a.index;
    if steps <= 0 {
        return 0;
    }
    let lasts_s = (b.time - a.time) / steps as f64 * 2.0 * cycle as f64;
    let whole = lasts_s.round();
    let rate = (whole / lasts_s - 1.0) * 86_400.0;
    if whole >= 1.0 && crate::timing::in_standard_reach(rate) {
        whole as usize
    } else {
        0
    }
}

/// The places in a cycle of `cycle` oscillations.
fn places(cycle: i64) -> usize {
    usize::try_from(cycle).unwrap_or(usize::MAX)
}

/// How many places of a `cycle` of oscillations one side's beats, `side`,
/// skip ([`skips_places`]); None where the side holds too few good beats
/// to be judged at it.
fn skipped_at(side: &[&Beat], cycle: i64) -> Option<usize> {
    if side.len() < LEAST_BEATS_PER_PLACE.saturating_mul(places(cycle)) {
        return None;
    }
    let at = |place: i64| {
        side.iter()
            .filter(move |b| b.index.div_euclid(2).rem_euclid(cycle) == place)
    };
    let held: Vec<(usize, f64)> = (0..cycle)
        .map(|place| {
            let median = crate::dsp::median_of(at(place).map(|b| f64::from(b.quality)));
            (at(place).count(), median.unwrap_or(0.0))
        })
        .collect();
    let weights: Vec<f64> = held.iter().map(|&(n, m)| n as f64 * m).collect();
    let best = weights.iter().copied().fold(0.0, f64::max);
    let most = held.iter().map(|h| h.0).max().unwrap_or(0) as f64;
    Some(
        held.iter()
            .zip(&weights)
            .filter(|&(&(n, _), &w)| {
                let n = n as f64;
                best > 0.0
                    && w < PLACE_WEIGHT_SHARE * best
                    && (most - n) >= SHORT_BY_SD * (most + n).sqrt()
            })
            .count(),
    )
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
    /// leaves places with no beat; with noise found at half of them
    /// instead, at half the beats' quality, the places are skipped all the
    /// same. A place a few beats short by chance is not.
    #[test]
    fn a_watch_at_another_rate_skips_places() {
        let on = |i: i64| matches!(i.rem_euclid(4), 1 | 2);
        let alone: Vec<Beat> = (0..480).filter(|&i| on(i)).map(|i| beat(i, 1.0)).collect();
        assert!(skips_places(&alone, 0.0));
        let noisy: Vec<Beat> = (0..480)
            .filter(|&i| on(i) || i.rem_euclid(8) == 0)
            .map(|i| beat(i, if on(i) { 1.4 } else { 0.7 }))
            .collect();
        assert!(skips_places(&noisy, 0.0));
        // 8 beats at one place of 4 to the others' 9 on each side, of
        // half the quality: short by chance, not skipped.
        let short: Vec<Beat> = (0..72)
            .filter(|&i: &i64| !(i.div_euclid(2).rem_euclid(4) == 3 && i >= 64))
            .map(|i| {
                beat(
                    i,
                    if i.div_euclid(2).rem_euclid(4) == 3 {
                        0.5
                    } else {
                        1.0
                    },
                )
            })
            .collect();
        assert!(!skips_places(&short, 0.0));
    }

    /// Beats on both sides over `per` cycles of `cycle` oscillations:
    /// every place's beats at quality 1, but at place 0 only the first
    /// `held` of its `per`, at `quality`.
    fn places(cycle: i64, per: i64, held: i64, quality: f32) -> Vec<Beat> {
        (0..2 * cycle * per)
            .filter(|i| i.div_euclid(2).rem_euclid(cycle) != 0 || i.div_euclid(2 * cycle) < held)
            .map(|i| {
                let off = i.div_euclid(2).rem_euclid(cycle) == 0;
                beat(i, if off { quality } else { 1.0 })
            })
            .collect()
    }

    /// The two lines, pinned from both sides at a cycle of 2: a place
    /// holding 20 good beats to the other's 40 is short by 2.58 standard
    /// deviations, past [`SHORT_BY_SD`]; at quality 0.68 it weighs 0.34 of
    /// the other, under [`PLACE_WEIGHT_SHARE`], and skips; at 0.72 it
    /// weighs 0.36 and does not. At quality 0.5, 20 beats skip, while 21,
    /// short by 2.43, do not (Vernon 183 on #2904).
    #[test]
    fn the_weight_and_the_shortfall_are_both_needed() {
        assert!(skips_places(&places(2, 40, 20, 0.68), 0.0));
        assert!(!skips_places(&places(2, 40, 20, 0.72), 0.0));
        assert!(skips_places(&places(2, 40, 20, 0.5), 0.0));
        assert!(!skips_places(&places(2, 40, 21, 0.5), 0.0));
    }

    /// Picks under [`crate::beats::JUMP_QUALITY`] are not a watch's beats:
    /// noise picked at every place a watch at another rate leaves empty,
    /// as many as its beats but at quality 0.1, leaves those places
    /// skipped (Vernon 183 on #2904).
    #[test]
    fn noise_under_a_good_beats_quality_holds_no_place() {
        let on = |i: i64| matches!(i.rem_euclid(4), 1 | 2);
        let noisy: Vec<Beat> = (0..480)
            .map(|i| beat(i, if on(i) { 1.0 } else { 0.1 }))
            .collect();
        assert!(skips_places(&noisy, 0.0));
    }

    /// A sound once a second beside a watch at the rate read at, as a
    /// clock on the bench (Vernon 183 on #2904): it falls on one side at
    /// one place of a cycle, so one side alone skips a place, which a
    /// watch at another rate never does: no place is skipped.
    #[test]
    fn one_side_alone_skips_no_place() {
        let one_side: Vec<Beat> = (0..480)
            .filter(|&i: &i64| i.rem_euclid(2) == 1 || i.div_euclid(2).rem_euclid(3) != 0)
            .map(|i| beat(i, 1.0))
            .collect();
        assert!(!skips_places(&one_side, 0.0));
    }

    /// A sound once a second empties at most the whole seconds a cycle
    /// lasts, where it lasts a whole number of them within a standard
    /// rate's reach (Vernon 183 on #2904): at 28,800 bph a cycle of 4 is
    /// 1 s and one of 2 is 0.5 s; at 14,400, 1 s and 2 s; at 18,000 a
    /// cycle of 5 is 2 s; a 14,400 watch 2,000 s/d off lasts no whole
    /// second (999 s/d off still does). So at 14,400 one side skipping half a cycle of 2 or 4,
    /// where such a sound falls, skips nothing; at 28,800 it does.
    #[test]
    fn a_sound_once_a_second_empties_only_its_own_places() {
        let at = |bph: f64, rate: f64| -> Vec<Beat> {
            let t = 3600.0 / bph / (1.0 + rate / 86_400.0);
            (0..480)
                .map(|i| Beat {
                    index: i,
                    time: i as f64 * t,
                    quality: 1.0,
                })
                .collect()
        };
        let ticks = |bph, rate, c| ticks_in(&at(bph, rate), c);
        assert_eq!((ticks(28_800.0, 0.0, 2), ticks(28_800.0, 0.0, 4)), (0, 1));
        assert_eq!((ticks(14_400.0, 0.0, 2), ticks(14_400.0, 0.0, 4)), (1, 2));
        assert_eq!((ticks(18_000.0, 0.0, 5), ticks(18_000.0, 0.0, 4)), (2, 0));
        assert_eq!(ticks(14_400.0, 999.0, 2), 1);
        assert_eq!(ticks(14_400.0, 2_000.0, 2), 0);
        assert_eq!(ticks_in(&[], 2), 0);
        let half_of_two = |bph: f64| -> Vec<Beat> {
            at(bph, 0.0)
                .into_iter()
                .filter(|b| b.index.rem_euclid(2) == 1 || b.index.div_euclid(2).rem_euclid(2) != 0)
                .collect()
        };
        assert!(!skips_places(&half_of_two(14_400.0), 0.0));
        assert!(skips_places(&half_of_two(28_800.0), 0.0));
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
        // A watch at the rate read at for 125 s, then one at another rate
        // for 20 s: judged from the start, the watch's own beats hold
        // every place; from the change, they skip.
        let mut late: Vec<Beat> = (0..1000).map(|i| beat(i, 1.0)).collect();
        late.extend(
            (1000..1160)
                .filter(|i| matches!(i % 4, 1 | 2))
                .map(|i| beat(i, 1.0)),
        );
        assert!(!skips_places(&late, 0.0));
        assert!(skips_places(&late, 1000.0 * 0.125));
        let few: Vec<Beat> = (0..36)
            .filter(|i| i % 4 == 1)
            .map(|i| beat(i, 1.0))
            .collect();
        assert!(!skips_places(&few, 0.0));
    }
}
