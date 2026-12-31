//! Stand controllers: the USB serial boards that drive a stand's servos
//! (#3030), listed and opened at the servo bus rate. With `OTG_SIM_STAND` set, simulated controllers are
//! listed too, so stand screens and tests run without hardware. With
//! `OTG_STAND_NO_USB` set, real USB boards are left out of the list, so a
//! test on a computer with a stand plugged in (the CI workstation) sees
//! only its simulated controllers.
//!
//! A controller is known by its USB serial number, or by where it is
//! plugged in when it reports none (#3030, "Identity"; #3220): the serial
//! number follows the board into another USB port, the place doesn't. On
//! Linux that place is the board's USB port path (`1-2.3`), read from
//! sysfs, since `/dev/ttyUSB0` and `/dev/ttyUSB1` are named in the order
//! boards are found; elsewhere it is the port's name, which the system
//! gives by USB port.

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::feetech::sim::{SimBus, SimServo};
use super::feetech::{ByteStream, MID_POSITION};
use crate::temperature::sensor::Kept;

/// The servo bus rate, bits per second: the ST table's factory setting
/// (address 6, baud rate code 0 = 1000000).
pub(crate) const BUS_BAUD: u32 = 1_000_000;

/// How long a reply may take before it counts as missing. A reply of a
/// few bytes takes well under a millisecond at [`BUS_BAUD`]; the rest is
/// the USB adapter's latency, which on some systems is 16 ms a packet.
pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_millis(100);

/// The environment variable that lists simulated controllers: a count,
/// 1 to [`MAX_SIM_CONTROLLERS`]; any other value that isn't empty gives one.
pub(crate) const SIM_ENV: &str = "OTG_SIM_STAND";

/// The environment variable that, set to any value but empty, has the
/// simulated controllers' servos take as long over a turn as real ones
/// do, so the Stand pane can be walked while the stand turns.
pub(crate) const SIM_PACED_ENV: &str = "OTG_SIM_STAND_PACED";

/// The environment variable that, set to any value but empty, leaves real
/// USB boards out of [`list`]: tests use it so a board plugged into the
/// computer running them doesn't make "the only controller" ambiguous.
pub(crate) const NO_USB_ENV: &str = "OTG_STAND_NO_USB";

/// The most simulated controllers [`SIM_ENV`] asks for.
pub(crate) const MAX_SIM_CONTROLLERS: usize = 8;

/// The bus IDs of a simulated controller's servos: tilt, then rotation.
/// The rotation servo is on bus ID 2, as on the prototype (#3030).
pub(crate) const SIM_TILT_ID: u8 = 1;
pub(crate) const SIM_ROTATION_ID: u8 = 2;

/// How a controller is known, kept with a stand's settings.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ControllerKey {
    /// The board's USB serial number.
    Serial(String),
    /// The port's name, for a board that reports no serial number: what
    /// every such board was kept by before #3220, and still is where its
    /// USB port path can't be read (not Linux).
    Port(String),
    /// The board's USB port path (`1-2.3`), for a board that reports no
    /// serial number, on Linux (#3220).
    UsbPort(String),
    /// A simulated controller, by its number from 1.
    Sim(usize),
}

impl ControllerKey {
    /// The key as one line of text, another for each key: what the app
    /// remembers a controller by once it has asked about it.
    pub(crate) fn text(&self) -> String {
        match self {
            ControllerKey::Serial(s) => format!("serial:{s}"),
            ControllerKey::Port(p) => format!("port:{p}"),
            ControllerKey::UsbPort(p) => format!("usb:{p}"),
            ControllerKey::Sim(n) => format!("sim:{n}"),
        }
    }
}

/// A controller found on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ControllerInfo {
    /// The port to open: a path, a COM name, or `sim:N`.
    pub(crate) port: String,
    pub(crate) key: ControllerKey,
    /// The USB product name, where the board gives one.
    pub(crate) product: Option<String>,
    /// USB vendor and product IDs.
    pub(crate) usb_ids: Option<(u16, u16)>,
}

impl ControllerInfo {
    /// Whether this controller is the one kept as `key`: its own key, or,
    /// for a board now known by its USB port path, the port name it was
    /// kept by before #3220, so a stand kept that way is still found.
    /// That old key can be another board's after a restart: see
    /// [`super::pairing::told_apart`].
    pub(crate) fn has(&self, key: &ControllerKey) -> bool {
        self.key == *key
            || matches!((&self.key, key),
                (ControllerKey::UsbPort(_), ControllerKey::Port(p)) if *p == self.port)
    }
}

/// Why a controller couldn't be listed or opened.
#[derive(Debug)]
pub(crate) enum PortError {
    /// The system's list of serial ports failed.
    List(String),
    /// The port didn't open.
    Open { port: String, why: String },
    /// No simulated controller of that number (`OTG_SIM_STAND` unset or
    /// smaller).
    NoSim(usize),
}

impl std::fmt::Display for PortError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PortError::List(why) => write!(f, "couldn't list serial ports: {why}"),
            PortError::Open { port, why } => write!(f, "couldn't open {port}: {why}"),
            PortError::NoSim(n) => write!(f, "no simulated stand controller {n} ({SIM_ENV})"),
        }
    }
}

impl std::error::Error for PortError {}

/// The USB serial ports on this computer that may be a stand's ([`usb`],
/// less the temperature sensor's, #739), then the simulated controllers
/// `OTG_SIM_STAND` asks for.
pub(crate) fn list() -> Result<Vec<ControllerInfo>, PortError> {
    let mut out = usb()?;
    Kept::left_out(Kept::read().as_ref(), &mut out);
    out.extend(sim_controllers(sim_count(
        std::env::var(SIM_ENV).ok().as_deref(),
    )));
    Ok(out)
}

/// The port of the temperature sensor remembered, which [`list`] leaves out,
/// where it is plugged in.
pub(crate) fn sensor() -> Option<String> {
    let kept = Kept::read()?;
    let on = usb().ok()?.into_iter().find(|i| kept.is(i))?;
    Some(on.port)
}

/// Every USB serial port on this computer, a temperature sensor's too (none
/// with `OTG_STAND_NO_USB` set), a board with no serial number by its USB
/// port path where it can be read. Ports that aren't USB (a built-in COM
/// port, Bluetooth) are left out: a stand controller is a USB board.
pub(crate) fn usb() -> Result<Vec<ControllerInfo>, PortError> {
    if usb_left_out(std::env::var(NO_USB_ENV).ok().as_deref()) {
        return Ok(Vec::new());
    }
    let ports = serialport::available_ports().map_err(|e| PortError::List(e.to_string()))?;
    let mut out = usb_controllers(ports);
    for c in &mut out {
        if let ControllerKey::Port(p) = &c.key {
            if let Some(path) = usb_port_of(p) {
                c.key = ControllerKey::UsbPort(path);
            }
        }
    }
    Ok(out)
}

/// The USB ports among `ports`, each known by its serial number or, when
/// it reports none, its path. One board listed twice (macOS lists
/// `/dev/cu.*` and `/dev/tty.*` for each, #3631) is one controller,
/// opened by its `cu.` name: the `tty.` one waits for a modem line a USB
/// board never raises.
fn usb_controllers(ports: Vec<serialport::SerialPortInfo>) -> Vec<ControllerInfo> {
    let mut out: Vec<ControllerInfo> = Vec::new();
    for c in usb_ports(ports) {
        match out.iter_mut().find(|o| o.key == c.key) {
            Some(o) => {
                if c.port.contains("/cu.") && !o.port.contains("/cu.") {
                    *o = c;
                }
            }
            None => out.push(c),
        }
    }
    out
}

fn usb_ports(ports: Vec<serialport::SerialPortInfo>) -> Vec<ControllerInfo> {
    ports
        .into_iter()
        .filter_map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(usb) => {
                let serial = usb
                    .serial_number
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let key = match serial {
                    Some(s) => ControllerKey::Serial(s),
                    None => ControllerKey::Port(p.port_name.replacen("/dev/tty.", "/dev/cu.", 1)),
                };
                Some(ControllerInfo {
                    port: p.port_name,
                    key,
                    product: usb.product.filter(|s| !s.trim().is_empty()),
                    usb_ids: Some((usb.vid, usb.pid)),
                })
            }
            _ => None,
        })
        .collect()
}

/// The USB port path of the serial port `port` (`/dev/ttyUSB0`), on
/// Linux; None elsewhere or where sysfs doesn't say.
fn usb_port_of(port: &str) -> Option<String> {
    if cfg!(target_os = "linux") {
        usb_port_in(Path::new("/sys"), port)
    } else {
        None
    }
}

/// [`usb_port_of`] with sysfs at `sys`: the USB interface
/// (`1-2.3:1.0`) the tty's device is, or sits under, without its
/// configuration and interface.
pub(crate) fn usb_port_in(sys: &Path, port: &str) -> Option<String> {
    let name = Path::new(port).file_name()?;
    let device = std::fs::canonicalize(sys.join("class/tty").join(name).join("device")).ok()?;
    device.ancestors().find_map(|a| {
        let (path, _) = a.file_name()?.to_str()?.split_once(':')?;
        crate::capture::usb_port_path(path).then(|| path.to_string())
    })
}

/// Whether the value of `OTG_STAND_NO_USB` leaves real USB boards out.
fn usb_left_out(value: Option<&str>) -> bool {
    value.is_some_and(|v| !v.trim().is_empty())
}

/// How many simulated controllers the value of `OTG_SIM_STAND` asks for.
fn sim_count(value: Option<&str>) -> usize {
    match value.map(str::trim) {
        None | Some("") => 0,
        Some(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=MAX_SIM_CONTROLLERS).contains(n))
            .unwrap_or(1),
    }
}

fn sim_controllers(count: usize) -> Vec<ControllerInfo> {
    (1..=count)
        .map(|n| ControllerInfo {
            port: format!("sim:{n}"),
            key: ControllerKey::Sim(n),
            product: Some(format!("Simulated Stand Controller {n}")),
            usb_ids: None,
        })
        .collect()
}

/// A byte stream to a controller's servos, which can move to another
/// thread.
pub(crate) type Stream = Box<dyn ByteStream + Send>;

impl<T: ByteStream + ?Sized> ByteStream for Box<T> {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        (**self).write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        (**self).read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        (**self).clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        (**self).set_reply_wait(wait)
    }
}

/// Open `info`'s port at [`BUS_BAUD`]. A simulated controller is opened
/// only while `OTG_SIM_STAND` still lists it.
pub(crate) fn open(info: &ControllerInfo) -> Result<Stream, PortError> {
    let sims = sim_count(std::env::var(SIM_ENV).ok().as_deref());
    let paced = std::env::var_os(SIM_PACED_ENV).is_some_and(|v| !v.is_empty());
    open_with(info, sims, paced)
}

/// [`open`] with `sims` simulated controllers listed, `paced` or not.
fn open_with(info: &ControllerInfo, sims: usize, paced: bool) -> Result<Stream, PortError> {
    match info.key {
        ControllerKey::Sim(n) => {
            if n == 0 || n > sims {
                return Err(PortError::NoSim(n));
            }
            Ok(Box::new(sim_stream(n, paced)))
        }
        _ => open_serial(&info.port, BUS_BAUD, REPLY_TIMEOUT).map_err(|e| PortError::Open {
            port: info.port.clone(),
            why: e.to_string(),
        }),
    }
}

/// A port opened, or why it didn't.
pub(crate) type Opened = Result<Stream, serialport::Error>;

/// Open the serial port `port` at `baud`, a reply waited for at most `wait`.
pub(crate) fn open_serial(port: &str, baud: u32, wait: Duration) -> Opened {
    let port = serialport::new(port, baud).timeout(wait).open()?;
    Ok(Box::new(SerialStream(port)))
}

/// A serial port as the servo driver's byte stream.
struct SerialStream(Box<dyn serialport::SerialPort>);

impl ByteStream for SerialStream {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        io::Write::write_all(&mut self.0, bytes)?;
        io::Write::flush(&mut self.0)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        io::Read::read_exact(&mut self.0, buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.0
            .clear(serialport::ClearBuffer::Input)
            .map_err(io::Error::other)
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.0.set_timeout(wait).map_err(io::Error::other)
    }
}

/// Simulated controller `n`'s bus, one per process, so a stand moved
/// through one opening is still there at the next; its first opening says
/// whether it is `paced`.
fn sim_bus(n: usize, paced: bool) -> Arc<Mutex<SimBus>> {
    static BUSES: OnceLock<Mutex<HashMap<usize, Arc<Mutex<SimBus>>>>> = OnceLock::new();
    let mut buses = BUSES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    buses
        .entry(n)
        .or_insert_with(|| {
            let bus = SimBus::new(vec![
                SimServo::new(SIM_TILT_ID, MID_POSITION),
                SimServo::new(SIM_ROTATION_ID, MID_POSITION),
            ]);
            let bus = if paced { bus.paced() } else { bus };
            Arc::new(Mutex::new(bus))
        })
        .clone()
}

/// A stream to simulated controller `n`'s bus.
pub(crate) fn sim_stream(n: usize, paced: bool) -> SharedSim {
    SharedSim(sim_bus(n, paced))
}

/// A simulated bus shared between openings, and with a test that looks
/// at the servos or turns them by hand.
#[derive(Clone)]
pub(crate) struct SharedSim(pub(crate) Arc<Mutex<SimBus>>);

impl SharedSim {
    /// A stream to a bus of its own, not the process's simulated
    /// controllers: for tests.
    pub(crate) fn new(bus: SimBus) -> Self {
        SharedSim(Arc::new(Mutex::new(bus)))
    }

    /// The bus, to look at or change.
    pub(crate) fn bus(&self) -> std::sync::MutexGuard<'_, SimBus> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl ByteStream for SharedSim {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.bus().write_all(bytes)
    }
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.bus().read_exact(buf)
    }
    fn clear_input(&mut self) -> io::Result<()> {
        self.bus().clear_input()
    }
    fn set_reply_wait(&mut self, wait: Duration) -> io::Result<()> {
        self.bus().set_reply_wait(wait)
    }
}

#[cfg(test)]
#[path = "port_tests.rs"]
mod tests;
