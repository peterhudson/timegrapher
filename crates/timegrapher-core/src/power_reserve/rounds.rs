//! The hours of a run turned through several positions, read over whole
//! rounds (#3430, Norm 263, issuecomment-7960320363), so the positions
//! that happen to fall in an hour never move its figures.
//!
//! - **Round:** consecutive whole visits ([`until::spans`]) until every
//!   different position of the cycle has one. A visit that isn't whole
//!   drops the round under way, and a new one starts after it.
//! - **Hour:** a round belongs to the hour that holds its middle on true
//!   time, from its first visit's measured start to its last's end.
//! - **Rounds longer than an hour** ([`by_round`], #4637): each is a row of
//!   its own in place of the hours, from the end of the visit before it
//!   (else the first beat) to its last visit's end, so the turn to it is its
//!   own. A stretch outside any is a row too, a part round.
//! - **Figures:** each position's visits are averaged first, then the
//!   positions. A round with a visit that lacks a figure gives none for
//!   that quantity. An hour with no round, and a part round, has no figure.

use super::cycle::{left_out, measured, settlings, Cycle, Cycled};
use super::warmth::with_temperature;
use super::{grid, Hour, Pause, Sound, Visit};
use crate::clean::Cuts;
use crate::cores::on_every_core;
use crate::dsp::mean_of;
use crate::figure_text::fixed_text;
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

/// [`OLD_HOURS`] of a run whose rounds are longer than an hour.
pub const OLD_ROUNDS: &str =
    "The hours kept with this run don't follow its rounds, so they are left out.";

/// What a row of a run turned through several positions is the mean of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeanOf {
    /// How many different positions the cycle lists.
    pub positions: usize,
    /// How many whole rounds are in the row, those with no figure too.
    pub rounds: usize,
}

/// Whether a cycle through `list`, each visit `settle_s` then `each_s` long,
/// is shown round by round, not hour by hour: one pass of it takes an hour or
/// more (Norm 268 on #4637). A step to the position already held is no
/// visit. Its turns aren't counted, as no setting holds their time, so a run
/// never changes form part way.
fn by_round<T: PartialEq>(list: &[T], settle_s: f64, each_s: f64) -> bool {
    let next = list.iter().cycle().skip(1);
    let visits = list.iter().zip(next).filter(|(a, b)| a != b).count();
    visits as f64 * (settle_s + each_s) >= 3600.0
}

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

/// What each hour, or each row `by_round`, is, in full, for the Info panel.
fn hours_words(positions: usize, by_round: bool) -> String {
    let mean = mean_words(positions);
    if by_round {
        return format!("Each row is one whole round, the {mean}. A part round has no figure.");
    }
    format!(
        "Each hour is the {mean}, read over whole rounds. An hour with no whole round has no figure."
    )
}

/// A row's words from `from_h` to `to_h` hours, to a tenth: "20.3–21.3 h",
/// at least a tenth long, as a last part hour's are.
pub(crate) fn span_words(from_h: f64, to_h: f64) -> String {
    let tenth = |h: f64| (10.0 * h).round() / 10.0;
    let to = tenth(to_h).max(tenth(from_h) + 0.1);
    format!("{}–{} h", fixed_text(from_h, 1), fixed_text(to, 1))
}

/// What a row that is only part of a round adds to its words.
pub(crate) const PART_ROUND: &str = " \u{b7} part round";

impl Hour {
    /// Whether it is a mean of several positions with no figure.
    pub(super) fn no_mean(&self) -> bool {
        self.mean_of.is_some() && self.no_figure()
    }

    fn no_figure(&self) -> bool {
        [self.rate_s_per_day, self.amplitude_deg, self.beat_error_ms] == [None; 3]
    }

    /// Whether it is time outside any whole round, in a run shown by round.
    pub fn part_round(&self) -> bool {
        self.start_s.is_some() && self.mean_of.is_some_and(|m| m.rounds == 0)
    }

    /// Hours from the first beat heard to its start.
    pub fn start_h(&self) -> f64 {
        self.start_s.map_or(f64::from(self.hour), |s| s / 3600.0)
    }

    /// A round's row in words: "2.1–4.2 h", "6.4–7.8 h · part round". None
    /// for an hour.
    pub fn round_label(&self) -> Option<String> {
        self.start_s?;
        let span = span_words(self.start_h(), self.start_h() + self.span_s / 3600.0);
        Some(span + if self.part_round() { PART_ROUND } else { "" })
    }

    /// Why a mean of several positions has no figure, in words; none where
    /// it has one, or for any other hour.
    pub fn no_mean_words(&self) -> Option<String> {
        let m = self.mean_of.filter(|_| self.no_figure())?;
        let mean = mean_words(m.positions);
        Some(match m.rounds {
            0 if self.start_s.is_some() => format!("Only part of a round, so no {mean}."),
            0 => "No whole round falls in this hour.".into(),
            _ => format!("A position couldn't be read, so no {mean}."),
        })
    }
}

impl super::Results {
    /// Its kept hours as they are read now (#4637). Those of a run shown by
    /// round but cut by the hour count as not read, since their `read_s`
    /// can't give a round's. An hour with no figure had no whole round.
    pub(super) fn follow_rounds(&mut self) {
        let Some((c, positions)) = self.cycle.as_ref().and_then(|c| Some((c, c.several()?))) else {
            return;
        };
        if c.by_round() && self.hours.iter().any(|h| h.start_s.is_none()) {
            self.hours_read = None;
        }
        for h in (self.hours.iter_mut()).filter(|h| h.no_figure()) {
            h.mean_of.get_or_insert(MeanOf {
                positions,
                rounds: 0,
            });
        }
    }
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
    /// Whether each is a row of its own ([`by_round`]).
    pub(super) by_round: bool,
    pub(super) each_s: f64,
    pub(super) visits: &'a [Visit],
    pub(super) pauses: &'a [Pause],
    /// [`Cycled::hidden`].
    pub(super) hidden: &'a [Pause],
    /// [`Cycled::lost_s`].
    pub(super) lost_s: Option<(f64, f64)>,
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
            by_round: self.by_round(),
            each_s: self.each_s,
            visits: &self.visits,
            pauses,
            hidden: &self.hidden,
            lost_s: self.lost_s,
        })
    }

    /// Whether the run is shown by round, not by hour ([`by_round`]).
    pub fn by_round(&self) -> bool {
        by_round(&self.positions, self.settle_s, self.each_s)
    }

    /// What its hours are, in words; none for a cycle of one position.
    pub fn hours_words(&self) -> Option<String> {
        Some(hours_words(self.several()?, self.by_round()))
    }
}

impl Cycle {
    /// The run's rounds so far, `pauses` those heard: what its hours are
    /// read over. None for a cycle of one position.
    pub fn rounds<'a>(&'a self, pauses: &'a [Pause]) -> Option<Rounds<'a>> {
        let (positions, settle_s, each_s) = self.settings();
        // By their common codes, as the kept run lists them.
        let codes: Vec<_> = positions.iter().map(|p| p.common()).collect();
        Some(Rounds {
            positions: self.several()?,
            by_round: by_round(&codes, settle_s, each_s),
            each_s,
            visits: self.visits(),
            pauses,
            hidden: &[],
            lost_s: self.lost_s(),
        })
    }

    /// [`Cycled::hours_words`] of the run so far.
    pub fn hours_words(&self) -> Option<String> {
        let r = self.rounds(&[])?;
        Some(hours_words(r.positions, r.by_round))
    }
}

/// A run's row where it is shown by round, true seconds since its first
/// beat, and its round; none for a part round.
struct Row {
    from_s: f64,
    to_s: f64,
    round: Option<Vec<Span>>,
}

impl Rounds<'_> {
    /// The rounds closed so far, each its whole visits in order.
    fn closed(&self) -> Vec<Vec<Span>> {
        let (mut out, mut open) = (Vec::new(), Vec::<Span>::new());
        let silences = [self.pauses, self.hidden].concat();
        // Only closed visits are read, so no end is needed.
        for s in until::spans(self.visits, self.positions, self.each_s, &silences, 0.0) {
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

    /// The rows of a run shown by round, its first and last beats at `run`:
    /// each round, and between and after them the time in none, but for a
    /// turn or a Settle at the run's end.
    fn rows(&self, cuts: &Cuts, run: (f64, f64)) -> Vec<Row> {
        let t0 = cuts.true_time(run.0);
        let since = |s: f64| cuts.true_time(s) - t0;
        let end = since(run.1);
        let mut out: Vec<Row> = Vec::new();
        // Up to where the rows so far reach, and the same in the sound.
        let (mut at, mut read_to) = (0.0, run.0);
        // A microsecond's slack, as [`grid`]'s.
        let part = |from_s: f64, to_s: f64| {
            (to_s - from_s > 1e-6).then_some(Row {
                from_s,
                to_s,
                round: None,
            })
        };
        for round in self.closed() {
            let (Some(first), Some(last)) = (round.first(), round.last()) else {
                continue;
            };
            let before = self.visits.iter().rfind(|v| v.from_s < first.visit_s);
            let before = before.and_then(|v| v.to_s).map_or(0.0, since);
            let from_s = before.clamp(at, end);
            let to_s = since(last.to_s).clamp(from_s, end);
            read_to = last.to_s;
            out.extend(part(at, from_s));
            at = to_s;
            out.push(Row {
                from_s,
                to_s,
                round: Some(round),
            });
        }
        // What is left, but for its turns and their Settles.
        let mut turning = settlings(self.visits);
        turning.extend(self.lost_s);
        for (a, b) in turning {
            if a <= read_to {
                read_to = read_to.max(b);
            }
        }
        out.extend(part(at, end).filter(|_| read_to < run.1));
        out
    }

    /// How many of the run's hours no later round can add to: those that
    /// end by the middle of the latest round closed, or by round the rows
    /// before that round's, whose last visit may still borrow its ± from the
    /// sound after it. A running chart measures the rest again. The run's
    /// first beat is at `first_s`.
    pub fn settled(&self, sound: &Sound, first_s: f64) -> u32 {
        let cuts = Cuts::new(sound.clock, sound.breaks, sound.masked);
        let closed = self.closed();
        let Some(last) = closed.last() else {
            return 0;
        };
        if self.by_round {
            let to_s = last.last().map_or(first_s, |s| s.to_s);
            return self.rows(&cuts, (first_s, to_s)).len() as u32 - 1;
        }
        hour_of(&cuts, first_s, last).unwrap_or(0)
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

/// The run's hours from hour `from` on, on [`super::hours_from`]'s grid, or
/// its rows from row `from` on where it is shown by round.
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
    let mean = |read: &[Vec<Read>], start_s: Option<f64>, hour: u32, span_s: f64| Hour {
        start_s,
        mean_of: Some(MeanOf {
            positions: rounds.positions,
            rounds: read.len(),
        }),
        ..hour_from(read, hour, span_s, sound.log.bph)
    };
    if rounds.by_round {
        let rows = rounds.rows(&cuts, (first_s, last_s));
        let rows = rows.get(from as usize..).unwrap_or_default();
        let hours = on_every_core(rows, |row| {
            let read = row.round.iter();
            let read: Vec<_> = read
                .map(|r| round_read(sound, &masked, &stops, r))
                .collect();
            let span_s = row.to_s - row.from_s;
            let hour = (row.from_s / 3600.0).floor() as u32;
            mean(&read, Some(row.from_s), hour, span_s)
        });
        return with_temperature(hours, sound, &cuts, (first_s, last_s));
    }
    let closed = rounds.closed();
    let grid = grid(&cuts, first_s, last_s, from);
    let hours = on_every_core(&grid, |&(hour, ta, tb)| {
        let read: Vec<Vec<Read>> = closed
            .iter()
            .filter(|r| hour_of(&cuts, first_s, r) == Some(hour))
            .map(|r| round_read(sound, &masked, &stops, r))
            .collect();
        mean(&read, None, hour, tb - ta)
    });
    with_temperature(hours, sound, &cuts, (first_s, last_s))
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
    let lo = round.first().map_or(0.0, |s| s.from_s) - BORROW_LOOK_S;
    let hi = round.last().map_or(0.0, |s| s.to_s) + BORROW_LOOK_S;
    let near = |spans: &[(f64, f64)]| -> Vec<(f64, f64)> {
        let inside = spans.iter().filter(|(a, b)| *b > lo && *a < hi);
        inside.copied().collect()
    };
    let (log, stops) = (part_of(sound.log, lo, hi), near(stops));
    let (masked, lost) = (near(masked), near(sound.lost));
    round
        .iter()
        .map(|s| {
            let span = (s.from_s, s.to_s);
            let take = (&log, sound.clock, sound.breaks);
            let m = session::measure_hour(take, (&masked, &lost), span, &stops);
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
        start_s: None,
        span_s,
        mean_of: None,
        rate_s_per_day,
        amplitude_deg,
        beat_error_ms,
        beat_error_source: source,
        rate_se,
        amplitude_se,
        beat_error_se,
        temperature_c: None,
        caveats,
        // A round reaches past the hour that holds its middle.
        read_s: read_s.min(span_s),
        bph: Some(bph),
    }
}

#[cfg(test)]
#[path = "rounds_tests.rs"]
mod tests;
