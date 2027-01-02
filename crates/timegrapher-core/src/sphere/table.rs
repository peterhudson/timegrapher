//! A whole-sphere Positions Test's figures as its table, its copies and
//! its kept file give them (#3064). Live, opened again and from the kept
//! file, the table is [`SphereSize::table`] of the same two things: each
//! position's figures, and the test's own ([`WholeSphere`]).

use serde::{Deserialize, Serialize};

use super::figures::{largest_difference, needed, REPEATS_MIN};
use super::test::SphereSize;
use crate::figure_text::{base_digits, signed_text};
use crate::session::{sourced_indices_over, FigureSes, Position, SourcedFigures};

/// One visit to a position, as read.
#[derive(Debug, Clone, Copy)]
pub struct Visit {
    pub figures: SourcedFigures,
    /// The middle of the sound it was read from, in seconds from any one
    /// moment.
    pub at_s: f64,
}

/// The test's own figures, kept beside its positions'.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WholeSphere {
    pub positions: SphereSize,
    /// The steady change of the watch's rate taken off every position's,
    /// s/d an hour; none where too few positions were read twice.
    pub drift_s_per_day_per_hour: Option<f64>,
    pub drift_se_s_per_day_per_hour: Option<f64>,
    /// The average over the sphere, each position by its share of it;
    /// none until nine positions in ten are read.
    pub sphere_average_s_per_day: Option<f64>,
    /// The average of the usual six, none until all six are read.
    pub usual_six_average_s_per_day: Option<f64>,
}

/// The words of the three figures over the positions.
pub const SPHERE_AVERAGE: &str = "Average Over the Sphere";
pub const USUAL_SIX_AVERAGE: &str = "Average of the Usual Six";
pub const LARGEST_DIFFERENCE: &str = crate::stop::table::LARGEST_DIFFERENCE;

/// A test's table: three figures over its positions, then a row for each.
#[derive(Debug, Clone, PartialEq)]
pub struct SphereTable {
    /// Its rate and amplitude, each where nine positions in ten gave one.
    pub sphere_average: [Option<f64>; 2],
    /// Beside the sphere average, where some positions gave no rate or no
    /// amplitude.
    pub sphere_note: Option<String>,
    /// Its rate, and that less the sphere average.
    pub usual_six: [Option<f64>; 2],
    pub largest_difference: Option<f64>,
    pub rows: Vec<SphereRow>,
    /// What was done for the watch's drift.
    pub drift: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SphereRow {
    pub position: Position,
    /// None for a position not visited yet.
    pub figures: Option<SourcedFigures>,
    pub from_average: Option<f64>,
}

/// In what order a table lists its positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// As round 1 visits them, for a test under way.
    Visited,
    /// The usual six, the rest from the fastest to the slowest, then those
    /// with no rate.
    Fastest,
}

impl SphereSize {
    /// Each position's figures over its `visits`, in the list's order, and
    /// the test's own: the rates with the drift taken off, each ± of the
    /// spread of the whole test, the amplitudes and beat errors averaged.
    pub fn read(self, visits: &[Visit]) -> (Vec<SourcedFigures>, WholeSphere) {
        let keys = self.keys();
        let figures = self.list().figures(&self.readings(visits));
        let each: Vec<SourcedFigures> = visits.iter().map(|v| v.figures).collect();
        let means = sourced_indices_over(None, &each, &keys).positions;
        let positions = (means.into_iter())
            .map(|v| {
                let i = keys.iter().position(|k| *k == v.position);
                let rate = i.and_then(|i| figures.positions[i]);
                let ses = FigureSes {
                    rate: rate.and_then(|r| r.se),
                    ..v.ses
                };
                (
                    v.position,
                    rate.map(|r| r.rate_s_per_day),
                    v.amplitude_deg,
                    v.beat_error_ms,
                    v.beat_error_source,
                    ses,
                )
            })
            .collect();
        let whole = WholeSphere {
            positions: self,
            drift_s_per_day_per_hour: figures.drift.map(|d| d.per_hour),
            drift_se_s_per_day_per_hour: figures.drift.map(|d| d.se),
            sphere_average_s_per_day: figures.sphere,
            usual_six_average_s_per_day: figures.usual_six,
        };
        (positions, whole)
    }
}

impl WholeSphere {
    /// The table of a test with these figures and its `positions`', as
    /// [`SphereSize::read`] gives both.
    pub fn table(&self, positions: &[SourcedFigures], order: Rows) -> SphereTable {
        let size = self.positions;
        let n = size.positions();
        let average = self.sphere_average_s_per_day;
        let mut rows: Vec<SphereRow> = (size.keys().into_iter())
            .map(|position| {
                let figures = positions.iter().find(|f| f.0 == position).copied();
                let rate = figures.and_then(|f| f.1);
                SphereRow {
                    position,
                    figures,
                    from_average: rate.zip(average).map(|(r, a)| r - a),
                }
            })
            .collect();
        let amplitudes: Vec<Option<f64>> =
            rows.iter().map(|r| r.figures.and_then(|f| f.2)).collect();
        let with_amplitude = amplitudes.iter().flatten().count();
        let amplitude = (size.list().average(&amplitudes)).filter(|_| with_amplitude >= needed(n));
        let rates: Vec<f64> = rows.iter().filter_map(SphereRow::rate).collect();
        if order == Rows::Fastest {
            rows.sort_by(|a, b| {
                let usual = |r: &SphereRow| Position::ALL.iter().position(|p| *p == r.position);
                let of = |r: &SphereRow| (usual(r).unwrap_or(usize::MAX), r.rate().is_none());
                let rate = |r: &SphereRow| r.rate().unwrap_or(0.0);
                (of(a).cmp(&of(b))).then_with(|| rate(b).total_cmp(&rate(a)))
            });
        }
        SphereTable {
            sphere_average: [average, amplitude],
            sphere_note: read_words(rates.len(), with_amplitude, n),
            usual_six: [
                self.usual_six_average_s_per_day,
                (self.usual_six_average_s_per_day.zip(average)).map(|(u, a)| u - a),
            ],
            largest_difference: largest_difference(&rates),
            rows,
            drift: self.drift_words(),
        }
    }

    /// "Corrected for a drift of +0.8 s/d per hour.", or that it isn't.
    fn drift_words(&self) -> String {
        match self.drift_s_per_day_per_hour {
            Some(d) => format!(
                "Corrected for a drift of {} s/d per hour.",
                signed_text(d, base_digits::RATE)
            ),
            None => format!(
                "Not corrected for drift, and no ± given: both need {REPEATS_MIN} positions read \
                 twice."
            ),
        }
    }
}

/// How many of a test's `n` positions gave a rate, where it isn't all:
/// "From 48 of 50 positions", or how many the average needs. With an
/// average rate, also how many of them gave an amplitude, where that is
/// another number: "From 48 of 50 positions, amplitude from 46".
fn read_words(rates: usize, amplitudes: usize, n: usize) -> Option<String> {
    let needs = needed(n);
    if rates < needs {
        return Some(format!("Needs {needs} of {n} positions"));
    }
    let amplitude = match amplitudes {
        a if a == rates => None,
        a if a < needs => Some(format!("needs {needs}")),
        a => Some(format!("from {a}")),
    };
    let from = format!("From {rates} of {n} positions");
    match amplitude {
        Some(a) if rates < n => Some(format!("{from}, amplitude {a}")),
        Some(a) => Some(format!("Amplitude {a} of {n} positions")),
        None => (rates < n).then_some(from),
    }
}

impl SphereRow {
    fn rate(&self) -> Option<f64> {
        self.figures.and_then(|f| f.1)
    }
}

impl SphereTable {
    /// The three figures over the positions, each with its name and its
    /// rate, rate less the sphere average, and amplitude.
    pub fn summary(&self) -> [(&'static str, [Option<f64>; 3]); 3] {
        let [average, amplitude] = self.sphere_average;
        let [six, six_from] = self.usual_six;
        [
            (SPHERE_AVERAGE, [average, None, amplitude]),
            (USUAL_SIX_AVERAGE, [six, six_from, None]),
            (LARGEST_DIFFERENCE, [self.largest_difference, None, None]),
        ]
    }

    /// What its rate and amplitude are, where they stand alone in a row of
    /// takes.
    pub fn average_words(&self) -> String {
        let note = (self.sphere_note.iter()).map(|n| format!(" {n}."));
        format!(
            "Rate and Amplitude: averages over the sphere of {} positions.{}",
            self.rows.len(),
            note.collect::<String>()
        )
    }

    /// The first lines under a file's table: how many positions
    /// the sphere average is from, and what was done for drift.
    pub fn lines(&self) -> Vec<String> {
        let from = (self.sphere_note.iter()).map(|n| format!("{SPHERE_AVERAGE}: {n}."));
        from.chain([self.drift.clone()]).collect()
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
