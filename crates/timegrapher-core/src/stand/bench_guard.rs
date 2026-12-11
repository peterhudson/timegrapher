//! Guarded steps (#3099, Norm 201): the servos move only under power,
//! from the jogs, and never by hand. A step that may meet a taut tilt
//! cable (Set Up's Reach step, and the rotation's jogs while its cable
//! wind isn't known) goes at [`Pace::Guarded`]: at most
//! [`GUARDED_STEP_MAX_DEG`], and if it doesn't arrive within
//! [`GUARDED_ARRIVE_MAX`] or reports a fault, its torque goes off and it
//! has **stalled**. After a stall a servo steps only back the way it came
//! (the other raw sign); the first step back that moves clears the stall.

use super::*;
use crate::stand::controller::{GUARDED_ARRIVE_MAX, GUARDED_STEP_MAX_DEG};

/// A stall kept for one servo: the raw sign of the step that stalled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stall {
    id: u8,
    sign: i32,
}

impl Bench {
    /// The raw count sign (+ rising) of the step that stalled the servo
    /// on `id`, if it stalled and hasn't stepped back since.
    pub(crate) fn stalled(&self, id: u8) -> Option<i32> {
        self.stalls.iter().find(|s| s.id == id).map(|s| s.sign)
    }

    /// A guarded jog of the servo on `id` by `step_deg`, in
    /// [`Bench::jog`]'s frame and planned as it plans one, at
    /// [`Pace::Guarded`]. Refused over [`GUARDED_STEP_MAX_DEG`], and
    /// after a stall the same way.
    pub(crate) fn guarded_jog(&mut self, id: u8, step_deg: f64) -> Result<Moved, String> {
        guarded_size(step_deg)?;
        let (present, mv) = self.plan_jog(id, step_deg)?;
        self.guarded_move(id, present, &mv)?;
        let row = self.guarded_make(id, present, &mv)?;
        Ok(self.moved(None, 0, vec![row]))
    }

    /// Refused if a step of `travel_counts` on `id` goes the way it last
    /// stalled.
    pub(super) fn guarded_move(&mut self, id: u8, _present: u16, mv: &Move) -> Result<(), String> {
        match self.stalled(id) {
            Some(s) if mv.travel_counts.signum() == s => Err(STALLED_WORDS.into()),
            _ => Ok(()),
        }
    }

    /// [`Bench::make`] at [`Pace::Guarded`], keeping a stall.
    pub(super) fn guarded_make(
        &mut self,
        id: u8,
        present: u16,
        mv: &Move,
    ) -> Result<MoveRow, String> {
        let sign = mv.travel_counts.signum();
        let made = self.make_paced(id, present, mv, Pace::Guarded);
        match &made {
            Err(e) if e.contains(STALLED_MARK) => {
                self.stalls.retain(|s| s.id != id);
                self.stalls.push(Stall { id, sign });
                return Err(STALLED_WORDS.into());
            }
            // Only a step back that moved clears a stall (Norm 202): one
            // that failed leaves the stand where it stalled.
            Ok(row) if row.to_raw != row.from_raw && self.stalled(id) == Some(-sign) => {
                self.stalls.retain(|s| s.id != id);
            }
            _ => {}
        }
        made
    }
}

/// Refused: a guarded step over [`GUARDED_STEP_MAX_DEG`].
pub(crate) fn guarded_size(step_deg: f64) -> Result<(), String> {
    match step_deg.is_finite() && step_deg.abs() <= GUARDED_STEP_MAX_DEG {
        true => Ok(()),
        false => Err(format!(
            "here a step is at most {GUARDED_STEP_MAX_DEG}°, so it can't go far into a taut \
             cable"
        )),
    }
}

/// What a stall's error holds ([`ControlError::Stalled`]'s words).
const STALLED_MARK: &str = "stalled before it arrived";

/// A stall, and a step the way it stalled, in words (Norm 201: shown to
/// the person as the cable going taut).
pub(crate) const STALLED_WORDS: &str = "it stopped: the tilt cable may be taut that way. Jog back \
     the way it came";

// A stall is seen within its time.
const _: () = assert!(GUARDED_ARRIVE_MAX.as_millis() > 0);
