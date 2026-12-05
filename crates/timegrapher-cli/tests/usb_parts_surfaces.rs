//! A take split before 30 s of sound reads its USB lines across both
//! parts on every surface that reads a saved take (#2991, Norm 156's item
//! 7): `long` and `session` here; the app, live, stopped and reopened, in
//! its own tests. Before, each read the first part alone, too short for
//! any lines, and kept the rates on the card's clock.
use std::path::{Path, PathBuf};
use std::process::Command;
use timegrapher_core::audio::{self, Audio};
use timegrapher_core::synth::{generate, SynthConfig};

/// The card of #2987: 11.574 ppm slow, so a watch at 0.0 s/d reads +1.0
/// on it.
const CARD_PPM: f64 = -11.574;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tg(args: &[&std::ffi::OsStr]) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// 45 s of a watch at +1.0 s/d on that card, with the bus's 3 to 10 kHz
/// lines as it hears them, saved as the recorder saves a take stopped at
/// 12.99 s and carried on: two files, the break listed at its frame.
/// Returns the take's folder and its files.
fn split_take(dir: &Path) -> (PathBuf, Vec<PathBuf>) {
    let mut a = generate(
        &SynthConfig {
            rate_s_per_day: 1.0,
            duration_s: 45.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let fs = a.sample_rate;
    for k in 3..=10 {
        let f = 1000.0 * f64::from(k) * (1.0 - CARD_PPM * 1e-6);
        for (i, v) in a.samples.iter_mut().enumerate() {
            *v +=
                (0.001 * (2.0 * std::f64::consts::PI * f * i as f64 / f64::from(fs)).sin()) as f32;
        }
    }
    let take = dir.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let cut = (12.99 * f64::from(fs)).round() as usize;
    let mut files = Vec::new();
    for (i, part) in [&a.samples[..cut], &a.samples[cut..]].iter().enumerate() {
        let path = take.join(format!("audio-{:03}.wav", i + 1));
        let p = Audio {
            samples: part.to_vec(),
            sample_rate: fs,
        };
        audio::write_wav(&path, &p).unwrap();
        files.push(path);
    }
    let json = serde_json::json!({
        "sample_rate": fs,
        "segments": ["audio-001.wav", "audio-002.wav"],
        "breaks": [{"audio_s": cut as f64 / f64::from(fs), "frame": cut, "gap_s": 45.0}],
    });
    std::fs::write(take.join("session.json"), json.to_string()).unwrap();
    (take, files)
}

#[test]
fn every_saved_reader_takes_the_lines_of_both_parts() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-usb-parts-cli-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    let (_, files) = split_take(&dir.0);
    // `long` on the take's files.
    let mut args: Vec<&std::ffi::OsStr> = vec!["long".as_ref()];
    args.extend(files.iter().map(|f| f.as_os_str()));
    args.push("--json".as_ref());
    let v = tg(&args);
    let ppm = v["clock"]["ppm"].as_f64().expect("a clock");
    assert!((ppm - CARD_PPM).abs() < 0.2, "long: {}", v["clock"]);
    let rate = v["overall"]["rate_s_per_day"].as_f64().unwrap();
    assert!(rate.abs() < 0.1, "long: rate {rate}");
    // `session` on a session file naming the take.
    std::fs::write(
        dir.0.join("session.toml"),
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"take\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let toml = dir.0.join("session.toml");
    let v = tg(&["session".as_ref(), toml.as_os_str(), "--json".as_ref()]);
    let m = &v["readings"][0]["measurement"];
    let ppm = m["clock_ppm"].as_f64().expect("a clock");
    assert!((ppm - CARD_PPM).abs() < 0.2, "session: {m}");
    assert!(
        m["clock_source"].as_str().unwrap().contains("USB lines"),
        "{m}"
    );
    let rate = m["rate_s_per_day"].as_f64().unwrap();
    assert!(rate.abs() < 0.1, "session: rate {rate}");
}
