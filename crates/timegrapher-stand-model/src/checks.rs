//! What the model promises about its cables, measured from the same
//! cables it draws (Norm 200, #3135, Q2 and Q3). A state that fails a
//! check is a state the model can't show: the app offers no `Matches`
//! for it and treats it as not known.

use crate::cables::{ends, obstacles, Obstacles, Ropes, Solved, Tenths, Which, POINTS};
use crate::contact::{self, Other};
use crate::geom::{len, mul, sub, unit, V3};
use crate::parts::Model;
use crate::pose::State;
use crate::topology::{self, Word};

/// The most a cable's end may miss its plug, mm, at both ends of each
/// cable, after the solve (Norm 200, Q3: 0.25% of a servo cable, which
/// separates a converged slack cable from one pulling on its plug).
pub const PLUG_GAP_MM: f64 = 0.5;
/// The most a cable's surface may lie inside a part or another cable,
/// mm, measured piece by piece (Norm 200, Q3).
pub const SURFACE_DEPTH_MM: f64 = 0.3;
/// Over one 2° step, no checked cable point may move more than the larger
/// of this and [`SNAP_PART_FACTOR`] times the largest move of any part
/// vertex in that step (Norm 200, Q3).
pub const SNAP_FLOOR_MM: f64 = 3.0;
pub const SNAP_PART_FACTOR: f64 = 1.5;
/// The convergence check (Norm 200 on #3144, 7636666390 item 4): this
/// many more iterations after the solve ...
pub const SETTLE_ITERATIONS: usize = 30;
/// ... move no checked point more than this, mm.
pub const SETTLE_MM: f64 = 0.1;

/// The sensitivity check (Norm 200 on #3144, 7637319718 item 5): the desk's
/// edge moved by this many mm, and separately each angle of the held state
/// by this many degrees, ...
pub const NUDGE: f64 = 1e-6;
/// ... moves no checked point more than this, mm, against the same
/// cables run the same iterations unmoved. More is a fork in the cable's
/// shape: the state can't be shown.
pub const SENSITIVITY_MM: f64 = 0.01;
/// The iterations each side runs: the exact Newton step meets a change
/// this small in one or two.
pub const SENSITIVITY_ITERATIONS: usize = 4;

/// The most any joint may bend past its limit, as a share of the limit
/// (Norm 200 on #3144, 7642675603: the limit is a stiff cubic, not a wall).
pub const BEND_OVER_MOST: f64 = 0.05;

/// What the model says where a state's path took the tilt cable to full
/// reach (Hugh 172 on #3144, 7665582518; Norm 200, 7665589285): every
/// check passes, but the model's rest there is a taut cable, not one the
/// real stand should be asked to match. Such a state is drawn with the
/// tilt cable amber and this note, and is never a stop state: the check
/// is not offered there. It returns to the stop states only on evidence
/// from the first in-app session's +340° check, never by tuning.
pub const FULL_REACH_NOTE: &str = "Model not reliable here: the tilt cable is at full reach";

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
    /// Whether each cable came to rest on every solve of its path.
    pub rested: [bool; 3],
    /// How far [`SETTLE_ITERATIONS`] more iterations move each cable's
    /// checked points, mm.
    pub settle_mm: [f64; 3],
    /// The first piece of the microphone cable's faded run.
    pub faded_from: usize,
    /// The cables' topology word.
    pub word: Word,
    /// Whether any point is not a number.
    pub nan: bool,
    /// Each cable's largest bend past its limit, as a share of the limit
    /// (0 where none is past).
    pub bend_over: [f64; 3],
    /// Whether a step of the state's path was flagged as a possible jam
    /// ([`crate::rest::JAM_GROWTH`]): the tilt cable at full reach
    /// ([`FULL_REACH_NOTE`]).
    pub full_reach: bool,
}

impl Report {
    /// Whether the model can show cable `w` here: at rest, its plug within
    /// [`PLUG_GAP_MM`], its surface no deeper than [`SURFACE_DEPTH_MM`],
    /// settled within [`SETTLE_MM`], no joint more than [`BEND_OVER_MOST`]
    /// past its limit, and no NaN. A cable that fails is
    /// drawn amber.
    pub fn cable_can_show(&self, w: Which) -> bool {
        let i = w as usize;
        !self.nan
            && self.rested[i]
            && self.plug_gap_mm[i] <= PLUG_GAP_MM
            && self.depth_mm[i] <= SURFACE_DEPTH_MM
            && self.settle_mm[i] <= SETTLE_MM
            && self.bend_over[i] <= BEND_OVER_MOST
    }

    /// Whether the model can show this state: every cable can.
    pub fn can_show(&self) -> bool {
        Which::ALL.iter().all(|w| self.cable_can_show(*w))
    }

    /// Whether cable `w` is drawn amber: the model can't show it, or it
    /// is the tilt cable at full reach.
    pub fn cable_amber(&self, w: Which) -> bool {
        !self.cable_can_show(w) || (self.full_reach && w == Which::Tilt)
    }

    /// Whether the person may be asked to confirm the stand against this
    /// state's model: it can be shown, its path never took the tilt cable
    /// to full reach, and `s` is in the operating range
    /// ([`crate::range::in_operating_range`]), the same decision the
    /// planner and park use.
    pub fn can_confirm(&self, s: &State) -> bool {
        self.can_show() && !self.full_reach && crate::range::in_operating_range(s)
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

/// The checks on `cables` (solved for the state they hold), with the
/// stand's parts `model` for the faded run.
pub fn check(model: &Model, cables: &Solved) -> Report {
    let s = cables.at.state();
    let o = obstacles(&s);
    let e = ends(&s);
    let mut plug_gap_mm = [0.0; 3];
    let mut rested = [false; 3];
    let mut nan = false;
    let mut bend_over = [0.0; 3];
    for (which, rope) in &cables.ropes.0 {
        bend_over[*which as usize] = rope.bend_over();
        let far = rope.far(*which, &e);
        let i = *which as usize;
        plug_gap_mm[i] = len(sub(rope.shape.p[POINTS - 1], far.at));
        rested[i] = rope.rested;
        nan |= rope.shape.p.iter().flatten().any(|v| !v.is_finite());
    }
    nan |= plug_gap_mm.iter().any(|v| !v.is_finite());
    let mic = &cables.ropes.rope(Which::Microphone).shape.p;
    let faded_from = topology::faded_from(model, &s, mic);
    let mut more = cables.ropes.clone();
    more.more(&s, SETTLE_ITERATIONS);
    let after = Solved {
        at: cables.at,
        ropes: more,
    };
    let (a, b) = (
        topology::checked(cables, faded_from),
        topology::checked(&after, faded_from),
    );
    let settle_mm = [0, 1, 2].map(|i| largest_move(a[i], b[i]));
    let (deepest, depth_mm) = deepest(cables, &o);
    Report {
        plug_gap_mm,
        deepest,
        depth_mm,
        rested,
        settle_mm,
        faded_from,
        word: topology::word(cables, &o, faded_from),
        nan,
        bend_over,
        full_reach: cables.ropes.0.iter().any(|(_, r)| r.jams > 0),
    }
}

/// The sensitivity of `cables` with the microphone cable's run from
/// piece `faded` left out: for each nudge (the desk's edge, then each of
/// the four angles), how far its checked points move, mm, from the same
/// cables run [`SENSITIVITY_ITERATIONS`] iterations unnudged.
pub fn sensitivity(cables: &Solved, faded: usize) -> [(&'static str, f64); 5] {
    let s = cables.at.state();
    let run = |ropes: &mut crate::cables::Ropes, at: &State| {
        ropes.more(at, SENSITIVITY_ITERATIONS);
    };
    let mut base = cables.ropes.clone();
    run(&mut base, &s);
    let base = Solved {
        at: cables.at,
        ropes: base,
    };
    let a = topology::checked(&base, faded);
    let moved = |ropes: crate::cables::Ropes| {
        let after = Solved {
            at: cables.at,
            ropes,
        };
        let b = topology::checked(&after, faded);
        (0..3).fold(0.0_f64, |m, i| m.max(largest_move(a[i], b[i])))
    };
    let desk = {
        let mut r = cables.ropes.clone();
        let out = ends(&s).desk.out;
        r.0[Which::Microphone as usize].1.far_shift = mul(unit(out), NUDGE);
        run(&mut r, &s);
        moved(r)
    };
    let angle = |f: fn(&mut State)| {
        let mut at = s;
        f(&mut at);
        let mut r = cables.ropes.clone();
        run(&mut r, &at);
        moved(r)
    };
    [
        ("desk edge", desk),
        ("rotation", angle(|t| t.rotation_deg += NUDGE)),
        ("tilt", angle(|t| t.tilt_deg += NUDGE)),
        ("tube joint", angle(|t| t.tube_joint_deg += NUDGE)),
        ("cradle joint", angle(|t| t.cradle_joint_deg += NUDGE)),
    ]
}

/// The largest distance between matching points of `a` and `b`, mm.
pub fn largest_move(a: &[V3], b: &[V3]) -> f64 {
    (a.iter().zip(b)).fold(0.0, |m, (p, q)| m.max(len(sub(*p, *q))))
}

/// The cables from `from` moved the normal way through the held states
/// `path`: one path step to each, then the last one's settle; with their
/// word. `None` for a state with an angle that is not a number.
pub fn continued(model: &Model, from: &Ropes, path: &[State]) -> Option<(Solved, Word)> {
    let last = *path.last()?;
    let mut ropes = from.clone();
    for s in path {
        ropes.step(s, crate::rest::STEP_CAP);
    }
    ropes.step(&last, crate::rest::HELD_CAP);
    let solved = Solved {
        at: Tenths::of(&last)?,
        ropes,
    };
    let mic = &solved.ropes.rope(Which::Microphone).shape.p;
    let faded = topology::faded_from(model, &last, mic);
    let word = topology::word(&solved, &obstacles(&last), faded);
    Some((solved, word))
}

/// The word of `solved` by [`topology::word_apart`]: cable-over-cable
/// crossings counted only where the cables don't touch. For the sweep's
/// report on the owner's artefact decision (#3183).
pub fn word_apart(model: &Model, solved: &Solved) -> Word {
    let s = solved.at.state();
    let mic = &solved.ropes.rope(Which::Microphone).shape.p;
    let faded = topology::faded_from(model, &s, mic);
    topology::word_apart(solved, &obstacles(&s), faded)
}

/// The overshoot test's failing directions as [`overshoot`] finds them,
/// with every word taken by [`word_apart`].
pub fn overshoot_apart(model: &Model, at: &Solved) -> Vec<&'static str> {
    let s = at.at.state();
    let word = word_apart(model, at);
    let d = OVERSHOOT_DEG;
    let past = |dr: f64, dt: f64| State {
        rotation_deg: s.rotation_deg + dr,
        tilt_deg: s.tilt_deg + dt,
        ..s
    };
    [
        ("rotation +", past(d, 0.0)),
        ("rotation -", past(-d, 0.0)),
        ("tilt +", past(0.0, d)),
        ("tilt -", past(0.0, -d)),
    ]
    .into_iter()
    .filter(|(_, p)| {
        continued(model, &at.ropes, &[*p, s]).is_none_or(|(c, _)| word_apart(model, &c) != word)
    })
    .map(|(name, _)| name)
    .collect()
}

/// The overshoot test's excursion, degrees (Hugh 172 on #3144,
/// 7651446417, item 3; the method, Norm 200, 7651451279, item 3).
pub const OVERSHOOT_DEG: f64 = 2.0;

/// The overshoot test on the solved held state `at`, whose word is
/// `word`: from its cables, [`OVERSHOOT_DEG`] past it and back, the
/// normal path steps each way, in each of four directions. The
/// directions whose return gives another word; a stop state has none.
/// It runs in the sweep, and the cache build runs it on every cached
/// state.
pub fn overshoot(model: &Model, at: &Solved, word: &Word) -> Vec<&'static str> {
    let s = at.at.state();
    let past = |dr: f64, dt: f64| State {
        rotation_deg: s.rotation_deg + dr,
        tilt_deg: s.tilt_deg + dt,
        ..s
    };
    let d = OVERSHOOT_DEG;
    [
        ("rotation +", past(d, 0.0)),
        ("rotation -", past(-d, 0.0)),
        ("tilt +", past(0.0, d)),
        ("tilt -", past(0.0, -d)),
    ]
    .into_iter()
    .filter(|(_, p)| continued(model, &at.ropes, &[*p, s]).is_none_or(|(_, w)| w != *word))
    .map(|(name, _)| name)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report on which every check passes.
    fn passing() -> Report {
        Report {
            plug_gap_mm: [0.1; 3],
            deepest: None,
            depth_mm: [0.0; 3],
            rested: [true; 3],
            settle_mm: [0.0; 3],
            faded_from: 0,
            word: Word(Vec::new()),
            nan: false,
            bend_over: [0.0; 3],
            full_reach: false,
        }
    }

    /// A state whose path took the tilt cable to full reach is shown, with
    /// the tilt cable amber and no other, and is never offered for the
    /// check (Norm 200 on #3144, 7665589285; Hugh 172, 7665582518).
    #[test]
    fn full_reach_is_shown_amber_and_never_confirmed() {
        let fine = passing();
        assert!(fine.can_show() && fine.can_confirm(&State::SIX_DOWN));
        assert!(Which::ALL.iter().all(|w| !fine.cable_amber(*w)));
        let taut = Report {
            full_reach: true,
            ..passing()
        };
        assert!(taut.can_show());
        assert!(!taut.can_confirm(&State::SIX_DOWN));
        for w in Which::ALL {
            assert_eq!(taut.cable_amber(w), w == Which::Tilt, "{w:?}");
        }
        assert!(FULL_REACH_NOTE.contains("tilt cable is at full reach"));
    }
}
