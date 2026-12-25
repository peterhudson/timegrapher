//! Catalogue discovery/analysis resolution without decoding audio or opening devices.
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Command, Output};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tg-custom-calibres-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("calibres.json"), json!({
            "schema":"timegrapher.user-calibres/1",
            "custom":[{"name":"Bench 44","aliases":["Workshop-A"],"bph":21600,"lift_angle_deg":44.0,"escape_teeth":20,"wheels":[{"name":"third wheel","period_s":123.0}]}],
            "wheels":[{"calibre":"Rolex 3235","name":"third wheel","period_s":241.0}],
        }).to_string()).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .env("TIMEGRAPHER_CONFIG_DIR", &self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn missing(&self) -> String {
        self.0.join("missing.wav").to_string_lossy().into_owned()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn custom_calibre_discovery_and_direct_commands_accept_the_same_alias() {
    let fixture = Fixture::new();
    let discovery = fixture.run(&["calibres", "workshop a", "--json"]);
    assert!(
        discovery.status.success(),
        "{}",
        String::from_utf8_lossy(&discovery.stderr)
    );
    let doc: Value = serde_json::from_slice(&discovery.stdout).unwrap();
    assert_eq!(doc["custom"][0]["name"], "Bench 44");
    assert_eq!(doc["custom"][0]["bph"], 21600);
    assert_eq!(doc["custom"][0]["lift_angle_deg"], 44.0);
    assert_eq!(doc["custom"][0]["escape_teeth"], 20);
    assert!(doc["slots"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["name"] == "third wheel" && s["period_s"] == 123.0));
    let missing = fixture.missing();
    for command in ["analyze", "long", "series"] {
        for name in ["Bench 44", "workshop a"] {
            let out = fixture.run(&[command, &missing, "--calibre", name, "--json"]);
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success());
            assert!(error.contains(&missing), "{command}/{name}: {error}");
            assert!(!error.contains("not in the"), "{command}/{name}: {error}");
        }
    }
}

#[test]
fn catalogue_errors_precede_audio_but_no_calibre_keeps_default_path() {
    let fixture = Fixture::new();
    let missing = fixture.missing();
    for command in ["analyze", "long", "series"] {
        let out = fixture.run(&[command, &missing, "--calibre", "__unknown_calibre__"]);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        assert!(
            error.contains("--calibre") && error.contains("calibres --search"),
            "{error}"
        );
        assert!(!error.contains(&missing), "{error}");
    }
    std::fs::write(fixture.0.join("calibres.json"), "not JSON").unwrap();
    for command in ["analyze", "long", "series"] {
        let out = fixture.run(&[command, &missing, "--calibre", "ETA 2824-2"]);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        assert!(error.contains("calibres.json"), "{command}: {error}");
        assert!(!error.contains(&missing), "{error}");
        let out = fixture.run(&[command, &missing]);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(&missing), "{command}: {error}");
        assert!(!error.contains("calibres.json"), "{error}");
    }
    std::fs::remove_file(fixture.0.join("calibres.json")).unwrap();
    for command in ["analyze", "long", "series"] {
        let out = fixture.run(&[command, &missing, "--calibre", "ETA 2824-2"]);
        assert!(String::from_utf8_lossy(&out.stderr).contains(&missing));
    }
}

/// A calibre whose escapement is not a Swiss lever says so on its own
/// line, in core's words (#1872): for a co-axial, how its takes are read
/// (beta, #2313).
#[test]
fn a_co_axial_calibre_says_how_it_is_read() {
    let fixture = Fixture::new();
    let out = fixture.run(&["calibres", "Omega 2500"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    let sentence = timegrapher_core::calibres::find("Omega 2500")
        .and_then(|c| c.escapement.as_ref())
        .unwrap()
        .sentence();
    assert!(text.lines().any(|l| l == sentence), "{text}");
    assert_eq!(sentence, timegrapher_core::calibres::COAXIAL_SENTENCE);
    assert!(!text.contains("not supported yet"), "{text}");
    let other = fixture.run(&["calibres", "ETA 2824-2"]);
    assert!(!String::from_utf8_lossy(&other.stdout).contains("not supported yet"));
}

/// Every command a calibre's name can be typed in, given "861".
fn typing_861<'a>(missing: &'a str, take: &'a str, lib: &'a str) -> Vec<Vec<&'a str>> {
    vec![
        vec!["calibres", "861"],
        vec!["calibres", "861", "--json"],
        vec!["train", "--calibre", "861"],
        vec!["analyze", missing, "--calibre", "861"],
        vec!["profile", missing, "--calibre", "861"],
        vec!["shape", missing, "--calibre", "861"],
        vec!["long", missing, "--calibre", "861"],
        vec!["series", missing, "--calibre", "861"],
        vec!["session", take, "--calibre", "861"],
        vec![
            "record",
            take,
            "--file",
            missing,
            "--position",
            "DU",
            "--calibre",
            "861",
        ],
        vec![
            "watches",
            "new",
            "Other",
            "--library",
            lib,
            "--calibre",
            "861",
        ],
        vec![
            "watches",
            "edit",
            "Mine",
            "--library",
            lib,
            "--calibre",
            "861",
        ],
    ]
}

/// A name several calibres share is refused by every command one can be
/// typed in, with those it names, and no watch is given one of them
/// (#4262). A session file's is still read, with a note, and the user's
/// own calibre of the name is still theirs.
#[test]
fn a_calibre_name_several_share_is_refused_wherever_it_is_typed() {
    let fixture = Fixture::new();
    let lib = fixture.0.join("library").to_string_lossy().into_owned();
    let ok = |args: &[&str]| {
        let out = fixture.run(args);
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{args:?}: {error}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let watch = || -> Value {
        let shown = ok(&["watches", "show", "Mine", "--library", &lib, "--json"]);
        serde_json::from_str(&shown).unwrap()
    };
    ok(&["watches", "new", "Mine", "--library", &lib]);
    let take = fixture.0.join("take");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join("session.toml"),
        "calibre=\"861\"\n[[recording]]\nfile=\"missing.wav\"\nposition=\"DU\"\n",
    )
    .unwrap();
    let (missing, take) = (fixture.missing(), take.to_string_lossy().into_owned());
    let typed = typing_861(&missing, &take, &lib);
    let why = "'861' names more than one calibre: Lanco 861 and Omega 861. \
               Give the full name of one.";
    for args in &typed {
        let out = fixture.run(args);
        let error = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {error}");
        assert!(error.trim_end().ends_with(why), "{args:?}: {error}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    assert!(watch()["calibre"].is_null());
    let from_file = fixture.run(&["session", &take]);
    let error = String::from_utf8_lossy(&from_file.stderr);
    assert!(error.contains("'861' is read as Lanco 861."), "{error}");
    assert!(error.contains("missing.wav"), "{error}");
    // The full name is taken, and so is the user's own calibre's name.
    let edit = |calibre| {
        ok(&[
            "watches",
            "edit",
            "Mine",
            "--library",
            &lib,
            "--calibre",
            calibre,
        ])
    };
    edit("omega 861");
    let w = watch();
    assert_eq!(
        (&w["calibre"], &w["bph"], &w["lift_deg"]),
        (&json!("Omega 861"), &json!(21600), &json!(50.0))
    );
    std::fs::write(
        fixture.0.join("calibres.json"),
        json!({
            "schema":"timegrapher.user-calibres/1","wheels":[],
            "custom":[{"name":"Bench 45","aliases":["861"],"bph":21600,"lift_angle_deg":45.0,"wheels":[]}],
        })
        .to_string(),
    )
    .unwrap();
    edit("861");
    assert_eq!(watch()["calibre"], "Bench 45");
}
