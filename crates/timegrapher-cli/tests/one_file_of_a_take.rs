//! `long`, `series` and `analyze` read the seconds of a take `session`
//! reads, also given one of its sound files alone, and say what was left
//! out (#4008, #4010, #4011, #4013).
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder with a sound file for each of `sounds` (its name and seconds)
/// and the session file `toml`, settling 20 s.
fn take(name: &str, sounds: &[(&str, &str)], toml: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-one-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (file, seconds) in sounds {
        let made = tg(&dir, &["synth", file, "--duration", seconds]);
        assert!(made.status.success(), "{made:?}");
    }
    let toml = format!("bph = 28800\nlift = 52\n{toml}");
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    dir
}

fn tg(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .current_dir(dir)
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .args(args)
        .output()
        .unwrap()
}

fn doc(dir: &Path, args: &[&str]) -> Value {
    let out = tg(dir, args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The second file of one position carries on from the first, so read
/// alone it doesn't settle again either; its own settling still counts.
#[test]
fn a_file_that_carries_on_is_not_settled_again() {
    let entries = |own: &str| {
        format!(
            "settle_s = 20\nmeasure_s = 20\n\
             [[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\n\
             [[recording]]\nfile = \"b.wav\"\nposition = \"DU\"\n{own}"
        )
    };
    let dir = take("carried", &[("a.wav", "45"), ("b.wav", "45")], &entries(""));
    for (own, from, to) in [("", 0.0, 20.0), ("settle_s = 10\n", 10.0, 30.0)] {
        let toml = format!("bph = 28800\nlift = 52\n{}", entries(own));
        std::fs::write(dir.join("session.toml"), toml).unwrap();
        let read = |r: &Value| {
            (
                r["measurement"]["start_s"].clone(),
                r["measurement"]["end_s"].clone(),
            )
        };
        let session = doc(&dir, &["session", ".", "--json"]);
        assert_eq!(read(&session["readings"][1]), (json!(from), json!(to)));
        let analyze = doc(&dir, &["analyze", "b.wav", "--json"]);
        let block = &analyze["take"]["readings"][0];
        assert_eq!(read(block), (json!(from), json!(to)));
        for command in [
            &["long", "b.wav", "--json", "--out", "out"][..],
            &["series", "b.wav", "--json"],
        ] {
            let stretches = &doc(&dir, command)["input"]["settings"]["stretches"];
            assert_eq!(*stretches, json!([[from, to]]), "{command:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test's stop with under 10 s after its Settle is left out by
/// `analyze` on its own file as `session` leaves it out; the same
/// recording listed alone is read.
#[test]
fn a_short_stop_is_one_of_its_test_read_alone() {
    let du = "[[recording]]\nfile = \"du.wav\"\nposition = \"DU\"\n";
    let dd = "[[recording]]\nfile = \"dd.wav\"\nposition = \"DD\"\n";
    let sounds = [("du.wav", "40"), ("dd.wav", "26")];
    let dir = take("short", &sounds, &format!("settle_s = 20\n{du}{dd}"));
    let session = doc(&dir, &["session", ".", "--json"]);
    let block = doc(&dir, &["analyze", "dd.wav", "--json"])["take"].clone();
    assert_eq!(block["readings"], json!([]));
    let why = &session["left_out"][0]["why"];
    assert_eq!(*why, "6 s measured after settling, 10 s needed");
    assert_eq!(block["left_out"][0]["why"], *why);

    let toml = format!("bph = 28800\nlift = 52\nsettle_s = 20\n{dd}");
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    let block = doc(&dir, &["analyze", "dd.wav", "--json"])["take"].clone();
    assert_eq!(block["readings"][0]["measurement"]["start_s"], 20.0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A position whose watch beats at another rate than its test's names that
/// rate as one of the test's, not as a take read alone at a rate set
/// (Vernon 407 on #4042).
#[test]
fn another_rate_is_named_as_in_the_whole_test() {
    let entries = "settle_s = 20\n\
         [[recording]]\nfile = \"du.wav\"\nposition = \"DU\"\n\
         [[recording]]\nfile = \"dd.wav\"\nposition = \"DD\"\n";
    let dir = take("other-rate", &[("du.wav", "40")], entries);
    let made = tg(
        &dir,
        &["synth", "dd.wav", "--duration", "40", "--bph", "21600"],
    );
    assert!(made.status.success(), "{made:?}");
    let session = doc(&dir, &["session", ".", "--json"]);
    let whole = &session["readings"][1]["measurement"]["caveats"];
    let codes: Vec<_> = (whole.as_array().unwrap().iter())
        .map(|c| c["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"other_rate_heard"), "{codes:?}");
    let analyze = doc(&dir, &["analyze", "dd.wav", "--json"]);
    let alone = &analyze["take"]["readings"][0]["measurement"]["caveats"];
    assert_eq!(alone, whole);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take that is all settling gives `session`'s reason and no figures.
#[test]
fn a_take_that_is_all_settling_gives_no_figures() {
    let entry = "settle_s = 40\n[[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\n";
    let dir = take("settling", &[("a.wav", "40")], entry);
    let refused = |args: &[&str]| {
        let out = tg(&dir, args);
        assert!(!out.status.success(), "{args:?}: {out:?}");
        assert!(out.stdout.is_empty(), "{args:?}: {out:?}");
        let said = String::from_utf8(out.stderr).unwrap();
        // `long` and `series` name the file with the reason.
        said.lines().last().unwrap().replace("a.wav: ", "")
    };
    let session = refused(&["session", "."]);
    assert!(session.contains("a settle_s of 40 s leaves nothing of its 40 s stretch"));
    assert_eq!(refused(&["long", ".", "--out", "out"]), session);
    assert_eq!(refused(&["series", "."]), session);
    assert!(!dir.join("out").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The time after `measure_s` is left out too, in the text and the report.
#[test]
fn long_says_all_that_was_left_out() {
    let entry =
        "settle_s = 20\nmeasure_s = 40\n[[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\n";
    let dir = take("left-out", &[("a.wav", "120")], entry);
    let out = tg(&dir, &["long", ".", "--out", "out"]);
    let text = String::from_utf8(out.stdout).unwrap();
    let html = std::fs::read_to_string(dir.join("out/report.html")).unwrap();
    for said in [text, html] {
        assert!(said.contains("2:00 (1:20 left out)"), "{said}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The one sound file of a take the app saved, whose session file lists
/// the folder, reads as that take by its bare name as by a path (#4044).
#[test]
fn a_bare_file_name_is_read_as_its_take() {
    let entry =
        "settle_s = 0\n[[recording]]\nfile = \".\"\nposition = \"DU\"\nstart_s = 0\nend_s = 30\n";
    let dir = take("bare", &[("a.wav", "60")], entry);
    for name in ["a.wav", "./a.wav"] {
        let analyze = doc(&dir, &["analyze", name, "--json"]);
        let m = &analyze["take"]["readings"][0]["measurement"];
        assert_eq!((&m["start_s"], &m["end_s"]), (&json!(0.0), &json!(30.0)));
        for command in [
            &["long", name, "--json", "--out", "out"][..],
            &["series", name, "--json"],
        ] {
            let settings = &doc(&dir, command)["input"]["settings"];
            assert_eq!(settings["stretches"], json!([[0.0, 30.0]]), "{command:?}");
            let session = Path::new(".").join("session.toml");
            assert_eq!(settings["take"], json!(session), "{command:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take whose sound was kept as FLAC, its session file still naming the
/// WAV, reads the same by the FLAC's name, by the WAV's and as the folder
/// (#4504). A WAV not listed beside it is a file of its own.
#[test]
fn a_wav_kept_as_flac_is_read_as_its_take() {
    let entry = "settle_s = 4\n[[recording]]\nfile = \"du.wav\"\nposition = \"DU\"\n\
                 end_s = 28\nmasked = [[12.0, 16.0]]\nwind_h = 6\n";
    let dir = take("kept", &[("du.wav", "32")], entry);
    let toml = std::fs::read_to_string(dir.join("session.toml")).unwrap();
    let toml = toml.replace("lift = 52", "lift = 43");
    std::fs::write(dir.join("session.toml"), &toml).unwrap();
    let kept = tg(&dir, &["excerpt", "du.wav", "--out", "du.flac"]);
    assert!(kept.status.success(), "{kept:?}");
    let wav = dir.join("du.wav");
    let sound = std::fs::read(&wav).unwrap();
    std::fs::remove_file(&wav).unwrap();

    let session = doc(&dir, &["session", ".", "--json"])["readings"][0].clone();
    assert_eq!(session["measurement"]["masked_s"], 4.0);
    // Of each document, what the take's settings change.
    let read = |command: &[&str]| {
        let d = doc(&dir, command);
        let s = &d["input"]["settings"];
        let of = |v: &Value, keys: &[&str]| keys.iter().map(|k| v[k].clone()).collect::<Vec<_>>();
        [
            of(s, &["take", "lift_deg", "masked", "stretches", "wind_h"]),
            of(&d, &["amplitude_deg", "rate_s_per_day"]),
        ]
    };
    let long = |name| read(&["long", name, "--json", "--out", "out"]);
    let series = |name| read(&["series", name, "--json"]);
    let whole = (long("."), series("."));
    // The settling runs into the mask.
    assert_eq!(whole.0[0][1..3], [json!(43.0), json!([[0.0, 16.0]])]);
    for name in ["du.flac", "du.wav"] {
        assert_eq!((long(name), series(name)), whole, "{name}");
        let analyze = doc(&dir, &["analyze", name, "--json"]);
        let block = &analyze["take"]["readings"][0];
        assert_eq!(block["measurement"], session["measurement"], "{name}");
    }

    assert_eq!(whole.1[0][4], 6.0);

    // The WAV there again and the FLAC listed: the WAV is not the take's.
    std::fs::write(&wav, sound).unwrap();
    std::fs::write(dir.join("session.toml"), toml.replace("du.wav", "du.flac")).unwrap();
    assert!(doc(&dir, &["analyze", "du.wav", "--json"])["take"].is_null());
    assert_eq!(series("du.wav")[0][0], Value::Null);
    let _ = std::fs::remove_dir_all(&dir);
}
