//! Sound that waited in the computer. Windows hands a microphone's sound
//! over at the computer's own pace, a block at a time, so what a card whose
//! clock runs a little fast heard beyond that waits, and once it makes a
//! block it comes too, early (#4754). No sound is missing there. But
//! between two such blocks the sound follows the computer's clock and not
//! the card's, so a clock log of it is a staircase: see
//! [`crate::clock::ClockFit::across`].

use crate::recorder::GLITCH_SPAN_S;
use std::collections::VecDeque;

/// How much a block's arrival may vary, seconds, when a block that waited is
/// told ([`Arrivals`]): above the 0.84 ms the arrivals in a 3 h take on
/// Windows spread over (#4754). Less sound than this lost in the very block
/// that brings what had waited isn't told.
pub const ARRIVAL_JITTER_S: f64 = 0.0015;

/// A live input's blocks as they arrive, to tell the ones that bring sound
/// that had waited.
#[derive(Debug, Clone)]
pub struct Arrivals {
    rate: f64,
    /// The frames by the last block's end.
    frames: u64,
    /// The blocks in the last [`GLITCH_SPAN_S`] of sound.
    lately: VecDeque<Arrived>,
}

/// A block: the frames by its end, its own, and how far ahead of the clock
/// all the sound was then, seconds.
#[derive(Debug, Clone, Copy)]
struct Arrived {
    end: u64,
    frames: u64,
    ahead_s: f64,
}

impl Arrivals {
    pub fn new(rate: u32) -> Arrivals {
        Arrivals {
            rate: f64::from(rate.max(1)),
            frames: 0,
            lately: VecDeque::new(),
        }
    }

    /// Take a block of `frames`, by whose end the sound was `ahead_s` ahead
    /// of the clock (from any start). Whether it brings sound that had
    /// waited, with none missing: it is a whole block, the longest of late,
    /// further ahead than any in the second before, less
    /// [`ARRIVAL_JITTER_S`]. Lost sound puts it behind. Just after a loss the
    /// blocks come late, and the next on time only looks early, so the second
    /// holds blocks from before the loss too; never without a whole second.
    pub fn push(&mut self, frames: u64, ahead_s: f64) -> bool {
        let heard_s = self.frames as f64 / self.rate;
        let best = self.lately.iter().map(|b| b.ahead_s).reduce(f64::max);
        let longest = self.lately.iter().map(|b| b.frames).fold(frames, u64::max);
        let need = (longest as f64 / self.rate - ARRIVAL_JITTER_S).max(ARRIVAL_JITTER_S);
        self.frames += frames;
        let end = self.frames;
        self.lately.push_back(Arrived {
            end,
            frames,
            ahead_s,
        });
        let span = (GLITCH_SPAN_S * self.rate) as u64;
        while self.lately.front().is_some_and(|b| end - b.end >= span) {
            self.lately.pop_front();
        }
        heard_s >= GLITCH_SPAN_S && best.is_some_and(|best| ahead_s - best >= need)
    }
}

/// A block that brought sound that had waited: the audio second at its end,
/// and its length, seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waited {
    pub audio_s: f64,
    pub block_s: f64,
}

/// The line a clock log keeps for a block of `frames` that waited, `end`
/// frames into the take by its end: a comment, which every reader of a log
/// skips ([`crate::clock::parse_log`]).
pub fn log_line(frames: u64, end: u64) -> String {
    format!("# waited,{frames},{end}")
}

/// Whether the input with id `id` ([`crate::capture::InputDevice::id`])
/// hands its sound over at the computer's pace: any on Windows (#4769).
/// That is known from one microphone (#4754). One that didn't would read the
/// same rate, with too wide a ±.
pub fn paced(id: Option<&str>) -> bool {
    id.is_some_and(|id| id.starts_with("wasapi:"))
}

/// The line that begins the clock log of a [`paced`] input, whose blocks are
/// of `frames`: a [`log_line`] at the take's start, before any block
/// waited. Without it a log with no block that waited reads as if the card
/// kept the computer's time (#4769).
pub fn pace_line(frames: u64) -> String {
    log_line(frames, 0)
}

/// The blocks a clock log says waited ([`log_line`]), and at 0 s that its
/// sound comes so ([`pace_line`]), its frames at `sample_rate`.
pub fn in_log(text: &str, sample_rate: u32) -> Vec<Waited> {
    let rate = f64::from(sample_rate.max(1));
    text.lines()
        .filter_map(|l| {
            let (frames, end) = l.trim().strip_prefix("# waited,")?.split_once(',')?;
            let s = |v: &str| v.parse::<u64>().ok().map(|f| f as f64 / rate);
            Some(Waited {
                audio_s: s(end)?,
                block_s: s(frames)?,
            })
        })
        .collect()
}
