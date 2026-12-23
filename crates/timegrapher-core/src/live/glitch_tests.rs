//! Live after an input glitch that loses a beat and counts no time
//! (#3500).

use super::*;
use crate::synth::{generate, SynthConfig};

const GLITCH_S: f64 = 22.026;
const BEAT_S: f64 = 0.125;

/// A steady watch at `snr_db` with `lost_s` of its sound lost at
/// [`GLITCH_S`]: the sound heard, and the sample the glitch is at.
fn glitched(snr_db: f64, seed: u64, lost_s: f64) -> (Vec<f32>, usize) {
    let cfg = SynthConfig {
        duration_s: 48.0,
        rate_s_per_day: 0.0,
        snr_db,
        seed,
        ..Default::default()
    };
    let x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let at = |t: f64| (t * 48_000.0).round() as usize;
    let cut = at(GLITCH_S);
    ([&x[..cut], &x[at(GLITCH_S + lost_s)..]].concat(), cut)
}

/// The good beats after the glitch in `beats`, all numbered on the side
/// the beats before it are on by the watch's own count.
fn beats_after_on_their_side(beats: &[Beat]) -> usize {
    let sides: Vec<(bool, i64)> = beats
        .iter()
        .filter(|b| b.is_good())
        .map(|b| {
            let after = b.time > GLITCH_S;
            let t = b.time + if after { BEAT_S } else { 0.0 };
            let k = ((t - 0.05) / BEAT_S).round() as i64;
            (after, (b.index - k).rem_euclid(2))
        })
        .collect();
    let wrong = sides.iter().filter(|s| s.1 != sides[0].1).count();
    assert_eq!(wrong, 0, "beats on the wrong side");
    sides.iter().filter(|s| s.0).count()
}

/// At 16 dB the beats are kept by their timing, which is judged on the
/// sound since the glitch: live finds no jump but there, and every beat
/// past it keeps its side. The beats of the 10 s that takes are filled in,
/// and the saved take has them too.
///
/// With seed 13 a pass hears the watch by its signal figure within those
/// 10 s and the passes after it don't: they are filled in too, with no
/// second jump (Vernon 412).
#[test]
fn a_glitch_that_loses_one_beat_is_one_jump() {
    for seed in [14, 11, 13] {
        let (sound, cut) = glitched(16.0, seed, BEAT_S);
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default());
        for b in sound[..cut].chunks(4800) {
            live.push(b);
        }
        live.skip(0.0);
        for b in sound[cut..].chunks(4800) {
            live.push(b);
        }
        let far = live.jumps().iter().filter(|&&t| t > GLITCH_S + 1.0);
        assert_eq!(far.count(), 0, "seed {seed}: {:?}", live.jumps());
        assert!(live.sides_known_at(42.0), "seed {seed}");
        assert!(beats_after_on_their_side(live.beats()) > 180, "seed {seed}");
        let name = format!("glitch-{seed}");
        let saved = super::pause_sides_tests::read_take(&name, &sound, 48_000, &[GLITCH_S]);
        assert!(beats_after_on_their_side(&saved.beats) > 180, "seed {seed}");
        for beats in [live.beats(), &saved.beats] {
            let waited = beats.iter().filter(|b| b.time > 22.3 && b.time < 32.0);
            assert!(waited.count() > 70, "seed {seed}");
        }
    }
}

/// A loud watch (30 dB) goes on being read across the glitch as it was
/// before the timing was judged since it (Norm 262 on #3500): with
/// nothing lost it always has a rate, with half a beat lost it is without
/// one for 4.0 s and with a beat lost for 0.5 s.
#[test]
fn a_loud_watch_waits_no_longer_after_a_glitch() {
    for (lost_s, wait) in [(0.0, 0), (0.06, 40), (BEAT_S, 5)] {
        let (sound, cut) = glitched(30.0, 1, lost_s);
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default());
        for b in sound[..cut].chunks(4800) {
            live.push(b);
        }
        live.skip(0.0);
        let mut without = 0;
        for b in sound[cut..].chunks(4800) {
            live.push(b);
            without += usize::from(live.reading(10.0).rate_s_per_day.is_none());
        }
        assert!(
            without <= wait,
            "{lost_s} s lost: {without} tenths, not {wait}"
        );
    }
}
