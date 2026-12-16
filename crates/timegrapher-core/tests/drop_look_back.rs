//! Where a beat's drop is when a louder sound follows it (#3197).
//!
//! On a cased Seiko NH35 a sound louder than the drop came about 17 ms
//! after each whole beat, and the drop was picked on it: the unlock-to-drop
//! time then spanned the whole beat and more, and the watch read 103° where
//! its Weishi read 278°. Beat timing now looks back from the drop it picks,
//! as far as the unlock search reaches, for an earlier group of sounds
//! standing apart that reads as a whole beat in the amplitude gate, and
//! takes its drop (`beats::earlier_drops`, Norm's rulings on #3197 and #3206).

use timegrapher_core::dsp::envelope;
use timegrapher_core::escapement::Escapement;
use timegrapher_core::synth::{generate, ExtraSound, Sound, SynthConfig};
use timegrapher_core::templates::detect_for;
use timegrapher_core::{analyze, AnalysisConfig};

fn run(cfg: &SynthConfig, amp: f64) -> timegrapher_core::Analysis {
    with_sounds(cfg, amp, &[])
}
/// `cfg`'s watch at `amp` with each of `extra`, a sound (seconds from the
/// drop, the sound), on every beat: each one alone, with no noise, added
/// to the watch's own sound on each side.
fn with_sounds(cfg: &SynthConfig, amp: f64, extra: &[(f64, Sound)]) -> timegrapher_core::Analysis {
    with_sounds_until(cfg, amp, extra, 1.0, &[true, false])
}
/// As [`with_sounds`], with `extra` stopping `until` of the way through,
/// on the sides of `on` only (even, odd).
fn with_sounds_until(
    cfg: &SynthConfig,
    amp: f64,
    extra: &[(f64, Sound)],
    until: f64,
    on: &[bool],
) -> timegrapher_core::Analysis {
    analyze(
        &sound(cfg, amp, extra, until, on),
        &AnalysisConfig::default(),
    )
}
/// The sound [`with_sounds_until`] reads.
fn sound(
    cfg: &SynthConfig,
    amp: f64,
    extra: &[(f64, Sound)],
    until: f64,
    on: &[bool],
) -> timegrapher_core::audio::Audio {
    let mut audio = generate(cfg, |_| amp, |_| 0.0);
    let cut = (audio.samples.len() as f64 * until) as usize;
    for &(offset_s, sound) in extra {
        for &even in on {
            let mut alone = SynthConfig {
                extra: Some(ExtraSound {
                    offset_s,
                    even,
                    sound,
                }),
                snr_db: 300.0,
                ..*cfg
            };
            alone.sounds.iter_mut().for_each(|s| s.gain = 0.0);
            alone.odd_gains = None;
            let more = generate(&alone, |_| amp, |_| 0.0);
            (audio.samples[..cut].iter_mut())
                .zip(&more.samples)
                .for_each(|(a, b)| *a += b);
        }
    }
    audio
}

/// Each side's amplitude of `a`, degrees.
fn sides_deg(a: &timegrapher_core::Analysis) -> [f64; 2] {
    let s = &a.summary;
    [s.amplitude_even_deg, s.amplitude_odd_deg].map(|d| d.expect("side read"))
}

/// A sound louder than the drop 17 ms after a whole beat, as a case can
/// add, is not the beat's drop: the beat reads its own amplitude, not the
/// 100° or so of timing the unlock to the late sound (#3197).
#[test]
fn a_late_loud_sound_after_a_whole_beat_is_not_its_drop() {
    let mut cfg = SynthConfig {
        bph: 21600,
        ..Default::default()
    };
    let late = Sound {
        gain: 2.0,
        ..cfg.sounds[2]
    };
    // The beat's sounds ring on into each other, one group of sounds from
    // the unlock to the drop, as on the NH35.
    for (s, gain) in cfg.sounds.iter_mut().zip([0.6, 1.0, 1.0]) {
        (s.gain, s.decay_s) = (gain, 0.0015);
    }
    for side in sides_deg(&with_sounds(&cfg, 270.0, &[(0.017, late)])) {
        assert!((side - 270.0).abs() < 5.0, "{side}");
    }
}

/// The late sound stopping partway through moves no beat: each beat after
/// it stays on its side's line, where it was, and the watch keeps reading.
/// The late sound is only ever left out of where a side's drop is picked,
/// never a reason to move a beat onto an earlier sound, which noise before
/// the drop can be once it stops (Vernon's finding, Norm's ruling on #3206).
#[test]
fn beats_stay_on_the_drop_after_the_late_sound_stops() {
    let mut cfg = SynthConfig {
        bph: 21600,
        ..Default::default()
    };
    let late = Sound {
        gain: 2.0,
        ..cfg.sounds[2]
    };
    for (s, gain) in cfg.sounds.iter_mut().zip([0.6, 1.0, 1.0]) {
        (s.gain, s.decay_s) = (gain, 0.0015);
    }
    let a = with_sounds_until(&cfg, 270.0, &[(0.017, late)], 0.9, &[true, false]);
    let stop = 0.9 * cfg.duration_s;
    let beat = a.summary.overall.as_ref().expect("read").period_s;
    for side in [0, 1] {
        let off: Vec<f64> = (a.beats.iter())
            .filter(|b| b.index.rem_euclid(2) == side)
            .map(|b| b.time - b.index as f64 * beat)
            .collect();
        eprintln!(
            "side {side}: {:?}",
            (a.beats.iter())
                .filter(|b| b.index.rem_euclid(2) == side)
                .map(|b| (
                    b.index,
                    ((b.time - b.index as f64 * beat) * 1e4).round() / 10.0
                ))
                .collect::<Vec<_>>()
        );
        let mut sorted = off.clone();
        sorted.sort_by(f64::total_cmp);
        let line = sorted[sorted.len() / 2];
        let after = (a.beats.iter()).filter(|b| b.index.rem_euclid(2) == side && b.time > stop);
        for b in after {
            let d = b.time - b.index as f64 * beat - line;
            assert!(
                d.abs() < 0.001,
                "beat {} at {:.3} s is {:.1} ms off its line",
                b.index,
                b.time,
                d * 1e3
            );
        }
    }
    assert!(
        a.rate_windows
            .iter()
            .any(|w| w.start_s >= 19.9 && w.end_s >= 29.9),
        "no 20 to 30 s rate window"
    );
}

/// A watch whose impulse stands apart from its drop at about 0.6 of its
/// height, with a faint sound in the quiet before its unlock, as on the
/// Explorer II replica's newstand take, keeps its drop: the faint sound is
/// never sound 1 of a sound before the drop, which would read up to it as
/// a whole beat in the gate (#3197).
#[test]
fn a_faint_sound_before_an_impulse_group_keeps_the_drop() {
    let mut cfg = SynthConfig {
        bph: 28800,
        lift_deg: 52.0,
        snr_db: 60.0,
        // 215° at 28,800 bph puts the unlock 9.6 ms before the drop.
        impulse_at: 1.0 - 0.0068 / 0.0096,
        ..Default::default()
    };
    cfg.sounds[1].gain = 0.6;
    let faint = Sound {
        gain: 0.03,
        ..cfg.sounds[0]
    };
    for side in sides_deg(&with_sounds(&cfg, 215.0, &[(-0.016, faint)])) {
        assert!((side - 215.0).abs() < 5.0, "{side}");
    }
}

/// A healthy beat whose impulse stands apart from its drop at 0.9 of its
/// height, 6.7 ms before it, keeps its drop: read as a whole beat, the
/// sound up to the impulse would be over the gate's 380° (#3197).
#[test]
fn an_impulse_standing_apart_keeps_the_drop() {
    let mut cfg = SynthConfig {
        bph: 21600,
        // 270° at 21,600 bph puts the unlock 10.2 ms before the drop.
        impulse_at: 1.0 - 0.0067 / 0.0102,
        ..Default::default()
    };
    // The unlock rings on into the impulse: one group of sounds, 3.5 ms
    // from its unlock to its impulse, which would read about 790°.
    cfg.sounds[0].decay_s = 0.002;
    cfg.sounds[1].gain = 0.9;
    for side in sides_deg(&run(&cfg, 270.0)) {
        assert!((side - 270.0).abs() < 5.0, "{side}");
    }
}

/// A dying beat whose sounds up to the impulse stand apart from its drop
/// at about 0.2 of its height keeps its drop: under the 0.3 an earlier
/// group must reach, so its 150° is not read as a whole beat up to the
/// impulse, inside the gate at about 330° (#3197).
#[test]
fn a_faint_impulse_of_a_dying_beat_keeps_the_drop() {
    let mut cfg = SynthConfig {
        bph: 21600,
        impulse_at: 0.45,
        ..Default::default()
    };
    // The unlock rings on, 4 ms after it a sound as faint, and then the
    // impulse: one group of sounds, 8.3 ms from its unlock to its impulse,
    // which would read about 330°.
    (cfg.sounds[0].gain, cfg.sounds[0].decay_s) = (0.15, 0.003);
    cfg.sounds[1].gain = 0.3;
    let ring = Sound {
        gain: 0.12,
        decay_s: 0.006,
        ..cfg.sounds[0]
    };
    let ring = (-0.014, ring);
    for side in sides_deg(&with_sounds(&cfg, 150.0, &[ring])) {
        assert!((side - 150.0).abs() < 5.0, "{side}");
    }
}

/// A watch of two sides whose earlier groups stand at about 0.4 and 0.25
/// of the late sound after them: a beat at 36,000 bph whose sounds ring
/// into one group, the late sound 17 ms after each, on the sides of `on`,
/// and on the weak side alone one `weak_at` seconds after each. Its
/// reading, and how far back pass 1 moved each side's drop
/// ([`timegrapher_core::templates::Template::late`]).
fn uneven_sides(on: &[bool], weak_at: Option<f64>) -> (timegrapher_core::Analysis, Vec<f64>) {
    let mut cfg = SynthConfig {
        bph: 36000,
        impulse_at: 0.5,
        odd_gains: Some([0.24, 0.4, 0.4]),
        ..Default::default()
    };
    let late = Sound {
        gain: 2.0,
        ..cfg.sounds[2]
    };
    for (s, gain) in cfg.sounds.iter_mut().zip([0.36, 0.6, 0.6]) {
        (s.gain, s.decay_s) = (gain, 0.0015);
    }
    let mut audio = sound(&cfg, 270.0, &[(0.017, late)], 1.0, on);
    if let Some(at) = weak_at {
        let quiet = SynthConfig {
            snr_db: 300.0,
            ..cfg
        };
        let more = sound(&quiet, 270.0, &[(at, late)], 1.0, &[false]);
        let base = generate(&quiet, |_| 270.0, |_| 0.0);
        for ((a, m), b) in audio
            .samples
            .iter_mut()
            .zip(&more.samples)
            .zip(&base.samples)
        {
            *a += m - b;
        }
    }
    let a = AnalysisConfig::default();
    let fs = audio.sample_rate as f64;
    let env = envelope(&audio.samples, fs, &a.envelope);
    let d = detect_for(&env, fs, cfg.bph, Escapement::SwissLever);
    (analyze(&audio, &a), d.template.late)
}

/// One side's earlier group stands under `EARLIER_GROUP_MIN` of its late
/// sound, the other's over it: both sides take the earlier group, as they
/// share one template, never the one side alone (Norm on #3206).
#[test]
fn a_side_too_faint_to_lead_follows_the_other() {
    let (a, late) = uneven_sides(&[true, false], None);
    assert_eq!(late.len(), 2, "{late:?}");
    for side in sides_deg(&a) {
        assert!((side - 270.0).abs() < 5.0, "{side}");
    }
}

/// Where the weak side has no late sound, it has no earlier group the
/// same distance before its drop to follow with, so neither side moves
/// (Norm on #3206).
#[test]
fn a_weak_side_without_the_late_sound_holds_both_back() {
    let (_, late) = uneven_sides(&[true], None);
    assert!(late.is_empty(), "{late:?}");
}

/// Where the weak side's late sound lies another distance after its drop
/// than the leader's, the weak side has no group to follow with, so
/// neither side moves (Norm on #3206; pins the follower's distance).
#[test]
fn a_weak_side_with_its_late_sound_elsewhere_holds_both_back() {
    let (_, late) = uneven_sides(&[true], Some(0.012));
    assert!(late.is_empty(), "{late:?}");
}
