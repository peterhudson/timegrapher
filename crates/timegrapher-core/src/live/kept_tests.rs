//! What listening keeps and what it lets go: the sound, the peaks and the
//! marks held to their limits, and nothing of one position in the next.

use super::tests::{feed, steady_live};
use super::*;

const FS: u32 = 48_000;

/// A new position's profile holds none of the last one's beats, and its
/// sides are not told apart until they are checked by their sound.
#[test]
fn a_new_position_starts_its_own_profile_and_checks_the_sides() {
    let (mut l, rest) = steady_live(40.0, 25.0);
    l.set_profile_span(MAX_PROFILE_S);
    let at = l.duration_s();
    assert!(l.sides_known_at(at));
    l.new_stretch();
    assert!(!l.sides_known_at(at + 0.1), "checked again");
    assert!(l.tick_profiles().iter().all(Option::is_none));
    feed(&mut l, &rest);
    assert!(l.sides_known_at(l.duration_s()), "told apart");
    let since = l.beats.iter().filter(|b| b.time >= at).count();
    let used: usize = l.tick_profiles().iter().flatten().map(|p| p.beats).sum();
    assert!(used > since / 2 && used <= since, "{used} of {since}");
}

/// With the USB whine filter on, the sound as it came is held for the same
/// stretch as the sound filtered, across a pause and as old sound goes.
#[test]
fn the_sound_as_it_came_is_held_no_longer_than_the_sound_read() {
    let mut cfg = LiveConfig::default();
    cfg.analysis.usb_whine = crate::whine::UsbWhine::V2;
    let mut l = LiveAnalyzer::new(FS, cfg);
    let second = vec![0.0; FS as usize];
    for s in 0..60 {
        if s == 5 {
            l.skip(1.0);
        }
        l.push(&second);
        let raw = l.raw_held.as_ref().expect("kept beside the filter");
        assert_eq!(raw.len(), l.buf.len(), "{s} s");
    }
    assert!(l.buf0 > 6 * u64::from(FS), "old sound went");
}

/// Sound is given only from what is held: none before the start, none let
/// go, none not heard yet, and no stretch of no length.
#[test]
fn only_sound_held_is_given() {
    let mut l = LiveAnalyzer::new(FS, LiveConfig::default());
    for _ in 0..60 {
        l.push(&vec![0.0; FS as usize]);
    }
    assert_eq!(l.sound(58.0, 2.0).map(<[f32]>::len), Some(2 * FS as usize));
    for (from_s, len_s) in [(1.0, 1.0), (59.5, 1.0), (59.0, 0.0)] {
        assert_eq!(l.sound(from_s, len_s), None, "{len_s} s from {from_s}");
    }
    let mut l = LiveAnalyzer::new(FS, LiveConfig::default());
    l.push(&vec![0.0; FS as usize]);
    assert_eq!(l.sound(-0.5, 1.0), None, "before the start");
}

/// The peaks of a stand with no watch on it are held to the newest.
#[test]
fn only_the_newest_peaks_are_kept() {
    let mut l = LiveAnalyzer::new(FS, LiveConfig::default());
    let peaks: Vec<Beat> = (0..CANDIDATES_KEPT as i64 + 5)
        .map(|index| Beat {
            index,
            time: index as f64 * 0.125,
            quality: 1.0,
        })
        .collect();
    l.keep_candidates(&peaks, 0.0, 0.0, f64::INFINITY, 0.125);
    assert_eq!(l.candidates.len(), CANDIDATES_KEPT);
    assert_eq!(l.candidates[0].time, peaks[5].time);
}

/// 20 s of a watch far too loud, its beats' sound clipped.
fn too_loud() -> Vec<f32> {
    let (_, sound) = steady_live(20.0, 0.0);
    sound.iter().map(|v| (v * 8.0).clamp(-1.0, 1.0)).collect()
}

/// The oldest beats dropped, their clipped marks go with them.
#[test]
fn a_beat_dropped_takes_its_clipped_mark() {
    let cfg = LiveConfig {
        max_beats: 50,
        ..Default::default()
    };
    let mut l = LiveAnalyzer::new(FS, cfg);
    feed(&mut l, &too_loud());
    assert_eq!(l.beats.len(), 50);
    assert!(!l.clipped.is_empty() && l.clipped[0] >= l.beats[0].time);
}

/// While the figures are read as a file, that a beat clipped is still said.
#[test]
fn a_read_as_a_file_says_the_sound_clipped() {
    let mut l = LiveAnalyzer::new(FS, LiveConfig::default()).with_figures_as_file();
    l.push(&too_loud());
    l.read_as_file_now();
    let r = l.reading(10.0);
    assert!(r.rate_s_per_day.is_some(), "{r:?}");
    let clipped = |c: &Caveat| matches!(c, Caveat::Clipped { .. });
    assert!(r.caveats.iter().any(clipped), "{r:?}");
}

/// Auto's doubt of its lock goes one pass at a time while the beats fit it.
#[test]
fn a_pass_with_enough_beats_takes_one_off_the_doubt() {
    let (mut l, _) = steady_live(12.0, 12.0);
    l.doubt = Some((36_000, 2));
    for left in [Some((36_000, 1)), None] {
        assert!(!l.lock_doubted(&[], &[], &[]));
        assert_eq!(l.doubt, left);
    }
}

/// A trend's reading withheld only by the fit-span rule heard its watch.
#[test]
fn a_trend_counts_a_watch_withheld_by_its_fit_as_heard() {
    let (l, _) = steady_live(20.0, 20.0);
    let mut r = l.reading(10.0);
    assert!(TrendReading::of(20.0, &r).heard);
    r.watch_heard = false;
    assert!(!TrendReading::of(20.0, &r).heard);
    r.fit_waiting = true;
    assert!(TrendReading::of(20.0, &r).heard);
}

/// A take's reading at its end covers what the whole reading does: from
/// its start to its end, less what is masked, whether 10 s is heard or not.
#[test]
fn a_reading_at_the_whole_end_spans_what_the_whole_does() {
    let sound = steady_live(20.0, 0.0).1;
    let mut log = crate::stream::analyze_samples(&sound, FS, &Default::default());
    log.duration_s = 20.0;
    for (from_s, span_s) in [(3.0, 16.0), (12.0, 7.0)] {
        let mut whole = crate::session::measure(&log, None, from_s, 20.0);
        (whole.start_s, whole.end_s, whole.masked_s) = (from_s, 20.0, 1.0);
        let mut r = LiveAnalyzer::from_log(log.clone(), LiveConfig::default()).reading(20.0);
        r.time_s = 20.0;
        r.listening = (span_s < 10.0).then_some(measure::HeardSince::Start);
        let r = r.at_whole_end(&whole, 20.0);
        assert!(r.whole_take);
        assert_eq!(r.span_s, span_s);
    }
}
