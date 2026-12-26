//! `session` on a Complication Test's take names each reading Off or On,
//! gives On less Off, and averages nothing (#3945).
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use timegrapher_core::audio::write_wav;
use timegrapher_core::complication;
use timegrapher_core::steadiness::SeriesKind;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Off, On for twice as long after a wait, then Off soon after: equal
/// weights for the two Offs would give another figure.
const STRETCHES: [(&str, f64, f64); 3] = [
    ("off", 0.0, 60.0),
    ("on", 90.0, 210.0),
    ("off", 215.0, 275.0),
];

/// The sound the stretches are of, falling steadily from 290°, 20° lower
/// and 6 s/d slower with the complication on, in the take's folder.
fn take(name: &str, duration_s: f64) -> Dir {
    let root = std::env::temp_dir().join(format!(
        "tg-session-complication-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("take")).unwrap();
    let cfg = SynthConfig {
        duration_s,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let on = |t: f64| (75.0..212.0).contains(&t);
    let audio = generate(
        &cfg,
        move |t| 290.0 - t / 20.0 - if on(t) { 20.0 } else { 0.0 },
        move |t| if on(t) { -2.0 } else { 4.0 },
    );
    write_wav(&root.join("take/a.wav"), &audio).unwrap();
    Dir(root)
}

/// The session file, an entry for each of `list`, wound `wind_h` before.
fn entries(root: &Dir, list: &[(&str, f64, f64)], more: &str) {
    let mut toml = "bph = 28800\nlift = 52\n".to_string();
    for (i, (of, from, to)) in list.iter().enumerate() {
        toml += &format!(
            "[[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\nwind_h = {i}.0\n\
             settle_s = 0.0\nstart_s = {from:.1}\nend_s = {to:.1}\ncomplication = \"{of}\"\n"
        );
    }
    std::fs::write(root.0.join("take/session.toml"), toml + more).unwrap();
}

fn said(root: &Path, more: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.join("config"))
        .args(["session", root.join("take").to_str().unwrap()])
        .args(more)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn doc(root: &Dir) -> Value {
    serde_json::from_str(&said(&root.0, &["--json"])).unwrap()
}

/// Nothing is made over several readings, and no Positions Test's report
/// is written or left from a run before.
fn averages_nothing(root: &Dir, doc: &Value) {
    let rep = &doc["report"];
    for empty in ["states", "position_lines", "isochronism"] {
        assert_eq!(rep[empty], json!([]), "{empty}");
    }
    for none in ["im", "im_all", "ie"] {
        assert_eq!(rep.get(none), Some(&Value::Null), "{none}");
    }
    for file in ["text_reports", "csv_reports"] {
        assert_eq!(doc[file], json!([]), "{file}");
    }
    for file in ["positions-report.txt", "positions-report.csv"] {
        let file = root.0.join("take/session_report").join(file);
        assert!(!file.exists(), "{file:?}");
    }
    let text = said(&root.0, &[]);
    assert!(!text.contains("X "), "{text}");
}

fn note(doc: &Value) -> &str {
    doc["report"]["test_note"].as_str().expect("a sentence")
}

#[test]
fn a_whole_test_gives_on_less_off_and_names_each_reading() {
    let root = take("whole", 280.0);
    entries(&root, &STRETCHES, "");
    let out = root.0.join("take/session_report");
    std::fs::create_dir_all(&out).unwrap();
    for old in ["positions-report.txt", "positions-report.csv"] {
        std::fs::write(out.join(old), "from a run before").unwrap();
    }
    let doc = doc(&root);
    averages_nothing(&root, &doc);
    let of: Vec<&Value> = (doc["readings"].as_array().unwrap().iter())
        .map(|r| &r["complication"])
        .collect();
    assert_eq!(of, ["off", "on", "off"]);

    // The figures are core's own, from the entries read as every surface
    // reads them, to the bit.
    let dir = root.0.join("take");
    let (m, _) = timegrapher_core::take_path::take_of(&dir).unwrap().unwrap();
    let settings = take::EntrySettings {
        stream: take::stream_settings(&m, None, take::Given::default()),
        card_clock: false,
        settle_s: None,
    };
    let read: Vec<_> = timegrapher_core::take_context::measure_entries(
        &dir,
        &m,
        &settings,
        take::usb,
        |_| Ok(None),
        |_, _| {},
    )
    .into_iter()
    .map(|r| r.unwrap().measurement)
    .collect();
    let results = &doc["report"]["complication"];
    assert_eq!(results["test"], "whole");
    for (q, key, want) in [
        (SeriesKind::Amplitude, "amplitude_deg", -20.0),
        (SeriesKind::Rate, "rate_s_per_day", -6.0),
        (SeriesKind::BeatError, "beat_error_ms", 0.0),
    ] {
        let d = complication::change(q, &read).unwrap().on_less_off;
        let got = &results["on_less_off"][key];
        assert!((d.value - want).abs() < 1.0, "{key}: {}", d.value);
        assert_eq!(got["value"], json!(d.value), "{key}");
        assert_eq!(got["se"], json!(d.se), "{key}");
        let words = complication::finding_text(q, d);
        assert_eq!(got["text"], json!(words), "{key}");
        assert!(note(&doc).contains(&format!("{} {words}", q.name())));
    }

    // Said before the readings, in the text and the page, a row for each.
    let text = said(&root.0, &[]);
    assert!(text.find(note(&doc)) < text.find("Position  "), "{text}");
    // No states, so no blank line for them before the findings.
    assert!(!text.contains("\n\n\n"), "{text}");
    let page = std::fs::read_to_string(out.join("report.html")).unwrap();
    assert!(page.replace("&#39;", "'").contains(note(&doc)), "{page}");
    assert!(!page.contains("Characteristic values"), "{page}");
    for name in ["Dial Up (DU), Off", "Dial Up (DU), On"] {
        assert!(text.lines().any(|l| l.starts_with(name)), "{text}");
        assert!(page.contains(&format!("<th>{name}</th>")), "{page}");
    }
    let csv = std::fs::read_to_string(out.join("readings.csv")).unwrap();
    let ends: Vec<_> = (csv.lines())
        .map(|l| l.rsplit(',').next().unwrap())
        .collect();
    assert_eq!(ends, ["complication", "off", "on", "off"]);

    // The file alone names them too.
    let wav = dir.join("a.wav");
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", root.0.join("config"))
        .args(["analyze", wav.to_str().unwrap()])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("Dial Up (DU), On from 90 to 210 s"), "{text}");
}

/// Stopped after On, or before it, three files each timed from 0, a stretch with nothing
/// to read, and one beside another position: no average, and why there is
/// no On less Off.
#[test]
fn a_test_with_no_results_says_why_and_averages_nothing() {
    let root = take("part", 60.0);
    let [off, on, last] = [("off", 0.0, 15.0), ("on", 20.0, 35.0), ("off", 40.0, 55.0)];
    let whole = "no On less Off, which needs the complication off, on, then off again";
    for read in [&[off, on][..], &[off]] {
        entries(&root, read, "");
        let part = doc(&root);
        assert!(note(&part).contains(whole), "{}", note(&part));
        let averages = "No average is given over a Complication Test's readings.";
        assert!(note(&part).ends_with(averages), "{}", note(&part));
        assert_eq!(
            part["report"]["complication"],
            json!({ "test": "part", "on_less_off": null })
        );
        averages_nothing(&root, &part);
    }

    let from_0 = [("off", 0.0, 15.0), ("on", 0.0, 15.0), ("off", 0.0, 15.0)];
    entries(&root, &from_0, "");
    let file = root.0.join("take/session.toml");
    let mut toml = std::fs::read_to_string(&file).unwrap();
    for name in ["b.wav", "c.wav"] {
        std::fs::copy(root.0.join("take/a.wav"), root.0.join("take").join(name)).unwrap();
        let at = toml.rfind("a.wav").unwrap();
        toml.replace_range(at..at + 5, name);
    }
    std::fs::write(&file, toml).unwrap();
    let files = doc(&root);
    assert!(note(&files).contains(whole), "{}", note(&files));
    averages_nothing(&root, &files);

    entries(&root, &[off, on, ("off", 80.0, 95.0)], "");
    let left = doc(&root);
    assert_eq!(left["left_out"].as_array().unwrap().len(), 1);
    assert!(note(&left).contains("no On less Off, as a stretch was left out"));
    averages_nothing(&root, &left);

    let more = "[[recording]]\nfile = \"a.wav\"\nposition = \"DD\"\nstart_s = 0.0\nend_s = 15.0\n";
    entries(&root, &[off, on, last], more);
    let beside = doc(&root);
    assert!(beside["report"]["complication"]["on_less_off"].is_object());
    assert!(beside["readings"][3].get("complication").is_none());
    averages_nothing(&root, &beside);
}

/// A watch whose amplitude, rate and beat error drift steadily, with nothing
/// changed by the complication, and a pause of 4 minutes between the first
/// Off and On, in the first Off or in On: no effect (#4391). So too where
/// the unlock isn't heard and the beat error is the drop's.
#[test]
fn a_steady_drift_is_no_effect_whatever_the_pause() {
    for (at, unlock) in [(75.0, true), (40.0, true), (130.0, true), (130.0, false)] {
        let root = take("pause", 60.0);
        // The sound from second `from` of the watch's own time.
        let part = |from: f64, duration_s: f64| {
            let mut cfg = SynthConfig {
                duration_s,
                rate_s_per_day: 0.0,
                beat_error_ms: 0.4 + from / 1000.0,
                beat_error_drift_ms_per_s: 0.001,
                ..Default::default()
            };
            if !unlock {
                cfg.sounds[0].gain = 0.0;
            }
            generate(
                &cfg,
                move |t| 290.0 - (from + t) / 10.0,
                move |t| 10.0 - (from + t) / 20.0,
            )
        };
        let mut audio = part(0.0, at);
        audio.samples.extend(part(at + 240.0, 280.0 - at).samples);
        write_wav(&root.0.join("take/a.wav"), &audio).unwrap();
        let about = json!({"sample_rate": 48_000, "segments": ["a.wav"],
            "breaks": [{"frame": at * 48_000.0, "audio_s": at, "gap_s": 240.0}]});
        std::fs::write(root.0.join("take/session.json"), about.to_string()).unwrap();
        entries(&root, &STRETCHES, "");
        let doc = doc(&root);
        let found = &doc["report"]["complication"]["on_less_off"];
        let source = if unlock { "unlock" } else { "drop" };
        assert_eq!(found["beat_error_source"], source);
        assert_eq!(note(&doc).contains("beat error from the drop"), !unlock);
        for (key, most) in [
            ("amplitude_deg", 0.5),
            ("rate_s_per_day", 0.05),
            ("beat_error_ms", 0.01),
        ] {
            if unlock || key != "amplitude_deg" {
                let value = found[key]["value"].as_f64().unwrap();
                assert!(value.abs() < most, "{key}, a pause at {at} s: {value}");
            }
        }
    }
}

/// The same drift with part of a stretch masked: its figures are of the
/// sound left, so they are weighed at that sound's time (#4408). The first
/// leaves a piece of 5 s that the rate doesn't read, the second as much
/// sound before it as after.
#[test]
fn a_steady_drift_is_no_effect_whatever_is_masked() {
    for unlock in [true, false] {
        let root = take("masked", 1.0);
        let mut cfg = SynthConfig {
            duration_s: 280.0,
            rate_s_per_day: 0.0,
            beat_error_drift_ms_per_s: 0.001,
            ..Default::default()
        };
        if !unlock {
            cfg.sounds[0].gain = 0.0;
        }
        let audio = generate(&cfg, |t| 290.0 - t / 10.0, |t| 10.0 - t / 20.0);
        write_wav(&root.0.join("take/a.wav"), &audio).unwrap();
        for masked in [
            "[[95.0, 170.0]]",
            "[[120.0, 180.0]]",
            "[[0.0, 40.0], [100.0, 125.0], [245.0, 275.0]]",
        ] {
            entries(&root, &STRETCHES, "");
            let file = root.0.join("take/session.toml");
            let toml = std::fs::read_to_string(&file).unwrap();
            let with = format!("masked = {masked}\ncomplication");
            std::fs::write(&file, toml.replace("complication", &with)).unwrap();
            let doc = doc(&root);
            let found = &doc["report"]["complication"]["on_less_off"];
            let source = if unlock { "unlock" } else { "drop" };
            assert_eq!(found["beat_error_source"], source);
            for (key, most) in [
                ("amplitude_deg", 0.5),
                ("rate_s_per_day", 0.05),
                ("beat_error_ms", 0.01),
            ] {
                if unlock || key != "amplitude_deg" {
                    let value = found[key]["value"].as_f64().unwrap();
                    assert!(value.abs() < most, "{key}, masked {masked}: {value}");
                }
            }
        }
    }
}
