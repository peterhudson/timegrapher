//! `series` reads only the stretches a watch is heard in, as the app's
//! steadiness and distributions panes do (#2480): a lone sound file, a
//! take folder, and a take whose settling would otherwise reach into the
//! first reading. `long` reads the same stretches (#3493).
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-series-heard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run the command line with `args` in `dir`.
fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .current_dir(dir)
        .env("TIMEGRAPHER_CONFIG_DIR", dir)
        .args(args)
        .output()
        .unwrap()
}

/// A synthetic watch of `secs` at `dir/w.wav` (16-bit mono, 48 kHz), with
/// `from..to` seconds replaced by noise of peak `peak`: no watch is heard
/// there.
fn watch_with(dir: &Path, secs: u32, noise: (f64, f64), peak: i32) {
    let wav = dir.join("w.wav");
    let d = secs.to_string();
    let out = run(dir, &["synth", wav.to_str().unwrap(), "--duration", &d]);
    assert!(out.status.success());
    put_noise(dir, noise, peak);
}

/// Replace `from..to` seconds of `dir/w.wav` with noise of peak `peak`.
fn put_noise(dir: &Path, (from, to): (f64, f64), peak: i32) {
    let wav = dir.join("w.wav");
    let mut bytes = std::fs::read(&wav).unwrap();
    let mut seed: u32 = 1;
    for i in (from * 48_000.0) as usize..(to * 48_000.0) as usize {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let v = (seed >> 16) as i32 % (2 * peak + 1) - peak;
        let at = 44 + 2 * i;
        bytes[at..at + 2].copy_from_slice(&(v as i16).to_le_bytes());
    }
    std::fs::write(&wav, bytes).unwrap();
}

/// The `series` JSON of `what` in `dir`.
fn series(dir: &Path, what: &str) -> Value {
    let out = run(dir, &["series", what, "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The stretches `series` left out, start and end.
fn masked(v: &Value) -> Vec<(f64, f64)> {
    v["input"]["settings"]["masked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m[0].as_f64().unwrap(), m[1].as_f64().unwrap()))
        .collect()
}

/// Whether `masked` leaves out most of `from..to`, and nothing far
/// outside it: what no reading hears a watch in, to within a reading.
fn leaves_out(masked: &[(f64, f64)], (from, to): (f64, f64)) -> bool {
    masked
        .iter()
        .any(|&(a, b)| a >= from - 10.0 && a <= from + 5.0 && b >= to - 10.0 && b <= to + 10.0)
}

const QUIET: (f64, f64) = (50.0, 80.0);

/// A lone sound file with 30 s no watch is heard in: `series` leaves the
/// stretch out (A2 and A3 on #2480).
#[test]
fn series_leaves_out_what_no_reading_hears_in_a_lone_file() {
    let dir = folder("file");
    watch_with(&dir, 120, QUIET, 3);
    let v = series(&dir, "w.wav");
    let m = masked(&v);
    assert!(leaves_out(&m, QUIET), "{m:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same recording as a take folder: the stretch is left out, and the
/// one run keeps its time over it (Norm's amendment on #2480).
#[test]
fn series_leaves_out_what_no_reading_hears_in_a_take() {
    let dir = folder("take");
    watch_with(&dir, 120, QUIET, 3);
    std::fs::write(
        dir.join("session.toml"),
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"w.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let v = series(&dir, ".");
    let m = masked(&v);
    assert!(leaves_out(&m, QUIET), "{m:?}");
    let runs = &v["input"]["settings"]["stretches"];
    assert_eq!(runs.as_array().map(Vec::len), Some(1), "{runs}");
    let (a, b) = (runs[0][0].as_f64().unwrap(), runs[0][1].as_f64().unwrap());
    assert!(a < QUIET.0 && b > QUIET.1, "{runs}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take handled for its first 35 s, with the settling given: the
/// readings the heard flags come from are cut at the settling's end, as
/// the app's are, so the first reading after it hears the watch and the
/// run is read from there. Read through the settling instead, the reading
/// over its end hears the handling, and the run starts a reading later.
#[test]
fn series_reads_the_heard_flags_cut_at_a_settling() {
    let dir = folder("settle");
    let settle_s = 35.0;
    watch_with(&dir, 150, (0.0, settle_s), 8000);
    std::fs::write(
        dir.join("session.toml"),
        format!(
            "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"w.wav\"\n\
             position = \"DU\"\nsettle_s = {settle_s:.1}\n"
        ),
    )
    .unwrap();
    let v = series(&dir, ".");
    let runs = &v["input"]["settings"]["stretches"];
    let from = runs[0][0].as_f64().unwrap();
    assert!(
        (settle_s..settle_s + 2.0).contains(&from),
        "the run is read from {from} s, not from the settling's end: {runs}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `long` leaves out the stretches `series` does, of a lone file and of a
/// take, and reads the same runs (Norm on #3493).
#[test]
fn long_reads_the_stretches_series_reads() {
    let dir = folder("long");
    watch_with(&dir, 120, QUIET, 3);
    let same = |what: &str| {
        let out = run(&dir, &["long", what, "--json", "--out", "out"]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        let long: Value = serde_json::from_slice(&out.stdout).unwrap();
        let series = series(&dir, what);
        let m = masked(&long);
        assert!(leaves_out(&m, QUIET), "{what}: {m:?}");
        for key in ["masked", "stretches"] {
            let of = |v: &Value| v["input"]["settings"][key].clone();
            assert_eq!(of(&long), of(&series), "{what}: {key}");
        }
        // The time left out holds no beats to expect (#3913).
        let clean = long["clean_fraction"].as_f64().unwrap();
        assert!(clean > 0.97, "{what}: {clean}");
        let page = std::fs::read_to_string(dir.join("out/report.html")).unwrap();
        assert!(page.contains("<td>2:00 (0:") && page.contains(" left out) at "));
    };
    same("w.wav");
    std::fs::write(
        dir.join("session.toml"),
        "bph = 28800\nlift = 52\n\n[wheels]\n\"Own wheel\" = 75.0\n\n\
         [[recording]]\nfile = \"w.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    same(".");
    // Both name the wheels the session file gives.
    let long = run(&dir, &["long", ".", "--json", "--out", "out"]);
    for doc in [
        serde_json::from_slice(&long.stdout).unwrap(),
        series(&dir, "."),
    ] {
        let named = doc["input"]["settings"]["named_wheels"].as_array().unwrap();
        assert!(named.iter().any(|w| w["name"] == "Own wheel"), "{named:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A watch heard only outside the stretch a take's entry reads: `long`
/// says it found no regular beat there and gives no figure, as `series`
/// and `session` give none. Peak 300 is noise a 30 s reading takes for a
/// watch though no 10 s reading does.
#[test]
fn long_gives_no_figure_where_the_stretch_read_holds_no_watch() {
    let dir = folder("outside");
    for peak in [300, 8000] {
        watch_with(&dir, 120, (0.0, 60.0), peak);
        std::fs::write(
            dir.join("session.toml"),
            "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"w.wav\"\n\
             position = \"DU\"\nend_s = 50.0\n",
        )
        .unwrap();
        let out = run(&dir, &["long", ".", "--out", "out"]);
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("No regular beat found"), "{peak}: {text}");
        assert!(!text.contains("s/d over the run"), "{peak}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// One reading that passes in 5 minutes of noise doesn't leave out the
/// rest: `long` and `series` say no regular beat was found, as the whole
/// take reads. A watch on for 45 s of it is read alone (#4248).
#[test]
fn one_reading_heard_in_noise_is_no_watch() {
    let dir = folder("chance");
    let long = || {
        let out = run(&dir, &["long", "w.wav", "--bph", "28800", "--out", "out"]);
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    watch_with(&dir, 300, (0.0, 286.0), 8000);
    let series = run(&dir, &["series", "w.wav", "--bph", "28800"]);
    let series = String::from_utf8_lossy(&series.stdout).into_owned();
    for text in [long(), series] {
        assert!(
            text.contains("No regular beat found (timing scatter"),
            "{text}"
        );
        assert!(!text.contains("s/d over the run"), "{text}");
        assert!(!text.contains("left out) at"), "{text}");
    }
    watch_with(&dir, 300, (0.0, 255.0), 8000);
    let text = long();
    assert!(text.contains("s/d over the run"), "{text}");
    assert!(text.contains("left out) at"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rate `long` gives `what` in `dir` at 28800 bph, and what it leaves
/// out, which `series` leaves out too.
fn long_rate(dir: &Path, what: &str) -> (f64, Vec<(f64, f64)>) {
    let args = ["long", what, "--bph", "28800", "--json", "--out", "out"];
    let out = run(dir, &args);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let long: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(masked(&long), masked(&series(dir, what)), "{what}");
    let rate = long["overall"]["rate_s_per_day"].as_f64().unwrap();
    (rate, masked(&long))
}

/// Noise before the watch that passes for one in a single 10 s reading is
/// left out with the rest of it. Read as heard, that reading put the run at
/// −68 s/d, where the watch is at +5 (#4523).
#[test]
fn one_reading_heard_in_the_noise_before_a_watch_is_left_out() {
    let dir = folder("lead");
    watch_with(&dir, 140, (0.0, 80.0), 300);
    let (rate, m) = long_rate(&dir, "w.wav");
    assert!((rate - 5.0).abs() < 0.2, "{rate} s/d");
    assert!(m.len() == 1 && leaves_out(&m, (0.0, 80.0)), "{m:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// In a take, each position's run is judged by its own watch's start: 15 s
/// heard between two stretches of noise at the start of the second go with
/// the noise, and the first position's watch stays (#4523).
#[test]
fn a_later_positions_noise_before_the_watch_is_left_out() {
    let dir = folder("lead-take");
    watch_with(&dir, 90, (0.0, 0.0), 0);
    std::fs::rename(dir.join("w.wav"), dir.join("first.wav")).unwrap();
    watch_with(&dir, 210, (0.0, 60.0), 8000);
    put_noise(&dir, (75.0, 150.0), 8000);
    std::fs::write(
        dir.join("session.toml"),
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"first.wav\"\nposition = \"DU\"\n\n\
         [[recording]]\nfile = \"w.wav\"\nposition = \"CU\"\n",
    )
    .unwrap();
    let (rate, m) = long_rate(&dir, ".");
    assert!((rate - 5.0).abs() < 0.2, "{rate} s/d");
    assert!(leaves_out(&m, (90.0, 240.0)), "{m:?}");
    assert!(m.iter().all(|&(a, b)| b <= 30.0 || a >= 80.0), "{m:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
