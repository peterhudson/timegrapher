//! A short take whose clock log can't measure the card yet, from an input
//! with a kept correction: the rate goes on the correction, the same from
//! the take's folder, the folder above it and `analyze` (#3623).
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use timegrapher_core::synth::{generate, SynthConfig};

fn read(cfg: &Path, args: &[&str], path: &Path) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", cfg)
        .args(args)
        .arg(path)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn a_short_take_reads_on_the_kept_correction_from_every_way_in() {
    let base = std::env::temp_dir().join(format!("tg-short-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(
        base.join("clocks.json"),
        r#"{"schema": "timegrapher.clocks/2", "devices": [{"device": "USB Mic", "ppm": -20.0,
            "ppm_sd": null, "span_s": 0.0, "measured_utc": "2026-12-23T05:53:12Z", "source": "set"}]}"#,
    )
    .unwrap();
    // Each line as late as a computer writes them, by up to 15 ms.
    let late =
        [3, 11, 4, 3, -3, 4, 14, 7, 13, 5, 7, 5, -8, 12, 1].map(|ms: i32| f64::from(ms) / 1e3);
    for length_s in [90.0, 120.0] {
        let cfg = SynthConfig {
            duration_s: length_s,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let above = base.join(format!("{length_s}"));
        let take = above.join("Test DU");
        std::fs::create_dir_all(&take).unwrap();
        let wav = take.join("Test DU.wav");
        timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
        let mut log = String::from("unix_s,frames\n");
        let lines = [0.0, 1.0, 2.0, 3.0].into_iter();
        for (at, late) in lines
            .chain((1..).map(|k| 3.0 + 10.0 * f64::from(k)))
            .take_while(|at| *at < length_s)
            .zip(late)
        {
            let frames = (at * f64::from(audio.sample_rate)) as u64;
            log += &format!("{:.6},{frames}\n", 1_790_000_000.0 + at + late);
        }
        std::fs::write(take.join("clock.csv"), log).unwrap();
        std::fs::write(
            take.join("session.json"),
            format!(
                r#"{{"position": "DU", "device": "USB Mic", "segments": ["Test DU.wav"],
                    "sample_rate": {}, "duration_s": {length_s}}}"#,
                audio.sample_rate
            ),
        )
        .unwrap();
        std::fs::write(
            take.join("session.toml"),
            "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"Test DU.wav\"\nposition = \"DU\"\n\
             clock = \"clock.csv\"\n",
        )
        .unwrap();
        let out = base.join("out");
        let session = ["session", "--json", "--out", out.to_str().unwrap()];
        let readings = |doc: &Value| doc["readings"][0]["measurement"].clone();
        let own = readings(&read(&base, &session, &take));
        let from_above = readings(&read(&base, &session, &above));
        let what = format!("{length_s} s: {own} {from_above}");
        for r in [&own, &from_above] {
            assert_eq!(r["clock_ppm"], -20.0, "{what}");
            assert_eq!(r["calibrated"], true, "{what}");
            let codes: Vec<&Value> = r["caveats"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| &c["code"])
                .collect();
            assert!(!codes.iter().any(|c| *c == "clock_unknown"), "{what}");
        }
        let rate = |r: &Value| r["rate_s_per_day"].as_f64().unwrap();
        assert!((rate(&own) - rate(&from_above)).abs() < 0.005, "{what}");
        // What the log is kept for is said beside the correction.
        let source = own["clock_source"].as_str().unwrap();
        assert!(source.starts_with("stored for 'USB Mic'"), "{source}");
        assert!(
            source.ends_with("; clock log clock.csv for its breaks"),
            "{source}"
        );
        // `analyze` gives the take's reading beside the whole file's own.
        let doc = read(&base, &["analyze", "--json"], &wav);
        assert_eq!(doc["clock"]["ppm"], -20.0);
        let of_take = readings(&doc["take"]);
        assert_eq!(of_take["clock_ppm"], -20.0, "{}", doc["take"]);
        assert_eq!(rate(&of_take), rate(&own), "{what}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}
