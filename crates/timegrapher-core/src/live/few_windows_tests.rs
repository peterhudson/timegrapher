//! A live figure found in too few of the reading's own 2 s windows is read
//! over the last minute instead, and is not given from fewer than three
//! (#3977).

use super::tests::viewer_phase_log;
use super::*;
use crate::synth::{generate, SynthConfig};

/// The window of 2 s from `a`: `deg` on both sides and an unlock beat
/// error of `be`, or nothing found.
fn window(a: f64, found: Option<(f64, f64)>) -> AmplitudeWindow {
    AmplitudeWindow {
        start_s: a,
        end_s: a + 2.0,
        even_deg: found.map(|f| f.0),
        odd_deg: found.map(|f| f.0),
        beat_error_ms: None,
        beat_error_unlock_ms: found.map(|f| f.1),
        even_unlock_ms: None,
        odd_unlock_ms: None,
        even_drop_ms: None,
        odd_drop_ms: None,
        extra: None,
        sound_1: [f32::NAN; 2],
    }
}

const TRUE: (f64, f64) = (270.0, 0.4);
const FALSE: (f64, f64) = (235.0, 3.07);
/// The end of the readings: a minute of beats, with no break in it.
const END_S: f64 = 60.0;

/// A minute heard, 30 windows of 2 s, `found` of the k-th.
fn minute(found: impl Fn(usize) -> Option<(f64, f64)>) -> LiveAnalyzer {
    let mut log = viewer_phase_log(10.0, 10.0);
    log.amplitude_windows = (0..30).map(|k| window(k as f64 * 2.0, found(k))).collect();
    LiveAnalyzer::from_log(log, LiveConfig::default())
}

/// The amplitude, Tick's, Tock's and the unlock beat error at [`END_S`].
fn four(r: &LiveReading) -> [Option<f64>; 4] {
    [
        r.amplitude_deg,
        r.amplitude_even_deg,
        r.amplitude_odd_deg,
        r.beat_error_unlock_ms,
    ]
}

/// #3977's card: the one window of the last five that found the unlock
/// found a false one, and five others of the minute found the watch's.
/// The figures are the minute's, with the minute's own ±s, and the
/// reading says how far back they go.
#[test]
fn a_false_window_is_outvoted_by_the_minute() {
    let live = minute(|k| match k {
        3 | 7 | 11 | 15 | 19 => Some(TRUE),
        27 => Some(FALSE),
        _ => None,
    });
    let r = live.reading_at(END_S, 10.0);
    assert_eq!(four(&r), [Some(270.0), Some(270.0), Some(270.0), Some(0.4)]);
    assert_eq!(r.amplitude_values, 6);
    assert_eq!(
        (r.amplitude_over_s, r.unlock_over_s),
        (Some(60.0), Some(60.0))
    );
    assert_eq!(
        measure::amplitude_over_note(r.amplitude_over_s, 10.0).as_deref(),
        Some(
            "Over the last 60 s, not 10 s: too few of the 2 s readings in the last 10 s \
             found it."
        )
    );
}

/// Each figure by its own count: Tock found in one window of the last five
/// is the minute's, Tick beside it, found in all, stays the reading's own.
#[test]
fn each_figure_goes_by_its_own_count() {
    let mut log = viewer_phase_log(10.0, 10.0);
    log.amplitude_windows = (0..30)
        .map(|k| {
            let deg = if k < 25 { 270.0 } else { 280.0 };
            let mut w = window(k as f64 * 2.0, Some((deg, 0.4)));
            if k > 25 {
                (w.odd_deg, w.beat_error_unlock_ms) = (None, None);
            }
            w
        })
        .collect();
    let live = LiveAnalyzer::from_log(log, LiveConfig::default());
    let r = live.reading_at(END_S, 10.0);
    assert_eq!(r.amplitude_even_deg, Some(280.0));
    assert_eq!(
        (r.amplitude_deg, r.amplitude_odd_deg),
        (Some(270.0), Some(270.0))
    );
}

/// Three windows of the last five are 60%: the reading's own figures, to
/// the last bit, whatever the minute holds.
#[test]
fn a_reading_found_in_three_of_five_is_its_own() {
    let live = minute(|k| match k {
        25..=27 => Some((280.0, 0.5)),
        28.. => None,
        _ => Some(TRUE),
    });
    let r = live.reading_at(END_S, 10.0);
    assert_eq!(four(&r), [Some(280.0), Some(280.0), Some(280.0), Some(0.5)]);
    assert_eq!((r.amplitude_over_s, r.unlock_over_s), (None, None));
}

/// Fewer than three windows of the minute give no figure and no ±, and the
/// beat error is the drop's; three give one.
#[test]
fn two_windows_of_the_minute_give_no_figure_and_three_do() {
    for found in [0, 1, 2, 3] {
        let r = minute(|k| (k >= 30 - found).then_some(FALSE)).reading_at(END_S, 10.0);
        if found < 3 {
            assert_eq!(four(&r), [None; 4], "{found}");
            assert_eq!(r.amplitude_error_deg, None);
            assert_eq!(r.beat_error_unlock_error_ms, None);
            assert_eq!((r.amplitude_over_s, r.unlock_over_s), (None, None));
            assert_eq!(
                r.beat_error_source,
                Some(crate::session::BeatErrorSource::Drop)
            );
        } else {
            assert!(four(&r).iter().all(Option::is_some), "{found}: {r:?}");
        }
        assert!(r.rate_s_per_day.is_some() && r.beat_error_ms.is_some());
    }
}

/// Two minutes heard with no break in them, `found` of the k-th of 60
/// windows.
fn two_minutes(found: impl Fn(usize) -> Option<(f64, f64)>) -> LiveAnalyzer {
    let mut log = viewer_phase_log(10.0, 10.0);
    log.jumps.clear();
    for (k, b) in log.beats.iter_mut().enumerate() {
        (b.time, b.quality) = (k as f64 * 0.125, 1.0);
    }
    log.amplitude_windows = (0..60).map(|k| window(k as f64 * 2.0, found(k))).collect();
    LiveAnalyzer::from_log(log, LiveConfig::default())
}

/// A reading with no amplitude says how many windows found it, over what
/// time, and how many it needs; one that has it says nothing (#4161).
#[test]
fn no_amplitude_says_how_few_windows_found_it() {
    let last =
        |of: usize, found: usize| move |k: usize| (of - found..of).contains(&k).then_some(TRUE);
    let said = |r: LiveReading| r.amplitude_not_found.map(|n| n.text());
    let of = |found, cells, over, needs| {
        Some(format!(
            "No amplitude: {found} of the {cells} readings of 2 s in the last {over} s \
             found it, and it needs {needs}."
        ))
    };
    let at_10 = |found| said(minute(last(30, found)).reading_at(END_S, 10.0));
    assert_eq!(at_10(0), of("none", 30, 60, 3));
    assert_eq!(at_10(2), of("2", 30, 60, 3));
    assert_eq!(at_10(3), None);
    let short = said(minute(last(10, 2)).reading_at(20.0, 10.0));
    assert_eq!(short, of("2", 10, 20, 3));
    let long = |found| said(two_minutes(last(60, found)).reading_at(119.9, 120.0));
    assert_eq!(long(5), of("5", 60, 120, 6));
    assert_eq!(long(6), None);
    // Nor where no figure is given yet: still listening.
    assert_eq!(said(minute(|_| None).reading_at(6.0, 10.0)), None);
}

/// An average that holds more windows than the minute is read from its
/// own, under the same two floors (#3817): 5 of its 60 are too few.
#[test]
fn a_longer_average_is_read_from_its_own_windows() {
    let read =
        |found: usize| two_minutes(|k| (k >= 60 - found).then_some(TRUE)).reading_at(119.9, 120.0);
    assert_eq!(four(&read(5)), [None; 4]);
    let six = read(6);
    assert_eq!(six.amplitude_deg, Some(270.0));
    assert_eq!(six.amplitude_over_s, None);
}

/// A figure withheld takes its ± with it, though its few windows and the
/// take's before them would give one.
#[test]
fn a_figure_withheld_has_no_plus_minus() {
    let read = |found: usize| {
        let mut log = viewer_phase_log(10.0, 10.0);
        log.jumps.clear();
        log.duration_s = 240.0;
        log.beats = (0..1920)
            .map(|index| Beat {
                index,
                time: index as f64 * 0.125,
                quality: 1.0,
            })
            .collect();
        log.amplitude_windows = (0..120)
            .map(|k| {
                let x = (k * k * 7 % 23) as f64;
                let found = k < 60 || k >= 120 - found;
                window(
                    k as f64 * 2.0,
                    found.then_some((265.0 + x, 0.4 + x / 100.0)),
                )
            })
            .collect();
        let r = LiveAnalyzer::from_log(log, LiveConfig::default()).reading_at(239.9, 120.0);
        (
            (r.amplitude_deg.is_some(), r.amplitude_error_deg.is_some()),
            (
                r.beat_error_unlock_ms.is_some(),
                r.beat_error_unlock_error_ms.is_some(),
            ),
        )
    };
    assert_eq!(read(5), ((false, false), (false, false)));
    assert_eq!(read(6), ((true, true), (true, true)));
}

/// Read over the minute, a 10 s reading's figures and their ±s are those
/// of an average of a minute, to the last bit.
#[test]
fn figures_of_the_minute_carry_the_minutes_plus_minus() {
    let live = two_minutes(|k| {
        let x = (k * k * 7 % 23) as f64 / 2.0;
        (k < 57).then_some((265.0 + x, 0.4 + x / 100.0))
    });
    let (ten, minute) = (live.reading_at(119.9, 10.0), live.reading_at(119.9, 60.0));
    assert_eq!(four(&ten), four(&minute));
    let pms = |r: &LiveReading| (r.amplitude_error_deg, r.beat_error_unlock_error_ms);
    assert!(pms(&ten).0.is_some() && pms(&ten).1.is_some(), "{ten:?}");
    assert_eq!(pms(&ten), pms(&minute));
    assert_eq!(ten.amplitude_values, minute.amplitude_values);
}

/// The minute starts again at a break and at a mask, as the reading does:
/// the watch's own windows before either are never read.
#[test]
fn the_minute_never_reaches_back_across_a_break_or_a_mask() {
    let found = |k| match k {
        0..=20 => Some(TRUE),
        22 | 23 | 27 => Some(FALSE),
        _ => None,
    };
    let own = |r: LiveReading| {
        assert_eq!(r.amplitude_deg, Some(235.0), "{r:?}");
        assert!(r.amplitude_over_s.is_some_and(|s| s < 20.0), "{r:?}");
    };
    let mut masked = minute(found);
    masked.set_masked(&[(41.0, 43.0)]);
    own(masked.reading_at(END_S, 10.0));
    let mut cut = minute(found);
    cut.cut_at(42.0);
    own(cut.reading_at(END_S, 10.0));
    let whole = minute(found).reading_at(END_S, 10.0);
    assert_eq!(whole.amplitude_deg, Some(270.0));
}

/// Where a reading's figures come from the minute, what they rest on
/// changes with a window of the minute.
#[test]
fn a_reading_rests_on_the_minute() {
    let on = |deg: f64| {
        let live = minute(|k| (k % 5 == 0).then_some(if k == 5 { (deg, 0.4) } else { TRUE }));
        live.rests_on(END_S, 10.0).expect("settled")
    };
    assert_ne!(on(270.0), on(235.0));
    assert_eq!(on(270.0), on(270.0));
    // The unlock alone found in few: the amplitude is the reading's own.
    let on = |be: f64| {
        let mut log = viewer_phase_log(10.0, 10.0);
        log.amplitude_windows = (0..30)
            .map(|k| {
                let mut w = window(k as f64 * 2.0, Some((270.0, if k == 5 { be } else { 0.4 })));
                w.beat_error_unlock_ms = w.beat_error_unlock_ms.filter(|_| k % 5 == 0);
                w
            })
            .collect();
        let live = LiveAnalyzer::from_log(log, LiveConfig::default());
        live.rests_on(END_S, 10.0).expect("settled")
    };
    assert_ne!(on(0.4), on(3.0));
}

/// Where the minute gives no unlock beat error either, the reason said is
/// the minute's, whose windows were asked last.
#[test]
fn why_there_is_no_unlock_figure_is_the_minutes() {
    let mut log = viewer_phase_log(10.0, 10.0);
    log.amplitude_windows = (0..30)
        .map(|k| {
            let mut w = window(k as f64 * 2.0, (k == 27).then_some(TRUE));
            if k < 25 {
                let edges = [Some(-8.0), Some(-6.0), Some(0.0), Some(0.0)];
                [
                    w.even_unlock_ms,
                    w.odd_unlock_ms,
                    w.even_drop_ms,
                    w.odd_drop_ms,
                ] = edges;
                w.edit_extra(|x| x.sides_disagree = true);
            }
            w
        })
        .collect();
    let live = LiveAnalyzer::from_log(log, LiveConfig::default());
    let r = live.reading_at(END_S, 10.0);
    assert_eq!(r.beat_error_unlock_ms, None);
    let why = measure::DropWhy::SidesDisagree;
    assert!(
        r.caveats.contains(&Caveat::BeatErrorFromDrop { why }),
        "{:?}",
        r.caveats
    );
}

/// A take of 20 s holds no minute, and two of its ten windows are over a
/// tenth: still no figure from two, and one from three.
#[test]
fn two_windows_of_a_short_take_give_no_figure_and_three_do() {
    for found in 1..=3 {
        let r = minute(|k| (k < found).then_some(FALSE)).reading_at(20.0, 20.0);
        let given = four(&r).map(|f| f.is_some());
        assert_eq!(given, [found == 3; 4], "{found}: {r:?}");
        assert_eq!((r.amplitude_over_s, r.unlock_over_s), (None, None));
    }
    // Over 10 s, the take's 20 s are read, and that is what is said.
    let r = minute(|k| (k < 6).then_some(TRUE)).reading_at(20.0, 10.0);
    assert_eq!(
        (r.amplitude_deg, r.amplitude_over_s),
        (Some(270.0), Some(20.0))
    );
}

/// The reading's own windows read out of the range, beside an amplitude
/// from the minute: nothing says that none is given.
#[test]
fn an_amplitude_of_the_minute_is_not_said_to_be_missing() {
    let mut log = viewer_phase_log(10.0, 10.0);
    log.amplitude_windows = (0..30)
        .map(|k| {
            let mut w = window(k as f64 * 2.0, (k < 25).then_some(TRUE));
            if k >= 25 {
                w.edit_extra(|x| x.culled_ms = [Some([-20.0, 0.0]); 2]);
            }
            w
        })
        .collect();
    let r = LiveAnalyzer::from_log(log, LiveConfig::default()).reading_at(END_S, 10.0);
    assert_eq!(r.amplitude_deg, Some(270.0));
    let said = (r.caveats.iter()).any(|c| matches!(c, Caveat::AmplitudeOutOfRange(_)));
    assert!(!said, "{:?}", r.caveats);
}

/// A side read outside the range in most windows, with two of a short
/// stretch's inside it, says that three are needed.
#[test]
fn two_windows_of_a_short_stretch_say_what_an_amplitude_needs() {
    let c = Caveat::AmplitudeOutOfRange(measure::OutOfRange {
        sides: 4,
        windows: 3,
        two_sided: 2,
        windows_in_span: 5,
    });
    let said = c.long(Some(52.0)).expect("words");
    assert!(
        said.contains(
            "only 2 of 5 windows read both sides inside it, under the 3 an amplitude needs"
        ),
        "{said}"
    );
}

/// #3977's own sound, opened: 270° and 0.4 ms with every second beat at
/// 35%, and noise in which that side's unlock is all but lost. Before the
/// minute, these three showed 254°, 256° and 235°, and 0.6 to 3.0 ms.
#[test]
fn a_side_lost_in_noise_shows_no_false_figure() {
    let mut c = SynthConfig {
        duration_s: 120.0,
        snr_db: 300.0,
        ..Default::default()
    };
    c.odd_gains = Some(c.sounds.map(|s| 0.35 * s.gain));
    let clean = generate(&c, |_| 270.0, |_| 0.0).samples;
    let peak = clean.iter().fold(0.0f32, |a, x| a.max(x.abs()));
    let mut cfg = LiveConfig::default();
    cfg.analysis.bph = Some(28_800);
    let mut stream = crate::stream::StreamConfig::default();
    stream.analysis.bph = Some(28_800);
    let (mut given, mut minute) = (0, 0);
    for (share, seed) in [(0.07, 5), (0.08, 4), (0.08, 5)] {
        let mut noise = crate::synth::Rng::new(seed);
        let sound: Vec<f32> = clean
            .iter()
            .map(|x| x + share * peak * noise.normal() as f32)
            .collect();
        let log = crate::stream::analyze_samples(&sound, 48_000, &stream);
        let live = LiveAnalyzer::from_log(log, cfg.clone());
        for t in 20..=240 {
            let r = live.reading_at(f64::from(t) / 2.0, 10.0);
            if let Some(a) = r.amplitude_deg {
                assert!(a > 260.0, "{a} at {} s, seed {seed}", r.time_s);
                given += 1;
                minute += usize::from(r.amplitude_over_s.is_some());
            }
            if let Some(b) = r.beat_error_unlock_ms {
                assert!(b.abs() < 0.5, "{b} at {} s, seed {seed}", r.time_s);
            }
        }
    }
    assert!(
        given > 0 && minute > 0,
        "{given} given, {minute} of the minute"
    );
}
