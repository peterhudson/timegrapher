//! What changed between two Positions Tests (#1866, #2201; Norm 268's ruling
//! on #1866): each figure of both, its change as their printed figures
//! differ, the change's ±, and why there is none where there is none. A
//! full-wind test and its later half go by the same reasons
//! ([`super::comparison`], Norm 268 on #4878).

use super::*;
use crate::clockstore::InputId;
use crate::figure_text::{base_digits, printed_change};
use crate::steadiness::SeriesKind;
use crate::stop::table::{ListFigures, PositionsFigures};

/// One of the two tests, as its own table has it.
pub struct TestRead<'a> {
    pub readings: &'a [Reading],
    /// The positions its averages are over.
    pub list: &'a [Position],
    pub table: &'a PositionsFigures,
    pub averages: &'a ListFigures,
    /// What its amplitudes are read at; `None` where that wasn't recorded.
    pub lift_deg: Option<f64>,
}

/// What a test's figures rest on: whether two tests' compare goes by it.
#[derive(Debug, Clone, Default)]
pub struct ReadOn {
    /// One for each reading.
    pub rates: Vec<RateOn>,
    /// What its amplitudes are read at; `None` where that wasn't recorded.
    pub lift_deg: Option<f64>,
}

/// What a reading's rate rests on, each `None` where it isn't known.
#[derive(Debug, Clone)]
pub struct RateOn {
    pub position: Position,
    pub bph: Option<u32>,
    /// Whether it is corrected for the sound card's clock.
    pub corrected: Option<bool>,
    /// The sound card it was recorded on.
    pub card: Option<InputId>,
    /// The file it was read from, where that is one.
    pub file: Option<std::path::PathBuf>,
}

impl RateOn {
    /// Whether both were recorded on one sound card, where that is known: one
    /// recording is, whatever its card is.
    fn one_card(&self, other: &RateOn) -> Option<bool> {
        if self.file.is_some() && self.file == other.file {
            return Some(true);
        }
        Some(self.card.as_ref()?.same(other.card.as_ref()?))
    }
}

impl ReadOn {
    pub fn of<'a>(readings: impl IntoIterator<Item = &'a Reading>, lift_deg: Option<f64>) -> Self {
        let rates = readings.into_iter().map(|r| RateOn {
            position: r.position,
            bph: Some(r.bph),
            corrected: Some(r.measurement.clock_applied.is_some()),
            card: r.measurement.recorded_on.clone(),
            file: r.measurement.read_from.clone(),
        });
        ReadOn {
            rates: rates.collect(),
            lift_deg,
        }
    }

    fn in_position(&self, p: Position) -> impl Iterator<Item = &RateOn> {
        self.rates.iter().filter(move |r| r.position == p)
    }
}

/// A figure of both tests, the earlier first.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Change {
    pub of: [Option<f64>; 2],
    /// The later as printed less the earlier as printed, where they compare.
    pub change: Option<f64>,
    /// The change's ±, √(a² + b²), where both figures have one.
    pub se: Option<f64>,
}

/// Why a figure both tests have is given no change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoChange {
    BeatRates,
    /// One rate is corrected for the sound card's clock and the other isn't.
    OneCorrected,
    /// Whether one of them is isn't known: kept by an older build.
    CorrectionNotKnown,
    /// Neither is, and they were recorded on two sound cards.
    OtherCard,
    /// Neither is, and it isn't known that they were recorded on one.
    CardNotKnown,
    Lifts(LiftGap),
    /// One beat error is from the unlock and the other from the drop.
    BeatErrorSources,
}

impl NoChange {
    /// In words, the two tests called `tests` ("15 Dec"), each with the word
    /// before it where something was `at` it ("on 15 Dec").
    pub fn text(self, tests: [&str; 2], at: [&str; 2]) -> String {
        match self {
            NoChange::BeatRates => {
                "No change is given: the two tests were read at different beat rates.".into()
            }
            NoChange::OneCorrected => {
                "No rate change is given: the rate is corrected for the sound \
                 card's clock in only one of the two tests."
                    .into()
            }
            NoChange::CorrectionNotKnown => {
                "No rate change is given: it isn't known whether both rates are \
                 corrected for the sound card's clock."
                    .into()
            }
            NoChange::OtherCard => {
                "No rate change is given: neither rate is corrected for the sound \
                 card's clock, and the two tests were recorded on different sound cards."
                    .into()
            }
            NoChange::CardNotKnown => {
                "No rate change is given: neither rate is corrected for the sound \
                 card's clock, and whether both tests were recorded on one sound card isn't \
                 known."
                    .into()
            }
            NoChange::Lifts(gap) => {
                format!("No amplitude change is given: {}", gap.why_of(tests, at))
            }
            NoChange::BeatErrorSources => {
                "No beat error change is given: one test's is from the unlock \
                 and the other's from the drop."
                    .into()
            }
        }
    }
}

/// The later test against the earlier.
#[derive(Debug, Clone, PartialEq)]
pub struct TestChanges {
    /// Rate, amplitude and beat error in each position either test has.
    pub positions: Vec<(Position, [Change; 3])>,
    /// The averages of the three.
    pub averages: [Change; 3],
    /// Largest difference in rate, vertical minus horizontal of rate and of
    /// amplitude, and largest beat error; none of these has a ±.
    pub differences: [Change; 4],
    /// Each reason with the positions it is for: none where it is for all
    /// that both tests have the figure in.
    pub why: Vec<(NoChange, Vec<Position>)>,
    /// An average or a difference both tests have has no change as it is of
    /// other positions in each.
    pub other_positions: bool,
}

/// Rate, amplitude and beat error, as the figures here are ordered.
pub(super) const RATE: usize = 0;
pub(super) const AMPLITUDE: usize = 1;
const BEAT_ERROR: usize = 2;
const KINDS: [SeriesKind; 3] = [
    SeriesKind::Rate,
    SeriesKind::Amplitude,
    SeriesKind::BeatError,
];
const DIGITS: [usize; 3] = [
    base_digits::RATE,
    base_digits::AMPLITUDE,
    base_digits::BEAT_ERROR,
];

/// A position's three figures, each with its ±.
fn figures_of(v: &PositionValue) -> [(Option<f64>, Option<f64>); 3] {
    [
        (v.rate_s_per_day, v.ses.rate),
        (v.amplitude_deg, v.ses.amplitude),
        (v.beat_error_ms, v.ses.beat_error),
    ]
}

impl TestRead<'_> {
    fn at(&self, p: Position) -> Option<&PositionValue> {
        self.table.ix.positions.iter().find(|v| v.position == p)
    }

    fn read_in(&self, p: Position) -> impl Iterator<Item = &Reading> {
        self.readings.iter().filter(move |r| r.position == p)
    }

    /// The positions its average of `kind` is over, each with how many times
    /// it counts there.
    fn behind(&self, kind: usize) -> Vec<(Position, usize)> {
        let twice = (1..self.list.len()).any(|i| self.list[..i].contains(&self.list[i]));
        let source = self.averages.beat_error_source;
        let gives = |r: &&Reading| match kind {
            RATE => r.measurement.rate_s_per_day.is_some(),
            AMPLITUDE => r.measurement.amplitude_deg.is_some(),
            _ => r.measurement.beat_error().is_some() && r.measurement.beat_error_source == source,
        };
        let times = |p| self.read_in(p).filter(gives).count();
        (self.table.ix.positions.iter())
            .filter(|v| self.list.contains(&v.position) && figures_of(v)[kind].0.is_some())
            .filter(|v| kind != BEAT_ERROR || v.beat_error_source == source)
            .map(|v| (v.position, if twice { times(v.position) } else { 1 }))
            .collect()
    }
}

/// Why nothing read in `p` compares.
pub(super) fn beat_rate_gap(on: [&ReadOn; 2], p: Position) -> Option<NoChange> {
    let mut rates = on.into_iter().flat_map(|t| t.in_position(p));
    let first = rates.find_map(|r| r.bph);
    (rates.any(|r| r.bph.is_some() && r.bph != first)).then_some(NoChange::BeatRates)
}

/// Why the two tests' rates in `p` don't compare.
/// A test that says nothing of `p` doesn't say what its figure there rests on.
pub(super) fn rate_gap(on: [&ReadOn; 2], p: Position) -> Option<NoChange> {
    let all = || on.into_iter().flat_map(|t| t.in_position(p));
    let corrected = |is| all().any(|r| r.corrected == is);
    let unread = on.iter().any(|t| t.in_position(p).next().is_none());
    beat_rate_gap(on, p).or_else(|| {
        if unread || corrected(None) {
            Some(NoChange::CorrectionNotKnown)
        } else if corrected(Some(true)) {
            corrected(Some(false)).then_some(NoChange::OneCorrected)
        } else {
            let first = all().next()?;
            let one: Option<Vec<bool>> = all().skip(1).map(|r| r.one_card(first)).collect();
            match one {
                None => Some(NoChange::CardNotKnown),
                Some(one) => one.contains(&false).then_some(NoChange::OtherCard),
            }
        }
    })
}

/// Why their amplitudes don't.
pub(super) fn amplitude_gap(on: [&ReadOn; 2], p: Position) -> Option<NoChange> {
    let lifts = || LiftGap::of(on.map(|t| t.lift_deg)).map(NoChange::Lifts);
    beat_rate_gap(on, p).or_else(lifts)
}

/// Why the two tests' figures of `kind` in `p` don't compare, each read `on`,
/// their beat errors there from `sources`.
pub(crate) fn gap(
    on: [&ReadOn; 2],
    sources: [Option<BeatErrorSource>; 2],
    p: Position,
    kind: SeriesKind,
) -> Option<NoChange> {
    match kind {
        SeriesKind::Rate => rate_gap(on, p),
        SeriesKind::Amplitude => amplitude_gap(on, p),
        SeriesKind::BeatError => beat_rate_gap(on, p)
            .or_else(|| (sources[0] != sources[1]).then_some(NoChange::BeatErrorSources)),
    }
}

/// The change in `of`, each figure with its ±, printed to `digits`, where
/// the two `compare`.
fn change(of: [(Option<f64>, Option<f64>); 2], digits: usize, compare: bool) -> Change {
    let [(a, a_se), (b, b_se)] = of;
    let change = a.zip(b).filter(|_| compare);
    let change = change.map(|(a, b)| printed_change(a, b, digits));
    Change {
        of: [a, b],
        change,
        se: change.and_then(|_| Some(a_se?.hypot(b_se?))),
    }
}

/// `tests`, the earlier first, set against each other.
pub fn test_changes(tests: &[TestRead; 2]) -> TestChanges {
    let on = tests.each_ref().map(|t| ReadOn::of(t.readings, t.lift_deg));
    let on = on.each_ref();
    let mut order: Vec<Position> = Vec::new();
    let listed = tests.iter().flat_map(|t| t.list.iter().copied());
    let read = (tests.iter()).flat_map(|t| t.table.ix.positions.iter().map(|v| v.position));
    for p in listed.chain(read) {
        if !order.contains(&p) && tests.iter().any(|t| t.at(p).is_some()) {
            order.push(p);
        }
    }

    // Each position both have a figure of a kind in, and why it has no change.
    let mut both: Vec<(Position, usize, Option<NoChange>)> = Vec::new();
    let mut positions = Vec::new();
    for &p in &order {
        let of = tests.each_ref().map(|t| t.at(p).map(figures_of));
        let sources = tests.each_ref().map(|t| t.at(p)?.beat_error_source);
        positions.push((
            p,
            [RATE, AMPLITUDE, BEAT_ERROR].map(|kind| {
                let of = of.map(|f| f.map_or((None, None), |f| f[kind]));
                let gap = gap(on, sources, p, KINDS[kind]);
                if of.iter().all(|f| f.0.is_some()) {
                    both.push((p, kind, gap));
                }
                change(of, DIGITS[kind], gap.is_none())
            }),
        ));
    }

    let mut other_positions = false;
    // A figure over the positions `of` a test, of those its average is over.
    let mut over = |values: [(Option<f64>, Option<f64>); 2], kind: usize, of: &[Position]| {
        let [a, b] = tests.each_ref().map(|t| {
            let mut behind = t.behind(kind);
            behind.retain(|b| of.contains(&b.0));
            behind
        });
        let same = a.len() == b.len() && a.iter().all(|p| b.contains(p));
        let is_behind = |p| a.iter().chain(&b).any(|b| b.0 == p);
        let clear = (both.iter()).all(|(p, k, gap)| *k != kind || !is_behind(*p) || gap.is_none());
        let given = values.iter().all(|v| v.0.is_some());
        other_positions |= given && clear && !same;
        change(values, DIGITS[kind], same && clear)
    };
    let averages = [RATE, AMPLITUDE, BEAT_ERROR].map(|kind| {
        let of = tests.each_ref().map(|t| {
            let a = t.averages;
            let o = [a.rate, a.amplitude, a.beat_error][kind];
            (o.mean, o.mean_se)
        });
        over(of, kind, &order)
    });
    let bare = |of: &dyn Fn(&StateIndices) -> Option<f64>| {
        tests.each_ref().map(|t| (of(&t.table.ix), None))
    };
    let differences = [
        over(bare(&|ix| ix.d_rate), RATE, &order),
        over(bare(&|ix| ix.dvh_rate), RATE, &Position::ALL),
        over(bare(&|ix| ix.dvh_amplitude), AMPLITUDE, &Position::ALL),
        over(
            bare(&|ix| Some(ix.beat_error_max?.beat_error_ms)),
            BEAT_ERROR,
            &order,
        ),
    ];
    TestChanges {
        positions,
        averages,
        differences,
        why: reasons(&both),
        other_positions,
    }
}

/// Each reason in `both`, once, with the positions it is for
/// ([`TestChanges::why`]).
pub(super) fn reasons(
    both: &[(Position, usize, Option<NoChange>)],
) -> Vec<(NoChange, Vec<Position>)> {
    let mut why: Vec<(NoChange, Vec<Position>)> = Vec::new();
    for (p, _, gap) in both {
        let Some(gap) = gap else { continue };
        match why.iter_mut().find(|w| w.0 == *gap) {
            Some((_, of)) if of.contains(p) => {}
            Some((_, of)) => of.push(*p),
            None => why.push((*gap, vec![*p])),
        }
    }
    for (gap, of) in &mut why {
        // The kinds of figure it is the reason for.
        let kind = |k: usize| both.iter().any(|b| b.1 == k && b.2 == Some(*gap));
        if (both.iter()).all(|(p, k, _)| !kind(*k) || of.contains(p)) {
            of.clear();
        }
    }
    why
}

/// Why no change is given, in words ([`NoChange::text`]): what is said of all
/// that both tests have, and of some positions, each called `name`.
pub fn why_words(
    why: &[(NoChange, Vec<Position>)],
    (tests, at): ([&str; 2], [&str; 2]),
    name: &dyn Fn(Position) -> String,
) -> [Vec<String>; 2] {
    let (of_all, of_some): (Vec<_>, Vec<_>) = why.iter().partition(|w| w.1.is_empty());
    let words = |(why, of): &(NoChange, Vec<Position>)| {
        let of: Vec<String> = of.iter().map(|p| name(*p)).collect();
        match &of[..] {
            [] => why.text(tests, at),
            of => format!("{}: {}", of.join(", "), why.text(tests, at)),
        }
    };
    [of_all, of_some].map(|w| w.into_iter().map(words).collect())
}

#[cfg(test)]
#[path = "session_changes_tests.rs"]
mod tests;
