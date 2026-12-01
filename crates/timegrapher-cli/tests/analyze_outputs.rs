//! `analyze` never writes over the recording it reads (#1876), reads
//! a take folder as the recording in it (#2092), and labels the clock
//! its windows CSV is on (#2186).
use std::{path::PathBuf, process::Command};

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

#[test]
fn an_output_naming_the_recording_is_refused_and_the_recording_kept() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-outputs-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("x.wav");
    let made = tg(&["synth".as_ref(), wav.as_os_str(), "--duration=10".as_ref()]);
    assert!(made.status.success(), "{made:?}");
    let before = std::fs::read(&wav).unwrap();
    for flag in ["--beats", "--windows", "--trend"] {
        let arg = format!("{flag}={}", wav.display());
        let out = tg(&[
            "analyze".as_ref(),
            wav.as_os_str(),
            "--bph=21600".as_ref(),
            arg.as_ref(),
        ]);
        assert!(!out.status.success(), "{flag}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("recording being read"), "{flag}: {err}");
        assert_eq!(
            std::fs::read(&wav).unwrap(),
            before,
            "{flag} changed the recording"
        );
    }
    let csv = dir.0.join("both.csv");
    let (b, w) = (
        format!("--beats={}", csv.display()),
        format!("--windows={}", csv.display()),
    );
    let out = tg(&["analyze".as_ref(), wav.as_os_str(), b.as_ref(), w.as_ref()]);
    assert!(!out.status.success(), "{out:?}");
    assert!(
        !csv.exists(),
        "nothing is written when two outputs share a file"
    );
}

/// A take folder, as the app saves one, is read as its one recording with
/// the take's own settings (its session file's calibre, lift and beat
/// rate) by `analyze`, `shape` and `profile`, giving the file's document, and that
/// recording is still refused as an output (#2092).
#[test]
fn a_take_folder_is_read_as_its_recording() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-outputs-take-{}", std::process::id())));
    let take = dir.0.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let wav = take.join("take_part01-001.wav");
    let made = tg(&[
        "synth".as_ref(),
        wav.as_os_str(),
        "--duration=40".as_ref(),
        "--bph=18000".as_ref(),
    ]);
    assert!(made.status.success(), "{made:?}");
    std::fs::write(
        take.join("session.toml"),
        "calibre = \"ETA 2824-2\"\nlift = 40\nbph = 18000\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let json = |command: &str, p: &std::path::Path| {
        let out = tg(&[command.as_ref(), p.as_os_str(), "--json".as_ref()]);
        assert!(out.status.success(), "{out:?}");
        let mut doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        doc.as_object_mut().unwrap().remove("software");
        doc
    };
    let file = json("analyze", &wav);
    assert_eq!(file["lift_deg"], 40.0, "the take's lift is read: {file}");
    assert_eq!(file["bph"], 18000, "{file}");
    assert!(file["take"].is_object(), "{file}");
    assert_eq!(json("analyze", &take), file);
    assert_eq!(json("shape", &take), json("shape", &wav));
    assert_eq!(json("profile", &take), json("profile", &wav));
    let before = std::fs::read(&wav).unwrap();
    let arg = format!("--beats={}", wav.display());
    let out = tg(&["analyze".as_ref(), take.as_os_str(), arg.as_ref()]);
    assert!(!out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("recording being read"));
    assert_eq!(std::fs::read(&wav).unwrap(), before);
    std::fs::copy(&wav, take.join("take_part01-002.wav")).unwrap();
    let out = tg(&["analyze".as_ref(), take.as_os_str()]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("a take folder of 2 recordings"), "{err}");
    assert!(!err.contains("extension"), "{err}");
}

/// The `--windows` CSV says which clock its rates are on, as `--trend`
/// does: `clock_ppm` blank on the sound card's clock, and with a known
/// correction the ppm, each rate corrected as the headline is (#2186).
#[test]
fn the_windows_csv_names_the_clock_its_rates_are_on() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-outputs-clock-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("x.wav");
    let made = tg(&[
        "synth".as_ref(),
        wav.as_os_str(),
        "--duration=40".as_ref(),
        "--rate=5".as_ref(),
    ]);
    assert!(made.status.success(), "{made:?}");
    let csv = dir.0.join("w.csv");
    let windows = |extra: Option<&str>| -> Vec<(f64, String)> {
        let mut args = vec![
            "analyze".as_ref(),
            wav.as_os_str(),
            "--bph=28800".as_ref(),
            "--windows".as_ref(),
            csv.as_os_str(),
        ];
        args.extend(extra.map(std::ffi::OsStr::new));
        let out = tg(&args);
        assert!(out.status.success(), "{out:?}");
        let text = std::fs::read_to_string(&csv).unwrap();
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().unwrap().split(',').collect();
        let at = |name: &str| header.iter().position(|h| *h == name).expect(name);
        let (rate, clock) = (at("rate_s_per_day"), at("clock_ppm"));
        let rows: Vec<(f64, String)> = lines
            .filter(|l| l.starts_with("rate,"))
            .map(|l| {
                let c: Vec<&str> = l.split(',').collect();
                assert_eq!(c.len(), header.len(), "{l}");
                (c[rate].parse().expect(l), c[clock].to_string())
            })
            .collect();
        assert!(!rows.is_empty(), "{text}");
        let amplitude_clocks: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("amplitude,"))
            .map(|l| l.rsplit(',').next().unwrap())
            .collect();
        assert!(!amplitude_clocks.is_empty(), "{text}");
        assert!(amplitude_clocks.iter().all(|c| *c == rows[0].1), "{text}");
        rows
    };
    let card = windows(None);
    assert!(card.iter().all(|(_, c)| c.is_empty()), "{card:?}");
    let corrected = windows(Some("--card-ppm=20"));
    assert!(
        corrected.iter().all(|(_, c)| c == "20.000"),
        "{corrected:?}"
    );
    assert_eq!(card.len(), corrected.len());
    // A card 20 ppm fast reads every rate 1.728 s/d slow.
    for ((raw, _), (fixed, _)) in card.iter().zip(&corrected) {
        assert!((fixed - raw - 1.728).abs() < 0.02, "{raw} {fixed}");
    }
}
