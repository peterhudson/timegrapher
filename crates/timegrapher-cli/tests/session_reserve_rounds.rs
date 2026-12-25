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

/// A take that lost 40 s of sound reads alike by the file kept before
/// #3735, on the clock that ran on through it, and by one kept in the
/// sound's own seconds; the old file stays as it was.
#[test]
fn a_run_kept_before_with_sound_lost_reads_as_one_kept_now() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-old-times-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("take.wav");
    tg(&["synth", wav.to_str().unwrap(), "--duration=100", "--rate=4"]);
    let session = "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nsettle_s = 0\n";
    std::fs::write(dir.0.join("session.toml"), session).unwrap();
    let record = r#"{"sample_rate": 48000, "duration_s": 100.0,
        "breaks": [{"frame": 480000, "audio_s": 10.0, "gap_s": 40.0}]}"#;
    std::fs::write(dir.0.join("session.json"), record).unwrap();

    // Dial Up and Dial Down in turn, the loss in the first visit.
    let kept = |lost_s: f64| {
        let both = ["DU", "DD"].map(|p| Position::parse(p).unwrap());
        let mut cycle = Cycle::start(&both, 5.0, 15.0, 0.0).unwrap();
        for k in 1..5 {
            let t = 20.0 * f64::from(k) + lost_s;
            cycle.turned(t, t);
        }
        let heard = Heard {
            first_s: Some(0.0),
            last_s: Some(99.0 + lost_s),
            pauses: Vec::new(),
            lost: Vec::new(),
        };
        let mut r = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
        cycle.keep(&mut r);
        // True seconds, the same whichever clock the rest is on.
        r.run_s = 139.0;
        r
    };
    let (old, new) = (kept(40.0), kept(0.0).on_sound(|s| s));
    let file = dir.0.join(FILE);
    let read = |r: &Results| -> serde_json::Value {
        std::fs::write(&file, r.to_json()).unwrap();
        let json = tg(&["session", dir.0.to_str().unwrap(), "--json"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r.to_json());
        serde_json::from_str(&json).unwrap()
    };
    let now = read(&new);
    let visits = &now["power_reserve"]["cycle"]["visits"];
    assert_eq!(visits[1]["from_s"], 20.0);
    assert_eq!(now["power_reserve"]["times"], "sound");
    assert_eq!(read(&old), now);
}

/// A run's take moved to a watch with another lift angle gives its hours at
/// that one, as its readings are, whether its file says the lift they were
/// read at or, kept before it did, `session.json` does; back at its own, the
/// file's hours stand. Nothing is written into it, and where its sound can't
/// be read the old hours are left out, never shown (#4289).
#[test]
fn a_moved_runs_hours_are_read_at_the_lift_of_its_watch_now() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-moved-lift-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("take.wav");
    tg(&["synth", wav.to_str().unwrap(), "--duration=100", "--rate=4"]);
    let at_lift = |lift: f64| {
        let session = format!(
            "bph = 28800\nlift = {lift}\n\n[[recording]]\nfile = \"take.wav\"\n\
             position = \"DU\"\nsettle_s = 0\n"
        );
        std::fs::write(dir.0.join("session.toml"), session).unwrap();
    };
    let heard = Heard {
        first_s: Some(0.0),
        last_s: Some(99.0),
        pauses: Vec::new(),
        lost: Vec::new(),
    };
    let kept = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    let mut kept: serde_json::Value = serde_json::from_str(&kept.to_json()).unwrap();
    kept["hours"] = serde_json::json!([{ "hour": 0, "span_s": 99.0, "rate_s_per_day": 6.0,
        "amplitude_deg": 279.6, "beat_error_ms": 0.1, "read_s": 90.0 }]);
    let lever = |lift: f64| serde_json::json!({ "lift_deg": lift, "escapement": "swiss lever" });
    let file = dir.0.join(FILE);
    let record = dir.0.join("session.json");
    let read = || -> serde_json::Value {
        let json = tg(&["session", dir.0.to_str().unwrap(), "--json"]);
        serde_json::from_str(&json).unwrap()
    };
    for says in [true, false] {
        match says {
            true => kept["read_at"] = lever(52.0),
            false => {
                kept.as_object_mut().unwrap().remove("read_at");
                std::fs::write(&record, r#"{"lift_deg": 52.0}"#).unwrap();
            }
        }
        let text = kept.to_string();
        std::fs::write(&file, &text).unwrap();
        at_lift(38.0);
        let doc = read();
        let run = &doc["power_reserve"];
        assert_eq!(run["read_at"], lever(38.0));
        let hour = run["hours"][0]["amplitude_deg"].as_f64().unwrap();
        let reading = doc["readings"][0]["measurement"]["amplitude_deg"].as_f64();
        let reading = reading.expect("the take's amplitude");
        assert!(
            (hour - reading).abs() < 2.0 && hour < 230.0,
            "{hour} {reading}"
        );
        let step = timegrapher_core::plan::run_down::open(0, &dir.0).unwrap();
        assert_eq!(step.hours[0].amplitude_deg, Some(hour), "the run-down's");
        at_lift(52.0);
        let back = &read()["power_reserve"];
        assert_eq!(back["read_at"], lever(52.0));
        assert_eq!(back["hours"][0]["amplitude_deg"], 279.6);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
    at_lift(38.0);
    std::fs::remove_file(&wav).unwrap();
    let gone = timegrapher_core::power_reserve::read_whole(&dir.0).unwrap();
    assert!(gone.unwrap().hours.is_empty());
}

/// A run's take is opened whole for its calibre's escapement and lift angle,
/// as `session` reads it, where its session file names only the calibre, and
/// its hours read again where they were read for another escapement.
#[test]
fn a_run_opened_whole_is_read_with_its_calibre() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-run-calibre-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("take.wav");
    tg(&[
        "synth",
        wav.to_str().unwrap(),
        "--duration=30",
        "--bph=21600",
    ]);
    let session =
        "calibre = \"Omega 3861\"\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n";
    std::fs::write(dir.0.join("session.toml"), session).unwrap();
    // Its run, kept as a lever's at the same lift angle.
    let heard = Heard {
        first_s: Some(0.0),
        last_s: Some(29.0),
        pauses: Vec::new(),
        lost: Vec::new(),
    };
    let mut kept = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    kept.read_at = Some(timegrapher_core::power_reserve::ReadAt {
        lift_deg: 38.0,
        escapement: Default::default(),
    });
    std::fs::write(dir.0.join(FILE), kept.to_json()).unwrap();
    let (_, ctx, _) = timegrapher_core::plan::run_down::whole_take(&dir.0).unwrap();
    let now = &ctx.settings.stream.analysis.amplitude;
    assert_eq!(
        now.escapement,
        timegrapher_core::escapement::Escapement::CoAxial
    );
    let doc = tg(&["session", dir.0.to_str().unwrap(), "--json"]);
    let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
    assert_eq!(doc["lift_deg"], now.lift_deg);
    let said = &doc["power_reserve"]["read_at"];
    assert_eq!(said["escapement"], "co-axial", "read again for it");
}
