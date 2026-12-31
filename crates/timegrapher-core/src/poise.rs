//! Dynamic poise: the once-round wave of rate as the watch turns in its
//! own plane, and the heavy spot it points to (#1474; the math ruling is
//! the math standards guide's Poise entry).
//!
//! The positions are upright, at dial angle α: the hour mark at the top,
//! clockwise from 12H (12H 0°, 3H 90°, 6H 180°, 9H 270°, and the 45° steps
//! between). Two fits are made, and kept apart:
//!
//! - **The measured wave (a fact).** rate(α) = m + A·cos(α − φ): its size A
//!   each way from the mean (half the peak to peak) and the angle φ at
//!   which the watch ran fastest, each with its ±.
//! - **The heavy spot (an inference).** A poise error U changes the rate by
//!   U·f(θ)·cos(α − ψ), with f(θ) = 2·J1(θ)/θ of each position's own
//!   amplitude θ. f is 1 for a small swing, 0.18 at 180°, 0 at 219.5° and
//!   negative above, so the same heavy spot makes the watch fastest with
//!   it low below 219.5° and with it high above. The regressors are
//!   f(θ_i)·cos α_i and f(θ_i)·sin α_i and a constant, so ψ (the hour at the
//!   top when the heavy spot is lowest at rest) rests on the amplitude, and
//!   so on the lift angle. It is withheld when any position's amplitude is
//!   within reach of 219.5° ([`in_null_band`]).
//!
//! Both are weighted least squares, each position by 1/SE² of its rate,
//! and the ± comes from the fit; with any position lacking a ± the fit is
//! unweighted and gives none. The twice-round terms (cos 2α, sin 2α), fitted
//! beside the wave, are a check on the residual and no part of the answer:
//! pivots and the hairspring give them, poise does not.
//!
//! The amplitude itself can vary round the dial (friction differs by
//! position), and through the watch's isochronism that moves the rate in
//! the same once-round pattern. With a measured isochronism slope it is
//! taken off before the heavy spot is fitted; with none, a once-round
//! amplitude wave clear of zero ([`clear`]) is named as a caveat.

use crate::dsp;
use crate::figure_text::{base_digits, figure_with_pm, fixed_text, significant_figures};
use serde::Serialize;

/// The fewest upright positions a wave is fitted from: it has three
/// unknowns.
pub const MIN_POSITIONS: usize = 3;

/// The amplitude at which poise does not move the rate, degrees: the first
/// zero of J1, 3.8317 rad.
pub const NULL_AMPLITUDE_DEG: f64 = 219.5;

/// The positions measured before a pane shows the wave: three fix it,
/// and five leave two to check its shape (Hugh's spec, 2026-11-12). They
/// are counted as distinct upright angles ([`covers`]).
pub const MIN_SHOWN: usize = 5;

/// The widest gap round the dial between neighbouring stops, degrees,
/// with which a pane still shows the wave (the math ruling on #3062,
/// Q6b). Stops bunched on one side let the fit trade the wave's size
/// against its mean, and with any stop lacking a ± the fit gives no ± to
/// warn of it. Any five of the eight 45° stops leave a gap of at most
/// 180°, so this holds back no Dynamic Poise Test of named stops.
pub const MAX_STOP_GAP_DEG: f64 = 180.0;

/// Whether `points` cover the dial enough for a pane to show their wave:
/// at least [`MIN_SHOWN`] distinct upright angles ([`angles`]), and no
/// gap round the dial between neighbouring stops wider than
/// [`MAX_STOP_GAP_DEG`]. The fit itself takes any angles unchanged.
pub fn covers(points: &[Point]) -> bool {
    let gaps = gaps(points);
    distinct(&gaps) >= MIN_SHOWN && gaps.iter().all(|&g| g <= MAX_STOP_GAP_DEG)
}

/// Whether `points` go evenly round the dial, so their average is the
/// middle of their wave: no gap between neighbouring stops wider than an
/// even share of the dial, and 2° for the stand's read-back at its two
/// ends (Norm on #2126).
pub fn even(points: &[Point]) -> bool {
    let gaps = gaps(points);
    let share = 360.0 / distinct(&gaps) as f64;
    gaps.iter()
        .all(|&g| g <= share + 2.0 * crate::stand::turn::READBACK_DEG)
}

/// How many distinct upright angles `points` hold: stops within the
/// stand's read-back (`stand::turn::READBACK_DEG`, 1°) of each other
/// count as one, so a stop read twice is one angle (math ruling on #3062,
/// Q6b). Only points [`fit`] uses count: a finite angle and rate. The
/// count every surface sets against [`MIN_SHOWN`].
pub fn angles(points: &[Point]) -> usize {
    distinct(&gaps(points))
}

/// The distinct upright angles of [`reading_points`]' readings
/// ([`angles`]): what a pane says a take has.
pub fn reading_angles(readings: &[crate::session::Reading]) -> usize {
    angles(&reading_points(readings))
}

/// The upright readings' [`Point`]s ([`point`]), lying ones left out.
pub fn reading_points(readings: &[crate::session::Reading]) -> Vec<Point> {
    readings
        .iter()
        .filter_map(|r| point(r.position, &r.measurement))
        .collect()
}

/// Each stop's gap to the next round the dial, degrees, the last
/// wrapping to the first; empty with no stop.
fn gaps(points: &[Point]) -> Vec<f64> {
    let mut at: Vec<f64> = points
        .iter()
        .filter(|p| p.angle_deg.is_finite() && p.rate_s_per_day.is_finite())
        .map(|p| p.angle_deg.rem_euclid(360.0))
        .collect();
    at.sort_by(f64::total_cmp);
    let Some(&first) = at.first() else {
        return Vec::new();
    };
    let next = at.iter().skip(1).copied().chain([first + 360.0]);
    at.iter().zip(next).map(|(a, b)| b - a).collect()
}

/// The angles [`gaps`] holds: a gap wider than the read-back starts a
/// new one.
fn distinct(gaps: &[f64]) -> usize {
    gaps.iter()
        .filter(|&&g| g > crate::stand::turn::READBACK_DEG)
        .count()
}

/// What a pane says until [`MIN_SHOWN`] positions are in.
pub fn pending_text() -> String {
    format!("Fitted once {MIN_SHOWN} positions are measured")
}

/// The widest gap round the dial between neighbouring stops of `points`
/// that [`covers`] counts, degrees: the figure it sets against
/// [`MAX_STOP_GAP_DEG`]. None with no stop.
pub fn widest_gap_deg(points: &[Point]) -> Option<f64> {
    gaps(points).into_iter().reduce(f64::max)
}

/// What a pane says of a gap wider than [`MAX_STOP_GAP_DEG`] (Hugh 171
/// on #3062): the gap in whole degrees rounded up, so a gap of 180.4°
/// never reads as the limit. "Needs no gap over 180° round the dial to
/// fit; this take has a gap of 240°".
fn gap_text(gap_deg: f64) -> String {
    format!(
        "Needs no gap over {}° round the dial to fit; this take has a gap of {}°",
        fixed_text(MAX_STOP_GAP_DEG, 0),
        fixed_text(gap_deg.ceil(), 0)
    )
}

/// What a pane says with no fit, from the upright `points` it has
/// (Hugh 171 on #3062): the rule [`covers`] still finds unmet, the
/// count first, then the gap. On a take that is `done`, with one to
/// fewer than [`MIN_SHOWN`] distinct angles, [`unfitted_text`]'s count;
/// with enough but a gap over [`MAX_STOP_GAP_DEG`], the gap; else, as
/// for a take still recording or with no stops, [`pending_text`].
pub fn unfitted_points_text(points: &[Point], done: bool) -> String {
    let n = angles(points);
    match widest_gap_deg(points) {
        Some(gap) if done && n >= MIN_SHOWN && gap > MAX_STOP_GAP_DEG => gap_text(gap),
        _ => unfitted_text(n, done),
    }
}

/// [`unfitted_points_text`] of `readings`' upright points.
pub fn reading_unfitted_text(readings: &[crate::session::Reading], done: bool) -> String {
    unfitted_points_text(&reading_points(readings), done)
}

/// What a pane says with no fit: on a take that is done (`done`, opened
/// again and not being recorded) with one to fewer than [`MIN_SHOWN`] of
/// its `measured` upright positions, what it lacks, as no more will come
/// (Hugh on #1622); else [`pending_text`], as for a take with no stops at
/// all, where there is nothing to explain.
pub fn unfitted_text(measured: usize, done: bool) -> String {
    if done && (1..MIN_SHOWN).contains(&measured) {
        format!("Needs {MIN_SHOWN} upright positions to fit; this take has {measured}")
    } else {
        pending_text()
    }
}

/// The share of each amplitude added either side of its 2 SE before asking
/// whether it reaches [`NULL_AMPLITUDE_DEG`]. Amplitude scales with the
/// lift angle, and a catalogue lift can be several percent out: the one
/// measured (DD3285) moved 7.3%, 55° to 59°. The math ruling of
/// 2026-11-12; a later change may drop it for a measured lift.
pub const NULL_BAND_SHARE: f64 = 0.08;

/// How far either side of an amplitude the null band reaches, in standard
/// errors: the guide's 2 SE ([`crate::confidence::CLEAR_SE`]).
pub use crate::confidence::CLEAR_SE;
use crate::confidence::CLEAR_SIZE_SE;
/// The two-sided 95% normal quantile, for the angle's interval.
const Z95: f64 = 1.96;

/// Whether a wave's size stands clear of zero by [`CLEAR_SIZE_SE`] of its
/// ±: the gate before any direction is named. A size with no ±, or a ± that
/// isn't finite, never does.
pub fn clear(size: &Term) -> bool {
    size.value > 0.0
        && size
            .se
            .is_some_and(|se| se.is_finite() && size.value > CLEAR_SIZE_SE * se)
}

/// One upright position's figures for the fits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// The angle of the hour mark at the top, degrees ([`hour_code`]).
    pub angle_deg: f64,
    pub rate_s_per_day: f64,
    pub rate_se: Option<f64>,
    pub amplitude_deg: Option<f64>,
    pub amplitude_se: Option<f64>,
}

/// A watch's isochronism: how its rate moves with amplitude, s/d per
/// degree, with its ± (core's isochronism from a run-down).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Slope {
    pub s_per_day_per_deg: f64,
    pub se: f64,
}

/// A fitted figure and its standard error.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Term {
    pub value: f64,
    pub se: Option<f64>,
    /// Why `se` is none, where known (#1908).
    #[serde(skip)]
    pub no_pm: Option<crate::confidence::NoPm>,
}

/// A once-round wave: its mean, its size each way from the mean, and the
/// angle of its peak, degrees 0 to 360.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Wave {
    pub mean: Term,
    pub size: Term,
    pub peak_deg: Term,
}

/// Why the heavy spot is not inferred.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Withheld {
    /// A position's amplitude is within reach of 219.5°, where poise
    /// barely moves the rate: its angle and amplitude, and the amplitude's
    /// ± where only that reaches the band (Norm on #1960), the value
    /// itself outside it. Of those in reach, one whose value is in the band
    /// comes first, nearest 219.5°; with none, the one whose ± reaches
    /// furthest into it.
    NullBand {
        angle_deg: f64,
        amplitude_deg: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        reached_by_se: Option<f64>,
    },
    /// A position has no amplitude.
    NoAmplitude,
    /// The amplitude-weighted fit cannot be solved.
    NoFit,
    /// The positions have no ±, so the size cannot be told from noise.
    NoSe,
    /// The poise error's size is within [`CLEAR_SIZE_SE`] of zero.
    WithinNoise,
}

/// What limits the heavy spot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Caveat {
    /// The amplitude itself varies once round the dial, clear of zero by
    /// [`CLEAR_SIZE_SE`] and at least 1° as shown: through isochronism part
    /// of the rate wave may come from that. Its size each way, degrees.
    AmplitudeWave { size_deg: f64, se_deg: f64 },
    /// This isochronism was taken off the rates before the heavy spot was
    /// fitted. `amplitude_se` is false when a position's amplitude had no
    /// ±, so the slope times it could not be carried into that rate's ±.
    IsochronismRemoved { slope: Slope, amplitude_se: bool },
}

/// The two fits over the upright positions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PoiseFit {
    pub positions: usize,
    /// The measured rate wave, s/d and degrees: a fact. Its peak is named
    /// in words only when its size is [`clear`] of the noise.
    pub wave: Wave,
    /// Whether the wave's size is [`clear`] of zero, so its
    /// fastest hour is named: for agents reading `wave.peak_deg`.
    pub wave_clear: bool,
    /// The twice-round terms beside it, s/d, where the positions leave
    /// room: cos 2α from four, sin 2α too from five.
    pub shape_cos2_s_per_day: Option<Term>,
    pub shape_sin2_s_per_day: Option<Term>,
    /// The inferred poise error: its size U (s/d at a small swing) and the
    /// hour at the top (degrees) when the heavy spot is lowest at rest.
    pub heavy_spot: Option<Wave>,
    pub withheld: Option<Withheld>,
    pub caveats: Vec<Caveat>,
    /// The amplitude's own once-round wave, degrees, where every position
    /// has one.
    pub amplitude_wave: Option<Wave>,
    pub amplitude_min_deg: Option<f64>,
    pub amplitude_max_deg: Option<f64>,
    /// The fit in words ([`PoiseFit::sentence`]) and in one line
    /// ([`PoiseFit::short`]).
    pub text: String,
    pub short_text: String,
    /// The heavy spot's line ([`PoiseFit::heavy_line`]).
    pub heavy_text: String,
    /// Why the stops' rates have no ±, where it is that the test's stops
    /// hold too few rate readings together (#1960); the words say it.
    #[serde(skip)]
    pub rate_pool: Option<ShortPool>,
}

/// A test's stops holding too few rate readings to read a ± from
/// ([`crate::confidence::NoPm::PoolShort`], or
/// [`crate::confidence::NoPm::TooFew`] where a stop holds fewer than its
/// own least): how many they hold, how many a ± needs, and the stop
/// length that would give that many (#1960).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShortPool {
    /// The readings in the noise pool: a recording's own, so the least
    /// full one's where the stops are in more than one.
    pub values: usize,
    pub needed: usize,
    pub stops: usize,
    /// Whether the stops are in one recording, and so share its pool.
    pub one_take: bool,
    pub stop_s: f64,
    /// The fewest any one stop holds.
    pub fewest: usize,
    /// The reason that binds: [`NoPm::TooFew`](crate::confidence::NoPm::TooFew)
    /// where any stop holds fewer than its own least, else
    /// [`NoPm::PoolShort`](crate::confidence::NoPm::PoolShort) (Norm on #1960).
    pub reason: crate::confidence::NoPm,
}

impl ShortPool {
    /// For `measurements` of a test's stops, each of whose rate has a ±
    /// or lacks one for too few readings
    /// ([`NoPm::PoolShort`](crate::confidence::NoPm::PoolShort) or
    /// [`NoPm::TooFew`](crate::confidence::NoPm::TooFew)): the readings
    /// they hold, in the rate's noise pool
    /// ([`crate::confidence::rate_pool_values`]), and the stop length at
    /// which each holds its own least and all of them the pool's, at any
    /// offset from the window grid. None where a rate lacks its ± for
    /// another reason, or none lacks one.
    pub fn of<'a>(
        measurements: impl IntoIterator<Item = &'a crate::session::Measurement>,
    ) -> Option<Self> {
        use crate::confidence::{rate_value_count, NoPm, MIN_NOISE_VALUES};
        let (mut short, mut few, mut fewest) = (false, false, usize::MAX);
        let (mut values, mut held) = (usize::MAX, Vec::new());
        for m in measurements {
            let c = m.confidence?;
            match (c.rate.se, c.rate.no_pm) {
                (Some(_), _) => {}
                (None, Some(NoPm::PoolShort)) => short = true,
                (None, Some(NoPm::TooFew)) => few = true,
                _ => return None,
            }
            fewest = fewest.min(rate_value_count(m.coverage.rate.windows_used));
            values = values.min(c.rate_pool_values);
            held.push(&m.recordings);
        }
        if !(short || few) {
            return None;
        }
        let stops = held.len();
        let one_take = held.iter().all(|r| *r == held[0]);
        // The pool takes every other window of the stops' windows in
        // turn, across one stop's end into the next's (Norm on #2041), so
        // its count is its own, and each stop needs the windows for its own
        // least and its share of the pool's, wherever it falls on their
        // grid. The pool is a recording's own, so stops measured in
        // recordings of their own don't fill it together (Norm on #2963).
        Some(ShortPool {
            values,
            needed: MIN_NOISE_VALUES,
            stops,
            one_take,
            stop_s: Self::stop_s(if one_take { stops } else { 1 }),
            fewest,
            reason: if few { NoPm::TooFew } else { NoPm::PoolShort },
        })
    }

    /// How long each stop is measured for a ± where `stops` of them are in
    /// one recording, seconds.
    fn stop_s(stops: usize) -> f64 {
        use crate::confidence::{rate_span_of, rate_windows_for, MIN_NOISE_VALUES, MIN_VALUES};
        let pool = rate_windows_for(MIN_NOISE_VALUES).div_ceil(stops);
        rate_span_of(rate_windows_for(MIN_VALUES).max(pool))
    }

    /// Why there is no ±, in words (Hugh on #1960): where only the pool
    /// is short, "The 8 positions hold 20 rate readings, and a ± needs 30,
    /// which 50 s measured at each position would give"; where a position
    /// holds fewer than its own least, "The 8 positions hold 16 rate
    /// readings, as few as 2 at one position. A ± needs 3 at each position
    /// and 30 in all, which 50 s measured at each position would give".
    /// Where the stops are in more than one recording (#2963): "The
    /// shortest recording holds 22 of the 30 rate readings a ± needs, which
    /// 5:05 measured at each position would give, or 50 s at each in
    /// one take".
    pub fn text(&self) -> String {
        use crate::confidence::{NoPm, MIN_VALUES};
        let length = crate::figure_text::duration_text(self.stop_s);
        let (stops, values, needed) = (self.stops, self.values, self.needed);
        if !self.one_take && values < needed {
            let one = crate::figure_text::duration_text(Self::stop_s(stops));
            return format!(
                "The shortest recording holds {values} of the {needed} rate readings a ± needs, \
                 which {length} measured at each position would give, or {one} at each in one take"
            );
        }
        match self.reason {
            NoPm::TooFew => format!(
                "The {stops} positions hold {values} rate readings, as few as {} at one \
                 position. A ± needs {MIN_VALUES} at each position and {needed} in all, which \
                 {length} measured at each position would give",
                self.fewest
            ),
            _ => format!(
                "The {stops} positions hold {values} rate readings, and a ± needs {needed}, \
                 which {length} measured at each position would give"
            ),
        }
    }
}

/// The heavy spot withheld for the band, in words: the stop's amplitude
/// near 219.5°, or, where only its ± reaches the band, the ± and "may"
/// (Norm on #1960).
pub(crate) fn null_band_line(
    angle_deg: f64,
    amplitude_deg: f64,
    reached_by_se: Option<f64>,
) -> String {
    let d = base_digits::AMPLITUDE;
    let (hour, a) = (hour_code(angle_deg), fixed_text(amplitude_deg, d));
    let null = fixed_text(NULL_AMPLITUDE_DEG, 1);
    match reached_by_se.and_then(|se| crate::figure_text::pm_text(se, d)) {
        Some(pm) => format!(
            "At {hour} the amplitude is {a} ± {pm}°, so it may be near {null}°, where poise \
             barely moves the rate. Heavy spot not stated."
        ),
        None => format!(
            "At {hour} the amplitude is {a}°, near {null}°, where poise barely moves the rate. \
             Heavy spot not stated."
        ),
    }
}

/// f(θ) = 2·J1(θ)/θ of an amplitude in degrees: how much of a small
/// swing's poise effect is left at that amplitude.
pub fn amplitude_factor(amplitude_deg: f64) -> f64 {
    factor_series(amplitude_deg.to_radians()).0
}

/// f′(θ), per degree of amplitude: how fast [`amplitude_factor`] moves,
/// which carries an amplitude's noise into the heavy-spot fit.
pub fn amplitude_factor_slope(amplitude_deg: f64) -> f64 {
    factor_series(amplitude_deg.to_radians()).1 * std::f64::consts::PI / 180.0
}

/// 2·J1(x)/x = Σ (−1)^k (x/2)^(2k) / (k!(k+1)!) and its derivative in x,
/// Σ k·c_k·q^(k−1)·(−x/2) with q = −x²/4; the terms shrink fast enough
/// over any amplitude a balance reaches.
fn factor_series(x: f64) -> (f64, f64) {
    let q = -(x * x) / 4.0;
    let (mut c, mut q_pow) = (1.0, 1.0);
    let (mut sum, mut slope) = (1.0, 0.0);
    for k in 1..60 {
        c /= k as f64 * (k + 1) as f64;
        slope += k as f64 * c * q_pow * (-x / 2.0);
        q_pow *= q;
        let term = c * q_pow;
        sum += term;
        if term.abs() < 1e-17 && k > 1 {
            break;
        }
    }
    (sum, slope)
}

/// Whether an amplitude, with its ±, may sit where poise barely moves the
/// rate: [θ − 2·SE, θ + 2·SE] widened by [`NULL_BAND_SHARE`] of θ holds
/// [`NULL_AMPLITUDE_DEG`].
pub fn in_null_band(amplitude_deg: f64, se: Option<f64>) -> bool {
    null_band_margin(amplitude_deg, se) <= 0.0
}

/// How far, degrees, an amplitude with its ± falls short of reaching
/// [`NULL_AMPLITUDE_DEG`]: |θ − 219.5| less its reach, [`CLEAR_SE`]·SE
/// and [`NULL_BAND_SHARE`] of θ; at or below 0 it is in the band. The one
/// reach [`in_null_band`] tests and the band's stop is chosen by.
pub fn null_band_margin(amplitude_deg: f64, se: Option<f64>) -> f64 {
    let se = se.filter(|s| s.is_finite()).unwrap_or(0.0).abs();
    let reach = CLEAR_SE * se + NULL_BAND_SHARE * amplitude_deg.abs();
    (amplitude_deg - NULL_AMPLITUDE_DEG).abs() - reach
}

/// The amplitudes [`in_null_band`] holds when they have no ±, degrees:
/// about 203 to 239.
pub fn null_band_deg() -> (f64, f64) {
    (
        NULL_AMPLITUDE_DEG / (1.0 + NULL_BAND_SHARE),
        NULL_AMPLITUDE_DEG / (1.0 - NULL_BAND_SHARE),
    )
}

/// What the band near [`NULL_AMPLITUDE_DEG`] means for a poise test, for
/// a pane's Info panel: why the heavy spot is not stated in it, and the
/// amplitudes outside it.
pub fn null_band_note() -> String {
    let (lo, hi) = null_band_deg();
    let d = base_digits::AMPLITUDE;
    format!(
        "Poise moves the rate least at {}° amplitude, and the other way above it, so the \
         heavy spot is not stated where any position may be between {}° and {}°. A run let \
         down below {}°, or fully wound above {}°, can show it.",
        fixed_text(NULL_AMPLITUDE_DEG, 1),
        fixed_text(lo, d),
        fixed_text(hi, d),
        fixed_text(lo, d),
        fixed_text(hi, d),
    )
}

/// The amplitude so far, for a test's banner before its first position
/// is in, with whether it sits in the band ([`in_null_band`]).
pub fn amplitude_now_text(amplitude_deg: f64, se: Option<f64>) -> String {
    let a = figure_with_pm(amplitude_deg, se, base_digits::AMPLITUDE, false);
    if in_null_band(amplitude_deg, se) {
        format!(
            "Amplitude now {a}°: near {}°, where poise barely moves the rate",
            fixed_text(NULL_AMPLITUDE_DEG, 1)
        )
    } else {
        format!("Amplitude now {a}°")
    }
}

/// An upright position's [`Point`] from its reading, with the ±s core
/// gives it. None lying flat, or with no rate.
pub fn point(position: crate::session::Position, m: &crate::session::Measurement) -> Option<Point> {
    let c = m.confidence;
    Some(Point {
        angle_deg: position.top_deg()?,
        rate_s_per_day: m.rate_s_per_day?,
        rate_se: c.and_then(|c| c.rate.se),
        amplitude_deg: m.amplitude_deg,
        amplitude_se: c.and_then(|c| c.amplitude.se),
    })
}

/// The fit a test shows over its upright readings ([`fit`]), once they
/// cover the dial ([`covers`]); before that, None, and a pane says
/// [`pending_text`] in its place. The app's Dynamic Poise pane and the
/// CLI's and MCP's session report read this one (#1473, #1474).
pub fn shown_fit<'a>(
    readings: impl IntoIterator<Item = (crate::session::Position, &'a crate::session::Measurement)>,
) -> Option<PoiseFit> {
    let (points, stops): (Vec<Point>, Vec<&crate::session::Measurement>) = readings
        .into_iter()
        .filter_map(|(p, m)| Some((point(p, m)?, m)))
        .unzip();
    if !covers(&points) {
        return None;
    }
    let mut f = fit(&points, None)?;
    // A wave with no ± because the stops together hold too few rate
    // readings says so, with what would give one (Norm on #1960).
    if let (None, Some(pool)) = (f.wave.size.se, ShortPool::of(stops)) {
        let why = Some(pool.reason);
        for t in [&mut f.wave.mean, &mut f.wave.size, &mut f.wave.peak_deg] {
            t.no_pm = why;
        }
        f.rate_pool = Some(pool);
        f.text = f.sentence();
        f.short_text = f.short();
        f.heavy_text = f.heavy_line();
    }
    Some(f)
}

/// The poise fit of one state of wind in a session ([`by_state`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StateFit {
    /// Hours after full wind, 0 at full wind; `None` where the wind was
    /// not given, as the session report's states name them.
    pub wind_h: Option<f64>,
    /// The cycled run its readings are over, in words, as the session
    /// report's state gives it; left out for any other state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    pub fit: PoiseFit,
    /// What a surface draws of it, as a plot or round a dial
    /// ([`crate::poise_picture`]).
    pub picture: crate::poise_picture::Picture,
}

impl StateFit {
    /// The state in words ([`crate::reading_text::state_words`]).
    pub fn words(&self) -> String {
        crate::reading_text::state_words(self.wind_h, self.run.as_deref())
    }
}

/// The [`shown_fit`] of each state of wind whose upright readings give
/// one, fullest first and wind not given last, the states grouped as the
/// session report's are (hours to a tenth): what a session's report says
/// of poise, in the CLI and MCP as in the app (#1473, #1474).
pub fn by_state(readings: &[crate::session::Reading]) -> Vec<StateFit> {
    use crate::session::{wind_key, wind_keys};
    wind_keys(readings)
        .into_iter()
        .filter_map(|k| {
            let at: Vec<crate::session::Reading> = readings
                .iter()
                .filter(|r| wind_key(r.wind_h) == k)
                .cloned()
                .collect();
            let fit = shown_fit(at.iter().map(|r| (r.position, &r.measurement)))?;
            Some(StateFit {
                wind_h: k.map(|k| k as f64 / 10.0),
                run: crate::session::run_of(at.iter()),
                picture: crate::poise_picture::picture(&at, Some(&fit)),
                fit,
            })
        })
        .collect()
}

/// Witschi's code of the hour nearest `deg` on the half hour: "12H" to
/// "11H", and "1H30" and so on for the 45° steps between.
pub fn hour_code(deg: f64) -> &'static str {
    crate::session::HOUR_CODES[crate::position_names::top_half_hours(deg)]
}

/// Both fits over `points`, one per upright position, taking `slope` off
/// before the heavy spot where the watch's isochronism is known. None with
/// fewer than [`MIN_POSITIONS`] or angles that cannot fix a wave.
pub fn fit(points: &[Point], slope: Option<Slope>) -> Option<PoiseFit> {
    let pts: Vec<Point> = points
        .iter()
        .copied()
        .filter(|p| p.angle_deg.is_finite() && p.rate_s_per_day.is_finite())
        .collect();
    if pts.len() < MIN_POSITIONS {
        return None;
    }
    let rates: Vec<f64> = pts.iter().map(|p| p.rate_s_per_day).collect();
    let rate_ses = all_se(pts.iter().map(|p| p.rate_se));
    let ones = vec![1.0; pts.len()];
    let wave = wave_fit(&pts, &ones, &rates, rate_ses.as_deref(), None)?;
    let (shape_cos2_s_per_day, shape_sin2_s_per_day) = shape_fit(&pts, &rates, rate_ses.as_deref());
    let amps: Option<Vec<f64>> = pts
        .iter()
        .map(|p| p.amplitude_deg.filter(|a| a.is_finite()))
        .collect();
    let amplitude_wave = amps.as_ref().and_then(|a| {
        let ses = all_se(pts.iter().map(|p| p.amplitude_se));
        wave_fit(&pts, &ones, a, ses.as_deref(), None)
    });
    let mut caveats = Vec::new();
    // The amplitude's own wave aliases into the measured wave too, so it is
    // named whether or not the heavy spot is stated; never one that reads
    // 0° ([`significant_figures`], as Norm's rule on #4436).
    if let (None, Some(w)) = (slope, amplitude_wave) {
        let reads = significant_figures(w.size.value, base_digits::AMPLITUDE) > 0;
        if let (true, Some(se)) = (clear(&w.size) && reads, w.size.se) {
            caveats.push(Caveat::AmplitudeWave {
                size_deg: w.size.value,
                se_deg: se,
            });
        }
    }
    let (heavy_spot, withheld) = match &amps {
        None => (None, Some(Withheld::NoAmplitude)),
        Some(a) => {
            let ses = rate_ses.as_deref();
            heavy_fit(&pts, a, ses, slope, &mut caveats)
        }
    };
    let flat = amps.iter().flatten().copied();
    let mut out = PoiseFit {
        positions: pts.len(),
        wave_clear: clear(&wave.size),
        wave,
        shape_cos2_s_per_day,
        shape_sin2_s_per_day,
        heavy_spot,
        withheld,
        caveats,
        amplitude_wave,
        amplitude_min_deg: flat.clone().reduce(f64::min),
        amplitude_max_deg: flat.reduce(f64::max),
        text: String::new(),
        short_text: String::new(),
        heavy_text: String::new(),
        rate_pool: None,
    };
    out.text = out.sentence();
    out.short_text = out.short();
    out.heavy_text = out.heavy_line();
    Some(out)
}

/// The stop that names the band, where any is in reach of it (#1960):
/// never the take's whole range, whose far end may be well clear of it. A
/// stop whose value is in the band comes first, nearest 219.5°; with
/// none, the stop whose ± reaches furthest past 219.5°
/// ([`null_band_margin`]), so the words name the reason that binds (Norm
/// on #1960).
pub(crate) fn null_band_stop(pts: &[Point], amps: &[f64]) -> Option<Withheld> {
    let reach = |p: &Point, a: f64| {
        let in_value = in_null_band(a, None);
        // Values in the band before any ±-only stop, nearest 219.5°; then
        // the ± stops by their margin, the one reach the band is tested by.
        let by = if in_value {
            (a - NULL_AMPLITUDE_DEG).abs()
        } else {
            null_band_margin(a, p.amplitude_se)
        };
        (!in_value, by)
    };
    let (p, &a) = pts
        .iter()
        .zip(amps)
        .filter(|(p, &a)| in_null_band(a, p.amplitude_se))
        .min_by(|x, y| {
            let (kx, ky) = (reach(x.0, *x.1), reach(y.0, *y.1));
            kx.0.cmp(&ky.0).then(kx.1.total_cmp(&ky.1))
        })?;
    Some(Withheld::NullBand {
        angle_deg: p.angle_deg,
        amplitude_deg: a,
        reached_by_se: (!in_null_band(a, None)).then_some(p.amplitude_se).flatten(),
    })
}

/// The heavy spot, or why it is withheld; any caveat on it goes into
/// `caveats`.
fn heavy_fit(
    pts: &[Point],
    amps: &[f64],
    rate_ses: Option<&[f64]>,
    slope: Option<Slope>,
    caveats: &mut Vec<Caveat>,
) -> (Option<Wave>, Option<Withheld>) {
    if let Some(why) = null_band_stop(pts, amps) {
        return (None, Some(why));
    }
    let input = heavy_input(pts, amps, rate_ses, slope);
    if let Some(s) = slope {
        caveats.push(Caveat::IsochronismRemoved {
            slope: s,
            amplitude_se: input.carried,
        });
    }
    let f: Vec<f64> = amps.iter().map(|&a| amplitude_factor(a)).collect();
    let common = slope.map(|s| (input.lever.as_slice(), s.se));
    let fitted = wave_fit(pts, &f, &input.rates, input.ses.as_deref(), common);
    match fitted {
        Some(w) if w.size.se.is_none() => (None, Some(Withheld::NoSe)),
        Some(w) if !clear(&w.size) => (None, Some(Withheld::WithinNoise)),
        Some(w) => (Some(w), None),
        None => (None, Some(Withheld::NoFit)),
    }
}

/// One test's rates and ±s as the heavy-spot fit takes them: the rates
/// with any slope taken off ([`slope_off`]), the lever it was taken off
/// by, and each rate's ± widened by the slope's share (s·SE_θ,
/// [`slope_carried`]) and then by the amplitude's noise through f
/// ([`factor_widened`], from a first fit at the measured amplitudes).
/// The one rule [`heavy_fit`] and the trial correction
/// ([`crate::poise_correction`]) both fit by.
pub(crate) struct HeavyInput {
    pub rates: Vec<f64>,
    pub lever: Vec<f64>,
    /// The ±s the heavy spot is fitted with, none where a rate lacks one.
    pub ses: Option<Vec<f64>>,
    /// Whether the slope's share of each rate's ± was carried (every
    /// amplitude had a ±).
    pub carried: bool,
}

pub(crate) fn heavy_input(
    pts: &[Point],
    amps: &[f64],
    rate_ses: Option<&[f64]>,
    slope: Option<Slope>,
) -> HeavyInput {
    let mut rates: Vec<f64> = pts.iter().map(|p| p.rate_s_per_day).collect();
    let lever = slope_off(amps, &mut rates, slope);
    let carried = match (slope, rate_ses) {
        (Some(s), Some(r)) => slope_carried(pts, r, s),
        _ => None,
    };
    let ses = carried.as_deref().or(rate_ses);
    let f: Vec<f64> = amps.iter().map(|&a| amplitude_factor(a)).collect();
    let common = slope.map(|s| (lever.as_slice(), s.se));
    let first = wave_fit(pts, &f, &rates, ses, common);
    // Plugged in from the first fit, then fitted once more.
    let widened = match (&first, ses) {
        (Some(w), Some(r)) => factor_widened(pts, amps, r, |p| {
            (
                w.size.value,
                (p.angle_deg - w.peak_deg.value).to_radians().cos(),
            )
        }),
        _ => None,
    };
    HeavyInput {
        ses: widened.or_else(|| ses.map(<[f64]>::to_vec)),
        carried: carried.is_some(),
        rates,
        lever,
    }
}

/// The mean of the amplitudes, degrees: the centre each lever is taken
/// from.
pub(crate) fn mean_amplitude(amps: &[f64]) -> f64 {
    amps.iter().sum::<f64>() / amps.len() as f64
}

/// Takes a known isochronism off `rates`, s·(θ_i − mean θ), and returns
/// the lever θ_i − mean θ, the one rule [`heavy_fit`] and the two-test
/// comparison ([`crate::poise_compare`], each test about its own mean)
/// both use. Without a slope the rates are left as they are.
pub(crate) fn slope_off(amps: &[f64], rates: &mut [f64], slope: Option<Slope>) -> Vec<f64> {
    let mean = mean_amplitude(amps);
    let lever: Vec<f64> = amps.iter().map(|a| a - mean).collect();
    if let Some(s) = slope {
        for (r, d) in rates.iter_mut().zip(&lever) {
            *r -= s.s_per_day_per_deg * d;
        }
    }
    lever
}

/// Taking s·(θ_i − mean θ) off puts each amplitude's own noise into its
/// rate: s·SE_θi, separate at each position, so it widens that rate's ±
/// `ses`. None where a position's amplitude has no ±.
pub(crate) fn slope_carried(pts: &[Point], ses: &[f64], s: Slope) -> Option<Vec<f64>> {
    pts.iter()
        .zip(ses)
        .map(|(p, se)| p.amplitude_se.map(|a| se.hypot(s.s_per_day_per_deg * a)))
        .collect()
}

/// f(θ̂) carries the amplitude's noise into the regressor: the heavy
/// spot's wave at the position from a first fit, Û·cos(α_i − ψ̂) given
/// by `wave(p)` as (Û, cos(α_i − ψ̂)), times f′(θ_i)·SE_θi, separate at
/// each position, widens that rate's ± `ses`. None where a position's
/// amplitude has no ±.
pub(crate) fn factor_widened(
    pts: &[Point],
    amps: &[f64],
    ses: &[f64],
    wave: impl Fn(&Point) -> (f64, f64),
) -> Option<Vec<f64>> {
    pts.iter()
        .zip(amps)
        .zip(ses)
        .map(|((p, &a), se)| {
            let (size, off) = wave(p);
            let e = size * amplitude_factor_slope(a) * off;
            p.amplitude_se.map(|sa| se.hypot(e * sa))
        })
        .collect()
}

/// Every standard error, or none if any is missing or not positive.
pub(crate) fn all_se(ses: impl Iterator<Item = Option<f64>>) -> Option<Vec<f64>> {
    ses.map(|s| s.filter(|s| s.is_finite() && *s > 0.0))
        .collect()
}

/// y = m + scale_i·(a·cos α_i + b·sin α_i), weighted by 1/se² where every
/// point has one: the wave's mean, size √(a² + b²) and peak angle.
/// The covariance is widened where the points scatter further from the
/// wave than their ±s allow ([`widen_by_scatter`]). `common` is an error
/// shared by every point, σ·d_i (a slope's ± times each point's lever d):
/// σ²·g·gᵀ is added after that, as it moves every point together and is no
/// scatter, g the fit's response to d, and the weights stay the points' own.
fn wave_fit(
    pts: &[Point],
    scale: &[f64],
    y: &[f64],
    ses: Option<&[f64]>,
    common: Option<(&[f64], f64)>,
) -> Option<Wave> {
    let rows: Vec<Vec<f64>> = pts
        .iter()
        .zip(scale)
        .map(|(p, k)| {
            let t = p.angle_deg.to_radians();
            vec![1.0, k * t.cos(), k * t.sin()]
        })
        .collect();
    let (beta, mut cov) = wls(&rows, y, ses)?;
    widen_by_scatter(cov.as_mut(), &rows, y, &beta, ses);
    if let (Some(c), Some((d, sigma))) = (cov.as_mut(), common) {
        add_common(&rows, ses, c, d, sigma)?;
    }
    let (a, b) = (beta[1], beta[2]);
    let turn = cov
        .as_ref()
        .map(|c| [[c[1][1], c[1][2]], [c[2][1], c[2][2]]]);
    let (size, peak_deg) = turn_of(a, b, turn);
    Some(Wave {
        mean: Term {
            value: beta[0],
            se: cov.as_ref().map(|c| c[0][0].max(0.0).sqrt()),
            no_pm: None,
        },
        size,
        peak_deg,
    })
}

/// Widens a fit's covariance by χ² ÷ (points − unknowns) where that is over
/// 1 (Norm 263 on #4359), so its ±s by the root of it: the points then lie
/// further from the fit than their own ±s allow. A stop's ± knows only the
/// scatter inside the stop, and a rate also wanders from one stop to the
/// next. With no point to spare there is nothing to judge by, and nothing
/// is widened.
///
/// A real twice-round wave counts as scatter about the once-round one, and
/// widens its ± too: the safe side. An error new at every stop, such as a
/// watch that settles a little differently each time, is allowed for only
/// roughly, as the few points to spare know its size only roughly.
fn widen_by_scatter(
    cov: Option<&mut Matrix>,
    rows: &[Vec<f64>],
    y: &[f64],
    beta: &[f64],
    ses: Option<&[f64]>,
) {
    let (Some(cov), Some(ses)) = (cov, ses) else {
        return;
    };
    let spare = rows.len().saturating_sub(beta.len());
    if spare == 0 {
        return;
    }
    let over = chi2(rows, y, beta, ses) / spare as f64;
    if over > 1.0 {
        cov.iter_mut().flatten().for_each(|v| *v *= over);
    }
}

/// Adds an error shared by every point, σ·d_i, to a fit's covariance:
/// σ²·g·gᵀ, g the fit of `d` on the same `rows` and weights. None where
/// that fit cannot be solved.
pub(crate) fn add_common(
    rows: &[Vec<f64>],
    ses: Option<&[f64]>,
    cov: &mut Matrix,
    d: &[f64],
    sigma: f64,
) -> Option<()> {
    let (g, _) = wls(rows, d, ses)?;
    for (i, row) in cov.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v += sigma * sigma * g[i] * g[j];
        }
    }
    Some(())
}

/// The size √(a² + b²) and peak angle (degrees 0 to 360) of a once-round
/// pair a·cos α + b·sin α, each with its ± from `cov`, the pair's 2 × 2
/// covariance, where there is one: the one place a wave's size and angle
/// ± are read, for [`wave_fit`] and the two-test comparison
/// ([`crate::poise_compare`]).
pub(crate) fn turn_of(a: f64, b: f64, cov: Option<[[f64; 2]; 2]>) -> (Term, Term) {
    let size = a.hypot(b);
    let (size_se, peak_se) = match &cov {
        Some(c) if size > 0.0 => {
            let quad = |g: [f64; 2]| {
                (g[0] * g[0] * c[0][0] + 2.0 * g[0] * g[1] * c[0][1] + g[1] * g[1] * c[1][1])
                    .max(0.0)
                    .sqrt()
            };
            // The angle by test inversion: under a true direction the
            // estimate's part across it is N(0, σ⊥²) whatever the size, so
            // the 95% half-width is asin(1.96·σ⊥/size); shown as one SE.
            let across = quad([-b / size, a / size]);
            let half = (Z95 * across / size).min(1.0).asin();
            (
                Some(quad([a / size, b / size])),
                Some(half.to_degrees() / Z95),
            )
        }
        _ => (None, None),
    };
    let term = |value, se| Term {
        value,
        se,
        no_pm: None,
    };
    (
        term(size, size_se),
        term(b.atan2(a).to_degrees().rem_euclid(360.0), peak_se),
    )
}

/// The twice-round terms, fitted beside the once-round wave: cos 2α where
/// the positions leave room for a fourth unknown, sin 2α where they leave
/// room for one more, each only where it is not zero at every position
/// (sin 2α is, at 90° steps). Their ±s are widened by their own fit's
/// scatter ([`widen_by_scatter`]).
fn shape_fit(pts: &[Point], y: &[f64], ses: Option<&[f64]>) -> (Option<Term>, Option<Term>) {
    let n = pts.len();
    let col = |f: fn(f64) -> f64| -> Vec<f64> {
        pts.iter()
            .map(|p| f(2.0 * p.angle_deg.to_radians()))
            .collect()
    };
    let readable = |c: &[f64]| c.iter().map(|x| x * x).sum::<f64>() > 1e-9 * n as f64;
    let (c2, s2) = (col(f64::cos), col(f64::sin));
    let use_c2 = n > MIN_POSITIONS && readable(&c2);
    let use_s2 = n > MIN_POSITIONS + usize::from(use_c2) && readable(&s2);
    if !use_c2 && !use_s2 {
        return (None, None);
    }
    let rows: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let t = pts[i].angle_deg.to_radians();
            let mut r = vec![1.0, t.cos(), t.sin()];
            r.extend(use_c2.then_some(c2[i]));
            r.extend(use_s2.then_some(s2[i]));
            r
        })
        .collect();
    let Some((beta, mut cov)) = wls(&rows, y, ses) else {
        return (None, None);
    };
    widen_by_scatter(cov.as_mut(), &rows, y, &beta, ses);
    let term = |k: usize| Term {
        value: beta[k],
        se: cov.as_ref().map(|c| c[k][k].max(0.0).sqrt()),
        no_pm: None,
    };
    let c2_term = use_c2.then(|| term(3));
    let s2_term = use_s2.then(|| term(3 + usize::from(use_c2)));
    (c2_term, s2_term)
}

pub(crate) type Matrix = Vec<Vec<f64>>;

/// The weighted sum of squared residuals of `y` about the fit `beta` on
/// `rows`, each residual in its own ± `ses`: the χ² every poise fit is
/// judged by.
pub(crate) fn chi2(rows: &[Vec<f64>], y: &[f64], beta: &[f64], ses: &[f64]) -> f64 {
    rows.iter()
        .zip(y)
        .zip(ses)
        .map(|((r, y), se)| {
            let e = y - r.iter().zip(beta).map(|(x, b)| x * b).sum::<f64>();
            (e / se).powi(2)
        })
        .sum()
}

/// Least squares of `y` on `rows` by core's one solve
/// ([`dsp::least_squares_cov`]): weighted by 1/se² with `ses`, with the
/// covariance (XᵀWX)⁻¹; unweighted and with no covariance without. Rows
/// of 3, 4 or 5 columns, as the wave and its twice-round check take, and 4
/// or 6, as the two-test comparison's joint and separate fits take
/// ([`crate::poise_compare`]).
pub(crate) fn wls(
    rows: &[Vec<f64>],
    y: &[f64],
    ses: Option<&[f64]>,
) -> Option<(Vec<f64>, Option<Matrix>)> {
    let k = rows.first()?.len();
    if rows.len() < k {
        return None;
    }
    let w: Vec<f64> = (0..rows.len())
        .map(|i| ses.map_or(1.0, |s| 1.0 / (s[i] * s[i])))
        .collect();
    let (beta, cov) = match k {
        3 => fixed::<3>(rows, y, &w)?,
        4 => fixed::<4>(rows, y, &w)?,
        5 => fixed::<5>(rows, y, &w)?,
        6 => fixed::<6>(rows, y, &w)?,
        _ => return None,
    };
    Some((beta, ses.map(|_| cov)))
}

/// [`wls`] at `N` columns. A pivot under 1e-10 of the summed weights is
/// taken as singular: every column is a cosine, a sine or 1.
fn fixed<const N: usize>(rows: &[Vec<f64>], y: &[f64], w: &[f64]) -> Option<(Vec<f64>, Matrix)> {
    let tiny = 1e-10 * w.iter().sum::<f64>();
    let it = rows
        .iter()
        .zip(y)
        .zip(w)
        .map(|((r, &y), &w)| (std::array::from_fn(|i| r[i]), y, w));
    let (x, cov) = dsp::least_squares_cov::<N>(it, tiny)?;
    Some((x.to_vec(), cov.iter().map(|r| r.to_vec()).collect()))
}

impl PoiseFit {
    /// The fit in words: the measured wave, its twice-round check and the
    /// amplitude, then the heavy spot or why it is not given, and any
    /// caveat on it.
    pub fn sentence(&self) -> String {
        self.sentence_with(true)
    }

    /// [`PoiseFit::sentence`] for beside [`null_band_note`], as a pane's
    /// Info panel shows them: without its sentence on 219.5°, which the
    /// note gives, so each fact is said once.
    pub fn sentence_beside_note(&self) -> String {
        self.sentence_with(false)
    }

    /// The sentence, with its closing word on 219.5° where the heavy spot
    /// is not stated when `explain`.
    fn sentence_with(&self, explain: bool) -> String {
        let rate = |t: &Term, signed| figure_with_pm(t.value, t.se, base_digits::RATE, signed);
        let w = &self.wave;
        let mut s = format!(
            "Once-round wave over {} upright positions: {} s/d each way",
            self.positions,
            rate(&w.size, false),
        );
        s.push_str(&match (clear(&w.size), w.size.se.is_some()) {
            (true, _) => format!(
                ", fastest at {}° (nearest {} at the top).",
                figure_with_pm(w.peak_deg.value, w.peak_deg.se, 0, false),
                hour_code(w.peak_deg.value),
            ),
            (false, true) => ", not clear of the noise, so no fastest hour.".into(),
            (false, false) => match &self.rate_pool {
                Some(p) => format!(", with no ±, so no fastest hour. {}.", p.text()),
                None => ", with no ±, so no fastest hour.".into(),
            },
        });
        let shape: Vec<String> = [
            ("cos 2α", &self.shape_cos2_s_per_day),
            ("sin 2α", &self.shape_sin2_s_per_day),
        ]
        .iter()
        .filter_map(|(name, t)| t.as_ref().map(|t| format!("{name} {} s/d", rate(t, true))))
        .collect();
        if !shape.is_empty() {
            s.push_str(&format!(" Twice-round terms: {}.", shape.join(", ")));
        }
        if let Some(range) = self.amplitude_range() {
            s.push_str(&format!(" Amplitude {range}°."));
        }
        s.push(' ');
        s.push_str(&self.heavy_line());
        if self.heavy_spot.is_some() {
            s.push_str(
                " The heavy spot is from the fit at each position's own amplitude, so it rests \
                 on the lift angle.",
            );
        } else if explain {
            s.push_str(&format!(
                " Poise moves the rate least at {}° amplitude, and the other way above it.",
                fixed_text(NULL_AMPLITUDE_DEG, 1)
            ));
        }
        s
    }

    /// The second line: the heavy spot, or why it is not stated, then
    /// any caveat on it. Inferred, where the title line is measured.
    pub fn heavy_line(&self) -> String {
        let mut s = self.heavy_spot_line();
        let caveats = self.caveat_line();
        if !caveats.is_empty() {
            s.push(' ');
            s.push_str(&caveats);
        }
        s
    }

    /// The heavy spot, or why it is not stated, alone: the
    /// [`PoiseFit::heavy_line`] without its caveats.
    pub fn heavy_spot_line(&self) -> String {
        match (&self.heavy_spot, self.withheld) {
            (Some(h), _) => {
                let (hour, deg) = spot_at(&h.peak_deg);
                format!("Heavy spot hangs lowest with {hour} at the top ({deg}°).")
            }
            (
                None,
                Some(Withheld::NullBand {
                    angle_deg,
                    amplitude_deg,
                    reached_by_se,
                }),
            ) => null_band_line(angle_deg, amplitude_deg, reached_by_se),
            (None, Some(Withheld::NoAmplitude)) => {
                "Heavy spot not stated: a position has no amplitude.".into()
            }
            (None, Some(Withheld::WithinNoise)) => {
                "Heavy spot not stated: its wave is not clear of the noise.".into()
            }
            (None, Some(Withheld::NoSe)) => "Heavy spot not stated: no ± to test it by.".into(),
            (None, _) => "Heavy spot not stated.".into(),
        }
    }

    /// The heavy spot as the pane's facts box gives it, a name and a
    /// value: ("Heavy spot", "6H at the top, 180 ± 12°"), or "Not stated"
    /// where it is withheld; why, and any caveat, are in
    /// [`PoiseFit::sentence`] (Hugh on #1537).
    pub fn heavy_spot_row(&self) -> (String, String) {
        let value = match &self.heavy_spot {
            Some(h) => {
                let (hour, deg) = spot_at(&h.peak_deg);
                format!("{hour} at the top, {deg}°")
            }
            None => "Not stated".into(),
        };
        ("Heavy spot".into(), value)
    }

    /// The caveats on the heavy spot in words, one after another, or
    /// nothing.
    pub fn caveat_line(&self) -> String {
        let words: Vec<String> = self.caveats.iter().map(caveat_text).collect();
        words.join(" ")
    }

    /// The fit in one line: the wave's size, the hour nearest its peak,
    /// and the amplitude it was read at.
    pub fn short(&self) -> String {
        let mut s = format!("Once-round wave: {}", self.wave_words());
        if let Some(range) = self.amplitude_range() {
            s.push_str(&format!(" · at {range}°"));
        }
        s
    }

    /// The wave's line where two tests are drawn together (#2672, Hugh
    /// 79's spec): its amplitude range first, as the two waves are told
    /// apart by it, "At 156–176°: 6.9 ± 0.4 s/d each way, fastest near
    /// 12H30 at the top"; [`PoiseFit::short`]'s lead where no amplitude
    /// is known.
    pub fn wave_line(&self) -> String {
        match self.amplitude_range() {
            Some(range) => format!("At {range}°: {}", self.wave_words()),
            None => format!("Once-round wave: {}", self.wave_words()),
        }
    }

    /// The wave's size each way and its fastest hour, or why that is not
    /// given: what [`PoiseFit::short`] and [`PoiseFit::wave_line`] share.
    fn wave_words(&self) -> String {
        let size = &self.wave.size;
        let mut s = format!(
            "{} s/d each way",
            figure_with_pm(size.value, size.se, base_digits::RATE, false),
        );
        s.push_str(&match (clear(size), size.se.is_some()) {
            (true, _) => format!(
                ", fastest near {} at the top",
                hour_code(self.wave.peak_deg.value)
            ),
            (false, true) => ", not clear of the noise".into(),
            (false, false) => ", no ±".into(),
        });
        s
    }

    /// The amplitude range as text, "159–186", or one figure when both
    /// ends round alike.
    fn amplitude_range(&self) -> Option<String> {
        Some(range_text(self.amplitude_min_deg?, self.amplitude_max_deg?))
    }

    /// The measured wave's fastest point, (angle 0–360°, rate s/d): where
    /// a picture draws its fastest line to.
    pub fn fastest(&self) -> (f64, f64) {
        let w = &self.wave;
        (
            w.peak_deg.value.rem_euclid(360.0),
            w.mean.value + w.size.value,
        )
    }

    /// The measured wave's slowest point, (angle 0–360°, rate s/d): half
    /// way round from [`PoiseFit::fastest`], where a picture's labels sit
    /// clear of the wave.
    pub fn slowest(&self) -> (f64, f64) {
        let w = &self.wave;
        (
            (w.peak_deg.value + 180.0).rem_euclid(360.0),
            w.mean.value - w.size.value,
        )
    }

    /// The measured wave at `steps` + 1 evenly spaced angles from 0° to
    /// 360°, (angle, rate s/d): the one source of the drawn curve, on a
    /// line or round a dial.
    pub fn curve(&self, steps: usize) -> Vec<(f64, f64)> {
        let steps = steps.max(1);
        let w = &self.wave;
        (0..=steps)
            .map(|i| {
                let deg = 360.0 * i as f64 / steps as f64;
                let r = w.mean.value + w.size.value * (deg - w.peak_deg.value).to_radians().cos();
                (deg, r)
            })
            .collect()
    }
}

/// An amplitude range as text, "159–186", or one figure when both ends
/// round alike: the fit's words, and a two-test table's headings
/// ([`crate::poise_picture::amplitude_heading`]).
pub fn range_text(lo_deg: f64, hi_deg: f64) -> String {
    let d = base_digits::AMPLITUDE;
    let (lo, hi) = (fixed_text(lo_deg, d), fixed_text(hi_deg, d));
    if lo == hi {
        lo
    } else {
        format!("{lo}–{hi}")
    }
}

/// Where the heavy spot whose bearing is `peak` hangs lowest: the hour at the top, and its
/// bearing in degrees with its ±, as [`PoiseFit::heavy_spot_line`] and
/// [`PoiseFit::heavy_spot_row`] both write them.
pub(crate) fn spot_at(peak: &Term) -> (&'static str, String) {
    (
        hour_code(peak.value),
        figure_with_pm(peak.value, peak.se, 0, false),
    )
}

pub(crate) fn caveat_text(c: &Caveat) -> String {
    match c {
        Caveat::AmplitudeWave { size_deg, se_deg } => format!(
            "Amplitude also changes once round, {}° each way, so part of the wave may be \
             isochronism.",
            figure_with_pm(*size_deg, Some(*se_deg), base_digits::AMPLITUDE, false)
        ),
        Caveat::IsochronismRemoved {
            slope,
            amplitude_se,
        } => format!(
            "Corrected for isochronism, {} s/d per degree{}.",
            figure_with_pm(
                slope.s_per_day_per_deg,
                Some(slope.se),
                base_digits::SLOPE,
                true
            ),
            if *amplitude_se {
                ""
            } else {
                "; an amplitude has no ±, so its share of the correction's ± is not carried"
            }
        ),
    }
}

#[cfg(test)]
#[path = "poise_tests.rs"]
mod tests;
