//! Contact between two cables as one symmetric term (Norm 200 on #3144,
//! 7638130550): the [`SAMPLES`] fixed points of each piece of cable A
//! scored against cable B's pieces, and those of B against A's, in one
//! term that depends on both cables' angles. Swapping the two cables gives
//! the same value, so the three cables share one energy.
//!
//! Each cable is its core swept by a radius: a round cable's centre line,
//! or a flat cable's ribbon (its centre line widened along its width axis),
//! #3144, 7638556349. A core point scored against a piece of the other
//! cable: the two radii less the point's distance to the piece's core (a
//! segment, or a rectangle for a flat piece); squared and weighted by the
//! scored cable's [`CONTACT_WEIGHT`] times its bend stiffness, wherever it
//! is positive. Distances to convex sets are C¹ outside them, so the term
//! is C¹. The sum runs in one fixed order: A's pieces, then B's pieces,
//! then A's core points; then the same from B.

use crate::cables::{Rope, Shape, POINTS};
use crate::contact::{signed_distance, Body};
use crate::geom::{add, cross, dot, len, mul, sub};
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

/// One core point near the other cable's piece, as the scan hands it on.
struct Touch<'a> {
    d: f64,
    /// The depth's slope (index, value).
    jac: &'a [(usize, f64)],
    /// The point: `a`'s piece `j`, core point `k`, against `b`'s piece `jj`.
    j: usize,
    k: usize,
    jj: usize,
}

/// The pair term of cables `a` and `b`, added to `out`; with `full`, its
/// gradient and every point within [`CONTACT_MARGIN_MM`] of touching as a
/// row for the Newton step's model.
pub(crate) fn add_pair(a: Side, b: Side, full: bool, out: &mut Sink) {
    one_way(a, b, full, out);
    one_way(b, a, full, out);
}

/// The pair term's value alone.
#[allow(dead_code)]
pub(crate) fn pair_energy(a: Side, b: Side) -> f64 {
    let mut e = 0.0;
    add_pair(a, b, false, &mut Sink { e: &mut e, g: &mut [], rows: &mut Vec::new() });
    e
}

fn one_way(a: Side, b: Side, full: bool, out: &mut Sink) {
    let cw = a.rope.kb * CONTACT_WEIGHT;
    scan(a, b, full, &mut |t: Touch| {
        if t.d > 0.0 {
            *out.e += 0.5 * cw * t.d * t.d;
            for &(i, v) in t.jac {
                out.g[i] += cw * t.d * v;
            }
        }
        if !full {
            return;
        }
        out.rows.push(Row { w: cw, d: t.d, jac: t.jac.to_vec(), cable: a.cable, key: key(&b, t.j, t.k, t.jj) });
    });
}

/// The multiplier's key of `a`'s piece `j`, core point `k`, against `b`'s
/// piece `jj`.
fn key(b: &Side, j: usize, k: usize, jj: usize) -> Key {
    Key::Cable { j: j as u8, k: k as u8, other: b.cable as u8, jj: jj as u8 }
}

/// Below this distance, mm, the normal is not defined: straight up.
const NORMAL_FLOOR: f64 = 1e-12;

/// Each depth of `a`'s core points in `b`'s pieces, handed to `take` with
/// (when `full`) its Jacobian over both cables' angles: the positive ones,
/// and with `full` those within [`CONTACT_MARGIN_MM`] of touching.
fn scan(a: Side, b: Side, full: bool, take: &mut impl FnMut(Touch)) {
    let n = POINTS;
    let (pa, pb) = (&a.s.p, &b.s.p);
    let big = a.rope.make.width / 2.0 + b.rope.make.width / 2.0;
    let rr = a.rope.radius() + b.rope.radius();
    let reach = b.rope.reach();
    let mut jac: Vec<(usize, f64)> = Vec::new();
    for j in 1..=n - 3 {
        let (x0, x1) = (pa[j], pa[j + 1]);
        let l = len(sub(x1, x0));
        for jj in 0..n - 1 {
            let (p, q) = (pb[jj], pb[jj + 1]);
            // No core point comes within reach of the piece's core (the
            // distance to its centre line is 1-Lipschitz): an exact cut.
            let line = Body::Capsule { a: p, b: q, r: 0.0 };
            let s0 = signed_distance(x0, &line).0;
            let s1 = signed_distance(x1, &line).0;
            if (s0 + s1 - l) / 2.0 > big + CONTACT_MARGIN_MM {
                continue;
            }
            let (ab, w) = (sub(q, p), b.s.frames[jj][0]);
            let l2 = dot(ab, ab);
            for (k, y) in a.rope.core(a.s, j).enumerate() {
                // The nearest point of the piece's core: along the piece
                // and across its width, each clamped (the two are square).
                let py = sub(y, p);
                let u0 = if l2 > 0.0 { dot(py, ab) / l2 } else { 0.0 };
                let v0 = if reach > 0.0 { dot(py, w) / reach } else { 0.0 };
                let (u, v) = (u0.clamp(0.0, 1.0), v0.clamp(-1.0, 1.0));
                let z = add(add(p, mul(ab, u)), mul(w, v * reach));
                let gap = sub(y, z);
                let dist = len(gap);
                // The depth shifted by the point's multiplier (the
                // augmented Lagrangian, as for the parts).
                let lam = a.rope.push.get(&key(&b, j, k, jj)).copied().unwrap_or(0.0);
                let d = rr - dist + lam / (a.rope.kb * CONTACT_WEIGHT);
                if d <= 0.0 && !(full && d > -CONTACT_MARGIN_MM) {
                    continue;
                }
                jac.clear();
                let nn = if dist > NORMAL_FLOOR { mul(gap, 1.0 / dist) } else { [0.0, 0.0, 1.0] };
                if full {
                    // The point moves with a's piece j, the nearest point
                    // with b's piece jj; the distance changes by their
                    // difference along the normal.
                    for c in 0..2 * j {
                        let dy = cross(a.s.axes[c], sub(y, pa[joint(c)]));
                        jac.push((a.at + c, -dot(nn, dy)));
                    }
                    for c in 0..2 * jj {
                        let dz = cross(b.s.axes[c], sub(z, pb[joint(c)]));
                        jac.push((b.at + c, dot(nn, dz)));
                    }
                }
                take(Touch { d, jac: &jac, j, k, jj });
            }
        }
    }
}
