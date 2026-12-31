use super::*;
use crate::pose::{turn, Turn};
use crate::stop::Stop;

fn limits(low: f64, high: f64) -> Limits {
    Limits::new(low, high).unwrap()
}

fn axis(role: Role, direction: Direction, zero: u16, low: f64, high: f64) -> Axis {
    Axis::new(role, direction, zero, limits(low, high)).unwrap()
}

/// Servos with their limits on either side of the encoder's seam, either
/// direction, near and far from it, and the widest limits allowed.
fn axes() -> Vec<Axis> {
    let widest = DEG_PER_TURN - MIN_GAP_DEG;
    let mut out = Vec::new();
    for direction in [Direction::Forward, Direction::Reversed] {
        for zero in [0, 7, 2048, 4000, 4095] {
            for (low, high) in [
                (-170.0, 170.0),
                (-45.0, 300.0),
                (-90.0, 90.0),
                (-widest / 2.0, widest / 2.0),
                (10.0, 20.0),
                (-300.0, -30.0),
            ] {
                out.push(axis(Role::Rotation, direction, zero, low, high));
            }
        }
    }
    out
}

fn inside(a: &Axis, raw: u16) -> f64 {
    match a.reading(raw) {
        Reading::Inside { deg } => deg,
        r => panic!("{raw} reads {r:?} on {a:?}"),
    }
}

/// #3030 "Tests asked for": every raw count maps to one angle inside the
/// limits or to the gap. An angle inside lies within the limits (give or
/// take the edge slack) and leads back to the same count; the counts
/// inside cover the limits' span, and the rest are the gap.
#[test]
fn every_raw_count_reads_one_angle_inside_or_the_gap() {
    for a in axes() {
        let l = a.limits();
        let mut n_inside = 0;
        for raw in 0..COUNTS_PER_TURN {
            match a.reading(raw) {
                Reading::Inside { deg } => {
                    n_inside += 1;
                    assert!(
                        deg >= l.low_deg() - EDGE_SLACK_DEG && deg <= l.high_deg() + EDGE_SLACK_DEG,
                        "{raw} -> {deg} on {a:?}"
                    );
                    assert_eq!(a.raw_at(deg), raw, "{deg} on {a:?}");
                    // No other turn of that angle is inside too.
                    for other in [deg - DEG_PER_TURN, deg + DEG_PER_TURN] {
                        assert!(
                            other < l.low_deg() - EDGE_SLACK_DEG
                                || other > l.high_deg() + EDGE_SLACK_DEG
                        );
                    }
                }
                Reading::Outside {
                    past_high_deg,
                    short_of_low_deg,
                } => {
                    assert!(past_high_deg > EDGE_SLACK_DEG, "{raw} on {a:?}");
                    assert!(short_of_low_deg > 0.0, "{raw} on {a:?}");
                    let gap = DEG_PER_TURN - (l.high_deg() - l.low_deg());
                    assert!(
                        (past_high_deg + short_of_low_deg - gap).abs() < 1e-9,
                        "{raw} on {a:?}"
                    );
                }
            }
        }
        let span = counts_of(l.high_deg() - l.low_deg() + 2.0 * EDGE_SLACK_DEG);
        assert!(
            (f64::from(n_inside) - span).abs() <= 1.0,
            "{n_inside} counts inside, span {span} counts, on {a:?}"
        );
    }
}

/// The servo's zero reads 0°, and the count rising turns the angle the
/// way its direction says.
#[test]
fn the_zero_reads_zero_and_the_direction_sets_the_sign() {
    let fwd = axis(Role::Tilt, Direction::Forward, 4000, -100.0, 100.0);
    let rev = axis(Role::Tilt, Direction::Reversed, 4000, -100.0, 100.0);
    assert_eq!(fwd.reading(4000), Reading::Inside { deg: 0.0 });
    // 4000 + 1024 counts wraps to 928: a quarter turn.
    assert_eq!(fwd.reading(928), Reading::Inside { deg: 90.0 });
    assert_eq!(rev.reading(928), Reading::Inside { deg: -90.0 });
    assert_eq!(rev.reading(4000 - 1024), Reading::Inside { deg: 90.0 });
}

/// #3030 "Tests asked for": a planned move never crosses the gap. From
/// every count inside to angles all round the turn, the move ends inside
/// the limits at the count its angle reads, and the way it travels stays
/// inside them: it starts and ends inside, and the limits are one
/// stretch with the gap outside it.
#[test]
fn no_planned_move_crosses_the_gap() {
    let turn = i32::from(COUNTS_PER_TURN);
    for a in axes() {
        let l = a.limits();
        for raw in (0..COUNTS_PER_TURN).step_by(37) {
            let Reading::Inside { deg: from } = a.reading(raw) else {
                continue;
            };
            for want in (-720..=720).step_by(15).map(f64::from) {
                match a.plan(raw, want) {
                    Ok(m) => {
                        assert!(m.to_deg >= l.low_deg() && m.to_deg <= l.high_deg());
                        let turns = (m.to_deg - want) / DEG_PER_TURN;
                        assert!(
                            (turns - turns.round()).abs() < 1e-9,
                            "{want} -> {}",
                            m.to_deg
                        );
                        assert!((inside(&a, m.goal) - m.to_deg).abs() < deg_of(1.0));
                        // The travel is the change of angle in counts,
                        // never the other way round the turn.
                        let travel = deg_of(f64::from(a.direction.sign() * m.travel_counts));
                        assert!(
                            (travel - (m.to_deg - from)).abs() < deg_of(1.0),
                            "{from} to {} travels {travel} on {a:?}",
                            m.to_deg
                        );
                        assert_eq!(
                            (i32::from(raw) + m.travel_counts).rem_euclid(turn),
                            i32::from(m.goal)
                        );
                        let end = i32::from(raw) + m.travel_counts;
                        assert_eq!(m.crosses_seam, !(0..turn).contains(&end));
                    }
                    Err(PlanError::Unreachable { deg }) => {
                        assert_eq!(deg, want);
                        assert_eq!(l.place(want), None);
                    }
                    Err(e) => panic!("{e:?} from {raw} on {a:?}"),
                }
            }
        }
    }
}

impl Reading {
    fn deg(self) -> f64 {
        match self {
            Reading::Inside { deg } => deg,
            Reading::Outside { .. } => f64::NAN,
        }
    }
}

/// The shorter way round would cross the gap: limits ±170°, from +160°
/// to −160° the move goes 320° anticlockwise, not 40° clockwise through
/// the gap. A planner that took the shorter way fails here.
#[test]
fn a_move_takes_the_long_way_round_rather_than_cross_the_gap() {
    let a = axis(Role::Rotation, Direction::Forward, 2048, -170.0, 170.0);
    let at_160 = a.raw_at(160.0);
    let m = a.plan(at_160, -160.0).unwrap();
    assert_eq!(m.to_deg, -160.0);
    assert!(m.travel_counts < 0);
    assert!((deg_of(f64::from(m.travel_counts)) + 320.0).abs() < deg_of(1.0));
    // Asked as +200°, the same place: still the way inside the limits.
    assert_eq!(a.plan(at_160, 200.0).unwrap(), m);
}

/// The encoder's seam (4095 to 0) inside the limits: the move across it
/// is marked, so the controller doesn't send the servo the other way
/// round through the gap.
#[test]
fn a_move_across_the_encoders_seam_is_marked() {
    let a = axis(Role::Rotation, Direction::Forward, 0, -170.0, 170.0);
    let m = a.plan(a.raw_at(-10.0), 10.0).unwrap();
    assert!(m.crosses_seam);
    assert_eq!(m.goal, a.raw_at(10.0));
    assert!(m.travel_counts > 0);
    let n = a.plan(a.raw_at(10.0), 20.0).unwrap();
    assert!(!n.crosses_seam);
}

/// #3030 "Tests asked for": recovery from a start in the gap. Nothing is
/// planned from there, on either servo; a jog moves it by the step, and
/// jogging toward the nearer limit brings it back inside, after which
/// moves plan again.
#[test]
fn from_the_gap_nothing_moves_until_it_is_jogged_back() {
    let rot = axis(Role::Rotation, Direction::Reversed, 3000, -170.0, 170.0);
    let tilt = axis(Role::Tilt, Direction::Forward, 1000, -100.0, 100.0);
    let stand = Stand::new(rot, tilt).unwrap();
    // 175°: 5° past the high limit, 15° short of the low one.
    let lost = rot.raw_at(175.0);
    let Reading::Outside {
        past_high_deg,
        short_of_low_deg,
    } = rot.reading(lost)
    else {
        panic!("175° reads inside")
    };
    assert!((past_high_deg - 5.0).abs() < deg_of(1.0));
    assert!((short_of_low_deg - 15.0).abs() < deg_of(1.0));
    assert!(matches!(
        rot.plan(lost, 0.0),
        Err(PlanError::Outside { .. })
    ));
    let home = tilt.raw_at(0.0);
    assert!(matches!(
        stand.plan(home, lost, REST),
        Err(StandError::Outside {
            role: Role::Rotation,
            ..
        })
    ));
    // The tilt servo lost instead: the same.
    let tilt_lost = tilt.raw_at(150.0);
    assert!(matches!(
        stand.plan(tilt_lost, rot.raw_at(0.0), REST),
        Err(StandError::Outside {
            role: Role::Tilt,
            ..
        })
    ));
    // Jog back toward the high limit, 1° at a time.
    let mut raw = lost;
    let mut jogs = 0;
    while let Reading::Outside { .. } = rot.reading(raw) {
        raw = rot.jog(raw, -1.0).goal;
        jogs += 1;
        assert!(jogs <= 5, "still outside after {jogs} jogs");
    }
    assert!(stand.plan(home, raw, Position::H9).is_ok());
}

/// A jog inside the limits stops at the limit rather than enter the gap.
#[test]
fn a_jog_stops_at_the_limit() {
    let a = axis(Role::Rotation, Direction::Forward, 100, -170.0, 170.0);
    let m = a.jog(a.raw_at(165.0), 15.0);
    assert_eq!(m.to_deg, 170.0);
    assert!((a.reading(m.goal).deg() - 170.0).abs() < deg_of(1.0));
    let m = a.jog(a.raw_at(-169.0), -5.0);
    assert_eq!(m.to_deg, -170.0);
    let m = a.jog(a.raw_at(0.0), 0.1);
    assert!((m.to_deg - 0.1).abs() < 1e-9);
}

/// A jog never moves against its button: from a reading in the slack
/// past a limit, a jog further out moves nothing and a jog back in moves
/// by its step (math ruling on #3032). Clamping to the limit instead
/// would pull it back the wrong way.
#[test]
fn a_jog_from_past_a_limit_never_moves_against_its_button() {
    let a = axis(Role::Tilt, Direction::Forward, 1000, -90.0, 90.0);
    for (past, out) in [(90.0 + 0.6, 1.0), (-90.0 - 0.6, -1.0)] {
        let raw = a.raw_at(past);
        let deg = a.reading(raw).deg();
        assert!((deg - past).abs() < deg_of(1.0), "{past} reads {deg}");
        for step in [0.1, 1.0, 15.0] {
            let m = a.jog(raw, out * step);
            assert_eq!(m.travel_counts, 0, "{past} jogged out by {step}");
            assert_eq!(m.goal, raw);
            let m = a.jog(raw, -out * step);
            assert_eq!(
                m.travel_counts.signum(),
                -(out as i32),
                "{past} back by {step}"
            );
            assert!(
                (m.to_deg - (deg - out * step)).abs() < 1e-9,
                "{past} back by {step} reaches {}",
                m.to_deg
            );
        }
    }
}

/// A jog from the gap starts where the servo reads and stops at the
/// first limit it reaches, either way, however big the step: it never
/// runs on through the limits (code review on #3032).
#[test]
fn a_jog_from_the_gap_stops_at_the_first_limit() {
    let a = axis(Role::Rotation, Direction::Forward, 2048, -170.0, 170.0);
    let lost = a.raw_at(175.0);
    // From where it reads: 1° back is 174°, still in the gap.
    let m = a.jog(lost, -1.0);
    assert!((m.to_deg - 174.0).abs() < deg_of(1.0), "{}", m.to_deg);
    let Reading::Outside { past_high_deg, .. } = a.reading(m.goal) else {
        panic!("174° reads inside")
    };
    assert!((past_high_deg - 4.0).abs() < deg_of(1.0));
    // A big step back stops at the high limit, 5° away.
    let m = a.jog(lost, -400.0);
    assert!((deg_of(f64::from(m.travel_counts)) + 5.0).abs() < deg_of(1.0));
    assert!((a.reading(m.goal).deg() - 170.0).abs() < deg_of(1.0));
    // Forward, it crosses the rest of the gap to the low limit, 15° on.
    let m = a.jog(lost, 400.0);
    assert!((deg_of(f64::from(m.travel_counts)) - 15.0).abs() < deg_of(1.0));
    assert!((a.reading(m.goal).deg() + 170.0).abs() < deg_of(1.0));
}

/// A step that is not a finite number moves nothing, inside or from the
/// gap (a typed "nan" parses as one).
#[test]
fn a_jog_by_a_step_that_is_not_a_number_moves_nothing() {
    let a = axis(Role::Rotation, Direction::Reversed, 100, -170.0, 170.0);
    for at in [100.0, -169.0, 175.0, 185.0] {
        let raw = a.raw_at(at);
        for step in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let m = a.jog(raw, step);
            assert_eq!(m.travel_counts, 0, "{step} from {at}");
            assert_eq!(m.goal, raw, "{step} from {at}");
            assert!(!m.crosses_seam);
        }
    }
}

/// A stand reads both servos before anything else: with the rotation
/// servo in the gap, a position its limits miss is still "outside" (jog
/// it back), not "unreached" (change the limits).
#[test]
fn a_servo_in_the_gap_comes_before_a_position_out_of_reach() {
    let s = stand((-170.0, 170.0), (-100.0, 100.0));
    let lost = s.rotation.raw_at(175.0);
    assert!(matches!(
        s.plan(s.tilt.raw_at(0.0), lost, Position::H6),
        Err(StandError::Outside {
            role: Role::Rotation,
            ..
        })
    ));
    assert!(matches!(
        s.plan(s.tilt.raw_at(150.0), s.rotation.raw_at(0.0), Position::H6),
        Err(StandError::Outside {
            role: Role::Tilt,
            ..
        })
    ));
}

/// Limits must leave a gap of at least MIN_GAP_DEG and be in order.
#[test]
fn limits_must_leave_the_gap() {
    assert_eq!(Limits::new(10.0, 10.0), Err(LimitsError::Empty));
    assert_eq!(Limits::new(20.0, 10.0), Err(LimitsError::Empty));
    assert_eq!(Limits::new(f64::NAN, 10.0), Err(LimitsError::NotFinite));
    assert_eq!(
        Limits::new(-180.0, 180.0),
        Err(LimitsError::GapTooSmall { gap_deg: 0.0 })
    );
    let widest = DEG_PER_TURN - MIN_GAP_DEG;
    assert!(Limits::new(0.0, widest).is_ok());
    assert!(Limits::new(0.0, widest + 0.1).is_err());
    assert!(Axis::new(
        Role::Tilt,
        Direction::Forward,
        COUNTS_PER_TURN,
        limits(0.0, 10.0)
    )
    .is_none());
}

fn stand(rot: (f64, f64), tilt: (f64, f64)) -> Stand {
    Stand::new(
        axis(Role::Rotation, Direction::Forward, 1234, rot.0, rot.1),
        axis(Role::Tilt, Direction::Reversed, 3210, tilt.0, tilt.1),
    )
    .unwrap()
}

/// #3030's table: 6 Down at rest, 3 Down 90° clockwise, 12 Down 180°, 9 Down 90°
/// anticlockwise, dial up from 9 Down and dial down from 3 Down, both by
/// tilt −90° (#3338).
#[test]
fn the_positions_sit_at_the_specs_angles() {
    let s = stand((-170.0, 180.0), (-100.0, 100.0));
    let at = |p| s.angles(p).unwrap();
    let a = |tilt_deg, rotation_deg| Angles {
        tilt_deg,
        rotation_deg,
    };
    assert_eq!(REST, Position::H12);
    assert_eq!(at(Position::H12), a(0.0, 0.0)); // 6 Down
    assert_eq!(at(Position::H9), a(0.0, 90.0)); // 3 Down
    assert_eq!(at(Position::H6), a(0.0, 180.0)); // 12 Down
    assert_eq!(at(Position::H3), a(0.0, -90.0)); // 9 Down
    assert_eq!(at(Position::CH), a(-90.0, -90.0));
    assert_eq!(at(Position::CB), a(-90.0, 90.0));
}

/// The rotations come from core's position list, not a second table:
/// from one upright position to the next, the rotation changes by the
/// turn crate::pose gives, and the Dynamic Poise stops are 45° apart.
#[test]
fn rotations_follow_the_poses_turns() {
    let s = stand((-1.0, 348.0), (-100.0, 100.0));
    for a in Position::UPRIGHT {
        for b in Position::UPRIGHT {
            let d = s.angles(b).unwrap().rotation_deg - s.angles(a).unwrap().rotation_deg;
            let want = match turn(a, b) {
                Some(Turn::Rotate { deg }) => deg,
                None => 0.0,
                t => panic!("{t:?}"),
            };
            assert_eq!((d - want).rem_euclid(DEG_PER_TURN), 0.0, "{a:?} to {b:?}");
        }
    }
    let stops: Vec<f64> = Position::UPRIGHT
        .iter()
        .map(|&p| s.angles(p).unwrap().rotation_deg)
        .collect();
    assert_eq!(stops, [90.0, 135.0, 180.0, 225.0, 270.0, 315.0, 0.0, 45.0]);
}

/// Where an angle can be reached two ways, the one inside the limits:
/// 12 Down is +180° with room clockwise, −180° with room anticlockwise.
#[test]
fn a_position_is_taken_the_way_inside_the_limits() {
    let cw = stand((-85.0, 265.0), (-100.0, 100.0));
    let acw = stand((-265.0, 85.0), (-100.0, 100.0));
    assert_eq!(cw.angles(Position::H6).unwrap().rotation_deg, 180.0);
    assert_eq!(acw.angles(Position::H6).unwrap().rotation_deg, -180.0);
    assert!(cw.angles(Position::H3).is_err());
    assert_eq!(acw.angles(Position::H3).unwrap().rotation_deg, -90.0);
}

/// Lying flat with 3 Down (rotation +90°) out of reach, from 9 Down (−90°) with
/// the tilt reversed: turned half round, the same tilt faces the other
/// way.
#[test]
fn dial_up_from_9d_reverses_the_tilt() {
    let s = stand((-180.0, 45.0), (-100.0, 100.0));
    let du = s.angles(Position::CH).unwrap();
    assert_eq!((du.tilt_deg, du.rotation_deg), (-90.0, -90.0));
    let dd = s.angles(Position::CB).unwrap();
    assert_eq!((dd.tilt_deg, dd.rotation_deg), (90.0, -90.0));
}

/// A turn of `deg` degrees about the unit vector `axis`, right-handed
/// (Rodrigues).
fn turned(v: [f64; 3], axis: [f64; 3], deg: f64) -> [f64; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    let [x, y, z] = axis;
    let dot = x * v[0] + y * v[1] + z * v[2];
    let cross = [
        y * v[2] - z * v[1],
        z * v[0] - x * v[2],
        x * v[1] - y * v[0],
    ];
    std::array::from_fn(|i| v[i] * c + cross[i] * s + axis[i] * dot * (1.0 - c))
}

/// Where the stand at `a` puts a direction fixed in the watch, given at
/// rest (6 Down). Frame: +X to the user's right, +Y away from the user, +Z
/// up; at 6 Down the dial faces −Y with 12 at +Z and the crown (3) at +X.
/// The tilt turns first, about the watch's 12–6 line (+Z at rest), its +
/// the way that faces the dial up at 3 Down; the rotation servo carries it
/// and turns clockwise as you look at the dial, about +Y.
pub(crate) fn posed(a: Angles, v: [f64; 3]) -> [f64; 3] {
    let tilted = turned(v, [0.0, 0.0, -1.0], a.tilt_deg);
    turned(tilted, [0.0, 1.0, 0.0], a.rotation_deg)
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

/// A rigid-body check of every way `ways` gives (math ruling on #3030):
/// with the crown toward the clamp, each upright faces the user with its
/// own hour at the top, DU faces the dial up and DD down. It fails on
/// the old lying ways (rotation 0, which face the dial sideways) and on
/// a 9 Down way whose tilt is not reversed.
#[test]
fn the_lying_ways_face_the_dial_up_and_down() {
    const DIAL: [f64; 3] = [0.0, -1.0, 0.0];
    const UP: [f64; 3] = [0.0, 0.0, 1.0];
    // At rest: 6 Down faces the user, crown at the right, 12 at the top.
    assert!(near(posed(ways(REST)[0], DIAL), DIAL));
    assert!(near(posed(ways(REST)[0], [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
    for p in Position::TEN {
        let all = ways(p);
        assert!(!all.is_empty(), "{p:?}");
        for way in all {
            let dial = posed(way, DIAL);
            match p.top_deg() {
                Some(top) => {
                    assert!(near(dial, DIAL), "{p:?} at {way:?} faces {dial:?}");
                    // The hour `top` clockwise of 12 as you look at the
                    // dial, at rest: toward +X from +Z.
                    let (s, c) = top.to_radians().sin_cos();
                    let hour = posed(way, [s, 0.0, c]);
                    assert!(near(hour, UP), "{p:?} at {way:?} puts its hour at {hour:?}");
                }
                None => {
                    let want = if p == Position::CH {
                        UP
                    } else {
                        [0.0, 0.0, -1.0]
                    };
                    assert!(near(dial, want), "{p:?} at {way:?} faces {dial:?}");
                }
            }
        }
    }
}

/// Tilt to one side of level reaches both lying positions: from 3 Down with
/// tilt up to +90°, from 3 Down and 9 Down with tilt down to −90°.
#[test]
fn one_side_of_tilt_reaches_both_lying_positions() {
    let rot = (-135.0, 180.0);
    let a = |s: &Stand, p| {
        let x = s.angles(p).unwrap();
        (x.tilt_deg, x.rotation_deg)
    };
    let up_side = stand(rot, (-5.0, 95.0));
    assert_eq!(a(&up_side, Position::CH), (90.0, 90.0));
    assert_eq!(a(&up_side, Position::CB), (90.0, -90.0));
    assert!(up_side.unreached().is_empty(), "{:?}", up_side.unreached());
    let down_side = stand(rot, (-95.0, 5.0));
    assert_eq!(a(&down_side, Position::CH), (-90.0, -90.0));
    assert_eq!(a(&down_side, Position::CB), (-90.0, 90.0));
    assert!(
        down_side.unreached().is_empty(),
        "{:?}",
        down_side.unreached()
    );
}

/// The reach check names each position the limits miss, the servo and
/// the angle it needs: limits stopping at ±170° miss 12 Down (180°).
#[test]
fn the_reach_check_names_what_the_limits_miss() {
    let s = stand((-170.0, 170.0), (-100.0, 100.0));
    let missed = s.unreached();
    assert_eq!(missed.len(), 1, "{missed:?}");
    assert_eq!(missed[0].position, Position::H6);
    assert_eq!(missed[0].role, Role::Rotation);
    assert_eq!(missed[0].need_deg, 180.0);
    assert_eq!(missed[0].limits, limits(-170.0, 170.0));
    assert!(matches!(
        s.plan(s.tilt.raw_at(0.0), s.rotation.raw_at(0.0), Position::H6),
        Err(StandError::Unreached(u)) if u == missed[0]
    ));
    // Tilt that can't lie flat misses both, named on the tilt servo.
    let flat = stand((-170.0, 180.0), (-45.0, 45.0));
    let missed = flat.unreached();
    assert_eq!(
        missed
            .iter()
            .map(|u| (u.position, u.role))
            .collect::<Vec<_>>(),
        [(Position::CH, Role::Tilt), (Position::CB, Role::Tilt)]
    );
    assert_eq!(missed[0].need_deg, -90.0);
    // The owner's 315° of rotation from 6 Down reaches every stop.
    assert!(stand((-45.0, 270.0), (-90.0, 90.0)).unreached().is_empty());
}

/// A stand move plans both servos to the position from their readings.
#[test]
fn a_stand_move_reaches_the_position() {
    let s = stand((-45.0, 270.0), (-95.0, 95.0));
    let (t0, r0) = (s.tilt.raw_at(0.0), s.rotation.raw_at(0.0));
    for p in Position::TEN {
        let m = s.plan(t0, r0, p).unwrap();
        let want = s.angles(p).unwrap();
        assert_eq!(m.tilt.to_deg, want.tilt_deg, "{p:?}");
        assert_eq!(m.rotation.to_deg, want.rotation_deg, "{p:?}");
        assert_eq!(s.tilt.reading(m.tilt.goal).deg(), want.tilt_deg, "{p:?}");
    }
    assert!(Stand::new(s.tilt, s.rotation).is_none());
}

/// After the servo's own recentring, every count shifts by one amount
/// and the recentred axis reads each shifted count at the same angle.
#[test]
fn recentring_moves_the_zero_with_the_counts() {
    for a in axes() {
        for (raw, mid) in [
            (0, 2048),
            (783, 2048),
            (4095, 2048),
            (2048, 2048),
            (3000, 0),
        ] {
            let r = a.recentred(raw, mid);
            let shift = i32::from(mid) - i32::from(raw);
            assert_eq!(r.role(), a.role());
            assert_eq!(r.direction(), a.direction());
            assert_eq!(r.limits(), a.limits());
            for c in (0..COUNTS_PER_TURN).step_by(37) {
                let moved = (i32::from(c) + shift).rem_euclid(4096) as u16;
                assert_eq!(r.reading(moved), a.reading(c), "{a:?} {raw}->{mid} at {c}");
            }
        }
    }
}

/// The seam lies in the gap exactly when no planned move or jog from a
/// count inside the limits crosses it.
#[test]
fn a_seam_in_the_gap_is_never_crossed() {
    for a in axes() {
        let mut crossed = false;
        for c in (0..COUNTS_PER_TURN).step_by(11) {
            if !matches!(a.reading(c), Reading::Inside { .. }) {
                continue;
            }
            for to in [
                a.limits().low_deg(),
                a.limits().middle_deg(),
                a.limits().high_deg(),
            ] {
                crossed |= a.plan(c, to).unwrap().crosses_seam;
            }
            for step in [-400.0, 400.0] {
                crossed |= a.jog(c, step).crosses_seam;
            }
        }
        assert_eq!(a.seam_in_gap(), !crossed, "{a:?}");
    }
}

#[test]
fn the_middle_of_the_limits_is_half_a_turn_from_the_middle_of_the_gap() {
    for (low, high) in [(-150.0, 150.0), (-45.0, 270.0), (10.0, 20.0)] {
        let l = limits(low, high);
        let gap_middle = high + (DEG_PER_TURN - (high - low)) / 2.0;
        assert_eq!(gap_middle - l.middle_deg(), DEG_PER_TURN / 2.0);
    }
}

/// A seam on the gap's very edge is not in the gap: count 4095 reads just
/// inside the slack past the high limit and count 0 outside, so a jog
/// that stops in the slack would cross it (Vernon 232 on #3034).
#[test]
fn a_seam_on_the_edge_of_the_gap_is_not_in_it() {
    let a = axis(Role::Rotation, Direction::Forward, 0, -300.0, -1.05);
    assert!(matches!(
        a.reading(COUNTS_PER_TURN - 1),
        Reading::Inside { .. }
    ));
    assert!(matches!(a.reading(0), Reading::Outside { .. }));
    assert!(!a.seam_in_gap());
}

/// Each servo's limits are named as the stand vocabulary names them
/// (section 5b), − end then +: never "low" and "high" to a user.
#[test]
fn limits_are_named_by_the_way_each_servo_turns() {
    assert_eq!(Role::Rotation.limit_names(), ["anticlockwise", "clockwise"]);
    assert_eq!(
        Role::Tilt.limit_names(),
        ["clamp-away-from-you", "clamp-toward-you"]
    );
}

/// How far `deg` lies from the rotation's seam, round the turn, degrees.
fn from_seam(deg: f64) -> f64 {
    let d = (deg - ROTATION_SEAM_DEG).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Every stop of a Dynamic Poise test ([`Stop::poise`]), as the angles
/// the stand holds it at.
fn poise_stops() -> Vec<(Position, Angles)> {
    Stop::poise()
        .iter()
        .map(|s| s.position().expect("a named stop"))
        .flat_map(|p| ways(p).into_iter().map(move |a| (p, a)))
        .collect()
}

/// Every named position's angles, each way it can be reached.
fn named() -> Vec<(Position, Angles)> {
    let mut all: Vec<Position> = Position::UPRIGHT.to_vec();
    all.extend([Position::CH, Position::CB]);
    all.into_iter()
        .flat_map(|p| ways(p).into_iter().map(move |a| (p, a)))
        .collect()
}

/// Plan #3198, step 1: the reference limits, from the seam kept where
/// it was set (Norm 245 on #3284).
#[test]
fn the_reference_limits_put_the_seam_between_two_stops() {
    assert_eq!(ROTATION_SEAM_DEG, 191.25);
    assert_eq!(ROTATION_LIMITS_DEG, [-163.75, 186.25]);
    assert_eq!(TILT_LIMITS_DEG, [-95.0, 95.0]);
    let [low, high] = ROTATION_LIMITS_DEG;
    assert_eq!(360.0 - (high - low), MIN_GAP_DEG);
    assert!(Limits::new(low, high).is_ok());
    assert!(Limits::new(TILT_LIMITS_DEG[0], TILT_LIMITS_DEG[1]).is_ok());
    assert!(high <= 200.0 && low >= -200.0, "inside ±200° (14 Dec)");
}

/// Every Dynamic Poise stop and every named position, each way it is
/// reached, lies inside the reference limits and further from the seam
/// than half the gap and the slack past a limit, 6° (Norm 245 on #3284);
/// the nearest, 12 down, is 11.25° from it.
#[test]
fn every_stop_lies_inside_the_limits_away_from_the_seam() {
    let rotation = Limits::new(ROTATION_LIMITS_DEG[0], ROTATION_LIMITS_DEG[1]).unwrap();
    let tilt = Limits::new(TILT_LIMITS_DEG[0], TILT_LIMITS_DEG[1]).unwrap();
    let least = MIN_GAP_DEG / 2.0 + EDGE_SLACK_DEG;
    let mut checked = 0;
    let mut nearest = f64::INFINITY;
    let stops = poise_stops()
        .into_iter()
        .map(|(p, a)| (format!("poise {p:?}"), a));
    let positions = named().into_iter().map(|(p, a)| (format!("{p:?}"), a));
    for (what, a) in stops.chain(positions) {
        let r = rotation.place(a.rotation_deg);
        assert!(r.is_some(), "{what}: rotation {} outside", a.rotation_deg);
        assert!(
            tilt.place(a.tilt_deg).is_some(),
            "{what}: tilt {}",
            a.tilt_deg
        );
        let away = from_seam(a.rotation_deg);
        assert!(away > least, "{what}: {away}° from the seam");
        nearest = nearest.min(away);
        checked += 1;
    }
    assert_eq!(checked, 8 + 8 + 4);
    assert!((nearest - 11.25).abs() < 1e-9, "{nearest}");
}

/// With the seam at +191.25°, either way the servo turns, a move from any
/// stop to any other never crosses it.
#[test]
fn a_move_between_any_two_stops_never_crosses_the_seam() {
    let limits = Limits::new(ROTATION_LIMITS_DEG[0], ROTATION_LIMITS_DEG[1]).unwrap();
    let seam_counts = (ROTATION_SEAM_DEG * 4096.0 / 360.0).round() as i32;
    let mut tops: Vec<f64> = poise_stops().iter().map(|(_, a)| a.rotation_deg).collect();
    tops.extend(named().iter().map(|(_, a)| a.rotation_deg));
    for direction in [Direction::Forward, Direction::Reversed] {
        let sign = direction.sign();
        // Raw count 0 (the seam) lies at +191.25°.
        let zero = (-sign * seam_counts).rem_euclid(4096) as u16;
        let axis = Axis::new(Role::Rotation, direction, zero, limits).unwrap();
        assert!(axis.seam_in_gap(), "{direction:?}");
        let raw_at = |deg: f64| {
            let deg = limits.place(deg).unwrap();
            (i32::from(zero) + sign * (deg * 4096.0 / 360.0).round() as i32).rem_euclid(4096) as u16
        };
        for &from in &tops {
            for &to in &tops {
                let mv = axis.plan(raw_at(from), to).unwrap();
                assert!(!mv.crosses_seam, "{direction:?} {from} to {to}");
            }
        }
    }
}

/// A Dynamic Poise test in the order it runs its stops, on a stand with
/// the reference limits: every stop is reached, no move crosses the gap or
/// turns more than half way round, and the moves come to 855° in all
/// (#4359).
#[test]
fn a_poise_test_turns_the_stand_855_deg_in_all() {
    let limits = Limits::new(ROTATION_LIMITS_DEG[0], ROTATION_LIMITS_DEG[1]).unwrap();
    // Raw count 0, the seam, at +191.25°, in the gap.
    let seam = (ROTATION_SEAM_DEG / DEG_PER_TURN * f64::from(COUNTS_PER_TURN)).round() as i32;
    let zero = (-seam).rem_euclid(i32::from(COUNTS_PER_TURN)) as u16;
    let axis = Axis::new(Role::Rotation, Direction::Forward, zero, limits).unwrap();
    let stops = poise_stops();
    let place = |a: &Angles| limits.place(a.rotation_deg).expect("reached");
    let to: Vec<f64> = stops.iter().map(|(_, a)| place(a)).collect();
    assert_eq!(to, [90.0, -90.0, -45.0, 135.0, 180.0, 0.0, 45.0, -135.0]);
    let mut turned = 0.0;
    for w in to.windows(2) {
        let raw = axis.raw_at(w[0]);
        let mv = axis.plan(raw, w[1]).unwrap();
        assert!(!mv.crosses_seam, "{w:?}");
        let deg = deg_of(f64::from(mv.travel_counts)).abs();
        assert!(
            (deg - (w[1] - w[0]).abs()).abs() < deg_of(2.0),
            "{w:?} {deg}"
        );
        assert!(deg <= DEG_PER_TURN / 2.0 + deg_of(2.0), "{w:?} {deg}");
        turned += (mv.to_deg - w[0]).abs();
    }
    assert_eq!(turned, 855.0);
}
