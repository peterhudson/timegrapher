//! A plan run's takes read as one run-down, from the wind to the stop
//! (#3272 step 3): the Power Reserve hours of each take placed at their
//! hours since the run's wind, and the isochronism of the takes joined,
//! position by position. Hugh 199 (where it shows) and Norm 246 (how it
//! is read), issuecomment-7829465348 and issuecomment-7829473529:
//!
//! - **Hours:** each take keeps its own grid, from its first beat on its
//!   own clock; an hour is placed with [`hours_since_wind`], so the real
//!   gaps between takes stay gaps and no hour spans two takes. A take
//!   whose wind isn't given is left out of the run's hours.
//! - **Isochronism:** every take at the run's beat rate is put on its own
//!   clock, its visits joined in time order ([`joined::join_parts`]),
//!   each seam a cut, and read per position
//!   ([`isochronism_by_position`]). A Dynamic Poise's typed angles are
//!   left out; a take at another rate is left out and named. The walk is
//!   never read over joined takes: their time between is taken out.

use super::{Plan, Run, Step};
use crate::breaks::Break;
use crate::clock::ClockFit;
use crate::figure_text::fixed_text;
use crate::power_reserve::{self, Hour, Visit};
use crate::session::Manifest;
use crate::steadiness::{hours_since_wind, isochronism_by_position, Config, PositionIsochronism};
use crate::stream::BeatLog;
use crate::{joined, take};
use std::path::Path;

/// One step's take, as the run-down reads it.
pub struct Take {
    /// The step it is the take of, from 0.
    pub step: usize,
    pub log: BeatLog,
    pub breaks: Vec<Break>,
    pub clock: Option<ClockFit>,
    /// What it measured in each position: whole visits, audio seconds.
    pub visits: Vec<Visit>,
    /// Hours since the run's wind at the take's start; none where not
    /// given.
    pub wind_h: Option<f64>,
    /// Its Power Reserve hours, on its own grid; none but a Cycle's.
    pub hours: Vec<Hour>,
    /// True hours from the take's start to its first beat, where its
    /// hours begin.
    pub first_beat_h: f64,
}

/// One Power Reserve hour of the run, placed at its hours since the wind.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The step whose take it is.
    pub step: usize,
    pub from_h: f64,
    pub to_h: f64,
    pub hour: Hour,
}

impl Placed {
    /// Its row's words: "20.3–21.3 h", hours since the wind to a tenth.
    pub fn label(&self) -> String {
        format!(
            "{}–{} h",
            fixed_text(self.from_h, 1),
            fixed_text(self.to_h, 1)
        )
    }
}

/// Every take's hours, placed at their hours since the wind and in time
/// order (Norm 246 (a)): the hour's start in true hours from its take's
/// start, the first beat's offset included, after the take's `wind_h`.
pub fn placed_hours(takes: &[Take]) -> Vec<Placed> {
    let mut placed: Vec<Placed> = takes
        .iter()
        .flat_map(|t| {
            t.hours.iter().filter_map(move |h| {
                let start = t.first_beat_h + f64::from(h.hour);
                let from_h = hours_since_wind(t.wind_h, start)?;
                Some(Placed {
                    step: t.step,
                    from_h,
                    to_h: from_h + h.span_s / 3600.0,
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
    let spans: Vec<Vec<(f64, f64)>> = kept
        .iter()
        .map(|t| {
            t.visits
                .iter()
                .map(|v| (v.measure_from_s, v.to_s.unwrap_or(t.log.duration_s)))
                .collect()
        })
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
    // Each visit where its span landed: measured from its start.
    let visits: Vec<Visit> = kept
        .iter()
        .zip(&j.spans)
        .flat_map(|(t, landed)| t.visits.iter().zip(landed))
        .filter_map(|(v, at)| {
            at.map(|(a, b)| Visit {
                position: v.position.clone(),
                from_s: a,
                measure_from_s: a,
                to_s: Some(b),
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
/// 41.2 h from the wind" (Hugh 199), the hours where the run gives them.
pub fn caption(plan: &str, takes: usize, from_wind_h: Option<f64>) -> String {
    let n = if takes == 1 {
        "1 take".to_string()
    } else {
        format!("{takes} takes")
    };
    match from_wind_h {
        Some(h) => format!(
            "Run-down of {plan}: {n}, {} h from the wind",
            fixed_text(h, 1)
        ),
        None => format!("Run-down of {plan}: {n}"),
    }
}

/// The steps left out of the isochronism at another beat rate, in words:
/// "Step 3 is left out of the isochronism: its beat rate differs." None
/// when none is.
pub fn left_out_words(steps: &[usize]) -> Option<String> {
    let names: Vec<String> = steps.iter().map(|s| (s + 1).to_string()).collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(format!(
            "Step {one} is left out of the isochronism: its beat rate differs."
        )),
        _ => Some(format!(
            "Steps {} are left out of the isochronism: their beat rates differ.",
            names.join(", ")
        )),
    }
}

/// The run's hours from the wind to its last beat, or to its last step's
/// end where the watch didn't stop; none before any step ended.
pub fn run_h(run: &Run) -> Option<f64> {
    let unix = |s: &Option<String>| s.as_deref().and_then(crate::full_wind::unix_of_utc);
    let end = run
        .steps
        .iter()
        .rev()
        .find_map(|s| unix(&s.last_beat).or_else(|| unix(&s.ended)))?;
    Some(run.wind_h_at(end))
}

/// The steps of `run` with a take the run-down reads: each step's own
/// that has one, but a Dynamic Poise's (its stops are typed angles).
pub fn read_steps(plan: &Plan, run: &Run) -> Vec<(usize, String)> {
    run.steps
        .iter()
        .enumerate()
        .filter(|(i, _)| !matches!(plan.steps.get(*i), Some(Step::DynamicPoise { .. })))
        .filter_map(|(i, s)| s.take.clone().map(|t| (i, t)))
        .collect()
}

/// The Test Plan pane's button on an ended run's row, and its hover
/// (Hugh 199).
pub const OPEN_RUN_DOWN: &str = "Open Run-Down";
pub const OPEN_RUN_DOWN_HINT: &str =
    "Power Reserve and Isochronism for the whole run, from the wind to the stop";

/// Whether an ended run's row offers [`OPEN_RUN_DOWN`]: two or more of
/// its steps have a take the run-down reads ([`read_steps`]); a run of
/// one take already has its own Power Reserve.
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
    /// What was left out, in words ([`left_out_words`]).
    pub notes: Vec<String>,
    pub hours: Vec<Placed>,
    pub by_position: Vec<PositionIsochronism>,
}

/// Read the run `run` of `plan`, its takes in the watch's folder
/// `watch_dir`, as one run-down.
pub fn read(watch_dir: &Path, plan: &Plan, run: &Run) -> Result<RunDown, String> {
    let takes_dir = watch_dir.join(crate::library::TAKES);
    let takes = read_steps(plan, run)
        .into_iter()
        .map(|(i, name)| open(i, &takes_dir.join(name)))
        .collect::<Result<Vec<Take>, String>>()?;
    let iso = run_bph(&takes).map(|bph| isochronism(&takes, bph));
    let (by_position, left_out) =
        iso.map_or((Vec::new(), Vec::new()), |i| (i.by_position, i.left_out));
    Ok(RunDown {
        caption: caption(&plan.name, takes.len(), run_h(run)),
        notes: left_out_words(&left_out).into_iter().collect(),
        hours: placed_hours(&takes),
        by_position,
    })
}

/// Open step `step`'s take in the folder `dir` as the run-down reads it:
/// the whole take as every surface opens it ([`take::open_entry`]), its
/// visits from its Power Reserve results (a Cycle), else from its session
/// file's positions (a Positions Test).
pub fn open(step: usize, dir: &Path) -> Result<Take, String> {
    let (m, _) = crate::take_path::take_of(dir)?
        .ok_or_else(|| format!("{}: no {}", dir.display(), take::MANIFEST))?;
    let (base, m, e) = take::whole_entry(dir, Some(&m))?;
    let settings = take::EntrySettings {
        stream: take::stream_settings(&m, None, take::Given::default()),
        card_clock: false,
        settle_s: None,
    };
    let opened = take::open_entry(
        &base,
        &m,
        &e,
        &settings,
        take::usb,
        |first| take::correction_for(&m, first, None, None),
        |_, _| {},
    )?;
    let on = |s: f64| opened.clock.as_ref().map_or(s, |c| c.map(s));
    let results = std::fs::read_to_string(dir.join(power_reserve::FILE))
        .ok()
        .and_then(|text| power_reserve::Results::from_json(&text).ok());
    let duration_s = opened.log.duration_s;
    let (visits, hours, first_beat_h) = match results {
        Some(r) => (
            cycle_visits(&r),
            r.hours.clone(),
            on(r.first_beat_s) / 3600.0,
        ),
        None => (positions_visits(&m, duration_s), Vec::new(), 0.0),
    };
    Ok(Take {
        step,
        log: opened.log,
        breaks: opened.breaks,
        clock: opened.clock,
        visits,
        wind_h: crate::full_wind::take_wind_h(&m),
        hours,
        first_beat_h,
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
        }],
    }
}

/// A Positions Test's visits: each entry naming a position, from its
/// settling's end ([`take::reading_window`]).
fn positions_visits(m: &Manifest, duration_s: f64) -> Vec<Visit> {
    m.recordings
        .iter()
        .filter_map(|e| {
            let position = e.position.clone()?;
            let w = take::reading_window(e, m, None, duration_s).ok()?;
            Some(Visit {
                position,
                from_s: w.start_s,
                measure_from_s: w.from_s,
                to_s: Some(w.to_s),
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "run_down_tests.rs"]
mod tests;
