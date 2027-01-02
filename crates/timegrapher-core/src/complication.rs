//! The complication test: a watch read with a complication off, on, then
//! off again, all in one position, and how much the complication moves
//! its amplitude, rate and beat error (#1576, Hugh's spec, Peter's calls
//! of 13 Nov 2026).
//!
//! Watchmakers read the amplitude with the complication (most often a
//! chronograph) off, then on, and compare. The second Off cancels a
//! steady run-down: a drift that is straight over the run drops out.
//!
//! **On less Off** = On − Off(t_on): the On stretch less the two Offs
//! joined in a straight line, read at the On stretch's middle. With the
//! stretches evenly spaced, as the guided test spaces them, that is
//! On − (Off₁ + Off₂)/2. With the Off weights w₁ = (t₂ − t_on)/(t₂ − t₁) and
//! w₂ = 1 − w₁, and the three stretches measured apart, the errors add in
//! quadrature: ± = √(SE_on² + w₁²·SE_off1² + w₂²·SE_off2²), which is
//! √(SE_on² + (SE_off1² + SE_off2²)/4) when evenly spaced. The joined
//! line is the one the plots draw, so the gap they show is the table's
//! figure even when the watchmaker waited before pressing Start. The
//! middles are on true time, and of the sound each figure is read from, so
//! a break between the stretches or in one counts, and a mask on one side
//! of a stretch moves its middle ([`crate::session::ReadAt`], #4391,
//! #4408).
//!
//! The beat error is from one source in all three stretches, the unlock's
//! or the drop's, never one less the other ([`figures_of`], #4392).
//!
//! The line only interpolates: an On stretch outside the Offs gives no
//! figure. Each stretch is read after its settling and none overlaps
//! another, so the three ±s are independent (Norm, 13 Nov 2026).
//!
//! A difference is named (lower, slower, larger) only when it stands clear
//! of zero by [`CLEAR_SE`] of its ±, the guide's 2 SE, and doesn't round to
//! 0; otherwise it reads as no clear change, with the figure and ± still given. The difference is
//! written at its inputs' place ([`base_digits`](crate::figure_text::base_digits)): a derived value keeps
//! the significant figures of its inputs (Peter, 13 Nov 2026).

use crate::confidence::{clear_of_zero, CLEAR_SE};
use crate::figure_text::figure_with_pm;
use crate::poise::Term;
use crate::session::{BeatErrorSource, Manifest, Measurement, Position};
use crate::steadiness::{unit_after, SeriesKind};
use serde::{Deserialize, Serialize};

/// One stretch of the test: the complication off or on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stretch {
    Off,
    On,
}

impl Stretch {
    /// Its name on the table, the buttons and the strip.
    pub fn name(self) -> &'static str {
        match self {
            Stretch::Off => "Off",
            Stretch::On => "On",
        }
    }

    /// Its name in a take's session file, a stretch's `complication`
    /// value: "off" or "on" (#1620).
    pub fn saved_name(self) -> &'static str {
        match self {
            Stretch::Off => "off",
            Stretch::On => "on",
        }
    }

    /// The stretch a session file's or a reading's `complication` value
    /// names ([`Stretch::saved_name`]); none for any other text or none.
    pub fn from_saved(name: Option<&str>) -> Option<Self> {
        [Stretch::Off, Stretch::On]
            .into_iter()
            .find(|s| Some(s.saved_name()) == name)
    }
}

/// A reading's `position`, in a surface's words, with the stretch of a
/// Complication Test it is of: "Dial Up (DU), On" (#3945).
pub fn named(position: String, of: Option<Stretch>) -> String {
    match of {
        Some(s) => format!("{position}, {}", s.name()),
        None => position,
    }
}

/// The test's order: Off, On, Off (Peter, 13 Nov 2026).
pub const ORDER: [Stretch; 3] = [Stretch::Off, Stretch::On, Stretch::Off];

/// A saved take's Complication Test, from its session file `m`: the
/// position and the start and end (s) of the stretches it lists with a
/// `complication` value, when they are [`ORDER`]'s, in that order, all at
/// one position and each with its start and end (#1620), all of one
/// `file` and none starting before the one before it ends: in files each
/// timed from 0, the middles [`change`] weighs the Offs by would say
/// nothing (Norm 263 on #3945). None for any other take, so a take is
/// never read as a test it was not.
fn saved_stretches(m: &Manifest) -> Option<(Position, Vec<(f64, f64)>)> {
    measured_stretches(m).filter(|(_, spans)| spans.len() == ORDER.len())
}

/// [`saved_stretches`], those of a test stopped early too: [`ORDER`]'s
/// first one or two (#4181), or those whose sound is known
/// ([`Manifest::sound_gone`]).
pub fn measured_stretches(m: &Manifest) -> Option<(Position, Vec<(f64, f64)>)> {
    let entries: Vec<_> = m
        .recordings
        .iter()
        .filter(|e| e.complication.is_some() && !m.sound_gone(e))
        .collect();
    let named = entries.iter().map(|e| e.complication.as_deref());
    let order = ORDER.iter().take(entries.len());
    if !named.eq(order.map(|s| Some(s.saved_name()))) {
        return None;
    }
    let code = entries.first()?.position.as_deref()?;
    if entries.iter().any(|e| e.position.as_deref() != Some(code)) {
        return None;
    }
    let spans = entries
        .iter()
        .map(|e| Some((e.start_s?, e.end_s?)))
        .collect::<Option<Vec<_>>>()?;
    let one_file = entries.iter().all(|e| e.file == entries[0].file);
    if !one_file || spans.windows(2).any(|w| w[0].1 > w[1].0) {
        return None;
    }
    Some((Position::parse(code)?, spans))
}

/// A take's Complication Test as its session file lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Saved {
    /// All of [`ORDER`]'s stretches ([`saved_stretches`]): it has results.
    Whole,
    /// Not all of them as [`saved_stretches`] asks, most often the test
    /// stopped early: it has no On less Off, and its Off and On are never one
    /// reading (#3652).
    Part,
}

/// The Complication Test the take with the session file `m` was made by:
/// one whose entries have a `complication` value. None for any other take.
pub fn saved(m: &Manifest) -> Option<Saved> {
    let marked = m.recordings.iter().any(|e| e.complication.is_some());
    marked.then(|| match saved_stretches(m) {
        Some(_) => Saved::Whole,
        None => Saved::Part,
    })
}

/// The table's last row: the On stretch less the two Offs joined at its
/// middle ([`difference`]).
pub const DIFFERENCE_NAME: &str = "On less Off";

/// A figure and its standard error, as one stretch gives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figure {
    pub value: f64,
    pub se: Option<f64>,
    /// Why `se` is none, where known (#1908).
    pub no_pm: Option<crate::confidence::NoPm>,
}

/// One stretch's three figures, each as the guided tests' tables read it:
/// amplitude in degrees, rate in s/d, and the beat error's size in ms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figures {
    pub amplitude: Option<Figure>,
    pub rate: Option<Figure>,
    pub beat_error: Option<Figure>,
    /// What `beat_error` is read from.
    pub beat_error_source: Option<BeatErrorSource>,
}

/// The [`Figures`] of a run's `stretches`, so far or all three, in order,
/// their beat errors from one source: the unlock's where every stretch
/// with a beat error has it, else the drop's for all (Norm 262 on #4392).
/// A co-axial's is never the drop's, so a stretch without the unlock's has
/// none.
pub fn figures_of<'a>(stretches: impl IntoIterator<Item = &'a Measurement>) -> Vec<Figures> {
    let stretches: Vec<&Measurement> = stretches.into_iter().collect();
    let drop = Some(BeatErrorSource::Drop);
    let from_drop = stretches.iter().any(|m| m.beat_error_source == drop);
    (stretches.into_iter())
        .map(|m| match from_drop {
            // No ±: the measurement's is the unlock's.
            true => Figures {
                beat_error: m.beat_error_ms.map(|v| Figure {
                    value: v.abs(),
                    se: None,
                    no_pm: None,
                }),
                beat_error_source: m.beat_error_ms.and(drop),
                ..figures(m)
            },
            false => figures(m),
        })
        .collect()
}

/// A stretch's [`Figures`] from its measurement alone, with the ±s core
/// gives them.
fn figures(m: &Measurement) -> Figures {
    let c = m.confidence;
    let with = |value: Option<f64>, r: Option<crate::confidence::Reading>| {
        value.map(|value| Figure {
            value,
            se: r.and_then(|r| r.se),
            no_pm: r.and_then(|r| r.no_pm),
        })
    };
    Figures {
        amplitude: with(m.amplitude_deg, c.map(|c| c.amplitude)),
        rate: with(m.rate_s_per_day, c.map(|c| c.rate)),
        beat_error: with(m.beat_error(), c.map(|c| c.beat_error)),
        beat_error_source: m.beat_error_source,
    }
}

/// The weight of the first Off at the On stretch's middle `t_on`, between
/// the Offs' middles `t1` and `t2`: 1 at `t1`, 0 at `t2`, one half midway.
/// One half when the Offs' middles are the same.
fn first_weight(t1: f64, t2: f64, t_on: f64) -> f64 {
    let span = t2 - t1;
    if span.abs() < f64::EPSILON {
        return 0.5;
    }
    (t2 - t_on) / span
}

/// Where the On stretch would sit with the complication off: the Offs,
/// each at its middle, `t1` and `t2`, joined in a straight line and read
/// at the On stretch's middle `t_on`, with its ±. Evenly spaced, the
/// Offs' mean. None when `t_on` isn't between the Offs: the line is never
/// carried past them.
pub fn off_at(off1: Figure, t1: f64, off2: Figure, t2: f64, t_on: f64) -> Option<Term> {
    if !(t1 <= t_on && t_on <= t2) {
        return None;
    }
    let w1 = first_weight(t1, t2, t_on);
    let w2 = 1.0 - w1;
    let value = w1 * off1.value + w2 * off2.value;
    let se = match (off1.se, off2.se) {
        (Some(s1), Some(s2)) => Some((w1 * w1 * s1 * s1 + w2 * w2 * s2 * s2).sqrt()),
        _ => None,
    };
    Some(Term {
        value,
        se,
        no_pm: why_no_pm(se, [off1.no_pm, off2.no_pm]),
    })
}

/// On less Off for one figure, from the three stretches in order, each
/// with its middle in seconds: On less the Offs joined at its middle
/// ([`off_at`]), with the ±s in quadrature. The ± is none when any stretch
/// lacks one; the difference is none when any stretch lacks the figure.
pub fn difference(stretches: [(Option<Figure>, f64); 3]) -> Option<Term> {
    let [(a, t1), (b, t_on), (c, t2)] = stretches;
    let (a, b, c) = (a?, b?, c?);
    let off = off_at(a, t1, c, t2, t_on)?;
    let se = match (off.se, b.se) {
        (Some(o), Some(s)) => Some((o * o + s * s).sqrt()),
        _ => None,
    };
    Some(Term {
        value: b.value - off.value,
        se,
        no_pm: why_no_pm(se, [off.no_pm, b.no_pm]),
    })
}

/// Why a difference has no ±, from its parts': none while it has one,
/// [`NoPm::Repeats`] where any part's readings repeat (more readings
/// won't give that part a ±), else the first part's reason (#1908).
///
/// [`NoPm::Repeats`]: crate::confidence::NoPm::Repeats
fn why_no_pm(
    se: Option<f64>,
    parts: [Option<crate::confidence::NoPm>; 2],
) -> Option<crate::confidence::NoPm> {
    use crate::confidence::NoPm;
    if se.is_some() {
        return None;
    }
    let repeats = parts.contains(&Some(NoPm::Repeats));
    repeats
        .then_some(NoPm::Repeats)
        .or(parts.into_iter().flatten().next())
}

/// What a run found for one figure: where On would sit with the
/// complication off (the Offs joined at its middle, [`off_at`]), and On
/// less that ([`difference`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    pub off: Term,
    pub on_less_off: Term,
}

/// A stretch's middle in the take's sound, seconds: where a plot puts it.
pub fn middle(m: &Measurement) -> f64 {
    (m.start_s + m.end_s) / 2.0
}

/// What the run's three stretches, `stretches` in order Off, On, Off,
/// found for `q`. None until all three are in, or when one lacks the
/// figure or On isn't between the Offs.
pub fn change(q: SeriesKind, stretches: &[Measurement]) -> Option<Change> {
    let [a, b, c] = stretches else {
        return None;
    };
    debug_assert!(
        a.start_s <= a.end_s
            && a.end_s <= b.start_s
            && b.start_s <= b.end_s
            && b.end_s <= c.start_s
            && c.start_s <= c.end_s,
        "the stretches are in order and none overlaps another (Norm)"
    );
    let figs = figures_of(stretches);
    let [off1, on, off2] = [0, 1, 2].map(|i| figure(q, &figs[i]));
    let drop = figs[1].beat_error_source == Some(BeatErrorSource::Drop);
    let [t1, t_on, t2] = [a, b, c].map(|m| match q {
        SeriesKind::Amplitude => m.read_at.amplitude_s,
        SeriesKind::BeatError if !drop => m.read_at.unlock_s,
        _ => m.read_at.fit_s,
    });
    let off = off_at(off1?, t1, off2?, t2, t_on)?;
    let on_less_off = difference([(off1, t1), (on, t_on), (off2, t2)])?;
    Some(Change { off, on_less_off })
}

/// The three figures, in the order the table and the plots give them:
/// amplitude first, as the drop in it is what a complication test is
/// most often for (Peter, 13 Nov 2026). Each one's name, unit, place and
/// sign are [`SeriesKind`]'s.
pub const SHOWN: [SeriesKind; 3] = [
    SeriesKind::Amplitude,
    SeriesKind::Rate,
    SeriesKind::BeatError,
];

/// This figure of a stretch's [`Figures`].
pub fn figure(q: SeriesKind, f: &Figures) -> Option<Figure> {
    match q {
        SeriesKind::Amplitude => f.amplitude,
        SeriesKind::Rate => f.rate,
        SeriesKind::BeatError => f.beat_error,
    }
}

/// The figure's unit as it follows a number: "°" close up, " s/d" and
/// " ms" spaced ([`unit_after`]).
pub fn unit_text(q: SeriesKind) -> String {
    let (gap, u) = unit_after(q.unit());
    format!("{gap}{u}")
}

/// The figure's unit as a table's heading writes it: "°", "s/d", "ms".
pub fn unit_head(q: SeriesKind) -> &'static str {
    unit_after(q.unit()).1
}

/// A stretch's figure with its ± and unit, as a point's hover gives it:
/// "280 ± 1°", "+4.0 ± 0.3 s/d" (the rate signed).
pub fn figure_text(q: SeriesKind, f: Figure) -> String {
    let text = figure_with_pm(f.value, f.se, q.digits(), q == SeriesKind::Rate);
    format!("{text}{}", unit_text(q))
}

/// The words for a difference below and above zero.
fn ways(q: SeriesKind) -> (&'static str, &'static str) {
    match q {
        SeriesKind::Amplitude => ("lower", "higher"),
        SeriesKind::Rate => ("slower", "faster"),
        SeriesKind::BeatError => ("smaller", "larger"),
    }
}

/// On less Off as the table writes it: signed, at the figure's place, with
/// its ± rounded up: "-5 ± 1" (a surface sets the true minus).
pub fn difference_text(q: SeriesKind, d: Term) -> String {
    figure_with_pm(d.value, d.se, q.digits(), true)
}

/// Whether a difference stands clear of zero by [`CLEAR_SE`] of its ±.
pub fn differs(d: Term) -> bool {
    clear_of_zero(d.value, d.se)
}

/// A plot's finding in words, after its name: "5 ± 1° lower with the
/// complication on" when the difference stands clear of zero, else "no
/// clear change, +0.01 ± 0.02 ms" (Norm: "no change" would overclaim).
/// One that rounds to zero is no clear change either, however sure: there
/// is no direction to see in "0 ± 1°" (Norm on #4436).
/// With no ± to weigh it by, the figure and why there is no verdict:
/// "-10.0 s/d, no ± yet (too few readings)", or where the readings
/// repeat exactly, "-10.0 s/d, no ± (readings repeat exactly)" (Hugh,
/// #1908).
pub fn finding_text(q: SeriesKind, d: Term) -> String {
    let unit = unit_text(q);
    if d.se.is_none() {
        let why = match d.no_pm {
            Some(crate::confidence::NoPm::Repeats) => crate::confidence::NoPm::REPEATS_SHORT,
            _ => NO_PM_YET,
        };
        return format!("{}{unit}, {why}", difference_text(q, d));
    }
    let reads_zero = crate::figure_text::significant_figures(d.value, q.digits()) == 0;
    if !differs(d) || reads_zero {
        return format!("no clear change, {}{unit}", difference_text(q, d));
    }
    let (less, more) = ways(q);
    let way = if d.value < 0.0 { less } else { more };
    let size = figure_with_pm(d.value.abs(), d.se, q.digits(), false);
    format!("{size}{unit} {way} with the complication on")
}

/// [`DIFFERENCE_NAME`] for one figure, as `session` gives it: the
/// difference, its ± as a standard error where it has one, and
/// [`finding_text`].
#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub value: f64,
    pub se: Option<f64>,
    pub text: String,
}

/// [`DIFFERENCE_NAME`] for each figure of [`SHOWN`]; null where a stretch
/// lacks the figure.
#[derive(Debug, Clone, Serialize)]
pub struct OnLessOff {
    pub amplitude_deg: Option<Found>,
    pub rate_s_per_day: Option<Found>,
    pub beat_error_ms: Option<Found>,
    /// What all three stretches' beat errors are from here
    /// ([`figures_of`]); null where one has none.
    pub beat_error_source: Option<BeatErrorSource>,
}

/// What `session` gives of a Complication Test's take, in place of any
/// average (#3945).
#[derive(Debug, Clone, Serialize)]
pub struct TakeResults {
    /// What the session file lists of the test.
    pub test: Saved,
    /// Null for a test in part, or with a stretch left out of the readings.
    pub on_less_off: Option<OnLessOff>,
}

impl TakeResults {
    /// From the take's `readings`, those of the test naming their stretch.
    pub(crate) fn of(test: Saved, readings: &[crate::session::Reading]) -> Self {
        let stretches: Vec<Measurement> = readings
            .iter()
            .filter(|r| r.complication.is_some())
            .map(|r| r.measurement.clone())
            .collect();
        let found = |q| {
            let d = change(q, &stretches)?.on_less_off;
            Some(Found {
                value: d.value,
                se: d.se,
                text: finding_text(q, d),
            })
        };
        // All three or none (Norm).
        let whole = test == Saved::Whole && stretches.len() == ORDER.len();
        let beat_error_ms = found(SeriesKind::BeatError);
        let source = || figures_of(&stretches).first()?.beat_error_source;
        TakeResults {
            test,
            on_less_off: whole.then(|| OnLessOff {
                amplitude_deg: found(SeriesKind::Amplitude),
                rate_s_per_day: found(SeriesKind::Rate),
                beat_error_source: beat_error_ms.as_ref().and_then(|_| source()),
                beat_error_ms,
            }),
        }
    }

    /// The results in words, or why there are none.
    pub fn finding(&self) -> String {
        let said = match (&self.on_less_off, self.test) {
            (Some(d), _) => {
                let of = |name: &str, f: &Option<Found>| match f {
                    Some(f) => format!("{name} {}", f.text),
                    None => format!("{name} not read in every stretch"),
                };
                // A reading's own line may give the unlock's.
                let beat_error = match d.beat_error_source {
                    Some(BeatErrorSource::Drop) => "beat error from the drop",
                    _ => "beat error",
                };
                format!(
                    ", {DIFFERENCE_NAME}: {}; {}; {}.",
                    of("amplitude", &d.amplitude_deg),
                    of("rate", &d.rate_s_per_day),
                    of(beat_error, &d.beat_error_ms)
                )
            }
            (None, Saved::Whole) => {
                format!(": no {DIFFERENCE_NAME}, as a stretch was left out.")
            }
            (None, Saved::Part) => format!(
                ": no {DIFFERENCE_NAME}, which needs the complication off, on, then off \
                 again in one position of one recording."
            ),
        };
        format!("Complication Test{said}")
    }

    /// [`Self::finding`], and that nothing is averaged: what every surface
    /// says before the readings.
    pub fn note(&self) -> String {
        let finding = self.finding();
        format!("{finding} No average is given over a Complication Test's readings.")
    }
}

/// Why a difference with no ± gets no verdict, in Hugh's words: a ± needs
/// [`crate::confidence::MIN_NOISE_VALUES`] values near the stretch, which
/// a short take (the rate's, under about five minutes) doesn't yet hold.
pub const NO_PM_YET: &str = "no ± yet (too few readings)";

/// The method behind the findings, for the pane's Info: a one-line
/// answer, then the ±, then when a change is named, as short paragraphs
/// split by blank lines (Hugh).
pub fn method_note() -> String {
    format!(
        "{DIFFERENCE_NAME} is the On stretch less the mean of the Offs either side.\n\n\
         Strictly, the Offs are joined in a straight line and read at the On stretch's \
         middle; with the stretches evenly spaced, that is their mean. A steady run-down \
         drops out. A pause counts as time passed, so the line drawn may bend at On.\n\n\
         Its ± adds the stretches' own ±s as independent errors: \
         √(SE On² + (SE Off₁² + SE Off₂²)/4) when evenly spaced.\n\n\
         A change is named only when it is more than {CLEAR_SE:.0} times its ± from zero \
         and doesn't round to 0; otherwise it reads as no clear change. With no ± yet, the figure is given without \
         a verdict."
    )
}

#[cfg(test)]
mod tests {
    /// A session file listing stretches `(complication, position, start,
    /// end)`.
    fn manifest(entries: &[(&str, &str, Option<f64>, Option<f64>)]) -> Manifest {
        Manifest {
            recordings: entries
                .iter()
                .map(|&(c, p, start_s, end_s)| crate::session::RecordingEntry {
                    complication: Some(c.into()),
                    position: Some(p.into()),
                    start_s,
                    end_s,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_saved_test_is_read_back_off_on_off_at_its_position() {
        let m = manifest(&[
            ("off", "DU", Some(10.0), Some(70.0)),
            ("on", "DU", Some(80.0), Some(140.0)),
            ("off", "DU", Some(150.0), Some(210.0)),
        ]);
        let (p, spans) = saved_stretches(&m).expect("a test");
        assert_eq!(p, Position::CH);
        assert_eq!(spans, vec![(10.0, 70.0), (80.0, 140.0), (150.0, 210.0)]);
    }

    #[test]
    fn a_saved_take_is_not_read_as_a_test_it_was_not() {
        let some = |e: f64| Some(e);
        for (why, entries) in [
            (
                "wrong order",
                vec![
                    ("on", "DU", some(10.0), some(70.0)),
                    ("off", "DU", some(80.0), some(140.0)),
                    ("off", "DU", some(150.0), some(210.0)),
                ],
            ),
            (
                "two positions",
                vec![
                    ("off", "DU", some(10.0), some(70.0)),
                    ("on", "DD", some(80.0), some(140.0)),
                    ("off", "DU", some(150.0), some(210.0)),
                ],
            ),
            (
                "a missing end",
                vec![
                    ("off", "DU", some(10.0), some(70.0)),
                    ("on", "DU", some(80.0), None),
                    ("off", "DU", some(150.0), some(210.0)),
                ],
            ),
            (
                "only two stretches",
                vec![
                    ("off", "DU", some(10.0), some(70.0)),
                    ("on", "DU", some(80.0), some(140.0)),
                ],
            ),
        ] {
            assert_eq!(saved_stretches(&manifest(&entries)), None, "{why}");
        }
        assert_eq!(saved_stretches(&Manifest::default()), None, "no test");
    }

    /// A test stopped early keeps the stretches it measured (#4181), under
    /// every other rule a whole one's are.
    #[test]
    fn a_test_stopped_early_keeps_what_it_measured() {
        let all = [
            ("off", "DU", Some(10.0), Some(70.0)),
            ("on", "DU", Some(80.0), Some(140.0)),
            ("off", "DU", Some(150.0), Some(210.0)),
        ];
        let spans = [(10.0, 70.0), (80.0, 140.0), (150.0, 210.0)];
        for n in 1..=3 {
            let m = manifest(&all[..n]);
            let some = Some((Position::CH, spans[..n].to_vec()));
            assert_eq!(measured_stretches(&m), some, "{n}");
            assert_eq!(saved_stretches(&m).is_some(), n == 3, "{n}");
        }
        let four = [&all[..], &[("on", "DU", Some(220.0), Some(280.0))]].concat();
        let overlap = [all[0], ("on", "DU", Some(60.0), Some(140.0))];
        for other in [&[][..], &all[1..], &four, &overlap] {
            assert_eq!(measured_stretches(&manifest(other)), None, "{other:?}");
        }
    }

    /// Stretches in files each timed from 0, or that overlap, have no
    /// middles to weigh the Offs by: a test in part, never one with
    /// results (Norm 263 on #3945).
    #[test]
    fn stretches_not_one_after_another_in_one_file_are_a_test_in_part() {
        let at = |spans: [(f64, f64); 3]| {
            let [a, b, c] = spans.map(|(s, e)| (Some(s), Some(e)));
            manifest(&[
                ("off", "DU", a.0, a.1),
                ("on", "DU", b.0, b.1),
                ("off", "DU", c.0, c.1),
            ])
        };
        let touching = at([(0.0, 60.0), (60.0, 120.0), (120.0, 180.0)]);
        assert_eq!(saved(&touching), Some(Saved::Whole));
        let overlap = at([(0.0, 61.0), (60.0, 120.0), (120.0, 180.0)]);
        assert_eq!(saved(&overlap), Some(Saved::Part));
        let mut files = touching;
        files.recordings[1].file = "on.wav".into();
        assert_eq!(saved(&files), Some(Saved::Part));
    }

    use super::*;

    fn f(value: f64, se: f64) -> Option<Figure> {
        Some(Figure {
            value,
            se: Some(se),
            no_pm: None,
        })
    }

    /// Hugh's mock's amplitudes, 268, 262 and 265 with 1° each: −4.5, with
    /// ± √(1 + 2/4) ≈ 1.22.
    #[test]
    fn on_less_off_is_on_less_the_offs_mean_with_the_errors_in_quadrature() {
        let d = difference([
            (f(268.0, 1.0), 1.0),
            (f(262.0, 1.0), 2.0),
            (f(265.0, 1.0), 3.0),
        ])
        .unwrap();
        assert!((d.value + 4.5).abs() < 1e-12);
        assert!((d.se.unwrap() - 1.5f64.sqrt()).abs() < 1e-12);
        // A steady drift drops out: 300 and 280 either side of 290.
        let d = difference([
            (f(300.0, 0.5), 1.0),
            (f(290.0, 0.5), 2.0),
            (f(280.0, 0.5), 3.0),
        ])
        .unwrap();
        assert!(d.value.abs() < 1e-12);
    }

    /// The watchmaker waited before the second Off: a steady drift still
    /// drops out, as the plot's joined line shows it, and the nearer Off
    /// weighs more in the ±.
    #[test]
    fn uneven_stretches_join_the_offs_at_the_on_stretchs_middle() {
        // 1 s/d an hour of drift; On at 1 h, the Offs at 0 h and 4 h.
        let d = difference([
            (f(10.0, 0.2), 0.0),
            (f(9.0, 0.2), 3600.0),
            (f(6.0, 0.2), 4.0 * 3600.0),
        ])
        .unwrap();
        assert!(d.value.abs() < 1e-12, "{d:?}");
        let (w1, w2) = (0.75, 0.25);
        let se = (0.04 + w1 * w1 * 0.04 + w2 * w2 * 0.04_f64).sqrt();
        assert!((d.se.unwrap() - se).abs() < 1e-12);
    }

    /// The line is never carried past the Offs (Norm).
    #[test]
    fn an_on_stretch_outside_the_offs_gives_no_figure() {
        let (a, b) = (f(268.0, 1.0).unwrap(), f(264.0, 1.0).unwrap());
        assert_eq!(off_at(a, 0.0, b, 2.0, 3.0), None);
        assert_eq!(off_at(a, 1.0, b, 2.0, 0.5), None);
        assert_eq!(
            difference([(Some(a), 2.0), (f(260.0, 1.0), 1.0), (Some(b), 3.0)]),
            None
        );
    }

    #[test]
    fn a_missing_figure_gives_no_difference_and_a_missing_se_no_pm() {
        assert_eq!(
            difference([(None, 1.0), (f(1.0, 0.1), 2.0), (f(1.0, 0.1), 3.0)]),
            None
        );
        let no_se = Some(Figure {
            value: 1.0,
            se: None,
            no_pm: None,
        });
        let d = difference([(f(1.0, 0.1), 1.0), (no_se, 2.0), (f(1.0, 0.1), 3.0)]).unwrap();
        assert_eq!(d.se, None);
        assert!(!differs(d), "no ± is never named");
    }

    #[test]
    fn a_clear_difference_is_named_and_a_small_one_reads_as_no_change() {
        let amp = Term {
            value: -5.0,
            se: Some(1.0),
            no_pm: None,
        };
        assert_eq!(
            finding_text(SeriesKind::Amplitude, amp),
            "5 ± 1° lower with the complication on"
        );
        let rate = Term {
            value: -1.9,
            se: Some(0.5),
            no_pm: None,
        };
        assert_eq!(
            finding_text(SeriesKind::Rate, rate),
            "1.9 ± 0.5 s/d slower with the complication on"
        );
        let be = Term {
            value: 0.01,
            se: Some(0.02),
            no_pm: None,
        };
        assert_eq!(
            finding_text(SeriesKind::BeatError, be),
            "no clear change, +0.01 ± 0.02 ms"
        );
        let up = Term {
            value: 0.3,
            se: Some(0.1),
            no_pm: None,
        };
        assert_eq!(
            finding_text(SeriesKind::BeatError, up),
            "0.30 ± 0.10 ms larger with the complication on"
        );
        assert_eq!(difference_text(SeriesKind::Amplitude, amp), "-5 ± 1");
    }

    /// A direction is named only for a figure that doesn't read as zero
    /// (Norm on #4436).
    #[test]
    fn a_clear_difference_that_rounds_to_zero_reads_as_no_change() {
        use SeriesKind::{Amplitude, BeatError, Rate};
        for (q, value, se, text) in [
            (Amplitude, 0.32, 0.11, "no clear change, 0 ± 1°"),
            (Amplitude, -0.32, 0.11, "no clear change, 0 ± 1°"),
            (Rate, -0.04, 0.01, "no clear change, 0.0 ± 0.1 s/d"),
            (BeatError, 0.004, 0.001, "no clear change, 0.00 ± 0.01 ms"),
            (
                Amplitude,
                -1.2,
                0.3,
                "1 ± 1° lower with the complication on",
            ),
            (
                BeatError,
                0.0051,
                0.001,
                "0.01 ± 0.01 ms larger with the complication on",
            ),
        ] {
            let d = Term {
                value,
                se: Some(se),
                no_pm: None,
            };
            assert!(differs(d), "{value} ± {se} is clear of zero");
            assert_eq!(finding_text(q, d), text);
        }
    }

    /// With no ± the finding gives the figure and why there is no
    /// verdict, never "no clear change" (Hugh).
    #[test]
    fn a_difference_with_no_pm_gets_no_verdict() {
        let rate = Term {
            value: -10.0,
            se: None,
            no_pm: None,
        };
        let text = finding_text(SeriesKind::Rate, rate);
        assert_eq!(text, "-10.0 s/d, no ± yet (too few readings)");
        assert!(!text.contains("change"));
    }

    /// A difference with no ± because a stretch's readings repeat
    /// exactly says so, not "yet": waiting won't give one (Hugh, #1908).
    /// A stretch's figures carry its measurement's reason for a missing
    /// ±, and none beside a ± (#1908).
    #[test]
    fn a_stretchs_figures_carry_why_a_plus_minus_is_missing() {
        use crate::confidence::{Confidence, NoPm, Reading};
        let s = crate::scenarios::steady_red(60.0, 0.0, 7);
        let log = crate::scenarios::beat_log(&s, 7);
        let mut m = crate::session::measure(&log, None, 0.0, log.duration_s);
        assert!(m.amplitude_deg.is_some() && m.rate_s_per_day.is_some());
        let why = |no_pm| Reading { se: None, no_pm };
        m.confidence = Some(Confidence {
            rate: why(Some(NoPm::Repeats)),
            amplitude: why(Some(NoPm::TooFew)),
            beat_error: Reading {
                se: Some(0.01),
                no_pm: None,
            },
            rate_pool_values: 0,
        });
        let f = figures(&m);
        assert_eq!(f.rate.unwrap().no_pm, Some(NoPm::Repeats));
        assert_eq!(f.amplitude.unwrap().no_pm, Some(NoPm::TooFew));
        if let Some(b) = f.beat_error {
            assert_eq!((b.se, b.no_pm), (Some(0.01), None));
        }
    }

    #[test]
    fn a_difference_whose_readings_repeat_says_so() {
        use crate::confidence::NoPm;
        let part = |no_pm| {
            Some(Figure {
                value: 1.0,
                se: None,
                no_pm,
            })
        };
        let d = difference([
            (f(1.0, 0.1), 1.0),
            (part(Some(NoPm::Repeats)), 2.0),
            (f(1.0, 0.1), 3.0),
        ])
        .unwrap();
        assert_eq!(d.no_pm, Some(NoPm::Repeats));
        let rate = Term { value: -10.0, ..d };
        assert_eq!(
            finding_text(SeriesKind::Rate, rate),
            "-10.0 s/d, no ± (readings repeat exactly)"
        );
        // Too few in one Off, repeats in the On: repeats is said.
        let d = difference([
            (part(Some(NoPm::TooFew)), 1.0),
            (part(Some(NoPm::Repeats)), 2.0),
            (f(1.0, 0.1), 3.0),
        ])
        .unwrap();
        assert_eq!(d.no_pm, Some(NoPm::Repeats));
        // Too few alone keeps Hugh's first words.
        let d = difference([
            (part(Some(NoPm::TooFew)), 1.0),
            (f(1.0, 0.1), 2.0),
            (f(1.0, 0.1), 3.0),
        ])
        .unwrap();
        assert_eq!(d.no_pm, Some(NoPm::TooFew));
        assert!(finding_text(SeriesKind::Rate, d).ends_with(NO_PM_YET));
    }

    /// The Info note says when a change is named in words a reader can
    /// parse, with the number from [`CLEAR_SE`] (Norm).
    #[test]
    fn the_method_note_states_the_rule_plainly() {
        let note = method_note();
        assert!(note.contains("more than 2 times its ± from zero"), "{note}");
        assert!(note.split("\n\n").count() >= 3, "short paragraphs");
    }

    /// Exactly 2 SE is not clear: the guide's gate is strict.
    #[test]
    fn two_se_is_the_edge() {
        let at = Term {
            value: -2.0,
            se: Some(1.0),
            no_pm: None,
        };
        assert!(!differs(at));
        let past = Term {
            value: -2.01,
            se: Some(1.0),
            no_pm: None,
        };
        assert!(differs(past));
    }

    #[test]
    fn the_offs_joined_at_the_on_stretchs_middle() {
        let (a, b) = (f(268.0, 1.0).unwrap(), f(264.0, 1.0).unwrap());
        assert!((off_at(a, 0.0, b, 2.0, 1.0).unwrap().value - 266.0).abs() < 1e-12);
        assert!((off_at(a, 0.0, b, 4.0, 1.0).unwrap().value - 267.0).abs() < 1e-12);
        assert!((off_at(a, 1.0, b, 1.0, 1.0).unwrap().value - 266.0).abs() < 1e-12);
    }

    /// Three stretches of a steady watch, 60 s each, the unlock's beat
    /// error, over 1 ms from the drop's, left out of those `drop_only`.
    fn run_of(drop_only: [bool; 3], escapement: crate::escapement::Escapement) -> Vec<Measurement> {
        let s = crate::scenarios::steady_red(180.0, 0.0, 7);
        let mut log = crate::scenarios::beat_log(&s, 7);
        log.escapement = escapement;
        for w in &mut log.amplitude_windows {
            let i = (w.start_s / 60.0) as usize;
            w.beat_error_unlock_ms = match drop_only.get(i) {
                Some(false) => Some(0.4 + w.start_s % 7.0 / 1000.0),
                _ => None,
            };
        }
        for b in &mut log.beats {
            b.time += if b.index % 2 == 0 { 0.0007 } else { -0.0007 };
        }
        (0..3)
            .map(|i| f64::from(i) * 60.0)
            .map(|t| crate::session::measure(&log, None, t, t + 60.0))
            .collect()
    }

    /// `measurement` as the test's stretch `of` in `session`.
    fn reading_of(measurement: Measurement, of: Stretch) -> crate::session::Reading {
        crate::session::Reading {
            label: String::new(),
            position: Position::CH,
            wind_h: None,
            date: None,
            notes: None,
            duration_s: 60.0,
            bph: 28_800,
            bph_set: None,
            bph_set_from: None,
            measurement,
            cycles: Vec::new(),
            shape: None,
            reference: None,
            run: None,
            complication: Some(of),
            temperature: None,
        }
    }

    /// A stretch where the unlock isn't heard puts all three on the drop's
    /// beat error, so what sets the two sources apart is never read as the
    /// complication's (#4392).
    #[test]
    fn the_beat_errors_of_a_run_are_from_one_source() {
        use crate::escapement::Escapement::{CoAxial, SwissLever};
        let q = SeriesKind::BeatError;
        let sources = |m: &[Measurement]| -> Vec<_> {
            figures_of(m).iter().map(|f| f.beat_error_source).collect()
        };
        let (unlock, drop) = (Some(BeatErrorSource::Unlock), Some(BeatErrorSource::Drop));
        for drop_only in [
            [false, true, false],
            [true, false, false],
            [false, false, true],
        ] {
            let mut m = run_of(drop_only, SwissLever);
            let own: Vec<f64> = m.iter().filter_map(|m| m.beat_error()).collect();
            let apart = (own[0] - own[1]).abs().max((own[1] - own[2]).abs());
            assert!(apart > 0.5, "the sources differ: {own:?}");
            assert_eq!(sources(&m), [drop; 3], "{drop_only:?}");
            for c in m.iter_mut().filter_map(|m| m.confidence.as_mut()) {
                c.beat_error.se = Some(0.01);
            }
            for f in figures_of(&m) {
                assert_eq!(f.beat_error.unwrap().se, None, "that ± is the unlock's");
            }
            let d = change(q, &m).unwrap().on_less_off;
            assert!(d.value.abs() < 0.05, "{drop_only:?}: {d:?}");
            // Its size, whichever of Tick and Tock is late.
            m[1].beat_error_ms = m[1].beat_error_ms.map(|v| -v);
            assert_eq!(change(q, &m).unwrap().on_less_off, d);
        }
        let all = run_of([false; 3], SwissLever);
        assert_eq!(sources(&all), [unlock; 3]);
        assert!(change(q, &all).is_some());
        // A co-axial's is never the drop's: its Offs keep theirs, and there
        // is no difference.
        let m = run_of([false, true, false], CoAxial);
        assert_eq!(sources(&m), [unlock, None, unlock]);
        assert_eq!(change(q, &m), None);
        let named = [Stretch::Off, Stretch::On, Stretch::Off];
        let readings: Vec<_> = (m.into_iter().zip(named))
            .map(|(m, of)| reading_of(m, of))
            .collect();
        let found = TakeResults::of(Saved::Whole, &readings)
            .on_less_off
            .unwrap();
        assert!(found.beat_error_ms.is_none());
        assert_eq!(found.beat_error_source, None, "no difference, no source");
    }
}
