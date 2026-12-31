use super::*;
use crate::synth::Rng;

/// One synthetic pair of tests (Norm's acceptance cases on #2672): `n`
/// upright positions in even steps, the two tests at `amps` degrees, a
/// heavy spot U at ψ, an amplitude-independent part V at χ, the stated
/// rate ± 1 s/d and amplitude ± 1°.
#[derive(Clone, Copy)]
struct Case {
    n: usize,
    amps: (f64, f64),
    u: f64,
    psi_deg: f64,
    v: f64,
    chi_deg: f64,
    /// The measured amplitudes are this times the true (a lift error).
    lift: f64,
    /// The rates' true scatter, s/d, against a stated ± of 1.
    se_true: f64,
    /// The amplitude's own once-round wave, degrees, and the watch's
    /// isochronism, s/d per degree.
    amp_wave: f64,
    iso: f64,
}

const BASE: Case = Case {
    n: 8,
    amps: (280.0, 170.0),
    u: 20.0,
    psi_deg: 135.0,
    v: 0.0,
    chi_deg: 0.0,
    lift: 1.0,
    se_true: 1.0,
    amp_wave: 0.0,
    iso: 0.0,
};

const TRIALS: usize = 100;

fn states(rng: &mut Rng, c: &Case) -> (State, State) {
    let make = |rng: &mut Rng, amp: f64, mean: f64, wind_h: f64| State {
        wind_h: Some(wind_h),
        marked: None,
        points: (0..c.n)
            .map(|i| {
                let deg = i as f64 * 360.0 / c.n as f64;
                let a = deg.to_radians();
                let truth = amp + c.amp_wave * a.cos();
                let rate = mean
                    + c.u * poise::amplitude_factor(truth) * (a - c.psi_deg.to_radians()).cos()
                    + c.v * (a - c.chi_deg.to_radians()).cos()
                    + c.iso * (truth - amp)
                    + c.se_true * rng.normal();
                let measured = c.lift * (truth + rng.normal());
                Point {
                    angle_deg: deg,
                    rate_s_per_day: rate,
                    rate_se: Some(1.0),
                    amplitude_deg: Some(measured),
                    amplitude_se: Some(1.0),
                }
            })
            .collect(),
    };
    let full = make(rng, c.amps.0, 3.0, 0.0);
    let low = make(rng, c.amps.1, -5.0, 24.0);
    (full, low)
}

#[derive(Default, Debug)]
struct Tally {
    agree: usize,
    disagree: usize,
    alike: usize,
    scatter: usize,
    other: usize,
    /// Of the agreeing tests, those whose heavy spot's ± holds the true
    /// size (2 SE) and the true angle (its 95% interval).
    size_held: usize,
    angle_held: usize,
}

fn share(k: usize) -> f64 {
    k as f64 / TRIALS as f64
}

fn run(seed: u64, c: Case, each: impl FnMut(&Comparison)) -> Tally {
    run_n(seed, TRIALS, c, each)
}

fn run_n(seed: u64, trials: usize, c: Case, mut each: impl FnMut(&Comparison)) -> Tally {
    let mut rng = Rng::new(seed);
    let mut t = Tally::default();
    for _ in 0..trials {
        let (full, low) = states(&mut rng, &c);
        let cmp = compare(&full, &low, None);
        each(&cmp);
        match cmp.outcome {
            Outcome::Agree { size, peak_deg, .. } => {
                t.agree += 1;
                let se = size.se.unwrap();
                t.size_held += usize::from((size.value - c.u).abs() <= CLEAR_SE * se);
                let off = (peak_deg.value - c.psi_deg + 540.0).rem_euclid(360.0) - 180.0;
                t.angle_held += usize::from(off.abs() <= 1.96 * peak_deg.se.unwrap());
            }
            Outcome::Disagree { .. } => t.disagree += 1,
            Outcome::CantTell {
                why: CantTell::Alike { .. },
            } => t.alike += 1,
            Outcome::CantTell {
                why: CantTell::Scatter { .. },
            } => t.scatter += 1,
            Outcome::CantTell { .. } => t.other += 1,
        }
    }
    eprintln!("seed {seed}: {t:?}");
    t
}

/// The bar is 6.18, derived from CLEAR_SE's 2 SE (Norm on #2672).
#[test]
fn the_bar_is_the_chi2_quantile_at_clear_se() {
    assert!((agree_chi2() - 6.18).abs() < 0.005, "{}", agree_chi2());
    // On 2 degrees of freedom the χ² tail is exp(−q/2).
    let tail = crate::steadiness::chi2_tail(agree_chi2(), 2);
    assert!((tail - clear_tail()).abs() < 1e-6, "{tail}");
}

/// T1: a balance's heavy spot alone, 8 and 5 positions. Norm 78's bar on
/// #2675, set before its run: 2,000 tests a case on seed 4211, disagree
/// ≤ 6%, the size's and angle's ± holding the truth in 92–98.5% (the
/// first run, 100 tests on seed 4201, could not be read: a right ± fails
/// a figure of it 25% of the time).
#[test]
fn t1_a_heavy_spot_alone_agrees_and_its_pm_holds_the_truth() {
    const T1_TRIALS: usize = 2_000;
    // Both cases run before any bar is checked, so a miss in one never
    // hides the other (Trevor 148 on #2675).
    // Each case on its own core, each from its own seed as on one thread.
    let runs: Vec<(usize, Tally)> = crate::cores::on_every_core(&[8, 5], |&n| {
        (n, run_n(4211, T1_TRIALS, Case { n, ..BASE }, |_| {}))
    });
    let mut missed = Vec::new();
    for (n, t) in &runs {
        let held = |k: usize| k as f64 / t.agree as f64;
        let disagree = t.disagree as f64 / T1_TRIALS as f64;
        if disagree > 0.06 {
            missed.push(format!("{n}: disagree {disagree}"));
        }
        for (what, h) in [("size", held(t.size_held)), ("angle", held(t.angle_held))] {
            if !(0.92..=0.985).contains(&h) {
                missed.push(format!("{n}: {what} held {h}"));
            }
        }
    }
    assert!(missed.is_empty(), "{missed:?} {runs:?}");
}

/// T2: the lift 8% out either way, and 8% high with the full test at
/// 255°, seed 4202: the profiled lift keeps "disagree" rare.
#[test]
fn t2_a_lift_error_is_profiled_out() {
    for (lift, full) in [(0.92, 280.0), (1.08, 280.0), (1.08, 255.0)] {
        let c = Case {
            lift,
            amps: (full, 170.0),
            ..BASE
        };
        let t = run(4202, c, |_| {});
        assert!(share(t.disagree) <= 0.06, "{lift} {full}: {t:?}");
    }
}

/// T3: a 3 s/d part that doesn't follow the amplitude, across and along
/// the heavy spot, seed 4203: "disagree" nearly always.
#[test]
fn t3_a_part_that_does_not_follow_the_amplitude_disagrees() {
    for (n, chi_deg) in [(8, 45.0), (5, 45.0), (8, 135.0)] {
        let c = Case {
            n,
            v: 3.0,
            chi_deg,
            ..BASE
        };
        let t = run(4203, c, |_| {});
        assert!(share(t.disagree) >= 0.90, "{n} {chi_deg}: {t:?}");
    }
}

/// T4: tests at 270° and 290° are too alike, every time, seed 4204.
#[test]
fn t4_alike_amplitudes_cant_tell() {
    let t = run(
        4204,
        Case {
            amps: (290.0, 270.0),
            ..BASE
        },
        |c| assert!(c.text.contains("too alike"), "{}", c.text),
    );
    assert_eq!(t.alike, TRIALS, "{t:?}");
}

/// T5: one position at 220° in the full test, seed 4205: can't tell,
/// naming that test and position.
#[test]
fn t5_a_position_in_the_null_band_cant_tell_and_is_named() {
    let mut rng = Rng::new(4205);
    for _ in 0..TRIALS {
        let (mut full, low) = states(&mut rng, &BASE);
        full.points[2].amplitude_deg = Some(220.0 + rng.normal());
        let c = compare(&full, &low, None);
        match c.outcome {
            Outcome::CantTell {
                why:
                    CantTell::NullBand {
                        wind_h, angle_deg, ..
                    },
            } => assert_eq!((wind_h, angle_deg), (Some(0.0), 90.0)),
            o => panic!("{o:?}"),
        }
        assert!(
            c.text
                .contains("in the test at full wind, at 3H the amplitude is"),
            "{}",
            c.text
        );
    }
}

/// T6: rates scattering twice their stated ±, seed 4206: "agree" rare.
#[test]
fn t6_scatter_past_the_pm_rarely_agrees() {
    let t = run(
        4206,
        Case {
            se_true: 2.0,
            ..BASE
        },
        |_| {},
    );
    assert!(share(t.agree) <= 0.10, "{t:?}");
}

/// T7: four upright positions in one test, seed 4207: no comparison.
#[test]
fn t7_four_positions_in_a_test_give_no_comparison() {
    let mut rng = Rng::new(4207);
    for _ in 0..TRIALS {
        let (full, mut low) = states(&mut rng, &BASE);
        low.points.truncate(4);
        let c = compare(&full, &low, None);
        assert_eq!(
            c.outcome,
            Outcome::CantTell {
                why: CantTell::NoFit {
                    wind_h: Some(24.0),
                    marked: None,
                    lacks: Lacks::Positions
                }
            }
        );
        assert!(
            c.text.contains(
                "the test 24 h after winding has 4 upright positions, and a comparison needs 5"
            ),
            "{}",
            c.text
        );
    }
}

/// T8: the amplitude changing 10° once round, isochronism −0.1 s/d per
/// degree, no slope, seed 4208: every "disagree" leads with that cause.
#[test]
fn t8_an_amplitude_wave_is_named_first() {
    let c = Case {
        amp_wave: 10.0,
        iso: -0.1,
        ..BASE
    };
    let t = run(4208, c, |c| {
        if let Outcome::Disagree { amplitude_wave, .. } = c.outcome {
            assert!(amplitude_wave);
            assert!(
                c.text.contains(
                    "Possible causes are the amplitude changing round the dial, the hairspring"
                ),
                "{}",
                c.text
            );
        }
    });
    eprintln!("T8 disagree {}", t.disagree);
}

/// T9 (seed 4209 unused: the check is deterministic): each test's own
/// fit, as `by_state` gives it, is what `poise::fit` gives alone, and the
/// comparison leaves it as it was.
#[test]
fn t9_each_tests_own_fit_is_unchanged() {
    let mut rng = Rng::new(4209);
    let (full, low) = states(&mut rng, &BASE);
    let before = serde_json::to_string(&poise::fit(&full.points, None)).unwrap();
    let _ = compare(&full, &low, None);
    let after = serde_json::to_string(&poise::fit(&full.points, None)).unwrap();
    assert_eq!(before, after);
}

/// The words of each answer: the two tests named, the answer, and the
/// line on nothing adjusted only with an answer.
#[test]
fn the_words_name_both_tests_and_never_a_cause() {
    let mut rng = Rng::new(23);
    let (full, low) = states(&mut rng, &BASE);
    let c = compare(&full, &low, None);
    assert!(
        c.text
            .starts_with("Full wind at 280° against 24 h after winding at 171°. "),
        "{}",
        c.text
    );
    let line = "Compares two tests of the same watch, with nothing adjusted between them.";
    match c.outcome {
        Outcome::Agree { named, .. } => {
            assert!(named);
            assert!(c
                .text
                .contains("One heavy spot on the balance explains both tests."));
            assert!(c
                .text
                .contains("Heavy spot hangs lowest with 4H30 at the top"));
            assert!(c.text.contains("it is not proof"));
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(
        c.text,
        "Full wind at 280° against 24 h after winding at 171°. One heavy spot on the balance \
         explains both tests. Heavy spot hangs lowest with 4H30 at the top (137 ± 6°). Any part \
         that does not follow the balance's amplitude is under 2.3 s/d. This is consistent with \
         the balance; it is not proof. Compares two tests of the same watch, with nothing \
         adjusted between them."
    );
    assert!(c.text.ends_with(line), "{}", c.text);
    let v = Case {
        v: 4.0,
        chi_deg: 45.0,
        ..BASE
    };
    let (full, low) = states(&mut rng, &v);
    let c = compare(&full, &low, None);
    assert!(matches!(c.outcome, Outcome::Disagree { .. }), "{}", c.text);
    assert_eq!(
        c.text,
        "Full wind at 280° against 24 h after winding at 170°. One heavy spot does not explain \
         both tests. Part of the position error doesn't follow the balance's amplitude. Possible \
         causes are the hairspring (off centre, or not breathing true), the regulator pins (play, \
         or the spring bearing on one pin), or the amplitude changing round the dial. Compares \
         two tests of the same watch, with nothing adjusted between them."
    );
    for never in ["likely", "is out", "probably"] {
        assert!(!c.text.contains(never), "{}", c.text);
    }
    assert!(c.text.ends_with(line));
}

/// With a slope taken off, the disagreeing words say so.
#[test]
fn a_slope_taken_off_is_said() {
    let mut rng = Rng::new(18);
    let v = Case {
        v: 4.0,
        chi_deg: 45.0,
        ..BASE
    };
    let (full, low) = states(&mut rng, &v);
    let slope = Slope {
        s_per_day_per_deg: 0.02,
        se: 0.01,
    };
    let c = compare(&full, &low, Some(slope));
    assert!(
        matches!(c.outcome, Outcome::Disagree { slope: Some(_), .. }),
        "{}",
        c.text
    );
    assert!(c.text.contains("Corrected for isochronism"), "{}", c.text);
}

/// A position with no amplitude, or no rate ±, is named.
#[test]
fn a_missing_amplitude_or_pm_is_named() {
    let mut rng = Rng::new(19);
    let (full, low) = states(&mut rng, &BASE);
    let mut f = full.clone();
    f.points[0].amplitude_deg = None;
    let c = compare(&f, &low, None);
    assert!(c
        .text
        .contains("in the test at full wind a position has no amplitude"));
    let mut l = low.clone();
    l.points[3].rate_se = None;
    let c = compare(&full, &l, None);
    assert!(c
        .text
        .contains("in the test 24 h after winding a position's rate has no ±"));
}

fn reading(
    position: crate::session::Position,
    wind_h: Option<f64>,
    p: &Point,
) -> crate::session::Reading {
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let mut m = crate::session::measure(&log, None, 0.0, log.duration_s);
    m.rate_s_per_day = Some(p.rate_s_per_day);
    m.amplitude_deg = p.amplitude_deg;
    let c = m.confidence.as_mut().unwrap();
    c.rate.se = p.rate_se;
    c.amplitude.se = p.amplitude_se;
    crate::session::Reading {
        label: String::new(),
        position,
        wind_h,
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: 28_800,
        bph_set: None,
        bph_set_from: None,
        run: None,
        complication: None,
        measurement: m,
        cycles: Vec::new(),
        shape: None,
        reference: None,
        temperature: None,
    }
}

/// A session's states: the highest and lowest mean amplitude of those
/// with a fit are compared; one state alone gives none.
#[test]
fn a_sessions_fullest_and_lowest_states_are_compared() {
    use crate::session::Position as P;
    let order = [
        P::H12,
        P::H1h30,
        P::H3,
        P::H4h30,
        P::H6,
        P::H7h30,
        P::H9,
        P::H10h30,
    ];
    let mut rng = Rng::new(20);
    let (full, low) = states(&mut rng, &BASE);
    let (mid, _) = states(
        &mut rng,
        &Case {
            amps: (250.0, 170.0),
            ..BASE
        },
    );
    let mut readings = Vec::new();
    for (s, wind) in [(&mid, Some(12.0)), (&low, Some(24.0)), (&full, Some(0.0))] {
        for (pos, p) in order.iter().zip(&s.points) {
            readings.push(reading(*pos, wind, p));
        }
    }
    let one: Vec<_> = readings
        .iter()
        .filter(|r| r.wind_h == Some(0.0))
        .cloned()
        .collect();
    assert!(compare_states(&one, None).is_none());
    let c = compare_states(&readings, None).unwrap();
    assert_eq!((c.full.wind_h, c.low.wind_h), (Some(0.0), Some(24.0)));
    assert_eq!(c, compare(&full, &low, None));
}

/// A verdict follows its bar: every agreeing or disagreeing test is
/// "disagree" exactly when Δχ² is past 6.18, and some fall between the
/// bar and twice it (seed 4310).
#[test]
fn the_verdict_follows_the_bar() {
    let mut rng = Rng::new(4310);
    let c = Case {
        v: 1.5,
        chi_deg: 45.0,
        ..BASE
    };
    let mut between = 0;
    for _ in 0..TRIALS {
        let (full, low) = states(&mut rng, &c);
        let cmp = compare(&full, &low, None);
        let Some(d) = cmp.delta_chi2 else { continue };
        match cmp.outcome {
            Outcome::Agree { .. } => assert!(d <= agree_chi2(), "{d}"),
            Outcome::Disagree { .. } => assert!(d > agree_chi2(), "{d}"),
            _ => continue,
        }
        between += usize::from(d > agree_chi2() && d <= 2.0 * agree_chi2());
    }
    assert!(between > 0);
}

/// The alike check is 2 SE of the part not following the amplitude
/// against the larger measured wave: swept from far apart to alike, each
/// test is "alike" exactly when `CLEAR_SE`·σ_V ≥ the wave, and the sweep
/// holds waves between 1 and 2 σ_V and between 2 and 3 (seed 4311).
#[test]
fn the_alike_edge_is_two_se() {
    let mut rng = Rng::new(4311);
    let (mut one_two, mut two_three) = (0, 0);
    for step in 0..60 {
        let low = 245.0 + (step % 20) as f64 * 2.0;
        let (full, low) = states(
            &mut rng,
            &Case {
                amps: (290.0, low),
                ..BASE
            },
        );
        let cmp = compare(&full, &low, None);
        let d = data(&full, &low, None);
        let ses = widened(&d, None);
        let sigma_v = largest_axis(&fit_at(&d, &ses, 1.0, true, None).unwrap().cov, 4);
        let wave = [&full, &low]
            .iter()
            .map(|s| poise::fit(&s.points, None).unwrap().wave.size.value)
            .fold(0.0, f64::max);
        let alike = matches!(
            cmp.outcome,
            Outcome::CantTell {
                why: CantTell::Alike { .. }
            }
        );
        assert_eq!(
            alike,
            CLEAR_SE * sigma_v >= wave,
            "{} {sigma_v} {wave}",
            cmp.text
        );
        let r = wave / sigma_v;
        one_two += usize::from(r > 1.0 && r < 2.0);
        two_three += usize::from(r > 2.0 && r < 3.0);
    }
    assert!(one_two > 0 && two_three > 0, "{one_two} {two_three}");
}

#[test]
fn the_larger_axis_is_taken() {
    let cov = vec![vec![4.0, 0.0], vec![0.0, 1.0]];
    assert!((largest_axis(&cov, 0) - 2.0).abs() < 1e-12);
    let cov = vec![vec![1.0, 0.0], vec![0.0, 9.0]];
    assert!((largest_axis(&cov, 0) - 3.0).abs() < 1e-12);
    // Rotated by 45°: axes 3 and 1 give a = d = 5, b = 4.
    let cov = vec![vec![5.0, 4.0], vec![4.0, 5.0]];
    assert!((largest_axis(&cov, 0) - 3.0).abs() < 1e-12);
}

/// The scatter check is on N − 6 degrees of freedom (seed 4312).
#[test]
fn the_scatter_check_counts_six_unknowns() {
    for n in [8, 5] {
        let mut seen = 0;
        run(
            4312,
            Case {
                n,
                se_true: 2.0,
                ..BASE
            },
            |c| {
                if let Outcome::CantTell {
                    why: CantTell::Scatter { chi2, dof },
                } = c.outcome
                {
                    assert_eq!(dof, 2 * n - 6);
                    assert!(crate::steadiness::chi2_tail(chi2, dof) < clear_tail());
                    seen += 1;
                }
            },
        );
        assert!(seen > 0);
    }
}

fn slope() -> Slope {
    Slope {
        s_per_day_per_deg: -0.1,
        se: 0.02,
    }
}

/// Wide amplitude ±s and a slope, so every widening term counts.
fn wide(rng: &mut Rng, c: &Case) -> (State, State) {
    let (mut full, mut low) = states(rng, c);
    for p in full.points.iter_mut().chain(low.points.iter_mut()) {
        p.amplitude_se = Some(5.0);
    }
    (full, low)
}

/// The rates' ±s widen by poise's two rules, s·SE_θ then f′·SE_θ from
/// the joint fit at k = 1 (seed 4313).
#[test]
fn the_pms_widen_as_the_heavy_spots_do() {
    let mut rng = Rng::new(4313);
    let (full, low) = wide(
        &mut rng,
        &Case {
            amp_wave: 10.0,
            iso: -0.1,
            ..BASE
        },
    );
    let s = slope();
    let d = data(&full, &low, Some(s));
    let carried: Vec<f64> =
        d.se.iter()
            .map(|se| se.hypot(s.s_per_day_per_deg * 5.0))
            .collect();
    let first = fit_at(&d, &carried, 1.0, false, Some(s)).unwrap();
    let got = widened(&d, Some(s));
    for i in 0..d.rate.len() {
        let wave = first.beta[2] * d.alpha[i].cos() + first.beta[3] * d.alpha[i].sin();
        let e = wave * poise::amplitude_factor_slope(d.amp[i]) * 5.0;
        let want = carried[i].hypot(e);
        assert!((got[i] - want).abs() < 1e-9, "{i}: {} {want}", got[i]);
        assert!(e.abs() > 0.05 || carried[i] > d.se[i], "{i}");
    }
    assert!(got.iter().zip(&carried).any(|(g, c)| g - c > 0.05));
    assert!(carried.iter().zip(&d.se).all(|(c, se)| c - se > 0.05));
}

/// Each test's lever is about its own mean, and a slope's ± is carried
/// into the fit's covariance (seed 4314).
#[test]
fn a_slopes_lever_and_common_error_are_kept() {
    let mut rng = Rng::new(4314);
    let (full, low) = wide(
        &mut rng,
        &Case {
            amp_wave: 10.0,
            iso: -0.1,
            ..BASE
        },
    );
    let d = data(&full, &low, Some(slope()));
    for t in 0..2 {
        let sum: f64 = (0..d.rate.len())
            .filter(|&i| d.test[i] == t)
            .map(|i| d.lever[i])
            .sum();
        assert!(sum.abs() < 1e-9, "{t}: {sum}");
    }
    let ses = widened(&d, Some(slope()));
    let with = fit_at(&d, &ses, 1.0, false, Some(slope())).unwrap();
    let without = fit_at(&d, &ses, 1.0, false, None).unwrap();
    assert!(with.cov[2][2] - without.cov[2][2] > 1e-3, "{:?}", with.cov);
}

/// With the matching slope given, an amplitude wave through isochronism is
/// taken off and the tests agree (seed 4315).
#[test]
fn the_matching_slope_takes_an_amplitude_wave_off() {
    let mut rng = Rng::new(4315);
    let c = Case {
        amp_wave: 10.0,
        iso: -0.1,
        ..BASE
    };
    let mut disagree = 0;
    for _ in 0..TRIALS {
        let (full, low) = states(&mut rng, &c);
        let s = Slope {
            s_per_day_per_deg: -0.1,
            se: 0.005,
        };
        disagree += usize::from(matches!(
            compare(&full, &low, Some(s)).outcome,
            Outcome::Disagree { .. }
        ));
    }
    assert!(share(disagree) <= 0.10, "{disagree}");
}

/// The heavy spot's ± carries the lift: the covariance is the model's
/// linearised in k too, its k column the derivative of f(k·θ)·wave
/// (checked by a central difference), with a slope's common error
/// (seed 4316).
#[test]
fn the_heavy_spots_pm_carries_the_lift() {
    let mut rng = Rng::new(4316);
    let (full, low) = wide(
        &mut rng,
        &Case {
            amp_wave: 10.0,
            iso: -0.1,
            ..BASE
        },
    );
    let s = Some(slope());
    let d = data(&full, &low, s);
    let ses = widened(&d, s);
    let joint = best(profile(&d, &ses, false, s)).unwrap();
    let got = with_lift(&d, &ses, &joint, s).unwrap();
    let (a, b, k, h) = (joint.beta[2], joint.beta[3], joint.k, 1e-6);
    let rows: Vec<Vec<f64>> = (0..d.rate.len())
        .map(|i| {
            let wave = a * d.alpha[i].cos() + b * d.alpha[i].sin();
            let f = |k: f64| poise::amplitude_factor(k * d.amp[i]);
            let mut r = row(&d, i, k, false);
            r.push((f(k + h) - f(k - h)) / (2.0 * h) * wave);
            r
        })
        .collect();
    let (_, cov) = poise::wls(&rows, &d.rate, Some(&ses)).unwrap();
    let mut cov = cov.unwrap();
    poise::add_common(&rows, Some(&ses), &mut cov, &d.lever, slope().se).unwrap();
    for (i, j) in [(2, 2), (2, 3), (3, 3)] {
        assert!(
            (got.cov[i][j] - cov[i][j]).abs() <= 1e-5 * cov[i][i].abs(),
            "{i}{j}"
        );
    }
    assert!(
        got.cov[2][2] > 1.05 * joint.cov[2][2],
        "{} {}",
        got.cov[2][2],
        joint.cov[2][2]
    );
}

/// The bound is the largest |V̂(k)| + 2 SE along V̂(k) over the lift
/// scales within 4 of the separate fit's least χ², and a heavy spot is
/// named only when its size is clear (seed 4317).
#[test]
fn the_bound_and_the_name_follow_their_rules() {
    let mut rng = Rng::new(4317);
    let (mut agreed, mut unnamed) = (0, 0);
    for _ in 0..TRIALS {
        let (full, low) = states(&mut rng, &Case { u: 3.0, ..BASE });
        let c = compare(&full, &low, None);
        let Outcome::Agree {
            size,
            named,
            other_under_s_per_day,
            ..
        } = c.outcome
        else {
            continue;
        };
        agreed += 1;
        let d = data(&full, &low, None);
        let seps = profile(&d, &widened(&d, None), true, None);
        let least = seps.iter().map(|f| f.chi2).fold(f64::INFINITY, f64::min);
        let mut want = 0.0f64;
        let mut set = 0;
        for f in seps.iter().filter(|f| f.chi2 <= least + 4.0) {
            let cv = [[f.cov[4][4], f.cov[4][5]], [f.cov[5][4], f.cov[5][5]]];
            let (v, _) = poise::turn_of(f.beta[4], f.beta[5], Some(cv));
            want = want.max(v.value + CLEAR_SE * v.se.unwrap());
            set += 1;
        }
        assert!(set > 1, "{set}");
        assert!(
            (other_under_s_per_day - want).abs() < 1e-9,
            "{other_under_s_per_day} {want}"
        );
        assert_eq!(named, poise::clear(&size));
        if !named {
            unnamed += 1;
            assert!(c
                .text
                .contains("Heavy spot not stated: its wave is not clear of the noise."));
        }
    }
    assert!(agreed > 0 && unnamed > 0, "{agreed} {unnamed}");
}

/// A session with one test that has a fit and one that does not names the
/// one that does not, whichever comes first.
#[test]
fn a_session_names_the_test_that_lacks_a_fit() {
    use crate::session::Position as P;
    let order = [
        P::H12,
        P::H1h30,
        P::H3,
        P::H4h30,
        P::H6,
        P::H7h30,
        P::H9,
        P::H10h30,
    ];
    let mut rng = Rng::new(21);
    let (full, low) = states(&mut rng, &BASE);
    for (short_wind, good_wind) in [(Some(24.0), Some(0.0)), (Some(0.0), Some(24.0))] {
        let mut readings = Vec::new();
        for (pos, p) in order.iter().zip(&full.points) {
            readings.push(reading(*pos, good_wind, p));
        }
        for (pos, p) in order.iter().zip(&low.points).take(4) {
            readings.push(reading(*pos, short_wind, p));
        }
        let c = compare_states(&readings, None).unwrap();
        assert_eq!(
            c.outcome,
            Outcome::CantTell {
                why: CantTell::NoFit {
                    wind_h: short_wind,
                    marked: None,
                    lacks: Lacks::Positions
                }
            }
        );
        // Both tests are on the sides, fuller first, never one twice.
        assert_eq!((c.full.wind_h, c.low.wind_h), (Some(0.0), Some(24.0)));
    }
}

/// Two states of wind with four upright positions each, a Positions
/// Test's, are not a Dynamic Poise session: no comparison, where one state
/// of five or more is compared and the short one named (#2672).
#[test]
fn a_positions_test_at_two_winds_gets_no_comparison() {
    use crate::session::Position as P;
    let order = [P::H12, P::H3, P::H6, P::H9, P::H1h30];
    let mut rng = Rng::new(23);
    let (full, low) = states(&mut rng, &BASE);
    let at = |n: usize| {
        let mut readings = Vec::new();
        for (s, wind) in [(&full, Some(0.0)), (&low, Some(24.0))] {
            for (pos, p) in order.iter().zip(&s.points).take(n) {
                readings.push(reading(*pos, wind, p));
            }
        }
        readings
    };
    assert!(compare_states(&at(4), None).is_none());
    let mut five = at(4);
    five.push(reading(P::H1h30, Some(0.0), &full.points[4]));
    assert!(matches!(
        compare_states(&five, None).map(|c| c.outcome),
        Some(Outcome::CantTell {
            why: CantTell::NoFit {
                wind_h: Some(24.0),
                marked: None,
                lacks: Lacks::Positions
            }
        })
    ));
}

/// A rate ± of zero, or a rate that is not a number, is no fit.
#[test]
fn a_zero_pm_or_a_nan_rate_is_no_fit() {
    let mut rng = Rng::new(22);
    let (full, low) = states(&mut rng, &BASE);
    let mut l = low.clone();
    l.points[1].rate_se = Some(0.0);
    assert_eq!(lacks(&l), Some(Lacks::RateSe));
    let mut l = low.clone();
    l.points[1].rate_s_per_day = f64::NAN;
    assert_eq!(lacks(&l), Some(Lacks::Fit));
    assert_eq!(
        compare(&full, &l, None).text,
        "Full wind at 281° against 24 h after winding at 170°. Can't compare the tests: in the \
         test 24 h after winding, the positions can't fix a wave."
    );
    assert!(lacks(&full).is_none());
}

/// Only an answer carries the line on nothing adjusted.
#[test]
fn cant_tell_has_no_line_on_nothing_adjusted() {
    let mut rng = Rng::new(24);
    let (full, low) = states(
        &mut rng,
        &Case {
            amps: (290.0, 270.0),
            ..BASE
        },
    );
    let c = compare(&full, &low, None);
    assert!(matches!(c.outcome, Outcome::CantTell { .. }));
    assert!(!c.text.contains("nothing adjusted"), "{}", c.text);
    let mut short = low.clone();
    short.points.truncate(4);
    let c = compare(&full, &short, None);
    assert!(!c.text.contains("nothing adjusted"), "{}", c.text);
}

/// With a slope and an amplitude with no ±, the disagreeing words say its
/// share of the correction's ± is not carried (seed 25).
#[test]
fn a_slope_with_an_amplitude_lacking_its_pm_says_so() {
    let mut rng = Rng::new(25);
    let (full, mut low) = states(
        &mut rng,
        &Case {
            v: 4.0,
            chi_deg: 45.0,
            ..BASE
        },
    );
    low.points[2].amplitude_se = None;
    let c = compare(&full, &low, Some(slope()));
    assert!(
        matches!(
            c.outcome,
            Outcome::Disagree {
                amplitude_se: false,
                ..
            }
        ),
        "{}",
        c.text
    );
    assert!(c.text.contains("an amplitude has no ±"), "{}", c.text);
}

/// T10 (Norm 78 on #2675, set before its run): a 1.5 s/d part that does
/// not follow the amplitude, along the heavy spot (135°) and against it
/// (315°) at 8 positions and along it at 5, 2,000 tests a case on seed
/// 4210: the bound holds the true part in ≥ 97.7% of agreeing tests.
#[test]
fn t10_the_bound_holds_a_part_along_the_heavy_spot() {
    const T10_TRIALS: usize = 2_000;
    // Each case on its own core, each from its own seed as on one thread.
    let cases = [(8, 135.0), (8, 315.0), (5, 135.0)];
    let missed: Vec<String> = crate::cores::on_every_core(&cases, |&(n, chi_deg)| {
        let c = Case {
            n,
            v: 1.5,
            chi_deg,
            ..BASE
        };
        let mut bounds = Vec::new();
        let mut held = 0;
        run_n(4210, T10_TRIALS, c, |cmp| {
            if let Outcome::Agree {
                other_under_s_per_day: x,
                ..
            } = cmp.outcome
            {
                bounds.push(x);
                held += usize::from(x >= c.v);
            }
        });
        bounds.sort_by(f64::total_cmp);
        let share = held as f64 / bounds.len() as f64;
        eprintln!(
            "T10 {n} {chi_deg}: agree {}, held {share}, median bound {}",
            bounds.len(),
            bounds[bounds.len() / 2]
        );
        (share < 0.977).then(|| format!("{n} {chi_deg}: held {share}"))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(missed.is_empty(), "{missed:?}");
}

/// The bound's set of lift scales is those within 4 of the separate fit's
/// least χ², not every one. With f the same at a test's every position the
/// separate fit is the two tests fitted alone and its χ² is flat in k, so
/// the amplitude here changes 30° round the dial, which fixes k: some
/// agreeing tests' bound is then below the largest over all 33 (seed
/// 4318).
#[test]
fn the_bound_is_over_the_two_se_set_of_k_only() {
    let mut rng = Rng::new(4318);
    let c = Case {
        amp_wave: 30.0,
        amps: (300.0, 150.0),
        ..BASE
    };
    let mut narrower = 0;
    for _ in 0..TRIALS {
        let (full, low) = states(&mut rng, &c);
        let Outcome::Agree {
            other_under_s_per_day: x,
            ..
        } = compare(&full, &low, None).outcome
        else {
            continue;
        };
        let d = data(&full, &low, None);
        let seps = profile(&d, &widened(&d, None), true, None);
        let least = seps.iter().map(|f| f.chi2).fold(f64::INFINITY, f64::min);
        let bound = |f: &Fitted| {
            let cv = [[f.cov[4][4], f.cov[4][5]], [f.cov[5][4], f.cov[5][5]]];
            let (v, _) = poise::turn_of(f.beta[4], f.beta[5], Some(cv));
            v.value + CLEAR_SE * v.se.unwrap()
        };
        let within = seps
            .iter()
            .filter(|f| f.chi2 - least <= 4.0)
            .map(bound)
            .fold(0.0, f64::max);
        let every = seps.iter().map(bound).fold(0.0, f64::max);
        assert!((x - within).abs() < 1e-9, "{x} {within}");
        narrower += usize::from(x < every - 1e-6);
    }
    assert!(narrower > 0);
}

/// Two tests with one heavy spot give its place in the names chosen, the
/// degrees and the hour the same place on the dial (#4515).
#[test]
fn the_heavy_spots_degrees_turn_with_hour_down() {
    use crate::position_names::PositionNames::{Crown, HourDown, HourUp, Pendant};
    let (full, low) = states(&mut Rng::new(23), &BASE);
    let c = compare(&full, &low, None);
    let place = &c.heavy_rows()[0].1;
    for n in [Crown, HourUp, Pendant] {
        assert_eq!(n.poise_text(place), "4H30 at the top, 137 ± 6°");
        assert_eq!(n.poise_text(&c.text), c.text);
    }
    assert_eq!(HourDown.poise_text(place), "10:30 Down, 317 ± 6°");
    let text = HourDown.poise_text(&c.text);
    assert!(
        text.contains(" Heavy spot hangs lowest in 10:30 Down (317 ± 6°). "),
        "{text}"
    );
}

/// The facts box's two rows, whole, for each answer (#2672, Hugh 79 on
/// #2721): the place, or "Not stated", then the comparison's answer.
#[test]
fn the_heavy_rows_are_whole_for_each_answer() {
    let rows = |c: &Comparison| {
        let [(a, b), (x, y)] = c.heavy_rows();
        assert_eq!((a.as_str(), x.as_str()), ("Heavy spot", "Two Amplitudes"));
        (b, y)
    };
    let mut rng = Rng::new(23);
    let (full, low) = states(&mut rng, &BASE);
    let c = compare(&full, &low, None);
    assert_eq!(
        rows(&c),
        (
            "4H30 at the top, 137 ± 6°".to_string(),
            "one heavy spot fits both waves".to_string()
        )
    );
    let unnamed = Comparison {
        outcome: Outcome::Agree {
            size: Term {
                value: 0.1,
                se: Some(1.0),
                no_pm: None,
            },
            peak_deg: Term {
                value: 0.0,
                se: Some(90.0),
                no_pm: None,
            },
            named: false,
            other_under_s_per_day: 1.0,
        },
        ..c.clone()
    };
    assert_eq!(
        rows(&unnamed),
        (
            "Not stated".to_string(),
            "one heavy spot fits both waves".to_string()
        )
    );
    let v = Case {
        v: 4.0,
        chi_deg: 45.0,
        ..BASE
    };
    let (full, low) = states(&mut rng, &v);
    let d = compare(&full, &low, None);
    assert_eq!(
        rows(&d),
        (
            "Not stated".to_string(),
            "one heavy spot does not fit both waves".to_string()
        )
    );
}

/// The rows where the two tests can't be compared: no place, and why in a
/// few words (#2672, Hugh 79 on #2721).
#[test]
fn the_heavy_rows_say_why_two_tests_cant_be_compared() {
    let (full, low) = states(&mut Rng::new(23), &BASE);
    let c = compare(&full, &low, None);
    let answer = |why| {
        let [(a, b), (x, y)] = Comparison {
            outcome: Outcome::CantTell { why },
            ..c.clone()
        }
        .heavy_rows();
        assert_eq!((a.as_str(), x.as_str()), ("Heavy spot", "Two Amplitudes"));
        (b, y)
    };
    let lacks = |lacks| CantTell::NoFit {
        wind_h: None,
        marked: None,
        lacks,
    };
    assert_eq!(
        answer(lacks(Lacks::Positions)),
        (
            "Not stated".to_string(),
            "can't compare: a test has under 5 upright positions".to_string()
        )
    );
    let short = |why| answer(why).1;
    assert_eq!(
        short(lacks(Lacks::Amplitude)),
        "can't compare: a position has no amplitude"
    );
    assert_eq!(
        short(lacks(Lacks::RateSe)),
        "can't compare: a position's rate has no ±"
    );
    assert_eq!(
        short(lacks(Lacks::Fit)),
        "can't compare: a test's positions can't fix a wave"
    );
    let band = CantTell::NullBand {
        wind_h: None,
        marked: None,
        angle_deg: 0.0,
        amplitude_deg: 221.0,
        reached_by_se: None,
    };
    assert_eq!(short(band), "can't compare: a position is near 219.5°");
    let alike = CantTell::Alike {
        sigma_v: 1.0,
        wave_s_per_day: 1.0,
    };
    assert_eq!(
        short(alike),
        "can't compare: the amplitudes are too alike to compare"
    );
    let scatter = CantTell::Scatter {
        chi2: 30.0,
        dof: 10,
    };
    assert_eq!(
        short(scatter),
        "can't compare: the positions scatter more than their ± allow"
    );
}

/// Compare With sets the test on show against another in either order:
/// the fuller is `full` either way, and the flag says which was `a`.
#[test]
fn a_pair_in_either_order_is_one_comparison() {
    let mut rng = Rng::new(23);
    let (full, low) = states(&mut rng, &BASE);
    let (c, a_full) = compare_pair(&full, &low, None);
    let (d, b_full) = compare_pair(&low, &full, None);
    assert!(a_full && !b_full);
    assert_eq!(c, d);
    assert_eq!(c, compare(&full, &low, None));
    let bare = State {
        wind_h: None,
        marked: None,
        points: Vec::new(),
    };
    assert!(is_fuller(&full, &bare) && !is_fuller(&bare, &full));
    assert!(is_fuller(&bare, &bare));
}

/// A test is named by the best fact it has (Hugh 79 on #2721): its hours
/// since full wind, else the Wind its take is marked with, "full wind"
/// or "let down", else "wind not given".
#[test]
fn a_test_is_named_by_its_marked_wind_without_hours() {
    use crate::poise_test::Wind;
    let (mut full, mut low) = states(&mut Rng::new(23), &BASE);
    (full.wind_h, full.marked) = (None, Some(Wind::FullWind));
    (low.wind_h, low.marked) = (None, Some(Wind::LetDown));
    let c = compare(&full, &low, None);
    assert_eq!(
        c.text,
        "Full wind at 280° against let down at 171°. One heavy spot on the balance explains \
         both tests. Heavy spot hangs lowest with 4H30 at the top (137 ± 6°). Any part that \
         does not follow the balance's amplitude is under 2.3 s/d. This is consistent with \
         the balance; it is not proof. Compares two tests of the same watch, with nothing \
         adjusted between them."
    );
    let mut short = low.clone();
    short.points.truncate(3);
    assert_eq!(
        compare(&full, &short, None).text,
        "Full wind at 280° against let down at 171°. Can't compare the tests: the test let \
         down has 3 upright positions, and a comparison needs 5."
    );
    let mut few = full.clone();
    few.points.truncate(3);
    assert!(
        compare(&few, &low, None)
            .text
            .contains("Can't compare the tests: the test at full wind has 3 upright"),
        "{}",
        compare(&few, &low, None).text
    );
    // Hours given win over the mark.
    let mut later = low.clone();
    later.wind_h = Some(24.0);
    assert!(compare(&full, &later, None)
        .text
        .starts_with("Full wind at 280° against 24 h after winding at 171°."));
    // Neither: as before.
    low.marked = None;
    assert!(compare(&full, &low, None)
        .text
        .starts_with("Full wind at 280° against wind not given at 171°."));
}

/// Two tests at equal mean amplitude: the session's comparison and the
/// app's pair, in either order, take the fuller-wound as the fuller
/// (Trevor 165, Max 93 on #2721).
#[test]
fn equal_amplitudes_make_the_fuller_wound_test_the_fuller_everywhere() {
    use crate::session::Position as P;
    let order = [
        P::H12,
        P::H1h30,
        P::H3,
        P::H4h30,
        P::H6,
        P::H7h30,
        P::H9,
        P::H10h30,
    ];
    let (full, _) = states(&mut Rng::new(20), &BASE);
    let mut later = full.clone();
    later.wind_h = Some(24.0);
    for p in &mut later.points {
        p.rate_s_per_day -= 8.0;
    }
    assert_eq!(side(&full).amplitude_deg, side(&later).amplitude_deg);
    let mut readings = Vec::new();
    for s in [&full, &later] {
        for (pos, p) in order.iter().zip(&s.points) {
            readings.push(reading(*pos, s.wind_h, p));
        }
    }
    let c = compare_states(&readings, None).unwrap();
    assert_eq!((c.full.wind_h, c.low.wind_h), (Some(0.0), Some(24.0)));
    let (pair, a_full) = compare_pair(&full, &later, None);
    assert!(a_full && is_fuller(&full, &later) && !is_fuller(&later, &full));
    assert_eq!(pair, c);
    // In either order, as the app gives them: the fuller-wound is full.
    let (swapped, a_full) = compare_pair(&later, &full, None);
    assert!(!a_full);
    assert_eq!(swapped, c);
    // By the marks alone: Full Wind before none before Let Down; of two
    // alike, the first.
    let marked = |wind_h, marked| State {
        wind_h,
        marked,
        ..full.clone()
    };
    use crate::poise_test::Wind;
    let order = [
        marked(None, Some(Wind::FullWind)),
        marked(Some(3.0), Some(Wind::LetDown)),
        marked(None, None),
        marked(None, Some(Wind::LetDown)),
    ];
    for (i, a) in order.iter().enumerate() {
        for (j, b) in order.iter().enumerate() {
            assert_eq!(is_fuller(a, b), i <= j, "{i} against {j}");
        }
    }
}

/// A test whose mean amplitude is not finite counts as having none, so
/// Compare With gives one comparison in either order (Norm 102, #2747).
#[test]
fn a_non_finite_amplitude_is_no_amplitude_in_either_order() {
    let (full, mut low) = states(&mut Rng::new(23), &BASE);
    low.points[0].amplitude_deg = Some(f64::NAN);
    assert!(side(&low).amplitude_deg.is_some_and(f64::is_nan));
    assert!(is_fuller(&full, &low) && !is_fuller(&low, &full));
    let (c, a_full) = compare_pair(&full, &low, None);
    let (d, b_full) = compare_pair(&low, &full, None);
    assert!(a_full && !b_full);
    assert_eq!((c.full.wind_h, c.low.wind_h), (d.full.wind_h, d.low.wind_h));
    assert_eq!((c.full.wind_h, c.low.wind_h), (full.wind_h, low.wind_h));
    assert_eq!(c.text, d.text);
    // Both not finite: a tie, broken by wind as with neither.
    let mut other = full.clone();
    other.points[0].amplitude_deg = Some(f64::INFINITY);
    assert!(is_fuller(&other, &low) && !is_fuller(&low, &other));
    // Infinity on the less-wound test: it is no amplitude, not the highest.
    let mut inf_low = low.clone();
    inf_low.points[0].amplitude_deg = Some(f64::INFINITY);
    assert!(is_fuller(&full, &inf_low) && !is_fuller(&inf_low, &full));
    // NaN on the fuller-wound test, infinity on the other: a tie on wind.
    let mut nan_full = full.clone();
    nan_full.points[0].amplitude_deg = Some(f64::NAN);
    assert!(is_fuller(&nan_full, &inf_low) && !is_fuller(&inf_low, &nan_full));
}

/// A stop read twice is one angle (math ruling on #3062, Q6b; Norm 176
/// on #3065): a state with 12H twice and 3H, 6H and 9H once has four
/// upright angles from five readings, so it shows no wave and is not
/// compared, and the words and the pane's count say 4.
#[test]
fn a_stop_read_twice_is_one_angle_and_gets_no_comparison() {
    use crate::session::Position as P;
    let order = [
        P::H12,
        P::H1h30,
        P::H3,
        P::H4h30,
        P::H6,
        P::H7h30,
        P::H9,
        P::H10h30,
    ];
    let mut rng = Rng::new(29);
    let (full, low) = states(&mut rng, &BASE);
    let mut readings: Vec<_> = order
        .iter()
        .zip(&full.points)
        .map(|(pos, p)| reading(*pos, Some(0.0), p))
        .collect();
    let twice = [P::H12, P::H12, P::H3, P::H6, P::H9];
    let short: Vec<_> = twice
        .iter()
        .zip(&low.points)
        .map(|(pos, p)| reading(*pos, Some(24.0), p))
        .collect();
    assert_eq!(poise::reading_angles(&short), 4);
    assert_eq!(
        poise::unfitted_text(poise::reading_angles(&short), true),
        "Needs 5 upright positions to fit; this take has 4"
    );
    assert!(poise::shown_fit(short.iter().map(|r| (r.position, &r.measurement))).is_none());
    // Two such states, neither covering the dial, are no poise test:
    // no comparison at all.
    let both: Vec<_> = [Some(0.0), Some(24.0)]
        .into_iter()
        .flat_map(|w| {
            short.iter().map(move |r| crate::session::Reading {
                wind_h: w,
                ..r.clone()
            })
        })
        .collect();
    assert!(compare_states(&both, None).is_none());
    readings.extend(short);
    let c = compare_states(&readings, None).unwrap();
    assert_eq!(
        c.outcome,
        Outcome::CantTell {
            why: CantTell::NoFit {
                wind_h: Some(24.0),
                marked: None,
                lacks: Lacks::Positions
            }
        }
    );
    assert_eq!((c.full.positions, c.low.positions), (8, 4));
    assert!(
        c.text
            .contains("has 4 upright positions, and a comparison needs 5"),
        "{}",
        c.text
    );
}

/// Hugh 171 on #3062 (c): a test with five angles or more that lacks
/// positions lacks them for a gap round the dial, and the words say the
/// gap, not the count; with fewer, the count as before.
#[test]
fn a_test_with_a_gap_over_180_says_the_gap() {
    use crate::poise_test::Wind;
    let (mut full, mut low) = states(&mut Rng::new(23), &BASE);
    (full.wind_h, full.marked) = (None, Some(Wind::FullWind));
    (low.wind_h, low.marked) = (None, Some(Wind::LetDown));
    let mut gapped = low.clone();
    gapped.points.truncate(5);
    for (i, p) in gapped.points.iter_mut().enumerate() {
        p.angle_deg = 30.0 * i as f64;
    }
    assert_eq!(poise::angles(&gapped.points), 5);
    assert!(!poise::covers(&gapped.points));
    let c = compare(&full, &gapped, None);
    assert!(
        c.text.ends_with(
            "Can't compare the tests: the test let down has a gap over 180° round the dial, \
             and a comparison needs every gap 180° or less."
        ),
        "{}",
        c.text
    );
    assert_eq!(
        c.heavy_rows()[1].1,
        "can't compare: a test has a gap over 180° round the dial"
    );
    let mut few = low.clone();
    few.points.truncate(4);
    let c = compare(&full, &few, None);
    assert!(
        c.text
            .ends_with("the test let down has 4 upright positions, and a comparison needs 5."),
        "{}",
        c.text
    );
    assert_eq!(
        c.heavy_rows()[1].1,
        "can't compare: a test has under 5 upright positions"
    );
}

/// Hugh 171 on #3062 (e): the scatter words ask for eight positions in
/// each test only while a test has fewer.
#[test]
fn the_scatter_words_ask_for_eight_only_while_a_test_has_fewer() {
    let ask = " Eight positions in each test can show why.";
    assert_eq!(SCATTER_HINT_UNDER, 8);
    assert_eq!(scatter_hint(&[7, 8]), ask);
    assert_eq!(scatter_hint(&[8, 7]), ask);
    assert_eq!(scatter_hint(&[8, 8]), "");
    assert_eq!(scatter_hint(&[16, 12]), "");
}
