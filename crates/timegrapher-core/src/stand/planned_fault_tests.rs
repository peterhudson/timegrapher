//! #3142. Let the simulated command land, then give just its reply a
//! fault. A clean reply to a later read or release cannot erase it.
use super::*;
use crate::stand::geometry::{Angles, Stand};
use crate::stand::turn::{ordered_move, Ids, Refused};

const OVERLOAD: u8 = 0x20;

enum Change {
    Status,
    StatusAndNoRelease,
    Lost,
    LostThenFault(usize),
    Stop(Arc<AtomicBool>),
}

/// `at` indexes the actual packet trace of a good turn, including the
/// command which left the other servo holding. No thread sleeps or races
/// the simulated bus to set the status for just one packet.
struct Inject {
    sim: SharedSim,
    at: usize,
    change: Change,
}

fn release(p: &[u8], id: u8) -> bool {
    p[2] == id && p[4..7] == [0x03, register::TORQUE_ENABLE, 0]
}

fn drives(p: &[u8]) -> bool {
    p[4] == 0x03 && (p[5] == register::GOAL_POSITION || p[5..7] == [register::TORQUE_ENABLE, 1])
}

impl ByteStream for Inject {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut bus = self.sim.bus();
        let n = bus.sent().len();
        if n == self.at {
            match &self.change {
                Change::Status | Change::StatusAndNoRelease => {
                    bus.set_status(bytes[2], OVERLOAD);
                    let result = bus.write_all(bytes);
                    bus.set_status(bytes[2], 0);
                    return result;
                }
                Change::LostThenFault(_) => bus.queue_fault(Fault::Drop),
                Change::Lost => {
                    for _ in 0..REPLY_TRIES {
                        bus.queue_fault(Fault::Drop);
                    }
                }
                Change::Stop(stop) => stop.store(true, Ordering::Relaxed),
            }
        } else if matches!(self.change, Change::LostThenFault(k) if n == self.at + k) {
            bus.set_status(bytes[2], OVERLOAD);
            let result = bus.write_all(bytes);
            bus.set_status(bytes[2], 0);
            return result;
        } else if n > self.at
            && matches!(self.change, Change::StatusAndNoRelease)
            && release(bytes, ROTATION)
        {
            bus.queue_fault(Fault::Unheard);
        }
        bus.write_all(bytes)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.sim.read_exact(buf)
    }

    fn clear_input(&mut self) -> io::Result<()> {
        self.sim.clear_input()
    }
}

fn pair(at: usize, change: Change) -> (SharedSim, Controller) {
    let bus = sim(1000);
    let mut other = Bus::new(bus.clone());
    other.set_torque(TILT, Torque::On).unwrap();
    // The driven servo rests a few counts from where it was when
    // powered. Even an accurate goal reply can't tell us its rest.
    bus.bus().set_sag(ROTATION, -7, 0);
    let mut c = Controller::new(Box::new(Inject {
        sim: bus.clone(),
        at,
        change,
    }));
    c.follow(&[TILT, ROTATION]);
    (bus, c)
}

fn turn(c: &mut Controller) -> Result<u16> {
    c.planned([TILT, ROTATION], |ctl| {
        ctl.run(ROTATION, &to(1500), Pace::Turn)
    })
}

fn good_turn() -> Vec<Vec<u8>> {
    let (bus, mut c) = pair(usize::MAX, Change::Status);
    assert_eq!(turn(&mut c).unwrap(), 1493);
    let trace = bus.bus();
    trace.sent().to_vec()
}

/// After an uncertain move the earlier followed position must never
/// survive as the current one. A confirmed rest or lost tracking is OK.
fn stopped_pair(bus: &SharedSim, c: &Controller) {
    let b = bus.bus();
    for id in [ROTATION, TILT] {
        assert_eq!(b.torque_on(id), Some(false), "servo {id}");
    }
    if let Some((_, counts)) = c.followed(ROTATION) {
        assert_eq!(counts, i64::from(b.position(ROTATION).unwrap()));
    }
}

fn releases_next(sent: &[Vec<u8>], at: usize) {
    assert!(
        release(&sent[at], ROTATION),
        "packet {at} must release rotation"
    );
    assert!(release(&sent[at + 1], TILT), "then release tilt");
}

#[test]
fn a_single_fault_in_a_planned_turn_survives_every_later_good_reply() {
    let trace = good_turn();
    let hold = trace
        .iter()
        .position(|p| p[5] == register::GOAL_POSITION)
        .unwrap();
    let off = trace.iter().position(|p| release(p, ROTATION)).unwrap();
    // Skip only the other controller's initial torque-on. Include
    // preparation, both goals, enable, both axes' polls, off and rest.
    for (at, p) in trace.iter().enumerate().skip(1) {
        let (bus, mut c) = pair(at, Change::Status);
        let result = turn(&mut c);
        let cause = match &result {
            Err(ControlError::Bus(feetech::Error::Release {
                id: ROTATION,
                cause,
            })) if at == off => Some(cause.as_ref()),
            Err(ControlError::Bus(e)) if at != off => Some(e),
            _ => None,
        };
        assert!(
            matches!(cause, Some(feetech::Error::Fault { id, status })
                if *id == p[2] && status.0 == OVERLOAD),
            "packet {at} {p:?} gave {result:?}"
        );
        let b = bus.bus();
        let sent = b.sent();
        assert_eq!(&sent[..=at], &trace[..=at]);
        assert!(
            !sent[at + 1..].iter().any(|p| drives(p)),
            "drove after {at}"
        );
        if (hold..off).contains(&at) {
            releases_next(sent, at + 1);
        }
        if p[4..7] == [0x03, register::LOCK, 0] {
            assert_eq!(sent[at + 1][4..7], [0x03, register::LOCK, 1]);
            assert_eq!(sent[at + 1][2], ROTATION);
        }
        drop(b);
        stopped_pair(&bus, &c);
    }
}

#[test]
fn a_planned_turn_releases_the_other_servo_even_if_the_first_cannot_be_released() {
    let trace = good_turn();
    let goal = trace
        .iter()
        .rposition(|p| p[5] == register::GOAL_POSITION)
        .unwrap();
    let (bus, mut c) = pair(goal, Change::StatusAndNoRelease);
    let result = turn(&mut c);
    assert!(
        matches!(&result, Err(ControlError::Release { id: ROTATION, cause })
            if matches!(**cause, ControlError::Bus(feetech::Error::Fault { id: ROTATION, status })
                if status.0 == OVERLOAD)),
        "{result:?}"
    );
    let b = bus.bus();
    // Even a failed first release must not prevent the other one.
    let after = &b.sent()[goal + 1..];
    assert!(release(&after[0], ROTATION));
    let other = after.iter().position(|p| release(p, TILT)).unwrap();
    assert!(after[..other].iter().all(|p| release(p, ROTATION)));
    assert!(!after.iter().any(|p| drives(p)));
    assert_eq!(b.position(ROTATION), Some(1500));
    assert_eq!(b.torque_on(ROTATION), Some(true));
    assert_eq!(b.torque_on(TILT), Some(false));
    assert_eq!(c.followed(ROTATION), None);
}

#[test]
fn a_planned_turn_cannot_pass_a_silent_follower() {
    let trace = good_turn();
    let first = trace.iter().position(|p| p[5] == register::MOVING).unwrap();
    let last = trace.iter().position(|p| release(p, ROTATION)).unwrap();
    // Fail the driven flag, the driven position and a partner poll,
    // including the final one before an otherwise successful arrival.
    for (at, command) in trace.iter().enumerate().take(last).skip(first) {
        let (bus, mut c) = pair(at, Change::Lost);
        let result = turn(&mut c);
        assert!(
            matches!(result, Err(ControlError::Bus(feetech::Error::NoReply))),
            "{at} {result:?}"
        );
        let sent = bus.bus().sent().to_vec();
        let end = at + REPLY_TRIES as usize;
        assert!(sent[at..end].iter().all(|p| p == command));
        releases_next(&sent, end);
        stopped_pair(&bus, &c);
    }
}

#[test]
fn stop_during_a_planned_poll_remains_a_user_stop() {
    let trace = good_turn();
    let at = trace.iter().position(|p| p[5] == register::MOVING).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (bus, mut c) = pair(at, Change::Stop(stop.clone()));
    c.stop_on(stop);
    let result = turn(&mut c);
    assert!(
        matches!(result, Err(ControlError::Stopped { id: ROTATION })),
        "{result:?}"
    );
    assert!(!bus.bus().sent()[at + 1..].iter().any(|p| drives(p)));
    stopped_pair(&bus, &c);
}

fn ordered(c: &mut Controller) -> std::result::Result<Vec<crate::stand::turn::Leg>, Refused> {
    let tilt = Axis::new(
        Role::Tilt,
        Direction::Forward,
        2048,
        Limits::new(-95.0, 95.0).unwrap(),
    )
    .unwrap();
    let stand = Stand::new(rotation(Direction::Forward, 1000), tilt).unwrap();
    let ids = Ids {
        tilt: TILT,
        rotation: ROTATION,
    };
    let angles = Angles {
        tilt_deg: 90.0,
        rotation_deg: 90.0,
    };
    ordered_move(c, &stand, ids, angles, None)
}

#[test]
fn a_fault_before_a_planned_leg_prevents_the_first_goal() {
    let (bus, mut c) = pair(usize::MAX, Change::Status);
    ordered(&mut c).unwrap();
    let trace = bus.bus().sent().to_vec();
    // Include the tilt's fresh level check even when already level.
    let first_write = trace
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, p)| p[4] == 0x03)
        .unwrap()
        .0;
    let checks = &trace[1..first_write];
    assert!(checks.iter().filter(|p| p[2] == TILT).count() >= 3);
    for (i, p) in checks.iter().enumerate() {
        let (bus, mut c) = pair(i + 1, Change::Status);
        let result = ordered(&mut c);
        assert!(
            matches!(result, Err(Refused::Control(ControlError::Bus(feetech::Error::Fault { id, status })))
                if id == p[2] && status.0 == OVERLOAD),
            "packet {} {p:?} gave {result:?}",
            i + 1
        );
        assert!(!bus.bus().sent()[1..].iter().any(|p| drives(p)));
        stopped_pair(&bus, &c);
    }
}

#[test]
fn a_fault_on_cleanup_after_a_missing_reply_prevents_any_retry() {
    let trace = good_turn();
    let unlock = trace
        .iter()
        .position(|p| p[4..7] == [3, register::LOCK, 0])
        .unwrap();
    let centre = unlock + 1;
    // An unanswered unlock is followed by locking again. After an
    // unanswered centre, restoration and locking must both be attempted.
    for (at, k) in [(unlock, 1), (centre, 1), (centre, 2), (centre + 1, 1)] {
        let (bus, mut c) = pair(at, Change::LostThenFault(k));
        let result = turn(&mut c);
        assert!(
            matches!(result, Err(ControlError::Bus(feetech::Error::Fault { id: ROTATION, status }))
                if status.0 == OVERLOAD),
            "{at} + {k}: {result:?}"
        );
        let sent = bus.bus().sent().to_vec();
        assert!(sent[at + 1..]
            .iter()
            .any(|p| p[4..7] == [3, register::LOCK, 1]));
        assert!(!sent[at + 1..].iter().any(|p| drives(p)));
        stopped_pair(&bus, &c);
    }
}

#[test]
fn a_stop_during_preparation_or_the_final_poll_prevents_arrival() {
    let trace = good_turn();
    let hold = trace
        .iter()
        .position(|p| p[5] == register::GOAL_POSITION)
        .unwrap();
    let off = trace.iter().position(|p| release(p, ROTATION)).unwrap();
    for at in (hold - 1..=hold + 1).chain(off - 3..off) {
        let stop = Arc::new(AtomicBool::new(false));
        let (bus, mut c) = pair(at, Change::Stop(stop.clone()));
        c.stop_on(stop);
        let result = turn(&mut c);
        assert!(
            matches!(result, Err(ControlError::Stopped { id: ROTATION })),
            "{at}: {result:?}"
        );
        assert!(!bus.bus().sent()[at + 1..].iter().any(|p| drives(p)));
        stopped_pair(&bus, &c);
    }
}

#[test]
fn a_missing_release_reply_keeps_the_fault_and_identifies_the_servo() {
    let goal = good_turn()
        .iter()
        .rposition(|p| p[5] == register::GOAL_POSITION)
        .unwrap();
    let (_, mut c) = pair(goal, Change::StatusAndNoRelease);
    let message = turn(&mut c).unwrap_err().to_string();
    assert!(
        message.contains("0x20")
            && message.contains(&format!("release of bus ID {ROTATION} was not confirmed")),
        "{message}"
    );
}

#[test]
fn a_fault_on_the_turners_last_read_cannot_open_a_measurement() {
    use crate::session::Position;
    use crate::stand::{bench::Bench, turn::Turner};
    let test = |at| {
        let (bus, c) = pair(at, Change::Status);
        let tilt = Axis::new(
            Role::Tilt,
            Direction::Forward,
            2048,
            Limits::new(-95.0, 95.0).unwrap(),
        )
        .unwrap();
        let stand = Stand::new(rotation(Direction::Forward, 1000), tilt).unwrap();
        (bus, Turner::new(Bench::bare(c), stand, TILT, ROTATION))
    };
    let (bus, mut control) = test(usize::MAX);
    control.turn_to(Position::H12).unwrap();
    let n = bus.bus().sent().len();
    control.begin_reading().unwrap();
    for at in n - 2..n {
        let (bus, mut t) = test(at);
        assert!(t.turn_to(Position::H12).is_err(), "packet {at}");
        assert!(t.begin_reading().is_err());
        assert_eq!(bus.bus().torque_on(TILT), Some(false));
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    }
}

#[test]
fn preflight_keeps_the_original_fault_and_an_unheard_release() {
    let (bus, mut c) = pair(1, Change::Status);
    // The first read returns an overload. The tilt is already powered,
    // and never receives its off command. Rotation still gets its own.
    bus.bus().queue_fault(Fault::Noise(Vec::new()));
    bus.bus().queue_fault(Fault::Unheard);
    let Err(Refused::Control(error)) = ordered(&mut c) else {
        panic!("the faulty preflight must prevent the move");
    };
    let sent = bus.bus().sent().to_vec();
    assert!(release(&sent[2], TILT));
    assert!(release(&sent[3], ROTATION));
    assert!(sent[1..].iter().all(|p| !drives(p)));
    assert_eq!(bus.bus().torque_on(TILT), Some(true));
    let message = error.to_string();
    assert!(message.contains("0x20"), "{message}");
    assert!(
        message.contains(&format!("release of bus ID {TILT} was not confirmed")),
        "{message}"
    );
}

#[test]
fn failed_release_before_the_hold_drops_the_old_position() {
    let (bus, mut c) = pair(3, Change::StatusAndNoRelease);
    // Both were still holding. This controller knows the rotation's
    // position, then fails to prepare the very first goal.
    let mut other = Bus::new(bus.clone());
    other.set_torque(ROTATION, Torque::On).unwrap();
    c.read(ROTATION).unwrap();
    assert!(c.followed(ROTATION).is_some());
    let message = turn(&mut c).unwrap_err().to_string();
    assert!(message.contains("0x20"), "{message}");
    assert!(message.contains("release of bus ID 2"), "{message}");
    assert_eq!(bus.bus().torque_on(ROTATION), Some(true));
    assert_eq!(bus.bus().torque_on(TILT), Some(false));
    assert!(c.followed(ROTATION).is_none());
}

#[test]
fn failed_release_retries_leave_one_warning_per_servo() {
    let (bus, mut c) = pair(usize::MAX, Change::Status);
    ordered(&mut c).unwrap();
    let goal = bus
        .bus()
        .sent()
        .iter()
        .rposition(|p| p[2] == ROTATION && p[5] == register::GOAL_POSITION)
        .unwrap();
    let (_, mut c) = pair(goal, Change::StatusAndNoRelease);
    let Err(Refused::Control(error)) = ordered(&mut c) else {
        panic!("the rotation failed");
    };
    let message = error.to_string();
    assert!(message.contains("0x20"), "{message}");
    assert_eq!(
        message.matches("release of bus ID 2").count(),
        1,
        "{message}"
    );
}
