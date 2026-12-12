//! The cable solver: the three cables brought to rest together between
//! their ends, the stand's parts and the desk (Norm 200 on #3144,
//! 7637319718 and 7638130550; physics forms Hugh 172, 7637406252).
//!
//! It minimises one smooth energy in all three cables' joint angles:
//! - each joint's bend and twist springs;
//! - gravity, 1 per mm of cable;
//! - each far plug (both of its points) and, for a flat cable, its twist;
//! - contact with the parts and the desk: at [`SAMPLES`] fixed points along
//!   each piece, the depth of the cable's surface in each thing near it,
//!   squared, wherever it is inside (the same points every iteration);
//! - contact between each pair of cables, one symmetric term counted once
//!   (see [`crate::pair`]);
//! - desk friction (see [`crate::cables::FRICTION_MU`]).
//!
//! The bend limits are bounds: a flat cable's easy bend within ±the limit,
//! a round cable's bend within a circle. Each iteration takes a projected
//! Newton step (Bertsekas): the energy's full curvature for the springs,
//! gravity and friction, its Gauss-Newton curvature for the squared terms,
//! over the angles not held at a bound; then an Armijo search along the
//! projected path. The solve is at rest when the Newton step on the free
//! angles promises to save at most [`ENERGY_RESOLUTION`] × max(|E|, 1),
//! would move no cable point more than [`REST_MOVE_MM`], and each of the
//! last [`REST_RUN`] accepted steps (all of them, if fewer) moved no point
//! more than that. A solve that reaches its cap is not at rest, and the
//! model can't show the state.

use crate::cables::{ends, obstacles, End, Rope, Ropes, Shape, FRICTION_MU, FRICTION_ROUNDING_MM, POINTS};
use crate::contact::{self, near_parts};
use crate::geom::{add, cross, dot, len, mul, sub, V3};
use crate::pair::{add_pair, Side, Sink};
use crate::pose::State;
use crate::Obstacles;

/// Contact points along each piece, at (i + ½) / [`SAMPLES`] of its
/// length.
pub const SAMPLES: usize = 4;
/// Across a flat cable's width, its core points at these fractions of the
/// core's half-width (#3144, 7638556349).
pub const ACROSS: [f64; 3] = [-1.0, 0.0, 1.0];
/// Contact points this close to touching, mm, are in the Newton step's
/// model (the energy has none until they touch).
pub const CONTACT_MARGIN_MM: f64 = 1.0;
/// The most times the step's model re-picks which contact points touch.
const MODEL_PASSES: usize = 20;
/// A contact point's weight over the bending stiffness (the frozen page's).
pub(crate) const CONTACT_WEIGHT: f64 = 20.0;
/// Plug weights over the bending stiffness: a servo cable's plug, and the
/// microphone cable's desk edge (the frozen page's; Hugh 172: keep them).
const PLUG_WEIGHT_FLAT: f64 = 40.0;
const PLUG_WEIGHT_ROUND: f64 = 10.0;
/// The far plug's twist weight over the twist stiffness.
const TWIST_WEIGHT: f64 = 4.0;
/// At rest, the full Newton step and each of the last [`REST_RUN`]
/// accepted steps move no cable point more than this, mm.
pub const REST_MOVE_MM: f64 = 1e-4;
pub const REST_RUN: usize = 3;
/// The most iterations for one path step, and at the held state.
pub const STEP_CAP: usize = 500;
pub const HELD_CAP: usize = 5000;
/// Armijo's sufficient decrease, and the most halvings of a step.
const ARMIJO: f64 = 1e-4;
/// Halvings along the corrected step's curve before damping takes over.
const SOC_HALVINGS: usize = 4;
/// The undamped step's reach: its largest angle change, rad, at first;
/// doubled after a step passes, cut to a quarter of the try after one that
/// doesn't; and its bounds.
const REACH_START: f64 = 1.0;
const REACH_GROW: f64 = 2.0;
const REACH_MOST: f64 = 1.0;
const REACH_LEAST: f64 = 1e-9;
const REACH_CUT: f64 = 4.0;
const HALVINGS: usize = 40;
/// Marquardt's damping of the Newton step: first this, raised this much
/// while the full step fails Armijo's test, eased this much after each
/// that passes (to none below the first), and no more than this.
const DAMP_LEAST: f64 = 1e-4;
const DAMP_RAISE: f64 = 10.0;
const DAMP_EASE: f64 = 3.0;
const DAMP_MOST: f64 = 1e8;
/// A step's matrix that is not positive definite gets this times its
/// largest diagonal entry added, ten times more each time it still isn't.
const SHIFT_START: f64 = 1e-10;
const SHIFT_MOST: f64 = 1e6;
/// A Newton step promising to save at most this fraction of the energy is
/// below the arithmetic's resolution (f64 keeps about 16 digits; a sum of a
/// few hundred terms loses two or three).
pub const ENERGY_RESOLUTION: f64 = 1e-12;
/// The widest band, radians, next to a bend limit that counts as on it.
const ACTIVE_MOST: f64 = 1e-3;
/// A Cholesky pivot this small or less: not positive definite.
const PIVOT_FLOOR: f64 = 1e-300;
/// The least pivot, of the diagonal's scale, the factorisation keeps: a
/// smaller or negative one is raised to its size or this.
const PIVOT_LEAST: f64 = 1e-8;

/// How a solve ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// At rest by the rule above.
    Rest,
    /// Not: the iterations ran out, or no step lowered the energy.
    NotAtRest,
}

impl Stop {
    pub fn at_rest(self) -> bool {
        self != Stop::NotAtRest
    }
}

/// The energy at a shape, and, when asked, its gradient and step matrix.
pub(crate) struct Eval {
    pub(crate) e: f64,
    pub(crate) g: Vec<f64>,
    /// The step matrix of every term but contact.
    pub(crate) h: Vec<f64>,
    /// Every contact point within [`CONTACT_MARGIN_MM`] of touching: the
    /// Newton step's model scores each as w·max(d + J·δ, 0)²/2, so a step
    /// sees the contacts it would make.
    pub(crate) rows: Vec<Row>,
}

/// One contact point: its weight, its depth (negative short of touching)
/// and the depth's slope over the angles (index, value).
pub(crate) struct Row {
    pub(crate) w: f64,
    pub(crate) d: f64,
    pub(crate) jac: Vec<(usize, f64)>,
}

/// Each dof's joint (its pivot is that point of the chain).
pub(crate) fn joint(a: usize) -> usize {
    a / 2 + 1
}

/// How point `x`, carried by the chain's frame `j` (on piece `j` or at
/// point `j` + 1), moves with each dof: dofs past the frame don't move it.
fn motions(s: &Shape, x: V3, j: usize, out: &mut [V3]) -> usize {
    let top = (2 * j).min(out.len());
    for (a, o) in out.iter_mut().enumerate().take(top) {
        *o = cross(s.axes[a], sub(x, s.p[joint(a)]));
    }
    top
}

/// What the chain carries: a point, or a direction (a frame axis).
#[derive(Clone, Copy)]
pub(crate) enum Carried {
    Point(V3),
    Direction(V3),
}

/// Add f · ∂²x/∂θa∂θb to the matrix over the dofs below `top`, x carried
/// by the chain. With dofs a ≤ b both moving it, its second change is
/// (ωa × ωb) × L + ωb × (ωa × L), L the lever from b's pivot to a point
/// (as gravity's) or the direction itself.
fn path_curvature(ev: &mut Eval, s: &Shape, f: V3, x: Carried, top: usize) {
    let m = ev.g.len();
    add_path_curvature(&mut ev.h, m, 0, s, f, x, top);
}

/// As [`path_curvature`], into the `m` × `m` matrix `h` with the chain's
/// dofs starting at `at`.
pub(crate) fn add_path_curvature(h: &mut [f64], m: usize, at: usize, s: &Shape, f: V3, x: Carried, top: usize) {
    for b in 0..top {
        let wb = s.axes[b];
        let lever = match x {
            Carried::Point(p) => sub(p, s.p[joint(b)]),
            Carried::Direction(d) => d,
        };
        for a in 0..=b {
            let wa = s.axes[a];
            let t = add(cross(cross(wa, wb), lever), cross(wb, cross(wa, lever)));
            let v = dot(f, t);
            h[(at + a) * m + at + b] += v;
            if a != b {
                h[(at + b) * m + at + a] += v;
            }
        }
    }
}

/// Add w·r·J to the gradient and w·J Jᵀ to the matrix, J zero past `top`.
fn add_square(ev: &mut Eval, m: usize, w: f64, r: f64, jac: &[f64], top: usize) {
    for a in 0..top {
        let ja = jac[a];
        if ja == 0.0 {
            continue;
        }
        ev.g[a] += w * r * ja;
        let wa = w * ja;
        let row = a * m;
        for b in 0..top {
            ev.h[row + b] += wa * jac[b];
        }
    }
}

impl Rope {
    pub(crate) fn plug_weight(&self) -> f64 {
        self.kb
            * if self.make.flat {
                PLUG_WEIGHT_FLAT
            } else {
                PLUG_WEIGHT_ROUND
            }
    }

    /// The things the cable could touch, laid as `s`: the desk and the
    /// parts near it.
    fn bodies(&self, s: &Shape, o: &Obstacles) -> Vec<contact::Near> {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for q in &s.p {
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        near_parts(o, lo, hi, self.make.width / 2.0, &[])
    }

    /// The energy at angles `th` (laid from `a` as `s`), with the gradient
    /// and step matrix when `full`.
    fn evaluate(&self, th: &[f64], s: &Shape, b: End, near: &[contact::Near], full: bool) -> Eval {
        let (m, n) = (th.len(), POINTS);
        let mut ev = Eval {
            e: 0.0,
            g: vec![0.0; if full { m } else { 0 }],
            h: vec![0.0; if full { m * m } else { 0 }],
            rows: Vec::new(),
        };
        // Springs.
        for (k, t) in th.iter().enumerate() {
            let kk = self.stiffness(k);
            ev.e += 0.5 * kk * t * t;
            if full {
                ev.g[k] += kk * t;
                ev.h[k * m + k] += kk;
            }
        }
        // Gravity: 1 per mm, so each point past the plug's first piece
        // weighs one piece's length.
        for p in &s.p[2..] {
            ev.e += self.seg * p[2];
        }
        if full {
            self.gravity(s, &mut ev);
        }
        let mut motion = vec![[0.0; 3]; m];
        let mut jac = vec![0.0; m];
        // The far plug: both of its points, and a flat cable's twist.
        let w = self.plug_weight();
        let b2 = add(b.at, mul(b.out, self.seg));
        for (j, target) in [(n - 1, b.at), (n - 2, b2)] {
            let top = if full { motions(s, s.p[j], j - 1, &mut motion) } else { 0 };
            let miss = sub(s.p[j], target);
            if TERMS.load(std::sync::atomic::Ordering::Relaxed) { eprintln!("     plug j {j} w {w:.3e} miss {miss:.4?}"); }
            for (dir, r) in miss.iter().enumerate() {
                ev.e += 0.5 * w * r * r;
                if full {
                    for a in 0..top {
                        jac[a] = motion[a][dir];
                    }
                    add_square(&mut ev, m, w, *r, &jac, top);
                }
            }
            if full {
                // The plug's pull times the point's own second change:
                // the tension's share of the curvature.
                if gn_keep("plug") { path_curvature(&mut ev, s, mul(miss, w), Carried::Point(s.p[j]), top); }
            }
        }
        if self.make.flat {
            let d1 = s.frames[n - 2][0];
            let u = cross(mul(b.out, -1.0), b.width);
            let r = dot(d1, u);
            let wt = self.kt * TWIST_WEIGHT;
            ev.e += 0.5 * wt * r * r;
            if TERMS.load(std::sync::atomic::Ordering::Relaxed) { eprintln!("     twist {:.6e} (r {r:.3e} wt {wt:.3e}) plug w {w:.3e} far miss {:.4?}", 0.5 * wt * r * r, sub(s.p[n - 1], b.at)); }
            if full {
                for (a, x) in jac.iter_mut().enumerate() {
                    *x = dot(cross(s.axes[a], d1), u);
                }
                add_square(&mut ev, m, wt, r, &jac, m);
                if gn_keep("plug") { path_curvature(&mut ev, s, mul(u, wt * r), Carried::Direction(d1), m); }
            }
        }
        let e0 = ev.e;
        self.contact_terms(s, near, full, &mut ev, &mut motion);
        let e1 = ev.e;
        self.friction_terms(s, full, &mut ev, &mut motion);
        if TERMS.load(std::sync::atomic::Ordering::Relaxed) {
            let spring: f64 = th.iter().enumerate().map(|(k, t)| 0.5 * self.stiffness(k) * t * t).sum();
            let grav: f64 = s.p[2..].iter().map(|p| self.seg * p[2]).sum();
            eprintln!("     terms spring {spring:.6e} grav {grav:.6e} plug+twist {:.6e} contact {:.6e} friction {:.6e}", e0 - spring - grav, e1 - e0, ev.e - e1);
        }
        ev
    }

    /// The far plug's misses (both points, x y z, and a flat cable's twist)
    /// and their slopes over this cable's angles.
    fn plug_rows(&self, s: &Shape, b: End) -> (Vec<f64>, Vec<Vec<f64>>) {
        let (m, n) = (self.th.len(), POINTS);
        let mut motion = vec![[0.0; 3]; m];
        let (mut r, mut jac) = (Vec::new(), Vec::new());
        let b2 = add(b.at, mul(b.out, self.seg));
        for (j, target) in [(n - 1, b.at), (n - 2, b2)] {
            let top = motions(s, s.p[j], j - 1, &mut motion);
            let miss = sub(s.p[j], target);
            for (dir, x) in miss.iter().enumerate() {
                r.push(*x);
                jac.push((0..m).map(|a| if a < top { motion[a][dir] } else { 0.0 }).collect());
            }
        }
        if self.make.flat {
            let d1 = s.frames[n - 2][0];
            let u = cross(mul(b.out, -1.0), b.width);
            r.push(dot(d1, u));
            jac.push((0..m).map(|a| dot(cross(s.axes[a], d1), u)).collect());
        }
        (r, jac)
    }

    /// Gravity's gradient and its exact curvature. A point's height moves
    /// with dof a as (ωa × (P − Oa))z; with dofs a ≤ b both moving it,
    /// its second change is ((ωa × ωb) × (P − Ob) + ωb × (ωa × (P − Ob)))z.
    fn gravity(&self, s: &Shape, ev: &mut Eval) {
        let (m, n) = (ev.g.len(), POINTS);
        // tail[j]: the sum of the points past j.
        let mut tail = vec![[0.0; 3]; n + 1];
        for j in (0..n).rev() {
            tail[j] = add(tail[j + 1], s.p[j]);
        }
        let q = self.seg;
        let lever = |b: usize| {
            let jb = joint(b);
            sub(tail[jb + 1], mul(s.p[jb], (n - 1 - jb) as f64))
        };
        for b in 0..m {
            let sb = lever(b);
            ev.g[b] += q * cross(s.axes[b], sb)[2];
            for a in 0..=b {
                let (wa, wb) = (s.axes[a], s.axes[b]);
                let t = add(cross(cross(wa, wb), sb), cross(wb, cross(wa, sb)));
                let v = q * t[2];
                ev.h[a * m + b] += v;
                if a != b {
                    ev.h[b * m + a] += v;
                }
            }
        }
    }

    /// Contact with the parts and the desk at the core's fixed points on
    /// pieces 1 to n − 3: the core's radius less the point's distance to
    /// the thing, squared, weighted. The point moves with its piece, so
    /// the depth's slope is the point's motion against the normal.
    fn contact_terms(&self, s: &Shape, near: &[contact::Near], full: bool, ev: &mut Eval, motion: &mut [V3]) {
        let n = POINTS;
        let big = self.make.width / 2.0;
        let r = self.radius();
        let cw = self.kb * CONTACT_WEIGHT;
        for j in 1..=n - 3 {
            let (a, b) = (s.p[j], s.p[j + 1]);
            let l = len(sub(b, a));
            for q in near {
                // No core point comes within reach (the distance is
                // 1-Lipschitz): an exact cut.
                let s0 = contact::signed_distance(a, &q.body).0;
                let s1 = contact::signed_distance(b, &q.body).0;
                if (s0 + s1 - l) / 2.0 > big + CONTACT_MARGIN_MM {
                    continue;
                }
                for y in self.core(s, j) {
                    let (sd, nn, curv) = contact::field(y, &q.body);
                    let d = r - sd;
                    if d > 0.0 {
                        ev.e += 0.5 * cw * d * d;
                    }
                    if !full || d <= -CONTACT_MARGIN_MM {
                        continue;
                    }
                    let top = motions(s, y, j, motion);
                    let mut row = Vec::with_capacity(top);
                    for (a, dy) in motion.iter().enumerate().take(top) {
                        let x = -dot(nn, *dy);
                        if d > 0.0 {
                            ev.g[a] += cw * d * x;
                        }
                        row.push((a, x));
                    }
                    if d > 0.0 && gn_keep("contact") {
                        // The push times the depth's own curvature: the
                        // point's second change along the normal, and the
                        // normal turning as the point moves.
                        let m = ev.g.len();
                        add_path_curvature(&mut ev.h, m, 0, s, mul(nn, -cw * d), Carried::Point(y), top);
                        let turned: Vec<V3> = motion[..top].iter().map(|dy| [0, 1, 2].map(|k| dot(curv[k], *dy))).collect();
                        for a in 0..top {
                            for (b, tb) in turned.iter().enumerate() {
                                ev.h[a * m + b] -= cw * d * dot(motion[a], *tb);
                            }
                        }
                    }
                    ev.rows.push(Row { w: cw, d, jac: row });
                }
            }
        }
    }

    /// The core's radius: a round cable's half-width, a flat one's
    /// half-thickness.
    pub(crate) fn radius(&self) -> f64 {
        if self.make.flat {
            self.make.thick / 2.0
        } else {
            self.make.width / 2.0
        }
    }

    /// The core's half-width across, along the width axis: a flat cable's
    /// (width − thickness) / 2; none for a round one.
    pub(crate) fn reach(&self) -> f64 {
        if self.make.flat {
            (self.make.width - self.make.thick) / 2.0
        } else {
            0.0
        }
    }

    /// The core points scored on piece `j`, in one fixed order: along the
    /// piece at (i + ½) / [`SAMPLES`], and at each of those, across a flat
    /// cable's width at [`ACROSS`] of its reach.
    pub(crate) fn core(&self, s: &Shape, j: usize) -> impl Iterator<Item = V3> + '_ {
        let (a, b, w) = (s.p[j], s.p[j + 1], s.frames[j][0]);
        let reach = self.reach();
        let across: &'static [f64] = if self.make.flat { &ACROSS } else { &[0.0] };
        (0..SAMPLES).flat_map(move |i| {
            let x = add(a, mul(sub(b, a), (i as f64 + 0.5) / SAMPLES as f64));
            across.iter().map(move |k| add(x, mul(w, k * reach)))
        })
    }

    /// Desk friction: μ N φ(slide), φ(d) = d²/2ε within ε of no slide,
    /// d − ε/2 beyond, with its exact slope and curvature (the slide's own
    /// and the held point's path's).
    fn friction_terms(&self, s: &Shape, full: bool, ev: &mut Eval, motion: &mut [V3]) {
        let m = motion.len();
        let normal = self.seg * FRICTION_MU;
        let eps = FRICTION_ROUNDING_MM;
        for &(j, held) in &self.held {
            let d2 = [s.p[j][0] - held[0], s.p[j][1] - held[1]];
            let d = crate::geom::hypot2(d2[0], d2[1]);
            ev.e += if d < eps {
                normal * d * d / (2.0 * eps)
            } else {
                normal * (d - eps / 2.0)
            };
            if !full {
                continue;
            }
            let w = normal / d.max(eps);
            let top = motions(s, s.p[j], j - 1, motion);
            // Slope μ N Δ / max(d, ε); curvature μ N / ε within ε, and
            // μ N / d across the slide (none along it) beyond.
            let u = if d >= eps { [d2[0] / d, d2[1] / d] } else { [0.0, 0.0] };
            let c = [0, 1].map(|i| [0, 1].map(|k| w * (f64::from(u8::from(i == k)) - u[i] * u[k])));
            for a in 0..top {
                ev.g[a] += w * (d2[0] * motion[a][0] + d2[1] * motion[a][1]);
                let row = a * m;
                for b in 0..top {
                    let mut v = 0.0;
                    for i in 0..2 {
                        for k in 0..2 {
                            v += motion[a][i] * c[i][k] * motion[b][k];
                        }
                    }
                    ev.h[row + b] += v;
                }
            }
            // The point's own second change, as gravity's: with dofs
            // a ≤ b both moving it, (ωa × ωb) × (P − Ob) + ωb × (ωa × (P − Ob)),
            // along the slope.
            let slope = [w * d2[0], w * d2[1], 0.0];
            for b in 0..top {
                let wb = s.axes[b];
                let lever = sub(s.p[j], s.p[joint(b)]);
                for a in 0..=b {
                    let wa = s.axes[a];
                    let t = add(cross(cross(wa, wb), lever), cross(wb, cross(wa, lever)));
                    let v = dot(slope, t);
                    ev.h[a * m + b] += v;
                    if a != b {
                        ev.h[b * m + a] += v;
                    }
                }
            }
        }
    }

    /// `th` moved onto the bend limits: a flat cable's easy bend clamped,
    /// a round cable's bend pulled into its circle.
    fn project(&self, th: &mut [f64]) {
        let l = self.th_max;
        for k in (0..th.len()).step_by(2) {
            if self.make.flat {
                th[k + 1] = th[k + 1].clamp(-l, l);
            } else {
                let r = crate::geom::hypot2(th[k], th[k + 1]);
                if r > l {
                    th[k] *= l / r;
                    th[k + 1] *= l / r;
                }
            }
        }
    }

    /// The projected gradient's largest entry: how far one gradient step
    /// moves `th` once it is put back within the limits.
    fn projected_gradient(&self, th: &[f64], g: &[f64]) -> f64 {
        let mut t: Vec<f64> = th.iter().zip(g).map(|(t, g)| t - g).collect();
        self.project(&mut t);
        (th.iter().zip(&t)).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
    }

    /// The directions the step may take: every dof, except a flat cable's
    /// bend held at its limit with the energy pushing it further, and a
    /// round cable's bend at its circle with the energy pushing it out,
    /// which may only move round the circle.
    /// Within `eps` of a limit counts as on it, and `at` is where the
    /// cable's angles start among the joint solve's.
    fn free_directions(&self, th: &[f64], g: &[f64], eps: f64, at: usize, out: &mut Vec<Vec<(usize, f64)>>) {
        let l = self.th_max;
        for k in (0..th.len()).step_by(2) {
            if self.make.flat {
                out.push(vec![(at + k, 1.0)]);
                let held = (th[k + 1] >= l - eps && g[k + 1] < 0.0)
                    || (th[k + 1] <= -l + eps && g[k + 1] > 0.0);
                if !held {
                    out.push(vec![(at + k + 1, 1.0)]);
                }
            } else {
                let r = crate::geom::hypot2(th[k], th[k + 1]);
                if r >= l - eps && r > 0.0 && th[k] * g[k] + th[k + 1] * g[k + 1] < 0.0 {
                    out.push(vec![(at + k, -th[k + 1] / r), (at + k + 1, th[k] / r)]);
                } else {
                    out.push(vec![(at + k, 1.0)]);
                    out.push(vec![(at + k + 1, 1.0)]);
                }
            }
        }
    }
}

/// The three cables as one solve: each cable's ends, where its angles
/// start among the joint angles, and the parts.
struct Joint<'a> {
    ropes: Vec<&'a Rope>,
    ends: Vec<(End, End)>,
    at: Vec<usize>,
    m: usize,
    o: &'a Obstacles,
}

/// The cables' shapes and the things near each.
type Laid = (Vec<Shape>, Vec<Vec<contact::Near>>);

impl<'a> Joint<'a> {
    fn new(ropes: &'a Ropes, st: &State, o: &'a Obstacles) -> Joint<'a> {
        let e = ends(st);
        let mut at = Vec::new();
        let mut m = 0;
        for (_, r) in &ropes.0 {
            at.push(m);
            m += r.th.len();
        }
        Joint {
            ropes: ropes.0.iter().map(|(_, r)| r).collect(),
            ends: ropes.0.iter().map(|(w, _)| w.ends(&e)).collect(),
            at,
            m,
            o,
        }
    }

    fn part<'t>(&self, th: &'t [f64], i: usize) -> &'t [f64] {
        &th[self.at[i]..self.at[i] + self.ropes[i].th.len()]
    }

    fn lay(&self, th: &[f64]) -> Laid {
        let shapes: Vec<Shape> = (0..self.ropes.len())
            .map(|i| self.ropes[i].lay(self.ends[i].0, self.part(th, i)))
            .collect();
        let near = (self.ropes.iter().zip(&shapes))
            .map(|(r, s)| r.bodies(s, self.o))
            .collect();
        (shapes, near)
    }

    /// The joint energy: each cable's own terms in turn, then each pair's
    /// contact (0–1, 0–2, 1–2), always in that order.
    fn evaluate(&self, th: &[f64], (shapes, near): &Laid, full: bool) -> Eval {
        let _t = timer(if full { 1 } else { 2 });
        let m = self.m;
        let mut ev = Eval {
            e: 0.0,
            g: vec![0.0; if full { m } else { 0 }],
            h: vec![0.0; if full { m * m } else { 0 }],
            rows: Vec::new(),
        };
        for (i, r) in self.ropes.iter().enumerate() {
            let one = r.evaluate(self.part(th, i), &shapes[i], self.ends[i].1, &near[i], full);
            ev.e += one.e;
            if full {
                let at = self.at[i];
                for mut row in one.rows {
                    for x in &mut row.jac {
                        x.0 += at;
                    }
                    ev.rows.push(row);
                }
                let (k, at) = (one.g.len(), self.at[i]);
                for a in 0..k {
                    ev.g[at + a] += one.g[a];
                    let row = (at + a) * m + at;
                    for b in 0..k {
                        ev.h[row + b] += one.h[a * k + b];
                    }
                }
            }
        }
        let side = |i: usize| Side {
            rope: self.ropes[i],
            s: &shapes[i],
            at: self.at[i],
        };
        for i in 0..self.ropes.len() {
            for k in i + 1..self.ropes.len() {
                let mut sink = Sink {
                    e: &mut ev.e,
                    g: &mut ev.g,
                    h: &mut ev.h,
                    m: if full { m } else { 0 },
                    rows: &mut ev.rows,
                };
                add_pair(side(i), side(k), full, &mut sink);
            }
        }
        ev
    }

    fn project(&self, th: &mut [f64]) {
        for (i, r) in self.ropes.iter().enumerate() {
            let at = self.at[i];
            r.project(&mut th[at..at + r.th.len()]);
        }
    }

    /// The projected gradient's largest entry over all the angles.
    fn projected_gradient(&self, th: &[f64], g: &[f64]) -> f64 {
        (0..self.ropes.len()).fold(0.0, |m, i| {
            m.max(self.ropes[i].projected_gradient(self.part(th, i), self.part(g, i)))
        })
    }

    /// The directions the step may take, over all the angles (Bertsekas'
    /// ε-active set: within the projected gradient's size of a limit, at
    /// most [`ACTIVE_MOST`], counts as on it, so the band shrinks to 0 at
    /// rest).
    fn free_directions(&self, th: &[f64], g: &[f64]) -> Vec<Vec<(usize, f64)>> {
        let eps = self.projected_gradient(th, g).min(ACTIVE_MOST);
        let mut out = Vec::new();
        for (i, r) in self.ropes.iter().enumerate() {
            r.free_directions(self.part(th, i), self.part(g, i), eps, self.at[i], &mut out);
        }
        out
    }

    /// The Newton direction over the free directions, the matrix shifted
    /// until it is positive definite; `None` if no shift makes it so.
    /// With `damp` > 0, each diagonal entry is raised by `damp` times
    /// itself (Marquardt's damping).
    /// With `near`, the rows within [`CONTACT_MARGIN_MM`] of touching are
    /// in the model too; without, only those that touch.
    fn newton(&self, ev: &Eval, th: &[f64], damp: f64, near: bool) -> Option<Vec<f64>> {
        self.newton_on(ev, th, damp, near, &ev.g)
    }

    /// [`Self::newton`] with the matrix and free directions at `ev` but the
    /// gradient `g` (the second-order correction's chord step uses the
    /// gradient where the full step lands).
    fn newton_on(&self, ev: &Eval, th: &[f64], damp: f64, near: bool, g: &[f64]) -> Option<Vec<f64>> {
        let _t = timer(0);
        let m = self.m;
        let cols = self.free_directions(th, &ev.g);
        let c = cols.len();
        // Where each angle lands among the free directions.
        let mut at: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
        for (i, ci) in cols.iter().enumerate() {
            for &(a, v) in ci {
                at[a].push((i, v));
            }
        }
        let mut hr = vec![0.0; c * c];
        let mut gr = vec![0.0; c];
        for (i, ci) in cols.iter().enumerate() {
            gr[i] = ci.iter().map(|&(a, v)| v * g[a]).sum();
            for (k, ck) in cols.iter().enumerate() {
                let mut v = 0.0;
                for &(a, va) in ci {
                    for &(b, vb) in ck {
                        v += va * vb * ev.h[a * m + b];
                    }
                }
                hr[i * c + k] = v;
            }
        }
        // A round cable's bend held on its circle moves round it: the
        // circle's own curvature, times the push outward (the bound's
        // multiplier), is part of the curvature along it.
        for (i, ci) in cols.iter().enumerate() {
            if let [(k, _), (k1, _)] = ci[..] {
                let r = crate::geom::hypot2(th[k], th[k1]);
                let push = -(ev.g[k] * th[k] + ev.g[k1] * th[k1]) / r;
                hr[i * c + i] += push / r;
            }
        }
        let scale = (0..c).fold(0.0_f64, |s, i| s.max(hr[i * c + i].abs())).max(1.0);
        for i in 0..c {
            hr[i * c + i] += damp * hr[i * c + i].abs();
        }
        // Each contact row over the free directions.
        let rows: Vec<(f64, f64, Vec<(usize, f64)>)> = (ev.rows.iter())
            .filter(|r| near || r.d > 0.0)
            .map(|r| {
                let mut dense: Vec<(usize, f64)> = Vec::new();
                for &(a, x) in &r.jac {
                    for &(i, v) in &at[a] {
                        dense.push((i, x * v));
                    }
                }
                (r.w, r.d, dense)
            })
            .collect();
        // The model: hr and the gradient's other terms, plus each row
        // while its linearised depth is positive, the rows that touch
        // picked again from each solution until they stay the same (at
        // most [`MODEL_PASSES`] times). Its gradient at no step is the
        // true one, so the right side starts as −gr.
        let mut on: Vec<bool> = rows.iter().map(|r| r.1 > 0.0).collect();
        let mut mat = hr;
        let mut rhs: Vec<f64> = gr.iter().map(|v| -v).collect();
        for (r, _) in rows.iter().zip(&on).filter(|(_, o)| **o) {
            outer(&mut mat, c, r.0, &r.2);
        }
        let mut x = Vec::new();
        for _ in 0..MODEL_PASSES {
            PASSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            x = shifted_solve(&mat, &rhs, c, scale)?;
            let mut changed = false;
            for (k, r) in rows.iter().enumerate() {
                let now = r.1 + r.2.iter().map(|&(i, v)| v * x[i]).sum::<f64>() > 0.0;
                if now != on[k] {
                    changed = true;
                    on[k] = now;
                    let sign = if now { 1.0 } else { -1.0 };
                    outer(&mut mat, c, sign * r.0, &r.2);
                    for &(i, v) in &r.2 {
                        rhs[i] -= sign * r.0 * r.1 * v;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let mut d = vec![0.0; m];
        for (ci, xi) in cols.iter().zip(&x) {
            for &(a, v) in ci {
                d[a] += v * xi;
            }
        }
        Some(d)
    }

    /// Whether the full Newton step `d` is below what the arithmetic can
    /// resolve (Norm 200, 7638130550): it promises to save at most
    /// [`ENERGY_RESOLUTION`] × max(|E|, 1), and it would move no point more
    /// than [`REST_MOVE_MM`].
    fn below_resolution(&self, th: &[f64], d: &[f64], ev: &Eval, shapes: &[Shape]) -> bool {
        let save = -(ev.g.iter().zip(d)).map(|(g, d)| g * d).sum::<f64>();
        if save > ENERGY_RESOLUTION * ev.e.abs().max(1.0) {
            return false;
        }
        let mut t2: Vec<f64> = th.iter().zip(d).map(|(t, d)| t + d).collect();
        self.project(&mut t2);
        let s2: Vec<Shape> = (0..self.ropes.len())
            .map(|i| self.ropes[i].lay(self.ends[i].0, self.part(&t2, i)))
            .collect();
        moved(shapes, &s2) <= REST_MOVE_MM
    }

    /// An Armijo search along the projected path θ + α d, α = 1, ½, ¼, …:
    /// the first α whose energy falls by at least [`ARMIJO`] of the
    /// gradient's prediction.
    fn search(&self, th: &[f64], d: &[f64], ev: &Eval) -> Option<(Vec<f64>, Laid)> {
        let mut alpha = 1.0;
        for _ in 0..HALVINGS {
            if let Some(x) = self.try_step(th, d, ev, alpha) {
                return Some(x);
            }
            alpha *= 0.5;
        }
        None
    }

    /// The step θ + α d put back within the limits, if it passes Armijo's
    /// test: the energy falls by at least [`ARMIJO`] of the gradient's
    /// prediction.
    fn try_step(&self, th: &[f64], d: &[f64], ev: &Eval, alpha: f64) -> Option<(Vec<f64>, Laid)> {
        let mut t2: Vec<f64> = th.iter().zip(d).map(|(t, d)| t + alpha * d).collect();
        self.project(&mut t2);
        let pred: f64 = (ev.g.iter().zip(t2.iter().zip(th))).map(|(g, (x, y))| g * (x - y)).sum();
        if pred >= 0.0 {
            return None;
        }
        let laid = self.lay(&t2);
        let e2 = self.evaluate(&t2, &laid, false).e;
        (e2 <= ev.e + ARMIJO * pred).then_some((t2, laid))
    }

    /// The full step `d` with its second-order correction (Maratos'
    /// effect): a plug's hold is so stiff that the straight step, though
    /// right to first order, leaves the plug by its second-order bend. The
    /// correction is the least change of angles that puts each plug's
    /// points back where the step's linear model put them, and the step
    /// θ + αd + α²s passes if Armijo's test on `d` does.
    fn corrected(&self, th: &[f64], d: &[f64], ev: &Eval, laid: &Laid) -> Option<(Vec<f64>, Laid)> {
        let mut t1: Vec<f64> = th.iter().zip(d).map(|(t, d)| t + d).collect();
        self.project(&mut t1);
        let l1 = self.lay(&t1);
        let mut s = vec![0.0; self.m];
        for (i, r) in self.ropes.iter().enumerate() {
            let at = self.at[i];
            let mi = r.th.len();
            let (r0, j0) = r.plug_rows(&laid.0[i], self.ends[i].1);
            let (r1, _) = r.plug_rows(&l1.0[i], self.ends[i].1);
            let k = r0.len();
            // What is left once the linear model's own change is taken off.
            let e: Vec<f64> = (0..k)
                .map(|q| r1[q] - r0[q] - (0..mi).map(|a| j0[q][a] * (t1[at + a] - th[at + a])).sum::<f64>())
                .collect();
            let mut jj = vec![0.0; k * k];
            for q in 0..k {
                for p in 0..k {
                    jj[q * k + p] = (0..mi).map(|a| j0[q][a] * j0[p][a]).sum();
                }
            }
            let scale = (0..k).fold(0.0_f64, |m, q| m.max(jj[q * k + q])).max(1e-300);
            for q in 0..k {
                jj[q * k + q] += 1e-12 * scale;
            }
            let y = cholesky_solve(&jj, &e, k, 0.0)?;
            for a in 0..mi {
                s[at + a] = -(0..k).map(|q| j0[q][a] * y[q]).sum::<f64>();
            }
        }
        let gd: f64 = ev.g.iter().zip(d).map(|(g, d)| g * d).sum();
        if gd >= 0.0 {
            return None;
        }
        let mut alpha = 1.0;
        for _ in 0..SOC_HALVINGS {
            let mut t2: Vec<f64> = (th.iter().zip(d.iter().zip(&s))).map(|(t, (d, s))| t + alpha * d + alpha * alpha * s).collect();
            self.project(&mut t2);
            let l2 = self.lay(&t2);
            let e2 = self.evaluate(&t2, &l2, false).e;
            if std::env::var("STAND_DEBUG").as_deref() == Ok("8") {
                eprintln!("   soc alpha {alpha} de {:.3e} gd {gd:.3e} |s| {:.3e}", e2 - ev.e, s.iter().fold(0.0_f64, |m, v| m.max(v.abs())));
            }
            if e2 <= ev.e + ARMIJO * alpha * gd {
                return Some((t2, l2));
            }
            alpha *= 0.5;
        }
        None
    }

    /// From the cables' present angles, the rest solve within `cap`
    /// iterations; with `stop` false, exactly `cap` iterations whatever.
    fn solve(&self, cap: usize, stop: bool) -> (Vec<f64>, Vec<Shape>, Stop, usize) {
        let mut th: Vec<f64> = self.ropes.iter().flat_map(|r| r.th.iter().copied()).collect();
        let mut laid = self.lay(&th);
        let mut ev = self.evaluate(&th, &laid, true);
        let mut moves: Vec<f64> = Vec::new();
        let mut used = 0;
        let mut end = Stop::NotAtRest;
        let mut damp = 0.0;
        let mut reach = REACH_START;
        loop {
            let quiet = moves.iter().rev().take(REST_RUN).all(|v| *v <= REST_MOVE_MM);
            // The undamped step: for the rest test, and the first try.
            let step = if (stop && quiet) || damp == 0.0 { self.newton(&ev, &th, 0.0, false) } else { None };
            if stop && quiet {
                if let Some(d) = &step {
                    if self.below_resolution(&th, d, &ev, &laid.0) {
                        end = Stop::Rest;
                        break;
                    }
                }
            }
            if used >= cap {
                break;
            }
            used += 1;
            // The Newton step: undamped, first on the contacts that touch,
            // then with those near touching too; then damped more until its
            // full step passes Armijo's test, and less after each that
            // does; failing all, a search down the gradient.
            let mut found = None;
            let mut how = "plain";
            if damp == 0.0 {
                let plain = step.clone().or_else(|| self.newton(&ev, &th, 0.0, false));
                if let Some(mut d) = plain {
                    // Within the reach; the full step, then with its
                    // correction. The reach grows after one passes and is
                    // cut to a quarter of what was tried otherwise.
                    let big = d.iter().fold(0.0_f64, |x, v| x.max(v.abs()));
                    let f = (reach / big).min(1.0);
                    d.iter_mut().for_each(|v| *v *= f);
                    found = self.try_step(&th, &d, &ev, 1.0);
                    if found.is_none() {
                        how = "soc";
                        found = self.corrected(&th, &d, &ev, &laid);
                    }
                    reach = if found.is_some() {
                        (reach * REACH_GROW).min(REACH_MOST)
                    } else {
                        (f * big / REACH_CUT).max(REACH_LEAST)
                    };
                }
            }
            if found.is_none() { how = "damped"; }
            while found.is_none() && damp <= DAMP_MOST {
                let d = self.newton(&ev, &th, damp, true);
                if let Some(x) = d.and_then(|d| self.try_step(&th, &d, &ev, 1.0)) {
                    found = Some(x);
                    damp = if damp <= DAMP_LEAST { 0.0 } else { damp / DAMP_EASE };
                    break;
                }
                damp = if damp == 0.0 { DAMP_LEAST } else { damp * DAMP_RAISE };
            }
            if found.is_none() {
                how = "down";
                damp = DAMP_LEAST;
                let down: Vec<f64> = ev.g.iter().map(|v| -v).collect();
                found = self.search(&th, &down, &ev);
            }
            let Some((t2, l2)) = found else {
                if std::env::var("STAND_DEBUG").is_ok() {
                    let none = (0..12).all(|k| self.newton(&ev, &th, if k == 0 { 0.0 } else { 1e-4 * 10f64.powi(k) }, true).is_none());
                    eprintln!("DBG break: newton none at all damps {none}");
                    let mut a = 1e-6;
                    for _ in 0..8 {
                        let mut t2: Vec<f64> = th.iter().zip(&ev.g).map(|(t, g)| t - a * g).collect();
                        self.project(&mut t2);
                        let pred: f64 = (ev.g.iter().zip(t2.iter().zip(&th))).map(|(g, (x, y))| g * (x - y)).sum();
                        let e2 = self.evaluate(&t2, &self.lay(&t2), false).e;
                        eprintln!("   alpha {a:.1e} pred {pred:.3e} actual {:.3e}", e2 - ev.e);
                        a *= 0.1;
                    }
                }
                break;
            };
            if std::env::var("STAND_DEBUG").as_deref() == Ok("2") && (used < 30 || used % 50 == 0 || (used > 300 && used < 330)) {
                let save = step.as_ref().map(|d| -(ev.g.iter().zip(d)).map(|(g, d)| g * d).sum::<f64>()).unwrap_or(f64::NAN);
                let nfree = self.free_directions(&th, &ev.g).len();
                eprintln!("  it {used} {how} reach {reach:.1e} pg {:.2e} e {:.12e} save {save:.2e} damp {damp:.1e} moved {:.2e} free {nfree}", self.projected_gradient(&th, &ev.g), ev.e, moved(&laid.0, &l2.0));
            }
            if std::env::var("STAND_DEBUG").as_deref() == Ok("7") && used == cap {
                if let Some(d) = self.newton(&ev, &th, 0.0, false) {
                    let gd: f64 = ev.g.iter().zip(&d).map(|(g, d)| g * d).sum();
                    let mut hd = 0.0;
                    for a in 0..self.m { for b in 0..self.m { hd += d[a] * ev.h[a * self.m + b] * d[b]; } }
                    let mut rd = 0.0;
                    for r in ev.rows.iter().filter(|r| r.d > 0.0) { let j: f64 = r.jac.iter().map(|&(i, v)| v * d[i]).sum(); rd += r.w * j * j; }
                    eprintln!("   g.d {gd:.3e} dHd(nonrows) {hd:.3e} rows {rd:.3e}");
                    eprintln!("   |d|max {:.3e} at {}", d.iter().fold(0.0_f64, |m, v| m.max(v.abs())), d.iter().enumerate().fold((0, 0.0_f64), |(bi, bv), (i, v)| if v.abs() > bv { (i, v.abs()) } else { (bi, bv) }).0);
                    for alpha in [0.0, 0.1, 0.3, 1.0] {
                        TERMS.store(true, std::sync::atomic::Ordering::Relaxed);
                        let t2: Vec<f64> = th.iter().zip(&d).map(|(t, d)| t + alpha * d).collect();
                        let lt = self.lay(&t2);
                        let i = 2;
                        eprintln!("    alpha {alpha}");
                        self.ropes[i].evaluate(self.part(&t2, i), &lt.0[i], self.ends[i].1, &[], false);
                        TERMS.store(false, std::sync::atomic::Ordering::Relaxed);
                    }
                    for alpha in [1e-3, 1e-2, 0.1, 0.3, 1.0, 2.0, 4.0] {
                        let t2: Vec<f64> = th.iter().zip(&d).map(|(t, d)| t + alpha * d).collect();
                        let lt = self.lay(&t2);
                        let e2 = self.evaluate(&t2, &lt, false).e;
                        let mut parts = String::new();
                        for (i, r) in self.ropes.iter().enumerate() {
                            let a0 = r.evaluate(self.part(&th, i), &laid.0[i], self.ends[i].1, &laid.1[i], false).e;
                            let a1 = r.evaluate(self.part(&t2, i), &lt.0[i], self.ends[i].1, &lt.1[i], false).e;
                            let b0 = r.evaluate(self.part(&th, i), &laid.0[i], self.ends[i].1, &[], false).e;
                            let b1 = r.evaluate(self.part(&t2, i), &lt.0[i], self.ends[i].1, &[], false).e;
                            parts += &format!(" c{i} free {:.3e} parts {:.3e}", b1 - b0, (a1 - b1) - (a0 - b0));
                        }
                        eprintln!("   alpha {alpha}: de {:.4e} model {:.4e} |{parts}", e2 - ev.e, alpha * gd + 0.5 * alpha * alpha * (hd + rd));
                    }
                }
            }
            if std::env::var("STAND_DEBUG").as_deref() == Ok("6") && used == cap {
                for (i, (a, b)) in laid.0.iter().zip(&l2.0).enumerate() {
                    let (mut bj, mut bv) = (0, 0.0_f64);
                    for (j, (p, q)) in a.p.iter().zip(&b.p).enumerate() {
                        let v = len(sub(*p, *q));
                        if v > bv { bv = v; bj = j; }
                    }
                    eprintln!("   cable {i} moved {bv:.2e} at point {bj} z {:.2} dir {:.3?} held {:?} damp {damp:.1e}", a.p[bj][2], sub(b.p[bj], a.p[bj]), self.ropes[i].held.iter().map(|h| h.0).collect::<Vec<_>>());
                }
            }
            moves.push(moved(&laid.0, &l2.0));
            th = t2;
            laid = l2;
            ev = self.evaluate(&th, &laid, true);
        }
        if std::env::var("STAND_DEBUG").is_ok() {
            let d = self.newton(&ev, &th, 0.0, false).unwrap_or_default();
            let save = -(ev.g.iter().zip(&d)).map(|(g, d)| g * d).sum::<f64>();
            eprintln!("DBG time newton {:?} full {:?} energy {:?} passes {}", (TIMES[0].load(std::sync::atomic::Ordering::Relaxed), COUNTS[0].load(std::sync::atomic::Ordering::Relaxed)), (TIMES[1].load(std::sync::atomic::Ordering::Relaxed), COUNTS[1].load(std::sync::atomic::Ordering::Relaxed)), (TIMES[2].load(std::sync::atomic::Ordering::Relaxed), COUNTS[2].load(std::sync::atomic::Ordering::Relaxed)), PASSES.load(std::sync::atomic::Ordering::Relaxed));
            eprintln!("DBG shifts {} last {:e}", SHIFTS.load(std::sync::atomic::Ordering::Relaxed), f64::from_bits(LASTSHIFT.load(std::sync::atomic::Ordering::Relaxed)));
            eprintln!("DBG solve cap {cap} stop {stop}: {end:?} after {used}, e {:.6e} save {save:.3e} pg {:.3e} last {:?}", ev.e, self.projected_gradient(&th, &ev.g), moves.iter().rev().take(4).map(|v| format!("{v:.1e}")).collect::<Vec<_>>());
        }
        (th, laid.0, end, used)
    }
}

pub static TIMES: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];
pub static COUNTS: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];
pub static SHIFTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static LASTSHIFT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static TERMS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PASSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
struct Timer(usize, std::time::Instant);
#[allow(non_snake_case)]
fn timer(k: usize) -> Timer { Timer(k, std::time::Instant::now()) }
impl Drop for Timer { fn drop(&mut self) { TIMES[self.0].fetch_add(self.1.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed); COUNTS[self.0].fetch_add(1, std::sync::atomic::Ordering::Relaxed); } }

/// The farthest any cable point moved from `a` to `b`, mm.
fn moved(a: &[Shape], b: &[Shape]) -> f64 {
    (a.iter().zip(b))
        .flat_map(|(x, y)| x.p.iter().zip(&y.p))
        .fold(0.0_f64, |m, (p, q)| m.max(len(sub(*p, *q))))
}

/// Bring the three cables to rest together at `st` within `cap`
/// iterations; with `stop` false, run exactly `cap` iterations whatever
/// (the sweep's convergence check). Each cable takes the new shape, its
/// far end's miss and its contacts. Returns how it ended and the
/// iterations used.
pub(crate) fn rest(ropes: &mut Ropes, st: &State, cap: usize, stop: bool) -> (Stop, usize) {
    let o = obstacles(st);
    let (th, shapes, end, used) = Joint::new(ropes, st, &o).solve(cap, stop);
    let e = ends(st);
    let mut at = 0;
    for ((which, rope), shape) in ropes.0.iter_mut().zip(shapes) {
        let k = rope.th.len();
        rope.th = th[at..at + k].to_vec();
        at += k;
        rope.att = sub(which.ends(&e).1.at, shape.p[POINTS - 1]);
        rope.shape = shape;
        rope.shaped = true;
    }
    for i in 0..ropes.0.len() {
        let others = ropes.others(i);
        let rope = &mut ropes.0[i].1;
        rope.contacts = contact::contacts(rope.make, &rope.shape, &o, &others);
    }
    (end, used)
}

/// Add w·r rᵀ to the `c` × `c` matrix `mat`, r sparse.
fn outer(mat: &mut [f64], c: usize, w: f64, r: &[(usize, f64)]) {
    for &(i, vi) in r {
        let row = i * c;
        for &(k, vk) in r {
            mat[row + k] += w * vi * vk;
        }
    }
}

/// Solve `mat x = rhs`, with the smallest shift of the diagonal (none,
/// then from [`SHIFT_START`] of `scale`, ten times more each try) that
/// makes `mat` positive definite; `None` if none up to [`SHIFT_MOST`] does.
fn shifted_solve(mat: &[f64], rhs: &[f64], c: usize, scale: f64) -> Option<Vec<f64>> {
    if std::env::var("STAND_UNIFORM").is_ok() {
    let mut shift = 0.0;
    loop {
        let mut hs = mat.to_vec();
        for i in 0..c {
            hs[i * c + i] += shift;
        }
        if let Some(x) = cholesky_solve(&hs, rhs, c, 0.0) {
            if shift > 0.0 { SHIFTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed); LASTSHIFT.store(shift.to_bits(), std::sync::atomic::Ordering::Relaxed); }
            return Some(x);
        }
        shift = if shift == 0.0 {
            SHIFT_START * scale
        } else {
            shift * 10.0
        };
        if shift > SHIFT_MOST * scale {
            return None;
        }
    }
    }
    modified_solve(mat, rhs, c, PIVOT_LEAST * scale)
}

/// Solve `h x = g` with Gill, Murray and Wright's modified Cholesky
/// (L D Lᵀ): each pivot is raised to at least `least`, to its own size, and
/// to what keeps L's entries bounded by β (β² the larger of the largest
/// diagonal entry and the largest other one over √(m² − 1)), so the matrix
/// solved is positive definite and differs from `h` only where `h` is not.
fn modified_solve(h: &[f64], g: &[f64], m: usize, least: f64) -> Option<Vec<f64>> {
    let gamma = (0..m).fold(0.0_f64, |x, i| x.max(h[i * m + i].abs()));
    let mut xi = 0.0_f64;
    for i in 0..m {
        for j in 0..i {
            xi = xi.max(h[i * m + j].abs());
        }
    }
    let n2 = ((m * m) as f64 - 1.0).max(1.0);
    let beta2 = gamma.max(xi / n2.sqrt()).max(f64::EPSILON);
    // c holds the working column; l the unit lower factor, d the pivots.
    let mut l = vec![0.0; m * m];
    let mut d = vec![0.0; m];
    let mut c = vec![0.0; m];
    for j in 0..m {
        for i in j..m {
            let mut v = h[i * m + j];
            for k in 0..j {
                v -= d[k] * l[i * m + k] * l[j * m + k];
            }
            c[i] = v;
        }
        let theta = (j + 1..m).fold(0.0_f64, |x, i| x.max(c[i].abs()));
        let dj = c[j].abs().max(theta * theta / beta2).max(least);
        if dj != c[j] {
            SHIFTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        if !dj.is_finite() || dj <= PIVOT_FLOOR {
            return None;
        }
        if std::env::var("STAND_PIV").is_ok() && (c[j] < least || dj > 10.0 * c[j].abs()) {
            PIVLOG.with(|p| p.borrow_mut().push((j, c[j], dj, h[j * m + j])));
        }
        d[j] = dj;
        l[j * m + j] = 1.0;
        for i in j + 1..m {
            l[i * m + j] = c[i] / dj;
        }
    }
    let mut y = vec![0.0; m];
    for i in 0..m {
        let mut v = g[i];
        for k in 0..i {
            v -= l[i * m + k] * y[k];
        }
        y[i] = v;
    }
    for i in 0..m {
        y[i] /= d[i];
    }
    let mut x = vec![0.0; m];
    for i in (0..m).rev() {
        let mut v = y[i];
        for k in i + 1..m {
            v -= l[k * m + i] * x[k];
        }
        x[i] = v;
    }
    if std::env::var("STAND_PIV").is_ok() {
        let big = x.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
        let arg = x.iter().enumerate().fold((0, 0.0_f64), |(bi, bv), (i, v)| if v.abs() > bv { (i, v.abs()) } else { (bi, bv) }).0;
        PIVLOG.with(|p| {
            let p = std::mem::take(&mut *p.borrow_mut());
            if big > 1.0 {
                eprintln!("PIV |x| {big:.2e} at {arg} least {least:.2e} beta2 {beta2:.2e} fixed {:?}", p.iter().take(8).map(|(j, c, d, hd)| format!("{j}:{c:.2e}->{d:.2e} (h {hd:.2e})")).collect::<Vec<_>>());
            }
        });
    }
    Some(x)
}

pub(crate) fn gn_keep(what: &str) -> bool {
    match std::env::var("STAND_GN") { Ok(v) => !(v == "all" || v == what), Err(_) => true }
}

thread_local! { static PIVLOG: std::cell::RefCell<Vec<(usize, f64, f64, f64)>> = const { std::cell::RefCell::new(Vec::new()) }; }

/// Solve `h x = g` for a symmetric positive-definite `h` (`m` × `m`), or
/// `None` when it isn't.
fn cholesky_solve(h: &[f64], g: &[f64], m: usize, least: f64) -> Option<Vec<f64>> {
    let mut l = vec![0.0; m * m];
    for i in 0..m {
        for j in 0..=i {
            let mut s = h[i * m + j];
            for k in 0..j {
                s -= l[i * m + k] * l[j * m + k];
            }
            if i == j {
                if least > 0.0 && s < least {
                    SHIFTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    s = s.abs().max(least);
                }
                if s <= PIVOT_FLOOR || !s.is_finite() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cables::{ends, obstacles, Which};
    use crate::pose::State;

    /// The gradient is the energy's: each entry against a central
    /// difference, at a bent cable touching the stand.
    #[test]
    fn the_gradient_is_the_energys() {
        let s = State::SIX_DOWN;
        let e = ends(&s);
        let o = obstacles(&s);
        let w = Which::Controller;
        let (a, b) = w.ends(&e);
        let mut rope = Rope::new(w.make(), a);
        for (k, t) in rope.th.iter_mut().enumerate() {
            *t = 0.05 * crate::geom::sin(k as f64 * 0.7);
        }
        let mut th = rope.th.clone();
        rope.project(&mut th);
        let sh = rope.lay(a, &th);
        let near = rope.bodies(&sh, &o);
        let ev = rope.evaluate(&th, &sh, b, &near, true);
        let h = 1e-6;
        let mut worst = 0.0_f64;
        for k in 0..th.len() {
            let mut tp = th.clone();
            tp[k] += h;
            let mut tm = th.clone();
            tm[k] -= h;
            let (sp, sm) = (rope.lay(a, &tp), rope.lay(a, &tm));
            let ep = rope.evaluate(&tp, &sp, b, &near, false).e;
            let em = rope.evaluate(&tm, &sm, b, &near, false).e;
            let num = (ep - em) / (2.0 * h);
            let floor = 100.0 * ev.e.abs() * f64::EPSILON / h;
            worst = worst.max((num - ev.g[k]).abs() / (1e-5 * num.abs() + floor));
        }
        assert!(worst <= 1.0, "worst gradient error over its allowance {worst}");
    }

    /// Every term's curvature but contact's is exact (springs, gravity,
    /// the far plug and its twist, friction): each column against a
    /// central difference of the gradient, for a flat and a round cable.
    #[test]
    fn the_curvature_is_exact_but_contacts() {
        let s = State::SIX_DOWN;
        for w in [Which::Tilt, Which::Microphone] {
            let (a, b) = w.ends(&ends(&s));
            let mut rope = Rope::new(w.make(), a);
            for (k, t) in rope.th.iter_mut().enumerate() {
                *t = 0.03 * crate::geom::cos(k as f64 * 1.3);
            }
            let sh = rope.lay(a, &rope.th);
            rope.held = vec![(10, [sh.p[10][0] + 0.004, sh.p[10][1]]), (20, [sh.p[20][0] + 0.3, sh.p[20][1] - 0.2])];
            let m = rope.th.len();
            let eval = |th: &[f64]| rope.evaluate(th, &rope.lay(a, th), b, &[], true);
            let ev = eval(&rope.th);
            let h = 1e-6;
            let mut worst = (0.0_f64, 0, 0);
            for k in 0..m {
                let mut tp = rope.th.clone();
                tp[k] += h;
                let mut tm = rope.th.clone();
                tm[k] -= h;
                let (gp, gm) = (eval(&tp).g, eval(&tm).g);
                let scale = gp.iter().chain(&gm).fold(0.0_f64, |x, v| x.max(v.abs()));
                for i in 0..m {
                    let num = (gp[i] - gm[i]) / (2.0 * h);
                    let err = (num - ev.h[i * m + k]).abs() / (1e-5 * num.abs() + 100.0 * scale * f64::EPSILON / h);
                    if err > worst.0 {
                        worst = (err, i, k);
                    }
                }
            }
            assert!(worst.0 <= 1.0, "{w:?}: worst curvature error over its allowance {worst:?}");
        }
    }

    /// Gravity's curvature is exact: each column against a central
    /// difference of the gradient.
    #[test]
    fn gravitys_curvature_is_exact() {
        let s = State::SIX_DOWN;
        let (a, _) = Which::Tilt.ends(&ends(&s));
        let mut rope = Rope::new(Which::Tilt.make(), a);
        for (k, t) in rope.th.iter_mut().enumerate() {
            *t = 0.04 * crate::geom::cos(k as f64 * 1.3);
        }
        let m = rope.th.len();
        let grav = |th: &[f64]| {
            let sh = rope.lay(a, th);
            let mut ev = Eval {
                e: 0.0,
                g: vec![0.0; m],
                h: vec![0.0; m * m],
                rows: Vec::new(),
            };
            rope.gravity(&sh, &mut ev);
            ev
        };
        let ev = grav(&rope.th);
        let h = 1e-6;
        let mut worst = 0.0_f64;
        for k in 0..m {
            let mut tp = rope.th.clone();
            tp[k] += h;
            let mut tm = rope.th.clone();
            tm[k] -= h;
            let (gp, gm) = (grav(&tp).g, grav(&tm).g);
            for i in 0..m {
                let num = (gp[i] - gm[i]) / (2.0 * h);
                worst = worst.max((num - ev.h[i * m + k]).abs() / (1.0 + num.abs()));
            }
        }
        assert!(worst < 1e-5, "worst relative curvature error {worst}");
    }
}


#[cfg(test)]
mod joint_tests {
    use super::*;
    use crate::cables::Which;

    /// The cables as the frozen page lays them at 6 down, then 60
    /// iterations of the rest solve: touching the stand, the desk and each
    /// other.
    fn laid() -> Ropes {
        let s = State::SIX_DOWN;
        let e = ends(&s);
        let mut r = Ropes(
            (Which::ALL.iter())
                .map(|&w| (w, Rope::new(w.make(), w.ends(&e).0)))
                .collect(),
        );
        crate::frozen::lay(&mut r, &s);
        rest(&mut r, &s, 60, false);
        r
    }

    fn joint_angles(ropes: &Ropes) -> Vec<f64> {
        ropes.0.iter().flat_map(|(_, r)| r.th.iter().copied()).collect()
    }

    /// A central difference's rounding floor for an energy of size `e`:
    /// a hundred times the last bit of `e`, over the step.
    fn floor(e: f64, h: f64) -> f64 {
        100.0 * e.abs() * f64::EPSILON / h
    }

    /// The joint gradient is the joint energy's, cross-cable entries
    /// included: each entry against a central difference (Norm 200 on
    /// #3144, 7638130550).
    #[test]
    fn the_joint_gradient_is_the_energys() {
        let mut ropes = laid();
        for (_, r) in &mut ropes.0 {
            r.hold();
        }
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(&ropes, &s, &o);
        let th = joint_angles(&ropes);
        let ev = j.evaluate(&th, &j.lay(&th), true);
        assert!(ev.rows.iter().any(|r| r.d > 0.0), "the test needs contacts");
        // Contact makes the energy stiff: a step this small keeps the
        // difference's own error below the slope's.
        let h = 1e-8;
        let mut worst = (0.0_f64, 0, 0.0, 0.0);
        for k in 0..th.len() {
            let mut tp = th.clone();
            tp[k] += h;
            let mut tm = th.clone();
            tm[k] -= h;
            let ep = j.evaluate(&tp, &j.lay(&tp), false).e;
            let em = j.evaluate(&tm, &j.lay(&tm), false).e;
            let num = (ep - em) / (2.0 * h);
            // Within 1e-5 of itself, past the difference's rounding.
            let err = (num - ev.g[k]).abs() / (1e-5 * num.abs() + floor(ev.e, h));
            if err > worst.0 {
                worst = (err, k, num, ev.g[k]);
            }
        }
        assert!(worst.0 <= 1.0, "worst gradient error over its allowance {worst:?}");
    }

    /// The joint curvature, cross-cable blocks included, is the energy's:
    /// each column of the step matrix with the touching rows' w·J Jᵀ added
    /// against a central difference of the gradient (Norm 200 on #3144,
    /// 7638130550). The difference step is 1e-6 rad: the plug's stiff
    /// terms make gradient entries sums of parts near 1e9, whose rounding
    /// over a 1e-8 step swamps the smaller cross entries (the difference
    /// matrix itself was then unsymmetric by 0.2%).
    #[test]
    fn the_joint_curvature_is_exact() {
        let mut ropes = laid();
        for (_, r) in &mut ropes.0 {
            r.hold();
        }
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(&ropes, &s, &o);
        let th = joint_angles(&ropes);
        let m = th.len();
        let ev = j.evaluate(&th, &j.lay(&th), true);
        let mut hh = ev.h.clone();
        for r in ev.rows.iter().filter(|r| r.d > 0.0) {
            for &(a, va) in &r.jac {
                for &(b, vb) in &r.jac {
                    hh[a * m + b] += r.w * va * vb;
                }
            }
        }
        let h = 1e-6;
        let mut worst = (0.0_f64, 0, 0, 0.0, 0.0);
        for k in 0..m {
            let mut tp = th.clone();
            tp[k] += h;
            let mut tm = th.clone();
            tm[k] -= h;
            let gp = j.evaluate(&tp, &j.lay(&tp), true).g;
            let gm = j.evaluate(&tm, &j.lay(&tm), true).g;
            let scale = gp.iter().fold(0.0_f64, |x, v| x.max(v.abs()));
            for i in 0..m {
                let num = (gp[i] - gm[i]) / (2.0 * h);
                let err = (num - hh[i * m + k]).abs() / (1e-4 * num.abs() + 100.0 * scale * f64::EPSILON / h);
                if err > worst.0 {
                    worst = (err, i, k, num, hh[i * m + k]);
                }
            }
        }
        assert!(worst.0 <= 1.0, "worst curvature error over its allowance {worst:?}");
    }

    /// Each contact point's depth slope, over both cables' angles for a
    /// point between two cables, against a central difference of that
    /// depth: so the step matrix is exactly the sum of w·J Jᵀ.
    #[test]
    fn each_contact_slope_is_its_depths() {
        let ropes = laid();
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(&ropes, &s, &o);
        let th = joint_angles(&ropes);
        let ev = j.evaluate(&th, &j.lay(&th), true);
        let crossing = ev.rows.iter().filter(|r| {
            let lo = r.jac.iter().map(|x| x.0).min().unwrap_or(0);
            let hi = r.jac.iter().map(|x| x.0).max().unwrap_or(0);
            (0..j.at.len()).filter(|&i| {
                let (a, b) = (j.at[i], j.at[i] + j.ropes[i].th.len());
                (lo..=hi).any(|x| x >= a && x < b)
            }).count() > 1
        });
        assert!(crossing.count() > 0, "the test needs a point between two cables");
        let h = 1e-8;
        // The rounding of a depth among coordinates of a few hundred mm.
        let floor = 100.0 * 300.0 * f64::EPSILON / h;
        let mut worst = (0.0_f64, 0, 0);
        let mut checked = 0;
        for k in 0..th.len() {
            let mut tp = th.clone();
            tp[k] += h;
            let mut tm = th.clone();
            tm[k] -= h;
            let (rp, rm) = (j.evaluate(&tp, &j.lay(&tp), true).rows, j.evaluate(&tm, &j.lay(&tm), true).rows);
            if rp.len() != ev.rows.len() || rm.len() != ev.rows.len() {
                continue;
            }
            checked += 1;
            for (n, row) in ev.rows.iter().enumerate() {
                let num = (rp[n].d - rm[n].d) / (2.0 * h);
                let mine = row.jac.iter().filter(|x| x.0 == k).map(|x| x.1).sum::<f64>();
                let err = (num - mine).abs() / (1e-5 * num.abs() + floor);
                if err > worst.0 {
                    worst = (err, k, n);
                }
            }
        }
        assert!(checked > th.len() * 9 / 10, "only {checked} angles kept the same rows");
        assert!(worst.0 <= 1.0, "worst slope error over its allowance {worst:?}");
    }

    /// The pair term is the same with the two cables swapped, and the
    /// joint energy is the same bits each time (one fixed order).
    #[test]
    fn the_pair_term_is_symmetric_and_fixed() {
        let ropes = laid();
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(&ropes, &s, &o);
        let th = joint_angles(&ropes);
        let (shapes, _) = j.lay(&th);
        let side = |i: usize| Side { rope: j.ropes[i], s: &shapes[i], at: j.at[i] };
        let mut touching = 0;
        for i in 0..3 {
            for k in i + 1..3 {
                let ab = crate::pair::pair_energy(side(i), side(k));
                let ba = crate::pair::pair_energy(side(k), side(i));
                assert!((ab - ba).abs() <= 1e-12 * ab.abs().max(f64::MIN_POSITIVE), "pair {i}-{k}: {ab} vs {ba}");
                if ab > 0.0 {
                    touching += 1;
                }
            }
        }
        assert!(touching > 0, "the test needs two cables touching");
        let (a, b) = (j.evaluate(&th, &j.lay(&th), true), j.evaluate(&th, &j.lay(&th), true));
        assert_eq!(a.e.to_bits(), b.e.to_bits());
        assert!(a.g.iter().zip(&b.g).all(|(x, y)| x.to_bits() == y.to_bits()));
    }

    /// Friction's curvature is exact: each column against a central
    /// difference of its gradient, with three of the microphone cable's
    /// points held.
    #[test]
    fn frictions_curvature_is_exact() {
        let mut ropes = laid();
        let s = State::SIX_DOWN;
        let e = ends(&s);
        let w = Which::Microphone;
        let rope = &mut ropes.0[w as usize].1;
        // Points held where they are, within the rounding of where they
        // are, and past it.
        let p = rope.shape.p.clone();
        rope.held = vec![
            (10, [p[10][0], p[10][1]]),
            (20, [p[20][0] + 0.004, p[20][1] - 0.003]),
            (30, [p[30][0] + 0.2, p[30][1] - 0.1]),
        ];
        let (a, _) = w.ends(&e);
        let m = rope.th.len();
        let fric = |th: &[f64]| {
            let sh = rope.lay(a, th);
            let mut ev = Eval { e: 0.0, g: vec![0.0; m], h: vec![0.0; m * m], rows: Vec::new() };
            let mut motion = vec![[0.0; 3]; m];
            rope.friction_terms(&sh, true, &mut ev, &mut motion);
            ev
        };
        let ev = fric(&rope.th);
        let h = 1e-7;
        let mut worst = 0.0_f64;
        for k in 0..m {
            let mut tp = rope.th.clone();
            tp[k] += h;
            let mut tm = rope.th.clone();
            tm[k] -= h;
            let (gp, gm) = (fric(&tp).g, fric(&tm).g);
            for i in 0..m {
                let num = (gp[i] - gm[i]) / (2.0 * h);
                worst = worst.max((num - ev.h[i * m + k]).abs() / (1.0 + num.abs()));
            }
        }
        assert!(worst < 1e-4, "worst relative curvature error {worst}");
    }
}
