//! Friction on the parts and between the cables (Hugh 172 on #3144,
//! 7651422656; the method, Norm 200, 7651429598).
//!
//! The desk's incremental form, on every contact: at the start of each
//! path step every contact point of the step before holds a **grip**, a
//! material point of the cable (its piece, along and across) anchored
//! where it was in the touched thing's own frame (a part's, or the other
//! cable's piece's), with that contact's normal and its normal load p
//! from the end of the step before. During the step each grip adds
//! μ p φ(slide), the slide being the material point's move from its
//! anchor across the normal, in that frame, and φ the desk's rounding
//! (d²/2ε within ε of no slide, d − ε/2 beyond). With the grips held,
//! the term is a smooth potential, so the step's energy keeps its exact
//! curvature and the stop rule is unchanged.

use crate::cables::{Shape, FRICTION_ROUNDING_MM};
use crate::geom::{add, dot, mul, sub, V3};
use crate::parts::Moves;
use crate::pose::{self, State};

/// Friction on the parts and between the cables: PVC on aluminium and on
/// plastic (Hugh 172, 7651422656; a handbook estimate, set before any run,
/// never tuned). The desk keeps [`crate::cables::FRICTION_MU`].
pub const PART_FRICTION_MU: f64 = 0.4;

/// What a grip holds to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Held {
    /// A part, by what moves it.
    Part(Moves),
    /// Another cable's piece, by the cable's place in the solve.
    Cable { cable: usize, piece: usize },
}

/// One grip: a material point of the cable, held near where it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grip {
    pub(crate) piece: usize,
    pub(crate) t: f64,
    pub(crate) u: f64,
    pub(crate) held: Held,
    /// The point's place when the grip was taken, in the held thing's
    /// own frame.
    pub(crate) anchor: V3,
    /// The contact's normal then, in that frame.
    pub(crate) normal: V3,
    /// The contact's normal load then.
    pub(crate) load: f64,
}

/// A frame: its origin and its three axes, in world mm.
pub(crate) type Frame = (V3, [V3; 3]);

/// The own frame of a part that moves as `m`, at `s`: where its build
/// pose's origin and axes go (a rigid map, a mirror included).
pub(crate) fn part_frame(m: Moves, s: &State) -> Frame {
    let o = pose::world([0.0; 3], m, s);
    let axis = |e: V3| sub(pose::world(e, m, s), o);
    (
        o,
        [
            axis([1.0, 0.0, 0.0]),
            axis([0.0, 1.0, 0.0]),
            axis([0.0, 0.0, 1.0]),
        ],
    )
}

/// The own frame of a cable's piece `k`: its first point and its frame.
pub(crate) fn piece_frame(s: &Shape, k: usize) -> Frame {
    (s.p[k], s.frames[k.min(s.frames.len() - 1)])
}

/// The world point `x` in the frame `f`.
pub(crate) fn local(f: &Frame, x: V3) -> V3 {
    let v = sub(x, f.0);
    f.1.map(|c| dot(v, c))
}

/// The world direction `n` in the frame `f`.
pub(crate) fn local_dir(f: &Frame, n: V3) -> V3 {
    f.1.map(|c| dot(n, c))
}

/// The frame's point `l` in the world.
pub(crate) fn world(f: &Frame, l: V3) -> V3 {
    add(f.0, world_dir(f, l))
}

/// The frame's direction `l` in the world.
pub(crate) fn world_dir(f: &Frame, l: V3) -> V3 {
    add(add(mul(f.1[0], l[0]), mul(f.1[1], l[1])), mul(f.1[2], l[2]))
}

/// One grip's term at the material point `x`, its anchor `a` and normal
/// `n` (unit) now, all in world mm: its energy μ p φ(slide), and its slope
/// and curvature over `x`.
pub(crate) fn grip_term(x: V3, a: V3, n: V3, load: f64) -> (f64, V3, [[f64; 3]; 3]) {
    let eps = FRICTION_ROUNDING_MM;
    let k = PART_FRICTION_MU * load;
    let v = sub(x, a);
    let vt = sub(v, mul(n, dot(v, n)));
    let d = dot(vt, vt).sqrt();
    let across = |i: usize, j: usize| f64::from(u8::from(i == j)) - n[i] * n[j];
    if d < eps {
        let c = k / eps;
        let h = [0, 1, 2].map(|i| [0, 1, 2].map(|j| c * across(i, j)));
        (k * d * d / (2.0 * eps), mul(vt, c), h)
    } else {
        let c = k / d;
        let u = mul(vt, 1.0 / d);
        let h = [0, 1, 2].map(|i| [0, 1, 2].map(|j| c * (across(i, j) - u[i] * u[j])));
        (k * (d - eps / 2.0), mul(vt, c), h)
    }
}

/// What a contact point touched, as the solve names it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Thing {
    /// A part, by its contact id ([`crate::contact::near_parts`]).
    Part(usize),
    /// Another cable's piece.
    Cable { cable: usize, piece: usize },
}

/// A contact point as the energy saw it: the seed of a grip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Seed {
    /// The cable's place in the solve (set by the joint solve).
    pub(crate) cable: usize,
    pub(crate) piece: usize,
    pub(crate) t: f64,
    pub(crate) u: f64,
    pub(crate) y: V3,
    pub(crate) n: V3,
    pub(crate) load: f64,
    pub(crate) thing: Thing,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Richardson's central difference of `f` at 0: (4·D(h/2) − D(h))/3.
    fn richardson(f: &dyn Fn(f64) -> f64, h: f64) -> f64 {
        let d = |h: f64| (f(h) - f(-h)) / (2.0 * h);
        (4.0 * d(h / 2.0) - d(h)) / 3.0
    }

    /// The grip's slope and curvature at `x` against Richardson central
    /// differences of its energy and slope, along each axis.
    fn check(x: V3, a: V3, n: V3, load: f64) {
        let (_, g, h) = grip_term(x, a, n, load);
        let step = 1e-4;
        for i in 0..3 {
            let along = |s: f64| {
                let mut y = x;
                y[i] += s;
                y
            };
            let de = richardson(&|s| grip_term(along(s), a, n, load).0, step);
            assert!(
                (de - g[i]).abs() <= 1e-7 * g[i].abs().max(1.0),
                "slope {i}: {de} vs {}",
                g[i]
            );
            for (j, want) in h[i].iter().enumerate() {
                let dg = richardson(&|s| grip_term(along(s), a, n, load).1[j], step);
                assert!(
                    (dg - want).abs() <= 1e-6 * want.abs().max(1.0),
                    "curvature {i}{j}: {dg} vs {want}"
                );
            }
        }
    }

    /// Whether the point lies clear of the rounding's kink (d = ε), where
    /// the curvature jumps and no difference can match it.
    fn clear_of_kink(x: V3, a: V3, n: V3) -> bool {
        let v = sub(x, a);
        let vt = sub(v, mul(n, dot(v, n)));
        (dot(vt, vt).sqrt() - FRICTION_ROUNDING_MM).abs() > 1e-3
    }

    /// A material point sliding along a box's top face, from its anchor
    /// to 0.1 mm away, pressed a little in: slope and curvature exact,
    /// within the rounding and past it (Norm 200 on #3144, 7651429598).
    #[test]
    fn a_slide_along_a_box_face_is_exact() {
        let (a, n) = ([3.0, -2.0, 5.0], [0.0, 0.0, 1.0]);
        let mut checked = (0, 0);
        for k in 0..=40 {
            let s = 0.1 * f64::from(k) / 40.0;
            let x = [a[0] + 0.8 * s, a[1] + 0.6 * s, a[2] - 0.02];
            if clear_of_kink(x, a, n) {
                check(x, a, n, 2.5);
                if s < FRICTION_ROUNDING_MM {
                    checked.0 += 1
                } else {
                    checked.1 += 1
                }
            }
        }
        assert!(checked.0 > 0 && checked.1 > 0, "{checked:?}");
    }

    /// A material point carried round a capsule (radius 4 mm) from where
    /// it was gripped: slope and curvature exact all the way round to a
    /// quarter turn, where the slide is mostly along the old normal.
    #[test]
    fn a_slide_round_a_capsule_is_exact() {
        let (c, r) = ([10.0, 0.0, -1.0], 4.0);
        let round = |t: f64| {
            [
                c[0] + r * crate::geom::cos(t),
                c[1] + r * crate::geom::sin(t),
                c[2] + 0.3 * t,
            ]
        };
        let (a, n) = (round(0.0), [1.0, 0.0, 0.0]);
        let mut checked = (0, 0);
        for k in 0..=60 {
            let q = f64::from(k) / 60.0;
            let t = 1.6 * q * q * q;
            let x = round(t);
            if clear_of_kink(x, a, n) {
                check(x, a, n, 0.7);
                let v = sub(x, a);
                let vt = sub(v, mul(n, dot(v, n)));
                if dot(vt, vt).sqrt() < FRICTION_ROUNDING_MM {
                    checked.0 += 1
                } else {
                    checked.1 += 1
                }
            }
        }
        assert!(checked.0 > 0 && checked.1 > 0, "{checked:?}");
    }

    /// A point pushed along a face by less than μ·p comes to rest within
    /// the rounding width of its anchor: at F/(μ p) of ε (Norm 200 on
    /// #3144, 7651429598).
    #[test]
    fn a_push_below_the_friction_limit_does_not_slide() {
        let (a, n, load) = ([0.0; 3], [0.0, 0.0, 1.0], 3.0);
        let limit = PART_FRICTION_MU * load;
        for share in [0.1, 0.5, 0.9, 0.99] {
            let f = [0.6 * share * limit, 0.8 * share * limit, 0.0];
            let mut x = a;
            for _ in 0..50 {
                // Newton on E(x) − F·x over the face's two directions.
                let (_, g, h) = grip_term(x, a, n, load);
                let r = [g[0] - f[0], g[1] - f[1]];
                let det = h[0][0] * h[1][1] - h[0][1] * h[1][0];
                x[0] -= (h[1][1] * r[0] - h[0][1] * r[1]) / det;
                x[1] -= (h[0][0] * r[1] - h[1][0] * r[0]) / det;
            }
            let (_, g, _) = grip_term(x, a, n, load);
            assert!(
                (g[0] - f[0]).abs() + (g[1] - f[1]).abs() < 1e-12 * limit,
                "at rest"
            );
            let d = (x[0] * x[0] + x[1] * x[1]).sqrt();
            assert!(d <= FRICTION_ROUNDING_MM, "slid {d} mm at {share} of μp");
            assert!(
                (d - share * FRICTION_ROUNDING_MM).abs() < 1e-12,
                "slid {d} mm at {share} of μp"
            );
        }
    }
}
