//! A take recorded on Auto is read on Auto (Peter, 26 Nov 2026, on
//! #2357): its recorder's `session.json` writes `bph` null, so the rate
//! its `session.toml` keeps is the one Auto guessed. `session` and
//! `analyze` read it on Auto and say so, and `--bph` still sets the rate.
//! One kept without its sound names the rate its beats were read at.
use std::{path::Path, path::PathBuf, process::Command};
use timegrapher_core::analysis_take;

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("tg-on-auto-{name}-{}", std::process::id()));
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

fn json(args: &[&str]) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", std::env::temp_dir())
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A take folder: 40 s of a balance at 17,570 bph, a session file that
/// keeps 17,280, and a recorder's `session.json` with `bph` (JSON).
fn take(dir: &Path, bph: &str) -> (String, String) {
    let wav = dir.join("take.wav").to_string_lossy().into_owned();
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(["synth", &wav, "--duration=40", "--bph=17570", "--rate=0"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    std::fs::write(
        dir.join("session.toml"),
        "bph = 17280\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let record = format!(r#"{{"watch": "", "position": "DU", "lift_deg": 52.0, "bph": {bph}}}"#);
    std::fs::write(dir.join("session.json"), record).unwrap();
    (dir.to_string_lossy().into_owned(), wav)
}

#[test]
fn a_take_recorded_on_auto_is_read_and_said_on_auto() {
    let dir = Dir::new("auto");
    let (take, wav) = take(&dir.0, "null");
    let doc = json(&["session", &take, "--json"]);
    assert!(doc["input"]["settings"]["bph"].is_null(), "{doc}");
    let r = &doc["readings"][0];
    assert!(r["bph_set"].is_null(), "{r}");
    assert!(r["rate_s_per_day"].is_null(), "{r}");
    let a = json(&["analyze", &wav, "--json"]);
    assert!(a["bph_set"].is_null(), "{a}");
    assert!(a["rate_s_per_day"].is_null(), "{a}");
    let out = dir.0.join("long-out").to_string_lossy().into_owned();
    let long = json(&["long", &take, "--out", &out, "--json"]);
    assert!(long["input"]["settings"]["bph"].is_null(), "{long}");
    // `--bph` sets the rate.
    let doc = json(&["session", &take, "--bph=18000", "--json"]);
    assert_eq!(doc["input"]["settings"]["bph"], 18000);
    assert_eq!(doc["readings"][0]["bph_set"], 18000);
    // A calibre's rate set aside is said to leave it on Auto, whatever rate
    // the session file keeps (#2321).
    let file = dir.0.join("session.toml");
    let kept = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("calibre = \"IWC 9520\"\n{kept}")).unwrap();
    let doc = json(&["session", &take, "--json"]);
    let notes = doc["input"]["settings"]["calibre_notes"].to_string();
    assert!(notes.contains("takes are read on Auto"), "{notes}");
}

#[test]
fn a_take_recorded_at_a_set_rate_is_read_at_it() {
    let dir = Dir::new("set");
    let (take, wav) = take(&dir.0, "17280");
    let doc = json(&["session", &take, "--json"]);
    assert_eq!(doc["input"]["settings"]["bph"], 17280);
    assert_eq!(doc["readings"][0]["bph_set"], 17280);
    assert_eq!(json(&["analyze", &wav, "--json"])["bph_set"], 17280);
    let out = dir.0.join("long-out").to_string_lossy().into_owned();
    let long = json(&["long", &take, "--out", &out, "--json"]);
    assert_eq!(long["input"]["settings"]["bph"], 17280, "{long}");
}

/// A take kept without its sound is said to be read at the rate its beats
/// were read at, whatever its session file, its calibre or `--bph` says
/// (#4140).
#[test]
fn a_take_without_its_sound_names_the_rate_its_beats_were_read_at() {
    let dir = Dir::new("kept");
    take(&dir.0, "17570");
    let file = dir.0.join("session.toml");
    let entry = "\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    std::fs::write(&file, format!("bph = 17570\n{entry}")).unwrap();
    let plan = analysis_take::plan_keep(&dir.0, &Default::default()).unwrap();
    let kept = analysis_take::write_kept(&dir.0, &plan, "test".into(), |_| {}).unwrap();
    let _kept = Dir(kept.clone());
    let at = kept.to_string_lossy().into_owned();
    let before = json(&["session", &at, "--json"])["readings"][0].clone();
    assert_eq!(before["bph_set"], 17_570, "{before}");
    let rate = |r: &serde_json::Value| r["measurement"]["rate_s_per_day"].clone();
    assert!(rate(&before).is_number(), "{before}");
    for (set, more) in [
        ("bph = 21600\ncalibre = \"2824-2\"\n", &[][..]),
        ("calibre = \"2824-2\"\n", &[]),
        ("bph = 17570\n", &["--bph=21600"]),
    ] {
        std::fs::write(
            kept.join("session.toml"),
            format!("audio = false\n{set}{entry}"),
        )
        .unwrap();
        let doc = json(&[&["session", &at, "--json"], more].concat());
        let (r, settings) = (&doc["readings"][0], &doc["input"]["settings"]);
        assert_eq!(settings["bph"], 17_570, "{set}: {settings}");
        for of in ["bph", "bph_set", "bph_set_from"] {
            assert_eq!(r[of], before[of], "{set}: {of}");
        }
        assert_eq!(rate(r), rate(&before), "{set}");
        let notes = settings["calibre_notes"].to_string();
        assert!(!notes.contains("21600"), "{notes}");
        assert_eq!(
            notes.contains("the ETA 2824-2 beats at 28800 bph; this is read at 17570"),
            set.contains("2824-2"),
            "{notes}"
        );
    }
    // The same rate given is the one given, and with none set it is on Auto.
    let doc = json(&["session", &at, "--bph=17570", "--json"]);
    assert_eq!(doc["readings"][0]["bph_set_from"], "typed", "{doc}");
    let none = format!("audio = false\n{entry}");
    std::fs::write(kept.join("session.toml"), none).unwrap();
    let doc = json(&["session", &at, "--json"]);
    assert!(doc["input"]["settings"]["bph"].is_null(), "{doc}");
    assert!(doc["readings"][0]["bph_set"].is_null(), "{doc}");
}
