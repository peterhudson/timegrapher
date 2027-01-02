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
//! they were plugged in, so an entry is kept by its USB port too (#4164),
//! and with a twin listed only the one timed in the input's own port is
//! used. Two alike put into each other's ports still swap: nothing tells
//! them apart.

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
    /// The USB port it was measured in, as [`crate::capture::usb_port`]
    /// gives it (Linux); None elsewhere, and in a store kept before #4164
    /// or written since by v1.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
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
            port: None,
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

    /// The same, kept for the input in the USB port `port`.
    pub fn with_port(self, port: Option<String>) -> Self {
        DeviceClock { port, ..self }
    }

    /// The input it is kept for.
    pub fn input(&self) -> InputId {
        InputId {
            id: self.id.clone(),
            port: self.port.clone(),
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
    /// The USB port it is in ([`crate::capture::usb_port`]), where known.
    pub port: Option<String>,
    pub name: String,
}

impl InputId {
    /// Whether the entry `d` may be this input's, by what each is called:
    /// a Linux card's id goes by plug order and is shared by other makes
    /// (#4172), so the names must agree too. An input whose name isn't
    /// known (`hw:CARD=Device,DEV=0` or its USB port, before the inputs are
    /// listed or while it is unplugged) goes by the ports where both are
    /// known, else by the ids.
    fn may_be(&self, d: &DeviceClock) -> bool {
        let id = self.id.as_deref();
        let same_id = id.is_some() && d.id.as_deref() == id;
        let Some(bare) = id.and_then(|id| id.strip_prefix("alsa:")) else {
            return same_id || d.device.eq_ignore_ascii_case(&self.name);
        };
        match (&self.port, &d.port) {
            _ if self.name != bare => d.device.eq_ignore_ascii_case(&self.name),
            (Some(own), Some(port)) => own == port,
            _ => same_id || d.device == self.name,
        }
    }

    /// Whether its id names a Linux sound card. Another microphone can have
    /// that id the next time one is plugged in, so it tells no input alone.
    fn by_card(&self) -> bool {
        self.id
            .as_deref()
            .and_then(crate::capture::card_of)
            .is_some()
    }

    /// Whether `other` is the same input: by endpoint id when both have
    /// one, a Linux card's with its name too (#4500), else by name.
    pub fn same(&self, other: &InputId) -> bool {
        match (&self.id, &other.id) {
            (Some(a), Some(b)) => a == b && (!self.by_card() || self.name == other.name),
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

/// Why no correction is used for `input`, when [`Kept::Ambiguous`], with
/// another input of its name listed (`twin`) or none.
pub fn unused_text(input: &InputId, twin: bool) -> String {
    if twin || input.port.is_none() {
        return ambiguous_text(input);
    }
    format!(
        "The clocks kept for \"{}\" aren't used: they were measured on more than one input \
         of that name, and which one this is isn't known.",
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
    /// What [`ClockStore::load_from`] left out, in words for a log.
    #[serde(skip)]
    pub left_out: Option<String>,
}

impl Default for ClockStore {
    fn default() -> Self {
        ClockStore {
            schema: SCHEMA.to_string(),
            devices: Vec::new(),
            left_out: None,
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

/// The input `file` was recorded on ([`recorded_device`]), where it is known
/// and no other then had its name.
pub fn recorded_on(file: &Path) -> Option<InputId> {
    recorded_device(file).and_then(|(input, twin)| (!twin).then_some(input))
}

/// The input a recording was made on, from its provenance sidecar
/// (`take.wav.json`, written by `doctor --save`, with `port` and `twin`
/// beside its name since #4164) or the `session.json` of
/// a recording folder (`device`, and `device_id` since #2406, and
/// `device_port` since #4164), and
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
                port: text(d.get("port")),
                name: text(d.get("name"))?,
            },
            d.get("twin") == Some(&serde_json::Value::Bool(true)),
        ));
    }
    let v = read(file.parent()?.join(crate::take::RECORD))?;
    let input = InputId {
        id: text(v.get("device_id")).filter(|i| !i.is_empty()),
        port: text(v.get("device_port")),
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

    /// A store file; empty if it does not exist, and without the entries
    /// nothing tells apart ([`ClockStore::left_out`]).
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
                store.leave_out_alike();
                Ok(store)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ClockStore::default()),
            Err(e) => Err(format!("{}: {e}", p.display())),
        }
    }

    /// Leave out the entries nothing tells apart: of one id and one name,
    /// with no port, as v1.2.1 leaves two that had their ports when it
    /// writes the store. None could be used or named (Felix 92 and Norm
    /// 268 on #4183).
    fn leave_out_alike(&mut self) {
        let all = self.devices.clone();
        let alike = |d: &DeviceClock, e: &DeviceClock| {
            d.id.is_some()
                && d.id == e.id
                && d.port.is_none()
                && e.port.is_none()
                && d.device.eq_ignore_ascii_case(&e.device)
        };
        let one = |d: &DeviceClock| all.iter().filter(|e| alike(d, e)).count() < 2;
        self.devices.retain(one);
        let n = all.len() - self.devices.len();
        self.left_out = (n > 0).then(|| {
            format!(
                "{n} kept clocks are left out: an earlier version saved them without their USB \
                 ports, and nothing else tells whose they are. Measure them again."
            )
        });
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
    /// kept for that USB port or endpoint id (with or without its `host:`
    /// prefix, as `capture::find` takes it), else the input of that name
    /// ([`ClockStore::for_input`]). None where several share the id.
    pub fn get(&self, which: &str) -> Option<&DeviceClock> {
        match self.by_id(which).as_slice() {
            [] => {
                let named = InputId {
                    name: which.to_string(),
                    ..InputId::default()
                };
                self.for_input(&named, false).clock()
            }
            [d] => Some(d),
            _ => None,
        }
    }

    /// The entry a list names `which` ([`ClockStore::label`]) with more than
    /// its input's name, else those kept for the USB port or the endpoint id
    /// `which`, with or without its `host:` prefix. Two alike timed at different times
    /// can have one id, as cards are named in plug order (#4164): it then
    /// means the one with no port, which nothing else names, if there is
    /// just one (Norm 268 on #4183). An entry's own name goes before an id
    /// without its prefix: "default" may be both (Felix 93 and Vernon 420
    /// on #4548).
    fn by_id(&self, which: &str) -> Vec<&DeviceClock> {
        let listed = |d: &&DeviceClock| d.device != which && self.label(d) == which;
        if let Some(d) = self.devices.iter().find(listed) {
            return vec![d];
        }
        type Key = fn(&DeviceClock) -> Option<&str>;
        let name = self.devices.iter().any(|d| d.device == which);
        let bare = |id: &str| !name && id.split_once(':').is_some_and(|(_, rest)| rest == which);
        let whole = |id: &str| id == which;
        let of = |key: Key, is: &dyn Fn(&str) -> bool| {
            let found = self.devices.iter().filter(|d| key(d).is_some_and(is));
            found.collect::<Vec<_>>()
        };
        let (port, id): (Key, Key) = (|d| d.port.as_deref(), |d| d.id.as_deref());
        let ways = [of(port, &whole), of(id, &whole), of(port, &bare)];
        let found = ways.into_iter().find(|found| !found.is_empty());
        let found = found.unwrap_or_else(|| of(id, &bare));
        let no_port: Vec<&DeviceClock> = (found.iter().copied())
            .filter(|d| d.port.is_none())
            .collect();
        match no_port.len() {
            1 => no_port,
            _ => found,
        }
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
        let mut found = self.by_id(which);
        let shared = !found.is_empty();
        if found.is_empty() {
            found = of(&|n| n == which);
        }
        if found.is_empty() {
            found = of(&|n| n.eq_ignore_ascii_case(which));
        }
        if found.len() < 2 {
            return Err(kept_by_port(which).unwrap_or_else(|| {
                format!("no clock correction stored for '{which}'; see `timegrapher clock list`")
            }));
        }
        let one_port = found.iter().all(|d| d.port == found[0].port);
        let label = |d: &&DeviceClock| match shared && one_port {
            // Only the names tell them, and a card's name has a comma.
            true => format!("'{}'", self.label(d)),
            false => self.label(d),
        };
        let names: Vec<String> = found.iter().map(label).collect();
        let by_name = match found.iter().any(|d| d.id.is_none()) {
            true => {
                " The one kept by name alone is used once the others of its name are forgotten."
            }
            false => "",
        };
        let by_port = !one_port && found.iter().any(|d| self.told_by(d) != d.id.as_deref());
        // One id they share doesn't tell them; two makes' names do.
        let id = match (shared, by_port) {
            (true, true) if found.iter().any(|d| d.port.is_none()) => "name or the USB port",
            (true, true) => "USB port",
            (true, false) => "name",
            (false, true) => "id or the USB port",
            (false, false) => "id",
        };
        let of_port = |d: &DeviceClock| {
            let port = d.port.as_deref();
            port.is_some_and(|p| p == which || p.strip_prefix("alsa:") == Some(which))
        };
        let of = match shared {
            true if found.iter().all(|d| of_port(d)) => format!("for the USB port '{which}'"),
            true => format!("with the id '{which}'"),
            false => format!("for inputs named '{which}'"),
        };
        Err(format!(
            "{} clock corrections are stored {of}: {}. Give the {id} of the \
             one to use.{by_name}",
            found.len(),
            names.join(", ")
        ))
    }

    /// The correction kept for `input`, `twin` when another input listed
    /// now has its name (Norm 268 on #4164). In a USB port that is known,
    /// the entry measured in that port is its own, whatever its card is
    /// called now. With a twin listed no other is used. With none, one
    /// entry of its name from another port is its own, moved; several
    /// can't be told apart. An entry with no port, and an input whose
    /// port isn't known, go by the endpoint id and the name
    /// ([`Self::by_id_or_name`]), but a Linux card with a twin listed and
    /// no known port has none: its id may have been the twin's (#4501).
    pub fn for_input(&self, input: &InputId, twin: bool) -> Kept<'_> {
        let Some(port) = &input.port else {
            // Nor can its card's name say which of the two it is (#4501).
            let no_port = |d: &&DeviceClock| d.port.is_none() && input.may_be(d);
            if twin && input.by_card() && self.devices.iter().any(|d| no_port(&d)) {
                return Kept::Ambiguous;
            }
            // Which port an entry's twin was in, this input can't say.
            return Self::by_id_or_name(
                self.devices.iter().filter(|d| !twin || d.port.is_none()),
                input,
                twin,
            );
        };
        let own = || self.devices.iter().filter(|d| input.may_be(d));
        if let Some(d) = own().find(|d| d.port.as_ref() == Some(port)) {
            return Kept::One(d);
        }
        let mut elsewhere = own().filter(|d| d.port.is_some());
        let mut no_port = own().filter(|d| d.port.is_none());
        if twin {
            return match no_port.next() {
                Some(_) => Kept::Ambiguous,
                None => Kept::None,
            };
        }
        match (elsewhere.next(), elsewhere.next()) {
            (None, _) => Self::by_id_or_name(
                self.devices.iter().filter(|d| d.port.is_none()),
                input,
                twin,
            ),
            // One kept by the name alone gives way to one measured.
            (Some(d), None) if !no_port.any(|d| d.id.is_some()) => Kept::One(d),
            _ => Kept::Ambiguous,
        }
    }

    /// The correction of `kept` for `input` where no USB port tells: the
    /// entry kept for its endpoint id is its own (a Linux card's only with
    /// its name too, #4172). Else it is told by name (an exact match, else
    /// one ignoring case), leaving out entries kept for other endpoints:
    /// one entry kept by name alone is its own unless a twin shares the
    /// name; an input whose id isn't known (an older recording, a typed
    /// name) takes the one entry of its name, and none when several are
    /// kept (#2406).
    fn by_id_or_name<'a>(
        kept: impl Iterator<Item = &'a DeviceClock>,
        input: &InputId,
        twin: bool,
    ) -> Kept<'a> {
        let kept: Vec<&DeviceClock> = kept.collect();
        let id = input.id.as_deref();
        let same_id = |d: &&&DeviceClock| id.is_some() && d.id.as_deref() == id;
        let mut by_id = kept.iter().filter(same_id).filter(|d| input.may_be(d));
        match (by_id.next(), by_id.next()) {
            (Some(d), None) => return Kept::One(d),
            (Some(_), Some(_)) => return Kept::Ambiguous,
            (None, _) => {}
        }
        let usable = |d: &&DeviceClock| id.is_none() || d.id.is_none();
        let named = |same: &dyn Fn(&str) -> bool| -> Vec<&DeviceClock> {
            let usable = kept.iter().copied().filter(usable);
            usable.filter(|d| same(&d.device)).collect()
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

    /// [`ClockStore::keep`] where it isn't known whether a twin is listed.
    pub fn set(&mut self, d: DeviceClock) {
        self.keep(d, true);
    }

    /// Add `d`, or replace the entry for its input, `twin` when another
    /// input listed now has its name. Measured on an endpoint: the entry
    /// [`ClockStore::for_input`] would have used, else the one kept for
    /// its endpoint id with no port, so its twin's entry stays though the
    /// card has its name today (#4164, #4503). With no known USB port, else
    /// one kept by its name alone, which it then takes over. An entry kept
    /// for another endpoint of the same name stays.
    pub fn keep(&mut self, d: DeviceClock, twin: bool) {
        let input = d.input();
        let used = match self.for_input(&input, twin) {
            Kept::One(e) if d.id.is_some() => Some(e.input()),
            _ => None,
        };
        let same_id = |e: &DeviceClock| d.id.is_some() && e.id == d.id && input.may_be(e);
        let by_name = |e: &DeviceClock| d.port.is_none() && e.id.is_none() && e.device == d.device;
        let at = |f: &dyn Fn(&DeviceClock) -> bool| self.devices.iter().position(f);
        let at = at(&|e| Some(e.input()) == used)
            .or_else(|| at(&|e| e.port.is_none() && same_id(e)))
            .or_else(|| at(&by_name));
        match at {
            Some(i) => self.devices[i] = d,
            None => self.devices.push(d),
        }
    }

    /// Add or replace the entry a person names as `d.device` (`clock set`,
    /// `clock from-log`): one measured on an endpoint is [`ClockStore::set`]
    /// as it is; else the entry kept for that USB port or id (with or
    /// without its `host:`), else the one entry of that name, is replaced,
    /// keeping its input's id, port and name. A name several stored entries share is refused,
    /// as `--device` refuses it ([`ClockStore::named`]); with no entry of
    /// that name it is kept by name alone, unless the name is a USB port
    /// ([`kept_by_port`]). Returns the entry as kept.
    pub fn set_named(&mut self, d: DeviceClock) -> Result<DeviceClock, String> {
        if d.id.is_none() {
            match self.named(&d.device) {
                Ok(e) => {
                    let was = e.input();
                    let at = self.devices.iter().position(|e| e.input() == was);
                    let InputId { id, port, name } = was;
                    let d = DeviceClock {
                        id,
                        port,
                        device: name,
                        ..d
                    };
                    at.into_iter().for_each(|i| self.devices[i] = d.clone());
                    return Ok(d);
                }
                Err(e)
                    if !self.by_id(&d.device).is_empty()
                        || (self.devices.iter())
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
    /// USB port or endpoint id, else the one kept by that name alone, else the one
    /// kept for an input of that name, else the one whose id it is without its
    /// `host:`. Whether there was one; an error
    /// when `which` names several, and none is removed (#4503).
    pub fn remove(&mut self, which: &str) -> Result<bool, String> {
        if !self.by_id(which).is_empty() {
            let d = self.named(which)?.clone();
            return Ok(self.remove_input(&d));
        }
        let find = |f: &dyn Fn(&DeviceClock) -> bool| self.devices.iter().position(f);
        let mut at = find(&|d| d.id.is_none() && d.device == which);
        if at.is_none() {
            let ids: Vec<&str> = self
                .devices
                .iter()
                .filter(|d| d.device == which)
                .filter_map(|d| self.told_by(d))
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

    /// Remove the entry kept for `d`'s input (its id, port and name); whether
    /// there was one.
    pub fn remove_input(&mut self, d: &DeviceClock) -> bool {
        let n = self.devices.len();
        self.devices.retain(|e| e.input() != d.input());
        self.devices.len() != n
    }

    /// What tells the entry `d` from the others: its endpoint id, or its
    /// USB port where another has that id too (#4164).
    fn told_by<'a>(&self, d: &'a DeviceClock) -> Option<&'a str> {
        let shared = d.id.is_some() && self.devices.iter().filter(|e| e.id == d.id).count() > 1;
        let port = d.port.as_deref().filter(|_| shared);
        port.or(d.id.as_deref())
    }

    /// How a list names `d`: its input's name, and what tells it from the
    /// others ([`Self::told_by`]) when another entry is kept for an input
    /// of that name.
    pub fn label(&self, d: &DeviceClock) -> String {
        let shared = self.devices.iter().filter(|e| e.device == d.device).count() > 1;
        match (self.told_by(d), shared) {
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
            port: None,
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

    /// A recording is of the input it names, unless another then had its
    /// name: which of the two it was isn't known (#4878).
    #[test]
    fn a_recording_on_one_of_two_inputs_of_a_name_is_of_neither() {
        let dir = std::env::temp_dir().join(format!("tg-recorded-on-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("take.wav");
        for (twin, on) in [(false, Some(input(None, "USB Mic"))), (true, None)] {
            let record = serde_json::json!({"device": "USB Mic", "device_twin": twin});
            fs::write(dir.join(crate::take::RECORD), record.to_string()).unwrap();
            assert_eq!(recorded_on(&file), on, "another of its name: {twin}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn input(id: Option<&str>, name: &str) -> InputId {
        InputId {
            id: id.map(String::from),
            port: None,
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

    /// A Linux card's id can be another make's, so its name must agree too
    /// (#4500); the sound server's id is its own.
    #[test]
    fn another_make_with_the_same_card_name_is_another_input() {
        let a = input(card(0).as_deref(), MIC);
        assert!(a.same(&alike(1, 0)));
        assert!(!a.same(&input(card(0).as_deref(), "USB Audio Device")));
        let server = input(Some("alsa:default"), "Default");
        assert!(server.same(&input(Some("alsa:default"), "Renamed")));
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

    const MIC: &str = "USB PnP Sound Device, USB Audio";

    fn port(n: u8) -> Option<String> {
        Some(format!("alsa:usb:1-{n},DEV=0"))
    }

    fn card(n: u8) -> Option<String> {
        Some(format!("alsa:hw:CARD=Device_{n},DEV=0"))
    }

    /// Of several alike, the one in port `p`, its card called `c` now.
    fn alike(p: u8, c: u8) -> InputId {
        InputId {
            id: card(c),
            port: port(p),
            name: MIC.into(),
        }
    }

    fn timed(at: &InputId, ppm: f64) -> DeviceClock {
        let d = entry(&at.name, ppm).with_id(at.id.clone());
        d.with_port(at.port.clone())
    }

    fn ppm_of(s: &ClockStore, input: &InputId, twin: bool) -> Option<f64> {
        s.for_input(input, twin).clock().map(|d| d.ppm)
    }

    /// Two alike that swapped their cards' names each have the clock timed
    /// in their own USB port, and keeping one again leaves the other's as
    /// it was (#4164).
    #[test]
    fn a_clock_stays_with_its_usb_port_when_card_names_swap() {
        let mut s = ClockStore::default();
        s.keep(timed(&alike(1, 0), 20.0), true);
        // Only the first is timed: its twin has none, by either name.
        assert_eq!(ppm_of(&s, &alike(1, 1), true), Some(20.0));
        assert_eq!(s.for_input(&alike(2, 0), true), Kept::None);
        s.keep(timed(&alike(2, 1), -30.0), true);
        assert_eq!(ppm_of(&s, &alike(1, 1), true), Some(20.0));
        assert_eq!(ppm_of(&s, &alike(2, 0), true), Some(-30.0));
        s.keep(timed(&alike(1, 1), 21.0), true);
        assert_eq!(s.devices.len(), 2);
        assert_eq!(ppm_of(&s, &alike(1, 1), true), Some(21.0));
        assert_eq!(ppm_of(&s, &alike(2, 0), true), Some(-30.0));
        // A third, never timed, whose card has a name both had.
        assert_eq!(s.for_input(&alike(3, 1), true), Kept::None);
        // An input whose port isn't known can't say which twin it is.
        let unknown = input(card(1).as_deref(), MIC);
        assert_eq!(s.for_input(&unknown, true), Kept::None);
        // Through the file and back.
        let text = serde_json::to_string(&s).unwrap();
        let back: ClockStore = serde_json::from_str(&text).unwrap();
        assert_eq!(back.devices, s.devices);
    }

    /// A microphone with no twin keeps its clock in another port, and
    /// timed there it has one entry still. Where several of its name were
    /// timed, none is used, and why is said.
    #[test]
    fn a_microphone_alone_keeps_its_clock_in_another_port() {
        let mut s = ClockStore::default();
        s.keep(timed(&alike(1, 0), 20.0), false);
        assert_eq!(ppm_of(&s, &alike(3, 0), false), Some(20.0));
        assert_eq!(ppm_of(&s, &alike(3, 1), false), Some(20.0));
        s.keep(timed(&alike(3, 0), 22.0), false);
        assert_eq!(s.devices.len(), 1);
        // One typed in by name beside it gives way to it.
        s.set(entry(MIC, 5.0));
        assert_eq!(ppm_of(&s, &alike(4, 0), false), Some(22.0));
        s.keep(timed(&alike(2, 1), -30.0), true);
        assert_eq!(ppm_of(&s, &alike(3, 1), false), Some(22.0));
        assert_eq!(s.for_input(&alike(4, 0), false), Kept::Ambiguous);
        assert_eq!(
            unused_text(&alike(4, 0), false),
            format!(
                "The clocks kept for \"{MIC}\" aren't used: they were measured on more than one \
                 input of that name, and which one this is isn't known."
            )
        );
        let n = s.devices.len();
        s.keep(timed(&alike(4, 0), 7.0), false);
        assert_eq!(s.devices.len(), n + 1, "neither is replaced");
    }

    /// A clock with no port, kept before #4164 or written again by v1.2,
    /// is used for one microphone, and for neither of two alike, even the
    /// one whose card has its name. Timed again, that entry is replaced.
    #[test]
    fn a_clock_with_no_port_is_not_used_for_twins() {
        let mut s = ClockStore::default();
        s.set(entry(MIC, 20.0).with_id(card(0)));
        s.set(entry(MIC, -30.0).with_id(card(1)));
        for (p, c) in [(1, 0), (1, 1), (2, 0), (2, 1), (3, 2)] {
            assert_eq!(s.for_input(&alike(p, c), true), Kept::Ambiguous);
        }
        assert_eq!(
            unused_text(&alike(1, 0), true),
            ambiguous_text(&alike(1, 0))
        );
        assert_eq!(ppm_of(&s, &alike(1, 0), false), Some(20.0));
        assert_eq!(ppm_of(&s, &alike(2, 1), false), Some(-30.0));
        s.keep(timed(&alike(1, 0), 21.0), true);
        assert_eq!(s.devices.len(), 2);
        assert_eq!(ppm_of(&s, &alike(1, 1), true), Some(21.0));
        assert_eq!(s.for_input(&alike(2, 0), true), Kept::Ambiguous);
        // One with a port and one without: alone in a third, it may be
        // either.
        assert_eq!(s.for_input(&alike(3, 0), false), Kept::Ambiguous);
        // By name alone: one listed takes it, twins don't, nor replace it.
        let mut s = ClockStore::default();
        s.set(entry(MIC, 5.0));
        assert_eq!(ppm_of(&s, &alike(1, 0), false), Some(5.0));
        assert_eq!(s.for_input(&alike(1, 0), true), Kept::Ambiguous);
        s.keep(timed(&alike(1, 0), 21.0), true);
        assert_eq!(s.devices.len(), 2);
        let mut s = ClockStore::default();
        s.set(entry(MIC, 5.0));
        s.keep(timed(&alike(1, 0), 21.0), false);
        assert_eq!(s.devices.len(), 1);
    }

    /// Another make whose card has the same name, in the same USB port or
    /// another, isn't read with the clock kept (#4172), nor replaces it.
    /// On macOS and Windows an id is the input's own whatever its name.
    #[test]
    fn another_make_with_the_same_card_name_has_its_own_clock() {
        let other = |p| InputId {
            name: "USB Audio Device, USB Audio".into(),
            ..alike(p, 0)
        };
        let mut no_port = timed(&alike(1, 0), 20.0);
        no_port.port = None;
        for kept in [timed(&alike(1, 0), 20.0), no_port] {
            let mut s = ClockStore::default();
            s.keep(kept, false);
            for p in [1, 2] {
                assert_eq!(s.for_input(&other(p), false), Kept::None);
            }
            let no_port = InputId {
                port: None,
                ..other(1)
            };
            for twin in [false, true] {
                assert_eq!(s.for_input(&no_port, twin), Kept::None);
            }
            s.keep(timed(&other(1), 3.0), false);
            assert_eq!(s.devices.len(), 2);
            assert_eq!(ppm_of(&s, &alike(1, 0), false), Some(20.0));
            assert_eq!(ppm_of(&s, &other(1), false), Some(3.0));
        }
        let mut s = ClockStore::default();
        s.set(entry("Mic", 4.0).with_id(Some("wasapi:{0.0.1}".into())));
        let renamed = input(Some("wasapi:{0.0.1}"), "My Mic");
        assert_eq!(ppm_of(&s, &renamed, false), Some(4.0));
        // Known by its id alone, before the inputs are listed; or by its
        // port alone, unplugged.
        let mut s = ClockStore::default();
        s.set(entry(MIC, 9.0).with_id(card(0)));
        for (c, want) in [(0, Some(9.0)), (1, None)] {
            let unlisted = InputId {
                name: format!("hw:CARD=Device_{c},DEV=0"),
                ..alike(1, c)
            };
            assert_eq!(ppm_of(&s, &unlisted, false), want);
        }
        let mut s = ClockStore::default();
        s.keep(timed(&alike(1, 0), 20.0), true);
        let mut bare = alike(1, 0);
        bare.name = "hw:CARD=Device_0,DEV=0".into();
        assert_eq!(ppm_of(&s, &bare, false), Some(20.0));
        for (p, c, want) in [(1, 1, Some(20.0)), (2, 0, None)] {
            let unlisted = InputId {
                name: format!("hw:CARD=Device_{c},DEV=0"),
                ..alike(p, c)
            };
            assert_eq!(ppm_of(&s, &unlisted, false), want);
            let gone = InputId {
                id: port(p),
                port: port(p),
                name: format!("usb:1-{p},DEV=0"),
            };
            assert_eq!(ppm_of(&s, &gone, false), want);
        }
    }

    /// Two clocks can have one id, each timed while its card had that
    /// name. Named by the id, neither is taken, changed or forgotten; a
    /// list tells them by their ports, and each goes by its own.
    #[test]
    fn two_clocks_of_one_id_go_by_their_ports() {
        let mut s = ClockStore::default();
        s.keep(timed(&alike(1, 0), 20.0), true);
        s.keep(timed(&alike(2, 0), -30.0), true);
        let id = card(0).unwrap();
        for which in [id.as_str(), "hw:CARD=Device_0,DEV=0", MIC] {
            assert_eq!(s.get(which), None, "{which}");
            let e = s.named(which).unwrap_err();
            assert!(e.contains("alsa:usb:1-1,DEV=0), "), "{e}");
            let give = match which == MIC {
                true => "Give the id or the USB port of the one to use.",
                false => "Give the USB port of the one to use.",
            };
            assert!(e.contains(give), "{e}");
            let of = match which == MIC {
                true => format!("2 clock corrections are stored for inputs named '{MIC}': "),
                false => format!("2 clock corrections are stored with the id '{which}': "),
            };
            assert!(e.starts_with(&of), "{e}");
            assert!(s.set_named(entry(which, 1.0)).is_err(), "{which}");
            assert_eq!(s.devices.len(), 2, "{which}");
        }
        assert!(s.remove(&id).is_err());
        let no_port = input(Some(&id), MIC);
        assert_eq!(s.for_input(&no_port, false), Kept::Ambiguous);
        let e = s.remove(MIC).unwrap_err();
        assert!(e.contains("alsa:usb:1-1,DEV=0, alsa:usb:1-2,DEV=0"), "{e}");
        for which in ["alsa:usb:1-2,DEV=0", "usb:1-2,DEV=0"] {
            assert_eq!(s.named(which).map(|d| d.ppm), Ok(-30.0));
        }
        let typed = s.set_named(entry("alsa:usb:1-2,DEV=0", 4.0)).unwrap();
        assert_eq!(typed.input(), alike(2, 0));
        assert_eq!(ppm_of(&s, &alike(1, 1), true), Some(20.0));
        assert_eq!(ppm_of(&s, &alike(2, 1), true), Some(4.0));
        let mut one = s.clone();
        assert!(one.remove_input(&typed));
        assert_eq!(one.devices, [timed(&alike(1, 0), 20.0)]);
        assert_eq!(s.remove("alsa:usb:1-1,DEV=0"), Ok(true));
        assert_eq!(s.devices, [typed]);
    }

    /// v1.2.1 leaves `port` out as it writes the store. Those of one id and
    /// one name then have nothing to tell them: all are left out as it is
    /// read, two or three, and it says so. One whose port is kept, and one
    /// of another make, stay (Norm 268 on #4183).
    #[test]
    fn clocks_v121_left_with_nothing_to_tell_them_are_not_kept() {
        let dir = std::env::temp_dir().join(format!("tg-clocks-v121-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("clocks.json");
        // Each with its port, its card's number and its name.
        let read = |kept: &[(u8, u8, &str)]| {
            let of = |&(port, c, name): &(u8, u8, &str)| {
                let mut d = timed(&alike(port, c), f64::from(port));
                d.device = name.into();
                d
            };
            let mut s = ClockStore {
                devices: kept.iter().map(of).collect(),
                ..ClockStore::default()
            };
            for d in &mut s.devices {
                // Ports from 7 up are still in the file.
                d.port = d.port.take().filter(|_| d.ppm >= 7.0);
            }
            s.save_to(&p).unwrap();
            ClockStore::load_from(&p).unwrap()
        };
        let left = |s: &ClockStore| s.devices.iter().map(|d| d.ppm).collect::<Vec<_>>();
        let two = read(&[(1, 0, MIC), (2, 0, &MIC.to_lowercase()), (3, 1, MIC)]);
        assert_eq!(left(&two), [3.0]);
        let why = two.left_out.unwrap();
        assert!(why.starts_with("2 kept clocks"), "{why}");
        let three = read(&[(1, 0, MIC), (2, 0, MIC), (3, 0, MIC)]);
        assert_eq!(left(&three), [0.0; 0]);
        let one_port = read(&[(1, 0, MIC), (7, 0, MIC)]);
        assert_eq!(left(&one_port), [1.0, 7.0]);
        assert_eq!(one_port.left_out, None);
        // The id is then the only thing that names the one with no port.
        for which in [card(0).unwrap().as_str(), "hw:CARD=Device_0,DEV=0"] {
            assert_eq!(one_port.named(which).map(|d| d.ppm), Ok(1.0), "{which}");
            let mut s = one_port.clone();
            s.set_named(entry(which, 4.0)).unwrap();
            assert_eq!(left(&s), [4.0, 7.0], "{which}");
        }
        let mut s = one_port.clone();
        assert_eq!(s.remove(&card(0).unwrap()), Ok(true));
        assert_eq!(left(&s), [7.0]);
        // Two with none: it names neither, and all three are listed.
        let all = read(&[(1, 0, MIC), (2, 0, "Another Make"), (7, 0, MIC)]);
        let e = all.named(&card(0).unwrap()).unwrap_err();
        assert!(e.starts_with("3 clock corrections"), "{e}");
        assert!(
            e.contains("Give the name or the USB port of the one"),
            "{e}"
        );
        let mut makes = read(&[(1, 0, MIC), (2, 0, "Another Make")]);
        assert_eq!(left(&makes), [1.0, 2.0]);
        let e = makes.named(&card(0).unwrap()).unwrap_err();
        assert!(e.contains("Give the name of the one to use"), "{e}");
        assert_eq!(makes.remove("Another Make"), Ok(true));
        fs::remove_dir_all(dir).unwrap();
    }

    /// A microphone timed with no known port, while its twin is listed,
    /// takes neither's clock over; timed again, it has one entry still
    /// (#4503).
    #[test]
    fn a_clock_timed_with_no_port_takes_no_twins_clock_over() {
        let mut s = ClockStore::default();
        s.keep(timed(&alike(1, 0), 20.0), true);
        s.keep(timed(&alike(2, 0), -30.0), true);
        let unknown = input(card(0).as_deref(), MIC);
        for ppm in [60.0, 61.0] {
            s.keep(timed(&unknown, ppm), true);
            let left: Vec<f64> = s.devices.iter().map(|d| d.ppm).collect();
            assert_eq!(left, [20.0, -30.0, ppm]);
        }
        // Alone, it is the one timed before.
        let mut s = ClockStore::default();
        s.keep(timed(&alike(1, 0), 20.0), false);
        s.keep(timed(&unknown, 21.0), false);
        assert_eq!(s.devices.len(), 1);
    }

    /// "default" is one entry's name and, without its `alsa:`, another's id:
    /// it uses, sets and forgets the one of that name, whichever stands
    /// first. A whole id goes before a name (Felix 93 and Vernon 420 on
    /// #4548).
    #[test]
    fn a_name_is_forgotten_before_an_id_without_its_host() {
        for name in ["default", "hw:CARD=Device,DEV=0"] {
            let measured = entry("A Microphone", 7.0).with_id(Some(format!("alsa:{name}")));
            let both = [entry(name, 3.0), measured.clone()];
            for order in [[0, 1], [1, 0]] {
                let mut s = ClockStore {
                    devices: order.map(|i| both[i].clone()).to_vec(),
                    ..ClockStore::default()
                };
                assert_eq!(s.named(name).map(|d| d.ppm), Ok(3.0), "{name}");
                assert_eq!(s.set_named(entry(name, 4.0)), Ok(entry(name, 4.0)));
                assert_eq!(s.remove(name), Ok(true));
                assert_eq!(s.devices, std::slice::from_ref(&measured), "{name}");
                assert_eq!(s.remove(name), Ok(true));
                assert!(s.devices.is_empty(), "{name}");
                let whole = format!("alsa:{name}");
                let alone = entry(&whole, 5.0);
                let both = [alone.clone(), measured.clone()];
                s.devices = order.map(|i| both[i].clone()).to_vec();
                assert_eq!(s.named(&whole).map(|d| d.ppm), Ok(7.0), "{whole}");
                assert_eq!(s.remove(&whole), Ok(true));
                assert_eq!(s.devices, [alone], "{whole}");
            }
        }
    }

    /// Two makes timed in one USB port, under one card name: the port names
    /// neither to forget or set, and says the names that do. The name as a
    /// list gives it does too where a twin has the plain name (#4503).
    #[test]
    fn a_port_two_makes_were_timed_in_forgets_neither() {
        let other = InputId {
            name: "USB Audio Device".into(),
            ..alike(1, 0)
        };
        let kept = [timed(&alike(1, 0), 20.0), timed(&other, -30.0)];
        for order in [[0, 1], [1, 0]] {
            let mut s = ClockStore::default();
            order.iter().for_each(|&i| s.keep(kept[i].clone(), false));
            for which in ["alsa:usb:1-1,DEV=0", "usb:1-1,DEV=0"] {
                let e = s.remove(which).unwrap_err();
                let names = order.map(|i| format!("'{}'", kept[i].device)).join(", ");
                let want = format!(
                    "2 clock corrections are stored for the USB port '{which}': {names}. Give the \
                     name of the one to use."
                );
                assert_eq!(e, want);
                assert_eq!(s.devices.len(), 2, "{which}");
            }
            // The id they share is said as one, with their port kept or not.
            let mut no_port = s.clone();
            no_port.devices.iter_mut().for_each(|d| d.port = None);
            for mut s in [s.clone(), no_port] {
                let e = s.remove(&card(0).unwrap()).unwrap_err();
                let of =
                    "2 clock corrections are stored with the id 'alsa:hw:CARD=Device_0,DEV=0': ";
                assert!(e.starts_with(of), "{e}");
                assert!(e.ends_with("Give the name of the one to use."), "{e}");
            }
            assert_eq!(s.remove("USB Audio Device"), Ok(true));
            assert_eq!(s.devices, [kept[0].clone()]);
        }
        let mut s = ClockStore::default();
        s.keep(timed(&alike(2, 1), 7.0), true);
        kept.iter().for_each(|d| s.keep(d.clone(), true));
        assert!(s.remove(MIC).is_err());
        let e = s.remove("alsa:usb:1-1,DEV=0").unwrap_err();
        let listed = format!("{MIC} (alsa:usb:1-1,DEV=0)");
        assert!(e.contains(&listed), "{e}");
        assert_eq!(s.named(&listed).map(|d| d.ppm), Ok(20.0));
        assert_eq!(s.remove(&listed), Ok(true));
        assert_eq!(s.devices, [timed(&alike(2, 1), 7.0), kept[1].clone()]);
    }
}
