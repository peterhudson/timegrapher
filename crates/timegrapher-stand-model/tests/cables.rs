//! The cables as a pure function of the held state (#3135 spec section 5;
//! Norm 200, Q1).

use timegrapher_stand_model::cables::{cold, Solver, Tenths};
use timegrapher_stand_model::{cable_bits, State};

/// Twenty held states across both rotation directions, full turns, tilt
/// both ways, off-grid angles and the manual joints.
fn states() -> Vec<State> {
    let j = |r: f64, t: f64, tube: f64, cradle: f64| State {
        rotation_deg: r,
        tilt_deg: t,
        tube_joint_deg: tube,
        cradle_joint_deg: cradle,
    };
    vec![
        State::SIX_DOWN,
        State::servos(0.1, 0.0),
        State::servos(1.0, 0.0),
        State::servos(2.0, 0.0),
        State::servos(3.3, -1.7),
        State::servos(45.0, 0.0),
        State::servos(-45.0, 0.0),
        State::servos(90.0, 90.0),
        State::servos(-90.0, -90.0),
        State::servos(90.0, -90.0),
        State::servos(133.37, 12.04),
        State::servos(180.0, 0.0),
        State::servos(-180.0, 30.0),
        State::servos(259.9, -45.0),
        State::servos(340.0, 0.0),
        State::servos(-340.0, 0.0),
        State::servos(370.0, 10.0),
        j(0.0, 0.0, 90.0, 0.0),
        j(0.0, 0.0, 0.0, 30.0),
        j(90.0, 20.0, 45.5, 12.0),
    ]
}

/// The states normal CI checks the cache on, near 6 down; the slow job
/// checks all twenty.
fn quick_states() -> Vec<State> {
    vec![
        State::SIX_DOWN,
        State::servos(2.0, 0.0),
        State::servos(3.3, -1.7),
        State {
            cradle_joint_deg: 30.0,
            ..State::SIX_DOWN
        },
    ]
}

/// One solver, its cache warmed in an order unlike the path's, against a
/// cold solve of each of `states`.
fn cache_matches_cold(states: Vec<State>) {
    let mut solver = Solver::new();
    let mut order = states;
    order.reverse();
    let cached: Vec<Vec<u8>> = order
        .iter()
        .map(|s| cable_bits(solver.at(s).expect("a number")))
        .collect();
    for (s, bits) in order.iter().zip(cached) {
        let cold = cold(s).expect("a number");
        assert!(cable_bits(&cold) == bits, "cached and cold differ at {s:?}");
    }
}

#[test]
fn a_cached_answer_equals_a_cold_solve_near_six_down() {
    cache_matches_cold(quick_states());
}

#[test]
#[ignore = "slow (hours): the stand-model-slow CI job runs it"]
fn a_cached_answer_equals_a_cold_solve_bit_for_bit() {
    cache_matches_cold(states());
}

#[test]
fn the_same_held_state_near_six_down_draws_the_same_cables() {
    let s = State::servos(3.3, -1.7);
    let mut a = Solver::new();
    let first = cable_bits(a.at(&s).unwrap());
    let mut b = Solver::new();
    for other in [State::servos(-4.0, 2.0), State::servos(6.0, -2.0)] {
        b.at(&other);
    }
    assert!(cable_bits(b.at(&s).unwrap()) == first);
}

#[test]
#[ignore = "slow (hours): the stand-model-slow CI job runs it"]
fn the_same_held_state_draws_the_same_cables_whatever_came_before() {
    let s = State::servos(133.37, 12.04);
    let mut a = Solver::new();
    let first = cable_bits(a.at(&s).unwrap());
    let mut b = Solver::new();
    for other in [
        State::servos(-200.0, 50.0),
        State::servos(300.0, -80.0),
        State::servos(10.0, 0.0),
    ] {
        b.at(&other);
    }
    assert!(cable_bits(b.at(&s).unwrap()) == first);
}

#[test]
fn the_state_is_rounded_to_tenths_before_the_solve() {
    let mut solver = Solver::new();
    let a = cable_bits(solver.at(&State::servos(12.34, 0.0)).unwrap());
    let b = cable_bits(solver.at(&State::servos(12.25, 0.04)).unwrap());
    assert!(a == b, "12.34 and 12.25 both round to 12.3");
    let t = Tenths::of(&State::servos(12.34, 0.0)).unwrap();
    assert_eq!(t.rotation, 123);
}

#[test]
fn a_state_that_is_not_a_number_has_no_cables() {
    let mut solver = Solver::new();
    assert!(solver.at(&State::servos(f64::NAN, 0.0)).is_none());
    assert!(solver.at(&State::servos(0.0, f64::INFINITY)).is_none());
}
