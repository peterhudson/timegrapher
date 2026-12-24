//! The hours of a run turned through several positions, read over whole
//! rounds (#3430, Norm 263, issuecomment-7960320363), so the positions
//! that happen to fall in an hour never move its figures.
//!
//! - **Round:** consecutive whole visits ([`until::spans`]) until every
//!   different position of the cycle has one. A visit that isn't whole
//!   drops the round under way, and a new one starts after it.
//! - **Hour:** a round belongs to the hour that holds its middle on true
//!   time, from its first visit's measured start to its last's end.
//! - **Figures:** each position's visits are averaged first, then the
//!   positions. A round with a visit that lacks a figure gives none for
//!   that quantity. An hour with no round has no figure.

use super::cycle::{left_out, measured, Cycled};
use super::{grid, Hour, Pause, Sound, Visit};
use crate::clean::Cuts;
use crate::dsp::mean_of;
use crate::measure::{self, Caveat};
use crate::plan::until::{self, Span};
use crate::session::{
    self, mean_se, select_beat_errors, BeatErrorSource, FigureSes, BORROW_LOOK_S,
};
use crate::stream::BeatLog;
use serde::{Deserialize, Serialize};

/// How a run's kept hours were read, in `power-reserve.json`
/// (`hours_read`). A run turned through several positions without it kept
/// hours that mix its positions, and they are never shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoursRead {
    WholeRounds,
}

/// What a surface says in place of the hours of an old run it couldn't
/// read again ([`HoursRead`]).
pub const OLD_HOURS: &str = "The hours kept with this run mix its positions, so they are left out.";

/// What each hour is, in a few words: "mean of 6 positions".
fn mean_words(positions: usize) -> String {
    format!("mean of {positions} positions")
}

/// A run's `line` saying what its hours are, where they are the mean of
/// `positions`: "4 h 12 min · Running · Mean of 6 positions".
pub fn titled(line: String, positions: Option<usize>) -> String {
    match positions {
        Some(k) => format!("{line} \u{b7} M{}", &mean_words(k)[1..]),
        None => line,
    }
}

/// What each hour is, in full, for the Info panel.
pub fn hours_words(positions: usize) -> String {
    format!(
        "Each hour is the {}, read over whole rounds. An hour with no whole round has no figure.",
        mean_words(positions)
    )
}

/// How many different positions `codes` names, where they are two or more.
pub(super) fn several<'a>(codes: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let set: std::collections::BTreeSet<&str> = codes.into_iter().collect();
    (set.len() >= 2).then_some(set.len())
}

/// A run's visits, as its rounds are cut from them.
#[derive(Debug, Clone, Copy)]
pub struct Rounds<'a> {
    /// How many different positions its cycle lists, two or more.
    pub(super) positions: usize,
    pub(super) each_s: f64,
    pub(super) visits: &'a [Visit],
    pub(super) pauses: &'a [Pause],
}

impl Cycled {
    /// How many different positions the cycle lists; none for one.
    pub fn several(&self) -> Option<usize> {
        several(self.positions.iter().map(String::as_str))
    }

    /// The kept run's rounds, `pauses` its results'; none for a cycle of
    /// one position.
    pub fn rounds<'a>(&'a self, pauses: &'a [Pause]) -> Option<Rounds<'a>> {
        Some(Rounds {
            positions: self.several()?,
            each_s: self.each_s,
            visits: &self.visits,
            pauses,
        })
    }
}

impl Rounds<'_> {
    /// The rounds closed so far, each its whole visits in order.
    fn closed(&self) -> Vec<Vec<Span>> {
        let (mut out, mut open) = (Vec::new(), Vec::<Span>::new());
        // Only closed visits are read, so no end is needed.
        for s in until::spans(self.visits, self.positions, self.each_s, self.pauses, 0.0) {
            if !s.whole {
                open.clear();
                continue;
            }
            open.push(s);
            if several(open.iter().map(|s| s.position.as_str())) == Some(self.positions) {
                out.push(std::mem::take(&mut open));
            }
        }
        out
    }

    /// How many of the run's hours no later round can add to: those that
    /// end by the middle of the latest round closed. A running chart
    /// measures the rest again. The run's first beat is at `first_s`.
    pub fn settled(&self, sound: &Sound, first_s: f64) -> u32 {
        let cuts = Cuts::new(sound.clock, sound.breaks, sound.masked);
        let last = self
            .closed()
            .last()
            .and_then(|r| hour_of(&cuts, first_s, r));
        last.unwrap_or(0)
    }
}

/// The hour that holds the middle of `round` on true time, counted from
/// the first beat at `first_s`; none before it.
fn hour_of(cuts: &Cuts, first_s: f64, round: &[Span]) -> Option<u32> {
    let from = cuts.true_time(round.first()?.from_s);
    let to = cuts.true_time(round.last()?.to_s);
    let h = ((0.5 * (from + to) - cuts.true_time(first_s)) / 3600.0).floor();
    (h >= 0.0).then_some(h as u32)
}

/// One visit read.
#[derive(Clone)]
struct Read {
    position: String,
    rate: Option<f64>,
    amplitude: Option<f64>,
    beat_error: Option<(f64, BeatErrorSource)>,
    ses: FigureSes,
    caveats: Vec<Caveat>,
    read_s: f64,
}

/// The run's hours from hour `from` on, on [`super::hours_from`]'s grid.
pub(super) fn hours(
    sound: &Sound,
    (first_s, last_s): (f64, f64),
    from: u32,
    rounds: &Rounds,
) -> Vec<Hour> {
    let cuts = Cuts::new(sound.clock, sound.breaks, sound.masked);
    let end_s = sound.log.duration_s;
    let masked = session::with_holes(sound.masked, &left_out(rounds.visits, end_s));
    let stops = measured(rounds.visits, end_s);
    let closed = rounds.closed();
    grid(&cuts, first_s, last_s, from)
        .into_iter()
        .map(|(hour, ta, tb)| {
            let read: Vec<Vec<Read>> = closed
                .iter()
                .filter(|r| hour_of(&cuts, first_s, r) == Some(hour))
                .map(|r| round_read(sound, &masked, &stops, r))
                .collect();
            hour_from(&read, hour, tb - ta, sound.log.bph)
        })
        .collect()
}

/// Each visit of `round` read by the one core reading over its measured
/// span, a visit too short for its own ± borrowing from the run's other
/// `stops`. Only the sound such a borrowing can reach is looked through,
/// so a round costs the same late in a run as early.
fn round_read(
    sound: &Sound,
    masked: &[(f64, f64)],
    stops: &[(f64, f64)],
    round: &[Span],
) -> Vec<Read> {
    // A reach doubles until it is BORROW_LOOK_S or more: under twice it.
    let lo = round.first().map_or(0.0, |s| s.from_s) - 2.0 * BORROW_LOOK_S;
    let hi = round.last().map_or(0.0, |s| s.to_s) + 2.0 * BORROW_LOOK_S;
    let near = |spans: &[(f64, f64)]| -> Vec<(f64, f64)> {
        let inside = spans.iter().filter(|(a, b)| *b > lo && *a < hi);
        inside.copied().collect()
    };
    let (log, masked, stops) = (part_of(sound.log, lo, hi), near(masked), near(stops));
    round
        .iter()
        .map(|s| {
            let span = (s.from_s, s.to_s);
            let m =
                session::measure_reading(&log, sound.clock, sound.breaks, &masked, span, &stops);
            Read {
                position: s.position.clone(),
                rate: m.rate_s_per_day,
                amplitude: m.amplitude_deg,
                beat_error: m.beat_error_signed().zip(m.beat_error_source),
                ses: FigureSes::of(&m),
                read_s: m.measured_s(),
                caveats: m.caveats,
            }
        })
        .collect()
}

/// `log` with only its beats and windows from `lo` to `hi`, on the same
/// seconds.
fn part_of(log: &BeatLog, lo: f64, hi: f64) -> BeatLog {
    let w = &log.amplitude_windows;
    let from = w.partition_point(|w| w.end_s < lo);
    let to = w.partition_point(|w| w.start_s < hi).max(from);
    let clipped = log.clipped_beats.iter().filter(|t| (lo..hi).contains(*t));
    let heard = log.snippets.iter().filter(|(t, _)| (lo..hi).contains(t));
    BeatLog {
        sample_rate: log.sample_rate,
        duration_s: log.duration_s,
        bph: log.bph,
        lift_deg: log.lift_deg,
        escapement: log.escapement,
        beats: log.beats[session::stretch_beats(&log.beats, lo, hi)].to_vec(),
        amplitude_windows: w[from..to].to_vec(),
        clipped_beats: clipped.copied().collect(),
        clipped_samples: log.clipped_samples,
        jumps: log.jumps.clone(),
        sided: log.sided.clone(),
        by_count: log.by_count.clone(),
        snippets: heard.cloned().collect(),
        sound_answers: log.sound_answers.clone(),
        lock_template_kept: log.lock_template_kept,
        rate_guessed: log.rate_guessed,
        other_rates: log.other_rates.clone(),
    }
}

/// The mean of a quantity over `rounds`, each position's visits first,
/// then the positions, with its ±: √(Σ over positions of SEₚ²) / k, none
/// where a visit has none. None with no round.
fn mean(
    rounds: &[&Vec<Read>],
    value: impl Fn(&Read) -> Option<f64>,
    se: impl Fn(&Read) -> Option<f64>,
) -> (Option<f64>, Option<f64>) {
    let mut by: std::collections::BTreeMap<&str, Vec<&Read>> = Default::default();
    for v in rounds.iter().flat_map(|r| r.iter()) {
        by.entry(&v.position).or_default().push(v);
    }
    let means = by
        .values()
        .filter_map(|p| mean_of(p.iter().filter_map(|v| value(v))));
    let ses = by.values().map(|p| mean_se(p.iter().map(|v| se(v))));
    (mean_of(means), mean_se(ses))
}

/// The hour `hour`, `span_s` long, from the rounds whose middle it holds.
fn hour_from(rounds: &[Vec<Read>], hour: u32, span_s: f64, bph: u32) -> Hour {
    let whole = |has: &dyn Fn(&Read) -> bool| -> Vec<&Vec<Read>> {
        rounds.iter().filter(|r| r.iter().all(has)).collect()
    };
    let rate = whole(&|v| v.rate.is_some());
    let amplitude = whole(&|v| v.amplitude.is_some());
    // A round's beat error is of one source, and so is the hour's: never
    // unlock and drop readings in one mean.
    let from = |v: &Read, s: BeatErrorSource| v.beat_error.is_some_and(|b| b.1 == s);
    let sources = rounds.iter().map(|r| {
        let first = r.first()?.beat_error?;
        r.iter().all(|v| from(v, first.1)).then_some(first)
    });
    let source = select_beat_errors(sources).beat_error_source;
    let beat_error = source.map_or(Vec::new(), |s| whole(&|v| from(v, s)));

    let rests = |r: &Vec<Read>| {
        [&rate, &amplitude, &beat_error]
            .iter()
            .any(|q| q.iter().any(|x| std::ptr::eq(*x, r)))
    };
    let mut caveats = Vec::new();
    let mut read_s = 0.0;
    for v in rounds.iter().filter(|r| rests(r)).flatten() {
        read_s += v.read_s;
        for c in &v.caveats {
            measure::add(&mut caveats, *c);
        }
    }
    let (rate_s_per_day, rate_se) = mean(&rate, |v| v.rate, |v| v.ses.rate);
    let (amplitude_deg, amplitude_se) = mean(&amplitude, |v| v.amplitude, |v| v.ses.amplitude);
    let (beat_error_ms, beat_error_se) = mean(
        &beat_error,
        |v| v.beat_error.map(|b| b.0),
        |v| v.ses.beat_error,
    );
    Hour {
        hour,
        span_s,
        rate_s_per_day,
        amplitude_deg,
        beat_error_ms,
        beat_error_source: source,
        rate_se,
        amplitude_se,
        beat_error_se,
        caveats,
        // A round reaches past the hour that holds its middle.
        read_s: read_s.min(span_s),
        bph: Some(bph),
    }
}

#[cfg(test)]
#[path = "rounds_tests.rs"]
mod tests;
