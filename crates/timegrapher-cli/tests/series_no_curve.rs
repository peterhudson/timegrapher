//! `series` text says why there is no isochronism curve, in core's
//! words (`steady_views::iso_missing`, #2769): a short take has too few
//! readings, and a longer one at a steady amplitude has an amplitude that
//! has not moved enough.
use std::path::{Path, PathBuf};
use std::process::Command;
use timegrapher_core::steadiness::IsoShort;
use timegrapher_core::steady_views::iso_missing;

/// A fresh folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("tg-series-no-curve-{name}-{}", std::process::id()));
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

/// The `series` text's no-curve line on a synthetic watch of `secs`.
fn no_curve_line(name: &str, secs: u32) -> String {
    let dir = folder(name);
    let wav = dir.join("w.wav");
    let d = secs.to_string();
    let out = run(&dir, &["synth", wav.to_str().unwrap(), "--duration", &d]);
    assert!(out.status.success());
    let out = run(&dir, &["series", wav.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("No isochronism curve"))
        .collect();
    assert_eq!(lines.len(), 1, "{text}");
    lines[0].to_string()
}

/// 90 s of a steady synthetic watch: nine 10 s readings, none of the
/// steps full, so too few readings.
#[test]
fn series_says_a_short_take_has_too_few_readings() {
    let want = iso_missing(IsoShort::Short {
        readings: 9,
        full_steps: 0,
    });
    assert_eq!(no_curve_line("short", 90), want);
}

/// Nearly 7 min of a steady synthetic watch: readings enough, at one
/// amplitude, so it has not moved enough.
#[test]
fn series_says_a_steady_amplitude_has_not_moved_enough() {
    let line = no_curve_line("still", 400);
    let still = iso_missing(IsoShort::Still {
        from_deg: 270.0,
        to_deg: 270.0,
    });
    let (head, _) = still.split_once(" It stayed").unwrap();
    let (_, needs) = still.split_once("°. ").unwrap();
    assert!(line.starts_with(head), "{line}");
    assert!(line.contains(" It stayed "), "{line}");
    assert!(line.ends_with(needs), "{line}");
}
