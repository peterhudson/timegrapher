//! The library of watches: one folder the app manages, holding a folder
//! per watch with its details, its photos and every take made of it.
//!
//! ```text
//! Timegrapher Data/              the library
//!   library.toml                 its format, and the fields every watch has
//!   Yacht-Master 42 replica/     one folder per watch
//!     watch.toml                 its details
//!     photos/
//!     takes/
//!       2026-10-20 14.32 Dial Up/   one standard take, unchanged
//!   Unsorted/                    takes made with Quick Listen
//!     takes/
//! ```
//!
//! A take folder is exactly a standard take (`session.toml`,
//! `session.json`, `clock.csv`, the sound, or `analysis/` for one kept as
//! its analysis alone), so everything that reads a take reads one here.
//! Everything is found by scanning, nothing by a stored path: a folder
//! with a `watch.toml` is a watch, and a folder under its `takes/` with a
//! `session.toml` or `session.json` is a take. So the library can be
//! moved, synced or restored from a backup whole. Folder names are for
//! people; each watch also has a random id in its `watch.toml`, so
//! renaming its folder loses nothing.
//!
//! `Unsorted/` (with no `watch.toml`) holds the takes made with Quick
//! Listen, which listens without picking a watch first, until each is
//! filed under a watch or deleted. No watch can be called Unsorted.
//!
//! The scan reads each take's size and what its `session.json` says, and
//! keeps them in `.cache.json` at the top of the library, rebuilt when
//! missing: a take whose files haven't changed is not read again. The
//! folders stay the truth. Nothing here deletes or repairs anything: a
//! take with sound files missing (half synced, or copied in part) is
//! listed as incomplete, as it is.
//!
//! The first copy of the app to open a library holds a lock on
//! `.library.lock` at its top while it has it open. Another copy opens it
//! read-only: it lists the watches but changes nothing, not even the
//! cache. The system lets go of the lock when the app ends, however it
//! ends, and the copy still open takes it ([`Library::take_over`], #3491).
//! The command line's changes take the same lock, but for adding a
//! take ([`Library::open_to_add`]), which needs none.

use crate::copied::Copied;
use crate::position_names::PositionNames;
use crate::session::{Manifest, Position};
use crate::stand::note::{self, StandNote};
use crate::take;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The library's format, in `library.toml`.
pub const FORMAT: u32 = 1;
pub const LIBRARY_FILE: &str = "library.toml";
pub const WATCH_FILE: &str = "watch.toml";
pub const TAKES: &str = "takes";
pub const PHOTOS: &str = "photos";
pub const CACHE_FILE: &str = ".cache.json";
/// The format of what `.cache.json` keeps of each take, raised whenever a
/// take reads differently, so a cache an earlier build wrote is read
/// afresh. Apart from [`FORMAT`]: a new cache never stops an older build
/// opening the library, which just makes its own cache again. 2: `at_end`
/// gained `rate_corrected_s_per_day`. 3: a recording's USB lines correct
/// that rate over its clock log. 4: a take gained `wind_h` (#1665). 5: a
/// take kept as its parts alone, its save never finished, reads to its
/// last part (2c of #1514). 6: a take whose clock a scan left for later
/// is listed as such (#2413). 7: a take gained its
/// note, `notes` (#2222). 8: a take gained its Test Plan run, `plan_run`
/// (#3062). 9: a take gained its stand's notes, `stand_notes` (#3053).
/// 10: a take a stand turned lists every position it measured, and gained
/// `by_position` (#3593). 11: a turned run is placed in its sound, and a
/// stop that was lost sound isn't confirmed (#3735). 12: `stand_notes`
/// are facts, `session.json`'s too (#3191). 13: a take gained
/// `complication_test` (#3652). 14: a take's last part is as long as its
/// own sound (#4227). 15: USB lines past 100 ppm correct a take
/// whose clock log agrees with them (#3920). 16: an unlock is read past a
/// faint sound before it (#4527). 17: a Power Reserve run gained
/// `silent_s` (#4513). 18: a take gained its `temperature` (#739).
const CACHE_FORMAT: u32 = 18;
pub const LOCK_FILE: &str = ".library.lock";
/// The folder of takes not yet filed under a watch.
pub const UNSORTED: &str = "Unsorted";
/// The file a Positions Test keeps its results in, beside its take's
/// sound: a take with it is a Positions Test's ([`is_positions_test`]).
pub const POSITIONS_TEST_FILE: &str = "positions-test.json";
/// The file that marks a take as a Dynamic Poise Test's, beside its
/// sound ([`is_poise_test`]). It names the test and holds no figures: the
/// stops are the take's own positions (#2002).
pub const POISE_TEST_FILE: &str = "poise-test.json";
/// The library's folder name in the user's home folder, by default.
pub const DEFAULT_NAME: &str = "Timegrapher Data";

/// `~/Timegrapher Data` on every system, or `None` with no home folder.
pub fn default_location() -> Option<PathBuf> {
    let home = if cfg!(target_os = "windows") {
        std::env::var_os("USERPROFILE")
    } else {
        std::env::var_os("HOME")
    };
    home.filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join(DEFAULT_NAME))
}

/// Why the library at `root` can't be used, where that folder holds none:
/// most likely its drive is gone (#4261).
pub fn not_there(root: &Path) -> String {
    format!(
        "there is no Watches folder at {}. Is its drive connected?",
        root.display()
    )
}

/// `path` as the library at `root` names it, when it is in it by another
/// name (through a link, with `..`, or from the folder worked in), so a
/// take is known for the one it is.
pub fn named_in(root: &Path, path: &Path) -> PathBuf {
    let plain = |p: &Path| !(p.components()).any(|c| c == std::path::Component::ParentDir);
    if path.starts_with(root) && plain(path) {
        return path.to_path_buf();
    }
    let real = |p: &Path| fs::canonicalize(p).ok();
    let inside = real(path).zip(real(root)).and_then(|(p, real_root)| {
        let inside = p.strip_prefix(&real_root).ok()?;
        Some(root.join(inside))
    });
    inside.unwrap_or_else(|| path.to_path_buf())
}

/// Have a report made without the app know the names of the watches in the
/// library at `root`, to take them out ([`crate::redact::know_watch`],
/// which [`Watch::read`] tells): only their own files are read.
pub fn know_watches(root: &Path) {
    for dir in folders(root, true) {
        let _ = Watch::read(&dir);
    }
}

/// `library.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LibraryFile {
    format: u32,
    /// The fields every watch has and those removed ([`fields`]): lists of
    /// names. None in a library an earlier version made, which reads only
    /// the format and leaves these alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fields: Option<toml::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    removed_fields: Option<toml::Value>,
}

/// What a field the user added holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Text,
    Date,
    Number,
    Money,
}

/// A field the user added: a label and its value, kept as typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub label: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub value: String,
}

/// A watch's details, `watch.toml`. Only the name is required; a standard
/// field left out (`None`) is one the user removed or never filled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    /// Random, made when the watch is added; never shown in the app, and
    /// given in `watches list` and `show` JSON so a program can find the
    /// watch again after a rename.
    pub id: String,
    /// Shown everywhere, unique in the library.
    pub name: String,
    /// The calibre table's row: its name and, with `bph`, which of the
    /// rows of that name (a calibre can come at more than one beat rate).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lift: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bph: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Hidden from the list (gone back to its owner, or sold), not deleted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// The fields the user added, in their order.
    #[serde(default, rename = "field", skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    /// When it was last fully wound, UTC (`2026-10-08T21:04:05.123Z`), as
    /// the app's Listen card or a test's Start gave it: each take of it
    /// is saved with its hours since then (#1665). None where not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_wind: Option<String>,
    /// Its balance, as the Dynamic Poise pane draws it (#2672), kept as
    /// the table `[balance]` was: read it through [`Watch::balance`] and
    /// set it with [`Watch::set_balance`]. One this build can't read
    /// (a kind added later, a hand edit) hides nothing else and is
    /// written back as it was (Felix 121 on #2690). None where not given.
    #[serde(default, rename = "balance", skip_serializing_if = "Option::is_none")]
    pub balance_kept: Option<toml::Table>,
}

/// The lift angle and beat rate a watch's calibre gives, each where the
/// calibre table has it. A figure given is the calibre's: the watch takes
/// it, and it can't be set by hand while that calibre is picked.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FromCalibre {
    pub lift: Option<f64>,
    pub bph: Option<u32>,
}

impl FromCalibre {
    /// What `c` gives.
    pub fn of(c: &crate::take::Calibre) -> Self {
        FromCalibre {
            lift: c.lift_angle_deg,
            bph: c.bph,
        }
    }
}

impl Watch {
    /// Pick the calibre `name` (empty: none), which gives `given`, in
    /// place of the one that gave `was`: the watch takes each figure the
    /// calibre gives and keeps its own for one it doesn't. A figure the
    /// last calibre gave was the calibre's, not the watch's, and goes with
    /// it; one set by hand since differs from it and stays (#1877).
    pub fn pick_calibre(&mut self, name: &str, given: FromCalibre, was: FromCalibre) {
        if self.lift.is_some() && self.lift == was.lift {
            self.lift = None;
        }
        if self.bph.is_some() && self.bph == was.bph {
            self.bph = None;
        }
        let name = name.trim();
        self.calibre = (!name.is_empty()).then(|| name.to_string());
        self.hold_calibre(given);
    }

    /// Keep the figures the watch's calibre gives (`given`) over any set
    /// by hand.
    pub fn hold_calibre(&mut self, given: FromCalibre) {
        self.lift = given.lift.or(self.lift);
        self.bph = given.bph.or(self.bph);
    }

    /// Follow the user's calibre `was`, renamed `now` or, with none,
    /// deleted, where it is the watch's: renamed, it stays its calibre;
    /// deleted, the watch has none, and keeps as its own the lift angle and
    /// beat rate it last gave (#3556). Whether it was the watch's.
    pub fn follow_calibre(
        &mut self,
        was: &crate::calibre_store::CustomCalibre,
        now: Option<&str>,
    ) -> bool {
        if !(self.calibre.as_deref()).is_some_and(|c| was.is_called(c)) {
            return false;
        }
        if now.is_none() {
            let gave = crate::calibre_store::Entry::Custom(was);
            self.hold_calibre(FromCalibre {
                lift: gave.lift_angle_deg(),
                bph: gave.bph(),
            });
        }
        self.calibre = now.map(str::to_string);
        true
    }

    /// The beat rate the watch is read at, when inside
    /// [`crate::input_domain::BPH_RANGE`]: one outside it (a watch file
    /// edited by hand, or kept from before the range) is set aside, so the
    /// watch reads on Auto (Norm on #2224).
    pub fn beat_rate(&self) -> Option<u32> {
        self.bph.filter(|b| crate::set_rate::in_range(*b))
    }

    /// The beat rate [`Watch::beat_rate`] set aside, if any.
    pub fn bph_set_aside(&self) -> Option<u32> {
        self.bph.filter(|b| !crate::set_rate::in_range(*b))
    }

    /// The lift angle a take of the watch starts with, and is read with
    /// once moved into it ([`file_take_under`]): its calibre's, from the
    /// table and the user's calibres (`user`), where it gives one, else the
    /// watch's own, where inside [`crate::input_domain::LIFT_RANGE_DEG`].
    pub fn take_lift(&self, user: &crate::calibre_store::UserCalibres) -> Option<f64> {
        let cat = crate::calibre_store::Catalog::new(user);
        cat.find(self.calibre.as_deref().unwrap_or_default())
            .and_then(|e| e.lift_angle_deg())
            .or(self
                .lift
                .filter(|l| crate::input_domain::LIFT_RANGE_DEG.contains(l)))
    }

    /// The beat rate a take of the watch starts with, as
    /// [`Watch::take_lift`]: its calibre's where inside the range
    /// ([`crate::set_rate::in_range`]), else [`Watch::beat_rate`].
    pub fn take_bph(&self, user: &crate::calibre_store::UserCalibres) -> Option<u32> {
        let cat = crate::calibre_store::Catalog::new(user);
        cat.find(self.calibre.as_deref().unwrap_or_default())
            .and_then(|e| e.bph())
            .filter(|b| crate::set_rate::in_range(*b))
            .or(self.beat_rate())
    }

    /// Set the lift angle by hand: refused when the calibre gives one
    /// (`given`), or out of range.
    pub fn set_lift(&mut self, lift: f64, given: FromCalibre) -> Result<(), String> {
        if let Some(l) = given.lift {
            return Err(format!(
                "the calibre gives the lift angle ({l}°): set no calibre to set it by hand"
            ));
        }
        self.lift = Some(crate::input_domain::lift_deg(lift)?);
        Ok(())
    }

    /// Set the beat rate by hand (`None`: found from the sound): refused
    /// when the calibre gives one (`given`).
    pub fn set_bph(&mut self, bph: Option<u32>, given: FromCalibre) -> Result<(), String> {
        if let Some(b) = given.bph {
            return Err(format!(
                "the calibre gives the beat rate ({b} bph): set no calibre to set it by hand"
            ));
        }
        self.bph = match bph {
            Some(b) => Some(crate::input_domain::bph(u64::from(b))?),
            None => None,
        };
        Ok(())
    }

    /// Set the added field `label` (ignoring case) to `value`, or add it
    /// as text at the end when the watch has none of that label.
    pub fn set_field(&mut self, label: &str, value: &str) -> Result<(), String> {
        let label = label.trim();
        if label.is_empty() {
            return Err("a field needs a label".into());
        }
        match self.fields.iter_mut().find(|f| same_field(&f.label, label)) {
            Some(f) => f.value = value.to_string(),
            None => self.fields.push(Field {
                label: label.to_string(),
                kind: FieldKind::Text,
                value: value.to_string(),
            }),
        }
        Ok(())
    }

    /// Remove the added field `label` (ignoring case): an error when the
    /// watch has none.
    pub fn remove_field(&mut self, label: &str) -> Result<(), String> {
        let before = self.fields.len();
        self.fields.retain(|f| !same_field(&f.label, label));
        if self.fields.len() == before {
            return Err(format!(
                "\"{}\" has no field \"{}\"",
                self.name,
                label.trim()
            ));
        }
        Ok(())
    }

    /// Its balance as kept, where this build can read it and it can be
    /// drawn and used ([`crate::poise_balance::Balance::usable`]): any
    /// other reads as none, as a beat rate out of range is set aside
    /// ([`Watch::beat_rate`]).
    pub fn balance(&self) -> Option<crate::poise_balance::Balance> {
        let table = self.balance_kept.clone()?;
        toml::Value::Table(table)
            .try_into::<crate::poise_balance::Balance>()
            .ok()
            .filter(|b| b.usable())
    }

    /// Keep `balance` as its `[balance]`, in place of the one before.
    pub fn set_balance(&mut self, balance: &crate::poise_balance::Balance) -> Result<(), String> {
        match toml::Value::try_from(balance).map_err(|e| e.to_string())? {
            toml::Value::Table(t) => {
                self.balance_kept = Some(t);
                Ok(())
            }
            _ => Err("a balance is a table".into()),
        }
    }

    /// A new watch of this name, with a fresh id.
    pub fn new(name: &str) -> Watch {
        Watch {
            id: new_id(),
            name: name.trim().to_string(),
            calibre: None,
            lift: None,
            bph: None,
            notes: None,
            archived: false,
            fields: Vec::new(),
            full_wind: None,
            balance_kept: None,
        }
    }

    pub fn read(dir: &Path) -> Result<Watch, String> {
        let p = dir.join(WATCH_FILE);
        let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let w: Watch = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        if w.name.trim().is_empty() {
            return Err(format!("{}: the watch has no name", p.display()));
        }
        crate::redact::know_watch(&w.name);
        Ok(w)
    }

    fn write(&self, dir: &Path) -> Result<(), String> {
        crate::redact::know_watch(&self.name);
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&dir.join(WATCH_FILE), text.as_bytes())
    }
}

/// Whether two names are one watch's: case and spaces at either end aside.
fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// 16 hex digits of the hash of `bytes`.
fn hex_id(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 16 hex digits from the time, the process and a counter, hashed.
pub(crate) fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut of = now.as_nanos().to_le_bytes().to_vec();
    of.extend(std::process::id().to_le_bytes());
    of.extend(COUNT.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    hex_id(&of)
}

/// Write `bytes` to a file beside `p`, then move it over `p`, so a reader
/// never sees half of it. Each write has a file of its own, created new
/// ([`new_id`]), so two writes at once can't write into each other's,
/// and one that fails removes only its own (#872).
pub fn write_atomic(p: &Path, bytes: &[u8]) -> Result<(), String> {
    write_atomic_with(p, bytes, &ON_DISK)
}

/// [`write_atomic`]'s steps after the new file is made: its bytes, onto
/// the disk, and into place; a test makes any one fail (#1639).
pub(crate) struct AtomicSteps {
    pub write: fn(&mut fs::File, &[u8]) -> std::io::Result<()>,
    pub sync: fn(&fs::File) -> std::io::Result<()>,
    pub rename: fn(&Path, &Path) -> std::io::Result<()>,
}

const ON_DISK: AtomicSteps = AtomicSteps {
    write: write_all,
    sync: fs::File::sync_all,
    rename: crate::recorder::rename_settled,
};

fn write_all(f: &mut fs::File, bytes: &[u8]) -> std::io::Result<()> {
    std::io::Write::write_all(f, bytes)
}

/// [`write_atomic`] with `steps`: whichever fails, `p` is as it was and
/// the new file is gone.
pub(crate) fn write_atomic_with(p: &Path, bytes: &[u8], steps: &AtomicSteps) -> Result<(), String> {
    let name = p
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let tmp = p.with_file_name(format!(".{name}.{}.tmp", new_id()));
    let failed = |e: std::io::Error| format!("{}: {e}", p.display());
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(failed)?;
    let written = (steps.write)(&mut f, bytes).and_then(|_| (steps.sync)(&f));
    drop(f);
    written.and_then(|_| (steps.rename)(&tmp, p)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        failed(e)
    })
}

/// The hidden folder [`Library::replace_take`] moves `take` to while it
/// puts the kept take in its place.
fn aside_of(take: &Path) -> PathBuf {
    take.with_file_name(format!(".{}.with-sound", file_name(take)))
}

/// [`Library::replace_take`]'s moves and deletes; a test makes any one
/// fail (#1890).
pub(crate) struct SwapSteps {
    pub rename: fn(&Path, &Path) -> std::io::Result<()>,
    pub remove_all: fn(&Path) -> std::io::Result<()>,
}

const SWAP_ON_DISK: SwapSteps = SwapSteps {
    rename: crate::recorder::rename_settled,
    remove_all: |p| fs::remove_dir_all(p),
};

/// A folder name for `name` that every system accepts: the characters
/// Windows forbids and control characters become `-`, leading dots and
/// trailing dots and spaces go (a leading dot hides a folder, and the
/// library lists no hidden take, #2403), a name Windows keeps for devices
/// (`CON`, `LPT1`, also with an extension) gets `_` before its first dot,
/// and it is cut to 100 characters first. The name as typed stays in the
/// files.
pub fn folder_name(name: &str) -> String {
    let s = clean_name(name);
    if s.is_empty() {
        "Watch".into()
    } else {
        s
    }
}

/// [`folder_name`] for a take's folder: the same rules, "Take" where
/// nothing is left. A take added from outside the library gets a visible
/// name this way, never one the clearing of stale adds could take for its
/// own (#2402).
pub(crate) fn take_folder_name(name: &str) -> String {
    let s = clean_name(name);
    if s.is_empty() {
        "Take".into()
    } else {
        s
    }
}

/// [`folder_name`]'s rules, empty where nothing is left.
fn clean_name(name: &str) -> String {
    let mut s: String = name
        .trim()
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .take(100)
        .collect();
    while s.ends_with(['.', ' ']) {
        s.pop();
    }
    // Windows keeps these names for devices whatever follows a dot
    // ("lpt1.txt" too), so the `_` goes before the first dot.
    let stem_len = s.find('.').unwrap_or(s.len());
    let stem = s[..stem_len].trim_end().to_uppercase();
    let numbered = |p: &str| {
        stem.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    };
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT");
    if reserved {
        s.insert(stem_len, '_');
    }
    s
}

/// `parent/base`, then `base{sep}2`, `base{sep}3`… : the names a new
/// folder named `base` is given in turn. [`unused_dir`] and
/// [`make_unused_dir`] (sep " ") and the recorder's own folders (sep "_")
/// all take theirs from here.
fn folder_names<'a>(
    parent: &'a Path,
    base: &'a str,
    sep: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    (1..).map(move |n| match n {
        1 => parent.join(base),
        n => parent.join(format!("{base}{sep}{n}")),
    })
}

/// `parent/base`, or `parent/base 2`, `base 3`… for the first that isn't
/// there.
pub fn unused_dir(parent: &Path, base: &str) -> PathBuf {
    folder_names(parent, base, " ")
        .find(|p| !p.exists())
        .expect("a free name")
}

/// A new folder `parent/base`, or `base 2`, `base 3`… where that is
/// taken, made in one step: each name is tried by making the folder, so
/// two takes started in the same minute (two benches, or the app and
/// `timegrapher record`) never get one folder, as a name picked by
/// [`unused_dir`] and made later could (#1862). `parent` is made first
/// where it is missing. Returns the folder made, empty.
pub fn make_unused_dir(parent: &Path, base: &str) -> std::io::Result<PathBuf> {
    make_free_dir(parent, base, " ")
}

/// Make the folder `dir`, unless it is there, inside one that is: never
/// the folders above it, but [`UNSORTED`] in a library. A Watches folder
/// moved or deleted while the app runs isn't made again as one that can't
/// be read (#3989).
pub(crate) fn make_dir_in_place(dir: &Path) -> std::io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    let up = dir.parent().unwrap_or(dir);
    let library = up.parent().filter(|_| up.ends_with(UNSORTED));
    if library.is_some_and(|l| l.join(LIBRARY_FILE).is_file()) {
        return fs::create_dir_all(dir);
    }
    fs::create_dir(dir).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => std::io::Error::new(
            e.kind(),
            format!("the folder {} isn't there any more", up.display()),
        ),
        _ => e,
    })
}

/// [`make_unused_dir`] with `sep` before the number (the recorder's own
/// folders take `name_2`).
pub(crate) fn make_free_dir(parent: &Path, base: &str, sep: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(parent)?;
    for dir in folder_names(parent, base, sep) {
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!("a free name")
}

/// `dir/name`, or with ` 2`, ` 3`… before its extension (`dial 2.jpg`)
/// for the first that isn't there.
fn unused_file(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| dir.join(format!("{stem} {n}{ext}")))
        .find(|p| fs::symlink_metadata(p).is_err())
        .expect("a free name")
}

/// A take folder's name: the date and time it started, as
/// `2026-10-20 14.32`, plus the position in words when it used only one
/// (`2026-10-20 14.32 Dial Up`).
pub fn take_name(started: &str, positions: &[Position]) -> String {
    let mut one = positions.to_vec();
    one.dedup();
    match one.as_slice() {
        [p] => format!("{started} {}", p.name()),
        _ => started.to_string(),
    }
}

/// A Power Reserve Test's take folder's name: the date and time it
/// started and "Power Reserve" (`2026-10-20 14.32 Power Reserve`).
pub fn power_reserve_take_name(started: &str) -> String {
    format!("{started} Power Reserve")
}

/// Where a Power Reserve Test's take is kept among a watch's `takes`: one
/// folder named by [`power_reserve_take_name`], holding the recording with
/// its own session file (`file = "."`) and the run's
/// `power-reserve.json` beside it, so the app opens the take on its run.
/// The app and `timegrapher record --power-reserve` both file a test here
/// (#1732); a test the app keeps with its sound has its folder of that
/// name made as it is named ([`crate::recorder::Recorder::claim_first_copy`]).
pub fn power_reserve_take_dir(takes: &Path, started: &str) -> PathBuf {
    unused_dir(takes, &power_reserve_take_name(started))
}

/// The readings `session.json` keeps from the end of a take, as the app
/// saw them then.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AtEnd {
    /// As the Rate card showed it: corrected for the sound card's clock
    /// where the app knew its error by then, so never to be corrected again
    /// (#4458). Which clock it is on isn't kept; [`reading`] says its own.
    pub rate_s_per_day: Option<f64>,
    pub amplitude_deg: Option<f64>,
    /// Signed: from the unlock, else the drop
    /// ([`crate::session::beat_error_signed`]).
    pub beat_error_ms: Option<f64>,
}

/// One take, as the scan found it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Take {
    /// The folder's name; the app never relies on it.
    pub name: String,
    /// Every file in the folder, bytes.
    pub bytes: u64,
    /// False for a take kept as its analysis alone.
    pub audio: bool,
    /// Files `session.toml` lists (or the `analysis/` folder an
    /// analysis-only take needs) aren't there.
    pub incomplete: bool,
    /// From `session.json`: none for a take copied in without one.
    pub started_utc: Option<String>,
    /// For a take with no `started_utc`, when its folder's name says it
    /// started ([`named_start`], #1272): `2026-10-22T09:10`, in its
    /// recording computer's time, no zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_start: Option<String>,
    /// From `session.json`, else the length of the sound its files'
    /// headers give ([`sound_length`], #1272).
    pub duration_s: Option<f64>,
    /// The positions `session.toml` names, in order, each once; for a take
    /// read a position at a time (`by_position`), those its run measured.
    pub positions: Vec<String>,
    /// Whether a stand turned the watch through positions during the take,
    /// so that it has no one reading: `session` gives each position's
    /// ([`crate::take::cycled_run`], #3593), or, with no `power_reserve`,
    /// the take says why its run can't be read
    /// ([`crate::power_reserve::read_in`]).
    #[serde(default)]
    pub by_position: bool,
    pub at_end: Option<AtEnd>,
    /// For a Power Reserve Test's take, its run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_reserve: Option<crate::power_reserve::Summary>,
    /// Hours from full wind to its start, as its session file gives them
    /// ([`crate::full_wind::take_wind_h`]): none where not given (#1665).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_h: Option<f64>,
    /// The temperature it was made at ([`crate::temperature`]): none where
    /// not given (#739).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<crate::temperature::Temperature>,
    /// The person's own note on the take, as its session file gives it
    /// ([`crate::take_note::take_notes`]): none where it has none (#2222).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The Test Plan run this take is a step of, as its session file
    /// names it (#3062): the Takes list groups a run's takes by it
    /// ([`crate::plan::takes::rows`]). None where no plan made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_run: Option<crate::plan::PlanLink>,
    /// The readings a motorised stand flagged, in order (#3053): the Takes
    /// list tags such a take and its hover words them. None for any other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stand_notes: Vec<StandNote>,
    /// The Complication Test its session file lists stretches of, whole or
    /// stopped early ([`crate::complication::saved`]). None for any other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub complication_test: Option<crate::complication::Saved>,
}

impl Take {
    /// The guided test that made it, its folder `dir`: by the file that
    /// marks it ([`take_test`]), or by its session file.
    pub fn test(&self, dir: &Path) -> Option<TakeTest> {
        let complication = self.complication_test.map(|_| TakeTest::Complication);
        take_test(dir).or(complication)
    }

    /// Whether it is a Power Reserve Test's, its run read or not: it has no
    /// one reading of its own.
    pub fn is_power_reserve(&self) -> bool {
        self.power_reserve.is_some() || self.by_position
    }

    /// What the take measured and is, as the facts the app and
    /// `timegrapher watches` list for it: its kind when it is a guided
    /// test's (`test`, from [`Take::test`]), a Power
    /// Reserve run, its positions, its length, the readings it ended on
    /// (beat error as its size; none for a test, whose last window doesn't
    /// stand for the test: its figures are in its table, or hour by hour)
    /// and its marks. Each surface joins them as it lays them out.
    pub fn facts(&self, test: Option<TakeTest>) -> Vec<String> {
        let figures = self
            .at_end
            .as_ref()
            .map(|a| (a.rate_s_per_day, a.amplitude_deg, a.beat_error_ms));
        self.facts_with(test, figures, PositionNames::Crown)
    }

    /// [`Take::facts`] with the figures of the take's own reading
    /// ([`reading`]) in place of the ones the app showed when it saved
    /// it: none when it has no reading, nor for a test, as there.
    pub fn facts_read(&self, test: Option<TakeTest>, reading: Option<&Reading>) -> Vec<String> {
        self.facts_read_in(test, reading, PositionNames::Crown)
    }

    /// [`Take::facts_read`], its positions named in `names`.
    pub fn facts_read_in(
        &self,
        test: Option<TakeTest>,
        reading: Option<&Reading>,
        names: PositionNames,
    ) -> Vec<String> {
        let figures = reading.map(|r| (r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms));
        self.facts_with(test, figures, names)
    }

    /// The facts with `figures`: rate, amplitude and signed beat error.
    fn facts_with(
        &self,
        test: Option<TakeTest>,
        figures: Option<(Option<f64>, Option<f64>, Option<f64>)>,
        names: PositionNames,
    ) -> Vec<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(k) = test {
            parts.push(k.name().into());
        }
        parts.extend(self.reserve_facts());
        let positions: Vec<String> = self
            .positions
            .iter()
            .map(|p| match Position::parse(p) {
                // The stops as the Dynamic Poise pane names them: the hour
                // at the top (#2002).
                Some(x) if test == Some(TakeTest::Poise) => x.code().to_string(),
                Some(x) => x.words_in(names),
                None => p.clone(),
            })
            .collect();
        // More than the ten named ones are a whole-sphere test's (#3064).
        match positions.len() {
            0 => {}
            n if n > Position::TEN.len() => parts.push(format!("{n} positions")),
            _ => parts.push(positions.join(", ")),
        }
        if let Some(d) = self.duration_s.filter(|_| self.power_reserve.is_none()) {
            parts.push(crate::take_length::length_text(d));
        }
        let test = test.is_some() || self.is_power_reserve();
        if let Some((rate, amplitude, beat_error)) = figures.filter(|_| !test) {
            parts.extend(figure_words(rate, amplitude, beat_error));
        }
        if !self.audio {
            parts.push("Analysis Only".into());
        }
        if self.incomplete {
            parts.push("Incomplete".into());
        }
        parts
    }

    /// Its power reserve, then how the run ended where the watch didn't end
    /// it, or that its results can't be read; none for any other take.
    pub(crate) fn reserve_facts(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if let Some(r) = &self.power_reserve {
            parts.push(format!(
                "Power Reserve {}",
                // A take's file holds a test's run: "at least" when its
                // recording failed, as on every surface (#1380).
                crate::power_reserve::run_words(
                    crate::power_reserve::reserve_s(r.wind_s, r.run_s),
                    r.ending,
                    crate::power_reserve::Source::Test
                )
            ));
            // A run the watch didn't end says how it ended.
            if r.ending != crate::power_reserve::Ending::Stopped {
                parts.push(r.ending.text_after(r.silent_s));
            }
        } else if self.is_power_reserve() {
            parts.push("Power Reserve".into());
            parts.push("Its results can't be read".into());
        }
        parts
    }
}

/// A take's rate, amplitude and beat error as its listed figures with
/// their units, `+3.5 s/d`, `281°`, `0.40 ms`: [`figure_texts`]' each,
/// those it has, for a take's facts and the app's hover alike (#1979).
pub fn figure_words(
    rate: Option<f64>,
    amplitude: Option<f64>,
    beat_error: Option<f64>,
) -> Vec<String> {
    let [r, x, b] = figure_texts(rate, amplitude, beat_error);
    [(r, " s/d"), (x, "°"), (b, " ms")]
        .into_iter()
        .filter_map(|(v, unit)| v.map(|v| format!("{v}{unit}")))
        .collect()
}

/// A take's rate, amplitude and beat error as its listed figures, without
/// units: each at its base decimals ([`crate::figure_text::base_digits`],
/// the decimals a card shows with no ± to follow), the rate signed and
/// the beat error as its size. The one rule for the takes the app and
/// `timegrapher watches` list (#1267: a beat error of 0.04 ms is never
/// "0.0").
pub fn figure_texts(
    rate: Option<f64>,
    amplitude: Option<f64>,
    beat_error: Option<f64>,
) -> [Option<String>; 3] {
    use crate::figure_text::{base_digits, figure};
    [
        rate.map(|r| figure(r, None, base_digits::RATE, true)),
        amplitude.map(|x| figure(x, None, base_digits::AMPLITUDE, false)),
        beat_error.map(|b| figure(b.abs(), None, base_digits::BEAT_ERROR, false)),
    ]
}

/// Whether the take in the folder `take_dir` is a Positions Test's: it
/// keeps the test's results ([`POSITIONS_TEST_FILE`]) beside its sound.
pub fn is_positions_test(take_dir: &Path) -> bool {
    take_dir.join(POSITIONS_TEST_FILE).is_file()
}

/// The positions the Positions Test kept in `take_dir` was of
/// ([`crate::stop::table::kept_list`]); `None` for a take that isn't one.
/// A results file that can't be read is an error, as a Power Reserve
/// Test's is: which positions the test was of isn't known.
pub fn positions_test_list(take_dir: &Path) -> Result<Option<Vec<Position>>, String> {
    #[derive(serde::Deserialize)]
    struct Kept {
        #[serde(default)]
        positions: Vec<Row>,
        // Absent for the six or ten; a later build's stop reads as absent.
        #[serde(default)]
        stops: serde_json::Value,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        position: String,
    }
    if !is_positions_test(take_dir) {
        return Ok(None);
    }
    let path = take_dir.join(POSITIONS_TEST_FILE);
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = fs::read_to_string(&path).map_err(|e| failed(&e))?;
    let kept: Kept = serde_json::from_str(&text).map_err(|e| failed(&e))?;
    let stops: Vec<crate::stop::Stop> = serde_json::from_value(kept.stops).unwrap_or_default();
    let read = kept.positions.iter().map(|r| Position::parse(&r.position));
    let read: Vec<Position> = read.flatten().collect();
    Ok((!stops.is_empty() || !read.is_empty())
        .then(|| crate::stop::table::kept_list(&stops, &read)))
}

/// The guided test a take was made by ([`Take::test`]): its row and its facts name the test, never
/// one window of it as if it stood for the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeTest {
    Positions,
    /// The eight upright stops (#2002).
    Poise,
    /// A complication off, on, then off again, in one position.
    Complication,
}

impl TakeTest {
    pub fn name(self) -> &'static str {
        match self {
            TakeTest::Positions => "Positions Test",
            TakeTest::Poise => "Dynamic Poise Test",
            TakeTest::Complication => "Complication Test",
        }
    }
}

/// The guided test marked by a file in the take's folder `take_dir`, if any:
/// a Positions Test's ([`is_positions_test`]) or a Dynamic Poise Test's
/// ([`is_poise_test`]).
pub fn take_test(take_dir: &Path) -> Option<TakeTest> {
    if is_positions_test(take_dir) {
        Some(TakeTest::Positions)
    } else if is_poise_test(take_dir) {
        Some(TakeTest::Poise)
    } else {
        None
    }
}

/// Whether the take in the folder `take_dir` is a Dynamic Poise Test's: it
/// keeps [`POISE_TEST_FILE`] beside its sound. Any format of it marks one,
/// a newer version's too, as the file only names the test.
pub fn is_poise_test(take_dir: &Path) -> bool {
    take_dir.join(POISE_TEST_FILE).is_file()
}

/// A length of time as the app writes it: `1:30:00`, or `4:05` under an
/// hour.
pub fn length_text(t: f64) -> String {
    let s = t.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

// A figure's text (`signed_text`, `fixed_text`, `pm_text`) and its
// place (`figure_digits`, #1470) live in `figure_text`; these paths
// stay for every caller.
pub use crate::figure_text::{base_digits, figure_digits, fixed_text, pm_text, signed_text};

/// A size on disk as the app shows it: `7.7 GB`, `58.3 MB`, `912 kB`,
/// `40 bytes`.
pub fn size_text(n: u64) -> String {
    let n = n as f64;
    match n {
        n if n >= 1e9 => format!("{:.1} GB", n / 1e9),
        n if n >= 1e6 => format!("{:.1} MB", n / 1e6),
        n if n >= 1e3 => format!("{:.0} kB", n / 1e3),
        n => format!("{n:.0} bytes"),
    }
}

impl Take {
    /// When it started, for its order and the watch's last take (#4266):
    /// its `started_utc`, else its `named_start`, which has no zone, read
    /// in this computer's. None when neither says.
    pub fn start(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        self.start_in(&chrono::Local)
    }

    /// [`Take::start`] in the time zone `tz`.
    fn start_in<Tz: chrono::TimeZone>(&self, tz: &Tz) -> Option<chrono::DateTime<chrono::Utc>> {
        if let Some(s) = &self.started_utc {
            return Some(chrono::DateTime::parse_from_rfc3339(s).ok()?.to_utc());
        }
        let named =
            chrono::NaiveDateTime::parse_from_str(self.named_start.as_ref()?, "%Y-%m-%dT%H:%M")
                .ok()?;
        // A minute the clocks here skip going forward is read as the hour
        // after: it was a real one where the take was made.
        [0, 1].into_iter().find_map(|h| {
            let t = (named + chrono::Duration::hours(h)).and_local_timezone(tz.clone());
            Some(t.earliest()?.to_utc())
        })
    }
}

/// One watch and its takes, newest first.
#[derive(Debug, Clone)]
pub struct WatchEntry {
    pub dir: PathBuf,
    pub watch: Watch,
    pub takes: Vec<Take>,
    /// Images in `photos/`, by name; the first is the thumbnail.
    pub photos: Vec<PathBuf>,
    /// The Test Plan runs kept in `plan-runs/` that could be read
    /// (#3062); one that can't is left out, so its takes are listed on
    /// their own ([`crate::plan::takes::rows`]).
    pub plan_runs: Vec<crate::plan::Run>,
}

impl WatchEntry {
    pub fn bytes(&self) -> u64 {
        self.takes.iter().map(|t| t.bytes).sum()
    }

    pub fn take_dir(&self, take: &Take) -> PathBuf {
        self.dir.join(TAKES).join(&take.name)
    }

    /// When its newest take started ([`Take::start`]).
    pub fn last_start(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        self.takes.iter().filter_map(Take::start).max()
    }
}

/// A folder that looks like a watch or a take but couldn't be read, its
/// `watch.toml` or `session.toml` gone among them (#4432): listed, never
/// changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub dir: PathBuf,
    /// Its name, a take's after its watch's: "Pepsi, 2026-10-21 10.00 Dial
    /// Down".
    pub name: String,
    /// The file and what is wrong with it.
    pub why: String,
}

/// The library as the last scan found it.
#[derive(Debug, Clone)]
pub struct Library {
    pub root: PathBuf,
    /// By name.
    pub watches: Vec<WatchEntry>,
    /// The takes in `Unsorted/`, newest first, as a watch called Unsorted
    /// with an empty id (no watch has one) and no photos.
    pub unsorted: WatchEntry,
    pub unreadable: Vec<Unread>,
    /// Why this copy of the app can only read the library (another copy
    /// has it open, or its folder can't be written), else `None`.
    pub read_only: Option<String>,
    /// The fields every watch has, as this scan found them.
    fields: fields::Fields,
    /// The lock held while the library is open here, shared by clones.
    lock: Option<std::sync::Arc<fs::File>>,
    /// The last [`Library::take_over`] found the lock free.
    seen_free: bool,
    /// Opened with [`Library::open_to_add`] without the lock: takes may
    /// be added, nothing else changed.
    adding: bool,
    /// This scan's number among every [`Library::scan`] in this process
    /// ([`SCANS`]).
    scanned: u64,
}

/// How many times [`Library::scan`] has run in this process, in any
/// library: a library opened afresh is told from the one before it.
static SCANS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// When the takes' kept readings are to be looked at again
/// ([`Library::readings_revision`]): a new [`Library::scan`], or a change
/// to a settings file a reading reads beside its take. A surface that
/// keeps the readings asks each again ([`kept_reading`], which checks a
/// reading in full) when this changes, and drops a reading asked for at
/// an earlier one (#2410).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadingsRevision {
    scan: u64,
    settings: Vec<Option<(u64, u128)>>,
}

impl ReadingsRevision {
    /// This revision without its scan: only the settings files a reading
    /// reads outside its take. With [`take_stamp`] for the take's own
    /// files, a surface reads a take again when either changes, not at
    /// every scan (#2010).
    pub fn settings_only(&self) -> ReadingsRevision {
        ReadingsRevision {
            scan: 0,
            settings: self.settings.clone(),
        }
    }
}

/// A take's fingerprint for the cache: the bytes and newest change of
/// every file in it, and how many files and folders it holds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Stamp {
    bytes: u64,
    entries: u64,
    newest_ns: u128,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    format: u32,
    /// By the take's path in the library, `/`-separated.
    takes: BTreeMap<String, (Stamp, Take)>,
    /// By each watch's folder, the id in its file and the one it is known
    /// by, another for a copy ([`Library::part_copies`]).
    #[serde(default)]
    ids: BTreeMap<String, (String, String)>,
}

impl Library {
    /// Make a new library at `root`: the folder must be missing or empty.
    pub fn create(root: &Path) -> Result<Library, String> {
        if fs::read_dir(root).is_ok_and(|mut d| d.next().is_some()) {
            return Err(format!(
                "{} already holds files, and a new Watches folder needs an empty folder",
                root.display()
            ));
        }
        fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
        let file = LibraryFile {
            format: FORMAT,
            fields: None,
            removed_fields: None,
        };
        let text = toml::to_string(&file).map_err(|e| e.to_string())?;
        write_atomic(&root.join(LIBRARY_FILE), text.as_bytes())?;
        Library::open(root)
    }

    /// Whether `root` holds a library.
    pub fn is_library(root: &Path) -> bool {
        root.join(LIBRARY_FILE).is_file()
    }

    /// The library at `root`, scanned. Its `library.toml` must be one this
    /// version reads.
    pub fn open(root: &Path) -> Result<Library, String> {
        Library::open_as(root, true)
    }

    /// The library at `root`, scanned, to read only: it takes no lock and
    /// writes nothing, not even the cache, so a copy of the app that has
    /// it open is not disturbed. For the command line.
    pub fn read(root: &Path) -> Result<Library, String> {
        Library::open_as(root, false)
    }

    /// The library at `root`, to add takes to even while a copy of the app
    /// has it open: with the lock when it is free, so anything can be
    /// changed, else without it, and then only [`Library::add_take`]
    /// works. A take is put together beside its place and moved in whole,
    /// a new folder nothing else writes, so the app reads it at its next
    /// scan; a watch's details, which the app may be writing, are left
    /// alone. For the command line.
    pub fn open_to_add(root: &Path) -> Result<Library, String> {
        let mut lib = Library::open(root)?;
        lib.adding = lib.lock.is_none();
        Ok(lib)
    }

    fn open_as(root: &Path, locked: bool) -> Result<Library, String> {
        let p = root.join(LIBRARY_FILE);
        let text = fs::read_to_string(&p).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!(
                    "{} is not an Open Timegrapher Watches folder (it has no {LIBRARY_FILE})",
                    root.display()
                )
            } else {
                format!("{}: {e}", p.display())
            }
        })?;
        let f: LibraryFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        if f.format > FORMAT {
            return Err(format!(
                "{} was made by a newer version of Open Timegrapher (library format {}, this \
                 version reads {FORMAT})",
                root.display(),
                f.format
            ));
        }
        let (lock, read_only) = match locked.then(|| lock(root)) {
            Some(Ok(f)) => (Some(std::sync::Arc::new(f)), None),
            Some(Err(why)) => (None, Some(why)),
            None => (None, Some("It was opened to read only".into())),
        };
        let mut lib = Library {
            root: root.to_path_buf(),
            watches: Vec::new(),
            unsorted: unsorted_entry(root),
            unreadable: Vec::new(),
            read_only,
            fields: fields::Fields::default(),
            lock,
            seen_free: false,
            adding: false,
            scanned: 0,
        };
        lib.clear_stale_adds();
        lib.scan();
        Ok(lib)
    }

    /// Let go of the lock, so the library can be moved; it reads as
    /// read-only from then on.
    pub fn unlock(&mut self) {
        self.lock = None;
        self.read_only.get_or_insert_with(|| {
            "The Watches folder is being moved, so it can only be read".into()
        });
    }

    /// Whether this copy of the app can only read the library because
    /// another copy has it open.
    pub fn held_elsewhere(&self) -> bool {
        self.read_only.as_deref() == Some(HELD_ELSEWHERE)
    }

    /// Where another copy of the app has held the library since this one
    /// opened it: take its lock once that copy has ended, so this one can
    /// change it, and scan it again. Whether it did. Asked now and then,
    /// never waiting. The lock must be found free twice running: a copy
    /// that goes on lets go of it for a moment as it opens the library
    /// again or moves it.
    pub fn take_over(&mut self) -> bool {
        if !self.held_elsewhere() || !Library::is_library(&self.root) {
            return false;
        }
        let Ok(f) = lock_tried(&self.root, 0) else {
            self.seen_free = false;
            return false;
        };
        if !std::mem::replace(&mut self.seen_free, true) {
            return false;
        }
        self.lock = Some(std::sync::Arc::new(f));
        self.read_only = None;
        self.adding = false;
        self.scan();
        true
    }

    /// `Err` saying why, where this copy of the app can only read, or the
    /// library isn't there any more: nothing is written into the place of
    /// a drive gone since (#4261).
    fn writable(&self) -> Result<(), String> {
        if !Library::is_library(&self.root) {
            return Err(not_there(&self.root));
        }
        self.read_only.clone().map_or(Ok(()), Err)
    }

    /// The library at `root`, made there first when the folder is missing
    /// or empty: the app's first start at the default location.
    pub fn open_or_create(root: &Path) -> Result<Library, String> {
        if Library::is_library(root) {
            Library::open(root)
        } else {
            Library::create(root)
        }
    }

    /// Read the folders again.
    pub fn scan(&mut self) {
        self.scanned = SCANS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let cache_path = self.root.join(CACHE_FILE);
        let old: Cache = fs::read(&cache_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(|c: &Cache| c.format == CACHE_FORMAT)
            .unwrap_or_default();
        let mut cache = Cache {
            format: CACHE_FORMAT,
            ..Default::default()
        };
        self.watches.clear();
        self.unreadable.clear();
        // Hidden folders too: a watch an earlier version filed under a
        // name starting with a dot is listed all the same (#2403).
        for dir in folders(&self.root, true) {
            if !dir.join(WATCH_FILE).is_file() {
                let unsorted = file_name(&dir).eq_ignore_ascii_case(UNSORTED);
                let empty = subfolders(&dir.join(TAKES)).is_empty() && photos_in(&dir).is_empty();
                if !unsorted && !empty {
                    let (name, why) = (file_name(&dir), missing(&dir.join(WATCH_FILE)));
                    self.unreadable.push(Unread { dir, name, why });
                }
                continue;
            }
            let watch = match Watch::read(&dir) {
                Ok(w) => w,
                Err(why) => {
                    let name = file_name(&dir);
                    self.unreadable.push(Unread { dir, name, why });
                    continue;
                }
            };
            let takes = self.scan_takes(&dir, &old, &mut cache);
            let photos = photos_in(&dir);
            let plan_runs = crate::plan::store::load_runs(&dir);
            self.watches.push(WatchEntry {
                dir,
                watch,
                takes,
                photos,
                plan_runs,
            });
        }
        self.part_copies(&old, &mut cache);
        self.unsorted = unsorted_entry(&self.root);
        if self.unsorted_dir().is_ok() {
            let dir = self.unsorted.dir.clone();
            self.unsorted.takes = self.scan_takes(&dir, &old, &mut cache);
        }
        self.watches
            .sort_by_key(|w| (w.watch.name.to_lowercase(), w.watch.name.clone()));
        self.fields = fields::Fields::read(&self.root, self.watches.iter().map(|w| &w.watch));
        // A cache that can't be written is only slower next time.
        if let (None, Ok(b)) = (&self.read_only, serde_json::to_vec(&cache)) {
            let _ = write_atomic(&cache_path, &b);
        }
    }

    /// Give each watch an id of its own where folders share one, as a
    /// folder copied by hand does with the one it was copied from (#4260),
    /// so a change by id goes to the watch it was made on. A folder keeps
    /// the id it had at the last scan, also while its file can't be read
    /// and once the other is gone. Of folders not seen before, the one
    /// named as [`Library::add`] names it has the id in the file, else the
    /// one of the shortest name: a copy's adds to it. Another's is made
    /// from its folder's name, and only [`Library::update`] writes it into
    /// its file.
    fn part_copies(&mut self, old: &Cache, cache: &mut Cache) {
        use std::collections::BTreeSet;
        let in_files: BTreeSet<String> = self.watches.iter().map(|w| w.watch.id.clone()).collect();
        let listed: BTreeSet<String> = self.watches.iter().map(|w| file_name(&w.dir)).collect();
        cache.ids = (old.ids.iter())
            .filter(|(f, _)| !listed.contains(*f) && self.root.join(f).is_dir())
            .map(|(f, ids)| (f.clone(), ids.clone()))
            .collect();
        let mut taken: BTreeSet<String> = cache.ids.values().map(|(_, id)| id.clone()).collect();
        let had = |w: &WatchEntry| {
            let (file, id) = old.ids.get(&file_name(&w.dir))?;
            (*file == w.watch.id).then(|| id.clone())
        };
        let mut watches: Vec<&mut WatchEntry> = self.watches.iter_mut().collect();
        watches.sort_by_cached_key(|w| {
            let folder = file_name(&w.dir);
            let renamed = folder != folder_name(&w.watch.name);
            (had(w).is_none(), renamed, folder.len(), folder)
        });
        for w in watches {
            let (folder, in_file) = (file_name(&w.dir), w.watch.id.clone());
            let mut id = had(w).unwrap_or_else(|| in_file.clone());
            while taken.contains(&id) || (id != in_file && in_files.contains(&id)) {
                id = hex_id(format!("{id}/{folder}").as_bytes());
            }
            taken.insert(id.clone());
            w.watch.id.clone_from(&id);
            cache.ids.insert(folder, (in_file, id));
        }
    }

    /// The takes in the folder `dir/takes`, newest first, from the cache
    /// where unchanged; each goes into the new cache.
    fn scan_takes(&mut self, dir: &Path, old: &Cache, cache: &mut Cache) -> Vec<Take> {
        let folder = file_name(dir);
        let mut takes = Vec::new();
        for t in subfolders(&dir.join(TAKES)) {
            if !is_take_folder(&t) {
                // `timegrapher record` holds the session it records till
                // its session.toml is written: it may have written it and
                // let go since the look above, so that is looked for again.
                if holds_sound(&t) && !crate::recorder::in_use(&t) && !is_take_folder(&t) {
                    let name = format!("{folder}, {}", file_name(&t));
                    let why = missing(&t.join(take::MANIFEST));
                    self.unreadable.push(Unread { dir: t, name, why });
                }
                continue;
            }
            let key = format!("{folder}/{TAKES}/{}", file_name(&t));
            let stamp = stamp(&t);
            let take = match old.takes.get(&key) {
                Some((s, take)) if *s == stamp && take.name == file_name(&t) => take.clone(),
                _ => match read_take(&t, stamp.bytes) {
                    Ok(take) => take,
                    Err(why) => {
                        let name = format!("{folder}, {}", file_name(&t));
                        self.unreadable.push(Unread { dir: t, name, why });
                        continue;
                    }
                },
            };
            cache.takes.insert(key, (stamp, take.clone()));
            takes.push(take);
        }
        // Newest first: by when each started, then by name.
        takes.sort_by_cached_key(|t| std::cmp::Reverse((t.start(), t.name.clone())));
        takes
    }

    /// What the takes' kept readings were last looked at against
    /// ([`ReadingsRevision`]): this scan, and the size and last change of
    /// each settings file a reading reads outside its take, the clock
    /// corrections ([`crate::clockstore::path`]) and the user's calibres
    /// ([`crate::calibre_store::default_path`]). Quick: it reads neither
    /// file, so a surface can ask it each time it draws. A change these
    /// miss, as one to a take's own files, comes with a scan.
    pub fn readings_revision(&self) -> ReadingsRevision {
        let settings = [
            crate::clockstore::path(),
            crate::calibre_store::default_path(),
        ]
        .into_iter()
        .map(|p| {
            let m = fs::metadata(p?).ok()?;
            Some((m.len(), modified_ns(&m)))
        })
        .collect();
        ReadingsRevision {
            scan: self.scanned,
            settings,
        }
    }

    /// Every take's bytes, Unsorted's too.
    pub fn bytes(&self) -> u64 {
        self.watches.iter().map(WatchEntry::bytes).sum::<u64>() + self.unsorted.bytes()
    }

    /// Where a take made with Quick Listen is kept: `Unsorted/takes`. `Err`
    /// saying why when the folder called Unsorted is a watch's (one made
    /// outside the app).
    pub fn unsorted_dir(&self) -> Result<PathBuf, String> {
        if self.unsorted.dir.join(WATCH_FILE).exists() {
            return Err(format!(
                "{} holds a watch, so takes made with Quick Listen have nowhere to go: rename \
                 that folder",
                self.unsorted.dir.display()
            ));
        }
        Ok(self.unsorted.dir.join(TAKES))
    }

    /// The watch named `name`, ignoring case and spaces at either end.
    pub fn find(&self, name: &str) -> Option<&WatchEntry> {
        self.watches.iter().find(|w| same_name(&w.watch.name, name))
    }

    /// [`Library::find`], or why there is none to give: a watch that can't
    /// be read is not said to be missing. Such a watch is known only by its
    /// folder, which keeps the first name it had, so a name that matches no
    /// folder may still be one of theirs. Nor is one of two watches of the
    /// name, a folder and its copy, picked for the caller (#4260).
    pub fn named(&self, name: &str) -> Result<&WatchEntry, String> {
        let found = self.find(name);
        let other = found.and_then(|w| {
            let mut rest = self.watches.iter().filter(|o| o.dir != w.dir);
            Some((w, rest.find(|o| same_name(&o.watch.name, name))?))
        });
        if let Some((a, b)) = other {
            return Err(format!(
                "there is more than one watch called \"{}\", in the folders \"{}\" and \"{}\": \
                 give one another name in the app first",
                name.trim(),
                file_name(&a.dir),
                file_name(&b.dir)
            ));
        }
        found.ok_or_else(|| {
            let unread: Vec<_> = (self.unreadable.iter())
                .filter(|u| u.dir.parent() == Some(&*self.root))
                .collect();
            let name = name.trim();
            let folder = folder_name(name).to_lowercase();
            if let Some(u) = unread.iter().find(|u| u.name.to_lowercase() == folder) {
                return format!("\"{name}\" is there but can't be read: {}", u.why);
            }
            let none = format!(
                "there is no watch called \"{name}\" in {}",
                self.root.display()
            );
            if unread.is_empty() {
                return none;
            }
            let folders: Vec<_> = unread.iter().map(|u| &*u.name).collect();
            format!(
                "{none}, unless it is one that can't be read: {}",
                folders.join(", ")
            )
        })
    }

    /// Add `watch`: its folder, named from its name, with its details,
    /// `takes/` and `photos/`. Returns the folder.
    pub fn add(&mut self, watch: &Watch) -> Result<PathBuf, String> {
        self.writable()?;
        let name = watch.name.trim();
        if name.is_empty() {
            return Err("A watch needs a name".into());
        }
        unsorted_name(name)?;
        if self.find(name).is_some() {
            return Err(format!("There is already a watch called \"{name}\""));
        }
        let dir = make_unused_dir(&self.root, &folder_name(name))
            .map_err(|e| format!("{}: {e}", self.root.display()))?;
        fs::create_dir_all(dir.join(TAKES))
            .and_then(|_| fs::create_dir_all(dir.join(PHOTOS)))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        watch.write(&dir)?;
        self.scan();
        Ok(dir)
    }

    /// Write a watch's changed details into its folder (found by its id).
    /// The folder keeps its name.
    pub fn update(&mut self, watch: &Watch) -> Result<(), String> {
        self.writable()?;
        let name = watch.name.trim();
        if name.is_empty() {
            return Err("A watch needs a name".into());
        }
        unsorted_name(name)?;
        let now = self
            .watches
            .iter()
            .find(|w| w.watch.id == watch.id)
            .ok_or_else(|| format!("\"{name}\" is no longer in your watches"))?;
        // A folder's copy has its name until it is given another, and its
        // other details can be changed meanwhile (#4260).
        if !same_name(&now.watch.name, name) && self.find(name).is_some() {
            return Err(format!("There is already a watch called \"{name}\""));
        }
        let dir = now.dir.clone();
        // The list is kept first, so a field whose last value is emptied
        // stays in it. A list that can't be kept is found again.
        let _ = self.keep_fields(self.fields.clone());
        watch.write(&dir)?;
        self.scan();
        Ok(())
    }

    /// Follow the user's calibre `was`, renamed `now` or, with none,
    /// deleted, in the file of every watch of it
    /// ([`Watch::follow_calibre`]). Each file is read again
    /// first, so nothing else in it changes. Its takes keep its escapement
    /// by [`Self::keep_escapements`], called with it. Gives each watch that
    /// couldn't be written, by name, and why; the others are still done.
    pub fn follow_calibre(
        &mut self,
        was: &crate::calibre_store::CustomCalibre,
        now: Option<&str>,
    ) -> Vec<(String, String)> {
        let of = |w: &Watch| w.calibre.as_deref().is_some_and(|c| was.is_called(c));
        let dirs: Vec<(String, PathBuf)> = (self.watches.iter())
            .filter(|e| of(&e.watch))
            .map(|e| (e.watch.name.clone(), e.dir.clone()))
            .collect();
        if let Err(e) = self.writable() {
            return dirs.into_iter().map(|(n, _)| (n, e.clone())).collect();
        }
        let mut failed = Vec::new();
        for (name, dir) in dirs {
            let done = Watch::read(&dir).and_then(|mut w| match w.follow_calibre(was, now) {
                true => w.write(&dir),
                false => Ok(()),
            });
            if let Err(e) = done {
                failed.push((name, e));
            }
        }
        self.scan();
        failed
    }

    /// The user's calibre `was` renamed or deleted: [`hold_escapement`] for
    /// every take listed, whatever watch it is in now, and for the folders
    /// in it: one `timegrapher record` filed has its sound in a folder of its own, with its own session file, which
    /// the app opens. Gives each watch, or [`UNSORTED`], with a take that
    /// needed it and couldn't be written, by name, and why for the first;
    /// the others are still done. None is looked at where `was` is a Swiss
    /// lever.
    pub fn keep_escapements(
        &self,
        was: &crate::calibre_store::CustomCalibre,
    ) -> Vec<(String, String)> {
        let gave = crate::calibre_store::Entry::Custom(was).escapement();
        let Some(gave) = gave.and_then(|x| x.read_for()) else {
            return Vec::new();
        };
        (self.watches.iter().chain([&self.unsorted]))
            .filter_map(|e| {
                let takes = e.takes.iter().map(|t| e.take_dir(t));
                let dirs = takes.flat_map(|t| subfolders(&t).into_iter().chain([t]));
                let failed: Vec<String> = dirs
                    .filter_map(|d| hold_escapement(&d, was, gave, self.writable()).err())
                    .collect();
                Some((e.watch.name.clone(), failed.into_iter().next()?))
            })
            .collect()
    }

    /// The watch whose `takes/` holds the take folder `take`. A path that
    /// isn't plain ([`plain`]) is no take: `<watch>/takes/..` has
    /// `takes/` for its parent but is the watch's own folder (Felix on
    /// #1487).
    pub fn watch_of(&self, take: &Path) -> Option<&WatchEntry> {
        if !plain(take) {
            return None;
        }
        let parent = take.parent()?;
        self.watches.iter().find(|w| w.dir.join(TAKES) == parent)
    }

    /// The watch the take folder `take` leaves when it is moved: the one it
    /// is in, or for one in Unsorted the one its session file names, as a
    /// take given a watch and not filed under it yet does (#4344). None
    /// where two watches have that name.
    pub fn watch_left(&self, take: &Path) -> Option<&WatchEntry> {
        let named = || {
            let name = self.is_unsorted(take).then(|| manifest_of(take).ok())??;
            let name = name.watch.filter(|n| !n.is_empty())?;
            let mut of = self.watches.iter().filter(|w| w.watch.name == name);
            of.next().filter(|_| of.next().is_none())
        };
        self.watch_of(take).or_else(named)
    }

    /// Whether `take` is a take folder in Unsorted.
    pub fn is_unsorted(&self, take: &Path) -> bool {
        plain(take)
            && self
                .unsorted_dir()
                .is_ok_and(|d| take.parent() == Some(d.as_path()))
    }

    /// The watch `path` is a take of, or a file in one (Unsorted, whose id
    /// is empty, for one there); none for a recording outside.
    pub fn owner_of(&self, path: &Path) -> Option<&WatchEntry> {
        path.ancestors().take(2).find_map(|p| {
            let unsorted = || self.is_unsorted(p).then_some(&self.unsorted);
            self.watch_of(p).or_else(unsorted)
        })
    }

    /// `take`'s watch (Unsorted for one there), where this copy of the app
    /// may change the library and nothing is recording into the take now
    /// ([`crate::recorder::in_use`]): every rename, move, delete and
    /// replace of a take asks this first (#2553).
    pub fn take_in_library(&self, take: &Path) -> Result<&WatchEntry, String> {
        self.writable()?;
        let entry = self
            .watch_of(take)
            .or_else(|| self.is_unsorted(take).then_some(&self.unsorted))
            .filter(|_| take.is_dir())
            .ok_or_else(|| format!("{} is not a take of these watches", take.display()))?;
        add::not_being_recorded(take)?;
        Ok(entry)
    }

    /// [`Library::take_in_library`] for a change that takes the folder from
    /// its name: the lock file a recording that never finished left beside
    /// it goes first, so none is left with no take next to it (#2580).
    fn take_to_change(&self, take: &Path) -> Result<(), String> {
        self.take_in_library(take)?;
        crate::recorder::remove_stale_lock(take);
        Ok(())
    }

    /// Move a take into another watch (by its id), keeping its name, or
    /// with a number added where that watch has a take of that name. A
    /// take in Unsorted is filed under a watch this way.
    pub fn move_take(&mut self, take: &Path, watch_id: &str) -> Result<PathBuf, String> {
        self.take_to_change(take)?;
        let to_watch = self
            .watches
            .iter()
            .find(|w| w.watch.id == watch_id)
            .ok_or("That watch is no longer in your watches")?;
        let takes = to_watch.dir.join(TAKES);
        self.move_into(take, takes)
    }

    /// Move a take back to Unsorted Takes (#3506). Returns the folder; its
    /// session file still names the watch until [`unname_take`].
    pub fn unfile_take(&mut self, take: &Path) -> Result<PathBuf, String> {
        self.take_to_change(take)?;
        let takes = self.unsorted_dir()?;
        self.move_into(take, takes)
    }

    fn move_into(&mut self, take: &Path, takes: PathBuf) -> Result<PathBuf, String> {
        if take.parent() == Some(takes.as_path()) {
            return Ok(take.to_path_buf());
        }
        stays_readable(take, "move it again")?;
        make_dir_in_place(&takes).map_err(|e| format!("{}: {e}", takes.display()))?;
        let to = unused_dir(&takes, &file_name(take));
        // One filed under the watch its file names already leaves none.
        let left = self
            .watch_left(take)
            .is_some_and(|w| w.dir.join(TAKES) != takes);
        crate::recorder::rename_settled(take, &to)
            .map_err(|e| format!("Moving {}: {e}", take.display()))?;
        if left {
            // The take is moved: a session file that can't be written is
            // said by what writes its new watch, or none, into it next.
            let _ = left_watch(&to);
        }
        self.scan();
        Ok(to)
    }

    /// Copy the image files `files` into the `photos/` of the watch of id
    /// `watch_id`, each keeping its name, with a number added where the
    /// watch has a photo of that name. All or none (#4269): when a copy
    /// fails, those already in are taken out again, and the error names
    /// any that couldn't be. Returns the copies.
    pub fn add_photos(
        &mut self,
        watch_id: &str,
        files: &[PathBuf],
    ) -> Result<Vec<PathBuf>, String> {
        self.writable()?;
        let dir = self
            .watches
            .iter()
            .find(|w| w.watch.id == watch_id)
            .map(|w| w.dir.join(PHOTOS))
            .ok_or("That watch is no longer in your watches")?;
        let added = copy_photos(&dir, files);
        self.scan();
        added
    }

    /// Delete one of a watch's photos.
    pub fn delete_photo(&mut self, photo: &Path) -> Result<(), String> {
        self.writable()?;
        if !self
            .watches
            .iter()
            .any(|w| w.photos.iter().any(|p| p == photo))
        {
            return Err(format!(
                "{} is not a photo of these watches",
                photo.display()
            ));
        }
        let gone = fs::remove_file(photo);
        self.scan();
        gone.map_err(|e| format!("Deleting {}: {e}", photo.display()))
    }

    /// Delete a take's folder and everything in it.
    pub fn delete_take(&mut self, take: &Path) -> Result<(), String> {
        self.take_to_change(take)?;
        let gone = fs::remove_dir_all(take);
        self.scan();
        gone.map_err(|e| format!("Deleting {}: {e}", take.display()))
    }

    /// Take back a watch just added (by its id) while it is still empty:
    /// no takes and no photos, as when what it was added for failed
    /// (#1275). A watch with anything in it is left as it is.
    pub fn remove_empty(&mut self, id: &str) -> Result<(), String> {
        self.writable()?;
        let w = self
            .watches
            .iter()
            .find(|w| w.watch.id == id)
            .ok_or("That watch is no longer in your watches")?;
        // Only a folder not there is empty: one unreadable may hold anything.
        // A lock file left by a recording whose take is gone is nothing (#2580).
        let empty = |d: PathBuf| match fs::read_dir(d) {
            Ok(mut e) => e.all(|f| f.is_ok_and(|f| crate::recorder::is_stale_lock(&f.path()))),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        if !empty(w.dir.join(TAKES)) || !empty(w.dir.join(PHOTOS)) {
            return Err(format!("\"{}\" has takes or photos in it", w.watch.name));
        }
        // A plan's runs belong to the watch too (Felix 41 on #3068).
        if !empty(w.dir.join(crate::plan::store::RUNS)) {
            return Err(format!("\"{}\" has test plan runs in it", w.watch.name));
        }
        let dir = w.dir.clone();
        let gone = fs::remove_dir_all(&dir);
        self.scan();
        gone.map_err(|e| format!("Removing {}: {e}", dir.display()))
    }

    /// Put `kept` (the take kept as its analysis alone, written beside it)
    /// in place of `take`: the take is moved aside, `kept` takes its name,
    /// and only then is the take with its sound deleted. `Ok(Some(why))`
    /// when the kept take is in place but some of the old one couldn't be
    /// deleted. On an error the take is as it was, and so is `kept`, unless
    /// the take couldn't be moved back either: then the error names the
    /// hidden folder its sound is in (#1890).
    /// A take that is no longer as `read` says it was is left alone (#4094).
    /// `steps` are the disk's, but a test's, which makes any one fail.
    fn replace_take(
        &mut self,
        take: &Path,
        kept: &Path,
        read: &str,
        steps: &SwapSteps,
    ) -> Result<Option<String>, String> {
        let aside = aside_of(take);
        self.writable()?;
        if !take.exists() && aside.is_dir() {
            // An earlier try left the sound here: it may be the only copy.
            return Err(format!(
                "The take's sound is in {}, left there by an earlier try. Move that folder \
                 back to {} first.",
                aside.display(),
                take.display()
            ));
        }
        self.take_to_change(take)?;
        if kept.parent() != take.parent() || !crate::analysis_take::is_analysis_only(kept) {
            return Err(format!("{} is not a kept take beside it", kept.display()));
        }
        if take_stamp(take) != read {
            return Err(format!(
                "{} changed, or another take was put there, while its sound was read",
                take.display()
            ));
        }
        // The take is in place, so anything aside is left from a swap that
        // put a kept take in and couldn't delete all of the old one.
        if aside.exists() {
            (steps.remove_all)(&aside).map_err(|e| {
                format!("Deleting {} left from an earlier try: {e}", aside.display())
            })?;
        }
        (steps.rename)(take, &aside)
            .map_err(|e| format!("Moving {} aside: {e}", take.display()))?;
        if let Err(e) = (steps.rename)(kept, take) {
            // Put back as it was.
            return Err(match (steps.rename)(&aside, take) {
                Ok(()) => format!("Putting the kept take in place: {e}"),
                Err(back) => format!(
                    "Putting the kept take in place failed: {e}. Moving the take back failed \
                     too: {back}. Its sound is safe in {}, and its kept analysis in {}. Move {} \
                     back to {}.",
                    aside.display(),
                    kept.display(),
                    aside.display(),
                    take.display()
                ),
            });
        }
        let gone = (steps.remove_all)(&aside);
        self.scan();
        Ok(gone.err().map(|e| {
            format!(
                "The take is kept as its analysis, but some of its sound in {} couldn't be \
                 deleted ({e})",
                aside.display()
            )
        }))
    }

    /// Keep Analysis Only's last step, one for the app and the CLI: the
    /// take `take` written as its analysis alone in `kept`
    /// ([`crate::analysis_take::write_kept`]) put in its place
    /// ([`Library::replace_take`]), where the take is still as `read` (its
    /// [`crate::analysis_take::KeepPlan::stamp`]). On an error `kept` is removed where it
    /// is the folder `write_kept` writes beside the take (never any other),
    /// and only once the take is back in place: while its sound is aside,
    /// `kept` stays (#1890).
    pub fn put_kept(
        &mut self,
        take: &Path,
        kept: &Path,
        read: &str,
    ) -> Result<Option<String>, String> {
        self.put_kept_with(take, kept, read, &SWAP_ON_DISK)
    }

    /// [`Library::put_kept`] with `steps` ([`Library::replace_take`]).
    pub(crate) fn put_kept_with(
        &mut self,
        take: &Path,
        kept: &Path,
        read: &str,
        steps: &SwapSteps,
    ) -> Result<Option<String>, String> {
        let placed = self.replace_take(take, kept, read, steps);
        let sound_aside = !take.is_dir() && aside_of(take).exists();
        if placed.is_err() && kept == crate::analysis_take::kept_beside(take) && !sound_aside {
            let _ = fs::remove_dir_all(kept);
        }
        placed
    }

    /// Add the take folder `from`, from outside the library, to a watch
    /// (by its id): copied, or moved when `keep_original` is false. It is
    /// copied beside its new place first and moved in whole, so a copy cut
    /// short is not a take; a move onto another disk copies, then deletes
    /// the original. `Ok((folder, Some(why)))` when it is in the watch but
    /// some of the original couldn't be deleted.
    pub fn add_take(
        &mut self,
        from: &Path,
        watch_id: &str,
        keep_original: bool,
    ) -> Result<(PathBuf, Option<String>), String> {
        let plan = self.plan_add(from, watch_id, keep_original)?;
        let never = std::sync::atomic::AtomicBool::new(false);
        let copied = add::copy_add(&plan, &mut |_| {}, &never);
        self.finish_add(&plan, copied)
    }

    /// [`not_already_in`] this library's folder: the guard both imports
    /// use, before anything is staged.
    fn not_already_in(&self, from: &Path) -> Result<(), String> {
        not_already_in(from, &self.root)
    }

    /// Add a recording from outside the library that has no session file
    /// (a lone WAV or FLAC file, or a folder of them) to a watch (by its
    /// id), as a new take named `name`: the file, or everything in the
    /// folder, is copied in with `written` (file name and text: the session
    /// files that make it a take) beside it. It is put together beside its
    /// new place and moved in whole, so a copy cut short is not a take.
    pub fn add_recording(
        &mut self,
        from: &Path,
        watch_id: &str,
        name: &str,
        written: &[(&str, String)],
    ) -> Result<PathBuf, String> {
        self.writable()?;
        // A recorder still writing here would leave half a take in the
        // watch (#2582): a lone sound file is checked by its folder, and
        // a link to one by the real file's folder.
        let real = from.is_symlink().then(|| resolved(from));
        if from.is_dir() {
            add::not_being_recorded(from)?;
        } else if let Some(folder) = real.as_deref().unwrap_or(from).parent() {
            add::not_being_recorded(folder)?;
        }
        self.not_already_in(from)?;
        let to_watch = self
            .watches
            .iter()
            .find(|w| w.watch.id == watch_id)
            .ok_or("That watch is no longer in your watches")?;
        let takes = to_watch.dir.join(TAKES);
        make_dir_in_place(&takes).map_err(|e| format!("{}: {e}", takes.display()))?;
        let name = take_folder_name(name);
        let to = unused_dir(&takes, &name);
        let staged = staging(&takes, &to);
        let put = (|| {
            let inner = begin_staging(&staged)?;
            if from.is_dir() {
                copy_tree(from, &inner, &[])?;
            } else {
                fs::create_dir_all(&inner).map_err(|e| format!("{}: {e}", inner.display()))?;
                let dst = inner.join(from.file_name().ok_or("The recording has no name")?);
                fs::copy(from, &dst).map_err(|e| format!("{}: {e}", from.display()))?;
            }
            for (file, text) in written {
                let dst = inner.join(file);
                fs::write(&dst, text).map_err(|e| format!("{}: {e}", dst.display()))?;
            }
            move_in(&staged, &takes, &name, to)
        })();
        let to = match put {
            Ok(to) => to,
            Err(e) => {
                let _ = fs::remove_dir_all(&staged);
                return Err(e);
            }
        };
        self.scan();
        Ok(to)
    }
}

/// The one import-path guard (#1656), for the app, the CLI and both
/// imports: `from` can't be added to the watches folder `root` when it
/// is already inside it, or holds it, where the copy would be made
/// inside what it copies and copy itself again and again (#1642). Links
/// are followed ([`resolved`]), so a path through a link into the
/// watches folder is inside it too. `root` need not exist yet (the
/// watches folder is made with the first watch).
pub fn not_already_in(from: &Path, root: &Path) -> Result<(), String> {
    let (from_at, root) = (resolved(from), resolved(root));
    if from_at.starts_with(&root) {
        return Err(format!("{} is already in your watches", from.display()));
    }
    if root.starts_with(&from_at) {
        return Err(format!(
            "{} holds your watches folder: add the take's own folder instead",
            from.display()
        ));
    }
    Ok(())
}

/// Whether `dir` is a take folder: it holds a session file
/// ([`take::MANIFEST`]) or a recorder's [`take::RECORD`]. The one test
/// for a watch's takes, Add to Watch and Keep in a Watch.
pub fn is_take_folder(dir: &Path) -> bool {
    dir.join(take::MANIFEST).is_file() || dir.join(take::RECORD).is_file()
}

/// Whether the folder `dir`, which is no take folder, holds a take's sound
/// all the same: its own, or a recording's in a folder of its own, as
/// `timegrapher record` makes a session.
fn holds_sound(dir: &Path) -> bool {
    crate::recording_order::recordings_in(dir, &[]).is_ok()
        || subfolders(dir).iter().any(|d| is_take_folder(d))
}

/// Why a folder whose file `p` isn't there can't be read (#4432).
fn missing(p: &Path) -> String {
    format!("{}: the file is missing", p.display())
}

/// Copy the image files `files` into the photos folder `dir`, made where it
/// isn't there, each keeping its name, with a number added where one of
/// that name is in. All or none, as [`Library::add_photos`] says.
pub(crate) fn copy_photos(dir: &Path, files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    if let Some(f) = files.iter().find(|f| !is_image(f)) {
        return Err(format!(
            "{} is not a photo the app can show (JPEG, PNG, HEIC or TIFF)",
            f.display()
        ));
    }
    make_dir_in_place(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut added = Vec::new();
    let mut failed = None;
    for f in files {
        let to = unused_file(dir, &file_name(f));
        let part = dir.join(format!(".{}.part", file_name(&to)));
        let copied = fs::copy(f, &part)
            // Opened to write: Windows refuses to flush a file opened
            // only to read.
            .and_then(|_| fs::OpenOptions::new().write(true).open(&part)?.sync_all())
            .and_then(|_| crate::recorder::rename_settled(&part, &to));
        match copied {
            Ok(()) => added.push(to),
            Err(e) => {
                let _ = fs::remove_file(&part);
                let mut why = format!("Copying {}: {e}", f.display());
                for p in &added {
                    if let Err(e) = fs::remove_file(p) {
                        why += &format!("; {} is still in: {e}", p.display());
                    }
                }
                failed = Some(why);
                break;
            }
        }
    }
    failed.map_or(Ok(added), Err)
}

/// The photos kept in the folder `dir`, a watch's or a take's, by name.
pub(crate) fn photos_in(dir: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(dir.join(PHOTOS)).into_iter().flatten();
    let mut photos: Vec<PathBuf> = files.flatten().map(|e| e.path()).collect();
    photos.retain(|p| is_image(p));
    photos.sort();
    photos
}

/// Whether `p` names a folder plainly: no `.` or `..` in it, and a name
/// at its end, so its parent is the folder it is in.
fn plain(p: &Path) -> bool {
    use std::path::Component;
    p.file_name().is_some()
        && p.components()
            .all(|c| !matches!(c, Component::CurDir | Component::ParentDir))
}

/// A folder in `takes` to put a take together in before it is moved in
/// whole as `to`: hidden, so no scan lists it, and of its own, so two
/// programs adding a take of one name at once (the app, and the command
/// line adding while the app is open) never clear each other's. The take
/// is put together in [`add::STAGED_TAKE`] inside it ([`begin_staging`]),
/// so the folder itself is never a take folder: the clearing of stale
/// adds deletes only such a folder (#2402).
fn staging(takes: &Path, to: &Path) -> PathBuf {
    takes.join(format!("{}{}-{}", add::ADDING, file_name(to), new_id()))
}

/// Make the staging folder `staged` ([`staging`]), as new, and give the
/// folder the take is put together in, inside it (not made yet).
fn begin_staging(staged: &Path) -> Result<PathBuf, String> {
    fs::create_dir(staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    Ok(staged.join(add::STAGED_TAKE))
}

/// Move the take put together in `staged` ([`begin_staging`]) into
/// `takes` as `to`, or, where another program took that name meanwhile,
/// as the next free name for `base` ([`unused_dir`]); the staging folder,
/// empty then, goes. Returns where it went.
fn move_in(staged: &Path, takes: &Path, base: &str, to: PathBuf) -> Result<PathBuf, String> {
    let inner = staged.join(add::STAGED_TAKE);
    let moved = match crate::recorder::rename_settled(&inner, &to) {
        Ok(()) => Ok(to),
        Err(_) if to.exists() => {
            let again = unused_dir(takes, base);
            crate::recorder::rename_settled(&inner, &again)
                .map(|()| again.clone())
                .map_err(|e| format!("{}: {e}", again.display()))
        }
        Err(e) => Err(format!("{}: {e}", to.display())),
    };
    if moved.is_ok() {
        // Only an empty folder: what is left is cleared when stale.
        let _ = fs::remove_dir(staged);
    }
    moved
}

/// The entry standing for `root/Unsorted`, with no takes yet.
fn unsorted_entry(root: &Path) -> WatchEntry {
    WatchEntry {
        dir: root.join(UNSORTED),
        watch: Watch {
            id: String::new(),
            name: UNSORTED.into(),
            calibre: None,
            lift: None,
            bph: None,
            notes: None,
            archived: false,
            fields: Vec::new(),
            full_wind: None,
            balance_kept: None,
        },
        takes: Vec::new(),
        photos: Vec::new(),
        plan_runs: Vec::new(),
    }
}

/// `Err` for a watch name whose folder would be Unsorted's (on a system
/// that ignores case, too).
fn unsorted_name(name: &str) -> Result<(), String> {
    if folder_name(name).eq_ignore_ascii_case(UNSORTED) {
        return Err(format!(
            "\"{UNSORTED}\" is kept for takes made with Quick Listen: please choose another name"
        ));
    }
    Ok(())
}

/// `p` with links followed: the nearest folder of it that exists,
/// resolved, with the rest of `p` after it. A `..` in the part that
/// doesn't exist is left as it is (no caller passes one). The command
/// line's `record` decides by it whether a folder is a library's take
/// (#1641).
pub fn resolved(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = p;
    loop {
        if let Ok(real) = fs::canonicalize(at) {
            return rest.iter().rev().fold(real, |acc, c| acc.join(c));
        }
        match (at.parent(), at.file_name()) {
            (Some(up), Some(name)) => {
                rest.push(name.to_owned());
                at = up;
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// How often the app asks [`Library::take_over`] while another copy has
/// its library.
pub const TAKE_OVER_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Why a library another copy of the app has open can only be read.
const HELD_ELSEWHERE: &str =
    "Another copy of Open Timegrapher has these watches open, so this one can only read them";

/// Take the library's lock: `Err` saying why it can only be read. Tried
/// for a second: a program this app or another just started holds a lock
/// let go of a moment before, until the program is under way.
fn lock(root: &Path) -> Result<fs::File, String> {
    lock_tried(root, 20)
}

/// [`lock`], tried again `tries` times, 50 ms apart.
fn lock_tried(root: &Path, mut tries: u32) -> Result<fs::File, String> {
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(LOCK_FILE))
        .map_err(|e| {
            format!(
                "{} can't be written ({e}), so it can only be read",
                root.display()
            )
        })?;
    loop {
        match f.try_lock() {
            Err(fs::TryLockError::WouldBlock) if tries > 0 => {
                tries -= 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            other => break lock_outcome(root, f, other),
        }
    }
}

fn lock_outcome(
    root: &Path,
    f: fs::File,
    tried: Result<(), fs::TryLockError>,
) -> Result<fs::File, String> {
    match tried {
        Ok(()) => Ok(f),
        Err(fs::TryLockError::WouldBlock) => Err(HELD_ELSEWHERE.into()),
        Err(fs::TryLockError::Error(e)) => Err(format!(
            "{} can't be locked ({e}), so it can only be read",
            root.display()
        )),
    }
}

/// Move the library at `from` to `to`, which must be missing or empty
/// and not inside `from`, links followed. Refused while another copy of
/// the app has it open (so the caller [`Library::unlock`]s its own
/// first). A rename is tried first; where it fails (another disk), the
/// library is copied, each file written to the disk with its
/// modification time, `library.toml` last, the copy's bytes and entries
/// checked against `from`, and only then `from` removed, its
/// `library.toml` first. A link or any other file that is neither a
/// plain file nor a folder stops the copy. `Ok(None)` when it is all at
/// `to` and `from` is gone. `Ok(Some(why))` when it is all at `to` but
/// some of `from` couldn't be removed; `why` says so. A copy that fails
/// or doesn't match is removed, its `library.toml` first, and `from` left
/// as it was. A copy cut short by the app ending leaves `from` whole and,
/// at `to`, files without a `library.toml`, which is not a library.
pub fn move_library(from: &Path, to: &Path) -> Result<Option<String>, String> {
    move_library_counted(from, to, &Copied::default())
}

/// [`move_library`], the bytes copied onto another disk counted in `copied`.
pub fn move_library_counted(
    from: &Path,
    to: &Path,
    copied: &Copied,
) -> Result<Option<String>, String> {
    if !Library::is_library(from) {
        return Err(format!(
            "{} is not an Open Timegrapher Watches folder",
            from.display()
        ));
    }
    let (real_from, real_to) = (resolved(from), resolved(to));
    if real_to.starts_with(&real_from) {
        return Err("A Watches folder can't be moved inside itself".into());
    }
    if fs::read_dir(to).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{} already holds files", to.display()));
    }
    // An empty folder left there is replaced.
    let _ = fs::remove_dir(to);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    // Checked, then let go of: Windows renames no folder with a file in
    // it held open.
    drop(lock(from).map_err(|e| format!("The Watches folder can't be moved: {e}"))?);
    if crate::recorder::rename_settled(from, to).is_ok() {
        return Ok(None);
    }
    let held = lock(from).map_err(|e| format!("The Watches folder can't be moved: {e}"))?;
    copy_across(from, to, Some(held), copied)
}

/// [`move_library`] onto another disk: copy, check, then remove `from`.
/// `held` is `from`'s lock, let go of before `from` is removed. The bytes
/// are counted in `count`.
fn copy_across(
    from: &Path,
    to: &Path,
    held: Option<fs::File>,
    count: &Copied,
) -> Result<Option<String>, String> {
    count.set_all(stamp(from).bytes);
    // library.toml last, so a copy cut short is not a library.
    let all = |c: &mut add::Copying| {
        add::copy_tree_with(from, to, &[LIBRARY_FILE, LOCK_FILE], c)?;
        add::copy_file_with(&from.join(LIBRARY_FILE), &to.join(LIBRARY_FILE), c)
    };
    let copied = add::Copying::told(&mut |n| count.reach(n), all).and_then(|_| {
        // The folder's new entry written to the disk too.
        if let Ok(d) = fs::File::open(to) {
            let _ = d.sync_all();
        }
        // The lock is not copied.
        let locks = |d: &Path| u64::from(d.join(LOCK_FILE).exists());
        let (a, b) = (stamp(from), stamp(to));
        if (a.bytes, a.entries - locks(from)) == (b.bytes, b.entries - locks(to)) {
            Ok(())
        } else {
            Err(format!(
                "The copy in {} doesn't match the Watches folder ({} of {} bytes)",
                to.display(),
                b.bytes,
                a.bytes
            ))
        }
    });
    match copied {
        Ok(()) => {
            drop(held);
            let gone =
                fs::remove_file(from.join(LIBRARY_FILE)).and_then(|_| fs::remove_dir_all(from));
            Ok(gone.err().map(|e| {
                format!(
                    "The Watches folder is now in {}, but some of {} couldn't be removed ({e}): \
                     what is left there is a copy and can be deleted",
                    to.display(),
                    from.display()
                )
            }))
        }
        Err(e) => {
            // library.toml first, so what can't be removed is not a library.
            let _ = fs::remove_file(to.join(LIBRARY_FILE));
            let _ = fs::remove_dir_all(to);
            Err(e)
        }
    }
}

/// Copy `from` into `to`, leaving out the top-level files in `skip`.
fn copy_tree(from: &Path, to: &Path, skip: &[&str]) -> Result<(), String> {
    add::Copying::told(&mut |_| {}, |c| add::copy_tree_with(from, to, skip, c))
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Folders in `dir` by name, leaving out hidden ones.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    folders(dir, false)
}

/// Folders in `dir` by name, hidden ones too when `hidden`.
fn folders(dir: &Path, hidden: bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| hidden || !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// A photo the app can show: JPEG, PNG, HEIC (as an iPhone takes them)
/// or TIFF.
pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "heic" | "heif" | "tif" | "tiff"
        )
    })
}

/// Bytes in the files under `dir`, all the way down (links not followed
/// nor counted): a take's size, before and after Keep Analysis Only.
pub fn folder_bytes(dir: &Path) -> u64 {
    fs::read_dir(dir).map_or(0, |d| {
        d.filter_map(|e| e.ok())
            .map(|e| match e.file_type() {
                Ok(t) if t.is_dir() => folder_bytes(&e.path()),
                Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
                _ => 0,
            })
            .sum()
    })
}

/// Every file under `dir`: their bytes, the newest change, and how many
/// files and folders there are.
fn stamp(dir: &Path) -> Stamp {
    stamp_of(dir, |_| true)
}

/// The fingerprint of the files in `dir`, looking into each folder in it
/// that `into` takes.
fn stamp_of(dir: &Path, into: impl Fn(&Path) -> bool) -> Stamp {
    let mut s = Stamp {
        bytes: 0,
        entries: 0,
        newest_ns: 0,
    };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() && !into(&e.path()) {
                continue;
            }
            s.entries += 1;
            if m.is_dir() {
                stack.push(e.path());
            } else {
                s.bytes += m.len();
                s.newest_ns = s.newest_ns.max(modified_ns(&m));
            }
        }
    }
    s
}

/// When the file `m` describes last changed, in nanoseconds since 1970
/// (0 when that can't be told).
fn modified_ns(m: &fs::Metadata) -> u128 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// How a take folder's name starts, as `strftime` writes it: the minute it
/// started in its recording computer's time, `2026-10-22 09.10`. The app
/// and `timegrapher record` name takes by it, and [`named_start`] reads it.
pub const TAKE_NAME_TIME: &str = "%Y-%m-%d %H.%M";

/// A date and time as every surface shows it, `strftime`'s way: ISO,
/// `2026-11-18 19:56` (Hugh on #1981). A take folder's name keeps
/// [`TAKE_NAME_TIME`].
pub const DATE_TIME_SHOWN: &str = "%Y-%m-%d %H:%M";

/// A date alone as every surface shows it, where only the day matters:
/// `2026-11-18`, the first part of [`DATE_TIME_SHOWN`].
pub const DATE_SHOWN: &str = "%Y-%m-%d";

/// The time `utc` (RFC 3339) names, in this computer's time zone, as
/// [`DATE_TIME_SHOWN`]; None for one that isn't RFC 3339.
pub fn date_time_text(utc: &str) -> Option<String> {
    local_shown(utc, DATE_TIME_SHOWN)
}

/// The day `utc` (RFC 3339) falls on, in this computer's time zone, as
/// [`DATE_SHOWN`].
pub fn date_text(utc: &str) -> Option<String> {
    local_shown(utc, DATE_SHOWN)
}

fn local_shown(utc: &str, shown: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(utc).ok()?;
    Some(t.with_timezone(&chrono::Local).format(shown).to_string())
}

/// When a take folder named by [`TAKE_NAME_TIME`] says it started, as
/// `2026-10-22T09:10` (its recording computer's time, no zone): None for a
/// name that doesn't start so, or names no real minute.
pub fn named_start(name: &str) -> Option<String> {
    let b = name.as_bytes().get(..16)?;
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let d = b.get(r)?;
        d.iter()
            .all(u8::is_ascii_digit)
            .then(|| d.iter().fold(0, |n, c| n * 10 + u32::from(c - b'0')))
    };
    let seps = [(4, b'-'), (7, b'-'), (10, b' '), (13, b'.')];
    if !seps.iter().all(|&(i, c)| b[i] == c) {
        return None;
    }
    let (y, mo, d, h, mi) = (
        num(0..4)?,
        num(5..7)?,
        num(8..10)?,
        num(11..13)?,
        num(14..16)?,
    );
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match mo {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (d >= 1 && d <= days && h < 24 && mi < 60)
        .then(|| format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}"))
}

/// How long a take's sound is, seconds, from its files' headers, for a
/// take copied in without the `session.json` that says (#1272): a corpus
/// take, or one from another computer. None when a header doesn't give
/// its length.
fn sound_length(dir: &Path, m: &Manifest) -> Option<f64> {
    // Each entry is a sound file, or a folder of them read in order; a
    // file two entries name (one recording split in stretches, #1197) is
    // one sound, counted once.
    let mut files: Vec<PathBuf> = Vec::new();
    for r in &m.recordings {
        let p = dir.join(&r.file);
        let found = if p.is_dir() {
            crate::recording_order::recordings_in(&p, &[]).ok()?
        } else {
            vec![p]
        };
        for f in found {
            if !files.contains(&f) {
                files.push(f);
            }
        }
    }
    crate::take_length::of_files(&files).filter(|s| *s > 0.0)
}

/// How long a take kept as its analysis ran, from the analysis's own
/// header (its sound, which gave the length, is gone), or from its parts
/// when its save never finished.
fn kept_length(dir: &Path) -> Option<f64> {
    match crate::checkpoint::only(dir) {
        true => crate::checkpoint::length_s(dir).ok(),
        false => crate::analysis_take::read_header(dir)
            .ok()
            .map(|h| h.duration_s),
    }
}

/// When a take began, as its `session.json` (`about`, read) says: its
/// `started_utc`. The one reading of it, for the library, the app and
/// Compare With alike (#2647).
pub fn started_utc_of(about: &serde_json::Value) -> Option<String> {
    about.get("started_utc")?.as_str().map(str::to_string)
}

/// When the take in folder `dir` began, from its `session.json`
/// ([`started_utc_of`]). None when the file is missing, can't be read or
/// doesn't say.
pub fn started_utc_in(dir: &Path) -> Option<String> {
    let bytes = fs::read(dir.join(take::RECORD)).ok()?;
    started_utc_of(&serde_json::from_slice(&bytes).ok()?)
}

/// The positions of the take whose session file is `m` and whose Power
/// Reserve results are `run`, each once, and whether it is read a position
/// at a time ([`Take::by_position`]). None is named where the results can't
/// be read: the session file names only the first of a turned run's.
fn positions_of(
    m: Option<&Manifest>,
    run: &Result<Option<crate::power_reserve::Results>, String>,
) -> (Vec<String>, bool) {
    let Ok(run) = run else {
        return (Vec::new(), true);
    };
    if let Some(over) = m
        .zip(run.as_ref())
        .and_then(|(m, r)| take::positions_measured(m, r))
    {
        return (over, true);
    }
    let mut positions: Vec<String> = Vec::new();
    // A position left at once, unread, is not one of the take's (#1980).
    let read = m
        .into_iter()
        .flat_map(|m| m.recordings.iter().filter(|r| !take::listed_unread(r, m)));
    for p in read.filter_map(|r| r.position.as_ref()) {
        if !positions.contains(p) {
            positions.push(p.clone());
        }
    }
    (positions, false)
}

/// What a take folder says about itself.
pub(crate) fn read_take(dir: &Path, bytes: u64) -> Result<Take, String> {
    let manifest: Option<Manifest> = match fs::read_to_string(dir.join(take::MANIFEST)) {
        Ok(text) => Some(
            toml::from_str(&text)
                .map_err(|e| format!("{}: {e}", dir.join(take::MANIFEST).display()))?,
        ),
        Err(_) => None,
    };
    let about: Option<serde_json::Value> = fs::read(dir.join(take::RECORD))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let audio = manifest.as_ref().and_then(|m| m.audio) != Some(false);
    let incomplete = match &manifest {
        Some(_) if !audio => !dir.join("analysis").is_dir() && !crate::checkpoint::only(dir),
        // An entry naming a folder (`file = "."`, as the app's own takes
        // do) is there when the folder holds sound files.
        Some(m) => m.recordings.iter().any(|r| {
            let p = dir.join(&r.file);
            if p.is_dir() {
                crate::recording_order::recordings_in(&p, &[]).is_err()
            } else {
                !p.is_file() && crate::audio::kept_path(&p).is_none()
            }
        }),
        None => false,
    };
    let run = crate::power_reserve::read_in(dir);
    let (positions, by_position) = positions_of(manifest.as_ref(), &run);
    let at = |v: &serde_json::Value, k: &str| v.get(k).and_then(serde_json::Value::as_f64);
    let at_end = about
        .as_ref()
        .and_then(|a| a.get("result"))
        .filter(|r| r.is_object())
        .map(|r| AtEnd {
            rate_s_per_day: at(r, "rate_s_per_day"),
            amplitude_deg: at(r, "amplitude_deg"),
            beat_error_ms: crate::session::beat_error_signed(
                at(r, "beat_error_unlock_ms"),
                at(r, "beat_error_ms"),
            ),
        });
    let started_utc = about.as_ref().and_then(started_utc_of);
    let mut stand_notes = about.as_ref().map(note::in_record).unwrap_or_default();
    if let Some(m) = &manifest {
        stand_notes.extend(note::in_entries(&m.recordings));
    }
    // Its first hours gone with the take it was recorded into, its
    // session.json still says the whole take's length (#4227): the sound
    // left says its own.
    let part = audio
        && !incomplete
        && (about.as_ref()).is_some_and(|a| crate::recorder::hours_gone(dir, a));
    let name = file_name(dir);
    Ok(Take {
        named_start: started_utc.is_none().then(|| named_start(&name)).flatten(),
        name,
        bytes,
        audio,
        incomplete,
        started_utc,
        // Of a take kept in parts, as far as its parts reach: its sound
        // was heard further than its analysis was kept.
        duration_s: crate::checkpoint::only(dir)
            .then(|| kept_length(dir))
            .flatten()
            .or_else(|| {
                let whole = about.as_ref().filter(|_| !part)?;
                at(whole, "duration_s")
            })
            .or_else(|| {
                let m = manifest.as_ref().filter(|_| audio && !incomplete)?;
                sound_length(dir, m)
            })
            .or_else(|| (!audio && !incomplete).then(|| kept_length(dir)).flatten()),
        positions,
        by_position,
        at_end,
        power_reserve: run.ok().flatten().map(|r| r.summary()),
        wind_h: manifest.as_ref().and_then(crate::full_wind::take_wind_h),
        temperature: match &manifest {
            Some(m) => crate::temperature::Given::listed(dir, m).over,
            None => crate::temperature::of_take(dir),
        },
        notes: (manifest.as_ref().and_then(crate::take_note::take_notes))
            .or_else(|| crate::take_note::kept_beside(dir)),
        plan_run: manifest.as_ref().and_then(|m| m.plan_run.clone()),
        stand_notes,
        complication_test: manifest.as_ref().and_then(crate::complication::saved),
    })
}

/// Write into the session.toml of the take at `take`, moved into the
/// watch `w`, what it is read with from now on (#1283, Peter's call):
/// the watch's name, and the calibre, lift angle and beat rate the watch
/// has set (the calibre's own where the table or the user's calibres
/// `user` give them, as a new take of it starts with), each in place of
/// the take's. What the watch leaves unset is as recorded: what the watch
/// it leaves, `from`, had set in the take goes ([`put_back`], #4268). The
/// rest of the file stays, comments too. A take kept as its analysis alone
/// keeps what it was measured with: its sound is gone, so it can't be read
/// again. A take with no session.toml, never saved, is given one with what
/// it was recorded with ([`recorded_doc`], #4398). The takes a
/// session folder lists, as `timegrapher record --watch` files them, are
/// written with it (#4309).
///
/// The watch's beat rate stands though the take was recorded on Auto
/// (Peter on #2357): such a take's session.json is marked
/// ([`crate::set_rate::mark_watch_rate`]). Only one recorded on Auto
/// ([`crate::set_rate::recorded_on_auto`]) is marked so (#2450), never a
/// take recorded at a set rate, or whose session.json can't be read.
///
/// A take begun with no watch, with no wind given, takes its hours since
/// this watch's full wind, as one given its watch on the Bench does
/// (#4236), and its session.json says so
/// ([`crate::full_wind::mark_from_watch`], #4509). No reading rests on it.
///
/// Whether what the take is read with changed, so it is read again. The
/// one rule for every move of a take into a watch: the app's and
/// `timegrapher watches move-take` (#2453).
pub fn file_take_under(
    take: &Path,
    from: Option<&Watch>,
    w: &Watch,
    user: &crate::calibre_store::UserCalibres,
) -> Result<bool, String> {
    refile(take, from.filter(|f| f.id != w.id), Some(w), user)
}

/// The session file of the take in `take`, moved out of a watch, without
/// the wind that watch gave it ([`crate::full_wind::left_watch`]).
fn left_watch(take: &Path) -> Result<(), String> {
    let file = take.join(take::MANIFEST);
    let Some((text, mut doc)) = session_doc(&file)? else {
        return Ok(());
    };
    crate::full_wind::left_watch(take, &mut doc);
    match doc.to_string() {
        same if same == text => {}
        new => write_atomic(&file, new.as_bytes())?,
    }
    crate::full_wind::mark_from_watch(take, None)
}

/// The take in `take`, moved to Unsorted Takes, names no watch in its
/// session file (#3506), and what the watch it leaves, `from`, had set in
/// it goes ([`put_back`]). Whether what it is read with changed.
pub fn unname_take(
    take: &Path,
    from: Option<&Watch>,
    user: &crate::calibre_store::UserCalibres,
) -> Result<bool, String> {
    refile(take, from, None, user)
}

/// [`file_take_under`] for the watch `to`, or [`unname_take`] for none.
/// Nothing is written where one of its session files can't be read.
fn refile(
    take: &Path,
    from: Option<&Watch>,
    to: Option<&Watch>,
    user: &crate::calibre_store::UserCalibres,
) -> Result<bool, String> {
    use crate::set_rate::{mark_watch_rate, recorded_on_auto, unmark_watch_rate};
    let mut dirs = vec![take.to_path_buf()];
    // One whose list can't be read is given its own settings alone.
    if take.join(take::MANIFEST).is_file() {
        let takes = listed_takes(take).unwrap_or_default();
        dirs.extend(takes.into_iter().filter(|t| t.is_dir()));
    }
    let recorded = |d: &PathBuf| crate::recorder::recorded_setup(d).is_some();
    let mut edits = Vec::new();
    let mut wind_h = None;
    for dir in &dirs {
        let file = dir.join(take::MANIFEST);
        let own = match session_doc(&file)? {
            None if to.is_some() && dir == take => {
                recorded_doc(dir, user)?.map(|doc| (String::new(), doc))
            }
            own => own,
        };
        let Some((text, mut doc)) = own else {
            continue;
        };
        // The wind of the take moved alone: that is all [`left_watch`] takes off.
        if let Some(w) = to.filter(|_| dir == take) {
            wind_h = crate::full_wind::given_watch(dir, &mut doc, w.full_wind.as_deref());
        }
        match to {
            Some(w) if !w.name.is_empty() => doc["watch"] = toml_edit::value(w.name.as_str()),
            Some(_) => {}
            None => {
                take_out(&mut doc, "watch");
            }
        }
        let kept = crate::checkpoint::is_kept(dir);
        let was = read_with(&doc);
        let mut unmark = false;
        if !kept {
            // `record`'s session folder has no session.json: its takes' says.
            let heard = Some(dir).filter(|d| recorded(d));
            let heard = heard.or_else(|| dirs[1..].iter().find(|d| dir == take && recorded(d)));
            if let (Some(from), Some(heard)) = (from, heard) {
                let marked = crate::recorder::rate_marked(heard);
                if let Some(r) = crate::recorder::recorded_setup(heard) {
                    let set = marked || (r.on_auto && heard != dir);
                    unmark = put_back(&mut doc, &r, set, from, user) && marked;
                }
            }
            if let Some(w) = to {
                settings_of(&mut doc, w, user);
            }
        }
        // One just given its session file is read with its clock log now.
        let changed = text.is_empty() || read_with(&doc) != was;
        let mut now = doc.to_string();
        if text.is_empty() {
            now = crate::recorder::of_sound_left(dir, now);
        }
        edits.push((dir, file, text, now, kept, unmark, changed));
    }
    let sets_rate = to.is_some_and(|w| w.take_bph(user).is_some());
    if wind_h.is_some() {
        crate::full_wind::mark_from_watch(take, wind_h)?;
    }
    let mut any = false;
    for (dir, file, was, now, kept, unmark, changed) in edits {
        if now != was {
            write_atomic(&file, now.as_bytes())?;
        }
        crate::take_note::put_in_file(dir)?;
        any |= changed;
        if !kept && sets_rate && recorded_on_auto(dir) {
            any |= mark_watch_rate(dir)?;
        } else if unmark && !sets_rate {
            any |= unmark_watch_rate(dir)?;
        }
    }
    Ok(any)
}

/// Whether the take in `take` was never saved, only recorded: it has no
/// session.toml, or a guided test's so far ([`crate::recorder::SO_FAR`]).
/// Added to a watch, it takes that watch's settings ([`added_takes_settings`]),
/// as it would have if it had been saved into it.
pub fn never_saved(take: &Path) -> bool {
    match crate::recorder::read_settled(&take.join(take::MANIFEST)) {
        Ok(text) => text.starts_with(crate::recorder::SO_FAR),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Whether a take in the watch `w`, its session file `m`, opens with that
/// watch's calibre, lift angle and beat rate: it names no calibre, and the
/// watch has one.
pub fn watch_fills_in(m: &Manifest, w: &Watch) -> bool {
    let named = |c: &Option<String>| c.as_deref().is_some_and(|c| !c.is_empty());
    !named(&m.calibre) && named(&w.calibre)
}

/// Whether `cards`, what the app says of the take in `shown`, have something
/// picked that goes into its session file as `take` is added to the watch
/// `w`: that take, or the folder that lists it (#4679). They name a calibre,
/// have a known lift angle, or a beat rate picked ([`picked_rate`]) that isn't
/// the watch's. Not where `take` or one it lists has a calibre, a lift angle
/// that isn't only assumed or another beat rate of its own, as all are
/// written alike ([`keep_take_pick`]); nor for one never saved
/// ([`never_saved`]), whose cards say what it was recorded with.
pub fn picked_for_added(
    take: &Path,
    shown: &Path,
    cards: &Manifest,
    w: &Watch,
    user: &crate::calibre_store::UserCalibres,
) -> bool {
    let own = |m: &Manifest| {
        m.calibre.as_deref().is_some_and(|c| !c.is_empty())
            || take::file_lift_known(m, None) == Some(true)
    };
    let Ok(file) = manifest_of(shown) else {
        return false;
    };
    let rate = picked_rate(shown, cards);
    let rate = rate.is_some() && rate != w.take_bph(user);
    let alike = |m: &Manifest| !own(m) && [None, file.bph, cards.bph].contains(&m.bph);
    (own(cards) || rate)
        && !never_saved(take)
        && (added_folders(take).iter()).all(|d| manifest_of(d).is_ok_and(|m| alike(&m)))
}

/// The beat rate `cards` say, where it was picked for the take in `shown`:
/// not the one its session file has it read at (#4692). None on Auto.
pub fn picked_rate(shown: &Path, cards: &Manifest) -> Option<u32> {
    let file = manifest_of(shown).ok()?.bph;
    let read_at = file.filter(|_| !crate::set_rate::recorded_on_auto(shown));
    cards.bph.filter(|&b| Some(b) != read_at)
}

/// The take in `take` and those it lists, which are written with it
/// ([`file_take_under`]).
fn added_folders(take: &Path) -> Vec<PathBuf> {
    let listed = listed_takes(take).unwrap_or_default().into_iter();
    let listed = listed.filter(|t| t.join(take::MANIFEST).is_file());
    std::iter::once(take.to_path_buf()).chain(listed).collect()
}

/// Whether the take in `take`, just added to the watch `w`, is given that
/// watch's settings ([`file_take_under`]): one never saved ([`never_saved`]),
/// or one that would open with them ([`watch_fills_in`]) and has no lift
/// angle of its own, only an assumed one or none, so its row in Watches is
/// read with them too (#4647). Any other keeps its own: a lift angle picked
/// for the take is never written over (#4270), nor a beat rate that isn't
/// the watch's. A folder of takes, which are written with it, is given them
/// only where each of those would be.
pub fn added_takes_settings(
    take: &Path,
    w: &Watch,
    user: &crate::calibre_store::UserCalibres,
) -> bool {
    let bare = |m: &Manifest| {
        let own_lift = take::file_lift_known(m, None) == Some(true);
        let own_bph = m.bph.is_some() && m.bph != w.take_bph(user);
        !own_lift && !own_bph && watch_fills_in(m, w)
    };
    never_saved(take)
        || (added_folders(take).iter()).all(|d| manifest_of(d).is_ok_and(|m| bare(&m)))
}

/// What the take in `take`, never saved, with no session.toml, was recorded
/// with and where the watch was, as a session file: what it is given once it
/// is added to a watch ([`file_take_under`], #4469). None where its
/// `session.json` doesn't say, and for one that has a session.toml.
pub fn recorded_manifest(
    take: &Path,
    user: &crate::calibre_store::UserCalibres,
) -> Option<Manifest> {
    if take.join(take::MANIFEST).exists() {
        return None;
    }
    toml::from_str(&recorded_doc(take, user).ok()??.to_string()).ok()
}

/// The session file of the take in `take`, which has none, from what its
/// `session.json` says it was recorded with and where the watch was
/// ([`crate::recorder::recorded_setup`]). None where that says nothing, or
/// for a take kept as its analysis alone.
fn recorded_doc(
    take: &Path,
    user: &crate::calibre_store::UserCalibres,
) -> Result<Option<toml_edit::DocumentMut>, String> {
    let sound = crate::recording_order::recordings_in(take, &[]);
    let (Some(r), Ok(sound)) = (crate::recorder::recorded_setup(take), sound) else {
        return Ok(None);
    };
    if crate::checkpoint::is_kept(take) {
        return Ok(None);
    }
    let length_s = crate::take_length::of_files(&sound);
    let settle_s = crate::recorder::settle_kept(take).unwrap_or(take::SETTLE_S);
    // A take that moved, and doesn't say from where, began nobody knows where.
    let began = r.first_position.clone();
    let began = began.or_else(|| r.position.clone().filter(|_| r.moves.is_empty()));
    let began = began.unwrap_or_default();
    let mut recordings = r.stretches(&began, settle_s, length_s.unwrap_or(f64::INFINITY));
    if recordings.is_empty() {
        recordings.push(crate::session::RecordingEntry {
            file: ".".into(),
            position: Some(began).filter(|p| Position::parse(p).is_some()),
            settle_s: Some(0.0),
            ..Default::default()
        });
    }
    let masked = length_s.map_or_else(Vec::new, |to| r.not_known(to));
    let clock = take.join(take::CLOCK_LOG).is_file();
    for e in &mut recordings {
        e.clock = clock.then(|| take::CLOCK_LOG.into());
        e.masked = masked.iter().map(|&(from, to)| [from, to]).collect();
    }
    let m = Manifest {
        bph: r.bph,
        lift: r.lift_deg,
        lift_known: (r.lift_deg).map(|l| recorded_lift_known(r.calibre.as_deref(), l, user)),
        recordings,
        notes: crate::take_note::kept_beside(take),
        ..Default::default()
    };
    let text = toml::to_string_pretty(&m).map_err(|e| e.to_string())?;
    let mut doc = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    set_calibre(&mut doc, r.calibre.as_deref().unwrap_or_default(), user);
    if let Some(x) = r.escapement {
        doc["escapement"] = toml_edit::value(x.key());
    }
    Ok(Some(doc))
}

/// Whether the lift angle `lift` a take was recorded with was known, rather
/// than assumed: its session.json doesn't say, so as a session file of its
/// calibre that gives the angle alone is read.
fn recorded_lift_known(
    calibre: Option<&str>,
    lift: f64,
    user: &crate::calibre_store::UserCalibres,
) -> bool {
    let m = Manifest {
        calibre: calibre.map(Into::into),
        lift: Some(lift),
        ..Default::default()
    };
    let cal = calibre.and_then(|c| take::calibre_named(c, user));
    take::file_lift_known(&m, cal.as_ref()) == Some(true)
}

/// What the session file `doc` says a take is read with that a watch can
/// set: calibre, escapement, lift angle, whether it is known, beat rate.
fn read_with(doc: &toml_edit::DocumentMut) -> impl PartialEq {
    let text = |key| doc.get(key).and_then(|i| i.as_str()).map(String::from);
    (
        (text("calibre"), text("escapement")),
        number(doc, lift_key(doc)),
        doc.get("lift_known").and_then(|i| i.as_bool()),
        number(doc, "bph"),
    )
}

/// Put back into the session file `doc` what its take was recorded with,
/// for each setting it has as the watch it leaves, `from`, sets it (#4268):
/// any other value stays, one picked for the take, or one that watch set
/// before it was edited, as the two can't be told apart. `r` says what it
/// was recorded with, and `set` whether a beat rate `doc` gives a take
/// recorded on Auto was set since, so goes, and isn't Auto's guess. Whether
/// it went.
fn put_back(
    doc: &mut toml_edit::DocumentMut,
    r: &crate::recorder::RecordedSetup,
    set: bool,
    from: &Watch,
    user: &crate::calibre_store::UserCalibres,
) -> bool {
    let named = doc.get("calibre").and_then(|i| i.as_str());
    let given = from.calibre.as_deref().filter(|c| !c.is_empty());
    // An older session.json (#2396) doesn't say whether there was one.
    let says = r.calibre.is_some() || r.first_position.is_some();
    if given.is_some() && named == given && r.calibre.as_deref() != given && says {
        set_calibre(doc, r.calibre.as_deref().unwrap_or_default(), user);
        if let Some(x) = r.escapement {
            doc["escapement"] = toml_edit::value(x.key());
        }
    }
    let lift = number(doc, lift_key(doc));
    if let Some(l) = r.lift_deg {
        if lift.is_some() && lift == from.take_lift(user) {
            let calibre = doc.get("calibre").and_then(|i| i.as_str());
            let known = recorded_lift_known(calibre, l, user);
            // The same angle can have become known in that watch.
            let said = doc.get("lift_known").and_then(|i| i.as_bool());
            if lift != Some(l) || said.is_some_and(|k| k != known) {
                set_lift(doc, l, known);
            }
        }
    }
    let bph = number(doc, "bph");
    if bph.is_none() || bph != from.take_bph(user).map(f64::from) {
        return false;
    }
    if let Some(b) = r.bph {
        doc["bph"] = toml_edit::value(i64::from(b));
        return false;
    }
    set && take_out(doc, "bph")
}

/// The settings `now`, held for the take in `take` and not in its file yet,
/// once it is moved out of the watch `from`: as [`file_take_under`] and
/// [`unname_take`] leave its file, by the same [`put_back`] (#4360).
/// `recorded` is what its next save says it was recorded with
/// ([`crate::recorder::Recorder::copy_setup`]), so what is picked and not
/// saved yet stays as it does once saved. A beat rate in `now` is one set,
/// never Auto's guess. None where nothing changes, as in a take kept as its
/// analysis alone.
pub fn let_go_of_watch(
    take: &Path,
    recorded: &crate::recorder::RecordedSetup,
    from: &Watch,
    now: &Manifest,
    user: &crate::calibre_store::UserCalibres,
) -> Option<Manifest> {
    if crate::checkpoint::is_kept(take) {
        return None;
    }
    let mut doc: toml_edit::DocumentMut = toml::to_string(now).ok()?.parse().ok()?;
    let was = read_with(&doc);
    put_back(&mut doc, recorded, true, from, user);
    if read_with(&doc) == was {
        return None;
    }
    toml::from_str(&doc.to_string()).ok()
}

/// The number the session file `doc` gives for `key`.
fn number(doc: &toml_edit::DocumentMut, key: &str) -> Option<f64> {
    let i = doc.get(key)?;
    i.as_float().or(i.as_integer().map(|n| n as f64))
}

/// Take `key` out of the session file `doc`, the comment lines above it
/// left for what comes next. Whether it was there.
fn take_out(doc: &mut toml_edit::DocumentMut, key: &str) -> bool {
    let next = |doc: &toml_edit::DocumentMut| {
        let after = doc.iter().skip_while(|(k, _)| *k != key).skip(1);
        let mut values = after.filter(|(_, i)| i.is_value());
        values.next().map(|(k, _)| k.to_string())
    };
    let next = next(doc);
    let above = (doc.key(key))
        .and_then(|k| k.leaf_decor().prefix()?.as_str())
        .unwrap_or_default()
        .to_string();
    if doc.remove(key).is_none() {
        return false;
    }
    if above.trim().is_empty() {
        return true;
    }
    let under = |decor: &mut toml_edit::Decor| {
        let own = decor.prefix().and_then(|p| p.as_str()).unwrap_or_default();
        decor.set_prefix(format!("{above}{own}"));
    };
    if let Some(mut k) = next.and_then(|k| doc.key_mut(&k)) {
        under(k.leaf_decor_mut());
        return true;
    }
    // The last key of its own: over the first table, else at the end.
    let first = doc.iter_mut().find_map(|(_, i)| match i {
        toml_edit::Item::Table(t) => Some(t),
        toml_edit::Item::ArrayOfTables(a) => a.get_mut(0),
        _ => None,
    });
    match first {
        Some(t) => under(t.decor_mut()),
        None => {
            let end = doc.trailing().as_str().unwrap_or_default().to_string();
            doc.set_trailing(format!("{above}{end}"));
        }
    }
    true
}

/// What was picked for a take, opened: each set where it was.
#[derive(Debug, Clone, Copy, Default)]
pub struct TakePick<'a> {
    /// The calibre, empty for none.
    pub calibre: Option<&'a str>,
    /// The lift angle, and whether it is known rather than assumed.
    pub lift: Option<(f64, bool)>,
    /// The beat rate, none inside for Auto.
    pub bph: Option<Option<u32>>,
}

/// Where [`keep_take_pick`] put a pick.
#[derive(Debug, Default)]
pub struct PickKept {
    /// The folders whose session files got it.
    pub dirs: Vec<PathBuf>,
    /// Those that should have, with no session file there now, as a take of
    /// the session whose folder was moved away (#4606).
    pub left_out: Vec<PathBuf>,
}

/// `pick` put into the session file of the take in `take`: it reopens and
/// lists with it (#4190, #4225). A take `timegrapher record` made is read
/// from the session folder it is in, whose takes agree on how they are
/// measured, so that folder's file and each of its takes' get it too
/// ([`session_folders`]). Auto is a take's as it was recorded
/// ([`crate::set_rate::keep_picked_rate`]); one that can't say so, and whose
/// calibre gives a beat rate, is refused. Refused, nothing is written.
pub fn keep_take_pick(
    take: &Path,
    pick: &TakePick,
    user: &crate::calibre_store::UserCalibres,
) -> Result<PickKept, String> {
    let mut edits = Vec::new();
    let mut kept = PickKept::default();
    for dir in session_folders(take)? {
        let file = dir.join(take::MANIFEST);
        let own = match dir.is_dir() {
            true => session_doc(&file)?,
            false => None,
        };
        if let Some((_, mut doc)) = own {
            put_pick(&mut doc, &dir, pick, user)?;
            edits.push((dir, file, doc.to_string()));
        } else {
            kept.left_out.push(dir);
        }
    }
    for (dir, file, text) in edits {
        write_atomic(&file, text.as_bytes())?;
        if let Some(bph) = pick.bph {
            crate::set_rate::keep_picked_rate(&dir, bph)?;
        }
        kept.dirs.push(dir);
    }
    Ok(kept)
}

/// The folders whose session files say how the take in `take` is read:
/// itself, and where the folder it is in lists it, as `timegrapher record`
/// makes them, that folder and the others it lists.
fn session_folders(take: &Path) -> Result<Vec<PathBuf>, String> {
    let alone = || vec![take.to_path_buf()];
    let (Some(session), Some(name)) = (take.parent(), take.file_name()) else {
        return Ok(alone());
    };
    if !session.join(take::MANIFEST).is_file() {
        return Ok(alone());
    }
    let takes = listed_takes(session)?;
    if !takes.iter().any(|t| t.file_name() == Some(name)) {
        return Ok(alone());
    }
    Ok(takes.into_iter().chain([session.to_path_buf()]).collect())
}

/// The takes the session file of the folder `session` lists as folders in
/// it, each by its name alone, as `timegrapher record` makes them: also one
/// whose folder isn't there now.
fn listed_takes(session: &Path) -> Result<Vec<PathBuf>, String> {
    let mut listed: Vec<PathBuf> = Vec::new();
    for e in manifest_of(session)?.recordings {
        let mut parts = Path::new(&e.file).components();
        let one = matches!(
            (parts.next(), parts.next()),
            (Some(std::path::Component::Normal(_)), None)
        );
        let take = session.join(&e.file);
        // A folder that is there may be called anything, such as "DU.wav".
        let folder = take.is_dir() || !(take.exists() || take::is_sound(&take));
        if one && folder && !listed.contains(&take) {
            listed.push(take);
        }
    }
    Ok(listed)
}

/// `pick` put into the session file `doc` of the folder `dir`.
fn put_pick(
    doc: &mut toml_edit::DocumentMut,
    dir: &Path,
    pick: &TakePick,
    user: &crate::calibre_store::UserCalibres,
) -> Result<(), String> {
    if let Some(c) = pick.calibre {
        set_calibre(doc, c, user);
    }
    if let Some((lift, known)) = pick.lift {
        set_lift(doc, lift, known);
    }
    match pick.bph {
        Some(Some(b)) => doc["bph"] = toml_edit::value(i64::from(b)),
        Some(None) => {
            let calibre = doc.get("calibre").and_then(|i| i.as_str());
            let rate = calibre
                .and_then(|c| take::calibre_named(c, user))
                .and_then(|c| crate::set_rate::calibre_rate(&c));
            if let Some(b) = rate.filter(|_| crate::recorder::recorded_setup(dir).is_none()) {
                return Err(format!(
                    "{} has no {} that can be read to say Auto in, so it is read at its \
                     calibre's {b} bph",
                    dir.display(),
                    take::RECORD
                ));
            }
            take_out(doc, "bph");
        }
        None => {}
    }
    Ok(())
}

/// Put the calibre `name` into the session file `doc`, with its own wheels
/// and escapement for one of the user's; empty takes it out.
fn set_calibre(
    doc: &mut toml_edit::DocumentMut,
    name: &str,
    user: &crate::calibre_store::UserCalibres,
) {
    use crate::calibre_store::{Catalog, Entry};
    doc.remove("wheels");
    let entry = Catalog::new(user).find(name);
    let custom = match entry {
        Some(Entry::Custom(c)) => Some(c),
        _ => None,
    };
    // The calibre it has, picked again: the take's own escapement stays, as
    // on show.
    let had = doc.get("calibre").and_then(|i| i.as_str());
    if had.unwrap_or_default() != name || !doc.contains_key("escapement") {
        let gives = entry.and_then(|e| e.escapement()?.read_for());
        match crate::escapement::Escapement::kept(name, gives) {
            Some(x) => doc["escapement"] = toml_edit::value(x.key()),
            None => {
                take_out(doc, "escapement");
            }
        }
    }
    if name.is_empty() {
        take_out(doc, "calibre");
        return;
    }
    doc["calibre"] = toml_edit::value(name);
    if let Some(custom) = custom.filter(|c| !c.wheels.is_empty()) {
        let mut t = toml_edit::Table::new();
        for wheel in &custom.wheels {
            t.insert(&wheel.name, toml_edit::value(wheel.period_s));
        }
        doc["wheels"] = toml_edit::Item::Table(t);
    }
}

/// Keep `gave`, what the user's calibre `was` gives, in the session file
/// of the take in `take` where it is of that calibre and names no
/// escapement, as one saved before takes kept it (#4263): once the calibre
/// is renamed or deleted it can't be looked up, and the take would be read
/// as a Swiss lever's. One being recorded is written by its recorder. Why
/// not, where it can't be written: `writable`'s reason, where that is one.
fn hold_escapement(
    take: &Path,
    was: &crate::calibre_store::CustomCalibre,
    gave: crate::escapement::Escapement,
    writable: Result<(), String>,
) -> Result<(), String> {
    let file = take.join(take::MANIFEST);
    let Some((_, mut doc)) = session_doc(&file)? else {
        return Ok(());
    };
    let named = doc.get("calibre").and_then(|i| i.as_str());
    if !named.is_some_and(|c| was.is_called(c))
        || doc.contains_key("escapement")
        || add::not_being_recorded(take).is_err()
    {
        return Ok(());
    }
    writable?;
    doc["escapement"] = toml_edit::value(gave.key());
    write_atomic(&file, doc.to_string().as_bytes())
}

/// A take's session file, as written and to edit; none where it has none.
fn session_doc(file: &Path) -> Result<Option<(String, toml_edit::DocumentMut)>, String> {
    let text = match crate::recorder::read_settled(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let doc = (text.parse()).map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    Ok(Some((text, doc)))
}

/// [`file_take_under`]'s settings: the watch's calibre (with its own
/// wheels and escapement, for one of the user's), lift angle and beat rate,
/// where it has them, put into `doc`. Whether any differed from the take's.
pub fn settings_of(
    doc: &mut toml_edit::DocumentMut,
    w: &Watch,
    user: &crate::calibre_store::UserCalibres,
) -> bool {
    let mut changed = false;
    if let Some(c) = w.calibre.as_deref().filter(|c| !c.is_empty()) {
        if doc.get("calibre").and_then(|i| i.as_str()) != Some(c) {
            set_calibre(doc, c, user);
            changed = true;
        }
    }
    if let Some(l) = w.take_lift(user) {
        let known = doc.get("lift_known").and_then(|i| i.as_bool());
        if number(doc, lift_key(doc)) != Some(l) || known == Some(false) {
            set_lift(doc, l, true);
            changed = true;
        }
    }
    if let Some(b) = w.take_bph(user) {
        if number(doc, "bph") != Some(f64::from(b)) {
            doc["bph"] = toml_edit::value(i64::from(b));
            changed = true;
        }
    }
    changed
}

/// The key the session file `doc` gives its lift angle under: `lift`, or
/// `lift_angle` where it is written so, which readers take as the same.
fn lift_key(doc: &toml_edit::DocumentMut) -> &'static str {
    match doc.contains_key("lift_angle") {
        true => "lift_angle",
        false => "lift",
    }
}

/// Put the lift angle `lift` into the session file `doc`, and whether it is
/// `known` rather than assumed: under the key it already has, since a file
/// with both `lift` and `lift_angle` can't be read (#3935).
pub fn set_lift(doc: &mut toml_edit::DocumentMut, lift: f64, known: bool) {
    let key = lift_key(doc);
    doc[key] = toml_edit::value(lift);
    doc["lift_known"] = toml_edit::value(known);
}

#[path = "library_add.rs"]
mod add;
pub use add::{copy_add, free_bytes, no_room, AddPlan, ADD_SPARE_BYTES, STALE_ADD_S};

#[path = "library_fields.rs"]
mod fields;
pub use fields::{same_field, FIRST_FIELDS, SUGGESTED_FIELDS};

#[path = "library_reading.rs"]
mod reading;
pub use reading::*;

#[cfg(test)]
#[path = "library_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "library_take_over_tests.rs"]
mod take_over_tests;
