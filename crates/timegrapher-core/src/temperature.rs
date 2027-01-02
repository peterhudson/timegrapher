//! The temperature a take was made at (#739), logged from a USB sensor or
//! typed in by hand: one reader for every surface, and never read into
//! another figure.
//!
//! - [`log`]: what a [`sensor`] read as the take was recorded, in a file
//!   beside its sound. Where a take has any, that is its temperature.
//! - One typed in is kept in the take's own `session.json`. It is there, and
//!   not in `session.toml`, because older builds refuse a `session.toml` with
//!   a key they don't know and drop the take from their list (#3801), and
//!   pass over one here.

use crate::figure_text::{fixed_text, true_minus};
use crate::session::{Manifest, Position, RecordingEntry};
use crate::session_doc::position_of;
use crate::take;
use log::Log;
use sensor::{Now, Status};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub mod log;
pub mod sensor;

/// The `session.json` key of a temperature typed in, °C to a tenth: under
/// a name of its own, so it is never taken for one a sensor measured.
const TYPED_KEY: &str = "typed_temperature_c";

/// The temperatures that can be typed in, °C (the spec on #739): wider
/// than any room a watch is timed in, so only a slip is refused.
pub const TYPED_RANGE_C: std::ops::RangeInclusive<f64> = -40.0..=125.0;

/// The least a chart's scale of it spans, °C (the spec on #739), so that a
/// steady room's tenths don't look like a swing.
pub const LEAST_SPAN_C: f64 = 2.0;

/// Where a temperature came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A person typed it in.
    Typed,
    /// A sensor measured it as the take was recorded.
    Logged,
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
    Ok(tenth(value))
}

/// `c` to the tenth every surface gives it at, never a minus zero.
fn tenth(c: f64) -> f64 {
    (c * 10.0).round() / 10.0 + 0.0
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

    /// "22.4 to 22.9 °C", or "22.5 °C, typed in", and how many readings it is
    /// of where some have none: "22.5 °C, typed in, for 1 of 3 readings".
    pub fn words(&self) -> String {
        let said = self.said();
        let said = said.iter().map(|s| format!(", {s}"));
        format!("{} °C{}", self.figures(), said.collect::<String>())
    }

    /// The same in a printed line of several facts (the spec on #739):
    /// "22.5 °C (typed in)".
    pub(crate) fn printed(&self) -> String {
        let figures = true_minus(&self.figures());
        match &self.said()[..] {
            [] => format!("{figures} °C"),
            said => format!("{figures} °C ({})", said.join(", ")),
        }
    }

    /// What is said of its figures: that it was typed in, and how many
    /// readings it is of where some have none.
    fn said(&self) -> Vec<String> {
        let typed = (self.source == Source::Typed).then(|| "typed in".to_string());
        let of = (self.readings).map(|[given, all]| format!("for {given} of {all} readings"));
        typed.into_iter().chain(of).collect()
    }

    /// The line under a Positions Test: "Temperature: 22.5 °C, typed in."
    pub fn line(&self) -> String {
        format!("Temperature: {}.", self.words())
    }
}

/// The lowest and highest over readings, `each` one's own, and how many it
/// is of where some have none; none where all have. Where some were logged
/// it is of those alone: one typed in is never taken for a measured one.
pub fn over(each: &[Option<Temperature>]) -> Option<Temperature> {
    let logged = |t: &&Temperature| t.source == Source::Logged;
    let any = each.iter().flatten().any(|t| logged(&t));
    let own: Vec<_> = (each.iter().flatten())
        .filter(|t| !any || logged(t))
        .collect();
    let given = own.len();
    let all = own.into_iter().copied().reduce(|a, b| Temperature {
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

/// What the Listen card's field says: "22.4 °C", "Typed 22.5 °C", or
/// "Temp —" where there is none.
pub fn field_words(t: Option<Temperature>) -> String {
    match t {
        Some(t) => match t.source {
            Source::Typed => format!("Typed {} °C", t.figures()),
            Source::Logged => format!("{} °C", t.figures()),
        },
        None => "Temp \u{2014}".to_string(),
    }
}

/// A log's figures as wide as a room's are, for the room they are given.
pub const A_LOGGED_ONE: Temperature = Temperature {
    source: Source::Logged,
    low_c: 22.4,
    high_c: 28.8,
    readings: None,
};

/// The field's menu row for a take that was logged: "Logged · 22.4 to
/// 22.9 °C".
pub fn logged_row(t: &Temperature) -> String {
    format!("Logged · {} °C", t.figures())
}

/// Said once as the sensor goes.
const UNPLUGGED: &str = "Temperature sensor unplugged";

/// Said where Linux refuses its port.
const REFUSED: &str = "Can't open the temperature sensor: add your user to the dialout group, \
     then log in again";

/// Why nothing can be typed in for a take that has a log.
pub const LOGGED: &str = "This take's temperature is logged by the USB sensor";

impl Now {
    /// Whether a sensor was ever found on this computer.
    pub fn found(&self) -> bool {
        self.status != Status::NotFound
    }

    /// What the status bar says as the sensor, `was` before, is as it is
    /// now: that it went, or that Linux refuses it. One that was already
    /// away as the app started is only shown so.
    pub fn fault_since(&self, was: Status) -> Option<&'static str> {
        match (was, self.status) {
            (Status::Connected, Status::Unplugged) => Some(UNPLUGGED),
            (was, Status::Refused) if was != Status::Refused => Some(REFUSED),
            _ => None,
        }
    }

    /// The temperature now, as one logged is.
    pub fn temperature(&self) -> Option<Temperature> {
        self.c.map(|c| Temperature {
            source: Source::Logged,
            low_c: c,
            high_c: c,
            readings: None,
        })
    }

    /// The field's menu row for the sensor, "USB Sensor · 22.4 °C"; none
    /// where none was ever found.
    pub fn row(&self) -> Option<String> {
        self.found().then(|| match self.temperature() {
            Some(t) => format!("USB Sensor · {} °C", t.figures()),
            None => "USB Sensor · \u{2014}".to_string(),
        })
    }

    /// Why a sensor found gives no temperature now.
    pub fn why_none(&self) -> Option<&'static str> {
        match self.status {
            _ if self.c.is_some() => None,
            Status::NotFound => None,
            Status::Connected => Some("No reading from the temperature sensor in the last 10 s"),
            Status::Unplugged => Some(UNPLUGGED),
            Status::Refused => Some(REFUSED),
            Status::NotOpened => {
                Some("Can't open the temperature sensor: another program may be using it")
            }
        }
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

/// The temperature typed in that the `session.json` in the folder `dir`
/// gives; none where none was given, or there is no file that can be read.
fn typed_in(dir: &Path) -> Option<Temperature> {
    let about = crate::breaks::read_session(&dir.join(take::RECORD)).ok()??;
    Temperature::typed(about.get(TYPED_KEY)?.as_f64()?)
}

/// All of a recording, as a span of it.
const WHOLE: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);

/// The temperature of the recording in the folder `dir`, whole: the logged
/// one, else the one typed in.
fn in_folder(dir: &Path) -> Option<Temperature> {
    Log::read(dir).over(&[WHOLE]).or_else(|| typed_in(dir))
}

/// The folder whose files speak for the recording `file` a
/// session file in `base` lists: the folder it is or lies in, where that
/// has a `session.json` (`timegrapher record` keeps each position in a
/// folder of its own), else `base`.
fn folder(base: &Path, file: &str) -> PathBuf {
    let at = base.join(file);
    let own = if at.is_dir() { Some(&*at) } else { at.parent() };
    own.filter(|d| can_keep_in(d)).unwrap_or(base).to_path_buf()
}

/// Whether the folder `dir` has the file a temperature is kept in.
fn can_keep_in(dir: &Path) -> bool {
    dir.join(take::RECORD).is_file()
}

/// The temperature of the recording `file` a session file in `base` lists,
/// whole.
fn of_entry(base: &Path, file: &str) -> Option<Temperature> {
    in_folder(&folder(base, file))
}

/// A reading of a take: the stretches of a recording it is over, and its
/// temperature.
#[derive(Debug, Clone, PartialEq)]
struct Own {
    file: String,
    spans: Vec<(f64, f64)>,
    position: Option<Position>,
    t: Option<Temperature>,
}

impl Own {
    /// Its stretches in seconds of the take in `folder`, as the log is: an
    /// entry that names one of a take's hours counts from that hour's start.
    /// None where that isn't known.
    fn in_take(&self, base: &Path, folder: &Path) -> Vec<(f64, f64)> {
        let file = base.join(&self.file);
        if file.is_dir() {
            return self.spans.clone();
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let Some((start, end)) = crate::recorder::hour_in_take(folder, &name) else {
            return Vec::new();
        };
        let within = |(from, to): &(f64, f64)| ((start + from).max(start), (start + to).min(end));
        self.spans.iter().map(within).collect()
    }
}

/// The stretch of its recording the entry `e` is read over.
fn span(e: &RecordingEntry) -> (f64, f64) {
    let (from, to) = WHOLE;
    (e.start_s.unwrap_or(from), e.end_s.unwrap_or(to))
}

/// The temperature a take was made at: over it all, and in each of its
/// readings where they can differ.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Given {
    /// Over the take.
    pub over: Option<Temperature>,
    /// Each reading's own; none where all have the take's.
    each: Vec<Own>,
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
    /// own files alone.
    pub fn of_take(take: &Path) -> Given {
        match crate::library::manifest_of(take) {
            Ok(m) => Given::listed(take, &m),
            Err(_) => Given::one(in_folder(take)),
        }
    }

    /// [`Given::of_take`] for the session file `m` in `base`. Each folder's
    /// files are read once, however many of its stretches are listed (Felix
    /// on #4818).
    pub(crate) fn listed(base: &Path, m: &Manifest) -> Given {
        let folders = folders(base, m);
        let apart: BTreeSet<&PathBuf> = folders.iter().collect();
        let logs: BTreeMap<_, _> = (apart.iter().map(|f| (*f, Log::read(f))))
            .filter(|(_, log)| !log.is_empty())
            .collect();
        if logs.is_empty() && apart.len() < 2 {
            let first = m.recordings.first().map_or("", |e| &*e.file);
            return Given::one(of_entry(base, first));
        }
        let mut each: Vec<Own> = (m.recordings.iter())
            .map(|e| Own {
                file: e.file.clone(),
                spans: vec![span(e)],
                position: position_of(e).ok(),
                t: None,
            })
            .collect();
        let mut own_folders = folders.clone();
        if let Some(of) = (!logs.is_empty()).then(|| cycled(base, m)).flatten() {
            own_folders = vec![folders[folders.len() - 1].clone(); of.len()];
            each = of;
        }
        // A folder's readings are all logged ones, or all typed.
        for f in apart {
            let own = || own_folders.iter().zip(0..).filter(|(o, _)| *o == f);
            let mut logged = false;
            if let Some(log) = logs.get(f) {
                for (_, i) in own() {
                    each[i].t = log.over(&each[i].in_take(base, f));
                    logged |= each[i].t.is_some();
                }
            }
            if !logged {
                let typed = typed_in(f);
                own().for_each(|(_, i)| each[i].t = typed);
            }
        }
        Given::of_each(each)
    }

    fn of_each(each: Vec<Own>) -> Given {
        let own: Vec<_> = each.iter().map(|o| o.t).collect();
        Given {
            over: over(&own),
            each,
        }
    }

    /// The one of a take being recorded, or stopped and not opened, as its
    /// saved copy would give it: `log`'s over each of its stretches, as
    /// [`crate::recorder::Recorder`]'s sound has them, else the one typed in.
    pub fn recorded(
        log: &Log,
        typed: Option<Temperature>,
        stretches: impl IntoIterator<Item = (Option<f64>, Option<f64>, Option<Position>)>,
    ) -> Given {
        let own = |(from, to, position): (Option<f64>, Option<f64>, _)| {
            let spans = vec![(from.unwrap_or(WHOLE.0), to.unwrap_or(WHOLE.1))];
            Own {
                file: String::new(),
                t: log.over(&spans),
                spans,
                position,
            }
        };
        let logged = Given::of_each(match log.is_empty() {
            true => Vec::new(),
            false => stretches.into_iter().map(own).collect(),
        });
        match logged.over {
            Some(_) => logged,
            None => Given::one(typed),
        }
    }

    /// The one of `position`: the take's, or its own readings'.
    pub fn at(&self, position: Position) -> Option<Temperature> {
        if self.each.is_empty() {
            return self.over;
        }
        let own = self.each.iter().filter(|o| o.position == Some(position));
        over(&own.map(|o| o.t).collect::<Vec<_>>())
    }

    /// The one of the entry `e` of the session file.
    pub(crate) fn of(&self, e: &RecordingEntry) -> Option<Temperature> {
        if self.each.is_empty() {
            return self.over;
        }
        let its = |o: &&Own| o.file == e.file && o.spans == [span(e)];
        self.each.iter().find(its)?.t
    }
}

/// The positions of a run a stand turned the watch through
/// ([`take::cycled_run`]), each over the stretches it was measured in; none
/// for any other take.
fn cycled(base: &Path, m: &Manifest) -> Option<Vec<Own>> {
    let run = take::cycled_run(base, m).ok()??;
    let visits = &run.cycle.as_ref()?.visits;
    let mut each: Vec<Own> = Vec::new();
    for (p, from, to) in crate::power_reserve::cycle::measured_in(visits, WHOLE.1) {
        match each.iter_mut().find(|o| o.position == Some(p)) {
            Some(o) => o.spans.push((from, to)),
            None => each.push(Own {
                file: m.recordings.last()?.file.clone(),
                spans: vec![(from, to)],
                position: Some(p),
                t: None,
            }),
        }
    }
    Some(each)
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
    if folders.iter().all(|f| typed_in(f) == want) {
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
