//! A stand turns the watch for a guided test (#3030, "During a test"):
//! one [`Turner`] per station answers the test's turn step. It moves the
//! stand to the next position, waits for it to arrive and leaves its
//! torque off; the test then settles as it does when the user turns the
//! watch, and measures. Both servos are read as a reading starts and
//! again as it ends: if either moved more than [`READBACK_DEG`], the
//! reading is flagged. The stand never moves while a reading is open.
//!
//! **Move order** (math ruling on #3030, Norm 166). The rotation servo
//! turns only with the tilt at 0: into dial up or down the stand rotates
//! first, then tilts; leaving them it tilts back to 0 first. Every tilt a
//! test makes then happens at 3D or 9D, about a level axis, and every pose on the
//! way is one the upright positions already pass. A turn between dial up
//! and dial down at the same rotation is a tilt alone. A servo within
//! [`READBACK_DEG`] of where it is to go counts as there and isn't
//! driven, so measuring again in place moves nothing.
//!
//! What this doesn't do yet: a stand taught position by position (#3030
//! variant B, S8) has no [`Stand`]; S8 gives it a turn. Whether a move
//! shows in a neighbouring station's sound is pre-build check 2 (#3030):
//! if it does, the neighbours' rule joins here.

use crate::session::Position;

use super::controller::{ControlError, Controller};
use super::geometry::{
    Angles, Axis, Move, PlanError, Reading, Role, Stand, StandError, Unreached, COUNTS_PER_TURN,
    EDGE_SLACK_DEG,
};

/// How far a servo may move while a reading is taken before the reading
/// is flagged, degrees: #3030's "if either moved more than 1°".
pub(crate) const READBACK_DEG: f64 = 1.0;

// A movement read-back accepts never reads as outside the limits (math
// ruling on #3032).
const _: () = assert!(EDGE_SLACK_DEG >= READBACK_DEG);

/// Why the stand didn't turn the watch, or a reading couldn't be read
/// back.
#[derive(Debug)]
pub(crate) enum TurnError {
    /// Driving the servos failed. Their torque is off.
    Control(ControlError),
    /// A servo reads outside its limits, or the limits don't reach the
    /// position. Nothing moved.
    Stand(StandError),
    /// A reading is open: the stand never moves while one is taken.
    Reading,
    /// No reading is open to end, or none can start before the stand has
    /// turned the watch to a position.
    NoReading,
}

impl std::fmt::Display for TurnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TurnError::Control(e) => write!(f, "{e}"),
            TurnError::Stand(StandError::Outside { role, .. }) => write!(
                f,
                "the stand's {} servo is outside its limits: jog it back between them",
                role_name(*role)
            ),
            TurnError::Stand(StandError::Unreached(u)) => write!(
                f,
                "the stand's {} servo can't reach {}: {:.0}° is outside its limits",
                role_name(u.role),
                u.position.code(),
                u.need_deg
            ),
            TurnError::Reading => write!(f, "the stand doesn't move while a reading is taken"),
            TurnError::NoReading => write!(f, "no reading is being taken on this stand"),
        }
    }
}

impl std::error::Error for TurnError {}

impl From<ControlError> for TurnError {
    fn from(e: ControlError) -> Self {
        TurnError::Control(e)
    }
}

impl From<StandError> for TurnError {
    fn from(e: StandError) -> Self {
        TurnError::Stand(e)
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Rotation => "rotation",
        Role::Tilt => "tilt",
    }
}

/// Where the stand put the watch: the position, and the angles both
/// servos read once it stopped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Arrived {
    pub(crate) position: Position,
    pub(crate) angles: Angles,
}

/// How far each servo moved while a reading was taken, degrees; `None`
/// for one that now reads outside its limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ReadBack {
    pub(crate) position: Position,
    pub(crate) tilt_moved_deg: Option<f64>,
    pub(crate) rotation_moved_deg: Option<f64>,
}

impl ReadBack {
    /// Whether the reading is flagged: either servo moved more than
    /// [`READBACK_DEG`], or left its limits.
    pub(crate) fn flagged(&self) -> bool {
        [self.tilt_moved_deg, self.rotation_moved_deg]
            .iter()
            .any(|m| m.is_none_or(|d| d > READBACK_DEG))
    }
}

/// Raw counts of both servos as a reading started.
#[derive(Debug, Clone, Copy)]
struct Start {
    tilt: u16,
    rotation: u16,
}

/// One station's stand, turning the watch through a guided test.
pub(crate) struct Turner {
    controller: Controller,
    stand: Stand,
    tilt_id: u8,
    rotation_id: u8,
    /// The position the stand last turned the watch to.
    at: Option<Position>,
    /// Set while a reading is taken.
    reading: Option<Start>,
}

impl Turner {
    /// The stand `stand` on `controller`, its tilt servo on bus ID
    /// `tilt_id` and its rotation servo on `rotation_id`. Moves nothing.
    pub(crate) fn new(controller: Controller, stand: Stand, tilt_id: u8, rotation_id: u8) -> Self {
        Turner {
            controller,
            stand,
            tilt_id,
            rotation_id,
            at: None,
            reading: None,
        }
    }

    fn id(&self, role: Role) -> u8 {
        match role {
            Role::Tilt => self.tilt_id,
            Role::Rotation => self.rotation_id,
        }
    }

    /// Turn the watch to `p`: the test's turn step. Both servos are read
    /// first; if either is outside its limits or the limits miss `p`,
    /// nothing moves. Each move waits for its servo to stop and switches
    /// its torque off. Refused while a reading is open. On any failure
    /// the torque of every servo it has driven goes off where the stand is.
    pub(crate) fn turn_to(&mut self, p: Position) -> Result<Arrived, TurnError> {
        if self.reading.is_some() {
            return Err(TurnError::Reading);
        }
        self.at = None;
        let turned = self.legs(p);
        if turned.is_err() {
            let _ = self.controller.release();
        }
        let angles = turned?;
        self.at = Some(p);
        Ok(Arrived {
            position: p,
            angles,
        })
    }

    /// The moves to `p`, made in order: tilt to 0 if the rotation must
    /// turn, then the rotation, then the tilt.
    fn legs(&mut self, p: Position) -> Result<Angles, TurnError> {
        let tilt = self.controller.read(self.tilt_id)?;
        let rotation = self.controller.read(self.rotation_id)?;
        // Both read inside, and the limits reach `p` and the level tilt
        // the rotation turns at, before anything moves.
        let planned = self.stand.plan(tilt, rotation, p)?;
        let to = self.stand.angles(p).map_err(StandError::Unreached)?;
        let rotates = !there(&planned.rotation);
        if rotates {
            let axis = self.stand.axis(Role::Tilt);
            if axis.limits().place(0.0).is_none() {
                return Err(TurnError::Stand(StandError::Unreached(Unreached {
                    position: p,
                    role: Role::Tilt,
                    need_deg: 0.0,
                    limits: axis.limits(),
                })));
            }
            self.go(Role::Tilt, 0.0, p)?;
            self.go(Role::Rotation, to.rotation_deg, p)?;
        }
        self.go(Role::Tilt, to.tilt_deg, p)?;
        Ok(Angles {
            tilt_deg: self.angle(Role::Tilt)?,
            rotation_deg: self.angle(Role::Rotation)?,
        })
    }

    /// Move the servo playing `role` to `deg` from where it reads now, on
    /// the way to `p`; a servo already there ([`there`]) isn't driven.
    fn go(&mut self, role: Role, deg: f64, p: Position) -> Result<(), TurnError> {
        let axis = *self.stand.axis(role);
        let present = self.controller.read(self.id(role))?;
        let mv = axis.plan(present, deg).map_err(|e| {
            TurnError::Stand(match e {
                PlanError::Outside {
                    past_high_deg,
                    short_of_low_deg,
                } => StandError::Outside {
                    role,
                    past_high_deg,
                    short_of_low_deg,
                },
                PlanError::Unreachable { deg } => StandError::Unreached(Unreached {
                    position: p,
                    role,
                    need_deg: deg,
                    limits: axis.limits(),
                }),
            })
        })?;
        if !there(&mv) {
            self.controller.run(self.id(role), &mv)?;
        }
        Ok(())
    }

    /// The angle the servo playing `role` reads now.
    fn angle(&mut self, role: Role) -> Result<f64, TurnError> {
        let raw = self.controller.read(self.id(role))?;
        match self.stand.axis(role).reading(raw) {
            Reading::Inside { deg } => Ok(deg),
            Reading::Outside {
                past_high_deg,
                short_of_low_deg,
            } => Err(TurnError::Stand(StandError::Outside {
                role,
                past_high_deg,
                short_of_low_deg,
            })),
        }
    }

    /// A reading starts: both servos are read, and the stand won't move
    /// until [`Turner::end_reading`]. Only once it has turned the watch
    /// to a position.
    pub(crate) fn begin_reading(&mut self) -> Result<(), TurnError> {
        if self.at.is_none() {
            return Err(TurnError::NoReading);
        }
        if self.reading.is_some() {
            return Err(TurnError::Reading);
        }
        self.reading = Some(Start {
            tilt: self.controller.read(self.tilt_id)?,
            rotation: self.controller.read(self.rotation_id)?,
        });
        Ok(())
    }

    /// The reading ends: both servos are read back, and how far each
    /// moved since it started is given, with the flag. The stand may move
    /// again after, whether or not the read-back worked.
    pub(crate) fn end_reading(&mut self) -> Result<ReadBack, TurnError> {
        let (Some(start), Some(position)) = (self.reading.take(), self.at) else {
            return Err(TurnError::NoReading);
        };
        let tilt = self.controller.read(self.tilt_id)?;
        let rotation = self.controller.read(self.rotation_id)?;
        Ok(ReadBack {
            position,
            tilt_moved_deg: moved(self.stand.axis(Role::Tilt), start.tilt, tilt),
            rotation_moved_deg: moved(self.stand.axis(Role::Rotation), start.rotation, rotation),
        })
    }

    /// Torque off on both servos where the stand is: Stop, quit or an
    /// error in the test. A reading still open is dropped. Dropping the
    /// turner does the same.
    pub(crate) fn release(&mut self) -> Result<(), TurnError> {
        self.reading = None;
        self.controller.release().map_err(TurnError::from)
    }
}

/// Whether a servo planned to make `mv` is already where it is to go:
/// within [`READBACK_DEG`], the drift a reading accepts unflagged. A
/// servo settles a count or two after its torque goes off (Vernon 232,
/// Norm 164 on #3034), so an exact count would make a Redo at dial up
/// tilt the watch to level and back (Vernon 236 on #3038).
fn there(mv: &Move) -> bool {
    f64::from(mv.travel_counts).abs() * 360.0 / f64::from(COUNTS_PER_TURN) <= READBACK_DEG
}

/// How far a servo set up as `axis` moved from raw count `from` to `to`,
/// degrees, through the one mapping of a reading to an angle; `None`
/// when either reads outside its limits.
fn moved(axis: &Axis, from: u16, to: u16) -> Option<f64> {
    match (axis.reading(from), axis.reading(to)) {
        (Reading::Inside { deg: a }, Reading::Inside { deg: b }) => Some((b - a).abs()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
