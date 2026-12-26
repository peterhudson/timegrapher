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
