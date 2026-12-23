//! Live after an input glitch that loses a beat and counts no time
//! (#3500), on Auto and with the beat rate set (#3715).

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

/// Listening on Auto, and with the beat rate set.
fn auto_and_set() -> [LiveConfig; 2] {
    let mut set = LiveConfig::default();
    set.analysis.bph = Some(28_800);
    [LiveConfig::default(), set]
}

/// Live heard `sound` with a glitch at sample `cut` that counts `skip_s`,
/// and the tenths of a second after it with no rate over 10 s.
fn heard(cfg: LiveConfig, sound: &[f32], cut: usize, skip_s: f64) -> (LiveAnalyzer, usize) {
    let mut live = LiveAnalyzer::new(48_000, cfg);
    for b in sound[..cut].chunks(4800) {
        live.push(b);
    }
    live.skip(skip_s);
    let mut without = 0;
    for b in sound[cut..].chunks(4800) {
        live.push(b);
        without += usize::from(live.reading(10.0).rate_s_per_day.is_none());
    }
    (live, without)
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
        let lives = auto_and_set().map(|cfg| heard(cfg, &sound, cut, 0.0).0);
        for live in &lives {
            let far = live.jumps().iter().filter(|&&t| t > GLITCH_S + 1.0);
            assert_eq!(far.count(), 0, "seed {seed}: {:?}", live.jumps());
            assert!(live.sides_known_at(42.0), "seed {seed}");
            assert!(beats_after_on_their_side(live.beats()) > 180, "seed {seed}");
        }
        let name = format!("glitch-{seed}");
        let saved = super::pause_sides_tests::read_take(&name, &sound, 48_000, &[GLITCH_S]);
        assert!(beats_after_on_their_side(&saved.beats) > 180, "seed {seed}");
        for beats in [lives[0].beats(), lives[1].beats(), &saved.beats] {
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
        for cfg in auto_and_set() {
            let without = heard(cfg, &sound, cut, 0.0).1;
            assert!(
                without <= wait,
                "{lost_s} s lost: {without} tenths, not {wait}"
            );
        }
    }
}

/// A quiet watch (16 dB) is read again after a glitch or a pause, with the
/// beat rate set as on Auto, and by the same beats. With the lock held on
/// to at a set rate it never was (Walter 299, #3715).
#[test]
fn a_quiet_watch_is_read_again_at_a_set_rate_as_on_auto() {
    for (lost_s, skip_s) in [(0.0, 0.0), (0.06, 0.0), (BEAT_S, 0.0), (0.0, 30.0)] {
        let (sound, cut) = glitched(16.0, 14, lost_s);
        let [(auto, _), (set, without)] = auto_and_set().map(|cfg| heard(cfg, &sound, cut, skip_s));
        let case = format!("{lost_s} s lost, {skip_s} s counted");
        assert!(without < 160, "{case}: {without} tenths");
        assert_eq!(set.bph(), Some(28_800), "{case}");
        let times = |l: &LiveAnalyzer| l.beats().iter().map(|b| b.time).collect::<Vec<_>>();
        assert_eq!(times(&set), times(&auto), "{case}");
    }
}

/// A quiet watch lifted off the microphone for a few seconds, only the
/// noise heard, and put back is read again with the beat rate set as on
/// Auto (Vernon 412 on #3715).
#[test]
fn a_quiet_watch_put_back_is_read_again_at_a_set_rate() {
    let (sound, _) = glitched(16.0, 14, 0.0);
    // The noise between two beats, over and over from a place that moves.
    let peak = |x: &[f32]| x.iter().fold(0f32, |m, v| m.max(v.abs()));
    let quiet = (sound.chunks_exact(960).take(200))
        .min_by(|a, b| peak(a).total_cmp(&peak(b)))
        .unwrap();
    let (off, back) = (48_000 * 15, 48_000 * 15);
    for gap_s in [3, 4, 8] {
        let mut heard = sound[..off].to_vec();
        let mut from = 0;
        while heard.len() < off + 48_000 * gap_s {
            from = (from * 7 + 131) % 480;
            heard.extend_from_slice(&quiet[from..]);
        }
        let put_back_s = heard.len() as f64 / 48_000.0;
        heard.extend_from_slice(&sound[back..]);
        for cfg in auto_and_set() {
            let set = cfg.analysis.bph;
            let mut live = LiveAnalyzer::new(48_000, cfg);
            let mut read_s = None;
            for b in heard.chunks(4800) {
                live.push(b);
                let t = live.duration_s() - put_back_s;
                if t > 10.0 && read_s.is_none() && live.reading(10.0).rate_s_per_day.is_some() {
                    read_s = Some(t);
                }
            }
            assert!(
                read_s.is_some_and(|s| s < 25.0),
                "{gap_s} s at {set:?}: {read_s:?}"
            );
        }
    }
}

/// The lock let go, a beat rate set stays and one guessed goes
/// (Vernon 412).
#[test]
fn a_rate_set_stays_when_the_lock_goes() {
    let (sound, cut) = glitched(30.0, 1, 0.0);
    for cfg in auto_and_set() {
        let set = cfg.analysis.bph;
        let mut live = heard(cfg, &sound, cut, 0.0).0;
        assert_eq!(live.bph(), Some(28_800));
        live.let_go_of_lock();
        assert_eq!(live.bph(), set);
    }
}
