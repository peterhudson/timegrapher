//! Contact between two cables as one symmetric term counted once (Norm
//! 200 on #3144, 7638130550, 7645270790 and 7645564094): for each piece
//! of cable A and each piece of cable B, the penalty integrated over A's
//! core against B's piece and over B's core against A's piece, half each,
//! so the term is the same with the two swapped and the three cables
//! share one energy ([`crate::integral`]).
//!
//! Each cable is its core swept by a radius: a round cable's centre line,
//! or a flat cable's ribbon (its centre line widened along its width
//! axis), #3144, 7638556349. The depth is the two radii less the distance
//! from a core point to the other piece's core, weighted by
//! [`CONTACT_WEIGHT`] times the two cables' bend stiffnesses together. A
//! pair of pieces counts when either is one of its cable's pieces 1 to
//! n − 3 (the plug pieces of both are left out). Its multiplier and its
//! exact deepest depth ([`crate::deepest`]) are one per pair of pieces.
//! The sum runs in one fixed order: A's pieces, then B's.

use crate::cables::{Rope, Shape, POINTS};
use crate::contact::{signed_distance, Body};
use crate::deepest::{deepest, Meet};
use crate::friction::{Seed, Thing};
use crate::geom::{add, cross, dot, len, mul, sub, V3};
use crate::integral::{integrate, material_points, model_points, Node};
use crate::rest::{
    node_curvature, pair_curvature, Deepest, Key, Mover, Row, CONTACT_MARGIN_MM, CONTACT_WEIGHT,
};

/// One cable of the pair: the cable, its shape and where its angles start
/// among the joint solve's.
#[derive(Clone, Copy)]
pub(crate) struct Side<'a> {
    pub(crate) rope: &'a Rope,
    pub(crate) s: &'a Shape,
    pub(crate) at: usize,
    /// Its place in the joint solve.
    pub(crate) cable: usize,
}

/// Where the pair's energy, gradient and contact rows go (all but the
/// energy only when asked for). Its step matrix is the rows' w·J Jᵀ, which
/// the Newton model adds (Norm 200 on #3144, 7642675603).
pub(crate) struct Sink<'a> {
    pub(crate) e: &'a mut f64,
    /// The contact integrals' share of `e`, as [`crate::rest::Eval`]'s.
    pub(crate) contact: &'a mut f64,
    pub(crate) g: &'a mut [f64],
    pub(crate) hx: &'a mut [f64],
    pub(crate) m: usize,
    pub(crate) rows: &'a mut Vec<Row>,
    pub(crate) deep: &'a mut Vec<Deepest>,
    /// Every contact point, when asked ([`crate::friction`]).
    pub(crate) seeds: Option<&'a mut Vec<Seed>>,
}

/// The pair term of cables `a` and `b`, added to `out`; with `full`, its
/// gradient and its integration points as rows for the Newton step's
/// model (or, for a pair of pieces within [`CONTACT_MARGIN_MM`] of
/// touching but not in touch, one row at the exact deepest point). Its
/// multipliers are `a`'s, keyed by `a`'s piece and `b`'s.
pub(crate) fn add_pair(a: Side, b: Side, full: bool, out: &mut Sink) {
    let n = POINTS;
    let (pa, pb) = (&a.s.p, &b.s.p);
    let big = a.rope.make.width / 2.0 + b.rope.make.width / 2.0;
    let (ra, rb) = (a.rope.make.radius(), b.rope.make.radius());
    let cw = (a.rope.kb + b.rope.kb) * CONTACT_WEIGHT;
    let middle = 1..=n - 3;
    for j in 0..n - 1 {
        let (x0, x1) = (pa[j], pa[j + 1]);
        let l = len(sub(x1, x0));
        let core_a = a.rope.make.core(a.s, j);
        for jj in 0..n - 1 {
            if !middle.contains(&j) && !middle.contains(&jj) {
                continue;
            }
            let key = Key::Cable {
                j: j as u8,
                other: b.cable as u8,
                jj: jj as u8,
            };
            let shift = a.rope.push.get(&key).copied().unwrap_or(0.0) / cw;
            // No core point comes within reach of the other piece's core
            // (the distance to its centre line is 1-Lipschitz): an exact
            // cut.
            let line = Body::Capsule {
                a: pb[jj],
                b: pb[jj + 1],
                r: 0.0,
            };
            let s0 = signed_distance(x0, &line).0;
            let s1 = signed_distance(x1, &line).0;
            if (s0 + s1 - l) / 2.0 > big + CONTACT_MARGIN_MM + shift {
                continue;
            }
            let core_b = b.rope.make.core(b.s, jj);
            let (on_b, on_a) = (
                Meet::Piece {
                    core: core_b,
                    r: rb,
                },
                Meet::Piece {
                    core: core_a,
                    r: ra,
                },
            );
            let deep = deepest(&core_a, &on_b);
            let d_max = deep.depth(ra, &on_b);
            if d_max + shift <= -CONTACT_MARGIN_MM {
                continue;
            }
            out.deep.push(Deepest {
                cable: a.cable,
                key,
                w: cw,
                d: d_max,
            });
            let c = ra + rb + shift;
            // Half over a's core (points y on a, z on b), half over b's.
            let halves = [
                (a, b, j, jj, integrate(&core_a, &on_b, c)),
                (b, a, jj, j, integrate(&core_b, &on_a, c)),
            ];
            for (h, (on, other, k, kk, nodes)) in halves.iter().enumerate() {
                let half = 0.25 * cw * nodes.iter().map(|x| x.q * x.d * x.d).sum::<f64>();
                *out.e += half;
                *out.contact += half;
                if let Some(seeds) = out.seeds.as_deref_mut() {
                    let (core, meet) = if h == 0 {
                        (&core_a, &on_b)
                    } else {
                        (&core_b, &on_a)
                    };
                    seeds.push(Seed {
                        cable: on.cable,
                        piece: *k,
                        load: 0.5 * cw * nodes.iter().map(|x| x.q * x.d).sum::<f64>(),
                        w: cw * on.rope.seg,
                        points: material_points(core, meet, c, nodes),
                        thing: Thing::Cable {
                            cable: other.cable,
                            piece: *kk,
                        },
                    });
                }
            }
            if !full {
                continue;
            }
            for (on, other, k, kk, nodes) in &halves {
                add_half(on, other, *k, *kk, nodes, cw, c, a.cable, out);
            }
            if halves.iter().all(|h| h.4.is_empty()) {
                out.rows.push(Row {
                    w: cw,
                    d: d_max + shift,
                    jac: slopes(&a, j, deep.y, &b, jj, deep.z, deep.n),
                    coarse: false,
                    cable: a.cable,
                });
            }
        }
    }
}

/// One half of a pair of pieces, scored over `on`'s piece `k` against
/// `other`'s piece `kk` (its nodes `nodes`, the radii and shift together
/// `c`), with weight ½ `cw`: its slope over both cables; its exact part,
/// the nodes' own w q Jᵀ J and their force over the point's second change
/// as seen from the other piece; and the coarse rule's points as rows for
/// the step matrix.
#[allow(clippy::too_many_arguments)]
fn add_half(
    on: &Side,
    other: &Side,
    k: usize,
    kk: usize,
    nodes: &[Node],
    cw: f64,
    c: f64,
    cable: usize,
    out: &mut Sink,
) {
    // F = Σ q d n, Ty = Σ q d (y × n), Tz = Σ q d (z × n).
    let (mut f, mut ty, mut tz) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for x in nodes {
        let w = x.q * x.d;
        f = add(f, mul(x.n, w));
        ty = add(ty, mul(cross(x.y, x.n), w));
        tz = add(tz, mul(cross(x.z, x.n), w));
    }
    for q in 0..on.s.upto(k) {
        let arm = sub(ty, cross(on.s.p[on.s.joint(q)], f));
        out.g[on.at + q] -= 0.5 * cw * dot(on.s.axes[q], arm);
    }
    for q in 0..other.s.upto(kk) {
        let arm = sub(tz, cross(other.s.p[other.s.joint(q)], f));
        out.g[other.at + q] += 0.5 * cw * dot(other.s.axes[q], arm);
    }
    let movers = [
        Mover {
            s: on.s,
            at: on.at,
            top: on.s.upto(k),
            sign: -1.0,
            z: false,
        },
        Mover {
            s: other.s,
            at: other.at,
            top: other.s.upto(kk),
            sign: 1.0,
            z: true,
        },
    ];
    node_curvature(out.hx, out.m, 0.5 * cw, &movers, nodes);
    let them = Meet::Piece {
        core: other.rope.make.core(other.s, kk),
        r: other.rope.make.radius(),
    };
    pair_curvature(
        out.hx,
        out.m,
        0.5 * cw,
        (on.s, on.at, on.s.upto(k)),
        (other.s, other.at, other.s.upto(kk)),
        &them,
        nodes,
    );
    for x in model_points(&on.rope.make.core(on.s, k), &them, c) {
        out.rows.push(Row {
            w: 0.5 * cw * x.q,
            d: x.d,
            jac: slopes(on, k, x.y, other, kk, x.z, x.n),
            coarse: true,
            cable,
        });
    }
}

/// The depth's slope over both cables' angles at a point `y` on `on`'s
/// piece `k` whose nearest point is `z` on `other`'s piece `kk`, normal
/// `nn` toward `y`: `y` moves with its piece, `z` with its own, and the
/// distance changes by their difference along the normal (Danskin).
fn slopes(on: &Side, k: usize, y: V3, other: &Side, kk: usize, z: V3, nn: V3) -> Vec<(usize, f64)> {
    let mut jac = Vec::with_capacity(on.s.upto(k) + other.s.upto(kk));
    for c in 0..on.s.upto(k) {
        let dy = cross(on.s.axes[c], sub(y, on.s.p[on.s.joint(c)]));
        jac.push((on.at + c, -dot(nn, dy)));
    }
    for c in 0..other.s.upto(kk) {
        let dz = cross(other.s.axes[c], sub(z, other.s.p[other.s.joint(c)]));
        jac.push((other.at + c, dot(nn, dz)));
    }
    jac
}

/// The pair term's value alone.
#[allow(dead_code)]
pub(crate) fn pair_energy(a: Side, b: Side) -> f64 {
    let mut e = 0.0;
    add_pair(
        a,
        b,
        false,
        &mut Sink {
            e: &mut e,
            contact: &mut 0.0,
            g: &mut [],
            hx: &mut [],
            m: 0,
            rows: &mut Vec::new(),
            deep: &mut Vec::new(),
            seeds: None,
        },
    );
    e
}
