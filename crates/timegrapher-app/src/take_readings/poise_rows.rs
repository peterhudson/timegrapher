//! A Dynamic Poise Test's row in the Watches list (#2010): its stops read
//! again from the take, one take at a time on a thread of its own, and
//! the row given the figures of the pane's Average row for them (the
//! table's [`guided::table`] of [`guided::Kind::Poise`], core
//! `session::sourced_indices_over` on the upright stops), as a Positions
//! Test's row gives its Mean. The stops are read by the one reading of a
//! take's stops the pane shows when the take is opened, so the row and
//! the pane can't differ. A Positions Test's take that is read at another
//! lift angle or beat rate now than its results were (moved to another
//! watch, say) is read again here too, for its Mean row (#3691).

use crate::guided;
use crate::watches::TestSummary;
use eframe::egui;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use timegrapher_core::library::ReadingsRevision;
use timegrapher_core::session::{PositionValue, Reading};

/// The row's Rate (s/d), Amplitude (°) and Beat Error (ms) figures.
pub type Figures = [Option<f64>; 3];

/// What a Dynamic Poise row's read gave: the Average row's figures, how
/// many upright positions each figure is over, and the table's Beat
/// Error lines (its source, and which positions its average leaves out).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PoiseMeans {
    pub figures: Figures,
    /// For Rate, Amplitude and Beat Error, the upright positions its
    /// Average is over (core `session::group_count`): each once, however
    /// often it was read; a Beat Error's of its chosen source alone; 0
    /// where there is no Average.
    pub counts: [usize; 3],
    /// For each, the upright positions that read it at all, averaged or
    /// not: a Beat Error read at one stop, or from two sources one each,
    /// has no Average (core `session::MEAN_LEAST_POSITIONS`).
    pub read: [usize; 3],
    pub beat_error_lines: Vec<String>,
}

impl PoiseMeans {
    /// The Average row the pane shows for the take's `readings`, its
    /// upright stops read for 10 s or more: its figures from the pane's
    /// table, and their counts from core's own selection
    /// (`session::group_count` on `sourced_indices_over` of the table's
    /// own figures and positions), so each count is of the stops behind
    /// the figure shown (Norm 134 on #2877).
    pub fn of(readings: &[Reading]) -> PoiseMeans {
        let t = guided::table(readings, guided::Kind::Poise);
        let over: Vec<_> = t.order.iter().map(|p| p.core()).collect();
        let figures = timegrapher_core::text_report::figures(readings);
        let ix = timegrapher_core::session::sourced_indices_over(None, &figures, &over);
        let count = |kind| timegrapher_core::session::group_count(&ix.positions, kind, None);
        let read = |f: fn(&PositionValue) -> Option<f64>| {
            ix.positions
                .iter()
                .filter(|v| f(v).is_some_and(f64::is_finite))
                .count()
        };
        use timegrapher_core::steadiness::SeriesKind::{Amplitude, BeatError, Rate};
        PoiseMeans {
            figures: [t.mean_rate, t.mean_amplitude, t.mean_beat_error],
            counts: [count(Rate), count(Amplitude), count(BeatError)],
            read: [
                read(|v| v.rate_s_per_day),
                read(|v| v.amplitude_deg),
                read(|v| v.beat_error_ms),
            ],
            beat_error_lines: t.beat_error_lines,
        }
    }
}

/// Where the Watches list is with a Dynamic Poise take's row.
#[derive(Debug, Clone, PartialEq)]
pub enum PoiseRow {
    /// Being read, or waiting to be.
    Reading,
    /// Read, or why it couldn't be.
    Read(Result<PoiseMeans, String>),
    /// A Positions Test's Mean row and its hover, read again (#3691).
    Positions(TestSummary),
}

/// Everything a row's read reads: the take's own files (core
/// `library::take_stamp`) and the settings files a reading reads outside
/// it, the clock corrections and the user's calibres
/// ([`ReadingsRevision::settings_only`]). It is read with its own
/// settings (core `library::own_settings`), never the Bench's, so nothing
/// on the Bench is in it. Either changed, the take is read again; a scan
/// that changes neither reads nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PoiseKey {
    pub at: ReadingsRevision,
    pub stamp: String,
}

/// What reads a take's row, on the thread of its own.
pub type Reader = Box<dyn FnOnce() -> PoiseRow + Send>;

/// A take read: its folder, the key it was asked at, and what it gave.
type Done = (PathBuf, PoiseKey, PoiseRow);

/// The Dynamic Poise rows, each read once per [`PoiseKey`].
#[derive(Default)]
pub struct PoiseRows {
    known: HashMap<PathBuf, (PoiseKey, PoiseRow)>,
    /// What each take was last asked at, quick to tell each frame: the
    /// library's whole revision, without the take's stamp. Only when it
    /// changes is the take's stamp worked out.
    asked: HashMap<PathBuf, PoiseKey>,
    /// The takes asked for and not yet being read, in the order asked.
    waiting: VecDeque<PathBuf>,
    /// The folder of the watch on show, whose takes go first (#4271).
    shown: PathBuf,
    /// The take being read now, and the key it is read at: its sound is
    /// open until its answer is in.
    reading: Option<(PathBuf, PoiseKey)>,
    channel: Option<(mpsc::Sender<Done>, mpsc::Receiver<Done>)>,
}

impl PoiseRows {
    /// Ask for the row of the take in `dir`, `asked` the library's whole
    /// revision (no stamp): unless asked at it already,
    /// its [`PoiseKey`] is worked out by `key`, and it is read unless
    /// read at that key; no key, and it needs no read. A take read before
    /// keeps its figures on show until it is read again.
    pub fn want(&mut self, dir: &Path, asked: &PoiseKey, key: impl FnOnce() -> Option<PoiseKey>) {
        if self.asked.get(dir) == Some(asked) {
            return;
        }
        self.asked.insert(dir.to_path_buf(), asked.clone());
        let Some(key) = &key() else {
            self.known.remove(dir);
            self.waiting.retain(|d| d != dir);
            return;
        };
        if self.known.get(dir).is_some_and(|(k, _)| k == key) {
            return;
        }
        let now = match self.known.remove(dir).map(|(_, r)| r) {
            Some(r @ (PoiseRow::Read(Ok(_)) | PoiseRow::Positions(_))) => r,
            _ => PoiseRow::Reading,
        };
        self.known.insert(dir.to_path_buf(), (key.clone(), now));
        if !self.waiting.iter().any(|d| d == dir) {
            self.waiting.push_back(dir.to_path_buf());
        }
    }

    /// Say the watch in the folder `watch` is the one on show.
    pub fn show(&mut self, watch: &Path) {
        self.shown = watch.to_path_buf();
    }

    /// The take to read next, those of the watch on show first, with the
    /// key it was asked at, when none is being read: taken off the queue,
    /// to go to [`Self::start`].
    pub fn next(&mut self) -> Option<(PathBuf, PoiseKey)> {
        if self.reading.is_some() {
            return None;
        }
        let dir = super::next_of(&mut self.waiting, &self.shown, |d| d)?;
        let key = self.known.get(&dir)?.0.clone();
        Some((dir, key))
    }

    /// Read the take in `dir`, asked at `key`, with `read` on a thread of
    /// its own; `ctx` is drawn again when it is done. Its answer always
    /// comes back, a read that panics included.
    pub fn start(&mut self, dir: PathBuf, key: PoiseKey, read: Reader, ctx: &egui::Context) {
        let tx = self.channel.get_or_insert_with(mpsc::channel).0.clone();
        self.reading = Some((dir.clone(), key.clone()));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let read =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| {
                    PoiseRow::Read(Err("its read stopped before it finished".into()))
                });
            let _ = tx.send((dir, key, read));
            ctx.request_repaint();
        });
    }

    /// The take in `dir` couldn't be started: why, at `key`.
    pub fn refused(&mut self, dir: &Path, key: &PoiseKey, why: String) {
        self.land(dir, key, PoiseRow::Read(Err(why)));
    }

    /// Take in each read done since the last frame.
    pub fn poll(&mut self) {
        let Some((_, rx)) = &self.channel else {
            return;
        };
        let done: Vec<Done> = rx.try_iter().collect();
        for (dir, key, read) in done {
            if self.reading.as_ref().is_some_and(|(d, _)| *d == dir) {
                self.reading = None;
            }
            self.land(&dir, &key, read);
        }
    }

    /// A read of `dir` at `key` is in: kept where the take is still asked
    /// at that key; one asked again meanwhile waits for its own read.
    fn land(&mut self, dir: &Path, key: &PoiseKey, read: PoiseRow) {
        if let Some((k, row)) = self.known.get_mut(dir) {
            if k == key {
                *row = read;
            }
        }
    }

    /// Say where the row of the take in `dir` is.
    #[cfg(test)]
    pub fn set(&mut self, dir: &Path, row: PoiseRow) {
        self.known
            .insert(dir.to_path_buf(), (PoiseKey::default(), row));
    }

    /// Where the row of the take in `dir` is, if it was asked for.
    pub fn of(&self, dir: &Path) -> Option<&PoiseRow> {
        self.known.get(dir).map(|(_, r)| r)
    }

    /// Whether the take in `dir`, or one inside it, is being read now:
    /// its sound is open.
    pub fn being_read(&self, dir: &Path) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|(d, _)| d.starts_with(dir))
    }

    /// Whether a take in `dir`, or the folder itself, is being read or
    /// waits to be.
    pub fn asked_under(&self, dir: &Path) -> bool {
        self.being_read(dir) || self.waiting.iter().any(|d| d.starts_with(dir))
    }

    /// The takes being read or waiting to be, each once.
    pub fn left(&self) -> impl Iterator<Item = &PathBuf> {
        self.reading.iter().map(|(d, _)| d).chain(&self.waiting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(scan: u32) -> PoiseKey {
        PoiseKey {
            stamp: scan.to_string(),
            ..Default::default()
        }
    }

    /// Wait for every read started to land.
    fn settle(rows: &mut PoiseRows) {
        for _ in 0..500 {
            rows.poll();
            if rows.reading.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("a read never landed");
    }

    fn reader(r: Result<Vec<Reading>, String>) -> Reader {
        Box::new(move || PoiseRow::Read(r.map(|r| PoiseMeans::of(&r))))
    }

    /// A take asked for waits, is read one at a time, holds its folder
    /// while read, and lands; asked again at the same key it isn't read
    /// again.
    #[test]
    fn a_take_is_read_once_per_key_one_at_a_time() {
        let ctx = egui::Context::default();
        let (a, b) = (PathBuf::from("w/takes/a"), PathBuf::from("w/takes/b"));
        let mut rows = PoiseRows::default();
        rows.want(&a, &key(0), || Some(key(0)));
        rows.want(&b, &key(0), || Some(key(0)));
        assert_eq!(rows.of(&a), Some(&PoiseRow::Reading));
        assert!(rows.asked_under(Path::new("w")) && !rows.being_read(&a));
        assert_eq!(rows.left().count(), 2);
        let (dir, k) = rows.next().unwrap();
        assert_eq!((&dir, &k), (&a, &key(0)));
        rows.start(dir, k, reader(Ok(Vec::new())), &ctx);
        assert!(rows.being_read(Path::new("w")));
        assert_eq!(rows.next(), None, "one at a time");
        settle(&mut rows);
        assert!(!rows.being_read(&a));
        assert_eq!(rows.of(&a), Some(&PoiseRow::Read(Ok(PoiseMeans::of(&[])))));
        rows.want(&a, &key(0), || Some(key(0)));
        assert_eq!(
            rows.next().map(|n| n.0),
            Some(b.clone()),
            "a isn't asked again"
        );
        assert_eq!(rows.next(), None);
    }

    /// Asked again at a new key while being read, the take's old read is
    /// dropped as it lands and it is read again at the new one; a read
    /// that fails or panics says why.
    #[test]
    fn a_read_at_an_old_key_is_dropped_and_a_failure_says_why() {
        let ctx = egui::Context::default();
        let a = PathBuf::from("a");
        let mut rows = PoiseRows::default();
        rows.want(&a, &key(0), || Some(key(0)));
        let (dir, k) = rows.next().unwrap();
        rows.want(&a, &key(1), || Some(key(1)));
        rows.start(dir, k, reader(Ok(Vec::new())), &ctx);
        settle(&mut rows);
        assert_eq!(rows.of(&a), Some(&PoiseRow::Reading), "dropped");
        let (dir, k) = rows.next().expect("asked again");
        assert_eq!(k, key(1));
        rows.start(dir, k, reader(Err("no sound".into())), &ctx);
        settle(&mut rows);
        assert_eq!(rows.of(&a), Some(&PoiseRow::Read(Err("no sound".into()))));
        rows.want(&a, &key(2), || Some(key(2)));
        let (dir, k) = rows.next().unwrap();
        rows.start(dir, k, Box::new(|| panic!("boom")), &ctx);
        settle(&mut rows);
        assert!(
            matches!(rows.of(&a), Some(PoiseRow::Read(Err(e))) if e.contains("stopped")),
            "{:?}",
            rows.of(&a)
        );
        rows.want(&a, &key(3), || Some(key(3)));
        let (dir, k) = rows.next().unwrap();
        rows.refused(&dir, &k, "unreadable".into());
        assert_eq!(rows.of(&a), Some(&PoiseRow::Read(Err("unreadable".into()))));
    }

    /// Asked again at the same library revision, a take's key isn't
    /// worked out again; at a new revision (a scan, say) whose key is the
    /// same (the take and its settings files as they were), it isn't
    /// read again.
    #[test]
    fn a_scan_that_changes_nothing_a_row_reads_reads_nothing() {
        let a = PathBuf::from("a");
        let mut rows = PoiseRows::default();
        rows.want(&a, &key(0), || Some(key(0)));
        let _ = rows.next().unwrap();
        rows.land(&a, &key(0), PoiseRow::Read(Ok(PoiseMeans::of(&[]))));
        rows.want(&a, &key(0), || panic!("worked out again"));
        rows.want(&a, &key(1), || Some(key(0)));
        assert_eq!(rows.next(), None, "same key: not read again");
        assert!(matches!(rows.of(&a), Some(PoiseRow::Read(Ok(_)))));
        rows.want(&a, &key(2), || Some(key(2)));
        assert_eq!(rows.next().map(|n| n.1), Some(key(2)), "a new key: read");
    }
}
