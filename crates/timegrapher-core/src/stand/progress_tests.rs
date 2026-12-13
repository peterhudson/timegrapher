//! #3142. Planned turns through the controller, with the real poll loop,
//! command order and monotonic test clock. No bus is opened.
use super::*;
use crate::stand::feetech::packet;
use std::collections::VecDeque;

/// Report one position per poll while a move is powered. The simulator
/// normally jumps to goal at once. Finish the script at the real goal so
/// a missing stall check fails quickly instead of waiting the full 30 s.
struct Samples {
    sim: SharedSim,
    goals: usize,
    path: VecDeque<u16>,
    reply: VecDeque<u8>,
}

impl ByteStream for Samples {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.sim.write_all(bytes)?;
        if bytes[2] != ROTATION {
            return Ok(());
        }
        match (bytes[4], bytes[5]) {
            (0x03, register::GOAL_POSITION) => self.goals += 1,
            (0x03, register::TORQUE_ENABLE) if bytes[6] == 0 => self.goals = 0,
            (0x02, address) if self.goals == 2 && !self.path.is_empty() => {
                let data = match address {
                    register::MOVING => vec![1],
                    register::PRESENT_POSITION => {
                        self.path.pop_front().unwrap().to_le_bytes().to_vec()
                    }
                    _ => return Ok(()),
                };
                self.sim.clear_input()?;
                self.reply = packet(ROTATION, 0, &data).into();
            }
            _ => {}
        }
        Ok(())
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if self.reply.is_empty() {
            return self.sim.read_exact(buf);
        }
        for byte in buf {
            *byte = self.reply.pop_front().expect("complete reply");
        }
        Ok(())
    }

    fn clear_input(&mut self) -> io::Result<()> {
        self.reply.clear();
        self.sim.clear_input()
    }
}

fn scripted(from: u16, path: impl IntoIterator<Item = u16>) -> (SharedSim, Controller) {
    let bus = sim(from);
    let c = Controller::new(Box::new(Samples {
        sim: bus.clone(),
        goals: 0,
        path: path.into_iter().collect(),
        reply: VecDeque::new(),
    }));
    (bus, c)
}

fn stalled_at(bus: &SharedSim, c: &mut Controller, goal: u16, polls: usize) {
    let result = c.run(ROTATION, &to(goal), Pace::Turn);
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    assert!(
        matches!(result, Err(ControlError::Stalled { id: ROTATION })),
        "expected a planned stall, got {result:?}"
    );
    assert_eq!(reads_in_step(bus, ROTATION, register::MOVING), polls);
    assert_eq!(
        reads_in_step(bus, ROTATION, register::PRESENT_POSITION),
        polls
    );
}

#[test]
fn a_planned_turn_which_never_advances_releases_before_the_next_poll() {
    let (bus, mut c) = scripted(1000, [1000; 16]);
    // 0 through 200 ms fit including one lost reply. At 220 release.
    stalled_at(&bus, &mut c, 1500, 11);
    assert_eq!(c.stalled_after(), Some(Duration::from_millis(220)));
}

#[test]
fn a_planned_turn_renews_only_on_a_full_degree_of_new_progress() {
    // The second poll, at 20 ms, gains 11 or 12 counts. Only the latter
    // is at least 1 degree. Repeating an earlier advance earns no time.
    for (gain, polls) in [(11, 11), (12, 12)] {
        let path = [1000, 1000 + gain].into_iter().cycle().take(18);
        let (bus, mut c) = scripted(1000, path);
        stalled_at(&bus, &mut c, 1500, polls);
    }
}

#[test]
fn a_long_planned_turn_can_advance_in_small_steps_in_either_direction() {
    for (from, to_count) in [(1000, 1100), (1100, 1000)] {
        let path = (1..=25).map(|n| {
            if from < to_count {
                from + 4 * n
            } else {
                from - 4 * n
            }
        });
        let (bus, mut c) = scripted(from, path);
        assert_eq!(
            c.run(ROTATION, &to(to_count), Pace::Turn).unwrap(),
            to_count
        );
        assert_eq!(
            reads_in_step(&bus, ROTATION, register::PRESENT_POSITION),
            26
        );
        assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
    }
}

#[test]
fn a_planned_turn_must_stop_even_when_the_count_has_reached_the_goal() {
    let (bus, mut c) = scripted(1000, [1500; 18]);
    stalled_at(&bus, &mut c, 1500, 11);
}

#[test]
fn a_planned_turn_rechecks_the_budget_between_a_flag_and_a_position_read() {
    let bus = sim(1000);
    let mut c = controller(&bus);
    c.slow_reply(ROTATION, true, Duration::from_millis(201));
    let e = c.run(ROTATION, &to(1500), Pace::Turn).unwrap_err();
    assert!(matches!(e, ControlError::Stalled { id: ROTATION }), "{e:?}");
    assert_eq!(reads_in_step(&bus, ROTATION, register::MOVING), 1);
    assert_eq!(reads_in_step(&bus, ROTATION, register::PRESENT_POSITION), 0);
    assert_eq!(bus.bus().torque_on(ROTATION), Some(false));
}

/// Delaying a retry on the driven axis cannot give it a new budget.
/// Preserve the unanswered write, which may already have moved the stand.
#[test]
fn a_late_planned_retry_keeps_the_lost_reply_and_releases_immediately() {
    for (delay, goals) in [(200, 3), (201, 2)] {
        let bus = sim(1000);
        let mut c = controller(&bus);
        c.delay_write = Some((4, Duration::from_millis(delay)));
        bus.bus().drop_goal_replies(1);
        let result = c.run(ROTATION, &to(1500), Pace::Turn);
        let b = bus.bus();
        let sent = b.sent();
        assert_eq!(
            sent.iter()
                .filter(|p| p[4..6] == [3, register::GOAL_POSITION])
                .count(),
            goals
        );
        assert_eq!(b.torque_on(ROTATION), Some(false));
        if delay == 201 {
            assert!(
                matches!(result, Err(ControlError::Bus(feetech::Error::NoReply))),
                "{result:?}"
            );
            let at = sent
                .iter()
                .rposition(|p| p[4..6] == [3, register::GOAL_POSITION])
                .unwrap();
            assert_eq!(sent[at + 1][4..7], [3, register::TORQUE_ENABLE, 0]);
        } else {
            assert_eq!(result.unwrap(), 1500);
        }
    }
}

/// Even a leg that keeps earning fresh intervals must time out after
/// 30 seconds. An elapsed interval exactly equal to either limit fits.
#[test]
fn repeated_progress_cannot_extend_the_planned_legs_absolute_limit() {
    let mut p = Progress::new(ROTATION, 0, 3000, Duration::ZERO);
    for n in 1..=150 {
        p.observe(n * 12, Duration::from_millis(u64::from(n) * 199))
            .unwrap();
    }
    p.check(Duration::from_millis(29_900), port::REPLY_TIMEOUT)
        .unwrap();
    assert!(matches!(
        p.check(Duration::from_millis(29_901), port::REPLY_TIMEOUT),
        Err(ControlError::NotArrived { id: ROTATION })
    ));
}

#[test]
fn a_repeat_after_tracking_restarts_cannot_renew_a_planned_leg() {
    // The second position, 180 ms after the first, restarts following.
    // Repeating it at 200 ms must not earn credit for the unseen 40.
    let (bus, mut c) = scripted(1000, [1000].into_iter().chain([1040; 16]));
    c.follow(&[ROTATION]);
    c.wake_late(Duration::from_millis(160));
    stalled_at(&bus, &mut c, 1500, 3);
    assert_eq!(c.stalled_after(), Some(Duration::from_millis(220)));
}
