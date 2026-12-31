//! `clock from-log` fits a take's clock log with the breaks its
//! `session.json` lists, so sound the take lost is not stored as an error
//! of the sound card (#3405).
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Command, Output};

struct Take(PathBuf);
impl Take {
    /// A folder with a 200 s recording's clock log on a perfect clock that
    /// lost 10 ms of sound at 95 s: 20 entries, each up to 2 ms late. The
    /// files `segments` hold a second of silence, as only their sample
    /// rate is read.
    fn new(name: &str, segments: &[&str]) -> Self {
        let dir = std::env::temp_dir().join(format!("tg-from-log-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut log = String::from("audio_s,unix_s\n");
        for i in 0..20 {
            let audio = i as f64 * 10.0;
            let lost = if audio > 95.0 { 0.01 } else { 0.0 };
            let late = 0.002 * (i * 7 % 20) as f64 / 20.0;
            log += &format!("{audio},{:.6}\n", 1.79e9 + audio + lost + late);
        }
        std::fs::write(dir.join("clock.csv"), log).unwrap();
        for s in segments {
            std::fs::write(dir.join(s), silence()).unwrap();
        }
        Take(dir)
    }
    fn session(&self, json: Value) {
        std::fs::write(self.0.join("session.json"), json.to_string()).unwrap();
    }
    fn measured_from(&self, recording: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .env("TIMEGRAPHER_CONFIG_DIR", self.0.join("config"))
            .args(["clock", "from-log"])
            .args([self.0.join("clock.csv"), self.0.join(recording)])
            .args(["--device", "X", "--save", "--json"])
            .output()
            .unwrap()
    }
    fn stored_ppm(&self) -> f64 {
        let text = std::fs::read_to_string(self.0.join("config/clocks.json")).unwrap();
        let store: Value = serde_json::from_str(&text).unwrap();
        store["devices"][0]["ppm"].as_f64().unwrap()
    }
}
impl Drop for Take {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A second of 16-bit mono silence at 8 kHz, as a WAV file.
fn silence() -> Vec<u8> {
    let (rate, data) = (8000u32, vec![0u8; 16000]);
    let mut w = b"RIFF".to_vec();
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]);
    w.extend(rate.to_le_bytes());
    w.extend((rate * 2).to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    w
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn sound_a_take_lost_is_not_stored_as_a_clock_error() {
    let lost = json!([{ "audio_s": 95.0, "gap_s": 0.01 }]);
    // One file, and a take of two with either of them given: the log and
    // the list run over the whole take. A WAV listed is the FLAC it was
    // kept as.
    for (name, files, given) in [
        ("one", vec!["a.wav"], "a.wav"),
        ("first", vec!["a.wav", "b.wav"], "a.wav"),
        ("second", vec!["a.wav", "b.wav"], "b.wav"),
        ("kept", vec!["a.wav", "b.wav"], "a.flac"),
    ] {
        let t = Take::new(name, &files);
        if given.ends_with(".flac") {
            for f in &files {
                let wav = t.0.join(f);
                timegrapher_core::flac::encode_wav(&wav, &wav.with_extension("flac")).unwrap();
                std::fs::remove_file(&wav).unwrap();
            }
        }
        t.session(json!({ "segments": files, "breaks": lost }));
        let out = t.measured_from(given);
        assert!(out.status.success(), "{name}: {}", stderr(&out));
        assert!(t.stored_ppm().abs() < 5.0, "{name}: {}", t.stored_ppm());
    }
    // With no session.json there is only the log to go on.
    let t = Take::new("plain", &["a.wav"]);
    assert!(t.measured_from("a.wav").status.success());
    assert!(t.stored_ppm() < -50.0, "{}", t.stored_ppm());
}

#[test]
fn a_take_whose_breaks_are_unknown_stores_nothing() {
    let t = Take::new("unknown", &["a.wav", "other.wav"]);
    let refused = |given: &str, why: &str| {
        let out = t.measured_from(given);
        assert!(!out.status.success(), "{why}");
        assert!(stderr(&out).contains(why), "{}", stderr(&out));
        assert!(!t.0.join("config/clocks.json").exists(), "{why}");
    };
    std::fs::write(t.0.join("session.json"), "{").unwrap();
    refused("a.wav", "could not be read");
    t.session(json!({ "segments": ["a.wav"], "breaks": [{ "gap_s": 0.01 }] }));
    refused("a.wav", "give no place or gap");
    t.session(json!({ "segments": ["a.wav"], "breaks": [] }));
    refused("other.wav", "not the whole of the take");
}

/// A log whose sound came at the computer's pace, with one block that waited
/// or none, only bounds the microphone's clock: it is told, and not stored,
/// though it is sure to 17 ppm (#4769). Two in one stretch measure it.
#[test]
fn a_clock_only_bounded_is_not_stored() {
    let short = "10 min was too short to show how fast the microphone's clock runs; measure it \
                 for 70 min or more, without a break";
    // Told to measure for 70 minutes, nobody who did is told so again.
    let long = "120 min shows only that the microphone's clock runs between -1.5 and 1.5 ppm \
                fast; only a longer time without a break can show more";
    let just = "70 min shows only that the microphone's clock runs between -2.6 and 2.6 ppm fast";
    for (minutes, steps, refused) in [
        (10, &[][..], Some(short)),
        (10, &[300.0], Some(short)),
        (10, &[100.0, 500.0], None),
        (70, &[], Some(just)),
        (120, &[], Some(long)),
    ] {
        let stored = refused.is_none();
        let t = Take::new(&format!("paced-{minutes}-{}", steps.len()), &["a.wav"]);
        let mut log = String::from("unix_s,frames\n# waited,80,0\n");
        // The last entry comes 10 s before the end, as a run's own can.
        for i in 0..minutes * 6 {
            let audio = i as f64 * 10.0;
            for s in steps.iter().filter(|&&s| s == audio) {
                log += &format!("# waited,80,{}\n", s * 8000.0);
            }
            let ahead = 0.01 * steps.iter().filter(|&&s| s <= audio).count() as f64;
            log += &format!("{:.6},{}\n", 1.79e9 + audio - ahead, audio * 8000.0);
        }
        std::fs::write(t.0.join("clock.csv"), log).unwrap();
        t.session(json!({ "segments": ["a.wav"], "breaks": [] }));
        let out = t.measured_from("a.wav");
        assert_eq!(out.status.success(), stored, "{steps:?}: {}", stderr(&out));
        assert_eq!(t.0.join("config/clocks.json").exists(), stored, "{steps:?}");
        assert!(
            refused.is_none_or(|why| stderr(&out).contains(why)),
            "{}",
            stderr(&out)
        );
    }
}
