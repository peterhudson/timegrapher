//! A Positions Test table over a list of stops (#3062, Norm 175 Q6a): a
//! row for each stop of the list, in its order, a repeated stop its own
//! row; the Average ([`crate::position_line::AVERAGE`]) and the largest
//! difference over the stops measured,
//! labelled with their count, since a largest difference grows with the
//! count; the horizontal and vertical figures only when every position
//! they are of is in the list. Typed angles are never taken for a named
//! position.

use super::Stop;
use crate::session::{
    group_count, has_mean, mean_se, sourced_indices, spread, BeatErrorSource, FigureSes, Position,
    PositionGroup,
};
use crate::steadiness::SeriesKind;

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
/// the Average, largest differences, horizontal and vertical figures are
/// [`list_figures`]'s over the stops read, the row named for their count.
#[derive(Debug, Clone)]
pub struct PositionsFigures {
    pub ix: crate::session::StateIndices,
    /// The largest difference row's name ([`largest_difference_label`]).
    pub largest_label: String,
    /// Each figure's count where they differ ([`ListFigures::counts_hover`]).
    pub counts: Option<String>,
    /// How many stops gave a rate, and an amplitude: those its mean is
    /// over, where it has one (#2922).
    pub over: [usize; 2],
    /// All six positions are in the list, so vertical less horizontal has
    /// what it is of; else no row or line names it ([`holds_the_six`]).
    pub six: bool,
    /// Said where a row outside the six is in none of the figures under
    /// the rows ([`crate::session::SIX_ONLY_NOTE`], #4055).
    pub left_out: Option<&'static str>,
}

impl PositionsFigures {
    /// `ix` as it is, for any test not a list of stops, and the six.
    pub fn of(ix: crate::session::StateIndices) -> Self {
        let over = [SeriesKind::Rate, SeriesKind::Amplitude]
            .map(|kind| group_count(&ix.positions, kind, None));
        PositionsFigures {
            ix,
            largest_label: LARGEST_DIFFERENCE.into(),
            counts: None,
            over,
            six: true,
            left_out: None,
        }
    }

    /// The table's Average row ([`average_row`]).
    pub fn average_row(&self) -> Option<[Option<f64>; 3]> {
        let ix = &self.ix;
        average_row([ix.x, ix.amplitude_mean, ix.beat_error_mean], self.over)
    }
}

/// The Average row's rate, amplitude and beat error from their `means` and
/// how many positions (`over`) the first two are of: each where at least
/// [`crate::session::MEAN_LEAST_POSITIONS`] positions give that figure (a
/// beat error's mean is already only given then), and the row where any of
/// them is (#3598). The one rule for the row in the app's tables, the CSV
/// and the text report; From Average is less its rate.
pub fn average_row(
    [rate, amplitude, beat_error]: [Option<f64>; 3],
    over: [usize; 2],
) -> Option<[Option<f64>; 3]> {
    let [of_rate, of_amplitude] = over.map(|n| n >= crate::session::MEAN_LEAST_POSITIONS);
    let row = [
        rate.filter(|_| of_rate),
        amplitude.filter(|_| of_amplitude),
        beat_error,
    ];
    row.iter().any(Option::is_some).then_some(row)
}

/// [`PositionsFigures`] of `figures` over `order`, for a test of `list`.
/// A position read that isn't in `list` is in none of the figures under
/// the rows, and one read again that the list has once counts once, as
/// the mean of its readings (#3727).
pub fn positions_figures(
    figures: &[crate::session::SourcedFigures],
    order: &[Position],
    list: &[Position],
) -> PositionsFigures {
    let mut ix = crate::session::sourced_indices_over(None, figures, order);
    let six = holds_the_six(list);
    let figures = &*each_once(figures, &ix, list);
    let read = stops_read(figures, list);
    let list: Vec<Stop> = list.iter().map(|&p| p.into()).collect();
    if is_the_six(&list) {
        let left_out = crate::session::six_only_note(ix.positions.iter().map(|v| v.position));
        if left_out.is_none() {
            return PositionsFigures::of(ix);
        }
        let six = crate::session::sourced_indices(None, figures);
        let mut pf = PositionsFigures::of(six);
        pf.ix.positions = ix.positions;
        return PositionsFigures { left_out, ..pf };
    }
    let lf = list_figures(&list, &read);
    ix.x = lf.rate.mean;
    ix.amplitude_mean = lf.amplitude.mean;
    ix.beat_error_mean = lf.beat_error.mean;
    ix.d_rate = lf.rate.largest_difference;
    ix.d_amplitude = lf.amplitude.largest_difference;
    ix.d_beat_error = lf.beat_error.largest_difference;
    let g = lf.groups;
    (ix.xh, ix.xv, ix.di) = (g.xh, g.xv, g.di);
    (ix.dh_rate, ix.dv_rate) = (g.dh_rate, g.dv_rate);
    (ix.dvh_rate, ix.dvh_amplitude) = (g.dvh_rate, g.dvh_amplitude);
    PositionsFigures {
        ix,
        largest_label: largest_difference_label(&list, &lf),
        counts: lf.counts_hover(),
        over: [lf.rate.stops, lf.amplitude.stops],
        six,
        left_out: None,
    }
}

/// Each average of a Positions Test's table with its ±, over the same stops
/// as [`positions_figures`]'s Average row, and how many stops were measured
/// (Norm 268 on #1866).
pub fn averages(
    figures: &[crate::session::SourcedFigures],
    order: &[Position],
    list: &[Position],
) -> (ListFigures, usize) {
    let ix = crate::session::sourced_indices_over(None, figures, order);
    let read = stops_read(&each_once(figures, &ix, list), list);
    let list: Vec<Stop> = list.iter().map(|&p| p.into()).collect();
    (list_figures(&list, &read), read.len())
}

/// `figures`, indexed as `ix`, for a test of `list`: a position read again
/// that the list has once counts once, as the mean of its readings (#3727).
fn each_once<'a>(
    figures: &'a [crate::session::SourcedFigures],
    ix: &crate::session::StateIndices,
    list: &[Position],
) -> std::borrow::Cow<'a, [crate::session::SourcedFigures]> {
    let again = |ps: &[Position]| (1..ps.len()).any(|i| ps[..i].contains(&ps[i]));
    let rows: Vec<Position> = figures.iter().map(|f| f.0).collect();
    if !again(&rows) || again(list) {
        return figures.into();
    }
    let row = |v: &crate::session::PositionValue| {
        let be = (v.beat_error_ms, v.beat_error_source);
        (
            v.position,
            v.rate_s_per_day,
            v.amplitude_deg,
            be.0,
            be.1,
            v.ses,
        )
    };
    ix.positions.iter().map(row).collect()
}

/// The `figures` of the stops of `list`.
fn stops_read(figures: &[crate::session::SourcedFigures], list: &[Position]) -> Vec<StopFigures> {
    figures
        .iter()
        .filter(|f| list.contains(&f.0))
        .map(|&(p, rate, amp, be, source, ses)| (p.named(), rate, amp, be, source, ses))
        .collect()
}

/// The positions a kept Positions Test was of, in its table's order: the
/// `stops` it kept, where it was not of the six or the ten, else by the
/// positions it `read`: the six, or the ten where one is a 45° stop. The
/// one rule for a test the app opens and one `session` reads (#3727).
pub fn kept_list(stops: &[Stop], read: &[Position]) -> Vec<Position> {
    let picked: Vec<Position> = stops.iter().map_while(Stop::key).collect();
    if !stops.is_empty() && picked.len() == stops.len() {
        picked
    } else if read.iter().all(|p| Position::ALL.contains(p)) {
        Position::ALL.to_vec()
    } else {
        let flat = Position::ALL.into_iter().filter(|p| p.is_horizontal());
        flat.chain(Position::UPRIGHT).collect()
    }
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

/// Whether a test of `list` was of all six positions, read or not, others
/// with them or not: what a figure over the six is given for (vertical
/// less horizontal, Im and Ie), and left out for any other list (Norm 262
/// on #3705).
pub fn holds_the_six(list: &[Position]) -> bool {
    Position::ALL.iter().all(|p| list.contains(p))
}

/// One read stop's figures: the named position the stop is (none for
/// typed angles), its rate, amplitude, beat error and that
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
        .filter(|&&p| group.holds(p))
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
