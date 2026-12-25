//! A reading whose every amplitude side reads outside its gate (100° ×
//! lift / 70 to 380°) at the lift angle in use says why it gives no
//! amplitude (#2578): the `amplitude_out_of_range` caveat, in every reader, worded once in core.
//!
//! The watch is synthetic: 21,600 bph at 300° with a 36° lift, so its
//! unlock-to-drop time is about 6.4 ms, as short as a co-axial's. Read at
//! the default 52° that is about 433°, over the 380° gate on both sides in
//! every window, as a co-axial take with no lift known reads.

use timegrapher_core::amplitude::{AmplitudeWindow, Extra, MAX_AMPLITUDE_DEG};
use timegrapher_core::analysis::analyze;
use timegrapher_core::escapement::Escapement;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::{self, Caveat, OutOfRange, UnlockTooFaint};
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, BeatLog, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

const LIFT_DEG: f64 = 36.0;
const AMPLITUDE_DEG: f64 = 300.0;

fn audio() -> (u32, timegrapher_core::audio::Audio) {
    let cfg = SynthConfig {
        duration_s: 40.0,
        bph: 21_600,
        lift_deg: LIFT_DEG,
        ..Default::default()
    };
    (cfg.sample_rate, generate(&cfg, |_| AMPLITUDE_DEG, |_| 0.0))
}

fn stream_cfg(lift_deg: f64, escapement: Escapement) -> StreamConfig {
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(21_600);
    cfg.analysis.amplitude.lift_deg = lift_deg;
    cfg.analysis.amplitude.escapement = escapement;
    cfg
}

fn log_at(lift_deg: f64, escapement: Escapement) -> BeatLog {
    let (fs, audio) = audio();
    analyze_samples(&audio.samples, fs, &stream_cfg(lift_deg, escapement))
}

fn out_of_range(caveats: &[Caveat]) -> Vec<Caveat> {
    caveats
        .iter()
        .filter(|c| matches!(c, Caveat::AmplitudeOutOfRange { .. }))
        .copied()
        .collect()
}

/// Read at 52°, the saved take's reading, `analyze`, and live each give no
/// amplitude and say why; read at the watch's own 36°, each gives one and
/// says nothing of a range. A lever and a co-axial read alike.
#[test]
fn every_reader_says_why_an_out_of_range_amplitude_is_missing() {
    for escapement in [Escapement::SwissLever, Escapement::CoAxial] {
        for (lift, missing) in [(52.0, true), (LIFT_DEG, false)] {
            let at = format!("{escapement:?} at {lift}°");
            let log = log_at(lift, escapement);
            let m = session::measure(&log, None, 0.0, log.duration_s);
            assert!(m.watch_heard, "{at}");
            assert_eq!(m.amplitude_deg.is_none(), missing, "session {at}");
            let said = out_of_range(&m.caveats);
            assert_eq!(said.len(), usize::from(missing), "session {at}: {said:?}");
            if let [Caveat::AmplitudeOutOfRange(c)] = said[..] {
                // Both sides in every window, so twice as many sides.
                assert!(c.windows > 10, "{c:?}");
                assert_eq!(c.sides, 2 * c.windows, "session {at}");
                assert_eq!(c.two_sided, 0, "session {at}");
            }

            let (_, audio) = audio();
            let s = analyze(&audio, &stream_cfg(lift, escapement).analysis).summary;
            assert_eq!(s.amplitude_deg.is_none(), missing, "analyze {at}");
            assert_eq!(
                out_of_range(&s.caveats).len(),
                usize::from(missing),
                "analyze {at}"
            );

            let cfg = LiveConfig {
                analysis: stream_cfg(lift, escapement).analysis,
                ..Default::default()
            };
            let r = LiveAnalyzer::from_log(log, cfg).reading(20.0);
            assert_eq!(r.amplitude_deg.is_none(), missing, "live {at}");
            assert_eq!(
                out_of_range(&r.caveats).len(),
                usize::from(missing),
                "live {at}"
            );
        }
    }
}

/// The JSON code agents read, and its words: the range and the lift
/// angle used, named in core once for the app, the CLI and MCP.
#[test]
fn the_caveat_names_the_range_and_the_lift() {
    let c = Caveat::AmplitudeOutOfRange(OutOfRange {
        sides: 2,
        windows: 1,
        two_sided: 0,
        windows_in_span: 1,
    });
    assert_eq!(
        serde_json::to_value(c).unwrap(),
        serde_json::json!({"code": "amplitude_out_of_range", "sides": 2, "windows": 1,
            "two_sided": 0, "windows_in_span": 1})
    );
    assert_eq!(
        c.short(52.0, 0).as_deref(),
        Some("amplitude outside 74° to 380° at a 52° lift")
    );
    assert_eq!(
        c.long(Some(52.0)).as_deref(),
        Some(
            "No amplitude: at a lift angle of 52°, 2 sides in 1 window were outside 74° to \
             380°, and no window read both sides inside it. Every amplitude is worked out \
             from the lift angle."
        )
    );
    assert_eq!(
        c.long(None).as_deref(),
        Some(
            "No amplitude: at the lift angle used, 2 sides in 1 window were outside 100° × \
             lift / 70 to 380°, and no window read both sides inside it. Every amplitude is \
             worked out from the lift angle."
        )
    );
    let one = Caveat::AmplitudeOutOfRange(OutOfRange {
        sides: 1,
        windows: 1,
        two_sided: 0,
        windows_in_span: 1,
    });
    let one = one.long(Some(52.0)).unwrap();
    assert!(
        one.contains("1 side in 1 window was outside 74° to 380°"),
        "{one}"
    );
    // A few windows read both sides, under the floor (Norm 60, Hugh 67 on
    // #2625).
    let few = Caveat::AmplitudeOutOfRange(OutOfRange {
        sides: 406,
        windows: 300,
        two_sided: 15,
        windows_in_span: 319,
    });
    assert_eq!(
        few.long(Some(48.0)).as_deref(),
        Some(
            "No amplitude: at a lift angle of 48°, 406 sides in 300 windows were outside \
             69° to 380°, and only 15 of 319 windows read both sides inside it, under the \
             10% an amplitude needs. Every amplitude is worked out from the lift angle."
        )
    );
    assert_eq!(
        measure::Wait::OutOfRange.text(),
        "Amplitude needs both sides read inside 100° × lift / 70 to 380° in enough \
         windows: too few were at the lift angle used."
    );
    assert_eq!(c.reading_scope(), Some(measure::Scope::Amplitude));
    assert_eq!(MAX_AMPLITUDE_DEG, 380.0, "the words name the gate");
}

/// The rule: only where the reading gives no amplitude, and only with a
/// side read out of range; a window with one side out and one in counts
/// its one side (#2578: one take showed a Tick and a Tock, each from other
/// windows, and no headline).
#[test]
fn the_rule_counts_out_of_range_sides_where_no_amplitude_is_given() {
    let window = |even: Option<f64>, odd: Option<f64>| {
        let mut w = AmplitudeWindow {
            start_s: 0.0,
            end_s: 2.0,
            even_deg: even,
            odd_deg: odd,
            beat_error_ms: Some(0.3),
            beat_error_unlock_ms: None,
            even_unlock_ms: None,
            odd_unlock_ms: None,
            even_drop_ms: None,
            odd_drop_ms: None,
            extra: None,
            sound_1: [f32::NAN; 2],
        };
        let culled = |a: Option<f64>| a.is_none().then_some([-5.0, 0.0]);
        w.set_culled([culled(even), culled(odd)]);
        w
    };
    let tick_only = window(Some(344.0), None);
    let tock_only = window(None, Some(369.0));
    let neither = window(None, None);
    let both = window(Some(300.0), Some(310.0));
    // No edges found at all: nothing culled and no mean, so not counted
    // (Vernon 123 on #2625).
    let mut bare = window(None, None);
    bare.set_culled([None, None]);
    let all = [&tick_only, &tock_only, &neither, &both, &bare];
    assert_eq!(
        measure::out_of_range(&all, false, 5),
        Some(Caveat::AmplitudeOutOfRange(OutOfRange {
            sides: 4,
            windows: 3,
            two_sided: 1,
            windows_in_span: 5
        }))
    );
    assert_eq!(measure::out_of_range(&[&both, &neither], true, 2), None);
    assert_eq!(measure::out_of_range(&[&bare], false, 1), None);
    assert_eq!(measure::out_of_range(&[], false, 0), None);
    // The assessment says it only where a watch is heard: with no regular
    // beat, no readings are given and no reason for one (Vernon 123).
    // One window of each is a tie, which is the sound's fault, not the
    // lift's (#2822).
    let heard = |watch_heard| measure::Context {
        watch_heard,
        ..Default::default()
    };
    let says = |refs: &[&AmplitudeWindow], watch_heard| {
        let a = measure::assess(&[], refs, &heard(watch_heard));
        let any = |of: fn(&Caveat) -> bool| a.caveats.iter().any(of);
        [
            any(|c| matches!(c, Caveat::AmplitudeOutOfRange(_))),
            any(|c| matches!(c, Caveat::UnlockTooFaint(_))),
        ]
    };
    assert_eq!(says(&[&neither, &neither, &bare], true), [true, false]);
    assert_eq!(says(&[&neither, &neither, &bare], false), [false, false]);
    assert_eq!(says(&[&neither, &bare], true), [false, true]);
    assert_eq!(says(&[&neither, &bare], false), [false, false]);
}

/// At the window-share floor (Norm 60 on #2625): a saved take's reading
/// whose two-sided windows sit under the floor gives no amplitude and
/// says why, counting them; from the first count that gives an
/// amplitude, nothing is said. The take read at 52°, with its first `k`
/// windows read on both sides at 300°.
#[test]
fn a_few_two_sided_windows_under_the_floor_still_say_why() {
    let log = log_at(52.0, Escapement::SwissLever);
    let n = log.amplitude_windows.len();
    let mut floor = None;
    for k in 0..=n / 4 {
        let mut log = log.clone();
        for w in log.amplitude_windows.iter_mut().take(k) {
            (w.even_deg, w.odd_deg) = (Some(300.0), Some(300.0));
            w.set_culled([None, None]);
        }
        let m = session::measure(&log, None, 0.0, log.duration_s);
        let said = out_of_range(&m.caveats);
        match m.amplitude_deg {
            None => match said[..] {
                [Caveat::AmplitudeOutOfRange(c)] => {
                    // Counted against the floor's own denominator.
                    let cov = m.coverage.amplitude;
                    assert_eq!(c.two_sided, k, "{c:?}");
                    assert_eq!(c.windows_in_span, cov.windows_in_span, "{c:?}");
                    assert!(cov.windows_in_span > 0, "{cov:?}");
                }
                _ => panic!("{k} two-sided windows of {n}: no amplitude, but {said:?}"),
            },
            Some(_) => {
                assert!(said.is_empty(), "{k}: {said:?}");
                floor.get_or_insert(k);
            }
        }
    }
    // The floor is one window or more past none, so a reading under it
    // with some two-sided windows was tried.
    let floor = floor.expect("an amplitude from some count");
    assert!(floor >= 2, "{floor} of {n}");
}

/// `analyze`, which the CLI and MCP print, says it at the floor as the
/// saved take's reading does (Vernon 123 on #2625): the watch runs at
/// 200° (289° at 52°, in range) for its first `low_s`, then at 300°
/// (433°, out of range). Every read with no amplitude says why, with the
/// same counts as the saved take's reading of the same sound; one under
/// the floor with some two-sided windows is among them, and from the
/// floor up nothing is said.
#[test]
fn analyze_says_it_at_the_floor_as_a_saved_take_does() {
    let (mut under, mut given) = (false, false);
    for low_s in [0.0, 2.0, 3.0, 4.0, 6.0, 10.0] {
        let cfg = SynthConfig {
            duration_s: 40.0,
            bph: 21_600,
            lift_deg: LIFT_DEG,
            ..Default::default()
        };
        let audio = generate(&cfg, |t| if t < low_s { 200.0 } else { 300.0 }, |_| 0.0);
        let stream = stream_cfg(52.0, Escapement::SwissLever);
        let s = analyze(&audio, &stream.analysis).summary;
        let said = out_of_range(&s.caveats);
        let log = analyze_samples(&audio.samples, cfg.sample_rate, &stream);
        let m = session::measure(&log, None, 0.0, log.duration_s);
        match s.amplitude_deg {
            None => {
                let [Caveat::AmplitudeOutOfRange(c)] = said[..] else {
                    panic!("{low_s} s at 200°: no amplitude, but {said:?}");
                };
                assert_eq!(said, out_of_range(&m.caveats), "{low_s} s");
                assert!(c.windows_in_span > 0, "{c:?}");
                under |= c.two_sided > 0;
            }
            Some(_) => {
                assert!(said.is_empty(), "{low_s} s: {said:?}");
                given = true;
            }
        }
    }
    assert!(
        under && given,
        "under the floor {under}, an amplitude {given}"
    );
}

/// A reading still waiting for its verdict gives no readings and says
/// nothing of a range, though its windows' sides read out of range: the
/// saved take's reading and `analyze` alike (Vernon 123 on #2625).
#[test]
fn a_reading_awaiting_its_verdict_says_nothing_of_a_range() {
    let cfg = SynthConfig {
        duration_s: 8.0,
        bph: 21_600,
        lift_deg: LIFT_DEG,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| AMPLITUDE_DEG, |_| 0.0);
    let stream = stream_cfg(52.0, Escapement::SwissLever);
    let log = analyze_samples(&audio.samples, cfg.sample_rate, &stream);
    assert!(
        log.amplitude_windows.iter().any(|w| w.has_culled()),
        "its sides read out of range"
    );
    let m = session::measure(&log, None, 0.0, log.duration_s);
    assert_eq!(m.amplitude_deg, None);
    assert!(out_of_range(&m.caveats).is_empty(), "{:?}", m.caveats);
    let s = analyze(&audio, &stream.analysis).summary;
    assert_eq!(s.amplitude_deg, None);
    assert!(out_of_range(&s.caveats).is_empty(), "{:?}", s.caveats);
}

/// The sound is said to be why there is no amplitude, not the range, from
/// as many sides with no unlock as sides read out of range (Norm 121 on
/// #2822); a side left out for a reason of its own counts for neither.
#[test]
fn as_many_faint_sides_as_out_of_range_ones_blame_the_sound() {
    let window = |culled: [bool; 2]| {
        let mut w = AmplitudeWindow {
            start_s: 0.0,
            end_s: 2.0,
            even_deg: None,
            odd_deg: None,
            beat_error_ms: Some(0.3),
            beat_error_unlock_ms: None,
            even_unlock_ms: None,
            odd_unlock_ms: None,
            even_drop_ms: None,
            odd_drop_ms: None,
            extra: None,
            sound_1: [f32::NAN; 2],
        };
        w.set_culled(culled.map(|c| c.then_some([-5.0, 0.0])));
        w
    };
    let (out, half, bare) = (window([true; 2]), window([true, false]), window([false; 2]));
    let why = |wins: &[&AmplitudeWindow]| measure::no_amplitude_why(wins, false, wins.len());
    // Three sides of each, then one more out of range.
    let tie = why(&[&out, &half, &bare]);
    assert_eq!(
        tie,
        Some(Caveat::UnlockTooFaint(UnlockTooFaint {
            windows: 2,
            two_sided: 0,
            windows_in_span: 3
        }))
    );
    let more = why(&[&out, &half, &half, &bare, &out]);
    assert!(matches!(more, Some(Caveat::AmplitudeOutOfRange(_))));
    assert_eq!(measure::no_amplitude_why(&[&bare], true, 1), None);
    // Outliers, drops not apart and sides misread are none of these.
    let own = |set: fn(&mut Extra)| {
        let mut w = window([false; 2]);
        w.edit_extra(set);
        why(&[&w])
    };
    assert_eq!(own(|x| x.outlier_deg = [Some(300.0); 2]), None);
    assert_eq!(own(|x| x.not_apart_ms = [Some([-6.0, -0.5]); 2]), None);
    assert_eq!(own(|x| x.side_misread = true), None);
    // A chunk that puts the swing under the search's reach says it is out
    // of range where a window finds no unlock (Norm 262), by the same tie.
    let mut under = window([false; 2]);
    under.edit_extra(|x| x.under_reach = true);
    let tie = why(&[&under, &bare]);
    assert!(matches!(tie, Some(Caveat::UnlockTooFaint(_))), "{tie:?}");
    assert_eq!(
        why(&[&under, &under, &bare]),
        Some(Caveat::AmplitudeOutOfRange(OutOfRange {
            sides: 4,
            windows: 2,
            two_sided: 0,
            windows_in_span: 3
        }))
    );
    assert!(own(|x| x.faint_withheld = [true, false]).is_some());
    // One caveat for the faint sides, not two, whoever says it.
    let mut faint = window([false; 2]);
    faint.edit_extra(|x| x.faint_withheld = [true; 2]);
    let heard = measure::Context {
        watch_heard: true,
        ..Default::default()
    };
    let mut caveats = measure::assess(&[], &[&faint], &heard).caveats;
    measure::say_no_amplitude_why(&mut caveats, why(&[&faint]));
    let of_sides = |c: &&Caveat| {
        matches!(
            c,
            Caveat::UnlockTooFaint(_) | Caveat::FaintSidesWithheld { .. }
        )
    };
    let said: Vec<_> = caveats.iter().filter(of_sides).collect();
    assert!(matches!(said[..], [Caveat::UnlockTooFaint(_)]), "{said:?}");
}

/// Where the last 10 s are too faint and the amplitude is read from the
/// minute instead, those faint sides are still said: the figure is given,
/// so nothing takes their caveat's place (Vernon 416 on #4198).
#[test]
fn a_figure_from_the_minute_still_names_its_faint_sides() {
    let cfg = SynthConfig {
        duration_s: 90.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut log = analyze_samples(&audio.samples, cfg.sample_rate, &StreamConfig::default());
    for w in &mut log.amplitude_windows {
        if w.end_s > 79.0 {
            (w.even_deg, w.odd_deg, w.beat_error_unlock_ms) = (None, None, None);
            (w.even_unlock_ms, w.odd_unlock_ms) = (None, None);
            w.edit_extra(|x| x.faint_withheld = [true; 2]);
        }
    }
    let r = LiveAnalyzer::from_log(log, LiveConfig::default()).reading_at(90.0, 10.0);
    assert!(r.amplitude_deg.is_some(), "{r:?}");
    let faint = |c: &Caveat| matches!(c, Caveat::FaintSidesWithheld { .. });
    assert!(r.caveats.iter().any(faint), "{:?}", r.caveats);
    let blank = |c: &Caveat| matches!(c, Caveat::UnlockTooFaint(_));
    assert!(!r.caveats.iter().any(blank), "{:?}", r.caveats);
}

/// Its JSON code and Hugh 108's words.
#[test]
fn an_unlock_too_faint_is_worded_with_its_counts() {
    let of = |windows, two_sided, windows_in_span| {
        Caveat::UnlockTooFaint(UnlockTooFaint {
            windows,
            two_sided,
            windows_in_span,
        })
    };
    let none = of(73, 0, 75);
    assert_eq!(
        serde_json::to_value(none).unwrap(),
        serde_json::json!({"code": "unlock_too_faint", "windows": 73, "two_sided": 0,
            "windows_in_span": 75})
    );
    assert_eq!(
        none.short(52.0, 0).as_deref(),
        Some("unlock too faint to read")
    );
    assert_eq!(
        none.long(None).as_deref(),
        Some(
            "No amplitude: in 73 of 75 windows the unlock sound was too faint to tell from \
             noise, and no window read both sides."
        )
    );
    assert_eq!(
        of(70, 5, 75).long(None).as_deref(),
        Some(
            "No amplitude: in 70 of 75 windows the unlock sound was too faint to tell from \
             noise, and only 5 of 75 windows read both sides, under the 10% an amplitude needs."
        )
    );
    // Live, three windows are the floor where the share isn't (Norm 262 on
    // #4198).
    let live = of(8, 1, 9).long(None).unwrap();
    assert!(
        live.ends_with("only 1 of 9 windows read both sides, under the 3 an amplitude needs."),
        "{live}"
    );
    assert_eq!(
        of(1, 0, 1).long(None).as_deref(),
        Some(
            "No amplitude: in 1 of 1 window the unlock sound was too faint to tell from noise, \
             and no window read both sides."
        )
    );
    assert_eq!(measure::Wait::UnlockTooFaint.title(), "Unlock Too Faint");
}

/// A quiet watch at 280°, its unlock lost in noise, reads the same in
/// `analyze`, a saved take and live: too faint, never out of range (#2822).
#[test]
fn a_quiet_watch_in_range_is_too_faint_not_out_of_range() {
    let cfg = SynthConfig {
        duration_s: 150.0,
        snr_db: 14.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let stream = StreamConfig::default();
    let faint = |caveats: &[Caveat]| {
        assert!(out_of_range(caveats).is_empty(), "{caveats:?}");
        caveats.iter().find_map(|c| match c {
            Caveat::UnlockTooFaint(c) => Some(*c),
            _ => None,
        })
    };
    let s = analyze(&audio, &stream.analysis).summary;
    assert!(s.watch_heard && s.amplitude_deg.is_none(), "{s:?}");
    let said = faint(&s.caveats).expect("why there is no amplitude");
    assert!(said.windows > 60 && said.windows_in_span == 75, "{said:?}");
    let log = analyze_samples(&audio.samples, cfg.sample_rate, &stream);
    let m = session::measure(&log, None, 0.0, log.duration_s);
    assert_eq!(faint(&m.caveats), Some(said));
    let live = LiveAnalyzer::from_log(log, LiveConfig::default());
    let mut heard = 0;
    for end_s in (20..=150).step_by(5) {
        let r = live.reading_at(f64::from(end_s), 10.0);
        if r.watch_heard && r.amplitude_deg.is_none() && r.listening.is_none() {
            assert!(faint(&r.caveats).is_some(), "{end_s} s: {:?}", r.caveats);
            heard += 1;
        }
    }
    assert!(heard > 10, "{heard} readings with a watch heard");
}

/// A quiet watch swinging under the unlock search's reach is out of range
/// live for as long as it is listened to, as its saved take is: past the
/// first minute a pass holds too few beats to show it (Walter 303 on
/// #4198). One in range, as quiet, is never said to be out of range.
#[test]
fn a_quiet_watch_under_the_reach_stays_out_of_range_live() {
    for (deg, snr_db, out) in [(65.0, 16.0, true), (65.0, 20.0, true), (280.0, 14.0, false)] {
        let cfg = SynthConfig {
            duration_s: 200.0,
            snr_db,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| deg, |_| 0.0);
        let mut live = LiveAnalyzer::new(cfg.sample_rate, LiveConfig::default());
        let mut read = 0;
        for (s, sound) in audio.samples.chunks(cfg.sample_rate as usize).enumerate() {
            live.push(sound);
            let r = live.reading(60.0);
            if s < 30 || r.amplitude_deg.is_some() || r.listening.is_some() {
                continue;
            }
            let said = !out_of_range(&r.caveats).is_empty();
            assert_eq!(said, out, "{deg}° at {snr_db} dB, {s} s: {:?}", r.caveats);
            read += 1;
        }
        assert!(read > 150, "{deg}°: {read} readings with no amplitude");
    }
}

/// Live judges the swing under the reach on the latest sound alone: once a
/// new stretch starts, none from before it; without one, none older than a
/// chunk; and once shown, it holds for every window of that chunk.
#[test]
fn a_change_of_swing_is_judged_on_its_own_sound() {
    let (low, quiet) = ((65.0, 16.0), (280.0, 14.0));
    for (first, then, stretch, at_s, out) in [
        (low, quiet, true, 30, false),
        (low, quiet, false, 75, false),
        (quiet, low, false, 27, true),
    ] {
        let sound = |(deg, snr_db): (f64, f64), seconds: usize, seed| {
            let cfg = SynthConfig {
                duration_s: seconds as f64,
                snr_db,
                seed,
                ..Default::default()
            };
            generate(&cfg, |_| deg, |_| 0.0).samples
        };
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default());
        let hear = |live: &mut LiveAnalyzer, sound: Vec<f32>| {
            for second in sound.chunks(48_000) {
                live.push(second);
            }
        };
        hear(&mut live, sound(first, 100, 1));
        if stretch {
            live.new_stretch();
        }
        hear(&mut live, sound(then, at_s, 2));
        let c = live.reading(20.0).caveats;
        let faint = c.iter().any(|c| matches!(c, Caveat::UnlockTooFaint(_)));
        let said = (!out_of_range(&c).is_empty(), faint);
        assert_eq!(said, (out, !out), "{first:?}, {then:?}, {stretch}: {c:?}");
    }
}
