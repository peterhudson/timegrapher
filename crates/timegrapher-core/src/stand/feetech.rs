//! Feetech STS serial bus servos (the STS3215 in a motorised stand), clean
//! room from the maker's public documents (#2807, #3030).
//!
//! What this module speaks is the instruction and status packet protocol of
//! Feetech's "Serial Bus Smart Control servo Communication Protocol Manual"
//! (Shenzhen Feetech, V1.01, 2019-02-19; cited below as "the manual"), and
//! the register addresses of the ST (magnetic encoder) series memory table
//! as Waveshare publishes it for the ST3215, its branding of the STS3215
//! ("ST Servo - Memory Table Explanation", docs.waveshare.com; cited as
//! "the ST table"). Where Feetech's own documents also give an address, the
//! constant says so. Nothing here comes from any other program's source.
//!
//! The driver works over [`ByteStream`], so it has no serial port of its
//! own: [`super::port`] opens the controller's serial port, and [`sim`] is
//! a bus of simulated servos for tests and for walks without hardware.
//!
//! Positions here are the servo's raw counts. Which count is which angle,
//! and which moves are allowed, is the stand geometry's business
//! ([`super::geometry`]); no angle and no wrap-around rule lives in this
//! module.

pub(crate) mod sim;
#[cfg(test)]
mod tests;

use std::fmt;
use std::io;

/// Two 0xFF bytes start every packet, both ways (the manual, section 1.1).
const HEADER: [u8; 2] = [0xFF, 0xFF];

/// The ID every servo listens to at once (the manual, section 1.1). Only a
/// ping answers on it, and only when one servo is on the bus.
pub(crate) const BROADCAST_ID: u8 = 0xFE;

/// The highest ID a servo can have (the manual, section 1.1: 0 to 253).
pub(crate) const MAX_ID: u8 = 0xFD;

/// The highest raw position count: the encoder reads one turn as
/// 0 to 4095 (Feetech ST-3215 product specification, "0→4095"; the ST
/// table, addresses 9 and 11). A goal above it is outside the one turn
/// position mode reads.
pub(crate) const MAX_POSITION: u16 = 4095;

/// The count a servo reads where it was when told [`register::CENTRE_HERE`]
/// (the ST table, address 40: "calibrate any current position to 2048"):
/// half a turn from the encoder's seam either way.
pub(crate) const MID_POSITION: u16 = 2048;

/// Bytes of noise skipped while looking for a reply's header before the
/// reply counts as missing. A reply is at most 6 bytes plus the data asked
/// for; a stray byte or two from a line that was just opened is normal, a
/// stream with no header in 64 bytes is not a servo talking.
const MAX_NOISE_BYTES: usize = 64;

/// The most data bytes one write carries: the length byte counts the
/// address, the data and 2 more, and is one byte (the manual, section 1.1).
const MAX_WRITE_BYTES: usize = 252;

/// The most bytes one read asks for: the reply's length byte counts the
/// data and 2 more.
const MAX_READ_BYTES: u8 = 253;

/// Instruction codes (the manual, section 1.3).
mod instruction {
    pub(super) const PING: u8 = 0x01;
    pub(super) const READ: u8 = 0x02;
    pub(super) const WRITE: u8 = 0x03;
}

/// Register addresses (the ST table). Two-byte values are low byte first
/// (the ST table, and the manual's section 1.3.2 example).
pub(crate) mod register {
    /// Servo ID, EPROM, 0 to 253. The manual (section 1.3.3) also gives 5.
    pub(crate) const ID: u8 = 5;
    /// Phase, EPROM, one byte of flags (the ST table, address 18, and its
    /// bit table in section 2.4). Two of them say what
    /// [`GOAL_SPEED`] means: bit 2, the speed unit (0: 0.732 rpm, 1:
    /// 0.0146 rpm), and bit 3, the speed mode (0: speed 0 stops, 1:
    /// speed 0 is the top speed). Read only here.
    pub(crate) const PHASE: u8 = 18;
    /// Position correction, EPROM, 2 bytes (the ST table, address 31):
    /// the counts the reading is shifted by, bit 11 its sign. A recentre
    /// ([`CENTRE_HERE`]) rewrites it; on a real STS3215 the reading is the
    /// shaft's count less it, to the count (bench, #3056).
    pub(crate) const POSITION_CORRECTION: u8 = 31;
    /// Torque switch: 0 off, 1 on, and [`CENTRE_HERE`] (the ST table:
    /// "write 128: calibrate any current position to 2048"). Feetech's
    /// ST-3215 specification also names address 40 for that.
    pub(crate) const TORQUE_ENABLE: u8 = 40;
    /// The value written to [`TORQUE_ENABLE`] that makes the servo read
    /// its present position as [`super::MID_POSITION`] from then on.
    pub(crate) const CENTRE_HERE: u8 = 128;
    /// Target position, 2 bytes. The manual (section 1.3.3) also gives 0x2A.
    pub(crate) const GOAL_POSITION: u8 = 42;
    /// Running speed, 2 bytes, the most a move to a goal turns at, in
    /// the unit [`PHASE`] sets ([`super::SpeedUnit`]); 0 is the servo's top
    /// speed or a stop, as [`PHASE`] says. A real STS3215 read 0 after
    /// power on and moved at its top speed (bench session on #3052).
    /// Every move writes it, so nothing relies on what it held before.
    pub(crate) const GOAL_SPEED: u8 = 46;
    /// EPROM lock flag: 0 lets an EPROM write (the ID) survive power off,
    /// 1 (the power-on value) does not.
    pub(crate) const LOCK: u8 = 55;
    /// Current position, 2 bytes, read only. The manual (section 1.3.2)
    /// reads it at 0x38 too.
    pub(crate) const PRESENT_POSITION: u8 = 56;
    /// Moving flag, read only: 1 while moving to the target, 0 once there.
    pub(crate) const MOVING: u8 = 66;
}

/// The status byte a servo sends in every reply (the ST table, address 65,
/// "Servo status"). Zero means no fault.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status(pub(crate) u8);

impl Status {
    /// Input voltage out of range (bit 0).
    pub(crate) fn voltage(self) -> bool {
        self.0 & 0x01 != 0
    }
    /// Magnetic encoder fault (bit 1).
    pub(crate) fn encoder(self) -> bool {
        self.0 & 0x02 != 0
    }
    /// Overheating (bit 2).
    pub(crate) fn temperature(self) -> bool {
        self.0 & 0x04 != 0
    }
    /// Overcurrent (bit 3).
    pub(crate) fn current(self) -> bool {
        self.0 & 0x08 != 0
    }
    /// Overload (bit 5).
    pub(crate) fn overload(self) -> bool {
        self.0 & 0x20 != 0
    }
    /// No fault bit set.
    pub(crate) fn is_clear(self) -> bool {
        self.0 == 0
    }
}

/// What a servo's running speed ([`register::GOAL_SPEED`]) counts in,
/// from its phase byte ([`register::PHASE`]). The ST table gives the
/// unit as 0.732 rpm ("0.732RPM = 50 steps/second") or 0.0146 rpm: one
/// turn is 4096 counts, so those are 50 counts a second and 1 count a
/// second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpeedUnit {
    /// Counts a second one step of the register stands for.
    pub(crate) counts_per_s: u16,
    /// Whether a speed of 0 means the top speed rather than a stop.
    pub(crate) zero_is_top: bool,
}

impl SpeedUnit {
    /// Phase bit 2: the speed unit.
    const FINE_UNIT: u8 = 0x04;
    /// Phase bit 3: the speed mode.
    const ZERO_IS_TOP: u8 = 0x08;

    /// The unit a phase byte `phase` sets.
    pub(crate) fn of_phase(phase: u8) -> Self {
        SpeedUnit {
            counts_per_s: if phase & Self::FINE_UNIT != 0 { 1 } else { 50 },
            zero_is_top: phase & Self::ZERO_IS_TOP != 0,
        }
    }

    /// The register value nearest `counts_per_s`, at least one step (0
    /// would be the top speed or a stop) and at most the register's top,
    /// 32767 (bit 15 is the direction).
    pub(crate) fn speed(self, counts_per_s: f64) -> u16 {
        let steps = (counts_per_s / f64::from(self.counts_per_s)).round();
        // In range, so the cast is exact.
        steps.clamp(1.0, f64::from(MAX_SPEED)) as u16
    }

    /// The register value for the servo's top speed: 0 where the phase
    /// says so, otherwise the register's top, above any speed the servo
    /// reaches.
    pub(crate) fn top(self) -> u16 {
        if self.zero_is_top {
            0
        } else {
            MAX_SPEED
        }
    }
}

/// The highest running speed the register takes: bit 15 is the direction.
pub(crate) const MAX_SPEED: u16 = 0x7FFF;

/// A value read from or confirmed by a servo, with the status byte it sent.
/// A fault bit doesn't stop the command (a torque-off must still go
/// through on an overloaded servo), so the caller sees both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Answer<T> {
    pub(crate) value: T,
    pub(crate) status: Status,
}

/// Torque on or off. Off is the state while a stand measures (#3030): the
/// motor makes no sound for the microphone to hear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Torque {
    Off,
    On,
}

/// What went wrong talking to a servo.
#[derive(Debug)]
pub(crate) enum Error {
    /// A release command failed or its reply reported a fault.
    Release { id: u8, cause: Box<Error> },
    /// The caller withdrew permission before the packet went out.
    NotSent,
    /// A servo reported a fault during a planned move (#3142).
    Fault { id: u8, status: Status },
    /// The byte stream failed.
    Io(io::Error),
    /// No reply came before the stream's timeout.
    NoReply,
    /// Bytes came, but no packet header within [`MAX_NOISE_BYTES`].
    NoHeader,
    /// The reply's checksum is wrong.
    Checksum,
    /// The reply came from another ID than the one asked.
    WrongId { asked: u8, got: u8 },
    /// The reply's length doesn't fit what was asked.
    Length { expected: u8, got: u8 },
    /// An argument the protocol can't carry (an ID above 253, a position
    /// above 4095, a read or write of no bytes or more than a packet holds).
    Argument(&'static str),
    /// Setting a bus ID that another servo already answers to.
    IdTaken(u8),
}

/// Include both the reason for stopping and which release could not be
/// confirmed, whether the failure was on the bus or in the controller.
pub(super) fn release_error(cause: impl fmt::Display, id: u8) -> String {
    format!("{cause}. Torque release of bus ID {id} was not confirmed")
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Release { id, cause } => f.write_str(&release_error(cause, *id)),
            Error::Fault { id, status } => write!(
                f,
                "servo on bus ID {id} reported fault bits 0x{:02x}",
                status.0
            ),
            Error::NotSent => write!(f, "the command was not sent"),
            Error::Io(e) => write!(f, "servo bus: {e}"),
            Error::NoReply => write!(f, "servo didn't answer"),
            Error::NoHeader => write!(f, "servo bus: no packet in the bytes received"),
            Error::Checksum => write!(f, "servo reply failed its checksum"),
            Error::WrongId { asked, got } => {
                write!(f, "asked servo {asked}, servo {got} answered")
            }
            Error::Length { expected, got } => {
                write!(f, "servo reply length {got}, expected {expected}")
            }
            Error::Argument(what) => write!(f, "{what}"),
            Error::IdTaken(id) => write!(f, "a servo already answers to ID {id}"),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    /// Whether the reply went missing or came garbled: none came, no
    /// header was found, its checksum, ID or length was wrong. The command
    /// may be sent again; a failed stream or a refused argument would fail
    /// the same way twice (#3059).
    pub(crate) fn reply_lost(&self) -> bool {
        matches!(
            self,
            Error::NoReply
                | Error::NoHeader
                | Error::Checksum
                | Error::WrongId { .. }
                | Error::Length { .. }
        )
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        if matches!(
            e.kind(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        ) {
            Error::NoReply
        } else {
            Error::Io(e)
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Finish every cleanup write. A fault reported while restoring the
/// servo must veto retry even when the first command went unanswered.
fn checked_writes<const N: usize>(writes: [Result<Status>; N]) -> Result<()> {
    let mut first = None;
    for error in writes.into_iter().filter_map(Result::err) {
        if matches!(error, Error::Fault { .. }) {
            return Err(error);
        }
        first.get_or_insert(error);
    }
    first.map_or(Ok(()), Err)
}

/// A half-duplex byte stream to the servos: a serial port at the bus rate,
/// or [`sim::SimBus`].
pub(crate) trait ByteStream {
    /// Send every byte.
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Fill `buf`, or fail with [`io::ErrorKind::TimedOut`] when the bytes
    /// don't come within the stream's timeout.
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()>;
    /// Drop any bytes waiting to be read (a late reply to an earlier
    /// command), so the next reply read is the next command's.
    fn clear_input(&mut self) -> io::Result<()>;
}

/// The checksum of a packet's body, ID through the last parameter: the low
/// byte of the sum, inverted (the manual, section 1.1).
pub(crate) fn checksum(body: &[u8]) -> u8 {
    !body.iter().fold(0u8, |sum, b| sum.wrapping_add(*b))
}

/// The bytes of one instruction packet: header, ID, length (parameters
/// plus 2), instruction, parameters, checksum (the manual, section 1.1).
pub(crate) fn packet(id: u8, instruction: u8, params: &[u8]) -> Vec<u8> {
    let length = u8::try_from(params.len() + 2).expect("a packet carries under 254 parameters");
    let mut out = Vec::with_capacity(params.len() + 6);
    out.extend_from_slice(&HEADER);
    out.extend_from_slice(&[id, length, instruction]);
    out.extend_from_slice(params);
    out.push(checksum(&out[2..]));
    out
}

/// A two-byte register value as the servo stores it, low byte first.
fn word_bytes(value: u16) -> [u8; 2] {
    value.to_le_bytes()
}

/// A two-byte position or speed as the ST table defines it: bit 15 is the
/// direction, the low 15 bits the size.
pub(crate) fn signed_word(low: u8, high: u8) -> i16 {
    let raw = u16::from_le_bytes([low, high]);
    let size = i16::try_from(raw & 0x7FFF).expect("15 bits fit an i16");
    if raw & 0x8000 == 0 {
        size
    } else {
        -size
    }
}

/// One reply as read off the bus: who sent it, its status, its data.
#[derive(Debug, PartialEq, Eq)]
struct Reply {
    id: u8,
    status: Status,
    params: Vec<u8>,
}

/// Servos on one bus.
pub(crate) struct Bus<S: ByteStream> {
    stream: S,
    /// While making a planned turn, a fault on even one reply matters,
    /// including setup commands whose callers normally use only the data.
    pub(super) check_faults: bool,
}

impl<S: ByteStream> Bus<S> {
    pub(crate) fn new(stream: S) -> Self {
        Bus {
            stream,
            check_faults: false,
        }
    }

    /// The stream, for its owner to close or reconfigure.
    pub(crate) fn stream_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    /// Whether a servo answers to `id`: `Ok(None)` when nothing answers.
    pub(crate) fn ping(&mut self, id: u8) -> Result<Option<Status>> {
        check_id(id)?;
        match self.transact(id, instruction::PING, &[], 0, || true) {
            Ok(reply) => Ok(Some(reply.status)),
            Err(Error::NoReply) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `len` bytes from `address` up.
    pub(crate) fn read(&mut self, id: u8, address: u8, len: u8) -> Result<Answer<Vec<u8>>> {
        self.read_if(id, address, len, || true)
    }

    fn read_if(
        &mut self,
        id: u8,
        address: u8,
        len: u8,
        allowed: impl FnOnce() -> bool,
    ) -> Result<Answer<Vec<u8>>> {
        check_id(id)?;
        if len == 0 || len > MAX_READ_BYTES {
            return Err(Error::Argument("a read is 1 to 253 bytes"));
        }
        let reply = self.transact(id, instruction::READ, &[address, len], len, allowed)?;
        Ok(Answer {
            value: reply.params,
            status: reply.status,
        })
    }

    /// Write `data` from `address` up, and wait for the servo to confirm.
    pub(crate) fn write(&mut self, id: u8, address: u8, data: &[u8]) -> Result<Status> {
        self.write_if(id, address, data, || true)
    }

    fn write_if(
        &mut self,
        id: u8,
        address: u8,
        data: &[u8],
        allowed: impl FnOnce() -> bool,
    ) -> Result<Status> {
        check_id(id)?;
        if data.is_empty() || data.len() > MAX_WRITE_BYTES {
            return Err(Error::Argument("a write is 1 to 252 bytes"));
        }
        let mut params = Vec::with_capacity(data.len() + 1);
        params.push(address);
        params.extend_from_slice(data);
        Ok(self
            .transact(id, instruction::WRITE, &params, 0, allowed)?
            .status)
    }

    /// One byte at `address`.
    pub(crate) fn read_byte(&mut self, id: u8, address: u8) -> Result<Answer<u8>> {
        let a = self.read(id, address, 1)?;
        Ok(Answer {
            value: a.value[0],
            status: a.status,
        })
    }

    /// Two bytes at `address`, as an unsigned register value.
    pub(crate) fn read_word(&mut self, id: u8, address: u8) -> Result<Answer<u16>> {
        let a = self.read(id, address, 2)?;
        Ok(Answer {
            value: u16::from_le_bytes([a.value[0], a.value[1]]),
            status: a.status,
        })
    }

    /// What the servo's running speed counts in, from its phase byte.
    pub(crate) fn speed_unit(&mut self, id: u8) -> Result<Answer<SpeedUnit>> {
        let a = self.read_byte(id, register::PHASE)?;
        Ok(Answer {
            value: SpeedUnit::of_phase(a.value),
            status: a.status,
        })
    }

    /// Switch the servo's torque on or off.
    pub(crate) fn set_torque(&mut self, id: u8, torque: Torque) -> Result<Status> {
        self.set_torque_if(id, torque, || true)
    }

    /// Check permission at the point of transmission.
    pub(super) fn set_torque_if(
        &mut self,
        id: u8,
        torque: Torque,
        allowed: impl FnOnce() -> bool,
    ) -> Result<Status> {
        let value = match torque {
            Torque::Off => 0,
            Torque::On => 1,
        };
        self.write_if(id, register::TORQUE_ENABLE, &[value], allowed)
    }

    /// Whether the servo's torque is on.
    pub(crate) fn torque(&mut self, id: u8) -> Result<Answer<Torque>> {
        let a = self.read_byte(id, register::TORQUE_ENABLE)?;
        let value = if a.value == 0 {
            Torque::Off
        } else {
            Torque::On
        };
        Ok(Answer {
            value,
            status: a.status,
        })
    }

    /// Send the servo toward raw count `position` (0 to [`MAX_POSITION`]).
    pub(crate) fn set_goal_position(&mut self, id: u8, position: u16) -> Result<Status> {
        self.set_goal_position_if(id, position, || true)
    }

    /// Check permission at the point of transmission.
    pub(super) fn set_goal_position_if(
        &mut self,
        id: u8,
        position: u16,
        allowed: impl FnOnce() -> bool,
    ) -> Result<Status> {
        if position > MAX_POSITION {
            return Err(Error::Argument("a goal position is 0 to 4095"));
        }
        self.write_if(id, register::GOAL_POSITION, &word_bytes(position), allowed)
    }

    /// The speed of the next moves, in the units of [`register::GOAL_SPEED`];
    /// 0 is the servo's maximum. Bit 15 is the direction, so 32767 is the top.
    pub(crate) fn set_goal_speed(&mut self, id: u8, speed: u16) -> Result<Status> {
        if speed > MAX_SPEED {
            return Err(Error::Argument("a goal speed is 0 to 32767"));
        }
        self.write(id, register::GOAL_SPEED, &word_bytes(speed))
    }

    /// The raw count the encoder reads now, as the servo reports it (bit 15
    /// a direction, so it can be negative in modes other than position).
    pub(crate) fn present_position(&mut self, id: u8) -> Result<Answer<i16>> {
        self.present_position_if(id, || true)
    }

    pub(super) fn present_position_if(
        &mut self,
        id: u8,
        allowed: impl FnOnce() -> bool,
    ) -> Result<Answer<i16>> {
        let a = self.read_if(id, register::PRESENT_POSITION, 2, allowed)?;
        Ok(Answer {
            value: signed_word(a.value[0], a.value[1]),
            status: a.status,
        })
    }

    /// Whether the servo is still moving toward its goal.
    pub(crate) fn is_moving(&mut self, id: u8) -> Result<Answer<bool>> {
        self.is_moving_if(id, || true)
    }

    pub(super) fn is_moving_if(
        &mut self,
        id: u8,
        allowed: impl FnOnce() -> bool,
    ) -> Result<Answer<bool>> {
        let a = self.read_if(id, register::MOVING, 1, allowed)?;
        Ok(Answer {
            value: a.value[0] != 0,
            status: a.status,
        })
    }

    /// Give the servo on `id` the bus ID `new_id`, kept through power off:
    /// unlock the EPROM, write the ID, lock it again at the new ID, and
    /// ping the new ID to confirm. Refuses when a servo already answers to
    /// `new_id`, since two servos on one ID can't be told apart again.
    pub(crate) fn set_id(&mut self, id: u8, new_id: u8) -> Result<()> {
        check_id(id)?;
        check_id(new_id)?;
        if id == new_id {
            return Ok(());
        }
        if self.ping(new_id)?.is_some() {
            return Err(Error::IdTaken(new_id));
        }
        self.write(id, register::LOCK, &[0])?;
        // Which ID signs the reply to an ID write isn't documented; take it
        // from either.
        self.send(id, instruction::WRITE, &[register::ID, new_id], || true)?;
        let reply = self.receive(0)?;
        if reply.id != id && reply.id != new_id {
            return Err(Error::WrongId {
                asked: new_id,
                got: reply.id,
            });
        }
        self.write(new_id, register::LOCK, &[1])?;
        match self.ping(new_id)? {
            Some(_) => Ok(()),
            None => Err(Error::NoReply),
        }
    }

    /// Make the servo on `id` read its present position as
    /// [`MID_POSITION`], so the encoder's seam sits half a turn from where
    /// it stands. The EPROM lock is opened around it, as for the ID: the
    /// ST table doesn't say whether this survives power off with the lock
    /// on, so it is never left to chance. Gives the count read after.
    pub(crate) fn centre_here(&mut self, id: u8) -> Result<Answer<i16>> {
        check_id(id)?;
        self.unlock_correction(id)?;
        let centred = self.write(id, register::TORQUE_ENABLE, &[register::CENTRE_HERE]);
        let locked = self.write(id, register::LOCK, &[1]);
        checked_writes([centred, locked])?;
        self.present_position(id)
    }

    /// Make the servo on `id` forget the turns it was turned through by
    /// hand while limp, keeping its frame (#3056). A real STS3215 counts
    /// the turns its shaft passes the encoder's seam while its torque is
    /// off; after a hand turn across the seam its own target is a turn
    /// from the count it reports, so even a goal of where it stands sends
    /// it most of a turn the long way. A recentre ([`register::CENTRE_HERE`])
    /// clears that count, and writing the correction it replaced back puts
    /// the reading where it was, to the count (bench, #3056; rewriting the
    /// correction alone doesn't clear it). Torque stays off. Two EPROM
    /// writes, inside one unlock. `correction` is the one to keep, read
    /// with [`Bus::position_correction`] before the first try: it is
    /// written back whatever the recentre answered (a lost reply needn't
    /// mean the recentre didn't land, and writing it back is harmless if
    /// it didn't), so a caller that keeps it can try again and lose
    /// nothing (Norm 174 on #3052).
    pub(crate) fn forget_turns(&mut self, id: u8, correction: u16) -> Result<()> {
        check_id(id)?;
        self.unlock_correction(id)?;
        let centred = self.write(id, register::TORQUE_ENABLE, &[register::CENTRE_HERE]);
        let restored = self.write(id, register::POSITION_CORRECTION, &word_bytes(correction));
        let locked = self.write(id, register::LOCK, &[1]);
        checked_writes([centred, restored, locked])
    }

    /// Both ways of recentring need the correction writable. An unlock
    /// can land even when its reply is missing or reports a fault.
    fn unlock_correction(&mut self, id: u8) -> Result<()> {
        if let Err(error) = self.write(id, register::LOCK, &[0]) {
            let locked = self.write(id, register::LOCK, &[1]);
            return checked_writes([Err(error), locked]);
        }
        Ok(())
    }

    /// The position correction register's word on `id`, as it stands.
    pub(crate) fn position_correction(&mut self, id: u8) -> Result<u16> {
        Ok(self.read_word(id, register::POSITION_CORRECTION)?.value)
    }

    /// Send one packet and read its reply, which must come from `id` and
    /// carry `data_len` bytes of data.
    fn transact(
        &mut self,
        id: u8,
        instruction: u8,
        params: &[u8],
        data_len: u8,
        allowed: impl FnOnce() -> bool,
    ) -> Result<Reply> {
        self.send(id, instruction, params, allowed)?;
        let reply = self.receive(data_len)?;
        if reply.id != id {
            return Err(Error::WrongId {
                asked: id,
                got: reply.id,
            });
        }
        if self.check_faults && !reply.status.is_clear() {
            return Err(Error::Fault {
                id,
                status: reply.status,
            });
        }
        Ok(reply)
    }

    fn send(
        &mut self,
        id: u8,
        instruction: u8,
        params: &[u8],
        allowed: impl FnOnce() -> bool,
    ) -> Result<()> {
        let bytes = packet(id, instruction, params);
        self.stream.clear_input()?;
        // Even clearing the serial buffer can block. Leave no bus operation
        // between the caller's check and handing these bytes to the port.
        if !allowed() {
            return Err(Error::NotSent);
        }
        self.stream.write_all(&bytes)?;
        Ok(())
    }

    /// Read one status packet with `data_len` bytes of data (the manual,
    /// section 1.2: header, ID, length, status, data, checksum).
    fn receive(&mut self, data_len: u8) -> Result<Reply> {
        let id = self.read_to_id()?;
        let mut length = [0u8; 1];
        self.stream.read_exact(&mut length)?;
        let length = length[0];
        let expected = data_len + 2;
        if length != expected {
            return Err(Error::Length {
                expected,
                got: length,
            });
        }
        let mut rest = vec![0u8; usize::from(length)];
        self.stream.read_exact(&mut rest)?;
        let (sum, body) = rest.split_last().expect("length is at least 2");
        let mut summed = vec![id, length];
        summed.extend_from_slice(body);
        if checksum(&summed) != *sum {
            return Err(Error::Checksum);
        }
        Ok(Reply {
            id,
            status: Status(body[0]),
            params: body[1..].to_vec(),
        })
    }

    /// Skip stray bytes up to the header and return the ID after it. A run
    /// of more than two 0xFF is still one header: no ID is 0xFF.
    fn read_to_id(&mut self) -> Result<u8> {
        let mut ffs = 0usize;
        let mut byte = [0u8; 1];
        for _ in 0..MAX_NOISE_BYTES + HEADER.len() + 1 {
            self.stream.read_exact(&mut byte)?;
            match byte[0] {
                0xFF => ffs += 1,
                id if ffs >= HEADER.len() => return Ok(id),
                _ => ffs = 0,
            }
        }
        Err(Error::NoHeader)
    }
}

fn check_id(id: u8) -> Result<()> {
    if id > MAX_ID {
        return Err(Error::Argument("a servo ID is 0 to 253"));
    }
    Ok(())
}
