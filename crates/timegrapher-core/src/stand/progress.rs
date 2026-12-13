//! No-progress deadline on one planned move (#3142). The controller
//! checks this monotonic clock before every powered transaction. The
//! deadline never delays release and never authorises a further leg.
use super::*;

/// Use the guarded step's no-progress budget.
/// A turn has the same commanded speed but can earn another interval.
const PROGRESS_LIMIT: Duration = GUARDED_ARRIVE_MAX;

/// Smallest whole encoder advance of at least one arrival tolerance.
/// Use a real degree, not a rounded position or the moving flag.
const ADVANCE: u16 = (ARRIVE_DEG * geometry::COUNTS_PER_TURN as f64 / 360.0).ceil() as u16;

// At the slower of the two speed encodings the advance, three polls,
// a lost reply and one more reserved reply fit the nominal interval.
const FINE_SPEED: u16 = (TURN_DEG_PER_S * geometry::COUNTS_PER_TURN as f64 / 360.0) as u16;
const _: () = assert!(
    ADVANCE as f64 / FINE_SPEED as f64
        + 3.0 * ARRIVAL_POLL.as_secs_f64()
        + 2.0 * port::REPLY_TIMEOUT.as_secs_f64()
        <= PROGRESS_LIMIT.as_secs_f64()
);

/// A planned leg is seam-free. Count the direct distance, even when
/// the short way round the encoder would go in the opposite direction.
#[derive(Debug, Clone, Copy)]
pub(super) struct Progress {
    pub(super) id: u8,
    start: u16,
    goal: u16,
    remaining: u16,
    powered: Duration,
    advanced: Duration,
}

impl Progress {
    pub(super) fn new(id: u8, start: u16, goal: u16, now: Duration) -> Self {
        Self {
            id,
            start,
            goal,
            remaining: start.abs_diff(goal),
            powered: now,
            advanced: now,
        }
    }

    /// Keep the 30 s limit independent of every renewed interval. A
    /// reply may use the reserved time, a further attempt may not.
    pub(super) fn check(&self, now: Duration, reserve: Duration) -> Result<()> {
        let id = self.id;
        if now.saturating_sub(self.powered) + reserve > MOVE_TIMEOUT {
            return Err(ControlError::NotArrived { id });
        }
        if now.saturating_sub(self.advanced) + reserve > PROGRESS_LIMIT {
            return Err(ControlError::Stalled { id });
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn elapsed(&self, now: Duration) -> Duration {
        now.saturating_sub(self.advanced)
    }

    /// A new tracking epoch gives a new baseline. Neither the unseen
    /// movement nor a repeat of the new position earns another interval.
    pub(super) fn restart(&mut self, raw: u16) {
        if (self.start.min(self.goal)..=self.start.max(self.goal)).contains(&raw) {
            self.remaining = self.remaining.min(raw.abs_diff(self.goal));
        }
    }

    /// Called only after the good position reply of the moving servo.
    /// A reversal cannot count a second time. Small increments add up.
    pub(super) fn observe(&mut self, raw: u16, now: Duration) -> Result<()> {
        self.check(now, Duration::ZERO)?;
        if (self.start.min(self.goal)..=self.start.max(self.goal)).contains(&raw) {
            let left = raw.abs_diff(self.goal);
            if self.remaining.saturating_sub(left) >= ADVANCE {
                self.remaining = left;
                self.advanced = now;
            }
        }
        Ok(())
    }
}
