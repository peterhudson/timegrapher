//! `library::file_take_under`, the one rule for what a take moved into a
//! watch is read with (#1283), which the app's move and `timegrapher
//! watches move-take` both call (#2453). Only a take recorded on Auto has
//! its `session.json` marked with the watch's rate (#2450).
use std::path::{Path, PathBuf};
use timegrapher_core::calibre_store::UserCalibres;
use timegrapher_core::library::{
    file_take_under, keep_take_pick, let_go_of_watch, never_saved, picked_for_added, picked_rate,
    unname_take, Library, TakePick, Watch, TAKES,
};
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
            file_take_under(&dir, None, &own(28_800), &user),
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
    assert_eq!(file_take_under(&dir, None, &own(17_280), &user), Ok(true));
    assert!(!recorded_on_auto(&dir));
    let json = std::fs::read_to_string(dir.join(RECORD)).unwrap();
    assert!(json.contains(WATCH_RATE_KEY), "{json}");
    assert_eq!(file_take_under(&dir, None, &own(17_280), &user), Ok(false));
    // A watch that sets no rate leaves it on Auto.
    take(
        &dir,
        "bph = 17280\n",
        r#"{"watch": "Pepsi", "lift_deg": 52.0, "bph": null}"#,
    );
    assert_eq!(
        file_take_under(&dir, None, &Watch::new("Own"), &user),
        Ok(false)
    );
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
    assert_eq!(file_take_under(&dir, None, &own(28_800), &user), Ok(false));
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
    assert_eq!(file_take_under(&dir, None, &w, &user), Ok(true));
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
    // Another picked, one of the table's: none of its own.
    let other = TakePick {
        calibre: Some("Unitas 6497-2"),
        ..Default::default()
    };
    keep_take_pick(&dir, &other, &user).unwrap();
    let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    assert!(!text.contains("wheel"), "{text}");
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
    unname_take(&to, None, &UserCalibres::default()).unwrap();
    assert_eq!(text(), "# kept\nbph = 28800\nlift = 55\n");
    unname_take(&to, None, &UserCalibres::default()).unwrap();
    // No session file: nothing to change.
    std::fs::remove_file(to.join(MANIFEST)).unwrap();
    assert_eq!(unname_take(&to, None, &UserCalibres::default()), Ok(false));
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
        assert_eq!(
            file_take_under(&dir, None, &w, &user),
            Ok(changed),
            "{lift:?}"
        );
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

/// A beat rate, Auto or a calibre picked for a take opened is in its two
/// session files, so every reader reads it so: a rate over one recorded on
/// Auto, Auto over one recorded at a rate, although its calibre gives one.
/// Auto a take can't say is refused, and nothing written (#4225).
#[test]
fn what_is_picked_for_an_opened_take_is_kept_in_it() {
    use timegrapher_core::recorder::auto_picked;
    let dir = scratch("picked");
    let user = UserCalibres::default();
    let text = || std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let read_at = || {
        let m: timegrapher_core::session::Manifest = toml::from_str(&text()).unwrap();
        let mut s = timegrapher_core::library::own_settings(&m).unwrap();
        timegrapher_core::set_rate::read_as_recorded(&dir, &mut s.stream.analysis);
        s.stream.analysis.bph
    };
    let pick = |bph| TakePick {
        bph: Some(bph),
        ..Default::default()
    };
    let session = "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = \".\"\n";
    for json in [
        r#"{"lift_deg": 52.0, "bph": null}"#,
        r#"{"lift_deg": 52.0, "bph": 28800}"#,
    ] {
        take(&dir, session, json);
        keep_take_pick(&dir, &pick(Some(18_000)), &user).unwrap();
        assert_eq!(read_at(), Some(18_000), "{json}");
        let calibre = TakePick {
            calibre: Some("Unitas 6497-2"),
            lift: Some((44.0, true)),
            bph: Some(Some(21_600)),
        };
        keep_take_pick(&dir, &calibre, &user).unwrap();
        assert_eq!(read_at(), Some(21_600), "{json}");
        assert!(text().contains("calibre = \"Unitas 6497-2\""), "{}", text());
        assert!(text().contains("lift = 44.0"), "{}", text());
        assert!(!auto_picked(&dir), "{json}");
        keep_take_pick(&dir, &pick(None), &user).unwrap();
        assert_eq!(read_at(), None, "{json}");
        assert!(recorded_on_auto(&dir) && auto_picked(&dir), "{json}");
        keep_take_pick(&dir, &pick(Some(18_000)), &user).unwrap();
        assert_eq!(read_at(), Some(18_000), "{json}");
        let none = TakePick {
            calibre: Some(""),
            ..Default::default()
        };
        keep_take_pick(&dir, &none, &user).unwrap();
        assert!(!text().contains("calibre"), "{}", text());
    }
    take(&dir, session, "{}");
    std::fs::remove_file(dir.join(RECORD)).unwrap();
    keep_take_pick(&dir, &pick(None), &user).unwrap();
    assert_eq!(read_at(), None);
    let with = format!("calibre = \"Unitas 6497-2\"\n{session}");
    std::fs::write(dir.join(MANIFEST), &with).unwrap();
    let why = keep_take_pick(&dir, &pick(None), &user).unwrap_err();
    assert!(why.contains("read at its calibre's 21600 bph"), "{why}");
    assert_eq!(text(), with);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Comment lines above a beat rate, calibre or watch taken out of a session
/// file stay, over what comes next (Felix 93 on #4272).
#[test]
fn a_comment_stays_when_what_is_under_it_goes() {
    let dir = scratch("comments");
    let user = UserCalibres::default();
    let text = || std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let auto = TakePick {
        bph: Some(None),
        ..Default::default()
    };
    let none = TakePick {
        calibre: Some(""),
        ..Default::default()
    };
    let entry = "[[recording]]\nfile = \".\"\n";
    let json = r#"{"lift_deg": 52.0, "bph": null}"#;
    take(
        &dir,
        &format!("# mine\nwatch = \"Own\"\n# two\ncalibre = \"X\"\nbph = 18000\n\n# last\n{entry}"),
        json,
    );
    unname_take(&dir, None, &UserCalibres::default()).unwrap();
    assert_eq!(
        text(),
        format!("# mine\n# two\ncalibre = \"X\"\nbph = 18000\n\n# last\n{entry}")
    );
    keep_take_pick(&dir, &none, &user).unwrap();
    assert_eq!(
        text(),
        format!("# mine\n# two\nbph = 18000\n\n# last\n{entry}")
    );
    keep_take_pick(&dir, &auto, &user).unwrap();
    assert_eq!(text(), format!("# mine\n# two\n\n# last\n{entry}"));
    take(&dir, "# all\nbph = 18000\n", json);
    keep_take_pick(&dir, &auto, &user).unwrap();
    assert_eq!(text(), "# all\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take `timegrapher record` filed is a folder with a session file of its
/// own in the session folder that lists it, which the Watches row and
/// `session` read: a pick is put in both, and in the session's other takes.
/// Refused in one, it is written in none (Felix 93 on #4272).
#[test]
fn a_pick_reaches_the_session_folder_its_take_is_listed_in() {
    let dir = scratch("nested");
    let user = UserCalibres::default();
    let text = |d: &std::path::Path| std::fs::read_to_string(d.join(MANIFEST)).unwrap();
    let (one, two, other) = (dir.join("DU"), dir.join("DD"), dir.join("not listed"));
    let json = r#"{"lift_deg": 52.0, "bph": 18000}"#;
    let own = "bph = 18000\nlift = 52.0\n\n[[recording]]\nfile = \".\"\n";
    let all = [&one, &two, &other];
    for d in all {
        std::fs::create_dir_all(d).unwrap();
        take(d, own, json);
    }
    // One it lists outside it, as a file written by hand can.
    let outside = scratch("nested-outside");
    take(&outside, own, json);
    let up = format!("../{}", outside.file_name().unwrap().to_str().unwrap());
    let entries = ["DU", "DD", &up].map(|f| format!("[[recording]]\nfile = \"{f}\"\n"));
    let entries = entries.join("\n");
    std::fs::write(
        dir.join(MANIFEST),
        format!("bph = 18000\nlift = 52.0\n\n{entries}"),
    )
    .unwrap();
    let pick = TakePick {
        bph: Some(Some(21_600)),
        lift: Some((44.0, true)),
        ..Default::default()
    };
    keep_take_pick(&one, &pick, &user).unwrap();
    for d in [&one, &two, &dir] {
        let t = text(d);
        assert!(
            t.contains("bph = 21600") && t.contains("lift = 44.0"),
            "{t}"
        );
    }
    assert_eq!(text(&other), own);
    assert_eq!(text(&outside), own, "outside the session folder");
    keep_take_pick(&other, &pick, &user).unwrap();
    assert!(text(&other).contains("bph = 21600"), "alone");
    // The session folder has no session.json to say Auto in.
    let calibre = TakePick {
        calibre: Some("Unitas 6497-2"),
        ..Default::default()
    };
    keep_take_pick(&two, &calibre, &user).unwrap();
    let was = all.map(|d| text(d));
    let auto = TakePick {
        bph: Some(None),
        ..Default::default()
    };
    keep_take_pick(&one, &auto, &user).unwrap_err();
    assert_eq!(all.map(|d| text(d)), was);
    assert!(!recorded_on_auto(&one));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

/// A take the session lists that has no session file there to write a pick
/// in is given as left out, its folder moved away or its file gone. A sound
/// file it lists that isn't there is no take. Moved to another watch, the
/// session is filed as before (#4606).
#[test]
fn a_pick_says_which_listed_takes_it_could_not_reach() {
    let dir = scratch("nested-away");
    let user = UserCalibres::default();
    let json = r#"{"lift_deg": 52.0, "bph": 18000}"#;
    let own = "bph = 18000\n\n[[recording]]\nfile = \".\"\n";
    let [here, away, bare, sound] = ["DU", "DD", "LU", "CU.wav"].map(|n| dir.join(n));
    std::fs::create_dir_all(&here).unwrap();
    std::fs::create_dir_all(&bare).unwrap();
    // Called as a sound file is, and a folder all the same.
    std::fs::create_dir_all(&sound).unwrap();
    take(&here, own, json);
    take(&sound, own, json);
    let entries = ["DU", "DD", "LU", "CU.wav", "CD.wav"];
    let entries = entries.map(|f| format!("[[recording]]\nfile = \"{f}\"\n"));
    let listed = format!("bph = 18000\n\n{}", entries.concat());
    std::fs::write(dir.join(MANIFEST), listed).unwrap();
    let pick = TakePick {
        bph: Some(Some(21_600)),
        ..Default::default()
    };
    let kept = keep_take_pick(&here, &pick, &user).unwrap();
    assert_eq!(kept.dirs, [here.clone(), sound.clone(), dir.clone()]);
    assert_eq!(kept.left_out, [away.clone(), bare.clone()]);
    for d in &kept.dirs {
        let text = std::fs::read_to_string(d.join(MANIFEST)).unwrap();
        assert!(text.contains("bph = 21600"), "{text}");
    }
    unname_take(&dir, None, &user).unwrap();
    assert!(!away.exists() && !bare.join(MANIFEST).exists());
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

    lib.scan();
    assert_eq!(lib.keep_escapements(&mine(false)), []);
    for (at, was) in &takes {
        assert_eq!(&read(at), was, "a Swiss lever: {at}");
    }
    // A library that can only be read: nothing is written, and where a take
    // needed it is said.
    let names = |failed: Vec<(String, String)>| failed.into_iter().map(|f| f.0).collect::<Vec<_>>();
    let kept = Library::read(&root).unwrap().keep_escapements(&mine(true));
    assert_eq!(names(kept), ["Other", "Speedy", "Unsorted"]);
    for (at, was) in &takes {
        assert_eq!(&read(at), was, "only read: {at}");
    }
    assert_eq!(lib.keep_escapements(&mine(true)), []);
    for (i, (at, was)) in takes.iter().enumerate() {
        let text = read(at);
        if i > 4 {
            assert_eq!(&text, was, "{at}");
            continue;
        }
        assert_eq!(text.replace("escapement = \"co-axial\"\n", ""), *was);
        let m = toml::from_str(&text).unwrap();
        let cfg = timegrapher_core::take::stream_settings(&m, None, Default::default());
        assert!(cfg.analysis.amplitude.escapement.is_co_axial(), "{at}");
    }

    // One that can't be read is said by its watch's name, once, and the
    // watch's others are still done.
    write();
    let broken = ["Speedy/takes/alone", "Speedy/takes/recorded"];
    for at in broken {
        std::fs::write(root.join(at).join(MANIFEST), "calibre = ").unwrap();
    }
    assert_eq!(names(lib.keep_escapements(&mine(true))), ["Speedy"]);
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
        assert_eq!(file_take_under(&dir, None, &w, &user), Ok(true));
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert_eq!(text.contains("escapement = \"co-axial\""), kept, "{text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A calibre picked for an opened take (#4225) is kept with the escapement
/// of one of the user's own (#4263), and another takes the last one's place.
/// The same picked again leaves the take's own.
#[test]
fn a_calibre_picked_for_a_take_keeps_its_escapement() {
    let dir = scratch("pick-escapement");
    let mut user = UserCalibres::default();
    user.put_custom(mine(true));
    let own = "calibre = \"Rolex 3135\"\nescapement = \"co-axial\"\n";
    take(&dir, own, "{}");
    let picked = |calibre| {
        let pick = TakePick {
            calibre: Some(calibre),
            ..Default::default()
        };
        keep_take_pick(&dir, &pick, &user).unwrap();
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        text.contains("escapement = \"co-axial\"")
    };
    assert!(picked("Rolex 3135"), "the take's own");
    assert!(!picked("ETA 2824-2"));
    assert!(picked("Mine"));
    assert!(picked("Mine"), "again");
    assert!(!picked("Omega 3861"), "the table gives it");
    assert!(picked("Mine"));
    assert!(!picked(""), "no calibre");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Swiss lever of the user's own under a name the table gives a co-axial
/// is kept as one (#4497); the table's own is left to the table.
#[test]
fn a_lever_named_as_a_co_axial_of_the_table_is_kept_as_one() {
    use timegrapher_core::escapement::Escapement;
    let dir = scratch("lever-escapement");
    let mut user = UserCalibres::default();
    let mut w = Watch::new("Own");
    w.calibre = Some("Omega 3861".into());
    let entry = "\n[[recording]]\nfile = \".\"\n";
    for kept in [None, Some(Escapement::SwissLever)] {
        take(&dir, &format!("calibre = \"Rolex 3135\"\n{entry}"), "{}");
        assert_eq!(file_take_under(&dir, None, &w, &user), Ok(true));
        assert_eq!(manifest(&dir).escapement, kept);
        let mut own = mine(false);
        own.name = "Omega 3861".into();
        user.put_custom(own);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn manifest(dir: &Path) -> timegrapher_core::session::Manifest {
    toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap()
}

/// What the take in `dir` is read with: calibre, lift angle and whether it
/// is known, beat rate (none on Auto).
fn read_at(dir: &Path) -> (Option<String>, Option<f64>, bool, Option<u32>) {
    let m = manifest(dir);
    let s = timegrapher_core::library::own_settings(&m).unwrap();
    let a = timegrapher_core::set_rate::as_recorded(dir, &s)
        .stream
        .analysis;
    (m.calibre, m.lift, a.lift_known, a.bph)
}

fn wrong() -> Watch {
    let mut w = Watch::new("Wrong");
    w.calibre = Some("Rolex 3235".into());
    w
}

/// A take moved to a wrong watch and on, to its own watch or to Unsorted
/// Takes, is read as it was recorded, not with the wrong watch's calibre,
/// lift angle and beat rate (#4268). What was picked for it meanwhile stays.
#[test]
fn what_a_wrong_watch_set_goes_when_the_take_leaves_it() {
    let dir = scratch("wrong");
    let user = UserCalibres::default();
    let (tank, wrong) = (Watch::new("Tank"), wrong());
    let entry = "\n[[recording]]\nfile = \".\"\n";
    let auto = r#"{"watch": "Tank", "lift_deg": 52.0, "bph": null, "first_position": "DU"}"#;
    let set = r#"{"watch": "Tank", "calibre": "Unitas 6497-2", "escapement": "co-axial",
                  "lift_deg": 44.0, "bph": 18000, "first_position": "DU"}"#;
    // On Auto, though its calibre gives a rate.
    let auto_cal = r#"{"watch": "Tank", "calibre": "Unitas 6497-2", "lift_deg": 44.0,
                       "bph": null, "first_position": "DU"}"#;
    let cal = "calibre = \"Unitas 6497-2\"\nlift = 44.0\nlift_known = true\n";
    let old = r#"{"watch": "Tank", "lift_deg": 52.0, "bph": 21600}"#;
    let own = "calibre = \"Unitas 6497-2\"\nescapement = \"co-axial\"\nbph = 18000\nlift = 44.0\n";
    for (toml, json) in [
        ("lift = 52.0\nlift_known = false\n", auto),
        (cal, auto_cal),
        (own, set),
        ("calibre = \"Rolex 3235\"\nbph = 21600\n", old),
    ] {
        take(&dir, &format!("watch = \"Tank\"\n{toml}{entry}"), json);
        let first = read_at(&dir);
        assert_eq!(file_take_under(&dir, None, &wrong, &user), Ok(true));
        assert_eq!(
            read_at(&dir),
            (Some("Rolex 3235".into()), Some(55.0), true, Some(28_800))
        );
        assert_eq!(file_take_under(&dir, Some(&wrong), &tank, &user), Ok(true));
        if json == old {
            // It doesn't say whether it had a calibre, so that stays.
            let kept = (Some("Rolex 3235".into()), Some(52.0), true, Some(21_600));
            assert_eq!(read_at(&dir), kept);
            continue;
        }
        assert_eq!(read_at(&dir), first);
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert_eq!(text.contains("co-axial"), json == set, "{text}");
        // By way of a watch with a lift angle alone (#4318).
        let mut slim = Watch::new("Slim");
        slim.lift = Some(41.0);
        file_take_under(&dir, Some(&tank), &slim, &user).unwrap();
        assert_eq!(read_at(&dir).1, Some(41.0));
        file_take_under(&dir, Some(&slim), &tank, &user).unwrap();
        assert_eq!(read_at(&dir), first);
        // By way of one at the lift angle a take is assumed at.
        let mut same = Watch::new("Same");
        same.calibre = Some("Rolex 3135".into());
        file_take_under(&dir, Some(&tank), &same, &user).unwrap();
        let (_, lift, known, _) = read_at(&dir);
        assert_eq!((lift, known), (Some(52.0), true));
        file_take_under(&dir, Some(&same), &tank, &user).unwrap();
        assert_eq!(read_at(&dir), first);
        // By way of Unsorted Takes.
        file_take_under(&dir, Some(&tank), &wrong, &user).unwrap();
        assert_eq!(unname_take(&dir, Some(&wrong), &user), Ok(true));
        assert_eq!(read_at(&dir), first);
        // Into the watch it is in: nothing written.
        file_take_under(&dir, None, &wrong, &user).unwrap();
        let files = || [MANIFEST, RECORD].map(|f| std::fs::read(dir.join(f)).unwrap());
        let before = files();
        assert_eq!(
            file_take_under(&dir, Some(&wrong), &wrong, &user),
            Ok(false)
        );
        assert_eq!(files(), before);
        // What is picked there is the take's own.
        let pick = TakePick {
            calibre: Some("ETA 2824-2"),
            lift: Some((48.0, true)),
            bph: Some(Some(19_800)),
        };
        keep_take_pick(&dir, &pick, &user).unwrap();
        file_take_under(&dir, Some(&wrong), &tank, &user).unwrap();
        let picked = (Some("ETA 2824-2".into()), Some(48.0), true, Some(19_800));
        assert_eq!(read_at(&dir), picked);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take `timegrapher record --watch` filed, a session folder with a take
/// folder for each position, moved: each of its session files gets the new
/// watch's name and settings, or loses the name (#4309), and all go back to
/// what was recorded, which only the takes inside say (#4268).
#[test]
fn a_move_reaches_the_takes_in_a_session_folder() {
    let dir = scratch("session-folder");
    let user = UserCalibres::default();
    let (tank, wrong) = (Watch::new("Tank"), wrong());
    let head = "watch = \"Tank\"\nlift = 52.0\nlift_known = false\n";
    let entry = |f: &str| format!("\n[[recording]]\nfile = \"{f}\"\n");
    let inner = ["a_DU", "a_DD"].map(|n| dir.join(n));
    for i in &inner {
        std::fs::create_dir(i).unwrap();
        let json = r#"{"watch": "Tank", "lift_deg": 52.0, "bph": null, "first_position": "DU"}"#;
        take(i, &format!("{head}{}", entry(".")), json);
    }
    let list = format!("{head}{}{}", entry("a_DU"), entry("a_DD"));
    std::fs::write(dir.join(MANIFEST), list).unwrap();
    let all = || [&dir, &inner[0], &inner[1]];
    let first = all().map(|d| read_at(d));
    let named = |d: &Path| manifest(d).watch;
    assert_eq!(file_take_under(&dir, Some(&tank), &wrong, &user), Ok(true));
    for d in all() {
        let sub = (Some("Rolex 3235".into()), Some(55.0), true, Some(28_800));
        assert_eq!(read_at(d), sub, "{}", d.display());
        assert_eq!(named(d).as_deref(), Some("Wrong"));
    }
    assert_eq!(unname_take(&dir, Some(&wrong), &user), Ok(true));
    assert_eq!(all().map(|d| read_at(d)), first);
    assert_eq!(all().map(|d| named(d)), [None, None, None]);
    // As an earlier version moved it, only the folder's file written.
    let moved = "watch = \"Wrong\"\ncalibre = \"Rolex 3235\"\nbph = 28800\nlift = 55.0\n\
                 lift_known = true\n";
    let list = format!("{moved}{}{}", entry("a_DU"), entry("a_DD"));
    std::fs::write(dir.join(MANIFEST), list).unwrap();
    assert_eq!(file_take_under(&dir, Some(&wrong), &tank, &user), Ok(true));
    assert_eq!(all().map(|d| read_at(d)), first);
    // One of them can't be read: nothing is written.
    std::fs::write(inner[1].join(MANIFEST), "lift = = 1\n").unwrap();
    let before = std::fs::read(dir.join(MANIFEST)).unwrap();
    assert!(file_take_under(&dir, None, &wrong, &user).is_err());
    assert_eq!(std::fs::read(dir.join(MANIFEST)).unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take begun with no watch and no wind, filed under a watch, takes its
/// hours since that watch's full wind (#4236): never over one of its own,
/// never from a watch wound after it began, and never for a take begun on
/// a watch or named for one. It isn't read again for it.
#[test]
fn a_take_with_no_watch_takes_the_wind_of_the_one_it_is_filed_under() {
    let dir = scratch("wind");
    let user = UserCalibres::default();
    let entry = "[[recording]]\nfile = \".\"\n";
    let own_wind = format!("{entry}wind_h = 2.0\n");
    let named = format!("watch = \"Pepsi\"\n{entry}");
    let two = format!("{entry}{entry}");
    let (before, after) = ("2026-12-24T07:00:00.000Z", "2026-12-24T12:30:00.000Z");
    for (toml, begun_on, wound, want) in [
        (entry, "", Some(before), Some(5.0)),
        (&two, "", Some(before), Some(5.0)),
        (entry, "", Some(after), None),
        (entry, "", None, None),
        (&own_wind, "", Some(before), Some(2.0)),
        (&named, "", Some(before), None),
        (entry, "Pepsi", Some(before), None),
    ] {
        let json = format!(
            "{{\"watch\": \"{begun_on}\", \"started_utc\": \"2026-12-24T12:00:00.000Z\", \
             \"lift_deg\": 52.0, \"bph\": 28800}}"
        );
        take(&dir, toml, &json);
        let mut w = Watch::new("Own");
        w.full_wind = wound.map(str::to_string);
        assert_eq!(
            file_take_under(&dir, None, &w, &user),
            Ok(false),
            "{toml} {json}"
        );
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let m: timegrapher_core::session::Manifest = toml::from_str(&text).unwrap();
        assert_eq!(m.watch.as_deref(), Some("Own"));
        assert!(
            m.recordings.iter().all(|r| r.wind_h == want),
            "{text} {json} {wound:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take filed under the wrong watch, then moved to the right one, straight
/// or by way of Unsorted Takes, has the right one's wind, or none where that
/// has none. A wind set by hand stays, and a watch's own take keeps what it
/// began with (Felix 89 on #4321).
#[test]
fn a_take_moved_on_lets_go_of_the_wind_of_the_watch_it_leaves() {
    let root = scratch("wrong-watch").join("lib");
    let user = UserCalibres::default();
    let mut lib = Library::create(&root).unwrap();
    for (name, wound) in [
        ("Wrong", Some("2026-12-24T07:00:00.000Z")),
        ("Right", Some("2026-12-24T09:00:00.000Z")),
        ("No Wind", None),
    ] {
        let mut w = Watch::new(name);
        w.full_wind = wound.map(str::to_string);
        lib.add(&w).unwrap();
    }
    let entry = "# mine\nlift = 52.0\n\n# up\n[[recording]]\nfile = \".\"\n";
    let by_hand = format!("{entry}wind_h = 2.0\n");
    for (n, (toml, begun_on, to, want)) in [
        (entry, "", "Right", Some(3.0)),
        (entry, "", "No Wind", None),
        (&by_hand, "", "Right", Some(2.0)),
        (entry, "Wrong", "Right", None),
    ]
    .into_iter()
    .enumerate()
    {
        for by_unsorted in [false, true] {
            let what = format!("{toml} {begun_on} {to} {by_unsorted}");
            let mut at = lib
                .unsorted_dir()
                .unwrap()
                .join(format!("{n}{by_unsorted}"));
            std::fs::create_dir_all(&at).unwrap();
            let json = format!(
                "{{\"watch\": \"{begun_on}\", \"started_utc\": \"2026-12-24T12:00:00.000Z\", \
                 \"lift_deg\": 52.0, \"bph\": 28800}}"
            );
            take(&at, toml, &json);
            lib.scan();
            for name in ["Wrong", to] {
                let w = lib.find(name).unwrap().watch.clone();
                at = lib.move_take(&at, &w.id).unwrap();
                file_take_under(&at, None, &w, &user).unwrap();
                if by_unsorted && name == "Wrong" {
                    at = lib.unfile_take(&at).unwrap();
                    unname_take(&at, None, &user).unwrap();
                }
            }
            let text = std::fs::read_to_string(at.join(MANIFEST)).unwrap();
            let m: timegrapher_core::session::Manifest = toml::from_str(&text).unwrap();
            assert_eq!(m.watch.as_deref(), Some(to), "{what}");
            assert_eq!(m.recordings[0].wind_h, want, "{what}: {text}");
            assert!(
                text.starts_with("# mine\n") && text.contains("# up\n[[rec"),
                "{text}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// A wind given by hand stays with its take through every move, though it is
/// just what the watch it leaves gives too: typed before it is filed, or set
/// on it there, with Set Wind or in its file (#4509). One a watch gave goes
/// with that watch, wound again since or not, and leaves nothing behind that
/// takes a later one for it.
#[test]
fn a_wind_given_by_hand_stays_though_it_is_the_watchs_too() {
    let root = scratch("same-wind").join("lib");
    let user = UserCalibres::default();
    let mut lib = Library::create(&root).unwrap();
    for (name, wound) in [
        ("A", Some("2026-12-24T07:00:00.000Z")),
        ("B", Some("2026-12-24T09:00:00.000Z")),
        ("No Wind", None),
    ] {
        let mut w = Watch::new(name);
        w.full_wind = wound.map(str::to_string);
        lib.add(&w).unwrap();
    }
    let entry = "[[recording]]\nfile = \".\"\n";
    let typed = |h: f64| format!("{entry}wind_h = {h:.1}\n");
    let json = "{\"watch\": \"\", \"started_utc\": \"2026-12-24T12:00:00.000Z\", \
                \"lift_deg\": 52.0, \"bph\": 28800}";
    enum Set {
        No,
        Wind(f64),
        InFile(f64),
    }
    use Set::*;
    // Each stop: the watch, the wind there, and one set by hand there.
    type Stop = (&'static str, Option<f64>, Set);
    let cases: [(String, &[Stop]); 7] = [
        (typed(2.0), &[("A", Some(2.0), No), ("B", Some(2.0), No)]),
        (typed(5.0), &[("A", Some(5.0), No), ("B", Some(5.0), No)]),
        (entry.into(), &[("A", Some(5.0), No), ("B", Some(3.0), No)]),
        (
            entry.into(),
            &[("A", Some(5.0), Wind(5.0)), ("B", Some(5.0), No)],
        ),
        (
            entry.into(),
            &[("A", Some(5.0), InFile(2.0)), ("B", Some(2.0), No)],
        ),
        (
            entry.into(),
            &[
                ("A", Some(5.0), No),
                ("No Wind", None, InFile(5.0)),
                ("B", Some(5.0), No),
            ],
        ),
        (
            entry.into(),
            &[
                ("A", Some(5.0), No),
                ("wound again", None, No),
                ("B", Some(3.0), No),
            ],
        ),
    ];
    for (n, (toml, stops)) in cases.iter().enumerate() {
        for by_unsorted in [false, true] {
            let unsorted = lib.unsorted_dir().unwrap();
            let mut at = unsorted.join(format!("{n}{by_unsorted}"));
            std::fs::create_dir_all(&at).unwrap();
            take(&at, toml, json);
            lib.scan();
            let was = lib.find("A").unwrap().watch.clone();
            let mut from: Option<Watch> = None;
            for (name, want, set) in *stops {
                let what = format!("{n} {by_unsorted} {name}");
                if *name == "wound again" {
                    let mut w = was.clone();
                    w.full_wind = Some("2026-12-24T18:00:00.000Z".into());
                    lib.update(&w).unwrap();
                    continue;
                }
                if let Some(f) = from.as_ref().filter(|_| by_unsorted) {
                    at = lib.unfile_take(&at).unwrap();
                    unname_take(&at, Some(f), &user).unwrap();
                }
                let w = lib.find(name).unwrap().watch.clone();
                at = lib.move_take(&at, &w.id).unwrap();
                file_take_under(&at, from.as_ref(), &w, &user).unwrap();
                assert_eq!(manifest(&at).recordings[0].wind_h, *want, "{what}");
                match set {
                    No => {}
                    Wind(h) => timegrapher_core::full_wind::set_take_wind_h(&at, Some(*h)).unwrap(),
                    InFile(h) => {
                        let file = at.join(MANIFEST);
                        let text = std::fs::read_to_string(&file).unwrap();
                        let text = text.replace("wind_h = 5.0\n", "");
                        std::fs::write(&file, format!("{text}wind_h = {h:.1}\n")).unwrap();
                    }
                }
                from = Some(w);
            }
            lib.update(&was).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// A session folder `timegrapher record` made with no watch, filed under a
/// wound watch and moved on: no file of it is left with that watch's wind
/// (Vernon 421 on #4324).
#[test]
fn a_session_folder_moved_on_keeps_no_wind_of_the_watch_it_leaves() {
    let root = scratch("wound-folder").join("lib");
    let user = UserCalibres::default();
    let mut lib = Library::create(&root).unwrap();
    let mut wrong = Watch::new("Wrong");
    wrong.full_wind = Some("2026-12-24T07:00:00.000Z".into());
    lib.add(&wrong).unwrap();
    lib.add(&Watch::new("Right")).unwrap();
    let mut at = lib.unsorted_dir().unwrap().join("folder");
    let inner = at.join("a_DU");
    std::fs::create_dir_all(&inner).unwrap();
    let json = r#"{"watch": "", "started_utc": "2026-12-24T12:00:00.000Z", "lift_deg": 52.0}"#;
    take(&inner, "[[recording]]\nfile = \".\"\n", json);
    std::fs::write(at.join(MANIFEST), "[[recording]]\nfile = \"a_DU\"\n").unwrap();
    lib.scan();
    let mut from = None;
    for name in ["Wrong", "Right"] {
        let w = lib.find(name).unwrap().watch.clone();
        at = lib.move_take(&at, &w.id).unwrap();
        file_take_under(&at, from.as_ref(), &w, &user).unwrap();
        from = Some(w);
    }
    for dir in [at.clone(), at.join("a_DU")] {
        let m = manifest(&dir);
        assert_eq!(m.watch.as_deref(), Some("Right"));
        assert_eq!(m.recordings[0].wind_h, None, "{}", dir.display());
    }
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// A take given the wrong watch and still in Unsorted Takes, its file
/// naming that watch, lets go of its settings and its wind when it is moved
/// to the right one (#4344); filed under the watch it names, it keeps them.
/// Where two watches have the name, nobody knows whose they are.
#[test]
fn a_take_waiting_in_unsorted_lets_go_of_the_watch_its_file_names() {
    let user = UserCalibres::default();
    for (to, twin) in [("Right", false), ("Wrong", false), ("Right", true)] {
        let root = scratch(&format!("waits-{to}-{twin}")).join("lib");
        let mut lib = Library::create(&root).unwrap();
        let mut given = wrong();
        given.full_wind = Some("2026-12-24T07:00:00.000Z".into());
        let mut right = Watch::new("Right");
        right.full_wind = Some("2026-12-24T09:00:00.000Z".into());
        lib.add(&given).unwrap();
        lib.add(&right).unwrap();
        let to = lib.find(to).unwrap().watch.clone();
        if twin {
            // Copied in by hand.
            let copy = root.join("Wrong copy");
            std::fs::create_dir_all(&copy).unwrap();
            let toml = "id = \"0123456789abcdef\"\nname = \"Wrong\"\n";
            std::fs::write(copy.join("watch.toml"), toml).unwrap();
        }
        let kept = lib.unsorted_dir().unwrap().join("a take");
        std::fs::create_dir_all(&kept).unwrap();
        let json = r#"{"watch": "", "started_utc": "2026-12-24T12:00:00.000Z",
            "lift_deg": 52.0, "bph": null, "first_position": "DU"}"#;
        let toml = "lift = 52.0\nlift_known = false\n\n[[recording]]\nfile = \".\"\n";
        take(&kept, toml, json);
        // Saved with the watch given it: its name, settings and wind.
        file_take_under(&kept, None, &given, &user).unwrap();
        let set = (read_at(&kept), manifest(&kept).recordings[0].wind_h);
        assert_eq!(set.1, Some(5.0));
        lib.scan();
        assert_eq!(lib.watch_left(&kept).is_none(), twin);
        let from = lib.watch_left(&kept).map(|e| e.watch.clone());
        let moved = lib.move_take(&kept, &to.id).unwrap();
        file_take_under(&moved, from.as_ref(), &to, &user).unwrap();
        let wind = manifest(&moved).recordings[0].wind_h;
        if to.name == "Right" && !twin {
            assert_eq!(read_at(&moved), (None, Some(52.0), false, None));
            assert_eq!(wind, Some(3.0));
        } else {
            assert_eq!((read_at(&moved), wind), set, "{twin}");
        }
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }
}

/// What is held for a take and not saved yet goes back as its file does when
/// the take leaves a wrong watch (#4360), recorded on Auto or at a set rate.
/// A lift angle picked stays, whether that watch has it too or not, and so
/// does all of a take kept as its analysis.
#[test]
fn settings_not_saved_yet_go_back_as_the_takes_file_does() {
    let user = UserCalibres::default();
    let dir = scratch("held");
    let auto = r#"{"lift_deg": 52.0, "bph": null, "first_position": "DU"}"#;
    let set = r#"{"lift_deg": 50.0, "bph": 21600, "calibre": "ETA 2824-2",
        "first_position": "DU"}"#;
    let held = "calibre = \"Rolex 3235\"\nlift = 55.0\nlift_known = true\nbph = 28800\n";
    let eta = Some("ETA 2824-2".to_string());
    let recorded = || timegrapher_core::recorder::recorded_setup(&dir).unwrap();
    for (json, want) in [
        (auto, (None, Some(52.0), Some(false), None)),
        (set, (eta, Some(50.0), Some(true), Some(21_600))),
    ] {
        take(&dir, "lift = 52.0\nlift_known = false\n", json);
        let now = toml::from_str(held).unwrap();
        let m = let_go_of_watch(&dir, &recorded(), &wrong(), &now, &user).unwrap();
        assert_eq!((m.calibre, m.lift, m.lift_known, m.bph), want, "{json}");
    }
    let picked = toml::from_str("lift = 47.0\nlift_known = true\n").unwrap();
    let mut both = Watch::new("Both");
    both.lift = Some(47.0);
    take(&dir, "", r#"{"lift_deg": 47.0, "bph": null}"#);
    for w in [wrong(), both] {
        assert!(let_go_of_watch(&dir, &recorded(), &w, &picked, &user).is_none());
    }
    use timegrapher_core::analysis_take::{DIR, HEADER};
    std::fs::create_dir_all(dir.join(DIR)).unwrap();
    std::fs::write(dir.join(DIR).join(HEADER), "{}").unwrap();
    let now = toml::from_str(held).unwrap();
    assert!(let_go_of_watch(&dir, &recorded(), &wrong(), &now, &user).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take never saved, with only what its `session.json` says, given a
/// watch: a session file with the watch's settings, what the watch leaves
/// unset as recorded, and the positions, clock log and wind a saved take
/// has (#4398). Where nobody knew its position, it names none and is masked.
#[test]
fn a_take_never_saved_gets_a_session_file_with_its_watch() {
    let user = UserCalibres::default();
    let dir = scratch("never-saved");
    let sound = timegrapher_core::audio::Audio {
        samples: vec![0.0; 100 * 8000],
        sample_rate: 8000,
    };
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &sound).unwrap();
    std::fs::write(dir.join("clock.csv"), "unix_s,frames\n").unwrap();
    let mut tank = Watch::new("Tank");
    tank.lift = Some(48.0);
    tank.full_wind = Some("2026-12-24T07:00:00.000Z".into());
    let given = |json: &str, w: &Watch| {
        let _ = std::fs::remove_file(dir.join(MANIFEST));
        std::fs::write(dir.join(RECORD), json).unwrap();
        assert!(never_saved(&dir));
        let changed = file_take_under(&dir, None, w, &user).unwrap();
        assert!(!never_saved(&dir));
        (manifest(&dir), changed)
    };
    // On Auto, and moved 40 s in with a Settle of 5 s.
    let auto = r#"{"watch": "", "started_utc": "2026-12-24T12:00:00.000Z", "lift_deg": 52.0,
        "bph": null, "settle_s": 5.0, "first_position": "DU", "position": "CU",
        "notes": [{"audio_s": 40.0, "utc": "", "text": "position CU"}]}"#;
    let (m, changed) = given(auto, &tank);
    assert!(changed);
    assert_eq!(m.watch.as_deref(), Some("Tank"));
    assert_eq!(
        (m.lift, m.lift_known, m.bph),
        (Some(48.0), Some(true), None)
    );
    let at = |m: &timegrapher_core::session::Manifest| -> Vec<_> {
        (m.recordings.iter())
            .map(|e| (e.position.clone(), e.start_s, e.end_s))
            .collect()
    };
    let (du, cu) = (Some("DU".to_string()), Some("CU".to_string()));
    assert_eq!(
        at(&m),
        [(du.clone(), Some(0.0), Some(40.0)), (cu, Some(45.0), None)]
    );
    for e in &m.recordings {
        assert_eq!((e.wind_h, e.settle_s), (Some(5.0), Some(0.0)));
        assert_eq!(e.clock.as_deref(), Some("clock.csv"));
        assert!(e.masked.is_empty());
    }
    // A watch that sets nothing leaves all as recorded, but the take is read
    // with its clock log from now on.
    let set = r#"{"lift_deg": 50.0, "bph": 21600, "calibre": "ETA 2824-2",
        "escapement": "co-axial", "first_position": "DU"}"#;
    let (m, changed) = given(set, &Watch::new("Plain"));
    assert!(changed);
    assert_eq!(m.calibre.as_deref(), Some("ETA 2824-2"));
    assert_eq!((m.lift, m.bph), (Some(50.0), Some(21_600)));
    assert_eq!(m.escapement.map(|e| e.key()), Some("co-axial"));
    assert_eq!(at(&m), [(du, None, None)]);
    // The default lift angle stays an assumed one.
    let bare = r#"{"lift_deg": 52.0, "bph": null, "first_position": ""}"#;
    let (m, _) = given(bare, &Watch::new("Plain"));
    assert_eq!((m.lift, m.lift_known), (Some(52.0), Some(false)));
    assert_eq!(at(&m), [(None, None, None)]);
    assert_eq!(m.recordings[0].masked, [[0.0, 100.0]]);
    // A guided test's so far is not a save; one with no record says nothing.
    let so_far = format!("{}lift = 52.0\n", timegrapher_core::recorder::SO_FAR);
    std::fs::write(dir.join(MANIFEST), so_far).unwrap();
    assert!(never_saved(&dir));
    assert_eq!(file_take_under(&dir, None, &tank, &user), Ok(true));
    assert_eq!(manifest(&dir).lift, Some(48.0));
    std::fs::remove_file(dir.join(MANIFEST)).unwrap();
    std::fs::write(dir.join(RECORD), "{}").unwrap();
    assert_eq!(file_take_under(&dir, None, &tank, &user), Ok(false));
    assert!(!dir.join(MANIFEST).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A lift angle or a calibre picked goes into the file of a take saved, but
/// not of one that names a calibre, nor of a guided test's so far: that says
/// what it was recorded with, and the take gets the watch's settings (#4679).
#[test]
fn a_pick_is_kept_for_a_take_saved_not_for_a_tests_so_far() {
    let dir = scratch("pick-so-far");
    let mut tank = Watch::new("Tank");
    tank.calibre = Some("Own Movement".into());
    let saved = "lift = 52.0\nlift_known = false\n";
    let so_far = format!("{}{saved}", timegrapher_core::recorder::SO_FAR);
    let named = format!("calibre = \"Another\"\n{saved}");
    let lift = "lift = 49.0";
    for (text, cards, want) in [
        (saved, lift, true),
        (&so_far, lift, false),
        (saved, "calibre = \"Another\"", true),
        (&named, lift, false),
    ] {
        std::fs::write(dir.join(MANIFEST), text).unwrap();
        let (cards, user) = (toml::from_str(cards).unwrap(), Default::default());
        let picked = picked_for_added(&dir, &dir, &cards, &tank, &user);
        assert_eq!(picked, want, "{text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The beat rate on the cards is a pick where the take isn't read at it: on
/// a take recorded on Auto, also the one Auto heard, which its file gives
/// (#4692).
#[test]
fn a_rate_is_picked_where_the_take_is_not_read_at_it() {
    let dir = scratch("picked-rate");
    std::fs::write(dir.join(MANIFEST), "bph = 21600\n").unwrap();
    let picked = |cards: &str| picked_rate(&dir, &toml::from_str(cards).unwrap());
    let auto = r#"{"lift_deg": 52.0, "bph": null}"#;
    for (record, same) in [(None, None), (Some(auto), Some(21_600))] {
        if let Some(r) = record {
            std::fs::write(dir.join(RECORD), r).unwrap();
        }
        assert_eq!(picked("bph = 21600"), same, "{record:?}");
        let cards = toml::from_str("bph = 21600").unwrap();
        let (w, user) = (Watch::new("Tank"), Default::default());
        let kept = picked_for_added(&dir, &dir, &cards, &w, &user);
        assert_eq!(kept, same.is_some(), "{record:?}");
        assert_eq!(picked("bph = 18000"), Some(18_000), "{record:?}");
        assert_eq!(picked(""), None, "{record:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
