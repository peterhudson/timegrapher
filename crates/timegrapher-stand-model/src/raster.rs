//! The rasteriser: posed triangles to RGBA pixels with a depth buffer, lit
//! and shaded as the approved model page draws them, the desk's shadow
//! included. Each pixel is computed alone, so the same triangles, view and
//! size give the same bytes on every computer and in the wasm build.

use crate::geom::{self, cross, dot, len, sub, unit, D2R, V3};
use crate::ink::Rgb;

/// Where the eye is: turned `yaw_deg` round from the front (+90° is the
/// user's right), `pitch_deg` above the desk, `dist_mm` from `target`,
/// with the lens's zoom as a fraction of the image's smaller side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub zoom: f64,
    pub dist_mm: f64,
    pub target: V3,
}

/// The colours behind the stand: the window behind (bytes) and the desk
/// (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub bg: [u8; 3],
    pub desk: Rgb,
}

/// The light, toward the user's right, the front and above.
const LIGHT: V3 = [0.45, -0.75, 0.95];

/// A camera: eye, its axes, and the image it fills.
struct Camera {
    eye: V3,
    fwd: V3,
    right: V3,
    up: V3,
    focal: f64,
    w: f64,
    h: f64,
}

impl Camera {
    fn new(v: &View, w: usize, h: usize) -> Camera {
        let (yaw, pitch) = (v.yaw_deg * D2R, v.pitch_deg * D2R);
        let t = v.target;
        let eye = [
            t[0] + v.dist_mm * geom::cos(pitch) * geom::sin(yaw),
            t[1] - v.dist_mm * geom::cos(pitch) * geom::cos(yaw),
            t[2] + v.dist_mm * geom::sin(pitch),
        ];
        let fwd = unit(sub(t, eye));
        let right = unit([fwd[1], -fwd[0], 0.0]);
        let up = cross(right, fwd);
        Camera {
            eye,
            fwd,
            right,
            up,
            focal: w.min(h) as f64 * v.zoom,
            w: w as f64,
            h: h as f64,
        }
    }

    /// The pixel `p` falls on, and its inverse depth (not above 0 behind
    /// the eye).
    fn project(&self, p: V3) -> [f64; 3] {
        let d = sub(p, self.eye);
        let z = dot(d, self.fwd);
        [
            self.w / 2.0 + self.focal * dot(d, self.right) / z,
            self.h * 0.52 - self.focal * dot(d, self.up) / z,
            1.0 / z,
        ]
    }
}

/// A float written into an image's byte: not a number is 0, clamped to 0
/// to 255, rounded half to even (what a browser's image data does).
fn byte(v: f64) -> u8 {
    if v.is_nan() || v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        geom::rint(v) as u8
    }
}

/// What a pixel holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    Nothing,
    Desk,
    Part,
    Shadow,
}

/// An image being drawn with a depth buffer.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
    depth: Vec<f32>,
    held: Vec<Held>,
}

/// What [`Canvas::fill`] does with the pixels a triangle covers.
#[derive(Clone, Copy)]
enum Fill {
    Desk([f64; 3]),
    Shadow,
    Part([f64; 3]),
}

impl Canvas {
    fn new(w: usize, h: usize, bg: [u8; 3]) -> Canvas {
        let n = w * h;
        let mut px = Vec::with_capacity(n * 4);
        for _ in 0..n {
            px.extend_from_slice(&[bg[0], bg[1], bg[2], 255]);
        }
        Canvas {
            w,
            h,
            px,
            depth: vec![0.0; n],
            held: vec![Held::Nothing; n],
        }
    }

    /// Fill the projected triangle `t` (pixels, inverse depth).
    fn fill(&mut self, t: [[f64; 3]; 3], how: Fill) {
        let [a, b, c] = t;
        let lo = |i: usize| a[i].min(b[i]).min(c[i]).floor().max(0.0);
        let hi = |i: usize, n: usize| a[i].max(b[i]).max(c[i]).ceil().min(n as f64 - 1.0);
        let (x0, x1, y0, y1) = (lo(0), hi(0, self.w), lo(1), hi(1, self.h));
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-9 || x1 < x0 || y1 < y0 {
            return;
        }
        let (x0, x1, y0, y1) = (x0 as usize, x1 as usize, y0 as usize, y1 as usize);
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
        let q = k * 4;
        match how {
            Fill::Shadow => {
                if self.held[k] == Held::Desk {
                    for i in 0..3 {
                        self.px[q + i] = byte(f64::from(self.px[q + i]) * 0.55);
                    }
                    self.held[k] = Held::Shadow;
                }
            }
            Fill::Desk(c) | Fill::Part(c) => {
                if iz > f64::from(self.depth[k]) {
                    self.depth[k] = iz as f32;
                    self.held[k] = match how {
                        Fill::Desk(_) => Held::Desk,
                        _ => Held::Part,
                    };
                    for (i, v) in c.iter().enumerate() {
                        self.px[q + i] = byte(*v);
                    }
                }
            }
        }
    }
}

/// A triangle to draw, in world mm, and its colour.
pub type Painted = ([V3; 3], Rgb);

/// Draw `tris` from `view` into an RGBA image `w` × `h` pixels: the desk,
/// the parts' shadows on it, then the parts.
pub fn draw(tris: &[Painted], view: &View, w: usize, h: usize, ground: &Ground) -> Vec<u8> {
    let (w, h) = (w.max(2), h.max(2));
    let cam = Camera::new(view, w, h);
    let mut cv = Canvas::new(w, h, ground.bg);
    let ahead = |q: &[[f64; 3]]| q.iter().all(|p| p[2] > 0.0);
    const DESK: f64 = 420.0;
    const TILES: usize = 8;
    let desk = ground.desk.map(|v| v * 255.0);
    for i in 0..TILES {
        for j in 0..TILES {
            let x0 = -DESK + 2.0 * DESK * i as f64 / TILES as f64 - 30.0;
            let x1 = x0 + 2.0 * DESK / TILES as f64;
            let y0 = -DESK + 2.0 * DESK * j as f64 / TILES as f64 - 40.0;
            let y1 = y0 + 2.0 * DESK / TILES as f64;
            let q = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|[x, y]| cam.project([x, y, 0.0]));
            if ahead(&q) {
                cv.fill([q[0], q[1], q[2]], Fill::Desk(desk));
                cv.fill([q[0], q[2], q[3]], Fill::Desk(desk));
            }
        }
    }
    let light = unit(LIGHT);
    for (p, _) in tris {
        let on_desk = p.map(|p| {
            let k = p[2] / light[2];
            cam.project([p[0] - light[0] * k, p[1] - light[1] * k, 0.0])
        });
        if ahead(&on_desk) {
            cv.fill(on_desk, Fill::Shadow);
        }
    }
    for (p, ink) in tris {
        let [a, b, c] = *p;
        let n = cross(sub(b, a), sub(c, a));
        let nl = len(n);
        if nl < 1e-9 {
            continue;
        }
        let mut n = [n[0] / nl, n[1] / nl, n[2] / nl];
        let vd = sub(cam.eye, a);
        if dot(n, vd) < 0.0 {
            n = n.map(|v| -v);
        }
        let lam = dot(n, light).max(0.0);
        let vl = len(vd);
        let half = [
            light[0] + vd[0] / vl,
            light[1] + vd[1] / vl,
            light[2] + vd[2] / vl,
        ];
        let hl = len(half);
        let shine = geom::pow((dot(n, half) / hl).max(0.0), 24.0) * 0.35;
        let k = 0.34 + 0.7 * lam;
        let colour = ink.map(|v| ((v * k + shine) * 255.0).min(255.0));
        let q = p.map(|p| cam.project(p));
        if ahead(&q) {
            cv.fill(q, Fill::Part(colour));
        }
    }
    cv.px
}
