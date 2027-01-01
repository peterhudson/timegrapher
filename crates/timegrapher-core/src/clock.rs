//! Calibrating the sound card's clock against a trusted one.
//!
//! A sound card's crystal is typically off by 10–50 ppm (1–4 s/d) and
//! drifts with temperature, so a rate read against it is only as good as
//! the crystal. During a recording, a log of the audio position against
//! NTP-disciplined system time lets each beat time be mapped onto true
//! time. Each log entry is a pair: seconds of audio captured so far (from
//! the frame count) and the system clock at that moment.

use crate::breaks::{self, Break};
use crate::dsp::{median, robust_sd};
use crate::recorder::CLOCK_EARLY_S;
use crate::waited::{self, Arrivals, Waited};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::time::{SystemTime, UNIX_EPOCH};

/// What a clock `ppm` fast (negative: slow) does to a rate, s/d: the
/// rate read on it less the true rate, to first order. A fast clock's
/// second is short, so a watch read on it reads slow.
pub fn rate_error_s_per_day(ppm: f64) -> f64 {
    -ppm * 1e-6 * 86400.0
}

/// True seconds in one second of a clock `ppm` fast (negative: slow). This
/// is the definition of a clock's ppm, and the one place its sign is
/// turned into a scale (#657): one second of a clock 20 ppm fast is
/// exactly 1 − 20e-6 true seconds.
pub fn card_scale(ppm: f64) -> f64 {
    1.0 - ppm * 1e-6
}

/// The clock's error, ppm fast, from its [`card_scale`].
pub fn ppm_of_scale(scale: f64) -> f64 {
    (1.0 - scale) * 1e6
}

/// The fitted mapping from audio time to true time.
#[derive(Debug, Clone, Serialize)]
pub struct ClockFit {
    /// Entries the line is through, and entries rejected as outliers (late
    /// timestamps). A take's entries that only show breaks
    /// ([`ClockFit::of_take`]) are in neither.
    pub points: usize,
    pub rejected: usize,
    /// Span of the log, seconds.
    pub span_s: f64,
    /// How fast the sound card's clock runs, ppm: positive means it gains
    /// on true time, so uncorrected rates read too slow.
    pub ppm: f64,
    /// The same as a rate error, s/d: subtract it from an uncorrected rate.
    pub rate_error_s_per_day: f64,
    /// Standard error of `ppm` from the scatter of the entries about one
    /// straight line.
    pub ppm_sd: f64,
    /// RMS of the entries about the mapping, milliseconds.
    pub residual_ms: f64,
    /// Whether the mapping follows slow drift (local fits) rather than
    /// one straight line.
    pub tracks_drift: bool,
    /// Pauses in listening seen as steps in the log: the mapping is fitted
    /// with the gaps taken out, and [`ClockFit::map`] puts them back. Each
    /// is at the log's first entry after its step, or at the last entry
    /// before it when the two are under [`PAUSE_PAIR_S`] apart (the
    /// recorder's pair at a pause), until [`ClockFit::place_breaks`] moves
    /// it to the listed break.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<Break>,
    /// Set when the log measures the clock too loosely to correct rates
    /// by ([`ClockFit::for_rates`]): what it measured, and why that was
    /// not applied. The mapping then keeps only the log's breaks, and
    /// `ppm` and `rate_error_s_per_day` are the known correction's
    /// ([`ClockFit::or_correction`]), else 0, so rates stay as heard on
    /// the sound card's clock.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub withheld: Option<Withheld>,
    /// For a take with no clock log whose USB lines set the rate over a
    /// correction known for its input ([`ClockFit::usb_over_correction`]):
    /// that correction, ppm fast, left out of the rates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correction_set_aside_ppm: Option<f64>,
    /// The correction known for the take's input, ppm fast, which rates
    /// are on where the log is withheld ([`ClockFit::or_correction`]).
    #[serde(skip)]
    correction_ppm: Option<f64>,
    /// For each of `breaks`, the audio seconds of the log's last entry
    /// before its step: a listed break must fall at or after it to be that
    /// break.
    #[serde(skip)]
    entry_before: Vec<f64>,
    /// The log's entries as given, kept to fit again with a listed break
    /// the log's own steps miss ([`ClockFit::place_breaks`]).
    #[serde(skip)]
    entries: Vec<(f64, f64)>,
    /// The blocks that brought sound that had waited
    /// ([`ClockFit::across`]), for a fit made again.
    #[serde(skip)]
    waited: Vec<Waited>,
    /// Whether the log is a take's ([`ClockFit::of_take`]), for a fit made
    /// again.
    #[serde(skip)]
    of_take: bool,
    /// Whether the fit is for correcting rates ([`ClockFit::for_rates`]),
    /// so one made again ([`ClockFit::place_breaks`]) is held to the same
    /// rule.
    #[serde(skip)]
    judged: bool,
    /// See [`ClockFit::bound_ppm`].
    #[serde(skip)]
    bound_ppm: Option<f64>,
    /// The log's last entry before a step too small to be one of the log's
    /// breaks on its own ([`small_step`]), where one was found: a listed
    /// break there is still placed as one the log missed.
    #[serde(skip)]
    small_after: Option<f64>,
    /// Knots of the mapping: audio seconds and true seconds, both from the
    /// first entry's values.
    #[serde(skip)]
    knots: Vec<(f64, f64)>,
    #[serde(skip)]
    origin: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClockError {
    TooFewPoints(usize),
    NotIncreasing,
    /// The entries' audio times span more than [`MAX_SPAN_S`], seconds.
    TooLong(f64),
}

impl std::fmt::Display for ClockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClockError::TooFewPoints(1) => write!(f, "clock log has 1 usable entry; need 3"),
            ClockError::TooFewPoints(n) => write!(f, "clock log has {n} usable entries; need 3"),
            ClockError::NotIncreasing => write!(f, "clock log times do not increase"),
            ClockError::TooLong(s) => write!(
                f,
                "clock log audio times span {:.3e} s; a recording is at most {} days",
                s,
                MAX_SPAN_S / 86400.0
            ),
        }
    }
}

impl std::error::Error for ClockError {}

/// A clock log's measurement of the sound card left out of the rates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Withheld {
    /// What the log measured: ppm, its standard error, and the entries
    /// and span it was measured from.
    pub ppm: f64,
    pub ppm_sd: f64,
    pub points: usize,
    pub span_s: f64,
    /// `few_entries`: under [`MIN_POINTS`] entries, too few for the
    /// scatter to say how sure the line is. `unsure`: the standard error
    /// is over [`MAX_SD_PPM`], as uncertain as the error a correction
    /// would take out. `usb_lines`: the recording's USB lines measured the
    /// card, and correct the rates instead ([`ClockFit::rate_from_usb`]).
    /// `known_correction`: the sound came at the computer's pace, and too few
    /// blocks waited to rule out the correction known ([`ClockFit::bound_ppm`]).
    pub reason: &'static str,
}

/// A sound card's error, ppm fast, with its standard error `sd` where it
/// has one, as every surface writes it: signed, at the clock's place,
/// 0.1 ppm, with the ± rounded up there ([`crate::figure_text::figure_with_pm`],
/// #1470).
pub fn ppm_pm_text(ppm: f64, sd: Option<f64>) -> String {
    use crate::figure_text::{base_digits, figure_with_pm};
    figure_with_pm(ppm, sd, base_digits::CLOCK, true)
}

/// A sound card's error in words, "12.3 ppm fast" or "0.84 ppm slow":
/// its size at the clock's place ([`crate::figure_text::figure`], #1470,
/// #1271), then which way it runs; `sd` never moves the place. One that
/// rounds to zero reads "0.0 ppm", with no way, as it keeps time.
pub fn ppm_words(ppm: f64, sd: Option<f64>) -> String {
    use crate::figure_text::{base_digits, figure};
    let size = figure(ppm.abs(), sd, base_digits::CLOCK, false);
    if crate::figure_text::is_zero_text(&size) {
        format!("{size} ppm")
    } else {
        format!("{size} ppm {}", if ppm > 0.0 { "fast" } else { "slow" })
    }
}

/// A sound card's error and what it does to rates, as the long run's
/// text and HTML both say it (#1881): "sound card 12.3 ppm fast against
/// the computer's clock, so uncorrected rates read 1.1 s/d slow". `against`
/// names the reference ("the computer's clock", "true time"). The way comes
/// from [`ppm_words`] and [`rate_error_s_per_day`], so a fast card is never
/// written as slower.
pub fn card_error_words(ppm: f64, sd: Option<f64>, against: &str) -> String {
    use crate::figure_text::{base_digits, figure};
    let card = ppm_words(ppm, sd);
    let err = rate_error_s_per_day(ppm);
    let size = figure(err.abs(), None, base_digits::RATE, false);
    if crate::figure_text::is_zero_text(&size) {
        format!("sound card {card} against {against}, which leaves rates as they read")
    } else {
        let way = if err < 0.0 { "slow" } else { "fast" };
        format!("sound card {card} against {against}, so uncorrected rates read {size} s/d {way}")
    }
}

/// The standard error of the gap between two measures of one clock, each
/// with its own (`None` for one typed in, taken as exact): the root of the
/// sum of their squares, as the two are measured apart. `None` when
/// neither has one.
pub fn gap_sd(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    let ok = |s: Option<f64>| s.filter(|s| s.is_finite() && *s > 0.0);
    match (ok(a), ok(b)) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(0.0).hypot(b.unwrap_or(0.0))),
    }
}

impl Withheld {
    /// One line for a reader: what was measured and why it isn't applied.
    pub fn note(&self) -> String {
        let why = match self.reason {
            FEW_ENTRIES => format!("too few entries to trust (under {MIN_POINTS})"),
            "usb_lines" => "the recording's USB lines measure it instead".into(),
            KNOWN_CORRECTION => "it is too rough to rule out the known correction".into(),
            _ => format!("its uncertainty is over {MAX_SD_PPM:.0} ppm"),
        };
        format!(
            "the clock log's {} entries over {:.0} s measure the sound card at {} ppm; not applied, as {why}",
            self.points,
            self.span_s,
            self.ppm_text()
        )
    }

    /// What was measured, ppm fast, as [`ppm_pm_text`] writes it: with no
    /// ± when there were too few entries for their scatter to say how sure
    /// the line is.
    pub fn ppm_text(&self) -> String {
        ppm_pm_text(
            self.ppm,
            (self.reason != FEW_ENTRIES).then_some(self.ppm_sd),
        )
    }
}

/// A sound card's clock timed against the computer's, as it was measured,
/// whether it corrects the rates or not: a take's clock log's, or a live
/// input's ([`ClockTracker`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    /// ppm fast, its standard error, and the entries and span it was
    /// measured from.
    pub ppm: f64,
    pub ppm_sd: f64,
    pub points: usize,
    pub span_s: f64,
}

/// The USB lines and another measure of the sound card, a clock log that
/// would correct on its own or a correction known for the input, more
/// than [`DISAGREE_PPM`] apart ([`ClockFit::sources_disagree`]). The lines
/// time the card against the computer's USB clock, the log against true
/// time: on the stored takes those agree within about 1 ppm, but another
/// computer's crystal can be tens of ppm off (30 ppm is 2.6 s/d).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourcesDisagree {
    /// ppm the card runs fast by the USB lines: the rates are corrected by
    /// this.
    pub usb_ppm: f64,
    /// ppm by the other measure, and its standard error (0 for a
    /// correction, which carries none).
    pub log_ppm: f64,
    pub log_ppm_sd: f64,
    /// What the other measure is.
    pub against: Against,
}

/// What the USB lines disagree with ([`SourcesDisagree`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Against {
    /// The take's clock log.
    #[default]
    ClockLog,
    /// A correction known for the input, stored or given, on a take with
    /// no clock log (#635).
    Correction,
}

impl Against {
    /// Whether it is the clock log, which JSON leaves unsaid.
    pub fn is_clock_log(&self) -> bool {
        *self == Against::ClockLog
    }
}

impl SourcesDisagree {
    /// One line for a reader: both figures, and which one corrects.
    pub fn note(&self) -> String {
        match self.against {
            Against::ClockLog => format!(
                "the USB lines measure the sound card at {:+.1} ppm and the clock log at {} ppm; the rates are corrected by the USB lines",
                self.usb_ppm,
                ppm_pm_text(self.log_ppm, Some(self.log_ppm_sd))
            ),
            Against::Correction => format!(
                "the USB lines measure the sound card at {:+.1} ppm and the correction known for its input is {:+.1} ppm; the rates are corrected by the USB lines",
                self.usb_ppm, self.log_ppm
            ),
        }
    }

    /// The two in a few words: "USB lines and clock log 100 ppm apart".
    pub fn short(&self) -> String {
        let other = match self.against {
            Against::ClockLog => "clock log",
            Against::Correction => "the known correction",
        };
        format!(
            "USB lines and {other} {:.0} ppm apart",
            (self.usb_ppm - self.log_ppm).abs()
        )
    }
}

/// How far apart, ppm (0.43 s/d), the USB lines and a clock log that would
/// correct on its own may measure the card before
/// [`ClockFit::sources_disagree`] says so.
pub const DISAGREE_PPM: f64 = 5.0;
/// How many of the log's standard errors apart the two must also be.
pub const DISAGREE_SE: f64 = 2.0;

/// How long `clock measure` listens by default, seconds: twenty minutes
/// gives a card's error to a fraction of a ppm.
pub const MEASURE_S: f64 = 1200.0;
/// The same for an input whose sound comes at the computer's pace
/// ([`waited::paced`]), 70 minutes: with two 10 ms blocks that waited in it,
/// that gives half a ppm ([`STAIRCASE_SHARE`]).
pub const PACED_MEASURE_S: f64 = 4200.0;

/// Fewest log entries a clock correction is applied from.
pub const MIN_POINTS: usize = 10;
/// The reason a fit of under [`MIN_POINTS`] entries is withheld
/// ([`Withheld::reason`]).
pub const FEW_ENTRIES: &str = "few_entries";
/// The reason a fit whose standard error is over [`MAX_SD_PPM`] is
/// withheld ([`Withheld::reason`]).
pub const UNSURE: &str = "unsure";
/// The reason a log that can't rule out the known correction, as its sound
/// came at the computer's pace, is withheld ([`Withheld::reason`], #4769).
pub const KNOWN_CORRECTION: &str = "known_correction";
/// Largest standard error, ppm (1.7 s/d), a clock correction is applied
/// with: about the error a crystal typically has (10–50 ppm), which is
/// what leaving the correction out leaves in. A log every minute for
/// half an hour measures to about 13 ppm; a minute of entries, to
/// hundreds. The rule does not look at the error measured, so takes on
/// one card are treated alike however their noise happens to fall.
pub const MAX_SD_PPM: f64 = 20.0;

/// Least-squares line `y = a + b x`.
fn line(p: &[(f64, f64)]) -> (f64, f64) {
    let (a, b, _) = line_sd(p);
    (a, b)
}

/// Least-squares line `y = a + b x` and the standard error of `b`.
fn line_sd(p: &[(f64, f64)]) -> (f64, f64, f64) {
    let n = p.len() as f64;
    let mx = p.iter().map(|q| q.0).sum::<f64>() / n;
    let my = p.iter().map(|q| q.1).sum::<f64>() / n;
    let sxx: f64 = p.iter().map(|q| (q.0 - mx) * (q.0 - mx)).sum();
    let sxy: f64 = p.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum();
    let b = if sxx > 0.0 { sxy / sxx } else { 1.0 };
    let a = my - b * mx;
    let ss: f64 = p.iter().map(|q| (q.1 - a - b * q.0).powi(2)).sum();
    let sd = if p.len() > 2 && sxx > 0.0 {
        (ss / (n - 2.0) / sxx).sqrt()
    } else {
        f64::INFINITY
    };
    (a, b, sd)
}

/// One log entry: (audio seconds, system seconds).
type Entry = (f64, f64);

/// The finite entries of `pairs` in audio order, measured from the first
/// one, which is returned as the origin. Whether the system time ran on is
/// for [`ClockFit::fit_at`], once it knows where that clock was set back.
fn from_origin(pairs: &[Entry]) -> Result<(Vec<Entry>, Entry), ClockError> {
    let mut p: Vec<(f64, f64)> = pairs
        .iter()
        .copied()
        .filter(|q| q.0.is_finite() && q.1.is_finite())
        .collect();
    if p.len() < 3 {
        return Err(ClockError::TooFewPoints(p.len()));
    }
    p.sort_by(|a, b| a.0.total_cmp(&b.0));
    let origin = p[0];
    for q in p.iter_mut() {
        *q = (q.0 - origin.0, q.1 - origin.1);
    }
    if p[p.len() - 1].0 <= 0.0 {
        return Err(ClockError::NotIncreasing);
    }
    if p[p.len() - 1].0 > MAX_SPAN_S {
        return Err(ClockError::TooLong(p[p.len() - 1].0));
    }
    Ok((p, origin))
}

/// The audio seconds, from `origin_s`, of the entries of a take's log that
/// measure its card, `p` all its entries: the recorder's 10 s lines, each
/// the least late block of its 10 s, and the two either side of a pause.
/// The lines of the first [`CLOCK_EARLY_S`] and the last one, which Stop
/// writes, are blocks as they came, all at the ends, where a few ms late
/// tilts a short log by tens of ppm (Norm 274's ruling on #4851). Everything
/// where fewer than three measure: too few for a line, so the log is read
/// whole for its breaks and corrects nothing. And everything in a log that
/// isn't a take's.
fn measuring(p: &[Entry], origin_s: f64, of_take: bool) -> Range<f64> {
    let ten_s = CLOCK_EARLY_S + 1e-9 - origin_s..p[p.len() - 1].0;
    if of_take && measured(p, &ten_s).len() >= 3 {
        ten_s
    } else {
        EVERY_ENTRY
    }
}

/// [`measuring`] for a log whose entries all measure.
const EVERY_ENTRY: Range<f64> = f64::NEG_INFINITY..f64::INFINITY;

/// Brings each stretch between `gaps` down by its own offset, with one
/// slope for all stretches, each with its own intercept: the slope from
/// the scatter within each stretch alone. The gaps are set from where each
/// stretch sits about that line. Only the entries in `measure`
/// ([`measuring`]) count, but a stretch with none sits where its others do.
fn take_out_offsets(p: &mut [Entry], gaps: &mut [Break], measure: &Range<f64>) {
    let mut offset: Vec<f64> = std::iter::once(0.0)
        .chain(gaps.iter().scan(0.0, |acc, g| {
            *acc += g.gap_s;
            Some(*acc)
        }))
        .collect();
    let mut per: Vec<Vec<(f64, f64)>> = vec![Vec::new(); offset.len()];
    for q in p.iter() {
        per[breaks::piece(gaps, q.0)].push(*q);
    }
    for r in per.iter_mut() {
        if r.iter().any(|q| measure.contains(&q.0)) {
            r.retain(|q| measure.contains(&q.0));
        }
    }
    let means: Vec<(f64, f64)> = per
        .iter()
        .map(|r| {
            let n = r.len().max(1) as f64;
            (
                r.iter().map(|q| q.0).sum::<f64>() / n,
                r.iter().map(|q| q.1).sum::<f64>() / n,
            )
        })
        .collect();
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (r, m) in per.iter().zip(&means) {
        for q in r.iter().filter(|q| measure.contains(&q.0)) {
            sxy += (q.0 - m.0) * (q.1 - m.1);
            sxx += (q.0 - m.0) * (q.0 - m.0);
        }
    }
    if sxx > 0.0 {
        let b = sxy / sxx;
        let a0 = means[0].1 - b * means[0].0;
        for k in 1..offset.len() {
            if !per[k].is_empty() {
                offset[k] = means[k].1 - b * means[k].0 - a0;
            }
        }
    }
    for (k, g) in gaps.iter_mut().enumerate() {
        g.gap_s = offset[k + 1] - offset[k];
    }
    for q in p.iter_mut() {
        q.1 -= offset[breaks::piece(gaps, q.0)];
    }
}

/// The steps in `p`: those forward, which are breaks (with `at`,
/// [`breaks::from_clock_at`]), those back ([`breaks::steps_back`]), and with
/// `small`, one too small for either ([`small_step`]), which is in the one
/// or the other too: up, sound may be missing there, as at a glitch.
fn steps_of(p: &[Entry], at: &[f64], small: bool) -> (Vec<Break>, Vec<Break>, Option<Break>) {
    let mut gaps = breaks::from_clock_at(p, at);
    let mut back = breaks::steps_back(p, &gaps);
    let steps: Vec<Break> = gaps.iter().chain(&back).copied().collect();
    let small = small.then(|| small_step(p, &steps)).flatten();
    match small {
        Some(s) if s.gap_s > 0.0 => {
            gaps.push(s);
            gaps.sort_by(|a, b| a.audio_s.total_cmp(&b.audio_s));
        }
        Some(s) => back.push(s),
        None => {}
    }
    (gaps, back, small)
}

/// The share of a block over the log that a line across two or more steps
/// of a staircase may be out by ([`staircase`]): the errors of 6,000
/// made-up logs, by Norm 268 on #4764.
const STAIRCASE_SHARE: f64 = 0.2;

/// How much further than a block over its longest stretch without a step a
/// log may be from the card's clock: its lines are 10 s apart, so a step may
/// be off by that (Norm 268's ruling on #4769).
const BOUND_SLACK: f64 = 1.1;

/// The longest stretch between two of `at`, in order.
fn longest_of(at: &[f64]) -> f64 {
    at.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max)
}

/// What the steps of a staircase do to a fit ([`staircase`]).
#[derive(Default)]
struct Staircase {
    /// The steps to take out, at the first entry after each, below zero.
    out: Vec<Break>,
    /// What to add to the fit's ±, in quadrature, ppm.
    unsure_ppm: f64,
    /// See [`ClockFit::bound_ppm`].
    bound_ppm: Option<f64>,
}

/// How the blocks that `waited` are read in the log `p` (from `origin_s`)
/// cut at each break and step, `cuts` ([`ClockFit::across`]). Left in,
/// the ± adds [`STAIRCASE_SHARE`] of a block over the length of the stretch
/// with the most steps. Taken out, the clock may be out by all of them, so
/// it adds each one's block over the whole log. With none, in a log that
/// says its sound comes so ([`crate::waited::pace_line`]), a clock further
/// out than a block over the longest stretch would have made one there, so
/// that is the ± (#4769).
fn staircase(p: &[Entry], mut cuts: Vec<f64>, waited: &[Waited], origin_s: f64) -> Staircase {
    let ends = p[0].0..=p[p.len() - 1].0;
    cuts.retain(|c| ends.contains(c));
    cuts.sort_by(f64::total_cmp);
    // Each step between two entries of one stretch, at the entry after it.
    let steps: Vec<Break> = waited
        .iter()
        .filter_map(|w| {
            let i = p.partition_point(|q| q.0 < w.audio_s - origin_s - 1e-6);
            let after = p.get(i).filter(|_| i > 0)?.0;
            (!cuts.contains(&after)).then_some(Break {
                audio_s: after,
                gap_s: -w.block_s,
            })
        })
        .collect();
    let ends = [&[p[0].0][..], &cuts, &[p[p.len() - 1].0 + 1e-6]].concat();
    let Some(block_s) = steps.iter().map(|s| -s.gap_s).reduce(f64::max) else {
        let paced = waited.iter().find(|w| w.audio_s <= origin_s);
        let longest_s = longest_of(&ends);
        return Staircase {
            out: Vec::new(),
            unsure_ppm: paced.map_or(0.0, |w| w.block_s / longest_s * 1e6),
            bound_ppm: paced.map(|w| BOUND_SLACK * w.block_s / longest_s * 1e6),
        };
    };
    let most = ends
        .windows(2)
        .map(|w| {
            let held = steps.iter().filter(|s| (w[0]..w[1]).contains(&s.audio_s));
            (held.count(), w[1] - w[0])
        })
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    match most {
        Some((n, len_s)) if n >= 2 => Staircase {
            out: Vec::new(),
            unsure_ppm: STAIRCASE_SHARE * block_s / len_s * 1e6,
            bound_ppm: None,
        },
        _ => {
            let all: f64 = steps.iter().map(|s| -s.gap_s).sum();
            let mut at: Vec<f64> = steps.iter().map(|s| s.audio_s).chain(ends).collect();
            at.sort_by(f64::total_cmp);
            let bound_ppm = Some(BOUND_SLACK * block_s / longest_of(&at) * 1e6);
            Staircase {
                out: steps,
                unsure_ppm: all / (p[p.len() - 1].0 - p[0].0) * 1e6,
                bound_ppm,
            }
        }
    }
}

/// [`take_out_offsets`] once more on the entries kept: the offsets at
/// `steps` were set with late entries in, and moved by them (#3611).
fn offsets_again(p: &mut [Entry], steps: &mut [Break], measure: &Range<f64>) {
    let mut rest = steps.to_vec();
    rest.iter_mut().for_each(|s| s.gap_s = 0.0);
    take_out_offsets(p, &mut rest, measure);
    for (s, r) in steps.iter_mut().zip(&rest) {
        s.gap_s += r.gap_s;
    }
}

/// Leaves out the entries more than 5 robust SDs off the line through those
/// of `p` that `measure` ([`measuring`]), late ones
/// [`breaks::late_entries`] doesn't tell. They are few: where more would go
/// than [`MAX_DROPPED`], the log falls in groups, and the rest would claim a
/// ± it hasn't got (#3637). The entries that don't measure stay.
fn leave_out_far(p: &mut Vec<Entry>, measure: &Range<f64>) {
    let used: Vec<Entry> = measured(p, measure);
    let (a, b) = line(&used);
    let res: Vec<f64> = used.iter().map(|q| q.1 - (a + b * q.0)).collect();
    let sd = robust_sd(&res).max(1e-4);
    let m = median(&mut res.clone());
    let near = |r: &f64| (*r - m).abs() < 5.0 * sd;
    let far = res.iter().filter(|r| !near(r)).count();
    if far as f64 <= MAX_DROPPED * used.len() as f64 {
        let mut res = res.iter();
        p.retain(|q| !measure.contains(&q.0) || near(res.next().expect("one for each entry")));
    }
}

/// The entries of `p` that `measure` ([`measuring`]).
fn measured(p: &[Entry], measure: &Range<f64>) -> Vec<Entry> {
    let used = p.iter().filter(|q| measure.contains(&q.0));
    used.copied().collect()
}

/// The local-fit points every 10 minutes along `p`, each from the entries
/// within [`DRIFT_HALF_S`] of it, where there are at least three.
fn drift_knots(p: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let step = 600.0;
    let end = p[p.len() - 1].0;
    let mut k = Vec::new();
    for i in 0..=((end - p[0].0) / step).ceil() as usize {
        let x = (p[0].0 + i as f64 * step).min(end);
        let near: Vec<(f64, f64)> = p
            .iter()
            .copied()
            .filter(|q| (q.0 - x).abs() <= DRIFT_HALF_S)
            .collect();
        if near.len() >= 3 {
            let (la, lb) = line(&near);
            k.push((x, la + lb * x));
        }
    }
    k
}

/// The log's last entry before each of `gaps`, seconds from the sound's
/// start (`origin_s` less from the first entry). `entries` are all the
/// log's, each with whether it came late ([`breaks::late_entries`]) and so
/// was left out where `gaps` were found: a gap is moved back to the late
/// ones just before it, as it goes at the first entry after its step, but
/// never to before one of `at`, where a break is known to be.
fn entries_before(
    gaps: &mut [Break],
    entries: &[(f64, bool)],
    at: &[f64],
    origin_s: f64,
) -> Vec<f64> {
    gaps.iter_mut()
        .map(|g| {
            let mut i = entries.partition_point(|e| e.0 < g.audio_s);
            while i > 0 && entries[i - 1].1 {
                let x = entries[i - 1].0;
                if at.iter().any(|&a| x <= a + 1e-6 && a + 1e-6 < g.audio_s) {
                    break;
                }
                g.audio_s = x;
                i -= 1;
            }
            i.checked_sub(1)
                .map_or(f64::NEG_INFINITY, |b| entries[b].0 + origin_s)
        })
        .collect()
}

/// The fitted `gaps` back on the run's own audio clock (`origin_s` added),
/// none below zero, each moved to the entry before it when that entry is
/// the recorder's pair at a pause (see [`ClockFit::fit_at`]).
fn placed_breaks(gaps: Vec<Break>, entry_before: &[f64], origin_s: f64) -> Vec<Break> {
    gaps.into_iter()
        .zip(entry_before)
        .map(|(g, &e)| {
            let audio_s = g.audio_s + origin_s;
            Break {
                audio_s: if audio_s - e < PAUSE_PAIR_S {
                    e
                } else {
                    audio_s
                },
                gap_s: g.gap_s.max(0.0),
            }
        })
        .collect()
}

/// Standard error of the slope `b` shared by stretches that each have
/// their own intercept (split at `gaps`): from the scatter within each
/// stretch about its own mean, with a degree of freedom spent on each
/// stretch's offset. Where the stretches are short, it is far wider than
/// the error of one line through them all.
fn slope_sd_within(p: &[(f64, f64)], gaps: &[Break], b: f64) -> f64 {
    let mut per: Vec<Vec<(f64, f64)>> = vec![Vec::new(); gaps.len() + 1];
    for q in p {
        per[breaks::piece(gaps, q.0)].push(*q);
    }
    let (mut ss, mut sxx, mut used) = (0.0, 0.0, 0usize);
    for r in per.iter().filter(|r| !r.is_empty()) {
        let n = r.len() as f64;
        let mx = r.iter().map(|q| q.0).sum::<f64>() / n;
        let my = r.iter().map(|q| q.1).sum::<f64>() / n;
        for q in r {
            ss += (q.1 - my - b * (q.0 - mx)).powi(2);
            sxx += (q.0 - mx).powi(2);
        }
        used += 1;
    }
    let df = p.len() as f64 - used as f64 - 1.0;
    if df > 0.0 && sxx > 0.0 {
        (ss / df / sxx).sqrt()
    } else {
        f64::INFINITY
    }
}

/// The smallest step [`small_step`] takes for one, seconds.
const SMALL_STEP_S: f64 = 0.03;
/// And the smallest in the log's own scatter, one entry's.
const SMALL_STEP_SCATTERS: f64 = 6.0;
/// The shortest log, first entry to last, one is looked for in, seconds.
/// Over fewer entries, what is left once the best place is cut looks
/// straight whatever the sound did: a log of 159 s read 471 ± 7 ppm
/// (Norm 262 on #4215).
const SMALL_STEP_LOG_S: f64 = 480.0;

/// The one step in `p` (sorted, late entries left out) too small for
/// [`breaks::from_clock_at`] and [`breaks::steps_back`] (under
/// [`breaks::MIN_GAP_S`]), at the first entry after it: sound lost with
/// nothing told, or the system clock set a little (below zero: back).
/// Fitted across, it reads as the card's own error, up to 1.5 times the
/// step over the span, with a ± that doesn't show it (Norm 262's ruling on
/// #4040). A step is tried at each entry of each stretch between `steps`,
/// with one slope throughout, and the place that leaves the least scatter
/// is kept, if [`breaks::HELD_ENTRIES`] or more lie either side of it. It
/// counts from [`SMALL_STEP_S`] and [`SMALL_STEP_SCATTERS`] up, the scatter
/// from neighbours' differences so the step doesn't widen it, and only
/// where the entries next to it show half of it too: a slow drift of the
/// card bends the line with no step anywhere. Where another is found once
/// it is out, neither counts: a log whose times jump back every few minutes
/// (corpus take `ym42_DD_30min`) is right only over many of its jumps. In a
/// log under [`SMALL_STEP_LOG_S`] none is looked for.
fn small_step(p: &[Entry], steps: &[Break]) -> Option<Break> {
    if p.last()?.0 - p.first()?.0 < SMALL_STEP_LOG_S {
        return None;
    }
    let found = one_small_step(p, steps)?;
    let mut out = steps.to_vec();
    out.push(found);
    one_small_step(p, &out).is_none().then_some(found)
}

/// [`small_step`], with no look for another.
fn one_small_step(p: &[Entry], steps: &[Break]) -> Option<Break> {
    const SIDE: usize = breaks::HELD_ENTRIES;
    let n = p.len();
    if n < 2 * SIDE {
        return None;
    }
    let mid = p.iter().map(|q| q.0).sum::<f64>() / n as f64;
    let off: Vec<Entry> = p.iter().map(|q| (q.0 - mid, q.1 - q.0)).collect();
    let apart: Vec<f64> = off.windows(2).map(|w| w[1].1 - w[0].1).collect();
    let least = (SMALL_STEP_SCATTERS * crate::dsp::robust_sd_from_steps(&apart)).max(SMALL_STEP_S);
    // Running sums of 1, x, y, xx, xy and yy, for any stretch's own.
    let mut sums = vec![[0.0; 6]];
    for &(x, y) in &off {
        let mut s = sums[sums.len() - 1];
        for (s, v) in s.iter_mut().zip([1.0, x, y, x * x, x * y, y * y]) {
            *s += v;
        }
        sums.push(s);
    }
    let over =
        |a: usize, b: usize| -> [f64; 6] { std::array::from_fn(|k| sums[b][k] - sums[a][k]) };
    // A stretch's xx, xy and yy about its own means.
    let own = |a: usize, b: usize| {
        let [n, x, y, xx, xy, yy] = over(a, b);
        [xx - x * x / n, xy - x * y / n, yy - y * y / n]
    };
    let mut ends: Vec<usize> = steps
        .iter()
        .map(|g| p.partition_point(|q| q.0 < g.audio_s))
        .chain([0, n])
        .collect();
    ends.sort_unstable();
    ends.dedup();
    let stretches: Vec<(usize, usize)> = ends.windows(2).map(|w| (w[0], w[1])).collect();
    let mut all = [0.0; 3];
    for &(a, b) in &stretches {
        all = std::array::from_fn(|k| all[k] + own(a, b)[k]);
    }
    let mut best: Option<(f64, f64, usize, (usize, usize))> = None;
    for &(a, b) in &stretches {
        let whole = own(a, b);
        for i in a + 2..b.saturating_sub(1) {
            let (l, r) = (own(a, i), own(i, b));
            let [xx, xy, yy]: [f64; 3] = std::array::from_fn(|k| all[k] - whole[k] + l[k] + r[k]);
            let left = yy - xy * xy / xx;
            if xx > 0.0 && best.is_none_or(|b| left < b.0) {
                best = Some((left, xy / xx, i, (a, b)));
            }
        }
    }
    let (_, slope, i, (a, b)) = best?;
    // Nearer an end the place is tried, so the step isn't put further in,
    // but too few entries show it.
    if i - a < SIDE || b - i < SIDE {
        return None;
    }
    let gap_s = {
        let level = |a, b| {
            let [n, x, y, ..] = over(a, b);
            (y - slope * x) / n
        };
        level(i, b) - level(a, i)
    };
    // Medians, so one entry late alone next to the place is no step.
    let near = {
        let level = |a: usize, b: usize| {
            median(
                &mut off[a..b]
                    .iter()
                    .map(|&(x, y)| y - slope * x)
                    .collect::<Vec<_>>(),
            )
        };
        level(i, b.min(i + NEAR_STEP)) - level(a.max(i.saturating_sub(NEAR_STEP)), i)
    };
    (gap_s.abs() >= least && near * gap_s.signum() >= 0.5 * gap_s.abs()).then_some(Break {
        audio_s: p[i].0,
        gap_s,
    })
}

/// How many entries either side of a step show it in [`small_step`].
const NEAR_STEP: usize = 2 * breaks::HELD_ENTRIES;

/// Two log entries closer than this, in audio seconds, either side of a
/// step are the recorder's pair at a pause: a capture block is far
/// shorter. Two of its regular lines can lie as close, the last block of
/// one 10 s and the first of the next (#3923); a step between them is
/// placed at the first, nearer where it fell.
pub const PAUSE_PAIR_S: f64 = 1.0;

/// Longest span of audio a clock log may cover, seconds: a month, past
/// any power reserve. An entry further out is a broken line, and fitting
/// it would step drift knots across years.
pub const MAX_SPAN_S: f64 = 31.0 * 86400.0;

/// The largest share of a log's entries a fit drops as late.
const MAX_DROPPED: f64 = 0.25;

/// Runs longer than this get a mapping that follows drift.
const DRIFT_SPAN_S: f64 = 4.0 * 3600.0;
/// Half-width of each local fit when following drift.
const DRIFT_HALF_S: f64 = 3600.0;

impl ClockFit {
    /// Fit `(audio_s, true_s)` pairs. Entries more than 5 robust SDs off a
    /// first straight-line fit are dropped (a timestamp taken late because
    /// the logger was descheduled), unless they are more than
    /// [`MAX_DROPPED`] of the log: then all are kept. Each stretch either
    /// side of a step has its own offset, down to one step under
    /// [`breaks::MIN_GAP_S`] (from 30 ms, #4040); a step forward is a break.
    /// Runs over four hours are mapped with local line fits over two hours,
    /// every ten minutes, so slow temperature drift of the crystal is
    /// followed.
    pub fn new(pairs: &[(f64, f64)]) -> Result<ClockFit, ClockError> {
        Self::fit_at(pairs, &[], &[], true, &[], false)
    }

    /// [`ClockFit::new`] for a take's log: only its 10 s lines, and the two
    /// either side of a pause, measure the card. Those of its first
    /// [`CLOCK_EARLY_S`] and its last, which Stop writes, show breaks alone
    /// (#4851).
    pub fn of_take(pairs: &[(f64, f64)]) -> Result<ClockFit, ClockError> {
        Self::fit_at(pairs, &[], &[], true, &[], true)
    }

    /// [`ClockFit::of_take`] for correcting rates: the clock error is applied
    /// only when the log measures it from at least [`MIN_POINTS`] entries
    /// with a standard error of at most [`MAX_SD_PPM`].
    /// Otherwise the fit keeps the log's breaks but corrects nothing, unless
    /// a correction is known ([`ClockFit::or_correction`]), and says why in
    /// [`ClockFit::withheld`]. A few entries over a minute
    /// carry jitter of tens of ms each, so they can put the error at
    /// 63 ± 276 ppm: applied, that moves a rate by 5.5 s/d on noise.
    /// Left out, the rate keeps the crystal's own error, typically
    /// 10–50 ppm (1–4 s/d), which the measurement could not resolve.
    pub fn for_rates(pairs: &[(f64, f64)]) -> Result<ClockFit, ClockError> {
        let mut fit = Self::of_take(pairs)?;
        fit.judged = true;
        fit.withhold_if_unsure();
        Ok(fit)
    }

    /// This fit made again for a log whose sound came at the computer's
    /// pace, with the blocks that brought what had waited (`waited`, #4754).
    /// Such a log is a staircase, and only many of its steps show the card's
    /// clock (Norm 268's ruling on #4764). Where a stretch with no break in
    /// it holds two steps or more, all are left in. With one alone, a line
    /// across it reads by where it falls, up to 1.5 times the block over
    /// the log, so each is taken out, as a break's is, but is no break. The
    /// ± then holds what the scatter doesn't show ([`staircase`]).
    pub fn across(self, waited: &[Waited]) -> Result<ClockFit, ClockError> {
        if waited.is_empty() {
            return Ok(self);
        }
        let mut fit = Self::fit_at(&self.entries, &[], &[], true, waited, self.of_take)?;
        fit.judged = self.judged;
        if fit.judged {
            fit.withhold_if_unsure();
        }
        Ok(fit)
    }

    /// Whether the fit corrects rates: from a log measured well enough,
    /// the recording's USB lines, or a correction known.
    pub fn corrects(&self) -> bool {
        self.correction_ppm.is_some() || self.withheld.is_none_or(|w| w.reason == "usb_lines")
    }

    /// Where the log is withheld, correct rates by the correction known for
    /// the take's input (`ppm`, fast positive), keeping the log only for its
    /// breaks: a log that can't measure the card says nothing against it
    /// (#3623). [`ClockFit::withheld`] still says what the log measured and
    /// why it isn't applied. A log that corrects keeps its own rate; the
    /// correction is kept for a fit [`ClockFit::place_breaks`] makes again.
    /// But one too rough to rule the correction out ([`ClockFit::bound_ppm`])
    /// gives way to it (#4769).
    pub fn or_correction(&mut self, ppm: f64) {
        self.correction_ppm = Some(ppm);
        match self.withheld {
            Some(w) if w.reason == "usb_lines" => {}
            Some(w) => self.withhold(w.reason),
            None if self.judged => self.withhold_if_unsure(),
            None => {}
        }
    }

    /// How far from what the log reads the card's clock may be, ppm, where
    /// the sound came at the computer's pace with no two blocks that waited
    /// in one stretch: such a log only bounds the clock. A block over its
    /// longest stretch with no break and no step ([`BOUND_SLACK`]), as a
    /// clock further out would have made a step there (Norm 268's ruling on
    /// #4769). None where the log measures it.
    pub fn bound_ppm(&self) -> Option<f64> {
        self.bound_ppm
    }

    /// Correct rates by the card's error read from the recording's USB
    /// lines (`ppm`, fast positive), keeping the log only for its breaks;
    /// what the log measured goes in [`ClockFit::withheld`] with reason
    /// `usb_lines`. The lines time the card against the host's USB clock
    /// to about 0.1 ppm in ten minutes, where a log of an entry a minute
    /// for half an hour measures it to about 13 ppm.
    pub fn rate_from_usb(&mut self, ppm: f64) {
        self.hold("usb_lines", ppm);
    }

    /// Where the USB lines set the rate ([`ClockFit::rate_from_usb`]) over
    /// a clock log that would have corrected on its own (at least
    /// [`MIN_POINTS`] entries, a standard error of at most
    /// [`MAX_SD_PPM`]), the two measurements when they differ by more than
    /// [`DISAGREE_PPM`] and by more than [`DISAGREE_SE`] of the log's
    /// standard error: a half-hour log measures the card to about 13 ppm,
    /// so a gap of that size is the log's own scatter. The correction is
    /// the USB lines' either way.
    ///
    /// Over a correction set aside ([`ClockFit::usb_over_correction`]), the
    /// two when they differ by more than [`DISAGREE_PPM`]: a correction
    /// carries no scatter of its own to weigh the gap against.
    pub fn sources_disagree(&self) -> Option<SourcesDisagree> {
        if let Some(c) = self.correction_set_aside_ppm {
            return ((self.ppm - c).abs() > DISAGREE_PPM).then_some(SourcesDisagree {
                usb_ppm: self.ppm,
                log_ppm: c,
                log_ppm_sd: 0.0,
                against: Against::Correction,
            });
        }
        let w = self.withheld.filter(|w| w.reason == "usb_lines")?;
        let qualifies = w.points >= MIN_POINTS && w.ppm_sd <= MAX_SD_PPM;
        let gap = (self.ppm - w.ppm).abs();
        (qualifies && gap > DISAGREE_PPM && gap > DISAGREE_SE * w.ppm_sd).then_some(
            SourcesDisagree {
                usb_ppm: self.ppm,
                log_ppm: w.ppm,
                log_ppm_sd: w.ppm_sd,
                against: Against::ClockLog,
            },
        )
    }

    /// What the entries fitted measured of the card, also where the fit
    /// corrects by something else; `None` for a clock given
    /// ([`ClockFit::fixed`]), which has none.
    pub fn timing(&self) -> Option<Timing> {
        if let Some(w) = self.withheld {
            return Some(Timing {
                ppm: w.ppm,
                ppm_sd: w.ppm_sd,
                points: w.points,
                span_s: w.span_s,
            });
        }
        (!self.entries.is_empty()).then_some(Timing {
            ppm: self.ppm,
            ppm_sd: self.ppm_sd,
            points: self.points,
            span_s: self.span_s,
        })
    }

    /// What [`ClockFit::for_rates`] would withhold from this fit, and why;
    /// `None` when it would apply it. For a fit made with
    /// [`ClockFit::new`], as when measuring a card. A correction given
    /// ([`ClockFit::fixed`]) is not a measurement, and is never unsure.
    pub fn unsure(&self) -> Option<Withheld> {
        if self.withheld.is_some() {
            return self.withheld;
        }
        if self.entries.is_empty() {
            return None;
        }
        let reason = if self.points < MIN_POINTS {
            FEW_ENTRIES
        } else if self.ppm_sd.is_nan() || self.ppm_sd > MAX_SD_PPM {
            UNSURE
        } else {
            return None;
        };
        Some(Withheld {
            ppm: self.ppm,
            ppm_sd: self.ppm_sd,
            points: self.points,
            span_s: self.span_s,
            reason,
        })
    }

    fn withhold_if_unsure(&mut self) {
        let known = self.correction_ppm.zip(self.bound_ppm);
        if let Some(w) = self.unsure() {
            self.withhold(w.reason);
        } else if known.is_some_and(|(c, bound)| (c - self.ppm).abs() <= bound) {
            self.withhold(KNOWN_CORRECTION);
        }
    }

    /// Keep the breaks, and map audio time onto true time by the known
    /// correction, else one for one, between them, through the middle of
    /// the fitted line.
    fn withhold(&mut self, reason: &'static str) {
        self.hold(reason, self.correction_ppm.unwrap_or(0.0));
    }

    /// Keep the breaks, and map audio time onto true time at a card
    /// `ppm` fast between them, through the middle of the fitted line;
    /// what the log measured (its first measurement, if held before) goes
    /// in `withheld` with `reason`.
    fn hold(&mut self, reason: &'static str, ppm: f64) {
        let log = self.withheld.unwrap_or(Withheld {
            ppm: self.ppm,
            ppm_sd: self.ppm_sd,
            points: self.points,
            span_s: self.span_s,
            reason,
        });
        self.withheld = Some(Withheld { reason, ..log });
        let b = card_scale(ppm);
        if let (Some(&(x0, _)), Some(&(x1, _))) = (self.knots.first(), self.knots.last()) {
            let m = (x0 + x1) / 2.0;
            let y = self.map_gapless(m);
            self.knots = vec![(x0, y - (m - x0) * b), (x1, y + (x1 - m) * b)];
        }
        self.ppm = ppm;
        self.rate_error_s_per_day = rate_error_s_per_day(ppm);
        self.ppm_sd = 0.0;
        self.tracks_drift = false;
    }

    /// [`ClockFit::new`], with a break also at the first entry after each of
    /// `at` (audio seconds; an entry at the same second is the last one
    /// before it), whatever the size of its step, and a known step at each
    /// of `known` (audio seconds, sorted; #2613): its gap is taken out of
    /// every entry after it before the fit, and it is a break of the fit's
    /// with that gap, so the step neither bends the rate nor frees a
    /// stretch's offset. A late entry ([`breaks::late_entries`]) is left
    /// out, but a break the log shows at one stays there.
    /// With `small`, one step under [`breaks::MIN_GAP_S`] is looked for too
    /// ([`small_step`]). With `of_take`, only the entries
    /// [`measuring`] tells set the slope and its ±.
    fn fit_at(
        pairs: &[(f64, f64)],
        at: &[f64],
        known: &[Break],
        small: bool,
        waited: &[Waited],
        of_take: bool,
    ) -> Result<ClockFit, ClockError> {
        let (mut p, origin) = from_origin(pairs)?;
        let ran_s = p[p.len() - 1].1;
        let stepped = |x: f64| -> f64 {
            known
                .iter()
                .filter(|k| x > k.audio_s - origin.0 + 1e-6)
                .map(|k| k.gap_s)
                .sum()
        };
        for q in p.iter_mut() {
            q.1 -= stepped(q.0);
        }
        let entries: Vec<(f64, bool)> = p
            .iter()
            .map(|q| q.0)
            .zip(breaks::late_entries(&p))
            .collect();
        let mut late = entries.iter().map(|e| e.1);
        p.retain(|_| !late.next().expect("one for each entry"));
        let measure = measuring(&p, origin.0, of_take);
        // A pause in listening steps the system time ahead of the audio.
        // Fitted across, it would read as a huge clock error, so each
        // stretch is brought down by its own offset first (the gaps), and
        // the gaps are then set from where each stretch sits about one line.
        // The system clock set back steps it the other way: the entries
        // after it have their own offset too, but it is no break, as the
        // sound and true time ran on (#3406).
        let at: Vec<f64> = at.iter().map(|a| a - origin.0).collect();
        let (mut gaps, mut back, small) = steps_of(&p, &at, small);
        let small_at = small.and_then(|s| gaps.iter().position(|g| g.audio_s == s.audio_s));
        let entry_before = entries_before(&mut gaps, &entries, &at, origin.0);
        let cuts = gaps.iter().chain(&back).map(|b| b.audio_s);
        let known_at = known.iter().map(|k| k.audio_s - origin.0);
        let cuts = cuts.chain(known_at).collect();
        let stairs = staircase(&measured(&p, &measure), cuts, waited, origin.0);
        back.extend(stairs.out);
        if ran_s - back.iter().map(|b| b.gap_s).sum::<f64>() <= 0.0 {
            return Err(ClockError::NotIncreasing);
        }
        let mut steps: Vec<Break> = gaps.iter().chain(&back).copied().collect();
        steps.sort_by(|a, b| a.audio_s.total_cmp(&b.audio_s));
        if !steps.is_empty() {
            take_out_offsets(&mut p, &mut steps, &measure);
        }
        leave_out_far(&mut p, &measure);
        if p.len() < 3 {
            return Err(ClockError::TooFewPoints(p.len()));
        }
        if !steps.is_empty() {
            offsets_again(&mut p, &mut steps, &measure);
        }
        let p = measured(&p, &measure);
        let all = entries.iter().filter(|e| measure.contains(&e.0)).count();
        let (a, b, mut b_sd) = line_sd(&p);
        if !steps.is_empty() {
            b_sd = slope_sd_within(&p, &steps, b);
        }
        let span = p[p.len() - 1].0 - p[0].0;
        let mut knots = if span > DRIFT_SPAN_S {
            drift_knots(&p)
        } else {
            Vec::new()
        };
        // Entries too sparse for local fits (a stored correction gives
        // three points over the whole run) keep the one straight line.
        let tracks_drift = knots.len() >= 2;
        if !tracks_drift {
            let (x0, x1) = (p[0].0, p[p.len() - 1].0);
            knots = vec![(x0, a + b * x0), (x1, a + b * x1)];
        }
        // A take's log read whole never has the entries to correct by.
        let whole = of_take && measure == EVERY_ENTRY;
        let mut fit = ClockFit {
            points: p.len().min(if whole { MIN_POINTS - 1 } else { p.len() }),
            rejected: all - p.len(),
            span_s: span,
            ppm: ppm_of_scale(b),
            rate_error_s_per_day: rate_error_s_per_day(ppm_of_scale(b)),
            ppm_sd: (b_sd * 1e6).hypot(stairs.unsure_ppm),
            residual_ms: 0.0,
            tracks_drift,
            breaks: Vec::new(),
            withheld: None,
            correction_set_aside_ppm: None,
            correction_ppm: None,
            entry_before,
            entries: pairs.to_vec(),
            waited: waited.to_vec(),
            of_take,
            judged: false,
            bound_ppm: stairs.bound_ppm,
            small_after: None,
            knots,
            origin,
        };
        fit.small_after = small_at.map(|i| fit.entry_before[i]);
        let ss: f64 = p
            .iter()
            .map(|q| {
                let r = fit.map_gapless(q.0) - q.1;
                r * r
            })
            .sum();
        fit.residual_ms = (ss / p.len() as f64).sqrt() * 1e3;
        // A gap fitted a few ms below zero (a near-instant stop and resume
        // forced by a listed pause) counts as none, as [`breaks::wall`]
        // takes it, so true time never runs back at a break. A step between
        // two entries under [`PAUSE_PAIR_S`] apart is the recorder's pair
        // at a pause: its line for the last block before the pause, then
        // its line for the first block after the resume, written once that
        // block is in. The sound after the earlier line is already the
        // resumed sound, so the break goes there.
        steps.retain(|s| !back.iter().any(|b| b.audio_s == s.audio_s));
        fit.breaks = placed_breaks(steps, &fit.entry_before, origin.0);
        fit.add_known(known);
        Ok(fit)
    }

    /// Each of `known` (audio seconds) as a break of the fit's with its own
    /// gap, beside the log's last entry before it (an entry at its own
    /// second counts as before it, as in [`ClockFit::fit_at`]), all in
    /// audio order.
    fn add_known(&mut self, known: &[Break]) {
        let last_before = |a: f64| {
            self.entries
                .iter()
                .map(|q| q.0)
                .filter(|&x| x <= a + 1e-6)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let mut all: Vec<(Break, f64)> =
            known.iter().map(|k| (*k, last_before(k.audio_s))).collect();
        all.extend(
            self.breaks
                .iter()
                .copied()
                .zip(self.entry_before.iter().copied()),
        );
        all.sort_by(|a, b| a.0.audio_s.total_cmp(&b.0.audio_s));
        (self.breaks, self.entry_before) = all.into_iter().unzip();
    }

    /// The fit for a sound card known to be `ppm` fast (negative: slow)
    /// over a run of `duration_s`: one straight line, no breaks. Built
    /// directly rather than from synthetic entries, which past about 13
    /// hours sit far enough apart to read as pauses in listening.
    pub fn fixed(ppm: f64, duration_s: f64) -> ClockFit {
        let b = card_scale(ppm);
        let d = duration_s.max(3.0);
        ClockFit {
            points: 3,
            rejected: 0,
            span_s: d,
            ppm,
            rate_error_s_per_day: rate_error_s_per_day(ppm),
            ppm_sd: 0.0,
            residual_ms: 0.0,
            tracks_drift: false,
            breaks: Vec::new(),
            withheld: None,
            correction_set_aside_ppm: None,
            correction_ppm: None,
            entry_before: Vec::new(),
            entries: Vec::new(),
            waited: Vec::new(),
            of_take: false,
            judged: false,
            bound_ppm: None,
            small_after: None,
            knots: vec![(0.0, 0.0), (d, d * b)],
            origin: (0.0, 0.0),
        }
    }

    /// The fit for a take with no clock log, `duration_s` long, whose USB
    /// lines measure the card `usb_ppm` fast, where a correction
    /// (`correction_ppm`) is also known for its input: the USB lines set
    /// the rate ([`ClockFit::fixed`]), as they time the card on this take,
    /// and the correction is kept beside it for
    /// [`ClockFit::sources_disagree`] (#635).
    pub fn usb_over_correction(usb_ppm: f64, correction_ppm: f64, duration_s: f64) -> ClockFit {
        ClockFit {
            correction_set_aside_ppm: Some(correction_ppm),
            ..Self::fixed(usb_ppm, duration_s)
        }
    }

    /// True time relative to the first entry, with the gaps of the breaks
    /// before audio time `x` (also relative to the first entry).
    fn map_rel(&self, x: f64) -> f64 {
        self.map_gapless(x) + breaks::wall(&self.breaks, x + self.origin.0) - (x + self.origin.0)
    }

    /// True time relative to the first entry with the gaps taken out,
    /// piecewise linear, extended along the end segments.
    fn map_gapless(&self, x: f64) -> f64 {
        let k = &self.knots;
        if k.is_empty() {
            return x;
        }
        if k.len() == 1 {
            return k[0].1 + (x - k[0].0);
        }
        let i = match k.iter().position(|q| q.0 > x) {
            Some(0) => 0,
            Some(i) => i - 1,
            None => k.len() - 2,
        }
        .min(k.len() - 2);
        let (x0, y0) = k[i];
        let (x1, y1) = k[i + 1];
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }

    /// Move each break seen in the log to the break listed for it (from
    /// the take's `session.json`): the latest listed one at or before it,
    /// within [`breaks::JUMP_MATCH_S`] and at or after the log's last entry
    /// before its step. The recorder writes its last line before a pause
    /// at the listed frame, and its first line after the resume a block or
    /// more later, where the log alone puts the break; without this the
    /// audio in between is mapped as if before the gap. A step with no
    /// listed break in that span (the system clock set forward) stays
    /// where the log puts it. The fit itself is unchanged, since no entry
    /// falls in between, except where a listed break is shorter than the
    /// log can show as one ([`breaks::MIN_GAP_S`], as after a quick stop
    /// and resume) and no step the log shows matches it: the fit is then
    /// made again with a break at that step, so the step does not bend the
    /// clock's rate. Where that listed break measured its gap (a glitch's
    /// lost sound, #2605), the step is known: it is taken out with that
    /// gap, not fitted, and stays at its listed second (#2613). A fit made
    /// again from one of [`ClockFit::for_rates`] is judged by its rule
    /// again, whichever way the first went (#3404), and a known correction
    /// is applied or not by that answer (#3623).
    pub fn place_breaks(&mut self, listed: &[Break]) {
        let (mut known, missed): (Vec<Break>, Vec<Break>) = listed
            .iter()
            .filter(|l| l.gap_s.abs() < breaks::MIN_GAP_S)
            .filter(|l| {
                let found = self.breaks.iter().zip(&self.entry_before);
                // One found as a small step alone is still to be placed.
                let mut found = found.filter(|(_, &e)| Some(e) != self.small_after);
                !found.any(|(b, &e)| {
                    let end = self.entry_after(e).max(b.audio_s);
                    l.audio_s > e - 1e-6
                        && l.audio_s <= end
                        && end - l.audio_s <= breaks::JUMP_MATCH_S
                })
            })
            // Only where the log spans it: one it does not witness keeps
            // its gap in [`crate::clean::true_time`] alone.
            .partition(|l| l.gap_s > 0.0 && self.witnesses(l.audio_s));
        let missed: Vec<f64> = missed.iter().map(|l| l.audio_s).collect();
        let refit = !missed.is_empty() || !known.is_empty();
        if refit && !self.entries.is_empty() {
            // Each break the fit already has, again at its own entry: the
            // first after the log's last entry before its step. A listed
            // gap the log is too coarse to show (#2605) is a known step
            // (#2613); one of no known length frees the offset after it.
            // The small step is looked for again, with these in.
            let mut at = self.entry_before.clone();
            at.retain(|&e| Some(e) != self.small_after);
            at.extend(&missed);
            known.sort_by(|a, b| a.audio_s.total_cmp(&b.audio_s));
            if let Ok(f) =
                Self::fit_at(&self.entries, &at, &known, true, &self.waited, self.of_take)
            {
                let usb = self.withheld.filter(|w| w.reason == "usb_lines");
                let (judged, ppm) = (self.judged, self.ppm);
                let correction_ppm = self.correction_ppm;
                *self = f;
                self.judged = judged;
                self.correction_ppm = correction_ppm;
                if usb.is_some() {
                    self.rate_from_usb(ppm);
                } else if judged {
                    // The fit that corrects is the one judged (#3404).
                    self.withhold_if_unsure();
                }
            } else {
                known.clear();
            }
        } else {
            known.clear();
        }
        let ends: Vec<f64> = self
            .breaks
            .iter()
            .zip(&self.entry_before)
            .map(|(b, &e)| self.entry_after(e).max(b.audio_s))
            .collect();
        for (i, b) in self.breaks.iter_mut().enumerate() {
            // A known step is at its listed second already.
            if known.iter().any(|k| k.audio_s == b.audio_s) {
                continue;
            }
            let after = self
                .entry_before
                .get(i)
                .copied()
                .unwrap_or(f64::NEG_INFINITY);
            let end = ends.get(i).copied().unwrap_or(b.audio_s);
            // A short pause the refit above put in is moved back however
            // far its step lands from it: no log line was near it, or the
            // log would have shown the step (#688).
            if let Some(l) = listed
                .iter()
                .filter(|l| !known.contains(l))
                .filter(|l| {
                    l.audio_s > after - 1e-6
                        && l.audio_s <= end
                        && (end - l.audio_s <= breaks::JUMP_MATCH_S || missed.contains(&l.audio_s))
                })
                .max_by(|x, y| x.audio_s.total_cmp(&y.audio_s))
            {
                b.audio_s = l.audio_s;
            }
        }
        // A break moved back past a known step's second goes before it.
        let mut all: Vec<(Break, f64)> = self
            .breaks
            .iter()
            .copied()
            .zip(self.entry_before.iter().copied())
            .collect();
        all.sort_by(|a, b| a.0.audio_s.total_cmp(&b.0.audio_s));
        (self.breaks, self.entry_before) = all.into_iter().unzip();
    }

    /// Whether the clock log witnesses audio second `at`: it has an entry
    /// at or before it and one after it, so a pause there would show as a
    /// step. A correction alone ([`ClockFit::fixed`]) has no entries and
    /// witnesses nothing, nor does a log before its first entry or after
    /// its last (one that ended early, or started late).
    pub fn witnesses(&self, at: f64) -> bool {
        match (self.entries.first(), self.entries.last()) {
            (Some(a), Some(z)) => a.0 <= at + 1e-9 && z.0 > at,
            // No entries kept: a fit with breaks is from a log.
            _ => !self.breaks.is_empty(),
        }
    }

    /// Whether listed pause `b`'s gap counts on this clock. Where the log
    /// does not witness it ([`witnesses`](Self::witnesses)), the listed gap
    /// is all there is to go on, so it counts. Where it does, it counts
    /// only if the log shows it: a break of the log's at `b`, or within
    /// [`breaks::JUMP_MATCH_S`] after it (one
    /// [`place_breaks`](Self::place_breaks) did not move), as
    /// [`crate::clean::Cuts`] matches them. The log is the better witness
    /// (#646), but of a gap of [`breaks::MIN_GAP_S`] or more only: one
    /// shorter (sound a glitch or a full queue lost) is no step it can
    /// show, so the listed gap counts (#2605). A negative gap is no
    /// shorter gap: the log judges it as before.
    pub fn keeps_gap(&self, b: &Break) -> bool {
        (0.0..breaks::MIN_GAP_S).contains(&b.gap_s)
            || !self.witnesses(b.audio_s)
            || self.breaks.iter().any(|c| {
                c.audio_s >= b.audio_s - 1e-9 && c.audio_s - b.audio_s <= breaks::JUMP_MATCH_S
            })
    }

    /// How many of `listed` (a take's breaks, after
    /// [`place_breaks`](Self::place_breaks)) have a gap this clock does not
    /// keep ([`keeps_gap`](Self::keeps_gap)): pauses its log did not see.
    /// Each is a break of no width ([`crate::clean::Cuts::new`]) and is
    /// named ([`crate::measure::Caveat::PausesUnseen`]).
    pub fn unseen(&self, listed: &[Break]) -> usize {
        listed
            .iter()
            .filter(|l| l.gap_s > 0.0 && !self.keeps_gap(l))
            .count()
    }

    /// A break with no gap at the end of each break's backlog the log
    /// shows ([`breaks::backlog_s`]): the log's first entry after the step
    /// rose more than the entries after it keep ([`breaks::held_step`]),
    /// so the sound up to that excess past it came late from before the
    /// gap. Read on the log's own offsets, as [`breaks::GapWatch`] reads
    /// the blocks'.
    pub fn backlog_cuts(&self) -> Vec<Break> {
        let off = |q: &(f64, f64)| q.1 - q.0;
        self.entry_before
            .iter()
            .filter_map(|&e| {
                let j = self.entries.iter().position(|q| q.0 > e + 1e-6)?;
                let before = off(self.entries[..j].last()?);
                let later: Vec<f64> = self.entries[j..].iter().map(off).collect();
                let rise = later[0] - before;
                let kept = breaks::held_step(before, &later).min(rise);
                breaks::backlog_s(rise, kept).map(|excess| Break {
                    audio_s: self.entries[j].0 + excess,
                    gap_s: 0.0,
                })
            })
            .collect()
    }

    /// The audio seconds of the log's first entry after `e`, or `e` when
    /// there is none.
    fn entry_after(&self, e: f64) -> f64 {
        let next = self
            .entries
            .iter()
            .map(|q| q.0)
            .filter(|&x| x > e + 1e-9)
            .fold(f64::INFINITY, f64::min);
        if next.is_finite() {
            next
        } else {
            e
        }
    }

    /// Map an audio time (seconds from the start of the recording) onto
    /// true time, in seconds from the start of the recording.
    pub fn map(&self, audio_s: f64) -> f64 {
        let zero = self.map_rel(-self.origin.0);
        self.map_rel(audio_s - self.origin.0) - zero
    }

    /// A rate read from `from_s` to `to_s` of audio time, on the card's
    /// clock, corrected onto true time, s/d.
    pub fn correct_rate(&self, card_rate_s_per_day: f64, from_s: f64, to_s: f64) -> f64 {
        crate::clockstore::correct_rate(card_rate_s_per_day, self.ppm_over(from_s, to_s))
    }

    /// The clock's error over audio `from_s..to_s`, ppm fast: its mapping's
    /// slope there with the gaps taken out. Time lost is no error of the
    /// card's: a gap right at `to_s` read as a rate of -83,613 s/d (#4098).
    pub fn ppm_over(&self, from_s: f64, to_s: f64) -> f64 {
        if to_s - from_s < 1e-6 {
            return self.ppm;
        }
        let at = |x: f64| self.map_gapless(x - self.origin.0);
        ppm_of_scale((at(to_s) - at(from_s)) / (to_s - from_s))
    }

    /// A hash of everything [`ClockFit::map`] rests on: two fits with the
    /// same one map every time alike, so what was placed by one stands
    /// for the other (the strip's dots, #1857).
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.knots.len(), self.breaks.len()).hash(&mut h);
        let points = self.knots.iter().chain([&self.origin]);
        let gaps = self.breaks.iter().map(|b| (b.audio_s, b.gap_s));
        for (a, b) in points.copied().chain(gaps) {
            (a.to_bits(), b.to_bits()).hash(&mut h);
        }
        h.finish()
    }
}

/// Audio seconds per kept entry in a [`ClockTracker`].
const TRACK_BUCKET_S: f64 = 1.0;

/// Measures a live input's clock against the system clock as audio
/// arrives, without a log file.
///
/// A block's arrival time is late by however long the driver held it,
/// which varies from block to block but never makes a block early. So in
/// each second of audio only the block that arrived least late is kept,
/// and the line through those follows the sound card's clock to a
/// fraction of a ppm in twenty minutes, as long as the system clock is
/// kept by NTP.
#[derive(Debug, Clone)]
pub struct ClockTracker {
    fs: f64,
    frames: u64,
    /// The current second's least-late entry: bucket number, audio
    /// seconds and system seconds.
    best: Option<(u64, f64, f64)>,
    pairs: Vec<(f64, f64)>,
    /// Tells the blocks that brought sound that had waited, and those told.
    arrivals: Arrivals,
    waited: Vec<Waited>,
    /// Whether the sound comes at the computer's pace ([`waited::paced`]).
    paced: bool,
}

impl ClockTracker {
    pub fn new(sample_rate: u32) -> ClockTracker {
        ClockTracker {
            fs: sample_rate as f64,
            frames: 0,
            best: None,
            pairs: Vec::new(),
            arrivals: Arrivals::new(sample_rate),
            waited: Vec::new(),
            paced: false,
        }
    }

    /// The input timed, by its id ([`crate::capture::InputDevice::id`]).
    pub fn of_input(self, id: Option<&str>) -> ClockTracker {
        let paced = waited::paced(id);
        ClockTracker { paced, ..self }
    }

    /// Add a block of `samples` frames that arrived at `at` (its last
    /// sample's arrival).
    pub fn push(&mut self, samples: usize, at: SystemTime) {
        if self.paced && self.frames == 0 {
            let block_s = samples as f64 / self.fs;
            self.waited = vec![Waited {
                audio_s: 0.0,
                block_s,
            }];
        }
        self.frames += samples as u64;
        let Ok(t) = at.duration_since(UNIX_EPOCH) else {
            return;
        };
        let audio = self.frames as f64 / self.fs;
        let sys = t.as_secs_f64();
        if self.arrivals.push(samples as u64, audio - sys) {
            self.waited.push(Waited {
                audio_s: audio,
                block_s: samples as f64 / self.fs,
            });
        }
        let bucket = (audio / TRACK_BUCKET_S) as u64;
        match self.best {
            Some((b, a, s)) if b == bucket => {
                if sys - audio < s - a {
                    self.best = Some((bucket, audio, sys));
                }
            }
            Some((_, a, s)) => {
                self.pairs.push((a, s));
                self.best = Some((bucket, audio, sys));
            }
            None => self.best = Some((bucket, audio, sys)),
        }
    }

    /// How long the input is to be timed for before its clock is known.
    pub fn needed_s(&self) -> f64 {
        match self.paced {
            true => PACED_MEASURE_S,
            false => MEASURE_S,
        }
    }

    /// Seconds of audio counted so far.
    pub fn audio_s(&self) -> f64 {
        self.frames as f64 / self.fs
    }

    /// The fit so far; `None` until there are a few seconds of entries. A
    /// step under [`breaks::MIN_GAP_S`] isn't looked for while the sound
    /// still comes (#4040).
    pub fn fit(&self) -> Option<ClockFit> {
        ClockFit::fit_at(&self.pairs, &[], &[], false, &self.waited, false).ok()
    }
}

fn is_time_name(c: &str) -> bool {
    ["unix_s", "unix", "time_s", "epoch", "ntp_s", "time"].contains(&c)
        || c.ends_with("_ns")
        || c.ends_with("_ms")
}

fn is_audio_name(c: &str) -> bool {
    [
        "audio_s",
        "audio_seconds",
        "frames",
        "samples",
        "frame",
        "sample",
    ]
    .contains(&c)
        || c.starts_with("bytes")
}

/// The sound card's error read from the USB lines in the first
/// `usbclock::MAX_DURATION_S` of the sound of `files`, a take's parts in
/// order, as `analyze` reads one; `None` when the recording has none.
/// Each part, and each break the take's `session.json` lists inside one,
/// is an unbroken stretch read on its own ([`crate::usbclock::measure_parts`],
/// Norm 156 on #2991). With a clock log, pass its `ppm` to
/// [`ClockFit::rate_from_usb`].
pub fn usb_lines(
    files: &[std::path::PathBuf],
) -> Result<Option<crate::usbclock::UsbClock>, String> {
    let Some(first) = files.first() else {
        return Ok(None);
    };
    let named = |f: &std::path::Path, e: &dyn std::fmt::Display| format!("{}: {e}", f.display());
    let fs = crate::audio::info(first)
        .map_err(|e| named(first, &e))?
        .sample_rate;
    let keep = (crate::usbclock::MAX_DURATION_S * fs as f64) as usize;
    // Only the first `keep` samples are measured, so only they are decoded.
    let mut x: Vec<f32> = Vec::new();
    let mut lens: Vec<usize> = Vec::new();
    for f in files {
        if x.len() >= keep {
            break;
        }
        let (from, left) = (x.len(), keep - x.len());
        crate::audio::stream_head(f, left, 1 << 16, |b| x.extend_from_slice(b))
            .map_err(|e| named(f, &e))?;
        x.truncate(keep);
        lens.push(x.len() - from);
    }
    let paths: Vec<&std::path::Path> = files.iter().map(|f| f.as_path()).collect();
    let cuts = usb_cuts(&paths, &lens, fs);
    Ok(crate::usbclock::measure_parts(
        &crate::usbclock::split_at(&x, &cuts),
        fs,
    ))
}

/// Where the sound of a saved take's `files`, decoded to `lens` samples
/// each in order, is cut for its USB lines (#2991, Norm 156): at the
/// start of each file after the first, and at each break the take's
/// `session.json` lists ([`crate::breaks::of_files`]), at its audio
/// second's sample. Only cuts inside the first
/// [`crate::usbclock::MAX_DURATION_S`] of sound, in order. The one rule
/// [`usb_lines`] and a take kept as its analysis from its files
/// ([`crate::analysis_take::measure`]) cut by. The lengths are those
/// decoded, not a header's, which a FLAC may leave out.
pub fn usb_cuts(files: &[&std::path::Path], lens: &[usize], fs: u32) -> Vec<usize> {
    let keep = (crate::usbclock::MAX_DURATION_S * fs as f64) as usize;
    let starts = lens.iter().scan(0usize, |end, &n| {
        let start = *end;
        *end += n;
        Some(start)
    });
    let mut cuts: Vec<usize> = starts
        .chain(crate::breaks::listed_cuts(files, fs))
        .filter(|&c| c > 0 && c < keep)
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts
}

/// Parse a clock log: one entry per line, CSV or whitespace-separated,
/// `#` comments, with an optional header naming the columns. Other lines
/// that aren't all numbers (a note from the logger) are skipped.
///
/// - Audio position: `audio_s` (seconds), `frames` or `samples`, or
///   `bytes` (of audio data, `bytes_per_frame` to a frame).
/// - System time: `unix_s`, `unix`, `time_s` or `epoch` (seconds), or a
///   name ending in `_ns` or `_ms` for nanoseconds or milliseconds.
///
/// Without a header, the time column is the one that looks like a Unix
/// time (seconds, milliseconds or nanoseconds, told apart by size), the
/// audio column is the other one, and its unit (seconds, frames or bytes)
/// is the one that makes it advance at one second per second. Only the
/// slope of the mapping matters, so a constant offset in the audio count
/// (a file header, a pipe buffer) does no harm.
pub fn parse_log(
    text: &str,
    sample_rate: u32,
    bytes_per_frame: u32,
) -> Result<Vec<(f64, f64)>, String> {
    let fs = sample_rate as f64;
    let (header, rows) = read_rows(text);
    // One entry is enough where a header names the columns, as a take
    // stopped after its first block has (#3958); guessing them takes two.
    let least = if header.is_some() { 1 } else { 2 };
    if rows.len() < least {
        return Err(format!("{} entries; need at least {least}", rows.len()));
    }
    let width = rows.iter().map(|r| r.len()).min().unwrap_or(0);
    let (ai, ascale, ti, tscale) = if let Some(h) = &header {
        columns_named(h, fs, bytes_per_frame)?
    } else {
        columns_guessed(&rows, width, sample_rate, bytes_per_frame)?
    };
    if ai >= width || ti >= width {
        return Err("a row is missing a column".into());
    }
    Ok(rows
        .iter()
        .map(|r| (r[ai] * ascale, r[ti] * tscale))
        .collect())
}

/// A log's (audio column, its scale to seconds, time column, its scale to
/// seconds).
type Columns = (usize, f64, usize, f64);

/// A log's all-number rows, and its header if one names a time and an
/// audio column before the first row. Blank lines, `#` comments and other
/// notes are skipped.
fn read_rows(text: &str) -> (Option<Vec<String>>, Vec<Vec<f64>>) {
    let mut header: Option<Vec<String>> = None;
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cells: Vec<&str> = line
            .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .filter(|c| !c.is_empty())
            .collect();
        let nums: Vec<Option<f64>> = cells.iter().map(|c| c.parse::<f64>().ok()).collect();
        if nums.iter().any(|v| v.is_none()) {
            // A header names a time and an audio column; any other line
            // that isn't all numbers (a note the logger wrote) is skipped.
            let names: Vec<String> = cells.iter().map(|c| c.to_ascii_lowercase()).collect();
            if header.is_none()
                && rows.is_empty()
                && names.iter().any(|c| is_time_name(c))
                && names.iter().any(|c| is_audio_name(c))
            {
                header = Some(names);
            }
            continue;
        }
        rows.push(nums.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect());
    }
    (header, rows)
}

/// The scale that takes a time column to seconds, from the size of its
/// first value.
fn time_scale(v: &[f64]) -> Option<f64> {
    let x = v[0].abs();
    if (1e8..1e11).contains(&x) {
        Some(1.0)
    } else if (1e11..1e14).contains(&x) {
        Some(1e-3)
    } else if (1e17..1e20).contains(&x) {
        Some(1e-9)
    } else {
        None
    }
}

/// The (audio column, its scale, time column, its scale) a header names.
fn columns_named(h: &[String], fs: f64, bytes_per_frame: u32) -> Result<Columns, String> {
    let find = |pred: &dyn Fn(&str) -> bool| h.iter().position(|c| pred(c));
    let ti = find(&|c| is_time_name(c))
        .ok_or_else(|| format!("header has no time column: {}", h.join(",")))?;
    let tscale = if h[ti].ends_with("_ns") {
        1e-9
    } else if h[ti].ends_with("_ms") {
        1e-3
    } else {
        1.0
    };
    let (ai, ascale) = if let Some(i) = find(&|c| c == "audio_s" || c == "audio_seconds") {
        (i, 1.0)
    } else if let Some(i) = find(&|c| ["frames", "samples", "frame", "sample"].contains(&c)) {
        (i, 1.0 / fs)
    } else if let Some(i) = find(&|c| c.starts_with("bytes")) {
        (i, 1.0 / (fs * bytes_per_frame as f64))
    } else {
        return Err(format!(
            "header has no audio column (audio_s, frames or bytes): {}",
            h.join(",")
        ));
    };
    Ok((ai, ascale, ti, tscale))
}

/// The (audio column, its scale, time column, its scale) of a log without
/// a header: the time column looks like a Unix time, and the audio column's
/// unit is the one that makes it advance at one second per second.
fn columns_guessed(
    rows: &[Vec<f64>],
    width: usize,
    sample_rate: u32,
    bytes_per_frame: u32,
) -> Result<Columns, String> {
    let fs = sample_rate as f64;
    let col = |i: usize| -> Vec<f64> { rows.iter().map(|r| r[i]).collect() };
    if width < 2 {
        return Err("need two columns: system time and audio position".into());
    }
    let ti = (0..width)
        .find(|&i| time_scale(&col(i)).is_some())
        .ok_or("no column looks like a Unix time")?;
    let tscale = time_scale(&col(ti)).unwrap_or(1.0);
    let ai = (0..width)
        .find(|&i| i != ti)
        .ok_or("no audio position column")?;
    let (a, t) = (col(ai), col(ti));
    let (a0, a1) = (a[0], a[a.len() - 1]);
    let dt = (t[t.len() - 1] - t[0]) * tscale;
    if dt <= 0.0 {
        return Err("times do not increase".into());
    }
    // The median step, so a pause in the log (time jumps, audio does
    // not) doesn't hide the unit.
    let mut steps: Vec<f64> = a
        .windows(2)
        .zip(t.windows(2))
        .filter(|(_, tw)| tw[1] > tw[0])
        .map(|(aw, tw)| (aw[1] - aw[0]) / ((tw[1] - tw[0]) * tscale))
        .collect();
    let per_s = if steps.is_empty() {
        (a1 - a0) / dt
    } else {
        median(&mut steps)
    };
    let ascale = [1.0, fs, fs * bytes_per_frame as f64]
        .into_iter()
        .map(|u| (u, (per_s / u).ln().abs()))
        .filter(|c| c.1.is_finite() && c.1 < 0.05)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|c| 1.0 / c.0)
        .ok_or_else(|| {
            format!("audio column advances {per_s:.1} per second: not seconds, frames or bytes at {sample_rate} Hz")
        })?;
    Ok((ai, ascale, ti, tscale))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock's error in words is at the clock's place, 0.1 ppm,
    /// whatever its ± (#1470), so the same clock kept and timed reads
    /// alike; one that rounds to zero says so with no way (#1271).
    #[test]
    fn a_clocks_words_are_at_its_place() {
        assert_eq!(ppm_words(0.84, Some(0.06)), "0.8 ppm fast");
        assert_eq!(ppm_words(-20.24, Some(0.3)), "20.2 ppm slow");
        assert_eq!(ppm_words(-12.3, None), "12.3 ppm slow");
        assert_eq!(ppm_words(12.3, Some(0.0)), "12.3 ppm fast");
        assert_eq!(ppm_words(0.8401, Some(0.0004)), "0.8 ppm fast");
        assert_eq!(ppm_words(-0.01, None), "0.0 ppm");
        assert_eq!(ppm_words(0.04, Some(0.06)), "0.0 ppm");
        assert_eq!(ppm_words(0.06, Some(0.06)), "0.1 ppm fast");
    }

    /// A fast card makes uncorrected rates read slow, and the words say
    /// both ways the same in every surface (#1881).
    #[test]
    fn card_error_words_name_the_way() {
        assert_eq!(
            card_error_words(12.3, None, "the computer's clock"),
            "sound card 12.3 ppm fast against the computer's clock, so uncorrected rates read 1.1 s/d slow"
        );
        assert_eq!(
            card_error_words(-20.24, Some(0.3), "true time"),
            "sound card 20.2 ppm slow against true time, so uncorrected rates read 1.7 s/d fast"
        );
        assert_eq!(
            card_error_words(0.04, None, "the computer's clock"),
            "sound card 0.0 ppm against the computer's clock, which leaves rates as they read"
        );
    }

    /// Two measures of one clock are apart by no less than either is
    /// sure of: their errors add in squares, and a typed-in one adds none.
    #[test]
    fn a_gap_between_two_clocks_is_as_sure_as_both() {
        let both = gap_sd(Some(0.3), Some(0.4)).unwrap();
        assert!((both - 0.5).abs() < 1e-12, "{both}");
        assert_eq!(gap_sd(Some(0.06), None), Some(0.06));
        assert_eq!(gap_sd(None, Some(0.2)), Some(0.2));
        assert_eq!(gap_sd(None, None), None);
        assert_eq!(gap_sd(Some(f64::NAN), Some(0.0)), None);
    }

    /// The clock's sign and scale, defined once (#657): one second of a
    /// card `ppm` fast is exactly 1 − ppm·1e-6 true seconds, and a log or
    /// USB lines from a card 20 ppm fast read +20.
    #[test]
    fn a_fast_card_reads_positive_and_its_scale_is_exact() {
        for ppm in [-50.0, 0.0, 50.0] {
            assert_eq!(card_scale(ppm), 1.0 - ppm * 1e-6);
            assert!((ppm_of_scale(card_scale(ppm)) - ppm).abs() < 1e-9);
            assert!((rate_error_s_per_day(ppm) + ppm * 0.0864).abs() < 1e-12);
        }
        // A fast card's second is short: a watch read on it reads slow.
        assert!(rate_error_s_per_day(50.0) < 0.0);
        let pairs: Vec<(f64, f64)> = (0..=60)
            .map(|i| {
                let audio = i as f64 * 60.0;
                (audio, 1.7e9 + audio * (1.0 - 20e-6))
            })
            .collect();
        let fit = ClockFit::new(&pairs).unwrap();
        assert!((fit.ppm - 20.0).abs() < 1e-3, "{}", fit.ppm);
        assert!((fit.rate_error_s_per_day + 1.728).abs() < 1e-3);
        // A watch 5 s/d fast on true time reads 5 − 1.728 on the card, and
        // is corrected back to 5.
        let heard = (1.0 + 5.0 / 86400.0) * (1.0 - 20e-6) * 86400.0 - 86400.0;
        let back = crate::clockstore::correct_rate(heard, fit.ppm);
        assert!((back - 5.0).abs() < 1e-3, "{back}");
    }
    use crate::synth::Rng;

    #[test]
    fn recovers_a_slow_sound_card() {
        // The sound card runs 20 ppm slow; timestamps have 2 ms of jitter
        // and one entry was logged 400 ms late.
        let mut rng = Rng::new(4);
        let mut pairs: Vec<(f64, f64)> = (0..120)
            .map(|i| {
                let audio = i as f64 * 60.0;
                (audio, 1.7e9 + audio * (1.0 + 20e-6) + 0.002 * rng.normal())
            })
            .collect();
        pairs[50].1 += 0.4;
        let fit = ClockFit::new(&pairs).unwrap();
        assert!((fit.ppm + 20.0).abs() < 0.5, "{}", fit.ppm);
        assert_eq!(fit.rejected, 1);
        assert!((fit.rate_error_s_per_day - 1.728).abs() < 0.05);
        assert!(fit.ppm_sd > 0.0 && fit.ppm_sd < 0.2, "{}", fit.ppm_sd);
        assert!((fit.map(3600.0) - 3600.0 * (1.0 + 20e-6)).abs() < 0.002);
        assert!(!fit.tracks_drift);
    }

    /// `n` entries `every` audio seconds from a card `ppm` fast, with
    /// `jitter_s` of timestamp noise, and a pause of `pause_s` after entry
    /// `pause_after` (none when 0).
    fn noisy_log(
        n: usize,
        every: f64,
        ppm: f64,
        jitter_s: f64,
        pause_after: usize,
        pause_s: f64,
        seed: u64,
    ) -> Vec<(f64, f64)> {
        let mut rng = Rng::new(seed);
        (0..n)
            .map(|i| {
                let audio = i as f64 * every;
                let gap = if pause_after > 0 && i > pause_after {
                    pause_s
                } else {
                    0.0
                };
                let noise = jitter_s * rng.normal();
                (audio, 1.7e9 + audio * card_scale(ppm) + gap + noise)
            })
            .collect()
    }

    /// A made-up log of a card 20 ppm slow, an entry every 10 s
    /// taken up to 30 ms late, one in 100 much later, and the system time
    /// `step_s` ahead from `at_s` on.
    fn stepped_log(span_s: f64, step_s: f64, at_s: f64, seed: u64) -> Vec<Entry> {
        let mut rng = Rng::new(seed);
        (0..=(span_s / 10.0) as usize)
            .map(|i| {
                let audio = i as f64 * 10.0;
                let spike = if rng.next_f64() < 0.01 { 0.2 } else { 0.0 };
                let late = 0.03 * rng.next_f64() + spike;
                let step = if audio >= at_s { step_s } else { 0.0 };
                (audio, 1.7e9 + audio * card_scale(-20.0) + step + late)
            })
            .collect()
    }

    #[test]
    fn a_late_line_near_a_pause_is_covered_by_the_fits_sd() {
        // #3611: a perfect card, an hour, 2 ms of jitter, a pause or the
        // system clock set back at 30 min, and one late line. Read as much
        // as 17.7 ± 0.9 ppm out.
        for step_s in [100.0, -100.0] {
            for (late_s, at_min) in [
                (0.0, 25.0),
                (2.0, 10.0),
                (2.0, 25.0),
                (2.0, 29.17),
                (0.5, 29.17),
            ] {
                let mut pairs = noisy_log(361, 10.0, 0.0, 0.002, 180, step_s, 3);
                pairs[(at_min * 6.0) as usize].1 += late_s;
                let fit = ClockFit::for_rates(&pairs).unwrap();
                let what = format!("{step_s} s, {late_s} s late at {at_min} min");
                assert!(fit.corrects(), "{what}");
                assert!(
                    fit.ppm.abs() < 3.0 * fit.ppm_sd,
                    "{what}: {} ± {}",
                    fit.ppm,
                    fit.ppm_sd
                );
            }
        }
    }

    #[test]
    fn late_lines_near_a_pause_do_not_move_the_rate() {
        // A 60 s pause at 15 min of 40: the late lines were left out only
        // once each side's offset was set with them, up to 13 ppm out.
        for seed in 1..=100 {
            let fit = ClockFit::new(&stepped_log(2400.0, 60.0, 900.0, seed)).unwrap();
            assert_eq!(fit.breaks.len(), 1);
            assert!((fit.ppm + 20.0).abs() < 5.0, "seed {seed}: {}", fit.ppm);
        }
    }

    #[test]
    fn a_step_too_small_for_a_break_does_not_bend_the_rate() {
        // #4040: 40 minutes with a step at 15 min. Fitted across, 0.49 s
        // read hundreds of ppm.
        for seed in 1..=20 {
            for step_s in [0.0, 0.49, 0.1, -0.2] {
                let pairs = stepped_log(2400.0, step_s, 900.0, seed);
                let fit = ClockFit::new(&pairs).unwrap();
                let what = format!("seed {seed}, step {step_s}: {fit:?}");
                assert!((fit.ppm + 20.0).abs() < 5.0, "{what}");
                // Up, sound may be missing there: a break. The system clock
                // set back is none.
                assert_eq!(fit.breaks.len(), (step_s > 0.0) as usize, "{what}");
                for b in &fit.breaks {
                    assert!((b.audio_s - 900.0).abs() <= 60.0, "{what}");
                    assert!((b.gap_s - step_s).abs() < 0.03, "{what}");
                }
            }
        }
        // While the sound still comes, it isn't looked for.
        let mut live = ClockTracker::new(48_000);
        live.pairs = stepped_log(2400.0, 0.3, 900.0, 1);
        assert!(live.fit().unwrap().breaks.is_empty());
    }

    #[test]
    fn a_short_log_shows_no_small_step() {
        // #4215: a made-up microphone that ran slow and caught up in jumps.
        // With one of them cut, the rest read 471 ± 7 ppm.
        let log = [
            (0.0, -66.7),
            (0.0, -133.2),
            (1.9, -67.5),
            (2.5, -67.2),
            (12.1, -63.0),
            (26.6, -123.1),
            (40.6, -114.0),
            (42.6, -115.4),
            (52.4, -111.0),
            (62.2, -106.8),
            (72.3, -102.5),
            (82.3, -96.0),
            (93.6, -90.0),
            (93.7, -90.0),
            (102.3, -86.4),
            (112.3, -81.9),
            (122.3, -77.8),
            (132.3, -72.9),
            (150.7, -128.4),
            (158.9, -60.5),
        ];
        let pairs = log.map(|(x, ms)| (x, 1.79e9 + x + ms / 1000.0));
        let fit = ClockFit::for_rates(&pairs).unwrap();
        assert!(!fit.corrects() && fit.breaks.is_empty(), "{fit:?}");
        // 0.2 s lost at the middle, either side of the shortest log.
        for (n, found) in [(48, false), (50, true)] {
            for seed in 1..=20 {
                let pairs = noisy_log(n, 10.0, -20.0, 0.001, n / 2, 0.2, seed);
                let fit = ClockFit::new(&pairs).unwrap();
                let what = format!("{n} lines, seed {seed}: {fit:?}");
                assert_eq!(fit.breaks.len(), usize::from(found), "{what}");
                assert!(!found || (fit.ppm + 20.0).abs() < 5.0, "{what}");
            }
        }
    }

    #[test]
    fn a_gap_is_no_error_of_the_card() {
        // A 60 s pause at the end of a 2 s window, in it, at its start and
        // outside it, and a second break beside it (#4098).
        let mut fit = ClockFit::new(&noisy_log(60, 10.0, -20.0, 0.0, 30, 60.0, 1)).unwrap();
        fit.place_breaks(&[Break {
            audio_s: 306.125,
            gap_s: 60.0,
        }]);
        assert_eq!(fit.breaks[0].audio_s, 306.125);
        for beside in [false, true] {
            if beside {
                fit.breaks.push(Break {
                    audio_s: 307.0,
                    gap_s: 5.0,
                });
            }
            for from in [304.125, 305.0, 306.125, 100.0] {
                let ppm = fit.ppm_over(from, from + 2.0);
                assert!((ppm + 20.0).abs() < 0.1, "from {from}: {ppm}");
            }
            assert!((fit.correct_rate(5.0, 304.125, 306.125) - 3.272).abs() < 0.01);
        }
    }

    #[test]
    fn a_window_beside_a_pause_follows_a_drifting_card() {
        // Six hours, the card's error going from 0 to -20 ppm, with 60 s
        // paused half way.
        let span = 21_600.0;
        let pairs: Vec<Entry> = (0..=2160)
            .map(|i| {
                let x = i as f64 * 10.0;
                let gap = if x > 10_800.0 { 60.0 } else { 0.0 };
                (x, 1.7e9 + x + 20e-6 * x * x / (2.0 * span) + gap)
            })
            .collect();
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.tracks_drift);
        let paused = fit.breaks[0].audio_s;
        for (from, to) in [
            (5400.0, 5402.0),
            (paused - 2.0, paused),
            (paused, paused + 2.0),
            (16_200.0, 16_202.0),
        ] {
            let ppm = fit.ppm_over(from, to);
            assert!((ppm + 20.0 * from / span).abs() < 1.0, "{from}: {ppm}");
        }
    }

    #[test]
    fn a_wide_scatter_shows_no_small_step() {
        // Ten minutes with lines up to 0.1 s late.
        for seed in 1..=40 {
            let mut rng = Rng::new(seed);
            let pairs: Vec<Entry> = (0..60)
                .map(|i| {
                    (
                        i as f64 * 10.0,
                        1.7e9 + i as f64 * 10.0 + 0.1 * rng.next_f64(),
                    )
                })
                .collect();
            let fit = ClockFit::new(&pairs).unwrap();
            assert!(fit.breaks.is_empty(), "seed {seed}: {:?}", fit.breaks);
        }
    }

    #[test]
    fn a_step_under_30_ms_is_none() {
        let at = |step_s| ClockFit::new(&noisy_log(241, 10.0, -20.0, 0.001, 90, step_s, 1));
        assert!(at(0.02).unwrap().breaks.is_empty());
        assert_eq!(at(0.04).unwrap().breaks.len(), 1);
    }

    #[test]
    fn a_system_clock_set_slowly_is_no_step() {
        // 0.1 s over six minutes of twenty, as time services do it.
        let mut pairs = noisy_log(120, 10.0, -20.0, 0.001, 0, 0.0, 1);
        for q in &mut pairs {
            q.1 += 0.1 * ((q.0 - 480.0) / 360.0).clamp(0.0, 1.0);
        }
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.breaks.is_empty(), "{:?}", fit.breaks);
    }

    #[test]
    fn a_listed_pause_keeps_the_small_step_elsewhere() {
        // 0.3 s lost with nothing told at 15 min, 0.02 s listed at 30 min.
        let mut fit = ClockFit::new(&stepped_log(2400.0, 0.3, 900.0, 1)).unwrap();
        fit.place_breaks(&[Break {
            audio_s: 1800.0,
            gap_s: 0.02,
        }]);
        assert_eq!(fit.breaks.len(), 2, "{:?}", fit.breaks);
        assert!((fit.breaks[0].gap_s - 0.3).abs() < 0.03, "{:?}", fit.breaks);
    }

    #[test]
    fn late_lines_near_a_pause_do_not_move_its_length() {
        let fit = ClockFit::new(&stepped_log(2400.0, 60.0, 900.0, 1)).unwrap();
        assert!(
            (fit.breaks[0].gap_s - 60.0).abs() < 0.01,
            "{:?}",
            fit.breaks
        );
    }

    #[test]
    fn a_card_that_drifts_smoothly_gains_no_step() {
        // Seven hours, 1 to 20 ppm of drift one way or there and back, with
        // from almost no jitter to 30 ms.
        for ppm in [1.0, 5.0, 20.0] {
            for (there_and_back, jitter_s) in
                [(false, 1e-4), (false, 0.03), (true, 1e-4), (true, 0.03)]
            {
                let mut rng = Rng::new(5);
                let span = 25_200.0;
                let pairs: Vec<Entry> = (0..=2520)
                    .map(|i| {
                        let (x, u) = (i as f64 * 10.0, i as f64 / 2520.0);
                        let turn = std::f64::consts::TAU;
                        let bend = if there_and_back {
                            (1.0 - (turn * u).cos()) / turn
                        } else {
                            u * u / 2.0
                        };
                        let late = jitter_s * rng.next_f64();
                        (x, 1.7e9 + x + ppm * 1e-6 * span * bend + late)
                    })
                    .collect();
                let fit = ClockFit::new(&pairs).unwrap();
                let what = format!("{ppm} ppm, {there_and_back}, {jitter_s}");
                assert!(fit.breaks.is_empty(), "{what}: {:?}", fit.breaks);
                assert!(fit.residual_ms < 1000.0 * ppm * 1e-6 * span, "{what}");
            }
        }
    }

    #[test]
    fn a_log_that_jumps_back_every_few_minutes_has_no_one_step() {
        // As corpus take ym42_DD_30min's: a line a minute, each some 17 ms
        // later than the last, back by 0.1 s every 7 or 8.
        let ms = [
            0, 13, 29, 43, 56, 71, 85, 101, -6, 16, 36, 52, 69, 85, 101, 119, 11, 28, 44, 59, 79,
            93, 111, 130, 22, 38, 54, 72, 90,
        ];
        let pairs: Vec<Entry> = (0..29)
            .map(|i| {
                (
                    60.0 * i as f64,
                    1.79e9 + 60.0 * i as f64 + ms[i] as f64 / 1e3,
                )
            })
            .collect();
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.breaks.is_empty());
        assert!((fit.ppm + 26.0).abs() < 1.0, "{}", fit.ppm);
    }

    #[test]
    fn a_small_step_the_log_shows_is_moved_to_its_listed_break() {
        // 0.2 s lost at 300 s, found by the log and listed: one break, at
        // the listed second.
        let mut fit = ClockFit::new(&short_pause_log(30)).unwrap();
        assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
        assert!((fit.ppm + 20.0).abs() < 0.1, "ppm {}", fit.ppm);
        for _ in 0..2 {
            fit.place_breaks(&[Break {
                audio_s: 300.0,
                gap_s: 0.2,
            }]);
            assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
            assert!((fit.breaks[0].audio_s - 300.0).abs() < 1e-9);
            assert!((fit.breaks[0].gap_s - 0.2).abs() < 1e-3);
            assert!((fit.ppm + 20.0).abs() < 0.1, "ppm {}", fit.ppm);
        }
    }

    /// A card 20 ppm slow, logged every 10 s, stopped and resumed at 300 s
    /// with 0.2 s lost, and `after` lines from there on.
    fn short_pause_log(after: usize) -> Vec<Entry> {
        let k = 1.0 + 20e-6;
        let before = (0..=30).map(|i| (i as f64 * 10.0, 0.0));
        let after = (0..after).map(|i| (300.01 + i as f64 * 10.0, 0.2));
        before
            .chain(after)
            .map(|(a, off)| (a, 1.79e9 + a * k + off))
            .collect()
    }

    #[test]
    fn a_short_noisy_log_leaves_the_rate_as_heard() {
        // As on a 42 s take: 6 entries with tens of ms of jitter, from a
        // card 6 ppm slow. The line through them is hundreds of ppm out.
        let pairs = noisy_log(6, 8.4, -6.0, 0.027, 0, 0.0, 7);
        let measured = ClockFit::of_take(&pairs).unwrap();
        assert!(measured.ppm_sd > 100.0, "{}", measured.ppm_sd);
        let fit = ClockFit::for_rates(&pairs).unwrap();
        assert!(!fit.corrects());
        assert_eq!(fit.ppm, 0.0);
        assert_eq!(fit.rate_error_s_per_day, 0.0);
        assert!((fit.map(40.0) - fit.map(10.0) - 30.0).abs() < 1e-9);
        let w = fit.withheld.unwrap();
        assert_eq!(w.reason, "few_entries");
        assert_eq!((w.points, w.ppm), (4, measured.ppm));
        assert!(
            w.note()
                .starts_with("the clock log's 4 entries over 25 s measure the sound card at "),
            "{}",
            w.note()
        );
        // Too few entries for their scatter to say how sure the line is:
        // the figure at the clock's place, with no ± (#1470).
        assert!(
            w.note().contains(&format!(
                "at {} ppm;",
                crate::figure_text::signed_text(w.ppm, crate::figure_text::base_digits::CLOCK)
            )) && !w.note().contains('±'),
            "{}",
            w.note()
        );
        let json = serde_json::to_value(&fit).unwrap();
        assert_eq!(json["withheld"]["reason"], "few_entries");
        assert_eq!(json["ppm"], 0.0);

        // Enough entries, but over two minutes they measure the error only
        // to over a hundred ppm.
        let fit = ClockFit::for_rates(&noisy_log(15, 10.0, -6.0, 0.027, 0, 0.0, 8)).unwrap();
        let w = fit.withheld.unwrap();
        assert_eq!(w.reason, "unsure");
        assert!(w.ppm_sd > MAX_SD_PPM, "{w:?}");
        // Its figure and ± are at the clock's place (#1470).
        assert!(
            w.note()
                .contains(&format!("at {} ppm;", ppm_pm_text(w.ppm, Some(w.ppm_sd)))),
            "{}",
            w.note()
        );
    }

    #[test]
    fn a_real_42_s_log_is_withheld() {
        // A 42 s take's log, captured at 48 kHz in 2048-frame callbacks.
        let log = "# system time (Unix seconds) against audio frames captured
unix_s,frames
1792994589.844721787,2048
1792994599.845988770,483328
1792994609.852497827,962560
1792994619.870397431,1443840
1792994629.899871926,1925120
1792994631.826017210,2017280
";
        let pairs = parse_log(log, 48000, 4).unwrap();
        let fit = ClockFit::for_rates(&pairs).unwrap();
        assert_eq!(fit.rate_error_s_per_day, 0.0);
        let w = fit.withheld.unwrap();
        assert_eq!(w.reason, "few_entries");
        assert!(w.ppm_sd > w.ppm.abs(), "{w:?}");
    }

    #[test]
    fn unsure_says_what_for_rates_would_withhold() {
        let short = ClockFit::of_take(&noisy_log(6, 8.4, -6.0, 0.027, 0, 0.0, 7)).unwrap();
        assert_eq!(short.unsure().unwrap().reason, "few_entries");
        assert_eq!(
            short.unsure(),
            ClockFit::for_rates(&noisy_log(6, 8.4, -6.0, 0.027, 0, 0.0, 7))
                .unwrap()
                .withheld
        );
        let long = ClockFit::new(&noisy_log(361, 10.0, -6.0, 0.002, 0, 0.0, 9)).unwrap();
        assert!(long.unsure().is_none());
        assert!(ClockFit::fixed(-20.0, 60.0).unsure().is_none());
    }

    #[test]
    fn a_long_log_corrects_the_rate() {
        // An hour of entries every 10 s, 2 ms of jitter: the 6 ppm is
        // measured to about 0.1 ppm and applied.
        let pairs = noisy_log(361, 10.0, -6.0, 0.002, 0, 0.0, 9);
        let fit = ClockFit::for_rates(&pairs).unwrap();
        assert!(fit.corrects());
        assert!(fit.withheld.is_none());
        assert!((fit.ppm + 6.0).abs() < 0.5, "{}", fit.ppm);
        assert!(serde_json::to_value(&fit)
            .unwrap()
            .get("withheld")
            .is_none());
        // Half an hour of entries a minute apart with 34 ms of jitter, as
        // the corpus's 30 min takes have: measured to about 13 ppm, applied.
        let fit = ClockFit::for_rates(&noisy_log(30, 60.0, -22.0, 0.034, 0, 0.0, 12)).unwrap();
        assert!(fit.corrects(), "{:?}", fit.withheld);
        assert!(
            fit.ppm_sd > 5.0 && fit.ppm_sd < MAX_SD_PPM,
            "{}",
            fit.ppm_sd
        );
        // A well-measured card close to right is applied too.
        let fit = ClockFit::for_rates(&noisy_log(361, 10.0, -0.3, 0.002, 0, 0.0, 10)).unwrap();
        assert!(fit.corrects(), "{:?}", fit.withheld);
    }

    /// `stretches` stretches of `per` entries 10 s apart with `jitter_s`
    /// of timestamp noise from a card that is right, each after the first
    /// following a pause of `pause_s` (audio runs straight on).
    fn paused_log(
        stretches: usize,
        per: usize,
        jitter_s: f64,
        pause_s: f64,
        seed: u64,
    ) -> Vec<(f64, f64)> {
        let mut rng = Rng::new(seed);
        (0..stretches * per)
            .map(|i| {
                let audio = i as f64 * 10.0;
                let gap = (i / per) as f64 * pause_s;
                (audio, 1.7e9 + audio + gap + jitter_s * rng.normal())
            })
            .collect()
    }

    #[test]
    fn pauses_widen_the_standard_error() {
        // A Positions Test's log: six 2 min stretches, an entry every 10 s
        // with 2 ms of jitter, pauses between them. Each stretch's offset is
        // fitted, so only the scatter within each stretch measures the
        // card: about 6 ppm, where a log as long without pauses measures it
        // to about 1 ppm. Over 300 logs from a card that is right, the
        // reported standard error matches the scatter of what was measured.
        for pause_s in [30.0, 600.0] {
            let fits: Vec<ClockFit> = (0..300)
                .map(|seed| ClockFit::new(&paused_log(6, 13, 0.002, pause_s, seed)).unwrap())
                .collect();
            assert!(fits.iter().all(|f| f.breaks.len() == 5));
            let n = fits.len() as f64;
            let scatter = (fits.iter().map(|f| f.ppm * f.ppm).sum::<f64>() / n).sqrt();
            let sd = fits.iter().map(|f| f.ppm_sd).sum::<f64>() / n;
            assert!(
                (scatter - 6.0).abs() < 1.0,
                "{pause_s} s pauses: scatter {scatter}"
            );
            assert!(
                (sd / scatter - 1.0).abs() < 0.15,
                "{pause_s} s pauses: SE {sd}, scatter {scatter}"
            );
        }
        let unbroken = ClockFit::new(&paused_log(6, 13, 0.002, 0.0, 1)).unwrap();
        assert!(unbroken.breaks.is_empty());
        assert!(unbroken.ppm_sd < 1.5, "{}", unbroken.ppm_sd);
    }

    #[test]
    fn a_withheld_correction_keeps_the_pause() {
        // 15 noisy entries with a 30 s pause after the 8th: no correction,
        // but the audio after the pause still maps 30 s later.
        let pairs = noisy_log(15, 10.0, -6.0, 0.027, 7, 30.0, 11);
        let mut fit = ClockFit::for_rates(&pairs).unwrap();
        assert!(!fit.corrects());
        assert_eq!(fit.breaks.len(), 1);
        let across = fit.map(120.0) - fit.map(60.0);
        assert!((across - 90.0).abs() < 0.1, "{across}");
        // Placing a listed break refits: still withheld.
        fit.place_breaks(&[Break {
            audio_s: 30.0,
            gap_s: 0.2,
        }]);
        assert!(!fit.corrects());
        assert_eq!(fit.ppm, 0.0);
        assert!((fit.map(50.0) - fit.map(40.0) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_fit_made_again_after_a_break_is_the_one_judged() {
        // 20 entries over 190 s on a card that is right, and a listed break
        // of no known length at 95 s (#3404). With 4 ms of jitter one line
        // through them is known to under 20 ppm, but the two halves apart
        // are not: nothing is corrected.
        let cut = [Break {
            audio_s: 95.0,
            gap_s: 0.0,
        }];
        let pairs = noisy_log(20, 10.0, 0.0, 0.004, 0, 0.0, 3);
        let mut fit = ClockFit::for_rates(&pairs).unwrap();
        assert!(fit.corrects(), "{fit:?}");
        let mut measured = ClockFit::of_take(&pairs).unwrap();
        fit.place_breaks(&cut);
        measured.place_breaks(&cut);
        assert!(!fit.corrects(), "{fit:?}");
        assert_eq!(fit.ppm, 0.0);
        let w = fit.withheld.unwrap();
        assert_eq!(w.reason, UNSURE);
        assert!(w.ppm_sd > MAX_SD_PPM, "{w:?}");
        // A fit that only measures still says what it measured.
        assert!(measured.withheld.is_none());
        assert_eq!(measured.unsure(), Some(w));
        // The USB lines' rate stays theirs.
        let mut usb = ClockFit::for_rates(&pairs).unwrap();
        usb.rate_from_usb(-12.0);
        usb.place_breaks(&cut);
        assert!(usb.corrects());
        assert_eq!(usb.ppm, -12.0);
        assert_eq!(usb.withheld.unwrap().reason, "usb_lines");

        // The other way: a 0.2 s step at 165 s, too near the end for the
        // log to show it ([`small_step`]), leaves the first line unsure,
        // and with the break listed there, of its own length or of none
        // known, the log measures its card 20 ppm slow.
        let stepped = noisy_log(20, 10.0, -20.0, 0.0001, 16, 0.2, 3);
        for gap_s in [0.0, 0.2] {
            let mut fit = ClockFit::for_rates(&stepped).unwrap();
            assert_eq!(fit.withheld.unwrap().reason, UNSURE);
            fit.place_breaks(&[Break {
                audio_s: 165.0,
                gap_s,
            }]);
            assert!(fit.withheld.is_none(), "gap {gap_s}: {fit:?}");
            assert!((fit.ppm + 20.0).abs() < 5.0, "gap {gap_s}: {fit:?}");
        }
    }

    #[test]
    fn a_log_in_two_groups_keeps_all_its_entries() {
        // Entries every 60 s; `late` says how late each was written, on top
        // of 0.2 ms of scatter.
        let log = |late: fn(usize) -> f64| -> Vec<(f64, f64)> {
            (0..20)
                .map(|i| {
                    let x = 60.0 * i as f64;
                    let scatter = 0.0002 * ((i * 7) % 5) as f64;
                    (x, x + late(i) + scatter)
                })
                .collect()
        };
        // Nine of twenty 80 ms late, in no order: two groups, so no entry
        // is an outlier and the ± is the whole log's.
        let two = |i: usize| if (i * 9) % 20 < 9 { 0.080 } else { 0.0 };
        let fit = ClockFit::for_rates(&log(two)).unwrap();
        let withheld = fit.withheld.expect("not withheld");
        assert_eq!(withheld.points, 18);
        assert!(withheld.ppm_sd > 20.0, "{}", withheld.ppm_sd);
        // Three late of twenty are dropped as before.
        let few = |i: usize| if i % 7 == 3 { 0.080 } else { 0.0 };
        let fit = ClockFit::for_rates(&log(few)).unwrap();
        assert_eq!((fit.points, fit.rejected), (15, 3));
        assert!(fit.corrects() && fit.ppm.abs() < 1.0, "{}", fit.ppm);
    }

    /// A known correction takes the rate from a log that can't correct, and
    /// from no other: judged on the last fit, whichever way a break listed
    /// sent it, with the log's own pause kept as it was (#3623).
    #[test]
    fn a_known_correction_rates_a_withheld_log() {
        let known = -20.0;
        let cut_at = |audio_s, gap_s| [Break { audio_s, gap_s }];
        let cut = |gap_s| cut_at(95.0, gap_s);
        // Withheld from the first: ten seconds apart, 27 ms of jitter, and
        // a pause of 30 s.
        let short = noisy_log(12, 10.0, 0.0, 0.027, 5, 30.0, 7);
        let mut fit = ClockFit::for_rates(&short).unwrap();
        let alone = fit.clone();
        assert!(!alone.corrects());
        fit.or_correction(known);
        assert!(fit.corrects());
        assert_eq!((fit.ppm, fit.ppm_sd), (known, 0.0));
        assert_eq!(fit.withheld, alone.withheld);
        assert_eq!(fit.breaks, alone.breaks);
        assert_eq!(fit.sources_disagree(), None);
        let run = |f: &ClockFit| f.map(40.0) - f.map(10.0);
        assert!((run(&fit) - 30.0 * card_scale(known)).abs() < 1e-9);
        assert!((run(&alone) - 30.0).abs() < 1e-9);

        // Passing at first, and withheld once the listed break is in.
        let pairs = noisy_log(20, 10.0, 0.0, 0.004, 0, 0.0, 3);
        let mut fit = ClockFit::for_rates(&pairs).unwrap();
        let ppm = fit.ppm;
        fit.or_correction(known);
        assert_eq!((fit.ppm, fit.withheld), (ppm, None), "a good log wins");
        fit.place_breaks(&cut(0.0));
        assert_eq!(fit.withheld.unwrap().reason, UNSURE);
        assert!(fit.corrects());
        assert_eq!(fit.ppm, known);

        // Withheld at first, by a step too near the end for the log to show
        // it, and passing once it is in: the log's own.
        let stepped = noisy_log(20, 10.0, 15.0, 0.0001, 16, 0.2, 3);
        let mut fit = ClockFit::for_rates(&stepped).unwrap();
        fit.or_correction(known);
        assert_eq!(fit.ppm, known);
        fit.place_breaks(&cut_at(165.0, 0.2));
        assert!(fit.withheld.is_none(), "{fit:?}");
        assert!((fit.ppm - 15.0).abs() < 5.0, "{fit:?}");

        // The USB lines keep the rate, whichever is told first.
        for lines_first in [true, false] {
            let mut fit = ClockFit::for_rates(&short).unwrap();
            if lines_first {
                fit.rate_from_usb(12.0);
                fit.or_correction(known);
            } else {
                fit.or_correction(known);
                fit.rate_from_usb(12.0);
            }
            fit.place_breaks(&cut(0.0));
            assert_eq!(fit.ppm, 12.0);
            assert_eq!(fit.withheld.unwrap().reason, "usb_lines");
        }
    }

    #[test]
    fn usb_lines_read_a_parts_lines_as_they_were_read_before() {
        // 40 s of quiet noise and three lines a card 20 ppm slow hears,
        // saved as a 16-bit part: the lines read off the part are those of
        // its decoded sound, and stay what they were.
        let fs = 48000u32;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut samples: Vec<f32> = (0..fs as usize * 40)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.02
            })
            .collect();
        for (f, a) in [(5000.0, 0.002), (6000.0, 0.003), (7000.0, 0.002)] {
            let f = f * (1.0 + 20e-6);
            for (i, v) in samples.iter_mut().enumerate() {
                *v += (a * (2.0 * std::f64::consts::PI * f * i as f64 / fs as f64).sin()) as f32;
            }
        }
        let dir = std::env::temp_dir().join(format!("tg-usb-lines-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("take-001.wav");
        let sound = crate::audio::Audio {
            samples,
            sample_rate: fs,
        };
        crate::audio::write_wav(&part, &sound).unwrap();
        let read = usb_lines(std::slice::from_ref(&part))
            .unwrap()
            .expect("lines found");
        let decoded = crate::audio::load(&part).unwrap();
        assert_eq!(Some(read), crate::usbclock::measure(&decoded.samples, fs));
        // As main read them before decoding stopped at the budget (#726),
        // ppm fast since #657.
        assert_eq!(
            (read.ppm, read.lines, read.spread_ppm),
            (-20.00130185628095, 3, 0.007482800956921665)
        );
        assert_eq!(usb_lines(&[]), Ok(None));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn usb_lines_and_a_good_log_that_disagree_say_so_with_both_figures() {
        // An exact log, an entry a minute for half an hour, with the card
        // 20 ppm slow; USB lines put it 100 ppm off that (another
        // computer's USB clock), or within 5 ppm of it.
        let exact = noisy_log(31, 60.0, -20.0, 0.0, 0, 0.0, 1);
        let rated = |pairs: &[(f64, f64)], usb: f64| {
            let mut fit = ClockFit::for_rates(pairs).unwrap();
            fit.rate_from_usb(usb);
            fit
        };
        let fit = rated(&exact, -120.0);
        let d = fit.sources_disagree().expect("100 ppm apart");
        assert_eq!(d.usb_ppm, -120.0);
        assert!((d.log_ppm + 20.0).abs() < 1e-3, "{}", d.log_ppm);
        assert!(d.log_ppm_sd < 1e-3, "{}", d.log_ppm_sd);
        assert_eq!(
            d.note(),
            "the USB lines measure the sound card at -120.0 ppm and the clock log at -20.0 ± 0.1 ppm; the rates are corrected by the USB lines"
        );
        // The correction is the USB lines' all the same.
        assert_eq!(fit.ppm, -120.0);
        assert!(fit.corrects());
        // Lines and log that agree, to within 5 ppm: nothing said.
        assert_eq!(rated(&exact, -24.0).sources_disagree(), None);
        assert_eq!(rated(&exact, -16.0).sources_disagree(), None);
        // A log that would not correct on its own says nothing either way:
        // too few entries, or too unsure.
        assert_eq!(rated(&exact[..9], -120.0).sources_disagree(), None);
        let unsure = noisy_log(15, 10.0, -6.0, 0.027, 0, 0.0, 8);
        assert!(!ClockFit::for_rates(&unsure).unwrap().corrects());
        assert_eq!(rated(&unsure, -120.0).sources_disagree(), None);
        // A half-hour log an entry a minute with 34 ms of jitter measures
        // the card to about 13 ppm: USB lines 16 ppm off it are within its
        // scatter, 40 ppm off are not.
        let half_hour = noisy_log(30, 60.0, -22.0, 0.034, 0, 0.0, 12);
        let log = ClockFit::for_rates(&half_hour).unwrap();
        assert!(log.corrects() && log.ppm_sd > 8.0, "{}", log.ppm_sd);
        assert_eq!(rated(&half_hour, log.ppm + 16.0).sources_disagree(), None);
        assert!(rated(&half_hour, log.ppm + 40.0)
            .sources_disagree()
            .is_some());
        // Nor does a log that corrects, with no USB lines.
        assert_eq!(
            ClockFit::for_rates(&exact).unwrap().sources_disagree(),
            None
        );
    }

    #[test]
    fn usb_lines_set_the_rate_and_the_log_keeps_its_pause() {
        // A withheld log (15 noisy entries, a 30 s pause after the 8th):
        // the USB lines' card 19.5 ppm slow sets the rate, the pause stays.
        let pairs = noisy_log(15, 10.0, -6.0, 0.027, 7, 30.0, 11);
        let mut fit = ClockFit::for_rates(&pairs).unwrap();
        let log = fit.withheld.unwrap();
        fit.rate_from_usb(-19.5);
        assert!(fit.corrects());
        assert_eq!(fit.ppm, -19.5);
        assert_eq!(fit.rate_error_s_per_day, rate_error_s_per_day(-19.5));
        assert_eq!(fit.breaks.len(), 1);
        let w = fit.withheld.unwrap();
        assert_eq!(w.reason, "usb_lines");
        assert_eq!((w.ppm, w.points), (log.ppm, log.points));
        assert!(
            w.note()
                .ends_with("; not applied, as the recording's USB lines measure it instead"),
            "{}",
            w.note()
        );
        let across = fit.map(120.0) - fit.map(60.0);
        assert!((across - (90.0 + 60.0 * 19.5e-6)).abs() < 0.1, "{across}");
        assert!((fit.map(50.0) - fit.map(40.0) - 10.0 * (1.0 + 19.5e-6)).abs() < 1e-9);
        // A refit for a listed break keeps the USB rate.
        fit.place_breaks(&[Break {
            audio_s: 30.0,
            gap_s: 0.2,
        }]);
        assert!(fit.corrects());
        assert_eq!(fit.ppm, -19.5);
        assert_eq!(fit.withheld.unwrap().reason, "usb_lines");
        assert!((fit.map(50.0) - fit.map(40.0) - 10.0 * (1.0 + 19.5e-6)).abs() < 1e-9);

        // A log that would correct on its own gives way too: an hour
        // measured 6 ppm slow, the lines 19.5 ppm slow.
        let mut fit = ClockFit::for_rates(&noisy_log(361, 10.0, -6.0, 0.002, 0, 0.0, 9)).unwrap();
        fit.rate_from_usb(-19.5);
        assert!(fit.corrects());
        assert_eq!(fit.ppm, -19.5);
        assert!((fit.withheld.unwrap().ppm + 6.0).abs() < 0.5);
        let json = serde_json::to_value(&fit).unwrap();
        assert_eq!(json["withheld"]["reason"], "usb_lines");
    }

    #[test]
    fn follows_drift_on_long_runs() {
        // 24 h with the error drifting from 10 to 30 ppm.
        let pairs: Vec<(f64, f64)> = (0..1440)
            .map(|i| {
                // True time is the integral of 1 + (10 + 20 t / 86400) 1e-6.
                let a = i as f64 * 60.0;
                (a, a + 1e-6 * (10.0 * a + 10.0 * a * a / 86400.0))
            })
            .collect();
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.tracks_drift);
        assert!(fit.residual_ms < 1.0, "{}", fit.residual_ms);
        let want = |a: f64| a + 1e-6 * (10.0 * a + 10.0 * a * a / 86400.0);
        assert!((fit.map(43200.0) - want(43200.0)).abs() < 0.005);
    }

    /// A first entry dropped as late leaves the knots spanning the kept
    /// entries alone, from the first kept to the last: the mapping runs on
    /// past the last entry along the last two knots, as the sound outlasts
    /// the log by a block or two.
    #[test]
    fn the_knots_run_from_the_first_kept_entry_to_the_last() {
        // 5 h at 20 ppm, an entry a minute; the first 0.2 s late, so it is
        // left out and the kept entries start 60 s in. 60 s plus 30 turns
        // of 600 s ends on a knot.
        let k = 1.0 + 20e-6;
        let mut pairs: Vec<(f64, f64)> = (0..=301)
            .map(|i| {
                let a = i as f64 * 60.0;
                (a, a * k)
            })
            .collect();
        pairs[0].1 += 0.2;
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.tracks_drift);
        let end = pairs[pairs.len() - 1].0;
        assert_eq!(end - 60.0, 30.0 * 600.0);
        for a in [end - 30.0, end, end + 30.0] {
            let got = fit.map(a) - fit.map(60.0);
            assert!((got - (a - 60.0) * k).abs() < 1e-3, "{a}: {got}");
        }
    }

    #[test]
    fn sparse_entries_over_40_hours_keep_one_line() {
        // Entries every 2.5 hours over a 40 h run are too sparse for any
        // local fit (three entries within an hour): the run falls back to
        // the one straight line instead of failing.
        let k = 1.0 + 21.11e-6;
        let pairs: Vec<(f64, f64)> = (0..=16)
            .map(|i| {
                let a = i as f64 * 9000.0;
                (a, a * k)
            })
            .collect();
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.breaks.is_empty());
        assert!((fit.ppm + 21.11).abs() < 1e-6, "{}", fit.ppm);
        for a in [0.0, 8100.0, 72_000.0, 144_000.0, 144_600.0] {
            assert!((fit.map(a) - a * k).abs() < 1e-6, "{a}");
        }
    }

    #[test]
    fn a_fixed_correction_holds_over_40_hours() {
        let d = 40.0 * 3600.0;
        let k = 1.0 + 21.11e-6;
        let fit = ClockFit::fixed(-21.11, d);
        assert!(fit.breaks.is_empty() && !fit.tracks_drift);
        assert!((fit.rate_error_s_per_day - 21.11e-6 * 86400.0).abs() < 1e-9);
        for a in [0.0, 8100.0, d / 2.0, d, d + 600.0] {
            assert!((fit.map(a) - a * k).abs() < 1e-6, "{a}");
        }
        // Over two hours it matches the fit of the same three entries.
        let short =
            ClockFit::new(&[(0.0, 0.0), (3600.0, 3600.0 * k), (7200.0, 7200.0 * k)]).unwrap();
        let fixed = ClockFit::fixed(-21.11, 7200.0);
        assert!((short.ppm - fixed.ppm).abs() < 1e-6);
        assert!((short.map(5000.0) - fixed.map(5000.0)).abs() < 1e-9);
    }

    #[test]
    fn a_tracker_sees_through_late_blocks() {
        // A card 20 ppm slow delivering 10 ms blocks, each arriving 2 to 40
        // ms late (never early), for 20 minutes.
        let mut rng = Rng::new(7);
        let mut tr = ClockTracker::new(48_000);
        let start = UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
        for i in 1..=120_000u64 {
            let audio = i as f64 * 0.01;
            let late = 0.002 + 0.038 * rng.next_f64();
            let at = start + std::time::Duration::from_secs_f64(audio * (1.0 + 20e-6) + late);
            tr.push(480, at);
        }
        let fit = tr.fit().expect("fit");
        assert!((fit.ppm + 20.0).abs() < 0.3, "{} ppm", fit.ppm);
        assert!(fit.ppm_sd < 0.3, "{} ppm sd", fit.ppm_sd);
        assert!((tr.audio_s() - 1200.0).abs() < 1e-9);
    }

    #[test]
    fn parses_frames_and_unix() {
        let text = "# clock log\nunix_s,frames\n1759948294.5,0\n1759948354.5,2880000\n";
        let p = parse_log(text, 48000, 2).unwrap();
        assert_eq!(p, vec![(0.0, 1759948294.5), (60.0, 1759948354.5)]);
    }

    #[test]
    fn guesses_nanoseconds_and_bytes_without_a_header() {
        // System time in ns, then bytes of 16-bit mono at 48 kHz, plus a
        // 44-byte header counted in.
        let text = "1791484354282000000 5760044\n1791484414282100000 11520044\n1791484474282000000 17280044\n";
        let p = parse_log(text, 48000, 2).unwrap();
        assert!((p[1].0 - p[0].0 - 60.0).abs() < 1e-9);
        assert!((p[1].1 - p[0].1 - 60.0001).abs() < 1e-6);
        let fit = ClockFit::new(&p).unwrap();
        assert!(fit.ppm.abs() < 2.0, "{}", fit.ppm);
    }

    #[test]
    fn skips_a_note_line_and_reads_fractional_seconds() {
        // As written by the 2-hour capture's logger.
        let text = "arecord_start_utc 2026-10-08T18:31:34.281846890Z pid 2748966\n\
                    1791484294.286333874 44\n\
                    1791484354.301726276 5760044\n\
                    1791484414.300000000 11520044\n";
        let p = parse_log(text, 48000, 2).unwrap();
        assert_eq!(p.len(), 3);
        assert!((p[1].0 - p[0].0 - 60.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_an_audio_column_of_unknown_unit() {
        let text = "1791484354 1000\n1791484414 2000\n";
        assert!(parse_log(text, 48000, 2).is_err());
    }

    #[test]
    fn refuses_an_audio_time_past_any_recording() {
        // Ten good lines and one whose audio time is 1e20 s: fitted, the
        // drift knots 600 s apart never reached it.
        let mut pairs: Vec<(f64, f64)> = (0..10)
            .map(|i| (i as f64 * 60.0, 1.79e9 + i as f64 * 60.0))
            .collect();
        pairs.push((1e20, 1_790_000_013.0));
        assert!(matches!(
            ClockFit::new(&pairs),
            Err(ClockError::TooLong(s)) if s > MAX_SPAN_S
        ));
        let err = ClockFit::new(&pairs).unwrap_err().to_string();
        assert!(err.contains("31 days"), "{err}");
    }

    #[test]
    fn rejects_a_log_whose_times_run_backwards() {
        let text = "1791484414 5760044\n1791484354 11520044\n";
        let err = parse_log(text, 48000, 2).unwrap_err().to_string();
        assert!(err.contains("times do not increase"), "{err}");
    }

    #[test]
    fn a_pause_is_a_gap_not_a_clock_error() {
        // A card 20 ppm slow, logged every 5 s for 10 min, paused for 60 s
        // after 5 min: audio runs straight on, system time jumps. Fitted
        // across, the jump read as about 646,000 ppm.
        let k = 1.0 + 20e-6;
        let pairs: Vec<(f64, f64)> = (0..=120)
            .map(|i| {
                let a = i as f64 * 5.0;
                (a, 1.79e9 + a * k + if a >= 300.0 { 60.0 } else { 0.0 })
            })
            .collect();
        let fit = ClockFit::new(&pairs).unwrap();
        assert!((fit.ppm + 20.0).abs() < 0.1, "ppm {}", fit.ppm);
        assert_eq!(fit.breaks.len(), 1);
        assert!((fit.breaks[0].audio_s - 300.0).abs() < 1e-9);
        assert!(
            (fit.breaks[0].gap_s - 60.0).abs() < 1e-3,
            "{:?}",
            fit.breaks
        );
        assert!((fit.map(200.0) - 200.0 * k).abs() < 1e-3);
        assert!((fit.map(400.0) - (400.0 * k + 60.0)).abs() < 1e-3);
    }

    /// A log with a pause after every entry, as three lines a minute apart
    /// with 60 s and then 120 s of system time between them that the sound
    /// didn't hear: no stretch has two entries to fit an offset to, so each
    /// is brought down by the gaps before it, added up, and the card reads
    /// right with each break its own gap (#1417).
    #[test]
    fn a_pause_after_every_entry_takes_out_the_gaps_added_up() {
        let pairs = [(0.0, 1.7e9), (60.0, 1.7e9 + 120.0), (120.0, 1.7e9 + 300.0)];
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.ppm.abs() < 1e-3, "ppm {}", fit.ppm);
        let gaps: Vec<f64> = fit.breaks.iter().map(|b| b.gap_s).collect();
        assert_eq!(gaps.len(), 2, "{:?}", fit.breaks);
        assert!(
            (gaps[0] - 60.0).abs() < 1e-6 && (gaps[1] - 120.0).abs() < 1e-6,
            "{gaps:?}"
        );
        assert!((fit.map(120.0) - fit.map(0.0) - 300.0).abs() < 1e-6);
    }

    #[test]
    fn a_listed_break_moves_the_logs_break_back() {
        // Logged every 10 s as the recorder does: paused at 303 s for 60 s,
        // the first entry after the resume one 1 s block later, at 304 s.
        let mut pairs: Vec<(f64, f64)> = (0..=30)
            .map(|i| (i as f64 * 10.0, 1.79e9 + i as f64 * 10.0))
            .collect();
        pairs.extend((0..30).map(|i| {
            let a = 304.0 + i as f64 * 10.0;
            (a, 1.79e9 + a + 60.0)
        }));
        let mut fit = ClockFit::new(&pairs).unwrap();
        assert!((fit.breaks[0].audio_s - 304.0).abs() < 1e-9);
        assert!((fit.map(303.5) - 303.5).abs() < 1e-3);
        fit.place_breaks(&[
            Break {
                audio_s: 303.0,
                gap_s: 60.0,
            },
            // Too far back to be this break.
            Break {
                audio_s: 100.0,
                gap_s: 5.0,
            },
        ]);
        assert_eq!(fit.breaks.len(), 1);
        assert!((fit.breaks[0].audio_s - 303.0).abs() < 1e-9);
        assert!((fit.map(303.5) - 363.5).abs() < 1e-3, "{}", fit.map(303.5));
        assert!((fit.map(302.5) - 302.5).abs() < 1e-3);
        assert!((fit.map(400.0) - 460.0).abs() < 1e-3);
    }

    #[test]
    fn a_clock_step_after_a_resume_stays_where_the_log_puts_it() {
        // Paused at 300 s for 60 s (the recorder's line at the pause frame,
        // then the resume line 10 ms on), and the system clock set 7 s
        // forward 3 s later: only the pause takes the listed break.
        let mut pairs: Vec<(f64, f64)> = (0..=30)
            .map(|i| (i as f64 * 10.0, 1.79e9 + i as f64 * 10.0))
            .collect();
        pairs.push((300.01, 1.79e9 + 300.01 + 60.0));
        pairs.extend((0..30).map(|i| {
            let a = 303.01 + i as f64 * 10.0;
            (a, 1.79e9 + a + 67.0)
        }));
        let mut fit = ClockFit::new(&pairs).unwrap();
        // The pause's pair puts its break at the pause line; the 7 s step,
        // between lines 3 s apart, stays at the line after it.
        let at: Vec<f64> = fit.breaks.iter().map(|b| b.audio_s).collect();
        assert_eq!(at.len(), 2, "{at:?}");
        assert!((at[0] - 300.0).abs() < 1e-9 && (at[1] - 303.01).abs() < 1e-9);
        fit.place_breaks(&[Break {
            audio_s: 300.0,
            gap_s: 60.0,
        }]);
        assert!(
            (fit.breaks[0].audio_s - 300.0).abs() < 1e-9,
            "{:?}",
            fit.breaks
        );
        assert!(
            (fit.breaks[1].audio_s - 303.01).abs() < 1e-9,
            "{:?}",
            fit.breaks
        );
    }

    #[test]
    fn a_pause_the_log_alone_shows_breaks_at_the_pause_line() {
        // The recorder's pair at a 60 s pause at 300 s, with nothing
        // listed: its line for the last block before the pause, then its
        // line for the first 0.1 s block after the resume. The sound in
        // that block is resumed sound, so it maps after the gap.
        let k = 1.0 + 20e-6;
        let mut pairs: Vec<(f64, f64)> = (0..=30)
            .map(|i| (i as f64 * 10.0, 1.79e9 + i as f64 * 10.0 * k))
            .collect();
        pairs.extend((0..30).map(|i| {
            let a = 300.1 + i as f64 * 10.0;
            (a, 1.79e9 + a * k + 60.0)
        }));
        let fit = ClockFit::new(&pairs).unwrap();
        assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
        assert!(
            (fit.breaks[0].audio_s - 300.0).abs() < 1e-9,
            "{:?}",
            fit.breaks
        );
        assert!(
            (fit.breaks[0].gap_s - 60.0).abs() < 1e-3,
            "{:?}",
            fit.breaks
        );
        assert!((fit.map(300.05) - (300.05 * k + 60.0)).abs() < 1e-3);
        assert!((fit.map(299.95) - 299.95 * k).abs() < 1e-3);
        assert!((fit.ppm + 20.0).abs() < 0.1, "ppm {}", fit.ppm);
        // Listed at its frame, the same break is matched and stays put.
        let mut placed = fit.clone();
        placed.place_breaks(&[Break {
            audio_s: 300.0,
            gap_s: 60.0,
        }]);
        assert_eq!(placed.breaks, fit.breaks);
    }

    #[test]
    fn a_short_listed_pause_does_not_bend_the_rate() {
        // 0.2 s lost with only 3 lines after it: too small and too near the
        // end for the log alone to call a break, so fitted straight through
        // it bends the rate.
        let k = 1.0 + 20e-6;
        let pairs = short_pause_log(3);
        let mut fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.breaks.is_empty());
        assert!((fit.ppm + 20.0).abs() > 100.0, "ppm {}", fit.ppm);
        let bent = fit.fingerprint();
        fit.place_breaks(&[Break {
            audio_s: 300.0,
            gap_s: 0.2,
        }]);
        // Mapping otherwise, it is told apart from the bent fit (#1857).
        assert_ne!(fit.fingerprint(), bent);
        assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
        assert!((fit.breaks[0].audio_s - 300.0).abs() < 1e-9);
        assert!((fit.breaks[0].gap_s - 0.2).abs() < 1e-3, "{:?}", fit.breaks);
        assert!((fit.ppm + 20.0).abs() < 0.1, "ppm {}", fit.ppm);
        assert!((fit.map(200.0) - 200.0 * k).abs() < 1e-3);
        assert!((fit.map(315.0) - (315.0 * k + 0.2)).abs() < 1e-3);
        // A second placing finds nothing more to do.
        let again = fit.clone();
        fit.place_breaks(&[Break {
            audio_s: 300.0,
            gap_s: 0.2,
        }]);
        assert_eq!(fit.breaks, again.breaks);
        assert_eq!(fit.fingerprint(), again.fingerprint());
    }

    #[test]
    fn a_short_listed_pause_adds_no_other_break() {
        // As above, after a 60 s pause at 150 s that the log shows (the
        // line at the pause frame, then the resume line 10 ms on): the fit
        // made again keeps that break and adds only the short one.
        let k = 1.0 + 20e-6;
        let line = |a: f64, off: f64| (a, 1.79e9 + a * k + off);
        let mut pairs: Vec<(f64, f64)> = (0..=15).map(|i| line(i as f64 * 10.0, 0.0)).collect();
        pairs.extend((0..15).map(|i| line(150.01 + i as f64 * 10.0, 60.0)));
        pairs.push(line(300.0, 60.0));
        pairs.extend((0..3).map(|i| line(300.01 + i as f64 * 10.0, 60.2)));
        let mut fit = ClockFit::new(&pairs).unwrap();
        assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
        fit.place_breaks(&[
            Break {
                audio_s: 150.0,
                gap_s: 60.0,
            },
            Break {
                audio_s: 300.0,
                gap_s: 0.2,
            },
        ]);
        let at: Vec<f64> = fit.breaks.iter().map(|b| b.audio_s).collect();
        assert_eq!(at, [150.0, 300.0], "{:?}", fit.breaks);
        assert!((fit.breaks[1].gap_s - 0.2).abs() < 1e-3, "{:?}", fit.breaks);
        assert!((fit.ppm + 20.0).abs() < 0.1, "ppm {}", fit.ppm);
    }

    #[test]
    fn a_backlogs_cut_is_kept_unless_a_listed_break_is_that_cut() {
        // A 60 s gap at 150 s whose first line rose 0.3 s more than the
        // lines after it keep: a backlog, cut at 150.3 s. A listed break
        // at that second is that cut; another 0.3 s later is not, and
        // both are kept.
        let line = |a: f64, off: f64| (a, 1.79e9 + a + off);
        let mut pairs: Vec<(f64, f64)> = (0..=14).map(|i| line(i as f64 * 10.0, 0.0)).collect();
        pairs.push(line(150.0, 60.3));
        pairs.extend((0..15).map(|i| line(160.0 + i as f64 * 10.0, 60.0)));
        let gap = Break {
            audio_s: 150.0,
            gap_s: 60.0,
        };
        let cut_at = |audio_s: f64| Break {
            audio_s,
            gap_s: 0.0,
        };
        let at = |listed: Vec<Break>| -> Vec<f64> {
            let mut fit = ClockFit::new(&pairs).unwrap();
            let out = breaks::on_clock(listed, Some(&mut fit));
            out.iter()
                .map(|b| (b.audio_s * 1e3).round() / 1e3)
                .collect()
        };
        assert_eq!(at(vec![gap]), [150.0, 150.3]);
        assert_eq!(at(vec![gap, cut_at(150.3)]), [150.0, 150.3]);
        assert_eq!(at(vec![gap, cut_at(150.6)]), [150.0, 150.3, 150.6]);
    }

    #[test]
    fn a_short_listed_pause_far_from_a_log_line_is_one_break() {
        // As above, but paused at 293 s, 7 s before the next line: the
        // break the refit puts at that line is the listed one, at its own
        // second, not a second break beside it (#688).
        let k = 1.0 + 20e-6;
        let line = |a: f64, off: f64| (a, 1.79e9 + a * k + off);
        let mut pairs: Vec<(f64, f64)> = (0..=29).map(|i| line(i as f64 * 10.0, 0.0)).collect();
        pairs.extend((0..30).map(|i| line(300.0 + i as f64 * 10.0, 0.2)));
        let mut fit = ClockFit::new(&pairs).unwrap();
        let listed = vec![Break {
            audio_s: 293.0,
            gap_s: 0.0,
        }];
        let out = breaks::on_clock(listed, Some(&mut fit));
        let at: Vec<f64> = out.iter().map(|b| b.audio_s).collect();
        assert_eq!(at, [293.0], "{out:?}");
        assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
        assert!(
            (fit.breaks[0].audio_s - 293.0).abs() < 1e-9,
            "{:?}",
            fit.breaks
        );
        assert!((fit.ppm + 20.0).abs() < 0.1, "ppm {}", fit.ppm);
    }

    #[test]
    fn a_forced_break_never_runs_true_time_back() {
        // A near-instant stop and resume listed at 300 s, after which the
        // resume line and the 29 lines after it are all stamped 3 ms early:
        // the break forced there takes no gap below zero, the map never
        // steps back, and the rate is fitted without the step.
        let k = 1.0 + 20e-6;
        let line = |a: f64, off: f64| (a, 1.79e9 + a * k + off);
        let mut pairs: Vec<(f64, f64)> = (0..=30).map(|i| line(i as f64 * 10.0, 0.0)).collect();
        pairs.extend((0..30).map(|i| line(300.01 + i as f64 * 10.0, -0.003)));
        let mut fit = ClockFit::new(&pairs).unwrap();
        fit.place_breaks(&[Break {
            audio_s: 300.0,
            gap_s: 0.0,
        }]);
        assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
        assert!(fit.breaks[0].gap_s >= 0.0, "{:?}", fit.breaks);
        assert!(fit.map(300.0) >= fit.map(300.0 - 1e-6), "{:?}", fit.breaks);
        assert!((fit.ppm + 20.0).abs() < 0.5, "ppm {}", fit.ppm);
    }

    /// #3406's log: an hour, a line every 10 s, a card `ppm` fast, and the
    /// system clock set back for good halfway, by `back_s`.
    fn set_back(back_s: f64, ppm: f64) -> Vec<(f64, f64)> {
        (0..=360)
            .map(|i| {
                let a = i as f64 * 10.0;
                let back = if i >= 180 { back_s } else { 0.0 };
                (a, 1.79e9 + a * card_scale(ppm) - back)
            })
            .collect()
    }

    /// The system clock set back for good mid-take is its own offset in
    /// the fit, never card error, a break or negative time (#3406): half a
    /// second back read as 208 ppm. So is a step longer than the log.
    #[test]
    fn a_clock_set_back_is_not_card_error() {
        for (back_s, ppm) in [
            (0.5, 0.0),
            (0.6, 0.0),
            (0.6, 30.0),
            (0.6, -30.0),
            (86_400.0, 30.0),
        ] {
            let fit = ClockFit::for_rates(&set_back(back_s, ppm)).unwrap();
            let what = format!("{back_s} s at {ppm} ppm: {fit:?}");
            assert!(fit.withheld.is_none(), "{what}");
            assert!((fit.ppm - ppm).abs() < 0.01, "{what}");
            assert!(fit.residual_ms < 0.01 && fit.rejected == 0, "{what}");
            assert!(fit.breaks.is_empty() && fit.entry_before.is_empty());
            for a in [1790.0, 1800.0, 3600.0] {
                assert!((fit.map(a) - a * card_scale(ppm)).abs() < 1e-3, "{what}");
            }
        }
        // Set back twice, each step is its own.
        let mut pairs = set_back(0.6, 30.0);
        for q in &mut pairs[270..] {
            q.1 -= 0.7;
        }
        let fit = ClockFit::new(&pairs).unwrap();
        assert!((fit.ppm - 30.0).abs() < 0.01, "{fit:?}");
    }

    /// A step back is taken out beside a sleep before it or after it, and
    /// again when a listed short pause has the log fitted a second time.
    #[test]
    fn a_clock_set_back_leaves_a_pause_its_gap() {
        for woke in [120, 270] {
            let mut pairs = set_back(0.6, 30.0);
            for q in &mut pairs[woke..] {
                q.1 += 100.0;
            }
            let mut fit = ClockFit::new(&pairs).unwrap();
            let slept = |fit: &ClockFit| {
                let b = fit.breaks.iter().find(|b| b.gap_s > 50.0).unwrap();
                assert!((b.gap_s - 100.0).abs() < 1e-3, "{fit:?}");
                assert_eq!(b.audio_s, woke as f64 * 10.0);
                assert!((fit.ppm - 30.0).abs() < 0.01, "{fit:?}");
            };
            slept(&fit);
            assert_eq!(fit.breaks.len(), 1);
            fit.place_breaks(&[Break {
                audio_s: 2505.0,
                gap_s: 0.0,
            }]);
            slept(&fit);
            assert_eq!(fit.breaks.len(), 2, "{:?}", fit.breaks);
        }
        // Set back within a listed pause, it is that break's step alone.
        let pairs = set_back(0.6, 0.0);
        let found = breaks::from_clock_at(&pairs, &[1795.0]);
        assert_eq!(found.len(), 1);
        assert_eq!(breaks::steps_back(&pairs, &found), []);
    }

    /// The entries after a step back have their own offset, so the error
    /// is only as sure as the scatter within each stretch makes it.
    #[test]
    fn a_clock_set_back_widens_the_standard_error() {
        let mut pairs = noisy_log(40, 10.0, 0.0, 0.002, 0, 0.0, 3);
        for q in &mut pairs[20..] {
            q.1 -= 0.6;
        }
        let back = ClockFit::new(&pairs).unwrap();
        for q in &mut pairs[20..] {
            q.1 += 60.0;
        }
        let paused = ClockFit::new(&pairs).unwrap();
        let ratio = back.ppm_sd / paused.ppm_sd;
        assert!((ratio - 1.0).abs() < 1e-6, "{back:?} {paused:?}");
    }

    /// Entries that come in late and fall back are not the clock set back:
    /// a late one or two, one far later than the drain after it (too little
    /// of that rise is kept for a break), and a 60 s stall read 60, 50, …
    /// 0 s late (the entries after it pull its gap down).
    #[test]
    fn late_entries_falling_back_are_no_step_back() {
        for late in [
            &[0.8][..],
            &[0.8, 0.8],
            &[45.0, 6.5, 5.5, 4.5, 3.5, 2.5, 1.5, 0.5],
            &[60.0, 50.0, 40.0, 30.0, 20.0, 10.0],
        ] {
            let mut pairs = set_back(0.0, 0.0);
            for (q, l) in pairs[180..].iter_mut().zip(late) {
                q.1 += l;
            }
            let found = breaks::from_clock_at(&pairs, &[]);
            assert_eq!(breaks::steps_back(&pairs, &found), [], "{late:?}");
            let fit = ClockFit::new(&pairs).unwrap();
            let lost: f64 = fit.breaks.iter().map(|b| b.gap_s).sum();
            assert!(lost < 5.0, "{late:?}: {:?}", fit.breaks);
        }
        // A step back under the limit is none for a late entry before it,
        // and late entries after a longer one are one step still.
        let mut pairs = set_back(0.3, 0.0);
        pairs[179].1 += 0.3;
        assert_eq!(breaks::steps_back(&pairs, &[]), []);
        let mut pairs = set_back(100.0, 0.0);
        for (q, l) in pairs[180..].iter_mut().zip([40.0, 30.0, 20.0, 10.0]) {
            q.1 += l;
        }
        assert_eq!(breaks::steps_back(&pairs, &[]).len(), 1);
        let listed = breaks::from_clock_at(&pairs, &[1795.0]);
        assert_eq!(breaks::steps_back(&pairs, &listed), []);
        // Nor is a card's own drift, over a long run.
        let slow: Vec<(f64, f64)> = (0..5000)
            .map(|i| (i as f64 * 60.0, i as f64 * 60.0 * card_scale(150.0)))
            .collect();
        assert_eq!(breaks::steps_back(&slow, &[]), []);
    }

    /// A system time that stands still, or runs back all through, is no
    /// clock, and no run of steps back.
    #[test]
    fn a_system_time_that_does_not_run_on_is_no_clock() {
        for speed in [0.0, -1.0] {
            let pairs: Vec<(f64, f64)> = (0..60)
                .map(|i| (i as f64 * 10.0, 1.79e9 + i as f64 * 10.0 * speed))
                .collect();
            let e = ClockFit::new(&pairs).unwrap_err();
            assert_eq!(e, ClockError::NotIncreasing);
        }
    }

    #[test]
    fn a_late_timestamp_is_not_a_pause() {
        let mut pairs: Vec<(f64, f64)> = (0..=60).map(|i| (i as f64, 1.79e9 + i as f64)).collect();
        pairs[30].1 += 0.8;
        let fit = ClockFit::new(&pairs).unwrap();
        assert!(fit.breaks.is_empty(), "{:?}", fit.breaks);
        assert!(fit.ppm.abs() < 1.0, "ppm {}", fit.ppm);
    }

    #[test]
    fn known_steps_between_two_log_lines_keep_their_own_seconds() {
        // Two glitches 2 s apart between the log's lines at 50 s and 60 s,
        // each 0.1 s of sound lost and measured (#2605), on a card 20 ppm
        // slow: each is a break at its own second with its own gap, the
        // fit's rate is the card's, and true time adds each gap (#2613).
        let k = 1.0 + 20e-6;
        let step = |a: f64| 0.1 * [55.0, 57.0].iter().filter(|&&g| a > g).count() as f64;
        let pairs: Vec<(f64, f64)> = (0..=60)
            .map(|i| i as f64 * 10.0)
            .map(|a| (a, 1.79e9 + (a + step(a)) * k))
            .collect();
        let mut fit = ClockFit::for_rates(&pairs).unwrap();
        let listed = [55.0, 57.0].map(|audio_s| Break {
            audio_s,
            gap_s: 0.1 * k,
        });
        fit.place_breaks(&listed);
        assert!(fit.corrects(), "{fit:?}");
        assert!((fit.ppm + 20.0).abs() < 1e-3, "{fit:?}");
        let at: Vec<(f64, f64)> = fit.breaks.iter().map(|b| (b.audio_s, b.gap_s)).collect();
        assert_eq!(at, [(55.0, 0.1 * k), (57.0, 0.1 * k)]);
        let span = |a: f64, b: f64| fit.map(b) - fit.map(a);
        assert!((span(50.0, 60.0) - (10.0 + 0.2) * k).abs() < 1e-6);
        assert!((span(50.0, 56.0) - (6.0 + 0.1) * k).abs() < 1e-6);
    }

    #[test]
    fn a_known_step_and_a_cut_between_two_log_lines_keep_their_own_seconds() {
        // A glitch's 0.1 s measured at 55 s and a listed break of no known
        // length (an older take's glitch, or a cut) between the same two
        // log lines, after it and before it: the step stays at 55 s with
        // its gap, and the cut keeps its own second with none (Trevor 138).
        let k = 1.0 + 20e-6;
        let pairs: Vec<(f64, f64)> = (0..=60)
            .map(|i| i as f64 * 10.0)
            .map(|a| (a, 1.79e9 + (a + if a > 55.0 { 0.1 } else { 0.0 }) * k))
            .collect();
        for cut in [57.0, 53.0] {
            let mut fit = ClockFit::for_rates(&pairs).unwrap();
            let glitch = Break {
                audio_s: 55.0,
                gap_s: 0.1 * k,
            };
            let cut_break = Break {
                audio_s: cut,
                gap_s: 0.0,
            };
            fit.place_breaks(&[glitch, cut_break]);
            let mut want = [(55.0, 0.1 * k), (cut, 0.0)];
            want.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(fit.breaks.len(), 2, "cut {cut}: {:?}", fit.breaks);
            for (b, w) in fit.breaks.iter().zip(want) {
                assert_eq!(b.audio_s, w.0, "cut {cut}: {:?}", fit.breaks);
                assert!((b.gap_s - w.1).abs() < 1e-6, "cut {cut}: {:?}", fit.breaks);
            }
            assert!((fit.map(60.0) - fit.map(56.0) - 4.0 * k).abs() < 1e-6);
            assert!((fit.map(54.0) - fit.map(50.0) - 4.0 * k).abs() < 1e-6);
        }
    }
}
