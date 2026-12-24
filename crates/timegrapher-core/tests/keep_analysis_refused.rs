//! Keep Analysis Only never lets the sound go of a take nothing could open
//! afterwards (#3934): a session file no reader accepts is refused before
//! anything is written, and what was written is opened before it can take
//! the take's place.

use std::path::{Path, PathBuf};
use timegrapher_core::analysis_take::{kept_beside, plan_keep, write_kept};
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::MANIFEST;

/// A take of 12 s in a folder of its own, its session file `toml`.
fn take(name: &str, toml: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("otg-keep-refused-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("take");
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = SynthConfig {
        duration_s: 12.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    dir
}

/// Every file and folder beside and in the take, each file with its bytes.
fn all_of(take: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
                out.push((p, None));
            } else {
                out.push((p.clone(), Some(std::fs::read(&p).unwrap())));
            }
        }
    }
    let mut out = Vec::new();
    walk(take.parent().unwrap(), &mut out);
    out.sort();
    out
}

const WHOLE: &str = "[[recording]]\nfile = '.'\nposition = 'DU'\n";

/// Each value a session file's readers refuse, just past each end of its
/// range, is refused and named, the take left as it was; the ends
/// themselves are accepted.
#[test]
fn a_value_no_reader_accepts_is_refused_before_anything_is_written() {
    let user = Default::default();
    let bad = [
        ("lift", "9.9"),
        ("lift", "90.1"),
        ("bph", "11999"),
        ("bph", "72001"),
        ("escape_teeth", "0"),
        ("card_ppm_fast", "1000000.0"),
    ];
    for (key, value) in bad {
        let dir = take("bad", &format!("{key} = {value}\n\n{WHOLE}"));
        let before = all_of(&dir);
        let e = plan_keep(&dir, &user).expect_err(value);
        let named = e.contains(&format!("{key}: ")) && e.contains(", not ");
        let found = value.trim_end_matches(".0");
        assert!(named && e.ends_with(found), "{key} = {value}: {e}");
        assert_eq!(all_of(&dir), before, "{key} = {value}");
    }
    let ends = [
        ("lift", "10.0"),
        ("lift", "90.0"),
        ("bph", "12000"),
        ("bph", "72000"),
        ("escape_teeth", "1"),
        ("card_ppm_fast", "999999.0"),
    ];
    for (key, value) in ends {
        let dir = take("ends", &format!("{key} = {value}\n\n{WHOLE}"));
        let plan = plan_keep(&dir, &user);
        assert!(plan.is_ok(), "{key} = {value}: {:?}", plan.err());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// A take whose values are all accepted but which still can't be opened,
/// here with a clock log named that isn't there: the analysis written is
/// taken away again and the take is as it was.
#[test]
fn an_analysis_that_cant_be_opened_never_takes_the_takes_place() {
    let dir = take("clock", &format!("{WHOLE}clock = 'gone.tsv'\n"));
    let before = all_of(&dir);
    let plan = plan_keep(&dir, &Default::default()).unwrap();
    let e = write_kept(&dir, &plan, serde_json::Value::Null, |_| {}).expect_err("refused");
    assert!(
        e.starts_with("its analysis alone couldn't be opened: "),
        "{e}"
    );
    assert!(e.contains("gone.tsv"), "{e}");
    assert!(!kept_beside(&dir).exists());
    assert_eq!(all_of(&dir), before);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
