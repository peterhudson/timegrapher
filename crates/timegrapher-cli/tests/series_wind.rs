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
