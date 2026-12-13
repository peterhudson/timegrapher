//! What must match between the model and the real stand: the cables'
//! topology, never their loops' shapes (#3135 spec rev 3, section 5;
//! Norm 200 on #3144, comments 7636050246 and 7636666390).
//!
//! A state's word holds, for each cable:
//! - its **hub count**: its signed crossings of the hub's cut, the
//!   half-plane bounded by the rotation axis that points straight down,
//!   over the axis's solid span (the rotation servo's back face to the
//!   tilt servo's far face). The cut's edge lies inside solid parts, so a
//!   count changes only when a loop passes over an end of the hub: a real
//!   wind or unwind;
//! - **which side of each part** it passes: its crossings, in order, of
//!   one fixed cut half-plane per part, each signed, with adjacent
//!   opposite crossings of one cut cancelled;
//! - **cable over cable**: where two cables cross, seen along the rotation
//!   axis, which is in front.
//!
//! The microphone cable's **faded run**, from where it leaves the turning
//! parts to the desk, is out of the word: its crossings, and any other
//! cable's crossings of it.

use crate::cables::{Obstacles, Solved, Which, POINTS};
use crate::dims;
use crate::geom::{add, cross, dot, len, mul, sub, unit, V3};
use crate::parts::Model;
use crate::pose::{self, State};

/// The hub's solid span along the rotation axis, build frame y (toward the
/// user), mm: the rotation servo's back face to the tilt servo's far face.
pub const HUB_SPAN_Y: [f64; 2] = [-16.0, 71.5];
/// The thickest cable's radius, mm: every point of the hub's span lies at
/// least this deep inside the stand's parts.
pub const HUB_SOLID_MM: f64 = 2.75;
/// The microphone cable's radius, mm: the turning parts' cylinder is this
/// much wider than their farthest vertex.
pub const MIC_RADIUS_MM: f64 = 2.5;
/// The parts whose sides a cable's word records (spec rev 3, section 5,
/// item 2): the silver tube, the cradle, the horn, the riser, the base's
/// legs and each servo's body.
pub const SIDE_PARTS: [&str; 9] = [
    "Silver tube",
    "Cradle",
    "Rudder plate",
    "Riser",
    "Left leg",
    "Right leg",
    "Back bar",
    "Rotation servo",
    "Tilt servo",
];
/// A cut half-plane reaches this far past its part's edge, mm (the frozen
/// page's sweep).
const CUT_BEYOND_MM: f64 = 8.0;
const CUT_OUT_MM: f64 = 40.0;

/// One cable's word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CableWord {
    pub hub: i32,
    /// Crossings in order: a part's name and `+` or `-`, or another
    /// cable's name and `front` or `behind`.
    pub sides: Vec<String>,
}

/// The word of all three cables, in [`Which::ALL`] order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word(pub Vec<CableWord>);

/// A cut: a half-plane through `o` with normal `n`, reaching from `o`
/// along `u` up to `out`, and along `a` within `half` either way.
struct Cut {
    name: &'static str,
    o: V3,
    n: V3,
    u: V3,
    a: V3,
    half: f64,
    out: f64,
}

/// The hub's cut in the world: the axis is fixed under rotation, so this
/// is the same at every state.
fn hub_cut() -> Cut {
    let h = dims::h();
    // World y runs away from the user, so the build span flips.
    let (y0, y1) = (-HUB_SPAN_Y[1], -HUB_SPAN_Y[0]);
    Cut {
        name: "hub",
        o: [0.0, (y0 + y1) / 2.0, h],
        n: [1.0, 0.0, 0.0],
        u: [0.0, 0.0, -1.0],
        a: [0.0, 1.0, 0.0],
        half: (y1 - y0) / 2.0,
        out: f64::INFINITY,
    }
}

/// One cut per side part, posed at `s` with the parts: a box's through its
/// centre across its first axis, out along its third; a capsule's through
/// its axis, out across it.
fn side_cuts(o: &Obstacles) -> Vec<Cut> {
    let mut out = Vec::new();
    for &(c, axes, half, name) in &o.boxes {
        if SIDE_PARTS.contains(&name) {
            out.push(Cut {
                name,
                o: c,
                n: axes[0],
                u: axes[2],
                a: axes[1],
                half: half[1] + CUT_BEYOND_MM,
                out: half[2] + CUT_OUT_MM,
            });
        }
    }
    for &(a, b, r, name) in &o.capsules {
        if !SIDE_PARTS.contains(&name) {
            continue;
        }
        let d = unit(sub(b, a));
        let mut n = cross(d, [0.0, 0.0, 1.0]);
        if len(n) < 0.2 {
            n = cross(d, [1.0, 0.0, 0.0]);
        }
        let n = unit(n);
        out.push(Cut {
            name,
            o: mul(add(a, b), 0.5),
            n,
            u: cross(n, d),
            a: d,
            half: len(sub(b, a)) / 2.0 + CUT_BEYOND_MM,
            out: r + CUT_OUT_MM,
        });
    }
    out
}

/// Where piece `p`–`q` crosses `cut`, signed: +1 from its back to its
/// front (along `n`), −1 the other way, 0 for no crossing.
fn crossing(p: V3, q: V3, cut: &Cut) -> i32 {
    let (s0, s1) = (dot(sub(p, cut.o), cut.n), dot(sub(q, cut.o), cut.n));
    if s0 * s1 >= 0.0 {
        return 0;
    }
    let x = add(p, mul(sub(q, p), s0 / (s0 - s1)));
    let v = sub(x, cut.o);
    let along = dot(v, cut.u);
    if along < 0.0 || along > cut.out || dot(v, cut.a).abs() > cut.half {
        return 0;
    }
    if s1 > s0 {
        1
    } else {
        -1
    }
}

/// The first piece of the microphone cable's faded run (counted from the
/// brass cap), or [`POINTS`] − 1 when it has none: the piece after the last
/// one with an end inside the turning parts' cylinder. The cylinder is
/// about the rotation axis, over the turning parts' span along it, as wide
/// as their farthest vertex plus [`MIC_RADIUS_MM`]; it is drawn from the
/// parts at `s`, not from contacts.
pub fn faded_from(model: &Model, s: &State, mic: &[V3]) -> usize {
    let h = dims::h();
    let (mut r, mut y0, mut y1) = (0.0_f64, f64::INFINITY, f64::NEG_INFINITY);
    for part in model.parts.iter().filter(|p| p.moves.level >= 1) {
        for t in &part.tris {
            for &v in &t.p {
                let w = pose::world(v, part.moves, s);
                r = r.max(crate::geom::hypot2(w[0], w[2] - h));
                y0 = y0.min(w[1]);
                y1 = y1.max(w[1]);
            }
        }
    }
    let r = r + MIC_RADIUS_MM;
    let inside = |p: V3| p[1] >= y0 && p[1] <= y1 && crate::geom::hypot2(p[0], p[2] - h) <= r;
    let last = (0..mic.len() - 1)
        .rev()
        .find(|&j| inside(mic[j]) || inside(mic[j + 1]));
    last.map_or(0, |j| j + 1).min(POINTS - 1)
}

/// The points of each cable the checks look at: all of them, but the
/// microphone cable's only up to its faded run.
pub fn checked(cables: &Solved, faded: usize) -> Vec<&[V3]> {
    (cables.ropes.0.iter())
        .map(|(w, r)| match w {
            Which::Microphone => &r.shape.p[..=faded],
            _ => &r.shape.p[..],
        })
        .collect()
}

/// A cable's hub count over all of its points `p` (the microphone
/// cable's whole length, faded run included, as the sweep records it:
/// Hugh 172 on #3144, 7651422656).
pub fn hub_count(p: &[V3]) -> i32 {
    let hub = hub_cut();
    (0..p.len() - 1)
        .map(|j| crossing(p[j], p[j + 1], &hub))
        .sum()
}

/// The word of `cables` at `s`, the microphone cable's run from piece
/// `faded` on left out.
pub fn word(cables: &Solved, o: &Obstacles, faded: usize) -> Word {
    word_by(cables, o, faded, false)
}

/// The word with a cable-over-cable crossing counted only where the two
/// centrelines lie more than the sum of their least half-sizes apart along
/// the view, the cables not touching (Hugh 172 and Norm 200 on #3183,
/// 7667874861 and 7667879601 item 5). For the report: it checks the
/// owner's decision that the touching crossings are artefacts.
pub fn word_apart(cables: &Solved, o: &Obstacles, faded: usize) -> Word {
    word_by(cables, o, faded, true)
}

fn word_by(cables: &Solved, o: &Obstacles, faded: usize, apart: bool) -> Word {
    let pts = checked(cables, faded);
    let hub = hub_cut();
    let cuts = side_cuts(o);
    let mut out = Vec::new();
    for (ci, p) in pts.iter().enumerate() {
        let mut count = 0;
        let mut sides: Vec<(&str, i32)> = Vec::new();
        for j in 0..p.len() - 1 {
            count += crossing(p[j], p[j + 1], &hub);
            for cut in &cuts {
                let sign = crossing(p[j], p[j + 1], cut);
                if sign == 0 {
                    continue;
                }
                match sides.last() {
                    Some(&(name, last)) if name == cut.name && last == -sign => {
                        sides.pop();
                    }
                    _ => sides.push((cut.name, sign)),
                }
            }
        }
        let mut words: Vec<String> = (sides.iter())
            .map(|(n, s)| format!("{n}{}", if *s > 0 { '+' } else { '-' }))
            .collect();
        words.extend(over(p, &pts, ci, &cables.ropes.0, apart));
        out.push(CableWord {
            hub: count,
            sides: words,
        });
    }
    Word(out)
}

/// Where cable `ci` crosses each later cable, seen along the rotation axis
/// (world y): the other cable's name, and whether `ci` is in front (nearer
/// the user, smaller y) or behind.
fn over(
    p: &[V3],
    pts: &[&[V3]],
    ci: usize,
    all: &[(Which, crate::cables::Rope)],
    apart: bool,
) -> Vec<String> {
    let least = |w: Which| {
        let m = w.make();
        if m.flat { m.thick } else { m.width }
    } / 2.0;
    let mut out = Vec::new();
    for (oi, q) in pts.iter().enumerate().skip(ci + 1) {
        let touch = least(all[ci].0) + least(all[oi].0);
        for j in 0..p.len() - 1 {
            for k in 0..q.len() - 1 {
                let (a, b, c, d) = (p[j], p[j + 1], q[k], q[k + 1]);
                let den = (b[0] - a[0]) * (d[2] - c[2]) - (b[2] - a[2]) * (d[0] - c[0]);
                if den.abs() < 1e-12 {
                    continue;
                }
                let u = ((c[0] - a[0]) * (d[2] - c[2]) - (c[2] - a[2]) * (d[0] - c[0])) / den;
                let v = ((c[0] - a[0]) * (b[2] - a[2]) - (c[2] - a[2]) * (b[0] - a[0])) / den;
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                    continue;
                }
                let ya = a[1] + (b[1] - a[1]) * u;
                let yc = c[1] + (d[1] - c[1]) * v;
                if apart && (ya - yc).abs() <= touch {
                    continue;
                }
                let side = if ya < yc { "front" } else { "behind" };
                out.push(format!("{} {side}", all[oi].0.name()));
            }
        }
    }
    out
}

/// How deep the axis point at build `y` lies inside the parts at 6 down:
/// the largest radius out to which the parts hold every point along each of
/// `dirs` from it, tested `step` mm apart (0 when the point itself is
/// outside).
pub fn axis_depth(o: &Obstacles, y: f64, dirs: &[V3], step: f64) -> f64 {
    let c = pose::world([0.0, y, dims::h()], pose::level(0), &State::SIX_DOWN);
    let solid = |p: V3| crate::contact::inside(o, p);
    if !solid(c) {
        return 0.0;
    }
    let mut r = 0.0;
    loop {
        let next = r + step;
        if !dirs.iter().all(|d| solid(add(c, mul(*d, next)))) {
            return r;
        }
        r = next;
        if r > 50.0 {
            return r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cables::obstacles;

    /// The hub's span is solid (Norm 200 on #3144, 7636050246): at every
    /// axis point along it, 0.25 mm apart, the stand's parts hold a disc
    /// of the thickest cable's radius square to the axis, tested in 32
    /// directions on circles 0.05 mm apart. So no cable crosses the cut's
    /// edge inside the span. (The span ends on the rotation servo's back
    /// face, so a ball there would reach out of it; across the axis is
    /// what a crossing needs.) A gap is fixed by adding the missing part,
    /// never by a shorter span.
    #[test]
    fn the_hub_span_is_solid() {
        let o = obstacles(&State::SIX_DOWN);
        let dirs: Vec<V3> = (0..32)
            .map(|k| {
                let a = crate::geom::PI * k as f64 / 16.0;
                [crate::geom::cos(a), 0.0, crate::geom::sin(a)]
            })
            .collect();
        let mut thin = Vec::new();
        let n = ((HUB_SPAN_Y[1] - HUB_SPAN_Y[0]) / 0.25).round() as usize;
        for k in 0..=n {
            // The span's ends lie on part faces: test just inside them.
            let y = (HUB_SPAN_Y[0] + (HUB_SPAN_Y[1] - HUB_SPAN_Y[0]) * k as f64 / n as f64)
                .clamp(HUB_SPAN_Y[0] + 1e-9, HUB_SPAN_Y[1] - 1e-9);
            let d = axis_depth(&o, y, &dirs, 0.05);
            if d < HUB_SOLID_MM {
                thin.push((y, d));
            }
        }
        assert!(
            thin.is_empty(),
            "the hub's span is thinner than {HUB_SOLID_MM} mm at {thin:?}"
        );
    }
}
