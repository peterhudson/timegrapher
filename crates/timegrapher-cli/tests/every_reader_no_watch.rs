//! One input, every reader (#2429, fixture 1): two minutes of a stand's noise
//! with no watch in it, read by `analyze` (its text, its JSON, `--trend`
//! and `--windows`), `session` (JSON, readings.csv, the positions report),
//! `long` (JSON, summary.json, slices.csv, amplitude.csv, beats.csv) and
//! `series` (JSON). Every one must give the one answer: no watch heard,
//! so no rate, amplitude or beat error, no beat rate where none was set,
//! no beats, and the `no_watch` caveat with the same reason.
//!
//! A reader that still gives another answer is listed in [`KNOWN`] with
//! its issue, and the test requires it still to differ: the list only
//! shrinks, and the fix that makes a reader agree removes its line.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The readers that do not yet give the fixture's answer, each with the
/// issue that fixes it.
const KNOWN: &[(&str, u32)] = &[
    ("long: bph", 2738),
    ("long: beats_found", 2738),
    ("long: summary.json bph", 2738),
    ("long: beats.csv rows", 2738),
    ("series: bph", 2738),
];

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Two minutes of the stand's noise at 48 kHz with no watch, as core's
/// edge takes make it: long enough for `long` and `series` to have whole
/// 10 s readings to give or withhold.
fn noise(path: &Path) {
    let audio = timegrapher_core::audio::Audio {
        samples: timegrapher_core::edge_takes::silence(120.0, 1),
        sample_rate: 48_000,
    };
    timegrapher_core::audio::write_wav(path, &audio).unwrap();
}

/// `timegrapher ARGS` with its own settings folder (no stored clock
/// correction reaches the reading); its standard output.
fn tg(config: &Path, args: &[&std::ffi::OsStr]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .env("TIMEGRAPHER_CONFIG_DIR", config)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn json(config: &Path, args: &[&std::ffi::OsStr]) -> Value {
    serde_json::from_str(&tg(config, args)).unwrap()
}

/// The rows of a CSV file under its header, split at commas.
fn rows(path: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(path).unwrap();
    (text.lines().skip(1))
        .map(|l| l.split(',').map(str::to_string).collect())
        .collect()
}

/// The column `name` of the CSV file at `path`, one cell per row.
fn column(path: &Path, name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let head = text.lines().next().unwrap();
    let at = (head.split(','))
        .position(|h| h == name)
        .unwrap_or_else(|| panic!("no {name} column in {}", path.display()));
    rows(path).into_iter().map(|r| r[at].clone()).collect()
}

/// The `no_watch` caveat's reason in `doc`'s caveats, if it has one.
fn no_watch(doc: &Value) -> Option<&str> {
    (doc["caveats"].as_array()?.iter())
        .find(|c| c["code"] == "no_watch")
        .and_then(|c| c["reason"].as_str())
}

/// One reader's checks, run on a thread of its own.
type Reader<'a> = Box<dyn FnOnce(&mut Checks) + Send + 'a>;

/// What each reader gave, as (what, agrees with the fixture's answer).
struct Checks(Vec<(String, bool)>);
impl Checks {
    fn check(&mut self, what: &str, agrees: bool) {
        self.0.push((what.to_string(), agrees));
    }
    fn null(&mut self, what: &str, v: &Value) {
        self.check(what, v.is_null());
    }
}

#[test]
fn stand_noise_is_no_watch_in_every_reader() {
    let dir =
        Dir(std::env::temp_dir().join(format!("otg-every-reader-no-watch-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    let config = dir.0.join("config");
    let take = dir.0.join("take");
    std::fs::create_dir_all(&take).unwrap();
    // A take folder of one position: `session` reads it, the others read
    // its one file.
    let wav = take.join("DU.wav");
    noise(&wav);
    // The readers side by side, each in its own process and folder.
    let (config, root, wav, take) = (&config, &dir.0, &wav, &take);
    let c = std::thread::scope(|s| {
        let readers: [Reader; 5] = [
            Box::new(|c| analyze(c, config, root, wav)),
            Box::new(|c| analyze_text(c, config, wav)),
            Box::new(|c| session(c, config, root, take)),
            Box::new(|c| long(c, config, root, wav)),
            Box::new(|c| series(c, config, wav)),
        ];
        let runs: Vec<_> = (readers.into_iter())
            .map(|read| {
                s.spawn(move || {
                    let mut c = Checks(Vec::new());
                    read(&mut c);
                    c.0
                })
            })
            .collect();
        Checks(runs.into_iter().flat_map(|r| r.join().unwrap()).collect())
    });

    let differ: Vec<&str> = (c.0.iter())
        .filter(|(_, agrees)| !agrees)
        .map(|(what, _)| what.as_str())
        .collect();
    let unlisted: Vec<&&str> = (differ.iter())
        .filter(|d| !KNOWN.iter().any(|(k, _)| k == *d))
        .collect();
    assert!(
        unlisted.is_empty(),
        "these readers give another answer than no watch: {unlisted:?}"
    );
    let fixed: Vec<String> = (KNOWN.iter())
        .filter(|(k, _)| !differ.contains(k))
        .map(|(k, n)| format!("{k} (#{n})"))
        .collect();
    assert!(
        fixed.is_empty(),
        "these now agree: remove them from KNOWN: {fixed:?}"
    );
    // Every check ran: a renamed check would otherwise pass unseen.
    for (k, _) in KNOWN {
        assert!(c.0.iter().any(|(what, _)| what == k), "no check {k:?}");
    }
}

/// `analyze`: its JSON, and the `--trend` and `--windows` files.
fn analyze(c: &mut Checks, config: &Path, dir: &Path, wav: &Path) {
    let trend = dir.join("trend.csv");
    let windows = dir.join("windows.csv");
    let doc = json(
        config,
        &[
            "analyze".as_ref(),
            wav.as_os_str(),
            "--json".as_ref(),
            "--trend".as_ref(),
            trend.as_os_str(),
            "--windows".as_ref(),
            windows.as_os_str(),
        ],
    );
    c.check("analyze: watch_heard", doc["watch_heard"] == false);
    for key in [
        "overall",
        "rate_s_per_day",
        "amplitude_deg",
        "beat_error_unlock_ms",
        "confidence",
        "bph",
        "rate_p05",
        "rate_p95",
    ] {
        c.null(&format!("analyze: {key}"), &doc[key]);
    }
    c.check("analyze: beats_found", doc["beats_found"] == 0);
    c.check("analyze: no_watch", no_watch(&doc) == Some("scatter"));

    let heard = column(&trend, "heard");
    c.check(
        "analyze --trend: heard",
        !heard.is_empty() && heard.iter().all(|h| h == "false"),
    );
    for key in ["rate_s_per_day", "amplitude_deg", "beat_error_ms"] {
        c.check(
            &format!("analyze --trend: {key}"),
            column(&trend, key).iter().all(String::is_empty),
        );
    }

    let windows = rows(&windows);
    c.check(
        "analyze --windows: rate rows",
        (windows.iter())
            .filter(|r| r[0] == "rate")
            .all(|r| r[3].is_empty()),
    );
    c.check(
        "analyze --windows: beat errors",
        windows.iter().all(|r| r[4].is_empty() && r[5].is_empty()),
    );
    c.check(
        "analyze --windows: amplitudes",
        windows.iter().all(|r| r[6].is_empty() && r[7].is_empty()),
    );
}

/// `analyze`'s text.
fn analyze_text(c: &mut Checks, config: &Path, wav: &Path) {
    let text = tg(config, &["analyze".as_ref(), wav.as_os_str()]);
    c.check(
        "analyze: text",
        text.contains("No regular beat found") && !text.contains("s/d"),
    );
}

/// `session` on the take folder: its JSON, readings.csv and the positions
/// report.
fn session(c: &mut Checks, config: &Path, dir: &Path, take: &Path) {
    let out = dir.join("session");
    let doc = json(
        config,
        &[
            "session".as_ref(),
            take.as_os_str(),
            "--json".as_ref(),
            "--out".as_ref(),
            out.as_os_str(),
        ],
    );
    let readings = doc["readings"].as_array().unwrap();
    c.check("session: one reading", readings.len() == 1);
    let r = &readings[0];
    let m = &r["measurement"];
    c.check("session: watch_heard", m["watch_heard"] == false);
    for key in [
        "rate_s_per_day",
        "beat_error_ms",
        "beat_error_unlock_ms",
        "amplitude_deg",
        "rate_window_median_s_per_day",
        "rate_p05",
        "rate_p95",
        "confidence",
    ] {
        c.null(&format!("session: {key}"), &m[key]);
    }
    c.null("session: reading bph", &r["bph"]);
    c.null("session: bph", &doc["bph"]);
    c.check("session: no_watch", no_watch(m) == Some("scatter"));

    let csv = out.join("readings.csv");
    for key in [
        "rate_s_per_day",
        "rate_window_median_s_per_day",
        "amplitude_deg",
        "beat_error_unlock_ms",
        "beat_error_drop_ms",
    ] {
        c.check(
            &format!("session readings.csv: {key}"),
            column(&csv, key) == [""],
        );
    }
    let report = std::fs::read_to_string(out.join("positions-report.txt")).unwrap();
    let line = (report.lines())
        .find(|l| l.starts_with("Dial Up (DU)"))
        .unwrap_or_else(|| panic!("no Dial Up (DU) line in\n{report}"));
    c.check(
        "session positions-report.txt",
        line.split_whitespace().skip(3).all(|w| w == "-"),
    );
}

/// `long`: its JSON, summary.json and the files it writes beside them.
fn long(c: &mut Checks, config: &Path, dir: &Path, wav: &Path) {
    let out = dir.join("long");
    let doc = json(
        config,
        &[
            "long".as_ref(),
            wav.as_os_str(),
            "--json".as_ref(),
            "--out".as_ref(),
            out.as_os_str(),
        ],
    );
    for key in [
        "overall",
        "beat_error_unlock_ms",
        "rate_p05",
        "rate_p95",
        "amplitude_deg",
        "amplitude_p05",
        "amplitude_p95",
    ] {
        c.null(&format!("long: {key}"), &doc[key]);
    }
    c.null("long: bph", &doc["bph"]);
    c.check("long: beats_found", doc["beats_found"] == 0);
    c.check("long: no_watch", no_watch(&doc) == Some("scatter"));
    let summary: Value =
        serde_json::from_slice(&std::fs::read(out.join("summary.json")).unwrap()).unwrap();
    c.null("long: summary.json bph", &summary["bph"]);
    c.check(
        "long: summary.json no_watch",
        no_watch(&summary) == Some("scatter"),
    );

    let slices = rows(&out.join("slices.csv"));
    c.check(
        "long slices.csv",
        !slices.is_empty() && slices.iter().all(|r| r[2..].iter().all(|v| v == "-")),
    );
    c.check(
        "long amplitude.csv",
        rows(&out.join("amplitude.csv")).is_empty(),
    );
    c.check(
        "long: beats.csv rows",
        rows(&out.join("beats.csv")).is_empty(),
    );
}

/// `series`: its JSON, each series' readings and findings.
fn series(c: &mut Checks, config: &Path, wav: &Path) {
    let doc = json(
        config,
        &["series".as_ref(), wav.as_os_str(), "--json".as_ref()],
    );
    c.null("series: bph", &doc["bph"]);
    c.check("series: no_watch", no_watch(&doc) == Some("scatter"));
    c.check(
        "series: findings",
        doc["findings"].as_array().is_some_and(Vec::is_empty),
    );
    c.check(
        "series: distributions",
        doc["distributions"]["overall"]
            .as_array()
            .is_some_and(Vec::is_empty),
    );
    let series = doc["series"].as_array().unwrap();
    c.check("series: three series", series.len() == 3);
    for s in series {
        let name = s["series"].as_str().unwrap_or("?");
        c.check(&format!("series {name}: readings"), s["readings"] == 0);
        c.null(&format!("series {name}: median"), &s["median"]);
    }
    c.null("series: isochronism", &doc["isochronism"]);
    c.null("series: rate_amplitude", &doc["rate_amplitude"]);
}
