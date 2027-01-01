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

use super::{Ending, Heard, LeftOut, Results, Visit, PAUSE_S, RUN_GAP_BEATS};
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
    /// The silences noise covers ([`super::Heard::hidden`]), audio seconds:
    /// no stops, but no visit they fall in was heard throughout. Left out
    /// with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<super::Pause>,
    /// The position the watch stopped in: its last beat's visit. `None`
    /// unless the run ended [`Ending::Stopped`], or when the last beat
    /// fell in a turn.
    pub stopped_in: Option<String>,
    /// The turn that failed, or that the run ended in, from its start to
    /// one Settle after the stand stopped ([`Cycle::lost_at`]), which can
    /// be past the take's end: the watch moved there, and rests from then
    /// on in no position the cycle names. `None` when there was none, and
    /// in a run kept before this was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lost_s: Option<(f64, f64)>,
}

/// [`Cycled::text`] for a run held in one position.
const HELD_ONE: &str = "The stand held the watch in one position.";

impl Cycled {
    /// The ended run's cycle in words, for its Info, positions in
    /// `names` (Hugh 167 on #3114): "The stand turned the watch, 1 min in
    /// each position after a 20 s settle. The watch stopped in Crown Left
    /// (CL, 6H)." The positions visited are named once, in the sentence
    /// before it; the last sentence only where the record names the
    /// position it stopped in.
    ///
    /// Held in one position throughout, it gives no time in each (#3706).
    pub fn text(&self, names: PositionNames) -> String {
        let mut out = if self.positions.len() == 1 {
            HELD_ONE.to_string()
        } else {
            format!(
                "The stand turned the watch, {} in each position after a {} settle.",
                duration_text(self.each_s),
                duration_text(self.settle_s)
            )
        };
        if let Some(p) = self.stopped_in.as_deref() {
            let named = Position::parse(p).map_or_else(|| p.to_string(), |p| p.label_in(names));
            out += &format!(" The watch stopped in {named}.");
        }
        for v in &self.visits {
            if let Some(why) = v.left_out {
                out += &format!(" {}.", left_out_text(&v.position, why, names));
            }
        }
        out
    }
}

/// A visit in `position` (its common code) left out, and why, in `names`
/// (Hugh 211 on #3415): "Left out a Dial Down visit: the stand moved
/// during it". The plan step's row, the status bar and the run's Info all
/// say this.
pub fn left_out_text(position: &str, why: LeftOut, names: PositionNames) -> String {
    let named = Position::parse(position).map_or_else(|| position.into(), |p| p.words_in(names));
    format!("Left out a {named} visit: {}", why.text())
}

/// [`turned_back_text`] as the status bar says it while the plan runs.
pub fn turned_back_now_text(position: &str, why: LeftOut, names: PositionNames) -> String {
    let said = turned_back_text(position, why, names);
    format!("{said}. The plan goes on.")
}

/// A plan's test turned its stand back to `position` (its common code),
/// the first measurement there not used, and why, in `names` (#3855), as
/// the step's row says it.
pub fn turned_back_text(position: &str, why: LeftOut, names: PositionNames) -> String {
    let named = Position::parse(position).map_or_else(|| position.into(), |p| p.words_in(names));
    format!("Turned back to measure {named} again: {}", why.text())
}

/// Why a plan's stand turns no more once a measurement in `position` isn't
/// used and the plan can't go on, `reason` as the stand gives it (#3855).
pub fn position_fault_text(
    position: &str,
    why: LeftOut,
    reason: &str,
    names: PositionNames,
) -> String {
    let named = Position::parse(position).map_or_else(|| position.into(), |p| p.words_in(names));
    match why {
        LeftOut::Moved => {
            let reason = reason.trim_end_matches('.');
            format!("The stand moved during {named}: {reason}.")
        }
        LeftOut::NotRead => visit_fault_text(why, reason),
    }
}

impl LeftOut {
    /// Why, in the words every surface says it with.
    pub fn text(self) -> &'static str {
        match self {
            LeftOut::Moved => "the stand moved during it",
            LeftOut::NotRead => "the stand couldn't be read",
        }
    }
}

/// The status bar's words as a visit is left out and the run carries on
/// ([`left_out_text`]).
pub fn goes_on_text(position: &str, why: LeftOut, names: PositionNames) -> String {
    format!("{}. The run goes on.", left_out_text(position, why, names))
}

/// Why the stand turns no more once a visit is left out for `why` and the
/// run can't carry on, `reason` as the stand gives it: no turn failed, so
/// it never says one did (Walter 294 on #3523).
pub fn visit_fault_text(why: LeftOut, reason: &str) -> String {
    let said = match why {
        LeftOut::Moved => "The stand moved during a visit",
        LeftOut::NotRead => "The stand couldn't be read",
    };
    format!("{said}: {}.", reason.trim_end_matches('.'))
}

/// Positions given by their codes, joined by spaces (as a cycled run's
/// `position` keeps them), in `names`: "DU, DD, 3 Down" in Hour Down. A code
/// that names no position stays as it is.
pub fn codes_in(joined: &str, names: PositionNames) -> String {
    joined
        .split_whitespace()
        .map(|c| Position::parse(c).map_or_else(|| c.to_string(), |p| p.short_in(names)))
        .collect::<Vec<_>>()
        .join(", ")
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
    /// In a visit with no turn to come (one position): how many of its
    /// Each Position stretches ended with both servos read in place since
    /// it settled, after a hold again, and the last such read, audio
    /// seconds (Norm 262 on #3415, Norm 263 on #3408).
    held_reads: (u32, Option<f64>),
    /// [`Cycled::lost_s`].
    lost_s: Option<(f64, f64)>,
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
            held_reads: (0, None),
            lost_s: None,
        })
    }

    /// What to do at `now_s`, the audio second the beats in `heard` have
    /// been read to, with beats `beat_s` seconds apart (the test's rate,
    /// [`super::beat_s`]). The watch is heard while its last beat is no
    /// more than [`RUN_GAP_BEATS`] beats old, or one more where only one
    /// side is heard ([`Heard::one_side`], #4134). Beats back after a pause that
    /// ended in this visit (a run of [`super::RUN_BEATS`], as [`Heard`]
    /// takes it) make the next turn due at once.
    pub fn next(&self, heard: &Heard, now_s: f64, beat_s: f64) -> Next {
        let here = self.visits.last().expect("a cycle has a visit");
        if heard.silent_s(now_s).is_some_and(|s| s >= PAUSE_S) {
            return Next::Held;
        }
        let Some(to) = self.target() else {
            return Next::Stay;
        };
        // Held by the E-STOP: no turn until All Clear (#3285).
        if self.holding.is_some() {
            return Next::Stay;
        }
        // Left out, the visit measures nothing more: on at once (#3415).
        let done = !here.counts() || heard.broken(here.from_s, now_s);
        // A second lost was not measured, so the turn comes that much
        // later; the Settle counts it (Norm 262 on #3729).
        let heard_s = || {
            let spans = self.counted(now_s);
            spans.iter().map(|&(a, b)| heard.listened_s(a, b)).sum()
        };
        if !done && self.each_s > heard_s() {
            return Next::Stay;
        }
        // By the clock: a watch not heard since sound was lost waits too.
        let gap = RUN_GAP_BEATS + f64::from(heard.one_side);
        if heard.last_s.is_none_or(|l| now_s - l > gap * beat_s) {
            return Next::Unheard;
        }
        Next::Turn(self.positions[to])
    }

    /// The stretches of the visit under way measured by `now_s`.
    fn counted(&self, now_s: f64) -> Vec<(f64, f64)> {
        let here = self.visits.last().map_or(&[][..], std::slice::from_ref);
        measured(here, now_s)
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
            self.held_reads = (0, None);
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
    /// on #3285). In one position its stretches start again there (Norm 263
    /// on #3408).
    pub fn unhold(&mut self, to_s: f64) {
        if let (Some(from), Some(v)) = (self.holding.take(), self.visits.last_mut()) {
            v.held.push((from, to_s.max(from)));
            self.held_reads.0 = 0;
        }
    }

    /// Each visit's Settle, seconds.
    pub fn settle_s(&self) -> f64 {
        self.settle_s
    }

    /// What it was set to: its positions as listed, and each visit's Settle
    /// and Each Position, seconds.
    pub(super) fn settings(&self) -> (&[Position], f64, f64) {
        (&self.positions, self.settle_s, self.each_s)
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

    /// Where the next turn goes, as an index into `positions`: the next in
    /// the list that isn't the position held now. A turn to the position
    /// held is no turn, so the list skips it and the visit goes on with no
    /// new Settle (Norm 193 on #3114). `None` when every position in the
    /// list is the one held; left out, the stand is turned back there. A
    /// visit left out changes no other turn, as one may be asked for before
    /// its end read says so (Vernon 415 on #3523): in DU DU DD a slip in the
    /// first DU goes on to DD, not to the second.
    fn target(&self) -> Option<usize> {
        let here = self.visits.last()?;
        let n = self.positions.len();
        (0..n)
            .map(|k| (self.next + k) % n)
            .find(|&i| self.positions[i].common() != here.position)
            .or_else(|| (!here.counts()).then_some(self.next))
    }

    /// The turn [`Cycle::next`] asked for started at audio second
    /// `from_s` (ending the visit before) and arrived at `at_s`.
    pub fn turned(&mut self, from_s: f64, at_s: f64) {
        self.lost(from_s);
        self.held_reads = (0, None);
        let to = self.target().unwrap_or(self.next);
        self.visits
            .push(visit(self.positions[to], at_s, self.settle_s));
        self.next = (to + 1) % self.positions.len();
    }

    /// The turn [`Cycle::next`] asked for, started at audio second
    /// `from_s`, didn't arrive, and the run carries on (#3415): the visit
    /// it was to begin is left out, nothing of it heard, and the next turn
    /// is to the position after it.
    pub fn missed(&mut self, from_s: f64) {
        self.turned(from_s, from_s);
        if let Some(v) = self.visits.last_mut() {
            v.to_s = Some(from_s);
            v.left_out = Some(LeftOut::Moved);
        }
    }

    /// The visit under way is left out whole, for `why`: nothing says when
    /// in it the stand moved (Norm 262 on #3415). In one position, only
    /// since the stand was last read in place ([`Self::held_to`]), a visit
    /// of its own. Its position's code, for the words, and its start.
    pub fn leave_out(&mut self, why: LeftOut) -> Option<(&str, f64)> {
        if let (_, Some(at)) = std::mem::take(&mut self.held_reads) {
            let since = Visit {
                from_s: at,
                measure_from_s: at,
                held: Vec::new(),
                ..self.visits.last()?.clone()
            };
            self.lost(at);
            self.visits.push(since);
        }
        let v = self.visits.last_mut()?;
        v.left_out = Some(why);
        Some((&v.position, v.from_s))
    }

    /// Whether at `now_s` a visit with no turn to come has run another
    /// Each Position since it settled, so the stand is to be read back
    /// though it stays: at the ends of [`crate::plan::until::spans`]'
    /// stretches, by the clock.
    pub fn read_due(&self, now_s: f64) -> bool {
        let due = |from| now_s - from >= f64::from(self.held_reads.0 + 1) * self.each_s;
        self.target().is_none() && self.settled_s(now_s).is_some_and(due)
    }

    /// The stand was read in place at `at_s`, as [`Self::read_due`] asked.
    pub fn held_to(&mut self, at_s: f64) {
        self.held_reads = (self.held_reads.0 + 1, Some(at_s));
    }

    /// How far the visit under way may be read at `now_s`: with no turn to
    /// come, to the stand's last read in place, so no rule reads a stretch
    /// before its own read.
    pub fn read_to(&self, now_s: f64) -> f64 {
        match (self.target(), self.visits.last()) {
            (None, Some(v)) => self.held_reads.1.unwrap_or(v.from_s),
            _ => now_s,
        }
    }

    /// Whether the visit under way has begun to be measured by `now_s`:
    /// then its end needs a read, whatever ends it.
    pub fn measuring(&self, now_s: f64) -> bool {
        (self.visits.last()).is_some_and(|v| v.to_s.is_none()) && !self.counted(now_s).is_empty()
    }

    /// Whether at `now_s` the watch has settled in a visit still to be
    /// measured, so the stand is to be read as its measuring starts.
    pub fn settled(&self, now_s: f64) -> bool {
        self.settled_s(now_s).is_some()
    }

    /// Since when: the end of its Settle, or of the last hold's.
    fn settled_s(&self, now_s: f64) -> Option<f64> {
        let v = self.visits.last()?;
        let from = (v.held.last()).map_or(v.measure_from_s, |h| h.1.max(v.measure_from_s));
        let there = self.holding.is_none() && v.to_s.is_none() && v.counts();
        (there && now_s >= from).then_some(from)
    }

    /// The turn [`Cycle::next`] asked for, started at audio second
    /// `from_s`, failed part way (the stand stopped, its torque off): the
    /// visit before ends there, and from then on the watch is where the
    /// stand stopped, in no position the cycle names. The caller turns
    /// it no more.
    pub fn lost(&mut self, from_s: f64) {
        if let Some(v) = self.visits.last_mut() {
            v.to_s.get_or_insert(from_s);
        }
    }

    /// The turn [`Self::lost`] ended where the stand stopped, at audio
    /// second `at_s`: it and one Settle after it are not read, as the
    /// watch moved there too; what follows is (Norm 263 on #3484). Nothing
    /// in a visit, or once it is known.
    pub fn lost_at(&mut self, at_s: f64) {
        if let Some(from) = self.away() {
            self.lost_s = Some((from, at_s + self.settle_s));
        }
    }

    /// Since when the watch is in no visit but one is to come: the last
    /// ended, or its turn missed ([`Self::missed`]).
    pub fn away(&self) -> Option<f64> {
        let ended = self.visits.last()?.to_s;
        ended.filter(|_| self.lost_s.is_none())
    }

    /// [`Cycled::lost_s`] of the run so far.
    pub fn lost_s(&self) -> Option<(f64, f64)> {
        self.lost_s
    }

    /// The position of the visit under way: `None` once a turn was
    /// [`Cycle::lost`].
    pub fn here(&self) -> Option<&str> {
        let v = self.visits.last()?;
        v.to_s.is_none().then_some(v.position.as_str())
    }

    /// The cycle in words while it runs, positions in `names`, as the
    /// Power Reserve pane's Positions menu names them: "The stand turns
    /// the watch through DU, DD, CD, CL, CU, CR, 1 min in each after a 20 s
    /// settle." Through one, it gives no time in it (#3706).
    pub fn text(&self, names: PositionNames) -> String {
        if let [p] = self.positions[..] {
            return format!("The stand holds the watch in {}.", p.short_in(names));
        }
        let codes: Vec<String> = self.positions.iter().map(|p| p.short_in(names)).collect();
        format!(
            "The stand turns the watch through {}, {} in each after a {} settle.",
            codes.join(", "),
            duration_text(self.each_s),
            duration_text(self.settle_s)
        )
    }

    /// The position of the last visit: where the stand last held the
    /// watch, still during the turn after it and after a turn
    /// [`Cycle::lost`] (Hugh 167 on #3114).
    pub fn last_held(&self) -> &str {
        last_held(&self.visits)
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
        for v in run.visits.iter().filter(|v| v.counts()) {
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
            hidden: Vec::new(),
            stopped_in,
            visits: run.visits,
            lost_s: self.lost_s,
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
        left_out: None,
    }
}

/// Where the stand last turned the watch in `visits`: the last visit, one
/// it slipped in too, as the watch is still nearest there (Walter 294 on
/// #3523); not a turn that missed ([`Cycle::missed`]), unless all did.
pub fn last_held(visits: &[Visit]) -> &str {
    (visits
        .iter()
        .rfind(|v| v.counts() || v.to_s != Some(v.from_s)))
    .or(visits.last())
    .map_or("", |v| v.position.as_str())
}

/// Of a run that stopped at audio second `end_s` inside the Settle after a
/// turn: where the visit read last before it ended, the turn's start. None
/// where the last visit is read, was left out, or none was read before it
/// (#3681).
pub fn read_before_settle(visits: &[Visit], end_s: f64) -> Option<f64> {
    let (last, before) = visits.split_last()?;
    if !last.counts() || end_s >= last.measure_from_s {
        return None;
    }
    (before.iter())
        .rfind(|v| v.counts() && v.to_s.is_some_and(|to| v.measure_from_s < to))?
        .to_s
}

/// What a cycled run reads of its take up to audio second `end_s`: each
/// visit from the end of its Settle to the next turn's start (or
/// `end_s`), less what the E-STOP held, in order; none of a visit left
/// out ([`Visit::left_out`]). What [`left_out`] leaves is the rest.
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
/// it stopped in. A visit under way hasn't ended, and one left out says so
/// itself ([`left_out_text`]).
pub fn ended_in_settle(visits: &[Visit], stopped_s: Option<f64>) -> Vec<(Position, f64, f64)> {
    (visits.iter())
        .filter(|v| v.counts())
        .filter_map(|v| {
            let end = v.to_s.or(stopped_s)?;
            let p = Position::parse(&v.position)?;
            measured_visit(v, end)
                .is_empty()
                .then_some((p, v.from_s, end))
        })
        .collect()
}

/// Each turn and the Settle after it, up to where the visit is measured
/// from or, left sooner, its end; first the turn to the opening visit,
/// from the take's start, and its Settle (#3720). What no live reading
/// reads, and what is shown as settling (#3484). The time
/// after a turn was [`Cycle::lost`] is in no visit, so not here.
pub fn settlings(visits: &[Visit]) -> Vec<(f64, f64)> {
    let left = visits.iter().map(|v| v.to_s);
    (visits.iter())
        .zip(std::iter::once(None).chain(left))
        .map(|(v, left)| {
            let to = v.to_s.map_or(v.measure_from_s, |t| t.min(v.measure_from_s));
            (left.unwrap_or(0.0), to)
        })
        .filter(|(a, b)| b > a)
        .collect()
}

/// One visit's part of [`measured`]: none of one left out.
fn measured_visit(v: &Visit, end_s: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    if !v.counts() {
        return out;
    }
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

/// The visits left out, from their arrivals to the turns after (or
/// `end_s`): cut out of a run's hours as masks are, while the turns and
/// Settles between visits stay in them.
pub fn unread_visits(visits: &[Visit], end_s: f64) -> Vec<(f64, f64)> {
    (visits.iter())
        .filter(|v| !v.counts())
        .map(|v| (v.from_s, v.to_s.unwrap_or(end_s)))
        .filter(|(a, b)| b > a)
        .collect()
}

/// The position of the visit holding audio second `t` in `visits`.
pub(super) fn position_at(visits: &[Visit], t: f64) -> Option<&str> {
    visits
        .iter()
        .find(|v| v.from_s <= t && v.to_s.is_none_or(|e| t < e))
        .filter(|v| v.counts() && !v.held.iter().any(|&(a, b)| a <= t && t < b))
        .map(|v| v.position.as_str())
}

#[cfg(test)]
#[path = "cycle_tests.rs"]
mod tests;
