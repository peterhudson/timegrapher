//! `session` on a Positions Test's take is over the positions the test was
//! of, which its results file keeps, and names no figure over positions it
//! wasn't of (#3727; Norm 262's table on #3705).
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use timegrapher_core::audio::write_wav;
use timegrapher_core::synth::{generate, SynthConfig};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A take of `read`, each position's code and rate, 30 s apiece.
fn take(name: &str, read: &[(&str, f64)]) -> Dir {
    let name = format!("tg-session-of-{name}-{}", std::process::id());
    let root = Dir(std::env::temp_dir().join(name));
    let _ = std::fs::remove_dir_all(&root.0);
    let dir = root.0.join("take");
    std::fs::create_dir_all(&dir).unwrap();
    let mut toml = String::new();
    for (i, &(position, rate)) in read.iter().enumerate() {
        let cfg = SynthConfig {
            duration_s: 30.0,
            rate_s_per_day: 0.0,
            seed: 7 + i as u64,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| rate);
        write_wav(&dir.join(format!("{i}.wav")), &audio).unwrap();
        toml += &format!(
            "[[recording]]\nfile = \"{i}.wav\"\nposition = \"{position}\"\nwind_h = 0.0\nsettle_s = 0.0\n"
        );
    }
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    root
}

/// The take's results file, as the app keeps it.
fn results(root: &Dir, read: &[(&str, f64)], stops: Value) {
    let positions: Vec<Value> = (read.iter())
        .map(|(p, rate)| json!({ "position": p, "rate_s_per_day": rate }))
        .collect();
    let mut kept = json!({ "format": "timegrapher.positions-test/1", "positions": positions });
    if stops.is_array() {
        kept["stops"] = stops;
    }
    let file = root.0.join("take/positions-test.json");
    std::fs::write(file, kept.to_string()).unwrap();
}

fn run(root: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.join("config"))
        .args(["session", root.join("take").to_str().unwrap()])
        .args(["--bph", "28800"])
        .args(more)
        .output()
        .unwrap()
}

fn said(root: &Dir, more: &[&str]) -> String {
    let out = run(&root.0, more);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn report(root: &Dir) -> Value {
    let doc: Value = serde_json::from_str(&said(root, &["--json"])).unwrap();
    doc["report"].clone()
}

fn near(v: &Value, want: f64) {
    let got = v.as_f64().unwrap_or(f64::NAN);
    assert!((got - want).abs() < 0.5, "{got} for {want}");
}

fn line<'a>(text: &'a str, starts: &str) -> &'a str {
    let found = text.lines().find(|l| l.starts_with(starts));
    found.unwrap_or_else(|| panic!("no {starts} line in {text}"))
}

#[test]
fn a_test_of_two_chosen_positions_is_averaged_over_both() {
    let read = [("DD", 3.0), ("10:30 up", -1.0)];
    let root = take("two", &read);
    // Recordings given by hand, the same two: over those of the six.
    let by_hand = report(&root);
    near(&by_hand["states"][0]["x"], 3.0);
    assert!(by_hand.get("test_positions").is_none(), "{by_hand:#}");

    results(&root, &read, json!(["CB", "10H30"]));
    let rep = report(&root);
    assert_eq!(rep["test_positions"], json!(["CB", "10H30"]));
    let state = &rep["states"][0];
    near(&state["x"], 1.0);
    near(&state["d_rate"], 4.0);
    for none in ["xh", "xv", "dv_rate", "dh_rate", "dvh_rate", "di"] {
        assert!(state[none].is_null(), "{none}: {state:#}");
    }

    let text = said(&root, &[]);
    let line = line(&text, "At full wind ");
    assert!(line.contains("; D over 2 stops "), "{line}");
    for left_out in ["(H ", "V ", "DVH", "Di "] {
        assert!(!line.contains(left_out), "{left_out} in {line}");
    }
    let out = root.0.join("take/session_report");
    let file = |name: &str| std::fs::read_to_string(out.join(name)).unwrap();
    for name in ["positions-report.txt", "positions-report.csv"] {
        let table = file(name);
        assert!(table.contains("Largest Difference over 2 stops"), "{table}");
        assert!(table.contains("10:30"), "{table}");
        assert!(!table.contains("Vertical less horizontal"), "{table}");
    }
    let page = file("report.html");
    assert!(page.contains(" over 2 stops</td>"), "{page}");
    assert!(page.contains("<th>Amplitude D</th>"), "{page}");
    for row in ["XH", "XV", "DV", "DH", "DVH", "Di", "Amplitude D / DVH"] {
        assert!(!page.contains(&format!("<th>{row}</th>")), "{row}");
    }
}

/// The two chosen positions at two states of wind: each has its change,
/// and nothing names Im or Ie, which are of the six.
#[test]
fn a_chosen_set_at_two_states_names_no_im_or_ie() {
    let read = [
        ("DD", 3.0),
        ("10:30 up", -1.0),
        ("DD", 1.0),
        ("10:30 up", -4.0),
    ];
    let root = take("states", &read);
    results(&root, &read[2..], json!(["CB", "10H30"]));
    let file = root.0.join("take/session.toml");
    let toml = std::fs::read_to_string(&file).unwrap();
    let (full, later) = toml.split_at(toml.find("[[recording]]\nfile = \"2.wav\"").unwrap());
    let later = later.replace("wind_h = 0.0", "wind_h = 24.0");
    std::fs::write(&file, format!("{full}{later}")).unwrap();
    let rep = report(&root);
    near(&rep["states"][1]["x"], -1.5);
    near(&rep["isochronism"][0]["rate_change"], -2.0);
    near(&rep["isochronism"][1]["rate_change"], -3.0);
    assert!(rep["im"].is_null() && rep["im_all"].is_null() && rep["ie"].is_null());
    let text = said(&root, &[]);
    assert_eq!(text.matches("Isochronism  ").count(), 2, "{text}");
    assert!(!text.contains("Im "), "{text}");
    let page = std::fs::read_to_string(root.0.join("take/session_report/report.html")).unwrap();
    assert!(
        page.contains("<h3>Isochronism</h3>") && !page.contains("<p>Im "),
        "{page}"
    );
    for name in ["positions-report.txt", "positions-report.csv"] {
        let table = root.0.join("take/session_report").join(name);
        let table = std::fs::read_to_string(table).unwrap();
        assert!(
            table.contains("Full Wind") || table.contains("Full-Wind"),
            "{table}"
        );
        assert!(
            !table.contains("(Im)") && !table.contains("(Ie)"),
            "{table}"
        );
    }
}

/// The ten, with no `stops` in the file, and stopped after two; and the
/// six, which are as they were before with the results file or without.
#[test]
fn the_ten_and_the_six_go_by_the_positions_read() {
    let read = [("DU", 5.0), ("10:30 up", 1.0)];
    let root = take("ten", &read);
    results(&root, &read, Value::Null);
    let rep = report(&root);
    assert_eq!(rep["test_positions"].as_array().unwrap().len(), 10);
    near(&rep["states"][0]["x"], 3.0);

    let read = [("DU", 5.0), ("CR", 1.0)];
    let root = take("six", &read);
    let (before, text) = (report(&root), said(&root, &[]));
    results(&root, &read, Value::Null);
    assert_eq!(report(&root), before);
    assert_eq!(said(&root, &[]), text);
}

/// Files listed from inside another take's folder are not that take's test.
#[test]
fn files_listed_by_hand_take_no_other_folders_test() {
    let read = [("DU", 5.0), ("CR", 1.0)];
    let root = take("listed", &read);
    results(&root, &read, json!(["CB", "10H30"]));
    let other = root.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    for (i, name) in ["DU.wav", "CR.wav"].iter().enumerate() {
        std::fs::copy(root.0.join(format!("take/{i}.wav")), other.join(name)).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", root.0.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.0.join("config"))
        .current_dir(root.0.join("take"))
        .args(["session", "../other/DU.wav", "../other/CR.wav"])
        .args(["--bph", "28800", "--settle", "0", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    near(&doc["report"]["states"][0]["x"], 3.0);
    assert!(doc["report"].get("test_positions").is_none(), "{doc:#}");
}

/// A results file that can't be read is said, never taken for the six.
#[test]
fn a_results_file_that_cant_be_read_is_an_error() {
    let root = take("unread", &[("DD", 3.0)]);
    std::fs::write(root.0.join("take/positions-test.json"), "{").unwrap();
    let out = run(&root.0, &[]);
    assert!(!out.status.success(), "{out:?}");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("positions-test.json"), "{error}");
}

const NOTE: &str = "The test was stopped before any position was measured. \
                    These figures are of the take's sound, not of a test.";

/// The take's marks file, as the app keeps it: its `test`, and what it
/// measured.
fn marks(root: &Dir, test: &str, measured: Value) {
    let marks = json!({
        "format": "timegrapher.test-marks/1", "test": test, "measured": measured,
        "marks": [{ "start_s": 0.0, "end_s": 20.0, "mark": "settling" }],
    });
    std::fs::write(root.0.join("take/test-marks.json"), marks.to_string()).unwrap();
}

/// The take of a test stopped before any position was measured is read as
/// before, and every output says first that its figures are not a test's
/// (#3756, #3762). Any other take says nothing of it.
#[test]
fn a_test_that_measured_nothing_is_said_before_the_figures() {
    let read = [("DU", 3.0)];
    let root = take("nothing", &read);
    let plain = report(&root);
    assert!(plain.get("test_note").is_none(), "{plain:#}");
    results(&root, &[], Value::Null);
    assert_eq!(report(&root), plain, "with no marks file");
    marks(&root, "positions", json!([[20.0, 30.0]]));
    assert_eq!(report(&root), plain, "one position measured");
    marks(&root, "complication", json!([]));
    assert_eq!(report(&root), plain, "a Complication Test");

    for test in ["positions", "dynamic_poise"] {
        marks(&root, test, json!([]));
        let mut rep = report(&root);
        assert_eq!(rep["test_note"], NOTE, "{test}");
        rep.as_object_mut().unwrap().remove("test_note");
        assert_eq!(rep, plain, "{test}: the figures don't move");
        let text = said(&root, &[]);
        assert!(text.find(NOTE) < text.find("Position  "), "{text}");
        assert_eq!(text.matches(NOTE).count(), 1, "{text}");
        let out =
            |f: &str| std::fs::read_to_string(root.0.join("take/session_report").join(f)).unwrap();
        let html = out("report.html").replace("&#39;", "'");
        assert_eq!(html.matches(NOTE).count(), 1, "{html}");
        assert!(html.find(NOTE) < html.find("<h2>Readings"), "{html}");
        let text = out("positions-report.txt");
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.starts_with(&format!("Positions Test {NOTE} ")),
            "{text}"
        );
        let csv = out("positions-report.csv");
        assert!(csv.lines().next().unwrap().contains(NOTE), "{csv}");
    }

    // With a position painted on it and saved since, it is read as any take.
    let session = root.0.join("take/session.toml");
    let toml = std::fs::read_to_string(&session).unwrap();
    let painted = format!("{toml}[[recorded]]\nposition = \"CD\"\nstart_s = 0.0\n");
    std::fs::write(&session, painted).unwrap();
    assert!(report(&root).get("test_note").is_none(), "painted since");
    std::fs::write(&session, toml).unwrap();
    assert_eq!(report(&root)["test_note"], NOTE);

    // Files listed from inside another test's folder have their own marks,
    // and none here.
    let other = take("nothing-other", &read);
    let file = other.0.join("DU.wav");
    std::fs::copy(other.0.join("take/0.wav"), &file).unwrap();
    let from_inside = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", root.0.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.0.join("config"))
        .current_dir(root.0.join("take"))
        .args(["session", file.to_str().unwrap(), "--json", "--out"])
        .arg(root.0.join("out"))
        .output()
        .unwrap();
    let doc: Value = serde_json::from_slice(&from_inside.stdout)
        .unwrap_or_else(|e| panic!("{e}: {from_inside:?}"));
    assert!(doc["report"].get("test_note").is_none(), "{doc:#}");

    // Marks that can't be read are said, and the take is read.
    std::fs::write(root.0.join("take/test-marks.json"), "{").unwrap();
    let out = run(&root.0, &["--json"]);
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["report"], plain);
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(
        err.contains("the test's marks weren't read: test-marks.json: "),
        "{err}"
    );
}

/// The app writes this document too, so core alone gives it whole, from the
/// take's folder and nothing else (#4762).
#[test]
fn one_core_call_gives_the_document_the_plain_command_prints() {
    use timegrapher_core::session_doc::{Options, Take};
    let read = [("DD", 3.0), ("6D", -1.0)];
    let root = take("core", &read);
    results(&root, &read, Value::Null);
    let dir = root.0.join("take");
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", root.0.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.0.join("config"))
        .args(["session", dir.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut printed: Value = serde_json::from_slice(&out.stdout).unwrap();
    let options = Options::default();
    let opened = Take::open(&[dir], &options, &|_| {}).unwrap();
    // Each program names itself.
    let software = printed["software"].take();
    let doc = opened.read(&options, software.clone(), &|_| {}).unwrap();
    printed["software"] = software;
    let core: Value = serde_json::from_str(&doc.json().unwrap()).unwrap();
    assert_eq!(core["readings"].as_array().map(Vec::len), Some(2));
    assert_eq!(core, printed);
}

#[path = "../../timegrapher-app/src/app/positions_json_export.rs"]
mod positions_json_export;

/// The actual app's worker and the actual CLI agree, without touching the
/// take even if the file chooser points into it.
#[test]
fn app_json_export_matches_the_plain_command_and_preserves_the_take() {
    use std::collections::BTreeMap;
    fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut snapshot = BTreeMap::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                snapshot.extend(files(&path));
            } else {
                snapshot.insert(path.clone(), std::fs::read(path).unwrap());
            }
        }
        snapshot
    }
    let read = [("DD", 3.0), ("6D", -1.0)];
    let root = take("app-json", &read);
    results(&root, &read, Value::Null);
    let dir = root.0.join("take");
    let before = files(&dir);
    let destination = root.0.join("export.json");
    let result = positions_json_export::write_saved_positions_json;
    result(&dir, &destination, json!({"name": "synthetic app"})).unwrap();
    for output in [dir.join("export.json"), dir.join("session.toml")] {
        assert!(result(&dir, &output, Value::Null).is_err());
    }
    #[cfg(unix)]
    {
        let linked = root.0.join("linked");
        std::os::unix::fs::symlink(&dir, &linked).unwrap();
        assert!(result(&dir, &linked.join("export.json"), Value::Null).is_err());
        let linked_file = root.0.join("linked.json");
        std::os::unix::fs::symlink(dir.join("session.toml"), &linked_file).unwrap();
        assert!(result(&dir, &linked_file, Value::Null).is_err());
    }
    assert!(
        files(&dir) == before,
        "The app export changed the saved take"
    );
    // The plain command writes its own report folder even with --json.
    // Compare after proving the GUI did not write anything in the take.
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", root.0.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.0.join("config"))
        .args(["session", dir.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut printed: Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut saved: Value = serde_json::from_slice(&std::fs::read(destination).unwrap()).unwrap();
    assert_eq!(saved["readings"].as_array().map(Vec::len), Some(2));
    printed.as_object_mut().unwrap().remove("software");
    saved.as_object_mut().unwrap().remove("software");
    assert_eq!(saved, printed);
}

#[test]
fn app_json_export_explains_a_missing_position_in_app_words() {
    let root = take("app-json-no-position", &[("DD", 0.0)]);
    let dir = root.0.join("take");
    let manifest = dir.join("session.toml");
    let saved = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, saved.replace("position = \"DD\"\n", "")).unwrap();
    let destination = root.0.join("export.json");
    let why = positions_json_export::write_saved_positions_json(&dir, &destination, Value::Null)
        .unwrap_err();
    assert!(
        why.contains("Mark its position in Open Timegrapher"),
        "{why}"
    );
    assert!(!why.contains("timegrapher session --init"), "{why}");
    assert!(!destination.exists());
}
