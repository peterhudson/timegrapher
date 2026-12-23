//! Both servos as a turn's own checks read them, for the Stand pane
//! (#3510): while a [`super::turn::Turner`] turns the watch, each check of
//! the moving servo ([`Controller::arrive`]) also reads the resting one,
//! and [`Live`] keeps the stand's Details as last read, so the pane shows
//! the values, and draws the stand, as it turns. A reading here is only
//! shown: it never makes a position known.
//!
//! [`Controller::arrive`]: super::controller::Controller

use std::sync::{Arc, Mutex, MutexGuard};

use super::bench::Details;
use super::feetech::{Answer, Present};
use super::geometry::Axis;

/// The [`Details`] a stand's turns last read, shared between the thread
/// that turns it and the app: one per stand, kept from turn to turn.
#[derive(Debug, Clone, Default)]
pub struct Live(Arc<Mutex<Last>>);

#[derive(Debug, Default)]
struct Last {
    /// How many times they were read: another number is another read.
    reads: u64,
    details: Option<Details>,
}

impl Live {
    fn lock(&self) -> MutexGuard<'_, Last> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The Details last read as the stand turned, and the read's number;
    /// None before its first turn, or since [`Live::clear`].
    pub fn last(&self) -> Option<(u64, Details)> {
        let l = self.lock();
        l.details.clone().map(|d| (l.reads, d))
    }

    /// Something other than a turn moves the stand (Set Up): where its
    /// last turn read it no longer holds.
    pub fn clear(&self) {
        self.lock().details = None;
    }

    fn tell(&self, d: &Details) {
        let mut l = self.lock();
        l.reads += 1;
        l.details = Some(d.clone());
    }
}

/// What a controller tells a stand's [`Live`] as it moves: the stand's
/// Details as read whole before the move, brought up to date by each
/// check.
pub(crate) struct Feed {
    live: Live,
    details: Details,
    /// Each servo's bus ID, and how its count is an angle.
    servos: [(u8, Option<Axis>); 2],
}

impl Feed {
    /// A feed to `live` from `details`, just read whole.
    pub(super) fn new(live: Live, details: Details, servos: [(u8, Option<Axis>); 2]) -> Feed {
        live.tell(&details);
        Feed {
            live,
            details,
            servos,
        }
    }

    /// The bus ID of the servo that rests while the one on `id` moves.
    pub(super) fn resting(&self, id: u8) -> Option<u8> {
        self.servos.iter().map(|s| s.0).find(|s| *s != id)
    }

    /// The servo on `id` read `now` at count `raw`, its torque `torque_on`
    /// where that is known.
    pub(super) fn read(
        &mut self,
        id: u8,
        raw: u16,
        now: &Answer<Present>,
        torque_on: Option<bool>,
    ) {
        let axis = (self.servos.iter()).find_map(|s| s.1.filter(|_| s.0 == id));
        if let Some(row) = self.details.servo_mut(id) {
            row.now(raw, now, torque_on, axis.as_ref());
            self.live.tell(&self.details);
        }
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
