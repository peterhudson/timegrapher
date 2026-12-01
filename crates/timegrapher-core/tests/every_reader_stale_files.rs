//! One input, every reader (#2429, fixture 5): a take whose sound changes
//! under a reader that keeps what it read. Its two sound files swap names,
//! and then one is written over with other sound of the same size and the
//! same modified time. Every reader of the take must give the reading of
//! the sound it now holds, never the one it kept:
//!
//! - the Watches reading, kept between reads ([`library::reading`], as
//!   `watches show` and the app's Watches list read it, #2409, #2410);
//! - the take opened with the beats kept between opens (the app's open,
//!   [`beat_cache`] on, #1326);
//! - the take read afresh, as `session` reads it.
//!
//! One test, because it sets `TIMEGRAPHER_CONFIG_DIR` (where readings are
//! kept) and the beat copies' folder for the whole process.

use std::fs;
use std::path::Path;
use std::time::SystemTime;
use timegrapher_core::{audio, beat_cache, library, session::Manifest, synth, take};

/// The readers that still keep a stale reading, at the step named, each
/// with the issue that fixes it. The test requires each still to differ,
/// so the list only shrinks.
const KNOWN: &[(&str, u32)] = &[
    ("an equal-size edit at the same time: Watches reading", 2742),
    ("the named file written over: Watches reading", 2742),
];

/// 45 s of a watch `rate` s/d fast at 28,800 bph: the same size for every
/// rate. Dated 10 minutes back, so the beat copies keep one of it: they
/// keep none of a file changed in the last 2 minutes, as it may still be
/// recording.
fn wav(p: &Path, rate: f64) {
    let cfg = synth::SynthConfig {
        duration_s: 45.0,
        rate_s_per_day: rate,
        ..Default::default()
    };
    audio::write_wav(p, &synth::generate(&cfg, |_| 270.0, |_| 0.0)).unwrap();
    touch(p, SystemTime::now() - std::time::Duration::from_secs(600));
}

/// The take's session file, naming `file` as its one recording.
fn manifest(dir: &Path, file: &str) {
    fs::write(
        dir.join(take::MANIFEST),
        format!(
            "bph = 28800\nlift = 52\nsettle_s = 0\n\n[[recording]]\nfile = \"{file}\"\n\
             position = \"DU\"\n"
        ),
    )
    .unwrap();
}

/// The rate of `dir`'s recording as `measure_entry` reads it: with the
/// beat copies in `copies` (the app's open), or none (`session`'s read).
fn measured(dir: &Path, copies: Option<&Path>) -> f64 {
    beat_cache::set_dir(copies.map(Path::to_path_buf));
    let text = fs::read_to_string(dir.join(take::MANIFEST)).unwrap();
    let m: Manifest = toml::from_str(&text).unwrap();
    let settings = take::EntrySettings {
        stream: take::stream_settings(&m, None, take::Given::default()),
        card_clock: false,
        settle_s: None,
    };
    let rate = take::measure_entry(
        dir,
        &m,
        &m.recordings[0],
        &settings,
        |_| Ok(None),
        |_| Ok(None),
    )
    .unwrap()
    .measurement
    .rate_s_per_day
    .unwrap();
    beat_cache::set_dir(None);
    rate
}

/// Each reader's rate for the take in `dir`, named.
fn every_reader(dir: &Path, copies: &Path) -> Vec<(&'static str, f64)> {
    vec![
        (
            "Watches reading",
            library::reading(dir).unwrap().rate_s_per_day.unwrap(),
        ),
        ("opened, beats kept", measured(dir, Some(copies))),
        ("read afresh", measured(dir, None)),
    ]
}

/// Each reader that does not give `want` s/d (to the synthetic watch's
/// 1 s/d) at the step `when`, as "when: reader", into `differ`.
fn all_read(dir: &Path, copies: &Path, want: f64, when: &str, differ: &mut Vec<String>) {
    for (reader, rate) in every_reader(dir, copies) {
        if (rate - want).abs() >= 1.0 {
            eprintln!("{when}: {reader} reads {rate:.2} s/d, the sound now holds {want} s/d");
            differ.push(format!("{when}: {reader}"));
        }
    }
}

/// Sets `p`'s modified time to `when`.
fn touch(p: &Path, when: SystemTime) {
    fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

#[test]
fn every_reader_follows_sound_changed_under_it() {
    let root = std::env::temp_dir().join(format!("otg-stale-files-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (dir, copies) = (root.join("take"), root.join("copies"));
    fs::create_dir_all(root.join("config")).unwrap();
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&copies).unwrap();
    std::env::set_var("TIMEGRAPHER_CONFIG_DIR", root.join("config"));
    let (one, two) = (dir.join("one.wav"), dir.join("two.wav"));
    wav(&one, 5.0);
    wav(&two, 35.0);
    assert_eq!(
        fs::metadata(&one).unwrap().len(),
        fs::metadata(&two).unwrap().len()
    );
    manifest(&dir, "one.wav");
    let mut differ = Vec::new();
    // Read twice, so each reader that keeps a copy has kept one.
    all_read(&dir, &copies, 5.0, "first read", &mut differ);
    all_read(&dir, &copies, 5.0, "read again", &mut differ);
    assert!(library::kept_reading(&dir).is_some(), "a reading is kept");
    assert!(
        fs::read_dir(&copies).unwrap().next().is_some(),
        "the opened take kept a copy of its beats"
    );

    // The two files swap names: one.wav now holds the 35 s/d sound.
    let swap = dir.join("swap.tmp");
    fs::rename(&one, &swap).unwrap();
    fs::rename(&two, &one).unwrap();
    fs::rename(&swap, &two).unwrap();
    all_read(&dir, &copies, 35.0, "files swapped", &mut differ);

    // one.wav written over with a −10 s/d sound: same size, same modified
    // time, same name.
    let when = fs::metadata(&one).unwrap().modified().unwrap();
    wav(&one, -10.0);
    touch(&one, when);
    all_read(
        &dir,
        &copies,
        -10.0,
        "an equal-size edit at the same time",
        &mut differ,
    );

    // The session file names the other file (two.wav, 5 s/d, where
    // one.wav holds −10): same size, same modified time.
    let when = fs::metadata(dir.join(take::MANIFEST))
        .unwrap()
        .modified()
        .unwrap();
    manifest(&dir, "two.wav");
    touch(&dir.join(take::MANIFEST), when);
    all_read(
        &dir,
        &copies,
        5.0,
        "the session file names the other file",
        &mut differ,
    );
    // two.wav, now named, written over with the 35 s/d sound at its own
    // size and modified time.
    let when = fs::metadata(&two).unwrap().modified().unwrap();
    wav(&two, 35.0);
    touch(&two, when);
    all_read(
        &dir,
        &copies,
        35.0,
        "the named file written over",
        &mut differ,
    );

    let _ = fs::remove_dir_all(&root);
    let unlisted: Vec<&String> = (differ.iter())
        .filter(|d| !KNOWN.iter().any(|(k, _)| k == d))
        .collect();
    assert!(
        unlisted.is_empty(),
        "these readers kept a stale reading: {unlisted:?}"
    );
    let fixed: Vec<String> = (KNOWN.iter())
        .filter(|(k, _)| !differ.iter().any(|d| d == k))
        .map(|(k, n)| format!("{k} (#{n})"))
        .collect();
    assert!(
        fixed.is_empty(),
        "these now follow the sound: remove them from KNOWN: {fixed:?}"
    );
}
