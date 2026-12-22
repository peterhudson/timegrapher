//! Tick and Tock across a pause, heard live and read from the take's
//! file (#3391).

use super::*;
use crate::audio::{self, Audio};
use crate::stream::{analyze_files, analyze_samples};

/// Where the sound pauses, seconds.
const PAUSE_S: f64 = 25.0;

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
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let Audio {
        samples,
        sample_rate,
    } = audio::load(&clip).expect("the guide clip");
    let at = |t: f64| (t * f64::from(sample_rate)).round() as usize;
    let whole = analyze_samples(&samples, sample_rate, &Default::default());
    let beat = 3600.0 / f64::from(whole.bph);
    let base = std::env::temp_dir().join(format!("otg-pause-sides-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for halves in 0..4 {
        let gone_s = 3.0 + 0.5 * beat * f64::from(halves);
        let after = &samples[at(PAUSE_S + gone_s)..at(PAUSE_S + gone_s + 25.0)];
        let sound = [&samples[..at(PAUSE_S)], after].concat();
        let dir = base.join(halves.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("take_part01-001.wav");
        let take = Audio {
            samples: sound.clone(),
            sample_rate,
        };
        audio::write_wav(&path, &take).unwrap();
        let json = serde_json::json!({
            "sample_rate": sample_rate,
            "segments": ["take_part01-001.wav"],
            "breaks": [{"audio_s": PAUSE_S, "frame": at(PAUSE_S), "gap_s": 30.0}],
        });
        std::fs::write(dir.join("session.json"), json.to_string()).unwrap();
        let file = analyze_files(&[&path], &Default::default(), |_| {}).unwrap();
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
    let _ = std::fs::remove_dir_all(&base);
}
