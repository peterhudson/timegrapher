//! `long` judges the unlock's beat error as `session` and `analyze` do
//! (#4511): none where its windows disagree in sign, over the run and in
//! each slice, with the reason in the caveats.
use super::*;
use crate::escapement::Escapement;
use crate::measure::{Caveat, DropWhy};
use crate::session::{measure, BeatErrorSource, Measurement};
use crate::synth::{generate, SynthConfig};

/// `cfg`'s watch at 260° read for `escapement`; from `then`'s time on, one
/// side's unlock comes earlier by its lead, the drops staying in place.
fn read(cfg: SynthConfig, then: Option<(usize, f64)>, escapement: Escapement) -> BeatLog {
    let mut audio = generate(&cfg, |_| 260.0, |_| 0.0);
    if let Some((from_s, even_unlock_lead_s)) = then {
        let cfg = SynthConfig {
            even_unlock_lead_s,
            ..cfg
        };
        let from = from_s * audio.sample_rate as usize;
        let moved = generate(&cfg, |_| 260.0, |_| 0.0);
        audio.samples[from..].copy_from_slice(&moved.samples[from..]);
    }
    let mut sc = crate::stream::StreamConfig::default();
    sc.analysis.amplitude.escapement = escapement;
    crate::stream::analyze_samples(&audio.samples, audio.sample_rate, &sc)
}

/// The issue's sound: 90 s in which one side's unlock moves after 58 s.
fn moved_unlock(escapement: Escapement) -> BeatLog {
    let cfg = SynthConfig {
        duration_s: 90.0,
        beat_error_ms: 0.22,
        even_unlock_lead_s: -0.0003,
        ..Default::default()
    };
    read(cfg, Some((58, 0.0006)), escapement)
}

fn long(log: &BeatLog) -> LongReport {
    read_take(log, None, &[], false, None, &LongConfig::default())
}

fn whole(log: &BeatLog) -> Measurement {
    measure(log, None, 0.0, log.duration_s)
}

/// Where `caveats` say the beat error is from.
fn said(caveats: &[Caveat]) -> Vec<Caveat> {
    let from = |c: &&Caveat| {
        matches!(
            c,
            Caveat::BeatErrorFromDrop { .. } | Caveat::CoaxialBeatError { .. }
        )
    };
    caveats.iter().filter(from).copied().collect()
}

#[test]
fn a_run_whose_unlock_changes_sign_gives_the_beat_error_session_gives() {
    let why = DropWhy::UnlockInconsistent;
    for (escapement, caveat, drop) in [
        (
            Escapement::SwissLever,
            Caveat::BeatErrorFromDrop { why },
            true,
        ),
        (
            Escapement::CoAxial,
            Caveat::CoaxialBeatError { why: Some(why) },
            false,
        ),
    ] {
        let log = moved_unlock(escapement);
        let (r, m) = (long(&log), whole(&log));
        assert_eq!(
            (r.beat_error_unlock_ms, m.beat_error_unlock_ms),
            (None, None)
        );
        assert_eq!(
            (said(&r.caveats), said(&m.caveats)),
            (vec![caveat], vec![caveat])
        );
        let (long_ms, session_ms) = (r.drop_beat_error_ms(), m.beat_error_ms);
        assert_eq!((long_ms.is_some(), session_ms.is_some()), (drop, drop));
        if let (Some(a), Some(b)) = (long_ms, session_ms) {
            assert!((a - b).abs() < 1e-9 && (a - 0.2267).abs() < 5e-5, "{a} {b}");
        }
        // Each slice by its own windows: both sides of the move are kept.
        let slices = |from: f64, to: f64| -> Vec<Option<f64>> {
            let within = |s: &&Slice| s.start_s >= from && s.end_s <= to;
            let kept = r.slices.iter().filter(within);
            kept.map(|s| s.beat_error_unlock_ms).collect()
        };
        let (before, after) = (slices(0.0, 58.0), slices(58.0, 90.0));
        assert!(
            before.len() >= 5 && after.len() >= 2,
            "{before:?} {after:?}"
        );
        assert!(before.iter().all(|v| v.unwrap() > 0.4), "{before:?}");
        assert!(after.iter().all(|v| v.unwrap() < 0.0), "{after:?}");
        // `series` reads each window's own unlock, and says nothing else.
        let lc = LongConfig::default();
        let st = crate::steadiness::check(&log, None, &r, &lc, &Default::default());
        assert_eq!(st.beat_error_source, Some(BeatErrorSource::Unlock));
        let unlocks = Caveat::CoaxialBeatError { why: None };
        let want = if drop { vec![] } else { vec![unlocks] };
        assert_eq!(said(&st.caveats), want);
    }
}

/// A slice judges its own windows: with the unlock on the far side in six
/// of every slice's fifteen, none gives it, its drop's kept beside it. With
/// six in every other slice alone, those give none and the rest do.
#[test]
fn a_slice_whose_unlock_changes_sign_gives_none() {
    let mut log = moved_unlock(Escapement::SwissLever);
    let window = log.amplitude_windows[0].clone();
    let period = 3600.0 / f64::from(log.bph);
    // 12,000 s, so its slices are 30 s long.
    log.duration_s = 12_000.0;
    log.beats = (0..96_000)
        .map(|index| Beat {
            index,
            time: (index as f64 + 0.5) * period,
            quality: 1.0,
        })
        .collect();
    for every in [1, 2] {
        log.amplitude_windows = (0..6000)
            .map(|k| crate::amplitude::AmplitudeWindow {
                start_s: k as f64 * 2.0,
                end_s: k as f64 * 2.0 + 2.0,
                beat_error_unlock_ms: Some(
                    if k / 15 % every == 0 && k % 15 < 6 {
                        -3.0
                    } else {
                        0.5
                    } + 0.001 * (k % 7) as f64,
                ),
                ..window.clone()
            })
            .collect();
        let r = long(&log);
        assert_eq!((r.slice_s, r.slices.len()), (30.0, 400));
        for (k, s) in r.slices.iter().enumerate() {
            assert!(s.beat_error_ms.is_some(), "{k}: {s:?}");
            let given = s.beat_error_unlock_ms.is_some();
            assert_eq!(given, k % every != 0, "{k}: {s:?}");
        }
    }
}

/// A beat error that drifts slowly through zero over the run disagrees in
/// sign no more than its spread allows: the unlock's figure stays.
#[test]
fn a_beat_error_drifting_through_zero_keeps_the_unlock() {
    let cfg = SynthConfig {
        duration_s: 240.0,
        beat_error_ms: 0.6,
        beat_error_drift_ms_per_s: -0.8 / 240.0,
        ..Default::default()
    };
    let log = read(cfg, None, Escapement::SwissLever);
    let unlocks = |w: &crate::amplitude::AmplitudeWindow| w.beat_error_unlock_ms;
    let below = log.amplitude_windows.iter().filter_map(unlocks);
    let below = below.filter(|v| *v < 0.0).count();
    assert!(below > 20, "{below}");
    let r = long(&log);
    let ms = r.beat_error_unlock_ms.expect("the unlock's figure");
    assert!((ms - 0.2).abs() < 0.05, "{ms}");
    assert_eq!(said(&r.caveats), vec![]);
}

/// A run whose two sides disagree says so, not "unlock not found"; and one
/// in which no watch is heard says nothing of where its beat error is from.
#[test]
fn a_run_says_the_reason_its_windows_give_and_none_with_no_watch() {
    let mut log = moved_unlock(Escapement::SwissLever);
    for w in &mut log.amplitude_windows {
        w.beat_error_unlock_ms = None;
        w.edit_extra(|x| x.sides_disagree = true);
    }
    let why = DropWhy::SidesDisagree;
    let r = long(&log);
    assert_eq!(said(&r.caveats), vec![Caveat::BeatErrorFromDrop { why }]);
    log.escapement = Escapement::CoAxial;
    let r = long(&log);
    let none = Caveat::CoaxialBeatError { why: Some(why) };
    assert_eq!(said(&r.caveats), vec![none]);
    log.escapement = Escapement::SwissLever;
    // Beats thrown up to 20 ms either way are no watch's.
    let mut rng = crate::synth::Rng::new(4511);
    for b in &mut log.beats {
        b.time += 0.04 * (rng.next_f64() - 0.5);
    }
    let before = analyse_figures(&log, None, None, &[], &LongConfig::default());
    assert_eq!(
        said(&before.caveats),
        vec![Caveat::BeatErrorFromDrop { why }]
    );
    let r = long(&log);
    assert!(r.no_watch().is_some());
    assert_eq!(said(&r.caveats), vec![]);
}
