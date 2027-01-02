//! Driving a simulated stand: torque off after every move and on every
//! failure, no jolt back to an old goal, no move across the seam, and the
//! seam put in the gap.

use std::io;

use super::*;
use crate::stand::feetech::sim::{SimBus, SimServo};
use crate::stand::feetech::{register, ByteStream, Torque};
use crate::stand::geometry::{Direction, Limits, Reading, Role};
use crate::stand::port::SharedSim;

const TILT: u8 = 1;
const ROTATION: u8 = 2;

/// The prototype's bus: tilt on ID 1 at 2048, rotation on ID 2 at `rot`.
use crate::stand::feetech::sim::Fault;

fn sim(rot: u16) -> SharedSim {
    SharedSim::new(SimBus::new(vec![
        SimServo::new(TILT, 2048),
        SimServo::new(ROTATION, rot),
    ]))
}

fn controller(bus: &SharedSim) -> Controller {
    Controller::new(Box::new(bus.clone()))
}

/// A move to `goal` the long way inside limits doesn't matter here: one
/// that doesn't cross the seam.
fn to(goal: u16) -> Move {
    Move {
        goal,
        to_deg: 0.0,
        travel_counts: 0,
        crosses_seam: false,
    }
}

/// The writes sent to `id`, as (address, data).
fn writes(bus: &SharedSim, id: u8) -> Vec<(u8, Vec<u8>)> {
    bus.bus()
        .sent()
        .iter()
        .filter(|p| p[2] == id && p[4] == 0x03)
        .map(|p| (p[5], p[6..p.len() - 1].to_vec()))
        .collect()
}

#[test]
fn a_move_reaches_its_goal_and_ends_with_the_torque_off() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    assert_eq!(c.run(ROTATION, &to(1500), Pace::Turn).unwrap(), 1500);
    assert_eq!(bus.bus().position(ROTATION), Some(1500));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    // The other servo was never driven.
    assert!(writes(&bus, TILT).is_empty());
}

#[test]
fn the_goal_is_set_where_the_servo_stands_before_the_torque_goes_on() {
    // Turned by hand while off, the servo still holds its old goal (2048);
    // switching the torque on first would drive it back there (Vernon
    // 229 on #3031).
    let bus = sim(2048);
    assert!(bus.bus().turn_by_hand(ROTATION, 700));
    let mut c = controller(&bus);
    c.run(ROTATION, &to(900), Pace::Turn).unwrap();
    let w = writes(&bus, ROTATION);
    let goal = |c: u16| (register::GOAL_POSITION, c.to_le_bytes().to_vec());
    let torque = |v: u8| (register::TORQUE_ENABLE, vec![v]);
    // First, as it may have been turned across the seam, it forgets its
    // turns (#3056), its correction (0) written back.
    let lock = |v: u8| (register::LOCK, vec![v]);
    let forget = [
        lock(0),
        torque(register::CENTRE_HERE),
        (register::POSITION_CORRECTION, vec![0, 0]),
        lock(1),
    ];
    assert_eq!(w[..4], forget);
    // Then its speed for the move (#3061: 7 steps, 30°/s), before any goal.
    let speed = (register::GOAL_SPEED, vec![7, 0]);
    assert_eq!(w[4..], [speed, goal(700), torque(1), goal(900), torque(0)]);
}

#[test]
fn a_move_across_the_seam_is_refused_and_nothing_is_sent() {
    let bus = sim(100);
    let mut c = controller(&bus);
    let mv = Move {
        crosses_seam: true,
        ..to(4000)
    };
    assert!(matches!(
        c.run(ROTATION, &mv, Pace::Turn),
        Err(ControlError::CrossesSeam { id: ROTATION })
    ));
    assert!(bus.bus().sent().is_empty());
    assert_eq!(bus.bus().position(ROTATION), Some(100));
}

/// A stream that fails the write numbered `fail_at` (from 1), once.
struct FailOnce {
    inner: SharedSim,
    writes: usize,
    fail_at: usize,
}

impl ByteStream for FailOnce {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writes += 1;
        if self.writes == self.fail_at {
            return Err(io::Error::other("unplugged"));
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

fn failing(bus: &SharedSim, fail_at: usize) -> Controller {
    Controller::new(Box::new(FailOnce {
        inner: bus.clone(),
        writes: 0,
        fail_at,
    }))
}

#[test]
fn a_failure_after_the_torque_went_on_still_switches_it_off() {
    // Packets: read present (1); a fresh controller forgets the turns
    // first (#3056): read the correction (2), unlock (3), recentre (4),
    // write it back (5), lock (6), read present again (7); then goal
    // there (8), torque on (9), the new goal (10): the tenth fails.
    let bus = sim(1000);
    let mut c = failing(&bus, 10);
    assert!(matches!(
        c.run(ROTATION, &to(1500), Pace::Turn),
        Err(ControlError::Bus(_))
    ));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    assert_eq!(bus.bus().position(ROTATION), Some(1000));
}

#[test]
fn dropping_the_controller_switches_off_a_torque_left_on() {
    // The torque-off at the end of the move fails: the move reports it,
    // and the servo is still holding until the controller goes. Which
    // packet that is: a move's last write, on a bus of its own (reads of
    // where it rests once limp follow it).
    let probe_bus = sim(1000);
    let mut probe = controller(&probe_bus);
    probe.run(ROTATION, &to(1500), Pace::Turn).unwrap();
    let packets = probe_bus
        .bus()
        .sent()
        .iter()
        .rposition(|p| p[4] == 0x03)
        .unwrap()
        + 1;
    drop(probe);
    let bus = sim(1000);
    let mut c = failing(&bus, packets);
    assert!(matches!(
        c.run(ROTATION, &to(1500), Pace::Turn),
        Err(ControlError::Bus(_))
    ));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(true));
    drop(c);
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

#[test]
fn release_switches_off_every_servo_driven_even_when_one_fails() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    c.run(TILT, &to(2100), Pace::Turn).unwrap();
    c.run(ROTATION, &to(1100), Pace::Turn).unwrap();
    let mut other = crate::stand::feetech::Bus::new(bus.clone());
    other.set_torque(TILT, Torque::On).unwrap();
    other.set_torque(ROTATION, Torque::On).unwrap();
    bus.bus()
        .queue_fault(crate::stand::feetech::sim::Fault::Drop);
    assert!(c.release().is_err());
    // The first servo's reply was lost (its torque went off all the
    // same); the second was still asked.
    assert_eq!(bus.bus().torque_on(TILT), Some(false));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

#[test]
fn reading_and_scanning_move_nothing() {
    let bus = sim(1234);
    let mut c = controller(&bus);
    assert_eq!(c.read(ROTATION).unwrap(), 1234);
    assert_eq!(c.scan(0..=5).unwrap(), vec![TILT, ROTATION]);
    assert!(bus.bus().sent().iter().all(|p| p[4] != 0x03));
}

#[test]
fn a_reading_past_one_turn_is_refused() {
    let bus = sim(1000);
    assert!(bus.bus().turn_by_hand(ROTATION, 5000));
    let mut c = controller(&bus);
    assert!(matches!(
        c.read(ROTATION),
        Err(ControlError::BadReading {
            id: ROTATION,
            value: 5000
        })
    ));
}

/// A report's count is checked as a read's is (Vernon 386 on #3350):
/// `stand read` takes its count from the report.
#[test]
fn a_report_past_one_turn_is_refused() {
    let bus = sim(1000);
    assert!(bus.bus().turn_by_hand(ROTATION, 5000));
    let mut c = controller(&bus);
    assert!(matches!(
        c.report(ROTATION),
        Err(ControlError::BadReading {
            id: ROTATION,
            value: 5000
        })
    ));
}

/// A rotation servo whose zero is at count `zero`, limits ±150° (the gap
/// is 60° about 180°).
fn rotation(direction: Direction, zero: u16) -> Axis {
    Axis::new(
        Role::Rotation,
        direction,
        zero,
        Limits::new(-150.0, 150.0).unwrap(),
    )
    .unwrap()
}

fn deg(axis: &Axis, raw: u16) -> f64 {
    match axis.reading(raw) {
        Reading::Inside { deg } => deg,
        r => panic!("{raw} reads {r:?}"),
    }
}

#[test]
fn centring_puts_the_seam_in_the_gap_and_keeps_every_angle() {
    for direction in [Direction::Forward, Direction::Reversed] {
        // Zero at 100: the seam (count 0) is 8.8° from rest, inside the
        // limits. The stand stands at +60°.
        let axis = rotation(direction, 100);
        assert!(!axis.seam_in_gap());
        let start = match direction {
            Direction::Forward => 100 + 683,
            Direction::Reversed => 4096 + 100 - 683,
        };
        let bus = sim(start);
        let mut c = controller(&bus);
        let centred = c.centre_seam(ROTATION, &axis).unwrap();
        assert!(centred.seam_in_gap(), "{direction:?}");
        // It now stands at the middle of the limits, read through the
        // new zero, torque off.
        let now = bus.bus().position(ROTATION).unwrap();
        assert!(deg(&centred, now).abs() < 0.1, "{direction:?}");
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
        // The move to the middle went at the turn speed (#3061; 7 steps).
        assert_eq!(bus.bus().last_speed(ROTATION), Some(7), "{direction:?}");
        // Every count is half a turn from the gap's middle (180°) at
        // most: a move anywhere inside the limits now stays off the seam.
        for d in [-150.0, -90.0, 0.0, 90.0, 150.0] {
            let mv = centred.plan(now, d).unwrap();
            assert!(!mv.crosses_seam, "{direction:?} to {d}");
        }
        // And it is kept through power off.
        bus.bus().power_cycle();
        let after = bus.bus().position(ROTATION).unwrap();
        assert!(deg(&centred, after).abs() < 0.1, "{direction:?}");
    }
}

#[test]
fn a_seam_already_in_the_gap_is_left_alone() {
    let axis = rotation(Direction::Forward, 2048);
    assert!(axis.seam_in_gap());
    let bus = sim(2048);
    let mut c = controller(&bus);
    assert_eq!(c.centre_seam(ROTATION, &axis).unwrap(), axis);
    assert!(bus.bus().sent().is_empty());
}

#[test]
fn centring_from_the_gap_moves_nothing() {
    // Zero at 100, limits ±150°: count 100 + 2048 is 180°, in the gap.
    let axis = rotation(Direction::Forward, 100);
    let bus = sim(2148);
    let mut c = controller(&bus);
    match c.centre_seam(ROTATION, &axis) {
        Err(ControlError::Outside {
            id: ROTATION,
            past_high_deg,
            short_of_low_deg,
        }) => {
            assert!((past_high_deg - 30.0).abs() < 0.1, "{past_high_deg}");
            assert!((short_of_low_deg - 30.0).abs() < 0.1, "{short_of_low_deg}");
        }
        other => panic!("{other:?}"),
    }
    assert!(bus.bus().sent().iter().all(|p| p[4] != 0x03));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

#[test]
fn a_controller_not_listed_does_not_open() {
    let info = ControllerInfo {
        port: "sim:99".into(),
        key: crate::stand::port::ControllerKey::Sim(99),
        product: None,
        usb_ids: None,
    };
    assert!(matches!(Controller::open(&info), Err(PortError::NoSim(99))));
}

/// A stream whose servo starts late: the move's goal (the second goal
/// write) reaches the bus only after one poll has gone by, and until
/// then the servo answers "not moving" where it stood, as a real servo
/// can on the first poll after a goal (Vernon 232 on #3034).
struct StartsLate {
    inner: SharedSim,
    goals: usize,
    held: Option<Vec<u8>>,
    since: usize,
}

impl ByteStream for StartsLate {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.held.is_some() && self.since == 1 {
            // One poll (its position and moving flag in one read) has been answered: the
            // servo starts now.
            let goal = self.held.take().unwrap();
            self.inner.write_all(&goal)?;
            self.inner.clear_input()?;
        }
        self.since += 1;
        let goal_write = bytes[4] == 0x03 && bytes[5] == register::GOAL_POSITION;
        if goal_write {
            self.goals += 1;
            if self.goals == 2 {
                // Answered as a write is, with no data, but nothing moves.
                self.held = Some(bytes.to_vec());
                self.since = 0;
                let ping = crate::stand::feetech::packet(bytes[2], 0x01, &[]);
                return self.inner.write_all(&ping);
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

#[test]
fn a_servo_that_starts_late_is_not_taken_for_arrived() {
    let bus = sim(1000);
    let mut c = Controller::new(Box::new(StartsLate {
        inner: bus.clone(),
        goals: 0,
        held: None,
        since: 0,
    }));
    assert_eq!(c.run(ROTATION, &to(1500), Pace::Turn).unwrap(), 1500);
    assert_eq!(bus.bus().position(ROTATION), Some(1500));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

/// A servo turned by hand across the encoder's seam while limp keeps
/// that turn (bench, #3056): driven at once, even to where it stands, it
/// would go most of a turn the long way. The controller has it forget
/// its turns first, keeping its frame to the count.
#[test]
fn a_hand_turn_across_the_seam_never_spins_the_servo() {
    let bus = sim(4092);
    // Up through 4095 to 0, by hand.
    assert!(bus.bus().turn_by_hand_across(ROTATION, 175, 1));
    let mut c = controller(&bus);
    assert_eq!(c.run(ROTATION, &to(200), Pace::Turn).unwrap(), 200);
    let b = bus.bus();
    assert!(
        b.longest_way(ROTATION).unwrap() <= 25,
        "{:?}",
        b.longest_way(ROTATION)
    );
    assert_eq!(b.torque_on(ROTATION), Some(false));
}

/// Without that, the simulated servo spins as the real one did: the
/// check above would catch a controller that drove it straight away.
#[test]
fn the_simulated_servo_spins_after_a_hand_turn_across_the_seam() {
    let bus = sim(4092);
    assert!(bus.bus().turn_by_hand_across(ROTATION, 175, 1));
    let mut raw = Bus::new(bus.clone());
    raw.set_goal_position(ROTATION, 175).unwrap();
    let b = bus.bus();
    assert_eq!(b.longest_way(ROTATION), Some(4096));
    // A goal write switched the torque on by itself.
    assert_eq!(b.torque_on(ROTATION), Some(true));
}

/// Forgetting the turns keeps the frame: the reading after is the
/// reading before, to the count, with any correction already there.
#[test]
fn forgetting_the_turns_keeps_the_reading() {
    let bus = sim(1234);
    let mut c = controller(&bus);
    // A correction already there, from an earlier recentre.
    let axis = Axis::new(
        Role::Rotation,
        Direction::Forward,
        2048,
        Limits::new(-90.0, 90.0).unwrap(),
    )
    .unwrap();
    c.recentre(ROTATION, &axis).unwrap();
    assert!(bus.bus().turn_by_hand_across(ROTATION, 3000, -1));
    let mut raw = Bus::new(bus.clone());
    let correction = raw.position_correction(ROTATION).unwrap();
    raw.forget_turns(ROTATION, correction).unwrap();
    assert_eq!(bus.bus().position(ROTATION), Some(3000));
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    raw.set_goal_position(ROTATION, 3000).unwrap();
    assert_eq!(bus.bus().longest_way(ROTATION), Some(0));
}

/// A servo this controller left where it reads (within a settle) isn't
/// made to forget anything: no EPROM write per move in a test.
#[test]
fn a_servo_left_untouched_is_driven_without_an_eprom_write() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    c.run(ROTATION, &to(1500), Pace::Turn).unwrap();
    // Settled three counts after its torque went off: LEFT_COUNTS, the
    // most a settle is taken to be (Norm 164).
    assert!(bus.bus().turn_by_hand(ROTATION, 1500 + LEFT_COUNTS));
    let before = writes(&bus, ROTATION).len();
    c.run(ROTATION, &to(1800), Pace::Turn).unwrap();
    let after = &writes(&bus, ROTATION)[before..];
    assert!(after.iter().all(|w| w.0 != register::LOCK), "{after:?}");
}

/// Nudged by hand across the seam, three counts from where the
/// controller left it: in plain counts that is far, so it forgets its
/// turns first and goes the short way.
#[test]
fn a_nudge_across_the_seam_is_forgotten_first() {
    let bus = sim(4090);
    let mut c = controller(&bus);
    c.run(ROTATION, &to(4094), Pace::Turn).unwrap();
    assert!(bus.bus().turn_by_hand_across(ROTATION, 1, 1));
    let before = writes(&bus, ROTATION).len();
    c.run(ROTATION, &to(10), Pace::Turn).unwrap();
    assert!(writes(&bus, ROTATION)[before..]
        .iter()
        .any(|w| w.0 == register::LOCK));
    assert!(bus.bus().longest_way(ROTATION).unwrap() <= 10);
}

/// A stand hand-turned across the seam, ready for a forget: the
/// rotation servo recentred once (a correction to keep), then turned by
/// hand to 3000.
fn turned_across_after_a_recentre() -> (SharedSim, Controller) {
    let bus = sim(1234);
    let mut c = controller(&bus);
    let axis = Axis::new(
        Role::Rotation,
        Direction::Forward,
        2048,
        Limits::new(-90.0, 90.0).unwrap(),
    )
    .unwrap();
    c.recentre(ROTATION, &axis).unwrap();
    assert!(bus.bus().turn_by_hand_across(ROTATION, 3000, -1));
    let fresh = controller(&bus);
    (bus, fresh)
}

/// Queue `faults` on the sim's next replies, after `skip` good ones.
fn faults_after(bus: &SharedSim, skip: usize, faults: &[Fault]) {
    for _ in 0..skip {
        bus.bus().queue_fault(Fault::Noise(vec![]));
    }
    for f in faults {
        bus.bus().queue_fault(f.clone());
    }
}

/// One try at forgetting the turns, its write-back lost on the way:
/// the unlock, the recentre, the write-back unheard, the lock; `tries`
/// times.
fn write_back_lost(tries: usize) -> Vec<Fault> {
    let one = [
        Fault::Noise(vec![]),
        Fault::Noise(vec![]),
        Fault::Unheard,
        Fault::Noise(vec![]),
    ];
    (0..tries).flat_map(|_| one.clone()).collect()
}

/// One try, the recentre's reply lost: the unlock, the recentre's reply
/// dropped, the write-back, the lock; `tries` times.
fn recentre_reply_lost(tries: usize) -> Vec<Fault> {
    let one = [
        Fault::Noise(vec![]),
        Fault::Drop,
        Fault::Noise(vec![]),
        Fault::Noise(vec![]),
    ];
    (0..tries).flat_map(|_| one.clone()).collect()
}

/// The recentre's reply lost on every try while a servo forgets its
/// turns: the move fails, but the old correction was written back each
/// time, so the reading is the one from before, to the count, and the
/// next move goes where its zero says (Norm 174 on #3052).
#[test]
fn a_lost_reply_while_forgetting_keeps_the_frame() {
    let (bus, mut c) = turned_across_after_a_recentre();
    // One try on the bus itself: written back though the recentre's
    // reply was lost.
    let mut raw = Bus::new(bus.clone());
    let correction = raw.position_correction(ROTATION).unwrap();
    faults_after(&bus, 1, &[Fault::Drop]);
    assert!(raw.forget_turns(ROTATION, correction).is_err());
    assert_eq!(bus.bus().position(ROTATION), Some(3000), "one try");
    // That try cleared the turn: cross the seam again.
    assert!(bus.bus().turn_by_hand_across(ROTATION, 3000, -1));
    // The present read and the correction read, then three tries.
    faults_after(&bus, 2, &recentre_reply_lost(3));
    assert!(c.run(ROTATION, &to(3100), Pace::Turn).is_err());
    assert_eq!(
        bus.bus().position(ROTATION),
        Some(3000),
        "written back at once"
    );
    // From 3000 in the old frame, 100 counts; from the recentre's, 1052.
    c.run(ROTATION, &to(3100), Pace::Turn).unwrap();
    assert_eq!(bus.bus().longest_way(ROTATION), Some(100), "the frame kept");
}

/// One write-back lost in a test: the forget is tried again at once, so
/// the move goes on, and a controller opened after this one closes (the
/// next test) finds the old frame (Vernon 244 on #3052).
#[test]
fn a_write_back_lost_once_is_tried_again_before_the_controller_closes() {
    let (bus, mut c) = turned_across_after_a_recentre();
    faults_after(&bus, 2, &write_back_lost(1));
    c.run(ROTATION, &to(3100), Pace::Turn).unwrap();
    assert_eq!(bus.bus().longest_way(ROTATION), Some(100), "the frame kept");
    drop(c);
    assert!(bus.bus().turn_by_hand(ROTATION, 3000));
    let mut next = controller(&bus);
    next.run(ROTATION, &to(2900), Pace::Turn).unwrap();
    assert_eq!(bus.bus().longest_way(ROTATION), Some(100), "still kept");
}

/// The write-back lost on every try: the next move writes the
/// correction kept from before, not the recentre's it would read then.
#[test]
fn a_lost_write_back_keeps_the_frame() {
    let (bus, mut c) = turned_across_after_a_recentre();
    faults_after(&bus, 2, &write_back_lost(3));
    assert!(c.run(ROTATION, &to(3100), Pace::Turn).is_err());
    assert_ne!(
        bus.bus().position(ROTATION),
        Some(3000),
        "the frame shifted"
    );
    // From 3000 in the old frame, 100 counts; from the recentre's, 1052.
    c.run(ROTATION, &to(3100), Pace::Turn).unwrap();
    assert_eq!(
        bus.bus().longest_way(ROTATION),
        Some(100),
        "the frame put back"
    );
}

/// With the write-back lost on every try, a Set Up recentre puts the
/// old frame back before it moves the zero.
#[test]
fn a_recentre_after_an_unfinished_forget_keeps_the_frame() {
    let (bus, mut c) = turned_across_after_a_recentre();
    faults_after(&bus, 2, &write_back_lost(3));
    assert!(c.run(ROTATION, &to(3100), Pace::Turn).is_err());
    let axis = Axis::new(
        Role::Rotation,
        Direction::Forward,
        2048,
        Limits::new(-90.0, 90.0).unwrap(),
    )
    .unwrap();
    let moved = c.recentre(ROTATION, &axis).unwrap();
    // The zero moves by the shift from the old frame's 3000 to the middle.
    assert_eq!(moved, axis.recentred(3000, 2048));
}

/// A servo left near the middle (a rest pose with the seam centred in
/// its gap), turned by hand, whose forget didn't finish: the recentre
/// makes it read 2048, within a settle of where it was left, yet the
/// next move still writes
/// the kept correction back first and moves the short way (Vernon 244
/// on #3052).
#[test]
fn an_unfinished_forget_near_the_middle_is_still_finished() {
    let (bus, mut c) = turned_across_after_a_recentre();
    // A first move, forgotten cleanly, leaves it at 2049.
    c.run(ROTATION, &to(2049), Pace::Turn).unwrap();
    let mut raw = Bus::new(bus.clone());
    let frame = raw.position_correction(ROTATION).unwrap();
    // Turned by hand across the seam to 2100: it must forget.
    assert!(bus.bus().turn_by_hand_across(ROTATION, 2100, -1));
    // The forget never finishes: the recentre lands (2048, a count
    // from where it was left), the write-back never does.
    faults_after(&bus, 2, &write_back_lost(3));
    assert!(c.run(ROTATION, &to(2149), Pace::Turn).is_err());
    assert_eq!(
        bus.bus().position(ROTATION),
        Some(2048),
        "the recentre's frame"
    );
    // The next move writes the old correction back first.
    c.run(ROTATION, &to(2149), Pace::Turn).unwrap();
    assert_eq!(
        raw.position_correction(ROTATION).unwrap(),
        frame,
        "the old frame"
    );
    assert_eq!(bus.bus().position(ROTATION), Some(2149));
}

/// The replies a clean move of the rotation servo from 1000 to 1500 gets
/// on a fresh controller: one per packet.
fn replies_in_a_move() -> usize {
    let bus = sim(1000);
    let mut c = controller(&bus);
    c.run(ROTATION, &to(1500), Pace::Turn).unwrap();
    let n = bus.bus().sent().len();
    n
}

/// One missed or garbled reply anywhere in a move doesn't end it (#3059):
/// whichever reply it is, the move reaches its goal, its torque off.
#[test]
fn one_lost_reply_anywhere_in_a_move_does_not_end_it() {
    let replies = replies_in_a_move();
    assert!(replies > 10, "{replies}");
    // No reply, a garbled one, a lost instruction, a reply signed by
    // another ID, no header in the bytes, and a header whose length fits
    // no reply here (5): every kind `reply_lost` names.
    for fault in [
        Fault::Drop,
        Fault::BadChecksum,
        Fault::Unheard,
        Fault::SignAs(7),
        Fault::Noise(vec![0x55; 70]),
        Fault::Noise(vec![0xFF, 0xFF, ROTATION, 5]),
    ] {
        for skip in 0..replies {
            let bus = sim(1000);
            let mut c = controller(&bus);
            faults_after(&bus, skip, std::slice::from_ref(&fault));
            let end = c.run(ROTATION, &to(1500), Pace::Turn);
            assert_eq!(end.ok(), Some(1500), "{fault:?} at reply {skip}");
            let b = bus.bus();
            assert_eq!(b.position(ROTATION), Some(1500), "{fault:?} at {skip}");
            assert_eq!(b.torque_on(ROTATION), Some(false), "{fault:?} at {skip}");
        }
    }
}

/// A servo that stops answering still ends the move: after
/// [`REPLY_TRIES`] missed replies in a row to one command it fails, its
/// torque off, and no command is tried for ever.
#[test]
fn replies_lost_every_try_end_the_move_with_the_torque_off() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    // The first command, the read of where it is, loses every reply.
    let tries = usize::try_from(REPLY_TRIES).unwrap();
    faults_after(&bus, 0, &vec![Fault::Drop; tries]);
    assert!(matches!(
        c.run(ROTATION, &to(1500), Pace::Turn),
        Err(ControlError::Bus(feetech::Error::NoReply))
    ));
    assert_eq!(
        bus.bus().sent().len(),
        tries + 1,
        "the reads, then torque off"
    );
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    assert_eq!(bus.bus().position(ROTATION), Some(1000));
}

/// A servo that sags once limp (a tilt under a watch head, #3059) is
/// left where it rests: the move gives that count, and the next move
/// doesn't make it forget its turns, so no EPROM write each move (Norm
/// 174 on #3052).
#[test]
fn a_servo_that_sags_once_limp_is_left_where_it_rests() {
    // At once, and over several reads (3 counts a read): the count it
    // rests on is read once two readings agree (Vernon 257).
    for per_read in [0, 3] {
        let bus = sim(1000);
        bus.bus().set_sag(TILT, -10, per_read);
        let mut c = controller(&bus);
        assert_eq!(
            c.run(TILT, &to(2100), Pace::Turn).unwrap(),
            2090,
            "{per_read}"
        );
        assert_eq!(bus.bus().position(TILT), Some(2090));
        let before = writes(&bus, TILT).len();
        assert_eq!(
            c.run(TILT, &to(2200), Pace::Turn).unwrap(),
            2190,
            "{per_read}"
        );
        let after = &writes(&bus, TILT)[before..];
        assert!(after.iter().all(|w| w.0 != register::LOCK), "{after:?}");
        assert_eq!(bus.bus().torque_on(TILT), Some(false));
    }
}

/// Phase bytes (the ST table, address 18): bit 2 the fine speed unit,
/// bit 3 a speed of 0 is the top speed.
const COARSE_ZERO_TOP: u8 = 0x08;
const FINE_ZERO_TOP: u8 = 0x0C;
const COARSE_ZERO_STOPS: u8 = 0x00;

/// A turn goes at [`TURN_DEG_PER_S`] in the unit the servo's phase sets
/// (#3061): 30°/s is 341.3 counts/s, so 7 steps of 50 counts/s or 341
/// of 1. A move made with no speed written reads 0 here (a version that
/// leaves the speed alone), and one that takes the unit as fixed fails
/// one of the two.
#[test]
fn a_turn_goes_at_the_turn_speed_in_the_unit_the_phase_sets() {
    for (phase, want) in [
        (COARSE_ZERO_TOP, 7),
        (FINE_ZERO_TOP, 341),
        (COARSE_ZERO_STOPS, 7),
    ] {
        let bus = sim(1000);
        bus.bus().set_phase(ROTATION, phase);
        let mut c = controller(&bus);
        assert_eq!(c.run(ROTATION, &to(1500), Pace::Turn).unwrap(), 1500);
        assert_eq!(bus.bus().last_speed(ROTATION), Some(want), "{phase:#x}");
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    }
}

/// The top speed is 0 where the phase says so, and the register's top
/// where 0 would stop the servo, which then still arrives.
#[test]
fn a_top_speed_move_writes_what_the_phase_makes_the_top() {
    for (phase, want) in [
        (COARSE_ZERO_TOP, 0),
        (FINE_ZERO_TOP, 0),
        (COARSE_ZERO_STOPS, 0x7FFF),
    ] {
        let bus = sim(1000);
        bus.bus().set_phase(ROTATION, phase);
        let mut c = controller(&bus);
        assert_eq!(
            c.run(ROTATION, &to(1500), Pace::Top).unwrap(),
            1500,
            "{phase:#x}"
        );
        assert_eq!(bus.bus().last_speed(ROTATION), Some(want), "{phase:#x}");
    }
}

/// The servo keeps the last speed written until power off, so each move
/// writes its own: a jog after a turn goes at the top speed, a turn after
/// a jog at the turn speed, and a turn after a power cycle (which puts
/// the speed back to 0) at the turn speed. A version that writes the
/// speed once per controller fails.
#[test]
fn each_move_writes_its_own_speed() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    c.run(ROTATION, &to(1500), Pace::Turn).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(7));
    c.run(ROTATION, &to(1600), Pace::Top).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(0));
    c.run(ROTATION, &to(1700), Pace::Turn).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(7));
    bus.bus().power_cycle();
    c.run(ROTATION, &to(1800), Pace::Turn).unwrap();
    assert_eq!(bus.bus().last_speed(ROTATION), Some(7));
}

/// The speed is written before the goal, so the move goes at it from its
/// start; a lost reply to the speed write is sent again, as a write of
/// the same speed does the same twice.
#[test]
fn the_speed_is_written_before_the_goal_and_sent_again_when_its_reply_is_lost() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    c.run(ROTATION, &to(1500), Pace::Turn).unwrap();
    let w = writes(&bus, ROTATION);
    let speed_at = w.iter().position(|w| w.0 == register::GOAL_SPEED).unwrap();
    let goal_at = w
        .iter()
        .rposition(|w| w == &(register::GOAL_POSITION, 1500u16.to_le_bytes().to_vec()))
        .unwrap();
    assert!(speed_at < goal_at, "{w:?}");
    assert_eq!(w[speed_at].1, 7u16.to_le_bytes().to_vec());

    // After a move at the top speed, left where it was left: the read
    // of where it is, the phase read, then the speed write.
    let bus = sim(1000);
    let mut c = controller(&bus);
    c.run(ROTATION, &to(1500), Pace::Top).unwrap();
    let sent = bus.bus().sent().len();
    faults_after(&bus, 2, &[Fault::Drop]);
    assert_eq!(c.run(ROTATION, &to(1600), Pace::Turn).unwrap(), 1600);
    let speed_writes = bus.bus().sent()[sent..]
        .iter()
        .filter(|p| p[4] == 0x03 && p[5] == register::GOAL_SPEED)
        .count();
    assert_eq!(speed_writes, 2);
    assert_eq!(bus.bus().last_speed(ROTATION), Some(7));
}

/// How long a move may take here, and how long a test waits for what
/// another thread does: a busy machine has taken over 10 s. The wait is the
/// shorter, so a move that its limit ends is never taken for one stopped.
const LONG_LIMIT: Duration = Duration::from_secs(120);
const LONG_WAIT: Duration = Duration::from_secs(60);

/// Where a [`crawling`] servo is sent: over 3 s off, so that a test acts
/// well before it is there.
const FAR: u16 = 3000;

/// Waits until `done`, or fails with `what`.
fn until(what: &str, done: impl Fn() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(began.elapsed() < LONG_WAIT, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// How many goals the rotation was sent: where it stands, the move's, where
/// it holds, the move's again.
fn goals(bus: &SharedSim) -> usize {
    (writes(bus, ROTATION).iter())
        .filter(|w| w.0 == register::GOAL_POSITION)
        .count()
}

/// A crawling servo on its way, its controller watching `window`: the
/// thread that moves it gives where it ended. It gets on by over 1° at each
/// check, so no check that comes late makes it a stall.
fn crawling(
    window: &'static Window,
    stop: &Arc<AtomicBool>,
) -> (SharedSim, std::thread::JoinHandle<Result<u16>>) {
    let bus = sim(1000);
    bus.bus().set_crawl(ROTATION, 12);
    let mut c = controller(&bus);
    c.window = window;
    c.limit = LONG_LIMIT;
    c.stop_on(Some(Arc::clone(stop)));
    let moves = std::thread::spawn(move || c.run_arriving(ROTATION, &to(FAR), Pace::Turn));
    until("never moved", || bus.bus().position(ROTATION) != Some(1000));
    (bus, moves)
}

fn a_window() -> &'static Window {
    Box::leak(Box::default())
}

/// #3536: a window that doesn't answer for longer than a frame may take:
/// the servo holds where it is, its torque on, and once the window
/// answers it goes on and arrives. A stop meanwhile stops it at once.
#[test]
fn a_move_holds_while_the_window_cannot_hear_esc() {
    use crate::stand::window::UNANSWERED;
    for stopped in [false, true] {
        let (window, stop) = (a_window(), Arc::new(AtomicBool::new(false)));
        let (bus, moves) = crawling(window, &stop);
        let at = || bus.bus().position(ROTATION).unwrap();
        let began = Instant::now();
        window.frame_begins();
        until("never held", || goals(&bus) == 3);
        // The window counts whole milliseconds.
        let ordinary = UNANSWERED - Duration::from_millis(1);
        assert!(began.elapsed() >= ordinary, "an ordinary frame held it");
        let held = at();
        assert!(held < FAR, "there before it was to hold: {held}");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(at(), held, "it holds");
        assert_eq!(bus.bus().torque_on(ROTATION), Some(true));
        stop.store(stopped, Ordering::Relaxed);
        if stopped {
            let e = moves.join().unwrap().unwrap_err();
            assert!(matches!(e, ControlError::Stopped { id: ROTATION }), "{e:?}");
            assert_eq!(at(), held, "stopped where it held");
        } else {
            // A single freeze of 5 s in all.
            std::thread::sleep(Duration::from_secs(5) - UNANSWERED - Duration::from_millis(500));
            assert_eq!(at(), held, "it holds");
            bus.bus().set_crawl(ROTATION, 500);
            window.frame_ends();
            let noted = window.take_held().expect("noted for the log");
            assert!(noted > Duration::from_secs(4), "{noted:?}");
            assert_eq!(moves.join().unwrap().unwrap(), FAR);
        }
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    }
}

/// #3536: an Esc heard while the app is busy takes the torque off at
/// once, and the move ends only when the E-STOP has run. Nothing starts
/// meanwhile.
#[test]
fn an_esc_heard_stops_a_move_before_the_e_stop_runs() {
    let (window, stop) = (a_window(), Arc::new(AtomicBool::new(false)));
    let (bus, moves) = crawling(window, &stop);
    let at = || bus.bus().position(ROTATION).unwrap();
    window.esc_heard();
    until("torque on", || bus.bus().torque_on(ROTATION) == Some(false));
    let stopped = at();
    assert!(stopped < FAR);
    std::thread::sleep(Duration::from_millis(500));
    assert!(!moves.is_finished(), "it ends once the E-STOP has run");
    stop.store(true, Ordering::Relaxed);
    window.esc_taken();
    let e = moves.join().unwrap().unwrap_err();
    assert!(matches!(e, ControlError::Stopped { id: ROTATION }), "{e:?}");
    assert_eq!(at(), stopped);
}

/// #3536: no servo starts, its torque going on, while the window can't
/// hear Esc or an Esc heard waits; the first goes on once it answers.
#[test]
fn no_move_starts_while_the_window_cannot_hear_esc() {
    use crate::stand::window::UNANSWERED;
    for esc in [false, true] {
        let window = a_window();
        let bus = sim(1000);
        let mut c = controller(&bus);
        c.window = window;
        window.frame_begins();
        std::thread::sleep(UNANSWERED + Duration::from_millis(20));
        if esc {
            window.esc_heard();
        }
        let moves = std::thread::spawn(move || c.run_arriving(ROTATION, &to(2000), Pace::Turn));
        // The Esc is heard once its torque is sent off.
        until("the Esc isn't heard", || {
            !esc || !writes(&bus, ROTATION).is_empty()
        });
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(bus.bus().position(ROTATION), Some(1000));
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
        window.frame_ends();
        window.esc_taken();
        assert_eq!(moves.join().unwrap().is_err(), esc);
    }
}

/// #3536: a computer that takes 0.4 s over every redraw, with no rest
/// between, slows no turn: nothing holds.
#[test]
fn a_window_slow_at_every_redraw_holds_nothing() {
    let (window, stop) = (a_window(), Arc::new(AtomicBool::new(false)));
    let (bus, moves) = crawling(window, &stop);
    bus.bus().set_crawl(ROTATION, 24);
    while !moves.is_finished() {
        let began = Instant::now();
        window.frame_begins();
        std::thread::sleep(Duration::from_millis(400));
        // A busy machine can make a redraw longer than that.
        let waits = window.unanswered();
        assert!(!waits || began.elapsed() >= Duration::from_millis(749));
        window.frame_ends();
    }
    assert_eq!(moves.join().unwrap().unwrap(), FAR);
}

/// A stream that meddles once: the next torque-off fails when `fail` is
/// set, and an Esc is heard by `heard` as the first goal is written, just
/// before the torque goes on.
struct Meddles {
    inner: SharedSim,
    fail: Arc<AtomicBool>,
    heard: Option<&'static Window>,
}

impl ByteStream for Meddles {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let write = |r: u8| bytes[4] == 0x03 && bytes[5] == r;
        if write(register::TORQUE_ENABLE)
            && bytes[6] == 0
            && self.fail.swap(false, Ordering::SeqCst)
        {
            return Err(io::Error::other("the write failed"));
        }
        if write(register::GOAL_POSITION) {
            if let Some(w) = self.heard.take() {
                w.esc_heard();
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

/// Vernon 416: the write that takes the torque off at an Esc fails, the
/// app still busy: it is tried again at once, not when the app is free.
#[test]
fn a_torque_off_that_fails_at_esc_is_tried_again_at_once() {
    let (window, stop) = (a_window(), Arc::new(AtomicBool::new(false)));
    let bus = sim(1000);
    bus.bus().set_crawl(ROTATION, 12);
    let fail = Arc::new(AtomicBool::new(false));
    let mut c = Controller::new(Box::new(Meddles {
        inner: bus.clone(),
        fail: Arc::clone(&fail),
        heard: None,
    }));
    c.window = window;
    c.limit = LONG_LIMIT;
    c.stop_on(Some(Arc::clone(&stop)));
    let moves = std::thread::spawn(move || c.run_arriving(ROTATION, &to(2000), Pace::Turn));
    until("never moved", || bus.bus().position(ROTATION) > Some(1000));
    fail.store(true, Ordering::SeqCst);
    window.esc_heard();
    until("torque on", || bus.bus().torque_on(ROTATION) == Some(false));
    assert!(!fail.load(Ordering::SeqCst), "the first one failed");
    assert!(!moves.is_finished());
    stop.store(true, Ordering::Relaxed);
    window.esc_taken();
    let e = moves.join().unwrap().unwrap_err();
    assert!(matches!(e, ControlError::Stopped { id: ROTATION }), "{e:?}");
}

/// Vernon 416: an Esc heard while the move is made ready, after the
/// first look for one: the torque never goes on.
#[test]
fn an_esc_heard_just_before_the_torque_goes_on_moves_nothing() {
    let (window, stop) = (a_window(), Arc::new(AtomicBool::new(false)));
    let bus = sim(1000);
    bus.bus().set_crawl(ROTATION, 10);
    let mut c = Controller::new(Box::new(Meddles {
        inner: bus.clone(),
        fail: Arc::default(),
        heard: Some(window),
    }));
    c.window = window;
    c.stop_on(Some(Arc::clone(&stop)));
    c.limit = Duration::from_millis(200);
    // No E-STOP ever runs: the wait for it ends by itself.
    let e = c.run_arriving(ROTATION, &to(2000), Pace::Turn).unwrap_err();
    assert!(matches!(e, ControlError::Stopped { id: ROTATION }), "{e:?}");
    assert_eq!(bus.bus().position(ROTATION), Some(1000));
}

/// Vernon 416: a stand let go sets its stop and waits for its thread, and
/// may do so on the window's own thread: a move waiting for the window,
/// or for the E-STOP, ends at the stop, the window still busy.
#[test]
fn a_stop_ends_every_wait_while_the_window_is_busy() {
    use crate::stand::window::UNANSWERED;
    for (esc, moving) in [(false, false), (true, false), (true, true)] {
        let (window, stop) = (a_window(), Arc::new(AtomicBool::new(false)));
        let moves = if moving {
            let (_, moves) = crawling(window, &stop);
            window.esc_heard();
            moves
        } else {
            window.frame_begins();
            std::thread::sleep(UNANSWERED + Duration::from_millis(20));
            if esc {
                window.esc_heard();
            }
            let mut c = controller(&sim(1000));
            c.window = window;
            c.limit = LONG_LIMIT;
            c.stop_on(Some(Arc::clone(&stop)));
            std::thread::spawn(move || c.run_arriving(ROTATION, &to(2000), Pace::Turn))
        };
        std::thread::sleep(Duration::from_millis(200));
        assert!(!moves.is_finished(), "it waits");
        stop.store(true, Ordering::Relaxed);
        let set = Instant::now();
        let e = moves.join().unwrap().unwrap_err();
        assert!(matches!(e, ControlError::Stopped { id: ROTATION }), "{e:?}");
        assert!(set.elapsed() < LONG_WAIT, "{esc} {moving}");
    }
}

/// A window busy from the moment the move's goal is written, on the
/// controller's own thread, so that no other thread's speed counts. With
/// `hold`, it answers again at the first check once the servo has held that
/// long; from the second check after that the servo gains over 1° at each.
struct BusyWindow {
    inner: SharedSim,
    window: &'static Window,
    hold: Option<Duration>,
    /// When each goal was written: where the servo stands, the move's, where
    /// it holds, the move's again.
    goals: Arc<Mutex<Vec<Instant>>>,
}

impl ByteStream for BusyWindow {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let goal_write = bytes[4] == 0x03 && bytes[5] == register::GOAL_POSITION;
        let written = self.goals.lock().unwrap().len();
        if goal_write {
            self.goals.lock().unwrap().push(Instant::now());
            if written == 1 {
                self.window.frame_begins();
            }
        } else if written == 3 {
            let held = self.goals.lock().unwrap()[2].elapsed();
            if self.hold.is_some_and(|hold| held >= hold) {
                self.window.frame_ends();
            }
        }
        self.inner.write_all(bytes)?;
        if written == 4 {
            self.inner.bus().set_crawl(ROTATION, 15);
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

/// Vernon 416: a window that never answers ends the move at the limit,
/// its torque off, whether it held part way or hadn't begun.
#[test]
fn a_hold_ends_at_the_limit() {
    use crate::stand::window::UNANSWERED;
    for busy_first in [false, true] {
        let (window, bus) = (a_window(), sim(1000));
        let goals: Arc<Mutex<Vec<Instant>>> = Arc::default();
        // Never there before it holds: at most 38 checks in 750 ms.
        bus.bus().set_crawl(ROTATION, 15);
        let mut c = match busy_first {
            true => controller(&bus),
            false => Controller::new(Box::new(BusyWindow {
                inner: bus.clone(),
                window,
                hold: None,
                goals: Arc::clone(&goals),
            })),
        };
        c.window = window;
        c.limit = Duration::from_secs(2);
        if busy_first {
            window.frame_begins();
            std::thread::sleep(UNANSWERED);
        }
        let e = c.run_arriving(ROTATION, &to(2000), Pace::Turn).unwrap_err();
        assert!(
            matches!(e, ControlError::NotArrived { id: ROTATION }),
            "{e:?}"
        );
        let at = bus.bus().position(ROTATION).unwrap();
        assert!(at < 2000 && (at > 1000) != busy_first, "{at}");
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
        // The limit is the hold's own, not from when the move began.
        let holds = goals.lock().unwrap().get(2).copied();
        assert!(holds.is_none_or(|t| t.elapsed() > Duration::from_secs(2)));
        assert_eq!(holds.is_none(), busy_first);
    }
}

/// A hold shorter than the limit doesn't count toward it (Vernon 416): the
/// servo moves for at least 750 ms and holds for all but 500 ms of the
/// limit, more than the limit in all, and still arrives. A machine so slow
/// that the way or the hold alone took the limit shows nothing, and is
/// given twice as long.
#[test]
fn a_hold_shorter_than_the_limit_does_not_count_toward_it() {
    for limit in [3, 6, 12, 24].map(Duration::from_secs) {
        let (window, bus) = (a_window(), sim(1000));
        bus.bus().set_crawl(ROTATION, 15);
        let goals = Arc::default();
        let mut c = Controller::new(Box::new(BusyWindow {
            inner: bus.clone(),
            window,
            hold: Some(limit - Duration::from_millis(500)),
            goals: Arc::clone(&goals),
        }));
        c.window = window;
        c.limit = limit;
        let arrived = c.run_arriving(ROTATION, &to(2000), Pace::Turn);
        let ended = Instant::now();
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
        let goals = goals.lock().unwrap().clone();
        let (sent, holds) = (goals[1], goals[2]);
        let goes_on = goals.get(3).copied().unwrap_or(ended);
        let held = goes_on - holds;
        let moved = (ended - sent) - held;
        match arrived {
            Ok(at) => {
                assert_eq!(at, 2000);
                assert!(held + moved > limit, "{held:?} and {moved:?}");
                return;
            }
            Err(e) => {
                let near = limit - Duration::from_millis(100);
                assert!(held > near || moved > near, "{e:?}: {held:?}, {moved:?}");
            }
        }
    }
    panic!("too slow a machine to tell");
}

/// [`StartsLate`] for the `after`th goal written and no other.
struct LateAfter {
    late: StartsLate,
    after: usize,
}

impl ByteStream for LateAfter {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let goal_write = bytes[4] == 0x03 && bytes[5] == register::GOAL_POSITION;
        if goal_write && self.after > 0 {
            self.after -= 1;
            return self.late.inner.write_all(bytes);
        }
        self.late.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.late.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.late.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.late.set_reply_wait(wait)
    }
}

/// Vernon 416: a servo that starts late as it goes on after a hold isn't
/// taken for arrived where it held.
#[test]
fn a_servo_that_goes_on_late_after_a_hold_is_not_taken_for_arrived() {
    use crate::stand::window::UNANSWERED;
    let window = a_window();
    let bus = sim(1000);
    bus.bus().set_crawl(ROTATION, 10);
    let mut c = Controller::new(Box::new(LateAfter {
        late: StartsLate {
            inner: bus.clone(),
            goals: 1,
            held: None,
            since: 0,
        },
        // Where it stands, the move's goal, where it holds.
        after: 3,
    }));
    c.window = window;
    window.frame_begins();
    let moves = std::thread::spawn(move || c.run_arriving(ROTATION, &to(2000), Pace::Turn));
    std::thread::sleep(UNANSWERED + Duration::from_millis(300));
    assert!(bus.bus().position(ROTATION) < Some(2000), "it held");
    window.frame_ends();
    assert_eq!(moves.join().unwrap().unwrap(), 2000);
}

/// Where a servo reads, and whether it says it moves, `s` seconds after
/// it was sent to its goal.
type Way = Box<dyn Fn(f64) -> (u16, bool) + Send>;
/// One with nothing of its own.
type AtTime = fn(f64) -> (u16, bool);

/// A stream to a stand whose servo on `id` takes its time to a goal, on
/// its `way` there, where the simulated one is there at once. Torque off,
/// it stays where it is.
pub(in crate::stand) struct OnItsWay {
    pub(in crate::stand) inner: SharedSim,
    pub(in crate::stand) id: u8,
    pub(in crate::stand) way: Way,
    pub(in crate::stand) sent: Option<Instant>,
}

impl ByteStream for OnItsWay {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let ours = bytes[2] == self.id;
        let write = (ours && bytes[4] == 0x03).then(|| (bytes[5], &bytes[6..bytes.len() - 1]));
        let was = self.inner.bus().position(self.id).unwrap();
        if let (true, Some(sent)) = (ours, self.sent) {
            let (at, moving) = (self.way)(sent.elapsed().as_secs_f64());
            let mut b = self.inner.bus();
            b.set_registers(self.id, register::PRESENT_POSITION, &at.to_le_bytes());
            b.set_registers(self.id, register::MOVING, &[u8::from(moving)]);
        }
        match write {
            Some((register::GOAL_POSITION, to)) if to != was.to_le_bytes() => {
                self.sent = Some(Instant::now());
            }
            Some((register::TORQUE_ENABLE, [0])) => self.sent = None,
            _ => {}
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

/// The rotation, reading 1000, sent to `goal` on its `way`: how the move
/// ended, how long it took, s, and its [`checked_s`].
fn sent_on(goal: u16, way: Way) -> (Result<u16>, f64, f64) {
    moved_on(goal, way, Controller::run_arriving)
}

/// How [`Controller::run`] and [`Controller::run_arriving`] are called.
type Run = fn(&mut Controller, u8, &Move, Pace) -> Result<u16>;

/// The time `bus` has seen pass, s: its rotation's checks so far,
/// [`ARRIVAL_POLL`] apart. Each check comes no sooner than that after the
/// one before, so however late a busy machine makes them, this is never
/// more than the time that passed.
fn checked_s(bus: &SharedSim) -> f64 {
    let check = |p: &&Vec<u8>| p[2] == ROTATION && p[4..6] == [0x02, register::PRESENT_POSITION];
    let checks = bus.bus().sent().iter().filter(check).count();
    checks as f64 * ARRIVAL_POLL.as_secs_f64()
}

/// [`sent_on`], moved by `run`.
fn moved_on(goal: u16, way: Way, run: Run) -> (Result<u16>, f64, f64) {
    let bus = sim(1000);
    let mut c = Controller::new(Box::new(OnItsWay {
        inner: bus.clone(),
        id: ROTATION,
        way,
        sent: None,
    }));
    let began = Instant::now();
    let end = run(&mut c, ROTATION, &to(goal), Pace::Turn);
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    (end, began.elapsed().as_secs_f64(), checked_s(&bus))
}

/// `degrees` on from 1000 counts, up.
fn on(degrees: f64) -> u16 {
    1000 + geometry::counts_of(degrees).round() as u16
}

/// Norm 262's ruling on #3142, tests 1 to 3: a servo that gains less than
/// 1° toward its goal in 1 s has stalled, though it says it moves: the
/// move fails and its torque goes off then, not at 30 s.
#[test]
fn a_move_that_stalls_ends_within_a_second_and_a_half() {
    let ways: [(&str, AtTime, u16); 5] = [
        ("never starts", |_| (1000, true), 1000),
        ("blocked", |s| (on((30.0 * s).min(10.0)), true), on(10.0)),
        (
            "pushed back",
            |s| (on((30.0 * s).min(10.0) - (5.0 * s).min(8.0)), true),
            0,
        ),
        ("creeps", |s| (on(0.5 * s), true), 0),
        (
            "back and forth",
            |s| (1000 + 10 * ((s * 25.0) as u16 % 2), true),
            0,
        ),
    ];
    for (what, way, at_count) in ways {
        let (end, took, checked) = sent_on(2000, Box::new(way));
        let Err(ControlError::Missed { at, goal, limp, .. }) = end else {
            panic!("{what}: {end:?}");
        };
        assert_eq!((goal, limp), (2000, false), "{what}");
        assert!(at_count == 0 || at == at_count, "{what}: {at}");
        assert!(took >= 1.0, "{what}: {took} s");
        assert!(checked < 1.5 + 10.0 / 30.0, "{what}: {checked} s checked");
    }
}

/// A blocked servo fails a move not checked for arrival too (Set Up's, and
/// the centring of a seam): it isn't taken as moved to where it stopped.
#[test]
fn a_stall_fails_a_move_not_checked_for_arrival() {
    let way = |s: f64| (on((30.0 * s).min(10.0)), true);
    let (end, _, checked) = moved_on(2000, Box::new(way), Controller::run);
    let blocked = matches!(end, Err(ControlError::Missed { at, goal: 2000, limp: false, .. }) if at == on(10.0));
    assert!(blocked, "{end:?}");
    assert!(checked < 2.0, "{checked} s checked");
}

/// The same ruling, tests 4 to 7: a move that is only slow, late to
/// start, stopped just short, or read late has arrived. So has one of
/// over half a turn, whose short way round grows at first.
#[test]
fn a_slow_or_late_move_arrives() {
    let ways: [(&str, AtTime, u16, u16); 6] = [
        (
            "3° a second",
            |s| (on((3.0 * s).min(20.0)), s < 20.0 / 3.0),
            on(20.0),
            on(20.0),
        ),
        (
            "a start of 600 ms",
            |s| (on((30.0 * (s - 0.6)).clamp(0.0, 20.0)), s < 1.3),
            on(20.0),
            on(20.0),
        ),
        (
            "6 counts short, still said to move",
            |s| (on((30.0 * s).min(20.0)).min(on(20.0) - 6), true),
            on(20.0),
            on(20.0) - 6,
        ),
        (
            "over half a turn",
            |s| (on((100.0 * s).min(250.0)), s < 2.5),
            on(250.0),
            on(250.0),
        ),
        (
            "said to move once there",
            |s| (on((100.0 * s).min(20.0)), true),
            on(20.0),
            on(20.0),
        ),
        (
            "a reading over a second late",
            |s| {
                if (0.1..0.2).contains(&s) {
                    std::thread::sleep(Duration::from_millis(1500));
                    return (on(20.0), true);
                }
                (on((30.0 * s).min(20.0)), s < 1.0)
            },
            on(20.0),
            on(20.0),
        ),
    ];
    for (what, way, goal, at) in ways {
        let (end, took, _) = sent_on(goal, Box::new(way));
        assert_eq!(end.ok(), Some(at), "{what} after {took} s");
    }
}

/// [`OnItsWay`], the computer pausing 1.2 s between the servo's answer to
/// the check numbered `pause_at` of its move and taking that answer in.
struct PausedAfter {
    inner: OnItsWay,
    pause_at: usize,
    checks: usize,
    pause: bool,
}

impl ByteStream for PausedAfter {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.inner.write_all(bytes)?;
        if self.inner.sent.is_some() && bytes[4..6] == [0x02, register::PRESENT_POSITION] {
            self.checks += 1;
            self.pause = self.checks == self.pause_at;
        }
        Ok(())
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if std::mem::take(&mut self.pause) {
            std::thread::sleep(Duration::from_millis(1200));
        }
        self.inner.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}

/// A pause of the computer's after the servo answered: its count is from
/// before the pause, so it isn't judged by a clock from after it, and the
/// turn arrives. Pauses at checks in a row, as one of any two is under 1°
/// on from where the clock last started (Norm 262 on #3627).
#[test]
fn a_pause_after_the_servo_answers_isnt_a_stall() {
    std::thread::scope(|s| {
        for pause_at in 1..=6 {
            s.spawn(move || {
                let mut c = Controller::new(Box::new(PausedAfter {
                    inner: OnItsWay {
                        inner: sim(1000),
                        id: ROTATION,
                        way: Box::new(|s| (on((30.0 * s).min(60.0)), s < 2.0)),
                        sent: None,
                    },
                    pause_at,
                    checks: 0,
                    pause: false,
                }));
                let end = c.run_arriving(ROTATION, &to(on(60.0)), Pace::Turn);
                assert_eq!(end.ok(), Some(on(60.0)), "paused at check {pause_at}");
            });
        }
    });
}

/// Everything sent to a stand, one entry a command.
type Sent = Arc<Mutex<Vec<Vec<u8>>>>;

/// [`OnItsWay`], the app frozen past the move's limit 0.2 s after the servo
/// was sent to its goal: before a check is sent, or once it is and before
/// its answer is taken in (`answered`). What is sent after goes to `sent`.
struct Frozen {
    inner: OnItsWay,
    answered: bool,
    waits: bool,
    done: bool,
    sent: Sent,
}

impl Frozen {
    fn freezes(&mut self) {
        std::thread::sleep(Duration::from_millis(1200));
        self.done = true;
    }
}

impl ByteStream for Frozen {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let under_way = (self.inner.sent).is_some_and(|s| s.elapsed().as_secs_f64() > 0.2);
        let check = bytes[4..6] == [0x02, register::PRESENT_POSITION];
        let now = !self.done && under_way && check;
        if now && !self.answered {
            self.freezes();
        }
        self.waits = now && self.answered;
        if self.done {
            self.sent.lock().unwrap().push(bytes.to_vec());
        }
        self.inner.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if std::mem::take(&mut self.waits) {
            self.freezes();
        }
        self.inner.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}

/// #3898: the app freezes for longer than a move may take, and the servo
/// goes on meanwhile. Resting at its goal, it has arrived. Resting short
/// of it, still moving as it passes the goal, or said to move, it hasn't,
/// and either way nothing sends it anywhere again.
#[test]
fn a_move_frozen_past_its_limit_has_arrived_only_where_the_servo_rests_at_its_goal() {
    let ways: [(&str, AtTime, Option<u16>); 4] = [
        (
            "there",
            |s| (on((30.0 * s).min(20.0)), s < 0.7),
            Some(on(20.0)),
        ),
        ("short", |s| (on((30.0 * s).min(17.0)), s < 0.6), None),
        ("passing", |s| (on(6.0 + 10.0 * s), false), None),
        ("said to move", |s| (on((30.0 * s).min(20.0)), true), None),
    ];
    for (what, way, at) in ways {
        for answered in [false, true] {
            // Not checked for arrival after: the look itself must tell.
            let sent = Sent::default();
            let bus = sim(1000);
            let mut c = Controller::new(Box::new(Frozen {
                inner: OnItsWay {
                    inner: bus.clone(),
                    id: ROTATION,
                    way: Box::new(way),
                    sent: None,
                },
                answered,
                waits: false,
                done: false,
                sent: Arc::clone(&sent),
            }));
            c.limit = Duration::from_secs(1);
            let end = c.run(ROTATION, &to(on(20.0)), Pace::Turn);
            match (&end, at) {
                (Ok(n), Some(at)) => assert_eq!(*n, at, "{what}, {answered}"),
                (Err(ControlError::NotArrived { id: ROTATION }), None) => {}
                _ => panic!("{what}, {answered}: {end:?}"),
            }
            assert_eq!(bus.bus().torque_on(ROTATION), Some(false), "{what}");
            let sent = sent.lock().unwrap();
            let goal = |b: &&Vec<u8>| b[4] == 0x03 && b[5] == register::GOAL_POSITION;
            assert_eq!(sent.iter().filter(goal).count(), 0, "{what}, {answered}");
        }
    }
}

/// The Stand pane reads a stand no one holds open on its own (#3510): a
/// turn, or Set Up, that opens the controller meanwhile waits for the
/// read's port to close, where a real one would be refused as in use.
#[test]
fn opening_a_controller_waits_for_a_stand_being_read_alone() {
    let info = ControllerInfo {
        port: "sim:8".into(),
        key: crate::stand::port::ControllerKey::Sim(8),
        product: None,
        usb_ids: None,
    };
    let reading = reading_alone();
    let (opened, open) = std::sync::mpsc::channel();
    let turn = std::thread::spawn(move || {
        // No such stand here, which is only found out once it waited.
        assert!(Controller::open(&info).is_err());
        opened.send(()).unwrap();
    });
    let while_read = open.recv_timeout(Duration::from_millis(50));
    assert!(while_read.is_err(), "opened while it was read");
    drop(reading);
    open.recv_timeout(LONG_WAIT).expect("then it opens");
    turn.join().unwrap();
}

/// A hold (#3536) isn't a stall: the stall clock stops while the servo
/// waits for the window, here for 2 s, and then it goes on and arrives
/// (Norm 262 on #3627). The window is the controller's own thread's, so
/// however late a check comes, the servo is never stalled before the hold
/// or after it (#4871).
#[test]
fn a_hold_is_not_a_stall() {
    let (window, bus) = (a_window(), sim(1000));
    // So slow that it stands under 1° on from where the clock last
    // started, but for one check in ten.
    bus.bus().set_crawl(ROTATION, 1);
    let goals = Arc::default();
    let mut c = Controller::new(Box::new(BusyWindow {
        inner: bus.clone(),
        window,
        hold: Some(Duration::from_secs(2)),
        goals: Arc::clone(&goals),
    }));
    c.window = window;
    c.limit = LONG_LIMIT;
    let end = c.run_arriving(ROTATION, &to(2000), Pace::Turn);
    assert_eq!(end.unwrap(), 2000);
    let goals = goals.lock().unwrap().clone();
    assert_eq!(goals.len(), 4, "it held once, and went on");
    assert!(goals[3] - goals[2] >= Duration::from_secs(2), "{goals:?}");
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

/// The clock starts again as the servo goes on: one blocked before the
/// hold fails a second after it, and not during it.
#[test]
fn a_servo_blocked_as_it_goes_on_after_a_hold_stalls() {
    use crate::stand::window::UNANSWERED;
    let window = a_window();
    let began = Instant::now();
    let way = move |_: f64| {
        let deg = (30.0 * began.elapsed().as_secs_f64()).min(10.0);
        (on(deg), true)
    };
    let bus = sim(1000);
    let mut c = Controller::new(Box::new(OnItsWay {
        inner: bus.clone(),
        id: ROTATION,
        way: Box::new(way),
        sent: None,
    }));
    c.window = window;
    // Before the move starts, so that it can't stall before it holds.
    window.frame_begins();
    let moves = std::thread::spawn(move || c.run_arriving(ROTATION, &to(2000), Pace::Turn));
    std::thread::sleep(UNANSWERED + Duration::from_secs(2));
    assert!(!moves.is_finished(), "a hold is no stall");
    let (went_on, before) = (Instant::now(), checked_s(&bus));
    window.frame_ends();
    let end = moves.join().unwrap();
    let took = went_on.elapsed().as_secs_f64();
    let checked = checked_s(&bus) - before;
    let stalled =
        matches!(end, Err(ControlError::Missed { at, limp: false, .. }) if at == on(10.0));
    assert!(stalled, "{end:?}");
    assert!(
        took >= 1.0 && checked < 1.5,
        "{took} s, {checked} s checked"
    );
}

/// Letting go asks again until a servo reads off (Vernon 416 on
/// #3655), and asks every servo though one never answers.
#[test]
fn letting_go_asks_again_and_asks_every_servo() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    for id in [1, 2] {
        c.bus.set_torque(id, Torque::On).unwrap();
    }
    for lost in [Fault::Unheard, Fault::Drop] {
        bus.bus().queue_fault(lost);
    }
    c.let_go(&[1, 2]).unwrap();
    assert_eq!([1, 2].map(|id| bus.bus().torque_on(id)), [Some(false); 2]);
    c.bus.set_torque(2, Torque::On).unwrap();
    for _ in 0..REPLY_TRIES {
        bus.bus().queue_fault(Fault::Drop);
    }
    assert!(c.let_go(&[1, 2]).is_err());
    assert_eq!(bus.bus().torque_on(2), Some(false));
}

/// Norm 262's rule on #3659, in counts: over the seam only where that way
/// is the shorter, from the nearer end of where the servo could be.
#[test]
fn past_the_seam_is_the_shorter_way_from_where_it_could_be() {
    for (known, raw, past) in [
        ([4000, 4000], 100, true),
        ([100, 100], 4000, true),
        ([4000, 4000], 1952, false),
        ([4000, 4000], 1951, true),
        ([1000, 4000], 100, true),
        ([1000, 4000], 900, false),
        ([1000, 4000], 2500, false),
        ([100, 3000], 4000, true),
    ] {
        assert_eq!(past_seam(known, raw), past, "{known:?} {raw}");
    }
}

/// What is known of a controller's servos is kept from one opening to the
/// next, unplugged between them or not (Norm 262 on #3659).
#[test]
fn where_the_servos_were_is_kept_between_openings() {
    let on = |n| known_on(&ControllerKey::Sim(n));
    assert!(Arc::ptr_eq(&on(9050), &on(9050)));
    assert!(!Arc::ptr_eq(&on(9050), &on(9051)));
}

/// Replies that come one packet late (#4009): from packet `from` (from 0),
/// `packets` of them each get their reply only as the next is sent, after
/// its input was cleared, as over 100 ms late on a real port.
struct Late {
    inner: SharedSim,
    from: usize,
    packets: usize,
    sent: usize,
    held: Vec<u8>,
    ready: std::collections::VecDeque<u8>,
}

impl ByteStream for Late {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.inner.write_all(bytes)?;
        self.ready.extend(self.held.drain(..));
        let mut byte = [0u8];
        while self.inner.read_exact(&mut byte).is_ok() {
            self.held.push(byte[0]);
        }
        if !(self.from..self.from + self.packets).contains(&self.sent) {
            self.ready.extend(self.held.drain(..));
        }
        self.sent += 1;
        Ok(())
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if self.ready.len() < buf.len() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        buf.fill_with(|| self.ready.pop_front().unwrap());
        Ok(())
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.ready.clear();
        self.inner.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.inner.set_reply_wait(wait)
    }
}

/// Whichever replies come late, and however many running, a servo's first
/// move leaves it the correction it had: at once, or, where the move
/// failed, once the next has gone.
#[test]
fn late_replies_never_change_the_correction() {
    for packets in 1..=6 {
        for from in 0..=replies_in_a_move() {
            let (bus, _) = turned_across_after_a_recentre();
            let offset = bus.bus().offset(ROTATION);
            let mut c = Controller::new(Box::new(Late {
                inner: bus.clone(),
                from,
                packets,
                sent: 0,
                held: Vec::new(),
                ready: Default::default(),
            }));
            let at = format!("{packets} late from {from}");
            let ran = c.run(ROTATION, &to(3100), Pace::Turn);
            if ran.is_err() {
                c.run(ROTATION, &to(3100), Pace::Turn).unwrap();
            }
            let b = bus.bus();
            assert_eq!(b.offset(ROTATION), offset, "{at}: {ran:?}");
            assert_eq!(b.position(ROTATION), Some(3100), "{at}");
            assert!(b.longest_way(ROTATION) <= Some(100), "{at}");
        }
    }
}

/// A recentre moves the reading and the correction together, so the shaft
/// is where it was: the bench's own figures (#3056), and a shaft at 0,
/// whose correction of half a turn a servo may write with bit 12 (Norm
/// 262 on #4037). A shaft turned 2 degrees is within a sag, more isn't.
#[test]
fn a_recentred_servo_counts_as_not_moved() {
    let f = |position, correction| feetech::Frame {
        correction,
        position,
    };
    for (before, now, same) in [
        (f(73, 85), f(2048, 0x0F62), true),
        (f(0, 0), f(2048, 0x1800), true),
        (f(0, 0), f(2048, 0x0800), true),
        (f(0, 0), f(2049, 0x1801), true),
        (f(100, 0), f(2148, 0x1000), true),
        (f(73, 85), f(2070, 0x0F62), true),
        (f(73, 85), f(2071, 0x0F62), false),
    ] {
        assert_eq!(same_place(before, now), same, "{before:?} {now:?}");
    }
}

/// What becomes of a write-back sent to the bus.
type WriteBack = fn(&SharedSim, &[u8]) -> io::Result<()>;

/// A servo that acts on some of its writes, and answers them all.
struct Edits {
    inner: SharedSim,
    /// How many write-backs go wrong, and how.
    left: usize,
    how: WriteBack,
}

impl ByteStream for Edits {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let back = bytes[4] == 3 && bytes[5] == register::POSITION_CORRECTION;
        if back && self.left > 0 {
            self.left -= 1;
            return (self.how)(&self.inner, bytes);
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

/// After the write-back the servo must hold the correction and read as it
/// did: where the write-back is answered but not kept, or the servo is
/// turned meanwhile, it is tried again, and on the third failure it isn't
/// moved. The next move puts the old correction back.
#[test]
fn a_servo_that_does_not_read_as_before_is_not_moved() {
    // Answered as a write is, but not kept.
    let lost = |bus: &SharedSim, _: &[u8]| {
        let ping = crate::stand::feetech::packet(ROTATION, 0x01, &[]);
        bus.clone().write_all(&ping)
    };
    // Kept, but its shaft is turned 3 degrees as it is.
    let turned = |bus: &SharedSim, bytes: &[u8]| {
        bus.clone().write_all(bytes)?;
        let at = bus.bus().position(ROTATION).unwrap();
        assert!(bus.bus().turn_by_hand(ROTATION, at + 35));
        Ok(())
    };
    let hows: [WriteBack; 2] = [lost, turned];
    for (n, how) in hows.into_iter().enumerate() {
        for left in 1..=3 {
            let (bus, _) = turned_across_after_a_recentre();
            let offset = bus.bus().offset(ROTATION);
            let mut c = Controller::new(Box::new(Edits {
                inner: bus.clone(),
                left,
                how,
            }));
            let ran = c.run(ROTATION, &to(3200), Pace::Turn);
            if left == 3 {
                let e = ran.unwrap_err();
                assert!(matches!(e, ControlError::FrameLost { id: ROTATION }), "{e}");
                assert!(e.to_string().contains("run Set Up again"), "{e}");
                assert_eq!(bus.bus().longest_way(ROTATION), Some(0), "case {n}");
                c.run(ROTATION, &to(3200), Pace::Turn).unwrap();
            } else {
                ran.unwrap();
            }
            assert_eq!(bus.bus().offset(ROTATION), offset, "case {n}, {left}");
            assert_eq!(bus.bus().position(ROTATION), Some(3200), "case {n}, {left}");
        }
    }
}

/// A servo that sags all through its forget, within the rest a move
/// allows it, goes on.
#[test]
fn a_sag_while_forgetting_is_no_lost_frame() {
    let bus = sim(1000);
    bus.bus().set_sag(ROTATION, 20, 2);
    let mut raw = Bus::new(bus.clone());
    raw.set_torque(ROTATION, Torque::On).unwrap();
    raw.set_torque(ROTATION, Torque::Off).unwrap();
    let mut c = controller(&bus);
    c.run(ROTATION, &to(1500), Pace::Turn).unwrap();
}
