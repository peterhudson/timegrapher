//! A Positions Test table over a list of stops (#3062, Norm 175 Q6a): a
//! row for each stop of the list, in its order, a repeated stop its own
//! row; the Mean and the largest difference over the stops measured,
//! labelled with their count, since a largest difference grows with the
//! count; the horizontal and vertical figures only when every position
//! they are of is in the list. Typed angles and dial stops are never
//! taken for a named position.

use super::Stop;
use crate::session::{
    has_mean, mean_se, read_row, sourced, sourced_indices, spread, BeatErrorSource, FigureSes,
    Measurement, Position, TakeRead,
};

/// The Mean row's name.
pub(crate) const MEAN: &str = "Mean";

/// The largest difference row's name over `stops` stops: "Largest
/// Difference over 5 stops".
pub(crate) fn largest_difference_name(stops: usize) -> String {
    format!("Largest Difference over {stops} stops")
}

/// One stop's row: the stop, its seconds measured (after settling, less
/// masked time) and its reading once those reach the least asked for.
#[derive(Debug, Clone)]
pub(crate) struct StopRow {
    pub(crate) stop: Stop,
    pub(crate) duration_s: f64,
    pub(crate) measurement: Option<Measurement>,
}

/// One figure over the list's stops: the mean (with its ±) and the
/// largest difference (max − min), each over `stops` stops.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct OverStops {
    pub(crate) mean: Option<f64>,
    pub(crate) mean_se: Option<f64>,
    pub(crate) largest_difference: Option<f64>,
    /// The stops the figures are over: those with this figure read (for a
    /// beat error, of the one source chosen).
    pub(crate) stops: usize,
}

/// The standard figures of the named positions, each only when every
/// position it is of is in the list: horizontal (DU, DD), vertical (CD,
/// CL, CU, CR), vertical minus horizontal, and Di (CL − DU).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct GroupFigures {
    pub(crate) xh: Option<f64>,
    pub(crate) xv: Option<f64>,
    pub(crate) dh_rate: Option<f64>,
    pub(crate) dv_rate: Option<f64>,
    pub(crate) dvh_rate: Option<f64>,
    pub(crate) dvh_amplitude: Option<f64>,
    pub(crate) di: Option<f64>,
}

/// A table over a list of stops.
#[derive(Debug, Clone)]
pub(crate) struct StopTable {
    pub(crate) rows: Vec<StopRow>,
    pub(crate) rate: OverStops,
    pub(crate) amplitude: OverStops,
    pub(crate) beat_error: OverStops,
    /// The beat error's source the figures are of.
    pub(crate) beat_error_source: Option<BeatErrorSource>,
    pub(crate) groups: GroupFigures,
}

/// The table of `list` read from a take: each row's settled `stretches`
/// (the row's index in `list`, start, end, seconds on the sound card's
/// clock) read together as [`crate::session::position_rows`] reads a
/// position's, once their seconds reach `min_s`.
pub(crate) fn stop_table(
    list: &[Stop],
    take: TakeRead<'_>,
    stretches: &[(usize, f64, f64)],
    min_s: f64,
) -> StopTable {
    let read = crate::session::every_stop(take.0, stretches.iter().map(|&(_, a, b)| (a, b)));
    let rows: Vec<StopRow> = list
        .iter()
        .enumerate()
        .map(|(i, stop)| {
            let spans = stretches
                .iter()
                .filter(|s| s.0 == i)
                .map(|&(_, a, b)| (a, b));
            let (duration_s, measurement) = read_row(take, &read, spans, min_s);
            StopRow {
                stop: stop.clone(),
                duration_s,
                measurement,
            }
        })
        .collect();
    let read: Vec<&Measurement> = rows.iter().filter_map(|r| r.measurement.as_ref()).collect();
    let figure = |of: &dyn Fn(&Measurement) -> Option<WithSe>| {
        let got: Vec<WithSe> = read.iter().filter_map(|m| of(m)).collect();
        over(&got)
    };
    let rate = figure(&|m| m.rate_s_per_day.map(|v| (v, FigureSes::of(m).rate)));
    let amplitude = figure(&|m| m.amplitude_deg.map(|v| (v, FigureSes::of(m).amplitude)));
    let selected = crate::session::select_beat_errors(
        read.iter().map(|m| m.beat_error().zip(m.beat_error_source)),
    );
    let beat_error = over(
        &selected
            .values
            .iter()
            .map(|&(i, v)| (v, FigureSes::of(read[i]).beat_error))
            .collect::<Vec<_>>(),
    );
    let groups = groups(list, &rows);
    StopTable {
        rows,
        rate,
        amplitude,
        beat_error,
        beat_error_source: selected.beat_error_source,
        groups,
    }
}

/// A figure with its ±, where it has one.
type WithSe = (f64, Option<f64>);

/// The mean, its ± and the largest difference of `values` (each with its
/// own ±), one per stop: a mean from
/// [`crate::session::MEAN_LEAST_POSITIONS`] stops, as every Average row.
fn over(values: &[WithSe]) -> OverStops {
    let shown = has_mean(values.iter().map(|v| Some(v.0)));
    OverStops {
        mean: shown
            .then(|| crate::dsp::mean_of(values.iter().map(|v| v.0)))
            .flatten(),
        mean_se: shown.then(|| mean_se(values.iter().map(|v| v.1))).flatten(),
        largest_difference: spread(values.iter().map(|v| v.0)),
        stops: values.len(),
    }
}

/// The standard figures from the rows that are named positions, as
/// [`sourced_indices`] gives them (repeats of a position averaged), each
/// kept only when all its positions are in `list`.
fn groups(list: &[Stop], rows: &[StopRow]) -> GroupFigures {
    let named: Vec<_> = rows
        .iter()
        .filter_map(|r| Some(sourced(r.stop.position()?, r.measurement.as_ref()?)))
        .collect();
    let ix = sourced_indices(None, &named);
    let all_in = |ps: &[Position]| {
        ps.iter()
            .all(|p| list.iter().any(|s| s.position() == Some(*p)))
    };
    let horizontal = all_in(&[Position::CH, Position::CB]);
    let vertical = all_in(&[Position::H9, Position::H6, Position::H3, Position::H12]);
    let both = horizontal && vertical;
    GroupFigures {
        xh: ix.xh.filter(|_| horizontal),
        xv: ix.xv.filter(|_| vertical),
        dh_rate: ix.dh_rate.filter(|_| horizontal),
        dv_rate: ix.dv_rate.filter(|_| vertical),
        dvh_rate: ix.dvh_rate.filter(|_| both),
        dvh_amplitude: ix.dvh_amplitude.filter(|_| both),
        di: ix.di.filter(|_| all_in(&[Position::H6, Position::CH])),
    }
}
