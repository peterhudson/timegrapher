//! A temperature typed in for a take (#739): `record --temperature-c` keeps
//! it, `session` and `watches show` give the same figure back and say it was
//! typed in, a take without one reads as it always has, and it stays with
//! the take when it is moved or kept as its analysis. One a sensor logged is
//! given the same way.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use timegrapher_core::library::{Library, Watch};
use timegrapher_core::temperature::{of_take, set_typed, Temperature};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn doc(args: &[&str]) -> Value {
    serde_json::from_str(&text(&run(args))).unwrap()
}

fn scratch(name: &str) -> (PathBuf, String) {
    let d = std::env::temp_dir().join(format!("tg-typed-temp-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let wav = d.join("watch.wav").to_str().unwrap().to_string();
    text(&run(&["synth", &wav, "--duration", "40"]));
    (d, wav)
}

fn record(wav: &str, to: &[&str], position: &str, extra: &[&str]) -> Value {
    let args = [
        &["record"],
        to,
        &["--file", wav, "--seconds", "35", "--json"],
    ]
    .concat();
    doc(&[&args[..], &["--position", position], extra].concat())
}

fn typed(c: f64) -> Value {
    json!({"source": "typed", "low_c": c, "high_c": c})
}

/// Every surface gives the figure that was typed, to a tenth, and says it
/// was typed in; the readings of a take without one, and a session with
/// none, say nothing of it.
#[test]
fn a_typed_temperature_reads_the_same_on_every_surface() {
    let (d, wav) = scratch("session");
    let folder = d.join("session");
    let at = folder.to_str().unwrap();
    let first = record(&wav, &[at], "DU", &["--temperature-c", "22.46"]);
    assert_eq!(first["temperature"], typed(22.5));
    let take = PathBuf::from(first["take"].as_str().unwrap());
    assert_eq!(of_take(&take), Temperature::typed(22.5));

    let csv_file = || {
        let out = folder.join(timegrapher_core::take::REPORT_DIR);
        fs::read_to_string(out.join("readings.csv")).unwrap()
    };
    let session = |extra: &[&str]| text(&run(&[&["session", at], extra].concat()));
    let v: Value = serde_json::from_str(&session(&["--json"])).unwrap();
    assert_eq!(v["readings"][0]["temperature"], typed(22.5));
    let line = "Temperature: 22.5 °C, typed in.";
    assert_eq!(v["report"]["temperature"], line);
    let csv = v["csv_reports"][0]["text"].as_str().unwrap();
    assert!(csv.contains(",Temperature (°C)\n"), "{csv}");
    assert!(csv.contains(line), "{csv}");
    assert!(session(&[]).contains(&format!("\n{line}\n")));
    let readings = csv_file();
    let ends: Vec<_> = (readings.lines()).map(|l| l.rsplit(',').next()).collect();
    assert_eq!(ends, [Some("temperature_c"), Some("22.5")], "{readings}");

    // A second take given none has none of its own.
    let second = record(&wav, &[at], "DD", &[]);
    assert!(second.get("temperature").is_none(), "{second}");
    let v: Value = serde_json::from_str(&session(&["--json"])).unwrap();
    assert!(v["readings"][1].get("temperature").is_none(), "{v}");
    assert_eq!(
        v["report"]["temperature"],
        "Temperature: 22.5 °C, typed in, for 1 of 2 readings."
    );

    // Cleared, the session says nothing of temperature anywhere.
    set_typed(&take, None).unwrap();
    for out in [session(&["--json"]), session(&[])] {
        assert!(!out.to_lowercase().contains("temperature"), "{out}");
    }
    let readings = csv_file();
    assert!(readings.lines().next().unwrap().ends_with("ref_beat_error"));
    let _ = fs::remove_dir_all(&d);
}

/// One that can't be is refused before anything is recorded; one below
/// zero is taken.
#[test]
fn a_temperature_out_of_range_is_refused_before_recording() {
    let (d, wav) = scratch("range");
    let folder = d.join("session");
    let at = folder.to_str().unwrap();
    for bad in ["-40.1", "126", "NaN", "warm"] {
        let args = ["record", at, "--file", &wav, "--position", "DU"];
        let out = run(&[&args[..], &["--temperature-c", bad]].concat());
        assert_eq!(out.status.code(), Some(2), "{bad}");
        assert!(!folder.exists(), "{bad}");
    }
    let v = record(&wav, &[at], "DU", &["--temperature-c", "-5"]);
    assert_eq!(v["temperature"], typed(-5.0));
    let _ = fs::remove_dir_all(&d);
}

fn shown(root: &str, watch: &str) -> Value {
    doc(&["watches", "show", watch, "--library", root, "--json"])["takes"][0].clone()
}

/// `watches show` gives it for a take filed into a watch, null for one with
/// none, and it stays when the take is moved, then kept as its analysis.
#[test]
fn a_typed_temperature_goes_with_the_take() {
    let (d, wav) = scratch("library");
    let root = d.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    for name in ["Pepsi", "Daytona"] {
        lib.add(&Watch::new(name)).unwrap();
    }
    drop(lib);
    let root = root.to_str().unwrap();
    let to = ["--watch", "Pepsi", "--library", root];
    let first = record(&wav, &to, "DU", &["--temperature-c", "22.5"]);
    let t = shown(root, "Pepsi");
    assert_eq!(t["temperature"], typed(22.5));
    let said = text(&run(&["watches", "show", "Pepsi", "--library", root]));
    assert!(said.contains("Temperature: 22.5 °C, typed in."), "{said}");

    // A single take, as the app files one: its folder holds its own sound.
    let one = Path::new(root).join("Unsorted/takes/One");
    copy(Path::new(first["take"].as_str().unwrap()), &one);
    let one = one.to_str().unwrap();
    assert_eq!(shown(root, "Unsorted")["temperature"], typed(22.5));
    let args = ["watches", "move-take", one, "--to", "Daytona"];
    let moved = doc(&[&args[..], &["--library", root, "--json"]].concat());
    let moved = moved["take"].as_str().unwrap();
    assert_eq!(shown(root, "Daytona")["temperature"], typed(22.5));
    text(&run(&[
        "watches",
        "keep-analysis-only",
        moved,
        "--library",
        root,
    ]));
    let t = shown(root, "Daytona");
    assert_eq!(
        (&t["audio"], &t["temperature"]),
        (&json!(false), &typed(22.5))
    );
    let v = doc(&["session", moved, "--json"]);
    assert_eq!(v["readings"][0]["temperature"], typed(22.5));

    set_typed(Path::new(moved), None).unwrap();
    assert!(shown(root, "Daytona")["temperature"].is_null());
    let _ = fs::remove_dir_all(&d);
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        fs::copy(e.path(), to.join(e.file_name())).unwrap();
    }
}

/// One a sensor logged beside the sound (#739) reads the same on every
/// surface: each reading's lowest and highest, said as measured, never as
/// typed in, in place of one typed for the same take.
#[test]
fn a_logged_temperature_reads_the_same_on_every_surface() {
    let (d, wav) = scratch("logged");
    let root = d.join("Timegrapher Data");
    Library::create(&root)
        .unwrap()
        .add(&Watch::new("Pepsi"))
        .unwrap();
    let root = root.to_str().unwrap();
    let to = ["--watch", "Pepsi", "--library", root];
    let first = record(&wav, &to, "DU", &["--temperature-c", "19"]);
    let take = PathBuf::from(first["take"].as_str().unwrap());
    let rows = "take_s,temperature_c\n5.00,22.41\n15.00,22.93\n25.00,22.55\n";
    fs::write(take.join("temperature.csv"), rows).unwrap();

    let logged = json!({"source": "logged", "low_c": 22.4, "high_c": 22.9});
    let line = "Temperature: 22.4 to 22.9 °C.";
    assert_eq!(shown(root, "Pepsi")["temperature"], logged);
    let said = text(&run(&["watches", "show", "Pepsi", "--library", root]));
    assert!(said.contains(line), "{said}");

    let session = take.parent().unwrap();
    let at = session.to_str().unwrap();
    let v = doc(&["session", at, "--json"]);
    assert_eq!(v["readings"][0]["temperature"], logged);
    assert_eq!(v["report"]["temperature"], line);
    let csv = v["csv_reports"][0]["text"].as_str().unwrap();
    assert!(
        csv.contains(line) && csv.contains(",22.4 to 22.9\n"),
        "{csv}"
    );
    let said = text(&run(&["session", at]));
    assert!(said.contains(&format!("\n{line}\n")), "{said}");
    let readings = session.join(timegrapher_core::take::REPORT_DIR);
    let readings = fs::read_to_string(readings.join("readings.csv")).unwrap();
    assert!(readings.trim_end().ends_with(",22.4 to 22.9"), "{readings}");
    let _ = fs::remove_dir_all(&d);
}
