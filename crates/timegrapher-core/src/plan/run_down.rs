//! A plan run's Cycle takes read as one run-down, from the wind to the
//! stop (#3272 step 3, #3437): the Power Reserve hours of each take placed
//! at their hours since the run's wind, and the isochronism of the takes
//! joined, position by position. Positions Tests and Dynamic Poises are
//! never read. Hugh 199 (where it shows) and Norm 246 (how it
//! is read), issuecomment-7829465348 and issuecomment-7829473529:
//!
//! - **Hours:** each take keeps its own grid, from its first beat on its
//!   own clock; an hour is placed with [`hours_since_wind`], so the real
//!   gaps between takes stay gaps and no hour spans two takes. A take
//!   whose wind isn't given is left out of the run's hours.
//! - **Isochronism:** every take at the run's beat rate is put on its own
//!   clock, its visits joined in time order ([`joined::join_parts`]),
//!   each seam a cut, and read per position
//!   ([`isochronism_by_position`]). A take at another rate is left out
//!   and named. The walk is never read over joined takes: their time
//!   between is taken out.
//! - **One wind:** only Cycles on one wind are joined, never over a Full
//!   Wind pause ([`read_steps`]; Norm 268 on #4789).

use super::{Plan, Run, RunDownPositions, Step};
use crate::breaks::Break;
use crate::clock::ClockFit;
use crate::figure_text::fixed_text;
use crate::position_names::PositionNames;
use crate::power_reserve::{self, Hour, Visit};
use crate::session::Manifest;
use crate::steadiness::{hours_since_wind, isochronism_by_position, Config, PositionIsochronism};
use crate::stream::BeatLog;
use crate::take_context::TakeContext;
use crate::{joined, take};
use std::path::{Path, PathBuf};

/// One step's take, as the run-down reads it.
pub struct Take {
    /// The step it is the take of, from 0.
    pub step: usize,
    pub log: BeatLog,
    pub breaks: Vec<Break>,
    pub clock: Option<ClockFit>,
    /// What it measured in each position: whole visits, audio seconds.
    pub visits: Vec<Visit>,
    /// Hours since the run's wind at the take's start, to the second
    /// where its results have it ([`start_wind_h`]); none where not given.
    pub wind_h: Option<f64>,
    /// Its Power Reserve hours, on its own grid; none where the Cycle was
    /// cut before its results were written.
    pub hours: Vec<Hour>,
    /// How many positions each of those hours is the mean of; none for a
    /// run in one ([`power_reserve::Results::mean_over`]).
    pub mean_over: Option<usize>,
    /// True hours from the take's start to its first beat, where its
    /// hours begin.
    pub first_beat_h: f64,
    /// Its power reserve, true seconds from the wind to its last beat
    /// ([`power_reserve::Results::reserve_s`]); none as its hours.
    pub reserve_s: Option<f64>,
}

/// One Power Reserve hour of the run, placed at its hours since the wind.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The step whose take it is.
    pub step: usize,
    pub from_h: f64,
    pub to_h: f64,
    /// What it is of, where the run's hours differ in it (#3748).
    pub of: Option<Of>,
    pub hour: Hour,
}

/// What a take's hours are of: one position, by its code, or the mean of
/// several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Of {
    One(String),
    Mean(usize),
}

impl Placed {
    /// Its row's words: "20.3–21.3 h", hours since the wind to a tenth,
    /// and what it is of where the run's hours differ, a position in
    /// `names`: "20.3–21.3 h · DU", "20.3–21.3 h · 6 positions";
    /// then whether it is only part of a round (#4637).
    pub fn label(&self, names: PositionNames) -> String {
        let part = match self.hour.part_round() {
            true => power_reserve::rounds::PART_ROUND,
            false => "",
        };
        let span = match self.hour.start_s {
            Some(_) => power_reserve::rounds::span_words(self.from_h, self.to_h),
            None => format!(
                "{}–{} h",
                fixed_text(self.from_h, 1),
                fixed_text(self.to_h, 1)
            ),
        };
        let of = match &self.of {
            None => return format!("{span}{part}"),
            Some(Of::One(code)) => power_reserve::cycle::codes_in(code, names),
            Some(Of::Mean(k)) => format!("{k} positions"),
        };
        format!("{span} \u{b7} {of}{part}")
    }
}

/// What `t`'s hours are of; none without hours, or a visit to name.
fn of(t: &Take) -> Option<Of> {
    t.hours.first()?;
    let one = || Some(Of::One(t.visits.first()?.position.clone()));
    t.mean_over.map(Of::Mean).or_else(one)
}

/// Whether the hours of `takes` are not all of the same: then each says
/// what it is of, and the caption doesn't (#3748).
fn hours_differ(takes: &[Take]) -> bool {
    let mut of = takes.iter().filter_map(of);
    of.next().is_some_and(|first| of.any(|o| o != first))
}

/// Every take's hours, placed at their hours since the wind and in time
/// order (Norm 246 (a)): the hour's start in true hours from its take's
/// start, the first beat's offset included, after the take's `wind_h`.
pub fn placed_hours(takes: &[Take]) -> Vec<Placed> {
    let differ = hours_differ(takes);
    let mut placed: Vec<Placed> = takes
        .iter()
        .flat_map(|t| {
            let of = of(t).filter(|_| differ);
            t.hours.iter().filter_map(move |h| {
                let start = t.first_beat_h + h.start_h();
                let from_h = hours_since_wind(t.wind_h, start)?;
                Some(Placed {
                    step: t.step,
                    from_h,
                    to_h: from_h + h.span_s / 3600.0,
                    of: of.clone(),
                    hour: h.clone(),
                })
            })
        })
        .collect();
    placed.sort_by(|a, b| a.from_h.total_cmp(&b.from_h));
    placed
}

/// The run's isochronism, position by position, and the steps left out
/// at another beat rate.
pub struct Isochronism {
    pub by_position: Vec<PositionIsochronism>,
    pub left_out: Vec<usize>,
}

/// The isochronism of `takes` read as one run at `bph` (Norm 246 (b)):
/// each take's visits joined on its own clock, a cut at every seam, read
/// per position; a take at another rate left out. The walk is dropped:
/// joined, its hours would be wrong.
pub fn isochronism(takes: &[Take], bph: u32) -> Isochronism {
    let (kept, left): (Vec<&Take>, Vec<&Take>) = takes.iter().partition(|t| t.log.bph == bph);
    // Each visit as the run reads it, less what the E-STOP held
    // ([`power_reserve::cycle::measured`], Norm 250 on #3295): each kept
    // piece a span of its own, in that visit's position.
    let pieces: Vec<Vec<(&str, (f64, f64))>> = kept
        .iter()
        .map(|t| {
            t.visits
                .iter()
                .flat_map(|v| {
                    power_reserve::cycle::measured(std::slice::from_ref(v), t.log.duration_s)
                        .into_iter()
                        .map(move |s| (v.position.as_str(), s))
                })
                .collect()
        })
        .collect();
    let spans: Vec<Vec<(f64, f64)>> = pieces
        .iter()
        .map(|p| p.iter().map(|(_, s)| *s).collect())
        .collect();
    let parts: Vec<joined::Part> = kept
        .iter()
        .zip(&spans)
        .map(|(t, s)| joined::Part {
            log: &t.log,
            spans: s,
            breaks: &t.breaks,
            clock: t.clock.as_ref(),
        })
        .collect();
    let left_out = left.iter().map(|t| t.step).collect();
    let Some(j) = joined::join_parts(&parts) else {
        return Isochronism {
            by_position: Vec::new(),
            left_out,
        };
    };
    // Each piece where its span landed: a visit measured from its start.
    let visits: Vec<Visit> = pieces
        .iter()
        .zip(&j.spans)
        .flat_map(|(p, landed)| p.iter().zip(landed))
        .filter_map(|((position, _), at)| {
            at.map(|(a, b)| Visit {
                position: (*position).to_string(),
                from_s: a,
                measure_from_s: a,
                to_s: Some(b),
                held: Vec::new(),
                left_out: None,
            })
        })
        .collect();
    let mut by_position =
        isochronism_by_position(&j.log, None, &j.breaks, &visits, &Config::default());
    for p in &mut by_position {
        p.walk = None;
    }
    Isochronism {
        by_position,
        left_out,
    }
}

/// The panes' caption for the run: "Run-down of Morning Check: 6 takes,
/// 41 h 12 min from the wind" (Hugh 199), the true seconds from the wind
/// ([`run_s`]) where the run gives them, as the power reserve words them
/// ([`power_reserve::run_text`]).
pub fn caption(plan: &str, takes: usize, from_wind_s: Option<f64>) -> String {
    let n = if takes == 1 {
        "1 take".to_string()
    } else {
        format!("{takes} takes")
    };
    match from_wind_s {
        Some(s) => format!(
            "Run-down of {plan}: {n}, {} from the wind",
            power_reserve::run_text(s)
        ),
        None => format!("Run-down of {plan}: {n}"),
    }
}

/// `caption` over the hours of `takes`, saying what they are the mean of
/// (#3430): "… · Mean of 6 positions"; as it stands where they are of one
/// position, or differ, when each hour says its own ([`Placed::label`]).
pub fn hours_caption(caption: &str, takes: &[Take]) -> String {
    let over = takes.iter().find_map(|t| t.mean_over);
    let same = over.filter(|_| !hours_differ(takes));
    power_reserve::rounds::titled(caption.to_string(), same)
}

/// The Power Reserve pane's line while the run-down of `plan` is read
/// (Hugh 199 on #3295).
pub fn reading(plan: &str) -> String {
    format!("Reading the run-down of {plan}\u{2026}")
}

/// The steps left out of the isochronism at another beat rate, in words:
/// "Step 3 is left out of the isochronism: its beat rate differs." None
/// when none is.
pub fn left_out_words(steps: &[usize]) -> Option<String> {
    steps_words(
        steps,
        "left out of the isochronism: its beat rate differs.",
        "left out of the isochronism: their beat rates differ.",
    )
}

/// The steps whose take is no longer in the watch's folder, in words.
fn gone_words(steps: &[usize]) -> Option<String> {
    steps_words(
        steps,
        "left out: its take is no longer here.",
        "left out: their takes are no longer here.",
    )
}

/// The steps whose take's folder holds a take that doesn't name the run and
/// the step (#3932), in words.
fn not_its_own_words(steps: &[usize]) -> Option<String> {
    steps_words(
        steps,
        "left out: the take filed under its name wasn't made by this step.",
        "left out: the takes filed under their names weren't made by these steps.",
    )
}

/// The steps cut short before the positions they turned through were kept
/// ([`turns`]), in words.
fn unplaced_words(steps: &[usize]) -> Option<String> {
    steps_words(
        steps,
        "left out: it was cut short before its positions were kept.",
        "left out: they were cut short before their positions were kept.",
    )
}

/// "Step 3 is `one`", or "Steps 2, 4 are `more`"; none for no step.
fn steps_words(steps: &[usize], one: &str, more: &str) -> Option<String> {
    let names: Vec<String> = steps.iter().map(|s| (s + 1).to_string()).collect();
    match names.as_slice() {
        [] => None,
        [n] => Some(format!("Step {n} is {one}")),
        _ => Some(format!("Steps {} are {more}", names.join(", "))),
    }
}

/// The run's true seconds from the wind to its last beat heard, never
/// rounded before they are worded (Norm 250 on #3295): the power
/// reserve `last_reserve_s` of the last take read
/// ([`power_reserve::Results::reserve_s`], whatever ended it), step
/// `last`'s; where it has no results, from the wind to that step's last
/// beat, else its end, else the run's Stop Plan, never to a later step's,
/// which isn't read (Norm 262 on #3496). None before any of these.
pub fn run_s(run: &Run, last: usize, last_reserve_s: Option<f64>) -> Option<f64> {
    if last_reserve_s.is_some() {
        return last_reserve_s;
    }
    let unix = |s: &Option<String>| s.as_deref().and_then(crate::full_wind::unix_of_utc);
    let (at, last) = (last, run.steps.get(last)?);
    let end = unix(&last.last_beat)
        .or_else(|| unix(&last.ended))
        .or_else(|| unix(&run.stopped))?;
    let s = end - run.wound_for(at);
    s.is_finite().then_some(s.max(0.0))
}

/// The steps of `run` with a take the run-down reads: each Cycle that
/// kept one, never a Positions Test or a Dynamic Poise (#3437), on one
/// wind: the latest with two or more, else the latest with any (Norm 268
/// on #4789).
pub fn read_steps(plan: &Plan, run: &Run) -> Vec<(usize, String)> {
    let kept = cycles_kept(plan, run);
    let of = |wind: usize| kept.iter().filter(move |(i, _)| run.wind_from(*i) == wind);
    let mut winds = kept.iter().rev().map(|(i, _)| run.wind_from(*i));
    let two = winds.clone().find(|&w| of(w).count() >= 2);
    let wind = two.or_else(|| winds.next());
    wind.map_or_else(Vec::new, |w| of(w).cloned().collect())
}

/// Every Cycle of `run` that kept a take, and the take's folder name.
fn cycles_kept(plan: &Plan, run: &Run) -> Vec<(usize, String)> {
    run.steps
        .iter()
        .enumerate()
        .filter(|(i, _)| matches!(plan.steps.get(*i), Some(Step::Cycle { .. })))
        .filter_map(|(i, s)| s.take.clone().map(|t| (i, t)))
        .collect()
}

/// The Cycles of `run` left out of its run-down, which reads the steps
/// `read`, for being on another wind, in words.
pub(super) fn other_wind_words(plan: &Plan, run: &Run, read: &[(usize, String)]) -> Option<String> {
    let first = read.first()?.0;
    let kept = cycles_kept(plan, run).into_iter().map(|(i, _)| i);
    let out: Vec<usize> = kept
        .filter(|&i| run.wind_from(i) != run.wind_from(first))
        .collect();
    match out.iter().all(|&i| i < first) {
        true => steps_words(
            &out,
            "left out: it ran on an earlier wind.",
            "left out: they ran on an earlier wind.",
        ),
        false => steps_words(
            &out,
            "left out: it ran on another wind.",
            "left out: they ran on another wind.",
        ),
    }
}

/// Whether step `i` of `plan`, a Cycle, turns the watch: only its results
/// say when, so its take is read only with them.
fn turns(plan: &Plan, i: usize) -> bool {
    match plan.steps.get(i) {
        Some(Step::Cycle { positions, .. }) => match positions {
            RunDownPositions::Current | RunDownPositions::One(_) => false,
            RunDownPositions::Chosen(codes) => codes.len() > 1,
            RunDownPositions::CycleSix | RunDownPositions::CycleList => true,
        },
        _ => false,
    }
}

/// The Test Plan pane's button on an ended run's row, and the hover of
/// both ways to open it: that button, and Open on the run's row in Watches
/// (Hugh 199, Hugh 213).
pub const OPEN_RUN_DOWN: &str = "Open Run-Down";
pub const OPEN_RUN_DOWN_HINT: &str =
    "Power Reserve and Isochronism from this run's Cycle steps, joined as one run-down";

/// Whether an ended run opens as one run-down, by either way: two or more
/// of its steps on one wind have a take the run-down reads ([`read_steps`]); a run of
/// one Cycle already has its own Power Reserve.
pub fn offered(plan: &Plan, run: &Run) -> bool {
    read_steps(plan, run).len() >= 2
}

/// The rate the run is read at (Norm 246 (b), one rate for the whole
/// run): its last Cycle's, the take that ran down, else its first take's.
pub fn run_bph(takes: &[Take]) -> Option<u32> {
    takes
        .iter()
        .rev()
        .find(|t| !t.hours.is_empty())
        .or(takes.first())
        .map(|t| t.log.bph)
}

/// A run read as one run-down: what the panes show.
pub struct RunDown {
    /// [`caption`].
    pub caption: String,
    /// The caption over its hours, saying what they are the mean of
    /// ([`hours_caption`]).
    pub hours_caption: String,
    /// The steps not read at all, in words: a Cycle on another wind, a take that is gone, one that
    /// isn't the step's own, one cut before its positions were kept.
    pub unread: Vec<String>,
    /// The steps left out of the isochronism alone ([`left_out_words`]).
    pub other_rate: Option<String>,
    pub hours: Vec<Placed>,
    pub by_position: Vec<PositionIsochronism>,
}

/// Read the run `run` of `plan`, its takes in the watch's folder
/// `watch_dir`, as one run-down. Only a take the step
/// itself made is read ([`Run::made`]).
pub fn read(watch_dir: &Path, plan: &Plan, run: &Run) -> Result<RunDown, String> {
    let (mut takes, mut gone) = (Vec::new(), Vec::new());
    let (mut not_its_own, mut unplaced) = (Vec::new(), Vec::new());
    for (i, dir) in steps_read(watch_dir, plan, run) {
        if matches!(dir.try_exists(), Ok(false)) {
            gone.push(i);
        } else if !run.made(i, &dir)? {
            not_its_own.push(i);
        } else if turns(plan, i) && power_reserve::read_in(&dir)?.is_none() {
            unplaced.push(i);
        } else {
            takes.push(open(i, &dir)?);
        }
    }
    let iso = run_bph(&takes).map(|bph| isochronism(&takes, bph));
    let (by_position, left_out) =
        iso.map_or((Vec::new(), Vec::new()), |i| (i.by_position, i.left_out));
    let caption = caption(
        &plan.name,
        takes.len(),
        takes.last().and_then(|t| run_s(run, t.step, t.reserve_s)),
    );
    Ok(RunDown {
        hours_caption: hours_caption(&caption, &takes),
        caption,
        unread: [
            other_wind_words(plan, run, &read_steps(plan, run)),
            gone_words(&gone),
            not_its_own_words(&not_its_own),
            unplaced_words(&unplaced),
        ]
        .into_iter()
        .flatten()
        .collect(),
        other_rate: left_out_words(&left_out),
        hours: placed_hours(&takes),
        by_position,
    })
}

/// The take folders [`read`] opens, each with its step: what it holds
/// open while it reads (Felix 66 on #3295).
fn steps_read(watch_dir: &Path, plan: &Plan, run: &Run) -> Vec<(usize, PathBuf)> {
    let takes_dir = watch_dir.join(crate::library::TAKES);
    read_steps(plan, run)
        .into_iter()
        .map(|(i, name)| (i, takes_dir.join(name)))
        .collect()
}

/// The take folders [`read`] opens.
pub fn take_dirs(watch_dir: &Path, plan: &Plan, run: &Run) -> Vec<PathBuf> {
    steps_read(watch_dir, plan, run)
        .into_iter()
        .map(|(_, d)| d)
        .collect()
}

/// The take in the folder `dir`, opened whole as every surface opens it
/// ([`take::open_entry`]), on its own settings, its calibre's too, and its
/// session file.
pub fn whole_take(dir: &Path) -> Result<(Manifest, TakeContext, BeatLog), String> {
    let (m, _) = crate::take_path::take_of(dir)?
        .ok_or_else(|| format!("{}: no {}", dir.display(), take::MANIFEST))?;
    open_whole(dir, m)
}

/// The take in `dir` of the run started at `started_utc`, as [`whole_take`]
/// opens it. A folder `timegrapher record` was given holds each recording in
/// a folder of its own, listed under the time it started: the run's is
/// opened, not one added since, and none where its entry is gone (#4289).
pub fn whole_run(
    dir: &Path,
    started_utc: &str,
) -> Result<(Manifest, TakeContext, BeatLog), String> {
    open_whole(dir, manifest_of_run(dir, started_utc)?)
}

/// The session file [`whole_run`] opens the run's take by: its own entries.
pub(crate) fn manifest_of_run(dir: &Path, started_utc: &str) -> Result<Manifest, String> {
    if let Some((m, _)) = crate::take_path::take_of(dir)? {
        return Ok(m);
    }
    let mut m = crate::library::manifest_of(dir)?;
    let runs = |e: &crate::session::RecordingEntry| e.date.as_deref() == Some(started_utc);
    m.recordings.retain(runs);
    Ok(m)
}

/// The take of session file `m` in `dir`, opened whole on its own settings.
fn open_whole(dir: &Path, m: Manifest) -> Result<(Manifest, TakeContext, BeatLog), String> {
    let settings = crate::library::own_settings(&m)?;
    let (ctx, log) = TakeContext::open(
        dir,
        &m,
        settings,
        crate::take_context::Masks::Cut,
        take::usb,
        |first| take::correction_for(&m, first, None, None),
        |_, _| {},
    )?;
    Ok((m, ctx, log))
}

/// Open step `step`'s take in the folder `dir` as the run-down reads it:
/// the whole take ([`whole_take`]), its visits from its Power Reserve
/// results, else, for a Cycle in one position cut before they were written,
/// from its session file's.
pub fn open(step: usize, dir: &Path) -> Result<Take, String> {
    // A results file there but unreadable is said, as the app says it on
    // opening the take, never read as no Cycle (Felix 66 on #3295); read
    // before the sound, so it is said at once.
    let mut results = power_reserve::read_in(dir)?;
    let (m, ctx, log) = whole_take(dir)?;
    let now = power_reserve::ReadAt {
        lift_deg: log.lift_deg,
        escapement: log.escapement,
        masked: ctx.masked.clone(),
    };
    if let Some(r) = results.as_mut() {
        let off = crate::recorder::sound_gone_at_s(dir).is_some();
        if r.to_read_again(Some(&now), off) || (r.clock_since(ctx.clock.as_ref()) && !off) {
            r.read_hours_in(&ctx, &log);
        }
    }
    let on = |s: f64| ctx.clock.as_ref().map_or(s, |c| c.map(s));
    let reserve_s = results.as_ref().map(power_reserve::Results::reserve_s);
    let mean_over = results.as_ref().and_then(power_reserve::Results::mean_over);
    let wind_s = results.as_ref().map_or(0.0, |r| r.wind_s);
    let (visits, hours, first_beat_h) = match results {
        Some(r) => (
            cycle_visits(&r),
            r.hours.clone(),
            on(r.first_beat_s) / 3600.0,
        ),
        None => (listed_visits(&ctx, &m), Vec::new(), 0.0),
    };
    let wind_h = start_wind_h(crate::full_wind::take_wind_h(&m), wind_s, first_beat_h);
    Ok(Take {
        step,
        log,
        breaks: ctx.breaks,
        clock: ctx.clock,
        visits,
        wind_h,
        hours,
        mean_over,
        first_beat_h,
        reserve_s,
    })
}

/// Hours from the wind to a take's start: from its results' own true time
/// from the wind to the first beat, `wind_s`, less the `first_beat_h` it
/// took to hear it, since the session file's `wind_h` is rounded to a
/// tenth, which can swap two short Cycles (#3747). `wind_h` where they
/// have none (0); none where no wind was given.
fn start_wind_h(wind_h: Option<f64>, wind_s: f64, first_beat_h: f64) -> Option<f64> {
    wind_h.map(|h| match wind_s > 0.0 {
        true => wind_s / 3600.0 - first_beat_h,
        false => h,
    })
}

/// A Cycle's visits, as its results keep them; a run in one position is
/// one visit from its first beat to its last.
fn cycle_visits(r: &power_reserve::Results) -> Vec<Visit> {
    match &r.cycle {
        Some(c) => c.visits.clone(),
        None => vec![Visit {
            position: r.position.clone(),
            from_s: r.first_beat_s,
            measure_from_s: r.first_beat_s,
            to_s: Some(r.last_beat_s),
            held: Vec::new(),
            left_out: None,
        }],
    }
}

/// The visits of a take with no results: each listed position, from its
/// settling's end, in take seconds, as every surface lists a take's
/// positions ([`crate::take_context::TakeContext::listed_positions`]), so
/// a take of several files is placed right (Norm 250 on #3295).
fn listed_visits(ctx: &TakeContext, m: &Manifest) -> Vec<Visit> {
    ctx.listed_positions(m)
        .into_iter()
        .map(|(from_s, measure_from_s, to_s, p, _)| Visit {
            position: p.common().to_string(),
            from_s,
            measure_from_s,
            to_s,
            held: Vec::new(),
            left_out: None,
        })
        .collect()
}

#[cfg(test)]
#[path = "run_down_tests.rs"]
mod tests;
