//! The driver against the manual's printed packets, then against a
//! simulated bus.

use super::sim::{Fault, SimBus, SimServo};
use super::*;

fn hex(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).expect("hex byte"))
        .collect()
}

fn bus(servos: Vec<SimServo>) -> Bus<SimBus> {
    Bus::new(SimBus::new(servos))
}

/// The prototype stand: rotation servo on bus ID 2, tilt servo on 1.
fn stand() -> Bus<SimBus> {
    bus(vec![SimServo::new(1, 2048), SimServo::new(2, 1000)])
}

// The manual's examples, byte for byte (Feetech Communication Protocol
// Manual V1.01, sections 1.3.1 to 1.3.3; the position example's frame with
// the time word's second 00 that its length 09 counts).

#[test]
fn packets_match_the_manuals_examples() {
    assert_eq!(packet(1, 0x01, &[]), hex("FF FF 01 02 01 FB"), "ping ID 1");
    assert_eq!(
        packet(1, 0x02, &[0x38, 0x02]),
        hex("FF FF 01 04 02 38 02 BE"),
        "read 2 bytes at 0x38"
    );
    assert_eq!(
        packet(0xFE, 0x03, &[0x05, 0x01]),
        hex("FF FF FE 04 03 05 01 F4"),
        "write ID 1 by broadcast"
    );
    assert_eq!(
        packet(1, 0x03, &hex("2A 00 08 00 00 E8 03")),
        hex("FF FF 01 09 03 2A 00 08 00 00 E8 03 D5"),
        "write position 2048, time 0, speed 1000"
    );
}

#[test]
fn checksum_keeps_the_low_byte_of_a_sum_over_255() {
    // 0xFE + 0x04 + 0x03 + 0x05 + 0x01 = 0x10B: low byte 0x0B, inverted 0xF4.
    assert_eq!(checksum(&[0xFE, 0x04, 0x03, 0x05, 0x01]), 0xF4);
    assert_eq!(checksum(&[0xFF, 0x01]), 0xFF);
}

/// A stream that answers every packet with fixed bytes.
struct Canned(VecDeque<u8>);
use std::collections::VecDeque;

impl ByteStream for Canned {
    fn write_all(&mut self, _: &[u8]) -> io::Result<()> {
        Ok(())
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if self.0.len() < buf.len() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        for b in buf.iter_mut() {
            *b = self.0.pop_front().unwrap();
        }
        Ok(())
    }
    fn clear_input(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn set_reply_wait(&mut self, _: Duration) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_manuals_position_reply_reads_1304() {
    let mut bus = Bus::new(Canned(hex("FF FF 01 04 00 18 05 DD").into()));
    let a = bus.present_position(1).unwrap();
    assert_eq!(a.value, 1304);
    assert!(a.status.is_clear());
}

#[test]
fn bit_15_is_the_direction_not_twos_complement() {
    assert_eq!(signed_word(0x18, 0x05), 1304);
    assert_eq!(signed_word(0x18, 0x85), -1304);
    assert_eq!(signed_word(0x00, 0x80), 0);
    assert_eq!(signed_word(0xFF, 0x7F), 32767);
}

/// A bus that keeps the last reply wait asked for.
struct Waits(SimBus, Vec<Duration>);

impl ByteStream for Waits {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.0.clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.1.push(wait);
        self.0.set_reply_wait(wait)
    }
}

/// A read nothing depends on waits less for its reply, answered or not;
/// the reads after it wait as long as ever (Vernon 415 on #3567).
#[test]
fn a_short_reply_wait_is_for_its_read_alone() {
    let short = Duration::from_millis(20);
    let sim = SimBus::new(vec![SimServo::new(1, 2048)]);
    let mut bus = Bus::new(Waits(sim, Vec::new()));
    assert!(bus.present_within(1, short).is_ok());
    assert!(bus.present_within(3, short).is_err(), "no such servo");
    let waits = &bus.stream_mut().1;
    assert_eq!(*waits, [short, REPLY_TIMEOUT, short, REPLY_TIMEOUT]);
}

// Against the simulated bus.

#[test]
fn ping_finds_each_servo_and_nothing_else() {
    let mut bus = stand();
    assert_eq!(bus.ping(1).unwrap(), Some(Status(0)));
    assert_eq!(bus.ping(2).unwrap(), Some(Status(0)));
    assert_eq!(bus.ping(3).unwrap(), None);
}

#[test]
fn goal_position_moves_a_servo_with_torque_on_and_reads_back() {
    let mut bus = stand();
    bus.set_torque(2, Torque::On).unwrap();
    bus.set_goal_position(2, 3071).unwrap();
    assert_eq!(bus.present_position(2).unwrap().value, 3071);
    assert_eq!(bus.stream_mut().position(2), Some(3071));
    assert_eq!(
        bus.present_position(1).unwrap().value,
        2048,
        "the other servo stays"
    );
    assert!(!bus.present(2).unwrap().value.moving);
}

#[test]
fn goal_position_is_little_endian_at_register_42() {
    let mut bus = stand();
    bus.set_goal_position(1, 0x0800).unwrap();
    assert_eq!(
        bus.stream_mut().sent().last().unwrap(),
        &hex("FF FF 01 05 03 2A 00 08 C4")
    );
}

#[test]
fn torque_off_is_a_zero_at_register_40_and_reads_back() {
    let mut bus = stand();
    bus.set_torque(1, Torque::On).unwrap();
    assert_eq!(bus.torque(1).unwrap().value, Torque::On);
    bus.set_torque(1, Torque::Off).unwrap();
    assert_eq!(bus.torque(1).unwrap().value, Torque::Off);
    assert_eq!(bus.stream_mut().torque_on(1), Some(false));
    assert!(bus
        .stream_mut()
        .sent()
        .contains(&hex("FF FF 01 04 03 28 00 CF")));
}

#[test]
fn a_servo_turned_by_hand_with_torque_off_reads_where_it_was_turned() {
    let mut bus = stand();
    assert!(bus.stream_mut().turn_by_hand(2, 17));
    assert_eq!(bus.present_position(2).unwrap().value, 17);
    bus.set_torque(2, Torque::On).unwrap();
    assert!(!bus.stream_mut().turn_by_hand(2, 500), "torque on holds");
}

#[test]
fn goal_and_speed_past_their_ranges_are_refused_unsent() {
    let mut bus = stand();
    let before = bus.stream_mut().sent().len();
    assert!(matches!(
        bus.set_goal_position(1, 4096),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        bus.set_goal_speed(1, 0x8000),
        Err(Error::Argument(_))
    ));
    assert!(matches!(bus.ping(254), Err(Error::Argument(_))));
    assert!(matches!(bus.read(1, 56, 0), Err(Error::Argument(_))));
    assert_eq!(bus.stream_mut().sent().len(), before);
    bus.set_goal_position(1, MAX_POSITION).unwrap();
}

#[test]
fn read_and_write_any_register() {
    let mut bus = stand();
    bus.write(1, register::GOAL_SPEED, &[0x10, 0x27]).unwrap();
    assert_eq!(
        bus.read_word(1, register::GOAL_SPEED).unwrap().value,
        10_000
    );
    bus.set_goal_speed(1, 500).unwrap();
    assert_eq!(
        bus.read(1, register::GOAL_SPEED, 2).unwrap().value,
        vec![0xF4, 0x01]
    );
}

#[test]
fn set_id_moves_a_servo_and_survives_a_power_cycle() {
    let mut bus = bus(vec![SimServo::new(1, 100)]);
    bus.set_id(1, 2).unwrap();
    assert_eq!(bus.ping(1).unwrap(), None);
    assert!(bus.ping(2).unwrap().is_some());
    assert_eq!(
        bus.read_byte(2, register::LOCK).unwrap().value,
        1,
        "locked again"
    );
    bus.stream_mut().power_cycle();
    assert!(
        bus.ping(2).unwrap().is_some(),
        "the ID was written unlocked"
    );
    assert_eq!(bus.ping(1).unwrap(), None);
}

#[test]
fn an_id_written_while_locked_is_lost_at_power_off() {
    // What set_id's unlock step is for: the plain write alone doesn't keep.
    let mut bus = bus(vec![SimServo::new(1, 100)]);
    bus.write(1, register::ID, &[2]).unwrap();
    assert!(bus.ping(2).unwrap().is_some());
    bus.stream_mut().power_cycle();
    assert!(bus.ping(1).unwrap().is_some());
}

#[test]
fn set_id_refuses_an_id_already_on_the_bus() {
    let mut bus = stand();
    assert!(matches!(bus.set_id(1, 2), Err(Error::IdTaken(2))));
    assert!(bus.ping(1).unwrap().is_some(), "nothing changed");
    bus.set_id(1, 1).unwrap();
}

#[test]
fn set_id_takes_the_id_write_reply_from_the_new_id_too() {
    let mut sim = SimBus::new(vec![SimServo::new(1, 100)]);
    // The ping of ID 2 gets no reply, so the first fault falls on the
    // unlock's reply (harmless) and the second on the ID write's.
    sim.queue_fault(Fault::Noise(Vec::new()));
    sim.queue_fault(Fault::SignAs(2));
    let mut bus = Bus::new(sim);
    bus.set_id(1, 2).unwrap();
    assert!(bus.ping(2).unwrap().is_some());
}

#[test]
fn a_reply_with_a_bad_checksum_is_refused() {
    let mut bus = stand();
    bus.stream_mut().queue_fault(Fault::BadChecksum);
    assert!(matches!(bus.present_position(1), Err(Error::Checksum)));
    assert_eq!(
        bus.present_position(1).unwrap().value,
        2048,
        "the next read is fine"
    );
}

#[test]
fn a_reply_from_another_id_is_refused() {
    let mut bus = stand();
    bus.stream_mut().queue_fault(Fault::SignAs(2));
    assert!(matches!(
        bus.present_position(1),
        Err(Error::WrongId { asked: 1, got: 2 })
    ));
}

#[test]
fn a_dropped_reply_is_no_reply() {
    let mut bus = stand();
    bus.stream_mut().queue_fault(Fault::Drop);
    assert!(matches!(
        bus.set_torque(1, Torque::Off),
        Err(Error::NoReply)
    ));
    bus.stream_mut().queue_fault(Fault::Drop);
    assert_eq!(bus.ping(1).unwrap(), None);
}

#[test]
fn stray_bytes_and_extra_ff_before_a_reply_are_skipped() {
    let mut bus = stand();
    bus.stream_mut()
        .queue_fault(Fault::Noise(vec![0x00, 0xFF, 0x13, 0xFF]));
    assert_eq!(bus.present_position(1).unwrap().value, 2048);
    bus.stream_mut().queue_fault(Fault::Noise(vec![0xFF, 0xFF]));
    assert_eq!(bus.present_position(1).unwrap().value, 2048);
}

#[test]
fn a_lone_ff_then_another_byte_is_not_a_header() {
    let mut bus = stand();
    bus.stream_mut()
        .queue_fault(Fault::Noise(vec![0xFF, 0x13, 0xFF, 0x07]));
    assert_eq!(bus.present_position(1).unwrap().value, 2048);
}

#[test]
fn up_to_64_noise_bytes_are_skipped_and_65_are_no_header() {
    let mut bus = stand();
    bus.stream_mut().queue_fault(Fault::Noise(vec![0x55; 64]));
    assert_eq!(bus.present_position(1).unwrap().value, 2048);
    bus.stream_mut().queue_fault(Fault::Noise(vec![0x55; 65]));
    assert!(matches!(bus.ping(1), Err(Error::NoHeader)));
}

#[test]
fn set_id_without_the_confirming_ping_is_no_reply() {
    let mut sim = SimBus::new(vec![SimServo::new(1, 100)]);
    // Replies in order: unlock, ID write, re-lock, then the confirming ping.
    for _ in 0..3 {
        sim.queue_fault(Fault::Noise(Vec::new()));
    }
    sim.queue_fault(Fault::Drop);
    let mut bus = Bus::new(sim);
    assert!(matches!(bus.set_id(1, 2), Err(Error::NoReply)));
}

// Each register number on the wire, checksums worked by hand: the
// simulated bus shares the constants, so only the bytes sent pin them.

fn last_sent(bus: &mut Bus<SimBus>) -> Vec<u8> {
    bus.stream_mut().sent().last().unwrap().clone()
}

#[test]
fn goal_speed_is_register_46_on_the_wire() {
    let mut bus = stand();
    bus.set_goal_speed(1, 500).unwrap();
    // 01 + 05 + 03 + 2E + F4 + 01 = 0x12C, low byte 2C, inverted D3.
    assert_eq!(last_sent(&mut bus), hex("FF FF 01 05 03 2E F4 01 D3"));
}

#[test]
fn present_position_is_register_56_on_the_wire() {
    let mut bus = stand();
    bus.present_position(1).unwrap();
    // The manual's own read, section 1.3.2.
    assert_eq!(last_sent(&mut bus), hex("FF FF 01 04 02 38 02 BE"));
}

#[test]
fn all_a_servo_reads_now_is_registers_56_to_70_in_one_read_on_the_wire() {
    let mut bus = stand();
    bus.present(1).unwrap();
    // 01 + 04 + 02 + 38 + 0F = 0x4E, inverted B1.
    assert_eq!(last_sent(&mut bus), hex("FF FF 01 04 02 38 0F B1"));
}

#[test]
fn set_id_unlocks_writes_the_id_and_locks_again_on_the_wire() {
    let mut bus = bus(vec![SimServo::new(1, 100)]);
    bus.set_id(1, 2).unwrap();
    let writes: Vec<Vec<u8>> = bus
        .stream_mut()
        .sent()
        .iter()
        .filter(|p| p[4] == 0x03)
        .cloned()
        .collect();
    assert_eq!(
        writes,
        vec![
            // 01 + 04 + 03 + 37 + 00 = 0x3F, inverted C0: lock (55) off.
            hex("FF FF 01 04 03 37 00 C0"),
            // 01 + 04 + 03 + 05 + 02 = 0x0F, inverted F0: ID (5) = 2.
            hex("FF FF 01 04 03 05 02 F0"),
            // 02 + 04 + 03 + 37 + 01 = 0x41, inverted BE: lock on at ID 2.
            hex("FF FF 02 04 03 37 01 BE"),
        ]
    );
}

#[test]
fn reads_and_writes_longer_than_a_packet_are_refused_unsent() {
    let mut bus = stand();
    let before = bus.stream_mut().sent().len();
    assert!(matches!(
        bus.write(1, 0, &[0; 253]),
        Err(Error::Argument(_))
    ));
    assert!(matches!(bus.read(1, 0, 254), Err(Error::Argument(_))));
    assert_eq!(bus.stream_mut().sent().len(), before);
    // The largest that fit go out.
    let write = bus.write(1, 0, &[0; 252]);
    assert!(!matches!(write, Err(Error::Argument(_))), "{write:?}");
    let read = bus.read(1, 0, 253);
    assert!(!matches!(read, Err(Error::Argument(_))), "{read:?}");
    assert_eq!(bus.stream_mut().sent().len(), before + 2);
}

#[test]
fn each_status_bit_is_its_own_getter() {
    type Getter = fn(Status) -> bool;
    let getters: [(u8, Getter); 5] = [
        (0x01, Status::voltage),
        (0x02, Status::encoder),
        (0x04, Status::temperature),
        (0x08, Status::current),
        (0x20, Status::overload),
    ];
    for (bit, _) in getters {
        for (other, getter) in getters {
            assert_eq!(
                getter(Status(bit)),
                bit == other,
                "bit {bit:#04x}, getter {other:#04x}"
            );
        }
        assert!(!Status(bit).is_clear());
    }
}

#[test]
fn a_late_reply_is_cleared_before_the_next_command() {
    let mut bus = stand();
    // ID 2's reply to a ping is left waiting, as a late reply would be.
    bus.stream_mut().write_all(&packet(2, 0x01, &[])).unwrap();
    assert_eq!(bus.present_position(1).unwrap().value, 2048);
}

#[test]
fn status_bits_come_back_with_the_value() {
    let mut bus = stand();
    bus.stream_mut().set_status(1, 0x20 | 0x04);
    let a = bus.present_position(1).unwrap();
    assert_eq!(a.value, 2048);
    assert!(a.status.overload() && a.status.temperature());
    assert!(!a.status.voltage() && !a.status.encoder() && !a.status.current());
    // A torque-off still goes through on an overloaded servo.
    assert_eq!(bus.set_torque(1, Torque::Off).unwrap(), Status(0x24));
}

#[test]
fn a_reply_of_the_wrong_length_is_refused() {
    // A ping's reply to a read: length 2 where 4 is due.
    let mut bus = Bus::new(Canned(hex("FF FF 01 02 00 FC").into()));
    assert!(matches!(
        bus.present_position(1),
        Err(Error::Length {
            expected: 4,
            got: 2
        })
    ));
}

#[test]
fn a_broadcast_write_reaches_every_servo() {
    let mut sim = SimBus::new(vec![SimServo::new(1, 0), SimServo::new(2, 0)]);
    sim.write_all(&packet(BROADCAST_ID, 0x03, &[register::TORQUE_ENABLE, 1]))
        .unwrap();
    assert_eq!(sim.torque_on(1), Some(true));
    assert_eq!(sim.torque_on(2), Some(true));
    let mut buf = [0u8; 1];
    assert!(
        sim.read_exact(&mut buf).is_err(),
        "a broadcast write gets no reply"
    );
}

// Recentring (the ST table, address 40: "write 128: calibrate any current
// position to 2048").

#[test]
fn centre_here_reads_the_middle_count_where_the_servo_stands() {
    let mut bus = stand();
    let a = bus.centre_here(2).unwrap();
    assert_eq!(a.value, 2048);
    assert_eq!(bus.present_position(2).unwrap().value, 2048);
    // The other servo is untouched.
    assert_eq!(bus.present_position(1).unwrap().value, 2048);
    // Nothing moved: switching the torque on holds it there.
    bus.set_torque(2, Torque::On).unwrap();
    assert_eq!(bus.present_position(2).unwrap().value, 2048);
}

#[test]
fn centre_here_opens_the_eprom_lock_around_the_write_and_closes_it() {
    let mut bus = stand();
    bus.centre_here(2).unwrap();
    let sent = bus.stream_mut().sent().to_vec();
    let writes: Vec<&[u8]> = sent
        .iter()
        .filter(|p| p[4] == instruction::WRITE)
        .map(|p| &p[5..p.len() - 1])
        .collect();
    assert_eq!(
        writes,
        vec![
            &[register::LOCK, 0][..],
            &[register::TORQUE_ENABLE, register::CENTRE_HERE][..],
            &[register::LOCK, 1][..],
        ]
    );
}

#[test]
fn a_centred_reading_survives_a_power_cycle() {
    let mut bus = stand();
    bus.stream_mut().turn_by_hand(2, 300);
    bus.centre_here(2).unwrap();
    bus.stream_mut().turn_by_hand(2, 2148);
    bus.stream_mut().power_cycle();
    assert_eq!(bus.present_position(2).unwrap().value, 2148);
}

#[test]
fn the_simulated_servo_loses_a_centring_written_with_the_lock_on() {
    // What the driver's unlock guards against: the shift is an EPROM
    // value, lost at power off unless the lock was open.
    let mut bus = stand();
    bus.write(2, register::TORQUE_ENABLE, &[register::CENTRE_HERE])
        .unwrap();
    assert_eq!(bus.present_position(2).unwrap().value, 2048);
    bus.stream_mut().power_cycle();
    assert_eq!(bus.present_position(2).unwrap().value, 1000);
}

/// A recentre with the shaft at raw 0 shifts the reading half a turn:
/// the simulated correction register holds that (0x0800, its sign bit
/// alone), so writing the word back keeps the reading, to the count, as
/// for any other shift (Norm 174 on #3052).
#[test]
fn the_simulated_correction_holds_a_shift_of_half_a_turn() {
    let mut bus = bus(vec![SimServo::new(1, 0)]);
    assert_eq!(bus.centre_here(1).unwrap().value, 2048);
    let correction = bus.position_correction(1).unwrap();
    assert_eq!(correction, 0x0800);
    assert!(bus.stream_mut().turn_by_hand(1, 3000));
    bus.forget_turns(1, correction).unwrap();
    assert_eq!(bus.present_position(1).unwrap().value, 3000);
    // Every other shift keeps the reading too.
    for start in [1u16, 1000, 2047, 2049, 4095] {
        let mut bus = super::tests::bus(vec![SimServo::new(1, start)]);
        bus.centre_here(1).unwrap();
        let correction = bus.position_correction(1).unwrap();
        assert!(bus.stream_mut().turn_by_hand(1, 3000));
        bus.forget_turns(1, correction).unwrap();
        assert_eq!(bus.present_position(1).unwrap().value, 3000, "from {start}");
    }
}

#[test]
fn the_speed_unit_is_read_from_register_18_on_the_wire() {
    let mut bus = stand();
    bus.speed_unit(1).unwrap();
    // 01 + 04 + 02 + 12 + 01 = 0x1A, inverted E5.
    assert_eq!(last_sent(&mut bus), hex("FF FF 01 04 02 12 01 E5"));
}

/// The ST table's phase bits: bit 2 the unit (0: 0.732 rpm, 50 counts a
/// second; 1: 0.0146 rpm, 1 count a second), bit 3 whether 0 is the top
/// speed; other bits change neither.
#[test]
fn the_phase_sets_the_speed_unit_and_what_0_means() {
    let unit = |p: u8| SpeedUnit::of_phase(p);
    assert_eq!(unit(0x00).counts_per_s, 50);
    assert_eq!(unit(0x04).counts_per_s, 1);
    assert!(!unit(0x00).zero_is_top);
    assert!(unit(0x08).zero_is_top);
    assert_eq!(unit(0x83), unit(0x00), "bits 0, 1 and 7 change neither");
    assert_eq!(unit(0x8F), unit(0x0C));
    let mut bus = stand();
    bus.stream_mut().set_phase(1, 0x0C);
    assert_eq!(bus.speed_unit(1).unwrap().value, unit(0x0C));
}

/// A speed is the nearest whole step, never 0 (the top speed or a stop)
/// and never past the register's top; the top speed is 0 only where the
/// phase makes 0 the top.
#[test]
fn a_speed_rounds_to_a_step_and_stays_in_the_register() {
    let coarse = SpeedUnit::of_phase(0x08);
    let fine = SpeedUnit::of_phase(0x0C);
    assert_eq!(coarse.speed(341.3), 7);
    assert_eq!(coarse.speed(324.9), 6);
    assert_eq!(coarse.speed(10.0), 1, "never 0");
    assert_eq!(fine.speed(341.3), 341);
    assert_eq!(fine.speed(0.2), 1);
    assert_eq!(fine.speed(1e9), MAX_SPEED);
    assert_eq!(coarse.top(), 0);
    assert_eq!(SpeedUnit::of_phase(0x00).top(), MAX_SPEED);
}

/// A new simulated servo's phase makes 0 its top speed, as a real
/// STS3215's did (bench session on #3052); one whose 0 is a stop doesn't
/// move to a goal at speed 0, and does once a speed is written.
#[test]
fn a_sim_servo_at_speed_0_stops_only_where_its_phase_says() {
    let mut bus = stand();
    assert!(bus.speed_unit(2).unwrap().value.zero_is_top);
    bus.set_goal_position(2, 1500).unwrap();
    assert_eq!(bus.present_position(2).unwrap().value, 1500);
    bus.stream_mut().set_phase(2, 0x00);
    bus.set_goal_position(2, 1600).unwrap();
    assert_eq!(bus.present_position(2).unwrap().value, 1500, "0 stops");
    bus.set_goal_speed(2, 7).unwrap();
    assert_eq!(bus.present_position(2).unwrap().value, 1600);
    assert_eq!(bus.stream_mut().last_speed(2), Some(7));
}
