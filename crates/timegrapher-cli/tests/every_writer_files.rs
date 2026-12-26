//! One input, every writer (#2429, fixtures 4 and 6), through the command
//! line. Each writer is held to one answer:
//!
//! - Fixture 4, takes that share a name (#2401): two watches whose takes
//!   have the same folder name, added (`watches add-take`, the import),
//!   moved (`watches move-take`) and recorded (`record --watch`, the app's
//!   save into a watch, by its start minute). Every take is kept, under a
//!   name of its own, and reads its own sound in `watches show` and in
//!   `session`.
//! - Fixture 6, writers at once (#2407, #2408, #2416): two or more of the
//!   same command into one place at the same moment. A run that says it
//!   succeeded has what it wrote kept, whole; a run that can't says so and
//!   leaves no part of its work: a `record --watch` refused because
//!   another holds the library's lock makes no folder (#2750). `long
//!   --out` and `session --out` of two takes into one named folder leave
//!   one take's files whole, never a mix (#2744).

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("otg-every-writer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

/// `timegrapher ARGS` started with the settings folder `config`.
fn start(config: &Path, args: &[&std::ffi::OsStr]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .env("TIMEGRAPHER_CONFIG_DIR", config)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// `timegrapher ARGS`, run to its end; it must succeed. Its standard output.
fn tg(config: &Path, args: &[&std::ffi::OsStr]) -> String {
    let out = start(config, args).wait_with_output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Each command of `runs` started at once, then each one's end.
fn at_once<S: AsRef<std::ffi::OsStr>>(config: &Path, runs: &[Vec<S>]) -> Vec<Output> {
    let started: Vec<Child> = (runs.iter())
        .map(|a| {
            let a: Vec<&std::ffi::OsStr> = a.iter().map(AsRef::as_ref).collect();
            start(config, &a)
        })
        .collect();
    started
        .into_iter()
        .map(|c| c.wait_with_output().unwrap())
        .collect()
}

/// A synthetic watch at `rate` s/d, `seconds` long, at 28,800 bph.
fn synth(config: &Path, wav: &Path, rate: f64, seconds: u32) {
    tg(
        config,
        &[
            "synth".as_ref(),
            wav.as_os_str(),
            format!("--rate={rate}").as_ref(),
            format!("--duration={seconds}").as_ref(),
        ],
    );
}

/// A take folder `dir`, as a take is imported: its session file and 40 s
/// of a watch at `rate` s/d.
fn take(config: &Path, dir: &Path, rate: f64) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = \"audio-001.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    synth(config, &dir.join("audio-001.wav"), rate, 40);
}

/// Whether `read` is `want` s/d, to the synthetic watch's 1 s/d.
fn near(read: Option<f64>, want: f64) -> bool {
    read.is_some_and(|r| (r - want).abs() < 1.0)
}

/// Each take of the watch `name` in the library `lib`: its folder and its
/// Watches reading's rate.
fn takes_of(config: &Path, lib: &Path, name: &str) -> Vec<(PathBuf, Option<f64>)> {
    let doc: Value = serde_json::from_str(&tg(
        config,
        &[
            "watches".as_ref(),
            "show".as_ref(),
            name.as_ref(),
            "--library".as_ref(),
            lib.as_os_str(),
            "--json".as_ref(),
        ],
    ))
    .unwrap();
    (doc["takes"].as_array().unwrap().iter())
        .map(|t| {
            (
                PathBuf::from(t["path"].as_str().unwrap()),
                t["reading"]["rate_s_per_day"].as_f64(),
            )
        })
        .collect()
}

/// The rate `session` reads for the take folder `dir`.
fn session_rate(config: &Path, dir: &Path) -> Option<f64> {
    let doc: Value = serde_json::from_str(&tg(
        config,
        &["session".as_ref(), dir.as_os_str(), "--json".as_ref()],
    ))
    .unwrap();
    doc["readings"][0]["measurement"]["rate_s_per_day"].as_f64()
}

/// The watch `name`'s takes in `lib` are each a folder of its own and read
/// `rates`, one take each (in any order), in `watches show` and in
/// `session`.
fn kept_and_read(config: &Path, lib: &Path, name: &str, rates: &[f64]) {
    let takes = takes_of(config, lib, name);
    let mut folders: Vec<&PathBuf> = takes.iter().map(|(p, _)| p).collect();
    folders.sort();
    folders.dedup();
    assert_eq!(folders.len(), rates.len(), "{name}'s takes: {takes:?}");
    let mut left: Vec<f64> = rates.to_vec();
    for (dir, shown) in &takes {
        let read = session_rate(config, dir);
        assert!(
            near(*shown, read.unwrap_or(f64::NAN)),
            "{}: watches show {shown:?}, session {read:?}",
            dir.display()
        );
        let at = (left.iter())
            .position(|r| near(*shown, *r))
            .unwrap_or_else(|| {
                panic!(
                    "{name}: {} reads {shown:?}, not one of {left:?}",
                    dir.display()
                )
            });
        left.remove(at);
    }
}

#[test]
fn takes_that_share_a_name_are_each_kept_and_read_as_their_own() {
    let dir = scratch("basename");
    let (config, lib) = (dir.0.join("config"), dir.0.join("library"));
    let lib_arg: [&std::ffi::OsStr; 2] = ["--library".as_ref(), lib.as_os_str()];
    let watches = |args: &[&str]| {
        let mut all: Vec<&std::ffi::OsStr> = vec!["watches".as_ref()];
        all.extend(args.iter().map(std::ffi::OsStr::new));
        all.extend(lib_arg);
        tg(&config, &all)
    };
    watches(&["new", "A"]);
    watches(&["new", "B"]);
    // Three takes from elsewhere, all named for the same minute.
    let minute = "2026-11-30 10.00";
    let from = |k: u32| dir.0.join(format!("from-{k}")).join(minute);
    for (k, rate) in [(1, 5.0), (2, 25.0), (3, -10.0)] {
        take(&config, &from(k), rate);
    }
    let path = |p: PathBuf| p.to_string_lossy().into_owned();
    watches(&["add-take", "A", &path(from(1))]);
    watches(&["add-take", "B", &path(from(2))]);
    watches(&["add-take", "A", &path(from(3))]);
    kept_and_read(&config, &lib, "A", &[5.0, -10.0]);
    kept_and_read(&config, &lib, "B", &[25.0]);

    // A's take of that minute moved into B, which has one of that name.
    let a_minute = lib.join("A").join("takes").join(minute);
    watches(&["move-take", &path(a_minute), "--to", "B"]);
    kept_and_read(&config, &lib, "A", &[-10.0]);
    kept_and_read(&config, &lib, "B", &[25.0, 5.0]);

    // Two takes recorded into A in the same minute: the app's save into a
    // watch names a take by its start minute. One after the other, as a
    // record holds the library's lock to its end and a second one at once
    // is refused (#2750); started early in a minute, so both start in it.
    let (s1, s2) = (dir.0.join("s1.wav"), dir.0.join("s2.wav"));
    synth(&config, &s1, 15.0, 12);
    synth(&config, &s2, 35.0, 12);
    let record = |wav: &Path| -> Vec<std::ffi::OsString> {
        let mut a: Vec<std::ffi::OsString> = [
            "record",
            "--watch",
            "A",
            "--position",
            "DU",
            "--seconds",
            "12",
            "--file",
        ]
        .map(std::ffi::OsString::from)
        .to_vec();
        a.push(wav.into());
        a.extend(lib_arg.map(std::ffi::OsString::from));
        a
    };
    let before = takes_of(&config, &lib, "A");
    let minute = early_in_a_minute();
    for args in [record(&s1), record(&s2)] {
        let args: Vec<&std::ffi::OsStr> = args.iter().map(AsRef::as_ref).collect();
        tg(&config, &args);
    }
    let recorded = |dir: &PathBuf| {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let new = !before.iter().any(|(old, _)| old == dir);
        new && (name == minute || name.starts_with(&format!("{minute} ")))
    };
    let takes = takes_of(&config, &lib, "A");
    assert_eq!(
        takes.iter().filter(|(dir, _)| recorded(dir)).count(),
        2,
        "both takes started in {minute}: {takes:?}"
    );
    kept_and_read(&config, &lib, "A", &[-10.0, 15.0, 35.0]);
}

/// Wait, if need be, for a minute's first 30 s, so that two 12 s records
/// run now start in it; that minute, as a take started in it is named.
fn early_in_a_minute() -> String {
    use chrono::Timelike;
    loop {
        let now = chrono::Local::now();
        if now.second() < 30 {
            return now
                .format(timegrapher_core::library::TAKE_NAME_TIME)
                .to_string();
        }
        std::thread::sleep(std::time::Duration::from_secs(u64::from(61 - now.second())));
    }
}

/// `excerpt` three times at once to one file that isn't there yet: one
/// writes it, whole, and two refuse.
fn excerpts_at_once(config: &Path, dir: &Path, wav: &Path) {
    let out = dir.join("excerpt.flac");
    let alone = dir.join("alone.flac");
    let excerpt = |to: &Path| -> Vec<std::ffi::OsString> {
        vec![
            "excerpt".into(),
            wav.into(),
            "--to".into(),
            "5".into(),
            "--out".into(),
            to.into(),
        ]
    };
    let e = excerpt(&out);
    let runs = at_once(config, &[e.clone(), e.clone(), e]);
    let wrote = runs.iter().filter(|r| r.status.success()).count();
    assert_eq!(wrote, 1, "{runs:?}");
    assert!(runs
        .iter()
        .all(|r| r.status.success() || !r.stderr.is_empty()));
    let alone_args = excerpt(&alone);
    let alone_args: Vec<&std::ffi::OsStr> = alone_args.iter().map(AsRef::as_ref).collect();
    tg(config, &alone_args);
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(&alone).unwrap(),
        "the excerpt written at once is whole"
    );
}

/// `report --out` three times at once into one folder: three runs, three
/// zips (#2416).
fn reports_at_once(config: &Path, dir: &Path) {
    let take = dir.join("take-5");
    let out = dir.join("reports");
    std::fs::create_dir_all(&out).unwrap();
    let r: Vec<&std::ffi::OsStr> = vec![
        "report".as_ref(),
        take.as_os_str(),
        "--out".as_ref(),
        out.as_os_str(),
    ];
    let runs = at_once(config, &[r.clone(), r.clone(), r]);
    for r in &runs {
        assert!(r.status.success(), "a report refused: {r:?}");
    }
    let zips = std::fs::read_dir(&out).unwrap().count();
    assert_eq!(zips, 3, "{runs:?}");
}

/// Each file in the folder `dir` by name, with what it holds.
fn files_in(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    (std::fs::read_dir(dir).unwrap())
        .map(|e| {
            let e = e.unwrap();
            let name = e.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(e.path()).unwrap())
        })
        .collect()
}

/// `COMMAND TAKE --out` (`long` or `session`) of the takes at +5 and +25
/// s/d, two of each, at once into one folder: each run succeeds and the
/// folder holds one take's files whole, each as that take alone writes it
/// there, never one take's summary beside the other's tables (#2744).
fn out_folders_at_once(config: &Path, dir: &Path, command: &str) {
    let out = dir.join(format!("{command}-out"));
    let run = |take: &str| -> Vec<std::ffi::OsString> {
        vec![
            command.into(),
            dir.join(take).into(),
            "--out".into(),
            out.clone().into(),
        ]
    };
    let alone: Vec<_> = (["take-5", "take-25"].iter())
        .map(|t| {
            let _ = std::fs::remove_dir_all(&out);
            let a = run(t);
            let a: Vec<&std::ffi::OsStr> = a.iter().map(AsRef::as_ref).collect();
            tg(config, &a);
            files_in(&out)
        })
        .collect();
    assert_ne!(alone[0], alone[1], "{command}: the two takes write alike");
    std::fs::remove_dir_all(&out).unwrap();
    let runs = at_once(
        config,
        &[run("take-5"), run("take-25"), run("take-5"), run("take-25")],
    );
    for r in &runs {
        assert!(r.status.success(), "{command} --out refused: {r:?}");
    }
    let left = files_in(&out);
    assert!(
        alone.contains(&left),
        "{command} --out at once left a mix: {:?}",
        left.keys().collect::<Vec<_>>()
    );
}

/// `clock set` of six inputs at once: all six kept (#2408).
fn clock_sets_at_once(config: &Path) {
    let names: Vec<String> = (0..6).map(|k| format!("Input {k}")).collect();
    let runs: Vec<Vec<&std::ffi::OsStr>> = (names.iter())
        .map(|n| vec!["clock".as_ref(), "set".as_ref(), n.as_ref(), "1.5".as_ref()])
        .collect();
    let runs = at_once(config, &runs);
    let doc: Value = serde_json::from_str(&tg(
        config,
        &["clock".as_ref(), "list".as_ref(), "--json".as_ref()],
    ))
    .unwrap();
    let kept: Vec<&str> = (doc["devices"].as_array().unwrap().iter())
        .filter_map(|d| d["device"].as_str())
        .collect();
    // A clock set refused under load loses a user's setting (#2408):
    // each must succeed and be kept.
    for (n, r) in names.iter().zip(&runs) {
        assert!(r.status.success(), "{n} refused: {r:?}");
        assert!(
            kept.contains(&n.as_str()),
            "{n} said stored, not kept: {kept:?}"
        );
    }
}

/// `watches new` of one name three times at once into an empty folder:
/// one watch of that name, and each run that said it made it is that one.
fn watches_new_at_once(config: &Path, dir: &Path) {
    let lib = dir.join("library");
    let new: Vec<&std::ffi::OsStr> = vec![
        "watches".as_ref(),
        "new".as_ref(),
        "Same".as_ref(),
        "--library".as_ref(),
        lib.as_os_str(),
    ];
    let runs = at_once(config, &[new.clone(), new.clone(), new]);
    let made = runs.iter().filter(|r| r.status.success()).count();
    assert_eq!(made, 1, "{runs:?}");
    assert!(runs
        .iter()
        .all(|r| r.status.success() || !r.stderr.is_empty()));
    let listed: Value = serde_json::from_str(&tg(
        config,
        &[
            "watches".as_ref(),
            "list".as_ref(),
            "--library".as_ref(),
            lib.as_os_str(),
            "--json".as_ref(),
        ],
    ))
    .unwrap();
    let watches = listed["watches"].as_array().unwrap();
    assert_eq!(watches.len(), 1, "{listed}");
    assert_eq!(watches[0]["name"], "Same");
}

#[test]
fn writers_at_once_keep_what_they_say_they_wrote() {
    let dir = scratch("at-once");
    let config = dir.0.join("config");
    let wav = dir.0.join("w.wav");
    synth(&config, &wav, 5.0, 20);
    excerpts_at_once(&config, &dir.0, &wav);
    take(&config, &dir.0.join("take-5"), 5.0);
    reports_at_once(&config, &dir.0);
    take(&config, &dir.0.join("take-25"), 25.0);
    out_folders_at_once(&config, &dir.0, "long");
    out_folders_at_once(&config, &dir.0, "session");
    clock_sets_at_once(&config);
    watches_new_at_once(&config, &dir.0);
}

/// The entries of `dir`, sorted; none if it isn't there.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default();
    all.sort();
    all
}

/// A second `record --watch` while a first holds the library's lock is
/// refused, says so, and leaves no folder behind; the first is kept
/// (#2750, Norm 104 on #2751). The first is played back in real time,
/// so it holds the lock for its 20 s of sound unless its stop file ends
/// it sooner; the second is refused within its first second. The first
/// is checked to be still running once the second ends, so a runner too
/// slow for that fails saying so.
#[test]
fn a_record_refused_by_the_librarys_lock_leaves_no_folder() {
    let dir = scratch("refused-record");
    let (config, lib) = (dir.0.join("config"), dir.0.join("library"));
    let lib_s = lib.to_string_lossy().into_owned();
    tg(
        &config,
        &["watches", "new", "A", "--library", &lib_s].map(std::ffi::OsStr::new),
    );
    let (wav, stop) = (dir.0.join("w.wav"), dir.0.join("stop"));
    synth(&config, &wav, 5.0, 20);
    let record = |extra: &[std::ffi::OsString]| -> Vec<std::ffi::OsString> {
        let mut a: Vec<std::ffi::OsString> = [
            "record",
            "--watch",
            "A",
            "--position",
            "DU",
            "--seconds",
            "20",
            "--library",
        ]
        .map(std::ffi::OsString::from)
        .to_vec();
        a.push(lib.clone().into());
        a.push(format!("--file={}", wav.display()).into());
        a.extend_from_slice(extra);
        a
    };
    let takes = lib.join("A").join(timegrapher_core::library::TAKES);
    let first = record(&[
        format!("--live={}", dir.0.join("live.json").display()).into(),
        format!("--stop-file={}", stop.display()).into(),
    ]);
    let first: Vec<&std::ffi::OsStr> = first.iter().map(AsRef::as_ref).collect();
    let first = start(&config, &first);
    // Its take folder is made once it holds the library's lock, then the
    // take's own lock beside it, there while it records (#4432).
    let t0 = std::time::Instant::now();
    while entries(&takes).len() < 2 {
        assert!(t0.elapsed().as_secs() < 30, "the first record made no take");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let (lib_before, takes_before) = (entries(&lib), entries(&takes));
    let take = takes_before[0].clone();
    let mut lock = take.clone().into_os_string();
    lock.push(".lock");
    assert_eq!(takes_before, [take.clone(), lock.into()]);

    let second = record(&[]);
    let second: Vec<&std::ffi::OsStr> = second.iter().map(AsRef::as_ref).collect();
    let second = start(&config, &second).wait_with_output().unwrap();
    let mut first = first;
    assert!(
        first.try_wait().unwrap().is_none(),
        "the first record ended before the second was refused: too slow a runner"
    );
    let err = String::from_utf8_lossy(&second.stderr);
    assert!(
        !second.status.success(),
        "the second record ran: {second:?}"
    );
    assert!(
        err.contains("Another copy of Open Timegrapher has these watches open"),
        "{err}"
    );
    assert_eq!(
        entries(&takes),
        takes_before,
        "the refused record left a take"
    );
    assert_eq!(
        entries(&lib),
        lib_before,
        "the refused record left a folder"
    );

    std::fs::write(&stop, "").unwrap();
    let first = first.wait_with_output().unwrap();
    // 3: recorded, but the quick check heard no steady watch.
    assert!(
        matches!(first.status.code(), Some(0 | 3)),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let kept: Vec<PathBuf> = (takes_of(&config, &lib, "A").into_iter())
        .map(|(p, _)| p)
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(entries(&takes), [take], "the first record left its lock");
}
