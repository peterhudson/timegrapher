//! The stand's three cables, solved as springy rods: controller to the
//! rotation servo, rotation servo to the tilt servo, and the microphone's
//! cable from the brass cap to the edge of the desk.
//!
//! Each cable is a chain of equal pieces hinged at joints, so its length
//! is exact and its first piece leaves its plug straight. Each joint bends
//! (and a flat cable twists) against a spring, never bends tighter than the
//! cable's smallest radius, and a flat cable has no joint that bends
//! across its width. The shape is where the springs, gravity, the far plug
//! and contact with the stand, the desk and each other balance: the three
//! cables brought to rest together as one energy (see [`crate::rest`]).
//!
//! The owner's numbers (9 and 11 Dec): servo cables 8 in, sleeved flat
//! 5.5 × 2.5, bend no tighter than R7 the easy way and not at all the
//! other; the microphone cable Ø5, R20, 40 cm to the desk's edge, which
//! holds it. Estimates: the stiffness and where the desk's edge is.
//!
//! **A pure function of the held state** (Norm 200, #3135, Q1). The state
//! is rounded to 0.1° first. From 6 down with both joints set, the solve
//! walks one fixed path in 1° steps: rotation at tilt 0 from 0 to the
//! held rotation, then tilt the same way, then the tube's joint, then the
//! cradle's, each leg's last step short to land on the held angle; then
//! the end settle at the held state. The shapes are cached at the 2° grid
//! points of the rotation and tilt legs. Each step is solved to rest within a
//! fixed cap ([`rest::STEP_CAP`], [`rest::HELD_CAP`]); nothing depends on time or
//! on how the app reached the state. The rotation leg is the same for
//! every state, so [`Solver`] keeps it as a ring of cached shapes; a
//! cached answer equals a cold solve bit for bit.
//!
//! The solver's physics is the approved model page's (the owner, 11 Dec,
//! #3135 comment 7633365656), ported line for line; its contact fix comes
//! from the frozen page that follows.

use crate::contact::{Contact, Other};
use crate::dims::{self, *};
use crate::geom::{self, add, cross, dot, len, mul, sub, turn, unit, V3};
use crate::ink;
use crate::parts::Moves;
use crate::pose::{self, State};
use crate::{frozen, rest};

/// Points per cable.
pub const POINTS: usize = 40;
/// The grid the fixed path caches, tenths of a degree (2°).
pub const GRID_TENTHS: i32 = 20;
/// The fixed path's step, tenths of a degree (2°, the grid's own; Norm 200
/// on #3144, 7646521242, item 4: if the full sweep caps any step, the
/// whole path goes back to 1°).
pub const PATH_TENTHS: i32 = 20;
/// A contact deeper than this, mm, pulls more microphone cable over the
/// desk's edge (the frozen page's; the checks' surface depth).
pub const DEEP_MM: f64 = 0.3;
/// The microphone cable over the desk's edge: short of the edge by more
/// than this, mm, it pulls more over; within the give-back gap it tries
/// giving 1 mm back.
const EDGE_GAP_MM: f64 = 0.5;
const GIVE_BACK_GAP_MM: f64 = 0.1;
const PULL_MIN_MM: f64 = 2.0;
const PULLS: usize = 8;

/// The undamped step's fallbacks from the exact matrix (it was not
/// definite) to the step matrix, over the solves of a path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fallbacks {
    /// Solves (each rest solve of each step, the multiplier rounds and the
    /// desk-edge legs counted apart).
    pub solves: usize,
    /// Solves with at least one fallback.
    pub with: usize,
    /// Fallbacks in all.
    pub total: usize,
    /// The most in one solve.
    pub most: usize,
}

impl Fallbacks {
    pub(crate) fn add(&mut self, n: usize) {
        self.solves += 1;
        self.with += usize::from(n > 0);
        self.total += n;
        self.most = self.most.max(n);
    }
}

/// What the guard on every accepted iteration did (Norm 200 on #3144,
/// 7651424960, item 3), over a solve or a path's solves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Guards {
    /// Trial steps rejected (and the step shortened) for moving a cable
    /// point more than [`crate::rest::GUARD_MOVE_MM`].
    pub capped: usize,
    /// Trial steps rejected for putting a centre line into a part or too
    /// near another cable's.
    pub shortened: usize,
    /// Solves that could not go on within the guard (the state can't be
    /// shown).
    pub stuck: usize,
}

impl Guards {
    pub(crate) fn count(self, capped: bool, shortened: bool) -> Guards {
        Guards {
            capped: self.capped + usize::from(capped),
            shortened: self.shortened + usize::from(shortened),
            ..self
        }
    }

    pub(crate) fn stuck(self) -> Guards {
        Guards {
            stuck: self.stuck + 1,
            ..self
        }
    }

    pub(crate) fn add(&mut self, g: Guards) {
        self.capped += g.capped;
        self.shortened += g.shortened;
        self.stuck += g.stuck;
    }
}

/// One cable's make: length, cross-section, bend limit and stiffness.
#[derive(Debug, PartialEq)]
pub struct Make {
    pub length: f64,
    pub width: f64,
    pub thick: f64,
    pub bend_r: f64,
    pub flat: bool,
    /// How far 100 mm held out level sags, mm (the easy way).
    pub droop: f64,
    /// Twist stiffness over bending stiffness.
    pub twist: f64,
    /// How much more of itself the cable can pull over a fixed edge, mm
    /// (the microphone cable over the desk's edge; 0 for a cable plugged
    /// at both ends).
    pub spare: f64,
}

impl Make {
    /// Angles at each joint: a flat cable's twist and easy bend; a round
    /// cable's twist and two bends (Norm 200 on #3144, 7651451279).
    pub(crate) fn per(&self) -> usize {
        if self.flat {
            2
        } else {
            3
        }
    }

    /// The core's radius: a round cable's half-width, a flat one's
    /// half-thickness.
    pub(crate) fn radius(&self) -> f64 {
        if self.flat {
            self.thick / 2.0
        } else {
            self.width / 2.0
        }
    }

    /// The core's half-width across, along the width axis: a flat cable's
    /// (width − thickness) / 2; none for a round one.
    pub(crate) fn reach(&self) -> f64 {
        if self.flat {
            (self.width - self.thick) / 2.0
        } else {
            0.0
        }
    }

    /// Piece `j`'s core, laid as `s`.
    pub(crate) fn core(&self, s: &Shape, j: usize) -> crate::deepest::Core {
        crate::deepest::Core {
            a: s.p[j],
            b: s.p[j + 1],
            w: s.frames[j.min(s.frames.len() - 1)][0],
            reach: self.reach(),
        }
    }
}

pub const SERVO_CABLE: Make = Make {
    length: 203.0,
    width: 5.5,
    thick: 2.5,
    bend_r: 7.0,
    flat: true,
    droop: 5.0,
    twist: 2.0,
    spare: 0.0,
};

pub const MIC_CABLE: Make = Make {
    length: 400.0,
    width: 5.0,
    thick: 5.0,
    bend_r: 20.0,
    flat: false,
    droop: 4.0,
    // An isotropic jacket, ν ≈ 0.35 (Hugh 172 on #3144, 7651446417; an
    // estimate).
    twist: 1.0 / 1.35,
    spare: 250.0,
};

/// A capsule (a segment and a radius) or an oriented box (centre, axes,
/// half sizes) a cable can't pass through, in world mm, with the part it
/// belongs to.
#[derive(Clone, Debug)]
pub struct Obstacles {
    pub capsules: Vec<(V3, V3, f64, &'static str)>,
    pub boxes: Vec<(V3, [V3; 3], V3, &'static str)>,
    /// What moves each capsule, then each box (in their orders): the
    /// part's own frame, for friction on it.
    pub moves: Vec<Moves>,
}

impl Obstacles {
    /// What moves the part a contact's thing id names (the desk 0, then
    /// each capsule, then each box); `None` for the desk or a cable.
    pub(crate) fn moves_of(&self, id: usize) -> Option<Moves> {
        id.checked_sub(1).and_then(|k| self.moves.get(k).copied())
    }
}

/// The stand's parts as the cables meet them at `s`.
pub fn obstacles(s: &State) -> Obstacles {
    let (rt, h, y, ty, cx) = (dims::r(), dims::h(), J2, TUBE_Y, CRADLE_X);
    let z = U_R + FEET;
    let mut o = Obstacles {
        capsules: Vec::new(),
        boxes: Vec::new(),
        moves: Vec::new(),
    };
    let (mut cap_moves, mut box_moves) = (Vec::new(), Vec::new());
    let w = |p: V3, lv: u8| pose::world(p, pose::level(lv), s);
    let mut capsule = |a: V3, b: V3, rad: f64, lv: u8, name| {
        o.capsules.push((w(a, lv), w(b, lv), rad, name));
        cap_moves.push(pose::level(lv));
    };
    capsule([0.0, 0.0, FEET + 15.0], [0.0, 0.0, rt], RISER_R, 0, "Riser");
    // The base's legs stand on the desk, so nothing passes under them:
    // each leg is solid down to the desk.
    for zz in [z, 0.0] {
        for sx in [-1.0, 1.0] {
            let name = if sx < 0.0 { "Left leg" } else { "Right leg" };
            capsule(
                [sx * LEG_X, LEG_TIP, zz],
                [sx * LEG_X, CORNER, zz],
                U_R,
                0,
                name,
            );
            capsule([sx * LEG_X, CORNER, zz], [sx * 34.4, 5.9, zz], U_R, 0, name);
            capsule([sx * 34.4, 5.9, zz], [sx * 28.5, 0.0, zz], U_R, 0, name);
        }
    }
    for zz in [z, 0.0] {
        capsule([-28.5, 0.0, zz], [28.5, 0.0, zz], U_R, 0, "Back bar");
    }
    let mut cuboid = |c: V3, half: V3, lv: u8, name| {
        let m = pose::level(lv);
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .map(|n| pose::world_dir(c, n, m, s));
        o.boxes.push((pose::world(c, m, s), axes, half, name));
        box_moves.push(m);
    };
    cuboid(
        [0.0, 0.0, rt + 24.615],
        [12.37, 16.0, 22.615],
        0,
        "Rotation servo",
    );
    cuboid(
        [0.0, 0.0, rt + 7.95],
        [10.25, 18.1, 7.95],
        0,
        "0008 bracket A",
    );
    cuboid([0.0, -31.25, 11.0], [27.25, 22.75, 11.0], 0, "Controller");
    cuboid([0.0, 20.135, h], [10.0, 4.14, 10.0], 1, "Rudder plate");
    // Bracket B's plate, which closes the gap round the rotation axis
    // between the rudder plate and the bracket (frozen page, patch 10).
    cuboid(
        [0.0, 25.27, h],
        [18.1, 1.0, 10.25],
        1,
        "0008 bracket B plate",
    );
    cuboid([0.0, 33.22, h], [18.1, 6.95, 10.25], 1, "0008 bracket B");
    cuboid([0.0, 48.885, h], [16.0, 22.615, 12.37], 1, "Tilt servo");
    cuboid([0.0, y + 7.7, h], [20.6, 18.2, 10.5], 2, "0007 bracket C");
    let mut capsule = |a: V3, b: V3, rad: f64, m: Moves, name| {
        let (a, b) = (pose::world(a, m, s), pose::world(b, m, s));
        o.capsules.push((a, b, rad, name));
        cap_moves.push(m);
    };
    let lv2 = pose::level(2);
    capsule([-40.0, ty, h], [4.0, ty, h], 12.0, lv2, "Silver tube");
    capsule([16.0, ty, h], [24.0, ty, h], 7.5, lv2, "Brass cap");
    let cradled = Moves {
        level: 2,
        lower: true,
        cradled: true,
    };
    let (c0, c1) = ([cx, ty, h - CRADLE_BOTTOM], [cx, ty, h + CRADLE_TOP]);
    capsule(c0, c1, 21.0, cradled, "Cradle");
    cap_moves.extend(box_moves);
    o.moves = cap_moves;
    o
}

/// A cable's end: where it is, the way it leaves, and the plug's width
/// (the way a flat cable's width lies).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    pub at: V3,
    pub out: V3,
    pub width: V3,
}

/// The cables' ends at a state: the controller's connector, the rotation
/// servo's two ports, a tilt servo port (on the side that is on top at 6
/// down), the brass cap's tip, and the desk's edge.
#[derive(Clone, Copy, Debug)]
pub struct Ends {
    pub controller: End,
    pub servo1: [End; 2],
    pub servo2: End,
    pub cap: End,
    pub desk: End,
}

/// Where the desk's edge holds the microphone cable: 12 cm behind the
/// riser and 6 cm to the user's right (an estimate).
pub const DESK_EDGE: V3 = [60.0, 120.0, 2.5];

pub fn ends(s: &State) -> Ends {
    let (rt, h) = (dims::r(), dims::h());
    let end = |p: V3, n: V3, w: V3, lv: u8| {
        let m = pose::level(lv);
        End {
            at: pose::world(p, m, s),
            out: pose::world_dir(p, n, m, s),
            width: pose::world_dir(p, w, m, s),
        }
    };
    let x = [1.0, 0.0, 0.0];
    Ends {
        controller: end([8.0, -17.3, 22.0], [0.0, 0.0, 1.0], x, 0),
        servo1: [
            end([5.0, -16.0, rt + 21.23], [0.0, -1.0, 0.0], x, 0),
            end([-5.0, -16.0, rt + 21.23], [0.0, -1.0, 0.0], x, 0),
        ],
        servo2: end([16.0, 45.5, h + 5.0], x, [0.0, 0.0, 1.0], 1),
        cap: end([33.0, TUBE_Y, h], x, [0.0, 1.0, 0.0], 2),
        desk: End {
            at: DESK_EDGE,
            out: [-0.37, -0.93, 0.0],
            width: [0.0, 0.0, 1.0],
        },
    }
}

/// Push `v` out of every part and above the desk, `rad` clear.
pub fn collide(v: &mut V3, rad: f64, o: &Obstacles) {
    if v[2] < rad {
        v[2] = rad;
    }
    for &(a, b, r, _) in &o.capsules {
        let ab = sub(b, a);
        let u = (dot(sub(*v, a), ab) / dot(ab, ab)).clamp(0.0, 1.0);
        let c = add(a, mul(ab, u));
        let d = sub(*v, c);
        let l = len(d);
        let m = r + rad;
        if l < m {
            let f = if l > 1e-6 {
                mul(d, 1.0 / l)
            } else {
                [0.0, 0.0, 1.0]
            };
            *v = add(c, mul(f, m));
        }
    }
    for (c, axes, half, _) in &o.boxes {
        let d = sub(*v, *c);
        let local = axes.map(|e| dot(d, e));
        let mut best = (1e9, 0);
        let mut inside = true;
        for k in 0..3 {
            let pen = half[k] + rad - local[k].abs();
            if pen <= 0.0 {
                inside = false;
                break;
            }
            if pen < best.0 {
                best = (pen, k);
            }
        }
        if inside {
            let (pen, k) = best;
            let sign = if local[k] >= 0.0 { 1.0 } else { -1.0 };
            *v = add(*v, mul(axes[k], sign * pen));
        }
    }
    if v[2] < rad {
        v[2] = rad;
    }
}

/// A chain laid out from its plug: points, each piece's frame (width,
/// thickness, along), and each joint angle's axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub p: Vec<V3>,
    pub frames: Vec<[V3; 3]>,
    pub axes: Vec<V3>,
    /// Angles at each joint: a flat cable's twist and easy bend (2); a
    /// round cable's twist and two bends (3).
    pub per: usize,
}

impl Shape {
    /// The point angle `a` turns the chain about.
    pub(crate) fn joint(&self, a: usize) -> usize {
        a / self.per + 1
    }

    /// How many angles move piece `j` (and every point on it).
    pub(crate) fn upto(&self, j: usize) -> usize {
        self.per * j
    }
}

/// Coulomb friction on the desk (Norm 200, #3144, 7636666390): a point
/// touching the desk holds where it was at the end of the path's previous
/// step, and slides only when the sideways force on it passes this times
/// its share of the cable's weight, then by the excess. An estimate for a
/// sleeved or PVC cable on a desk, set before any run and never tuned.
pub const FRICTION_MU: f64 = 0.5;
/// A point touches the desk within its surface's reach down plus this, mm.
pub const DESK_TOUCH_MM: f64 = 0.3;
/// The friction's energy is μ N times the slide's length, rounded off
/// within this many mm of no slide so the solver's steps have a slope to
/// follow: a point held by friction may creep by at most this. A numerical
/// width, not a physical one.
pub const FRICTION_ROUNDING_MM: f64 = 0.01;

/// One cable as a springy chain of [`POINTS`] points, with the solver's
/// state (joint angles and length pulled over the desk's edge)
/// that the path carries along.
#[derive(Clone, Debug, PartialEq)]
pub struct Rope {
    pub make: &'static Make,
    pub seg: f64,
    ei: f64,
    pub(crate) kb: f64,
    pub(crate) kt: f64,
    pub(crate) th_max: f64,
    pub(crate) th: Vec<f64>,
    /// The frozen page's damping, used only while laying the cables new.
    pub(crate) lam: f64,
    /// Length pulled over the desk's edge, mm.
    pub ext: f64,
    pub shape: Shape,
    /// Whether the cable has been solved or laid at a pose yet (before
    /// that, the other cables don't meet it).
    pub(crate) shaped: bool,
    /// Where the far end misses its plug: plug minus end, mm.
    pub att: V3,
    /// The contacts at the last solve's shape.
    pub contacts: Vec<Contact>,
    /// The points on the desk at the end of the path's previous step and
    /// where they were (x, y): friction holds them there.
    pub(crate) held: Vec<(usize, [f64; 2])>,
    /// Each contact point's multiplier, carried along the path (the
    /// augmented Lagrangian, Norm 200 on #3144, 7643766125).
    pub(crate) push: crate::rest::Push,
    /// Whether every solve on the way here came to rest.
    pub rested: bool,
    /// How often the undamped step fell back from the exact matrix to the
    /// step matrix on the way here (Norm 200 on #3144, 7647263626).
    pub fallbacks: Fallbacks,
    /// A shift of the far plug, mm: zero, except where the sweep's
    /// sensitivity check moves the desk's edge (Norm 200 on #3144,
    /// 7637319718 item 5).
    pub far_shift: V3,
    /// The grips friction holds this path step by ([`crate::friction`]),
    /// taken at its start from the contacts at the end of the step before.
    pub(crate) grips: Vec<crate::friction::Grip>,
    /// Each loaded material point's anchor, carried between path steps
    /// ([`crate::friction`]).
    pub(crate) marks: crate::friction::Marks,
    /// The grips over the path that would have needed a rounding width
    /// past [`crate::friction::GRIP_CEILING_MM`]: faults (Norm 200 on
    /// #3144, 7657847097).
    pub wide: usize,
    /// What the guard did over the path's solves.
    pub guards: Guards,
    /// The largest lagged normal load of any grip, and the largest
    /// multiplier λ, over the path's steps and solves (Norm 200 on #3144,
    /// 7657490589: λ growing over the rounds means a jam).
    pub most_load: f64,
    pub most_lambda: f64,
    /// Over the path's steps: the largest growth of the largest
    /// multiplier over a step's last three rounds (its last over its
    /// third last), and the steps where it grew by more than 10%: possible
    /// jams (Norm 200 on #3144, 7663541859).
    pub most_growth: f64,
    pub jams: usize,
    /// The state the cable was last solved at.
    pub(crate) at: Option<State>,
}

impl Rope {
    pub(crate) fn new(make: &'static Make, a: End) -> Rope {
        let seg = make.length / (POINTS - 1) as f64;
        // Stiffness from the sag of 100 mm held out level, gravity 1 per
        // mm of cable: EI = q L^4 / (8 sag).
        let ei = geom::pow(100.0, 4.0) / (8.0 * make.droop);
        let kb = ei / seg;
        let th = vec![0.0; make.per() * (POINTS - 2)];
        let mut rope = Rope {
            make,
            seg,
            ei,
            kb,
            kt: kb * make.twist,
            th_max: seg / make.bend_r,
            ext: 0.0,
            shape: Shape {
                p: Vec::new(),
                frames: Vec::new(),
                axes: Vec::new(),
                per: make.per(),
            },
            shaped: false,
            att: [0.0; 3],
            contacts: Vec::new(),
            held: Vec::new(),
            push: crate::rest::Push::new(),
            rested: true,
            fallbacks: Fallbacks::default(),
            far_shift: [0.0; 3],
            grips: Vec::new(),
            marks: crate::friction::Marks::new(),
            wide: 0,
            guards: Guards::default(),
            most_load: 0.0,
            most_lambda: 0.0,
            most_growth: 1.0,
            jams: 0,
            at: None,
            lam: 1e-3,
            th,
        };
        rope.shape = rope.lay(a, &rope.th);
        rope
    }

    /// Over the grips it holds now: the largest rounding width, mm, and
    /// the largest stick stiffness over its contact's weight (at most 1:
    /// Norm 200 on #3144, 7657490589).
    pub fn grip_widths(&self) -> (f64, f64) {
        (self.grips.iter()).fold((0.0_f64, 0.0_f64), |(e, k), g| {
            (
                e.max(crate::friction::rounding(g.load, g.w)),
                k.max(crate::friction::stick_stiffness(g.load, g.w) / g.w),
            )
        })
    }

    /// The twist the cable stores, in turns: the sum of its twist joints
    /// over 2π (Norm 200 on #3144, 7651424960 (b)). Each joint's first
    /// angle is its twist.
    pub fn stored_twist_turns(&self) -> f64 {
        let per = self.make.per();
        self.th.iter().step_by(per).sum::<f64>() / std::f64::consts::TAU
    }

    /// Cable `which`'s far plug at the ends `e`, moved by [`Self::far_shift`].
    pub fn far(&self, which: Which, e: &Ends) -> End {
        let mut f = which.ends(e).1;
        f.at = add(f.at, self.far_shift);
        f
    }

    /// The far end's miss, mm.
    pub fn gap(&self) -> f64 {
        len(self.att)
    }

    /// The deepest contact at the last solve, mm (0 for none).
    pub fn deepest(&self) -> f64 {
        self.contacts.iter().fold(0.0, |d, c| d.max(c.depth))
    }

    /// Whether any contact is deeper than the solver lets stand.
    pub(crate) fn deep(&self) -> bool {
        self.contacts.iter().any(|c| c.depth > DEEP_MM)
    }

    /// The points touching the desk now, and where they are: friction holds
    /// them there through the next step. The plug pieces are left out.
    pub(crate) fn hold(&mut self) {
        let (p, f, m) = (&self.shape.p, &self.shape.frames, self.make);
        self.held = (2..POINTS - 2)
            .filter(|&j| {
                let down = if m.flat {
                    let w = f[j.min(f.len() - 1)][0];
                    m.thick / 2.0 + (m.width - m.thick) / 2.0 * w[2].abs()
                } else {
                    m.width / 2.0
                };
                p[j][2] <= down + DESK_TOUCH_MM
            })
            .map(|j| (j, [p[j][0], p[j][1]]))
            .collect();
    }

    /// The free length becomes the make's plus `ext`.
    fn lengthen(&mut self, ext: f64) {
        self.ext = ext;
        self.seg = (self.make.length + ext) / (POINTS - 1) as f64;
        self.kb = self.ei / self.seg;
        self.kt = self.kb * self.make.twist;
        self.th_max = self.seg / self.make.bend_r;
    }

    /// The largest bend past the limit, as a share of the limit: a round
    /// cable's bend magnitude, a flat cable's easy bend (0 where none is
    /// past).
    pub(crate) fn bend_over(&self) -> f64 {
        let l = self.th_max;
        (0..self.th.len())
            .step_by(self.make.per())
            .fold(0.0_f64, |m, k| {
                let bend = if self.make.flat {
                    self.th[k + 1].abs()
                } else {
                    crate::geom::hypot2(self.th[k + 1], self.th[k + 2])
                };
                m.max(bend / l - 1.0)
            })
    }

    pub(crate) fn stiffness(&self, k: usize) -> f64 {
        if k.is_multiple_of(self.make.per()) {
            self.kt
        } else {
            self.kb
        }
    }

    pub(crate) fn lay(&self, a: End, th: &[f64]) -> Shape {
        let s = self.seg;
        let mut d3 = unit(a.out);
        let mut d1 = unit(sub(a.width, mul(d3, dot(a.width, d3))));
        let mut d2 = cross(d3, d1);
        let mut p = vec![a.at, add(a.at, mul(d3, s))];
        let mut frames = vec![[d1, d2, d3]];
        let mut axes = Vec::with_capacity(th.len());
        let per = self.make.per();
        for j in 1..POINTS - 1 {
            let k = per * (j - 1);
            // Each joint first twists about the way the chain runs.
            let u0 = d3;
            d1 = turn(d1, u0, th[k]);
            d2 = turn(d2, u0, th[k]);
            axes.push(u0);
            if self.make.flat {
                let u1 = d1;
                d2 = turn(d2, u1, th[k + 1]);
                d3 = turn(d3, u1, th[k + 1]);
                axes.push(u1);
            } else {
                let u1 = d1;
                d2 = turn(d2, u1, th[k + 1]);
                d3 = turn(d3, u1, th[k + 1]);
                let u2 = d2;
                d1 = turn(d1, u2, th[k + 2]);
                d3 = turn(d3, u2, th[k + 2]);
                axes.push(u1);
                axes.push(u2);
            }
            frames.push([d1, d2, d3]);
            p.push(add(p[j], mul(d3, s)));
        }
        Shape {
            p,
            frames,
            axes,
            per,
        }
    }

    /// The cable's skin: a flat cable's rounded oblong, or a round one's
    /// circle, carried along the chain in its own frames.
    pub fn mesh(&self) -> Vec<[V3; 3]> {
        let (p, f) = (&self.shape.p, &self.shape.frames);
        let mut sec: Vec<[f64; 2]> = Vec::new();
        if self.make.flat {
            let (hw, r) = (self.make.width / 2.0, self.make.thick / 2.0);
            for sx in [1.0, -1.0] {
                for j in 0..=6 {
                    let a = -geom::PI / 2.0 + f64::from(j) / 6.0 * geom::PI;
                    sec.push([sx * (hw - r + r * geom::cos(a)), sx * r * geom::sin(a)]);
                }
            }
        } else {
            for j in 0..10 {
                let a = f64::from(j) / 10.0 * 2.0 * geom::PI;
                sec.push([
                    geom::cos(a) * self.make.width / 2.0,
                    geom::sin(a) * self.make.width / 2.0,
                ]);
            }
        }
        let n = p.len();
        let rings: Vec<Vec<V3>> = (0..n)
            .map(|i| {
                let (f0, f1) = (f[i.saturating_sub(1)], f[i.min(n - 2)]);
                let d1 = unit(add(f0[0], f1[0]));
                let d2 = unit(add(f0[1], f1[1]));
                (sec.iter())
                    .map(|&[a, b]| add(p[i], add(mul(d1, a), mul(d2, b))))
                    .collect()
            })
            .collect();
        let m = sec.len();
        let mut out = Vec::new();
        for i in 0..n - 1 {
            for j in 0..m {
                let (a, b) = (rings[i][j], rings[i][(j + 1) % m]);
                let (c, d) = (rings[i + 1][(j + 1) % m], rings[i + 1][j]);
                out.push([a, b, c]);
                out.push([a, c, d]);
            }
        }
        for (ri, pi) in [(0, 0), (n - 1, n - 1)] {
            for j in 0..m {
                out.push([p[pi], rings[ri][j], rings[ri][(j + 1) % m]]);
            }
        }
        out
    }
}

/// Which cable, and so which ends and make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Which {
    Controller,
    Tilt,
    Microphone,
}

impl Which {
    pub const ALL: [Which; 3] = [Which::Controller, Which::Tilt, Which::Microphone];

    pub fn ends(self, e: &Ends) -> (End, End) {
        match self {
            Which::Controller => (e.controller, e.servo1[0]),
            Which::Tilt => (e.servo1[1], e.servo2),
            Which::Microphone => (e.cap, e.desk),
        }
    }

    pub fn make(self) -> &'static Make {
        match self {
            Which::Microphone => &MIC_CABLE,
            _ => &SERVO_CABLE,
        }
    }

    /// The cable's colour, or amber where the model can't show it.
    pub fn ink(self, cannot_show: bool) -> ink::Rgb {
        match (cannot_show, self) {
            (true, _) => ink::TAUT,
            (false, Which::Controller) => ink::CONTROLLER_CABLE,
            (false, Which::Tilt) => ink::TILT_CABLE,
            (false, Which::Microphone) => ink::MIC_CABLE,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Which::Controller => "Controller cable",
            Which::Tilt => "Tilt cable",
            Which::Microphone => "Microphone cable",
        }
    }
}

/// A state rounded to tenths of a degree: the key the solve runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tenths {
    pub rotation: i32,
    pub tilt: i32,
    pub tube_joint: i32,
    pub cradle_joint: i32,
}

/// Tenths of a degree in `deg`, rounded half away from zero; `None` for a
/// value that is not a number or is out of any reach.
fn tenths(deg: f64) -> Option<i32> {
    let t = geom::round(deg * 10.0);
    (t.is_finite() && t.abs() < 1e8).then_some(t as i32)
}

impl Tenths {
    pub fn of(s: &State) -> Option<Tenths> {
        Some(Tenths {
            rotation: tenths(s.rotation_deg)?,
            tilt: tenths(s.tilt_deg)?,
            tube_joint: tenths(s.tube_joint_deg)?,
            cradle_joint: tenths(s.cradle_joint_deg)?,
        })
    }

    pub fn state(self) -> State {
        let d = |t: i32| f64::from(t) / 10.0;
        State {
            rotation_deg: d(self.rotation),
            tilt_deg: d(self.tilt),
            tube_joint_deg: d(self.tube_joint),
            cradle_joint_deg: d(self.cradle_joint),
        }
    }
}

/// The grid points the path visits from 0 toward `to` (tenths), then `to`
/// itself: 0, ±20, … up to the last one short of `to`, then `to`.
pub fn leg(to: i32) -> Vec<i32> {
    let step = if to < 0 { -GRID_TENTHS } else { GRID_TENTHS };
    let mut out = Vec::new();
    if to == 0 {
        return out;
    }
    let mut g = step;
    while g.abs() < to.abs() {
        out.push(g);
        g += step;
    }
    out.push(to);
    out
}

/// The points the path steps through from `from` to `to` (tenths): each
/// [`PATH_TENTHS`] on from `from`, short of `to`, then `to` itself.
pub fn steps(from: i32, to: i32) -> Vec<i32> {
    let step = if to < from { -PATH_TENTHS } else { PATH_TENTHS };
    let mut out = Vec::new();
    if to == from {
        return out;
    }
    let mut g = from + step;
    while (to - g) * step.signum() > 0 {
        out.push(g);
        g += step;
    }
    out.push(to);
    out
}

/// The three cables at one point of the path.
#[derive(Clone, Debug, PartialEq)]
pub struct Ropes(pub Vec<(Which, Rope)>);

impl Ropes {
    /// The cables laid new at 6 down by the frozen page's own laying,
    /// then brought to rest together.
    pub fn laid() -> Ropes {
        let s = State::SIX_DOWN;
        let mut r = Ropes::page_laid();
        r.run(&s, rest::HELD_CAP);
        r
    }

    /// The cables laid new at 6 down by the frozen page's own laying
    /// alone.
    pub(crate) fn page_laid() -> Ropes {
        let s = State::SIX_DOWN;
        let e = ends(&s);
        let mut r = Ropes(
            (Which::ALL.iter())
                .map(|&w| (w, Rope::new(w.make(), w.ends(&e).0)))
                .collect(),
        );
        frozen::lay(&mut r, &s);
        // Friction's grips start empty here, the one place they are reset;
        // the first path step takes them from the laid cables' contacts.
        for (_, rope) in &mut r.0 {
            rope.grips.clear();
            rope.marks.clear();
            rope.at = Some(s);
        }
        r
    }

    /// Each cable laid from its near plug at `s` as it is bent now, so the
    /// other cables meet it at the new pose.
    pub fn lay(&mut self, s: &State) {
        let e = ends(s);
        for (which, rope) in &mut self.0 {
            rope.shape = rope.lay(which.ends(&e).0, &rope.th);
            rope.shaped = true;
        }
    }

    /// The other cables as cable `i` meets them: each one already solved
    /// or laid, as it stands now (one solved earlier in this run counts
    /// at its new shape).
    pub(crate) fn others(&self, i: usize) -> Vec<Other> {
        (self.0.iter().enumerate())
            .filter(|(k, (_, r))| *k != i && r.shaped)
            .map(|(_, (w, r))| Other {
                make: r.make,
                shape: r.shape.clone(),
                name: w.name(),
            })
            .collect()
    }

    /// The cables brought to rest at `s` together within `cap`
    /// iterations. The microphone cable is also pulled further over the
    /// desk's edge while it is short of the edge or deep, and gives it back
    /// while it can spare it, each change solved again from the same
    /// budget. If any solve does not come to rest, every cable is marked:
    /// the model can't show the state.
    pub fn run(&mut self, s: &State, cap: usize) {
        self.run_until(s, cap, rest::Until::Rest);
    }

    fn run_until(&mut self, s: &State, cap: usize, until: rest::Until) {
        let mut left = cap;
        let mut go = |r: &mut Ropes, _: Leg| {
            let (stop, used) = rest::rest(r, s, left, until);
            left -= used;
            stop.at_rest()
        };
        let mut ok = go(self, Leg::Pull);
        if self.0.iter().any(|(_, r)| r.make.spare > 0.0) {
            ok = spare(self, &mut go).unwrap_or(ok) && ok;
        }
        for (_, rope) in &mut self.0 {
            rope.rested &= ok;
        }
    }

    /// One step of the path: friction takes hold where the cables touch
    /// the desk now; then they are laid at `s` and brought to rest.
    pub fn step(&mut self, s: &State, cap: usize) {
        self.step_until(s, cap, rest::Until::Rest);
    }

    /// [`Self::step`] for a path step that is neither a held state nor a
    /// grid node the path keeps: it stops by the looser rule.
    pub fn step_near(&mut self, s: &State, cap: usize) {
        self.step_until(s, cap, rest::Until::Near);
    }

    fn step_until(&mut self, s: &State, cap: usize, until: rest::Until) {
        rest::take_grips(self);
        for (_, rope) in &mut self.0 {
            rope.hold();
        }
        self.lay(s);
        self.run_until(s, cap, until);
    }

    /// Exactly `iterations` more iterations at `s` with no stop (the
    /// sweep's convergence check).
    pub fn more(&mut self, s: &State, iterations: usize) {
        rest::rest(self, s, iterations, rest::Until::Count);
    }

    /// Whether every cable came to rest on every solve of the path.
    pub fn rested(&self) -> bool {
        self.0.iter().all(|(_, r)| r.rested)
    }

    pub fn rope(&self, which: Which) -> &Rope {
        &self.0[which as usize].1
    }
}

/// Which solve of the desk-edge slide: a pull of more cable over the
/// edge, a give-back of 1 mm, or the solve after undoing a give-back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leg {
    Pull,
    GiveBack,
    Undo,
}

/// More over the desk's edge, as the frozen page has it: while the end is
/// short of the edge by more than [`EDGE_GAP_MM`] or the cable is deep, pull
/// over at least [`PULL_MIN_MM`] (or 1.5 times the gap), up to the spare;
/// then, if it reaches with room, try giving 1 mm back, and keep that only
/// if it still reaches and is not deep. Returns whether the last solve came
/// to rest, or `None` if it solved nothing.
pub(crate) fn spare<T: Spare>(t: &mut T, go: &mut impl FnMut(&mut T, Leg) -> bool) -> Option<bool> {
    let most = t.rope().make.spare;
    let mut last = None;
    for _ in 0..PULLS {
        let rope = t.rope();
        if !((rope.gap() > EDGE_GAP_MM || rope.deep()) && rope.ext < most) {
            break;
        }
        rope.lengthen(most.min(rope.ext + PULL_MIN_MM.max(1.5 * rope.gap())));
        last = Some(go(t, Leg::Pull));
    }
    let rope = t.rope();
    if rope.ext > 0.0 && rope.gap() < GIVE_BACK_GAP_MM && !rope.deep() {
        let keep = t.keep();
        let rope = t.rope();
        rope.lengthen((rope.ext - 1.0).max(0.0));
        last = Some(go(t, Leg::GiveBack));
        let rope = t.rope();
        if rope.gap() > EDGE_GAP_MM || rope.deep() {
            t.restore(keep);
            last = Some(go(t, Leg::Undo));
        }
    }
    last
}

/// What the desk-edge slide works on: one cable (laying new, the page's
/// way) or all three (the joint solve), with the one that has spare.
pub(crate) trait Spare {
    /// The cable with spare length.
    fn rope(&mut self) -> &mut Rope;
    /// What a give-back that fails is undone to.
    fn keep(&mut self) -> Vec<(Vec<f64>, f64)>;
    fn restore(&mut self, keep: Vec<(Vec<f64>, f64)>);
}

impl Spare for Rope {
    fn rope(&mut self) -> &mut Rope {
        self
    }
    fn keep(&mut self) -> Vec<(Vec<f64>, f64)> {
        vec![(self.th.clone(), self.ext)]
    }
    fn restore(&mut self, keep: Vec<(Vec<f64>, f64)>) {
        let (th, ext) = keep.into_iter().next().unwrap_or_default();
        self.th = th;
        self.lengthen(ext);
    }
}

impl Spare for Ropes {
    fn rope(&mut self) -> &mut Rope {
        let i = self
            .0
            .iter()
            .position(|(_, r)| r.make.spare > 0.0)
            .unwrap_or(0);
        &mut self.0[i].1
    }
    fn keep(&mut self) -> Vec<(Vec<f64>, f64)> {
        self.0.iter().map(|(_, r)| (r.th.clone(), r.ext)).collect()
    }
    fn restore(&mut self, keep: Vec<(Vec<f64>, f64)>) {
        for ((_, r), (th, ext)) in self.0.iter_mut().zip(keep) {
            r.th = th;
            r.lengthen(ext);
        }
    }
}

/// The cables solved for a held state: each cable's points and skin.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    pub at: Tenths,
    pub ropes: Ropes,
}

/// The solver, with the rotation leg's grid cached: the shapes after each
/// grid point, from 0 out to the farthest reached, each way; and, for the
/// last rotation asked for, its tilt leg's grid the same way.
#[derive(Clone, Debug)]
pub struct Solver {
    laid: Option<Ropes>,
    /// `up[k]` is after grid point +(k+1)·2°; `down[k]` after −(k+1)·2°.
    up: Vec<Ropes>,
    down: Vec<Ropes>,
    tilt: Option<Grid>,
    last: Option<Solved>,
}

/// A leg's grid from where it starts: `up[k]` after grid point
/// +(k+1)·2°, `down[k]` after −(k+1)·2°.
#[derive(Clone, Debug)]
struct Grid {
    /// The rotation (tenths) the tilt leg runs at.
    at: i32,
    start: Ropes,
    up: Vec<Ropes>,
    down: Vec<Ropes>,
}

/// The cables after grid point `g` (tenths, a multiple of the grid; 0 for
/// the leg's start) of a leg whose grid is `up` and `down` from `start`,
/// each path point `p` on the way solved with `step(ropes, p)` as needed.
fn walk(
    start: &Ropes,
    up: &mut Vec<Ropes>,
    down: &mut Vec<Ropes>,
    g: i32,
    step: impl Fn(&mut Ropes, i32),
) -> Ropes {
    if g == 0 {
        return start.clone();
    }
    let k = (g.unsigned_abs() / GRID_TENTHS as u32) as usize;
    let sign = g.signum();
    let side = if sign > 0 { up } else { down };
    while side.len() < k {
        let mut r = side.last().unwrap_or(start).clone();
        let from = sign * side.len() as i32 * GRID_TENTHS;
        for p in steps(from, from + sign * GRID_TENTHS) {
            step(&mut r, p);
        }
        side.push(r);
    }
    side[k - 1].clone()
}

impl Default for Solver {
    fn default() -> Self {
        Solver::new()
    }
}

impl Solver {
    pub fn new() -> Solver {
        Solver {
            laid: None,
            up: Vec::new(),
            down: Vec::new(),
            tilt: None,
            last: None,
        }
    }

    fn laid(&mut self) -> &Ropes {
        self.laid.get_or_insert_with(Ropes::laid)
    }

    /// The cables after rotation grid point `g` (tenths, a multiple of the
    /// grid, 0 for the laid cables), solving the leg out to it if needed.
    fn grid(&mut self, g: i32) -> Ropes {
        let start = self.laid().clone();
        walk(&start, &mut self.up, &mut self.down, g, |r, at| {
            r.step(&State::servos(f64::from(at) / 10.0, 0.0), rest::STEP_CAP);
        })
    }

    /// The cables at rotation `rot` (tenths) and tilt 0 after the
    /// rotation leg, then after tilt grid point `g`.
    fn tilt_grid(&mut self, rot: i32, g: i32) -> Ropes {
        if self.tilt.as_ref().map(|l| l.at) != Some(rot) {
            let start = rotated(self.grid(before(rot)), rot);
            self.tilt = Some(Grid {
                at: rot,
                start,
                up: Vec::new(),
                down: Vec::new(),
            });
        }
        let l = self.tilt.as_mut().expect("set above");
        walk(&l.start, &mut l.up, &mut l.down, g, |r, at| {
            r.step(&held(rot, at, 0, 0), rest::STEP_CAP);
        })
    }

    /// The cables at the held state `s`, or `None` for a state with an
    /// angle that is not a number.
    pub fn at(&mut self, s: &State) -> Option<&Solved> {
        let t = Tenths::of(s)?;
        if self.last.as_ref().map(|l| l.at) != Some(t) {
            let r = self.tilt_grid(t.rotation, before(t.tilt));
            let ropes = finish(r, t);
            self.last = Some(Solved { at: t, ropes });
        }
        self.last.as_ref()
    }
}

/// The last grid point of a leg to `to` short of its end (0 for none).
fn before(to: i32) -> i32 {
    let l = leg(to);
    if l.len() >= 2 {
        l[l.len() - 2]
    } else {
        0
    }
}

/// The state at these angles, in tenths of a degree.
fn held(rotation: i32, tilt: i32, tube_joint: i32, cradle_joint: i32) -> State {
    Tenths {
        rotation,
        tilt,
        tube_joint,
        cradle_joint,
    }
    .state()
}

/// From the cables at the rotation grid point just short of `rot`, the
/// last rotation sub-step to it.
fn rotated(mut r: Ropes, rot: i32) -> Ropes {
    for p in steps(before(rot), rot) {
        r.step(&held(p, 0, 0, 0), rest::STEP_CAP);
    }
    r
}

/// From the cables at the tilt grid point just short of `t`'s tilt (after
/// the rotation leg), the rest of the fixed path: the last tilt sub-step,
/// the manual joints' legs, and the end settle.
fn finish(mut r: Ropes, t: Tenths) -> Ropes {
    for p in steps(before(t.tilt), t.tilt) {
        r.step_near(&held(t.rotation, p, 0, 0), rest::STEP_CAP);
    }
    for g in steps(0, t.tube_joint) {
        r.step_near(&held(t.rotation, t.tilt, g, 0), rest::STEP_CAP);
    }
    for g in steps(0, t.cradle_joint) {
        r.step_near(&held(t.rotation, t.tilt, t.tube_joint, g), rest::STEP_CAP);
    }
    r.step(&t.state(), rest::HELD_CAP);
    r
}

/// The cables at `s`, solved cold along the whole fixed path with no
/// cache (the reference the cache is checked against).
pub fn cold(s: &State) -> Option<Solved> {
    let t = Tenths::of(s)?;
    let mut r = Ropes::laid();
    for g in steps(0, t.rotation) {
        r.step(&held(g, 0, 0, 0), rest::STEP_CAP);
    }
    for g in steps(0, before(t.tilt)) {
        r.step(&held(t.rotation, g, 0, 0), rest::STEP_CAP);
    }
    Some(Solved {
        at: t,
        ropes: finish(r, t),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legs_stop_short_then_reach() {
        assert_eq!(leg(0), Vec::<i32>::new());
        assert_eq!(leg(15), vec![15]);
        // 2° steps (Norm 200 on #3144, 7646521242, item 4).
        assert_eq!(steps(0, 45), vec![20, 40, 45]);
        assert_eq!(steps(60, 20), vec![40, 20]);
        assert_eq!(steps(0, -5), vec![-5]);
        assert_eq!(steps(3, 3), Vec::<i32>::new());
        assert_eq!(leg(20), vec![20]);
        assert_eq!(leg(45), vec![20, 40, 45]);
        assert_eq!(leg(-41), vec![-20, -40, -41]);
        assert_eq!(leg(60), vec![20, 40, 60]);
    }

    #[test]
    fn rounding_is_to_tenths_half_away() {
        let t = Tenths::of(&State::servos(12.34, -0.05)).unwrap();
        assert_eq!((t.rotation, t.tilt), (123, -1));
        assert!(Tenths::of(&State::servos(f64::NAN, 0.0)).is_none());
    }
}
