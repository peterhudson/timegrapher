//! `session` on a take the stand turned through positions (a plan's Cycle
//! step, #3440): a reading for each position over its own visits, never one
//! under the first position's name made from them all.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use timegrapher_core::audio::write_wav;
use timegrapher_core::library;
use timegrapher_core::synth::{generate, SynthConfig};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Dir {
    let name = format!("tg-session-{name}-{}", std::process::id());
    let root = Dir(std::env::temp_dir().join(name));
    let _ = std::fs::remove_dir_all(&root.0);
    root
}

fn run(root: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.join("config"))
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn session(root: &Path, more: &[&str]) -> String {
    let take = root.join("take");
    let args = ["session", take.to_str().unwrap(), "--bph", "28800"];
    run(root, &[&args, more].concat())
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
    // Its temperature, typed in (#739).
    std::fs::write(dir.join("session.json"), "{\"typed_temperature_c\": 22.5}").unwrap();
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
        assert_eq!(r["temperature"]["low_c"], 22.5);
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
    assert_eq!(report["temperature"], "Temperature: 22.5 °C, typed in.");
    // Over the positions the run was set to go round, Crown Up unread (#3727).
    assert_eq!(report["test_positions"], json!(["CH", "CB", "3H"]));
    let x = report["states"][0]["x"].as_f64().unwrap();
    assert!((x - 1.0).abs() < 3.0, "{x}");
}

/// The readings' table stays in line under its heading, with a Wind column
/// as wide as the run's words.
fn check_table(text: &str) {
    let mut lines = text.lines().skip_while(|l| !l.starts_with("Position "));
    let head = lines.next().unwrap();
    let start = format!(
        "{:<21} {:<31} {:>7} {:>5}",
        "Position", "Wind", "Rate", "Amp"
    );
    assert!(head.starts_with(&start), "{text}");
    let recording = head.find("Recording").unwrap();
    assert!(lines.next().unwrap().trim_start().starts_with("s/d   deg"));
    for name in ["Dial Up (DU)", "Dial Down (DD)"] {
        let line = lines.next().unwrap();
        assert!(line.starts_with(&format!("{name:<21} {RUN} ")), "{text}");
        assert_eq!(line.find(". (card clock)"), Some(recording), "{text}");
    }
}

/// The text, the web page and the lists all say the run.
fn check_files(root: &Path) {
    let text = session(root, &[]);
    assert!(text.contains(NOTE), "{text}");
    assert_eq!(text.matches(RUN).count(), 2, "{text}");
    assert!(text.contains("Over a 2 min run from full wind"), "{text}");
    check_table(&text);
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

/// `watches show` gives the take no one reading, names the positions it
/// measured and never reads its sound, a reading kept for it before
/// included; the same sound in one position keeps its reading (#3593).
fn check_watches(root: &Path) {
    let config = root.join("config");
    std::env::set_var("TIMEGRAPHER_CONFIG_DIR", &config);
    let watches = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .env("TIMEGRAPHER_CONFIG_DIR", &config)
            .args(["watches", "--library"])
            .arg(root.join("library"))
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        out
    };
    let show = || {
        let out = watches(&["show", "Diver", "--json"]);
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        (doc["takes"][0].clone(), out.stderr)
    };
    watches(&["new", "Diver"]);
    watches(&["add-take", "Diver", root.join("take").to_str().unwrap()]);
    let dir = root.join("library/Diver/takes/take");
    // As a version before this one kept it: one Dial Up reading of it all.
    let whole = library::reading(&dir).unwrap();
    assert_eq!(whole.position.as_deref(), Some("DU"));
    assert!(library::kept_reading(&dir).is_some());
    let (t, said) = show();
    assert!(t["reading"].is_null(), "{t:#}");
    assert_eq!(t["positions"], json!(["DU", "DD"]));
    assert!(said.is_empty(), "{said:?}");
    let text = String::from_utf8(watches(&["show", "Diver"]).stdout).unwrap();
    assert!(text.contains(" · Dial Up, Dial Down · "), "{text}");
    // A run in one position has its reading, as before: held there by a
    // stand (#3525), and with no stand.
    let kept = dir.join("power-reserve.json");
    let mut run: Value = serde_json::from_slice(&std::fs::read(&kept).unwrap()).unwrap();
    run["position"] = json!("DU");
    let visit = json!([
        { "position": "DU", "from_s": 0.0, "measure_from_s": 5.0, "to_s": null },
    ]);
    run["cycle"]["positions"] = json!(["DU"]);
    run["cycle"]["visits"] = visit;
    for cycle in [run["cycle"].clone(), Value::Null] {
        run["cycle"] = cycle;
        std::fs::write(&kept, run.to_string()).unwrap();
        let (t, _) = show();
        assert_eq!(t["reading"], serde_json::to_value(&whole).unwrap());
        assert_eq!(t["positions"], json!(["DU"]));
    }
}

#[test]
fn a_cycle_step_gives_each_position_its_own_reading() {
    let root = scratch("cycled");
    take(&root.0);
    let doc = json_of(&root.0, &[]);
    check_readings(&doc);
    check_the_rest(&doc);
    // `--settle` changes nothing: the visits say where measuring began.
    let settled = json_of(&root.0, &["--settle", "15"]);
    assert_eq!(settled["readings"], doc["readings"]);
    check_files(&root.0);
    check_watches(&root.0);
    check_read_as_written(&root.0);
}

fn shapes(doc: &Value) -> Vec<bool> {
    let readings = doc["readings"].as_array().unwrap();
    readings.iter().map(|r| r["shape"].is_object()).collect()
}

/// `--no-shape` and the session file's `shape = false` give no position a
/// shape, and each reading names the clock it was corrected by.
#[test]
fn a_cycled_runs_shapes_are_turned_off_and_its_clock_named() {
    let root = scratch("cycled-clock");
    take(&root.0);
    let off = json_of(&root.0, &["--no-shape"]);
    assert_eq!(shapes(&off), [false, false]);
    let path = root.0.join("take/session.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!("shape = false\ncard_ppm_fast = 100.0\n{toml}"),
    )
    .unwrap();
    let doc = json_of(&root.0, &[]);
    assert_eq!(shapes(&doc), [false, false]);
    for i in 0..2 {
        let (card, m) = (
            &off["readings"][i]["measurement"],
            &doc["readings"][i]["measurement"],
        );
        assert_eq!(m["clock_ppm"], 100.0, "{m:#}");
        assert!(m["clock_source"].is_string(), "{m:#}");
        let rate = |m: &Value| m["rate_s_per_day"].as_f64().unwrap();
        assert!((rate(m) - rate(card) - 8.64).abs() < 0.01, "{m:#}");
    }
}

/// A position with no beat in it has no shape, beside one that has.
#[test]
fn a_position_with_no_beat_has_no_shape() {
    let root = scratch("cycled-noise");
    take(&root.0);
    let path = root.0.join("take/take.wav");
    let mut audio = timegrapher_core::audio::load(&path).unwrap();
    let fs = f64::from(audio.sample_rate);
    let mut noise = 1u32;
    for (i, x) in audio.samples.iter_mut().enumerate() {
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let t = i as f64 / fs;
        if VISITS
            .iter()
            .any(|v| v.0 == "DD" && v.1 <= t && Some(t) < v.2)
        {
            *x = (noise >> 16) as f32 / 65_536.0 * 0.01;
        }
    }
    write_wav(&path, &audio).unwrap();
    let doc = json_of(&root.0, &[]);
    let heard = |i: usize| &doc["readings"][i]["measurement"]["watch_heard"];
    assert_eq!((heard(0), heard(1)), (&json!(true), &json!(false)));
    assert_eq!(shapes(&doc), [true, false]);
}

/// Kept as its analysis alone, the take still gives each position's reading.
/// The one shape kept was measured across a turn, so it is no position's.
#[test]
fn a_cycled_run_kept_as_its_analysis_still_reads_each_position() {
    let root = scratch("cycled-kept");
    take(&root.0);
    let lib = root.0.join("lib");
    let from = root.0.join("take");
    let lib = ["--library", lib.to_str().unwrap()];
    let watches = |args: &[&str]| run(&root.0, &[&["watches"], args, &lib].concat());
    watches(&["new", "X"]);
    watches(&["add-take", "X", from.to_str().unwrap(), "--move"]);
    let kept = root.0.join("lib/X/takes/take");
    watches(&["keep-analysis-only", kept.to_str().unwrap()]);
    assert!(!kept.join("take.wav").exists());
    std::fs::rename(&kept, &from).unwrap();
    let doc = json_of(&root.0, &[]);
    check_readings(&doc);
    assert_eq!(shapes(&doc), [false, false]);
    // Were the first visit measured from the start for that whole minute,
    // it would be Dial Up's.
    let path = from.join("power-reserve.json");
    let mut run: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    run["cycle"]["visits"] = json!([
        { "position": "DU", "from_s": 0.0, "measure_from_s": 0.0, "to_s": 60.0 },
        { "position": "DD", "from_s": 62.0, "measure_from_s": 67.0, "to_s": 106.0 },
    ]);
    std::fs::write(&path, run.to_string()).unwrap();
    let doc = json_of(&root.0, &[]);
    assert_eq!(shapes(&doc), [true, false]);
    assert_eq!(doc["readings"][0]["shape"]["from_s"], 0.0);
}

/// A run in one position, as a plan's held step is (#3525): over its visit
/// as any cycled run, of no state of wind, with no word of differences
/// between positions (Vernon 415 on #3627, Norm 263's ruling there). Its
/// rate is a plain take's over the same seconds.
#[test]
fn a_run_in_one_position_says_nothing_of_differences() {
    let root = scratch("cycled-one");
    take(&root.0);
    let take = root.0.join("take");
    let kept = take.join("power-reserve.json");
    let mut run: Value = serde_json::from_slice(&std::fs::read(&kept).unwrap()).unwrap();
    // A run through two, with one of them left out, is read in one too.
    for positions in [json!(["DU"]), json!(["DU", "CU"])] {
        let cycle = &mut run["cycle"];
        cycle["visits"] = json!([
            { "position": "DU", "from_s": 0.0, "measure_from_s": 5.0, "to_s": 25.0 },
            { "position": "CU", "from_s": 108.0, "measure_from_s": 113.0, "to_s": null },
        ]);
        let count = positions.as_array().unwrap().len();
        cycle["visits"].as_array_mut().unwrap().truncate(count);
        cycle["positions"] = positions;
        std::fs::write(&kept, run.to_string()).unwrap();
        let doc = json_of(&root.0, &[]);
        let readings = doc["readings"].as_array().unwrap();
        assert_eq!(readings.len(), 1, "{doc:#}");
        assert!(readings[0]["wind_h"].is_null(), "{doc:#}");
        assert_eq!(readings[0]["run"]["text"], RUN);
        assert!(doc["report"]["ie"].is_null(), "{doc:#}");
        assert!(doc["report"].get("run_note").is_none(), "{doc:#}");
    }
    let text = session(&root.0, &[]);
    assert!(text.contains(RUN), "{text}");
    assert!(!text.contains("different stages"), "{text}");
    let rate = |doc: Value| {
        let m = &doc["readings"][0]["measurement"];
        m["rate_s_per_day"].as_f64().unwrap()
    };
    let held = rate(json_of(&root.0, &[]));
    std::fs::remove_file(&kept).unwrap();
    let toml = "[[recording]]\nfile = \".\"\nposition = \"DU\"\nwind_h = 0.0\n\
        settle_s = 0.0\nstart_s = 5.0\nend_s = 25.0\n";
    std::fs::write(take.join("session.toml"), toml).unwrap();
    let plain = rate(json_of(&root.0, &[]));
    assert!((held - plain).abs() < 0.05, "{held} for {plain} s/d");
}

/// A take the stand turned to the first position after it had begun, with
/// an entry for the position it left: each position's reading is what the
/// one entry gives, to the bit, and the position left is in none, its wind
/// given or not (Norm 263 on #3440, tests 1, 2, 3 and 6; Shane 11 on
/// #3592). The masks of both entries count.
#[test]
fn a_take_begun_before_its_run_reads_each_position_too() {
    let root = scratch("cycled-late");
    take(&root.0);
    let take = root.0.join("take");
    // Dial Up reached at 2 s, and measured from 5 s as before.
    let kept = take.join("power-reserve.json");
    let mut run: Value = serde_json::from_slice(&std::fs::read(&kept).unwrap()).unwrap();
    run["cycle"]["visits"][0]["from_s"] = json!(2.0);
    std::fs::write(&kept, run.to_string()).unwrap();
    let read = |entries: &str| {
        std::fs::write(take.join("session.toml"), entries).unwrap();
        json_of(&root.0, &["--no-shape"])
    };
    let entry = |rest: &str| format!("[[recording]]\nfile = \".\"\nsettle_s = 0.0\n{rest}\n");
    let one = read(&entry(
        "position = \"DU\"\nmasked = [[10.0, 12.0], [60.0, 62.0]]",
    ));
    let before =
        "position = \"CR\"\nstart_s = 0.0\nend_s = 2.0\nwind_h = 0.0\nmasked = [[10.0, 12.0]]";
    let first = "position = \"DU\"\nstart_s = 5.0\nmasked = [[60.0, 62.0]]";
    let two = read(&(entry(before) + &entry(first)));
    assert_eq!(two["readings"].as_array().unwrap().len(), 2, "{two:#}");
    // 40 s over two visits, less a mask of 2 s in each.
    let read_s = two["readings"][0]["duration_s"].as_f64().unwrap();
    assert!((read_s - 36.0).abs() < 1e-6, "{read_s}");
    assert_eq!(two["readings"], one["readings"]);
    assert_eq!(two["report"]["states"], one["report"]["states"]);
    let left = two["left_out"].as_array().unwrap();
    assert_eq!(left.len(), 2, "{left:?}");
    assert_eq!(
        (&left[0]["position"], &left[0]["start_s"]),
        (&json!("12H"), &json!(0.0))
    );
    assert_eq!(left[0]["why"], "before the run began");
    assert_eq!(left[1], one["left_out"][0]);
    let text = session(&root.0, &["--no-shape"]);
    assert!(
        text.contains("Crown Right (CR, 12H), 0\u{2013}2 s, left out: before the run began"),
        "{text}"
    );
}
