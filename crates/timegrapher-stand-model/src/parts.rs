//! The stand's parts as triangles, built once at the build pose (3 down,
//! both manual joints set), part by part as the approved model page builds
//! them, in the same order.
//!
//! Each part moves with a level: 0 fixed, 1 turns with the rotation, 2
//! with the rotation and the tilt. Parts on the lower piece of the silver
//! tube also turn with the tube's manual joint, and the cradle and what it
//! carries with the cradle's manual joint ([`crate::pose`]).

use crate::dims::{self, *};
use crate::geom::{cos, hypot2, sin, D2R, PI, V3};
use crate::ink::{self, Rgb};

/// One triangle, written with Y toward the user, at the build pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tri {
    pub p: [V3; 3],
    pub ink: Rgb,
}

/// What moves a part, besides its level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moves {
    /// 0 fixed, 1 with the rotation, 2 with the rotation and the tilt.
    pub level: u8,
    /// On the silver tube's lower piece: turns with the tube's joint.
    pub lower: bool,
    /// On the cradle: turns with the cradle's joint.
    pub cradled: bool,
}

/// A named part and its triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: &'static str,
    pub moves: Moves,
    pub tris: Vec<Tri>,
}

/// The stand's parts, built once.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub parts: Vec<Part>,
}

/// The controller's case, from the owner's enclosure files: triangles as
/// little-endian i16 tenths of a millimetre, nine to a triangle.
const CONTROLLER: &[u8] = include_bytes!("controller.bin");

/// The point on axis `k` (0 X, 1 Y, 2 Z) at `a`, with (`c1`+`u`, `c2`+`v`)
/// on the next two axes round.
fn on_axis(k: usize, a: f64, c1: f64, c2: f64, u: f64, v: f64) -> V3 {
    let mut p = [0.0; 3];
    p[k] = a;
    p[(k + 1) % 3] = c1 + u;
    p[(k + 2) % 3] = c2 + v;
    p
}

/// The angle of step `i` of `n` round a circle (`i/n*2*Math.PI`).
fn around(i: usize, n: usize) -> f64 {
    i as f64 / n as f64 * 2.0 * PI
}

/// Parts being built.
struct Builder {
    parts: Vec<Part>,
}

impl Builder {
    fn part(&mut self, name: &'static str, level: u8) {
        let lower = matches!(
            name,
            "Silver tube, lower" | "Pad" | "Cradle" | "Pickup" | "Clamp" | "Watch"
        );
        let cradled = matches!(name, "Cradle" | "Pickup" | "Clamp" | "Watch");
        self.parts.push(Part {
            name,
            moves: Moves {
                level,
                lower,
                cradled,
            },
            tris: Vec::new(),
        });
    }

    fn tri(&mut self, a: V3, b: V3, c: V3, ink: Rgb) {
        if let Some(p) = self.parts.last_mut() {
            p.tris.push(Tri { p: [a, b, c], ink });
        }
    }

    fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, ink: Rgb) {
        self.tri(a, b, c, ink);
        self.tri(a, c, d, ink);
    }

    fn cuboid(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], ink: Rgb) {
        let v = |i: usize| [x[i & 1], y[(i >> 1) & 1], z[(i >> 2) & 1]];
        for f in [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ] {
            self.quad(v(f[0]), v(f[1]), v(f[2]), v(f[3]), ink);
        }
    }

    /// A solid of revolution about axis `k` through (`c1`, `c2`): the
    /// profile is (along the axis, radius) pairs.
    fn lathe(&mut self, k: usize, c: [f64; 2], profile: &[[f64; 2]], ink: Rgb, n: usize) {
        for w in profile.windows(2) {
            let ([a0, r0], [a1, r1]) = (w[0], w[1]);
            for i in 0..n {
                let (t0, t1) = (around(i, n), around(i + 1, n));
                let p = |a: f64, r: f64, t: f64| on_axis(k, a, c[0], c[1], r * cos(t), r * sin(t));
                if r0 > 0.0 || r1 > 0.0 {
                    self.quad(
                        p(a0, r0, t0),
                        p(a0, r0, t1),
                        p(a1, r1, t1),
                        p(a1, r1, t0),
                        ink,
                    );
                }
            }
        }
    }

    fn cylinder(&mut self, k: usize, c: [f64; 2], a: [f64; 2], r: f64, ink: Rgb, n: usize) {
        let profile = [[a[0], 0.0], [a[0], r], [a[1], r], [a[1], 0.0]];
        self.lathe(k, c, &profile, ink, n);
    }

    /// The polygon `poly` (offsets on the next two axes round) swept
    /// along axis `k` from `a[0]` to `a[1]`, ends closed.
    fn extrude(&mut self, k: usize, c: [f64; 2], poly: &[[f64; 2]], a: [f64; 2], ink: Rgb) {
        let n = poly.len();
        let at = |s: f64, q: [f64; 2]| on_axis(k, s, c[0], c[1], q[0], q[1]);
        for i in 0..n {
            let (q0, q1) = (poly[i], poly[(i + 1) % n]);
            self.quad(at(a[0], q0), at(a[0], q1), at(a[1], q1), at(a[1], q0), ink);
        }
        let (mut cu, mut cv) = (0.0, 0.0);
        for q in poly {
            cu += q[0] / n as f64;
            cv += q[1] / n as f64;
        }
        for s in a {
            for i in 0..n {
                let (q0, q1) = (poly[i], poly[(i + 1) % n]);
                self.tri(at(s, [cu, cv]), at(s, q0), at(s, q1), ink);
            }
        }
    }

    /// A round tube of radius `r` along `path`.
    fn sweep(&mut self, path: &[V3], r: f64, ink: Rgb, n: usize) {
        for t in tube_mesh(path, r, n) {
            self.tri(t[0], t[1], t[2], ink);
        }
    }
}

/// A tube of radius `r` round `path`, its ends capped (the U's shape).
fn tube_mesh(path: &[V3], r: f64, n: usize) -> Vec<[V3; 3]> {
    use crate::geom::{cross, dot, sub, unit};
    let mut rings: Vec<Vec<V3>> = Vec::with_capacity(path.len());
    let mut u: Option<V3> = None;
    for i in 0..path.len() {
        let (a, b) = (path[i.saturating_sub(1)], path[(i + 1).min(path.len() - 1)]);
        let t = unit(sub(b, a));
        let up = *u.get_or_insert(if t[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        });
        let d = dot(up, t);
        let w0 = unit([up[0] - d * t[0], up[1] - d * t[1], up[2] - d * t[2]]);
        u = Some(w0);
        let w1 = cross(t, w0);
        let p = path[i];
        rings.push(
            (0..n)
                .map(|j| {
                    let th = around(j, n);
                    let (c, s) = (cos(th) * r, sin(th) * r);
                    [
                        p[0] + w0[0] * c + w1[0] * s,
                        p[1] + w0[1] * c + w1[1] * s,
                        p[2] + w0[2] * c + w1[2] * s,
                    ]
                })
                .collect(),
        );
    }
    let mut out = Vec::new();
    for w in rings.windows(2) {
        for j in 0..n {
            let k = (j + 1) % n;
            out.push([w[0][j], w[0][k], w[1][k]]);
            out.push([w[0][j], w[1][k], w[1][j]]);
        }
    }
    let last = path.len() - 1;
    for (ring, p) in [(&rings[0], path[0]), (&rings[last], path[last])] {
        for j in 0..n {
            out.push([p, ring[j], ring[(j + 1) % n]]);
        }
    }
    out
}

/// The U tube's centre line.
fn u_path() -> Vec<V3> {
    let z = U_R + FEET;
    let mut p = Vec::new();
    let mut y = LEG_TIP;
    while y > CORNER {
        p.push([-LEG_X, y, z]);
        y -= 8.0;
    }
    p.push([-LEG_X, CORNER, z]);
    let cx = LEG_X - CORNER;
    for i in 1..=10 {
        let a = PI - f64::from(i) / 10.0 * PI / 2.0;
        p.push([-cx + CORNER * cos(a), CORNER - CORNER * sin(a), z]);
    }
    let mut x = -20.0;
    while x < cx {
        p.push([x, 0.0, z]);
        x += 10.0;
    }
    for i in 0..=10 {
        let a = -PI / 2.0 + f64::from(i) / 10.0 * PI / 2.0;
        p.push([cx + CORNER * cos(a), CORNER + CORNER * sin(a), z]);
    }
    let mut y = 28.0;
    while y <= LEG_TIP {
        p.push([LEG_X, y, z]);
        y += 8.0;
    }
    p.push([LEG_X, LEG_TIP, z]);
    p
}

fn fixed(m: &mut Builder) {
    let (rt, h) = (dims::r(), dims::h());
    m.part("Stand base", 0);
    m.sweep(&u_path(), U_R, ink::BASE, 24);
    m.part("Controller in its case", 0);
    let v: Vec<f64> = (CONTROLLER.chunks_exact(2))
        .map(|b| f64::from(i16::from_le_bytes([b[0], b[1]])))
        .collect();
    for t in v.chunks_exact(9) {
        let q = |j: usize| [t[j] / 10.0, -t[j + 1] / 10.0 - 31.25, t[j + 2] / 10.0 + 3.0];
        m.tri(q(0), q(3), q(6), ink::CASE);
    }
    m.part("Riser", 0);
    m.cylinder(2, [0.0, 0.0], [FEET + 15.0, rt], RISER_R, ink::RISER, 40);
    m.part("0008 bracket A", 0);
    m.cuboid([-10.25, 10.25], [-18.1, 18.1], [rt, rt + 2.0], ink::BRACKET);
    m.cuboid(
        [-10.25, 10.25],
        [-18.1, -16.1],
        [rt + 2.0, rt + 15.9],
        ink::BRACKET,
    );
    m.cuboid(
        [-10.25, 10.25],
        [16.1, 18.1],
        [rt + 2.0, rt + 15.9],
        ink::BRACKET,
    );
    m.part("Rotation servo", 0);
    m.cuboid(
        [-12.37, 12.37],
        [-16.0, 16.0],
        [rt + 2.0, rt + 47.23],
        ink::ROTATION_SERVO,
    );
    m.cuboid(
        [-12.6, 12.6],
        [-16.2, -12.0],
        [rt + 9.0, rt + 25.0],
        ink::LABEL,
    );
    m.cylinder(1, [h, 0.0], [-20.1, -16.0], 3.0, ink::ROTATION_SERVO, 20);
}

fn rotating(m: &mut Builder) {
    let h = dims::h();
    m.part("Rudder plate", 1);
    m.cylinder(1, [h, 0.0], [16.0, 21.77], 4.5, ink::HORN, 24);
    m.cylinder(1, [h, 0.0], [21.77, 24.27], 9.98, ink::HORN, 12);
    m.part("0008 bracket B", 1);
    m.cuboid(
        [-18.1, 18.1],
        [24.27, 26.27],
        [h - 10.25, h + 10.25],
        ink::BRACKET,
    );
    m.cuboid(
        [-18.1, -16.1],
        [26.27, 40.17],
        [h - 10.25, h + 10.25],
        ink::BRACKET,
    );
    m.cuboid(
        [16.1, 18.1],
        [26.27, 40.17],
        [h - 10.25, h + 10.25],
        ink::BRACKET,
    );
    m.part("Tilt servo", 1);
    m.cuboid(
        [-16.0, 16.0],
        [26.27, 71.5],
        [h - 12.37, h + 12.37],
        ink::TILT_SERVO,
    );
    m.cuboid(
        [-16.2, 16.2],
        [33.8, 51.8],
        [h + 12.37, h + 12.6],
        ink::LABEL,
    );
}

fn tilting(m: &mut Builder) {
    let (h, y, ty) = (dims::h(), J2, TUBE_Y);
    m.part("Rudder plates", 2);
    m.cylinder(0, [y, h], [16.1, 18.6], 9.98, ink::HORN, 12);
    m.cylinder(0, [y, h], [-18.6, -16.1], 9.98, ink::HORN, 24);
    m.part("0007 bracket C", 2);
    for x0 in [-20.6, 18.6] {
        m.cuboid(
            [x0, x0 + 2.0],
            [y, y + 25.9],
            [h - 10.5, h + 10.5],
            ink::BRACKET,
        );
        m.cylinder(0, [y, h], [x0, x0 + 2.0], 10.5, ink::BRACKET, 24);
    }
    m.cuboid(
        [-20.6, 20.6],
        [y + 23.9, y + 25.9],
        [h - 10.5, h + 10.5],
        ink::BRACKET,
    );
    m.cylinder(1, [h, 0.0], [y + 18.8, y + 23.9], 5.0, ink::HORN, 6);
    // The silver tube is two pieces that turn on each other at the seam
    // (a manual joint, the owner, 11 Dec): an I mark across the seam,
    // serifs at both ends, is whole when it is set.
    let mark = [ty + 11.8, ty + 12.3];
    m.part("Silver tube", 2);
    m.cylinder(0, [ty, h], [SEAM, 14.0], 12.0, ink::ALUMINIUM, 40);
    m.cuboid([SEAM, SEAM + 6.0], mark, [h - 0.7, h + 0.7], ink::MARK);
    m.cuboid(
        [SEAM + 4.8, SEAM + 6.0],
        mark,
        [h - 2.5, h + 2.5],
        ink::MARK,
    );
    m.part("Silver tube, lower", 2);
    m.cylinder(0, [ty, h], [-40.0, SEAM], 12.0, ink::ALUMINIUM, 40);
    let d: Vec<[f64; 2]> = (0..40)
        .map(|i| {
            let th = around(i, 40);
            [PAD_FLAT.min(12.0 * cos(th)), 12.0 * sin(th)]
        })
        .collect();
    m.extrude(0, [ty, h], &d, [CRADLE_X + 4.0, -40.0], ink::ALUMINIUM);
    m.cylinder(0, [ty, h], [SEAM - 0.3, SEAM], 12.05, ink::MARK, 40);
    m.cuboid([SEAM - 6.0, SEAM], mark, [h - 0.7, h + 0.7], ink::MARK);
    m.cuboid(
        [SEAM - 6.0, SEAM - 4.8],
        mark,
        [h - 2.5, h + 2.5],
        ink::MARK,
    );
    // The pad sits on a flat at the tube's end, inside the cradle's
    // cutout; the cradle's edge rests on it when its joint is set.
    m.part("Pad", 2);
    let pad = [ty + PAD_FLAT, ty + PAD_FLAT + 1.6];
    m.cuboid([-62.0, -46.0], pad, [h - 8.0, h + 8.0], ink::PAD);
    m.part("Brass cap", 2);
    let cap = [
        [14.0, 0.0],
        [14.0, 12.8],
        [16.0, 12.8],
        [16.0, 8.6],
        [23.0, 8.6],
        [23.0, 7.2],
        [28.0, 7.2],
        [31.5, 5.0],
        [33.0, 2.6],
        [33.0, 0.0],
    ];
    m.lathe(0, [ty, h], &cap, ink::BRASS, 24);
    cradle(m, h);
}

/// The cradle: round with a flat, and a cutout where the tube goes in.
fn cradle(m: &mut Builder, h: f64) {
    let at = |th: f64| [21.0 * cos(th), FLAT.min(21.0 * sin(th))];
    let poly: Vec<[f64; 2]> = (0..64).map(|i| at(around(i, 64))).collect();
    let c = [CRADLE_X, TUBE_Y];
    let sw = SLOT_W / 2.0;
    let pt = PAD_FLAT + 1.6;
    m.part("Cradle", 2);
    m.extrude(2, c, &poly, [h - CRADLE_BOTTOM, h - sw], ink::CRADLE);
    m.extrude(2, c, &poly, [h + sw, h + CRADLE_TOP], ink::CRADLE);
    let (ta, tb) = (crate::geom::asin(pt / 21.0), crate::geom::acos(12.0 / 21.0));
    let a: Vec<[f64; 2]> = (0..=32)
        .map(|i| at(ta + (PI - 2.0 * ta) * f64::from(i) / 32.0))
        .collect();
    let b: Vec<[f64; 2]> = (0..=32)
        .map(|i| at(PI - tb + 2.0 * tb * f64::from(i) / 32.0))
        .collect();
    m.extrude(2, c, &a, [h - sw, h + sw], ink::CRADLE);
    m.extrude(2, c, &b, [h - sw, h + sw], ink::CRADLE);
}

fn on_cradle(m: &mut Builder) {
    let (h, cx) = (dims::h(), CRADLE_X);
    let fy = TUBE_Y + FLAT;
    let pz = h + CRADLE_TOP - 3.0;
    m.part("Pickup", 2);
    m.cuboid(
        [cx - 7.5, cx + 7.5],
        [fy, fy + 9.0],
        [pz - 2.0, pz],
        ink::PICKUP,
    );
    m.cuboid(
        [cx - 7.5, cx - 3.5],
        [fy + 9.0, fy + 16.0],
        [pz - 2.0, pz],
        ink::PICKUP,
    );
    m.cuboid(
        [cx + 3.5, cx + 7.5],
        [fy + 9.0, fy + 16.0],
        [pz - 2.0, pz],
        ink::PICKUP,
    );
    let wz = pz - 2.0 - 20.0;
    let cr = 20.0 + CROWN_OUT;
    m.part("Clamp", 2);
    m.cuboid(
        [cx - 8.0, cx + 8.0],
        [fy, fy + 15.0],
        [wz - cr - 35.0, wz - cr],
        ink::CLAMP,
    );
    m.part("Watch", 2);
    watch(m, cx, fy, wz, cr);
}

/// The illustrative watch on the cradle's flat, crown toward the clamp:
/// in the cradle's own frame 12 points +X and 3 down, so 12 is up at 6
/// down and the way the watch faces reads at a glance (the owner, 11 Dec).
fn watch(m: &mut Builder, cx: f64, fy: f64, wz: f64, cr: f64) {
    let case = [
        [fy, 0.0],
        [fy, 18.5],
        [fy + 2.9, 20.0],
        [fy + 9.4, 20.0],
        [fy + 10.4, 19.0],
        [fy + 12.4, 18.6],
        [fy + 12.4, 16.8],
        [fy + 11.5, 16.6],
        [fy + 11.5, 0.0],
    ];
    m.lathe(1, [wz, cx], &case, ink::STEEL, 48);
    m.cylinder(1, [wz, cx], [fy + 11.4, fy + 11.6], 16.6, ink::DIAL, 48);
    let dy = fy + 11.6;
    numeral(m, "12", [cx + 12.3, wz], [dy, dy + 0.2]);
    numeral(m, "3", [cx, wz - 12.9], [dy, dy + 0.2]);
    numeral(m, "6", [cx - 12.3, wz], [dy, dy + 0.2]);
    numeral(m, "9", [cx, wz + 12.9], [dy, dy + 0.2]);
    // The hands at 3 o'clock: minute to 12, hour to 3, and the boss.
    m.cuboid(
        [cx - 0.5, cx + 9.0],
        [dy + 0.3, dy + 0.6],
        [wz - 0.55, wz + 0.55],
        ink::HAND,
    );
    m.cuboid(
        [cx - 0.9, cx + 0.9],
        [dy + 0.3, dy + 0.55],
        [wz - 8.6, wz + 0.5],
        ink::HAND,
    );
    m.cylinder(1, [wz, cx], [dy + 0.3, dy + 0.7], 1.3, ink::HAND, 16);
    // The crown on the 3 side, toward the clamp: a neck, then a fluted head.
    let at = [cx, fy + 6.2];
    m.cylinder(2, at, [wz - 21.0, wz - 19.5], 1.6, ink::STEEL, 16);
    let flutes: Vec<[f64; 2]> = (0..32)
        .map(|i| {
            let (t, r) = (around(i, 32), if i % 2 == 1 { 3.1 } else { 3.6 });
            [r * cos(t), r * sin(t)]
        })
        .collect();
    m.extrude(2, at, &flutes, [wz - cr, wz - 21.0], ink::CROWN);
}

/// An arc of `n` steps round (`cu`, `cv`), degrees `a[0]` to `a[1]`.
fn arc(cu: f64, cv: f64, r: f64, a: [f64; 2], n: usize) -> Vec<[f64; 2]> {
    (0..=n)
        .map(|i| {
            let t = (a[0] + (a[1] - a[0]) * i as f64 / n as f64) * D2R;
            [cu + r * cos(t), cv + r * sin(t)]
        })
        .collect()
}

/// A numeral's strokes, in a 0.6 wide, 1 high box (u right, v up).
fn glyph(ch: char) -> Vec<Vec<[f64; 2]>> {
    let six = || {
        let mut tail = arc(0.57, 0.3, 0.55, [180.0, 113.0], 8);
        tail.push([0.5, 1.0]);
        vec![arc(0.3, 0.27, 0.27, [0.0, 360.0], 20), tail]
    };
    match ch {
        '1' => vec![vec![[0.1, 0.78], [0.34, 1.0], [0.34, 0.0]]],
        '2' => {
            let mut s = arc(0.3, 0.71, 0.27, [160.0, -38.0], 12);
            s.extend([[0.0, 0.0], [0.62, 0.0]]);
            vec![s]
        }
        '3' => vec![
            arc(0.3, 0.76, 0.24, [155.0, -90.0], 12),
            arc(0.3, 0.26, 0.26, [90.0, -155.0], 12),
        ],
        '6' => six(),
        '9' => (six().into_iter())
            .map(|s| s.into_iter().map(|[u, v]| [0.6 - u, 1.0 - v]).collect())
            .collect(),
        _ => Vec::new(),
    }
}

/// `text` 5 mm high on the dial, centred at (`c` x, z), raised over `y`.
fn numeral(m: &mut Builder, text: &str, c: [f64; 2], y: [f64; 2]) {
    const SIZE: f64 = 5.0;
    const STROKE: f64 = 0.75;
    const GAP: f64 = 0.18;
    let n = text.chars().count() as f64;
    let width = n * 0.6 + (n - 1.0) * GAP;
    for (i, ch) in text.chars().enumerate() {
        let du = i as f64 * (0.6 + GAP) - width / 2.0;
        for line in glyph(ch) {
            let pts: Vec<[f64; 2]> = (line.iter())
                .map(|[u, v]| [c[0] + (v - 0.5) * SIZE, c[1] - (du + u) * SIZE])
                .collect();
            for w in pts.windows(2) {
                stroke(m, w[0], w[1], STROKE, y);
            }
            for p in &pts {
                m.cylinder(1, [p[1], p[0]], y, STROKE / 2.0, ink::HAND, 8);
            }
        }
    }
}

/// A flat bar `w` wide from `a` to `b` (x, z), raised over `y`.
fn stroke(m: &mut Builder, a: [f64; 2], b: [f64; 2], w: f64, y: [f64; 2]) {
    let l = hypot2(b[0] - a[0], b[1] - a[1]);
    if l < 1e-6 {
        return;
    }
    let (nx, nz) = (-(b[1] - a[1]) / l * w / 2.0, (b[0] - a[0]) / l * w / 2.0);
    let q = [
        [a[0] + nx, a[1] + nz],
        [b[0] + nx, b[1] + nz],
        [b[0] - nx, b[1] - nz],
        [a[0] - nx, a[1] - nz],
    ];
    let v = |k: usize, y: f64| [q[k][0], y, q[k][1]];
    m.quad(v(0, y[1]), v(1, y[1]), v(2, y[1]), v(3, y[1]), ink::HAND);
    for k in 0..4 {
        let l = (k + 1) % 4;
        m.quad(v(k, y[0]), v(l, y[0]), v(l, y[1]), v(k, y[1]), ink::HAND);
    }
}

impl Model {
    /// The reference stand, with the owner's 44 mm spacer.
    pub fn reference() -> Model {
        let mut m = Builder { parts: Vec::new() };
        fixed(&mut m);
        rotating(&mut m);
        tilting(&mut m);
        on_cradle(&mut m);
        Model { parts: m.parts }
    }

    /// How many triangles the parts have.
    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|p| p.tris.len()).sum()
    }
}
