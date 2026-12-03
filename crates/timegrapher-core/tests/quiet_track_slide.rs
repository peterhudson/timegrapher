//! The file read's tracker walked through the noise off a quiet watch's
//! count (#2720, cause 2).

use timegrapher_core::audio::Audio;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// The synth watch's own rate, s/d ([`SynthConfig`]'s default).
const SYNTH_RATE: f64 = 5.0;

/// The #2696 floor margins about the watch's own rate, s/d: over 10 s and
/// more on 32 beats or more, and otherwise (Norm 88 on #2696).
const FLOOR_RATE_MARGIN: f64 = 2.0;
const FLOOR_SHORT_MARGIN: f64 = 200.0;
const SHORT_FIT_BEATS: usize = 32;

fn watch(duration_s: f64, snr_db: f64, seed: u64) -> Audio {
    generate(
        &SynthConfig {
            duration_s,
            snr_db,
            seed,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    )
}

/// Norm 117's cases on #2720: at 10 dB (seed 8) and 10.5 dB (seed 2) the
/// tracker walked off the watch through the noise and came back a beat or
/// two off its count, with no jump, and a fit took the walk as rate
/// (+1,404 s/d at 49 s over 10 s; +331.6 s/d at 40 s over 60 s). Opened, on
/// Auto and set, every heard reading at each second over 10, 30 and 60 s
/// reads the watch within the floor margins, or gives no figures.
#[test]
fn a_track_walked_off_the_count_gives_no_rate_from_the_walk() {
    let mut off = Vec::new();
    for (snr_db, seed) in [(10.0, 8), (10.5, 2)] {
        let a = watch(60.0, snr_db, seed);
        for bph in [None, Some(28_800)] {
            let mut s = StreamConfig::default();
            s.analysis.bph = bph;
            let log = analyze_samples(&a.samples, a.sample_rate, &s);
            let mut c = LiveConfig::default();
            c.analysis.bph = bph;
            let opened = LiveAnalyzer::from_log(log, c);
            for t in 1..=60 {
                for avg in [10.0, 30.0, 60.0] {
                    let r = opened.reading_at(t as f64, avg);
                    let heard =
                        r.watch_heard && r.listening.is_none() && r.rate_s_per_day.is_some();
                    let margin = if r.beats_used >= SHORT_FIT_BEATS {
                        FLOOR_RATE_MARGIN
                    } else {
                        FLOOR_SHORT_MARGIN
                    };
                    let wrong = r.bph != Some(28_800)
                        || r.rate_s_per_day
                            .is_none_or(|v| (v - SYNTH_RATE).abs() > margin);
                    if heard && wrong {
                        off.push(format!(
                            "{snr_db} dB seed {seed} {bph:?} {t} s/{avg} s: {:?} {:?} on {} beats",
                            r.bph, r.rate_s_per_day, r.beats_used
                        ));
                    }
                }
            }
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// A watch whose beats scatter `sd_s` from beat to beat (white timing
/// jitter, made through the synth's rate) for `watch_s`, then the stand's
/// noise alone at the same level, to `duration_s`, at `snr_db`.
fn scattering_then_noise(
    sd_s: f64,
    watch_s: f64,
    duration_s: f64,
    snr_db: f64,
    seed: u64,
) -> Audio {
    use std::cell::Cell;
    let cfg = |silent: bool| {
        let mut c = SynthConfig {
            duration_s,
            snr_db,
            seed,
            ..Default::default()
        };
        if silent {
            c.sounds = c
                .sounds
                .map(|s| timegrapher_core::synth::Sound { gain: 0.0, ..s });
        }
        c
    };
    let nominal = 3600.0 / f64::from(cfg(false).bph);
    // Each beat's offset from a steady line, from a generator of its own
    // (xorshift, Box-Muller).
    let state = Cell::new((seed.wrapping_mul(2_862) | 1, 0.0f64));
    let normal = |mut s: u64| {
        let mut u = [0.0; 2];
        for v in &mut u {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            *v = ((s >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
        }
        (
            s,
            (-2.0 * u[0].ln()).sqrt() * (std::f64::consts::TAU * u[1]).cos(),
        )
    };
    let watch = generate(
        &cfg(false),
        |_| 280.0,
        |_| {
            let (s, before) = state.get();
            let (s, z) = normal(s);
            let now = sd_s * z;
            state.set((s, now));
            let p = timegrapher_core::synth::period(nominal, SYNTH_RATE) + now - before;
            (nominal / p - 1.0) * 86_400.0 - SYNTH_RATE
        },
    );
    let noise = generate(&cfg(true), |_| 280.0, |_| 0.0);
    let cut = (watch_s * f64::from(watch.sample_rate)) as usize;
    let mut samples = watch.samples[..cut].to_vec();
    samples.extend_from_slice(&noise.samples[cut..]);
    Audio { samples, ..watch }
}

/// A watch that scatters 1 ms from beat to beat, as the YM42 did dying,
/// widens its hold and founding windows to 3 times its line's scatter
/// (Norm 129 on #2862). When it stops and the stand's noise goes on at
/// 15 dB under it, where the track still takes beats in the noise, no
/// line is founded on that noise: no reading wholly after the watch has
/// figures. (The founding window's cap itself is tested in
/// `beats::slide`; this noise does not reach it.)
#[test]
fn a_scattering_watch_that_stops_gives_no_figures_on_the_noise_after() {
    let (watch_s, end_s) = (60.0, 150.0);
    for seed in 1..=6 {
        let audio = scattering_then_noise(0.001, watch_s, end_s, 15.0, seed);
        let log = analyze_samples(&audio.samples, audio.sample_rate, &StreamConfig::default());
        let during = log
            .beats
            .iter()
            .filter(|b| b.time < watch_s && b.is_good())
            .count();
        assert!(
            during > 400,
            "seed {seed}: the watch is read, {during} good beats"
        );
        let taken = log.beats.iter().filter(|b| b.time > watch_s + 1.0).count();
        assert!(
            taken > 30,
            "seed {seed}: the track takes beats in the noise, {taken}"
        );
        let live = LiveAnalyzer::from_log(log, LiveConfig::default());
        for t in 62..=150 {
            for avg in [2.0, 4.0, 10.0, 20.0, 30.0, 60.0] {
                let at = f64::from(t);
                if at - avg < watch_s + 1.0 {
                    continue;
                }
                let r = live.reading_at(at, avg);
                assert!(
                    r.rate_s_per_day.is_none(),
                    "seed {seed}: figures at {t} s over {avg} s: {:?} on {} beats",
                    r.rate_s_per_day,
                    r.beats_used
                );
            }
        }
    }
}
