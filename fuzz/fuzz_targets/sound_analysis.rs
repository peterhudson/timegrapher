//! A WAV or FLAC file through to its figures (#1680), and made-up sound also
//! heard live. The first byte picks which, and the beat rate it is read at.
#![no_main]
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::stream::StreamConfig;
use timegrapher_core::take::{self, EntrySettings};
#[path = "common.rs"]
mod common;

/// A second of a real watch.
fn watch() -> &'static [f32] {
    static W: OnceLock<Vec<f32>> = OnceLock::new();
    W.get_or_init(|| {
        let p = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/timegrapher-core/tests/fixtures/aquanaut324_DU_1s.flac"
        );
        timegrapher_core::audio::load(std::path::Path::new(p))
            .unwrap()
            .samples
    })
}

fuzz_target!(|d: &[u8]| {
    let Some((&k, r)) = d.split_first() else {
        return;
    };
    let dir = common::scratch("sound_analysis");
    let bph = [None, Some(28_800), Some(21_600), Some(18_000)][usize::from(k >> 2 & 3)];
    let mut stream = StreamConfig::default();
    stream.analysis.bph = bph;
    stream.analysis.amplitude.lift_deg = 52.0;
    let mut own = None;
    let p = match k & 3 {
        0 => {
            let p = dir.join("audio-001.wav");
            std::fs::write(&p, r).unwrap();
            p
        }
        1 => {
            let p = dir.join("x.flac");
            std::fs::write(&p, r).unwrap();
            p
        }
        _ => {
            // A real watch's second, a byte for each 125 ms: how loud, and
            // whether it is silence, clipped, offset, noise or skewed.
            if r.len() < 9 {
                return;
            }
            let rate =
                [8_000, 11_025, 22_050, 44_100, 48_000, 96_000, 100, 1_000][usize::from(r[0] & 7)];
            let w = watch();
            let step = 48_000.0 / f64::from(rate) * (1.0 + f64::from(r[1] as i8) / 2000.0);
            let seg = (rate / 8).max(1) as usize;
            let mut x = Vec::new();
            let mut at = 0.0f64;
            let mut n = 1u32;
            for &b in r[2..].iter().cycle().take(if k & 16 == 0 {
                r.len().min(162) - 2
            } else {
                160
            }) {
                let g = 2f32.powi(i32::from(b & 15) - 9);
                for _ in 0..seg {
                    n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let noise = n as f32 / u32::MAX as f32 - 0.5;
                    let s = w[at as usize % w.len()];
                    at += step;
                    x.push(match b >> 4 {
                        0 => 0.0,
                        1 => noise * g,
                        2 => (s * g * 50.0).clamp(-1.0, 1.0),
                        3 => (s * g + 0.5).clamp(-1.0, 1.0),
                        4 => s * g + noise * g * 0.1,
                        5 => 1.0,
                        _ => (s * g).clamp(-1.0, 1.0),
                    });
                }
                if b >> 4 == 7 {
                    at += f64::from(b & 15) * 700.0;
                }
            }
            let p = dir.join("x.wav");
            let a = timegrapher_core::audio::Audio {
                samples: x,
                sample_rate: rate as u32,
            };
            timegrapher_core::audio::write_wav(&p, &a).unwrap();
            own = Some(a);
            p
        }
    };
    if let Ok(i) = timegrapher_core::audio::info(&p) {
        // A long quiet file is not what is looked for: the budget is a time per input.
        if std::fs::metadata(&p).unwrap().len() > 4_000_000 || i.sample_rate == 0 {
            return;
        }
    }
    let s = EntrySettings {
        stream,
        card_clock: false,
        settle_s: None,
    };
    if let Ok((base, mut m, e)) = take::whole_entry(&p, None) {
        if m.recordings.is_empty() {
            m.recordings.push(e.clone());
        }
        if let Ok(r) = take::measure_entry(&base, &m, &e, &s, take::usb, |_| Ok(None)) {
            let q = &r.measurement;
            assert!(
                q.rate_s_per_day.is_none_or(f64::is_finite),
                "rate {:?}",
                q.rate_s_per_day
            );
            assert!(
                r.log.beats.windows(2).all(|w| w[0].time < w[1].time),
                "beats out of order"
            );
            let _ = serde_json::to_string(q).unwrap();
        }
    }
    if let Some(a) = own {
        let mut live = LiveAnalyzer::new(a.sample_rate, LiveConfig::default());
        for (i, b) in a
            .samples
            .chunks((a.sample_rate as usize / 50).max(1))
            .enumerate()
        {
            live.push(b);
            if i % 40 == 0 {
                let _ = live.reading(10.0);
            }
            if k & 32 != 0 && i == 300 {
                live.new_stretch();
            }
        }
        live.settle();
        let q = live.reading(10.0);
        assert!(q.rate_s_per_day.is_none_or(f64::is_finite));
        assert!(
            live.beats().windows(2).all(|w| w[0].time < w[1].time),
            "live beats out of order"
        );
    }
});
