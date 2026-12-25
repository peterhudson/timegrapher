//! `timegrapher record` with a file standing in for the microphone: the
//! take folder, the session file it builds up, and the takes it refuses.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-record-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn synth(dir: &Path) -> PathBuf {
    let f = dir.join("watch.wav");
    let out = bin()
        .args(["synth", f.to_str().unwrap(), "--duration", "40"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    f
}

/// 40 s of hiss at 48 kHz, 16-bit mono: an empty stand.
fn hiss(dir: &Path) -> PathBuf {
    let f = dir.join("hiss.wav");
    let n: u32 = 48_000 * 40;
    let mut b = Vec::with_capacity(44 + 2 * n as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + 2 * n).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&48_000u32.to_le_bytes());
    b.extend_from_slice(&96_000u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(2 * n).to_le_bytes());
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    for _ in 0..n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let s = ((x >> 48) as i16) / 16;
        b.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(&f, b).unwrap();
    f
}

fn record(folder: &Path, file: &Path, extra: &[&str]) -> Output {
    bin()
        .args([
            "record",
            folder.to_str().unwrap(),
            "--file",
            file.to_str().unwrap(),
        ])
        .args(["--seconds", "35", "--json"])
        .args(extra)
        .output()
        .unwrap()
}

fn doc(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

#[test]
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn takes_build_up_a_session() {
    let d = scratch("session");
    let wav = synth(&d);
    let sess = d.join("sess");

    let out = record(
        &sess,
        &wav,
        &["--position", "DU", "--calibre", "2824-2", "--watch", "Test"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let j = doc(&out);
    assert_eq!(j["schema"], "timegrapher.record/3");
    assert!(j.get("verdict").is_none());
    assert_eq!(j["position"], "DU");
    assert_eq!(j["check"]["watch_heard"], true);
    assert_eq!(j["check"]["bph"], 28800);
    let rate = j["check"]["rate_s_per_day"].as_f64().unwrap();
    assert!((rate - 5.0).abs() < 0.5, "rate {rate}");
    // The beat rate heard is the check's own rate's (#2223).
    let heard = j["check"]["bph_measured"].as_f64().unwrap();
    let want = 28_800.0 * (1.0 + rate / 86_400.0);
    assert!((heard - want).abs() < 1e-6, "{heard} {want}");
    // No time since winding was given, so none is claimed.
    assert!(j["wind_h"].is_null());
    // The check reads the stretch `session` reads: after the settling
    // time (the 20 s default, held to half of this 35 s take: the session
    // file gives none).
    assert_eq!(j["check"]["from_s"], 17.5);
    let du = j["check"].clone();

    // The take is a folder as the app saves it, with the app's session file,
    // its sound kept as FLAC (#503).
    let take = PathBuf::from(j["take"].as_str().unwrap());
    for f in [
        "audio-001.flac",
        "clock.csv",
        "session.json",
        "session.toml",
    ] {
        assert!(take.join(f).is_file(), "{f} missing from the take");
    }
    assert!(!take.join("audio-001.wav").exists());
    let inner = fs::read_to_string(take.join("session.toml")).unwrap();
    assert!(inner.contains("file = \".\"") && inner.contains("position = \"DU\""));

    // The second take goes in the same session file, 24 h after winding,
    // with the calibre's settings kept from the first.
    let out = record(&sess, &wav, &["--position", "crown left", "--wind-h", "24"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let j = doc(&out);
    assert_eq!(j["position"], "CL");
    assert_eq!(j["input"]["settings"]["calibre"], "ETA 2824-2");

    let text = fs::read_to_string(sess.join("session.toml")).unwrap();
    assert!(text.starts_with("# Written by `timegrapher record`"));
    assert!(text.contains("calibre = \"ETA 2824-2\""));
    // No settling time is written, so `session`'s default applies.
    assert!(!text.contains("settle_s"));
    assert_eq!(text.matches("[[recording]]").count(), 2);
    assert!(text.contains("position = \"CL\"\nwind_h = 24.0"));
    assert!(text.contains("position = \"DU\"\ndate = "));
    assert_eq!(text.matches("wind_h").count(), 1);

    // `session` reads the folder as it stands.
    let out = bin()
        .args([
            "session",
            sess.to_str().unwrap(),
            "--json",
            "--no-shape",
            "--no-cycles",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let s = doc(&out);
    let readings = s["readings"].as_array().unwrap();
    assert_eq!(readings.len(), 2);
    assert_eq!(readings[1]["wind_h"], 24.0);
    // The quick check and the report agree on the same take.
    let r0 = &readings[0]["measurement"];
    for (check, report) in [
        ("rate_s_per_day", "rate_s_per_day"),
        ("amplitude_deg", "amplitude_deg"),
        ("beat_error_ms", "beat_error_unlock_ms"),
    ] {
        let a = du[check].as_f64().unwrap();
        let b = r0[report]
            .as_f64()
            .unwrap_or_else(|| panic!("{report} in {r0}"));
        assert!((a - b).abs() < 1e-9, "{check}: record {a}, session {b}");
    }
    assert_eq!(du["beat_error_source"], "unlock", "{du}");
    assert_eq!(du["beat_error_source"], r0["beat_error_source"], "{r0}");

    // An entry given more settling than its take holds reads nothing: it
    // is noted and left out, and the rest are still read.
    let file = text
        .lines()
        .find(|l| l.starts_with("file = "))
        .expect("an entry's file");
    fs::write(
        sess.join("session.toml"),
        format!("{text}\n[[recording]]\n{file}\nposition = \"DD\"\nsettle_s = 1000.0\n"),
    )
    .unwrap();
    let out = bin()
        .args([
            "session",
            sess.to_str().unwrap(),
            "--json",
            "--no-shape",
            "--no-cycles",
        ])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(
        err.lines().any(|l| l.contains("Dial Down (DD), 0\u{2013}")
            && l.contains(" s, left out: a settle_s of 1000 s leaves nothing")),
        "{err}"
    );
    let j = doc(&out);
    assert_eq!(j["readings"].as_array().unwrap().len(), 2);
    let left = j["left_out"].as_array().unwrap();
    assert_eq!(left.len(), 1);
    // Named as the readings name it: Witschi's code.
    assert_eq!(left[0]["position"], "CB");
    assert!(
        left[0]["why"]
            .as_str()
            .unwrap()
            .starts_with("a settle_s of 1000"),
        "{j}"
    );
    // The summary and the report say so too.
    let out = bin()
        .args([
            "session",
            sess.to_str().unwrap(),
            "--no-shape",
            "--no-cycles",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("Left out     ")
            && text.contains("Dial Down (DD), 0\u{2013}35 s, left out: a settle_s"),
        "{text}"
    );
    let html = fs::read_to_string(sess.join("session_report").join("report.html")).unwrap();
    assert!(html.contains("Left out: "), "{html}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn an_empty_stand_is_kept_and_stated() {
    let d = scratch("empty");
    let wav = hiss(&d);
    let sess = d.join("sess");
    let out = record(&sess, &wav, &["--position", "DU", "--bph", "28800"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let j = doc(&out);
    assert_eq!(j["check"]["watch_heard"], false);
    assert!(j["check"]["rate_s_per_day"].is_null());
    assert!(j["check"].get("bph_measured").is_none());
    assert!(j["check"]["timing_scatter_fraction"].as_f64().unwrap() >= 0.02);
    let toml = fs::read_to_string(sess.join("session.toml")).unwrap();
    assert!(
        toml.contains("# No regular beat found (timing scatter"),
        "{toml}"
    );
    assert!(toml.contains("[[recording]]"), "{toml}");
    assert_eq!(
        j["session_file"],
        sess.join("session.toml").display().to_string()
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn settings_must_agree_with_the_session() {
    let d = scratch("agree");
    let wav = synth(&d);
    let sess = d.join("sess");
    let out = record(&sess, &wav, &["--position", "DU", "--lift", "52"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let before = fs::read_to_string(sess.join("session.toml")).unwrap();

    let out = record(&sess, &wav, &["--position", "DD", "--lift", "55"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("make them agree"));
    assert_eq!(
        fs::read_to_string(sess.join("session.toml")).unwrap(),
        before
    );

    let out = record(&sess, &wav, &["--position", "sideways"]);
    assert_eq!(out.status.code(), Some(2));
    let _ = fs::remove_dir_all(&d);
}

/// Typed angles' written form, which `session` reads back, is refused
/// by `record` as a usage error before anything is made: only a stand
/// turns the watch to typed angles, and `record` turns none (#3062,
/// step A1d2, Max 146).
#[test]
fn record_refuses_typed_angles() {
    let d = scratch("typed");
    let wav = d.join("watch.wav");
    let sess = d.join("sess");
    let out = record(
        &sess,
        &wav,
        &["--position", "Wrist Out (tilt 30°, rotation 90°)"],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("'Wrist Out (tilt 30°, rotation 90°)' is typed angles, which need a stand; record takes a position: use "),
        "{err}"
    );
    assert!(!sess.exists());
    let _ = fs::remove_dir_all(&d);
}

/// A take added to a session whose file keeps a lift angle, without
/// `--lift`, is measured with that lift and says it is the take's, not the
/// default (#1648); the first take says its lift was given.
#[test]
fn a_takes_own_lift_is_said_to_be_the_takes() {
    let d = scratch("lift-from");
    let wav = synth(&d);
    let sess = d.join("sess");
    let first = doc(&record(&sess, &wav, &["--position", "DU", "--lift", "60"]));
    let set = &first["input"]["settings"];
    assert_eq!(
        (&set["lift_deg"], &set["lift_known"], &set["lift_from"]),
        (
            &serde_json::json!(60.0),
            &serde_json::json!(true),
            &serde_json::json!("given")
        )
    );
    let next = doc(&record(&sess, &wav, &["--position", "DD"]));
    let set = &next["input"]["settings"];
    assert_eq!(
        (&set["lift_deg"], &set["lift_known"], &set["lift_from"]),
        (
            &serde_json::json!(60.0),
            &serde_json::json!(true),
            &serde_json::json!("take")
        )
    );
    let plain = doc(&record(&d.join("plain"), &wav, &["--position", "DU"]));
    assert_eq!(plain["input"]["settings"]["lift_from"], "default");
    assert_eq!(plain["input"]["settings"]["lift_known"], false);
    let _ = fs::remove_dir_all(&d);
}

/// A 21,600 bph watch recorded at a set 28,800 (#3472): `record` names the
/// beat rate heard in its text, its JSON and the session file, as
/// `analyze` does, and so does `session` on that take. It never says no
/// regular beat with a timing scatter of 0.0%.
#[test]
fn a_take_at_a_wrong_beat_rate_names_the_rate_heard() {
    const HEARD: &str = "Heard at 21600 bph, not at the beat rate set";
    let d = scratch("wrong-rate");
    let wav = d.join("w.wav");
    let audio = timegrapher_core::synth::generate(
        &timegrapher_core::synth::SynthConfig {
            bph: 21_600,
            duration_s: 40.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let sess = d.join("sess");
    let j = doc(&record(
        &sess,
        &wav,
        &["--position", "DU", "--bph", "28800"],
    ));
    let check = &j["check"];
    assert_eq!(check["watch_heard"], false, "{check}");
    assert!(check["rate_s_per_day"].is_null(), "{check}");
    let heard: Vec<_> = check["caveats"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["code"] == "set_rate_disagrees")
        .collect();
    assert_eq!(heard.len(), 1, "{check}");
    assert_eq!(heard[0]["heard"], 21600);
    let toml = fs::read_to_string(sess.join("session.toml")).unwrap();
    assert!(toml.contains(&format!("# {HEARD}\n")), "{toml}");
    let said = |args: &[&str]| {
        let out = bin().args(args).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let (w, s) = (wav.to_str().unwrap(), sess.to_str().unwrap());
    let text = d.join("text");
    for out in [
        said(&["analyze", w, "--bph", "28800"]),
        said(&["session", s, "--no-shape", "--no-cycles"]),
        said(&[
            "record",
            text.to_str().unwrap(),
            "--file",
            w,
            "--position",
            "DU",
            "--bph",
            "28800",
        ]),
    ] {
        assert!(out.contains(HEARD), "{out}");
        assert!(!out.contains("No regular beat"), "{out}");
    }
    let _ = fs::remove_dir_all(&d);
}

/// A watch heard for 26 s and then silence to 45 s: the stretch read after
/// settling hears no watch while the whole take does, so the check gives
/// the reason and never the watch's own scatter, 0.0% of a beat (#3472).
#[test]
fn a_watch_lost_after_settling_is_not_told_its_scatter() {
    let d = scratch("lost");
    let wav = d.join("w.wav");
    let mut audio = timegrapher_core::synth::generate(
        &timegrapher_core::synth::SynthConfig {
            bph: 28_800,
            duration_s: 26.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    let len = 45 * audio.sample_rate as usize;
    audio.samples.resize(len, 0.0);
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let sess = d.join("sess");
    let j = doc(&record(
        &sess,
        &wav,
        &["--position", "DU", "--bph", "28800"],
    ));
    let check = &j["check"];
    assert_eq!(check["watch_heard"], false, "{check}");
    assert!(check["timing_scatter_ms"].is_null(), "{check}");
    assert_eq!(check["caveats"][0]["code"], "no_watch", "{check}");
    let toml = fs::read_to_string(sess.join("session.toml")).unwrap();
    assert!(
        toml.contains("# No regular beat found (too few beats to time)\n"),
        "{toml}"
    );
    let _ = fs::remove_dir_all(&d);
}

/// Another watch heard in the take is left out of the beats expected as it
/// is out of the beats found, and named in the JSON and the text (#4007).
#[test]
fn another_watch_is_left_out_of_the_beats_expected() {
    let d = scratch("other-watch");
    let watch = |bph: u32, duration_s: f64| {
        let c = timegrapher_core::synth::SynthConfig {
            bph,
            duration_s,
            ..Default::default()
        };
        timegrapher_core::synth::generate(&c, |_| 270.0, |_| 0.0)
    };
    let mut audio = watch(28_800, 80.0);
    let gap = audio.samples.len() + 10 * audio.sample_rate as usize;
    audio.samples.resize(gap, 0.0);
    audio.samples.extend(watch(21_600, 70.0).samples);
    let wav = d.join("two.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let args = |folder: &str, json: bool| {
        let mut c = bin();
        c.args(["record", d.join(folder).to_str().unwrap(), "--file"]);
        c.args([
            wav.to_str().unwrap(),
            "--position",
            "DU",
            "--seconds",
            "160",
        ]);
        c.args(json.then_some("--json")).output().unwrap()
    };
    let check = doc(&args("json", true))["check"].clone();
    assert_eq!(check["bph"], 28800, "{check}");
    let beats = |k: &str| check[k].as_f64().unwrap();
    // Of the 140 s read, some 70 s are the other watch's: 560 beats are
    // expected, the silence between them included, not 1120.
    let expected = beats("beats_expected");
    assert!((expected - 560.0).abs() < 20.0, "{check}");
    assert!((beats("beats_found") - 480.0).abs() < 5.0, "{check}");
    let session = bin()
        .args(["session", d.join("json").to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let m = doc(&session)["readings"][0]["measurement"].clone();
    let s = |k: &str| m[k].as_f64().unwrap();
    let measured_s = s("end_s") - s("start_s") - s("masked_s");
    assert_eq!(expected, (measured_s * 8.0).round(), "{m}");
    let caveats = check["caveats"].as_array().unwrap();
    let codes: Vec<_> = caveats.iter().map(|c| &c["code"]).collect();
    assert_eq!(codes, ["other_rate_heard"], "{check}");
    assert_eq!(caveats[0]["heard"], 21600);
    let text = String::from_utf8(args("text", false).stdout).unwrap();
    assert!(text.contains("beats were heard at 21600 bph"), "{text}");
    let _ = fs::remove_dir_all(&d);
}
