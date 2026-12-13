//! A stand turning the watch through guided tests on a simulated bus:
//! the Positions Test and an 8-stop Dynamic Poise on two stations at
//! once (#3030, "Tests asked for"), the move order into and out of dial
//! up and down (math ruling on #3030), the read-back flag, and nothing
//! moving during a reading, from the gap, or out of reach.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::stand::feetech::sim::{SimBus, SimServo};
use crate::stand::feetech::{register, ByteStream, MID_POSITION};
use crate::stand::geometry::tests::posed;
use crate::stand::geometry::{Direction, Limits, COUNTS_PER_TURN};
use crate::stand::port::{ControllerKey, SharedSim};
use crate::stand::store::{self, StandSettings};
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

/// Full tilt both ways, rotation −140° to +210°: dial up and dial down
/// both from 3D.
fn wide() -> (Turner, Watched, Stand) {
    station(
        axis(Role::Rotation, Direction::Forward, -140.0, 210.0),
        axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
    )
}

/// Tilt one side only and the rotation servo reversed: dial down is
/// reached from 9D (math ruling on #3030).
fn one_sided() -> (Turner, Watched, Stand) {
    station(
        axis(Role::Rotation, Direction::Reversed, -140.0, 210.0),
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
/// turned at 3D or 9D, where its axis is level, and no reading flagged.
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

/// Into dial up the stand rotates to 3D first, then tilts; dial up to
/// dial down at the same rotation is a tilt alone; and with the tilt on
/// one side, dial down from dial up tilts back to level, rotates to 9D,
/// then tilts (math ruling on #3030). A version that tilts before it
/// rotates fails the level check in `run`; this checks the moves made.
#[test]
fn the_stand_rotates_only_with_the_tilt_level() {
    let (mut t, w, stand) = wide();
    run(&mut t, &w, &stand, &[Position::CH]);
    let before = w.bus.bus().position(ROTATION);
    run(&mut t, &w, &stand, &[Position::CB]);
    assert_eq!(w.bus.bus().position(ROTATION), before, "a tilt alone");

    let (mut t, w, stand) = one_sided();
    run(&mut t, &w, &stand, &[Position::CH]);
    let up = t.turn_to(Position::CH).unwrap().angles;
    let down = t.turn_to(Position::CB).unwrap().angles;
    assert!((up.tilt_deg - 90.0).abs() < COUNT_DEG, "{up:?}");
    assert!((up.rotation_deg - 90.0).abs() < COUNT_DEG, "{up:?}");
    assert!((down.tilt_deg - 90.0).abs() < COUNT_DEG, "{down:?}");
    // 9 down, which these limits place at −90° (a whole turn from +270°).
    assert!((down.rotation_deg + 90.0).abs() < COUNT_DEG, "{down:?}");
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
        axis(Role::Rotation, Direction::Forward, -140.0, 210.0),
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
            assert_eq!(u.need_deg, 90.0);
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(both(), at);
}

/// A refusal names the position as the user names positions (stand
/// vocabulary, section 4): 12D to an Hour Down user, never Witschi's 6H.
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
        "the stand's rotation servo can't reach 12D: 180° is outside its limits"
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
/// again there drives nothing, and dial down from there is a tilt alone:
/// not tilt to level, a 0.18° rotation, and back (Vernon 236 on #3038).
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
    t.turn_to(Position::CB).unwrap();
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
    c.stop_on(Arc::clone(&stop));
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
    assert_eq!(held.note("DU"), None);
    let moved = ReadBack {
        rotation_moved_deg: Some(1.4),
        ..held.clone()
    };
    assert_eq!(
        moved.note("DU").as_deref(),
        Some("DU: the stand moved 1.4° while this position was measured, more than the 1° a reading allows.")
    );
    let left = ReadBack {
        tilt_moved_deg: None,
        ..held
    };
    assert_eq!(
        left.note("DU").as_deref(),
        Some("DU: the stand left its limits while this position was measured.")
    );
    // No reading started: it can't be read back, so it is flagged.
    let (mut t, _, _) = wide();
    let note = t.reading_ends("DU").unwrap();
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
    assert_eq!(t.reading_ends("CH"), None);
    t.reading_starts().unwrap();
    let at = w.bus.bus().position(ROTATION).unwrap();
    // 2° by hand: 23 counts.
    w.bus.bus().turn_by_hand(ROTATION, at + 23);
    let note = t.reading_ends("CH").unwrap();
    assert!(note.contains("moved 2.0°"), "{note}");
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
    store.set(kept);
    let (_, tilt, rotation) = set_up(&store, &id).unwrap();
    assert_eq!((tilt, rotation), (TILT, ROTATION));
}

/// Why a stand can't turn the watch, as Start Plan is greyed by it
/// (#3107): not kept or kept part way, not set up; matched, none; set up
/// by Teach, taught, refused with words that say so, not "isn't set up"
/// (Walter 199); settings that can't be read are left to the test's own
/// refusal.
#[test]
fn a_stand_says_why_it_cant_turn_the_watch() {
    let key = ControllerKey::Sim(1);
    let id = StandId::new(key.clone(), TILT, ROTATION);
    let mut store = StandStore::default();
    assert_eq!(unready_in(&store, false, &id), Some(Unready::NotSetUp));
    // Unreadable, an empty store as `load_store` gives (Vernon 281).
    assert_eq!(unready_in(&store, true, &id), None);
    let mut kept = StandSettings::new(key, ROTATION, TILT);
    for servo in [&mut kept.rotation, &mut kept.tilt] {
        servo.direction = Some(Direction::Forward);
        servo.zero = Some(MID_POSITION);
    }
    store.set(kept.clone());
    assert_eq!(unready_in(&store, false, &id), Some(Unready::NotSetUp));
    kept.rotation.limits_deg = Some([-90.0, 90.0]);
    kept.tilt.limits_deg = Some([-95.0, 95.0]);
    store.set(kept.clone());
    assert_eq!(unready_in(&store, false, &id), None);
    assert_eq!(unready_in(&store, true, &id), None);
    // Taught: a position saved, Finish done.
    kept.teach(Position::CH, [i32::from(MID_POSITION); 2]);
    store.set(kept.clone());
    assert_eq!(unready_in(&store, false, &id), Some(Unready::Taught));
    assert_eq!(
        set_up(&store, &id).err(),
        Some("a taught stand doesn't turn the watch in a test yet")
    );
    // Still being taught: not set up yet.
    kept.teaching = true;
    store.set(kept);
    assert_eq!(unready_in(&store, false, &id), Some(Unready::NotSetUp));
    assert_eq!(set_up(&store, &id).err(), Some(NOT_SET_UP));
}

/// The watch as the stand holds it at `a` is upright with the dial angle
/// `top` (degrees clockwise from 12) at the top.
fn upright_at(a: Angles, top: f64) -> bool {
    const DIAL: [f64; 3] = [0.0, -1.0, 0.0];
    let hour = [top.to_radians().sin(), 0.0, top.to_radians().cos()];
    near(posed(a, DIAL), DIAL) && near(posed(a, hour), [0.0, 0.0, 1.0])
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

/// A 12 and a 16 stop Dynamic Poise (#3062): each dial stop, named or
/// between the named ones, holds the watch upright with its angle at the
/// top, torque off, read back unflagged, the reading kept as that stop.
#[test]
fn the_stand_turns_a_twelve_and_a_sixteen_stop_dynamic_poise() {
    for make in [wide, one_sided] {
        let (mut t, w, stand) = make();
        for count in [12, 16] {
            for stop in Stop::poise(count).unwrap() {
                let arrived = t.turn_to_stop(&stop).unwrap();
                assert_eq!(arrived.position, stop);
                let top = stop.top_deg().unwrap();
                assert!(upright_at(arrived.angles, top), "{stop:?} at {arrived:?}");
                assert!(rotated_level(&w, &stand), "{stop:?}");
                for id in [TILT, ROTATION] {
                    assert_eq!(w.bus.bus().torque_on(id), Some(false));
                }
                t.begin_reading().unwrap();
                let back = t.end_reading().unwrap();
                assert_eq!(back.position, stop);
                assert!(!back.flagged(), "{back:?}");
            }
        }
    }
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
            215.0,
            "the stand's rotation servo can't reach Wrist Out: it needs +215°, and its limits \
             stop at +210°",
        ),
        // A whole turn more needs the same angle, given on the limit's
        // side.
        (
            0.0,
            575.0,
            "the stand's rotation servo can't reach Wrist Out: it needs +215°, and its limits \
             stop at +210°",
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

/// A dial stop the limits miss is refused under its code, nothing moved.
#[test]
fn a_dial_stop_out_of_reach_moves_nothing() {
    let (mut t, w, _) = station(
        axis(Role::Rotation, Direction::Forward, -10.0, 170.0),
        axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
    );
    let at = || [TILT, ROTATION].map(|id| w.bus.bus().position(id));
    let before = at();
    let stops = Stop::poise(16).unwrap();
    let missed = stops
        .iter()
        .find(|s| {
            let rotation = upright(s.top_deg().unwrap()).rotation_deg;
            let limits = Limits::new(-10.0, 170.0).unwrap();
            matches!(s, Stop::Position(Position::Dial(_))) && limits.place(rotation).is_none()
        })
        .unwrap();
    match t.turn_to_stop(missed) {
        Err(TurnError::Beyond { stop, role, .. }) => {
            assert_eq!(&stop, missed);
            assert_eq!(role, Role::Rotation);
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(at(), before);
    // Its refusal names the stop in the user's names (Vernon 271 on
    // #3110): Hour Down's, never Witschi's.
    t.names = PositionNames::HourDown;
    let e = t.turn(missed.clone()).unwrap_err();
    let down = missed.short_in(PositionNames::HourDown);
    let up = missed.short_in(PositionNames::HourUp);
    assert_ne!(down, up);
    assert!(e.contains(&format!("can't reach {down}:")), "{e}");
    assert!(!e.contains(&up), "{e}");
    assert_eq!(at(), before);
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
    assert_eq!(t.reading_ends("Wrist Out"), None);
    let before = at();
    let refused = t
        .turn(Stop::typed("Wrist Out", 0.0, 215.0).unwrap())
        .unwrap_err();
    assert_eq!(
        refused,
        "the stand's rotation servo can't reach Wrist Out: it needs +215°, and its limits stop \
         at +210°"
    );
    assert_eq!(at(), before, "nothing moved");
    // A named position still goes as it did.
    t.turn(Position::CH).unwrap();
}

/// My List's check as typed angles are entered refuses exactly the angles
/// a turn refuses, in the same words, and passes those a turn reaches,
/// whole turns apart included (#3062, step A1c).
#[test]
fn typed_angles_are_refused_as_entered_as_a_turn_refuses_them() {
    let (mut t, _, stand) = wide();
    for (tilt, rotation) in [
        (0.0, 215.0),
        (0.0, 575.0),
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
    let stop = Stop::typed("Wrist Out", -100.0, 215.0).unwrap();
    assert_eq!(
        reach(&stand, &stop).unwrap_err().to_string(),
        "the stand's rotation servo can't reach Wrist Out: it needs +215°, and its limits stop \
         at +210°"
    );
    // A named position or a dial stop is the turn's to check.
    assert!(reach(&stand, &Position::CB.into()).is_ok());
}

/// My List's check of typed angles reads the stand from the stands'
/// settings: one Set Up gave tilt limits of ±95° refuses tilt 100° in a
/// turn's words and takes tilt 30°; one not set up, or settings that
/// can't be read, refuse whatever the angles (Vernon 275).
#[test]
fn typed_angles_are_checked_against_the_kept_stand() {
    let id = StandId::new(ControllerKey::Sim(1), ROTATION, TILT);
    let servo = |bus_id, low, high| {
        let mut s = store::ServoSettings::new(bus_id);
        s.direction = Some(Direction::Forward);
        s.zero = Some(2048);
        s.limits_deg = Some([low, high]);
        s
    };
    let mut kept = StandSettings::new(ControllerKey::Sim(1), ROTATION, TILT);
    kept.rotation = servo(ROTATION, -150.0, 150.0);
    kept.tilt = servo(TILT, -95.0, 95.0);
    let mut store = StandStore::default();
    store.set(kept.clone());
    let names = PositionNames::default();
    let check = |store: &StandStore, unreadable: Option<&str>, tilt| {
        let stop = Stop::typed("Wrist Out", tilt, 90.0).unwrap();
        reaches_in(store, unreadable.map(String::from), &id, &stop, names)
    };
    assert_eq!(check(&store, None, 30.0), Ok(()));
    assert_eq!(
        check(&store, None, 100.0),
        Err(
            "the stand's tilt servo can't reach Wrist Out: it needs +100°, and its limits stop \
             at +95°"
                .to_string()
        )
    );
    assert_eq!(
        check(&StandStore::default(), None, 30.0),
        Err(NOT_SET_UP.to_string())
    );
    let mut no_limits = StandStore::default();
    no_limits.set({
        let mut k = kept;
        k.tilt.limits_deg = None;
        k
    });
    assert_eq!(check(&no_limits, None, 30.0), Err(NOT_SET_UP.to_string()));
    assert_eq!(
        check(&store, Some("bad JSON"), 30.0),
        Err("the stands' settings can't be read: bad JSON".to_string())
    );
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
    let at = at_deg.unwrap();
    assert!((at - 17.0 * COUNT_DEG).abs() < 1e-9, "{at}");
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
        ordered_move(&mut c, &stand, ids, up, crate::stand::range::Mode::Planned)
            .map_err(|e| format!("{e:?}"))
            .unwrap();
        w.turned();
        armed.store(true, Ordering::Relaxed);
        let to = stand.angles(Position::H6).unwrap();
        let rotation = w.bus.bus().position(ROTATION);
        let moved = ordered_move(&mut c, &stand, ids, to, crate::stand::range::Mode::Planned);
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
            back.note("3U").as_deref(),
            Some("3U: the stand was 2.5° from this position as it was measured, more than the 2° a reading allows.")
        );
    }
}

/// A typed angle just past the range's end is refused in the range's
/// words, naming the end as the nearest stop (Norm 200 on #3183,
/// 7670637166).
#[test]
fn a_typed_angle_past_the_range_end_names_the_end() {
    let (mut t, w, stand) = wide();
    let at = || [TILT, ROTATION].map(|id| w.bus.bus().position(id));
    let before = at();
    let stop = Stop::typed("Wrist Out", 0.0, -138.0).unwrap();
    let words = "Rotation \u{2212}138°, tilt 0° isn't checked\n\
                 Nearest checked: rotation \u{2212}136°, tilt 0°.";
    assert_eq!(reach(&stand, &stop).unwrap_err().to_string(), words);
    assert_eq!(t.turn_to_stop(&stop).unwrap_err().to_string(), words);
    assert_eq!(at(), before, "nothing moved");
}

/// Limits that reach +225° but not −135° (Walter 220 on #3144,
/// 7676620125): 10:30 down is placed at +225°, off the range.
fn short_low() -> (Turner, Watched, Stand) {
    station(
        axis(Role::Rotation, Direction::Forward, -120.0, 230.0),
        axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
    )
}

/// A test whose stops the limits place off the range is refused before
/// its first turn, naming the first such stop, and nothing moves; tests
/// whose stops are all in range start (Norm 200 on #3144, 7676648348;
/// Hugh 172's words, (b)).
#[test]
fn a_test_with_a_stop_off_the_range_is_refused_before_it_starts() {
    let (_t, w, stand) = short_low();
    let at = || [TILT, ROTATION].map(|id| w.bus.bus().position(id));
    let before = at();
    let names = PositionNames::HourDown;
    let refused = "Can't start: the stand won't turn to 10:30 Down, which your rotation limits \
                   put at +225°, outside its checked range. In Set Up, let the rotation reach \
                   −135°.";
    for n in [8, 16] {
        let stops = Stop::poise(n).unwrap();
        assert_eq!(
            order_words(&stand, &stops, names).as_deref(),
            Some(refused),
            "{n} stops"
        );
    }
    let twelve = Stop::poise(12).unwrap();
    assert_eq!(order_words(&stand, &twelve, names), None);
    let six: Vec<Stop> = Position::ALL.iter().map(|&p| p.into()).collect();
    assert_eq!(order_words(&stand, &six, names), None);
    // Two stops off: the first named, the rest counted.
    let sixteen = Stop::poise(16).unwrap();
    let off: Vec<Stop> = (sixteen.iter())
        .filter(|s| order_words(&stand, std::slice::from_ref(*s), names).is_some())
        .cloned()
        .collect();
    assert_eq!(off.len(), 1, "{off:?}");
    let two = [off[0].clone(), Position::H3.into(), off[0].clone()];
    let words = order_words(&stand, &two, PositionNames::HourDown).unwrap();
    assert!(
        words.starts_with(
            "Can't start: the stand won't turn to 10:30 Down (and 1 more stop), which"
        ),
        "{words}"
    );
    assert_eq!(at(), before, "nothing moved");
}

/// A turn to a stop the limits place off the range moves nothing and
/// says so in words that end the test, with nothing to do by hand
/// (Norm 200 on #3144, 7676648348 item 4; Hugh 172's words, (c)).
#[test]
fn a_turn_to_a_stop_off_the_range_ends_the_test_in_words() {
    let (t, w, _) = short_low();
    let mut t = t.in_names_of(PositionNames::HourDown);
    let at = || [TILT, ROTATION].map(|id| w.bus.bus().position(id));
    let before = at();
    // 10:30 down in Hour Down's names: 4:30 up.
    let e = t.turn(Position::H4h30).unwrap_err();
    assert_eq!(
        e,
        "The stand can't turn to 10:30 Down: your rotation limits put it at +225°, outside its \
         checked range. Stop Test… ends the test here. Then, in Set Up, let the rotation reach \
         −135°."
    );
    assert!(
        !e.contains("Turn the watch") && !e.contains("by hand"),
        "{e}"
    );
    assert_eq!(at(), before, "nothing moved");
}

/// A stop the limits miss, or typed angles off the range, greys Start
/// too, in the turn's own words: a test never starts to die partway
/// (Norm 200 on #3144, 7677382311 item 2).
#[test]
fn a_test_with_a_stop_the_limits_miss_is_refused_before_it_starts() {
    let (_t, _w, stand) = station(
        axis(Role::Rotation, Direction::Forward, -10.0, 170.0),
        axis(Role::Tilt, Direction::Forward, -95.0, 95.0),
    );
    let names = PositionNames::HourDown;
    let six: Vec<Stop> = Position::ALL.iter().map(|&p| p.into()).collect();
    let words = order_words(&stand, &six, names).unwrap();
    assert!(
        words.starts_with("Can't start: the stand's rotation servo can't reach "),
        "{words}"
    );
    assert!(words.ends_with('.') && !words.contains('\n'), "{words}");
    let (_t, _w, wide) = wide();
    let typed = [
        Stop::typed("Far", 0.0, 189.0).unwrap(),
        Stop::typed("Off", 0.0, 189.0).unwrap(),
    ];
    let words = order_words(&wide, &typed, names).unwrap();
    assert_eq!(
        words,
        "Can't start: rotation +189°, tilt 0° isn't checked (and 1 more stop). Nearest checked: \
         rotation +190°, tilt 0°."
    );
}

/// The check before Start builds each turn's steps as the turn does
/// (Norm 200 on #3144, 7677382311 item 1): the legs `ordered_move`
/// makes are the steps the check checks, a rotation within a degree
/// included.
#[test]
fn the_check_before_start_steps_as_the_turn_does() {
    use crate::stand::range::{rotation_turns, steps, stop_ok, Mode};
    let (_, w, stand) = wide();
    let mut c = Controller::new(Box::new(w.clone()));
    let ids = Ids {
        tilt: TILT,
        rotation: ROTATION,
    };
    let mut from = stand.angles(Position::H6).unwrap();
    ordered_move(&mut c, &stand, ids, from, Mode::Planned).unwrap();
    for p in [
        Position::CH,
        Position::H3,
        Position::H12,
        Position::H9,
        Position::CB,
    ] {
        let to = stop_ok(&stand, &p.into()).unwrap();
        let legs = ordered_move(&mut c, &stand, ids, to, Mode::Planned).unwrap();
        let made: Vec<Role> = legs.iter().map(|l| l.role).collect();
        let turns = rotation_turns((to.rotation_deg - from.rotation_deg).abs());
        let want: Vec<Role> = steps(turns, to).iter().map(|s| s.0).collect();
        assert_eq!(made, want, "{p:?}");
        from = to;
    }
}
