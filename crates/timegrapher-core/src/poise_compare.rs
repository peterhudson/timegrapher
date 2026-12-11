//! Two tests of one watch at two amplitudes, fully wound and let down: is
//! their position error one heavy spot on the balance (#2672; the math
//! ruling is the math standards guide's Two-amplitude poise entry)?
//!
//! A heavy spot moves the rate by U·f(θ)·cos(α − ψ), f(θ) = 2·J1(θ)/θ
//! ([`poise::amplitude_factor`]), so its share of the once-round wave
//! follows the balance's amplitude θ, and turns over at 219.5°. A part
//! that does not follow it (the hairspring off centre or not breathing
//! true, the regulator pins, the amplitude itself changing round the dial)
//! stays the same at both. Two fits are made over both tests' upright
//! positions together, each with one mean per test, as isochronism moves
//! the level between them:
//!
//! - **joint:** r_i = m_s + f(k·θ_i)·(a·cos α_i + b·sin α_i), one heavy spot;
//! - **separate:** the same plus c·cos α_i + d·sin α_i, a once-round part
//!   that does not follow the amplitude.
//!
//! k scales every amplitude alike, the lift angle's error: it is profiled
//! over 1 ± [`poise::NULL_BAND_SHARE`], each fit taking its own least χ².
//! The tests disagree when the joint fit's χ² exceeds the separate fit's
//! by more than [`agree_chi2`] on 2 degrees of freedom. Before that, four
//! checks say when the comparison can't tell ([`CantTell`]). The causes
//! are listed, never named: two wind states can't tell the hairspring
//! from the pins.

use crate::figure_text::{base_digits, fixed_text};
use crate::poise::{self, Caveat, Matrix, Point, Slope, Term, CLEAR_SE, MIN_SHOWN};
use crate::poise_test::Wind;
use crate::reading_text::wind_state_words;
use serde::Serialize;

/// The lift scales the two fits are profiled over: this many evenly
/// spaced from 1 − [`poise::NULL_BAND_SHARE`] to 1 + it (Norm on #2672:
/// at least 33).
pub const LIFT_STEPS: usize = 33;

/// The share a normal falls outside ±[`CLEAR_SE`]: 4.55%, the one
/// confidence every check of the comparison is held to.
pub(crate) fn clear_tail() -> f64 {
    2.0 * (1.0 - crate::confidence::normal_cdf(CLEAR_SE))
}

/// The χ² on 2 degrees of freedom past which one heavy spot does not
/// explain both tests: its upper [`CLEAR_SE`] quantile, −2·ln of the
/// share outside 2 SE, 6.18. Derived, not chosen (Norm on #2672).
pub fn agree_chi2() -> f64 {
    -2.0 * clear_tail().ln()
}

/// One test's upright positions and the state of wind it was taken at.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// Hours after full wind, as the session report's states name them.
    pub wind_h: Option<f64>,
    /// The Wind the app's take mark gives, full wind or let down (#2672):
    /// the test's name where the hours aren't given.
    pub marked: Option<Wind>,
    pub points: Vec<Point>,
}

impl State {
    /// A test's upright positions among `readings`, at `wind_h`: each
    /// reading [`poise::point`] takes.
    pub fn of<'a>(
        readings: impl IntoIterator<Item = &'a crate::session::Reading>,
        wind_h: Option<f64>,
    ) -> State {
        State {
            wind_h,
            marked: None,
            points: readings
                .into_iter()
                .filter_map(|r| poise::point(r.position, &r.measurement))
                .collect(),
        }
    }
}

/// One side of the comparison, as its words name it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Side {
    pub wind_h: Option<f64>,
    /// The take mark's Wind ([`State::marked`]); left out of the JSON
    /// when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marked: Option<Wind>,
    /// Its distinct upright angles ([`poise::angles`]).
    pub positions: usize,
    /// The mean amplitude over its upright positions, degrees, where any
    /// has one.
    pub amplitude_deg: Option<f64>,
}

/// What a test lacks for the comparison.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lacks {
    /// Fewer than [`MIN_SHOWN`] distinct upright angles, or a gap round
    /// the dial over [`poise::MAX_STOP_GAP_DEG`] ([`poise::covers`]).
    Positions,
    /// A position has no amplitude.
    Amplitude,
    /// A position's rate has no ±.
    RateSe,
    /// Its positions' angles can't fix a wave.
    Fit,
}

/// Why the comparison can't tell, in the order it checks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum CantTell {
    /// A test lacks what a fit needs; that test's wind, as its
    /// [`Side`] gives it.
    NoFit {
        wind_h: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        marked: Option<Wind>,
        lacks: Lacks,
    },
    /// A position in a test is in reach of 219.5°, where f's sign is
    /// uncertain: [`poise::Withheld::NullBand`]'s stop.
    NullBand {
        wind_h: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        marked: Option<Wind>,
        angle_deg: f64,
        amplitude_deg: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        reached_by_se: Option<f64>,
    },
    /// The amplitudes are too alike: a part that does not follow them, as
    /// large as the larger test's measured wave, would not stand clear of
    /// the noise. `sigma_v` is the larger axis of that part's ± at k = 1,
    /// `wave_s_per_day` the larger measured wave, s/d.
    Alike { sigma_v: f64, wave_s_per_day: f64 },
    /// The positions scatter more than their ±: the separate fit's χ² at
    /// its best k, on `dof` degrees of freedom, is past the [`CLEAR_SE`]
    /// quantile.
    Scatter { chi2: f64, dof: usize },
}

/// The comparison's answer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// One heavy spot explains both tests: its size U (s/d at a small
    /// swing) and the hour at the top when it hangs lowest, from the joint
    /// fit at its best k, named only when `named` (its size [`poise::clear`]
    /// of zero), and the bound on any part that does not follow the
    /// amplitude: the largest |V̂(k)| + [`CLEAR_SE`]·SE along V̂(k) over
    /// the lift scales within [`CLEAR_SE`]² of the separate fit's least χ²,
    /// s/d.
    Agree {
        size: Term,
        peak_deg: Term,
        named: bool,
        other_under_s_per_day: f64,
    },
    /// One heavy spot does not explain both. `amplitude_wave`: either
    /// test's amplitude changes once round ([`Caveat::AmplitudeWave`]),
    /// the cause the words lead with; `slope`: the isochronism taken off.
    Disagree {
        amplitude_wave: bool,
        slope: Option<Slope>,
        /// With a slope, whether every amplitude had a ±, so the slope's
        /// share of each rate's ± was carried.
        amplitude_se: bool,
    },
    CantTell {
        #[serde(flatten)]
        why: CantTell,
    },
}

/// The two-test comparison: the two tests, the answer, the fits' χ²
/// difference and the lift scale the joint fit took, where it got that
/// far, and the answer in words ([`Comparison::sentence`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comparison {
    pub full: Side,
    pub low: Side,
    pub outcome: Outcome,
    pub delta_chi2: Option<f64>,
    /// [`agree_chi2`], the bar `delta_chi2` is held to.
    pub agree_chi2: f64,
    pub lift_scale: Option<f64>,
    pub text: String,
}

/// The comparison over a session's readings: of the states of wind whose
/// upright readings give a fit, the one with the highest mean amplitude
/// against the one with the lowest, grouped as [`poise::by_state`] groups
/// them. With fewer than two such states, the first that lacks one says
/// why. None where fewer than two states have an upright reading, or
/// where no state covers the dial as a Dynamic Poise fit needs
/// ([`poise::covers`]): a Positions Test's four upright positions at two states of
/// wind is not a poise test, and gets no comparison. What the session
/// report, the CLI and the MCP give beside `poise[]`.
pub fn compare_states(
    readings: &[crate::session::Reading],
    slope: Option<Slope>,
) -> Option<Comparison> {
    use crate::session::{wind_key, wind_keys};
    let states: Vec<State> = wind_keys(readings)
        .into_iter()
        .map(|k| State {
            wind_h: k.map(|k| k as f64 / 10.0),
            marked: None,
            points: readings
                .iter()
                .filter(|r| wind_key(r.wind_h) == k)
                .filter_map(|r| poise::point(r.position, &r.measurement))
                .collect(),
        })
        .filter(|s| !s.points.is_empty())
        .collect();
    if states.len() < 2 || states.iter().all(|s| !poise::covers(&s.points)) {
        return None;
    }
    let usable: Vec<&State> = states.iter().filter(|s| lacks(s).is_none()).collect();
    if usable.len() < 2 {
        // Which pair is passed matters only for its sides: the first that
        // lacks a fit is the one named.
        let bad = states.iter().position(|s| lacks(s).is_some())?;
        let other = usize::from(bad == 0);
        let (a, b) = (bad.min(other), bad.max(other));
        return Some(compare(&states[a], &states[b], slope));
    }
    // The fullest and the lowest by [`is_fuller`], the app's one rule:
    // of equal amplitudes, the earlier is the fuller (Trevor 165 on
    // #2721).
    let full = usable
        .iter()
        .copied()
        .reduce(|a, b| if is_fuller(a, b) { a } else { b })?;
    let low = usable
        .iter()
        .copied()
        .reduce(|a, b| if is_fuller(a, b) { b } else { a })?;
    Some(compare(full, low, slope))
}

/// The comparison of two tests of one watch, `full` the one at the higher
/// amplitude, taking `slope` off each test's rates about its own mean
/// amplitude where the watch's isochronism is known.
pub fn compare(full: &State, low: &State, slope: Option<Slope>) -> Comparison {
    let mut c = Comparison {
        full: side(full),
        low: side(low),
        outcome: Outcome::CantTell {
            why: CantTell::NoFit {
                wind_h: full.wind_h,
                marked: full.marked,
                lacks: Lacks::Fit,
            },
        },
        delta_chi2: None,
        agree_chi2: agree_chi2(),
        lift_scale: None,
        text: String::new(),
    };
    c.outcome = match judge(full, low, slope) {
        Ok(j) => {
            c.delta_chi2 = Some(j.delta_chi2);
            c.lift_scale = Some(j.lift_scale);
            j.outcome
        }
        Err(why) => Outcome::CantTell { why },
    };
    c.text = c.sentence();
    c
}

/// Two tests of one watch set against each other in the app's Compare
/// With (#2672), in either order: the one at the higher mean amplitude
/// taken as `full`, as [`compare_states`] takes it. With it, whether `a`
/// was that one, so a surface can tell which test is which side.
pub fn compare_pair(a: &State, b: &State, slope: Option<Slope>) -> (Comparison, bool) {
    let a_full = is_fuller(a, b);
    let (full, low) = if a_full { (a, b) } else { (b, a) };
    (compare(full, low, slope), a_full)
}

/// Whether `a` is the fuller of two tests: its mean amplitude over its
/// upright positions the higher, or only `a` has one; at equal amplitudes,
/// or with neither, the fuller-wound by [`wind_rank`], and of two alike
/// `a` (Max 93 on #2721: the session report, CLI, MCP and the app make
/// one choice). A mean that is not finite counts as no amplitude, so the
/// choice is the same in either order (Norm 102, #2747).
pub fn is_fuller(a: &State, b: &State) -> bool {
    let amplitude = |s: &State| side(s).amplitude_deg.filter(|x| x.is_finite());
    match (amplitude(a), amplitude(b)) {
        (Some(x), Some(y)) if x != y => x > y,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        _ => wind_rank(a) <= wind_rank(b),
    }
}

/// How far a test is from full wind, for a tie: its hours since full wind
/// where given, a Full Wind mark as none, then wind not given, then let
/// down. Lower is fuller.
fn wind_rank(s: &State) -> (u8, f64) {
    match (s.wind_h, s.marked) {
        (Some(h), _) => (0, h),
        (None, Some(Wind::FullWind)) => (0, 0.0),
        (None, None) => (1, 0.0),
        (None, Some(Wind::LetDown)) => (2, 0.0),
    }
}

pub(crate) fn side(s: &State) -> Side {
    let amps: Vec<f64> = s.points.iter().filter_map(|p| p.amplitude_deg).collect();
    Side {
        wind_h: s.wind_h,
        marked: s.marked,
        positions: poise::angles(&s.points),
        amplitude_deg: (!amps.is_empty()).then(|| poise::mean_amplitude(&amps)),
    }
}

/// What `s` lacks for a fit (check 1), or None.
pub(crate) fn lacks(s: &State) -> Option<Lacks> {
    let ok = |v: Option<f64>| v.is_some_and(f64::is_finite);
    if !poise::covers(&s.points) {
        Some(Lacks::Positions)
    } else if !s.points.iter().all(|p| ok(p.amplitude_deg)) {
        Some(Lacks::Amplitude)
    } else if !s
        .points
        .iter()
        .all(|p| ok(p.rate_se) && p.rate_se > Some(0.0))
    {
        Some(Lacks::RateSe)
    } else if !s
        .points
        .iter()
        .all(|p| p.angle_deg.is_finite() && p.rate_s_per_day.is_finite())
    {
        Some(Lacks::Fit)
    } else {
        None
    }
}

struct Judged {
    outcome: Outcome,
    delta_chi2: f64,
    lift_scale: f64,
}

/// Both tests' positions in one fit's terms: each position's test (0 the
/// fuller), the point itself, its angle and amplitude, its rate with any
/// slope taken off and its ±, and its lever (amplitude less its own
/// test's mean, [`poise::slope_off`]).
struct Data {
    test: Vec<usize>,
    pts: Vec<Point>,
    alpha: Vec<f64>,
    amp: Vec<f64>,
    rate: Vec<f64>,
    se: Vec<f64>,
    lever: Vec<f64>,
}

/// Checks 1 to 4 in order, then the verdict.
fn judge(full: &State, low: &State, slope: Option<Slope>) -> Result<Judged, CantTell> {
    for s in [full, low] {
        if let Some(lacks) = lacks(s) {
            return Err(CantTell::NoFit {
                wind_h: s.wind_h,
                marked: s.marked,
                lacks,
            });
        }
    }
    let mut own = Vec::new();
    for s in [full, low] {
        let amps: Vec<f64> = s.points.iter().filter_map(|p| p.amplitude_deg).collect();
        if let Some(poise::Withheld::NullBand {
            angle_deg,
            amplitude_deg,
            reached_by_se,
        }) = poise::null_band_stop(&s.points, &amps)
        {
            return Err(CantTell::NullBand {
                wind_h: s.wind_h,
                marked: s.marked,
                angle_deg,
                amplitude_deg,
                reached_by_se,
            });
        }
        let fit = poise::fit(&s.points, slope).ok_or(CantTell::NoFit {
            wind_h: s.wind_h,
            marked: s.marked,
            lacks: Lacks::Fit,
        })?;
        own.push(fit);
    }
    let d = data(full, low, slope);
    let ses = widened(&d, slope);
    let fail = CantTell::NoFit {
        wind_h: full.wind_h,
        marked: full.marked,
        lacks: Lacks::Fit,
    };
    // Check 3, on the positions, amplitudes and ±s alone: a part as large
    // as the larger measured wave must be able to stand clear.
    let at_one = fit_at(&d, &ses, 1.0, true, slope).ok_or(fail)?;
    let sigma_v = largest_axis(&at_one.cov, 4);
    let wave = own.iter().map(|f| f.wave.size.value).fold(0.0, f64::max);
    if CLEAR_SE * sigma_v >= wave {
        return Err(CantTell::Alike {
            sigma_v,
            wave_s_per_day: wave,
        });
    }
    let joint = best(profile(&d, &ses, false, slope)).ok_or(fail)?;
    let separates = profile(&d, &ses, true, slope);
    let separate = best(separates.clone()).ok_or(fail)?;
    let dof = d.rate.len() - 6;
    if crate::steadiness::chi2_tail(separate.chi2, dof) < clear_tail() {
        return Err(CantTell::Scatter {
            chi2: separate.chi2,
            dof,
        });
    }
    let delta_chi2 = (joint.chi2 - separate.chi2).max(0.0);
    let outcome = if delta_chi2 > agree_chi2() {
        let wave = |f: &poise::PoiseFit| {
            f.caveats
                .iter()
                .any(|c| matches!(c, Caveat::AmplitudeWave { .. }))
        };
        Outcome::Disagree {
            amplitude_wave: own.iter().any(wave),
            slope,
            amplitude_se: d.pts.iter().all(|p| p.amplitude_se.is_some()),
        }
    } else {
        agree(&with_lift(&d, &ses, &joint, slope).ok_or(fail)?, &separates)
    };
    Ok(Judged {
        outcome,
        delta_chi2,
        lift_scale: joint.k,
    })
}

/// The joint fit at its best k with k's own uncertainty in its
/// covariance: the 4-column fit's figures, and the covariance of the
/// model linearised in k too (one more column, θ_i·f′(k·θ_i)·(â·cos α_i +
/// b̂·sin α_i)), so the heavy spot's ± carries the lift it rests on: the
/// delta method over the profiled k (Norm 78 on #2675). With k profiled
/// and not carried, the size's ± held the truth in 78–84% of seeded tests;
/// carried, in 96.0% at 8 positions and 97.3% at 5 (Norm 78's 7,500 tests
/// each), the 5-position ± about 8% wider than nominal: the price of a
/// lift known only within ±8%.
fn with_lift(d: &Data, ses: &[f64], joint: &Fitted, slope: Option<Slope>) -> Option<Fitted> {
    let (a, b) = (joint.beta[2], joint.beta[3]);
    let rows: Vec<Vec<f64>> = (0..d.rate.len())
        .map(|i| {
            let mut r = row(d, i, joint.k, false);
            let wave = a * d.alpha[i].cos() + b * d.alpha[i].sin();
            r.push(d.amp[i] * poise::amplitude_factor_slope(joint.k * d.amp[i]) * wave);
            r
        })
        .collect();
    let (_, cov) = poise::wls(&rows, &d.rate, Some(ses))?;
    let mut cov = cov?;
    if let Some(s) = slope {
        poise::add_common(&rows, Some(ses), &mut cov, &d.lever, s.se)?;
    }
    Some(Fitted {
        k: joint.k,
        beta: joint.beta.clone(),
        cov,
        chi2: joint.chi2,
    })
}

/// The agreeing answer: the joint fit's heavy spot, and the bound on the
/// amplitude-independent part, the largest |V̂(k)| + [`CLEAR_SE`]·SE(k)
/// over the separate fits whose χ² is within [`CLEAR_SE`]² of the least,
/// the 2 SE set for k on 1 degree of freedom. Along the heavy spot's line
/// a part V trades against k, so the best k's bound alone overstates
/// (Norm 78 on #2675: at V 1.5 s/d along U it held the truth in 71%).
fn agree(joint: &Fitted, separates: &[Fitted]) -> Outcome {
    let pair = |f: &Fitted, at: usize| {
        let c = &f.cov;
        let cov = [
            [c[at][at], c[at][at + 1]],
            [c[at + 1][at], c[at + 1][at + 1]],
        ];
        poise::turn_of(f.beta[at], f.beta[at + 1], Some(cov))
    };
    let (size, peak_deg) = pair(joint, 2);
    let least = separates
        .iter()
        .map(|f| f.chi2)
        .fold(f64::INFINITY, f64::min);
    let other_under_s_per_day = separates
        .iter()
        .filter(|f| f.chi2 - least <= CLEAR_SE * CLEAR_SE)
        .map(|f| {
            let (v, _) = pair(f, 4);
            v.value + CLEAR_SE * v.se.unwrap_or(0.0)
        })
        .fold(0.0, f64::max);
    Outcome::Agree {
        named: poise::clear(&size),
        size,
        peak_deg,
        other_under_s_per_day,
    }
}

fn data(full: &State, low: &State, slope: Option<Slope>) -> Data {
    let mut d = Data {
        test: Vec::new(),
        pts: Vec::new(),
        alpha: Vec::new(),
        amp: Vec::new(),
        rate: Vec::new(),
        se: Vec::new(),
        lever: Vec::new(),
    };
    for (t, s) in [full, low].into_iter().enumerate() {
        let amps: Vec<f64> = s.points.iter().filter_map(|p| p.amplitude_deg).collect();
        let mut rates: Vec<f64> = s.points.iter().map(|p| p.rate_s_per_day).collect();
        d.lever.extend(poise::slope_off(&amps, &mut rates, slope));
        d.rate.extend(rates);
        d.test.extend(std::iter::repeat_n(t, s.points.len()));
        d.pts.extend(&s.points);
        d.alpha
            .extend(s.points.iter().map(|p| p.angle_deg.to_radians()));
        d.amp.extend(amps);
        d.se.extend(s.points.iter().map(|p| p.rate_se.unwrap_or(f64::NAN)));
    }
    d
}

/// Each rate's ±, widened as [`poise`]'s heavy-spot fit widens it, by its
/// own two rules: with a slope, by s·SE_θ ([`poise::slope_carried`]); then
/// by the amplitude's noise carried through f ([`poise::factor_widened`]),
/// from the joint fit at k = 1. Where an amplitude has no ±, the ±s as
/// far as they go.
fn widened(d: &Data, slope: Option<Slope>) -> Vec<f64> {
    let carried = slope
        .and_then(|s| poise::slope_carried(&d.pts, &d.se, s))
        .unwrap_or_else(|| d.se.clone());
    let Some(first) = fit_at(d, &carried, 1.0, false, slope) else {
        return carried;
    };
    let (a, b) = (first.beta[2], first.beta[3]);
    poise::factor_widened(&d.pts, &d.amp, &carried, |p| {
        let t = p.angle_deg.to_radians();
        (1.0, a * t.cos() + b * t.sin())
    })
    .unwrap_or(carried)
}

#[derive(Clone)]
struct Fitted {
    k: f64,
    beta: Vec<f64>,
    cov: Matrix,
    chi2: f64,
}

/// The joint fit (4 columns) or the separate one (6) at lift scale `k`,
/// by [`poise`]'s one solve, with a slope's common error in the
/// covariance.
fn fit_at(d: &Data, ses: &[f64], k: f64, separate: bool, slope: Option<Slope>) -> Option<Fitted> {
    let rows: Vec<Vec<f64>> = (0..d.rate.len()).map(|i| row(d, i, k, separate)).collect();
    let (beta, cov) = poise::wls(&rows, &d.rate, Some(ses))?;
    let mut cov = cov?;
    if let Some(s) = slope {
        poise::add_common(&rows, Some(ses), &mut cov, &d.lever, s.se)?;
    }
    let chi2 = poise::chi2(&rows, &d.rate, &beta, ses);
    Some(Fitted { k, beta, cov, chi2 })
}

/// Position `i`'s row: one mean per test, the heavy spot's pair at lift
/// scale `k`, and with `separate` the amplitude-independent pair.
fn row(d: &Data, i: usize, k: f64, separate: bool) -> Vec<f64> {
    let f = poise::amplitude_factor(k * d.amp[i]);
    let (c, s) = (d.alpha[i].cos(), d.alpha[i].sin());
    let test = |t: usize| f64::from(u8::from(d.test[i] == t));
    let mut r = vec![test(0), test(1), f * c, f * s];
    if separate {
        r.extend([c, s]);
    }
    r
}

/// The fits at each lift scale, [`LIFT_STEPS`] over 1 ±
/// [`poise::NULL_BAND_SHARE`].
fn profile(d: &Data, ses: &[f64], separate: bool, slope: Option<Slope>) -> Vec<Fitted> {
    lift_scales()
        .filter_map(|k| fit_at(d, ses, k, separate, slope))
        .collect()
}

/// The lift scales a two-test fit is profiled over: [`LIFT_STEPS`] evenly
/// spaced over 1 ± [`poise::NULL_BAND_SHARE`], here and in the trial
/// correction ([`crate::poise_correction`]).
pub(crate) fn lift_scales() -> impl Iterator<Item = f64> {
    let share = poise::NULL_BAND_SHARE;
    (0..LIFT_STEPS).map(move |i| 1.0 - share + 2.0 * share * i as f64 / (LIFT_STEPS - 1) as f64)
}

/// Of `fits`, the one whose χ² is least.
fn best(fits: Vec<Fitted>) -> Option<Fitted> {
    fits.into_iter().min_by(|x, y| x.chi2.total_cmp(&y.chi2))
}

/// The larger axis, as a ±, of the 2 × 2 block of `cov` at `at`.
fn largest_axis(cov: &Matrix, at: usize) -> f64 {
    let (a, b, d) = (cov[at][at], cov[at][at + 1], cov[at + 1][at + 1]);
    let half = (a - d) / 2.0;
    ((a + d) / 2.0 + half.hypot(b)).max(0.0).sqrt()
}

impl Comparison {
    /// The comparison in words: the two tests, then the answer, then, for
    /// an answer, that the app can't check nothing was adjusted between
    /// them (Norm on #2672).
    pub fn sentence(&self) -> String {
        let name = |s: &Side| match s.amplitude_deg {
            Some(a) => format!(
                "{} at {}°",
                wind_name(s.wind_h, s.marked),
                fixed_text(a, base_digits::AMPLITUDE)
            ),
            None => wind_name(s.wind_h, s.marked),
        };
        let mut s = crate::reading_text::capitalised(&format!(
            "{} against {}. ",
            name(&self.full),
            name(&self.low)
        ));
        s.push_str(&self.outcome_text());
        if !matches!(self.outcome, Outcome::CantTell { .. }) {
            s.push_str(
                " Compares two tests of the same watch, with nothing adjusted between them.",
            );
        }
        s
    }

    /// The answer as the facts box gives it, two rows of a name and a
    /// value (#2672, Hugh 79 on #2721): the heavy spot's place where one
    /// heavy spot explains both tests and is named, else "Not stated";
    /// then the comparison's answer, short. The whole answer is
    /// [`Comparison::text`].
    pub fn heavy_rows(&self) -> [(String, String); 2] {
        let place = match self.outcome {
            Outcome::Agree {
                peak_deg,
                named: true,
                ..
            } => {
                let (hour, deg) = poise::spot_at(&peak_deg);
                format!("{hour} at the top, {deg}°")
            }
            _ => "Not stated".to_string(),
        };
        let answer = match self.outcome {
            Outcome::Agree { .. } => "one heavy spot fits both waves".to_string(),
            Outcome::Disagree { .. } => "one heavy spot does not fit both waves".to_string(),
            Outcome::CantTell { why } => format!(
                "can't compare: {}",
                cant_tell_short(why, &self.full, &self.low)
            ),
        };
        [
            ("Heavy spot".into(), place),
            (TWO_AMPLITUDES.into(), answer),
        ]
    }

    fn outcome_text(&self) -> String {
        match self.outcome {
            Outcome::Agree {
                size: _,
                peak_deg,
                named,
                other_under_s_per_day,
            } => {
                let spot = if named {
                    let (hour, deg) = poise::spot_at(&peak_deg);
                    format!("Heavy spot hangs lowest with {hour} at the top ({deg}°).")
                } else {
                    "Heavy spot not stated: its wave is not clear of the noise.".into()
                };
                format!(
                    "One heavy spot on the balance explains both tests. {spot} Any part that \
                     does not follow the balance's amplitude is under {} s/d. This is \
                     consistent with the balance; it is not proof.",
                    fixed_text(other_under_s_per_day, base_digits::RATE)
                )
            }
            Outcome::Disagree {
                amplitude_wave,
                slope,
                amplitude_se,
            } => disagree_text(amplitude_wave, slope, amplitude_se),
            Outcome::CantTell { why } => cant_tell_text(why, &self.full, &self.low),
        }
    }
}

fn disagree_text(amplitude_wave: bool, slope: Option<Slope>, amplitude_se: bool) -> String {
    let wave = "the amplitude changing round the dial";
    let spring = "the hairspring (off centre, or not breathing true)";
    let pins = "the regulator pins (play, or the spring bearing on one pin)";
    let causes = if amplitude_wave {
        format!("{wave}, {spring}, or {pins}")
    } else {
        format!("{spring}, {pins}, or {wave}")
    };
    let mut s = format!(
        "One heavy spot does not explain both tests. Part of the position error doesn't follow \
         the balance's amplitude. Possible causes are {causes}."
    );
    if let Some(slope) = slope {
        s.push(' ');
        s.push_str(&poise::caveat_text(&Caveat::IsochronismRemoved {
            slope,
            amplitude_se,
        }));
    }
    s
}

/// The facts box's row name for the comparison's answer.
pub const TWO_AMPLITUDES: &str = "Two Amplitudes";

/// Why the comparison can't tell, in a few words after "can't compare: ".
fn cant_tell_short(why: CantTell, full: &Side, low: &Side) -> String {
    match why {
        CantTell::NoFit {
            wind_h,
            marked,
            lacks,
        } => match lacks {
            Lacks::Positions if gapped(positions_of(wind_h, marked, full, low)) => {
                format!("a test has a gap over {}° round the dial", gap_limit())
            }
            Lacks::Positions => format!("a test has under {MIN_SHOWN} upright positions"),
            Lacks::Amplitude => "a position has no amplitude".into(),
            Lacks::RateSe => "a position's rate has no ±".into(),
            Lacks::Fit => "a test's positions can't fix a wave".into(),
        },
        CantTell::NullBand { .. } => format!(
            "a position is near {}°",
            fixed_text(poise::NULL_AMPLITUDE_DEG, 1)
        ),
        CantTell::Alike { .. } => "the amplitudes are too alike to compare".into(),
        CantTell::Scatter { .. } => "the positions scatter more than their ± allow".into(),
    }
}

/// The distinct upright angles of the test of `wind_h` and `marked`,
/// of `full` and `low`; 0 for neither.
fn positions_of(wind_h: Option<f64>, marked: Option<Wind>, full: &Side, low: &Side) -> usize {
    [full, low]
        .iter()
        .find(|s| (s.wind_h, s.marked) == (wind_h, marked))
        .map_or(0, |s| s.positions)
}

/// Whether a test that lacks [`Lacks::Positions`] with `positions`
/// distinct angles lacks them for a gap round the dial: it has the
/// count, so the gap failed (Hugh 171 on #3062; [`poise::covers`]).
pub(crate) fn gapped(positions: usize) -> bool {
    positions >= MIN_SHOWN
}

/// [`poise::MAX_STOP_GAP_DEG`] as the words write it, "180".
pub(crate) fn gap_limit() -> String {
    fixed_text(poise::MAX_STOP_GAP_DEG, 0)
}

/// The positions in a test under which the scatter words ask for an
/// eight-stop test: [`crate::session::Position::UPRIGHT`]'s count.
pub const SCATTER_HINT_UNDER: usize = crate::session::Position::UPRIGHT.len();

/// The scatter words' last sentence, " Eight positions in each test can
/// show why.", only while a test of `positions` has fewer than
/// [`SCATTER_HINT_UNDER`]: a 12 or 16 stop test already has more (Hugh
/// 171 on #3062, (e)).
pub(crate) fn scatter_hint(positions: &[usize]) -> &'static str {
    if positions.iter().any(|&n| n < SCATTER_HINT_UNDER) {
        " Eight positions in each test can show why."
    } else {
        ""
    }
}

fn cant_tell_text(why: CantTell, full: &Side, low: &Side) -> String {
    let lead = "Can't compare the tests";
    match why {
        CantTell::NoFit {
            wind_h,
            marked,
            lacks,
        } => {
            let test = test_name(wind_h, marked);
            match lacks {
                Lacks::Positions => {
                    let n = positions_of(wind_h, marked, full, low);
                    if gapped(n) {
                        format!(
                            "{lead}: {test} has a gap over {g}° round the dial, and a \
                             comparison needs every gap {g}° or less.",
                            g = gap_limit()
                        )
                    } else {
                        format!(
                            "{lead}: {test} has {n} upright positions, and a comparison needs \
                             {MIN_SHOWN}."
                        )
                    }
                }
                Lacks::Amplitude => format!("{lead}: in {test} a position has no amplitude."),
                Lacks::RateSe => format!("{lead}: in {test} a position's rate has no ±."),
                Lacks::Fit => format!("{lead}: in {test}, the positions can't fix a wave."),
            }
        }
        CantTell::NullBand {
            wind_h,
            marked,
            angle_deg,
            amplitude_deg,
            reached_by_se,
        } => {
            let band = null_band_clause(angle_deg, amplitude_deg, reached_by_se);
            format!("{lead}: in {}, {band}", test_name(wind_h, marked))
        }
        CantTell::Alike { .. } => format!(
            "{lead}: their amplitudes are too alike to tell a part that follows the balance's \
             amplitude from one that does not. Let the watch run down further, or wind it \
             fully, and test again."
        ),
        CantTell::Scatter { .. } => format!(
            "{lead}: the positions scatter more than their ± allow, so one heavy spot can't be \
             tested.{}",
            scatter_hint(&[full.positions, low.positions])
        ),
    }
}

/// [`poise::null_band_line`] as a clause after a colon: lower case, and
/// without its closing "Heavy spot not stated.", for the words of a
/// two-test reading that names the test it is in.
pub(crate) fn null_band_clause(
    angle_deg: f64,
    amplitude_deg: f64,
    reached_by_se: Option<f64>,
) -> String {
    let band = poise::null_band_line(angle_deg, amplitude_deg, reached_by_se);
    let band = band.trim_end_matches(" Heavy spot not stated.");
    let mut first = band.chars();
    first
        .next()
        .map(|c| c.to_lowercase().chain(first).collect())
        .unwrap_or_default()
}

/// A test's wind as the words name it, by the best fact there is (Hugh 79
/// on #2721): the hours since full wind where given, "full wind", "24 h
/// after winding"; else "let down" where it was run let down; else "wind
/// not given".
fn wind_name(wind_h: Option<f64>, marked: Option<Wind>) -> String {
    match (wind_h, marked) {
        (None, Some(Wind::LetDown)) => LET_DOWN.to_string(),
        (None, Some(Wind::FullWind)) => wind_state_words(Some(0.0)),
        _ => wind_state_words(wind_h),
    }
}

/// A test let down, its hours since full wind not given.
const LET_DOWN: &str = "let down";

/// A test as the words name it: "the test at full wind", "the test 24 h
/// after winding", "the test let down", "the test with wind not given".
fn test_name(wind_h: Option<f64>, marked: Option<Wind>) -> String {
    let words = wind_name(wind_h, marked);
    match (wind_h, marked) {
        (None, Some(Wind::LetDown)) => format!("the test {words}"),
        (None, Some(Wind::FullWind)) => format!("the test at {words}"),
        (None, None) => format!("the test with {words}"),
        _ if words.ends_with("after winding") => format!("the test {words}"),
        _ => format!("the test at {words}"),
    }
}

#[cfg(test)]
#[path = "poise_compare_tests.rs"]
mod tests;
