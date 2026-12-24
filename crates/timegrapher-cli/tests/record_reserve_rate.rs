//! `timegrapher record --power-reserve` on Auto reads its stop at the rate
//! the watch is heard at: a first lock on noise gives way to the watch, so
//! the test isn't ended as stopped while the watch runs (#2496; Norm 37's
//! file A on #2527).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
}

fn run(args: &[&str]) -> std::process::Output {
    let out = bin().args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn synth(dir: &Path, name: &str, seconds: &str, bph: &str) -> PathBuf {
    let f = dir.join(name);
    let path = f.to_str().unwrap();
    run(&["synth", path, "--duration", seconds, "--bph", bph]);
    f
}

/// 32 s of 72,000 clicks (Auto's first lock), then 620 s of a 28,800
/// watch: the test runs the whole file and ends by hand. Held at the
/// first lock, it ended as stopped 600 s after the clicks. Main only (Norm 263 on #3215).
#[test]
fn a_first_lock_on_noise_does_not_end_the_test_as_stopped_on_main() {
    let d = std::env::temp_dir().join(format!("tg-reserve-rate-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let clicks = synth(&d, "clicks.wav", "32", "72000");
    let watch = synth(&d, "watch.wav", "620", "28800");
    let joined = d.join("joined.flac");
    let (c, w, j) = (
        clicks.to_str().unwrap(),
        watch.to_str().unwrap(),
        joined.to_str().unwrap(),
    );
    run(&["excerpt", c, w, "--out", j]);
    let take = d.join("take");
    let take = take.to_str().unwrap();
    let out = run(&[
        "record",
        take,
        "--position",
        "DU",
        "--file",
        j,
        "--power-reserve",
        "--json",
    ]);
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["power_reserve"]["ending"], "by_hand", "{doc}");
    assert_eq!(doc["check"]["to_s"], 652.0, "{doc}");
    let _ = fs::remove_dir_all(&d);
}

/// `record --power-reserve` on Auto over `parts` (each a synth watch's
/// seconds and beat rate, `None` for silence), joined in a new folder
/// `name`: the session folder and the command's JSON.
fn reserve_run(name: &str, parts: &[(&str, Option<&str>)]) -> (PathBuf, serde_json::Value) {
    let d = std::env::temp_dir().join(format!("tg-reserve-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let files: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(i, &(seconds, bph))| {
            let f = d.join(format!("part{i}.wav"));
            match bph {
                Some(bph) => {
                    synth(&d, &format!("part{i}.wav"), seconds, bph);
                }
                None => silence(&f, seconds.parse().unwrap()),
            }
            f.to_str().unwrap().to_string()
        })
        .collect();
    let joined = d.join("joined.flac");
    let mut args = vec!["excerpt"];
    args.extend(files.iter().map(String::as_str));
    args.extend(["--out", joined.to_str().unwrap()]);
    run(&args);
    let session = d.join("take");
    let out = run(&[
        "record",
        session.to_str().unwrap(),
        "--position",
        "DU",
        "--file",
        joined.to_str().unwrap(),
        "--power-reserve",
        "--json",
    ]);
    (session, serde_json::from_slice(&out.stdout).unwrap())
}

/// `seconds` of digital silence at the synth's 48 kHz, 16-bit mono.
fn silence(f: &Path, seconds: u32) {
    let data = 2 * seconds * 48_000;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&48_000u32.to_le_bytes());
    w.extend_from_slice(&96_000u32.to_le_bytes()); // bytes per second
    w.extend_from_slice(&2u16.to_le_bytes()); // bytes per frame
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    w.resize(44 + data as usize, 0);
    fs::write(f, w).unwrap();
}

/// The run as each surface that publishes it gives it: the command's
/// JSON, the `power-reserve.json` it wrote, and `session` on the folder
/// (its JSON and its text line). Each must be the one run.
fn published(session: &Path, doc: &serde_json::Value) -> serde_json::Value {
    let r = &doc["power_reserve"];
    let written: serde_json::Value =
        serde_json::from_slice(&fs::read(session.join("power-reserve.json")).unwrap()).unwrap();
    assert_eq!(&written, r, "power-reserve.json differs from record --json");
    let dir = session.to_str().unwrap();
    let card: serde_json::Value =
        serde_json::from_slice(&run(&["session", dir, "--json"]).stdout).unwrap();
    assert_eq!(&card["power_reserve"], r, "session --json differs");
    let text = String::from_utf8(run(&["session", dir]).stdout).unwrap();
    let line = format!(
        "Power reserve {}",
        timegrapher_core::power_reserve::run_text(r["run_s"].as_f64().unwrap())
    );
    assert!(text.contains(&line), "session says no {line:?}:\n{text}");
    r.clone()
}

/// #2543 (Norm 41's ruling; Norm 37's file A from #2527): 32 s of 72,000
/// clicks, then 700 s of a 28,800 watch. The take on its own reads the
/// whole file at 72,000, where the watch's beats leave a short run with
/// pauses (686.18 s with 9 pauses before the fix); the test's figures are
/// read at the test's rate, 28,800, as the live check and the app read
/// them: the whole run to the file's last tick, with no pauses.
#[test]
fn a_tests_run_is_read_at_the_tests_rate() {
    let (session, doc) = reserve_run("file-a", &[("32", Some("72000")), ("700", Some("28800"))]);
    let r = published(&session, &doc);
    assert_eq!(r["ending"], "by_hand", "{r}");
    assert_eq!(r["pauses"], serde_json::json!([]), "{r}");
    let last = r["last_beat_s"].as_f64().unwrap();
    // The file's last tick: 732 s less a beat's 0.125 s or less.
    assert!((731.875..732.0).contains(&last), "last beat {last}");
    let hours = r["hours"].as_array().unwrap();
    assert_eq!(hours.len(), 1, "{r}");
    assert_eq!(hours[0]["bph"], 28_800, "{r}");
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// #2543's file C: 100 s of a 28,800 watch, then 700 s of silence, a
/// real stop. The take and the test read it at the one rate, so it is
/// written as it was before the fix: stopped, the last beat the watch's
/// last tick (99.92 s at #2542's head). Main only (Norm 263 on #3215).
#[test]
fn a_real_stop_read_at_the_tests_rate_stays_as_it_was_on_main() {
    let (session, doc) = reserve_run("file-c", &[("100", Some("28800")), ("700", None)]);
    let r = published(&session, &doc);
    assert_eq!(r["ending"], "stopped", "{r}");
    let last = r["last_beat_s"].as_f64().unwrap();
    assert!((last - 99.92).abs() < 0.005, "last beat {last}");
    assert_eq!(r["pauses"], serde_json::json!([]), "{r}");
    let _ = fs::remove_dir_all(session.parent().unwrap());
}
