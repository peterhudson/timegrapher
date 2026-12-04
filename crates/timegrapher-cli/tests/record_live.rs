//! `timegrapher record --live FILE`: the latest readings kept in a file
//! while a file stands in for the microphone, played back in real time.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-record-live-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_live_take_keeps_its_readings_in_the_file() {
    let dir = scratch("feed");
    let wav = dir.join("watch.wav");
    let out = bin()
        .args([
            "synth",
            wav.to_str().unwrap(),
            "--duration",
            "20",
            "--rate=6",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let feed = dir.join("live.json");
    // Short, to keep the test quick, though the take is too short for its
    // check to hear a watch. The live readings start after about 4 s and
    // the file is written once a second, so 10 s leaves six mid-take
    // writes to see: 6 s left two, and a run on Windows saw neither.
    // Over the 10 s a reading needs, so the last frame reads (#2333).
    let seconds = 12.0;
    let mut child = bin()
        .args([
            "record",
            dir.join("test").to_str().unwrap(),
            "--position",
            "CD",
        ])
        .arg(format!("--seconds={seconds}"))
        .arg(format!("--file={}", wav.display()))
        .arg(format!("--live={}", feed.display()))
        .arg("--json")
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();

    // Read the file while the take runs, as the MCP server does.
    let mut seen_mid_take = None;
    while child.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(d) = fs::read_to_string(&feed)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            // The first reading seen, well before the end.
            if seen_mid_take.is_none()
                && d["done"] == false
                && d["reading"]["beats_used"].as_u64().unwrap_or(0) > 0
            {
                seen_mid_take = Some(d);
            }
        }
    }
    let took = start.elapsed().as_secs_f64();
    let out = child.wait_with_output().unwrap();
    assert!(matches!(out.status.code(), Some(0 | 3)), "{:?}", out.status);

    // Played back in real time, so a live view sees the take as it goes.
    assert!(took >= seconds - 0.5, "took {took:.1} s");
    let mid = seen_mid_take.expect("a reading while recording");
    assert_eq!(mid["schema"], "timegrapher.live/1");
    assert_eq!(mid["position"], "CD");
    assert!(mid["recorded_s"].as_f64().unwrap() < seconds - 0.5, "{mid}");

    let last: Value = serde_json::from_str(&fs::read_to_string(&feed).unwrap()).unwrap();
    assert_eq!(last["done"], true);
    assert_eq!(last["recorded_s"], seconds);
    let rate = last["reading"]["rate_s_per_day"].as_f64().unwrap();
    assert!((rate - 6.0).abs() < 3.0, "rate {rate}");
    // The frame's reading gives the beat rate heard from its rate (#2223).
    let bph = last["reading"]["bph"].as_f64().unwrap();
    let heard = last["reading"]["bph_measured"].as_f64().unwrap();
    let want = bph * (1.0 + rate / 86_400.0);
    assert!((heard - want).abs() < 1e-6, "{heard} {want}");
    let beats = last["strip"]["beats"].as_array().unwrap();
    assert!(beats.len() > 10, "{} beats on the strip", beats.len());
    let t = &last["trend"];
    let n = t["t_s"].as_array().unwrap().len();
    assert!((1..=300).contains(&n));
    for k in ["rate", "amplitude", "beat_error"] {
        assert_eq!(t[k].as_array().unwrap().len(), n, "{k}");
    }
    assert!(!feed.with_extension("tmp").exists());

    // Standard output still carries the one document `record --json` prints.
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["schema"], "timegrapher.record/3");
    let _ = fs::remove_dir_all(&dir);
}

/// Without --live a file is read at once, as before. The recording itself
/// is timed, from the take's own `started_utc` and `ended_utc`: played
/// back in real time it would take the full 30 s. The check of the take
/// after it, never paced, is left out: unoptimised on a busy machine it
/// alone took over 20 s (#2746).
#[test]
fn without_live_a_file_is_read_at_once() {
    let dir = scratch("plain");
    let wav = dir.join("watch.wav");
    assert!(bin()
        .args(["synth", wav.to_str().unwrap(), "--duration", "40"])
        .status()
        .unwrap()
        .success());
    let out = bin()
        .args([
            "record",
            dir.join("test").to_str().unwrap(),
            "--position",
            "DU",
        ])
        .args(["--seconds", "30", "--json"])
        .arg(format!("--file={}", wav.display()))
        .output()
        .unwrap();
    assert!(out.status.success());
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let take = PathBuf::from(doc["take"].as_str().unwrap());
    let about: Value =
        serde_json::from_str(&fs::read_to_string(take.join("session.json")).unwrap()).unwrap();
    assert_eq!(about["duration_s"], 30.0);
    let at =
        |k: &str| timegrapher_core::full_wind::unix_of_utc(about[k].as_str().unwrap()).unwrap();
    let took = at("ended_utc") - at("started_utc");
    assert!((0.0..20.0).contains(&took), "recorded in {took:.3} s");
    let _ = fs::remove_dir_all(&dir);
}
