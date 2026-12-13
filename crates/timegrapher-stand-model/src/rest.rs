//! The cable solver: the three cables brought to rest together between
//! their ends, the stand's parts and the desk (Norm 200 on #3144,
//! 7637319718 and 7638130550; physics forms Hugh 172, 7637406252).
//!
//! It minimises one smooth energy in all three cables' joint angles:
//! - each joint's bend and twist springs (every cable twists; the round
//!   microphone cable's twist stiffness is its bend stiffness / 1.35,
//!   Hugh 172, 7651446417);
//! - gravity, 1 per mm of cable;
//! - each far plug (both of its points) and, for a flat cable, its twist.
//!   Each near plug, the microphone cable's at the cap included, holds
//!   the cable's first piece exactly, its roll too: the cable is laid
//!   from that plug's frame, which moves with its part (the cradle's,
//!   for the cap), so the twist row Hugh 172 asked for at the cap is met
//!   exactly rather than weighted;
//! - contact with the parts and the desk: each piece's deepest point in
//!   each thing near it, found exactly ([`crate::deepest`]), its depth
//!   squared wherever it is inside;
//! - contact between each pair of cables, one symmetric term counted once
//!   (see [`crate::pair`]);
//! - desk friction (see [`crate::cables::FRICTION_MU`]), and friction on
//!   the parts and between the cables (see [`crate::friction`]).
//!
//! The bend limits are bounds: a flat cable's easy bend within ±the limit,
//! a round cable's bend within a circle. Each iteration takes a projected
//! Newton step (Bertsekas): the energy's full curvature for the springs,
//! gravity and friction, its Gauss-Newton curvature for the squared terms,
//! over the angles not held at a bound; then an Armijo search along the
//! projected path. Every trial step must also keep the guard
//! ([`GUARD_MOVE_MM`], [`GUARD_PAIR_MM`]; Norm 200, 7651424960 (c)) or
//! it is shortened; a solve that can't go on within it is not at rest.
//! The solve is at rest when the Newton step on the free
//! angles promises to save at most [`ENERGY_RESOLUTION`] × max(|E|, 1),
//! would move no cable point more than [`REST_MOVE_MM`], and each of the
//! last [`REST_RUN`] accepted steps (all of them, if fewer) moved no point
//! more than that. A solve that reaches its cap is not at rest, and the
//! model can't show the state.

use crate::cables::{
    ends, obstacles, End, Rope, Ropes, Shape, FRICTION_MU, FRICTION_ROUNDING_MM, POINTS,
};
use crate::contact::{self, near_parts};
use crate::deepest::deepest;
use crate::friction::{self, grip_term, part_frame, piece_frame, Grip, Held, Seed, Thing};
use crate::geom::{add, cross, dot, len, mul, sub, V3};
use crate::integral::{integrate, material_points, model_points, square_sum};
use crate::pair::{add_pair, Side, Sink};
use crate::pose::State;
use crate::Obstacles;
use std::collections::BTreeMap;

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
/// The guard on every accepted iteration (Norm 200 on #3144,
/// 7651424960, item 3): no cable point moves more than this, mm.
pub const GUARD_MOVE_MM: f64 = 0.5;
/// How many times a trial step is scaled back to meet the move cap, and
/// how far under the cap each scaling aims.
const GUARD_SCALINGS: usize = 8;
const GUARD_SCALE_UNDER: f64 = 0.99;
/// The guard's least distance between two cables' centre lines, mm.
pub const GUARD_PAIR_MM: f64 = 1.0;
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
/// The looser stop for a path step that is neither a held state nor a
/// grid node the path keeps (Norm 200 on #3144, 7646521242, item 5): the
/// full step promises to save at most this × max(|E|, 1), and the last
/// accepted step moved no point more than [`NEAR_MOVE_MM`].
pub const NEAR_RESOLUTION: f64 = 1e-8;
pub const NEAR_MOVE_MM: f64 = 0.01;

/// How a solve ends: at rest by the full rule; by the looser rule for an
/// intermediate path step; or after exactly its iterations, whatever.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Until {
    Rest,
    Near,
    Count,
}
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
    /// The contact integrals' share of `e`: Σ w·I over every part and
    /// pair integral (Norm 200 on #3144, 7648807459).
    pub(crate) contact: f64,
    pub(crate) g: Vec<f64>,
    /// The step matrix of every term but contact.
    pub(crate) h: Vec<f64>,
    /// The exact curvature the step matrix leaves out: the plug's and the
    /// contacts' force over their points' second change, and each
    /// contact's own nodes' w q Jᵀ J (the coarse rows' place). With `h`
    /// and the rows that are not coarse, the energy's whole matrix.
    pub(crate) hx: Vec<f64>,
    /// Every contact point within [`CONTACT_MARGIN_MM`] of touching: the
    /// Newton step's model scores each as w·max(d + J·δ, 0)²/2, so a step
    /// sees the contacts it would make.
    pub(crate) rows: Vec<Row>,
    /// Each contact within [`CONTACT_MARGIN_MM`] of touching (with its
    /// multiplier's shift): its exact deepest depth, unshifted, for the
    /// augmented Lagrangian's update and stop.
    pub(crate) deep: Vec<Deepest>,
    /// Every contact point, when asked: the next step's grips
    /// ([`crate::friction`]).
    pub(crate) seeds: Option<Vec<Seed>>,
}

impl Eval {
    /// Nothing yet, over `m` angles; with `full`, room for the slope and
    /// both matrices.
    fn new(m: usize, full: bool) -> Eval {
        Eval {
            e: 0.0,
            contact: 0.0,
            g: vec![0.0; if full { m } else { 0 }],
            h: vec![0.0; if full { m * m } else { 0 }],
            hx: vec![0.0; if full { m * m } else { 0 }],
            rows: Vec::new(),
            deep: Vec::new(),
            seeds: None,
        }
    }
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
    /// One of the coarse rule's points, standing in for the nodes in the
    /// step matrix that leaves out `hx`.
    pub(crate) coarse: bool,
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

/// How point `x`, carried by the chain's frame `j` (on piece `j` or at
/// point `j` + 1), moves with each dof: dofs past the frame don't move it.
fn motions(s: &Shape, x: V3, j: usize, out: &mut [V3]) -> usize {
    let top = s.upto(j).min(out.len());
    for (a, o) in out.iter_mut().enumerate().take(top) {
        *o = cross(s.axes[a], sub(x, s.p[s.joint(a)]));
    }
    top
}

/// The contact nodes' sums the curvature needs, each node weighted by
/// c = q d (nodes not in touch left out): G = Σ c n, Ty = Σ c y × n,
/// M = Σ c n yᵀ; S0 = Σ c C, S1 = Σ c C [y]×, S2 = Σ c [y]×ᵀ C [y]×, with
/// `C` the distance's curvature at the node.
#[derive(Clone, Copy)]
pub(crate) struct Moments {
    g: V3,
    ty: V3,
    mm: [[f64; 3]; 3],
    s0: [[f64; 3]; 3],
    s1: [[f64; 3]; 3],
    s2: [[f64; 3]; 3],
}

fn moments(nodes: &[crate::integral::Node], meet: &crate::deepest::Meet) -> Moments {
    moments_of(nodes.iter().filter(|x| x.d > 0.0).map(|x| {
        let c = x.q * x.d;
        let cm = crate::deepest::curvature(x.y, meet);
        (x.y, mul(x.n, c), cm.map(|r| r.map(|v| c * v)))
    }))
}

/// The same sums for any points `y` each with an energy whose slope over
/// `y` is `g` and whose curvature over `y` is `h`: G = Σ g, Ty = Σ y × g,
/// M = Σ g yᵀ; S0 = Σ h, S1 = Σ h [y]×, S2 = Σ [y]×ᵀ h [y]×.
fn moments_of(points: impl IntoIterator<Item = (V3, V3, [[f64; 3]; 3])>) -> Moments {
    let (mut g, mut ty) = ([0.0; 3], [0.0; 3]);
    let mut mm = [[0.0; 3]; 3];
    let (mut s0, mut s1, mut s2) = ([[0.0; 3]; 3], [[0.0; 3]; 3], [[0.0; 3]; 3]);
    for (y, gy, hy) in points {
        g = add(g, gy);
        ty = add(ty, cross(y, gy));
        let yx = skew(y);
        let hyx = mat_mul(&hy, &yx);
        let yhy = mat_mul(&transpose(&yx), &hyx);
        // Index loops: every term is a matrix entry by its two indices.
        #[allow(clippy::needless_range_loop)]
        for i in 0..3 {
            for k in 0..3 {
                mm[i][k] += gy[i] * y[k];
                s0[i][k] += hy[i][k];
                s1[i][k] += hyx[i][k];
                s2[i][k] += yhy[i][k];
            }
        }
    }
    Moments {
        g,
        ty,
        mm,
        s0,
        s1,
        s2,
    }
}

/// The contact's curvature beyond its rows, added to the matrix: for the
/// energy ½ w Σ q d², w Σ q d ∂²d, with ∂²d = −n·∂²y − ∂yᵀ C ∂y (`C` the
/// distance's curvature at the node, [`crate::deepest::curvature`]), each
/// node `y` carried by piece `j`. The sums over the nodes are gathered
/// first, so the cost per pair of dofs does not grow with the nodes.
fn curvature_terms(
    s: &Shape,
    j: usize,
    w: f64,
    meet: &crate::deepest::Meet,
    nodes: &[crate::integral::Node],
    ev: &mut Eval,
) {
    let m = ev.g.len();
    let top = s.upto(j).min(m);
    apply_moments(s, top, m, 0, -w, &moments(nodes, meet), &mut ev.hx, None);
}

/// A point's place, its energy's slope and its curvature there.
type Point = (V3, V3, [[f64; 3]; 3]);

/// Σ (g·∂²y + ∂yᵀ h ∂y) over points carried by the first `top` dofs of
/// the chain `s`, from their sums `mo`, times `k`: the force part into
/// `force`, the shape part into `shape` (or `force` too), each `m` wide.
#[allow(clippy::too_many_arguments)]
fn apply_moments(
    s: &Shape,
    top: usize,
    m: usize,
    at: usize,
    k: f64,
    mo: &Moments,
    force: &mut [f64],
    mut shape: Option<&mut [f64]>,
) {
    let Moments {
        g,
        ty,
        mm,
        s0,
        s1,
        s2,
    } = *mo;
    let tr = mm[0][0] + mm[1][1] + mm[2][2];
    let alpha: Vec<V3> = (0..top)
        .map(|a| cross(s.p[s.joint(a)], s.axes[a]))
        .collect();
    let s0a: Vec<V3> = alpha.iter().map(|v| mat_vec(&s0, *v)).collect();
    let s1w: Vec<V3> = (0..top).map(|b| mat_vec(&s1, s.axes[b])).collect();
    let s1ta: Vec<V3> = alpha.iter().map(|v| mat_vec(&transpose(&s1), *v)).collect();
    let s2w: Vec<V3> = (0..top).map(|b| mat_vec(&s2, s.axes[b])).collect();
    for b in 0..top {
        let pb = s.p[s.joint(b)];
        let wb = s.axes[b];
        let lever = sub(ty, cross(pb, g));
        // (M − G p_bᵀ) w_b and tr M − G·p_b.
        let mwb = sub(mat_vec(&mm, wb), mul(g, dot(pb, wb)));
        let trb = tr - dot(g, pb);
        for (a, &al) in alpha.iter().enumerate().take(b + 1) {
            let wa = s.axes[a];
            let fv = k * (dot(cross(wa, wb), lever) + dot(wa, mwb) - dot(wa, wb) * trb);
            let sv = k * (dot(al, s0a[b]) - dot(al, s1w[b]) - dot(wa, s1ta[b]) + dot(wa, s2w[b]));
            let both = |h: &mut [f64], v: f64| {
                h[(at + a) * m + at + b] += v;
                if a != b {
                    h[(at + b) * m + at + a] += v;
                }
            };
            match shape.as_deref_mut() {
                Some(sh) => {
                    both(force, fv);
                    both(sh, sv);
                }
                None => both(force, fv + sv),
            }
        }
    }
}

/// The pair half's curvature beyond its nodes' w q Jᵀ J, added to `h`
/// (`m` wide): for ½ w Σ q d², w Σ q d ∂²d with ∂²d = −(∂rᵀ C ∂r + n·∂²r),
/// r the node `y` (carried by `a`'s first `ta` dofs) seen from `b`'s
/// piece (moved by `b`'s first `tb`): over a dof of `a`, ∂r = ωa × (y −
/// Pa); over one of `b`, ∂r = −ωc × (y − Pc); ∂²r is the chain's second
/// change for two of `a`'s, −ωc × ∂ₐy across, and ωe × (ωc × (y − Pc))
/// for two of `b`'s (c ≤ e).
#[allow(clippy::too_many_arguments)]
pub(crate) fn pair_curvature(
    h: &mut [f64],
    m: usize,
    w: f64,
    a: (&Shape, usize, usize),
    b: (&Shape, usize, usize),
    meet: &crate::deepest::Meet,
    nodes: &[crate::integral::Node],
) {
    pair_apply(h, None, m, -w, a, b, &moments(nodes, meet));
}

/// Σ (g·∂²r + ∂rᵀ h ∂r) over points `y` on `a` seen from `b`'s piece (as
/// in [`pair_curvature`]), from their sums `mo`, times `k`: the force part
/// into `force`, the shape part into `shape` (or `force` too).
pub(crate) fn pair_apply(
    force: &mut [f64],
    mut shape: Option<&mut [f64]>,
    m: usize,
    k: f64,
    a: (&Shape, usize, usize),
    b: (&Shape, usize, usize),
    mo: &Moments,
) {
    let Moments {
        g,
        ty,
        mm,
        s0,
        s1,
        s2,
    } = *mo;
    let tr = mm[0][0] + mm[1][1] + mm[2][2];
    let s1t = transpose(&s1);
    // Each dof of either cable: (sign, ω, α = P × ω, P, place).
    let dofs: Vec<(f64, V3, V3, V3, usize, bool)> = (0..a.2)
        .map(|i| {
            (
                1.0,
                a.0.axes[i],
                cross(a.0.p[a.0.joint(i)], a.0.axes[i]),
                a.0.p[a.0.joint(i)],
                a.1 + i,
                true,
            )
        })
        .chain((0..b.2).map(|i| {
            (
                -1.0,
                b.0.axes[i],
                cross(b.0.p[b.0.joint(i)], b.0.axes[i]),
                b.0.p[b.0.joint(i)],
                b.1 + i,
                false,
            )
        }))
        .collect();
    for (q, &(sq, wq, aq, pq, at_q, on_a_q)) in dofs.iter().enumerate() {
        let (s0a, s1w, s1ta, s2w) = (
            mat_vec(&s0, aq),
            mat_vec(&s1, wq),
            mat_vec(&s1t, aq),
            mat_vec(&s2, wq),
        );
        for &(sp, wp, ap, pp, at_p, on_a_p) in &dofs[..=q] {
            let sv = sp * sq * (dot(ap, s0a) - dot(ap, s1w) - dot(wp, s1ta) + dot(wp, s2w));
            // p comes first in the order (a's dofs, then b's), so p ≤ q
            // within a cable.
            let fv = match (on_a_p, on_a_q) {
                (true, true) => {
                    let lever = sub(ty, cross(pq, g));
                    let mwq = sub(mat_vec(&mm, wq), mul(g, dot(pq, wq)));
                    dot(cross(wp, wq), lever) + dot(wp, mwq) - dot(wp, wq) * (tr - dot(g, pq))
                }
                (true, false) => {
                    let mwq = sub(mat_vec(&mm, wq), mul(g, dot(pp, wq)));
                    -(dot(wp, mwq) - dot(wp, wq) * (tr - dot(g, pp)))
                }
                (false, false) => {
                    let mwq = sub(mat_vec(&mm, wq), mul(g, dot(pp, wq)));
                    dot(wp, mwq) - dot(wp, wq) * (tr - dot(g, pp))
                }
                (false, true) => unreachable!(),
            };
            let both = |h: &mut [f64], v: f64| {
                h[at_p * m + at_q] += v;
                if at_p != at_q {
                    h[at_q * m + at_p] += v;
                }
            };
            match shape.as_deref_mut() {
                Some(sh) => {
                    both(force, k * fv);
                    both(sh, k * sv);
                }
                None => both(force, k * (sv + fv)),
            }
        }
    }
}

fn skew(v: V3) -> [[f64; 3]; 3] {
    [[0.0, -v[2], v[1]], [v[2], 0.0, -v[0]], [-v[1], v[0], 0.0]]
}

fn transpose(a: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [0, 1, 2].map(|i| [0, 1, 2].map(|k| a[k][i]))
}

fn mat_mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [0, 1, 2].map(|i| [0, 1, 2].map(|k| (0..3).map(|l| a[i][l] * b[l][k]).sum()))
}

fn mat_vec(a: &[[f64; 3]; 3], v: V3) -> V3 {
    [0, 1, 2].map(|i| dot(a[i], v))
}

/// One cable moving a contact's nodes: the node's point on it (`y`, the
/// scoring piece's, or `z`, the other's), its first `top` dofs, where its
/// angles start in the matrix, and the depth's sign over its motion (−1
/// for `y`, +1 for `z`).
pub(crate) struct Mover<'a> {
    pub(crate) s: &'a Shape,
    pub(crate) at: usize,
    pub(crate) top: usize,
    pub(crate) sign: f64,
    pub(crate) z: bool,
}

/// The contact's Gauss–Newton part over its own integration nodes,
/// w Σ q Jᵀ J, added to the matrix `h` (`m` wide). Over dof a of a mover,
/// J = sign (ωa·(x × n) + αa·n), αa = Pa × ωa, so the sums over the nodes
/// gather into 3 × 3 moments first.
pub(crate) fn node_curvature(
    h: &mut [f64],
    m: usize,
    w: f64,
    movers: &[Mover],
    nodes: &[crate::integral::Node],
) {
    let k = movers.len();
    let mut a = vec![[[0.0; 3]; 3]; k * k];
    let mut b = vec![[[0.0; 3]; 3]; k];
    let mut c = [[0.0; 3]; 3];
    for x in nodes {
        if x.d <= 0.0 {
            continue;
        }
        let u: Vec<V3> = movers
            .iter()
            .map(|mv| cross(if mv.z { x.z } else { x.y }, x.n))
            .collect();
        #[allow(clippy::needless_range_loop)]
        for i in 0..3 {
            for l in 0..3 {
                c[i][l] += x.q * x.n[i] * x.n[l];
                for p in 0..k {
                    b[p][i][l] += x.q * u[p][i] * x.n[l];
                    for q in 0..k {
                        a[p * k + q][i][l] += x.q * u[p][i] * u[q][l];
                    }
                }
            }
        }
    }
    for p in 0..k {
        let mp = &movers[p];
        let alpha_p: Vec<V3> = (0..mp.top)
            .map(|i| cross(mp.s.p[mp.s.joint(i)], mp.s.axes[i]))
            .collect();
        for q in 0..k {
            let mq = &movers[q];
            let f = w * mp.sign * mq.sign;
            let bt = transpose(&b[q]);
            let (v1, v2): (Vec<V3>, Vec<V3>) = (0..mq.top)
                .map(|e| {
                    let (we, ae) = (mq.s.axes[e], cross(mq.s.p[mq.s.joint(e)], mq.s.axes[e]));
                    (
                        add(mat_vec(&a[p * k + q], we), mat_vec(&b[p], ae)),
                        add(mat_vec(&bt, we), mat_vec(&c, ae)),
                    )
                })
                .unzip();
            for (i, &ai) in alpha_p.iter().enumerate() {
                let row = (mp.at + i) * m + mq.at;
                let wi = mp.s.axes[i];
                for e in 0..mq.top {
                    h[row + e] += f * (dot(wi, v1[e]) + dot(ai, v2[e]));
                }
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
        for (b, jb) in jac.iter().enumerate().take(top) {
            ev.h[row + b] += wa * jb;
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
    #[cfg(test)]
    fn evaluate(&self, th: &[f64], s: &Shape, b: End, near: &[contact::Near], full: bool) -> Eval {
        self.evaluate_seeding(th, s, b, near, full, false)
    }

    /// [`Self::evaluate`], with every contact point's seed when `seed`.
    fn evaluate_seeding(
        &self,
        th: &[f64],
        s: &Shape,
        b: End,
        near: &[contact::Near],
        full: bool,
        seed: bool,
    ) -> Eval {
        let m = th.len();
        let mut ev = Eval::new(m, full);
        if seed {
            ev.seeds = Some(Vec::new());
        }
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
        if full {
            // The plug points' force over their second change, w r·∂²p
            // (into the exact part only).
            let n = POINTS;
            let b2 = add(b.at, mul(b.out, self.seg));
            for (j, target) in [(n - 1, b.at), (n - 2, b2)] {
                let q = mul(sub(s.p[j], target), w);
                let top = s.upto(j - 1).min(m);
                for bb in 0..top {
                    let sb = sub(s.p[j], s.p[s.joint(bb)]);
                    for a in 0..=bb {
                        let (wa, wb) = (s.axes[a], s.axes[bb]);
                        let t = add(cross(cross(wa, wb), sb), cross(wb, cross(wa, sb)));
                        let v = dot(q, t);
                        ev.hx[a * m + bb] += v;
                        if a != bb {
                            ev.hx[bb * m + a] += v;
                        }
                    }
                }
            }
            if self.make.flat {
                // The twist row's: wt · r · u·∂²d1.
                let d1 = s.frames[n - 2][0];
                let u = cross(mul(b.out, -1.0), b.width);
                let wt = self.kt * TWIST_WEIGHT;
                let q = mul(u, wt * dot(d1, u));
                for bb in 0..m {
                    for a in 0..=bb {
                        let (wa, wb) = (s.axes[a], s.axes[bb]);
                        let t = add(cross(cross(wa, wb), d1), cross(wb, cross(wa, d1)));
                        let v = dot(q, t);
                        ev.hx[a * m + bb] += v;
                        if a != bb {
                            ev.hx[bb * m + a] += v;
                        }
                    }
                }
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
        for k in (0..m).step_by(self.make.per()) {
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
                // A round cable's two bends follow its twist.
                let k = k + 1;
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
                jac.push(
                    (0..m)
                        .map(|a| if a < top { motion[a][dir] } else { 0.0 })
                        .collect(),
                );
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
            let jb = s.joint(b);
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
    fn contact_terms(
        &self,
        s: &Shape,
        near: &[contact::Near],
        full: bool,
        ev: &mut Eval,
        motion: &mut [V3],
    ) {
        let n = POINTS;
        let big = self.make.width / 2.0;
        let r = self.make.radius();
        let cw = self.kb * CONTACT_WEIGHT;
        for j in 1..=n - 3 {
            let (a, b) = (s.p[j], s.p[j + 1]);
            let l = len(sub(b, a));
            let core = self.make.core(s, j);
            for q in near {
                let key = Key::Part {
                    j: j as u8,
                    id: q.id,
                };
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
                ev.deep.push(Deepest {
                    cable: 0,
                    key,
                    w: cw,
                    d: d_max,
                });
                let nodes = integrate(&core, &q.meet, r + q.meet.radius() + shift);
                let c = 0.5 * cw * square_sum(&nodes);
                ev.e += c;
                ev.contact += c;
                if let (Some(seeds), true) = (ev.seeds.as_mut(), q.id != 0) {
                    let c = r + q.meet.radius() + shift;
                    seeds.push(Seed {
                        cable: 0,
                        piece: j,
                        load: cw * nodes.iter().map(|x| x.q * x.d).sum::<f64>(),
                        w: cw * self.seg,
                        points: material_points(&core, &q.meet, c, &nodes),
                        thing: Thing::Part(q.id),
                    });
                }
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
                for a in 0..s.upto(j).min(motion.len()) {
                    let arm = sub(t, cross(s.p[s.joint(a)], f));
                    ev.g[a] -= cw * dot(s.axes[a], arm);
                }
                curvature_terms(s, j, cw, &q.meet, &nodes, ev);
                let m = ev.g.len();
                node_curvature(
                    &mut ev.hx,
                    m,
                    cw,
                    &[Mover {
                        s,
                        at: 0,
                        top: s.upto(j).min(m),
                        sign: -1.0,
                        z: false,
                    }],
                    &nodes,
                );
                let mut row = |y: V3, nn: V3, w: f64, d: f64, coarse: bool, ev: &mut Eval| {
                    let top = motions(s, y, j, motion);
                    let jac = motion
                        .iter()
                        .enumerate()
                        .take(top)
                        .map(|(a, dy)| (a, -dot(nn, *dy)))
                        .collect();
                    ev.rows.push(Row {
                        w,
                        d,
                        jac,
                        coarse,
                        cable: 0,
                    });
                };
                if nodes.is_empty() {
                    row(deep.y, deep.n, cw, d_max + shift, false, ev);
                }
                // The step's model takes the coarse rule's points as rows
                // (Norm 200 on #3144, 7646034807, item 4).
                for x in &model_points(&core, &q.meet, r + q.meet.radius() + shift) {
                    row(x.y, x.n, cw * x.q, x.d, true, ev);
                }
            }
        }
    }

    /// Desk friction: μ N φ(slide), φ(d) = d²/2ε within ε of no slide,
    /// d − ε/2 beyond, with its exact slope and curvature: the slide's own
    /// (into the step matrix) and the held point's force over its second
    /// change (into the exact part).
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
            let u = if d >= eps {
                [d2[0] / d, d2[1] / d]
            } else {
                [0.0, 0.0]
            };
            let mut c = [[0.0; 3]; 3];
            for i in 0..2 {
                for k in 0..2 {
                    c[i][k] = w * (f64::from(u8::from(i == k)) - u[i] * u[k]);
                }
            }
            for (g, mv) in ev.g.iter_mut().zip(motion.iter()).take(top) {
                *g += w * (d2[0] * mv[0] + d2[1] * mv[1]);
            }
            let mo = moments_of([(s.p[j], [w * d2[0], w * d2[1], 0.0], c)]);
            apply_moments(s, top, m, 0, 1.0, &mo, &mut ev.hx, Some(&mut ev.h));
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
    /// The undamped steps that fell back to the step matrix.
    fallbacks: std::cell::Cell<usize>,
    /// What the guard did over this solve.
    guards: std::cell::Cell<crate::cables::Guards>,
    /// The state the parts stand at.
    st: State,
    /// Each cable's grips ([`crate::friction`]), a part's anchor and
    /// normal already in the world at `st`.
    grips: Vec<Vec<Grip>>,
    /// Whether the evaluation gathers contact seeds.
    seed: std::cell::Cell<bool>,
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
            ends: (ropes.0.iter())
                .map(|(w, r)| (w.ends(&e).0, r.far(*w, &e)))
                .collect(),
            at,
            m,
            o,
            fallbacks: std::cell::Cell::new(0),
            guards: std::cell::Cell::new(crate::cables::Guards::default()),
            st: *st,
            grips: (ropes.0.iter())
                .map(|(_, r)| {
                    (r.grips.iter())
                        .map(|g| match g.held {
                            Held::Part(mv) => {
                                let f = part_frame(mv, st);
                                Grip {
                                    anchor: friction::world(&f, g.anchor),
                                    normal: friction::world_dir(&f, g.normal),
                                    ..*g
                                }
                            }
                            Held::Cable { .. } => *g,
                        })
                        .collect()
                })
                .collect(),
            seed: std::cell::Cell::new(false),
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
        let m = self.m;
        let mut ev = Eval::new(m, full);
        let seed = self.seed.get();
        if seed {
            ev.seeds = Some(Vec::new());
        }
        for (i, r) in self.ropes.iter().enumerate() {
            let (th_i, b) = (self.part(th, i), self.ends[i].1);
            let one = r.evaluate_seeding(th_i, &shapes[i], b, &near[i], full, seed);
            ev.e += one.e;
            ev.contact += one.contact;
            if let (Some(all), Some(mine)) = (ev.seeds.as_mut(), one.seeds) {
                all.extend(mine.into_iter().map(|x| Seed { cable: i, ..x }));
            }
            // Every contact's exact deepest depth, for the guard on every
            // trial step as well as the multipliers.
            for mut d in one.deep {
                d.cable = i;
                ev.deep.push(d);
            }
            if full {
                let at = self.at[i];
                for mut row in one.rows {
                    for x in &mut row.jac {
                        x.0 += at;
                    }
                    row.cable = i;
                    ev.rows.push(row);
                }
                let (k, at) = (one.g.len(), self.at[i]);
                for a in 0..k {
                    ev.g[at + a] += one.g[a];
                    let row = (at + a) * m + at;
                    for b in 0..k {
                        ev.h[row + b] += one.h[a * k + b];
                        ev.hx[row + b] += one.hx[a * k + b];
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
                    contact: &mut ev.contact,
                    g: &mut ev.g,
                    hx: &mut ev.hx,
                    m,
                    rows: &mut ev.rows,
                    deep: &mut ev.deep,
                    seeds: ev.seeds.as_mut(),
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
        self.friction(shapes, full, &mut ev);
        ev
    }

    /// Every grip's friction ([`crate::friction`]), with its slope and
    /// exact curvature: over the cable's own angles for a part's grip, over
    /// both cables' for another cable's. The curvature's shape part (the
    /// slide's own) goes into the step matrix, its force part into the
    /// exact part.
    fn friction(&self, shapes: &[Shape], full: bool, ev: &mut Eval) {
        let m = self.m;
        for (i, grips) in self.grips.iter().enumerate() {
            let (s, at) = (&shapes[i], self.at[i]);
            let make = self.ropes[i].make;
            let mut groups: BTreeMap<(usize, usize, usize), Vec<Point>> = BTreeMap::new();
            for g in grips {
                let x = make.core(s, g.piece).at(g.t, g.u);
                let (a, n, key) = match g.held {
                    Held::Part(_) => (g.anchor, g.normal, (g.piece, usize::MAX, 0)),
                    Held::Cable { cable, piece } => {
                        let f = piece_frame(&shapes[cable], piece);
                        (
                            friction::world(&f, g.anchor),
                            friction::world_dir(&f, g.normal),
                            (g.piece, cable, piece),
                        )
                    }
                };
                let (e, gy, hy) = grip_term(x, a, n, g.load, g.w);
                ev.e += e;
                if full {
                    groups.entry(key).or_default().push((x, gy, hy));
                }
            }
            for ((j, cable, piece), pts) in groups {
                let mo = moments_of(pts);
                let top = s.upto(j).min(self.ropes[i].th.len());
                for a in 0..top {
                    let arm = sub(mo.ty, cross(s.p[s.joint(a)], mo.g));
                    ev.g[at + a] += dot(s.axes[a], arm);
                }
                if cable == usize::MAX {
                    apply_moments(s, top, m, at, 1.0, &mo, &mut ev.hx, Some(&mut ev.h));
                } else {
                    let (sb, atb) = (&shapes[cable], self.at[cable]);
                    let topb = sb.upto(piece).min(self.ropes[cable].th.len());
                    for c in 0..topb {
                        let arm = sub(mo.ty, cross(sb.p[sb.joint(c)], mo.g));
                        ev.g[atb + c] -= dot(sb.axes[c], arm);
                    }
                    pair_apply(
                        &mut ev.hx,
                        Some(&mut ev.h),
                        m,
                        1.0,
                        (s, at, top),
                        (sb, atb, topb),
                        &mo,
                    );
                }
            }
        }
    }

    /// The grips the cables would take now ([`crate::friction`]): one per
    /// piece and thing it touches, on its loaded material points, each
    /// anchored in the touched thing's own frame (carried from the cable's
    /// marks, or where it is), with the contact's load; and each cable's
    /// new marks.
    fn grips_now(&self, th: &[f64]) -> Vec<(Vec<Grip>, friction::Marks)> {
        self.seed.set(true);
        let laid = self.lay(th);
        let ev = self.evaluate(th, &laid, false);
        self.seed.set(false);
        let mut out = vec![(Vec::new(), friction::Marks::new()); self.ropes.len()];
        for x in ev.seeds.unwrap_or_default() {
            let (held, f) = match x.thing {
                Thing::Part(id) => match self.o.moves_of(id) {
                    Some(mv) => (Held::Part(mv), part_frame(mv, &self.st)),
                    None => continue,
                },
                Thing::Cable { cable, piece } => (
                    Held::Cable { cable, piece },
                    piece_frame(&laid.0[cable], piece),
                ),
            };
            let old = &self.ropes[x.cable].marks;
            let (grips, marks) = &mut out[x.cable];
            if let Some(g) = friction::gather(&x, held, &f, old, marks) {
                grips.push(g);
            }
        }
        out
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

    /// The undamped step on the energy's whole matrix (`h` + `hx`, the
    /// rows that are not coarse) while it is positive definite; otherwise,
    /// or damped, on the step matrix (`h` and every row).
    fn step_on(&self, ev: &Eval, damp: f64, near: bool, g: &[f64]) -> Option<Vec<f64>> {
        if damp == 0.0 {
            if let Some(x) = self.model_solve(ev, 0.0, near, g, true) {
                return Some(x);
            }
            self.fallbacks.set(self.fallbacks.get() + 1);
        }
        self.model_solve(ev, damp, near, g, false)
    }

    /// [`Self::newton`] with the matrix at `ev` but the gradient `g` (the
    /// second-order correction's chord step uses the gradient where the
    /// full step lands).
    fn newton_on(&self, ev: &Eval, damp: f64, near: bool, g: &[f64]) -> Option<Vec<f64>> {
        self.step_on(ev, damp, near, g)
    }

    fn model_solve(
        &self,
        ev: &Eval,
        damp: f64,
        near: bool,
        g: &[f64],
        exact: bool,
    ) -> Option<Vec<f64>> {
        let c = self.m;
        let mut hr = ev.h.clone();
        if exact {
            hr.iter_mut().zip(&ev.hx).for_each(|(a, b)| *a += b);
        }
        let scale = (0..c)
            .fold(0.0_f64, |s, i| s.max(hr[i * c + i].abs()))
            .max(1.0);
        for i in 0..c {
            hr[i * c + i] += damp * hr[i * c + i].abs();
        }
        // The contact rows in the model.
        let rows: Vec<&Row> = (ev.rows.iter())
            .filter(|r| (near || r.d > 0.0) && !(exact && r.coarse))
            .collect();
        // The model: hr and the gradient's other terms, plus each row
        // while its linearised depth is positive, the rows that touch
        // picked again from each solution until they stay the same (at
        // most [`MODEL_PASSES`] times). Its gradient at no step is the
        // true one, so the right side starts as −gr.
        let mut on: Vec<bool> = rows.iter().map(|r| r.d > 0.0).collect();
        let mut mat = hr;
        let mut rhs: Vec<f64> = g.iter().map(|v| -v).collect();
        for (r, _) in rows.iter().zip(&on).filter(|(_, o)| **o) {
            outer(&mut mat, c, r.w, &r.jac);
        }
        let mut x = Vec::new();
        for _ in 0..MODEL_PASSES {
            x = if exact {
                definite_solve(&mat, &rhs, c, PIVOT_LEAST * scale)?
            } else {
                modified_solve(&mat, &rhs, c, PIVOT_LEAST * scale)?
            };
            let mut changed = false;
            for (k, r) in rows.iter().enumerate() {
                let now = r.d + r.jac.iter().map(|&(i, v)| v * x[i]).sum::<f64>() > 0.0;
                if now != on[k] {
                    changed = true;
                    on[k] = now;
                    let sign = if now { 1.0 } else { -1.0 };
                    outer(&mut mat, c, sign * r.w, &r.jac);
                    for &(i, v) in &r.jac {
                        rhs[i] -= sign * r.w * r.d * v;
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
    fn search(&self, th: &[f64], d: &[f64], ev: &Eval, laid: &Laid) -> Option<(Vec<f64>, Laid)> {
        let mut alpha = 1.0;
        for _ in 0..HALVINGS {
            if let Some(x) = self.try_step(th, d, ev, alpha, laid) {
                return Some(x);
            }
            alpha *= 0.5;
        }
        None
    }

    /// The step θ + α d put back within the limits, if it passes Armijo's
    /// test: the energy falls by at least [`ARMIJO`] of the gradient's
    /// prediction.
    fn try_step(
        &self,
        th: &[f64],
        d: &[f64],
        ev: &Eval,
        alpha: f64,
        laid: &Laid,
    ) -> Option<(Vec<f64>, Laid)> {
        // Scaled back until no cable point moves more than the guard's
        // [`GUARD_MOVE_MM`] (Norm 200 on #3144, 7651424960 (c), item 1):
        // each try scales the step by the cap over the move it made, a
        // little under, so the step meets the cap rather than halving past
        // it.
        let mut a = alpha;
        let mut t2: Vec<f64> = th.iter().zip(d).map(|(t, d)| t + a * d).collect();
        let mut l2 = self.lay(&t2);
        for _ in 0..GUARD_SCALINGS {
            let far = moved(&laid.0, &l2.0);
            if far <= GUARD_MOVE_MM {
                break;
            }
            self.guards.set(self.guards.get().count(true, false));
            a *= GUARD_SCALE_UNDER * GUARD_MOVE_MM / far;
            t2 = th.iter().zip(d).map(|(t, d)| t + a * d).collect();
            l2 = self.lay(&t2);
        }
        let pred: f64 = (ev.g.iter().zip(t2.iter().zip(th)))
            .map(|(g, (x, y))| g * (x - y))
            .sum();
        if pred >= 0.0 {
            return None;
        }
        let e2 = self.evaluate(&t2, &l2, false);
        (e2.e <= ev.e + ARMIJO * pred && self.keeps_guard(laid, &ev.deep, &l2, &e2.deep))
            .then_some((t2, l2))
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
                .map(|q| {
                    r1[q]
                        - r0[q]
                        - (0..mi)
                            .map(|a| j0[q][a] * (t1[at + a] - th[at + a]))
                            .sum::<f64>()
                })
                .collect();
            let mut jj = vec![0.0; k * k];
            for q in 0..k {
                for p in 0..k {
                    jj[q * k + p] = (0..mi).map(|a| j0[q][a] * j0[p][a]).sum();
                }
            }
            let scale = (0..k)
                .fold(0.0_f64, |m, q| m.max(jj[q * k + q]))
                .max(1e-300);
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
            let t2: Vec<f64> = (th.iter().zip(d.iter().zip(&s)))
                .map(|(t, (d, s))| t + alpha * d + alpha * alpha * s)
                .collect();
            let l2 = self.lay(&t2);
            let e2 = self.evaluate(&t2, &l2, false);
            if e2.e <= ev.e + ARMIJO * alpha * gd && self.keeps_guard(laid, &ev.deep, &l2, &e2.deep)
            {
                return Some((t2, l2));
            }
            alpha *= 0.5;
        }
        None
    }

    /// The step damped more until its full step passes Armijo's test (the
    /// damping eased after one does), and failing all, a search down the
    /// gradient.
    fn damped(
        &self,
        th: &[f64],
        ev: &Eval,
        damp: &mut f64,
        laid: &Laid,
    ) -> Option<(Vec<f64>, Laid)> {
        while *damp <= DAMP_MOST {
            let d = self.newton(ev, *damp, true);
            if let Some(x) = d.and_then(|d| self.try_step(th, &d, ev, 1.0, laid)) {
                *damp = if *damp <= DAMP_LEAST {
                    0.0
                } else {
                    *damp / DAMP_EASE
                };
                return Some(x);
            }
            *damp = if *damp == 0.0 {
                DAMP_LEAST
            } else {
                *damp * DAMP_RAISE
            };
        }
        *damp = DAMP_LEAST;
        let down: Vec<f64> = ev.g.iter().map(|v| -v).collect();
        self.search(th, &down, ev, laid)
    }

    /// Each guard's excess at the contacts `deep`: a piece's exact deepest
    /// point into a part past the cable's radius (its centre line inside
    /// the part), and two cables' centre lines closer than
    /// [`GUARD_PAIR_MM`]; only those past, mm.
    fn excess(&self, deep: &[Deepest]) -> BTreeMap<(usize, Key), f64> {
        let r = |i: usize| self.ropes[i].make.radius();
        (deep.iter())
            .filter_map(|x| {
                let limit = match x.key {
                    Key::Part { .. } => r(x.cable),
                    Key::Cable { other, .. } => r(x.cable) + r(usize::from(other)) - GUARD_PAIR_MM,
                };
                (x.d > limit).then_some(((x.cable, x.key), x.d - limit))
            })
            .collect()
    }

    /// Whether the trial `l2`, whose contacts' exact deepest depths are
    /// `deep`, keeps the guard from the cables `laid`, whose are `before`
    /// (Norm 200 on #3144, 7651424960 (c)): no cable point moves more than
    /// [`GUARD_MOVE_MM`], and no centre line goes into a part or within
    /// [`GUARD_PAIR_MM`] of another cable's, or deeper than it already was
    /// (a part can carry a cable's centre line in as the state moves on;
    /// the solve may not take it further). A trial that breaks it is
    /// rejected and the step shortened, as for Armijo's test.
    fn keeps_guard(&self, laid: &Laid, before: &[Deepest], l2: &Laid, deep: &[Deepest]) -> bool {
        if moved(&laid.0, &l2.0) > GUARD_MOVE_MM {
            self.guards.set(self.guards.get().count(true, false));
            return false;
        }
        let was = self.excess(before);
        let deeper =
            (self.excess(deep).iter()).any(|(k, x)| *x > was.get(k).copied().unwrap_or(0.0));
        if deeper {
            self.guards.set(self.guards.get().count(false, true));
        }
        !deeper
    }

    /// From the cables' present angles, the rest solve within `cap`
    /// iterations; with `stop` false, exactly `cap` iterations whatever.
    fn solve(&self, cap: usize, until: Until) -> (Vec<f64>, Vec<Shape>, Stop, usize) {
        let stop = until != Until::Count;
        let mut th: Vec<f64> = self
            .ropes
            .iter()
            .flat_map(|r| r.th.iter().copied())
            .collect();
        let mut laid = self.lay(&th);
        let mut ev = self.evaluate(&th, &laid, true);
        let mut moves: Vec<f64> = Vec::new();
        let mut used = 0;
        let mut end = Stop::NotAtRest;
        let mut damp = 0.0;
        let mut reach = REACH_START;
        loop {
            let quiet = moves
                .iter()
                .rev()
                .take(REST_RUN)
                .all(|v| *v <= REST_MOVE_MM);
            // The undamped step: for the rest test, and the first try.
            let near = until == Until::Near && moves.last().is_some_and(|v| *v <= NEAR_MOVE_MM);
            let step = if (stop && quiet) || near || damp == 0.0 {
                self.newton(&ev, 0.0, true)
            } else {
                None
            };
            if near {
                if let Some(d) = &step {
                    let save = -(ev.g.iter().zip(d)).map(|(g, d)| g * d).sum::<f64>();
                    if save <= NEAR_RESOLUTION * ev.e.abs().max(1.0) {
                        end = Stop::Rest;
                        break;
                    }
                }
            }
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
            let guards_then = self.guards.get();
            // The Newton step: undamped, first on the contacts that touch,
            // then with those near touching too; then damped more until its
            // full step passes Armijo's test, and less after each that
            // does; failing all, a search down the gradient.
            let mut found = None;
            if damp == 0.0 {
                let plain = step.clone().or_else(|| self.newton(&ev, 0.0, true));
                if let Some(mut d) = plain {
                    // Within the reach; the full step, then with its
                    // correction. The reach grows after one passes and is
                    // cut to a quarter of what was tried otherwise.
                    let big = d.iter().fold(0.0_f64, |x, v| x.max(v.abs()));
                    let f = (reach / big).min(1.0);
                    d.iter_mut().for_each(|v| *v *= f);
                    found = self.try_step(&th, &d, &ev, 1.0, &laid);
                    if found.is_none() {
                        found = self.corrected(&th, &d, &ev, &laid);
                    }
                    reach = if found.is_some() {
                        (reach * REACH_GROW).min(REACH_MOST)
                    } else {
                        (f * big / REACH_CUT).max(REACH_LEAST)
                    };
                }
            }
            if found.is_none() {
                found = self.damped(&th, &ev, &mut damp, &laid);
            }
            let Some((t2, l2)) = found else {
                let broke = self.guards.get() != guards_then;
                // No step lowers the energy because none can: the full step
                // is below what the arithmetic resolves. The iteration
                // moves nothing, and the rest test decides.
                if let Some(d) = self.newton(&ev, 0.0, true) {
                    if self.below_resolution(&th, &d, &ev, &laid.0) {
                        moves.push(0.0);
                        damp = 0.0;
                        continue;
                    }
                }
                // A solve that can't go on within the guard: the state
                // can't be shown.
                if broke {
                    self.guards.set(self.guards.get().stuck());
                }
                break;
            };
            moves.push(moved(&laid.0, &l2.0));
            th = t2;
            laid = l2;
            ev = self.evaluate(&th, &laid, true);
        }
        (th, laid.0, end, used)
    }
}

/// The farthest any cable point moved from `a` to `b`, mm.
fn moved(a: &[Shape], b: &[Shape]) -> f64 {
    (a.iter().zip(b))
        .flat_map(|(x, y)| x.p.iter().zip(&y.p))
        .fold(0.0_f64, |m, (p, q)| m.max(len(sub(*p, *q))))
}

/// Each cable takes its grips for the next path step from its contacts
/// as they stand, at the state it was last solved at (none before its
/// first solve).
pub(crate) fn take_grips(ropes: &mut Ropes) {
    let Some(st) = ropes.0.first().and_then(|(_, r)| r.at) else {
        return;
    };
    let o = obstacles(&st);
    let grips = {
        let j = Joint::new(ropes, &st, &o);
        let th: Vec<f64> = (ropes.0.iter())
            .flat_map(|(_, r)| r.th.iter().copied())
            .collect();
        j.grips_now(&th)
    };
    for ((_, r), (g, marks)) in ropes.0.iter_mut().zip(grips) {
        r.most_load = g.iter().fold(r.most_load, |m, x| m.max(x.load));
        r.wide += g
            .iter()
            .filter(|x| friction::over_ceiling(x.load, x.w))
            .count();
        r.grips = g;
        r.marks = marks;
    }
}

/// The contact integrals' share of the energy of the cables as they
/// stand at `st`: s = Σ w·I / max(|E|, 1) over every part and pair
/// integral. With each integral's breakpoint jump within 1e-14 of
/// max(|I|, 1), s ≤ 10 keeps any jump in the whole energy within 1e-13 of
/// max(|E|, 1), a tenth of the stop rule's resolution (Norm 200 on #3144,
/// 7648807459 and 7663541859).
pub fn contact_share(ropes: &Ropes, st: &State) -> f64 {
    let o = obstacles(st);
    let j = Joint::new(ropes, st, &o);
    let th: Vec<f64> = (ropes.0.iter())
        .flat_map(|(_, r)| r.th.iter().copied())
        .collect();
    let ev = j.evaluate(&th, &j.lay(&th), false);
    ev.contact / ev.e.abs().max(1.0)
}

/// The growth of the largest multiplier over a step's last three rounds
/// (its last over its third last) past which the step is flagged as a
/// possible jam (Norm 200 on #3144, 7663541859): 10%. Hugh 172 reads a
/// flagged path as the tilt cable taut at full reach (7665582518), so a
/// state whose path has one is not a stop state
/// ([`crate::checks::FULL_REACH_NOTE`]).
pub const JAM_GROWTH: f64 = 1.1;

/// Bring the three cables to rest together at `st` within `cap`
/// iterations; with `stop` false, run exactly `cap` iterations whatever
/// (the sweep's convergence check). Each cable takes the new shape, its
/// far end's miss and its contacts. Returns how it ended and the
/// iterations used.
pub(crate) fn rest(ropes: &mut Ropes, st: &State, cap: usize, until: Until) -> (Stop, usize) {
    let stop = until != Until::Count;
    let o = obstacles(st);
    let e = ends(st);
    let mut used_all = 0;
    let mut end = Stop::NotAtRest;
    // The augmented Lagrangian on contact (Norm 200 on #3144, 7643766125):
    // each round solves to rest with the multipliers held, then moves each
    // to max(0, λ + w·depth), until no point is deeper than
    // [`PUSH_DEPTH_MM`]; after [`PUSH_ROUNDS`] rounds the state can't be
    // shown. Without `stop`, one solve with the multipliers as they are.
    // The largest multiplier each round solves with, for the jam flag.
    let mut lam_rounds: Vec<f64> = Vec::new();
    for round in 0..if stop { PUSH_ROUNDS } else { 1 } {
        lam_rounds.push(
            (ropes.0.iter())
                .flat_map(|(_, r)| r.push.values())
                .fold(0.0_f64, |m, v| m.max(*v)),
        );
        let (th, shapes, ended, used, deep) = {
            let j = Joint::new(ropes, st, &o);
            // Every round draws on the one budget of `cap` iterations.
            let (th, shapes, ended, used) = j.solve(cap - used_all, until);
            let deep = if stop && ended == Stop::Rest {
                j.evaluate(&th, &j.lay(&th), true).deep
            } else {
                Vec::new()
            };
            let (n, g) = (j.fallbacks.get(), j.guards.get());
            for (_, r) in &mut ropes.0 {
                r.fallbacks.add(n);
                r.guards.add(g);
            }
            (th, shapes, ended, used, deep)
        };
        used_all += used;
        let mut at = 0;
        for ((which, rope), shape) in ropes.0.iter_mut().zip(shapes) {
            let k = rope.th.len();
            rope.th = th[at..at + k].to_vec();
            at += k;
            rope.att = sub(rope.far(*which, &e).at, shape.p[POINTS - 1]);
            rope.at = Some(*st);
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
                let rope = &mut ropes.0[d.cable].1;
                rope.push.insert(d.key, lam);
                rope.most_lambda = rope.most_lambda.max(lam);
            }
        }
    }
    // A possible jam (Norm 200 on #3144, 7663541859): the largest
    // multiplier still growing by more than [`JAM_GROWTH`] over the last
    // three rounds of the step.
    let growth = match lam_rounds[..] {
        [.., a, _, c] if a > 0.0 => c / a,
        _ => 1.0,
    };
    for (_, rope) in &mut ropes.0 {
        rope.most_growth = rope.most_growth.max(growth);
        rope.jams += usize::from(growth > JAM_GROWTH);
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

/// Solve `h x = g` by Cholesky (`h` symmetric, `m` × `m`), each pivot
/// taken through `pivot`: the value to use, or `None` to give up.
pub(crate) fn cholesky(
    h: &[f64],
    g: &[f64],
    m: usize,
    pivot: impl Fn(f64) -> Option<f64>,
) -> Option<Vec<f64>> {
    let mut l = vec![0.0; m * m];
    for i in 0..m {
        for j in 0..=i {
            let mut s = h[i * m + j];
            for k in 0..j {
                s -= l[i * m + k] * l[j * m + k];
            }
            if i == j {
                l[i * m + i] = pivot(s)?.sqrt();
            } else {
                l[i * m + j] = s / l[j * m + j];
            }
        }
    }
    let mut y = vec![0.0; m];
    for i in 0..m {
        let mut v = g[i];
        for k in 0..i {
            v -= l[i * m + k] * y[k];
        }
        y[i] = v / l[i * m + i];
    }
    let mut x = vec![0.0; m];
    for i in (0..m).rev() {
        let mut v = y[i];
        for k in i + 1..m {
            v -= l[k * m + i] * x[k];
        }
        x[i] = v / l[i * m + i];
    }
    Some(x)
}

/// Solve `h x = g` by Cholesky, or `None` when a pivot is at or below
/// −`least` (the matrix is not positive definite); pivots within `least`
/// of zero are raised to `least`, the floor [`modified_solve`] keeps.
fn definite_solve(h: &[f64], g: &[f64], m: usize, least: f64) -> Option<Vec<f64>> {
    cholesky(h, g, m, |s| {
        (s > -least && s.is_finite()).then(|| s.max(least))
    })
}

/// Solve `h x = g` for a symmetric positive-definite `h` (`m` × `m`), or
/// `None` when it isn't.
fn cholesky_solve(h: &[f64], g: &[f64], m: usize, least: f64) -> Option<Vec<f64>> {
    cholesky(h, g, m, |s| {
        let s = if least > 0.0 && s < least {
            s.abs().max(least)
        } else {
            s
        };
        (s > PIVOT_FLOOR && s.is_finite()).then_some(s)
    })
}

/// The energy-gradient tests' step: Richardson's central difference
/// (4 D(h) − D(2h)) / 3 removes the h² term, so h can stay large
/// enough that the integrated contact's rounding (about 1e-9 of that
/// term) doesn't swamp it (Norm 200 on #3144, 7646034807).
#[cfg(test)]
const RICHARDSON_STEP: f64 = 1e-6;

/// Richardson's central difference of `f` at 0 with step `h`.
#[cfg(test)]
fn richardson(h: f64, f: impl Fn(f64) -> f64) -> f64 {
    let d = |x: f64| (f(x) - f(-x)) / (2.0 * x);
    (4.0 * d(h) - d(2.0 * h)) / 3.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cables::{ends, obstacles, Which};
    use crate::pose::State;

    /// The gradient is the energy's: each entry against a central
    /// difference, at a bent cable touching the stand; a flat cable and
    /// the round one with its twist joints (Hugh 172 on #3144, 7651446417).
    #[test]
    fn the_gradient_is_the_energys() {
        let s = State::SIX_DOWN;
        let e = ends(&s);
        let o = obstacles(&s);
        for w in [Which::Controller, Which::Microphone] {
            let (a, b) = w.ends(&e);
            let mut rope = Rope::new(w.make(), a);
            for (k, t) in rope.th.iter_mut().enumerate() {
                *t = 0.05 * crate::geom::sin(k as f64 * 0.7);
            }
            let th = rope.th.clone();
            let sh = rope.lay(a, &th);
            let near = rope.bodies(&sh, &o);
            let ev = rope.evaluate(&th, &sh, b, &near, true);
            let h = RICHARDSON_STEP;
            let mut worst = 0.0_f64;
            for k in 0..th.len() {
                let num = richardson(h, |x| {
                    let mut t = th.clone();
                    t[k] += x;
                    rope.evaluate(&t, &rope.lay(a, &t), b, &near, false).e
                });
                let floor = 100.0 * ev.e.abs() * f64::EPSILON / h;
                worst = worst.max((num - ev.g[k]).abs() / (1e-5 * num.abs() + floor));
            }
            assert!(
                worst <= 1.0,
                "{w:?}: worst gradient error over its allowance {worst}"
            );
        }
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
            let th: Vec<f64> = (0..m)
                .map(|k| 1.4 * rope.th_max * crate::geom::cos(k as f64 * 1.3))
                .collect();
            let terms = |th: &[f64]| {
                let mut ev = Eval::new(m, true);
                rope.bend_terms(th, true, &mut ev);
                ev
            };
            let ev = terms(&th);
            let past = (0..m).step_by(w.make().per()).filter(|&k| {
                if w.make().flat {
                    th[k + 1].abs() > rope.th_max
                } else {
                    crate::geom::hypot2(th[k + 1], th[k + 2]) > rope.th_max
                }
            });
            assert!(
                past.count() > 0,
                "{w:?}: the test needs bends past the limit"
            );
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
                    assert!(
                        (num - ev.h[i * m + k]).abs() <= 1e-5 * scale,
                        "{w:?} ({i},{k}): {num} against {}",
                        ev.h[i * m + k]
                    );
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
                    assert!(
                        (num - jac[q][k]).abs() <= 1e-6 * num.abs().max(1.0),
                        "{w:?} residual {q} angle {k}: {num} against {}",
                        jac[q][k]
                    );
                }
            }
        }
    }

    /// A free cable's whole matrix (springs, bend limit, gravity, the plug
    /// rows and their force over the points' second change, the twist
    /// row's, and the desk's friction on held points, some sliding within
    /// the rounding and some past it, with its force over the points'
    /// second change) is its energy's curvature: each entry against
    /// Richardson's central difference of the slope.
    #[test]
    fn the_free_cable_matrix_is_exact() {
        let s = State::SIX_DOWN;
        for w in Which::ALL {
            let (a, b) = w.ends(&ends(&s));
            let mut rope = Rope::new(w.make(), a);
            for (k, t) in rope.th.iter_mut().enumerate() {
                *t = 0.03 * crate::geom::sin(k as f64 * 0.7);
            }
            let th = rope.th.clone();
            let p = rope.lay(a, &th).p;
            rope.held = (3..POINTS - 3)
                .step_by(4)
                .enumerate()
                .map(|(i, j)| {
                    let off = if i % 2 == 0 {
                        [0.003, -0.002]
                    } else {
                        [0.4, -0.3]
                    };
                    (j, [p[j][0] + off[0], p[j][1] + off[1]])
                })
                .collect();
            let m = th.len();
            let at = |t: &[f64]| rope.evaluate(t, &rope.lay(a, t), b, &[], true);
            let ev = at(&th);
            let big = (0..m * m).fold(0.0_f64, |x, i| x.max((ev.h[i] + ev.hx[i]).abs()));
            for k in 0..m {
                let col = |h: f64| {
                    let mut tp = th.clone();
                    tp[k] += h;
                    let mut tm = th.clone();
                    tm[k] -= h;
                    let (gp, gm) = (at(&tp).g, at(&tm).g);
                    (0..m)
                        .map(|i| (gp[i] - gm[i]) / (2.0 * h))
                        .collect::<Vec<f64>>()
                };
                let (c1, c2) = (col(RICHARDSON_STEP), col(2.0 * RICHARDSON_STEP));
                for i in 0..m {
                    let num = (4.0 * c1[i] - c2[i]) / 3.0;
                    let x = ev.h[i * m + k] + ev.hx[i * m + k];
                    assert!(
                        (num - x).abs() <= 1e-5 * num.abs().max(1e-4 * big),
                        "{w:?} ({i}, {k}): {num} against {x}"
                    );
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
                contact: 0.0,
                g: vec![0.0; m],
                h: vec![0.0; m * m],
                hx: Vec::new(),
                rows: Vec::new(),
                deep: Vec::new(),
                seeds: None,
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

    /// The cables as the frozen page lays them at 6 down, then 60
    /// iterations of the rest solve: touching the stand, the desk and each
    /// other.
    fn laid() -> Ropes {
        let s = State::SIX_DOWN;
        let mut r = Ropes::page_laid();
        rest(&mut r, &s, 60, Until::Count);
        r
    }

    /// The cables at rest at 6 down, as the solver's path starts: all
    /// three pairs touching. Since the microphone cable took its twist
    /// (Hugh 172, 7651446417) the cables after [`laid`]'s 60 iterations no
    /// longer touch, so the tests between cables start from here.
    fn rested() -> Ropes {
        Ropes::laid()
    }

    /// The parts' contact matrix is its energy's exact curvature: its
    /// nodes' Gauss–Newton part and their force over the points' second
    /// change, against a central difference of the slope.
    #[test]
    fn the_contact_curvature_is_exact() {
        let ropes = laid();
        let s = State::SIX_DOWN;
        let e = ends(&s);
        let o = obstacles(&s);
        let mut any = false;
        for (w, rope) in &ropes.0 {
            let (a, _) = w.ends(&e);
            let th = rope.th.clone();
            let m = th.len();
            let sh = rope.lay(a, &th);
            let near = rope.bodies(&sh, &o);
            let at = |t: &[f64]| {
                let sh = rope.lay(a, t);
                let mut ev = Eval::new(m, true);
                let mut motion = vec![[0.0; 3]; m];
                rope.contact_terms(&sh, &near, true, &mut ev, &mut motion);
                ev
            };
            let ev = at(&th);
            if ev.e == 0.0 {
                continue;
            }
            any = true;
            let big = ev.hx.iter().fold(0.0_f64, |x, v| x.max(v.abs()));
            let mut worst = (0.0_f64, 0, 0, 0.0, 0.0);
            for k in 0..m {
                let col = |h: f64| {
                    let mut tp = th.clone();
                    tp[k] += h;
                    let mut tm = th.clone();
                    tm[k] -= h;
                    let (gp, gm) = (at(&tp).g, at(&tm).g);
                    (0..m)
                        .map(|i| (gp[i] - gm[i]) / (2.0 * h))
                        .collect::<Vec<f64>>()
                };
                let (c1, c2) = (col(1e-6), col(2e-6));
                for i in 0..m {
                    let num = (4.0 * c1[i] - c2[i]) / 3.0;
                    let err = (num - ev.hx[i * m + k]).abs() / big;
                    if err > worst.0 {
                        worst = (err, i, k, num, ev.hx[i * m + k]);
                    }
                }
            }
            assert!(
                worst.0 < 1e-5,
                "{w:?}: {:.3e} of the largest at ({}, {}): {} against {}",
                worst.0,
                worst.1,
                worst.2,
                worst.3,
                worst.4
            );
        }
        assert!(any, "the test needs a contact");
    }

    /// The joint matrix the exact step uses (h + hx and the rows that are
    /// not coarse) is the joint energy's curvature, cross-cable entries
    /// included: each entry against Richardson's central difference of the
    /// slope, with friction holding and the parts and cables in contact.
    #[test]
    fn the_joint_matrix_is_exact() {
        let mut ropes = laid();
        for (_, r) in &mut ropes.0 {
            r.hold();
        }
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(&ropes, &s, &o);
        let th = joint_angles(&ropes);
        let laid0 = j.lay(&th);
        let ev = j.evaluate(&th, &laid0, true);
        let m = th.len();
        let mut mat: Vec<f64> = ev.h.iter().zip(&ev.hx).map(|(a, b)| a + b).collect();
        for r in ev.rows.iter().filter(|r| r.d > 0.0 && !r.coarse) {
            outer(&mut mat, m, r.w, &r.jac);
        }
        matrix_matches(&th, &mat, |t| {
            j.evaluate(t, &(j.lay(t).0, laid0.1.clone()), true).g
        });
    }

    /// Friction on the parts and between the cables ([`crate::friction`];
    /// Norm 200 on #3144, 7651429598, item 3): with the grips taken at 6
    /// down and the angles then moved a little (some slides within the
    /// rounding, some past it), the slope is the energy's and the whole
    /// matrix is the slope's change.
    #[test]
    fn the_friction_slope_and_matrix_are_exact() {
        let mut ropes = laid();
        take_grips(&mut ropes);
        let parts = ropes.0.iter().flat_map(|(_, r)| &r.grips);
        assert!(
            parts.filter(|g| matches!(g.held, Held::Part(_))).count() > 0,
            "the test needs a grip on a part"
        );
        let mut k = 0.0_f64;
        for (_, r) in &mut ropes.0 {
            for t in &mut r.th {
                k += 1.0;
                *t += 1e-5 * crate::geom::sin(k * 1.7);
            }
            r.push.clear();
            // Each grip doubled, the copy's anchor moved 0.03 mm along each
            // axis, so some slides lie past the rounding width and some
            // within.
            let copies: Vec<Grip> = (r.grips.iter())
                .map(|g| Grip {
                    anchor: [g.anchor[0] + 0.03, g.anchor[1] + 0.03, g.anchor[2] + 0.03],
                    ..*g
                })
                .collect();
            r.grips.extend(copies);
        }
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let th = joint_angles(&ropes);
        let slides: Vec<Vec<f64>> = {
            let j = Joint::new(&ropes, &s, &o);
            let (shapes, _) = j.lay(&th);
            (j.grips.iter().enumerate())
                .map(|(i, grips)| {
                    (grips.iter())
                        .map(|g| {
                            let x = j.ropes[i].make.core(&shapes[i], g.piece).at(g.t, g.u);
                            let (a, n) = match g.held {
                                Held::Part(_) => (g.anchor, g.normal),
                                Held::Cable { cable, piece } => {
                                    let f = piece_frame(&shapes[cable], piece);
                                    (
                                        friction::world(&f, g.anchor),
                                        friction::world_dir(&f, g.normal),
                                    )
                                }
                            };
                            let v = sub(x, a);
                            let vt = sub(v, mul(n, dot(v, n)));
                            dot(vt, vt).sqrt() - friction::rounding(g.load, g.w)
                        })
                        .collect()
                })
                .collect()
        };
        // A grip within 2e-3 mm of the rounding's kink (slide ε, its own
        // width) is left out: the curvature jumps there, and no difference
        // can match it.
        let (mut within, mut past) = (0, 0);
        for ((_, r), d) in ropes.0.iter_mut().zip(&slides) {
            let mut k = d.iter();
            r.grips.retain(|_| k.next().is_some_and(|d| d.abs() > 2e-3));
            within += d.iter().filter(|d| **d < -2e-3).count();
            past += d.iter().filter(|d| **d > 2e-3).count();
        }
        let j = Joint::new(&ropes, &s, &o);
        let laid0 = j.lay(&th);
        assert!(
            within > 0 && past > 0,
            "slides within {within}, past {past}"
        );
        gradient_matches(&ropes);
        let ev = j.evaluate(&th, &laid0, true);
        let m = th.len();
        let mut mat: Vec<f64> = ev.h.iter().zip(&ev.hx).map(|(a, b)| a + b).collect();
        for r in ev.rows.iter().filter(|r| r.d > 0.0 && !r.coarse) {
            outer(&mut mat, m, r.w, &r.jac);
        }
        matrix_matches(&th, &mat, |t| {
            j.evaluate(t, &(j.lay(t).0, laid0.1.clone()), true).g
        });
    }

    /// The pair term's exact part (its nodes' w q Jᵀ J and their force over
    /// the second change of the point seen from the other piece) is its
    /// energy's curvature, with every pair of pieces near touching carrying
    /// a multiplier so that the cables press on each other.
    #[test]
    fn the_pair_curvature_is_exact() {
        let mut ropes = rested();
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let rows = {
            let j = Joint::new(&ropes, &s, &o);
            let th = joint_angles(&ropes);
            j.evaluate(&th, &j.lay(&th), true).deep
        };
        for r in &rows {
            if matches!(r.key, Key::Cable { .. }) {
                ropes.0[r.cable].1.push.insert(r.key, r.w * 0.3);
            }
        }
        let j = Joint::new(&ropes, &s, &o);
        let th = joint_angles(&ropes);
        let m = th.len();
        let pair = |t: &[f64]| {
            let (shapes, _) = j.lay(t);
            let (mut e, mut g, mut hx, mut rows, mut deep) =
                (0.0, vec![0.0; m], vec![0.0; m * m], Vec::new(), Vec::new());
            for a in 0..3 {
                for b in a + 1..3 {
                    let sa = Side {
                        rope: j.ropes[a],
                        s: &shapes[a],
                        at: j.at[a],
                        cable: a,
                    };
                    let sb = Side {
                        rope: j.ropes[b],
                        s: &shapes[b],
                        at: j.at[b],
                        cable: b,
                    };
                    add_pair(
                        sa,
                        sb,
                        true,
                        &mut Sink {
                            e: &mut e,
                            contact: &mut 0.0,
                            g: &mut g,
                            hx: &mut hx,
                            m,
                            rows: &mut rows,
                            deep: &mut deep,
                            seeds: None,
                        },
                    );
                }
            }
            (e, g, hx)
        };
        let (e0, _, hx) = pair(&th);
        assert!(e0 > 0.0, "the test needs the cables pressing on each other");
        matrix_matches(&th, &hx, |t| pair(t).1);
    }

    /// Each entry of `mat` against Richardson's central difference of the
    /// slope `g`, within 1e-5 of the larger of the entry and 1e-4 of the
    /// largest entry.
    fn matrix_matches(th: &[f64], mat: &[f64], g: impl Fn(&[f64]) -> Vec<f64>) {
        let m = th.len();
        let big = mat.iter().fold(0.0_f64, |x, v| x.max(v.abs()));
        for k in 0..m {
            let col = |h: f64| {
                let mut tp = th.to_vec();
                tp[k] += h;
                let mut tm = th.to_vec();
                tm[k] -= h;
                let (gp, gm) = (g(&tp), g(&tm));
                (0..m)
                    .map(|i| (gp[i] - gm[i]) / (2.0 * h))
                    .collect::<Vec<f64>>()
            };
            let (c1, c2) = (col(RICHARDSON_STEP), col(2.0 * RICHARDSON_STEP));
            for i in 0..m {
                let num = (4.0 * c1[i] - c2[i]) / 3.0;
                let x = mat[i * m + k];
                assert!(
                    (num - x).abs() <= 1e-5 * num.abs().max(1e-4 * big),
                    "({i}, {k}): {num} against {x}"
                );
            }
        }
    }

    fn joint_angles(ropes: &Ropes) -> Vec<f64> {
        ropes
            .0
            .iter()
            .flat_map(|(_, r)| r.th.iter().copied())
            .collect()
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
        let mut ropes = rested();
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
        let all: Vec<Key> = ropes
            .0
            .iter()
            .flat_map(|(_, r)| r.push.keys().copied())
            .collect();
        assert!(
            all.iter().any(|k| matches!(k, Key::Part { .. })),
            "the test needs a part contact"
        );
        assert!(
            all.iter().any(|k| matches!(k, Key::Cable { .. })),
            "the test needs a contact between cables"
        );
        gradient_matches(&ropes);
    }

    fn gradient_matches(ropes: &Ropes) {
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(ropes, &s, &o);
        let th = joint_angles(ropes);
        let ev = j.evaluate(&th, &j.lay(&th), true);
        assert!(ev.rows.iter().any(|r| r.d > 0.0), "the test needs contacts");
        let h = RICHARDSON_STEP;
        let mut worst = (0.0_f64, 0, 0.0, 0.0);
        for k in 0..th.len() {
            let num = richardson(h, |x| {
                let mut t = th.clone();
                t[k] += x;
                j.evaluate(&t, &j.lay(&t), false).e
            });
            // Within 1e-5 of itself, past the difference's rounding.
            let err = (num - ev.g[k]).abs() / (1e-5 * num.abs() + floor(ev.e, h));
            if err > worst.0 {
                worst = (err, k, num, ev.g[k]);
            }
        }
        assert!(
            worst.0 <= 1.0,
            "worst gradient error over its allowance {worst:?}"
        );
    }

    /// The pair term is the same with the two cables swapped, and the
    /// joint energy is the same bits each time (one fixed order).
    #[test]
    fn the_pair_term_is_symmetric_and_fixed() {
        // The multipliers are each cable's own, keyed by its pieces, so
        // the plain penalty is the term that must be the same swapped.
        let mut ropes = rested();
        for (_, r) in &mut ropes.0 {
            r.push.clear();
        }
        let s = State::SIX_DOWN;
        let o = obstacles(&s);
        let j = Joint::new(&ropes, &s, &o);
        let th = joint_angles(&ropes);
        let (shapes, _) = j.lay(&th);
        let side = |i: usize| Side {
            rope: j.ropes[i],
            s: &shapes[i],
            at: j.at[i],
            cable: i,
        };
        let mut touching = 0;
        for i in 0..3 {
            for k in i + 1..3 {
                let ab = crate::pair::pair_energy(side(i), side(k));
                let ba = crate::pair::pair_energy(side(k), side(i));
                assert!(
                    (ab - ba).abs() <= 1e-12 * ab.abs().max(f64::MIN_POSITIVE),
                    "pair {i}-{k}: {ab} vs {ba}"
                );
                if ab > 0.0 {
                    touching += 1;
                }
            }
        }
        assert!(touching > 0, "the test needs two cables touching");
        let (a, b) = (
            j.evaluate(&th, &j.lay(&th), true),
            j.evaluate(&th, &j.lay(&th), true),
        );
        assert_eq!(a.e.to_bits(), b.e.to_bits());
        assert!(a
            .g
            .iter()
            .zip(&b.g)
            .all(|(x, y)| x.to_bits() == y.to_bits()));
    }
}
