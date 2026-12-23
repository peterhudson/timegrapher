//! `timegrapher report` names no watch, folder or file its logs do: many
//! workshops name them after their customers, and the zip goes on a public
//! issue (#3645).
use std::path::{Path, PathBuf};
use std::process::Command;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tg(home: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("TIMEGRAPHER_CONFIG_DIR", home.join("settings"))
        .output()
        .unwrap()
}

#[test]
fn the_logs_of_a_report_name_no_watch_folder_or_file() {
    let name = format!("tg-report-names-{}", std::process::id());
    let dir = Dir(std::env::temp_dir().join(name));
    let home = dir.0.join("home");
    std::fs::create_dir_all(home.join("settings/logs")).unwrap();
    let watch = home.join("Timegrapher Data/Müller GMT");
    std::fs::create_dir_all(&watch).unwrap();
    std::fs::write(
        watch.join("watch.toml"),
        "id = \"0123456789abcdef\"\nname = \"Müller GMT\"\n",
    )
    .unwrap();
    // As the app wrote them before it kept the names out.
    let log = format!(
        "info  Saved 0:58 of sound in {0}/Timegrapher Data/Huber Chrono/takes/2026-12-23\n\
         error Can't read /media/Client Huber/letter.wav: not a sound file\n\
         error Couldn't save to Müller GMT: full\n",
        home.display()
    );
    std::fs::write(home.join("settings/logs/timegrapher.log"), &log).unwrap();
    std::fs::write(home.join("settings/crash-x.txt"), &log).unwrap();
    let out = dir.0.join("out");
    let note = "Müller GMT reads high";
    let run = tg(
        &home,
        &["report", "--note", note, "--out", out.to_str().unwrap()],
    );
    assert!(run.status.success(), "{run:?}");
    let zip = std::fs::read_dir(&out).unwrap().next().unwrap().unwrap();
    // Its entries are stored, not compressed.
    let bytes = std::fs::read(zip.path()).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    for private in ["Huber", "Müller", "letter"] {
        assert!(!text.contains(private), "{private} is in the zip");
    }
    for kept in [
        "Saved 0:58 of sound in ~/…\n",
        "Can't read /…/….wav: not a sound file\n",
        "Couldn't save to <watch>: full\n",
    ] {
        assert_eq!(text.matches(kept).count(), 2, "{kept:?}");
    }
    assert!(text.contains("<watch> reads high"), "the note");
}

/// Nor does what is made from a recording named after a watch: one in
/// `~/Timegrapher Data`, or in a Watches folder kept elsewhere that the
/// recording is in.
#[test]
fn a_recording_named_after_a_watch_is_named_nowhere_in_its_report() {
    let name = format!("tg-report-named-{}", std::process::id());
    let dir = Dir(std::env::temp_dir().join(name));
    let home = dir.0.join("home");
    for (root, take) in [
        ("home/Timegrapher Data", "loose"),
        ("Moved Data", "Moved Data/Huber Chrono/takes/one"),
    ] {
        let _ = std::fs::remove_dir_all(&dir.0);
        let root = dir.0.join(root);
        std::fs::create_dir_all(root.join("Huber Chrono")).unwrap();
        std::fs::create_dir_all(home.join("settings/logs")).unwrap();
        std::fs::write(root.join("library.toml"), "format = 1\n").unwrap();
        std::fs::write(
            root.join("Huber Chrono/watch.toml"),
            "id = \"0123456789abcdef\"\nname = \"Huber Chrono\"\n",
        )
        .unwrap();
        let log = "error Couldn't save to Huber Chrono: full\n\
                   warn  \"Frau Huber.opus\" can't be added to a watch.\n";
        std::fs::write(home.join("settings/logs/timegrapher.log"), log).unwrap();
        let wav = dir.0.join(take).join("Huber Chrono.wav");
        std::fs::create_dir_all(wav.parent().unwrap()).unwrap();
        let clean = timegrapher_core::synth::SynthConfig {
            duration_s: 12.0,
            ..Default::default()
        };
        let audio = timegrapher_core::synth::generate(&clean, |_| 275.0, |_| 0.0);
        timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
        // As a report's excerpt, or `doctor --save`, leaves beside it.
        let side = dir.0.join(take).join("Huber Chrono.wav.json");
        std::fs::write(side, r#"{"notes": "Huber Chrono, dial up"}"#).unwrap();
        let out = dir.0.join("out");
        let (wav, to) = (wav.to_str().unwrap(), out.to_str().unwrap());
        let note = "Huber Chrono reads high";
        let run = tg(&home, &["report", wav, "--note", note, "--out", to]);
        assert!(run.status.success(), "{run:?}");
        let zip = std::fs::read_dir(&out).unwrap().next().unwrap().unwrap();
        let files = timegrapher_core::archive::read_zip(&zip.path()).unwrap();
        assert!(files.iter().any(|(p, _)| p == "results/analyze-whole.json"));
        for (path, bytes) in &files {
            let text = String::from_utf8_lossy(bytes);
            assert!(!text.contains("Huber"), "{take}: {path}:\n{text}");
        }
    }
}
