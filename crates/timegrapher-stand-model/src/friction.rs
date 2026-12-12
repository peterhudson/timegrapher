//! Friction on the parts and between the cables (Hugh 172 on #3144,
//! 7651422656; the method, Norm 200, 7651429598; one grip per piece and
//! contact, Norm 200, 7657847097 and its addendum, with Hugh 172's
//! carried stretch, 7657501055).
//!
//! The desk keeps its own per-point grips ([`crate::rest`]). On every
//! other contact, at the start of each path step, each piece of a cable
//! holds one **grip** per thing it touches (a part, or another cable's
//! piece). Its slide is the load-weighted mean slide of the piece's
//! material points, ∫p·slide / ∫p, in the touched thing's own frame,
//! with the loads p lagged from the end of the step before; its load is
//! P = ∫p, lagged too. During the step it adds μ P φ(|slide|), φ the
//! rounding (d²/2ε within ε of no slide, d − ε/2 beyond), with
//! ε = max(0.01 mm, μP / w_piece), w_piece the contact's weight times the
//! piece's length ([`rounding`]).
//!
//! The material points are a fixed grid on each piece
//! ([`crate::integral::material_points`]), and each loaded one keeps its
//! own anchor in the thing's frame between steps (a [`Mark`]): one still
//! loaded at a step's end keeps it, with the stretch carried over by the
//! return mapping anchor ← point − clamp(point − anchor, ε) ([`carry`]);
//! one unloaded (p = 0) at a step's end is re-anchored where it is when it
//! next loads. As the piece's frame carries all its points rigidly and a
//! core point is affine in (t, u), the mean slide is the slide of one
//! material point, the load-weighted mean (t, u), from the mean anchor:
//! so each grip is held as that one point. With the grips held, the term
//! is a smooth potential, so the step's energy keeps its exact curvature
//! and the stop rule is unchanged. A point that comes into contact during
//! a step adds no grip until the next.

use std::collections::BTreeMap;

use crate::cables::{Shape, FRICTION_ROUNDING_MM};
use crate::geom::{add, dot, mul, sub, V3};
use crate::integral::{Mat, OFF_GRID};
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

/// One grip: a piece's hold on one thing it touches, as its
/// load-weighted mean material point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grip {
    pub(crate) piece: usize,
    /// The mean material point: along (0 to 1) and across (−1 to 1).
    pub(crate) t: f64,
    pub(crate) u: f64,
    pub(crate) held: Held,
    /// The load-weighted mean of its material points' anchors, in the
    /// held thing's own frame.
    pub(crate) anchor: V3,
    /// The load-weighted mean normal (unit), in that frame.
    pub(crate) normal: V3,
    /// The contact's lagged normal load P = ∫p.
    pub(crate) load: f64,
    /// The contact's weight times the piece's length: the rounding width
    /// is max(0.01 mm, μ·load / w) ([`rounding`]).
    pub(crate) w: f64,
}

/// Where a material point's anchor is kept: the piece, the thing touched
/// ([`thing_key`]) and the point's place in the fixed grid.
pub(crate) type MarkKey = (usize, [usize; 3], usize);

/// Each loaded material point's anchor, in its touched thing's frame.
pub(crate) type Marks = BTreeMap<MarkKey, V3>;

/// A thing touched, as a key.
pub(crate) fn thing_key(t: Thing) -> [usize; 3] {
    match t {
        Thing::Part(id) => [0, id, 0],
        Thing::Cable { cable, piece } => [1, cable, piece],
    }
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

/// The most rounding width a grip may take, mm: an allowance within the
/// stand's 0.3 mm tolerance on a cable's place (Hugh 172 on #3144), not a
/// creep of the jacket. A grip that would need more is a fault, counted
/// ([`over_ceiling`]), never widened past it (Norm 200, 7657847097).
pub const GRIP_CEILING_MM: f64 = 0.3;

/// A grip's rounding width, mm: max(0.01 mm, μ·load / w), so its stick
/// stiffness μ·load / width is never more than `w`, the contact's weight
/// times the piece's length, and its slide force stays μ·load (Norm 200
/// on #3144, 7657490589 and 7657847097: the standard penalty-friction
/// form); at most [`GRIP_CEILING_MM`].
pub(crate) fn rounding(load: f64, w: f64) -> f64 {
    FRICTION_ROUNDING_MM
        .max(PART_FRICTION_MU * load / w)
        .min(GRIP_CEILING_MM)
}

/// Whether a grip would need a rounding width past [`GRIP_CEILING_MM`]:
/// a fault.
pub(crate) fn over_ceiling(load: f64, w: f64) -> bool {
    PART_FRICTION_MU * load / w > GRIP_CEILING_MM
}

/// Hugh 172's carried stretch (7657501055): a material point at `y`,
/// anchored at `a`, both in the thing's frame, with the contact's normal
/// `n` there (unit), keeps its anchor while its slide across the normal
/// is within `eps`; past it, the anchor follows to `eps` behind the
/// point: anchor ← point − clamp(point − anchor, ε).
pub(crate) fn carry(y: V3, a: V3, n: V3, eps: f64) -> V3 {
    let v = sub(y, a);
    let vt = sub(v, mul(n, dot(v, n)));
    let d = dot(vt, vt).sqrt();
    if d <= eps {
        a
    } else {
        sub(y, mul(vt, eps / d))
    }
}

/// A piece's grip on the thing it touches in `seed`, held as `held`,
/// the thing's own frame `f` now; each loaded material point anchored
/// from `old` ([`carry`]) or, if it was not loaded at the step's end,
/// where it is. Its anchors go into `new`. `None` where nothing loads.
pub(crate) fn gather(
    seed: &Seed,
    held: Held,
    f: &Frame,
    old: &Marks,
    new: &mut Marks,
) -> Option<Grip> {
    let total: f64 = seed.points.iter().map(|x| x.p).sum();
    if total <= 0.0 || seed.load <= 0.0 {
        return None;
    }
    let eps = rounding(seed.load, seed.w);
    let (mut t, mut u, mut a, mut n) = (0.0, 0.0, [0.0; 3], [0.0; 3]);
    for x in &seed.points {
        let wk = x.p / total;
        let (y, nk) = (local(f, x.y), local_dir(f, x.n));
        let key = (seed.piece, thing_key(seed.thing), x.k);
        let anchor = match old.get(&key) {
            Some(&was) if x.k != OFF_GRID => carry(y, was, nk, eps),
            _ => y,
        };
        if x.k != OFF_GRID {
            new.insert(key, anchor);
        }
        t += wk * x.t;
        u += wk * x.u;
        a = add(a, mul(anchor, wk));
        n = add(n, mul(nk, wk));
    }
    let l = dot(n, n).sqrt();
    (l > 0.0).then(|| Grip {
        piece: seed.piece,
        t,
        u,
        held,
        anchor: a,
        normal: mul(n, 1.0 / l),
        load: seed.load,
        w: seed.w,
    })
}

/// A grip's stick stiffness, μ·load over its rounding width: at most `w`.
pub(crate) fn stick_stiffness(load: f64, w: f64) -> f64 {
    PART_FRICTION_MU * load / rounding(load, w)
}

/// One grip's term at the material point `x`, its anchor `a` and normal
/// `n` (unit) now, all in world mm, with its contact's load and normal
/// weight `w`: its energy μ p φ(slide), and its slope and curvature over
/// `x`.
pub(crate) fn grip_term(x: V3, a: V3, n: V3, load: f64, w: f64) -> (f64, V3, [[f64; 3]; 3]) {
    let eps = rounding(load, w);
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

/// A piece's contact with one thing as the energy saw it: the seed of a
/// grip.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seed {
    /// The cable's place in the solve (set by the joint solve).
    pub(crate) cable: usize,
    pub(crate) piece: usize,
    /// The contact's normal load, ∫p.
    pub(crate) load: f64,
    /// The contact's weight times the piece's length.
    pub(crate) w: f64,
    /// The piece's loaded material points, world mm.
    pub(crate) points: Vec<Mat>,
    pub(crate) thing: Thing,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two cases of the rounding width (Norm 200 on #3144,
    /// 7657490589): a weight so large the 0.01 mm floor applies, and one
    /// small enough that the width is μ·p / w (0.1 mm here).
    const CASES: [(f64, f64); 2] = [(2.5, 1e6), (2.5, 10.0)];

    /// Richardson's central difference of `f` at 0: (4·D(h/2) − D(h))/3.
    fn richardson(f: &dyn Fn(f64) -> f64, h: f64) -> f64 {
        let d = |h: f64| (f(h) - f(-h)) / (2.0 * h);
        (4.0 * d(h / 2.0) - d(h)) / 3.0
    }

    /// The grip's slope and curvature at `x` against Richardson central
    /// differences of its energy and slope, along each axis.
    fn check(x: V3, a: V3, n: V3, (load, w): (f64, f64)) {
        let (_, g, h) = grip_term(x, a, n, load, w);
        let step = 1e-4 * rounding(load, w) / FRICTION_ROUNDING_MM;
        for i in 0..3 {
            let along = |s: f64| {
                let mut y = x;
                y[i] += s;
                y
            };
            let de = richardson(&|s| grip_term(along(s), a, n, load, w).0, step);
            assert!(
                (de - g[i]).abs() <= 1e-7 * g[i].abs().max(1.0),
                "slope {i}: {de} vs {}",
                g[i]
            );
            for (j, want) in h[i].iter().enumerate() {
                let dg = richardson(&|s| grip_term(along(s), a, n, load, w).1[j], step);
                assert!(
                    (dg - want).abs() <= 1e-6 * want.abs().max(1.0),
                    "curvature {i}{j}: {dg} vs {want}"
                );
            }
        }
    }

    /// The slide at `x` from the grip, and whether it lies clear of the
    /// rounding's kink (d = ε), where the curvature jumps and no difference
    /// can match it.
    fn slide(x: V3, a: V3, n: V3, eps: f64) -> (f64, bool) {
        let v = sub(x, a);
        let vt = sub(v, mul(n, dot(v, n)));
        let d = dot(vt, vt).sqrt();
        (d, (d - eps).abs() > 0.1 * eps)
    }

    /// A material point sliding along a box's top face, from its anchor
    /// to three rounding widths away, pressed a little in: slope and
    /// curvature exact, within the rounding and past it, with the floor
    /// width and with the load's (Norm 200 on #3144, 7651429598,
    /// 7657490589).
    #[test]
    fn a_slide_along_a_box_face_is_exact() {
        let (a, n) = ([3.0, -2.0, 5.0], [0.0, 0.0, 1.0]);
        for case in CASES {
            let eps = rounding(case.0, case.1);
            let mut checked = (0, 0);
            for k in 0..=40 {
                let s = 3.0 * eps * f64::from(k) / 40.0;
                let x = [a[0] + 0.8 * s, a[1] + 0.6 * s, a[2] - 0.02];
                let (d, clear) = slide(x, a, n, eps);
                if clear {
                    check(x, a, n, case);
                    if d < eps {
                        checked.0 += 1;
                    } else {
                        checked.1 += 1;
                    }
                }
            }
            assert!(checked.0 > 0 && checked.1 > 0, "{case:?}: {checked:?}");
        }
    }

    /// A material point carried round a capsule (radius 4 mm) from where
    /// it was gripped: slope and curvature exact all the way round to a
    /// quarter turn, where the slide is mostly along the old normal; with
    /// both widths.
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
        for case in CASES {
            let eps = rounding(case.0, case.1);
            let mut checked = (0, 0);
            for k in 0..=60 {
                let q = f64::from(k) / 60.0;
                let x = round(1.6 * q * q * q);
                let (d, clear) = slide(x, a, n, eps);
                if clear {
                    check(x, a, n, case);
                    if d < eps {
                        checked.0 += 1;
                    } else {
                        checked.1 += 1;
                    }
                }
            }
            assert!(checked.0 > 0 && checked.1 > 0, "{case:?}: {checked:?}");
        }
    }

    /// The stick stiffness μ·p / ε is never more than the contact's
    /// weight, over loads from tiny to huge (Norm 200 on #3144,
    /// 7657490589), unless the width would pass the 0.3 mm ceiling: then
    /// the width is the ceiling and the grip is a fault (7657847097).
    #[test]
    fn the_stick_stiffness_never_exceeds_the_contact_weight() {
        let mut faults = 0;
        for w in [1.0, 37.5, 2.0e4, 6.0e7] {
            let mut load = 1e-12;
            for _ in 0..25 {
                load *= 10.0;
                let k = stick_stiffness(load, w);
                if over_ceiling(load, w) {
                    faults += 1;
                    assert_eq!(rounding(load, w), GRIP_CEILING_MM);
                } else {
                    assert!(k <= w * (1.0 + 1e-15), "load {load}, w {w}: {k}");
                }
            }
        }
        assert!(faults > 0, "the ceiling is reached in this range");
    }

    /// A point pushed along a face by less than μ·p comes to rest within
    /// the rounding width of its anchor: at F/(μ p) of ε (Norm 200 on
    /// #3144, 7651429598), with both widths.
    #[test]
    fn a_push_below_the_friction_limit_does_not_slide() {
        let (a, n) = ([0.0; 3], [0.0, 0.0, 1.0]);
        for (load, w) in CASES {
            let (limit, eps) = (PART_FRICTION_MU * load, rounding(load, w));
            for share in [0.1, 0.5, 0.9, 0.99] {
                let f = [0.6 * share * limit, 0.8 * share * limit, 0.0];
                let mut x = a;
                for _ in 0..50 {
                    // Newton on E(x) − F·x over the face's two directions.
                    let (_, g, h) = grip_term(x, a, n, load, w);
                    let r = [g[0] - f[0], g[1] - f[1]];
                    let det = h[0][0] * h[1][1] - h[0][1] * h[1][0];
                    x[0] -= (h[1][1] * r[0] - h[0][1] * r[1]) / det;
                    x[1] -= (h[0][0] * r[1] - h[1][0] * r[0]) / det;
                }
                let (_, g, _) = grip_term(x, a, n, load, w);
                assert!(
                    (g[0] - f[0]).abs() + (g[1] - f[1]).abs() < 1e-12 * limit,
                    "at rest"
                );
                let d = (x[0] * x[0] + x[1] * x[1]).sqrt();
                assert!(d <= eps, "slid {d} mm at {share} of μp");
                assert!(
                    (d - share * eps).abs() < 1e-12 * eps.max(1.0),
                    "slid {d} mm at {share} of μp"
                );
            }
        }
    }

    use crate::deepest::{Core, Meet};
    use crate::geom::{cos, cross, sin};
    use crate::integral::material_points;

    /// A part that does not move.
    const FIXED: Moves = Moves {
        level: 0,
        lower: false,
        cradled: false,
    };

    /// The world's own frame: a fixed part's.
    const ID: Frame = (
        [0.0; 3],
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    );

    /// A round piece of radius 1 mm (2 mm in the box test) from `a` to `b`.
    fn round(a: V3, b: V3) -> Core {
        Core {
            a,
            b,
            w: [0.0; 3],
            reach: 0.0,
        }
    }

    /// The piece's seed against `m` at depth reach `c`, with its load and
    /// weight set to `case`.
    fn seed_of(core: &Core, m: &Meet, c: f64, (load, w): (f64, f64)) -> Seed {
        Seed {
            cable: 0,
            piece: 0,
            load,
            w,
            points: material_points(core, m, c, &[]),
            thing: Thing::Part(1),
        }
    }

    /// The grip a fresh piece takes (no marks before), in the world.
    fn fresh(seed: &Seed) -> Grip {
        let mut marks = Marks::new();
        gather(seed, Held::Part(FIXED), &ID, &Marks::new(), &mut marks).expect("the piece touches")
    }

    /// Along a rigid motion `at(s)` of the piece (with the held point's
    /// first and second change `dx(s, x)`), the grip's energy's slope and
    /// curvature against Richardson differences, clear of the kink;
    /// returns how many points lay within the rounding and past it.
    fn along_motion(
        g: &Grip,
        at: &dyn Fn(f64) -> Core,
        dx: &dyn Fn(f64, V3) -> (V3, V3),
        range: (f64, f64),
    ) -> (usize, usize) {
        let eps = rounding(g.load, g.w);
        let x_of = |s: f64| at(s).at(g.t, g.u);
        let e = |s: f64| grip_term(x_of(s), g.anchor, g.normal, g.load, g.w).0;
        let slope = |s: f64| {
            let x = x_of(s);
            dot(grip_term(x, g.anchor, g.normal, g.load, g.w).1, dx(s, x).0)
        };
        let mut checked = (0, 0);
        for k in 0..=50 {
            let s = range.0 + (range.1 - range.0) * f64::from(k) / 50.0;
            let x = x_of(s);
            let (d, clear) = slide(x, g.anchor, g.normal, eps);
            if !clear {
                continue;
            }
            let (_, gy, h) = grip_term(x, g.anchor, g.normal, g.load, g.w);
            let (x1, x2) = dx(s, x);
            let hx1: V3 = [0, 1, 2].map(|i| dot(h[i], x1));
            let curv = dot(x1, hx1) + dot(gy, x2);
            let step = 1e-4 * eps / FRICTION_ROUNDING_MM * 1e-2;
            let de = richardson(&|q| e(s + q), step);
            let dd = richardson(&|q| slope(s + q), step);
            let sl = slope(s);
            assert!(
                (de - sl).abs() <= 1e-7 * sl.abs().max(1.0),
                "slope at {s}: {de} vs {sl}"
            );
            assert!(
                (dd - curv).abs() <= 1e-6 * curv.abs().max(1.0),
                "curvature at {s}: {dd} vs {curv}"
            );
            if d < eps {
                checked.0 += 1;
            } else {
                checked.1 += 1;
            }
        }
        checked
    }

    /// A level piece pressed 0.05 mm into a box's top face, gripped a
    /// little tipped, then tipped through level as it slides: the grip's
    /// slope and curvature are exact all the way, within the rounding and
    /// past it, with both widths; and the grip's mean material point is
    /// continuous in the tilt it is taken at, through level (no jump:
    /// Norm 200 on #3144, 7657847097).
    #[test]
    fn a_piece_tipping_through_level_is_exact_with_no_jump() {
        let box_top = Meet::Inner {
            c: [0.0, 0.0, -50.5],
            axes: ID.1,
            half: [50.0, 50.0, 50.0],
            r: 0.5,
        };
        let (r, half, c) = (2.0, 5.0, 2.5);
        let mid0 = [1.0, -2.0, r - 0.05];
        let piece = |th: f64, mid: V3| {
            let d = [half * cos(th), 0.0, -half * sin(th)];
            round(sub(mid, d), add(mid, d))
        };
        let (th0, k, v) = (-0.004, 0.008, [0.16, 0.12, 0.0]);
        let mid = |s: f64| add(mid0, mul(v, s));
        let omega = [0.0, 1.0, 0.0];
        for case in CASES {
            let g = fresh(&seed_of(&piece(th0, mid0), &box_top, c, case));
            let at = |s: f64| piece(th0 + k * s, mid(s));
            let dx = |s: f64, x: V3| {
                let arm = sub(x, mid(s));
                (
                    add(v, mul(cross(omega, arm), k)),
                    mul(cross(omega, cross(omega, arm)), k * k),
                )
            };
            let checked = along_motion(&g, &at, &dx, (-0.25, 1.25));
            assert!(checked.0 > 0 && checked.1 > 0, "{case:?}: {checked:?}");
        }
        let mean = |th: f64| fresh(&seed_of(&piece(th, mid0), &box_top, c, CASES[0])).t;
        let level = mean(0.0);
        assert!((level - 0.5).abs() < 1e-12, "level: {level}");
        for d in [1e-3, 1e-5, 1e-7] {
            let (lo, hi) = (mean(-d), mean(d));
            assert!(lo < level && level < hi, "{d}: {lo} {level} {hi}");
            assert!(hi - lo < 100.0 * d, "{d}: {hi} − {lo}");
        }
    }

    /// A round piece crossing a capsule (radius 4 mm) at an angle, pressed
    /// 0.05 mm in, gripped, then slid round the capsule's axis: slope and
    /// curvature exact, with both widths (7657847097).
    #[test]
    fn a_piece_sliding_round_a_capsule_is_exact() {
        let cap = Meet::Axis {
            a: [0.0, -50.0, 0.0],
            b: [0.0, 50.0, 0.0],
            r: 4.0,
        };
        let dir = [0.6, 0.8, 0.0];
        let top = [0.3, 0.2, 4.95];
        let orbit = |phi: f64, p: V3| {
            [
                p[0] * cos(phi) + p[2] * sin(phi),
                p[1],
                -p[0] * sin(phi) + p[2] * cos(phi),
            ]
        };
        let piece = |phi: f64| {
            round(
                orbit(phi, sub(top, mul(dir, 5.0))),
                orbit(phi, add(top, mul(dir, 5.0))),
            )
        };
        let (k, omega) = (0.1, [0.0, 1.0, 0.0]);
        for case in CASES {
            let g = fresh(&seed_of(&piece(0.0), &cap, 5.0, case));
            let at = |s: f64| piece(k * s);
            let dx = |_: f64, x: V3| {
                (
                    mul(cross(omega, x), k),
                    mul(cross(omega, cross(omega, x)), k * k),
                )
            };
            let checked = along_motion(&g, &at, &dx, (-0.25, 1.25));
            assert!(checked.0 > 0 && checked.1 > 0, "{case:?}: {checked:?}");
        }
    }

    /// A round piece (radius 1 mm, 6 mm long) lying across a log, a
    /// capsule of radius 10 mm, pressed 0.05 mm in, at the log's turn
    /// `phi`: with `rolls`, rocked over the log with no slip of the
    /// material points at the contact; without, slid round it.
    fn plank(phi: f64, rolls: bool) -> Core {
        let rho = 10.95;
        let (n, t) = ([sin(phi), 0.0, cos(phi)], [cos(phi), 0.0, -sin(phi)]);
        let at = |sigma: f64| {
            let along = if rolls { sigma - rho * phi } else { sigma };
            add(mul(n, rho), mul(t, along))
        };
        round(at(-3.0), at(3.0))
    }

    /// Steps of the log's turn, each taking the grip from the step
    /// before's marks and ending where the next starts: after each step
    /// every material point lies within ε of its anchor (the return
    /// mapping); returns the friction force at each step's end over μP.
    fn walk(rolls: bool, dphi: f64) -> Vec<f64> {
        let log = Meet::Axis {
            a: [0.0, -50.0, 0.0],
            b: [0.0, 50.0, 0.0],
            r: 10.0,
        };
        let mut marks = Marks::new();
        let mut out = Vec::new();
        for i in 0..40 {
            let phi = dphi * f64::from(i);
            let seed = seed_of(&plank(phi, rolls), &log, 11.0, CASES[0]);
            let mut new = Marks::new();
            let g =
                gather(&seed, Held::Part(FIXED), &ID, &marks, &mut new).expect("the plank touches");
            let eps = rounding(g.load, g.w);
            for x in &seed.points {
                let a = new[&(0, [0, 1, 0], x.k)];
                let (d, _) = slide(x.y, a, x.n, eps);
                assert!(d <= eps * (1.0 + 1e-12), "step {i}: {d} > {eps}");
            }
            marks = new;
            let x = plank(phi + dphi, rolls).at(g.t, g.u);
            let f = grip_term(x, g.anchor, g.normal, g.load, g.w).1;
            out.push(dot(f, f).sqrt() / (PART_FRICTION_MU * g.load));
        }
        out
    }

    /// Rolling over a log with no slip at the contact gives no friction
    /// force beyond the rounding's: the grip never slides, its force well
    /// under μP (about a tenth of it here, from the centre line's own
    /// creep across the patch, a³/3ρ² ≈ 3 µm for a patch half-width a ≈
    /// 1 mm on ρ ≈ 11 mm); sliding round it gives μP exactly (Norm 200 on
    /// #3144, the addendum to 7657847097). Both keep each point within ε
    /// of its anchor.
    #[test]
    fn rolling_without_slip_grips_nothing_and_sliding_grips_mu_p() {
        let rolled = walk(true, 0.002);
        let most = rolled.iter().fold(0.0_f64, |m, f| m.max(*f));
        assert!(most < 0.2, "rolling: {most} of μP");
        for (i, f) in walk(false, 0.002).iter().enumerate() {
            assert!((f - 1.0).abs() < 1e-12, "sliding step {i}: {f} of μP");
        }
    }
}
