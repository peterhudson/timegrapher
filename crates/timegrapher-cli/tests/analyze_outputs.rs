//! `analyze`, `shape`, `profile`, `doctor` and `record` never write over the
//! recording they read (#1876, #3401); `analyze` reads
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

/// Every command that reads a recording and writes a file refuses the
/// recording as that file, by its name or by a hard link to it, with exit
/// 2 and the recording kept; an export to a file of its own is written
/// (#3401).
#[test]
fn no_command_writes_over_the_recording_it_reads() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-overwrite-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("x.wav");
    let made = tg(&["synth".as_ref(), wav.as_os_str(), "--duration=12".as_ref()]);
    assert!(made.status.success(), "{made:?}");
    let before = std::fs::read(&wav).unwrap();
    // Named as an export would be, in a folder of its own.
    let links = dir.0.join("links");
    std::fs::create_dir(&links).unwrap();
    let link = links.join("alias.csv");
    std::fs::hard_link(&wav, &link).unwrap();
    let run = |command: &str, flag: &str, to: &std::path::Path| {
        let mut args: Vec<&std::ffi::OsStr> = vec![command.as_ref()];
        if command == "doctor" {
            args.push("--file".as_ref());
        }
        args.extend([wav.as_os_str(), flag.as_ref(), to.as_os_str()]);
        tg(&args)
    };
    for (command, flag) in [
        ("analyze", "--windows"),
        ("shape", "--templates"),
        ("profile", "--svg"),
        ("doctor", "--save"),
    ] {
        for to in [&wav, &link] {
            let out = run(command, flag, to);
            assert_eq!(out.status.code(), Some(2), "{command} {to:?}: {out:?}");
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(
                err.contains(flag) && err.contains("recording being read"),
                "{command}: {err}"
            );
            assert!(
                std::fs::read(&wav).unwrap() == before,
                "{command} {to:?} changed the recording"
            );
        }
        let own = dir.0.join(format!("{command}.out"));
        let out = run(command, flag, &own);
        assert!(out.status.success(), "{command}: {out:?}");
        assert!(std::fs::metadata(&own).unwrap().len() > 0, "{command}");
    }
    // `doctor --save` writes a sidecar too: it may not take the place of
    // the take's `session.json`. A copy beside the recording is saved.
    let record = dir.0.join("session.json");
    std::fs::write(&record, "{}").unwrap();
    let out = run("doctor", "--save", &dir.0.join("session"));
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert_eq!(std::fs::read(&record).unwrap(), b"{}");
    let copy = dir.0.join("copy.wav");
    let out = run("doctor", "--save", &copy);
    assert!(out.status.success(), "{out:?}");
    assert!(copy.exists());
}

/// `doctor --file FOLDER` is held to the recording in the folder, and a WAV
/// kept as FLAC keeps its name: a new WAV under it would be read in the
/// FLAC's place (#3401).
#[test]
fn doctor_saves_over_no_file_of_a_take_folder() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-doctor-take-{}", std::process::id())));
    let take = dir.0.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let wav = dir.0.join("x.wav");
    let flac = take.join("take_part01-001.flac");
    let made = tg(&["synth".as_ref(), wav.as_os_str(), "--duration=12".as_ref()]);
    assert!(made.status.success(), "{made:?}");
    let cut = ["excerpt".as_ref(), wav.as_os_str(), "--out".as_ref()];
    let made = tg(&[&cut[..], &[flac.as_os_str()]].concat());
    assert!(made.status.success(), "{made:?}");
    let record = take.join("session.json");
    std::fs::write(&record, "{}").unwrap();
    let link = dir.0.join("f.wav");
    std::fs::hard_link(&flac, &link).unwrap();
    let before = std::fs::read(&flac).unwrap();
    let gone = take.join("take_part01-001.wav");
    for (file, save) in [
        (&take, &flac),
        (&take, &link),
        (&take, &record),
        (&take, &gone),
        (&gone, &gone),
    ] {
        let out = tg(&[
            "doctor".as_ref(),
            "--file".as_ref(),
            file.as_os_str(),
            "--save".as_ref(),
            save.as_os_str(),
        ]);
        assert_eq!(out.status.code(), Some(2), "{file:?} {save:?}: {out:?}");
        assert!(std::fs::read(&flac).unwrap() == before, "{save:?}");
        assert_eq!(std::fs::read(&record).unwrap(), b"{}", "{save:?}");
        assert!(!gone.exists(), "{save:?}");
    }
}

/// `record --file` refuses its recording as the `--live` file, before the
/// session folder is made (#3401).
#[test]
fn record_keeps_its_live_file_off_the_recording() {
    let dir = Dir(std::env::temp_dir().join(format!("otg-record-live-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("x.wav");
    let made = tg(&["synth".as_ref(), wav.as_os_str(), "--duration=12".as_ref()]);
    assert!(made.status.success(), "{made:?}");
    // The live file is written as its name with .tmp first.
    std::fs::hard_link(&wav, dir.0.join("live.tmp")).unwrap();
    let before = std::fs::read(&wav).unwrap();
    let session = dir.0.join("session");
    // The recording given as its file, and as the folder that holds it.
    let json = dir.0.join("live.json");
    for (file, live) in [(&wav, &wav), (&wav, &json), (&dir.0, &wav), (&dir.0, &json)] {
        let out = tg(&[
            "record".as_ref(),
            session.as_os_str(),
            "--position=DU".as_ref(),
            "--seconds=2".as_ref(),
            "--file".as_ref(),
            file.as_os_str(),
            "--live".as_ref(),
            live.as_os_str(),
        ]);
        assert_eq!(out.status.code(), Some(2), "{file:?} {live:?}: {out:?}");
        assert!(
            std::fs::read(&wav).unwrap() == before,
            "{file:?} {live:?} changed the recording"
        );
        assert!(!session.exists(), "{file:?} {live:?}");
    }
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

/// An export to a named pipe is written to its reader: the check that an
/// output is not the recording never opens the pipe, which would wait for
/// a writer for ever (#3401).
#[cfg(unix)]
#[test]
fn an_export_to_a_named_pipe_reaches_its_reader() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let dir = Dir(std::env::temp_dir().join(format!("otg-pipe-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let wav = dir.0.join("x.wav");
    let made = tg(&["synth".as_ref(), wav.as_os_str(), "--duration=12".as_ref()]);
    assert!(made.status.success(), "{made:?}");
    let pipe = dir.0.join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let got = dir.0.join("got.csv");
    let mut reader = Command::new("cat")
        .arg(&pipe)
        .stdout(std::fs::File::create(&got).unwrap())
        .spawn()
        .unwrap();
    let mut shape = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .arg("shape")
        .arg(&wav)
        .arg("--templates")
        .arg(&pipe)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let limit = Instant::now() + Duration::from_secs(120);
    while shape.try_wait().unwrap().is_none() && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = shape.kill();
    let ended = shape.wait().unwrap();
    if !ended.success() {
        let _ = (reader.kill(), reader.wait());
        panic!("shape did not write to the pipe within 120 s: {ended:?}");
    }
    assert!(reader.wait().unwrap().success());
    let text = std::fs::read_to_string(&got).unwrap();
    assert!(text.starts_with("time_ms,even,odd\n"), "{text}");
}
