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
use crate::measure::{skipped_places, SHORT_SPAN_S};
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

/// A [`Feed`] of `sound`, held in memory.
pub(crate) fn feed_held(
    sound: &[f32],
    spans: &[(usize, usize)],
    take: &mut dyn FnMut(usize, &[f32]),
) -> Result<(), AudioError> {
    for (i, &(from, to)) in spans.iter().enumerate() {
        let to = to.min(sound.len());
        take(i, &sound[from.min(to)..to]);
    }
    Ok(())
}

/// The most sound listened to at once for another rate, seconds: what is
/// held of a long empty stand.
const PIECE_S: f64 = 60.0;

/// Where a watch beats at the rate `beats` are numbered at, seconds in
/// time order: the runs of [`RETURN_MIN_BEATS`] good beats or more, one
/// number after another, those under [`SHORT_SPAN_S`] apart joined, each
/// long enough for the fit and half of it such runs. A watch at another
/// rate that is no whole multiple of this one falls on every second place
/// at most, so only a stray few of its beats, or of noise's, run on. One at
/// 3/2 of it falls near every place, and runs on: [`silent`] tells it.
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

/// What is read of a recording at one rate: its beats, that rate and the
/// one its lock measured ([`crate::analysis::lock_rate_of`]).
pub(crate) struct Read<'a> {
    pub beats: &'a [Beat],
    pub bph: u32,
    pub lock_rate: Option<f64>,
    pub duration_s: f64,
    pub sample_rate: u32,
}

/// The stretches of `read`, long enough to judge, where no watch beats at
/// its rate ([`beating`]), one at 3/2 of it among them
/// ([`skipped_places::two_thirds`], #3703). None where one beats nowhere in
/// it, or the whole of it is another watch's by the rule every reading
/// takes ([`skipped_places::another_rates`]): the set rate is said to
/// disagree instead. Where only parts of it are plainly another's, as a
/// 21,600 watch's whose one side alone is held in the rest at 14,400, all
/// of it is listened to (Walter 305 on #4411).
fn silent(read: &Read) -> Vec<(f64, f64)> {
    let mut beating = beating(read.beats);
    if beating.is_empty() {
        return Vec::new();
    }
    beating.retain(|&(from_s, to_s)| {
        let run = &read.beats[..read.beats.partition_point(|b| b.time <= to_s)];
        !skipped_places::two_thirds(run, from_s, read.bph)
    });
    if beating.is_empty() && skipped_places::another_rates(read.beats, 0.0, read.bph) {
        return Vec::new();
    }
    let starts = std::iter::once(0.0).chain(beating.iter().map(|b| b.1));
    let ends = (beating.iter().map(|b| b.0)).chain([read.duration_s]);
    (starts.zip(ends))
        .filter(|(a, b)| b - a >= SHORT_SPAN_S)
        .collect()
}

/// Whether a watch at `n` can be told from one at `bph`: neither is a
/// whole multiple of the other (#2905).
fn told_apart(n: u32, bph: u32) -> bool {
    !n.is_multiple_of(bph) && !bph.is_multiple_of(n)
}

/// The stretches of a recording, `feed`'s sound read with `cfg` as `read`,
/// where a watch is heard at another beat rate than the read's, in time
/// order. Its sound is read again only where no watch beats at that rate.
///
/// Live's passes, which find the other rate, cost far more than reading at
/// it. So they listen to a piece at a time until a watch is found, and on
/// only where it isn't heard (#3766), the rest of its own piece too
/// ([`Piece::after`]).
pub(crate) fn find(
    read: &Read,
    cfg: &StreamConfig,
    feed: Feed,
) -> Result<Vec<OtherRate>, AudioError> {
    // On Auto a log takes the standard rate its watch beats nearest once it
    // is opened ([`BeatLog::take_nearest_standard`]): no other watch's.
    let own = (cfg.analysis.bph.is_none())
        .then_some(read.lock_rate)
        .flatten()
        .and_then(|r| crate::timing::OffStandard::nearest_in_reach(read.bph, r));
    let apart = |n| told_apart(n, read.bph) && own.is_none_or(|o| told_apart(n, o));
    let fs = f64::from(read.sample_rate);
    let (mut left, held) = may_lock(feed, pieces(&silent(read), fs), fs, &cfg.analysis)?;
    // Sound held is not decoded again.
    let feed: Feed = &|spans, take| feed_with(&held, feed, spans, take);
    let mut out: Vec<OtherRate> = Vec::new();
    let live = crate::live::LiveConfig::default();
    let all = left.clone();
    // Where the sound read for a watch ended, and its rate.
    let mut tried: Vec<(usize, u32)> = Vec::new();
    // Twice as many pieces at once each time none names a watch, as each
    // time decodes the sound again.
    let mut at_once = 1;
    while !left.is_empty() {
        let some: Vec<Piece> = left.drain(..at_once.min(left.len())).collect();
        at_once *= 2;
        let sounds: Vec<(usize, usize)> = some.iter().map(|p| p.listen).collect();
        let locks = on_each(feed, &sounds, |i, sound| {
            stream::locked_in_sound((&sound, sounds[i].0), fs, &[], &cfg.analysis)
        })?;
        for (p, lock) in some.iter().zip(locks) {
            let Some((bph, since)) = lock.flatten().filter(|l| apart(l.0)) else {
                continue;
            };
            let since_s = since as f64 / fs;
            // A watch already found, locked on to again: a lock is of the
            // window of sound from there on.
            let to_s = since_s + live.window_s;
            let again = |o: &OtherRate| o.bph == bph && o.from_s < to_s && since < o.end(fs);
            if let Some(o) = out.iter().find(|o| again(o)) {
                left.extend(p.after(o, fs));
                left.extend(p.before(o, fs));
                continue;
            }
            let to = heard_to(&all, p, bph);
            // No further than a watch already named after it.
            let on = |o: &OtherRate| (o.from_s * fs) as usize;
            let next = out.iter().map(on).filter(|&f| f > since).min();
            let to = next.map_or(to, |f| f.min(to));
            if tried.contains(&(to, bph)) || out.iter().any(|o| p.within(o, fs)) {
                continue;
            }
            tried.push((to, bph));
            let sound = (p.stretch, since, to);
            let Some(o) = watch_in(feed, sound, (bph, read.sample_rate), cfg)? else {
                continue;
            };
            if out.iter().all(|x| follows(x, &o) || follows(&o, x)) {
                left.retain(|p| !p.within(&o, fs));
                left.extend(p.after(&o, fs));
                left.extend(p.before(&o, fs));
                out.push(o);
                at_once = 1;
            }
        }
    }
    out.sort_by(|a, b| a.from_s.total_cmp(&b.from_s));
    join_turns(&mut out, live.update_s);
    // Read on into the next watch, one ends where that one starts.
    for i in 1..out.len() {
        out[i - 1].to_s = out[i - 1].to_s.min(out[i].from_s);
    }
    Ok(out)
}

/// One watch found in two turns, in order in `out`, is one: less than
/// `pass_s` between them. A watch that fades is found from where Auto locks on
/// to it, and then before that (Norm 268 on #4151).
fn join_turns(out: &mut Vec<OtherRate>, pass_s: f64) {
    out.dedup_by(|b, a| {
        let one = a.bph == b.bph && b.from_s - a.to_s < pass_s;
        if one {
            a.to_s = a.to_s.max(b.to_s);
        }
        one
    });
}

impl OtherRate {
    /// The first sample past it.
    fn end(&self, fs: f64) -> usize {
        (self.to_s * fs).ceil() as usize
    }
}

/// Whether the watch `two` is one put on after `one`, whose end can be read
/// late: each has [`SHORT_SPAN_S`] of its own.
fn follows(one: &OtherRate, two: &OtherRate) -> bool {
    one.to_s <= two.from_s
        || two.from_s - one.from_s >= SHORT_SPAN_S && two.to_s - one.to_s >= SHORT_SPAN_S
}

/// The samples a stretch starts at, the first sound locked on to in it
/// starts at, and the sound to read ends at ([`heard_to`]).
type Sound = (usize, usize, usize);

/// A piece of a stretch with no watch at the take's rate, samples.
#[derive(Debug, Clone)]
struct Piece {
    /// Where its stretch starts.
    stretch: usize,
    from: usize,
    to: usize,
    /// Where in it Auto may lock on ([`may_lock_in`]).
    listen: (usize, usize),
    /// Each rate it may lock on at there, from the first part to the last.
    rates: Vec<(u32, (usize, usize))>,
}

impl Piece {
    /// This piece listened to from the end of `o` on, where
    /// [`SHORT_SPAN_S`] or more is left: another watch can follow it there
    /// (Norm on #4100). It keeps its `from`, which [`heard_to`] finds its run
    /// by. A lock past that end is not `o`'s, so the search comes to its end.
    fn after(&self, o: &OtherRate, fs: f64) -> Option<Piece> {
        let mut left = self.clone();
        left.listen.0 = o.end(fs);
        let left_s = left.listen.1 as f64 / fs - o.to_s;
        (left_s >= SHORT_SPAN_S).then_some(left)
    }

    /// This piece listened to up to the start of `o`, where
    /// [`SHORT_SPAN_S`] or more is left and that is less than it was: Auto
    /// locks on to the watch heard longest in a piece, and another can come
    /// before it (Norm 268 on #4151).
    fn before(&self, o: &OtherRate, fs: f64) -> Option<Piece> {
        let mut left = self.clone();
        left.listen.1 = (o.from_s * fs) as usize;
        let left_s = o.from_s - left.listen.0 as f64 / fs;
        (left.listen.1 < self.listen.1 && left_s >= SHORT_SPAN_S).then_some(left)
    }

    /// Whether `o` leaves no part of it long enough to name.
    fn within(&self, o: &OtherRate, fs: f64) -> bool {
        let (from, to) = (self.from as f64 / fs, self.to as f64 / fs);
        o.from_s - from < SHORT_SPAN_S && to - o.to_s < SHORT_SPAN_S
    }
}

/// The stretches `spans` (seconds) in pieces of [`PIECE_S`], each with the
/// end of the one before, so a watch heard over the seam is heard whole in
/// one of them.
fn pieces(spans: &[(f64, f64)], fs: f64) -> Vec<Piece> {
    let at = |t: f64| (t * fs).round() as usize;
    let of = |&(from_s, to_s): &(f64, f64)| {
        let n = ((to_s - from_s) / PIECE_S).ceil() as usize;
        (0..n).map(move |k| {
            let start = from_s + k as f64 * PIECE_S;
            let from = at((start - SHORT_SPAN_S).max(from_s));
            let to = at((start + PIECE_S).min(to_s));
            Piece {
                stretch: at(from_s),
                from,
                to,
                listen: (from, to),
                rates: Vec::new(),
            }
        })
    };
    spans.iter().flat_map(of).collect()
}

/// The most sound held from the first look, seconds: what a stopped watch's
/// hours hold of it is most often a few pieces, and each decoding of those
/// hours again costs more than listening to them.
const HELD_S: f64 = 10.0 * PIECE_S;

/// Sound held, with the sample it starts at.
type Held = (usize, Vec<f32>);

/// `feed`'s sound of `spans`, each that lies in one of `held` from there.
fn feed_with(
    held: &[Held],
    feed: Feed,
    spans: &[(usize, usize)],
    take: &mut dyn FnMut(usize, &[f32]),
) -> Result<(), AudioError> {
    let mut rest: Vec<usize> = Vec::new();
    for (i, &(from, to)) in spans.iter().enumerate() {
        let of = |(at, sound): &&Held| *at <= from && to <= at + sound.len();
        match held.iter().find(of) {
            Some((at, sound)) => take(i, &sound[from - at..to - at]),
            None => rest.push(i),
        }
    }
    let spans: Vec<(usize, usize)> = rest.iter().map(|&i| spans[i]).collect();
    match spans.is_empty() {
        true => Ok(()),
        false => feed(&spans, &mut |i, b| take(rest[i], b)),
    }
}

/// Those of `pieces` Auto may lock on in, on a first look, and the sound
/// there of the first of them, [`HELD_S`] in all.
fn may_lock(
    feed: Feed,
    pieces: Vec<Piece>,
    fs: f64,
    a: &AnalysisConfig,
) -> Result<(Vec<Piece>, Vec<Held>), AudioError> {
    let whole: Vec<(usize, usize)> = pieces.iter().map(|p| p.listen).collect();
    let room = std::sync::Mutex::new((HELD_S * fs) as usize);
    let looked = on_each(feed, &whole, |i, sound| {
        let at = may_lock_in(&sound, fs, a)?;
        let (lo, hi) = at.0;
        let mut room = room.lock().expect("a listener panicked");
        let left = room.checked_sub(hi - lo);
        *room = left.unwrap_or(*room);
        Some((at, left.map(|_| (whole[i].0 + lo, sound[lo..hi].to_vec()))))
    })?;
    let mut out: Vec<Piece> = Vec::new();
    let mut held: Vec<Held> = Vec::new();
    for (mut p, at) in pieces.into_iter().zip(looked) {
        let Some((((lo, hi), rates), sound)) = at.flatten() else {
            continue;
        };
        held.extend(sound);
        p.listen = (p.from + lo, p.from + hi);
        let at = |(n, (a, b))| (n, (p.from + a, p.from + b));
        p.rates = rates.into_iter().map(at).collect();
        out.push(p);
    }
    Ok((out, held))
}

/// Where the sound of a watch at `bph` locked on to in `p` ends at the latest,
/// samples: with the first part after `p` Auto may lock on in at another
/// rate, of the `pieces` one after another from it. A watch put on next can
/// beat near enough to be numbered at `bph` too (17,280 at 18,000, Norm 262
/// on #3780).
fn heard_to(pieces: &[Piece], p: &Piece, bph: u32) -> usize {
    let from = pieces.partition_point(|q| q.from < p.from);
    let run = pieces[from..].chunk_by(|a, b| b.from < a.to).next();
    let run = run.unwrap_or_default();
    let rates = run.iter().flat_map(|q| &q.rates);
    let next = rates.filter(|r| r.0 != bph && r.1 .1 > p.to);
    let next = next.map(|r| r.1 .0.max(p.to)).min();
    next.unwrap_or(run.last().map_or(p.to, |q| q.to))
}

/// The fewest pieces read by themselves, an hour's, as a take's files are:
/// each part of them starts by decoding the file it begins in again.
const PART: usize = (3600.0 / PIECE_S) as usize;

/// `listen` to the sound of each of `spans` (samples, in time order), with
/// its number: on each core while the next is read. Many are read in parts at
/// once, as one core decodes no faster than a few listen. In the spans'
/// order, none for a span with no sound.
fn on_each<T: Send>(
    feed: Feed,
    spans: &[(usize, usize)],
    listen: impl Fn(usize, Vec<f32>) -> T + Sync,
) -> Result<Vec<Option<T>>, AudioError> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let parts = (spans.len() / PART).clamp(1, (cores / 2).max(1));
    let part = spans.len().div_ceil(parts).max(1);
    let heard: Vec<(usize, T)> = std::thread::scope(|s| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<(usize, Vec<f32>)>(1);
        let listen = &listen;
        let listener = s.spawn(move || {
            let rx = std::sync::Mutex::new(rx);
            let next = || rx.lock().expect("a listener panicked").recv().ok();
            let heard = crate::cores::on_every_core(spans, |_| {
                next().map(|(i, sound)| (i, listen(i, sound)))
            });
            heard.into_iter().flatten().collect()
        });
        let readers: Vec<_> = (spans.chunks(part).enumerate())
            .map(|(k, some)| {
                let tx = tx.clone();
                // Refused only where the listener panicked, which its join says.
                s.spawn(move || {
                    read_each(feed, some, &|i, sound| {
                        let _ = tx.send((k * part + i, sound));
                    })
                })
            })
            .collect();
        drop(tx);
        let read: Result<Vec<()>, AudioError> = (readers.into_iter())
            .map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect();
        let heard = (listener.join()).unwrap_or_else(|e| std::panic::resume_unwind(e));
        read.map(|_| heard)
    })?;
    let mut out: Vec<Option<T>> = spans.iter().map(|_| None).collect();
    for (i, t) in heard {
        out[i] = Some(t);
    }
    Ok(out)
}

/// The sound of each of `spans` whole, `give`n with its number as soon as it
/// is read; what there is of it where the recording ends first.
fn read_each(
    feed: Feed,
    spans: &[(usize, usize)],
    give: &dyn Fn(usize, Vec<f32>),
) -> Result<(), AudioError> {
    let mut held: Vec<(usize, Vec<f32>)> = Vec::new();
    let read = feed(spans, &mut |i, block| {
        match held.iter_mut().find(|h| h.0 == i) {
            Some(h) => h.1.extend_from_slice(block),
            None => held.push((i, block.to_vec())),
        }
        let (from, to) = spans[i];
        if let Some(full) = (held.iter()).position(|h| h.0 == i && h.1.len() >= to - from) {
            let (i, sound) = held.swap_remove(full);
            give(i, sound);
        }
    });
    for (i, sound) in held {
        give(i, sound);
    }
    read
}

/// Where in `sound` Auto may lock on, samples, on a first look at half a
/// [`SHORT_SPAN_S`] at a time: from that long before the first half where
/// beats stand over the noise as a lock's do ([`crate::live::locks_on`]) and
/// scatter as little as a watch's
/// ([`crate::beats::NO_WATCH_JITTER_FRACTION`], which clipped noise doesn't,
/// #3766), or as little as a lock's by the timing
/// ([`crate::beats::NOISE_DOUBT_FRACTION`]), to that long after the last. The
/// same must show a quarter of a span earlier or later at the same rate:
/// any part long enough to name holds both, noise seldom does. Live's
/// passes cost ten times as much, and a stopped or a weak watch's sound can
/// go on for hours.
///
/// With it each rate found so, from the first half it is found in to the
/// last. Those between two at one rate aren't looked at.
#[allow(clippy::type_complexity)]
fn may_lock_in(
    sound: &[f32],
    fs: f64,
    a: &AnalysisConfig,
) -> Option<((usize, usize), Vec<(u32, (usize, usize))>)> {
    let min_snr = crate::live::LiveConfig::default().min_snr;
    let env = crate::dsp::envelope(sound, fs, &a.envelope);
    // One sample for each width the envelope is smoothed over, and the
    // loudest of the sound's there, which clips if any does.
    let thin = ((a.envelope.smooth_s * fs).round() as usize).max(1);
    let louder = |m: f32, &v: &f32| if v.abs() > m.abs() { v } else { m };
    let peaks = sound.chunks(thin).map(|c| c.iter().fold(0.0, louder));
    let x: Vec<f32> = peaks.collect();
    let env: Vec<f32> = env.into_iter().step_by(thin).collect();
    let fs = fs / thin as f64;
    let span = (SHORT_SPAN_S * fs) as usize;
    let rate_in = |from: usize| {
        let to = x.len().min(from + span / 2);
        let (x, env) = (&x[from..to], &env[from..to]);
        let bph = crate::beats::guess_bph(env, fs);
        let (beats, _) = crate::beats::detect(env, fs, bph);
        let jitter_us = crate::timing::fit(&beats, bph).map(|f| f.jitter_us);
        let scatter = crate::beats::timing_scatter_fraction(jitter_us, bph)?;
        (scatter < crate::beats::NOISE_DOUBT_FRACTION
            || scatter < crate::beats::NO_WATCH_JITTER_FRACTION
                && crate::live::locks_on(x, env, fs, &beats, min_snr))
        .then_some(bph)
    };
    let starts: Vec<usize> = (0..x.len()).step_by((span / 2).max(1)).collect();
    let locks = |&from: &usize| {
        let near = [from.checked_sub(span / 4), Some(from + span / 4)];
        let bph = rate_in(from)?;
        (near.into_iter().flatten())
            .any(|f| f < x.len() && rate_in(f) == Some(bph))
            .then_some((bph, from))
    };
    let first = starts.iter().find_map(locks)?;
    let last = starts.iter().rev().find_map(locks)?;
    let found = match first.0 == last.0 {
        true => vec![first, last],
        false => starts.iter().filter_map(locks).collect(),
    };
    let at = |k: usize| sound.len().min(k * thin);
    let mut rates: Vec<(u32, (usize, usize))> = Vec::new();
    for (bph, from) in found {
        let to = at(from + span / 2);
        match rates.iter_mut().find(|r| r.0 == bph) {
            Some(r) => r.1 .1 = to,
            None => rates.push((bph, (at(from), to))),
        }
    }
    let (lo, hi) = (first.1.saturating_sub(span), last.1 + 2 * span);
    Some(((at(lo), at(hi)), rates))
}

/// Where the first beat of a watch is, samples, in the sound from sample
/// `from` to `to`, read at the rate `cfg` sets, where it beats a window
/// from `from`; None where none is found.
///
/// A reading that starts on the noise before a watch can settle on the
/// wrong place in its beats and run on as steadily (#2954); one that starts
/// among them doesn't. So it is read from each of live's passes through
/// that window, last first, and an earlier start's beats are the watch's
/// only where they fall on the last one's, as near as a watch's scatter
/// ([`crate::beats::NO_WATCH_JITTER_FRACTION`]).
fn first_beat(
    feed: Feed,
    (from, to): (usize, usize),
    (bph, sample_rate): (u32, u32),
    cfg: &StreamConfig,
) -> Result<Option<usize>, AudioError> {
    let live = crate::live::LiveConfig::default();
    let fs = f64::from(sample_rate);
    let n = |s: f64| (s * fs).round() as usize;
    let (window, step, read) = (n(live.window_s), n(live.update_s), n(2.0 * SHORT_SPAN_S));
    let mut sound = Vec::new();
    feed(&[(from, to.min(from + window + read))], &mut |_, b| {
        sound.extend_from_slice(b)
    })?;
    let held: Feed = &|spans, take| feed_held(&sound, spans, take);
    let near = crate::beats::NO_WATCH_JITTER_FRACTION * 3600.0 / f64::from(bph);
    let mut first: Option<f64> = None;
    // A beat of the last start's reading.
    let mut sure = None;
    for start in (0..window.min(sound.len()) + 1).step_by(step.max(1)).rev() {
        let span = (start, sound.len().min(start + read));
        let beats = stream::analyze_span(held, span, sample_rate, cfg)?.beats;
        let start = start as f64 / fs;
        let Some(at) = beating(&beats).first().map(|b| start + b.0) else {
            continue;
        };
        let sure = *sure.get_or_insert(at);
        if (beats.iter()).any(|b| (start + b.time - sure).abs() < near) {
            first = Some(first.map_or(at, |f| f.min(at)));
        }
    }
    Ok(first.map(|t| from + n(t)))
}

/// Where to read a watch from, samples: just before its first beat, in the
/// sound from `stretch` to `to`, at the rate `cfg` sets, where it beats at
/// `since`.
fn starts_at(
    feed: Feed,
    (stretch, since, to): Sound,
    (bph, sample_rate): (u32, u32),
    cfg: &StreamConfig,
) -> Result<usize, AudioError> {
    let n = |s: f64| (s * f64::from(sample_rate)) as usize;
    let live = crate::live::LiveConfig::default();
    // Back a window at a time while the watch beats from the very start:
    // the lock can come later than its first beat.
    let (mut from, mut first) = (since, since);
    while let Some(at) = first_beat(feed, (from, to), (bph, sample_rate), cfg)? {
        first = at;
        if from == stretch || at - from > n(live.update_s) {
            break;
        }
        from = from.saturating_sub(n(live.window_s)).max(stretch);
    }
    let onset = first.saturating_sub(n(crate::beats::ONSET_LEAD_S));
    Ok(onset.max(stretch))
}

/// The watch heard at `bph` in the sound locked on to at it, by the usual
/// verdict for [`SHORT_SPAN_S`] or more, from its first beat to its last.
fn watch_in(
    feed: Feed,
    (stretch, since, to): Sound,
    (bph, sample_rate): (u32, u32),
    cfg: &StreamConfig,
) -> Result<Option<OtherRate>, AudioError> {
    let mut at_rate = cfg.clone();
    at_rate.analysis.bph = Some(bph);
    let sound = (stretch, since, to);
    let from = starts_at(feed, sound, (bph, sample_rate), &at_rate)?;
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

/// Reads a recording's sound from a sample on, as a recording of its own.
pub(crate) type ReadFrom<'a> = &'a dyn Fn(usize, &StreamConfig) -> Result<BeatLog, AudioError>;

/// Finds in `log`, `feed`'s sound read with `cfg`, each stretch another watch
/// is heard in at another beat rate ([`find`]), and leaves it out
/// ([`read_own`]).
pub(crate) fn find_and_leave_out(
    log: &mut BeatLog,
    cfg: &StreamConfig,
    feed: Feed,
    read_from: ReadFrom,
) -> Result<(), AudioError> {
    if log.bph == 0 || log.rate_guessed {
        return Ok(());
    }
    let read = Read {
        beats: &log.beats,
        bph: log.bph,
        lock_rate: crate::analysis::lock_rate_of(log),
        duration_s: log.duration_s,
        sample_rate: log.sample_rate,
    };
    let others = find(&read, cfg, feed)?;
    read_own(log, cfg, others, feed, read_from)
}

/// Leaves `others` out of `log` ([`leave_out`]). Where one of them ends before
/// the first beat heard of the take's own watch, the sound is read again at
/// the same rate from where that watch starts after the last such end
/// ([`starts_at`]). A read keeps the shape of the first beats it locks on to,
/// and timed on another watch's, a co-axial read up to 7 s/d and 1.5 ms of
/// beat error out (Norm 268 on #3702).
pub(crate) fn read_own(
    log: &mut BeatLog,
    cfg: &StreamConfig,
    others: Vec<OtherRate>,
    feed: Feed,
    read_from: ReadFrom,
) -> Result<(), AudioError> {
    let own = beating(&log.beats).first().map_or(0.0, |b| b.0);
    let before = others.iter().map(|o| o.to_s).filter(|&t| t <= own);
    if let Some(end_s) = before.reduce(f64::max) {
        let mut cfg = cfg.clone();
        cfg.analysis.bph = Some(log.bph);
        let fs = f64::from(log.sample_rate);
        let at = |t: f64| (t * fs).round() as usize;
        let sound = (at(end_s), at(own), at(log.duration_s));
        let start = starts_at(feed, sound, (log.bph, log.sample_rate), &cfg)?;
        // On the grid its sound is judged on, so those answers keep their
        // places.
        let every = crate::sound_answers::ANSWER_EVERY_S;
        let from_s = (start as f64 / fs / every).floor() * every;
        let from_s = from_s.max((end_s / every).ceil() * every);
        let mut again = read_from(at(from_s), &cfg)?;
        again.start_at(from_s);
        again.duration_s = log.duration_s;
        again.clipped_samples = log.clipped_samples;
        *log = again;
    }
    leave_out(log, others);
    Ok(())
}

/// Leaves each stretch of `others` out of `log`, and lists it in
/// [`BeatLog::other_rates`]: its beats were numbered at a rate that isn't
/// that watch's, so none of them, nor what was read from them, is kept.
pub(crate) fn leave_out(log: &mut BeatLog, others: Vec<OtherRate>) {
    log.other_rates = others;
    if log.other_rates.is_empty() {
        return;
    }
    let spans = spans(&log.other_rates);
    crate::session::mask_log(log, &spans);
    let kept = |t: f64| !crate::session::in_mask(&spans, t);
    log.snippets.retain(|s| kept(s.0));
    for at in [&mut log.jumps, &mut log.sided, &mut log.by_count] {
        at.retain(|&t| kept(t));
    }
}

/// Those of `rates` a reading from `from_s` to `to_s` holds sound of
/// outside the stretches `masked`, which it leaves out and names, each
/// with the seconds of that sound.
pub(crate) fn within(
    rates: &[OtherRate],
    masked: &[(f64, f64)],
    (from_s, to_s): (f64, f64),
) -> Vec<(OtherRate, f64)> {
    let masked = crate::session::with_holes(masked, &[]);
    let held = |o: &OtherRate| {
        let (a, b) = (o.from_s.max(from_s), o.to_s.min(to_s));
        let held_s = b - a - crate::session::masked_within(&masked, a, b);
        (a < b && held_s > 0.0).then_some((*o, held_s))
    };
    rates.iter().filter_map(held).collect()
}

/// Where each of `rates` starts and ends.
pub fn spans(rates: &[OtherRate]) -> Vec<(f64, f64)> {
    rates.iter().map(|o| (o.from_s, o.to_s)).collect()
}

#[cfg(test)]
#[path = "other_rate_tests.rs"]
mod tests;
