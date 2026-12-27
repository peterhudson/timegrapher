//! Two `timegrapher record`s into one new session folder at once (#2407).
//! Each chose its settings before it recorded, when the folder had no
//! session file. The one that finishes second checks again, holding the
//! session file's lock, against the file the first wrote: a take at
//! another beat rate is not added to it and is kept on its own, and the
//! error says where it is. With the same settings both are added.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-record-two-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// A slow `record` with `slow` (played back in real time) starts first;
/// once its take folder is made, and so its settings chosen, a quick one
/// with `quick` records into the same folder and finishes first. Their
/// outputs, slow first, and the session folder.
fn race(name: &str, slow: &[&str], quick: &[&str]) -> (Output, Output, PathBuf) {
    let mut quick_out = None;
    let (slow, session) = race_with(name, slow, |record| {
        quick_out = Some(record("DD", quick, "2").output().unwrap());
    });
    (slow, quick_out.unwrap(), session)
}

/// As [`race`], with `meanwhile` run once the slow take's settings are
/// chosen: it is given the command that records into the folder.
fn race_with(
    name: &str,
    slow: &[&str],
    meanwhile: impl FnOnce(&dyn Fn(&str, &[&str], &str) -> Command),
) -> (Output, PathBuf) {
    let dir = scratch(name);
    let wav = dir.join("watch.wav");
    assert!(bin()
        .args(["synth", wav.to_str().unwrap(), "--duration", "20"])
        .status()
        .unwrap()
        .success());
    let session = dir.join("session");
    let record = |pos: &str, args: &[&str], seconds: &str| {
        let mut c = bin();
        c.args(["record", session.to_str().unwrap(), "--position", pos]);
        // A Power Reserve Test runs to the file's end, in place of seconds.
        if !args.contains(&"--power-reserve") {
            c.args(["--seconds", seconds]);
        }
        c.args(args).arg(format!("--file={}", wav.display()));
        c
    };
    let child = record("DU", slow, "8")
        .arg(format!("--live={}", dir.join("live.json").display()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while fs::read_dir(&session).map_or(true, |mut d| d.next().is_none()) {
        assert!(start.elapsed() < Duration::from_secs(30), "no take folder");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        !session.join("session.toml").exists(),
        "the slow take chose its settings before any session file"
    );
    meanwhile(&record);
    (child.wait_with_output().unwrap(), session)
}

fn ok(o: &Output) -> bool {
    // 3: recorded, but the quick check heard no steady watch.
    matches!(o.status.code(), Some(0 | 3))
}

fn session_bph(file: &Path) -> Option<i64> {
    let t: toml::Value = toml::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    t.get("bph").and_then(toml::Value::as_integer)
}

fn listed(session: &Path) -> Vec<String> {
    let t: toml::Value =
        toml::from_str(&fs::read_to_string(session.join("session.toml")).unwrap()).unwrap();
    t["recording"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["file"].as_str().unwrap().to_string())
        .collect()
}

/// The take folders in `session`, by position.
fn take_of(session: &Path, pos: &str) -> PathBuf {
    fs::read_dir(session)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.is_dir() && p.file_name().unwrap().to_string_lossy().contains(pos))
        .unwrap_or_else(|| panic!("no {pos} take in {}", session.display()))
}

/// The slow take of a race was refused and kept on its own; the quick
/// one is the session file's only take. The slow one's error.
fn kept_on_its_own(slow: &Output, quick: &Output, session: &Path) -> String {
    assert!(ok(quick), "{}", String::from_utf8_lossy(&quick.stderr));
    assert!(!ok(slow), "the second to finish is refused");
    let err = String::from_utf8_lossy(&slow.stderr).into_owned();
    let du = take_of(session, "DU");
    assert!(
        err.contains("changed while this take recorded, so the take is not added to it."),
        "{err}"
    );
    assert!(err.contains("The take is kept on its own at"), "{err}");
    assert!(err.contains(&du.display().to_string()), "{err}");
    let dd = take_of(session, "DD");
    let dd_name = dd.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(listed(session), vec![dd_name]);
    // The refused take is whole, with its own session file.
    assert!(du.join("session.toml").is_file());
    err
}

fn a_take_at_another_rate_is_kept_on_its_own(name: &str, slow_bph: u32, quick_bph: u32) {
    let (slow_b, quick_b) = (slow_bph.to_string(), quick_bph.to_string());
    let (slow, quick, session) = race(name, &["--bph", &slow_b], &["--bph", &quick_b]);
    let err = kept_on_its_own(&slow, &quick, &session);
    let why = format!(
        "The file now says bph {quick_bph}, and this take was recorded with bph {slow_bph}."
    );
    assert!(err.contains(&why), "{err}");
    // The session file is at the quick take's rate, the refused take's
    // own at its rate.
    assert_eq!(
        session_bph(&session.join("session.toml")),
        Some(quick_bph.into())
    );
    let du = take_of(&session, "DU");
    assert_eq!(session_bph(&du.join("session.toml")), Some(slow_bph.into()));
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

#[test]
fn an_18000_take_finishing_second_is_kept_on_its_own() {
    a_take_at_another_rate_is_kept_on_its_own("slow18000", 18000, 28800);
}

#[test]
fn a_28800_take_finishing_second_is_kept_on_its_own() {
    a_take_at_another_rate_is_kept_on_its_own("slow28800", 28800, 18000);
}

#[test]
fn takes_at_the_same_rate_are_both_added() {
    let (slow, quick, session) = race("same", &["--bph", "28800"], &["--bph", "28800"]);
    assert!(ok(&quick), "{}", String::from_utf8_lossy(&quick.stderr));
    assert!(ok(&slow), "{}", String::from_utf8_lossy(&slow.stderr));
    assert_eq!(session_bph(&session.join("session.toml")), Some(28800));
    let mut got = listed(&session);
    got.sort();
    let mut want: Vec<String> = ["DD", "DU"]
        .iter()
        .map(|p| {
            let t = take_of(&session, p);
            t.file_name().unwrap().to_string_lossy().into_owned()
        })
        .collect();
    want.sort();
    assert_eq!(got, want);
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// A Power Reserve Test refused from the session file keeps its run in
/// its own folder, beside its own session file; the session folder keeps
/// no run for a take it doesn't list (#2596).
#[test]
fn a_refused_power_reserve_take_keeps_its_run() {
    let (slow, quick, session) = race(
        "reserve",
        &["--bph", "28800", "--power-reserve"],
        &["--bph", "18000"],
    );
    kept_on_its_own(&slow, &quick, &session);
    assert!(
        !session.join("power-reserve.json").exists(),
        "a run for a take the session file doesn't list"
    );
    let run: serde_json::Value = serde_json::from_slice(
        &fs::read(take_of(&session, "DU").join("power-reserve.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(run["ending"], "take_ended", "{run}");
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// The position a folder's `power-reserve.json` holds the run of.
fn run_position(dir: &Path) -> String {
    let run: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("power-reserve.json")).unwrap()).unwrap();
    run["position"].as_str().unwrap().to_string()
}

/// Two Power Reserve Tests into one folder at once, at one rate: the
/// first to finish is listed and keeps its run in the session folder; the
/// second is not added and keeps its own run in its own folder, so
/// neither run is lost (#2654).
#[test]
fn a_second_power_reserve_take_keeps_its_own_run() {
    let reserve = ["--bph", "28800", "--power-reserve"];
    let (slow, quick, session) = race("reserve2", &reserve, &reserve);
    assert!(ok(&quick), "{}", String::from_utf8_lossy(&quick.stderr));
    assert!(!ok(&slow), "the second test to finish is refused");
    let err = String::from_utf8_lossy(&slow.stderr);
    let du = take_of(&session, "DU");
    assert!(
        err.contains("was written by another Power Reserve Test while this one recorded"),
        "{err}"
    );
    assert!(
        err.contains(&format!("The take is kept on its own at {}", du.display())),
        "{err}"
    );
    let dd = take_of(&session, "DD");
    assert_eq!(
        listed(&session),
        vec![dd.file_name().unwrap().to_string_lossy()]
    );
    assert_eq!(run_position(&session), "DD", "the listed test's run");
    assert_eq!(run_position(&du), "DU", "the refused test's own run");
    assert!(du.join("session.toml").is_file());
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// A folder that already holds a Power Reserve Test's run is refused for
/// another, before anything is made, and its run is left as it was; an
/// ordinary take into it is still added (#2654).
#[test]
fn a_folder_with_a_run_refuses_another_power_reserve_test() {
    let dir = scratch("reserve-again");
    let wav = dir.join("watch.wav");
    assert!(bin()
        .args(["synth", wav.to_str().unwrap(), "--duration", "20"])
        .status()
        .unwrap()
        .success());
    let session = dir.join("session");
    let record = |pos: &str| {
        bin()
            .args(["record", session.to_str().unwrap(), "--position", pos])
            .args(["--bph", "28800", "--power-reserve"])
            .arg(format!("--file={}", wav.display()))
            .output()
            .unwrap()
    };
    let first = record("DU");
    assert!(ok(&first), "{}", String::from_utf8_lossy(&first.stderr));
    let before = fs::read(session.join("power-reserve.json")).unwrap();
    let takes = fs::read_dir(&session).unwrap().count();
    let second = record("DD");
    assert_eq!(second.status.code(), Some(1));
    let err = String::from_utf8_lossy(&second.stderr);
    assert!(
        err.contains("already holds a Power Reserve Test's run"),
        "{err}"
    );
    assert_eq!(
        fs::read(session.join("power-reserve.json")).unwrap(),
        before
    );
    assert_eq!(
        fs::read_dir(&session).unwrap().count(),
        takes,
        "nothing made"
    );
    // An ordinary take into the same folder is added, and the run stays.
    let plain = bin()
        .args(["record", session.to_str().unwrap(), "--position", "CU"])
        .args(["--bph", "28800", "--seconds", "8"])
        .arg(format!("--file={}", wav.display()))
        .output()
        .unwrap();
    assert!(ok(&plain), "{}", String::from_utf8_lossy(&plain.stderr));
    let cu = take_of(&session, "CU");
    assert!(listed(&session).contains(&cu.file_name().unwrap().to_string_lossy().into_owned()));
    assert_eq!(
        fs::read(session.join("power-reserve.json")).unwrap(),
        before
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The quick take gives another lift: the slow one, on the default lift,
/// is refused, and its error names both.
#[test]
fn a_take_at_another_lift_is_kept_on_its_own() {
    let (slow, quick, session) = race(
        "lift49",
        &["--bph", "28800"],
        &["--bph", "28800", "--lift", "49"],
    );
    let err = kept_on_its_own(&slow, &quick, &session);
    assert!(
        err.contains(
            "now says lift angle 49°, and this take was recorded with lift angle 52°, the default"
        ),
        "{err}"
    );
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// The quick take gives the default's number as a known lift: the slow
/// one, whose lift is assumed, is refused, and its error says which is
/// which.
#[test]
fn a_take_with_an_assumed_lift_is_kept_from_a_known_one() {
    let (slow, quick, session) = race(
        "lift52",
        &["--bph", "28800"],
        &["--bph", "28800", "--lift", "52"],
    );
    let err = kept_on_its_own(&slow, &quick, &session);
    assert!(
        err.contains("now says a known lift (lift angle 52°)"),
        "{err}"
    );
    assert!(
        err.contains("recorded with an assumed lift (lift angle 52°, the default)"),
        "{err}"
    );
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// The quick take names a co-axial calibre, at the slow one's own rate and
/// lift: the slow one, recorded as a Swiss lever's, would be read as a
/// co-axial's there, so it is refused (#4574).
#[test]
fn a_take_with_no_calibre_is_kept_from_a_co_axials_session() {
    let plain = ["--bph", "21600", "--lift", "38"];
    let named = [&plain[..], &["--calibre", "Omega 3861"]].concat();
    let (slow, quick, session) = race("calibre", &plain, &named);
    let err = kept_on_its_own(&slow, &quick, &session);
    assert!(
        err.contains("now gives calibre Omega 3861, and this take was recorded with no calibre."),
        "{err}"
    );
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// The slow take names a co-axial calibre and the quick one none, at one
/// rate and lift: the session file it writes would have the slow one read
/// as a Swiss lever's, so the slow one is refused (#4611).
#[test]
fn a_co_axial_take_is_kept_from_a_session_that_names_no_calibre() {
    let plain = ["--bph", "21600", "--lift", "38"];
    let named = [&plain[..], &["--calibre", "Omega 3861"]].concat();
    let (slow, quick, session) = race("co-axial", &named, &plain);
    let err = kept_on_its_own(&slow, &quick, &session);
    assert!(
        err.contains(
            "names no known calibre, so this take would not be read there as the Omega 3861's"
        ),
        "{err}"
    );
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// The slow take gives a lift the quick one's file disagrees with: the
/// same refusal as when they record one after the other.
#[test]
fn a_take_whose_lift_the_file_refuses_is_kept_on_its_own() {
    let (slow, quick, session) = race(
        "lift-given",
        &["--bph", "28800", "--lift", "49"],
        &["--bph", "28800"],
    );
    let err = kept_on_its_own(&slow, &quick, &session);
    assert!(
        err.contains("says lift 52, and this take would be 49"),
        "{err}"
    );
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// The slow take gives a beat rate and the quick one, on Auto, none: the
/// session file it writes would have the slow one read on Auto, so the slow
/// one is refused (#4614).
#[test]
fn a_take_at_a_given_rate_is_kept_from_a_session_on_auto() {
    let (slow, quick, session) = race("rate-given", &["--bph", "28800"], &[]);
    let err = kept_on_its_own(&slow, &quick, &session);
    assert!(
        err.contains("add bph = 28800 at the top of the file"),
        "{err}"
    );
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// A session file written by hand while the take recorded, naming a
/// calibre whose rate the take on Auto didn't have: refused too.
#[test]
fn a_take_on_auto_is_kept_from_a_calibres_rate_written_meanwhile() {
    let (slow, session) = race_with("hand", &[], |_| {
        fs::write(
            session_of("hand").join("session.toml"),
            "calibre = \"ETA 2824-2\"\nlift = 52\nlift_known = false\n",
        )
        .unwrap();
    });
    assert!(!ok(&slow), "refused");
    let err = String::from_utf8_lossy(&slow.stderr);
    assert!(
        err.contains("changed while this take recorded, so the take is not added to it. The file now gives bph 28800, and this take was recorded on Auto."),
        "{err}"
    );
    assert!(err.contains("kept on its own at"), "{err}");
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// The session folder [`race_with`] records into.
fn session_of(name: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("tg-record-two-{name}-{}", std::process::id()))
        .join("session")
}
