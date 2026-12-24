//! A sound file, WAV (a take's own and any other) or FLAC by the first byte,
//! loaded whole, then searched for the USB line.
#![no_main]
use libfuzzer_sys::fuzz_target;
#[path = "common.rs"]
mod common;
fuzz_target!(|d: &[u8]| {
    let Some((k, r)) = d.split_first() else {
        return;
    };
    let name = ["audio-001.wav", "x.wav", "x.flac"][usize::from(k % 3)];
    let p = common::scratch("audio_file").join(name);
    std::fs::write(&p, r).unwrap();
    if let Ok(a) = timegrapher_core::audio::load(&p) {
        if a.sample_rate >= 8000 && a.samples.len() < 200_000 {
            let _ = timegrapher_core::usbclock::measure(&a.samples, a.sample_rate);
        }
    }
    std::fs::remove_file(&p).unwrap();
});
