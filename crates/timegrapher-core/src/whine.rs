//! Reduce USB whine (#3015): narrow notches on the steady tones some USB
//! watch stands add, 1 kHz apart (the USB full-speed frame rate).
//!
//! The filter is applied once, to the sound the beat engine reads, live
//! and saved alike: a take read with it is read through [`Notches`] run
//! forward from its first sample, with its state carried across blocks,
//! chunks, parts and breaks, so a live reading and the saved take's read
//! the same samples. Never filtered: the saved sound, its peak and
//! clipping checks, and the USB-line clock ([`crate::usbclock`]), which
//! reads the very tones this takes out.

use crate::filter::{Biquad, RING_CHECK};
use serde::{Deserialize, Serialize};

/// The filter a take's beats are read through, as its session file keeps
/// it: absent is off, so a take kept before it reads as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsbWhine {
    /// The sound as it came.
    #[default]
    Off,
    /// Preset 1: a notch [`NOTCH_WIDTH_HZ`] wide at each of
    /// [`NOTCH_STEP_HZ`] × 1 to [`NOTCH_COUNT`] below half the sample rate.
    V1,
}

impl UsbWhine {
    /// Whether the sound is filtered.
    pub fn is_off(&self) -> bool {
        *self == UsbWhine::Off
    }

    /// `x`, a recording from its first sample at `fs` samples a second,
    /// as the beats are read from it: filtered, or as it came when off.
    pub fn heard(self, x: &[f32], fs: f64) -> std::borrow::Cow<'_, [f32]> {
        match self.notches(fs) {
            Some(mut n) => std::borrow::Cow::Owned(n.filtered(x)),
            None => std::borrow::Cow::Borrowed(x),
        }
    }

    /// The filter for sound at `fs` samples a second, from its first
    /// sample; none when off.
    pub fn notches(self, fs: f64) -> Option<Notches> {
        match self {
            UsbWhine::Off => None,
            UsbWhine::V1 => Some(Notches::v1(fs)),
        }
    }
}

/// The tones' spacing, Hz: the USB full-speed frame rate.
pub const NOTCH_STEP_HZ: f64 = 1000.0;

/// How many tones of the comb are notched, from [`NOTCH_STEP_HZ`] up.
pub const NOTCH_COUNT: u32 = 8;

/// Each notch's width, Hz, the same at every tone: Q = f / width, as
/// FFmpeg's `bandreject=f=F:t=h:w=20` (its alpha is sin(w0) · w / 2f).
pub const NOTCH_WIDTH_HZ: f64 = 20.0;

/// A cascade of notches run forward over a stream, in order of frequency,
/// in f64, its state carried from one block to the next: the same output
/// whatever size of block the sound comes in.
#[derive(Debug, Clone)]
pub struct Notches {
    sections: Vec<(Biquad, [f64; 4])>,
    /// Samples filtered so far: where the ring floor is looked at.
    at: u64,
}

impl Notches {
    /// Preset [`UsbWhine::V1`] at `fs` samples a second: a tone at or
    /// above half the sample rate is skipped.
    pub fn v1(fs: f64) -> Self {
        let sections = (1..=NOTCH_COUNT)
            .map(|k| f64::from(k) * NOTCH_STEP_HZ)
            .take_while(|&f| f < fs / 2.0)
            .map(|f| (Biquad::notch(fs, f, f / NOTCH_WIDTH_HZ), [0.0; 4]))
            .collect();
        Notches { sections, at: 0 }
    }

    /// How many tones are notched.
    pub fn count(&self) -> usize {
        self.sections.len()
    }

    /// Filter `x`, the samples after those filtered so far, in place.
    pub fn run(&mut self, x: &mut [f32]) {
        for v in x.iter_mut() {
            if self.at.is_multiple_of(RING_CHECK as u64) {
                for (_, st) in &mut self.sections {
                    Biquad::floor_causal(st);
                }
            }
            let mut y = *v as f64;
            for (b, st) in &mut self.sections {
                y = b.causal(y, st);
            }
            *v = y as f32;
            self.at += 1;
        }
    }

    /// [`Self::run`] on a copy of `x`.
    pub fn filtered(&mut self, x: &[f32]) -> Vec<f32> {
        let mut y = x.to_vec();
        self.run(&mut y);
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const FS: f64 = 48_000.0;

    fn tone(f: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * PI * f * i as f64 / FS).sin() as f32)
            .collect()
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// The cascade's gain at `f` Hz, dB, from its coefficients.
    fn gain_db(n: &Notches, fs: f64, f: f64) -> f64 {
        let w = 2.0 * PI * f / fs;
        let (c1, s1, c2, s2) = (w.cos(), -w.sin(), (2.0 * w).cos(), -(2.0 * w).sin());
        let mut g = 1.0;
        for (b, _) in &n.sections {
            let [b0, b1, b2, a1, a2] = b.coefficients();
            let num = (b0 + b1 * c1 + b2 * c2).hypot(b1 * s1 + b2 * s2);
            let den = (1.0 + a1 * c1 + a2 * c2).hypot(a1 * s1 + a2 * s2);
            g *= num / den;
        }
        20.0 * g.log10()
    }

    /// Each section is the RBJ notch with alpha = sin(w0) · 20 / 2f
    /// (FFmpeg's `bandreject t=h w=20`), in order of frequency.
    #[test]
    fn the_coefficients_are_the_closed_form() {
        for fs in [44_100.0, 48_000.0] {
            let n = Notches::v1(fs);
            for (k, (b, _)) in n.sections.iter().enumerate() {
                let f = (k + 1) as f64 * 1000.0;
                let w0 = 2.0 * PI * f / fs;
                let alpha = w0.sin() * 20.0 / (2.0 * f);
                let a0 = 1.0 + alpha;
                let want = [
                    1.0 / a0,
                    -2.0 * w0.cos() / a0,
                    1.0 / a0,
                    -2.0 * w0.cos() / a0,
                    (1.0 - alpha) / a0,
                ];
                for (g, w) in b.coefficients().iter().zip(want) {
                    assert!((g - w).abs() < 1e-15, "{fs} {f}: {g} against {w}");
                }
            }
        }
    }

    /// At each centre the cascade passes nothing (under −100 dB); midway
    /// between two tones it is within 0.01 dB of the sound as it came.
    #[test]
    fn the_centres_go_and_the_midpoints_stay() {
        for fs in [44_100.0, 48_000.0] {
            let n = Notches::v1(fs);
            for k in 1..=8 {
                let f = k as f64 * 1000.0;
                assert!(gain_db(&n, fs, f) < -100.0, "{fs} {f}");
                let mid = gain_db(&n, fs, f + 500.0);
                assert!(mid.abs() < 0.01, "{fs} {}: {mid} dB", f + 500.0);
            }
        }
    }

    /// Each notch's −3 dB width: a nominal 20 Hz, not pre-warped, so a
    /// little under it and narrower at the top (Norm on #3015: 19.9 Hz at
    /// 1 kHz and 16.5 Hz at 8 kHz at 48 kHz; 15.9 Hz at 8 kHz at 44.1
    /// kHz), the same order at every tone: not a fixed Q, which would cut
    /// far wider at 8 kHz.
    #[test]
    fn each_notch_is_a_nominal_twenty_hertz_wide() {
        let width = |fs: f64, f0: f64| {
            let n = Notches::v1(fs);
            let edge = |dir: f64| {
                let (mut lo, mut hi) = (0.0, 50.0);
                for _ in 0..60 {
                    let m = (lo + hi) / 2.0;
                    if gain_db(&n, fs, f0 + dir * m) < -3.0103 {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                lo
            };
            edge(1.0) + edge(-1.0)
        };
        for (fs, f0, want) in [
            (48_000.0, 1000.0, 19.9),
            (48_000.0, 8000.0, 16.5),
            (44_100.0, 8000.0, 15.9),
        ] {
            let w = width(fs, f0);
            assert!((w - want).abs() < 0.1, "{fs} {f0}: {w} Hz");
        }
    }

    /// A tone of the comb run through the filter, sample by sample, is
    /// gone once the notch has settled; one between two tones is not.
    #[test]
    fn a_tone_run_through_it_goes_and_one_between_stays() {
        let n = FS as usize * 2;
        let left_db = |f: f64| {
            let mut x = tone(f, n);
            Notches::v1(FS).run(&mut x);
            20.0 * (rms(&x[n / 2..]) / (0.5f64).sqrt()).log10()
        };
        for k in 1..=8 {
            let db = left_db(k as f64 * 1000.0);
            assert!(db < -60.0, "{k} kHz left at {db} dB");
        }
        for f in [2500.0, 9000.0] {
            let db = left_db(f);
            assert!(db.abs() < 0.01, "{f} Hz moved {db} dB");
        }
    }

    /// A tone at or above half the sample rate is skipped: at 16 kHz the
    /// comb stops at 7 kHz; at 44.1 kHz all eight are there.
    #[test]
    fn tones_at_or_past_half_the_rate_are_skipped() {
        assert_eq!(Notches::v1(16_000.0).count(), 7);
        assert_eq!(Notches::v1(44_100.0).count(), 8);
        assert_eq!(Notches::v1(8_000.0).count(), 3);
    }

    /// Off filters nothing; preset 1 does.
    #[test]
    fn off_gives_no_filter() {
        assert!(UsbWhine::Off.notches(FS).is_none());
        assert_eq!(UsbWhine::V1.notches(FS).map(|n| n.count()), Some(8));
    }

    /// Sound passed in blocks of any size comes out the same, to the bit,
    /// as the whole of it run at once: the state is carried.
    #[test]
    fn any_block_size_gives_the_same_samples() {
        let mut s = 7u64;
        let x: Vec<f32> = (0..20_000)
            .map(|_| {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
                ((s >> 33) as f32 / (1u64 << 31) as f32) - 0.5
            })
            .collect();
        let whole = Notches::v1(FS).filtered(&x);
        for size in [1, 100, 128, 257, 1024] {
            let mut f = Notches::v1(FS);
            let mut out = Vec::new();
            for c in x.chunks(size) {
                out.extend(f.filtered(c));
            }
            assert!(
                out.iter()
                    .zip(&whole)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "blocks of {size}"
            );
        }
        assert!(whole.iter().zip(&x).any(|(a, b)| a != b));
    }

    /// The setting's words in a session file.
    #[test]
    fn the_setting_is_kept_as_a_word() {
        #[derive(Serialize, Deserialize)]
        struct S {
            usb_whine: UsbWhine,
        }
        let t = toml::to_string(&S {
            usb_whine: UsbWhine::V1,
        })
        .unwrap();
        assert_eq!(t.trim(), r#"usb_whine = "v1""#);
        let s: S = toml::from_str(r#"usb_whine = "off""#).unwrap();
        assert!(s.usb_whine.is_off());
    }
}
