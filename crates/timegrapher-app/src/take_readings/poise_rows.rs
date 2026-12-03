//! A Dynamic Poise Test's row in the Watches list (#2010): its stops read
//! again from the take, one take at a time on a thread of its own, and
//! the row given the figures of the pane's Average row for them (the
//! table's [`guided::table`] of [`guided::Kind::Poise`], core
//! `session::sourced_indices_over` on the upright stops), as a Positions
//! Test's row gives its Mean. The stops are read by the one reading of a
//! take's stops the pane shows when the take is opened, so the row and
//! the pane can't differ.

use crate::guided;
use eframe::egui;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use timegrapher_core::library::ReadingsRevision;
use timegrapher_core::session::Reading;

/// The row's Rate (s/d), Amplitude (°) and Beat Error (ms) figures.
pub type Figures = [Option<f64>; 3];

/// What a Dynamic Poise row's read gave: how many upright positions
/// were measured (each once, however often it was read; core
/// `poise::point` says which give a point), and the Average row's figures
/// over them.
#[derive(Debug, Clone, PartialEq)]
pub struct PoiseMeans {
    pub stops: usize,
    pub figures: Figures,
}

impl PoiseMeans {
    /// The Average row the pane shows for the take's `readings`, its
    /// upright stops read for 10 s or more.
    pub fn of(readings: &[Reading]) -> PoiseMeans {
        let t = guided::table(readings, guided::Kind::Poise);
        let mut measured = Vec::new();
        for r in readings {
            let point = timegrapher_core::poise::point(r.position, &r.measurement);
            if point.is_some() && !measured.contains(&r.position) {
                measured.push(r.position);
            }
        }
        PoiseMeans {
            stops: measured.len(),
            figures: [t.mean_rate, t.mean_amplitude, t.mean_beat_error],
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
}

/// Everything a row's read reads beside the take's own files: the
/// library's [`ReadingsRevision`] (a scan, the clock corrections, the
/// user's calibres), and what the Bench gives where the take's session
/// file doesn't: its beat rate, its lift angle (as bits) and whether the
/// lift is known. Any of them changed, the take is read again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PoiseKey {
    pub at: ReadingsRevision,
    pub bph: Option<u32>,
    pub lift_bits: u64,
    pub lift_known: bool,
}

/// What reads a take's upright stops, on the thread of its own.
pub type Reader = Box<dyn FnOnce() -> Result<Vec<Reading>, String> + Send>;

/// A take read: its folder, the key it was asked at, and what it gave.
type Done = (PathBuf, PoiseKey, Result<PoiseMeans, String>);

/// The Dynamic Poise rows, each read once per [`PoiseKey`].
#[derive(Default)]
pub struct PoiseRows {
    known: HashMap<PathBuf, (PoiseKey, PoiseRow)>,
    /// The takes asked for and not yet being read, in the order asked.
    waiting: VecDeque<PathBuf>,
    /// The take being read now, and the key it is read at: its sound is
    /// open until its answer is in.
    reading: Option<(PathBuf, PoiseKey)>,
    channel: Option<(mpsc::Sender<Done>, mpsc::Receiver<Done>)>,
}

impl PoiseRows {
    /// Ask for the row of the take in `dir` at `key`, unless asked at it
    /// already. A take read before keeps its figures on show until it is
    /// read again.
    pub fn want(&mut self, dir: &Path, key: &PoiseKey) {
        if self.known.get(dir).is_some_and(|(k, _)| k == key) {
            return;
        }
        let now = match self.known.remove(dir).map(|(_, r)| r) {
            Some(r @ PoiseRow::Read(Ok(_))) => r,
            _ => PoiseRow::Reading,
        };
        self.known.insert(dir.to_path_buf(), (key.clone(), now));
        if !self.waiting.iter().any(|d| d == dir) {
            self.waiting.push_back(dir.to_path_buf());
        }
    }

    /// The take to read next, with the key it was asked at, when none is
    /// being read: taken off the queue, to go to [`Self::start`].
    pub fn next(&mut self) -> Option<(PathBuf, PoiseKey)> {
        if self.reading.is_some() {
            return None;
        }
        let dir = self.waiting.pop_front()?;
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
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
                .unwrap_or_else(|_| Err("its read stopped before it finished".into()))
                .map(|r| PoiseMeans::of(&r));
            let _ = tx.send((dir, key, read));
            ctx.request_repaint();
        });
    }

    /// The take in `dir` couldn't be started: why, at `key`.
    pub fn refused(&mut self, dir: &Path, key: &PoiseKey, why: String) {
        self.land(dir, key, Err(why));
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
    fn land(&mut self, dir: &Path, key: &PoiseKey, read: Result<PoiseMeans, String>) {
        if let Some((k, row)) = self.known.get_mut(dir) {
            if k == key {
                *row = PoiseRow::Read(read);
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
            bph: Some(28_800 + scan),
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
        Box::new(move || r)
    }

    /// A take asked for waits, is read one at a time, holds its folder
    /// while read, and lands; asked again at the same key it isn't read
    /// again.
    #[test]
    fn a_take_is_read_once_per_key_one_at_a_time() {
        let ctx = egui::Context::default();
        let (a, b) = (PathBuf::from("w/takes/a"), PathBuf::from("w/takes/b"));
        let mut rows = PoiseRows::default();
        rows.want(&a, &key(0));
        rows.want(&b, &key(0));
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
        assert_eq!(
            rows.of(&a),
            Some(&PoiseRow::Read(Ok(PoiseMeans {
                stops: 0,
                figures: [None; 3]
            })))
        );
        rows.want(&a, &key(0));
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
        rows.want(&a, &key(0));
        let (dir, k) = rows.next().unwrap();
        rows.want(&a, &key(1));
        rows.start(dir, k, reader(Ok(Vec::new())), &ctx);
        settle(&mut rows);
        assert_eq!(rows.of(&a), Some(&PoiseRow::Reading), "dropped");
        let (dir, k) = rows.next().expect("asked again");
        assert_eq!(k, key(1));
        rows.start(dir, k, reader(Err("no sound".into())), &ctx);
        settle(&mut rows);
        assert_eq!(rows.of(&a), Some(&PoiseRow::Read(Err("no sound".into()))));
        rows.want(&a, &key(2));
        let (dir, k) = rows.next().unwrap();
        rows.start(dir, k, Box::new(|| panic!("boom")), &ctx);
        settle(&mut rows);
        assert!(
            matches!(rows.of(&a), Some(PoiseRow::Read(Err(e))) if e.contains("stopped")),
            "{:?}",
            rows.of(&a)
        );
        rows.want(&a, &key(3));
        let (dir, k) = rows.next().unwrap();
        rows.refused(&dir, &k, "unreadable".into());
        assert_eq!(rows.of(&a), Some(&PoiseRow::Read(Err("unreadable".into()))));
    }
}
