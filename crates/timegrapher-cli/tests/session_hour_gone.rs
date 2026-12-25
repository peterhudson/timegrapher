//! `session` on a take with an hour's file gone from its middle reads no
//! position on another's sound, and says why (#4254).
use std::process::Command;
use timegrapher_core::audio::write_wav;
use timegrapher_core::synth::{generate, SynthConfig};

#[test]
fn a_position_after_an_hour_gone_is_left_out() {
    let dir = std::env::temp_dir().join(format!("tg-session-hour-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut toml = "bph = 28800\nlift = 52\n".to_string();
    let (mut files, mut breaks) = (Vec::new(), Vec::new());
    for (i, (code, rate)) in [("DU", 5.0), ("DD", 60.0), ("CD", -90.0)]
        .iter()
        .enumerate()
    {
        let cfg = SynthConfig {
            duration_s: 20.0,
            rate_s_per_day: *rate,
            seed: i as u64,
            ..Default::default()
        };
        let file = format!("audio-00{}.wav", i + 1);
        write_wav(&dir.join(&file), &generate(&cfg, |_| 280.0, |_| 0.0)).unwrap();
        let from = 20 * i;
        breaks.push(serde_json::json!({"segment": file, "frame": 48_000 * from}));
        files.push(file);
        toml += &format!(
            "[[recording]]\nfile = \".\"\nposition = \"{code}\"\nsettle_s = 0.0\n\
             start_s = {from}.0\nend_s = {}.0\n",
            from + 20
        );
    }
    let about = serde_json::json!({
        "sample_rate": 48_000, "segments": files, "breaks": breaks[1..],
    });
    std::fs::write(dir.join("session.json"), about.to_string()).unwrap();
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    std::fs::remove_file(dir.join("audio-002.wav")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .args(["session", dir.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let doc = doc.get("result").unwrap_or(&doc);
    let read = doc["readings"].as_array().unwrap();
    assert_eq!(read.len(), 1, "{doc}");
    let left: Vec<_> = (doc["left_out"].as_array().unwrap().iter())
        .map(|l| l["why"].as_str().unwrap())
        .collect();
    assert_eq!(left, ["some of the take's sound before it is gone"; 2]);
    let _ = std::fs::remove_dir_all(&dir);
}
