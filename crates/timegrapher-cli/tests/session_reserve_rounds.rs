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
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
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
            one_side: false,
            pauses: Vec::new(),
            lost: Vec::new(),
            covered: Vec::new(),
            clear_s: None,
            hidden: Vec::new(),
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
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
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
    // What this version can't read there counts as not known, so
    // `session.json` says it, and the run is read all the same.
    at_lift(38.0);
    let later = [
        serde_json::json!({ "lift_deg": 52.0, "escapement": "detent" }),
        serde_json::json!({ "lift_deg": 38.0 }),
        serde_json::json!("52"),
    ];
    for odd in later {
        kept["read_at"] = odd;
        std::fs::write(&file, kept.to_string()).unwrap();
        assert_eq!(read()["power_reserve"]["read_at"], lever(38.0));
    }
    std::fs::remove_file(&wav).unwrap();
    let gone = timegrapher_core::power_reserve::read_whole(&dir.0).unwrap();
    let gone = gone.unwrap();
    assert!(gone.hours.is_empty() && gone.read_at.is_none());
}

/// A run recorded into a folder of its own, its sound in a folder inside,
/// has its hours read again at another lift angle too, from its own sound
/// and not from a recording added beside it since (#4289).
#[test]
fn a_run_in_a_folder_of_its_own_is_read_again_at_another_lift() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-moved-own-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let folder = dir.0.join("test");
    let folder = folder.to_str().unwrap();
    let wav = |name: &str, rate: &str| {
        let wav = dir.0.join(name).to_str().unwrap().to_string();
        tg(&["synth", &wav, "--duration=100", rate]);
        wav
    };
    let (run, other) = (wav("run.wav", "--rate=4"), wav("other.wav", "--rate=-20"));
    let record = |file: &str, lift: &str, more: &[&str]| {
        let args = ["record", folder, "--file", file, "--bph=28800", lift];
        tg(&[&args[..], more].concat());
    };
    record(&run, "--lift=52", &["--position=DU", "--power-reserve"]);
    let hour = || {
        let doc = tg(&["session", folder, "--json"]);
        let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
        let run = &doc["power_reserve"];
        let figure = |key: &str| run["hours"][0][key].as_f64().expect(key);
        assert_eq!(run["hours"].as_array().unwrap().len(), 1);
        (
            figure("rate_s_per_day"),
            figure("amplitude_deg"),
            run["read_at"]["lift_deg"].as_f64().unwrap(),
        )
    };
    let first = hour();
    assert_eq!(first.2, 52.0);
    let session = std::path::Path::new(folder).join("session.toml");
    let text = std::fs::read_to_string(&session).unwrap();
    assert!(text.contains("lift = 52"), "{text}");
    std::fs::write(&session, text.replace("lift = 52", "lift = 44")).unwrap();
    for _ in 0..2 {
        let now = hour();
        assert_eq!(now.2, 44.0);
        assert!((now.0 - first.0).abs() < 0.1, "{now:?} {first:?}");
        assert!(
            (now.1 - first.1 * 44.0 / 52.0).abs() < 2.0,
            "{now:?} {first:?}"
        );
        record(&other, "--lift=44", &["--position=DD"]);
    }
    // The run's entry taken out by hand, another's hour is never given as
    // the run's.
    let text = std::fs::read_to_string(&session).unwrap();
    let entries: Vec<&str> = text.split("[[recording]]").collect();
    assert!(entries[1].contains("\"DU\""), "{text}");
    let without = [entries[0], entries[2]].join("[[recording]]");
    std::fs::write(&session, without).unwrap();
    let left = tg(&["session", folder, "--json"]);
    let left: serde_json::Value = serde_json::from_str(&left).unwrap();
    assert_eq!(left["power_reserve"]["hours"], serde_json::json!([]));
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
    let session = "calibre = \"Omega 3861\"\nlift = 38.0\n\n[[recording]]\n\
                   file = \"take.wav\"\nposition = \"DU\"\n";
    std::fs::write(dir.0.join("session.toml"), session).unwrap();
    // Its run, kept as a lever's at the same lift angle.
    let heard = Heard {
        first_s: Some(0.0),
        last_s: Some(29.0),
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    let mut kept = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    kept.read_at = Some(timegrapher_core::power_reserve::ReadAt {
        lift_deg: 38.0,
        escapement: Default::default(),
        masked: Vec::new(),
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

/// A co-axial's run kept before its file said what its hours were read at
/// has it from `session.json`, by its calibre or its own escapement: not
/// moved, its hours stand, also with its sound gone; a Swiss lever's now, at
/// the same lift angle, they are read again (#4289).
#[test]
fn an_older_coaxial_runs_hours_are_known_to_be_one() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-old-coaxial-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("take.wav");
    let aside = dir.0.join("aside");
    tg(&[
        "synth",
        wav.to_str().unwrap(),
        "--duration=100",
        "--bph=21600",
    ]);
    let heard = Heard {
        first_s: Some(0.0),
        last_s: Some(99.0),
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    let kept = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    let mut kept: serde_json::Value = serde_json::from_str(&kept.to_json()).unwrap();
    kept["hours"] = serde_json::json!([{ "hour": 0, "span_s": 99.0, "rate_s_per_day": 6.0,
        "amplitude_deg": 279.6, "beat_error_ms": 0.1, "read_s": 90.0 }]);
    std::fs::write(dir.0.join(FILE), kept.to_string()).unwrap();
    let hours = |says: &str| {
        let session = format!(
            "bph = 21600\nlift = 38.0\n{says}\n\n[[recording]]\nfile = \"take.wav\"\n\
             position = \"DU\"\nsettle_s = 0\n"
        );
        std::fs::write(dir.0.join("session.toml"), session).unwrap();
        let read = timegrapher_core::power_reserve::read_whole(&dir.0).unwrap();
        let read = serde_json::to_value(read.unwrap()).unwrap();
        (
            read["hours"][0]["amplitude_deg"].as_f64(),
            read["read_at"]["escapement"].clone(),
        )
    };
    for (record, toml) in [
        (
            r#"{"lift_deg": 38.0, "calibre": "Omega 3861"}"#,
            "calibre = \"Omega 3861\"",
        ),
        (
            r#"{"lift_deg": 38.0, "escapement": "co-axial"}"#,
            "escapement = \"co-axial\"",
        ),
    ] {
        std::fs::write(dir.0.join("session.json"), record).unwrap();
        assert_eq!(hours(toml), (Some(279.6), "co-axial".into()), "{record}");
        let moved = hours("");
        assert_eq!(moved.1, "swiss lever", "{record}");
        assert!(moved.0.is_some_and(|a| a < 250.0), "{moved:?}");
        std::fs::rename(&wav, &aside).unwrap();
        assert_eq!(hours(toml), (Some(279.6), "co-axial".into()), "{record}");
        std::fs::rename(&aside, &wav).unwrap();
    }
}

/// A run whose take has an hour's sound gone from its start or its middle
/// keeps the hours of its file while it is read as they were; read at
/// another lift angle, they are left out and the text says why, never read
/// on another hour's sound. With only its last hour gone, they are read
/// again where they were (#4254). So too in a folder of its own.
#[test]
fn hours_with_sound_gone_are_left_out_at_another_lift() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-hours-gone-{}", std::process::id())));
    for (gone, inside) in [(1, false), (2, false), (3, false), (2, true)] {
        let _ = std::fs::remove_dir_all(&dir.0);
        let take = dir.0.join(if inside { "run" } else { "" });
        std::fs::create_dir_all(&take).unwrap();
        let files = [1, 2, 3].map(|i| format!("audio-00{i}.wav"));
        for (name, amplitude) in files.iter().zip(["300", "250", "200"]) {
            let wav = take.join(name).to_str().unwrap().to_string();
            tg(&["synth", &wav, "--duration=20", "--amplitude", amplitude]);
        }
        let paused = [1, 2].map(|i| serde_json::json!({"segment": files[i], "frame": 960_000 * i}));
        let about = serde_json::json!({"sample_rate": 48_000, "segments": files, "breaks": paused});
        std::fs::write(take.join("session.json"), about.to_string()).unwrap();
        let started = "2026-12-26T00:00:00Z";
        let heard = Heard {
            first_s: Some(0.1),
            last_s: Some(59.0),
            one_side: false,
            pauses: Vec::new(),
            lost: Vec::new(),
            covered: Vec::new(),
            clear_s: None,
            hidden: Vec::new(),
        };
        let kept = Results::of(&heard, Ending::ByHand, started, "DU", true, |s| s).unwrap();
        let mut kept: serde_json::Value = serde_json::from_str(&kept.to_json()).unwrap();
        let hour = |n: u32, deg: f64| {
            serde_json::json!({ "hour": n, "span_s": 3600.0, "rate_s_per_day": 6.0,
                "amplitude_deg": deg, "beat_error_ms": 0.1, "read_s": 3600.0 })
        };
        kept["hours"] = serde_json::json!([hour(0, 299.0), hour(1, 199.0)]);
        kept["read_at"] = serde_json::json!({ "lift_deg": 52.0, "escapement": "swiss lever" });
        let text = kept.to_string();
        std::fs::write(dir.0.join(FILE), &text).unwrap();
        std::fs::remove_file(take.join(&files[gone - 1])).unwrap();
        for lift in [52.0, 44.0] {
            let file = if inside { "run" } else { "." };
            let session = format!(
                "bph = 28800\nlift = {lift}\n\n[[recording]]\nfile = \"{file}\"\n\
                 position = \"DU\"\nsettle_s = 0\ndate = \"{started}\"\n"
            );
            std::fs::write(dir.0.join("session.toml"), session).unwrap();
            let doc = tg(&["session", dir.0.to_str().unwrap(), "--json"]);
            let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
            let run = &doc["power_reserve"];
            let said = tg(&["session", dir.0.to_str().unwrap()]);
            let said = said.contains(timegrapher_core::power_reserve::HOURS_OFF_SOUND);
            let name = format!("{gone} gone, inside {inside}, at {lift}: {run}");
            let hours = run["hours"].as_array().unwrap();
            if lift == 52.0 {
                let deg: Vec<_> = hours.iter().map(|h| h["amplitude_deg"].as_f64()).collect();
                assert_eq!(deg, [Some(299.0), Some(199.0)], "{name}");
                assert!(!said, "{name}");
            } else if gone == 3 {
                let read = hours[0]["amplitude_deg"].as_f64().unwrap();
                assert!((200.0..260.0).contains(&read) && !said, "{name}");
                assert_eq!(run["read_at"]["lift_deg"], 44.0);
            } else {
                assert!(hours.is_empty() && said, "{name}");
                assert_eq!(run["read_at"]["lift_deg"], 52.0, "what its file's were");
            }
            if !inside {
                let step = timegrapher_core::plan::run_down::open(0, &dir.0).unwrap();
                assert_eq!(step.hours.len(), hours.len(), "the run-down's, {name}");
            }
        }
        assert_eq!(std::fs::read_to_string(dir.0.join(FILE)).unwrap(), text);
    }
}

/// A run's hours are read again without a stretch masked in its take since,
/// by `session` and a plan's run-down alike, wherever the session file names
/// it: by the folder or by the sound file it lies in. One outside the run, or
/// those the file's were read with, leave the file's hours (#4342). With sound
/// gone from the middle, hours read with other masks are left out.
#[test]
fn a_mask_saved_since_is_out_of_a_runs_hours() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-run-mask-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let files = [1, 2, 3].map(|i| format!("audio-00{i}.wav"));
    for name in &files {
        let wav = dir.0.join(name).to_str().unwrap().to_string();
        tg(&["synth", &wav, "--duration=40"]);
    }
    let paused = [1, 2].map(|i| serde_json::json!({"segment": files[i], "frame": 1_920_000 * i}));
    let about = serde_json::json!({"sample_rate": 48_000, "segments": files,
        "breaks": paused, "lift_deg": 52.0});
    std::fs::write(dir.0.join("session.json"), about.to_string()).unwrap();
    let heard = Heard {
        first_s: Some(5.0),
        last_s: Some(119.0),
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    let kept = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    let mut kept: serde_json::Value = serde_json::from_str(&kept.to_json()).unwrap();
    kept["hours"] = serde_json::json!([{ "hour": 0, "span_s": 114.0, "rate_s_per_day": 6.0,
        "amplitude_deg": 199.0, "beat_error_ms": 0.1, "read_s": 777.0 }]);
    let mut run = |masked: &str, read_with: Option<&str>| {
        match read_with {
            Some(m) => {
                let m: serde_json::Value = serde_json::from_str(m).unwrap();
                kept["read_at"] = serde_json::json!({ "lift_deg": 52.0,
                    "escapement": "swiss lever", "masked": m });
            }
            None => {
                kept.as_object_mut().unwrap().remove("read_at");
            }
        }
        let text = kept.to_string();
        std::fs::write(dir.0.join(FILE), &text).unwrap();
        // The masks by the take, or in the second file's own seconds.
        let listed = match masked.strip_prefix("second ") {
            Some(m) => (files.iter().enumerate())
                .map(|(i, f)| {
                    let m = if i == 1 { m } else { "[]" };
                    format!("[[recording]]\nfile = \"{f}\"\nposition = \"DU\"\nmasked = {m}\n")
                })
                .collect::<String>(),
            None => {
                format!("[[recording]]\nfile = \".\"\nposition = \"DU\"\nmasked = {masked}\n")
            }
        };
        let session = format!("bph = 28800\nlift = 52.0\n\n{listed}");
        std::fs::write(dir.0.join("session.toml"), session).unwrap();
        let doc = tg(&["session", dir.0.to_str().unwrap(), "--json"]);
        let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
        let run = doc["power_reserve"].clone();
        let step = timegrapher_core::plan::run_down::open(0, &dir.0).unwrap();
        let step = step.hours.first().map(|h| h.read_s);
        let read_s = run["hours"][0]["read_s"].as_f64();
        assert_eq!(step, read_s, "the run-down's, {masked}");
        assert_eq!(std::fs::read_to_string(dir.0.join(FILE)).unwrap(), text);
        (read_s, run["read_at"]["masked"].clone())
    };
    let none = serde_json::Value::Null;
    let mid = serde_json::json!([[50.0, 80.0]]);
    // Its file's: no mask, one outside the run, those it was read with.
    for read_with in [Some("[]"), None] {
        assert_eq!(run("[]", read_with), (Some(777.0), none.clone()));
        assert_eq!(run("[[0.0, 5.0]]", read_with), (Some(777.0), none.clone()));
        for masked in ["[[50.0, 80.0]]", "second [[10.0, 40.0]]"] {
            let (read_s, at) = run(masked, read_with);
            assert!(
                read_s.is_some_and(|s| (60.0..90.0).contains(&s)),
                "{read_s:?}"
            );
            assert_eq!(at, mid, "{masked}");
        }
    }
    for masked in ["[[50.0, 80.0]]", "second [[10.0, 40.0]]"] {
        assert_eq!(
            run(masked, Some("[[50.0, 80.0]]")),
            (Some(777.0), mid.clone())
        );
    }
    let (read_s, at) = run("[]", Some("[[50.0, 80.0]]"));
    assert!(
        read_s.is_some_and(|s| (90.0..120.0).contains(&s)),
        "{read_s:?}"
    );
    assert_eq!(at, none);

    std::fs::remove_file(dir.0.join(&files[1])).unwrap();
    assert_eq!(run("[[50.0, 80.0]]", Some("[[50.0, 80.0]]")).0, Some(777.0));
    assert_eq!(run("[[50.0, 80.0]]", Some("[]")), (None, none));
    assert_eq!(run("[]", Some("[[50.0, 80.0]]")), (None, mid));
}

/// A run whose hours were read with no clock known, before its take's clock
/// log was read, gives them on that clock, as its reading is, on `session`
/// and the run-down alike; nothing is written into it. With no clock log, or
/// with sound gone so they can't be read again, the file's stand (#4534).
#[test]
fn hours_read_with_no_clock_are_put_on_the_takes() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-hours-clock-{}", std::process::id())));
    for (clock, gone) in [(true, false), (false, false), (true, true)] {
        let _ = std::fs::remove_dir_all(&dir.0);
        std::fs::create_dir_all(&dir.0).unwrap();
        let files = ["audio-001.wav", "audio-002.wav"];
        for name in files {
            let wav = dir.0.join(name).to_str().unwrap().to_string();
            tg(&["synth", &wav, "--duration=60", "--rate=5"]);
        }
        let paused = serde_json::json!([{"segment": files[1], "frame": 2_880_000}]);
        let about = serde_json::json!({"sample_rate": 48_000, "segments": files, "breaks": paused});
        std::fs::write(dir.0.join("session.json"), about.to_string()).unwrap();
        // The card runs 100 ppm fast: +5.0 s/d is +13.6 on true time.
        let line = |k: u32| {
            let at = 1.79e9 + f64::from(k) * 5.0 * (1.0 - 1e-4);
            format!("{at:.6},{}\n", k * 240_000)
        };
        let log: String = (0..24).map(line).collect();
        std::fs::write(dir.0.join("clock.csv"), format!("unix_s,frames\n{log}")).unwrap();
        let session = format!(
            "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n\
             settle_s = 0\n{}",
            if clock { "clock = \"clock.csv\"\n" } else { "" }
        );
        std::fs::write(dir.0.join("session.toml"), session).unwrap();
        let heard = Heard {
            first_s: Some(0.1),
            last_s: Some(119.0),
            one_side: false,
            pauses: Vec::new(),
            lost: Vec::new(),
            covered: Vec::new(),
            clear_s: None,
            hidden: Vec::new(),
        };
        let kept = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
        let mut kept: serde_json::Value = serde_json::from_str(&kept.to_json()).unwrap();
        let unknown = timegrapher_core::measure::Caveat::ClockUnknown;
        kept["hours"] = serde_json::json!([{ "hour": 0, "span_s": 118.9, "rate_s_per_day": 5.0,
            "amplitude_deg": 279.6, "beat_error_ms": 0.1, "read_s": 110.0,
            "caveats": [unknown] }]);
        kept["read_at"] = serde_json::json!({ "lift_deg": 52.0, "escapement": "swiss lever" });
        let text = kept.to_string();
        std::fs::write(dir.0.join(FILE), &text).unwrap();
        if gone {
            std::fs::remove_file(dir.0.join(files[0])).unwrap();
        }
        let doc = tg(&["session", dir.0.to_str().unwrap(), "--json"]);
        let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
        let hour = &doc["power_reserve"]["hours"][0];
        let rate = hour["rate_s_per_day"].as_f64().expect("a rate");
        let name = format!("clock {clock}, gone {gone}: {hour}");
        if clock && !gone {
            let reading = doc["readings"][0]["measurement"]["rate_s_per_day"].as_f64();
            assert!((rate - reading.unwrap()).abs() < 0.1, "{name} {reading:?}");
            assert!((rate - 13.64).abs() < 0.1, "{name}");
        } else {
            assert_eq!(rate, 5.0, "{name}");
        }
        let step = timegrapher_core::plan::run_down::open(0, &dir.0).unwrap();
        assert_eq!(step.hours[0].rate_s_per_day, Some(rate), "{name}");
        assert_eq!(std::fs::read_to_string(dir.0.join(FILE)).unwrap(), text);
    }
}

/// A run of long rounds kept with its rows cut by the hour is read again by
/// round (#4637): here part of its first round, so one row with no figure,
/// the kept hour never shown and the file as it was.
#[test]
fn a_run_of_long_rounds_kept_by_the_hour_is_read_by_round() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-old-rounds-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("take.wav");
    tg(&["synth", wav.to_str().unwrap(), "--duration=60", "--rate=4"]);
    let session = "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nsettle_s = 0\n";
    std::fs::write(dir.0.join("session.toml"), session).unwrap();
    let both = ["DU", "DD"].map(|p| Position::parse(p).unwrap());
    let cycle = Cycle::start(&both, 5.0, 1800.0, 0.0).unwrap();
    let heard = Heard {
        first_s: Some(0.0),
        last_s: Some(59.0),
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    let mut old = Results::of(&heard, Ending::ByHand, "", "DU", true, |s| s).unwrap();
    cycle.keep(&mut old);
    let mut text: serde_json::Value = serde_json::from_str(&old.to_json()).unwrap();
    text["hours_read"] = "whole_rounds".into();
    text["hours"] = serde_json::json!([{ "hour": 0, "span_s": 59.0, "rate_s_per_day": 6.0,
        "amplitude_deg": 279.6, "beat_error_ms": 0.1, "read_s": 50.0 }]);
    let text = text.to_string();
    let file = dir.0.join(FILE);
    std::fs::write(&file, &text).unwrap();
    let folder = dir.0.to_str().unwrap();
    let json = tg(&["session", folder, "--json"]);
    let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
    let hours = doc["power_reserve"]["hours"].as_array().unwrap();
    assert_eq!(hours.len(), 1, "{hours:?}");
    assert_eq!(hours[0]["start_s"], 0.0);
    let mean_of = serde_json::json!({ "positions": 2, "rounds": 0 });
    assert_eq!(hours[0]["mean_of"], mean_of);
    assert!(hours[0]["amplitude_deg"].is_null());
    let said = tg(&["session", folder]);
    assert!(
        said.contains("Each row is one whole round, the mean of 2 positions."),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        text,
        "the take changed"
    );
}
