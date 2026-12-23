//! A stand's geometry: which servo does what, which way it turns, where
//! its zero is, the limits it keeps inside, and the angles of each test
//! position. No I/O: raw servo readings come in, angles and moves go out.
//!
//! **Wrap-around.** A servo reads one turn only, [`COUNTS_PER_TURN`]
//! counts, and can't tell 10° from 370°. Each servo's limits therefore
//! span less than a full turn and leave a gap of at least [`MIN_GAP_DEG`]
//! the stand never enters. Every raw reading then has exactly one angle
//! inside the limits or lies in the gap, which means the stand was moved
//! by hand or while off ([`Reading::Outside`]); from there nothing moves
//! until the user jogs it back. A planned move runs between two angles
//! inside the limits, so it never crosses the gap, and where an angle can
//! be reached two ways (90° and −270°) it takes the one inside them.
//! Every surface goes through [`Axis::reading`] and [`Axis::plan`]; none
//! does its own modulo.
//!
//! **Angles** (#3030, "Angles to positions"). Rotation is degrees
//! clockwise from the rest pose, 6 Down (dial toward you, 12 at the top), as
//! you look at the dial. Tilt is degrees about the tilt axis, 0 with the
//! dial facing along the rotation axis; + is the way that turns the dial
//! up when the stand is at 3 Down. The watch sits crown toward the clamp
//! (#3030 variant A), so the tilt axis runs along the watch's 12–6 line:
//! a tilt faces the dial up or down only where that line is level, at 3 Down
//! and 9 Down (at 9 Down + turns it down). At 6 Down the same + turns the dial to
//! face the user's left. Each comes from a servo's raw count through its
//! zero and direction.
//!
//! **Positions** come from core's [`Position`] list: an upright
//! position's rotation is the turn that brings its hour to the top
//! ([`Position::top_deg`]), and the Dynamic Poise stops are
//! [`Position::UPRIGHT`]. Nothing here types a position's angle again.

use crate::session::Position;

/// Counts in one turn of the servo's encoder: raw readings run 0 to 4095.
pub(crate) const COUNTS_PER_TURN: u16 = 4096;

/// The smallest gap a servo's limits must leave, degrees: the room that
/// keeps the encoder's seam out of reach, so a reading has one angle. Not
/// set by noise: the reference stand read 0 counts of noise at rest and
/// came to rest within 6 counts (0.53°) of its goal (bench, #3199).
pub(crate) const MIN_GAP_DEG: f64 = 10.0;

/// How far past a limit a reading may lie and still count as inside,
/// degrees: a servo parked at its limit can read a little beyond it, and
/// with the torque off during a reading it may settle further. #3030
/// flags a reading only when a servo moved more than 1° while measuring,
/// so a movement that read-back accepts must never read as outside: the
/// slack is at least that 1° (math ruling on #3032). At both rotation
/// limits the reference stand stopped 3 counts short and stayed (bench,
/// #3199), well inside it. It is less than half of [`MIN_GAP_DEG`], so a
/// reading still has only one angle.
pub(crate) const EDGE_SLACK_DEG: f64 = 1.0;

// Past both limits by the slack, a reading still leaves a gap.
const _: () = assert!(MIN_GAP_DEG > 2.0 * EDGE_SLACK_DEG);

/// Where the rotation's seam lies, degrees from 6 down: +191.25°, the
/// same point as −168.75° (Peter, 15 Dec 2026, plan #3198; bench #3199).
/// It was set halfway between the 16-stop poise stops, which went in
/// #3284. It stays where it was so the reference limits and the bench
/// results still hold. The nearest stops are 12 down (+180°), 11.25° away,
/// and 10:30 down (−135°), 33.75° away.
pub(crate) const ROTATION_SEAM_DEG: f64 = 191.25;

/// The rotation's limits on the reference stand, degrees from 6 Down: the
/// turn but the [`MIN_GAP_DEG`] gap centred on [`ROTATION_SEAM_DEG`],
/// −163.75° to +186.25° (plan #3198, step 1).
pub(crate) const ROTATION_LIMITS_DEG: [f64; 2] = [
    ROTATION_SEAM_DEG + MIN_GAP_DEG / 2.0 - 360.0,
    ROTATION_SEAM_DEG - MIN_GAP_DEG / 2.0,
];

/// The tilt's limits on the reference stand, degrees from level: 5° past
/// dial up and dial down, so a move aimed at either isn't stopped by a
/// limit it sits right on (#3209). On the reference stand at 6 down the
/// cradle cleared +100° and −120° and touched at about +110° and −128°
/// (bench, #3199); it wasn't measured at other rotations.
pub(crate) const TILT_LIMITS_DEG: [f64; 2] = [-95.0, 95.0];

pub(crate) const DEG_PER_TURN: f64 = 360.0;

/// The pose where both servos' angles are 0: 6 Down in Hour Down names, dial
/// toward you, 12 at the top, which is 12H in Witschi's naming
/// (docs/reference/stand-vocabulary.md, section 4).
pub(crate) const REST: Position = Position::H12;

/// What a servo does on the stand (#3030 terms). These are roles, not bus
/// IDs: the prototype's rotation servo is bus ID 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Servo 1, on the stand base: turns the watch about its dial axis.
    Rotation,
    /// Servo 2, carried by the rotation servo: tilts the watch about its
    /// 12–6 line, between dial up and dial down from 3 Down or 9 Down.
    Tilt,
}

impl Role {
    /// The names of its two limits, the − end's then the + end's, as
    /// docs/reference/stand-vocabulary.md (section 5b) gives them: the
    /// rotation's anticlockwise and clockwise limits, the tilt's
    /// clamp-away-from-you and clamp-toward-you limits.
    pub fn limit_names(self) -> [&'static str; 2] {
        match self {
            Role::Rotation => ["anticlockwise", "clockwise"],
            Role::Tilt => ["clamp-away-from-you", "clamp-toward-you"],
        }
    }

    /// Its two ways of turning, the − way's then the + way's, in the
    /// words of docs/reference/stand-vocabulary.md (section 3), for a line
    /// that tells someone which way to jog.
    pub fn way_names(self) -> [&'static str; 2] {
        match self {
            Role::Rotation => [
                "anticlockwise, as seen from the front",
                "clockwise, as seen from the front",
            ],
            Role::Tilt => ["the clamp away from you", "the clamp toward you"],
        }
    }
}

/// Which way the stand turns as the servo's count rises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Direction {
    /// Rising counts turn the watch clockwise as seen from the front
    /// (rotation) or the tilt's + way (the clamp toward you).
    Forward,
    /// Rising counts turn it anticlockwise, or the clamp away from you.
    Reversed,
}

impl Direction {
    pub(crate) fn sign(self) -> i32 {
        match self {
            Direction::Forward => 1,
            Direction::Reversed => -1,
        }
    }
}

/// Why limits can't be used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LimitsError {
    /// A limit is not a finite number.
    NotFinite,
    /// The low limit is not below the high one.
    Empty,
    /// The limits leave less than [`MIN_GAP_DEG`] of the turn free.
    GapTooSmall { gap_deg: f64 },
}

/// The angles one servo keeps between, degrees in the stand's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Limits {
    low_deg: f64,
    high_deg: f64,
}

impl Limits {
    /// Limits from `low_deg` to `high_deg`, leaving a gap of at least
    /// [`MIN_GAP_DEG`].
    pub(crate) fn new(low_deg: f64, high_deg: f64) -> Result<Limits, LimitsError> {
        if !low_deg.is_finite() || !high_deg.is_finite() {
            return Err(LimitsError::NotFinite);
        }
        if low_deg >= high_deg {
            return Err(LimitsError::Empty);
        }
        let gap_deg = DEG_PER_TURN - (high_deg - low_deg);
        if gap_deg < MIN_GAP_DEG {
            return Err(LimitsError::GapTooSmall { gap_deg });
        }
        Ok(Limits { low_deg, high_deg })
    }

    pub(crate) fn low_deg(self) -> f64 {
        self.low_deg
    }

    pub(crate) fn high_deg(self) -> f64 {
        self.high_deg
    }

    /// Halfway between the limits: half a turn from the middle of the gap.
    pub(crate) fn middle_deg(self) -> f64 {
        (self.low_deg + self.high_deg) / 2.0
    }

    /// For an angle `deg` the limits miss, the limit nearer it and the
    /// angle given on that side of it, whole turns apart from `deg`:
    /// (+170°, +180°) for 180° with limits −90° to +170°.
    pub(crate) fn nearer(self, deg: f64) -> (f64, f64) {
        let past_high = (deg - self.high_deg).rem_euclid(DEG_PER_TURN);
        let short_of_low = (self.low_deg - deg).rem_euclid(DEG_PER_TURN);
        if past_high <= short_of_low {
            (self.high_deg, self.high_deg + past_high)
        } else {
            (self.low_deg, self.low_deg - short_of_low)
        }
    }

    /// An angle typed, `deg` itself: refused outside the limits, no whole
    /// turns taken off or added.
    pub(crate) fn typed(self, deg: f64) -> Result<f64, PlanError> {
        if (self.low_deg..=self.high_deg).contains(&deg) {
            Ok(deg)
        } else {
            Err(PlanError::Unreachable { deg })
        }
    }

    /// The one angle equal to `deg` give or take whole turns that lies
    /// inside the limits; `None` when it falls in the gap.
    pub(crate) fn place(self, deg: f64) -> Option<f64> {
        let placed = self.low_deg + (deg - self.low_deg).rem_euclid(DEG_PER_TURN);
        (placed <= self.high_deg).then_some(placed)
    }
}

/// Where a raw reading puts a servo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Reading {
    /// Inside the limits at this angle. It can lie up to
    /// [`EDGE_SLACK_DEG`] past a limit.
    Inside { deg: f64 },
    /// In the gap: moved by hand or while off. How far past the high
    /// limit and short of the low one, degrees, both positive, so the
    /// user can be told which end is nearer.
    Outside {
        past_high_deg: f64,
        short_of_low_deg: f64,
    },
}

/// One servo's move, as the controller is to make it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Move {
    /// The raw count to stop at.
    pub(crate) goal: u16,
    /// The angle it reaches, degrees.
    pub(crate) to_deg: f64,
    /// The signed travel in raw counts along the way inside the limits:
    /// the present count plus this, taken round the turn, is `goal`.
    pub(crate) travel_counts: i32,
    /// Whether that travel passes the encoder's seam (4095 to 0). A
    /// servo told only the goal count would go the other way round,
    /// through the gap; the controller must then move by steps instead,
    /// or have its seam put inside the gap (S3a).
    pub(crate) crosses_seam: bool,
}

impl Move {
    /// How far the move turns the servo, degrees, either way.
    pub(crate) fn travel_deg(&self) -> f64 {
        deg_of(f64::from(self.travel_counts)).abs()
    }
}

/// Why a servo won't move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PlanError {
    /// It reads in the gap: nothing moves until the user jogs it back.
    Outside {
        past_high_deg: f64,
        short_of_low_deg: f64,
    },
    /// The angle asked for lies in the gap.
    Unreachable { deg: f64 },
}

/// One servo of a stand: its role, direction, zero and limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Axis {
    role: Role,
    direction: Direction,
    zero: u16,
    limits: Limits,
}

/// Raw counts per degree, both ways round.
pub(crate) const fn counts_of(deg: f64) -> f64 {
    deg * COUNTS_PER_TURN as f64 / DEG_PER_TURN
}

pub(crate) fn deg_of(counts: f64) -> f64 {
    counts * DEG_PER_TURN / f64::from(COUNTS_PER_TURN)
}

impl Axis {
    /// A servo whose raw count `zero` is angle 0. `None` when `zero` is
    /// not a count of one turn.
    pub(crate) fn new(role: Role, direction: Direction, zero: u16, limits: Limits) -> Option<Axis> {
        (zero < COUNTS_PER_TURN).then_some(Axis {
            role,
            direction,
            zero,
            limits,
        })
    }

    pub(crate) fn limits(&self) -> Limits {
        self.limits
    }

    pub(crate) fn role(&self) -> Role {
        self.role
    }

    pub(crate) fn direction(&self) -> Direction {
        self.direction
    }

    /// The raw count at angle 0.
    pub(crate) fn zero(&self) -> u16 {
        self.zero
    }

    /// Whether the encoder's seam (4095 to 0) lies in the gap. Then no
    /// planned move or jog crosses it, and a goal count alone moves the
    /// servo the way the plan means.
    pub(crate) fn seam_in_gap(&self) -> bool {
        let outside = |raw| matches!(self.reading(raw), Reading::Outside { .. });
        outside(0) && outside(COUNTS_PER_TURN - 1)
    }

    /// The same servo after it was told to read `mid` where it read
    /// `raw` (the servo's own recentring): every count shifts by the same
    /// amount, so its zero moves with them and every angle stays where it
    /// was.
    pub(crate) fn recentred(&self, raw: u16, mid: u16) -> Axis {
        let turn = i32::from(COUNTS_PER_TURN);
        let shift = i32::from(mid) - i32::from(raw);
        Axis {
            zero: (i32::from(self.zero) + shift).rem_euclid(turn) as u16,
            ..*self
        }
    }

    /// Where the raw count `raw` puts the servo: one angle inside the
    /// limits, or the gap. Counts are taken round the turn.
    pub(crate) fn reading(&self, raw: u16) -> Reading {
        let turn = i32::from(COUNTS_PER_TURN);
        let from_zero =
            (self.direction.sign() * (i32::from(raw) - i32::from(self.zero))).rem_euclid(turn);
        let low = self.limits.low_deg - EDGE_SLACK_DEG;
        let deg = low + (deg_of(f64::from(from_zero)) - low).rem_euclid(DEG_PER_TURN);
        if deg <= self.limits.high_deg + EDGE_SLACK_DEG {
            Reading::Inside { deg }
        } else {
            Reading::Outside {
                past_high_deg: deg - self.limits.high_deg,
                short_of_low_deg: self.limits.low_deg + DEG_PER_TURN - deg,
            }
        }
    }

    /// The raw count at angle `deg`.
    fn raw_at(&self, deg: f64) -> u16 {
        let turn = i32::from(COUNTS_PER_TURN);
        let counts = self.direction.sign() * counts_of(deg).round() as i32;
        (i32::from(self.zero) + counts).rem_euclid(turn) as u16
    }

    /// The move from `present_deg` (read from `present`) to `to_deg`.
    fn travel(&self, present: u16, present_deg: f64, to_deg: f64) -> Move {
        let travel_counts = self.direction.sign()
            * (counts_of(to_deg).round() as i32 - counts_of(present_deg).round() as i32);
        let end = i32::from(present) + travel_counts;
        Move {
            goal: self.raw_at(to_deg),
            to_deg,
            travel_counts,
            crosses_seam: !(0..i32::from(COUNTS_PER_TURN)).contains(&end),
        }
    }

    /// The move from raw reading `present` to angle `deg`, which is taken
    /// round the turn to its one place inside the limits. Nothing moves
    /// from the gap.
    pub(crate) fn plan(&self, present: u16, deg: f64) -> Result<Move, PlanError> {
        let present_deg = match self.reading(present) {
            Reading::Inside { deg } => deg,
            Reading::Outside {
                past_high_deg,
                short_of_low_deg,
            } => {
                return Err(PlanError::Outside {
                    past_high_deg,
                    short_of_low_deg,
                })
            }
        };
        let to_deg = self
            .limits
            .place(deg)
            .ok_or(PlanError::Unreachable { deg })?;
        Ok(self.travel(present, present_deg, to_deg))
    }

    /// A jog of `step_deg` (signed, toward dial up or clockwise when
    /// positive) from raw reading `present`. Inside the limits it stops at
    /// a limit rather than enter the gap; a reading in the slack past a
    /// limit stays where it is when jogged further out, so a jog never
    /// moves against its button. From the gap it moves from where the
    /// servo reads and stops at the first limit it reaches: which side of
    /// the gap the stand is truly on can't be known, so a jog never runs
    /// on through the limits from there. A step that is not a finite
    /// number moves nothing.
    pub(crate) fn jog(&self, present: u16, step_deg: f64) -> Move {
        let (deg, low, high) = match self.reading(present) {
            Reading::Inside { deg } => (
                deg,
                self.limits.low_deg.min(deg),
                self.limits.high_deg.max(deg),
            ),
            Reading::Outside { past_high_deg, .. } => (
                self.limits.high_deg + past_high_deg,
                self.limits.high_deg,
                self.limits.low_deg + DEG_PER_TURN,
            ),
        };
        let step = if step_deg.is_finite() { step_deg } else { 0.0 };
        self.travel(present, deg, (deg + step).clamp(low, high))
    }
}

/// A servo that isn't set up yet: no zero, direction or limits, so no
/// angle and no gap. A move of `travel_counts` from raw reading `present`
/// along the counts as they are, for `timegrapher stand` to jog such a
/// servo; `to_deg` is the goal count as degrees of the turn from count 0.
/// It crosses the seam when it would run past count 4095 or below 0.
pub(crate) fn raw_move(present: u16, travel_counts: i32) -> Move {
    let turn = i32::from(COUNTS_PER_TURN);
    let end = i32::from(present) + travel_counts;
    let goal = end.rem_euclid(turn) as u16;
    Move {
        goal,
        to_deg: deg_of(f64::from(goal)),
        travel_counts,
        crosses_seam: !(0..turn).contains(&end),
    }
}

/// [`raw_move`] by `step_deg` (signed, rising counts when positive). A step
/// that is not a finite number moves nothing.
pub(crate) fn raw_jog(present: u16, step_deg: f64) -> Move {
    let step = if step_deg.is_finite() { step_deg } else { 0.0 };
    raw_move(present, counts_of(step).round() as i32)
}

/// A stand's two angles, degrees. Rotation is clockwise from 6 Down as you
/// look at the dial. Tilt + turns the dial up at 3 Down, down at 9 Down, and to
/// face the user's left at 6 Down: the tilt axis runs along the watch's 12–6
/// line, the watch sitting crown toward the clamp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Angles {
    pub(crate) tilt_deg: f64,
    pub(crate) rotation_deg: f64,
}

/// The ways a stand of the reference design (#3030 variant A) can hold
/// the watch in `p`, best first; each is taken round the turn into the
/// limits later. Upright, the rotation that brings `p`'s hour to the top
/// from 6 Down. Lying, the watch is laid from an upright where its 12–6 line,
/// the tilt axis, is level, best by tilting − (clamp away from you): dial
/// up from 9 Down and dial down from 3 Down, the ways that hold the watch
/// furthest from the rotation servo (#3338). Else the other upright with
/// the tilt reversed, since turned half round the same tilt faces the
/// other way (math ruling on #3030).
pub(crate) fn ways(p: Position) -> Vec<Angles> {
    // Typed angles are held as typed, the one way (#3062, A1d2): never
    // taken for lying flat because they have no hour at the top.
    if let Position::Typed(t) = p {
        let (tilt_deg, rotation_deg) = t.angles();
        return vec![Angles {
            tilt_deg,
            rotation_deg,
        }];
    }
    match p.top_deg() {
        Some(top) => vec![upright(top)],
        None => {
            // 3 Down is 9H (9 at the top), 9 Down is 3H; both upright, tilt 0.
            let (best, other) = if p == Position::CH {
                (Position::H3, Position::H9)
            } else {
                (Position::H9, Position::H3)
            };
            let lay = |from: Position, tilt_deg: f64| Angles {
                tilt_deg,
                ..ways(from)[0]
            };
            vec![lay(best, -90.0), lay(other, 90.0)]
        }
    }
}

/// The angles that hold the watch upright with the dial angle `top_deg`
/// (degrees clockwise from 12) at the top: tilt 0, and the rotation that
/// brings that angle to the top from the rest pose. One rule for the
/// named upright positions.
pub(crate) fn upright(top_deg: f64) -> Angles {
    let rest_top = REST.top_deg().unwrap_or(0.0);
    Angles {
        tilt_deg: 0.0,
        // The hour at `top_deg` comes to the top when the watch turns
        // clockwise by (rest_top − top_deg): see crate::pose::turn.
        rotation_deg: (rest_top - top_deg).rem_euclid(DEG_PER_TURN),
    }
}

/// A position the limits miss: which servo, and the angle it needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Unreached {
    pub(crate) position: Position,
    pub(crate) role: Role,
    pub(crate) need_deg: f64,
    pub(crate) limits: Limits,
}

/// Why a stand won't move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum StandError {
    /// A servo reads in the gap: nothing moves until it is jogged back.
    Outside {
        role: Role,
        past_high_deg: f64,
        short_of_low_deg: f64,
    },
    /// The limits don't reach the position.
    Unreached(Unreached),
}

/// Both servos' moves, each planned from where both read. Which goes
/// first is the caller's: a test's turn rotates before it tilts into dial
/// up or down, and tilts back to 0 before it rotates ([`super::turn`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StandMove {
    pub(crate) tilt: Move,
    pub(crate) rotation: Move,
}

/// A stand set up as the reference design: its rotation and tilt servos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stand {
    rotation: Axis,
    tilt: Axis,
}

impl Stand {
    /// `None` when the two servos' roles are not rotation and tilt.
    pub(crate) fn new(rotation: Axis, tilt: Axis) -> Option<Stand> {
        (rotation.role == Role::Rotation && tilt.role == Role::Tilt)
            .then_some(Stand { rotation, tilt })
    }

    /// The servo that plays `role`.
    pub(crate) fn axis(&self, role: Role) -> &Axis {
        match role {
            Role::Rotation => &self.rotation,
            Role::Tilt => &self.tilt,
        }
    }

    /// The first of [`ways`] both limits reach, placed inside them; or
    /// what the best way misses.
    pub(crate) fn angles(&self, p: Position) -> Result<Angles, Unreached> {
        let ways = ways(p);
        for way in &ways {
            if let (Some(tilt_deg), Some(rotation_deg)) = (
                self.tilt.limits.place(way.tilt_deg),
                self.rotation.limits.place(way.rotation_deg),
            ) {
                return Ok(Angles {
                    tilt_deg,
                    rotation_deg,
                });
            }
        }
        let best = ways[0];
        let (axis, need_deg) = if self.tilt.limits.place(best.tilt_deg).is_none() {
            (&self.tilt, best.tilt_deg)
        } else {
            (&self.rotation, best.rotation_deg)
        };
        Err(Unreached {
            position: p,
            role: axis.role,
            need_deg,
            limits: axis.limits,
        })
    }

    /// The positions of the Positions Test and the Dynamic Poise stops
    /// that the limits miss, in [`Position::TEN`]'s order: Set Up names
    /// each.
    pub(crate) fn unreached(&self) -> Vec<Unreached> {
        Position::TEN
            .iter()
            .filter_map(|&p| self.angles(p).err())
            .collect()
    }

    /// The moves from raw readings `tilt_raw` and `rotation_raw` to `p`.
    /// Both servos are read first: if either is in the gap, nothing
    /// moves.
    pub(crate) fn plan(
        &self,
        tilt_raw: u16,
        rotation_raw: u16,
        p: Position,
    ) -> Result<StandMove, StandError> {
        for (axis, raw) in [(&self.tilt, tilt_raw), (&self.rotation, rotation_raw)] {
            if let Reading::Outside {
                past_high_deg,
                short_of_low_deg,
            } = axis.reading(raw)
            {
                return Err(StandError::Outside {
                    role: axis.role,
                    past_high_deg,
                    short_of_low_deg,
                });
            }
        }
        let to = self.angles(p).map_err(StandError::Unreached)?;
        let one = |axis: &Axis, raw, deg| {
            axis.plan(raw, deg).map_err(|e| match e {
                PlanError::Outside {
                    past_high_deg,
                    short_of_low_deg,
                } => StandError::Outside {
                    role: axis.role,
                    past_high_deg,
                    short_of_low_deg,
                },
                PlanError::Unreachable { deg } => StandError::Unreached(Unreached {
                    position: p,
                    role: axis.role,
                    need_deg: deg,
                    limits: axis.limits,
                }),
            })
        };
        Ok(StandMove {
            tilt: one(&self.tilt, tilt_raw, to.tilt_deg)?,
            rotation: one(&self.rotation, rotation_raw, to.rotation_deg)?,
        })
    }
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
pub(crate) mod tests;
