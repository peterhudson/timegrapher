//! Each piece's deepest point, found exactly (Norm 200 on #3144,
//! 7645270790). One function, used by the rest solver, the sweep's depth
//! check and the augmented Lagrangian's stop.
//!
//! A piece of cable is its core swept by a radius. The core is a segment
//! for a round cable, or a rectangle for a flat one: the centre line
//! widened along the width axis by the flat part of the width. A thing the
//! piece can meet is a core and a radius too: the desk (a plane), a
//! capsule (its axis), a box (the box shrunk by its edge rounding), or
//! another cable's piece. The depth is the two radii less the signed
//! distance between the two cores, taken where the cores come closest.
//!
//! Both cores are convex, so the closest points lie on a pair of their
//! features. The distance is found in closed form over every pair that can
//! hold it: segment to segment, point to box, point to rectangle, and a
//! segment through a rectangle. Where a core enters a box's inner box, the
//! depth is the deepest point of the core in it: the least over the core
//! of the largest face distance, a small linear programme solved exactly
//! by its vertices; its slope comes from the programme's dual weights. No
//! search runs, so no iteration cap is needed.
//!
//! Where several points tie, the one nearest the piece's first end is
//! taken, then the one nearest the first side of its width.

use crate::geom::{add, cross, dot, len, mul, segment_params, sub, V3};

/// Distances this close are a tie, mm.
const TIE_MM: f64 = 1e-12;
/// Below this the cores cross.
const NORMAL_FLOOR: f64 = 1e-12;
/// Face distances this close to the deepest are active, mm.
const ACTIVE_MM: f64 = 1e-9;

/// A piece's core: the points `a` + t (`b` − `a`) + u `reach` `w`, t in
/// 0..1, u in −1..1, `w` a unit vector square to the piece. A round
/// cable's has no reach.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Core {
    pub(crate) a: V3,
    pub(crate) b: V3,
    pub(crate) w: V3,
    pub(crate) reach: f64,
}

impl Core {
    pub(crate) fn at(&self, t: f64, u: f64) -> V3 {
        add(
            add(self.a, mul(sub(self.b, self.a), t)),
            mul(self.w, u * self.reach),
        )
    }

    fn flat(&self) -> bool {
        self.reach > 0.0
    }

    /// The nearest core point to `x`: along and across, each clamped (the
    /// two are square).
    fn nearest(&self, x: V3) -> (f64, f64) {
        let ab = sub(self.b, self.a);
        let l2 = dot(ab, ab);
        let ax = sub(x, self.a);
        let t = if l2 > 0.0 {
            (dot(ax, ab) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let u = if self.flat() {
            (dot(ax, self.w) / self.reach).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        (t, u)
    }

    /// Its edges, each as (start, end) in (t, u): the centre line for a
    /// round core; the two long sides then the two ends for a flat one.
    fn edges(&self) -> Vec<((f64, f64), (f64, f64))> {
        if self.flat() {
            vec![
                ((0.0, -1.0), (1.0, -1.0)),
                ((0.0, 1.0), (1.0, 1.0)),
                ((0.0, -1.0), (0.0, 1.0)),
                ((1.0, -1.0), (1.0, 1.0)),
            ]
        } else {
            vec![((0.0, 0.0), (1.0, 0.0))]
        }
    }
}

/// What a piece can meet, as a core and a radius.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Meet {
    /// The desk's top, z = 0.
    Desk,
    /// A capsule: its axis `a`–`b` and radius.
    Axis { a: V3, b: V3, r: f64 },
    /// A box: its centre, axes, the half sizes of its inner box (the box
    /// less its edge rounding) and that rounding.
    Inner {
        c: V3,
        axes: [V3; 3],
        half: V3,
        r: f64,
    },
    /// Another cable's piece: its core and radius.
    Piece { core: Core, r: f64 },
}

impl Meet {
    pub(crate) fn radius(&self) -> f64 {
        match *self {
            Meet::Desk => 0.0,
            Meet::Axis { r, .. } | Meet::Inner { r, .. } | Meet::Piece { r, .. } => r,
        }
    }
}

/// Where a piece's core comes closest to a thing's: the signed distance
/// between the cores (negative only inside a box's inner box), the place
/// on the piece (t, u) and its point `y`, the nearest point `z` of the
/// thing's core, and `n`, the distance's slope over `y` (Danskin): the
/// unit normal from the thing toward the piece; inside a box, the active
/// faces' normals mixed by the programme's dual weights; none where two
/// cores cross.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Deep {
    pub(crate) dist: f64,
    pub(crate) t: f64,
    pub(crate) u: f64,
    pub(crate) y: V3,
    pub(crate) z: V3,
    pub(crate) n: V3,
}

impl Deep {
    /// The depth of the piece's surface, radius `r`, in the thing `m`.
    pub(crate) fn depth(&self, r: f64, m: &Meet) -> f64 {
        r + m.radius() - self.dist
    }
}

/// A candidate closest pair: the distance, the place on the piece, and
/// the two points.
#[derive(Clone, Copy)]
struct Pick {
    dist: f64,
    t: f64,
    u: f64,
    y: V3,
    z: V3,
}

/// Keep the better of `best` and `c`: the nearer, then on a tie the one
/// nearest the piece's first end, then its first side.
fn keep(best: &mut Option<Pick>, c: Pick) {
    let better = match best {
        None => true,
        Some(b) => {
            if c.dist < b.dist - TIE_MM {
                true
            } else if c.dist > b.dist + TIE_MM {
                false
            } else {
                (c.t, c.u) < (b.t, b.u)
            }
        }
    };
    if better {
        *best = Some(c);
    }
}

/// The distance's slope over the piece's point: the unit normal, or none
/// where the two cores cross (the distance stays 0 as the point moves).
fn normal(y: V3, z: V3, dist: f64) -> V3 {
    if dist > NORMAL_FLOOR {
        mul(sub(y, z), 1.0 / dist)
    } else {
        [0.0; 3]
    }
}

/// The signed distance from the point `y` to the thing's core (negative
/// only inside a box's inner box), the core's nearest point and the
/// distance's slope over `y`: the one pointwise distance of each feature,
/// used by the deepest point's candidates and by the integrated penalty
/// ([`crate::integral`]).
pub(crate) fn distance(y: V3, m: &Meet) -> (f64, V3, V3) {
    match *m {
        Meet::Desk => (y[2], [y[0], y[1], 0.0], [0.0, 0.0, 1.0]),
        Meet::Axis { a, b, .. } => {
            let z = crate::geom::closest_on_segment(y, a, b);
            let d = len(sub(y, z));
            (d, z, normal(y, z, d))
        }
        Meet::Piece { core, .. } => {
            let (t, u) = core.nearest(y);
            let z = core.at(t, u);
            let d = len(sub(y, z));
            (d, z, normal(y, z, d))
        }
        Meet::Inner { c, axes, half, .. } => box_point(y, c, axes, half),
    }
}

/// The curvature of [`distance`] over `y` (its matrix of second
/// derivatives): (I − n nᵀ − T) / dist outside the core, T the projector
/// onto the directions the nearest core point slides in (the feature's
/// own: none at a corner, its line along an edge, its plane on a face);
/// zero inside a box, on the desk, and where the cores cross.
pub(crate) fn curvature(y: V3, m: &Meet) -> [[f64; 3]; 3] {
    let (dist, _, n) = distance(y, m);
    let mut slides: Vec<V3> = Vec::new();
    match *m {
        Meet::Desk => return [[0.0; 3]; 3],
        Meet::Axis { a, b, .. } => {
            let ab = sub(b, a);
            let l2 = dot(ab, ab);
            let t = if l2 > 0.0 {
                dot(sub(y, a), ab) / l2
            } else {
                0.0
            };
            if t > 0.0 && t < 1.0 {
                slides.push(mul(ab, 1.0 / l2.sqrt()));
            }
        }
        Meet::Piece { core, .. } => {
            let ab = sub(core.b, core.a);
            let l2 = dot(ab, ab);
            let ax = sub(y, core.a);
            let t = if l2 > 0.0 { dot(ax, ab) / l2 } else { 0.0 };
            if t > 0.0 && t < 1.0 {
                slides.push(mul(ab, 1.0 / l2.sqrt()));
            }
            if core.flat() {
                let u = dot(ax, core.w) / core.reach;
                if u > -1.0 && u < 1.0 {
                    slides.push(core.w);
                }
            }
        }
        Meet::Inner { c, axes, half, .. } => {
            let l = axes.map(|e| dot(sub(y, c), e));
            if (0..3).all(|k| l[k].abs() <= half[k]) {
                return [[0.0; 3]; 3];
            }
            for k in 0..3 {
                if l[k].abs() < half[k] {
                    slides.push(axes[k]);
                }
            }
        }
    }
    if dist <= NORMAL_FLOOR {
        return [[0.0; 3]; 3];
    }
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (k, v) in row.iter_mut().enumerate() {
            let mut x = if i == k { 1.0 } else { 0.0 } - n[i] * n[k];
            for e in &slides {
                x -= e[i] * e[k];
            }
            *v = x / dist;
        }
    }
    out
}

/// The point `y` against the box (centre `c`, `axes`, `half`): outside,
/// the distance to its clamped point; inside, the largest face distance
/// (first face on a tie) and that face's normal.
fn box_point(y: V3, c: V3, axes: [V3; 3], half: V3) -> (f64, V3, V3) {
    let l = axes.map(|e| dot(sub(y, c), e));
    let e = [0, 1, 2].map(|k| l[k].abs() - half[k]);
    if e.iter().any(|x| *x > 0.0) {
        let k = [0, 1, 2].map(|k| l[k].clamp(-half[k], half[k]));
        let z = add(
            c,
            add(
                add(mul(axes[0], k[0]), mul(axes[1], k[1])),
                mul(axes[2], k[2]),
            ),
        );
        let d = len(sub(y, z));
        return (d, z, normal(y, z, d));
    }
    let mut i = 0;
    for k in 1..3 {
        if e[k] > e[i] {
            i = k;
        }
    }
    let n = mul(axes[i], if l[i] >= 0.0 { 1.0 } else { -1.0 });
    (e[i], sub(y, mul(n, e[i])), n)
}

/// The deepest point of the piece `own` in the thing `m`.
pub(crate) fn deepest(own: &Core, m: &Meet) -> Deep {
    match *m {
        Meet::Desk => desk(own),
        Meet::Axis { a, b, .. } => segment(own, a, b),
        Meet::Piece { core, .. } => {
            if core.flat() {
                cores(own, &core)
            } else {
                segment(own, core.a, core.b)
            }
        }
        Meet::Inner { c, axes, half, .. } => inner(own, c, axes, half),
    }
}

/// The desk: the lowest corner of the core.
fn desk(own: &Core) -> Deep {
    let mut best = None;
    let us: &[f64] = if own.flat() { &[-1.0, 1.0] } else { &[0.0] };
    for t in [0.0, 1.0] {
        for &u in us {
            let y = own.at(t, u);
            keep(
                &mut best,
                Pick {
                    dist: y[2],
                    t,
                    u,
                    y,
                    z: [y[0], y[1], 0.0],
                },
            );
        }
    }
    let p = best.expect("a core has corners");
    Deep {
        dist: p.dist,
        t: p.t,
        u: p.u,
        y: p.y,
        z: p.z,
        n: [0.0, 0.0, 1.0],
    }
}

/// Every closest pair of the segment `p`–`q` and the core `c`: the
/// segment against each of the core's edges, the segment's ends to the
/// core, and the segment through the core's face. Each is handed to
/// `take` as (where on the segment, t and u on the core, distance).
fn segment_core(p: V3, q: V3, c: &Core, take: &mut impl FnMut(f64, f64, f64, f64)) {
    for ((t0, u0), (t1, u1)) in c.edges() {
        let (e0, e1) = (c.at(t0, u0), c.at(t1, u1));
        let (s, k) = segment_params(p, q, e0, e1);
        let (t, u) = (t0 + (t1 - t0) * k, u0 + (u1 - u0) * k);
        take(s, t, u, len(sub(add(p, mul(sub(q, p), s)), c.at(t, u))));
    }
    for s in [0.0, 1.0] {
        let x = add(p, mul(sub(q, p), s));
        let (t, u) = c.nearest(x);
        take(s, t, u, len(sub(x, c.at(t, u))));
    }
    if c.flat() {
        let face = cross(sub(c.b, c.a), c.w);
        let (fp, fq) = (dot(sub(p, c.a), face), dot(sub(q, c.a), face));
        if fp != fq && (fp <= 0.0) != (fq < 0.0) {
            let s = fp / (fp - fq);
            let x = add(p, mul(sub(q, p), s));
            let (t, u) = c.nearest(x);
            if len(sub(x, c.at(t, u))) <= TIE_MM {
                take(s, t, u, 0.0);
            }
        }
    }
}

/// The piece against a segment: a capsule's axis, or a round cable's
/// centre line.
fn segment(own: &Core, a: V3, b: V3) -> Deep {
    let mut best = None;
    if own.flat() {
        segment_core(a, b, own, &mut |s, t, u, dist| {
            let z = add(a, mul(sub(b, a), s));
            keep(
                &mut best,
                Pick {
                    dist,
                    t,
                    u,
                    y: own.at(t, u),
                    z,
                },
            );
        });
    } else {
        let (t, s) = segment_params(own.a, own.b, a, b);
        let (y, z) = (own.at(t, 0.0), add(a, mul(sub(b, a), s)));
        keep(
            &mut best,
            Pick {
                dist: len(sub(y, z)),
                t,
                u: 0.0,
                y,
                z,
            },
        );
    }
    finish(best)
}

/// The piece against another cable's flat piece.
fn cores(own: &Core, other: &Core) -> Deep {
    let mut best = None;
    // Each of the piece's edges against the other's core.
    for ((t0, u0), (t1, u1)) in own.edges() {
        let (p, q) = (own.at(t0, u0), own.at(t1, u1));
        segment_core(p, q, other, &mut |s, ot, ou, dist| {
            let (t, u) = (t0 + (t1 - t0) * s, u0 + (u1 - u0) * s);
            keep(
                &mut best,
                Pick {
                    dist,
                    t,
                    u,
                    y: own.at(t, u),
                    z: other.at(ot, ou),
                },
            );
        });
    }
    // Each of the other's edges against the piece's core (a round piece
    // has no face, and its centre line is its only edge, done above).
    if own.flat() {
        for ((t0, u0), (t1, u1)) in other.edges() {
            let (p, q) = (other.at(t0, u0), other.at(t1, u1));
            segment_core(p, q, own, &mut |s, t, u, dist| {
                keep(
                    &mut best,
                    Pick {
                        dist,
                        t,
                        u,
                        y: own.at(t, u),
                        z: add(p, mul(sub(q, p), s)),
                    },
                );
            });
        }
    }
    finish(best)
}

fn finish(best: Option<Pick>) -> Deep {
    let p = best.expect("a core has an edge");
    Deep {
        dist: p.dist,
        t: p.t,
        u: p.u,
        y: p.y,
        z: p.z,
        n: normal(p.y, p.z, p.dist),
    }
}

/// The piece against a box's inner box (centre `c`, `axes`, `half`).
fn inner(own: &Core, c: V3, axes: [V3; 3], half: V3) -> Deep {
    if let Some(d) = inside(own, c, axes, half) {
        return d;
    }
    let world = |l: V3| {
        add(
            c,
            add(
                add(mul(axes[0], l[0]), mul(axes[1], l[1])),
                mul(axes[2], l[2]),
            ),
        )
    };
    let clamp = |x: V3| box_point(x, c, axes, half).1;
    let mut best = None;
    // The core's corners to the box, and its edges against the box's.
    let corners: Vec<V3> = (0..8)
        .map(|i| world([0, 1, 2].map(|k| if i >> k & 1 == 1 { half[k] } else { -half[k] })))
        .collect();
    for ((t0, u0), (t1, u1)) in own.edges() {
        let (p, q) = (own.at(t0, u0), own.at(t1, u1));
        for (s, (t, u)) in [(0.0, (t0, u0)), (1.0, (t1, u1))] {
            let y = if s == 0.0 { p } else { q };
            let z = clamp(y);
            keep(
                &mut best,
                Pick {
                    dist: len(sub(y, z)),
                    t,
                    u,
                    y,
                    z,
                },
            );
        }
        for i in 0..8 {
            for k in 0..3 {
                if i >> k & 1 == 1 {
                    continue;
                }
                let (e0, e1) = (corners[i], corners[i | 1 << k]);
                let (s, r) = segment_params(p, q, e0, e1);
                let (t, u) = (t0 + (t1 - t0) * s, u0 + (u1 - u0) * s);
                let (y, z) = (own.at(t, u), add(e0, mul(sub(e1, e0), r)));
                keep(
                    &mut best,
                    Pick {
                        dist: len(sub(y, z)),
                        t,
                        u,
                        y,
                        z,
                    },
                );
            }
        }
    }
    // The box's corners to the core's face.
    if own.flat() {
        for &z in &corners {
            let (t, u) = own.nearest(z);
            let y = own.at(t, u);
            keep(
                &mut best,
                Pick {
                    dist: len(sub(y, z)),
                    t,
                    u,
                    y,
                    z,
                },
            );
        }
    }
    finish(best)
}

/// Where the core enters the inner box, the least over the core of the
/// largest face distance max |local| − half: a linear programme in (t, u),
/// solved by trying every vertex of its pieces. `None` if the core stays
/// outside.
fn inside(own: &Core, c: V3, axes: [V3; 3], half: V3) -> Option<Deep> {
    // Each face distance as α + β t + γ u.
    let (a0, ab, aw) = (sub(own.a, c), sub(own.b, own.a), mul(own.w, own.reach));
    let mut f = [[0.0; 3]; 6];
    for k in 0..3 {
        for (i, sg) in [1.0, -1.0].into_iter().enumerate() {
            f[2 * k + i] = [
                sg * dot(a0, axes[k]) - half[k],
                sg * dot(ab, axes[k]),
                sg * dot(aw, axes[k]),
            ];
        }
    }
    let worst = |t: f64, u: f64| {
        let mut m = (f64::NEG_INFINITY, 0);
        for (i, g) in f.iter().enumerate() {
            let v = g[0] + g[1] * t + g[2] * u;
            if v > m.0 {
                m = (v, i);
            }
        }
        m
    };
    let cand = vertices(&f, own.flat());
    let mut best: Option<(f64, f64, f64, usize)> = None;
    for (t, u) in cand {
        let (v, i) = worst(t, u);
        let better = match best {
            None => true,
            Some((bv, bt, bu, _)) => v < bv - TIE_MM || (v <= bv + TIE_MM && (t, u) < (bt, bu)),
        };
        if better {
            best = Some((v, t, u, i));
        }
    }
    let (v, t, u, i) = best.expect("the square has corners");
    if v > 0.0 {
        return None;
    }
    let face = |i: usize| mul(axes[i / 2], if i.is_multiple_of(2) { 1.0 } else { -1.0 });
    // The programme's value moves with the piece by its dual weights: the
    // active faces' mix that balances along each free direction of the
    // (t, u) square (LP sensitivity; one face alone where none is free).
    let mut free = Vec::new();
    if t > 0.0 && t < 1.0 {
        free.push(1);
    }
    if own.flat() && u > -1.0 && u < 1.0 {
        free.push(2);
    }
    let active: Vec<usize> = (0..6)
        .filter(|&k| f[k][0] + f[k][1] * t + f[k][2] * u >= v - ACTIVE_MM)
        .collect();
    let mix = weights(&f, &free, &active).unwrap_or_else(|| vec![(i, 1.0)]);
    let n = mix
        .iter()
        .fold([0.0; 3], |acc, &(k, m)| add(acc, mul(face(k), m)));
    let y = own.at(t, u);
    // The nearest point of the inner box's surface along the deepest face.
    Some(Deep {
        dist: v,
        t,
        u,
        y,
        z: sub(y, mul(face(i), v)),
        n,
    })
}

/// The vertices of the face distances' upper envelope over the (t, u)
/// square (u fixed at 0 for a round core): its corners, where two face
/// distances cross along a side, and, for a flat core, where three cross
/// inside.
fn vertices(f: &[[f64; 3]; 6], flat: bool) -> Vec<(f64, f64)> {
    let (ulo, uhi) = if flat { (-1.0, 1.0) } else { (0.0, 0.0) };
    let mut cand: Vec<(f64, f64)> = Vec::new();
    for t in [0.0, 1.0] {
        for u in [ulo, uhi] {
            cand.push((t, u));
        }
    }
    // Along each side of the (t, u) square, where two face distances
    // cross.
    for i in 0..6 {
        for k in i + 1..6 {
            let d = [f[i][0] - f[k][0], f[i][1] - f[k][1], f[i][2] - f[k][2]];
            for u in [ulo, uhi] {
                if d[1] != 0.0 {
                    let t = -(d[0] + d[2] * u) / d[1];
                    if (0.0..=1.0).contains(&t) {
                        cand.push((t, u));
                    }
                }
            }
            if flat {
                for t in [0.0, 1.0] {
                    if d[2] != 0.0 {
                        let u = -(d[0] + d[1] * t) / d[2];
                        if (-1.0..=1.0).contains(&u) {
                            cand.push((t, u));
                        }
                    }
                }
            }
        }
    }
    // Inside the square, where three cross.
    if flat {
        for i in 0..6 {
            for k in i + 1..6 {
                for l in k + 1..6 {
                    let p = [f[i][0] - f[k][0], f[i][1] - f[k][1], f[i][2] - f[k][2]];
                    let q = [f[i][0] - f[l][0], f[i][1] - f[l][1], f[i][2] - f[l][2]];
                    let det = p[1] * q[2] - p[2] * q[1];
                    if det == 0.0 {
                        continue;
                    }
                    let t = (-p[0] * q[2] + p[2] * q[0]) / det;
                    let u = (-p[1] * q[0] + p[0] * q[1]) / det;
                    if (0.0..=1.0).contains(&t) && (-1.0..=1.0).contains(&u) {
                        cand.push((t, u));
                    }
                }
            }
        }
    }
    cand
}

/// The dual weights of the active face distances `active` (each α + β t +
/// γ u in `f`): μ ≥ 0 summing to 1 with Σ μ ∂f/∂x = 0 along each free
/// direction x (1 for t, 2 for u). Subsets of one more face than free
/// directions are tried in a fixed order; the first that fits is kept.
fn weights(f: &[[f64; 3]; 6], free: &[usize], active: &[usize]) -> Option<Vec<(usize, f64)>> {
    let size = free.len() + 1;
    let pick = |idx: &[usize]| -> Option<Vec<(usize, f64)>> {
        // Rows: Σ μ = 1, then each free direction's balance.
        let mut m = vec![vec![0.0; size + 1]; size];
        for (c, &k) in idx.iter().enumerate() {
            m[0][c] = 1.0;
            for (r, &x) in free.iter().enumerate() {
                m[r + 1][c] = f[k][x];
            }
        }
        m[0][size] = 1.0;
        // Gaussian elimination with partial pivoting.
        for c in 0..size {
            let p = (c..size).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
            if m[p][c].abs() < 1e-14 {
                return None;
            }
            m.swap(c, p);
            for r in 0..size {
                if r != c {
                    let q = m[r][c] / m[c][c];
                    let pivot = m[c].clone();
                    for (x, p) in m[r][c..].iter_mut().zip(&pivot[c..]) {
                        *x -= q * p;
                    }
                }
            }
        }
        let mu: Vec<f64> = (0..size).map(|c| m[c][size] / m[c][c]).collect();
        mu.iter()
            .all(|&x| x >= -1e-12)
            .then(|| idx.iter().zip(mu).map(|(&k, x)| (k, x.max(0.0))).collect())
    };
    let n = active.len();
    match size {
        1 => active.first().map(|&k| vec![(k, 1.0)]),
        2 => (0..n)
            .flat_map(|a| (a + 1..n).map(move |b| [active[a], active[b]]))
            .find_map(|s| pick(&s)),
        _ => (0..n)
            .flat_map(|a| {
                (a + 1..n)
                    .flat_map(move |b| (b + 1..n).map(move |c| [active[a], active[b], active[c]]))
            })
            .find_map(|s| pick(&s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The swept core's distance at 201 × 21 points: the test's oracle
    /// (Norm 200, 7645270790, item 1).
    fn grid(own: &Core, m: &Meet, sd: &impl Fn(V3) -> f64) -> f64 {
        let mut best = f64::INFINITY;
        let ks: Vec<f64> = if own.flat() {
            (0..=20).map(|k| -1.0 + k as f64 / 10.0).collect()
        } else {
            vec![0.0]
        };
        for i in 0..=200 {
            for &u in &ks {
                best = best.min(sd(own.at(i as f64 / 200.0, u)));
            }
        }
        let _ = m;
        best
    }

    /// A fixed, deterministic spread of numbers in −1..1.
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
        let a = v3(seed, 8.0);
        let b = add(a, v3(seed, 4.0));
        let d = sub(b, a);
        let w0 = cross(d, v3(seed, 1.0));
        let w = mul(w0, 1.0 / len(w0));
        Core {
            a,
            b,
            w,
            reach: if flat { 2.5 } else { 0.0 },
        }
    }

    fn point_box(x: V3, c: V3, axes: [V3; 3], half: V3) -> f64 {
        let l = axes.map(|e| dot(sub(x, c), e));
        let e = [0, 1, 2].map(|k| l[k].abs() - half[k]);
        if e.iter().any(|x| *x > 0.0) {
            e.iter()
                .map(|x| x.max(0.0) * x.max(0.0))
                .sum::<f64>()
                .sqrt()
        } else {
            e[0].max(e[1]).max(e[2])
        }
    }

    /// The exact distance is never more than the grid's, and the deepest
    /// point is a point of the core at that distance (Norm 200,
    /// 7645270790, item 1).
    #[test]
    fn the_exact_depth_is_never_shallower_than_the_grids() {
        let mut seed = 7;
        let (mut deep_in, mut crossing) = (0, 0);
        for case in 0..400 {
            let flat = case % 2 == 0;
            let own = core(&mut seed, flat);
            let other = core(&mut seed, case % 4 < 2);
            let (a, b) = (v3(&mut seed, 8.0), v3(&mut seed, 8.0));
            let c = v3(&mut seed, 6.0);
            let e0 = v3(&mut seed, 1.0);
            let ex = mul(e0, 1.0 / len(e0));
            let t0 = cross(ex, v3(&mut seed, 1.0));
            let ey = mul(t0, 1.0 / len(t0));
            let axes = [ex, ey, cross(ex, ey)];
            let half = [3.0, 2.0 + spread(&mut seed), 4.0];
            let meets = [
                (Meet::Desk, Box::new(|x: V3| x[2]) as Box<dyn Fn(V3) -> f64>),
                (
                    Meet::Axis { a, b, r: 1.0 },
                    Box::new(move |x: V3| len(sub(x, crate::geom::closest_on_segment(x, a, b)))),
                ),
                (
                    Meet::Inner {
                        c,
                        axes,
                        half,
                        r: 1.0,
                    },
                    Box::new(move |x: V3| point_box(x, c, axes, half)),
                ),
                (
                    Meet::Piece {
                        core: other,
                        r: 1.0,
                    },
                    Box::new(move |x: V3| {
                        let (t, u) = other.nearest(x);
                        len(sub(x, other.at(t, u)))
                    }),
                ),
            ];
            for (m, sd) in &meets {
                let d = deepest(&own, m);
                let g = grid(&own, m, sd);
                deep_in += usize::from(matches!(m, Meet::Inner { .. }) && d.dist < 0.0);
                crossing += usize::from(!matches!(m, Meet::Inner { .. }) && d.dist == 0.0);
                assert!(
                    d.dist <= g + 1e-9,
                    "case {case} {m:?}: exact {} grid {g}",
                    d.dist
                );
                assert!(
                    (sd(own.at(d.t, d.u)) - d.dist).abs() < 1e-9,
                    "case {case} {m:?}: point off"
                );
                assert!(len(sub(own.at(d.t, d.u), d.y)) < 1e-9);
                // The distance is 1-Lipschitz, so the grid misses by at
                // most half a cell's diagonal.
                let cell = crate::geom::hypot2(len(sub(own.b, own.a)) / 200.0, own.reach / 10.0);
                assert!(
                    g - d.dist <= cell / 2.0 + 1e-9,
                    "case {case} {m:?}: exact {} grid {g}",
                    d.dist
                );
            }
        }
        assert!(
            deep_in > 10 && crossing > 3,
            "too few cores inside: {deep_in} {crossing}"
        );
    }

    /// The distance's slope as the piece moves is its normal's
    /// (Danskin; inside a box, the dual weights' mix): each against a
    /// central difference, the piece moved along x, y and z.
    #[test]
    fn the_slope_is_the_normals() {
        let mut seed = 11;
        let h = 1e-6;
        let mut worst = 0.0_f64;
        for case in 0..400 {
            let own = core(&mut seed, case % 2 == 0);
            let other = core(&mut seed, case % 4 < 2);
            let (a, b) = (v3(&mut seed, 8.0), v3(&mut seed, 8.0));
            let c = v3(&mut seed, 6.0);
            let e0 = v3(&mut seed, 1.0);
            let ex = mul(e0, 1.0 / len(e0));
            let t0 = cross(ex, v3(&mut seed, 1.0));
            let ey = mul(t0, 1.0 / len(t0));
            let axes = [ex, ey, cross(ex, ey)];
            let half = [3.0, 2.0 + spread(&mut seed), 4.0];
            let meets = [
                Meet::Desk,
                Meet::Axis { a, b, r: 1.0 },
                Meet::Inner {
                    c,
                    axes,
                    half,
                    r: 1.0,
                },
                Meet::Piece {
                    core: other,
                    r: 1.0,
                },
            ];
            for m in &meets {
                let d = deepest(&own, m);
                for k in 0..3 {
                    let mut e = [0.0; 3];
                    e[k] = h;
                    let moved = |sg: f64| Core {
                        a: add(own.a, mul(e, sg)),
                        b: add(own.b, mul(e, sg)),
                        ..own
                    };
                    let num =
                        (deepest(&moved(1.0), m).dist - deepest(&moved(-1.0), m).dist) / (2.0 * h);
                    worst = worst.max((num - d.n[k]).abs());
                }
            }
        }
        assert!(worst < 1e-6, "worst slope error {worst}");
    }
}
