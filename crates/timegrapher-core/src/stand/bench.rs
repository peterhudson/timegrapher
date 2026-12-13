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

use super::controller::{ControlError, Controller, Pace, ARRIVAL_POLL, GUARDED_STEP_MAX_DEG};
use super::feetech::{Status, MAX_ID};
use super::geometry::{
    self, Angles, Axis, Move, PlanError, Reading, Role, Stand, StandError, Unreached,
};
use super::port::{self, ControllerInfo, ControllerKey};
use super::setup::angle_words;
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

/// The pause between one wiggle and the next.
pub(crate) const WIGGLE_PAUSE: Duration = Duration::from_millis(500);

/// The most wiggles one command makes: half a minute of them.
pub const MAX_WIGGLES: u32 = 60;

/// The largest jog of a servo that isn't set up, degrees: with no limits
/// known, one step is at most Set Up's largest jog step (#3030, Jog:
/// 0.1, 1, 5 or 15°).
pub(crate) const MAX_UNSET_JOG_DEG: f64 = 15.0;

/// The words for a servo's role.
fn role_name(role: Role) -> &'static str {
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
    /// Whether both servos have a direction, zero and limits, so `move`
    /// can drive it.
    set_up: bool,
}

/// A controller found on this computer.
#[derive(Debug, Serialize)]
pub struct ControllerRow {
    /// The port to pass as `--controller`: a path, a COM name, or `sim:N`.
    port: String,
    /// The board's USB serial number; null when it reports none.
    serial_number: Option<String>,
    /// What the controller is known by: `serial`, `port` (it reports no
    /// serial number) or `simulated`.
    known_by: &'static str,
    product: Option<String>,
    usb_vendor_id: Option<u16>,
    usb_product_id: Option<u16>,
    /// The stands kept for it.
    stands: Vec<StandRow>,
}

impl ControllerRow {
    fn new(info: &ControllerInfo, store: &StandStore) -> Self {
        let (serial_number, known_by) = match &info.key {
            ControllerKey::Serial(s) => (Some(s.clone()), "serial"),
            ControllerKey::Port(_) => (None, "port"),
            ControllerKey::Sim(_) => (None, "simulated"),
        };
        ControllerRow {
            port: info.port.clone(),
            serial_number,
            known_by,
            product: info.product.clone(),
            usb_vendor_id: info.usb_ids.map(|(v, _)| v),
            usb_product_id: info.usb_ids.map(|(_, p)| p),
            stands: store
                .stands
                .iter()
                .filter(|s| s.controller == info.key)
                .map(|s| StandRow {
                    rotation_bus_id: s.rotation.bus_id,
                    tilt_bus_id: s.tilt.bus_id,
                    set_up: s.stand().is_some(),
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
                "\n  reports no USB serial number: known by its port, so a stand \
                 set up on it is lost if it is plugged into another port"
            )?,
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
        controllers: infos.iter().map(|i| ControllerRow::new(i, &s)).collect(),
        store,
        store_error,
    })
}

/// Where a servo reads outside its limits.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct OutsideRow {
    past_high_deg: f64,
    short_of_low_deg: f64,
}

/// One servo as read.
#[derive(Debug, Serialize)]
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
    /// The stand's rotation cable wind, on its rotation servo's row once
    /// matched (#3099); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    cable_wind: Option<kept::WindRow>,
    /// Whether that stand has set it up (direction, zero, limits).
    set_up: bool,
    /// The angle inside its limits, degrees; null when not set up or in
    /// the gap.
    angle_deg: Option<f64>,
    /// How far into the gap it reads; null when not set up or inside.
    outside: Option<OutsideRow>,
}

impl fmt::Display for ServoRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Bus ID {}: count {}, torque {}",
            self.bus_id,
            self.raw,
            if self.torque_on { "on" } else { "off" }
        )?;
        match (self.role, self.angle_deg, self.outside) {
            (Some(r), Some(a), _) => write!(f, ", {r} servo at {a:.1}°")?,
            (Some(r), _, Some(o)) => {
                let [low, high] = limit_names_of(r);
                write!(
                    f,
                    ", {r} servo outside its limits: {:.1}° past its {high} limit, {:.1}° short \
                     of its {low} one",
                    o.past_high_deg, o.short_of_low_deg
                )?
            }
            (Some(r), _, _) => write!(f, ", {r} servo, not set up")?,
            (None, _, _) => write!(f, ", in no stand")?,
        }
        if !self.faults.is_empty() {
            write!(f, ", faults: {}", self.faults.join(", "))?;
        }
        if let Some(w) = &self.cable_wind {
            write!(f, "\n  {w}")?;
        }
        Ok(())
    }
}

/// `timegrapher stand read`.
#[derive(Debug, Serialize)]
pub struct Read {
    controller: String,
    servos: Vec<ServoRow>,
    /// Why the store file can't be read (so no roles or angles); absent
    /// when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    store_error: Option<String>,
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
    wiggle_start: Option<u16>,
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
    /// A position by any name [`Position::parse`] takes (DU, 6D, 3H...).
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

/// The step just about to start. A refusal on the way back must
/// account for the outward step even when no return goal was sent.
#[derive(Clone, Copy)]
enum Jog {
    Single,
    Out,
    Back,
    Guarded,
}

impl Jog {
    fn refused(self, guard: Result<(), String>) -> String {
        let known = "The cable wind is known again.";
        let gap = super::wind::NOT_FOLLOWED;
        let what = match self {
            Self::Single | Self::Guarded => return unfollowed_words(false, guard, known),
            Self::Out => format!("{gap}, so this outward step didn't start."),
            Self::Back => format!("{gap} after the outward step, so the return didn't start."),
        };
        format!("{what} {}", after_lapse(guard, known))
    }
}

/// One controller, opened, with the stands the store keeps for it.
pub struct Bench {
    info: ControllerInfo,
    ctl: Controller,
    stands: Vec<StandSettings>,
    store: Option<PathBuf>,
    /// Why the store file can't be read, if it can't.
    store_error: Option<String>,
    /// The cable winds followed ([`kept`]).
    wound: Vec<kept::Wound>,
    /// Cable winds that wait for the person's confirm: the servo and its
    /// counts from the zero.
    confirms: Vec<kept::Wound>,
    /// Jogs and moves of a matched stand wait on its rotation's cable
    /// wind (#3099): all but Set Up's own.
    pub(super) guarded: bool,
    /// Servos whose last guarded step stalled ([`guard`]).
    stalls: Vec<guard::Stall>,
    /// How long each settings write takes (tests: a loaded disk).
    #[cfg(test)]
    slow_writes: Duration,
    /// The steady clock stalls this long once the tilt's way is kept, before
    /// the rotation's (tests: Norm 213's window on #3176).
    #[cfg(test)]
    stall_after_tilt_way: Option<Duration>,
}

impl Bench {
    /// Open the controller `which` names: its port (`/dev/ttyACM0`,
    /// `COM3`, `sim:1`) or its USB serial number. With none named, the one
    /// controller listed; several are refused, naming each.
    pub fn open(which: Option<&str>) -> Result<Bench, String> {
        let infos = port::list().map_err(|e| e.to_string())?;
        let info = pick(&infos, which)?;
        let (store, s, store_error) = load_store();
        let ctl = Controller::open(&info).map_err(|e| e.to_string())?;
        let mut bench = Bench {
            stands: s
                .stands
                .into_iter()
                .filter(|s| s.controller == info.key)
                .collect(),
            info,
            ctl,
            store,
            store_error,
            wound: Vec::new(),
            confirms: Vec::new(),
            guarded: true,
            stalls: Vec::new(),
            #[cfg(test)]
            slow_writes: Duration::ZERO,
            #[cfg(test)]
            stall_after_tilt_way: None,
        };
        bench.follow_stands();
        Ok(bench)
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
            wound: Vec::new(),
            confirms: Vec::new(),
            guarded: false,
            stalls: Vec::new(),
            slow_writes: Duration::ZERO,
            stall_after_tilt_way: None,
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
            wound: Vec::new(),
            confirms: Vec::new(),
            guarded: false,
            stalls: Vec::new(),
            slow_writes: Duration::ZERO,
            stall_after_tilt_way: None,
        }
    }

    /// Follow the servos on `ids` from now on.
    pub(super) fn ctl_follow(&mut self, ids: &[u8]) {
        self.ctl.follow(ids);
    }

    /// Wait `d`, following every servo, and keep any cable wind that moved.
    pub(super) fn wait(&mut self, d: Duration) {
        self.ctl.wait(d);
        let _ = self.keep_winds(false);
    }

    /// Each settings write from here on takes `d` (a loaded disk).
    #[cfg(test)]
    pub(super) fn slow_writes(&mut self, d: Duration) {
        self.slow_writes = d;
    }

    /// The next guarded move's steady clock stalls `d` once its tilt's way
    /// is kept, before the rotation's is (Norm 213 on #3176).
    #[cfg(test)]
    pub(super) fn stall_after_tilt_way(&mut self, d: Duration) {
        self.stall_after_tilt_way = Some(d);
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
            .filter(|s| s.controller == self.info.key)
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
        self.ctl.require(ids).map_err(control)?;
        Ok(ids.to_vec())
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
            let raw = self.read_one(id)?;
            let (torque_on, status) = self.ctl.torque(id).map_err(control)?;
            let (role, axis) = self.axis(id);
            let (angle_deg, outside) = match axis.map(|a| a.reading(raw)) {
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
            servos.push(ServoRow {
                bus_id: id,
                raw,
                torque_on,
                faults: faults(status),
                role: role.map(role_name),
                cable_wind: (role == Some(Role::Rotation))
                    .then(|| self.wind_row(id))
                    .flatten(),
                set_up: axis.is_some(),
                angle_deg,
                outside,
            });
        }
        Ok(Read {
            controller: self.info.port.clone(),
            servos,
            store_error: self.store_error.clone(),
        })
    }

    /// Make `mv` on the servo on `id` from `from_raw`, or nothing when it
    /// travels no count.
    fn make(&mut self, id: u8, from_raw: u16, mv: &Move, jog: Jog) -> Result<MoveRow, String> {
        let pace = match jog {
            Jog::Guarded => Pace::Guarded,
            _ => Pace::Top,
        };
        let (role, axis) = self.axis(id);
        let moved = mv.travel_counts != 0;
        let to_raw = if moved {
            match (self.guarded, role, axis, pace) {
                (true, Some(Role::Rotation), Some(a), Pace::Top) => {
                    self.tracked_jog(id, &a, from_raw, mv, jog)?
                }
                _ => {
                    self.before_move(id, mv.travel_counts)?;
                    let ran = self.ctl.run(id, mv, pace).map_err(control);
                    self.after_move(id)?;
                    ran?
                }
            }
        } else {
            from_raw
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

    /// Ordinary jogs use the same whole turn at planning, each powered
    /// write and the final reading. A guarded recovery step with unknown
    /// wind uses the existing stall and step limits instead.
    fn tracked_jog(
        &mut self,
        id: u8,
        axis: &Axis,
        raw: u16,
        mv: &Move,
        jog: Jog,
    ) -> Result<u16, String> {
        let refused = |bench: &Self| jog.refused(bench.guard(id));
        let Some(mut bound) = self.tracking(id, axis) else {
            self.unfollowed_refused(id)?;
            return Err(refused(self));
        };
        bound.returning_from = self
            .wind(id)
            .map(i64::from)
            .filter(|&c| axis.returning(c, raw, mv));
        bound.check_turn(&self.ctl).map_err(control)?;
        if !self.before_move_as(id, mv.travel_counts, true)? {
            self.unfollowed_refused(id)?;
            return Err(refused(self));
        }
        let ran = self.ctl.run_held(id, mv, Pace::Top, Some(bound));
        if matches!(ran, Err(ControlError::Bus(super::feetech::Error::NotSent))) {
            self.unfollowed_refused(id)?;
            return Err(refused(self));
        }
        let result = ran.and_then(|(_, end)| {
            if !bound.reading_inside(&self.ctl)? {
                return Err(ControlError::WrongTurn);
            }
            Ok(end)
        });
        self.after_move(id)?;
        result.map_err(control)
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

    /// Refused while guarded and the rotation cable wind of the stand
    /// with a servo on `id` isn't known, in `timegrapher stand`'s words,
    /// which say how the rotation may still jog (Norm 201).
    fn guard(&self, id: u8) -> Result<(), String> {
        if !self.guarded {
            return Ok(());
        }
        let rest = super::setup::rest_words(crate::position_names::PositionNames::HourDown);
        let how = "with `timegrapher stand wind`";
        self.wind_refusal(id, &rest, how, kept::say_so(&rest, how))
            .map_err(|e| match self.servo(id) {
                Some((_, s)) => format!(
                    "{e}. Until then the rotation jogs at most {GUARDED_STEP_MAX_DEG}° a step \
                     (`timegrapher stand jog --id {} -1`, or 1 the other way), and stops if the \
                     tilt cable goes taut",
                    s.rotation.bus_id
                ),
                None => e,
            })
    }

    /// Whether the servo on `id` is the rotation of a stand whose
    /// rotation cable wind isn't known, while guarded: it jogs only by
    /// [`Bench::guarded_jog`] (Norm 201).
    fn rotation_unknown(&self, id: u8) -> bool {
        self.guarded
            && matches!(self.servo(id), Some((Role::Rotation, s)) if self.rotation_guarded(&s.rotation))
    }

    /// Whether rotation `servo` jogs only guarded steps: its cable wind
    /// isn't known, a confirm waiting included, since its angle is then
    /// known only to a full turn and the stall stop is the only bound
    /// (Norm 204 on #3143, Norm 201); or no zero is kept yet (before the
    /// first Match), when nothing of the wind is known either (Norm 202,
    /// #3147). The one rule for Set Up and the CLI.
    pub(crate) fn rotation_guarded(&self, servo: &super::store::ServoSettings) -> bool {
        servo.zero.is_none() || self.wind(servo.bus_id).is_none()
    }

    /// Jog the servo on `id` by `step_deg` and switch its torque off.
    /// Guarded, while its stand's rotation cable wind isn't known: the
    /// rotation jogs only a guarded step (Norm 201), the tilt as ever.
    pub fn jog(&mut self, id: u8, step_deg: f64) -> Result<Moved, String> {
        if self.rotation_unknown(id) {
            return self.guarded_jog(id, step_deg);
        }
        let (present, mv) = self.plan_jog(id, step_deg)?;
        let row = self.make(id, present, &mv, Jog::Single)?;
        Ok(self.moved(None, 0, vec![row]))
    }

    /// Turn the servo on `id` [`WIGGLE_DEG`] one way and back, then the
    /// other way and back (Set Up's Motors step, #3030: "moving now, a few
    /// degrees each way"), aiming back at the count it started on, its
    /// torque off. Each way is a jog, so it keeps inside the limits of a
    /// servo set up. A way that would pass the seam is left out, as a wiggle
    /// leaves it out; it is refused only if no way is left.
    pub fn sway(&mut self, id: u8) -> Result<Moved, String> {
        let mut rows = Vec::new();
        let mut refused = None;
        for step in [WIGGLE_DEG, -WIGGLE_DEG] {
            // A way that passes the seam is left out, as a wiggle leaves
            // it out: the other way still shows what the servo does.
            let (start, out) = self.plan_jog_across(id, step)?;
            if out.crosses_seam {
                let (_, axis) = self.axis(id);
                refused = Some(seam_refusal(id, axis.as_ref(), start, step));
                continue;
            }
            let row = self.make(id, start, &out, Jog::Out)?;
            let end = row.to_raw;
            rows.push(row);
            let back = geometry::raw_move(end, i32::from(start) - i32::from(end));
            if back.crosses_seam {
                let (_, axis) = self.axis(id);
                return Err(seam_refusal(id, axis.as_ref(), end, 0.0));
            }
            rows.push(self.make(id, end, &back, Jog::Back)?);
        }
        match (rows.is_empty(), refused) {
            (true, Some(why)) => Err(why),
            _ => Ok(self.moved(None, 0, rows)),
        }
    }

    /// Recentre the servo on `id` where it stands, and move what the
    /// store keeps of it by the same counts ([`StandSettings::shift`]), so
    /// every angle stays where it was. Its seam goes half a turn from
    /// where it stands. Moves nothing.
    pub(super) fn recentre(&mut self, id: u8) -> Result<(), String> {
        self.need_store()?;
        match self.ctl.recentre_here(id) {
            Ok((raw, mid)) => self.shift_kept(id, i32::from(mid) - i32::from(raw)),
            // The servo may have recentred without its answer coming back:
            // its counts can't be trusted, so they are dropped (Felix 38).
            Err(e) => {
                self.wind_lost(id);
                self.update_kept(|s| s.forget(id))?;
                Err(format!(
                    "{}, so the stand no longer knows where 6D is, nor its limits: set it up \
                     again from Match",
                    control(e)
                ))
            }
        }
    }

    /// Move the kept zero and taught counts of the servo on `id` by
    /// `shift` counts, in the store and here.
    fn shift_kept(&mut self, id: u8, shift: i32) -> Result<(), String> {
        self.update_kept(|s| s.shift(id, shift))
    }

    /// Change every stand kept for this controller by `change`, in the
    /// store and here.
    fn update_kept(&mut self, change: impl Fn(&mut StandSettings) + Send) -> Result<(), String> {
        let key = self.info.key.clone();
        if let Some(p) = self.store.clone() {
            self.write_store(&p, move |st| {
                st.stands
                    .iter_mut()
                    .filter(|s| s.controller == key)
                    .for_each(&change);
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Change the store file `p` by `change`, under its lock, and drive
    /// the stand by what it then keeps. The file is written on a thread of
    /// its own while every servo followed is read here each
    /// [`ARRIVAL_POLL`]: a write a busy disk holds up (400 ms seen) never
    /// stops the reads, so following never lapses over one (Walter 211 on
    /// #3145).
    pub(super) fn write_store<T: Send>(
        &mut self,
        p: &std::path::Path,
        change: impl FnOnce(&mut StandStore) -> Result<T, String> + Send,
    ) -> Result<T, String> {
        use std::sync::mpsc::{channel, RecvTimeoutError};
        #[cfg(test)]
        let slow = self.slow_writes;
        let (sent, written) = channel();
        let (t, s) = std::thread::scope(|sc| {
            sc.spawn(move || {
                let r = StandStore::update_at(p, change);
                #[cfg(test)]
                std::thread::sleep(slow);
                let _ = sent.send(r);
            });
            loop {
                match written.recv_timeout(ARRIVAL_POLL) {
                    Ok(r) => break r,
                    Err(RecvTimeoutError::Timeout) => {
                        self.ctl.waited(ARRIVAL_POLL);
                        self.ctl.follow_now();
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        break Err("the settings write stopped part way".into())
                    }
                }
            }
        })?;
        self.stands = (s.stands.into_iter())
            .filter(|s| s.controller == self.info.key)
            .collect();
        self.store = Some(p.to_path_buf());
        self.store_error = None;
        Ok(t)
    }

    /// Set Up's free step: turn the servo on `id` by `travel_counts` along
    /// its raw counts (at most [`MAX_UNSET_JOG_DEG`]), whatever limits it
    /// keeps, and switch its torque off. Where that way passes the seam,
    /// the servo is recentred first ([`Bench::recentre`]), so the step
    /// never crosses it. Gives the counts it turned, signed.
    pub(super) fn free_step(&mut self, id: u8, travel_counts: i32) -> Result<i32, String> {
        self.free_step_at(id, travel_counts, false)
    }

    /// [`Bench::free_step`], `guarded` ([`guard`]) or not.
    pub(super) fn free_step_at(
        &mut self,
        id: u8,
        travel_counts: i32,
        guarded: bool,
    ) -> Result<i32, String> {
        if f64::from(travel_counts.abs()) > geometry::counts_of(MAX_UNSET_JOG_DEG).round() {
            return Err(format!(
                "a step is at most {MAX_UNSET_JOG_DEG}° while Set Up runs"
            ));
        }
        self.need_store()?;
        self.found(&[id], false)?;
        let mut present = self.read_one(id)?;
        let mut mv = geometry::raw_move(present, travel_counts);
        if mv.crosses_seam {
            self.recentre(id)?;
            present = self.read_one(id)?;
            mv = geometry::raw_move(present, travel_counts);
        }
        let row = match guarded {
            true => {
                self.guarded_move(id, &mv)?;
                self.guarded_make(id, present, &mv)?
            }
            false => self.make(id, present, &mv, Jog::Single)?,
        };
        Ok(i32::from(row.to_raw) - i32::from(present))
    }

    /// Put the seam of the servo on `id`, now set up, in the middle of
    /// its gap ([`Controller::centre_seam`]): it ends at the middle of its
    /// limits. Its zero and taught counts move with each recentring, kept
    /// even when a later step fails, so they stay true to the servo
    /// (Felix 38).
    pub(super) fn centre(&mut self, id: u8) -> Result<(), String> {
        let axis = match self.axis(id) {
            (_, Some(a)) => a,
            _ => return Err(format!("servo on bus ID {id} isn't set up")),
        };
        let (_, settings) = self.servo(id).expect("the set up axis belongs to a stand");
        let pair = [settings.tilt.bus_id, settings.rotation.bus_id];
        let mut reached = axis;
        let centred = self.ctl.planned(pair, |ctl| {
            ctl.centre_seam_kept(id, &axis, |a| reached = *a)
                .map_err(|e| match e {
                    ControlError::Outside { .. } | ControlError::CrossesSeam { .. } => e,
                    _ => ctl.release_after(e, &pair),
                })
        });
        let turn = i32::from(geometry::COUNTS_PER_TURN);
        let shift = (i32::from(reached.zero()) - i32::from(axis.zero())).rem_euclid(turn);
        if shift != 0 {
            self.shift_kept(id, shift)?;
        }
        self.after_move(id)?;
        // A failed step may have come after a recentring the servo made but
        // never answered: its counts can't be trusted, so they are dropped.
        if let Err(e) = centred {
            self.wind_lost(id);
            self.update_kept(|s| s.forget(id))?;
            return Err(format!(
                "{}, so the stand no longer knows where 6D is, nor its limits: set it up \
                 again from Match",
                control(e)
            ));
        }
        Ok(())
    }

    /// The stand set up on this controller, or the one with a servo on
    /// `id` when several are.
    fn stand_for(&self, id: Option<u8>) -> Result<&StandSettings, String> {
        let set_up: Vec<&StandSettings> = self
            .stands
            .iter()
            .filter(|s| s.stand().is_some())
            .filter(|s| id.is_none_or(|i| s.rotation.bus_id == i || s.tilt.bus_id == i))
            .collect();
        match set_up.as_slice() {
            [one] => Ok(one),
            [] => Err(format!(
                "no stand on {} is set up{}: a move needs its servos' zeros and limits \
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

    /// [`turn::ordered_move`] with each servo's way kept before anything
    /// moves (#3099). A lapse before the rotation turns clears that way.
    /// After a goal might have landed, a lapse keeps the way under way.
    /// `raws` are the tilt's then the rotation's readings.
    pub(super) fn kept_ordered_move(
        &mut self,
        stand: &Stand,
        ids: Ids,
        raws: [u16; 2],
        to: Angles,
    ) -> Result<Result<Vec<Leg>, Refused>, String> {
        let ways = [
            (Role::Tilt, raws[0], to.tilt_deg),
            (Role::Rotation, raws[1], to.rotation_deg),
        ];
        // Guarded, the rotation turns only while its cable wind is
        // followed: checked here before any way is kept, and again by
        // [`turn::ordered_move`] before each goal write (Norm 209 on
        // #3176). A lapse since the guard refuses the lot, nothing moved.
        let turns = (stand.axis(Role::Rotation).plan(raws[1], to.rotation_deg))
            .is_ok_and(|mv| !turn::there(&mv));
        let tracking = self.tracking(ids.rotation, stand.axis(Role::Rotation));
        if let Some(bound) = tracking {
            if let Err(e) = bound.check_turn(&self.ctl) {
                let pair = [ids.tilt, ids.rotation];
                let error = self.ctl.planned(pair, |ctl| ctl.release_after(e, &pair));
                return Ok(Err(error.into()));
            }
        }
        let guard = match (self.guarded, turns, tracking) {
            (false, _, _) => None,
            (true, false, bound) => Some(turn::Rotation::Stay(bound)),
            (true, true, Some(bound)) => Some(turn::Rotation::Turn(bound)),
            (true, true, None) => {
                self.unfollowed_refused(ids.rotation)?;
                return Ok(Err(Refused::Unfollowed { tilt_moved: false }));
            }
        };
        for (role, raw, deg) in ways {
            // Even a nonzero distance within the arrival tolerance
            // means no rotation. Never mark it as an unfollowed move.
            if role == Role::Rotation && matches!(guard, Some(turn::Rotation::Stay(_))) {
                continue;
            }
            let Ok(mv) = stand.axis(role).plan(raw, deg) else {
                continue;
            };
            // The check and the refusal in one step: a guarded rotation's
            // way is kept only while it is followed (Norm 213 on #3176).
            let need_wind =
                role == Role::Rotation && matches!(guard, Some(turn::Rotation::Turn(_)));
            if !self.before_move_as(ids.of(role), mv.travel_counts, need_wind)? {
                self.unfollowed_refused(ids.rotation)?;
                // The tilt's way kept just now: it never moved.
                self.after_move(ids.tilt)?;
                return Ok(Err(Refused::Unfollowed { tilt_moved: false }));
            }
            #[cfg(test)]
            if let Some(d) = (role == Role::Tilt)
                .then(|| self.stall_after_tilt_way.take())
                .flatten()
            {
                self.ctl.skip(d);
            }
        }
        let legs = turn::ordered_move(&mut self.ctl, stand, ids, to, guard);
        if let Err(
            Refused::Unfollowed { .. }
            | Refused::Unconfirmed {
                unfollowed: true, ..
            },
        ) = legs
        {
            self.unfollowed_refused(ids.rotation)?;
        }
        for id in [ids.tilt, ids.rotation] {
            self.after_move(id)?;
        }
        Ok(legs)
    }

    /// The words of a move `stand move` refused, `raws` the tilt's then
    /// the rotation's readings before it.
    fn refused_words(&self, stand: &Stand, ids: Ids, raws: [u16; 2], e: Refused) -> String {
        let raw_of = |role| match role {
            Role::Tilt => raws[0],
            Role::Rotation => raws[1],
        };
        match e {
            Refused::Plan(role, e) => plan_refusal(ids.of(role), stand.axis(role), raw_of(role), e),
            Refused::Seam(role) => {
                seam_refusal(ids.of(role), Some(stand.axis(role)), raw_of(role), 0.0)
            }
            Refused::Control(e) => control(e),
            Refused::Unconfirmed { message, .. } => message,
            Refused::Missed(miss) => miss.to_string(),
            Refused::Unfollowed { tilt_moved } => unfollowed_words(
                tilt_moved,
                self.guard(ids.rotation),
                "The cable wind is known again: run the move again.",
            ),
        }
    }

    /// Move the stand one servo after the other, as a test does. A
    /// refusal before either leg moves nothing. Later failures can leave
    /// the stand partway through the turn.
    pub fn move_to(&mut self, target: Target<'_>, id: Option<u8>) -> Result<Moved, String> {
        self.need_store()?;
        let s = self.stand_for(id)?.clone();
        self.guard(s.rotation.bus_id)?;
        let stand = s.stand().expect("stand_for gives a stand set up");
        let ids = Ids {
            tilt: s.tilt.bus_id,
            rotation: s.rotation.bus_id,
        };
        let pair = [ids.tilt, ids.rotation];
        let raws = self.ctl.scan_and_read(pair).map_err(control)?;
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
                    format!(
                        "the stand's limits don't reach {}: its {} servo needs {:.1}°, outside \
                         its limits {:.1}° to {:.1}°",
                        p.label_as_typed(name),
                        role_name(u.role),
                        u.need_deg,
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
                // An angle left out: where the servo reads, which must be
                // inside its limits (if either is in its gap, nothing moves).
                let angle = |role: Role, deg: Option<f64>| match deg {
                    Some(d) if d.is_finite() => Ok(d),
                    Some(_) => Err("an angle is a number of degrees".to_string()),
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
        #[cfg(test)]
        if let Some((bus, elapsed, shifted)) = self.ctl.drift_before_plan.take() {
            self.ctl.skip(elapsed);
            assert!(bus.bus().turn_by_hand(ids.rotation, shifted));
        }
        let legs = self.kept_ordered_move(&stand, ids, raws, to)?;
        let legs = legs.map_err(|e| self.refused_words(&stand, ids, raws, e))?;
        let moves = legs.iter().map(|l| leg_row(&stand, ids, l)).collect();
        let mut moved = self.moved(position, 0, moves);
        // Named as the user typed it: `move 6D` says "To 6 Down (6D)"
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
            let key = self.info.key.clone();
            let (changed, s) = StandStore::update_at(&p, |s| {
                let servo = s
                    .stands
                    .iter_mut()
                    .filter(|st| st.controller == key)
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
                .filter(|st| st.controller == self.info.key)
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
        // A wiggle isn't a guarded step: the rotation, while its cable
        // wind isn't known, jogs only by guarded steps (Norm 201).
        if self.rotation_unknown(id) {
            self.guard(id)?;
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
            let out = self.make(id, start, &there, Jog::Out)?;
            legs.push(t..self.ctl.wall_now());
            let end = out.to_raw;
            let back = geometry::raw_move(end, i32::from(first) - i32::from(end));
            if back.crosses_seam {
                return Err(seam_refusal(id, axis.as_ref(), end, 0.0));
            }
            let t = self.ctl.wall_now();
            let home = self.make(id, end, &back, Jog::Back)?;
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
                "several stand controllers: say which with --controller ({})",
                names()
            )),
        },
    }
}

#[path = "bench_guard.rs"]
mod guard;
#[path = "bench_kept.rs"]
mod kept;
pub(crate) use guard::guarded_size;
#[cfg(test)]
pub(crate) use guard::STALLED_WORDS;
pub(crate) use kept::{say_so, ConfirmZero};
pub use kept::{WindConfirm, WindRow, Winds};

#[cfg(test)]
#[path = "bench_tests.rs"]
mod tests;

/// The words of a move refused as [`Refused::Unfollowed`] (Norm 209,
/// Hugh 185 on #3176): what moved, that the stand wasn't followed, and
/// then `refused`, the guard's words once the lapse was re-checked, or the
/// caller's `known` words when it came back known.
pub(super) fn unfollowed_words(
    tilt_moved: bool,
    refused: Result<(), String>,
    known: &str,
) -> String {
    let then = after_lapse(refused, known);
    format!("{}. {then}", lost_before_turn(tilt_moved))
}

fn after_lapse(refused: Result<(), String>, known: &str) -> String {
    match refused {
        Err(e) => {
            let mut c = e.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        }
        Ok(()) => known.to_string(),
    }
}

/// What happened before a guarded rotation lost tracking, independent
/// of whether the subsequent release was confirmed.
pub(super) fn lost_before_turn(tilt_moved: bool) -> String {
    let what = match tilt_moved {
        true => "the tilt went level but the rotation didn't turn",
        false => "nothing moved",
    };
    format!(
        "{} before the rotation turned, so {what}",
        super::wind::NOT_FOLLOWED
    )
}
