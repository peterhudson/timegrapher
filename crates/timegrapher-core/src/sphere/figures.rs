//! What a whole-sphere Positions Test measured (#3064; math rulings there):
//! the watch's drift, each position's rate with its ±, which positions go
//! round a third time, the averages, and the smooth fill between the
//! positions. Live and opened again, a test's figures all come from
//! [`SphereList::figures`] on its readings.

use super::{dot, shares, Row, SphereList};
use crate::dsp::{mean_of, median, solve_sized};
use crate::session::Position;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// One visit to a position that gave a rate. A visit that gave none is
/// left out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reading {
    /// The position, an index into [`SphereList::stops`].
    pub(crate) position: usize,
    /// The middle of the sound it was read from, in seconds from any one
    /// moment.
    pub(crate) at_s: f64,
    pub(crate) rate_s_per_day: f64,
}

/// Positions read twice or more that the drift and the ± need: ten give
/// the ± to about a quarter of itself (math ruling on #3064).
pub(crate) const REPEATS_MIN: usize = 10;

/// A position goes round a third time when its two rates differ by more
/// than this many times the test's median difference...
const THIRD_VISIT_MEDIANS: f64 = 3.0;
/// ...and by more than this, s/d, so that a very steady watch isn't sent
/// round again for nothing (math ruling on #3064).
const THIRD_VISIT_S_PER_DAY: f64 = 1.0;

/// The colour scale's ends are at least this many ± of a position visited
/// twice from its middle: nearer, noise alone would show strong colours
/// (math ruling on #3064).
const SCALE_SES: f64 = 5.0;
/// The same before the test has a ±, s/d (math ruling on #3064).
const SCALE_NO_SE_S_PER_DAY: f64 = 5.0;

/// A steady change of the watch's rate over the test, in s/d an hour.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Drift {
    pub(crate) per_hour: f64,
    pub(crate) se: f64,
}

/// A position's rate, s/d: the mean of its visits, the drift taken off.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PositionRate {
    pub(crate) rate_s_per_day: f64,
    /// The spread of one reading over the whole test, divided by the
    /// square root of this position's readings. `None` where the test has
    /// no drift ([`SphereFigures::drift`]).
    pub(crate) se: Option<f64>,
}

/// A test's figures, from the readings it has so far.
// The pictures (#3064) draw with the middle and the scale.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone)]
pub(crate) struct SphereFigures {
    /// Taken off every rate, to the mean time of the readings. `None`
    /// with fewer than [`REPEATS_MIN`] positions read twice: then nothing
    /// is taken off.
    pub(crate) drift: Option<Drift>,
    /// Each position's rate in [`SphereList::stops`]' order, `None` where
    /// it has no reading.
    pub(crate) positions: Vec<Option<PositionRate>>,
    /// The middle of the colour scale, and what the fill falls back to far
    /// from any reading: the average over the sphere of the positions read,
    /// however few. `None` with no reading.
    pub(crate) middle: Option<f64>,
    /// The average over the sphere, s/d: each position by its tile's share
    /// of the sphere, the tiles drawn among the positions read. `None`
    /// until [`SphereFigures::needed`] are.
    pub(crate) sphere: Option<f64>,
    /// The average of the usual six positions, each counting the same;
    /// `None` until all six are read.
    pub(crate) usual_six: Option<f64>,
    /// The fastest position read less the slowest, s/d; `None` with fewer
    /// than two.
    pub(crate) largest_difference: Option<f64>,
    /// How far the colour scale's ends are from its middle, whole s/d.
    pub(crate) scale: f64,
}

/// The rates with the drift fitted beside them.
struct Fitted {
    drift: Option<Drift>,
    /// The spread of one reading about its position's rate, s/d.
    spread: Option<f64>,
    /// The mean time of the readings, s.
    middle_s: f64,
}

impl Fitted {
    /// One straight line in time and a rate for each of `n` positions, by
    /// least squares. Each position's own rate drops out when its readings
    /// are taken from their mean, which leaves the line alone.
    fn new(readings: &[Reading], n: usize) -> Self {
        let mut visits = vec![Vec::new(); n];
        for r in readings {
            visits[r.position].push((r.at_s, r.rate_s_per_day));
        }
        let middle_s = mean_of(readings.iter().map(|r| r.at_s)).unwrap_or(0.0);
        let repeated = visits.iter().filter(|v| v.len() > 1).count();
        let none = Fitted {
            drift: None,
            spread: None,
            middle_s,
        };
        if repeated < REPEATS_MIN {
            return none;
        }
        let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
        for v in &visits {
            let at = mean_of(v.iter().map(|r| r.0)).unwrap_or(0.0);
            let rate = mean_of(v.iter().map(|r| r.1)).unwrap_or(0.0);
            for (t, y) in v {
                let (x, y) = ((t - at) / HOUR_S, y - rate);
                sxx += x * x;
                sxy += x * y;
                syy += y * y;
            }
        }
        if sxx <= 0.0 {
            return none;
        }
        let per_hour = sxy / sxx;
        let read = visits.iter().filter(|v| !v.is_empty()).count();
        let spare = readings.len() - read - 1;
        let spread = ((syy - per_hour * sxy).max(0.0) / spare as f64).sqrt();
        Fitted {
            drift: Some(Drift {
                per_hour,
                se: spread / sxx.sqrt(),
            }),
            spread: Some(spread),
            middle_s,
        }
    }

    /// A reading's rate with the drift taken off.
    fn rate(&self, r: &Reading) -> f64 {
        let drift = self.drift.map_or(0.0, |d| d.per_hour);
        r.rate_s_per_day - drift * (r.at_s - self.middle_s) / HOUR_S
    }

    /// Each position's rates in the order read, the drift taken off.
    fn rates(&self, readings: &[Reading], n: usize) -> Vec<Vec<f64>> {
        let mut rates = vec![Vec::new(); n];
        for r in readings {
            rates[r.position].push(self.rate(r));
        }
        rates
    }
}

const HOUR_S: f64 = 3600.0;

impl SphereList {
    /// The figures of a test over this list that has `readings`.
    pub(crate) fn figures(&self, readings: &[Reading]) -> SphereFigures {
        let n = self.first.len();
        let fitted = Fitted::new(readings, n);
        let positions: Vec<Option<PositionRate>> = fitted
            .rates(readings, n)
            .into_iter()
            .map(|v| {
                Some(PositionRate {
                    rate_s_per_day: mean_of(v.iter().copied())?,
                    se: fitted.spread.map(|s| s / (v.len() as f64).sqrt()),
                })
            })
            .collect();
        let rates: Vec<Option<f64>> = (positions.iter())
            .map(|p| p.map(|p| p.rate_s_per_day))
            .collect();
        let middle = self.average(&rates);
        let read = positions.iter().flatten().count();
        let usual: Option<Vec<f64>> = self
            .first
            .iter()
            .zip(&positions)
            .filter(|(row, _)| matches!(row, Row::Named(p) if Position::ALL.contains(p)))
            .map(|(_, p)| p.map(|p| p.rate_s_per_day))
            .collect();
        let rates: Vec<f64> = rates.into_iter().flatten().collect();
        SphereFigures {
            drift: fitted.drift,
            middle,
            sphere: middle.filter(|_| read >= needed(n)),
            usual_six: usual.and_then(|v| mean_of(v.into_iter())),
            largest_difference: largest_difference(&rates),
            scale: scale(&positions, middle, fitted.spread),
            positions,
        }
    }

    /// The positions to visit a third time, in [`SphereList::stops`]'
    /// order: those with fewer than two readings, and those whose two
    /// rates differ by too much ([`THIRD_VISIT_MEDIANS`],
    /// [`THIRD_VISIT_S_PER_DAY`]), the drift taken off. Asked once, with
    /// the `readings` of the two rounds: no position goes a fourth time.
    /// Where too few positions were read twice for a drift, only those
    /// with fewer than two readings go.
    pub(crate) fn third_visits(&self, readings: &[Reading]) -> Vec<usize> {
        let n = self.first.len();
        let fitted = Fitted::new(readings, n);
        let apart: Vec<Option<f64>> = fitted
            .rates(readings, n)
            .iter()
            .map(|v| match v[..] {
                [a, b, ..] => Some((a - b).abs()),
                _ => None,
            })
            .collect();
        let typical = median(&mut apart.iter().copied().flatten().collect::<Vec<_>>());
        let limit = (THIRD_VISIT_MEDIANS * typical).max(THIRD_VISIT_S_PER_DAY);
        (0..n)
            .filter(|&i| apart[i].is_none_or(|d| fitted.drift.is_some() && d > limit))
            .collect()
    }

    /// The average over the sphere of a figure of each position, those
    /// that gave it: where one didn't, its neighbours' tiles take its place
    /// (math ruling on #3064: leaving its share out is off by about twice
    /// as much).
    pub(super) fn average(&self, positions: &[Option<f64>]) -> Option<f64> {
        let gave: Vec<bool> = positions.iter().map(Option::is_some).collect();
        let shares = self.shares_of(&gave);
        let read: Vec<f64> = positions.iter().copied().flatten().collect();
        (!read.is_empty()).then(|| shares.iter().zip(&read).map(|(s, r)| s * r).sum())
    }

    /// The share of the sphere of each position that `gave` a figure, among
    /// those alone. Each set is counted once: a table on show asks every
    /// time it is drawn.
    fn shares_of(&self, gave: &[bool]) -> Arc<[f64]> {
        static COUNTED: Mutex<BTreeMap<Vec<bool>, Arc<[f64]>>> = Mutex::new(BTreeMap::new());
        let mut counted = COUNTED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(shares) = counted.get(gave) {
            return shares.clone();
        }
        let sides = self.sides().into_iter().zip(gave);
        let sides: Vec<_> = sides.filter(|(_, gave)| **gave).map(|s| s.0).collect();
        let of: Arc<[f64]> = shares(&sides).into();
        counted.insert(gave.to_vec(), of.clone());
        of
    }

    /// The smooth fill between the positions read; `None` with no reading.
    // The pictures (#3064) draw with it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn fill(&self, figures: &SphereFigures) -> Option<Fill> {
        let middle = figures.middle?;
        let width = FILL_WIDTH / (self.first.len() as f64).sqrt();
        let (sides, off): (Vec<_>, Vec<_>) = self
            .sides()
            .into_iter()
            .zip(&figures.positions)
            .filter_map(|(side, p)| Some((side, (*p)?.rate_s_per_day - middle)))
            .unzip();
        let n = sides.len();
        let mut near: Vec<f64> = sides
            .iter()
            .flat_map(|&a| sides.iter().map(move |&b| nearness(a, b, width)))
            .collect();
        for i in 0..n {
            near[i * n + i] += FILL_EASE;
        }
        let weights = solve_sized(near, off, n);
        Some(Fill {
            spots: sides.into_iter().zip(weights).collect(),
            middle,
            width,
        })
    }
}

/// How many of a test's `n` positions have to be read for its average over
/// the sphere: nine in ten (math ruling on #3064), 24 of 26, 45 of 50 and
/// 90 of 100.
pub(crate) fn needed(n: usize) -> usize {
    (9 * n).div_ceil(10)
}

/// The largest of `rates` less the smallest; none of fewer than two.
pub(super) fn largest_difference(rates: &[f64]) -> Option<f64> {
    let fastest = rates.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let slowest = rates.iter().copied().fold(f64::INFINITY, f64::min);
    (rates.len() > 1).then_some(fastest - slowest)
}

/// [`SphereFigures::scale`]: as far as the furthest rate from `middle`, but
/// no nearer than [`SCALE_SES`] ± of a position visited twice, or
/// [`SCALE_NO_SE_S_PER_DAY`] before there is a ±, rounded up to whole s/d.
fn scale(positions: &[Option<PositionRate>], middle: Option<f64>, spread: Option<f64>) -> f64 {
    let middle = middle.unwrap_or(0.0);
    let least = spread.map_or(SCALE_NO_SE_S_PER_DAY, |s| SCALE_SES * s / 2f64.sqrt());
    positions
        .iter()
        .flatten()
        .map(|p| (p.rate_s_per_day - middle).abs())
        .fold(least, f64::max)
        .ceil()
        .max(1.0)
}

/// The fill's width on a list of N positions, on a sphere of radius 1, is
/// this over √N (math ruling on #3064: the best of six tried on a real
/// watch at 26 and at 50 positions).
const FILL_WIDTH: f64 = 2.2;
/// Added to a position's nearness to itself, so the sums always solve. It
/// moves the fill at a position by under 0.001 s/d.
const FILL_EASE: f64 = 1e-6;

/// The smooth fill: a rate for any side of the watch facing up, through
/// every position's own.
pub(crate) struct Fill {
    /// Each position read, by the side that faces up, and its weight, s/d.
    spots: Vec<([f64; 3], f64)>,
    middle: f64,
    width: f64,
}

impl Fill {
    /// The rate, s/d, with `side` facing up, a unit vector as
    /// [`super::up_side`] gives it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn at(&self, side: [f64; 3]) -> f64 {
        let off: f64 = self
            .spots
            .iter()
            .map(|&(spot, weight)| weight * nearness(side, spot, self.width))
            .sum();
        self.middle + off
    }
}

/// 1 where `a` and `b`, unit vectors, are the same, falling to 0 with the
/// distance between them as a normal curve `width` wide does.
fn nearness(a: [f64; 3], b: [f64; 3], width: f64) -> f64 {
    ((dot(a, b) - 1.0) / (width * width)).exp()
}

#[cfg(test)]
#[path = "figures_tests.rs"]
mod tests;
