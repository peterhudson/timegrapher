//! Pairing a stand with a station (#3030, S5): the stands on this
//! computer for the app's Stand menus, and Wiggle, which moves one so the
//! user sees which it is.
//!
//! A station keeps its stand by [`StandId`]: the controller's USB serial
//! number (its port path when the board reports none) and the two servos'
//! bus IDs. Wiggle finds the controller by that key wherever it is
//! plugged in now, so a pairing survives moving the board to another
//! port. Nothing here writes the stands' settings: Set Up (S7) does.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::bench::{load_store, Bench, SCAN_UP_TO};
use super::controller::Controller;
use super::port::{self, ControllerInfo, ControllerKey};
use super::store::{StandSettings, StandStore};

pub use super::store::StandId;

/// A stand found on this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundStand {
    /// Who it is, as a station keeps it.
    pub id: StandId,
    /// "Stand A", "Stand B", …: by its place among the stands found. A
    /// person sees it only while no station has the stand ([`called`]).
    pub name: String,
    /// Its controller and servos, in words, for a hover: "Simulated
    /// controller 1, servos on bus IDs 1 and 2".
    pub detail: String,
    /// Whether Set Up has finished it (both servos have a direction, a
    /// zero and limits).
    pub set_up: bool,
}

/// What a look for stands found: the stands, and for each controller that
/// gave none, why, in a line for the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub stands: Vec<FoundStand>,
    pub notes: Vec<String>,
    /// The whole of each fault a note shortens, for the log.
    pub faults: Vec<String>,
    /// The controllers whose port couldn't be opened, each as in
    /// [`Listed::unkept`].
    pub unopened: Vec<String>,
}

/// Why a wiggle failed: a few words for the screen ("the stand's
/// controller isn't connected"), and the whole of it for a hover and the
/// log.
#[derive(Clone, Debug, PartialEq)]
pub struct WiggleFault {
    pub words: &'static str,
    pub detail: String,
}

impl WiggleFault {
    fn new(words: &'static str, detail: impl Into<String>) -> WiggleFault {
        WiggleFault {
            words,
            detail: detail.into(),
        }
    }
}

/// `words` with a capital first letter, as a hover starts.
fn capitalised(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// A stand's name by its place `i` among the stands found, from 0:
/// "Stand A" to "Stand Z", then "Stand 27" on.
fn name(i: usize) -> String {
    match u8::try_from(i).ok().filter(|i| *i < 26) {
        Some(n) => format!("Stand {}", char::from(b'A' + n)),
        None => format!("Stand {}", i + 1),
    }
}

/// The words a station's own stand goes by on that station's card
/// (#3260): the card names the station already.
pub const THIS_STATIONS_STAND: &str = "This station's stand";

/// What a person calls a stand (#3260): one a station has goes by that
/// station, "Station 1's stand", since a stand serves one station; one no
/// station has keeps the name a look gave it, `found` ("Stand A"). A
/// paired stand has no name of its own, so its name can't move with what
/// is plugged in.
pub fn called(station: Option<&str>, found: &str) -> String {
    match station {
        Some(s) => format!("{s}'s stand"),
        None => found.into(),
    }
}

/// The controller `key` names, in words.
fn controller_words(key: &ControllerKey) -> String {
    match key {
        ControllerKey::Serial(s) => format!("controller with USB serial number {s}"),
        ControllerKey::Port(p) => format!("controller on {p}, which reports no serial number"),
        ControllerKey::UsbPort(p) => {
            format!("controller in USB port {p}, which reports no serial number")
        }
        ControllerKey::Sim(n) => format!("simulated controller {n}"),
    }
}

impl StandId {
    /// A stand as a settings file keeps it, read leniently: one this build
    /// can't read (a controller kind added later, a wrong bus ID list) is
    /// `None`, so the rest of the file still loads; the bus IDs come back
    /// lower first, as [`StandId::new`] keeps them, so a hand-edited entry
    /// still matches the stand found.
    pub fn from_kept(value: serde_json::Value) -> Option<StandId> {
        let id: StandId = serde_json::from_value(value).ok()?;
        let [a, b] = id.bus_ids;
        Some(StandId::new(id.controller, a, b))
    }

    /// The stand in words, connected or not: "simulated controller 1,
    /// servos on bus IDs 1 and 2".
    pub fn detail(&self) -> String {
        let [a, b] = self.bus_ids;
        format!(
            "{}, servos on bus IDs {a} and {b}",
            controller_words(&self.controller)
        )
    }

    /// This stand once its board `from` is kept as `to` (#3220,
    /// [`keep_again`]): its own bus IDs on `to`'s board, if it is on the
    /// same board as `from`. Every stand on that board moves with it, as
    /// [`super::store::StandStore::rekey`] moves them in the stands' file.
    pub fn kept_again(&self, from: &StandId, to: &StandId) -> Option<StandId> {
        (self.controller == from.controller).then(|| StandId {
            controller: to.controller.clone(),
            bus_ids: self.bus_ids,
        })
    }
}

/// Why a controller couldn't be asked which servos answer: its port
/// couldn't be opened, or what came back on it isn't a servo bus's, as from
/// a USB device that isn't a stand.
enum NoAnswer {
    Port(String),
    Bus(String),
}

/// The stands on the controllers `infos`: those the stands' settings
/// `kept` hold for each, else the two servos that answer `scan` (one
/// stand, its roles left to Set Up). A controller with no stand kept and
/// other than two servos answering gives a note instead. Stands are named
/// in the order of their identities, so the names don't follow the
/// order the system lists ports in.
fn stands_on(
    infos: &[ControllerInfo],
    kept: &[StandSettings],
    mut scan: impl FnMut(&ControllerInfo) -> Result<Vec<u8>, NoAnswer>,
) -> Found {
    let mut found: Vec<(StandId, bool)> = Vec::new();
    let mut notes = Vec::new();
    let mut unopened = Vec::new();
    for info in infos {
        let own: Vec<&StandSettings> = kept.iter().filter(|s| info.has(&s.controller)).collect();
        if !own.is_empty() {
            found.extend(own.iter().map(|s| (s.id(), s.set_up())));
            continue;
        }
        match scan(info).as_deref() {
            Ok(&[a, b]) => found.push((StandId::new(info.key.clone(), a, b), false)),
            Ok([]) => notes.push(format!("No servo answers on {}.", info.port)),
            Ok([one]) => notes.push(format!(
                "Only one servo answers on {} (bus ID {one}); a stand has two.",
                info.port
            )),
            Ok(ids) => notes.push(format!(
                "{} servos answer on {}; a stand has two.",
                ids.len(),
                info.port
            )),
            Err(why) => {
                let (NoAnswer::Port(e) | NoAnswer::Bus(e)) = why;
                notes.push(format!("Couldn't look on {}: {e}", info.port));
                if matches!(why, NoAnswer::Port(_)) {
                    unopened.push(info.key.text());
                }
            }
        }
    }
    found.sort();
    found.dedup_by(|a, b| a.0 == b.0);
    Found {
        stands: found
            .into_iter()
            .enumerate()
            .map(|(i, (id, set_up))| FoundStand {
                name: name(i),
                detail: capitalised(&id.detail()),
                id,
                set_up,
            })
            .collect(),
        notes,
        faults: Vec::new(),
        unopened,
    }
}

/// The stands' settings, none where there is no file or it can't be
/// read (then why), as the bench reads them.
fn kept() -> (Vec<StandSettings>, Option<String>) {
    let (_, store, unreadable) = load_store();
    (store.stands, unreadable)
}

/// The stands on this computer (and simulated ones with `OTG_SIM_STAND`).
/// A controller with no stand kept for it is opened and its bus IDs 0 to
/// [`SCAN_UP_TO`] asked who answers, which takes a moment for each that
/// doesn't: call it off the screen's thread. Moves nothing.
pub fn find() -> Found {
    let infos = match port::list() {
        Ok(i) => i,
        Err(e) => {
            return Found {
                notes: vec![format!("Couldn't list the controllers: {e}")],
                ..Found::default()
            }
        }
    };
    let (kept, unreadable) = kept();
    let mut found = stands_on(&infos, &kept, |info| {
        let mut ctl = Controller::open(info).map_err(|e| NoAnswer::Port(e.to_string()))?;
        (ctl.scan(0..=SCAN_UP_TO)).map_err(|e| NoAnswer::Bus(e.to_string()))
    });
    if found.stands.is_empty() {
        found.notes.extend(port::sensor().map(|p| sensor_note(&p)));
    }
    if let Some(e) = unreadable {
        found.notes.push(format!("{}.", capitalised(UNREADABLE)));
        found.faults.push(e);
    }
    found
}

/// Why a look that found no stand left the port `port` out.
fn sensor_note(port: &str) -> String {
    format!("Didn't look on {port}: it is the temperature sensor's port.")
}

/// The words when the stands' settings can't be read, for a look's note
/// and a wiggle's failure; why goes to the log.
const UNREADABLE: &str = "the stands' settings can't be read";

/// Of the stands `ids`, those whose controller is in `infos`, each named
/// "Kept Stand" (no look has placed it among the others) and set up where
/// the stands' settings `kept` say so.
fn kept_connected(
    infos: &[ControllerInfo],
    ids: &[StandId],
    kept: &[StandSettings],
) -> Vec<FoundStand> {
    (ids.iter())
        .filter(|id| controller_of(infos, id).is_some())
        .map(|id| FoundStand {
            id: id.clone(),
            name: "Kept Stand".into(),
            detail: capitalised(&id.detail()),
            set_up: kept.iter().any(|s| s.id() == *id && s.set_up()),
        })
        .collect()
}

/// Which of the stands `ids` (the ones the stations keep) have their
/// controller plugged in now. Lists the ports and opens none, so it sends
/// nothing to any device: what a page may do before the user asks it to
/// look (#3030, "Nothing moves at launch").
pub fn connected(ids: &[StandId]) -> Vec<FoundStand> {
    let infos = port::list().unwrap_or_default();
    let (kept, _) = kept();
    kept_connected(&infos, ids, &kept)
}

/// Whether the controller kept as `key` is surely the board listed under
/// it, among the controllers `infos`, given the keys `others` the other
/// stations' stands are kept by (#3220, "Sure and unsure"). Only the old
/// key of a board with no serial number, its port's name
/// ([`ControllerKey::Port`]), can be in doubt: on Linux serial ports are
/// named in the order boards are found (`/dev/ttyUSB0`, `/dev/ttyUSB1`),
/// so it may now be another such board's. It is unsure while another
/// station keeps a board with no serial number, by its port name or its
/// USB port path, plugged in or not, or another such board is plugged in. A board kept by its serial
/// number or its USB port path, a simulated one, and one alone are sure.
/// Elsewhere a port's name is given by USB port (`/dev/cu.usbserial-*`
/// by location on macOS, a COM number per port on Windows), so it is
/// sure there (Max 153 on #3227).
pub(crate) fn told_apart(
    infos: &[ControllerInfo],
    key: &ControllerKey,
    others: &[ControllerKey],
) -> bool {
    told_apart_on(infos, key, others, cfg!(target_os = "linux"))
}

/// [`told_apart`], on Linux or not as `linux` says.
pub(crate) fn told_apart_on(
    infos: &[ControllerInfo],
    key: &ControllerKey,
    others: &[ControllerKey],
    linux: bool,
) -> bool {
    let ControllerKey::Port(_) = key else {
        return true;
    };
    if !linux {
        return true;
    }
    let serial_less =
        |k: &ControllerKey| matches!(k, ControllerKey::Port(_) | ControllerKey::UsbPort(_));
    let kept_elsewhere = others.iter().any(|k| serial_less(k) && k != key);
    let plugged_in = infos.iter().any(|i| serial_less(&i.key) && !i.has(key));
    !kept_elsewhere && !plugged_in
}

/// How often the app lists the ports to see a stand plugged in (#3220,
/// "When the pairing screen opens"), seconds. Listing opens no port.
pub const LIST_EVERY_S: f64 = 2.0;

/// How often the app lists the sound inputs to see that the microphone a
/// waiting plan needs is plugged in (#4245), seconds.
pub const MIC_LIST_EVERY_S: f64 = 300.0;

/// And once it is gone, so that is no longer said soon after it is plugged in
/// again, seconds.
pub const MIC_GONE_LIST_EVERY_S: f64 = 10.0;

/// A stand a station keeps, as listing the ports finds it (#3220).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// Its controller isn't plugged in.
    Missing,
    /// Plugged in, and surely the board it was kept as.
    Sure,
    /// Plugged in, but it may be a twin's board: the pairing screen asks
    /// for a Check before it is used.
    Unsure,
}

/// What listing the ports says of the stands the stations keep (#3220).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    /// The port of every controller plugged in: one not there before is a
    /// plug-in.
    pub ports: Vec<String>,
    /// The controllers plugged in that no stand kept is on, each by the key
    /// a stand on it would be kept by, as text: the same at the next start.
    pub unkept: Vec<String>,
    /// Each stand kept, in the order given.
    pub kept: Vec<Kept>,
}

/// List the ports and say, for the stands `kept` (each station's, in
/// order), which are plugged in and sure, and which controllers no station
/// keeps are plugged in. Opens no port, so it moves nothing and
/// takes no time worth a thread.
pub fn listed(kept: &[StandId]) -> Listed {
    listed_in(
        &port::list().unwrap_or_default(),
        kept,
        cfg!(target_os = "linux"),
    )
}

/// [`listed`] on the controllers `infos`, on Linux or not as `linux` says.
fn listed_in(infos: &[ControllerInfo], kept: &[StandId], linux: bool) -> Listed {
    let kept_on = |id: &StandId| -> Kept {
        if controller_of(infos, id).is_none() {
            return Kept::Missing;
        }
        // Every other station's key (told_apart_on leaves out this one's own).
        let others: Vec<ControllerKey> = kept.iter().map(|k| k.controller.clone()).collect();
        match told_apart_on(infos, &id.controller, &others, linux) {
            true => Kept::Sure,
            false => Kept::Unsure,
        }
    };
    Listed {
        ports: infos.iter().map(|i| i.port.clone()).collect(),
        unkept: (infos.iter())
            .filter(|i| !kept.iter().any(|k| i.has(&k.controller)))
            .map(|i| i.key.text())
            .collect(),
        kept: kept.iter().map(kept_on).collect(),
    }
}

/// Keep stand `id` by its board's own key from now on, once its pair is
/// sure (#3220, a Check or a sure launch): a board kept by its port's
/// name is kept by its USB port path, in the stands' settings too, so it
/// is asked about at most once. Gives the id to keep it by, or None where
/// it stays as it is.
pub fn keep_again(id: &StandId) -> Result<Option<StandId>, String> {
    let infos = port::list().map_err(|e| e.to_string())?;
    keep_again_at(&infos, id, super::store::path().as_deref())
}

/// [`keep_again`] on the controllers `infos`, with the stands' settings
/// at `path`.
fn keep_again_at(
    infos: &[ControllerInfo],
    id: &StandId,
    path: Option<&std::path::Path>,
) -> Result<Option<StandId>, String> {
    let Some(to) = key_again(infos, id) else {
        return Ok(None);
    };
    if let Some(p) = path {
        let store = StandStore::load_from(p)?;
        if store.stands.iter().any(|s| s.controller == id.controller) {
            StandStore::update_at(p, |s| {
                s.rekey(&id.controller, &to);
                Ok(())
            })?;
        }
    }
    Ok(Some(StandId {
        controller: to,
        bus_ids: id.bus_ids,
    }))
}

/// The key to keep the stand `id` by from now on (#3220): a board kept
/// by its port's name and now known by its USB port path is kept by
/// that path, so it is asked about at most once. None where the key it
/// is kept by is already the board's own, or the board isn't among
/// `infos`. Call it once the pair is sure (a Check, or a sure launch),
/// then [`super::store::StandStore::rekey`], as [`keep_again`] does.
pub(crate) fn key_again(infos: &[ControllerInfo], id: &StandId) -> Option<ControllerKey> {
    controller_of(infos, id)
        .filter(|i| i.key != id.controller)
        .map(|i| i.key.clone())
}

/// The controller `id` is on, wherever it is plugged in now.
fn controller_of<'a>(infos: &'a [ControllerInfo], id: &StandId) -> Option<&'a ControllerInfo> {
    infos.iter().find(|i| i.has(&id.controller))
}

/// The servo a wiggle turns: the rotation servo where Set Up has told
/// which it is, as Find turns (#3030, Pairing); before that, the one on
/// the higher bus ID, the rotation servo on the reference stand and the
/// simulated ones ([`port::SIM_ROTATION_ID`]).
fn wiggle_servo(id: &StandId, kept: &[StandSettings]) -> u8 {
    kept.iter()
        .find(|s| s.id() == *id)
        .map_or(id.bus_ids[1], |s| s.rotation.bus_id)
}

/// Wiggle stand `id` once: one servo turns a few degrees and back
/// ([`Bench::wiggle`]), ending where it started with its torque off. Takes
/// about a second: call it off the screen's thread.
pub fn wiggle(id: &StandId) -> Result<(), WiggleFault> {
    wiggle_times(id, 1, None).map(|_| ())
}

/// Wiggle stand `id` `times` times, as [`wiggle`]: each move it made, there
/// and back, from its command to its arrival, by the wall clock. Find
/// (#3030) listens while it moves. Stopped part way, or before it starts,
/// once `stop` is set ([`Controller::stop_on`]).
pub(crate) fn wiggle_moves(
    id: &StandId,
    times: u32,
    stop: &Arc<AtomicBool>,
) -> Result<Vec<Range<SystemTime>>, WiggleFault> {
    let legs = wiggle_times(id, times, Some(Arc::clone(stop)))?;
    Ok(legs
        .iter()
        .map(|l| UNIX_EPOCH + l.start..UNIX_EPOCH + l.end)
        .collect())
}

/// [`wiggle`] `times` times: each move by the wall clock since the Unix
/// epoch ([`super::bench::Moved::legs`]). One that fails or is stopped
/// may leave the stand away from where it was, so the app asks whether it
/// matches its drawing before it next turns the watch.
fn wiggle_times(
    id: &StandId,
    times: u32,
    stop: Option<Arc<AtomicBool>>,
) -> Result<Vec<Range<Duration>>, WiggleFault> {
    if (stop.as_ref()).is_some_and(|s| s.load(Ordering::SeqCst)) {
        return Err(WiggleFault::new(
            "it was stopped",
            "stopped before it moved",
        ));
    }
    let not_connected =
        |detail: String| WiggleFault::new("the stand's controller isn't connected", detail);
    let infos = port::list().map_err(|e| not_connected(e.to_string()))?;
    let info = controller_of(&infos, id).ok_or_else(|| {
        not_connected(format!(
            "{} isn't connected",
            capitalised(&controller_words(&id.controller))
        ))
    })?;
    let (kept, unreadable) = kept();
    if let Some(e) = unreadable {
        return Err(WiggleFault::new(UNREADABLE, e));
    }
    let mut bench = Bench::open(Some(&info.port))
        .map_err(|e| WiggleFault::new("the stand's controller didn't open", e))?;
    bench.controller().stop_on(stop);
    (bench.wiggle(Some(wiggle_servo(id, &kept)), times))
        .map(|m| m.legs().to_vec())
        .map_err(|e| {
            super::turn::forget(id);
            WiggleFault::new("the stand didn't move", e)
        })
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod tests;
