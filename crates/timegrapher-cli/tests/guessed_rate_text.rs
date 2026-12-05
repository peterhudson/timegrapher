//! `analyze`'s text on Auto where no rate was heard (#2548, Norm 42 and
//! Norm 44): 5 s of quiet hiss, which listening never locks on to, reads
//! "Auto" and counts no beats; a watch heard still reads its rate.
use std::{path::PathBuf, process::Command};
use timegrapher_core::audio::{write_wav, Audio};

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tg(args: &[&std::ffi::OsStr]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn line<'a>(text: &'a str, lead: &str) -> &'a str {
    (text.lines())
        .find(|l| l.starts_with(lead))
        .unwrap_or_else(|| panic!("no {lead:?} line in\n{text}"))
}

/// 1 s of exact zeros, then `hiss_s` of uniform hiss of ±0.001, seeded.
fn hiss(hiss_s: f64) -> Audio {
    let fs = 48_000_usize;
    let mut seed: u64 = 0x2548;
    let mut samples = vec![0.0_f32; fs];
    samples.extend((0..(hiss_s * fs as f64) as usize).map(|_| {
        // xorshift64*
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        let u = (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64;
        (0.001 * (2.0 * u - 1.0)) as f32
    }));
    Audio {
        samples,
        sample_rate: fs as u32,
    }
}

#[test]
fn hiss_reads_auto_and_a_watch_its_rate() {
    let dir = Dir(std::env::temp_dir().join(format!("tg-guessed-rate-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let noise = dir.0.join("hiss.wav");
    write_wav(&noise, &hiss(5.0)).unwrap();
    let text = tg(&["analyze".as_ref(), noise.as_os_str()]);
    assert_eq!(
        line(&text, "Beat rate"),
        "Beat rate    Auto, beats not counted under 10 s of sound"
    );
    assert!(!text.contains("72000"), "{text}");
    let watch = dir.0.join("watch.wav");
    tg(&[
        "synth".as_ref(),
        watch.as_os_str(),
        "--duration=15".as_ref(),
    ]);
    let text = tg(&["analyze".as_ref(), watch.as_os_str()]);
    let beats = line(&text, "Beat rate");
    assert!(beats.starts_with("Beat rate    28800 bph, "), "{beats}");
}
