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
