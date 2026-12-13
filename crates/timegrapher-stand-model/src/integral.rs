//! A piece's contact penalty integrated over its core (Norm 200 on #3144,
//! 7645564094): (1/L)∫ ψ(d, λ) over the piece, and across it for a flat
//! core. The integral is C¹ in the joint angles, with no deepest point
//! picked, so no slope kink where a piece lies level on a face.
//!
//! The depth at a core point is c − sd, where c is the two radii plus the
//! multiplier's shift λ/w and sd is the point's signed distance to the
//! thing's core ([`crate::deepest::distance`], the one pointwise distance
//! of each feature). Over the core's (t, u) square, sd changes formula
//! only across straight lines: where the nearest point moves from one
//! feature to the next (a segment's ends, a rectangle's sides, a box's
//! faces and edges, and inside a box where the deepest face changes). The
//! square is cut along those lines into cells. In each cell the
//! nearest point moves affinely, so sd is affine (the desk, a box face,
//! inside a box) or the root of a quadratic (an axis, a box edge or
//! corner, another cable's piece).
//! - An affine cell is clipped where the depth starts, and its triangles
//!   are integrated by a rule exact for quadratics: exact, as the
//!   integrand is.
//! - A quadratic cell is integrated across, then along: four Gauss–
//!   Legendre points on each smooth interval, between breakpoints that
//!   are each the root of a quadratic, in closed form: where the depth
//!   starts or stops, where it meets the cell's sides, and the nearest
//!   approach. Across the piece, each interval's ends are eased so the
//!   square-root ends of the depth's extent integrate smoothly.

use crate::deepest::{distance, Core, Meet};
use crate::geom::{add, dot, mul, sub, V3};

/// A point in the core's (t, u) square.
type P2 = [f64; 2];
/// A line in the square: α + β t + γ u = 0.
type Line = [f64; 3];

/// Cells smaller than this share of the square are dropped: small
/// enough that dropping one moves an integral by under 1e-15 of it.
const CELL_FLOOR: f64 = 1e-16;
/// Intervals shorter than this are dropped (as [`CELL_FLOOR`]).
const SPAN_FLOOR: f64 = 1e-16;
/// The finest grading toward an approach, as a share of the interval.
const GRADE_FLOOR: f64 = 1e-9;
/// A quadratic's leading term below this is taken as flat.
const FLAT_FLOOR: f64 = 1e-18;

/// Four-point Gauss–Legendre on 0..1: nodes and weights.
const GAUSS4: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_87, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];

/// Eight-point Gauss–Legendre on 0..1.
const GAUSS8: [(f64, f64); 8] = [
    (0.019855071751231912, 0.05061426814518853),
    (0.10166676129318664, 0.11119051722668721),
    (0.2372337950418355, 0.15685332293894344),
    (0.4082826787521751, 0.18134189168918083),
    (0.5917173212478248, 0.18134189168918083),
    (0.7627662049581645, 0.15685332293894344),
    (0.8983332387068134, 0.11119051722668721),
    (0.9801449282487681, 0.05061426814518853),
];

/// Sixteen-point Gauss–Legendre on 0..1, across a flat core: each
/// interval there ends where the depth's extent does, as a square root,
/// and fewer points let the energy jump as breakpoints come and go.
const GAUSS16: [(f64, f64); 16] = [
    (0.005299532504175031, 0.013576229705877088),
    (0.0277124884633837, 0.031126761969323728),
    (0.06718439880608412, 0.0475792558412463),
    (0.1222977958224985, 0.062314485627767036),
    (0.19106187779867811, 0.07479799440828835),
    (0.2709916111713863, 0.08457825969750132),
    (0.35919822461037054, 0.09130170752246182),
    (0.4524937450811813, 0.09472530522753432),
    (0.5475062549188188, 0.09472530522753432),
    (0.6408017753896295, 0.09130170752246182),
    (0.7290083888286136, 0.08457825969750132),
    (0.8089381222013219, 0.07479799440828835),
    (0.8777022041775016, 0.062314485627767036),
    (0.9328156011939159, 0.0475792558412463),
    (0.9722875115366163, 0.031126761969323728),
    (0.994700467495825, 0.013576229705877088),
];

/// One integration point: its share of the core (the shares of the whole
/// core sum to 1), its depth c − sd, the core point `y`, the thing's
/// nearest point `z` and the distance's slope `n` over `y`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub(crate) q: f64,
    pub(crate) d: f64,
    pub(crate) y: V3,
    pub(crate) z: V3,
    pub(crate) n: V3,
    /// Where `y` is on the core: along (0 to 1) and across (−1 to 1).
    pub(crate) t: f64,
    pub(crate) u: f64,
}

/// The points that integrate max(0, c − sd)² and its slopes over the
/// piece `own` against the thing `m`: only where the depth is positive.
pub(crate) fn integrate(own: &Core, m: &Meet, c: f64) -> Vec<Node> {
    rule(own, m, c, &GAUSS8, &GAUSS16)
}

/// One of a piece's fixed material points ([`material_points`]): its
/// place `k` in the fixed grid, where it is on the core (along and
/// across), the point `y`, the distance's slope `n` there, and its load
/// share q·d (its grid share times its depth).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mat {
    pub(crate) k: usize,
    pub(crate) t: f64,
    pub(crate) u: f64,
    pub(crate) y: V3,
    pub(crate) n: V3,
    pub(crate) p: f64,
}

/// A material point that is not on the fixed grid: the load-weighted mean
/// of a contact too small for any grid point to touch.
pub(crate) const OFF_GRID: usize = usize::MAX;

/// The fixed material points of the piece `own` that the thing `m` loads
/// at depth c − sd: a fixed grid on the core, sixteen Gauss points along
/// and, on a flat core, eight across, the same for every piece and every
/// step, so a grip's anchors belong to material points (Norm 200 on
/// #3144, 7657847097 and its addendum). Where no grid point is loaded but
/// the integral's own points are, their load-weighted mean stands in as
/// one point, [`OFF_GRID`], anchored afresh each step.
pub(crate) fn material_points(own: &Core, m: &Meet, c: f64, nodes: &[Node]) -> Vec<Mat> {
    let flat = own.reach > 0.0;
    let across: &[(f64, f64)] = if flat { &GAUSS8 } else { &[(0.5, 1.0)] };
    let mut out = Vec::new();
    for (i, &(ta, qa)) in GAUSS16.iter().enumerate() {
        for (k, &(xb, qb)) in across.iter().enumerate() {
            let u = if flat { 2.0 * xb - 1.0 } else { 0.0 };
            let y = own.at(ta, u);
            let (sd, _, n) = distance(y, m);
            let d = c - sd;
            if d > 0.0 {
                out.push(Mat {
                    k: i * across.len() + k,
                    t: ta,
                    u,
                    y,
                    n,
                    p: qa * qb * d,
                });
            }
        }
    }
    let p: f64 = nodes.iter().map(|x| x.q * x.d).sum();
    if out.is_empty() && p > 0.0 {
        let mean =
            |f: &dyn Fn(&Node) -> f64| nodes.iter().map(|x| x.q * x.d * f(x)).sum::<f64>() / p;
        let (t, u) = (mean(&|x| x.t), mean(&|x| x.u));
        let n = (0..3).fold([0.0; 3], |acc, i| {
            let mut a = acc;
            a[i] = mean(&|x| x.n[i]);
            a
        });
        let l = dot(n, n).sqrt();
        if l > 0.0 {
            out.push(Mat {
                k: OFF_GRID,
                t,
                u,
                y: own.at(t, u),
                n: mul(n, 1.0 / l),
                p,
            });
        }
    }
    out
}

/// Σ q d² over the points: the integral of the depth squared, summed with
/// Neumaier's compensation, so the sum's rounding does not change with
/// the number of points and the order of the cells. Without it, the
/// rounding of a few thousand terms jumped by a few parts in 1e14 as a
/// breakpoint came or went (Norm 200 on #3144, 7663541859).
pub(crate) fn square_sum(nodes: &[Node]) -> f64 {
    let (mut s, mut comp) = (0.0_f64, 0.0_f64);
    for n in nodes {
        let x = n.q * n.d * n.d;
        let t = s + x;
        comp += if s.abs() >= x.abs() {
            (s - t) + x
        } else {
            (x - t) + s
        };
        s = t;
    }
    s + comp
}

/// Fewer points for the step's model, each a row: four along and four
/// across. The model needs the curvature only roughly; the energy and its
/// slope take [`integrate`]'s.
pub(crate) fn model_points(own: &Core, m: &Meet, c: f64) -> Vec<Node> {
    rule(own, m, c, &GAUSS4, &GAUSS4)
}

fn rule(own: &Core, m: &Meet, c: f64, along: &[(f64, f64)], across: &[(f64, f64)]) -> Vec<Node> {
    let mut out = Vec::new();
    let flat = own.reach > 0.0;
    let area = if flat { 2.0 } else { 1.0 };
    let node = |t: f64, u: f64, q: f64, out: &mut Vec<Node>| {
        let y = own.at(t, u);
        let (sd, z, n) = distance(y, m);
        let d = c - sd;
        if d > 0.0 && q > 0.0 {
            out.push(Node {
                q: q / area,
                d,
                y,
                z,
                n,
                t,
                u,
            });
        }
    };
    let cells = parts(own, m);
    if flat {
        for cell in &cells {
            match shape(own, m, cell) {
                Cell::Affine(sd) => {
                    let part = clip(cell, [c - sd[0], -sd[1], -sd[2]]);
                    if part.len() < 3 {
                        continue;
                    }
                    for k in 1..part.len() - 1 {
                        let (a, b, cc) = (part[0], part[k], part[k + 1]);
                        let w = tri_area(a, b, cc) / 3.0;
                        // Strang and Fix's three interior points: exact for
                        // quadratics.
                        for (x, yv, zv) in [(4.0, 1.0, 1.0), (1.0, 4.0, 1.0), (1.0, 1.0, 4.0)] {
                            let t = (x * a[0] + yv * b[0] + zv * cc[0]) / 6.0;
                            let u = (x * a[1] + yv * b[1] + zv * cc[1]) / 6.0;
                            node(t, u, w, &mut out);
                        }
                    }
                }
                Cell::Quadratic(e) => quadratic_cell(cell, &e, c, along, across, &mut |t, u, w| {
                    node(t, u, w, &mut out)
                }),
            }
        }
    } else {
        for seg in &cells {
            let (t0, t1) = (seg[0][0], seg[1][0]);
            match shape(own, m, seg) {
                Cell::Affine(sd) => {
                    // c − sd ≥ 0 on part of the interval: two Gauss points
                    // there, exact for the cubic it carries.
                    let (d0, d1) = (c - sd[0] - sd[1] * t0, c - sd[0] - sd[1] * t1);
                    let (lo, hi) = if d0 > 0.0 && d1 > 0.0 {
                        (t0, t1)
                    } else if d0 > 0.0 && d1 <= 0.0 {
                        (t0, t0 + (t1 - t0) * d0 / (d0 - d1))
                    } else if d1 > 0.0 && d0 <= 0.0 {
                        (t0 + (t1 - t0) * d0 / (d0 - d1), t1)
                    } else {
                        continue;
                    };
                    let r = 0.5 / 3f64.sqrt();
                    for x in [0.5 - r, 0.5 + r] {
                        node(lo + (hi - lo) * x, 0.0, (hi - lo) / 2.0, &mut out);
                    }
                }
                Cell::Quadratic(e) => {
                    let (a, b, k) = sd2_along(&e, 0.0);
                    for (lo, hi) in support(a, b, k, c, t0, t1) {
                        for &(x, w) in along {
                            node(lo + (hi - lo) * x, 0.0, (hi - lo) * w, &mut out);
                        }
                    }
                }
            }
        }
    }
    out
}

/// The pieces of the piece's (t, u) domain on which the distance to the
/// thing keeps one formula: polygons for a flat piece, spans of t (two
/// corners at u = 0) for a round one.
fn parts(own: &Core, m: &Meet) -> Vec<Vec<[f64; 2]>> {
    let lines = cuts(own, m);
    if own.reach > 0.0 {
        let mut cells = vec![vec![[0.0, -1.0], [1.0, -1.0], [1.0, 1.0], [0.0, 1.0]]];
        for l in &lines {
            let mut next = Vec::with_capacity(cells.len() + 1);
            for cell in cells {
                for side in [1.0, -1.0] {
                    let part = clip(&cell, [side * l[0], side * l[1], side * l[2]]);
                    if part.len() >= 3 && area_of(&part) > CELL_FLOOR {
                        next.push(part);
                    }
                }
            }
            cells = next;
        }
        cells
    } else {
        let mut ts: Vec<f64> = vec![0.0, 1.0];
        for l in &lines {
            if l[1] != 0.0 {
                let t = -l[0] / l[1];
                if t > 0.0 && t < 1.0 {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.windows(2)
            .filter(|w| w[1] - w[0] > SPAN_FLOOR)
            .map(|w| vec![[w[0], 0.0], [w[1], 0.0]])
            .collect()
    }
}

/// The lines across which the distance from the core point y(t, u) to
/// the thing changes formula.
fn cuts(own: &Core, m: &Meet) -> Vec<Line> {
    // An affine function g·y + h of the core point, as a line in (t, u).
    let line = |g: V3, h: f64| -> Line {
        [
            dot(g, own.a) + h,
            dot(g, sub(own.b, own.a)),
            dot(g, mul(own.w, own.reach)),
        ]
    };
    let segment = |p: V3, q: V3| -> Vec<Line> {
        let d = sub(q, p);
        let l2 = dot(d, d);
        if l2 <= 0.0 {
            return Vec::new();
        }
        let g = mul(d, 1.0 / l2);
        vec![line(g, -dot(g, p)), line(g, -dot(g, p) - 1.0)]
    };
    match *m {
        Meet::Desk => Vec::new(),
        Meet::Axis { a, b, .. } => segment(a, b),
        Meet::Piece { core, .. } => {
            let mut out = segment(core.a, core.b);
            if core.reach > 0.0 {
                let g = mul(core.w, 1.0 / core.reach);
                out.push(line(g, -dot(g, core.a) - 1.0));
                out.push(line(g, -dot(g, core.a) + 1.0));
                // Its plane: the distance to its face is |n·(y − a)|.
                let n = crate::geom::cross(sub(core.b, core.a), core.w);
                out.push(line(n, -dot(n, core.a)));
            }
            out
        }
        Meet::Inner { c, axes, half, .. } => {
            // The six face distances ±l_k − h_k: where each is 0, and
            // where any two are equal.
            let f: Vec<Line> = (0..6)
                .map(|i| {
                    let sg = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let g = mul(axes[i / 2], sg);
                    line(g, -dot(g, c) - half[i / 2])
                })
                .collect();
            let mut out = f.clone();
            for i in 0..6 {
                for k in i + 1..6 {
                    out.push([f[i][0] - f[k][0], f[i][1] - f[k][1], f[i][2] - f[k][2]]);
                }
            }
            out
        }
    }
}

/// How the distance behaves in a cell: affine, sd = α + β t + γ u; or
/// the length of an affine vector, sd = |E0 + t Et + u Eu|.
enum Cell {
    Affine([f64; 3]),
    Quadratic([V3; 3]),
}

/// The cell's formula, read from the shared distance at three interior
/// points (the nearest point is affine in a cell, so three fix it).
fn shape(own: &Core, m: &Meet, cell: &[P2]) -> Cell {
    let pts: Vec<P2> = if cell.len() == 2 {
        let (a, b) = (cell[0][0], cell[1][0]);
        [0.25, 0.5, 0.75]
            .iter()
            .map(|x| [a + (b - a) * x, 0.0])
            .collect()
    } else {
        // The cell's largest fan triangle, so the three points are well
        // apart.
        let k = (1..cell.len() - 1)
            .max_by(|&i, &j| {
                tri_area(cell[0], cell[i], cell[i + 1]).total_cmp(&tri_area(
                    cell[0],
                    cell[j],
                    cell[j + 1],
                ))
            })
            .unwrap_or(1);
        let (a, b, c) = (cell[0], cell[k], cell[k + 1]);
        [(4.0, 1.0, 1.0), (1.0, 4.0, 1.0), (1.0, 1.0, 4.0)]
            .iter()
            .map(|(x, y, z)| {
                [
                    (x * a[0] + y * b[0] + z * c[0]) / 6.0,
                    (x * a[1] + y * b[1] + z * c[1]) / 6.0,
                ]
            })
            .collect()
    };
    let at: Vec<(f64, V3, V3)> = pts
        .iter()
        .map(|p| distance(own.at(p[0], p[1]), m))
        .collect();
    let affine = match *m {
        Meet::Desk => true,
        // Inside, or in one face's region (the slope the same at all
        // three points): the nearest point moves in one face's plane.
        Meet::Inner { .. } => at[0].0 <= 0.0 || on_face(&at),
        Meet::Piece { core, .. } if core.reach > 0.0 => on_face(&at),
        _ => false,
    };
    // Solve for the affine maps from the three points.
    let (p0, p1, p2) = (pts[0], pts[1], pts[2]);
    let solve = |v0: f64, v1: f64, v2: f64| -> [f64; 3] {
        if cell.len() == 2 {
            let s = (v2 - v0) / (p2[0] - p0[0]);
            return [v0 - s * p0[0], s, 0.0];
        }
        let (dt1, du1, dv1) = (p1[0] - p0[0], p1[1] - p0[1], v1 - v0);
        let (dt2, du2, dv2) = (p2[0] - p0[0], p2[1] - p0[1], v2 - v0);
        let det = dt1 * du2 - du1 * dt2;
        let bt = (dv1 * du2 - du1 * dv2) / det;
        let bu = (dt1 * dv2 - dv1 * dt2) / det;
        [v0 - bt * p0[0] - bu * p0[1], bt, bu]
    };
    if affine {
        return Cell::Affine(solve(at[0].0, at[1].0, at[2].0));
    }
    // E = y − z, affine per coordinate.
    let cols = [0, 1, 2].map(|k| {
        let g: Vec<f64> = (0..3)
            .map(|i| own.at(pts[i][0], pts[i][1])[k] - at[i].1[k])
            .collect();
        solve(g[0], g[1], g[2])
    });
    Cell::Quadratic([0, 1, 2].map(|r| [0, 1, 2].map(|k| cols[k][r])))
}

/// Whether all three points' slopes agree (one face's region).
fn on_face(at: &[(f64, V3, V3)]) -> bool {
    at.iter().all(|x| dot(x.2, at[0].2) > 1.0 - 1e-12)
}

/// sd² along u = `u` as a t² + b t + k.
fn sd2_along(e: &[V3; 3], u: f64) -> (f64, f64, f64) {
    let e0 = add(e[0], mul(e[2], u));
    (dot(e[1], e[1]), 2.0 * dot(e[1], e0), dot(e0, e0))
}

/// The intervals of t0..t1 where sd² = a t² + b t + k < c², split at the
/// nearest approach.
fn support(a: f64, b: f64, k: f64, c: f64, t0: f64, t1: f64) -> Vec<(f64, f64)> {
    let mut ts = vec![t0, t1];
    let mut add_root = |t: f64| {
        if t > t0 && t < t1 {
            ts.push(t);
        }
    };
    let k2 = k - c * c;
    if a > FLAT_FLOOR {
        let mid = -b / (2.0 * a);
        add_root(mid);
        for t in graded(t0, t1, mid, ((k - b * b / (4.0 * a)).max(0.0) / a).sqrt()) {
            add_root(t);
        }
        let disc = b * b - 4.0 * a * k2;
        if disc >= 0.0 {
            let r = disc.sqrt();
            // The two roots without cancellation.
            let q = -0.5 * (b + if b >= 0.0 { r } else { -r });
            if q != 0.0 {
                add_root(q / a);
                add_root(k2 / q);
            }
        }
    } else if b != 0.0 {
        add_root(-k2 / b);
    }
    ts.sort_by(f64::total_cmp);
    let mut out = Vec::new();
    for w in ts.windows(2) {
        let (lo, hi) = (w[0], w[1]);
        if hi - lo <= SPAN_FLOOR {
            continue;
        }
        let mid = (lo + hi) / 2.0;
        if (a * mid + b) * mid + k < c * c {
            out.push((lo, hi));
        }
    }
    out
}

/// A quadratic cell: across (u) between breakpoints, each interval's ends
/// eased; along (t), the cell's slice split by [`support`].
fn quadratic_cell(
    cell: &[P2],
    e: &[V3; 3],
    c: f64,
    along_rule: &[(f64, f64)],
    across: &[(f64, f64)],
    take: &mut impl FnMut(f64, f64, f64),
) {
    let (umin, umax) = cell
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[1]), hi.max(p[1]))
        });
    let mut us: Vec<f64> = cell.iter().map(|p| p[1]).collect();
    let mut push = |u: f64| {
        if u > umin && u < umax {
            us.push(u);
        }
    };
    // Where the depth's extent across ends: the least sd² along t, a
    // quadratic in u, reaches c².
    let et2 = dot(e[1], e[1]);
    let perp = |v: V3| {
        if et2 > FLAT_FLOOR {
            sub(v, mul(e[1], dot(v, e[1]) / et2))
        } else {
            v
        }
    };
    let (p0, pu) = (perp(e[0]), perp(e[2]));
    for r in roots(dot(pu, pu), 2.0 * dot(p0, pu), dot(p0, p0) - c * c) {
        push(r);
    }
    // And the nearest approach across, where the depth may peak sharply.
    let pu2 = dot(pu, pu);
    if pu2 > FLAT_FLOOR {
        let mid = -dot(p0, pu) / pu2;
        push(mid);
        for u in graded(
            umin,
            umax,
            mid,
            ((dot(p0, p0) - dot(p0, pu) * dot(p0, pu) / pu2).max(0.0) / pu2).sqrt(),
        ) {
            push(u);
        }
    }
    // Where the depth's edge meets the cell's sides.
    for k in 0..cell.len() {
        let (a, b) = (cell[k], cell[(k + 1) % cell.len()]);
        let base = add(add(e[0], mul(e[1], a[0])), mul(e[2], a[1]));
        let dir = add(mul(e[1], b[0] - a[0]), mul(e[2], b[1] - a[1]));
        for s in roots(dot(dir, dir), 2.0 * dot(base, dir), dot(base, base) - c * c) {
            if (0.0..=1.0).contains(&s) {
                push(a[1] + (b[1] - a[1]) * s);
            }
        }
    }
    us.sort_by(f64::total_cmp);
    us.dedup();
    for w in us.windows(2) {
        let (u0, u1) = (w[0], w[1]);
        if u1 - u0 <= SPAN_FLOOR {
            continue;
        }
        for &(s, ws) in across {
            // Eased: u = u0 + (u1 − u0)(3s² − 2s³).
            let u = u0 + (u1 - u0) * s * s * (3.0 - 2.0 * s);
            let du = (u1 - u0) * 6.0 * s * (1.0 - s) * ws;
            let Some((t0, t1)) = slice(cell, u) else {
                continue;
            };
            let (a, b, k) = sd2_along(e, u);
            for (lo, hi) in support(a, b, k, c, t0, t1) {
                for &(x, w) in along_rule {
                    take(lo + (hi - lo) * x, u, du * (hi - lo) * w);
                }
            }
        }
    }
}

/// Breakpoints graded toward a near approach at `mid` (the cores pass
/// within `delta`, in the line's own units, of crossing, so the integrand
/// is nearly a corner there): marching out from `mid`, each interval no
/// longer than half its distance from that near corner, so four Gauss
/// points on each stay accurate. Only those inside lo..hi are kept.
fn graded(lo: f64, hi: f64, mid: f64, delta: f64) -> Vec<f64> {
    let span = hi - lo;
    let delta = delta.max(GRADE_FLOOR * span);
    let mut out = Vec::new();
    for dir in [-1.0, 1.0] {
        let mut x = 0.0_f64;
        // Out to the far end of lo..hi from mid.
        let far = if dir > 0.0 { hi - mid } else { mid - lo };
        while x < far {
            x += 0.5 * (x * x + delta * delta).sqrt();
            let t = mid + dir * x;
            if t > lo && t < hi {
                out.push(t);
            }
        }
    }
    out
}

/// The real roots of a x² + b x + k.
fn roots(a: f64, b: f64, k: f64) -> Vec<f64> {
    if a.abs() <= FLAT_FLOOR {
        return if b != 0.0 { vec![-k / b] } else { Vec::new() };
    }
    let disc = b * b - 4.0 * a * k;
    if disc < 0.0 {
        return Vec::new();
    }
    let r = disc.sqrt();
    let q = -0.5 * (b + if b >= 0.0 { r } else { -r });
    if q == 0.0 {
        return vec![0.0];
    }
    vec![q / a, k / q]
}

/// The t extent of the convex cell at u.
fn slice(cell: &[P2], u: f64) -> Option<(f64, f64)> {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..cell.len() {
        let (a, b) = (cell[k], cell[(k + 1) % cell.len()]);
        if (a[1] - u) * (b[1] - u) <= 0.0 && a[1] != b[1] {
            let t = a[0] + (b[0] - a[0]) * (u - a[1]) / (b[1] - a[1]);
            lo = lo.min(t);
            hi = hi.max(t);
        }
    }
    (hi > lo).then_some((lo, hi))
}

/// The convex polygon's part where α + β t + γ u ≥ 0.
fn clip(poly: &[P2], l: Line) -> Vec<P2> {
    let f = |p: P2| l[0] + l[1] * p[0] + l[2] * p[1];
    let mut out = Vec::with_capacity(poly.len() + 1);
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let (fa, fb) = (f(a), f(b));
        if fa >= 0.0 {
            out.push(a);
        }
        if (fa >= 0.0) != (fb >= 0.0) {
            let s = fa / (fa - fb);
            out.push([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]);
        }
    }
    out
}

fn tri_area(a: P2, b: P2, c: P2) -> f64 {
    ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
}

fn area_of(p: &[P2]) -> f64 {
    (1..p.len() - 1)
        .map(|k| tri_area(p[0], p[k], p[k + 1]))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{cross, len};

    fn spread(seed: &mut u64) -> f64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }

    fn v3(seed: &mut u64, k: f64) -> V3 {
        [spread(seed) * k, spread(seed) * k, spread(seed) * k]
    }

    fn core(seed: &mut u64, flat: bool) -> Core {
        let a = v3(seed, 3.0);
        let b = add(a, v3(seed, 4.0));
        let w0 = cross(sub(b, a), v3(seed, 1.0));
        Core {
            a,
            b,
            w: mul(w0, 1.0 / len(w0)),
            reach: if flat { 2.0 } else { 0.0 },
        }
    }

    fn meets(seed: &mut u64) -> Vec<Meet> {
        let e0 = v3(seed, 1.0);
        let ex = mul(e0, 1.0 / len(e0));
        let t0 = cross(ex, v3(seed, 1.0));
        let ey = mul(t0, 1.0 / len(t0));
        vec![
            Meet::Desk,
            Meet::Axis {
                a: v3(seed, 6.0),
                b: v3(seed, 6.0),
                r: 1.0,
            },
            Meet::Inner {
                c: v3(seed, 4.0),
                axes: [ex, ey, cross(ex, ey)],
                half: [2.0, 1.5, 3.0],
                r: 1.0,
            },
            Meet::Piece {
                core: core(seed, false),
                r: 1.0,
            },
            Meet::Piece {
                core: core(seed, true),
                r: 1.0,
            },
        ]
    }

    /// Simpson's rule on `n` + 1 points of 0..1 (n even).
    fn simpson(n: usize, f: impl Fn(f64) -> f64) -> f64 {
        let h = 1.0 / n as f64;
        let mut s = f(0.0) + f(1.0);
        for i in 1..n {
            s += f(i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
        }
        s * h / 3.0
    }

    /// The oracle: max(0, c − sd)² by Simpson on 2001 points along the
    /// piece (and across, for a flat core), averaged over the core, and
    /// its own error, estimated against 1001 points. Where two cores
    /// cross, the integrand has a corner, and 2001 points alone can't
    /// reach 1e-6.
    fn oracle(own: &Core, m: &Meet, c: f64) -> (f64, f64) {
        let at = |n: usize| {
            let line = |u: f64| {
                simpson(n, |t| {
                    let d = c - distance(own.at(t, u), m).0;
                    if d > 0.0 {
                        d * d
                    } else {
                        0.0
                    }
                })
            };
            if own.reach > 0.0 {
                simpson(n, |s| line(2.0 * s - 1.0))
            } else {
                line(0.0)
            }
        };
        let (fine, coarse) = (at(2000), at(1000));
        (fine, (fine - coarse).abs())
    }

    fn integral(own: &Core, m: &Meet, c: f64) -> f64 {
        square_sum(&integrate(own, m, c))
    }

    /// Each integral matches the 2001-point oracle within 1e-6 relative,
    /// beyond the oracle's own error (Norm 200, 7645564094, item 3).
    #[test]
    fn each_integral_matches_the_oracle() {
        let mut seed = 3;
        let mut worst = (0.0_f64, String::new());
        let mut touching = 0;
        for case in 0..24 {
            let own = core(&mut seed, case % 2 == 0);
            for m in meets(&mut seed) {
                let c = 1.5;
                let (want, slack) = oracle(&own, &m, c);
                if want <= 1e-6 {
                    continue;
                }
                // The oracle's own error estimate stays small, so the slack
                // it grants is small too (Norm 200, 7646034807).
                assert!(
                    slack < 1e-4 * want,
                    "case {case} {m:?}: the oracle's estimate {slack} of {want}"
                );
                touching += 1;
                let got = integral(&own, &m, c);
                let err = ((got - want).abs() - slack).max(0.0) / want;
                if err > worst.0 {
                    worst = (
                        err,
                        format!("case {case} {m:?}: {got} vs {want} own {own:?}"),
                    );
                }
            }
        }
        assert!(touching > 40, "only {touching} touching");
        assert!(worst.0 <= 1e-6, "worst {worst:?}");
    }

    /// The integral's slope as the piece moves is Σ q·2d·(−n) (the depth
    /// is 0 where it starts, so the moving limits add nothing): each
    /// against a central difference, the piece moved 1e-4 along x, y and
    /// z, within 1e-5 of the larger of the slope and the integral (the
    /// difference's own truncation and the rule's rounding both stay
    /// below that).
    #[test]
    fn the_integrals_slope_is_its_points() {
        let mut seed = 5;
        let h = 1e-4;
        let mut worst = (0.0_f64, String::new());
        for case in 0..24 {
            let own = core(&mut seed, case % 2 == 0);
            for m in meets(&mut seed) {
                let c = 1.5;
                let nodes = integrate(&own, &m, c);
                let base: f64 = nodes.iter().map(|n| n.q * n.d * n.d).sum();
                if base <= 1e-6 {
                    continue;
                }
                for k in 0..3 {
                    let mut e = [0.0; 3];
                    e[k] = h;
                    let moved = |sg: f64| Core {
                        a: add(own.a, mul(e, sg)),
                        b: add(own.b, mul(e, sg)),
                        ..own
                    };
                    let num =
                        (integral(&moved(1.0), &m, c) - integral(&moved(-1.0), &m, c)) / (2.0 * h);
                    let mine: f64 = nodes.iter().map(|n| -2.0 * n.q * n.d * n.n[k]).sum();
                    let err = (num - mine).abs() / num.abs().max(base);
                    if err > worst.0 {
                        worst = (err, format!("case {case} {m:?} axis {k}: {mine} vs {num}"));
                    }
                }
            }
        }
        assert!(worst.0 <= 1e-5, "worst {worst:?}");
    }

    /// The integral is smooth as the piece moves, so the solver's fine
    /// energy tests can read it: the second difference scales as h², and
    /// what doesn't (breakpoints coming and going) stays under 1e-8 of
    /// the integral.
    #[test]
    fn the_integral_is_smooth_as_the_piece_moves() {
        let mut seed = 9;
        let mut worst = 0.0_f64;
        for case in 0..24 {
            let own = core(&mut seed, case % 2 == 0);
            for m in meets(&mut seed) {
                let f = |x: f64| {
                    integral(
                        &Core {
                            a: add(own.a, [x, 0.0, 0.0]),
                            b: add(own.b, [x, 0.0, 0.0]),
                            ..own
                        },
                        &m,
                        1.5,
                    )
                };
                let base = f(0.0);
                if base < 1e-6 {
                    continue;
                }
                for i in 0..40 {
                    let x = i as f64 * 3.1e-5;
                    let d2 = |h: f64| f(x + h) - 2.0 * f(x) + f(x - h);
                    worst = worst.max((d2(2e-5) - 4.0 * d2(1e-5)).abs() / base);
                }
            }
        }
        assert!(worst <= 1e-8, "worst {worst:e}");
    }

    /// Where a breakpoint of the rule appears or goes (the cells or their
    /// breakpoints change), the integral does not jump: over each change
    /// found along a move of the piece, pinned down to a few ulps, the two
    /// sides differ by at most 1e-14 × max(|I|, 1) of that integral I
    /// (Norm 200 on #3144, 7663541859: with the contact share s ≤ 10, a
    /// jump moves the whole energy by at most 1e-13 of it). Reached by
    /// summing with compensation and dropping only cells under 1e-16.
    #[test]
    fn a_breakpoint_coming_or_going_does_not_jump() {
        let mut seed = 13;
        let (mut changes, mut worst) = (0, 0.0_f64);
        for case in 0..12 {
            let own = core(&mut seed, case % 2 == 0);
            let dir = v3(&mut seed, 1.0);
            for m in meets(&mut seed) {
                let at = |x: f64| Core {
                    a: add(own.a, mul(dir, x)),
                    b: add(own.b, mul(dir, x)),
                    ..own
                };
                let count = |x: f64| parts(&at(x), &m).len();
                let f = |x: f64| integral(&at(x), &m, 1.5);
                let n = 100;
                let counts: Vec<usize> =
                    (0..=n).map(|i| count(i as f64 / n as f64 - 0.5)).collect();
                for i in 0..n {
                    let (mut lo, mut hi) =
                        (i as f64 / n as f64 - 0.5, (i + 1) as f64 / n as f64 - 0.5);
                    let (clo, chi) = (counts[i], counts[i + 1]);
                    if clo == chi {
                        continue;
                    }
                    for _ in 0..60 {
                        let mid = 0.5 * (lo + hi);
                        if count(mid) == clo {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    changes += 1;
                    let (elo, ehi) = (f(lo), f(hi));
                    worst = worst.max((ehi - elo).abs() / elo.abs().max(1.0));
                }
            }
        }
        assert!(changes > 10, "only {changes} changes found");
        assert!(worst <= 1e-14, "worst jump {worst:e} of max(|I|, 1)");
    }

    /// The worst case of the oracle check (a round core against a flat
    /// piece, two cores crossing), against Simpson on 2 × 10⁷ points: the
    /// rule agrees to 12 digits (Norm 200, 7646034807). Long: run with
    /// `--ignored` in release.
    #[test]
    #[ignore = "long (2 × 10⁷ points): run with --ignored in release"]
    fn the_worst_case_agrees_to_twelve_digits() {
        let own = Core {
            a: [-2.695720124587311, -1.356181810738253, 0.47078149392820445],
            b: [0.4070330111405607, 2.4798963306766533, 0.497746549225736],
            w: [0.0; 3],
            reach: 0.0,
        };
        let m = Meet::Piece {
            core: Core {
                a: [-1.4554211885921757, 0.6072818739639023, 1.4006706329250378],
                b: [0.3434919872658535, -0.6211898379804366, -2.083406314123317],
                w: [0.5629867775455758, -0.6441446198335906, 0.5178065247254879],
                reach: 2.0,
            },
            r: 1.0,
        };
        let c = 1.5;
        let want = simpson(20_000_000, |t| {
            let d = c - distance(own.at(t, 0.0), &m).0;
            if d > 0.0 {
                d * d
            } else {
                0.0
            }
        });
        let got = integral(&own, &m, c);
        assert!((got - want).abs() <= 1e-12 * want, "{got} against {want}");
    }
}
