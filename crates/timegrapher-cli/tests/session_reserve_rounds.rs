//! A Power Reserve run through several positions kept before its hours
//! were read over whole rounds (#3430, Norm 263's acceptance 11):
//! `session` reads them again from the take, never shows those it kept,
//! and writes nothing into it.
use std::{path::PathBuf, process::Command};
use timegrapher_core::power_reserve::{cycle::Cycle, rounds, Ending, Heard, Results, FILE};
use timegrapher_core::session::Position;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tg(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn an_old_cycled_runs_hours_are_read_again_never_shown() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-old-hours-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("take.wav");
    tg(&["synth", wav.to_str().unwrap(), "--duration=100", "--rate=4"]);
    let session = "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nsettle_s = 0\n";
    std::fs::write(dir.0.join("session.toml"), session).unwrap();

    // Dial Up and Dial Down in turn, 5 s to settle and 15 s in each.
    let both = ["DU", "DD"].map(|p| Position::parse(p).unwrap());
    let mut cycle = Cycle::start(&both, 5.0, 15.0, 0.0).unwrap();
    for k in 1..5 {
        cycle.turned(20.0 * f64::from(k), 20.0 * f64::from(k));
    }
    let heard = Heard {
        first_s: Some(0.0),
        last_s: Some(99.0),
        pauses: Vec::new(),
        lost: Vec::new(),
    };
    let mut old = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    cycle.keep(&mut old);
    let mut text: serde_json::Value = serde_json::from_str(&old.to_json()).unwrap();
    text["hours"] = serde_json::json!([{ "hour": 0, "span_s": 99.0, "rate_s_per_day": 6.0,
        "amplitude_deg": 279.6, "beat_error_ms": 0.1, "read_s": 90.0 }]);
    let text = text.to_string();
    let file = dir.0.join(FILE);
    std::fs::write(&file, &text).unwrap();

    let folder = dir.0.to_str().unwrap();
    let json = tg(&["session", folder, "--json"]);
    let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
    let run = &doc["power_reserve"];
    assert_eq!(run["hours_read"], "whole_rounds");
    let rate = run["hours"][0]["rate_s_per_day"].as_f64().unwrap();
    assert!((rate - 4.0).abs() < 1.0, "{rate}");
    assert!(!json.contains("279.6"), "the kept hour shown");
    let said = tg(&["session", folder]);
    assert!(said.contains("mean of 2 positions"), "{said}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        text,
        "the take changed"
    );

    // Its sound gone, they can't be read again: left out, and said so.
    let gone = Results::from_json(&text).unwrap();
    assert!(gone.hours.is_empty());
    assert_eq!(gone.hours_words().as_deref(), Some(rounds::OLD_HOURS));
}
