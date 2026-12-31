//! One station: an input and the take it records into (#1862, #3030).
//!
//! A station owns everything one input needs to record on its own, so
//! several record side by side and share nothing but the library and the
//! settings: the input's identity ([`Input`]: its name, endpoint id, and
//! whether another input has its name), the take being recorded (its
//! writer, clock log and `session.json`, a [`Recorder`]), and the gap rule
//! for its sound ([`GapWatch`]). What it hears is given back
//! ([`Heard`]) for the caller's own readings: a station reads no figure
//! and holds no beat rate, so each station's watch keeps its own lock.
//!
//! `timegrapher record` records through one; the desktop app reads its
//! microphones itself.

use crate::breaks::{GapWatch, Live};
use crate::capture::{Block, Event};
use crate::recorder::{Recorder, SessionInfo};
use std::path::{Path, PathBuf};

/// Who a station listens to: one input, told from every other by its
/// endpoint id where it has one (#2406).
#[derive(Debug, Clone)]
pub struct Input {
    /// The input's name, or a file's.
    pub label: String,
    /// The input's endpoint id; None for a file.
    pub device_id: Option<String>,
    /// Another input offered has this one's name
    /// ([`crate::capture::has_twin`]).
    pub twin: bool,
    pub sample_rate: u32,
    /// The input's own bits per sample.
    pub bits: u16,
    /// A file standing in for an input: its sound never goes through the
    /// gap rule, as a file loses none.
    pub is_file: bool,
}

/// What a station heard, in order, once it is kept in the take: its
/// sound, or a break before the next sound (the time lost left out).
#[derive(Debug)]
pub enum Heard {
    Sound(Block),
    Break(Live),
}

/// What one event from the input came to once through the gap rule:
/// what to keep in the take, in order ([`Station::keep`]).
#[derive(Debug, Default)]
pub struct Arrived {
    pub lives: Vec<Live>,
    /// The input ended, and everything the gap rule held back is in
    /// `lives`.
    pub ended: bool,
}

/// One input and its take.
pub struct Station {
    input: Input,
    take: Option<Recorder>,
    gaps: GapWatch,
    /// The frames the take records before it is full; None for no limit.
    want: Option<u64>,
    /// The frames written to the take.
    got: u64,
}

impl Station {
    pub fn new(input: Input) -> Station {
        let gaps = GapWatch::new(input.sample_rate);
        Station {
            input,
            take: None,
            gaps,
            want: None,
            got: 0,
        }
    }

    /// Start a take in a new folder under `parent`, named as
    /// [`Recorder::start`] names it, holding at most `seconds` of sound
    /// (None for no limit). `info` describes the watch; the input, its
    /// sample rate and bits are the station's own. Refused while a take
    /// is still being recorded.
    pub fn start(
        &mut self,
        parent: &Path,
        mut info: SessionInfo,
        seconds: Option<f64>,
    ) -> Result<&Path, String> {
        if let Some(rec) = &self.take {
            return Err(format!("{} is still being recorded", rec.dir().display()));
        }
        let want = seconds
            .map(|s| crate::capture::checked_sample_count(s, self.input.sample_rate))
            .transpose()?;
        info.device = self.input.label.clone();
        info.sample_rate = self.input.sample_rate;
        info.bits = self.input.bits;
        let mut rec =
            Recorder::start(parent, info).map_err(|e| format!("{}: {e}", parent.display()))?;
        if !self.input.is_file {
            rec.on_endpoint(self.input.device_id.clone(), self.input.twin)
                .and_then(|()| {
                    let id = self.input.device_id.as_deref();
                    rec.on_usb_port(id.and_then(crate::capture::usb_port))
                })
                .map_err(|e| format!("{}: {e}", rec.dir().display()))?;
        }
        self.gaps = GapWatch::new(self.input.sample_rate);
        self.want = want.map(|w| w as u64);
        self.got = 0;
        Ok(self.take.insert(rec).dir())
    }

    /// The temperature typed in for the take being recorded, kept with it as
    /// it stops ([`Recorder::set_typed_temperature_c`]).
    pub fn set_typed_temperature_c(&mut self, c: Option<f64>) {
        if let Some(rec) = &mut self.take {
            rec.set_typed_temperature_c(c);
        }
    }

    /// Seconds of sound in the take so far.
    pub fn recorded_s(&self) -> f64 {
        self.got as f64 / f64::from(self.input.sample_rate.max(1))
    }

    /// The take holds all the sound it was started for.
    pub fn full(&self) -> bool {
        self.want.is_some_and(|w| self.got >= w)
    }

    /// One event from the input: a live input's sound through the gap
    /// rule, which lets each block through once no break before it is in
    /// doubt (#689); a file's straight through. Nothing is kept until
    /// [`Station::keep`], so a caller that stops part way (the watch
    /// stopped, say) keeps nothing after that. An input's error is given
    /// back as it says it.
    pub fn arrive(&mut self, event: Event) -> Result<Arrived, String> {
        let file = self.input.is_file;
        let (lives, ended) = match event {
            Event::Audio(b) if file => (vec![Live::Block(b)], false),
            Event::Audio(b) => (self.gaps.push(b), false),
            Event::Lost(frames) => (self.gaps.lost(frames), false),
            Event::Glitch => (self.gaps.glitch(), false),
            Event::End => (self.gaps.finish(), true),
            Event::Error(e) => return Err(e),
        };
        Ok(Arrived { lives, ended })
    }

    /// Keep what the gap rule let through in the take: sound up to the
    /// take's limit, and a break noted where the sound stopped
    /// ([`Recorder::lost_at`]). None once the take is full.
    pub fn keep(&mut self, live: Live) -> Result<Option<Heard>, String> {
        let rec = self.take.as_mut().ok_or("no take is being recorded")?;
        // Nothing more is kept once the take is full, a break included.
        let room = self.want.map_or(u64::MAX, |w| w.saturating_sub(self.got));
        if room == 0 {
            return Ok(None);
        }
        let b = match live {
            Live::Block(b) => b,
            lost => {
                rec.lost_at(&lost);
                return Ok(Some(Heard::Break(lost)));
            }
        };
        let n = (b.samples.len() as u64).min(room) as usize;
        let b = Block {
            samples: match n == b.samples.len() {
                true => b.samples,
                false => b.samples[..n].to_vec(),
            },
            at: b.at,
        };
        rec.write(&b)
            .map_err(|e| format!("{}: {e}", rec.dir().display()))?;
        self.got += n as u64;
        Ok(Some(Heard::Sound(b)))
    }

    /// End the take and keep every hour of it as FLAC
    /// ([`Recorder::finish_as_flac`]): its folder. The station is then free
    /// for another take.
    pub fn stop(&mut self) -> Result<PathBuf, String> {
        let rec = self.take.take().ok_or("no take is being recorded")?;
        let dir = rec.dir().to_path_buf();
        rec.finish_as_flac(None)
            .map_err(|e| format!("{}: {e}", dir.display()))
    }
}

#[cfg(test)]
#[path = "station_tests.rs"]
mod tests;
