//! A station's live view while Settings › Stations is open (#3247): what
//! its microphone hears, read for the station's card and kept nowhere.
//!
//! - **Heard** ([`TapWatch`]): a tap on the microphone, so the card that
//!   lights up names the station a microphone belongs to.
//! - **Its beat** ([`Scope::tick_db`]): the Tick profile in dB, read by the
//!   live engine ([`LiveAnalyzer`]) through the input's Reduce USB Whine as
//!   it is now.
//! - **The whine** ([`Scope::whine`], [`whine_words`]): while the filter
//!   looks for the lines, the seconds left of its first block
//!   ([`whine::BLOCK_S`]), then whether it found them.
//!
//! Every time here is sound time, counted in the samples pushed, so a
//! stalled input holds the view as it was.

use crate::analysis::AnalysisConfig;
use crate::live::{LiveAnalyzer, LiveConfig};
use crate::profile::TickProfile;
use crate::whine::{self, UsbWhine};
use std::collections::VecDeque;

/// A block's loudest [`TAP_WINDOW_S`] of sound energy this far over the
/// median of the last [`HEARD_MEDIAN_S`] of stretches' loudest is a tap,
/// dB. At 6 dB Norm 235 found every tap on five real takes Heard and
/// nothing else (12 caught 8 of 182, #3248); on energy Norm 259 found
/// every 20 ms tap Heard with the watch's peaks from −20 dBFS to full
/// scale, and a watch alone at most 3.9 dB over (#3337).
pub const HEARD_OVER_DB: f64 = 6.0;
/// ... and its peak at least this loud, dBFS, so a click in silence
/// isn't one.
pub const HEARD_FLOOR_DBFS: f64 = -30.0;
/// The stretches a tap is judged against, seconds of sound before it.
pub const HEARD_MEDIAN_S: f64 = 2.0;
/// A card shows Heard this long after the tap, seconds.
pub const HEARD_HOLD_S: f64 = 1.5;
/// The sound energy a tap is judged by is the mean square over this
/// long, seconds of sound (Norm 259, #3337). A sample can't go over full
/// scale, so a tap's peak can't stand far over beats near it; its energy
/// can, as a tap fills more of the window than a tick. Longer than a tap
/// or a tick, and shorter than the closest beats (83 ms at 43,200 bph),
/// so one window never holds two beats.
pub const TAP_WINDOW_S: f64 = 0.05;
/// The stretches are this long, seconds, each holding its loudest
/// [`TAP_WINDOW_S`] of energy: the level meter's hold, so every stretch
/// of a ticking watch holds a beat (one at 14,400 bph and up) and the
/// median is its beats' level, not the quiet between.
pub const PEAK_S: f64 = 0.5;
/// A card whose microphone failed to open tries it again after this
/// long, seconds, while its page is open (#3306).
pub const RETRY_S: f64 = 2.0;

/// The sound kept to read the beat again at once when the filter is
/// turned off, seconds: the live engine's first window of beats and the
/// profile's span after it.
const KEPT_S: f64 = 8.0;

/// The foot of the beat picture, dB from the profile's peak.
pub const FLOOR_DB: f32 = -60.0;

/// Whether a microphone was just tapped: the Heard rule (#3247, #3337).
#[derive(Debug, Clone)]
pub struct TapWatch {
    fs: f64,
    /// Samples pushed.
    n: u64,
    /// Sound time pushed, seconds: `n` over the rate, so it never drifts.
    t: f64,
    /// The squares of the last [`TAP_WINDOW_S`] of samples, a ring, the
    /// next to go at `at`, and their sum.
    squares: Vec<f64>,
    at: usize,
    sum: f64,
    /// The stretch being gathered: where it ends and its loudest energy.
    ends: f64,
    loudest: f64,
    /// The last [`HEARD_MEDIAN_S`] of finished stretches' loudest
    /// energies, dB.
    stretches: VecDeque<f64>,
    /// Heard until this sound time.
    until: f64,
}

impl TapWatch {
    pub fn new(sample_rate: u32) -> TapWatch {
        let fs = f64::from(sample_rate);
        TapWatch {
            fs,
            n: 0,
            t: 0.0,
            squares: vec![0.0; ((TAP_WINDOW_S * fs).round() as usize).max(1)],
            at: 0,
            sum: 0.0,
            ends: PEAK_S,
            loudest: f64::NEG_INFINITY,
            stretches: VecDeque::new(),
            until: f64::NEG_INFINITY,
        }
    }

    /// Take in a block of sound. It is a tap when its loudest
    /// [`TAP_WINDOW_S`] of energy stands [`HEARD_OVER_DB`] over the
    /// median of the stretches' before it, once [`HEARD_MEDIAN_S`] of
    /// them are in, and its peak is at least [`HEARD_FLOOR_DBFS`].
    pub fn push(&mut self, x: &[f32]) {
        let peak = crate::capture::Level::of(x).peak_dbfs;
        let energy = self.loudest_energy_db(x);
        self.n += x.len() as u64;
        self.t = self.n as f64 / self.fs;
        let full = (HEARD_MEDIAN_S / PEAK_S).round() as usize;
        if self.stretches.len() == full {
            let mut v: Vec<f64> = self.stretches.iter().copied().collect();
            let median = crate::dsp::median(&mut v);
            if energy >= median + HEARD_OVER_DB && peak >= HEARD_FLOOR_DBFS {
                self.until = self.t + HEARD_HOLD_S;
            }
        }
        self.loudest = self.loudest.max(energy);
        while self.t >= self.ends {
            self.stretches.push_back(self.loudest);
            if self.stretches.len() > full {
                self.stretches.pop_front();
            }
            self.loudest = f64::NEG_INFINITY;
            self.ends += PEAK_S;
        }
    }

    /// The highest mean square of the last [`TAP_WINDOW_S`] of sound at
    /// any sample of `x`, dB; samples before the first count as silence.
    fn loudest_energy_db(&mut self, x: &[f32]) -> f64 {
        let mut top = 0.0f64;
        for &v in x {
            let sq = f64::from(v) * f64::from(v);
            self.sum += sq - self.squares[self.at];
            self.squares[self.at] = sq;
            self.at += 1;
            if self.at == self.squares.len() {
                // Summed afresh once a window, so rounding never builds up.
                self.at = 0;
                self.sum = self.squares.iter().sum();
            }
            top = top.max(self.sum);
        }
        10.0 * (top / self.squares.len() as f64).log10()
    }

    /// Whether a tap was heard in the last [`HEARD_HOLD_S`].
    pub fn heard(&self) -> bool {
        self.t < self.until
    }
}

/// Reduce USB Whine on a station's beat view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Whine {
    Off,
    /// Looking for the lines: whole seconds left of the first block.
    Finding(u32),
    Reduced,
    NotFound,
}

/// The line under a station's beat for `w` (Hugh 197, #3248): it names
/// the whine only where the filter has read something about it. `unlock`
/// is whether the beat has its Unlock marked, for where a whine would
/// show.
pub fn whine_words(w: Whine, unlock: bool) -> String {
    match w {
        Whine::Off if unlock => {
            "Its beat, live. A USB whine would show as ripples before the unlock.".into()
        }
        Whine::Off => "Its beat, live. A USB whine would show as ripples along the floor.".into(),
        Whine::Finding(s) => format!("Finding the whine · {s} s"),
        Whine::Reduced => "✓ Whine reduced. Its beat, live, without it.".into(),
        Whine::NotFound => "No whine found on this input. Its beat, live.".into(),
    }
}

/// How far the countdown has gone with `left_s` to go, 0 to 1, for its
/// ring.
pub fn whine_done(left_s: f64) -> f32 {
    (1.0 - left_s / whine::BLOCK_S).clamp(0.0, 1.0) as f32
}

/// A station's beat as its card draws it: the Tick profile in dB from
/// its peak, held to [`FLOOR_DB`], a point every `step_ms`, and the
/// unlock the engine found on it, ms from its first point.
#[derive(Debug, Clone, PartialEq)]
pub struct BeatDb {
    pub db: Vec<f32>,
    pub step_ms: f64,
    pub unlock_at_ms: Option<f64>,
}

/// One station's live view: its taps, its beat and the whine filter.
pub struct Scope {
    fs: u32,
    taps: TapWatch,
    live: LiveAnalyzer,
    whine: UsbWhine,
    /// Sound time the filter was turned on at, seconds.
    whine_from: f64,
    /// The last [`KEPT_S`] of sound as it came.
    kept: VecDeque<f32>,
    /// The Tick profile shown, kept while a new engine has none yet.
    shown: Option<TickProfile>,
}

impl Scope {
    pub fn new(sample_rate: u32, whine_on: bool) -> Scope {
        let whine = match whine_on {
            true => UsbWhine::V2,
            false => UsbWhine::Off,
        };
        Scope {
            fs: sample_rate,
            taps: TapWatch::new(sample_rate),
            live: engine(sample_rate, whine),
            whine,
            whine_from: 0.0,
            kept: VecDeque::new(),
            shown: None,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.fs
    }

    /// Take in a block of sound as it came.
    pub fn push(&mut self, x: &[f32]) {
        self.taps.push(x);
        self.live.push_without_waiting(x);
        self.kept.extend(x);
        let most = (KEPT_S * f64::from(self.fs)) as usize;
        let over = self.kept.len().saturating_sub(most);
        self.kept.drain(..over);
        if let Some(p) = &self.live.tick_profiles()[0] {
            self.shown = Some(p.clone());
        }
    }

    /// Read through Reduce USB Whine from now (`on`), or as the sound came.
    /// Off reads the sound kept again at once; on starts the filter's
    /// first block now, the beat shown until then as it was.
    pub fn set_whine(&mut self, on: bool) {
        if on != self.whine.is_off() {
            return;
        }
        self.whine_from = self.taps.t;
        if on {
            self.whine = UsbWhine::V2;
            self.live = engine(self.fs, self.whine);
            return;
        }
        self.whine = UsbWhine::Off;
        self.live = engine(self.fs, self.whine);
        let kept: Vec<f32> = self.kept.iter().copied().collect();
        self.live.push_without_waiting(&kept);
        self.shown = self.live.tick_profiles()[0].clone();
    }

    /// The r the filter found ([`LiveAnalyzer::whine_ratio`]), for the
    /// headphones to follow (#3271); none while it is off or still
    /// finding.
    pub fn whine_ratio(&self) -> Option<f64> {
        match self.whine.is_off() {
            true => None,
            false => self.live.whine_ratio(),
        }
    }

    /// Whether a tap was heard ([`TapWatch`]).
    pub fn heard(&self) -> bool {
        self.taps.heard()
    }

    /// The filter's state, and the seconds left of its first block.
    pub fn whine(&self) -> (Whine, f64) {
        if self.whine.is_off() {
            return (Whine::Off, 0.0);
        }
        let left = whine::BLOCK_S - (self.taps.t - self.whine_from);
        let w = match (self.live.whine_ratio(), left > 0.0) {
            (Some(_), _) => Whine::Reduced,
            (None, true) => Whine::Finding(left.ceil() as u32),
            (None, false) => Whine::NotFound,
        };
        (w, left.max(0.0))
    }

    /// The Tick profile in dB from its peak ([`BeatDb`]); none before the
    /// engine has one.
    pub fn tick_db(&self) -> Option<BeatDb> {
        let p = self.shown.as_ref()?;
        let top = p.median.iter().copied().fold(0.0f32, f32::max);
        (top > 0.0).then(|| BeatDb {
            db: (p.median.iter())
                .map(|v| (20.0 * (v / top).max(1e-6).log10()).max(FLOOR_DB))
                .collect(),
            step_ms: p.step_ms,
            unlock_at_ms: p.unlock_ms.map(|u| u - p.t0_ms),
        })
    }
}

/// The live engine on Auto, read through `whine`.
fn engine(fs: u32, whine: UsbWhine) -> LiveAnalyzer {
    let cfg = LiveConfig {
        analysis: AnalysisConfig {
            usb_whine: whine,
            ..AnalysisConfig::default()
        },
        ..LiveConfig::default()
    };
    LiveAnalyzer::new(fs, cfg)
}

#[cfg(test)]
#[path = "station_scope_tests.rs"]
mod tests;
