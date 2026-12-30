//! How loud the sound around the beats is (#4750): what tells a silence the
//! watch could have been heard in from one under a fan or a vacuum cleaner.

use crate::filter;
use crate::measure::{RATE_WINDOW_S, RATE_WINDOW_STEP_S};
use std::sync::Arc;

/// The length each level is taken over, seconds.
const BLOCK_S: f64 = 0.005;
/// The share of a window's blocks no louder than its floor: beats, knocks and
/// single words fill a small part of a window and hardly move it, where
/// steady noise raises it (Norm 268 on #4750).
const QUIETEST: f64 = 0.3;

/// The floor of each 10 s window of the sound heard, one every 5 s from the
/// start of the audio clock: the RMS after the beats' high-pass that the
/// quietest [`QUIETEST`] of its 5 ms blocks lie under. NaN where none of it
/// was heard.
#[derive(Debug, Clone, Default)]
pub(super) struct Floors {
    windows: Arc<Vec<f32>>,
    /// The sound of the 5 s being heard, which 5 s of the clock it is, and
    /// the levels of the 5 s before.
    sound: Vec<f32>,
    at: u64,
    before: Vec<f32>,
}

impl Floors {
    pub(super) fn windows(&self) -> &Arc<Vec<f32>> {
        &self.windows
    }

    /// Hear on: `samples` from sample `start` of the clock, read over
    /// `highpass_hz` as the beats are. Sound lost before them has no levels.
    pub(super) fn push(&mut self, mut samples: &[f32], start: u64, fs: f64, highpass_hz: f64) {
        let step = (RATE_WINDOW_STEP_S * fs).round() as u64;
        let mut now = start;
        self.close_to(now / step, fs, highpass_hz);
        while !samples.is_empty() {
            let left = (step - now % step) as usize;
            let (part, later) = samples.split_at(left.min(samples.len()));
            self.sound.extend_from_slice(part);
            samples = later;
            now += part.len() as u64;
            self.close_to(now / step, fs, highpass_hz);
        }
    }

    /// Take the levels of every 5 s before the one numbered `at`.
    fn close_to(&mut self, at: u64, fs: f64, highpass_hz: f64) {
        while self.at < at {
            filter::highpass4(&mut self.sound, fs, highpass_hz);
            let block = (BLOCK_S * fs) as usize;
            let level = |b: &[f32]| (b.iter().map(|v| v * v).sum::<f32>() / b.len() as f32).sqrt();
            let levels: Vec<f32> = self.sound.chunks_exact(block.max(1)).map(level).collect();
            self.sound.clear();
            if self.at + 1 >= (RATE_WINDOW_S / RATE_WINDOW_STEP_S) as u64 {
                self.before.extend_from_slice(&levels);
                Arc::make_mut(&mut self.windows).push(floor(&mut self.before));
            }
            self.before = levels;
            self.at += 1;
        }
    }
}

/// The level [`QUIETEST`] of `levels` lie under.
fn floor(levels: &mut [f32]) -> f32 {
    let Some(last) = levels.len().checked_sub(1) else {
        return f32::NAN;
    };
    let i = (QUIETEST * last as f64) as usize;
    *levels.select_nth_unstable_by(i, f32::total_cmp).1
}

#[cfg(test)]
mod tests {
    use super::super::tests::steady_live;
    use super::*;
    use crate::synth::Rng;

    /// Noise raises the floor by as much as it is louder, a beat eight times
    /// a second doesn't, sound lost has none, and cut into any blocks it is
    /// the same.
    #[test]
    fn noise_raises_the_floor_and_beats_do_not() {
        let fs = 48_000.0;
        let mut rng = Rng::new(3);
        let mut noise = |s: usize, level: f64| -> Vec<f32> {
            (0..s * 48_000)
                .map(|_| (level * rng.normal()) as f32)
                .collect()
        };
        let quiet = noise(20, 0.001);
        let mut beats = noise(20, 0.001);
        for (i, v) in beats.iter_mut().enumerate() {
            if i % 6000 < 480 {
                *v *= 100.0;
            }
        }
        let loud = noise(20, 0.003);
        let whole = [quiet, beats, loud].concat();
        let mut f = Floors::default();
        f.push(&whole, 0, fs, 1500.0);
        let end = whole.len() as u64;
        // 20 s lost, then heard again.
        f.push(&whole[..480_000], end + 960_000, fs, 1500.0);
        let w = f.windows();
        assert_eq!(w.len(), 17);
        let near = |i: usize, times: f32| (w[i] / w[0] / times - 1.0).abs() < 0.1;
        assert!(near(1, 1.0) && near(5, 1.0) && near(9, 3.0), "{w:?}");
        assert!(w[12].is_nan() && w[13].is_nan() && near(15, 1.0), "{w:?}");
        let mut cut = Floors::default();
        for (i, b) in whole.chunks(7_777).enumerate() {
            cut.push(b, i as u64 * 7_777, fs, 1500.0);
        }
        assert_eq!(cut.windows()[..], w[..11]);
    }

    /// A low hum, as mains makes, raises no floor: the beats are read over it.
    #[test]
    fn a_low_hum_raises_no_floor() {
        let mut rng = Rng::new(3);
        let mut quiet: Vec<f32> = (0..960_000)
            .map(|_| (0.001 * rng.normal()) as f32)
            .collect();
        let floor = |sound: &[f32]| {
            let mut f = Floors::default();
            f.push(sound, 0, 48_000.0, 1500.0);
            f.windows()[1]
        };
        let was = floor(&quiet);
        for (i, v) in quiet.iter_mut().enumerate() {
            *v += 0.1 * (std::f32::consts::TAU * 100.0 * (i % 48_000) as f32 / 48_000.0).sin();
        }
        assert!((floor(&quiet) / was - 1.0).abs() < 0.1);
    }

    /// The template built again, the sound read again takes over with every
    /// floor.
    #[test]
    fn a_template_built_again_keeps_the_floors() {
        let (mut l, sound) = steady_live(100.0, 0.0);
        for s in sound.chunks(48_000) {
            l.push(s);
        }
        assert!(l.template_switch_s().is_some());
        let mut whole = Floors::default();
        whole.push(&sound, 0, 48_000.0, 1500.0);
        assert_eq!(l.floors()[..], whole.windows()[..]);
    }

    /// The beat rate changed and set back brings the reading held back: it
    /// goes on with every floor.
    #[test]
    fn a_reading_taken_back_keeps_the_floors() {
        let (mut l, sound) = steady_live(100.0, 0.0);
        let (start, rest) = sound.split_at(960_000);
        let (first, more) = rest.split_at(480_000);
        l.push(start);
        l.set_bph(Some(21_600));
        l.push(first);
        l.set_bph(None);
        l.push(more);
        let mut whole = Floors::default();
        whole.push(&sound, 0, 48_000.0, 1500.0);
        assert_eq!(l.floors()[..], whole.windows()[..]);
        assert_eq!(l.floors().len(), 19);
    }
}
