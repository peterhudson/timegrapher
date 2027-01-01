//! The temperature a sensor read while a take was recorded (#739):
//! [`FILE`] beside the take's sound, a row for each 10 s of it, on the
//! take's own clock. A row is the [`median_c`] of the readings in its 10 s;
//! where too few were read there is none, and nothing is filled in.

use super::sensor::Sensor;
use super::{Source, Temperature};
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

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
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
