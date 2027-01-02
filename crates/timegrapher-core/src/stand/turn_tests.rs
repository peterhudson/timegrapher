//! A stand turning the watch through guided tests on a simulated bus:
//! the Positions Test and an 8-stop Dynamic Poise on two stations at
//! once (#3030, "Tests asked for"), the move order into and out of dial
//! up and down (math ruling on #3030), the read-back flag, and nothing
//! moving during a reading, from the gap, or out of reach.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::sphere::up_side;
use crate::stand::controller::tests::OnItsWay;
use crate::stand::feetech::sim::{Fault, SimBus, SimServo};
use crate::stand::feetech::{register, ByteStream, MID_POSITION};
use crate::stand::geometry::tests::posed;
use crate::stand::geometry::{
    Direction, Limits, COUNTS_PER_TURN, ROTATION_LIMITS_DEG, TILT_LIMITS_DEG,
};
use crate::stand::port::{ControllerKey, SharedSim};
use crate::stand::store::StandSettings;
use crate::stop::Stop;

const TILT: u8 = 1;
const ROTATION: u8 = 2;

/// Degrees in one count of the encoder.
const COUNT_DEG: f64 = 360.0 / COUNTS_PER_TURN as f64;

/// A simulated bus that notes, each time one servo turns, which it was
/// and where the other read then.
#[derive(Clone)]
struct Watched {
    bus: SharedSim,
    turned: Arc<Mutex<Vec<(u8, u16)>>>,
}

impl Watched {
    fn new() -> Self {
        Watched {
            bus: SharedSim::new(SimBus::new(vec![
                SimServo::new(TILT, MID_POSITION),
                SimServo::new(ROTATION, MID_POSITION),
            ])),
            turned: Arc::default(),
        }
    }

    /// Each servo turn since last asked: the servo, and the other's count.
    fn turned(&self) -> Vec<(u8, u16)> {
        std::mem::take(&mut *self.turned.lock().unwrap())
    }

    /// Where the tilt read each time the rotation turned.
    fn turns(&self) -> Vec<u16> {
        self.turned()
            .into_iter()
            .filter(|t| t.0 == ROTATION)
            .map(|t| t.1)
            .collect()
    }

    fn packets(&self) -> usize {
        self.bus.bus().sent().len()
    }
}

impl ByteStream for Watched {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let at = |b: &SimBus| [b.position(TILT), b.position(ROTATION)];
        let before = at(&self.bus.bus());
        self.bus.write_all(bytes)?;
        let b = self.bus.bus();
        let after = at(&b);
        for (servo, other) in [(TILT, ROTATION), (ROTATION, TILT)] {
            let i = usize::from(servo == ROTATION);
            if after[i] != before[i] {
                let other = b.position(other).unwrap();
                self.turned.lock().unwrap().push((servo, other));
            }
        }
        Ok(())
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.bus.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.bus.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.bus.set_reply_wait(wait)
    }
}

fn axis(role: Role, direction: Direction, low: f64, high: f64) -> Axis {
    Axis::new(
        role,
        direction,
        MID_POSITION,
        Limits::new(low, high).unwrap(),
    )
    .unwrap()
}

/// A station's stand set up as Set Up leaves it: both seams centred in
/// their gaps. Gives the turner, its bus, and the stand.
fn station(rotation: Axis, tilt: Axis) -> (Turner, Watched, Stand) {
    let w = Watched::new();
    let mut c = Controller::new(Box::new(w.clone()));
    let rotation = c.centre_seam(ROTATION, &rotation).unwrap();
    let tilt = c.centre_seam(TILT, &tilt).unwrap();
    let stand = Stand::new(rotation, tilt).unwrap();
    w.turns();
    (Turner::new(Bench::bare(c), stand, TILT, ROTATION), w, stand)
}

/// Full tilt both ways, rotation −50° to +300°: dial up and dial down
/// both from 3 Down.
fn wide() -> (Turner, Watched, Stand) {
    station(
        axis(Role::Rotation, Direction::Forward, -50.0, 300.0),
        axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
    )
}

/// Tilt one side only and the rotation servo reversed: dial down is
/// reached from 9 Down (math ruling on #3030).
fn one_sided() -> (Turner, Watched, Stand) {
    station(
        axis(Role::Rotation, Direction::Reversed, -10.0, 340.0),
        axis(Role::Tilt, Direction::Forward, -5.0, 95.0),
    )
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

/// The watch as the stand holds it at `a` is in `p`: dial up for DU,
/// down for DD, else facing the user with `p`'s hour at the top.
fn holds(a: Angles, p: Position) -> bool {
    const DIAL: [f64; 3] = [0.0, -1.0, 0.0];
    match (p, p.top_deg()) {
        (Position::CH, _) => near(posed(a, DIAL), [0.0, 0.0, 1.0]),
        (Position::CB, _) => near(posed(a, DIAL), [0.0, 0.0, -1.0]),
        (_, Some(top)) => {
            let hour = [top.to_radians().sin(), 0.0, top.to_radians().cos()];
            near(posed(a, DIAL), DIAL) && near(posed(a, hour), [0.0, 0.0, 1.0])
        }
        (_, None) => false,
    }
}

/// Run `order` as a guided test would: turn, (settle,) read, read back.
/// Each stop holds the watch in its position with both torques off, the
/// rotation only ever turned with the tilt level, the tilt only ever
/// turned at 3 Down or 9 Down, where its axis is level, and no reading flagged.
fn run(t: &mut Turner, w: &Watched, stand: &Stand, order: &[Position]) {
    let deg = |role: Role, raw: u16| match stand.axis(role).reading(raw) {
        Reading::Inside { deg } => deg,
        r => panic!("{role:?} read {r:?}"),
    };
    for &p in order {
        let arrived = t.turn_to(p).unwrap();
        assert_eq!(arrived.position, p);
        assert!(holds(arrived.angles, p), "{p:?} at {arrived:?}");
        for (servo, other) in w.turned() {
            if servo == ROTATION {
                let tilt = deg(Role::Tilt, other);
                assert!(
                    tilt.abs() < COUNT_DEG,
                    "rotated with tilt {tilt} into {p:?}"
                );
            } else {
                let rotation = deg(Role::Rotation, other).rem_euclid(180.0);
                assert!(
                    (rotation - 90.0).abs() < COUNT_DEG,
                    "tilted at rotation {rotation} into {p:?}"
                );
            }
        }
        for id in [TILT, ROTATION] {
            assert_eq!(w.bus.bus().torque_on(id), Some(false), "{p:?} {id}");
        }
        t.begin_reading().unwrap();
        let back = t.end_reading().unwrap();
        assert_eq!(back.position, p);
        assert!(!back.flagged(), "{back:?}");
    }
}

/// #3030 "Tests asked for": a full Positions Test and an 8-stop Dynamic
/// Poise through the stand layer on two stations at once, each on its own
/// bus and thread. The six are core's list in the app's order; the eight
/// are core's upright stops.
#[test]
fn two_stations_run_a_positions_test_and_a_dynamic_poise_at_once() {
    std::thread::scope(|s| {
        for make in [wide, one_sided] {
            s.spawn(move || {
                let (mut t, w, stand) = make();
                run(&mut t, &w, &stand, &Position::ALL);
                run(&mut t, &w, &stand, &Position::UPRIGHT);
                // And back again, from the last stop to dial up.
                run(&mut t, &w, &stand, &Position::ALL);
            });
        }
    });
}

/// Into dial up the stand rotates to 9 Down first, then tilts (#3338); dial
/// up to 9 Down at the same rotation is a tilt alone; and with the tilt on
/// one side, dial down from dial up tilts back to level, rotates to 9 Down,
/// then tilts (math ruling on #3030). A version that tilts before it
/// rotates fails the level check in `run`; this checks the moves made.
#[test]
fn the_stand_rotates_only_with_the_tilt_level() {
    let (mut t, w, stand) = wide();
    run(&mut t, &w, &stand, &[Position::CH]);
    let before = w.bus.bus().position(ROTATION);
    run(&mut t, &w, &stand, &[Position::H3]);
    assert_eq!(w.bus.bus().position(ROTATION), before, "a tilt alone");

    let (mut t, w, stand) = one_sided();
    run(&mut t, &w, &stand, &[Position::CH]);
    let up = t.turn_to(Position::CH).unwrap().angles;
    let down = t.turn_to(Position::CB).unwrap().angles;
    assert!((up.tilt_deg - 90.0).abs() < COUNT_DEG, "{up:?}");
    assert!((up.rotation_deg - 90.0).abs() < COUNT_DEG, "{up:?}");
    assert!((down.tilt_deg - 90.0).abs() < COUNT_DEG, "{down:?}");
    assert!((down.rotation_deg - 270.0).abs() < COUNT_DEG, "{down:?}");
    let tilt_zero = stand.axis(Role::Tilt).zero();
    let turns = w.turns();
    assert!(!turns.is_empty());
    assert!(turns.iter().all(|&raw| raw == tilt_zero), "{turns:?}");
}

/// Turned to where it already is, nothing is driven.
#[test]
fn a_stand_already_there_isnt_driven() {
    let (mut t, w, _) = wide();
    t.turn_to(Position::H9).unwrap();
    let sent = w.packets();
    t.turn_to(Position::H9).unwrap();
    let after = w.bus.bus().sent()[sent..].to_vec();
    assert!(after.iter().all(|p| p[4] != 0x03), "only reads: {after:?}");
}

/// #3030: "if either moved more than 1°, that reading is flagged". 11
/// counts (0.97°) is not flagged, 12 (1.05°) is, on either servo; one
/// moved into the gap is flagged with no figure.
#[test]
fn a_reading_is_flagged_when_a_servo_moved_more_than_a_degree() {
    for (id, role) in [(ROTATION, Role::Rotation), (TILT, Role::Tilt)] {
        for (by, flagged) in [(0u16, false), (11, false), (12, true)] {
            let (mut t, w, _) = wide();
            t.turn_to(Position::H3).unwrap();
            t.begin_reading().unwrap();
            let at = w.bus.bus().position(id).unwrap();
            assert!(w.bus.bus().turn_by_hand(id, at + by));
            let back = t.end_reading().unwrap();
            assert_eq!(back.flagged(), flagged, "{role:?} by {by}: {back:?}");
            let moved = match role {
                Role::Rotation => back.rotation_moved_deg,
                Role::Tilt => back.tilt_moved_deg,
            };
            let want = f64::from(by) * COUNT_DEG;
            assert!((moved.unwrap() - want).abs() < 1e-9, "{moved:?}");
        }
    }
    let (mut t, w, stand) = wide();
    t.turn_to(Position::H6).unwrap();
    t.begin_reading().unwrap();
    let rot = stand.axis(Role::Rotation);
    let into_gap = (0..COUNTS_PER_TURN)
        .find(|&raw| matches!(rot.reading(raw), Reading::Outside { .. }))
        .unwrap();
    assert!(w.bus.bus().turn_by_hand(ROTATION, into_gap));
    let back = t.end_reading().unwrap();
    assert_eq!(back.rotation_moved_deg, None);
    assert!(back.flagged());
}

/// The stand never moves while a reading is open: a turn is refused and
/// nothing is sent. After the reading ends it turns again.
#[test]
fn the_stand_never_moves_during_a_reading() {
    let (mut t, w, _) = wide();
    assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
    assert!(matches!(t.end_reading(), Err(TurnError::NoReading)));
    t.turn_to(Position::CH).unwrap();
    t.begin_reading().unwrap();
    assert!(matches!(t.begin_reading(), Err(TurnError::Reading)));
    let sent = w.packets();
    assert!(matches!(t.turn_to(Position::CB), Err(TurnError::Reading)));
    assert_eq!(w.packets(), sent);
    t.end_reading().unwrap();
    t.turn_to(Position::CB).unwrap();
    // Measured again in the same place (Redo): a new reading starts.
    t.begin_reading().unwrap();
    assert!(!t.end_reading().unwrap().flagged());
}

/// From the gap nothing moves: a servo turned by hand outside its limits
/// stops the turn before anything is written, and the stand says which.
#[test]
fn from_the_gap_nothing_moves() {
    let (mut t, w, stand) = wide();
    let rot = stand.axis(Role::Rotation);
    let gap = (0..COUNTS_PER_TURN)
        .find(|&raw| matches!(rot.reading(raw), Reading::Outside { .. }))
        .unwrap();
    assert!(w.bus.bus().turn_by_hand(ROTATION, gap));
    let sent = w.packets();
    match t.turn_to(Position::H3) {
        Err(TurnError::Stand(StandError::Outside { role, .. })) => {
            assert_eq!(role, Role::Rotation)
        }
        r => panic!("{r:?}"),
    }
    let after = w.bus.bus().sent()[sent..].to_vec();
    assert!(
        after
            .iter()
            .all(|p| p[4] != 0x03 || (p[5] == register::TORQUE_ENABLE && p[6] == 0)),
        "only reads and torque off: {after:?}"
    );
    assert_eq!(w.bus.bus().position(ROTATION), Some(gap));
    // Nor can a reading start where no turn arrived.
    assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
}

/// Limits that miss a position move nothing toward it, and name the servo
/// and the angle.
#[test]
fn a_position_out_of_reach_moves_nothing() {
    let (mut t, w, _) = station(
        axis(Role::Rotation, Direction::Forward, -50.0, 300.0),
        axis(Role::Tilt, Direction::Forward, -40.0, 40.0),
    );
    t.turn_to(Position::H3).unwrap();
    let both = || {
        let b = w.bus.bus();
        (b.position(TILT), b.position(ROTATION))
    };
    let at = both();
    match t.turn_to(Position::CH) {
        Err(TurnError::Stand(StandError::Unreached(u))) => {
            assert_eq!((u.position, u.role), (Position::CH, Role::Tilt));
            assert_eq!(u.need_deg, -90.0);
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(both(), at);
}

/// A refusal names the position as the user names positions (stand
/// vocabulary, section 4): 12 Down to an Hour Down user, never Witschi's 6H.
#[test]
fn a_refusal_names_the_position_in_the_users_names() {
    let (mut t, _, _) = station(
        axis(Role::Rotation, Direction::Forward, -50.0, 100.0),
        axis(Role::Tilt, Direction::Forward, -40.0, 40.0),
    );
    t.names = PositionNames::HourDown;
    let e = t.turn(Position::H6).unwrap_err();
    assert_eq!(
        e,
        "the stand's rotation servo can't reach 12 Down: 180° is outside its limits"
    );
    t.names = PositionNames::Crown;
    let e = t.turn(Position::H6).unwrap_err();
    assert!(e.contains("can't reach CL:"), "{e}");
}

/// Stop, quit or an error: torque off on both servos where the stand is,
/// and an open reading is dropped.
#[test]
fn release_switches_both_torques_off_where_the_stand_is() {
    let (mut t, w, _) = wide();
    t.turn_to(Position::CH).unwrap();
    t.begin_reading().unwrap();
    let at = w.bus.bus().position(ROTATION);
    t.release().unwrap();
    for id in [TILT, ROTATION] {
        assert_eq!(w.bus.bus().torque_on(id), Some(false));
    }
    assert_eq!(w.bus.bus().position(ROTATION), at);
    assert!(matches!(t.end_reading(), Err(TurnError::NoReading)));
}

/// A servo settles a count or two after its torque goes off (Vernon 232,
/// Norm 164 on #3034). Settled 2 counts (0.18°) at dial up, measuring
/// again there drives nothing, and 9 Down from there is a tilt alone, not
/// a 0.18° rotation as well (Vernon 236 on #3038; dial up is laid from
/// 9 Down since #3338).
#[test]
fn a_servo_settled_a_count_or_two_is_already_there() {
    let (mut t, w, _) = wide();
    t.turn_to(Position::CH).unwrap();
    for id in [TILT, ROTATION] {
        let at = w.bus.bus().position(id).unwrap();
        assert!(w.bus.bus().turn_by_hand(id, at + 2));
    }
    w.turned();
    let sent = w.packets();
    t.turn_to(Position::CH).unwrap();
    let after = w.bus.bus().sent()[sent..].to_vec();
    assert!(after.iter().all(|p| p[4] != 0x03), "only reads: {after:?}");
    let rotation = w.bus.bus().position(ROTATION);
    t.turn_to(Position::H3).unwrap();
    assert_eq!(w.bus.bus().position(ROTATION), rotation, "a tilt alone");
    let turned = w.turned();
    assert!(
        !turned.is_empty() && turned.iter().all(|t| t.0 == TILT),
        "{turned:?}"
    );
}

/// A turn that fails leaves the stand at no position: no reading starts
/// labelled with the last position while the watch is somewhere else
/// (Vernon 236 on #3038).
#[test]
fn a_failed_turn_leaves_no_position_to_read() {
    let (mut t, w, stand) = wide();
    t.turn_to(Position::H3).unwrap();
    let rot = stand.axis(Role::Rotation);
    let gap = (0..COUNTS_PER_TURN)
        .find(|&raw| matches!(rot.reading(raw), Reading::Outside { .. }))
        .unwrap();
    assert!(w.bus.bus().turn_by_hand(ROTATION, gap));
    assert!(t.turn_to(Position::H6).is_err());
    assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
}

/// The edge of "already there": 11 counts (0.97°) off is there and not
/// driven; 12 counts (1.05°), past `READBACK_DEG`, is driven back
/// (Vernon 236 on #3038).
#[test]
fn already_there_ends_at_a_degree() {
    for (by, driven) in [(11u16, false), (12, true)] {
        let (mut t, w, _) = wide();
        t.turn_to(Position::H3).unwrap();
        let goal = w.bus.bus().position(ROTATION).unwrap();
        assert!(w.bus.bus().turn_by_hand(ROTATION, goal + by));
        w.turned();
        t.turn_to(Position::H3).unwrap();
        let turned = w.turned();
        assert_eq!(!turned.is_empty(), driven, "{by}: {turned:?}");
        let end = w.bus.bus().position(ROTATION).unwrap();
        assert_eq!(end, if driven { goal } else { goal + by }, "{by}");
    }
}

/// A stream that sets `stop` as soon as the rotation servo has turned:
/// a test's Stop pressed while the stand turns the watch.
struct StopOnTurn {
    inner: Watched,
    stop: Arc<AtomicBool>,
}

impl ByteStream for StopOnTurn {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.inner.write_all(bytes)?;
        if self.inner.turned().iter().any(|t| t.0 == ROTATION) {
            self.stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.inner.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}

/// Stop while the stand turns the watch (#3030, "What never happens"):
/// the move stops where it is with both torques off, the tilt never goes
/// on to dial up, and no reading can start, as no position was reached.
#[test]
fn stop_part_way_leaves_the_stand_where_it_is_torque_off() {
    let w = Watched::new();
    let stop = Arc::new(AtomicBool::new(false));
    let mut c = Controller::new(Box::new(StopOnTurn {
        inner: w.clone(),
        stop: Arc::clone(&stop),
    }));
    let rotation = axis(Role::Rotation, Direction::Forward, -50.0, 300.0);
    let tilt = axis(Role::Tilt, Direction::Forward, -95.0, 95.0);
    let rotation = c.centre_seam(ROTATION, &rotation).unwrap();
    let tilt = c.centre_seam(TILT, &tilt).unwrap();
    let stand = Stand::new(rotation, tilt).unwrap();
    // Centring turned nothing the stop watches for: it starts clear.
    stop.store(false, Ordering::Relaxed);
    c.stop_on(Some(Arc::clone(&stop)));
    let mut t = Turner::new(Bench::bare(c), stand, TILT, ROTATION);
    let tilt_at = w.bus.bus().position(TILT);
    let e = t.turn_to(Position::CH).unwrap_err();
    assert!(
        matches!(
            e,
            TurnError::Control(ControlError::Stopped { id: ROTATION })
        ),
        "{e:?}"
    );
    for id in [TILT, ROTATION] {
        assert_eq!(w.bus.bus().torque_on(id), Some(false));
    }
    assert_eq!(w.bus.bus().position(TILT), tilt_at);
    assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
    // Still set: the next turn is refused before any servo moves.
    let at = [TILT, ROTATION].map(|id| w.bus.bus().position(id));
    assert!(t.turn(Position::CH).is_err());
    assert_eq!([TILT, ROTATION].map(|id| w.bus.bus().position(id)), at);
}

/// The notes a flagged reading gets, worded by core: how far the stand
/// moved, that it left its limits, or that it couldn't be read back; a
/// reading both servos held gets none.
#[test]
fn a_flagged_reading_gets_a_note_and_a_held_one_none() {
    let held = ReadBack {
        position: Position::CH.into(),
        tilt_moved_deg: Some(0.4),
        rotation_moved_deg: Some(1.0),
        off_plan_deg: Some(0.4),
    };
    assert_eq!(held.fault(), None);
    let moved = ReadBack {
        rotation_moved_deg: Some(1.4),
        ..held.clone()
    };
    assert_eq!(
        moved.fault().map(|f| f.words("DU")).as_deref(),
        Some("DU: the stand moved 1.4° while this position was measured, more than the 1° a reading allows.")
    );
    // Moved just as far as is allowed: only where it ended is wrong.
    let off = ReadBack {
        off_plan_deg: Some(2.5),
        ..held.clone()
    };
    assert_eq!(
        off.fault(),
        Some(crate::stand::note::Fault::OffPosition {
            deg: 2.5,
            allowed_deg: 2.0
        })
    );
    let left = ReadBack {
        tilt_moved_deg: None,
        ..held
    };
    assert_eq!(
        left.fault().map(|f| f.words("DU")).as_deref(),
        Some("DU: the stand left its limits while this position was measured.")
    );
    // No reading started: it can't be read back, so it is flagged.
    let (mut t, _, _) = wide();
    let note = t.reading_ends().unwrap().words("DU");
    assert!(
        note.starts_with("DU: the stand couldn't be read back"),
        "{note}"
    );
}

/// Through the public calls: turned, a reading both servos held has no
/// note; turned by hand during the next, that one is noted.
#[test]
fn reading_ends_notes_only_a_reading_the_stand_moved_during() {
    let (mut t, w, _) = wide();
    t.turn(Position::CH).unwrap();
    t.reading_starts().unwrap();
    assert_eq!(t.reading_ends(), None);
    t.reading_starts().unwrap();
    let at = w.bus.bus().position(ROTATION).unwrap();
    // 2° by hand: 23 counts.
    w.bus.bus().turn_by_hand(ROTATION, at + 23);
    let note = t.reading_ends().unwrap().words("CH");
    assert!(note.contains("moved 2.0°"), "{note}");
}

/// Knocked past the end of its range and across the gap, the rotation
/// reads near its other limit: the note gives the way round it went, not
/// the rest of the turn (#3855), and the reading is flagged all the same.
#[test]
fn a_knock_across_the_gap_is_noted_by_the_shorter_way_round() {
    let (mut t, w, _) = wide();
    // 270°, its limit 300°.
    t.turn(Position::H3).unwrap();
    t.reading_starts().unwrap();
    let at = w.bus.bus().position(ROTATION).unwrap();
    // 48° by hand: 546 counts, to 318°, which reads −42°.
    w.bus
        .bus()
        .turn_by_hand(ROTATION, (at + 546) % COUNTS_PER_TURN);
    let note = t.reading_ends().unwrap().words("CU");
    assert!(note.contains("moved 48.0°"), "{note}");
}

/// A stand is turned for a test only once Set Up has kept both servos'
/// zeros and limits: one not kept, or kept part way, is refused.
#[test]
fn only_a_stand_set_up_can_turn_the_watch() {
    use crate::stand::port::ControllerKey;
    use crate::stand::store::StandSettings;
    let key = ControllerKey::Sim(1);
    let mut store = StandStore::default();
    let id = StandId::new(key.clone(), TILT, ROTATION);
    assert_eq!(set_up(&store, &id).err(), Some(NOT_SET_UP));
    let mut kept = StandSettings::new(key, ROTATION, TILT);
    kept.rotation.direction = Some(Direction::Forward);
    kept.rotation.zero = Some(MID_POSITION);
    kept.tilt.direction = Some(Direction::Forward);
    kept.tilt.zero = Some(MID_POSITION);
    store.set(kept.clone());
    assert_eq!(set_up(&store, &id).err(), Some(NOT_SET_UP));
    kept.rotation.limits_deg = Some([-50.0, 300.0]);
    kept.tilt.limits_deg = Some([-95.0, 95.0]);
    store.set(kept.clone());
    // The seam still inside the limits, as a Match stopped part way leaves
    // it: a turn to 180° would be refused (#3571).
    assert_eq!(set_up(&store, &id).err(), Some(NOT_SET_UP));
    kept.rotation.zero = Some(626);
    store.set(kept);
    let (_, tilt, rotation) = set_up(&store, &id).unwrap();
    assert_eq!((tilt, rotation), (TILT, ROTATION));
}

/// Why a stand can't turn the watch, as Start Plan is greyed by it
/// (#3107): not kept or kept part way, it isn't set up; matched, it can;
/// settings that can't be read are left to the test's own refusal.
#[test]
fn a_stand_says_why_it_cant_turn_the_watch() {
    let key = ControllerKey::Sim(1);
    let id = StandId::new(key.clone(), TILT, ROTATION);
    let mut store = StandStore::default();
    assert!(unready_in(&store, false, &id));
    // Unreadable, an empty store as `load_store` gives (Vernon 281).
    assert!(!unready_in(&store, true, &id));
    let mut kept = StandSettings::new(key, ROTATION, TILT);
    for servo in [&mut kept.rotation, &mut kept.tilt] {
        servo.direction = Some(Direction::Forward);
        servo.zero = Some(MID_POSITION);
    }
    store.set(kept.clone());
    assert!(unready_in(&store, false, &id));
    kept.rotation.limits_deg = Some([-90.0, 90.0]);
    kept.tilt.limits_deg = Some([-95.0, 95.0]);
    store.set(kept.clone());
    assert!(!unready_in(&store, false, &id));
    assert!(!unready_in(&store, true, &id));
}

/// Every move since last asked turned the rotation only with the tilt
/// level.
fn rotated_level(w: &Watched, stand: &Stand) -> bool {
    w.turned().into_iter().all(|(servo, other)| {
        servo != ROTATION
            || matches!(stand.axis(Role::Tilt).reading(other),
                Reading::Inside { deg } if deg.abs() < COUNT_DEG)
    })
}

/// Typed angles turn the stand to them as typed (give or take whole
/// turns), in the one move order: a lying pose tilts after the rotation,
/// never before it.
#[test]
fn typed_angles_turn_the_stand_as_typed() {
    let (mut t, w, stand) = wide();
    let wrist = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    let arrived = t.turn_to_stop(&wrist).unwrap();
    assert_eq!(arrived.position, wrist);
    assert!(
        (arrived.angles.tilt_deg - 30.0).abs() < COUNT_DEG,
        "{arrived:?}"
    );
    assert!(
        (arrived.angles.rotation_deg - 90.0).abs() < COUNT_DEG,
        "{arrived:?}"
    );
    assert!(rotated_level(&w, &stand));
    // A whole turn more is the same pose; a typed stop is never a named
    // one, wherever it lands.
    let again = Stop::typed("Round Again", 0.0, 450.0).unwrap();
    let arrived = t.turn_to_stop(&again).unwrap();
    assert!(
        (arrived.angles.rotation_deg - 90.0).abs() < COUNT_DEG,
        "{arrived:?}"
    );
    assert!(arrived.angles.tilt_deg.abs() < COUNT_DEG, "{arrived:?}");
    assert!(rotated_level(&w, &stand));
    assert_ne!(arrived.position, Position::H9);
    t.begin_reading().unwrap();
    assert_eq!(t.end_reading().unwrap().position, again);
}

/// A stand with the reference limits reaches every position of the
/// whole-sphere test's lists (#3064), in both rounds' order, rotating
/// only with the tilt level, and holds the watch there with the side up
/// that [`up_side`] gives.
#[test]
fn the_reference_stand_reaches_every_position_of_the_sphere_test() {
    let [low, high] = ROTATION_LIMITS_DEG;
    let [away, toward] = TILT_LIMITS_DEG;
    for list in crate::sphere::tests::LISTS {
        let (mut t, w, stand) = station(
            axis(Role::Rotation, Direction::Forward, low, high),
            axis(Role::Tilt, Direction::Forward, away, toward),
        );
        let stops = list.stops();
        let second = list.second_round().iter().map(|&i| &stops[i]);
        for stop in stops.iter().chain(second) {
            let at = t.turn_to_stop(stop).unwrap().angles;
            assert!(rotated_level(&w, &stand), "{stop:?}");
            let [to_3, to_12, out] = up_side(at);
            assert!(
                near(posed(at, [to_3, -out, to_12]), [0.0, 0.0, 1.0]),
                "{stop:?}"
            );
            if let Stop::Typed {
                tilt_deg,
                rotation_deg,
                ..
            } = stop
            {
                // As typed, not a whole turn away. A servo within
                // READBACK_DEG of its goal counts as there and isn't driven.
                let close = READBACK_DEG + COUNT_DEG;
                assert!((at.tilt_deg - tilt_deg).abs() < close, "{stop:?}");
                assert!((at.rotation_deg - rotation_deg).abs() < close, "{stop:?}");
            }
        }
    }
}

/// Typed angles the limits miss move nothing, and the refusal names the
/// servo, the angle it needs and the limit nearer it.
#[test]
fn typed_angles_the_limits_miss_move_nothing_and_name_the_limit() {
    let (mut t, w, _) = wide();
    t.turn_to(Position::H3).unwrap();
    let at = || [TILT, ROTATION].map(|id| w.bus.bus().position(id));
    let before = at();
    for (tilt, rotation, words) in [
        (
            0.0,
            305.0,
            "the stand's rotation servo can't reach Wrist Out: it needs +305°, and its limits \
             stop at +300°",
        ),
        // A whole turn more needs the same angle, given on the limit's
        // side.
        (
            0.0,
            665.0,
            "the stand's rotation servo can't reach Wrist Out: it needs +305°, and its limits \
             stop at +300°",
        ),
        (
            -100.0,
            90.0,
            "the stand's tilt servo can't reach Wrist Out: it needs −100°, and its limits stop at \
             −95°",
        ),
    ] {
        let stop = Stop::typed("Wrist Out", tilt, rotation).unwrap();
        let e = t.turn_to_stop(&stop).unwrap_err();
        assert!(matches!(e, TurnError::Beyond { .. }), "{e:?}");
        assert_eq!(e.to_string(), words);
        assert_eq!(at(), before, "nothing moved");
        // The stand is at no stop now: no reading starts.
        assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
    }
}

/// From the gap, typed angles move nothing either: the stand says which
/// servo is outside.
#[test]
fn typed_angles_from_the_gap_move_nothing() {
    let (mut t, w, stand) = wide();
    let rot = stand.axis(Role::Rotation);
    let gap = (0..COUNTS_PER_TURN)
        .find(|&raw| matches!(rot.reading(raw), Reading::Outside { .. }))
        .unwrap();
    assert!(w.bus.bus().turn_by_hand(ROTATION, gap));
    let stop = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    match t.turn_to_stop(&stop) {
        Err(TurnError::Stand(StandError::Outside { role, .. })) => {
            assert_eq!(role, Role::Rotation)
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(w.bus.bus().position(ROTATION), Some(gap));
}

/// From the gap, a named position the limits miss is refused as the
/// servo being outside, not as out of reach: the fix is to turn the
/// servo back, not to change the limits (Vernon 256 on #3079).
#[test]
fn from_the_gap_a_position_out_of_reach_says_the_servo_is_outside() {
    let (mut t, w, stand) = station(
        axis(Role::Rotation, Direction::Forward, -10.0, 170.0),
        axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
    );
    assert!(stand.angles(Position::H3).is_err(), "the limits miss 3H");
    let rot = stand.axis(Role::Rotation);
    let gap = (0..COUNTS_PER_TURN)
        .find(|&raw| matches!(rot.reading(raw), Reading::Outside { .. }))
        .unwrap();
    assert!(w.bus.bus().turn_by_hand(ROTATION, gap));
    match t.turn_to(Position::H3) {
        Err(TurnError::Stand(StandError::Outside { role, .. })) => {
            assert_eq!(role, Role::Rotation)
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(w.bus.bus().position(ROTATION), Some(gap));
}

/// A test's turns go at the turn speed on both servos (#3061), not the
/// servo's top speed: 30°/s is 7 steps of 50 counts/s in the simulated
/// servo's unit.
#[test]
fn a_tests_turns_go_at_the_turn_speed() {
    let (mut t, w, _) = wide();
    t.turn_to(Position::CH).unwrap();
    for id in [TILT, ROTATION] {
        assert_eq!(w.bus.bus().last_speed(id), Some(7), "{id}");
    }
}

/// Through the public call the app's stand thread makes (#3062, A1a):
/// typed angles turn the stand as typed, and typed angles the limits
/// miss move nothing, refused in the words that name the limit.
#[test]
fn the_public_turn_takes_any_stop() {
    let (mut t, w, _) = wide();
    t.turn(Stop::typed("Wrist Out", 30.0, 90.0).unwrap())
        .unwrap();
    let at = || [TILT, ROTATION].map(|id| w.bus.bus().position(id));
    t.reading_starts().unwrap();
    assert_eq!(t.reading_ends(), None);
    let before = at();
    let refused = t
        .turn(Stop::typed("Wrist Out", 0.0, 305.0).unwrap())
        .unwrap_err();
    assert_eq!(
        refused,
        "the stand's rotation servo can't reach Wrist Out: it needs +305°, and its limits stop \
         at +300°"
    );
    assert_eq!(at(), before, "nothing moved");
    // A named position still goes as it did.
    t.turn(Position::CH).unwrap();
}

/// The check of typed angles against the limits refuses exactly the angles
/// a turn refuses, in the same words, and passes those a turn reaches,
/// whole turns apart included (#3062, step A1c).
#[test]
fn typed_angles_are_refused_as_a_turn_refuses_them() {
    let (mut t, _, stand) = wide();
    for (tilt, rotation) in [
        (0.0, 305.0),
        (0.0, 665.0),
        (-100.0, 90.0),
        (100.0, 400.0),
        (30.0, 90.0),
        (0.0, 300.0),
        (-95.0, -50.0),
        (0.0, 420.0),
    ] {
        let stop = Stop::typed("Wrist Out", tilt, rotation).unwrap();
        let entered = reach(&stand, &stop).map_err(|e| e.to_string());
        let turned = t.turn_to_stop(&stop).map(|_| ()).map_err(|e| e.to_string());
        assert_eq!(entered, turned, "tilt {tilt}, rotation {rotation}");
    }
    let stop = Stop::typed("Wrist Out", -100.0, 305.0).unwrap();
    assert_eq!(
        reach(&stand, &stop).unwrap_err().to_string(),
        "the stand's rotation servo can't reach Wrist Out: it needs +305°, and its limits stop \
         at +300°"
    );
    // A named position is the turn's to check.
    assert!(reach(&stand, &Position::CB.into()).is_ok());
}

#[test]
fn a_stuck_tilt_blocks_rotation_and_the_next_reading() {
    let (mut t, w, stand) = wide();
    t.turn(Position::CH).unwrap();
    w.turned();
    w.bus.bus().set_stuck(TILT, true);

    let target = stand.angles(Position::H6).unwrap();
    let result = t.turn(Position::H6);
    let tilt_during_rotation: Vec<_> = w
        .turns()
        .into_iter()
        .map(|raw| stand.axis(Role::Tilt).reading(raw))
        .collect();
    let actual = (t.angle(Role::Rotation), t.angle(Role::Tilt));
    let reading = t.begin_reading().and_then(|_| t.end_reading());
    println!("target {target:?}, actual (rotation, tilt) {actual:?}, result {result:?}");
    println!("tilt during rotation {tilt_during_rotation:?}, reading {reading:?}");
    if let Ok(back) = &reading {
        println!("flagged {}", back.flagged());
    }

    assert!(tilt_during_rotation.is_empty());
    assert!(result.is_err());
    assert!(reading.is_err());
    for id in [TILT, ROTATION] {
        assert_eq!(w.bus.bus().torque_on(id), Some(false));
    }
}

/// Norm 200 on #3182: a tilt servo that sags 10 counts (0.88°) once limp,
/// as one under a watch head does (#3059), has arrived: a whole Positions
/// Test turns and reads unflagged.
#[test]
fn a_ten_count_limp_sag_arrives() {
    let (mut t, w, _) = wide();
    w.bus.bus().set_sag(TILT, 10, 0);
    for &p in &Position::ALL {
        t.turn_to(p).unwrap();
        t.begin_reading().unwrap();
        let back = t.end_reading().unwrap();
        assert!(!back.flagged(), "{p:?}: {back:?}");
    }
}

/// Norm 200 on #3182, check 2: a sag of 25 counts (2.2°) once limp is
/// past `REST_DEG`: the turn fails on the tilt with both torques off,
/// the rotation never turns, and no reading starts.
#[test]
fn a_twenty_five_count_sag_fails_the_rest_check() {
    let (mut t, w, _) = wide();
    t.turn_to(Position::CH).unwrap();
    w.turned();
    w.bus.bus().set_sag(TILT, 25, 0);
    let e = t.turn_to(Position::H6).unwrap_err();
    assert!(
        matches!(
            e,
            TurnError::Missed(Miss {
                role: Role::Tilt,
                check: Check::Rest,
                ..
            })
        ),
        "{e:?}"
    );
    assert!(w.turns().is_empty(), "the rotation turned");
    for id in [TILT, ROTATION] {
        assert_eq!(w.bus.bus().torque_on(id), Some(false));
    }
    assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
    let words = e.to_string();
    assert!(
        words.starts_with("the stand's tilt servo came to rest at ")
            && words.contains("more than 2° from 0° where it was sent"),
        "{words}"
    );
}

/// Norm 200 on #3182, check 1: a servo that stops 17 counts (1.5°) short
/// of its goal with its moving flag clear hasn't arrived, though limp it
/// rests inside `REST_DEG`: checked under torque, before the torque goes
/// off. The turn fails, naming where it stopped and where it was sent.
#[test]
fn a_stall_a_degree_and_a_half_short_fails_the_arrival_check() {
    let (mut t, w, stand) = wide();
    t.turn_to(Position::CH).unwrap();
    w.turned();
    w.bus.bus().set_short(TILT, 17);
    let e = t.turn_to(Position::H6).unwrap_err();
    let TurnError::Missed(Miss {
        role,
        at_deg,
        goal_deg,
        check,
    }) = e
    else {
        panic!("{e:?}");
    };
    assert_eq!((role, check), (Role::Tilt, Check::Held));
    assert_eq!(goal_deg, 0.0);
    // Coming up from dial up's −90° tilt (#3338), it stops below 0°.
    let at = at_deg.unwrap();
    assert!((at + 17.0 * COUNT_DEG).abs() < 1e-9, "{at}");
    assert!(w.turns().is_empty(), "the rotation turned");
    for id in [TILT, ROTATION] {
        assert_eq!(w.bus.bus().torque_on(id), Some(false));
    }
    // It is followed where it stopped: the angle shown is the real one.
    let raw = w.bus.bus().position(TILT).unwrap();
    assert_eq!(
        stand.axis(Role::Tilt).reading(raw),
        Reading::Inside { deg: at }
    );
    assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
}

/// A stream that, once `armed` and the tilt's torque has then gone off,
/// moves the tilt `by` counts before its third position read after: the leg has
/// passed its rest check (two reads that agree), and the tilt is then
/// pushed off level before the rotation leg reads it.
struct NudgeTilt {
    inner: Watched,
    by: u16,
    armed: Arc<AtomicBool>,
    reads: Option<u32>,
}

impl ByteStream for NudgeTilt {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let (id, instr, address) = (bytes[2], bytes[4], bytes.get(5).copied());
        let off =
            instr == 0x03 && address == Some(register::TORQUE_ENABLE) && bytes.get(6) == Some(&0);
        if id == TILT && off && self.reads.is_none() && self.armed.load(Ordering::Relaxed) {
            self.reads = Some(0);
        }
        if id == TILT && instr == 0x02 && address == Some(register::PRESENT_POSITION) {
            if let Some(n) = self.reads.as_mut() {
                *n += 1;
                if *n == 3 {
                    let mut b = self.inner.bus.bus();
                    let at = b.position(TILT).unwrap();
                    assert!(b.turn_by_hand(TILT, (at + self.by) % COUNTS_PER_TURN));
                }
            }
        }
        self.inner.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.inner.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}

/// Norm 200 on #3182, check 3: the tilt levelled and rested, then pushed
/// 29 counts (2.5°) off level before the rotation leg: the rotation
/// doesn't turn, both torques are off, and the refusal says why. Pushed
/// half a turn, into its gap, it reads no angle and is refused the same
/// way (Vernon 307 on #3185). Pushed 22 counts (1.9°), inside
/// `REST_DEG`, the rotation turns.
#[test]
fn a_tilt_off_level_refuses_the_rotation_leg() {
    for (by, refused) in [(29u16, true), (22, false), (COUNTS_PER_TURN / 2, true)] {
        let (_, w, stand) = wide();
        let armed = Arc::new(AtomicBool::new(false));
        let nudge = NudgeTilt {
            inner: w.clone(),
            by,
            armed: armed.clone(),
            reads: None,
        };
        let mut c = Controller::new(Box::new(nudge));
        let ids = Ids {
            tilt: TILT,
            rotation: ROTATION,
        };
        let up = stand.angles(Position::CH).unwrap();
        ordered_move(&mut c, &stand, ids, up)
            .map_err(|e| format!("{e:?}"))
            .unwrap();
        w.turned();
        armed.store(true, Ordering::Relaxed);
        let to = stand.angles(Position::H6).unwrap();
        let rotation = w.bus.bus().position(ROTATION);
        let moved = ordered_move(&mut c, &stand, ids, to);
        if refused {
            let Err(Refused::Missed(miss)) = moved else {
                panic!("{moved:?}");
            };
            assert_eq!(
                (miss.role, miss.check, miss.goal_deg),
                (Role::Tilt, Check::Level, 0.0)
            );
            // Half a turn off puts the tilt in its gap: no angle, refused.
            match miss.at_deg {
                Some(at) => assert!(by < 100 && at.abs() > REST_DEG, "{by}: {at}"),
                None => assert_eq!(by, COUNTS_PER_TURN / 2),
            }
            assert_eq!(w.bus.bus().position(ROTATION), rotation, "rotated");
            assert_eq!(w.bus.bus().torque_on(TILT), Some(false));
            let words = miss.to_string();
            assert!(
                words.contains("more than 2° from level, so the rotation didn't turn"),
                "{words}"
            );
            if miss.at_deg.is_none() {
                assert!(
                    words.contains("tilt servo is outside its limits"),
                    "{words}"
                );
            }
        } else {
            moved.map_err(|e| format!("{e:?}")).unwrap();
            assert_ne!(w.bus.bus().position(ROTATION), rotation, "{by}");
        }
    }
}

/// Raw count `at` turned `by` counts on, round the encoder.
fn slipped(at: u16, by: i32) -> u16 {
    (i32::from(at) + by).rem_euclid(4096) as u16
}

/// A stream that turns the limp rotation servo `by` counts once the
/// tilt is sent to dial down: it slips while the tilt moves.
struct SlipRotation {
    inner: Watched,
    down: u16,
    by: i32,
}

impl ByteStream for SlipRotation {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.inner.write_all(bytes)?;
        let mut b = self.inner.bus.bus();
        if self.by != 0 && b.position(TILT) == Some(self.down) {
            let at = b.position(ROTATION).unwrap();
            assert!(b.turn_by_hand(ROTATION, slipped(at, self.by)));
            self.by = 0;
        }
        Ok(())
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.inner.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}

/// The rotation arrives, then slips while the tilt goes on to dial down
/// (#3415): 28° back, 2.5° either way or into its gap, the turn fails,
/// naming the rotation, so nothing is measured as dial down there. A slip
/// of 22 counts (1.9°), inside `REST_DEG`, arrives.
#[test]
fn a_rotation_that_slips_while_the_tilt_moves_fails_the_turn() {
    // How far off it then reads; none in its gap.
    let missed = [
        (-319, Some(-28.0)),
        (-29, Some(-2.5)),
        (29, Some(2.5)),
        (-1650, None),
    ];
    let arrives = [(-22, None), (22, None)];
    for (by, off_deg, refused) in (missed.map(|(by, d)| (by, d, true)).into_iter())
        .chain(arrives.map(|(by, d)| (by, d, false)))
    {
        let (_, w, stand) = wide();
        let to = stand.angles(Position::CB).unwrap();
        let mv = |r: Role, d: f64| {
            let raw = w
                .bus
                .bus()
                .position(if r == Role::Tilt { TILT } else { ROTATION });
            stand.axis(r).plan(raw.unwrap(), d).unwrap().goal
        };
        let sent = mv(Role::Rotation, to.rotation_deg);
        let c = Controller::new(Box::new(SlipRotation {
            inner: w.clone(),
            down: mv(Role::Tilt, to.tilt_deg),
            by,
        }));
        let mut t = Turner::new(Bench::bare(c), stand, TILT, ROTATION);
        let turned = t.turn_to(Position::CB);
        let raw = w.bus.bus().position(ROTATION).unwrap();
        assert_eq!(raw, slipped(sent, by), "it slipped");
        if !refused {
            turned.unwrap();
            continue;
        }
        let Err(TurnError::Missed(miss)) = turned else {
            panic!("{turned:?}");
        };
        assert_eq!((miss.role, miss.check), (Role::Rotation, Check::Rest));
        match (miss.at_deg, off_deg) {
            (Some(at), Some(off)) => assert!((at - to.rotation_deg - off).abs() < 0.1, "{by}"),
            (at, off) => assert_eq!(at, off, "{by}"),
        }
        for id in [TILT, ROTATION] {
            assert_eq!(w.bus.bus().torque_on(id), Some(false));
        }
        assert!(matches!(t.begin_reading(), Err(TurnError::NoReading)));
    }
}

/// Resting 1.5° past its limit, a servo reads no angle though it is
/// within `REST_DEG` of where it was sent (Vernon 410 on #3418): the turn
/// fails without saying how far off it is, and says to jog it back.
#[test]
fn a_servo_resting_past_its_limit_is_said_to_be_outside_it() {
    let (mut t, w, _) = wide();
    w.bus.bus().set_sag(TILT, 17, 0);
    let top = Stop::typed("Top", 95.0, 0.0).unwrap();
    let e = t.turn_to_stop(&top).unwrap_err();
    assert_eq!(
        e.to_string(),
        "the stand's tilt servo is outside its limits, not at +95° where it was sent, so the \
         stand stopped with its torque off. Jog it back between its limits"
    );
    assert_eq!(w.bus.bus().torque_on(TILT), Some(false));
    let words = |check| {
        Miss {
            role: Role::Tilt,
            at_deg: None,
            goal_deg: 95.0,
            check,
        }
        .to_string()
    };
    assert_eq!(words(Check::Held), e.to_string());
    assert_eq!(
        words(Check::Level),
        "the stand's tilt servo is outside its limits, more than 2° from level, so the rotation \
         didn't turn and the stand stopped with its torque off. Jog it back between its limits"
    );
    assert_eq!(
        words(Check::Reading),
        "the stand's tilt servo is outside its limits, not at +95° where this position holds \
         it, so no reading starts. Jog it back between its limits"
    );
}

/// Norm 200 on #3182, check 4: a reading starts only with both servos
/// within `REST_DEG` of the stop's planned angles. Moved 29 counts (2.5°)
/// after the turn, no reading starts and the refusal names the servo.
#[test]
fn no_reading_starts_off_the_planned_position() {
    for (id, role) in [(TILT, Role::Tilt), (ROTATION, Role::Rotation)] {
        let (mut t, w, _) = wide();
        t.turn_to(Position::H3).unwrap();
        let at = w.bus.bus().position(id).unwrap();
        assert!(w.bus.bus().turn_by_hand(id, at + 29));
        let e = t.begin_reading().unwrap_err();
        assert!(
            matches!(e, TurnError::Missed(Miss { role: r, check: Check::Reading, .. }) if r == role),
            "{e:?}"
        );
        assert!(t
            .reading_starts()
            .unwrap_err()
            .contains("so no reading starts"));
        // 22 counts (1.9°) off is inside: the reading starts.
        assert!(w.bus.bus().turn_by_hand(id, at + 22));
        t.begin_reading().unwrap();
    }
}

/// Norm 200 on #3182, check 4: a reading that starts 20 counts (1.76°)
/// from the planned angle and drifts 9 more (0.79°, under `READBACK_DEG`)
/// ends 2.55° from it: flagged by the check against the plan alone, with
/// its own note.
#[test]
fn a_reading_that_ends_off_the_planned_position_is_flagged() {
    for id in [TILT, ROTATION] {
        let (mut t, w, _) = wide();
        t.turn_to(Position::H3).unwrap();
        let at = w.bus.bus().position(id).unwrap();
        assert!(w.bus.bus().turn_by_hand(id, at + 20));
        t.begin_reading().unwrap();
        assert!(w.bus.bus().turn_by_hand(id, at + 29));
        let back = t.end_reading().unwrap();
        assert!(back.flagged(), "{back:?}");
        let off = back.off_plan_deg.unwrap();
        assert!((off - 29.0 * COUNT_DEG).abs() < 1e-9, "{off}");
        let moved = back
            .tilt_moved_deg
            .unwrap()
            .max(back.rotation_moved_deg.unwrap());
        assert!(moved <= READBACK_DEG, "{moved}");
        assert_eq!(
            back.fault().map(|f| f.words("3U")).as_deref(),
            Some("3U: the stand was 2.5° from this position as it was measured, more than the 2° a reading allows.")
        );
    }
}

/// [`wide`], opened as the app opens a stand: as stand `sim`, which
/// turns only once confirmed. Each test takes its own `sim`, so tests
/// running at once never share a confirmation.
fn opened(sim: usize) -> (Turner, Watched, StandId) {
    let (mut t, w, _) = wide();
    let id = StandId::new(ControllerKey::Sim(sim), TILT, ROTATION);
    t.id = Some(id.clone());
    (t, w, id)
}

/// Plan #3198 step 3: before the person says the stand matches its
/// drawing, a turn moves nothing and says why, while its pose is read
/// to draw. Once confirmed, it turns, and so does the next opening of
/// the same stand (the next test or plan step), but not another stand.
#[test]
fn a_stand_turns_only_once_confirmed_and_the_confirm_carries() {
    let (mut t, w, id) = opened(9031);
    let sent = w.packets();
    assert_eq!(
        t.turn(Position::H3).unwrap_err(),
        "nobody has said the stand matches its drawing since the app started or last lost \
         track of it"
    );
    assert_eq!(w.packets(), sent, "nothing is sent");
    let pose = t.pose().unwrap();
    let read = (
        t.angle(Role::Tilt).unwrap(),
        t.angle(Role::Rotation).unwrap(),
    );
    assert_eq!((pose.tilt_deg, pose.rotation_deg), read);
    t.confirm();
    t.turn(Position::H3).unwrap();
    let (mut again, _, _) = opened(9031);
    assert!(again.confirmed());
    again.turn(Position::CB).unwrap();
    let (other, _, _) = opened(9032);
    assert!(!other.confirmed());
    assert_eq!(id, StandId::new(ControllerKey::Sim(9031), TILT, ROTATION));
}

/// The app loses track of a confirmed stand at a move that doesn't
/// arrive, a reading that can't start where the stand was sent, and a
/// reply that never comes; each asks again before the next move. A
/// refusal made before anything moved keeps the confirmation.
#[test]
fn a_miss_or_a_lost_reply_asks_again_and_a_refusal_doesnt() {
    // A position the limits miss: refused, still confirmed.
    let (mut t, _, _) = opened(9033);
    t.confirm();
    let (mut narrow, _, _) = station(
        axis(Role::Rotation, Direction::Forward, -50.0, 300.0),
        axis(Role::Tilt, Direction::Forward, -40.0, 40.0),
    );
    narrow.id = t.id.clone();
    assert!(narrow.turn(Position::CH).is_err());
    assert!(t.confirmed(), "a refusal kept it");
    // Typed angles beyond the limits (narrowed after My List kept them):
    // refused before anything moves, still confirmed (Vernon 333).
    let wrist = Stop::typed("Wrist Out", -100.0, 90.0).unwrap();
    assert!(t.turn(wrist).unwrap_err().contains("can't reach Wrist Out"));
    assert!(t.confirmed(), "a stop beyond the limits kept it");
    // A turn asked while a reading is open: refused, still confirmed.
    t.turn(Position::H3).unwrap();
    t.reading_starts().unwrap();
    assert_eq!(
        t.turn(Position::CB).unwrap_err(),
        "the stand doesn't move while a reading is taken"
    );
    assert!(t.confirmed(), "a turn during a reading kept it");
    // A tilt that sags 2.2° once limp hasn't arrived.
    let (mut sag, w, _) = opened(9034);
    sag.confirm();
    sag.turn(Position::CH).unwrap();
    w.bus.bus().set_sag(TILT, 25, 0);
    assert!(sag.turn(Position::H6).is_err());
    assert!(!sag.confirmed(), "a missed arrival");
    assert!(sag
        .turn(Position::H6)
        .unwrap_err()
        .starts_with("nobody has said"));
    // Knocked off the position: no reading starts.
    let (mut knocked, w, _) = opened(9035);
    knocked.confirm();
    knocked.turn(Position::H3).unwrap();
    let at = w.bus.bus().position(TILT).unwrap();
    assert!(w.bus.bus().turn_by_hand(TILT, at + 40));
    assert!(knocked.reading_starts().is_err());
    assert!(!knocked.confirmed(), "a reading that can't start");
    // A servo that stops answering.
    let (mut silent, w, _) = opened(9036);
    silent.confirm();
    for _ in 0..8 {
        w.bus.bus().queue_fault(Fault::Drop);
    }
    assert!(silent.pose().is_err());
    assert!(!silent.confirmed(), "a lost reply");
    // A reply lost as the reading is read back: noted, and asked again
    // (Vernon 333).
    let (mut lost, w, _) = opened(9039);
    lost.confirm();
    lost.turn(Position::H3).unwrap();
    lost.reading_starts().unwrap();
    for _ in 0..8 {
        w.bus.bus().queue_fault(Fault::Drop);
    }
    let note = lost.reading_ends().unwrap().words("3 down");
    assert!(note.contains("couldn't be read back"), "{note}");
    assert!(!lost.confirmed(), "a read-back lost");
}

/// Opening a stand whose controller isn't plugged in loses track of it.
#[test]
fn a_stand_not_found_at_open_asks_again() {
    let (mut t, _, id) = opened(9037);
    t.confirm();
    let stop = Arc::new(AtomicBool::new(false));
    assert!(Turner::open(&id, stop, PositionNames::default()).is_err());
    assert!(!t.confirmed());
}

/// Norm 231 on #3238: a stand knocked during a reading is flagged and
/// loses track, as the same knock before the reading does: the next
/// turn asks again.
#[test]
fn a_knock_during_a_reading_asks_again() {
    let (mut t, w, _) = opened(9038);
    t.confirm();
    t.turn(Position::H3).unwrap();
    t.reading_starts().unwrap();
    let at = w.bus.bus().position(TILT).unwrap();
    assert!(w.bus.bus().turn_by_hand(TILT, at + 40));
    let note = t.reading_ends().unwrap().words("3 down");
    assert!(note.contains("while this position was measured"), "{note}");
    assert!(!t.confirmed());
    assert!(t
        .turn(Position::CB)
        .unwrap_err()
        .starts_with("nobody has said"));
}

/// The pose shown for a stop is where the stand holds it: typed angles
/// placed inside the limits as the turn places them, none where the turn
/// is refused (Norm 248 on #3290).
#[test]
fn the_pose_shown_is_where_the_stand_goes() {
    let (mut t, _w, stand) = wide();
    let again = Stop::typed("Round Again", 0.0, 450.0).unwrap();
    let pose = placed_pose(&stand, &again).unwrap();
    let arrived = t.turn_to_stop(&again).unwrap();
    assert!((pose.rotation_deg - 90.0).abs() < 1e-9, "{pose:?}");
    assert!(
        (pose.rotation_deg - arrived.angles.rotation_deg).abs() < COUNT_DEG,
        "{pose:?} {arrived:?}"
    );
    let back = Stop::typed("Back Round", 30.0, -270.0).unwrap();
    assert!((placed_pose(&stand, &back).unwrap().rotation_deg - 90.0).abs() < 1e-9);
    for (tilt, rotation) in [(0.0, 305.0), (-100.0, 90.0)] {
        let beyond = Stop::typed("Beyond", tilt, rotation).unwrap();
        assert!(t.turn_to_stop(&beyond).is_err(), "{tilt} {rotation}");
        assert_eq!(placed_pose(&stand, &beyond), None, "{tilt} {rotation}");
    }
}

/// The Stand pane's Details read by the stand's own turner (#3342): its
/// two servos, where they are, and nothing moves.
#[test]
fn details_read_the_turners_two_servos_and_move_nothing() {
    let (mut t, w, _) = wide();
    t.turn_to(Position::CH).unwrap();
    let at = [TILT, ROTATION].map(|id| w.bus.bus().position(id).unwrap());
    let d = t.details().unwrap();
    let read = d.read();
    let ids: Vec<&str> = read.servos().iter().filter_map(|s| s.role()).collect();
    assert_eq!(read.servos().len(), 2, "{read}");
    assert!(ids.is_empty(), "a bare bench keeps no stand: {ids:?}");
    let text = read.to_string();
    for id in [TILT, ROTATION] {
        assert!(text.contains(&format!("Bus ID {id}: count ")), "{text}");
    }
    assert_eq!(
        [TILT, ROTATION].map(|id| w.bus.bus().position(id).unwrap()),
        at
    );
}

/// Turn servo `id` by hand to `off` counts from where it is.
fn knock(w: &Watched, id: u8, off: i32) {
    let at = w.bus.bus().position(id).unwrap();
    assert!(w.bus.bus().turn_by_hand(id, slipped(at, off)));
}

/// Norm 262 on #3415: a cycled run's visit counts only with both servos
/// within `REST_DEG` of the planned angles as it starts and as it ends,
/// whichever way they are off. A drift from one side to the other that
/// ends in place keeps it.
#[test]
fn a_visit_holds_only_with_both_servos_in_place_at_both_ends() {
    for id in [TILT, ROTATION] {
        for sign in [1, -1] {
            let (mut t, w, _) = wide();
            t.turn_to(Position::H3).unwrap();
            knock(&w, id, 22 * sign);
            t.visit_starts().unwrap();
            // From 22 counts one side to 10 the other: 2.8° of drift.
            knock(&w, id, -32 * sign);
            t.visit_ends().unwrap();
            assert!(!t.moved());
            knock(&w, id, 39 * sign);
            let role = role_name(if id == TILT {
                Role::Tilt
            } else {
                Role::Rotation
            });
            let e = t.visit_ends().unwrap_err();
            assert!(
                e.starts_with(&format!("the stand's {role} servo is at "))
                    && e.ends_with(" where this position holds it, so the visit is left out"),
                "{e}"
            );
            assert!(t.moved());
            assert!(t.visit_starts().is_err(), "29 counts off as it starts");
        }
    }
}

/// #3658: a stand left holding a position is there still with both servos
/// within `REST_DEG` of its angles, whichever way they are off, and not
/// beyond, nor with one outside its limits, where it has no pose.
#[test]
fn a_stand_rests_where_it_was_turned_until_a_servo_is_knocked() {
    for id in [TILT, ROTATION] {
        for sign in [1, -1] {
            let (mut t, w, _) = wide();
            t.turn_to(Position::H3).unwrap();
            let planned = placed_pose(&t.stand, &Position::H3.into()).unwrap();
            assert!(rests_at(Some(t.pose().unwrap()), planned));
            knock(&w, id, 20 * sign);
            assert!(rests_at(Some(t.pose().unwrap()), planned));
            knock(&w, id, 9 * sign);
            assert!(!rests_at(Some(t.pose().unwrap()), planned), "{id} {sign}");
            assert!(!rests_at(None, planned));
        }
    }
}

/// The owner's pick on #3415: an unattended run carries on after one
/// slip, its next turn made with nobody asked. A second before a visit
/// has held stops it; one after a visit held is a single slip again.
#[test]
fn a_run_carries_on_after_one_slip_and_stops_at_two_in_a_row() {
    let (mut t, w, _) = opened(9051);
    t.confirm();
    t.turn(Position::CB).unwrap();
    t.visit_starts().unwrap();
    assert!(!t.carries_on(), "nothing slipped");
    for _ in 0..2 {
        // 28° in the visit: left out, and the next turn arrives.
        knock(&w, ROTATION, -319);
        assert!(t.visit_ends().is_err());
        assert!(!t.confirmed());
        assert!(t.carries_on());
        t.turn(Position::H3).unwrap();
        t.visit_starts().unwrap();
        t.visit_ends().unwrap();
    }
    // A slip, then a turn that misses: two in a row.
    knock(&w, ROTATION, -319);
    assert!(t.visit_ends().is_err());
    assert!(t.carries_on());
    w.bus.bus().set_sag(TILT, 25, 0);
    let e = t.turn(Position::CH).unwrap_err();
    assert!(e.contains("came to rest at"), "{e}");
    assert!(!t.carries_on());
    assert!(!t.confirmed(), "the person is asked before it turns again");
}

/// A run stops at once for a servo that can't be read, or one outside its
/// limits: neither is a slip to carry on after (#3415).
#[test]
fn a_run_never_carries_on_past_an_unread_servo_or_a_limit() {
    let (mut t, w, _) = opened(9052);
    t.confirm();
    t.turn(Position::H9).unwrap();
    for _ in 0..8 {
        w.bus.bus().queue_fault(Fault::Drop);
    }
    assert!(t.visit_ends().is_err());
    assert!(!t.moved(), "it may have moved, or not");
    assert!(!t.carries_on() && !t.confirmed());
    let (mut t, w, _) = opened(9053);
    t.confirm();
    t.turn(Position::H9).unwrap();
    knock(&w, ROTATION, -1650);
    assert_eq!(
        t.visit_ends().unwrap_err(),
        "the stand's rotation servo is outside its limits, not at +90° where this position \
         holds it, so the visit is left out. Jog it back between its limits"
    );
    assert!(t.moved());
    assert!(!t.carries_on() && !t.confirmed());
    // Unplugged between the slip and the read that would carry on.
    let (mut t, w, _) = opened(9054);
    t.confirm();
    t.turn(Position::H9).unwrap();
    knock(&w, ROTATION, 40);
    assert!(t.visit_ends().is_err());
    for _ in 0..8 {
        w.bus.bus().queue_fault(Fault::Drop);
    }
    assert!(!t.carries_on() && !t.confirmed());
}

/// Norm 262 on #3855: a plan's reading counts with both servos within
/// `REST_DEG` of the planned angles as it ends. A drift of 22 counts
/// (1.93°) keeps its fault and nobody is asked, as they are in a test by
/// hand; 29 counts (2.55°) is a slip, and the stand turns back.
#[test]
fn a_plans_reading_that_drifts_in_place_counts_and_one_that_slips_does_not() {
    let mut port = 9071;
    for id in [TILT, ROTATION] {
        for sign in [1, -1] {
            let (mut t, w, _) = opened(port);
            port += 1;
            t.confirm();
            t.turn(Position::H3).unwrap();
            t.reading_starts().unwrap();
            knock(&w, id, 22 * sign);
            let fault = t.reading_held(true).unwrap();
            assert!(
                matches!(fault, Some(crate::stand::note::Fault::Moved { .. })),
                "{fault:?}"
            );
            assert!(t.confirmed() && !t.moved(), "{id} {sign}");
            knock(&w, id, -22 * sign);
            t.reading_starts().unwrap();
            knock(&w, id, 29 * sign);
            let e = t.reading_held(true).unwrap_err();
            assert!(e.ends_with("so its measurement isn't used"), "{e}");
            assert!(t.moved() && !t.confirmed(), "{id} {sign}");
            assert!(t.carries_on());
            t.turn(Position::H3).unwrap();
            t.reading_starts().unwrap();
            assert_eq!(t.reading_held(true), Ok(None));
            // By hand, the smaller drift asks.
            t.reading_starts().unwrap();
            knock(&w, id, 22 * sign);
            assert!(t.reading_ends().is_some());
            assert!(!t.confirmed(), "{id} {sign}");
        }
    }
}

/// A plan stops at the second slip with no whole reading held between, as
/// the reading starts or as it ends; one given up part way holds nothing
/// (Norm 262 on #3855).
#[test]
fn a_plans_test_carries_on_after_one_slip_until_a_whole_reading_holds() {
    let (mut t, w, _) = opened(9081);
    t.confirm();
    t.turn(Position::H3).unwrap();
    knock(&w, ROTATION, 200);
    assert!(t.reading_starts().is_err(), "slipped as it starts");
    assert!(t.carries_on());
    t.turn(Position::H3).unwrap();
    t.reading_starts().unwrap();
    assert_eq!(t.reading_held(true), Ok(None));
    knock(&w, ROTATION, 200);
    assert!(t.reading_starts().is_err());
    assert!(t.carries_on(), "a single slip again");
    t.turn(Position::H3).unwrap();
    t.reading_starts().unwrap();
    assert_eq!(t.reading_held(false), Ok(None), "given up");
    t.reading_starts().unwrap();
    knock(&w, ROTATION, 200);
    assert!(t.reading_held(true).is_err());
    assert!(!t.carries_on() && !t.confirmed(), "two in a row");
}

/// A plan's reading whose servo can't be read as it starts or ends, or
/// reads outside its limits, isn't used, and the plan doesn't go on (Norm 262 on #3855).
#[test]
fn a_plans_test_never_carries_on_past_an_unread_servo_or_a_limit() {
    for (serial, starts) in [(9082, false), (9084, true)] {
        let (mut t, w, _) = opened(serial);
        t.confirm();
        t.turn(Position::H9).unwrap();
        if !starts {
            t.reading_starts().unwrap();
        }
        for _ in 0..8 {
            w.bus.bus().queue_fault(Fault::Drop);
        }
        let read = match starts {
            true => t.reading_starts(),
            false => t.reading_held(true).map(|_| ()),
        };
        assert!(read.is_err());
        assert!(!t.moved() && !t.carries_on() && !t.confirmed());
    }
    let (mut t, w, _) = opened(9083);
    t.confirm();
    t.turn(Position::H9).unwrap();
    t.reading_starts().unwrap();
    knock(&w, ROTATION, -1650);
    let e = t.reading_held(true).unwrap_err();
    assert!(e.contains("is outside its limits, not at +90°"), "{e}");
    assert!(!t.carries_on() && !t.confirmed());
}

/// Norm 262's ruling on #3142, test 8: a turn that stalls, its servo still
/// saying it moves, is a turn that missed. Its words say where it stopped
/// (Hugh 211), the torque goes off on both servos and the stand's position
/// is not known; a run carries on after one, and stops at the second in a
/// row.
#[test]
fn a_run_carries_on_after_one_stalled_turn() {
    let stuck: [(u8, Position, Position, &str); 2] = [
        (
            TILT,
            Position::H9,
            Position::CH,
            "the stand's tilt servo stopped at 0°, short of −90°: something may be in its way. The stand stopped with its torque off",
        ),
        (
            ROTATION,
            Position::H9,
            Position::H6,
            "the stand's rotation servo stopped at +90°, short of +180°: something may be in \
             its way. The stand stopped with its torque off",
        ),
    ];
    for (k, (id, from, to, said)) in stuck.into_iter().enumerate() {
        let (mut t, w, _) = opened(9055 + k);
        t.confirm();
        t.turn(from).unwrap();
        let at = w.bus.bus().position(id).unwrap();
        let stuck = OnItsWay {
            inner: w.bus.clone(),
            id,
            way: Box::new(move |_| (at, true)),
            sent: None,
        };
        t.bench = Bench::bare(Controller::new(Box::new(stuck)));
        for carries_on in [true, false] {
            assert_eq!(t.turn(to).unwrap_err(), said);
            for id in [TILT, ROTATION] {
                assert_eq!(w.bus.bus().torque_on(id), Some(false));
            }
            assert!(t.at.is_none() && !t.confirmed());
            assert_eq!(t.carries_on(), carries_on);
        }
    }
}

/// Whether the bench's own move to 6 Down is refused as past the seam.
fn bench_says_past(t: &mut Turner) -> bool {
    let (tilt, rotation) = (TILT, ROTATION);
    let level = Angles {
        tilt_deg: 0.0,
        rotation_deg: 0.0,
    };
    let stand = t.stand;
    let moved = (t.bench).ordered_move(&stand, Ids { tilt, rotation }, level);
    matches!(moved, Err(Refused::Control(ControlError::PastSeam)))
}

/// Shane 11's #3659: a stand near the end of its range, knocked on past
/// its encoder's seam while limp, reads as if it had gone the other way
/// round, the drawing the same and its lead free. The next turn would
/// wind it a whole turn more: it turns nothing until the person has
/// turned it to 6 Down by hand and said there that it matches (Norm 262).
/// Either way its servo runs.
#[test]
fn a_stand_knocked_past_its_seam_is_asked_about_before_it_turns() {
    for (sim, way, left) in [
        (9040, Direction::Forward, 180.0),
        (9041, Direction::Forward, -155.0),
        (9042, Direction::Reversed, 180.0),
    ] {
        let (mut t, w, _) = station(
            axis(Role::Rotation, way, -163.75, 186.25),
            axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
        );
        t.id = Some(StandId::new(ControllerKey::Sim(sim), TILT, ROTATION));
        t.confirm();
        // Held at Dial Up, so a move refused must not level it first.
        let near_the_end = Stop::typed("End", 90.0, left).unwrap();
        t.turn(near_the_end.clone()).unwrap();
        let at = w.bus.bus().position(ROTATION).unwrap();
        // 20° on, over the seam and out of the gap.
        let on = left.signum() * f64::from(t.stand.axis(Role::Rotation).direction().sign());
        let to = i32::from(at) + (on * 20.0 / COUNT_DEG).round() as i32;
        let turn = i32::from(COUNTS_PER_TURN);
        let across = to.div_euclid(turn);
        assert_ne!(across, 0, "over the seam");
        let to = to.rem_euclid(turn) as u16;
        assert!((w.bus.bus()).turn_by_hand_across(ROTATION, to, across));
        w.turned();
        let why = "the stand may have been turned past the end of its range. Turn it to 6 Down by \
                   hand, its lead not wound round it";
        assert_eq!(t.pose().map(|_| ()), Err(why.into()), "not asked here");
        t.confirm();
        assert!(!t.confirmed(), "nor does Yes count");
        // Said to match all the same, the turn is refused itself.
        confirm(t.id.as_ref().unwrap());
        assert_eq!(t.turn(Position::H6), Err(why.into()));
        assert!(!t.confirmed());
        // So is the bench's own move, before the tilt goes level.
        assert!(bench_says_past(&mut t));
        // Turned back to where it reads as known, it is still not known.
        assert!((w.bus.bus()).turn_by_hand_across(ROTATION, at, -across));
        assert!(t.pose().is_err());
        // By hand to 6 Down, its lead free.
        let stand = t.stand;
        let raw = |r, d| stand.axis(r).plan(MID_POSITION, d).unwrap().goal;
        // Not 6 Down yet, or not level.
        for (tilt, rotation) in [(0.0, 50.0), (0.0, -50.0), (50.0, 10.0), (0.0, 10.0)] {
            let at = (raw(Role::Tilt, tilt), raw(Role::Rotation, rotation));
            assert!((w.bus.bus()).turn_by_hand(TILT, at.0));
            assert!((w.bus.bus()).turn_by_hand(ROTATION, at.1));
            let asked = (tilt, rotation) == (0.0, 10.0);
            assert_eq!(t.pose().is_ok(), asked, "{tilt} {rotation}");
        }
        assert!(w.turned().is_empty(), "nothing moved");
        assert!(!t.confirmed(), "asked about");
        t.confirm();
        t.turn(near_the_end).unwrap();
        assert_eq!(w.bus.bus().position(ROTATION), Some(at));
        // The tilt over its own seam: +90° on to where it reads -94°.
        assert!((w.bus.bus()).turn_by_hand_across(TILT, raw(Role::Tilt, -94.0), 1));
        assert_eq!(t.pose().map(|_| ()), Err(why.into()), "the tilt");
        // Nor is one left in its gap, 160° the other way, to be jogged back.
        let in_the_gap = raw(Role::Tilt, 0.0) - (160.0 / COUNT_DEG).round() as u16;
        assert!((w.bus.bus()).turn_by_hand(TILT, in_the_gap));
        confirm(t.id.as_ref().unwrap());
        assert_eq!(t.turn(Position::H6), Err(why.into()));
        assert!(bench_says_past(&mut t));
    }
}

/// The two edges of that (Norm 262 on #3659), known at +180°: knocked over
/// the seam while the person looks at its drawing, the Yes doesn't count;
/// left between the seam and its limits, it isn't sent to be jogged back.
#[test]
fn past_the_seam_a_late_knock_and_the_gap_are_not_asked_about() {
    for (sim, deg) in [(9045, 200.0), (9046, 194.0)] {
        let (mut t, w, stand) = station(
            axis(Role::Rotation, Direction::Forward, -163.75, 186.25),
            axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
        );
        t.id = Some(StandId::new(ControllerKey::Sim(sim), TILT, ROTATION));
        t.confirm();
        t.turn(Stop::typed("End", 0.0, 180.0).unwrap()).unwrap();
        forget(t.id.as_ref().unwrap());
        t.pose().unwrap();
        let zero = f64::from(
            stand
                .axis(Role::Rotation)
                .plan(MID_POSITION, 0.0)
                .unwrap()
                .goal,
        );
        let to = (zero + deg / COUNT_DEG).round() as i32;
        assert!(to > 4095, "over the seam");
        assert!(w.bus.bus().turn_by_hand(ROTATION, (to - 4096) as u16));
        t.confirm();
        assert!(!t.confirmed(), "{deg}");
        let why = t.pose().map(|_| ()).unwrap_err();
        assert!(why.contains("Turn it to 6 Down by hand"), "{deg}: {why}");
        confirm(t.id.as_ref().unwrap());
        assert_eq!(t.turn(Position::H6), Err(why), "{deg}");
    }
}

/// Another program turned it from one end of its range to the other: that
/// looks the same, so it is asked about, and turns once said to match
/// (Vernon 416 on #3659).
#[test]
fn a_stand_said_to_match_turns_from_where_it_reads() {
    let (mut t, w, _) = wide();
    t.id = Some(StandId::new(ControllerKey::Sim(9043), TILT, ROTATION));
    t.confirm();
    t.turn(Stop::typed("End", 0.0, 180.0).unwrap()).unwrap();
    let raw = |d| {
        t.stand
            .axis(Role::Rotation)
            .plan(MID_POSITION, d)
            .unwrap()
            .goal
    };
    let to = raw(-5.0);
    assert!(w.bus.bus().turn_by_hand(ROTATION, to));
    t.pose().unwrap();
    assert!(!t.confirmed());
    t.confirm();
    t.turn(Position::H6).unwrap();
    assert!(t.confirmed());
}

/// The same slip inside a turn (Norm 262 on #3659), 20° on from +295°:
/// once the rotation has arrived from the other end, as the tilt goes on;
/// and before it starts, as the tilt goes to level. The turn fails there, an unattended
/// run doesn't carry on, and no later turn takes the long way round.
#[test]
fn a_slip_past_the_seam_inside_a_turn_ends_it() {
    let end = |tilt| Stop::typed("End", tilt, 295.0).unwrap();
    for (from, to, slips_at) in [(None, end(90.0), 90.0), (Some(90.0), end(0.0), 0.0)] {
        let (_, w, stand) = wide();
        let raw = |r: Role, d: f64| stand.axis(r).plan(MID_POSITION, d).unwrap().goal;
        let to = match from {
            None => {
                let near_the_other = raw(Role::Rotation, -44.0);
                assert!(w.bus.bus().turn_by_hand(ROTATION, near_the_other));
                to
            }
            Some(tilt) => {
                let mut b = w.bus.bus();
                assert!(b.turn_by_hand(TILT, raw(Role::Tilt, tilt)));
                assert!(b.turn_by_hand(ROTATION, raw(Role::Rotation, 295.0)));
                Stop::Position(Position::H6)
            }
        };
        let c = Controller::new(Box::new(SlipRotation {
            inner: w.clone(),
            down: raw(Role::Tilt, slips_at),
            by: 228,
        }));
        let mut t = Turner::new(Bench::bare(c), stand, TILT, ROTATION);
        t.id = Some(StandId::new(ControllerKey::Sim(9044), TILT, ROTATION));
        let turned = t.turn_to_stop(&to);
        assert!(
            matches!(turned, Err(TurnError::Control(ControlError::PastSeam))),
            "{turned:?}"
        );
        let slipped_to = w.bus.bus().position(ROTATION);
        assert!(slipped_to < Some(400), "over the seam: {slipped_to:?}");
        t.slipped = true;
        assert!(!t.carries_on());
        let again = t.turn_to_stop(&Stop::Position(Position::H6));
        assert!(
            matches!(again, Err(TurnError::Control(ControlError::PastSeam))),
            "{again:?}"
        );
        assert_eq!(w.bus.bus().position(ROTATION), slipped_to);
        for id in [TILT, ROTATION] {
            assert_eq!(w.bus.bus().torque_on(id), Some(false));
        }
    }
}

/// A position reply over 100 ms late, asked for again: the second reply
/// lands where the position correction's is awaited. Nothing tells them
/// apart, so it must not be written to the servo as its correction.
#[test]
fn a_late_position_reply_is_not_kept_as_the_position_correction() {
    for (from, to, servo) in [
        (Position::H9, Position::H3, ROTATION),
        (Position::CB, Position::H3, TILT),
    ] {
        let (mut t, w, stand) = station(
            axis(Role::Rotation, Direction::Forward, -163.75, 186.25),
            axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
        );
        t.turn_to(from).unwrap();
        drop(t);
        let offset = || w.bus.bus().offset(servo).unwrap();
        let before = offset();
        // The port opened afresh, as for each test or run.
        let c = Controller::new(Box::new(LateReply {
            inner: w.clone(),
            servo,
            reads: 0,
            done: false,
        }));
        let mut t = Turner::new(Bench::bare(c), stand, TILT, ROTATION);
        let turned = t.turn_to(to);
        let reading = t.begin_reading();
        let way = w.bus.bus().longest_way(servo);
        assert_eq!(
            offset(),
            before,
            "{from:?} to {to:?}: the servo's stored correction changed. Turn {turned:?}, \
             reading starts {reading:?}, longest way {way:?} counts"
        );
    }
}

/// Drops `servo`'s reply to the last position read before its position
/// correction is read; that read is asked again, and its spare reply
/// comes in just ahead of the correction's.
struct LateReply {
    inner: Watched,
    servo: u8,
    reads: usize,
    done: bool,
}

impl ByteStream for LateReply {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let read = |a: u8| bytes[2] == self.servo && bytes[4] == 2 && bytes[5] == a;
        if read(register::POSITION_CORRECTION) && !self.done {
            self.done = true;
            let mut b = self.inner.bus.bus();
            let at = b.position(self.servo).unwrap();
            let late = crate::stand::feetech::packet(self.servo, 0, &at.to_le_bytes());
            b.queue_fault(Fault::Noise(late));
        } else if read(register::PRESENT_POSITION) && bytes[6] == 2 {
            self.reads += 1;
            // Read to plan the turn, then to drive the servo.
            if self.reads == 2 {
                self.inner.bus.bus().queue_fault(Fault::Drop);
            }
        }
        self.inner.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.inner.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}
