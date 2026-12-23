//! The stands set up on this computer: for each, which controller and
//! which two servos it is, and what Set Up learnt about it (#3030): each
//! servo's role, direction, zero and limits, and the positions taught by
//! hand on a stand built differently.
//!
//! The store is one file, `stands.json` in the settings folder (beside
//! `clocks.json`), read whole and replaced whole: a change is read,
//! made and written under the store's lock, and written to a new file
//! that then moves over the old one, so a reader never sees half of it
//! and two changes at once both keep.
//!
//! **Identity.** A stand is its controller ([`ControllerKey`]: the USB
//! serial number, or the port path when the board has none) and the bus
//! IDs of its two servos, whichever role each has: telling the roles
//! apart is Set Up's first step, and doesn't make it another stand.

use std::fs;
use std::path::{Path, PathBuf};

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

use super::bench::role_name;
use super::feetech::MAX_ID;
use super::geometry::{counts_of, Axis, Direction, Limits, Role, Stand, COUNTS_PER_TURN};
use super::port::ControllerKey;
use super::setup::{limits_words, StandLimits};
use crate::session::Position;

/// The store's schema name.
pub(crate) const SCHEMA: &str = "timegrapher.stands/1";

/// The store's file name in the settings folder.
pub(crate) const STORE_FILE: &str = "stands.json";

/// A field an older store kept and this one doesn't: whatever it held is
/// read and dropped, so the file still opens and the settings compare
/// equal to ones that never had it. Never written.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Dropped;

impl<'de> Deserialize<'de> for Dropped {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        IgnoredAny::deserialize(d).map(|_| Dropped)
    }
}

/// What Set Up knows of one servo. Everything but the bus ID is filled
/// in step by step, so each may be missing until Set Up gets there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ServoSettings {
    pub(crate) bus_id: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) direction: Option<Direction>,
    /// The raw count at angle 0: the rest pose (Match), or on a stand
    /// built differently where teaching started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) zero: Option<u16>,
    /// Low and high limits, degrees in the stand's frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) limits_deg: Option<[f64; 2]>,
    /// What a store written while the cable wind was followed (#3099,
    /// taken out by plan #3198) kept of it: read so such a file still
    /// opens, and never written again.
    #[serde(default, skip_serializing)]
    pub(crate) wind_counts: Dropped,
    #[serde(default, skip_serializing)]
    pub(crate) wind: Dropped,
    #[serde(default, skip_serializing)]
    pub(crate) not_known_why: Dropped,
    #[serde(default, skip_serializing)]
    pub(crate) moving: Dropped,
    #[serde(default, skip_serializing)]
    pub(crate) released_raw: Dropped,
    #[serde(default, skip_serializing)]
    pub(crate) released_at: Dropped,
}

impl ServoSettings {
    /// Keep `direction`. Another way mirrors every angle, so the limits
    /// kept under the old one would leave the seam inside them: they are
    /// forgotten, and Finish keeps new ones (Norm 227 on #3234).
    pub(crate) fn set_direction(&mut self, direction: Option<Direction>) {
        if self.direction != direction {
            self.limits_deg = None;
        }
        self.direction = direction;
    }

    /// A servo known only by its bus ID.
    pub(crate) fn new(bus_id: u8) -> Self {
        ServoSettings {
            bus_id,
            direction: None,
            zero: None,
            limits_deg: None,
            wind_counts: Dropped,
            wind: Dropped,
            not_known_why: Dropped,
            moving: Dropped,
            released_raw: Dropped,
            released_at: Dropped,
        }
    }

    /// The counts from the zero that reading `raw` gives: the reading
    /// less the zero, never taken round the turn. No move of a servo with
    /// a zero crosses its encoder's seam (Set Up's free steps are refused
    /// there, Norm 216 on #3198, and a set-up servo's seam is in its gap),
    /// so this is its one place. None before a zero is kept.
    pub(crate) fn counts_from_zero(&self, raw: u16) -> Option<i32> {
        Some(i32::from(raw) - i32::from(self.zero?))
    }

    /// The servo's angle at `counts` from its zero, the way the user sees
    /// it, degrees; None before its direction is known.
    pub(crate) fn angle_of(&self, counts: i32) -> Option<f64> {
        Some(f64::from(self.direction?.sign() * counts) * 360.0 / f64::from(COUNTS_PER_TURN))
    }

    /// The servo's geometry as `role`, once Set Up has given it a
    /// direction, a zero and limits.
    pub(crate) fn axis(&self, role: Role) -> Option<Axis> {
        let [low, high] = self.limits_deg?;
        let limits = Limits::new(low, high).ok()?;
        Axis::new(role, self.direction?, self.zero?, limits)
    }

    /// Take `axis`'s direction, zero and limits (after Set Up, or after
    /// the seam was centred and the zero moved).
    pub(crate) fn set_axis(&mut self, axis: &Axis) {
        self.direction = Some(axis.direction());
        self.zero = Some(axis.zero());
        self.limits_deg = Some([axis.limits().low_deg(), axis.limits().high_deg()]);
    }

    fn validate(&self, role: Role) -> Result<(), String> {
        let name = role_name(role);
        if self.bus_id > MAX_ID {
            return Err(format!(
                "{name} servo: bus ID {} is over {MAX_ID}",
                self.bus_id
            ));
        }
        if self.zero.is_some_and(|z| z >= COUNTS_PER_TURN) {
            return Err(format!("{name} servo: zero is not a count of one turn"));
        }
        if let Some([low, high]) = self.limits_deg {
            Limits::new(low, high).map_err(|e| {
                format!(
                    "{name} servo: limits that can't be used. {}",
                    limits_words(role, e)
                )
            })?;
        }
        Ok(())
    }
}

/// A position taught by hand (#3030 variant B): both servos' counts from
/// their zeros (Norm 192 on #3099, section 4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Taught {
    /// Witschi's code for the position ([`Position::code`]).
    pub(crate) position: String,
    /// Counts from each zero, rotation then tilt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) counts: Option<[i32; 2]>,
    /// A store written before #3099 kept raw counts of one turn here; each
    /// is turned into counts from the zero once, as it is read
    /// ([`StandSettings::convert_taught`]), and never written again.
    #[serde(default, skip_serializing)]
    pub(crate) tilt: Option<u16>,
    #[serde(default, skip_serializing)]
    pub(crate) rotation: Option<u16>,
}

impl Taught {
    /// Counts from each zero, rotation then tilt.
    pub(crate) fn at(&self) -> [i32; 2] {
        self.counts.unwrap_or_default()
    }
}

/// One stand's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StandSettings {
    pub(crate) controller: ControllerKey,
    pub(crate) rotation: ServoSettings,
    pub(crate) tilt: ServoSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) taught: Vec<Taught>,
    /// Teaching is under way (#3030 variant B): My Stand Is Built
    /// Differently was pressed and Finish hasn't kept the limits since, so
    /// the stand is taught, not matched, and not set up, even before a
    /// position is saved (Hugh 154, Felix 43). Finish and Match clear it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) teaching: bool,
    /// The rotation's reach that a store written with the Reach step
    /// (#3099, taken out by plan #3198) kept: read so such a file still
    /// opens, and never written again.
    #[serde(default, skip_serializing)]
    reach_deg: Dropped,
}

/// Who a stand is: its controller and its two servos' bus IDs, lower ID
/// first. A station keeps its stand by this (#3030, Identity), so a board
/// with a USB serial number keeps its pairing in another port.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StandId {
    pub(crate) controller: ControllerKey,
    pub(crate) bus_ids: [u8; 2],
}

impl StandId {
    pub(crate) fn new(controller: ControllerKey, a: u8, b: u8) -> Self {
        StandId {
            controller,
            bus_ids: [a.min(b), a.max(b)],
        }
    }
}

impl StandSettings {
    /// A stand known only by its controller and its servos' bus IDs.
    pub(crate) fn new(controller: ControllerKey, rotation_id: u8, tilt_id: u8) -> Self {
        StandSettings {
            controller,
            rotation: ServoSettings::new(rotation_id),
            tilt: ServoSettings::new(tilt_id),
            taught: Vec::new(),
            teaching: false,
            reach_deg: Dropped,
        }
    }

    pub(crate) fn id(&self) -> StandId {
        StandId::new(
            self.controller.clone(),
            self.rotation.bus_id,
            self.tilt.bus_id,
        )
    }

    /// The stand's geometry (variant A), once both servos are set up. A
    /// stand taught position by position (variant B) has none: its
    /// positions are where it was taught, not the reference design's.
    pub(crate) fn stand(&self) -> Option<Stand> {
        if self.taught_way() {
            return None;
        }
        Stand::new(
            self.rotation.axis(Role::Rotation)?,
            self.tilt.axis(Role::Tilt)?,
        )
    }

    /// Whether the stand is taught position by position rather than
    /// matched to the reference design: being taught, or with a position
    /// saved.
    pub(crate) fn taught_way(&self) -> bool {
        self.teaching || !self.taught.is_empty()
    }

    /// Whether the stand is set up either way: matched to the reference
    /// design ([`StandSettings::stand`]), or taught position by position,
    /// with Finish done since teaching last started; and both servos'
    /// limits kept and each seam in its gap, as Finish leaves them. A
    /// Match or Finish stopped part way can leave a seam inside the
    /// limits, which refuses some turns (#3571).
    pub(crate) fn set_up(&self) -> bool {
        let ready = |servo: &ServoSettings, role| servo.axis(role).is_some_and(|a| a.seam_in_gap());
        let taught = !self.teaching && !self.taught.is_empty();
        (self.stand().is_some() || taught)
            && ready(&self.rotation, Role::Rotation)
            && ready(&self.tilt, Role::Tilt)
    }

    /// Keep `limits` for both servos.
    pub(crate) fn keep_limits(&mut self, limits: &StandLimits) {
        self.rotation.limits_deg = Some(limits.rotation);
        self.tilt.limits_deg = Some(limits.tilt);
    }

    /// The counts taught for `p`, if any.
    pub(crate) fn taught(&self, p: Position) -> Option<&Taught> {
        self.taught
            .iter()
            .find(|t| Position::parse(&t.position) == Some(p))
    }

    /// Keep `counts` (from each zero, rotation then tilt) as `p`, over
    /// any taught before.
    pub(crate) fn teach(&mut self, p: Position, counts: [i32; 2]) {
        self.taught
            .retain(|t| Position::parse(&t.position) != Some(p));
        self.taught.push(Taught {
            position: p.code().to_string(),
            counts: Some(counts),
            tilt: None,
            rotation: None,
        });
    }

    /// Turn positions taught in a store written before #3099 (raw counts of
    /// one turn) into counts from each zero, once: each raw count is read
    /// through its servo's kept axis, whose limits span less than a turn,
    /// so it has one angle. A position either of whose counts reads
    /// outside, or whose servo has no axis, is dropped: it shows as not
    /// taught (Norm 192, section 4).
    pub(crate) fn convert_taught(&mut self) {
        let axes = [
            self.rotation.axis(Role::Rotation),
            self.tilt.axis(Role::Tilt),
        ];
        let from = |axis: &Option<Axis>, raw: u16| match axis.as_ref()?.reading(raw) {
            super::geometry::Reading::Inside { deg } => {
                Some(axis.as_ref()?.direction().sign() * counts_of(deg).round() as i32)
            }
            super::geometry::Reading::Outside { .. } => None,
        };
        self.taught.retain_mut(|t| {
            if t.counts.is_some() || (t.rotation.is_none() && t.tilt.is_none()) {
                // Counted from the zero already, or nothing to turn: the
                // check refuses one with no counts.
                t.tilt = None;
                t.rotation = None;
                return true;
            }
            let counts = match (t.rotation, t.tilt) {
                (Some(r), Some(tl)) => from(&axes[0], r).zip(from(&axes[1], tl)),
                _ => None,
            };
            t.counts = counts.map(|(r, tl)| [r, tl]);
            t.tilt = None;
            t.rotation = None;
            t.counts.is_some()
        });
    }

    /// The servo on `bus_id` may have been recentred by a step whose
    /// answer never came, so its counts can't be trusted: its zero and
    /// limits are forgotten, and every taught position with them, so the
    /// stand counts as not set up until Set Up matches it again (Felix
    /// 38). A servo not of this stand changes nothing.
    pub(crate) fn forget(&mut self, bus_id: u8) {
        for servo in [&mut self.tilt, &mut self.rotation] {
            if servo.bus_id == bus_id {
                servo.zero = None;
                servo.limits_deg = None;
                self.taught.clear();
            }
        }
    }

    /// The servo on `bus_id` was recentred: every count it reads moved by
    /// `shift`. Its zero moves with them, so every angle stays where it
    /// was (Norm 164 on #3034); the positions taught,
    /// counted from the zero, don't move (Norm 192 on #3099). A servo not
    /// of this stand changes nothing.
    pub(crate) fn shift(&mut self, bus_id: u8, shift: i32) {
        let turn = i32::from(COUNTS_PER_TURN);
        let moved = |c: u16| (i32::from(c) + shift).rem_euclid(turn) as u16;
        for servo in [&mut self.tilt, &mut self.rotation] {
            if servo.bus_id == bus_id {
                servo.zero = servo.zero.map(moved);
            }
        }
    }

    fn validate(&self) -> Result<(), String> {
        self.rotation.validate(Role::Rotation)?;
        self.tilt.validate(Role::Tilt)?;
        if self.rotation.bus_id == self.tilt.bus_id {
            return Err(format!(
                "rotation and tilt servos share bus ID {}",
                self.rotation.bus_id
            ));
        }
        let mut seen = Vec::new();
        for t in &self.taught {
            let p = Position::parse(&t.position)
                .ok_or_else(|| format!("taught position \"{}\" is not a position", t.position))?;
            if seen.contains(&p) {
                return Err(format!("position {} taught twice", p.code()));
            }
            if t.counts.is_none() {
                return Err(format!("position {}: no counts", p.code()));
            }
            seen.push(p);
        }
        Ok(())
    }
}

/// Every stand set up on this computer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StandStore {
    pub(crate) schema: String,
    #[serde(default)]
    pub(crate) stands: Vec<StandSettings>,
}

impl Default for StandStore {
    fn default() -> Self {
        StandStore {
            schema: SCHEMA.to_string(),
            stands: Vec::new(),
        }
    }
}

/// Where the user's store lives: the settings folder core's clock store
/// uses ([`crate::clockstore::config_dir`]).
pub(crate) fn path() -> Option<PathBuf> {
    crate::clockstore::config_dir().map(|d| d.join(STORE_FILE))
}

/// The lock held while the store file `p` is read, changed and written,
/// creating its folder: [`crate::temp_lock::file`], as the clock store's.
fn lock(p: &Path) -> Result<fs::File, String> {
    crate::temp_lock::file("stands", p)
}

impl StandStore {
    /// The store file `p`; empty if it does not exist.
    pub(crate) fn load_from(p: &Path) -> Result<StandStore, String> {
        match fs::read_to_string(p) {
            Ok(text) => {
                let mut store: StandStore =
                    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
                store
                    .stands
                    .iter_mut()
                    .for_each(StandSettings::convert_taught);
                store
                    .validate()
                    .map_err(|e| format!("{}: {e}", p.display()))?;
                Ok(store)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StandStore::default()),
            Err(e) => Err(format!("{}: {e}", p.display())),
        }
    }

    /// Change the store file `p` under its lock: read, changed by
    /// `change`, checked and written back whole. An error from `change` or
    /// the check leaves the file as it was. Gives `change`'s result and the
    /// store as written. The callers (S3b's `timegrapher stand`, the app)
    /// pass [`path`].
    pub(crate) fn update_at<T>(
        p: &Path,
        change: impl FnOnce(&mut StandStore) -> Result<T, String>,
    ) -> Result<(T, StandStore), String> {
        let _lock = lock(p)?;
        let mut s = StandStore::load_from(p)?;
        let t = change(&mut s)?;
        s.validate()?;
        let text = serde_json::to_string_pretty(&s).map_err(|e| e.to_string())? + "\n";
        crate::library::write_atomic(p, text.as_bytes())?;
        Ok((t, s))
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!("schema \"{}\", expected \"{SCHEMA}\"", self.schema));
        }
        // A servo belongs to one stand: two stands on one controller (one
        // board, four servos) share no bus ID (Vernon 232 on #3034).
        let mut taken: Vec<(&ControllerKey, u8)> = Vec::new();
        for s in &self.stands {
            s.validate()?;
            for id in [s.rotation.bus_id, s.tilt.bus_id] {
                if taken.contains(&(&s.controller, id)) {
                    return Err(format!("two stands on one controller share bus ID {id}"));
                }
                taken.push((&s.controller, id));
            }
        }
        Ok(())
    }

    /// The stand `id`, if it is set up.
    pub(crate) fn get(&self, id: &StandId) -> Option<&StandSettings> {
        self.stands.iter().find(|s| s.id() == *id)
    }

    /// Keep `settings`, over the stand of the same identity if there is one.
    pub(crate) fn set(&mut self, settings: StandSettings) {
        let id = settings.id();
        match self.stands.iter_mut().find(|s| s.id() == id) {
            Some(s) => *s = settings,
            None => self.stands.push(settings),
        }
    }

    /// Keep every stand kept by the controller `from` by `to` instead
    /// (#3220): the same board, known now by its USB port path
    /// ([`super::pairing::key_again`]).
    pub(crate) fn rekey(&mut self, from: &ControllerKey, to: &ControllerKey) {
        (self.stands.iter_mut())
            .filter(|s| s.controller == *from)
            .for_each(|s| s.controller = to.clone());
    }

    /// Forget the stand `id`; whether there was one.
    pub(crate) fn remove(&mut self, id: &StandId) -> bool {
        let before = self.stands.len();
        self.stands.retain(|s| s.id() != *id);
        self.stands.len() != before
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
