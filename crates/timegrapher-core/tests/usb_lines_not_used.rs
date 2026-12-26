//! A saved take whose USB lines read the card past
//! `usbclock::MAX_CARD_PPM` says why they are not used, on its session
//! readings and on the take opened whole, as `analyze` says it (#2298).

use std::path::PathBuf;
use timegrapher_core::audio::write_wav;
use timegrapher_core::measure::Caveat;
use timegrapher_core::session::Manifest;
use timegrapher_core::stream::StreamConfig;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::{self, EntrySettings};
use timegrapher_core::take_context::{Masks, TakeContext};

/// A take of a minute of a watch in its own folder, no clock log, its
/// sound carrying the bus's 3 to 10 kHz lines from a card `ppm` fast.
fn take_with_lines(name: &str, ppm: f64) -> (PathBuf, Manifest) {
    let cfg = SynthConfig {
        bph: 28800,
        rate_s_per_day: 4.3,
        duration_s: 60.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 270.0, |_| 0.0);
    // A card `ppm` fast counts more samples per true second, so the
    // bus's true lines land `ppm` low on its clock.
    let fs = f64::from(audio.sample_rate);
    for k in 3..=10 {
        let f = 1000.0 * f64::from(k) * (1.0 - ppm * 1e-6);
        for (i, v) in audio.samples.iter_mut().enumerate() {
            *v += (0.001 * (std::f64::consts::TAU * f * i as f64 / fs).sin()) as f32;
        }
    }
    let dir = std::env::temp_dir().join(format!("tg-usb-not-used-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    let m: Manifest = toml::from_str(
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = 'audio-001.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    (dir, m)
}

fn settings() -> EntrySettings {
    EntrySettings {
        stream: StreamConfig::default(),
        card_clock: false,
        settle_s: None,
    }
}

/// The `usb_lines_not_used` caveat's ppm, when a reading has it.
fn not_used(caveats: &[Caveat]) -> Option<f64> {
    caveats.iter().find_map(|c| match c {
        Caveat::UsbLinesNotUsed { ppm, .. } => Some(*ppm),
        _ => None,
    })
}

/// #2291's case: lines timed by a hub's controller read the card 151 ppm
/// fast. A session reading of the take leaves its rate on the card's
/// clock and says why, with `analyze`'s caveat and words; the take
/// opened whole carries the reading, for the app's Rate.
#[test]
fn a_session_reading_says_why_lines_past_a_cards_error_are_not_used() {
    let (dir, m) = take_with_lines("hub", 151.0);
    let read = take::measure_entry(&dir, &m, &m.recordings[0], &settings(), take::usb, |_| {
        Ok(None)
    })
    .unwrap();
    assert!(read.clock.is_none() && read.clock_ppm.is_none(), "no clock");
    let r = &read.measurement;
    assert!(!r.calibrated);
    assert!(r.caveats.contains(&Caveat::ClockUnknown), "{:?}", r.caveats);
    let ppm = not_used(&r.caveats).expect("said");
    assert!((ppm - 151.0).abs() < 0.1, "{ppm}");
    let said = r
        .caveats
        .iter()
        .find(|c| matches!(c, Caveat::UsbLinesNotUsed { .. }))
        .unwrap();
    assert_eq!(
        said.long(None).as_deref(),
        Some(
            "The USB lines read the card 151 ppm off, more than a sound card's clock should \
             be, so they are not used. If the mic is plugged into a hub, dock or Thunderbolt \
             device, plug it straight into the computer."
        )
    );
    let (ctx, _) = TakeContext::open(
        &dir,
        &m,
        settings(),
        Masks::Kept,
        take::usb,
        |_| Ok(None),
        |_, _| {},
    )
    .unwrap();
    assert!(ctx.clock.is_none());
    assert_eq!(ctx.usb_not_used.map(|c| c.ppm), Some(ppm));
    std::fs::remove_dir_all(&dir).ok();
}

/// #2292's case, the same microphone straight into the computer: lines
/// at 9.3 ppm correct the rate, and nothing is said of them not used.
#[test]
fn lines_a_card_can_give_correct_a_session_reading_and_are_not_said() {
    let (dir, m) = take_with_lines("direct", 9.3);
    let read = take::measure_entry(&dir, &m, &m.recordings[0], &settings(), take::usb, |_| {
        Ok(None)
    })
    .unwrap();
    let r = &read.measurement;
    assert!(r.calibrated);
    assert!(
        read.clock_ppm.is_some_and(|p| (p - 9.3).abs() < 0.05),
        "{:?}",
        read.clock_ppm
    );
    assert_eq!(not_used(&r.caveats), None, "{:?}", r.caveats);
    assert!(!r.caveats.contains(&Caveat::ClockUnknown));
    std::fs::remove_dir_all(&dir).ok();
}

/// A take kept as its analysis alone (Keep Analysis Only) whose stored
/// USB lines read the card 151 ppm fast: its session reading says why
/// they are not used, as the take with its sound does.
#[test]
fn a_take_kept_as_its_analysis_says_why_its_stored_lines_are_not_used() {
    use timegrapher_core::analysis_take;
    let (dir, m) = take_with_lines("kept", 151.0);
    let wav = dir.join("audio-001.wav");
    let cfg = take::stream_settings(&m, None, take::Given::default());
    let shapes = analysis_take::shape_stretches(&m, 60.0);
    let kept = analysis_take::measure(
        &[wav.as_path()],
        &cfg,
        &shapes,
        serde_json::json!({}),
        |_| {},
    )
    .unwrap();
    let stored = kept.header.usb_clock.expect("the lines kept");
    assert!((stored.ppm - 151.0).abs() < 0.1, "{stored:?}");
    analysis_take::write(&dir, &kept).unwrap();
    std::fs::remove_file(&wav).unwrap();
    let m: Manifest = toml::from_str(
        "audio = false\nbph = 28800\nlift = 52\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    let read = take::measure_entry(&dir, &m, &m.recordings[0], &settings(), take::usb, |_| {
        Ok(None)
    })
    .unwrap();
    assert!(read.kept.is_some(), "read as kept");
    assert!(read.clock.is_none(), "no clock");
    assert_eq!(not_used(&read.measurement.caveats), Some(stored.ppm));
    std::fs::remove_dir_all(&dir).ok();
}
