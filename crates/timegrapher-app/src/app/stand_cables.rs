//! The stand's three cables, simulated as springy rods (the stand model
//! the owner approved on 11 Dec): controller to the rotation servo,
//! rotation servo to the tilt servo, and the microphone's cable from the
//! brass cap to the edge of the desk.
//!
//! Each cable is a chain of equal pieces hinged at joints, so its length
//! is exact and its first piece leaves its plug straight. Each joint bends
//! (and a flat cable twists) against a spring, never bends tighter than
//! the cable's smallest radius, and a flat cable has no joint that bends
//! across its width at all. The shape is the one where the springs,
//! gravity, the far plug and contact with the stand and the desk balance,
//! found by damped Gauss-Newton steps from wherever the cable was.
//!
//! The owner's numbers (9 Dec): the servo cables are 8 in long, sleeved
//! flat 5.5 × 2.5, bend no tighter than R7 the easy way and not at all
//! the other; the microphone cable is Ø5 and bends no tighter than R20.
//! 11 Dec: the cables hold their shape rather than droop; the tilt cable
//! leaves the top of the tilt servo at 6 down; the microphone cable runs
//! 40 cm to the desk's edge, which holds it; the desk and the base's legs
//! are solid to it. Estimates: the stiffness (how far 100 mm held out
//! level sags) and where the desk's edge is.
//!
//! The simulation keeps its state between poses and moves in steps of 2°
//! or less, so a run of poses winds the cables as the bench would. It runs
//! only when the pose changes, never for a repaint or a turn of the view,
//! and only on the drawing's own thread ([`super::stand_drawing`]).

use super::stand_drawing::{cross, dims, dot, flip, ink, sub, Pose, Tri, V3};

/// Points per cable.
const POINTS: usize = 40;
/// The largest turn of either servo between solves, degrees.
const SUBSTEP_DEG: f64 = 2.0;
/// Solver steps: to lay a cable new (two runs, so a run that stalls on a
/// rejected step starts again), per substep of a move, and to settle at its
/// end.
const FIRST_SETTLE: [usize; 2] = [200, 150];
const STEPS_PER_SUBSTEP: usize = 4;
const END_SETTLE: usize = 30;
/// A cable whose far end misses its plug by more than this, mm, is pulled
/// taut (amber).
const TAUT_GAP: f64 = 1.5;
/// A Cholesky pivot this small or less means the step's matrix is not
/// positive definite: the step is retried with more damping.
const PIVOT_FLOOR: f64 = 1e-12;
/// A point inside a part by more than this, mm, is pushed out along the
/// part's normal (less, and the normal is not defined).
const CONTACT_FLOOR: f64 = 1e-9;

/// One cable's make: length, cross-section, bend limit and stiffness.
struct Make {
    length: f64,
    width: f64,
    thick: f64,
    bend_r: f64,
    flat: bool,
    /// How far 100 mm held out level sags, mm (the easy way).
    droop: f64,
    /// Twist stiffness over bending stiffness.
    twist: f64,
}

const SERVO_CABLE: Make = Make {
    length: 203.0,
    width: 5.5,
    thick: 2.5,
    bend_r: 7.0,
    flat: true,
    droop: 5.0,
    twist: 2.0,
};

const MIC_CABLE: Make = Make {
    length: 400.0,
    width: 5.0,
    thick: 5.0,
    bend_r: 20.0,
    flat: false,
    droop: 4.0,
    twist: 0.5,
};

/// A capsule (a segment and a radius) or an oriented box (centre, axes,
/// half sizes) a cable can't pass through, in world mm.
struct Obstacles {
    capsules: Vec<(V3, V3, f64)>,
    boxes: Vec<(V3, [V3; 3], V3)>,
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 {
        mul(a, 1.0 / l)
    } else {
        a
    }
}

/// `v` turned by `th` about the unit axis `u`.
fn turn(v: V3, u: V3, th: f64) -> V3 {
    let (c, s) = (th.cos(), th.sin());
    let k = dot(u, v);
    let x = cross(u, v);
    [
        v[0] * c + x[0] * s + u[0] * k * (1.0 - c),
        v[1] * c + x[1] * s + u[1] * k * (1.0 - c),
        v[2] * c + x[2] * s + u[2] * k * (1.0 - c),
    ]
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
    // The base's legs stand on the desk, so nothing passes under them:
    // each leg is solid down to the desk.
    for zz in [z, 0.0] {
        for sx in [-1.0, 1.0] {
            capsule([sx * LEG_X, LEG_TIP, zz], [sx * LEG_X, CORNER, zz], U_R, 0);
            capsule([sx * LEG_X, CORNER, zz], [sx * 34.4, 5.9, zz], U_R, 0);
            capsule([sx * 34.4, 5.9, zz], [sx * 28.5, 0.0, zz], U_R, 0);
        }
        capsule([-28.5, 0.0, zz], [28.5, 0.0, zz], U_R, 0);
    }
    // The silver tube, and the brass cap the microphone cable leaves.
    capsule([-40.0, ty, h], [4.0, ty, h], 12.0, 2);
    capsule([16.0, ty, h], [24.0, ty, h], 7.5, 2);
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

/// A cable's end at a pose: where it is, the way it leaves, and the plug's
/// width (the way a flat cable's width lies).
#[derive(Clone, Copy)]
struct End {
    at: V3,
    out: V3,
    width: V3,
}

/// The cables' ends at `pose`: the controller's connector, the rotation
/// servo's two ports, a tilt servo port (on the side that is on top at
/// 6 down), the brass cap's tip, and the desk's edge.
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
    let end = |p: V3, n: V3, w: V3, lv: usize| End {
        at: world(pose, p, lv),
        out: turned(pose, p, n, lv),
        width: turned(pose, p, w, lv),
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
        // 12 cm behind the riser and 6 cm to the user's right (estimate).
        desk: End {
            at: [60.0, 120.0, 2.5],
            out: [-0.37, -0.93, 0.0],
            width: [0.0, 0.0, 1.0],
        },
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
struct Shape {
    p: Vec<V3>,
    frames: Vec<[V3; 3]>,
    axes: Vec<V3>,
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

/// One cable as a springy chain of `POINTS` points.
struct Rope {
    make: &'static Make,
    seg: f64,
    rad: f64,
    kb: f64,
    kt: f64,
    th_max: f64,
    /// The joint angles: per joint, flat [twist, easy bend]; round [bend
    /// about the width, bend about the thickness].
    th: Vec<f64>,
    lam: f64,
    shape: Shape,
    gap: f64,
}

impl Rope {
    fn new(make: &'static Make, a: End) -> Rope {
        let seg = make.length / (POINTS - 1) as f64;
        // Stiffness from the sag of 100 mm held out level, gravity 1 per
        // mm of cable: EI = q L^4 / (8 sag).
        let ei = 100f64.powi(4) / (8.0 * make.droop);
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

    fn residuals(&self, s: &Shape, b: Option<End>, o: &Obstacles) -> Vec<Residual> {
        let n = POINTS;
        let mut out = Vec::new();
        if let Some(b) = b {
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
        }
        let last = if b.is_some() { n - 2 } else { n };
        for j in 2..last {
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
        let springs: f64 = (th.iter().enumerate())
            .map(|(k, t)| 0.5 * self.stiffness(k) * t * t)
            .sum();
        let weight: f64 = s.p[2..].iter().map(|p| self.seg * p[2]).sum();
        let misfit: f64 = res.iter().map(|r| 0.5 * r.w * r.r * r.r).sum();
        springs + weight + misfit
    }

    /// Keep each joint within the bend limit (a flat cable's easy bend;
    /// a round cable's bend either way).
    fn limit(&self, t: &mut [f64]) {
        let l = self.th_max;
        for k in (0..t.len()).step_by(2) {
            if self.make.flat {
                t[k + 1] = t[k + 1].clamp(-l, l);
            } else {
                let r = t[k].hypot(t[k + 1]);
                if r > l {
                    t[k] *= l / r;
                    t[k + 1] *= l / r;
                }
            }
        }
    }

    /// `iters` damped Gauss-Newton steps toward rest between `a` and `b`
    /// (or a free far end).
    fn solve(&mut self, a: End, b: Option<End>, o: &Obstacles, iters: usize) {
        let m = self.th.len();
        let n = POINTS;
        let mut th = self.th.clone();
        let mut s = self.lay(a, &th);
        let mut res = self.residuals(&s, b, o);
        let mut e = self.energy(&th, &s, &res);
        for _ in 0..iters {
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
            for r in &res {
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
        self.gap = b.map_or(0.0, |b| len(sub(s.p[n - 1], b.at)));
        self.th = th;
        self.shape = s;
    }

    /// The cable's skin: a flat cable's rounded oblong, or a round one's
    /// circle, carried along the chain in its own frames.
    fn mesh(&self) -> Vec<[V3; 3]> {
        use std::f64::consts::PI;
        let (p, f) = (&self.shape.p, &self.shape.frames);
        let mut sec: Vec<[f64; 2]> = Vec::new();
        if self.make.flat {
            let (hw, r) = (self.make.width / 2.0, self.make.thick / 2.0);
            for sx in [1.0, -1.0] {
                for j in 0..=6 {
                    let a = -PI / 2.0 + f64::from(j) / 6.0 * PI;
                    sec.push([sx * (hw - r + r * a.cos()), sx * r * a.sin()]);
                }
            }
        } else {
            for j in 0..10 {
                let a = f64::from(j) / 10.0 * 2.0 * PI;
                sec.push([
                    a.cos() * self.make.width / 2.0,
                    a.sin() * self.make.width / 2.0,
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

    /// How far the cable would have to stretch to reach its far plug: its
    /// length plus the gap, over its length (for tests).
    #[cfg(test)]
    fn stretch(&self) -> f64 {
        1.0 + self.gap / self.make.length
    }
}

/// Which cable, and so which ends and make.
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

    fn make(self) -> &'static Make {
        match self {
            Which::Microphone => &MIC_CABLE,
            _ => &SERVO_CABLE,
        }
    }
}

/// A cable drawn: its skin, and whether a pose pulls it taut (amber).
pub(crate) struct CableMesh {
    tris: Vec<[V3; 3]>,
    pub(crate) taut: bool,
    is_microphone: bool,
}

impl CableMesh {
    pub(crate) fn tris(&self) -> Vec<Tri> {
        let ink = match (self.taut, self.is_microphone) {
            (true, _) => ink::TAUT,
            (false, true) => ink::BLACK,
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

/// The pose the cables are first laid at: 6 down, rotation and tilt 0.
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
            rope.solve(a, Some(b), &o, steps);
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
                    .map(|&w| (w, Rope::new(w.make(), w.ends(&e).0)))
                    .collect();
                for steps in FIRST_SETTLE {
                    self.run(LAID_AT, steps);
                }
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
        self.out = (self.ropes.iter())
            .map(|(w, r)| CableMesh {
                tris: r.mesh(),
                taut: r.gap > TAUT_GAP,
                is_microphone: *w == Which::Microphone,
            })
            .collect();
        self.pose = Some(pose);
        &self.out
    }

    /// The cables' free points, for tests: all but the two held at each
    /// end (at a port, the brass cap, or the desk's edge).
    #[cfg(test)]
    pub(crate) fn points(&self) -> impl Iterator<Item = V3> + '_ {
        (self.ropes.iter()).flat_map(|(_, r)| r.shape.p[2..POINTS - 2].iter().copied())
    }

    /// How far each servo cable would have to stretch to reach its far
    /// port, for tests.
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
