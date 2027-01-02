//! What changed between two Positions Tests (#1866, #2201; Norm 268's ruling
//! on #1866): each figure of both, its change as their printed figures
//! differ, the change's ±, and why there is none where there is none.

use super::*;
use crate::clockstore::InputId;
use crate::figure_text::{base_digits, printed_change};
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
    /// The sound card it was recorded on, where that is known.
    pub card: Option<&'a InputId>,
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
const RATE: usize = 0;
const AMPLITUDE: usize = 1;
const BEAT_ERROR: usize = 2;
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
        (self.table.ix.positions.iter())
            .filter(|v| self.list.contains(&v.position) && figures_of(v)[kind].0.is_some())
            .filter(|v| kind != BEAT_ERROR || v.beat_error_source == source)
            .map(|v| (v.position, if twice { v.readings } else { 1 }))
            .collect()
    }
}

/// Why the rates in `p` don't compare, and nothing else.
fn rate_gap(tests: &[TestRead; 2], p: Position) -> Option<NoChange> {
    let corrected = |t: &TestRead| {
        let mut each = t.read_in(p).map(|r| r.measurement.clock_applied.is_some());
        let first = each.next()?;
        each.all(|c| c == first).then_some(first)
    };
    match [corrected(&tests[0]), corrected(&tests[1])] {
        [Some(true), Some(true)] => None,
        [Some(false), Some(false)] => match [tests[0].card, tests[1].card] {
            [Some(a), Some(b)] if a.same(b) => None,
            [Some(_), Some(_)] => Some(NoChange::OtherCard),
            _ => Some(NoChange::CardNotKnown),
        },
        _ => Some(NoChange::OneCorrected),
    }
}

/// Why the two tests' figures of `kind` in `p` don't compare.
fn gap(tests: &[TestRead; 2], p: Position, kind: usize) -> Option<NoChange> {
    let mut rates = tests.iter().flat_map(|t| t.read_in(p)).map(|r| r.bph);
    let first = rates.next();
    if rates.any(|r| Some(r) != first) {
        return Some(NoChange::BeatRates);
    }
    match kind {
        RATE => rate_gap(tests, p),
        AMPLITUDE => LiftGap::of(tests.each_ref().map(|t| t.lift_deg)).map(NoChange::Lifts),
        _ => {
            let source = |t: &TestRead| t.at(p).and_then(|v| v.beat_error_source);
            (source(&tests[0]) != source(&tests[1])).then_some(NoChange::BeatErrorSources)
        }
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
        positions.push((
            p,
            [RATE, AMPLITUDE, BEAT_ERROR].map(|kind| {
                let of = of.map(|f| f.map_or((None, None), |f| f[kind]));
                let gap = gap(tests, p, kind);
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
        let clear = (both.iter()).all(|(p, k, gap)| *k != kind || !of.contains(p) || gap.is_none());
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
fn reasons(both: &[(Position, usize, Option<NoChange>)]) -> Vec<(NoChange, Vec<Position>)> {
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

#[cfg(test)]
#[path = "session_changes_tests.rs"]
mod tests;
