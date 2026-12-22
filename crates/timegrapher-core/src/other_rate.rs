//! Another watch in a recording read at one beat rate (Norm on #3450): the
//! stretches where no watch is heard at the take's rate, Auto locks on at
//! another, and at that one a watch is heard. Each is left out of the
//! take's readings as a mask is, and named
//! ([`crate::measure::Caveat::OtherRateHeard`]).
//!
//! Not told apart: a second watch at the same rate, and one at a whole
//! multiple of the take's rate or a whole part of it (28,800 and 14,400),
//! whose beats fall on every place of the slower grid (#2905).

use crate::analysis::AnalysisConfig;
use crate::audio::AudioError;
use crate::beats::{Beat, RETURN_MIN_BEATS};
use crate::measure::SHORT_SPAN_S;
use crate::stream::{self, BeatLog, StreamConfig};
use serde::{Deserialize, Serialize};

/// A stretch of a take where a watch is heard at another beat rate than
/// the take's: from its first beat to its last, seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OtherRate {
    pub bph: u32,
    pub from_s: f64,
    pub to_s: f64,
}

impl From<OtherRate> for crate::measure::Caveat {
    fn from(o: OtherRate) -> Self {
        Self::OtherRateHeard {
            heard: o.bph,
            from_s: o.from_s,
            to_s: o.to_s,
        }
    }
}

/// Gives the stretches asked for (samples, in time order) of the sound a
/// log was read from, through the USB whine filter where it is on, each
/// block with the number of its stretch ([`stream::feed_spans`]).
pub(crate) type Feed<'a> =
    &'a (dyn Fn(&[(usize, usize)], &mut dyn FnMut(usize, &[f32])) -> Result<(), AudioError> + Sync);

/// The most sound listened to at once for another rate, seconds: what is
/// held of a long empty stand.
const PIECE_S: f64 = 60.0;

/// Where a watch beats at the rate `beats` are numbered at, seconds in
/// time order: the runs of [`RETURN_MIN_BEATS`] good beats or more, one
/// number after another, those under [`SHORT_SPAN_S`] apart joined, each
/// long enough for the fit and half of it such runs. A watch at another
/// rate that is no whole multiple of this one falls on every second place
/// at most, so only a stray few of its beats, or of noise's, run on.
fn beating(beats: &[Beat]) -> Vec<(f64, f64)> {
    let good: Vec<&Beat> = beats.iter().filter(|b| b.is_good()).collect();
    // Each stretch's start and end, and the seconds of it in such runs.
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    for run in good.chunk_by(|a, b| b.index == a.index + 1) {
        let [first, .., last] = run else { continue };
        if run.len() < RETURN_MIN_BEATS {
            continue;
        }
        let ran = last.time - first.time;
        match out.last_mut() {
            Some(o) if first.time - o.1 < SHORT_SPAN_S => (o.1, o.2) = (last.time, o.2 + ran),
            _ => out.push((first.time, last.time, ran)),
        }
    }
    out.retain(|(a, b, ran)| b - a >= crate::timing::MIN_PIECE_S && 2.0 * ran >= b - a);
    out.into_iter().map(|(a, b, _)| (a, b)).collect()
}

/// The stretches of `log`, long enough to judge, where no watch beats at
/// its rate ([`beating`]); none where one beats nowhere in it, whose set
/// rate is said to disagree instead.
fn silent(log: &BeatLog) -> Vec<(f64, f64)> {
    let beating = beating(&log.beats);
    if beating.is_empty() {
        return Vec::new();
    }
    let starts = std::iter::once(0.0).chain(beating.iter().map(|b| b.1));
    let ends = (beating.iter().map(|b| b.0)).chain([log.duration_s]);
    (starts.zip(ends))
        .filter(|(a, b)| b - a >= SHORT_SPAN_S)
        .collect()
}

/// Whether a watch at `n` can be told from one at `bph`: neither is a
/// whole multiple of the other (#2905).
fn told_apart(n: u32, bph: u32) -> bool {
    !n.is_multiple_of(bph) && !bph.is_multiple_of(n)
}

/// The stretches of a recording, `feed`'s sound read with `cfg` as `log`, where
/// a watch is heard at another beat rate than the log's, in time order.
/// Its sound is read again only where no watch beats at the log's rate.
pub(crate) fn find(
    log: &BeatLog,
    cfg: &StreamConfig,
    feed: Feed,
) -> Result<Vec<OtherRate>, AudioError> {
    if log.bph == 0 || log.rate_guessed {
        return Ok(Vec::new());
    }
    // On Auto a log takes the standard rate its watch beats nearest once it
    // is opened ([`BeatLog::take_nearest_standard`]): no other watch's.
    let own = (cfg.analysis.bph.is_none())
        .then(|| crate::analysis::lock_rate_of(log))
        .flatten()
        .and_then(|r| crate::timing::OffStandard::nearest_in_reach(log.bph, r));
    let locked = locked_on(feed, &silent(log), log.sample_rate, &cfg.analysis)?;
    let mut out: Vec<OtherRate> = Vec::new();
    for (bph, (from, to)) in locked {
        if !told_apart(bph, log.bph) || own.is_some_and(|o| !told_apart(bph, o)) {
            continue;
        }
        if let Some(o) = watch_in(feed, (from, to), (bph, log.sample_rate), cfg)? {
            if out.iter().all(|x| o.to_s <= x.from_s || x.to_s <= o.from_s) {
                out.push(o);
            }
        }
    }
    out.sort_by(|a, b| a.from_s.total_cmp(&b.from_s));
    Ok(out)
}

/// A beat rate, and the samples from the first sound to the last it was
/// locked on to in.
type Locked = (u32, (usize, usize));

/// The beat rates Auto locks on to in each of the stretches `spans`
/// (seconds), a piece at a time.
fn locked_on(
    feed: Feed,
    spans: &[(f64, f64)],
    sample_rate: u32,
    a: &AnalysisConfig,
) -> Result<Vec<Locked>, AudioError> {
    let fs = f64::from(sample_rate);
    let at = |t: f64| (t * fs).round() as usize;
    // Each piece takes in the end of the one before, so a watch heard
    // over the seam is heard whole in one of them.
    let pieces: Vec<(usize, (usize, usize))> = (spans.iter().enumerate())
        .flat_map(|(i, &(from, to))| {
            let n = ((to - from) / PIECE_S).ceil() as usize;
            (0..n).map(move |k| {
                let start = from + k as f64 * PIECE_S;
                let from = (start - SHORT_SPAN_S).max(from);
                (i, (at(from), at((start + PIECE_S).min(to))))
            })
        })
        .collect();
    let stretches: Vec<(usize, usize)> = pieces.iter().map(|p| p.1).collect();
    let mut out: Vec<(usize, Locked)> = Vec::new();
    let mut held: Vec<(usize, Vec<f32>)> = Vec::new();
    feed(&stretches, &mut |p, block| {
        match held.iter_mut().find(|h| h.0 == p) {
            Some(h) => h.1.extend_from_slice(block),
            None => held.push((p, block.to_vec())),
        }
        let (span, (from, to)) = pieces[p];
        let Some(full) = (held.iter()).position(|h| h.0 == p && h.1.len() >= to - from) else {
            return;
        };
        let (_, sound) = held.swap_remove(full);
        let Some((bph, since)) = stream::locked_in_sound((&sound, from), fs, &[], a) else {
            return;
        };
        match out.iter_mut().find(|o| o.0 == span && o.1 .0 == bph) {
            Some(o) => o.1 .1 .1 = to,
            None => out.push((span, (bph, (since, to)))),
        }
    })?;
    Ok(out.into_iter().map(|o| o.1).collect())
}

/// The watch heard at `bph` in samples `from` to `to`, by the
/// usual verdict for [`SHORT_SPAN_S`] or more, from its first beat to its
/// last.
fn watch_in(
    feed: Feed,
    (from, to): (usize, usize),
    (bph, sample_rate): (u32, u32),
    cfg: &StreamConfig,
) -> Result<Option<OtherRate>, AudioError> {
    let mut at_rate = cfg.clone();
    at_rate.analysis.bph = Some(bph);
    let log = stream::analyze_span(feed, (from, to), sample_rate, &at_rate)?;
    let beating = beating(&log.beats);
    let (Some(first), Some(last)) = (beating.first(), beating.last()) else {
        return Ok(None);
    };
    let (a, b) = (first.0, last.1);
    let heard = || crate::session::measure_masked(&log, None, &[], &[], a, b).heard_as_watch();
    if b - a < SHORT_SPAN_S || !heard() {
        return Ok(None);
    }
    let start = from as f64 / f64::from(log.sample_rate);
    Ok(Some(OtherRate {
        bph,
        from_s: start + a,
        to_s: start + b,
    }))
}

/// Leaves out of `log`, `feed`'s sound read with `cfg`, each stretch another
/// watch is heard in at another beat rate ([`find`]), and lists it in
/// [`BeatLog::other_rates`]: its beats were numbered at a rate that isn't
/// that watch's, so none of them, nor what was read from them, is kept.
pub(crate) fn leave_out(
    log: &mut BeatLog,
    cfg: &StreamConfig,
    feed: Feed,
) -> Result<(), AudioError> {
    log.other_rates = find(log, cfg, feed)?;
    if log.other_rates.is_empty() {
        return Ok(());
    }
    let spans = spans(&log.other_rates);
    crate::session::mask_log(log, &spans);
    let kept = |t: f64| !crate::session::in_mask(&spans, t);
    log.snippets.retain(|s| kept(s.0));
    for at in [&mut log.jumps, &mut log.sided, &mut log.by_count] {
        at.retain(|&t| kept(t));
    }
    Ok(())
}

/// Those of `rates` a reading from `from_s` to `to_s` holds sound of
/// outside the stretches `masked`, which it leaves out and names.
pub(crate) fn within(
    rates: &[OtherRate],
    masked: &[(f64, f64)],
    (from_s, to_s): (f64, f64),
) -> Vec<OtherRate> {
    let masked = crate::session::with_holes(masked, &[]);
    let holds = |o: &OtherRate| {
        let (a, b) = (o.from_s.max(from_s), o.to_s.min(to_s));
        b - a > crate::session::masked_within(&masked, a, b).max(0.0) && a < b
    };
    rates.iter().copied().filter(holds).collect()
}

/// Where each of `rates` starts and ends.
pub fn spans(rates: &[OtherRate]) -> Vec<(f64, f64)> {
    rates.iter().map(|o| (o.from_s, o.to_s)).collect()
}

#[cfg(test)]
#[path = "other_rate_tests.rs"]
mod tests;
