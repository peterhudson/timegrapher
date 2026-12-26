//! `session`, `long` and `series` on a take with an hour's file gone from
//! its start or its middle read no position on another's sound, and say why
//! (#4254, #4495, #4496).
use std::path::Path;
use std::process::{Command, Output};
use timegrapher_core::audio::write_wav;
use timegrapher_core::synth::{generate, SynthConfig};

/// Three hours, 20 s each, at +5, +60 and -90 s/d, in `dir`: a session file
/// listing each in a position of its own.
fn three_hours(dir: &Path) -> String {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let mut toml = "bph = 28800\nlift = 52\n".to_string();
    let (mut files, mut breaks) = (Vec::new(), Vec::new());
    for (i, (code, rate)) in [("DU", 5.0), ("DD", 60.0), ("CD", -90.0)]
        .iter()
        .enumerate()
    {
        let cfg = SynthConfig {
            duration_s: 20.0,
            rate_s_per_day: *rate,
            seed: i as u64,
            ..Default::default()
        };
        let file = format!("audio-00{}.wav", i + 1);
        write_wav(&dir.join(&file), &generate(&cfg, |_| 280.0, |_| 0.0)).unwrap();
        let from = 20 * i;
        breaks.push(serde_json::json!({"segment": file, "frame": 48_000 * from}));
        files.push(file);
        toml += &format!(
            "[[recording]]\nfile = \".\"\nposition = \"{code}\"\nsettle_s = 0.0\n\
             start_s = {from}.0\nend_s = {}.0\n",
            from + 20
        );
    }
    let about = serde_json::json!({
        "sample_rate": 48_000, "segments": files, "breaks": breaks[1..],
    });
    std::fs::write(dir.join("session.json"), about.to_string()).unwrap();
    std::fs::write(dir.join("session.toml"), &toml).unwrap();
    toml
}

fn timegrapher(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("TIMEGRAPHER_CONFIG_DIR", dir.join("config"))
        .args(args)
        .arg(dir)
        .output()
        .unwrap()
}

#[test]
fn a_position_after_an_hour_gone_is_left_out() {
    let dir = std::env::temp_dir().join(format!("tg-session-hour-gone-{}", std::process::id()));
    three_hours(&dir);
    std::fs::remove_file(dir.join("audio-002.wav")).unwrap();
    let run = |args: &[&str]| {
        let out = timegrapher(args, &dir);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let doc: serde_json::Value = serde_json::from_str(&run(&["session", "--json"])).unwrap();
    let doc = doc.get("result").unwrap_or(&doc);
    let read = doc["readings"].as_array().unwrap();
    assert_eq!(read.len(), 1, "{doc}");
    let left: Vec<_> = (doc["left_out"].as_array().unwrap().iter())
        .map(|l| l["why"].as_str().unwrap())
        .collect();
    assert_eq!(
        left,
        ["some of the take's sound is gone before this position's end"; 2]
    );
    let folder = dir.join("out");
    let long = ["long", "--out", folder.to_str().unwrap()];
    for args in [&long[..], &["series"]] {
        let said = "positions after sound gone from the middle left out";
        let text = run(args);
        assert!(
            text.contains(said) && !text.contains("3 positions"),
            "{text}"
        );
        let json = run(&[args, &["--json"]].concat());
        assert!(json.contains(r#""sound_gone""#), "{json}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whichever hour's file is gone, no command gives a figure of other sound
/// than the session file names: three positions, or one with all but its
/// second hour masked, or timed to it.
#[test]
fn no_hour_gone_puts_a_position_on_other_sound() {
    let dir = std::env::temp_dir().join(format!("tg-session-any-gone-{}", std::process::id()));
    let three = three_hours(&dir);
    let one = |times: &str| {
        format!(
            "bph = 28800\nlift = 52\n[[recording]]\nfile = \".\"\nposition = \"DD\"\n\
             settle_s = 0.0\n{times}\n"
        )
    };
    let masked = one("masked = [[0.0, 20.0], [40.0, 60.0]]");
    let timed = one("start_s = 20.0\nend_s = 40.0");
    let (up, down) = (("CH", 5.0), ("CB", 60.0));
    for (toml, last_gone) in [
        (&three, &[up, down][..]),
        (&masked, &[down]),
        (&timed, &[down]),
    ] {
        std::fs::write(dir.join("session.toml"), toml).unwrap();
        for gone in 1..=3 {
            let file = dir.join(format!("audio-00{gone}.wav"));
            std::fs::rename(&file, dir.join("away")).unwrap();
            let want = match gone {
                1 => &[][..],
                2 => &last_gone[..last_gone.len() - 1],
                _ => last_gone,
            };
            let run = |args: &[&str]| {
                let out = timegrapher(args, &dir);
                let doc: serde_json::Value =
                    serde_json::from_slice(&out.stdout).unwrap_or_default();
                let why = String::from_utf8(out.stderr).unwrap();
                (doc.get("result").cloned().unwrap_or(doc), why)
            };
            let (doc, why) = run(&["session", "--json"]);
            let rows = doc["readings"].as_array().cloned().unwrap_or_default();
            let read: Vec<_> = (rows.iter())
                .filter_map(|r| {
                    let rate = r["measurement"]["rate_s_per_day"].as_f64()?;
                    Some((r["position"].as_str()?, rate.round()))
                })
                .collect();
            let said = format!("{gone} gone of {toml}: {doc} {why}");
            assert_eq!(read, want, "{said}");
            let folder = dir.join("out");
            let long = ["long", "--json", "--out", folder.to_str().unwrap()];
            let (doc, why) = run(&long);
            let rate = doc["overall"]["rate_s_per_day"].as_f64();
            assert_eq!(rate.is_some(), !want.is_empty(), "{said}: {doc} {why}");
            if let [one] = want {
                assert_eq!(rate.unwrap().round(), one.1, "{said}: {doc}");
            }
            let (series, whys) = run(&["series", "--json"]);
            for text in [doc.to_string() + &why, series.to_string() + &whys] {
                let told = text.contains("sound is gone") || text.contains("\"sound_gone\"");
                assert_eq!(told, gone < 3, "{said}: {text}");
            }
            std::fs::rename(dir.join("away"), &file).unwrap();
        }
    }
    // In no position `session` refuses it; `long` reads it whole, but not
    // with its masks on other sound. So too where two stretches overlap.
    let nameless = masked.replace("position = \"DD\"\n", "");
    let twice = masked.clone() + masked.split_once("lift = 52\n").unwrap().1;
    for (toml, gone, want) in [
        (&nameless, 1, None),
        (&nameless, 2, None),
        (&nameless, 3, Some(60.0)),
        (&twice, 1, None),
        (&twice, 2, None),
        (&twice, 3, Some(60.0)),
    ] {
        std::fs::write(dir.join("session.toml"), toml).unwrap();
        let file = dir.join(format!("audio-00{gone}.wav"));
        std::fs::rename(&file, dir.join("away")).unwrap();
        let folder = dir.join("out");
        let long = ["long", "--json", "--out", folder.to_str().unwrap()];
        let out = timegrapher(&long, &dir);
        let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        let doc = doc.get("result").unwrap_or(&doc);
        let rate = doc["overall"]["rate_s_per_day"].as_f64().map(f64::round);
        assert_eq!(rate, want, "{gone} gone of {toml}: {doc}");
        std::fs::rename(dir.join("away"), &file).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
