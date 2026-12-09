//! Pairing a stand with a station (#3030, S5): the stands on this
//! computer for the app's Stand menus, and Wiggle, which moves one so the
//! user sees which it is.
//!
//! A station keeps its stand by [`StandId`]: the controller's USB serial
//! number (its port path when the board reports none) and the two servos'
//! bus IDs. Wiggle finds the controller by that key wherever it is
//! plugged in now, so a pairing survives moving the board to another
//! port. Nothing here writes the stands' settings: Set Up (S7) does.

use super::bench::{Bench, SCAN_UP_TO};
use super::controller::Controller;
use super::port::{self, ControllerInfo, ControllerKey};
use super::store::{self, StandSettings, StandStore};

pub use super::store::StandId;

/// A stand found on this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundStand {
    /// Who it is, as a station keeps it.
    pub id: StandId,
    /// "Stand A", "Stand B", …: by its place among the stands found.
    pub name: String,
    /// Its controller and servos, in words, for a hover.
    pub detail: String,
    /// Whether Set Up has finished it (both servos have a direction, a
    /// zero and limits).
    pub set_up: bool,
}

/// What a look for stands found: the stands, and for each controller that
/// gave none, why.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub stands: Vec<FoundStand>,
    pub notes: Vec<String>,
}

/// A stand's name by its place `i` among the stands found, from 0:
/// "Stand A" to "Stand Z", then "Stand 27" on.
fn name(i: usize) -> String {
    match u8::try_from(i).ok().filter(|i| *i < 26) {
        Some(n) => format!("Stand {}", char::from(b'A' + n)),
        None => format!("Stand {}", i + 1),
    }
}

/// The controller `key` names, in words.
fn controller_words(key: &ControllerKey) -> String {
    match key {
        ControllerKey::Serial(s) => format!("controller with USB serial number {s}"),
        ControllerKey::Port(p) => format!("controller on {p}, which reports no serial number"),
        ControllerKey::Sim(n) => format!("simulated controller {n}"),
    }
}

impl StandId {
    /// The stand in words, connected or not: "simulated controller 1,
    /// servos on bus IDs 1 and 2".
    pub fn detail(&self) -> String {
        let [a, b] = self.bus_ids;
        format!(
            "{}, servos on bus IDs {a} and {b}",
            controller_words(&self.controller)
        )
    }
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
    mut scan: impl FnMut(&ControllerInfo) -> Result<Vec<u8>, String>,
) -> Found {
    let mut found: Vec<(StandId, bool)> = Vec::new();
    let mut notes = Vec::new();
    for info in infos {
        let own: Vec<&StandSettings> = kept.iter().filter(|s| s.controller == info.key).collect();
        if !own.is_empty() {
            found.extend(own.iter().map(|s| (s.id(), s.stand().is_some())));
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
                "{} servos answer on {}; the app pairs a controller with two.",
                ids.len(),
                info.port
            )),
            Err(e) => notes.push(format!("Couldn't look on {}: {e}", info.port)),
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
                detail: id.detail(),
                id,
                set_up,
            })
            .collect(),
        notes,
    }
}

/// The stands' settings, none where there is no file or it can't be
/// read (then why).
fn kept() -> (Vec<StandSettings>, Option<String>) {
    match store::path().map(|p| StandStore::load_from(&p)) {
        Some(Ok(s)) => (s.stands, None),
        Some(Err(e)) => (
            Vec::new(),
            Some(format!("Can't read the stands' settings: {e}")),
        ),
        None => (Vec::new(), None),
    }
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
                stands: Vec::new(),
                notes: vec![format!("Couldn't list the controllers: {e}")],
            }
        }
    };
    let (kept, unreadable) = kept();
    let mut found = stands_on(&infos, &kept, |info| {
        let mut ctl = Controller::open(info).map_err(|e| e.to_string())?;
        ctl.scan(0..=SCAN_UP_TO).map_err(|e| e.to_string())
    });
    found.notes.extend(unreadable);
    found
}

/// The controller `id` is on, wherever it is plugged in now.
fn controller_of<'a>(infos: &'a [ControllerInfo], id: &StandId) -> Option<&'a ControllerInfo> {
    infos.iter().find(|i| i.key == id.controller)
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
pub fn wiggle(id: &StandId) -> Result<(), String> {
    let infos = port::list().map_err(|e| e.to_string())?;
    let info = controller_of(&infos, id)
        .ok_or_else(|| format!("its {} isn't connected", controller_words(&id.controller)))?;
    let mut bench = Bench::open(Some(&info.port))?;
    let (kept, _) = kept();
    bench.wiggle(Some(wiggle_servo(id, &kept)), 1).map(|_| ())
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod tests;
