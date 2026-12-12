//! Where a cable's surface lies inside something: the stand's parts, the
//! desk, or another cable (Norm 200, #3135, Q3). One rule, used twice: the
//! solver pushes on every contact it finds here, and the checks report the
//! deepest one. Each piece's deepest point in each thing near it is found
//! exactly by [`crate::deepest`] (Norm 200 on #3144, 7645270790). The
//! first piece (in its plug) and the last two (at the far plug) are left
//! out.
//!
//! The frozen page's own search, kept only for its laying at 6 down, is
//! [`page_contacts`]: each piece's centre line searched by three-way
//! splits, with the cable's smooth stadium section (Hugh 172, 11 Dec).

use crate::cables::{Make, Obstacles, Shape};
use crate::deepest::{deepest, Meet};
use crate::geom::{add, dot, len, mul, sub, V3};

/// Three-way splits that find a piece's deepest point.
const SPLITS: usize = 30;
/// Things a piece's bounding reach misses by more than this, mm, are not
/// searched.
const NEAR_PAD_MM: f64 = 3.0;
/// A depth this small or less is no contact.
const CONTACT_FLOOR: f64 = 1e-9;
/// Below this a capsule's normal is not defined: straight up instead.
const NORMAL_FLOOR: f64 = 1e-9;
/// Every obstacle box's edges are rounded this much, mm (Hugh 172 on #3144,
/// 7637406252: the real brackets are 2 mm bent sheet and the servo cases
/// are moulded, so no real edge is sharper). It makes the distance to a box
/// smooth outside it, as the rest solver needs.
pub const EDGE_RADIUS_MM: f64 = 1.0;
/// A flat cable's stadium half-size uses √((n·w)² + this²) for |n·w|, so it
/// has no corner where the normal is square to the width (Hugh 172, same
/// comment).
pub const STADIUM_SMOOTHING: f64 = 0.01;

/// √(u² + [`STADIUM_SMOOTHING`]²), the smooth |u|, and its slope.
pub(crate) fn smooth_abs(u: f64) -> (f64, f64) {
    let v = (u * u + STADIUM_SMOOTHING * STADIUM_SMOOTHING).sqrt();
    (v, u / v)
}

/// A 3 × 3 matrix, by rows.
pub(crate) type M3 = [V3; 3];

pub(crate) const ZERO3: M3 = [[0.0; 3]; 3];

#[derive(Clone, Copy, Debug)]
pub(crate) enum Body {
    Desk,
    Capsule { a: V3, b: V3, r: f64 },
    Cuboid { c: V3, axes: [V3; 3], half: V3 },
}

/// A cable's half size toward a direction: its make and its width axis
/// at the piece.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Section {
    pub(crate) make: &'static Make,
    pub(crate) width: V3,
}

impl Section {
    /// The half-size toward `n`: round, or the flat cable's smooth
    /// stadium.
    pub(crate) fn half(&self, n: V3) -> f64 {
        let m = self.make;
        if m.flat {
            m.thick / 2.0 + (m.width - m.thick) / 2.0 * smooth_abs(dot(n, self.width)).0
        } else {
            m.width / 2.0
        }
    }
}

/// One thing a cable can lie in, with how far its own surface reaches
/// (another cable's piece) and its name for the report.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Near {
    pub(crate) body: Body,
    pub(crate) big: f64,
    pub(crate) section: Option<Section>,
    pub(crate) name: &'static str,
    /// Which part it is: the desk 0, then each capsule, then each box, in
    /// the stand's fixed order (another cable's piece: `usize::MAX`).
    pub(crate) id: usize,
    /// It as a core and a radius, for [`crate::deepest`].
    pub(crate) meet: Meet,
}

/// Another cable as the one being solved meets it.
#[derive(Clone, Debug)]
pub struct Other {
    pub make: &'static Make,
    pub shape: Shape,
    pub name: &'static str,
}

/// One contact: the piece (from the near plug), where along it (0 to 1),
/// the outward normal, the depth, mm, the flat cable's arm from its centre
/// line to the touching edge, and what it lies in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub piece: usize,
    pub at: f64,
    pub normal: V3,
    pub depth: f64,
    pub arm: Option<V3>,
    pub into: &'static str,
}

/// The signed distance from `v` to `body` (negative inside) and the
/// outward normal there.
pub(crate) fn signed_distance(v: V3, body: &Body) -> (f64, V3) {
    let (d, n, _) = field(v, body);
    (d, n)
}

/// The signed distance from `v` to `body`, its slope (the outward normal)
/// and its curvature (how the normal turns as `v` moves). A box's edges are
/// rounded by [`EDGE_RADIUS_MM`].
pub(crate) fn field(v: V3, body: &Body) -> (f64, V3, M3) {
    match *body {
        Body::Desk => (v[2], [0.0, 0.0, 1.0], ZERO3),
        Body::Capsule { a, b, r } => {
            let ab = sub(b, a);
            let l2 = dot(ab, ab);
            let u = if l2 > 0.0 {
                dot(sub(v, a), ab) / l2
            } else {
                0.0
            };
            let along = u > 0.0 && u < 1.0;
            let d = sub(v, add(a, mul(ab, u.clamp(0.0, 1.0))));
            let l = len(d);
            if l <= NORMAL_FLOOR {
                return (l - r, [0.0, 0.0, 1.0], ZERO3);
            }
            let n = mul(d, 1.0 / l);
            let axis = if along { mul(ab, 1.0 / l2.sqrt()) } else { [0.0; 3] };
            let m = [0, 1, 2].map(|i| {
                [0, 1, 2].map(|k| {
                    let eye = if i == k { 1.0 } else { 0.0 };
                    (eye - n[i] * n[k] - axis[i] * axis[k]) / l
                })
            });
            (l - r, n, m)
        }
        Body::Cuboid { c, axes, half } => {
            let rr = EDGE_RADIUS_MM;
            let d = sub(v, c);
            let local = axes.map(|e| dot(d, e));
            let e = [0, 1, 2].map(|k| local[k].abs() - (half[k] - rr));
            if e.iter().any(|x| *x > 0.0) {
                let (mut o, mut n) = (0.0, [0.0; 3]);
                for k in 0..3 {
                    if e[k] > 0.0 {
                        o += e[k] * e[k];
                        n = add(n, mul(axes[k], local[k].signum() * e[k]));
                    }
                }
                let o = o.sqrt();
                let n = mul(n, 1.0 / o);
                let m = [0, 1, 2].map(|i| {
                    [0, 1, 2].map(|k| {
                        let mut span = 0.0;
                        for (q, ax) in e.iter().zip(&axes) {
                            if *q > 0.0 {
                                span += ax[i] * ax[k];
                            }
                        }
                        (span - n[i] * n[k]) / o
                    })
                });
                return (o - rr, n, m);
            }
            let mut i = 0;
            for k in 1..3 {
                if e[k] > e[i] {
                    i = k;
                }
            }
            let n = mul(axes[i], if local[i] >= 0.0 { 1.0 } else { -1.0 });
            (e[i] - rr, n, ZERO3)
        }
    }
}

/// Whether `p` lies inside any of the parts `o` (the desk not counted).
pub fn inside(o: &Obstacles, p: V3) -> bool {
    (o.capsules.iter()).any(|&(a, b, r, _)| signed_distance(p, &Body::Capsule { a, b, r }).0 < 0.0)
        || (o.boxes.iter())
            .any(|&(c, axes, half, _)| signed_distance(p, &Body::Cuboid { c, axes, half }).0 < 0.0)
}

/// The things within `pad` + 3 mm of the box `lo`–`hi`: the desk, the
/// capsules, the boxes, then the other cables' pieces, in that order.
pub(crate) fn near_parts(o: &Obstacles, lo: V3, hi: V3, pad: f64, others: &[Other]) -> Vec<Near> {
    let near = |c: V3, e: V3| {
        (0..3).all(|k| {
            c[k] + e[k] >= lo[k] - pad - NEAR_PAD_MM && c[k] - e[k] <= hi[k] + pad + NEAR_PAD_MM
        })
    };
    let mut out = vec![Near {
        body: Body::Desk,
        big: 0.0,
        section: None,
        name: "Desk",
        id: 0,
        meet: Meet::Desk,
    }];
    for (i, &(a, b, r, name)) in o.capsules.iter().enumerate() {
        let mid = [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0);
        let ext = [0, 1, 2].map(|k| (a[k] - b[k]).abs() / 2.0 + r);
        if near(mid, ext) {
            out.push(Near {
                body: Body::Capsule { a, b, r },
                big: 0.0,
                section: None,
                name,
                id: 1 + i,
                meet: Meet::Axis { a, b, r },
            });
        }
    }
    for (i, &(c, axes, half, name)) in o.boxes.iter().enumerate() {
        let ext = [0, 1, 2].map(|k| {
            let mut t = 0.0;
            for i in 0..3 {
                t += axes[i][k].abs() * half[i];
            }
            t
        });
        if near(c, ext) {
            out.push(Near {
                body: Body::Cuboid { c, axes, half },
                big: 0.0,
                section: None,
                name,
                id: 1 + o.capsules.len() + i,
                meet: Meet::Inner {
                    c,
                    axes,
                    half: half.map(|h| (h - EDGE_RADIUS_MM).max(0.0)),
                    r: EDGE_RADIUS_MM,
                },
            });
        }
    }
    for other in others {
        let (p, f) = (&other.shape.p, &other.shape.frames);
        for j in 0..p.len() - 1 {
            let (a, b) = (p[j], p[j + 1]);
            let mid = [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0);
            let ext = [0, 1, 2].map(|k| (a[k] - b[k]).abs() / 2.0 + NEAR_PAD_MM);
            if !near(mid, ext) {
                continue;
            }
            out.push(Near {
                body: Body::Capsule { a, b, r: 0.0 },
                big: other.make.width / 2.0,
                section: Some(Section {
                    make: other.make,
                    width: f[j.min(f.len() - 1)][0],
                }),
                name: other.name,
                id: usize::MAX,
                meet: Meet::Piece {
                    core: other.make.core(&other.shape, j),
                    r: other.make.radius(),
                },
            });
        }
    }
    out
}

/// The frozen page's own contact search, used only by its laying at 6
/// down ([`crate::frozen`]): each piece's centre line searched by
/// three-way splits, with the cable's smooth stadium section. Everything
/// else uses [`contacts`].
pub(crate) fn page_contacts(make: &'static Make, s: &Shape, o: &Obstacles, others: &[Other]) -> Vec<Contact> {
    let p = &s.p;
    let n = p.len();
    let big = make.width / 2.0;
    let (mut lo, mut hi) = ([1e9; 3], [-1e9; 3]);
    for q in p {
        for k in 0..3 {
            lo[k] = f64::min(lo[k], q[k]);
            hi[k] = f64::max(hi[k], q[k]);
        }
    }
    let parts = near_parts(o, lo, hi, big, others);
    let mut out = Vec::new();
    for j in 1..=n - 3 {
        let own = Section {
            make,
            width: s.frames[j.min(s.frames.len() - 1)][0],
        };
        let (a, b) = (p[j], p[j + 1]);
        let l = len(sub(b, a));
        let at = |t: f64| add(a, mul(sub(b, a), t));
        for q in &parts {
            let s0 = signed_distance(a, &q.body).0;
            let s1 = signed_distance(b, &q.body).0;
            if (s0 + s1 - l) / 2.0 > big + q.big {
                continue;
            }
            let depth = |t: f64| {
                let (sd, nn) = signed_distance(at(t), &q.body);
                let theirs = q.section.map_or(0.0, |x| x.half(nn));
                (own.half(nn) + theirs - sd, nn)
            };
            let (mut x0, mut x1) = (0.0_f64, 1.0_f64);
            for _ in 0..SPLITS {
                let (m1, m2) = (x0 + (x1 - x0) / 3.0, x1 - (x1 - x0) / 3.0);
                if depth(m1).0 < depth(m2).0 {
                    x0 = m1;
                } else {
                    x1 = m2;
                }
            }
            let mut tb = (x0 + x1) / 2.0;
            let mut best = depth(tb);
            for te in [0.0, 1.0] {
                let d = depth(te);
                if d.0 > best.0 {
                    best = d;
                    tb = te;
                }
            }
            if best.0 > CONTACT_FLOOR {
                let arm = make.flat.then(|| {
                    let w = own.width;
                    let sg = if dot(best.1, w) < 0.0 { -1.0 } else { 1.0 };
                    mul(w, sg * (make.width - make.thick) / 2.0)
                });
                out.push(Contact {
                    piece: j,
                    at: tb,
                    normal: best.1,
                    depth: best.0,
                    arm,
                    into: q.name,
                });
            }
        }
    }
    out
}

/// Every piece's deepest point in each thing near the cable `make` laid
/// as `s`, against the parts `o` and the cables `others`, found exactly
/// ([`crate::deepest`]): the one depth the rest solver pushes on and the
/// sweep checks (Norm 200 on #3144, 7645270790).
pub fn contacts(make: &'static Make, s: &Shape, o: &Obstacles, others: &[Other]) -> Vec<Contact> {
    let p = &s.p;
    let n = p.len();
    let big = make.width / 2.0;
    let (mut lo, mut hi) = ([1e9; 3], [-1e9; 3]);
    for q in p {
        for k in 0..3 {
            lo[k] = f64::min(lo[k], q[k]);
            hi[k] = f64::max(hi[k], q[k]);
        }
    }
    let parts = near_parts(o, lo, hi, big, others);
    let mut out = Vec::new();
    for j in 1..=n - 3 {
        let core = make.core(s, j);
        let (a, b) = (p[j], p[j + 1]);
        let l = len(sub(b, a));
        for q in &parts {
            let s0 = signed_distance(a, &q.body).0;
            let s1 = signed_distance(b, &q.body).0;
            if (s0 + s1 - l) / 2.0 > big + q.big {
                continue;
            }
            let deep = deepest(&core, &q.meet);
            let depth = deep.depth(make.radius(), &q.meet);
            if depth > CONTACT_FLOOR {
                out.push(Contact {
                    piece: j,
                    at: deep.t,
                    normal: deep.n,
                    depth,
                    arm: make.flat.then(|| mul(core.w, deep.u * core.reach)),
                    into: q.name,
                });
            }
        }
    }
    out
}
