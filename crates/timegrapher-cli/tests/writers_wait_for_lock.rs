//! Each writer that core's `temp_lock` guards waits while another holds
//! its lock and writes nothing until it is let go (#2744): `long --out`
//! and `session --out` for their report folder, and `record` before it
//! adds its take to the session file. The test holds the lock itself, so
//! the outcome never rests on timing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("otg-lock-wait-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    Dir(d)
}

fn start(config: &Path, args: &[&std::ffi::OsStr]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .env("TIMEGRAPHER_CONFIG_DIR", config)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// `timegrapher ARGS` run to its end, which must succeed; how long it took.
fn run(config: &Path, args: &[&std::ffi::OsStr]) -> Duration {
    let t = Instant::now();
    let out = start(config, args).wait_with_output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    t.elapsed()
}

/// A take folder `dir`: its session file and 20 s of a watch at +5 s/d.
fn take(config: &Path, dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = \"audio-001.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let wav = dir.join("audio-001.wav");
    run(
        config,
        &[
            "synth".as_ref(),
            wav.as_os_str(),
            "--rate=5".as_ref(),
            "--duration=20".as_ref(),
        ],
    );
}

/// `args` started while `lock` is held, given three times as long as the
/// same command alone took (`alone`): it is still running and `written`
/// is false. Then the lock is let go, and the command succeeds.
fn waits_for(
    config: &Path,
    args: &[&std::ffi::OsStr],
    alone: Duration,
    lock: fs::File,
    written: impl Fn() -> bool,
) {
    let mut child = start(config, args);
    let until = Instant::now() + alone * 3 + Duration::from_secs(1);
    while Instant::now() < until {
        assert!(
            child.try_wait().unwrap().is_none(),
            "{args:?} ended while the lock was held"
        );
        assert!(!written(), "{args:?} wrote while the lock was held");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(lock);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{args:?} after the lock: {out:?}");
    assert!(written(), "{args:?} wrote nothing after the lock");
}

/// `COMMAND TAKE --out OUT` (`long` or `session`) waits for the report
/// folder's lock and writes no file into it until the lock is let go.
fn out_waits(command: &str) {
    let dir = scratch(command);
    let config = dir.0.join("config");
    let t = dir.0.join("take");
    take(&config, &t);
    let out = dir.0.join("out");
    let args: Vec<&std::ffi::OsStr> = vec![
        command.as_ref(),
        t.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
    ];
    let alone = run(&config, &args);
    fs::remove_dir_all(&out).unwrap();
    let lock = timegrapher_core::temp_lock::out_folder(&out).unwrap();
    let any_file = || fs::read_dir(&out).is_ok_and(|mut d| d.next().is_some());
    waits_for(&config, &args, alone, lock, any_file);
}

#[test]
fn long_out_waits_for_the_report_folder_lock() {
    out_waits("long");
}

#[test]
fn session_out_waits_for_the_report_folder_lock() {
    out_waits("session");
}

/// `record` into a session folder waits for that folder's lock before it
/// adds its take to the session file, and writes no session file until
/// the lock is let go.
#[test]
fn record_waits_for_the_session_folder_lock() {
    let dir = scratch("record");
    let config = dir.0.join("config");
    let wav = dir.0.join("watch.wav");
    run(
        &config,
        &["synth".as_ref(), wav.as_os_str(), "--duration=10".as_ref()],
    );
    let file = format!("--file={}", wav.display());
    let record = |session: &Path| -> Vec<std::ffi::OsString> {
        [
            "record".as_ref(),
            session.as_os_str(),
            "--position".as_ref(),
            "DU".as_ref(),
            "--seconds".as_ref(),
            "4".as_ref(),
            file.as_ref(),
        ]
        .map(std::ffi::OsString::from)
        .to_vec()
    };
    let first = record(&dir.0.join("first"));
    let first: Vec<&std::ffi::OsStr> = first.iter().map(AsRef::as_ref).collect();
    let alone = run(&config, &first);
    let session = dir.0.join("session");
    fs::create_dir_all(&session).unwrap();
    let lock = timegrapher_core::temp_lock::folder("session", &session).unwrap();
    let args = record(&session);
    let args: Vec<&std::ffi::OsStr> = args.iter().map(AsRef::as_ref).collect();
    let manifest = session.join("session.toml");
    waits_for(&config, &args, alone, lock, || manifest.exists());
}
