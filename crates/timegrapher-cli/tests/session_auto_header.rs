//! A session read on Auto says so in its header (#2432): the text and the
//! HTML report give "Auto" and the beat rate heard, never the standard
//! rate the lock was read at alone, and a set rate as before.
use std::{path::Path, path::PathBuf, process::Command};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("tg-auto-header-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", std::env::temp_dir())
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A take folder: 40 s of a balance at `bph` (none: quiet noise with no
/// watch in it), a session file that keeps 17,280, and a recorder's
/// `session.json` with `rec` as its `bph`.
fn take(dir: &Path, bph: Option<u32>, rec: &str) -> String {
    let wav = dir.join("take.wav");
    match bph {
        Some(bph) => {
            let bph = format!("--bph={bph}");
            let wav = wav.to_string_lossy();
            run(&["synth", &wav, "--duration=40", &bph, "--rate=0"]);
        }
        None => std::fs::write(&wav, noise_wav(48_000, 40)).unwrap(),
    }
    std::fs::write(
        dir.join("session.toml"),
        "bph = 17280\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let record = format!(r#"{{"watch": "", "position": "DU", "lift_deg": 52.0, "bph": {rec}}}"#);
    std::fs::write(dir.join("session.json"), record).unwrap();
    dir.to_string_lossy().into_owned()
}

/// `secs` of quiet noise at `rate` Hz as a mono 16-bit WAV: a take with
/// no regular beat in it.
fn noise_wav(rate: u32, secs: u32) -> Vec<u8> {
    let n = rate * secs;
    let mut out = Vec::with_capacity(44 + 2 * n as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + 2 * n).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(2 * rate).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(2 * n).to_le_bytes());
    let mut x: u32 = 1;
    for _ in 0..n {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let v = ((x >> 16) as i32 % 601 - 300) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn watch_line(text: &str) -> &str {
    text.lines()
        .find(|l| l.starts_with("Watch "))
        .unwrap_or_else(|| panic!("no Watch line in {text}"))
}

/// The HTML report's Movement row, from the report the text names.
fn movement_row(text: &str) -> String {
    let file = text
        .lines()
        .find_map(|l| l.strip_prefix("Report "))
        .unwrap_or_else(|| panic!("no Report line in {text}"))
        .trim();
    let html = std::fs::read_to_string(file).unwrap();
    let row = html
        .split_once("<tr><th>Movement</th><td>")
        .unwrap_or_else(|| panic!("no Movement row in {html}"))
        .1;
    row.split_once("</td>").unwrap().0.to_string()
}

#[test]
fn off_every_standard_on_auto_the_header_gives_the_rate_heard() {
    let dir = Dir::new("off");
    let take = take(&dir.0, Some(17_570), "null");
    let text = run(&["session", &take]);
    let line = watch_line(&text);
    // 17,570 bph synthesised at 0 s/d, heard at 17570 to its place.
    let want = "Auto, 17570 bph heard, lift angle 52°, the default";
    assert_eq!(line, format!("Watch        {want}"));
    assert_eq!(movement_row(&text), want);
}

#[test]
fn on_a_standard_rate_on_auto_the_header_gives_the_rate_found() {
    let dir = Dir::new("std");
    let take = take(&dir.0, Some(18_000), "null");
    let text = run(&["session", &take]);
    let line = watch_line(&text);
    assert!(line.contains("Auto, 18000 bph found, lift angle"), "{line}");
    assert!(movement_row(&text).starts_with("Auto, 18000 bph found, "));
}

#[test]
fn a_set_rate_is_given_as_before() {
    let dir = Dir::new("set");
    let take = take(&dir.0, Some(17_570), "17280");
    let text = run(&["session", &take]);
    let line = watch_line(&text);
    assert!(line.contains("17280 bph, lift angle"), "{line}");
    assert!(!line.contains("Auto"), "{line}");
    assert!(movement_row(&text).starts_with("17280 bph, "));
}

#[test]
fn with_no_watch_heard_on_auto_the_header_says_auto_alone() {
    let dir = Dir::new("none");
    let take = take(&dir.0, None, "null");
    let text = run(&["session", &take]);
    let want = "Auto, lift angle 52°, the default";
    assert_eq!(watch_line(&text), format!("Watch        {want}"));
    assert_eq!(movement_row(&text), want);
}

/// The Beat Rate cell of a CSV report.
fn csv_beat_rate(csv: &str) -> Option<&str> {
    csv.lines().find_map(|l| l.strip_prefix("Beat Rate (bph),"))
}

/// The text reports' Beat Rate line gives the rate heard in the header's
/// words where Auto's lock is off every standard rate, never the standard
/// rate it was read against (#2554); a rate found or set as before. So
/// does the CSV file beside each (#3882). Off every standard rate, both say
/// why the position has no rate (#4580).
#[test]
fn the_text_reports_give_the_rate_heard_off_every_standard() {
    let heard = "Auto, 17570 bph heard";
    let cases = [
        ("off", 17_570, "null", heard, "\"Auto, 17570 bph heard\""),
        ("std", 18_000, "null", "18,000 bph", "18000"),
        ("set", 17_570, "17280", "17,280 bph", "17280"),
    ];
    for (name, bph, rec, want, cell) in cases {
        let dir = Dir::new(&format!("report-{name}"));
        let take = take(&dir.0, Some(bph), rec);
        // A Positions Test's report and, for a 45° stop, a Dynamic
        // Poise test's.
        for (position, file) in [("DU", "positions-report.txt"), ("1H30", "poise-report.txt")] {
            let toml = dir.0.join("session.toml");
            let text = format!("[[recording]]\nfile = \"take.wav\"\nposition = \"{position}\"\n");
            std::fs::write(toml, format!("bph = 17280\n\n{text}")).unwrap();
            let doc: serde_json::Value =
                serde_json::from_str(&run(&["session", &take, "--json"])).unwrap();
            let report = &doc["text_reports"][0];
            assert_eq!(report["file"], file, "{name}");
            let text = report["text"].as_str().unwrap();
            let line = text.lines().find(|l| l.starts_with("Beat Rate")).unwrap();
            assert_eq!(line, format!("Beat Rate  {want}"), "{name}, {file}");
            let csv = doc["csv_reports"][0]["text"].as_str().unwrap();
            assert_eq!(csv_beat_rate(csv), Some(cell), "{name}, {file}");
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let why = "as the watch was not near a standard rate when Auto locked on (17570 bph";
            for said in [&text, csv] {
                assert_eq!(said.contains(why), name == "off", "{name}, {file}: {said}");
            }
        }
    }
}

/// The first stop can be empty, started before the watch was on the
/// microphone: the reports give the rate heard at the next one.
#[test]
fn the_text_reports_give_the_rate_heard_after_an_empty_first_stop() {
    let dir = Dir::new("report-empty-first");
    let take = take(&dir.0, Some(17_570), "null");
    std::fs::write(dir.0.join("empty.wav"), noise_wav(48_000, 40)).unwrap();
    for (first, next) in [("DU", "DD"), ("1H30", "4H30")] {
        let text = format!(
            "[[recording]]\nfile = \"empty.wav\"\nposition = \"{first}\"\n\n\
             [[recording]]\nfile = \"take.wav\"\nposition = \"{next}\"\n"
        );
        std::fs::write(dir.0.join("session.toml"), text).unwrap();
        let doc: serde_json::Value =
            serde_json::from_str(&run(&["session", &take, "--json"])).unwrap();
        let heard = |i: usize| doc["readings"][i]["measurement"]["watch_heard"].as_bool();
        assert_eq!((heard(0), heard(1)), (Some(false), Some(true)), "{doc}");
        let text = doc["text_reports"][0]["text"].as_str().unwrap();
        let line = text.lines().find(|l| l.starts_with("Beat Rate"));
        assert_eq!(line, Some("Beat Rate  Auto, 17570 bph heard"), "{text}");
        let csv = doc["csv_reports"][0]["text"].as_str().unwrap();
        let cell = Some("\"Auto, 17570 bph heard\"");
        assert_eq!(csv_beat_rate(csv), cell, "{csv}");
    }
}
