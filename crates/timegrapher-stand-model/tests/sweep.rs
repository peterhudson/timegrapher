//! The sweep (#3135 spec rev 3, section 7, tests 3 and 8; Norm 200 on
//! #3144: 7636666390, 7636050246, 7637319718, 7638130550).
//!
//! Over the 2° lines (rotation −360° to +360° at tilt 0, and tilt −90° to
//! +90° at rotations −340°, −180°, 0°, 90°, 180° and 340°; 901 states):
//! - whether the model can show each state: every solve on its path at
//!   rest, each plug within 0.5 mm, no surface deeper than 0.3 mm, 30 more
//!   iterations moving no checked point more than 0.1 mm, no NaN;
//! - snaps: over each 2° step, no checked point moves more than the larger
//!   of 3 mm and 1.5 times the largest move of any part vertex;
//! - edge consistency: from each state's cables, the normal move to its
//!   neighbour on the line gives the neighbour's own word;
//! - the hub law: for the tilt and microphone cables, at each rotation R
//!   with R and R + 360° both on a line, hub(R + 360°) − hub(R) is the same
//!   s = ±1 everywhere.
//!
//! Allowed states are the swept states that pass: the rotation limits go
//! inside the first failing state or edge each way from 0 at tilt 0. The
//! test writes every count and the allowed range to
//! `target/stand-model-sweep.txt` for the math gate, and asserts the rules
//! that hold everywhere: the hub law, and every state, snap and edge of
//! the tilt rows that lie inside the allowed range.
//!
//! It solves every path step of 901 states, so it is long: run it with
//! `cargo test --release -p timegrapher-stand-model --test sweep --
//! --ignored`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use timegrapher_stand_model::cables::{obstacles, Solved, Tenths};
use timegrapher_stand_model::checks::{self, largest_move, Report, SNAP_FLOOR_MM, SNAP_PART_FACTOR};
use timegrapher_stand_model::geom::V3;
use timegrapher_stand_model::{pose, rest, topology, Model, Solver, State, Which};

/// The sweep's lines, each walked in order.
fn lines() -> Vec<Vec<State>> {
    let mut out = vec![(-360..=360).step_by(2).map(|r| State::servos(f64::from(r), 0.0)).collect()];
    for r in [-340, -180, 0, 90, 180, 340] {
        out.push((-90..=90).step_by(2).map(|t| State::servos(f64::from(r), f64::from(t))).collect());
    }
    out
}

/// Every part vertex at `s`.
fn part_points(model: &Model, s: &State) -> Vec<V3> {
    (model.parts.iter())
        .flat_map(|p| p.tris.iter().flat_map(move |t| t.p.iter().map(move |v| pose::world(*v, p.moves, s))))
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

#[test]
#[ignore = "long (every path step of 901 states): run with --ignored in release"]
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
    for (li, line) in lines().into_iter().enumerate() {
        let mut prev: Option<Seen> = None;
        let mut row_bad = Vec::new();
        for s in line {
            let solved = solver.at(&s).expect("a number").clone();
            let report = checks::check(&model, &solved);
            let key = (s.tilt_deg.round() as i64, s.rotation_deg.round() as i64);
            hubs.insert(key, [0, 1, 2].map(|i| report.word.0[i].hub));
            let mut bad = false;
            if !report.can_show() {
                bad = true;
                fails.insert(
                    name(&s),
                    format!(
                        "rested {:?}, gaps {:.3?}, depth {:.3?}, settle {:.4?}, bend over {:.3?}, nan {}",
                        report.rested, report.plug_gap_mm, report.depth_mm, report.settle_mm, report.bend_over, report.nan
                    ),
                );
            }
            let parts = part_points(&model, &s);
            if let Some(p) = &prev {
                // Snap: the checked points, the faded run left out.
                let faded = p.report.faded_from.min(report.faded_from);
                let (a, b) = (topology::checked(&p.solved, faded), topology::checked(&solved, faded));
                let moved = (0..3).fold(0.0_f64, |m, i| m.max(largest_move(a[i], b[i])));
                let limit = SNAP_FLOOR_MM.max(SNAP_PART_FACTOR * largest_move(&p.parts, &parts));
                if moved > limit {
                    bad = true;
                    snaps.push(format!("{} -> {}: {moved:.1} mm (limit {limit:.1})", name(&p.s), name(&s)));
                }
                // Edge: the normal move from the neighbour's cables.
                let mut ropes = p.solved.ropes.clone();
                ropes.step(&s, rest::STEP_CAP);
                ropes.step(&s, rest::HELD_CAP);
                let moved_on = Solved {
                    at: Tenths::of(&s).expect("a number"),
                    ropes,
                };
                let mic = &moved_on.ropes.rope(Which::Microphone).shape.p;
                let faded = topology::faded_from(&model, &s, mic);
                let word = topology::word(&moved_on, &obstacles(&s), faded);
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
            prev = Some(Seen { s, solved, report, parts });
        }
        if li > 0 {
            rows.push((prev.map_or(0.0, |p| p.s.rotation_deg), row_bad));
        }
    }
    // The allowed rotation range at tilt 0: inside the first failure each
    // way from 0 (a failing edge fails the state it reaches).
    let hi = bad_rotation.iter().filter(|r| **r > 0).min().map_or(3600, |r| r - 20);
    let lo = bad_rotation.iter().filter(|r| **r < 0).max().map_or(-3600, |r| r + 20);
    // The hub law.
    let mut law = Vec::new();
    let mut signs = Vec::new();
    for (&(t, r), h) in &hubs {
        if let Some(h2) = hubs.get(&(t, r + 360)) {
            for w in [Which::Tilt, Which::Microphone] {
                let i = w as usize;
                let d = h2[i] - h[i];
                signs.push(d);
                if d.abs() != 1 {
                    law.push(format!("tilt {t}°, rotation {r}°: {w:?} hub {} then {}", h[i], h2[i]));
                }
            }
        }
    }
    let one_sign = signs.windows(2).all(|w| w[0] == w[1]);
    let mut out = String::new();
    let _ = writeln!(out, "states that can't be shown: {}", fails.len());
    for (k, v) in &fails {
        let _ = writeln!(out, "  {k}: {v}");
    }
    let _ = writeln!(out, "snaps: {}", snaps.len());
    for x in &snaps {
        let _ = writeln!(out, "  {x}");
    }
    let _ = writeln!(out, "edges where the word changes with the route: {}", edges.len());
    for x in &edges {
        let _ = writeln!(out, "  {x}");
    }
    let _ = writeln!(out, "allowed rotation at tilt 0: {:.1}° to {:.1}°", f64::from(lo) / 10.0, f64::from(hi) / 10.0);
    let _ = writeln!(out, "hub law breaks: {}; one sign: {one_sign} ({:?})", law.len(), signs.first());
    for x in &law {
        let _ = writeln!(out, "  {x}");
    }
    let six = hubs.get(&(0, 0)).copied().unwrap_or_default();
    let _ = writeln!(out, "hub counts at 6 down (controller, tilt, microphone): {six:?}");
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/stand-model-sweep.txt");
    std::fs::write(&target, &out).expect("write the sweep report");
    println!("{out}");
    // Inside the allowed range, every tilt row passes.
    let inside: Vec<String> = (rows.iter())
        .filter(|(r, _)| (f64::from(lo) / 10.0..=f64::from(hi) / 10.0).contains(r))
        .flat_map(|(_, b)| b.clone())
        .collect();
    assert!(law.is_empty() && one_sign, "the hub law breaks:\n{out}");
    assert!(inside.is_empty(), "tilt rows inside the allowed range fail at {inside:?}:\n{out}");
}
