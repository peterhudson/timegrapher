//! The temperature a take was made at (#739), typed in by hand: kept in
//! the take's own `session.json`, one reader and one writer for every
//! surface, and never read into another figure. It is there, and not in
//! `session.toml`, because older builds refuse a `session.toml` with a key
//! they don't know and drop the take from their list (#3801), and pass
//! over one here.

use crate::figure_text::fixed_text;
use crate::session::{Manifest, Position};
use crate::session_doc::position_of;
use crate::take;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The `session.json` key of a temperature typed in, °C to a tenth: under
/// a name of its own, so it is never taken for one a sensor measured.
const TYPED_KEY: &str = "typed_temperature_c";

/// The temperatures that can be typed in, °C (the spec on #739): wider
/// than any room a watch is timed in, so only a slip is refused.
pub const TYPED_RANGE_C: std::ops::RangeInclusive<f64> = -40.0..=125.0;

/// Where a temperature came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A person typed it in.
    Typed,
}

/// The temperature over a take or a reading, °C: its lowest and highest,
/// equal for one typed in, and where they came from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Temperature {
    pub source: Source,
    pub low_c: f64,
    pub high_c: f64,
    /// Of how many readings, where some of them were given none: how many
    /// were, and how many there are. Left out where all were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readings: Option<[usize; 2]>,
}

/// A temperature typed in, to the tenth it is kept at; refused outside
/// [`TYPED_RANGE_C`].
pub fn typed_c(value: f64) -> Result<f64, String> {
    if !TYPED_RANGE_C.contains(&value) {
        return Err(format!(
            "temperature must be from {} to {} °C",
            TYPED_RANGE_C.start(),
            TYPED_RANGE_C.end()
        ));
    }
    // `+ 0.0`: never a minus zero.
    Ok((value * 10.0).round() / 10.0 + 0.0)
}

impl Temperature {
    /// The one typed in as `c`, none where it can't be ([`typed_c`]).
    pub fn typed(c: f64) -> Option<Temperature> {
        let c = typed_c(c).ok()?;
        Some(Temperature {
            source: Source::Typed,
            low_c: c,
            high_c: c,
            readings: None,
        })
    }

    /// Its figures without their unit: "22.5", or "22.4 to 22.9" where the
    /// lowest and highest differ.
    pub fn figures(&self) -> String {
        let [low, high] = [self.low_c, self.high_c].map(|c| fixed_text(c, 1));
        if low == high {
            low
        } else {
            format!("{low} to {high}")
        }
    }

    /// "22.5 °C, typed in", and how many readings it is of where some were
    /// given none: "22.5 °C, typed in, for 1 of 3 readings".
    pub fn words(&self) -> String {
        let of = self.readings.map_or_else(String::new, |[given, all]| {
            format!(", for {given} of {all} readings")
        });
        match self.source {
            Source::Typed => format!("{} °C, typed in{of}", self.figures()),
        }
    }

    /// The line under a Positions Test: "Temperature: 22.5 °C, typed in."
    pub fn line(&self) -> String {
        format!("Temperature: {}.", self.words())
    }
}

/// The lowest and highest over readings, `each` one's own, and how many it
/// is of where some were given none; none where all were.
pub fn over(each: &[Option<Temperature>]) -> Option<Temperature> {
    let given = each.iter().flatten().count();
    let all = each.iter().flatten().copied().reduce(|a, b| Temperature {
        source: a.source,
        low_c: a.low_c.min(b.low_c),
        high_c: a.high_c.max(b.high_c),
        readings: None,
    })?;
    Some(Temperature {
        readings: (given < each.len()).then_some([given, each.len()]),
        ..all
    })
}

/// What the Listen card's field says: "Typed 22.5 °C", or "Temp —" where
/// none is given.
pub fn field_words(t: Option<Temperature>) -> String {
    match t {
        Some(t) => match t.source {
            Source::Typed => format!("Typed {} °C", t.figures()),
        },
        None => "Temp \u{2014}".to_string(),
    }
}

/// The temperature in full, for the field's hover: "Temperature 22.5 °C,
/// typed in", or "Temperature not given".
pub fn hover_words(t: Option<Temperature>) -> String {
    t.map_or_else(
        || "Temperature not given".to_string(),
        |t| format!("Temperature {}", t.words()),
    )
}

/// The temperature the `session.json` in the folder `dir` gives; none where
/// none was given, or there is no file that can be read.
fn in_folder(dir: &Path) -> Option<Temperature> {
    let about = crate::breaks::read_session(&dir.join(take::RECORD)).ok()??;
    Temperature::typed(about.get(TYPED_KEY)?.as_f64()?)
}

/// The folder whose `session.json` speaks for the recording `file` a
/// session file in `base` lists: the folder it is or lies in, where that
/// has one (`timegrapher record` keeps each position in a folder of its
/// own), else `base`.
fn folder(base: &Path, file: &str) -> PathBuf {
    let at = base.join(file);
    let own = if at.is_dir() { Some(&*at) } else { at.parent() };
    own.filter(|d| can_keep_in(d)).unwrap_or(base).to_path_buf()
}

/// Whether the folder `dir` has the file a temperature is kept in.
fn can_keep_in(dir: &Path) -> bool {
    dir.join(take::RECORD).is_file()
}

/// The temperature of the recording `file` a session file in `base` lists.
pub(crate) fn of_entry(base: &Path, file: &str) -> Option<Temperature> {
    in_folder(&folder(base, file))
}

/// The temperature a take was given: over it all, and in each position of
/// one whose recordings are in folders of their own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Given {
    /// Over the take.
    pub over: Option<Temperature>,
    /// Each recording's position and its own, where they differ in folder.
    each: Vec<(Option<Position>, Option<Temperature>)>,
}

impl Given {
    /// One for the whole take.
    pub fn one(t: Option<Temperature>) -> Given {
        Given {
            over: t,
            each: Vec::new(),
        }
    }

    /// The take in the folder `take`'s, by its session file, else by its
    /// own `session.json` alone.
    pub fn of_take(take: &Path) -> Given {
        match crate::library::manifest_of(take) {
            Ok(m) => Given::listed(take, &m),
            Err(_) => Given::one(in_folder(take)),
        }
    }

    /// [`Given::of_take`] for the session file `m` in `base`. Each folder's
    /// file is read once, however many of its stretches are listed (Felix
    /// on #4818).
    pub(crate) fn listed(base: &Path, m: &Manifest) -> Given {
        let folders = folders(base, m);
        let apart: BTreeSet<&PathBuf> = folders.iter().collect();
        if apart.len() < 2 {
            return Given::one(in_folder(folders.first().map_or(base, |f| f)));
        }
        let read: BTreeMap<_, _> = apart.into_iter().map(|f| (f, in_folder(f))).collect();
        let own: Vec<_> = folders.iter().map(|f| read[f]).collect();
        let positions = m.recordings.iter().map(|e| position_of(e).ok());
        Given {
            over: over(&own),
            each: positions.zip(own).collect(),
        }
    }

    /// The one of `position`: the take's, or its own recordings'.
    pub fn at(&self, position: Position) -> Option<Temperature> {
        if self.each.is_empty() {
            return self.over;
        }
        let own = self.each.iter().filter(|(p, _)| *p == Some(position));
        over(&own.map(|(_, t)| *t).collect::<Vec<_>>())
    }
}

/// The folder of each recording `m` in `base` lists ([`folder`]).
fn folders(base: &Path, m: &Manifest) -> Vec<PathBuf> {
    let mut known = BTreeMap::new();
    let of = |f| known.entry(f).or_insert_with(|| folder(base, f)).clone();
    m.recordings.iter().map(|e| &*e.file).map(of).collect()
}

/// The temperature over the take in the folder `take` ([`Given::of_take`]).
pub fn of_take(take: &Path) -> Option<Temperature> {
    Given::of_take(take).over
}

/// The folders a temperature typed in for the take in `take` is written
/// in, those it is read from; none where one has no `session.json`, or is
/// not in the take: another take's is never changed from this one.
fn kept_in(take: &Path) -> BTreeSet<PathBuf> {
    let listed =
        crate::library::manifest_of(take).map_or_else(|_| Vec::new(), |m| folders(take, &m));
    let mut all: BTreeSet<PathBuf> = listed.into_iter().collect();
    if all.is_empty() {
        all.insert(take.to_path_buf());
    }
    let inside = |d: &PathBuf| {
        let real = |p: &Path| p.canonicalize().ok();
        can_keep_in(d)
            && real(d)
                .zip(real(take))
                .is_some_and(|(d, t)| d.starts_with(t))
    };
    if all.iter().all(inside) {
        all
    } else {
        BTreeSet::new()
    }
}

/// Whether the take in `take` has the `session.json` a temperature is
/// kept in: one saved by hand, from sound files alone, has none.
pub fn can_keep(take: &Path) -> bool {
    !kept_in(take).is_empty()
}

/// Why a take can't be given one ([`can_keep`]).
pub const NOT_KEPT: &str = "The take has no session.json, which its temperature is kept in";

/// Give the saved take in `take` the temperature typed in `c`, or none:
/// the rest of its `session.json` stays, and so does the reading kept for
/// it, which nothing here changes. One whose positions are in folders of
/// their own has it in each.
pub fn set_typed(take: &Path, c: Option<f64>) -> Result<(), String> {
    let c = c.map(typed_c).transpose()?;
    let folders = kept_in(take);
    if folders.is_empty() {
        return c.map_or(Ok(()), |_| Err(NOT_KEPT.into()));
    }
    let want = c.and_then(Temperature::typed);
    if folders.iter().all(|f| in_folder(f) == want) {
        return Ok(());
    }
    crate::library::keeping_reading(take, || {
        (folders.iter())
            .try_for_each(|f| crate::recorder::put_key(f, TYPED_KEY, c.into()).map(|_| ()))
    })
}

#[cfg(test)]
#[path = "temperature_tests.rs"]
mod tests;
