//! Source-aware position and session aggregates, sharing the legacy estimator.
use super::*;
use crate::figure_text::{base_digits, printed_change};
use crate::take_context::EDGE_S;

/// Position, rate, amplitude, unsigned beat error, its known source, and
/// the figures' standard errors.
pub type SourcedFigures = (
    Position,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<BeatErrorSource>,
    FigureSes,
);

/// A reading's figures as a position's table and chart take them: the
/// one place a reading's [`Measurement`] becomes [`SourcedFigures`]
/// (`session`, the Positions Test and Dynamic Poise tables, a take's
/// This Take table).
pub fn sourced(position: Position, m: &Measurement) -> SourcedFigures {
    (
        position,
        m.rate_s_per_day,
        m.amplitude_deg,
        m.beat_error(),
        m.beat_error_source,
        FigureSes::of(m),
    )
}

/// The standard errors of a position's rate (s/d), amplitude (°) and beat
/// error (ms): the ± a table writes beside each figure and a chart draws
/// through its dot (#2085). Each is core's one ± (`confidence.rs`), so
/// `None` wherever that gives none: fewer than
/// [`crate::confidence::MIN_NOISE_VALUES`] values to read the noise from
/// (#1576), or readings that repeat exactly. In the JSON, each
/// position's `rate_se_s_per_day`, `amplitude_se_deg` and
/// `beat_error_se_ms` (#2893), and a saved test's rows keep them under
/// the same names (none in a save from before).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FigureSes {
    #[serde(rename = "rate_se_s_per_day")]
    pub rate: Option<f64>,
    #[serde(rename = "amplitude_se_deg")]
    pub amplitude: Option<f64>,
    #[serde(rename = "beat_error_se_ms")]
    pub beat_error: Option<f64>,
}

impl FigureSes {
    /// No ± for any figure: figures kept without their readings.
    pub const NONE: FigureSes = FigureSes {
        rate: None,
        amplitude: None,
        beat_error: None,
    };

    /// A reading's ±s, as its [`Measurement`]'s confidence gives them.
    /// The beat error's is of the unlock, so it goes with the figure only
    /// where that is from the unlock; from the drop, the figure has none.
    pub fn of(m: &Measurement) -> Self {
        let Some(c) = m.confidence else {
            return Self::NONE;
        };
        FigureSes {
            rate: c.rate.se.filter(|_| m.rate_s_per_day.is_some()),
            amplitude: c.amplitude.se.filter(|_| m.amplitude_deg.is_some()),
            beat_error: c
                .beat_error
                .se
                .filter(|_| m.beat_error_source == Some(BeatErrorSource::Unlock)),
        }
    }
}

/// The ± of a mean of readings, each given with its own ±: √(Σ se²)/n, the
/// readings of separate stretches taken as independent. A position read
/// once keeps its reading's ±. `None` with no readings, or where any of
/// them has none, as a ± is never guessed for part of a mean.
pub fn mean_se(ses: impl IntoIterator<Item = Option<f64>>) -> Option<f64> {
    let (mut sum, mut n) = (0.0, 0usize);
    for se in ses {
        let se = se.filter(|s| s.is_finite() && *s > 0.0)?;
        sum += se * se;
        n += 1;
    }
    (n > 0).then(|| sum.sqrt() / n as f64)
}

/// Position averages and state indices, choosing one known beat-error source.
/// Values with unknown provenance remain available to callers as individual rows,
/// but never enter a pooled beat-error figure.
pub fn sourced_indices(wind_h: Option<f64>, figures: &[SourcedFigures]) -> StateIndices {
    sourced_indices_over(wind_h, figures, &Position::ALL)
}

/// Which positions a session's characteristic values are over
/// ([`sourced_indices`]), said where it read any other (#3153).
pub const SIX_ONLY_NOTE: &str = "The characteristic values take in only Dial Up, Dial Down, \
    Crown Up, Crown Down, Crown Left and Crown Right; the other positions read are not in them.";

/// [`SIX_ONLY_NOTE`] where `read` holds a position outside
/// [`Position::ALL`]: a 45° stop or typed angles.
pub fn six_only_note(read: impl IntoIterator<Item = Position>) -> Option<&'static str> {
    read.into_iter()
        .any(|p| !Position::ALL.contains(&p))
        .then_some(SIX_ONLY_NOTE)
}

/// [`sourced_indices`] over `over`, the positions a test takes in: the
/// six for the Positions Test and `session`, the eight upright stops
/// ([`Position::UPRIGHT`]) for a Dynamic Poise test. Figures of other
/// positions are left out of the means.
pub fn sourced_indices_over(
    wind_h: Option<f64>,
    figures: &[SourcedFigures],
    over: &[Position],
) -> StateIndices {
    let positions: Vec<PositionValue> = over
        .iter()
        .filter_map(|&p| {
            let rs: Vec<&SourcedFigures> = figures.iter().filter(|f| f.0 == p).collect();
            if rs.is_empty() {
                return None;
            }
            let selected = select_beat_errors(rs.iter().map(|r| r.3.zip(r.4)));
            let values = selected.values.iter().map(|(_, value)| *value);
            // Each figure's ± is of the mean of the very readings its
            // figure is the mean of (#2085).
            let ses = FigureSes {
                rate: mean_se(rs.iter().filter(|f| f.1.is_some()).map(|f| f.5.rate)),
                amplitude: mean_se(rs.iter().filter(|f| f.2.is_some()).map(|f| f.5.amplitude)),
                beat_error: mean_se(selected.values.iter().map(|(i, _)| rs[*i].5.beat_error)),
            };
            Some(PositionValue {
                position: p,
                rate_s_per_day: mean_of(rs.iter().filter_map(|f| f.1)),
                amplitude_deg: mean_of(rs.iter().filter_map(|f| f.2)),
                beat_error_ms: mean_of(values),
                ses,
                beat_error_source: selected.beat_error_source,
                beat_error_sources: selected.beat_error_sources,
                caveats: source_caveats(&selected, rs.iter().copied()),
                readings: rs.len(),
            })
        })
        .collect();
    let rate = |pred: &dyn Fn(Position) -> bool| -> Vec<f64> {
        positions
            .iter()
            .filter(|v| pred(v.position))
            .filter_map(|v| v.rate_s_per_day)
            .collect()
    };
    let amp = |pred: &dyn Fn(Position) -> bool| -> Vec<f64> {
        positions
            .iter()
            .filter(|v| pred(v.position))
            .filter_map(|v| v.amplitude_deg)
            .collect()
    };
    let all = |_: Position| true;
    let vert = |p: Position| p.is_vertical();
    let hor = |p: Position| p.is_horizontal();
    use crate::steadiness::SeriesKind::{Amplitude, BeatError, Rate};
    let xh = group_mean(&positions, Rate, Some(PositionGroup::Horizontal));
    let xv = group_mean(&positions, Rate, Some(PositionGroup::Vertical));
    let ah = group_mean(&positions, Amplitude, Some(PositionGroup::Horizontal));
    let av = group_mean(&positions, Amplitude, Some(PositionGroup::Vertical));
    let get = |p: Position| {
        positions
            .iter()
            .find(|v| v.position == p)
            .and_then(|v| v.rate_s_per_day)
    };
    let selected = select_beat_errors(
        positions
            .iter()
            .map(|p| p.beat_error_ms.zip(p.beat_error_source)),
    );
    let beat_errors: Vec<_> = selected.values.iter().map(|(_, value)| *value).collect();
    let mut ix = StateIndices {
        wind_h,
        run: None,
        x: group_mean(&positions, Rate, None),
        xh,
        xv,
        d_rate: spread(rate(&all).into_iter()),
        d_amplitude: spread(amp(&all).into_iter()),
        dv_rate: spread(rate(&vert).into_iter()),
        dh_rate: spread(rate(&hor).into_iter()),
        dvh_rate: xv.zip(xh).map(|(v, h)| v - h),
        dvh_amplitude: av.zip(ah).map(|(v, h)| v - h),
        di: get(Position::H6).zip(get(Position::CH)).map(|(a, b)| a - b),
        amplitude_mean: group_mean(&positions, Amplitude, None),
        beat_error_mean: group_mean(&positions, BeatError, None),
        d_beat_error: spread(beat_errors.iter().copied()),
        beat_error_max: largest_beat_error(&positions),
        beat_error_max_se_ms: None,
        beat_error_source: selected.beat_error_source,
        beat_error_sources: selected.beat_error_sources,
        caveats: source_caveats(&selected, figures.iter()),
        positions,
    };
    // The JSON's copy of the one ± ([`StateIndices::beat_error_max_se`]).
    ix.beat_error_max_se_ms = ix.beat_error_max_se();
    ix
}

/// The largest unsigned beat error over a state's positions, ms, and the
/// position it was read in (#2364).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LargestBeatError {
    pub position: Position,
    pub beat_error_ms: f64,
}

impl LargestBeatError {
    /// The figure and where it was read, with its ± after it where `se`
    /// gives one and its position named in `names` (#1994): "0.45 ± 0.02
    /// ms in Dial Up (DU)", the words every report gives it in, written as
    /// every table cell writes a ± ([`crate::figure_text::figure_with_pm`]).
    /// Its ± is [`StateIndices::beat_error_max_se`].
    pub fn words_pm_in(
        self,
        se: Option<f64>,
        names: crate::position_names::PositionNames,
    ) -> String {
        format!(
            "{} ms in {}",
            crate::figure_text::figure_with_pm(
                self.beat_error_ms,
                se,
                crate::figure_text::base_digits::BEAT_ERROR,
                false
            ),
            self.position.label_in(names)
        )
    }
}

/// The largest of the positions' unsigned beat errors and its position:
/// the one place it is chosen (#2364). It follows the mean's rules: only
/// the source [`select_beat_errors`] picks over every position counts,
/// and it needs [`MEAN_LEAST_POSITIONS`] positions of that source, as the
/// largest of one position is that position. Of equal values, the first
/// in `positions`' order is named.
pub fn largest_beat_error(positions: &[PositionValue]) -> Option<LargestBeatError> {
    let selected = select_beat_errors(
        positions
            .iter()
            .map(|v| v.beat_error_ms.zip(v.beat_error_source)),
    );
    if selected.values.len() < MEAN_LEAST_POSITIONS {
        return None;
    }
    let (i, value) =
        selected
            .values
            .iter()
            .copied()
            .reduce(|best, next| if next.1 > best.1 { next } else { best })?;
    Some(LargestBeatError {
        position: positions[i].position,
        beat_error_ms: value,
    })
}

/// Horizontal (dial up and down) or vertical (crown or any upright
/// stop): the split a watchmaker reads a Positions Test by. Typed angles
/// of a take made before #3705 are in neither: they are a group of their own, drawn after
/// the two with no mean of their own (#3062, step A1d2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionGroup {
    Horizontal,
    Vertical,
    Typed,
}

impl PositionGroup {
    /// Every group, in the order the charts draw their lanes.
    pub const ALL: [PositionGroup; 3] = [
        PositionGroup::Horizontal,
        PositionGroup::Vertical,
        PositionGroup::Typed,
    ];

    /// Whether `p` is in the group: typed angles are in neither
    /// Horizontal nor Vertical ([`Position::Typed`]).
    pub fn holds(self, p: Position) -> bool {
        match self {
            PositionGroup::Horizontal => p.is_horizontal(),
            PositionGroup::Vertical => p.is_vertical(),
            PositionGroup::Typed => p.is_typed(),
        }
    }

    /// The group's name as a chart and a table write it.
    pub fn name(self) -> &'static str {
        match self {
            PositionGroup::Horizontal => "Horizontal",
            PositionGroup::Vertical => "Vertical",
            PositionGroup::Typed => "Typed",
        }
    }
}
/// The fewest positions a mean is shown over: a mean of one position is
/// that position, so the Average, its line and From Average come with the
/// second (#1959).
pub const MEAN_LEAST_POSITIONS: usize = 2;

/// Whether `figures`, one per position, have a mean worth showing: at
/// least [`MEAN_LEAST_POSITIONS`] of them read. The one rule for the
/// tables' Average rows, From Average and the plots' average lines.
pub fn has_mean<T>(figures: impl IntoIterator<Item = Option<T>>) -> bool {
    figures.into_iter().flatten().count() >= MEAN_LEAST_POSITIONS
}

/// The mean of the positions' `kind` over `group` (all of them with
/// `None`): the one place a state's averages are taken, the table's and
/// the position line's alike (#1729). A beat error's mean is over the one
/// known source [`select_beat_errors`] picks over every position, so the
/// groups' means are of the same source as the whole one; a group with
/// no reading from it has no mean, never one from the other source
/// (Norm on #1742).
pub fn group_mean(
    positions: &[PositionValue],
    kind: crate::steadiness::SeriesKind,
    group: Option<PositionGroup>,
) -> Option<f64> {
    mean_of(group_values(positions, kind, group)?.into_iter())
}

/// How many positions [`group_mean`] takes its mean of `kind` over
/// `group` from, by the same selection: 0 where it gives no mean. For a
/// surface that says what an average is of (#2010, Norm 134 on #2877):
/// a beat error's count is of the chosen source alone.
pub fn group_count(
    positions: &[PositionValue],
    kind: crate::steadiness::SeriesKind,
    group: Option<PositionGroup>,
) -> usize {
    group_values(positions, kind, group).map_or(0, |v| v.iter().filter(|x| x.is_finite()).count())
}

/// What a mean over `over` of the `measured` positions is of, to follow
/// its figure's name: "the mean of 5 of the 6 positions measured"; `mean`,
/// whether there is one, as a list of stops has none from one reading
/// (#2922).
pub fn mean_of_words(over: usize, measured: usize, mean: bool) -> String {
    match (over, measured) {
        (0, 1) => "the one position measured gives none".into(),
        (0, n) => format!("none of the {n} positions measured gives one"),
        (1, 1) if !mean => "one position measured is too few for a mean".into(),
        (1, n) if !mean => {
            format!("only 1 of the {n} positions measured gives one, too few for a mean")
        }
        (1, 1) => "from the one position measured".into(),
        (1, n) => format!("from 1 of the {n} positions measured"),
        (o, n) if o == n => format!("the mean of the {n} positions measured"),
        (o, n) => format!("the mean of {o} of the {n} positions measured"),
    }
}

/// The values [`group_mean`] takes its mean of, or `None` where it gives
/// none: a beat error's of the one source [`select_beat_errors`] picks
/// over every position, and only from [`MEAN_LEAST_POSITIONS`] of them.
fn group_values(
    positions: &[PositionValue],
    kind: crate::steadiness::SeriesKind,
    group: Option<PositionGroup>,
) -> Option<Vec<f64>> {
    use crate::steadiness::SeriesKind;
    let inside = |v: &PositionValue| group.is_none_or(|g| g.holds(v.position));
    let kept = positions.iter().filter(|v| inside(v));
    match kind {
        SeriesKind::Rate => Some(kept.filter_map(|v| v.rate_s_per_day).collect()),
        SeriesKind::Amplitude => Some(kept.filter_map(|v| v.amplitude_deg).collect()),
        SeriesKind::BeatError => {
            let selected = select_beat_errors(
                positions
                    .iter()
                    .map(|v| v.beat_error_ms.zip(v.beat_error_source)),
            );
            // A mean of one position is that position, counted over the
            // positions of the chosen source in the group (Norm on #2154).
            let values: Vec<f64> = selected
                .values
                .iter()
                .filter(|(i, _)| inside(&positions[*i]))
                .map(|(_, value)| *value)
                .collect();
            (values.len() >= MEAN_LEAST_POSITIONS).then_some(values)
        }
    }
}

impl StateIndices {
    /// The state in words ([`crate::reading_text::state_words`]).
    pub fn words(&self) -> String {
        crate::reading_text::state_words(self.wind_h, self.run.as_deref())
    }

    /// The ± of the largest beat error ([`Self::beat_error_max`]): the ±
    /// of its named position's figure, the mean of that position's
    /// readings ([`mean_se`]); for a position read once, the ± its row
    /// writes (Norm 138 on #2885: the largest gets no method of its own).
    /// `None` where there is no largest, or that position's figure has no
    /// ± ([`FigureSes`]).
    pub fn beat_error_max_se(&self) -> Option<f64> {
        let max = self.beat_error_max?;
        self.positions
            .iter()
            .find(|v| v.position == max.position)?
            .ses
            .beat_error
    }

    /// The largest beat error with its ± and its position, as a table
    /// writes it under its rows ([`LargestBeatError::words_pm_in`]); `None`
    /// where core gives no largest.
    pub fn beat_error_max_words(
        &self,
        names: crate::position_names::PositionNames,
    ) -> Option<String> {
        self.beat_error_max
            .map(|m| m.words_pm_in(self.beat_error_max_se(), names))
    }

    /// [`Self::beat_error_max_words`] as the sentence under a positions
    /// table and in its CSV: "Largest beat error: 0.70 ± 0.03 ms in Crown
    /// Left (CL, 6H)." (#2886, #2851).
    pub fn beat_error_max_sentence(
        &self,
        names: crate::position_names::PositionNames,
    ) -> Option<String> {
        self.beat_error_max_words(names)
            .map(|w| format!("Largest beat error: {w}."))
    }

    /// The one note under a positions table on its Beat Error figures
    /// across positions: the average, the largest difference and the
    /// largest beat error, named as one group as the Dynamic Poise table
    /// has only the average (Hugh on #2154, #2349 and #2887). None when
    /// it would say nothing the cells don't (every position from the
    /// chosen source, or one position read); else the rows those figures
    /// leave out, or why there is no average. `name` names a row as the caller's table does.
    pub fn beat_error_note(&self, name: impl Fn(Position) -> String) -> Option<String> {
        if self.positions.len() < MEAN_LEAST_POSITIONS {
            return None;
        }
        let unrecorded = |v: &PositionValue| {
            v.beat_error_source.is_none()
                && v.caveats
                    .iter()
                    .any(|c| matches!(c, crate::measure::Caveat::BeatErrorUnknownSource { .. }))
        };
        let Some(source) = self.beat_error_source else {
            return self.positions.iter().any(unrecorded).then(|| {
                "No Beat Error average: these readings have no recorded beat-error source."
                    .to_string()
            });
        };
        let from = |s: BeatErrorSource| match s {
            BeatErrorSource::Unlock => "the unlock",
            BeatErrorSource::Drop => "the drop",
        };
        let read = |v: &&PositionValue| v.beat_error_ms.is_some_and(f64::is_finite);
        let used: Vec<_> = (self.positions.iter())
            .filter(read)
            .filter(|v| v.beat_error_source == Some(source))
            .collect();
        if used.len() < MEAN_LEAST_POSITIONS {
            let only = used.first().map(|v| name(v.position))?;
            return Some(format!(
                "No Beat Error average: only {only} is read from {}.",
                from(source)
            ));
        }
        let mut out: Vec<(Vec<String>, String)> = Vec::new();
        let other: Vec<_> = (self.positions.iter())
            .filter(read)
            .filter_map(|v| v.beat_error_source.filter(|&s| s != source).map(|s| (v, s)))
            .collect();
        if let Some(&(_, s)) = other.first() {
            let names = other.iter().map(|(v, _)| name(v.position)).collect();
            out.push((names, format!("read from {}", from(s))));
        }
        let none: Vec<_> = self.positions.iter().filter(|v| unrecorded(v)).collect();
        if !none.is_empty() {
            let names = none.iter().map(|v| name(v.position)).collect();
            out.push((names, "with no source recorded".to_string()));
        }
        let count: usize = out.iter().map(|(names, _)| names.len()).sum();
        let clauses: Vec<String> = (out.iter())
            .map(|(names, why)| format!("{}, {why}", and_list(names)))
            .collect();
        (count > 0).then(|| {
            format!(
                "The Beat Error figures across positions use only the {} positions read from {}; {}, {} left out.",
                used.len(),
                from(source),
                // Each clause ends in its own phrase: ", and " between two
                // (Hugh on #2834).
                clauses.join(", and "),
                if count == 1 { "is" } else { "are" }
            )
        })
    }

    /// The Beat Error lines where there are no hovers (`timegrapher
    /// session`'s notes, a take's hover): the source once, then
    /// [`Self::beat_error_note`] when there is one (Hugh on #2154).
    pub fn beat_error_lines(&self, name: impl Fn(Position) -> String) -> Vec<String> {
        let source = self
            .beat_error_source
            .map(|s| format!("{}.", beat_error_source_label(Some(s))));
        source
            .into_iter()
            .chain(self.beat_error_note(name))
            .collect()
    }
}

/// "A", "A and B", "A, B and C".
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn source_caveats<'a>(
    selected: &BeatErrorSelection,
    figures: impl Iterator<Item = &'a SourcedFigures>,
) -> Vec<crate::measure::Caveat> {
    let mut caveats = selected.caveats();
    let readings = figures
        .filter(|f| f.4.is_none() && f.3.is_some_and(f64::is_finite))
        .count();
    if readings > 0 {
        caveats.push(crate::measure::Caveat::BeatErrorUnknownSource { readings });
    }
    caveats
}

/// The least time in a position, seconds, before a take's Positions Test
/// table reads it: one whole 10 s reading.
pub const POSITION_MIN_S: f64 = 10.0;

/// One position's row of a take's Positions Test table.
#[derive(Debug, Clone)]
pub struct PositionRow {
    pub position: Position,
    /// Seconds marked in the position, after each stretch's settling and
    /// less masked time.
    pub duration_s: f64,
    /// Its reading, over its stretches that each hold the least asked for
    /// ([`holds_reading`]); with none, `duration_s` is its longest's.
    pub measurement: Option<Measurement>,
}

/// A take's Positions Test table: a row for each of the six positions,
/// in [`Position::ALL`]'s order, and the values over the positions read.
#[derive(Debug, Clone)]
pub struct PositionsTable {
    pub rows: Vec<PositionRow>,
    pub indices: StateIndices,
}

/// The Positions Test table of any take, live or opened, guided or not:
/// each position's settled `stretches` (position, start, end, seconds on
/// the sound card's clock, settling already trimmed from each start) read
/// together as one reading, as [`measure_masked`] reads a take: the time
/// between them and the `masked` stretches (cleaned with [`masked_spans`])
/// left out. A position is read once its duration reaches `min_s`; the
/// indices are over the positions read. Each row's ± is from its own of the
/// `recordings` the take is joined from ([`in_own_recordings`]; none for a
/// take that is one).
pub fn positions_table(
    take: TakeRead<'_>,
    recordings: &[Recording],
    stretches: &[(Position, f64, f64)],
    min_s: f64,
) -> PositionsTable {
    PositionsTable::of(position_rows(
        &Position::ALL,
        take,
        recordings,
        stretches,
        min_s,
    ))
}

/// The values over `rows`' positions read, as [`positions_table`] gives
/// them.
fn indices_of(rows: &[PositionRow]) -> StateIndices {
    let figures: Vec<SourcedFigures> = rows
        .iter()
        .filter_map(|r| Some(sourced(r.position, r.measurement.as_ref()?)))
        .collect();
    sourced_indices(None, &figures)
}

impl PositionsTable {
    /// The table of `rows`, the six's.
    pub(super) fn of(rows: Vec<PositionRow>) -> Self {
        PositionsTable {
            indices: indices_of(&rows),
            rows,
        }
    }

    /// The table of `log`'s positions judged as `session` judges each
    /// position of the take ([`Measurement::judge_lock`]): on Auto, in a
    /// lock off every standard rate, every row read off and the values
    /// over the positions read again from them, so none is in s/d (#2253).
    pub fn judge_lock(&mut self, bph_set: Option<u32>, log: &BeatLog) {
        if judge_rows_lock(&mut self.rows, bph_set, log) {
            self.indices = indices_of(&self.rows);
        }
    }
}

/// Each of `rows`, positions of `log`'s beats, judged as
/// [`Measurement::judge_lock`] judges a reading, the verdict taken once;
/// true where they were read off.
pub fn judge_rows_lock(rows: &mut [PositionRow], bph_set: Option<u32>, log: &BeatLog) -> bool {
    let off = crate::analysis::lock_off_standard(bph_set, log);
    if off {
        for m in rows.iter_mut().filter_map(|r| r.measurement.as_mut()) {
            m.read_off_standard(log.bph);
        }
    }
    off
}

/// A take and how it is read: its beats, its clock, its breaks and its
/// masked stretches.
pub type TakeRead<'a> = (
    &'a BeatLog,
    Option<&'a ClockFit>,
    &'a [Break],
    &'a [(f64, f64)],
);

/// One recording of a take read from several as one: what its session
/// file's entries name ([`crate::take::recording_of`]), and where it lies,
/// in take seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub file: std::path::PathBuf,
    pub start_s: f64,
    pub end_s: f64,
}

/// What a reading rests on in a take joined from several recordings
/// ([`in_own_recordings`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    /// The recordings it is in, by file.
    pub files: Vec<std::path::PathBuf>,
    /// The take's breaks, less the cut at the end of the settling its
    /// recording starts with: no move comes before it there, and `session`
    /// has none. One after another stop in the recording stays.
    pub breaks: Vec<Break>,
    /// The take's masks, with the other recordings left out too.
    pub masked: Vec<(f64, f64)>,
    /// The test's stops that are in its own.
    pub read: Vec<(f64, f64)>,
}

/// What a reading of the stretches `spans` rests on in a take joined from
/// `recordings` (none for a take that is one), of its `breaks`, its masks
/// `masked` and its test's stops `read`. A reading's ± takes its noise from its
/// own recording, as `session` reads it: another is another microphone,
/// gain or day (#4139, Norm 263).
pub fn in_own_recordings(
    recordings: &[Recording],
    spans: Spans<'_>,
    breaks: &[Break],
    masked: Spans<'_>,
    read: Spans<'_>,
) -> Own {
    let meets = |r: &Recording, v: Spans<'_>| {
        let (from, to) = (r.start_s + EDGE_S, r.end_s - EDGE_S);
        v.iter().any(|&(a, b)| a < to && b > from)
    };
    let (own, others): (Vec<_>, Vec<_>) = recordings.iter().partition(|r| meets(r, spans));
    let others: Vec<(f64, f64)> = others.iter().map(|r| (r.start_s, r.end_s)).collect();
    let (mut breaks, mut read) = (breaks.to_vec(), read.to_vec());
    if !recordings.is_empty() {
        read.retain(|&s| own.iter().any(|r| meets(r, &[s])));
        let from = spans.first().map_or(0.0, |s| s.0);
        if read.iter().all(|s| s.1 > from + EDGE_S) {
            breaks.retain(|b| b.gap_s > 0.0 || (b.audio_s - from).abs() > EDGE_S);
        }
    }
    Own {
        files: own.into_iter().map(|r| r.file.clone()).collect(),
        breaks,
        masked: super::with_holes(masked, &others),
        read,
    }
}

/// A row for each of `over`, in its order, read as [`positions_table`]
/// reads each position: its settled `stretches` together, once their
/// duration reaches `min_s`. The Dynamic Poise pane reads a take's eight
/// upright stops ([`Position::UPRIGHT`]) by it.
pub fn position_rows(
    over: &[Position],
    take: TakeRead<'_>,
    recordings: &[Recording],
    stretches: &[(Position, f64, f64)],
    min_s: f64,
) -> Vec<PositionRow> {
    position_rows_kept(over, take, recordings, stretches, min_s, None)
}

/// [`position_rows`], with `kept` as [`measure_reading_joined`] reads with it.
pub(super) fn position_rows_kept(
    over: &[Position],
    take: TakeRead<'_>,
    recordings: &[Recording],
    stretches: &[(Position, f64, f64)],
    min_s: f64,
    kept: Option<&KeptFits>,
) -> Vec<PositionRow> {
    let read = every_stop(take.0, stretches.iter().map(|&(_, a, b)| (a, b)));
    over.iter()
        .map(|&p| {
            let spans = stretches
                .iter()
                .filter(|s| s.0 == p)
                .map(|&(_, a, b)| (a, b));
            let (duration_s, measurement) = read_row(take, recordings, &read, spans, min_s, kept);
            PositionRow {
                position: p,
                duration_s,
                measurement,
            }
        })
        .collect()
}

/// Every stop of a test, whatever its position, within `log`'s sound and
/// in time order: what a stop too short for its own ± borrows its noise
/// from (#1624).
fn every_stop(log: &BeatLog, stretches: impl Iterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    let mut read: Vec<(f64, f64)> = stretches
        .map(|(a, b)| (a.max(0.0), b.min(log.duration_s)))
        .filter(|(a, b)| a < b)
        .collect();
    read.sort_by(|a, b| a.0.total_cmp(&b.0));
    read
}

/// The seconds of the stretch `from_s` to `to_s`, settled, that a reading
/// of it holds: less the time in it that is `masked`.
pub fn settled_s(masked: &[(f64, f64)], from_s: f64, to_s: f64) -> f64 {
    to_s - from_s - masked_within(masked, from_s, to_s)
}

/// Whether a stretch of a test holding `held_s` ([`settled_s`]) is read:
/// it holds `min_s`, [`POSITION_MIN_S`] everywhere outside tests. Each
/// stretch is asked by itself, as no rate window crosses from one to the
/// next (Norm 263 on #3006). The one rule for a table's rows, `session`'s
/// entries and where the Dial rests; exact to a microsecond, as times
/// read from a session file differ by less.
pub fn holds_reading(held_s: f64, min_s: f64) -> bool {
    held_s + 1e-6 >= min_s
}

/// One row's seconds and reading, as [`position_rows`] reads each row: its
/// settled `spans` that each hold `min_s` ([`holds_reading`]) together,
/// less masked time, borrowing noise from `read` ([`every_stop`]). With
/// none that long, no reading, and the seconds of the longest.
fn read_row(
    (log, clock, breaks, masked): TakeRead<'_>,
    recordings: &[Recording],
    read: &[(f64, f64)],
    spans: impl Iterator<Item = (f64, f64)>,
    min_s: f64,
    kept: Option<&KeptFits>,
) -> (f64, Option<Measurement>) {
    let mut spans = every_stop(log, spans);
    let held = |&(a, b): &(f64, f64)| settled_s(masked, a, b);
    let longest = spans.iter().map(held).fold(0.0, f64::max);
    if !holds_reading(longest, min_s) {
        return (longest, None);
    }
    spans.retain(|s| holds_reading(held(s), min_s));
    let duration_s = spans.iter().map(held).sum();
    let own = in_own_recordings(recordings, &spans, breaks, masked, read);
    let take = (log, clock, &own.breaks[..], &own.masked[..]);
    let mut measurement = measure_together_kept(take, (&spans, &own.read), kept);
    if let Some(m) = &mut measurement {
        m.recordings = own.files;
    }
    (duration_s, measurement)
}

/// What Im is called wherever a comparison names it: the app's table,
/// its CSV and the text report.
pub const IM_NAME: &str = "Largest change in rate, crown right left out (Im)";
/// What Ie is called, likewise.
pub const IE_NAME: &str = "Change in the mean rate, a size (Ie)";

/// The full-wind test against a later one, `hours` on: the figures
/// `session` gives for the two states of wind.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// Hours between the two tests' starts.
    pub hours: f64,
    /// Each position of the later test measured in both: rate at full
    /// wind, rate after `hours` and the change (s/d), then the same for
    /// amplitude (degrees). No change where the two don't compare.
    pub rows: Vec<(Position, [Option<f64>; 6])>,
    /// The largest change in rate over the positions, crown right (12H)
    /// left out ([`IM_NAME`]), s/d. Neither it nor Ie is given where a rate
    /// it is over doesn't compare.
    pub im: Option<f64>,
    /// The size of the change in the mean rate over the positions
    /// measured in both ([`IE_NAME`]), s/d.
    pub ie: Option<f64>,
    /// Both tests had all six positions picked, read or not, so Im and Ie
    /// have what they are of. Else neither is given, and no row or line
    /// names them (Norm 262 on #3705).
    pub six: bool,
    /// Why the amplitude change is not given, where it isn't: amplitude
    /// scales with the lift, so two read at different lifts, or at one
    /// not recorded, don't compare (#1884). Each amplitude stands at its
    /// own lift. None when both were read at the same recorded lift.
    pub lifts: Option<LiftGap>,
    /// Why a change isn't given, each reason with the positions it is for:
    /// none where it is for all ([`TestChanges::why`]).
    pub why: Vec<(NoChange, Vec<Position>)>,
}

/// Why two halves' amplitudes don't compare (#1884).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LiftGap {
    /// Read at different lifts, full wind then later, degrees.
    Differ(f64, f64),
    /// A lift not recorded: a file saved before lifts were kept, read at
    /// whatever lift the app had then (Norm on #1922). True for each half,
    /// full wind then later, whose lift wasn't recorded.
    NotRecorded(bool, bool),
}

/// Lifts closer than this are the same lift: they are typed in whole
/// or tenth degrees (Norm on #1884).
const SAME_LIFT_DEG: f64 = 0.05;

impl LiftGap {
    /// Two halves' lifts, full wind first, None where one wasn't recorded:
    /// why their amplitudes don't compare, or None where they do (#1884).
    pub fn of(lifts: [Option<f64>; 2]) -> Option<Self> {
        match lifts {
            [Some(a), Some(b)] => ((a - b).abs() >= SAME_LIFT_DEG).then_some(Self::Differ(a, b)),
            [a, b] => Some(Self::NotRecorded(a.is_none(), b.is_none())),
        }
    }

    /// Why, of any two tests, the earlier first: what each is called before
    /// "test" ("15 Dec"), and `at` it ("on 15 Dec").
    pub(crate) fn why_of(self, tests: [&str; 2], at: [&str; 2]) -> String {
        match self {
            // As typed, in whole or tenth degrees: rounded to the degree,
            // two lifts that differ could read the same. Hugh on #1922:
            // "read at 52°" under an amplitude reads as one.
            LiftGap::Differ(full, later) => format!(
                "the two tests used different lift angles \
                 ({full}° {}, {later}° {}).",
                at[0], at[1]
            ),
            LiftGap::NotRecorded(full, later) => {
                let whose = match (full, later) {
                    (true, true) => "neither test's lift angle was".to_string(),
                    (true, false) => format!("the {} test's lift angle wasn't", tests[0]),
                    _ => format!("the {} test's lift angle wasn't", tests[1]),
                };
                format!("{whose} recorded.")
            }
        }
    }
}

/// Said of a 24 hour half and its full-wind test shown as they were kept
/// by another build, or with another clock correction (#4872), the half's own
/// sound still there: why its rate can differ from the Rate card's (Norm 268
/// on #4859).
pub const TESTS_AS_KEPT: &str = "These figures are as the test kept them: \
    the full-wind test's take can't be read again.";

/// Said of two tests set against each other whose figures were read by
/// different builds (Norm 268 on #4859).
pub const TWO_VERSIONS: &str = "The two tests were read by different versions \
    of the app, so part of a change can be the app's.";

impl Comparison {
    /// Why the amplitude change is not given, where the lifts are why: the
    /// CSV's one note.
    pub fn amplitude_note(&self, later_h: crate::reading_text::WindHours) -> Option<String> {
        let gap = NoChange::Lifts(self.lifts?);
        Some(called(later_h, |tests, at| gap.text(tests, at)))
    }

    /// The same as a table prints it: each change as the printed figures
    /// differ, so a reader's sum agrees (Norm 268 on #1866). JSON and CSV
    /// keep the unrounded ones.
    pub fn as_printed(&self) -> Self {
        let mut c = self.clone();
        for (_, v) in &mut c.rows {
            for (change, digits) in [(2, base_digits::RATE), (5, base_digits::AMPLITUDE)] {
                let of = v[change].and(v[change - 2].zip(v[change - 1]));
                v[change] = of.map(|(a, b)| printed_change(a, b, digits));
            }
        }
        let change = |a, b| printed_change(a, b, base_digits::RATE);
        c.over_wind(change);
        c
    }

    /// Gives Im and Ie, where both tests were of the six, each change as
    /// `change` has it.
    fn over_wind(&mut self, change: impl Fn(f64, f64) -> f64) {
        let rates =
            |(p, v): &(Position, [Option<f64>; 6])| Some((*p, [v[0]?, v[1]?], v[2].is_some()));
        let both: Vec<_> = self.rows.iter().filter_map(rates).collect();
        let [im, _, ie] = over_wind(&both, change).map(|v| v.filter(|_| self.six));
        (self.im, self.ie) = (im, ie);
    }

    /// Why a change isn't given, a line each: what is said of all
    /// positions, then of some, each called `name`.
    pub fn notes(
        &self,
        later_h: crate::reading_text::WindHours,
        name: &dyn Fn(Position) -> String,
    ) -> Vec<String> {
        called(later_h, |tests, at| {
            why_words(&self.why, (tests, at), name).concat()
        })
    }
}

/// What the two tests are called in [`NoChange::text`], the later by its
/// hours as the heads write them (Trevor on #1922).
fn called<T>(
    later_h: crate::reading_text::WindHours,
    say: impl FnOnce([&str; 2], [&str; 2]) -> T,
) -> T {
    let h = later_h.short();
    say(["full-wind", &h], ["at full wind", &format!("at {h}")])
}

/// Full wind (`full`) against `later`, `hours` on. `on` is what each was
/// read on, full wind first, which says what compares, as it does for any
/// two tests ([`test_changes`], Norm 268 on #4878); `picked` the positions each test was of, read or not,
/// which say whether Im and Ie are given ([`Comparison::six`]). None when
/// either is empty.
pub fn comparison(
    full: &[SourcedFigures],
    hours: f64,
    later: &[SourcedFigures],
    on: [&ReadOn; 2],
    picked: [&[Position]; 2],
) -> Option<Comparison> {
    if full.is_empty() || later.is_empty() {
        return None;
    }
    // Im and Ie are over the six (NIHS 95-10, [`over_wind`]); the rows
    // are of every position both read, the 45° stops of a Ten test too
    // (#3062, step A1b; Walter 195), each its own position's figures.
    let over: Vec<Position> = Position::ALL
        .into_iter()
        .chain(
            Position::TEN
                .into_iter()
                .filter(|p| !Position::ALL.contains(p)),
        )
        .collect();
    let (first, last) = (
        &sourced_indices_over(Some(0.0), full, &over),
        &sourced_indices_over(Some(hours), later, &over),
    );
    let mut both = Vec::new();
    let rows = later
        .iter()
        .enumerate()
        // One row a position, read twice or not (#4054).
        .filter(|(i, f)| !later[..*i].iter().any(|g| g.0 == f.0))
        .filter_map(|(_, f)| {
            let p = f.0;
            let a = first.positions.iter().find(|v| v.position == p)?;
            let b = last.positions.iter().find(|v| v.position == p)?;
            let mut change = |of: [Option<f64>; 2], kind, gap: Option<NoChange>| {
                let change = of[1]? - of[0]?;
                both.push((p, kind, gap));
                gap.is_none().then_some(change)
            };
            let rate = [a.rate_s_per_day, b.rate_s_per_day];
            let amplitude = [a.amplitude_deg, b.amplitude_deg];
            let of = [
                change(rate, changes::RATE, changes::rate_gap(on, p)),
                change(amplitude, changes::AMPLITUDE, changes::amplitude_gap(on, p)),
            ];
            Some((
                p,
                [rate[0], rate[1], of[0], amplitude[0], amplitude[1], of[1]],
            ))
        })
        .collect();
    let six = picked.into_iter().all(crate::stop::table::holds_the_six);
    let mut c = Comparison {
        hours,
        rows,
        im: None,
        ie: None,
        six,
        lifts: LiftGap::of(on.map(|t| t.lift_deg)),
        why: changes::reasons(&both),
    };
    c.over_wind(|a, b| b - a);
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clockstore::InputId;

    /// What a test giving `figures` was read on, uncorrected, on one card.
    fn read_on(figures: &[SourcedFigures], lift_deg: Option<f64>) -> ReadOn {
        let rate = |f: &SourcedFigures| RateOn {
            position: f.0,
            bph: Some(28_800),
            corrected: Some(false),
            card: Some(InputId {
                name: "USB Audio".into(),
                ..InputId::default()
            }),
            file: None,
        };
        ReadOn {
            rates: figures.iter().map(rate).collect(),
            lift_deg,
        }
    }

    /// [`comparison`] of two tests read at `lifts`, on one card.
    fn compared(
        full: &[SourcedFigures],
        hours: f64,
        later: &[SourcedFigures],
        lifts: [Option<f64>; 2],
        picked: [&[Position]; 2],
    ) -> Option<Comparison> {
        let on = [read_on(full, lifts[0]), read_on(later, lifts[1])];
        comparison(full, hours, later, on.each_ref(), picked)
    }

    fn row(p: Position, value: f64, source: BeatErrorSource) -> SourcedFigures {
        (
            p,
            Some(1.0),
            Some(270.0),
            Some(value),
            Some(source),
            FigureSes::NONE,
        )
    }
    /// A position read twice has one row, where it was first read, of its
    /// readings' mean (#4054).
    #[test]
    fn a_position_read_twice_has_one_row() {
        use BeatErrorSource::Unlock as U;
        let at = |p: Position, amp: f64| {
            let mut r = row(p, 0.2, U);
            r.2 = Some(amp);
            r
        };
        let (cd, du) = (Position::ALL[3], Position::ALL[0]);
        let full = [at(cd, 280.0), at(du, 300.0), at(cd, 290.0)];
        let later = [at(cd, 240.0), at(du, 260.0), at(cd, 250.0)];
        let six: [&[Position]; 2] = [&Position::ALL; 2];
        let c = compared(&full, 24.0, &later, [Some(52.0); 2], six).unwrap();
        let rows: Vec<_> = c.rows.iter().map(|(p, v)| (*p, v[3], v[4], v[5])).collect();
        let want = |p, a, b| (p, Some(a), Some(b), Some(b - a));
        assert_eq!(rows, [want(cd, 285.0, 245.0), want(du, 300.0, 260.0)]);
    }
    /// Two halves read at different lifts give no amplitude change and
    /// say both lifts; the same lift gives what it gave before lifts were
    /// compared (Norm on #1884). A lift not recorded is not the default:
    /// no change, and a note saying whose (Norm on #1922).
    #[test]
    fn halves_read_at_different_lifts_give_no_amplitude_change() {
        let half = |amp: f64| -> Vec<SourcedFigures> {
            [Position::CH, Position::CB, Position::H3]
                .map(|p| {
                    (
                        p,
                        Some(2.0),
                        Some(amp),
                        Some(0.2),
                        Some(BeatErrorSource::Unlock),
                        FigureSes::NONE,
                    )
                })
                .to_vec()
        };
        let (full, later) = (half(270.0), half(285.6));
        let default = crate::take::DEFAULT_LIFT_DEG;
        // The later half's hours as its heads write them.
        let at = crate::reading_text::WindHours::measured(24.1);
        const BOTH_SIX: [&[Position]; 2] = [&Position::ALL; 2];
        let same = compared(&full, 24.0, &later, [Some(default); 2], BOTH_SIX).unwrap();
        assert_eq!(same.lifts, None);
        assert!(same.amplitude_note(at).is_none());
        assert!(same.rows.iter().all(|(_, v)| v[5].is_some()));
        // Within a twentieth of a degree is the same lift: bit for bit.
        assert_eq!(
            compared(&full, 24.0, &later, [Some(55.0), Some(55.04)], BOTH_SIX).unwrap(),
            compared(&full, 24.0, &later, [Some(55.0); 2], BOTH_SIX).unwrap()
        );
        let withheld = |c: &Comparison| {
            for ((_, x), (_, y)) in same.rows.iter().zip(&c.rows) {
                assert_eq!(x[..5], y[..5], "each half's own figures stand");
                assert_eq!(y[5], None);
            }
            assert_eq!((c.im, c.ie), (same.im, same.ie));
        };
        let apart = compared(&full, 24.0, &later, [Some(default), Some(55.0)], BOTH_SIX).unwrap();
        assert_eq!(apart.lifts, Some(LiftGap::Differ(default, 55.0)));
        withheld(&apart);
        assert_eq!(
            apart.amplitude_note(at).unwrap(),
            "No amplitude change is given: the two tests used different lift angles \
             (52° at full wind, 55° at 24.1 h)."
        );
        let tenth = compared(&full, 24.0, &later, [Some(52.5), Some(52.0)], BOTH_SIX).unwrap();
        assert!(tenth
            .amplitude_note(at)
            .unwrap()
            .contains("52.5° at full wind, 52° at 24.1 h"));
        for (lifts, whose) in [
            (
                [None, Some(default)],
                "the full-wind test's lift angle wasn't",
            ),
            ([Some(default), None], "the 24.1 h test's lift angle wasn't"),
            ([None, None], "neither test's lift angle was"),
        ] {
            let c = compared(&full, 24.0, &later, lifts, BOTH_SIX).unwrap();
            withheld(&c);
            assert_eq!(
                c.amplitude_note(at).unwrap(),
                format!("No amplitude change is given: {whose} recorded."),
                "{lifts:?}"
            );
        }
    }

    #[test]
    fn position_and_state_aggregates_never_mix_sources() {
        let s = sourced_indices(
            Some(0.0),
            &[
                row(Position::CH, 0.2, BeatErrorSource::Unlock),
                row(Position::CH, 0.4, BeatErrorSource::Unlock),
                row(Position::CH, 8.0, BeatErrorSource::Drop),
                row(Position::CB, 9.0, BeatErrorSource::Drop),
            ],
        );
        let du = s
            .positions
            .iter()
            .find(|p| p.position == Position::CH)
            .unwrap();
        assert!((du.beat_error_ms.unwrap() - 0.3).abs() < 1e-12);
        assert_eq!(
            du.beat_error_sources,
            BeatErrorSources { unlock: 2, drop: 1 }
        );
        assert!(matches!(
            du.caveats.as_slice(),
            [crate::measure::Caveat::BeatErrorSourceReadings {
                used: 2,
                readings: 3,
                counted: crate::measure::Counted::Readings,
                ..
            }]
        ));
        // One position from the unlock: no mean of one (Norm on #2154).
        assert_eq!(s.beat_error_mean, None);
        assert_eq!(s.beat_error_source, Some(BeatErrorSource::Unlock));
        assert_eq!(
            s.beat_error_sources,
            BeatErrorSources { unlock: 1, drop: 1 }
        );
        assert_eq!(
            s.d_beat_error, None,
            "one chosen-source position cannot give a spread"
        );
    }
    /// The groups' beat-error means are of the source chosen over every
    /// position (Norm on #1742): verticals read from the unlock and
    /// horizontals from the drop alone give the horizontals no mean, not
    /// one from the drop, and the whole mean is the unlock's.
    #[test]
    fn group_beat_error_means_keep_the_whole_source() {
        use crate::steadiness::SeriesKind::BeatError;
        let s = sourced_indices(
            Some(0.0),
            &[
                row(Position::H3, 0.2, BeatErrorSource::Unlock),
                row(Position::H6, 0.4, BeatErrorSource::Unlock),
                row(Position::CH, 8.0, BeatErrorSource::Drop),
                row(Position::CB, 9.0, BeatErrorSource::Drop),
            ],
        );
        let mean = |g| group_mean(&s.positions, BeatError, g);
        assert_eq!(mean(Some(PositionGroup::Horizontal)), None);
        assert!((mean(Some(PositionGroup::Vertical)).unwrap() - 0.3).abs() < 1e-12);
        assert!((mean(None).unwrap() - 0.3).abs() < 1e-12);
        assert_eq!(s.beat_error_mean, mean(None));
        assert_eq!(s.beat_error_source, Some(BeatErrorSource::Unlock));
    }
    #[test]
    fn drop_only_position_statistics_keep_their_source() {
        let s = sourced_indices(
            Some(0.0),
            &[
                row(Position::CH, 0.4, BeatErrorSource::Drop),
                row(Position::CB, 0.8, BeatErrorSource::Drop),
            ],
        );
        assert_eq!(s.beat_error_source, Some(BeatErrorSource::Drop));
        assert!((s.beat_error_mean.unwrap() - 0.6).abs() < 1e-12);
        assert_eq!(s.d_beat_error, Some(0.4));
        assert!(matches!(
            s.caveats.as_slice(),
            [crate::measure::Caveat::FROM_DROP]
        ));
    }
    /// The largest beat error is the largest of the chosen source's
    /// positions and names its position (#2364): a larger drop figure
    /// beside unlock ones never wins, a tie names the first in the test's
    /// order, and one position of the source gives none, as the mean does.
    #[test]
    fn the_largest_beat_error_names_its_position_from_the_chosen_source() {
        use BeatErrorSource::{Drop as D, Unlock as U};
        let s = sourced_indices(
            Some(0.0),
            &[
                row(Position::CH, 0.2, U),
                row(Position::H6, 0.7, U),
                row(Position::H3, 0.5, U),
                row(Position::CB, 9.0, D),
            ],
        );
        assert_eq!(
            s.beat_error_max,
            Some(LargestBeatError {
                position: Position::H6,
                beat_error_ms: 0.7
            })
        );
        assert_eq!(
            s.beat_error_max
                .unwrap()
                .words_pm_in(None, crate::position_names::PositionNames::Crown),
            "0.70 ms in Crown Left (CL, 6H)"
        );
        let tie = sourced_indices(
            Some(0.0),
            &[row(Position::H3, 0.4, U), row(Position::CB, 0.4, U)],
        );
        let named = tie.beat_error_max.map(|m| m.position);
        assert_eq!(named, Some(Position::CB), "Position::ALL puts CB before 3H");
        let one = sourced_indices(
            Some(0.0),
            &[row(Position::CH, 0.3, U), row(Position::CB, 0.9, D)],
        );
        assert_eq!(one.beat_error_max, None);
        let none = sourced_indices(
            Some(0.0),
            &[(
                Position::CH,
                Some(1.0),
                Some(280.0),
                Some(0.4),
                None,
                FigureSes::NONE,
            )],
        );
        assert_eq!(none.beat_error_max, None);
    }
    /// The largest beat error's ± is its named position's beat error ±,
    /// over that position's readings (Norm 138 on #2885, #2886): never
    /// another position's, never the widest, and none where that
    /// position's figure has none.
    #[test]
    fn the_largest_beat_errors_pm_is_its_positions() {
        use BeatErrorSource::{Drop as D, Unlock as U};
        let be = |p, v, s, se| {
            let mut r = row(p, v, s);
            r.5.beat_error = se;
            r
        };
        // Crown Left read twice: its ± is of the mean of the two,
        // √(0.06² + 0.08²)/2 = 0.05, neither reading's own.
        let s = sourced_indices(
            Some(0.0),
            &[
                be(Position::CH, 0.2, U, Some(0.01)),
                be(Position::H6, 0.7, U, Some(0.06)),
                be(Position::H3, 0.5, U, Some(0.09)),
                be(Position::H6, 0.7, U, Some(0.08)),
                be(Position::CB, 9.0, D, None),
            ],
        );
        assert!((s.beat_error_max_se().unwrap() - 0.05).abs() < 1e-12);
        assert_eq!(
            s.beat_error_max_words(Default::default()).as_deref(),
            Some("0.70 ± 0.05 ms in Crown Left (CL, 6H)")
        );
        // Its position has no ±: the figure stands alone, as in its cell.
        let bare = sourced_indices(
            Some(0.0),
            &[
                be(Position::CH, 0.2, U, Some(0.01)),
                be(Position::H6, 0.7, U, None),
            ],
        );
        assert_eq!(bare.beat_error_max_se(), None);
        assert_eq!(
            bare.beat_error_max_words(Default::default()).as_deref(),
            Some("0.70 ms in Crown Left (CL, 6H)")
        );
        let one = sourced_indices(Some(0.0), &[be(Position::CH, 0.2, U, Some(0.01))]);
        assert_eq!(
            (
                one.beat_error_max_se(),
                one.beat_error_max_words(Default::default())
            ),
            (None, None)
        );
    }
    /// The JSON gives each position's ±s beside its figures and the
    /// largest beat error's ± beside it, the same as
    /// [`StateIndices::beat_error_max_se`] (#2893): never omitted, null
    /// where core gives none.
    #[test]
    fn the_json_gives_each_positions_pms_and_the_largests() {
        use BeatErrorSource::Unlock as U;
        let be = |p, v, se| {
            let mut r = row(p, v, U);
            r.5 = FigureSes {
                rate: Some(1.5),
                amplitude: Some(2.5),
                beat_error: se,
            };
            r
        };
        let s = sourced_indices(
            Some(0.0),
            &[
                be(Position::CH, 0.2, Some(0.01)),
                be(Position::H6, 0.7, Some(0.06)),
                be(Position::H6, 0.7, Some(0.08)),
                be(Position::H3, 0.5, None),
            ],
        );
        let j = serde_json::to_value(&s).unwrap();
        let at = |code: &str| {
            j["positions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["position"] == code)
                .cloned()
                .unwrap()
        };
        let cl = at(Position::H6.code());
        let near = |k: &str, want: f64| {
            assert!((cl[k].as_f64().unwrap() - want).abs() < 1e-12, "{k}: {cl}");
        };
        near("rate_se_s_per_day", 1.5 / 2f64.sqrt());
        near("amplitude_se_deg", 2.5 / 2f64.sqrt());
        assert!((cl["beat_error_se_ms"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        let cr = at(Position::H3.code());
        assert!(cr.as_object().unwrap().contains_key("beat_error_se_ms"));
        assert_eq!(cr["beat_error_se_ms"], serde_json::Value::Null);
        assert_eq!(
            j["beat_error_max_se_ms"].as_f64(),
            s.beat_error_max_se(),
            "{j}"
        );
        assert!((j["beat_error_max_se_ms"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        let one = sourced_indices(Some(0.0), &[be(Position::CH, 0.2, Some(0.01))]);
        let j = serde_json::to_value(&one).unwrap();
        assert!(j.as_object().unwrap().contains_key("beat_error_max_se_ms"));
        assert_eq!(j["beat_error_max_se_ms"], serde_json::Value::Null);
    }
    #[test]
    fn unknown_source_rows_never_enter_beat_error_aggregates() {
        let figures = [
            (
                Position::CH,
                Some(2.0),
                Some(280.0),
                Some(0.4),
                None,
                FigureSes::NONE,
            ),
            (
                Position::CB,
                Some(4.0),
                Some(260.0),
                Some(0.8),
                None,
                FigureSes::NONE,
            ),
        ];
        let s = sourced_indices(Some(0.0), &figures);
        assert_eq!(s.beat_error_mean, None);
        assert_eq!(s.d_beat_error, None);
        assert_eq!(s.beat_error_source, None);
        assert_eq!(s.x, Some(3.0));
        assert_eq!(s.amplitude_mean, Some(270.0));
        assert!(s.positions.iter().all(|p| p.beat_error_ms.is_none()));
        assert!(matches!(
            s.caveats.as_slice(),
            [crate::measure::Caveat::BeatErrorUnknownSource { readings: 2 }]
        ));
        let mixed = [figures[0], row(Position::CH, 0.2, BeatErrorSource::Unlock)];
        let s = sourced_indices(Some(0.0), &mixed);
        // One position read: no mean of one (Norm on #2154).
        assert_eq!(s.beat_error_mean, None);
        assert_eq!(s.beat_error_source, Some(BeatErrorSource::Unlock));
        assert!(matches!(
            s.positions[0].caveats.as_slice(),
            [crate::measure::Caveat::BeatErrorUnknownSource { readings: 1 }]
        ));
    }
    /// The note on the Beat Error average says only what the cells
    /// don't (Hugh on #2154 and #2349), naming rows as the caller does.
    #[test]
    fn the_beat_error_note_names_only_the_positions_left_out() {
        use BeatErrorSource::{Drop as D, Unlock as U};
        use Position::{CB, CH, H12, H3, H6, H9};
        let note = |rows: &[SourcedFigures]| {
            sourced_indices(Some(0.0), rows).beat_error_note(Position::display_label)
        };
        let all = [row(CH, 0.2, U), row(CB, 0.4, U), row(H3, 0.3, U)];
        assert_eq!(note(&all), None);
        assert_eq!(note(&all[..1]), None, "after one position (#2349)");
        let one_out = [
            row(CH, 0.2, U),
            row(CB, 0.4, U),
            row(H3, 0.3, U),
            row(H6, 0.3, U),
            row(H12, 0.3, U),
            row(H9, 0.9, D),
        ];
        assert_eq!(
            note(&one_out).unwrap(),
            "The Beat Error figures across positions use only the 5 positions read from the unlock; \
             Crown Down (CD, 9H), read from the drop, is left out."
        );
        let two_out = [
            row(CH, 0.2, U),
            row(CB, 0.4, U),
            row(H9, 0.9, D),
            row(H3, 0.8, D),
        ];
        assert_eq!(
            note(&two_out).unwrap(),
            "The Beat Error figures across positions use only the 2 positions read from the unlock; \
             Crown Down (CD, 9H) and Crown Up (CU, 3H), read from the drop, are left out."
        );
        let unrecorded = [
            row(CB, 0.4, U),
            row(H3, 0.3, U),
            (CH, None, None, Some(0.4), None, FigureSes::NONE),
        ];
        assert_eq!(
            note(&unrecorded).unwrap(),
            "The Beat Error figures across positions use only the 2 positions read from the unlock; \
             Dial Up (DU), with no source recorded, is left out."
        );
        let both = [
            row(CB, 0.4, U),
            row(H3, 0.3, U),
            row(H9, 0.9, D),
            (CH, None, None, Some(0.4), None, FigureSes::NONE),
        ];
        assert_eq!(
            note(&both).unwrap(),
            "The Beat Error figures across positions use only the 2 positions read from the unlock; \
             Crown Down (CD, 9H), read from the drop, and Dial Up (DU), with no source \
             recorded, are left out."
        );
        let only = [row(H3, 0.3, U), row(CH, 0.2, D), row(CB, 0.4, D)];
        assert_eq!(
            note(&only).unwrap(),
            "No Beat Error average: only Crown Up (CU, 3H) is read from the unlock."
        );
        let none = [
            (CH, None, None, Some(0.4), None, FigureSes::NONE),
            (CB, None, None, Some(0.5), None, FigureSes::NONE),
        ];
        assert_eq!(
            note(&none).unwrap(),
            "No Beat Error average: these readings have no recorded beat-error source."
        );
        // Dynamic Poise names its rows as its own table does.
        let poise = sourced_indices_over(
            None,
            &[row(H3, 0.3, U), row(H9, 0.4, D), row(H6, 0.5, D)],
            &Position::UPRIGHT,
        );
        assert_eq!(
            poise.beat_error_note(Position::label).unwrap(),
            "No Beat Error average: only Crown Up (3H) is read from the unlock."
        );
        // The text report, with no hovers, says the source once first.
        let ix = sourced_indices(Some(0.0), &one_out);
        let lines = ix.beat_error_lines(Position::display_label);
        assert_eq!(lines[0], "Beat Error from the Unlock.");
        assert_eq!(lines[1..], [note(&one_out).unwrap()]);
        let ix = sourced_indices(Some(0.0), &all);
        assert_eq!(
            ix.beat_error_lines(Position::display_label),
            ["Beat Error from the Unlock."]
        );
    }

    /// The note never names a position that is in the average or was not
    /// read, and lists three as "A, B and C" (Trevor on #2834).
    #[test]
    fn the_beat_error_note_names_no_position_it_keeps() {
        use BeatErrorSource::{Drop as D, Unlock as U};
        use Position::{CB, CH, H12, H3, H6, H9};
        let note = |rows: &[SourcedFigures]| {
            sourced_indices(Some(0.0), rows).beat_error_note(Position::display_label)
        };
        // A position with no beat error at all is not left out, nor one
        // in the average beside a reading with no source (Trevor on #2834).
        let no_be = [
            row(CB, 0.4, U),
            row(H3, 0.3, U),
            (CH, Some(1.0), Some(270.0), None, None, FigureSes::NONE),
        ];
        assert_eq!(note(&no_be), None);
        let part = [
            row(CH, 0.2, U),
            (CH, None, None, Some(0.5), None, FigureSes::NONE),
            row(CB, 0.4, U),
        ];
        assert_eq!(note(&part), None);
        // Positions read with no beat error at all give no note.
        let none_read = [
            (CH, Some(1.0), Some(270.0), None, None, FigureSes::NONE),
            (CB, Some(2.0), Some(260.0), None, None, FigureSes::NONE),
        ];
        assert_eq!(note(&none_read), None);
        // Three left out for one reason: "A, B and C".
        let three_out = [
            row(CH, 0.2, U),
            row(CB, 0.4, U),
            row(H3, 0.3, U),
            row(H6, 0.9, D),
            row(H9, 0.8, D),
            row(H12, 0.7, D),
        ];
        assert_eq!(
            note(&three_out).unwrap(),
            "The Beat Error figures across positions use only the 3 positions read from the unlock; \
             Crown Down (CD, 9H), Crown Left (CL, 6H) and Crown Right (CR, 12H), read \
             from the drop, are left out."
        );
    }

    /// No Beat Error mean from fewer than two positions of the chosen
    /// source, in the whole or a group (Norm on #2154); rate and
    /// amplitude means are untouched.
    #[test]
    fn a_beat_error_mean_needs_two_positions_of_its_source() {
        use crate::steadiness::SeriesKind::BeatError;
        use BeatErrorSource::{Drop as D, Unlock as U};
        use Position::{CB, CH, H3, H9};
        let s = sourced_indices(
            Some(0.0),
            &[
                row(CH, 0.2, U),
                row(CB, 0.4, D),
                row(H3, 0.6, D),
                row(H9, 0.8, D),
            ],
        );
        assert_eq!(s.beat_error_mean, None);
        assert_eq!(s.x, Some(1.0));
        assert_eq!(s.amplitude_mean, Some(270.0));
        let s = sourced_indices(
            Some(0.0),
            &[
                row(CH, 0.2, U),
                row(CB, 0.4, D),
                row(H3, 0.6, U),
                row(H9, 0.8, D),
            ],
        );
        assert!((s.beat_error_mean.unwrap() - 0.4).abs() < 1e-12);
        let s = sourced_indices(
            Some(0.0),
            &[
                row(CH, 0.2, U),
                row(CB, 0.4, U),
                row(H3, 0.6, U),
                row(H9, 0.8, U),
            ],
        );
        assert!((s.beat_error_mean.unwrap() - 0.5).abs() < 1e-12);
        let s = sourced_indices(
            Some(0.0),
            &[
                row(CH, 0.2, U),
                row(H3, 0.6, U),
                row(H9, 0.8, U),
                row(CB, 0.4, D),
            ],
        );
        let mean = |g| group_mean(&s.positions, BeatError, g);
        assert_eq!(mean(Some(PositionGroup::Horizontal)), None);
        assert!((mean(Some(PositionGroup::Vertical)).unwrap() - 0.7).abs() < 1e-12);
        assert!((mean(None).unwrap() - 1.6 / 3.0).abs() < 1e-12);
    }

    /// A reading with its figures and ±s set, for [`FigureSes::of`].
    fn read_with(
        (rate, amp, be): (Option<f64>, Option<f64>, Option<f64>),
        source: Option<BeatErrorSource>,
        ses: Option<[f64; 3]>,
    ) -> Measurement {
        let log = crate::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: 60.0,
            bph: 28_800,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: Vec::new(),
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        };
        let mut m = measure(&log, None, 0.0, 60.0);
        m.rate_s_per_day = rate;
        m.amplitude_deg = amp;
        m.beat_error_unlock_ms = be;
        m.beat_error_ms = be;
        m.beat_error_source = source;
        m.confidence =
            ses.map(|[r, a, b]| crate::confidence::Confidence::new(Some(r), Some(a), Some(b)));
        m
    }

    /// Too few beats in a row takes a watch heard, beats in the stretch and
    /// none fitted (Norm 262 on #3698): with no beat there, none was heard.
    #[test]
    fn no_run_is_a_watch_heard_by_beats_none_of_them_fitted() {
        let mut m = read_with((None, Some(270.0), None), None, None);
        for (heard, beats, fitted, no_run) in [
            (true, 42, 0, true),
            (true, 0, 0, false),
            (true, 42, 42, false),
            (false, 42, 0, false),
        ] {
            (m.watch_heard, m.beats, m.beats_fitted) = (heard, beats, fitted);
            assert_eq!(m.no_run(), no_run, "{heard} {beats} {fitted}");
        }
    }

    /// A reading's ±s are its confidence's, each only beside its own
    /// figure; the beat error's (of the unlock) only beside a figure from
    /// the unlock, never one from the drop; none where core gave none
    /// (#2085).
    #[test]
    fn a_readings_pms_are_its_confidences_beside_its_own_figures() {
        let all = (Some(4.0), Some(280.0), Some(0.3));
        let ses = Some([0.4, 2.0, 0.02]);
        let m = read_with(all, Some(BeatErrorSource::Unlock), ses);
        let want = FigureSes {
            rate: Some(0.4),
            amplitude: Some(2.0),
            beat_error: Some(0.02),
        };
        assert_eq!(FigureSes::of(&m), want);
        let s = sourced(Position::CH, &m);
        assert_eq!((s.1, s.2, s.3, s.5), (all.0, all.1, all.2, want));
        let drop = read_with(all, Some(BeatErrorSource::Drop), ses);
        assert_eq!(FigureSes::of(&drop).beat_error, None, "a drop figure");
        assert_eq!(FigureSes::of(&drop).rate, Some(0.4));
        let no_rate = read_with((None, all.1, all.2), Some(BeatErrorSource::Unlock), ses);
        assert_eq!(FigureSes::of(&no_rate).rate, None, "no figure, no ±");
        let unsure = read_with(all, Some(BeatErrorSource::Unlock), None);
        assert_eq!(FigureSes::of(&unsure), FigureSes::NONE);
    }

    /// A mean's ± is √(Σ se²)/n: one reading keeps its own; none when any
    /// reading has none, or there are none (#2085).
    #[test]
    fn a_means_pm_is_the_root_sum_of_squares_over_its_count() {
        assert_eq!(mean_se([Some(0.3)]), Some(0.3));
        let two = mean_se([Some(0.3), Some(0.4)]).unwrap();
        assert!((two - 0.25).abs() < 1e-12, "{two}");
        assert_eq!(mean_se([Some(0.3), None]), None);
        assert_eq!(mean_se([Some(0.3), Some(f64::NAN)]), None);
        assert_eq!(mean_se(std::iter::empty()), None);
    }

    /// Each position's ±s are of the very readings its figures are the
    /// mean of (#2085): two Dial Up readings join their rate ±s; the beat
    /// error's ± is over the chosen source's readings only, so a Dial Up
    /// read once from the unlock and once from the drop, with unlock
    /// chosen, keeps the unlock reading's ±; a position with a reading
    /// that has no ± has none.
    #[test]
    fn a_positions_pms_are_of_the_readings_its_figures_average() {
        use BeatErrorSource::{Drop as D, Unlock as U};
        let ses = |r: f64, b: Option<f64>| FigureSes {
            rate: Some(r),
            amplitude: Some(1.0),
            beat_error: b,
        };
        let s = sourced_indices(
            Some(0.0),
            &[
                (
                    Position::CH,
                    Some(2.0),
                    Some(280.0),
                    Some(0.2),
                    Some(U),
                    ses(0.3, Some(0.02)),
                ),
                (
                    Position::CH,
                    Some(4.0),
                    Some(280.0),
                    Some(0.6),
                    Some(D),
                    ses(0.4, None),
                ),
                (
                    Position::CB,
                    Some(1.0),
                    Some(270.0),
                    Some(0.3),
                    Some(U),
                    ses(0.5, Some(0.03)),
                ),
                (
                    Position::H3,
                    Some(1.0),
                    Some(270.0),
                    Some(0.3),
                    Some(U),
                    FigureSes::NONE,
                ),
            ],
        );
        let at = |p: Position| s.positions.iter().find(|v| v.position == p).unwrap().ses;
        let du = at(Position::CH);
        assert!((du.rate.unwrap() - 0.25).abs() < 1e-12, "{du:?}");
        assert!((du.amplitude.unwrap() - 1.0 / 2f64.sqrt()).abs() < 1e-12);
        assert_eq!(s.positions[0].beat_error_ms, Some(0.2), "the unlock's");
        assert_eq!(du.beat_error, Some(0.02), "the unlock reading's alone");
        assert_eq!(at(Position::CB), ses(0.5, Some(0.03)));
        assert_eq!(at(Position::H3), FigureSes::NONE);
    }

    /// A position read twice whose second stretch has no rate and no
    /// amplitude (too short to read them) keeps the first reading's rate
    /// and amplitude ±: each ± is over the readings with that figure, as
    /// the figure is (Vernon 180 on #2085, `session` on a take holding a
    /// position twice, one stretch short).
    #[test]
    fn a_reading_without_a_figure_leaves_its_positions_pm_alone() {
        let first = FigureSes {
            rate: Some(0.3),
            amplitude: Some(1.5),
            beat_error: None,
        };
        let s = sourced_indices(
            Some(0.0),
            &[
                (Position::CH, Some(2.0), Some(280.0), None, None, first),
                (Position::CH, None, None, None, None, FigureSes::NONE),
            ],
        );
        let ch = s
            .positions
            .iter()
            .find(|v| v.position == Position::CH)
            .unwrap();
        assert_eq!(ch.ses.rate, Some(0.3));
        assert_eq!(ch.ses.amplitude, Some(1.5));
    }

    /// Each form of what a mean is of, whole (#2922, Hugh 211 on #3590).
    #[test]
    fn a_mean_says_how_many_positions_it_is_of() {
        for (over, measured, mean, words) in [
            (5, 6, true, "the mean of 5 of the 6 positions measured"),
            (3, 3, true, "the mean of the 3 positions measured"),
            (1, 3, true, "from 1 of the 3 positions measured"),
            (
                1,
                3,
                false,
                "only 1 of the 3 positions measured gives one, too few for a mean",
            ),
            (1, 1, true, "from the one position measured"),
            (1, 1, false, "one position measured is too few for a mean"),
            (0, 2, false, "none of the 2 positions measured gives one"),
            (0, 1, false, "the one position measured gives none"),
        ] {
            assert_eq!(mean_of_words(over, measured, mean), words);
        }
    }

    /// The count behind each mean is the positions it is taken over: a
    /// beat error's of the chosen source alone, and 0 where there is no
    /// mean (Norm 134 on #2877): three from the unlock and two from the
    /// drop count 3; one of each, no mean, counts 0.
    #[test]
    fn a_means_count_is_the_positions_it_is_over() {
        use crate::steadiness::SeriesKind::{Amplitude, BeatError, Rate};
        use BeatErrorSource::{Drop, Unlock};
        let mixed = [
            row(Position::H9, 0.3, Unlock),
            row(Position::H6, 0.3, Unlock),
            row(Position::H3, 0.3, Unlock),
            row(Position::H12, 0.5, Drop),
            row(Position::H1h30, 0.5, Drop),
        ];
        let ix = sourced_indices_over(None, &mixed, &Position::UPRIGHT);
        let count = |ix: &StateIndices, k| group_count(&ix.positions, k, None);
        assert_eq!([count(&ix, Rate), count(&ix, Amplitude)], [5, 5]);
        assert_eq!(count(&ix, BeatError), 3);
        assert!((ix.beat_error_mean.unwrap() - 0.3).abs() < 1e-12);
        let pair = [row(Position::H9, 0.3, Unlock), row(Position::H6, 0.5, Drop)];
        let ix = sourced_indices_over(None, &pair, &Position::UPRIGHT);
        assert_eq!(ix.beat_error_mean, None);
        assert_eq!(count(&ix, BeatError), 0);
        assert_eq!(count(&ix, Rate), 2);
    }

    /// A Ten pair compares every position both read, the 45° stops too;
    /// Im stays over the six (Walter 195 on #3091).
    #[test]
    fn a_ten_pair_compares_its_ten() {
        let at = |p: Position, rate: f64| (p, Some(rate), Some(270.0), None, None, FigureSes::NONE);
        let full: Vec<SourcedFigures> = Position::TEN.into_iter().map(|p| at(p, 1.0)).collect();
        let later: Vec<SourcedFigures> = Position::TEN
            .into_iter()
            .enumerate()
            .map(|(i, p)| at(p, i as f64))
            .collect();
        let c = compared(&full, 24.0, &later, [Some(52.0); 2], [&Position::TEN; 2]).unwrap();
        assert_eq!(c.rows.len(), 10);
        assert!(Position::TEN
            .iter()
            .all(|p| c.rows.iter().any(|r| r.0 == *p)));
        let six = compared(
            &full[..6],
            24.0,
            &later[..6],
            [Some(52.0); 2],
            [&Position::ALL; 2],
        )
        .unwrap();
        assert_eq!(six.rows.len(), 6);
        assert_eq!(c.im, six.im);
    }

    /// Im and Ie are given only where both tests had all six picked: for
    /// Dial Down and 4:30 Down, whose changes are −2.0 and −3.0, neither
    /// is, though Dial Down was read in both (Norm 262's known answer on
    /// #3705). One of the six picked and not read still gives them.
    #[test]
    fn im_and_ie_need_all_six_picked_in_both_tests() {
        use Position::{H1h30, CB, CH};
        let at = |p: Position, rate: f64| (p, Some(rate), Some(270.0), None, None, FigureSes::NONE);
        let of = |full: &[SourcedFigures], later: &[SourcedFigures], picked: [&[Position]; 2]| {
            compared(full, 24.0, later, [Some(52.0); 2], picked).unwrap()
        };
        let two = [CB, H1h30];
        let full = [at(CB, 3.0), at(H1h30, -1.0)];
        let later = [at(CB, 1.0), at(H1h30, -4.0)];
        let c = of(&full, &later, [&two, &two]);
        let changes: Vec<_> = c.rows.iter().map(|(p, v)| (*p, v[2])).collect();
        assert_eq!(changes, [(CB, Some(-2.0)), (H1h30, Some(-3.0))]);
        assert_eq!((c.six, c.im, c.ie), (false, None, None));
        // The six in one test alone isn't enough, either way round.
        for picked in [[&Position::ALL[..], &two], [&two, &Position::ALL[..]]] {
            let c = of(&full, &later, picked);
            assert_eq!((c.six, c.im, c.ie), (false, None, None));
        }
        // All six picked, Dial Up not read at 24 h.
        let six = |rate: f64| Position::ALL.map(|p| at(p, rate)).to_vec();
        let read: Vec<_> = six(3.0).into_iter().filter(|f| f.0 != CH).collect();
        let c = of(&six(1.0), &read, [&Position::ALL; 2]);
        assert_eq!((c.six, c.im, c.ie), (true, Some(2.0), Some(2.0)));
    }
}
