//! Find, run (#3030, S6b): every free microphone listens while one stand
//! wiggles, and their sound goes to [`super::find`].
//!
//! **The schedule is fixed.** A microphone's chance (the largest rise of
//! a quiet window as long as a move, [`super::find`]) grows with the quiet
//! it is taken from: about 1.1 dB from 4 s of quiet and 2.5 dB from 300 s
//! (Norm 206 on #3161). So Find always hears [`QUIET_BEFORE_S`] of quiet
//! before the first move and [`QUIET_AFTER_S`] after the last, and no
//! more, whatever else the microphones heard: the margin is set the same
//! way every time. The microphones open [`SLACK_S`] before that quiet and
//! close [`SLACK_S`] after it, so each has started and its last sound has
//! come in.
//!
//! **One clock for every microphone.** Each block of sound comes with the
//! time it arrived, the moves with when each was commanded and arrived,
//! all by the wall clock. A block arrives after its last sample was heard,
//! so a microphone's first sample is placed at the latest time all its
//! blocks allow ([`placed`]); every microphone's sound is then cut to the
//! same stretch, and the moves are given in seconds from its start. A
//! microphone whose sound doesn't cover the whole quiet either side is a
//! fault, never a shorter quiet.

use std::ops::Range;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::find::{find, Finding, MIN_MOVES};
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

/// One microphone's sound, block by block, each with the time it arrived.
#[derive(Clone, Debug)]
pub(crate) struct Sound {
    pub blocks: Vec<Block>,
    pub sample_rate: u32,
}

/// A microphone listening.
pub(crate) trait Listener {
    /// Everything heard since it opened; or why it can't be used: one
    /// stretch of sound can't hold a gap.
    fn heard(self: Box<Self>) -> Result<Sound, String>;
}

impl Listener for Capture {
    fn heard(self: Box<Self>) -> Result<Sound, String> {
        let mut blocks = Vec::new();
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Audio(b) => blocks.push(b),
                Event::Lost(n) => return Err(format!("it lost {n} frames of sound")),
                Event::Glitch => return Err("its sound glitched".into()),
                Event::Error(e) => return Err(e),
                Event::End => break,
            }
        }
        Ok(Sound {
            blocks,
            sample_rate: self.sample_rate,
        })
    }
}

/// Which of the microphones `mics` (input ids, in order) hears stand `id`:
/// each is opened with `open`, the stand wiggles [`WIGGLES`] times
/// between the quiet stretches, and [`find`] decides. Takes about 10 s:
/// call it off the screen's thread. The microphones close when it ends.
pub fn find_stand(
    id: &StandId,
    mics: &[&str],
    open: impl Fn(&str) -> Result<Capture, String>,
) -> Result<Finding, FindFault> {
    let mut listeners: Vec<Box<dyn Listener>> = Vec::new();
    for (input, mic) in mics.iter().enumerate() {
        let c = open(mic).map_err(|detail| FindFault::Listen { input, detail })?;
        listeners.push(Box::new(c));
    }
    listen(
        listeners,
        |n| pairing::wiggle_moves(id, n),
        std::thread::sleep,
    )
}

/// [`find_stand`] on microphones listening already: wait out the slack
/// and the quiet with `wait`, `wiggle` [`WIGGLES`] times (each move, there
/// and back, by the wall clock), wait again, and decide on the sound.
pub(crate) fn listen(
    listeners: Vec<Box<dyn Listener>>,
    wiggle: impl FnOnce(u32) -> Result<Vec<Range<SystemTime>>, WiggleFault>,
    mut wait: impl FnMut(Duration),
) -> Result<Finding, FindFault> {
    wait(Duration::from_secs_f64(SLACK_S + QUIET_BEFORE_S));
    let moves = wiggle(WIGGLES).map_err(FindFault::Wiggle)?;
    wait(Duration::from_secs_f64(QUIET_AFTER_S + SLACK_S));
    let sounds = (listeners.into_iter().enumerate())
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
            input,
            detail: detail.into(),
        });
    }
    let (audios, start) = aligned(&sounds, span);
    let moves: Vec<Range<f64>> = (moves.iter())
        .map(|m| m.start - start..m.end - start)
        .collect();
    let refs: Vec<&Audio> = audios.iter().collect();
    Ok(find(&refs, &moves))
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
fn short_of(sounds: &[Sound], span: &Range<f64>) -> Option<(usize, &'static str)> {
    sounds.iter().enumerate().find_map(|(i, s)| {
        let (first, x) = placed(s);
        let last = first + x.len() as f64 / f64::from(s.sample_rate.max(1));
        if first > span.start {
            Some((i, "it started late"))
        } else if last < span.end {
            Some((i, "its sound ended early"))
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
