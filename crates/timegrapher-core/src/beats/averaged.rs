//! The beat rate guessed on evidence averaged over many oscillations
//! ([`guess`]), so a watch quieter than the noise on any one is heard.

use super::{GUESS_BEAT_ERROR_S, GUESS_SCORE_SHARE, STANDARD_BPH, STANDARD_REACH_S_PER_DAY};

/// The longest lag evidence is averaged to, s: every whole oscillation up
/// to it. Noise is not alike from one oscillation to the next and averages
/// away, while a watch's beats add up. Tried at 1, 2, 4, 5 and 8 s on the
/// synth watch at every standard rate, 6 to 20 dB: wrong guesses fall up
/// to 4 s and no further.
const REACH_S: f64 = 4.0;

/// The step an oscillation is looked for in, and a beat's two intervals
/// are split by, s, at the longest lag: a fraction of the 2 ms the sound
/// is smoothed over.
const STEP_S: f64 = 0.0005;

/// The least evidence told from noise, as a share of the sound's own
/// power, over [`super::GUESS_SPAN_S`] of sound. The best of any standard
/// rate reached 0.015 on 230 stretches of white noise and of an empty
/// stand; a 10 dB watch gives 0.021 and more. Noise that swells in time
/// is not told from a watch here: another empty stand's, five times a
/// second, gives 0.3 at 18,000 bph, and is left to the reading's verdict.
const CLEAR_SHARE: f64 = 0.02;

/// The share of a rate's score at which twice it is the guess instead.
/// Beats at one side only leave nothing half way between them, so twice
/// their rate scores only noise there; a watch whose one side is much
/// quieter scores there by its quieter side: 0.40 to 0.62 of its louder
/// side's in a recorded run-down, which guessed 14,400 for 28,800
/// (#2897). Where that score is not clear of noise itself
/// ([`CLEAR_SHARE`]), neither rate is told. Rates not one twice the other
/// share up to a third of their beats, so those keep
/// [`GUESS_SCORE_SHARE`].
const DOUBLE_SHARE: f64 = 0.4;

/// The rate the autocorrelation `ac` of `n` samples at `fs` tells, its
/// evidence averaged over the oscillations in [`REACH_S`]; none where
/// - the evidence is not clear of noise ([`CLEAR_SHARE`]), or that for
///   twice the rate leaves it in doubt ([`DOUBLE_SHARE`]);
/// - an oscillation at no standard rate has over twice the evidence, as
///   for a watch off every one of them; or
/// - the rates supported are not all subharmonics of one, as for two
///   watches at once.
pub(super) fn guess(ac: &[f64], n: usize, fs: f64) -> Option<u32> {
    let span_s = n as f64 / fs;
    // No further than half the sound, past which few beats overlap.
    let sound = Averaged {
        ac,
        fs,
        reach_s: REACH_S.min(span_s / 2.0),
    };
    let slowest = 7200.0 / f64::from(STANDARD_BPH[0]);
    if sound.reach_s < slowest {
        return None;
    }
    let scores = STANDARD_BPH.map(|b| (b, sound.score(7200.0 / f64::from(b))));
    let top = scores.iter().map(|s| s.1).fold(0.0, f64::max);
    // Noise averages down with the sound and the lags it is averaged over.
    let less = (super::GUESS_SPAN_S * REACH_S / (span_s * sound.reach_s)).sqrt();
    let clear = CLEAR_SHARE * less * ac[0];
    if top <= clear {
        return None;
    }
    let fastest = 7200.0 / f64::from(STANDARD_BPH[STANDARD_BPH.len() - 1]);
    if top < GUESS_SCORE_SHARE * sound.oscillation(fastest, slowest).1 {
        return None;
    }
    let supported = |s: &&(u32, f64)| s.1 >= GUESS_SCORE_SHARE * top;
    // Whether every rate supported is one of `bph`'s subharmonics.
    let holds = |bph: u32| {
        scores
            .iter()
            .filter(supported)
            .all(|s| bph.is_multiple_of(s.0))
    };
    let score = |bph: u32| scores.iter().find(|s| s.0 == bph).map_or(0.0, |s| s.1);
    let mut guess = scores.iter().filter(supported).map(|s| s.0).max()?;
    if !holds(guess) {
        return None;
    }
    while holds(2 * guess) && score(2 * guess) >= DOUBLE_SHARE * score(guess) {
        if score(2 * guess) <= clear {
            return None;
        }
        guess *= 2;
    }
    Some(guess)
}

/// An autocorrelation `ac` at `fs`, averaged over the whole oscillations
/// in `reach_s`.
struct Averaged<'a> {
    ac: &'a [f64],
    fs: f64,
    reach_s: f64,
}

impl Averaged<'_> {
    /// How many oscillations of `full` s are averaged.
    fn turns(&self, full: f64) -> usize {
        ((self.reach_s / full) as usize).max(1)
    }

    /// The mean at `lag` s past each oscillation of `full` s from the
    /// `first`.
    fn mean(&self, full: f64, first: usize, lag: f64) -> f64 {
        let turns = self.turns(full);
        let at = |i: usize| {
            let t = (i as f64 * full + lag) * self.fs;
            self.ac.get(t.round() as usize)
        };
        (first..first + turns).filter_map(at).sum::<f64>() / turns as f64
    }

    /// The oscillation between `from` and `to` s with the most evidence,
    /// and its evidence.
    fn oscillation(&self, from: f64, to: f64) -> (f64, f64) {
        let (mut full, mut most) = (from, (from, f64::NEG_INFINITY));
        while full <= to {
            let v = self.mean(full, 1, 0.0);
            if v > most.1 {
                most = (full, v);
            }
            full += STEP_S / self.turns(full) as f64;
        }
        most
    }

    /// Evidence for a watch whose oscillation is `full` s, as far off it
    /// as Auto reaches: for the oscillation and for the beat's two
    /// alternating intervals, as [`super::alternating_score`] weighs them
    /// on one oscillation.
    fn score(&self, full: f64) -> f64 {
        let off = STANDARD_REACH_S_PER_DAY / 86_400.0;
        let (full, whole) = self.oscillation(full * (1.0 - off), full * (1.0 + off));
        let half = |split: f64| self.mean(full, 0, full / 2.0 + split);
        let pair = (0..=(GUESS_BEAT_ERROR_S / STEP_S) as i64)
            .map(|i| i as f64 * STEP_S)
            .map(|split| half(split).min(half(-split)))
            .fold(f64::NEG_INFINITY, f64::max);
        (2.0 * pair - half(0.0)).min(whole)
    }
}

#[cfg(test)]
mod tests {
    use super::super::guess_bph;
    use crate::dsp::{envelope, EnvelopeConfig};
    use crate::synth::{generate, SynthConfig};

    /// The guess of 10.5 s of the synth watch of `c`.
    fn guess_of(c: SynthConfig) -> u32 {
        guess_of_wandering(c, |_| 0.0)
    }

    /// The same, its rate `rate_at` s/d at each second.
    fn guess_of_wandering(c: SynthConfig, rate_at: impl Fn(f64) -> f64) -> u32 {
        let c = SynthConfig {
            duration_s: 10.5,
            ..c
        };
        let x = generate(&c, |_| 280.0, rate_at).samples;
        let fs = f64::from(c.sample_rate);
        guess_bph(&envelope(&x, fs, &EnvelopeConfig::default()), fs)
    }

    /// A quiet watch, 10 to 11 dB, guesses its own rate: each rate's
    /// evidence is averaged over 4 s of oscillations ([`guess`]).
    /// On one oscillation noise can outscore the watch, as it did for
    /// 18,000 bph at 10 dB, seed 2 (#2902, #2907, #2914).
    #[test]
    fn a_quiet_watch_guesses_its_own_rate() {
        for bph in [18_000, 21_600, 28_800, 36_000] {
            for (snr_db, seed) in [(10.0, 1), (10.0, 2), (10.0, 3), (11.0, 4), (11.0, 5)] {
                let c = SynthConfig {
                    bph,
                    snr_db,
                    seed,
                    ..Default::default()
                };
                assert_eq!(guess_of(c), bph, "{bph} bph, {snr_db} dB, seed {seed}");
            }
        }
    }

    /// A watch at the end of Auto's reach guesses the standard rate it is
    /// in reach of: the oscillation is looked for that far off the rate.
    /// A 17,280 watch gaining 990 s/d guessed 18,000 (#2867).
    #[test]
    fn a_watch_far_off_its_rate_guesses_its_own() {
        for bph in [17_280, 18_000, 19_800, 28_800] {
            for rate_s_per_day in [-990.0, 990.0] {
                let c = SynthConfig {
                    bph,
                    rate_s_per_day,
                    snr_db: 12.0,
                    ..Default::default()
                };
                assert_eq!(guess_of(c), bph, "{bph} bph, {rate_s_per_day} s/d");
            }
        }
    }

    /// A quiet watch whose one side is half as loud guesses its own rate,
    /// not half of it, though what falls half way between the louder side's
    /// beats scores under half as much as they do ([`DOUBLE_SHARE`],
    /// #2897). In each of these the quieter side is lost to the check at
    /// twice the rate, so only that score tells it.
    #[test]
    fn a_watch_with_one_much_quieter_side_is_not_halved() {
        let quiet = [(28_800, 2), (28_800, 10), (28_800, 13), (36_000, 9)];
        for (bph, seed) in quiet {
            let mut c = SynthConfig {
                bph,
                snr_db: 12.0,
                seed,
                ..Default::default()
            };
            c.odd_gains = Some(c.sounds.map(|s| s.gain * 0.5));
            assert_eq!(guess_of(c), bph, "{bph} bph, seed {seed}");
        }
    }

    /// A watch whose period wanders by 3% keeps no evidence over 4 s of
    /// oscillations, and what is left there is noise: that names no rate,
    /// so the one oscillation that tells it is still asked. Taken as told,
    /// the noise named 12,000.
    #[test]
    fn a_watch_that_wanders_is_not_named_from_noise() {
        let c = SynthConfig {
            bph: 28_800,
            snr_db: 14.0,
            seed: 7,
            ..Default::default()
        };
        let wander = |t: f64| 3000.0 * (0.9 * t + 7.0).sin();
        assert_eq!(guess_of_wandering(c, wander), 28_800);
    }

    /// Where the rates supported are not all subharmonics of the fastest,
    /// the best scored is the guess. A 12,000 watch whose Tock is half as
    /// loud as its Tick also scores about half at 18,000, every third beat
    /// of which falls on a Tick.
    #[test]
    fn the_best_scored_of_unrelated_rates_is_the_guess() {
        for bph in [12_000, 14_400] {
            for seed in 1..=6 {
                let mut c = SynthConfig {
                    bph,
                    snr_db: 20.0,
                    seed,
                    ..Default::default()
                };
                c.odd_gains = Some(c.sounds.map(|s| s.gain * 0.5));
                assert_eq!(guess_of(c), bph, "{bph} bph, seed {seed}");
            }
        }
    }
}
