//! The USB whine filter (#3015) on a synthetic watch with a USB stand's
//! whine added: tones on a 1 kHz grid from 1 to 8 kHz, strongest from 4
//! to 8 kHz as on the stand in the issue, at 48 and 44.1 kHz, with the
//! tones on the card's clock and 20 and 100 ppm off it. With the filter
//! on, each reading is at least as close to the synthetic watch's truth
//! as with it off, and within the shown figures of the clean watch's
//! reading where the clean watch's is (Norm on #3015, Q5 b).

use timegrapher_core::analysis::{analyze, AnalysisConfig, Summary};
use timegrapher_core::audio::Audio;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::whine::UsbWhine;

const RATE: f64 = 5.0;
const AMPLITUDE: f64 = 280.0;
const BEAT_ERROR: f64 = 0.4;

fn watch(fs: u32) -> Audio {
    let cfg = SynthConfig {
        sample_rate: fs,
        duration_s: 40.0,
        rate_s_per_day: RATE,
        beat_error_ms: BEAT_ERROR,
        ..Default::default()
    };
    generate(&cfg, |_| AMPLITUDE, |_| 0.0)
}

/// `clean` with the whine added: each tone `level` times the sound's
/// peak (a quarter of it from 1 to 3 kHz), `ppm` off the card's clock.
fn whined(clean: &Audio, level: f64, ppm: f64) -> Audio {
    let fs = f64::from(clean.sample_rate);
    let peak = clean.samples.iter().fold(0f32, |m, v| m.max(v.abs())) as f64;
    let mut x = clean.samples.clone();
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / fs;
        let w: f64 = (1..=8)
            .map(|k| {
                let a = if k < 4 { level / 4.0 } else { level };
                let f = 1000.0 * k as f64 * (1.0 + ppm * 1e-6);
                a * peak * (2.0 * std::f64::consts::PI * f * t + k as f64).sin()
            })
            .sum();
        *v += w as f32;
    }
    Audio {
        samples: x,
        sample_rate: clean.sample_rate,
    }
}

fn read(audio: &Audio, usb_whine: UsbWhine) -> Summary {
    let cfg = AnalysisConfig {
        bph: Some(28_800),
        lift_known: true,
        usb_whine,
        ..Default::default()
    };
    analyze(audio, &cfg).summary
}

/// Rate, amplitude and beat error of a reading.
fn figures(s: &Summary) -> [f64; 3] {
    let fit = s.overall.as_ref().expect("a rate");
    [
        fit.rate_s_per_day,
        s.amplitude_deg.expect("an amplitude"),
        fit.beat_error_ms,
    ]
}

#[test]
fn a_whined_watch_reads_closer_to_its_truth_with_the_filter_on() {
    let truth = [RATE, AMPLITUDE, BEAT_ERROR];
    // The figures as shown: 0.1 s/d, 1°, 0.01 ms.
    let shown = [0.1, 1.0, 0.01];
    let names = ["rate", "amplitude", "beat error"];
    for fs in [48_000, 44_100] {
        let clean = watch(fs);
        let c = figures(&read(&clean, UsbWhine::Off));
        for ppm in [0.0, 20.0, 100.0] {
            let sound = whined(&clean, 0.03, ppm);
            let off_summary = read(&sound, UsbWhine::Off);
            let on_summary = read(&sound, UsbWhine::V2);
            let (off, on) = (figures(&off_summary), figures(&on_summary));
            eprintln!("{fs} Hz {ppm} ppm: clean {c:?} off {off:?} on {on:?}");
            assert_eq!(
                on_summary.beats_found,
                read(&clean, UsbWhine::Off).beats_found
            );
            for i in 0..3 {
                let at = format!("{fs} Hz, {ppm} ppm, {}", names[i]);
                let (e_on, e_off) = ((on[i] - truth[i]).abs(), (off[i] - truth[i]).abs());
                assert!(
                    e_on <= e_off + shown[i] / 10.0,
                    "{at}: on {} off {} truth {}",
                    on[i],
                    off[i],
                    truth[i]
                );
                if (c[i] - truth[i]).abs() <= shown[i] {
                    assert!(
                        (on[i] - c[i]).abs() <= shown[i],
                        "{at}: on {} clean {}",
                        on[i],
                        c[i]
                    );
                }
            }
        }
    }
}
