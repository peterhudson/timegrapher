//! The sweep (#3135 spec rev 3, section 7, tests 3 and 8; Norm 200 on
//! #3144: 7636666390, 7636050246, 7637319718, 7638130550, and the rules
//! of 7651424960, 7651429598 and 7651451279).
//!
//! Over the 2° lines (rotation −360° to +360° at tilt 0, and tilt −90° to
//! +90° at rotations −340°, −180°, −90°, 0°, 90°, 180° and 340°; 998
//! states, and the test plans' stops off the grid at tilt 0):
//! - whether the model can show each state: every solve on its path at
//!   rest (the guard included), each plug within 0.5 mm, no surface deeper
//!   than 0.3 mm, 30 more iterations moving no checked point more than
//!   0.1 mm, no NaN;
//! - snaps, by refinement: over each 2° step whose largest checked-point
//!   move is over the larger of 3 mm and 1.5 times the largest part move,
//!   the step is solved again from the first state in 0.25° sub-steps; a
//!   snap is a point whose move over the step is over that bound with one
//!   sub-step carrying more than half of it (the faded run's edge is not
//!   left out);
//! - edge consistency both ways: from each state's cables, the normal move
//!   to each neighbour on the line gives the neighbour's own word. A state
//!   that some neighbour's continuation reaches with another word is a
//!   **band state**; runs of them are the bands;
//! - sensitivity (7637319718 item 5) and the contact share (7648807459);
//! - the overshoot test (7651451279 item 3) on every candidate stop state:
//!   2° past it and back in each of four directions gives its own word;
//! - **stop states**: the states that pass every check, lie in no band, are
//!   not on a jam-flagged path (the tilt cable at full reach), and
//!   pass the overshoot test. Moves may cross a band but never end in one,
//!   and the confirm check is offered only at a stop state;
//! - the hub law for the tilt cable: at each rotation R with R and
//!   R + 360° both on a line, hub(R + 360°) − hub(R) is the same s = ±1
//!   everywhere. For the microphone cable the sweep records its hub count
//!   over its whole length and its stored twist, in turns, at every state,
//!   and flags any over 2 turns for Hugh 172;
//! - the guard's counts over each state's path;
//! - **the operating range** (#3183; Norm 200, 7667879601), built from all
//!   of it by `range::build` and written to `src/operating_range.txt`: the
//!   test fails if the committed table differs.
//!
//! The test writes all of it to `target/stand-model-sweep.txt` for the
//! math gate and asserts the rules that hold everywhere: the tilt cable's
//! hub law, the contact share, and that 6 down is a stop state.
//!
//! It solves every path step of 998 states and their continuations, so it
//! is long: run it with `cargo test --release -p timegrapher-stand-model
//! --test sweep -- --ignored`. The checks after the fixed path run on every
//! core; each is a function of its states alone, so the report is the same
//! whatever the order.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use timegrapher_stand_model::cables::{Fallbacks, Guards, Solved, Tenths};
use timegrapher_stand_model::checks::{
    self, largest_move, Report, SENSITIVITY_MM, SNAP_FLOOR_MM, SNAP_PART_FACTOR,
};
use timegrapher_stand_model::geom::V3;
use timegrapher_stand_model::topology::{self, Word};
use timegrapher_stand_model::{pose, range, rest, Model, Solver, State, Which};

/// The sweep's lines, each walked in order.
fn lines() -> Vec<Vec<State>> {
    let mut out = vec![(-360..=360)
        .step_by(2)
        .map(|r| State::servos(f64::from(r), 0.0))
        .collect()];
    for r in [-340, -180, -90, 0, 90, 180, 340] {
        out.push(
            (-90..=90)
                .step_by(2)
                .map(|t| State::servos(f64::from(r), f64::from(t)))
                .collect(),
        );
    }
    out
}

/// The test plans' stops off the 2° grid at tilt 0, near the range: the
/// odd multiples of 15° and the multiples of 22.5° that are not whole
/// degrees, from −140° to +240° (Positions Test, and the 8-, 12- and
/// 16-stop Dynamic Poise in their forms there).
fn off_grid() -> Vec<State> {
    let mut tenths: Vec<i32> = (-1400..=2400)
        .filter(|t| (t % 150 == 0 || t % 225 == 0) && t % 20 != 0)
        .collect();
    tenths.sort_unstable();
    tenths.dedup();
    (tenths.into_iter())
        .map(|t| State::servos(f64::from(t) / 10.0, 0.0))
        .collect()
}

/// `f` of each item, on every core; the results in the items' order.
fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get());
    let f = &f;
    let mut out: Vec<Option<R>> = items.iter().map(|_| None).collect();
    std::thread::scope(|sc| {
        let handles: Vec<_> = (0..n)
            .map(|t| {
                sc.spawn(move || {
                    (items.iter().enumerate().skip(t).step_by(n))
                        .map(|(i, x)| (i, f(x)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for h in handles {
            for (i, r) in h.join().expect("a sweep thread") {
                out[i] = Some(r);
            }
        }
    });
    out.into_iter().map(|r| r.expect("every item")).collect()
}

/// One swept state on its fixed path.
struct Seen {
    s: State,
    solved: Solved,
    report: Report,
    parts: Vec<V3>,
}

/// Every line's states along the fixed path, a line to a core; the
/// states off the grid come last, after the tilt-0 line, with its solver.
fn solve_lines(model: &Model) -> (Vec<Vec<Seen>>, Vec<Seen>) {
    let mut tasks = lines();
    tasks[0].extend(off_grid());
    let mut all = par_map(&tasks, |line| {
        let mut solver = Solver::new();
        (line.iter())
            .map(|s| {
                let solved = solver.at(s).expect("a number").clone();
                let report = checks::check(model, &solved);
                Seen {
                    s: *s,
                    report,
                    parts: part_points(model, s),
                    solved,
                }
            })
            .collect::<Vec<_>>()
    });
    let extra = all[0].split_off(tasks[0].len() - off_grid().len());
    (all, extra)
}

/// The state a fraction `f` of the way from `a` to `b`.
fn between(a: &State, b: &State, f: f64) -> State {
    State {
        rotation_deg: a.rotation_deg + f * (b.rotation_deg - a.rotation_deg),
        tilt_deg: a.tilt_deg + f * (b.tilt_deg - a.tilt_deg),
        ..*a
    }
}

/// The sub-steps the refinement solves a 2° step in (three halvings).
const REFINE_STEPS: u32 = 8;
/// A sub-step carrying more than this share of a point's move is a snap.
const SNAP_SHARE: f64 = 0.5;

/// A snap over the step from `a` to `b`, by refinement (Norm 200 on
/// #3144, 7651424960 (a)): if a checked point moves over the larger of
/// 3 mm and 1.5 times the largest part move, the step is solved again
/// from `a` in 0.25° sub-steps, and a point that moves over that bound
/// with one sub-step carrying more than half of its move is a snap.
fn snap(a: &Seen, b: &Seen) -> Option<String> {
    let faded = a.report.faded_from.min(b.report.faded_from);
    let owned = |x: &Solved| -> Vec<Vec<V3>> {
        (topology::checked(x, faded).into_iter())
            .map(<[V3]>::to_vec)
            .collect()
    };
    let (pa, pb) = (owned(&a.solved), owned(&b.solved));
    let moved = (0..3).fold(0.0_f64, |m, i| m.max(largest_move(&pa[i], &pb[i])));
    let limit = SNAP_FLOOR_MM.max(SNAP_PART_FACTOR * largest_move(&a.parts, &b.parts));
    if moved <= limit {
        return None;
    }
    let mut ropes = a.solved.ropes.clone();
    let mut track = vec![pa];
    for k in 1..=REFINE_STEPS {
        let s = between(&a.s, &b.s, f64::from(k) / f64::from(REFINE_STEPS));
        ropes.step(&s, rest::STEP_CAP);
        let at = Tenths::of(&s).expect("a number");
        track.push(owned(&Solved {
            at,
            ropes: ropes.clone(),
        }));
    }
    let mut worst: Option<(f64, String)> = None;
    for (i, w) in Which::ALL.iter().enumerate() {
        for (j, _) in track[0][i].iter().enumerate() {
            let at = |k: usize| track[k][i][j];
            let total = len3(at(0), at(REFINE_STEPS as usize));
            let (k, big) = (0..REFINE_STEPS as usize)
                .map(|k| (k, len3(at(k), at(k + 1))))
                .fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m });
            if total > limit && big > SNAP_SHARE * total && worst.as_ref().is_none_or(|x| big > x.0)
            {
                worst = Some((
                    big,
                    format!(
                        "{} -> {}: {} point {j} moves {total:.1} mm (bound {limit:.1}), {:.0}% in sub-step {} of {REFINE_STEPS}",
                        name(&a.s),
                        name(&b.s),
                        w.name(),
                        100.0 * big / total,
                        k + 1
                    ),
                ));
            }
        }
    }
    worst.map(|x| x.1)
}

fn len3(a: V3, b: V3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Where two words differ: each cable that differs, its hub counts and
/// side lists.
fn differ(fixed: &Word, moved: &Word) -> String {
    (Which::ALL.iter().zip(fixed.0.iter().zip(&moved.0)))
        .filter(|(_, (a, b))| a != b)
        .map(|(w, (a, b))| {
            format!(
                "{}: hub {} vs {}, sides {:?} vs {:?}",
                w.name(),
                a.hub,
                b.hub,
                a.sides,
                b.sides
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// One edge's checks: the word each way's continuation reaches where it
/// is not the fixed path's, and a snap.
struct Edge {
    forward: Option<String>,
    backward: Option<String>,
    snap: Option<String>,
    /// Each way, whether the continuation's word differs with crossings
    /// of touching cables left out (`checks::word_apart`; #3183 item 5).
    apart: [bool; 2],
}

/// Edge `a`–`b` both ways (Norm 200 on #3144, 7651424960 (a)), and its
/// snap.
fn edge(model: &Model, a: &Seen, b: &Seen) -> Edge {
    let way = |from: &Seen, to: &Seen| {
        let (c, w) = checks::continued(model, &from.solved.ropes, &[to.s]).expect("a number");
        let apart = (w != to.report.word)
            && checks::word_apart(model, &c) != checks::word_apart(model, &to.solved);
        (
            (w != to.report.word).then(|| differ(&to.report.word, &w)),
            apart,
        )
    };
    let (forward, fa) = way(a, b);
    let (backward, ba) = way(b, a);
    Edge {
        forward,
        backward,
        snap: snap(a, b),
        apart: [fa, ba],
    }
}

/// The most the contact integrals may be of the energy at a held state:
/// 1e-13 over the breakpoint-jump bound b = 1e-14 of each integral that
/// `integral.rs`'s test asserts, set from that bound before any sweep
/// (Norm 200 on #3144, 7663541859: b·s ≤ 1e-13).
const CONTACT_SHARE_MOST: f64 = 10.0;
/// The microphone cable's stored twist past which the sweep flags it to
/// Hugh 172 (Norm 200 on #3144, 7651451279 item 2: a check, not a
/// threshold), turns.
const TWIST_FLAG_TURNS: f64 = 2.0;

/// One state's own measures beyond its report.
struct Own {
    sens: f64,
    nudge: &'static str,
    share: f64,
    mic_hub: i32,
    twist: f64,
    guards: Guards,
    fallbacks: Fallbacks,
    /// Over the three cables' paths: the largest lagged grip load and the
    /// largest multiplier; over the grips held at the state: the widest
    /// rounding (mm) and the largest stick stiffness over its contact's
    /// weight (Norm 200 on #3144, 7657490589).
    load: f64,
    lambda: f64,
    width: f64,
    stiff: f64,
    /// Grips over the path that would have needed a rounding past the
    /// 0.3 mm ceiling: faults (Norm 200 on #3144, 7657847097).
    wide: usize,
    /// Over the path: the largest multiplier growth over a step's last
    /// three rounds, and the steps flagged as possible jams.
    growth: f64,
    jams: usize,
}

fn own(x: &Seen) -> Own {
    let (sens, nudge) = checks::sensitivity(&x.solved, x.report.faded_from)
        .into_iter()
        .fold((0.0, ""), |m, (k, v)| if v > m.0 { (v, k) } else { m });
    let mic = x.solved.ropes.rope(Which::Microphone);
    let c = x.solved.ropes.rope(Which::Controller);
    let ropes = || x.solved.ropes.0.iter().map(|(_, r)| r);
    Own {
        sens,
        nudge,
        share: rest::contact_share(&x.solved.ropes, &x.s),
        mic_hub: topology::hub_count(&mic.shape.p),
        twist: mic.stored_twist_turns(),
        guards: c.guards,
        fallbacks: c.fallbacks,
        load: ropes().fold(0.0, |m, r| m.max(r.most_load)),
        lambda: ropes().fold(0.0, |m, r| m.max(r.most_lambda)),
        width: ropes().fold(0.0, |m, r| m.max(r.grip_widths().0)),
        stiff: ropes().fold(0.0, |m, r| m.max(r.grip_widths().1)),
        wide: ropes().map(|r| r.wide).sum(),
        growth: ropes().fold(1.0, |m, r| m.max(r.most_growth)),
        jams: c.jams,
    }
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

/// The tilt cable's hub law: at each rotation R with R and R + 360° both
/// swept, hub(R + 360°) − hub(R); its breaks, and every difference (they
/// must all be one sign). The microphone cable's is recorded, not
/// asserted (Norm 200 on #3144, 7651424960 (b)).
fn hub_law(hubs: &BTreeMap<(i64, i64), i32>) -> (Vec<String>, Vec<i32>) {
    let mut law = Vec::new();
    let mut signs = Vec::new();
    for (&(t, r), h) in hubs {
        if let Some(h2) = hubs.get(&(t, r + 360)) {
            let d = h2 - h;
            signs.push(d);
            if d.abs() != 1 {
                law.push(format!(
                    "tilt {t}°, rotation {r}°: tilt cable hub {h} then {h2}"
                ));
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

/// What the sweep found, state by state (each line's states in order).
struct Sweep {
    seen: Vec<Vec<Seen>>,
    own: Vec<Vec<Own>>,
    /// Edge k of a line joins its states k and k + 1.
    edges: Vec<Vec<Edge>>,
    band: Vec<Vec<bool>>,
    /// A state whose path took the tilt cable to full reach.
    reach: Vec<Vec<bool>>,
    /// A state that fails a check: can't be shown, sensitive, or reached by
    /// a snap.
    bad: Vec<Vec<bool>>,
    /// The overshoot test's failing directions at each candidate stop
    /// state (`None` where it did not run).
    over: Vec<Vec<Option<Vec<&'static str>>>>,
    /// The test plans' stops off the grid: each state, whether it fails a
    /// check, and its overshoot test's failing directions.
    extra: Vec<(Seen, bool, Option<Vec<&'static str>>)>,
    /// Each overshoot failure inside the range's reach, tested again with
    /// touching crossings left out: (state, failing directions).
    over_apart: Vec<(State, Vec<&'static str>)>,
}

impl Sweep {
    fn stop(&self, li: usize, k: usize) -> bool {
        self.over[li][k].as_ref().is_some_and(Vec::is_empty)
    }

    fn run(model: &Model) -> Sweep {
        let (seen, extra) = solve_lines(model);
        let ids: Vec<(usize, usize)> = (seen.iter().enumerate())
            .flat_map(|(li, l)| (0..l.len()).map(move |k| (li, k)))
            .collect();
        let mut own_flat = par_map(&ids, |&(li, k)| own(&seen[li][k])).into_iter();
        let own: Vec<Vec<Own>> = (seen.iter())
            .map(|l| own_flat.by_ref().take(l.len()).collect())
            .collect();
        let edge_ids: Vec<(usize, usize)> = (seen.iter().enumerate())
            .flat_map(|(li, l)| (1..l.len()).map(move |k| (li, k)))
            .collect();
        let mut edge_flat = par_map(&edge_ids, |&(li, k)| {
            edge(model, &seen[li][k - 1], &seen[li][k])
        })
        .into_iter();
        let edges: Vec<Vec<Edge>> = (seen.iter())
            .map(|l| edge_flat.by_ref().take(l.len() - 1).collect())
            .collect();
        let mut band: Vec<Vec<bool>> = seen.iter().map(|l| vec![false; l.len()]).collect();
        let mut bad = band.clone();
        for (li, l) in edges.iter().enumerate() {
            for (k, e) in l.iter().enumerate() {
                band[li][k + 1] |= e.forward.is_some();
                band[li][k] |= e.backward.is_some();
                bad[li][k + 1] |= e.snap.is_some();
            }
        }
        for &(li, k) in &ids {
            bad[li][k] |= !seen[li][k].report.can_show() || own[li][k].sens > SENSITIVITY_MM;
        }
        // The tilt cable at full reach: shown, but never a stop state
        // (Norm 200 on #3144, 7665589285).
        let reach: Vec<Vec<bool>> = (seen.iter())
            .map(|l| l.iter().map(|x| x.report.full_reach).collect())
            .collect();
        let candidates: Vec<(usize, usize)> = (ids.iter())
            .copied()
            .filter(|&(li, k)| {
                let decided = swept(&seen[li][k], false, band[li][k], false).decided();
                !bad[li][k] && (!band[li][k] || decided) && !reach[li][k]
            })
            .collect();
        let tried = par_map(&candidates, |&(li, k)| {
            let x = &seen[li][k];
            checks::overshoot(model, &x.solved, &x.report.word)
        });
        let mut over: Vec<Vec<Option<Vec<&'static str>>>> =
            seen.iter().map(|l| vec![None; l.len()]).collect();
        for (&(li, k), dirs) in candidates.iter().zip(tried) {
            over[li][k] = Some(dirs);
        }
        let failed: Vec<&Seen> = (ids.iter())
            .filter(|&&(li, k)| over[li][k].as_ref().is_some_and(|d| !d.is_empty()))
            .map(|&(li, k)| &seen[li][k])
            .filter(|x| x.s.tilt_deg == 0.0 && (-140.0..=240.0).contains(&x.s.rotation_deg))
            .collect();
        let over_apart = par_map(&failed, |x| {
            (x.s, checks::overshoot_apart(model, &x.solved))
        });
        let extra = par_map(&extra, |x| {
            let o = self::own(x);
            let fails = !x.report.can_show() || o.sens > SENSITIVITY_MM || x.report.full_reach;
            let dirs = (!fails).then(|| checks::overshoot(model, &x.solved, &x.report.word));
            (fails, dirs)
        })
        .into_iter()
        .zip(extra)
        .map(|((fails, dirs), x)| (x, fails, dirs))
        .collect();
        Sweep {
            seen,
            own,
            edges,
            band,
            reach,
            bad,
            over,
            extra,
            over_apart,
        }
    }
}

/// Runs of consecutive `k` on a line for which `f` holds, as (first, last).
fn runs(n: usize, f: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for k in (0..n).filter(|&k| f(k)) {
        match out.last_mut() {
            Some(r) if r.1 + 1 == k => r.1 = k,
            _ => out.push((k, k)),
        }
    }
    out
}

/// The report's states, snaps and edges.
fn write_states(out: &mut String, w: &Sweep) {
    let all = || {
        (w.seen.iter().enumerate())
            .flat_map(|(li, l)| l.iter().enumerate().map(move |(k, x)| (li, k, x)))
    };
    let fails: Vec<String> = (all())
        .filter(|(_, _, x)| !x.report.can_show())
        .map(|(_, _, x)| format!("{}: {}", name(&x.s), fail_line(&x.report)))
        .collect();
    let _ = writeln!(out, "states that can't be shown: {}", fails.len());
    for x in &fails {
        let _ = writeln!(out, "  {x}");
    }
    let sens: Vec<String> = (all())
        .filter(|(li, k, _)| w.own[*li][*k].sens > SENSITIVITY_MM)
        .map(|(li, k, x)| {
            format!(
                "{}: {:.3e} mm ({})",
                name(&x.s),
                w.own[li][k].sens,
                w.own[li][k].nudge
            )
        })
        .collect();
    let most = |f: &dyn Fn(&Own) -> f64| {
        (all()).fold((0.0_f64, String::new()), |m, (li, k, x)| {
            let v = f(&w.own[li][k]);
            if v > m.0 {
                (v, name(&x.s))
            } else {
                m
            }
        })
    };
    let (sm, sw) = most(&|o| o.sens);
    let _ = writeln!(
        out,
        "sensitivity over {SENSITIVITY_MM} mm: {}; largest {sm:.2e} mm at {sw}",
        sens.len()
    );
    for x in &sens {
        let _ = writeln!(out, "  {x}");
    }
    let (cm, cw) = most(&|o| o.share);
    let over_one = w.own.iter().flatten().filter(|o| o.share > 1.0).count();
    let _ = writeln!(
        out,
        "contact share: largest {cm:.2e} at {cw} (most allowed {CONTACT_SHARE_MOST}); states over 1: {over_one}"
    );
    let edges = || w.edges.iter().flatten();
    let snaps: Vec<&String> = edges().filter_map(|e| e.snap.as_ref()).collect();
    let _ = writeln!(out, "snaps (by refinement): {}", snaps.len());
    for x in snaps {
        let _ = writeln!(out, "  {x}");
    }
    let mut both = Vec::new();
    for (li, l) in w.edges.iter().enumerate() {
        for (k, e) in l.iter().enumerate() {
            let (a, b) = (name(&w.seen[li][k].s), name(&w.seen[li][k + 1].s));
            if let Some(d) = &e.forward {
                both.push(format!("{a} -> {b}: {d}"));
            }
            if let Some(d) = &e.backward {
                both.push(format!("{b} -> {a}: {d}"));
            }
        }
    }
    let _ = writeln!(
        out,
        "continuations whose word is not the fixed path's (both ways): {}",
        both.len()
    );
    for x in &both {
        let _ = writeln!(out, "  {x}");
    }
}

/// The report's bands, overshoot failures and stop states.
fn write_bands(out: &mut String, w: &Sweep) {
    let mut count = 0;
    let mut text = String::new();
    for (li, l) in w.seen.iter().enumerate() {
        for (a, b) in runs(l.len(), |k| w.band[li][k]) {
            count += 1;
            // What each continuation into the band's states changed.
            let mut why: Vec<String> = Vec::new();
            for k in a..=b {
                let into = [
                    k.checked_sub(1)
                        .and_then(|j| w.edges[li][j].forward.clone()),
                    w.edges[li].get(k).and_then(|e| e.backward.clone()),
                ];
                for d in into.into_iter().flatten() {
                    if !why.contains(&d) {
                        why.push(d);
                    }
                }
            }
            let _ = writeln!(
                text,
                "  {} to {} ({} states): {}",
                name(&l[a].s),
                name(&l[b].s),
                b - a + 1,
                why.join(" | ")
            );
        }
    }
    let _ = writeln!(out, "bands: {count}");
    out.push_str(&text);
    let mut fails = Vec::new();
    for (li, l) in w.seen.iter().enumerate() {
        for (k, x) in l.iter().enumerate() {
            if let Some(d) = w.over[li][k].as_ref().filter(|d| !d.is_empty()) {
                fails.push(format!("{}: {}", name(&x.s), d.join(", ")));
            }
        }
    }
    let tried = w.over.iter().flatten().filter(|x| x.is_some()).count();
    let _ = writeln!(
        out,
        "overshoot test: {tried} candidate stop states, {} fail",
        fails.len()
    );
    for x in &fails {
        let _ = writeln!(out, "  {x}");
    }
    let mut total = 0;
    let _ = writeln!(out, "stop states, by line:");
    for (li, l) in w.seen.iter().enumerate() {
        let r = runs(l.len(), |k| w.stop(li, k));
        total += r.iter().map(|(a, b)| b - a + 1).sum::<usize>();
        let list: Vec<String> = (r.iter())
            .map(|(a, b)| format!("{} to {}", name(&l[*a].s), name(&l[*b].s)))
            .collect();
        let _ = writeln!(out, "  line {li}: {}", list.join(", "));
    }
    let _ = writeln!(out, "stop states in all: {total}");
    let mut reach = 0;
    let _ = writeln!(
        out,
        "tilt cable at full reach (a jam-flagged path; shown, never a stop state), by line:"
    );
    for (li, l) in w.seen.iter().enumerate() {
        let r = runs(l.len(), |k| w.reach[li][k]);
        reach += r.iter().map(|(a, b)| b - a + 1).sum::<usize>();
        if !r.is_empty() {
            let list: Vec<String> = (r.iter())
                .map(|(a, b)| format!("{} to {}", name(&l[*a].s), name(&l[*b].s)))
                .collect();
            let _ = writeln!(out, "  line {li}: {}", list.join(", "));
        }
    }
    let _ = writeln!(out, "tilt cable at full reach in all: {reach}");
}

/// The report's hub law, microphone cable, guard and fallback lines.
fn write_cables(out: &mut String, w: &Sweep, law: &[String], signs: &[i32]) {
    let one_sign = signs.windows(2).all(|x| x[0] == x[1]);
    let _ = writeln!(
        out,
        "tilt cable hub law breaks: {}; one sign: {one_sign} ({:?})",
        law.len(),
        signs.first()
    );
    for x in law {
        let _ = writeln!(out, "  {x}");
    }
    let all = || (w.seen.iter().zip(&w.own)).flat_map(|(l, o)| l.iter().zip(o));
    let (mut most, mut at) = (0.0_f64, String::new());
    let mut flagged = Vec::new();
    for (x, o) in all() {
        if o.twist.abs() > most {
            (most, at) = (o.twist.abs(), name(&x.s));
        }
        if o.twist.abs() > TWIST_FLAG_TURNS {
            flagged.push(name(&x.s));
        }
    }
    let _ = writeln!(
        out,
        "microphone cable stored twist: largest {most:.3} turns at {at}; over {TWIST_FLAG_TURNS} turns (for Hugh 172) at {} states {flagged:?}",
        flagged.len()
    );
    let _ = writeln!(
        out,
        "microphone cable at every state (hub over its whole length, stored twist in turns):"
    );
    for (x, o) in all() {
        let _ = writeln!(
            out,
            "  {}: hub {}, twist {:+.3}",
            name(&x.s),
            o.mic_hub,
            o.twist
        );
    }
    // The guard over each state's path from 6 down (Norm 200 on #3144,
    // 7651424960 (c)).
    let g = |f: fn(&Guards) -> usize| {
        all().fold((0, String::new()), |m, (x, o)| {
            if f(&o.guards) > m.0 {
                (f(&o.guards), name(&x.s))
            } else {
                m
            }
        })
    };
    let ((c, cw), (s, sw)) = (g(|x| x.capped), g(|x| x.shortened));
    let stuck: Vec<String> = all()
        .filter(|(_, o)| o.guards.stuck > 0)
        .map(|(x, _)| name(&x.s))
        .collect();
    let _ = writeln!(
        out,
        "guard, over a state's path: most iterations move-capped {c} (to {cw}), most shortened by the part or pair guard {s} (to {sw}); paths with a solve that could not go on: {} {stuck:?}",
        stuck.len()
    );
    write_grips(out, w);
}

/// Friction's and the multipliers' sizes over the paths, and the
/// step-matrix fallbacks (Norm 200 on #3144, 7657490589 and 7657847097).
fn write_grips(out: &mut String, w: &Sweep) {
    let all = || (w.seen.iter().zip(&w.own)).flat_map(|(l, o)| l.iter().zip(o));
    let top = |f: fn(&Own) -> f64| {
        let mut v: Vec<(f64, String)> = all().map(|(x, o)| (f(o), name(&x.s))).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.truncate(10);
        v.iter()
            .map(|(v, n)| format!("{n} {v:.3e}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = writeln!(
        out,
        "largest lagged grip load over a path (top 10): {}",
        top(|o| o.load)
    );
    let _ = writeln!(
        out,
        "largest multiplier over a path (top 10): {}",
        top(|o| o.lambda)
    );
    let _ = writeln!(
        out,
        "widest friction rounding held at a state, mm (top 10): {}",
        top(|o| o.width)
    );
    let stiff = all().fold(0.0_f64, |m, (_, o)| m.max(o.stiff));
    let _ = writeln!(
        out,
        "largest stick stiffness over its contact weight at any state: {stiff:.6} (at most 1)"
    );
    let jams: Vec<String> = all()
        .filter(|(_, o)| o.jams > 0)
        .map(|(x, o)| format!("{} {}", name(&x.s), o.jams))
        .collect();
    let _ = writeln!(
        out,
        "possible jams (largest multiplier still growing over 10% in a step's last three rounds), paths: {}{}",
        jams.len(),
        if jams.is_empty() {
            String::new()
        } else {
            format!(" (path, steps): {}", jams.join(", "))
        }
    );
    let _ = writeln!(
        out,
        "largest multiplier growth over a step's last three rounds (top 10): {}",
        top(|o| o.growth)
    );
    let wide: Vec<String> = all()
        .filter(|(_, o)| o.wide > 0)
        .map(|(x, o)| format!("{} {}", name(&x.s), o.wide))
        .collect();
    let _ = writeln!(
        out,
        "grips past the 0.3 mm rounding ceiling (faults): {} paths{}",
        wide.len(),
        if wide.is_empty() {
            String::new()
        } else {
            format!(": {}", wide.join(", "))
        }
    );
    let most = all().max_by_key(|(_, o)| o.fallbacks.most);
    let share = all().max_by(|(_, a), (_, b)| {
        (a.fallbacks.with * b.fallbacks.solves).cmp(&(b.fallbacks.with * a.fallbacks.solves))
    });
    if let (Some((sm, m)), Some((ss, sh))) = (most, share) {
        let _ = writeln!(
            out,
            "step-matrix fallbacks: most in one solve {} (on the path to {}); the largest share of a path's solves with one: {} of {} (to {})",
            m.fallbacks.most, name(&sm.s), sh.fallbacks.with, sh.fallbacks.solves, name(&ss.s)
        );
    }
}

/// One state as `range::build` takes it.
fn swept(x: &Seen, fault: bool, band: bool, overshoot: bool) -> range::Swept {
    let t = Tenths::of(&x.s).expect("a number");
    range::Swept {
        rotation: t.rotation,
        tilt: t.tilt,
        fault,
        band,
        overshoot,
    }
}

/// The operating range from what the sweep found.
fn range_table(w: &Sweep) -> range::Table {
    let lines: Vec<Vec<range::Swept>> = (w.seen.iter().enumerate())
        .map(|(li, l)| {
            (l.iter().enumerate())
                .map(|(k, x)| {
                    let fault = w.bad[li][k] || w.reach[li][k];
                    swept(x, fault, w.band[li][k], w.stop(li, k))
                })
                .collect()
        })
        .collect();
    let extra: Vec<range::Swept> = (w.extra.iter())
        .map(|(x, fails, dirs)| {
            let pass = dirs.as_ref().is_some_and(Vec::is_empty);
            swept(x, *fails, false, pass)
        })
        .collect();
    range::build(&lines, &extra)
}

/// The report's operating range.
fn write_range(out: &mut String, w: &Sweep, t: &range::Table) {
    let flat: Vec<i32> = t.keys().filter(|k| k.1 == 0).map(|k| k.0).collect();
    let (lo, hi) = (flat.first().copied(), flat.last().copied());
    let deg = |x: Option<i32>| x.map_or(f64::NAN, |v| f64::from(v) / 10.0);
    let _ = writeln!(
        out,
        "operating range (#3183): {} states; rotation at tilt 0 from {}° to {}°",
        t.len(),
        deg(lo),
        deg(hi)
    );
    for ((r, tl), e) in t {
        if e.r#use == range::Use::Pass || e.decided {
            let _ = writeln!(
                out,
                "  ({}°, {}°): {:?}{}",
                f64::from(*r) / 10.0,
                f64::from(*tl) / 10.0,
                e.r#use,
                if e.decided { ", by decision" } else { "" }
            );
        }
    }
    let mut lines = BTreeMap::new();
    for (r, tl) in t.keys().filter(|k| k.1 != 0) {
        let e = lines.entry(*r).or_insert((*tl, *tl));
        e.0 = e.0.min(*tl);
        e.1 = e.1.max(*tl);
    }
    for (r, (a, b)) in lines {
        let _ = writeln!(
            out,
            "  tilt line at {}°: {}° to {}°",
            f64::from(r) / 10.0,
            f64::from(a) / 10.0,
            f64::from(b) / 10.0
        );
    }
    for (li, l) in w.edges.iter().enumerate() {
        for (k, e) in l.iter().enumerate() {
            let (a, b) = (&w.seen[li][k], &w.seen[li][k + 1]);
            let decided = |x: &Seen| swept(x, false, true, false).decided();
            if (e.forward.is_some() || e.backward.is_some()) && (decided(a) || decided(b)) {
                let still = e.apart.iter().any(|x| *x);
                let _ = writeln!(
                    out,
                    "  decided band edge {} - {}: with touching crossings left out the words {}",
                    name(&a.s),
                    name(&b.s),
                    if still { "STILL DIFFER" } else { "agree" }
                );
            }
        }
    }
    for (x, dirs) in &w.over_apart {
        let _ = writeln!(
            out,
            "  overshoot failure {} with touching crossings left out: {}",
            name(x),
            if dirs.is_empty() {
                "passes".to_string()
            } else {
                format!("fails {dirs:?}")
            }
        );
    }
    for (x, fails, dirs) in &w.extra {
        let k = Tenths::of(&x.s).map(|v| (v.rotation, v.tilt));
        let kept = k.is_some_and(|k| t.contains_key(&k));
        let why = if *fails {
            fail_line(&x.report)
        } else {
            format!("overshoot fails: {:?}", dirs.clone().unwrap_or_default())
        };
        let _ = writeln!(
            out,
            "  off-grid stop {}: {}",
            name(&x.s),
            if kept {
                "in range".to_string()
            } else {
                format!("out ({why})")
            }
        );
    }
}

#[test]
#[ignore = "long (every path step of 907 states and their continuations): run with --ignored in release"]
fn the_sweep() {
    let model = Model::reference();
    let w = Sweep::run(&model);
    let mut hubs: BTreeMap<(i64, i64), i32> = BTreeMap::new();
    for x in w.seen.iter().flatten() {
        let key = (x.s.tilt_deg.round() as i64, x.s.rotation_deg.round() as i64);
        hubs.insert(key, x.report.word.0[Which::Tilt as usize].hub);
    }
    let (law, signs) = hub_law(&hubs);
    let mut out = String::new();
    write_states(&mut out, &w);
    write_bands(&mut out, &w);
    write_cables(&mut out, &w, &law, &signs);
    let table = range_table(&w);
    write_range(&mut out, &w, &table);
    let target =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/stand-model-sweep.txt");
    std::fs::write(&target, &out).expect("write the sweep report");
    println!("{out}");
    let one_sign = signs.windows(2).all(|x| x[0] == x[1]);
    assert!(
        law.is_empty() && one_sign,
        "the tilt cable's hub law breaks:\n{out}"
    );
    let share = w.own.iter().flatten().fold(0.0_f64, |m, o| m.max(o.share));
    assert!(
        share <= CONTACT_SHARE_MOST,
        "the contact share is over {CONTACT_SHARE_MOST}:\n{out}"
    );
    let stiff = w.own.iter().flatten().fold(0.0_f64, |m, o| m.max(o.stiff));
    assert!(
        stiff <= 1.0 + 1e-12,
        "a stick stiffness is over its contact's weight:\n{out}"
    );
    let wide: usize = w.own.iter().flatten().map(|o| o.wide).sum();
    assert!(
        wide == 0,
        "{wide} grips need a rounding past the 0.3 mm ceiling:\n{out}"
    );
    // No state whose path has a jam-flagged step is a stop state, by the
    // sweep's own count of flagged steps (Norm 200 on #3144, 7665589285).
    let jammed_stops: Vec<String> = (w.seen.iter().enumerate())
        .flat_map(|(li, l)| (0..l.len()).map(move |k| (li, k)))
        .filter(|&(li, k)| w.own[li][k].jams > 0 && w.stop(li, k))
        .map(|(li, k)| name(&w.seen[li][k].s))
        .collect();
    assert!(
        jammed_stops.is_empty(),
        "stop states on a jam-flagged path: {jammed_stops:?}\n{out}"
    );
    // The operating range (Norm 200 on #3183, 7667879601): the committed
    // table must be what this sweep finds.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let kept = std::fs::read_to_string(dir.join("src/operating_range.txt")).unwrap_or_default();
    if range::parse(&kept) != table {
        let new = dir.join("../../target/operating_range.txt");
        std::fs::write(&new, range::write(&table)).expect("write the new range table");
    }
    assert!(
        range::parse(&kept) == table,
        "src/operating_range.txt differs from the sweep's range (the new table is in \
         target/operating_range.txt):\n{out}"
    );
    // 6 down: the rotation line's middle state.
    let six = w.seen[0]
        .iter()
        .position(|x| x.s.rotation_deg == 0.0)
        .expect("6 down");
    assert!(
        w.stop(0, six) && !w.bad[0][six],
        "6 down is not a stop state:\n{out}"
    );
}
