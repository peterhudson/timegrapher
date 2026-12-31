use super::*;
use crate::synth::Rng;

fn pt(angle_deg: f64, rate: f64, se: f64) -> Point {
    Point {
        angle_deg,
        rate_s_per_day: rate,
        rate_se: Some(se),
        amplitude_deg: Some(180.0),
        amplitude_se: Some(1.0),
    }
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// Signed difference of two angles, degrees, -180 to 180.
fn angle_off(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

/// Four positions 90° apart with equal ±: the closed form, a = (r0 −
/// r180)/2, b = (r90 − r270)/2, m the mean, SE(a) = ½√(se0² + se180²),
/// and the one check left, the cos 2α term (r0 + r180 − r90 − r270)/4 with
/// SE ¼√Σse². With that term 0 the ±s are those; where the four rates
/// scatter past their ±, the wave's are wider by |cos 2α| ÷ its SE, the
/// root of the χ² of the one position to spare (#4359, Norm 268).
#[test]
fn four_positions_give_the_closed_form_and_its_se() {
    closed_form([-282.1, 98.05, 486.0, 105.85], 1.0);
    closed_form([-282.1, 46.2, 486.0, 54.0], 25.925 / 1.5);
}

/// The fit of `rates` at 0°, 90°, 180° and 270°, ± 3 each, against its
/// closed form, the wave's ±s `wider` times it.
fn closed_form([r0, r90, r180, r270]: [f64; 4], wider: f64) {
    let s = 3.0;
    let f = fit(
        &[
            pt(0.0, r0, s),
            pt(90.0, r90, s),
            pt(180.0, r180, s),
            pt(270.0, r270, s),
        ],
        None,
    )
    .unwrap();
    let (a, b) = ((r0 - r180) / 2.0, (r90 - r270) / 2.0);
    let size = a.hypot(b);
    let w = f.wave;
    assert!(close(w.mean.value, (r0 + r90 + r180 + r270) / 4.0, 1e-9));
    assert!(close(w.size.value, size, 1e-9));
    assert!(close(
        w.peak_deg.value,
        b.atan2(a).to_degrees().rem_euclid(360.0),
        1e-9
    ));
    // The user's 8-angle fit put the fast side at 181°.
    assert!(close(w.peak_deg.value, 180.6, 0.05), "{}", w.peak_deg.value);
    let se_ab = 0.5 * (2.0 * s * s).sqrt() * wider;
    assert!(close(w.size.se.unwrap(), se_ab, 1e-9));
    // The angle's ± by test inversion: asin(1.96·σ⊥/size)/1.96, which is
    // the delta method's σ⊥/size at a high signal, to within 0.01% where
    // nothing is widened.
    let inverted = (1.96 * se_ab / size).asin().to_degrees() / 1.96;
    assert!(close(w.peak_deg.se.unwrap(), inverted, 1e-9));
    if wider == 1.0 {
        assert!(close(
            inverted,
            (se_ab / size).to_degrees(),
            1e-4 * inverted
        ));
    }
    let d = f.shape_cos2_s_per_day.unwrap();
    assert!(close(d.value, (r0 + r180 - r90 - r270) / 4.0, 1e-9));
    assert!(close(d.se.unwrap(), (4.0 * s * s).sqrt() / 4.0, 1e-9));
    assert!(
        f.shape_sin2_s_per_day.is_none(),
        "sin 2α is zero at 90° steps"
    );
}

/// Eight positions 45° apart recover a wave and both twice-round terms.
#[test]
fn eight_positions_recover_the_wave_and_both_shape_terms() {
    let rate = |deg: f64| {
        let t = deg.to_radians();
        5.0 + 30.0 * (t - 100f64.to_radians()).cos() + 4.0 * (2.0 * t).cos() - 3.0 * (2.0 * t).sin()
    };
    let pts: Vec<Point> = (0..8)
        .map(|i| pt(45.0 * f64::from(i), rate(45.0 * f64::from(i)), 1.0))
        .collect();
    let f = fit(&pts, None).unwrap();
    assert!(close(f.wave.size.value, 30.0, 1e-9));
    assert!(close(f.wave.peak_deg.value, 100.0, 1e-9));
    assert!(close(f.wave.mean.value, 5.0, 1e-9));
    assert!(close(f.shape_cos2_s_per_day.unwrap().value, 4.0, 1e-9));
    assert!(close(f.shape_sin2_s_per_day.unwrap().value, -3.0, 1e-9));
    assert_eq!(f.positions, 8);
}

/// Three positions fix the wave exactly and leave no check on its shape;
/// two cannot fix it.
#[test]
fn three_positions_fit_without_a_shape_check_and_two_do_not_fit() {
    let rate = |deg: f64| 2.0 + 10.0 * (deg.to_radians() - 1.0).cos();
    let three = [
        pt(0.0, rate(0.0), 1.0),
        pt(90.0, rate(90.0), 1.0),
        pt(180.0, rate(180.0), 1.0),
    ];
    let f = fit(&three, None).unwrap();
    assert!(close(f.wave.size.value, 10.0, 1e-9));
    assert!(close(f.wave.peak_deg.value, 1f64.to_degrees(), 1e-9));
    assert!(f.shape_cos2_s_per_day.is_none() && f.shape_sin2_s_per_day.is_none());
    assert!(fit(&three[..2], None).is_none());
}

/// A position without a ± leaves the fit's figures without one; one
/// without an amplitude leaves the heavy spot out.
#[test]
fn a_missing_se_or_amplitude_is_carried_through() {
    let mut pts: Vec<Point> = (0..4)
        .map(|i| pt(90.0 * f64::from(i), f64::from(i), 1.0))
        .collect();
    pts[2].rate_se = None;
    let f = fit(&pts, None).unwrap();
    assert!(f.wave.size.se.is_none() && f.wave.peak_deg.se.is_none());
    assert!(f.shape_cos2_s_per_day.unwrap().se.is_none());
    pts[1].amplitude_deg = None;
    let f = fit(&pts, None).unwrap();
    assert_eq!(f.withheld, Some(Withheld::NoAmplitude));
    assert!(f.heavy_spot.is_none() && f.amplitude_wave.is_none());
}

/// f = 2·J1(θ)/θ at the ruling's figures.
#[test]
fn the_amplitude_factor_matches_the_ruling() {
    assert!(close(amplitude_factor(0.0), 1.0, 1e-15));
    for (deg, want) in [
        (180.0, 0.181),
        (200.0, 0.08),
        (230.0, -0.036),
        (250.0, -0.088),
        (270.0, -0.12),
    ] {
        let f = amplitude_factor(deg);
        assert!(close(f, want, 0.006), "{deg}: {f}");
    }
    assert!(close(amplitude_factor(NULL_AMPLITUDE_DEG), 0.0, 1e-3));
    // f′ per degree: zero at rest, and the analytic series against a
    // central difference across the range a balance reaches.
    assert!(close(amplitude_factor_slope(0.0), 0.0, 1e-15));
    for deg in [30.0, 120.0, 180.0, 219.5, 260.0, 330.0] {
        let h = 1e-4;
        let diff = (amplitude_factor(deg + h) - amplitude_factor(deg - h)) / (2.0 * h);
        let slope = amplitude_factor_slope(deg);
        assert!(close(slope, diff, 1e-8), "{deg}: {slope} vs {diff}");
    }
    // Its deepest, near 300°, about -0.13.
    let deepest = (250..340)
        .map(|d| amplitude_factor(f64::from(d)))
        .fold(f64::INFINITY, f64::min);
    assert!(close(deepest, -0.132, 0.003), "{deepest}");
}

/// The null band: 219.5° within 2 SE plus 8% of the amplitude.
#[test]
fn the_null_band_reaches_two_se_and_eight_percent() {
    assert!(!in_null_band(203.0, Some(0.0)));
    assert!(in_null_band(204.0, Some(0.0)));
    assert!(in_null_band(238.0, None));
    assert!(!in_null_band(239.0, None));
    // A wide ± reaches further.
    assert!(in_null_band(197.0, Some(4.0)));
    assert!(!in_null_band(195.0, Some(4.0)));
    assert!(!in_null_band(180.0, Some(2.0)));
}

#[test]
fn hours_are_named_on_the_half_hour() {
    assert_eq!(hour_code(0.0), "12H");
    assert_eq!(hour_code(181.0), "6H");
    assert_eq!(hour_code(359.0), "12H");
    assert_eq!(hour_code(45.0), "1H30");
    assert_eq!(hour_code(315.0), "10H30");
    assert_eq!(hour_code(-90.0), "9H");
}

/// Synthetic positions: a poise error `u` (s/d at a small swing) with the
/// heavy spot lowest at rest with `psi` at the top, each position at true
/// amplitude `amp` plus `amp_wave`·cos(α − 90°), isochronism `iso` s/d per
/// degree, and rate noise of each position's ±. Each amplitude is read
/// with its declared 1° noise, then scaled by `lift` (a lift angle that
/// much out).
struct Truth {
    u: f64,
    psi: f64,
    amp: f64,
    amp_wave: f64,
    iso: f64,
    lift: f64,
}

const TRUTH: Truth = Truth {
    u: 0.0,
    psi: 130.0,
    amp: 180.0,
    amp_wave: 0.0,
    iso: 0.0,
    lift: 1.0,
};

/// Each position's rate ±, s/d: 1.5 to 2.5, 2 on average.
const RATE_SE_MEAN: f64 = 2.0;

fn synthetic(rng: &mut Rng, angles: &[f64], t: &Truth) -> Vec<Point> {
    angles
        .iter()
        .map(|&deg| {
            let a = t.amp + t.amp_wave * (deg - 90.0).to_radians().cos();
            let se = RATE_SE_MEAN - 0.5 + rng.next_f64();
            let truth = 3.0
                + t.u * amplitude_factor(a) * (deg - t.psi).to_radians().cos()
                + t.iso * (a - t.amp);
            Point {
                angle_deg: deg,
                rate_s_per_day: truth + se * rng.normal(),
                rate_se: Some(se),
                amplitude_deg: Some(t.lift * (a + rng.normal())),
                amplitude_se: Some(1.0),
            }
        })
        .collect()
}

fn eight() -> Vec<f64> {
    (0..8).map(|i| 45.0 * f64::from(i)).collect()
}

/// The poise error `u` whose rate wave at `amp` is `k` of its ± over `n`
/// positions: each coefficient's ± is about se·√(2/n), and the wave is
/// u·|f(amp)|.
fn u_at(k: f64, amp: f64, n: usize) -> f64 {
    k * RATE_SE_MEAN * (2.0 / n as f64).sqrt() / amplitude_factor(amp).abs()
}

/// Seeds the coverage runs use, fresh for the final run of the math review
/// of #1485 (3041–3059 and 5001–5040 were seen while fixing): 100 tests on
/// each.
const SEEDS: std::ops::RangeInclusive<u64> = 3061..=3069;

/// Runs `trial` 100 times on each of [`SEEDS`].
fn over_seeds(mut trial: impl FnMut(&mut Rng)) {
    for seed in SEEDS {
        let mut rng = Rng::new(seed);
        for _ in 0..100 {
            trial(&mut rng);
        }
    }
}

fn share(hits: usize, of: usize) -> f64 {
    hits as f64 / of.max(1) as f64
}

/// The ruling's acceptance cases. Either side of 219.5° (180° and 260°),
/// with a wave 4 SE clear and one far clear, the heavy spot is stated in
/// all but a few tests and its ± holds the true angle in about 95 of 100
/// of those; the measured fastest hour turns half round between the two;
/// with the lift 7% out (0.93×) at 260° it is never flipped; at 225° it
/// is withheld.
#[test]
fn the_heavy_spot_is_recovered_either_side_of_the_null_and_withheld_in_it() {
    for (amp, k, lift) in [
        (180.0, 4.0, 1.0),
        (260.0, 4.0, 1.0),
        (180.0, 25.0, 1.0),
        (260.0, 25.0, 1.0),
        (260.0, 4.0, 0.93),
    ] {
        let t = Truth {
            u: u_at(k, amp, 8),
            amp,
            lift,
            ..TRUTH
        };
        let (mut named, mut covered, mut trials) = (0, 0, 0);
        over_seeds(|rng| {
            trials += 1;
            let f = fit(&synthetic(rng, &eight(), &t), None).unwrap();
            let Some(h) = f.heavy_spot else {
                // A lift 7% out can carry a reading into the null band.
                let band = lift != 1.0 && matches!(f.withheld, Some(Withheld::NullBand { .. }));
                assert!(
                    band || f.withheld == Some(Withheld::WithinNoise),
                    "{amp} {k}"
                );
                return;
            };
            named += 1;
            let off = angle_off(h.peak_deg.value, t.psi);
            assert!(
                off.abs() < 90.0,
                "{amp}° {k} SE lift {lift}: flipped, {off}"
            );
            covered += usize::from(off.abs() <= 1.96 * h.peak_deg.se.unwrap());
            if k > 10.0 {
                let fastest = if amp < NULL_AMPLITUDE_DEG {
                    130.0
                } else {
                    310.0
                };
                assert!(angle_off(f.wave.peak_deg.value, fastest).abs() < 15.0);
            }
        });
        let (stated, cover) = (share(named, trials), share(covered, named));
        println!("heavy spot {amp}° {k} SE lift {lift}: stated {stated:.3}, covered {cover:.3}");
        if lift == 1.0 {
            assert!(stated >= 0.9, "{amp}° {k} SE: stated {stated}");
        }
        if lift == 1.0 {
            assert!((0.92..=0.975).contains(&cover), "{amp}° {k} SE: {cover}");
        }
    }
    let mut rng = Rng::new(3061);
    let t = Truth {
        u: 300.0,
        amp: 225.0,
        ..TRUTH
    };
    let f = fit(&synthetic(&mut rng, &eight(), &t), None).unwrap();
    assert!(f.heavy_spot.is_none());
    assert!(matches!(f.withheld, Some(Withheld::NullBand { .. })));
    assert!(
        f.heavy_text
            .ends_with("poise barely moves the rate. Heavy spot not stated."),
        "{}",
        f.heavy_text
    );
}

/// Seeded coverage of the measured wave's ±, with a wave 4 SE clear and
/// with none, on four and eight positions and with one of four missing:
/// the size and angle ± (or with no wave, the cos and sin components', as
/// a size is never below zero) hold the truth in about 95 of 100 tests.
/// With no wave the gate names a direction in about 4.55% of tests, the
/// share of a two-dimensional normal beyond [`CLEAR_SIZE_SE`]; with a wave
/// 4 SE clear, in nearly all. With one of four stops missing that wave is
/// less than 4 of its own ±, and 0.787 of tests name it (60,000 of them,
/// worked apart from this code), less 3 SE of a share over 900 tests. With
/// four, whose one position to spare can widen the ±, 0.850 do (600,000 of
/// them, #4359), less 3 SE likewise.
#[test]
fn the_measured_waves_se_covers_the_true_wave() {
    for (angles, k) in [
        (vec![0.0, 90.0, 180.0, 270.0], 4.0),
        (eight(), 4.0),
        (vec![0.0, 90.0, 270.0], 4.0),
        (vec![0.0, 90.0, 180.0, 270.0], 0.0),
        (eight(), 0.0),
    ] {
        let t = Truth {
            u: u_at(k, 180.0, angles.len().max(4)),
            ..TRUTH
        };
        let size = t.u * amplitude_factor(180.0);
        let (mut hits, mut named, mut trials) = ([0usize; 2], 0, 0);
        over_seeds(|rng| {
            trials += 1;
            let pts = synthetic(rng, &angles, &t);
            let w = fit(&pts, None).unwrap().wave;
            named += usize::from(clear(&w.size));
            if k > 0.0 {
                hits[0] += usize::from((w.size.value - size).abs() <= 1.96 * w.size.se.unwrap());
                let off = angle_off(w.peak_deg.value, t.psi);
                hits[1] += usize::from(off.abs() <= 1.96 * w.peak_deg.se.unwrap());
            } else {
                let rad = w.peak_deg.value.to_radians();
                let (a, b) = (w.size.value * rad.cos(), w.size.value * rad.sin());
                let ses: Vec<f64> = pts.iter().map(|p| p.rate_se.unwrap()).collect();
                let (sa, sb) = component_ses(&pts, &ses);
                hits[0] += usize::from(a.abs() <= 1.96 * sa);
                hits[1] += usize::from(b.abs() <= 1.96 * sb);
            }
        });
        let named = share(named, trials);
        let cover = hits.map(|h| share(h, trials));
        println!(
            "wave {} positions {k} SE: covered {cover:.3?}, named {named:.3}",
            angles.len()
        );
        for c in cover {
            assert!((0.92..=0.975).contains(&c), "{angles:?} {k} SE: {c}");
        }
        if k > 0.0 {
            let least = match angles.len() {
                3 => 0.73,
                4 => 0.81,
                _ => 0.9,
            };
            assert!(named >= least, "{angles:?}: named {named}");
        } else {
            assert!((0.02..=0.07).contains(&named), "{angles:?}: named {named}");
        }
    }
}

/// Noise alone, eight stops of a watch with nothing to find: a heavy spot,
/// a fastest hour and the amplitude's own wave are each named in about 1
/// test in 31: 1 in 22, as anything else is past 2 of its ±, and not 1 in
/// 7, as a size past 2 of its ± would be (#4302), less those whose stops
/// chance to scatter past their ±s, which widens the wave's (#4359).
#[test]
fn noise_alone_names_a_heavy_spot_in_about_one_test_in_31() {
    const TESTS: usize = 20_000;
    let mut rng = Rng::new(4302);
    let mut named = [0usize; 3];
    for _ in 0..TESTS {
        let f = fit(&synthetic(&mut rng, &eight(), &TRUTH), None).unwrap();
        named[0] += usize::from(f.heavy_spot.is_some());
        named[1] += usize::from(f.wave_clear);
        named[2] += usize::from(!f.caveats.is_empty());
    }
    let named = named.map(|n| share(n, TESTS));
    println!("noise alone: heavy spot, fastest hour, amplitude wave {named:.4?}");
    for n in named {
        assert!((0.028..=0.037).contains(&n), "{named:?}");
    }
    // The limit is the same 1 in 22 as the comparison's own bar for two figures.
    let bar = crate::poise_compare::agree_chi2().sqrt();
    assert!(close(CLEAR_SIZE_SE, bar, 0.005), "{bar}");
}

/// The SEs of the cos and sin coefficients of the weighted fit, worked
/// the long way for the null check.
fn component_ses(pts: &[Point], ses: &[f64]) -> (f64, f64) {
    let rows: Vec<Vec<f64>> = pts
        .iter()
        .map(|p| {
            let t = p.angle_deg.to_radians();
            vec![1.0, t.cos(), t.sin()]
        })
        .collect();
    let y = vec![0.0; pts.len()];
    let (_, cov) = wls(&rows, &y, Some(ses)).unwrap();
    let c = cov.unwrap();
    (c[1][1].sqrt(), c[2][2].sqrt())
}

/// The isochronism alias: no poise error, but the amplitude varies once
/// round the dial and the rate follows it. With no slope known, the
/// amplitude wave is named; with the slope taken off, the heavy spot is
/// withheld as within the noise.
#[test]
fn an_amplitude_wave_through_isochronism_is_named_or_taken_off() {
    let mut rng = Rng::new(3061);
    let t = Truth {
        amp_wave: 12.0,
        iso: 0.8,
        ..TRUTH
    };
    let pts = synthetic(&mut rng, &eight(), &t);
    let f = fit(&pts, None).unwrap();
    assert!(
        matches!(f.caveats.as_slice(), [Caveat::AmplitudeWave { size_deg, .. }] if close(*size_deg, 12.0, 2.0)),
        "{:?}",
        f.caveats
    );
    assert!(
        f.heavy_text
            .contains("so part of the wave may be isochronism."),
        "{}",
        f.heavy_text
    );
    assert!(clear(&f.wave.size), "the alias shows in the rate wave");
    let slope = Slope {
        s_per_day_per_deg: 0.8,
        se: 0.01,
    };
    let f = fit(&pts, Some(slope)).unwrap();
    assert!(matches!(
        f.caveats.as_slice(),
        [Caveat::IsochronismRemoved { .. }]
    ));
    assert_eq!(f.withheld, Some(Withheld::WithinNoise));
    let flat = synthetic(&mut rng, &eight(), &Truth { u: 300.0, ..TRUTH });
    assert!(fit(&flat, None).unwrap().caveats.is_empty());
}

/// The slope's ± is common to every position (Norm's correction), and
/// taking it off carries each amplitude's own noise into its rate; f(θ̂)
/// carries it into the regressor. With the amplitude going once round and
/// the slope given as the true one plus its ± drawn once per test, the
/// heavy spot's ± holds the true angle in about 95 of 100 tests where it
/// is stated, with the wave 4 and 3 SE clear on the full ±. The shares
/// stated were set before the run from a wave k SE clear in two normal
/// components, P(|Û| > 2.49 SE): 0.953 at 4 and 0.757 at 3, less 3 SE of a
/// share over 900 tests (0.932 and 0.714), rounded down to 0.92 and 0.70
/// for the ± itself being estimated. Naming only the larger sizes, whose
/// angle ± is the narrower, costs a little: the ± holds 0.936 at 3 (0.944
/// past 2 SE), less 3 SE of a share over 680 tests, 0.908, rounded down.
#[test]
fn a_slopes_common_error_is_carried_into_the_heavy_spot() {
    let sigma = 0.15;
    for (k, least_stated, least_held) in [(4.0, 0.92, 0.92), (3.0, 0.70, 0.90)] {
        let base = Truth {
            amp_wave: 12.0,
            iso: 0.8,
            ..TRUTH
        };
        let t = Truth {
            u: u_full(k, sigma, &base),
            ..base
        };
        let (mut named, mut covered, mut trials) = (0, 0, 0);
        over_seeds(|rng| {
            trials += 1;
            let pts = synthetic(rng, &eight(), &t);
            let slope = Slope {
                s_per_day_per_deg: t.iso + sigma * rng.normal(),
                se: sigma,
            };
            let Some(h) = fit(&pts, Some(slope)).unwrap().heavy_spot else {
                return;
            };
            named += 1;
            let off = angle_off(h.peak_deg.value, t.psi);
            covered += usize::from(off.abs() <= 1.96 * h.peak_deg.se.unwrap());
        });
        let (stated, cover) = (share(named, trials), share(covered, named));
        println!("slope ± common, {k} SE full: stated {stated:.3}, covered {cover:.3}");
        assert!(stated >= least_stated, "{k} SE: stated {stated}");
        assert!((least_held..=0.975).contains(&cover), "{k} SE: {cover}");
    }
}

/// The poise error whose heavy-spot wave is `k` of its full ± (rate,
/// slope times amplitude ±, the slope's common ±, and f′ times amplitude
/// ±), read off a noise-free fit at the truth and solved by iteration,
/// since the f′ term grows with the wave. It starts well clear of the naming
/// gate so the noise-free fit states the heavy spot.
fn u_full(k: f64, sigma: f64, t: &Truth) -> f64 {
    let mut u = u_at(3.0 * k, t.amp, 8);
    for _ in 0..20 {
        let truth = Truth { u, ..*t };
        let pts: Vec<Point> = eight()
            .iter()
            .map(|&deg| {
                let a = t.amp + t.amp_wave * (deg - 90.0).to_radians().cos();
                Point {
                    angle_deg: deg,
                    rate_s_per_day: 3.0
                        + truth.u * amplitude_factor(a) * (deg - t.psi).to_radians().cos()
                        + t.iso * (a - t.amp),
                    rate_se: Some(RATE_SE_MEAN),
                    amplitude_deg: Some(a),
                    amplitude_se: Some(1.0),
                }
            })
            .collect();
        let slope = Slope {
            s_per_day_per_deg: t.iso,
            se: sigma,
        };
        let h = fit(&pts, Some(slope)).unwrap().heavy_spot.unwrap();
        u = k * h.size.se.unwrap();
    }
    u
}

/// The gate: a wave within its noise names no fastest hour, and one
/// with no ± names none either.
#[test]
fn no_direction_is_named_within_the_noise_or_without_a_pm() {
    let quiet: Vec<Point> = [(0.5, 0.0), (0.2, 90.0), (-0.4, 180.0), (0.1, 270.0)]
        .iter()
        .map(|&(r, a)| pt(a, r, 2.0))
        .collect();
    let f = fit(&quiet, None).unwrap();
    assert!(!clear(&f.wave.size));
    assert!(!f.wave_clear);
    assert!(
        f.short_text.contains("not clear of the noise"),
        "{}",
        f.short_text
    );
    assert!(!f.short_text.contains("fastest"), "{}", f.short_text);
    assert!(
        f.text
            .contains("not clear of the noise, so no fastest hour."),
        "{}",
        f.text
    );
    assert_eq!(f.withheld, Some(Withheld::WithinNoise));
    let mut bare = quiet.clone();
    for p in &mut bare {
        p.rate_s_per_day *= 100.0;
        p.rate_se = None;
    }
    let f = fit(&bare, None).unwrap();
    assert!(!f.short_text.contains("fastest") && f.short_text.contains("no ±"));
    assert_eq!(f.withheld, Some(Withheld::NoSe));
}

#[test]
fn the_sentence_states_the_wave_then_the_heavy_spot() {
    let mut pts: Vec<Point> = [(-282.1, 0.0), (46.2, 90.0), (486.0, 180.0), (54.0, 270.0)]
        .iter()
        .map(|&(r, a)| pt(a, r, 2.0))
        .collect();
    let f = fit(&pts, None).unwrap();
    assert_eq!(f.text, f.sentence());
    assert_eq!(
        f.text,
        "Once-round wave over 4 upright positions: 384.1 ± 36.7 s/d each way, \
         fastest at 181 ± 6° (nearest 6H at the top). Twice-round terms: cos 2α +25.9 ± \
         1.0 s/d. Amplitude 180°. Heavy spot hangs lowest with 6H at the top (181 ± 2°). The \
         heavy spot is from the fit at each position's own amplitude, so it rests on the lift \
         angle."
    );
    assert_eq!(
        f.short_text,
        "Once-round wave: 384.1 ± 36.7 s/d each way, fastest near 6H at the top · at 180°"
    );
    // Two tests drawn together lead each wave's line with its range
    // (#2672), the same words after it.
    assert_eq!(
        f.wave_line(),
        "At 180°: 384.1 ± 36.7 s/d each way, fastest near 6H at the top"
    );
    for p in &mut pts {
        p.amplitude_deg = Some(260.0);
    }
    let f = fit(&pts, None).unwrap();
    assert!(
        f.heavy_text
            .starts_with("Heavy spot hangs lowest with 12H at the top (1 ± 3°)"),
        "above 219.5° the heavy spot is opposite the fastest hour: {}",
        f.heavy_text
    );
    // The facts box's row says the same, as a name and a value (#1537).
    assert_eq!(
        f.heavy_spot_row(),
        (
            "Heavy spot".to_string(),
            "12H at the top, 1 ± 3°".to_string()
        )
    );
    assert_eq!(pending_text(), "Fitted once 5 positions are measured");
}

#[test]
fn a_done_take_with_too_few_positions_says_what_it_lacks() {
    assert_eq!(
        unfitted_text(4, true),
        "Needs 5 upright positions to fit; this take has 4"
    );
    // A test under way, or a take with five or more, waits as before.
    assert_eq!(unfitted_text(4, false), pending_text());
    assert_eq!(unfitted_text(5, true), pending_text());
    // With no stops at all, a Quick Listen say, there is nothing to
    // explain: the pane says how a test fits, as before (Hugh).
    assert_eq!(unfitted_text(0, true), pending_text());
    assert_eq!(
        unfitted_text(1, true),
        "Needs 5 upright positions to fit; this take has 1"
    );
}

/// The drawn curve passes through the fit: fastest at its peak, and it
/// closes on itself.
#[test]
fn the_curve_is_the_measured_wave() {
    let rate = |deg: f64| 7.0 + 12.0 * (deg - 90.0).to_radians().cos();
    let pts: Vec<Point> = (0..4)
        .map(|i| pt(90.0 * f64::from(i), rate(90.0 * f64::from(i)), 1.0))
        .collect();
    let c = fit(&pts, None).unwrap().curve(8);
    assert_eq!(c.len(), 9);
    for &(deg, r) in &c {
        assert!(close(r, rate(deg), 1e-9), "{deg} {r}");
    }
    assert!(close(c[2].1, 19.0, 1e-9), "fastest at 90°");
}

/// The fastest point is the curve's top, and the slowest its bottom
/// half way round: each its hour and its rate.
#[test]
fn the_fastest_point_is_the_waves_top() {
    let rate = |deg: f64| -3.0 + 5.0 * (deg - 270.0).to_radians().cos();
    let pts: Vec<Point> = (0..8)
        .map(|i| pt(45.0 * f64::from(i), rate(45.0 * f64::from(i)), 0.5))
        .collect();
    let (deg, top) = fit(&pts, None).unwrap().fastest();
    assert!(
        close(deg, 270.0, 1e-6) && close(top, 2.0, 1e-9),
        "{deg} {top}"
    );
    let (deg, bottom) = fit(&pts, None).unwrap().slowest();
    assert!(
        close(deg, 90.0, 1e-6) && close(bottom, -8.0, 1e-9),
        "{deg} {bottom}"
    );
}

/// Writes the fits the UX mock-ups are drawn from, when asked:
/// `POISE_SAMPLES=dir cargo test -p timegrapher-core poise_samples`.
#[test]
fn poise_samples() {
    let Ok(dir) = std::env::var("POISE_SAMPLES") else {
        return;
    };
    // The reddit user's table: rate and amplitude at their 0° to 315°.
    let user = [
        (-282.1, 196.0),
        (-263.1, 199.0),
        (46.2, 186.0),
        (345.6, 171.0),
        (486.0, 173.0),
        (376.9, 175.0),
        (54.0, 159.0),
        (-255.5, 175.0),
    ];
    let pts = |step: usize| -> Vec<Point> {
        user.iter()
            .enumerate()
            .step_by(step)
            .map(|(i, &(r, a))| Point {
                angle_deg: 45.0 * i as f64,
                rate_s_per_day: r,
                rate_se: Some(3.0),
                amplitude_deg: Some(a),
                amplitude_se: Some(1.0),
            })
            .collect()
    };
    for (name, step) in [("poise-4.json", 2), ("poise-8.json", 1)] {
        let f = fit(&pts(step), None).unwrap();
        let json = serde_json::to_string_pretty(&f).unwrap();
        std::fs::write(format!("{dir}/{name}"), json).unwrap();
    }
}

/// The corpus's four YM42 vertical takes (ym42_CU_8h, ym42_CL_90min,
/// ym42_CD_90min, ym42_CR_long; part 002 of each, `analyze --lift 55
/// --bph 28800`). They ran at 224–237°, inside the null band, so only the
/// measured wave is stated. The amplitude is 13° lower crown up, but the
/// four scatter too far from a once-round wave for it to be named (#4359);
/// the first three, with none to spare to tell by, name it.
fn ym42_verticals() -> Vec<Point> {
    let rows = [
        (90.0, -15.99, 0.83, 223.8, 0.68),
        (180.0, 68.16, 2.29, 236.7, 0.43),
        (270.0, 28.80, 1.76, 236.9, 0.64),
        (0.0, -11.55, 1.68, 235.3, 0.74),
    ];
    let pts: Vec<Point> = rows
        .iter()
        .map(|&(a, r, rs, am, ams)| Point {
            angle_deg: a,
            rate_s_per_day: r,
            rate_se: Some(rs),
            amplitude_deg: Some(am),
            amplitude_se: Some(ams),
        })
        .collect();
    pts
}

#[test]
fn the_corpus_ym42_verticals_state_the_wave_and_withhold_the_heavy_spot() {
    let f = fit(&ym42_verticals(), None).unwrap();
    assert!(matches!(f.withheld, Some(Withheld::NullBand { .. })));
    assert!(f.heavy_spot.is_none());
    assert!(f.caveats.is_empty(), "{:?}", f.caveats);
    let [rate, amplitude] = [f.wave.size, f.amplitude_wave.unwrap().size];
    assert!(close(rate.se.unwrap(), 16.2, 0.1), "{rate:?}");
    assert!(close(amplitude.se.unwrap(), 4.1, 0.1), "{amplitude:?}");
    assert!(clear(&f.wave.size));
    assert!(f.wave_clear, "the JSON flag agrees with the words");
    assert!((f.wave.size.value - 44.4).abs() < 0.05, "{}", f.text);
    assert!((f.wave.peak_deg.value - 217.0).abs() < 0.5, "{}", f.text);
    assert!(
        f.short_text.contains("fastest near 7H at the top"),
        "{}",
        f.short_text
    );
}

/// In the band the words say each fact once (Hugh, #1499): the range in
/// the amplitude's sentence only, the heavy spot's line naming the stop
/// nearest 219.5° that put the take in the band, not the range (#1960),
/// its caveat apart from it for a pane's chip, and beside the band's note
/// no second word on 219.5°.
#[test]
fn in_the_band_each_fact_is_said_once() {
    let f = fit(&ym42_verticals()[..3], None).unwrap();
    let (spot, caveat) = (f.heavy_spot_line(), f.caveat_line());
    assert_eq!(
        spot,
        "At 3H the amplitude is 224°, near 219.5°, where poise barely moves the rate. \
         Heavy spot not stated."
    );
    assert_eq!(
        f.heavy_spot_row(),
        ("Heavy spot".to_string(), "Not stated".to_string())
    );
    assert!(
        caveat.starts_with("Amplitude also changes once round"),
        "{caveat}"
    );
    assert_eq!(f.heavy_text, format!("{spot} {caveat}"));
    assert_eq!(f.text.matches("224–237").count(), 1, "{}", f.text);
    let least = "least at 219.5° amplitude";
    assert!(f.text.contains(least), "{}", f.text);
    let beside = f.sentence_beside_note();
    assert!(!beside.contains(least), "{beside}");
    assert!(null_band_note().contains(least));
    assert!(f.text.starts_with(&beside), "{beside}");
}

/// The band's edges are where `in_null_band` turns with no ±, and the
/// words a pane shows round them come from the same constants.
#[test]
fn the_null_bands_edges_and_words_follow_its_rule() {
    let (lo, hi) = null_band_deg();
    assert!(
        close(lo, 203.24, 0.01) && close(hi, 238.59, 0.01),
        "{lo} {hi}"
    );
    assert!(in_null_band(lo + 0.01, None) && !in_null_band(lo - 0.01, None));
    assert!(in_null_band(hi - 0.01, None) && !in_null_band(hi + 0.01, None));
    let note = null_band_note();
    assert!(
        note.contains("219.5°") && note.contains("203°") && note.contains("239°"),
        "{note}"
    );
    assert_eq!(amplitude_now_text(184.4, None), "Amplitude now 184°");
    assert_eq!(
        amplitude_now_text(226.0, Some(0.6)),
        "Amplitude now 226 ± 1°: near 219.5°, where poise barely moves the rate"
    );
}

/// A reading becomes a point at its hour's angle with core's ±s; lying
/// flat it is none. The take is long enough for a rate ±: 30 of its 10 s
/// rates (#1470).
#[test]
fn a_reading_gives_its_point_upright_only() {
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let m = crate::session::measure(&log, None, 0.0, log.duration_s);
    use crate::session::Position as P;
    let p = point(P::H4h30, &m).unwrap();
    assert_eq!(p.angle_deg, 135.0);
    assert_eq!(Some(p.rate_s_per_day), m.rate_s_per_day);
    assert_eq!(p.rate_se, m.confidence.and_then(|c| c.rate.se));
    assert_eq!(p.amplitude_deg, m.amplitude_deg);
    assert!(p.rate_se.is_some() && p.amplitude_se.is_some());
    assert!(point(P::CH, &m).is_none() && point(P::CB, &m).is_none());
}

/// Four stops, at `(angle, amplitude, amplitude ±)`, their rates a clear
/// once-round wave.
fn stops_at(amps: &[(f64, f64, f64)]) -> Vec<Point> {
    amps.iter()
        .map(|&(a, am, ams)| Point {
            angle_deg: a,
            rate_s_per_day: 20.0 * a.to_radians().cos(),
            rate_se: Some(0.8),
            amplitude_deg: Some(am),
            amplitude_se: Some(ams),
        })
        .collect()
}

/// A stop at 174° whose ± of 23.5° alone reaches the band (Walter 5 on
/// #2041): the heavy spot is still withheld, and the words name the ±
/// and say "may", not that 174° is near 219.5° (Norm on #1960, (a)).
#[test]
fn a_stop_whose_pm_alone_reaches_the_band_says_it_may_be_near() {
    let f = fit(
        &stops_at(&[
            (0.0, 280.0, 1.0),
            (90.0, 285.0, 1.0),
            (225.0, 174.0, 23.5),
            (270.0, 278.0, 1.0),
        ]),
        None,
    )
    .unwrap();
    assert!(f.heavy_spot.is_none());
    assert_eq!(
        f.heavy_spot_line(),
        "At 7H30 the amplitude is 174 ± 24°, so it may be near 219.5°, where poise barely \
         moves the rate. Heavy spot not stated."
    );
}

/// A stop whose value is in the band names it ahead of one whose wider ±
/// reaches nearer 219.5° (Norm on #1960, (c)).
#[test]
fn a_stop_in_the_band_is_named_ahead_of_a_wide_pm_stop() {
    let f = fit(
        &stops_at(&[
            (0.0, 280.0, 1.0),
            (180.0, 236.0, 1.0),
            (225.0, 174.0, 23.5),
            (270.0, 278.0, 1.0),
        ]),
        None,
    )
    .unwrap();
    assert!(matches!(
        f.withheld,
        Some(Withheld::NullBand {
            angle_deg: 180.0,
            reached_by_se: None,
            ..
        })
    ));
    assert_eq!(
        f.heavy_spot_line(),
        "At 6H the amplitude is 236°, near 219.5°, where poise barely moves the rate. \
         Heavy spot not stated."
    );
}

/// Of two stops whose ± alone reaches the band, the one named is the
/// furthest past 219.5° by the reach `in_null_band` tests, its share of
/// the amplitude in it ([`null_band_margin`]): 3H at 280 ± 20° (margin
/// −1.9°) ahead of 7H30 at 170 ± 18.5° (−1.1°), which the ± alone would
/// put ahead (Vernon and Norm on #2041).
#[test]
fn the_band_names_the_stop_by_the_reach_it_is_tested_by() {
    let stops = [
        (0.0, 300.0, 1.0),
        (90.0, 280.0, 20.0),
        (225.0, 170.0, 18.5),
        (270.0, 310.0, 1.0),
    ];
    assert!(null_band_margin(280.0, Some(20.0)) < null_band_margin(170.0, Some(18.5)));
    let f = fit(&stops_at(&stops), None).unwrap();
    assert!(matches!(
        f.withheld,
        Some(Withheld::NullBand {
            angle_deg: 90.0,
            reached_by_se: Some(_),
            ..
        })
    ));
    assert!(f
        .heavy_spot_line()
        .starts_with("At 3H the amplitude is 280 ± 20°, so it may"));
}

/// Upright stops at `angles`, rates a once-round wave, each with a ±.
fn at_angles(angles: &[f64]) -> Vec<Point> {
    angles
        .iter()
        .map(|&a| pt(a, 10.0 * a.to_radians().cos(), 1.0))
        .collect()
}

/// The coverage rule (math ruling on #3062, Q6b): five distinct upright
/// angles and no gap round the dial over 180°. A gap of exactly 180°
/// shows; stops within the stand's 1° read-back count as one angle,
/// across 0° too; a stop with no rate does not count.
#[test]
fn the_wave_shows_from_five_angles_with_no_gap_over_180() {
    assert_eq!(MAX_STOP_GAP_DEG, 180.0);
    let shows = |a: &[f64]| covers(&at_angles(a));
    // Five angles, the widest gap 180° (180° back round to 0°).
    assert!(shows(&[0.0, 45.0, 90.0, 135.0, 180.0]));
    // Four angles, gaps of 90°: too few.
    assert!(!shows(&[0.0, 90.0, 180.0, 270.0]));
    // Five angles bunched: a 210° gap from 150° round to 0°.
    assert!(!shows(&[0.0, 30.0, 60.0, 90.0, 150.0]));
    // Five 60° steps leave a 120° gap: shows.
    assert!(shows(&[0.0, 60.0, 120.0, 180.0, 240.0]));
    // Two stops 0.5° apart are one angle: four, so no wave; a fifth
    // angle brings it back. Across 0°, 359.6° and 0.3° are one too.
    assert!(!shows(&[0.0, 0.5, 90.0, 180.0, 270.0]));
    assert!(shows(&[0.0, 0.5, 90.0, 135.0, 180.0, 270.0]));
    assert!(!shows(&[359.6, 0.3, 90.0, 180.0, 270.0]));
    // 1.5° apart is past the read-back: two angles.
    assert!(shows(&[0.0, 1.5, 90.0, 180.0, 270.0]));
    // Angles past a turn, or below 0°, are the same stops, mixed with
    // ones within a turn too.
    assert!(shows(&[360.0, 405.0, 450.0, 495.0, 540.0]));
    assert!(shows(&[0.0, 45.0, 90.0, 495.0, 540.0]));
    assert!(shows(&[-45.0, 0.0, 45.0, 90.0, 135.0]));
    // Exactly the read-back apart is one angle, as the stand counts a
    // stop within it as there.
    assert_eq!(angles(&at_angles(&[0.0, 1.0, 90.0, 180.0, 270.0])), 4);
    assert_eq!(angles(&at_angles(&[0.0, 1.5, 90.0, 180.0, 270.0])), 5);
    // A stop with no rate is not in the fit, so not in the count.
    let mut no_rate = at_angles(&[0.0, 45.0, 90.0, 135.0, 180.0]);
    no_rate[2].rate_s_per_day = f64::NAN;
    assert!(!covers(&no_rate));
    assert!(!covers(&[]));
}

/// Recordings that each hold a ±'s readings, one stop too short: the words
/// are the stop's, not a recording said to hold 40 of the 30 (#2963).
#[test]
fn a_short_stop_in_a_full_recording_is_said_to_be_the_short_one() {
    let pool = ShortPool {
        values: 40,
        needed: 30,
        stops: 8,
        one_take: false,
        stop_s: 305.0,
        fewest: 2,
        reason: crate::confidence::NoPm::TooFew,
    };
    let said = pool.text();
    assert!(said.contains("as few as 2 at one position"), "{said}");
    assert!(!said.contains("recording"), "{said}");
}

/// The stops go evenly round with every gap an even share of the dial, a
/// stand's read-back at both its ends allowed for; a stop read twice is
/// one, and a stop missing leaves them uneven (#2126).
#[test]
fn stops_go_evenly_round_the_dial_or_not() {
    let is = |a: &[f64]| even(&at_angles(a));
    let eight = [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];
    assert!(is(&eight));
    assert!(is(&[0.0, 90.0, 180.0, 270.0]));
    assert!(!is(&eight[..7]));
    let with = |a: f64, b: f64| {
        let mut v = eight;
        (v[1], v[2]) = (a, b);
        v
    };
    assert!(is(&with(44.1, 90.9)));
    assert!(!is(&with(43.9, 91.1)));
    let twice = [&eight[..], &[45.5]].concat();
    assert!(is(&twice));
}

/// Through the panes' own fit ([`shown_fit`]): any five of the eight
/// named upright stops show the wave and any four do not, so the rule
/// holds back no Dynamic Poise Test of named stops; a stop read twice is
/// one angle.
#[test]
fn named_stops_show_the_wave_from_any_five_and_a_repeat_counts_once() {
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let m = crate::session::measure(&log, None, 0.0, log.duration_s);
    let up = crate::session::Position::UPRIGHT;
    let (mut five, mut four) = (0, 0);
    for mask in 0u32..(1 << up.len()) {
        let chosen: Vec<_> = (0..up.len())
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| (up[i], &m))
            .collect();
        match mask.count_ones() {
            5 => {
                assert!(shown_fit(chosen).is_some(), "mask {mask:#010b}");
                five += 1;
            }
            4 => {
                assert!(shown_fit(chosen).is_none(), "mask {mask:#010b}");
                four += 1;
            }
            _ => {}
        }
    }
    assert_eq!((five, four), (56, 70));
    // Five readings at four stops: 12H read twice is one angle.
    let twice = [up[0], up[0], up[2], up[4], up[6]];
    assert!(shown_fit(twice.iter().map(|&p| (p, &m))).is_none());
}

/// Hugh 171 on #3062 (a): a done take with five angles or more and a gap
/// round the dial over 180° says the gap, in whole degrees rounded up,
/// so 180.4° reads 181°; five with a gap of exactly 180° fits; four
/// angles keep the count line; a take still recording keeps the pending
/// line.
#[test]
fn a_done_take_with_a_gap_over_180_says_the_gap() {
    let gap = "Needs no gap over 180° round the dial to fit; this take has a gap of";
    let text = |a: &[f64], done| unfitted_points_text(&at_angles(a), done);
    // 0, 30 … 120°: the gap from 120° round to 0° is 240°.
    let bunched = [0.0, 30.0, 60.0, 90.0, 120.0];
    assert_eq!(text(&bunched, true), format!("{gap} 240°"));
    assert_eq!(widest_gap_deg(&at_angles(&bunched)), Some(240.0));
    // A gap of 180.4° is over the limit, and never reads as 180°.
    assert_eq!(
        text(&[0.0, 45.0, 90.0, 135.0, 179.6], true),
        format!("{gap} 181°")
    );
    // 181°: the gap line; exactly 180°: the wave shows, so no line.
    assert_eq!(
        text(&[0.0, 45.0, 90.0, 135.0, 179.0], true),
        format!("{gap} 181°")
    );
    assert!(covers(&at_angles(&[0.0, 45.0, 90.0, 135.0, 180.0])));
    // Four angles: the count first, gap or not.
    assert_eq!(
        text(&[0.0, 30.0, 60.0, 90.0], true),
        "Needs 5 upright positions to fit; this take has 4"
    );
    // Still recording: the pending line.
    assert_eq!(text(&bunched, false), pending_text());
    assert_eq!(text(&[], true), pending_text());
    assert_eq!(widest_gap_deg(&[]), None);
}

/// An amplitude change once round that reads 0° isn't named, however sure
/// it is; one that reads 1° is (Norm 268 on #4516). Its full figures stay
/// in `amplitude_wave`.
#[test]
fn an_amplitude_wave_that_reads_zero_is_not_named() {
    for (size, named) in [(0.45, false), (0.55, true)] {
        let amps: Vec<(f64, f64, f64)> = (0..8)
            .map(|i| f64::from(i) * 45.0)
            .map(|a| (a, 280.0 + size * a.to_radians().cos(), 0.1))
            .collect();
        let f = fit(&stops_at(&amps), None).unwrap();
        let wave = f.amplitude_wave.expect("every stop has an amplitude");
        assert!(close(wave.size.value, size, 1e-9));
        assert!(clear(&wave.size), "{size} is clear of its ±");
        assert_eq!(!f.caveats.is_empty(), named, "{size}: {:?}", f.caveats);
        assert_eq!(
            f.text.contains("Amplitude also changes once round, 1 ± 1°"),
            named,
            "{}",
            f.text
        );
        assert!(!f.text.contains("0 ± 1°"), "{}", f.text);
    }
}

/// Eight stops with nothing to find, their rates `rates` and ± `ses` in the
/// order read, held at `order` in turn.
fn stops_in(order: &[crate::session::Position; 8], rates: &[f64], ses: &[f64]) -> Vec<Point> {
    let read = rates.iter().zip(ses);
    let tops = order.iter().map(|p| p.top_deg().expect("upright"));
    tops.zip(read).map(|(a, (&r, &s))| pt(a, r, s)).collect()
}

/// Watches never turned, read as eight stops, name a fastest hour in 2 of
/// 74 stretches (#4359, Norm 263): each watch's rate wanders by more from
/// one stop to the next than its ± inside a stop says. Round the dial in
/// turn the same stretches name 16, as a slow wander then has the shape of
/// a once-round wave; with the stops' own ± in place of the wider one, 14
/// in the test's order.
#[test]
fn a_watch_never_turned_names_a_fastest_hour_in_2_of_74() {
    use crate::session::Position;
    #[derive(serde::Deserialize)]
    struct Stretch {
        rates: Vec<f64>,
        ses: Vec<f64>,
    }
    #[derive(serde::Deserialize)]
    struct Still {
        stretches: Vec<Stretch>,
    }
    let still: Still =
        serde_json::from_str(include_str!("../tests/fixtures/poise_still_stretches.json")).unwrap();
    assert_eq!(still.stretches.len(), 74);
    let named = |order| {
        let fits = |s: &&Stretch| {
            let f = fit(&stops_in(order, &s.rates, &s.ses), None).unwrap();
            assert_eq!(f.wave_clear, f.heavy_spot.is_some());
            f.wave_clear
        };
        still.stretches.iter().filter(fits).count()
    };
    assert_eq!(named(&Position::POISE_RUN), 2);
    assert_eq!(named(&Position::UPRIGHT), 16);
}

/// Two balanced watches, each stop read to a few thousandths of 1 s/d
/// (#4359, Norm 268): a rate drifting 12 s/d an hour, and one going twice
/// round the dial by 3 s/d, which leaks into the once-round wave as the
/// stops' ±s differ. Neither names a fastest hour, at 0.19 and 0.66 of its
/// ±. The drift does round the dial, at 3.05, and both do hundreds of
/// times over by the stops' own ±s.
#[test]
fn a_drift_or_a_twice_round_wave_is_not_named() {
    use crate::session::Position;
    // A stop and its turn every 65 s.
    let drift: Vec<f64> = (0..8)
        .map(|i| 12.0 * f64::from(i) * 65.0 / 3600.0)
        .collect();
    let twice = Position::POISE_RUN.map(|p| {
        let deg = p.top_deg().expect("upright");
        3.0 * (2.0 * deg).to_radians().cos()
    });
    let (near, far) = (0.0013, 0.0024);
    let ses = [near, near, far, near, far, near, near, far];
    let clear_by = |order, rates: &[f64], ses: &[f64]| {
        let f = fit(&stops_in(order, rates, ses), None).unwrap();
        let by = f.wave.size.value / f.wave.size.se.unwrap();
        assert_eq!(f.wave_clear, by > CLEAR_SIZE_SE);
        assert_eq!(f.heavy_spot.is_some(), f.wave_clear, "{}", f.text);
        by
    };
    let run = &Position::POISE_RUN;
    assert!(close(clear_by(run, &drift, &[far; 8]), 0.19, 0.005));
    assert!(close(clear_by(run, &twice, &ses), 0.66, 0.005));
    let round = clear_by(&Position::UPRIGHT, &drift, &[far; 8]);
    assert!(close(round, 3.05, 0.005), "{round}");
}

/// A wave's ± is widened by the root of χ² ÷ (stops − 3) where that is
/// over 1, and is the stops' own to the last digit where it isn't (#4359,
/// Norm 263): the size's, the mean's, the angle's by its inversion, and
/// the twice-round terms' by their own fit's χ² ÷ (stops − 5).
#[test]
fn a_wave_is_widened_only_where_the_stops_scatter_past_their_pm() {
    // Two cycles and four of the eight stops: no part in either fit.
    let off = |i: usize| if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let at = |k: f64| -> PoiseFit {
        let stop = |(i, deg): (usize, f64)| {
            let wave = 20.0 * (deg - 100.0).to_radians().cos();
            pt(deg, 5.0 + wave + k * off(i), 1.0)
        };
        fit(
            &eight()
                .into_iter()
                .enumerate()
                .map(stop)
                .collect::<Vec<_>>(),
            None,
        )
        .unwrap()
    };
    let plain = at(0.0);
    let own = plain.wave.size.se.unwrap();
    assert!(close(own, 0.5, 1e-12), "√(2/8) of 1 s/d: {own}");
    // χ² = 8k²: 4.5 of the 5 there are to spare, then 8 and 32.
    let within = at(0.75);
    assert_eq!(within.wave.size.se, plain.wave.size.se);
    assert_eq!(within.wave.mean.se, plain.wave.mean.se);
    for k in [1.0, 2.0] {
        let f = at(k);
        let wider = (8.0 * k * k / 5.0).sqrt();
        assert!(close(f.wave.size.value, plain.wave.size.value, 1e-9));
        assert!(close(f.wave.size.se.unwrap(), own * wider, 1e-9));
        let mean = plain.wave.mean.se.unwrap();
        assert!(close(f.wave.mean.se.unwrap(), mean * wider, 1e-9));
        let turned = (1.96 * own * wider / 20.0).asin().to_degrees() / 1.96;
        assert!(close(f.wave.peak_deg.se.unwrap(), turned, 1e-9));
        let shape = (8.0 * k * k / 3.0).sqrt();
        let (cos2, sin2) = (f.shape_cos2_s_per_day, f.shape_sin2_s_per_day);
        for (term, plain) in [
            (cos2, plain.shape_cos2_s_per_day),
            (sin2, plain.shape_sin2_s_per_day),
        ] {
            let (se, plain) = (term.unwrap().se.unwrap(), plain.unwrap().se.unwrap());
            assert!(close(se, plain * shape, 1e-9), "{se} {plain}");
        }
    }
}

/// The amplitude's wave is widened as the rate's is; and the ± a lift or a
/// slope puts on every stop together is no scatter, so it is added after
/// the widening, never widened itself (#4359).
#[test]
fn an_amplitude_wave_is_widened_and_a_slopes_own_pm_is_not() {
    let stops = |k: f64| -> Vec<Point> {
        let off = |i: usize| if i.is_multiple_of(2) { k } else { -k };
        let stop = |(i, deg): (usize, f64)| {
            let wave = 12.0 * (deg - 90.0).to_radians().cos();
            Point {
                amplitude_deg: Some(180.0 + wave + off(i)),
                ..pt(deg, 5.0 + off(i), 1.0)
            }
        };
        eight().into_iter().enumerate().map(stop).collect()
    };
    let amplitude = |k| {
        let f = fit(&stops(k), None).unwrap();
        f.amplitude_wave.unwrap().size.se.unwrap()
    };
    let own = amplitude(0.0);
    let wider = (8.0f64 * 4.0 / 5.0).sqrt();
    assert!(close(amplitude(2.0), own * wider, 1e-9));
    // The shared error is the slope's ± times the amplitude's own wave.
    let shared = 12.0 * 0.5;
    let rate = |k: f64| {
        let ys: Vec<f64> = stops(k).iter().map(|p| p.rate_s_per_day).collect();
        let lever: Vec<f64> = stops(0.0)
            .iter()
            .map(|p| p.amplitude_deg.unwrap() - 180.0)
            .collect();
        // A wave of its own along the amplitude's, so its size has that ±.
        let ys: Vec<f64> = ys.iter().zip(&lever).map(|(y, l)| y + l).collect();
        let w = wave_fit(
            &stops(k),
            &[1.0; 8],
            &ys,
            Some(&[1.0; 8]),
            Some((&lever, 0.5)),
        );
        w.unwrap().size.se.unwrap()
    };
    assert!(
        close(rate(0.0), 0.5f64.hypot(shared), 1e-9),
        "{}",
        rate(0.0)
    );
    let both = (0.5 * wider).hypot(shared);
    assert!(close(rate(2.0), both, 1e-9), "{} {both}", rate(2.0));
}
