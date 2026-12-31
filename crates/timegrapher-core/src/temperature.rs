//! The temperature a take was made at (#739), typed in by hand: kept in
//! the take's own `session.json`, one reader and one writer for every
//! surface, and never read into another figure. It is there, and not in
//! `session.toml`, because older builds refuse a `session.toml` with a key
//! they don't know and drop the take from their list (#3801), and pass
//! over one here.

use crate::figure_text::fixed_text;
use crate::take;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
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

    /// "22.5 °C, typed in".
    pub fn words(&self) -> String {
        match self.source {
            Source::Typed => format!("{} °C, typed in", self.figures()),
        }
    }

    /// The line under a Positions Test: "Temperature: 22.5 °C, typed in."
    pub fn line(&self) -> String {
        format!("Temperature: {}.", self.words())
    }
}

/// The lowest and highest of `all`; none where there are none.
pub fn over(all: impl IntoIterator<Item = Temperature>) -> Option<Temperature> {
    all.into_iter().reduce(|a, b| Temperature {
        source: a.source,
        low_c: a.low_c.min(b.low_c),
        high_c: a.high_c.max(b.high_c),
    })
}

/// [`Temperature::line`] over a session's readings, `each` one's own:
/// where some were given none, it says how many it is of.
pub fn line_over(each: &[Option<Temperature>]) -> Option<String> {
    let given: Vec<Temperature> = each.iter().flatten().copied().collect();
    let t = over(given.iter().copied())?;
    Some(if given.len() == each.len() {
        t.line()
    } else {
        format!(
            "Temperature: {}, for {} of {} readings.",
            t.words(),
            given.len(),
            each.len()
        )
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

/// The temperature a take's `session.json`, read as `about`, gives.
pub fn in_record(about: &serde_json::Value) -> Option<Temperature> {
    Temperature::typed(about.get(TYPED_KEY)?.as_f64()?)
}

/// The temperature of the take in the folder `take`; none where none was
/// given, or it has no `session.json` that can be read.
pub fn of_take(take: &Path) -> Option<Temperature> {
    let about = crate::breaks::read_session(&take.join(take::RECORD));
    in_record(&about.ok()??)
}

/// [`of_take`] for the recording `file` a session file in `base` lists: a
/// take's folder, or a sound file in one.
pub(crate) fn of_entry(base: &Path, file: &str) -> Option<Temperature> {
    of_take(&folder(base, file)?)
}

/// The folder of the recording `file` a session file in `base` lists.
fn folder(base: &Path, file: &str) -> Option<PathBuf> {
    let at = base.join(file);
    if at.is_dir() {
        Some(at)
    } else {
        at.parent().map(Path::to_path_buf)
    }
}

/// The temperature over the recordings `files` a session file in `base`
/// lists, for a take whose own folder gives none: `timegrapher record`
/// keeps each position in a folder of its own. Each folder's file is read
/// once, however many of its stretches are listed (Felix on #4818).
pub(crate) fn of_entries<'a>(
    base: &Path,
    files: impl Iterator<Item = &'a str>,
) -> Option<Temperature> {
    let folders: BTreeSet<PathBuf> = files.filter_map(|f| folder(base, f)).collect();
    over(folders.iter().filter_map(|f| of_take(f)))
}

/// Whether the take in `take` has the `session.json` a temperature is
/// kept in: one saved by hand, from sound files alone, has none.
pub fn can_keep(take: &Path) -> bool {
    take.join(take::RECORD).is_file()
}

/// Why a take without one ([`can_keep`]) can't be given a temperature.
pub const NOT_KEPT: &str = "The take has no session.json, which its temperature is kept in";

/// Give the saved take in `take` the temperature typed in `c`, or none:
/// the rest of its `session.json` stays, and so does the reading kept for
/// it, which nothing here changes.
pub fn set_typed(take: &Path, c: Option<f64>) -> Result<(), String> {
    let c = c.map(typed_c).transpose()?;
    if !can_keep(take) {
        return c.map_or(Ok(()), |_| Err(NOT_KEPT.into()));
    }
    if of_take(take) == c.and_then(Temperature::typed) {
        return Ok(());
    }
    crate::library::keeping_reading(take, || {
        crate::recorder::put_key(take, TYPED_KEY, c.into()).map(|_| ())
    })
}

#[cfg(test)]
#[path = "temperature_tests.rs"]
mod tests;
