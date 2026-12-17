//! Hearing the microphone (#2236): the raw sound of a live input, on its
//! way to a sound output, as a watchmaker listens on a bench timegrapher's
//! headphones for a balance knocking or a hairspring rubbing.
//!
//! A live input's own audio callback hands each block of mono samples to
//! its [`Tap`] before anything else reads them, so what is heard is the
//! microphone as it came, before any filter. The tap holds them only while
//! an [`Ear`] is open on it, and never more than [`HEARING_LAG_S`] of
//! sound, so the sound heard stays close behind the watch. An output reads
//! them through [`Heard`] at its own rate, scaled by the volume. Nothing
//! here changes what is measured: the readings, the take and the saved
//! sound take the same blocks as before.
//!
//! The output itself is opened by `capture::hear` (the `capture` feature).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The most sound, in seconds, held between the microphone and the output.
/// An output whose clock runs slower than the input's falls behind by a
/// little each second; past this, the oldest sound is let go, so what is
/// heard stays within a fifth of a second of the watch. It is also room
/// for a Linux input's 100 ms reads (`capture::LIVE_READ_S`).
pub const HEARING_LAG_S: f64 = 0.2;

/// Why hearing can't start on an input that isn't live, such as a file:
/// only a microphone is heard.
pub const NOT_LIVE_TEXT: &str = "only a microphone can be heard";

/// The samples of `held` at `pos`, a position in samples, drawn as a
/// straight line between the two either side of it: the one resampling
/// rule for sound played out (`capture::play` and [`Heard`]). None when
/// the sample after `pos` hasn't come yet.
pub(crate) fn between(held: impl Fn(usize) -> Option<f32>, pos: f64) -> Option<f32> {
    let i = pos as usize;
    match (held(i), held(i + 1)) {
        (Some(a), Some(b)) => {
            let f = (pos - i as f64) as f32;
            Some(a + (b - a) * f)
        }
        _ => None,
    }
}

/// A live input's sound held for an output, between the input's audio
/// callback and the output's. Neither callback ever waits on the other:
/// each only tries the lock, and on a clash the input's block goes
/// unheard, or the output plays its next stretch from what it holds.
#[derive(Debug)]
pub struct Tap {
    queue: Mutex<VecDeque<f32>>,
    /// The [`Ear`] open on it, by its number, or 0 while none is: only
    /// then is sound held. Each ear opened gets a new number, so an ear
    /// let go late can't close the one opened after it.
    open: AtomicU64,
    /// The last ear's number.
    ears: AtomicU64,
    /// The volume, 0 to 1 times the microphone's, as f32 bits.
    gain: AtomicU32,
    /// The input's samples a second.
    rate: u32,
    /// Whether the sound heard goes through the USB whine filter (#3015).
    whine: AtomicBool,
    /// The r the reading's filter has found, as f64 bits; 0 for none yet.
    whine_r: AtomicU64,
    /// The sound heard's own filter, run on every block that comes, with
    /// the share of it in what is heard. Only the input's callback reaches it.
    monitor: Mutex<Monitor>,
    /// Sound went by that the monitor never saw (its lock was held): its
    /// lines' phases are stale, so the next it sees is after a cut
    /// (Vernon 228, Norm 161 on #3028).
    missed: AtomicBool,
}

/// The filter the microphone is heard through (#3015): its own
/// [`crate::whine::Canceller::following`], following the r the reading
/// found, so nothing is searched in the sound's own callback, and always
/// running on a live input, heard or not, so turning it on, or switching
/// the headphones to it, starts no ring and no warm-up (#3277); what is
/// heard fades between the sound as it came and the filtered sound over
/// [`WHINE_FADE_S`], so a switch makes no click. It never feeds a reading.
#[derive(Debug)]
struct Monitor {
    canceller: crate::whine::Canceller,
    /// The filtered sound's share of what is heard, 0 to 1.
    mix: f32,
}

/// How long, seconds, the sound heard takes to fade between the
/// microphone as it came and through the USB whine filter.
pub const WHINE_FADE_S: f64 = 0.02;

impl Monitor {
    /// `samples` as heard: each run through the filter, and faded toward
    /// it (`on`) or away from it by one step a sample.
    fn heard(&mut self, samples: &[f32], on: bool, step: f32) -> Vec<f32> {
        let filtered = self.canceller.filtered(samples);
        let target = if on { 1.0 } else { 0.0 };
        samples
            .iter()
            .zip(filtered)
            .map(|(&raw, f)| {
                self.mix = if self.mix < target {
                    (self.mix + step).min(target)
                } else {
                    (self.mix - step).max(target)
                };
                raw + (f - raw) * self.mix
            })
            .collect()
    }
}

impl Tap {
    /// A closed tap on an input of `rate` samples a second.
    pub(crate) fn new(rate: u32) -> Arc<Tap> {
        Arc::new(Tap {
            queue: Mutex::new(VecDeque::new()),
            open: AtomicU64::new(0),
            ears: AtomicU64::new(0),
            gain: AtomicU32::new(0f32.to_bits()),
            rate: rate.max(1),
            whine: AtomicBool::new(false),
            whine_r: AtomicU64::new(0),
            missed: AtomicBool::new(false),
            monitor: Mutex::new(Monitor {
                canceller: crate::whine::Canceller::following(f64::from(rate.max(1))),
                mix: 0.0,
            }),
        })
    }

    /// Hear the microphone through the USB whine filter, or as it came
    /// (#3015): faded over [`WHINE_FADE_S`] from the next block.
    pub fn set_usb_whine(&self, on: bool) {
        self.whine.store(on, Ordering::Relaxed);
    }

    /// The r the reading's USB whine filter found
    /// ([`crate::live::LiveAnalyzer::whine_ratio`]): what is heard follows
    /// the lines there from the next block. Until one is given nothing is
    /// taken out of what is heard.
    pub fn set_usb_whine_ratio(&self, r: f64) {
        self.whine_r.store(r.to_bits(), Ordering::Relaxed);
    }

    /// The most samples held: [`HEARING_LAG_S`] of the input's sound.
    fn cap(&self) -> usize {
        (HEARING_LAG_S * f64::from(self.rate)).ceil() as usize
    }

    /// Hold `samples` for the output, when an ear is open, letting go of
    /// the oldest past [`HEARING_LAG_S`]. Never waits: an audio callback
    /// mustn't.
    #[cfg_attr(not(feature = "capture"), allow(dead_code))]
    pub(crate) fn push(&self, samples: &[f32]) {
        let on = self.whine.load(Ordering::Relaxed);
        let step = (1.0 / (WHINE_FADE_S * f64::from(self.rate))) as f32;
        // Only this callback reaches the monitor, so the lock is free.
        let r = f64::from_bits(self.whine_r.load(Ordering::Relaxed));
        let heard = match self.monitor.try_lock() {
            Ok(mut m) => {
                // A gap: warmed again at the r it has before it takes
                // anything out, heard as it came meanwhile.
                if self.missed.swap(false, Ordering::Relaxed) {
                    m.canceller.cut_here();
                }
                if r > 0.0 {
                    m.canceller.follow(r);
                }
                m.heard(samples, on, step)
            }
            Err(_) => {
                self.missed.store(true, Ordering::Relaxed);
                return;
            }
        };
        // The filter runs with no ear open too, so a station switched to
        // is heard through a filter already warm (#3277), not the whine
        // for its warm-up.
        if self.open.load(Ordering::Acquire) == 0 {
            return;
        }
        if let Ok(mut q) = self.queue.try_lock() {
            q.extend(heard);
            let over = q.len().saturating_sub(self.cap());
            q.drain(..over);
        }
    }

    /// Move everything held to `out`, if the lock is free now.
    fn take_into(&self, out: &mut VecDeque<f32>) {
        if let Ok(mut q) = self.queue.try_lock() {
            out.extend(q.drain(..));
        }
    }

    fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }
}

/// The microphone being heard: while it lives, its input's [`Tap`] holds
/// the sound for an output. Dropping it stops the holding and lets go of
/// what was held. One at a time on an input: opening another takes the
/// tap over, and the one before then neither closes it nor is heard.
#[derive(Debug)]
pub struct Ear {
    tap: Arc<Tap>,
    /// This ear's number on the tap.
    id: u64,
}

impl Ear {
    /// Open `tap` at `volume` (0 to 1).
    pub(crate) fn open(tap: Arc<Tap>, volume: f32) -> Ear {
        if let Ok(mut q) = tap.queue.lock() {
            q.clear();
        }
        let id = tap.ears.fetch_add(1, Ordering::Relaxed) + 1;
        let ear = Ear { tap, id };
        ear.set_volume(volume);
        ear.tap.open.store(id, Ordering::Release);
        ear
    }

    /// How loud it is heard, from 0 (silent) to 1 (the microphone's own
    /// level), from the next stretch the output plays.
    pub fn set_volume(&self, volume: f32) {
        let v = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.tap.gain.store(v.to_bits(), Ordering::Relaxed);
    }

    /// The volume, 0 to 1.
    pub fn volume(&self) -> f32 {
        self.tap.gain()
    }

    /// The input's samples a second.
    pub fn rate(&self) -> u32 {
        self.tap.rate
    }

    /// What an output running at `out_rate` frames a second plays.
    pub fn heard(&self, out_rate: u32) -> Heard {
        Heard {
            tap: self.tap.clone(),
            ear: self.id,
            held: VecDeque::new(),
            pos: 0.0,
            step: f64::from(self.tap.rate) / f64::from(out_rate.max(1)),
        }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        let mine = self
            .tap
            .open
            .compare_exchange(self.id, 0, Ordering::AcqRel, Ordering::Acquire);
        if mine.is_err() {
            return;
        }
        if let Ok(mut q) = self.tap.queue.lock() {
            q.clear();
        }
    }
}

/// The microphone's sound as an output reads it: [`Heard::fill`] at the
/// start of each of the output's callbacks, then [`Heard::sample`] for each
/// frame.
#[derive(Debug)]
pub struct Heard {
    tap: Arc<Tap>,
    /// The number of the [`Ear`] it plays: it is heard only while that
    /// ear is the one open on the tap.
    ear: u64,
    /// The input's samples taken from the tap and not yet played past.
    held: VecDeque<f32>,
    /// Position in `held`, in input samples.
    pos: f64,
    /// Input samples per output frame.
    step: f64,
}

impl Heard {
    /// Take what the input has sent since the last call, keeping no more
    /// than [`HEARING_LAG_S`] of sound in hand.
    pub fn fill(&mut self) {
        if !self.heard() {
            return;
        }
        let done = self.pos as usize;
        self.held.drain(..done.min(self.held.len()));
        self.pos -= done as f64;
        self.tap.take_into(&mut self.held);
        let over = self.held.len().saturating_sub(self.tap.cap());
        if over > 0 {
            self.held.drain(..over);
            self.pos = 0.0;
        }
    }

    /// The next frame's sample, at the volume: silence while the sound
    /// for it hasn't come, and from the moment the [`Ear`] is let go.
    pub fn sample(&mut self) -> f32 {
        if !self.heard() {
            return 0.0;
        }
        let held = &self.held;
        match between(|i| held.get(i).copied(), self.pos) {
            Some(s) => {
                self.pos += self.step;
                (s * self.tap.gain()).clamp(-1.0, 1.0)
            }
            None => 0.0,
        }
    }

    /// Its ear is the one open on the tap.
    fn heard(&self) -> bool {
        self.tap.open.load(Ordering::Acquire) == self.ear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` frames as the output plays them, filling first.
    fn play(h: &mut Heard, n: usize) -> Vec<f32> {
        h.fill();
        (0..n).map(|_| h.sample()).collect()
    }

    fn ramp(n: usize) -> Vec<f32> {
        (0..n).map(|i| i as f32 / 1000.0).collect()
    }

    /// At 100% and the input's own rate, the output plays the microphone's
    /// samples as they came; each waits for the one after it.
    #[test]
    fn the_microphone_is_heard_as_it_came_at_full_volume() {
        let tap = Tap::new(48_000);
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        let x = ramp(100);
        tap.push(&x);
        let out = play(&mut h, 99);
        assert_eq!(out, x[..99].to_vec());
        // The last waits for its successor: silence, not a repeat.
        assert_eq!(h.sample(), 0.0);
        tap.push(&[0.5]);
        assert_eq!(play(&mut h, 1), vec![x[99]]);
    }

    /// The volume scales the sound heard, from the next stretch on, and
    /// keeps it within full scale.
    #[test]
    fn the_volume_scales_what_is_heard() {
        let tap = Tap::new(48_000);
        let ear = Ear::open(tap.clone(), 0.4);
        let mut h = ear.heard(48_000);
        tap.push(&[0.5, -0.25, 0.1, 0.0]);
        let out = play(&mut h, 2);
        assert!((out[0] - 0.2).abs() < 1e-6, "{out:?}");
        assert!((out[1] + 0.1).abs() < 1e-6, "{out:?}");
        ear.set_volume(0.0);
        assert_eq!(play(&mut h, 1), vec![0.0]);
        ear.set_volume(7.0);
        assert_eq!(ear.volume(), 1.0);
        ear.set_volume(f32::NAN);
        assert_eq!(ear.volume(), 0.0);
    }

    /// With the USB whine filter turned on (#3015) and the reading's r
    /// given, a whine tone heard goes, after the filter's warm-up and a
    /// fade of [`WHINE_FADE_S`] with no step in it; off, the sound is
    /// heard as it came again, after the same fade.
    #[test]
    fn the_whine_filter_fades_in_and_out_of_what_is_heard() {
        let tap = Tap::new(48_000);
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        let tone = |n: usize, from: usize| -> Vec<f32> {
            (from..from + n)
                .map(|i| (2.0 * std::f64::consts::PI * 4000.0 * i as f64 / 48_000.0).sin() as f32)
                .map(|v| 0.5 * v)
                .collect()
        };
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        // Off: as it came.
        let x = tone(4800, 0);
        tap.push(&x);
        let off = play(&mut h, 4799);
        assert_eq!(off, x[..4799].to_vec());
        // On, given the r the reading found (the tone is its 4 kHz line):
        // the tone goes once the filter is warmed and the fade is done.
        tap.set_usb_whine_ratio(1.0);
        tap.set_usb_whine(true);
        let mut heard = off;
        for k in 1..20 {
            tap.push(&tone(4800, 4800 * k));
            heard.extend(play(&mut h, 4800));
        }
        assert!(
            rms(&heard[heard.len() - 4800..]) < 0.005,
            "the tone is heard"
        );
        // No step: from one sample heard to the next moves no more than
        // the tone itself can (0.5 × 2π × 4 kHz / 48 kHz ≈ 0.26).
        let most = heard
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(most < 0.27, "a step of {most}");
        // Off again: back to the sound as it came after the fade.
        tap.set_usb_whine(false);
        for k in 20..22 {
            tap.push(&tone(4800, 4800 * k));
            heard.extend(play(&mut h, 4800));
        }
        let end = &heard[heard.len() - 2400..];
        assert!((rms(end) - 0.5 / 2f32.sqrt()).abs() < 0.01, "{}", rms(end));
    }

    /// Headphones off and on again mid-take (Vernon 228, Norm 161 on
    /// #3028): what is heard is never louder than the whine as it came,
    /// and the whine is gone again.
    #[test]
    fn headphones_off_and_on_never_hear_the_whine_louder() {
        let tap = Tap::new(48_000);
        let line = |n: usize, from: usize| -> Vec<f32> {
            (from..from + n)
                .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 4000.0 * i as f64 / 48_000.0).sin())
                .map(|v| v as f32)
                .collect()
        };
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let raw = 0.5 / 2f32.sqrt();
        tap.set_usb_whine_ratio(1.0);
        tap.set_usb_whine(true);
        let mut at = 0;
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        for _ in 0..30 {
            tap.push(&line(4800, at));
            play(&mut h, 4800);
            at += 4800;
        }
        tap.push(&line(4800, at));
        at += 4800;
        assert!(rms(&play(&mut h, 4800)) < 0.005, "settled");
        drop(h);
        drop(ear);
        // Not heard for a stretch that is no whole number of the line's
        // periods (12 samples).
        for n in [4800, 4800, 4807] {
            tap.push(&line(n, at));
            at += n;
        }
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        let mut heard = Vec::new();
        for _ in 0..20 {
            tap.push(&line(4800, at));
            heard.extend(play(&mut h, 4800));
            at += 4800;
        }
        for (i, b) in heard.chunks(4800).enumerate() {
            assert!(rms(b) <= raw * 1.01, "0.1 s block {i}: {} of {raw}", rms(b));
        }
        let end = rms(&heard[heard.len() - 4800..]);
        assert!(end < 0.05 * raw, "the whine goes again: {end}");
    }

    /// A station's tab switched to (#3277): its input, filtered and its r
    /// given while the headphones were on another, is heard with the
    /// whine gone from the first block, not the whine as it came for the
    /// filter's warm-up.
    #[test]
    fn a_station_switched_to_is_heard_filtered_at_once() {
        let tap = Tap::new(48_000);
        let line = |n: usize, from: usize| -> Vec<f32> {
            (from..from + n)
                .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 4000.0 * i as f64 / 48_000.0).sin())
                .map(|v| v as f32)
                .collect()
        };
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let raw = 0.5 / 2f32.sqrt();
        tap.set_usb_whine_ratio(1.0);
        tap.set_usb_whine(true);
        // 3 s unheard, a stretch that is no whole number of the line's
        // periods (12 samples) at its end.
        let mut at = 0;
        for n in [4800; 29].into_iter().chain([4807]) {
            tap.push(&line(n, at));
            at += n;
        }
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        tap.push(&line(4800, at));
        let first = rms(&play(&mut h, 4800));
        assert!(
            first < 0.05 * raw,
            "the first 0.1 s heard: {first} of {raw}"
        );
    }

    /// Letting go of the ear stops it: the output plays silence at once,
    /// and the input's sound is no longer held.
    #[test]
    fn hearing_stops_when_the_ear_is_let_go() {
        let tap = Tap::new(48_000);
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        tap.push(&ramp(10));
        drop(ear);
        assert!(play(&mut h, 10).iter().all(|&s| s == 0.0));
        tap.push(&[0.5; 10]);
        assert!(tap.queue.lock().unwrap().is_empty());
    }

    /// Nothing is held before an ear opens, so an ear opens on fresh
    /// sound.
    #[test]
    fn nothing_is_held_unheard() {
        let tap = Tap::new(48_000);
        tap.push(&[0.5; 100]);
        assert!(tap.queue.lock().unwrap().is_empty());
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        assert_eq!(play(&mut h, 1), vec![0.0]);
    }

    /// An output that falls behind hears the newest sound: at most
    /// HEARING_LAG_S is held, in the tap and in hand alike.
    #[test]
    fn what_is_heard_stays_close_behind_the_watch() {
        let tap = Tap::new(1000);
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(1000);
        let x = ramp(1000);
        tap.push(&x);
        let cap = (HEARING_LAG_S * 1000.0) as usize;
        assert_eq!(tap.queue.lock().unwrap().len(), cap);
        let out = play(&mut h, 1);
        assert_eq!(out, vec![x[1000 - cap]]);
        // In hand too: an output that took a block and fell behind.
        tap.push(&x);
        h.fill();
        assert!(h.held.len() <= cap, "{}", h.held.len());
        assert_eq!(h.sample(), x[1000 - cap]);
    }

    /// An output at another rate plays the sound drawn between the
    /// input's samples, at the input's speed: 48 kHz heard at 32 kHz
    /// steps 1.5 samples a frame.
    #[test]
    fn an_output_at_another_rate_hears_the_sound_resampled() {
        let tap = Tap::new(48_000);
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(32_000);
        tap.push(&ramp(10));
        let out = play(&mut h, 6);
        let want = [0.0, 0.0015, 0.003, 0.0045, 0.006, 0.0075];
        for (o, w) in out.iter().zip(want) {
            assert!((o - w).abs() < 1e-6, "{out:?}");
        }
        // The next fill keeps the place between samples.
        tap.push(&ramp(10)[..2]);
        let next = play(&mut h, 1)[0];
        assert!((next - 0.009).abs() < 1e-6, "{next}");
    }

    /// An ear let go late, after another opened on the same microphone
    /// (an output that was still opening when another was picked), leaves
    /// the new one heard, and is no longer heard itself.
    #[test]
    fn an_ear_let_go_late_leaves_the_next_heard() {
        let tap = Tap::new(48_000);
        let old = Ear::open(tap.clone(), 1.0);
        let mut was = old.heard(48_000);
        let new = Ear::open(tap.clone(), 1.0);
        let mut h = new.heard(48_000);
        drop(old);
        tap.push(&[0.5; 10]);
        h.fill();
        assert_eq!(h.sample(), 0.5);
        // The old output takes nothing from the new one, and is silent.
        tap.push(&[0.25; 10]);
        was.fill();
        assert_eq!(was.sample(), 0.0);
        assert!(was.held.is_empty());
        assert_eq!(tap.queue.lock().unwrap().len(), 10);
        // The new one let go closes the tap.
        drop(new);
        tap.push(&[0.5; 10]);
        assert!(tap.queue.lock().unwrap().len() <= 10);
        assert_eq!(h.sample(), 0.0);
    }

    /// Sound played is let go as the output goes on: steady sound, longer
    /// than HEARING_LAG_S, is heard once through, with no stretch heard
    /// again.
    #[test]
    fn steady_sound_is_heard_once_through() {
        let tap = Tap::new(1000);
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(1000);
        // Nonzero samples, so a frame that waited shows as silence.
        let x: Vec<f32> = (1..=500).map(|i| i as f32 / 1000.0).collect();
        let mut out = Vec::new();
        for block in x.chunks(50) {
            tap.push(block);
            out.extend(play(&mut h, 50));
        }
        // One frame waited, at the end of the first block, for the next
        // sample; the last sample still waits for its successor.
        let heard: Vec<f32> = out.into_iter().filter(|&s| s != 0.0).collect();
        assert_eq!(heard, x[..499]);
    }

    /// Letting go of the ear silences the output at once, even with sound
    /// still in hand.
    #[test]
    fn letting_go_silences_sound_in_hand() {
        let tap = Tap::new(48_000);
        let ear = Ear::open(tap.clone(), 1.0);
        let mut h = ear.heard(48_000);
        tap.push(&[0.5; 100]);
        assert_eq!(play(&mut h, 3), vec![0.5; 3]);
        assert!(!h.held.is_empty());
        drop(ear);
        assert_eq!(h.sample(), 0.0);
    }
}
