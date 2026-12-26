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
use std::collections::BTreeMap;

/// The longest cycle, in oscillations, in which one place skipped on both
/// sides is enough: 5, the 4:5 of two standard rates (14,400 to 18,000,
/// 17,280 to 21,600, 28,800 to 36,000). The standard rates in small ratios
/// are 1:2, 2:3, 3:4, 4:5 and 5:6 (18,000 to 21,600), and repeat within 5
/// oscillations of one side. A watch read at 25,200 takes 7
/// ([`LONGEST_HALF_SKIPPED`]). Some pairs take more and are not found
/// here: read at 19,800, a watch at 28,800 takes 11 ([`two_thirds`]).
pub const LONGEST_CYCLE: i64 = 5;

/// The longest cycle looked for, in oscillations, where one side skips
/// half its places or more: 7. Read at 25,200 bph, a watch at 14,400,
/// 18,000, 21,600, 28,800 or 36,000 falls on the grid once every 7 of the
/// grid's beats, so each side holds one place of 7 (#4335). Up to
/// [`LONGEST_CYCLE`] a single place skipped on both sides is enough; past
/// it that would also take in a 25,200 watch beside a sound once a
/// second, 7 of its beats, which falls at one place of 7 on each side.
pub const LONGEST_HALF_SKIPPED: i64 = 7;

/// The length, in seconds, of the pieces a longer run of beats is also
/// judged in ([`skips_places`]). The place a watch at another rate holds
/// is the one its beats happened to be found at. Over minutes a knock, or
/// the next chunk of a long take, moves them to another, and together
/// they fill every place (#4335). Within 30 s they seldom move, and there
/// are beats enough to tell: 14 or more a side at one place of 7.
pub const PIECE_S: f64 = 30.0;

/// The fewest good beats, on average, each place must hold on both sides
/// for the beats to be known to fall on every place
/// ([`holds_every_place`]): fewer can't show that none is skipped. A
/// place is skipped by [`SHORT_BY_SD`] alone, however few the beats
/// (#3551).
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

/// Whether the beats of `beats` from `from_s` on fall on only some of the
/// places of the beat rate they were found at: both sides skip a place at
/// some cycle of 2 to [`LONGEST_CYCLE`] oscillations, or one side skips
/// half the places of a cycle of 2 to [`LONGEST_HALF_SKIPPED`] or more, and
/// more than a sound once a second beside a watch at the rate read at, as a
/// clock on the bench, could empty there: it falls at one place of a cycle
/// of 2 to 5 on one side, which at 14,400 bph is half a cycle of 2 and 2 of
/// a cycle of 4 (Vernon 183 on #2904). A side skips a place where that
/// place both weighs under [`PLACE_WEIGHT_SHARE`] of the heaviest place,
/// and holds fewer good beats ([`Beat::is_good`]) than the fullest place by
/// [`SHORT_BY_SD`] standard deviations or more (Norm 142 on #2904: no false
/// alarm on a watch at the rate read at, down to 6 dB). Each beat's side
/// and oscillation come from its number ([`Beat::index`]). `beats` are in
/// time order.
///
/// The beats are judged together, and in pieces of [`PIECE_S`]: where more
/// than half of the pieces that hold beats skip places, so do the beats
/// (#4335).
pub fn skips_places(beats: &[Beat], from_s: f64) -> bool {
    // In time order, so a live reading's look back is read alone.
    let beats = &beats[beats.partition_point(|b| b.time < from_s)..];
    // The medians are exact here, so the answer is never left open.
    let skips = |run: &[Beat]| skips(&Sides::of(run), run).unwrap_or(false);
    let piece = |b: &Beat| (b.time / PIECE_S).floor();
    let in_pieces = || {
        let (mut skipping, mut all) = (0, 0);
        for run in beats.chunk_by(|a, b| piece(a) == piece(b)) {
            skipping += usize::from(skips(run));
            all += 1;
        }
        2 * skipping > all
    };
    skips(beats) || in_pieces()
}

/// Whether the beats of `beats` from `from_s` on, read at `bph`, are those
/// of a watch beating at another rate: they skip places ([`skips_places`]),
/// or come as one's at 3/2 of the rate do ([`two_thirds`]). The one rule
/// every reader's verdict takes ([`super::no_watch_reason_of`]).
pub fn another_rates(beats: &[Beat], from_s: f64, bph: u32) -> bool {
    skips_places(beats, from_s) || two_thirds(beats, from_s, bph)
}

/// How far from even two beats of a watch read at two thirds of its rate
/// come, of the beat read at: they are 1 and 2 of its own beats apart in
/// turn, 2/3 and 4/3 of the beat read at, a third off either way.
const THIRD_OFF: f64 = 1.0 / 3.0;

/// How near [`THIRD_OFF`] the beats must come. No running watch gets there
/// at its own rate: at an amplitude A, with the balance's rest point d away
/// from the middle, its beats come (2/pi) asin(d/A) off even, which reaches
/// 0.293 only 89 degrees out of beat at 200 degrees of amplitude (Norm 263
/// on #4345). On his corpus takes they came at most 0.018 off at their own
/// rate, and between 0.324 and 0.340 at two thirds of it.
const THIRD_OFF_WITHIN: f64 = 0.04;

/// How much of a lock's latest sound, in seconds, live asks
/// [`another_rates`] of, so a reading a day in costs no more than one early
/// on: 1,200 beats or more at any standard rate.
pub(crate) const LATEST_S: f64 = 300.0;

/// Whether the beats of `beats` from `from_s` on, read at `bph`, are those
/// of a watch beating at 3/2 of that, a standard rate (#4345): 28,800 read
/// at 19,800, whose fit then settles at 19,200, or 21,600 at 14,400. Such a
/// watch has a beat for every one of the slower rate's, so it skips no
/// place ([`skips_places`]), but one beat after another comes a third of a
/// beat early or late, as no watch at the rate read at beats.
///
/// Where only one side is held ([`one_sided`]), as with a watch whose other
/// side is lost, they are another's only if the rate they fit is out of
/// reach of `bph` ([`crate::timing::in_standard_reach`]). So 21,600 read at
/// 14,400 with one side held is not told from 14,400 with a side lost.
pub(crate) fn two_thirds(beats: &[Beat], from_s: f64, bph: u32) -> bool {
    let beats = &beats[beats.partition_point(|b| b.time < from_s)..];
    let good: Vec<Beat> = beats.iter().filter(|b| b.is_good()).copied().collect();
    let [first, .., last] = good[..] else {
        return false;
    };
    let beat_s = (last.time - first.time) / (last.index - first.index) as f64;
    let at = 3600.0 / beat_s;
    let near = |rate: f64, of: u32| {
        crate::timing::in_standard_reach((rate / f64::from(of) - 1.0) * 86_400.0)
    };
    if !crate::beats::STANDARD_BPH
        .iter()
        .any(|&n| near(1.5 * at, n))
    {
        return false;
    }
    if one_sided(&good) {
        return !near(at, bph);
    }
    let off = following(&good).map(|w| ((w[1].time - w[0].time) / beat_s - 1.0).abs());
    off.clone().count() >= crate::beats::RETURN_MIN_BEATS
        && crate::dsp::median_of(off).is_some_and(|off| (off - THIRD_OFF).abs() < THIRD_OFF_WITHIN)
}

/// The pairs of `good` beats numbered one after the other.
fn following(good: &[Beat]) -> impl Iterator<Item = &[Beat]> + Clone {
    good.windows(2).filter(|w| w[1].index == w[0].index + 1)
}

/// Whether the `good` beats ([`Beat::is_good`]) hold one side alone, with
/// no more than noise in its gaps: those that follow one another are fewer
/// than half of them (Norm 263 on #4345).
pub fn one_sided(good: &[Beat]) -> bool {
    2 * following(good).count() < good.len()
}

/// Whether the beats of `beats` from `from_s` on, read at `bph`, are known
/// to be the beats of that rate, one for one: they hold every place
/// ([`holds_every_place`]), and not as another rate's do
/// ([`another_rates`]), whose fit at `bph` is no rate it beats at (#3703).
pub fn holds_every_beat(beats: &[Beat], from_s: f64, bph: u32) -> bool {
    holds_every_place(beats, from_s) && !another_rates(beats, from_s, bph)
}

/// The one rule of [`skips_places`] on the good beats `held` of `beats`;
/// None where their medians are known too loosely to tell.
fn skips(held: &impl Places, beats: &[Beat]) -> Option<bool> {
    let mut judged = [Vec::new(), Vec::new()];
    for (side, judged) in judged.iter_mut().enumerate() {
        for c in 2..=LONGEST_HALF_SKIPPED {
            judged.push((skipped_at(held, side, c)?, c));
        }
    }
    let skips = |s: usize| {
        let mut short = judged[s].iter().filter(|&&(_, c)| c <= LONGEST_CYCLE);
        short.any(|&(n, _)| n > 0)
    };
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
    Some(skips(0) && skips(1) || alone(0) || alone(1))
}

/// Whether the beats of `beats` from `from_s` on are known to fall on
/// every place of the beat rate they were found at: on both sides enough
/// good beats to judge every cycle ([`LEAST_BEATS_PER_PLACE`] per place
/// at [`LONGEST_CYCLE`]), and no place skipped, judged together. Only
/// then is a fit at that rate the watch's own beats, whose rate is a
/// measurement (Norm 142 on #2904, #2918). Ask [`skips_places`] first, as
/// every caller does: the pieces it also judges are not judged here.
pub fn holds_every_place(beats: &[Beat], from_s: f64) -> bool {
    let beats = &beats[beats.partition_point(|b| b.time < from_s)..];
    holds(&Sides::of(beats), beats).unwrap_or(false)
}

/// The one rule of [`holds_every_place`] on the good beats `held` of
/// `beats`; None as [`skips`] gives it.
fn holds(held: &impl Places, beats: &[Beat]) -> Option<bool> {
    let least = LEAST_BEATS_PER_PLACE.saturating_mul(places(LONGEST_CYCLE));
    if (0..2).any(|side| good_in(held, side, LONGEST_CYCLE) < least) {
        return Some(false);
    }
    skips(held, beats).map(|skips| !skips)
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

/// How many places of a `cycle` of oscillations `side`'s good beats skip
/// ([`skips_places`]); None where their medians are known too loosely to
/// tell.
fn skipped_at(held: &impl Places, side: usize, cycle: i64) -> Option<usize> {
    let good = |place| held.good(side, cycle, place) as f64;
    let most = (0..cycle).map(good).fold(0.0, f64::max);
    let short: Vec<i64> = (0..cycle)
        .filter(|&p| (most - good(p)) >= SHORT_BY_SD * (most + good(p)).sqrt())
        .collect();
    if short.is_empty() {
        return Some(0);
    }
    let weight = |place| {
        let (low, high) = held.median(side, cycle, place);
        (good(place) * low, good(place) * high)
    };
    let (low, high) = (0..cycle)
        .map(weight)
        .fold((0.0, 0.0), |(l, h): (f64, f64), w| (l.max(w.0), h.max(w.1)));
    let mut skipped = 0;
    for w in short.into_iter().map(weight) {
        if w.1 < PLACE_WEIGHT_SHARE * low {
            skipped += 1;
        } else if w.0 < PLACE_WEIGHT_SHARE * high {
            return None;
        }
    }
    Some(skipped)
}

/// The good beats `side` holds, counted over a `cycle`'s places.
fn good_in(held: &impl Places, side: usize, cycle: i64) -> usize {
    (0..cycle).map(|p| held.good(side, cycle, p)).sum()
}

/// Good beats ([`Beat::is_good`]) by the place each falls at: its `side`
/// (0 or 1) and its oscillation in a cycle of 2 to
/// [`LONGEST_HALF_SKIPPED`].
trait Places {
    /// How many fall at `place` of a `cycle`.
    fn good(&self, side: usize, cycle: i64, place: i64) -> usize;
    /// Two values their median quality is between, one and the same where
    /// it is known exactly; 0 where none falls there.
    fn median(&self, side: usize, cycle: i64, place: i64) -> (f64, f64);
}

/// The good beats of each side, and how many fall at each place.
struct Sides<'a> {
    beats: [Vec<&'a Beat>; 2],
    good: [[usize; PLACES]; 2],
}

impl<'a> Sides<'a> {
    fn of(beats: &'a [Beat]) -> Self {
        let mut of = Self {
            beats: [Vec::new(), Vec::new()],
            good: [[0; PLACES]; 2],
        };
        for b in beats.iter().filter(|b| b.is_good()) {
            let (side, places) = falls_at(b);
            of.beats[side].push(b);
            for place in places {
                of.good[side][place] += 1;
            }
        }
        of
    }
}

impl Places for Sides<'_> {
    fn good(&self, side: usize, cycle: i64, place: i64) -> usize {
        self.good[side][slot(cycle, place)]
    }

    fn median(&self, side: usize, cycle: i64, place: i64) -> (f64, f64) {
        let here = |b: &&&Beat| b.index.div_euclid(2).rem_euclid(cycle) == place;
        let quality = self.beats[side].iter().filter(here);
        let quality = quality.map(|b| f64::from(b.quality));
        let median = crate::dsp::median_of(quality).unwrap_or(0.0);
        (median, median)
    }
}

/// [`holds_every_place`] kept up as beats come in, so asking it again
/// costs the beats since, not all of them (#3553). It counts the good
/// beats at each place in fine steps of quality, which gives each median
/// to within a step; where that can't tell, the beats are gone through as
/// ever, so the answer is always [`holds_every_place`]'s.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RunningPlaces {
    /// The run of beats counted, by place in the list.
    counted: std::ops::Range<usize>,
    at: [[Place; PLACES]; 2],
    /// Good beats of no finite quality, which no median counts.
    not_finite: usize,
}

/// The good beats at one place: how many, and how many in each step of
/// quality ([`step_of`]).
#[derive(Debug, Clone, Default, PartialEq)]
struct Place {
    good: usize,
    steps: BTreeMap<u32, usize>,
}

/// The places of every cycle of 2 to [`LONGEST_HALF_SKIPPED`], on one side.
const PLACES: usize = 27;

/// Where a place is among its side's [`PLACES`].
fn slot(cycle: i64, place: i64) -> usize {
    places(cycle * (cycle - 1) / 2 - 1 + place)
}

/// The side `b` is on, and where its place in each cycle is ([`slot`]).
fn falls_at(b: &Beat) -> (usize, impl Iterator<Item = usize>) {
    let oscillation = b.index.div_euclid(2);
    let at = move |c| slot(c, oscillation.rem_euclid(c));
    let side = usize::from(b.index.rem_euclid(2) == 1);
    (side, (2..=LONGEST_HALF_SKIPPED).map(at))
}

/// The step of quality a good beat's `quality` lies in: 128 to each
/// doubling, its leading bits, which sort as the qualities do.
fn step_of(quality: f32) -> u32 {
    quality.to_bits() >> 16
}

/// The least quality of a [`step_of`].
fn step_from(step: u32) -> f64 {
    f64::from(f32::from_bits(step << 16))
}

impl RunningPlaces {
    /// Count the beats `run` of `beats`, going only through those that
    /// join or leave the run counted before. Whoever changes beats already
    /// counted starts again from [`Self::default`].
    pub(crate) fn count(&mut self, beats: &[Beat], run: std::ops::Range<usize>) {
        let was = self.counted.clone();
        if Self::moves(&was, &run) > run.len() {
            *self = Self::default();
            self.add(&beats[run.clone()]);
        } else {
            self.take(&beats[was.start..run.start.clamp(was.start, was.end)]);
            self.take(&beats[run.end.clamp(was.start, was.end)..was.end]);
            self.add(&beats[run.start..was.start.max(run.start)]);
            self.add(&beats[was.end.min(run.end)..run.end]);
        }
        self.counted = run;
    }

    /// The first `n` beats of `beats` are about to be dropped.
    pub(crate) fn drop_first(&mut self, beats: &[Beat], n: usize) {
        let run = self.counted.start.max(n)..self.counted.end.max(n);
        self.count(beats, run.clone());
        self.counted = run.start - n..run.end - n;
    }

    /// [`holds_every_place`] of the beats `run` of `beats`.
    pub(crate) fn holds(&self, beats: &[Beat], run: std::ops::Range<usize>) -> bool {
        let told = if self.counted == run {
            self.told(&beats[run.clone()])
        } else if Self::moves(&self.counted, &run) < run.len() {
            let mut moved = self.clone();
            moved.count(beats, run.clone());
            moved.told(&beats[run.clone()])
        } else {
            None
        };
        told.unwrap_or_else(|| holds_every_place(&beats[run], f64::NEG_INFINITY))
    }

    fn told(&self, beats: &[Beat]) -> Option<bool> {
        (self.not_finite == 0).then(|| holds(self, beats)).flatten()
    }

    /// How many beats join or leave going from one run to the other.
    fn moves(a: &std::ops::Range<usize>, b: &std::ops::Range<usize>) -> usize {
        if a.end <= b.start || b.end <= a.start {
            return usize::MAX;
        }
        a.start.abs_diff(b.start) + a.end.abs_diff(b.end)
    }

    fn add(&mut self, beats: &[Beat]) {
        self.each(beats, |p, step| {
            p.good += 1;
            *p.steps.entry(step).or_default() += 1;
        });
        self.not_finite += not_finite(beats);
    }

    fn take(&mut self, beats: &[Beat]) {
        self.each(beats, |p, step| {
            p.good -= 1;
            if let Some(n) = p.steps.get_mut(&step) {
                *n -= 1;
                if *n == 0 {
                    p.steps.remove(&step);
                }
            }
        });
        self.not_finite -= not_finite(beats);
    }

    fn each(&mut self, beats: &[Beat], f: impl Fn(&mut Place, u32)) {
        for b in beats.iter().filter(|b| b.is_good()) {
            let (side, places) = falls_at(b);
            for place in places {
                f(&mut self.at[side][place], step_of(b.quality));
            }
        }
    }
}

fn not_finite(beats: &[Beat]) -> usize {
    let odd = |b: &&Beat| b.is_good() && !b.quality.is_finite();
    beats.iter().filter(odd).count()
}

impl Places for RunningPlaces {
    fn good(&self, side: usize, cycle: i64, place: i64) -> usize {
        self.at[side][slot(cycle, place)].good
    }

    fn median(&self, side: usize, cycle: i64, place: i64) -> (f64, f64) {
        let p = &self.at[side][slot(cycle, place)];
        // The step the beat of rank `rank` lies in, the least first.
        let step = |rank: usize| {
            let mut below = 0;
            p.steps.iter().find_map(|(&step, &n)| {
                below += n;
                (below > rank).then_some(step)
            })
        };
        // The median is the middle beat's, or half way between the middle two.
        match (step(p.good.saturating_sub(1) / 2), step(p.good / 2)) {
            (Some(low), Some(high)) => (step_from(low), step_from(high + 1)),
            _ => (0.0, 0.0),
        }
    }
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

    /// 300 s of beats at 7 a second, 25,200 bph, those `keep` says by
    /// piece of 30 s and number.
    fn seven_a_second(keep: impl Fn(i64, i64) -> bool) -> Vec<Beat> {
        (0..2100)
            .filter(|&i: &i64| keep(i.div_euclid(210), i))
            .map(|i| Beat {
                index: i,
                time: i as f64 / 7.0,
                quality: 1.0,
            })
            .collect()
    }

    /// Beats that hold one place of 3, a 28,800 watch's read at 21,600,
    /// moving to the next place in each piece, fill every place together
    /// and are judged by their pieces: 6 of 10 that skip are more than
    /// half, 5 are not (#4335).
    #[test]
    fn places_that_move_through_a_long_take_are_still_skipped() {
        let some = |n: i64| seven_a_second(|piece, i| piece >= n || (i + piece).rem_euclid(3) == 0);
        let all = some(10);
        assert_eq!(skips(&Sides::of(&all), &all), Some(false));
        assert!(skips_places(&all, 0.0));
        assert!(skips_places(&some(6), 0.0));
        assert!(!skips_places(&some(5), 0.0));
    }

    /// Read at 25,200 bph another watch holds one place of 7 on each side
    /// (#4335). A 25,200 watch that loses the beat under a sound once a
    /// second, every 7th, loses one place of 7 on each side and skips none.
    #[test]
    fn one_place_of_seven_is_another_watch_and_six_are_not() {
        assert!(skips_places(&seven_a_second(|_, i| i % 7 == 0), 0.0));
        assert!(!skips_places(&seven_a_second(|_, i| i % 7 != 0), 0.0));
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
    /// before `from_s` are not judged. A few beats are judged like many
    /// (#3551): on one side alone, 7 at every other oscillation are 2.65
    /// standard deviations more than none, past [`SHORT_BY_SD`], and
    /// skip; 6 are 2.45 and don't.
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
        let few = |n: i64| -> Vec<Beat> { (0..n).map(|i| beat(4 * i + 1, 1.0)).collect() };
        assert!(skips_places(&few(9), 0.0));
        assert!(skips_places(&few(7), 0.0));
        assert!(!skips_places(&few(6), 0.0));
    }

    /// The answer kept up as beats come in is [`holds_every_place`]'s for
    /// every run asked, whatever was counted before: runs that grow, go
    /// back, start later and lose their first beats, over beats at every
    /// place, at some of them, and at places so near the two lines that
    /// the steps of quality can't tell.
    #[test]
    fn the_running_answer_is_the_same() {
        let mut x: u64 = 11;
        let mut random = move || {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (x >> 33) as f64 / (1u64 << 31) as f64
        };
        let (mut yes, mut no, mut open) = (0, 0, 0);
        for take in 0..60 {
            // One place of a cycle weaker and emptier than the rest.
            let cycle = 2 + take % 4;
            let (kept, quality) = (random(), 0.41 + 0.7 * random());
            let mut beats: Vec<Beat> = (0..1_500)
                .filter_map(|i: i64| {
                    let weak = i.div_euclid(2).rem_euclid(cycle) == 0 && take % 5 != 0;
                    let q = if weak { quality } else { 1.0 } * (0.9 + 0.2 * random());
                    (random() < if weak { kept } else { 0.95 }).then(|| beat(i, q as f32))
                })
                .collect();
            let mut running = RunningPlaces::default();
            for step in 0..60 {
                let n = beats.len();
                let end = (n * (step + 1) / 60).max(1);
                let start = if step > 40 { n / 4 } else { 0 };
                running.count(&beats, start.min(end)..end);
                for run in [start.min(end)..end, 0..end, end / 9..end - end / 7, 0..n] {
                    let is = holds_every_place(&beats[run.clone()], f64::NEG_INFINITY);
                    assert_eq!(running.holds(&beats, run.clone()), is, "{take} {run:?}");
                    if is {
                        yes += 1;
                    } else {
                        no += 1;
                    }
                }
                let counted = running.counted.clone();
                open += usize::from(running.told(&beats[counted]).is_none());
                if step % 20 == 19 {
                    running.drop_first(&beats, n / 30);
                    beats.drain(..n / 30);
                    let c = running.counted.clone();
                    let is = holds_every_place(&beats[c.clone()], f64::NEG_INFINITY);
                    assert_eq!(running.holds(&beats, c), is, "{take} dropped");
                }
            }
        }
        assert!(yes > 1_000 && no > 1_000 && open > 0, "{yes} {no} {open}");
    }

    /// A median half way between two beats far apart is known only to lie
    /// between them.
    #[test]
    fn a_median_between_two_beats_far_apart_is_left_open() {
        // Half the places hold 4 beats in 9, half of them faint.
        let beats: Vec<Beat> = (0..2_592)
            .filter(|i: &i64| i.div_euclid(2) % 2 == 1 || i.div_euclid(4) % 9 < 4)
            .map(|i| {
                let faint = i.div_euclid(2) % 2 == 0 && i.div_euclid(36) % 2 == 0;
                beat(i, if faint { 0.45 } else { 1.0 })
            })
            .collect();
        let mut running = RunningPlaces::default();
        running.count(&beats, 0..beats.len());
        let is = holds_every_place(&beats, 0.0);
        assert_eq!(running.holds(&beats, 0..beats.len()), is);
        assert!(!is);
    }

    /// A good beat of no finite quality is in no median, so the count kept
    /// leaves the answer to the beats themselves while it holds one.
    #[test]
    fn a_quality_that_is_no_number_is_no_median() {
        // A place with a quarter of the beats, faint but for three that
        // have no finite quality.
        let beats: Vec<Beat> = (0..2_000)
            .filter(|i: &i64| i.div_euclid(2) % 2 == 1 || i.div_euclid(8) % 4 == 0)
            .map(|i| {
                let weak = i.div_euclid(2) % 2 == 0;
                let odd = weak && i.div_euclid(8) % 8 == 0;
                let q = if odd { f32::INFINITY } else { 0.45 };
                beat(i, if weak { q } else { 1.0 })
            })
            .collect();
        let mut running = RunningPlaces::default();
        running.count(&beats, 0..beats.len());
        assert!(running.not_finite > 0 && skips_places(&beats, 0.0));
        assert!(!running.holds(&beats, 0..beats.len()));
        // With them out of the count, the count alone tells.
        let good: Vec<Beat> = (beats.iter().copied())
            .filter(|b| b.quality.is_finite())
            .collect();
        running.count(&good, 0..0);
        running.count(&good, 0..good.len());
        assert_eq!(running.told(&good), Some(false));
    }

    /// The good beats `of` numbers and times, for 60 s.
    fn heard(of: impl Fn(i64) -> Option<(i64, f64)>) -> Vec<Beat> {
        let beat = |(index, time)| Beat {
            index,
            time,
            quality: 5.0,
        };
        let beats = (0..).map_while(|i| (i < 480).then(|| of(i)));
        beats.flatten().map(beat).collect()
    }

    /// A watch at 3/2 of the rate read at, by its own beats: the slower
    /// grid's beat after beat nearest two of every three. Refused at a
    /// rate in reach of the one read at and out of it, and taken as holding
    /// every place by the places alone (#4345, #3703).
    #[test]
    fn beats_a_third_off_in_turn_are_another_watchs() {
        let both = |bph: u32| {
            let own_s = 3600.0 / f64::from(bph);
            heard(|i| (i % 3 != 2).then(|| (i / 3 * 2 + i % 3, i as f64 * own_s)))
        };
        for (bph, set) in [(21_600, 14_400), (28_800, 19_800)] {
            let beats = both(bph);
            assert!(!skips_places(&beats, 0.0), "{bph} at {set}");
            assert!(another_rates(&beats, 0.0, set), "{bph} at {set}");
            assert!(holds_every_place(&beats, 0.0), "{bph} at {set}");
            assert!(!holds_every_beat(&beats, 0.0, set), "{bph} at {set}");
        }
    }

    /// One side alone, with a few beats of noise in its gaps, is the watch
    /// at 3/2 only where the rate its beats fit is out of reach of the one
    /// read at (Norm 263 on #4345): 19,200 at a set 19,800. At a set 14,400
    /// it may be a 14,400 watch with a side lost.
    #[test]
    fn one_side_with_noise_in_its_gaps_goes_by_its_rate() {
        let one_side = |bph: f64| {
            let beat_s = 3600.0 / bph;
            // One gap in 15 filled, at any distance.
            let stray = |i: i64| 0.4 * ((i * 7 % 11) as f64 / 11.0 - 0.5);
            heard(|i| match (i % 2, i % 30) {
                (0, _) => Some((i, i as f64 * beat_s)),
                (_, 7 | 23) => Some((i, (i as f64 + stray(i)) * beat_s)),
                _ => None,
            })
        };
        assert!(two_thirds(&one_side(19_200.0), 0.0, 19_800));
        assert!(!two_thirds(&one_side(14_400.0), 0.0, 14_400));
        // With no such rate three halves up, whatever is set.
        assert!(!two_thirds(&one_side(18_500.0), 0.0, 19_800));
    }

    /// A watch at the rate read at is kept with a beat error of 30 ms, and
    /// with one side lost: 28,800, whose 3/2 is a standard rate too.
    #[test]
    fn a_large_beat_error_is_no_third_of_a_beat() {
        let late = |i: i64| if i % 2 == 1 { 0.030 } else { 0.0 };
        let beats = heard(|i| Some((i, i as f64 * 0.125 + late(i))));
        assert!(!another_rates(&beats, 0.0, 28_800));
        assert!(holds_every_beat(&beats, 0.0, 28_800));
        let side = heard(|i| (i % 2 == 0).then_some((i, i as f64 * 0.125)));
        assert!(!another_rates(&side, 0.0, 28_800));
    }
}
