//! The reference stand drawn to scale for Set Up's Match step (#3030,
//! S7a): the owner's measured model (Hugh 145, rev 4, on #3030), posed by
//! the stand's two angles, shaded and drawn with a depth buffer into an
//! image. egui draws no 3D, so the image is made on a thread of its own;
//! the sheet shows the last image while the next is made, so drawing
//! never holds up the window (the owner, 9 Dec: "we'll want to make sure
//! it doesn't cause the app to lag").
//!
//! **The lead.** Only the rotation-to-tilt lead is drawn ([`lead`]), in
//! one fixed shape between its two ports, so the person knows which lead
//! to look at. Nothing is simulated (#3198, the owner on 14 Dec: "a
//! perfect cable simulator. That is NOT necessary"): the same pose
//! always draws the same lead, however the stand got there.
//!
//! **Frame.** Millimetres, right-handed. +X to the user's right, +Y away
//! from the user, +Z up; origin on the desk under the riser. The parts
//! are written here as the model's table lists them, at the build pose
//! 3D, with Y toward the user, and turned to +Y away once ([`flip`]).
//! **Pose.** The angles come from core (`stand::setup::rest_pose`), never
//! a table here: rotation r is a right-hand turn of r about +Y through
//! the rotation axis; tilt t a right-hand turn of −t about the tilt axis
//! (+X at 3 Down). Level 1 parts turn with the rotation, level 2 with both.

use eframe::egui::{self, Color32, Vec2};
use std::sync::mpsc::{self, Receiver, Sender};
use timegrapher_core::stand::setup::StandLimits;

pub(crate) type V3 = [f64; 3];

/// The model's numbers (Hugh 145 rev 4 on #3030), mm.
pub(crate) mod dims {
    /// Rubber feet under the U.
    pub const FEET: f64 = 2.0;
    /// The U tube's radius.
    pub const U_R: f64 = 7.5;
    /// The U's legs: x ±LEG_X from the tips (y LEG_TIP toward the user).
    pub const LEG_X: f64 = 48.5;
    pub const LEG_TIP: f64 = 83.5;
    /// The U's corner radius, at the tube's centre line.
    pub const CORNER: f64 = 20.0;
    /// The riser's radius, and its length above the back tube with the
    /// owner's 44 mm spacer (54 without). The spacer stack sits 0.57 taller
    /// than 98 in place: the owner measured the horn at 154.7 on 11 Dec.
    pub const RISER_L: f64 = 98.57;
    pub const RISER_R: f64 = 7.0;
    /// Bracket seating and tolerances, calibrated to the owner's 110.13.
    pub const FIT: f64 = 2.4;
    /// The rotation axis above bracket A's top: h = R + 2 + S1_OUT.
    pub const S1_OUT: f64 = 34.73;
    /// The tilt axis, from the rotation servo toward the user.
    pub const J2: f64 = 61.0;
    /// The silver tube's axis, toward the user.
    pub const TUBE_Y: f64 = 98.9;
    /// The cradle's axis, along X.
    pub const CRADLE_X: f64 = -66.0;
    /// The cradle above and below the tube's centre line.
    pub const CRADLE_TOP: f64 = 52.0;
    pub const CRADLE_BOTTOM: f64 = 46.0;
    /// The cradle's flat, from its axis.
    pub const FLAT: f64 = 14.0;
    /// The silver tube's manual joint (the seam), estimated from photos.
    pub const SEAM: f64 = -16.0;
    /// The flat at the tube's end, from its axis, where the pad sits.
    pub const PAD_FLAT: f64 = 9.0;
    pub const PAD_T: f64 = 1.6;
    /// The cutout in the cradle where the tube goes in.
    pub const SLOT_W: f64 = 26.0;

    /// Bracket A's seat: the riser's top.
    pub fn r() -> f64 {
        FEET + 15.0 + RISER_L + FIT
    }

    /// The rotation axis's height.
    pub fn h() -> f64 {
        r() + 2.0 + S1_OUT
    }
}

/// Colours as the model's preview has them, 0 to 1.
pub(crate) mod ink {
    pub type Rgb = [f32; 3];
    pub const BLACK: Rgb = [0.12, 0.12, 0.13];
    pub const BRACKET: Rgb = [0.2, 0.205, 0.22];
    /// Servos: the owner's palette's navy (11 Dec).
    pub const SERVO: Rgb = [0.09, 0.13, 0.30];
    pub const ALUMINIUM: Rgb = [0.74, 0.75, 0.77];
    pub const HORN: Rgb = [0.70, 0.71, 0.74];
    pub const BRASS: Rgb = [0.79, 0.62, 0.27];
    pub const CRADLE: Rgb = [0.115, 0.115, 0.125];
    pub const PICKUP: Rgb = [0.55, 0.56, 0.59];
    pub const CLAMP: Rgb = [0.07, 0.07, 0.08];
    pub const STEEL: Rgb = [0.83, 0.84, 0.86];
    pub const CROWN: Rgb = [0.93, 0.94, 0.96];
    pub const MARK: Rgb = [0.05, 0.05, 0.06];
    pub const PAD: Rgb = [0.06, 0.06, 0.07];
    pub const DIAL: Rgb = [0.2, 0.22, 0.25];
    pub const HAND: Rgb = [0.95, 0.95, 0.95];
    pub const LABEL: Rgb = [0.85, 0.62, 0.12];
    pub const CASE: Rgb = [0.24, 0.25, 0.27];
    /// The rotation-to-tilt lead: the model's tilt-cable green (the
    /// owner's palette, 11 Dec).
    pub const LEAD: Rgb = [0.18, 0.62, 0.32];
}

/// One triangle of a part.
#[derive(Clone, Copy)]
pub(crate) struct Tri {
    pub p: [V3; 3],
    pub ink: ink::Rgb,
}

/// The stand's triangles by level: 0 fixed, 1 turns with the rotation, 2
/// with the rotation and the tilt.
pub(crate) struct Model {
    levels: [Vec<Tri>; 3],
}

/// Triangles being built.
#[derive(Default)]
struct Mesh(Vec<Tri>);

/// The point on axis `k` (0 X, 1 Y, 2 Z) at `a`, with (`c1`+`u`, `c2`+`v`)
/// on the next two axes round.
fn on_axis(k: usize, a: f64, c1: f64, c2: f64, u: f64, v: f64) -> V3 {
    let mut p = [0.0; 3];
    p[k] = a;
    p[(k + 1) % 3] = c1 + u;
    p[(k + 2) % 3] = c2 + v;
    p
}

impl Mesh {
    fn tri(&mut self, a: V3, b: V3, c: V3, ink: ink::Rgb) {
        self.0.push(Tri { p: [a, b, c], ink });
    }

    fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, ink: ink::Rgb) {
        self.tri(a, b, c, ink);
        self.tri(a, c, d, ink);
    }

    fn cuboid(&mut self, x: [f64; 2], y: [f64; 2], z: [f64; 2], ink: ink::Rgb) {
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
    fn lathe(&mut self, k: usize, c1: f64, c2: f64, profile: &[[f64; 2]], ink: ink::Rgb, n: usize) {
        let ring = |a: f64, r: f64, i: usize| {
            let t = i as f64 / n as f64 * std::f64::consts::TAU;
            on_axis(k, a, c1, c2, r * t.cos(), r * t.sin())
        };
        for w in profile.windows(2) {
            let ([a0, r0], [a1, r1]) = (w[0], w[1]);
            if r0 <= 0.0 && r1 <= 0.0 {
                continue;
            }
            for i in 0..n {
                let (p, q) = (ring(a0, r0, i), ring(a0, r0, i + 1));
                let (s, t) = (ring(a1, r1, i + 1), ring(a1, r1, i));
                self.quad(p, q, s, t, ink);
            }
        }
    }

    fn cylinder(&mut self, k: usize, c: [f64; 2], a: [f64; 2], r: f64, ink: ink::Rgb, n: usize) {
        let profile = [[a[0], 0.0], [a[0], r], [a[1], r], [a[1], 0.0]];
        self.lathe(k, c[0], c[1], &profile, ink, n);
    }

    /// The polygon `poly` (offsets on the next two axes round) swept
    /// along axis `k` from `a0` to `a1`, ends closed.
    fn extrude(&mut self, k: usize, c: [f64; 2], poly: &[[f64; 2]], a: [f64; 2], ink: ink::Rgb) {
        let n = poly.len();
        let at = |s: f64, q: [f64; 2]| on_axis(k, s, c[0], c[1], q[0], q[1]);
        let mid = poly.iter().fold([0.0, 0.0], |m, q| {
            [m[0] + q[0] / n as f64, m[1] + q[1] / n as f64]
        });
        for i in 0..n {
            let (q0, q1) = (poly[i], poly[(i + 1) % n]);
            self.quad(at(a[0], q0), at(a[0], q1), at(a[1], q1), at(a[1], q0), ink);
            for s in a {
                self.tri(at(s, mid), at(s, q0), at(s, q1), ink);
            }
        }
    }

    /// A round tube of radius `r` along `path`.
    fn sweep(&mut self, path: &[V3], r: f64, ink: ink::Rgb, n: usize) {
        for t in tube(path, r, n) {
            self.tri(t[0], t[1], t[2], ink);
        }
    }
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        a
    }
}

/// A tube of radius `r` round `path`, its ends capped: the lead's and
/// the U's shape.
pub(crate) fn tube(path: &[V3], r: f64, n: usize) -> Vec<[V3; 3]> {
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
        let ring = (0..n)
            .map(|j| {
                let th = j as f64 / n as f64 * std::f64::consts::TAU;
                let (c, s) = (th.cos() * r, th.sin() * r);
                let p = path[i];
                [
                    p[0] + w0[0] * c + w1[0] * s,
                    p[1] + w0[1] * c + w1[1] * s,
                    p[2] + w0[2] * c + w1[2] * s,
                ]
            })
            .collect();
        rings.push(ring);
    }
    let mut out = Vec::new();
    for w in rings.windows(2) {
        for j in 0..n {
            let k = (j + 1) % n;
            out.push([w[0][j], w[0][k], w[1][k]]);
            out.push([w[0][j], w[1][k], w[1][j]]);
        }
    }
    for (ring, p) in [
        (&rings[0], path[0]),
        (&rings[rings.len() - 1], path[path.len() - 1]),
    ] {
        for j in 0..n {
            out.push([p, ring[j], ring[(j + 1) % n]]);
        }
    }
    out
}

/// The U tube's centre line, as the model's table gives it.
fn u_path() -> Vec<V3> {
    use dims::*;
    let z = U_R + FEET;
    let mut p = Vec::new();
    let mut y = LEG_TIP;
    while y > CORNER {
        p.push([-LEG_X, y, z]);
        y -= 8.0;
    }
    p.push([-LEG_X, CORNER, z]);
    let corner_x = LEG_X - CORNER;
    for i in 1..=10 {
        let a = std::f64::consts::PI - f64::from(i) / 10.0 * std::f64::consts::FRAC_PI_2;
        p.push([-corner_x + CORNER * a.cos(), CORNER - CORNER * a.sin(), z]);
    }
    let mut x = -CORNER;
    while x < corner_x {
        p.push([x, 0.0, z]);
        x += 10.0;
    }
    for i in 0..=10 {
        let a = -std::f64::consts::FRAC_PI_2 + f64::from(i) / 10.0 * std::f64::consts::FRAC_PI_2;
        p.push([corner_x + CORNER * a.cos(), CORNER + CORNER * a.sin(), z]);
    }
    let mut y = 28.0;
    while y <= LEG_TIP {
        p.push([LEG_X, y, z]);
        y += 8.0;
    }
    p.push([LEG_X, LEG_TIP, z]);
    p
}

/// The fixed parts: the U, the controller's case, the riser, bracket A
/// and the rotation servo.
fn level0() -> Mesh {
    use dims::*;
    let (rt, h) = (r(), h());
    let mut m = Mesh::default();
    m.sweep(&u_path(), U_R, ink::BLACK, 24);
    // The controller's case, on the desk behind the U.
    m.cuboid([-27.25, 27.25], [-54.0, -8.5], [0.0, 22.0], ink::CASE);
    m.cylinder(2, [0.0, 0.0], [FEET + 15.0, rt], RISER_R, ink::BLACK, 40);
    m.cuboid([-10.25, 10.25], [-18.1, 18.1], [rt, rt + 2.0], ink::BRACKET);
    for y in [[-18.1, -16.1], [16.1, 18.1]] {
        m.cuboid([-10.25, 10.25], y, [rt + 2.0, rt + 15.9], ink::BRACKET);
    }
    m.cuboid(
        [-12.37, 12.37],
        [-16.0, 16.0],
        [rt + 2.0, rt + 47.23],
        ink::SERVO,
    );
    m.cuboid(
        [-12.6, 12.6],
        [-16.2, -12.0],
        [rt + 9.0, rt + 25.0],
        ink::LABEL,
    );
    m.cylinder(1, [h, 0.0], [-20.1, -16.0], 3.0, ink::SERVO, 20);
    m
}

/// The parts the rotation turns: its rudder plate, bracket B and the tilt
/// servo.
fn level1() -> Mesh {
    use dims::*;
    let h = h();
    let mut m = Mesh::default();
    m.cylinder(1, [h, 0.0], [16.0, 21.77], 4.5, ink::HORN, 24);
    m.cylinder(1, [h, 0.0], [21.77, 24.27], 9.98, ink::HORN, 12);
    m.cuboid(
        [-18.1, 18.1],
        [24.27, 26.27],
        [h - 10.25, h + 10.25],
        ink::BRACKET,
    );
    for x in [[-18.1, -16.1], [16.1, 18.1]] {
        m.cuboid(x, [26.27, 40.17], [h - 10.25, h + 10.25], ink::BRACKET);
    }
    m.cuboid(
        [-16.0, 16.0],
        [26.27, 71.5],
        [h - 12.37, h + 12.37],
        ink::SERVO,
    );
    m.cuboid(
        [-16.2, 16.2],
        [33.8, 51.8],
        [h + 12.37, h + 12.6],
        ink::LABEL,
    );
    m
}

/// The parts the tilt turns too: its rudder plates, bracket C, the silver
/// tube and cap, the cradle, the pickup, the clamp and the watch.
fn level2() -> Mesh {
    use dims::*;
    let h = h();
    let (y, ty, cx) = (J2, TUBE_Y, CRADLE_X);
    let fy = ty + FLAT;
    let mut m = Mesh::default();
    m.cylinder(0, [y, h], [16.1, 18.6], 9.98, ink::HORN, 12);
    m.cylinder(0, [y, h], [-18.6, -16.1], 9.98, ink::HORN, 24);
    for x0 in [18.6, -20.6] {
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
    m.cylinder(0, [ty, h], [-40.0, 14.0], 12.0, ink::ALUMINIUM, 40);
    tube_end(&mut m, h);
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
    m.lathe(0, ty, h, &cap, ink::BRASS, 24);
    cradle(&mut m, h);
    let pz = h + CRADLE_TOP - 3.0;
    m.cuboid(
        [cx - 7.5, cx + 7.5],
        [fy, fy + 9.0],
        [pz - 2.0, pz],
        ink::PICKUP,
    );
    for x in [[cx - 7.5, cx - 3.5], [cx + 3.5, cx + 7.5]] {
        m.cuboid(x, [fy + 9.0, fy + 16.0], [pz - 2.0, pz], ink::PICKUP);
    }
    let wz = pz - 2.0 - 20.0;
    // The clamp touches the end of the crown.
    let top = wz - 20.0 - CROWN_OUT;
    m.cuboid(
        [cx - 8.0, cx + 8.0],
        [fy, fy + 15.0],
        [top - 35.0, top],
        ink::CLAMP,
    );
    watch(&mut m, cx, fy, wz);
    m
}

/// The silver tube's end, with both manual joints set: the seam and its
/// I mark (serifs at both ends, whole across the seam), the flat at the
/// end inside the cradle, and the pad on that flat.
fn tube_end(m: &mut Mesh, axis: f64) {
    use dims::*;
    let h = axis;
    let ty = TUBE_Y;
    // Lines at least 2 mm wide, so they stay a pixel or more across in
    // Set Up's smallest drawing.
    m.cylinder(0, [ty, h], [SEAM - 1.0, SEAM + 1.0], 12.3, ink::MARK, 40);
    let y = [ty + 11.8, ty + 12.6];
    m.cuboid([SEAM - 6.0, SEAM + 6.0], y, [h - 1.0, h + 1.0], ink::MARK);
    for x in [[SEAM - 6.0, SEAM - 4.0], [SEAM + 4.0, SEAM + 6.0]] {
        m.cuboid(x, y, [h - 3.5, h + 3.5], ink::MARK);
    }
    let d: Vec<[f64; 2]> = (0..40)
        .map(|i| {
            let th = f64::from(i) / 40.0 * std::f64::consts::TAU;
            [PAD_FLAT.min(12.0 * th.cos()), 12.0 * th.sin()]
        })
        .collect();
    m.extrude(0, [ty, h], &d, [CRADLE_X + 4.0, -40.0], ink::ALUMINIUM);
    m.cuboid(
        [-62.0, -46.0],
        [ty + PAD_FLAT, ty + PAD_FLAT + PAD_T],
        [h - 8.0, h + 8.0],
        ink::PAD,
    );
}

/// The cradle: round with a flat, and a cutout where the tube goes in,
/// its edge resting on the pad.
fn cradle(m: &mut Mesh, axis: f64) {
    use dims::*;
    let h = axis;
    use std::f64::consts::PI;
    let at = |th: f64| [21.0 * th.cos(), FLAT.min(21.0 * th.sin())];
    let full: Vec<[f64; 2]> = (0..64)
        .map(|i| at(f64::from(i) / 64.0 * std::f64::consts::TAU))
        .collect();
    let c = [CRADLE_X, TUBE_Y];
    let sw = SLOT_W / 2.0;
    m.extrude(2, c, &full, [h - CRADLE_BOTTOM, h - sw], ink::CRADLE);
    m.extrude(2, c, &full, [h + sw, h + CRADLE_TOP], ink::CRADLE);
    // Beside the cutout: above the pad, and the back away from the tube.
    let ta = ((PAD_FLAT + PAD_T) / 21.0).asin();
    let tb = (12.0_f64 / 21.0).acos();
    let arc = |a0: f64, a1: f64| -> Vec<[f64; 2]> {
        (0..=32)
            .map(|i| at(a0 + (a1 - a0) * f64::from(i) / 32.0))
            .collect()
    };
    m.extrude(2, c, &arc(ta, PI - ta), [h - sw, h + sw], ink::CRADLE);
    m.extrude(2, c, &arc(PI - tb, PI + tb), [h - sw, h + sw], ink::CRADLE);
}

/// How far the crown stands out from the case: a 1.5 mm neck, then a
/// fluted head 3.2 long and 7.2 across.
pub(crate) const CROWN_OUT: f64 = 4.2;

/// The illustrative watch on the cradle's flat, crown down into the clamp
/// at 3 Down, 12 toward +X (so 12 is up at 6 Down). The dial shows 12, 3, 6 and 9
/// and the crown stands out, so the way the watch faces reads at a glance
/// (the owner, 11 Dec). No brand.
fn watch(m: &mut Mesh, cx: f64, fy: f64, wz: f64) {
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
    m.lathe(1, wz, cx, &case, ink::STEEL, 48);
    m.cylinder(1, [wz, cx], [fy + 11.4, fy + 11.6], 16.6, ink::DIAL, 48);
    let dy = fy + 11.6;
    // The numerals: up toward 12 (+X), right toward 3 (−Z here; the flip
    // mirrors Y, so 3 ends up on the user's right).
    for (text, x, z) in [
        ("12", cx + 12.3, wz),
        ("3", cx, wz - 12.9),
        ("6", cx - 12.3, wz),
        ("9", cx, wz + 12.9),
    ] {
        numeral(m, text, [x, z], [dy, dy + 0.2]);
    }
    // The hands at 3 o'clock: minute to 12, hour to 3, and the boss.
    let hy = [dy + 0.3, dy + 0.6];
    m.cuboid([cx - 0.5, cx + 9.0], hy, [wz - 0.55, wz + 0.55], ink::HAND);
    m.cuboid(
        [cx - 0.9, cx + 0.9],
        [dy + 0.3, dy + 0.55],
        [wz - 8.6, wz + 0.5],
        ink::HAND,
    );
    m.cylinder(1, [wz, cx], [dy + 0.3, dy + 0.7], 1.3, ink::HAND, 16);
    // The crown on the 3 side: a neck, then a fluted head.
    let at = [cx, fy + 6.2];
    m.cylinder(2, at, [wz - 21.0, wz - 19.5], 1.6, ink::STEEL, 16);
    let flutes: Vec<[f64; 2]> = (0..32)
        .map(|i| {
            let (t, r) = (
                i as f64 / 32.0 * std::f64::consts::TAU,
                if i % 2 == 1 { 3.1 } else { 3.6 },
            );
            [r * t.cos(), r * t.sin()]
        })
        .collect();
    m.extrude(
        2,
        at,
        &flutes,
        [wz - 20.0 - CROWN_OUT, wz - 21.0],
        ink::CROWN,
    );
}

/// A numeral's strokes, in a 0.6 wide, 1 high box (u right, v up).
fn glyph(ch: char) -> Vec<Vec<[f64; 2]>> {
    let arc = |cu: f64, cv: f64, r: f64, a: [f64; 2], n: usize| -> Vec<[f64; 2]> {
        (0..=n)
            .map(|i| {
                let t = (a[0] + (a[1] - a[0]) * i as f64 / n as f64).to_radians();
                [cu + r * t.cos(), cv + r * t.sin()]
            })
            .collect()
    };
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
fn numeral(m: &mut Mesh, text: &str, c: [f64; 2], y: [f64; 2]) {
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
fn stroke(m: &mut Mesh, a: [f64; 2], b: [f64; 2], w: f64, y: [f64; 2]) {
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    if len < 1e-6 {
        return;
    }
    let (nx, nz) = (
        -(b[1] - a[1]) / len * w / 2.0,
        (b[0] - a[0]) / len * w / 2.0,
    );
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

/// A point written with Y toward the user, in the model's frame (+Y away).
pub(crate) fn flip(p: V3) -> V3 {
    [p[0], -p[1], p[2]]
}

impl Model {
    /// The reference stand, with the owner's spacer (riser 98).
    pub(crate) fn reference() -> Model {
        let levels = [level0(), level1(), level2()].map(|m| {
            (m.0.into_iter())
                .map(|t| Tri {
                    p: t.p.map(flip),
                    ink: t.ink,
                })
                .collect()
        });
        Model { levels }
    }

    /// Every triangle at `pose`, in world mm.
    pub(crate) fn posed(&self, pose: Pose) -> Vec<Tri> {
        (self.levels.iter().enumerate())
            .flat_map(|(lv, tris)| {
                tris.iter().map(move |t| Tri {
                    p: t.p.map(|v| pose.place(v, lv)),
                    ink: t.ink,
                })
            })
            .collect()
    }
}

/// The lead's radius, mm.
const LEAD_R: f64 = 2.5;
/// How far the lead runs straight out of the rotation servo's port, mm.
const LEAD_OUT: f64 = 8.0;
/// The lead's way round the rotation axis: on a cylinder this far from
/// the axis (clear of every part that turns with the rotation, which
/// reach 21 mm), winding round it between these two distances toward the
/// user (from just in front of the rotation servo's front face, 16, to
/// well short of the tilt port, at 45.5, so it bends in gently), mm.
const LEAD_ARC_R: f64 = 28.0;
const LEAD_WRAP: [f64; 2] = [18.5, 30.0];

/// The lead's two ports, written with Y toward the user, as the model
/// has them: the rotation servo's second port, at its back (level 0; the
/// lead leaves it along −Y), and the tilt servo's port, on the side that
/// is its top at 6 down, at the middle of that face (level 1; the lead
/// leaves it along +X, up, as on the owner's stand, #3216).
fn lead_port_points() -> [V3; 2] {
    use dims::*;
    [[-5.0, -16.0, r() + 21.23], [16.0, 45.5, h()]]
}

/// The lead's two ends at `pose`, each a point and the way the lead
/// leaves it, for tests.
#[cfg(test)]
pub(crate) fn lead_ports(pose: Pose) -> [(V3, V3); 2] {
    let [p0, p1] = lead_port_points();
    let end = |p: V3, n: V3, lv: usize| {
        let at = pose.place(flip(p), lv);
        let out = pose.place(flip([p[0] + n[0], p[1] + n[1], p[2] + n[2]]), lv);
        (at, unit(sub(out, at)))
    };
    [end(p0, [0.0, -1.0, 0.0], 0), end(p1, [1.0, 0.0, 0.0], 1)]
}

/// The lead's centre line at `pose`, in one fixed shape with no state and
/// nothing solved: out of the rotation servo's port at its back, up and
/// forward over its top (fixed, level 0), then on a cylinder round the
/// rotation axis, winding as the rotation winds it, and in to the tilt
/// servo's port on its top (turning with the rotation, level 1). At 6
/// down it is unwound: one arch in one plane from one servo's top to the
/// other's, as on the owner's stand (#3216). It winds on the cylinder
/// smoothly, leaving the run over the top and coming to the run in along
/// them, so it has no corner and never folds back. Points every 2 mm or
/// less.
pub(crate) fn lead_path(pose: Pose) -> Vec<V3> {
    use dims::*;
    let h = h();
    let r = LEAD_ARC_R;
    let [port0, port1] = lead_port_points();
    let w0 = |p: V3| pose.place(flip(p), 0);
    let w1 = |p: V3| pose.place(flip(p), 1);
    // Out of the rotation port, up behind the servo to straight above the
    // axis, and forward over its top to where the wrap starts.
    let mut corners = vec![
        w0(port0),
        w0([port0[0], port0[1] - LEAD_OUT, port0[2]]),
        w0([0.0, port0[1] - LEAD_OUT, h + r]),
        w0([0.0, LEAD_WRAP[0], h + r]),
    ];
    // The wrap, in the world: its angle about the axis from the fixed end
    // to the end that turns, unwound at rest; the rotation winds it on
    // from there, as the lead winds.
    let angle = |p: V3| (p[2] - h).atan2(p[0]);
    let start = corners[3];
    let wrap_end = [r, LEAD_WRAP[1], h];
    let rest = timegrapher_core::stand::setup::rest_pose().rotation_deg;
    let at_rest = Pose {
        rotation_deg: rest,
        tilt_deg: pose.tilt_deg,
    };
    let pi = std::f64::consts::PI;
    let unwound = angle(at_rest.place(flip(wrap_end), 1)) - angle(start);
    let unwound = (unwound + pi).rem_euclid(2.0 * pi) - pi;
    let sweep = unwound - (pose.rotation_deg - rest).to_radians();
    let (from, end) = (angle(start), w1(wrap_end));
    // Along the axis evenly, round it on a smooth step: no turn at either
    // end, so the wrap leaves one straight run and joins the next along
    // them. Its steps are kept to 1.5 mm at the steepest.
    let (y0, y1) = (start[1], end[1]);
    let n = ((sweep.abs() * r * 1.5 + (y1 - y0).abs()) / 1.5)
        .ceil()
        .max(1.0) as usize;
    for i in 1..n {
        let t = i as f64 / n as f64;
        let a = from + sweep * t * t * (3.0 - 2.0 * t);
        corners.push([r * a.cos(), y0 + (y1 - y0) * t, h + r * a.sin()]);
    }
    corners.push(end);
    // From the wrap's end, on along the axis and round in to the tilt
    // port along its way out, on one curve (a cubic Bézier).
    let port = w1(port1);
    let k = LEAD_BEND;
    let p1 = [end[0], end[1] + k * (y1 - y0).signum(), end[2]];
    let p2 = w1([port1[0] + k, port1[1], port1[2]]);
    corners.extend((1..=24).map(|i| {
        let t = f64::from(i) / 24.0;
        let u = 1.0 - t;
        [0, 1, 2].map(|j| {
            u * u * u * end[j]
                + 3.0 * u * u * t * p1[j]
                + 3.0 * u * t * t * p2[j]
                + t * t * t * port[j]
        })
    }));
    // Its bends rounded, as a lead bends: out of the rotation port and
    // over that servo's top.
    let corners = rounded(&corners, &[1, 2]);
    // Every straight piece cut to 2 mm or less.
    let mut path = vec![corners[0]];
    for w in corners.windows(2) {
        let d = sub(w[1], w[0]);
        let k = (dot(d, d).sqrt() / 2.0).ceil().max(1.0) as usize;
        for i in 1..=k {
            let f = i as f64 / k as f64;
            path.push([0, 1, 2].map(|j| w[0][j] + d[j] * f));
        }
    }
    path
}

/// How far back from a corner the lead's bend starts, at most, mm.
const LEAD_BEND: f64 = 10.0;

/// The point `k` of the way from `a` to `b`.
fn along(a: V3, b: V3, k: f64) -> V3 {
    [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * k)
}

/// How far from the corner `c` toward `o` a bend starts: [`LEAD_BEND`],
/// at most half the piece, as a fraction of it.
fn bend_reach(c: V3, o: V3) -> f64 {
    let d = sub(o, c);
    (LEAD_BEND / dot(d, d).sqrt()).min(0.5)
}

/// `corners` with each one at `bends` made a curve: from [`LEAD_BEND`]
/// before it (at most half the piece) to as far after it, drawn toward
/// the corner (a quadratic Bézier), in eight pieces.
fn rounded(corners: &[V3], bends: &[usize]) -> Vec<V3> {
    let mut out = Vec::with_capacity(corners.len() + 8 * bends.len());
    for (i, &c) in corners.iter().enumerate() {
        if !bends.contains(&i) || i == 0 || i + 1 == corners.len() {
            out.push(c);
            continue;
        }
        let (prev, next) = (corners[i - 1], corners[i + 1]);
        let (from, to) = (
            along(c, prev, bend_reach(c, prev)),
            along(c, next, bend_reach(c, next)),
        );
        for k in 0..=8 {
            let t = f64::from(k) / 8.0;
            let (u, v) = (along(from, c, t), along(c, to, t));
            out.push(along(u, v, t));
        }
    }
    out
}

/// Everything drawn at `pose`: the stand's parts and the lead.
pub(crate) fn scene(model: &Model, pose: Pose) -> Vec<Tri> {
    let mut tris = model.posed(pose);
    tris.extend(lead(pose));
    tris
}

/// The lead's triangles at `pose`.
pub(crate) fn lead(pose: Pose) -> Vec<Tri> {
    (tube(&lead_path(pose), LEAD_R, 10).into_iter())
        .map(|p| Tri { p, ink: ink::LEAD })
        .collect()
}

/// The stand's two angles, degrees, as core gives them: rotation
/// clockwise from 6 Down as you look at the dial, tilt + toward dial up at 3 Down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    pub rotation_deg: f64,
    pub tilt_deg: f64,
}

impl Pose {
    /// Whether the stand was followed from `before` to here.
    fn followed_from(self, before: Pose) -> bool {
        let core = |p: Pose| timegrapher_core::stand::setup::Pose {
            tilt_deg: p.tilt_deg,
            rotation_deg: p.rotation_deg,
        };
        timegrapher_core::stand::turn::followed(core(before), core(self))
    }

    /// Where the level-`lv` point `p` (built at 3 Down) lies at this pose.
    pub(crate) fn place(self, p: V3, lv: usize) -> V3 {
        let h = dims::h();
        let mut p = p;
        if lv >= 2 {
            // −tilt about +X through the tilt axis (0, −J2, h).
            let a = (-self.tilt_deg).to_radians();
            let (s, c) = a.sin_cos();
            let (y, z) = (p[1] + dims::J2, p[2] - h);
            p = [p[0], -dims::J2 + y * c - z * s, h + y * s + z * c];
        }
        if lv >= 1 {
            // A right-hand turn about +Y through (0, 0, h); the parts are
            // built at 3 Down, a quarter turn on from 6 Down.
            let a = (self.rotation_deg - 90.0).to_radians();
            let (s, c) = a.sin_cos();
            let (x, z) = (p[0], p[2] - h);
            p = [x * c + z * s, p[1], h - x * s + z * c];
        }
        p
    }
}

/// A move the stand is drawn along, `from` one pose `to` another, in a
/// straight line through both angles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Swing {
    pub from: Pose,
    pub to: Pose,
}

impl Swing {
    /// The pose `k` of the way along: `from` at 0, `to` at 1.
    pub(crate) fn at(self, k: f64) -> Pose {
        let (a, b) = (self.from, self.to);
        Pose {
            rotation_deg: a.rotation_deg + k * (b.rotation_deg - a.rotation_deg),
            tilt_deg: a.tilt_deg + k * (b.tilt_deg - a.tilt_deg),
        }
    }
}

/// Points that frame the reference stand over its whole reach: at its
/// limit corners and poses between (rotation every eighth of its range,
/// tilt every quarter). Every picture is framed once on them, so the feet
/// stay on the same pixels whatever the pose and all the motion is the
/// stand's (owner's note, Hugh 205's ruling on #3309). Each level gives
/// only its outermost points (see [`outer`]) and the lead its path, so a
/// fit stays quick as a drag turns the view.
fn reach(model: &Model) -> Vec<V3> {
    let outer = model.levels.each_ref().map(|tris| outer(tris));
    let ([r0, r1], [t0, t1]) = (StandLimits::REFERENCE.rotation, StandLimits::REFERENCE.tilt);
    let at =
        |lo: f64, hi: f64, n: usize| (0..=n).map(move |i| lo + (hi - lo) * i as f64 / n as f64);
    let mut pts = Vec::new();
    for rotation_deg in at(r0, r1, 8) {
        for tilt_deg in at(t0, t1, 4) {
            let pose = Pose {
                rotation_deg,
                tilt_deg,
            };
            for (lv, level) in outer.iter().enumerate() {
                pts.extend(level.iter().map(|p| pose.place(*p, lv)));
            }
            pts.extend(lead_path(pose));
        }
    }
    pts
}

/// The points of `tris` furthest out along each of 400 ways spread over
/// the sphere: a few hundred points that frame the part as all its
/// thousands do, near enough.
fn outer(tris: &[Tri]) -> Vec<V3> {
    let ways = 400;
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let mut out: Vec<V3> = (0..ways)
        .filter_map(|i| {
            let z = 1.0 - 2.0 * (i as f64 + 0.5) / f64::from(ways);
            let (s, c) = (golden * i as f64).sin_cos();
            let r = (1.0 - z * z).sqrt();
            let way = [r * c, r * s, z];
            (tris.iter().flat_map(|t| t.p)).max_by(|a, b| dot(*a, way).total_cmp(&dot(*b, way)))
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out.dedup();
    out
}

/// Where the eye is: turned `yaw_deg` round from the front, `pitch_deg`
/// above the desk, looking at the stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub yaw_deg: f64,
    pub pitch_deg: f64,
}

/// `view` after a drag by `d` points: the stand turns with the hand, as
/// if held, so its near side follows a drag left or right (#3216) and
/// its top comes toward the eye on a drag down.
pub(crate) fn dragged(view: View, d: Vec2) -> View {
    View {
        yaw_deg: view.yaw_deg - f64::from(d.x) * 0.4,
        pitch_deg: (view.pitch_deg + f64::from(d.y) * 0.3).clamp(-5.0, 80.0),
    }
}

/// From the front, a little to the right and above, as the user sits at
/// the stand matching it: the dial and the servo stack both show (the
/// model's spec asks for front-right, yaw ~52°, pitch ~22°; nearer the
/// front the dial's 12 reads plainly).
pub(crate) const FRONT_RIGHT: View = View {
    yaw_deg: YAW,
    pitch_deg: PITCH,
};
const YAW: f64 = 30.0;
const PITCH: f64 = 16.0;

/// The eye's distance from what it looks at, mm, and the lens's zoom (as
/// a fraction of the image's smaller side): the preview's.
const EYE_MM: f64 = 560.0;
const ZOOM: f64 = 1.9;

/// The light, toward the user's right, the front and above.
const LIGHT: V3 = [0.45, -0.75, 0.95];

/// A camera: eye, its axes, and the image it fills.
struct Camera {
    eye: V3,
    fwd: V3,
    right: V3,
    up: V3,
    focal: f64,
    /// The pixel the line of sight falls on.
    at: [f64; 2],
    size: [usize; 2],
}

/// How much of the drawing's room the stand fills, across its narrower
/// way (Hugh 189 on #3223: the pixels go to what is matched).
const FILL: f64 = 0.85;

impl Camera {
    fn new(view: View, size: [usize; 2]) -> Camera {
        let h = dims::h();
        // What the eye looks at: in front of the riser, at the servos.
        let target = [-15.0, -45.0, h - 60.0];
        let (yaw, pitch) = (view.yaw_deg.to_radians(), view.pitch_deg.to_radians());
        let eye = [
            target[0] + EYE_MM * pitch.cos() * yaw.sin(),
            target[1] - EYE_MM * pitch.cos() * yaw.cos(),
            target[2] + EYE_MM * pitch.sin(),
        ];
        let fwd = unit(sub(target, eye));
        let right = unit([fwd[1], -fwd[0], 0.0]);
        let up = cross(right, fwd);
        Camera {
            eye,
            fwd,
            right,
            up,
            focal: size[0].min(size[1]) as f64 * ZOOM,
            at: [size[0] as f64 / 2.0, size[1] as f64 * 0.52],
            size,
        }
    }

    /// The camera zoomed and moved across so that `pts` fill [`FILL`] of
    /// the image across their narrower way, centred: the eye stays where
    /// the view puts it, so a drag still turns the stand, and the stand
    /// stays framed whichever way it is turned.
    fn fitted(mut self, pts: &[V3]) -> Camera {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for &p in pts {
            let d = sub(p, self.eye);
            let z = dot(d, self.fwd);
            if z > 1.0 {
                let uv = [dot(d, self.right) / z, dot(d, self.up) / z];
                for i in 0..2 {
                    lo[i] = lo[i].min(uv[i]);
                    hi[i] = hi[i].max(uv[i]);
                }
            }
        }
        if lo[0] >= hi[0] || lo[1] >= hi[1] {
            return self;
        }
        let (w, h) = (self.size[0] as f64, self.size[1] as f64);
        self.focal = FILL * (w / (hi[0] - lo[0])).min(h / (hi[1] - lo[1]));
        self.at = [
            w / 2.0 - self.focal * (lo[0] + hi[0]) / 2.0,
            h / 2.0 + self.focal * (lo[1] + hi[1]) / 2.0,
        ];
        self
    }

    /// The pixel `p` falls on, and its inverse depth; `None` behind the eye.
    fn project(&self, p: V3) -> Option<[f64; 3]> {
        let d = sub(p, self.eye);
        let z = dot(d, self.fwd);
        (z > 1.0).then(|| {
            [
                self.at[0] + self.focal * dot(d, self.right) / z,
                self.at[1] - self.focal * dot(d, self.up) / z,
                1.0 / z,
            ]
        })
    }
}

/// What a pixel holds, for the desk's shadow.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Nothing,
    Desk,
    Shadow,
    Part,
}

/// An image being drawn with a depth buffer.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Color32>,
    depth: Vec<f64>,
    held: Vec<Held>,
}

/// What [`Canvas::fill`] does with the pixels a triangle covers.
#[derive(Clone, Copy)]
enum Fill {
    Desk(Color32),
    Shadow,
    Part(Color32),
}

impl Canvas {
    fn new(size: [usize; 2], bg: Color32) -> Canvas {
        let n = size[0] * size[1];
        Canvas {
            w: size[0],
            h: size[1],
            px: vec![bg; n],
            depth: vec![0.0; n],
            held: vec![Held::Nothing; n],
        }
    }

    /// Fill the projected triangle `t` (pixels, inverse depth).
    fn fill(&mut self, t: [[f64; 3]; 3], how: Fill) {
        let [a, b, c] = t;
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-9 {
            return;
        }
        let lo = |i: usize| a[i].min(b[i]).min(c[i]).floor().max(0.0) as usize;
        let hi =
            |i: usize, n: usize| (a[i].max(b[i]).max(c[i]).ceil().max(0.0) as usize).min(n - 1);
        let (x0, x1, y0, y1) = (lo(0), hi(0, self.w), lo(1), hi(1, self.h));
        for y in y0..=y1 {
            let py = y as f64 + 0.5;
            for x in x0..=x1 {
                let px = x as f64 + 0.5;
                let w0 = ((b[0] - px) * (c[1] - py) - (b[1] - py) * (c[0] - px)) / area;
                let w1 = ((c[0] - px) * (a[1] - py) - (c[1] - py) * (a[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-6 || w1 < -1e-6 || w2 < -1e-6 {
                    continue;
                }
                self.put(y * self.w + x, w0 * a[2] + w1 * b[2] + w2 * c[2], how);
            }
        }
    }

    fn put(&mut self, k: usize, iz: f64, how: Fill) {
        match how {
            Fill::Shadow => {
                if self.held[k] == Held::Desk {
                    self.px[k] = scale(self.px[k], 0.55);
                    self.held[k] = Held::Shadow;
                }
            }
            Fill::Desk(c) | Fill::Part(c) => {
                if iz > self.depth[k] {
                    self.depth[k] = iz;
                    self.px[k] = c;
                    self.held[k] = match how {
                        Fill::Desk(_) => Held::Desk,
                        _ => Held::Part,
                    };
                }
            }
        }
    }
}

fn scale(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (f32::from(v) * k).round() as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

/// The colour of a face of ink `ink` with normal `n` seen from `view`:
/// lit from [`LIGHT`], with a little shine.
fn shade(ink: ink::Rgb, n: V3, view: V3) -> Color32 {
    let light = unit(LIGHT);
    let lam = dot(n, light).max(0.0);
    let half = unit([light[0] + view[0], light[1] + view[1], light[2] + view[2]]);
    let shine = dot(n, half).max(0.0).powi(24) * 0.35;
    let k = 0.34 + 0.7 * lam;
    let ch = |v: f32| ((f64::from(v) * k + shine).min(1.0) * 255.0).round() as u8;
    Color32::from_rgb(ch(ink[0]), ch(ink[1]), ch(ink[2]))
}

/// The colours of the picture's ground: the window behind, and the desk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ground {
    pub bg: Color32,
    pub desk: Color32,
}

/// Draw `tris` (world mm) from `view` into an image `size` pixels wide
/// and high, framed on `frame`: the desk, the parts' shadows on it, then
/// the parts.
pub(crate) fn draw(
    tris: &[Tri],
    frame: &[V3],
    view: View,
    size: [usize; 2],
    ground: Ground,
) -> egui::ColorImage {
    let cam = Camera::new(view, size).fitted(frame);
    let mut cv = Canvas::new(size, ground.bg);
    const DESK: f64 = 1500.0;
    const TILES: usize = 12;
    let side = 2.0 * DESK / TILES as f64;
    for i in 0..TILES {
        for j in 0..TILES {
            let (x0, y0) = (
                -DESK + side * i as f64 - 30.0,
                -DESK + side * j as f64 - 40.0,
            );
            let q = [
                [x0, y0],
                [x0 + side, y0],
                [x0 + side, y0 + side],
                [x0, y0 + side],
            ]
            .map(|[x, y]| cam.project([x, y, 0.0]));
            if let [Some(a), Some(b), Some(c), Some(d)] = q {
                cv.fill([a, b, c], Fill::Desk(ground.desk));
                cv.fill([a, c, d], Fill::Desk(ground.desk));
            }
        }
    }
    let light = unit(LIGHT);
    for t in tris {
        let on_desk = t.p.map(|p| {
            let k = p[2] / light[2];
            cam.project([p[0] - light[0] * k, p[1] - light[1] * k, 0.0])
        });
        if let [Some(a), Some(b), Some(c)] = on_desk {
            cv.fill([a, b, c], Fill::Shadow);
        }
    }
    for t in tris {
        let [a, b, c] = t.p;
        let n = cross(sub(b, a), sub(c, a));
        if dot(n, n) < 1e-18 {
            continue;
        }
        let to_eye = unit(sub(cam.eye, a));
        let mut n = unit(n);
        if dot(n, to_eye) < 0.0 {
            n = n.map(|v| -v);
        }
        let colour = shade(t.ink, n, to_eye);
        if let [Some(a), Some(b), Some(c)] = t.p.map(|p| cam.project(p)) {
            cv.fill([a, b, c], Fill::Part(colour));
        }
    }
    egui::ColorImage::new(size, cv.px)
}

/// What the drawing thread is asked to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    pose: Pose,
    /// Framed on the pose alone, for a picture that never moves (a
    /// station card's, Hugh 209 on #3326), not on the whole reach.
    still: bool,
    view: View,
    size: [usize; 2],
    ground: Ground,
}

/// The image `ask` asks for, framed on `reach` (see [`reach`]), or on
/// the pose alone if it is still.
fn image(model: &Model, reach: &[V3], ask: Ask) -> egui::ColorImage {
    let tris = scene(model, ask.pose);
    let own: Vec<V3>;
    let frame = match ask.still {
        true => {
            own = tris.iter().flat_map(|t| t.p).collect();
            &own
        }
        false => reach,
    };
    draw(&tris, frame, ask.view, ask.size, ask.ground)
}

/// The stand drawn on its own thread: the sheet asks for a pose, a view
/// and a size, and paints the last image made until the next comes.
pub(crate) struct StandDrawing {
    asks: Sender<(usize, Ask)>,
    images: Receiver<((usize, Ask), egui::ColorImage)>,
    asked: Option<Ask>,
    /// How often the stand was asked for somewhere it wasn't followed to.
    /// It goes with each ask, so a picture from before is known.
    lost: usize,
    shown: Option<((usize, Ask), egui::TextureHandle)>,
    /// The view, turned by dragging.
    pub(crate) view: View,
    /// The view a double click turns it back to.
    home: View,
}

impl StandDrawing {
    /// Start the drawing thread; it ends when this is dropped. `ctx` is
    /// asked to repaint when an image is ready.
    pub(crate) fn new(ctx: &egui::Context) -> StandDrawing {
        StandDrawing::from_view(ctx, FRONT_RIGHT)
    }

    /// [`StandDrawing::new`], seen from `home` first and after a double
    /// click.
    pub(crate) fn from_view(ctx: &egui::Context, home: View) -> StandDrawing {
        let (asks, asked) = mpsc::channel::<(usize, Ask)>();
        let (made, images) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("stand drawing".into())
            .spawn(move || {
                let model = Model::reference();
                let reach = reach(&model);
                while let Ok(mut ask) = asked.recv() {
                    // Only the latest ask matters: a drag sends many.
                    while let Ok(later) = asked.try_recv() {
                        ask = later;
                    }
                    let image = image(&model, &reach, ask.1);
                    if made.send((ask, image)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok();
        StandDrawing {
            asks,
            images,
            asked: None,
            lost: 0,
            shown: None,
            view: home,
            home,
        }
    }

    /// The view now, for tests.
    #[cfg(test)]
    pub(crate) fn view(&self) -> View {
        self.view
    }

    /// The view after a drag by `d`, as [`Self::show`] turns it, for tests.
    #[cfg(test)]
    pub(crate) fn drag(&mut self, d: Vec2) {
        self.view = dragged(self.view, d);
    }

    /// The pose last asked for, for tests.
    #[cfg(test)]
    pub(crate) fn asked(&self) -> Option<Pose> {
        self.asked.map(|a| a.pose)
    }

    /// Whether the last ask was framed on its pose alone, for tests.
    #[cfg(test)]
    pub(crate) fn asked_still(&self) -> Option<bool> {
        self.asked.map(|a| a.still)
    }

    /// Turn the view back to where it started, as a double click does.
    pub(crate) fn turn_home(&mut self) {
        self.view = self.home;
    }

    /// The pose the newest picture was made at.
    #[cfg(test)]
    pub(crate) fn made_at(&self) -> Option<Pose> {
        self.shown.as_ref().map(|((_, made), _)| made.pose)
    }

    /// The stand at `pose`, `size` points, in `ui`, framed on its whole
    /// reach; dragging turns the view, a double click turns it back.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, pose: Pose, size: Vec2) -> egui::Response {
        self.show_on(ui, pose, false, size)
    }

    /// [`Self::show`] for a picture whose pose never changes, framed on
    /// that pose alone so the stand fills it (Hugh 209 on #3326).
    pub(crate) fn show_still(
        &mut self,
        ui: &mut egui::Ui,
        pose: Pose,
        size: Vec2,
    ) -> egui::Response {
        self.show_on(ui, pose, true, size)
    }

    fn show_on(
        &mut self,
        ui: &mut egui::Ui,
        pose: Pose,
        still: bool,
        size: Vec2,
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        if resp.dragged() {
            self.view = dragged(self.view, resp.drag_delta());
        }
        if resp.double_clicked() {
            self.turn_home();
        }
        let ppp = ui.ctx().pixels_per_point();
        let px = |v: f32| ((v * ppp).round() as usize).max(2);
        let pal = crate::theme::pal(ui);
        if (self.asked).is_some_and(|last| !pose.followed_from(last.pose)) {
            self.lost += 1;
        }
        let ask = Ask {
            pose,
            still,
            view: self.view,
            size: [px(rect.width()), px(rect.height())],
            // Behind the desk, the desk's own colour: no far edge shows
            // as a horizon at any size or view (Hugh 189 on #3223).
            ground: Ground {
                bg: pal.control,
                desk: pal.control,
            },
        };
        if self.asked != Some(ask) && self.asks.send((self.lost, ask)).is_ok() {
            self.asked = Some(ask);
        }
        while let Ok((made, image)) = self.images.try_recv() {
            let opts = egui::TextureOptions::LINEAR;
            match &mut self.shown {
                Some((a, tex)) => {
                    tex.set(image, opts);
                    *a = made;
                }
                None => {
                    let tex = ui.ctx().load_texture("stand drawing", image, opts);
                    self.shown = Some((made, tex));
                }
            }
        }
        match &self.shown {
            // However far behind, while the stand is followed: blank until
            // the next, it would flash at each step of a turn.
            Some(((lost, _), tex)) if *lost == self.lost => {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
            }
            // None yet, or the last is of before the stand turned with
            // nothing drawing it: the next comes in a moment.
            _ => {
                ui.painter().rect_filled(rect, 6.0, pal.card);
            }
        }
        resp
    }
}

#[cfg(test)]
#[path = "stand_drawing_tests.rs"]
mod tests;
