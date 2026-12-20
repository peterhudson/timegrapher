//! Readings either side of a jump in the beats.

use super::*;
use crate::synth::{generate, SynthConfig};

/// A watch whose beats jump (a new rate and phase, no silence): the
/// readings after the jump are read once a whole average fits after
/// it, as at the start, not called no regular beat until the scatter's
/// look-back has cleared it (#1170).
#[test]
fn readings_return_a_whole_average_after_a_jump_in_the_beats() {
    let piece = |duration_s: f64, rate_s_per_day: f64, seed: u64| {
        generate(
            &SynthConfig {
                duration_s,
                rate_s_per_day,
                beat_error_ms: 0.2,
                seed,
                ..Default::default()
            },
            |_| 228.0,
            |_| 0.0,
        )
    };
    let mut samples = piece(30.0, 300.0, 1).samples;
    samples.extend(piece(30.3, 80.0, 2).samples.into_iter().skip(1234));
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for chunk in samples.chunks(960) {
        live.push(chunk);
    }
    let jump = *live.breaks().last().expect("the jump is a break");
    assert!((30.0..34.0).contains(&jump), "{jump}");
    let end = jump + 12.0;
    let r = live.reading_at(end, 10.0);
    assert!(
        measure::no_watch_reason_in(&r.caveats).is_none(),
        "{:?}",
        r.caveats
    );
    assert!(r.whole);
    assert!((r.rate_s_per_day.unwrap() - 80.0).abs() < 2.0, "{r:?}");
    let resumed = live
        .trend(10.0)
        .into_iter()
        .find(|p| p.t > jump && p.rate_s_per_day.is_some())
        .unwrap()
        .t;
    assert!(
        resumed < jump + 12.0,
        "jump at {jump}, charts back at {resumed}"
    );
}

/// The bound the jump widens, pinned (Trevor, #1254): with no scatter
/// window fitted, a reading within SCATTER_LOOKBACK_S of a jump is not
/// judged, and one past it is, as noise, as it is after a heard break.
/// A window fitted is judged whatever the cuts.
#[test]
fn no_window_after_a_jump_is_not_judged_until_the_look_back_clears_it() {
    let jump = 100.0;
    let breaks = [Break {
        audio_s: jump,
        gap_s: 0.0,
    }];
    let holes = Cuts::new(None, &breaks, &[]);
    let at = |end: f64, fitted, heard| judged_s(fitted, end, end - 10.0, heard, &holes);
    assert_eq!(at(jump + 12.0, false, 0.0), 0.0, "not assessed yet");
    assert_eq!(
        at(jump + 16.0, false, 0.0),
        10.0,
        "judged: none fits, so noise"
    );
    assert_eq!(
        at(jump + 12.0, true, 0.0),
        10.0,
        "a window fitted is judged"
    );
    // A heard break later than the jump counts from itself, as before.
    assert_eq!(at(jump + 16.0, false, jump + 4.0), 0.0);
    assert_eq!(at(jump + 20.0, false, jump + 4.0), 10.0);
}

/// A 30 dB synth watch, `duration_s` long, its rate climbing by
/// `climb` s/d each second from +5.0.
fn climbing(duration_s: f64, climb: f64, seed: u64) -> Vec<f32> {
    generate(
        &SynthConfig {
            duration_s,
            seed,
            ..Default::default()
        },
        |_| 280.0,
        |t| climb * t,
    )
    .samples
}

/// `samples` opened as a saved take is, on Auto.
fn opened(samples: &[f32]) -> LiveAnalyzer {
    let log =
        crate::stream::analyze_samples(samples, 48000, &crate::stream::StreamConfig::default());
    LiveAnalyzer::from_log(log, LiveConfig::default())
}

/// A reading's figures as the cards show them: heard (and not waiting),
/// and the rate.
fn shown(r: &LiveReading) -> (bool, Option<f64>) {
    (r.watch_heard && r.listening.is_none(), r.rate_s_per_day)
}

/// A rate to 0.1 s/d, as shown.
fn tenth(v: Option<f64>) -> Option<f64> {
    v.map(|v| (v * 10.0).round() / 10.0)
}

/// The #2720 guard leaves a take with no jump to its windows (Trevor 214
/// on #2824, mutant M2): a watch whose rate climbs 3 s/d each second is
/// regular over every 10 s window, but its own fit over 60 s is not a
/// [`measure::regular_run`]. Opened, it keeps its figures over 60 s: the
/// fit's rate, near the mean of +5.0 to +185.0.
#[test]
fn a_take_with_no_jump_is_judged_by_its_windows() {
    let opened = opened(&climbing(60.0, 3.0, 1));
    assert!(opened.breaks().is_empty(), "{:?}", opened.breaks());
    let r = opened.reading_at(60.0, 60.0);
    assert_eq!(
        (shown(&r).0, tenth(r.rate_s_per_day)),
        (true, Some(94.9)),
        "{r:?}"
    );
}

/// A watch that jumps 22 s in, then runs on with its rate climbing 8 s/d
/// each second: opened, readings after the jump keep the verdict the
/// guard (#2720) left them (Trevor 214 on #2824).
fn jumped() -> (LiveAnalyzer, f64) {
    let mut samples = climbing(20.0, 0.0, 1);
    samples.extend(climbing(45.0, 8.0, 2).into_iter().skip(1234));
    let opened = opened(&samples);
    let jump = *opened.breaks().last().expect("the jump is a break");
    assert!((20.0..24.0).contains(&jump), "{jump}");
    (opened, jump)
}

/// Mutant M3: a run since a jump that holds a whole scatter window is
/// judged by its windows, though its own fit over 38 s is not regular.
/// Over 60 s it keeps its figures: the fit's rate, near the run's mean
/// of about +173 s/d.
#[test]
fn a_run_since_a_jump_holding_a_whole_window_is_judged_by_it() {
    let (opened, _) = jumped();
    let r = opened.reading_at(60.0, 60.0);
    assert_eq!(
        (shown(&r).0, tenth(r.rate_s_per_day)),
        (true, Some(172.6)),
        "{r:?}"
    );
}

/// Mutant M4: a run since a jump with too few beats to fit keeps the
/// verdict it had, a watch heard, so its good beats with no fit yet are a
/// beat being found, with no figures yet, never no beats heard (Norm 260
/// on #3363).
#[test]
fn a_run_since_a_jump_too_short_to_fit_keeps_its_verdict() {
    let (opened, jump) = jumped();
    let r = opened.reading_at(jump + 0.1, 10.0);
    assert_eq!(r.beats_used, 0, "{r:?}");
    assert_eq!(shown(&r), (false, None), "{r:?}");
    assert!(r.finding_beat && !r.no_beat(), "{r:?}");
}
