//! A watch beating at another rate than the one it is read at is no
//! watch at that rate, though every few places of the grid hold one of
//! its beats (#2656, #2843); a rate set far from the watch's says the
//! rate heard on a take's reading too (#2338).

use std::path::{Path, PathBuf};
use timegrapher_core::analysis::AnalysisConfig;
use timegrapher_core::audio::{write_wav, Audio};
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::{no_watch_reason_in, no_watch_said, Caveat, NoWatchReason};
use timegrapher_core::session::{self, Manifest, RecordingEntry};
use timegrapher_core::stream::{analyze_file, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::take::{self, EntrySettings, Given};

/// A synth watch at `bph`, `snr_db`, its noise from `seed`, `duration_s`
/// long, running `rate` s/d.
fn watch(bph: u32, snr_db: f64, seed: u64, duration_s: f64, rate: f64) -> Audio {
    let c = SynthConfig {
        duration_s,
        bph,
        snr_db,
        seed,
        rate_s_per_day: rate,
        ..Default::default()
    };
    generate(&c, |_| 280.0, |_| 0.0)
}

/// A folder of its own for `tag`, empty.
fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-skipped-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `audio` read at the set rate `bph` from 5 s to its end, as a take's
/// reading reads it.
fn read_at(audio: &Audio, bph: u32, tag: &str) -> session::Measurement {
    let dir = folder(tag);
    let p = dir.join("take.wav");
    write_wav(&p, audio).unwrap();
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(bph);
    let log = analyze_file(&p, &cfg, |_| {}).unwrap();
    let mut m = session::measure(&log, None, 5.0, log.duration_s);
    m.judge_lock(Some(bph), &log);
    std::fs::remove_dir_all(&dir).ok();
    m
}

/// A watch read at another standard rate whose grid every few places
/// holds one of its beats (Norm 66 on #2656: 3:4, 4:5 and 4:3) is no
/// watch at that rate: the beats skip places, so no rate, amplitude or
/// beat error is given. Before, 21,600 read at a set 28,800 was heard as
/// a watch at +5 s/d with a beat error from every fourth place.
#[test]
fn a_watch_read_at_another_standard_rate_is_no_watch() {
    for (bph, set) in [(21_600, 28_800), (14_400, 18_000), (28_800, 21_600)] {
        let m = read_at(
            &watch(bph, 26.0, 1, 60.0, 5.0),
            set,
            &format!("{bph}-{set}"),
        );
        assert!(!m.watch_heard, "{bph} read at {set}");
        assert_eq!(
            no_watch_reason_in(&m.caveats),
            Some(NoWatchReason::SkipsPlaces),
            "{bph} read at {set}"
        );
        assert_eq!(
            (m.rate_s_per_day, m.beat_error_ms, m.amplitude_deg),
            (None, None, None),
            "{bph} read at {set}"
        );
        // `analyze` gives the same verdict on the same sound, and names
        // the rate heard (Hugh 120 on #2904).
        let cfg = AnalysisConfig {
            bph: Some(set),
            ..Default::default()
        };
        let a = timegrapher_core::analysis::analyze(&watch(bph, 26.0, 1, 60.0, 5.0), &cfg).summary;
        assert!(!a.watch_heard, "analyze: {bph} read at {set}");
        assert_eq!(a.rate_s_per_day, None, "analyze: {bph} read at {set}");
        assert_eq!(a.bph_heard, Some(bph), "analyze: {bph} read at {set}");
        assert!(
            a.caveats.contains(&Caveat::SetRateDisagrees { heard: bph }),
            "analyze: {bph} read at {set}: {:?}",
            a.caveats
        );
        assert_eq!(
            no_watch_said(&a.caveats, a.jitter_us, a.bph_set),
            format!("Heard at {bph} bph, not at the beat rate set")
        );
    }
}

/// A watch read at two thirds of its rate fills every place of the grid, a
/// third of a beat early and late in turn, and was heard at the set rate
/// with figures that aren't its own, named at a rate no watch beats at
/// (#4345, Norm 263): 28,800 at a set 19,800 read -2,549 s/d and 19,213
/// bph (#3703). The whole take is now no watch at that rate, named at its
/// own rate or none, and is one watch: 95 s of it read as two.
#[test]
fn a_watch_read_at_two_thirds_of_its_rate_is_no_watch() {
    for (bph, set) in [(28_800, 19_800), (25_200, 17_280), (36_000, 25_200)] {
        let (at, audio) = (
            format!("{bph} read at {set}"),
            watch(bph, 24.0, 1, 95.0, 5.0),
        );
        let m = read_at(&audio, set, &format!("two-thirds-{bph}"));
        assert_eq!(
            no_watch_reason_in(&m.caveats),
            Some(NoWatchReason::SkipsPlaces),
            "{at}"
        );
        assert_eq!(
            (m.rate_s_per_day, m.beat_error_ms, m.amplitude_deg),
            (None, None, None),
            "{at}"
        );
        for c in &m.caveats {
            if let Caveat::SetRateDisagrees { heard } | Caveat::OtherRateHeard { heard, .. } = c {
                assert_eq!(*heard, bph, "{at}: {:?}", m.caveats);
            }
        }
        let split = |c: &Caveat| matches!(c, Caveat::OtherRateHeard { .. });
        assert!(!m.caveats.iter().any(split), "{at}: {:?}", m.caveats);
        let cfg = AnalysisConfig {
            bph: Some(set),
            ..Default::default()
        };
        let a = timegrapher_core::analysis::analyze(&audio, &cfg).summary;
        assert_eq!(a.rate_s_per_day, None, "analyze: {at}");
        assert_eq!(a.bph_heard, Some(bph), "analyze: {at}");
        // Live gives no figure once judged, and names no rate but the
        // watch's. At a set 25,200 it stops naming it after a minute, as
        // each pass numbers the beats back onto the set rate.
        let cfg = LiveConfig {
            analysis: cfg,
            ..Default::default()
        };
        let mut l = LiveAnalyzer::new(audio.sample_rate, cfg);
        let (mut named, mut read) = (0, 0);
        for (second, c) in audio.samples.chunks(audio.sample_rate as usize).enumerate() {
            l.push(c);
            if second < 12 {
                continue;
            }
            for average in [10.0, 60.0] {
                let r = l.reading(average);
                assert_eq!(r.rate_s_per_day, None, "live, {second} s: {at}");
                read += 1;
                for c in &r.caveats {
                    if let Caveat::SetRateDisagrees { heard } = c {
                        assert_eq!(*heard, bph, "live, {second} s: {at}");
                        named += 1;
                    }
                }
            }
        }
        assert!(
            named == read || set == 25_200,
            "live, {named} of {read}: {at}"
        );
    }
}

/// Live listening at a rate set wrong (a 21,600 watch, 28,800 picked on
/// the Calibre card) withholds the figures and names the rate to pick
/// instead, where the figures would be, every second once judged and at
/// 10 s and 60 s averages alike (Hugh 120 and Norm 142 on #2904).
#[test]
fn live_at_a_rate_set_wrong_names_the_rate_heard() {
    for (bph, set) in [(21_600, 28_800), (28_800, 21_600), (21_600, 18_000)] {
        let audio = watch(bph, 26.0, 1, 60.0, 5.0);
        let mut l = LiveAnalyzer::new(
            audio.sample_rate,
            LiveConfig {
                analysis: AnalysisConfig {
                    bph: Some(set),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        for (second, c) in audio.samples.chunks(audio.sample_rate as usize).enumerate() {
            l.push(c);
            if second < 10 {
                continue;
            }
            for average in [10.0, 60.0] {
                let r = l.reading(average);
                let at = format!("{bph} at {set}, {} s over {average} s", second + 1);
                assert_eq!(r.rate_s_per_day, None, "{at}");
                assert!(
                    r.caveats.contains(&Caveat::SetRateDisagrees { heard: bph }),
                    "{at}: {:?}",
                    r.caveats
                );
            }
        }
        if set == 18_000 {
            continue;
        }
        // Where the beats are judged at all, they skip places.
        let r = l.reading(10.0);
        assert_eq!(
            no_watch_reason_in(&r.caveats),
            Some(NoWatchReason::SkipsPlaces),
            "{bph} at {set}: {:?}",
            r.caveats
        );
        assert_eq!(r.rate_s_per_day, None, "{bph} at {set}");
        assert!(
            r.caveats.contains(&Caveat::SetRateDisagrees { heard: bph }),
            "{bph} at {set}: {:?}",
            r.caveats
        );
        assert_eq!(
            no_watch_said(&r.caveats, r.jitter_us, r.bph_set),
            format!("Heard at {bph} bph, not at the beat rate set")
        );
    }
}

/// Live names the guess, never the fit at the set rate over an alias,
/// where the guess is not beside the rate measured: a 28,800 watch at a
/// set 17,570 (5:3) and a 14,400 one at a set 18,000 (4:5), whose fits
/// read 17,894 and 18,288 and whose beats live hears at every place, are
/// named 28800 and 14400 every second from 11 s at every average
/// (Hugh 120 and Norm 142 on #2904 at 5cc5fdd).
#[test]
fn live_names_the_guess_where_the_rate_measured_is_an_alias() {
    for (bph, set) in [(28_800, 17_570), (14_400, 18_000)] {
        let audio = watch(bph, 26.0, 1, 60.0, 5.0);
        let mut l = LiveAnalyzer::new(
            audio.sample_rate,
            LiveConfig {
                analysis: AnalysisConfig {
                    bph: Some(set),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        for (second, c) in audio.samples.chunks(audio.sample_rate as usize).enumerate() {
            l.push(c);
            if second < 10 {
                continue;
            }
            for average in timegrapher_core::live::AVERAGES {
                let r = l.reading(average);
                let named: Vec<u32> = r
                    .caveats
                    .iter()
                    .filter_map(|c| match c {
                        Caveat::SetRateDisagrees { heard } => Some(*heard),
                        _ => None,
                    })
                    .collect();
                let at = format!("{bph} at {set}, {} s over {average} s", second + 1);
                assert_eq!(named, [bph], "{at}");
            }
        }
    }
}

/// The same watches read at their own rate, set or on Auto, and across
/// the signal levels a watch is heard at, skip no place: the rule moves
/// no reading of a watch at the rate it is read at.
#[test]
fn a_watch_read_at_its_own_rate_skips_no_place() {
    for bph in [14_400, 18_000, 21_600, 28_800, 36_000] {
        for snr_db in [12.0, 30.0] {
            let m = read_at(
                &watch(bph, snr_db, 2, 40.0, 5.0),
                bph,
                &format!("own-{bph}-{snr_db}"),
            );
            assert!(m.watch_heard, "{bph} at {snr_db} dB");
            assert!(m.rate_s_per_day.is_some(), "{bph} at {snr_db} dB");
        }
    }
}

/// A Positions Test take on Auto whose Dial Up is a 28,800 watch and
/// whose Crown Up is a 21,600 one at 12 to 16 dB (Walter 137 on #2843):
/// Crown Up gives no figures and names the rate heard, as #2448 does for
/// a position with no watch at the take's rate. Before, at 15 and 16 dB
/// it read +4.9 s/d with a 12.50 ms beat error (one 28,800 half-period).
#[test]
fn a_position_at_another_rate_names_the_rate_heard() {
    for snr_db in [12.0, 13.0, 15.0, 16.0] {
        let dir = folder(&format!("positions-{snr_db}"));
        let mut a = watch(28_800, 30.0, 1, 83.4, 5.0);
        a.samples
            .extend(watch(21_600, snr_db, 1, 83.4, 5.0).samples);
        write_wav(&dir.join("take.wav"), &a).unwrap();
        let entry = |position: &str, start_s: f64, end_s: f64| RecordingEntry {
            file: "take.wav".into(),
            position: Some(position.into()),
            start_s: Some(start_s),
            end_s: Some(end_s),
            ..Default::default()
        };
        let m = Manifest {
            recordings: vec![entry("DU", 20.0, 80.0), entry("CU", 103.4, 163.4)],
            ..Default::default()
        };
        let s = EntrySettings {
            stream: take::stream_settings(&m, None, Given::default()),
            card_clock: false,
            settle_s: None,
        };
        let read = |e: &RecordingEntry| {
            take::measure_entry(&dir, &m, e, &s, |_| Ok(None), |_| Ok(None))
                .unwrap()
                .measurement
        };
        let du = read(&m.recordings[0]);
        assert!(du.watch_heard && du.rate_s_per_day.is_some(), "{snr_db} dB");
        let cu = read(&m.recordings[1]);
        assert!(!cu.watch_heard, "{snr_db} dB");
        assert_eq!(
            (cu.rate_s_per_day, cu.beat_error_ms),
            (None, None),
            "{snr_db} dB"
        );
        assert!(
            cu.caveats
                .iter()
                .any(|c| matches!(c, Caveat::OtherRateHeard { heard: 21_600, .. })),
            "{snr_db} dB: {:?}",
            cu.caveats
        );
        assert_eq!(
            session::no_regular_beat_in(&cu, None),
            "Heard at 21600 bph, not at the test's beat rate"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// A rate set out of reach of the watch's (18,000 set; the watch beats
/// at 17,571, read at it −2,059 s/d, #2338) says the beat rate heard on
/// a take's reading, as `analyze` says it: the caveat
/// `set_rate_disagrees`, which the app shows in its status bar. The s/d
/// read at the set rate stays (Norm 73 on #2326). At the watch's own
/// rate it says nothing.
#[test]
fn a_takes_reading_says_a_set_rate_disagrees() {
    let off = read_at(&watch(18_000, 30.0, 1, 40.0, -2059.0), 18_000, "disagrees");
    assert!(off.watch_heard);
    assert!(
        off.rate_s_per_day.is_some_and(|r| (r + 2059.0).abs() < 5.0),
        "{:?}",
        off.rate_s_per_day
    );
    assert!(
        off.caveats
            .contains(&Caveat::SetRateDisagrees { heard: 17_571 }),
        "{:?}",
        off.caveats
    );
    let own = read_at(&watch(18_000, 30.0, 1, 40.0, 5.0), 18_000, "agrees");
    assert!(!own
        .caveats
        .iter()
        .any(|c| matches!(c, Caveat::SetRateDisagrees { .. })));
    // A take's entry read at a rate set in its session file says it too.
    let dir = folder("disagrees-entry");
    write_wav(
        &dir.join("take.wav"),
        &watch(18_000, 30.0, 1, 40.0, -2059.0),
    )
    .unwrap();
    let m = Manifest {
        bph: Some(18_000),
        recordings: vec![RecordingEntry {
            file: "take.wav".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let s = EntrySettings {
        stream: take::stream_settings(&m, None, Given::default()),
        card_clock: false,
        settle_s: Some(0.0),
    };
    let read = take::measure_entry(&dir, &m, &m.recordings[0], &s, |_| Ok(None), |_| Ok(None))
        .unwrap()
        .measurement;
    assert!(
        read.caveats
            .contains(&Caveat::SetRateDisagrees { heard: 17_571 }),
        "{:?}",
        read.caveats
    );
    std::fs::remove_dir_all(&dir).ok();
    let _: &Path = &dir;
}

/// The reason's words, said where the figures would be and under them
/// (Hugh 120 on #2904), where no rate heard is named; its JSON reason is
/// `skips_places`.
#[test]
fn skipped_places_are_worded_as_regular_beats_at_another_rate() {
    use timegrapher_core::measure::no_watch_text;
    let r = NoWatchReason::SkipsPlaces;
    assert_eq!(
        no_watch_text(r, Some(299.0), Some(28_800)),
        "No regular beat found at this beat rate (the beats found don't come when its beats \
         would, as with a watch beating at another rate)"
    );
    assert_eq!(
        r.why_text().unwrap(),
        "A watch read at its own beat rate is heard at every beat that rate expects, when it \
         expects it. Here the beats found come at only some of them, or a third of a beat early \
         and late in turn, as a watch beating at another rate does when read at this one. No \
         rate, amplitude or beat error is shown then, since those figures would not be this \
         watch's."
    );
    assert_eq!(serde_json::to_value(r).unwrap(), "skips_places");
}

/// A watch at the rate read at beside a clock ticking once a second, as
/// loud as the watch's drop (Vernon 183 on #2904): the tick falls at one
/// place of one side's cycle, never the watch's beats skipping places, so
/// the watch is heard with its own figures (+5 s/d, 0.4 ms, 280° by
/// construction), at the rate set and on Auto; and at the rate set at
/// the phases of the tick that skipped places on one side.
#[test]
fn a_clock_ticking_beside_the_watch_skips_no_place() {
    // The review's cases, and the phases a scan of 25 per beat found
    // skipping before both sides were asked for.
    for (case, (bph, at_s)) in [
        (18_000, 0.048),
        (21_600, 0.040),
        (28_800, 0.040),
        (18_000, 0.2 * 18.0 / 25.0),
        (21_600, 3600.0 / 21_600.0 * 5.0 / 25.0),
        (21_600, 3600.0 / 21_600.0 * 20.0 / 25.0),
    ]
    .into_iter()
    .enumerate()
    {
        let c = SynthConfig {
            duration_s: 40.0,
            bph,
            snr_db: 26.0,
            seed: 3,
            rate_s_per_day: 5.0,
            ..Default::default()
        };
        let mut a = generate(&c, |_| 280.0, |_| 0.0);
        let clean = generate(&SynthConfig { snr_db: 200.0, ..c }, |_| 280.0, |_| 0.0);
        let peak = clean.samples.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
        let fs = f64::from(a.sample_rate);
        let mut t0 = at_s;
        while t0 < c.duration_s {
            let i0 = (t0 * fs) as usize;
            for k in 0..(0.008 * fs) as usize {
                let t = k as f64 / fs;
                let click = f64::from(peak)
                    * (-t / 0.001).exp()
                    * (2.0 * std::f64::consts::PI * 3000.0 * t).sin();
                if let Some(s) = a.samples.get_mut(i0 + k) {
                    *s += click as f32;
                }
            }
            t0 += 1.0;
        }
        // At the scan's phases Auto locks at twice the watch's rate, which
        // main reads with a beat error of several ms and no amplitude: no
        // watch at that rate is the truth there (#2907 is Auto's lock).
        let sets = if case < 3 {
            vec![Some(bph), None]
        } else {
            vec![Some(bph)]
        };
        for set in sets {
            let cfg = AnalysisConfig {
                bph: set,
                ..Default::default()
            };
            let s = timegrapher_core::analysis::analyze(&a, &cfg).summary;
            assert_ne!(
                no_watch_reason_in(&s.caveats),
                Some(NoWatchReason::SkipsPlaces),
                "{bph} set {set:?}"
            );
        }
        // The review's cases keep main's figures; at the other phases the
        // tick moves the rate itself, as on main.
        if case >= 3 {
            continue;
        }
        let s = timegrapher_core::analysis::analyze(
            &a,
            &AnalysisConfig {
                bph: Some(bph),
                ..Default::default()
            },
        )
        .summary;
        assert!(s.watch_heard, "{bph}: {:?}", s.caveats);
        let rate = s.rate_s_per_day.expect("a rate");
        assert!((rate - 5.0).abs() < 1.5, "{bph}: {rate}");
    }
}

/// A watch at 14,400 bph beside a loud clock ticking once a second, at 5
/// times the watch's noiseless peak, from 0.08 s (Vernon 183 on #2904,
/// 0cabaa2): the tick falls once every 2 swings, at one place of one
/// side's cycle of 2, half that side's places, and so at 2 of its cycle
/// of 4. One side alone is not judged there, so read at a set 14,400 the
/// watch keeps its own figures by construction: +5.006 s/d, 0.4 ms from the
/// unlock and 280°. The drop's beat error is withheld while the clock takes
/// half of one side, as noise in a silent side's place can be as many and as
/// steady (Norm 268 on #4407); over 2 minutes the clock drifts off the
/// beats, and it is given: 0.400 ms.
#[test]
fn a_clock_ticking_beside_a_14400_watch_keeps_its_figures() {
    for (duration_s, drop_ms) in [(40.0, None), (120.0, Some(0.400))] {
        let c = SynthConfig {
            duration_s,
            bph: 14_400,
            snr_db: 26.0,
            seed: 3,
            rate_s_per_day: 5.0,
            ..Default::default()
        };
        let mut a = generate(&c, |_| 280.0, |_| 0.0);
        let clean = generate(&SynthConfig { snr_db: 200.0, ..c }, |_| 280.0, |_| 0.0);
        let loud = 5.0 * f64::from(clean.samples.iter().fold(0.0_f32, |m, &s| m.max(s.abs())));
        let fs = f64::from(a.sample_rate);
        for tick in 0..duration_s as usize {
            let i0 = ((0.08 + tick as f64) * fs) as usize;
            for (k, s) in a
                .samples
                .iter_mut()
                .skip(i0)
                .take((0.008 * fs) as usize)
                .enumerate()
            {
                let t = k as f64 / fs;
                *s +=
                    (loud * (-t / 0.001).exp() * (std::f64::consts::TAU * 3000.0 * t).sin()) as f32;
            }
        }
        let cfg = AnalysisConfig {
            bph: Some(14_400),
            ..Default::default()
        };
        let s = timegrapher_core::analysis::analyze(&a, &cfg).summary;
        assert!(s.watch_heard, "{:?}", s.caveats);
        let rate = s.rate_s_per_day.expect("a rate");
        let drop = s.overall.and_then(|o| o.beat_error_ms);
        let unlock = s.beat_error_unlock_ms.expect("the unlock's beat error");
        let amp = s.amplitude_deg.expect("an amplitude");
        assert!((rate - 5.006).abs() < 0.01, "{rate}");
        assert!((unlock.abs() - 0.400).abs() < 0.02, "{unlock}");
        assert_eq!(
            drop.is_some(),
            drop_ms.is_some(),
            "{duration_s} s: {drop:?}"
        );
        if let (Some(d), Some(true_ms)) = (drop, drop_ms) {
            let true_ms: f64 = true_ms;
            assert!((d.abs() - true_ms).abs() < 0.005, "{d}");
        }
        assert!((amp - 280.0).abs() < 0.5, "{amp}");
    }
}

/// A watch beating at 17,571 bph (18,000 at −2,059 s/d) at a set 18,000 is
/// named at the rate measured, 17,571, on every surface: live every second
/// from 20 s at 10 s and 60 s averages, `analyze`, and a take's reading
/// as it reopens; never the guess 17,280, at which it would read about
/// +1,370 s/d (Norm 142 on #2904, #2918). Its beats fall on every place
/// of 18,000's, so the fit there is the watch's own. Where the beats skip
/// places, the guess names the rate (21,600 at a set 28,800, above).
#[test]
fn the_rate_measured_is_named_where_the_beats_hold_every_place() {
    for (snr_db, secs) in [(30.0, 40.0), (26.0, 60.0), (26.0, 90.0)] {
        let audio = watch(18_000, snr_db, 1, secs, -2059.0);
        let at = format!("{snr_db} dB, {secs} s");
        let mut l = LiveAnalyzer::new(
            audio.sample_rate,
            LiveConfig {
                analysis: AnalysisConfig {
                    bph: Some(18_000),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        for (second, c) in audio.samples.chunks(audio.sample_rate as usize).enumerate() {
            l.push(c);
            if second + 1 < 20 {
                continue;
            }
            for average in [10.0, 60.0] {
                let r = l.reading(average);
                assert!(
                    r.caveats
                        .contains(&Caveat::SetRateDisagrees { heard: 17_571 }),
                    "live, {at}, {} s over {average} s: {:?}",
                    second + 1,
                    r.caveats
                );
            }
        }
        let cfg = AnalysisConfig {
            bph: Some(18_000),
            ..Default::default()
        };
        let a = timegrapher_core::analysis::analyze(&audio, &cfg).summary;
        assert_eq!(a.bph_heard, Some(17_571), "analyze, {at}: {:?}", a.caveats);
        let m = read_at(&audio, 18_000, &format!("measured-{secs}"));
        assert!(
            m.caveats
                .contains(&Caveat::SetRateDisagrees { heard: 17_571 }),
            "take, {at}: {:?}",
            m.caveats
        );
    }
    // The order in the one rule: the guess only where the beats are not
    // known to hold every place.
    use timegrapher_core::set_rate::disagrees_with;
    let m = Some(17_570.6);
    let verdict = (true, false);
    let both = |every| {
        disagrees_with(
            Some(18_000),
            verdict,
            every,
            Some(17_280),
            Some(-2_059.0),
            m,
        )
    };
    assert_eq!(both(true), Some(17_571));
    assert_eq!(both(false), Some(17_280));
}

/// The `analyze/3` document, which agents and MCP read, names the rate
/// heard as the text does: 21,600 read at a set 28,800 gives `bph_heard`
/// 21600, the caveat `set_rate_disagrees` naming it, and no figures
/// (Max 121 on #2904).
#[test]
fn the_analyze_document_names_the_rate_heard() {
    let cfg = AnalysisConfig {
        bph: Some(28_800),
        ..Default::default()
    };
    let s = timegrapher_core::analysis::analyze(&watch(21_600, 26.0, 1, 60.0, 5.0), &cfg).summary;
    let doc = timegrapher_core::analyze_doc::body(&s, None).unwrap();
    assert_eq!(doc["watch_heard"], false, "{doc}");
    assert_eq!(doc["bph_heard"], 21_600, "{doc}");
    assert!(doc["rate_s_per_day"].is_null(), "{doc}");
    let caveats = doc["caveats"].as_array().unwrap();
    assert!(
        caveats
            .iter()
            .any(|c| c["code"] == "set_rate_disagrees" && c["heard"] == 21_600),
        "{doc}"
    );
    assert!(
        caveats
            .iter()
            .any(|c| c["code"] == "no_watch" && c["reason"] == "skips_places"),
        "{doc}"
    );
}

/// [`read_masked`] with nothing masked.
fn read_entry(
    audio: &Audio,
    bph: Option<u32>,
    settle_s: f64,
    entries: usize,
) -> session::Measurement {
    read_masked(audio, bph, settle_s, entries, &[])
}

/// `audio` read as the first of a take's `entries` positions, set to
/// `bph`, settling `settle_s` and with `masked` left out: the measurement
/// `session` and `record` give it.
fn read_masked(
    audio: &Audio,
    bph: Option<u32>,
    settle_s: f64,
    entries: usize,
    masked: &[[f64; 2]],
) -> session::Measurement {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = folder(&format!("entry-{n}"));
    write_wav(&dir.join("take.wav"), audio).unwrap();
    let entry = RecordingEntry {
        file: "take.wav".into(),
        masked: masked.to_vec(),
        ..Default::default()
    };
    let m = Manifest {
        bph,
        recordings: vec![entry; entries],
        ..Default::default()
    };
    let s = EntrySettings {
        stream: take::stream_settings(&m, None, Given::default()),
        card_clock: false,
        settle_s: Some(settle_s),
    };
    let e = &m.recordings[0];
    let read = take::measure_entry(&dir, &m, e, &s, |_| Ok(None), |_| Ok(None)).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    read.measurement
}

/// The beat rate `m`'s caveat `set_rate_disagrees` names.
fn rate_named(m: &session::Measurement) -> Option<u32> {
    m.caveats.iter().find_map(|c| match c {
        Caveat::SetRateDisagrees { heard } => Some(*heard),
        _ => None,
    })
}

/// A take of `samples` at 48 kHz.
fn take_of(samples: Vec<f32>) -> Audio {
    Audio {
        samples,
        sample_rate: 48_000,
    }
}

/// A take read alone at a wrong beat rate, with no watch heard, names the
/// rate heard (#3472): a 21,600 bph watch at a set 28,800, over the whole
/// take and over the 15 s left after settling. At its own rate and on
/// Auto it names none, nor where a watch is heard at the rate set.
#[test]
fn a_take_read_alone_at_a_wrong_rate_names_the_rate_heard() {
    let w = watch(21_600, 26.0, 1, 35.0, 5.0);
    for settle_s in [0.0, 20.0] {
        let m = read_entry(&w, Some(28_800), settle_s, 1);
        assert!(!m.watch_heard, "{settle_s}");
        assert_eq!(rate_named(&m), Some(21_600), "{settle_s}: {:?}", m.caveats);
        assert_eq!(
            session::no_regular_beat_in(&m, Some(28_800)),
            "Heard at 21600 bph, not at the beat rate set"
        );
        for bph in [Some(21_600), None] {
            let m = read_entry(&w, bph, settle_s, 1);
            assert!(m.watch_heard, "{bph:?}");
            assert_eq!(rate_named(&m), None, "{bph:?}");
        }
    }
    let m = read_entry(&watch(28_800, 26.0, 1, 35.0, 0.0), Some(14_400), 0.0, 1);
    assert!(m.watch_heard);
    assert_eq!(rate_named(&m), None, "{:?}", m.caveats);
}

/// A take of minutes at a wrong beat rate is refused as a short one is, by
/// `session` and `analyze` alike, and names the rate heard (#4335). The
/// beats that fit the rate set move to another place with each chunk of
/// the take, so together they fill every place; and at a set 25,200 they
/// hold one place of 7. Before, this 28,800 watch at +5 s/d read +91.9 s/d
/// at a set 17,280 and -41.0 s/d at 25,200. At its own rate it keeps its
/// figures.
#[test]
fn a_long_take_at_a_wrong_rate_names_the_rate_heard() {
    let bph = 28_800;
    let w = watch(bph, 26.0, 4, 300.0, 5.0);
    for set in [17_280, 25_200] {
        let m = read_entry(&w, Some(set), 0.0, 1);
        let at = format!("{bph} at {set}: {:?}", m.caveats);
        assert!(!m.watch_heard, "{at}");
        assert_eq!((m.rate_s_per_day, m.beat_error_ms), (None, None), "{at}");
        assert_eq!(rate_named(&m), Some(bph), "{at}");
        assert_eq!(
            session::no_regular_beat_in(&m, Some(set)),
            format!("Heard at {bph} bph, not at the beat rate set")
        );
        let cfg = AnalysisConfig {
            bph: Some(set),
            ..Default::default()
        };
        let a = timegrapher_core::analysis::analyze(&w, &cfg).summary;
        assert_eq!((a.watch_heard, a.rate_s_per_day), (false, None), "{at}");
        assert_eq!(a.bph_heard, Some(bph), "{at}");
    }
    let own = read_entry(&w, Some(bph), 0.0, 1);
    assert!((own.rate_s_per_day.unwrap() - 5.0).abs() < 1.0);
    assert_eq!(rate_named(&own), None, "{:?}", own.caveats);
}

/// The rate named is heard in the first 60 s of the stretch read, not
/// before it and not later, and only for a take read alone: one of
/// several positions says it was heard at another rate than its test's
/// (Vernon 412 on #3516). Sound masked by hand counts for nothing: a take
/// settling 20 s, loud noise masked from 22 to 34 s, is named its rate.
#[test]
fn the_rate_named_is_heard_in_the_stretch_read() {
    let w = watch(21_600, 26.0, 1, 30.0, 0.0);
    let mut two = watch(18_000, 26.0, 1, 28.0, 0.0).samples;
    two.extend(&w.samples[..15 * 48_000]);
    let m = read_entry(&take_of(two), Some(28_800), 30.0, 1);
    assert_eq!(rate_named(&m), Some(21_600), "{:?}", m.caveats);
    let mut late = timegrapher_core::edge_takes::silence(65.0, 1);
    late.extend(&w.samples);
    let m = read_entry(&take_of(late), Some(28_800), 0.0, 1);
    assert_eq!(rate_named(&m), None, "{:?}", m.caveats);
    let mut noisy = watch(21_600, 26.0, 1, 45.0, 5.0);
    let mut rng = timegrapher_core::synth::Rng::new(1);
    for s in &mut noisy.samples[22 * 48_000..34 * 48_000] {
        *s = (0.8 * (rng.next_f64() - 0.5)) as f32;
    }
    let m = read_masked(&noisy, Some(28_800), 20.0, 1, &[[22.0, 34.0]]);
    assert_eq!(rate_named(&m), Some(21_600), "{:?}", m.caveats);
    let m = read_entry(&w, Some(28_800), 0.0, 2);
    assert_eq!(rate_named(&m), None, "{:?}", m.caveats);
    assert_eq!(position_rate(&m), Some(21_600), "{:?}", m.caveats);
}

/// The rate `m`'s caveat `other_rate_heard` names, one of a test's
/// positions'.
fn position_rate(m: &session::Measurement) -> Option<u32> {
    m.caveats.iter().find_map(|c| match c {
        Caveat::OtherRateHeard { heard, .. } => Some(*heard),
        _ => None,
    })
}

/// One of a test's positions with a watch too quiet to read, set to its
/// own rate, is told no other one: listening locks on to 43,200 or 72,000
/// in its noise (#3518). Over seeds 1 to 4 of four beat rates.
#[test]
fn a_position_too_quiet_to_read_names_no_rate() {
    let mut wrong = Vec::new();
    for bph in [18_000, 21_600, 28_800, 36_000] {
        for seed in 1..5 {
            let m = read_entry(&watch(bph, 4.0, seed, 30.0, 0.0), Some(bph), 0.0, 2);
            assert!(!m.watch_heard, "{bph}, seed {seed}");
            wrong.extend(position_rate(&m).map(|n| format!("{bph}, seed {seed}: {n}")));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A position with a watch plain at 14 dB is still told its rate, where
/// the take is set to another (#3518).
#[test]
fn a_position_at_a_wrong_rate_names_the_rate_heard() {
    for (bph, set) in [(21_600, 28_800), (18_000, 21_600), (28_800, 36_000)] {
        let m = read_entry(&watch(bph, 14.0, 1, 30.0, 0.0), Some(set), 0.0, 2);
        assert!(!m.watch_heard, "{bph} at {set}");
        assert_eq!(position_rate(&m), Some(bph), "at {set}: {:?}", m.caveats);
    }
}

/// A 28,800 watch with one side silent all through and a 14,400 one give
/// the same beats at a set 28,800, so each is told that only every second
/// beat is heard, read alone or as one of a test's positions, and no rate,
/// though both read at 14,400 are a watch's. A 21,600 watch there is still
/// told its own (#4472, Norm 263).
#[test]
fn a_take_of_every_second_beat_names_no_rate() {
    let mut one_side = SynthConfig {
        duration_s: 40.0,
        bph: 28_800,
        snr_db: 28.0,
        seed: 1,
        ..Default::default()
    };
    one_side.odd_gains = Some([0.0; 3]);
    let one_side = generate(&one_side, |_| 280.0, |_| 0.0);
    let half = watch(14_400, 28.0, 1, 40.0, 0.0);
    let other = watch(21_600, 28.0, 1, 40.0, 0.0);
    for entries in [1, 2] {
        for (what, audio) in [("one side", &one_side), ("half the rate", &half)] {
            let m = read_entry(audio, Some(28_800), 0.0, entries);
            let at = format!("{what}, {entries} read: {:?}", m.caveats);
            let why = no_watch_reason_in(&m.caveats);
            assert_eq!(why, Some(NoWatchReason::EverySecondBeat), "{at}");
            assert_eq!((rate_named(&m), position_rate(&m)), (None, None), "{at}");
        }
        let m = read_entry(&other, Some(28_800), 0.0, entries);
        let named = rate_named(&m).or(position_rate(&m));
        assert_eq!(named, Some(21_600), "{entries} read: {:?}", m.caveats);
    }
}

/// A position's whole stretch is listened to, not its first 60 s: 90 s of
/// an 18,000 watch and then 180 s of a 21,600 one, set to 28,800, is told
/// 21,600 (Norm 262 on #3518).
#[test]
fn a_position_is_judged_over_its_whole_stretch() {
    let mut two = watch(18_000, 26.0, 1, 90.0, 0.0).samples;
    two.extend(watch(21_600, 26.0, 2, 180.0, 0.0).samples);
    let m = read_entry(&take_of(two), Some(28_800), 0.0, 2);
    assert!(!m.watch_heard);
    assert_eq!(position_rate(&m), Some(21_600), "{:?}", m.caveats);
}

/// Sound masked by hand in a position is not listened to: 40 s of an
/// 18,000 watch masked, then 25 s of a 21,600 one, set to 28,800, is told
/// 21,600 (Vernon 412 on #3516).
#[test]
fn a_positions_masked_sound_names_no_rate() {
    let mut two = watch(18_000, 26.0, 1, 40.0, 0.0).samples;
    two.extend(watch(21_600, 26.0, 2, 25.0, 0.0).samples);
    let two = take_of(two);
    let named = |masked: &[[f64; 2]]| {
        let m = read_masked(&two, Some(28_800), 0.0, 2, masked);
        assert!(!m.watch_heard);
        position_rate(&m)
    };
    assert_eq!(named(&[[0.0, 40.0]]), Some(21_600));
    assert_eq!(named(&[]), Some(18_000), "nothing masked");
}

/// With no watch to read, no rate is named, though listening locks on to
/// one now and then: hiss, a watch too quiet to read at its own rate
/// (Norm 262 on #3516), and hiss with taps at random times, 5 and 10 a
/// second, as from tools on the bench (Max 100 on #3516).
#[test]
fn a_take_with_no_watch_to_read_names_no_rate() {
    let hiss = || timegrapher_core::edge_takes::silence(40.0, 1);
    let taps = |a_second: f64, seed: u64| {
        let mut samples = hiss();
        let mut rng = timegrapher_core::synth::Rng::new(seed);
        let mut t = 0.0;
        loop {
            t -= rng.next_f64().max(1e-9).ln() / a_second;
            let from = (t * 48_000.0) as usize;
            if from >= samples.len() {
                return samples;
            }
            for (k, s) in samples[from..].iter_mut().take(480).enumerate() {
                let t = k as f64 / 48_000.0;
                let tap = (-t / 0.001).exp() * (std::f64::consts::TAU * 3000.0 * t).sin();
                *s += (0.2 * tap) as f32;
            }
        }
    };
    let mut takes = vec![
        ("hiss".to_string(), take_of(hiss())),
        ("faint".to_string(), watch(28_800, 4.0, 1, 30.0, 0.0)),
    ];
    for a_second in [5.0, 10.0] {
        for seed in 1..4 {
            takes.push((
                format!("{a_second} taps, {seed}"),
                take_of(taps(a_second, seed)),
            ));
        }
    }
    let mut wrong = Vec::new();
    for (at, audio) in &takes {
        let m = read_entry(audio, Some(28_800), 0.0, 1);
        assert!(!m.watch_heard, "{at}");
        wrong.extend(rate_named(&m).map(|n| format!("{at}: {n}")));
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
