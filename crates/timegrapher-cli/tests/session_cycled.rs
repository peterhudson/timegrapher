//! `session` on a take the stand turned through positions (a plan's Cycle
//! step, #3440): a reading for each position over its own visits, never one
//! under the first position's name made from them all.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use timegrapher_core::audio::write_wav;
use timegrapher_core::synth::{generate, SynthConfig};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn session(dir: &Path, more: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .arg("session")
        .arg(dir.join("take"))
        .args(["--bph", "28800"])
        .args(more)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The visits: Dial Up and Dial Down twice each, 5 s of Settle and 20 s
/// measured, 2 s a turn; then Crown Up, stopped inside its Settle.
const VISITS: [(&str, f64, Option<f64>); 5] = [
    ("DU", 0.0, Some(25.0)),
    ("DD", 27.0, Some(52.0)),
    ("DU", 54.0, Some(79.0)),
    ("DD", 81.0, Some(106.0)),
    ("CU", 108.0, None),
];
const LENGTH_S: f64 = 111.0;

/// The position the watch is measured in at `t`.
fn measured_at(t: f64) -> Option<&'static str> {
    (VISITS.iter())
        .find(|v| v.1 + 5.0 <= t && t < v.2.unwrap_or(LENGTH_S))
        .map(|v| v.0)
}

/// Dial Up at +6 s/d and 280°, Dial Down at -4 s/d and 250°, and +300 s/d
/// through every turn and Settle.
fn take(root: &Path) {
    let dir = root.join("take");
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = SynthConfig {
        duration_s: LENGTH_S,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let audio = generate(
        &cfg,
        |t| match measured_at(t) {
            Some("DD") => 250.0,
            _ => 280.0,
        },
        |t| match measured_at(t) {
            Some("DU") => 6.0,
            Some("DD") => -4.0,
            _ => 300.0,
        },
    );
    write_wav(&dir.join("take.wav"), &audio).unwrap();
    // As the app writes a Cycle step's: the first position, whole.
    let toml = "[[recording]]\nfile = \".\"\nposition = \"DU\"\nwind_h = 0.0\nsettle_s = 0.0\n\
        reference = { rate_s_per_day = 5.0, amplitude_deg = 279.0, source = \"other\" }\n";
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    let visits: Vec<Value> = (VISITS.iter())
        .map(|&(position, from_s, to_s)| {
            json!({ "position": position, "from_s": from_s,
                "measure_from_s": from_s + 5.0, "to_s": to_s })
        })
        .collect();
    let run = json!({
        "schema": "power-reserve/1",
        "started_utc": "2026-12-20T10:00:00Z",
        "position": "DU DD CU",
        "sound_kept": true,
        "ending": "by_hand",
        "first_beat_s": 0.05,
        "last_beat_s": 110.9,
        "run_s": 110.85,
        "cycle": {
            "positions": ["DU", "DD", "CU"],
            "settle_s": 5.0,
            "each_s": 20.0,
            "visits": visits,
            "pause_positions": [],
            "stopped_in": null,
        },
    });
    std::fs::write(dir.join("power-reserve.json"), run.to_string()).unwrap();
}

const RUN: &str = "over a 2 min run from full wind";
const NOTE: &str = "The positions were read at different stages of the run, so the differences \
    between them can include some of the watch running down.";

fn json_of(root: &Path, more: &[&str]) -> Value {
    serde_json::from_str(&session(root, &[&["--json"], more].concat())).unwrap()
}

/// Each position measured over its own two visits, at its own rate.
fn check_readings(doc: &Value) {
    let readings = doc["readings"].as_array().unwrap();
    let positions: Vec<&str> = (readings.iter())
        .map(|r| r["position"].as_str().unwrap())
        .collect();
    assert_eq!(positions, ["CH", "CB"], "{doc:#}");
    for (r, (rate, amplitude)) in readings.iter().zip([(6.0, 280.0), (-4.0, 250.0)]) {
        let m = &r["measurement"];
        let (s, deg) = (
            m["rate_s_per_day"].as_f64().unwrap(),
            m["amplitude_deg"].as_f64().unwrap(),
        );
        // The turns and Settles run at +300 s/d.
        assert!((s - rate).abs() < 3.0, "{s} for {rate} s/d");
        assert!((deg - amplitude).abs() < 5.0, "{deg}° for {amplitude}°");
        assert!((r["duration_s"].as_f64().unwrap() - 40.0).abs() < 1e-6);
        assert!(r["wind_h"].is_null(), "{r:#}");
        assert_eq!(r["run"]["from_wind_h"], 0.0);
        assert_eq!(r["run"]["visits"], 2);
        assert_eq!(r["run"]["text"], RUN);
        assert_eq!(r["cycles"], json!([]));
    }
    let middle = |i: usize| readings[i]["run"]["middle_h"].as_f64().unwrap() * 3600.0;
    assert!((middle(0) - 41.95).abs() < 0.1, "{}", middle(0));
    assert!((middle(1) - 68.95).abs() < 0.1, "{}", middle(1));
}

/// What goes with the readings: the shapes, the reference, the position
/// left out and the report.
fn check_the_rest(doc: &Value) {
    let readings = doc["readings"].as_array().unwrap();
    // Each shape inside its own first visit; the reference is Dial Up's.
    let shape = |i: usize| readings[i]["shape"]["from_s"].as_f64().unwrap();
    assert_eq!((shape(0), shape(1)), (5.0, 32.0));
    assert!(readings[0]["reference"].is_object() && readings[1]["reference"].is_null());
    let left = doc["left_out"].as_array().unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["position"], "3H");
    assert_eq!(left[0]["start_s"], 108.0);
    assert_eq!(left[0]["why"], "ended in Settle");
    let report = &doc["report"];
    assert!(report["ie"].is_null(), "{report:#}");
    assert_eq!(report["isochronism"], json!([]));
    assert_eq!(report["states"][0]["run"], RUN);
    assert_eq!(report["run_note"], NOTE);
}

/// The text, the web page and the lists all say the run.
fn check_files(root: &Path) {
    let text = session(root, &[]);
    assert!(text.contains(NOTE), "{text}");
    assert_eq!(text.matches(RUN).count(), 2, "{text}");
    assert!(text.contains("Over a 2 min run from full wind"), "{text}");
    assert!(!text.contains("not given"), "{text}");
    assert!(text
        .contains("Left out     Crown Up (CU, 3H), 108\u{2013}111 s, left out: ended in Settle"));
    let out = root.join("take/session_report");
    let file = |name: &str| std::fs::read_to_string(out.join(name)).unwrap();
    let html = file("report.html");
    assert!(html.contains(NOTE) && html.contains(RUN), "{html}");
    assert!(!html.contains("ind not given"), "{html}");
    for row in file("readings.csv").lines().skip(1) {
        assert_eq!(row.split(',').nth(2), Some(""), "{row}");
    }
    let one_line = |t: String| t.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(one_line(file("positions-report.txt")).contains(NOTE));
    assert!(file("positions-report.csv").contains(NOTE));
}

/// Without the run's visits, or with an entry of its own times, the take is
/// read as its session file is written, and says nothing of a run.
fn check_read_as_written(root: &Path) {
    let take = root.join("take");
    let toml = std::fs::read_to_string(take.join("session.toml")).unwrap();
    let by_hand = format!("{toml}end_s = 25.0\n");
    let kept = std::fs::read_to_string(take.join("power-reserve.json")).unwrap();
    for (toml, reserve) in [(&by_hand, Some(&kept)), (&toml, None)] {
        std::fs::write(take.join("session.toml"), toml).unwrap();
        if reserve.is_none() {
            std::fs::remove_file(take.join("power-reserve.json")).unwrap();
        }
        let doc: Value = json_of(root, &[]);
        let readings = doc["readings"].as_array().unwrap();
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0]["wind_h"], 0.0);
        assert!(readings[0].get("run").is_none());
        assert!(doc["report"].get("run_note").is_none());
    }
}

#[test]
fn a_cycle_step_gives_each_position_its_own_reading() {
    let root = Dir(std::env::temp_dir().join(format!("tg-session-cycled-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root.0);
    take(&root.0);
    let doc = json_of(&root.0, &[]);
    check_readings(&doc);
    check_the_rest(&doc);
    // `--settle` changes nothing: the visits say where measuring began.
    let settled = json_of(&root.0, &["--settle", "15"]);
    assert_eq!(settled["readings"], doc["readings"]);
    check_files(&root.0);
    check_read_as_written(&root.0);
}
