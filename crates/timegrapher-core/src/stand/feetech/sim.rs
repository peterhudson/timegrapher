//! A bus of simulated STS servos behind [`ByteStream`], for tests and for
//! walking stand screens without hardware (`OTG_SIM_STAND`, S3a).
//!
//! Each servo keeps a register file and answers the packets the manual
//! describes: ping, read and write, replying unless the packet went to the
//! broadcast ID (a broadcast ping answers). A packet with a bad checksum
//! gets no reply. With torque on, a goal is reached at once; with torque
//! off the servo stays where it is and can be turned by hand. The ID and
//! the EPROM lock behave as the ST table says: an ID written while the lock
//! is 1 is lost at the next power cycle.
//!
//! Writing 128 to the torque switch recentres as the ST table says, and
//! the shift survives a power cycle only if the EPROM lock was 0 (the
//! table doesn't say; the driver unlocks around it either way).
//!
//! As a real STS3215 does (bench, #3056): a goal write switches the
//! torque on; the position correction (address 31) holds the shift, bit
//! 11 its sign, and writing it shifts the reading; and a servo turned by
//! hand across the encoder's seam while limp keeps that turn
//! ([`SimBus::turn_by_hand_across`]), so its next goal is reached the
//! long way round, most of a turn, until a recentre clears it.
//!
//! A servo can be made to sag when its torque goes off, at once or a few
//! counts each time its position is read ([`SimBus::set_sag`]), as a tilt
//! servo under a watch head does (#3059).
//!
//! The running speed (address 46) means what the phase byte (address 18)
//! says: a speed of 0 stops a servo whose phase doesn't make 0 its top
//! speed, and it then doesn't move to its goal. A new servo's phase makes
//! 0 its top speed, as a real STS3215 moved at its top speed with 0 there
//! (bench session on #3052). The reference stand's phase is 0x0C, the
//! fine unit: a 350° move at 30°/s took 11.8 s (#3199). Tests set each
//! phase ([`SimBus::set_phase`]). The goal is
//! still reached at once, at any speed; the speed each move went at is
//! kept ([`SimBus::last_speed`]). The speed goes back to 0 at power off.
//!
//! A paced bus ([`SimBus::paced`]) takes its time instead: each read of a
//! moving servo's position finds it as far on as its speed takes it
//! between two checks of a move ([`ARRIVAL_POLL`]), so a move takes as
//! many checks as on a real stand, and no clock is needed.
//!
//! Faults to test the driver's checks can be queued: a dropped reply, a
//! corrupted checksum, stray bytes before the header, and status bits.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use super::super::controller::ARRIVAL_POLL;
use super::super::port::REPLY_TIMEOUT;
use super::{
    checksum, instruction, packet, register, ByteStream, SpeedUnit, BROADCAST_ID, HEADER,
    MAX_POSITION, MID_POSITION,
};

/// Counts in one turn.
const COUNTS: u16 = MAX_POSITION + 1;

/// What the next reply from the bus does wrong, once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// No reply at all.
    Drop,
    /// The checksum byte is off by one.
    BadChecksum,
    /// These bytes come before the reply.
    Noise(Vec<u8>),
    /// The reply comes signed with another ID.
    SignAs(u8),
    /// The instruction itself is lost on the way: nothing is done and
    /// nothing answers. Taken in turn with the replies' faults.
    Unheard,
}

/// One simulated servo.
#[derive(Clone, Debug)]
pub(crate) struct SimServo {
    /// The ID it answers to now.
    id: u8,
    /// The ID it comes back with after a power cycle.
    saved_id: u8,
    registers: [u8; 128],
    /// The status byte it sends in every reply.
    status: u8,
    /// Counts the reading is shifted by from the shaft's own count, and
    /// what its EPROM kept of that through a power cycle.
    offset: u16,
    saved_offset: u16,
    /// Turns the shaft was turned through the seam by hand while limp,
    /// + up through 4095 to 0: the servo's own target is that far off.
    turns: i32,
    /// The longest way it has turned to a goal, counts.
    longest: u32,
    /// Counts the reading moves by when its torque goes off (+ up).
    sag: i16,
    /// The most counts of that sag each read of its position sees; 0 for
    /// all at once.
    sag_per_read: u16,
    /// Counts of sag still to come (+ up).
    sagging: i16,
    /// The running speed register when it last moved to a goal.
    last_speed: Option<u16>,
    /// It answers but its shaft doesn't turn: a goal leaves it where it
    /// is, not moving (tests: a step that comes back without moving).
    stuck: bool,
    /// Counts short of its goal it stops at, its moving flag clear (a
    /// servo held off its goal by something that reads zero speed).
    short: u16,
    /// A raw count its shaft can't turn past, as one blocked by a part
    /// in the way: a move to a goal beyond it stops there.
    block: Option<u16>,
    /// It takes its time to a goal ([`SimBus::paced`]), and the counts it
    /// still has to go (+ up).
    paced: bool,
    to_go: i32,
    /// Counts it turns between two reads of its position at most, at any
    /// speed; 0 for [`Self::paced`]'s word ([`SimBus::set_crawl`]).
    crawl: u16,
    /// The raw load it reads at each step of its next moves, in order;
    /// [`MOVING_LOAD`] once they run out ([`SimBus::set_loads`]).
    loads: VecDeque<u16>,
}

/// A simulated servo's firmware and servo versions, as it reports them.
pub(crate) const SIM_FIRMWARE: (u8, u8) = (3, 10);
pub(crate) const SIM_SERVO: (u8, u8) = (9, 3);
/// A simulated servo's supply, 0.1 V, and its temperature, °C.
pub(crate) const SIM_VOLTAGE_DV: u8 = 74;
pub(crate) const SIM_TEMPERATURE_C: u8 = 25;
/// What a paced servo reads as it moves, made up: its load, 0.1 %, and its
/// current, in 6.5 mA steps.
const MOVING_LOAD: u16 = 86;
const MOVING_CURRENT: u16 = 21;

/// Phase bit 3 (the ST table, section 2.4): a speed of 0 is the top speed.
const ZERO_IS_TOP: u8 = 0x08;

impl SimServo {
    /// A servo as it comes from the factory with ID `id`, its shaft at raw
    /// count `position`, torque off and the EPROM locked.
    pub(crate) fn new(id: u8, position: u16) -> Self {
        let mut registers = [0u8; 128];
        registers[usize::from(register::ID)] = id;
        registers[usize::from(register::LOCK)] = 1;
        let mut servo = SimServo {
            id,
            saved_id: id,
            registers,
            status: 0,
            offset: 0,
            saved_offset: 0,
            turns: 0,
            longest: 0,
            sag: 0,
            sag_per_read: 0,
            sagging: 0,
            last_speed: None,
            stuck: false,
            short: 0,
            block: None,
            paced: false,
            to_go: 0,
            crawl: 0,
            loads: VecDeque::new(),
        };
        servo.registers[usize::from(register::PHASE)] = ZERO_IS_TOP;
        // What it reports of itself (Stand pane Details, #3342): made-up
        // values of the kind an STS3215 gives, so a walk shows each one.
        for (r, v) in [
            (register::FIRMWARE_MAJOR, SIM_FIRMWARE.0),
            (register::FIRMWARE_MAJOR + 1, SIM_FIRMWARE.1),
            (register::SERVO_MAJOR, SIM_SERVO.0),
            (register::SERVO_MAJOR + 1, SIM_SERVO.1),
            (register::MAX_TEMPERATURE, 70),
            (register::MIN_VOLTAGE, 40),
            (register::MAX_VOLTAGE, 80),
            (register::UNLOAD_CONDITION, register::UNLOAD_OVERLOAD),
            (register::HOLDING_TORQUE, 20),
            (register::PROTECTION_TIME, 200),
            (register::OVERLOAD_TORQUE, 80),
            (register::PRESENT_VOLTAGE, SIM_VOLTAGE_DV),
            (register::PRESENT_TEMPERATURE, SIM_TEMPERATURE_C),
        ] {
            servo.registers[usize::from(r)] = v;
        }
        servo.set_word(register::MAX_TORQUE, 1000);
        servo.set_word(register::PRESENT_POSITION, position);
        servo.set_word(register::GOAL_POSITION, position);
        servo
    }

    fn word(&self, address: u8) -> u16 {
        let a = usize::from(address);
        u16::from_le_bytes([self.registers[a], self.registers[a + 1]])
    }

    fn set_word(&mut self, address: u8, value: u16) {
        let a = usize::from(address);
        self.registers[a..a + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn torque_on(&self) -> bool {
        self.registers[usize::from(register::TORQUE_ENABLE)] != 0
    }

    fn write(&mut self, address: u8, data: &[u8]) {
        let start = usize::from(address);
        let Some(end) = start.checked_add(data.len()).filter(|e| *e <= 128) else {
            return;
        };
        if start == usize::from(register::TORQUE_ENABLE) && data[0] == register::CENTRE_HERE {
            self.centre_here();
            return;
        }
        let old_offset = self.offset;
        let was_on = self.torque_on();
        self.registers[start..end].copy_from_slice(data);
        let touched = |r: u8| (start..end).contains(&usize::from(r));
        if touched(register::POSITION_CORRECTION) {
            self.offset = from_correction(self.word(register::POSITION_CORRECTION));
            if self.registers[usize::from(register::LOCK)] == 0 {
                self.saved_offset = self.offset;
            }
            let present = self.word(register::PRESENT_POSITION);
            let shaft = (present + old_offset) % COUNTS;
            self.set_word(
                register::PRESENT_POSITION,
                (shaft + COUNTS - self.offset) % COUNTS,
            );
        }
        // A goal write switches the torque on, as on a real STS3215.
        if touched(register::GOAL_POSITION) {
            self.registers[usize::from(register::TORQUE_ENABLE)] = 1;
        }
        if touched(register::ID) {
            self.id = self.registers[usize::from(register::ID)];
            if self.registers[usize::from(register::LOCK)] == 0 {
                self.saved_id = self.id;
            }
        }
        if touched(register::GOAL_POSITION)
            || touched(register::TORQUE_ENABLE)
            || touched(register::GOAL_SPEED)
        {
            self.follow_goal();
        }
        if was_on && !self.torque_on() && self.sag != 0 {
            // Limp, it sags; its goal stays where it was.
            if self.sag_per_read == 0 {
                self.shift_reading(self.sag);
            } else {
                self.sagging = self.sag;
            }
        }
        if self.torque_on() {
            self.sagging = 0;
        }
    }

    /// Move the reading `counts` (+ up), round one turn.
    fn shift_reading(&mut self, counts: i16) {
        let present = i32::from(self.word(register::PRESENT_POSITION));
        let moved = (present + i32::from(counts)).rem_euclid(i32::from(COUNTS));
        self.set_word(
            register::PRESENT_POSITION,
            u16::try_from(moved).expect("one turn fits a u16"),
        );
    }

    /// Before a read of its position, a servo on its way goes on, and one
    /// still sagging sags its next few counts.
    fn move_on(&mut self, address: u8, len: u8) {
        let start = usize::from(address);
        let reads_position =
            (start..start + usize::from(len)).contains(&usize::from(register::PRESENT_POSITION));
        if !reads_position {
            return;
        }
        if self.to_go != 0 {
            let unit = SpeedUnit::of_phase(self.registers[usize::from(register::PHASE)]);
            let per_s = f64::from(self.word(register::GOAL_SPEED)) * f64::from(unit.counts_per_s);
            let step = match self.crawl {
                0 => ((per_s * ARRIVAL_POLL.as_secs_f64()).round() as i32).max(1),
                crawl => i32::from(crawl),
            };
            self.go(self.to_go.clamp(-step, step));
        }
        if self.sagging == 0 {
            return;
        }
        let step = i16::try_from(self.sag_per_read).unwrap_or(i16::MAX);
        let now = self.sagging.clamp(-step, step);
        self.sagging -= now;
        self.shift_reading(now);
    }

    /// Go `counts` of what is left to go, and read as moving until there
    /// is none left.
    fn go(&mut self, counts: i32) {
        self.to_go -= counts;
        self.shift_reading(i16::try_from(counts).expect("under a turn"));
        let moving = self.to_go != 0;
        let speed = self.word(register::GOAL_SPEED);
        self.registers[usize::from(register::MOVING)] = u8::from(moving);
        let load = match moving {
            true => self.loads.pop_front().unwrap_or(MOVING_LOAD),
            false => 0,
        };
        for (r, v) in [
            (register::PRESENT_SPEED, speed),
            (register::PRESENT_LOAD, load),
            (register::PRESENT_CURRENT, MOVING_CURRENT),
        ] {
            self.set_word(r, if moving { v } else { 0 });
        }
    }

    /// The ST table's "calibrate any current position to 2048": the
    /// reading shifts so the shaft reads [`MID_POSITION`] where it is,
    /// the goal with it so nothing moves, and the torque goes off. The
    /// shift is kept through a power cycle only if the EPROM lock was 0.
    fn centre_here(&mut self) {
        let present = self.word(register::PRESENT_POSITION);
        let shift = (present + COUNTS - MID_POSITION) % COUNTS;
        self.offset = (self.offset + shift) % COUNTS;
        if self.registers[usize::from(register::LOCK)] == 0 {
            self.saved_offset = self.offset;
        }
        self.registers[usize::from(register::TORQUE_ENABLE)] = 0;
        self.set_word(register::PRESENT_POSITION, MID_POSITION);
        self.set_word(register::GOAL_POSITION, MID_POSITION);
        self.set_word(register::POSITION_CORRECTION, to_correction(self.offset));
        self.turns = 0;
    }

    /// With torque on, the servo goes to its goal, the long way round by
    /// any turns it was turned through by hand, unless its speed is a stop.
    fn follow_goal(&mut self) {
        if self.to_go != 0 {
            // Let go, or sent elsewhere, on its way: from where it is now.
            self.to_go = 0;
            self.go(0);
        }
        let speed = self.word(register::GOAL_SPEED);
        let stops = speed == 0 && self.registers[usize::from(register::PHASE)] & ZERO_IS_TOP == 0;
        if self.stuck {
            self.registers[usize::from(register::MOVING)] = 0;
        } else if self.torque_on() && !stops {
            let goal = self.word(register::GOAL_POSITION);
            let present = self.word(register::PRESENT_POSITION);
            if goal != present || self.turns != 0 {
                self.last_speed = Some(speed);
            }
            let way = i32::from(goal) - i32::from(present) - self.turns * i32::from(COUNTS);
            self.longest = self.longest.max(way.unsigned_abs());
            self.turns = 0;
            let short = i32::from(self.short);
            let stops_short = short != 0 && way != 0;
            let way = match stops_short {
                true => way.signum() * (way.abs() - short).max(0),
                false => way,
            };
            let goal = match stops_short {
                true => (i32::from(present) + way).rem_euclid(i32::from(COUNTS)) as u16,
                false => goal,
            };
            let goal = match self.block {
                Some(b) if b != present && (present.min(goal)..=present.max(goal)).contains(&b) => {
                    b
                }
                _ => goal,
            };
            if self.paced && speed != 0 || self.crawl != 0 {
                self.to_go = i32::from(goal) - i32::from(present);
                self.go(0);
                return;
            }
            self.set_word(register::PRESENT_POSITION, goal);
            self.registers[usize::from(register::MOVING)] = 0;
        } else {
            self.registers[usize::from(register::MOVING)] = 0;
        }
    }

    fn read(&self, address: u8, len: u8) -> Option<Vec<u8>> {
        let start = usize::from(address);
        let end = start + usize::from(len);
        self.registers.get(start..end).map(<[u8]>::to_vec)
    }
}

/// Servos on one simulated bus.
#[derive(Debug, Default)]
pub(crate) struct SimBus {
    servos: Vec<SimServo>,
    pending: VecDeque<u8>,
    faults: VecDeque<Fault>,
    /// Every packet sent to the bus, in order.
    sent: Vec<Vec<u8>>,
    /// How long a reply is waited for ([`ByteStream::set_reply_wait`]),
    /// and how long the replies that never came were, in all.
    reply_wait: Duration,
    waited: Duration,
}

impl SimBus {
    pub(crate) fn new(servos: Vec<SimServo>) -> Self {
        SimBus {
            servos,
            reply_wait: REPLY_TIMEOUT,
            ..SimBus::default()
        }
    }

    /// This bus, its servos taking their time to a goal wherever their
    /// speed isn't 0 (the module's words).
    pub(crate) fn paced(mut self) -> Self {
        for s in &mut self.servos {
            s.paced = true;
        }
        self
    }

    /// How long the replies that never came were waited for, in all.
    #[cfg(test)]
    pub(crate) fn waited(&self) -> Duration {
        self.waited
    }

    /// Make the next reply go wrong as `fault` says.
    pub(crate) fn queue_fault(&mut self, fault: Fault) {
        self.faults.push_back(fault);
    }

    /// Every packet sent to the bus so far.
    pub(crate) fn sent(&self) -> &[Vec<u8>] {
        &self.sent
    }

    /// Make the servo now on `id` answer but not turn (`stuck`), or turn
    /// again.
    #[cfg(test)]
    pub(crate) fn set_stuck(&mut self, id: u8, stuck: bool) {
        if let Some(s) = self.servo_mut(id) {
            s.stuck = stuck;
        }
    }

    /// The raw loads the servo now on `id` reads at each step of its next
    /// moves, its direction bit in them ([`register::PRESENT_LOAD`]).
    #[cfg(test)]
    pub(crate) fn set_loads(&mut self, id: u8, loads: &[u16]) {
        if let Some(s) = self.servo_mut(id) {
            s.loads = loads.iter().copied().collect();
        }
    }

    /// Make the servo now on `id` stop `counts` short of each goal, its
    /// moving flag clear, as one held against something that reads zero
    /// speed; 0 to go to its goals again.
    #[cfg(test)]
    pub(crate) fn set_short(&mut self, id: u8, counts: u16) {
        if let Some(s) = self.servo_mut(id) {
            s.short = counts;
        }
    }

    /// Block the servo now on `id` at raw count `at`, so a move past it
    /// stops there, its moving flag clear; `None` to free it.
    #[cfg(test)]
    pub(crate) fn set_block(&mut self, id: u8, at: Option<u16>) {
        if let Some(s) = self.servo_mut(id) {
            s.block = at;
        }
    }

    /// The servo on `id` turns at most `counts` between two reads of its
    /// position, at any speed, so a test can act part way through a move.
    #[cfg(any(test, feature = "sim"))]
    pub(crate) fn set_crawl(&mut self, id: u8, counts: u16) {
        if let Some(s) = self.servo_mut(id) {
            s.crawl = counts;
        }
    }

    /// Set the status byte the servo now on `id` sends.
    pub(crate) fn set_status(&mut self, id: u8, status: u8) {
        if let Some(s) = self.servo_mut(id) {
            s.status = status;
        }
    }

    /// Leave the servo now on `id` on its way to raw count `goal`, as slow
    /// as it turns.
    #[cfg(feature = "sim")]
    pub(crate) fn leave_turning(&mut self, id: u8, goal: u16) {
        if let Some(s) = self.servo_mut(id) {
            s.write(register::GOAL_SPEED, &1u16.to_le_bytes());
            s.write(register::GOAL_POSITION, &goal.to_le_bytes());
        }
    }

    /// Turn the servo now on `id` by hand to raw count `position`. A servo
    /// with torque on holds, so this returns false and nothing moves.
    pub(crate) fn turn_by_hand(&mut self, id: u8, position: u16) -> bool {
        match self.servo_mut(id) {
            Some(s) if !s.torque_on() => {
                s.set_word(register::PRESENT_POSITION, position);
                true
            }
            _ => false,
        }
    }

    /// Turn the servo now on `id` by hand to raw count `position`, through
    /// the encoder's seam `across` times (+ up through 4095 to 0): the
    /// servo keeps those turns. False when its torque is on.
    pub(crate) fn turn_by_hand_across(&mut self, id: u8, position: u16, across: i32) -> bool {
        let turned = self.turn_by_hand(id, position);
        if let (true, Some(s)) = (turned, self.servo_mut(id)) {
            s.turns += across;
        }
        turned
    }

    #[cfg(test)]
    /// Make the servo now on `id` move `counts` (+ up) each time its
    /// torque goes off, as a tilt servo under a watch head sags (#3059):
    /// at once with `per_read` 0, else at most `per_read` counts before
    /// each read of its position.
    pub(crate) fn set_sag(&mut self, id: u8, counts: i16, per_read: u16) {
        if let Some(s) = self.servo_mut(id) {
            s.sag = counts;
            s.sag_per_read = per_read;
        }
    }

    /// The longest way, in counts, the servo now on `id` has turned to a
    /// goal.
    pub(crate) fn longest_way(&self, id: u8) -> Option<u32> {
        self.servos.iter().find(|s| s.id == id).map(|s| s.longest)
    }

    /// Switch the bus off and on: torque off, lock back to 1, and each
    /// servo back on the ID its EPROM kept.
    pub(crate) fn power_cycle(&mut self) {
        for s in &mut self.servos {
            // An offset the EPROM didn't keep is lost: the reading goes
            // back to what the shaft's own count gives.
            let present = s.word(register::PRESENT_POSITION);
            let lost = (s.offset + COUNTS - s.saved_offset) % COUNTS;
            s.set_word(register::PRESENT_POSITION, (present + lost) % COUNTS);
            s.offset = s.saved_offset;
            s.id = s.saved_id;
            s.registers[usize::from(register::ID)] = s.saved_id;
            s.registers[usize::from(register::LOCK)] = 1;
            s.registers[usize::from(register::TORQUE_ENABLE)] = 0;
            s.set_word(register::GOAL_SPEED, 0);
            let present = s.word(register::PRESENT_POSITION);
            s.set_word(register::GOAL_POSITION, present);
        }
        self.pending.clear();
    }

    /// Give the servo now on `id` the phase byte `phase` (EPROM, as if
    /// set at the factory or with Feetech's own tool).
    pub(crate) fn set_phase(&mut self, id: u8, phase: u8) {
        if let Some(s) = self.servo_mut(id) {
            s.registers[usize::from(register::PHASE)] = phase;
        }
    }

    /// Write `bytes` into the registers of the servo now on `id` from
    /// `address`, as the servo itself would set them (its present load,
    /// current, speed), not as a command: nothing else follows.
    #[cfg(test)]
    pub(crate) fn set_registers(&mut self, id: u8, address: u8, bytes: &[u8]) {
        if let Some(s) = self.servo_mut(id) {
            let a = usize::from(address);
            s.registers[a..a + bytes.len()].copy_from_slice(bytes);
        }
    }

    /// The running speed register of the servo now on `id` when it last
    /// moved to a goal; `None` if it hasn't moved.
    pub(crate) fn last_speed(&self, id: u8) -> Option<u16> {
        self.servos
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.last_speed)
    }

    /// The torque register of the servo now on `id`.
    pub(crate) fn torque_on(&self, id: u8) -> Option<bool> {
        self.servos
            .iter()
            .find(|s| s.id == id)
            .map(SimServo::torque_on)
    }

    /// The counts the reading of the servo now on `id` is shifted by from
    /// its shaft's own count: the shaft is at the reading plus this.
    #[cfg(test)]
    pub(crate) fn offset(&self, id: u8) -> Option<u16> {
        self.servos.iter().find(|s| s.id == id).map(|s| s.offset)
    }

    /// The raw count the servo now on `id` sits at.
    pub(crate) fn position(&self, id: u8) -> Option<u16> {
        self.servos
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.word(register::PRESENT_POSITION))
    }

    fn servo_mut(&mut self, id: u8) -> Option<&mut SimServo> {
        self.servos.iter_mut().find(|s| s.id == id)
    }

    /// Act on one packet and queue the replies it gets.
    fn handle(&mut self, bytes: &[u8]) {
        let Some((id, op, params)) = parse(bytes) else {
            return;
        };
        if matches!(self.faults.front(), Some(Fault::Unheard)) {
            self.faults.pop_front();
            return;
        }
        let broadcast = id == BROADCAST_ID;
        let mut replies = Vec::new();
        for s in self.servos.iter_mut().filter(|s| broadcast || s.id == id) {
            let signer = s.id;
            let data = match op {
                instruction::PING => Some(Vec::new()),
                instruction::READ if params.len() == 2 => {
                    s.move_on(params[0], params[1]);
                    s.read(params[0], params[1])
                }
                instruction::WRITE if params.len() >= 2 => {
                    s.write(params[0], &params[1..]);
                    Some(Vec::new())
                }
                _ => None,
            };
            let answers = !broadcast || op == instruction::PING;
            if let (Some(data), true) = (data, answers) {
                // A status packet has the instruction packet's layout,
                // the status byte where the instruction goes.
                replies.push(packet(signer, s.status, &data));
            }
        }
        for r in replies {
            self.queue_reply(r);
        }
    }

    fn queue_reply(&mut self, mut bytes: Vec<u8>) {
        match self.faults.pop_front() {
            Some(Fault::Drop | Fault::Unheard) => return,
            Some(Fault::BadChecksum) => {
                let last = bytes.len() - 1;
                bytes[last] = bytes[last].wrapping_add(1);
            }
            Some(Fault::Noise(noise)) => self.pending.extend(noise),
            Some(Fault::SignAs(other)) => {
                bytes[2] = other;
                let last = bytes.len() - 1;
                bytes[last] = checksum(&bytes[2..last]);
            }
            None => {}
        }
        self.pending.extend(bytes);
    }
}

/// A shift of half a turn, which 11 bits of size can't hold.
const HALF_TURN: u16 = COUNTS / 2;

/// The correction register's value for a reading shifted by `offset`
/// counts: the shift taken as -2047 to 2047, its size with bit 11 for a
/// negative one (bench, #3056: 0x0F62 is -1890). Half a turn (a recentre
/// with the shaft at raw 0) is the sign bit alone, 0x0800, so the sim's
/// register and its shift agree for every offset (Norm 174 on #3052);
/// what a real servo writes for it is not known (bench list).
fn to_correction(offset: u16) -> u16 {
    let offset = offset % COUNTS;
    if offset == HALF_TURN {
        return 0x0800;
    }
    let c = i32::from(offset);
    let c = if c > i32::from(HALF_TURN) {
        c - i32::from(COUNTS)
    } else {
        c
    };
    let size = u16::try_from(c.unsigned_abs()).expect("under half a turn fits 11 bits");
    if c < 0 {
        size | 0x0800
    } else {
        size
    }
}

/// The shift, 0 to 4095 counts, a correction register value gives:
/// 0x0800 is half a turn, as [`to_correction`] writes it.
fn from_correction(value: u16) -> u16 {
    let size = value & 0x07FF;
    match (value & 0x0800 != 0, size) {
        (true, 0) => HALF_TURN,
        (true, _) => COUNTS - size,
        (false, _) => size,
    }
}

/// ID, instruction and parameters of a well-formed instruction packet.
fn parse(bytes: &[u8]) -> Option<(u8, u8, &[u8])> {
    let (head, rest) = bytes.split_at_checked(HEADER.len())?;
    if head != HEADER {
        return None;
    }
    let (&sum, body) = rest.split_last()?;
    let [id, length, op, params @ ..] = body else {
        return None;
    };
    if usize::from(*length) != params.len() + 2 || checksum(body) != sum {
        return None;
    }
    Some((*id, *op, params))
}

impl ByteStream for SimBus {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.sent.push(bytes.to_vec());
        self.handle(bytes);
        Ok(())
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if self.pending.len() < buf.len() {
            self.pending.clear();
            self.waited += self.reply_wait;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "no reply"));
        }
        for b in buf.iter_mut() {
            *b = self.pending.pop_front().expect("length checked");
        }
        Ok(())
    }

    fn clear_input(&mut self) -> io::Result<()> {
        self.pending.clear();
        Ok(())
    }

    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.reply_wait = wait;
        Ok(())
    }
}
