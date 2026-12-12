//! A Positions Test table over a list of stops (#3062, Norm 175 Q6a): a
//! row for each stop of the list, in its order, a repeated stop its own
//! row; the Average ([`crate::position_line::AVERAGE`]) and the largest
//! difference over the stops measured,
//! labelled with their count, since a largest difference grows with the
//! count; the horizontal and vertical figures only when every position
//! they are of is in the list. Typed angles and dial stops are never
//! taken for a named position.

use super::Stop;
use crate::session::{
    has_mean, judge_readings_lock, mean_se, read_row, sourced_indices, spread, BeatErrorSource,
    FigureSes, Measurement, Position, PositionGroup, TakeRead,
};
use crate::stream::BeatLog;

/// The largest difference row's name over the six named positions, and
/// over any test not a list of stops (Dynamic Poise, 24 Hours After).
pub const LARGEST_DIFFERENCE: &str = "Largest Difference";

/// The largest difference row's name over `stops` stops: "Largest
/// Difference over 5 stops".
pub(crate) fn largest_difference_name(stops: usize) -> String {
    format!("Largest Difference over {stops} stops")
}

/// What a table over `list` calls its largest difference row (#3062,
/// step A1b): "Largest Difference" for the six named positions, each
/// once, the NIHS figure every Positions Test table has given, and for
/// any list while fewer than two of its stops have a rate, so no largest
/// difference yet (Hugh 159); otherwise it names its count, "Largest
/// Difference over 10 stops", from the rate's `figures` (each figure's
/// own count where they differ is [`ListFigures::counts_hover`]).
pub fn largest_difference_label(list: &[Stop], figures: &ListFigures) -> String {
    if is_the_six(list) || figures.rate.stops < 2 {
        LARGEST_DIFFERENCE.into()
    } else {
        largest_difference_name(figures.rate.stops)
    }
}

/// A Positions Test's figures as every surface shows them (#3062, step
/// A1b; Norm 189): its state indices over `order` (the rows, those read)
/// and its largest difference row's name, for a test of `list`. For the
/// six, [`crate::session::sourced_indices_over`] and "Largest
/// Difference", as every Positions Test has given; for any other list,
/// the Average, largest differences and vertical less horizontal are
/// [`list_figures`]'s over the stops read, the row named for their count.
#[derive(Debug, Clone)]
pub struct PositionsFigures {
    pub ix: crate::session::StateIndices,
    /// The largest difference row's name ([`largest_difference_label`]).
    pub largest_label: String,
    /// Each figure's count where they differ ([`ListFigures::counts_hover`]).
    pub counts: Option<String>,
}

/// [`PositionsFigures`] of `figures` over `order`, for a test of `list`.
pub fn positions_figures(
    figures: &[crate::session::SourcedFigures],
    order: &[Position],
    list: &[Position],
) -> PositionsFigures {
    let mut ix = crate::session::sourced_indices_over(None, figures, order);
    let list: Vec<Stop> = list.iter().map(|&p| p.into()).collect();
    if is_the_six(&list) {
        return PositionsFigures {
            ix,
            largest_label: LARGEST_DIFFERENCE.into(),
            counts: None,
        };
    }
    let read: Vec<StopFigures> = figures
        .iter()
        .map(|&(p, rate, amp, be, source, ses)| (Some(p), rate, amp, be, source, ses))
        .collect();
    let lf = list_figures(&list, &read);
    ix.x = lf.rate.mean;
    ix.amplitude_mean = lf.amplitude.mean;
    ix.beat_error_mean = lf.beat_error.mean;
    ix.d_rate = lf.rate.largest_difference;
    ix.d_amplitude = lf.amplitude.largest_difference;
    ix.d_beat_error = lf.beat_error.largest_difference;
    ix.dvh_rate = lf.groups.dvh_rate;
    ix.dvh_amplitude = lf.groups.dvh_amplitude;
    PositionsFigures {
        ix,
        largest_label: largest_difference_label(&list, &lf),
        counts: lf.counts_hover(),
    }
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
pub struct OverStops {
    pub mean: Option<f64>,
    pub mean_se: Option<f64>,
    pub largest_difference: Option<f64>,
    /// The stops the figures are over: those with this figure read (for a
    /// beat error, of the one source chosen).
    pub stops: usize,
}

/// The standard figures of the named positions, each only when every
/// position it is of is in the list: horizontal (DU, DD), vertical (CD,
/// CL, CU, CR), vertical minus horizontal, and Di (CL − DU).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GroupFigures {
    pub xh: Option<f64>,
    pub xv: Option<f64>,
    pub dh_rate: Option<f64>,
    pub dv_rate: Option<f64>,
    pub dvh_rate: Option<f64>,
    pub dvh_amplitude: Option<f64>,
    pub di: Option<f64>,
}

/// Whether `list` is the six named positions, each once, in any order:
/// the standard Positions Test, whose table keeps its figures over the
/// six as `session` gives them ([`crate::session::sourced_indices`]).
pub fn is_the_six(list: &[Stop]) -> bool {
    list.len() == Position::ALL.len() && Position::ALL.iter().all(|p| list.iter().any(|s| s == p))
}

/// One read stop's figures: the named position the stop is (none for a
/// dial stop or typed angles), its rate, amplitude, beat error and that
/// beat error's source, and their ±s, as core `session::sourced` gives
/// a reading's.
pub type StopFigures = (
    Option<Position>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<BeatErrorSource>,
    FigureSes,
);

/// A read stop's figures from its `m`.
fn figures_of(stop: &Stop, m: &Measurement) -> StopFigures {
    (
        stop.position(),
        m.rate_s_per_day,
        m.amplitude_deg,
        m.beat_error(),
        m.beat_error_source,
        FigureSes::of(m),
    )
}

/// The figures over a list's stops, from each stop's figures as read or
/// as a saved test kept them: the one rule a list's table and a running
/// Positions Test's table take them by ([`list_figures`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ListFigures {
    pub rate: OverStops,
    pub amplitude: OverStops,
    pub beat_error: OverStops,
    /// The beat error's source the figures are of.
    pub beat_error_source: Option<BeatErrorSource>,
    pub groups: GroupFigures,
}

impl ListFigures {
    /// Each figure's count, for the largest difference row's hover,
    /// where they differ: "Rate over 10 stops, amplitude over 9, beat
    /// error over 10." None where every figure with a largest difference
    /// is over the same stops, which the row's label then names.
    pub fn counts_hover(&self) -> Option<String> {
        let shown = [self.rate, self.amplitude, self.beat_error];
        let counts: Vec<usize> = shown
            .iter()
            .filter(|f| f.largest_difference.is_some())
            .map(|f| f.stops)
            .collect();
        if counts.windows(2).all(|w| w[0] == w[1]) {
            return None;
        }
        Some(format!(
            "Rate over {} stops, amplitude over {}, beat error over {}.",
            self.rate.stops, self.amplitude.stops, self.beat_error.stops
        ))
    }
}

/// The figures over `list` from `read`, each read stop's figures in the
/// list's order (a named stop's position with them): the Average and
/// largest difference over the stops read, each with its own count, and
/// the horizontal and vertical figures only when every position they are
/// of is in `list` (Norm 175 Q6a; Norm 178 on #3067).
pub fn list_figures(list: &[Stop], read: &[StopFigures]) -> ListFigures {
    let figure = |of: &dyn Fn(&StopFigures) -> Option<WithSe>| {
        let got: Vec<WithSe> = read.iter().filter_map(of).collect();
        over(&got)
    };
    let rate = figure(&|f| f.1.map(|v| (v, f.5.rate)));
    let amplitude = figure(&|f| f.2.map(|v| (v, f.5.amplitude)));
    let selected = crate::session::select_beat_errors(read.iter().map(|f| f.3.zip(f.4)));
    let beat_error = over(
        &selected
            .values
            .iter()
            .map(|&(i, v)| (v, read[i].5.beat_error))
            .collect::<Vec<_>>(),
    );
    ListFigures {
        rate,
        amplitude,
        beat_error,
        beat_error_source: selected.beat_error_source,
        groups: groups(list, read),
    }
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
    StopTable::of_rows(rows)
}

impl StopTable {
    /// The table of `rows`, its figures over them.
    fn of_rows(rows: Vec<StopRow>) -> StopTable {
        let list: Vec<Stop> = rows.iter().map(|r| r.stop.clone()).collect();
        let read: Vec<StopFigures> = rows
            .iter()
            .filter_map(|r| Some(figures_of(&r.stop, r.measurement.as_ref()?)))
            .collect();
        let f = list_figures(&list, &read);
        StopTable {
            rows,
            rate: f.rate,
            amplitude: f.amplitude,
            beat_error: f.beat_error,
            beat_error_source: f.beat_error_source,
            groups: f.groups,
        }
    }

    /// The table judged as [`crate::session::PositionsTable::judge_lock`]
    /// judges a Positions Test's: on Auto, in a lock off every standard
    /// rate, every row read off and the figures over the stops read again
    /// from them, so none is in s/d (#2253, Norm 178 on #3067).
    pub(crate) fn judge_lock(&mut self, bph_set: Option<u32>, log: &BeatLog) {
        let rows = self.rows.iter_mut().filter_map(|r| r.measurement.as_mut());
        if judge_readings_lock(rows, bph_set, log) {
            *self = StopTable::of_rows(std::mem::take(&mut self.rows));
        }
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

/// Whether every one of the six named positions in `group` is in `list`
/// (read or not): a group's figures and its chart line show only then
/// (Norm 175 Q6a, Norm 203 on #3150).
pub(crate) fn group_in(list: &[Stop], group: PositionGroup) -> bool {
    Position::ALL
        .iter()
        .filter(|&&p| PositionGroup::of(p) == group)
        .all(|p| list.iter().any(|s| s == p))
}

/// The standard figures from the read stops that are named positions, as
/// [`sourced_indices`] gives them (repeats of a position averaged), each
/// kept only when all its positions are in `list` (read or not).
fn groups(list: &[Stop], read: &[StopFigures]) -> GroupFigures {
    let named: Vec<_> = read
        .iter()
        .filter_map(|&(p, rate, amp, be, source, ses)| Some((p?, rate, amp, be, source, ses)))
        .collect();
    let ix = sourced_indices(None, &named);
    let all_in = |ps: &[Position]| ps.iter().all(|p| list.iter().any(|s| s == p));
    let horizontal = group_in(list, PositionGroup::Horizontal);
    let vertical = group_in(list, PositionGroup::Vertical);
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
