//! The stand's three cables, solved as springy rods: controller to the
//! rotation servo, rotation servo to the tilt servo, and the microphone's
//! cable from the brass cap to the edge of the desk.
//!
//! Each cable is a chain of equal pieces hinged at joints, so its length
//! is exact and its first piece leaves its plug straight. Each joint bends
//! (and a flat cable twists) against a spring, never bends tighter than the
//! cable's smallest radius, and a flat cable has no joint that bends
//! across its width. The shape is where the springs, gravity, the far plug
//! and contact with the stand and the desk balance, found by damped
//! Gauss-Newton steps from wherever the cable was.
//!
//! The owner's numbers (9 and 11 Dec): servo cables 8 in, sleeved flat
//! 5.5 × 2.5, bend no tighter than R7 the easy way and not at all the
//! other; the microphone cable Ø5, R20, 40 cm to the desk's edge, which
//! holds it. Estimates: the stiffness and where the desk's edge is.
//!
//! **A pure function of the held state** (Norm 200, #3135, Q1). The state
//! is rounded to 0.1° first. From 6 down with both joints set, the solve
//! walks one fixed path: rotation at tilt 0 through the 2° grid points 0,
//! ±2, … to the last one short of the held rotation, one sub-step to it;
//! then tilt the same way; then the tube's joint, then the cradle's; then
//! [`END_SETTLE`]. Iteration counts are fixed; nothing depends on time or
//! on how the app reached the state. The rotation leg is the same for
//! every state, so [`Solver`] keeps it as a ring of cached shapes; a
//! cached answer equals a cold solve bit for bit.
//!
//! The solver's physics is the approved model page's (the owner, 11 Dec,
//! #3135 comment 7633365656), ported line for line; its contact fix comes
//! from the frozen page that follows.

use crate::dims::{self, *};
use crate::geom::{self, add, cross, dot, len, mul, sub, turn, unit, V3};
use crate::ink;
use crate::parts::Moves;
use crate::pose::{self, State};

/// Points per cable.
pub const POINTS: usize = 40;
/// The grid the fixed path walks, tenths of a degree (2°).
pub const GRID_TENTHS: i32 = 20;
/// Solver steps: to lay a cable new (two runs, so a run that stalls on a
/// rejected step starts again), per grid step, and to settle at the end.
pub const FIRST_SETTLE: [usize; 2] = [200, 150];
pub const STEPS_PER_SUBSTEP: usize = 4;
pub const END_SETTLE: usize = 30;
/// A servo cable whose far end misses its plug by more than this, mm, is
/// drawn taut (amber), as on the approved page.
pub const TAUT_GAP: f64 = 1.5;
/// A Cholesky pivot this small or less means the step's matrix is not
/// positive definite: the step is retried with more damping.
const PIVOT_FLOOR: f64 = 1e-12;
/// A point inside a part by more than this, mm, is pushed out along the
/// part's normal (less, and the normal is not defined).
const CONTACT_FLOOR: f64 = 1e-9;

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
}

pub const SERVO_CABLE: Make = Make {
    length: 203.0,
    width: 5.5,
    thick: 2.5,
    bend_r: 7.0,
    flat: true,
    droop: 5.0,
    twist: 2.0,
};

pub const MIC_CABLE: Make = Make {
    length: 400.0,
    width: 5.0,
    thick: 5.0,
    bend_r: 20.0,
    flat: false,
    droop: 4.0,
    twist: 0.5,
};

/// A capsule (a segment and a radius) or an oriented box (centre, axes,
/// half sizes) a cable can't pass through, in world mm, with the part it
/// belongs to.
#[derive(Clone, Debug)]
pub struct Obstacles {
    pub capsules: Vec<(V3, V3, f64, &'static str)>,
    pub boxes: Vec<(V3, [V3; 3], V3, &'static str)>,
}

/// The stand's parts as the cables meet them at `s`.
pub fn obstacles(s: &State) -> Obstacles {
    let (rt, h, y, ty, cx) = (dims::r(), dims::h(), J2, TUBE_Y, CRADLE_X);
    let z = U_R + FEET;
    let mut o = Obstacles {
        capsules: Vec::new(),
        boxes: Vec::new(),
    };
    let w = |p: V3, lv: u8| pose::world(p, pose::level(lv), s);
    let mut capsule = |a: V3, b: V3, rad: f64, lv: u8, name| {
        o.capsules.push((w(a, lv), w(b, lv), rad, name));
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
    cuboid([0.0, 33.22, h], [18.1, 6.95, 10.25], 1, "0008 bracket B");
    cuboid([0.0, 48.885, h], [16.0, 22.615, 12.37], 1, "Tilt servo");
    cuboid([0.0, y + 7.7, h], [20.6, 18.2, 10.5], 2, "0007 bracket C");
    let mut capsule = |a: V3, b: V3, rad: f64, m: Moves, name| {
        let (a, b) = (pose::world(a, m, s), pose::world(b, m, s));
        o.capsules.push((a, b, rad, name));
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

/// Solve `h x = g` for a symmetric positive-definite `h` (`m` × `m`), or
/// `None` when it isn't.
fn cholesky_solve(h: &[f64], g: &[f64], m: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0; m * m];
    for i in 0..m {
        for j in 0..=i {
            let mut s = h[i * m + j];
            for k in 0..j {
                s -= l[i * m + k] * l[j * m + k];
            }
            if i == j {
                if s <= PIVOT_FLOOR {
                    return None;
                }
                l[i * m + i] = s.sqrt();
            } else {
                l[i * m + j] = s / l[j * m + j];
            }
        }
    }
    let mut y = vec![0.0; m];
    for i in 0..m {
        let mut s = g[i];
        for k in 0..i {
            s -= l[i * m + k] * y[k];
        }
        y[i] = s / l[i * m + i];
    }
    let mut x = vec![0.0; m];
    for i in (0..m).rev() {
        let mut s = y[i];
        for k in i + 1..m {
            s -= l[k * m + i] * x[k];
        }
        x[i] = s / l[i * m + i];
    }
    Some(x)
}

/// A chain laid out from its plug: points, each piece's frame (width,
/// thickness, along), and each joint angle's axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub p: Vec<V3>,
    pub frames: Vec<[V3; 3]>,
    pub axes: Vec<V3>,
}

/// One weighted misfit: a far-plug point off along `dir`, a contact
/// depth along `normal`, or the far plug's twist.
enum Misfit {
    Point { j: usize, dir: usize },
    Contact { j: usize, normal: V3 },
    Twist { u: V3 },
}

struct Residual {
    what: Misfit,
    r: f64,
    w: f64,
}

/// One cable as a springy chain of [`POINTS`] points, with the solver's
/// state (joint angles and damping) that the path carries along.
#[derive(Clone, Debug, PartialEq)]
pub struct Rope {
    pub make: &'static Make,
    pub seg: f64,
    /// Contact radius: a flat cable's half thickness plus 0.5, a round
    /// cable's radius.
    pub rad: f64,
    kb: f64,
    kt: f64,
    th_max: f64,
    th: Vec<f64>,
    lam: f64,
    pub shape: Shape,
    /// How far the far end misses its plug, mm, after the last solve.
    pub gap: f64,
}

impl Rope {
    fn new(make: &'static Make, a: End) -> Rope {
        let seg = make.length / (POINTS - 1) as f64;
        // Stiffness from the sag of 100 mm held out level, gravity 1 per
        // mm of cable: EI = q L^4 / (8 sag).
        let ei = geom::pow(100.0, 4.0) / (8.0 * make.droop);
        let kb = ei / seg;
        let th = vec![0.0; 2 * (POINTS - 2)];
        let mut rope = Rope {
            make,
            seg,
            rad: if make.flat {
                make.thick / 2.0 + 0.5
            } else {
                make.width / 2.0
            },
            kb,
            kt: kb * make.twist,
            th_max: seg / make.bend_r,
            lam: 1e-3,
            shape: Shape {
                p: Vec::new(),
                frames: Vec::new(),
                axes: Vec::new(),
            },
            gap: 0.0,
            th,
        };
        rope.shape = rope.lay(a, &rope.th);
        rope
    }

    fn stiffness(&self, k: usize) -> f64 {
        if self.make.flat && k.is_multiple_of(2) {
            self.kt
        } else {
            self.kb
        }
    }

    fn lay(&self, a: End, th: &[f64]) -> Shape {
        let s = self.seg;
        let mut d3 = unit(a.out);
        let mut d1 = unit(sub(a.width, mul(d3, dot(a.width, d3))));
        let mut d2 = cross(d3, d1);
        let mut p = vec![a.at, add(a.at, mul(d3, s))];
        let mut frames = vec![[d1, d2, d3]];
        let mut axes = Vec::with_capacity(th.len());
        for j in 1..POINTS - 1 {
            let k = 2 * (j - 1);
            let (u0, u1);
            if self.make.flat {
                u0 = d3;
                d1 = turn(d1, u0, th[k]);
                d2 = turn(d2, u0, th[k]);
                u1 = d1;
                d2 = turn(d2, u1, th[k + 1]);
                d3 = turn(d3, u1, th[k + 1]);
            } else {
                u0 = d1;
                d2 = turn(d2, u0, th[k]);
                d3 = turn(d3, u0, th[k]);
                u1 = d2;
                d1 = turn(d1, u1, th[k + 1]);
                d3 = turn(d3, u1, th[k + 1]);
            }
            axes.push(u0);
            axes.push(u1);
            frames.push([d1, d2, d3]);
            p.push(add(p[j], mul(d3, s)));
        }
        Shape { p, frames, axes }
    }

    fn residuals(&self, s: &Shape, b: End, o: &Obstacles) -> Vec<Residual> {
        let n = POINTS;
        let mut out = Vec::new();
        let w = self.kb * if self.make.flat { 0.4 } else { 3.0 };
        let b2 = add(b.at, mul(b.out, self.seg));
        for (j, target) in [(n - 1, b.at), (n - 2, b2)] {
            for (dir, t) in target.iter().enumerate() {
                out.push(Residual {
                    what: Misfit::Point { j, dir },
                    r: s.p[j][dir] - t,
                    w,
                });
            }
        }
        if self.make.flat {
            let d1 = s.frames[n - 2][0];
            let u = cross(mul(b.out, -1.0), b.width);
            out.push(Residual {
                what: Misfit::Twist { u },
                r: dot(d1, u),
                w: self.kt * 4.0,
            });
        }
        for j in 2..n - 2 {
            let mut v = s.p[j];
            collide(&mut v, self.rad, o);
            let push = sub(v, s.p[j]);
            let d = len(push);
            if d > CONTACT_FLOOR {
                out.push(Residual {
                    what: Misfit::Contact {
                        j,
                        normal: mul(push, 1.0 / d),
                    },
                    r: -d,
                    w: self.kb * 5.0,
                });
            }
        }
        out
    }

    fn energy(&self, th: &[f64], s: &Shape, res: &[Residual]) -> f64 {
        let mut e = 0.0;
        for (k, t) in th.iter().enumerate() {
            e += 0.5 * self.stiffness(k) * t * t;
        }
        for p in &s.p[2..] {
            e += self.seg * p[2];
        }
        for r in res {
            e += 0.5 * r.w * r.r * r.r;
        }
        e
    }

    /// Keep each joint within the bend limit (a flat cable's easy bend;
    /// a round cable's bend either way).
    fn limit(&self, t: &mut [f64]) {
        let l = self.th_max;
        for k in (0..t.len()).step_by(2) {
            if self.make.flat {
                t[k + 1] = t[k + 1].clamp(-l, l);
            } else {
                let r = geom::hypot2(t[k], t[k + 1]);
                if r > l {
                    t[k] *= l / r;
                    t[k + 1] *= l / r;
                }
            }
        }
    }

    /// The energy's gradient and Gauss-Newton matrix at `th`.
    fn system(&self, th: &[f64], s: &Shape, res: &[Residual]) -> (Vec<f64>, Vec<f64>) {
        let (m, n) = (th.len(), POINTS);
        let mut g = vec![0.0; m];
        let mut h = vec![0.0; m * m];
        for k in 0..m {
            let kk = self.stiffness(k);
            g[k] += kk * th[k];
            h[k * m + k] += kk;
        }
        // Gravity: each joint's angles move every point beyond it.
        let (mut f, mut moment) = ([0.0; 3], [0.0; 3]);
        for j in (1..n).rev() {
            if j >= 2 {
                let fj = [0.0, 0.0, self.seg];
                f = add(f, fj);
                moment = add(moment, cross(s.p[j], fj));
            }
            if j <= n - 2 {
                let torque = sub(moment, cross(s.p[j], f));
                for k in [2 * (j - 1), 2 * (j - 1) + 1] {
                    g[k] += dot(s.axes[k], torque);
                }
            }
        }
        let mut jac = vec![0.0; m];
        for r in res {
            jac.iter_mut().for_each(|x| *x = 0.0);
            match r.what {
                Misfit::Twist { u } => {
                    let d1 = s.frames[n - 2][0];
                    for (x, axis) in jac.iter_mut().zip(&s.axes) {
                        *x = dot(cross(*axis, d1), u);
                    }
                }
                Misfit::Point { j, .. } | Misfit::Contact { j, .. } => {
                    let pj = s.p[j];
                    for (k, x) in jac.iter_mut().enumerate() {
                        let jj = k / 2 + 1;
                        if jj >= j {
                            break;
                        }
                        let dp = cross(s.axes[k], sub(pj, s.p[jj]));
                        *x = match r.what {
                            Misfit::Contact { normal, .. } => dot(normal, dp),
                            Misfit::Point { dir, .. } => dp[dir],
                            Misfit::Twist { .. } => 0.0,
                        };
                    }
                }
            }
            for a in 0..m {
                if jac[a] == 0.0 {
                    continue;
                }
                g[a] += r.w * r.r * jac[a];
                for bb in 0..m {
                    if jac[bb] != 0.0 {
                        h[a * m + bb] += r.w * jac[a] * jac[bb];
                    }
                }
            }
        }
        (g, h)
    }

    /// `iters` damped Gauss-Newton steps toward rest between `a` and `b`.
    fn solve(&mut self, a: End, b: End, o: &Obstacles, iters: usize) {
        let m = self.th.len();
        let mut th = self.th.clone();
        let mut s = self.lay(a, &th);
        let mut res = self.residuals(&s, b, o);
        let mut e = self.energy(&th, &s, &res);
        for _ in 0..iters {
            let (g, h) = self.system(&th, &s, &res);
            let mut accepted = false;
            for _ in 0..8 {
                let mut hl = h.clone();
                for k in 0..m {
                    hl[k * m + k] += self.lam * (h[k * m + k] + 1.0);
                }
                let neg: Vec<f64> = g.iter().map(|v| -v).collect();
                let Some(d) = cholesky_solve(&hl, &neg, m) else {
                    self.lam *= 10.0;
                    continue;
                };
                let mut t2: Vec<f64> = th.iter().zip(&d).map(|(t, d)| t + d).collect();
                self.limit(&mut t2);
                let s2 = self.lay(a, &t2);
                let r2 = self.residuals(&s2, b, o);
                let e2 = self.energy(&t2, &s2, &r2);
                if e2 <= e {
                    (th, s, res, e) = (t2, s2, r2, e2);
                    self.lam = (self.lam / 3.0).max(1e-6);
                    accepted = true;
                    break;
                }
                self.lam *= 4.0;
            }
            if !accepted {
                break;
            }
        }
        self.gap = len(sub(s.p[POINTS - 1], b.at));
        self.th = th;
        self.shape = s;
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

    pub fn ink(self, taut: bool) -> ink::Rgb {
        match (taut, self) {
            (true, _) => ink::TAUT,
            (false, Which::Microphone) => ink::BLACK,
            (false, _) => ink::CABLE,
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

/// The three cables at one point of the path.
#[derive(Clone, Debug, PartialEq)]
pub struct Ropes(pub Vec<(Which, Rope)>);

impl Ropes {
    /// The cables laid new at 6 down and settled.
    pub fn laid() -> Ropes {
        let s = State::SIX_DOWN;
        let e = ends(&s);
        let mut r = Ropes(
            (Which::ALL.iter())
                .map(|&w| (w, Rope::new(w.make(), w.ends(&e).0)))
                .collect(),
        );
        for steps in FIRST_SETTLE {
            r.run(&s, steps);
        }
        r
    }

    /// `steps` solver steps at `s`.
    pub fn run(&mut self, s: &State, steps: usize) {
        let (e, o) = (ends(s), obstacles(s));
        for (which, rope) in &mut self.0 {
            let (a, b) = which.ends(&e);
            rope.solve(a, b, &o, steps);
        }
    }

    pub fn rope(&self, which: Which) -> &Rope {
        &self.0[which as usize].1
    }
}

/// The cables solved for a held state: each cable's points and skin.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    pub at: Tenths,
    pub ropes: Ropes,
}

/// The solver, with the rotation leg's grid cached: the shapes after each
/// grid point, from 0 out to the farthest reached, each way.
#[derive(Clone, Debug)]
pub struct Solver {
    laid: Option<Ropes>,
    /// `up[k]` is after grid point +(k+1)·2°; `down[k]` after −(k+1)·2°.
    up: Vec<Ropes>,
    down: Vec<Ropes>,
    last: Option<Solved>,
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
            last: None,
        }
    }

    fn laid(&mut self) -> &Ropes {
        self.laid.get_or_insert_with(Ropes::laid)
    }

    /// The cables after rotation grid point `g` (tenths, a multiple of the
    /// grid, 0 for the laid cables), solving the leg out to it if needed.
    fn grid(&mut self, g: i32) -> Ropes {
        if g == 0 {
            return self.laid().clone();
        }
        let k = (g.unsigned_abs() / GRID_TENTHS as u32) as usize;
        let sign = g.signum();
        loop {
            let have = if sign > 0 {
                self.up.len()
            } else {
                self.down.len()
            };
            if have >= k {
                break;
            }
            let mut r = if have == 0 {
                self.laid().clone()
            } else if sign > 0 {
                self.up[have - 1].clone()
            } else {
                self.down[have - 1].clone()
            };
            let at = sign * (have as i32 + 1) * GRID_TENTHS;
            r.run(&State::servos(f64::from(at) / 10.0, 0.0), STEPS_PER_SUBSTEP);
            if sign > 0 {
                self.up.push(r);
            } else {
                self.down.push(r);
            }
        }
        if sign > 0 {
            self.up[k - 1].clone()
        } else {
            self.down[k - 1].clone()
        }
    }

    /// The cables at the held state `s`, or `None` for a state with an
    /// angle that is not a number.
    pub fn at(&mut self, s: &State) -> Option<&Solved> {
        let t = Tenths::of(s)?;
        if self.last.as_ref().map(|l| l.at) != Some(t) {
            let rot = leg(t.rotation);
            let before = if rot.len() >= 2 {
                rot[rot.len() - 2]
            } else {
                0
            };
            let ropes = finish(self.grid(before), t);
            self.last = Some(Solved { at: t, ropes });
        }
        self.last.as_ref()
    }
}

/// From the cables at the rotation grid point just short of `t`'s
/// rotation, the rest of the fixed path: the last rotation sub-step, the
/// tilt leg, the manual joints' legs, and the end settle.
fn finish(mut r: Ropes, t: Tenths) -> Ropes {
    let at = |rot: i32, tilt: i32, tube: i32, cradle: i32| {
        Tenths {
            rotation: rot,
            tilt,
            tube_joint: tube,
            cradle_joint: cradle,
        }
        .state()
    };
    if t.rotation != 0 {
        r.run(&at(t.rotation, 0, 0, 0), STEPS_PER_SUBSTEP);
    }
    for g in leg(t.tilt) {
        r.run(&at(t.rotation, g, 0, 0), STEPS_PER_SUBSTEP);
    }
    for g in leg(t.tube_joint) {
        r.run(&at(t.rotation, t.tilt, g, 0), STEPS_PER_SUBSTEP);
    }
    for g in leg(t.cradle_joint) {
        r.run(&at(t.rotation, t.tilt, t.tube_joint, g), STEPS_PER_SUBSTEP);
    }
    r.run(&t.state(), END_SETTLE);
    r
}

/// The cables at `s`, solved cold along the whole fixed path with no
/// cache (the reference the cache is checked against).
pub fn cold(s: &State) -> Option<Solved> {
    let t = Tenths::of(s)?;
    let mut r = Ropes::laid();
    let rot = leg(t.rotation);
    for &g in rot.iter().take(rot.len().saturating_sub(1)) {
        r.run(&State::servos(f64::from(g) / 10.0, 0.0), STEPS_PER_SUBSTEP);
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
