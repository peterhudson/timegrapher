//! `series` leaves the wind not given unless `--wind-h` sets it, and
//! never takes a take with no wind given as begun at full wind (#1665).
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

fn run(dir: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", dir)
        .args(args)
        .output()
        .unwrap()
}

/// The `series` JSON of a 40 s take, with `extra` flags.
fn series(dir: &PathBuf, extra: &[&str]) -> Value {
    let wav = dir.join("watch.wav");
    let mut args = vec!["series", wav.to_str().unwrap(), "--json"];
    args.extend_from_slice(extra);
    let out = run(dir, &args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn series_leaves_the_wind_not_given_unless_set() {
    let dir = std::env::temp_dir().join(format!("tg-series-wind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("watch.wav");
    let out = run(&dir, &["synth", wav.to_str().unwrap(), "--duration", "40"]);
    assert!(out.status.success());
    let unset = series(&dir, &[]);
    assert_eq!(unset["schema"], "timegrapher.series/5");
    assert!(
        unset["input"]["settings"]["wind_h"].is_null(),
        "{}",
        unset["input"]
    );
    let set = series(&dir, &["--wind-h", "24"]);
    assert_eq!(set["input"]["settings"]["wind_h"], 24.0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take's session file gives the wind where `--wind-h` doesn't, and
/// entries at two winds give none (#3493).
#[test]
fn series_takes_the_wind_from_the_takes_session_file() {
    let dir = std::env::temp_dir().join(format!("tg-series-take-wind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("watch.wav");
    let out = run(&dir, &["synth", wav.to_str().unwrap(), "--duration", "40"]);
    assert!(out.status.success());
    let take = |winds: [&str; 2]| {
        let entry = |w: &str, at: u32| {
            format!(
                "[[recording]]\nfile = \"watch.wav\"\nposition = \"DU\"\nstart_s = {at}\n\
                 settle_s = 0\nmeasure_s = 20\n{w}\n"
            )
        };
        let toml = entry(winds[0], 0) + &entry(winds[1], 20);
        std::fs::write(dir.join("session.toml"), toml).unwrap();
    };
    let wind = |extra: &[&str]| {
        let mut args = vec!["series", dir.to_str().unwrap(), "--json"];
        args.extend_from_slice(extra);
        let out = run(&dir, &args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        doc["input"]["settings"]["wind_h"].clone()
    };
    take(["wind_h = 24.0", "wind_h = 24.0"]);
    assert_eq!(wind(&[]), 24.0);
    assert_eq!(wind(&["--wind-h", "3"]), 3.0, "the flag comes first");
    take(["wind_h = 0.0", "wind_h = 24.0"]);
    assert!(wind(&[]).is_null(), "two winds");
    take(["wind_h = 0.0", ""]);
    assert!(wind(&[]).is_null(), "one entry with none");
    take(["wind_h = -5.0", "wind_h = -5.0"]);
    assert!(wind(&[]).is_null(), "a wind below 0, as the flag refuses");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Hours are counted along the sound read, so a take read with time left
/// out before or inside it takes no wind from its session file: two
/// positions with a gap between, joined end to end, and a file alone that
/// isn't the take's first (Norm on #3802). `--wind-h` still gives one.
#[test]
fn series_takes_no_wind_where_time_is_left_out() {
    let dir = std::env::temp_dir().join(format!("tg-series-wind-left-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a.wav", "b.wav"] {
        let wav = dir.join(name);
        let out = run(&dir, &["synth", wav.to_str().unwrap(), "--duration", "60"]);
        assert!(out.status.success());
    }
    let entry = |file: &str, position: &str, at: u32| {
        format!(
            "[[recording]]\nfile = \"{file}\"\nposition = \"{position}\"\nstart_s = {at}\n\
             settle_s = 0\nmeasure_s = 20\nwind_h = 2.0\n"
        )
    };
    let session = |entries: String| std::fs::write(dir.join("session.toml"), entries).unwrap();
    let wind = |file: &str, extra: &[&str]| {
        let path = dir.join(file);
        let mut args = vec!["series", path.to_str().unwrap(), "--json"];
        args.extend_from_slice(extra);
        let out = run(&dir, &args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        doc["input"]["settings"]["wind_h"].clone()
    };
    session(entry("a.wav", "DU", 0) + &entry("a.wav", "CL", 40));
    assert!(wind("a.wav", &[]).is_null(), "two positions with a gap");
    assert_eq!(wind("a.wav", &["--wind-h", "2"]), 2.0);
    session(entry("a.wav", "DU", 0) + &entry("b.wav", "DU", 0));
    assert_eq!(wind("a.wav", &[]), 2.0, "the take's first file");
    assert!(wind("b.wav", &[]).is_null(), "its second file alone");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take read from part way in counts the time before it: a stretch that
/// starts 90 s in, after a pause of an hour at 30 s, starts 3.025 h after
/// full wind where the take started at 2 h (Felix on #3802).
#[test]
fn series_counts_the_time_before_a_late_start() {
    let dir = std::env::temp_dir().join(format!("tg-series-wind-late-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("watch.wav");
    let out = run(&dir, &["synth", wav.to_str().unwrap(), "--duration", "150"]);
    assert!(out.status.success());
    // The gap at second 0 is before the take's first sound: not counted.
    let breaks = r#"{"breaks": [{"audio_s": 0.0, "gap_s": 7200.0},
        {"audio_s": 30.0, "gap_s": 3600.0}]}"#;
    std::fs::write(dir.join("session.json"), breaks).unwrap();
    for (field, at) in [
        ("start_s = 90\nsettle_s = 0", 90.0),
        ("settle_s = 90", 90.0),
    ] {
        let entry = format!(
            "[[recording]]\nfile = \"watch.wav\"\nposition = \"DU\"\n{field}\nwind_h = 2.0\n"
        );
        std::fs::write(dir.join("session.toml"), entry).unwrap();
        let out = run(&dir, &["series", dir.to_str().unwrap(), "--json"]);
        assert!(out.status.success());
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        let wind = doc["input"]["settings"]["wind_h"].as_f64().unwrap();
        let want = 2.0 + 1.0 + at / 3600.0;
        assert!((wind - want).abs() < 1e-3, "{field}: {wind}, not {want}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
