//! Find, run (#3030, S6b): every free microphone listens while one stand
//! wiggles, and their sound goes to [`super::find`].
//!
//! **The schedule is fixed.** A microphone's chance (the largest rise of
//! a quiet window as long as a move, [`super::find`]) grows with the quiet
//! it is taken from: about 1.1 dB from 4 s of quiet and 2.5 dB from 300 s
//! (Norm 206 on #3161). So Find always hears [`QUIET_BEFORE_S`] of quiet
//! before the first move and [`QUIET_AFTER_S`] after the last, and no
//! more, whatever else the microphones heard: the margin is set the same
//! way every time. The quiet starts [`SLACK_S`] after every microphone
//! has sent its first sound (waiting up to [`START_MAX_S`]), and they close
//! [`SLACK_S`] after it, so each has started and its last sound has come
//! in.
//!
//! **One clock for every microphone.** Each block of sound comes with the
//! time it arrived, the moves with when each was commanded and arrived,
//! all by the wall clock. A block arrives after its last sample was heard,
//! so a microphone's first sample is placed at the latest time all its
//! blocks allow ([`placed`]); every microphone's sound is then cut to the
//! same stretch, and the moves are given in seconds from its start. A
//! microphone whose sound doesn't cover the whole quiet either side is a
//! fault, never a shorter quiet.
//!
//! **A dead microphone is left out** (#3307). One that won't open, or
//! sends nothing in [`START_MAX_S`], is dropped before the quiet starts,
//! and Find listens on the rest: a computer's own analog input with
//! nothing plugged in can't stop Find for every stand. Which were dropped,
//! and why, comes back with the finding ([`Answer`]). Only with none left
//! is it a fault.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::find::{find, Doubt, Finding, Next, Pairing, MIN_MOVES};
use super::pairing::{self, StandId, WiggleFault};
use crate::audio::Audio;
use crate::capture::{Block, Capture, Event};

/// The quiet Find hears before a stand's first move, seconds: the
/// stretch the S6a tests set the margin from (`find_tests.rs`).
pub const QUIET_BEFORE_S: f64 = 4.0;

/// The quiet Find hears after a stand's last move, seconds.
pub const QUIET_AFTER_S: f64 = 2.0;

/// How long the microphones listen beyond the quiet each side, seconds:
/// longer than a live input's read on Linux
/// ([`crate::capture::LIVE_READ_S`], 0.1 s), so every microphone has
/// started before the quiet and its last block has come in after.
pub const SLACK_S: f64 = 0.5;

/// The wiggles a stand makes while Find listens: each is two moves, there
/// and back, so 8 moves, and Find decides on no fewer than
/// [`MIN_MOVES`] (6).
pub const WIGGLES: u32 = 4;

const _: () = assert!(2 * WIGGLES as usize >= MIN_MOVES);

/// The longest Find waits for a microphone's first sound before the
/// quiet starts, seconds: a microphone opened through the system's sound
/// server can take a second or more to send its first block (Walter 218
/// on #3181). One that sends nothing in this time is a fault.
pub const START_MAX_S: f64 = 5.0;

/// How often Find looks for every microphone's first sound, seconds.
pub const START_POLL_S: f64 = 0.05;

/// How many times Find looks for a first sound before it gives up.
fn start_polls() -> u32 {
    (START_MAX_S / START_POLL_S).round() as u32
}

/// Why Find couldn't listen to a stand, which isn't "Couldn't tell": a
/// microphone or the stand failed.
#[derive(Clone, Debug, PartialEq)]
pub enum FindFault {
    /// The stand didn't wiggle.
    Wiggle(WiggleFault),
    /// The microphone at `input`, in the list given, didn't open or lost
    /// sound while it listened.
    Listen { input: usize, detail: String },
}

/// What Find made of one stand, and the microphones it listened without.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The finding, its inputs by their place in the list given.
    pub finding: Finding,
    /// Each microphone dropped before the quiet, by its place in the list
    /// given, and why.
    pub dropped: Vec<(usize, String)>,
}

impl From<Finding> for Answer {
    fn from(finding: Finding) -> Answer {
        Answer {
            finding,
            dropped: Vec::new(),
        }
    }
}

/// One microphone's sound, block by block, each with the time it arrived.
#[derive(Clone, Debug)]
pub(crate) struct Sound {
    pub blocks: Vec<Block>,
    pub sample_rate: u32,
}

/// A microphone listening.
pub(crate) trait Listener {
    /// Whether its first sound has come in (or it has failed: that is
    /// told by [`Listener::heard`]).
    fn started(&mut self) -> bool;
    /// Everything heard since it opened; or why it can't be used: one
    /// stretch of sound can't hold a gap.
    fn heard(self: Box<Self>) -> Result<Sound, String>;
}

/// A live input, its blocks taken as they come.
struct Live {
    capture: Capture,
    blocks: Vec<Block>,
    fault: Option<String>,
}

impl Live {
    /// Take the blocks that have come in; the first fault stops it.
    fn drain(&mut self) {
        while self.fault.is_none() {
            match self.capture.rx.try_recv() {
                Ok(Event::Audio(b)) => self.blocks.push(b),
                Ok(Event::Lost(n)) => self.fault = Some(format!("it lost {n} frames of sound")),
                Ok(Event::Glitch) => self.fault = Some("its sound glitched".into()),
                Ok(Event::Error(e)) => self.fault = Some(e),
                Ok(Event::End) | Err(_) => break,
            }
        }
    }
}

impl Listener for Live {
    fn started(&mut self) -> bool {
        self.drain();
        !self.blocks.is_empty() || self.fault.is_some()
    }

    fn heard(mut self: Box<Self>) -> Result<Sound, String> {
        self.drain();
        match self.fault.take() {
            Some(e) => Err(e),
            None => Ok(Sound {
                blocks: std::mem::take(&mut self.blocks),
                sample_rate: self.capture.sample_rate,
            }),
        }
    }
}

/// Which of the microphones `mics` (input ids, in order) hears stand `id`:
/// each is opened with `open`, the stand wiggles [`WIGGLES`] times
/// between the quiet stretches, and [`find`] decides. One that won't open
/// is dropped. Takes about 10 s: call it off the screen's thread. The
/// microphones close when it ends. Once `stop` is set (the E-STOP), a
/// move under way stops where the stand is, its torque off, none starts,
/// and it ends at once with a fault.
pub fn find_stand(
    id: &StandId,
    mics: &[&str],
    stop: &Arc<AtomicBool>,
    open: impl Fn(&str) -> Result<Capture, String>,
) -> Result<Answer, FindFault> {
    let live = |m: &str| -> Result<Box<dyn Listener>, String> {
        Ok(Box::new(Live {
            capture: open(m)?,
            blocks: Vec::new(),
            fault: None,
        }))
    };
    opened(
        mics,
        live,
        |n| pairing::wiggle_moves(id, n, stop),
        |d| wait_unless(stop, d),
    )
}

/// Wait `d`, or until `stop` is set.
fn wait_unless(stop: &AtomicBool, d: Duration) {
    let began = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        let left = d.saturating_sub(began.elapsed());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(Duration::from_secs_f64(START_POLL_S)));
    }
}

/// [`find_stand`] with its microphones opened by `open`: each that won't
/// open is dropped, and [`listen`] hears the rest, its inputs given back
/// by their place in `mics`.
pub(crate) fn opened(
    mics: &[&str],
    open: impl Fn(&str) -> Result<Box<dyn Listener>, String>,
    wiggle: impl FnOnce(u32) -> Result<Vec<Range<SystemTime>>, WiggleFault>,
    wait: impl FnMut(Duration),
) -> Result<Answer, FindFault> {
    let mut listeners = Vec::new();
    let mut opened = Vec::new();
    let mut dropped = Vec::new();
    for (input, mic) in mics.iter().enumerate() {
        match open(mic) {
            Ok(l) => {
                opened.push(input);
                listeners.push(l);
            }
            Err(detail) => dropped.push((input, detail)),
        }
    }
    if let (true, Some((input, detail))) = (listeners.is_empty(), dropped.first()) {
        return Err(FindFault::Listen {
            input: *input,
            detail: detail.clone(),
        });
    }
    let found = listen(listeners, wiggle, wait);
    let to = |i: usize| opened.get(i).copied().unwrap_or(i);
    match found {
        Ok(f) => {
            dropped.extend(f.dropped.into_iter().map(|(i, d)| (to(i), d)));
            dropped.sort_by_key(|d| d.0);
            Ok(Answer {
                finding: renumbered(f.finding, to),
                dropped,
            })
        }
        Err(FindFault::Listen { input, detail }) => Err(FindFault::Listen {
            input: to(input),
            detail,
        }),
        Err(e) => Err(e),
    }
}

/// [`find_stand`] on microphones listening already: wait out the slack
/// and the quiet with `wait`, `wiggle` [`WIGGLES`] times (each move, there
/// and back, by the wall clock), wait again, and decide on the sound. One
/// that sends nothing in [`START_MAX_S`] is dropped; with none left, the
/// first of them is the fault.
pub(crate) fn listen(
    listeners: Vec<Box<dyn Listener>>,
    wiggle: impl FnOnce(u32) -> Result<Vec<Range<SystemTime>>, WiggleFault>,
    mut wait: impl FnMut(Duration),
) -> Result<Answer, FindFault> {
    // The quiet starts once every microphone is sending (Walter 218).
    let mut listeners: Vec<(usize, Box<dyn Listener>)> =
        listeners.into_iter().enumerate().collect();
    let mut polls = 0;
    let silent = loop {
        let silent: Vec<bool> = (listeners.iter_mut()).map(|(_, l)| !l.started()).collect();
        if !silent.contains(&true) || polls >= start_polls() {
            break silent;
        }
        wait(Duration::from_secs_f64(START_POLL_S));
        polls += 1;
    };
    let dropped: Vec<(usize, String)> = (listeners.iter().zip(&silent))
        .filter(|(_, s)| **s)
        .map(|((i, _), _)| (*i, format!("it sent no sound in {START_MAX_S:.0} s")))
        .collect();
    let mut silent = silent.into_iter();
    listeners.retain(|_| !silent.next().unwrap_or(false));
    if let (true, Some((input, detail))) = (listeners.is_empty(), dropped.first()) {
        return Err(FindFault::Listen {
            input: *input,
            detail: detail.clone(),
        });
    }
    let kept: Vec<usize> = listeners.iter().map(|(i, _)| *i).collect();
    let to = |i: usize| kept.get(i).copied().unwrap_or(i);
    wait(Duration::from_secs_f64(SLACK_S + QUIET_BEFORE_S));
    let moves = wiggle(WIGGLES).map_err(FindFault::Wiggle)?;
    wait(Duration::from_secs_f64(QUIET_AFTER_S + SLACK_S));
    let sounds = (listeners.into_iter())
        .map(|(input, l)| {
            l.heard()
                .map_err(|detail| FindFault::Listen { input, detail })
        })
        .collect::<Result<Vec<Sound>, FindFault>>()?;
    let moves: Vec<Range<f64>> = moves.iter().map(|m| secs(m.start)..secs(m.end)).collect();
    let span = match (moves.first(), moves.last()) {
        (Some(a), Some(b)) => a.start - QUIET_BEFORE_S..b.end + QUIET_AFTER_S,
        _ => 0.0..0.0,
    };
    if let Some((input, detail)) = short_of(&sounds, &span) {
        return Err(FindFault::Listen {
            input: to(input),
            detail,
        });
    }
    let (audios, start) = aligned(&sounds, span);
    let moves: Vec<Range<f64>> = (moves.iter())
        .map(|m| m.start - start..m.end - start)
        .collect();
    let refs: Vec<&Audio> = audios.iter().collect();
    Ok(Answer {
        finding: renumbered(find(&refs, &moves), to),
        dropped,
    })
}

/// `f` with each input `i` (by its place among the microphones heard)
/// given as `to(i)` (its place in the list given).
fn renumbered(f: Finding, to: impl Fn(usize) -> usize) -> Finding {
    match f {
        Finding::Paired(p) => Finding::Paired(Pairing {
            input: to(p.input),
            next: p.next.map(|n| Next {
                input: to(n.input),
                ..n
            }),
            ..p
        }),
        Finding::CouldntTell(d) => Finding::CouldntTell(match d {
            Doubt::TooLittleQuiet { input, windows } => Doubt::TooLittleQuiet {
                input: to(input),
                windows,
            },
            Doubt::NotHeard {
                input,
                rise_db,
                chance_db,
            } => Doubt::NotHeard {
                input: to(input),
                rise_db,
                chance_db,
            },
            Doubt::NotLoudestEveryMove {
                input,
                other,
                moves_lost,
            } => Doubt::NotLoudestEveryMove {
                input: to(input),
                other: to(other),
                moves_lost,
            },
            Doubt::NoClearMargin {
                input,
                next,
                rise_db,
                next_db,
                margin_db,
            } => Doubt::NoClearMargin {
                input: to(input),
                next: to(next),
                rise_db,
                next_db,
                margin_db,
            },
            d @ (Doubt::NoMicrophone | Doubt::TooFewMoves { .. }) => d,
        }),
    }
}

/// `t` in seconds since the Unix epoch.
fn secs(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// A microphone's sound in one piece, and the wall time of its first
/// sample, seconds since the Unix epoch: the latest time every block
/// allows (the least of the bounds), as each arrived after its last
/// sample was heard.
fn placed(s: &Sound) -> (f64, Vec<f32>) {
    let rate = f64::from(s.sample_rate.max(1));
    let mut samples = Vec::new();
    let mut first = f64::INFINITY;
    for b in &s.blocks {
        samples.extend_from_slice(&b.samples);
        first = first.min(secs(b.at) - samples.len() as f64 / rate);
    }
    (first, samples)
}

/// The first microphone (by its place in the list) whose sound doesn't
/// cover all of `span`, and why: Find decides only on the whole fixed
/// quiet, never on less (Norm 211 on #3181).
fn short_of(sounds: &[Sound], span: &Range<f64>) -> Option<(usize, String)> {
    sounds.iter().enumerate().find_map(|(i, s)| {
        let (first, x) = placed(s);
        let last = first + x.len() as f64 / f64::from(s.sample_rate.max(1));
        if first > span.start {
            Some((i, format!("it started {:.1} s late", first - span.start)))
        } else if last < span.end {
            Some((i, format!("its sound ended {:.1} s early", span.end - last)))
        } else {
            None
        }
    })
}

/// Every microphone's sound over `span` (wall seconds since the Unix
/// epoch), each cut to the stretch all of them heard, and that stretch's
/// start: the moves are given in seconds from it. With no stretch every
/// microphone heard, each sound is empty.
pub(crate) fn aligned(sounds: &[Sound], span: Range<f64>) -> (Vec<Audio>, f64) {
    let placed: Vec<(f64, Vec<f32>, f64)> = (sounds.iter())
        .map(|s| {
            let (first, samples) = placed(s);
            (first, samples, f64::from(s.sample_rate.max(1)))
        })
        .collect();
    let start = (placed.iter()).fold(span.start, |a, (first, _, _)| a.max(*first));
    let end = (placed.iter()).fold(span.end, |a, (first, x, rate)| {
        a.min(first + x.len() as f64 / rate)
    });
    let audios = (placed.iter().zip(sounds))
        .map(|((first, x, rate), s)| {
            let samples = match end > start {
                true => {
                    let k0 = (((start - first) * rate).round().max(0.0) as usize).min(x.len());
                    let k1 = (k0 + ((end - start) * rate).round() as usize).min(x.len());
                    x[k0..k1].to_vec()
                }
                false => Vec::new(),
            };
            Audio {
                samples,
                sample_rate: s.sample_rate,
            }
        })
        .collect();
    (audios, start)
}

/// Of the microphones Find paired, stand by stand (by their place in the
/// list given), each kept only where no other stand was paired with it:
/// two stands heard loudest on one microphone pair with neither, as one of
/// them is wrong.
pub fn one_each(paired: &[Option<usize>]) -> Vec<Option<usize>> {
    paired
        .iter()
        .map(|p| p.filter(|i| paired.iter().filter(|q| **q == Some(*i)).count() == 1))
        .collect()
}

#[cfg(test)]
#[path = "find_run_tests.rs"]
mod tests;
