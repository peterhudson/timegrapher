//! What the model promises about its cables, measured from the same
//! cables it draws (Norm 200, #3135, Q2 and Q3). A state that fails a
//! check is a state the model can't show: the app offers no `Matches`
//! for it and treats it as not known.

use crate::cables::{ends, obstacles, Obstacles, Rope, Solved, Which, POINTS};
use crate::dims;
use crate::geom::{self, dot, len, segment_segment, sub, V3};
use crate::pose::State;

/// The most a cable's end may miss its plug, mm, at both ends of each
/// cable, after the solve (Norm 200, Q3: 0.25% of a servo cable, which
/// separates a converged slack cable from one pulling on its plug).
pub const PLUG_GAP_MM: f64 = 0.5;
/// The most a cable's surface may lie inside a part or another cable,
/// mm, measured piece by piece (Norm 200, Q3).
pub const SURFACE_DEPTH_MM: f64 = 0.3;
/// Over one 2° step, no cable point may move more than the larger of this
/// and [`SNAP_PART_FACTOR`] times the largest move of any part vertex in
/// that step (Norm 200, Q3).
pub const SNAP_FLOOR_MM: f64 = 3.0;
pub const SNAP_PART_FACTOR: f64 = 1.5;
/// A cable's wind round the rotation axis must equal its 6-down value
/// plus rotation/360° within this many turns (Norm 200, Q2).
pub const WIND_TOLERANCE_TURNS: f64 = 0.5;

/// How deep a cable's surface lies in one thing, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Depth {
    pub cable: Which,
    /// The piece, 0 at the near plug.
    pub piece: usize,
    /// A part's name, or "Desk", or the other cable's name.
    pub into: String,
    pub mm: f64,
}

/// The checks on one solved state.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// Each cable's misfit at its far plug, mm (its near end is laid from
    /// its plug, so misses by 0).
    pub plug_gap_mm: [f64; 3],
    /// The deepest a cable's surface lies in anything.
    pub deepest: Option<Depth>,
    /// Each cable's turns round the rotation axis, plug to plug, from its
    /// end that stays put to its end that turns with the rotation (so each
    /// grows by rotation/360°).
    pub wind_turns: [f64; 3],
    /// Whether any point is not a number.
    pub nan: bool,
}

impl Report {
    /// Whether the model can show this state: every plug within
    /// [`PLUG_GAP_MM`], no surface deeper than [`SURFACE_DEPTH_MM`], no NaN.
    pub fn can_show(&self) -> bool {
        !self.nan
            && self.plug_gap_mm.iter().all(|g| *g <= PLUG_GAP_MM)
            && self
                .deepest
                .as_ref()
                .is_none_or(|d| d.mm <= SURFACE_DEPTH_MM)
    }
}

fn name(w: Which) -> &'static str {
    match w {
        Which::Controller => "Controller cable",
        Which::Tilt => "Tilt cable",
        Which::Microphone => "Microphone cable",
    }
}

/// The parts each cable plugs into, near end then far: the end pieces
/// are not checked against the part their plug sits in.
fn plugged_into(w: Which) -> [&'static str; 2] {
    match w {
        Which::Controller => ["Controller", "Rotation servo"],
        Which::Tilt => ["Rotation servo", "Tilt servo"],
        Which::Microphone => ["Brass cap", "Desk"],
    }
}

/// How far the cable's surface reaches from its centre line toward
/// direction `n` at piece `j`: a flat cable's rounded oblong (half width
/// across its width, half thickness across its thickness), a round
/// cable's radius.
fn reach(rope: &Rope, j: usize, n: V3) -> f64 {
    let m = rope.make;
    if !m.flat {
        return m.width / 2.0;
    }
    let f = rope.shape.frames[j.min(rope.shape.frames.len() - 1)];
    let r = m.thick / 2.0;
    let (a, b) = (dot(n, f[0]), dot(n, f[1]));
    (m.width / 2.0 - r) * a.abs() + r * geom::hypot2(a, b)
}

/// The unit vector from `from` to `to`, or straight up when they meet.
fn toward(from: V3, to: V3) -> V3 {
    let d = sub(to, from);
    let l = len(d);
    if l > 1e-12 {
        [d[0] / l, d[1] / l, d[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// The signed distance from `p` to an oriented box (negative inside).
fn box_distance(p: V3, c: V3, axes: &[V3; 3], half: V3) -> f64 {
    let d = sub(p, c);
    let q: [f64; 3] = [0, 1, 2].map(|k| dot(d, axes[k]).abs() - half[k]);
    let out = [q[0].max(0.0), q[1].max(0.0), q[2].max(0.0)];
    len(out) + q[0].max(q[1]).max(q[2]).min(0.0)
}

/// The least signed distance from the piece `a`–`b` to a box, and the
/// point of the piece where it falls: the distance is convex along the
/// piece, so a fixed number of three-way splits finds it.
fn piece_box(a: V3, b: V3, c: V3, axes: &[V3; 3], half: V3) -> (f64, V3) {
    let at = |t: f64| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let f = |t: f64| box_distance(at(t), c, axes, half);
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..80 {
        let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if f(m1) <= f(m2) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    let t = (lo + hi) / 2.0;
    (f(t), at(t))
}

/// The deepest any piece of any cable's surface lies in a part, the desk
/// or another cable.
fn deepest(cables: &Solved, o: &Obstacles) -> Option<Depth> {
    let mut worst: Option<Depth> = None;
    let mut note = |cable: Which, piece: usize, into: &str, mm: f64| {
        if worst.as_ref().is_none_or(|w| mm > w.mm) {
            worst = Some(Depth {
                cable,
                piece,
                into: into.to_string(),
                mm,
            });
        }
    };
    for (which, rope) in &cables.ropes.0 {
        let p = &rope.shape.p;
        let plugs = plugged_into(*which);
        for j in 0..POINTS - 1 {
            let (a, b) = (p[j], p[j + 1]);
            let skip =
                |part: &str| (j == 0 && part == plugs[0]) || (j == POINTS - 2 && part == plugs[1]);
            if !skip("Desk") {
                let z = a[2].min(b[2]);
                note(*which, j, "Desk", reach(rope, j, [0.0, 0.0, -1.0]) - z);
            }
            for &(c0, c1, r, part) in &o.capsules {
                if skip(part) {
                    continue;
                }
                let (d, on_piece, on_axis) = segment_segment(a, b, c0, c1);
                let n = toward(on_piece, on_axis);
                note(*which, j, part, reach(rope, j, n) - (d - r));
            }
            for (c, axes, half, part) in &o.boxes {
                if skip(part) {
                    continue;
                }
                let (d, at) = piece_box(a, b, *c, axes, *half);
                let n = toward(at, *c);
                note(*which, j, part, reach(rope, j, n) - d);
            }
        }
    }
    for (i, (wa, ra)) in cables.ropes.0.iter().enumerate() {
        for (wb, rb) in cables.ropes.0.iter().skip(i + 1) {
            for j in 0..POINTS - 1 {
                for k in 0..POINTS - 1 {
                    let (pa, pb) = (&ra.shape.p, &rb.shape.p);
                    let (d, qa, qb) = segment_segment(pa[j], pa[j + 1], pb[k], pb[k + 1]);
                    let n = toward(qa, qb);
                    let r = reach(ra, j, n) + reach(rb, k, n.map(|v| -v));
                    note(*wa, j, name(*wb), r - d);
                }
            }
        }
    }
    worst
}

/// A cable's turns round the rotation axis along `points`: the summed
/// change of its angle about the axis, over a full turn, + clockwise as
/// seen from the front (the way + rotation turns).
pub fn wind(points: &[V3]) -> f64 {
    let h = dims::h();
    let angle = |p: V3| geom::atan2(p[0], p[2] - h);
    let mut sum = 0.0;
    for w in points.windows(2) {
        let mut d = angle(w[1]) - angle(w[0]);
        while d > geom::PI {
            d -= geom::TAU;
        }
        while d < -geom::PI {
            d += geom::TAU;
        }
        sum += d;
    }
    sum / geom::TAU
}

/// The checks on `cables`, solved for `s`.
pub fn check(cables: &Solved, s: &State) -> Report {
    let o = obstacles(s);
    let e = ends(s);
    let mut plug_gap_mm = [0.0; 3];
    let mut wind_turns = [0.0; 3];
    let mut nan = false;
    for (which, rope) in &cables.ropes.0 {
        let (_, far) = which.ends(&e);
        let i = *which as usize;
        plug_gap_mm[i] = len(sub(rope.shape.p[POINTS - 1], far.at));
        wind_turns[i] = if *which == Which::Microphone {
            let mut p = rope.shape.p.clone();
            p.reverse();
            wind(&p)
        } else {
            wind(&rope.shape.p)
        };
        nan |= rope.shape.p.iter().flatten().any(|v| !v.is_finite());
    }
    nan |= plug_gap_mm
        .iter()
        .chain(&wind_turns)
        .any(|v| !v.is_finite());
    Report {
        plug_gap_mm,
        deepest: deepest(cables, &o),
        wind_turns,
        nan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_negative_inside() {
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let d = box_distance([0.0, 0.0, 0.0], [0.0; 3], &axes, [1.0, 2.0, 3.0]);
        assert_eq!(d, -1.0);
        let d = box_distance([4.0, 0.0, 0.0], [0.0; 3], &axes, [1.0, 2.0, 3.0]);
        assert_eq!(d, 3.0);
    }

    #[test]
    fn a_piece_through_a_box_with_both_ends_outside_is_found() {
        // The fault Norm 200 named: both ends clear, the piece inside.
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let (d, _) = piece_box(
            [-5.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [0.0; 3],
            &axes,
            [1.0, 1.0, 1.0],
        );
        assert!((d + 1.0).abs() < 1e-9, "{d}");
    }

    #[test]
    fn one_loop_round_the_axis_is_one_turn() {
        let h = dims::h();
        let pts: Vec<V3> = (0..=36)
            .map(|i| {
                let a = f64::from(i) / 36.0 * geom::TAU;
                [10.0 * geom::sin(a), f64::from(i), h + 10.0 * geom::cos(a)]
            })
            .collect();
        assert!((wind(&pts) - 1.0).abs() < 1e-12);
    }
}
