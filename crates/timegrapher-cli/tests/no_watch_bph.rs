//! Ike 78 for #2566 and #2738 (Norm 148's ruling): where no watch is
//! heard, every surface that gives a beat rate and a beat count follows
//! `measure::watch_beats`. The beat rate is the one set, or null with none
//! set, and the beats of a watch count 0. The fixture is the stand's
//! noise with no watch in it, so the expected values come from how it was
//! made: no rate is heard and no beat of a watch is found.

use serde_json::Value;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Two minutes of the stand's noise at 48 kHz with no watch, as core's
/// edge takes make it.
fn noise(path: &Path) {
    let audio = timegrapher_core::audio::Audio {
        samples: timegrapher_core::edge_takes::silence(120.0, 1),
        sample_rate: 48_000,
    };
    timegrapher_core::audio::write_wav(path, &audio).unwrap();
}

/// `timegrapher ARGS` with its own settings folder; its standard output.
fn tg(config: &Path, args: &[&OsStr]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .env("TIMEGRAPHER_CONFIG_DIR", config)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn json(config: &Path, args: &[&OsStr]) -> Value {
    serde_json::from_str(&tg(config, args)).unwrap()
}

/// The CSV rows under the header of the file at `path`.
fn rows(path: &Path) -> usize {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .skip(1)
        .count()
}

/// The beat rate each case sets, and what every surface should give.
fn want(set: Option<u32>) -> Value {
    set.map_or(Value::Null, Value::from)
}

/// The `--bph` arguments for a case.
fn bph_args(set: Option<u32>) -> Vec<String> {
    set.map(|b| vec!["--bph".to_string(), b.to_string()])
        .unwrap_or_default()
}

#[derive(Clone, Copy)]
struct Case<'a> {
    config: &'a Path,
    dir: &'a Path,
    wav: &'a Path,
    take: &'a Path,
    set: Option<u32>,
}

impl Case<'_> {
    fn args<'b>(&'b self, head: &[&'b OsStr], extra: &'b [String]) -> Vec<&'b OsStr> {
        let mut a = head.to_vec();
        a.extend(extra.iter().map(OsStr::new));
        a
    }

    fn at(&self) -> String {
        format!("set {:?}", self.set)
    }
}

fn session(c: &Case) {
    let out = c.dir.join(format!("session-{:?}", c.set));
    let extra = bph_args(c.set);
    let doc = json(
        c.config,
        &c.args(
            &[
                "session".as_ref(),
                c.take.as_os_str(),
                "--json".as_ref(),
                "--out".as_ref(),
                out.as_os_str(),
            ],
            &extra,
        ),
    );
    let r = &doc["readings"][0];
    assert_eq!(r["measurement"]["watch_heard"], false, "{}", c.at());
    assert_eq!(r["bph"], want(c.set), "session reading bph, {}", c.at());
    assert_eq!(doc["bph"], want(c.set), "session bph, {}", c.at());
    assert_eq!(doc["schema"], "timegrapher.session/5");
    assert_eq!(r["measurement"]["beats"], 0, "session beats, {}", c.at());
    assert_eq!(
        r["measurement"]["clean_fraction"],
        0.0,
        "session clean, {}",
        c.at()
    );
    // readings.csv: no beats of a watch, none clean.
    let csv = std::fs::read_to_string(out.join("readings.csv")).unwrap();
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let row: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |k: &str| row[head.iter().position(|h| *h == k).unwrap()];
    assert_eq!(at("beats"), "0", "readings.csv beats, {}", c.at());
    assert_eq!(
        at("clean_fraction"),
        "0.000",
        "readings.csv clean, {}",
        c.at()
    );
}

fn long(c: &Case) {
    let out = c.dir.join(format!("long-{:?}", c.set));
    let extra = bph_args(c.set);
    let doc = json(
        c.config,
        &c.args(
            &[
                "long".as_ref(),
                c.wav.as_os_str(),
                "--json".as_ref(),
                "--out".as_ref(),
                out.as_os_str(),
            ],
            &extra,
        ),
    );
    assert_eq!(doc["schema"], "timegrapher.long/2");
    assert_eq!(doc["bph"], want(c.set), "long bph, {}", c.at());
    assert_eq!(doc["beats_found"], 0, "long beats_found, {}", c.at());
    assert_eq!(doc["clean_fraction"], 0.0, "long clean, {}", c.at());
    let summary: Value =
        serde_json::from_slice(&std::fs::read(out.join("summary.json")).unwrap()).unwrap();
    assert_eq!(summary["bph"], want(c.set), "summary.json bph, {}", c.at());
    assert_eq!(summary["beats_found"], 0, "summary.json beats, {}", c.at());
    assert_eq!(
        summary["clean_fraction"],
        0.0,
        "summary.json clean, {}",
        c.at()
    );
    assert_eq!(rows(&out.join("beats.csv")), 0, "beats.csv, {}", c.at());
    // The HTML report's Recording row names the rate set, or none.
    let html = std::fs::read_to_string(out.join("report.html")).unwrap();
    let row = html
        .split("<tr><th>Recording</th><td>")
        .nth(1)
        .and_then(|r| r.split("</td>").next())
        .unwrap_or_else(|| panic!("no Recording row in report.html, {}", c.at()));
    let named = c.set.map(|b| format!(", {b} bph"));
    assert_eq!(row.contains("bph"), c.set.is_some(), "{row}");
    if let Some(n) = named {
        assert!(row.contains(&n), "{row}");
    }
    assert!(row.contains(", 0 beats (0.0% clean)"), "{row}");
    let text = tg(
        c.config,
        &c.args(&["long".as_ref(), c.wav.as_os_str()], &extra),
    );
    let line = text.lines().find(|l| l.starts_with("Recording")).unwrap();
    assert_eq!(line.contains("bph"), c.set.is_some(), "{line}");
    assert!(line.contains(" 0 beats (0.0% clean)"), "{line}");
}

fn series(c: &Case) {
    let extra = bph_args(c.set);
    let doc = json(
        c.config,
        &c.args(
            &["series".as_ref(), c.wav.as_os_str(), "--json".as_ref()],
            &extra,
        ),
    );
    assert_eq!(doc["schema"], "timegrapher.series/5");
    assert_eq!(doc["bph"], want(c.set), "series bph, {}", c.at());
    let text = tg(
        c.config,
        &c.args(&["series".as_ref(), c.wav.as_os_str()], &extra),
    );
    let line = text.lines().find(|l| l.starts_with("Recording")).unwrap();
    assert_eq!(line.contains("bph"), c.set.is_some(), "{line}");
}

fn profile(c: &Case) {
    let extra = bph_args(c.set);
    let doc = json(
        c.config,
        &c.args(
            &["profile".as_ref(), c.wav.as_os_str(), "--json".as_ref()],
            &extra,
        ),
    );
    assert_eq!(
        doc["input"]["settings"]["bph"],
        want(c.set),
        "profile bph, {}",
        c.at()
    );
    // No Tick or Tock of noise peaks (#2944): the noise had 197 on main.
    assert!(
        doc["a"].is_null() && doc["b"].is_null(),
        "{}: {doc}",
        c.at()
    );
    let text = tg(
        c.config,
        &c.args(&["profile".as_ref(), c.wav.as_os_str()], &extra),
    );
    let line = text.lines().find(|l| l.starts_with("Stretch")).unwrap();
    assert_eq!(line.contains("bph"), c.set.is_some(), "{line}");
    assert!(
        !text.contains("Tick") && !text.contains("Tock"),
        "{}:\n{text}",
        c.at()
    );
    assert!(
        text.contains("No regular beat found"),
        "{}:\n{text}",
        c.at()
    );
}

fn record(c: &Case) {
    let folder = c.dir.join(format!("record-{:?}", c.set));
    let mut extra = bph_args(c.set);
    extra.extend(["--seconds", "60", "--position", "DU"].map(String::from));
    let doc = json(
        c.config,
        &c.args(
            &[
                "record".as_ref(),
                folder.as_os_str(),
                "--file".as_ref(),
                c.wav.as_os_str(),
                "--json".as_ref(),
            ],
            &extra,
        ),
    );
    assert_eq!(doc["schema"], "timegrapher.record/3");
    let check = &doc["check"];
    assert_eq!(check["watch_heard"], false, "{}", c.at());
    assert_eq!(check["bph"], want(c.set), "record bph, {}", c.at());
    assert_eq!(check["beats_found"], 0, "record beats, {}", c.at());
    // No beats are counted, so none are expected, whatever the rate set
    // (Norm 148 on #2943).
    assert!(check["beats_expected"].is_null(), "{}: {check}", c.at());
}

/// Each surface on the noise, with no rate set (null, 0 beats) and with
/// 28,800 set (28,800, 0 beats). Main only (Norm 263 on #3215).
#[test]
fn no_watch_gives_the_rate_set_or_none_and_no_beats_on_every_surface_on_main() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-no-watch-bph-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    let config = dir.0.join("config");
    let take = dir.0.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let wav = take.join("DU.wav");
    noise(&wav);
    std::thread::scope(|s| {
        for set in [None, Some(28_800)] {
            let c = Case {
                config: &config,
                dir: &dir.0,
                wav: &wav,
                take: &take,
                set,
            };
            let surfaces: [fn(&Case); 5] = [session, long, series, profile, record];
            let runs: Vec<_> = surfaces
                .into_iter()
                .map(|f| s.spawn(move || f(&c)))
                .collect();
            for r in runs {
                r.join().unwrap();
            }
        }
    });
}

/// `long` on a take under the 10 s its verdict waits for (#2333, Norm
/// 148 on #2943): no beats of a watch yet, none clean, and no rate,
/// amplitude or beat error. The beat rate is the one set, else the one
/// listening locked at: an 8 s synthetic watch at 28,800 bph gives
/// 28,800 on Auto and set, and 8 s of stand noise gives none on Auto.
#[test]
fn long_under_ten_seconds_gives_no_figures_and_no_beats() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-long-short-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let config = dir.0.join("config");
    let watch = dir.0.join("watch.wav");
    tg(
        &config,
        &[
            "synth".as_ref(),
            watch.as_os_str(),
            "--duration".as_ref(),
            "8".as_ref(),
        ],
    );
    let hiss = dir.0.join("hiss.wav");
    timegrapher_core::audio::write_wav(
        &hiss,
        &timegrapher_core::audio::Audio {
            samples: timegrapher_core::edge_takes::silence(8.0, 1),
            sample_rate: 48_000,
        },
    )
    .unwrap();
    for (wav, set, bph) in [
        (&watch, None, Some(28_800)),
        (&watch, Some(28_800), Some(28_800)),
        (&hiss, None, None),
    ] {
        let at = format!("{} set {set:?}", wav.display());
        let extra = bph_args(set);
        let out = dir.0.join(format!("long-{}-{set:?}", bph.is_some()));
        let mut args: Vec<&OsStr> = vec!["long".as_ref(), wav.as_os_str(), "--json".as_ref()];
        args.extend(extra.iter().map(OsStr::new));
        let mut with_out = args.clone();
        with_out.extend(["--out".as_ref(), out.as_os_str()]);
        let doc = json(&config, &with_out);
        assert_eq!(rows(&out.join("beats.csv")), 0, "beats.csv, {at}");
        assert_eq!(doc["bph"], want(bph), "bph, {at}");
        assert_eq!(doc["beats_found"], 0, "beats, {at}");
        assert_eq!(doc["clean_fraction"], 0.0, "clean, {at}");
        assert!(
            doc["overall"]["rate_s_per_day"].is_null(),
            "rate, {at}: {}",
            doc["overall"]
        );
        for key in [
            "amplitude_deg",
            "beat_error_unlock_ms",
            "rate_p05",
            "rate_p95",
        ] {
            assert!(doc[key].is_null(), "{key}, {at}");
        }
        args.retain(|a| *a != OsStr::new("--json"));
        let text = tg(&config, &args);
        assert!(!text.contains("s/d"), "{at}:\n{text}");
        // What the Rate line says instead: no readings, and for the watch
        // why (its beats span under the 10 s a verdict needs).
        assert!(
            text.contains(timegrapher_core::session::NO_READINGS),
            "{at}:\n{text}"
        );
        if bph.is_some() {
            assert!(
                text.contains("under the 10 s needed to judge"),
                "{at}:\n{text}"
            );
        }

        profile_short(&config, wav, &extra, &at);
        analyze_short(&config, wav, &extra, bph, &at);

        // The record check of the same sound: the rate as the session of
        // the take gives it, and no beats of a watch.
        let folder = dir.0.join(format!("record-{}-{set:?}", bph.is_some()));
        let mut rec: Vec<&OsStr> = vec![
            "record".as_ref(),
            folder.as_os_str(),
            "--file".as_ref(),
            wav.as_os_str(),
            "--json".as_ref(),
            "--seconds".as_ref(),
            "8".as_ref(),
            "--position".as_ref(),
            "DU".as_ref(),
        ];
        rec.extend(extra.iter().map(OsStr::new));
        let check = &json(&config, &rec)["check"];
        assert_eq!(check["bph"], want(bph), "record bph, {at}");
        assert_eq!(check["beats_found"], 0, "record beats, {at}");
        assert!(check["beats_expected"].is_null(), "{at}: {check}");
        // Its text names no beats: "0 of N" would read as all missed.
        rec.retain(|a| *a != OsStr::new("--json"));
        let folder2 = dir.0.join(format!("record-text-{}-{set:?}", bph.is_some()));
        rec[1] = folder2.as_os_str();
        let text = tg(&config, &rec);
        assert!(!text.contains("expected"), "{at}:\n{text}");
    }
}

/// Where the beats are counted, the record check gives the beats expected
/// over the stretch it read, at the rate given, and its text says them
/// (Vernon 192 on #2943): a 30 s synthetic watch at 28,800 bph.
#[test]
fn a_watch_heard_gives_the_beats_expected_over_the_stretch_read() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-record-expected-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let config = dir.0.join("config");
    let watch = dir.0.join("watch.wav");
    tg(
        &config,
        &[
            "synth".as_ref(),
            watch.as_os_str(),
            "--duration".as_ref(),
            "30".as_ref(),
        ],
    );
    let folder = dir.0.join("record");
    let mut rec: Vec<&OsStr> = vec![
        "record".as_ref(),
        folder.as_os_str(),
        "--file".as_ref(),
        watch.as_os_str(),
        "--json".as_ref(),
        "--seconds".as_ref(),
        "30".as_ref(),
        "--position".as_ref(),
        "DU".as_ref(),
    ];
    let check = json(&config, &rec)["check"].clone();
    assert_eq!(check["watch_heard"], true, "{check}");
    assert_eq!(check["bph"], 28_800, "{check}");
    let span = check["to_s"].as_f64().unwrap() - check["from_s"].as_f64().unwrap();
    assert!(span >= 10.0, "{check}");
    let expected = (span * 28_800.0 / 3600.0).round() as u64;
    assert_eq!(check["beats_expected"], expected, "{check}");
    assert!(check["beats_found"].as_u64().unwrap() > 0, "{check}");
    rec.retain(|a| *a != OsStr::new("--json"));
    let folder2 = dir.0.join("record-text");
    rec[1] = folder2.as_os_str();
    let text = tg(&config, &rec);
    assert!(text.contains(&format!("of {expected} expected")), "{text}");
}

/// `profile` on a take under 10 s: no Tick or Tock, as no watch is heard
/// yet, and its text says why, as `analyze` does (#2944).
fn profile_short(config: &Path, wav: &Path, extra: &[String], at: &str) {
    // No Tick or Tock either: no watch is heard yet (#2944).
    let mut prof: Vec<&OsStr> = vec!["profile".as_ref(), wav.as_os_str(), "--json".as_ref()];
    prof.extend(extra.iter().map(OsStr::new));
    let p = json(config, &prof);
    assert!(p["a"].is_null() && p["b"].is_null(), "profile, {at}: {p}");
    // Its text says why, as `analyze` does: no verdict yet under 10 s.
    prof.retain(|a| *a != OsStr::new("--json"));
    let text = tg(config, &prof);
    assert!(
        text.contains("Beat regularity not assessed"),
        "profile, {at}:\n{text}"
    );
    assert!(
        !text.contains("Tick") && !text.contains("Tock"),
        "profile, {at}:\n{text}"
    );
}

/// `analyze` on a take under 10 s gives one answer in its text and its
/// JSON, as a session reading of the same sound does (#2949): the rate
/// set, else the one listening locked at, else none, and no beats of a
/// watch yet, with no share of those expected.
fn analyze_short(config: &Path, wav: &Path, extra: &[String], bph: Option<u32>, at: &str) {
    let mut args: Vec<&OsStr> = vec!["analyze".as_ref(), wav.as_os_str(), "--json".as_ref()];
    args.extend(extra.iter().map(OsStr::new));
    let doc = json(config, &args);
    assert_eq!(doc["bph"], want(bph), "analyze bph, {at}");
    assert_eq!(doc["beats_found"], 0, "analyze beats, {at}");
    // None counted yet is no beats missing (Norm 159 on #3008).
    assert_eq!(doc["doubts"]["beats_missing"], false, "{at}: {doc}");
    let codes: Vec<_> = doc["caveats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["code"])
        .collect();
    assert!(
        !codes.contains(&&serde_json::json!("beats_missing")),
        "{at}: {codes:?}"
    );
    args.retain(|a| *a != OsStr::new("--json"));
    let text = tg(config, &args);
    // The whole line: the rate given, else Auto, and that counting waits
    // (Hugh 137 on #3008).
    let rate = bph.map_or_else(|| "Auto".to_string(), |b| format!("{b} bph"));
    let line = text.lines().find(|l| l.starts_with("Beat rate")).unwrap();
    assert_eq!(
        line,
        format!("Beat rate    {rate}, beats not counted under 10 s of sound"),
        "{at}"
    );
    for words in ["expected", "s of beats", "beats found"] {
        assert!(!text.contains(words), "analyze, {at}: {words}\n{text}");
    }
    // The Rate line names no beats: none span anything in noise (#3837).
    let line = text.lines().find(|l| l.starts_with("Rate")).unwrap();
    assert_eq!(
        line,
        format!(
            "Rate         {}",
            timegrapher_core::session::no_readings_yet()
        ),
        "{at}"
    );
}

/// A session of 8 s of noise names no beats: its text report and `long`
/// say the sound is too short, and its JSON finds none missing (#3837).
#[test]
fn a_session_of_short_noise_names_no_beats() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-session-hiss-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    let takes = dir.0.join("takes");
    std::fs::create_dir_all(&takes).unwrap();
    let config = dir.0.join("config");
    let wav = takes.join("DU.wav");
    timegrapher_core::audio::write_wav(
        &wav,
        &timegrapher_core::audio::Audio {
            samples: timegrapher_core::edge_takes::silence(8.0, 1),
            sample_rate: 48_000,
        },
    )
    .unwrap();
    let out = dir.0.join("out");
    let args: [&OsStr; 7] = [
        "session".as_ref(),
        takes.as_os_str(),
        "--settle".as_ref(),
        "0".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
        "--json".as_ref(),
    ];
    let doc = json(&config, &args);
    let m = &doc["readings"][0]["measurement"];
    // What MCP reads the wait from.
    assert_eq!((&m["watch_heard"], &m["beats"]), (&true.into(), &0.into()));
    let caveats = m["caveats"].to_string();
    assert!(caveats.contains("short_span"), "{caveats}");
    assert!(!caveats.contains("beats_missing"), "{caveats}");
    tg(&config, &args[..6]);
    let report = std::fs::read_to_string(out.join("positions-report.txt")).unwrap();
    let said = report.split_whitespace().collect::<Vec<_>>().join(" ");
    let why = timegrapher_core::measure::waiting_text();
    assert!(said.contains(&format!("Dial Up (DU): {why}")), "{report}");
    assert!(!said.contains("s of beats"), "{report}");
    let long = tg(&config, &["long".as_ref(), wav.as_os_str()]);
    assert!(long.contains(&why), "{long}");
    assert!(!long.contains("beats span"), "{long}");
}

/// A watch heard over 10 s or more keeps its count and its share on
/// `analyze`'s Beat rate line (Hugh 137 on #3008): 15 s of a synthetic
/// 28,800 bph watch holds 15 × 28,800 / 3,600 = 120 beats.
#[test]
fn analyze_counts_the_beats_of_a_watch_heard() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-analyze-15-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let config = dir.0.join("config");
    let watch = dir.0.join("watch.wav");
    tg(
        &config,
        &[
            "synth".as_ref(),
            watch.as_os_str(),
            "--duration".as_ref(),
            "15".as_ref(),
        ],
    );
    let text = tg(&config, &["analyze".as_ref(), watch.as_os_str()]);
    let line = text.lines().find(|l| l.starts_with("Beat rate")).unwrap();
    let rest = line
        .strip_prefix("Beat rate    28800 bph, ")
        .unwrap_or_else(|| panic!("{line}"));
    let (count, share) = rest
        .split_once(" beats found (")
        .unwrap_or_else(|| panic!("{line}"));
    let count: usize = count.parse().unwrap();
    assert!(count.abs_diff(120) <= 1, "{line}");
    assert!(share.ends_with("% of those expected)"), "{line}");
}
