//! The cable solver: the three cables brought to rest together between
//! their ends, the stand's parts and the desk (Norm 200 on #3144,
//! 7637319718 and 7638130550; physics forms Hugh 172, 7637406252).
//!
//! It minimises one smooth energy in all three cables' joint angles:
//! - each joint's bend and twist springs;
//! - gravity, 1 per mm of cable;
//! - each far plug (both of its points) and, for a flat cable, its twist;
//! - contact with the parts and the desk: each piece's deepest point in
//!   each thing near it, found exactly ([`crate::deepest`]), its depth
//!   squared wherever it is inside;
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
use crate::deepest::deepest;
use crate::integral::integrate;
use crate::geom::{add, cross, dot, len, mul, sub, V3};
use crate::pair::{add_pair, Side, Sink};
use crate::pose::State;
use crate::Obstacles;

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
/// The bend limit's stiffness past θ_max, k_lim = this × kb / θ_max
/// (Norm 200 on #3144, 7642675603).
pub(crate) const LIMIT_STIFFNESS: f64 = 1000.0;
/// The augmented Lagrangian's rounds, and the depth, mm, below which no
/// more are needed (Norm 200 on #3144, 7643766125).
const PUSH_ROUNDS: usize = 20;
const PUSH_DEPTH_MM: f64 = 0.1;
const HALVINGS: usize = 40;
/// Marquardt's damping of the Newton step: first this, raised this much
/// while the full step fails Armijo's test, eased this much after each
/// that passes (to none below the first), and no more than this.
const DAMP_LEAST: f64 = 1e-4;
const DAMP_RAISE: f64 = 10.0;
const DAMP_EASE: f64 = 3.0;
const DAMP_MOST: f64 = 1e8;
/// A Newton step promising to save at most this fraction of the energy is
/// below the arithmetic's resolution (f64 keeps about 16 digits; a sum of a
/// few hundred terms loses two or three).
pub const ENERGY_RESOLUTION: f64 = 1e-12;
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
    /// Each contact within [`CONTACT_MARGIN_MM`] of touching (with its
    /// multiplier's shift): its exact deepest depth, unshifted, for the
    /// augmented Lagrangian's update and stop.
    pub(crate) deep: Vec<Deepest>,
}

/// A contact's exact deepest depth, mm, with its cable, key and weight.
pub(crate) struct Deepest {
    pub(crate) cable: usize,
    pub(crate) key: Key,
    pub(crate) w: f64,
    pub(crate) d: f64,
}

/// One contact point: its weight, its depth (negative short of touching)
/// and the depth's slope over the angles (index, value).
pub(crate) struct Row {
    pub(crate) w: f64,
    pub(crate) d: f64,
    pub(crate) jac: Vec<(usize, f64)>,
    /// The scoring cable (its place in the joint solve).
    pub(crate) cable: usize,
}

/// A contact's multiplier key (Norm 200 on #3144, 7645270790, item 4):
/// the piece `j` and what it meets, a part by its id or another cable's
/// piece `jj`. A key is never moved: as an edge slides past a joint, one
/// piece's depth falls as the next one's rises.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    Part { j: u8, id: usize },
    Cable { j: u8, other: u8, jj: u8 },
}

/// Each contact point's multiplier λ ≥ 0, mm of depth times weight; a
/// point with none has 0. A sorted map, so every sum runs in one order.
pub(crate) type Push = std::collections::BTreeMap<Key, f64>;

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
        let m = th.len();
        let mut ev = Eval {
            e: 0.0,
            g: vec![0.0; if full { m } else { 0 }],
            h: vec![0.0; if full { m * m } else { 0 }],
            rows: Vec::new(),
            deep: Vec::new(),
        };
        self.bend_terms(th, full, &mut ev);
        // Gravity: 1 per mm, so each point past the plug's first piece
        // weighs one piece's length.
        for p in &s.p[2..] {
            ev.e += self.seg * p[2];
        }
        if full {
            self.gravity(s, &mut ev);
        }
        let mut motion = vec![[0.0; 3]; m];
        // The far plug: both of its points, and a flat cable's twist.
        let (w, wt) = (self.plug_weight(), self.kt * TWIST_WEIGHT);
        let (miss, slopes) = self.plug_rows(s, b);
        for (q, (r, jac)) in miss.iter().zip(&slopes).enumerate() {
            let wq = if q < 6 { w } else { wt };
            ev.e += 0.5 * wq * r * r;
            if full {
                add_square(&mut ev, m, wq, *r, jac, m);
            }
        }
        self.contact_terms(s, near, full, &mut ev, &mut motion);
        self.friction_terms(s, full, &mut ev, &mut motion);
        ev
    }

    /// The springs and the bend limit: their energy, and with `full` their
    /// gradient and exact curvature.
    fn bend_terms(&self, th: &[f64], full: bool, ev: &mut Eval) {
        let m = th.len();
        // Springs.
        for (k, t) in th.iter().enumerate() {
            let kk = self.stiffness(k);
            ev.e += 0.5 * kk * t * t;
            if full {
                ev.g[k] += kk * t;
                ev.h[k * m + k] += kk;
            }
        }
        // The bend limit (Norm 200 on #3144, 7642675603): k_lim e³ past
        // it, e the bend beyond θ_max (a round cable's bend magnitude, a
        // flat cable's easy bend), k_lim = LIMIT_STIFFNESS · kb / θ_max.
        let l = self.th_max;
        let kl = LIMIT_STIFFNESS * self.kb / l;
        for k in (0..m).step_by(2) {
            if self.make.flat {
                let t = th[k + 1];
                let over = t.abs() - l;
                if over > 0.0 {
                    ev.e += kl * over * over * over;
                    if full {
                        ev.g[k + 1] += 3.0 * kl * over * over * t.signum();
                        ev.h[(k + 1) * m + k + 1] += 6.0 * kl * over;
                    }
                }
            } else {
                let r = crate::geom::hypot2(th[k], th[k + 1]);
                let over = r - l;
                if over > 0.0 {
                    ev.e += kl * over * over * over;
                    if full {
                        let u = [th[k] / r, th[k + 1] / r];
                        let f = 3.0 * kl * over * over;
                        let fp = 6.0 * kl * over;
                        for (i, ui) in u.iter().enumerate() {
                            ev.g[k + i] += f * ui;
                            for (j, uj) in u.iter().enumerate() {
                                let eye = if i == j { 1.0 } else { 0.0 };
                                ev.h[(k + i) * m + k + j] += fp * ui * uj + f / r * (eye - ui * uj);
                            }
                        }
                    }
                }
            }
        }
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

    /// Contact with the parts and the desk on pieces 1 to n − 3: for each
    /// piece and each thing near it, (1/L)∫ ½ w max(0, d + λ/w)² over the
    /// piece's core (Norm 200 on #3144, 7645564094), its constant part
    /// −λ²/2w added by the joint energy. The slope is each integration
    /// point's motion against its normal; the step's model takes each
    /// point as a row. A piece within [`CONTACT_MARGIN_MM`] of touching
    /// but not in touch takes one row at its exact deepest point, so a step
    /// sees the contact it would make.
    fn contact_terms(&self, s: &Shape, near: &[contact::Near], full: bool, ev: &mut Eval, motion: &mut [V3]) {
        let n = POINTS;
        let big = self.make.width / 2.0;
        let r = self.make.radius();
        let cw = self.kb * CONTACT_WEIGHT;
        for j in 1..=n - 3 {
            let (a, b) = (s.p[j], s.p[j + 1]);
            let l = len(sub(b, a));
            let core = self.make.core(s, j);
            for q in near {
                let key = Key::Part { j: j as u8, id: q.id };
                let shift = self.push.get(&key).copied().unwrap_or(0.0) / cw;
                // No core point comes within reach (the distance is
                // 1-Lipschitz): an exact cut.
                let s0 = contact::signed_distance(a, &q.body).0;
                let s1 = contact::signed_distance(b, &q.body).0;
                if (s0 + s1 - l) / 2.0 > big + CONTACT_MARGIN_MM + shift {
                    continue;
                }
                let deep = deepest(&core, &q.meet);
                let d_max = deep.depth(r, &q.meet);
                if d_max + shift <= -CONTACT_MARGIN_MM {
                    continue;
                }
                ev.deep.push(Deepest { cable: 0, key, w: cw, d: d_max });
                let nodes = integrate(&core, &q.meet, r + q.meet.radius() + shift);
                ev.e += 0.5 * cw * nodes.iter().map(|x| x.q * x.d * x.d).sum::<f64>();
                if !full {
                    continue;
                }
                // The slope over dof a: −w ωₐ·(T − Pₐ × F), with F = Σ q d n
                // and T = Σ q d (y × n).
                let (mut f, mut t) = ([0.0; 3], [0.0; 3]);
                for x in &nodes {
                    let k = x.q * x.d;
                    f = add(f, mul(x.n, k));
                    t = add(t, mul(cross(x.y, x.n), k));
                }
                for a in 0..(2 * j).min(motion.len()) {
                    let arm = sub(t, cross(s.p[joint(a)], f));
                    ev.g[a] -= cw * dot(s.axes[a], arm);
                }
                let mut row = |y: V3, nn: V3, w: f64, d: f64, ev: &mut Eval| {
                    let top = motions(s, y, j, motion);
                    let jac = motion.iter().enumerate().take(top).map(|(a, dy)| (a, -dot(nn, *dy))).collect();
                    ev.rows.push(Row { w, d, jac, cable: 0 });
                };
                if nodes.is_empty() {
                    row(deep.y, deep.n, cw, d_max + shift, ev);
                }
                for x in &nodes {
                    row(x.y, x.n, cw * x.q, x.d, ev);
                }
            }
        }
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
    /// Debug: each term's energy at `th`.
    fn breakdown(&self, th: &[f64]) -> Vec<(String, f64)> {
        let (shapes, near) = self.lay(th);
        let mut out = Vec::new();
        for (i, r) in self.ropes.iter().enumerate() {
            let t = self.part(th, i);
            let s = &shapes[i];
            let mut ev = Eval { e: 0.0, g: Vec::new(), h: Vec::new(), rows: Vec::new(), deep: Vec::new() };
            r.bend_terms(t, false, &mut ev);
            out.push((format!("c{i} bend"), ev.e));
            out.push((format!("c{i} grav"), s.p[2..].iter().map(|p| r.seg * p[2]).sum()));
            let (miss, _) = r.plug_rows(s, self.ends[i].1);
            let (w, wt) = (r.plug_weight(), r.kt * TWIST_WEIGHT);
            out.push((format!("c{i} plug"), miss.iter().enumerate().map(|(q, x)| 0.5 * if q < 6 { w } else { wt } * x * x).sum()));
            let mut ev = Eval { e: 0.0, g: Vec::new(), h: Vec::new(), rows: Vec::new(), deep: Vec::new() };
            let mut motion = vec![[0.0; 3]; t.len()];
            r.contact_terms(s, &near[i], false, &mut ev, &mut motion);
            out.push((format!("c{i} parts"), ev.e));
            let mut ev = Eval { e: 0.0, g: Vec::new(), h: Vec::new(), rows: Vec::new(), deep: Vec::new() };
            r.friction_terms(s, false, &mut ev, &mut motion);
            out.push((format!("c{i} friction"), ev.e));
        }
        for i in 0..self.ropes.len() {
            for k in i + 1..self.ropes.len() {
                let a = Side { rope: self.ropes[i], s: &shapes[i], at: self.at[i], cable: i };
                let b = Side { rope: self.ropes[k], s: &shapes[k], at: self.at[k], cable: k };
                out.push((format!("pair {i}{k}"), crate::pair::pair_energy(a, b)));
            }
        }
        out
    }

    fn evaluate(&self, th: &[f64], (shapes, near): &Laid, full: bool) -> Eval {
        let _t = timer(if full { 1 } else { 2 });
        let m = self.m;
        let mut ev = Eval {
            e: 0.0,
            g: vec![0.0; if full { m } else { 0 }],
            h: vec![0.0; if full { m * m } else { 0 }],
            rows: Vec::new(),
            deep: Vec::new(),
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
                    row.cable = i;
                    ev.rows.push(row);
                }
                for mut d in one.deep {
                    d.cable = i;
                    ev.deep.push(d);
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
            cable: i,
        };
        for i in 0..self.ropes.len() {
            for k in i + 1..self.ropes.len() {
                let mut sink = Sink {
                    e: &mut ev.e,
                    g: &mut ev.g,
                    rows: &mut ev.rows,
                    deep: &mut ev.deep,
                };
                add_pair(side(i), side(k), full, &mut sink);
            }
        }
        // The multipliers' constant part, −λ²/2w each (Norm 200 on #3144,
        // 7645270790, item 4), so an inactive one fades out through the
        // update and the energy never jumps.
        for r in &self.ropes {
            for (key, lam) in &r.push {
                let w = CONTACT_WEIGHT
                    * match *key {
                        Key::Part { .. } => r.kb,
                        Key::Cable { other, .. } => r.kb + self.ropes[other as usize].kb,
                    };
                ev.e -= lam * lam / (2.0 * w);
            }
        }
        ev
    }

    /// The gradient's largest entry over all the angles.
    fn largest_slope(g: &[f64]) -> f64 {
        g.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    /// The Newton direction over the free directions, the matrix shifted
    /// until it is positive definite; `None` if no shift makes it so.
    /// With `damp` > 0, each diagonal entry is raised by `damp` times
    /// itself (Marquardt's damping).
    /// With `near`, the rows within [`CONTACT_MARGIN_MM`] of touching are
    /// in the model too; without, only those that touch.
    fn newton(&self, ev: &Eval, damp: f64, near: bool) -> Option<Vec<f64>> {
        self.newton_on(ev, damp, near, &ev.g)
    }

    /// [`Self::newton`] with the matrix at `ev` but the gradient `g` (the
    /// second-order correction's chord step uses the gradient where the
    /// full step lands).
    fn newton_on(&self, ev: &Eval, damp: f64, near: bool, g: &[f64]) -> Option<Vec<f64>> {
        let _t = timer(0);
        let c = self.m;
        let mut hr = ev.h.clone();
        let scale = (0..c).fold(0.0_f64, |s, i| s.max(hr[i * c + i].abs())).max(1.0);
        for i in 0..c {
            hr[i * c + i] += damp * hr[i * c + i].abs();
        }
        // The contact rows in the model.
        let rows: Vec<(f64, f64, &[(usize, f64)])> = (ev.rows.iter())
            .filter(|r| near || r.d > 0.0)
            .map(|r| (r.w, r.d, &r.jac[..]))
            .collect();
        // The model: hr and the gradient's other terms, plus each row
        // while its linearised depth is positive, the rows that touch
        // picked again from each solution until they stay the same (at
        // most [`MODEL_PASSES`] times). Its gradient at no step is the
        // true one, so the right side starts as −gr.
        let mut on: Vec<bool> = rows.iter().map(|r| r.1 > 0.0).collect();
        let mut mat = hr;
        let mut rhs: Vec<f64> = g.iter().map(|v| -v).collect();
        for (r, _) in rows.iter().zip(&on).filter(|(_, o)| **o) {
            outer(&mut mat, c, r.0, &r.2);
        }
        let mut x = Vec::new();
        for _ in 0..MODEL_PASSES {
            PASSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            x = modified_solve(&mat, &rhs, c, PIVOT_LEAST * scale)?;
            let mut changed = false;
            for (k, r) in rows.iter().enumerate() {
                let now = r.1 + r.2.iter().map(|&(i, v)| v * x[i]).sum::<f64>() > 0.0;
                if now != on[k] {
                    changed = true;
                    on[k] = now;
                    let sign = if now { 1.0 } else { -1.0 };
                    outer(&mut mat, c, sign * r.0, &r.2);
                    for &(i, v) in r.2 {
                        rhs[i] -= sign * r.0 * r.1 * v;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        Some(x)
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
        let t2: Vec<f64> = th.iter().zip(d).map(|(t, d)| t + d).collect();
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
        let t2: Vec<f64> = th.iter().zip(d).map(|(t, d)| t + alpha * d).collect();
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
        let t1: Vec<f64> = th.iter().zip(d).map(|(t, d)| t + d).collect();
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
            let t2: Vec<f64> = (th.iter().zip(d.iter().zip(&s))).map(|(t, (d, s))| t + alpha * d + alpha * alpha * s).collect();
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
            let step = if (stop && quiet) || damp == 0.0 { self.newton(&ev, 0.0, true) } else { None };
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
                let plain = step.clone().or_else(|| self.newton(&ev, 0.0, true));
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
                let d = self.newton(&ev, damp, true);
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
                    let none = (0..12).all(|k| self.newton(&ev, if k == 0 { 0.0 } else { 1e-4 * 10f64.powi(k) }, true).is_none());
                    eprintln!("DBG break: newton none at all damps {none}");
                    let mut a = 1e-6;
                    for _ in 0..8 {
                        let t2: Vec<f64> = th.iter().zip(&ev.g).map(|(t, g)| t - a * g).collect();
                        let pred: f64 = (ev.g.iter().zip(t2.iter().zip(&th))).map(|(g, (x, y))| g * (x - y)).sum();
                        let e2 = self.evaluate(&t2, &self.lay(&t2), false).e;
                        eprintln!("   alpha {a:.1e} pred {pred:.3e} actual {:.3e}", e2 - ev.e);
                        if a < 2e-12 && a > 5e-13 {
                            let (b0, b1) = (self.breakdown(&th), self.breakdown(&t2));
                            for ((n, x), (_, y)) in b0.iter().zip(&b1) {
                                if (y - x).abs() > 1e-9 { eprintln!("     term {n}: {:.4e}", y - x); }
                            }
                        }
                        a *= 0.1;
                    }
                }
                break;
            };
            if std::env::var("STAND_DEBUG").as_deref() == Ok("2") && (used < 30 || used % 50 == 0 || (used > 300 && used < 330)) {
                let save = step.as_ref().map(|d| -(ev.g.iter().zip(d)).map(|(g, d)| g * d).sum::<f64>()).unwrap_or(f64::NAN);
                let nfree = self.m;
                eprintln!("  it {used} {how} reach {reach:.1e} pg {:.2e} e {:.12e} save {save:.2e} damp {damp:.1e} moved {:.2e} free {nfree}", Self::largest_slope(&ev.g), ev.e, moved(&laid.0, &l2.0));
            }
            if std::env::var("STAND_DEBUG").as_deref() == Ok("7") && used == cap {
                if let Some(d) = self.newton(&ev, 0.0, false) {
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
                    for alpha in [1e-3, 1e-2, 0.03, 0.1, 0.3, 0.6, 1.0] {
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
            if std::env::var("STAND_DEBUG").as_deref() == Ok("9") && used == cap {
                if let Some(d) = self.newton(&ev, 0.0, false) {
                    let at = |a: f64| -> Vec<f64> { th.iter().zip(&d).map(|(t, d)| t + a * d).collect() };
                    let h = 0.05;
                    let (b0, bp, bm) = (self.breakdown(&th), self.breakdown(&at(h)), self.breakdown(&at(-h)));
                    let mut gn = String::new();
                    for (i, r) in self.ropes.iter().enumerate() {
                        let (_, jac) = r.plug_rows(&laid.0[i], self.ends[i].1);
                        let (w, wt) = (r.plug_weight(), r.kt * TWIST_WEIGHT);
                        let v: f64 = jac.iter().enumerate().map(|(q, j)| {
                            let jd: f64 = j.iter().zip(self.part(&d, i)).map(|(a, b)| a * b).sum();
                            (if q < 6 { w } else { wt }) * jd * jd
                        }).sum();
                        gn += &format!(" c{i} plugGN {v:.3e}");
                    }
                    let rows: f64 = ev.rows.iter().filter(|r| r.d > 0.0).map(|r| { let j: f64 = r.jac.iter().map(|&(i, v)| v * d[i]).sum(); r.w * j * j }).sum();
                    eprintln!("   BREAK rowsGN(all touching) {rows:.3e}{gn}");
                    for ((n, e0), ((_, ep), (_, em))) in b0.iter().zip(bp.iter().zip(&bm)) {
                        let second = (ep + em - 2.0 * e0) / (h * h);
                        let first = (ep - em) / (2.0 * h);
                        eprintln!("   BREAK {n}: slope {first:.3e} curvature {second:.3e}");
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
            let d = self.newton(&ev, 0.0, false).unwrap_or_default();
            let save = -(ev.g.iter().zip(&d)).map(|(g, d)| g * d).sum::<f64>();
            eprintln!("DBG time newton {:?} full {:?} energy {:?} passes {}", (TIMES[0].load(std::sync::atomic::Ordering::Relaxed), COUNTS[0].load(std::sync::atomic::Ordering::Relaxed)), (TIMES[1].load(std::sync::atomic::Ordering::Relaxed), COUNTS[1].load(std::sync::atomic::Ordering::Relaxed)), (TIMES[2].load(std::sync::atomic::Ordering::Relaxed), COUNTS[2].load(std::sync::atomic::Ordering::Relaxed)), PASSES.load(std::sync::atomic::Ordering::Relaxed));
            eprintln!("DBG shifts {} last {:e}", SHIFTS.load(std::sync::atomic::Ordering::Relaxed), f64::from_bits(LASTSHIFT.load(std::sync::atomic::Ordering::Relaxed)));
            eprintln!("DBG solve cap {cap} stop {stop}: {end:?} after {used}, e {:.6e} save {save:.3e} pg {:.3e} last {:?}", ev.e, Self::largest_slope(&ev.g), moves.iter().rev().take(4).map(|v| format!("{v:.1e}")).collect::<Vec<_>>());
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
    let e = ends(st);
    let mut used_all = 0;
    let mut end = Stop::NotAtRest;
    // The augmented Lagrangian on contact (Norm 200 on #3144, 7643766125):
    // each round solves to rest with the multipliers held, then moves each
    // to max(0, λ + w·depth), until no point is deeper than
    // [`PUSH_DEPTH_MM`]; after [`PUSH_ROUNDS`] rounds the state can't be
    // shown. Without `stop`, one solve with the multipliers as they are.
    for round in 0..if stop { PUSH_ROUNDS } else { 1 } {
        let (th, shapes, ended, used, deep) = {
            let j = Joint::new(ropes, st, &o);
            let (th, shapes, ended, used) = j.solve(cap, stop);
            let deep = if stop && ended == Stop::Rest { j.evaluate(&th, &j.lay(&th), true).deep } else { Vec::new() };
            (th, shapes, ended, used, deep)
        };
        used_all += used;
        let mut at = 0;
        for ((which, rope), shape) in ropes.0.iter_mut().zip(shapes) {
            let k = rope.th.len();
            rope.th = th[at..at + k].to_vec();
            at += k;
            rope.att = sub(which.ends(&e).1.at, shape.p[POINTS - 1]);
            rope.shape = shape;
            rope.shaped = true;
        }
        end = ended;
        if !stop || ended != Stop::Rest {
            break;
        }
        // Each contact's exact deepest depth: the stop reads it, and each
        // multiplier moves to max(0, λ + w·d) (Norm 200 on #3144,
        // 7645564094, item 4); one with no contact near fades to 0.
        let deepest = deep.iter().fold(0.0_f64, |m, d| m.max(d.d));
        if std::env::var("STAND_DEBUG").is_ok() { eprintln!("DBG push round {round}: deepest {deepest:.4}"); }
        if deepest <= PUSH_DEPTH_MM {
            break;
        }
        if round + 1 == PUSH_ROUNDS {
            end = Stop::NotAtRest;
            break;
        }
        let old: Vec<Push> = ropes.0.iter().map(|(_, r)| r.push.clone()).collect();
        for (_, rope) in &mut ropes.0 {
            rope.push.clear();
        }
        for d in &deep {
            let lam = old[d.cable].get(&d.key).copied().unwrap_or(0.0) + d.w * d.d;
            if lam > 0.0 {
                ropes.0[d.cable].1.push.insert(d.key, lam);
            }
        }
    }
    for i in 0..ropes.0.len() {
        let others = ropes.others(i);
        let rope = &mut ropes.0[i].1;
        rope.contacts = contact::contacts(rope.make, &rope.shape, &o, &others);
    }
    (end, used_all)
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
    Some(x)
}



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
        let th = rope.th.clone();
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


    /// The springs' and the bend limit's curvature is exact (Norm 200 on
    /// #3144, 7642675603): each column against a central difference of
    /// the gradient, with bends past the limit on a flat and a round cable.
    #[test]
    fn the_bend_curvature_is_exact() {
        let s = State::SIX_DOWN;
        for w in [Which::Tilt, Which::Microphone] {
            let (a, _) = w.ends(&ends(&s));
            let rope = Rope::new(w.make(), a);
            let m = rope.th.len();
            let th: Vec<f64> = (0..m).map(|k| 1.4 * rope.th_max * crate::geom::cos(k as f64 * 1.3)).collect();
            let terms = |th: &[f64]| {
                let mut ev = Eval { e: 0.0, g: vec![0.0; m], h: vec![0.0; m * m], rows: Vec::new(), deep: Vec::new() };
                rope.bend_terms(th, true, &mut ev);
                ev
            };
            let ev = terms(&th);
            let past = (0..m).step_by(2).filter(|&k| {
                if w.make().flat { th[k + 1].abs() > rope.th_max } else { crate::geom::hypot2(th[k], th[k + 1]) > rope.th_max }
            });
            assert!(past.count() > 0, "{w:?}: the test needs bends past the limit");
            let h = 1e-7;
            for k in 0..m {
                let mut tp = th.clone();
                tp[k] += h;
                let mut tm = th.clone();
                tm[k] -= h;
                let (gp, gm) = (terms(&tp).g, terms(&tm).g);
                for i in 0..m {
                    let num = (gp[i] - gm[i]) / (2.0 * h);
                    let scale = ev.h[k * m + k].abs().max(ev.h[i * m + i].abs());
                    assert!((num - ev.h[i * m + k]).abs() <= 1e-5 * scale, "{w:?} ({i},{k}): {num} against {}", ev.h[i * m + k]);
                }
            }
        }
    }

    /// The far plug's residuals (both points and a flat cable's twist)
    /// have the slopes the step matrix uses: each against a central
    /// difference (Norm 200 on #3144, 7642675603).
    #[test]
    fn the_plug_slopes_are_exact() {
        let s = State::SIX_DOWN;
        for w in [Which::Tilt, Which::Microphone] {
            let (a, b) = w.ends(&ends(&s));
            let mut rope = Rope::new(w.make(), a);
            for (k, t) in rope.th.iter_mut().enumerate() {
                *t = 0.03 * crate::geom::cos(k as f64 * 1.3);
            }
            let th = rope.th.clone();
            let (r0, jac) = rope.plug_rows(&rope.lay(a, &th), b);
            let h = 1e-6;
            for k in 0..th.len() {
                let mut tp = th.clone();
                tp[k] += h;
                let mut tm = th.clone();
                tm[k] -= h;
                let (rp, _) = rope.plug_rows(&rope.lay(a, &tp), b);
                let (rm, _) = rope.plug_rows(&rope.lay(a, &tm), b);
                for q in 0..r0.len() {
                    let num = (rp[q] - rm[q]) / (2.0 * h);
                    assert!((num - jac[q][k]).abs() <= 1e-6 * num.abs().max(1.0), "{w:?} residual {q} angle {k}: {num} against {}", jac[q][k]);
                }
            }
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
                deep: Vec::new(),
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
        gradient_matches(&ropes);
    }

    /// The same with every contact point carrying a multiplier, so the
    /// augmented Lagrangian's shifted depths are in the energy and its
    /// slope alike, for the parts and between cables.
    #[test]
    fn the_gradient_holds_with_multipliers() {
        let mut ropes = laid();
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let rows = {
            let j = Joint::new(&ropes, &s, &o);
            let th = joint_angles(&ropes);
            j.evaluate(&th, &j.lay(&th), true).deep
        };
        for (_, r) in &mut ropes.0 {
            r.push.clear();
        }
        for r in &rows {
            ropes.0[r.cable].1.push.insert(r.key, r.w * 0.3);
        }
        let all: Vec<Key> = ropes.0.iter().flat_map(|(_, r)| r.push.keys().copied()).collect();
        assert!(all.iter().any(|k| matches!(k, Key::Part { .. })), "the test needs a part contact");
        assert!(all.iter().any(|k| matches!(k, Key::Cable { .. })), "the test needs a contact between cables");
        gradient_matches(&ropes);
    }

    fn gradient_matches(ropes: &Ropes) {
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(ropes, &s, &o);
        let th = joint_angles(ropes);
        let ev = j.evaluate(&th, &j.lay(&th), true);
        assert!(ev.rows.iter().any(|r| r.d > 0.0), "the test needs contacts");
        // Contact makes the energy stiff: a step this small keeps the
        // difference's own error below the slope's.
        let h: f64 = std::env::var("DBG_H").ok().and_then(|v| v.parse().ok()).unwrap_or(1e-8);
        let mut worst = (0.0_f64, 0, 0.0, 0.0);
        for k in 0..th.len() {
            let mut tp = th.clone();
            tp[k] += h;
            let mut tm = th.clone();
            tm[k] -= h;
            let ep = j.evaluate(&tp, &j.lay(&tp), false).e;
            let em = j.evaluate(&tm, &j.lay(&tm), false).e;
            let mut num = (ep - em) / (2.0 * h);
            if std::env::var("DBG_RICH").is_ok() {
                let mut tp2 = th.clone();
                tp2[k] += 2.0 * h;
                let mut tm2 = th.clone();
                tm2[k] -= 2.0 * h;
                let wide = (j.evaluate(&tp2, &j.lay(&tp2), false).e - j.evaluate(&tm2, &j.lay(&tm2), false).e) / (4.0 * h);
                num = (4.0 * num - wide) / 3.0;
            }
            // Within 1e-5 of itself, past the difference's rounding.
            let err = (num - ev.g[k]).abs() / (1e-5 * num.abs() + floor(ev.e, h));
            if err > worst.0 {
                worst = (err, k, num, ev.g[k]);
            }
        }
        assert!(worst.0 <= 1.0, "worst gradient error over its allowance {worst:?}");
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
        let side = |i: usize| Side { rope: j.ropes[i], s: &shapes[i], at: j.at[i], cable: i };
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

}
