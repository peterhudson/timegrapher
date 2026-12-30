//! `timegrapher record --power-reserve` on Auto reads its stop at the rate
//! the watch is heard at: a first lock on noise gives way to the watch, so
//! the test isn't ended as stopped while the watch runs (#2496; Norm 37's
//! file A on #2527).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_timegrapher"))
}

fn run(args: &[&str]) -> std::process::Output {
    let out = bin().args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn synth(dir: &Path, name: &str, seconds: &str, bph: &str) -> PathBuf {
    let f = dir.join(name);
    let path = f.to_str().unwrap();
    run(&["synth", path, "--duration", seconds, "--bph", bph]);
    f
}

/// 32 s of 72,000 clicks (Auto's first lock), then 620 s of a 28,800
/// watch: the test runs the whole file and ends with it. Held at the
/// first lock, it ended as stopped 600 s after the clicks. Main only (Norm 263 on #3215).
#[test]
fn a_first_lock_on_noise_does_not_end_the_test_as_stopped_on_main() {
    let d = std::env::temp_dir().join(format!("tg-reserve-rate-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let clicks = synth(&d, "clicks.wav", "32", "72000");
    let watch = synth(&d, "watch.wav", "620", "28800");
    let joined = d.join("joined.flac");
    let (c, w, j) = (
        clicks.to_str().unwrap(),
        watch.to_str().unwrap(),
        joined.to_str().unwrap(),
    );
    run(&["excerpt", c, w, "--out", j]);
    let take = d.join("take");
    let take = take.to_str().unwrap();
    let out = run(&[
        "record",
        take,
        "--position",
        "DU",
        "--file",
        j,
        "--power-reserve",
        "--json",
    ]);
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["power_reserve"]["ending"], "take_ended", "{doc}");
    assert_eq!(doc["check"]["to_s"], 652.0, "{doc}");
    let _ = fs::remove_dir_all(&d);
}

/// `record --power-reserve` on Auto over `parts` (each a synth watch's
/// seconds and beat rate, `None` for silence), joined in a new folder
/// `name`: the session folder and the command's JSON.
fn reserve_run(name: &str, parts: &[(&str, Option<&str>)]) -> (PathBuf, serde_json::Value) {
    let d = std::env::temp_dir().join(format!("tg-reserve-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let files: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(i, &(seconds, bph))| {
            let f = d.join(format!("part{i}.wav"));
            match bph {
                Some(bph) => {
                    synth(&d, &format!("part{i}.wav"), seconds, bph);
                }
                None => silence(&f, seconds.parse().unwrap()),
            }
            f.to_str().unwrap().to_string()
        })
        .collect();
    let joined = d.join("joined.flac");
    let mut args = vec!["excerpt"];
    args.extend(files.iter().map(String::as_str));
    args.extend(["--out", joined.to_str().unwrap()]);
    run(&args);
    let session = d.join("take");
    let out = run(&[
        "record",
        session.to_str().unwrap(),
        "--position",
        "DU",
        "--file",
        joined.to_str().unwrap(),
        "--power-reserve",
        "--json",
    ]);
    (session, serde_json::from_slice(&out.stdout).unwrap())
}

/// `seconds` of digital silence at the synth's 48 kHz, 16-bit mono.
fn silence(f: &Path, seconds: u32) {
    let data = 2 * seconds * 48_000;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&48_000u32.to_le_bytes());
    w.extend_from_slice(&96_000u32.to_le_bytes()); // bytes per second
    w.extend_from_slice(&2u16.to_le_bytes()); // bytes per frame
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    w.resize(44 + data as usize, 0);
    fs::write(f, w).unwrap();
}

/// The run as each surface that publishes it gives it: the command's
/// JSON, the `power-reserve.json` it wrote, and `session` on the folder
/// (its JSON and its text line). Each must be the one run.
fn published(session: &Path, doc: &serde_json::Value) -> serde_json::Value {
    let r = &doc["power_reserve"];
    let written: serde_json::Value =
        serde_json::from_slice(&fs::read(session.join("power-reserve.json")).unwrap()).unwrap();
    assert_eq!(&written, r, "power-reserve.json differs from record --json");
    let dir = session.to_str().unwrap();
    let card: serde_json::Value =
        serde_json::from_slice(&run(&["session", dir, "--json"]).stdout).unwrap();
    assert_eq!(&card["power_reserve"], r, "session --json differs");
    let text = String::from_utf8(run(&["session", dir]).stdout).unwrap();
    let line = format!(
        "Power reserve {}",
        timegrapher_core::power_reserve::run_text(r["run_s"].as_f64().unwrap())
    );
    assert!(text.contains(&line), "session says no {line:?}:\n{text}");
    r.clone()
}

/// #2543 (Norm 41's ruling; Norm 37's file A from #2527): 32 s of 72,000
/// clicks, then 700 s of a 28,800 watch. The take on its own reads the
/// whole file at 72,000, where the watch's beats leave a short run with
/// pauses (686.18 s with 9 pauses before the fix); the test's figures are
/// read at the test's rate, 28,800, as the live check and the app read
/// them: the whole run to the file's last tick, with no pauses.
#[test]
fn a_tests_run_is_read_at_the_tests_rate() {
    let (session, doc) = reserve_run("file-a", &[("32", Some("72000")), ("700", Some("28800"))]);
    let r = published(&session, &doc);
    assert_eq!(r["ending"], "take_ended", "{r}");
    assert_eq!(r["pauses"], serde_json::json!([]), "{r}");
    let last = r["last_beat_s"].as_f64().unwrap();
    // The file's last tick: 732 s less a beat's 0.125 s or less.
    assert!((731.875..732.0).contains(&last), "last beat {last}");
    let hours = r["hours"].as_array().unwrap();
    assert_eq!(hours.len(), 1, "{r}");
    assert_eq!(hours[0]["bph"], 28_800, "{r}");
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// #2543's file C: 100 s of a 28,800 watch, then 700 s of silence, a
/// real stop. The take and the test read it at the one rate, so it is
/// written as it was before the fix: stopped, the last beat the watch's
/// last tick (99.92 s at #2542's head). Main only (Norm 263 on #3215).
#[test]
fn a_real_stop_read_at_the_tests_rate_stays_as_it_was_on_main() {
    let (session, doc) = reserve_run("file-c", &[("100", Some("28800")), ("700", None)]);
    let r = published(&session, &doc);
    assert_eq!(r["ending"], "stopped", "{r}");
    let last = r["last_beat_s"].as_f64().unwrap();
    assert!((last - 99.92).abs() < 0.005, "last beat {last}");
    assert_eq!(r["pauses"], serde_json::json!([]), "{r}");
    let _ = fs::remove_dir_all(session.parent().unwrap());
}

/// `seconds` of quiet room noise at the synth's rate, the same each run.
fn room(f: &Path, seconds: u32) {
    silence(f, seconds);
    let mut w = fs::read(f).unwrap();
    let mut x = 1_u32;
    for s in w[44..].chunks_exact_mut(2) {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let v = (x >> 24) as i16 - 128;
        s.copy_from_slice(&v.to_le_bytes());
    }
    fs::write(f, w).unwrap();
}

/// `record --power-reserve` over the file `f`, with `more`: its session
/// folder, the command's JSON and its text report from a run of its own.
fn reserve_of(f: &Path, more: &[&str]) -> (PathBuf, serde_json::Value, String) {
    let d = f.parent().unwrap();
    let record = |to: &Path, how: &[&str]| {
        let to = to.to_str().unwrap();
        let f = f.to_str().unwrap();
        let args = [
            &["record", to, "--position", "DU", "--file", f][..],
            &["--power-reserve"],
            more,
            how,
        ];
        run(&args.concat()).stdout
    };
    let session = d.join("json");
    let doc = serde_json::from_slice(&record(&session, &["--json"])).unwrap();
    let text = String::from_utf8(record(&d.join("text"), &[])).unwrap();
    (session, doc, text)
}

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-reserve-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// The recording on #4513: 120 s of a watch, then 550 s of a quiet room,
/// under the ten minutes of a stop. Nobody stopped it and the watch wasn't
/// heard at its end, so it says neither.
#[test]
fn a_run_that_ends_in_silence_says_so() {
    let d = folder("late");
    let watch = synth(&d, "watch.wav", "120", "28800");
    let quiet = d.join("room.wav");
    room(&quiet, 550);
    let joined = d.join("joined.flac");
    let [w, q, j] = [&watch, &quiet, &joined].map(|p| p.to_str().unwrap());
    run(&["excerpt", w, q, "--out", j]);
    let (session, doc, text) = reserve_of(&joined, &[]);
    let r = published(&session, &doc);
    assert_eq!(r["ending"], "take_ended", "{r}");
    let said = "The take ended, with no beat heard for the last 9 min 10 s.";
    assert!(text.contains(said), "{text}");
    let read = run(&["session", session.to_str().unwrap()]).stdout;
    let read = String::from_utf8(read).unwrap();
    assert!(read.contains(said), "{read}");
    let _ = fs::remove_dir_all(&d);
}

/// #4512: sound that can't be read as a watch's is no run: noise, on Auto
/// and at a rate given, a watch at another rate than the one given, and 7 s
/// of one. The report says so, and not that no watch was heard, which the
/// last two would contradict (Walter 305 on #4549). The take is kept and
/// listed.
#[test]
fn sound_that_reads_as_no_watch_gives_no_run_and_keeps_its_take() {
    let given = &["--bph", "28800"][..];
    for (name, watch, rate) in [
        ("noise-auto", None, &[][..]),
        ("noise-given", None, given),
        ("other-rate", Some(("60", "21600")), given),
        ("short", Some(("7", "28800")), given),
    ] {
        let d = folder(name);
        let sound = d.join("sound.wav");
        match watch {
            Some((seconds, bph)) => drop(synth(&d, "sound.wav", seconds, bph)),
            None => room(&sound, 60),
        }
        let (session, doc, text) = reserve_of(&sound, rate);
        let held = doc.as_object().unwrap().get("power_reserve");
        assert_eq!(held, Some(&serde_json::Value::Null), "{doc}");
        assert!(!session.join("power-reserve.json").exists());
        let listed = fs::read_to_string(session.join("session.toml")).unwrap();
        assert_eq!(listed.matches("[[recording]]").count(), 1, "{listed}");
        let said = "\nNo power reserve run: the sound couldn't be read as a watch's.\n";
        assert!(text.contains(said), "{text}");
        let dir = session.to_str().unwrap();
        let card: serde_json::Value =
            serde_json::from_slice(&run(&["session", dir, "--json"]).stdout).unwrap();
        assert!(card["power_reserve"].is_null(), "{card}");
        let _ = fs::remove_dir_all(&d);
    }
}

/// Noise over a running watch, then over its stop, loud enough to be taken
/// for beats in part: `record` reads the run from the sound it saved, with
/// what listening told of the noise. It ends at the watch's own last beat
/// (#4776), says that noise may have hidden it, and tells no stop on the way
/// (#4777).
#[test]
fn a_run_under_noise_is_read_as_listening_told_it() {
    use timegrapher_core::synth::{generate, noise_rms, Rng, SynthConfig, SCALE};
    let cfg = SynthConfig {
        duration_s: 300.0,
        snr_db: 40.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 270.0, |_| 0.0);
    let peak = audio.samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let floor = noise_rms(40.0) * SCALE;
    let mut rng = Rng::new(21);
    let quiet = (0..710 * 48_000).map(|_| (floor * rng.normal()) as f32);
    audio.samples.extend(quiet);
    for (from, to, level) in [(100, 170, 0.9), (290, 400, 0.4)] {
        for v in &mut audio.samples[from * 48_000..to * 48_000] {
            *v += level * peak * rng.normal() as f32;
        }
    }
    let d = folder("under-noise");
    let f = d.join("noise.wav");
    timegrapher_core::audio::write_wav(&f, &audio).unwrap();
    let take = d.join("take");
    let [f, t] = [&f, &take].map(|p| p.to_str().unwrap());
    let place = ["record", t, "--position", "DU", "--file", f];
    let how = ["--bph", "28800", "--power-reserve", "--json"];
    let out = run(&[&place[..], &how].concat()).stdout;
    let doc: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let r = &doc["power_reserve"];
    assert_eq!(r["ending"], "stopped_under_noise", "{r}");
    let (last, noise) = (r["last_beat_s"].as_f64(), r["noise_s"].as_f64());
    assert!((285.0..301.0).contains(&last.unwrap()), "{r}");
    assert!((100.0..120.0).contains(&noise.unwrap()), "{r}");
    assert_eq!(r["pauses"], serde_json::json!([]), "{r}");
    let kept = timegrapher_core::power_reserve::read_in(&take).unwrap();
    assert_eq!(&serde_json::to_value(kept).unwrap(), r);
    let _ = fs::remove_dir_all(d);
}
