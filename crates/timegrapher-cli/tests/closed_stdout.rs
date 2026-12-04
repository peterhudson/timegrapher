//! A table piped into a reader that stops early, `timegrapher calibres |
//! head -1` or `less` quit at once, ends quietly with status 141 (128 +
//! SIGPIPE, as `cat` or `grep` give), not a "Broken pipe" panic and exit
//! 101 (#2098).
#![cfg(unix)]

use std::io::Read;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// How long `devices` may take. It answers in well under a second, but
/// this test once ran for about an hour on a Linux CI runner, until the
/// job's own time limit (#2955), so a run past this is killed rather
/// than waited on.
const DEVICES_LIMIT: Duration = Duration::from_secs(30);

/// `cmd`'s output, as `Command::output` gives it, or `None` if it has not
/// exited and closed its stdout and stderr within `limit`; it is killed
/// then. `Duration::MAX` waits as long as it takes. The pipes are read
/// on their own threads and not waited on once time is up, since a
/// helper the child started may still hold them.
fn output_within(cmd: &mut Command, limit: Duration) -> Option<Output> {
    let deadline = Instant::now().checked_add(limit);
    let left = || {
        deadline.map_or(Duration::MAX, |d| {
            d.saturating_duration_since(Instant::now())
        })
    };
    let mut child = cmd.spawn().expect("run timegrapher");
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send((
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        ));
    });
    let Ok((stdout, stderr)) = rx.recv_timeout(left()) else {
        return kill(child);
    };
    loop {
        if let Some(status) = child.try_wait().expect("wait for timegrapher") {
            return Some(Output {
                status,
                stdout,
                stderr,
            });
        }
        if left().is_zero() {
            return kill(child);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn kill(mut child: Child) -> Option<Output> {
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// Run `args` with stdout a pipe whose reader has already gone, so the
/// first line written fails, as it does once `head` has read its line.
fn with_reader_gone(args: &[&str]) -> Output {
    with_reader_gone_within(args, Duration::MAX).expect("no time limit")
}

/// [`with_reader_gone`], or `None` if it has not finished within `limit`.
fn with_reader_gone_within(args: &[&str], limit: Duration) -> Option<Output> {
    let (reader, writer) = std::io::pipe().expect("pipe");
    drop(reader);
    output_within(
        Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .args(args)
            .stdin(Stdio::null())
            .stdout(writer)
            .stderr(Stdio::piped()),
        limit,
    )
}

#[test]
fn a_table_whose_reader_has_gone_ends_quietly() {
    let out = with_reader_gone(&["calibres"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(!stderr.contains("Broken pipe"), "{stderr}");
    assert_eq!(out.status.code(), Some(141), "{stderr}");
}

/// `devices` too, whatever this machine's sound inputs: its first line,
/// a device or "No sound inputs found.", meets the closed pipe. Skipped
/// where the sound system can't be read at all, as nothing is printed,
/// or not within [`DEVICES_LIMIT`]. Once the sound system has answered,
/// a run past the limit fails, naming the limit, instead of holding the
/// job to its own time limit (#2955).
#[test]
fn devices_whose_reader_has_gone_ends_quietly() {
    let probe = output_within(
        Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .arg("devices")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
        DEVICES_LIMIT,
    );
    let Some(probe) = probe else {
        eprintln!("skipped: `timegrapher devices` did not finish within {DEVICES_LIMIT:?}");
        return;
    };
    if !probe.status.success() {
        return;
    }
    let out = with_reader_gone_within(&["devices"], DEVICES_LIMIT).unwrap_or_else(|| {
        panic!("`timegrapher devices` with its reader gone did not finish within {DEVICES_LIMIT:?}")
    });
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert_eq!(out.status.code(), Some(141), "{stderr}");
}

/// Any other failure to write stdout is still reported: a full disk
/// (`/dev/full`) panics with "No space left on device" and exit 101, as
/// before, so only the reader going away is quiet. Skipped where there
/// is no `/dev/full`.
#[test]
fn a_full_disk_is_still_reported() {
    let Ok(full) = std::fs::OpenOptions::new().write(true).open("/dev/full") else {
        return;
    };
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .arg("calibres")
        .stdin(Stdio::null())
        .stdout(full)
        .stderr(Stdio::piped())
        .output()
        .expect("run timegrapher");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("No space left on device"), "{stderr}");
    assert_eq!(out.status.code(), Some(101), "{stderr}");
}

/// Output to a file is as before: the whole table, with status 0.
#[test]
fn a_table_written_whole_is_unchanged() {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .arg("calibres")
        .stdin(Stdio::null())
        .output()
        .expect("run timegrapher");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("Calibre"), "{text}");
    assert!(text.lines().count() > 1, "{text}");
}
