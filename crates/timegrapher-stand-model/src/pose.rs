//! The stand's state, and where it puts each part.
//!
//! **Frame.** Millimetres, right-handed: +X to the user's right, +Y away
//! from the user, +Z up; origin on the desk under the riser.
//! **Angles** (stand words, `docs/reference/stand-vocabulary.md`): every
//! angle is measured from 6 down (rotation 0°, tilt 0°, both manual joints
//! set). Rotation + is clockwise as seen from the front, unwrapped: +400°
//! is one full turn and 40°. Tilt + brings the clamp toward the user.

use crate::dims::{self, CRADLE_X, J2, TUBE_SIGN, TUBE_Y};
use crate::geom::{cos, flip, sin, D2R, V3};
use crate::parts::Moves;

/// The stand's held state, degrees: what the app believes the stand is.
/// The crate draws it and decides nothing about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Rotation from 6 down, full turns kept.
    pub rotation_deg: f64,
    /// Tilt from 6 down.
    pub tilt_deg: f64,
    /// The silver tube's manual joint, 0 = set (the I mark whole).
    pub tube_joint_deg: f64,
    /// The cradle's manual joint, 0 = set (on the pad).
    pub cradle_joint_deg: f64,
}

impl State {
    /// 6 down, both manual joints set.
    pub const SIX_DOWN: State = State {
        rotation_deg: 0.0,
        tilt_deg: 0.0,
        tube_joint_deg: 0.0,
        cradle_joint_deg: 0.0,
    };

    /// The servos at `rotation_deg` and `tilt_deg`, both joints set.
    pub fn servos(rotation_deg: f64, tilt_deg: f64) -> State {
        State {
            rotation_deg,
            tilt_deg,
            ..State::SIX_DOWN
        }
    }

    /// Whether both manual joints are set.
    pub fn joints_set(&self) -> bool {
        self.tube_joint_deg == 0.0 && self.cradle_joint_deg == 0.0
    }
}

/// `p` (written with Y toward the user, at the build pose) turned by the
/// manual joints: the cradle's hinge about its own axis, its top toward
/// the user at 6 down; then the tube's seam, turning the lower piece and
/// all on it about the tube's axis.
pub fn manual(p: V3, moves: Moves, s: &State) -> V3 {
    let h = dims::h();
    let [mut x, mut y, mut z] = p;
    if moves.cradled && s.cradle_joint_deg != 0.0 {
        let a = s.cradle_joint_deg * D2R;
        let (dx, dy) = (x - CRADLE_X, y - TUBE_Y);
        x = CRADLE_X + dx * cos(a) - dy * sin(a);
        y = TUBE_Y + dx * sin(a) + dy * cos(a);
    }
    if moves.lower && s.tube_joint_deg != 0.0 {
        let a = TUBE_SIGN * s.tube_joint_deg * D2R;
        let (dy, dz) = (y - TUBE_Y, z - h);
        y = TUBE_Y + dy * cos(a) - dz * sin(a);
        z = h + dy * sin(a) + dz * cos(a);
    }
    [x, y, z]
}

/// Where the level-`level` point `p` (in the model's frame, built at 3
/// down) lies with the servos at `s`: tilt is a right-hand turn of −tilt
/// about +X through the tilt axis; rotation a right-hand turn of
/// (rotation − 90°) about +Y through the rotation axis, the parts being
/// built a quarter turn on from 6 down.
pub fn place(p: V3, level: u8, s: &State) -> V3 {
    let h = dims::h();
    let mut p = p;
    if level >= 2 {
        let a = -s.tilt_deg * D2R;
        let (sa, ca) = (sin(a), cos(a));
        let (y, z) = (p[1] + J2, p[2] - h);
        p = [p[0], -J2 + y * ca - z * sa, h + y * sa + z * ca];
    }
    if level >= 1 {
        let a = (s.rotation_deg - 90.0) * D2R;
        let (sa, ca) = (sin(a), cos(a));
        let (x, z) = (p[0], p[2] - h);
        p = [x * ca + z * sa, p[1], h - x * sa + z * ca];
    }
    p
}

/// A build-pose point (Y toward the user) of a part that moves as `moves`,
/// in world millimetres at state `s`.
pub fn world(p: V3, moves: Moves, s: &State) -> V3 {
    place(flip(manual(p, moves, s)), moves.level, s)
}

/// The direction `n` at the build-pose point `p`, in the world at `s`.
pub fn world_dir(p: V3, n: V3, moves: Moves, s: &State) -> V3 {
    let a = world(p, moves, s);
    let b = world([p[0] + n[0], p[1] + n[1], p[2] + n[2]], moves, s);
    [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
}

/// What moves at `level` alone, with neither manual joint.
pub fn level(level: u8) -> Moves {
    Moves {
        level,
        lower: false,
        cradled: false,
    }
}
