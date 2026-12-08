//! A take whose session file keeps `usb_whine = "v1"` is read through the
//! USB whine filter (#3015), and `analyze` says so in its settings; a take
//! without it, and any other recording, is read as the sound came.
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
    let dir = std::env::temp_dir().join(format!("otg-usb-whine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("take.wav");
    let made = tg(&["synth".as_ref(), wav.as_os_str(), "--duration=12".as_ref()]);
    assert!(made.status.success(), "{made:?}");
    let toml = format!("{fields}\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n");
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    (Dir(dir), wav)
}

fn settings(wav: &std::path::Path) -> serde_json::Value {
    let out = tg(&["analyze".as_ref(), wav.as_os_str(), "--json".as_ref()]);
    assert!(out.status.success(), "{out:?}");
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    doc["input"]["settings"].clone()
}

#[test]
fn analyze_reads_a_take_through_the_filter_its_session_file_keeps() {
    let (_on, wav) = take("on", "usb_whine = \"v1\"");
    assert_eq!(settings(&wav)["usb_whine"], "v1");
    let (_off, wav) = take("off", "");
    assert!(settings(&wav).get("usb_whine").is_none());
    let (_said_off, wav) = take("said-off", "usb_whine = \"off\"");
    assert!(settings(&wav).get("usb_whine").is_none());
}
