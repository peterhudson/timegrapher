//! The clock a kept run's times are on (#3735, ruled by Felix 88).
//!
//! While a run is heard its clock runs on through sound lost; the take's
//! sound leaves that out. `power-reserve.json` keeps the sound's own
//! seconds and says so ([`Times`]). A file that doesn't is from before:
//! a turned run's times are on the clock it was heard on, as only the app
//! kept those, and are moved as they are read, by the breaks the take
//! lists. A run in one position is read as it stands: the app and `record`
//! kept those on different clocks, and no figure rests on them.

use super::{Ending, Results, PAUSE_S, STOP_AFTER_S};
use crate::breaks::{from_session, read_session, sound_at, Break, MIN_GAP_S};
use crate::take::RECORD;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The clock a kept run's times are on ([`Results::times`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Times {
    /// The seconds of the take's own sound, which leaves out what was lost.
    Sound,
}

impl Results {
    /// These results with every time moved by `to_sound`, from the clock
    /// they were heard on to the seconds of the take's sound, as its file
    /// keeps them; as they are where they are on it already.
    #[must_use]
    pub fn on_sound(mut self, to_sound: impl Fn(f64) -> f64) -> Results {
        if self.times.replace(Times::Sound).is_some() {
            return self;
        }
        let place = |t: &mut f64| *t = to_sound(*t);
        place(&mut self.first_beat_s);
        place(&mut self.last_beat_s);
        let hidden = self.cycle.iter_mut().flat_map(|c| &mut c.hidden);
        for p in self.pauses.iter_mut().chain(hidden) {
            place(&mut p.from_s);
            place(&mut p.to_s);
        }
        for (a, b) in self.read_at.iter_mut().flat_map(|at| &mut at.masked) {
            place(a);
            place(b);
        }
        for v in self.cycle.iter_mut().flat_map(|c| &mut c.visits) {
            place(&mut v.from_s);
            place(&mut v.measure_from_s);
            v.to_s.iter_mut().for_each(place);
            for (a, b) in &mut v.held {
                place(a);
                place(b);
            }
        }
        // The turn that failed is on the same clock (#3714, Felix 88).
        if let Some((a, b)) = self.cycle.as_mut().and_then(|c| c.lost_s.as_mut()) {
            place(a);
            place(b);
        }
        self
    }

    /// These results as read from the take `dir`: those kept before #3735
    /// put right by the breaks its [`RECORD`] lists. An error, in words,
    /// where a turned run's visits can't be placed. With no [`RECORD`],
    /// which the app always writes, they are read as they stand.
    pub(super) fn on_its_sound(self, dir: &Path) -> Result<Results, String> {
        if self.times.is_some() {
            return Ok(self);
        }
        let said = |why| format!("{RECORD}, which says where sound was lost, {why}");
        let lost = match lost_in(dir) {
            Ok(lost) => lost,
            Err(_) if self.cycle.is_none() => return Ok(self),
            Err(why) => return Err(said(why)),
        };
        let Some((breaks, length_s)) = lost else {
            return Ok(self);
        };
        // Ten minutes of sound lost ended a run as a watch's stop does.
        let last_s = sound_at(&breaks, self.last_beat_s);
        let false_stop = self.ending == Ending::Stopped
            && breaks.iter().any(|b| b.audio_s >= last_s)
            && length_s.is_some_and(|l| l - last_s < STOP_AFTER_S);
        let mut r = match self.cycle {
            Some(_) => self.moved(&breaks).map_err(said)?,
            None => self,
        };
        // Its silence at the end, where nothing was lost, so its times are
        // its sound's: a stop not confirmed heard later beats than its last.
        if breaks.is_empty() && r.ending != Ending::StopNotConfirmed {
            r.silent_s = length_s.map(|l| (l - r.last_beat_s).max(0.0));
        }
        if false_stop {
            r.ending = Ending::StopNotConfirmed;
            r.cycle.iter_mut().for_each(|c| c.stopped_in = None);
        }
        Ok(r)
    }

    /// A turned run moved onto its sound by its take's `breaks`, less the
    /// pauses that were lost sound.
    fn moved(self, breaks: &[Break]) -> Result<Results, &'static str> {
        let mut r = self.on_sound(|t| sound_at(breaks, t));
        let Some(c) = r.cycle.as_mut() else {
            return Ok(r);
        };
        // A glitch lists a gap the clock didn't run on by, and nothing
        // tells it from sound lost: each puts a visit early by up to that
        // much, into its own Settle while they come to no more than it.
        let from_s = c.visits.last().map_or(0.0, |v| v.from_s);
        let small = |b: &&Break| b.audio_s <= from_s && b.gap_s < MIN_GAP_S;
        let unsure_s: f64 = breaks.iter().filter(small).map(|b| b.gap_s.max(0.0)).sum();
        if unsure_s > c.settle_s {
            return Err("lists too many short breaks to place its positions");
        }
        let mut positions = std::mem::take(&mut c.pause_positions).into_iter();
        r.pauses.retain(|p| {
            let position = positions.next();
            let heard = p.to_s - p.from_s >= PAUSE_S;
            c.pause_positions.extend(position.filter(|_| heard));
            heard
        });
        Ok(r)
    }
}

/// The breaks the take `dir` lists and its length, seconds; none with no
/// [`RECORD`], and why where it can't say where sound was lost.
#[allow(clippy::type_complexity)]
fn lost_in(dir: &Path) -> Result<Option<(Vec<Break>, Option<f64>)>, &'static str> {
    let Some(json) = read_session(&dir.join(RECORD)).map_err(|_| "can't be read")? else {
        return Ok(None);
    };
    let rate = json["sample_rate"].as_u64().unwrap_or(0) as u32;
    let (breaks, skipped) = from_session(&json, rate);
    let listed = json["breaks"].as_array().map_or(&[][..], Vec::as_slice);
    if skipped > 0 || listed.iter().any(|b| !b["gap_s"].is_number()) {
        return Err("lists a break with no place or no length");
    }
    Ok(Some((breaks, json["duration_s"].as_f64())))
}

#[cfg(test)]
#[path = "times_tests.rs"]
mod tests;
