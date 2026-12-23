//! A Power Reserve Test that turns the watch through several positions
//! on a stand while it runs down (#3062, Norm 175 Q2 and Q4).
//!
//! Each visit is the one Settle ([`crate::take::SETTLE_S`] unless the
//! user set another) and then the user's Each Position, both given by the
//! caller; no second default lives here. When a visit has run its length
//! the next turn is due, and it starts only while the watch is heard: its
//! last beat no older than the run's own gap, [`RUN_GAP_BEATS`] beats,
//! the gap [`super::Hearing`] joins beats with. A watch gone quiet is never
//! turned, so a turn can't shake a just-stopped watch back to life under
//! the wrong position's name. After [`PAUSE_S`] of silence the position
//! is held; the run ends as every Power Reserve run does, after
//! [`super::STOP_AFTER_S`] with no beat. Beats that come back sooner
//! rejoin the run only as a run of [`super::RUN_BEATS`], as today, and
//! the cycle then turns on at once to the next position.
//!
//! [`Cycle::next`] decides; the caller turns the stand and says when it
//! started and arrived ([`Cycle::turned`]). [`Cycle::keep`] writes the
//! visits, and the position of every pause and of the stop, into the
//! run's results.

use super::{Ending, Heard, Results, Visit, PAUSE_S, RUN_GAP_BEATS};
use crate::figure_text::duration_text;
use crate::position_names::PositionNames;
use crate::session::Position;
use serde::{Deserialize, Serialize};

/// What a cycled run kept, in `power-reserve.json` (`cycle`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cycled {
    /// The positions the cycle goes through, in order, by their common
    /// codes.
    pub positions: Vec<String>,
    /// The Settle and Each Position of every visit, seconds.
    pub settle_s: f64,
    pub each_s: f64,
    /// Every visit, oldest first.
    pub visits: Vec<Visit>,
    /// The position the watch was in at the start of each of the run's
    /// pauses, one for each of `pauses`, in their order: `None` where its
    /// last beat before the pause fell in a turn.
    pub pause_positions: Vec<Option<String>>,
    /// The position the watch stopped in: its last beat's visit. `None`
    /// unless the run ended [`Ending::Stopped`], or when the last beat
    /// fell in a turn.
    pub stopped_in: Option<String>,
}

impl Cycled {
    /// The ended run's cycle in words, for its Info, positions in
    /// `names` (Hugh 167 on #3114): "The stand turned the watch, 1 min in
    /// each position after a 20 s settle. The watch stopped in Crown Left
    /// (CL, 6H)." The positions visited are named once, in the sentence
    /// before it; the last sentence only where the record names the
    /// position it stopped in.
    pub fn text(&self, names: PositionNames) -> String {
        let mut out = format!(
            "The stand turned the watch, {} in each position after a {} settle.",
            duration_text(self.each_s),
            duration_text(self.settle_s)
        );
        if let Some(p) = self.stopped_in.as_deref() {
            let named = Position::parse(p).map_or_else(|| p.to_string(), |p| p.label_in(names));
            out += &format!(" The watch stopped in {named}.");
        }
        out
    }
}

/// Positions given by their codes, joined by spaces (as a cycled run's
/// `position` keeps them), in `names`: "DU DD 3 Down" in Hour Down. A code
/// that names no position stays as it is.
pub fn codes_in(joined: &str, names: PositionNames) -> String {
    joined
        .split_whitespace()
        .map(|c| Position::parse(c).map_or_else(|| c.to_string(), |p| p.short_in(names)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the cycle does next, at the moment asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Stay: this visit's Settle and Each Position haven't run out.
    Stay,
    /// A turn is due but the watch isn't heard now: wait for it.
    Unheard,
    /// No beat heard for [`PAUSE_S`] or more: hold this position.
    Held,
    /// Turn to this position now.
    Turn(Position),
}

/// A cycled run as it goes: the positions, the visit length, and where
/// the stand has been.
#[derive(Debug, Clone)]
pub struct Cycle {
    positions: Vec<Position>,
    settle_s: f64,
    each_s: f64,
    /// Where the next turn goes, as an index into `positions`.
    next: usize,
    visits: Vec<Visit>,
    /// Held by the E-STOP since this audio second, until All Clear.
    holding: Option<f64>,
}

impl Cycle {
    /// A cycle through `positions` (in order, round and round), each
    /// visit `settle_s` then `each_s` long, whose first visit, in the
    /// first position, began at audio second `at_s`. `None` with no
    /// position.
    pub fn start(positions: &[Position], settle_s: f64, each_s: f64, at_s: f64) -> Option<Cycle> {
        let first = *positions.first()?;
        Some(Cycle {
            positions: positions.to_vec(),
            settle_s,
            each_s,
            next: 1 % positions.len(),
            visits: vec![visit(first, at_s, settle_s)],
            holding: None,
        })
    }

    /// What to do at `now_s`, the audio second the beats in `heard` have
    /// been read to, with beats `beat_s` seconds apart (the test's rate,
    /// [`super::beat_s`]). The watch is heard while its last beat is no
    /// more than [`RUN_GAP_BEATS`] beats old. Beats back after a pause that
    /// ended in this visit (a run of [`super::RUN_BEATS`], as [`Heard`]
    /// takes it) make the next turn due at once.
    pub fn next(&self, heard: &Heard, now_s: f64, beat_s: f64) -> Next {
        let here = self.visits.last().expect("a cycle has a visit");
        let silent_s = heard.last_s.map(|l| now_s - l);
        if silent_s.is_some_and(|s| s >= PAUSE_S) {
            return Next::Held;
        }
        let Some(to) = self.target() else {
            return Next::Stay;
        };
        // Held by the E-STOP: no turn until All Clear (#3285).
        if self.holding.is_some() {
            return Next::Stay;
        }
        let came_back = heard.pauses.last().is_some_and(|p| p.to_s >= here.from_s);
        let counted: f64 = measured(std::slice::from_ref(here), now_s)
            .iter()
            .map(|(a, b)| b - a)
            .sum();
        if !came_back && counted < self.each_s {
            return Next::Stay;
        }
        if silent_s.is_none_or(|s| s > RUN_GAP_BEATS * beat_s) {
            return Next::Unheard;
        }
        Next::Turn(self.positions[to])
    }

    /// Held by the E-STOP from audio second `at_s` (#3285): no turn, and
    /// the visit's time stops counting, until [`Self::unhold`].
    pub fn hold(&mut self, at_s: f64) {
        self.holding.get_or_insert(at_s);
    }

    /// Held while Set Up changed the stand's set-up (Norm 258 on #3348):
    /// the held stretch starts back where the visit held began to be
    /// measured, so the visit measures its whole time again after the
    /// settle, and nothing of it before the hold counts or names a
    /// position. That second, if the visit had begun to be measured.
    pub fn hold_whole(&mut self) -> Option<f64> {
        let held = self.holding?;
        let v = self.visits.last_mut()?;
        let from = v.measure_from_s;
        (from < held).then(|| {
            // Earlier holds in the visit fold into this one (Vernon 388).
            v.held.retain(|&(a, _)| a < from);
            self.holding = Some(from);
            from
        })
    }

    /// Whether the E-STOP holds the cycle.
    pub fn is_held(&self) -> bool {
        self.holding.is_some()
    }

    /// All Clear: the held stretch runs to `to_s`, the end of the settle
    /// after it, measured as nothing and in no position; the visit held
    /// gets its time back, and later turns come that much later (Norm 245
    /// on #3285).
    pub fn unhold(&mut self, to_s: f64) {
        if let (Some(from), Some(v)) = (self.holding.take(), self.visits.last_mut()) {
            v.held.push((from, to_s.max(from)));
        }
    }

    /// Each visit's Settle, seconds.
    pub fn settle_s(&self) -> f64 {
        self.settle_s
    }

    /// The visits so far, in order: the last one open while the watch is
    /// there.
    pub fn visits(&self) -> &[Visit] {
        &self.visits
    }

    /// How many different positions the cycle lists; none for one.
    pub fn several(&self) -> Option<usize> {
        super::rounds::several(self.positions.iter().map(|p| p.common()))
    }

    /// The run's rounds so far, `pauses` those heard: what its hours are
    /// read over ([`super::rounds`]). None for a cycle of one position.
    pub fn rounds<'a>(&'a self, pauses: &'a [super::Pause]) -> Option<super::rounds::Rounds<'a>> {
        Some(super::rounds::Rounds {
            positions: self.several()?,
            each_s: self.each_s,
            visits: &self.visits,
            pauses,
        })
    }

    /// Where the next turn goes, as an index into `positions`: the next in
    /// the list that isn't the position held now. A turn to the position
    /// held is no turn, so the list skips it and the visit goes on with no
    /// new Settle (Norm 193 on #3114). `None` when every position in the
    /// list is the one held.
    fn target(&self) -> Option<usize> {
        let here = &self.visits.last()?.position;
        let n = self.positions.len();
        (0..n)
            .map(|k| (self.next + k) % n)
            .find(|&i| self.positions[i].common() != here.as_str())
    }

    /// The turn [`Cycle::next`] asked for started at audio second
    /// `from_s` (ending the visit before) and arrived at `at_s`.
    pub fn turned(&mut self, from_s: f64, at_s: f64) {
        if let Some(v) = self.visits.last_mut() {
            v.to_s = Some(from_s);
        }
        let to = self.target().unwrap_or(self.next);
        self.visits
            .push(visit(self.positions[to], at_s, self.settle_s));
        self.next = (to + 1) % self.positions.len();
    }

    /// The turn [`Cycle::next`] asked for, started at audio second
    /// `from_s`, failed part way (the stand stopped, its torque off): the
    /// visit before ends there, and from then on the watch is where the
    /// stand stopped, in no position the cycle names. The caller turns
    /// it no more.
    pub fn lost(&mut self, from_s: f64) {
        if let Some(v) = self.visits.last_mut() {
            v.to_s = Some(from_s);
        }
    }

    /// The position of the visit under way: `None` once a turn was
    /// [`Cycle::lost`].
    pub fn here(&self) -> Option<&str> {
        let v = self.visits.last()?;
        v.to_s.is_none().then_some(v.position.as_str())
    }

    /// The cycle in words while it runs, positions in `names`, as the
    /// Power Reserve pane's Positions menu names them: "The stand turns
    /// the watch through DU DD CD CL CU CR, 1 min in each after a 20 s
    /// settle."
    pub fn text(&self, names: PositionNames) -> String {
        let codes: Vec<String> = self.positions.iter().map(|p| p.short_in(names)).collect();
        format!(
            "The stand turns the watch through {}, {} in each after a {} settle.",
            codes.join(" "),
            duration_text(self.each_s),
            duration_text(self.settle_s)
        )
    }

    /// The position of the last visit: where the stand last held the
    /// watch, still during the turn after it and after a turn
    /// [`Cycle::lost`] (Hugh 167 on #3114).
    pub fn last_held(&self) -> &str {
        self.visits.last().map_or("", |v| v.position.as_str())
    }

    /// The position the watch was in at audio second `t`: the visit
    /// holding it, from its arrival to the start of the turn after.
    /// `None` inside a turn, or before the first visit.
    pub(crate) fn position_at(&self, t: f64) -> Option<&str> {
        position_at(&self.visits, t)
    }

    /// Keep the cycle in the run's results `r`: its visits, the position
    /// of each pause and of the stop, and in `position` the positions the
    /// watch was visited in, each once in the order first visited, joined
    /// by spaces, so a reader that knows only `position` names no position
    /// the run never stood in. The whole cycle is `cycle.positions`. A run
    /// that ended while the E-STOP held it ends its visit where the hold
    /// began: what was held is measured as nothing and in no position.
    pub fn keep(&self, r: &mut Results) {
        let mut run = self.clone();
        if let (Some(from), Some(v)) = (run.holding, run.visits.last_mut()) {
            v.to_s.get_or_insert(from);
        }
        let codes: Vec<String> = self.positions.iter().map(|p| p.common().into()).collect();
        let mut visited: Vec<&str> = Vec::new();
        for v in &run.visits {
            if !visited.contains(&v.position.as_str()) {
                visited.push(&v.position);
            }
        }
        r.position = visited.join(" ");
        let stopped_in = (r.ending == Ending::Stopped)
            .then(|| run.position_at(r.last_beat_s).map(String::from))
            .flatten();
        r.cycle = Some(Cycled {
            positions: codes,
            settle_s: self.settle_s,
            each_s: self.each_s,
            pause_positions: r
                .pauses
                .iter()
                .map(|p| run.position_at(p.from_s).map(String::from))
                .collect(),
            stopped_in,
            visits: run.visits,
        });
    }
}

fn visit(p: Position, at_s: f64, settle_s: f64) -> Visit {
    Visit {
        position: p.common().into(),
        from_s: at_s,
        measure_from_s: at_s + settle_s,
        to_s: None,
        held: Vec::new(),
    }
}

/// What a cycled run reads of its take up to audio second `end_s`: each
/// visit from the end of its Settle to the next turn's start (or
/// `end_s`), less what the E-STOP held, in order. What [`left_out`]
/// leaves is the rest.
pub fn measured(visits: &[Visit], end_s: f64) -> Vec<(f64, f64)> {
    (visits.iter())
        .flat_map(|v| measured_visit(v, end_s))
        .collect()
}

/// [`measured`], each stretch with the position its visit held the watch
/// in: what a table of the take's positions reads of a cycled run.
pub fn measured_in(visits: &[Visit], end_s: f64) -> Vec<(Position, f64, f64)> {
    (visits.iter())
        .filter_map(|v| Some((Position::parse(&v.position)?, v)))
        .flat_map(|(p, v)| {
            measured_visit(v, end_s)
                .into_iter()
                .map(move |(a, b)| (p, a, b))
        })
        .collect()
}

/// The visits that ended with nothing measured, their Settle not run out
/// (position, arrival, end); of a run stopped at `stopped_s`, also the one
/// it stopped in. A visit under way hasn't ended.
pub fn ended_in_settle(visits: &[Visit], stopped_s: Option<f64>) -> Vec<(Position, f64, f64)> {
    (visits.iter())
        .filter_map(|v| {
            let end = v.to_s.or(stopped_s)?;
            let p = Position::parse(&v.position)?;
            measured_visit(v, end)
                .is_empty()
                .then_some((p, v.from_s, end))
        })
        .collect()
}

/// One visit's part of [`measured`].
fn measured_visit(v: &Visit, end_s: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut at = v.measure_from_s;
    let end = v.to_s.unwrap_or(end_s).min(end_s);
    for &(a, b) in &v.held {
        if a > at {
            out.push((at, a.min(end)));
        }
        at = at.max(b);
    }
    out.push((at, end));
    out.retain(|(a, b)| b > a);
    out
}

/// What a cycled run's readings leave out of its take up to audio second
/// `end_s` (Norm 207 on #3163): the beats before the first visit's
/// Settle has run out (the watch not yet on the stand, then that Settle),
/// each turn and the Settle after it, and anything after a turn was
/// [`Cycle::lost`]. The take's time stays as it is: these are cut out as
/// masks are, never joined. In order; what [`measured`] doesn't read.
pub fn left_out(visits: &[Visit], end_s: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for (from, to) in measured(visits, end_s) {
        if from > at {
            out.push((at, from));
        }
        at = at.max(to);
    }
    if end_s > at {
        out.push((at, end_s));
    }
    out
}

/// The position of the visit holding audio second `t` in `visits`.
pub(super) fn position_at(visits: &[Visit], t: f64) -> Option<&str> {
    visits
        .iter()
        .find(|v| v.from_s <= t && v.to_s.is_none_or(|e| t < e))
        .filter(|v| !v.held.iter().any(|&(a, b)| a <= t && t < b))
        .map(|v| v.position.as_str())
}

#[cfg(test)]
#[path = "cycle_tests.rs"]
mod tests;
