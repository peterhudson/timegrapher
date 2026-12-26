//! `analyze`, `long`, `session` and `doctor` read a take for the escapement
//! its session file or its calibre gives (#2313, #3931): on a co-axial, no
//! drop beat error, the escapement named, and the same reading from each.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-coaxial-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(config: &Path, args: &[&str]) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", config)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A 21,600 bph watch at 420°, over the 380° gate at the default 52° on
/// both sides, as a co-axial's short unlock-to-drop time reads there.
fn take(tag: &str, session: Option<&str>) -> (PathBuf, PathBuf) {
    let d = dir(tag);
    let wav = d.join("watch.wav");
    let w = wav.to_str().unwrap();
    run(
        &d,
        &[
            "synth",
            w,
            "--duration",
            "40",
            "--bph",
            "21600",
            "--amplitude",
            "420",
        ],
    );
    if let Some(s) = session {
        let toml = format!("{s}\n[[recording]]\nfile = \"watch.wav\"\nposition = \"DU\"\n");
        std::fs::write(d.join("session.toml"), toml).unwrap();
    }
    (d, wav)
}

fn says_coaxial(doc: &Value) {
    assert_eq!(doc["escapement"], "co-axial", "{doc}");
    assert_eq!(doc["input"]["settings"]["escapement"], "co-axial");
    assert!(
        doc["overall"]["beat_error_ms"].is_null(),
        "{}",
        doc["overall"]
    );
    assert_eq!(doc["beat_error_source"], "unlock");
    assert!(doc["beat_error_unlock_ms"].is_number());
}

#[test]
fn analyze_reads_a_take_whose_session_file_says_co_axial_as_one() {
    let (d, wav) = take("file", Some("bph = 21600\nescapement = \"co-axial\""));
    says_coaxial(&json(&run(
        &d,
        &["analyze", wav.to_str().unwrap(), "--json"],
    )));
}

#[test]
fn analyze_reads_a_co_axial_calibre_as_one() {
    let (d, wav) = take("calibre", None);
    let w = wav.to_str().unwrap();
    says_coaxial(&json(&run(
        &d,
        &["analyze", w, "--calibre", "3861", "--json"],
    )));
    // A lever is read as before: the drop's beat error, no escapement.
    let lever = json(&run(
        &d,
        &[
            "analyze",
            w,
            "--calibre",
            "2824-2",
            "--bph",
            "21600",
            "--json",
        ],
    ));
    assert!(lever.get("escapement").is_none());
    assert!(lever["input"]["settings"].get("escapement").is_none());
    assert!(lever["overall"]["beat_error_ms"].is_number());
    assert_eq!(lever["beat_error_source"], "drop");
}

/// A custom calibre the user set to co-axial is read as one, as a table
/// row is (#2387), and `calibres NAME` says how; one left a Swiss lever
/// is read as a lever.
#[test]
fn analyze_reads_a_custom_co_axial_calibre_as_one() {
    let (d, wav) = take("custom", None);
    let custom = serde_json::json!({
        "schema": "timegrapher.user-calibres/1",
        "custom": [
            {"name": "Bench CA", "bph": 21600, "wheels": [],
             "escapement": {"kind": "co-axial", "source": "Added by you"}},
            {"name": "Bench SL", "bph": 21600, "wheels": []},
        ],
    });
    std::fs::write(d.join("calibres.json"), custom.to_string()).unwrap();
    let w = wav.to_str().unwrap();
    says_coaxial(&json(&run(
        &d,
        &["analyze", w, "--calibre", "Bench CA", "--json"],
    )));
    let lever = json(&run(&d, &["analyze", w, "--calibre", "Bench SL", "--json"]));
    assert!(lever.get("escapement").is_none());
    assert_eq!(lever["beat_error_source"], "drop");
    let shown = run(&d, &["calibres", "Bench CA"]);
    let text = String::from_utf8_lossy(&shown.stdout);
    let sentence = timegrapher_core::calibres::COAXIAL_SENTENCE;
    assert!(text.lines().any(|l| l == sentence), "{text}");
    let listed = json(&run(&d, &["calibres", "Bench CA", "--json"]));
    assert_eq!(listed["custom"][0]["escapement"]["kind"], "co-axial");
}

#[test]
fn long_reads_a_co_axial_take_as_one() {
    let (d, _) = take("long", Some("bph = 21600\nescapement = \"co-axial\""));
    let dir = d.to_str().unwrap();
    let out = d.join("out");
    let o = out.to_str().unwrap();
    let doc = json(&run(&d, &["long", dir, "--out", o, "--json"]));
    assert_eq!(doc["escapement"], "co-axial", "{doc}");
    assert!(doc["overall"]["rate_s_per_day"].is_number(), "{doc}");
    assert!(
        doc["overall"]["beat_error_ms"].is_null(),
        "{}",
        doc["overall"]
    );
    assert!(doc["beat_error_unlock_ms"].is_number(), "{doc}");
    // Each slice's drop beat error is empty in its table, its unlock's given.
    let slices = std::fs::read_to_string(out.join("slices.csv")).unwrap();
    let rows: Vec<Vec<&str>> = slices
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect())
        .collect();
    assert!(!rows.is_empty(), "{slices}");
    assert!(
        rows.iter().all(|r| r[3].is_empty() || r[3] == "-"),
        "{slices}"
    );
    assert!(rows.iter().any(|r| r[4].parse::<f64>().is_ok()), "{slices}");
    assert!(!doc.to_string().contains("beat_error_from_drop"), "{doc}");
    // The text names no drop figure.
    let text = String::from_utf8(run(&d, &["long", dir]).stdout).unwrap();
    let line = text
        .lines()
        .find(|l| l.starts_with("Beat error"))
        .expect(&text);
    assert!(line.contains("from the unlock"), "{line}");
    assert!(!line.contains("drop"), "{line}");
}

/// `long`'s text and report and `series`' text say once that a co-axial's
/// amplitude is an estimate, in core's sentence, and a lever's never (#4286).
#[test]
fn long_and_series_say_a_co_axial_amplitude_is_an_estimate() {
    let d = dir("estimate");
    let wav = d.join("watch.wav");
    let w = wav.to_str().unwrap();
    run(&d, &["synth", w, "--duration", "40", "--bph", "21600"]);
    let out = d.join("out");
    let text = |args: &[&str]| String::from_utf8(run(&d, args).stdout).unwrap();
    for (calibre, times) in [("3861", 1), ("2824-2", 0)] {
        let read = ["--calibre", calibre, "--bph", "21600"];
        let long = text(&[&["long", w, "--out", out.to_str().unwrap()], &read[..]].concat());
        let report = std::fs::read_to_string(out.join("report.html")).unwrap();
        let series = text(&[&["series", w], &read[..]].concat());
        for said in [long, report, series] {
            // Each gives an amplitude, so there is something to say it of.
            assert!(said.to_lowercase().contains("amplitude"), "{said}");
            let found = said.matches(timegrapher_core::measure::COAXIAL_ESTIMATE_LONG);
            assert_eq!(found.count(), times, "{calibre}: {said}");
        }
    }
}

/// `record` reads a co-axial calibre's take as one while it records and
/// in its check, as `session` reads the saved take (#2345): its live
/// readings and trend carry no drop beat error, and the check's beat
/// error is the one `session` gives.
#[test]
fn record_reads_a_co_axial_calibre_as_one() {
    let (d, wav) = take("record", None);
    let folder = d.join("session");
    let live = d.join("live.json");
    let out = run(
        &d,
        &[
            "record",
            folder.to_str().unwrap(),
            "--position",
            "DU",
            "--seconds",
            "14",
            "--calibre",
            "3861",
            &format!("--file={}", wav.display()),
            &format!("--live={}", live.display()),
            "--json",
        ],
    );
    let recorded = json(&out);
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&live).unwrap()).unwrap();
    assert_eq!(doc["done"], true, "{doc}");
    let reading = &doc["reading"];
    assert!(reading["beat_error_ms"].is_null(), "{reading}");
    assert_eq!(reading["beat_error_source"], "unlock", "{reading}");
    assert!(reading["beat_error_unlock_ms"].is_number(), "{reading}");
    let codes: Vec<&str> = reading["caveats"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["code"].as_str())
        .collect();
    assert!(codes.contains(&"coaxial_beat_error"), "{codes:?}");
    assert!(!codes.contains(&"beat_error_from_drop"), "{codes:?}");
    let sources = doc["trend"]["beat_error_source"].as_array().unwrap();
    assert!(
        sources.iter().any(|s| s == "unlock") && sources.iter().all(|s| s != "drop"),
        "{sources:?}"
    );
    // The check's beat error is the saved take's, as `session` reads it.
    let session = json(&run(&d, &["session", folder.to_str().unwrap(), "--json"]));
    let m = &session["readings"][0]["measurement"];
    assert_eq!(m["beat_error_source"], "unlock", "{m}");
    let checked = recorded["check"]["beat_error_ms"].as_f64();
    assert!(checked.is_some(), "{}", recorded["check"]);
    assert_eq!(checked, m["beat_error_unlock_ms"].as_f64(), "{m}");
}

/// A Power Reserve Test of a co-axial calibre reads its hours as one
/// (#2345): each hour's beat error is the unlock's, with its caveat.
#[test]
fn record_reads_a_co_axial_power_reserve_test_as_one() {
    let (d, wav) = take("reserve", None);
    let folder = d.join("session");
    run(
        &d,
        &[
            "record",
            folder.to_str().unwrap(),
            "--position",
            "DU",
            "--power-reserve",
            "--calibre",
            "3861",
            &format!("--file={}", wav.display()),
            "--json",
        ],
    );
    let text = std::fs::read_to_string(folder.join("power-reserve.json")).unwrap();
    let results: Value = serde_json::from_str(&text).unwrap();
    let hour = &results["hours"][0];
    assert_eq!(hour["beat_error_source"], "unlock", "{hour}");
    assert!(hour["beat_error_ms"].is_number(), "{hour}");
    assert!(
        hour["caveats"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["code"] == "coaxial_beat_error"),
        "{hour}"
    );
}

/// `session` says, in its printed notes, its text and CSV reports and its
/// page, that a co-axial's amplitude is an estimate, and beside the drop's
/// column why it is empty; a lever's says neither (Walter 303, #4226).
#[test]
fn session_says_a_co_axial_amplitude_is_an_estimate() {
    let estimate = "The amplitude is a co-axial escapement estimate (beta)";
    let no_drop = "the beat error is the unlock's alone. The drop's is not used";
    for (tag, escapement, n) in [("notes", "co-axial", 1), ("lever", "swiss lever", 0)] {
        let set = format!("bph = 21600\nlift = 38\nescapement = \"{escapement}\"");
        let (d, _) = take(tag, Some(&set));
        let to = d.join("out");
        let to = to.to_str().unwrap();
        let out = run(&d, &["session", d.to_str().unwrap(), "--out", to]);
        let printed = String::from_utf8_lossy(&out.stdout).into_owned();
        let file = |f: &str| std::fs::read_to_string(d.join("out").join(f)).unwrap();
        let count = |text: &str, what: &str| {
            let text = text.replace("&#39;", "'");
            let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
            flat.matches(what).count()
        };
        let (txt, csv) = (file("positions-report.txt"), file("positions-report.csv"));
        let html = file("report.html");
        for text in [&printed, &txt, &csv, &html] {
            assert_eq!(count(text, estimate), n, "{escapement}: {text}");
        }
        assert_eq!(count(&printed, no_drop), n, "{escapement}: {printed}");
        assert_eq!(count(&html, no_drop), n, "{escapement}: {html}");
    }
}

/// `doctor --file` gives the beat error `analyze` leads with (#3931): the
/// unlock's on a co-axial, whether its session file or its calibre says so
/// and whether the beat rate is given or not; the drop's on a Swiss lever
/// whose unlock is not found. Before, a co-axial got the drop's.
#[test]
fn doctor_gives_analyzes_beat_error() {
    for (tag, session, source) in [
        ("doctor-file", "escapement = \"co-axial\"", "unlock"),
        ("doctor-calibre", "calibre = \"Omega 3861\"", "unlock"),
        ("doctor-lever", "escapement = \"swiss lever\"", "drop"),
    ] {
        let (d, wav) = take(tag, Some(session));
        let w = wav.to_str().unwrap();
        for bph in [&["--bph", "21600"][..], &[]] {
            let analyzed = json(&run(&d, &[&["analyze", w, "--json"], bph].concat()));
            let checked = json(&run(
                &d,
                &[&["doctor", "--file", w, "--json"], bph].concat(),
            ));
            let at = format!("{tag} {bph:?}");
            let c = &checked["check"];
            assert_eq!(c["beat_error_source"], source, "{at}: {c}");
            let given = match source {
                "unlock" => &analyzed["beat_error_unlock_ms"],
                _ => &analyzed["overall"]["beat_error_ms"],
            };
            assert_eq!(
                c["beat_error_ms"].as_f64(),
                given.as_f64().map(f64::abs),
                "{at}"
            );
            assert!(c["beat_error_ms"].is_number(), "{at}: {c}");
            assert_eq!(c["rate_s_per_day"], analyzed["rate_s_per_day"], "{at}");
        }
    }
}

/// `doctor --file` gives the beat rate it used in its settings, as
/// `analyze` does, and says when a session file can't be read, so a
/// co-axial is not read as a lever unseen (Felix 89 on #3948).
#[test]
fn doctor_says_which_settings_it_read_with() {
    let (d, wav) = take("doctor-said", Some("bph = 21600"));
    let args = ["doctor", "--file", wav.to_str().unwrap(), "--json"];
    let read = run(&d, &args);
    assert_eq!(json(&read)["input"]["settings"]["bph"], 21600);
    let said = |o: &Output| String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(!said(&read).contains("session.toml"), "{}", said(&read));
    let bad = "bph = 999\n[[recording]]\nfile = \"watch.wav\"\nposition = \"DU\"\n";
    for text in [bad, "escapement = "] {
        std::fs::write(d.join("session.toml"), text).unwrap();
        let read = run(&d, &args);
        let (doc, err) = (json(&read), said(&read));
        assert!(doc["input"]["settings"]["bph"].is_null(), "{doc}");
        assert!(
            err.starts_with("note: read without the take's settings. ")
                && err.contains("session.toml"),
            "{err}"
        );
    }
}

/// `doctor --file` reads a take at its session file's beat rate and lift
/// angle, and a `--bph` given comes before the file's (#3931). At the
/// default 52° this watch's amplitude is over the gate and its beat error
/// is the drop's; at its own 36° it is the unlock's.
#[test]
fn doctor_reads_at_the_takes_beat_rate_and_lift() {
    let (d, wav) = take("doctor-lift", Some("bph = 28800\nlift = 36"));
    let w = wav.to_str().unwrap();
    let check = |bph: &[&str]| {
        let args = [&["doctor", "--file", w, "--json"], bph].concat();
        json(&run(&d, &args))["check"].clone()
    };
    assert_eq!(check(&[])["bph"], 28_800, "the take's");
    let given = check(&["--bph", "21600"]);
    assert_eq!(given["bph"], 21_600, "the one given");
    assert_eq!(given["beat_error_source"], "unlock", "{given}");
}

/// `record` keeps the escapement of a co-axial calibre of the user's own in
/// the take's `session.json` too, which a take cut off is opened from
/// (#4263); a table row's is left to the table.
#[test]
fn record_keeps_your_own_calibres_escapement_in_session_json() {
    let (d, wav) = take("record-kept", None);
    let custom = serde_json::json!({
        "schema": "timegrapher.user-calibres/1",
        "custom": [{"name": "Mine", "bph": 21600, "wheels": [],
                    "escapement": {"kind": "co-axial", "source": "Added by you"}}],
    });
    std::fs::write(d.join("calibres.json"), custom.to_string()).unwrap();
    for (calibre, kept) in [("Mine", Some("co-axial")), ("3861", None)] {
        let folder = d.join(calibre);
        let file = format!("--file={}", wav.display());
        let to = folder.to_str().unwrap();
        run(
            &d,
            &[
                "record",
                to,
                "--position",
                "DU",
                "--seconds",
                "14",
                "--calibre",
                calibre,
                &file,
            ],
        );
        let made = std::fs::read_dir(&folder).unwrap();
        let made = made.map(|e| e.unwrap().path()).find(|p| p.is_dir());
        let text = std::fs::read_to_string(made.unwrap().join("session.json")).unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(saved["escapement"].as_str(), kept, "{calibre}: {text}");
    }
}

/// A take `record` saves is read for the same escapement alone, from its
/// own folder, as in its session, with the user's calibres and without
/// them (#4497): set by the session's file with no calibre, by a calibre of
/// the user's own under a name the table has, or by the session's file over
/// that calibre's.
#[test]
fn a_recorded_take_read_alone_keeps_its_sessions_escapement() {
    let (d, wav) = take("record-alone", None);
    let custom = serde_json::json!({
        "schema": "timegrapher.user-calibres/1",
        "custom": [
            {"name": "Seiko 7S26", "bph": 21600, "wheels": [],
             "escapement": {"kind": "co-axial", "source": "Added by you"}},
            {"name": "Omega 3861", "bph": 21600, "wheels": []},
        ],
    });
    let catalogue = d.join("calibres.json");
    let set = |x| Some(format!("bph = 21600\nescapement = \"{x}\"\n"));
    let cases = [
        ("explicit", set("co-axial"), None, true),
        ("co-axial", None, Some("Seiko 7S26"), true),
        ("lever", None, Some("Omega 3861"), false),
        ("over", set("swiss lever"), Some("Seiko 7S26"), false),
    ];
    for (case, session, calibre, co_axial) in cases {
        std::fs::write(&catalogue, custom.to_string()).unwrap();
        let folder = d.join(case);
        std::fs::create_dir_all(&folder).unwrap();
        if let Some(s) = session {
            std::fs::write(folder.join("session.toml"), s).unwrap();
        }
        let file = format!("--file={}", wav.display());
        let to = folder.to_str().unwrap();
        let mut args = vec!["record", to, "--position", "DU", "--seconds", "14", &file];
        args.extend(calibre.iter().flat_map(|c| ["--calibre", c]));
        run(&d, &args);
        let made = std::fs::read_dir(&folder).unwrap();
        let made = made.map(|e| e.unwrap().path()).find(|p| p.is_dir());
        let own = made.unwrap();
        for with in ["with the user's calibres", "without them"] {
            for read in [&folder, &own] {
                let doc = json(&run(&d, &["session", read.to_str().unwrap(), "--json"]));
                let m = &doc["readings"][0]["measurement"];
                let source = &m["beat_error_source"];
                assert_eq!(source == "unlock", co_axial, "{case} {with} {read:?}: {m}");
            }
            let _ = std::fs::remove_file(&catalogue);
        }
        let text = std::fs::read_to_string(own.join("session.json")).unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        let kept = ["swiss lever", "co-axial"][usize::from(co_axial)];
        assert_eq!(saved["escapement"], kept, "{case}");
    }
}
