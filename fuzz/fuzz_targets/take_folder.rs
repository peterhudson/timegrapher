//! A whole take's folder: its session.toml, session.json and clock log are
//! the input, its sound two short files that stay the same. Read as the
//! app, the CLI and the Library read a take.
#![no_main]
use libfuzzer_sys::fuzz_target;
use std::path::PathBuf;
use std::sync::OnceLock;
use timegrapher_core::session::Manifest;
use timegrapher_core::take::{self, EntrySettings};
use timegrapher_core::{breaks, library, take_context, take_note};
#[path = "common.rs"]
mod common;

/// The folder, its two sound files written once.
fn folder() -> &'static PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let dir = common::scratch("take_folder");
        std::env::set_var("HOME", &dir);
        std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        let p = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/timegrapher-core/tests/fixtures/aquanaut324_DU_1s.flac"
        );
        let a = timegrapher_core::audio::load(std::path::Path::new(p)).unwrap();
        // Every sixth sample: 8 kHz of a 48 kHz second.
        let one: Vec<f32> = a.samples.chunks(6).map(|c| c[0]).collect();
        for (n, s) in [("audio-001.wav", 14), ("audio-002.wav", 11)] {
            let x = one.iter().copied().cycle().take(8000 * s).collect();
            let a = timegrapher_core::audio::Audio {
                samples: x,
                sample_rate: 8000,
            };
            timegrapher_core::audio::write_wav(&dir.join(n), &a).unwrap();
        }
        dir
    })
}

fuzz_target!(|data: &[u8]| {
    let dir = folder();
    let p = common::parts(data);
    let part = |i: usize| p.get(i).copied().unwrap_or_default();
    std::fs::write(dir.join(take::MANIFEST), part(0)).unwrap();
    std::fs::write(dir.join(take::RECORD), part(1)).unwrap();
    std::fs::write(dir.join("clock.csv"), part(2)).unwrap();
    let _ = std::fs::remove_file(dir.join("reading.json"));
    let _ = (
        breaks::whole_take(&dir.join("audio-002.wav")),
        take_note::read_take_notes(dir),
    );
    let _ = library::read_clock(dir);
    let _ = library::kept_reading(dir);
    let Some(m) = manifest(part(0)) else { return };
    if m.validate_analysis_inputs().is_err() || m.recordings.len() > 6 {
        return;
    }
    // Only sound in this folder is read.
    if m.recordings
        .iter()
        .any(|e| e.file.contains("..") || e.file.starts_with('/'))
    {
        return;
    }
    let s = EntrySettings {
        stream: take::stream_settings(&m, None, take::Given::default()),
        card_clock: false,
        settle_s: None,
    };
    let mut all: Vec<_> = m.recordings.iter().take(2).cloned().collect();
    all.extend(take::whole_take(&m).ok());
    for e in &all {
        if let Ok(r) = take::measure_entry(dir, &m, e, &s, take::usb, |_| Ok(None)) {
            let q = &r.measurement;
            assert!(
                q.rate_s_per_day.is_none_or(f64::is_finite),
                "rate {:?}",
                q.rate_s_per_day
            );
            assert!(
                r.breaks
                    .iter()
                    .all(|b| b.audio_s.is_finite() && b.gap_s.is_finite()),
                "break {:?}",
                r.breaks
            );
            serde_json::to_string(q).unwrap();
        }
    }
    if data.len() % 4 != 0 {
        return;
    }
    if let Ok((ctx, _)) = take_context::TakeContext::open(
        dir,
        &m,
        s,
        take_context::Masks::Cut,
        take::usb,
        |_| Ok(None),
        |_, _| {},
    ) {
        let _ = (ctx.positions(&m), ctx.reading_breaks(&m));
    }
    let _ = library::reading(dir);
});

fn manifest(b: &[u8]) -> Option<Manifest> {
    toml::from_str(std::str::from_utf8(b).ok()?).ok()
}
