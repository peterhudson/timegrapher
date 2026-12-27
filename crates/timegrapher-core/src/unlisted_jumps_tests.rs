//! A window cut by a jump that nothing lists was there to read, and
//! wasn't (Norm on #4525): an hour full of them has its figures greyed or
//! left out, by its count of windows, where one cut by a mask or a listed
//! break stays out of the count.
use super::*;
use crate::breaks::with_jumps;
use crate::confidence::Figure;
use crate::measure::Caveat;

const HOUR_S: f64 = 3600.0;

/// An hour of a steady watch at +5 s/d, 270° and 0.4 ms, with a jump in
/// its beats every `every_s` seconds over its first `share`, in the middle
/// of a 2 s window.
fn hour(every_s: f64, share: f64) -> BeatLog {
    let s = crate::scenarios::Scenario {
        name: "steady",
        summary: "",
        expect: "",
        finds: &[],
        duration_s: HOUR_S,
        rate: Box::new(|_| 5.0),
        amplitude: Box::new(|_| 270.0),
        beat_error: Box::new(|_| 0.4),
    };
    let mut log = crate::scenarios::beat_log(&s, 7);
    log.jumps = (0..)
        .map(|i| 1.0 + every_s * f64::from(i))
        .take_while(|&t| t < share * HOUR_S)
        .collect();
    log
}

/// The hour as `session` and a Power Reserve hour read it.
fn read(log: &BeatLog, listed: Vec<Break>) -> Measurement {
    let breaks = with_jumps(listed, &log.jumps);
    measure_with_breaks(log, None, &breaks, 0.0, HOUR_S)
}

/// The figures its `reading_windows` caveats name.
fn thin(m: &Measurement) -> Vec<Figure> {
    let of = |c: &Caveat| match c {
        Caveat::ReadingWindows { reading, .. } => Some(*reading),
        _ => None,
    };
    m.caveats.iter().filter_map(of).collect()
}

#[test]
fn a_rate_read_from_under_a_tenth_of_its_windows_is_left_out() {
    // A jump every 8 s leaves no 10 s window clear, but the hour's last.
    let m = read(&hour(8.0, 0.95), vec![]);
    let c = m.coverage.rate;
    assert!(c.windows_used > 0 && c.too_few_for_rate(), "{c:?}");
    assert!(c.windows_in_span > 700, "{c:?}");
    assert_eq!(m.rate_s_per_day, None);
    assert_eq!(m.rate_window_median_s_per_day, None);
    assert_eq!((m.rate_p05, m.rate_p95), (None, None));
    let ses = m.confidence.expect("a watch heard");
    assert_eq!(ses.rate.se, None);
    // One 2 s window in four is cut: the others keep their figures.
    assert!(m.amplitude_deg.is_some() && ses.amplitude.se.is_some());
    assert_eq!(thin(&m), [Figure::Rate]);
}

#[test]
fn a_rate_read_from_under_60_percent_of_its_windows_is_grey() {
    let m = read(&hour(8.0, 0.8), vec![]);
    assert!(!m.coverage.rate.too_few_for_rate(), "{:?}", m.coverage.rate);
    assert!((m.rate_s_per_day.expect("a rate") - 5.0).abs() < 1.0);
    assert_eq!(thin(&m), [Figure::Rate]);
    // Cut for a fifth of it, it is as good as whole.
    let m = read(&hour(8.0, 0.2), vec![]);
    assert!(m.rate_s_per_day.is_some());
    assert_eq!(thin(&m), []);
}

/// A short reading has a window or two, and one jump can leave none of
/// them clear of a rate fitted on a good stretch: it stays, grey (Norm 262
/// on #4581).
#[test]
fn a_short_reading_with_one_jump_keeps_its_rate() {
    let mut log = hour(8.0, 0.0);
    log.jumps = vec![608.0];
    let breaks = with_jumps(vec![], &log.jumps);
    let m = measure_with_breaks(&log, None, &breaks, 600.0, 619.0);
    assert_eq!(m.coverage.rate.windows_used, 0, "{:?}", m.coverage.rate);
    let rate = m.rate_s_per_day.expect("a rate");
    assert!((rate - 5.0).abs() < 3.0, "{rate}");
    assert_eq!(thin(&m), [Figure::Rate]);
    assert_eq!(crate::measure::no_rate(&m.caveats), None);
}

/// The amplitude and the beat error count their own 2 s windows so too.
#[test]
fn a_2_s_window_cut_by_a_jump_nothing_lists_counts() {
    let m = read(&hour(4.0, 1.0), vec![]);
    let c = m.coverage.amplitude;
    assert_eq!((c.windows_used, c.windows_in_span), (900, 1800));
    assert_eq!(m.coverage.beat_error, c);
    assert_eq!(
        thin(&m),
        [Figure::Rate, Figure::Amplitude, Figure::BeatError]
    );
    assert!(m.amplitude_deg.is_some() && m.beat_error_unlock_ms.is_some());
    let m = read(&hour(2.0, 0.95), vec![]);
    assert!(
        m.coverage.amplitude.windows_used < 180,
        "{:?}",
        m.coverage.amplitude
    );
    assert_eq!((m.amplitude_deg, m.beat_error_unlock_ms), (None, None));
}

/// What is listed or masked is not there to read: a cycled run's turns,
/// a pause whose length is known, one within 5 s of a jump, or a mask
/// grey nothing, however much of the hour they take.
#[test]
fn a_listed_break_or_a_mask_stays_out_of_the_count() {
    let log = hour(20.0, 1.0);
    let at = |gap_s: f64, off: f64| -> Vec<Break> {
        let b = |&t: &f64| Break {
            audio_s: t + off,
            gap_s,
        };
        log.jumps.iter().map(b).collect()
    };
    let unlisted = read(&log, vec![]);
    assert_eq!(thin(&unlisted), [Figure::Rate]);
    let mut turned = log.clone();
    turned.jumps.clear();
    for (what, log, listed) in [
        ("a turn, of no length", &turned, at(0.0, 0.0)),
        ("a pause", &turned, at(1.5, 0.0)),
        ("a pause the beats jump at", &log, at(1.5, 3.0)),
    ] {
        let m = read(log, listed);
        assert_eq!(thin(&m), [], "{what}: {:?}", m.coverage);
        // It cut the 10 s windows all the same.
        assert!(
            m.coverage.rate.windows_used < 400,
            "{what}: {:?}",
            m.coverage
        );
    }
    let masks: Vec<(f64, f64)> = log.jumps.iter().map(|&t| (t - 0.5, t + 0.5)).collect();
    let breaks = with_jumps(vec![], &log.jumps);
    let mut masked = measure_masked(&turned, None, &[], &masks, 0.0, HOUR_S);
    assert_eq!(thin(&masked), [], "{:?}", masked.coverage);
    // Nor does a jump inside a mask count.
    masked = measure_masked(&log, None, &breaks, &masks, 0.0, HOUR_S);
    assert_eq!(thin(&masked), [], "{:?}", masked.coverage);
}

/// `long` gives no rate where the take's whole reading gives none, and
/// says why in the same words; its amplitude keeps the same floor.
#[test]
fn a_long_run_gives_no_rate_where_the_reading_gives_none() {
    let cfg = crate::longterm::LongConfig::default();
    let long = |log: &BeatLog| {
        let breaks = with_jumps(vec![], &log.jumps);
        crate::longrun::read_take(log, None, &breaks, false, Some(log.bph), &cfg)
    };
    let log = hour(8.0, 0.95);
    let (run, m) = (long(&log), read(&log, vec![]));
    assert!(run.rate_withheld());
    assert_eq!(run.rate_s_per_day(), None);
    assert!(run.overall_json()["rate_s_per_day"].is_null());
    assert_eq!((run.rate_p05, run.rate_p95), (None, None));
    assert!(run.slices.iter().all(|s| s.rate_s_per_day.is_none()));
    assert!(run.rate_components.is_empty());
    let said = m
        .caveats
        .iter()
        .find(|c| matches!(c, Caveat::ReadingWindows { .. }));
    assert_eq!(
        run.no_rate_text(Some(log.bph)),
        said.expect("the caveat").long(None)
    );
    assert!(run.amplitude_deg.is_some());
    // A grey rate is given, and a run of 2 s windows cut gives no amplitude.
    assert!(long(&hour(8.0, 0.8)).rate_s_per_day().is_some());
    let run = long(&hour(2.0, 0.95));
    assert_eq!((run.amplitude_deg, run.beat_error_unlock_ms), (None, None));
}

/// A sound joined from pieces no longer than a rate window, each long
/// enough to fit: `analyze` gives no rate, as `session` gives none of the
/// same sound, and one with half of it whole keeps its rate.
#[test]
fn a_sound_joined_from_short_pieces_gives_no_rate() {
    let watch = crate::synth::SynthConfig {
        duration_s: 160.0,
        ..Default::default()
    };
    let whole = crate::synth::generate(&watch, |_| 270.0, |_| 0.0);
    let fs = whole.sample_rate as usize;
    // 10.5 s pieces, 40 ms of the sound left out between each, over
    // `cut_s`.
    let joined = |cut_s: usize| {
        let mut audio = whole.clone();
        let (cut, rest) = whole.samples.split_at(cut_s * fs);
        audio.samples = cut
            .chunks(fs * 21 / 2)
            .flat_map(|p| &p[..p.len() - fs / 25])
            .copied()
            .collect();
        audio.samples.extend_from_slice(rest);
        audio
    };
    let cfg = crate::analysis::AnalysisConfig::default();
    let stream = crate::stream::StreamConfig::default();
    for (cut_s, given) in [(160, false), (63, true)] {
        let audio = joined(cut_s);
        let s = crate::analysis::analyze(&audio, &cfg).summary;
        let log = crate::stream::analyze_samples(&audio.samples, audio.sample_rate, &stream);
        assert!(log.jumps.len() >= cut_s / 11 - 2, "{:?}", log.jumps);
        let breaks = with_jumps(vec![], &log.jumps);
        let m = measure_with_breaks(&log, None, &breaks, 0.0, log.duration_s);
        assert_eq!(m.rate_s_per_day.is_some(), given, "{:?}", m.coverage);
        assert!(s.watch_heard && s.overall.is_some());
        assert_eq!(s.gives_rate(), given, "{:?}", s.caveats);
        assert_eq!(s.rate_s_per_day.is_some(), given);
        assert_eq!(s.rate_p05.is_some(), given);
        let said = crate::measure::no_rate(&s.caveats);
        assert_eq!(said, crate::measure::no_rate(&m.caveats));
        let doc = crate::analyze_doc::body(&s, Some((3.0, "stored"))).unwrap();
        for rate in [&doc["rate_s_per_day"], &doc["overall"]["rate_s_per_day"]] {
            assert_eq!(rate.is_number(), given, "{rate}");
        }
        assert_eq!(doc["bph_measured"].is_number(), given);
    }
}

/// With one side silent hardly a 10 s window has good beats all through it,
/// but the one line through the other side's reads true: `session`,
/// `analyze` and `long` give the rate, `session`'s grey (Norm 268 on #4407,
/// Norm 262 on #4590).
#[test]
fn a_watch_with_one_side_silent_keeps_its_rate() {
    let watch = crate::synth::SynthConfig {
        rate_s_per_day: 12.0,
        duration_s: 120.0,
        snr_db: 17.0,
        seed: 1,
        ..Default::default()
    };
    let mut audio = crate::synth::generate(&watch, |_| 270.0, |_| 0.0);
    let mut stream = crate::stream::StreamConfig::default();
    stream.analysis.bph = Some(watch.bph);
    let heard = crate::stream::analyze_samples(&audio.samples, audio.sample_rate, &stream);
    // The quiet before each Tock in its place.
    let at = |t: f64| (t * f64::from(audio.sample_rate)) as usize;
    let long = at(0.08);
    for b in heard.beats.iter().filter(|b| b.index.rem_euclid(2) == 1) {
        let lo = at(b.time - 0.018);
        if lo >= long && lo + long <= audio.samples.len() {
            audio.samples.copy_within(lo - long..lo, lo);
        }
    }
    let log = crate::stream::analyze_samples(&audio.samples, audio.sample_rate, &stream);
    let m = crate::session::measure(&log, None, 0.0, log.duration_s);
    assert!(m.coverage.rate.too_few_for_rate(), "{:?}", m.coverage);
    assert!(thin(&m).contains(&Figure::Rate));
    let s = crate::analysis::analyze(&audio, &stream.analysis).summary;
    let cfg = crate::longterm::LongConfig::default();
    let run = crate::longrun::read_take(&log, None, &[], false, Some(log.bph), &cfg);
    for rate in [m.rate_s_per_day, s.rate_s_per_day, run.rate_s_per_day()] {
        assert!((rate.expect("a rate") - 12.0).abs() < 1.0, "{rate:?}");
    }
    for caveats in [&s.caveats, &run.caveats] {
        assert_eq!(crate::measure::no_rate(caveats), None);
    }
}
