//! Contact between two cables as one symmetric term counted once (Norm
//! 200 on #3144, 7638130550 and 7645270790): for each piece of cable A and
//! each piece of cable B, the deepest point of one in the other, found
//! exactly ([`crate::deepest`]). The closest points of two convex cores
//! don't depend on which cable is A, so the term is the same with the two
//! swapped, and the three cables share one energy.
//!
//! Each cable is its core swept by a radius: a round cable's centre line,
//! or a flat cable's ribbon (its centre line widened along its width
//! axis), #3144, 7638556349. The depth is the two radii less the distance
//! between the two pieces' cores, squared and weighted by
//! [`CONTACT_WEIGHT`] times the two cables' bend stiffnesses together,
//! wherever it is positive. A pair of pieces counts when either is one of
//! its cable's pieces 1 to n − 3 (the plug pieces of both are left out).
//! The sum runs in one fixed order: A's pieces, then B's.

use crate::cables::{Rope, Shape, POINTS};
use crate::contact::{signed_distance, Body};
use crate::deepest::{deepest, Meet};
use crate::geom::{cross, dot, len, sub};
use crate::rest::{joint, Key, Row, CONTACT_MARGIN_MM, CONTACT_WEIGHT};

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
    pub(crate) g: &'a mut [f64],
    pub(crate) rows: &'a mut Vec<Row>,
}

/// The pair term of cables `a` and `b`, added to `out`; with `full`, its
/// gradient and every pair of pieces within [`CONTACT_MARGIN_MM`] of
/// touching as a row for the Newton step's model. Its multipliers are
/// `a`'s, keyed by `a`'s piece and `b`'s.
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
        let core = a.rope.make.core(a.s, j);
        for jj in 0..n - 1 {
            if !middle.contains(&j) && !middle.contains(&jj) {
                continue;
            }
            // No core point comes within reach of the other piece's core
            // (the distance to its centre line is 1-Lipschitz): an exact
            // cut.
            let line = Body::Capsule { a: pb[jj], b: pb[jj + 1], r: 0.0 };
            let s0 = signed_distance(x0, &line).0;
            let s1 = signed_distance(x1, &line).0;
            if (s0 + s1 - l) / 2.0 > big + CONTACT_MARGIN_MM {
                continue;
            }
            let meet = Meet::Piece { core: b.rope.make.core(b.s, jj), r: rb };
            let deep = deepest(&core, &meet);
            let key = Key::Cable { j: j as u8, other: b.cable as u8, jj: jj as u8 };
            // The depth shifted by the multiplier (the augmented
            // Lagrangian, as for the parts).
            let lam = a.rope.push.get(&key).copied().unwrap_or(0.0);
            let d = deep.depth(ra, &meet) + lam / cw;
            if d > 0.0 {
                *out.e += 0.5 * cw * d * d;
            }
            if !full || d <= -CONTACT_MARGIN_MM {
                continue;
            }
            // The deepest point moves with a's piece j, its nearest point
            // with b's piece jj; the distance changes by their difference
            // along the normal (Danskin).
            let mut jac = Vec::with_capacity(2 * (j + jj));
            for c in 0..2 * j {
                let dy = cross(a.s.axes[c], sub(deep.y, pa[joint(c)]));
                jac.push((a.at + c, -dot(deep.n, dy)));
            }
            for c in 0..2 * jj {
                let dz = cross(b.s.axes[c], sub(deep.z, pb[joint(c)]));
                jac.push((b.at + c, dot(deep.n, dz)));
            }
            if d > 0.0 {
                for &(i, v) in &jac {
                    out.g[i] += cw * d * v;
                }
            }
            out.rows.push(Row { w: cw, d, jac, cable: a.cable, key });
        }
    }
}

/// The pair term's value alone.
#[allow(dead_code)]
pub(crate) fn pair_energy(a: Side, b: Side) -> f64 {
    let mut e = 0.0;
    add_pair(a, b, false, &mut Sink { e: &mut e, g: &mut [], rows: &mut Vec::new() });
    e
}
