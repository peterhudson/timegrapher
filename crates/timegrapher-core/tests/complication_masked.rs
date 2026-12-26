//! On less Off of a Complication Test with part of a stretch masked: each
//! figure is weighed at the time of what it is read from, so a steady drift
//! is no effect and a real one is read whole (#4408).
use timegrapher_core::breaks::{renumber, Break};
use timegrapher_core::complication::change;
use timegrapher_core::session::measure_masked;
use timegrapher_core::steadiness::SeriesKind::{self, Amplitude, BeatError, Rate};
use timegrapher_core::stream::BeatLog;
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

const STRETCHES: [(f64, f64); 3] = [(0.0, 60.0), (90.0, 210.0), (215.0, 275.0)];

/// Where the pause lies, in On, and how long it is, seconds.
const PAUSE: (f64, f64) = (130.0, 240.0);

/// A watch losing 6° and 3 s/d a minute and gaining 0.06 ms of beat error,
/// its amplitude `effect.0` and its rate `effect.1` more in On, with or
/// without a [`PAUSE`].
fn drifting(effect: (f64, f64), paused: bool) -> (BeatLog, Vec<Break>) {
    let part = |audio_s: f64, true_s: f64, duration_s: f64| {
        let cfg = SynthConfig {
            duration_s,
            rate_s_per_day: 0.0,
            beat_error_ms: 0.4 + true_s / 1000.0,
            beat_error_drift_ms_per_s: 0.001,
            ..Default::default()
        };
        let on = move |t: f64| f64::from((75.0..212.0).contains(&(audio_s + t)));
        generate(
            &cfg,
            move |t| 290.0 - (true_s + t) / 10.0 + effect.0 * on(t),
            move |t| 10.0 - (true_s + t) / 20.0 + effect.1 * on(t),
        )
        .samples
    };
    let (at, gap_s) = PAUSE;
    let (sound, breaks) = match paused {
        false => (part(0.0, 0.0, 280.0), vec![]),
        true => {
            let after = part(at, at + gap_s, 280.0 - at);
            let sound = [part(0.0, 0.0, at), after].concat();
            (sound, vec![Break { audio_s: at, gap_s }])
        }
    };
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(28_800);
    let mut log = analyze_samples(&sound, 48_000, &cfg);
    renumber(
        &mut log.beats,
        &mut log.amplitude_windows,
        &breaks,
        &[],
        28_800,
    );
    (log, breaks)
}

fn on_less_off((log, breaks): &(BeatLog, Vec<Break>), masked: &[(f64, f64)], q: SeriesKind) -> f64 {
    let stretches = STRETCHES.map(|(a, b)| measure_masked(log, None, breaks, masked, a, b));
    change(q, &stretches).unwrap().on_less_off.value
}

#[test]
fn a_drift_is_no_effect_and_an_effect_is_whole_whatever_is_masked() {
    let masks: [&[(f64, f64)]; 5] = [
        // One end of On.
        &[(90.0, 120.0)],
        // The other, but for 5 s the rate doesn't read.
        &[(95.0, 170.0)],
        // On's middle, with as much sound before it as after.
        &[(120.0, 180.0)],
        // One in each stretch.
        &[(0.0, 40.0), (100.0, 125.0), (245.0, 275.0)],
        // Pieces of 3 s, that the rate doesn't read, before the rest.
        &[(93.0, 97.0), (100.0, 104.0), (107.0, 111.0), (114.0, 118.0)],
    ];
    for (effect, paused) in [
        ((0.0, 0.0), false),
        ((0.0, 0.0), true),
        ((-20.0, 5.0), false),
        ((-20.0, 5.0), true),
    ] {
        let unlock = drifting(effect, paused);
        // The beat error is the drop's where the unlock isn't heard.
        let mut drop = unlock.clone();
        for w in &mut drop.0.amplitude_windows {
            w.beat_error_unlock_ms = None;
        }
        for masked in masks {
            for (of, take, q, want, most) in [
                ("amplitude", &unlock, Amplitude, effect.0, 0.5),
                ("rate", &unlock, Rate, effect.1, 0.05),
                ("the unlock's beat error", &unlock, BeatError, 0.0, 0.015),
                ("the drop's beat error", &drop, BeatError, 0.0, 0.015),
            ] {
                let got = on_less_off(take, masked, q);
                assert!(
                    (got - want).abs() < most,
                    "{of} {got}, not {want}: masked {masked:?}, paused {paused}"
                );
            }
        }
    }
}

/// Where half of On gives an amplitude and no unlock's beat error, the two
/// are of different times.
#[test]
fn the_unlocks_beat_error_has_a_time_of_its_own() {
    let mut take = drifting((0.0, 0.0), false);
    for w in &mut take.0.amplitude_windows {
        if (150.0..210.0).contains(&w.start_s) {
            w.beat_error_unlock_ms = None;
        }
    }
    let amplitude = on_less_off(&take, &[], Amplitude);
    assert!(amplitude.abs() < 0.5, "{amplitude}");
    let beat_error = on_less_off(&take, &[], BeatError);
    assert!(beat_error.abs() < 0.015, "{beat_error}");
}

/// Where half of On is too faint for a figure, On is at the time of the
/// rest: its windows with no Tock swing give no amplitude, and its weak
/// beats no rate.
#[test]
fn what_gives_no_figure_has_no_part_in_its_time() {
    let mut take = drifting((0.0, 0.0), false);
    let faint = |t: f64| (150.0..210.0).contains(&t);
    for w in &mut take.0.amplitude_windows {
        if faint(w.start_s) {
            w.odd_deg = None;
        }
    }
    for b in &mut take.0.beats {
        if faint(b.time) {
            b.quality = 0.0;
        }
    }
    let amplitude = on_less_off(&take, &[], Amplitude);
    assert!(amplitude.abs() < 0.5, "{amplitude}");
    let rate = on_less_off(&take, &[], Rate);
    assert!(rate.abs() < 0.05, "{rate}");
}
