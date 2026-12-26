//! Listening to a watch with one side silent (#4355).

use super::*;
use crate::synth::{generate, SynthConfig};

/// A watch at `bph`, `to_s` long, with Tock silent from `from_s` to
/// `back_s`, and only the noise left in its place.
fn tock_silent(bph: u32, snr_db: f64, (from_s, back_s, to_s): (f64, f64, f64)) -> Vec<f32> {
    let heard = |gain: f64| {
        let mut watch = SynthConfig {
            duration_s: to_s,
            bph,
            snr_db,
            seed: 7,
            ..Default::default()
        };
        watch.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&watch, |_| 280.0, |_| 0.0).samples
    };
    let mut samples = heard(1.0);
    let hush = heard(0.0);
    let at = |t: f64| (t * 48_000.0) as usize;
    for i in at(from_s)..at(back_s) {
        // The first beat falls at 0.05 s.
        let beat = (i as f64 / 48_000.0 - 0.05) * f64::from(bph) / 3600.0;
        if beat.round() % 2.0 != 0.0 {
            samples[i] = hush[i];
        }
    }
    samples
}

/// Tock silent from 40 s to 130 s: from 24 s after, every reading says one
/// side is heard, at every Average Over, never a wait or no beats, and has
/// no figures; once Tock is back its figures are too. At 18,000 the beats
/// lost to noise in this sound cut the run, where live waited for a beat it
/// already heard.
#[test]
fn one_side_alone_is_said_until_the_other_is_back() {
    for (bph, snr_db) in [(18_000, 20.0), (28_800, 25.0)] {
        let samples = tock_silent(bph, snr_db, (40.0, 130.0, 160.0));
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = Some(bph);
        let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
        for (k, chunk) in samples.chunks(4 * 48_000).enumerate() {
            live.push(chunk);
            let t = 4.0 * (k + 1) as f64;
            for average_s in [2.0, 20.0, 60.0] {
                let r = live.reading_at(live.duration_s(), average_s);
                let reason = measure::no_watch_reason_in(&r.caveats);
                let at = format!("{bph} bph at {t} s over {average_s} s: {r:?}");
                let one_side = reason == Some(NoWatchReason::EverySecondBeat);
                if t <= 40.0 {
                    assert!(!one_side, "{at}");
                } else if (64.0..=130.0).contains(&t) && r.rate_s_per_day.is_none() {
                    assert!(one_side && !r.watch_heard && !r.finding_beat, "{at}");
                    assert!(!r.no_beat() && !r.fit_waiting, "{at}");
                    assert!(r.amplitude_deg.is_none(), "{at}");
                } else if t >= 156.0 {
                    assert!(r.rate_s_per_day.is_some() && !one_side, "{at}");
                }
                // Over 60 s it still reaches both sides at first.
                if (104.0..=130.0).contains(&t) || ((64.0..=130.0).contains(&t) && average_s < 60.0)
                {
                    assert!(one_side, "{at}");
                }
            }
        }
    }
}

/// A file with one side alone says so too, not timing scatter.
#[test]
fn a_file_with_one_side_alone_says_so() {
    let samples = tock_silent(21_600, 25.0, (0.0, 30.0, 30.0));
    let audio = crate::audio::Audio {
        samples,
        sample_rate: 48_000,
    };
    let cfg = crate::analysis::AnalysisConfig {
        bph: Some(21_600),
        ..Default::default()
    };
    let a = crate::analysis::analyze(&audio, &cfg);
    let reason = measure::no_watch_reason_in(&a.summary.caveats);
    assert_eq!(
        reason,
        Some(NoWatchReason::EverySecondBeat),
        "{:?}",
        a.summary
    );
}

/// A watch at half the rate set gives every second beat too, and one at
/// other rates can. Its own rate is named while listening, at every Average
/// Over, never one side heard (Norm 263 on #4355).
#[test]
fn a_watch_at_half_the_rate_set_is_named() {
    for (bph, set) in [(21_600, 43_200), (14_400, 28_800), (28_800, 17_280)] {
        let watch = SynthConfig {
            duration_s: 40.0,
            bph,
            seed: 7,
            ..Default::default()
        };
        let audio = generate(&watch, |_| 280.0, |_| 0.0);
        let said = |caveats: &[Caveat], at: &str| {
            let named = Caveat::SetRateDisagrees { heard: bph };
            assert!(
                caveats.contains(&named),
                "{bph} at {set}, {at}: {caveats:?}"
            );
            let reason = measure::no_watch_reason_in(caveats);
            assert_ne!(reason, Some(NoWatchReason::EverySecondBeat), "{at}");
        };
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = Some(set);
        let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
        for chunk in audio.samples.chunks(4 * 48_000) {
            live.push(chunk);
            let t = live.duration_s();
            for average_s in [2.0, 20.0, 60.0] {
                if t >= 16.0 {
                    let r = live.reading_at(t, average_s);
                    said(&r.caveats, &format!("{t} s over {average_s} s"));
                }
            }
        }
    }
}
