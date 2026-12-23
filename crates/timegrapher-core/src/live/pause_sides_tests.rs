//! Tick and Tock across a pause, heard live and read from the take's
//! file (#3391).

use super::*;
use crate::audio::{self, Audio};
use crate::stream::{analyze_files, analyze_samples, BeatLog};

/// Where the sound pauses, seconds.
const PAUSE_S: f64 = 25.0;

/// The quick-listen guide clip.
fn guide_clip() -> Audio {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    audio::load(&clip).expect("the guide clip")
}

/// `sound` saved as a take that lists a break of 30 s at each of `breaks`,
/// seconds into its sound, and read on Auto.
pub(super) fn read_take(name: &str, sound: &[f32], sample_rate: u32, breaks: &[f64]) -> BeatLog {
    let dir = std::env::temp_dir().join(format!("otg-pause-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("take_part01-001.wav");
    let take = Audio {
        samples: sound.to_vec(),
        sample_rate,
    };
    audio::write_wav(&path, &take).unwrap();
    let breaks: Vec<_> = breaks
        .iter()
        .map(|&t| {
            let frame = (t * f64::from(sample_rate)).round() as usize;
            serde_json::json!({"audio_s": t, "frame": frame, "gap_s": 30.0})
        })
        .collect();
    let json = serde_json::json!({
        "sample_rate": sample_rate,
        "segments": ["take_part01-001.wav"],
        "breaks": breaks,
    });
    std::fs::write(dir.join("session.json"), json.to_string()).unwrap();
    let log = analyze_files(&[&path], &Default::default(), |_| {}).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    log
}

/// The share of the good beats `beats` later than `from_s` numbered on the
/// side `truth` numbers them on, a beat at `t` seconds being the one
/// `truth` has at `t + shift_s`.
fn sided_as(truth: &[Beat], beats: &[Beat], from_s: f64, shift_s: f64) -> f64 {
    let same: Vec<bool> = beats
        .iter()
        .filter(|b| b.is_good() && b.time > from_s)
        .filter_map(|b| {
            let t = b.time + shift_s;
            let k = truth.partition_point(|w| w.time < t - 0.003);
            let w = truth.get(k).filter(|w| w.time < t + 0.003)?;
            Some((w.index - b.index).rem_euclid(2) == 0)
        })
        .collect();
    assert!(same.len() > 60, "{} beats to compare", same.len());
    same.iter().filter(|&&s| s).count() as f64 / same.len() as f64
}

/// The quick-listen guide clip, paused at 25 s with 3 s and 0 to 3 half
/// beats of its sound left out. After the pause, live and the saved take
/// both name Tick the side the clip read without a pause does: also where
/// a whole beat is left out, so the beats run on in step and only their
/// sound shows the sides changed over. Alike whether 30 s passed or, as at
/// a glitch, no time was counted (#3391, Norm 261's ruling).
#[test]
fn a_pause_keeps_the_sides_live_and_from_the_file() {
    let Audio {
        samples,
        sample_rate,
    } = guide_clip();
    let at = |t: f64| (t * f64::from(sample_rate)).round() as usize;
    let whole = analyze_samples(&samples, sample_rate, &Default::default());
    let beat = 3600.0 / f64::from(whole.bph);
    for halves in 0..4 {
        let gone_s = 3.0 + 0.5 * beat * f64::from(halves);
        let after = &samples[at(PAUSE_S + gone_s)..at(PAUSE_S + gone_s + 25.0)];
        let sound = [&samples[..at(PAUSE_S)], after].concat();
        let file = read_take(&halves.to_string(), &sound, sample_rate, &[PAUSE_S]);
        // Past the seconds the beats take to be found again.
        let from_s = PAUSE_S + 7.0;
        let named = sided_as(&whole.beats, &file.beats, from_s, gone_s);
        assert!(named > 0.95, "file, {halves} half beats: {named}");
        for gap_s in [30.0, 0.0] {
            let mut live = LiveAnalyzer::new(sample_rate, LiveConfig::default());
            for (k, b) in sound.chunks(4800).enumerate() {
                if k * 4800 == at(PAUSE_S) {
                    live.skip(gap_s);
                }
                live.push(b);
            }
            let named = sided_as(&whole.beats, live.beats(), from_s + gap_s, gone_s - gap_s);
            assert!(
                named > 0.95,
                "live, {halves} half beats, {gap_s} s: {named}"
            );
        }
    }
}

/// The first 25 s of the clip with one beat lost at a break 8 s in: the
/// beats run on in step, so the sides are swapped back there and the beat
/// numbers step by one. That is a jump in the log, so the lock's rate over
/// its first 10 s is not fitted across it and the take keeps its rate on
/// Auto (Vernon 412 on #3468).
#[test]
fn a_beat_lost_soon_after_the_lock_leaves_the_rate() {
    let clip = guide_clip();
    let (samples, sample_rate) = (&clip.samples, clip.sample_rate);
    let at = |t: f64| (t * f64::from(sample_rate)).round() as usize;
    let whole = analyze_samples(samples, sample_rate, &Default::default());
    let beat = 3600.0 / f64::from(whole.bph);
    let sound = [&samples[..at(8.0)], &samples[at(8.0 + beat)..at(25.0)]].concat();
    let log = read_take("lock", &sound, sample_rate, &[8.0]);
    assert_eq!(log.jumps, [8.0]);
    assert!(!crate::analysis::lock_off_standard(None, &log));
    let named = sided_as(&whole.beats, &log.beats, 8.0, beat);
    assert!(named > 0.95, "{named}");
}

/// Two breaks in one chunk of the file, nothing lost at the first and one
/// beat at the second, too near the chunk's end for its sides to be told
/// in it: the first is not brought back by the next chunk, so the check
/// owed at the second still stands (Vernon 412 on #3468).
#[test]
fn two_breaks_in_one_chunk_are_each_checked_once() {
    let clip = guide_clip();
    let (samples, sample_rate) = (&clip.samples, clip.sample_rate);
    let at = |t: f64| (t * f64::from(sample_rate)).round() as usize;
    let whole = analyze_samples(samples, sample_rate, &Default::default());
    let beat = 3600.0 / f64::from(whole.bph);
    let sound = [&samples[..at(45.0)], &samples[at(45.0 + beat)..]].concat();
    let log = read_take("two", &sound, sample_rate, &[25.0, 45.0]);
    assert_eq!(log.sided, [25.0, 45.0]);
    let named = sided_as(&whole.beats, &log.beats, 45.0, beat);
    assert!(named > 0.95, "{named}");
}

/// A pause whose loss steps the timing (3 s and 1.25 beats) and swaps the
/// sides is one jump in the log, not one for each (Vernon 412 on #3468).
#[test]
fn a_step_that_swaps_the_sides_is_one_jump() {
    let clip = guide_clip();
    let (samples, sample_rate) = (&clip.samples, clip.sample_rate);
    let at = |t: f64| (t * f64::from(sample_rate)).round() as usize;
    let whole = analyze_samples(samples, sample_rate, &Default::default());
    let gone_s = 3.0 + 1.25 * 3600.0 / f64::from(whole.bph);
    let after = &samples[at(PAUSE_S + gone_s)..at(PAUSE_S + gone_s + 25.0)];
    let sound = [&samples[..at(PAUSE_S)], after].concat();
    let log = read_take("step", &sound, sample_rate, &[PAUSE_S]);
    assert_eq!(log.jumps.len(), 1, "{:?}", log.jumps);
}
