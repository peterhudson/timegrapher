//! Find (#3030, S6a): which free microphone hears a stand. The stand
//! wiggles its rotation servo while every free microphone listens; the
//! microphone that hears the moves loudest, by a clear margin over the
//! next, is paired. With no clear margin: "Couldn't tell".
//!
//! **What is measured.** Each microphone's sound is band-passed to
//! [`BAND_HZ`] and cut into [`FRAME_S`] frames, each a level in dB. A
//! servo's move is heard between the watch's ticks, not over their peaks
//! (pre-build check 1 on #3030: the own microphone's median frame rose
//! 5 to 10 dB in 1-4 kHz while no wiggle frame passed the tick peaks), so
//! every figure is a median of frame levels. A microphone's *floor* is the
//! median level of its quiet frames (none within [`GUARD_S`] of a move).
//! A move's *rise* on it is the median level of the frames the move spans,
//! less the floor.
//!
//! **The margin is set from what Find hears, not typed in.** The quiet
//! sound is cut into windows as long as a move (in frames), and each
//! window's rise is worked out exactly as a move's is. The largest of
//! those, in size, is the microphone's *chance*: how far that figure
//! wanders on this microphone, in this room, with nothing moving. So:
//! - the loudest microphone must hear the moves above its own chance;
//! - it must be louder than every other microphone on every move (a
//!   door or a cough on one move can't carry a pairing);
//! - its rise must beat every other microphone's by more than both their
//!   chances together; the one that comes nearest is named the next.
//!
//! Anything less is "Couldn't tell", and the user pairs with Wiggle or the
//! menus. The app (S6b) moves one stand at a time and passes each move's
//! start and end, in seconds from the start of the sound it hands in.

use std::fmt;
use std::ops::Range;

use crate::audio::Audio;
use crate::dsp::median;
use crate::filter::{highpass4, lowpass4};

/// The band a move is heard in, Hz: where a servo's wiggle rose most over
/// the floor between ticks in pre-build check 1 (#3030,
/// issuecomment-7560809303: +5 to +10 dB median at 1-4 kHz, +1.5 to
/// +3 dB at 4-8 kHz).
pub(crate) const BAND_HZ: Range<f64> = 1000.0..4000.0;

/// The length of one frame, seconds: check 1's frame.
pub(crate) const FRAME_S: f64 = 0.05;

/// Frames this near a move, seconds, are neither the move nor quiet: the
/// servo is speeding up, settling or ringing.
pub(crate) const GUARD_S: f64 = 0.25;

/// Frames this near either end of the sound, seconds, are left out: the
/// band-pass starts up there.
pub(crate) const EDGE_S: f64 = 0.1;

/// The fewest moves Find decides on. A microphone that is no louder than
/// another is loudest on all of 6 moves by luck one time in 64.
pub(crate) const MIN_MOVES: usize = 6;

/// The fewest quiet windows each microphone needs to set its chance.
pub(crate) const MIN_QUIET_WINDOWS: usize = 10;

/// What one microphone heard.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Heard {
    /// The median level of its quiet frames, dB.
    pub floor_db: f64,
    /// Each move's rise over the floor, dB, in the order of the moves.
    pub rises_db: Vec<f64>,
    /// The median of `rises_db`.
    pub rise_db: f64,
    /// The largest rise, in size, of a quiet window as long as a move:
    /// what this microphone hears by chance, dB.
    pub chance_db: f64,
    /// How many quiet windows `chance_db` comes from.
    pub quiet_windows: usize,
}

/// Why Find couldn't tell. Inputs are by their place in the list given.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Doubt {
    /// No free microphone was given.
    NoMicrophone,
    /// Fewer than [`MIN_MOVES`] moves fell inside every microphone's sound.
    TooFewMoves { moves: usize },
    /// A microphone had too little quiet sound to set its chance.
    TooLittleQuiet { input: usize, windows: usize },
    /// The loudest microphone heard the moves no louder than its chance.
    NotHeard {
        input: usize,
        rise_db: f64,
        chance_db: f64,
    },
    /// The loudest microphone was not the loudest on every move.
    NotLoudestEveryMove {
        input: usize,
        other: usize,
        moves_lost: usize,
    },
    /// The loudest beat another microphone, `next`, by no more than their
    /// chances together.
    NoClearMargin {
        input: usize,
        next: usize,
        rise_db: f64,
        next_db: f64,
        margin_db: f64,
    },
}

/// The other microphone that came nearest to the margin, when there is
/// one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Next {
    pub input: usize,
    pub rise_db: f64,
    /// Both chances together: what the paired one beat it by more than.
    pub margin_db: f64,
}

/// The microphone Find paired.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pairing {
    pub input: usize,
    pub rise_db: f64,
    pub chance_db: f64,
    pub next: Option<Next>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Finding {
    Paired(Pairing),
    CouldntTell(Doubt),
}

impl Finding {
    /// The microphone paired, by its place in the list given.
    pub(crate) fn input(&self) -> Option<usize> {
        match self {
            Finding::Paired(p) => Some(p.input),
            Finding::CouldntTell(_) => None,
        }
    }
}

/// The words when Find couldn't tell, for the stand named `stand` (#3030,
/// "Pairing").
pub(crate) fn couldnt_tell_text(stand: &str) -> String {
    format!("Couldn't tell which microphone hears {stand}. Use Wiggle.")
}

/// Find's whole finding, in a line for the log: `names` are the
/// microphones' names in the order given. Figures to 0.1 dB.
pub(crate) struct Detail<'a> {
    pub finding: &'a Finding,
    pub names: &'a [&'a str],
}

impl fmt::Display for Detail<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |i: usize| self.names.get(i).copied().unwrap_or("?");
        match self.finding {
            Finding::Paired(p) => {
                write!(
                    f,
                    "{} hears it: the moves rose {:.1} dB over its floor (chance {:.1} dB)",
                    name(p.input),
                    p.rise_db,
                    p.chance_db
                )?;
                match &p.next {
                    Some(n) => write!(
                        f,
                        "; next {} {:.1} dB, margin {:.1} dB",
                        name(n.input),
                        n.rise_db,
                        n.margin_db
                    ),
                    None => Ok(()),
                }
            }
            Finding::CouldntTell(d) => match *d {
                Doubt::NoMicrophone => write!(f, "No free microphone to listen"),
                Doubt::TooFewMoves { moves } => write!(
                    f,
                    "Heard {moves} moves; {MIN_MOVES} are needed"
                ),
                Doubt::TooLittleQuiet { input, windows } => write!(
                    f,
                    "{} had {windows} quiet stretches; {MIN_QUIET_WINDOWS} are needed",
                    name(input)
                ),
                Doubt::NotHeard {
                    input,
                    rise_db,
                    chance_db,
                } => write!(
                    f,
                    "Loudest is {}, but the moves rose only {rise_db:.1} dB over its floor (chance {chance_db:.1} dB)",
                    name(input)
                ),
                Doubt::NotLoudestEveryMove {
                    input,
                    other,
                    moves_lost,
                } => write!(
                    f,
                    "Loudest is {}, but {} was louder on {moves_lost} moves",
                    name(input),
                    name(other)
                ),
                Doubt::NoClearMargin {
                    input,
                    next,
                    rise_db,
                    next_db,
                    margin_db,
                } => write!(
                    f,
                    "{} {rise_db:.1} dB and {} {next_db:.1} dB are within the margin of {margin_db:.1} dB",
                    name(input),
                    name(next)
                ),
            },
        }
    }
}

/// Which of `inputs` hears the stand that moved in `moves` (each move's
/// start and end, seconds from the start of every input's sound).
pub(crate) fn find(inputs: &[&Audio], moves: &[Range<f64>]) -> Finding {
    match hear(inputs, moves) {
        Ok(heard) => decide(&heard),
        Err(d) => Finding::CouldntTell(d),
    }
}

/// What each of `inputs` heard of `moves`, or why there is too little to
/// decide on.
pub(crate) fn hear(inputs: &[&Audio], moves: &[Range<f64>]) -> Result<Vec<Heard>, Doubt> {
    if inputs.is_empty() {
        return Err(Doubt::NoMicrophone);
    }
    let frames: Vec<usize> = inputs.iter().map(|a| usable_frames(a).end).collect();
    let last = frames.iter().copied().min().unwrap_or(0);
    let first = first_frame();
    // Moves that span frames inside every input's sound, each as the
    // frames it spans.
    let spans: Vec<Range<usize>> = moves
        .iter()
        .map(|m| spanned(m, first, last))
        .filter(|s| !s.is_empty())
        .collect();
    if spans.len() < MIN_MOVES {
        return Err(Doubt::TooFewMoves { moves: spans.len() });
    }
    let mut lens: Vec<f64> = spans.iter().map(|s| s.len() as f64).collect();
    let window = (median(&mut lens).round() as usize).max(1);
    inputs
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let levels = levels(a);
            let quiet: Vec<bool> = (0..levels.len())
                .map(|k| k >= first && is_quiet(k, moves))
                .collect();
            let floor_db = median_or_nan(
                levels
                    .iter()
                    .zip(&quiet)
                    .filter(|(_, q)| **q)
                    .map(|(l, _)| *l),
            );
            let rise = |r: Range<usize>| median_or_nan(levels[r].iter().copied()) - floor_db;
            let chances: Vec<f64> = quiet_windows(&quiet, window)
                .into_iter()
                .map(|r| rise(r).abs())
                .collect();
            if chances.len() < MIN_QUIET_WINDOWS {
                return Err(Doubt::TooLittleQuiet {
                    input: i,
                    windows: chances.len(),
                });
            }
            let rises_db: Vec<f64> = spans.iter().map(|s| rise(s.clone())).collect();
            let mut r = rises_db.clone();
            Ok(Heard {
                floor_db,
                rise_db: median(&mut r),
                chance_db: chances.iter().copied().fold(0.0, f64::max),
                quiet_windows: chances.len(),
                rises_db,
            })
        })
        .collect()
}

/// Find's rule on what each microphone heard (see the module's words).
pub(crate) fn decide(heard: &[Heard]) -> Finding {
    let Some(w) = loudest(heard) else {
        return Finding::CouldntTell(Doubt::NoMicrophone);
    };
    let h = &heard[w];
    if h.rise_db <= h.chance_db {
        return Finding::CouldntTell(Doubt::NotHeard {
            input: w,
            rise_db: h.rise_db,
            chance_db: h.chance_db,
        });
    }
    for (o, other) in heard.iter().enumerate().filter(|(o, _)| *o != w) {
        let lost = h
            .rises_db
            .iter()
            .zip(&other.rises_db)
            .filter(|(a, b)| a <= b)
            .count();
        if lost > 0 {
            return Finding::CouldntTell(Doubt::NotLoudestEveryMove {
                input: w,
                other: o,
                moves_lost: lost,
            });
        }
    }
    // The other microphone that comes nearest to the margin: the one each
    // rule is held against, and named as the next.
    let next = heard
        .iter()
        .enumerate()
        .filter(|(o, _)| *o != w)
        .map(|(o, other)| Next {
            input: o,
            rise_db: other.rise_db,
            margin_db: h.chance_db + other.chance_db,
        })
        .min_by(|a, b| slack(h, a).total_cmp(&slack(h, b)));
    if let Some(n) = &next {
        if slack(h, n) <= 0.0 {
            return Finding::CouldntTell(Doubt::NoClearMargin {
                input: w,
                next: n.input,
                rise_db: h.rise_db,
                next_db: n.rise_db,
                margin_db: n.margin_db,
            });
        }
    }
    Finding::Paired(Pairing {
        input: w,
        rise_db: h.rise_db,
        chance_db: h.chance_db,
        next,
    })
}

/// How far `h`'s rise beats `n`'s past their margin, dB.
fn slack(h: &Heard, n: &Next) -> f64 {
    h.rise_db - n.rise_db - n.margin_db
}

/// The microphone with the largest rise; the first of equals.
fn loudest(heard: &[Heard]) -> Option<usize> {
    heard
        .iter()
        .enumerate()
        .fold(None, |best: Option<(usize, f64)>, (i, h)| match best {
            Some((_, b)) if h.rise_db <= b => best,
            _ => Some((i, h.rise_db)),
        })
        .map(|(i, _)| i)
}

/// The first frame clear of the sound's start.
fn first_frame() -> usize {
    (EDGE_S / FRAME_S).ceil() as usize
}

/// The frames of `a` clear of both ends.
fn usable_frames(a: &Audio) -> Range<usize> {
    let end = ((a.duration() - EDGE_S) / FRAME_S).floor().max(0.0) as usize;
    first_frame()..end.max(first_frame())
}

/// The frames from `first` up to `last` that `m` overlaps.
fn spanned(m: &Range<f64>, first: usize, last: usize) -> Range<usize> {
    let lo = (m.start / FRAME_S).floor().max(0.0) as usize;
    let hi = (m.end / FRAME_S).ceil().max(0.0) as usize;
    lo.max(first)..hi.min(last).max(lo.max(first))
}

/// Whether frame `k` lies [`GUARD_S`] or more from every move.
fn is_quiet(k: usize, moves: &[Range<f64>]) -> bool {
    let (a, b) = (k as f64 * FRAME_S, (k + 1) as f64 * FRAME_S);
    moves
        .iter()
        .all(|m| b <= m.start - GUARD_S || a >= m.end + GUARD_S)
}

/// The quiet frames cut into windows of `len` frames: each run of quiet
/// frames from its start, a short end left out.
fn quiet_windows(quiet: &[bool], len: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut run = 0;
    for (k, q) in quiet.iter().enumerate() {
        run = if *q { run + 1 } else { 0 };
        if run == len {
            out.push(k + 1 - len..k + 1);
            run = 0;
        }
    }
    out
}

/// Each frame's level in [`BAND_HZ`], dB (of full scale squared), over the
/// usable frames' span; frames before the first usable one are kept so
/// a frame's index is its place in time.
fn levels(a: &Audio) -> Vec<f64> {
    let fs = f64::from(a.sample_rate);
    let mut x = a.samples.clone();
    highpass4(&mut x, fs, BAND_HZ.start);
    lowpass4(&mut x, fs, BAND_HZ.end);
    let per = (FRAME_S * fs).round() as usize;
    (0..usable_frames(a).end)
        .map(|k| {
            let f = x.get(k * per..(k + 1) * per).unwrap_or(&[]);
            let ms = f.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / f.len().max(1) as f64;
            10.0 * ms.max(1e-24).log10()
        })
        .collect()
}

fn median_or_nan(v: impl Iterator<Item = f64>) -> f64 {
    let mut w: Vec<f64> = v.collect();
    if w.is_empty() {
        f64::NAN
    } else {
        median(&mut w)
    }
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
