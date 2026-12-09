//! The stand's three cables, simulated (the model's spec, rev 4, "Cables
//! are simulated, not drawn"): controller to the rotation servo, rotation
//! servo to the tilt servo, and the microphone's cable from the brass cap
//! to the desk. Each is a chain of points kept at its true length, hung
//! under gravity, kept from bending tighter than its limit and pushed out
//! of every part of the stand and the desk.
//!
//! The simulation keeps its state between poses and moves in steps of 2°
//! or less, so a run of poses winds the cables as the bench would. It runs
//! only when the pose changes, never for a repaint or a turn of the view,
//! and only on the drawing's own thread ([`super::stand_drawing`]).

use super::stand_drawing::{dims, flip, ink, tube, Pose, Tri, V3};

/// Points per cable.
const POINTS: usize = 40;
/// Constraint passes per step.
const PASSES: usize = 10;
/// Steps to settle a cable laid out new, at rest.
const FIRST_SETTLE: usize = 120;
/// The largest turn of either servo between steps, degrees.
const SUBSTEP_DEG: f64 = 2.0;
/// Steps per substep of a move, then to settle at its end.
const STEPS_PER_SUBSTEP: usize = 6;
const END_SETTLE: usize = 30;
/// Passes of the last, still settle (lengths and collisions only).
const STILL_PASSES: usize = 80;
/// Velocity kept each step, and gravity's pull per step, mm.
const DAMPING: f64 = 0.8;
const GRAVITY: f64 = 0.05;
/// How hard a bend tighter than the limit is pushed open.
const BEND_PUSH: f64 = 0.15;
/// A pull toward the neighbours' midpoint standing in for the cables'
/// stiffness (the owner: "a bit stiffer than you've modelled").
const STRAIGHTEN: f64 = 0.04;
/// A servo cable longer than this many times its length is pulled taut.
const TAUT: f64 = 1.02;
/// Cables' radius, mm.
const CABLE_R: f64 = 2.5;

/// A capsule (a segment and a radius) or an oriented box (centre, axes,
/// half sizes) a cable can't pass through, in world mm.
struct Obstacles {
    capsules: Vec<(V3, V3, f64)>,
    boxes: Vec<(V3, [V3; 3], V3)>,
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// A level-`lv` point written with Y toward the user, at `pose`.
fn world(pose: Pose, p: V3, lv: usize) -> V3 {
    pose.place(flip(p), lv)
}

/// The direction `n` at the level-`lv` point `p`, at `pose`.
fn turned(pose: Pose, p: V3, n: V3, lv: usize) -> V3 {
    sub(world(pose, add(p, n), lv), world(pose, p, lv))
}

/// The stand's parts as the cables meet them at `pose`.
fn obstacles(pose: Pose) -> Obstacles {
    use dims::*;
    let (rt, h, y, ty, cx) = (r(), h(), J2, TUBE_Y, CRADLE_X);
    let z = U_R + FEET;
    let mut o = Obstacles {
        capsules: Vec::new(),
        boxes: Vec::new(),
    };
    let mut capsule = |a: V3, b: V3, rad: f64, lv: usize| {
        o.capsules
            .push((world(pose, a, lv), world(pose, b, lv), rad));
    };
    capsule([0.0, 0.0, FEET + 15.0], [0.0, 0.0, rt], RISER_R, 0);
    for sx in [-1.0, 1.0] {
        capsule([sx * LEG_X, LEG_TIP, z], [sx * LEG_X, CORNER, z], U_R, 0);
        capsule([sx * LEG_X, CORNER, z], [sx * 34.4, 5.9, z], U_R, 0);
        capsule([sx * 34.4, 5.9, z], [sx * 28.5, 0.0, z], U_R, 0);
    }
    capsule([-28.5, 0.0, z], [28.5, 0.0, z], U_R, 0);
    capsule([-45.0, ty, h], [33.0, ty, h], 12.0, 2);
    capsule(
        [cx, ty, h - CRADLE_BOTTOM],
        [cx, ty, h + CRADLE_TOP],
        21.0,
        2,
    );
    let mut cuboid = |c: V3, half: V3, lv: usize| {
        let axes =
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|n| turned(pose, c, n, lv));
        o.boxes.push((world(pose, c, lv), axes, half));
    };
    cuboid([0.0, 0.0, rt + 24.615], [12.37, 16.0, 22.615], 0);
    cuboid([0.0, 0.0, rt + 7.95], [10.25, 18.1, 7.95], 0);
    cuboid([0.0, -31.25, 11.0], [27.25, 22.75, 11.0], 0);
    cuboid([0.0, 20.135, h], [10.0, 4.14, 10.0], 1);
    cuboid([0.0, 33.22, h], [18.1, 6.95, 10.25], 1);
    cuboid([0.0, 48.885, h], [16.0, 22.615, 12.37], 1);
    cuboid([0.0, y + 7.7, h], [20.6, 18.2, 10.5], 2);
    o
}

/// A cable's end at a pose: where it is and the way it leaves.
type End = (V3, V3);

/// The cables' ends at `pose`: the controller's connector, the rotation
/// servo's two ports, a tilt servo port, the brass cap's tip, and the
/// microphone cable's (illustrative) point on the desk.
struct Ends {
    controller: End,
    servo1: [End; 2],
    servo2: End,
    cap: End,
    desk: End,
}

fn ends(pose: Pose) -> Ends {
    use dims::*;
    let (rt, h) = (r(), h());
    let end = |p: V3, n: V3, lv: usize| (world(pose, p, lv), turned(pose, p, n, lv));
    Ends {
        controller: end([8.0, -17.3, 22.0], [0.0, 0.0, 1.0], 0),
        servo1: [
            end([5.0, -16.0, rt + 21.23], [0.0, -1.0, 0.0], 0),
            end([-5.0, -16.0, rt + 21.23], [0.0, -1.0, 0.0], 0),
        ],
        servo2: end([-16.0, 45.5, h + 5.0], [-1.0, 0.0, 0.0], 1),
        cap: end([33.0, TUBE_Y, h], [1.0, 0.0, 0.0], 2),
        desk: ([130.0, 30.0, 2.5], [-1.0, 0.0, 0.0]),
    }
}

/// Push `v` out of every part and above the desk, `rad` clear.
fn collide(v: &mut V3, rad: f64, o: &Obstacles) {
    if v[2] < rad {
        v[2] = rad;
    }
    for &(a, b, r) in &o.capsules {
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
    for (c, axes, half) in &o.boxes {
        let d = sub(*v, *c);
        let local = axes.map(|e| dot(d, e));
        let mut best = (f64::INFINITY, 0);
        let inside = (0..3).all(|k| {
            let pen = half[k] + rad - local[k].abs();
            if pen < best.0 {
                best = (pen, k);
            }
            pen > 0.0
        });
        if inside {
            let (pen, k) = best;
            let sign = if local[k] >= 0.0 { 1.0 } else { -1.0 };
            *v = add(*v, mul(axes[k], sign * pen));
        }
    }
}

/// A cubic Bézier from `p0` to `p3`, `n` + 1 points.
fn bezier(p: [V3; 4], n: usize) -> Vec<V3> {
    (0..=n)
        .map(|i| {
            let s = i as f64 / n as f64;
            let u = 1.0 - s;
            let w = [u * u * u, 3.0 * u * u * s, 3.0 * u * s * s, s * s * s];
            (0..4).fold([0.0; 3], |acc, j| add(acc, mul(p[j], w[j])))
        })
        .collect()
}

fn length(path: &[V3]) -> f64 {
    path.windows(2).map(|w| len(sub(w[1], w[0]))).sum()
}

/// A first lay of a cable of length `l` between two ends, leaving each
/// along its direction.
fn first_lay(a: End, b: End, l: f64) -> Vec<V3> {
    let curve = |k: f64| bezier([a.0, add(a.0, mul(a.1, k)), add(b.0, mul(b.1, k)), b.0], 32);
    let (mut lo, mut hi) = (1.0, 400.0);
    if length(&curve(lo)) > l {
        return curve(lo);
    }
    for _ in 0..40 {
        let m = (lo + hi) / 2.0;
        if length(&curve(m)) < l {
            lo = m;
        } else {
            hi = m;
        }
    }
    curve(lo)
}

/// One cable as a chain of points (position-based dynamics).
struct Rope {
    seg: f64,
    rad: f64,
    /// The least distance between points two apart: the chord of the
    /// minimum bend radius.
    min_chord: f64,
    p: Vec<V3>,
    /// The points a step ago, for their velocity.
    q: Vec<V3>,
}

impl Rope {
    fn new(length_mm: f64, bend_r: f64, a: End, b: End) -> Rope {
        let seg = length_mm / (POINTS - 1) as f64;
        let th = seg / bend_r;
        let path = first_lay(a, b, length_mm);
        let mut along = vec![0.0];
        for w in path.windows(2) {
            along.push(along[along.len() - 1] + len(sub(w[1], w[0])));
        }
        let total = along[along.len() - 1];
        let mut j = 0;
        let p: Vec<V3> = (0..POINTS)
            .map(|i| {
                let d = total * i as f64 / (POINTS - 1) as f64;
                while j < path.len() - 2 && along[j + 1] < d {
                    j += 1;
                }
                let span = along[j + 1] - along[j];
                let f = if span > 0.0 {
                    (d - along[j]) / span
                } else {
                    0.0
                };
                add(path[j], mul(sub(path[j + 1], path[j]), f))
            })
            .collect();
        Rope {
            seg,
            rad: CABLE_R,
            min_chord: 2.0 * seg * (th.min(1.2) / 2.0).cos(),
            q: p.clone(),
            p,
        }
    }

    /// Both ends where the ports are, the first link along each port.
    fn pin(&mut self, a: End, b: End) {
        let n = self.p.len();
        self.p[0] = a.0;
        self.p[1] = add(a.0, mul(a.1, self.seg));
        self.p[n - 1] = b.0;
        self.p[n - 2] = add(b.0, mul(b.1, self.seg));
    }

    /// Move the free points `i` and `j` apart or together by `e` of the
    /// gap `d` between them.
    fn ease(&mut self, i: usize, j: usize, d: V3, e: f64) {
        let n = self.p.len();
        let free = |k: usize| if (2..n - 2).contains(&k) { 1.0 } else { 0.0 };
        let (wa, wb) = (free(i), free(j));
        if wa + wb == 0.0 {
            return;
        }
        self.p[i] = add(self.p[i], mul(d, e * wa / (wa + wb)));
        self.p[j] = sub(self.p[j], mul(d, e * wb / (wa + wb)));
    }

    /// One step: move on by velocity and gravity (unless `still`), then
    /// `passes` of the length, bend, stiffness and collision rules.
    fn step(&mut self, a: End, b: End, o: &Obstacles, passes: usize, still: bool) {
        let n = self.p.len();
        if !still {
            for i in 2..n - 2 {
                let (v, old) = (self.p[i], self.q[i]);
                let mut next = add(v, mul(sub(v, old), DAMPING));
                next[2] -= GRAVITY;
                self.q[i] = v;
                self.p[i] = next;
            }
        }
        for _ in 0..passes {
            self.pin(a, b);
            for i in 0..n - 1 {
                let d = sub(self.p[i + 1], self.p[i]);
                let l = len(d).max(1e-9);
                self.ease(i, i + 1, d, (l - self.seg) / l);
            }
            if !still {
                for i in 0..n - 2 {
                    let d = sub(self.p[i + 2], self.p[i]);
                    let l = len(d).max(1e-9);
                    if l < self.min_chord {
                        self.ease(i, i + 2, d, (l - self.min_chord) / l * BEND_PUSH * 2.0);
                    }
                }
                for i in 2..n - 2 {
                    let mid = mul(add(self.p[i - 1], self.p[i + 1]), 0.5);
                    self.p[i] = add(self.p[i], mul(sub(mid, self.p[i]), STRAIGHTEN));
                }
            }
            for i in 2..n - 2 {
                collide(&mut self.p[i], self.rad, o);
            }
        }
        self.pin(a, b);
    }

    /// The chain's length over the cable's.
    fn stretch(&self) -> f64 {
        length(&self.p) / (self.seg * (self.p.len() - 1) as f64)
    }
}

/// Which cable, and so which ends.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    ControllerToServo1,
    Servo1ToServo2,
    Microphone,
}

impl Which {
    const ALL: [Which; 3] = [
        Which::ControllerToServo1,
        Which::Servo1ToServo2,
        Which::Microphone,
    ];

    fn ends(self, e: &Ends) -> (End, End) {
        match self {
            Which::ControllerToServo1 => (e.controller, e.servo1[0]),
            Which::Servo1ToServo2 => (e.servo1[1], e.servo2),
            Which::Microphone => (e.cap, e.desk),
        }
    }

    /// Length and minimum bend radius, mm (the model's table).
    fn size(self) -> (f64, f64) {
        match self {
            Which::Microphone => (280.0, 20.0),
            _ => (200.0, 7.0),
        }
    }
}

/// A cable drawn: its tube, and whether a pose pulls it taut (amber).
pub(crate) struct CableMesh {
    tris: Vec<[V3; 3]>,
    pub(crate) taut: bool,
    is_microphone: bool,
}

impl CableMesh {
    pub(crate) fn tris(&self) -> Vec<Tri> {
        let ink = match (self.is_microphone, self.taut) {
            (true, _) => ink::BLACK,
            (false, true) => ink::TAUT,
            (false, false) => ink::CABLE,
        };
        self.tris.iter().map(|&p| Tri { p, ink }).collect()
    }
}

/// The cables, kept from pose to pose.
pub(crate) struct Cables {
    ropes: Vec<(Which, Rope)>,
    pose: Option<Pose>,
    out: Vec<CableMesh>,
}

/// The rest pose the cables are first laid at: rotation and tilt 0.
const LAID_AT: Pose = Pose {
    rotation_deg: 0.0,
    tilt_deg: 0.0,
};

impl Cables {
    pub(crate) fn new() -> Cables {
        Cables {
            ropes: Vec::new(),
            pose: None,
            out: Vec::new(),
        }
    }

    fn run(&mut self, pose: Pose, steps: usize) {
        let (e, o) = (ends(pose), obstacles(pose));
        for (which, rope) in &mut self.ropes {
            let (a, b) = which.ends(&e);
            for _ in 0..steps {
                rope.step(a, b, &o, PASSES, false);
            }
        }
    }

    /// The cables at `pose`, moved there from the last pose in steps of
    /// [`SUBSTEP_DEG`] at most; the same meshes again for the same pose.
    pub(crate) fn at(&mut self, pose: Pose) -> &[CableMesh] {
        if self.pose == Some(pose) {
            return &self.out;
        }
        let from = match self.pose {
            Some(p) => p,
            None => {
                let e = ends(LAID_AT);
                self.ropes = (Which::ALL.iter())
                    .map(|&w| {
                        let (a, b) = w.ends(&e);
                        let (l, bend) = w.size();
                        (w, Rope::new(l, bend, a, b))
                    })
                    .collect();
                self.run(LAID_AT, FIRST_SETTLE);
                LAID_AT
            }
        };
        let (dr, dt) = (
            pose.rotation_deg - from.rotation_deg,
            pose.tilt_deg - from.tilt_deg,
        );
        let n = (dr.abs().max(dt.abs()) / SUBSTEP_DEG).ceil() as usize;
        for i in 1..=n {
            let k = i as f64 / n as f64;
            let p = Pose {
                rotation_deg: from.rotation_deg + dr * k,
                tilt_deg: from.tilt_deg + dt * k,
            };
            self.run(p, STEPS_PER_SUBSTEP);
        }
        self.run(pose, END_SETTLE);
        let (e, o) = (ends(pose), obstacles(pose));
        for (which, rope) in &mut self.ropes {
            let (a, b) = which.ends(&e);
            rope.step(a, b, &o, STILL_PASSES, true);
            rope.q = rope.p.clone();
        }
        self.out = (self.ropes.iter())
            .map(|(w, r)| CableMesh {
                tris: tube(&r.p, r.rad, 10),
                taut: *w != Which::Microphone && r.stretch() > TAUT,
                is_microphone: *w == Which::Microphone,
            })
            .collect();
        self.pose = Some(pose);
        &self.out
    }

    /// The cables' free points, for tests: all but the two pinned at
    /// each end (at a port, or in the brass cap the cable leaves).
    #[cfg(test)]
    pub(crate) fn points(&self) -> impl Iterator<Item = V3> + '_ {
        (self.ropes.iter()).flat_map(|(_, r)| r.p[2..r.p.len() - 2].iter().copied())
    }

    /// How far each servo cable is stretched, for tests.
    #[cfg(test)]
    pub(crate) fn stretches(&self) -> Vec<f64> {
        (self.ropes.iter())
            .filter(|(w, _)| *w != Which::Microphone)
            .map(|(_, r)| r.stretch())
            .collect()
    }

    /// How far inside a part or the desk the deepest point lies, mm, at
    /// `pose` (0 when none is), for tests.
    #[cfg(test)]
    pub(crate) fn deepest(&self, pose: Pose) -> f64 {
        let o = obstacles(pose);
        let mut worst: f64 = 0.0;
        for p in self.points() {
            let mut q = p;
            collide(&mut q, 0.0, &o);
            worst = worst.max(len(sub(q, p)));
        }
        worst
    }
}
