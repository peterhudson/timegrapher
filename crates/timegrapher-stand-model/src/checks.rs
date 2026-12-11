//! What the model promises about its cables, measured from the same
//! cables it draws (Norm 200, #3135, Q2 and Q3). A state that fails a
//! check is a state the model can't show: the app offers no `Matches`
//! for it and treats it as not known.

use crate::cables::{ends, obstacles, Obstacles, Solved, Which, POINTS};
use crate::contact::{self, Other};
use crate::dims;
use crate::geom::{self, len, sub, V3};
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
    /// Each cable's deepest, mm (0 where it lies in nothing).
    pub depth_mm: [f64; 3],
    /// Each cable's turns round the rotation axis, plug to plug, from its
    /// end that stays put to its end that turns with the rotation (so each
    /// grows by rotation/360°).
    pub wind_turns: [f64; 3],
    /// Whether any point is not a number.
    pub nan: bool,
}

impl Report {
    /// Whether the model can show cable `w` here: its plug within
    /// [`PLUG_GAP_MM`], its surface no deeper than [`SURFACE_DEPTH_MM`],
    /// and no NaN. A cable that fails is drawn amber.
    pub fn cable_can_show(&self, w: Which) -> bool {
        let i = w as usize;
        !self.nan && self.plug_gap_mm[i] <= PLUG_GAP_MM && self.depth_mm[i] <= SURFACE_DEPTH_MM
    }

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

/// The deepest any piece of any cable's surface lies in a part, the desk
/// or another cable, each cable met at its final shape: the same contacts
/// the solver pushes on ([`contact::contacts`]).
fn deepest(cables: &Solved, o: &Obstacles) -> (Option<Depth>, [f64; 3]) {
    let mut worst: Option<Depth> = None;
    let mut each = [0.0_f64; 3];
    let all = &cables.ropes.0;
    for (i, (which, rope)) in all.iter().enumerate() {
        let others: Vec<Other> = (all.iter().enumerate())
            .filter(|(k, _)| *k != i)
            .map(|(_, (w, r))| Other {
                make: r.make,
                shape: r.shape.clone(),
                name: w.name(),
            })
            .collect();
        for c in contact::contacts(rope.make, &rope.shape, o, &others) {
            each[*which as usize] = each[*which as usize].max(c.depth);
            if worst.as_ref().is_none_or(|w| c.depth > w.mm) {
                worst = Some(Depth {
                    cable: *which,
                    piece: c.piece,
                    into: c.into.to_string(),
                    mm: c.depth,
                });
            }
        }
    }
    (worst, each)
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
    let (deepest, depth_mm) = deepest(cables, &o);
    Report {
        plug_gap_mm,
        deepest,
        depth_mm,
        wind_turns,
        nan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
