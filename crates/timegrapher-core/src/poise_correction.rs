//! How much more to correct the heavy spot, from one trial correction and
//! a re-test (#2672; the math ruling is Norm 79's on that issue).
//!
//! Each test's heavy spot is the complex number u = a + i·b of
//! [`poise::fit`]'s heavy-spot model, r_i = m + f(k·θ_i)·(a·cos α_i +
//! b·sin α_i). Moments of mass add, so one change at one place on the rim
//! moves u by a fixed vector whatever u was: with u₀ before the trial and
//! u₁ after it, H = u₁ − u₀ is what one trial does, and c = −u₁ / H is the
//! correction still needed, in trials: |c| of them, at arg c round from
//! the trial's own place, of the same kind (removal stays removal). A
//! later test n, after more of the same and nothing else, gives
//! c_n = −u_n / H from the same H.
//!
//! H is fitted free in size and angle; only linearity is assumed. Each
//! test has its own mean and its own (a, b), the lift scale k is common,
//! profiled over [`poise_compare::LIFT_STEPS`] steps of 1 ±
//! [`poise::NULL_BAND_SHARE`], and each test is fitted by [`poise::wls`]
//! with its ±s widened by the heavy-spot fit's own rules
//! ([`poise::heavy_input`]).
//!
//! c is a ratio, so its range is by test inversion, not the delta method:
//! g(c) = u_L + c·H is linear in the data, and the range is every c whose
//! gᵀ·cov(g)⁻¹·g is within [`poise_compare::agree_chi2`] (6.18), over
//! every k whose χ² is within [`CLEAR_SE`]² of the least. The range at a
//! k is bounded exactly when the trial is seen there, Hᵀ·cov(H)⁻¹·H past
//! the same 6.18, so one number decides both: unseen at any k in that
//! window, no range is given. A slope's error is common to every test, so
//! cov(g) = A·Σ·Aᵀ over the tests' joint covariance, cross blocks
//! included. Tests at two states of wind give no share.

use crate::figure_text::fixed_text;
use crate::poise::{self, Point, Slope, CLEAR_SE, MIN_SHOWN};
use crate::poise_compare::{self, agree_chi2, Lacks, Side, State};
use serde::Serialize;

/// The directions, evenly spaced round the point share, along which the
/// range's edge is found. Its least and greatest share and widest angle
/// are smooth extremes of that edge, so a step of 3° misses them by about
/// 0.14% of their size.
pub const RAYS: usize = 120;

/// The balance the trial was made on, and so how the share is put back
/// onto it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "balance", rename_all = "snake_case")]
pub enum Balance {
    /// No screws: the trial took material off the rim, which can't be
    /// undone.
    Rim,
    /// A screwed balance: the trial was a turn, or a washer, at one screw.
    /// `places_deg` are the screws' places, as [`Trial::place_deg`] names
    /// places; `adds` is whether the trial added weight at its screw
    /// (turned out, or a washer put under it) rather than took it off.
    Screws { places_deg: Vec<f64>, adds: bool },
    /// Nuts moved along their radius (Rolex Microstella): the same math
    /// as screws, the words carrying the nuts' caveats (Norm 92 on #2704,
    /// R2 to R4). `adds` is whether the trial moved its nut out.
    Nuts { places_deg: Vec<f64>, adds: bool },
    /// Off-centre weights turned on their posts (Patek Philippe Gyromax):
    /// the trial a half turn of one weight, so H is radial; the share is
    /// split onto the weights as on screws, but each is given its level
    /// only, never an amount in trials (R5, R6). `adds` is whether the
    /// trial turned its weight's mass out (slot turned in).
    TurningWeights { places_deg: Vec<f64>, adds: bool },
}

/// What a balance's parts are called, one and more than one: the one
/// place for these words.
pub(crate) const SCREWS: (&str, &str) = ("screw", "screws");
pub(crate) const NUTS: (&str, &str) = ("nut", "nuts");
pub(crate) const WEIGHTS: (&str, &str) = ("weight", "weights");

impl Balance {
    /// The places a share is split onto: none on a rim.
    fn places(&self) -> Option<&[f64]> {
        match self {
            Balance::Rim => None,
            Balance::Screws { places_deg, .. }
            | Balance::Nuts { places_deg, .. }
            | Balance::TurningWeights { places_deg, .. } => Some(places_deg),
        }
    }

    /// Whether the trial added weight at its place.
    fn adds(&self) -> bool {
        match self {
            Balance::Rim => false,
            Balance::Screws { adds, .. }
            | Balance::Nuts { adds, .. }
            | Balance::TurningWeights { adds, .. } => *adds,
        }
    }

    /// What one of the parts the share is split onto is called, and more
    /// than one.
    fn part(&self) -> (&'static str, &'static str) {
        match self {
            Balance::Rim => ("", ""),
            Balance::Screws { .. } => SCREWS,
            Balance::Nuts { .. } => NUTS,
            Balance::TurningWeights { .. } => WEIGHTS,
        }
    }
}

/// The trial correction: where it was made and on what balance.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trial {
    /// Its place on the rim as a heavy spot's place is named: the hour at
    /// the top when that place hangs lowest, degrees clockwise from 12H
    /// seen from the dial ([`poise::hour_code`]).
    pub place_deg: f64,
    pub balance: Balance,
}

impl Trial {
    /// Whether the trial took weight off at its place: then it moves u
    /// away from that place, and a trial that adds moves u towards it.
    fn removes(&self) -> bool {
        !self.balance.adds()
    }
}

/// Which of the tests a reason names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    Before,
    After,
    Later,
}

/// Why no share is given, checks 1 to 3 of the ruling, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum NoShare {
    /// A test lacks what a fit needs.
    NoFit { test: Test, lacks: Lacks },
    /// A position in a test is in reach of 219.5° ([`poise::null_band_stop`]).
    NullBand {
        test: Test,
        angle_deg: f64,
        amplitude_deg: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        reached_by_se: Option<f64>,
    },
    /// The positions scatter more than their ±: χ² at the best k past its
    /// [`CLEAR_SE`] quantile on `dof` degrees of freedom.
    Scatter { chi2: f64, dof: usize },
    /// The tests fall in different states of wind, as the session report
    /// groups them ([`poise::by_state`]): the share would rest on the lift
    /// and on any part that doesn't follow the balance's amplitude (Norm
    /// 79's amendment on #2672).
    WindStates,
}

/// A share of the trial still needed, and where.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Share {
    /// |ĉ| at the best k, trials.
    pub point: f64,
    /// The range's least and greatest |c|, trials, before rounding.
    pub low: f64,
    pub high: f64,
    /// arg ĉ: how far round from the trial's place, degrees −180 to 180,
    /// clockwise seen from the dial.
    pub offset_deg: f64,
    /// The trial's place plus `offset_deg`, 0 to 360, named as the trial's
    /// place is.
    pub place_deg: f64,
    /// The range's widest angle from ĉ, degrees (the place's ±); 180 where
    /// the range holds no correction at all.
    pub within_deg: f64,
    /// The place as drawn on the balance seen from the back
    /// ([`back_view_deg`]).
    pub back_view_deg: f64,
    /// |offset| over 90°: the trial went past the heavy spot.
    pub went_past: bool,
    /// The step offered, trials: on a rim, whose removal can't be undone,
    /// the range's low end rounded down to 0.1; on screws, the share.
    pub step: f64,
    /// On screws, the share put onto the two screws either side of the
    /// place ([`screw_split`]).
    pub screws: Option<ScrewSplit>,
    /// The level of the step ([`Level::of`]), where there is no split onto
    /// screws (each screw then has its own) and the step is not 0.
    pub level: Option<Level>,
    /// Where the trial moved the reading more than its ± from where it was
    /// made: by how much, degrees, −180 to 180.
    pub moved_off_deg: Option<f64>,
}

/// A share on the two screws either side of its place, by the sine rule,
/// each in trials and the same way as the trial.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ScrewSplit {
    pub first_deg: f64,
    pub first: f64,
    pub second_deg: f64,
    pub second: f64,
    /// Each screw's level ([`Level::of`] its share), none where its share
    /// rounds to 0.0 and it has nothing to do.
    pub first_level: Option<Level>,
    pub second_level: Option<Level>,
}

/// The edges between the five levels, in times the trial (Peter's pick,
/// 2026-11-30 00:23Z, on #2672): under 0.25 Very Small, under 0.5 Small,
/// under 1 Medium, under 2 Large, and 2 or more Very Large.
pub const LEVEL_EDGES: [f64; 4] = [0.25, 0.5, 1.0, 2.0];

/// How much is still needed, in five levels, read from the step offered
/// (a rim's: the range's low end) or each screw's share, never from the
/// point alone. No level is given before a trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    VerySmall,
    Small,
    Medium,
    Large,
    VeryLarge,
}

impl Level {
    /// The level of `share` times the trial, by [`LEVEL_EDGES`]: each
    /// edge belongs to the level above it.
    pub fn of(share: f64) -> Level {
        let above = LEVEL_EDGES.iter().filter(|&&e| share >= e).count();
        [
            Level::VerySmall,
            Level::Small,
            Level::Medium,
            Level::Large,
            Level::VeryLarge,
        ][above]
    }

    /// The level in words, Title Case.
    pub fn words(self) -> &'static str {
        match self {
            Level::VerySmall => "Very Small",
            Level::Small => "Small",
            Level::Medium => "Medium",
            Level::Large => "Large",
            Level::VeryLarge => "Very Large",
        }
    }

    /// The level of a share that is shown, or none where it rounds to 0.0
    /// (a step of nothing).
    fn shown(share: f64) -> Option<Level> {
        (share >= 0.05).then(|| Level::of(share))
    }
}

/// The answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    Share(Share),
    /// Check 4: the latest test's own heavy spot is not clear of the noise
    /// ([`poise::Withheld::WithinNoise`]), a result.
    Done,
    /// Check 5: the trial did not move the reading clearly, Hᵀ·cov(H)⁻¹·H
    /// within [`agree_chi2`] at some k in the window.
    NotSeen,
    NoShare {
        #[serde(flatten)]
        why: NoShare,
    },
}

impl Outcome {
    /// Whether it can be said while the latest test still has stops to
    /// measure. "Stop here" can't: with a whole trial still needed and a
    /// rate ± of 1 s/d it came up at 5 of 8 stops in one test of ten
    /// (Norm 268 on #3903). A share holds from its first.
    pub fn said_part_way(&self) -> bool {
        !matches!(self, Outcome::Done)
    }
}

/// Words that limit a share; never stops.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Caveat {
    /// The last two-amplitude comparison of this watch disagreed
    /// ([`poise_compare::Outcome::Disagree`]).
    PartNotBalance,
    /// A caveat on one test's own heavy spot, carried over.
    Test { test: Test, caveat: poise::Caveat },
}

/// The trial correction's answer, the fit it rests on and its words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Correction {
    pub before: Side,
    pub after: Side,
    pub later: Option<Side>,
    pub trial: Trial,
    pub outcome: Outcome,
    /// The best lift scale, where the fits got that far.
    pub lift_scale: Option<f64>,
    /// The least Hᵀ·cov(H)⁻¹·H over the lift scales within [`CLEAR_SE`]²
    /// of the least χ², held to `seen_chi2`.
    pub trial_chi2: Option<f64>,
    /// [`agree_chi2`].
    pub seen_chi2: f64,
    pub caveats: Vec<Caveat>,
    pub text: String,
    /// The answer in one line, for a heavy-spot line
    /// ([`Correction::still_needed`]).
    pub short_text: String,
}

/// The place `bearing_deg` as drawn on the balance seen from the back,
/// clockwise from 12H seen from there. `bearing_deg` names a place as a
/// heavy spot is named, the hour at the top when it hangs lowest, so the
/// place itself lies towards the dial's hour `bearing_deg` + 180°; and
/// the back mirrors the dial side, so a turn clockwise seen from the dial
/// is anticlockwise seen from the back: (180° − bearing) mod 360° (Norm 79
/// on #2676). The one place a bearing is turned into the rim as worked on.
pub fn back_view_deg(bearing_deg: f64) -> f64 {
    (180.0 - bearing_deg).rem_euclid(360.0)
}

/// A place on the balance seen from the back, `back_deg` clockwise from
/// 12H seen from there, named as a heavy spot is named: [`back_view_deg`]
/// turned back. The mirror and the half turn are each their own inverse,
/// so it is the same sum.
pub fn from_back_view_deg(back_deg: f64) -> f64 {
    back_view_deg(back_deg)
}

/// The hour at the top when the crown hangs lowest: the crown is at the
/// dial's 3H, so 9H.
#[cfg(test)]
pub(crate) const CROWN_DOWN_BEARING_DEG: f64 = 270.0;

/// Where the crown is drawn round a case seen from the back, degrees
/// clockwise from 12H seen from there: 9H, where the dial's 3H is (Hugh's
/// amendment on #2672). From [`back_view_deg`], so the crown and every
/// heavy spot are mirrored by the one sum. The tests hold the case's
/// crown and the app's drawing to it.
#[cfg(test)]
pub(crate) fn crown_back_deg() -> f64 {
    back_view_deg(CROWN_DOWN_BEARING_DEG)
}

/// `share` trials at `place_deg`, put onto the two screws of `screws_deg`
/// either side of it, by the sine rule: w₁ = share·sin(φ₂ − γ)/sin(φ₂ − φ₁)
/// and w₂ = share·sin(γ − φ₁)/sin(φ₂ − φ₁). Assumes identical screws at
/// one radius. A place on a screw puts it all on that screw. None with
/// fewer than two screws, or where the two either side are 180° or more
/// apart.
pub fn screw_split(share: f64, place_deg: f64, screws_deg: &[f64]) -> Option<ScrewSplit> {
    let mut s: Vec<f64> = screws_deg.iter().map(|d| d.rem_euclid(360.0)).collect();
    s.sort_by(f64::total_cmp);
    s.dedup();
    let n = s.len();
    if n < 2 {
        return None;
    }
    let g = place_deg.rem_euclid(360.0);
    let (first, span, into) = (0..n).find_map(|i| {
        let span = (s[(i + 1) % n] - s[i]).rem_euclid(360.0);
        let into = (g - s[i]).rem_euclid(360.0);
        (into < span).then_some((i, span, into))
    })?;
    if span >= 180.0 {
        return None;
    }
    let sin = |d: f64| d.to_radians().sin();
    Some(ScrewSplit {
        first_deg: s[first],
        first: share * sin(span - into) / sin(span),
        second_deg: s[(first + 1) % n],
        second: share * sin(into) / sin(span),
        first_level: None,
        second_level: None,
    })
    .map(|mut w| {
        (w.first_level, w.second_level) = (Level::shown(w.first), Level::shown(w.second));
        w
    })
}

/// How much more to correct: `before` and `after` the trial, and
/// optionally a `later` test after more corrections of the same kind,
/// taking `slope` off each test's rates about its own mean amplitude where
/// the watch's isochronism is known. `prior` is the watch's last
/// two-amplitude comparison, where there is one.
pub fn correct(
    before: &State,
    after: &State,
    later: Option<&State>,
    trial: &Trial,
    slope: Option<Slope>,
    prior: Option<&poise_compare::Outcome>,
) -> Correction {
    let tests: Vec<(Test, &State)> = [(Test::Before, before), (Test::After, after)]
        .into_iter()
        .chain(later.map(|l| (Test::Later, l)))
        .collect();
    let mut c = Correction {
        before: poise_compare::side(before),
        after: poise_compare::side(after),
        later: later.map(poise_compare::side),
        trial: trial.clone(),
        outcome: Outcome::NotSeen,
        lift_scale: None,
        trial_chi2: None,
        seen_chi2: agree_chi2(),
        caveats: caveats(&tests, slope, prior),
        text: String::new(),
        short_text: String::new(),
    };
    c.outcome = match judge(&tests, trial, slope) {
        Ok(j) => {
            c.lift_scale = Some(j.k);
            c.trial_chi2 = Some(j.trial_chi2);
            j.outcome
        }
        Err(why) => Outcome::NoShare { why },
    };
    c.text = c.sentence();
    c.short_text = c.still_needed();
    c
}

fn caveats(
    tests: &[(Test, &State)],
    slope: Option<Slope>,
    prior: Option<&poise_compare::Outcome>,
) -> Vec<Caveat> {
    let mut out = Vec::new();
    if matches!(prior, Some(poise_compare::Outcome::Disagree { .. })) {
        out.push(Caveat::PartNotBalance);
    }
    for (test, s) in tests {
        let own = poise::fit(&s.points, slope).map(|f| f.caveats);
        out.extend(own.into_iter().flatten().map(|caveat| Caveat::Test {
            test: *test,
            caveat,
        }));
    }
    out
}

type V2 = [f64; 2];
type M2 = [[f64; 2]; 2];

fn cmul(a: V2, b: V2) -> V2 {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

fn cdiv(a: V2, b: V2) -> V2 {
    let n = b[0] * b[0] + b[1] * b[1];
    [
        (a[0] * b[0] + a[1] * b[1]) / n,
        (a[1] * b[0] - a[0] * b[1]) / n,
    ]
}

/// M(z): multiplying by z as a 2 × 2 matrix on (re, im).
fn mat(z: V2) -> M2 {
    [[z[0], -z[1]], [z[1], z[0]]]
}

fn mv(m: M2, v: V2) -> V2 {
    [
        m[0][0] * v[0] + m[0][1] * v[1],
        m[1][0] * v[0] + m[1][1] * v[1],
    ]
}

/// m·s·mᵀ.
fn sandwich(m: M2, s: M2) -> M2 {
    let ms = [
        [
            m[0][0] * s[0][0] + m[0][1] * s[1][0],
            m[0][0] * s[0][1] + m[0][1] * s[1][1],
        ],
        [
            m[1][0] * s[0][0] + m[1][1] * s[1][0],
            m[1][0] * s[0][1] + m[1][1] * s[1][1],
        ],
    ];
    [
        [
            ms[0][0] * m[0][0] + ms[0][1] * m[0][1],
            ms[0][0] * m[1][0] + ms[0][1] * m[1][1],
        ],
        [
            ms[1][0] * m[0][0] + ms[1][1] * m[0][1],
            ms[1][0] * m[1][0] + ms[1][1] * m[1][1],
        ],
    ]
}

/// gᵀ·c⁻¹·g; infinite where c is not positive definite.
fn quad_inv(g: V2, c: M2) -> f64 {
    let det = c[0][0] * c[1][1] - c[0][1] * c[1][0];
    if !(det > 0.0 && c[0][0] > 0.0) {
        return f64::INFINITY;
    }
    (g[0] * g[0] * c[1][1] - 2.0 * g[0] * g[1] * c[0][1] + g[1] * g[1] * c[0][0]) / det
}

/// One test's heavy spot at one k: u, the covariance of (a, b) from the
/// test's own noise, and a slope's common error σ_s·g on (a, b), shared
/// by every test (zero without a slope).
#[derive(Clone, Copy)]
struct Spot {
    u: V2,
    own: M2,
    common: V2,
}

/// Every test's heavy spot at one lift scale, and their summed χ².
struct AtK {
    k: f64,
    chi2: f64,
    spots: Vec<Spot>,
}

impl AtK {
    /// Σ w_j·u_j and its covariance: each test's own noise through
    /// M(w_j), and the slope's common error through Σ M(w_j)·g_j.
    fn combo(&self, w: &[V2]) -> (V2, M2) {
        let (mut g, mut cov, mut v) = ([0.0; 2], [[0.0; 2]; 2], [0.0; 2]);
        for (s, &wj) in self.spots.iter().zip(w) {
            let m = mat(wj);
            let (gu, sc, mc) = (cmul(wj, s.u), sandwich(m, s.own), mv(m, s.common));
            for i in 0..2 {
                g[i] += gu[i];
                v[i] += mc[i];
                for j in 0..2 {
                    cov[i][j] += sc[i][j];
                }
            }
        }
        for (i, row) in cov.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += v[i] * v[j];
            }
        }
        (g, cov)
    }

    /// H = u₁ − u₀ and its covariance.
    fn h(&self) -> (V2, M2) {
        let mut w = vec![[0.0; 2]; self.spots.len()];
        w[0] = [-1.0, 0.0];
        w[1] = [1.0, 0.0];
        self.combo(&w)
    }

    /// g(c) = u_L + c·H and its covariance, L the latest test.
    fn g(&self, c: V2) -> (V2, M2) {
        let mut w = vec![[0.0; 2]; self.spots.len()];
        w[0] = [-c[0], -c[1]];
        w[1] = c;
        let last = w.len() - 1;
        w[last][0] += 1.0;
        self.combo(&w)
    }

    fn q(&self, c: V2) -> f64 {
        let (g, cov) = self.g(c);
        quad_inv(g, cov)
    }

    fn seen(&self) -> f64 {
        let (h, cov) = self.h();
        quad_inv(h, cov)
    }

    /// ĉ = −u_L / H.
    fn c_hat(&self) -> V2 {
        let u = self.spots[self.spots.len() - 1].u;
        let (h, _) = self.h();
        cdiv([-u[0], -u[1]], h)
    }

    /// The edge of the range at this k: along each of [`RAYS`] directions
    /// from ĉ, where q first reaches `t`. None where it never does (the
    /// range is unbounded).
    fn edge(&self, t: f64) -> Option<Vec<V2>> {
        let c0 = self.c_hat();
        let (h, _) = self.h();
        let (_, cov) = self.g(c0);
        let mut r = ((cov[0][0] + cov[1][1]) * t).sqrt() / h[0].hypot(h[1]);
        let mut out = Vec::with_capacity(RAYS);
        for i in 0..RAYS {
            let a = std::f64::consts::TAU * i as f64 / RAYS as f64;
            let d = [a.cos(), a.sin()];
            let f = |r: f64| self.q([c0[0] + r * d[0], c0[1] + r * d[1]]) - t;
            r = edge_root(f, r)?;
            out.push([c0[0] + r * d[0], c0[1] + r * d[1]]);
        }
        Some(out)
    }
}

/// The least r > 0 found where `f`, negative at 0, reaches 0, starting
/// from `guess`: bracketed by halving or doubling, then by false
/// position with the Illinois step. None where it never reaches 0.
fn edge_root(f: impl Fn(f64) -> f64, guess: f64) -> Option<f64> {
    let guess = if guess.is_finite() && guess > 0.0 {
        guess
    } else {
        1.0
    };
    let (mut lo, mut hi) = (0.0, guess);
    if f(hi) < 0.0 {
        lo = hi;
        hi = (0..200)
            .map(|i| lo * 2f64.powi(i + 1))
            .find(|&r| f(r) >= 0.0)?;
        lo = hi / 2.0;
    } else if let Some(r) = (1..60).map(|i| hi / 2f64.powi(i)).find(|&r| f(r) < 0.0) {
        (lo, hi) = (r, 2.0 * r);
    }
    let (mut flo, mut fhi) = (f(lo), f(hi));
    let mut side = 0;
    for _ in 0..60 {
        if hi - lo <= 1e-9 * hi {
            break;
        }
        let mid = if fhi.is_finite() && flo.is_finite() && fhi > flo {
            (lo * fhi - hi * flo) / (fhi - flo)
        } else {
            (lo + hi) / 2.0
        };
        let fm = f(mid);
        if fm < 0.0 {
            (lo, flo) = (mid, fm);
            if side == -1 {
                fhi /= 2.0;
            }
            side = -1;
        } else {
            (hi, fhi) = (mid, fm);
            if side == 1 {
                flo /= 2.0;
            }
            side = 1;
        }
    }
    Some((lo + hi) / 2.0)
}

/// One test's positions as the fit takes them.
struct Prepared {
    pts: Vec<Point>,
    amps: Vec<f64>,
    input: poise::HeavyInput,
}

fn prepare(s: &State, slope: Option<Slope>) -> Option<Prepared> {
    let pts = s.points.clone();
    let amps: Vec<f64> = pts.iter().filter_map(|p| p.amplitude_deg).collect();
    let ses = poise::all_se(pts.iter().map(|p| p.rate_se))?;
    let input = poise::heavy_input(&pts, &amps, Some(&ses), slope);
    input.ses.as_ref()?;
    Some(Prepared { pts, amps, input })
}

/// A test's rows at lift scale `k`: [1, f(k·θ)·cos α, f(k·θ)·sin α].
fn rows_at(t: &Prepared, k: f64) -> Vec<Vec<f64>> {
    t.pts
        .iter()
        .zip(&t.amps)
        .map(|(p, &a)| {
            let f = poise::amplitude_factor(k * a);
            let r = p.angle_deg.to_radians();
            vec![1.0, f * r.cos(), f * r.sin()]
        })
        .collect()
}

/// Every test's heavy-spot fit at lift scale `k`, each by its own
/// [`poise::wls`] call.
fn at_k(tests: &[Prepared], k: f64, slope: Option<Slope>) -> Option<AtK> {
    let mut spots = Vec::with_capacity(tests.len());
    let mut chi2 = 0.0;
    for t in tests {
        let ses = t.input.ses.as_deref()?;
        let rows = rows_at(t, k);
        let (beta, cov) = poise::wls(&rows, &t.input.rates, Some(ses))?;
        let cov = cov?;
        chi2 += poise::chi2(&rows, &t.input.rates, &beta, ses);
        let common = match slope {
            Some(s) => {
                let (g, _) = poise::wls(&rows, &t.input.lever, Some(ses))?;
                [s.se * g[1], s.se * g[2]]
            }
            None => [0.0; 2],
        };
        spots.push(Spot {
            u: [beta[1], beta[2]],
            own: [[cov[1][1], cov[1][2]], [cov[2][1], cov[2][2]]],
            common,
        });
    }
    Some(AtK { k, chi2, spots })
}

struct Judged {
    outcome: Outcome,
    k: f64,
    trial_chi2: f64,
}

/// Checks 1 and 2 on each test, in the ruling's order.
fn screen(tests: &[(Test, &State)]) -> Result<(), NoShare> {
    for (test, s) in tests {
        if let Some(lacks) = poise_compare::lacks(s) {
            return Err(NoShare::NoFit { test: *test, lacks });
        }
    }
    for (test, s) in tests {
        let amps: Vec<f64> = s.points.iter().filter_map(|p| p.amplitude_deg).collect();
        if let Some(poise::Withheld::NullBand {
            angle_deg,
            amplitude_deg,
            reached_by_se,
        }) = poise::null_band_stop(&s.points, &amps)
        {
            return Err(NoShare::NullBand {
                test: *test,
                angle_deg,
                amplitude_deg,
                reached_by_se,
            });
        }
    }
    Ok(())
}

/// Checks 1 to 3, then the wind states, then checks 4 and 5, then the
/// share.
fn judge(tests: &[(Test, &State)], trial: &Trial, slope: Option<Slope>) -> Result<Judged, NoShare> {
    screen(tests)?;
    let no_fit = |test| NoShare::NoFit {
        test,
        lacks: Lacks::Fit,
    };
    let prepared: Vec<Prepared> = tests
        .iter()
        .map(|(t, s)| prepare(s, slope).ok_or(no_fit(*t)))
        .collect::<Result<_, _>>()?;
    let fits: Vec<AtK> = poise_compare::lift_scales()
        .filter_map(|k| at_k(&prepared, k, slope))
        .collect();
    let best = fits
        .iter()
        .min_by(|x, y| x.chi2.total_cmp(&y.chi2))
        .ok_or(no_fit(Test::Before))?;
    let n: usize = prepared.iter().map(|p| p.pts.len()).sum();
    let dof = n - 3 * prepared.len();
    if crate::steadiness::chi2_tail(best.chi2, dof) < poise_compare::clear_tail() {
        return Err(NoShare::Scatter {
            chi2: best.chi2,
            dof,
        });
    }
    let first = crate::session::wind_key(tests[0].1.wind_h);
    if tests
        .iter()
        .any(|(_, s)| crate::session::wind_key(s.wind_h) != first)
    {
        return Err(NoShare::WindStates);
    }
    let t = agree_chi2();
    let near: Vec<&AtK> = fits
        .iter()
        .filter(|f| f.chi2 - best.chi2 <= CLEAR_SE * CLEAR_SE)
        .collect();
    let k = best.k;
    let trial_chi2 = near.iter().map(|f| f.seen()).fold(f64::INFINITY, f64::min);
    let judged = |outcome| Judged {
        outcome,
        k,
        trial_chi2,
    };
    let latest = tests[tests.len() - 1].1;
    let own = poise::fit(&latest.points, slope);
    if own.is_some_and(|f| f.withheld == Some(poise::Withheld::WithinNoise)) {
        return Ok(judged(Outcome::Done));
    }
    // Unseen at any k in the window, that k's range is unbounded, and so
    // is the union (Norm 79's amendment on #2672).
    if trial_chi2 <= t {
        return Ok(judged(Outcome::NotSeen));
    }
    Ok(judged(match share(best, &near, trial, t) {
        Some(s) => Outcome::Share(s),
        None => Outcome::NotSeen,
    }))
}

/// The share from the best k's ĉ and the range over the `near` k.
fn share(best: &AtK, near: &[&AtK], trial: &Trial, t: f64) -> Option<Share> {
    let c0 = best.c_hat();
    let arg = |c: V2| c[1].atan2(c[0]).to_degrees();
    let off = |d: f64| (d + 180.0).rem_euclid(360.0) - 180.0;
    let (mut low, mut high, mut within) = (f64::INFINITY, 0.0f64, 0.0f64);
    for f in near {
        if f.q([0.0, 0.0]) <= t {
            (low, within) = (0.0, 180.0);
        }
        for b in f.edge(t)? {
            let size = b[0].hypot(b[1]);
            (low, high) = (low.min(size), high.max(size));
            within = within.max(off(arg(b) - arg(c0)).abs());
        }
    }
    let offset_deg = arg(c0);
    let point = c0[0].hypot(c0[1]);
    let place_deg = (trial.place_deg + offset_deg).rem_euclid(360.0);
    let (step, screws) = match trial.balance.places() {
        None => (round_down(low), None),
        Some(places_deg) => (point, screw_split(point, place_deg, places_deg)),
    };
    Some(Share {
        point,
        low,
        high,
        offset_deg,
        place_deg,
        within_deg: within,
        back_view_deg: back_view_deg(place_deg),
        went_past: offset_deg.abs() > 90.0,
        step,
        screws,
        moved_off_deg: moved_off(best, trial),
        level: match screws {
            Some(_) => None,
            None => Level::shown(step),
        },
    })
}

/// How far H's angle is from where the trial would move it, where that is
/// more than [`CLEAR_SE`] of its ± ([`poise::turn_of`]).
fn moved_off(best: &AtK, trial: &Trial) -> Option<f64> {
    let (h, cov) = best.h();
    let (_, angle) = poise::turn_of(h[0], h[1], Some(cov));
    let expected = trial.place_deg + if trial.removes() { 180.0 } else { 0.0 };
    let off = (angle.value - expected + 180.0).rem_euclid(360.0) - 180.0;
    (off.abs() > CLEAR_SE * angle.se?).then_some(off)
}

/// Rounded down to 0.1, the step a removal that can't be undone is
/// offered at.
fn round_down(x: f64) -> f64 {
    (x * 10.0 + 1e-9).floor() / 10.0
}

/// Rounded up to 0.1, a range's high end as shown.
fn round_up(x: f64) -> f64 {
    (x * 10.0 - 1e-9).ceil() / 10.0
}

impl Share {
    /// The range as shown, low end rounded down and high end up to 0.1
    /// trial, and the place's ± rounded up to 1°.
    pub fn shown(&self) -> (f64, f64, f64) {
        (
            round_down(self.low),
            round_up(self.high),
            (self.within_deg - 1e-9).ceil(),
        )
    }
}

/// A test as the words name it.
pub(crate) fn test_name(t: Test) -> &'static str {
    match t {
        Test::Before => "the test before the trial",
        Test::After => "the test after the trial",
        Test::Later => "the later test",
    }
}

/// What a share on nuts adds (Norm 92 on #2704): the split assumes the
/// nuts alike (R4), and one nut moved also moves the rate, which a pair
/// moved together restores without moving the poise (R3).
const NUTS_TEXT: &str = " Assumes the nuts are alike. This also changes the rate. To restore \
                         it, move an opposite pair equally the same way, which leaves the poise.";

/// The step on turning weights (Norm 92 on #2704, R6): each weight either
/// side of the place with its level only, never an amount in trials. A
/// weight whose share is a trial or more ([`LEVEL_EDGES`]' 1.0 edge) is
/// turned the full half turn, the most one weight gives; any other part
/// way, which also moves it sideways, so re-test (Norm 95 on #2722).
fn turning_text(w: &ScrewSplit) -> String {
    let lit: Vec<(f64, Level, bool)> = [
        (w.first_deg, w.first_level, w.first),
        (w.second_deg, w.second_level, w.second),
    ]
    .into_iter()
    .filter_map(|(d, l, share)| Some((d, l?, share >= FULL_TURN)))
    .collect();
    let deg = |d: f64| format!("{}°", fixed_text(d, 0));
    let places: Vec<String> = lit.iter().map(|(d, ..)| deg(*d)).collect();
    let levels: Vec<&str> = lit.iter().map(|(_, l, _)| l.words()).collect();
    let lead = match lit.len() {
        0 => {
            return "Still needed: less than Very Small on each weight either side of that place."
                .into()
        }
        1 => format!("On the weight at {}: {}", places[0], levels[0]),
        _ => format!(
            "On the weights at {}: {}",
            places.join(" and "),
            levels.join(" and ")
        ),
    };
    const WHOLE: &str = "A half turn is as much as one weight can give.";
    const PART: &str = "A part turn also moves the weight sideways.";
    let full: Vec<bool> = lit.iter().map(|l| l.2).collect();
    let how = match full.as_slice() {
        [true] => format!("Turn it a full half turn, then re-test. {WHOLE}"),
        [false] => format!("Turn it part way, then re-test. {PART}"),
        [true, true] => format!("Turn each a full half turn, then re-test. {WHOLE}"),
        [false, false] => format!("Turn each part way, then re-test. {PART}"),
        _ => {
            let (whole, part) = if full[0] {
                (&places[0], &places[1])
            } else {
                (&places[1], &places[0])
            };
            format!(
                "Turn the one at {whole} a full half turn and the one at {part} part way, then \
                 re-test. A half turn is as much as one weight can give, and a part turn also \
                 moves the weight sideways."
            )
        }
    };
    format!("{lead}, the same way as the trial. {how}")
}

/// A weight's share from which it is turned the full half turn: one
/// trial, the edge between Medium and Large.
const FULL_TURN: f64 = LEVEL_EDGES[2];

/// How every reason no amount is given begins (Hugh 90 on #2760).
pub(crate) const CANT_SAY_HOW: &str = "Can't say how much to correct";

/// The short form where no amount can be given (Hugh 79 on #2690).
const CANT_SAY: &str = "Still needed: can't say";

impl Correction {
    /// The answer in words: for a share, any note on where the trial moved
    /// the reading, the share and its place, the step, then the caveats.
    pub fn sentence(&self) -> String {
        match &self.outcome {
            Outcome::Share(s) => self.share_text(s),
            Outcome::Done => format!(
                "No heavy spot stands clear of the noise in {}. Stop here, or re-test with more \
                 positions.",
                test_name(if self.later.is_some() {
                    Test::Later
                } else {
                    Test::After
                })
            ),
            Outcome::NotSeen => match self.trial.balance {
                Balance::TurningWeights { .. } => "The trial did not move the reading clearly. A half turn is as much as one weight can give, so re-test with more positions."
                    .into(),
                _ => "The trial did not move the reading clearly. Make a larger trial of the \
                      same kind at the same place, then re-test."
                    .into(),
            },
            Outcome::NoShare { why } => self.no_share_text(*why),
        }
    }

    /// The answer in one line: for a share, "Still needed: Small", or on
    /// screws each screw's level, "Still needed: Medium at 90° and Very
    /// Small at 135°"; else its short form (Hugh 79 on #2690): "none
    /// clear of the noise" when done, "trial not seen", or "can't say"
    /// for no share and a rim's range reaching 0. The whole sentence is
    /// [`Correction::sentence`].
    pub fn still_needed(&self) -> String {
        let s = match &self.outcome {
            Outcome::Share(s) => s,
            Outcome::Done => return "Still needed: none clear of the noise".into(),
            Outcome::NotSeen => return "Still needed: trial not seen".into(),
            Outcome::NoShare { .. } => return CANT_SAY.into(),
        };
        if matches!(self.trial.balance, Balance::Rim) && s.step <= 0.0 {
            return CANT_SAY.into();
        }
        let at = |l: Option<Level>, deg: f64| {
            l.map(|l| format!("{} at {}°", l.words(), fixed_text(deg, 0)))
        };
        let levels: Vec<String> = match (s.level, s.screws) {
            (Some(l), _) => vec![l.words().to_string()],
            (None, Some(w)) => [
                at(w.first_level, w.first_deg),
                at(w.second_level, w.second_deg),
            ]
            .into_iter()
            .flatten()
            .collect(),
            (None, None) => Vec::new(),
        };
        if levels.is_empty() {
            return self.step_text(s);
        }
        format!("Still needed: {}", levels.join(" and "))
    }

    fn share_text(&self, s: &Share) -> String {
        let mut out: Vec<String> = Vec::new();
        if let Some(off) = s.moved_off_deg {
            out.push(format!(
                "The trial acted {}° from the place you entered, so the place given follows \
                 where it acted.",
                fixed_text(off.abs(), 0)
            ));
        }
        if s.went_past {
            out.push("The trial went past the heavy spot.".into());
        }
        let (lo, hi, within) = s.shown();
        let turn = if s.offset_deg > 0.0 {
            "anticlockwise"
        } else {
            "clockwise"
        };
        // On turning weights no amount is given in trials (R6).
        let amount = match self.trial.balance {
            Balance::TurningWeights { .. } => String::new(),
            _ => format!(
                "{} to {} times the trial, ",
                fixed_text(lo, 1),
                fixed_text(hi, 1)
            ),
        };
        out.push(format!(
            "Still needed: {amount}{} ± {}° {turn} from the trial's place, seen from the back. \
             That place hangs lowest with {} at the top.",
            fixed_text(s.offset_deg.abs(), 0),
            fixed_text(within, 0),
            poise::hour_code(s.place_deg),
        ));
        out.push(self.step_text(s));
        out.extend(self.caveat_words());
        out.push(match self.later {
            None => "Assumes only the trial changed between the two tests.".into(),
            Some(_) => {
                "Assumes only the trial and the corrections since changed between the tests.".into()
            }
        });
        out.join(" ")
    }

    fn step_text(&self, s: &Share) -> String {
        let (_, parts) = self.trial.balance.part();
        match (&self.trial.balance, s.screws) {
            (Balance::Rim, _) if s.step <= 0.0 => {
                "The range reaches 0, so no removal is offered. Re-test with more positions.".into()
            }
            (Balance::Rim, _) => format!(
                "Removal can't be undone: remove {} times the trial there, then re-test.",
                fixed_text(s.step, 1)
            ),
            (Balance::TurningWeights { .. }, Some(w)) => turning_text(&w),
            (b, Some(w)) => {
                let mut out = format!(
                    "On the {parts} at {}° and {}°: {} and {} times the trial, the same way as \
                     the trial.",
                    fixed_text(w.first_deg, 0),
                    fixed_text(w.second_deg, 0),
                    fixed_text(w.first, 1),
                    fixed_text(w.second, 1),
                );
                if matches!(b, Balance::Nuts { .. }) {
                    out.push_str(NUTS_TEXT);
                }
                out
            }
            (_, None) => format!(
                "No two {parts} less than 180° apart lie either side of that place, so it can't \
                 be split between {parts}."
            ),
        }
    }

    fn caveat_words(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in &self.caveats {
            let w = match c {
                Caveat::PartNotBalance => "Part of the position error doesn't follow the \
                                           balance's amplitude. Correcting the poise evens the \
                                           rates out at this amplitude only."
                    .into(),
                Caveat::Test { caveat, .. } => poise::caveat_text(caveat),
            };
            if !out.contains(&w) {
                out.push(w);
            }
        }
        out
    }

    /// The distinct upright angles of each test it sets side by side.
    fn tests_positions(&self) -> Vec<usize> {
        [Some(self.before), Some(self.after), self.later]
            .into_iter()
            .flatten()
            .map(|s| s.positions)
            .collect()
    }

    fn no_share_text(&self, why: NoShare) -> String {
        let lead = CANT_SAY_HOW;
        match why {
            NoShare::NoFit { test, lacks } => {
                let name = test_name(test);
                match lacks {
                    Lacks::Positions => {
                        let n = match test {
                            Test::Before => self.before.positions,
                            Test::After => self.after.positions,
                            Test::Later => self.later.map_or(0, |s| s.positions),
                        };
                        if poise_compare::gapped(n) {
                            format!(
                                "{lead}: {name} has a gap over {g}° round the dial, and it \
                                 needs every gap {g}° or less.",
                                g = poise_compare::gap_limit()
                            )
                        } else {
                            format!(
                                "{lead}: {name} has {n} upright positions, and it needs \
                                 {MIN_SHOWN}."
                            )
                        }
                    }
                    Lacks::Amplitude => format!("{lead}: in {name} a position has no amplitude."),
                    Lacks::RateSe => format!("{lead}: in {name} a position's rate has no ±."),
                    Lacks::Fit => {
                        format!("{lead}: in {name}, the positions can't fix a heavy spot.")
                    }
                }
            }
            NoShare::NullBand {
                test,
                angle_deg,
                amplitude_deg,
                reached_by_se,
            } => format!(
                "{lead}: in {}, {}",
                test_name(test),
                poise_compare::null_band_clause(angle_deg, amplitude_deg, reached_by_se)
            ),
            NoShare::WindStates => "Re-test at the same wind as the first test.".into(),
            NoShare::Scatter { .. } => format!(
                "{lead}: the positions scatter more than their ± allow, so what the trial did \
                 can't be measured.{}",
                poise_compare::scatter_hint(&self.tests_positions())
            ),
        }
    }
}

#[cfg(test)]
#[path = "poise_correction_tests.rs"]
mod tests;
