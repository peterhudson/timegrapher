//! The isochronism of a cycled run-down, one position at a time (#3062,
//! Norm 175 Q3). A run-down turned through several positions on a stand
//! ([`crate::power_reserve::cycle`]) keeps its visits; each position's
//! curve and walk are read from that position's readings alone.
//!
//! - Curve: each position's readings with every other time masked, never
//!   stitched together, so its outliers are dropped among its own; the
//!   same 2° bins and gates as every take ([`ISO_BIN_DEG`],
//!   [`ISO_MIN_READINGS`], [`ISO_MIN_BINS`]). A reading counts only if it
//!   lies wholly inside one of the position's measured stretches (after
//!   its Settle, before the next turn; Norm 175 Q1).
//! - Walk: one point per visit ([`crate::walk::Spans::Visits`]), its
//!   coverage counted against the visit's measured stretch;
//!   [`crate::walk::merged`] then merges as for every walk.
//!
//! No figure between positions is read: the curves side by side on one
//! amplitude axis are the comparison.

use super::readings::{curve_or_null, pane_config, series_readings};
use super::*;
use crate::power_reserve::Visit;
use crate::walk::{cells_in, walk_over, IsochronismWalk, Spans};

/// One position's isochronism in a cycled run-down.
#[derive(Debug, Clone, Serialize)]
pub struct PositionIsochronism {
    /// The position, as its visits name it.
    pub position: String,
    /// Its visits with a reading in their measured stretch.
    pub visits: usize,
    /// Its curve, or which gate stopped it.
    #[serde(serialize_with = "curve_or_null")]
    pub curve: IsoRead,
    /// Its walk, one point per visit.
    pub walk: Option<IsochronismWalk>,
}

/// Each position's isochronism over the take whose beats are `log`, cut at
/// `breaks` and on `clock` as [`isochronism_alone`] reads the whole take,
/// from the run's `visits` (audio seconds of the take): positions in the
/// order first measured. A visit with no time after its Settle measures
/// nothing; the last visit, still open, runs to the take's end.
pub fn isochronism_by_position(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[crate::breaks::Break],
    visits: &[Visit],
    cfg: &Config,
) -> Vec<PositionIsochronism> {
    let cfg = &pane_config(cfg);
    let s = series_readings(log, clock, breaks, cfg.rate_reading_s);
    let t = |a: f64| crate::clean::true_time(clock, breaks, a);
    let stretches: Vec<(&str, f64, f64)> = visits
        .iter()
        .filter(|v| v.counts())
        .filter_map(|v| {
            let to = v.to_s.unwrap_or(log.duration_s);
            (to > v.measure_from_s).then(|| (v.position.as_str(), t(v.measure_from_s), t(to)))
        })
        .collect();
    by_stretches(
        [&s.rate_grid, &s.amp_paired, &s.amp_grid],
        &s.amp_noise,
        &stretches,
        cfg,
    )
}

/// Each position's curve and walk from the rate readings, the amplitude
/// paired with them and the amplitude's windows (`[rate, paired, amp]`),
/// over `stretches` `(position, from, to)` in true seconds.
fn by_stretches(
    [rate, paired, amp]: [&Grid; 3],
    noise: &[f64],
    stretches: &[(&str, f64, f64)],
    cfg: &Config,
) -> Vec<PositionIsochronism> {
    let mut order: Vec<&str> = Vec::new();
    for s in stretches {
        if !order.contains(&s.0) {
            order.push(s.0);
        }
    }
    order
        .into_iter()
        .map(|p| {
            let own: Vec<(f64, f64)> = stretches
                .iter()
                .filter(|s| s.0 == p)
                .map(|s| (s.1, s.2))
                .collect();
            let heard = only_in(rate, &own);
            PositionIsochronism {
                position: p.into(),
                visits: own.iter().filter(|s| read_in(&heard, s.0, s.1)).count(),
                curve: isochronism_curve(&heard, &only_in(paired, &own), noise, cfg),
                walk: walk_over(rate, amp, cfg.wind_h, Spans::Visits(&own)).map(|w| w.on_take(cfg)),
            }
        })
        .collect()
}

/// Whether `g` holds a reading lying wholly inside `from..to`: a visit
/// whose measured stretch holds none (the watch stopped before it, or it
/// was not heard) is no visit of its position (Walter 215 on #3163).
fn read_in(g: &Grid, from: f64, to: f64) -> bool {
    cells_in(g, from, to)
        .filter_map(|i| usize::try_from(i).ok())
        .any(|i| g.y.get(i).is_some_and(|v| v.is_finite()))
}

/// `g` with every reading not lying wholly inside one of `own` masked.
fn only_in(g: &Grid, own: &[(f64, f64)]) -> Grid {
    let mut y = vec![f64::NAN; g.y.len()];
    for &(from, to) in own {
        for i in cells_in(g, from, to) {
            if let Some(i) = usize::try_from(i).ok().filter(|&i| i < y.len()) {
                y[i] = g.y[i];
            }
        }
    }
    Grid { y, ..g.clone() }
}

#[cfg(test)]
#[path = "steadiness_positions_tests.rs"]
mod tests;
