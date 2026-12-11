//! The sweep's checks (#3135 spec test 3; Norm 200, Q3): over the 187
//! states, every plug within 0.5 mm, no cable surface deeper than 0.3 mm in
//! a part or another cable, no NaN, every wind within ±0.5 turn of 6
//! down's plus rotation/360°.
//!
//! The approved page's solver does not pass yet: it has no cable-to-cable
//! contact, checks contact at points only, and its soft plug term leaves
//! gaps of about 1 mm. The frozen page's solver (Hugh 172) replaces it in
//! this PR, and this test stops being ignored then; the PR is not marked
//! ready before.

use timegrapher_stand_model::checks::{check, WIND_TOLERANCE_TURNS};
use timegrapher_stand_model::{sweep_states, Solver, State, Which};

#[test]
#[ignore = "fails on the approved page's solver; on with the frozen solver (#3135 section 3)"]
fn every_sweep_state_can_be_shown() {
    let mut solver = Solver::new();
    let six = check(solver.at(&State::SIX_DOWN).unwrap(), &State::SIX_DOWN);
    let mut bad = Vec::new();
    for s in sweep_states() {
        let solved = solver.at(&s).unwrap().clone();
        let r = check(&solved, &s);
        if !r.can_show() {
            bad.push(format!(
                "{:?}: gaps {:?}, deepest {:?}",
                (s.rotation_deg, s.tilt_deg),
                r.plug_gap_mm,
                r.deepest
            ));
        }
        for w in [Which::Tilt, Which::Microphone] {
            let i = w as usize;
            let want = six.wind_turns[i] + s.rotation_deg / 360.0;
            if (r.wind_turns[i] - want).abs() > WIND_TOLERANCE_TURNS {
                bad.push(format!(
                    "{:?}: {w:?} winds {:.2} turns, {want:.2} expected",
                    (s.rotation_deg, s.tilt_deg),
                    r.wind_turns[i]
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} failures:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
