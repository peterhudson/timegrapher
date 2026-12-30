//! A clock log whose sound came at the computer's pace, a block that had
//! waited now and then (#4754), and what it says of the card's clock
//! (Norm 268's ruling on #4764).

use std::time::{Duration, UNIX_EPOCH};
use timegrapher_core::breaks::Break;
use timegrapher_core::capture::Block;
use timegrapher_core::clock::{card_scale, parse_log, ClockFit, ClockTracker, MAX_SD_PPM};
use timegrapher_core::recorder::{Recorder, SessionInfo};
use timegrapher_core::take;
use timegrapher_core::waited::{in_log, Arrivals, Waited};

/// The issue's take, its microphone 11.5 ppm fast over the whole log.
const TAKE_A: &str = include_str!("fixtures/waited-4754.csv");

fn fit(pairs: &[(f64, f64)], waited: &[Waited]) -> ClockFit {
    let fit = ClockFit::for_rates(pairs).unwrap();
    fit.across(waited).unwrap()
}

/// The part of [`TAKE_A`] of `len_s` from `from_s`: the steps in it, and
/// its fit.
fn take_a(from_s: f64, len_s: f64) -> (usize, ClockFit) {
    let part = from_s..=from_s + len_s;
    let mut pairs = parse_log(TAKE_A, 48_000, 2).unwrap();
    pairs.retain(|p| part.contains(&p.0));
    let mut waited = in_log(TAKE_A, 48_000);
    waited.retain(|w| part.contains(&w.audio_s));
    let fit = fit(&pairs, &waited);
    (waited.len(), fit)
}

#[test]
fn a_log_of_many_steps_reads_the_card() {
    let (steps, fit) = take_a(0.0, 12_000.0);
    assert_eq!(steps, 14);
    assert!((fit.ppm - 11.5).abs() < 0.1, "{} ppm", fit.ppm);
    assert!(fit.ppm_sd < 0.3 && fit.breaks.is_empty(), "{fit:?}");
    for from_s in [0.0, 1_500.0, 6_000.0, 9_000.0] {
        let (steps, fit) = take_a(from_s, 1_800.0);
        assert_eq!(steps, 2, "from {from_s}");
        let off = (fit.ppm - 11.5).abs();
        assert!(off < 1.5 && off < 2.0 * fit.ppm_sd, "{off} ppm: {fit:?}");
        assert!(fit.corrects());
    }
}

/// One step alone says little: it is taken out, and the ± holds the whole
/// block over the log, so five minutes of it correct nothing.
#[test]
fn a_log_of_one_step_is_not_believed() {
    for (from_s, len_s, corrects) in [
        (0.0, 300.0, false),
        (6_000.0, 300.0, false),
        (0.0, 600.0, true),
        (1_500.0, 900.0, true),
    ] {
        let (steps, fit) = take_a(from_s, len_s);
        assert_eq!(steps, 1, "{len_s} s from {from_s}");
        let read = fit.timing().unwrap();
        assert!(read.ppm.abs() < 1.0, "{read:?}");
        let block = 0.01 / len_s * 1e6;
        assert!((read.ppm_sd - block).abs() < 0.1 * block, "{read:?}");
        assert_eq!(fit.corrects(), corrects, "{read:?}");
        assert!(fit.breaks.is_empty(), "the sound runs straight on");
    }
}

/// A log of `len_s`, a line each 10 s, of sound that keeps to the
/// computer's clock, 10 ms ahead from each of `at` on.
fn staircase(len_s: f64, at: &[f64]) -> (Vec<(f64, f64)>, Vec<Waited>) {
    let pairs = (0..=(len_s / 10.0) as usize)
        .map(|k| {
            let audio = 10.0 * k as f64;
            let steps = at.iter().filter(|&&a| a <= audio).count();
            let late = [0.0, 3e-4, 1e-4][k % 3];
            (audio, 1.8e9 + audio - 0.01 * steps as f64 + late)
        })
        .collect();
    let waited = |&audio_s| Waited {
        audio_s,
        block_s: 0.01,
    };
    (pairs, at.iter().map(waited).collect())
}

#[test]
fn one_step_is_withheld_wherever_it_falls() {
    for at in [15.0, 60.0, 150.0, 240.0, 285.0] {
        let (pairs, waited) = staircase(300.0, &[at]);
        let fit = fit(&pairs, &waited);
        let read = fit.withheld.expect("withheld");
        assert!(read.ppm.abs() < 1.5, "at {at}: {read:?}");
        assert!(read.ppm_sd > MAX_SD_PPM, "at {at}: {read:?}");
    }
}

/// A short listed pause has the fit made again, and it still corrects
/// nothing.
#[test]
fn one_step_stays_withheld_with_a_short_pause() {
    let (mut pairs, waited) = staircase(300.0, &[95.0]);
    for p in pairs.iter_mut().filter(|p| p.0 > 200.0) {
        p.1 += 0.3;
    }
    let mut fit = fit(&pairs, &waited);
    assert!(!fit.corrects());
    let (audio_s, gap_s) = (201.0, 0.3);
    fit.place_breaks(&[Break { audio_s, gap_s }]);
    assert!(!fit.corrects(), "{fit:?}");
}

/// A pause leaves each stretch its own offset, so one step either side of
/// it says no more than one: both are taken out, and the ± holds both. The
/// listed pause is still the log's one break, also one of 0.3 s, which the
/// fit is made again for.
#[test]
fn a_step_either_side_of_a_pause_is_still_one_alone() {
    for gap_s in [30.0, 0.3] {
        let (mut pairs, waited) = staircase(1_200.0, &[555.0, 645.0]);
        for p in pairs.iter_mut().filter(|p| p.0 > 600.0) {
            p.1 += gap_s;
        }
        let mut fit = fit(&pairs, &waited);
        let audio_s = 601.0;
        fit.place_breaks(&[Break { audio_s, gap_s }]);
        let read = fit.timing().unwrap();
        assert!(read.ppm.abs() < 1.0, "{gap_s} s: {read:?}");
        assert!((read.ppm_sd - 16.7).abs() < 0.5, "{gap_s} s: {read:?}");
        assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
        assert!((fit.breaks[0].gap_s - gap_s).abs() < 0.02);
    }
}

/// Two steps in the 20 minutes before a pause, none in the 100 after it: the
/// ± is a fifth of the block over those 20 minutes, not over the two hours.
#[test]
fn the_unsureness_is_of_the_stretch_with_the_steps() {
    let (mut pairs, waited) = staircase(7_200.0, &[205.0, 875.0]);
    for p in pairs.iter_mut().filter(|p| p.0 > 1_200.0) {
        p.1 += 30.0;
    }
    let fit = fit(&pairs, &waited);
    assert!((fit.ppm_sd - 1.67).abs() < 0.2, "{fit:?}");
}

/// The computer's clock set back 50 ms puts the sound as far ahead, so that
/// block is noted as one that waited. The log is cut there already, so the
/// note changes nothing.
#[test]
fn a_clock_set_back_is_not_taken_out_twice() {
    let (mut pairs, _) = staircase(3_600.0, &[]);
    for p in pairs.iter_mut().filter(|p| p.0 > 1_495.0) {
        p.1 -= 0.05;
    }
    let waited = Waited {
        audio_s: 1_500.0,
        block_s: 0.01,
    };
    let fit = fit(&pairs, &[waited]);
    assert!(fit.ppm_sd < 0.1, "{fit:?}");
}

/// 8 ms lost, and 3 s later a block that waited: it is told, compared with
/// the second before it and not with the sound from before the loss.
#[test]
fn a_block_that_waited_after_a_loss_is_told() {
    let mut arrivals = Arrivals::new(48_000);
    let told = (0..900).filter(|&k| {
        let behind = match k {
            0..300 => 0.0,
            300..600 => 0.008,
            _ => -0.002,
        };
        arrivals.push(480, -behind)
    });
    assert_eq!(told.collect::<Vec<_>>(), [600]);
}

/// Blocks as Windows hands over a card's sound, 15 ppm fast, for 40 min: a
/// recorder's log and the live clock both note the blocks that waited, and
/// read the card.
#[test]
fn a_recorder_and_the_live_clock_note_what_waited() {
    let (ppm, len_s) = (15.0, 2_400.0);
    let base = std::env::temp_dir().join(format!("tg-waited-{}", std::process::id()));
    let info = SessionInfo {
        watch: String::new(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28_800),
        device: "test".into(),
        sample_rate: 8_000,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let mut rec = Recorder::start(&base, info).unwrap();
    let mut live = ClockTracker::new(8_000);
    let t0 = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let mut sent = 0;
    for tick in 1..=(len_s / 0.01) as usize {
        let now = 0.01 * tick as f64;
        let heard = (now / card_scale(ppm) / 0.01 + 1e-6) as usize;
        while sent < heard.max(tick) {
            sent += 1;
            let late = [0.0, 6e-4, 2e-4][sent % 3];
            let at = t0 + Duration::from_secs_f64(now + late);
            live.push(80, at);
            let samples = vec![0.0; 80];
            rec.write(&Block { samples, at }).unwrap();
        }
    }
    let dir = rec.finish(None).unwrap();
    let log = std::fs::read_to_string(dir.join(take::CLOCK_LOG)).unwrap();
    std::fs::remove_dir_all(&base).ok();
    let at: Vec<f64> = in_log(&log, 8_000).iter().map(|w| w.audio_s).collect();
    assert_eq!(at.len(), 3, "10 ms each 667 s: {at:?}");
    let saved = take::clock(Some(&log), 8_000, 2, None, None, len_s);
    for fit in [saved.unwrap().unwrap(), live.fit().unwrap()] {
        let off = (fit.ppm - ppm).abs();
        assert!(off < 2.0 && off < 2.0 * fit.ppm_sd, "{off} ppm: {fit:?}");
        // A fifth of the block over the log, 0.83 ppm, is in the ±.
        assert!(fit.ppm_sd > 0.8 && fit.breaks.is_empty(), "{fit:?}");
    }
}
