//! The temperature a sensor read while a take was recorded (#739):
//! [`FILE`] beside the take's sound, a row for each 10 s of it, on the
//! take's own clock. A row is the [`median_c`] of the readings in its 10 s;
//! where too few were read there is none, and nothing is filled in.

use super::sensor::Sensor;
use super::{tenth, Source, Temperature};
use crate::session::RecordingEntry;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

/// The log's name in the take's folder.
pub const FILE: &str = "temperature.csv";

/// Seconds of the take a row is of (the ruling on #739).
pub(super) const ROW_S: f64 = 10.0;

/// The fewest readings that make a figure: with 5 the median stands two
/// stray ones (the ruling on #739).
pub(super) const MIN_READINGS: usize = 5;

/// The share of an hour that must be logged for it to have a figure (Norm
/// 268's ruling on #739).
const HOUR_SHARE: f64 = 0.9;

/// The columns read and written: where a row's middle is, seconds of the
/// take's sound, and the temperature, °C. A second channel's would be a
/// column of its own after them, which this reader passes over.
const TIME: &str = "take_s";
const CHANNEL_1: &str = "temperature_c";

/// The one figure of the readings in 10 s, °C to a hundredth: their median,
/// so that a stray one or two set nothing. None for fewer than
/// [`MIN_READINGS`].
pub(super) fn median_c(readings: &mut [f64]) -> Option<f64> {
    (readings.len() >= MIN_READINGS)
        .then(|| (crate::dsp::median(readings) * 100.0).round() / 100.0 + 0.0)
}

/// The rows of a take's log, in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Log {
    /// Where each row's middle is, seconds of the take's sound, and its °C.
    rows: Vec<(f64, f64)>,
}

#[cfg(test)]
impl Log {
    /// For a test's take with no log.
    pub(crate) const NONE_LOGGED: &'static Log = &Log { rows: Vec::new() };

    /// A row each 10 s from 5 s on, none for a NaN.
    pub(crate) fn of_rows(c: impl IntoIterator<Item = f64>) -> Log {
        let rows = c.into_iter().zip(0..);
        let rows = rows.map(|(c, i)| (f64::from(10 * i + 5), c));
        Log {
            rows: rows.filter(|r| r.1.is_finite()).collect(),
        }
    }
}

impl Log {
    /// The log in the take's folder `dir`; empty where there is none. Its
    /// times count from the take's start, so where the take's first hours
    /// are gone ([`crate::recorder::gone_before_s`]) they are brought to
    /// the sound still there, and where that can't be placed none is read.
    pub(super) fn read(dir: &Path) -> Log {
        let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else {
            return Log::default();
        };
        let mut log = Log::parse(&text);
        match crate::recorder::gone_before_s(dir) {
            Some(gone_s) => {
                log.rows.iter_mut().for_each(|r| r.0 -= gone_s);
                log.rows.retain(|r| r.0 >= 0.0);
            }
            None => log.rows.clear(),
        }
        log
    }

    /// The log of the sound an entry `e` of the take in `base` is read from
    /// ([`crate::take::entry_sound`]), in that sound's own seconds: of
    /// several files, of those that follow on in the one recording.
    pub(crate) fn of_entry(base: &Path, e: &RecordingEntry) -> Log {
        let files = crate::take::entry_sound(base, e).unwrap_or_default();
        let Some(folder) = files.first().and_then(|f| f.parent()) else {
            return Log::read(&super::folder(base, &e.file));
        };
        let mut log = Log::read(folder);
        if log.is_empty() {
            return log;
        }
        let place = |f: &std::path::PathBuf| {
            let name = f.file_name()?.to_string_lossy();
            crate::recorder::hour_in_take(folder, &name).filter(|_| f.parent() == Some(folder))
        };
        let Some((from, mut to)) = place(&files[0]) else {
            return Log::default();
        };
        for next in files[1..].iter().map(place) {
            match next {
                Some((start, end)) if start == to => to = end,
                _ => break,
            }
        }
        log.rows.retain(|r| from <= r.0 && r.0 < to);
        log.rows.iter_mut().for_each(|r| r.0 -= from);
        log
    }

    /// A line that isn't a whole row, such as the last of a program that
    /// was stopped as it wrote it, is passed over.
    fn parse(text: &str) -> Log {
        // A spreadsheet may have put a byte-order mark first.
        let text = text.trim_start_matches('\u{feff}');
        let mut lines = text.split_inclusive('\n').filter(|l| !l.starts_with('#'));
        let head: Vec<&str> = (lines.next().unwrap_or_default().trim_end().split(',')).collect();
        let column = |name| head.iter().position(|h| *h == name);
        let (Some(at), Some(c)) = (column(TIME), column(CHANNEL_1)) else {
            return Log::default();
        };
        let row = |line: &str| {
            let cells: Vec<&str> = line.strip_suffix('\n')?.trim_end().split(',').collect();
            let figure = |i: usize| cells[i].parse::<f64>().ok().filter(|v| v.is_finite());
            (cells.len() == head.len()).then(|| Some((figure(at)?, figure(c)?)))?
        };
        Log {
            rows: lines.filter_map(row).collect(),
        }
    }

    /// The lowest and highest of the rows whose middle is in one of
    /// `spans`, start in and end out, each to the tenth every surface
    /// gives; none where no row is.
    pub(super) fn over(&self, spans: &[(f64, f64)]) -> Option<Temperature> {
        let own = (self.rows.iter())
            .filter(|(at, _)| spans.iter().any(|(from, to)| from <= at && at < to))
            .map(|(_, c)| super::tenth(*c));
        let (low_c, high_c) = own.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), c| {
            (low.min(c), high.max(c))
        });
        (low_c <= high_c).then_some(Temperature {
            source: Source::Logged,
            low_c,
            high_c,
            readings: None,
        })
    }

    /// The mean, °C to a tenth, over an hour of a run, or a round of one
    /// (Norm 268's ruling on #739): of the rows whose middle is in it, each
    /// counting the same. It is from sound second `from_s` to `to_s`, and
    /// `span_s` long with what was paused in it, which was not logged. None
    /// where the rows, and one more for its ends, are less than
    /// [`HOUR_SHARE`] of it, or there are none.
    pub(crate) fn mean(&self, (from_s, to_s): (f64, f64), span_s: f64) -> Option<f64> {
        let own = (self.rows.iter()).filter(|r| from_s <= r.0 && r.0 < to_s);
        let logged_s = (own.clone().count() + 1) as f64 * ROW_S;
        let mean = crate::dsp::mean_of(own.map(|r| r.1))?;
        (logged_s >= HOUR_SHARE * span_s).then(|| tenth(mean))
    }

    /// The temperature as a line's points from second `from_s` to `to_s`,
    /// one each `step_s`, or half a row where that is less, so none is passed
    /// over on a long strip: from the middle of one row to the next's where
    /// that follows on, else the row's over its own 10 s. No value (NaN)
    /// where nothing was logged, and across a pause, so the line breaks.
    pub fn line(&self, from_s: f64, to_s: f64, step_s: f64) -> Vec<[f64; 2]> {
        let step_s = step_s.min(ROW_S / 2.0);
        let first = (from_s / step_s).ceil() as i64;
        let last = (to_s / step_s).floor() as i64;
        (first..=last)
            .map(|k| k as f64 * step_s)
            .map(|t| [t, self.at(t).unwrap_or(f64::NAN)])
            .collect()
    }

    /// The temperature at second `t`, as [`Self::line`] draws it.
    fn at(&self, t: f64) -> Option<f64> {
        let i = self.rows.partition_point(|r| r.0 <= t);
        let (before, after) = (i.checked_sub(1).map(|i| self.rows[i]), self.rows.get(i));
        match (before, after) {
            // The file's times are to a hundredth.
            (Some(a), Some(b)) if b.0 - a.0 <= ROW_S + 0.05 => {
                Some(a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0))
            }
            (a, b) => (a.iter().chain(b))
                .find(|r| (r.0 - t).abs() <= ROW_S / 2.0)
                .map(|r| r.1),
        }
    }

    /// The same rows on another clock, `at` giving its second for each of
    /// the take's sound: a session's, which its pauses move on.
    pub fn on_clock(&self, at: impl Fn(f64) -> f64) -> Log {
        Log {
            rows: self.rows.iter().map(|&(t, c)| (at(t), c)).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many rows it has.
    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

/// Writes a take's log as its sound is recorded
/// ([`crate::recorder::Recorder::log_temperature`]). Nothing here can stop
/// the recording: a row that can't be written is left out.
#[derive(Default)]
pub(crate) struct Logger {
    /// The sensor logged, none for none.
    sensor: Option<Sensor>,
    /// The first of its readings not yet taken in.
    next: u64,
    /// Where the 10 s under way began, seconds of the take; none until the
    /// next sound, and at a break.
    from_s: Option<f64>,
    /// The readings in them so far.
    got: Vec<f64>,
    file: Option<File>,
    /// The last write failed, maybe part way through a line.
    torn: bool,
    log: Log,
}

impl Logger {
    /// Log `sensor` from the next sound on, or nothing.
    pub(crate) fn set(&mut self, sensor: Option<Sensor>) {
        if self.sensor.is_some() != sensor.is_some() {
            self.from_s = None;
        }
        self.sensor = sensor;
    }

    /// The rows written.
    pub(crate) fn log(&self) -> &Log {
        &self.log
    }

    /// The take in `dir` has sound from `from_s` to `to_s`, whose last
    /// frame arrived at `at`: each reading since the last sound is placed
    /// by when it was read. After a break (`broke`) the 10 s begin anew
    /// with this sound, so no row is of the time either side of it.
    pub(crate) fn sound(
        &mut self,
        dir: &Path,
        (from_s, to_s): (f64, f64),
        at: SystemTime,
        broke: bool,
    ) {
        let Some(sensor) = &self.sensor else {
            return;
        };
        if broke || self.from_s.is_none() {
            self.from_s = Some(from_s);
            self.got.clear();
        }
        let read = sensor.read_since(self.next, at);
        for r in read {
            self.next = r.number + 1;
            let ago = at.duration_since(r.at).unwrap_or(Duration::ZERO);
            let t = to_s - ago.as_secs_f64();
            // Read before this sound began, while paused.
            if self.from_s.is_some_and(|f| t < f) {
                continue;
            }
            self.close_to(dir, t);
            self.got.push(r.c);
        }
        self.close_to(dir, to_s);
    }

    /// Write the row of each 10 s that end by `t`.
    fn close_to(&mut self, dir: &Path, t: f64) {
        while let Some(from) = self.from_s.filter(|f| t >= f + ROW_S) {
            self.from_s = Some(from + ROW_S);
            if let Some(c) = median_c(&mut self.got) {
                let row = (from + ROW_S / 2.0, c);
                self.torn = self.write(dir, row).is_err();
                if !self.torn {
                    self.log.rows.push(row);
                }
            }
            self.got.clear();
        }
    }

    fn write(&mut self, dir: &Path, (at, c): (f64, f64)) -> io::Result<()> {
        let file = match &mut self.file {
            Some(f) => f,
            None => {
                let mut f = File::create_new(dir.join(FILE))?;
                writeln!(
                    f,
                    "# the middle of each {ROW_S} s of the take, and the median of what the \
                     sensor read in them, °C"
                )?;
                writeln!(f, "{TIME},{CHANNEL_1}")?;
                self.file.insert(f)
            }
        };
        // Whole lines, each in one write.
        let torn = if self.torn { "\n" } else { "" };
        file.write_all(format!("{torn}{at:.2},{c:.2}\n").as_bytes())
    }
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
