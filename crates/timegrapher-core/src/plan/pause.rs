//! The Pause step (#4789): the plan waits, listening to nothing and
//! recording nothing, until Resume, and shows what to do meanwhile.
//!
//! **Before Each Position.** A Pause set so, before a Cycle through
//! several positions, is one row on the plan's card and runs as a pause
//! and a one-position Cycle for each of them ([`Plan::laid_out`]): the
//! run keeps those steps, so everything after reads plain ones.
//!
//! **A new wind.** A Full Wind pause ended by Resume is a full wind, at
//! that moment. Every step belongs to the latest wind before it, and
//! nothing read before that wind is read for it (Norm 268 on #4789). A
//! pause without one changes nothing: the watch ran down through it.
//!
//! **No stand.** A plan whose steps each hold one position, with a pause
//! wherever that changes, needs no stand to turn the watch
//! ([`needs_stand`]).
//!
//! **After a restart** a paused run is still paused, the named exception
//! to #3198's no Resume: it keeps its station and what its rules can still
//! need of the visits read ([`Kept`]).

use super::until::{self, Read, FULL_WIND_REF_H, MIN_VISITS_READ};
use super::{words, Plan, Run, RunDownPositions, Step};
use crate::full_wind::unix_of_utc;
use crate::position_names::PositionNames;
use crate::session::Position;
use serde::{Deserialize, Serialize};

/// The longest message a Pause shows, characters.
pub const NOTE_MAX: usize = 200;

/// A Pause's message is one line of [`NOTE_MAX`] characters at most.
pub(super) fn check_note(note: &str) -> Result<(), String> {
    if note.chars().count() > NOTE_MAX {
        return Err(format!(
            "a pause's message is {NOTE_MAX} characters at most"
        ));
    }
    match note.chars().any(char::is_control) {
        true => Err("a pause's message is one line".into()),
        false => Ok(()),
    }
}

/// What a Pause under way keeps in the run's file for a launch that finds
/// it there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// The station the plan runs on: its place among them, from 0, and
    /// its name as shown.
    pub station: usize,
    pub name: String,
    /// The visits read since the wind that a rule can still need
    /// ([`Run::keep_paused`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<Read>,
}

impl Step {
    /// A new Pause: once, for a full wind, with no message.
    pub fn pause() -> Step {
        Step::Pause {
            full_wind: true,
            each: false,
            note: String::new(),
        }
    }

    pub fn is_pause(&self) -> bool {
        matches!(self, Step::Pause { .. })
    }

    pub fn is_full_wind_pause(&self) -> bool {
        matches!(
            self,
            Step::Pause {
                full_wind: true,
                ..
            }
        )
    }
}

impl Plan {
    /// Whether step `i`, a Pause, can be set to Before Each Position: a
    /// Cycle through two or more positions comes next.
    pub fn can_pause_each(&self, i: usize) -> bool {
        self.steps.get(i).is_some_and(Step::is_pause)
            && matches!(self.steps.get(i + 1), Some(Step::Cycle { positions, .. })
                if until::distinct(&positions.picked()).len() > 1)
    }

    /// Whether the step before `i` pauses before each of its positions.
    pub fn paused_each(&self, i: usize) -> bool {
        let before = i.checked_sub(1);
        before.is_some_and(|j| {
            matches!(self.steps[j], Step::Pause { each: true, .. }) && self.can_pause_each(j)
        })
    }

    /// The plan with every Pause that can't be Before Each Position set to
    /// Once.
    pub fn settle_pauses(&mut self) {
        for i in 0..self.steps.len() {
            let can = self.can_pause_each(i);
            if let Step::Pause { each, .. } = &mut self.steps[i] {
                *each &= can;
            }
        }
    }

    /// The steps the plan runs as, each with the step of its own it comes
    /// from: a Before Each Position pause and its Cycle are a pause and a
    /// Cycle for each position, less the first pause where the plan would
    /// begin with it.
    fn laid(&self) -> Vec<(usize, Step)> {
        let mut out: Vec<(usize, Step)> = Vec::new();
        for (i, step) in self.steps.iter().enumerate() {
            let mut once = step.clone();
            if let Step::Pause { each, .. } = &mut once {
                // Laid with its Cycle, next.
                if std::mem::take(each) && self.can_pause_each(i) {
                    continue;
                }
            }
            if !self.paused_each(i) {
                out.push((i, once));
                continue;
            }
            let mut pause = self.steps[i - 1].clone();
            if let Step::Pause { each, .. } = &mut pause {
                *each = false;
            }
            let positions = step.own_positions().map(RunDownPositions::picked);
            for p in until::distinct(&positions.unwrap_or_default()) {
                if !out.is_empty() {
                    out.push((i - 1, pause.clone()));
                }
                once.set_positions(RunDownPositions::One(p.code().to_string()));
                out.push((i, once.clone()));
            }
        }
        out
    }

    /// The plan as it runs, step by step ([`Self::laid`]).
    pub fn laid_out(&self) -> Plan {
        Plan {
            name: self.name.clone(),
            steps: self.laid().into_iter().map(|(_, s)| s).collect(),
        }
    }

    /// The steps of [`Self::laid_out`] that step `i` runs as, from 0.
    pub fn runs_as(&self, i: usize) -> Vec<usize> {
        let laid = self.laid();
        (0..laid.len()).filter(|&k| laid[k].0 == i).collect()
    }

    /// The first step on step `i`'s wind: the one after the last Full Wind
    /// pause before it, else 0.
    pub(super) fn wind_from(&self, i: usize) -> usize {
        let mut before = self.steps.iter().take(i);
        before
            .rposition(Step::is_full_wind_pause)
            .map_or(0, |j| j + 1)
    }

    /// The first Full Wind pause from step `i` on.
    pub(super) fn full_wind_pause_from(&self, i: usize) -> Option<usize> {
        let mut from = self.steps.iter().enumerate().skip(i);
        from.find(|(_, s)| s.is_full_wind_pause()).map(|(j, _)| j)
    }
}

/// The one position step `i` of `plan` is measured in, where there is only
/// one.
pub fn held_position(plan: &Plan, i: usize) -> Option<Position> {
    let of = match plan.steps.get(i)? {
        Step::PositionsTest { .. } => super::test_positions(plan, i),
        s => s.own_positions()?.picked(),
    };
    match until::distinct(&of)[..] {
        [p] => Some(p),
        _ => None,
    }
}

/// Whether `plan` needs a stand to turn the watch: a step goes through
/// more than one position, or two in turn hold different ones with no
/// pause between them to turn it in.
pub fn needs_stand(plan: &Plan) -> bool {
    let plan = plan.laid_out();
    let mut now: Option<Position> = None;
    (0..plan.steps.len()).any(|i| {
        if plan.steps[i].is_pause() {
            now = None;
            return false;
        }
        match held_position(&plan, i) {
            Some(p) => now.replace(p).is_some_and(|was| was != p),
            None => true,
        }
    })
}

impl Run {
    /// The Pause under way, from 0; none once the run is stopped.
    pub fn paused(&self) -> Option<usize> {
        self.under_way()
            .filter(|&i| self.stopped.is_none() && self.plan.steps[i].is_pause())
    }

    /// Step `i`, a Pause just begun on station `station` called `name`:
    /// what a launch that finds it needs. Of the run's `reads` (oldest
    /// first), after the latest wind, the whole visits with an amplitude
    /// that a rule reading another step's can still take (Norm 268 on
    /// #4789): in each step and position the latest [`MIN_VISITS_READ`],
    /// and every one that can be a full-wind reference. None before a new
    /// wind.
    pub fn keep_paused(&mut self, i: usize, station: usize, name: &str, reads: &[Read]) {
        let wound = self.wound_for(i);
        let limit = wound + FULL_WIND_REF_H * 3600.0;
        let read: Vec<&Read> = match self.plan.steps[i].is_full_wind_pause() {
            true => Vec::new(),
            false => (self.reads_since_wind(i, reads).iter())
                .filter(|r| r.whole && r.amplitude_deg.is_some())
                .collect(),
        };
        let latest = |k: usize| {
            let of = |r: &&&Read| (r.step, r.position) == (read[k].step, read[k].position);
            read[k + 1..].iter().filter(of).count() < MIN_VISITS_READ
        };
        let reference = |r: &Read| r.visit_unix >= wound && r.visit_unix <= limit;
        let kept = (0..read.len()).filter(|&k| latest(k) || reference(read[k]));
        self.steps[i].paused = Some(Kept {
            station,
            name: name.to_string(),
            reads: kept.map(|k| *read[k]).collect(),
        });
    }

    /// Resume at `at` (UTC): the Pause under way ends, a full wind where
    /// it asks for one.
    pub fn resume(&mut self, at: &str) -> Result<(), String> {
        let i = self.paused().ok_or("the plan isn't paused")?;
        self.end(i, at, None)?;
        self.steps[i].paused = None;
        Ok(())
    }

    /// The first step on the wind step `i` counts from: the one after the
    /// last Full Wind pause ended before it, else 0.
    pub(super) fn wind_from(&self, i: usize) -> usize {
        let wound = |j: &usize| self.plan.steps[*j].is_full_wind_pause();
        (0..i.min(self.steps.len()))
            .rev()
            .filter(wound)
            .find(|&j| self.steps[j].ended.is_some())
            .map_or(0, |j| j + 1)
    }

    /// When the watch was wound for step `i`, Unix seconds: as that Full
    /// Wind pause ended, else the run's own wind.
    pub fn wound_for(&self, i: usize) -> f64 {
        let pause = self.wind_from(i).checked_sub(1);
        let at = pause.and_then(|j| self.steps[j].ended.as_deref());
        unix_of_utc(at.unwrap_or(&self.wound)).unwrap_or(f64::NAN)
    }

    /// The visits of `reads` (oldest first) read on step `i`'s wind, by
    /// their step, never by the clock, which may be set back in a pause
    /// (Norm 268 on #4789).
    pub(super) fn reads_since_wind<'a>(&self, i: usize, reads: &'a [Read]) -> &'a [Read] {
        let from = self.wind_from(i);
        &reads[reads.partition_point(|r| r.step < from)..]
    }

    /// The Full Wind Positions Tests a 24 Hours After step `i` can be set
    /// against, the last first: those on its own wind.
    pub fn full_wind_steps(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let test = |j: &usize| self.plan.steps[*j].is_full_wind_test();
        (self.wind_from(i)..i).rev().filter(test)
    }

    /// The step under way or next, from 0. Once the watch has stopped that
    /// is the next Full Wind pause; none where there is none, or no step
    /// is left.
    pub(super) fn current(&self) -> Option<usize> {
        let last = self.steps.iter().rposition(|s| s.began.is_some());
        let i = match last {
            Some(i) if self.steps[i].ended.is_none() => return Some(i),
            Some(i) => i + 1,
            None => 0,
        };
        match self.watch_stopped() || self.plan.never_starts(i) {
            true => self.plan.full_wind_pause_from(i),
            false => (i < self.steps.len()).then_some(i),
        }
    }

    /// Whether step `i` was passed over: never begun, though a later one
    /// was.
    pub(super) fn passed_over(&self, i: usize) -> bool {
        self.steps[i].began.is_none() && self.steps[i..].iter().any(|s| s.began.is_some())
    }

    /// Whether the watch stopped before step `i`, with no wind since nor
    /// to come before it.
    pub(super) fn stopped_before(&self, i: usize) -> bool {
        let since = &self.steps[self.plan.wind_from(i)..i];
        !self.plan.steps[i].is_full_wind_pause() && since.iter().any(|s| s.watch_stopped)
    }
}

/// What a paused plan says, on its sheet, the Test Plan pane and the
/// status bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Says {
    /// "Paused After Step 1 of 11".
    pub title: String,
    /// What to do, a line each: "Wind the watch fully.", "Put it in Dial
    /// Down.", the user's own message.
    pub todo: Vec<String>,
    /// "Resume starts step 3: Dial Down for 24 h."
    pub starts: String,
    /// "Paused for 3 h 12 min. Nothing is recorded until Resume."
    pub so_far: String,
}

impl Says {
    /// The pane's and the status bar's one line: "Paused. Wind the watch
    /// fully. Put it in Dial Down."
    pub fn line(&self) -> String {
        let todo = self.todo.iter().map(|t| format!(" {t}"));
        std::iter::once("Paused.".to_string()).chain(todo).collect()
    }
}

/// What `run` says while it is paused, at `now_unix`, positions in `names`;
/// `by_hand` where its station has no stand to turn the watch. None for one
/// not paused.
pub fn says(run: &Run, now_unix: f64, names: PositionNames, by_hand: bool) -> Option<Says> {
    let i = run.paused()?;
    let Step::Pause {
        full_wind, note, ..
    } = &run.plan.steps[i]
    else {
        return None;
    };
    let n = run.steps.len();
    let title = match run.steps[..i].iter().rposition(|s| s.began.is_some()) {
        Some(j) => format!("Paused After Step {} of {n}", j + 1),
        None => format!("Paused at Step {} of {n}", i + 1),
    };
    let wind = full_wind.then(|| WIND_FULLY.to_string());
    let place = held_position(&run.plan, i + 1).filter(|_| by_hand);
    let note = Some(note.trim()).filter(|n| !n.is_empty());
    let todo = (wind.into_iter())
        .chain(place.map(|p| format!("Put it in {}.", p.words_in(names))))
        .chain(note.map(str::to_string))
        .collect();
    let starts = match run.plan.steps.get(i + 1) {
        None => "Resume ends the plan.".to_string(),
        Some(next) => {
            let line = words::settings_line(next, names);
            let what = match next {
                Step::Cycle { .. } => line,
                _ => format!("{} ({line})", words::step_name(next)),
            };
            format!("Resume starts step {}: {what}.", i + 2)
        }
    };
    let for_s = (now_unix - run.began_unix(i)?).max(0.0);
    Some(Says {
        title,
        todo,
        starts,
        so_far: format!("{}. Nothing is recorded until Resume.", paused_for(for_s)),
    })
}

/// A Full Wind pause's own line.
const WIND_FULLY: &str = "Wind the watch fully.";

/// "Paused for 3 h 12 min".
pub(super) fn paused_for(s: f64) -> String {
    format!("Paused for {}", crate::power_reserve::run_text(s))
}

/// The pane's line before `plan` starts on a station with no stand:
/// "Wind the watch fully, put it in Dial Up, then Start Plan on the Listen
/// card."
pub fn before_start_by_hand(plan: &Plan, names: PositionNames) -> String {
    let plan = plan.laid_out();
    let first = plan.steps.iter().position(|s| !s.is_pause());
    let place = match first.and_then(|i| held_position(&plan, i)) {
        Some(p) => format!(" put it in {},", p.words_in(names)),
        None => String::new(),
    };
    format!("Wind the watch fully,{place} then Start Plan on the Listen card.")
}

#[cfg(test)]
#[path = "pause_tests.rs"]
mod tests;
