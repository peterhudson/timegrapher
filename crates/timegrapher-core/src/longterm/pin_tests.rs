//! Pins for the period search's and shape fit's rules that no other test
//! checked (#1438): each test names the rule it holds.

use super::*;
use crate::periodicity::Wheel;
use crate::synth::Rng;

fn series(n: usize, step: f64, f: impl Fn(f64) -> f64, noise: f64, seed: u64) -> Grid {
    let mut rng = Rng::new(seed);
    Grid {
        t0: 0.0,
        step,
        y: (0..n)
            .map(|i| f((i as f64 + 0.5) * step) + noise * rng.normal())
            .collect(),
    }
}

fn sine(period: f64) -> impl Fn(f64) -> f64 {
    move |t| (std::f64::consts::TAU * t / period).sin()
}

/// Below the median window's frequency (periods longer than it) the
/// noise model passes everything; above it, the (1 − sinc)² shape with
/// the median's extra scatter.
#[test]
fn the_noise_model_passes_periods_longer_than_the_detrend_window() {
    let w = 1800.0;
    for fw in [0.25, 0.5, 1.0] {
        assert_eq!(noise_pass(fw / w, w), 1.0, "f·w {fw}");
    }
    let x = std::f64::consts::PI * 2.0;
    let h = x.sin() / x;
    let want = (1.0 - h).powi(2) + (std::f64::consts::FRAC_PI_2 - 1.0) * h * h;
    assert!((noise_pass(2.0 / w, w) - want).abs() < 1e-12);
}

/// Under four readings nothing is taken out: three can't hold a trend
/// and a quadratic through them would zero them.
#[test]
fn under_four_readings_are_not_detrended() {
    let g = Grid {
        t0: 0.0,
        step: 10.0,
        y: vec![1.0, f64::NAN, 5.0, 2.0],
    };
    let d = detrend(&g, DETREND_S);
    assert_eq!(d.y[0], 1.0);
    assert!(d.y[1].is_nan());
    assert_eq!(&d.y[2..], &[5.0, 2.0]);
}

/// The running median is at least 3 steps wide, however short the
/// window asked for.
#[test]
fn the_running_median_spans_at_least_three_steps() {
    let g = Grid {
        t0: 0.0,
        step: 600.0,
        y: vec![0.0; 4],
    };
    assert_eq!(detrend_window(&g, 60.0), Some(3));
    // A quarter of the run is one step here: still three.
    assert_eq!(detrend_window(&g, 5000.0), Some(3));
}

/// On an even fold the top harmonic (the Nyquist bin) has one coefficient
/// per pair of bins, not two: an alternating profile is given back as it
/// is, not doubled.
#[test]
fn the_top_harmonic_of_an_even_fold_is_sized_once() {
    let p: Vec<f64> = (0..8)
        .map(|i| if i % 2 == 0 { 1.0 } else { -1.0 })
        .collect();
    let s = sized_shape(&p, 4, &|_, _| true);
    for (a, b) in s.iter().zip(&p) {
        assert!((a - b).abs() < 1e-12, "{s:?}");
    }
}

/// A harmonic shows when its power passes the 1% χ²(2) bar on its two
/// coefficients' share of the noise, times π/2 for the fold's medians:
/// 1.2 times the bar without the π/2 does not show, 1.2 times with it
/// does.
#[test]
fn a_harmonic_shows_past_its_bar_times_half_pi() {
    let resid = series(3600, 1.0, |_| 0.0, 1.0, 31);
    let period = 60.0;
    let shows = harmonic_shows(&resid, period);
    let rho = crate::confidence::long_run_rho(&resid.y, crate::confidence::Slow::Line);
    let n = resid.y.len() as f64;
    for h in [2usize, 3, 5] {
        let noise = variance(&resid.y) * (1.0 - rho * rho) * ar1_shape(h as f64 / period, rho);
        let chi = 9.21 * 2.0 / n * noise;
        assert!(!shows(h, 1.2 * chi), "harmonic {h}");
        assert!(
            shows(h, 1.2 * chi * std::f64::consts::FRAC_PI_2),
            "harmonic {h}"
        );
    }
}

/// A fold has one bin per grid step, from 8 to 240.
#[test]
fn a_fold_has_a_bin_a_step_from_8_to_240() {
    assert_eq!(fold_bins(3.0, 1.0), 8);
    assert_eq!(fold_bins(100.0, 1.0), 100);
    assert_eq!(fold_bins(200.0, 1.0), 200);
    assert_eq!(fold_bins(2000.0, 1.0), 240);
}

/// A line at the 5th to 8th harmonic of a found cycle is labelled so,
/// as the 2nd to 4th are.
#[test]
fn a_line_up_to_the_8th_harmonic_is_labelled() {
    let g = series(600, 1.0, sine(60.0), 0.1, 13);
    let one = analyse(&g, &LongConfig::default()).components.remove(0);
    let at = |p: f64| Component {
        period_s: p,
        resolution_s: p * p / 7200.0,
        harmonic_of: None,
        ..one.clone()
    };
    for n in [2u8, 5, 6, 8] {
        let mut cs = vec![at(600.0), at(600.0 / f64::from(n))];
        label_harmonics(&mut cs);
        assert_eq!(cs[1].harmonic_of.map(|h| h.n), Some(n));
    }
}

/// A reading whose phase falls a hair under a bin edge in floating point
/// goes to the bin above, as one exactly on it does: a 15 s cycle read
/// every second in 30 bins puts each reading on an odd bin edge, and
/// 61.5 s / 15 s × 30 comes to 122.99999999999999.
#[test]
fn a_phase_a_hair_under_a_bin_edge_goes_to_the_bin_above() {
    assert_eq!(phase_bin(61.5, 15.0, 30), (4, 3));
    assert_eq!(phase_bin(73.5, 9.0, 30), (8, 5));
    let g = Grid {
        t0: 0.0,
        step: 1.0,
        y: (0..600).map(|i| ((2 * i + 1) % 30) as f64).collect(),
    };
    let f = fold(&g, 15.0, 30);
    for b in 0..30 {
        if b % 2 == 1 {
            assert_eq!((f.counts[b], f.profile[b]), (40, b as f64), "bin {b}");
        } else {
            assert_eq!(f.counts[b], 0, "bin {b}");
        }
    }
}

/// No period longer than half the run is searched, even when a longer
/// one is asked for: under two turns can't show a cycle.
#[test]
fn no_period_past_half_the_run_is_searched() {
    let g = series(3600, 1.0, |_| 0.0, 1.0, 17);
    let r = analyse(
        &g,
        &LongConfig {
            max_period_s: Some(3600.0),
            ..Default::default()
        },
    );
    let longest = r.search.period_s.iter().copied().fold(0.0, f64::max);
    assert!(longest > 1000.0 && longest <= 1800.0 + 1e-9, "{longest}");
}

/// A component's fold is of the series before its own shape is taken
/// out, so the raster shows the cycle: a 60 s sine of size 1 folds to a
/// profile about 2 from peak to peak.
#[test]
fn a_components_fold_shows_the_cycle_itself() {
    let g = series(1800, 1.0, sine(60.0), 0.1, 5);
    let r = analyse(&g, &LongConfig::default());
    let c = &r.components[0];
    let fin = c.fold.profile.iter().copied().filter(|v| v.is_finite());
    let (lo, hi) = fin.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    });
    assert!(hi - lo > 1.6, "{lo} to {hi}");
}

/// The misfit takes out no more of a cycle's harmonics than whole turns
/// in the run: a cycle said to need 8 harmonics over 2.5 turns is taken
/// out as one of 2 would be.
#[test]
fn the_misfit_takes_out_no_more_harmonics_than_whole_turns() {
    let (step, n) = (0.25, 7200);
    let mut z = Rng::new(41);
    let mut walk = 0.0;
    let y = (0..n)
        .map(|i| {
            walk += 5e-7 * z.normal();
            walk + 1e-4 * z.normal() + 3e-4 * sine(720.0)((i as f64 + 0.5) * step)
        })
        .collect();
    let cfg = LongConfig::default();
    let d = detrend(&Grid { t0: 0.0, step, y }, cfg.detrend_s);
    let one = analyse(&series(600, 1.0, sine(60.0), 0.1, 13), &cfg)
        .components
        .remove(0);
    let with = |harmonics: u8| {
        let c = Component {
            period_s: 720.0,
            harmonics,
            ..one.clone()
        };
        format!("{:?}", misfit_without(&d, &[c], &cfg))
    };
    assert_eq!(with(8), with(2));
    assert_ne!(with(1), with(2));
}

/// A sine fit needs at least two points for each term: one period's fit
/// (a mean and two terms) takes six.
#[test]
fn a_sine_fit_needs_two_points_a_term() {
    let g = |n: usize| series(n, 1.0, sine(4.0), 0.0, 1);
    assert!(sines_fit(&g(5), &[4.0]).is_none());
    assert!(sines_fit(&g(6), &[4.0]).is_some());
}

/// Of a period and its submultiples, the shortest whose fold explains
/// 90% of the best one's is taken: a 60 s sine with a weaker 120 s one
/// beside it (5% of the variance) scores best at 120 s, where both its
/// harmonics stand, and is read at 60 s first.
#[test]
fn a_submultiple_explaining_nine_tenths_is_taken() {
    let f = |t: f64| sine(60.0)(t) + 0.25 * sine(120.0)(t + 13.0);
    let g = series(7200, 1.0, f, 0.5, 23);
    let r = analyse(&g, &LongConfig::default());
    let s = &r.search;
    let top = s.period_s[(0..s.score.len())
        .max_by(|&a, &b| s.score[a].total_cmp(&s.score[b]))
        .unwrap()];
    assert!((top - 120.0).abs() < 2.0, "best scored {top}");
    let ratio = explained_at(&r.detrended, 60.0, 60) / explained_at(&r.detrended, 120.0, 120);
    assert!(ratio > 0.9 && ratio < 0.99, "{ratio}");
    assert!(
        (r.components[0].period_s - 60.0).abs() < 0.5,
        "{}",
        r.components[0].period_s
    );
}

/// The period is refined in a second, twenty times finer pass: a clean
/// 57.3 s sine over 2 h (a resolution of 0.46 s) is read within 0.005 s,
/// where the coarse pass alone, in steps of a twentieth of a resolution,
/// can leave 0.011 s.
#[test]
fn a_period_is_refined_in_a_finer_pass() {
    let g = series(7200, 1.0, sine(57.3), 0.01, 3);
    let p = analyse(&g, &LongConfig::default()).components[0].period_s;
    assert!((p - 57.3).abs() < 0.005, "{p}");
}

fn wheels() -> Vec<Wheel> {
    [
        ("fourth wheel", 60.0),
        ("third wheel", 450.0),
        ("centre wheel", 3600.0),
    ]
    .into_iter()
    .map(|(name, period_s)| Wheel {
        name: name.into(),
        period_s,
    })
    .collect()
}

/// A wheel more than [`NEAREST_WHEEL_REACH`] off a cycle's period is not
/// named as its nearest ("nearest is the fourth wheel, -62.7% off", #2342
/// item 11; Norm on #2100); one inside it is.
#[test]
fn a_far_wheel_is_not_named_nearest() {
    let (wheel, nearest) = wheel_of(&wheels(), 22.4, 0.5);
    assert!(wheel.is_none() && nearest.is_none(), "{nearest:?}");
    // 12% off: past the 10% reach, so not named (a wider reach would be).
    let (wheel, nearest) = wheel_of(&wheels(), 67.2, 0.5);
    assert!(wheel.is_none() && nearest.is_none(), "{nearest:?}");
    let (wheel, nearest) = wheel_of(&wheels(), 65.0, 0.5);
    assert!(wheel.is_none());
    let (name, off) = nearest.expect("8% off is named");
    assert!(
        name.contains("fourth") && (off - 100.0 * (65.0 / 60.0 - 1.0)).abs() < 1e-9,
        "{name} {off}"
    );
}

/// The nearest wheel is named with how far off it is, never the farthest.
#[test]
fn the_nearest_wheel_is_named() {
    let (_, nearest) = wheel_of(&wheels(), 61.2, 0.5);
    let (name, off) = nearest.unwrap();
    assert_eq!(name, "fourth wheel");
    assert!((off - 2.0).abs() < 1e-9, "{off}");
    assert_eq!(wheel_of(&wheels(), 440.0, 1.0).1.unwrap().0, "third wheel");
}

/// A period within 1% of a wheel's is that wheel's, though past the
/// resolution; beyond 1% and the resolution, it isn't.
#[test]
fn a_period_within_one_percent_is_the_wheels() {
    assert_eq!(
        wheel_of(&wheels(), 60.5, 0.1).0.as_deref(),
        Some("fourth wheel")
    );
    assert_eq!(wheel_of(&wheels(), 60.7, 0.1).0, None);
    assert_eq!(
        wheel_of(&wheels(), 60.7, 0.8).0.as_deref(),
        Some("fourth wheel")
    );
}

/// A component at `period` with `resolution`, tied to wheels as
/// [`wheel_of`] ties it.
fn component_at(period: f64, resolution: f64, wheels: &[Wheel]) -> Component {
    let (wheel, nearest_wheel) = wheel_of(wheels, period, resolution);
    Component {
        period_s: period,
        resolution_s: resolution,
        significance: 10.0,
        beyond_simulated: false,
        harmonics: 1,
        explained: 0.0,
        peak_to_peak: 0.0,
        wheel,
        nearest_wheel,
        shape: Vec::new(),
        fold: Fold {
            period_s: period,
            profile: Vec::new(),
            counts: Vec::new(),
            raster: Vec::new(),
            t0: 0.0,
        },
        harmonic_of: None,
    }
}

/// The match rule is said as the wider of its two parts for the wheel
/// named, never "±0.0 s or 1%" (#2342 item 11, Norm on #2100), and it is
/// the rule [`wheel_of`] applies: a period just inside the wider part
/// matches, one just past it does not.
#[test]
fn the_match_rule_is_said_as_its_wider_part() {
    let escape = vec![Wheel {
        name: "escape wheel".into(),
        period_s: 7.5,
    }];
    // 1% of 7.5 s is 0.075 s, wider than a 0.02 s resolution.
    let note = wheel_note(&component_at(7.55, 0.02, &escape), &escape);
    assert_eq!(
        note,
        "matches the escape wheel (+0.7% off; a match is within 1% of its turn)"
    );
    let note = wheel_note(&component_at(7.6, 0.02, &escape), &escape);
    assert_eq!(
        note,
        "no wheel listed within 1% of its turn; nearest is the escape wheel, +1.3% off"
    );
    // A 2 s resolution is wider than 1% of 60 s.
    let note = wheel_note(&component_at(61.5, 2.0, &wheels()), &wheels());
    assert_eq!(
        note,
        "matches the fourth wheel (+2.5% off; a match is within the search's resolution, ±2.00 s)"
    );
    let note = wheel_note(&component_at(62.5, 2.0, &wheels()), &wheels());
    assert!(
        note.starts_with("no wheel listed within the search's resolution, ±2.00 s; nearest"),
        "{note}"
    );
    assert!(!note.contains(" or 1%"), "{note}");
    // No wheel within reach: nothing said.
    assert_eq!(
        wheel_note(&component_at(22.4, 0.5, &wheels()), &wheels()),
        ""
    );
    assert_eq!(match_reach_s(7.5, 0.02), 0.075);
    assert_eq!(match_reach_s(60.0, 2.0), 2.0);
}

/// The caveat that a cycle may be noise is given from ρ 0.7, not below.
#[test]
fn a_cycle_may_be_noise_from_rho_0_7() {
    let g = series(1800, 1.0, sine(60.0), 0.1, 5);
    let mut r = analyse(&g, &LongConfig::default());
    assert!(!r.components.is_empty());
    for (rho, given) in [(0.6, false), (0.69, false), (0.7, true), (0.9, true)] {
        r.search.rho = rho;
        assert_eq!(period_may_be_noise(&r).is_some(), given, "ρ {rho}");
    }
}

/// The rate profile's last bin reads across to its first, as the average
/// cycle wraps: on a sine its last bin's rate is the centred slope.
#[test]
fn the_rate_profiles_last_bin_wraps_to_its_first() {
    let (n, period) = (12, 120.0);
    let p: Vec<f64> = (0..n)
        .map(|i| 1e-3 * (std::f64::consts::TAU * i as f64 / n as f64).sin())
        .collect();
    let dt = period / n as f64;
    let r = rate_profile(&p, period);
    for i in [0, n - 1] {
        let (a, b) = (p[(i + n - 1) % n], p[(i + 1) % n]);
        let want = -(b - a) / (2.0 * dt) * 86400.0;
        assert!(
            (r[i] - want).abs() < 1e-9,
            "bin {i}: {} against {want}",
            r[i]
        );
    }
}

#[test]
fn a_skipped_harmonic_is_left_out_of_the_sum_and_the_term_count() {
    // #1606: a harmonic on a wheel adds neither its power nor a term, so
    // the gamma tail is read over the terms summed, not the harmonic
    // number. White powers at j = 1: 10 at every harmonic but the 4th,
    // the wheel's, which is skipped (its power is 0, so only the term
    // count can tell the two readings apart).
    let white: Vec<f64> = (0..9)
        .map(|h| match h {
            0 | 4 => 0.0,
            _ => 10.0,
        })
        .collect();
    let got = harmonic_score(&white, 1, 8, |h| h == 4);
    // 7 terms summing to 70 at the 8th harmonic: the best count.
    assert_eq!(got.1, 8, "{got:?}");
    assert!((got.0 + log10_gamma_tail(7, 70.0)).abs() < 1e-12, "{got:?}");
    // Read over the harmonic number (8 terms), it would score lower.
    assert!(got.0 > -log10_gamma_tail(8, 70.0) + 1.0, "{got:?}");
    // With nothing skipped the 4th counts as a term of 0.
    let full = harmonic_score(&white, 1, 8, |_| false);
    assert!(
        (full.0 + log10_gamma_tail(8, 70.0)).abs() < 1e-12,
        "{full:?}"
    );
}

/// A short timing line's floor is half a unit of the place its ms size
/// is written to (#2394).
#[test]
fn the_timing_swing_floor_is_half_the_shown_ms_place() {
    use crate::figure_text::{base_digits, difference_digits};
    let place = 10f64.powi(-(difference_digits(base_digits::BEAT_ERROR) as i32));
    assert!((MIN_TIMING_SWING_MS - 0.5 * place).abs() < 1e-15);
    assert_eq!(
        crate::session::size_text(MIN_TIMING_SWING_MS, "ms"),
        "0.001 ms"
    );
}

/// Below 30 s a line is gated on its timing swing in ms, the size it
/// is shown in; from 30 s on, on its rate swing in s/d (#2394).
#[test]
fn a_timing_line_is_gated_in_the_unit_it_is_shown_in() {
    let sine = |p_s: f64| -> Vec<f64> {
        (0..64)
            .map(|i| p_s * (2.0 * std::f64::consts::PI * i as f64 / 64.0).sin())
            .collect()
    };
    // 3 s: 0.06 s/d of rate swing is a timing swing near 0.0003 ms,
    // which would read "0.000 ms". Not named.
    let p = 3.0;
    let a = 0.06 * p / (2.0 * std::f64::consts::PI * 86400.0) / 2.0;
    let shape = sine(a);
    assert!(rate_swing(&shape, p) >= MIN_RATE_SWING_S_PER_DAY);
    assert!(!timing_line_shows(&shape, p, 2.0 * a));
    // 3 s at 0.0006 ms: named, and reads "0.001 ms".
    let a = 0.0006e-3 / 2.0;
    assert!(timing_line_shows(&sine(a), p, 2.0 * a));
    // 60 s: the rate's floor still rules.
    let p = 60.0;
    let a = 0.04 * p / (2.0 * std::f64::consts::PI * 86400.0) / 2.0;
    assert!(!timing_line_shows(&sine(a), p, 2.0 * a));
    let a = 0.06 * p / (2.0 * std::f64::consts::PI * 86400.0) / 2.0;
    assert!(timing_line_shows(&sine(a), p, 2.0 * a));
}

/// The cut between a line sized in ms and one in s/d is at exactly 30 s,
/// one rule for the shown unit and the floor (#2394).
#[test]
fn a_line_is_sized_in_ms_below_exactly_30_s() {
    use crate::longrun::{sized_in_ms, TIMING_UNIT_BELOW_S};
    assert_eq!(TIMING_UNIT_BELOW_S, 30.0);
    assert!(sized_in_ms(29.999));
    assert!(!sized_in_ms(30.0));
    // At 30 s the rate floor rules, not the ms one: 0.001 ms on 30 s is
    // 0.009 s/d, under 0.05.
    let a = 0.001e-3 / 2.0;
    let shape: Vec<f64> = (0..64)
        .map(|i| a * (std::f64::consts::TAU * i as f64 / 64.0).sin())
        .collect();
    assert!(timing_line_shows(&shape, 29.999, 2.0 * a));
    assert!(!timing_line_shows(&shape, 30.0, 2.0 * a));
}

/// A short line exactly at the floor is named; a hair under it is not.
#[test]
fn a_short_line_at_the_floor_is_named() {
    let at = MIN_TIMING_SWING_MS / 1000.0;
    assert!(timing_line_shows(&[0.0, at], 5.0, at));
    assert!(!timing_line_shows(&[0.0, at], 5.0, at * (1.0 - 1e-9)));
}

/// A timing grid of `f` (seconds of timing at t) with faint white noise.
fn timing_take(f: impl Fn(f64) -> f64) -> Grid {
    let mut z = Rng::new(41);
    let (step, n) = (0.5, 3600);
    Grid {
        t0: 0.0,
        step,
        y: (0..n)
            .map(|i| f(i as f64 * step) + 1e-9 * z.normal())
            .collect(),
    }
}

/// Through the search: a 20 s timing line of 0.001 ms, a rate swing of
/// only 0.027 s/d, is named (the rate floor held it back); a 4 s square
/// line, fitted at 0.00046 ms, whose steep edges swing the rate 0.056 s/d,
/// is not: the rate floor named it, and it read "0.000 ms" (#2394).
#[test]
fn the_search_gates_a_short_line_on_its_ms_swing() {
    let cfg = LongConfig::default();
    let named = |g: &Grid| -> Vec<f64> {
        analyse_timing(g, &cfg)
            .components
            .iter()
            .map(|c| c.period_s)
            .collect()
    };
    let small = timing_take(|t| 0.5e-6 * (std::f64::consts::TAU * t / 20.0).sin());
    let found = named(&small);
    assert!(
        found.iter().any(|p| (p - 20.0).abs() < 0.5),
        "20 s at 0.001 ms not named: {found:?}"
    );
    let square = |t: f64| if t % 4.0 < 2.0 { 0.18e-6 } else { -0.18e-6 };
    let r = analyse_timing(&timing_take(square), &cfg);
    assert!(
        r.components.iter().all(|c| (c.period_s - 4.0).abs() > 0.2),
        "4 s under 0.0005 ms named: {:?}",
        r.components
            .iter()
            .map(|c| (c.period_s, c.peak_to_peak, rate_swing(&c.shape, c.period_s)))
            .collect::<Vec<_>>()
    );
}

/// A timing line named at a size its unit can show, and found under that
/// once the slow change is read with it out, goes from the names; the rest
/// stay. With none left the readings are as they were found.
#[test]
fn a_timing_line_too_small_once_sized_again_is_not_named() {
    // 1 ms every 120 s, and 0.0002 ms every 12 s where 0.0005 ms shows.
    let (big, small) = (sine(120.0), sine(12.0));
    let found = |p: f64| {
        let size = 1e-3;
        let shape = (0..24).map(|i| size / 2.0 * sine(24.0)(i as f64));
        let c = Component {
            peak_to_peak: size,
            shape: shape.collect(),
            ..component_at(p, 1.0, &[])
        };
        let sines = CycleSines {
            period_s: p,
            periods: vec![p],
            own: 1,
        };
        (c, sines)
    };
    let how = SlowChange {
        window_s: DETREND_S,
        slow: Slow::Sloped,
        starts: &[],
    };
    let left = |periods: &[f64], half: f64| {
        let g = series(2400, 0.5, |t| half * big(t) + 1e-7 * small(t), 0.0, 1);
        let (mut named, sines): (Vec<_>, Vec<_>) = periods.iter().map(|&p| found(p)).unzip();
        let read = size_again(&mut named, &sines, &g, g.clone(), how);
        let named: Vec<f64> = named.iter().map(|c| c.period_s).collect();
        (named, read.y == g.y)
    };
    assert_eq!(left(&[120.0, 12.0], 5e-4), (vec![120.0], false));
    assert_eq!(left(&[12.0], 0.0), (vec![], true));
}
