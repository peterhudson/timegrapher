//! Each sound card's clock error, measured once and kept.
//!
//! A sound card's crystal is off by a steady 10–50 ppm (1–4 s/d), so a
//! rate read against it is off by the same amount on every watch. A clock
//! log corrects one recording (see [`crate::clock`]); this store keeps each
//! input's measured error so that live readings and recordings without a
//! log are corrected too. It is a small JSON file in the user's settings
//! folder (`clocks.json` under `timegrapher/`, or under the folder named by
//! `TIMEGRAPHER_CONFIG_DIR`), shared by the command line and the app.
//!
//! An input is told apart by its endpoint id where it was measured on one
//! (#2406): two inputs of one name (two of the same USB adapter) each
//! keep their own correction. An entry kept by name alone (typed in, from
//! a clock log, or kept before #2406) is used for an input of that name,
//! except where another input listed now shares the name (the app knows
//! the inputs listed): then which one it was measured on isn't known, and
//! none is used ([`Kept::Ambiguous`]).
//! Under PipeWire or PulseAudio the system's default input is one id
//! whatever card is behind it, so a correction stored for it holds only
//! while the same card stays the default: a new card made the default is
//! read with the old card's correction until that entry is forgotten or
//! replaced. On Linux, two cards of one name get their ids in the order
//! they were plugged in, so plugged in the other way round they swap.

use crate::clock::ClockFit;
use crate::usbclock::MAX_CARD_PPM;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = "timegrapher.clocks/2";
/// The store before #657, when `ppm` was ppm slow: read with each `ppm`'s
/// sign changed, and written back as [`SCHEMA`] on the next save.
pub const SCHEMA_1: &str = "timegrapher.clocks/1";

/// One input's measured clock error.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceClock {
    /// The input's name, as `timegrapher devices` lists it.
    pub device: String,
    /// The input's endpoint id, as `timegrapher devices` lists it, when it
    /// was measured on one; None for an entry kept by name alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// How fast the card's clock runs, ppm. Positive means it gains on
    /// true time, so uncorrected rates read slow by `ppm` × 0.0864 s/d.
    pub ppm: f64,
    /// Standard error of `ppm`.
    #[serde(default)]
    pub ppm_sd: Option<f64>,
    /// Seconds of audio the measurement spans.
    pub span_s: f64,
    /// When it was measured, UTC.
    pub measured_utc: String,
    /// How: "measure" (listening against the system clock), "log" (a
    /// recording's clock log) or "set" (typed in).
    pub source: String,
}

impl DeviceClock {
    pub fn from_fit(device: &str, fit: &ClockFit, measured_utc: String, source: &str) -> Self {
        DeviceClock {
            device: device.to_string(),
            id: None,
            ppm: fit.ppm,
            ppm_sd: fit.ppm_sd.is_finite().then_some(fit.ppm_sd),
            span_s: fit.span_s,
            measured_utc,
            source: source.to_string(),
        }
    }

    /// The same, kept for the input with endpoint id `id`.
    pub fn with_id(self, id: Option<String>) -> Self {
        DeviceClock { id, ..self }
    }

    /// The input it is kept for.
    pub fn input(&self) -> InputId {
        InputId {
            id: self.id.clone(),
            name: self.device.clone(),
        }
    }

    /// What the card's error does to a rate, s/d: subtract it from a rate
    /// read on the card's clock.
    pub fn rate_error_s_per_day(&self) -> f64 {
        crate::clock::rate_error_s_per_day(self.ppm)
    }

    /// A rate read on the card's clock, corrected onto true time, s/d.
    pub fn correct_rate(&self, card_rate_s_per_day: f64) -> f64 {
        correct_rate(card_rate_s_per_day, self.ppm)
    }
}

/// An input as the store, a take and Resume tell inputs apart (#2406):
/// its endpoint id when known, and its name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InputId {
    /// The endpoint id ([`crate::capture::InputDevice::id`]); None for a
    /// file, or a recording made before #2406.
    pub id: Option<String>,
    pub name: String,
}

impl InputId {
    /// Whether `other` is the same input: by endpoint id when both have
    /// one, else by name.
    pub fn same(&self, other: &InputId) -> bool {
        match (&self.id, &other.id) {
            (Some(a), Some(b)) => a == b,
            _ => self.name == other.name,
        }
    }
}

/// What the store keeps for an input ([`ClockStore::for_input`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kept<'a> {
    /// The input's correction.
    One(&'a DeviceClock),
    /// None kept for it.
    None,
    /// Only corrections it can't be told from: kept by its name while
    /// another input shares that name, or kept for several inputs of
    /// that name when its own id isn't known. None of them is used.
    Ambiguous,
}

impl<'a> Kept<'a> {
    /// The correction to use, if one is known to be the input's.
    pub fn clock(self) -> Option<&'a DeviceClock> {
        match self {
            Kept::One(d) => Some(d),
            Kept::None | Kept::Ambiguous => None,
        }
    }
}

/// Why no correction is used for `input`, when [`Kept::Ambiguous`].
pub fn ambiguous_text(input: &InputId) -> String {
    format!(
        "The clock kept for \"{}\" isn't used: more than one input has that name, and it \
         doesn't say which one it was measured on.",
        input.name
    )
}

/// Why `which` names no input here, where it is the USB port a station
/// keeps a microphone by ([`crate::capture::kept_id`]): a correction kept
/// under a port would never be used (#3628). It points to the name, since a
/// new correction set by an endpoint id is kept as a name too.
fn kept_by_port(which: &str) -> Option<String> {
    which.starts_with("alsa:usb:").then(|| {
        format!(
            "'{which}' is a USB port, which only listening takes; clock corrections go by the \
             input's name, as `timegrapher devices` lists it"
        )
    })
}

/// A rate read on a clock `ppm` fast, corrected onto true time, s/d.
pub fn correct_rate(card_rate_s_per_day: f64, ppm: f64) -> f64 {
    (1.0 + card_rate_s_per_day / 86400.0) / crate::clock::card_scale(ppm) * 86400.0 - 86400.0
}

/// The analyze document's correction beside its unchanged sound-card rate.
/// A zero-ppm correction is still a known correction; a missing raw fit stays null.
pub fn correction_json(ppm: f64, from: &str, card_rate: Option<f64>) -> serde_json::Value {
    serde_json::json!({
        "ppm": ppm,
        "from": from,
        "rate_error_s_per_day": crate::clock::rate_error_s_per_day(ppm),
        "rate_s_per_day": card_rate.map(|r| correct_rate(r, ppm)),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClockStore {
    pub schema: String,
    pub devices: Vec<DeviceClock>,
}

impl Default for ClockStore {
    fn default() -> Self {
        ClockStore {
            schema: SCHEMA.to_string(),
            devices: Vec::new(),
        }
    }
}

/// The folder for the user's timegrapher settings: `TIMEGRAPHER_CONFIG_DIR`
/// if set, else the platform's settings folder plus `timegrapher`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("TIMEGRAPHER_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    crate::user_dirs::app_dir(crate::user_dirs::Kind::Config)
}

/// Where the store lives.
pub fn path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("clocks.json"))
}

fn user_path() -> Result<PathBuf, String> {
    path().ok_or_else(|| "no settings folder (set TIMEGRAPHER_CONFIG_DIR)".to_string())
}

/// The lock held while the store file `p` is read, changed and written,
/// creating its folder: core's [`crate::temp_lock`], keyed by the store's
/// full path, so the settings folder holds only its own files. A reader
/// takes no lock: the store is replaced whole, so it reads the store
/// before a change or after it.
fn lock(p: &Path) -> Result<fs::File, String> {
    crate::temp_lock::file("clocks", p)
}

/// A recording's provenance sidecar: its own name with `.json` added.
pub fn sidecar_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".json");
    PathBuf::from(s)
}

/// The input a recording was made on, from its provenance sidecar
/// (`take.wav.json`, written by `doctor --save`) or the `session.json` of
/// a recording folder (`device`, and `device_id` since #2406), and
/// whether another input offered then had its name (`device_twin`).
pub fn recorded_device(file: &Path) -> Option<(InputId, bool)> {
    let read = |p: PathBuf| -> Option<serde_json::Value> {
        serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
    };
    let text = |v: Option<&serde_json::Value>| v?.as_str().map(String::from);
    if let Some(v) = read(sidecar_path(file)) {
        let d = v.pointer("/recording/source/device")?;
        let id = text(d.get("id")).filter(|i| !i.is_empty());
        return Some((
            InputId {
                id,
                name: text(d.get("name"))?,
            },
            false,
        ));
    }
    let v = read(file.parent()?.join(crate::take::RECORD))?;
    let input = InputId {
        id: text(v.get("device_id")).filter(|i| !i.is_empty()),
        name: text(v.get("device"))?,
    };
    let twin = v.get("device_twin").and_then(|t| t.as_bool());
    Some((input, twin == Some(true)))
}

impl DeviceClock {
    /// How the correction was measured, in words, for every surface that
    /// lists a kept clock.
    pub fn how_text(&self) -> &'static str {
        match self.source.as_str() {
            "log" => "from a recording's clock log",
            "measure" => "while listening, against the computer's clock",
            _ => "typed in",
        }
    }

    /// The error, as the command line lists a kept clock: its size in ppm
    /// fast or slow and the rates read on it the other way, each at its
    /// place (#1470), as "18.2 ± 0.4 ppm fast (rates read 1.6 ± 0.1 s/d
    /// slow on it)".
    pub fn error_text(&self) -> String {
        use crate::figure_text::{base_digits, figure, figure_with_pm};
        let (runs, reads) = if self.ppm >= 0.0 {
            ("fast", "slow")
        } else {
            ("slow", "fast")
        };
        format!(
            "{} ppm {runs} (rates read {} s/d {reads} on it)",
            figure_with_pm(self.ppm.abs(), self.ppm_sd, base_digits::CLOCK, false),
            figure(
                self.rate_error_s_per_day().abs(),
                self.ppm_sd
                    .map(|s| crate::clock::rate_error_s_per_day(s).abs()),
                base_digits::RATE,
                false
            ),
        )
    }

    /// What to say of an error past [`MAX_CARD_PPM`], the most a sound
    /// card's own crystal gives: kept as typed, but likely a slip (#3652).
    pub fn unlikely_text(&self) -> Option<String> {
        use crate::figure_text::fixed_text;
        (self.ppm.abs() > MAX_CARD_PPM).then(|| {
            format!(
                "{} ppm is more than a sound card's clock is usually off (under {} ppm)",
                fixed_text(self.ppm, crate::figure_text::base_digits::CLOCK),
                fixed_text(MAX_CARD_PPM, 0)
            )
        })
    }

    /// Where a correction taken from the store came from, in words.
    pub fn source_text(&self) -> String {
        format!("stored for '{}', {}", self.device, self.measured_utc)
    }
}

impl ClockStore {
    /// The user's store; empty if there is none yet.
    pub fn load() -> Result<ClockStore, String> {
        match path() {
            Some(p) => ClockStore::load_from(&p),
            None => Ok(ClockStore::default()),
        }
    }

    /// A store file; empty if it does not exist.
    pub fn load_from(p: &Path) -> Result<ClockStore, String> {
        match fs::read_to_string(p) {
            Ok(text) => {
                let mut store: Self =
                    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
                if store.schema == SCHEMA_1 {
                    for d in &mut store.devices {
                        d.ppm = -d.ppm;
                    }
                    store.schema = SCHEMA.to_string();
                }
                store
                    .validate()
                    .map_err(|e| format!("{}: {e}", p.display()))?;
                Ok(store)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ClockStore::default()),
            Err(e) => Err(format!("{}: {e}", p.display())),
        }
    }

    /// Write the user's store, creating its folder.
    pub fn save(&self) -> Result<PathBuf, String> {
        let p = user_path()?;
        self.save_to(&p)?;
        Ok(p)
    }

    /// Change the user's store: it is read, changed by `change` and
    /// written back under the store's lock, so a change made by another
    /// process at the same moment is kept too (#2408). An error from
    /// `change` leaves the file as it was. Gives `change`'s result, the
    /// store as written and where it is.
    pub fn update<T>(
        change: impl FnOnce(&mut ClockStore) -> Result<T, String>,
    ) -> Result<(T, ClockStore, PathBuf), String> {
        let p = user_path()?;
        let (t, s) = ClockStore::update_at(&p, change)?;
        Ok((t, s, p))
    }

    /// [`ClockStore::update`] on the store file `p`.
    pub fn update_at<T>(
        p: &Path,
        change: impl FnOnce(&mut ClockStore) -> Result<T, String>,
    ) -> Result<(T, ClockStore), String> {
        let _lock = lock(p)?;
        let mut s = ClockStore::load_from(p)?;
        let t = change(&mut s)?;
        s.write_to(p)?;
        Ok((t, s))
    }

    /// Validate the stored mathematical domains, without imposing calibration ranges.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!(
                "unsupported clock store schema {:?}; expected {SCHEMA}",
                self.schema
            ));
        }
        for (i, d) in self.devices.iter().enumerate() {
            let field = |name: &str, detail: &str| {
                format!("devices[{i}] ({:?}) {name}: {detail}", d.device)
            };
            crate::input_domain::card_ppm(d.ppm).map_err(|e| field("ppm", &e))?;
            if d.ppm_sd.is_some_and(|v| !v.is_finite() || v < 0.0) {
                return Err(field(
                    "ppm_sd",
                    "must be finite and nonnegative, or null when unavailable",
                ));
            }
            if !d.span_s.is_finite() || d.span_s < 0.0 {
                return Err(field("span_s", "must be finite and nonnegative"));
            }
        }
        Ok(())
    }

    /// Write the store file `p` whole, under its lock. A change to a store
    /// already there goes through [`ClockStore::update_at`] instead, or a
    /// change made meanwhile by another process is lost.
    pub fn save_to(&self, p: &Path) -> Result<(), String> {
        self.validate()
            .map_err(|e| format!("{}: {e}", p.display()))?;
        let _lock = lock(p)?;
        self.write_to(p)
    }

    /// Write `p`, its lock held by the caller.
    fn write_to(&self, p: &Path) -> Result<(), String> {
        self.validate()
            .map_err(|e| format!("{}: {e}", p.display()))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Written beside the store and moved over it once whole, so a save
        // that fails part way leaves the stored corrections as they were
        // (#872).
        crate::library::write_atomic(p, (text + "\n").as_bytes())
    }

    /// The entry a person names as `which` (`--device`, a test): the one
    /// kept for that endpoint id (with or without its `host:` prefix, as
    /// `capture::find` takes it), else the input of that name
    /// ([`ClockStore::for_input`]).
    pub fn get(&self, which: &str) -> Option<&DeviceClock> {
        let bare = |id: &str| id.split_once(':').map_or(id, |(_, rest)| rest) == which;
        self.devices
            .iter()
            .find(|d| d.id.as_deref() == Some(which))
            .or_else(|| {
                self.devices
                    .iter()
                    .find(|d| d.id.as_deref().is_some_and(bare))
            })
            .or_else(|| {
                let named = InputId {
                    id: None,
                    name: which.to_string(),
                };
                self.for_input(&named, false).clock()
            })
    }

    /// [`ClockStore::get`], or why there is none to use: none kept, or
    /// several inputs of that name each with their own (#2406).
    pub fn named(&self, which: &str) -> Result<&DeviceClock, String> {
        if let Some(d) = self.get(which) {
            return Ok(d);
        }
        // Every entry of the name, as `for_input` finds them: exact, else
        // ignoring case; named as a list names them.
        let of = |same: &dyn Fn(&str) -> bool| -> Vec<&DeviceClock> {
            self.devices.iter().filter(|d| same(&d.device)).collect()
        };
        let mut found = of(&|n| n == which);
        if found.is_empty() {
            found = of(&|n| n.eq_ignore_ascii_case(which));
        }
        if found.len() < 2 {
            return Err(kept_by_port(which).unwrap_or_else(|| {
                format!("no clock correction stored for '{which}'; see `timegrapher clock list`")
            }));
        }
        let names: Vec<String> = found.iter().map(|d| self.label(d)).collect();
        let by_name = match found.iter().any(|d| d.id.is_none()) {
            true => {
                " The one kept by name alone is used once the others of its name are forgotten."
            }
            false => "",
        };
        Err(format!(
            "{} clock corrections are stored for inputs named '{which}': {}. Give the id of the \
             one to use.{by_name}",
            found.len(),
            names.join(", ")
        ))
    }

    /// The correction kept for `input`, `twin` when another input listed
    /// now has its name. The entry kept for its endpoint id is its own.
    /// Else it is told by name (an exact match, else one ignoring case),
    /// leaving out entries kept for other endpoints: one entry kept by
    /// name alone is its own unless a twin shares the name; an input
    /// whose id isn't known (an older recording, a typed name) takes the
    /// one entry of its name, and none when several are kept (#2406).
    pub fn for_input(&self, input: &InputId, twin: bool) -> Kept<'_> {
        let id = input.id.as_deref();
        if let Some(d) = id.and_then(|i| self.devices.iter().find(|d| d.id.as_deref() == Some(i))) {
            return Kept::One(d);
        }
        let usable = |d: &&DeviceClock| id.is_none() || d.id.is_none();
        let named = |same: &dyn Fn(&str) -> bool| -> Vec<&DeviceClock> {
            self.devices
                .iter()
                .filter(usable)
                .filter(|d| same(&d.device))
                .collect()
        };
        let mut found = named(&|n| n == input.name);
        if found.is_empty() {
            found = named(&|n| n.eq_ignore_ascii_case(&input.name));
        }
        match found.as_slice() {
            [] => Kept::None,
            [d] if !(twin && d.id.is_none()) => Kept::One(d),
            _ => Kept::Ambiguous,
        }
    }

    /// Add `d`, or replace the entry for its input: the one kept for its
    /// endpoint id, else one kept by its name alone (which `d`, measured
    /// on an endpoint, then takes over). An entry kept for another
    /// endpoint of the same name stays.
    pub fn set(&mut self, d: DeviceClock) {
        let at = self
            .devices
            .iter()
            .position(|e| d.id.is_some() && e.id == d.id)
            .or_else(|| {
                self.devices
                    .iter()
                    .position(|e| e.id.is_none() && e.device == d.device)
            });
        match at {
            Some(i) => self.devices[i] = d,
            None => self.devices.push(d),
        }
    }

    /// Add or replace the entry a person names as `d.device` (`clock set`,
    /// `clock from-log`): one measured on an endpoint is [`ClockStore::set`]
    /// as it is; else the entry kept for that id (with or without its
    /// `host:`), else the one entry of that name, is replaced, keeping its
    /// input's id and name. A name several stored entries share is refused,
    /// as `--device` refuses it ([`ClockStore::named`]); with no entry of
    /// that name it is kept by name alone, unless the name is a USB port
    /// ([`kept_by_port`]). Returns the entry as kept.
    pub fn set_named(&mut self, mut d: DeviceClock) -> Result<DeviceClock, String> {
        if d.id.is_none() {
            match self.named(&d.device) {
                Ok(e) => (d.id, d.device) = (e.id.clone(), e.device.clone()),
                Err(e)
                    if self
                        .devices
                        .iter()
                        .any(|o| o.device.eq_ignore_ascii_case(&d.device)) =>
                {
                    return Err(e);
                }
                Err(_) => {
                    if let Some(why) = kept_by_port(&d.device) {
                        return Err(why);
                    }
                }
            }
        }
        self.set(d.clone());
        Ok(d)
    }

    /// Remove the entry a person names as `which`: the one kept for that
    /// endpoint id, else the one kept by that name alone, else the one
    /// kept for an input of that name. Whether there was one; an error
    /// when several inputs of that name each have one.
    pub fn remove(&mut self, which: &str) -> Result<bool, String> {
        let find = |f: &dyn Fn(&DeviceClock) -> bool| self.devices.iter().position(f);
        let mut at = find(&|d| d.id.as_deref() == Some(which))
            .or_else(|| find(&|d| d.id.is_none() && d.device == which));
        if at.is_none() {
            let ids: Vec<&str> = self
                .devices
                .iter()
                .filter(|d| d.device == which)
                .filter_map(|d| d.id.as_deref())
                .collect();
            if ids.len() > 1 {
                return Err(format!(
                    "{} clock corrections are stored for inputs named '{which}'; forget one \
                     by its id ({})",
                    ids.len(),
                    ids.join(", ")
                ));
            }
            at = find(&|d| d.device == which);
        }
        Ok(at.map(|i| self.devices.remove(i)).is_some())
    }

    /// Remove the entry kept for `d`'s input (its id and name); whether
    /// there was one.
    pub fn remove_input(&mut self, d: &DeviceClock) -> bool {
        let n = self.devices.len();
        self.devices
            .retain(|e| !(e.id == d.id && e.device == d.device));
        self.devices.len() != n
    }

    /// How a list names `d`: its input's name, and its endpoint id when
    /// another entry is kept for an input of that name.
    pub fn label(&self, d: &DeviceClock) -> String {
        let shared = self.devices.iter().filter(|e| e.device == d.device).count() > 1;
        match (&d.id, shared) {
            (Some(id), true) => format!("{} ({id})", d.device),
            (None, true) => format!("{} (by name)", d.device),
            (_, false) => d.device.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(device: &str, ppm: f64) -> DeviceClock {
        DeviceClock {
            device: device.into(),
            id: None,
            ppm,
            ppm_sd: Some(0.2),
            span_s: 1200.0,
            measured_utc: "2026-10-10T03:00:00Z".into(),
            source: "set".into(),
        }
    }

    /// A kept clock's error reads as a size, fast or slow, with the rates
    /// read on it the other way, each at its place (#514, #1470).
    #[test]
    fn a_kept_clocks_error_is_its_size_fast_or_slow() {
        assert_eq!(
            entry("a", 18.2).error_text(),
            "18.2 ± 0.2 ppm fast (rates read 1.6 s/d slow on it)"
        );
        assert_eq!(
            entry("a", -18.2).error_text(),
            "18.2 ± 0.2 ppm slow (rates read 1.6 s/d fast on it)"
        );
        let mut none = entry("a", 25.0);
        none.ppm_sd = None;
        assert_eq!(
            none.error_text(),
            "25.0 ppm fast (rates read 2.2 s/d slow on it)"
        );
    }

    #[test]
    fn validates_store_domains_before_load_or_write() {
        let root = std::env::temp_dir().join(format!("tg-clock-domains-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("clocks.json");
        let mut valid = ClockStore::default();
        let mut d = entry("USB", 0.0);
        d.ppm_sd = None;
        d.span_s = 0.0;
        valid.set(d);
        valid.save_to(&path).unwrap();
        let original = fs::read(&path).unwrap();
        for (field, value) in [
            ("ppm", 1_000_000.0),
            ("ppm", f64::NAN),
            ("ppm", f64::INFINITY),
            ("ppm", f64::NEG_INFINITY),
            ("ppm_sd", -0.1),
            ("ppm_sd", f64::NAN),
            ("ppm_sd", f64::INFINITY),
            ("ppm_sd", f64::NEG_INFINITY),
            ("span_s", -1.0),
            ("span_s", f64::NAN),
            ("span_s", f64::INFINITY),
            ("span_s", f64::NEG_INFINITY),
        ] {
            let mut bad = valid.clone();
            match field {
                "ppm" => bad.devices[0].ppm = value,
                "ppm_sd" => bad.devices[0].ppm_sd = Some(value),
                _ => bad.devices[0].span_s = value,
            }
            let error = bad.save_to(&path).unwrap_err();
            assert!(error.contains(field) && error.contains("USB"), "{error}");
            assert_eq!(fs::read(&path).unwrap(), original);
            let absent = root.join("absent/clocks.json");
            assert!(bad.save_to(&absent).is_err());
            assert!(!absent.parent().unwrap().exists());
            if value.is_finite() {
                fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
                assert!(ClockStore::load_from(&path).unwrap_err().contains(field));
                fs::write(&path, &original).unwrap();
            }
        }
        let mut bad = valid.clone();
        bad.schema = "future".into();
        assert!(bad.save_to(&path).unwrap_err().contains("schema"));
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(ClockStore::load_from(&path).unwrap_err().contains("schema"));
        // Missing SD is the historical unavailable sentinel; manual span zero is valid.
        for sd in [None, Some(0.0), Some(0.2)] {
            valid.devices[0].ppm_sd = sd;
            for ppm in [999_999.0, 12.0, 0.0, -f64::MAX] {
                valid.devices[0].ppm = ppm;
                valid.save_to(&path).unwrap();
                assert_eq!(ClockStore::load_from(&path).unwrap().devices, valid.devices);
            }
        }
        valid.devices[0].ppm_sd = Some(f64::MAX);
        valid.devices[0].span_s = f64::MAX;
        valid.save_to(&path).unwrap();
        assert_eq!(ClockStore::load_from(&path).unwrap().devices, valid.devices);
        let mut doc = serde_json::to_value(&valid).unwrap();
        doc["devices"][0].as_object_mut().unwrap().remove("ppm_sd");
        fs::write(&path, doc.to_string()).unwrap();
        assert_eq!(
            ClockStore::load_from(&path).unwrap().devices[0].ppm_sd,
            None
        );
        assert!(ClockStore::load_from(&root.join("missing.json"))
            .unwrap()
            .devices
            .is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn corrects_a_rate_read_on_a_slow_card() {
        // 20 ppm slow (-20 ppm): the card's second is long, so a watch
        // reads 1.728 s/d fast on it.
        let d = entry("USB", -20.0);
        assert!((d.rate_error_s_per_day() - 1.728).abs() < 1e-9);
        assert!((d.correct_rate(10.0) - (10.0 - 1.728)).abs() < 0.001);
        assert!(correct_rate(0.0, 0.0).abs() < 1e-9);
    }

    /// A store written before #657 gave each card's error ppm slow: it is
    /// read ppm fast, and saved back in the new layout.
    #[test]
    fn a_store_written_before_the_sign_flip_keeps_its_meaning() {
        let dir = std::env::temp_dir().join(format!("tg-clocks-sign-{}", std::process::id()));
        let p = dir.join("clocks.json");
        fs::create_dir_all(&dir).unwrap();
        let old = r#"{"schema":"timegrapher.clocks/1","devices":[{"device":"USB","ppm":20.0,"ppm_sd":0.1,"span_s":600.0,"measured_utc":"2026-10-30T12:00Z","source":"measure"}]}"#;
        fs::write(&p, old).unwrap();
        let s = ClockStore::load_from(&p).unwrap();
        assert_eq!(s.schema, SCHEMA);
        let d = s.get("USB").unwrap();
        assert_eq!(d.ppm, -20.0);
        assert!((d.rate_error_s_per_day() - 1.728).abs() < 1e-9);
        s.save_to(&p).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains(SCHEMA) && text.contains("-20.0"), "{text}");
        assert_eq!(ClockStore::load_from(&p).unwrap().devices, s.devices);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_one_entry_per_device_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("tg-clocks-{}", std::process::id()));
        let p = dir.join("clocks.json");
        let mut s = ClockStore::load_from(&p).unwrap();
        assert!(s.devices.is_empty());
        s.set(entry("USB PnP Sound Device", 20.0));
        s.set(entry("Built-in Microphone", -3.0));
        s.set(entry("USB PnP Sound Device", 19.5));
        assert_eq!(s.devices.len(), 2);
        s.save_to(&p).unwrap();
        let t = ClockStore::load_from(&p).unwrap();
        assert_eq!(t.schema, SCHEMA);
        assert_eq!(t.get("usb pnp sound device").map(|d| d.ppm), Some(19.5));
        let mut t = t;
        assert_eq!(t.remove("Built-in Microphone"), Ok(true));
        assert_eq!(t.remove("Built-in Microphone"), Ok(false));
        assert!(t.get("Built-in Microphone").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Changes made at the same moment, each from its own open of the
    /// store, are all kept: every set and every forget (#2408). Each
    /// thread opens the lock file itself, as another process would.
    #[test]
    fn changes_made_at_once_are_all_kept() {
        let dir = std::env::temp_dir().join(format!("tg-clocks-at-once-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("clocks.json");
        let mut first = ClockStore::default();
        for k in 0..8 {
            first.set(entry(&format!("gone {k}"), 1.0));
        }
        first.save_to(&p).unwrap();
        let start = std::sync::Barrier::new(16);
        std::thread::scope(|scope| {
            for t in 0..16 {
                let (p, start) = (&p, &start);
                scope.spawn(move || {
                    start.wait();
                    for k in 0..10 {
                        ClockStore::update_at(p, |s| {
                            s.set(entry(&format!("card {t}.{k}"), f64::from(t)));
                            Ok(())
                        })
                        .unwrap();
                    }
                    if t < 8 {
                        let (gone, _) =
                            ClockStore::update_at(p, |s| s.remove(&format!("gone {t}"))).unwrap();
                        assert!(gone);
                    }
                });
            }
        });
        let s = ClockStore::load_from(&p).unwrap();
        assert_eq!(s.devices.len(), 160, "{:?}", s.devices);
        assert!(s.devices.iter().all(|d| d.device.starts_with("card ")));
        // A change that fails writes nothing.
        let before = fs::read(&p).unwrap();
        let e = ClockStore::update_at(&p, |s| {
            s.devices.clear();
            Err::<(), _>("refused".to_string())
        })
        .unwrap_err();
        assert_eq!(e, "refused");
        assert_eq!(fs::read(&p).unwrap(), before);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A recording's sidecar is its own name with `.json` added.
    #[test]
    fn a_sidecar_is_the_recording_name_with_json_added() {
        assert_eq!(
            sidecar_path(Path::new("takes/one/take.wav")),
            PathBuf::from("takes/one/take.wav.json")
        );
    }

    /// The input a recording was made on comes from its sidecar first,
    /// then the session.json of its folder, and is unknown with neither.
    #[test]
    fn the_recorded_input_comes_from_the_sidecar_then_the_folder() {
        let dir = std::env::temp_dir().join(format!("tg-recorded-device-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("take.wav");
        assert_eq!(recorded_device(&file), None);
        fs::write(dir.join(crate::take::RECORD), r#"{"device": "Card"}"#).unwrap();
        assert_eq!(recorded_device(&file), Some((input(None, "Card"), false)));
        fs::write(
            dir.join(crate::take::RECORD),
            r#"{"device": "Card", "device_id": "alsa:hw:CARD=Device_1,DEV=0"}"#,
        )
        .unwrap();
        assert_eq!(
            recorded_device(&file),
            Some((input(Some("alsa:hw:CARD=Device_1,DEV=0"), "Card"), false))
        );
        fs::write(
            sidecar_path(&file),
            r#"{"recording": {"source": {"device": {"name": "USB Mic"}}}}"#,
        )
        .unwrap();
        assert_eq!(
            recorded_device(&file),
            Some((input(None, "USB Mic"), false))
        );
        fs::write(
            sidecar_path(&file),
            r#"{"recording": {"source": {"device": {"id": "coreaudio:usb-2", "name": "USB Mic"}}}}"#,
        )
        .unwrap();
        assert_eq!(
            recorded_device(&file),
            Some((input(Some("coreaudio:usb-2"), "USB Mic"), false))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    fn input(id: Option<&str>, name: &str) -> InputId {
        InputId {
            id: id.map(String::from),
            name: name.into(),
        }
    }

    /// Two inputs of one name, each measured on its endpoint, keep their
    /// own corrections: neither is read with the other's, a third of that
    /// name with neither, and an older take naming only the name with
    /// neither, since which one it was made on isn't known (#2406).
    #[test]
    fn two_inputs_of_one_name_keep_their_own_corrections() {
        let ppm = |s: &ClockStore, i: &InputId, twin| s.for_input(i, twin).clock().map(|d| d.ppm);
        let mut s = ClockStore::default();
        s.set(entry("USB Audio", 20.0).with_id(Some("hw:A".into())));
        s.set(entry("USB Audio", -30.0).with_id(Some("hw:B".into())));
        assert_eq!(s.devices.len(), 2, "one entry each");
        assert_eq!(ppm(&s, &input(Some("hw:A"), "USB Audio"), true), Some(20.0));
        assert_eq!(
            ppm(&s, &input(Some("hw:B"), "USB Audio"), true),
            Some(-30.0)
        );
        assert_eq!(
            s.for_input(&input(Some("hw:C"), "USB Audio"), true),
            Kept::None
        );
        assert_eq!(
            s.for_input(&input(None, "USB Audio"), false),
            Kept::Ambiguous
        );
        assert_eq!(s.get("USB Audio"), None);
        assert_eq!(
            s.named("USB Audio"),
            Err(
                "2 clock corrections are stored for inputs named 'USB Audio': USB Audio (hw:A), \
                 USB Audio (hw:B). Give the id of the one to use."
                    .into()
            )
        );
        assert_eq!(
            s.named("Other"),
            Err("no clock correction stored for 'Other'; see `timegrapher clock list`".into())
        );
        assert_eq!(s.get("hw:B").map(|d| d.ppm), Some(-30.0));
        assert_eq!(s.named("hw:B").map(|d| d.ppm), Ok(-30.0));
        // Kept again on one endpoint: only its own entry changes.
        s.set(entry("USB Audio", 21.0).with_id(Some("hw:A".into())));
        assert_eq!(ppm(&s, &input(Some("hw:A"), "USB Audio"), true), Some(21.0));
        assert_eq!(
            ppm(&s, &input(Some("hw:B"), "USB Audio"), true),
            Some(-30.0)
        );
        // Typed in by name: kept by name, beside the endpoints' own.
        s.set(entry("USB Audio", 5.0));
        assert_eq!(s.devices.len(), 3);
        assert_eq!(ppm(&s, &input(Some("hw:A"), "USB Audio"), true), Some(21.0));
    }

    /// A correction kept by name alone (before #2406, typed in or from a
    /// log) is used for the input of that name while it is the only one;
    /// with a twin listed, which one it was measured on isn't known, so
    /// neither is corrected by it. Measured afresh on an endpoint, it is
    /// replaced.
    #[test]
    fn a_correction_kept_by_name_alone_is_not_used_for_twins() {
        let mut s = ClockStore::default();
        s.set(entry("USB Audio", 20.0));
        let a = input(Some("hw:A"), "USB Audio");
        assert_eq!(s.for_input(&a, false).clock().map(|d| d.ppm), Some(20.0));
        assert_eq!(s.for_input(&a, true), Kept::Ambiguous);
        assert_eq!(
            s.for_input(&input(None, "usb audio"), false)
                .clock()
                .map(|d| d.ppm),
            Some(20.0)
        );
        s.set(entry("USB Audio", 22.0).with_id(Some("hw:A".into())));
        assert_eq!(s.devices.len(), 1, "the name's entry taken over");
        assert_eq!(s.for_input(&a, true).clock().map(|d| d.ppm), Some(22.0));
        let b = input(Some("hw:B"), "USB Audio");
        assert_eq!(s.for_input(&b, true), Kept::None);
        assert_eq!(
            ambiguous_text(&b),
            "The clock kept for \"USB Audio\" isn't used: more than one input has that name, \
             and it doesn't say which one it was measured on."
        );
    }

    /// Forgetting by a name several inputs' entries share says which ids
    /// to forget by; by id, or the entry kept by name alone, it forgets
    /// that one only. A list names each with its id where names clash.
    #[test]
    fn forgetting_one_of_two_inputs_of_one_name() {
        let mut s = ClockStore::default();
        s.set(entry("USB Audio", 20.0).with_id(Some("hw:A".into())));
        s.set(entry("USB Audio", -30.0).with_id(Some("hw:B".into())));
        s.set(entry("Built-in", 1.0));
        assert_eq!(s.label(&s.devices[0]), "USB Audio (hw:A)");
        assert_eq!(s.label(&s.devices[2]), "Built-in");
        // One measured entry of a name: forgotten by that name.
        let mut one = ClockStore::default();
        one.set(entry("Solo", 3.0).with_id(Some("hw:S".into())));
        assert_eq!(one.remove("Solo"), Ok(true));
        assert!(one.devices.is_empty());
        let e = s.remove("USB Audio").unwrap_err();
        assert!(e.contains("hw:A, hw:B"), "{e}");
        assert_eq!(s.devices.len(), 3);
        s.set(entry("USB Audio", 5.0));
        assert_eq!(s.label(&s.devices[3]), "USB Audio (by name)");
        // --device by a name an endpoint's entry and one kept by name
        // alone share: both named, not "none stored".
        let mut pair = ClockStore::default();
        pair.set(entry("Mic", 1.0).with_id(Some("hw:M".into())));
        pair.set(entry("Mic", 2.0));
        assert_eq!(
            pair.named("Mic"),
            Err(
                "2 clock corrections are stored for inputs named 'Mic': Mic (hw:M), Mic (by \
                 name). Give the id of the one to use. The one kept by name alone is used once \
                 the others of its name are forgotten."
                    .into()
            )
        );
        assert_eq!(s.remove("USB Audio"), Ok(true));
        assert_eq!(s.devices.len(), 3, "only the entry kept by name");
        assert_eq!(s.remove("hw:B"), Ok(true));
        assert_eq!(s.devices.len(), 2);
        let a = s.devices[0].clone();
        assert!(!s.remove_input(&entry("USB Audio", 20.0)), "not hw:A's");
        assert!(s.remove_input(&a));
        assert_eq!(s.label(&s.devices[0]), "Built-in");
    }

    /// A correction typed in (or from a log) for an input already
    /// measured on its endpoint replaces that entry, by its name or its
    /// id, keeping the id, so it is the one used; a name two endpoints'
    /// entries share is refused; a new name is kept by name alone.
    #[test]
    fn a_correction_typed_in_replaces_the_measured_one() {
        let mut s = ClockStore::default();
        s.set(entry("USB Audio", 20.0).with_id(Some("alsa:hw:A".into())));
        let a = input(Some("alsa:hw:A"), "USB Audio");
        for (which, ppm) in [("USB Audio", 3.0), ("alsa:hw:A", 4.0), ("hw:A", 5.0)] {
            s.set_named(entry(which, ppm)).unwrap();
            assert_eq!(s.devices.len(), 1, "{which}");
            assert_eq!(s.devices[0].input(), a, "{which}");
            assert_eq!(s.for_input(&a, true).clock().map(|d| d.ppm), Some(ppm));
        }
        s.set(entry("USB Audio", -30.0).with_id(Some("alsa:hw:B".into())));
        let e = s.set_named(entry("USB Audio", 1.0)).unwrap_err();
        assert!(e.starts_with("2 clock corrections are stored"), "{e}");
        assert_eq!(s.devices.len(), 2);
        s.set_named(entry("Built-in", 2.0)).unwrap();
        assert_eq!(
            s.get("Built-in").map(|d| (d.id.clone(), d.ppm)),
            Some((None, 2.0))
        );
        // Measured on an endpoint: its own entry, as `set`.
        s.set_named(entry("USB Audio", 7.0).with_id(Some("alsa:hw:B".into())))
            .unwrap();
        assert_eq!(s.named("alsa:hw:B").map(|d| d.ppm), Ok(7.0));
    }

    /// The endpoint id is kept in the file, and left out for an entry
    /// kept by name, so a store written before #2406 reads as it did.
    #[test]
    fn the_endpoint_id_round_trips_and_is_optional() {
        let old = r#"{"device":"Mic","ppm":2.0,"span_s":0,"measured_utc":"t","source":"set"}"#;
        let d: DeviceClock = serde_json::from_str(old).unwrap();
        assert_eq!(d.id, None);
        assert!(!serde_json::to_string(&d).unwrap().contains("\"id\""));
        let d = d.with_id(Some("wasapi:{0.0.1}".into()));
        let back: DeviceClock = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back, d);
        assert_eq!(back.input(), input(Some("wasapi:{0.0.1}"), "Mic"));
        // Named by its id with or without the host, as `devices` takes it.
        let mut s = ClockStore::default();
        s.set(entry("USB Audio", 4.0).with_id(Some("alsa:hw:CARD=Device_1,DEV=0".into())));
        for which in ["alsa:hw:CARD=Device_1,DEV=0", "hw:CARD=Device_1,DEV=0"] {
            assert_eq!(s.named(which).map(|d| d.ppm), Ok(4.0), "{which}");
        }
    }

    /// One input is another when both endpoint ids match, and by name
    /// only when one isn't known.
    #[test]
    fn inputs_are_the_same_by_id_else_by_name() {
        let a = input(Some("hw:A"), "USB Audio");
        assert!(a.same(&input(Some("hw:A"), "Renamed")));
        assert!(!a.same(&input(Some("hw:B"), "USB Audio")));
        assert!(a.same(&input(None, "USB Audio")));
        assert!(!a.same(&input(None, "Other")));
    }

    /// A stored correction says which input it is for and when it was
    /// measured.
    #[test]
    fn a_stored_correction_says_its_input_and_when() {
        assert_eq!(
            entry("USB", 3.0).source_text(),
            "stored for 'USB', 2026-10-10T03:00:00Z"
        );
    }

    /// Each way a correction was measured has its own words, and any
    /// other source reads as typed in (#756).
    #[test]
    fn each_source_says_how_the_correction_was_measured() {
        let how = |source: &str| {
            let mut d = entry("USB", 3.0);
            d.source = source.into();
            d.how_text()
        };
        assert_eq!(how("log"), "from a recording's clock log");
        assert_eq!(
            how("measure"),
            "while listening, against the computer's clock"
        );
        assert_eq!(how("set"), "typed in");
        assert_eq!(how(""), "typed in");
    }

    /// Only a store that isn't there reads as empty: a path that can't be
    /// read for another reason (here a folder) is an error that names it
    /// (#756).
    #[test]
    fn a_store_that_cannot_be_read_is_an_error_not_empty() {
        let dir = std::env::temp_dir().join(format!("tg-clock-unreadable-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let error = ClockStore::load_from(&dir).unwrap_err();
        assert!(error.contains(&dir.display().to_string()), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }
}
