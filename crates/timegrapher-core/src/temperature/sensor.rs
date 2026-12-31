//! The USB temperature sensor (#739): found when a person asks for it,
//! remembered by the port it is in, and read once a second on a thread of
//! its own, for the live figure and every take being recorded.
//!
//! The one kind read is a probe behind a USB serial chip that answers
//! Modbus RTU at 9600 baud, address 1: register 0 is its first channel,
//! in tenths of a degree, `7FFF` with no probe on it. Only that register is
//! read, and none is ever written. Its USB id is that of many other boards,
//! and it has no serial number, so it is known by a right answer once, then
//! by its port ([`Kept`]). The look for stands leaves that port out
//! ([`Kept::left_out`]).
//!
//! With [`SIM_ENV`] naming a file, a simulated sensor is plugged in too,
//! whose first word each second is what it answers ([`SimProbe`]).

use super::log::{median_c, ROW_S};
use crate::stand::feetech::ByteStream;
use crate::stand::pairing::StandId;
use crate::stand::port::{self, ControllerInfo, ControllerKey, Opened, Stream};
use crate::stand::store;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// The sensor's rate, bits per second.
const BAUD: u32 = 9600;

/// How long its answer may take: 33 ms was the most of 1,149 seen, and the
/// rest is room for a slower system.
const REPLY_WAIT: Duration = Duration::from_millis(200);

/// How often it is asked: it gives a new value once a second, and one asked
/// for sooner would count twice.
const EVERY: Duration = Duration::from_secs(1);

/// How many times a look asks each port, as a first answer can be lost
/// while the port opens.
const LOOK_ASKS: usize = 3;

/// What it is asked: address 1, function 3 (read), one register from 0.
const REQUEST: [u8; 6] = [1, 3, 0, 0, 0, 1];

/// How its answer starts: the same address and function, two bytes on.
const ANSWER: [u8; 3] = [1, 3, 2];

/// The register's value where no probe is on the channel.
const NO_PROBE: i16 = 0x7FFF;

/// The most readings kept for the takes recording: ten minutes, more than
/// any wait before sound that was heard is written.
const KEPT_READINGS: usize = 600;

/// The environment variable that names a simulated sensor's file.
pub(crate) const SIM_ENV: &str = "OTG_SIM_TEMPERATURE";

/// The simulated sensor's port.
const SIM_PORT: &str = "sim:temperature";

/// The file in the settings folder the sensor found is remembered in.
const KEPT_FILE: &str = "temperature-sensor.json";

/// Modbus's CRC-16 of `bytes`, low byte first, as it is sent.
fn crc(bytes: &[u8]) -> [u8; 2] {
    let sum = bytes.iter().fold(0xFFFF_u16, |crc, b| {
        (0..8).fold(crc ^ u16::from(*b), |c, _| match c & 1 {
            1 => (c >> 1) ^ 0xA001,
            _ => c >> 1,
        })
    });
    sum.to_le_bytes()
}

/// Ask the sensor on `port` its first channel's temperature, °C. None where
/// it has no probe there, or gives one no probe could
/// ([`super::TYPED_RANGE_C`]); an [`io::ErrorKind::InvalidData`] error where
/// the answer isn't well formed.
fn ask(port: &mut dyn ByteStream) -> io::Result<Option<f64>> {
    port.clear_input()?;
    port.write_all(&[&REQUEST[..], &crc(&REQUEST)].concat())?;
    let mut answer = [0; 7];
    port.read_exact(&mut answer)?;
    let (body, sum) = answer.split_at(5);
    if body[..3] != ANSWER || sum != crc(body) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let raw = i16::from_be_bytes([body[3], body[4]]);
    let c = f64::from(raw) / 10.0;
    Ok((raw != NO_PROBE && super::TYPED_RANGE_C.contains(&c)).then_some(c))
}

/// The sensor found, as it is remembered: its port, as a stand's controller
/// is ([`ControllerKey`]), and its USB ids, so that another kind of board
/// put there isn't taken for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kept {
    port: ControllerKey,
    usb_ids: Option<(u16, u16)>,
}

impl Kept {
    fn of(info: &ControllerInfo) -> Kept {
        Kept {
            port: info.key.clone(),
            usb_ids: info.usb_ids,
        }
    }

    /// Whether it is the port `info`.
    pub(crate) fn is(&self, info: &ControllerInfo) -> bool {
        info.has(&self.port) && info.usb_ids == self.usb_ids
    }

    /// The one remembered in the settings folder; none where there is
    /// none, or it can't be read.
    pub(crate) fn read() -> Option<Kept> {
        Kept::read_at(&kept_path()?)
    }

    fn read_at(p: &Path) -> Option<Kept> {
        serde_json::from_slice(&std::fs::read(p).ok()?).ok()
    }

    /// Of the ports `infos`, those that may be a stand's: all but the
    /// sensor's, which a look for stands would send servo requests to at
    /// the wrong rate (#4810).
    pub(crate) fn left_out(kept: Option<&Kept>, infos: &mut Vec<ControllerInfo>) {
        if let Some(kept) = kept {
            infos.retain(|i| !kept.is(i));
        }
    }
}

fn kept_path() -> Option<PathBuf> {
    crate::clockstore::config_dir().map(|d| d.join(KEPT_FILE))
}

/// One reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Reading {
    /// Its number, from 0, in the order read.
    pub(crate) number: u64,
    pub(crate) at: SystemTime,
    pub(crate) c: f64,
}

/// How the sensor is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    /// None has been found on this computer.
    #[default]
    NotFound,
    /// Its port is open, whether or not it answers.
    Connected,
    Unplugged,
    /// Linux gives its port to the `dialout` group alone.
    Refused,
    /// Its port didn't open for another reason: another program has it.
    NotOpened,
}

/// The sensor as it is now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Now {
    pub status: Status,
    /// The temperature, °C to a tenth: the median of the last 10 s, as a
    /// log's row is, so one stray reading never shows.
    pub c: Option<f64>,
    /// A look for one is under way.
    pub looking: bool,
    /// The last look found none.
    pub none_found: bool,
    /// Said where the one found can't be remembered, and why.
    pub not_kept: Option<String>,
}

#[derive(Default)]
struct State {
    now: Now,
    readings: VecDeque<Reading>,
    next: u64,
    /// A look asked for, not begun yet: the stands it leaves alone.
    asked: Option<Vec<StandId>>,
    /// The thread that reads it runs.
    runs: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

/// The computer's temperature sensor: one, for every station. A clone is
/// the same one.
#[derive(Clone, Default)]
pub struct Sensor(Arc<Shared>);

/// Told whenever what [`Sensor::now`] gives has changed.
pub type Changed = Box<dyn Fn() + Send>;

impl Sensor {
    fn state(&self) -> MutexGuard<'_, State> {
        (self.0.state.lock()).unwrap_or_else(PoisonError::into_inner)
    }

    /// Read the sensor found before, if any, from now on: no port is
    /// opened but its own.
    pub fn start(&self, changed: Changed) {
        if let Some(kept) = Kept::read() {
            self.run(Some(kept), changed);
        }
    }

    /// Look for a sensor on every USB serial port but those of the stands
    /// `stands` and of any kept on this computer, and read the first that
    /// answers as one does. It takes a moment: [`Now::looking`] meanwhile.
    pub fn look(&self, stands: Vec<StandId>, changed: Changed) {
        let mut s = self.state();
        s.asked = Some(stands);
        s.now.looking = true;
        s.now.none_found = false;
        let runs = s.runs;
        drop(s);
        self.0.wake.notify_all();
        if !runs {
            self.run(Kept::read(), changed);
        }
    }

    fn run(&self, kept: Option<Kept>, changed: Changed) {
        self.state().runs = true;
        let mut reader = Reader::new(self.clone(), System, kept, kept_path());
        std::thread::spawn(move || reader.run(&changed));
    }

    /// How it is now.
    pub fn now(&self) -> Now {
        self.now_at(SystemTime::now())
    }

    fn now_at(&self, at: SystemTime) -> Now {
        let s = self.state();
        let from = at.checked_sub(Duration::from_secs_f64(ROW_S));
        let mut last: Vec<f64> = (s.readings.iter())
            .filter(|r| r.at <= at && from.is_none_or(|f| r.at > f))
            .map(|r| r.c)
            .collect();
        let connected = s.now.status == Status::Connected;
        Now {
            c: median_c(&mut last).filter(|_| connected).map(super::tenth),
            ..s.now.clone()
        }
    }

    /// The readings from number `next` on that were read by `to`.
    pub(crate) fn read_since(&self, next: u64, to: SystemTime) -> Vec<Reading> {
        let s = self.state();
        let first = s.readings.partition_point(|r| r.number < next);
        (s.readings.range(first..))
            .filter(|r| r.at <= to)
            .copied()
            .collect()
    }

    /// Take in the reading `c`, °C, read at `at`.
    pub fn take(&self, at: SystemTime, c: f64) {
        let mut s = self.state();
        let number = s.next;
        s.next += 1;
        s.readings.push_back(Reading { number, at, c });
        if s.readings.len() > KEPT_READINGS {
            s.readings.pop_front();
        }
    }

    /// Change how it is: `change` is given what [`Sensor::now`] says, but
    /// for its figure, which is the readings'.
    pub fn set(&self, change: impl FnOnce(&mut Now)) {
        change(&mut self.state().now);
    }

    fn set_status(&self, status: Status) {
        self.set(|now| now.status = status);
    }
}

/// The computer's ports as the reader uses them; made up in tests.
trait Ports {
    fn list(&self) -> Vec<ControllerInfo>;
    fn open(&self, info: &ControllerInfo) -> Opened;
    /// The boards stands are kept for in the settings.
    fn stands(&self) -> Vec<ControllerKey>;
}

struct System;

impl Ports for System {
    fn list(&self) -> Vec<ControllerInfo> {
        let mut all = port::usb().unwrap_or_default();
        all.extend(SimProbe::plugged_in(std::env::var_os(SIM_ENV)));
        all
    }

    fn open(&self, info: &ControllerInfo) -> Opened {
        match std::env::var_os(SIM_ENV) {
            Some(file) if info.port == SIM_PORT => SimProbe::open(file.into()),
            _ => port::open_serial(&info.port, BAUD, REPLY_WAIT),
        }
    }

    fn stands(&self) -> Vec<ControllerKey> {
        let kept = store::path().and_then(|p| store::StandStore::load_from(&p).ok());
        let all = kept.unwrap_or_default().stands;
        all.into_iter().map(|s| s.controller).collect()
    }
}

/// Reads the sensor, and looks for one.
struct Reader<P> {
    sensor: Sensor,
    ports: P,
    kept: Option<Kept>,
    /// Where [`Reader::kept`] is kept.
    file: Option<PathBuf>,
    open: Option<Stream>,
}

impl<P: Ports> Reader<P> {
    fn new(sensor: Sensor, ports: P, kept: Option<Kept>, file: Option<PathBuf>) -> Self {
        Reader {
            sensor,
            ports,
            kept,
            file,
            open: None,
        }
    }

    /// Read it every [`EVERY`], and look for one when asked, until nothing
    /// else holds the sensor.
    fn run(&mut self, changed: &Changed) {
        let mut said = Now::default();
        let mut due = Instant::now();
        while Arc::strong_count(&self.sensor.0) > 1 {
            let asked = self.sensor.state().asked.take();
            match asked {
                Some(stands) => self.look(&stands),
                None => self.read(),
            }
            let now = self.sensor.now();
            if now != said {
                said = now;
                changed();
            }
            due = (due + EVERY).max(Instant::now());
            let mut s = self.sensor.state();
            while s.asked.is_none() {
                let Some(left) = due.checked_duration_since(Instant::now()) else {
                    break;
                };
                if left.is_zero() {
                    break;
                }
                let waited = self.sensor.0.wake.wait_timeout(s, left);
                s = waited.unwrap_or_else(PoisonError::into_inner).0;
            }
        }
    }

    /// One reading of the sensor remembered, its port opened first where
    /// it isn't.
    fn read(&mut self) {
        let Some(kept) = &self.kept else {
            return;
        };
        let plugged_in = |ports: &P| ports.list().into_iter().find(|i| kept.is(i));
        if self.open.is_none() {
            let status = match plugged_in(&self.ports).map(|i| self.ports.open(&i)) {
                None => Status::Unplugged,
                Some(Ok(port)) => {
                    self.open = Some(port);
                    Status::Connected
                }
                Some(Err(e)) => not_opened(&e),
            };
            self.sensor.set_status(status);
        }
        let Some(port) = &mut self.open else {
            return;
        };
        match ask(port) {
            Ok(Some(c)) => self.sensor.take(SystemTime::now(), c),
            Ok(None) => {}
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {}
            Err(e) => {
                let gone = plugged_in(&self.ports).is_none();
                if gone {
                    self.sensor.set_status(Status::Unplugged);
                }
                // One that only didn't answer is asked again.
                if gone || e.kind() != io::ErrorKind::TimedOut {
                    self.open = None;
                }
            }
        }
    }

    /// Ask every port that may be a sensor's, the one remembered first, and
    /// remember the first that answers as one. One remembered that is
    /// plugged in and doesn't is forgotten, so its port can be a stand's.
    fn look(&mut self, stands: &[StandId]) {
        self.open = None;
        let taken = self.ports.stands();
        let mut infos = self.ports.list();
        infos.retain(|i| {
            !taken
                .iter()
                .chain(stands.iter().map(|s| &s.controller))
                .any(|k| i.has(k))
        });
        infos.sort_by_key(|i| !self.kept.as_ref().is_some_and(|k| k.is(i)));
        let mut refused = false;
        let mut silent = false;
        let mut found = None;
        for info in infos {
            match self.ports.open(&info) {
                Ok(mut port) => {
                    // One with no probe on it answers, with no reading.
                    let mut answers = false;
                    let answer = (0..LOOK_ASKS).find_map(|_| {
                        let one = ask(&mut port).ok();
                        answers |= one.is_some();
                        one.flatten()
                    });
                    if let Some(c) = answer {
                        found = Some((info, port, c));
                        break;
                    }
                    silent |= !answers && self.kept.as_ref().is_some_and(|k| k.is(&info));
                }
                Err(e) => refused |= not_opened(&e) == Status::Refused,
            }
        }
        let none = found.is_none();
        let mut not_kept = None;
        if let Some((info, port, c)) = found {
            let kept = Kept::of(&info);
            if self.kept.as_ref() != Some(&kept) {
                not_kept = self.remember(&kept).err().map(|e| {
                    format!("The temperature sensor will have to be found again next time: {e}.")
                });
            }
            self.kept = Some(kept);
            self.open = Some(port);
            self.sensor.set_status(Status::Connected);
            self.sensor.take(SystemTime::now(), c);
        } else if refused {
            self.sensor.set_status(Status::Refused);
        } else if silent {
            self.kept = None;
            if let Some(p) = &self.file {
                let _ = std::fs::remove_file(p);
            }
            self.sensor.set_status(Status::NotFound);
        }
        let mut s = self.sensor.state();
        s.now.looking = s.asked.is_some();
        s.now.none_found = none;
        s.now.not_kept = not_kept;
    }

    fn remember(&self, kept: &Kept) -> Result<(), String> {
        let p = self.file.as_ref().ok_or("there is no settings folder")?;
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(kept).map_err(|e| e.to_string())? + "\n";
        crate::library::write_atomic(p, text.as_bytes())
    }
}

/// Why a port that is plugged in didn't open. On Linux a port refused is
/// one the user's groups don't reach; elsewhere, one another program has.
fn not_opened(e: &serialport::Error) -> Status {
    let refused = serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied);
    if cfg!(target_os = "linux") && e.kind() == refused {
        Status::Refused
    } else {
        Status::NotOpened
    }
}

/// What a simulated port answers a request with.
type Says = Box<dyn FnMut(&[u8]) -> io::Result<Vec<u8>> + Send>;

/// A simulated port.
struct SimPort {
    says: Says,
    answer: Vec<u8>,
}

impl SimPort {
    fn opened(says: Says) -> Opened {
        let answer = Vec::new();
        Ok(Box::new(SimPort { says, answer }))
    }
}

impl ByteStream for SimPort {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.answer = (self.says)(bytes)?;
        Ok(())
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        if self.answer.len() < buf.len() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        buf.copy_from_slice(&self.answer[..buf.len()]);
        Ok(())
    }

    fn clear_input(&mut self) -> io::Result<()> {
        self.answer.clear();
        Ok(())
    }

    fn set_reply_wait(&mut self, _: Duration) -> io::Result<()> {
        Ok(())
    }
}

/// A simulated sensor, so the app can be walked without one. The first word
/// of its file is read each time it is asked: a temperature (`22.4`), or
/// `none` (no probe on the channel), `bad` (a bad checksum), `silent`,
/// `unplugged` or `refused`. With no file it is unplugged.
struct SimProbe;

impl SimProbe {
    fn word(file: &Path) -> String {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let word = text.split_whitespace().next();
        word.unwrap_or("unplugged").to_string()
    }

    fn plugged_in(file: Option<std::ffi::OsString>) -> Option<ControllerInfo> {
        let word = SimProbe::word(Path::new(&file?));
        (word != "unplugged").then(|| ControllerInfo {
            port: SIM_PORT.into(),
            key: ControllerKey::Port(SIM_PORT.into()),
            product: Some("Simulated Temperature Sensor".into()),
            usb_ids: None,
        })
    }

    fn open(file: PathBuf) -> Opened {
        if SimProbe::word(&file) == "refused" {
            let kind = serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied);
            return Err(serialport::Error::new(kind, "refused"));
        }
        SimPort::opened(Box::new(move |_| {
            Ok(match &*SimProbe::word(&file) {
                "none" => answer(NO_PROBE),
                "bad" => [&answer(0)[..5], &[0, 0]].concat(),
                "unplugged" => return Err(io::ErrorKind::BrokenPipe.into()),
                word => (word.parse::<f64>().ok())
                    .map_or_else(Vec::new, |c| answer((c * 10.0).round() as i16)),
            })
        }))
    }
}

/// What a sensor that reads `raw` answers.
fn answer(raw: i16) -> Vec<u8> {
    let body = [&ANSWER[..], &raw.to_be_bytes()].concat();
    [&body[..], &crc(&body)].concat()
}

#[cfg(test)]
#[path = "sensor_tests.rs"]
mod tests;
