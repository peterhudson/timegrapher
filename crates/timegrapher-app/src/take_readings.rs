//! The takes' own readings the Watches list shows, worked out by core's
//! `library::reading` on threads of their own, each asked again when the
//! library's [`ReadingsRevision`] changes (#2410).

use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
pub mod poise_rows;

use poise_rows::{PoiseKey, PoiseRows};
use timegrapher_core::library::{Reading, ReadingsRevision, Take};

/// Where the Watches list is with a take's own reading (core
/// `library::reading`).
#[derive(Debug, Clone, PartialEq)]
pub enum TakeReading {
    /// Being worked out.
    Reading,
    /// Worked out, or why it couldn't be.
    Read(Result<Reading, String>),
}

/// The takes' own readings the Watches list shows, each worked out once
/// by core's `library::reading`, as `timegrapher watches` gives them. They
/// are worked out one take at a time on a thread of their own, as the
/// first read of a long take reads its whole sound (about a minute for
/// 9 h); a reading already kept comes back at once.
#[derive(Default)]
pub struct TakeReadings {
    /// Each take asked for, by its folder, with the library's
    /// [`ReadingsRevision`] when asked: at a new one (the library read
    /// again, a clock correction or calibre changed) it is asked again,
    /// and core says whether what its reading reads has changed.
    known: HashMap<PathBuf, (ReadingsRevision, TakeReading)>,
    /// The takes asked for whose answer to the last ask hasn't come in:
    /// one asked again keeps its old figures on show meanwhile, so it
    /// isn't told by its [`TakeReading`] alone.
    pending: HashSet<PathBuf>,
    work: Option<Work>,
    /// The takes being read now, whose sound is open: they can't be
    /// moved, renamed or deleted until done (Windows refuses to).
    now: Now,
    /// How many second reading threads run ([`ReaderOn`]).
    readers: Readers,
    /// Held while the Watches folder moves: nothing more is asked of the
    /// reading thread, so it doesn't open old-folder takes as they are
    /// copied (#2645). What isn't asked now is asked once the move ends.
    held: bool,
    /// The Dynamic Poise Tests' rows, their stops read again (#2010):
    /// held, waited for and counted with the readings.
    poise: PoiseRows,
}

/// Why a take asked for has no reading when the reading threads stop
/// before answering it (a take's reading that panicked, say).
const STOPPED: &str = "its reading stopped before it finished";

/// The reading threads, while they run: every ask is sent to the first,
/// which answers a kept reading at once and queues the rest for the
/// second.
struct Work {
    tx: mpsc::Sender<Job>,
    rx: mpsc::Receiver<Done>,
    queue: Arc<Queue>,
}

/// What waits for the second reading thread, which reads one take at a
/// time.
#[derive(Default)]
struct Queue {
    jobs: Mutex<Waiting>,
    more: Condvar,
}

#[derive(Default)]
struct Waiting {
    readings: VecDeque<Job>,
    /// The folder of the watch on show, whose readings go first (#4271).
    shown: PathBuf,
    /// The thread that sends to it, or the one that reads from it, has
    /// gone.
    closed: bool,
}

impl Queue {
    /// Put `job` in, unless the queue is closed; whether it went in.
    fn push(&self, job: Job) -> bool {
        let mut w = self.jobs.lock().unwrap();
        if w.closed {
            return false;
        }
        // Asked again while it still waits (the library read again as
        // Settings opens, say): read once, at the newer revision, where it
        // waited, so it fills in as it is read rather than after every take
        // is read twice (#2658).
        match w.readings.iter_mut().find(|(d, _)| *d == job.0) {
            Some(waiting) => waiting.1 = job.1,
            None => w.readings.push_back(job),
        }
        self.more.notify_one();
        true
    }

    /// The next job: the first reading waiting of the watch on show, else
    /// the first of any ([`next_of`]); waits for one, and `None` once the
    /// queue is closed.
    fn next(&self) -> Option<Job> {
        let mut guard = self.jobs.lock().unwrap();
        loop {
            let w = &mut *guard;
            if w.closed {
                return None;
            }
            if let Some(job) = next_of(&mut w.readings, &w.shown, |(d, _)| d) {
                return Some(job);
            }
            guard = self.more.wait(guard).unwrap();
        }
    }

    /// Whether it is closed: one of the reading threads has ended (a
    /// reading that panicked, say).
    fn closed(&self) -> bool {
        self.jobs.lock().map_or(true, |w| w.closed)
    }

    /// The takes waiting for the reading thread.
    fn waiting(&self) -> HashSet<PathBuf> {
        let w = self.jobs.lock().unwrap();
        w.readings.iter().map(|(d, _)| d.clone()).collect()
    }

    /// Close it: nothing more goes in, and the reading thread ends.
    fn close(&self) {
        self.jobs.lock().unwrap().closed = true;
        self.more.notify_all();
    }
}

/// Take the next to read off `waiting`: the first in the folder `shown`,
/// that of the watch on show, else the first (#4271).
fn next_of<T>(waiting: &mut VecDeque<T>, shown: &Path, dir: impl Fn(&T) -> &PathBuf) -> Option<T> {
    let first = waiting.iter().position(|t| dir(t).starts_with(shown));
    waiting.remove(first.unwrap_or(0))
}

/// Closes the queue when the thread holding it ends, a panic included, so
/// the other thread ends too and the pair is started again next time.
struct CloseOnEnd(Arc<Queue>);

impl Drop for CloseOnEnd {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Counts a second thread in [`Readers`] from its start until it ends, a
/// panic included.
struct ReaderOn(Readers);

impl ReaderOn {
    fn new(readers: &Readers) -> ReaderOn {
        readers.fetch_add(1, Ordering::SeqCst);
        ReaderOn(readers.clone())
    }
}

impl Drop for ReaderOn {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A take the second thread reads, held in `now` until the reading ends,
/// a panic included, so Move Watches… waits while its sound is open and
/// not after. Threads started again after a stop share `now`, so each
/// lets go of its own take only, and an old thread's take stays held
/// while a newer one's ends (#2664).
struct ReadingNow {
    now: Now,
    dir: PathBuf,
}

impl ReadingNow {
    fn new(now: &Now, dir: &Path) -> ReadingNow {
        now.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(dir.to_path_buf());
        ReadingNow {
            now: now.clone(),
            dir: dir.to_path_buf(),
        }
    }
}

impl Drop for ReadingNow {
    fn drop(&mut self) {
        let mut now = self.now.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = now.iter().position(|d| *d == self.dir) {
            now.swap_remove(i);
        }
    }
}

/// What the reading thread is asked: a take's folder to read, with the
/// revision it was asked at.
type Job = (PathBuf, ReadingsRevision);

/// What the reading thread did: a take's folder with the revision it was
/// asked at, and its reading or why it couldn't be worked out.
type Done = (PathBuf, ReadingsRevision, Result<Reading, String>);

impl TakeReadings {
    /// Ask for the reading of the take in `dir` at the library's
    /// revision `at`, unless it is already asked for at that one; `ctx`
    /// is drawn again as each comes in.
    pub fn want(&mut self, dir: &Path, at: &ReadingsRevision, ctx: &egui::Context) {
        if self.held {
            return;
        }
        if self.known.get(dir).is_some_and(|(r, _)| r == at) {
            return;
        }
        if self.send((dir.to_path_buf(), at.clone()), ctx) {
            // A take read before keeps its figures on show until it is read
            // again (at once, when what the reading reads hasn't changed).
            let was = self.known.remove(dir).map(|(_, r)| r);
            let now = match was {
                Some(r @ TakeReading::Read(Ok(_))) => r,
                _ => TakeReading::Reading,
            };
            self.known.insert(dir.to_path_buf(), (at.clone(), now));
            self.pending.insert(dir.to_path_buf());
        }
    }

    /// Say the watch in the folder `watch` is the one on show: its takes
    /// waiting to be read go ahead of every other's, which wait (#4271).
    pub fn show(&mut self, watch: &Path) {
        self.poise.show(watch);
        // No threads yet, and nothing waits.
        if let Some(w) = &self.work {
            w.queue.jobs.lock().unwrap().shown = watch.to_path_buf();
        }
    }

    /// Send `job` to the reading threads, started first if need be;
    /// whether it was sent. A thread that has gone is started again next
    /// time.
    fn send(&mut self, job: Job, ctx: &egui::Context) -> bool {
        let work = self
            .work
            .get_or_insert_with(|| start(ctx, self.now.clone(), &self.readers));
        let sent = work.tx.send(job).is_ok();
        if !sent {
            // Gone before its answers came in: as when `poll` finds it gone
            // (Felix 114 on #2662).
            self.stopped();
        }
        sent
    }

    /// Take in the readings worked out since last time.
    pub fn poll(&mut self) {
        self.poise.poll();
        let Some(Work { rx, queue, .. }) = &self.work else {
            return;
        };
        // Read before the answers: one sent before it closed is still
        // taken in. The first thread keeps its sender while it waits for
        // an ask, so a closed queue is the second one gone (Vernon 135).
        let closed = queue.closed();
        let mut done = Vec::new();
        let gone = loop {
            match rx.try_recv() {
                Ok(d) => done.push(d),
                Err(mpsc::TryRecvError::Empty) => break false,
                Err(mpsc::TryRecvError::Disconnected) => break true,
            }
        };
        for (dir, at, r) in done {
            self.take_in(&dir, &at, r);
        }
        if gone || closed {
            self.stopped();
        }
    }

    /// The reading threads have gone without answering every ask: each
    /// take still waiting says why it has no reading, rather than wait for
    /// ever, and no take is held as asked for or being read, so Move
    /// Watches… isn't refused for good (#2645). The next ask starts them
    /// again. The takes being read are let go here only once no second
    /// thread runs: while one does (the first gone alone) it may still
    /// have a take's sound open, and lets it go itself when it is done
    /// ([`ReadingNow`], #2664).
    fn stopped(&mut self) {
        self.work = None;
        let reading = self.readers.load(Ordering::SeqCst) > 0;
        for d in self.pending.drain() {
            if let Some((_, s)) = self.known.get_mut(&d) {
                if !matches!(s, TakeReading::Read(Ok(_))) {
                    *s = TakeReading::Read(Err(STOPPED.into()));
                }
            }
        }
        if let (false, Ok(mut now)) = (reading, self.now.lock()) {
            now.clear();
        }
    }

    /// Hold the reading thread (`true`) while the Watches folder moves, or
    /// let it go on (`false`). An ask made while it is held does nothing, so
    /// the Watches list asks it again after.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    /// Whether a take in `dir`, or the folder itself, is being read now or
    /// waits to be: asked for and its answer not yet in, a Dynamic Poise
    /// row's included. Move Watches… waits for
    /// every one, not only the take being read at that moment (#2645).
    pub fn asked_under(&self, dir: &Path) -> bool {
        self.pending.iter().any(|p| p.starts_with(dir))
            || self.being_read(dir)
            || self.poise.asked_under(dir)
    }

    /// Take in the reading of the take in `dir` asked for at `at`: kept
    /// only while the take is still asked for at that revision. One asked
    /// for before the take was asked again (its session file edited
    /// meanwhile, say) is dropped, as the newer answer follows it.
    fn take_in(&mut self, dir: &Path, at: &ReadingsRevision, r: Result<Reading, String>) {
        if let Some((asked, s)) = self.known.get_mut(dir) {
            if asked == at {
                *s = TakeReading::Read(r);
                self.pending.remove(dir);
            }
        }
    }

    /// Where the reading of the take in `dir` is, if it was asked for.
    pub fn of(&self, dir: &Path) -> Option<&TakeReading> {
        self.known.get(dir).map(|(_, r)| r)
    }

    /// The reading of the take in `dir`, once worked out.
    pub fn reading(&self, dir: &Path) -> Option<&Reading> {
        match self.of(dir) {
            Some(TakeReading::Read(Ok(r))) => Some(r),
            _ => None,
        }
    }

    /// Whether the take in `dir`, or one inside it, is being read now.
    pub fn being_read(&self, dir: &Path) -> bool {
        self.now.lock().unwrap().iter().any(|p| p.starts_with(dir)) || self.poise.being_read(dir)
    }

    /// The Dynamic Poise Tests' rows, as far as they are read (#2010).
    pub fn poise(&self) -> &PoiseRows {
        &self.poise
    }

    /// Ask for the row of the guided test's take in `dir`
    /// ([`PoiseRows::want`]), unless held while the Watches folder moves.
    pub fn want_poise(
        &mut self,
        dir: &Path,
        asked: &PoiseKey,
        key: impl FnOnce() -> Option<PoiseKey>,
    ) {
        if !self.held {
            self.poise.want(dir, asked, key);
        }
    }

    /// The Dynamic Poise take to read next, when none is being read and
    /// the readings aren't held; its read goes to [`Self::poise_mut`].
    pub fn poise_next(&mut self) -> Option<(PathBuf, PoiseKey)> {
        if self.held {
            return None;
        }
        self.poise.next()
    }

    /// The Dynamic Poise rows, to start or refuse a read.
    pub fn poise_mut(&mut self) -> &mut PoiseRows {
        &mut self.poise
    }

    /// Say the take in `dir` waits to be read: asked for, not answered.
    #[cfg(test)]
    pub fn set_waiting(&mut self, dir: PathBuf) {
        self.pending.insert(dir);
    }

    /// How many takes are left to read from their sound, the one being
    /// read now with them, each once though asked again as it is read; none once the reading
    /// thread has nothing to do. A reading kept from before comes back at
    /// once, so it is never counted, and the status bar doesn't flash
    /// for it (#2637).
    pub fn left(&self) -> usize {
        let mut takes = self
            .work
            .as_ref()
            .map_or_else(HashSet::new, |w| w.queue.waiting());
        takes.extend(self.now.lock().unwrap().iter().cloned());
        takes.extend(self.poise.left().cloned());
        takes.len()
    }

    /// Say the take in `dir` is being read now, or none.
    #[cfg(test)]
    pub fn set_now(&self, dir: Option<PathBuf>) {
        *self.now.lock().unwrap() = dir.into_iter().collect();
    }

    /// What holds the take being read: a test that locks it holds the
    /// reading thread at the start of its next take.
    #[cfg(test)]
    pub fn now(&self) -> Now {
        self.now.clone()
    }

    /// Whether the take in `dir` waits for the reading thread.
    #[cfg(test)]
    pub fn waits(&self, dir: &Path) -> bool {
        self.work
            .as_ref()
            .is_some_and(|w| w.queue.waiting().contains(dir))
    }

    /// The take the reading thread would read next, taken off its queue.
    #[cfg(test)]
    pub fn take_next(&self) -> Option<PathBuf> {
        self.work.as_ref()?.queue.next().map(|(d, _)| d)
    }

    /// Wait until the answer to every ask is in, a take asked again
    /// included.
    #[cfg(test)]
    pub fn wait(&mut self) {
        for _ in 0..1200 {
            self.poll();
            if self.pending.is_empty() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("the takes' readings never came in");
    }

    /// Whether the take's figures come from its own reading: not a test's,
    /// whose figures are its Mean row or hour by hour.
    pub fn read_for(t: &Take, dir: &Path) -> bool {
        !t.is_power_reserve() && t.test(dir).is_none()
    }

    #[cfg(test)]
    pub fn known(takes: impl IntoIterator<Item = (PathBuf, TakeReading)>) -> TakeReadings {
        TakeReadings {
            known: takes
                .into_iter()
                .map(|(d, r)| (d, (ReadingsRevision::default(), r)))
                .collect(),
            ..Default::default()
        }
    }
}

/// Start the reading threads; `ctx` is drawn again as each answer comes
/// in, and `now` holds the take being read.
fn start(ctx: &egui::Context, now: Now, readers: &Readers) -> Work {
    let (tx, jobs) = mpsc::channel::<Job>();
    let (done, rx) = mpsc::channel();
    let queue = Arc::new(Queue::default());
    // A take whose reading is kept is answered on a thread of its own, at
    // once, not left blank behind a take still being read.
    let (kept_done, kept_ctx, to_read) = (done.clone(), ctx.clone(), queue.clone());
    std::thread::spawn(move || {
        let _end = CloseOnEnd(to_read.clone());
        for (dir, at) in jobs {
            let sent = match timegrapher_core::library::kept_reading(&dir) {
                Some(r) => kept_done.send((dir, at, Ok(r))).is_ok(),
                None => to_read.push((dir, at)),
            };
            if !sent {
                break;
            }
            kept_ctx.request_repaint();
        }
    });
    // Said before it starts, so a stop in between can't miss it.
    let (ctx, reads, on) = (ctx.clone(), queue.clone(), ReaderOn::new(readers));
    std::thread::spawn(move || {
        let _end = CloseOnEnd(reads.clone());
        let _on = on;
        while let Some((dir, at)) = reads.next() {
            let reading = ReadingNow::new(&now, &dir);
            let r = timegrapher_core::library::reading(&dir);
            drop(reading);
            if done.send((dir, at, r)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    Work { tx, rx, queue }
}

/// The takes being read now: one, or more while a second thread stopped
/// with the first still reads.
pub(crate) type Now = Arc<Mutex<Vec<PathBuf>>>;

/// How many second threads run.
type Readers = Arc<AtomicUsize>;

/// A take in `dir` with 120 s of silence at `sample_rate`, a clock log
/// 50 ppm off over it, and an end rate of 3.5 s/d.
#[cfg(test)]
pub(crate) fn clock_take(dir: &Path, sample_rate: u32) {
    use timegrapher_core::take::{MANIFEST, RECORD};
    std::fs::create_dir_all(dir).unwrap();
    let audio = timegrapher_core::audio::Audio {
        samples: vec![0.0; sample_rate as usize * 120],
        sample_rate,
    };
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    let mut log = String::from("unix_s,frames\n");
    for k in 0..13 {
        let audio_s = 10.0 * k as f64;
        log += &format!(
            "{:.6},{}\n",
            1_700_000_000.0 + audio_s * (1.0 + 50e-6),
            (audio_s * sample_rate as f64) as u64
        );
    }
    std::fs::write(dir.join("clock.csv"), log).unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "bph = 28800\n\n[[recording]]\nfile = '.'\nposition = 'DU'\nclock = 'clock.csv'\n",
    )
    .unwrap();
    std::fs::write(dir.join(RECORD), r#"{"result":{"rate_s_per_day":3.5}}"#).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::library::Library;

    /// A library in a folder of its own, for its readings revisions.
    fn library(name: &str) -> (Library, PathBuf) {
        let base = std::env::temp_dir().join(format!("tg-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let lib = Library::create(&base.join("Timegrapher Data")).unwrap();
        (lib, base)
    }
    /// A take's reading is worked out on its own thread: asked for, it is
    /// being read, then read, or why not; asked again at the same
    /// revision it isn't read again, and after the library is read again
    /// it is.
    #[test]
    fn a_takes_reading_is_worked_out_on_its_own_thread() {
        let (mut lib, base) = library("no-take");
        let dir = base.join("no take");
        let one = lib.readings_revision();
        assert_eq!(lib.readings_revision(), one, "nothing changed");
        lib.scan();
        let two = lib.readings_revision();
        assert_ne!(two, one, "read again");
        let ctx = egui::Context::default();
        let mut x = TakeReadings::default();
        assert_eq!(x.of(&dir), None);
        x.want(&dir, &one, &ctx);
        assert_eq!(x.of(&dir), Some(&TakeReading::Reading));
        let read = |x: &mut TakeReadings| {
            for _ in 0..500 {
                x.poll();
                if let Some(TakeReading::Read(r)) = x.of(&dir) {
                    return r.clone();
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("never read");
        };
        // No take there: why not, in core's words.
        let why = read(&mut x).unwrap_err();
        assert!(why.contains("session.toml"), "{why}");
        assert_eq!(x.reading(&dir), None);
        x.want(&dir, &one, &ctx);
        assert!(matches!(x.of(&dir), Some(TakeReading::Read(Err(_)))));
        x.want(&dir, &two, &ctx);
        assert_eq!(x.of(&dir), Some(&TakeReading::Reading));
        read(&mut x).unwrap_err();
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A take whose reading is kept comes back while another take is still
    /// being read, not after it.
    #[test]
    fn a_kept_reading_comes_back_while_another_take_is_read() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let base = std::env::temp_dir().join(format!("tg-app-kept-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let kept = base.join("kept");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(
            kept.join(timegrapher_core::take::MANIFEST),
            "bph = 28800\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
        )
        .unwrap();
        let audio = generate(
            &SynthConfig {
                duration_s: 20.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        timegrapher_core::audio::write_wav(&kept.join("audio-001.wav"), &audio).unwrap();
        let want = timegrapher_core::library::reading(&kept).unwrap();
        let at = ReadingsRevision::default();
        let ctx = egui::Context::default();
        let mut x = TakeReadings::default();
        // Hold the reading thread at the start of its first take.
        let held = x.now.clone();
        let guard = held.lock().unwrap();
        let slow = base.join("slow");
        x.want(&slow, &at, &ctx);
        // Kept again just before it is asked for, in case another test's
        // reading rewrote the readings file meanwhile.
        assert_eq!(timegrapher_core::library::reading(&kept).unwrap(), want);
        x.want(&kept, &at, &ctx);
        for _ in 0..500 {
            x.poll();
            if x.reading(&kept).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(x.reading(&kept), Some(&want));
        assert_eq!(x.of(&slow), Some(&TakeReading::Reading));
        drop(guard);
        x.wait();
        assert!(matches!(x.of(&slow), Some(TakeReading::Read(Err(_)))));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// What is left to read counts the takes waiting for the reading
    /// thread and the take being read now, each once however often it was
    /// asked; with nothing to do there is none, and every take asked for
    /// once read leaves none (#2637, Hugh 74).
    #[test]
    fn left_counts_the_takes_waiting_and_the_take_being_read() {
        let mut x = TakeReadings::default();
        assert_eq!(x.left(), 0, "never asked");
        let (tx, _jobs) = mpsc::channel();
        let (_done, rx) = mpsc::channel();
        let queue = Arc::new(Queue::default());
        let at = ReadingsRevision::default();
        let (t, c) = (PathBuf::from("t"), PathBuf::from("c"));
        assert!(queue.push((t.clone(), at.clone())));
        x.work = Some(Work { tx, rx, queue });
        let queue = &x.work.as_ref().unwrap().queue;
        assert!(queue.push((t.clone(), at.clone())));
        assert_eq!(x.left(), 1, "the same take asked twice");
        x.set_now(Some(PathBuf::from("now")));
        assert_eq!(x.left(), 2, "and another take being read");
        assert!(queue.push((c, at.clone())));
        assert_eq!(x.left(), 3);
        x.set_now(Some(t));
        assert_eq!(x.left(), 2, "the take being read is asked again too");
        x.work = None;
        assert_eq!(x.left(), 1, "the take being read");
        x.set_now(None);
        assert_eq!(x.left(), 0);
        // On the reading threads: once every take asked for is read, none.
        let ctx = egui::Context::default();
        let mut x = TakeReadings::default();
        for d in ["a", "b", "c"] {
            x.want(
                &PathBuf::from(d).join("no take"),
                &ReadingsRevision::default(),
                &ctx,
            );
        }
        x.wait();
        assert_eq!(x.left(), 0);
    }

    /// Dropping the takes' readings closes the queue, so the reading
    /// thread waiting on it ends.
    #[test]
    fn dropping_the_readings_ends_the_reading_thread() {
        let ctx = egui::Context::default();
        let mut x = TakeReadings::default();
        x.want(
            &PathBuf::from("no take"),
            &ReadingsRevision::default(),
            &ctx,
        );
        x.wait();
        let q = x.work.as_ref().unwrap().queue.clone();
        assert!(!q.jobs.lock().unwrap().closed);
        drop(x);
        for _ in 0..500 {
            if q.jobs.lock().unwrap().closed {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the queue was never closed");
    }

    /// A thread holding the queue that panics closes it, so the other
    /// thread ends and the pair is started again on the next ask.
    #[test]
    fn a_thread_that_panics_closes_the_queue() {
        let q = Arc::new(Queue::default());
        let held = q.clone();
        let r = std::thread::spawn(move || {
            let _end = CloseOnEnd(held);
            panic!("a reading went wrong");
        })
        .join();
        assert!(r.is_err());
        assert!(q.jobs.lock().unwrap().closed);
        assert!(q.next().is_none());
        assert!(!q.push((PathBuf::from("a"), ReadingsRevision::default())));
    }

    /// A reading asked for at an earlier revision, coming in after the
    /// take was asked again, is dropped: the row waits for the answer
    /// to the newer ask, then shows it (#2410).
    #[test]
    fn a_reading_asked_for_before_the_take_was_asked_again_is_dropped() {
        let (mut lib, base) = library("superseded");
        let dir = base.join("take");
        let old = lib.readings_revision();
        lib.scan();
        let new = lib.readings_revision();
        let at = |deg| Reading {
            amplitude_deg: Some(deg),
            ..Default::default()
        };
        let mut x = TakeReadings::known([(dir.clone(), TakeReading::Reading)]);
        x.known.get_mut(&dir).unwrap().0 = new.clone();
        x.take_in(&dir, &old, Ok(at(271.98)));
        assert_eq!(x.of(&dir), Some(&TakeReading::Reading));
        x.take_in(&dir, &new, Ok(at(257.15)));
        assert_eq!(x.reading(&dir), Some(&at(257.15)));
        // Nor is a take never asked for given one.
        x.take_in(&base.join("other"), &new, Ok(at(250.0)));
        assert_eq!(x.of(&base.join("other")), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Reading threads that have gone without answering leave no take
    /// asked for or being read, so Move Watches… isn't refused for good;
    /// each take still waiting says why it has no reading, and one read
    /// before keeps its figures (#2645).
    #[test]
    fn reading_threads_that_stop_hold_no_take() {
        let base = PathBuf::from("Timegrapher Data");
        let (waiting, kept) = (base.join("a"), base.join("b"));
        let mut x = TakeReadings::known([
            (waiting.clone(), TakeReading::Reading),
            (kept.clone(), TakeReading::Read(Ok(Reading::default()))),
        ]);
        x.pending.extend([waiting.clone(), kept.clone()]);
        x.set_now(Some(waiting.clone()));
        let (tx, _jobs) = mpsc::channel();
        let (done, rx) = mpsc::channel();
        drop(done);
        x.work = Some(Work {
            tx,
            rx,
            queue: Arc::default(),
        });
        assert!(x.asked_under(&base));
        x.poll();
        assert!(!x.asked_under(&base) && !x.being_read(&base));
        assert!(x.work.is_none(), "started again next time");
        assert_eq!(
            x.of(&waiting),
            Some(&TakeReading::Read(Err(STOPPED.into())))
        );
        assert_eq!(x.reading(&kept), Some(&Reading::default()));
    }

    /// A send that finds the reading threads gone also lets go of every
    /// take still waiting, so Move Watches… isn't refused for good when a
    /// want in the same frame finds them gone before `poll` does (Felix
    /// 114 on #2662).
    #[test]
    fn a_send_that_finds_the_threads_gone_holds_no_take() {
        let base = PathBuf::from("Timegrapher Data");
        let waiting = base.join("a");
        let mut x = TakeReadings::known([(waiting.clone(), TakeReading::Reading)]);
        x.pending.insert(waiting.clone());
        x.set_now(Some(waiting.clone()));
        let (tx, jobs) = mpsc::channel();
        drop(jobs);
        let (_done, rx) = mpsc::channel();
        x.work = Some(Work {
            tx,
            rx,
            queue: Arc::default(),
        });
        assert!(x.asked_under(&base));
        let sent = x.send(
            (base.join("b"), ReadingsRevision::default()),
            &egui::Context::default(),
        );
        assert!(!sent);
        assert!(!x.asked_under(&base) && !x.being_read(&base));
        assert_eq!(
            x.of(&waiting),
            Some(&TakeReading::Read(Err(STOPPED.into())))
        );
    }

    /// A reading that panics closes the queue as its thread ends
    /// (`CloseOnEnd`), while the first thread, waiting for an ask, keeps
    /// its sender: `poll` lets go of every take waiting then, with nothing
    /// new asked, not only once a later ask finds the threads gone
    /// (Vernon 135 on #2662).
    #[test]
    fn a_reading_thread_that_ends_holds_no_take() {
        let base = PathBuf::from("Timegrapher Data");
        let waiting = base.join("a");
        let ctx = egui::Context::default();
        let mut x = TakeReadings::known([(waiting.clone(), TakeReading::Reading)]);
        x.pending.insert(waiting.clone());
        x.work = Some(start(&ctx, x.now.clone(), &x.readers));
        x.poll();
        assert!(x.asked_under(&base), "the threads still run");
        // What a panic on the second thread does as it ends.
        x.work.as_ref().unwrap().queue.close();
        x.poll();
        assert!(!x.asked_under(&base));
        assert!(x.work.is_none(), "started again next time");
        assert_eq!(
            x.of(&waiting),
            Some(&TakeReading::Read(Err(STOPPED.into())))
        );
    }

    /// Held while the Watches folder moves, a reading asked for is not sent
    /// to the reading thread; let go, it is (Vernon 135 on #2662).
    #[test]
    fn a_reading_asked_while_held_waits_for_the_move() {
        let dir = PathBuf::from("Timegrapher Data").join("a");
        let (at, ctx) = (ReadingsRevision::default(), egui::Context::default());
        let mut x = TakeReadings::default();
        x.hold(true);
        x.want(&dir, &at, &ctx);
        assert!(!x.asked_under(&dir));
        assert!(x.work.is_none(), "nothing sent");
        x.hold(false);
        x.want(&dir, &at, &ctx);
        assert!(x.asked_under(&dir));
    }

    /// The takes' readings waiting on the reading thread, in order, with
    /// the revision each was asked at.
    fn queued(x: &TakeReadings) -> Vec<(PathBuf, ReadingsRevision)> {
        let w = x.work.as_ref().unwrap().queue.jobs.lock().unwrap();
        w.readings.iter().cloned().collect()
    }

    /// Wait until the readings waiting on the reading thread are `want`,
    /// in order: a count alone could pass on the way there (Trevor 151).
    fn wait_queued(x: &TakeReadings, want: &[(PathBuf, ReadingsRevision)]) {
        for _ in 0..500 {
            if queued(x) == want {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(queued(x), want);
    }

    /// A take asked again while it still waits to be read (the library is
    /// read again as Settings opens) is read once, at the newer revision,
    /// where it waited: not queued again behind every take, each read
    /// twice and none filled in until the first round is done (#2658).
    #[test]
    fn a_take_asked_again_while_it_waits_is_read_once() {
        let (mut lib, base) = library("asked-again-waiting");
        let one = lib.readings_revision();
        lib.scan();
        let two = lib.readings_revision();
        let (a, b, c) = (base.join("a"), base.join("b"), base.join("c"));
        let ctx = egui::Context::default();
        let mut x = TakeReadings::default();
        // Hold the reading thread at the start of its first take, a.
        let held = x.now();
        let guard = held.lock().unwrap();
        for d in [&a, &b, &c] {
            x.want(d, &one, &ctx);
        }
        wait_queued(&x, &[(b.clone(), one.clone()), (c.clone(), one.clone())]);
        // Settings opens: the library is read again, and every take asked
        // for again.
        for d in [&a, &b, &c] {
            x.want(d, &two, &ctx);
        }
        // a, being read, is read again after; b and c wait where they were.
        wait_queued(
            &x,
            &[
                (b.clone(), two.clone()),
                (c.clone(), two.clone()),
                (a.clone(), two.clone()),
            ],
        );
        drop(guard);
        x.wait();
        for d in [&a, &b, &c] {
            assert!(matches!(x.of(d), Some(TakeReading::Read(Err(_)))), "{d:?}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A reading asked again while it waits in the queue takes the newer
    /// revision in its place; another take's goes at the end.
    #[test]
    fn the_queue_keeps_one_job_per_take() {
        let (mut lib, base) = library("queue-one-per-take");
        let one = lib.readings_revision();
        lib.scan();
        let two = lib.readings_revision();
        let (a, b) = (PathBuf::from("a"), PathBuf::from("b"));
        let q = Queue::default();
        assert!(q.push((a.clone(), one.clone())));
        assert!(q.push((b.clone(), one.clone())));
        assert!(q.push((a.clone(), two.clone())));
        let w = q.jobs.lock().unwrap();
        let got: Vec<_> = w.readings.iter().cloned().collect();
        assert_eq!(got, [(a, two), (b, one)]);
        drop(w);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The first reading thread gone alone (a kept reading that
    /// panicked, say) closes the queue while the second still reads a
    /// take: that take stays held, so Move Watches… waits until its sound
    /// is closed, even while threads started again since read and finish
    /// another take, and is let go as its reading ends (#2664).
    #[test]
    fn a_take_still_being_read_is_held_until_its_reading_ends() {
        let base = PathBuf::from("Timegrapher Data");
        let (read, waiting, later) = (base.join("a"), base.join("b"), base.join("c"));
        let mut x = TakeReadings::known([
            (read.clone(), TakeReading::Reading),
            (waiting.clone(), TakeReading::Reading),
        ]);
        x.pending.extend([read.clone(), waiting.clone()]);
        let on = ReaderOn::new(&x.readers);
        let reading = ReadingNow::new(&x.now, &read);
        let queue = Arc::<Queue>::default();
        queue.close();
        let (tx, _jobs) = mpsc::channel();
        let (_done, rx) = mpsc::channel();
        x.work = Some(Work { tx, rx, queue });
        x.poll();
        assert!(x.work.is_none(), "started again next time");
        assert_eq!(
            x.of(&waiting),
            Some(&TakeReading::Read(Err(STOPPED.into())))
        );
        assert!(x.being_read(&read) && x.asked_under(&base), "still open");
        // Started again: the newer thread's take ends first.
        let again = ReaderOn::new(&x.readers);
        let newer = ReadingNow::new(&x.now, &later);
        drop(newer);
        drop(again);
        assert!(x.being_read(&read), "the old take still held");
        assert!(!x.being_read(&later));
        drop(reading);
        assert!(!x.asked_under(&base), "let go as it ends");
        drop(on);
        assert_eq!(x.readers.load(Ordering::SeqCst), 0);
    }

    /// A second thread that ends, a panic included, lets go of its take
    /// and counts itself out, so a later stop lets go of every take held
    /// (#2664).
    #[test]
    fn a_reading_thread_that_panics_lets_go_of_its_take() {
        let mut x = TakeReadings::default();
        let (now, readers) = (x.now.clone(), x.readers.clone());
        let r = std::thread::spawn(move || {
            let _on = ReaderOn::new(&readers);
            let _reading = ReadingNow::new(&now, Path::new("a"));
            panic!("a reading went wrong");
        })
        .join();
        assert!(r.is_err());
        assert!(x.now.lock().unwrap().is_empty(), "let go on a panic");
        assert_eq!(x.readers.load(Ordering::SeqCst), 0, "counted out");
        x.set_now(Some(PathBuf::from("b")));
        x.stopped();
        assert!(!x.being_read(Path::new("b")), "none runs: let go");
    }

    /// Each reading lets go of its own take only, in either order, and
    /// of one copy when two read the same take.
    #[test]
    fn a_reading_lets_go_of_its_own_take_only() {
        let now = Now::default();
        let held = |now: &Now| now.lock().unwrap().clone();
        let (a, b) = (PathBuf::from("a"), PathBuf::from("b"));
        let old = ReadingNow::new(&now, &a);
        let new = ReadingNow::new(&now, &b);
        drop(old);
        assert_eq!(held(&now), std::slice::from_ref(&b));
        drop(new);
        assert!(held(&now).is_empty());
        let old = ReadingNow::new(&now, &a);
        let new = ReadingNow::new(&now, &b);
        drop(new);
        assert_eq!(held(&now), std::slice::from_ref(&a));
        let same = ReadingNow::new(&now, &a);
        drop(old);
        assert_eq!(held(&now), std::slice::from_ref(&a));
        drop(same);
        assert!(held(&now).is_empty());
    }

    /// The second thread `start` runs is counted from before it starts
    /// until it ends, so a stop while it runs can't let go of a take whose
    /// sound it has open (#2664).
    #[test]
    fn the_second_reading_thread_is_counted_while_it_runs() {
        let x = TakeReadings::default();
        let work = start(&egui::Context::default(), x.now.clone(), &x.readers);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(x.readers.load(Ordering::SeqCst), 1, "waiting for a job");
        drop(work);
        for _ in 0..400 {
            if x.readers.load(Ordering::SeqCst) == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("still counted after it ended");
    }
}
