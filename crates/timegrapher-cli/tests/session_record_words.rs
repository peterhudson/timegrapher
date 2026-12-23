//! What `record` and `session` say of a take (#3475): the sound recorded,
//! a path that isn't there, a finding's whole take and the clock.
use std::{fs, path::PathBuf, process::Command};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("otg-words-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The exit code, stdout and stderr.
fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", std::env::temp_dir())
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn ok(args: &[&str]) -> String {
    let (code, out, err) = run(args);
    assert_eq!(code, Some(0), "{args:?}: {err}");
    out
}

/// 34 s of a watch, written to `file`.
fn synth(file: &str) {
    ok(&["synth", file, "--duration=34"]);
}

/// A file shorter than the time asked for (120 s by default) is recorded
/// for as long as it lasts, and one longer for the time asked.
#[test]
fn record_gives_the_seconds_it_recorded() {
    let dir = Dir::new("record");
    let path = |n: &str| dir.0.join(n).to_string_lossy().into_owned();
    let file = format!("--file={}", path("in.wav"));
    synth(&path("in.wav"));
    for (name, asked, want) in [("all", None, 34.0), ("part", Some("--seconds=30"), 30.0)] {
        let folder = path(name);
        let args = ["record", &folder, "--position=DU", &file];
        let args: Vec<&str> = args.into_iter().chain(asked).collect();
        let text = ok(&args);
        let said = format!("Position     DU for {want:.0} s, ");
        assert!(text.contains(&said), "{name}: {text}");
        let json = ok(&[&args[..], &["--json"]].concat());
        let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(doc["seconds"], want, "{name}");
        let asked = if asked.is_some() { 30.0 } else { 120.0 };
        assert_eq!(doc["input"]["settings"]["seconds"], asked, "{name}");
    }
}

/// A path that doesn't exist is said not to be there, whatever its name.
#[test]
fn session_says_a_path_is_not_there() {
    let dir = Dir::new("missing");
    for name in ["nope", "take_DU.wav"] {
        let path = dir.0.join(name).to_string_lossy().into_owned();
        let (code, _, err) = run(&["session", &path]);
        assert_eq!(code, Some(1), "{err}");
        assert!(err.contains(&format!("{path}: ")), "{err}");
        assert!(!err.contains("no position"), "{err}");
    }
}

/// A finding about the whole take names its position alone, or with the
/// stretch read; the text says which readings the sound card's clock is
/// corrected in.
#[test]
fn a_session_of_a_whole_take_reads_plainly() {
    let dir = Dir::new("whole");
    synth(&dir.0.join("take.wav").to_string_lossy());
    let folder = dir.0.to_string_lossy().into_owned();
    let session = |times: &str| {
        let text = format!(
            "card_ppm_fast = 10.0\nsettle_s = 0\n\n[[recording]]\nfile = \".\"\n\
             position = \"DU\"\n{times}"
        );
        fs::write(dir.0.join("session.toml"), text).unwrap();
        let doc: serde_json::Value =
            serde_json::from_str(&ok(&["session", &folder, "--json"])).unwrap();
        let short = (doc["report"]["findings"].as_array().unwrap().iter())
            .find(|f| f["code"] == "measurement_short")
            .unwrap_or_else(|| panic!("no short finding: {}", doc["report"]["findings"]));
        short["evidence"].as_str().unwrap().to_string()
    };
    let evidence = session("");
    assert!(evidence.contains("Dial Up (DU)"), "{evidence}");
    assert!(!evidence.contains("(."), "{evidence}");
    assert!(!evidence.contains("()"), "{evidence}");
    let evidence = session("wind_h = 24\n");
    assert!(
        evidence.contains("Dial Up (DU) (24 h after winding)"),
        "{evidence}"
    );
    let evidence = session("wind_h = 24\nstart_s = 0\nend_s = 33\n");
    assert!(
        evidence.contains("Dial Up (DU) (0–33 s, 24 h after winding)"),
        "{evidence}"
    );
    let text = ok(&["session", &folder]);
    assert!(
        text.contains("corrected in every reading not marked (card clock)."),
        "{text}"
    );
    let report = text.lines().find_map(|l| l.strip_prefix("Report "));
    let html = fs::read_to_string(report.expect(&text).trim()).unwrap();
    assert!(
        html.contains("corrected in every reading not marked card clock."),
        "{html}"
    );
}
