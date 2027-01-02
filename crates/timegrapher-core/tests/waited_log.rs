//! A clock log whose sound came at the computer's pace, a block that had
//! waited now and then (#4754), and what it says of the card's clock
//! (Norm 268's ruling on #4764).

use std::time::{Duration, UNIX_EPOCH};
use timegrapher_core::breaks::Break;
use timegrapher_core::capture::Block;
use timegrapher_core::clock::{
    card_scale, parse_log, ClockFit, ClockTracker, KNOWN_CORRECTION, MAX_SD_PPM,
};
use timegrapher_core::recorder::{Recorder, SessionInfo};
use timegrapher_core::take::{self, ClockFrom};
use timegrapher_core::waited::{in_log, pace_line, Arrivals, Waited};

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
        assert!(read.ppm.abs() < 2.5, "{read:?}");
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

/// A step before the first line that measures the card, or after the last,
/// is not in the line through them, so the one between them is still alone
/// (#4851).
#[test]
fn a_step_at_a_takes_ends_does_not_make_two() {
    for at in [[5.0, 305.0], [305.0, 595.0]] {
        let (pairs, waited) = staircase(600.0, &at);
        let fit = fit(&pairs, &waited);
        assert!(fit.ppm.abs() < 1.0, "{at:?}: {fit:?}");
        assert!(fit.ppm_sd > 16.0, "{at:?}: {fit:?}");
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

fn info() -> SessionInfo {
    SessionInfo {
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
    }
}

/// Blocks as Windows hands over a card's sound, 15 ppm fast, for 40 min: a
/// recorder's log and the live clock both note the blocks that waited, and
/// read the card.
#[test]
fn a_recorder_and_the_live_clock_note_what_waited() {
    let (ppm, len_s) = (15.0, 2_400.0);
    let base = std::env::temp_dir().join(format!("tg-waited-{}", std::process::id()));
    let mut rec = Recorder::start(&base, info()).unwrap();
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

/// The note that begins the log of an input at the computer's pace.
const PACED: Waited = Waited {
    audio_s: 0.0,
    block_s: 0.01,
};

/// Before a block has waited, such a log bounds the card's clock and doesn't
/// measure it: ± a block over the longest stretch (#4769). The issue's
/// microphone, 11.5 ppm fast, is within it.
#[test]
fn a_log_with_no_step_yet_is_only_as_sure_as_a_block() {
    let mut pairs = parse_log(TAKE_A, 48_000, 2).unwrap();
    pairs.retain(|p| (180.0..=780.0).contains(&p.0));
    let read = fit(&pairs, &[PACED]);
    assert!((read.ppm - 11.5).abs() < read.ppm_sd, "{read:?}");
    for (len_s, pause, sd) in [
        (300.0, None, 35.7),
        (600.0, None, 17.2),
        (1_200.0, None, 8.5),
        // 400 s, 30 s of pause, and 800 s.
        (1_200.0, Some(400.0), 12.8),
    ] {
        let (mut pairs, _) = staircase(len_s, &[]);
        for p in pairs
            .iter_mut()
            .filter(|p| pause.is_some_and(|at| p.0 > at))
        {
            p.1 += 30.0;
        }
        let fit = fit(&pairs, &[PACED]);
        let read = fit.timing().unwrap();
        assert!((read.ppm_sd - sd).abs() < 0.03 * sd, "{len_s} s: {read:?}");
        assert_eq!(fit.corrects(), sd < MAX_SD_PPM, "{len_s} s: {read:?}");
        assert_eq!(fit.breaks.len(), usize::from(pause.is_some()));
    }
}

/// Once blocks have waited, they say how sure the log is, as they did.
#[test]
fn the_pace_note_changes_no_log_with_steps() {
    for at in [&[95.0][..], &[205.0, 875.0], &[205.0, 875.0, 1_545.0]] {
        let (pairs, mut waited) = staircase(2_000.0, at);
        let without = fit(&pairs, &waited);
        waited.insert(0, PACED);
        let with = fit(&pairs, &waited);
        assert_eq!((with.ppm, with.ppm_sd), (without.ppm, without.ppm_sd));
    }
}

/// `pairs` as a clock log's text, its sound at the computer's pace.
fn paced_log(pairs: &[(f64, f64)], waited: &[Waited]) -> String {
    let mut text = format!("unix_s,frames\n{}\n", pace_line(480));
    for w in waited {
        let end = (w.audio_s * 48_000.0) as u64;
        text += &format!("# waited,480,{end}\n");
    }
    for (audio, unix) in pairs {
        text += &format!("{unix:.6},{}\n", (audio * 48_000.0) as u64);
    }
    text
}

/// The clock of a log with `kept` known for its input, with the breaks
/// `listed` placed, as a take opened has it.
fn with_kept(
    (pairs, waited): (&[(f64, f64)], &[Waited]),
    kept: f64,
    listed: &[Break],
) -> take::ReadClock {
    take::read_clock(
        (Some(&paced_log(pairs, waited)), None),
        (48_000, 2),
        pairs[pairs.len() - 1].0,
        || Ok(None),
        || Ok(Some((kept, "kept".into()))),
        |fit| {
            if let Some(fit) = fit {
                fit.place_breaks(listed);
            }
        },
    )
    .unwrap()
}

/// A reading says which correction it was given only where its clock could
/// rest on one: not where its own log or USB lines set the rate whatever is
/// kept, so what keeps its figures never reads them again for it (#4872).
#[test]
fn a_reading_says_the_correction_its_clock_could_rest_on() {
    let usb = timegrapher_core::usbclock::UsbClock {
        ppm: 12.0,
        lines: 3,
        spread_ppm: 0.1,
    };
    let read = |log: Option<&str>, usb: Option<_>, kept: Option<f64>| {
        let kept = || Ok(kept.map(|ppm| (ppm, "kept".into())));
        let form = (48_000, 2);
        let known = take::read_clock((log, None), form, 600.0, || Ok(usb), kept, |_| {});
        known.unwrap().known.map(|k| k.ppm)
    };
    let (pairs, _) = staircase(600.0, &[]);
    let short = paced_log(&pairs[..4], &[]);
    let bounds = paced_log(&pairs, &[]);
    let mut measures = String::from("unix_s,frames\n");
    for k in 1..60 {
        measures += &format!("{},{}\n", 1_700_000_000 + k * 10, k * 480_000);
    }
    for kept in [None, Some(50.0)] {
        assert_eq!(read(None, None, kept), Some(kept), "no log");
        assert_eq!(read(Some(&short), None, kept), Some(kept), "too short");
        // Ruled out at 50 ppm, and another might not be.
        assert_eq!(read(Some(&bounds), None, kept), Some(kept), "bounds");
        assert_eq!(read(Some(&measures), None, kept), None, "measures");
        assert_eq!(read(None, Some(usb), kept), None, "USB lines");
    }
}

/// A correction kept for the microphone sets the rate where such a log can't
/// rule it out: within 1.1 blocks over its longest stretch with no break and
/// no step, not within its ± (Norm 268's ruling on #4769). A short pause
/// placed has the fit made again, and the correction still stands.
#[test]
fn a_kept_correction_the_log_cant_rule_out_sets_the_rate() {
    // The steps, the correction, and whether it is used. 600 s with no step
    // bounds the clock to 18.3 ppm, with one at 300 s to 36.7 (its ± is 16.7).
    for (steps, kept, used) in [
        (&[][..], 11.4, true),
        (&[], -18.0, true),
        (&[], 19.0, false),
        (&[305.0], 11.4, true),
        (&[305.0], 30.0, true),
        (&[305.0], 40.0, false),
        (&[95.0, 505.0], 27.0, false),
    ] {
        for pause in [false, true] {
            let (mut pairs, waited) = staircase(600.0, steps);
            for p in pairs.iter_mut().filter(|p| pause && p.0 > 595.0) {
                p.1 += 0.3;
            }
            let (audio_s, gap_s) = (596.0, 0.3);
            let listed = [Break { audio_s, gap_s }];
            let listed = &listed[..usize::from(pause)];
            let read = with_kept((&pairs, &waited), kept, listed);
            let fit = read.fit.unwrap();
            let case = format!("{steps:?}, kept {kept}, pause {pause}: {fit:?}");
            let why = fit.withheld.map(|w| w.reason);
            if used {
                assert_eq!(read.from, Some(ClockFrom::LogRatedByCorrection), "{case}");
                assert_eq!((fit.ppm, why), (kept, Some(KNOWN_CORRECTION)), "{case}");
            } else {
                assert_eq!(read.from, Some(ClockFrom::Log), "{case}");
                assert!(fit.ppm != kept && why.is_none(), "{case}");
            }
            assert_eq!(fit.breaks.len(), usize::from(pause), "{case}");
        }
    }
}

/// The issue's take, 10 min of it with no step and 15 with one near the
/// middle: the microphone's right correction is used, and one far out isn't.
#[test]
fn the_issues_microphone_keeps_its_correction() {
    for (from_s, len_s, steps) in [(180.0, 600.0, 0), (1_500.0, 900.0, 1)] {
        let part = from_s..=from_s + len_s;
        let mut pairs = parse_log(TAKE_A, 48_000, 2).unwrap();
        pairs.retain(|p| part.contains(&p.0));
        let mut waited = in_log(TAKE_A, 48_000);
        waited.retain(|w| part.contains(&w.audio_s));
        assert_eq!(waited.len(), steps);
        for (kept, used) in [(11.4, true), (60.0, false)] {
            let read = with_kept((&pairs, &waited), kept, &[]);
            assert_eq!(read.fit.unwrap().ppm == kept, used, "{steps}, kept {kept}");
        }
    }
}

/// A card 35 ppm slow, two hours of it: a 10 ms block fewer each 286 s, each
/// listed as a break. Between them the log reads 0, so it corrects nothing.
#[test]
fn a_slow_cards_log_is_withheld() {
    let every_s = 0.01 / 35e-6;
    let lost = |s: f64| (s / every_s).floor();
    let pairs: Vec<(f64, f64)> = (0..720)
        .map(|k| 10.0 * k as f64)
        .map(|s| (s - 0.01 * lost(s), 1.8e9 + s))
        .collect();
    let gap_s = 0.01;
    let listed: Vec<Break> = (1..=lost(7_190.0) as usize)
        .map(|n| Break {
            audio_s: every_s * n as f64 - 0.01 * n as f64,
            gap_s,
        })
        .collect();
    let mut fit = fit(&pairs, &[PACED]);
    fit.place_breaks(&listed);
    let read = fit.withheld.expect("withheld");
    assert!(
        read.ppm.abs() < 1.0 && (read.ppm_sd - 35.0).abs() < 2.0,
        "{read:?}"
    );
}

/// A recorder and the live clock say that a Windows input's sound comes at
/// the computer's pace, and of no other input.
#[test]
fn only_a_windows_input_is_noted_as_at_the_computers_pace() {
    let base = std::env::temp_dir().join(format!("tg-paced-{}", std::process::id()));
    let t0 = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    for (id, sure) in [
        (Some("wasapi:{0.0.1.00000000}.{a}"), false),
        (Some("alsa:hw:CARD=Device,DEV=0"), true),
        (Some("coreaudio:AppleUSBAudioEngine:1"), true),
        (None, true),
    ] {
        let mut rec = Recorder::start(&base, info()).unwrap();
        rec.on_endpoint(id.map(str::to_string), false).unwrap();
        let mut live = ClockTracker::new(8_000).of_input(id);
        for tick in 1..=60_000 {
            let at = t0 + Duration::from_millis(10 * tick);
            live.push(80, at);
            let samples = vec![0.0; 80];
            rec.write(&Block { samples, at }).unwrap();
        }
        let dir = rec.finish(None).unwrap();
        let log = std::fs::read_to_string(dir.join(take::CLOCK_LOG)).unwrap();
        assert_eq!(log.contains("# waited,80,0\n"), !sure, "{id:?}");
        let saved = take::clock(Some(&log), 8_000, 2, None, None, 600.0);
        for fit in [saved.unwrap().unwrap(), live.fit().unwrap()] {
            assert_eq!(fit.ppm_sd < 0.1, sure, "{id:?}: {fit:?}");
            assert!(sure || (fit.ppm_sd - 16.7).abs() < 0.6, "{id:?}: {fit:?}");
        }
    }
    std::fs::remove_dir_all(&base).ok();
}
