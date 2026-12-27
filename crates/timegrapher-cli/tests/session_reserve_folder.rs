//! `session` of loose files reads a Power Reserve sidecar from the folder
//! the files share, never from the folder it is run in (#1879). A broken
//! `power-reserve.json` shows which one is read: reading it is an error.
//! And the run it reads from a long take kept in one folder (#4379).
use std::{path::PathBuf, process::Command};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tg(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn loose_files_read_their_own_folders_reserve_not_the_working_folders() {
    let root = Dir(std::env::temp_dir().join(format!("tg-reserve-cwd-{}", std::process::id())));
    let (a, b) = (root.0.join("watchA"), root.0.join("watchB"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    for name in ["DU.wav", "DD.wav"] {
        let made = tg(&b, &["synth", name, "--duration=40", "--rate=4"]);
        assert!(made.status.success(), "{made:?}");
    }
    std::fs::write(a.join("power-reserve.json"), "not watch B's").unwrap();
    let session = |out: &str| {
        tg(
            &a,
            &[
                "session",
                "../watchB/DU.wav",
                "../watchB/DD.wav",
                "--out",
                out,
            ],
        )
    };
    let run = session("../out1");
    assert!(
        run.status.success(),
        "watch A's reserve was read for watch B: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    std::fs::write(b.join("power-reserve.json"), "watch B's own").unwrap();
    let run = session("../out2");
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(
        !run.status.success() && err.contains("watchB"),
        "watch B's reserve unread: {err}"
    );
}

/// A silence with a settling over it is a pause of a long take's run still,
/// and good beats masked by hand are none (#4379), in a take of one entry
/// and in one of two, which `session` reads by two paths.
#[test]
fn a_long_takes_settling_is_no_mask_of_its_run() {
    use timegrapher_core::{analysis_take, beats::Beat, stream};
    let dir = Dir(std::env::temp_dir().join(format!("tg-long-settling-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    // Six hours and ten minutes kept as beats alone, none from 20 to 60 s.
    let (bph, end_s) = (18_000, 22_200.0);
    let log = stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: end_s,
        bph,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..(end_s * 5.0) as i64)
            .map(|index| Beat {
                index,
                time: index as f64 * 0.2,
                quality: 1.0,
            })
            .filter(|b| !(20.1..59.9).contains(&b.time))
            .collect(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let kept = analysis_take::from_log(log, &Default::default(), 2, "test".into());
    analysis_take::write(&dir.0, &kept).unwrap();
    let entry = |more: &str| format!("[[recording]]\nfile = \".\"\nposition = \"DU\"\n{more}");
    let settling = "settle_s = 90.0\nmasked = [[5000.0, 5060.0]]\n";
    let one = entry(settling);
    let two = entry(&format!("{settling}end_s = 10000.0\n"))
        + &entry("start_s = 10000.0\nsettle_s = 0.0\n");
    for (entries, toml) in [(1, one), (2, two)] {
        std::fs::write(
            dir.0.join("session.toml"),
            format!("bph = {bph}\nlift = 52\naudio = false\n{toml}"),
        )
        .unwrap();
        let out = tg(&dir.0, &["session", ".", "--json"]);
        assert!(out.status.success(), "{out:?}");
        let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(doc["readings"].as_array().unwrap().len(), entries);
        let pauses = doc["power_reserve"]["pauses"].as_array().expect("a run");
        assert_eq!(pauses.len(), 1, "{entries}: {pauses:?}");
        let at = |of: &str| pauses[0][of].as_f64().unwrap();
        assert!((at("from_s") - 20.0).abs() < 0.3, "{pauses:?}");
        assert!((at("to_s") - 60.0).abs() < 0.3, "{pauses:?}");
    }
}

/// A Power Reserve Test's run is in the HTML report, and in a CSV of its
/// own with its hours, as in the text and the JSON; one begun a day after
/// winding is no power reserve on any of them, filed into a library or
/// not (#4516).
#[test]
fn a_run_is_in_every_report_and_says_the_wind_it_began_at() {
    let root = Dir(std::env::temp_dir().join(format!("tg-reserve-out-{}", std::process::id())));
    std::fs::create_dir_all(&root.0).unwrap();
    let made = tg(&root.0, &["synth", "a.wav", "--duration=60", "--rate=4"]);
    assert!(made.status.success(), "{made:?}");
    let text = |o: &std::process::Output| {
        assert!(o.status.success(), "{o:?}");
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let common = ["--position=DU", "--power-reserve", "--file=a.wav"];
    let mut lib = timegrapher_core::library::Library::create(&root.0.join("lib")).unwrap();
    let watch = lib
        .add(&timegrapher_core::library::Watch::new("YM42"))
        .unwrap();
    drop(lib);
    let filed = ["record", "--watch=YM42", "--library=lib", "--wind-h=24"];
    text(&tg(&root.0, &[&filed[..], &common[..]].concat()));
    let takes = std::fs::read_dir(watch.join(timegrapher_core::library::TAKES)).unwrap();
    let take = takes.map(|e| e.unwrap().path()).next().unwrap();
    for (folder, wind, label, run) in [
        ("full", "0", "Power reserve", "Power reserve 59 s in DU. "),
        (
            "late",
            "24",
            "Ran from 24 h after winding",
            "Ran 59 s in DU, from 24 h after winding. ",
        ),
        (
            take.to_str().unwrap(),
            "",
            "Ran from 24 h after winding",
            "Ran 59 s in DU, from 24 h after winding. ",
        ),
    ] {
        if !wind.is_empty() {
            let wind = format!("--wind-h={wind}");
            let said = text(&tg(
                &root.0,
                &[&["record", folder, &wind][..], &common[..]].concat(),
            ));
            assert_eq!(
                said.contains("Power reserve"),
                wind.ends_with("=0"),
                "{said}"
            );
        }
        let said = text(&tg(&root.0, &["session", folder]));
        assert!(said.contains(run), "{said}");
        let out = root.0.join(folder).join("session_report");
        let file = |n: &str| std::fs::read_to_string(out.join(n)).unwrap();
        let html = file("report.html");
        assert!(html.contains(&format!("<p>{run}")), "{html}");
        assert!(!html.contains("Multi-position"), "one position");
        let csv = file("power-reserve-report.csv");
        assert!(csv.contains(&format!("\n{label},59 s\n")), "{csv}");
        // Its one hour, a row under the hours' heading.
        assert!(csv.contains("\nHour,"), "{csv}");
        assert!(csv.lines().last().unwrap().starts_with("0,"), "{csv}");
        let doc: serde_json::Value = serde_json::from_str(&file("summary.json")).unwrap();
        let listed = doc["csv_reports"].as_array().unwrap();
        assert!(listed
            .iter()
            .any(|r| r["file"] == "power-reserve-report.csv"));
    }
    // The wind set since is the one it says, and with its run gone the
    // old CSV goes too.
    let late = root.0.join("late");
    let set = timegrapher_core::full_wind::set_take_wind_h(&late, Some(0.0));
    set.unwrap();
    let said = text(&tg(&root.0, &["session", "late"]));
    assert!(said.contains("Power reserve 59 s in DU. "), "{said}");
    std::fs::remove_file(late.join("power-reserve.json")).unwrap();
    text(&tg(&root.0, &["session", "late"]));
    assert!(!late
        .join("session_report/power-reserve-report.csv")
        .exists());
}
