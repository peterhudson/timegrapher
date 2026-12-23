//! Explicit invalid inputs must fail during parsing, before audio or persistent writes.
use std::{path::PathBuf, process::Command};
struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("tg-numeric-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_timegrapher"));
        c.env("TIMEGRAPHER_CONFIG_DIR", &self.0);
        c
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn numeric_inputs_reject_before_audio_and_output_creation() {
    let f = Fixture::new("audio");
    let missing = f.0.join("must-not-read.wav");
    let output = f.0.join("must-not-write.csv");
    for flag in [
        "--bph=0",
        "--lift=0",
        "--lift=NaN",
        "--lift=95",
        "--escape-teeth=0",
        "--card-ppm=1000000",
        "--trend-average=5",
        "--trend-average=NaN",
    ] {
        let out = f
            .command()
            .arg("analyze")
            .arg(&missing)
            .arg(flag)
            .arg("--beats")
            .arg(&output)
            .output()
            .unwrap();
        assert!(!output.exists());
        assert_eq!(out.status.code(), Some(2), "{flag}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("invalid value"), "{err}");
        assert!(
            !err.contains("No such file"),
            "must reject argument before reading audio: {err}"
        );
    }
    // Valid explicit zero correction/lift52 reaches the ordinary missing-file error.
    let out = f
        .command()
        .arg("analyze")
        .arg(&missing)
        .args(["--bph=28800", "--lift=52", "--card-ppm=0"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("must-not-read.wav"));
}

#[test]
fn numeric_inputs_invalid_clock_set_preserves_existing_store_bytes() {
    let f = Fixture::new("clock");
    let path = f.0.join("clocks.json");
    let original = b"{\n \"schema\":\"timegrapher.clocks/2\",\"devices\":[]\n}\n";
    for value in ["NaN", "inf", "-inf", "1000000", "1000001"] {
        std::fs::write(&path, original).unwrap();
        let out = f
            .command()
            .args(["clock", "set", "never-store-this", value])
            .output()
            .unwrap();
        let after = std::fs::read(&path).unwrap();
        assert_eq!(
            after, original,
            "invalid {value} must preserve the actual existing store"
        );
        assert_eq!(out.status.code(), Some(2), "{value}: {out:?}");
    }
}

#[test]
fn numeric_inputs_report_settings_reject_before_bundle_analysis_work() {
    let f = Fixture::new("report");
    let missing = f.0.join("missing-report-recording.wav");
    let dest = f.0.join("report-output");
    for flag in ["--bph=0", "--lift=0", "--lift=NaN", "--lift=95"] {
        let out = f
            .command()
            .arg("report")
            .arg(&missing)
            .arg(flag)
            .args(["--no-audio", "--out"])
            .arg(&dest)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{flag}: {out:?}");
        assert!(!dest.exists(), "reject before creating report output");
        assert!(String::from_utf8_lossy(&out.stderr).contains("invalid value"));
    }
}

/// Range refusals for `doctor --seconds` and `excerpt --from`/`--to` are
/// usage errors, exit 2, before any input is read or output made (#2574).
#[test]
fn numeric_inputs_doctor_and_excerpt_ranges_exit_2() {
    let f = Fixture::new("ranges");
    let missing = f.0.join("must-not-read.wav");
    let out_flac = f.0.join("must-not-write.flac");
    for value in ["0", "-1", "NaN", "inf", "1e300", "1e-300"] {
        let out = f
            .command()
            .arg("doctor")
            .arg(format!("--file={}", missing.display()))
            .arg(format!("--seconds={value}"))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "--seconds={value}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("--seconds"), "{err}");
        assert!(!err.contains("must-not-read"), "{err}");
    }
    for span in [
        &["--from=-1"][..],
        &["--from=NaN"],
        &["--from=10", "--to=10"],
        &["--from=10", "--to=5"],
        &["--to=inf"],
    ] {
        let out = f
            .command()
            .arg("excerpt")
            .arg(&missing)
            .arg("--out")
            .arg(&out_flac)
            .args(span)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{span:?}: {out:?}");
        assert!(!out_flac.exists(), "{span:?} wrote the excerpt");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!err.contains("No such file"), "{span:?}: {err}");
    }
    // The excerpt is FLAC, so a name that says otherwise is refused too
    // (#3475).
    let out_wav = f.0.join("must-not-write.wav");
    let out = f
        .command()
        .arg("excerpt")
        .arg(&missing)
        .arg("--out")
        .arg(&out_wav)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(!out_wav.exists(), "wrote the excerpt");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(".flac"), "{err}");
    // A span that holds reaches the ordinary missing-file error, exit 1.
    let out = f
        .command()
        .arg("excerpt")
        .arg(&missing)
        .arg("--out")
        .arg(&out_flac)
        .args(["--from=1", "--to=5"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|s| (*s).to_string()).collect()
}

/// Each case exits 2 (a usage error) with its reason, before anything is
/// read, and makes none of `never_made`.
fn assert_usage_errors(f: &Fixture, cases: &[(Vec<String>, &str)], never_made: &[&str]) {
    for (args, says) in cases {
        let out = f.command().args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(!err.contains("must-not-read.wav: "), "{args:?} read: {err}");
        for name in never_made {
            assert!(!f.0.join(name).exists(), "{args:?} made {name}");
        }
    }
}

/// `record`'s and `clock measure`'s refusals #2574 lists, and the like
/// found beside them, exit 2 before anything is read or made.
#[test]
fn record_and_clock_refusals_exit_2() {
    let f = Fixture::new("usage-record");
    let p = |name: &str| f.0.join(name).display().to_string();
    let file = format!("--file={}", p("must-not-read.wav"));
    let stop = p("stop");
    std::fs::write(&stop, "").unwrap();
    let record = |extra: &[&str]| {
        let mut a = args(&["record", &p("must-not-make"), &file]);
        a.extend(args(extra));
        a
    };
    let stop_flag = format!("--stop-file={stop}");
    let cases = [
        (record(&["--position=DU", "--seconds=0"]), "--seconds"),
        (record(&["--position=DU", "--seconds=NaN"]), "--seconds"),
        (record(&["--position=DU", "--seconds=1e300"]), "--seconds"),
        (record(&["--position=DU", "--wind-h=-1"]), "--wind-h"),
        (record(&["--position=DU", "--wind-h=inf"]), "--wind-h"),
        (record(&["--position=DU", &stop_flag]), "already there"),
        (record(&["--position=sideways"]), "--position"),
        (args(&["record", "--position=DU", &file]), "--watch NAME"),
        (args(&["clock", "measure", "--minutes=0"]), "--minutes"),
        (args(&["clock", "measure", "--minutes=1e300"]), "--minutes"),
    ];
    assert_usage_errors(&f, &cases, &["must-not-make"]);
}

/// The other commands' refusals #2574 lists, and the like found beside
/// them: a value its flag's parser refuses, flags that don't go together,
/// or a missing argument, exit 2 before anything is read or made.
#[test]
fn other_refusals_exit_2() {
    let f = Fixture::new("usage-other");
    let p = |name: &str| f.0.join(name).display().to_string();
    let wav = p("must-not-read.wav");
    let library = p("no-library");
    let root = f.0.display().to_string();
    let watches = |extra: &[&str]| {
        let mut a = args(&["watches", "new", "Pepsi", "--library", &library]);
        a.extend(args(extra));
        a
    };
    let beats = |out: &str| format!("--beats={out}");
    let cases = [
        (
            args(&["regress", &root, "--reveal"]),
            "--reveal goes with --holdout",
        ),
        (
            args(&["regress", &root, "--holdout", "--smoke"]),
            "--holdout runs alone",
        ),
        (
            args(&["regress", &root, "--fetch-only", "--json"]),
            "--fetch-only reads no take",
        ),
        (
            args(&["session", "--init", &root, &root]),
            "--init takes one folder",
        ),
        (args(&["session", "--settle=-1", &wav]), "--settle"),
        (watches(&["--field", "no label"]), "LABEL=VALUE"),
        (watches(&["--field", " =value"]), "a field needs a label"),
        (watches(&["--bph", "5"]), "--bph"),
        (watches(&["--lift", "500"]), "--lift"),
        (args(&["synth"]), "synth needs OUT"),
        (
            args(&["analyze", &wav, &beats(&wav)]),
            "the recording being read",
        ),
        (
            args(&[
                "analyze",
                &wav,
                &beats(&p("same.csv")),
                &format!("--windows={}", p("same.csv")),
            ]),
            "both name",
        ),
    ];
    assert_usage_errors(&f, &cases, &["no-library", "same.csv"]);
}

/// The same flags with values they take reach the input, which fails as
/// before: exit 1, so a script still tells the input failing from a usage
/// error (#2574).
#[test]
fn accepted_flag_values_reach_the_input_and_exit_1() {
    let f = Fixture::new("accepted");
    let p = |name: &str| f.0.join(name).display().to_string();
    let wav = p("missing.wav");
    let cases: Vec<Vec<String>> = vec![
        vec![
            "record".into(),
            p("take"),
            format!("--file={wav}"),
            "--position=9H".into(),
            "--seconds=5".into(),
            "--wind-h=0".into(),
            format!("--stop-file={}", p("stop")),
        ],
        vec!["session".into(), "--settle=0".into(), wav.clone()],
        vec!["session".into(), "--init".into(), p("not-a-folder")],
        vec![
            "regress".into(),
            p("not-a-folder"),
            "--holdout".into(),
            "--reveal".into(),
        ],
        vec![
            "analyze".into(),
            wav.clone(),
            format!("--beats={}", p("beats.csv")),
        ],
    ];
    for args in cases {
        let out = f.command().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
    }
}
