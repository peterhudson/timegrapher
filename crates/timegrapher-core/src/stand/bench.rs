//! What `timegrapher stand` does (#3030, S3b): list the stand controllers
//! on this computer, read their servos, jog one, move a stand set up to a
//! position or to angles, switch the torque off, give a servo another bus
//! ID, and wiggle one so the user (or a microphone) can tell which it is.
//!
//! Every move goes through [`Controller::run`], so it starts from where
//! the servo is and ends with its torque off. A servo that a stand in the
//! store has set up moves only inside its limits ([`Axis::jog`],
//! [`Axis::plan`], [`Stand::plan`]); one that isn't set up yet moves
//! along its raw counts by a jog step at most [`MAX_UNSET_JOG_DEG`], and
//! never across the encoder's seam. Each report says what was read and
//! what moved, in words and as JSON, so the CLI only prints it.
//!
//! [`Stand::plan`]: super::geometry::Stand::plan

use std::fmt;
use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

use super::controller::{self, ControlError, Controller, Pace, REST_DEG};
#[cfg(any(test, feature = "sim"))]
use super::feetech::ByteStream;
use super::feetech::{Answer, Present, SpeedUnit, Status, MAX_ID};
use super::geometry::{
    self, Angles, Axis, Move, PlanError, Reading, Role, Stand, StandError, Unreached,
};
use super::live::{Feed, Heaviest, Live};
use super::port::{self, ControllerInfo, ControllerKey, PortError};
use super::setup::{angle_words, Pose};
use super::store::{self, StandSettings, StandStore};
use super::turn::{self, Ids, Leg, Refused};
use crate::session::Position;

/// The bus IDs read, released or searched when none are given: 0 to this.
/// A servo comes from the factory on ID 1 and the prototype uses 1 and 2;
/// a search of every ID (0 to 253) takes a reply timeout for each that
/// doesn't answer, about 25 s, so it is asked for on its own.
pub(crate) const SCAN_UP_TO: u8 = 20;

/// How far a wiggle turns a servo and back, degrees: "a few degrees"
/// (#3030, Wiggle and Find), enough to see on the stand and to hear.
pub(crate) const WIGGLE_DEG: f64 = 5.0;

/// How near its home a servo must read for Which Motor's next wiggle
/// to aim back at it ([`Bench::nudge`]), degrees: the most a limp servo
/// rests from its goal and still arrived ([`REST_DEG`]), so a sag goes
/// back and a servo jogged since starts a new home where it is.
const NUDGE_HOME_DEG: f64 = REST_DEG;

/// The pause between one wiggle and the next.
pub(crate) const WIGGLE_PAUSE: Duration = Duration::from_millis(500);

/// The most wiggles one command makes: half a minute of them.
pub const MAX_WIGGLES: u32 = 60;

/// The longest pause between two reads of `timegrapher stand read
/// --every`, milliseconds: a minute (#3199).
pub const MAX_READ_EVERY_MS: u32 = 60_000;

/// The longest `timegrapher stand read --for` keeps reading, seconds: an
/// hour (#3199).
pub const MAX_READ_FOR_S: f64 = 3600.0;

/// The largest jog of a servo that isn't set up, degrees: with no limits
/// known, one step is at most Set Up's largest jog step (#3030, Jog:
/// 0.1, 1, 5 or 15°).
pub(crate) const MAX_UNSET_JOG_DEG: f64 = 15.0;

/// The words for a servo's role.
pub(crate) fn role_name(role: Role) -> &'static str {
    match role {
        Role::Rotation => "rotation",
        Role::Tilt => "tilt",
    }
}

/// The names of the limits of the servo named `role` by [`role_name`],
/// − end then + end ([`Role::limit_names`]).
fn limit_names_of(role: &str) -> [&'static str; 2] {
    match role {
        "rotation" => Role::Rotation.limit_names(),
        _ => Role::Tilt.limit_names(),
    }
}

/// The fault bits a servo sent, by name.
fn faults(s: Status) -> Vec<&'static str> {
    [
        (s.voltage(), "voltage"),
        (s.encoder(), "encoder"),
        (s.temperature(), "temperature"),
        (s.current(), "current"),
        (s.overload(), "overload"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect()
}

/// The store file, and every stand in it; empty where there is no
/// settings folder or no file yet. A file that can't be read gives no
/// stands and why, so commands that only need the bus (list, read,
/// release) still work; the rest refuse with [`unreadable`].
pub(super) fn load_store() -> (Option<PathBuf>, StandStore, Option<String>) {
    let p = store::path();
    let (s, err) = match &p {
        Some(p) => match StandStore::load_from(p) {
            Ok(s) => (s, None),
            Err(e) => (StandStore::default(), Some(e)),
        },
        None => (StandStore::default(), None),
    };
    (p, s, err)
}

/// A refusal for a command that needs the stands' settings when the
/// store can't be read: it can't tell a set-up servo's limits.
fn unreadable(e: &str) -> String {
    format!(
        "can't read the stands' settings, so this would move servos without their limits: \
         {e}. `timegrapher stand release` still works."
    )
}

/// A stand kept in the store for a controller.
#[derive(Debug, Serialize)]
pub struct StandRow {
    rotation_bus_id: u8,
    tilt_bus_id: u8,
    /// Whether the stand is set up, as the app counts it
    /// ([`StandSettings::set_up`]).
    set_up: bool,
}

/// A controller found on this computer.
#[derive(Debug, Serialize)]
pub struct ControllerRow {
    /// The port to pass as `--controller`: a path, a COM name, or `sim:N`.
    port: String,
    /// The board's USB serial number; null when it reports none.
    serial_number: Option<String>,
    /// What the controller is known by: `serial`; for a board that
    /// reports no serial number, `usb_port` (its USB port path, on Linux)
    /// or `port` (its port's name, elsewhere); or `simulated`.
    known_by: &'static str,
    product: Option<String>,
    usb_vendor_id: Option<u16>,
    usb_product_id: Option<u16>,
    /// Whether what its stands are kept by surely names it (#3220): false,
    /// on Linux, for a stand kept by a port's name while another stand in the store
    /// is on a board with no serial number, or another such board is
    /// plugged in, which may have that name now ([`super::pairing::told_apart`]).
    /// Set by [`list`], which sees every board.
    told_apart: bool,
    /// The stands kept for it.
    stands: Vec<StandRow>,
}

impl ControllerRow {
    fn new(info: &ControllerInfo, store: &StandStore) -> Self {
        let (serial_number, known_by) = match &info.key {
            ControllerKey::Serial(s) => (Some(s.clone()), "serial"),
            ControllerKey::Port(_) => (None, "port"),
            ControllerKey::UsbPort(_) => (None, "usb_port"),
            ControllerKey::Sim(_) => (None, "simulated"),
        };
        ControllerRow {
            port: info.port.clone(),
            serial_number,
            known_by,
            product: info.product.clone(),
            usb_vendor_id: info.usb_ids.map(|(v, _)| v),
            usb_product_id: info.usb_ids.map(|(_, p)| p),
            told_apart: true,
            stands: store
                .stands
                .iter()
                .filter(|s| info.has(&s.controller))
                .map(|s| StandRow {
                    rotation_bus_id: s.rotation.bus_id,
                    tilt_bus_id: s.tilt.bus_id,
                    set_up: s.set_up(),
                })
                .collect(),
        }
    }
}

impl fmt::Display for ControllerRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.port)?;
        if let Some(p) = &self.product {
            write!(f, "  {p}")?;
        }
        if let (Some(v), Some(p)) = (self.usb_vendor_id, self.usb_product_id) {
            write!(f, " ({v:04x}:{p:04x})")?;
        }
        match (&self.serial_number, self.known_by) {
            (Some(s), _) => write!(f, "\n  USB serial number {s}")?,
            (None, "simulated") => write!(f, "\n  simulated (OTG_SIM_STAND)")?,
            (None, _) => write!(
                f,
                "\n  reports no USB serial number: known by where it is plugged in, so \
                 a stand set up on it is lost if it is plugged into another port"
            )?,
        }
        if !self.told_apart {
            write!(
                f,
                "\n  a stand here is kept by the port's name, which another board with \
                 no serial number may have now: check which stand this is before using it"
            )?;
        }
        for s in &self.stands {
            write!(
                f,
                "\n  stand: rotation servo bus ID {}, tilt servo bus ID {}, {}",
                s.rotation_bus_id,
                s.tilt_bus_id,
                if s.set_up { "set up" } else { "not set up" }
            )?;
        }
        Ok(())
    }
}

/// `timegrapher stand list`.
#[derive(Debug, Serialize)]
pub struct Listing {
    controllers: Vec<ControllerRow>,
    /// The store file; null where there is no settings folder.
    store: Option<PathBuf>,
    /// Why the store file can't be read; absent when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    store_error: Option<String>,
}

impl fmt::Display for Listing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.controllers.is_empty() {
            write!(f, "No stand controller found.")?;
        }
        for (i, c) in self.controllers.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{c}")?;
        }
        if let Some(p) = &self.store {
            write!(f, "\nStands are kept in {}", p.display())?;
        }
        if let Some(e) = &self.store_error {
            write!(f, "\nCan't read the stands' settings: {e}")?;
        }
        Ok(())
    }
}

/// The stand controllers on this computer (and simulated ones with
/// `OTG_SIM_STAND`), each with whether it reports a USB serial number and
/// the stands kept for it. Opens no port.
pub fn list() -> Result<Listing, String> {
    let infos = port::list().map_err(|e| e.to_string())?;
    let (store, s, store_error) = load_store();
    Ok(Listing {
        controllers: infos
            .iter()
            .map(|i| ControllerRow {
                told_apart: told_apart(&infos, i, &s),
                ..ControllerRow::new(i, &s)
            })
            .collect(),
        store,
        store_error,
    })
}

/// Whether every stand the store `store` keeps for the controller `info`
/// is surely on it ([`super::pairing::told_apart`]), the other stands in
/// the store standing for the other stations'.
fn told_apart(infos: &[ControllerInfo], info: &ControllerInfo, store: &StandStore) -> bool {
    let (own, others): (Vec<_>, Vec<_>) =
        (store.stands.iter()).partition(|st| info.has(&st.controller));
    let others: Vec<ControllerKey> = others.into_iter().map(|st| st.controller.clone()).collect();
    (own.iter()).all(|st| super::pairing::told_apart(infos, &st.controller, &others))
}

/// Where a servo reads outside its limits.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OutsideRow {
    past_high_deg: f64,
    short_of_low_deg: f64,
}

/// One servo as read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServoRow {
    bus_id: u8,
    /// The raw count, 0 to 4095.
    raw: u16,
    torque_on: bool,
    /// The fault bits the servo sent, by name: `voltage`, `encoder`,
    /// `temperature`, `current`, `overload`.
    faults: Vec<&'static str>,
    /// `rotation` or `tilt` when a stand in the store has this servo.
    role: Option<&'static str>,
    /// Whether that stand is set up, as [`StandRow`]'s.
    set_up: bool,
    /// The angle inside its limits, degrees; null when it has no zero or
    /// limits kept, or in the gap.
    angle_deg: Option<f64>,
    /// How far into the gap it reads; null when without limits kept, or
    /// inside.
    outside: Option<OutsideRow>,
    /// Its limits as Set Up kept them, degrees, low then high; null when
    /// none are.
    limits_deg: Option<[f64; 2]>,
    /// How fast it turns, degrees a second, either way (Stand pane
    /// Details, #3342: the rest are the servo's own report too).
    speed_deg_per_s: f64,
    /// The duty cycle driving its motor, %, either way: the servo's
    /// "present load".
    load_pct: f64,
    /// Its supply, V.
    voltage_v: f64,
    /// Inside it, °C.
    temperature_c: u8,
    /// Its motor's phase current, mA.
    current_ma: f64,
    /// Whether it is moving toward its goal.
    moving: bool,
    /// Its firmware's version, major.minor.
    firmware: String,
    /// The servo's version, major.minor.
    servo_version: String,
    /// The temperature above which it reports a fault, °C.
    max_temperature_c: u8,
    /// The supply, V, outside which it reports a fault: low, high.
    voltage_range_v: [f64; 2],
    /// The most torque it gives, % of its own top.
    max_torque_pct: f64,
    /// Whether its own protection from an overload is on (#3537): a load
    /// above `overload_torque_pct` for `protection_time_s` then drops it to
    /// `holding_torque_pct`, each % of its top torque.
    overload_protection: bool,
    overload_torque_pct: u8,
    protection_time_s: f64,
    holding_torque_pct: u8,
    /// The heaviest load of its finished turns, where the app turned it
    /// ([`Live::with_loads`]): the servo doesn't keep it, so `stand read`
    /// has none.
    #[serde(skip)]
    heaviest: Option<Heaviest>,
    /// What its speed register counts in.
    #[serde(skip)]
    unit: SpeedUnit,
}

impl ServoRow {
    /// What the servo reads `now`, at count `raw`, in place of what it
    /// read before: everything that can change, its angle by `axis`; its
    /// torque only where `torque_on` says.
    pub(super) fn now(
        &mut self,
        raw: u16,
        now: &Answer<Present>,
        torque_on: Option<bool>,
        axis: Option<&Axis>,
    ) {
        let p = &now.value;
        self.raw = raw;
        self.torque_on = torque_on.unwrap_or(self.torque_on);
        self.faults = faults(now.status);
        (self.angle_deg, self.outside) = match axis.map(|a| a.reading(raw)) {
            Some(Reading::Inside { deg }) => (Some(deg), None),
            Some(Reading::Outside {
                past_high_deg,
                short_of_low_deg,
            }) => (
                None,
                Some(OutsideRow {
                    past_high_deg,
                    short_of_low_deg,
                }),
            ),
            None => (None, None),
        };
        let counts_per_s = f64::from(p.speed_steps) * f64::from(self.unit.counts_per_s);
        self.speed_deg_per_s = counts_per_s * 360.0 / f64::from(geometry::COUNTS_PER_TURN);
        self.load_pct = p.load_pct;
        self.voltage_v = p.voltage_v;
        self.temperature_c = p.temperature_c;
        self.current_ma = p.current_ma;
        self.moving = p.moving;
    }

    /// Its turns' heaviest load is `h`.
    pub(super) fn keep_heaviest(&mut self, h: Heaviest) {
        self.heaviest = Some(h);
    }

    /// `rotation` or `tilt` when a stand in the store has this servo.
    pub fn role(&self) -> Option<&'static str> {
        self.role
    }

    /// Its angle as read, in words: the angle inside its limits, how far
    /// outside them, "not set up" or "in no stand" (the Stand pane's
    /// Details, #3342).
    pub fn reads(&self) -> String {
        match (self.role, self.angle_deg, self.outside) {
            (_, Some(a), _) => angle_words(a),
            (Some(r), _, Some(o)) => outside_words(r, o),
            (Some(_), _, _) => "not set up".into(),
            (None, _, _) => "in no stand".into(),
        }
    }

    /// Its limits in words ("−163.75° to +186.25°"), when set up.
    pub fn limits(&self) -> Option<String> {
        let [low, high] = self.limits_deg?;
        Some(format!("{} to {}", limit_words(low), limit_words(high)))
    }

    /// Everything read from it, named, in the order the Stand pane's
    /// Details and Copy Details list them: its bus ID, count, torque and
    /// faults, the heaviest load of its turns, then [`ServoRow::reported`].
    pub fn facts(&self) -> Vec<(&'static str, String)> {
        let faults = match self.faults.is_empty() {
            true => "none".to_string(),
            false => self.faults.join(", "),
        };
        let mut v = vec![
            ("Bus ID", self.bus_id.to_string()),
            ("Count", self.raw.to_string()),
            ("Torque", on_off(self.torque_on).into()),
            ("Faults", faults),
            (
                HEAVIEST,
                self.heaviest.map_or("no turns yet".into(), heaviest_words),
            ),
        ];
        v.extend(self.reported());
        v
    }

    /// What the servo reports of itself beyond its count, torque and
    /// faults, named, in the units of the ST table's registers.
    fn reported(&self) -> Vec<(&'static str, String)> {
        let [low_v, high_v] = self.voltage_range_v;
        let (protection, holds) = match self.overload_protection {
            true => (
                format!(
                    "{}% for {} s",
                    self.overload_torque_pct, self.protection_time_s
                ),
                format!("{}%", self.holding_torque_pct),
            ),
            // Off, nothing makes it drop (Walter 297 on #3675).
            false => ("off".into(), "—".into()),
        };
        vec![
            ("Speed", format!("{:.1}°/s", self.speed_deg_per_s)),
            ("Load", format!("{:.1}%", self.load_pct)),
            ("Voltage", format!("{:.1} V", self.voltage_v)),
            ("Temperature", format!("{} °C", self.temperature_c)),
            ("Current", format!("{:.1} mA", self.current_ma)),
            ("Moving", if self.moving { "yes" } else { "no" }.into()),
            ("Firmware", self.firmware.clone()),
            ("Servo version", self.servo_version.clone()),
            ("Fault above", format!("{} °C", self.max_temperature_c)),
            ("Fault outside", format!("{low_v:.1} to {high_v:.1} V")),
            ("Torque limit", format!("{:.1}%", self.max_torque_pct)),
            // On two rows: a wider value would push Details under the drawing.
            ("Overload protection", protection),
            ("Then holds at", holds),
        ]
    }
}

/// [`ServoRow::facts`]' name for the heaviest load of a servo's turns.
const HEAVIEST: &str = "Heaviest load";

/// "8.6% in 12 turns".
fn heaviest_words(h: Heaviest) -> String {
    let turns = if h.turns == 1 { "turn" } else { "turns" };
    format!("{:.1}% in {} {turns}", h.load_pct, h.turns)
}

/// How far a `role` servo reads outside its limits, in words.
fn outside_words(role: &str, o: OutsideRow) -> String {
    let [low, high] = limit_names_of(role);
    format!(
        "outside its limits: {:.1}° past its {high} limit, {:.1}° short of its {low} one",
        o.past_high_deg, o.short_of_low_deg
    )
}

/// "on" or "off".
fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

/// A limit's angle in words: signed, to the hundredth it is kept to
/// ("+186.25°").
fn limit_words(deg: f64) -> String {
    let body = format!("{:.2}", deg.abs());
    let body = body.trim_end_matches('0').trim_end_matches('.');
    match deg {
        d if d > 0.0 => format!("+{body}°"),
        d if d < 0.0 => format!("−{body}°"),
        _ => format!("{body}°"),
    }
}

impl fmt::Display for ServoRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Bus ID {}: count {}, torque {}",
            self.bus_id,
            self.raw,
            on_off(self.torque_on)
        )?;
        match (self.role, self.angle_deg, self.outside) {
            (Some(r), Some(a), _) => write!(f, ", {r} servo at {a:.1}°")?,
            (Some(r), _, Some(o)) => write!(f, ", {r} servo {}", outside_words(r, o))?,
            (Some(r), _, _) => write!(f, ", {r} servo, not set up")?,
            (None, _, _) => write!(f, ", in no stand")?,
        }
        if !self.faults.is_empty() {
            write!(f, ", faults: {}", self.faults.join(", "))?;
        }
        for (name, value) in self.reported() {
            write!(f, ", {} {value}", name.to_lowercase())?;
        }
        if let Some(h) = self.heaviest {
            write!(f, ", {} {}", HEAVIEST.to_lowercase(), heaviest_words(h))?;
        }
        Ok(())
    }
}

/// `timegrapher stand read`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Read {
    controller: String,
    servos: Vec<ServoRow>,
    /// Why the store file can't be read (so no roles or angles); absent
    /// when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    store_error: Option<String>,
}

impl Read {
    /// The controller's port.
    pub fn controller(&self) -> &str {
        &self.controller
    }

    /// Each servo as read, in bus ID order.
    pub fn servos(&self) -> &[ServoRow] {
        &self.servos
    }
}

impl fmt::Display for Read {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.controller)?;
        if self.servos.is_empty() {
            write!(f, "\nNo servo answered.")?;
        }
        for s in &self.servos {
            write!(f, "\n{s}")?;
        }
        if let Some(e) = &self.store_error {
            write!(
                f,
                "\nNo roles or angles: can't read the stands' settings: {e}"
            )?;
        }
        Ok(())
    }
}

/// The Stand pane's Details (#3342): one stand's two servos as read, and
/// what Set Up kept of it. Moves nothing to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Details {
    read: Read,
    /// The stand's settings as the store keeps them, as JSON; None when
    /// the store keeps none for it.
    settings: Option<String>,
}

impl Details {
    /// Both servos as read, as `timegrapher stand read` reads them.
    pub fn read(&self) -> &Read {
        &self.read
    }

    /// The angles both servos read, to draw the stand there; None where
    /// either reads none.
    pub fn pose(&self) -> Option<Pose> {
        let at = |role: Role| {
            let mut servos = self.read.servos.iter();
            servos.find(|s| s.role == Some(role_name(role)))?.angle_deg
        };
        Some(Pose {
            tilt_deg: at(Role::Tilt)?,
            rotation_deg: at(Role::Rotation)?,
        })
    }

    /// The servo on `id`, to bring up to date.
    pub(super) fn servo_mut(&mut self, id: u8) -> Option<&mut ServoRow> {
        self.read.servos.iter_mut().find(|s| s.bus_id == id)
    }

    /// Copy Details' text, for a bug report: `software`'s line, the read
    /// as `timegrapher stand read` prints it, and the stand's Set Up
    /// settings as kept.
    pub fn text(&self, software: &str) -> String {
        let settings = match &self.settings {
            Some(s) => format!("Set Up settings:\n{s}"),
            None => "Set Up settings: none kept".into(),
        };
        format!("{software}\n{}\n{settings}\n", self.read)
    }
}

/// [`Details`] of stand `id`, wherever its controller is plugged in now,
/// when no test or move holds it open (the Stand pane, #3342): opens its
/// controller, reads both servos, and closes it. Moves nothing.
pub fn details(id: &store::StandId) -> Result<Details, String> {
    let infos = port::list().map_err(|e| e.to_string())?;
    let info = (infos.iter())
        .find(|i| i.has(&id.controller))
        .ok_or_else(|| format!("its controller isn't connected ({})", id.detail()))?;
    // A stand asked to turn meanwhile opens its port once this has closed.
    let reading = controller::reading_alone();
    let read = Bench::open_by(Some(&info.port), Controller::open_now)
        .and_then(|mut b| b.details(id.bus_ids));
    drop(reading);
    read
}

/// From now on the servos of simulated controller `n`, as `OTG_SIM_STAND`
/// lists it, turn at most `counts` between two checks of a move: for the
/// app's tests of what happens part way.
#[cfg(feature = "sim")]
pub fn sim_slow(n: usize, counts: u16) {
    let sim = port::sim_stream(n, false);
    for id in [port::SIM_TILT_ID, port::SIM_ROTATION_ID] {
        sim.bus().set_crawl(id, counts);
    }
}

/// Simulated controller `n` as one unplugged part way through a move: its
/// rotation servo under way, and nothing driving it. Without a word on its
/// bus, where the app may be reading it: two talkers take each other's
/// replies (#3928).
#[cfg(feature = "sim")]
pub fn sim_left_turning(n: usize) {
    let sim = port::sim_stream(n, false);
    let goal = super::feetech::MID_POSITION / 2;
    sim.bus().leave_turning(port::SIM_ROTATION_ID, goal);
}

/// Turn the rotation of simulated controller `n` by hand to raw count
/// `count`.
#[cfg(feature = "sim")]
pub fn sim_turn_by_hand(n: usize, count: u16) {
    let sim = port::sim_stream(n, false);
    assert!(sim.bus().turn_by_hand(port::SIM_ROTATION_ID, count));
}

/// Whether a servo of simulated controller `n` has its torque on, seen
/// without a word on its bus.
#[cfg(feature = "sim")]
pub fn sim_torque_on(n: usize) -> bool {
    let sim = port::sim_stream(n, false);
    let bus = sim.bus();
    [port::SIM_TILT_ID, port::SIM_ROTATION_ID]
        .into_iter()
        .any(|id| bus.torque_on(id) == Some(true))
}

/// A stand on `bus`, the simulated servos on their own bus IDs, kept by no
/// store: set up with rotation on bus ID 2 (limits −163.75° to +186.25°)
/// and tilt on bus ID 1 (±90°), both zeroed at count 2048. For tests,
/// which leave the process's simulated controllers alone.
#[cfg(any(test, feature = "sim"))]
pub(super) fn sim_bench(bus: Box<dyn ByteStream + Send>) -> (Bench, Stand) {
    use super::feetech::MID_POSITION;
    use super::geometry::Direction;
    let servo = |id, low, high| {
        let mut s = store::ServoSettings::new(id);
        s.direction = Some(Direction::Forward);
        s.zero = Some(MID_POSITION);
        s.limits_deg = Some([low, high]);
        s
    };
    let (tilt, rotation) = (port::SIM_TILT_ID, port::SIM_ROTATION_ID);
    let key = ControllerKey::Sim(1);
    let mut kept = StandSettings::new(key.clone(), rotation, tilt);
    kept.rotation = servo(rotation, -163.75, 186.25);
    kept.tilt = servo(tilt, -90.0, 90.0);
    let axis = |role, s: &store::ServoSettings| s.axis(role).expect("set up");
    let stand = Stand::new(
        axis(Role::Rotation, &kept.rotation),
        axis(Role::Tilt, &kept.tilt),
    )
    .expect("a stand");
    let bench = Bench {
        info: ControllerInfo {
            port: "sim:1".into(),
            key,
            product: None,
            usb_ids: None,
        },
        ctl: Controller::new(bus),
        stands: vec![kept],
        store: None,
        store_error: None,
    };
    (bench, stand)
}

/// The bus of [`sim_bench`]'s stand: rotation at −90°, tilt at 0°.
#[cfg(any(test, feature = "sim"))]
pub(super) fn sim_bus() -> super::feetech::sim::SimBus {
    use super::feetech::sim::{SimBus, SimServo};
    use super::feetech::MID_POSITION;
    // A quarter turn below the zero: −90°.
    let quarter = MID_POSITION / 2;
    SimBus::new(vec![
        SimServo::new(port::SIM_TILT_ID, MID_POSITION),
        SimServo::new(port::SIM_ROTATION_ID, MID_POSITION - quarter),
    ])
}

/// [`Details`] of [`sim_bench`]'s stand, for the app's tests. Moves
/// nothing.
#[cfg(feature = "sim")]
pub fn sim_details() -> Details {
    let (mut b, _) = sim_bench(Box::new(port::SharedSim::new(sim_bus())));
    b.details([port::SIM_TILT_ID, port::SIM_ROTATION_ID])
        .expect("a simulated bus answers")
}

/// [`sim_details`]' stand opened to turn, its servos taking as long as
/// real ones and its moves stopped by `stop`, for the app's tests.
#[cfg(feature = "sim")]
pub fn sim_turner(stop: std::sync::Arc<std::sync::atomic::AtomicBool>) -> turn::Turner {
    let (mut b, stand) = sim_bench(Box::new(port::SharedSim::new(sim_bus().paced())));
    b.controller().stop_on(Some(stop));
    turn::Turner::new(b, stand, port::SIM_TILT_ID, port::SIM_ROTATION_ID)
}

/// One servo's move as made.
#[derive(Debug, Serialize)]
pub struct MoveRow {
    bus_id: u8,
    role: Option<&'static str>,
    /// The count read before the move.
    from_raw: u16,
    /// The count it was sent to.
    goal_raw: u16,
    /// The count read when it stopped.
    to_raw: u16,
    /// The angle it stopped at, degrees; null when not set up.
    angle_deg: Option<f64>,
    /// False when it was already where the move ends (at a limit): no
    /// command was sent.
    moved: bool,
}

impl fmt::Display for MoveRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Bus ID {}", self.bus_id)?;
        if let Some(r) = self.role {
            write!(f, " ({r} servo)")?;
        }
        if !self.moved {
            return write!(f, ": count {}, nothing to move", self.from_raw);
        }
        write!(f, ": count {} to {}", self.from_raw, self.to_raw)?;
        if let Some(a) = self.angle_deg {
            write!(f, ", now at {a:.1}°")?;
        }
        write!(f, ", torque off")
    }
}

/// `timegrapher stand jog`, `move` and `wiggle`.
#[derive(Debug, Serialize)]
pub struct Moved {
    controller: String,
    /// The position moved to, by its code; null for a jog, a wiggle or a
    /// move to angles.
    position: Option<&'static str>,
    /// The wiggles made; 0 for a jog or a move.
    wiggles: u32,
    /// Each move in the order made. A wiggle lists its last there and back.
    moves: Vec<MoveRow>,
    /// The position as the text names it ("Crown Down (CD, 9H)").
    #[serde(skip)]
    label: Option<String>,
    /// The count a wiggle started on, for the text: every way back aims
    /// there; the JSON has it as the last move's `goal_raw`.
    #[serde(skip)]
    pub(super) wiggle_start: Option<u16>,
    /// Each move a wiggle made, every there and back of every wiggle, from
    /// just before its command to its arrival, by the wall clock since the
    /// Unix epoch: when a microphone could hear it (Find, #3030).
    #[serde(skip)]
    legs: Vec<Range<Duration>>,
}

impl Moved {
    /// Each move a wiggle made, by the wall clock ([`Moved::legs`]).
    pub(crate) fn legs(&self) -> &[Range<Duration>] {
        &self.legs
    }

    /// Whether any servo moved: a jog at a limit moves nothing.
    pub(crate) fn any_moved(&self) -> bool {
        self.moves.iter().any(|m| m.moved)
    }
}

impl fmt::Display for Moved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.controller)?;
        if let Some(p) = &self.label {
            write!(f, "\nTo {p}:")?;
        }
        if self.wiggles > 0 {
            write!(
                f,
                "\nWiggled {} time{}",
                self.wiggles,
                if self.wiggles == 1 { "" } else { "s" }
            )?;
            // Where it rests once limp, said as it is (#3059): a tilt
            // under a watch sags a few counts after its torque goes off.
            match (self.wiggle_start, self.moves.last().map(|m| m.to_raw)) {
                (Some(start), Some(end)) if start == end => {
                    write!(f, ", ending where it started, count {end}:")?;
                }
                (Some(start), Some(end)) => write!(
                    f,
                    ", ending on count {end}, {} count{} from where it started ({start}):",
                    start.abs_diff(end),
                    if start.abs_diff(end) == 1 { "" } else { "s" }
                )?,
                _ => write!(f, ":")?,
            }
        }
        // A leg not driven is left out of the text when another servo
        // moved; the JSON keeps every leg.
        let any_moved = self.moves.iter().any(|m| m.moved);
        for m in self.moves.iter().filter(|m| m.moved || !any_moved) {
            write!(f, "\n{m}")?;
        }
        Ok(())
    }
}

/// `timegrapher stand release`.
#[derive(Debug, Serialize)]
pub struct Released {
    controller: String,
    /// The bus IDs whose torque was switched off.
    released: Vec<u8>,
}

impl fmt::Display for Released {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.controller)?;
        if self.released.is_empty() {
            return write!(f, "\nNo servo answered.");
        }
        let ids: Vec<String> = self.released.iter().map(u8::to_string).collect();
        write!(f, "\nTorque off on bus ID {}", ids.join(", "))
    }
}

/// `timegrapher stand set-bus-id`.
#[derive(Debug, Serialize)]
pub struct Renamed {
    controller: String,
    from: u8,
    to: u8,
    /// Whether a stand in the store had the servo, and now has it on its
    /// new ID.
    store_updated: bool,
}

impl fmt::Display for Renamed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}\nThe servo on bus ID {} now answers to bus ID {}, kept through power off",
            self.controller, self.from, self.to
        )?;
        if self.store_updated {
            write!(f, "\nIts stand's settings now name bus ID {}", self.to)?;
        }
        Ok(())
    }
}

/// Where `move` goes: a position, or angles for one servo or both.
pub enum Target<'a> {
    /// A position by any name [`Position::parse`] takes (DU, 6 Down, 3H...).
    Position(&'a str),
    /// Degrees in the stand's frame; a servo not given stays.
    Angles {
        tilt_deg: Option<f64>,
        rotation_deg: Option<f64>,
    },
}

/// The refusal of a move whose way passes the encoder's seam, worded by
/// where the servo reads (Norm 164 on #3034): from the gap, the other way
/// back to the limits never passes it, so that is the way to jog; inside
/// the limits, the seam isn't in the gap yet; with no limits, the servo
/// can only go the other way. `step_deg` is the jog's step (its sign is
/// all that is used), or 0 for a move.
fn seam_refusal(id: u8, axis: Option<&Axis>, present: u16, step_deg: f64) -> String {
    match axis.map(|a| a.reading(present)) {
        Some(Reading::Outside {
            past_high_deg,
            short_of_low_deg,
        }) => {
            let [low, high] = axis.map_or(["low", "high"], |a| a.role().limit_names());
            // The other way is the − way when this one was +, and the −
            // way leads back to the + end's limit.
            let back = match axis {
                Some(a) => way_back(a, step_deg <= 0.0),
                None => "the other way".into(),
            };
            format!(
                "servo on bus ID {id} is outside its limits, {past_high_deg:.1}° past its {high} \
                 limit and {short_of_low_deg:.1}° short of its {low} one, and that way passes \
                 its encoder's seam: jog it {back}"
            )
        }
        Some(Reading::Inside { .. }) => format!(
            "servo on bus ID {id} would pass its encoder's seam on the way: its seam isn't \
             in the gap between its limits yet (Set Up puts it there)"
        ),
        None => format!(
            "servo on bus ID {id} isn't set up, and that way passes its encoder's seam \
             (count 4095 to 0): jog it the other way"
        ),
    }
}

/// Whether a servo, set up as `axis`, that reads `raw` in the gap
/// `past_high_deg` and `short_of_low_deg` describe, goes back toward its
/// high limit (down the angles, the − way) rather than its low one (up
/// them, the + way): the nearer, unless the way to it passes the seam.
/// The one pick for the CLI's refusal and Set Up's prompt.
pub(super) fn back_toward_high(
    axis: &Axis,
    raw: u16,
    past_high_deg: f64,
    short_of_low_deg: f64,
) -> bool {
    let to_high_ok = !axis.jog(raw, -past_high_deg).crosses_seam;
    let to_low_ok = !axis.jog(raw, short_of_low_deg).crosses_seam;
    match (to_high_ok, to_low_ok) {
        (true, false) => true,
        (false, true) => false,
        _ => past_high_deg <= short_of_low_deg,
    }
}

/// The refusal of a servo, set up as `axis`, that reads `raw` in the gap
/// `past_high_deg` and `short_of_low_deg` describe. It names the nearer
/// limit, unless the way to it passes the seam: then the other one, so a
/// jog that way isn't refused in turn (Norm 164: word it by the reading).
fn outside(id: u8, axis: &Axis, raw: u16, past_high_deg: f64, short_of_low_deg: f64) -> String {
    let back_high = back_toward_high(axis, raw, past_high_deg, short_of_low_deg);
    let [low, high] = axis.role().limit_names();
    format!(
        "the {} servo (bus ID {id}) is outside its limits, {past_high_deg:.1}° past its {high} \
         limit and {short_of_low_deg:.1}° short of its {low} one: jog it {}",
        role_name(axis.role()),
        way_back(axis, !back_high)
    )
}

/// Which way to jog a servo, set up as `axis`, from its gap, and where
/// that ends: the + way (`plus`) leads back to its − end's limit, the −
/// way to its + end's. The way comes first, so no one reads the limit's
/// name as the way to go (Walter 200 on #3110): "+ (the clamp toward
/// you), back to its clamp-away-from-you limit at +20°".
fn way_back(axis: &Axis, plus: bool) -> String {
    let role = axis.role();
    let [minus_way, plus_way] = role.way_names();
    let [low, high] = role.limit_names();
    let limits = axis.limits();
    match plus {
        true => format!(
            "+ ({plus_way}), back to its {low} limit at {}",
            angle_words(limits.low_deg())
        ),
        false => format!(
            "− ({minus_way}), back to its {high} limit at {}",
            angle_words(limits.high_deg())
        ),
    }
}

/// The refusal of a servo, set up as `axis` and reading `raw`, that
/// can't make its move.
fn plan_refusal(id: u8, axis: &Axis, raw: u16, e: PlanError) -> String {
    match e {
        PlanError::Outside {
            past_high_deg,
            short_of_low_deg,
        } => outside(id, axis, raw, past_high_deg, short_of_low_deg),
        PlanError::Unreachable { deg } => format!(
            "{deg:.1}° is outside the {} servo's limits, {:.1}° to {:.1}°",
            role_name(axis.role()),
            axis.limits().low_deg(),
            axis.limits().high_deg()
        ),
    }
}

/// A move of [`turn::ordered_move`] as `move` reports it.
fn leg_row(stand: &Stand, ids: Ids, l: &Leg) -> MoveRow {
    MoveRow {
        bus_id: ids.of(l.role),
        role: Some(role_name(l.role)),
        from_raw: l.from_raw,
        goal_raw: l.mv.goal,
        to_raw: l.to_raw,
        angle_deg: match stand.axis(l.role).reading(l.to_raw) {
            Reading::Inside { deg } => Some(deg),
            Reading::Outside { .. } => None,
        },
        moved: l.driven,
    }
}

fn control(e: ControlError) -> String {
    e.to_string()
}

/// One controller, opened, with the stands the store keeps for it.
pub struct Bench {
    info: ControllerInfo,
    ctl: Controller,
    stands: Vec<StandSettings>,
    store: Option<PathBuf>,
    /// Why the store file can't be read, if it can't.
    store_error: Option<String>,
}

impl Bench {
    /// Open the controller `which` names: its port (`/dev/ttyACM0`,
    /// `COM3`, `sim:1`) or its USB serial number. With none named, the one
    /// controller listed; several are refused, naming each.
    pub fn open(which: Option<&str>) -> Result<Bench, String> {
        Bench::open_by(which, Controller::open)
    }

    /// [`Bench::open`], for a command that turns a stand kept in the store
    /// or turns nothing: with none named and several listed, the one a
    /// stand is kept for (#4810). A USB device that is no stand can't be
    /// told from one by listing it.
    pub fn open_kept(which: Option<&str>) -> Result<Bench, String> {
        let kept = match which {
            None => {
                let infos = port::list().map_err(|e| e.to_string())?;
                let (_, store, _) = load_store();
                only_kept(&infos, &store).map(|i| i.port.clone())
            }
            Some(_) => None,
        };
        Bench::open(which.or(kept.as_deref()))
    }

    fn open_by(
        which: Option<&str>,
        open: fn(&ControllerInfo) -> Result<Controller, PortError>,
    ) -> Result<Bench, String> {
        let infos = port::list().map_err(|e| e.to_string())?;
        let info = pick(&infos, which)?;
        let (store, s, store_error) = load_store();
        let ctl = open(&info).map_err(|e| e.to_string())?;
        Ok(Bench {
            stands: s
                .stands
                .into_iter()
                .filter(|s| info.has(&s.controller))
                .collect(),
            info,
            ctl,
            store,
            store_error,
        })
    }

    /// A bench on the controller `info` reached through `ctl`, with the
    /// stands the store file `store` keeps for it: Set Up's own tests
    /// drive one over a simulated bus.
    #[cfg(test)]
    pub(super) fn over(info: ControllerInfo, ctl: Controller, store: &std::path::Path) -> Bench {
        let mut b = Bench {
            info,
            ctl,
            stands: Vec::new(),
            store: None,
            store_error: None,
        };
        b.reload(store);
        b
    }

    /// A bench on `ctl` with no store and no stands: a test's Turner.
    #[cfg(test)]
    pub(super) fn bare(ctl: Controller) -> Bench {
        Bench {
            info: ControllerInfo {
                port: "sim:1".into(),
                key: ControllerKey::Serial("bare".into()),
                product: None,
                usb_ids: None,
            },
            ctl,
            stands: Vec::new(),
            store: None,
            store_error: None,
        }
    }

    /// The controller: for the Turner to drive, and a test to let time
    /// pass on.
    pub(super) fn controller(&mut self) -> &mut Controller {
        &mut self.ctl
    }

    /// Read the stands kept for this controller again from the store file
    /// `store`, after Set Up changed them.
    pub(super) fn reload(&mut self, store: &std::path::Path) {
        let (stands, store_error) = match StandStore::load_from(store) {
            Ok(s) => (s.stands, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        self.stands = (stands.into_iter())
            .filter(|s| self.info.has(&s.controller))
            .collect();
        self.store = Some(store.to_path_buf());
        self.store_error = store_error;
    }

    /// Refused when the store can't be read: the command needs it.
    fn need_store(&self) -> Result<(), String> {
        match &self.store_error {
            Some(e) => Err(unreadable(e)),
            None => Ok(()),
        }
    }

    /// The stand that has the servo on `id`, and its role there.
    pub(in crate::stand) fn servo(&self, id: u8) -> Option<(Role, &StandSettings)> {
        self.stands.iter().find_map(|s| {
            if s.rotation.bus_id == id {
                Some((Role::Rotation, s))
            } else if s.tilt.bus_id == id {
                Some((Role::Tilt, s))
            } else {
                None
            }
        })
    }

    /// The servo on `id`'s role, and its geometry once set up.
    fn axis(&self, id: u8) -> (Option<Role>, Option<Axis>) {
        match self.servo(id) {
            Some((role, s)) => {
                let servo = match role {
                    Role::Rotation => &s.rotation,
                    Role::Tilt => &s.tilt,
                };
                (Some(role), servo.axis(role))
            }
            None => (None, None),
        }
    }

    /// The bus IDs that answer: `ids` if given (each must answer), else
    /// those from 0 to [`SCAN_UP_TO`], or to the highest ID with `all`.
    fn found(&mut self, ids: &[u8], all: bool) -> Result<Vec<u8>, String> {
        if ids.is_empty() {
            let top = if all { MAX_ID } else { SCAN_UP_TO };
            return self.ctl.scan(0..=top).map_err(control);
        }
        for &id in ids {
            if id > MAX_ID {
                return Err(format!("a bus ID is 0 to {MAX_ID}, not {id}"));
            }
        }
        let answer = self.ctl.scan(ids.iter().copied()).map_err(control)?;
        match ids.iter().find(|id| !answer.contains(id)) {
            Some(id) => Err(format!("no servo answers to bus ID {id}")),
            None => Ok(ids.to_vec()),
        }
    }

    fn read_one(&mut self, id: u8) -> Result<u16, String> {
        self.ctl.read(id).map_err(control)
    }

    /// The raw count the servo on `id` reads. Moves nothing.
    pub(super) fn raw(&mut self, id: u8) -> Result<u16, String> {
        self.read_one(id)
    }

    /// Read the servos on `ids` (see [`Bench::found`] for none). Moves
    /// nothing.
    pub fn read(&mut self, ids: &[u8], all: bool) -> Result<Read, String> {
        let mut servos = Vec::new();
        for id in self.found(ids, all)? {
            let (raw, report) = self.ctl.report(id).map_err(control)?;
            let (torque_on, status) = self.ctl.torque(id).map_err(control)?;
            let (role, axis) = self.axis(id);
            let mut row = ServoRow {
                bus_id: id,
                raw,
                torque_on,
                faults: Vec::new(),
                role: role.map(role_name),
                set_up: self.servo(id).is_some_and(|(_, s)| s.set_up()),
                angle_deg: None,
                outside: None,
                limits_deg: axis.map(|a| [a.limits().low_deg(), a.limits().high_deg()]),
                speed_deg_per_s: 0.0,
                load_pct: 0.0,
                voltage_v: 0.0,
                temperature_c: 0,
                current_ma: 0.0,
                moving: false,
                firmware: format!("{}.{}", report.firmware.0, report.firmware.1),
                servo_version: format!("{}.{}", report.servo.0, report.servo.1),
                max_temperature_c: report.max_temperature_c,
                voltage_range_v: [report.voltage_range_v.0, report.voltage_range_v.1],
                max_torque_pct: report.max_torque_pct,
                overload_protection: report.overload.on,
                overload_torque_pct: report.overload.above_pct,
                protection_time_s: report.overload.for_s,
                holding_torque_pct: report.overload.holds_pct,
                heaviest: None,
                unit: report.unit,
            };
            let now = Answer {
                value: report.present,
                status,
            };
            row.now(raw, &now, None, axis.as_ref());
            servos.push(row);
        }
        Ok(Read {
            controller: self.info.port.clone(),
            servos,
            store_error: self.store_error.clone(),
        })
    }

    /// [`Details`] of the stand on this controller whose servos are on
    /// bus IDs `ids`: both read. Moves nothing. Both must answer.
    pub(crate) fn details(&mut self, ids: [u8; 2]) -> Result<Details, String> {
        let pair = [ids[0].min(ids[1]), ids[0].max(ids[1])];
        let kept = self.stands.iter().find(|s| s.id().bus_ids == pair);
        let settings = kept.map(|k| serde_json::to_string_pretty(k).unwrap_or_default());
        let read = self.read(&pair, false)?;
        Ok(Details { read, settings })
    }

    /// From now on, tell `live` what both servos of the stand on bus IDs
    /// `ids` read as they move, after reading both whole ([`Feed`]).
    /// Nothing moves.
    pub(super) fn follow(&mut self, ids: [u8; 2], live: &Live) -> Result<(), String> {
        let details = self.details(ids)?;
        let servos = ids.map(|id| (id, self.axis(id).1));
        let feed = Feed::new(live.clone(), details, servos);
        self.ctl.follow(feed);
        Ok(())
    }

    /// Make `mv` on the servo on `id` from `from_raw`, or nothing when it
    /// travels no count.
    fn make(&mut self, id: u8, from_raw: u16, mv: &Move, pace: Pace) -> Result<MoveRow, String> {
        self.make_paced(id, from_raw, mv, pace, false)
    }

    /// [`Bench::make`]: one move of the servo on `id` at `pace`; when
    /// `arriving`, one that must arrive ([`Controller::run_arriving`]),
    /// a miss said in Which Motor's words, with no counts.
    fn make_paced(
        &mut self,
        id: u8,
        from_raw: u16,
        mv: &Move,
        pace: Pace,
        arriving: bool,
    ) -> Result<MoveRow, String> {
        let (role, axis) = self.axis(id);
        let moved = mv.travel_counts != 0;
        let to_raw = if !moved {
            from_raw
        } else if arriving {
            self.ctl.run_arriving(id, mv, pace).map_err(|e| match e {
                // Which Motor's words, no counts (Walter 242, Hugh 198 on #3257).
                ControlError::Missed { id, .. } => format!(
                    "the motor on bus ID {id} didn't get where it was sent, so the stand stopped \
                     with its torque off. Check that nothing blocks the stand, then the \
                     controller cable, the tilt cable and the controller's power, and press \
                     Move It Again"
                ),
                e => control(e),
            })?
        } else {
            self.ctl.run(id, mv, pace).map_err(control)?
        };
        let angle_deg = match axis.map(|a| a.reading(to_raw)) {
            Some(Reading::Inside { deg }) => Some(deg),
            _ => None,
        };
        Ok(MoveRow {
            bus_id: id,
            role: role.map(role_name),
            from_raw,
            goal_raw: mv.goal,
            to_raw,
            angle_deg,
            moved,
        })
    }

    fn moved(&self, position: Option<Position>, wiggles: u32, moves: Vec<MoveRow>) -> Moved {
        Moved {
            controller: self.info.port.clone(),
            position: position.map(Position::code),
            wiggles,
            moves,
            label: position.map(Position::display_label),
            wiggle_start: None,
            legs: Vec::new(),
        }
    }

    /// The jog of the servo on `id` by `step_deg`: inside its limits when
    /// set up (positive clockwise as seen from the front, or the clamp
    /// toward you), else along its raw
    /// counts (positive rising) by at most [`MAX_UNSET_JOG_DEG`].
    fn plan_jog(&mut self, id: u8, step_deg: f64) -> Result<(u16, Move), String> {
        let (present, mv) = self.plan_jog_across(id, step_deg)?;
        if mv.crosses_seam {
            let (_, axis) = self.axis(id);
            return Err(seam_refusal(id, axis.as_ref(), present, step_deg));
        }
        Ok((present, mv))
    }

    /// [`Bench::plan_jog`], with a move across the seam planned, not
    /// refused: the caller says what then.
    fn plan_jog_across(&mut self, id: u8, step_deg: f64) -> Result<(u16, Move), String> {
        if !step_deg.is_finite() {
            return Err("a jog step is a number of degrees".into());
        }
        self.need_store()?;
        self.found(&[id], false)?;
        let present = self.read_one(id)?;
        let (_, axis) = self.axis(id);
        let mv = match &axis {
            Some(a) => a.jog(present, step_deg),
            None if step_deg.abs() > MAX_UNSET_JOG_DEG => {
                return Err(format!(
                    "servo on bus ID {id} isn't set up, so a jog is at most \
                     {MAX_UNSET_JOG_DEG}° each way"
                ))
            }
            None => geometry::raw_jog(present, step_deg),
        };
        Ok((present, mv))
    }

    /// Jog the servo on `id` by `step_deg` and switch its torque off.
    pub fn jog(&mut self, id: u8, step_deg: f64) -> Result<Moved, String> {
        let (present, mv) = self.plan_jog(id, step_deg)?;
        let row = self.make(id, present, &mv, Pace::Top)?;
        Ok(self.moved(None, 0, vec![row]))
    }

    /// Turn the servo on `id` [`WIGGLE_DEG`] out and back one way, its
    /// torque off (Set Up's Which Motor, #3219): the way its counts rise,
    /// or where that passes the seam or a limit, or a limit would cut the
    /// wiggle short, the other (#3256). The way back aims at `home`, the
    /// count the first of these wiggles started on, when the servo reads
    /// within [`NUDGE_HOME_DEG`] of it, else at where it reads now, so a
    /// few counts' sag after each wiggle doesn't walk it toward a limit
    /// (#3059). Each leg must arrive ([`Controller::run_arriving`]): a
    /// servo that didn't move is a fault, never a wiggle made. Gives the
    /// moves, with the count aimed back at as `wiggle_start`, and the way
    /// its raw counts went out, +1 or −1, which with what the person saw
    /// gives the servo's direction. Each way is a jog, so it keeps inside
    /// the limits of a servo set up. Where neither way makes the whole
    /// wiggle (a servo in a narrow gap between its limits), the longer way
    /// that doesn't pass the seam (Vernon 347 on #3257); refused only if
    /// neither way can move at all.
    pub fn nudge(&mut self, id: u8, home: Option<u16>) -> Result<(Moved, i32), String> {
        let mut refused = None;
        let mut whole_way = None;
        let mut cut_short: Option<(u16, Move)> = None;
        for step in [WIGGLE_DEG, -WIGGLE_DEG] {
            let (start, out) = self.plan_jog_across(id, step)?;
            if out.crosses_seam || out.travel_counts == 0 {
                let (_, axis) = self.axis(id);
                refused = Some(seam_refusal(id, axis.as_ref(), start, step));
                continue;
            }
            if out.travel_counts.abs() >= geometry::raw_jog(start, step).travel_counts.abs() {
                whole_way = Some((start, out));
                break;
            }
            if cut_short
                .as_ref()
                .is_none_or(|c| c.1.travel_counts.abs() < out.travel_counts.abs())
            {
                cut_short = Some((start, out));
            }
        }
        let Some((start, out)) = whole_way.or(cut_short) else {
            return Err(
                refused.unwrap_or_else(|| format!("servo on bus ID {id} can't move either way"))
            );
        };
        let near = |h: &u16| f64::from(h.abs_diff(start)) <= geometry::counts_of(NUDGE_HOME_DEG);
        let home = home.filter(near).unwrap_or(start);
        let row = self.make_paced(id, start, &out, Pace::Top, true)?;
        let end = row.to_raw;
        let back = geometry::raw_move(end, i32::from(home) - i32::from(end));
        if back.crosses_seam {
            let (_, axis) = self.axis(id);
            return Err(seam_refusal(id, axis.as_ref(), end, 0.0));
        }
        let rows = vec![row, self.make_paced(id, end, &back, Pace::Top, true)?];
        let moved = Moved {
            wiggle_start: Some(home),
            ..self.moved(None, 0, rows)
        };
        Ok((moved, out.travel_counts.signum()))
    }

    /// Move the kept zero of the servo on `id` by
    /// `shift` counts, in the store and here.
    fn shift_kept(&mut self, id: u8, shift: i32) -> Result<(), String> {
        self.update_kept(|s| s.shift(id, shift))
    }

    /// Change every stand kept for this controller by `change`, in the
    /// store and here.
    fn update_kept(&mut self, change: impl Fn(&mut StandSettings) + Send) -> Result<(), String> {
        let info = self.info.clone();
        if let Some(p) = self.store.clone() {
            self.write_store(&p, move |st| {
                st.stands
                    .iter_mut()
                    .filter(|s| info.has(&s.controller))
                    .for_each(&change);
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Change the store file `p` by `change`, under its lock, and drive
    /// the stand by what it then keeps.
    pub(super) fn write_store<T>(
        &mut self,
        p: &std::path::Path,
        change: impl FnOnce(&mut StandStore) -> Result<T, String>,
    ) -> Result<T, String> {
        let (t, s) = StandStore::update_at(p, change)?;
        self.stands = (s.stands.into_iter())
            .filter(|s| self.info.has(&s.controller))
            .collect();
        self.store = Some(p.to_path_buf());
        self.store_error = None;
        Ok(t)
    }

    /// Set Up's free step: turn the servo on `id` by `travel_counts` along
    /// its raw counts (at most [`MAX_UNSET_JOG_DEG`]), whatever limits it
    /// keeps, and switch its torque off. A step whose way passes the seam
    /// is refused and moves nothing: the seam is Set Up's hard bound
    /// (Norm 216 on #3198). Gives the counts it turned, signed.
    pub(super) fn free_step(&mut self, id: u8, travel_counts: i32) -> Result<i32, String> {
        if f64::from(travel_counts.abs()) > geometry::counts_of(MAX_UNSET_JOG_DEG).round() {
            return Err(format!(
                "a step is at most {MAX_UNSET_JOG_DEG}° while Set Up runs"
            ));
        }
        self.need_store()?;
        self.found(&[id], false)?;
        let present = self.read_one(id)?;
        let mv = geometry::raw_move(present, travel_counts);
        if mv.crosses_seam {
            let (_, axis) = self.axis(id);
            let step = f64::from(travel_counts);
            return Err(seam_refusal(id, axis.as_ref(), present, step));
        }
        let row = self.make(id, present, &mv, Pace::Top)?;
        Ok(i32::from(row.to_raw) - i32::from(present))
    }

    /// Put the seam of the servo on `id`, now set up, in the middle of
    /// its gap ([`Controller::centre_seam`]): it ends at the middle of its
    /// limits. Its zero moves with each recentring, kept
    /// even when a later step fails, so it stays true to the servo
    /// (Felix 38).
    pub(super) fn centre(&mut self, id: u8) -> Result<(), String> {
        let axis = match self.axis(id) {
            (_, Some(a)) => a,
            _ => return Err(format!("servo on bus ID {id} isn't set up")),
        };
        self.centre_axis(id, axis)
    }

    /// [`Bench::centre`] for limits `limits_deg` the servo on `id` doesn't
    /// keep yet: Set Up's Check puts each seam where the reference limits
    /// want it, before Limits (Norm 216 on #3198). Needs its zero and
    /// direction.
    pub(super) fn centre_within(&mut self, id: u8, limits_deg: [f64; 2]) -> Result<(), String> {
        let axis = self.servo(id).and_then(|(role, s)| {
            let mut with = match role {
                Role::Rotation => s.rotation.clone(),
                Role::Tilt => s.tilt.clone(),
            };
            with.limits_deg = Some(limits_deg);
            with.axis(role)
        });
        match axis {
            Some(a) => self.centre_axis(id, a),
            None => Err(format!("servo on bus ID {id} has no zero or direction yet")),
        }
    }

    /// Put the seam of the servo on `id`, set up as `axis`, in the middle
    /// of its gap ([`Bench::centre`]).
    fn centre_axis(&mut self, id: u8, axis: Axis) -> Result<(), String> {
        let mut reached = axis;
        let centred = (self.ctl).centre_seam_kept(id, &axis, |a| reached = *a);
        let turn = i32::from(geometry::COUNTS_PER_TURN);
        let shift = (i32::from(reached.zero()) - i32::from(axis.zero())).rem_euclid(turn);
        if shift != 0 {
            self.shift_kept(id, shift)?;
        }
        // Stopped between recentrings, each answered: its counts hold.
        if let Err(e @ ControlError::Stopped { .. }) = centred {
            return Err(control(e));
        }
        // A failed step may have come after a recentring the servo made but
        // never answered: its counts can't be trusted, so they are dropped.
        if let Err(e) = centred {
            self.update_kept(|s| s.forget(id))?;
            return Err(format!(
                "{}, so the stand no longer knows where 6 Down is, nor its limits: set it up \
                 again from Match",
                control(e)
            ));
        }
        Ok(())
    }

    /// The stand on this controller that is `ready`, or the one with a
    /// servo on `id` when several are.
    fn stand_for(
        &self,
        id: Option<u8>,
        ready: fn(&StandSettings) -> bool,
    ) -> Result<StandSettings, String> {
        let set_up: Vec<&StandSettings> = self
            .stands
            .iter()
            .filter(|s| ready(s))
            .filter(|s| id.is_none_or(|i| s.rotation.bus_id == i || s.tilt.bus_id == i))
            .collect();
        match set_up.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(format!(
                "no stand on {} is set up{}: match it in Set Up in the app first \
                 (`jog` moves a servo that isn't set up)",
                self.info.port,
                id.map_or(String::new(), |i| format!(" with bus ID {i}"))
            )),
            _ => Err(format!(
                "several stands on {} are set up: say which with --id and one of its servos' bus IDs",
                self.info.port
            )),
        }
    }

    /// [`Bench::move_to`] for `timegrapher stand move`: only a stand that is
    /// set up as the app counts it ([`StandSettings::set_up`]) turns
    /// (#3830). Set Up itself turns one whose seams it has still to put in
    /// their gaps, by `move_to`.
    pub fn move_set_up(&mut self, target: Target<'_>, id: Option<u8>) -> Result<Moved, String> {
        self.need_store()?;
        let stand = self.stand_for(id, StandSettings::set_up)?;
        let id = stand.rotation.bus_id;
        self.move_to(target, Some(id))
    }

    /// [`turn::ordered_move`], with both servos limp where they stand
    /// after a missed arrival (Norm 200 on #3182), one this move never
    /// drove included: another command may have left it holding.
    pub(super) fn ordered_move(
        &mut self,
        stand: &Stand,
        ids: Ids,
        to: Angles,
    ) -> Result<Vec<Leg>, Refused> {
        let legs = turn::ordered_move(&mut self.ctl, stand, ids, to);
        if let Err(Refused::Missed(_)) = legs {
            let _ = self.ctl.torque_off(&[ids.tilt, ids.rotation]);
        }
        legs
    }

    /// Move the stand matched on this controller (the one with a servo on
    /// `id`, when several are) to `target`, one servo after the other, and
    /// switch the torque off. A move of one angle keeps the other servo at
    /// the angle it reads. The moves are [`turn::ordered_move`]'s, as a
    /// test's turns are: the rotation turns only with the tilt at 0, and
    /// every move is planned before any is made, so a refusal moves
    /// nothing.
    pub(super) fn move_to(&mut self, target: Target<'_>, id: Option<u8>) -> Result<Moved, String> {
        self.need_store()?;
        let s = self.stand_for(id, |s| s.stand().is_some())?;
        let stand = s.stand().expect("stand_for gives a matched stand");
        let ids = Ids {
            tilt: s.tilt.bus_id,
            rotation: s.rotation.bus_id,
        };
        self.found(&[ids.tilt, ids.rotation], false)?;
        let raws = [self.read_one(ids.tilt)?, self.read_one(ids.rotation)?];
        let raw_of = |role| match role {
            Role::Tilt => raws[0],
            Role::Rotation => raws[1],
        };
        let refusal = |role: Role, e: PlanError| {
            plan_refusal(ids.of(role), stand.axis(role), raw_of(role), e)
        };
        let typed = match target {
            Target::Position(name) => Some(name),
            Target::Angles { .. } => None,
        };
        let (position, to) = match target {
            Target::Position(name) => {
                let p = Position::parse(name).ok_or_else(|| {
                    format!(
                        "\"{name}\" is not a position: {}",
                        Position::accepted_names()
                    )
                })?;
                let unreached = |u: Unreached| {
                    // The angle on the side of the limit nearer it (#3111).
                    let (_, need_deg) = u.limits.nearer(u.need_deg);
                    format!(
                        "the stand's limits don't reach {}: its {} servo needs {:.1}°, outside \
                         its limits {:.1}° to {:.1}°",
                        p.label_as_typed(name),
                        role_name(u.role),
                        need_deg,
                        u.limits.low_deg(),
                        u.limits.high_deg()
                    )
                };
                stand.plan(raws[0], raws[1], p).map_err(|e| match e {
                    StandError::Outside {
                        role,
                        past_high_deg,
                        short_of_low_deg,
                    } => refusal(
                        role,
                        PlanError::Outside {
                            past_high_deg,
                            short_of_low_deg,
                        },
                    ),
                    StandError::Unreached(u) => unreached(u),
                })?;
                (Some(p), stand.angles(p).map_err(unreached)?)
            }
            Target::Angles {
                tilt_deg,
                rotation_deg,
            } => {
                // An angle given must itself lie inside the limits: 400 is a
                // slip of the finger, never 40 (#3473). One left out: where
                // the servo reads, which must be inside its limits (if
                // either is in its gap, nothing moves).
                let angle = |role: Role, deg: Option<f64>| match deg {
                    Some(d) if !d.is_finite() => Err("an angle is a number of degrees".to_string()),
                    Some(d) => (stand.axis(role).limits().typed(d)).map_err(|e| refusal(role, e)),
                    None => match stand.axis(role).reading(raw_of(role)) {
                        Reading::Inside { deg } => Ok(deg),
                        Reading::Outside {
                            past_high_deg,
                            short_of_low_deg,
                        } => Err(refusal(
                            role,
                            PlanError::Outside {
                                past_high_deg,
                                short_of_low_deg,
                            },
                        )),
                    },
                };
                (
                    None,
                    Angles {
                        tilt_deg: angle(Role::Tilt, tilt_deg)?,
                        rotation_deg: angle(Role::Rotation, rotation_deg)?,
                    },
                )
            }
        };
        let legs = (self.ordered_move(&stand, ids, to)).map_err(|e| match e {
            Refused::Plan(role, e) => refusal(role, e),
            Refused::Seam(role) => {
                seam_refusal(ids.of(role), Some(stand.axis(role)), raw_of(role), 0.0)
            }
            Refused::Control(e) => control(e),
            Refused::Missed(miss) => miss.to_string(),
        })?;
        let moves = legs.iter().map(|l| leg_row(&stand, ids, l)).collect();
        let mut moved = self.moved(position, 0, moves);
        // Named as the user typed it: `move 6D` says "To 6 Down"
        // (docs/reference/stand-vocabulary.md, section 4).
        if let (Some(name), Some(p)) = (typed, position) {
            moved.label = Some(p.label_as_typed(name));
        }
        Ok(moved)
    }

    /// Switch the torque off on `ids` (see [`Bench::found`] for none).
    pub fn release(&mut self, ids: &[u8], all: bool) -> Result<Released, String> {
        let found = self.found(ids, all)?;
        self.ctl.torque_off(&found).map_err(control)?;
        Ok(Released {
            controller: self.info.port.clone(),
            released: found,
        })
    }

    /// Give the servo on `id` the bus ID `to`, and the stand in the store
    /// that has it the same. Refused before anything is written when a
    /// stand on this controller already names `to`.
    pub fn set_bus_id(&mut self, id: u8, to: u8) -> Result<Renamed, String> {
        if to > MAX_ID {
            return Err(format!("a bus ID is 0 to {MAX_ID}, not {to}"));
        }
        if let Some(e) = &self.store_error {
            return Err(format!(
                "can't read the stands' settings, so a stand kept with this servo couldn't be \
                 checked or kept in step with its new bus ID: {e}. Nothing was changed."
            ));
        }
        if id != to
            && self
                .stands
                .iter()
                .any(|s| s.rotation.bus_id == to || s.tilt.bus_id == to)
        {
            return Err(format!(
                "a stand on {} already has a servo on bus ID {to}",
                self.info.port
            ));
        }
        self.found(&[id], false)?;
        self.ctl.set_bus_id(id, to).map_err(control)?;
        let mut store_updated = false;
        if id != to && self.servo(id).is_some() {
            let p = self
                .store
                .clone()
                .ok_or("no settings folder (set TIMEGRAPHER_CONFIG_DIR)")?;
            let info = self.info.clone();
            let (changed, s) = StandStore::update_at(&p, |s| {
                let servo = s
                    .stands
                    .iter_mut()
                    .filter(|st| info.has(&st.controller))
                    .find_map(|st| {
                        if st.rotation.bus_id == id {
                            Some(&mut st.rotation)
                        } else if st.tilt.bus_id == id {
                            Some(&mut st.tilt)
                        } else {
                            None
                        }
                    });
                Ok(servo.map(|sv| sv.bus_id = to).is_some())
            })
            .map_err(|e| {
                format!(
                    "the servo now answers to bus ID {to}, but its stand's settings still \
                     name bus ID {id}: {e}"
                )
            })?;
            store_updated = changed;
            self.stands = s
                .stands
                .into_iter()
                .filter(|st| self.info.has(&st.controller))
                .collect();
        }
        Ok(Renamed {
            controller: self.info.port.clone(),
            from: id,
            to,
            store_updated,
        })
    }

    /// Wiggle the servo on `id` ([`WIGGLE_DEG`] and back, `times` times,
    /// [`WIGGLE_PAUSE`] apart), or with none given the rotation servo of
    /// the one stand kept for this controller. It turns + (clockwise or
    /// toward dial up) when set up, up its counts when not, unless a limit
    /// or the seam is that way. Every way back aims at the count it started
    /// on, so it ends there or where its servo sags to once limp, its
    /// torque off; the text says which (#3059).
    pub fn wiggle(&mut self, id: Option<u8>, times: u32) -> Result<Moved, String> {
        self.need_store()?;
        let id = match id {
            Some(i) => i,
            None => match self.stands.as_slice() {
                [one] => one.rotation.bus_id,
                [] => {
                    return Err(format!(
                        "say which servo to wiggle with --id: no stand is kept for {}",
                        self.info.port
                    ))
                }
                _ => {
                    return Err(format!(
                        "say which servo to wiggle with --id: {} stands are kept for {}",
                        self.stands.len(),
                        self.info.port
                    ))
                }
            },
        };
        if !(1..=MAX_WIGGLES).contains(&times) {
            return Err(format!("a wiggle is made 1 to {MAX_WIGGLES} times"));
        }
        self.found(&[id], false)?;
        let (_, axis) = self.axis(id);
        // Every way back aims at the count read before the first wiggle,
        // so a few counts' sag each time doesn't add up (#3059).
        let first = self.read_one(id)?;
        let mut last = Vec::new();
        let mut legs = Vec::new();
        for n in 0..times {
            if n > 0 {
                self.ctl.wait(WIGGLE_PAUSE);
            }
            let start = if n == 0 { first } else { self.read_one(id)? };
            let there = match &axis {
                Some(a) => {
                    if let Reading::Outside {
                        past_high_deg,
                        short_of_low_deg,
                    } = a.reading(start)
                    {
                        return Err(outside(id, a, start, past_high_deg, short_of_low_deg));
                    }
                    // Up, or down where a limit or the seam leaves less
                    // than half a wiggle that way.
                    let room = |m: &Move| {
                        !m.crosses_seam
                            && f64::from(m.travel_counts.unsigned_abs())
                                >= geometry::counts_of(WIGGLE_DEG / 2.0)
                    };
                    [a.jog(start, WIGGLE_DEG), a.jog(start, -WIGGLE_DEG)]
                        .into_iter()
                        .find(room)
                        .ok_or_else(|| {
                            format!(
                                "servo on bus ID {id} has no room to wiggle: its limits or its \
                                 encoder's seam are within {:.1}° both ways",
                                WIGGLE_DEG / 2.0
                            )
                        })?
                }
                None => {
                    let up = geometry::raw_jog(start, WIGGLE_DEG);
                    if up.crosses_seam {
                        geometry::raw_jog(start, -WIGGLE_DEG)
                    } else {
                        up
                    }
                }
            };
            let t = self.ctl.wall_now();
            let out = self.make(id, start, &there, Pace::Top)?;
            legs.push(t..self.ctl.wall_now());
            let end = out.to_raw;
            let back = geometry::raw_move(end, i32::from(first) - i32::from(end));
            if back.crosses_seam {
                return Err(seam_refusal(id, axis.as_ref(), end, 0.0));
            }
            let t = self.ctl.wall_now();
            let home = self.make(id, end, &back, Pace::Top)?;
            legs.push(t..self.ctl.wall_now());
            last = vec![out, home];
        }
        Ok(Moved {
            wiggle_start: Some(first),
            legs,
            ..self.moved(None, times, last)
        })
    }
}

/// The one controller among `infos` the store `store` keeps a stand for;
/// None where it keeps one for none or several, or where the stand kept
/// may be on another board ([`told_apart`]).
fn only_kept<'a>(infos: &'a [ControllerInfo], store: &StandStore) -> Option<&'a ControllerInfo> {
    let mut kept = (infos.iter()).filter(|i| store.stands.iter().any(|s| i.has(&s.controller)));
    let one = kept.next()?;
    (kept.next().is_none() && told_apart(infos, one, store)).then_some(one)
}

/// The controller `which` names among `infos`, or the only one.
fn pick(infos: &[ControllerInfo], which: Option<&str>) -> Result<ControllerInfo, String> {
    let names = || {
        infos
            .iter()
            .map(|i| i.port.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match which {
        Some(w) => infos
            .iter()
            .find(|i| i.port == w || matches!(&i.key, ControllerKey::Serial(s) if s == w))
            .cloned()
            .ok_or_else(|| {
                if infos.is_empty() {
                    format!("no stand controller \"{w}\": none found")
                } else {
                    format!("no stand controller \"{w}\": found {}", names())
                }
            }),
        None => match infos {
            [one] => Ok(one.clone()),
            [] => Err("no stand controller found".into()),
            _ => Err(format!(
                "several USB devices that may be stand controllers: say which with --controller ({})",
                names()
            )),
        },
    }
}

#[cfg(test)]
#[path = "bench_tests.rs"]
mod tests;
