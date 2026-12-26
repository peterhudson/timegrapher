//! The size of a found cycle, one way for the period search and the
//! steady pane's headline (#4395).
//!
//! The slow change comes off before cycles are looked for. A running median
//! over a few turns of a cycle, or over readings that meet it at the same
//! few places each turn, holds part of the cycle itself: what was left of a
//! 6 s/d cycle read 3.6 to 9.0 on takes of 20 min to an hour. That hardly
//! moves the period, so the cycles are found as they were. To size them,
//! the slow change is read again with them out.

use super::{detrend_pieces, harmonic_shows, sines_at, sines_fit, Grid, Slow};

/// The most times the slow change is read again with the cycles out, and
/// how little of them (as a share of their power's root) a pass must move
/// for it to be the last. Most settle in three, all tried within six.
const MAX_PASSES: usize = 8;
const SETTLED: f64 = 0.01;

/// The share of its change each pass moves the sines by. The timing's
/// sloped median keeps up to 1.76 of a cycle near 0.7 of its window
/// ([`super::SLOPED_REACH`]), so what is still wrong swaps sign from pass
/// to pass: with whole steps a 240 s cycle on 26 min read 8% high after two
/// and 5% low after three, and some had not settled after eight (Norm).
const STEP: f64 = 0.8;

/// Points a turn a cycle's shape is read at for its size alone.
const SIZE_POINTS: usize = 240;

/// How a series' slow change is taken out, as [`detrend_pieces`] takes it.
#[derive(Clone, Copy)]
pub(crate) struct SlowChange<'a> {
    pub window_s: f64,
    pub slow: Slow,
    pub starts: &'a [usize],
}

/// The sines a found cycle is taken out as.
#[derive(Debug, Clone)]
pub(crate) struct CycleSines {
    pub period_s: f64,
    /// Their periods, seconds, the cycle's own first.
    pub periods: Vec<f64>,
    /// How many of them, from the first, its shape may show; the rest are
    /// taken out only.
    pub own: usize,
}

impl CycleSines {
    /// The cycle's shape about 0 at the middle of each of `bins` phase
    /// bins, from its sines `b` ([`fitted`]): its own, and each harmonic
    /// fitted that `shows` passes by number and power.
    pub fn shape(&self, b: &[f64], bins: usize, shows: impl Fn(usize, f64) -> bool) -> Vec<f64> {
        let mut shape = vec![0.0; bins];
        for (j, &q) in self.periods.iter().enumerate().take(self.own) {
            let Some(&[c, s]) = b.get(1 + 2 * j..3 + 2 * j) else {
                break;
            };
            let h = (self.period_s / q).round() as usize;
            if h > 1 && !shows(h, c * c + s * s) {
                continue;
            }
            for (i, o) in shape.iter_mut().enumerate() {
                let t = (i as f64 + 0.5) * self.period_s / bins as f64;
                let (sin, cos) = (std::f64::consts::TAU * t / q).sin_cos();
                *o += c * cos + s * sin;
            }
        }
        shape
    }
}

/// A shape's highest less its lowest.
pub(crate) fn peak_to_peak(shape: &[f64]) -> f64 {
    let (lo, hi) = shape
        .iter()
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| {
            (a.min(v), b.max(v))
        });
    hi - lo
}

/// Found cycles on readings less a slow change read with every one out.
pub(crate) struct Sized<'a> {
    cycles: &'a [CycleSines],
    /// The readings less that slow change, and less the cycles too.
    pub readings: Grid,
    rest: Grid,
    fits: Vec<Option<Vec<f64>>>,
}

impl<'a> Sized<'a> {
    /// `cycles` as found in `d`, which is `g` less its slow change read
    /// with them in.
    pub fn new(g: &Grid, d: &Grid, how: SlowChange, cycles: &'a [CycleSines]) -> Self {
        let mut readings = d.clone();
        let (mut rest, mut fits) = fitted(d, cycles);
        let sines_of = |d: &Grid, rest: &Grid| -> Vec<f64> {
            d.y.iter().zip(&rest.y).map(|(a, b)| a - b).collect()
        };
        let mut sines = sines_of(&readings, &rest);
        for _ in 0..MAX_PASSES {
            let bare = Grid {
                y: g.y.iter().zip(&sines).map(|(v, s)| v - s).collect(),
                ..g.clone()
            };
            let level = detrend_pieces(&bare, how.window_s, how.slow, how.starts);
            readings.y = level.y.iter().zip(&sines).map(|(r, s)| r + s).collect();
            (rest, fits) = fitted(&readings, cycles);
            let now = sines_of(&readings, &rest);
            let moved = power(now.iter().zip(&sines).map(|(a, b)| a - b));
            let settled = moved <= SETTLED * SETTLED * power(now.iter().copied());
            for (s, n) in sines.iter_mut().zip(&now) {
                *s += STEP * (n - *s);
            }
            if settled {
                break;
            }
        }
        Sized {
            cycles,
            readings,
            rest,
            fits,
        }
    }

    /// The shape of cycle `i` about 0 in `bins` phase bins, each harmonic
    /// past its own sine only where it stands out of the noise
    /// ([`harmonic_shows`]); none where its own sine can't be fitted.
    pub fn shape(&self, i: usize, bins: usize) -> Option<Vec<f64>> {
        let c = &self.cycles[i];
        let shows = harmonic_shows(&self.rest, c.period_s);
        Some(c.shape(self.fits[i].as_ref()?, bins, shows))
    }

    /// The size of cycle `i`: its shape's highest less its lowest.
    pub fn size(&self, i: usize) -> Option<f64> {
        self.shape(i, SIZE_POINTS).map(|s| peak_to_peak(&s))
    }
}

/// `d` less the sines of each of `cycles`, and those sines: each cycle's
/// fitted by least squares to what the ones before it leave, as the search
/// takes them out. Where gaps leave too few readings to tell them all
/// apart, those its first harmonics can be told by; none where not even its
/// own sine can.
fn fitted(d: &Grid, cycles: &[CycleSines]) -> (Grid, Vec<Option<Vec<f64>>>) {
    let mut rest = d.clone();
    let fits = cycles
        .iter()
        .map(|c| {
            let most = c.periods.len();
            let (b, periods) = (1..=most).rev().find_map(|n| {
                let periods = &c.periods[..n];
                Some((sines_fit(&rest, periods)?, periods))
            })?;
            for i in 0..rest.y.len() {
                rest.y[i] -= sines_at(periods, &b, rest.time(i) - rest.t0) - b[0];
            }
            Some(b)
        })
        .collect();
    (rest, fits)
}

/// How much of `d` the sines of `cycle` take out: the sum of their squares
/// at its readings.
pub(crate) fn taken_out(d: &Grid, cycle: &CycleSines) -> f64 {
    let (rest, _) = fitted(d, std::slice::from_ref(cycle));
    power(d.y.iter().zip(&rest.y).map(|(a, b)| a - b))
}

/// The sum of the squares of the finite of `v`.
fn power(v: impl Iterator<Item = f64>) -> f64 {
    v.filter(|x| x.is_finite()).map(|x| x * x).sum()
}
