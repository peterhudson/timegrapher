//! A take whose session file keeps `usb_whine = "v2"` is read through the
//! USB whine filter (#3015), and `analyze`, `session`, `long` and `series`
//! say so in their settings; a take without it, and any other recording,
//! is read as the sound came. Each take here carries a whine.
use std::path::PathBuf;
use std::process::Command;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tg(args: &[&std::ffi::OsStr]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .output()
        .unwrap()
}

/// A 12 s take in a folder of its own, its session file with `fields`.
fn take(name: &str, fields: &str) -> (Dir, PathBuf) {
    take_of(name, fields, 12)
}

/// A take `seconds` long in a folder of its own, its session file with
/// `fields`.
fn take_of(name: &str, fields: &str, seconds: u32) -> (Dir, PathBuf) {
    let dir = std::env::temp_dir().join(format!("otg-usb-whine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("take.wav");
    let duration = format!("--duration={seconds}");
    let made = tg(&["synth".as_ref(), wav.as_os_str(), duration.as_ref()]);
    assert!(made.status.success(), "{made:?}");
    whine(&wav);
    let toml = format!("{fields}\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n");
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    (Dir(dir), wav)
}

/// Add a USB whine to the take: lines at k kHz on a card clock 20 ppm fast,
/// k = 1 to 8, each 0.003 of full scale, so that the filter finds them in
/// the first 10 s block and the figures read through it differ.
fn whine(wav: &std::path::Path) {
    use timegrapher_core::audio;
    let mut a = audio::load(wav).unwrap();
    let fs = f64::from(a.sample_rate);
    for (i, v) in a.samples.iter_mut().enumerate() {
        let t = i as f64 / fs;
        let lines: f64 = (1..=8)
            .map(|k| {
                0.003 * (std::f64::consts::TAU * f64::from(k) * 1000.0 * (1.0 + 20e-6) * t).sin()
            })
            .sum();
        *v += lines as f32;
    }
    audio::write_wav(wav, &a).unwrap();
}

fn settings(wav: &std::path::Path) -> serde_json::Value {
    let out = tg(&["analyze".as_ref(), wav.as_os_str(), "--json".as_ref()]);
    assert!(out.status.success(), "{out:?}");
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    doc["input"]["settings"].clone()
}

#[test]
fn analyze_reads_a_take_through_the_filter_its_session_file_keeps() {
    let (_on, wav) = take("on", "usb_whine = \"v2\"");
    assert_eq!(settings(&wav)["usb_whine"], "v2");
    let (_off, wav) = take("off", "");
    assert!(settings(&wav).get("usb_whine").is_none());
    let (_said_off, wav) = take("said-off", "usb_whine = \"off\"");
    assert!(settings(&wav).get("usb_whine").is_none());
}

/// `session` and `long` read the take through the filter too, and say so
/// beside their readings, as `analyze` does (Max 133 on #3024): the same
/// sound read with it on gives other figures than with it off.
#[test]
fn session_and_long_say_the_filter_a_take_is_read_through() {
    let mut read = Vec::new();
    for (name, fields, said) in [
        ("on-reports", "usb_whine = \"v2\"", Some("v2")),
        ("off-reports", "", None),
    ] {
        let (dir, wav) = take(name, fields);
        let session = doc(&[
            "session".as_ref(),
            dir.0.as_os_str(),
            "--json".as_ref(),
            "--settle=2".as_ref(),
        ]);
        let long = doc(&["long".as_ref(), wav.as_os_str(), "--json".as_ref()]);
        for (kind, d) in [("session", &session), ("long", &long)] {
            let s = &d["input"]["settings"];
            assert_eq!(
                s.get("usb_whine").and_then(|v| v.as_str()),
                said,
                "{kind}, {name}: {s}"
            );
        }
        read.push((figures(session), figures(long)));
        drop(dir);
    }
    assert_ne!(read[0].0, read[1].0, "session reads through the filter");
    assert_ne!(read[0].1, read[1].1, "long reads through the filter");
}

/// Each command names the filter in its text, and the reports in their
/// facts, where the take was read through it, and nowhere else (#3474).
#[test]
fn the_text_and_the_reports_name_the_filter() {
    const SAID: &str = "Filter       Reduce USB Whine on\n";
    const ROW: &str = "<tr><th>Filter</th><td>Reduce USB Whine on</td></tr>";
    for (name, fields, n) in [("on-text", "usb_whine = \"v2\"", 1), ("off-text", "", 0)] {
        let (dir, wav) = take(name, fields);
        let (folder, page) = (dir.0.as_os_str(), "report.html");
        let session_out = dir.0.join("session-out");
        let long_out = dir.0.join("long-out");
        let outs = [
            tg(&["analyze".as_ref(), wav.as_os_str()]),
            tg(&["series".as_ref(), wav.as_os_str()]),
            tg(&[
                "long".as_ref(),
                wav.as_os_str(),
                "--out".as_ref(),
                long_out.as_os_str(),
            ]),
            tg(&[
                "session".as_ref(),
                folder,
                "--settle=2".as_ref(),
                "--out".as_ref(),
                session_out.as_os_str(),
            ]),
        ];
        for out in outs {
            assert!(out.status.success(), "{out:?}");
            let text = String::from_utf8(out.stdout).unwrap();
            assert_eq!(text.matches(SAID).count(), n, "{name}: {text}");
        }
        for out in [session_out, long_out] {
            let html = std::fs::read_to_string(out.join(page)).unwrap();
            assert_eq!(html.matches(ROW).count(), n, "{name}: {}", out.display());
        }
    }
}

fn doc(args: &[&std::ffi::OsStr]) -> serde_json::Value {
    let out = tg(args);
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A document without its input, paths and times: what was read.
fn figures(mut d: serde_json::Value) -> String {
    for k in ["input", "software", "out", "generated"] {
        d.as_object_mut().unwrap().remove(k);
    }
    d.to_string()
}

/// `series` reads the take through the filter too, and says so (Max 133
/// on #3024): a take long enough for a stretch of readings.
#[test]
fn series_says_the_filter_a_take_is_read_through() {
    let mut read = Vec::new();
    for (name, fields, said) in [
        ("on-series", "usb_whine = \"v2\"", Some("v2")),
        ("off-series", "", None),
    ] {
        let (dir, wav) = take_of(name, fields, 90);
        let d = doc(&["series".as_ref(), wav.as_os_str(), "--json".as_ref()]);
        let s = &d["input"]["settings"];
        assert_eq!(
            s.get("usb_whine").and_then(|v| v.as_str()),
            said,
            "{name}: {s}"
        );
        read.push(figures(d));
        drop(dir);
    }
    assert_ne!(read[0], read[1], "series reads through the filter");
}

/// `session`'s text says where the set beat rate isn't the one heard, for
/// each reading (#2906), and once that its characteristic values are over
/// the six (#2998).
#[test]
fn the_text_says_a_set_rate_not_heard_and_values_over_the_six() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-said-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("take.wav");
    let made = tg(&[
        "synth".as_ref(),
        wav.as_os_str(),
        "--bph=17570".as_ref(),
        "--duration=20".as_ref(),
    ]);
    assert!(made.status.success(), "{made:?}");
    let entry = |p: &str| format!("[[recording]]\nfile = \"take.wav\"\nposition = \"{p}\"\n");
    let toml = ["DU", "1H30"].map(entry).concat();
    std::fs::write(dir.0.join("session.toml"), toml).unwrap();
    let text = |bph: &str| {
        let out = tg(&[
            "session".as_ref(),
            dir.0.as_os_str(),
            "--settle=2".as_ref(),
            bph.as_ref(),
        ]);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let set = text("--bph=18000");
    assert_eq!(set.matches("Set rate     ").count(), 2, "{set}");
    assert_eq!(
        set.matches("The characteristic values take in only")
            .count(),
        1,
        "{set}"
    );
    assert!(!text("--bph=17570").contains("Set rate     "));
}
