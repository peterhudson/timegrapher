//! The Positions Test's position line (#1729, Hugh's design approved by
//! Peter 2026-11-14): the value is the axis, and each position is a dot
//! where its figure falls, on a lane of its own. The lanes sit in two
//! groups, Horizontal then Vertical, each in the table's order. The three
//! averages (every position, the vertical ones and the horizontal ones)
//! are named reference lines. On a later state of wind, each position's
//! full-wind figure is given beside it, drawn hollow with an arrow to this
//! test's.
//!
//! What to draw and what it says, never how: the app, the CLI's report and
//! the MCP view each draw this one model. No position is ever joined to
//! another (Norm's chart rule 4), and the averages are reference lines, not
//! a fit.

use serde::Serialize;

use crate::chart_scale;
use crate::position_names::PositionNames;
use crate::session::{
    group_mean, has_mean, sourced_indices_over, Position, PositionGroup, PositionValue,
    SourcedFigures, StateIndices,
};
use crate::steadiness::SeriesKind;
use crate::stop::Stop;

/// The key's words for a comparison: this test's dots are solid, the
/// full-wind test's hollow.
pub const THIS_TEST: &str = "This test";
pub const FULL_WIND_TEST: &str = "Full wind test";

/// The name of the line at the mean of every position.
pub const AVERAGE: &str = "Average";

/// One position's lane.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lane {
    /// The position's common code: "DU", "CU", "1H30".
    pub position: &'static str,
    pub group: PositionGroup,
    /// Its name as the table writes it: "Crown Up (CU, 3H)".
    pub name: String,
    /// This test's figure, `None` where it has none.
    pub value: Option<f64>,
    /// Its standard error, drawn as a bar through the dot, `value` ±
    /// `pm` ([`crate::session::FigureSes`], #2085); `None` where core
    /// gives none.
    pub pm: Option<f64>,
    /// The bar's ends, `[lo, hi]`, as every surface draws it
    /// ([`pm_bar`]: a beat error's stops at 0); `None` with no `pm`
    /// (#2893).
    pub bar: Option<[f64; 2]>,
    /// The full-wind test's figure at this position, on a later state.
    pub full_wind: Option<f64>,
    /// `value` and `full_wind` as written beside a chart's title and in a
    /// table, with the unit and a true minus: "+10.2 s/d", "−0.5 s/d".
    pub text: Option<String>,
    pub full_wind_text: Option<String>,
    /// `value` bare, as a table cell under its column's unit writes it:
    /// "+10.2", "−0.5" (the 11-04 units rule).
    pub figure: Option<String>,
    /// `figure` with its ± after it where it has one, as the app's
    /// Positions Test table writes the cell: "+10.2 ± 0.3" (core
    /// [`crate::figure_text::figure_with_pm`], the ± rounded up, #1576);
    /// the same as `figure` with no ± (#2893).
    pub figure_pm: Option<String>,
    /// The hover: the name and this test's figure with its unit,
    /// "Crown Up (CU, 3H) +10.2 s/d", and the full-wind figure after it
    /// where there is one.
    pub hover: String,
    /// The hover without the name, as a chart beside the first writes
    /// it: "328° (Full wind test 302°)" (Hugh on #1785), or "–" where
    /// this test has no figure.
    pub figures: String,
}

/// Which of the three averages a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AverageOf {
    All,
    Vertical,
    Horizontal,
}

/// A grey dashed reference line at one of this test's averages.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AverageLine {
    pub of: AverageOf,
    /// Its name above the plot: "Average", "Vertical", "Horizontal".
    pub name: &'static str,
    pub value: f64,
    /// `value` with its unit and a true minus: "+6.6 s/d".
    pub text: String,
    /// `value` bare, for a table cell: "+6.6".
    pub figure: String,
    /// "Vertical +6.6 s/d".
    pub hover: String,
}

/// One measure's position line for one state of wind.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PositionLine {
    pub series: SeriesKind,
    /// The chart's name: "Rate".
    pub title: &'static str,
    /// The unit under the axis: "s/d", "°", "ms".
    pub unit: &'static str,
    /// Horizontal lanes first, then vertical, each in the table's order.
    pub lanes: Vec<Lane>,
    /// The averages that exist, in the order Average, Vertical,
    /// Horizontal.
    pub averages: Vec<AverageLine>,
    /// The key, on a later state only: what the solid and the hollow dots
    /// are.
    pub key: Option<[&'static str; 2]>,
    /// The least and greatest value drawn (dots of both tests and the
    /// averages), for the axis to hold; `None` with nothing to draw.
    pub extent: Option<[f64; 2]>,
    /// The value axis every surface draws: the extent padded
    /// ([`chart_scale::data_range`]), a beat error's from no lower than 0,
    /// and snapped to round ends ([`chart_scale::round_ends`]), as
    /// `[lo, hi, step]`. A chart read again keeps the axis it drew while
    /// that still frames the values ([`kept_axis`]).
    pub axis: Option<[f64; 3]>,
}

/// The figure a position's lane shows for `kind`.
fn figure(v: &PositionValue, kind: SeriesKind) -> Option<f64> {
    match kind {
        SeriesKind::Rate => v.rate_s_per_day,
        SeriesKind::Amplitude => v.amplitude_deg,
        SeriesKind::BeatError => v.beat_error_ms,
    }
    .filter(|x| x.is_finite())
}

/// The standard error of a position's figure for `kind`, where it has
/// that figure and core gives it one.
fn figure_se(v: &PositionValue, kind: SeriesKind) -> Option<f64> {
    figure(v, kind)?;
    match kind {
        SeriesKind::Rate => v.ses.rate,
        SeriesKind::Amplitude => v.ses.amplitude,
        SeriesKind::BeatError => v.ses.beat_error,
    }
    .filter(|e| e.is_finite() && *e > 0.0)
}

/// A figure with its unit as a screen writes it, a negative one with a
/// true minus: "−0.5 s/d".
pub fn screen(kind: SeriesKind, v: f64) -> String {
    crate::figure_text::true_minus(&kind.fmt(v))
}

/// A measure's value axis, [lo, hi, step], over `values`: their range
/// rounded to whole steps, a beat error's from no lower than 0, since it
/// is a size (Walter on #1742). The step is never finer than the figure
/// it frames, 0.1 s/d, 1° or 0.01 ms (#1749): one position, or several
/// this close, would else step by hundredths of a figure read to tenths.
/// The one axis rule for every chart of a measure's values. None for no
/// values.
pub fn value_axis(kind: SeriesKind, values: &[f64]) -> Option<[f64; 3]> {
    let (lo, hi) = chart_scale::data_range(values)?;
    // Never narrower than a few of the figure, about the values' middle:
    // one position, or several this close, would else span tenths and
    // re-centre at each re-read (#1953, as #1943's poise dial).
    let least = least_span(kind);
    let (lo, hi) = if hi - lo < least {
        let mid = (lo + hi) / 2.0;
        (mid - least / 2.0, mid + least / 2.0)
    } else {
        (lo, hi)
    };
    // A beat error is a size: its axis starts at 0 at the lowest, and a
    // widened span moves up off 0 whole rather than being cut (Norm).
    let (lo, hi) = match kind {
        SeriesKind::BeatError if lo < 0.0 => (0.0, hi - lo),
        _ => (lo, hi),
    };
    let finest = 10f64.powi(-(kind.digits() as i32));
    let (lo, hi, step) = match chart_scale::round_ends(lo, hi) {
        (_, _, step) if step < finest => chart_scale::round_ends_at(lo, hi, finest),
        ends => ends,
    };
    Some([lo, hi, step])
}

/// The value axis a chart that is read again and again keeps (#2346):
/// the one it last drew, `held`, while that still holds `values` and is
/// no more than [`chart_scale::HOLD_SPAN_RATIO`] times as wide as a fresh
/// [`value_axis`] ([`chart_scale::holds`], the strip's keep test); else
/// the fresh one. So a figure that moves by a tenth never moves the axis:
/// it moves only when a value would leave it, or the values have drawn in
/// to well under its width. None for no values.
pub fn kept_axis(kind: SeriesKind, held: Option<[f64; 3]>, values: &[f64]) -> Option<[f64; 3]> {
    let fresh = value_axis(kind, values)?;
    let finite = values.iter().copied().filter(|v| v.is_finite());
    let lo = finite.clone().fold(f64::INFINITY, f64::min);
    let hi = finite.fold(f64::NEG_INFINITY, f64::max);
    match held {
        Some(h) if chart_scale::holds((h[0], h[1]), (lo, hi), (fresh[0], fresh[1])) => Some(h),
        _ => Some(fresh),
    }
}

/// The Average, Vertical and Horizontal lines of `state`'s `kind`, each
/// where its group has a mean ([`has_mean`]). For a test of `list`, a
/// list other than the six (#3062), the lines are its table's (Norm 203
/// on #3150): the Average is the state's own over the list's stops read
/// ([`crate::stop::table::positions_figures`]), and a group's line is
/// drawn only when all its positions are in the list
/// ([`crate::stop::table::group_in`]), over those positions alone.
fn average_lines(
    state: &StateIndices,
    kind: SeriesKind,
    list: Option<&[Stop]>,
) -> Vec<AverageLine> {
    let Some(list) = list else {
        return group_lines(&state.positions, kind, &[None, VERTICAL, HORIZONTAL]);
    };
    let all = match kind {
        SeriesKind::Rate => state.x,
        SeriesKind::Amplitude => state.amplitude_mean,
        SeriesKind::BeatError => state.beat_error_mean,
    };
    let named: Vec<PositionValue> = state
        .positions
        .iter()
        .filter(|v| Position::ALL.contains(&v.position))
        .cloned()
        .collect();
    let groups: Vec<_> = [VERTICAL, HORIZONTAL]
        .into_iter()
        .filter(|g| g.is_some_and(|g| crate::stop::table::group_in(list, g)))
        .collect();
    all.filter(|x| x.is_finite())
        .map(|v| average_line(AverageOf::All, AVERAGE, kind, v))
        .into_iter()
        .chain(group_lines(&named, kind, &groups))
        .collect()
}

const VERTICAL: Option<PositionGroup> = Some(PositionGroup::Vertical);
const HORIZONTAL: Option<PositionGroup> = Some(PositionGroup::Horizontal);

/// The lines of `groups` (None for every position) over `positions`,
/// each where its group has a mean ([`has_mean`]).
fn group_lines(
    positions: &[PositionValue],
    kind: SeriesKind,
    groups: &[Option<PositionGroup>],
) -> Vec<AverageLine> {
    groups
        .iter()
        // Typed angles have no group line of their own (#3062, A1d2).
        .filter_map(|&group| match group {
            None => Some((AverageOf::All, AVERAGE, None)),
            Some(PositionGroup::Vertical) => {
                Some((AverageOf::Vertical, PositionGroup::Vertical.name(), group))
            }
            Some(PositionGroup::Horizontal) => Some((
                AverageOf::Horizontal,
                PositionGroup::Horizontal.name(),
                group,
            )),
            Some(PositionGroup::Typed) => None,
        })
        // A mean of one position is that position: no line until two are
        // read (#1959, Walter on #2013).
        .filter(|&(_, _, group)| {
            has_mean(
                positions
                    .iter()
                    .filter(|v| group.is_none_or(|g| g.holds(v.position)))
                    .map(|v| figure(v, kind)),
            )
        })
        .filter_map(|(of, name, group)| {
            let value = group_mean(positions, kind, group).filter(|x| x.is_finite())?;
            Some(average_line(of, name, kind, value))
        })
        .collect()
}

/// The reference line `name` at `value`.
fn average_line(of: AverageOf, name: &'static str, kind: SeriesKind, value: f64) -> AverageLine {
    let text = screen(kind, value);
    AverageLine {
        of,
        name,
        value,
        hover: format!("{name} {text}"),
        figure: bare(kind, value),
        text,
    }
}

/// The least span of a measure's value axis: 10 s/d, 10° or 0.2 ms, so a
/// lone figure sits on a scale of some seconds, degrees or tenths of a
/// millisecond, as a timegrapher's chart does (#1953).
pub fn least_span(kind: SeriesKind) -> f64 {
    match kind {
        SeriesKind::Rate => LEAST_SPAN_S_PER_DAY,
        SeriesKind::Amplitude => LEAST_SPAN_DEG,
        SeriesKind::BeatError => LEAST_SPAN_MS,
    }
}

/// [`least_span`] of a rate, s/d.
pub const LEAST_SPAN_S_PER_DAY: f64 = 10.0;
/// [`least_span`] of an amplitude, degrees.
pub const LEAST_SPAN_DEG: f64 = 10.0;
/// [`least_span`] of a beat error, ms.
pub const LEAST_SPAN_MS: f64 = 0.2;

/// A figure bare, as a table cell under its column's unit writes it, a
/// negative one with a true minus: "−0.5".
pub fn bare(kind: SeriesKind, v: f64) -> String {
    crate::figure_text::true_minus(&kind.number(v))
}

/// [`bare`] with its ± after it where `pm` gives one, as a table cell
/// writes it: "+10.2 ± 0.3" (core
/// [`crate::figure_text::figure_with_pm`], at the figure's place, the ±
/// rounded up).
pub fn bare_pm(kind: SeriesKind, v: f64, pm: Option<f64>) -> String {
    crate::figure_text::true_minus(&crate::figure_text::figure_with_pm(
        v,
        pm,
        kind.digits(),
        kind == SeriesKind::Rate,
    ))
}

/// The unit as it follows a chart's axis: degrees as "°".
pub fn unit_of(kind: SeriesKind) -> &'static str {
    match kind {
        SeriesKind::Amplitude => "°",
        k => k.unit(),
    }
}

/// `state`'s position line for `kind`, with `full_wind`'s figures beside
/// it when it is a later state of wind compared with the full-wind test.
pub fn position_line(
    state: &StateIndices,
    full_wind: Option<&StateIndices>,
    kind: SeriesKind,
) -> PositionLine {
    position_line_over(state, state, full_wind, kind)
}

/// [`position_line`] with a lane for each position `every` measured, the
/// ten where a session took them, while the averages stay over `state`'s
/// positions, the six (Peter, 11-12).
pub fn position_line_over(
    state: &StateIndices,
    every: &StateIndices,
    full_wind: Option<&StateIndices>,
    kind: SeriesKind,
) -> PositionLine {
    position_line_listed(state, every, full_wind, kind, None)
}

/// [`position_line_over`] for a test of `list`, its averages its table's
/// where that is a list other than the six ([`average_lines`]).
fn position_line_listed(
    state: &StateIndices,
    every: &StateIndices,
    full_wind: Option<&StateIndices>,
    kind: SeriesKind,
    list: Option<&[Stop]>,
) -> PositionLine {
    let mut lanes = Vec::new();
    // Typed angles' lanes after the two groups, in the order read
    // ([`lane_positions`]): the table's rows, drawn (#3062, step A1d2).
    for group in PositionGroup::ALL {
        for v in every.positions.iter().filter(|v| group.holds(v.position)) {
            let value = figure(v, kind);
            let earlier = full_wind.and_then(|f| {
                f.positions
                    .iter()
                    .find(|w| w.position == v.position)
                    .and_then(|w| figure(w, kind))
            });
            let name = v.position.display_label();
            let text = value.map(|x| screen(kind, x));
            let full_wind_text = earlier.map(|e| screen(kind, e));
            let full = full_wind_text
                .as_ref()
                .map(|e| format!(" ({FULL_WIND_TEST} {e})"))
                .unwrap_or_default();
            let hover = match &text {
                Some(t) => format!("{name} {t}{full}"),
                None => format!("{name}{full}"),
            };
            let figures = match &text {
                Some(t) => format!("{t}{full}"),
                None => format!("\u{2013}{full}"),
            };
            let pm = figure_se(v, kind);
            let mut lane = Lane {
                position: v.position.common(),
                group,
                name,
                value,
                pm,
                bar: None,
                full_wind: earlier,
                text,
                full_wind_text,
                figure: value.map(|x| bare(kind, x)),
                figure_pm: value.map(|x| bare_pm(kind, x, pm)),
                hover,
                figures,
            };
            lane.bar = pm_bar(kind, &lane);
            lanes.push(lane);
        }
    }
    let averages = average_lines(state, kind, list);
    // The axis holds each ± bar whole.
    let drawn: Vec<f64> = lanes
        .iter()
        .flat_map(|l| [l.value, l.full_wind])
        .flatten()
        .chain(lanes.iter().filter_map(|l| pm_bar(kind, l)).flatten())
        .chain(averages.iter().map(|a| a.value))
        .collect();
    let extent = (!drawn.is_empty()).then(|| {
        [
            drawn.iter().copied().fold(f64::INFINITY, f64::min),
            drawn.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ]
    });
    let axis = extent.and_then(|e| value_axis(kind, &e));
    let compared = lanes.iter().any(|l| l.full_wind.is_some());
    PositionLine {
        series: kind,
        title: kind.title(),
        unit: unit_of(kind),
        lanes,
        averages,
        key: compared.then_some([THIS_TEST, FULL_WIND_TEST]),
        extent,
        axis,
    }
}

/// A lane's ± bar on a line of `kind`: from `value − pm` to `value + pm`,
/// stopped at 0 for a beat error, which is a size, as its axis is (Walter
/// 151 on #2085); `None` where the lane has no figure or no ±.
pub fn pm_bar(kind: SeriesKind, lane: &Lane) -> Option<[f64; 2]> {
    let (v, e) = lane.value.zip(lane.pm)?;
    let lo = match kind {
        SeriesKind::BeatError => (v - e).max(0.0),
        _ => v - e,
    };
    Some([lo, v + e])
}

/// One state of wind's three position lines.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StateLines {
    pub wind_h: Option<f64>,
    /// The state's heading: "Full wind", "24 h after winding", "Wind not
    /// given" ([`crate::reading_text::wind_state_title`]).
    pub name: String,
    pub rate: PositionLine,
    pub amplitude: PositionLine,
    pub beat_error: PositionLine,
}

impl Lane {
    /// The lane with its name and hover in `names` (#1994): "9 Down"
    /// for crown up in Hour Down. Its `position` keeps the stable
    /// code it is matched by.
    pub fn named_in(&self, names: PositionNames) -> Lane {
        let mut l = self.clone();
        if let Some(p) = Position::parse(self.position) {
            let name = p.label_in(names);
            l.hover = l.hover.replacen(&l.name, &name, 1);
            l.name = name;
        }
        l
    }
}

impl StateLines {
    /// The state's lines with every lane named in `names`
    /// ([`Lane::named_in`]).
    pub fn named_in(&self, names: PositionNames) -> StateLines {
        let line = |l: &PositionLine| PositionLine {
            lanes: l.lanes.iter().map(|x| x.named_in(names)).collect(),
            ..l.clone()
        };
        StateLines {
            rate: line(&self.rate),
            amplitude: line(&self.amplitude),
            beat_error: line(&self.beat_error),
            ..self.clone()
        }
    }
}

/// The position lines of each state of wind, fullest first as `states`
/// are: a later state whose wind was given is compared with the fullest
/// one, when that is the full-wind test (0 h).
pub fn state_lines(states: &[StateIndices]) -> Vec<StateLines> {
    state_lines_over(states, states)
}

/// [`state_lines`] with a lane for each position in `every`, the same
/// states over every position measured ([`Position::TEN`]), the averages
/// over `states`' own.
///
/// [`Position::TEN`]: crate::session::Position::TEN
pub fn state_lines_over(states: &[StateIndices], every: &[StateIndices]) -> Vec<StateLines> {
    state_lines_listed(states, every, None)
}

/// [`state_lines_over`] with the last state a test of `list`, its
/// averages its table's ([`average_lines`]).
fn state_lines_listed(
    states: &[StateIndices],
    every: &[StateIndices],
    list: Option<&[Stop]>,
) -> Vec<StateLines> {
    let full = every.first().filter(|s| s.wind_h == Some(0.0));
    let last = states.len().saturating_sub(1);
    states
        .iter()
        .zip(every)
        .enumerate()
        .map(|(i, (s, e))| {
            let earlier = full.filter(|_| i > 0 && s.wind_h.is_some_and(|h| h > 0.0));
            let list = list.filter(|_| i == last);
            let line = |kind| position_line_listed(s, e, earlier, kind, list);
            StateLines {
                wind_h: s.wind_h,
                name: crate::reading_text::wind_state_title(s.wind_h),
                rate: line(SeriesKind::Rate),
                amplitude: line(SeriesKind::Amplitude),
                beat_error: line(SeriesKind::BeatError),
            }
        })
        .collect()
}

/// The positions a test's lanes are over: the ten, then each dial stop
/// of `figures` round the dial from 9H (a My List holding one, #3062
/// step A2), then each of its typed stops in the order read (step A1d2).
fn lane_positions(figures: &[SourcedFigures]) -> Vec<Position> {
    let dial = Position::upright_round()
        .into_iter()
        .filter(|p| matches!(p, Position::Dial(_)) && figures.iter().any(|f| f.0 == *p));
    let mut lanes: Vec<Position> = Position::TEN.into_iter().chain(dial).collect();
    for f in figures.iter().filter(|f| f.0.is_typed()) {
        if !lanes.contains(&f.0) {
            lanes.push(f.0);
        }
    }
    lanes
}

/// One Positions Test's position lines (#1729): `figures`, a test of
/// `list`, with `more` (the 45° stops) given lanes too, and the full-wind
/// test `full`, with its own list, compared when this test's wind is
/// known and later than full ([`state_lines_over`]'s rule, which the
/// session report draws by too). Each state is its table's, from the same
/// core call ([`crate::stop::table::positions_figures`], Norm 203 on
/// #3150): over the six, the averages are of the six, the 45° stops in
/// `more` staying out of them; over any other list, the Average is the
/// table's over the list's stops read, and a group's line is drawn only
/// when all its positions are in the list. The amplitudes are compared
/// only where `lifts`, full wind's then this test's, are the same and
/// recorded (#1923): the table under the lines says why not, the one
/// place it is said.
pub fn test_lines(
    wind_h: Option<f64>,
    (figures, list): (&[SourcedFigures], &[Position]),
    more: &[SourcedFigures],
    full: Option<(&[SourcedFigures], &[Position])>,
    lifts: [Option<f64>; 2],
) -> StateLines {
    let every: Vec<SourcedFigures> = figures
        .iter()
        .chain(more.iter().filter(|m| figures.iter().all(|f| f.0 != m.0)))
        .copied()
        .collect();
    let over = |w, f: &[SourcedFigures], p: &[Position]| sourced_indices_over(w, f, p);
    let state = |w, f: &[SourcedFigures], list: &[Position]| StateIndices {
        wind_h: w,
        ..crate::stop::table::positions_figures(f, list, list).ix
    };
    let (mut states, mut lanes) = (Vec::new(), Vec::new());
    if let Some((f, l)) = full {
        states.push(state(Some(0.0), f, l));
        lanes.push(over(Some(0.0), f, &lane_positions(f)));
    }
    states.push(state(wind_h, figures, list));
    lanes.push(over(wind_h, &every, &lane_positions(&every)));
    let stops: Vec<Stop> = list.iter().map(|&p| p.into()).collect();
    let listed = (!crate::stop::table::is_the_six(&stops)).then_some(stops.as_slice());
    let mut lines = state_lines_listed(&states, &lanes, listed)
        .pop()
        .expect("this test's state is always there");
    let compared = lines.amplitude.key.is_some();
    if compared && crate::session::LiftGap::of(lifts).is_some() {
        let (s, e) = (states.last(), lanes.last());
        let this = "this test's state is always there";
        lines.amplitude = position_line_listed(
            s.expect(this),
            e.expect(this),
            None,
            SeriesKind::Amplitude,
            listed,
        );
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{sourced_indices, BeatErrorSource, FigureSes};

    fn figures(rates: &[(Position, f64, f64)]) -> Vec<SourcedFigures> {
        rates
            .iter()
            .map(|&(p, r, a)| {
                (
                    p,
                    Some(r),
                    Some(a),
                    Some(0.2),
                    Some(BeatErrorSource::Unlock),
                    FigureSes::NONE,
                )
            })
            .collect()
    }

    fn six(shift: f64) -> Vec<SourcedFigures> {
        figures(&[
            (Position::CH, 2.0 + shift, 300.0),
            (Position::CB, 4.0 + shift, 296.0),
            (Position::H3, 10.0 + shift, 270.0),
            (Position::H6, 6.0 + shift, 268.0),
            (Position::H9, 5.0 + shift, 266.0),
            (Position::H12, 7.0 + shift, 272.0),
        ])
    }

    /// Lanes run Horizontal then Vertical in the table's order; the three
    /// averages are the table's own; no key without a comparison.
    #[test]
    fn a_state_gives_its_lanes_and_averages() {
        let st = sourced_indices(Some(0.0), &six(0.0));
        let line = position_line(&st, None, SeriesKind::Rate);
        let order: Vec<&str> = line.lanes.iter().map(|l| l.position).collect();
        assert_eq!(order, ["DU", "DD", "CD", "CL", "CU", "CR"]);
        assert_eq!(line.lanes[2].group, PositionGroup::Vertical);
        assert_eq!(line.lanes[4].hover, "Crown Up (CU, 3H) +10.0 s/d");
        assert_eq!(line.lanes[4].text.as_deref(), Some("+10.0 s/d"));
        assert_eq!(line.averages[1].text, "+7.0 s/d");
        let avg: Vec<(&str, f64)> = line.averages.iter().map(|a| (a.name, a.value)).collect();
        assert_eq!(
            avg,
            [
                ("Average", 34.0 / 6.0),
                ("Vertical", 7.0),
                ("Horizontal", 3.0)
            ]
        );
        // The table's figures, from the one place averages are taken.
        assert_eq!(Some(avg[0].1), st.x);
        assert_eq!(Some(avg[1].1), st.xv);
        assert_eq!(Some(avg[2].1), st.xh);
        assert_eq!(line.key, None);
        assert_eq!(line.extent, Some([2.0, 10.0]));
        assert_eq!(line.axis, Some([0.0, 12.0, 2.0]));
        let amp = position_line(&st, None, SeriesKind::Amplitude);
        assert_eq!(amp.unit, "°");
        assert_eq!(Some(amp.averages[0].value), st.amplitude_mean);
        let be = position_line(&st, None, SeriesKind::BeatError);
        assert_eq!(Some(be.averages[0].value), st.beat_error_mean);
        // A beat error is a size: its padded axis stops at 0.
        let near: Vec<SourcedFigures> = [(Position::CH, 0.01), (Position::H3, 0.4)]
            .iter()
            .map(|&(p, b)| {
                (
                    p,
                    Some(1.0),
                    Some(270.0),
                    Some(b),
                    Some(BeatErrorSource::Unlock),
                    FigureSes::NONE,
                )
            })
            .collect();
        let be = position_line(
            &sourced_indices(Some(0.0), &near),
            None,
            SeriesKind::BeatError,
        );
        assert_eq!(be.axis.map(|a| a[0]), Some(0.0), "{:?}", be.axis);
    }

    /// A 24 h state is set against the full-wind test: each lane carries
    /// its full-wind figure, the key names both, and the extent holds both.
    #[test]
    fn a_later_state_carries_the_full_wind_figures() {
        let states = vec![
            sourced_indices(Some(0.0), &six(0.0)),
            sourced_indices(Some(24.0), &six(-3.0)),
        ];
        let lines = state_lines(&states);
        assert_eq!(lines[0].rate.key, None);
        assert_eq!(lines[0].name, "Full wind");
        assert_eq!(lines[1].name, "24 h after winding");
        let later = &lines[1].rate;
        assert_eq!(later.key, Some([THIS_TEST, FULL_WIND_TEST]));
        assert_eq!(later.lanes[0].value, Some(-1.0));
        assert_eq!(later.lanes[0].full_wind, Some(2.0));
        assert_eq!(later.extent, Some([-1.0, 10.0]));
        assert!(later.lanes[0].hover.ends_with("(Full wind test +2.0 s/d)"));
        assert_eq!(later.lanes[0].full_wind_text.as_deref(), Some("+2.0 s/d"));
        assert_eq!(later.lanes[0].text.as_deref(), Some("\u{2212}1.0 s/d"));
        assert!(later.lanes[0]
            .hover
            .starts_with("Dial Up (DU) \u{2212}1.0 s/d"));
        // No full-wind test, no comparison.
        let alone = state_lines(&states[1..]);
        assert_eq!(alone[0].rate.key, None);
    }

    /// One position, or several this close, steps its axis no finer
    /// than the figure: 0.1 s/d, 1°, 0.01 ms (Walter on #1747, #1749:
    /// −13.06 to −12.94 s/d in 0.02 steps for a lone −13.0).
    #[test]
    fn a_lone_figures_axis_steps_no_finer_than_the_figure() {
        let cases = [
            (SeriesKind::Rate, vec![-13.0], 0.1),
            (SeriesKind::Rate, vec![-13.01, -12.99], 0.1),
            (SeriesKind::Amplitude, vec![221.8], 1.0),
            (SeriesKind::BeatError, vec![0.22], 0.01),
        ];
        for (kind, values, finest) in cases {
            let [lo, hi, step] = value_axis(kind, &values).expect("an axis");
            assert!(step >= finest - 1e-12, "{kind:?} {values:?}: {step}");
            assert!(values.iter().all(|v| (lo..=hi).contains(v)), "{lo} to {hi}");
            assert!(hi > lo, "{lo} to {hi}");
            // Whole steps from end to end.
            let n = (hi - lo) / step;
            assert!((n - n.round()).abs() < 1e-6, "{lo} to {hi} by {step}");
        }
        // A wide spread keeps its own, coarser step.
        let [_, _, step] = value_axis(SeriesKind::Rate, &[-10.0, 12.0]).expect("an axis");
        assert!(step >= 5.0, "{step}");
    }

    /// One position's axis spans at least a few of the figure about it,
    /// and holds as its figure drifts by tenths at each re-read
    /// (#1953, the v1.1 shakedown: +17.4 to +17.6 s/d, then +17.8 to
    /// +18.0, then +17.7 to +17.9).
    #[test]
    fn a_lone_figures_axis_is_some_figures_wide_and_holds_still() {
        for (kind, v, nudge) in [
            (SeriesKind::Rate, 17.5, 0.1),
            (SeriesKind::Amplitude, 246.0, 1.0),
            (SeriesKind::BeatError, 0.28, 0.01),
        ] {
            let [lo, hi, step] = value_axis(kind, &[v]).expect("an axis");
            assert!(hi - lo >= least_span(kind) - 1e-9, "{kind:?}: {lo} to {hi}");
            // About the figure, not from one end of it.
            assert!(
                ((lo + hi) / 2.0 - v).abs() <= step + 1e-9,
                "{kind:?}: {lo} to {hi}"
            );
            // Ten re-reads drifting by a figure's tenth each: the axis
            // moves at most once, where its middle crosses a step, not
            // at each (as the 0.2 s/d one did).
            let mut axes: Vec<[f64; 2]> = (0..10)
                .map(|k| value_axis(kind, &[v + nudge * f64::from(k) / 10.0]).expect("an axis"))
                .map(|a| [a[0], a[1]])
                .collect();
            axes.dedup();
            assert!(axes.len() <= 2, "{kind:?}: {axes:?}");
        }
        // A regulated watch's rate either side of 0 keeps one axis about
        // it: no jump of the span from one side to the other (Norm).
        for v in [-0.05, 0.05] {
            let [lo, hi, _] = value_axis(SeriesKind::Rate, &[v]).expect("an axis");
            assert!(
                lo < 0.0 && hi > 0.0 && (lo + hi).abs() <= 2.0,
                "{v}: {lo} to {hi}"
            );
        }
        // A beat error near 0 moves its span up off 0, never cut narrower.
        let [lo, hi, _] = value_axis(SeriesKind::BeatError, &[0.05]).expect("an axis");
        assert!(lo >= 0.0 && hi - lo >= LEAST_SPAN_MS - 1e-9, "{lo} to {hi}");
    }

    /// A chart read again keeps its axis while its figure moves by
    /// tenths across the place a fresh axis re-centres (#2346, the
    /// second shakedown: 192 to 204° and 194 to 206° as 198.4° read
    /// 198.5°, three flips in 30 s); it moves when a value would leave
    /// it, and draws afresh once the values have drawn in well under it.
    #[test]
    fn a_kept_axis_holds_while_it_frames_the_values() {
        let amp = SeriesKind::Amplitude;
        // The flip a fresh axis makes, which the kept one must not: 192
        // to 202° at 199.0°, 194 to 206° at 199.1°.
        let first = value_axis(amp, &[199.0]).expect("an axis");
        assert_ne!(first, value_axis(amp, &[199.1]).expect("an axis"));
        for (kind, v, nudge) in [
            (amp, 199.0, 0.1),
            (SeriesKind::Rate, 17.0, 0.1),
            (SeriesKind::BeatError, 0.3, 0.01),
        ] {
            let fresh = |x: f64| value_axis(kind, &[x]).expect("an axis");
            assert_ne!(fresh(v - nudge), fresh(v + nudge), "{kind:?}");
            let mut held = None;
            let mut axes = Vec::new();
            // Read again and again a tenth to either side, many times
            // over: one axis throughout.
            for k in 0..60 {
                let x = v + nudge * f64::from(k % 3) - nudge;
                held = kept_axis(kind, held, &[x]);
                axes.push(held.expect("an axis"));
            }
            axes.dedup();
            assert_eq!(axes.len(), 1, "{kind:?}: {axes:?}");
        }
        // A value that would leave the axis moves it, to frame it.
        let [_, hi, _] = first;
        let out = kept_axis(amp, Some(first), &[hi + 1.0]).expect("an axis");
        assert_ne!(out, first);
        assert!(out[0] < hi + 1.0 && hi + 1.0 < out[1], "{out:?}");
        let [lo, _, _] = first;
        let out = kept_axis(amp, Some(first), &[lo - 1.0]).expect("an axis");
        assert!(out[0] < lo - 1.0 && lo - 1.0 < out[1], "{out:?}");
        // A spread kept while it holds; once its values draw in to one
        // figure, a fresh axis, not one five times as wide.
        let wide = value_axis(amp, &[180.0, 240.0]).expect("an axis");
        assert_eq!(kept_axis(amp, Some(wide), &[185.0, 238.0]), Some(wide));
        assert_eq!(
            kept_axis(amp, Some(wide), &[210.0]),
            value_axis(amp, &[210.0])
        );
        // Held at 1.5 times a fresh axis's width it keeps; at 2.5 times
        // (over chart_scale::HOLD_SPAN_RATIO) it draws afresh.
        let fresh = value_axis(amp, &[210.0]).expect("an axis");
        let [f_lo, f_hi, step] = fresh;
        let around = |k: f64| {
            let half = k * (f_hi - f_lo) / 2.0;
            Some([210.0 - half, 210.0 + half, step])
        };
        assert_eq!(kept_axis(amp, around(1.5), &[210.0]), around(1.5));
        assert_eq!(kept_axis(amp, around(2.5), &[210.0]), Some(fresh));
        // Nothing to draw, no axis.
        assert_eq!(kept_axis(amp, Some(first), &[]), None);
    }

    /// A beat error axis starts at 0, so the values themselves, not
    /// their padding (which runs below 0), decide whether it still holds
    /// them: one position at 0.02 ms and another moving by a hundredth
    /// across each place a fresh axis moves keep one axis (Vernon on
    /// #2772).
    #[test]
    fn a_kept_beat_error_axis_holds_with_a_position_near_0() {
        let be = SeriesKind::BeatError;
        let mut flips = 0;
        for k in 20..300 {
            let x = f64::from(k) / 100.0;
            let fresh = |v: f64| value_axis(be, &[0.02, v]).expect("an axis");
            if fresh(x) == fresh(x + 0.01) {
                continue;
            }
            flips += 1;
            let mut held = None;
            let mut axes = Vec::new();
            for n in 0..20 {
                held = kept_axis(be, held, &[0.02, x + 0.01 * f64::from(n % 2)]);
                axes.push(held.expect("an axis"));
            }
            axes.dedup();
            assert_eq!(axes.len(), 1, "{x}: {axes:?}");
        }
        assert!(flips > 0, "a fresh axis flips somewhere in the sweep");
    }

    /// One position draws no Average, Vertical or Horizontal line: a mean
    /// of one is that position; two Horizontal draw Average and Horizontal
    /// but not Vertical (#1959, Walter on #2013).
    #[test]
    fn an_average_needs_two_positions() {
        let one = figures(&[(Position::CH, 2.0, 300.0)]);
        let lines = state_lines(&[sourced_indices(Some(0.0), &one)]);
        assert!(
            lines[0].rate.averages.is_empty(),
            "{:?}",
            lines[0].rate.averages
        );
        let two = figures(&[(Position::CH, 2.0, 300.0), (Position::CB, 4.0, 296.0)]);
        let lines = state_lines(&[sourced_indices(Some(0.0), &two)]);
        let names: Vec<&str> = lines[0].rate.averages.iter().map(|a| a.name).collect();
        assert_eq!(names, [AVERAGE, PositionGroup::Horizontal.name()]);
    }

    /// A session of ten positions draws a lane for each of the ten, its
    /// averages over the six (Peter, 11-12).
    #[test]
    fn ten_positions_draw_ten_lanes_and_average_the_six() {
        let mut ten = six(0.0);
        ten.push((
            Position::H1h30,
            Some(100.0),
            Some(250.0),
            None,
            None,
            FigureSes::NONE,
        ));
        let six_only = vec![sourced_indices(Some(0.0), &ten)];
        let every = vec![sourced_indices_over(Some(0.0), &ten, &Position::TEN)];
        let lines = state_lines_over(&six_only, &every);
        assert_eq!(lines[0].rate.lanes.len(), 7);
        assert!(lines[0].rate.lanes.iter().any(|l| l.value == Some(100.0)));
        assert_eq!(
            lines[0].rate.averages,
            state_lines(&six_only)[0].rate.averages
        );
    }

    /// A Positions Test's lines (#1729) are the session report's rule: the
    /// 45° stops get lanes but stay out of the averages, and the full-wind
    /// test is compared only when this test's wind is known and later.
    #[test]
    fn a_test_draws_by_the_session_rule() {
        let mut more = six(9.0);
        more.push((
            Position::H1h30,
            Some(100.0),
            Some(250.0),
            None,
            None,
            FigureSes::NONE,
        ));
        let late = test_lines(
            Some(24.0),
            (&six(-3.0), &Position::ALL),
            &more,
            Some((&six(0.0), &Position::ALL)),
            [Some(52.0); 2],
        );
        assert_eq!(late.rate.lanes.len(), 7);
        assert_eq!(
            late.rate.lanes[0].value,
            Some(-1.0),
            "the test's own figure"
        );
        assert_eq!(late.rate.lanes[0].full_wind, Some(2.0));
        assert_eq!(late.rate.key, Some([THIS_TEST, FULL_WIND_TEST]));
        assert_eq!(
            late.amplitude.lanes[0].figures,
            "300° (Full wind test 300°)"
        );
        let session = state_lines(&[
            sourced_indices(Some(0.0), &six(0.0)),
            sourced_indices(Some(24.0), &six(-3.0)),
        ]);
        assert_eq!(late.rate.averages, session[1].rate.averages);
        assert_eq!(late.amplitude.averages, session[1].amplitude.averages);
        for wind in [None, Some(0.0)] {
            let alone = test_lines(
                wind,
                (&six(-3.0), &Position::ALL),
                &[],
                Some((&six(0.0), &Position::ALL)),
                [Some(52.0); 2],
            );
            assert_eq!(alone.rate.key, None, "{wind:?}");
            assert_eq!(alone.rate.lanes[0].full_wind, None, "{wind:?}");
        }
    }

    /// A test read at a lift other than the full-wind test's, or at one
    /// not recorded, draws no full-wind amplitudes, so no arrows, its
    /// hovers its own figures alone; its rate and beat error are
    /// compared all the same (#1923).
    #[test]
    fn amplitudes_at_different_lifts_are_not_compared() {
        let same = test_lines(
            Some(24.0),
            (&six(-3.0), &Position::ALL),
            &[],
            Some((&six(0.0), &Position::ALL)),
            [Some(52.0); 2],
        );
        assert!(same.amplitude.key.is_some());
        assert!(same.amplitude.lanes.iter().all(|l| l.full_wind.is_some()));
        for lifts in [[Some(52.0), Some(55.0)], [None, Some(52.0)]] {
            let apart = test_lines(
                Some(24.0),
                (&six(-3.0), &Position::ALL),
                &[],
                Some((&six(0.0), &Position::ALL)),
                lifts,
            );
            assert_eq!(apart.amplitude.key, None, "{lifts:?}");
            assert!(apart.amplitude.lanes.iter().all(|l| l.full_wind.is_none()));
            let lone = test_lines(
                Some(24.0),
                (&six(-3.0), &Position::ALL),
                &[],
                None,
                [None; 2],
            );
            assert_eq!(apart.amplitude.lanes, lone.amplitude.lanes, "{lifts:?}");
            assert_eq!(apart.rate, same.rate, "{lifts:?}");
            assert_eq!(apart.beat_error, same.beat_error, "{lifts:?}");
            for (a, b) in apart.amplitude.lanes.iter().zip(&same.amplitude.lanes) {
                assert_eq!(a.value, b.value, "each its own amplitude");
            }
        }
    }

    /// Each lane carries its figure's ± from core (#2085), none where the
    /// figure has none, and the axis holds every ± bar whole: a Dial Up
    /// rate of +2.0 ± 9.0 s/d reaches −7 and +11, past the dots alone.
    #[test]
    fn a_lane_carries_its_pm_and_the_axis_holds_its_bar() {
        let mut figs = six(0.0);
        figs[0].5 = FigureSes {
            rate: Some(9.0),
            amplitude: Some(2.0),
            beat_error: None,
        };
        let st = sourced_indices(Some(0.0), &figs);
        let line = position_line(&st, None, SeriesKind::Rate);
        let du = line.lanes.iter().find(|l| l.position == "DU").unwrap();
        assert_eq!((du.value, du.pm), (Some(2.0), Some(9.0)));
        assert!(line
            .lanes
            .iter()
            .filter(|l| l.position != "DU")
            .all(|l| l.pm.is_none()));
        let [lo, hi] = line.extent.unwrap();
        assert!(lo <= -7.0 && hi >= 11.0, "{lo} {hi}");
        let [alo, ahi, _] = line.axis.unwrap();
        assert!(alo <= -7.0 && ahi >= 11.0, "{alo} {ahi}");
        let bare = position_line(
            &sourced_indices(Some(0.0), &six(0.0)),
            None,
            SeriesKind::Rate,
        );
        assert!(bare.extent.unwrap()[0] > -7.0, "no ±, no wider axis");
        let be = position_line(&st, None, SeriesKind::BeatError);
        assert!(be.lanes.iter().all(|l| l.pm.is_none()), "no beat error ±");
        let amp = position_line(&st, None, SeriesKind::Amplitude);
        let du = amp.lanes.iter().find(|l| l.position == "DU").unwrap();
        assert_eq!(du.pm, Some(2.0));
    }

    /// A beat error is a size: a ± larger than its figure stops its bar
    /// at 0, and the axis with it (Walter 151 on #2085: 0.02 ± 0.16 ran
    /// through the lane names). A rate's bar goes below 0 as it is.
    #[test]
    fn a_beat_errors_bar_stops_at_0() {
        let mut figs = six(0.0);
        for f in &mut figs {
            f.3 = Some(0.02);
            f.4 = Some(BeatErrorSource::Unlock);
        }
        figs[0].5 = FigureSes {
            rate: Some(9.0),
            amplitude: None,
            beat_error: Some(0.16),
        };
        let st = sourced_indices(Some(0.0), &figs);
        let be = position_line(&st, None, SeriesKind::BeatError);
        let du = be.lanes.iter().find(|l| l.position == "DU").unwrap();
        assert_eq!(du.pm, Some(0.16));
        let [lo, hi] = pm_bar(SeriesKind::BeatError, du).unwrap();
        assert_eq!(lo, 0.0);
        assert!((hi - 0.18).abs() < 1e-12, "{hi}");
        assert_eq!(be.extent.unwrap()[0], 0.0);
        assert!(be.axis.unwrap()[0] >= 0.0, "{:?}", be.axis);
        let rate = position_line(&st, None, SeriesKind::Rate);
        let du = rate.lanes.iter().find(|l| l.position == "DU").unwrap();
        assert_eq!(pm_bar(SeriesKind::Rate, du), Some([-7.0, 11.0]));
    }

    /// The JSON's lanes carry what the report and the MCP view draw and
    /// write (#2893): the ±, the bar's ends as core's [`pm_bar`] gives
    /// them (a beat error's stopped at 0, never `value − pm`), and the
    /// table cell with its ± rounded up; a lane with no ± has none of the
    /// three beyond its bare figure.
    #[test]
    fn the_json_lanes_carry_their_pm_bar_and_cell() {
        let mut figs = six(0.0);
        for f in &mut figs {
            f.3 = Some(0.02);
            f.4 = Some(BeatErrorSource::Unlock);
        }
        figs[0].5 = FigureSes {
            rate: Some(0.31),
            amplitude: None,
            beat_error: Some(0.16),
        };
        let st = sourced_indices(Some(0.0), &figs);
        let lane = |kind, code: &str| {
            let line = serde_json::to_value(position_line(&st, None, kind)).unwrap();
            line["lanes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["position"] == code)
                .cloned()
                .unwrap()
        };
        let be = lane(SeriesKind::BeatError, "DU");
        assert_eq!(be["pm"], serde_json::json!(0.16));
        assert_eq!(be["bar"][0], serde_json::json!(0.0));
        assert!(
            (be["bar"][1].as_f64().unwrap() - 0.18).abs() < 1e-12,
            "{be}"
        );
        assert_eq!(be["figure_pm"], "0.02 ± 0.16");
        let rate = lane(SeriesKind::Rate, "DU");
        assert_eq!(rate["figure_pm"], "+2.0 ± 0.4", "the ± rounded up");
        let bar = rate["bar"].as_array().unwrap();
        assert!((bar[0].as_f64().unwrap() - 1.69).abs() < 1e-12, "{rate}");
        assert!((bar[1].as_f64().unwrap() - 2.31).abs() < 1e-12, "{rate}");
        let bare = lane(SeriesKind::Rate, "DD");
        assert_eq!(
            (&bare["pm"], &bare["bar"]),
            (&serde_json::Value::Null, &serde_json::Value::Null)
        );
        assert_eq!(bare["figure_pm"], bare["figure"]);
        assert_eq!(bare["figure_pm"], "+4.0");
    }

    /// A test holding a dial stop (a My List of 12H45, #3062 step A2)
    /// draws it a lane of its own, after the ten, named as the table
    /// names it (Walter 212 on #3148).
    #[test]
    fn a_dial_stop_gets_a_lane_of_its_own() {
        let dial = Position::at_quarters(3);
        let mut more = six(0.0);
        more.push((dial, Some(7.0), Some(260.0), None, None, FigureSes::NONE));
        let lines = test_lines(None, (&six(0.0), &Position::ALL), &more, None, [None; 2]);
        let lane = lines
            .rate
            .lanes
            .iter()
            .find(|l| l.position == "12H45")
            .expect("a lane for 12H45");
        assert_eq!(lane.value, Some(7.0));
        assert_eq!(lane.name, dial.display_label());
        assert_eq!(lines.rate.lanes.last().map(|l| l.position), Some("12H45"));
    }

    /// A test holding typed angles (a My List of DU, Wrist Out and Flat
    /// Typed on dial up's angles, #3062 step A1d2) draws a lane for each
    /// stop the table has: DU in Horizontal, then each typed stop in a
    /// Typed group of its own, in the order read, by its name and its
    /// own figure; Flat Typed is never drawn as dial up (Walter 214,
    /// Vernon 293 on #3152).
    #[test]
    fn typed_angles_get_lanes_of_their_own() {
        let typed = |name: &str, tilt: f64, rotation: f64| {
            crate::stop::Stop::typed(name, tilt, rotation)
                .ok()
                .and_then(|s| s.key())
                .expect("typed angles have a key")
        };
        let (wrist, flat) = (
            typed("Wrist Out", 30.0, 90.0),
            typed("Flat Typed", 90.0, 90.0),
        );
        let read = figures(&[
            (Position::CH, 2.0, 300.0),
            (wrist, 20.0, 280.0),
            (flat, -10.0, 290.0),
        ]);
        let list = [Position::CH, wrist, flat];
        let lines = test_lines(None, (&read, &list), &read, None, [None; 2]);
        for line in [&lines.rate, &lines.amplitude] {
            let lanes: Vec<(&str, PositionGroup)> =
                line.lanes.iter().map(|l| (l.position, l.group)).collect();
            assert_eq!(
                lanes,
                [
                    ("DU", PositionGroup::Horizontal),
                    ("Wrist Out", PositionGroup::Typed),
                    ("Flat Typed", PositionGroup::Typed),
                ]
            );
        }
        let lane = &lines.rate.lanes[1];
        assert_eq!(lane.value, Some(20.0));
        assert_eq!(lane.name, "Wrist Out");
        assert_eq!(lane.text.as_deref(), Some("+20.0 s/d"));
        assert_eq!(lines.rate.lanes[2].value, Some(-10.0));
        assert_eq!(PositionGroup::Typed.name(), "Typed");
        // The list's Average, over all three stops read, the table's;
        // no Horizontal line, with DD not in the list, and none of
        // Typed (#3151's rule).
        let avg: Vec<(&str, f64)> = lines
            .rate
            .averages
            .iter()
            .map(|a| (a.name, a.value))
            .collect();
        assert_eq!(avg.len(), 1, "{avg:?}");
        assert_eq!(avg[0].0, AVERAGE);
        assert!((avg[0].1 - 4.0).abs() < 1e-9, "{avg:?}");
    }

    /// A test of a list other than the six draws its table's Average,
    /// over every stop of the list read, and no Vertical or Horizontal
    /// line unless all their positions are in the list (Norm 203 on
    /// #3150): the issue's My List of DU, 3 Down, 6:45 Down and 12:45 Down (Hour
    /// Down; 9H, two dial stops), one of DU, 3 Down and 1:30 Down (7H30), and
    /// one of DU, 3 Down and 6 Down (two of the four verticals).
    #[test]
    fn a_list_draws_its_tables_average() {
        let lists = [
            vec![
                Position::CH,
                Position::H9,
                Position::at_quarters(3),
                Position::at_quarters(27),
            ],
            vec![Position::CH, Position::H9, Position::H7h30],
            // Two of the verticals, not all four (Vernon 292's mutant M4).
            vec![Position::CH, Position::H9, Position::H12],
        ];
        for list in lists {
            let read: Vec<(Position, f64, f64)> = list
                .iter()
                .zip([-60.0, -82.4, -55.0, -70.2])
                .map(|(&p, r)| (p, r, 280.0 + r / 10.0))
                .collect();
            let f = figures(&read);
            let table = crate::stop::table::positions_figures(&f, &list, &list).ix;
            let lines = test_lines(None, (&f, &list), &[], None, [None; 2]);
            for (line, want) in [
                (&lines.rate, table.x),
                (&lines.amplitude, table.amplitude_mean),
                (&lines.beat_error, table.beat_error_mean),
            ] {
                let avg: Vec<(&str, f64)> =
                    line.averages.iter().map(|a| (a.name, a.value)).collect();
                assert_eq!(avg, [(AVERAGE, want.unwrap())], "{list:?}");
            }
            let mean = read.iter().map(|r| r.1).sum::<f64>() / read.len() as f64;
            assert!(
                (lines.rate.averages[0].value - mean).abs() < 1e-9,
                "{list:?}"
            );
            assert_eq!(lines.rate.lanes.len(), list.len(), "a lane per stop read");
        }
    }

    /// A list holding a whole group draws that group's line over its own
    /// positions, as the table's group figures are (the Ten: the 45° stops
    /// are in the Average, not in the Vertical line), while the six draw
    /// as before (Norm 203 on #3150).
    #[test]
    fn a_list_draws_a_whole_group_over_its_positions() {
        let mut ten = six(0.0);
        ten.extend(figures(&[
            (Position::H1h30, 20.0, 250.0),
            (Position::H4h30, 22.0, 252.0),
            (Position::H7h30, 24.0, 254.0),
            (Position::H10h30, 26.0, 256.0),
        ]));
        let lines = test_lines(None, (&ten, &Position::TEN), &[], None, [None; 2]);
        let of_six = sourced_indices(None, &six(0.0));
        let avg: Vec<(&str, f64)> = lines
            .rate
            .averages
            .iter()
            .map(|a| (a.name, a.value))
            .collect();
        assert_eq!(
            avg,
            [
                (AVERAGE, 12.6),
                ("Vertical", of_six.xv.unwrap()),
                ("Horizontal", of_six.xh.unwrap()),
            ]
        );
        let six_lines = test_lines(None, (&six(0.0), &Position::ALL), &[], None, [None; 2]);
        let session = state_lines(&[of_six]);
        assert_eq!(six_lines.rate.averages, session[0].rate.averages);
        assert_eq!(
            six_lines.beat_error.averages,
            session[0].beat_error.averages
        );
    }

    /// A 24 hour half of a list read at another lift than its full-wind
    /// test draws its amplitude line uncompared, and still its table's
    /// Average alone, over the list (Vernon 292's mutant M7 on #3151).
    #[test]
    fn a_list_half_at_another_lift_draws_its_tables_amplitude_average() {
        let list = [Position::CH, Position::H9, Position::H7h30];
        let read = |shift: f64| {
            figures(&[
                (Position::CH, 2.0 + shift, 300.0),
                (Position::H9, 5.0 + shift, 270.0),
                (Position::H7h30, 9.0 + shift, 250.0),
            ])
        };
        let (full, half) = (read(0.0), read(-3.0));
        let table = crate::stop::table::positions_figures(&half, &list, &list).ix;
        let lines = test_lines(
            Some(24.0),
            (&half, &list),
            &[],
            Some((&full, &list)),
            [Some(52.0), Some(55.0)],
        );
        assert_eq!(lines.amplitude.key, None, "not compared");
        let avg: Vec<(&str, f64)> = lines
            .amplitude
            .averages
            .iter()
            .map(|a| (a.name, a.value))
            .collect();
        assert_eq!(avg, [(AVERAGE, table.amplitude_mean.unwrap())]);
        assert!((avg[0].1 - 820.0 / 3.0).abs() < 1e-9, "over all three");
    }
}
