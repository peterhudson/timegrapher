//! USB lines past `usbclock::MAX_CARD_PPM` set the rate where the card's
//! timing against the computer's clock agrees with them (#3920): judged by
//! Norm's rule on that issue, through the reads that open a take.

use std::path::{Path, PathBuf};
use timegrapher_core::audio::write_wav;
use timegrapher_core::clock::{rate_error_s_per_day, ClockTracker};
use timegrapher_core::measure::Caveat;
use timegrapher_core::session::Manifest;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::{self, ClockFrom, EntrySettings, ReadClock};
use timegrapher_core::usbclock::{Judged, LiveClock, UsbClock};

fn lines(ppm: f64) -> UsbClock {
    UsbClock {
        ppm,
        lines: 8,
        spread_ppm: 0.2,
    }
}

/// A clock log of `n` lines `step_s` apart, of a card `ppm` fast, each other
/// line `late_s` late.
fn log(n: usize, step_s: f64, ppm: f64, late_s: f64) -> String {
    let mut text = String::from("audio_s,unix_s\n");
    for i in 0..n {
        let at = step_s * i as f64;
        let late = if i % 2 == 0 { 0.0 } else { late_s };
        let unix = 1_790_000_000.0 + at * (1.0 - ppm * 1e-6) + late;
        text += &format!("{at},{unix:.6}\n");
    }
    text
}

/// The clock of a take of `duration_s` with the clock log `text` and USB
/// lines reading the card `usb_ppm` fast.
fn read(text: Option<&str>, usb_ppm: f64, duration_s: f64) -> ReadClock {
    take::read_clock(
        (text, text.map(|_| Path::new("take/clock.csv"))),
        (48_000, 2),
        duration_s,
        || Ok(Some(lines(usb_ppm))),
        || Ok(None),
    )
    .unwrap()
}

fn assert_used(r: &ReadClock, ppm: f64) {
    assert_eq!(r.from, Some(ClockFrom::LogRatedByUsb), "{r:?}");
    assert_eq!(r.ppm, Some(ppm));
    assert!(r.usb_not_used.is_none());
    let fit = r.fit.as_ref().unwrap();
    assert!(fit.corrects());
    assert_eq!(fit.ppm, ppm);
    assert!(fit.sources_disagree().is_none());
}

fn assert_refused(r: &ReadClock, ppm: f64, why: Judged) {
    assert_eq!(r.usb_not_used, Some(lines(ppm)), "{r:?}");
    let timing = r.fit.as_ref().and_then(|f| f.timing());
    assert_eq!(lines(ppm).judged(timing.as_ref()), why, "{timing:?}");
    assert_ne!(r.from, Some(ClockFrom::LogRatedByUsb));
    assert_ne!(r.from, Some(ClockFrom::Usb));
}

/// A card that really is 116 ppm off, either way: its lines and its clock
/// log both say so, and the lines set the rate.
#[test]
fn lines_past_a_cards_usual_error_apply_where_the_clock_log_agrees() {
    for ppm in [116.0, -116.0] {
        assert_used(&read(Some(&log(25, 10.0, ppm, 0.0)), ppm, 240.0), ppm);
        // As far apart as they may be.
        let near = log(25, 10.0, ppm - 4.9, 0.0);
        assert_used(&read(Some(&near), ppm, 240.0), ppm);
    }
}

/// #2291's hub: lines at +151.1 ppm against a card 9.3 ppm fast. The clock
/// log corrects the rate, as it did, and the same where the two are 5.1 ppm
/// apart.
#[test]
fn lines_the_clock_log_does_not_agree_with_stay_refused() {
    for (usb, card) in [(151.1, 9.3), (116.0, 110.9), (-116.0, -110.9)] {
        let r = read(Some(&log(25, 10.0, card, 0.0)), usb, 240.0);
        assert_refused(&r, usb, Judged::Apart);
        assert_eq!(r.from, Some(ClockFrom::Log));
        assert!((r.fit.unwrap().ppm - card).abs() < 0.01);
    }
}

/// A log says nothing of the lines while its own scatter hides 5 ppm, with
/// under three minutes or ten lines, or where there is none.
#[test]
fn a_clock_log_too_short_or_unsure_leaves_the_lines_refused() {
    let ppm = 116.0;
    let unsure = read(Some(&log(25, 10.0, ppm, 0.003)), ppm, 240.0);
    let t = unsure.fit.as_ref().unwrap().timing().unwrap();
    assert!(t.ppm_sd > 2.5 && t.ppm_sd < 10.0, "{t:?}");
    assert_refused(&unsure, ppm, Judged::Unsettled);
    let sure = read(Some(&log(25, 10.0, ppm, 0.0005)), ppm, 240.0);
    let t = sure.fit.as_ref().unwrap().timing().unwrap();
    assert!(t.ppm_sd > 0.2 && t.ppm_sd < 2.5, "{t:?}");
    assert_used(&sure, ppm);
    let short = read(Some(&log(18, 10.0, ppm, 0.0)), ppm, 175.0);
    assert_refused(&short, ppm, Judged::Unsettled);
    assert_used(&read(Some(&log(19, 10.0, ppm, 0.0)), ppm, 185.0), ppm);
    let few = read(Some(&log(9, 60.0, ppm, 0.0)), ppm, 485.0);
    assert_refused(&few, ppm, Judged::Unsettled);
    assert_used(&read(Some(&log(10, 60.0, ppm, 0.0)), ppm, 545.0), ppm);
    let none = read(None, ppm, 240.0);
    assert!(none.fit.is_none());
    assert_refused(&none, ppm, Judged::Unsettled);
}

/// Live, the same card timed as its sound arrives gives the same answer,
/// in Hugh's words, and lines a card usually gives ask no timing.
#[test]
fn live_lines_are_judged_as_the_saved_take_judges_them() {
    let live = |usb: f64, card: f64, for_s: u64| {
        let mut tracker = ClockTracker::new(48_000);
        for k in 1..=for_s * 10 {
            let at = k as f64 * 0.1 * (1.0 - card * 1e-6);
            let at = std::time::Duration::from_secs_f64(1_790_000_000.0 + at);
            tracker.push(4_800, std::time::UNIX_EPOCH + at);
        }
        let timing = tracker.fit().and_then(|f| f.timing());
        LiveClock::Implausible {
            clock: lines(usb),
            over_s: 120.0,
        }
        .timed(timing.as_ref())
    };
    for (usb, card) in [(116.0, 116.0), (-116.0, -116.0), (151.1, 9.3)] {
        let saved = read(Some(&log(25, 10.0, card, 0.0)), usb, 240.0);
        let applied = saved.usb_not_used.is_none().then_some(usb);
        assert_eq!(live(usb, card, 240).usb_ppm(), applied);
    }
    let note = |c: LiveClock| c.read_note(None).unwrap();
    let checking = live(116.0, 116.0, 120);
    assert_eq!(checking.usb_ppm(), None);
    assert_eq!(
        note(checking),
        "The USB lines read the card 116 ppm off, more than is usual. The app is checking \
         that against the computer's clock, which takes 4 minutes or more."
    );
    assert_eq!(
        note(live(116.0, 116.0, 240)),
        "USB lines corrected the clock (card +116 ppm, and the computer's clock agrees), \
         moving the rate by +10.0 s/d"
    );
    assert_eq!(
        note(live(151.1, 9.3, 240)),
        "The USB lines read the card 151 ppm off, and the computer's clock doesn't agree, so \
         they are not used. If the mic is plugged into a hub, dock or Thunderbolt device, \
         plug it straight into the computer."
    );
    let usual = LiveClock::Measured {
        clock: lines(19.3),
        over_s: 120.0,
    };
    assert_eq!(usual.timed(None), usual);
}

/// A saved take of four minutes, a watch at +4.3 s/d on true time heard by a
/// card `card_ppm` fast, with that card's clock log and the bus's lines at
/// `usb_ppm`.
fn saved(name: &str, usb_ppm: f64, card_ppm: f64) -> (PathBuf, Manifest) {
    let cfg = SynthConfig {
        bph: 28800,
        rate_s_per_day: 4.3 - rate_error_s_per_day(card_ppm).abs() * card_ppm.signum(),
        duration_s: 240.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 270.0, |_| 0.0);
    let fs = f64::from(audio.sample_rate);
    for k in 3..=10 {
        // A card fast hears the bus's true lines low by as much.
        let w = std::f64::consts::TAU * 1000.0 * f64::from(k) * (1.0 - usb_ppm * 1e-6) / fs;
        for (i, v) in audio.samples.iter_mut().enumerate() {
            *v += (0.001 * (w * i as f64).sin()) as f32;
        }
    }
    let dir = std::env::temp_dir().join(format!("tg-usb-checked-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    std::fs::write(dir.join("clock.csv"), log(24, 10.0, card_ppm, 0.0)).unwrap();
    let m = toml::from_str(
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = 'audio-001.wav'\nposition = 'DU'\n\
         clock = 'clock.csv'\n",
    )
    .unwrap();
    (dir, m)
}

/// A saved take's reading, and the clock a library lists it on: +4.3 s/d by
/// a card 116 ppm fast whose lines say so, and by one 9.3 ppm fast whose
/// lines a hub puts at 151. Only the second says its lines are not used,
/// and that the computer's clock doesn't agree.
#[test]
fn a_saved_take_reads_on_lines_its_own_clock_log_agrees_with() {
    let settings = EntrySettings {
        stream: Default::default(),
        card_clock: false,
        settle_s: None,
    };
    for (name, usb, card) in [("far", 116.0, 116.0), ("hub", 151.0, 9.3)] {
        let (dir, m) = saved(name, usb, card);
        let entry = &m.recordings[0];
        let read = take::measure_entry(&dir, &m, entry, &settings, take::usb, |_| Ok(None));
        let read = read.unwrap();
        let r = &read.measurement;
        let rate = r.rate_s_per_day.unwrap();
        assert!((rate - 4.3).abs() < 0.1, "{name}: {rate}");
        assert!(r.calibrated);
        let said = (r.caveats.iter()).find(|c| matches!(c, Caveat::UsbLinesNotUsed { .. }));
        let files = [dir.join("audio-001.wav")];
        let lines = timegrapher_core::clock::usb_lines(&files).unwrap();
        let listed = take::clock_of_files(&dir, Some("clock.csv"), &files, lines, None);
        let listed = listed.unwrap().unwrap();
        assert!((listed.ppm - read.clock.unwrap().ppm).abs() < 1e-9);
        if name == "far" {
            assert!((read.clock_ppm.unwrap() - usb).abs() < 0.1);
            assert_eq!(said, None);
        } else {
            assert_eq!(read.clock_ppm, None);
            let text = said.unwrap().long(None).unwrap();
            assert!(
                text.starts_with(
                    "The USB lines read the card 151 ppm off, and the computer's clock doesn't \
                     agree, so they are not used."
                ),
                "{text}"
            );
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
