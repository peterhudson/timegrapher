//! `timegrapher session` writes the plain-text Positions Test and Dynamic
//! Poise reports (core `text_report`, #1508, #1509) beside report.html,
//! and gives them in its JSON as `text_reports`.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use timegrapher_core::synth::{generate, SynthConfig};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-text-reports-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 40 s of a steady watch at `rate` s/d and `amplitude` degrees.
fn watch_wav(path: &Path, rate: f64, amplitude: f64, seed: u64) {
    watch_wav_for(path, 40.0, rate, amplitude, seed);
}

/// [`watch_wav`] for `duration_s`.
fn watch_wav_for(path: &Path, duration_s: f64, rate: f64, amplitude: f64, seed: u64) {
    let audio = generate(
        &SynthConfig {
            duration_s,
            rate_s_per_day: rate,
            beat_error_ms: 0.4,
            seed,
            ..Default::default()
        },
        move |_| amplitude,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(path, &audio).unwrap();
}

fn session(dir: &Path, toml: &str) -> Value {
    session_with(dir, toml, &[])
}

/// [`session`] with `more` arguments after `--json`.
fn session_with(dir: &Path, toml: &str, more: &[&str]) -> Value {
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(["session", dir.to_str().unwrap(), "--json"])
        .args(more)
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn report<'a>(doc: &'a Value, file: &str) -> Option<&'a str> {
    doc["text_reports"]
        .as_array()?
        .iter()
        .find(|r| r["file"] == file)
        .and_then(|r| r["text"].as_str())
}

/// The CSV of `file` in the JSON's `csv_reports` (#2851), after checking
/// the file `session` wrote beside the text report is the same text after
/// a byte-order mark.
fn csv_report<'a>(dir: &Path, doc: &'a Value, file: &str) -> Option<&'a str> {
    let text = doc["csv_reports"]
        .as_array()?
        .iter()
        .find(|r| r["file"] == file)
        .and_then(|r| r["text"].as_str())?;
    let on_disk = std::fs::read(dir.join("session_report").join(file)).unwrap();
    assert_eq!(
        &on_disk[..3],
        [0xEF, 0xBB, 0xBF],
        "{file}: a byte-order mark"
    );
    assert_eq!(&on_disk[3..], text.as_bytes(), "{file}");
    Some(text)
}

fn entry(file: &str, position: &str, wind_h: f64) -> String {
    format!(
        "[[recording]]\nfile = \"{file}\"\nposition = \"{position}\"\nsettle_s = 5\nwind_h = {wind_h}\n\n"
    )
}

/// The largest beat error and its position, the session's own (#2364),
/// in the positions report `text`, in `session`'s text output and in
/// report.html's characteristic values.
fn largest_beat_error_is_the_sessions_own(dir: &Path, doc: &Value, text: &str) {
    // The largest beat error and its position, the session's own (#2364).
    let max = &doc["report"]["states"][0]["beat_error_max"];
    let ms = max["beat_error_ms"].as_f64().expect("a largest beat error");
    let code = match max["position"].as_str().unwrap() {
        "CH" => "DU",
        "CB" => "DD",
        c => c,
    };
    let line = text
        .lines()
        .find(|l| l.starts_with("Largest beat error"))
        .unwrap_or_else(|| panic!("{text}"));
    let shown = timegrapher_core::figure_text::fixed_text(ms, 2);
    assert!(
        line.contains(&format!("{shown} ms in ")),
        "{shown} in {line}"
    );
    assert!(line.contains(&format!("{code})")), "{code} in {line}");
    // The same figure and position in `session`'s text output and in
    // report.html's characteristic values (#2364).
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(["session", dir.to_str().unwrap()])
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let printed = String::from_utf8_lossy(&out.stdout);
    let state = printed
        .lines()
        .find(|l| l.contains("; largest beat error "))
        .unwrap_or_else(|| panic!("{printed}"));
    let said = state.split("; largest beat error ").nth(1).unwrap();
    assert!(
        said.starts_with(&format!("{shown} ms in ")),
        "{shown} in {said}"
    );
    assert!(said.contains(&format!("{code})")), "{code} in {said}");
    let html = std::fs::read_to_string(dir.join("session_report/report.html")).unwrap();
    let row = html
        .split("<tr><th>Largest beat error</th>")
        .nth(1)
        .and_then(|r| r.split("</tr>").next())
        .unwrap_or_else(|| panic!("no Largest beat error row"));
    assert!(
        row.contains(&format!(">{shown} ms in ")),
        "{shown} in {row}"
    );
    assert!(row.contains(&format!("{code})")), "{code} in {row}");
}

/// A six-position session gives the Positions Test report alone: its
/// figures are the session's own, in the pane's order, and the file
/// beside report.html holds the same text as the JSON.
#[test]
fn a_positions_session_writes_its_positions_report() {
    let dir = scratch("positions").join("2026-11-13 19.17");
    std::fs::create_dir_all(&dir).unwrap();
    let mut toml =
        String::from("watch = \"Test Watch\"\nbph = 28800\nlift = 52\nlift_known = true\n\n");
    // Listed out of the pane's order, to show the report puts them in it.
    for (i, (pos, rate)) in [
        ("CR", -8.0),
        ("DU", 6.0),
        ("CU", -4.0),
        ("DD", 4.0),
        ("CL", 0.0),
        ("CD", 2.0),
    ]
    .iter()
    .enumerate()
    {
        let f = format!("{pos}.wav");
        watch_wav(&dir.join(&f), *rate, 270.0, i as u64 + 1);
        toml += &entry(&f, pos, 0.0);
    }
    let doc = session(&dir, &toml);
    let text = report(&doc, "positions-report.txt").expect("a positions report");
    assert!(report(&doc, "poise-report.txt").is_none());
    let on_disk = std::fs::read_to_string(dir.join("session_report/positions-report.txt")).unwrap();
    assert_eq!(on_disk, text);

    assert!(text.starts_with("Positions Test\n\n"), "{text}");
    assert!(text.contains("Watch       Test Watch\n"), "{text}");
    assert!(text.contains("Date        2026-11-13 19:17\n"), "{text}");
    assert!(text.contains("Lift Angle  52°\n"), "{text}");
    // The rows in the pane's order, each figure the session's own.
    let order = [
        "Dial Up (DU)",
        "Dial Down (DD)",
        "Crown Down (CD, 9H)",
        "Crown Left (CL, 6H)",
        "Crown Up (CU, 3H)",
        "Crown Right (CR, 12H)",
    ];
    let at: Vec<usize> = order.iter().map(|p| text.find(p).expect(p)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{text}");
    let x = doc["report"]["states"][0]["x"].as_f64().unwrap();
    let average = timegrapher_core::figure_text::signed_text(x, 1);
    let line = text.lines().find(|l| l.starts_with("Average")).unwrap();
    assert!(line.contains(&average), "{line} vs {average}");
    for r in doc["readings"].as_array().unwrap() {
        let rate = r["measurement"]["rate_s_per_day"].as_f64().unwrap();
        let code = match r["position"].as_str().unwrap() {
            "CH" => "DU",
            "CB" => "DD",
            c => c,
        };
        let row = text
            .lines()
            .find(|l| l.contains(&format!("{code})")))
            .unwrap_or_else(|| panic!("{code} in {text}"));
        let shown = timegrapher_core::figure_text::signed_text(rate, 1);
        assert!(row.contains(&shown), "{shown} in {row}");
    }
    assert!(text.contains("Vertical less horizontal rate"), "{text}");
    largest_beat_error_is_the_sessions_own(&dir, &doc, text);
    assert!(!text.contains("Against the Full-Wind Test"), "{text}");
    assert!(text
        .lines()
        .all(|l| l.chars().count() <= 72 || l.starts_with('-')));
    positions_csv_is_the_sessions_own(&dir, &doc, &order);
}

/// `text`'s lines joined, as the text report wraps them.
fn unwrapped(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A position left out of the readings is named with why in both files, in
/// the words of the JSON's `left_out` (#4514): with two states of wind, in
/// which one, and not where the position has another reading in it. A
/// Dynamic Poise report names its own too.
#[test]
fn a_position_left_out_is_named_in_the_text_and_csv() {
    let dir = scratch("left-out");
    watch_wav(&dir.join("long.wav"), 4.0, 270.0, 1);
    watch_wav_for(&dir.join("short.wav"), 12.0, 4.0, 270.0, 2);
    let head = "bph = 28800\nlift = 52\nlift_known = true\n\n";
    let files = |doc: &Value, name: &str| -> [String; 2] {
        let csv = csv_report(&dir, doc, &format!("{name}.csv")).expect("a CSV");
        [
            unwrapped(report(doc, &format!("{name}.txt")).expect("a report")),
            csv.to_string(),
        ]
    };
    let why = "7 s measured after settling, 10 s needed";
    let one = format!(
        "{head}{}{}{}{}",
        entry("long.wav", "DU", 0.0),
        entry("long.wav", "DD", 0.0),
        entry("short.wav", "DD", 0.0),
        entry("short.wav", "CD", 0.0),
    );
    let doc = session(&dir, &one);
    assert_eq!(doc["left_out"][1]["why"], why);
    let left_out = doc["left_out"].as_array().unwrap();
    assert!(left_out.iter().all(|l| l.get("wind_h").is_none()), "{doc}");
    for file in files(&doc, "positions-report") {
        let line = format!("Crown Down (CD, 9H): {why}");
        assert_eq!(file.matches(&line).count(), 1, "{file}");
        assert_eq!(file.matches(why).count(), 1, "{file}");
    }
    let named = session_with(&dir, &one, &["--position-names", "hour-down"]);
    for file in files(&named, "positions-report") {
        assert!(file.contains(&format!("3 Down: {why}")), "{file}");
    }

    let two = format!(
        "{head}{}{}{}{}",
        entry("long.wav", "DU", 0.0),
        entry("short.wav", "CD", 0.0),
        entry("long.wav", "CD", 24.0),
        entry("short.wav", "DU", 24.0),
    );
    for file in files(&session(&dir, &two), "positions-report") {
        for at in [
            "Crown Down (CD, 9H), at full wind",
            "Dial Up (DU), 24 h after winding",
        ] {
            assert!(file.contains(&format!("{at}: {why}")), "{at}: {file}");
        }
    }

    // Not Dial Up, which a Dynamic Poise Test is not of.
    let poise = format!(
        "{head}{}{}{}",
        entry("long.wav", "7H30", 0.0),
        entry("short.wav", "CD", 0.0),
        entry("short.wav", "DU", 0.0),
    );
    for file in files(&session(&dir, &poise), "poise-report") {
        assert!(file.contains(&format!("(CD, 9H): {why}")), "{file}");
        assert_eq!(file.matches(why).count(), 1, "{file}");
    }

    // 8 s, then 9 s: read, with no run for a rate.
    let pieces = entry("long.wav", "CD", 0.0).replace(
        "settle_s = 5",
        "settle_s = 0\nend_s = 25.0\nmasked = [[8.0, 16.0]]",
    );
    let doc = session(&dir, &one.replace(&entry("short.wav", "CD", 0.0), &pieces));
    for file in files(&doc, "positions-report") {
        let line = "(CD, 9H): beats were heard, but no run of them lasted 10 s without a mask \
                    or a break";
        assert_eq!(file.matches(line).count(), 1, "{file}");
    }
}

/// The Positions Test's CSV beside its text report (#2851): the watch
/// and how it was read, the rows in the pane's order, each rate and its
/// standard error the reading's own at the table's place, the Average the
/// session's, and no Dynamic Poise CSV.
fn positions_csv_is_the_sessions_own(dir: &Path, doc: &Value, order: &[&str]) {
    use timegrapher_core::figure_text::{fixed_text, pm_text};
    let csv = csv_report(dir, doc, "positions-report.csv").expect("a positions CSV");
    assert!(csv_report(dir, doc, "poise-report.csv").is_none());
    assert!(
        csv.starts_with(
            "Watch,Test Watch\nCalibre,\nBeat Rate (bph),28800\nLift Angle (°),52\n\n\
             Position,Rate (s/d),Rate Standard Error (s/d),From Average (s/d),Amplitude (°),\
             Amplitude Standard Error (°),Beat Error (ms),Beat Error Standard Error (ms)\n"
        ),
        "{csv}"
    );
    let at: Vec<usize> = order.iter().map(|p| csv.find(p).expect(p)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{csv}");
    let x = doc["report"]["states"][0]["x"].as_f64().unwrap();
    assert!(
        csv.contains(&format!("\nAverage,{},,,", fixed_text(x, 1))),
        "{csv}"
    );
    for r in doc["readings"].as_array().unwrap() {
        let m = &r["measurement"];
        let rate = m["rate_s_per_day"].as_f64().unwrap();
        let se = m["confidence"]["rate"]["se"].as_f64();
        let code = match r["position"].as_str().unwrap() {
            "CH" => "DU",
            "CB" => "DD",
            c => c,
        };
        let line = csv
            .lines()
            .find(|l| l.contains(&format!("{code})")))
            .unwrap_or_else(|| panic!("{code} in {csv}"));
        // The cells after the label, which is quoted where it holds a
        // comma: "Crown Down (CD, 9H)".
        let cells = match line.strip_prefix('"') {
            Some(quoted) => quoted.split_once("\",").unwrap().1,
            None => line.split_once(',').unwrap().1,
        };
        let row: Vec<&str> = cells.split(',').collect();
        assert_eq!(row[0], fixed_text(rate, 1), "{code}: {row:?}");
        let pm = se.and_then(|s| pm_text(s, 1)).unwrap_or_default();
        assert_eq!(row[1], pm, "{code}: {row:?}");
    }
    assert!(
        csv.contains("\nVertical less horizontal rate (s/d),"),
        "{csv}"
    );
}

/// A session with the four 45° stops gives the Dynamic Poise report: the
/// eight stops in the pane's order, named as the pane names them (core
/// `Position::label`, Hugh on #2128), the Average row and core's sentence,
/// the same words `poise[0].fit.text` gives, wrapped.
#[test]
fn a_poise_session_writes_its_poise_report() {
    let dir = scratch("poise");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    let stops = ["9H", "7H30", "6H", "4H30", "3H", "1H30", "12H", "10H30"];
    for (i, pos) in stops.iter().enumerate() {
        let angle = 270.0 - 45.0 * i as f64;
        let rate = 5.0 * f64::to_radians(angle).cos();
        let f = format!("{}.wav", pos.replace('H', "h"));
        watch_wav(&dir.join(&f), rate, 200.0, i as u64 + 11);
        toml += &entry(&f, pos, 0.0);
    }
    let doc = session(&dir, &toml);
    let text = report(&doc, "poise-report.txt").expect("a poise report");
    assert!(report(&doc, "positions-report.txt").is_none());
    assert!(text.starts_with("Dynamic Poise Test\n\n"), "{text}");
    assert!(
        !text.contains("Date"),
        "no date for a folder not named by its start: {text}"
    );
    let order = [
        "Crown Down (9H)",
        "7:30 Up (7H30)",
        "Crown Left (6H)",
        "4:30 Up (4H30)",
        "Crown Up (3H)",
        "1:30 Up (1H30)",
        "Crown Right (12H)",
        "10:30 Up (10H30)",
    ];
    let at: Vec<usize> = order.iter().map(|p| text.find(p).expect(p)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{text}");
    // No common code (CD, CU) in the Dynamic Poise report (#2128).
    for code in ["(CD", "(CL", "(CU", "(CR"] {
        assert!(!text.contains(code), "{code}: {text}");
    }
    assert!(text.lines().any(|l| l.starts_with("Average ")), "{text}");
    assert!(
        text.contains("From Average") && !text.contains("Mean"),
        "{text}"
    );
    let words = doc["poise"][0]["fit"]["text"].as_str().unwrap();
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat(text).contains(&flat(words)), "{words}\n{text}");
    assert!(text
        .lines()
        .all(|l| l.chars().count() <= 72 || l.starts_with('-')));
    // One Dynamic Poise test alone: no two-amplitude comparison (#2672).
    assert!(doc.get("poise_compare").is_none(), "{doc}");
    // Its CSV (#2851): the same stops in the same order, an Average row,
    // and the fit in core's words, quoted as one field.
    let csv = csv_report(&dir, &doc, "poise-report.csv").expect("a poise CSV");
    assert!(csv_report(&dir, &doc, "positions-report.csv").is_none());
    let at: Vec<usize> = order.iter().map(|p| csv.find(p).expect(p)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{csv}");
    assert!(csv.contains("\nAverage,"), "{csv}");
    assert!(
        csv.contains(&timegrapher_core::csv::field(words, ',')),
        "{words}\n{csv}"
    );
    assert!(!csv.contains("Largest Difference"), "{csv}");
}

/// Dynamic Poise tests at full wind and 24 h later, in one session, give
/// core's two-amplitude comparison in the JSON and the plain output, in
/// core's words (#2672).
#[test]
fn two_poise_tests_give_the_comparison_end_to_end() {
    let dir = scratch("poise-two");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    let stops = ["9H", "7H30", "6H", "4H30", "3H", "1H30", "12H", "10H30"];
    for (wind, amplitude, seed) in [(0.0, 290.0, 41), (24.0, 180.0, 61)] {
        for (i, pos) in stops.iter().enumerate() {
            let angle = 270.0 - 45.0 * i as f64;
            let rate = 5.0 * f64::to_radians(angle).cos();
            let f = format!("{}-{wind}.wav", pos.replace('H', "h"));
            watch_wav(&dir.join(&f), rate, amplitude, seed + i as u64);
            toml += &entry(&f, pos, wind);
        }
    }
    let doc = session(&dir, &toml);
    assert_eq!(doc["poise"].as_array().map(Vec::len), Some(2), "{doc}");
    let c = &doc["poise_compare"];
    assert_eq!(
        (c["full"]["wind_h"].as_f64(), c["low"]["wind_h"].as_f64()),
        (Some(0.0), Some(24.0))
    );
    assert!(c["outcome"]["outcome"].is_string(), "{c}");
    let words = c["text"].as_str().expect("core's words");
    assert!(words.starts_with("Full wind at "), "{words}");
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(["session", dir.to_str().unwrap()])
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let plain = String::from_utf8_lossy(&out.stdout);
    assert!(
        plain.contains(&format!("Poise at two amplitudes: {words}")),
        "{plain}"
    );
}

/// A session with the six positions at full wind and again 24 h later
/// reports the later readings, set against full wind with Im and Ie.
#[test]
fn a_session_with_two_states_sets_the_later_against_full_wind() {
    let dir = scratch("states");
    let toml = two_states(&dir);
    let doc = session(&dir, &toml);
    let text = report(&doc, "positions-report.txt").expect("a positions report");
    assert!(
        text.contains("Against the Full-Wind Test, 24 h after winding\n"),
        "{text}"
    );
    let at = text.find("Against").unwrap();
    assert!(
        text[at..].lines().all(|l| l.chars().count() <= 72),
        "{text}"
    );
    let x = doc["report"]["states"][1]["x"].as_f64().unwrap();
    let line = text.lines().find(|l| l.starts_with("Average")).unwrap();
    assert!(
        line.contains(&timegrapher_core::figure_text::signed_text(x, 1)),
        "the later state's average: {line}"
    );
    let im = doc["report"]["im"].as_f64().unwrap();
    let ie = doc["report"]["ie"].as_f64().unwrap();
    let im = timegrapher_core::figure_text::signed_text(im, 1);
    let ends = |name: &str, figure: &str| {
        text.lines()
            .any(|l| l.contains(name) && l.ends_with(&format!("  {figure} s/d")))
    };
    assert!(ends("(Im)", &im), "{text}");
    let ie = timegrapher_core::figure_text::fixed_text(ie, 1);
    assert!(ends("(Ie)", &ie), "{text}");
    // The CSV sets them against full wind too, with the same Im and Ie.
    let csv = csv_report(&dir, &doc, "positions-report.csv").expect("a positions CSV");
    assert!(
        csv.contains("\nPosition,Rate at Full Wind (s/d),Rate at 24.0 h (s/d),"),
        "{csv}"
    );
    let im = im.trim_start_matches('+');
    assert!(csv.contains(&format!("(Im), s/d\",{im}\n")), "{csv}");
    assert!(csv.contains(&format!("(Ie), s/d\",{ie}\n")), "{csv}");
}

/// The six at full wind and 24 h later, recorded on one sound card.
fn two_states(dir: &Path) -> String {
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    for (i, pos) in ["DU", "DD", "CD", "CL", "CU", "CR"].iter().enumerate() {
        let (a, b) = (format!("{pos}-0.wav"), format!("{pos}-24.wav"));
        watch_wav(&dir.join(&a), 2.0 * i as f64, 280.0, i as u64 + 21);
        watch_wav(&dir.join(&b), 2.0 * i as f64 - 6.0, 240.0, i as u64 + 31);
        toml += &entry(&a, pos, 0.0);
        toml += &entry(&b, pos, 24.0);
    }
    std::fs::write(dir.join("session.json"), r#"{"device": "USB Audio"}"#).unwrap();
    toml
}

/// The recording `file` was made on another input than the rest, whose clock
/// is known.
fn on_a_known_clock(dir: &Path, file: &str) {
    let about = r#"{"recording": {"source": {"device": {"name": "Known Card"}}}}"#;
    std::fs::write(dir.join(format!("{file}.json")), about).unwrap();
}

/// With one half's rates corrected for the sound card's clock and the
/// other's not, neither JSON, the CSV nor the text gives a rate change, Im
/// or Ie, and the text says why once; the amplitudes' changes stand. Where
/// that is crown right alone, Im is given and Ie isn't (Norm 268 on #4878).
#[test]
fn a_half_corrected_alone_gives_no_rate_change() {
    let dir = scratch("one-clock");
    let toml = two_states(&dir);
    let set = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(["clock", "set", "Known Card", "20"])
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .output()
        .unwrap();
    assert!(set.status.success(), "{set:?}");
    let why = "No rate change is given: the rate is corrected for the sound card's clock in only \
               one of the two tests.";
    let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    for (which, given) in [
        (&["CR"][..], true),
        (&["DU", "DD", "CD", "CL", "CU"], false),
    ] {
        which
            .iter()
            .for_each(|p| on_a_known_clock(&dir, &format!("{p}-24.wav")));
        let doc = session(&dir, &toml);
        let rep = &doc["report"];
        for i in rep["isochronism"].as_array().unwrap() {
            let own = given && i["position"] != "12H";
            assert_eq!(i["rate_change"].is_number(), own, "{i}");
            assert!(i["amplitude_change"].is_number(), "{i}");
        }
        assert_eq!(rep["im"].is_number(), given);
        assert!(rep["im_all"].is_null() && rep["ie"].is_null());

        let csv = csv_report(&dir, &doc, "positions-report.csv").unwrap();
        let (_, csv) = csv.split_once("\nPosition,Rate at Full Wind").unwrap();
        let change = |row: &str| {
            let row = csv.lines().find(|l| l.contains(row)).unwrap();
            // A name with a comma is in quotes.
            let cells: Vec<&str> = row.rsplit(',').collect();
            (!cells[3].is_empty(), !cells[0].is_empty())
        };
        assert_eq!(change("(CR, 12H)"), (false, true), "{csv}");
        assert_eq!(change("(DU)"), (given, true), "{csv}");
        assert_eq!(csv.contains("(Im), s/d\",\n"), !given, "{csv}");
        assert!(csv.contains("(Ie), s/d\",\n"), "{csv}");
        assert!(!csv.contains("No rate change"), "{csv}");

        let text = report(&doc, "positions-report.txt").unwrap();
        let (_, against) = text.split_once("\nAgainst the Full-Wind Test").unwrap();
        let against = words(against);
        assert_eq!(against.matches(why).count(), 1, "{text}");
        let of_one = against.contains(&format!("Crown Right (CR, 12H): {why}"));
        assert_eq!(of_one, given, "{text}");
        let said = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .args(["session", dir.to_str().unwrap()])
            .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
            .output()
            .unwrap();
        let said = String::from_utf8(said.stdout).unwrap();
        assert_eq!(said.matches(why).count(), 1, "{said}");
        let page = dir.join("session_report/report.html");
        let page = std::fs::read_to_string(page).unwrap();
        assert_eq!(page.matches("No rate change is given").count(), 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two stretches of one recording are of one sound card, whatever its name,
/// so neither being corrected they have a rate change, Im and Ie; two
/// recordings that don't say theirs haven't (Felix 97 on #4884), nor have
/// two stretches of a folder of several (Norm 268 there).
#[test]
fn two_stretches_of_one_recording_are_of_one_sound_card() {
    let dir = scratch("one-recording");
    watch_wav(&dir.join("both.wav"), 2.0, 280.0, 41);
    let several = dir.join("several");
    std::fs::create_dir(&several).unwrap();
    for copy in [
        "other.wav",
        "several/audio-001.wav",
        "several/audio-002.wav",
    ] {
        std::fs::copy(dir.join("both.wav"), dir.join(copy)).unwrap();
    }
    for (full, later, given) in [
        ("both.wav", "both.wav", true),
        ("both.wav", "other.wav", false),
        ("several", "several", false),
    ] {
        let mut toml = String::from("bph = 28800\nlift = 52\n\n");
        for (file, wind_h, at) in [(full, 0.0, (0, 15)), (later, 24.0, (15, 30))] {
            toml += &entry(file, "DU", wind_h);
            toml += &format!("start_s = {}\nend_s = {}\n\n", at.0, at.1);
        }
        let doc = session(&dir, &toml);
        let rep = &doc["report"];
        let row = &rep["isochronism"][0];
        assert!(row["amplitude_change"].is_number(), "{row}");
        for v in [&row["rate_change"], &rep["im"], &rep["ie"]] {
            assert_eq!(v.is_number(), given, "{later} {rep}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The CSV gives the lift the figures were read at, known or not, as the
/// app's Save as CSV… does (#2851); the text report leaves the lift out
/// when the session file doesn't say it is known (Vernon 186 on #2923).
#[test]
fn the_csv_gives_the_lift_read_at_known_or_not() {
    let dir = scratch("lift-unknown");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    for (i, pos) in ["DU", "DD"].iter().enumerate() {
        let f = format!("{pos}.wav");
        watch_wav(&dir.join(&f), 2.0, 270.0, i as u64 + 71);
        toml += &entry(&f, pos, 0.0);
    }
    let doc = session(&dir, &toml);
    let text = report(&doc, "positions-report.txt").expect("a positions report");
    assert!(!text.contains("Lift Angle"), "{text}");
    let csv = csv_report(&dir, &doc, "positions-report.csv").expect("a positions CSV");
    assert!(csv.contains("\nLift Angle (°),52\n"), "{csv}");
}

/// Readings whose wind was not given are never pooled with full wind nor
/// set against it (#1665): beside six at full wind, the report is of the
/// full-wind readings alone, with nothing set against them.
#[test]
fn readings_with_no_wind_given_stay_out_of_a_full_wind_report() {
    let dir = scratch("unset");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    for (i, pos) in ["DU", "DD", "CD", "CL", "CU", "CR"].iter().enumerate() {
        let (a, b) = (format!("{pos}-0.wav"), format!("{pos}-unset.wav"));
        watch_wav(&dir.join(&a), 2.0 * i as f64, 280.0, i as u64 + 41);
        watch_wav(&dir.join(&b), 2.0 * i as f64 + 20.0, 240.0, i as u64 + 51);
        toml += &entry(&a, pos, 0.0);
        toml += &format!("[[recording]]\nfile = \"{b}\"\nposition = \"{pos}\"\nsettle_s = 5\n\n");
    }
    let doc = session(&dir, &toml);
    let states = doc["report"]["states"].as_array().unwrap();
    assert_eq!(states.len(), 2);
    assert!(states[1]["wind_h"].is_null());
    let text = report(&doc, "positions-report.txt").expect("a positions report");
    assert!(!text.contains("Against"), "{text}");
    let x = states[0]["x"].as_f64().unwrap();
    let line = text.lines().find(|l| l.starts_with("Average")).unwrap();
    assert!(
        line.contains(&timegrapher_core::figure_text::signed_text(x, 1)),
        "the full-wind state's average alone: {line}"
    );
}

/// With no wind given at all, the report is of every reading, as before.
#[test]
fn a_session_with_no_wind_given_reports_its_readings() {
    let dir = scratch("none-set");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    for (i, pos) in ["DU", "DD", "CD", "CL", "CU", "CR"].iter().enumerate() {
        let a = format!("{pos}.wav");
        watch_wav(&dir.join(&a), 2.0 * i as f64, 280.0, i as u64 + 61);
        toml += &format!("[[recording]]\nfile = \"{a}\"\nposition = \"{pos}\"\nsettle_s = 5\n\n");
    }
    let doc = session(&dir, &toml);
    let x = doc["report"]["states"][0]["x"].as_f64().unwrap();
    let text = report(&doc, "positions-report.txt").expect("a positions report");
    let line = text.lines().find(|l| l.starts_with("Average")).unwrap();
    assert!(
        line.contains(&timegrapher_core::figure_text::signed_text(x, 1)),
        "{line}"
    );
}

/// `session` on `dir` with this session file, writing to `out`.
fn session_out(dir: &Path, out: &Path, toml: &str) -> Value {
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(["session", dir.to_str().unwrap(), "--json", "--out"])
        .arg(out)
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}

/// `session --out` into a folder an earlier session wrote takes out the
/// text report this run did not write, and keeps every other file, so the
/// folder never holds a report its summary.json doesn't list (#2417).
/// Both ways round: poise then positions, and positions then poise.
#[test]
fn a_second_session_into_one_folder_leaves_no_stale_report() {
    let dir = scratch("stale");
    let head = "bph = 28800\nlift = 52\n\n";
    watch_wav(&dir.join("7h30.wav"), 2.0, 250.0, 41);
    watch_wav(&dir.join("DU.wav"), 3.0, 270.0, 42);
    watch_wav(&dir.join("DD.wav"), 1.0, 270.0, 43);
    let poise = format!("{head}{}", entry("7h30.wav", "7H30", 0.0));
    let positions = format!(
        "{head}{}{}",
        entry("DU.wav", "DU", 0.0),
        entry("DD.wav", "DD", 0.0)
    );
    for (name, first, second, gone, kept) in [
        (
            "poise-first",
            &poise,
            &positions,
            "poise-report.txt",
            "positions-report.txt",
        ),
        (
            "positions-first",
            &positions,
            &poise,
            "positions-report.txt",
            "poise-report.txt",
        ),
    ] {
        let out = dir.join(name);
        session_out(&dir, &out, first);
        assert!(
            out.join(gone).exists(),
            "{name}: the first run wrote no {gone}"
        );
        std::fs::write(out.join("notes.txt"), "mine").unwrap();
        let doc = session_out(&dir, &out, second);
        assert!(report(&doc, gone).is_none(), "{name}");
        assert!(report(&doc, kept).is_some(), "{name}");
        assert!(
            !out.join(gone).exists(),
            "{name}: the first session's {gone} is still there"
        );
        assert!(out.join(kept).exists(), "{name}");
        // The CSV beside each goes and stays with it (#2851).
        let csv = |txt: &str| txt.replace(".txt", ".csv");
        assert!(!out.join(csv(gone)).exists(), "{name}: {}", csv(gone));
        assert!(out.join(csv(kept)).exists(), "{name}: {}", csv(kept));
        assert_eq!(
            std::fs::read_to_string(out.join("notes.txt")).unwrap(),
            "mine",
            "{name}"
        );
    }
}

/// With `--position-names hour-down` the CSV `session` writes names each
/// row in Hour Down, "9 Down", with no crown name and no H (Vernon
/// on #1994).
#[test]
fn the_csv_names_positions_as_chosen() {
    let dir = scratch("hour-down");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    for (i, pos) in ["DU", "CU"].iter().enumerate() {
        let f = format!("{pos}.wav");
        watch_wav(&dir.join(&f), 2.0, 270.0, i as u64 + 91);
        toml += &entry(&f, pos, 0.0);
    }
    let doc = session_with(&dir, &toml, &["--position-names", "hour-down"]);
    let csv = csv_report(&dir, &doc, "positions-report.csv").expect("a positions CSV");
    assert!(csv.contains("\n9 Down,"), "{csv}");
    let rows: Vec<&str> = csv
        .lines()
        .filter_map(|l| l.split(',').next())
        .filter(|c| c.ends_with(" Down") || c.contains(" Up ("))
        .collect();
    assert!(!rows.is_empty(), "{csv}");
    for r in rows {
        assert!(!r.contains("Crown") && !r.contains('H'), "{r}: {csv}");
    }
}

/// With `--position-names hour-down` a Dynamic Poise session's reports
/// (the text, the CSV and report.html) name no hour with an H: the fit's
/// words say the hour at the bottom, "12 Down" for 6H at the top
/// (#2940, Hugh's ruling there). Crown's keep the hour at the top.
#[test]
fn a_poise_sessions_reports_name_no_h_in_hour_down() {
    let h_code = |t: &str| {
        t.as_bytes().windows(2).any(|w| {
            (w[0].is_ascii_digit() && w[1] == b'H') || (w[0] == b'H' && w[1].is_ascii_digit())
        })
    };
    let dir = scratch("poise-hour-down");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    let stops = ["9H", "7H30", "6H", "4H30", "3H", "1H30", "12H", "10H30"];
    for (i, pos) in stops.iter().enumerate() {
        let angle = 270.0 - 45.0 * i as f64;
        // Fastest with 6H at the top, at 30 s/d each way.
        let rate = 30.0 * f64::to_radians(angle - 180.0).cos();
        let f = format!("{}.wav", pos.replace('H', "h"));
        // Long enough at each stop for the wave's ±, so a fastest hour.
        watch_wav_for(&dir.join(&f), 300.0, rate, 200.0, i as u64 + 31);
        toml += &entry(&f, pos, 0.0);
    }
    let crown = session(&dir, &toml);
    let words = crown["poise"][0]["fit"]["text"].as_str().unwrap();
    assert!(words.contains("6H at the top"), "{words}");
    let doc = session_with(&dir, &toml, &["--position-names", "hour-down"]);
    assert_eq!(
        doc["poise"][0]["fit"]["text"], words,
        "the JSON keeps core's words as they are"
    );
    let text = report(&doc, "poise-report.txt").expect("a poise report");
    let csv = csv_report(&dir, &doc, "poise-report.csv").expect("a poise CSV");
    let html = std::fs::read_to_string(dir.join("session_report").join("report.html")).unwrap();
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for (name, t) in [("text", text), ("csv", csv)] {
        assert!(!h_code(t), "{name}: {t}");
        assert!(!t.contains("at the top"), "{name}: {t}");
        assert!(flat(t).contains("(nearest 12 Down)"), "{name}: {t}");
    }
    let poise = &html[html.find("<h3>Dynamic Poise").expect("a poise section")..];
    let poise = &poise[..poise.find("</p>").unwrap()];
    assert!(!h_code(poise), "{poise}");
    assert!(poise.contains("12 Down"), "{poise}");
}

/// A session holding typed angles (a My List test's stops, #3062 step
/// A1d2) reads each by its written form and reports each typed stop as a
/// row under the six by its name, never taken for dial up though it lies
/// on dial up's angles, and in neither the Average nor the largest
/// difference, as the JSON has them (#4055).
#[test]
fn a_session_with_typed_angles_reports_them_as_rows() {
    let dir = scratch("typed");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    for (i, (pos, rate)) in [
        ("DU", 2.0),
        ("DD", 6.0),
        ("Wrist Out (tilt 30°, rotation 90°)", 20.0),
        ("Flat (tilt 90°, rotation 90°)", -10.0),
    ]
    .into_iter()
    .enumerate()
    {
        let f = format!("s{i}.wav");
        watch_wav(&dir.join(&f), rate, 270.0, i as u64 + 61);
        toml += &entry(&f, pos, 0.0);
    }
    let doc = session(&dir, &toml);
    let positions: Vec<&str> = doc["readings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["position"].as_str().unwrap())
        .collect();
    assert_eq!(
        positions,
        [
            "CH",
            "CB",
            "Wrist Out (tilt 30°, rotation 90°)",
            "Flat (tilt 90°, rotation 90°)"
        ]
    );
    let text = report(&doc, "positions-report.txt").expect("a positions report");
    assert!(report(&doc, "poise-report.txt").is_none());
    let row = |name: &str| {
        text.lines()
            .find(|l| l.starts_with(name))
            .unwrap_or_else(|| panic!("{name}: {text}"))
            .to_string()
    };
    assert!(row("Wrist Out ").contains("+20.0"), "{text}");
    assert!(row("Flat ").contains("-10.0"), "{text}");
    assert!(row("Dial Up (DU)").contains("+2.0"), "{text}");
    assert!(row("Average ").contains("+4.0"), "{text}");
    assert!(row("Largest Difference ").contains(" 4.0 "), "{text}");
    assert_eq!(text.matches("the other positions read").count(), 1);
    let csv = csv_report(&dir, &doc, "positions-report.csv").expect("a positions CSV");
    assert!(csv.contains("\nWrist Out,20.0,"), "{csv}");
    assert!(csv.contains("\nAverage,4.0,"), "{csv}");
    assert!(csv.contains("\nLargest Difference,4.0,"), "{csv}");
    assert_eq!(csv.matches("the other positions read").count(), 1);
    // The JSON report stays over the named positions (Max 146): the
    // typed readings are in neither its states nor its position lines.
    let state = &doc["report"]["states"][0];
    let held: Vec<&str> = state["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["position"].as_str().unwrap())
        .collect();
    assert_eq!(held, ["CH", "CB"], "{state}");
    assert!((state["x"].as_f64().unwrap() - 4.0).abs() < 0.1, "{state}");
    let lanes: Vec<&str> = doc["report"]["position_lines"][0]["rate"]["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["position"].as_str().unwrap())
        .collect();
    assert_eq!(lanes, ["DU", "DD"]);
}

/// Typed angles with no dial up or down, only a 45° stop beside them,
/// still have a positions report to be rows of (Vernon 412 on #4071).
#[test]
fn typed_angles_beside_poise_stops_keep_their_positions_report() {
    let dir = scratch("typed-poise");
    let mut toml = String::from("bph = 28800\nlift = 52\n\n");
    for (i, (pos, rate)) in [("7H30", 2.0), ("Wrist Out (tilt 30°, rotation 90°)", 20.0)]
        .into_iter()
        .enumerate()
    {
        let f = format!("s{i}.wav");
        watch_wav(&dir.join(&f), rate, 270.0, i as u64 + 71);
        toml += &entry(&f, pos, 0.0);
    }
    let doc = session(&dir, &toml);
    let text = report(&doc, "positions-report.txt").expect("a positions report");
    let row = text.lines().find(|l| l.starts_with("Wrist Out "));
    assert!(row.is_some_and(|l| l.contains("+20.0")), "{text}");
    let csv = csv_report(&dir, &doc, "positions-report.csv").expect("a positions CSV");
    assert!(csv.contains("\nWrist Out,20.0,"), "{csv}");
    assert!(report(&doc, "poise-report.txt").is_some());
}
