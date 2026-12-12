//! The sweep (#3135 spec rev 3, section 7, tests 3 and 8; Norm 200 on
//! #3144: 7636666390, 7636050246, 7637319718, 7638130550).
//!
//! Over the 2° lines (rotation −360° to +360° at tilt 0, and tilt −90° to
//! +90° at rotations −340°, −180°, 0°, 90°, 180° and 340°; 907 states):
//! - whether the model can show each state: every solve on its path at
//!   rest, each plug within 0.5 mm, no surface deeper than 0.3 mm, 30 more
//!   iterations moving no checked point more than 0.1 mm, no NaN;
//! - snaps: over each 2° step, no checked point moves more than the larger
//!   of 3 mm and 1.5 times the largest move of any part vertex;
//! - edge consistency: from each state's cables, the normal move to its
//!   neighbour on the line gives the neighbour's own word;
//! - sensitivity (7637319718 item 5): the desk's edge moved 1e-6 mm, and
//!   each angle 1e-6°, moves no checked point more than 0.01 mm; a state
//!   that fails can't be shown;
//! - the contact share (7648807459): s = Σ w·I / max(|E|, 1) over the
//!   contact integrals is at most 0.1 at every held state;
//! - the hub law: for the tilt and microphone cables, at each rotation R
//!   with R and R + 360° both on a line, hub(R + 360°) − hub(R) is the same
//!   s = ±1 everywhere.
//!
//! Allowed states are the swept states that pass: the rotation limits go
//! inside the first failing state or edge each way from 0 at tilt 0. The
//! test writes every count and the allowed range to
//! `target/stand-model-sweep.txt` for the math gate, and asserts the rules
//! that hold everywhere: the hub law, the contact share, and every state,
//! snap, edge and sensitivity of
//! the tilt rows that lie inside the allowed range.
//!
//! It solves every path step of 907 states, so it is long: run it with
//! `cargo test --release -p timegrapher-stand-model --test sweep --
//! --ignored`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use timegrapher_stand_model::cables::{obstacles, Fallbacks, Solved, Tenths};
use timegrapher_stand_model::checks::{
    self, largest_move, Report, SENSITIVITY_MM, SNAP_FLOOR_MM, SNAP_PART_FACTOR,
};
use timegrapher_stand_model::geom::V3;
use timegrapher_stand_model::{pose, rest, topology, Model, Solver, State, Which};

/// The sweep's lines, each walked in order.
fn lines() -> Vec<Vec<State>> {
    let mut out = vec![(-360..=360)
        .step_by(2)
        .map(|r| State::servos(f64::from(r), 0.0))
        .collect()];
    for r in [-340, -180, 0, 90, 180, 340] {
        out.push(
            (-90..=90)
                .step_by(2)
                .map(|t| State::servos(f64::from(r), f64::from(t)))
                .collect(),
        );
    }
    out
}

/// The word of the cables moved on to `s` the normal way from `from`'s.
fn moved_on_word(model: &Model, from: &Solved, s: &State) -> topology::Word {
    let mut ropes = from.ropes.clone();
    ropes.step(s, rest::STEP_CAP);
    ropes.step(s, rest::HELD_CAP);
    let moved_on = Solved {
        at: Tenths::of(s).expect("a number"),
        ropes,
    };
    let mic = &moved_on.ropes.rope(Which::Microphone).shape.p;
    let faded = topology::faded_from(model, s, mic);
    topology::word(&moved_on, &obstacles(s), faded)
}

/// A snap over the step from `p` to `s`: the checked points (the faded
/// run left out) moving more than the larger of 3 mm and 1.5 times the
/// largest part move.
fn snap(p: &Seen, s: &State, solved: &Solved, report: &Report, parts: &[V3]) -> Option<String> {
    let faded = p.report.faded_from.min(report.faded_from);
    let (a, b) = (
        topology::checked(&p.solved, faded),
        topology::checked(solved, faded),
    );
    let moved = (0..3).fold(0.0_f64, |m, i| m.max(largest_move(a[i], b[i])));
    let limit = SNAP_FLOOR_MM.max(SNAP_PART_FACTOR * largest_move(&p.parts, parts));
    (moved > limit).then(|| {
        format!(
            "{} -> {}: {moved:.1} mm (limit {limit:.1})",
            name(&p.s),
            name(s)
        )
    })
}

/// The most the contact integrals may be of the energy at a held state
/// (Norm 200 on #3144, 7648807459).
const CONTACT_SHARE_MOST: f64 = 0.1;

/// The sensitivity and contact share over the sweep.
#[derive(Default)]
struct Nudged {
    /// States whose sensitivity is over [`SENSITIVITY_MM`].
    sensitive: Vec<String>,
    /// The largest sensitivity and contact share, and where.
    most_sensitive: (f64, String),
    most_share: (f64, String),
}

impl Nudged {
    /// Measures `s`; whether its sensitivity fails.
    fn note(&mut self, solved: &Solved, report: &Report, s: &State) -> bool {
        let (sens, nudge) = checks::sensitivity(solved, report.faded_from)
            .into_iter()
            .fold((0.0, ""), |m, (k, v)| if v > m.0 { (v, k) } else { m });
        let share = rest::contact_share(&solved.ropes, s);
        if sens > self.most_sensitive.0 {
            self.most_sensitive = (sens, format!("{} ({nudge})", name(s)));
        }
        if share > self.most_share.0 {
            self.most_share = (share, name(s));
        }
        let bad = sens > SENSITIVITY_MM;
        if bad {
            (self.sensitive).push(format!("{}: {sens:.3e} mm ({nudge})", name(s)));
        }
        bad
    }
}

/// The allowed rotation range at tilt 0 (tenths), from the bad states
/// and edges on that line: inside the first failure each way from 0 (a
/// failing edge fails the state it reaches).
fn allowed(bad_rotation: &[i32]) -> (i32, i32) {
    let hi = bad_rotation
        .iter()
        .filter(|r| **r > 0)
        .min()
        .map_or(3600, |r| r - 20);
    let lo = bad_rotation
        .iter()
        .filter(|r| **r < 0)
        .max()
        .map_or(-3600, |r| r + 20);
    (lo, hi)
}

/// Why `report`'s state can't be shown.
fn fail_line(report: &Report) -> String {
    format!(
        "rested {:?}, gaps {:.3?}, depth {:.3?}, settle {:.4?}, bend over {:.3?}, nan {}",
        report.rested,
        report.plug_gap_mm,
        report.depth_mm,
        report.settle_mm,
        report.bend_over,
        report.nan
    )
}

/// The hub law: for the tilt and microphone cables, at each rotation R
/// with R and R + 360° both swept, hub(R + 360°) − hub(R); its breaks, and
/// every difference (they must all be one sign).
fn hub_law(hubs: &BTreeMap<(i64, i64), [i32; 3]>) -> (Vec<String>, Vec<i32>) {
    let mut law = Vec::new();
    let mut signs = Vec::new();
    for (&(t, r), h) in hubs {
        if let Some(h2) = hubs.get(&(t, r + 360)) {
            for w in [Which::Tilt, Which::Microphone] {
                let i = w as usize;
                let d = h2[i] - h[i];
                signs.push(d);
                if d.abs() != 1 {
                    law.push(format!(
                        "tilt {t}°, rotation {r}°: {w:?} hub {} then {}",
                        h[i], h2[i]
                    ));
                }
            }
        }
    }
    (law, signs)
}

/// Every part vertex at `s`.
fn part_points(model: &Model, s: &State) -> Vec<V3> {
    (model.parts.iter())
        .flat_map(|p| {
            p.tris
                .iter()
                .flat_map(move |t| t.p.iter().map(move |v| pose::world(*v, p.moves, s)))
        })
        .collect()
}

fn name(s: &State) -> String {
    format!("({}°, {}°)", s.rotation_deg, s.tilt_deg)
}

struct Seen {
    s: State,
    solved: Solved,
    report: Report,
    parts: Vec<V3>,
}

/// What the sweep found, for its report.
struct Found<'a> {
    fails: &'a BTreeMap<String, String>,
    snaps: &'a [String],
    edges: &'a [String],
    law: &'a [String],
    signs: &'a [i32],
    fallbacks: &'a [(String, Fallbacks)],
    nudged: &'a Nudged,
}

/// The sweep's report for the math gate.
fn write_report(f: &Found, (lo, hi): (i32, i32), one_sign: bool, six: [i32; 3]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "states that can't be shown: {}", f.fails.len());
    for (k, v) in f.fails {
        let _ = writeln!(out, "  {k}: {v}");
    }
    let _ = writeln!(out, "snaps: {}", f.snaps.len());
    for x in f.snaps {
        let _ = writeln!(out, "  {x}");
    }
    let _ = writeln!(
        out,
        "edges where the word changes with the route: {}",
        f.edges.len()
    );
    for x in f.edges {
        let _ = writeln!(out, "  {x}");
    }
    let _ = writeln!(
        out,
        "allowed rotation at tilt 0: {:.1}° to {:.1}°",
        f64::from(lo) / 10.0,
        f64::from(hi) / 10.0
    );
    let _ = writeln!(
        out,
        "hub law breaks: {}; one sign: {one_sign} ({:?})",
        f.law.len(),
        f.signs.first()
    );
    for x in f.law {
        let _ = writeln!(out, "  {x}");
    }
    let _ = writeln!(
        out,
        "hub counts at 6 down (controller, tilt, microphone): {six:?}"
    );
    // The undamped step's fallbacks from the exact matrix to the step
    // matrix (Norm 200 on #3144, 7647263626), over each state's path.
    let most = f.fallbacks.iter().max_by_key(|(_, b)| b.most);
    let share =
        (f.fallbacks.iter()).max_by(|(_, a), (_, b)| (a.with * b.solves).cmp(&(b.with * a.solves)));
    if let (Some((sm, m)), Some((ss, sh))) = (most, share) {
        let _ = writeln!(
            out,
            "step-matrix fallbacks: most in one solve {} (on the path to {sm}); the largest share of a path's solves with one: {} of {} (to {ss})",
            m.most, sh.with, sh.solves
        );
    }
    let _ = writeln!(
        out,
        "sensitivity over {SENSITIVITY_MM} mm: {}; largest {:.2e} mm at {}",
        f.nudged.sensitive.len(),
        f.nudged.most_sensitive.0,
        f.nudged.most_sensitive.1
    );
    for x in &f.nudged.sensitive {
        let _ = writeln!(out, "  {x}");
    }
    let _ = writeln!(
        out,
        "contact share: largest {:.2e} at {} (most allowed {CONTACT_SHARE_MOST})",
        f.nudged.most_share.0, f.nudged.most_share.1
    );
    out
}

#[test]
#[ignore = "long (every path step of 907 states): run with --ignored in release"]
fn the_sweep() {
    let model = Model::reference();
    let mut solver = Solver::new();
    let mut fails: BTreeMap<String, String> = BTreeMap::new();
    let mut snaps = Vec::new();
    let mut edges = Vec::new();
    // Bad edges and states on the tilt-0 line, by rotation (tenths).
    let mut bad_rotation: Vec<i32> = Vec::new();
    let mut hubs: BTreeMap<(i64, i64), [i32; 3]> = BTreeMap::new();
    let mut rows: Vec<(f64, Vec<String>)> = Vec::new();
    let mut fallbacks: Vec<(String, Fallbacks)> = Vec::new();
    let mut nudged = Nudged::default();
    for (li, line) in lines().into_iter().enumerate() {
        let mut prev: Option<Seen> = None;
        let mut row_bad = Vec::new();
        for s in line {
            let solved = solver.at(&s).expect("a number").clone();
            let report = checks::check(&model, &solved);
            fallbacks.push((name(&s), solved.ropes.rope(Which::Controller).fallbacks));
            let key = (s.tilt_deg.round() as i64, s.rotation_deg.round() as i64);
            hubs.insert(key, [0, 1, 2].map(|i| report.word.0[i].hub));
            let mut bad = false;
            if !report.can_show() {
                bad = true;
                fails.insert(name(&s), fail_line(&report));
            }
            bad |= nudged.note(&solved, &report, &s);
            let parts = part_points(&model, &s);
            if let Some(p) = &prev {
                if let Some(x) = snap(p, &s, &solved, &report, &parts) {
                    bad = true;
                    snaps.push(x);
                }
                // Edge: the normal move from the neighbour's cables.
                let word = moved_on_word(&model, &p.solved, &s);
                if word != report.word {
                    bad = true;
                    edges.push(format!(
                        "{} -> {}: fixed path {:?}, moved on {:?}",
                        name(&p.s),
                        name(&s),
                        report.word,
                        word
                    ));
                }
            }
            if bad {
                if li == 0 {
                    bad_rotation.push((s.rotation_deg * 10.0).round() as i32);
                } else {
                    row_bad.push(name(&s));
                }
            }
            prev = Some(Seen {
                s,
                solved,
                report,
                parts,
            });
        }
        if li > 0 {
            rows.push((prev.map_or(0.0, |p| p.s.rotation_deg), row_bad));
        }
    }
    let (lo, hi) = allowed(&bad_rotation);
    let (law, signs) = hub_law(&hubs);
    let one_sign = signs.windows(2).all(|w| w[0] == w[1]);
    let six = hubs.get(&(0, 0)).copied().unwrap_or_default();
    let found = Found {
        fails: &fails,
        snaps: &snaps,
        edges: &edges,
        law: &law,
        signs: &signs,
        fallbacks: &fallbacks,
        nudged: &nudged,
    };
    let out = write_report(&found, (lo, hi), one_sign, six);
    let target =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/stand-model-sweep.txt");
    std::fs::write(&target, &out).expect("write the sweep report");
    println!("{out}");
    // Inside the allowed range, every tilt row passes.
    let inside: Vec<String> = (rows.iter())
        .filter(|(r, _)| (f64::from(lo) / 10.0..=f64::from(hi) / 10.0).contains(r))
        .flat_map(|(_, b)| b.clone())
        .collect();
    assert!(law.is_empty() && one_sign, "the hub law breaks:\n{out}");
    assert!(
        nudged.most_share.0 <= CONTACT_SHARE_MOST,
        "the contact share is over {CONTACT_SHARE_MOST}:\n{out}"
    );
    assert!(
        inside.is_empty(),
        "tilt rows inside the allowed range fail at {inside:?}:\n{out}"
    );
}
