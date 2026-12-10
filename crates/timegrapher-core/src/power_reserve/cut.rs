//! A run-down the app stopped listening to part way, and started again
//! (#3062, Norm 175 Q7): the computer lost power, or the app was closed
//! or crashed, while a Test Plan ran.
//!
//! - The run keeps true time through the break: the take's breaks carry
//!   each gap ([`crate::clean::true_time`]), and no reading straddles one.
//! - The break is kept as a break with its reason ([`RunBreak`]), never
//!   listed as a [`super::PAUSE_S`] stop: a pause that holds one is dropped.
//! - Resumed to sound, the run goes on; its reserve is first beat to last
//!   as ever.
//! - Resumed to silence, the run listens [`STOP_AFTER_S`] from the restart
//!   before it ends ([`Heard::ending_since`]); a run of [`RUN_BEATS`]
//!   rejoins it, as ever. If none comes, the watch stopped somewhere
//!   between its last beat and the restart ([`Unheard`]), so the reserve
//!   is a range, from the first beat to each, never one figure.
//! - No position is named for that stop unless the stand's read-back at
//!   the restart agrees within [`READBACK_DEG`] with the position it held
//!   at the cut ([`ReadBack::flagged`]); then that position is named.
//!
//! [`RUN_BEATS`]: super::RUN_BEATS
//! [`Heard::ending_since`]: super::Heard::ending_since
//! [`READBACK_DEG`]: crate::stand::turn::READBACK_DEG

// The app resumes a run after a power cut in #3062's step A7; until then
// these are called by their tests alone.
#![cfg_attr(not(test), allow(dead_code))]

use super::{cycle, run_text, Ending, Results, STOP_AFTER_S};
use crate::breaks::Break;
use crate::clock::ClockFit;
use crate::session::Position;
use crate::stand::turn::ReadBack;
use serde::{Deserialize, Serialize};

/// Why listening stopped at a break.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The app wasn't running: the computer lost power, or the app was
    /// closed or stopped, and a Test Plan was resumed after.
    AppStopped,
}

impl Reason {
    /// The reason in words, the same on every surface.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Reason::AppStopped => "the app wasn't running",
        }
    }
}

/// A break in a run, in `power-reserve.json` (`breaks`): listening
/// stopped after audio second `audio_s` of the take and started again
/// `gap_s` true seconds later, for `reason`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RunBreak {
    pub audio_s: f64,
    pub gap_s: f64,
    pub reason: Reason,
}

impl RunBreak {
    /// The break in words: "Not listened to for 2:13:00 while the app
    /// wasn't running". A gap kept as none (the computer's clock set back
    /// across the cut) has no known length, and none is given: "Not
    /// listened to while the app wasn't running" (Hugh 153).
    pub(crate) fn text(&self) -> String {
        if self.gap_s <= 0.0 {
            return format!("Not listened to while {}", self.reason.text());
        }
        format!(
            "Not listened to for {} while {}",
            crate::breaks::lost_text(self.gap_s),
            self.reason.text()
        )
    }
}

/// A run whose watch was heard last before a break and never after it:
/// it stopped between its last beat and the restart, and its reserve is
/// a range ([`Results::stopped_unheard`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unheard {
    /// The restart: the audio second listening started again.
    pub restart_s: f64,
    /// True seconds from the first beat heard to the restart: the most
    /// the run can have been ([`Results::run_s`] is the least).
    pub run_to_restart_s: f64,
    /// The position the watch stopped in, only where the stand's
    /// read-back at the restart agreed with the position it held at the
    /// cut; `None` otherwise.
    pub stopped_in: Option<String>,
}

impl Unheard {
    /// The run as a range, the least `run_s` first: "between 41 h 12 min
    /// and 43 h 30 min".
    pub(crate) fn run_words(&self, run_s: f64) -> String {
        format!(
            "between {} and {}",
            run_text(run_s),
            run_text(self.run_to_restart_s)
        )
    }

    /// When the watch stopped, as a range of times on this computer's
    /// clock: "Stopped between 17 Nov 22:42 and 18 Nov 01:05".
    pub(crate) fn stopped_text(&self, r: &Results) -> String {
        self.stopped_text_in(r, &chrono::Local)
    }

    fn stopped_text_in<Tz: chrono::TimeZone>(&self, r: &Results, tz: &Tz) -> String
    where
        Tz::Offset: std::fmt::Display,
    {
        let at = |run_s: f64| {
            super::last_beat_in(&r.started_utc, r.first_beat_s, run_s, tz).unwrap_or_default()
        };
        format!(
            "Stopped between {} and {}",
            at(r.run_s),
            at(self.run_to_restart_s)
        )
    }
}

impl Results {
    /// These results, for a run the app stopped listening to at each of
    /// `cuts` and resumed after: kept as [`RunBreak`]s, never as pauses.
    /// `cuts` are the take's breaks where the app stopped, each one of
    /// `breaks`, all the take's breaks, which with `clock` give true time
    /// ([`crate::clean::true_time`]). `read_back` is the stand's read-back
    /// at the restart against the position it held at the cut, where it
    /// has a stand and could read it.
    ///
    /// Call it after the run is read ([`super::of_test`]) and, for a cycled
    /// run, after [`cycle::Cycle::keep`]: a pause holding a cut is dropped,
    /// with its position. A watch that stopped (no beat for
    /// [`STOP_AFTER_S`]) and was last heard less than [`STOP_AFTER_S`]
    /// before a cut stopped unheard ([`Unheard`]); one silent that long
    /// at the cut was heard to stop before it.
    pub(crate) fn cut(
        mut self,
        cuts: &[Break],
        clock: Option<&ClockFit>,
        breaks: &[Break],
        read_back: Option<&ReadBack>,
    ) -> Results {
        let mut cuts = cuts.to_vec();
        cuts.sort_by(|a, b| a.audio_s.total_cmp(&b.audio_s));
        self.breaks = cuts
            .iter()
            .map(|b| RunBreak {
                audio_s: b.audio_s,
                gap_s: b.gap_s.max(0.0),
                reason: Reason::AppStopped,
            })
            .collect();
        self.drop_pauses_at_cuts();
        self.split_visits_at_cuts();
        // A watch already silent for `STOP_AFTER_S` at the cut was heard
        // to stop before it: that stop is known, no range (Hugh 153, Norm 182).
        let last = self.last_beat_s;
        let restart = (self.ending == Ending::Stopped)
            .then(|| cuts.iter().find(|b| b.audio_s >= last))
            .flatten()
            .filter(|b| b.audio_s < last + STOP_AFTER_S);
        self.stopped_unheard = restart.map(|b| {
            let true_s = |t: f64| crate::clean::true_time(clock, breaks, t);
            Unheard {
                restart_s: b.audio_s,
                run_to_restart_s: true_s(b.audio_s) - true_s(self.first_beat_s),
                stopped_in: named(self.held_at(b.audio_s), read_back),
            }
        });
        if let (Some(u), Some(c)) = (&self.stopped_unheard, self.cycle.as_mut()) {
            c.stopped_in = u.stopped_in.clone();
        }
        self
    }

    /// Drop every pause that holds a cut, and its position in a cycled
    /// run: the break stands in its place.
    fn drop_pauses_at_cuts(&mut self) {
        let holds = |from: f64, to: f64| {
            self.breaks
                .iter()
                .any(|b| from <= b.audio_s && b.audio_s <= to)
        };
        let keep: Vec<bool> = self
            .pauses
            .iter()
            .map(|p| !holds(p.from_s, p.to_s))
            .collect();
        let mut k = keep.iter();
        self.pauses.retain(|_| *k.next().unwrap_or(&true));
        if let Some(c) = self.cycle.as_mut() {
            if c.pause_positions.len() == keep.len() {
                let mut k = keep.iter();
                c.pause_positions.retain(|_| *k.next().unwrap_or(&true));
            }
        }
    }

    /// Split every visit of a cycled run that holds a cut into two
    /// visits of its position, the first ending at the cut and the second
    /// measured from the restart: nothing turned the watch, so no new
    /// Settle, and a walk point (one visit, Norm 175 Q3) never spans the
    /// break, which true time would count as unread (Norm 180 on #3071).
    fn split_visits_at_cuts(&mut self) {
        let Some(c) = self.cycle.as_mut() else {
            return;
        };
        for b in &self.breaks {
            let t = b.audio_s;
            let Some(i) = c
                .visits
                .iter()
                .position(|v| v.from_s < t && v.to_s.is_none_or(|e| t < e))
            else {
                continue;
            };
            let after = super::Visit {
                position: c.visits[i].position.clone(),
                from_s: t,
                measure_from_s: t,
                to_s: c.visits[i].to_s,
            };
            let before = &mut c.visits[i];
            before.measure_from_s = before.measure_from_s.min(t);
            before.to_s = Some(t);
            c.visits.insert(i + 1, after);
        }
    }

    /// The position the stand held at audio second `t`: a cycled run's
    /// visit then, else the one position the run ran in.
    fn held_at(&self, t: f64) -> Option<Position> {
        let code = match &self.cycle {
            Some(c) => cycle::position_at(&c.visits, t)?,
            None => self.position.as_str(),
        };
        Position::parse(code)
    }
}

/// The position to name for a stop inside a break: `held`, the position
/// at the cut, only when the stand's read-back at the restart is of that
/// position and agrees ([`ReadBack::flagged`] not set). Without a
/// read-back nothing is named: a stop there is unknown.
fn named(held: Option<Position>, read_back: Option<&ReadBack>) -> Option<String> {
    let (held, rb) = (held?, read_back?);
    (rb.position == held && !rb.flagged()).then(|| held.common().to_string())
}

#[cfg(test)]
#[path = "cut_tests.rs"]
mod tests;
