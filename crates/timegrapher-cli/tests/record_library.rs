//! `timegrapher record --watch NAME` without a FOLDER: the session folder
//! is made among the takes of a watch in the app's library, with the
//! watch's settings, and the library is not touched while the app has it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use timegrapher_core::library::{Library, Watch, TAKES};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-record-lib-{name}-{}", std::process::id()));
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

fn record(args: &[&str], file: &Path) -> Output {
    bin()
        .arg("record")
        .args(args)
        .args([
            "--file",
            file.to_str().unwrap(),
            "--seconds",
            "35",
            "--json",
        ])
        .output()
        .unwrap()
}

fn doc(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A recording into a library is never listed as one that can't be read,
/// neither while its sound comes in nor after, while `record` measures it
/// before it writes the session's `session.toml` (#4432).
#[test]
fn a_session_being_recorded_is_not_called_unreadable() {
    let d = scratch("not-unreadable");
    let root = d.join("Timegrapher Data");
    let dir = (Library::create(&root).unwrap())
        .add(&Watch::new("Pepsi"))
        .unwrap();
    let wav = d.join("watch.wav");
    let made = ["synth", wav.to_str().unwrap(), "--duration", "900"];
    assert!(bin().args(made).output().unwrap().status.success());
    let mut child = bin()
        .args(["record", "--watch", "Pepsi", "--position", "DU", "--json"])
        .args(["--seconds", "900", "--library", root.to_str().unwrap()])
        .args(["--file", wav.to_str().unwrap()])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut before_its_file = 0;
    let status = loop {
        let lib = Library::read(&root).unwrap();
        assert!(lib.unreadable.is_empty(), "{:?}", lib.unreadable);
        before_its_file += u32::from(lib.watches[0].takes.is_empty());
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(status.success());
    assert!(before_its_file > 1, "looked while it recorded");
    let lib = Library::read(&root).unwrap();
    assert_eq!(lib.watches[0].takes.len(), 1);
    let left = fs::read_dir(dir.join(TAKES)).unwrap().count();
    assert_eq!(left, 1, "no lock file is left");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn record_files_a_test_under_a_library_watch() {
    let d = scratch("watch");
    let wav = synth(&d);
    let root = d.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    let mut w = Watch::new("Pepsi");
    w.bph = Some(28800);
    w.lift = Some(53.0);
    let dir = lib.add(&w).unwrap();
    let lib_arg = root.to_str().unwrap();

    // While the app has the library open, nothing is recorded into it.
    let out = record(
        &["--watch", "Pepsi", "--library", lib_arg, "--position", "DU"],
        &wav,
    );
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("quit the app"), "{err}");
    assert_eq!(fs::read_dir(dir.join(TAKES)).unwrap().count(), 0);
    drop(lib);

    // The watch named in any case; its beat rate and lift angle are used.
    let j = doc(&record(
        &["--watch", "pepsi", "--library", lib_arg, "--position", "DU"],
        &wav,
    ));
    assert_eq!(j["library_watch"], "Pepsi");
    assert_eq!(j["check"]["bph"], 28800);
    assert_eq!(j["input"]["settings"]["lift_deg"], 53.0);
    let session = PathBuf::from(j["session_file"].as_str().unwrap());
    let folder = session.parent().unwrap().to_path_buf();
    assert_eq!(folder.parent().unwrap(), dir.join(TAKES));
    let text = fs::read_to_string(&session).unwrap();
    assert!(text.contains("watch = \"Pepsi\""), "{text}");
    assert!(text.contains("lift = 53"), "{text}");

    // The next position goes into the same folder, given as FOLDER.
    let j = doc(&record(
        &[folder.to_str().unwrap(), "--position", "DD"],
        &wav,
    ));
    assert!(j["library_watch"].is_null());
    let lib = Library::open(&root).unwrap();
    let takes = &lib.find("Pepsi").unwrap().takes;
    assert_eq!(takes.len(), 1);
    assert_eq!(takes[0].positions, ["DU", "DD"]);
    assert!(!takes[0].incomplete);
    // And while the app has it open, not even that.
    let out = record(&[folder.to_str().unwrap(), "--position", "CU"], &wav);
    assert_eq!(out.status.code(), Some(1));
    drop(lib);

    // No such watch, no library, or neither FOLDER nor --watch.
    let out = record(
        &[
            "--watch",
            "Daytona",
            "--library",
            lib_arg,
            "--position",
            "DU",
        ],
        &wav,
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no watch called \"Daytona\""));
    let elsewhere = d.join("elsewhere");
    let out = record(
        &[
            "--watch",
            "Pepsi",
            "--library",
            elsewhere.to_str().unwrap(),
            "--position",
            "DU",
        ],
        &wav,
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(!elsewhere.exists());
    let out = record(&["--position", "DU"], &wav);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--watch NAME"));
    let _ = fs::remove_dir_all(&d);
}

/// A Power Reserve Test filed into a library is one take, as the app
/// files one: the recording itself, named by its start and "Power
/// Reserve", with its own session file and the run beside it, so the app
/// opens it on its run (#1732).
#[test]
fn a_power_reserve_test_is_filed_as_the_app_files_one() {
    let d = scratch("reserve");
    let wav = synth(&d);
    let root = d.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    let mut w = Watch::new("YM42");
    w.bph = Some(28800);
    let dir = lib.add(&w).unwrap();
    drop(lib);
    let out = bin()
        .args(["record", "--watch", "YM42", "--library"])
        .arg(&root)
        .args(["--position", "CR", "--power-reserve", "--json", "--file"])
        .arg(&wav)
        .output()
        .unwrap();
    let j = doc(&out);
    let takes: Vec<PathBuf> = fs::read_dir(dir.join(TAKES))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(takes.len(), 1, "{takes:?}");
    let take = &takes[0];
    let name = take.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.ends_with(" Power Reserve"), "{name}");
    assert_eq!(j["take"], take.to_str().unwrap());
    assert_eq!(
        j["session_file"],
        take.join("session.toml").to_str().unwrap()
    );
    // One folder: the sound, its session file naming itself, and the run.
    let manifest = fs::read_to_string(take.join("session.toml")).unwrap();
    assert!(manifest.contains("file = \".\""), "{manifest}");
    assert!(take.join("power-reserve.json").is_file());
    assert!(take.join("session.json").is_file());
    let inner: Vec<_> = fs::read_dir(take)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    assert!(inner.is_empty(), "{inner:?}");
    // The library reads it as the app's: a Power Reserve take with its run.
    let lib = Library::read(&root).unwrap();
    let t = &lib.find("YM42").unwrap().takes[0];
    assert!(t.power_reserve.is_some(), "{t:?}");
    assert_eq!(t.positions, ["CR"]);
    // And `session` reads the run from it, as from an app-made take.
    let s = bin()
        .arg("session")
        .arg(take)
        .arg("--json")
        .output()
        .unwrap();
    assert!(doc(&s)["power_reserve"].is_object());
    let _ = fs::remove_dir_all(&d);
}

/// While the app has the library open, a take is not recorded into
/// through a link either: to the take, to its watch, or to the library
/// (#1641). The take's session file is left as it was.
#[cfg(unix)]
#[test]
fn record_through_a_link_into_the_library_is_refused_while_the_app_has_it() {
    let d = scratch("link");
    let wav = synth(&d);
    let root = d.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    drop(lib);
    let take = dir.join(TAKES).join("first");
    let j = doc(&record(&[take.to_str().unwrap(), "--position", "DU"], &wav));
    let session = PathBuf::from(j["session_file"].as_str().unwrap());
    let before = fs::read(&session).unwrap();
    let links = d.join("links");
    fs::create_dir_all(&links).unwrap();
    let link = |name: &str, to: &Path| {
        let l = links.join(name);
        std::os::unix::fs::symlink(to, &l).unwrap();
        l
    };
    let aliases = [
        link("take", &take),
        link("watch", &dir).join(TAKES).join("first"),
        link("watch-new", &dir).join(TAKES).join("second"),
        link("library", &root)
            .join(dir.strip_prefix(&root).unwrap())
            .join(TAKES)
            .join("first"),
    ];
    let held = Library::open(&root).unwrap();
    assert!(held.read_only.is_none(), "this test holds the lock");
    for alias in &aliases {
        let out = record(&[alias.to_str().unwrap(), "--position", "DD"], &wav);
        assert_eq!(out.status.code(), Some(1), "{}", alias.display());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("quit the app"), "{}: {err}", alias.display());
    }
    assert_eq!(fs::read(&session).unwrap(), before);
    assert!(!dir.join(TAKES).join("second").exists());
    drop(held);
    let _ = fs::remove_dir_all(&d);
}

/// A run refused for its options (`--seconds 0`, a negative `--wind-h`)
/// leaves no take folder in the watch: they are checked before the
/// session folder is made (#1988 N3, Max on #2268).
#[test]
fn a_refused_run_leaves_no_take_in_the_watch() {
    let d = scratch("refused");
    let wav = d.join("none.wav");
    let root = d.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    drop(lib);
    // (flag, the arguments that give it a value it refuses)
    let refused: [(&str, &[&str]); 2] = [
        ("--seconds", &["--seconds", "0"]),
        ("--wind-h", &["--wind-h=-1"]),
    ];
    for (flag, bad) in refused {
        let out = bin()
            .args(["record", "--watch", "Pepsi", "--library"])
            .arg(&root)
            .args(["--position", "DU", "--file"])
            .arg(&wav)
            .args(bad)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{flag}: {err}");
        assert!(err.contains(flag), "{flag}: {err}");
        assert_eq!(fs::read_dir(dir.join(TAKES)).unwrap().count(), 0, "{flag}");
    }
    let _ = fs::remove_dir_all(&d);
}

/// A run whose input can't be opened leaves no session folder behind,
/// given as FOLDER or made in a watch; a folder already there stays, even
/// an empty one (#2840).
#[test]
fn a_run_whose_input_fails_leaves_no_folder() {
    let d = scratch("no-input");
    let missing = d.join("missing.wav");
    let root = d.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("Pepsi")).unwrap();
    drop(lib);
    let refused = |args: &[&str]| {
        let out = record(args, &missing);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {err}");
        assert!(err.contains("missing.wav: "), "{args:?}: {err}");
    };
    let new = d.join("tests").join("new");
    refused(&[new.to_str().unwrap(), "--position", "DU"]);
    assert!(!d.join("tests").exists());
    let mine = d.join("mine");
    fs::create_dir(&mine).unwrap();
    refused(&[mine.to_str().unwrap(), "--position", "DU"]);
    assert!(mine.is_dir(), "a folder already there is kept");
    let library = root.to_str().unwrap();
    refused(&["--watch", "Pepsi", "--library", library, "--position", "DU"]);
    assert_eq!(fs::read_dir(dir.join(TAKES)).unwrap().count(), 0);
    let _ = fs::remove_dir_all(&d);
}

/// `record --watch` reads a take of a watch with a calibre at the lift angle
/// and beat rate the calibre gives now, not the watch's copy from when it was
/// picked; `--calibre` gives its own, and a watch without one keeps its own
/// (#4203).
#[test]
fn record_reads_a_watch_at_its_calibres_figures_of_today() {
    let d = scratch("calibre-now");
    let wav = synth(&d);
    let custom = |name: &str, bph: u32, lift: f64| serde_json::json!({"name": name, "bph": bph, "lift_angle_deg": lift});
    let config = d.join("config");
    fs::create_dir_all(&config).unwrap();
    let store = serde_json::json!({
        "schema": "timegrapher.user-calibres/1",
        "custom": [custom("Mine", 28_800, 53.0), custom("Other", 28_800, 50.0)],
    });
    fs::write(config.join("calibres.json"), store.to_string()).unwrap();
    let root = d.join("Timegrapher Data");
    let mut lib = Library::create(&root).unwrap();
    // Mine was 21600 and 48° when the watch's calibre was picked.
    for (name, calibre) in [("Pepsi", Some("Mine")), ("Plain", None)] {
        let mut w = Watch::new(name);
        w.calibre = calibre.map(Into::into);
        (w.bph, w.lift) = (Some(21_600), Some(48.0));
        lib.add(&w).unwrap();
    }
    drop(lib);
    let set = |watch: &str, extra: &[&str]| {
        let out = bin()
            .env("TIMEGRAPHER_CONFIG_DIR", &config)
            .args(["record", "--watch", watch, "--position", "DU", "--json"])
            .args(["--library", root.to_str().unwrap()])
            .args(["--file", wav.to_str().unwrap(), "--seconds", "35"])
            .args(extra)
            .output()
            .unwrap();
        let j = doc(&out);
        let text = fs::read_to_string(j["session_file"].as_str().unwrap()).unwrap();
        let m: timegrapher_core::session::Manifest = toml::from_str(&text).unwrap();
        (m.bph, m.lift)
    };
    assert_eq!(set("Pepsi", &[]), (Some(28_800), Some(53.0)));
    assert_eq!(
        set("Pepsi", &["--calibre", "Other"]),
        (Some(28_800), Some(50.0))
    );
    assert_eq!(set("Pepsi", &["--lift", "47"]), (Some(28_800), Some(47.0)));
    assert_eq!(
        set("Pepsi", &["--bph", "18000"]),
        (Some(18_000), Some(53.0))
    );
    assert_eq!(set("Plain", &[]), (Some(21_600), Some(48.0)));
    let _ = fs::remove_dir_all(&d);
}

/// A watch the app made from a take can keep the short calibre name the
/// take's file gave: it is read as a session file's is, with the note,
/// while the same name typed beside it is refused (#4262).
#[test]
fn a_watchs_own_short_calibre_name_still_records() {
    let d = scratch("short-calibre");
    let wav = synth(&d);
    let root = d.join("Timegrapher Data");
    let mut w = Watch::new("Roam");
    w.calibre = Some("9015".into());
    let dir = Library::create(&root).unwrap().add(&w).unwrap();
    let at = ["--watch", "Roam", "--library", root.to_str().unwrap()];
    let args = [&at[..], &["--position", "DU"]].concat();
    let typed = record(&[&args[..], &["--calibre", "9015"]].concat(), &wav);
    assert_eq!(typed.status.code(), Some(1));
    let why = String::from_utf8_lossy(&typed.stderr);
    assert!(why.contains("names more than one calibre"), "{why}");
    assert_eq!(fs::read_dir(dir.join(TAKES)).unwrap().count(), 0);
    let out = record(&args, &wav);
    let set = &doc(&out)["input"]["settings"];
    assert_eq!(set["calibre"], "Miyota 9015");
    assert_eq!(set["lift_deg"], 51.0);
    let note = String::from_utf8_lossy(&out.stderr);
    assert!(note.contains("It also names Ronda 9015."), "{note}");
    let _ = fs::remove_dir_all(&d);
}

/// A calibre the table doesn't have in a watch's own file is a label, as in
/// a session file: the take records at the watch's own beat rate and lift
/// angle and keeps the name as written, while the same name typed is
/// refused (#4304).
#[test]
fn a_watchs_own_unknown_calibre_is_a_label() {
    let d = scratch("unknown-calibre");
    let wav = synth(&d);
    let root = d.join("Timegrapher Data");
    let mut w = Watch::new("Heirloom");
    w.calibre = Some("Grandad".into());
    (w.bph, w.lift) = (Some(28_800), Some(47.0));
    let dir = Library::create(&root).unwrap().add(&w).unwrap();
    let at = ["--watch", "Heirloom", "--library", root.to_str().unwrap()];
    let args = [&at[..], &["--position", "DU"]].concat();
    let typed = record(&[&args[..], &["--calibre", "Grandad"]].concat(), &wav);
    assert_eq!(typed.status.code(), Some(1));
    let why = String::from_utf8_lossy(&typed.stderr);
    assert!(why.contains("not in the catalogue"), "{why}");
    assert_eq!(fs::read_dir(dir.join(TAKES)).unwrap().count(), 0);
    let j = doc(&record(&args, &wav));
    assert_eq!(j["input"]["settings"]["calibre"], "Grandad");
    let take = Path::new(j["take"].as_str().unwrap()).join("session.toml");
    for file in [Path::new(j["session_file"].as_str().unwrap()), &take] {
        let text = fs::read_to_string(file).unwrap();
        let m: timegrapher_core::session::Manifest = toml::from_str(&text).unwrap();
        assert_eq!(m.calibre.as_deref(), Some("Grandad"), "{text}");
        assert_eq!((m.bph, m.lift), (Some(28_800), Some(47.0)), "{text}");
    }
    let _ = fs::remove_dir_all(&d);
}
