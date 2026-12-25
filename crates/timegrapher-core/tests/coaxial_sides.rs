//! A co-axial's two sides, read each with its own template (#2616).
//!
//! The watch is synthetic, 21,600 bph at 300° with a 36° lift, and its two
//! sides differ in shape as a co-axial's do: on the even side the impulse
//! is nearly as loud as the drop and 2.2 ms before it, so which of the two
//! is louder swaps from beat to beat; the odd side has a quiet impulse
//! early on. One template shared by both sides is a blend, on which some
//! even beats are timed on the impulse.

use timegrapher_core::amplitude::{edges, side_deg, Edges, UnlockWindow};
use timegrapher_core::analysis::{analyze, shape_report};
use timegrapher_core::analysis_take::measure_shape;
use timegrapher_core::beats::{trimmed_template_from, Beat};
use timegrapher_core::dsp::envelope;
use timegrapher_core::escapement::Escapement;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::session::shape_summary;
use timegrapher_core::shape::{of_beats, ShapeReport};
use timegrapher_core::stream::{analyze_samples, analyze_samples_resumed, BeatLog, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// Beats more than 1 ms off the running median of the ±20 beats of their
/// side around them, per side (Norm's measure on #2616).
fn strays(beats: &[Beat]) -> [usize; 2] {
    let good: Vec<&Beat> = beats.iter().filter(|b| b.is_good()).collect();
    let n = good.len() as f64;
    let (sx, sy) = good
        .iter()
        .fold((0.0, 0.0), |(a, c), b| (a + b.index as f64, c + b.time));
    let (mx, my) = (sx / n, sy / n);
    let (sxy, sxx) = good.iter().fold((0.0, 0.0), |(a, c), b| {
        let dx = b.index as f64 - mx;
        (a + dx * (b.time - my), c + dx * dx)
    });
    let slope = sxy / sxx;
    let mut out = [0; 2];
    for (p, count) in out.iter_mut().enumerate() {
        let r: Vec<f64> = (good.iter())
            .filter(|b| b.index.rem_euclid(2) as usize == p)
            .map(|b| b.time - my - slope * (b.index as f64 - mx))
            .collect();
        for i in 0..r.len() {
            let mut near = r[i.saturating_sub(20)..(i + 21).min(r.len())].to_vec();
            near.sort_by(f64::total_cmp);
            let m = near[near.len() / 2];
            *count += usize::from((r[i] - m).abs() > 0.001);
        }
    }
    out
}

const BPH: u32 = 21_600;
const LIFT_DEG: f64 = 36.0;

fn sides_differ() -> (SynthConfig, Vec<f32>) {
    let mut synth = SynthConfig {
        duration_s: 120.0,
        bph: BPH,
        lift_deg: LIFT_DEG,
        seed: 3,
        impulse_at: 0.66,
        odd_impulse_at: Some(0.3),
        odd_gains: Some([0.3, 0.5, 1.0]),
        gain_jitter: 0.15,
        ..Default::default()
    };
    synth.sounds[1].gain = 0.95;
    let audio = generate(&synth, |_| 300.0, |_| 0.0);
    (synth, audio.samples)
}

fn cfg(escapement: Escapement) -> StreamConfig {
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(BPH);
    cfg.analysis.amplitude.lift_deg = LIFT_DEG;
    cfg.analysis.amplitude.escapement = escapement;
    cfg
}

fn read(escapement: Escapement) -> BeatLog {
    let (synth, samples) = sides_differ();
    analyze_samples(&samples, synth.sample_rate, &cfg(escapement))
}

/// Read as a co-axial, each side is timed on one sound; read as a lever,
/// with the one shared template, as before #2616, about one even beat in
/// seven is timed on the impulse.
#[test]
fn a_co_axial_whose_sides_differ_is_timed_on_one_sound_a_side() {
    let co_axial = read(Escapement::CoAxial);
    let lever = read(Escapement::SwissLever);
    assert_eq!(co_axial.beats.len(), lever.beats.len());
    let side = co_axial.beats.len() / 2;
    assert!(
        strays(&co_axial.beats).iter().all(|&n| n * 100 <= side),
        "{:?}",
        strays(&co_axial.beats)
    );
    assert!(
        strays(&lever.beats)[0] * 10 >= side,
        "{:?}",
        strays(&lever.beats)
    );
}

/// Live times a co-axial's beats as its saved read does: once live has
/// built its template again from the first chunk (#1327), each of its
/// beats lies within 0.01 ms of a saved beat, as on the same sound read as
/// a lever, and its sides are timed on one sound each too.
#[test]
fn live_times_a_co_axial_as_its_saved_read_does() {
    let (synth, samples) = sides_differ();
    let fs = synth.sample_rate as f64;
    let gap = |escapement| {
        let c = cfg(escapement);
        let log = analyze_samples(&samples, synth.sample_rate, &c);
        let mut l = LiveAnalyzer::new(
            synth.sample_rate,
            LiveConfig {
                analysis: c.analysis.clone(),
                ..Default::default()
            },
        );
        for x in samples.chunks(4800) {
            l.push(x);
        }
        let from = l.template_switch_s().expect("built again") + 1.0;
        let to = samples.len() as f64 / fs - 3.0;
        let live: Vec<Beat> = (l.beats().iter())
            .filter(|b| b.time > from && b.time < to)
            .copied()
            .collect();
        assert!(live.len() > 300, "{escapement:?}: {} beats", live.len());
        let worst = (live.iter())
            .map(|b| {
                (log.beats.iter())
                    .map(|x| (x.time - b.time).abs())
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max);
        (worst, strays(l.beats()))
    };
    let (lever, _) = gap(Escapement::SwissLever);
    let (co_axial, live_strays) = gap(Escapement::CoAxial);
    assert!(lever < 1e-5, "{lever}");
    assert!(co_axial < 1e-5, "{co_axial}");
    assert!(live_strays.iter().all(|&n| n <= 3), "{live_strays:?}");
}

/// A co-axial's read resumed from the last read's state, as live reads
/// what it has heard (#2261), is a full read's log to the bit, before the
/// first chunk is whole, across its end and past two chunks.
#[test]
fn a_resumed_co_axial_read_is_a_full_reads_to_the_bit() {
    let (synth, samples) = sides_differ();
    let fs = synth.sample_rate;
    let c = cfg(Escapement::CoAxial);
    let mut from = None;
    for s in [30.0, 47.5, 48.0, 48.5, 70.0, 94.0, 94.5, 110.0] {
        let x = &samples[..((s * fs as f64) as usize).min(samples.len())];
        let (log, next) = analyze_samples_resumed(x, fs, &c, from.take());
        let full = analyze_samples(x, fs, &c);
        assert!(!full.beats.is_empty(), "to {s} s");
        assert!(
            format!("{log:?}") == format!("{full:?}"),
            "to {s} s: the resumed log differs"
        );
        from = next;
    }
}

/// Each beat of `log` matched to the beat of `of` nearest in time: the
/// time it lies later by.
fn later_than(log: &BeatLog, of: &BeatLog) -> Vec<(Beat, f64)> {
    (log.beats.iter())
        .map(|b| {
            let x = (of.beats.iter())
                .min_by(|x, y| (x.time - b.time).abs().total_cmp(&(y.time - b.time).abs()))
                .expect("beats");
            (*b, b.time - x.time)
        })
        .collect()
}

/// The sound with the samples from `from` to `to` played `by` samples
/// late: a beat heard late or, to the end, a jump.
fn played_late(samples: &[f32], from: usize, to: usize, by: usize) -> Vec<f32> {
    let mut x = samples.to_vec();
    for i in (from..to.min(x.len())).rev() {
        x[i] = samples[i - by];
    }
    x
}

/// A beat whose whole sound is heard 1.5 ms late, one a side, is read 1.5
/// ms late on a co-axial as on a lever: its own templates time a side's
/// beats on its drop, and leave a real excursion as found (Trevor on
/// #2616).
#[test]
fn an_excursion_reads_on_a_co_axial_as_on_a_lever() {
    let (synth, samples) = sides_differ();
    let fs = synth.sample_rate as f64;
    let by = (0.0015 * fs).round() as usize;
    let c = cfg(Escapement::CoAxial);
    let clean = analyze_samples(&samples, synth.sample_rate, &c);
    let at = |t: f64| {
        *(clean.beats.iter())
            .find(|b| b.time > t && b.is_good())
            .expect("a beat")
    };
    let first = at(60.0);
    let shifted = [first, at(first.time + 0.1)];
    assert_ne!(shifted[0].index % 2, shifted[1].index % 2);
    let mut x = samples.clone();
    for b in shifted {
        let mid = (b.time * fs) as usize;
        x = played_late(
            &x,
            mid - (0.025 * fs) as usize,
            mid + (0.025 * fs) as usize,
            by,
        );
    }
    let late = |e| {
        let c = cfg(e);
        let full = analyze_samples(&samples, synth.sample_rate, &c);
        let log = analyze_samples(&x, synth.sample_rate, &c);
        later_than(&log, &full)
    };
    let (co_axial, lever) = (late(Escapement::CoAxial), late(Escapement::SwissLever));
    for b in shifted {
        let of = |l: &[(Beat, f64)]| {
            (l.iter())
                .min_by(|x, y| {
                    (x.0.time - b.time)
                        .abs()
                        .total_cmp(&(y.0.time - b.time).abs())
                })
                .expect("beat")
                .1
        };
        let (co, le) = (of(&co_axial), of(&lever));
        assert!((co - 0.0015).abs() < 1e-4, "beat {}: {co} s late", b.index);
        if b.index % 2 == 1 {
            assert!(
                (co - le).abs() < 1e-4,
                "beat {}: {co} s, lever {le} s",
                b.index
            );
        }
    }
    let others = (co_axial.iter())
        .filter(|(b, _)| shifted.iter().all(|s| (s.time - b.time).abs() > 0.1))
        .map(|(_, d)| d.abs())
        .fold(0.0, f64::max);
    assert!(others < 5e-5, "{others} s");
}

/// A watch that jumps 2 ms late is read on a co-axial, as on a lever, 2 ms
/// late from the jump on: its beats are moved onto its drop as before the
/// jump, not back onto where the jump left them.
#[test]
fn a_jump_reads_on_a_co_axial_as_on_a_lever() {
    let (synth, samples) = sides_differ();
    let fs = synth.sample_rate as f64;
    let c = cfg(Escapement::CoAxial);
    let clean = analyze_samples(&samples, synth.sample_rate, &c);
    let after = *(clean.beats.iter())
        .find(|b| b.time > 61.0)
        .expect("a beat");
    let from = ((after.time - 0.04) * fs) as usize;
    let x = played_late(&samples, from, samples.len(), (0.002 * fs).round() as usize);
    let late = |e| {
        let c = cfg(e);
        let full = analyze_samples(&samples, synth.sample_rate, &c);
        let log = analyze_samples(&x, synth.sample_rate, &c);
        later_than(&log, &full)
    };
    let (co_axial, lever) = (late(Escapement::CoAxial), late(Escapement::SwissLever));
    let off = |l: &[(Beat, f64)], odd_only: bool| {
        (l.iter())
            .filter(|(b, _)| b.time > after.time && b.time < 117.0)
            .filter(|(b, _)| !odd_only || b.index % 2 == 1)
            .map(|(_, d)| (d - 0.002).abs())
            .fold(0.0, f64::max)
    };
    assert!(off(&co_axial, false) < 1e-4, "{} s", off(&co_axial, false));
    assert!(off(&lever, true) < 1e-4, "{} s", off(&lever, true));
}

/// Live times a co-axial on its sides' own templates from when it locks
/// on, before it has heard enough to build its template again from the
/// first chunk (#1327): its lock-on template carries them too.
#[test]
fn live_locks_on_to_a_co_axial_with_its_own_sides() {
    let (synth, samples) = sides_differ();
    let c = cfg(Escapement::CoAxial);
    let log = analyze_samples(&samples, synth.sample_rate, &c);
    let mut l = LiveAnalyzer::new(
        synth.sample_rate,
        LiveConfig {
            analysis: c.analysis.clone(),
            ..Default::default()
        },
    );
    let to = 30.0;
    for x in samples[..(to * synth.sample_rate as f64) as usize].chunks(4800) {
        l.push(x);
    }
    assert!(l.template_switch_s().is_none());
    let early: Vec<Beat> = (l.beats().iter())
        .filter(|b| b.time > 5.0 && b.time < to - 3.0)
        .copied()
        .collect();
    assert!(early.len() > 100, "{} beats", early.len());
    let far = (early.iter())
        .filter(|b| {
            (log.beats.iter())
                .map(|x| (x.time - b.time).abs())
                .fold(f64::INFINITY, f64::min)
                > 0.001
        })
        .count();
    assert!(far * 100 <= early.len(), "{far} of {}", early.len());
}

/// The sound 1.2 ms before the drop, seconds (#2641).
const BEFORE_DROP_S: f64 = 0.0012;

/// A co-axial with a loud sound [`BEFORE_DROP_S`] before its drop, whose
/// gain over the sound's is `drop_gain`, that sound ringing on for
/// `decay_s` (#2641, Norm 71's acceptance 1): long, and the envelope never
/// dips below half the drop's height between the two; short, and it dips
/// clear. `impulse_gain` 0 leaves the drop alone. The sound, and its
/// beats as read as a co-axial.
fn loud_before_the_drop(
    decay_s: f64,
    drop_gain: f64,
    impulse_gain: f64,
) -> (f64, Vec<f32>, BeatLog) {
    // At 300° and a 36° lift the unlock comes 6.37 ms before the drop at
    // 21,600 bph, so a sound 1.2 ms before the drop sits 0.81 of the way.
    let to_drop_s = 1.0 / 3.0 / std::f64::consts::PI * (LIFT_DEG / 600.0).asin();
    let mut synth = SynthConfig {
        duration_s: 60.0,
        bph: BPH,
        lift_deg: LIFT_DEG,
        seed: 5,
        impulse_at: 1.0 - BEFORE_DROP_S / to_drop_s,
        gain_jitter: 0.05,
        ..Default::default()
    };
    synth.sounds[1].gain = impulse_gain;
    synth.sounds[1].decay_s = decay_s;
    synth.sounds[2].gain = drop_gain;
    let audio = generate(&synth, |_| 300.0, |_| 0.0);
    let log = analyze_samples(&audio.samples, synth.sample_rate, &cfg(Escapement::CoAxial));
    (synth.sample_rate as f64, audio.samples, log)
}

/// The edges amplitude reads on the template of `samples` cut at `times`,
/// the drop's peaks, on a [`UnlockWindow::SHORT`] template.
fn edges_at(samples: &[f32], fs: f64, times: &[f64]) -> Edges {
    let c = cfg(Escapement::CoAxial);
    let env = envelope(samples, fs, &c.analysis.envelope);
    let w = UnlockWindow::SHORT;
    let t = trimmed_template_from(&env, fs, times, w.pre_s).expect("a template");
    edges(&t, fs, w.origin(fs), c.analysis.amplitude.onset_fraction).expect("edges")
}

/// Norm 71's acceptance 1 on #2641. Where beat timing puts a side's beats
/// on a drop that stands at 0.6 of a louder sound 1.2 ms before it, with
/// no dip below half between, the drop edge lies on the drop's own rise,
/// within 0.3 ms of where the drop alone puts it, and the side is not
/// apart, so it gives no amplitude ([`Edges::not_apart`]). With a clear
/// dip between, the same drop reads the synth's 300° within 1°. The
/// beats are cut on the drops' peaks, BEFORE_DROP_S after where a co-axial
/// read times the louder sound, as beat timing has the Omega 9906's Tick.
#[test]
fn a_drop_not_apart_from_a_louder_sound_gives_no_amplitude() {
    let (fs, loud, log) = loud_before_the_drop(0.0011, 0.2, 1.0);
    let drops: Vec<f64> = (log.beats.iter())
        .filter(|b| b.is_good())
        .map(|b| b.time + BEFORE_DROP_S)
        .filter(|t| t + 0.03 < loud.len() as f64 / fs)
        .collect();
    assert!(drops.len() > 300, "{} beats", drops.len());
    let (_, alone, _) = loud_before_the_drop(0.0011, 0.2, 0.0);
    let (_, dip, _) = loud_before_the_drop(0.0002, 0.2, 1.0);
    let ms = |i: f64| (i - UnlockWindow::SHORT.origin(fs) as f64) / fs * 1000.0;
    let [lumpy, alone, dip] = [&loud, &alone, &dip].map(|x| edges_at(x, fs, &drops));
    assert!(lumpy.not_apart, "{lumpy:?}");
    assert!(
        (ms(lumpy.drop) - ms(alone.drop)).abs() <= 0.3,
        "drop edge {:.3} ms, the drop alone's {:.3} ms",
        ms(lumpy.drop),
        ms(alone.drop)
    );
    assert!(!alone.not_apart && !dip.not_apart, "{alone:?} {dip:?}");
    let osc = 2.0 * 3600.0 / BPH as f64;
    let deg = |e: &Edges| side_deg((e.drop - e.unlock) / fs, osc, LIFT_DEG);
    let a = deg(&dip).expect("an amplitude with a clear dip");
    assert!((a - 300.0).abs() <= 1.0, "{a:.2}°");
    if std::env::var_os("SHOW_2641").is_some() {
        println!(
            "drop {:.3} ms, alone {:.3} ms, with a dip {:.3} ms, {a:.2}°; lumpy {:?}",
            ms(lumpy.drop),
            ms(alone.drop),
            ms(dip.drop),
            deg(&lumpy)
        );
    }
}

/// A real Tock of two like sounds 2 ms apart is timed on one of them
/// throughout (#4045): the first 50 s of the corpus take
/// omega8500_coaxial_DU_16h (CC0). With no drop edge on the windows whose
/// sound is still over half height 2 ms before the drop's peak, the take's
/// own averaged beat was kept over the lock's; it times this Tock on
/// either sound by turns, and the beat error read 1.18 ms.
#[test]
fn a_real_tock_of_two_like_sounds_is_timed_on_one() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/omega8500_coaxial_DU_50s.flac");
    let a = timegrapher_core::audio::load(&path).unwrap();
    let mut c = StreamConfig::default();
    c.analysis.bph = Some(25_200);
    c.analysis.amplitude.lift_deg = 38.0;
    c.analysis.amplitude.escapement = Escapement::CoAxial;
    let log = analyze_samples(&a.samples, a.sample_rate, &c);
    let m = timegrapher_core::session::measure(&log, None, 0.0, log.duration_s);
    let ms = m.beat_error_unlock_ms.expect("a beat error");
    assert!((ms.abs() - 0.12).abs() < 0.03, "beat error {ms} ms");
    let us = m.jitter_us.expect("a scatter");
    assert!(us < 100.0, "scatter {us} us");
}

/// The same sound reads the same wherever its take starts (#2616, #3833):
/// the last 30 s of a real 8500, whose Tock ends in two like sounds 2 ms
/// apart, in takes from twelve places before it. The start used to decide
/// which of the two was the drop, so the rate moved by 0.07 s/d, and from
/// two of the places no amplitude was given. The amplitude moved too, as the
/// Tock's edge went from the drop to a small sound before it (#4110).
#[test]
fn a_co_axial_reads_the_same_wherever_it_starts() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/omega8500_coaxial_DU_50s.flac");
    let a = timegrapher_core::audio::load(&path).unwrap();
    let mut c = cfg(Escapement::CoAxial);
    c.analysis.bph = Some(25_200);
    c.analysis.amplitude.lift_deg = 38.0;
    let fs = a.sample_rate as f64;
    let starts = [
        0.0, 0.05, 0.1, 0.2, 0.37, 0.5, 1.0, 2.1, 3.7, 5.0, 8.3, 12.6,
    ];
    let read = starts.map(|from| {
        let x = &a.samples[(from * fs) as usize..];
        let log = analyze_samples(x, a.sample_rate, &c);
        let m = timegrapher_core::session::measure(&log, None, 20.0 - from, 50.0 - from);
        let amplitude = m.amplitude_deg;
        let amplitude = amplitude.unwrap_or_else(|| panic!("from {from} s: no amplitude"));
        // A take of 30 s has it too (Norm on #4148).
        let short = analyze_samples(&x[..(30.0 * fs) as usize], a.sample_rate, &c);
        let m30 = timegrapher_core::session::measure(&short, None, 0.0, 30.0);
        assert!(
            m30.amplitude_deg.is_some(),
            "30 s from {from} s: no amplitude"
        );
        // The side a take starts on is its even one, so only the size of
        // the beat error is the same.
        (
            m.rate_s_per_day.unwrap(),
            m.beat_error_unlock_ms.unwrap().abs(),
            amplitude,
        )
    });
    let apart = |x: [f64; 12]| {
        x.iter().copied().fold(f64::MIN, f64::max) - x.iter().copied().fold(f64::MAX, f64::min)
    };
    let (rate, beat_error) = (apart(read.map(|r| r.0)), apart(read.map(|r| r.1)));
    assert!(rate < 0.02, "rates {rate} s/d apart: {read:?}");
    assert!(
        beat_error < 0.015,
        "beat errors {beat_error} ms apart: {read:?}"
    );
    let amplitude = apart(read.map(|r| r.2));
    assert!(
        amplitude < 3.0,
        "amplitudes {amplitude} degrees apart: {read:?}"
    );
}

/// The beat's shape a session gives and a kept analysis stores is the one
/// `shape` reads: on a co-axial, both with its own drop edge (#4110).
#[test]
fn a_co_axials_shape_is_one_whoever_asks() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/omega8500_coaxial_DU_50s.flac");
    let a = timegrapher_core::audio::load(&path).unwrap();
    let mut c = cfg(Escapement::CoAxial).analysis;
    c.bph = Some(25_200);
    c.amplitude.lift_deg = 38.0;
    let read = analyze(&a, &c);
    let fs = a.sample_rate as f64;
    let bph = read.summary.bph;
    let report = shape_report(&a, &c, &read);
    let shape = Escapement::CoAxial;
    let stored = measure_shape(&a.samples, fs, &read.beats, bph, 0.0, shape).expect("a shape");
    let asked = shape_summary(&report, 0.0, a.samples.len() as f64 / fs);
    assert_eq!(format!("{stored:?}"), format!("{asked:?}"));
    // The time to the drop, which the summary leaves out, is the one figure
    // here that a lever's edge moves.
    let env = envelope(&a.samples, fs, &c.envelope);
    let to_drop = |r: &ShapeReport| r.odd.windows.unlock_to_drop_ms;
    let read_for = |e| to_drop(&of_beats(&env, fs, &read.beats, bph, e));
    let (co_axial, lever) = (read_for(shape), read_for(Escapement::SwissLever));
    assert_eq!(co_axial, to_drop(&report));
    assert!(co_axial > lever + 0.3, "{co_axial} ms, {lever} ms");
}

/// Set to another escapement while listening, soon after the watch is found
/// or later, the beats from there on are timed exactly as if it had been set
/// from the start (#2616).
#[test]
fn live_set_to_another_escapement_times_its_later_beats_for_it() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/omega8500_coaxial_DU_50s.flac");
    let a = timegrapher_core::audio::load(&path).unwrap();
    let beats = |from: Escapement, to: Escapement, at_s: usize| {
        let mut c = LiveConfig::default();
        c.analysis.bph = Some(25_200);
        c.analysis.amplitude.escapement = from;
        let mut live = LiveAnalyzer::new(a.sample_rate, c);
        let (before, after) = a.samples.split_at(at_s * a.sample_rate as usize);
        live.push(before);
        live.set_escapement(to);
        live.push(after);
        let late = live.beats().iter().filter(|b| b.time > 25.0);
        late.map(|b| b.time).collect::<Vec<f64>>()
    };
    let (lever, co_axial) = (Escapement::SwissLever, Escapement::CoAxial);
    for (was, set) in [(lever, co_axial), (co_axial, lever)] {
        let want = beats(set, set, 20);
        for at_s in [6, 20] {
            assert_eq!(beats(was, set, at_s), want, "to {set:?} at {at_s} s");
        }
        assert_ne!(beats(was, was, 20), want);
    }
}

/// The same once live has built its template again from the first chunk
/// (#1327), while a lever was set.
#[test]
fn a_co_axial_set_after_the_template_is_built_again_is_timed_as_one() {
    let (synth, samples) = sides_differ();
    let beats = |from: Escapement, to: Escapement| {
        let c = LiveConfig {
            analysis: cfg(from).analysis,
            ..Default::default()
        };
        let mut live = LiveAnalyzer::new(synth.sample_rate, c);
        let (before, after) = samples.split_at(70 * synth.sample_rate as usize);
        live.push(before);
        assert!(live.template_switch_s().is_some(), "built again");
        live.set_escapement(to);
        live.push(after);
        let late = live.beats().iter().filter(|b| b.time > 75.0);
        late.map(|b| b.time).collect::<Vec<f64>>()
    };
    let (lever, co_axial) = (Escapement::SwissLever, Escapement::CoAxial);
    let want = beats(co_axial, co_axial);
    assert!(want.len() > 200, "{} beats", want.len());
    assert_eq!(beats(lever, co_axial), want);
    assert_ne!(beats(lever, lever), want);
}
