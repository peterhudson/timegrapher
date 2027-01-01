//! `watches new|edit|add-take|move-take|note|keep-analysis-only|
//! delete-take|add-photos|delete-photo` make the app's Watches changes, and only
//! `add-take` works while the app has the library open.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use timegrapher_core::library::{Library, TAKES};

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-cli-watches-edit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(base: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .args(["--library", base.join("lib").to_str().unwrap()])
        .env("TIMEGRAPHER_CONFIG_DIR", base.join("config"))
        .output()
        .unwrap()
}

/// The `--json` document of a change that works.
fn ok(base: &Path, args: &[&str]) -> Value {
    let mut a = args.to_vec();
    a.push("--json");
    let out = run(base, &a);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Why a change is refused.
fn refused(base: &Path, args: &[&str]) -> String {
    let out = run(base, args);
    assert!(!out.status.success(), "{args:?} was not refused");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn show(base: &Path, name: &str) -> Value {
    ok(base, &["watches", "show", name])
}

/// A take as the app saves one: its session file and 40 s of a watch.
fn take(dir: &Path) {
    use timegrapher_core::synth::{generate, SynthConfig};
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let audio = generate(&SynthConfig::default(), |_| 270.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&dir.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        dir.join("session.json"),
        r#"{"started_utc":"2026-11-12T17:00:00Z","duration_s":60.0}"#,
    )
    .unwrap();
}

#[test]
fn a_watch_is_added_and_edited_as_the_app_does() {
    let base = scratch("details");
    // The first watch makes the library.
    let doc = ok(
        &base,
        &[
            "watches",
            "new",
            "Pepsi",
            "--calibre",
            "ETA 2824-2",
            "--field",
            "Serial Number=A123",
            "--notes",
            "From the shop",
        ],
    );
    assert_eq!(doc["schema"], "timegrapher.watches-change/1");
    assert_eq!(doc["action"], "new");
    let id = doc["watch"]["id"].as_str().unwrap().to_string();
    assert_eq!(id.len(), 16);
    let w = show(&base, "pepsi");
    assert_eq!(w["id"], id.as_str());
    // The calibre gives its beat rate and lift angle.
    assert_eq!(w["calibre"], "ETA 2824-2");
    assert_eq!(w["bph"], 28800);
    assert!(w["lift_deg"].is_number());
    assert_eq!(w["fields"][0]["label"], "Serial Number");
    assert_eq!(w["fields"][0]["value"], "A123");
    assert_eq!(w["notes"], "From the shop");
    // What the calibre gives isn't set over it; a name not in the table,
    // a second watch of the name and a figure out of range are refused.
    for (args, why) in [
        (
            &["watches", "edit", "Pepsi", "--bph", "21600"][..],
            "calibre gives",
        ),
        (
            &["watches", "new", "X", "--calibre", "No Such 1"][..],
            "calibres --search",
        ),
        (&["watches", "new", "PEPSI"][..], "already a watch"),
        (&["watches", "new", "Y", "--lift", "120"][..], "lift angle"),
        (&["watches", "new", "Unsorted"][..], "Quick Listen"),
    ] {
        let e = refused(&base, args);
        assert!(e.contains(why), "{args:?}: {e}");
    }
    let doc = ok(
        &base,
        &[
            "watches",
            "edit",
            "Pepsi",
            "--rename",
            "Pepsi GMT",
            "--calibre",
            "",
            "--bph",
            "21600",
            "--remove-field",
            "serial number",
            "--field",
            "Job Number=7",
            "--notes",
            "",
        ],
    );
    assert_eq!(doc["watch"]["id"], id.as_str());
    let w = show(&base, "Pepsi GMT");
    assert!(w["calibre"].is_null());
    assert_eq!(w["bph"], 21600);
    assert_eq!(w["fields"].as_array().unwrap().len(), 1);
    assert_eq!(w["fields"][0]["label"], "Job Number");
    assert!(w["notes"].is_null());
    let _ = std::fs::remove_dir_all(&base);
}

/// A take never saved, as a crash leaves it, takes the settings of the watch
/// it is added to and has its position (#4398); one saved keeps its own.
#[test]
fn a_take_never_saved_is_added_with_its_watchs_settings() {
    let base = scratch("never-saved");
    let outside = base.join("2026-11-12 10.00 Dial Up");
    take(&outside);
    ok(&base, &["watches", "new", "Tank", "--lift", "48"]);
    let unsaved = base.join("2026-11-12_08-00-00_DU");
    take(&unsaved);
    std::fs::remove_file(unsaved.join("session.toml")).unwrap();
    let record = r#"{"watch": "", "lift_deg": 52.0, "bph": null, "first_position": "DU"}"#;
    std::fs::write(unsaved.join("session.json"), record).unwrap();
    for from in [&unsaved, &outside] {
        let doc = ok(
            &base,
            &["watches", "add-take", "Tank", from.to_str().unwrap()],
        );
        assert!(doc["left"].is_null(), "{doc}");
        let to = PathBuf::from(doc["take"].as_str().unwrap());
        let toml = std::fs::read_to_string(to.join("session.toml")).unwrap();
        assert_eq!(toml.contains("lift = 48.0"), from == &unsaved, "{toml}");
        assert!(toml.contains("position = \"DU\""), "{toml}");
    }
    assert!(!unsaved.join("session.toml").exists(), "the original");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take saved with no calibre takes the settings of the watch it is added
/// to where that has one, as it opens in the app (#4647), but for one with a
/// lift angle picked for it (#4270) or another beat rate.
#[test]
fn a_take_that_names_no_calibre_is_added_with_its_watchs_settings() {
    let base = scratch("no-calibre");
    let from = base.join("2026-11-12 10.00 Dial Up");
    take(&from);
    let calibre = ["watches", "new", "Tank", "--calibre", "2824-2"];
    ok(&base, &calibre);
    let bare = std::fs::read_to_string(from.join("session.toml")).unwrap();
    for (lift, bph, given) in [
        ("", "28800", true),
        ("lift = 52.0\nlift_known = false\n", "28800", true),
        ("lift = 52.0\nlift_known = true\n", "28800", false),
        ("", "21600", false),
    ] {
        let was = format!("{lift}{}", bare.replace("28800", bph));
        std::fs::write(from.join("session.toml"), &was).unwrap();
        let doc = ok(
            &base,
            &["watches", "add-take", "Tank", from.to_str().unwrap()],
        );
        let to = PathBuf::from(doc["take"].as_str().unwrap());
        let toml = std::fs::read_to_string(to.join("session.toml")).unwrap();
        assert_eq!(toml.contains("2824-2"), given, "{lift}{toml}");
        assert_eq!(toml == was, !given, "{lift}{toml}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A folder of takes that names no calibre itself is given its watch's
/// settings where the takes in it have none of their own either: else each
/// file stays as it was, moved in or not (Felix 91 on #4663).
#[test]
fn a_folder_of_takes_keeps_the_settings_its_takes_have() {
    let base = scratch("folder-of-takes");
    ok(&base, &["watches", "new", "Tank", "--calibre", "2824-2"]);
    for (i, (own, given)) in [
        ("", true),
        ("lift = 44.0\nlift_known = true\n", false),
        ("calibre = \"ETA 6497-1\"\nlift = 44.0\n", false),
    ]
    .into_iter()
    .enumerate()
    {
        let from = base.join(format!("folder {i}"));
        let names = ["Dial Up DU", "Dial Down DD"];
        for n in names {
            take(&from.join(n));
        }
        let second = from.join(names[1]).join("session.toml");
        let bare = std::fs::read_to_string(&second).unwrap();
        std::fs::write(&second, format!("{own}{bare}")).unwrap();
        let entries = names.map(|n| format!("\n[[recording]]\nfile = \"{n}\"\n"));
        let head = "calibre = \"\"\nlift = 52\n";
        let all = format!("{head}{}", entries.concat());
        std::fs::write(from.join("session.toml"), all).unwrap();
        let files = ["", names[0], names[1]].map(|n| Path::new(n).join("session.toml"));
        let read = |dir: &Path| {
            files
                .each_ref()
                .map(|f| std::fs::read_to_string(dir.join(f)).unwrap())
        };
        let was = read(&from);
        let args = ["watches", "add-take", "Tank", from.to_str().unwrap()];
        let doc = ok(&base, &[&args[..], &["--move"]].concat());
        let now = read(Path::new(doc["take"].as_str().unwrap()));
        assert_eq!(now == was, !given, "{own}{now:?}");
        assert_eq!(now.iter().all(|t| t.contains("2824-2")), given, "{now:?}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn takes_are_added_moved_kept_as_analysis_and_deleted() {
    let base = scratch("takes");
    ok(&base, &["watches", "new", "Pepsi"]);
    ok(&base, &["watches", "new", "Daytona"]);
    let outside = base.join("2026-11-12 10.00 Dial Up");
    take(&outside);
    // Copied in: the original stays.
    let doc = ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    assert_eq!(doc["action"], "add-take");
    let added = PathBuf::from(doc["take"].as_str().unwrap());
    assert!(added.join("take_part01-001.wav").is_file() && outside.is_dir());
    assert_eq!(show(&base, "Pepsi")["takes"].as_array().unwrap().len(), 1);
    let e = refused(
        &base,
        &["watches", "add-take", "Pepsi", added.to_str().unwrap()],
    );
    assert!(e.contains("already in your watches"), "{e}");
    // A session file that doesn't read is no take to add.
    let broken = base.join("2026-11-12 09.00 Dial Up");
    take(&broken);
    std::fs::write(broken.join("session.toml"), "bph = \"fast\"\n").unwrap();
    let e = refused(
        &base,
        &["watches", "add-take", "Pepsi", broken.to_str().unwrap()],
    );
    assert!(e.contains("session file doesn't read"), "{e}");
    assert_eq!(show(&base, "Pepsi")["takes"].as_array().unwrap().len(), 1);
    // Moved to another watch.
    let doc = ok(
        &base,
        &[
            "watches",
            "move-take",
            added.to_str().unwrap(),
            "--to",
            "daytona",
        ],
    );
    let moved = PathBuf::from(doc["take"].as_str().unwrap());
    assert_eq!(doc["watch"]["name"], "Daytona");
    assert!(!added.exists() && moved.is_dir());
    // Kept as its analysis: the sound goes, everything else stays.
    let doc = ok(
        &base,
        &["watches", "keep-analysis-only", moved.to_str().unwrap()],
    );
    assert_eq!(doc["action"], "keep-analysis-only");
    assert!(!moved.join("take_part01-001.wav").exists());
    assert!(moved.join("analysis").join("analysis.json").is_file());
    assert!(moved.join("session.json").is_file());
    let toml = std::fs::read_to_string(moved.join("session.toml")).unwrap();
    assert!(toml.contains("audio = false"), "{toml}");
    let t = &show(&base, "Daytona")["takes"][0];
    assert_eq!(t["audio"], false);
    let e = refused(
        &base,
        &["watches", "keep-analysis-only", moved.to_str().unwrap()],
    );
    assert!(e.contains("already been removed"), "{e}");
    // Deleted, only with --yes; a folder outside the library never.
    let e = refused(&base, &["watches", "delete-take", moved.to_str().unwrap()]);
    assert!(e.contains("--yes"), "{e}");
    let e = refused(
        &base,
        &["watches", "delete-take", outside.to_str().unwrap(), "--yes"],
    );
    assert!(e.contains("not a take of these watches"), "{e}");
    assert!(outside.is_dir());
    ok(
        &base,
        &["watches", "delete-take", moved.to_str().unwrap(), "--yes"],
    );
    assert!(!moved.exists());
    // Moved in with --move: the original goes.
    let doc = ok(
        &base,
        &[
            "watches",
            "add-take",
            "Pepsi",
            outside.to_str().unwrap(),
            "--move",
        ],
    );
    assert!(!outside.exists() && PathBuf::from(doc["take"].as_str().unwrap()).is_dir());
    let _ = std::fs::remove_dir_all(&base);
}

/// A take moved from another disk whose note changes for one as long while
/// it is copied keeps its original, and is said to be copied, not moved
/// (#4536); left alone, it is moved. Linux, where `/dev/shm` is another disk.
#[cfg(target_os = "linux")]
#[test]
fn a_take_changed_while_it_moves_from_another_disk_is_copied() {
    use std::os::unix::fs::{FileExt, MetadataExt};
    use std::sync::atomic::{AtomicBool, Ordering};
    let base = scratch("move-changed");
    ok(&base, &["watches", "new", "Pepsi"]);
    let other = Path::new("/dev/shm").join(base.file_name().unwrap());
    let _ = std::fs::remove_dir_all(&other);
    let outside = other.join("2026-11-12 09.00 Dial Up");
    take(&outside);
    let disk = |p: &Path| std::fs::metadata(p).unwrap().dev();
    assert_ne!(disk(&outside), disk(&base), "one disk");
    let toml = outside.join("session.toml");
    let rest = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("notes = \"000000\"\n{rest}")).unwrap();
    let args = [
        "watches",
        "add-take",
        "Pepsi",
        outside.to_str().unwrap(),
        "--move",
    ];
    let said = |out: &Output| {
        assert!(out.status.success());
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (text(&out.stdout), text(&out.stderr))
    };

    let stop = AtomicBool::new(false);
    let out = std::thread::scope(|s| {
        s.spawn(|| {
            let f = std::fs::File::options().write(true).open(&toml).unwrap();
            let mut n = 0;
            while !stop.load(Ordering::Relaxed) {
                n += 1;
                f.write_all_at(format!("{n:06}").as_bytes(), 9).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        let out = run(&base, &args);
        stop.store(true, Ordering::Relaxed);
        out
    });
    let (text, why) = said(&out);
    assert!(text.starts_with("copied into "), "{text}");
    assert!(why.contains("changed while it was copied"), "{why}");
    assert!(outside.join("take_part01-001.wav").is_file());

    let (text, why) = said(&run(&base, &args));
    assert!(text.starts_with("moved into ") && why.is_empty(), "{why}");
    assert!(!outside.exists());
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&other);
}

/// `keep-analysis-only` on a take whose lift no reader accepts removes
/// nothing and names it (#3934); with the lift put right, it is kept.
#[test]
fn a_take_no_reader_accepts_keeps_its_sound() {
    let base = scratch("keep-refused");
    ok(&base, &["watches", "new", "Pepsi"]);
    let outside = base.join("2026-11-12 09.00 Dial Up");
    take(&outside);
    let doc = ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    let kept = PathBuf::from(doc["take"].as_str().unwrap());
    let toml = kept.join("session.toml");
    let good = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("lift = 95.0\n{good}")).unwrap();
    let args = ["watches", "keep-analysis-only", kept.to_str().unwrap()];
    let e = refused(&base, &args);
    assert!(e.contains("nothing was changed"), "{e}");
    assert!(
        e.contains("lift angle must be from 10 to 90 degrees, not 95"),
        "{e}"
    );
    assert!(kept.join("take_part01-001.wav").is_file());
    assert!(!kept.join("analysis").exists());
    std::fs::write(&toml, format!("lift = 90.0\n{good}")).unwrap();
    ok(&base, &args);
    assert!(!kept.join("take_part01-001.wav").exists());
    let _ = std::fs::remove_dir_all(&base);
}

/// `keep-analysis-only` says the take's size now and before, with no word
/// that it got smaller: a short take's analysis can be larger than the
/// sound it replaces (#3046).
#[test]
fn keeping_the_analysis_gives_the_size_now_and_before() {
    use timegrapher_core::library::{folder_bytes, size_text};
    let base = scratch("keep-sizes");
    ok(&base, &["watches", "new", "Pepsi"]);
    let outside = base.join("2026-11-12 09.00 Dial Up");
    take(&outside);
    let doc = ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    let kept = PathBuf::from(doc["take"].as_str().unwrap());
    let before = size_text(folder_bytes(&kept));
    let out = run(
        &base,
        &["watches", "keep-analysis-only", kept.to_str().unwrap()],
    );
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let after = size_text(folder_bytes(&kept));
    let words = format!(
        "kept the analysis of {}: {after} (was {before})",
        kept.display()
    );
    assert!(said.contains(&words), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn photos_are_added_and_deleted() {
    let base = scratch("photos");
    ok(&base, &["watches", "new", "Pepsi"]);
    let photo = base.join("dial.jpg");
    std::fs::write(&photo, b"not checked here").unwrap();
    let doc = ok(
        &base,
        &["watches", "add-photos", "Pepsi", photo.to_str().unwrap()],
    );
    let kept = PathBuf::from(doc["photos"][0].as_str().unwrap());
    assert!(kept.is_file());
    assert_eq!(show(&base, "Pepsi")["photos"], 1);
    let e = refused(
        &base,
        &[
            "watches",
            "add-photos",
            "Pepsi",
            base.join("notes.txt").to_str().unwrap(),
        ],
    );
    assert!(e.contains("not a photo"), "{e}");
    assert!(refused(&base, &["watches", "delete-photo", kept.to_str().unwrap()]).contains("--yes"));
    ok(
        &base,
        &["watches", "delete-photo", kept.to_str().unwrap(), "--yes"],
    );
    assert!(!kept.exists());
    let _ = std::fs::remove_dir_all(&base);
}

/// While the app has the library open (here: this test holds its lock),
/// only a take can be added; anything that rewrites a watch is refused,
/// saying so.
#[test]
fn only_a_take_is_added_while_the_app_has_the_library_open() {
    let base = scratch("app-open");
    ok(&base, &["watches", "new", "Pepsi"]);
    let app = Library::open(&base.join("lib")).unwrap();
    assert!(app.read_only.is_none(), "the lock is this test's");
    let e = refused(&base, &["watches", "edit", "Pepsi", "--notes", "x"]);
    assert!(e.contains("Close the app") && e.contains("add-take"), "{e}");
    let outside = base.join("2026-11-12 11.00 Dial Up");
    take(&outside);
    let doc = ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    let added = PathBuf::from(doc["take"].as_str().unwrap());
    assert_eq!(added.parent().unwrap().file_name().unwrap(), TAKES);
    assert!(added.join("session.toml").is_file());
    // Only copied: moved, the original would go with a watch the app
    // deletes meanwhile.
    let e = refused(
        &base,
        &[
            "watches",
            "add-take",
            "Pepsi",
            outside.to_str().unwrap(),
            "--move",
        ],
    );
    assert!(e.contains("leave out --move"), "{e}");
    assert!(outside.join("session.toml").is_file());
    drop(app);
    ok(&base, &["watches", "edit", "Pepsi", "--notes", "x"]);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take path that isn't plain is no take: `<watch>/takes/..` is the
/// watch's own folder, and deleting or moving it is refused, changing
/// nothing (Felix on #1487).
#[test]
fn a_path_out_of_a_watchs_takes_is_never_a_take() {
    let base = scratch("dotdot");
    let w = ok(&base, &["watches", "new", "Pepsi"]);
    ok(&base, &["watches", "new", "Daytona"]);
    let folder = PathBuf::from(w["watch"]["folder"].as_str().unwrap());
    let outside = base.join("2026-11-12 12.00 Dial Up");
    take(&outside);
    ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    let up = folder.join(TAKES).join("..");
    let dot = folder.join(TAKES).join(".");
    for args in [
        vec!["watches", "delete-take", up.to_str().unwrap(), "--yes"],
        vec!["watches", "delete-take", dot.to_str().unwrap(), "--yes"],
        vec![
            "watches",
            "move-take",
            up.to_str().unwrap(),
            "--to",
            "Daytona",
        ],
        vec!["watches", "keep-analysis-only", up.to_str().unwrap()],
    ] {
        let e = refused(&base, &args);
        assert!(e.contains("not a take of these watches"), "{args:?}: {e}");
    }
    assert!(folder.join("watch.toml").is_file());
    assert_eq!(show(&base, "Pepsi")["takes"].as_array().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&base);
}

/// The take `doc` says a change moved, and what its `session.toml` says.
fn moved(doc: &Value) -> (PathBuf, timegrapher_core::session::Manifest) {
    let at = PathBuf::from(doc["take"].as_str().unwrap());
    let text = std::fs::read_to_string(at.join("session.toml")).unwrap();
    (at, toml::from_str(&text).unwrap())
}

/// `move-take` gives the take its new watch's settings, as the app's
/// move does (#2453, the app's `a_moved_take_takes_its_new_watchs_settings`):
/// the calibre's lift angle and beat rate where it gives them, the old
/// calibre's wheels going with it and the file's comments kept; then a
/// watch's own lift and rate, the calibre staying. The JSON says whether
/// the take is read with anything new.
#[test]
fn a_moved_take_takes_its_new_watchs_settings_as_the_app_does() {
    use timegrapher_core::calibre_store::{Catalog, UserCalibres};
    let base = scratch("settings");
    ok(&base, &["watches", "new", "Pepsi"]);
    ok(
        &base,
        &["watches", "new", "Explorer", "--calibre", "ETA 2824-2"],
    );
    ok(
        &base,
        &["watches", "new", "Own", "--bph", "21600", "--lift", "49"],
    );
    let outside = base.join("2026-11-12 10.00 Dial Up");
    take(&outside);
    std::fs::write(
        outside.join("session.toml"),
        "# kept as written\nwatch = \"Pepsi\"\ncalibre = \"Old 1\"\nbph = 18000\nlift = 50\n\
         lift_known = false\n\n[wheels]\n\"Escape wheel\" = 6.0\n\n\
         [[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let doc = ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    let taken = doc["take"].as_str().unwrap().to_string();
    let doc = ok(&base, &["watches", "move-take", &taken, "--to", "Explorer"]);
    assert_eq!(doc["settings_changed"], true);
    assert!(doc["left"].is_null());
    let (at, m) = moved(&doc);
    let user = UserCalibres::default();
    let eta = Catalog::new(&user).find("ETA 2824-2").unwrap();
    assert_eq!(m.watch.as_deref(), Some("Explorer"));
    assert_eq!(m.calibre.as_deref(), Some("ETA 2824-2"));
    assert_eq!(
        (m.lift, m.lift_known, m.bph),
        (eta.lift_angle_deg(), Some(true), eta.bph())
    );
    assert!(m.wheels.is_empty(), "the old calibre's wheels go with it");
    let text = std::fs::read_to_string(at.join("session.toml")).unwrap();
    assert!(text.contains("# kept as written"), "{text}");
    // Into the watch it is in: nothing new to read it with.
    let doc = ok(
        &base,
        &[
            "watches",
            "move-take",
            at.to_str().unwrap(),
            "--to",
            "Explorer",
        ],
    );
    assert_eq!(doc["settings_changed"], false);
    // Into a watch of its own lift and beat rate and no calibre: those
    // two, and the calibre stays.
    let doc = ok(
        &base,
        &["watches", "move-take", at.to_str().unwrap(), "--to", "Own"],
    );
    assert_eq!(doc["settings_changed"], true);
    let (_, m) = moved(&doc);
    assert_eq!(m.watch.as_deref(), Some("Own"));
    assert_eq!(m.calibre.as_deref(), Some("ETA 2824-2"));
    assert_eq!((m.lift, m.bph), (Some(49.0), Some(21600)));
    // Other changes say nothing of settings.
    let doc = ok(&base, &["watches", "new", "Daytona"]);
    assert!(doc["settings_changed"].is_null());
    let _ = std::fs::remove_dir_all(&base);
}

/// A take recorded on Auto, moved by `move-take` into a watch that sets
/// a beat rate, is read at that rate from then on, as the app's move does
/// (#2453, the app's `a_take_recorded_on_auto_moved_into_a_watch_takes_its_rate`),
/// even where `session.toml` already gave it. A take recorded at a set
/// rate, or whose `session.json` is corrupt, keeps that file byte for
/// byte, and the move says nothing was left (#2450).
#[test]
fn a_take_recorded_on_auto_moved_by_the_command_line_takes_its_rate() {
    use timegrapher_core::set_rate::recorded_on_auto;
    let base = scratch("auto");
    ok(&base, &["watches", "new", "Pepsi"]);
    ok(&base, &["watches", "new", "Own", "--bph", "17280"]);
    for (name, json, auto) in [
        (
            "auto",
            r#"{"watch": "Pepsi", "lift_deg": 52.0, "bph": null}"#,
            true,
        ),
        (
            "set",
            r#"{"watch": "Pepsi", "lift_deg": 52.0, "bph": 17280}"#,
            false,
        ),
        ("corrupt", r#"{"watch": "Pepsi", "bph": nu"#, false),
    ] {
        let outside = base.join(format!("2026-11-26 10.00 {name}"));
        take(&outside);
        std::fs::write(
            outside.join("session.toml"),
            "watch = \"Pepsi\"\nbph = 17280\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
        )
        .unwrap();
        std::fs::write(outside.join("session.json"), json).unwrap();
        let doc = ok(
            &base,
            &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
        );
        let taken = PathBuf::from(doc["take"].as_str().unwrap());
        assert_eq!(recorded_on_auto(&taken), auto, "{name}");
        let doc = ok(
            &base,
            &[
                "watches",
                "move-take",
                taken.to_str().unwrap(),
                "--to",
                "Own",
            ],
        );
        assert!(doc["left"].is_null(), "{name}: {doc}");
        let (at, m) = moved(&doc);
        assert_eq!(m.bph, Some(17280), "{name}");
        assert!(!recorded_on_auto(&at), "{name}");
        // Only the take recorded on Auto is read with anything new.
        assert_eq!(doc["settings_changed"], auto, "{name}");
        let after = std::fs::read_to_string(at.join("session.json")).unwrap();
        assert_eq!(after == json, !auto, "{name}: {after}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose `session.toml` can't be given the watch's settings is
/// still moved: `move-take` exits 0, `left` says what was left as it
/// was, and `settings_changed` is null. A user calibres file that can't
/// be read refuses the move before anything changes (Vernon 101).
#[test]
fn move_take_says_what_it_could_not_write_and_refuses_on_a_bad_calibre_file() {
    let base = scratch("move-left");
    ok(&base, &["watches", "new", "Pepsi"]);
    ok(&base, &["watches", "new", "Own", "--bph", "21600"]);
    let outside = base.join("2026-11-12 10.00 Dial Up");
    take(&outside);
    let doc = ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    let taken = PathBuf::from(doc["take"].as_str().unwrap());
    // The calibres file doesn't read: refused, the take where it was.
    let config = base.join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("calibres.json"), "{ not json").unwrap();
    let e = refused(
        &base,
        &[
            "watches",
            "move-take",
            taken.to_str().unwrap(),
            "--to",
            "Own",
        ],
    );
    assert!(e.contains("calibres.json"), "{e}");
    assert!(taken.join("session.toml").is_file());
    assert_eq!(show(&base, "Own")["takes"].as_array().unwrap().len(), 0);
    std::fs::remove_file(config.join("calibres.json")).unwrap();
    // A session.toml that doesn't parse: moved, and said so.
    let broken = "bph = = 1\n";
    std::fs::write(taken.join("session.toml"), broken).unwrap();
    let doc = ok(
        &base,
        &[
            "watches",
            "move-take",
            taken.to_str().unwrap(),
            "--to",
            "Own",
        ],
    );
    let at = PathBuf::from(doc["take"].as_str().unwrap());
    assert!(!taken.exists() && at.is_dir());
    assert_eq!(doc["watch"]["name"], "Own");
    assert!(doc["settings_changed"].is_null(), "{doc}");
    let left = doc["left"].as_str().unwrap();
    assert!(left.contains("is in Own now"), "{left}");
    assert_eq!(
        std::fs::read_to_string(at.join("session.toml")).unwrap(),
        broken
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A take being recorded now (`timegrapher record` into a watch's takes,
/// or another copy of the app) is not moved, kept as its analysis or
/// deleted: each is refused before anything is read, with nothing
/// changed (#2553).
#[test]
fn a_take_being_recorded_is_not_moved_kept_or_deleted() {
    use timegrapher_core::recorder::{Recorder, SessionInfo};
    let base = scratch("recording");
    let w = ok(&base, &["watches", "new", "Pepsi"]);
    ok(&base, &["watches", "new", "Daytona"]);
    let folder = PathBuf::from(w["watch"]["folder"].as_str().unwrap());
    let info = SessionInfo {
        watch: "Pepsi".into(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28800),
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let r = Recorder::start(&folder.join(TAKES), info).unwrap();
    let t = r.dir().to_str().unwrap().to_owned();
    let files = || {
        let mut f: Vec<_> = std::fs::read_dir(r.dir())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        f.sort();
        f
    };
    let before = files();
    for args in [
        vec!["watches", "move-take", &t, "--to", "Daytona"],
        vec!["watches", "keep-analysis-only", &t],
        vec!["watches", "delete-take", &t, "--yes"],
    ] {
        let e = refused(&base, &args);
        assert!(e.contains("is being recorded now"), "{args:?}: {e}");
        assert_eq!(files(), before, "{args:?}");
    }
    assert_eq!(show(&base, "Pepsi")["takes"].as_array().unwrap().len(), 1);
    assert!(show(&base, "Daytona")["takes"]
        .as_array()
        .unwrap()
        .is_empty());
    drop(r);
    let _ = std::fs::remove_dir_all(&base);
}

/// `note` writes a take's note into its session file, as the app's
/// Note… does, and removes it with no text; `show` gives it as `notes`,
/// null where there is none, and as a `Note:` line under the take
/// (#2222). A folder outside the library is refused.
#[test]
fn a_takes_note_is_written_shown_and_removed() {
    let base = scratch("note");
    ok(&base, &["watches", "new", "Pepsi"]);
    let outside = base.join("2026-11-12 10.00 Dial Up");
    take(&outside);
    let doc = ok(
        &base,
        &["watches", "add-take", "Pepsi", outside.to_str().unwrap()],
    );
    let t = doc["take"].as_str().unwrap().to_owned();
    assert_eq!(show(&base, "Pepsi")["takes"][0]["notes"], Value::Null);
    let note = "New balance complete.\nRoom 21 °C\n";
    let doc = ok(&base, &["watches", "note", &t, note]);
    assert_eq!(doc["action"], "note");
    assert_eq!(doc["take"], t.as_str());
    assert_eq!(doc["watch"]["name"], "Pepsi");
    assert_eq!(show(&base, "Pepsi")["takes"][0]["notes"], note);
    let m: timegrapher_core::session::Manifest =
        toml::from_str(&std::fs::read_to_string(Path::new(&t).join("session.toml")).unwrap())
            .unwrap();
    assert_eq!(m.notes.as_deref(), Some(note));
    // The text form: an indented Note: line under the take, its second
    // line set in under the first.
    let out = run(&base, &["watches", "show", "Pepsi"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains(
            "\n      Note: New balance complete.\n            Room 21 °C\n      Folder: "
        ),
        "{text}"
    );
    // Its photos, by file name (#4832).
    assert_eq!(show(&base, "Pepsi")["takes"][0]["photos"], json!([]));
    assert!(!text.contains("Photos:"), "{text}");
    let photos = Path::new(&t).join("photos");
    std::fs::create_dir(&photos).unwrap();
    for name in ["Movement.JPG", "Dial.png"] {
        std::fs::write(photos.join(name), "an image").unwrap();
    }
    let named = json!(["Dial.png", "Movement.JPG"]);
    assert_eq!(show(&base, "Pepsi")["takes"][0]["photos"], named);
    let text = String::from_utf8(run(&base, &["watches", "show", "Pepsi"]).stdout).unwrap();
    assert!(
        text.contains("\n      Photos: Dial.png, Movement.JPG\n      Folder: "),
        "{text}"
    );
    // Without text, the note goes.
    let out = run(&base, &["watches", "note", &t]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("removed the note on {t}\n")
    );
    assert_eq!(show(&base, "Pepsi")["takes"][0]["notes"], Value::Null);
    let text = String::from_utf8(run(&base, &["watches", "show", "Pepsi"]).stdout).unwrap();
    assert!(!text.contains("Note:"), "{text}");
    // Never a folder outside the library.
    let e = refused(
        &base,
        &["watches", "note", outside.to_str().unwrap(), "Serviced"],
    );
    assert!(e.contains("not a take of these watches"), "{e}");
    assert!(!std::fs::read_to_string(outside.join("session.toml"))
        .unwrap()
        .contains("notes"));
    let _ = std::fs::remove_dir_all(&base);
}

/// `note` is refused on a take still being recorded, as `move-take` is,
/// and its session file is left as it is.
#[test]
fn a_take_being_recorded_is_not_given_a_note() {
    use timegrapher_core::recorder::{Recorder, SessionInfo};
    let base = scratch("recording-note");
    let w = ok(&base, &["watches", "new", "Pepsi"]);
    let folder = PathBuf::from(w["watch"]["folder"].as_str().unwrap());
    let info = SessionInfo {
        watch: "Pepsi".into(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28800),
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let r = Recorder::start(&folder.join(TAKES), info).unwrap();
    let t = r.dir().to_str().unwrap().to_owned();
    let e = refused(&base, &["watches", "note", &t, "Serviced"]);
    assert!(e.contains("is being recorded now"), "{e}");
    assert!(!r.dir().join("session.toml").exists());
    drop(r);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take `record --watch` filed, moved by `move-take` to a wrong watch and
/// back: its session folder's file and its own say the new watch and its
/// settings (#4309), then what they were recorded with (#4268).
#[test]
fn a_take_recorded_for_a_watch_and_moved_twice_reads_as_recorded() {
    let base = scratch("move-back");
    ok(&base, &["watches", "new", "Tank"]);
    let args = ["watches", "new", "Wrong", "--calibre", "Rolex 3235"];
    ok(&base, &args);
    let folder = PathBuf::from(show(&base, "Tank")["folder"].as_str().unwrap());
    let session = folder.join(TAKES).join("2026-12-25 10.00");
    let inner = session.join("a_DU");
    take(&inner);
    let head = "watch = \"Tank\"\nlift = 52.0\nlift_known = false\n\n[[recording]]\n";
    let list = |file: &str| format!("{head}file = \"{file}\"\nposition = \"DU\"\n");
    std::fs::write(session.join("session.toml"), list("a_DU")).unwrap();
    std::fs::write(inner.join("session.toml"), list(".")).unwrap();
    let json = r#"{"watch": "Tank", "lift_deg": 52.0, "bph": null, "first_position": "DU"}"#;
    std::fs::write(inner.join("session.json"), json).unwrap();
    let mut at = session;
    for (to, calibre, lift, bph) in [
        ("Wrong", Some("Rolex 3235"), 55.0, Some(28_800)),
        ("Tank", None, 52.0, None),
    ] {
        let args = ["watches", "move-take", at.to_str().unwrap(), "--to", to];
        let doc = ok(&base, &args);
        assert_eq!(doc["settings_changed"], true, "{to}");
        at = PathBuf::from(doc["take"].as_str().unwrap());
        for dir in [at.clone(), at.join("a_DU")] {
            let text = std::fs::read_to_string(dir.join("session.toml")).unwrap();
            let m: timegrapher_core::session::Manifest = toml::from_str(&text).unwrap();
            assert_eq!(m.watch.as_deref(), Some(to), "{text}");
            assert_eq!(m.calibre.as_deref(), calibre, "{text}");
            assert_eq!((m.lift, m.bph), (Some(lift), bph), "{text}");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take begun with no watch and saved by the app once it was given the
/// wrong one, filed under it or still in Unsorted Takes: moved to the right
/// one it has that one's wind, and is read as it was recorded (#4344).
#[test]
fn a_take_kept_in_the_wrong_watch_and_moved_reads_as_recorded() {
    use timegrapher_core::recorder::{utc, Recorder, SessionInfo};
    let base = scratch("kept-wrong");
    let args = ["watches", "new", "Wrong", "--calibre", "Rolex 3235"];
    ok(&base, &args);
    ok(&base, &["watches", "new", "Right"]);
    let ago = |h: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(h * 3600);
    let mut lib = Library::open(&base.join("lib")).unwrap();
    for (name, h) in [("Wrong", 5), ("Right", 3)] {
        let mut w = lib.find(name).unwrap().watch.clone();
        w.full_wind = Some(utc(ago(h)));
        lib.update(&w).unwrap();
    }
    let filed = lib.find("Wrong").unwrap().dir.join(TAKES);
    let unsorted = lib.unsorted_dir().unwrap();
    drop(lib);
    let info = |watch: &str, lift_deg, bph, calibre: &str| SessionInfo {
        watch: watch.into(),
        position: "DU".into(),
        lift_deg,
        bph,
        device: "test".into(),
        sample_rate: 8000,
        bits: 16,
        software: "test".into(),
        calibre: calibre.into(),
        escapement: None,
    };
    let toml = "watch = \"Wrong\"\ncalibre = \"Rolex 3235\"\nbph = 28800\nlift = 55.0\n\
        lift_known = true\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\nwind_h = 5.0\n";
    for into in [filed, unsorted] {
        let mut r = Recorder::start(&base.join("live"), info("", 52.0, None, "")).unwrap();
        let block = timegrapher_core::capture::Block {
            samples: vec![0.1; 8000],
            at: std::time::SystemTime::now(),
        };
        r.write(&block).unwrap();
        r.set_wind_h_from_watch(Some(5.0));
        r.set_info(info("Wrong", 55.0, Some(28_800), "Rolex 3235"))
            .unwrap();
        let files = [("session.toml", toml.as_bytes())];
        let kept = r.save_copy_with_files(&into, "", None, &files).unwrap();
        drop(r);
        let kept = kept.to_str().unwrap();
        let doc = ok(&base, &["watches", "move-take", kept, "--to", "Right"]);
        assert_eq!(doc["settings_changed"], true);
        let (at, m) = moved(&doc);
        assert_eq!((m.watch.as_deref(), &m.calibre), (Some("Right"), &None));
        assert_eq!(
            (m.lift, m.lift_known, m.bph),
            (Some(52.0), Some(false), None)
        );
        assert!(timegrapher_core::set_rate::recorded_on_auto(&at));
        assert_eq!(m.recordings[0].wind_h, Some(3.0), "{}", into.display());
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Every watch has the same fields: a label set with `--field` joins them,
/// one the user had removed too, and one given nothing doesn't.
#[test]
fn a_field_set_is_one_every_watch_has() {
    let base = scratch("fields");
    let new = ["watches", "new", "Pepsi", "--field", "Strap=Oyster"];
    ok(&base, &new);
    let fields = || Library::read(&base.join("lib")).unwrap().fields().to_vec();
    let first = ["Customer", "Job Number", "Serial Number"];
    assert_eq!(fields(), [&first[..], &["Strap"]].concat());
    let mut lib = Library::open(&base.join("lib")).unwrap();
    lib.remove_field("Strap").unwrap();
    lib.remove_field("Customer").unwrap();
    drop(lib);
    let edit = ["watches", "edit", "Pepsi", "--notes", "Oiled"];
    ok(&base, &edit);
    assert_eq!(fields(), first[1..]);
    let edit = ["watches", "edit", "Pepsi", "--field", "strap=Jubilee"];
    let edit = [&edit[..], &["--field", "Customer="]].concat();
    ok(&base, &edit);
    assert_eq!(fields(), [&first[1..], &["strap"]].concat());
    let mut lib = Library::open(&base.join("lib")).unwrap();
    lib.remove_field("strap").unwrap();
    drop(lib);
    ok(
        &base,
        &["watches", "new", "Batman", "--field", "Strap=NATO"],
    );
    assert_eq!(fields(), [&first[1..], &["Strap"]].concat());
    let _ = std::fs::remove_dir_all(&base);
}
