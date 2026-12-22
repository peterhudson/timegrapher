//! A typed beat rate (#2224): any whole rate from 12,000 to 72,000 bph is
//! read against as set, outside that range it is refused with the range,
//! and every document says where the set rate came from (`bph_set_from`).
use std::{path::Path, path::PathBuf, process::Command};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("tg-typed-{name}-{}", std::process::id()));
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

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", std::env::temp_dir())
        .args(args)
        .output()
        .unwrap()
}

fn json(args: &[&str]) -> serde_json::Value {
    let out = run(args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A 40 s synthetic balance at 17,570 bph, on time.
fn balance(dir: &Path) -> String {
    let wav = dir.join("take.wav").to_string_lossy().into_owned();
    let out = run(&["synth", &wav, "--duration=40", "--bph=17570", "--rate=0"]);
    assert!(out.status.success(), "{out:?}");
    wav
}

#[test]
fn a_typed_rate_is_read_against_as_set() {
    let dir = Dir::new("read");
    let wav = balance(&dir.0);
    let at = |bph: &str| json(&["analyze", &wav, &format!("--bph={bph}"), "--json"]);
    let exact = at("17570");
    let one_up = at("17571");
    // (17570 / 17571 − 1) × 86,400 = −4.9 s/d; the amplitude does not move.
    let rate = |d: &serde_json::Value| d["rate_s_per_day"].as_f64().unwrap();
    assert!(rate(&exact).abs() < 0.05, "{}", rate(&exact));
    assert!((rate(&one_up) + 4.917).abs() < 0.05, "{}", rate(&one_up));
    assert_eq!(exact["amplitude_deg"], one_up["amplitude_deg"]);
    assert_eq!(exact["bph"], 17570);
    assert_eq!(exact["bph_set"], 17570);
    assert_eq!(exact["bph_set_from"], "typed");
    assert!(exact["caveats"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["code"] != "off_standard_rate"));
    // A standard rate given says so; on Auto there is none to say.
    assert_eq!(at("18000")["bph_set_from"], "standard");
    let auto = json(&["analyze", &wav, "--json"]);
    assert!(auto["bph_set"].is_null());
    assert!(auto.get("bph_set_from").is_none(), "{auto}");
}

#[test]
fn a_rate_outside_the_range_or_with_a_decimal_is_refused() {
    let dir = Dir::new("refuse");
    let wav = dir.0.join("never-read.wav").to_string_lossy().into_owned();
    for bph in ["11999", "72001", "0", "8000", "17570.5", "17570.0"] {
        let out = run(&["analyze", &wav, &format!("--bph={bph}")]);
        assert_eq!(out.status.code(), Some(2), "{bph}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("beat rate must be a whole number from 12000 to 72000 bph"),
            "{bph}: {err}"
        );
    }
    for bph in ["12000", "72000"] {
        let out = run(&["analyze", &wav, &format!("--bph={bph}")]);
        // Past the flag, to the missing file.
        assert_eq!(out.status.code(), Some(1), "{bph}: {out:?}");
    }
}

#[test]
fn a_session_file_says_its_rate_is_the_sessions() {
    let dir = Dir::new("session");
    balance(&dir.0);
    let manifest = dir.0.join("session.toml");
    std::fs::write(
        &manifest,
        "bph = 17570\nlift = 52\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let take = dir.0.to_string_lossy().into_owned();
    let doc = json(&["session", &take, "--json"]);
    let r = &doc["readings"][0];
    assert_eq!(r["bph_set"], 17570);
    assert_eq!(r["bph_set_from"], "session");
    assert!(r["measurement"]["rate_s_per_day"].as_f64().unwrap().abs() < 0.05);
    // Given on the command line too, it is the flag's (the two agree).
    let doc = json(&["session", &take, "--bph=17570", "--json"]);
    assert_eq!(doc["readings"][0]["bph_set_from"], "typed");
}

#[test]
fn a_session_file_outside_the_range_is_refused_and_left_as_it_is() {
    let dir = Dir::new("session-out");
    balance(&dir.0);
    let manifest = dir.0.join("session.toml");
    let text = "bph = 10800\nlift = 52\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n";
    std::fs::write(&manifest, text).unwrap();
    let take = dir.0.to_string_lossy().into_owned();
    let out = run(&["session", &take, "--json"]);
    assert!(!out.status.success(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("session.toml"), "{err}");
    assert!(err.contains("bph"), "{err}");
    assert!(err.contains("from 12000 to 72000"), "{err}");
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), text);
    // `analyze` of a file it lists says the same beside the file's own
    // reading, or refuses: either way, never at 10,800.
    let wav = dir.0.join("take.wav").to_string_lossy().into_owned();
    let out = run(&["analyze", &wav, "--json"]);
    if out.status.success() {
        let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_ne!(doc["bph_set"], 10800, "{doc}");
    }
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), text);
}

#[test]
fn a_calibre_rate_outside_the_range_is_heard_and_said() {
    let dir = Dir::new("calibre-aside");
    let wav = dir.0.join("take.wav").to_string_lossy().into_owned();
    let out = run(&["synth", &wav, "--duration=40", "--bph=18000", "--rate=0"]);
    assert!(out.status.success(), "{out:?}");
    let out = run(&["analyze", &wav, "--calibre=IWC 9520", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.lines().any(|l| l
            == "note: the IWC 9520's beat rate of 8000 bph is set aside, \
                outside 12000 to 72000 bph, so this take is read on Auto"),
        "{err}"
    );
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(doc["bph_set"].is_null(), "{doc}");
    assert!(doc.get("bph_set_from").is_none());
    assert_eq!(doc["bph"], 18000);
    let out = run(&["analyze", &wav, "--calibre=IWC 9520"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.lines().any(|l| l
            == "Set rate     the IWC 9520's beat rate of 8000 bph is set aside, \
                outside 12000 to 72000 bph, so this take is read on Auto"),
        "{text}"
    );
}

#[test]
fn a_session_with_a_calibre_rate_outside_the_range_says_so() {
    let dir = Dir::new("session-calibre-aside");
    let wav = dir.0.join("take.wav").to_string_lossy().into_owned();
    let out = run(&["synth", &wav, "--duration=40", "--bph=18000", "--rate=0"]);
    assert!(out.status.success(), "{out:?}");
    std::fs::write(
        dir.0.join("session.toml"),
        "calibre = \"IWC 9520\"\nlift = 40\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let take = dir.0.to_string_lossy().into_owned();
    let doc = json(&["session", &take, "--json"]);
    assert!(doc["readings"][0]["bph_set"].is_null(), "{doc}");
    let notes = doc["input"]["settings"]["calibre_notes"]
        .as_array()
        .unwrap();
    assert!(
        notes.iter().any(|n| n
            == "the IWC 9520's beat rate of 8000 bph is set aside, outside 12000 to 72000 bph, \
                so the session's takes are read on Auto"),
        "{notes:?}"
    );
}

fn record(folder: &Path, wav: &str, extra: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", std::env::temp_dir())
        .args(["record", folder.to_str().unwrap(), "--file", wav])
        .args(["--seconds", "35", "--json", "--position", "DU"])
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn a_record_check_says_where_its_rate_came_from() {
    let dir = Dir::new("record-from");
    let wav = dir.0.join("take.wav").to_string_lossy().into_owned();
    let out = run(&["synth", &wav, "--duration=40", "--bph=18000", "--rate=0"]);
    assert!(out.status.success(), "{out:?}");
    let check = |folder: &str, extra: &[&str]| {
        let out = record(&dir.0.join(folder), &wav, extra);
        assert!(out.status.success(), "{out:?}");
        let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        doc["check"].clone()
    };
    let c = check("typed", &["--bph", "18001"]);
    assert_eq!(
        (c["bph_set"].clone(), c["bph_set_from"].clone()),
        (18001.into(), "typed".into())
    );
    let c = check("standard", &["--bph", "18000"]);
    assert_eq!(c["bph_set_from"], "standard");
    // The next position in that folder takes the session file's rate.
    let c = check("standard", &[]);
    assert_eq!(
        (c["bph_set"].clone(), c["bph_set_from"].clone()),
        (18000.into(), "session".into())
    );
    let c = check("auto", &[]);
    assert!(c["bph_set"].is_null(), "{c}");
    assert!(c.get("bph_set_from").is_none(), "{c}");
}

#[test]
fn a_library_watch_rate_outside_the_range_is_said_before_recording() {
    use timegrapher_core::library::{Library, Watch};
    let dir = Dir::new("record-watch-aside");
    let wav = dir.0.join("take.wav").to_string_lossy().into_owned();
    let out = run(&["synth", &wav, "--duration=40", "--bph=18000", "--rate=0"]);
    assert!(out.status.success(), "{out:?}");
    let root = dir.0.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    let mut w = Watch::new("Old");
    w.bph = Some(10_800);
    lib.add(&w).unwrap();
    drop(lib);
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", std::env::temp_dir())
        .args([
            "record",
            "--watch",
            "Old",
            "--library",
            root.to_str().unwrap(),
        ])
        .args([
            "--file",
            &wav,
            "--seconds",
            "35",
            "--json",
            "--position",
            "DU",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.lines().any(|l| l
            == "note: Old's beat rate of 10800 bph is set aside, \
                outside 12000 to 72000 bph, so this take is read on Auto"),
        "{err}"
    );
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(doc["check"]["bph_set"].is_null(), "{doc}");
    assert_eq!(doc["check"]["bph"], 18000);
}

#[test]
fn a_session_begun_on_a_calibre_rate_outside_the_range_is_left_on_auto() {
    let dir = Dir::new("init-aside");
    let wav = dir.0.join("take.wav").to_string_lossy().into_owned();
    let out = run(&["synth", &wav, "--duration=40", "--bph=18000", "--rate=0"]);
    assert!(out.status.success(), "{out:?}");
    let take = dir.0.to_string_lossy().into_owned();
    let out = run(&["session", "--init", &take, "--calibre=IWC 9520"]);
    assert!(out.status.success(), "{out:?}");
    let note = "the IWC 9520's beat rate of 8000 bph is set aside, outside 12000 to 72000 bph, \
                so the session's takes are read on Auto";
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.lines().any(|l| l == format!("note: {note}")), "{err}");
    let text = std::fs::read_to_string(dir.0.join("session.toml")).unwrap();
    assert!(
        text.lines()
            .any(|l| l
                == format!("# {note}. To set a rate, write bph = <the watch's beat rate> here.")),
        "{text}"
    );
    assert!(!text.lines().any(|l| l.starts_with("bph")), "{text}");
}

/// `session --init` given no beat rate and no calibre writes none (#3471):
/// it says the rate is found from the sound, and a 21,600 bph watch then
/// reads. One given, or a calibre's, is written.
#[test]
fn a_session_begun_with_no_beat_rate_is_left_on_auto() {
    let dir = Dir::new("init-auto");
    let wav = dir.0.join("DU.wav").to_string_lossy().into_owned();
    let out = run(&["synth", &wav, "--duration=40", "--bph=21600", "--rate=0"]);
    assert!(out.status.success(), "{out:?}");
    let folder = dir.0.to_string_lossy().into_owned();
    let file = dir.0.join("session.toml");
    let init = |extra: &[&str]| {
        let _ = std::fs::remove_file(&file);
        let out = run(&[&["session", "--init", &folder], extra].concat());
        assert!(out.status.success(), "{out:?}");
        std::fs::read_to_string(&file).unwrap()
    };
    let set = |text: &str| {
        text.lines()
            .find(|l| l.starts_with("bph"))
            .map(str::to_string)
    };
    assert_eq!(set(&init(&["--bph=18000"])).as_deref(), Some("bph = 18000"));
    let cal = init(&["--calibre=Seiko NH35A"]);
    assert_eq!(set(&cal).as_deref(), Some("bph = 21600"));
    let text = init(&[]);
    assert_eq!(set(&text), None, "{text}");
    assert!(
        text.contains("# bph = <the watch's beat rate>  # left out, it is found from the sound"),
        "{text}"
    );
    let out = run(&["session", &folder, "--no-shape", "--no-cycles", "--json"]);
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let r = &doc["readings"][0];
    assert_eq!(r["bph"], 21600);
    assert!(r["bph_set"].is_null(), "{r}");
    assert_eq!(r["measurement"]["watch_heard"], true);
}
