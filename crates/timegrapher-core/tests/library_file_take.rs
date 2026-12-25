//! `library::file_take_under`, the one rule for what a take moved into a
//! watch is read with (#1283), which the app's move and `timegrapher
//! watches move-take` both call (#2453). Only a take recorded on Auto has
//! its `session.json` marked with the watch's rate (#2450).
use std::path::{Path, PathBuf};
use timegrapher_core::calibre_store::UserCalibres;
use timegrapher_core::library::{file_take_under, unname_take, Library, Watch, TAKES};
use timegrapher_core::set_rate::{recorded_on_auto, WATCH_RATE_KEY};
use timegrapher_core::take::{MANIFEST, RECORD};

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-file-take-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A take folder with `session.toml` and `session.json` as given.
fn take(dir: &Path, toml: &str, json: &str) {
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    std::fs::write(dir.join(RECORD), json).unwrap();
}

fn own(bph: u32) -> Watch {
    let mut w = Watch::new("Own");
    w.bph = Some(bph);
    w
}

/// A take recorded at a set rate, or one whose `session.json` can't be
/// read, moved into a watch that sets a rate: its `session.toml` takes
/// the watch's rate, its `session.json` keeps every byte, and the move
/// gives no error (#2450).
#[test]
fn a_take_not_recorded_on_auto_keeps_its_session_json() {
    let dir = scratch("set");
    let user = UserCalibres::default();
    for json in [
        // Recorded at a set rate, written as the recorder writes it.
        "{\n  \"watch\": \"Pepsi\",\n  \"lift_deg\": 52.0,\n  \"bph\": 21600\n}\n",
        // Corrupt, and a JSON file that is no object.
        "{\"watch\": \"Pepsi\", \"bph\": nu",
        "[1, 2]",
    ] {
        take(&dir, "watch = \"Pepsi\"\nbph = 21600\n", json);
        assert!(!recorded_on_auto(&dir), "{json}");
        assert_eq!(
            file_take_under(&dir, &own(28_800), &user),
            Ok(true),
            "{json}"
        );
        assert_eq!(std::fs::read_to_string(dir.join(RECORD)).unwrap(), json);
        let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert!(
            toml.contains("bph = 28800") && toml.contains("watch = \"Own\""),
            "{toml}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take recorded on Auto, moved into a watch that sets a rate: marked,
/// so the watch's rate stands, and read again even where `session.toml`
/// already gave that rate (Peter on #2357). Moved again, nothing changes.
#[test]
fn a_take_recorded_on_auto_is_marked_with_its_watchs_rate() {
    let dir = scratch("auto");
    let user = UserCalibres::default();
    take(
        &dir,
        "watch = \"Own\"\nbph = 17280\n",
        r#"{"watch": "Pepsi", "lift_deg": 52.0, "bph": null}"#,
    );
    assert!(recorded_on_auto(&dir));
    assert_eq!(file_take_under(&dir, &own(17_280), &user), Ok(true));
    assert!(!recorded_on_auto(&dir));
    let json = std::fs::read_to_string(dir.join(RECORD)).unwrap();
    assert!(json.contains(WATCH_RATE_KEY), "{json}");
    assert_eq!(file_take_under(&dir, &own(17_280), &user), Ok(false));
    // A watch that sets no rate leaves it on Auto.
    take(
        &dir,
        "bph = 17280\n",
        r#"{"watch": "Pepsi", "lift_deg": 52.0, "bph": null}"#,
    );
    assert_eq!(file_take_under(&dir, &Watch::new("Own"), &user), Ok(false));
    assert!(recorded_on_auto(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take kept as its analysis alone, recorded on Auto, moved into a
/// watch that sets a rate: it keeps what it was measured with, its
/// `session.json` byte for byte, and is not read again (Vernon 101).
#[test]
fn a_kept_take_recorded_on_auto_keeps_its_session_json() {
    use timegrapher_core::analysis_take::{DIR, HEADER};
    let dir = scratch("kept");
    let json = r#"{"watch": "Pepsi", "lift_deg": 52.0, "bph": null}"#;
    take(&dir, "watch = \"Pepsi\"\naudio = false\n", json);
    std::fs::create_dir_all(dir.join(DIR)).unwrap();
    std::fs::write(dir.join(DIR).join(HEADER), "{}").unwrap();
    assert!(recorded_on_auto(&dir));
    let user = UserCalibres::default();
    assert_eq!(file_take_under(&dir, &own(28_800), &user), Ok(false));
    assert_eq!(std::fs::read_to_string(dir.join(RECORD)).unwrap(), json);
    let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    assert!(
        toml.contains("watch = \"Own\"") && !toml.contains("bph"),
        "{toml}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take moved into a watch whose calibre is one of the user's own,
/// with wheels: its `session.toml` gets that calibre's `[wheels]`, in
/// place of the old calibre's (Vernon 101).
#[test]
fn a_user_calibres_wheels_go_with_the_take() {
    let dir = scratch("wheels");
    let mut user = UserCalibres::default();
    user.put_custom(
        serde_json::from_value(serde_json::json!({
            "name": "Own 1",
            "bph": 21600,
            "wheels": [
                {"name": "Escape wheel", "period_s": 7.5},
                {"name": "Third wheel", "period_s": 450.0}
            ]
        }))
        .unwrap(),
    );
    take(
        &dir,
        "calibre = \"Old 1\"\n\n[wheels]\n\"Fourth wheel\" = 60.0\n",
        "{}",
    );
    let mut w = Watch::new("Own");
    w.calibre = Some("Own 1".into());
    assert_eq!(file_take_under(&dir, &w, &user), Ok(true));
    let m: timegrapher_core::session::Manifest =
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(m.calibre.as_deref(), Some("Own 1"));
    assert_eq!(m.bph, Some(21600));
    let wheels: Vec<_> = m.wheels.into_iter().collect();
    assert_eq!(
        wheels,
        [
            ("Escape wheel".to_string(), 7.5),
            ("Third wheel".to_string(), 450.0)
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take moved back to Unsorted Takes names no watch, and keeps the rest
/// of its session file (#3506); filed again, it takes that watch's name
/// and rate. One already there stays where it is.
#[test]
fn a_take_goes_back_to_unsorted_with_no_watchs_name() {
    let root = scratch("unfile").join("Watches");
    let mut lib = Library::create(&root).unwrap();
    lib.add(&own(28_800)).unwrap();
    let w = lib.find("Own").unwrap().clone();
    let at = w.dir.join(TAKES).join("a take");
    std::fs::create_dir_all(&at).unwrap();
    take(
        &at,
        "watch = \"Own\"\n# kept\nbph = 28800\nlift = 55\n",
        "{}",
    );
    // The lock of a recording that never finished goes with it.
    let lock = at.with_file_name("a take.lock");
    std::fs::write(&lock, "").unwrap();
    lib.scan();
    let to = lib.unfile_take(&at).unwrap();
    assert!(lib.is_unsorted(&to) && !at.exists() && !lock.exists());
    assert_eq!(lib.unfile_take(&to), Ok(to.clone()));
    let text = || std::fs::read_to_string(to.join(MANIFEST)).unwrap();
    assert!(text().contains("watch = \"Own\""));
    unname_take(&to).unwrap();
    assert_eq!(text(), "# kept\nbph = 28800\nlift = 55\n");
    unname_take(&to).unwrap();
    // No session file: nothing to change.
    std::fs::remove_file(to.join(MANIFEST)).unwrap();
    assert_eq!(unname_take(&to), Ok(()));
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// A custom calibre renamed stays the calibre of every watch of it, and
/// one deleted leaves them the lift angle and beat rate it last gave, in
/// their files; no other watch changes, and a file that can't be written
/// is said while the others are done (#3556).
#[test]
fn a_custom_calibre_renamed_or_deleted_is_followed_in_its_watches() {
    let root = scratch("follow-calibre").join("Watches");
    let mut lib = Library::create(&root).unwrap();
    for (name, calibre) in [
        ("Mine", "Rn A"),
        ("Mine too", "rn a"),
        ("Other", "Rolex 3135"),
    ] {
        let mut w = Watch::new(name);
        w.calibre = Some(calibre.into());
        w.lift = Some(44.0);
        w.bph = Some(21600);
        w.notes = Some("kept".into());
        lib.add(&w).unwrap();
    }
    let mut cal: timegrapher_core::calibre_store::CustomCalibre =
        serde_json::from_str(r#"{"name":"Rn A","bph":28800,"lift_angle_deg":60.0}"#).unwrap();
    let read = |name: &str| {
        let w = Library::open(&root)
            .unwrap()
            .find(name)
            .unwrap()
            .watch
            .clone();
        assert_eq!(w.notes.as_deref(), Some("kept"));
        (w.calibre, w.lift, w.bph)
    };
    let other = read("Other");

    assert_eq!(lib.follow_calibre(&cal, Some("Rn B")), []);
    for name in ["Mine", "Mine too"] {
        assert_eq!(read(name), (Some("Rn B".into()), Some(44.0), Some(21600)));
        let w = &lib.find(name).unwrap().watch;
        assert_eq!(w.calibre.as_deref(), Some("Rn B"), "the list on show");
    }
    assert_eq!(read("Other"), other);

    cal.name = "Rn B".into();
    // A watch file replaced by a folder can't be read or written.
    let file = lib.find("Mine").unwrap().dir.join("watch.toml");
    let aside = file.with_extension("aside");
    std::fs::rename(&file, &aside).unwrap();
    std::fs::create_dir(&file).unwrap();
    let failed = lib.follow_calibre(&cal, None);
    let names: Vec<&str> = failed.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["Mine"], "{failed:?}");
    assert_eq!(read("Mine too"), (None, Some(60.0), Some(28800)));
    assert_eq!(read("Other"), other);
    let _ = std::fs::remove_dir_all(&root);
}

/// Following a calibre goes by each watch's file as it is now, not as last
/// listed: what was changed in it since stays, and a watch no longer of the
/// calibre is left alone. A library that can only be read is not written
/// (Vernon 411 on PR #3607).
#[test]
fn a_calibre_is_followed_in_the_files_as_they_are_now() {
    let root = scratch("follow-now").join("Watches");
    let mut lib = Library::create(&root).unwrap();
    for name in ["Mine", "Changed"] {
        let mut w = Watch::new(name);
        (w.calibre, w.notes) = (Some("Rn A".into()), Some("before".into()));
        lib.add(&w).unwrap();
    }
    let cal = serde_json::from_str(r#"{"name":"Rn A","bph":28800}"#).unwrap();
    let file = |name: &str| root.join(name).join("watch.toml");
    let edit = |name: &str, was: &str, now: &str| {
        let text = std::fs::read_to_string(file(name)).unwrap();
        assert!(text.contains(was), "{text}");
        std::fs::write(file(name), text.replace(was, now)).unwrap();
    };

    let mut listed = Library::read(&root).unwrap();
    let files = || ["Mine", "Changed"].map(|n| std::fs::read(file(n)).unwrap());
    let before = files();
    assert_eq!(listed.follow_calibre(&cal, Some("Rn B")).len(), 2);
    assert_eq!(files(), before);

    edit("Mine", "before", "since");
    edit("Changed", "Rn A", "Rolex 3135");
    assert_eq!(lib.follow_calibre(&cal, Some("Rn B")), []);
    let of = |name: &str| {
        let w = lib.find(name).unwrap().watch.clone();
        (w.calibre.unwrap(), w.notes.unwrap())
    };
    assert_eq!(of("Mine"), ("Rn B".into(), "since".into()));
    assert_eq!(of("Changed"), ("Rolex 3135".into(), "before".into()));
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// A take whose session file spells its lift angle `lift_angle`, moved into
/// a watch: one spelling is left, its own, so it still opens, with its
/// comments and other settings kept (#3935). A watch with the same lift, or
/// with none, changes nothing.
#[test]
fn a_take_written_with_lift_angle_still_opens_once_moved() {
    let dir = scratch("lift-angle");
    let user = UserCalibres::default();
    let before = "# by hand\nwatch = \"Own\"\nlift_angle = 55.0\nbph = 28800\n\n\
                  # dial up\n[[recording]]\nfile = \".\"\n";
    for (lift, changed) in [(Some(52.0), true), (Some(55.0), false), (None, false)] {
        take(&dir, before, "{}");
        let mut w = Watch::new("Own");
        w.lift = lift;
        assert_eq!(file_take_under(&dir, &w, &user), Ok(changed), "{lift:?}");
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let want = match changed {
            true => before
                .replace("55.0", "52.0")
                .replace("28800\n", "28800\nlift_known = true\n"),
            false => before.to_string(),
        };
        assert_eq!(text, want, "{lift:?}");
        let (m, _) = timegrapher_core::take_path::take_of(&dir).unwrap().unwrap();
        assert_eq!(m.lift, lift.or(Some(55.0)));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The user's calibre "Mine", co-axial or (with none) a Swiss lever.
fn mine(co_axial: bool) -> timegrapher_core::calibre_store::CustomCalibre {
    let mut c: timegrapher_core::calibre_store::CustomCalibre =
        serde_json::from_str(r#"{"name":"Mine","bph":21600,"lift_angle_deg":36.0}"#).unwrap();
    c.escapement = co_axial
        .then(|| timegrapher_core::calibres::Escapement::added_by_you("co-axial"))
        .flatten();
    c
}

/// A co-axial calibre of the user's own renamed or deleted: each take of it
/// saved with no escapement, in any watch, Unsorted Takes, in a folder of
/// its own in the take `timegrapher record` filed, or kept as its analysis
/// alone, keeps the co-axial's in its session file, the rest of
/// it as it was, so it is read as before (#4263). One that names its own,
/// one of another calibre, one being recorded and every take of a Swiss
/// lever are left alone.
#[test]
fn a_take_keeps_the_escapement_of_a_calibre_renamed_or_deleted() {
    const OLD: &str = "# mine\ncalibre = \"mine\"\nlift = 36.0\n\n[[recording]]\nfile = \".\"\n";
    let root = scratch("hold-escapement").join("Watches");
    let mut lib = Library::create(&root).unwrap();
    for (name, calibre) in [("Speedy", "Mine"), ("Other", "Rolex 3135")] {
        let mut w = Watch::new(name);
        w.calibre = Some(calibre.into());
        lib.add(&w).unwrap();
    }
    let takes = [
        ("Speedy/takes/old", OLD.to_string()),
        ("Speedy/takes/alone", format!("audio = false\n{OLD}")),
        ("Other/takes/old", OLD.to_string()),
        ("Unsorted/takes/old", OLD.to_string()),
        ("Speedy/takes/old/take-DU", OLD.to_string()),
        ("Speedy/takes/recorded", OLD.to_string()),
        (
            "Speedy/takes/own",
            format!("escapement = \"swiss lever\"\n{OLD}"),
        ),
        (
            "Speedy/takes/another",
            OLD.replace("mine\"", "Rolex 3135\""),
        ),
        ("Speedy/takes/none", "lift = 36.0\n".to_string()),
    ];
    let write = || {
        for (at, toml) in &takes {
            std::fs::create_dir_all(root.join(at)).unwrap();
            take(&root.join(at), toml, "{}");
        }
    };
    let read = |at: &str| std::fs::read_to_string(root.join(at).join(MANIFEST)).unwrap();
    write();
    let lock = std::fs::File::create(root.join("Speedy/takes/recorded.lock")).unwrap();
    lock.lock().unwrap();

    let file = root.join("Speedy/watch.toml");
    let watch = std::fs::read(&file).unwrap();
    lib.scan();
    assert_eq!(lib.follow_calibre(&mine(false), Some("Mine")), []);
    for (at, was) in &takes {
        assert_eq!(&read(at), was, "a Swiss lever: {at}");
    }
    for now in [Some("Mine too"), None] {
        write();
        lib.scan();
        assert_eq!(lib.follow_calibre(&mine(true), now), []);
        for (i, (at, was)) in takes.iter().enumerate() {
            let text = read(at);
            if i > 4 {
                assert_eq!(&text, was, "{at}, {now:?}");
                continue;
            }
            assert_eq!(text.replace("escapement = \"co-axial\"\n", ""), *was);
            let m = toml::from_str(&text).unwrap();
            let cfg = timegrapher_core::take::stream_settings(&m, None, Default::default());
            assert!(cfg.analysis.amplitude.escapement.is_co_axial(), "{at}");
        }
        // The watch goes back for the next.
        std::fs::write(&file, &watch).unwrap();
    }

    // One that can't be read is said by its watch's name, once, and the
    // watch's others are still done.
    write();
    let broken = ["Speedy/takes/alone", "Speedy/takes/recorded"];
    for at in broken {
        std::fs::write(root.join(at).join(MANIFEST), "calibre = ").unwrap();
    }
    let failed = lib.follow_calibre(&mine(true), None);
    let names: Vec<&str> = failed.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["Speedy"], "{failed:?}");
    for at in ["Speedy/takes/old", "Speedy/takes/old/take-DU"] {
        assert!(read(at).contains("escapement = \"co-axial\""), "{at}");
    }
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// A take moved into a watch of a co-axial calibre of the user's own keeps
/// that escapement with the calibre, and moved on into a watch of another,
/// not (#4263).
#[test]
fn a_take_filed_under_a_watch_keeps_its_calibres_escapement() {
    let dir = scratch("file-escapement");
    let mut user = UserCalibres::default();
    user.put_custom(mine(true));
    take(&dir, "calibre = \"Rolex 3135\"\n", "{}");
    for (calibre, kept) in [("Mine", true), ("Omega 3861", false)] {
        let mut w = Watch::new("Own");
        w.calibre = Some(calibre.into());
        assert_eq!(file_take_under(&dir, &w, &user), Ok(true));
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert_eq!(text.contains("escapement = \"co-axial\""), kept, "{text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
