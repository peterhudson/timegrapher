//! Keeping a take as its analysis alone: from its sound read again once
//! it is recorded ([`AnalysisSave`]), or as it records, its sound read as
//! it comes and never written (#1514): a Power Reserve Test with Analysis
//! Only picked. Its analysis is kept on the disk as it goes
//! ([`timegrapher_core::checkpoint`]), and written as the take when the
//! test ends.

use super::*;
use timegrapher_core::analysis_take::{self, Stored};
use timegrapher_core::keeper::{Checkpoints, KeepAs, Keeper};
use timegrapher_core::recorder::NamedFiles;

/// The session being kept as its analysis alone
/// ([`timegrapher_core::analysis_take`]): its sound read again in the
/// background, then the new take written.
pub(super) struct AnalysisSave {
    pub(super) rx: std::sync::mpsc::Receiver<Result<PathBuf, String>>,
    /// Seconds of sound read so far, over both readings of it.
    pub(super) progress: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub(super) cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The take's length, seconds.
    pub(super) total_s: f64,
}

impl Drop for AnalysisSave {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        // Cancelled just as it finished: the folder it wrote, never
        // reported, goes, so Cancel leaves nothing written.
        if let Ok(Ok(dir)) = self.rx.try_recv() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// A take kept as its analysis alone as it records.
#[derive(Default)]
pub(super) struct Kept {
    /// The reading the sound goes to, while the take records.
    run: Option<Keeper>,
    /// Where its session file's mask ends, seconds, while the run's stand
    /// hasn't reached its first position ([`TimegrapherApp::kept_named`]).
    masked_to: Option<f64>,
    /// The last failure to keep the analysis on the disk that was said,
    /// so each is said once.
    said: Option<String>,
    /// The take being written, once the recording has ended, and the
    /// recording's folder.
    writing: Option<(std::sync::mpsc::Receiver<Written>, PathBuf)>,
    /// The take whose write failed, kept here and written again a minute
    /// after.
    unwritten: Option<(Unwritten, Instant)>,
}

/// Write `manifest` as the session file of the recording in `dir`, kept as
/// its analysis alone: saying it has no sound.
fn write_named(dir: &Path, mut manifest: Manifest) -> Result<(), String> {
    manifest.audio = Some(false);
    let text = toml::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    library::write_atomic(&dir.join(MANIFEST), text.as_bytes()).map_err(|e| e.to_string())
}

/// What a take kept as its analysis alone is written from, kept to write
/// it again when a write fails.
struct Unwritten {
    /// The folder it was recorded in, holding its analysis kept as it
    /// went: never the session's once a new one has begun.
    recording: PathBuf,
    stored: Box<Stored>,
    companions: NamedFiles,
    dest: PathBuf,
    total_s: f64,
    metadata: crate::session::MetadataSnapshot,
}

/// [`TimegrapherApp::kept_saving_under`]: a write under way (wherever it
/// goes), or one waiting to be tried again into `again`, under `root`.
pub(super) fn kept_under(writing: bool, again: Option<&Path>, root: &Path) -> bool {
    writing || again.is_some_and(|d| d.starts_with(root))
}

/// How a write went, with what it was written from.
type Written = (Result<PathBuf, String>, Option<Unwritten>);

/// What a write that ended without a word gives.
fn part_way() -> Written {
    (Err("it stopped part way".into()), None)
}

impl TimegrapherApp {
    /// Whether the take records into a reading of its own, its sound never
    /// written.
    pub(super) fn kept_running(&self) -> bool {
        self.bench.recording.kept_live.run.is_some()
    }

    /// Why the take's beat rate can't be changed: it is read at the rate it
    /// started with as its sound comes, and there is no sound to read again,
    /// while the test runs (#4021), once it is stopped, and on a take
    /// opened without its sound (Norm 262 on #4079). None for any other,
    /// and while one opens, its settings being put in place.
    pub(super) fn rate_kept(&self) -> Option<&'static str> {
        if self.bench.recording.opening {
            return None;
        }
        let none = match self.take_on_show() {
            Some(_) => self.bench.keeping.no_sound.is_some(),
            None => (self.bench.session.recorder.as_ref()).is_some_and(|r| !r.keeps_sound()),
        };
        match self.kept_running() && self.running() {
            true => Some(RATE_KEPT),
            false => none.then_some(RATE_READ),
        }
    }

    /// [`Self::rate_kept`], for `bph` picked: the rate Auto found can still
    /// be set, as the take is read the same with it (#4048).
    pub(super) fn rate_refused(&self, bph: Option<u32>) -> Option<&'static str> {
        let heard = (self.bench.recording.live.as_ref()).and_then(|l| l.bph());
        self.rate_kept()
            .filter(|_| bph != self.bench.take.bph && (bph.is_none() || bph != heard))
    }

    /// The hover of "Not saved" for a take kept as its analysis alone,
    /// which has no sound to keep (#3996): while it records, and while it
    /// is written, or waits to be written again. None for any other.
    pub(super) fn kept_hover(&self) -> Option<&'static str> {
        let k = &self.bench.recording.kept_live;
        // A new session may record while the last one's take is written.
        let here = self.bench.session.recorder.as_ref()?.dir();
        let writing = k.writing.as_ref().map(|w| w.1.as_path());
        let again = k.unwritten.as_ref().map(|u| u.0.recording.as_path());
        if k.run.is_some() {
            Some(
                "The test's analysis is kept as it goes, without its sound, and becomes a take \
                 when the test ends.",
            )
        } else if [writing, again].contains(&Some(here)) {
            Some(
                "The test's analysis, kept without its sound, is being written as a take. Keep \
                 the app open until it's saved.",
            )
        } else {
            None
        }
    }

    /// What a question about throwing the session away says it holds.
    pub(super) fn holds_word(&self) -> &'static str {
        match self.kept_hover() {
            Some(_) => "analysis",
            None => "sound",
        }
    }

    /// Record the session just started as its analysis alone: none of its
    /// sound written, all of it read as it comes, and the analysis kept on
    /// the disk every 10 minutes in the recording's folder. False, with
    /// why said, when it can't be: the sound is kept then.
    pub(super) fn start_kept(&mut self) -> bool {
        let manifest = self.take_manifest();
        // Read as the take will be opened: its beat rate and lift, and the
        // escape teeth its session file and calibre give (#1324); its beat
        // shape on the minute after settling.
        let cfg = self.entry_settings(&manifest).stream;
        let shapes = analysis_take::shape_stretches(&manifest, f64::INFINITY);
        let Some(r) = self.bench.session.recorder.as_mut() else {
            return false;
        };
        // Its session file goes in as it starts, saying it has no sound,
        // so a recording whose save never finishes is a take of its own,
        // opened to its last part (2c of #1514).
        let file = r.dir().join(MANIFEST);
        let named = write_named(r.dir(), manifest);
        let without = named.and_then(|()| r.without_sound().map_err(|e| e.to_string()));
        if let Err(e) = without {
            // Kept with its sound: no session file saying it has none
            // (Vernon).
            let _ = std::fs::remove_file(&file);
            self.error(format!(
                "The test can't keep its analysis alone ({e}): it keeps its sound."
            ));
            return false;
        }
        self.bench.recording.kept_live = Kept {
            run: Some(Keeper::start(KeepAs {
                sample_rate: r.info().sample_rate,
                bytes_per_frame: r.bytes_per_frame(),
                cfg,
                shapes,
                software: report::software(),
                checkpoints: Some(Checkpoints {
                    take: r.dir().to_path_buf(),
                    every_s: checkpoint_every_s(),
                }),
            })),
            ..Kept::default()
        };
        true
    }

    /// The session file of a take kept as it records, written again as its
    /// run has it now, for a crash to leave (#3890): in no position and
    /// masked while the stand hasn't reached the first one, in that one
    /// with the time before masked once it has.
    pub(super) fn kept_named(&mut self) {
        if !self.kept_running() {
            return;
        }
        let mut manifest = self.take_manifest();
        let masked_to = (self.reserve_first_turning())
            .then(|| self.heard_now().unwrap_or(0.0) + timegrapher_core::recorder::MASKED_AHEAD_S);
        if let Some(to) = masked_to {
            for e in &mut manifest.recordings {
                e.masked = vec![[0.0, to]];
            }
        }
        self.bench.recording.kept_live.masked_to = masked_to;
        let dir = (self.bench.session.recorder.as_ref()).map(|r| r.dir().to_path_buf());
        if let Some(Err(e)) = dir.map(|d| write_named(&d, manifest)) {
            self.session_write_failed(&e);
        }
    }

    /// Follow the take kept as it records: say once when its analysis
    /// can't be kept on the disk, take in its write once done, and write
    /// it again a minute after a write failed.
    pub(super) fn kept_follow(&mut self) {
        if let Some(k) = &self.bench.recording.kept_live.run {
            let failed = k.checkpointed().failed;
            if failed != self.bench.recording.kept_live.said {
                if let Some(e) = &failed {
                    let m = format!(
                        "The test's analysis couldn't be kept on the disk as it goes ({e}). \
                         The test carries on, and its take is still kept when it ends."
                    );
                    applog::error(&m);
                    self.say(m, true);
                }
                self.bench.recording.kept_live.said = failed;
            }
        }
        // The sound heard before the stand arrives never passes its mask.
        let masked_to = self.bench.recording.kept_live.masked_to;
        if masked_to.is_some_and(|to| {
            self.heard_now()
                .is_some_and(|t| t > to - 0.5 * timegrapher_core::recorder::MASKED_AHEAD_S)
        }) {
            self.kept_named();
        }
        self.kept_written();
        let again = self
            .bench
            .recording
            .kept_live
            .unwritten
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= STREAM_RETRY);
        if again {
            self.write_kept_again();
        }
    }

    /// How long until a failed write is tried again, for the window to
    /// draw then on its own.
    pub(super) fn kept_retry_in(&self) -> Option<std::time::Duration> {
        let (_, at) = self.bench.recording.kept_live.unwritten.as_ref()?;
        Some(STREAM_RETRY.saturating_sub(at.elapsed()))
    }

    /// The ended test's take, kept as its analysis alone in a new folder
    /// `dest`: its analysis finished, and the take written beside the
    /// recording's other files on a thread of its own.
    pub(super) fn save_kept(&mut self, dest: PathBuf) {
        let Some(keeper) = self.bench.recording.kept_live.run.take() else {
            return;
        };
        let prepared = self.kept_companions();
        let metadata = self.bench.session.metadata_snapshot(self.save_metadata());
        let total_s = self
            .bench
            .session
            .recorder
            .as_ref()
            .map_or(0.0, |r| r.duration_s());
        let Some(recording) = self
            .bench
            .session
            .recorder
            .as_ref()
            .map(|r| r.dir().to_path_buf())
        else {
            return;
        };
        let companions = match prepared {
            Ok(c) => c,
            Err(e) => {
                // No take without its session file and results: the
                // analysis kept as it went stays in the recording's folder.
                drop(keeper);
                return self.error(format!(
                    "The test's take couldn't be kept ({e}). Its analysis, up to its last save \
                     at most 10 minutes before the end, is kept in {}.",
                    recording.display()
                ));
            }
        };
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.saving = true;
        }
        let at = recording.clone();
        self.write_kept(
            at,
            Box::new(move || {
                let stored = keeper.finish().map_err(|e| e.to_string())?;
                Ok(Unwritten {
                    recording,
                    stored: Box::new(stored),
                    companions,
                    dest,
                    total_s,
                    metadata,
                })
            }),
        );
    }

    /// Every file of the recording but its sound, as the take keeps them:
    /// its session file saying it has no sound, and the test's results.
    fn kept_companions(&mut self) -> Result<NamedFiles, String> {
        self.reserve_read_now();
        let mut manifest = self.take_manifest();
        manifest.audio = Some(false);
        let result = self
            .reading()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| format!("Couldn't prepare the saved reading: {e}"))?;
        let text = toml::to_string_pretty(&manifest)
            .map_err(|e| format!("Couldn't prepare {MANIFEST}: {e}"))?;
        let kept = self.results_files()?;
        let mut required = vec![(MANIFEST, text.as_bytes())];
        required.extend(kept.iter().map(|(n, b)| (*n, b.as_slice())));
        let calibre = self.bench.take.calibre.clone();
        let r = self
            .bench
            .session
            .recorder
            .as_mut()
            .ok_or("the recording is gone")?;
        let (_, files) = r
            .analysis_copy_files(&calibre, result.as_ref(), &required)
            .map_err(|e| e.to_string())?;
        Ok(files)
    }

    /// Whether the session's test has ended and its analysis isn't written
    /// yet: no take holds it, and there is no sound to save in its place.
    pub(super) fn kept_waits(&self) -> bool {
        let k = &self.bench.recording.kept_live;
        k.run.is_some() && !self.running()
            || (k.writing.iter()).any(|(_, dir)| self.is_recording(dir))
            || (k.unwritten.iter()).any(|(u, _)| self.is_recording(&u.recording))
    }

    /// A run that keeps its analysis alone ends, if under way, as Stop Test
    /// ends it, and its take goes in its watch, or in Unsorted Takes with
    /// none picked. Returns whether there was one to end or to place.
    pub(super) fn kept_run_ends(&mut self) -> bool {
        let runs = self.kept_running() && self.running();
        if runs {
            self.stop_listening();
        }
        let asked = self.kept_running() && self.bench.test.test_keep.take().is_some();
        if asked {
            self.save_reserve();
        }
        runs || asked
    }

    /// Save, while [`Self::kept_waits`]: the write that failed is tried
    /// again now, or the one refused is started.
    pub(super) fn write_kept_again(&mut self) {
        if let Some((u, _)) = self.bench.recording.kept_live.unwritten.take() {
            let at = u.recording.clone();
            self.write_kept(at, Box::new(move || Ok(u)));
        } else if self.kept_running() {
            // Under the ask where it goes, Save answers it.
            self.bench.test.test_keep = None;
            self.save_reserve();
        } else {
            self.kept_writing_busy();
        }
    }

    /// The take a stopped session with no sound of its own was kept in:
    /// none once it was listened on after, as no save holds what was heard
    /// then (Felix 89 on #4065).
    pub(super) fn kept_without_sound(&self) -> Option<PathBuf> {
        let s = &self.bench.session;
        let whole = !self.running() && s.unsaved_s() <= 0.0;
        let none = whole && (s.recorder.as_ref()).is_some_and(|r| !r.keeps_sound());
        s.saved_to().filter(|_| none).map(Path::to_path_buf)
    }

    /// Save Again on a session kept in `take` as its analysis alone: what
    /// was changed since goes into its files, its analysis left as it is
    /// (#4047). There is no sound to copy.
    pub(super) fn save_kept_changes(&mut self, take: &Path) {
        if self.moving_refuses(take) {
            return;
        }
        let metadata = self.bench.session.metadata_snapshot(self.save_metadata());
        self.note_settings();
        self.keep_stand_notes();
        let saved = (self.only_reads(take))
            .map_or_else(|| self.kept_companions(), Err)
            .and_then(|files| analysis_take::save_changes(take, &files));
        if let Err(e) = saved {
            return self.error(format!("Saving the changes failed: {e}"));
        }
        let secs = (self.bench.session.recorder.as_ref()).map_or(0.0, |r| r.duration_s());
        self.done_msg(format!("Saved the changes in {}", take.display()));
        self.run_after_save_command(take);
        (self.bench.session).mark_saved(secs, take.to_path_buf(), metadata);
        self.scan_library();
    }

    /// Write the take `from` gives, on a thread of its own.
    fn write_kept(
        &mut self,
        recording: PathBuf,
        from: Box<dyn FnOnce() -> Result<Unwritten, String> + Send>,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let written = match from() {
                Ok(u) => match analysis_take::save(&u.dest, &u.companions, &u.stored) {
                    Ok(dir) => (Ok(dir), Some(u)),
                    Err(e) => (Err(e.to_string()), Some(u)),
                },
                Err(e) => (Err(e), None),
            };
            let _ = tx.send(written);
        });
        self.bench.recording.kept_live.writing = Some((rx, recording));
    }

    /// The take written, once it is: the session saved there, and the
    /// analysis kept on the disk as it went let go; or, when it couldn't
    /// be, kept to write again.
    fn kept_written(&mut self) {
        let Some((rx, recording)) = &self.bench.recording.kept_live.writing else {
            return;
        };
        let written = match rx.try_recv() {
            Ok(w) => w,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => part_way(),
        };
        let recording = recording.clone();
        self.bench.recording.kept_live.writing = None;
        self.kept_written_as(&recording, written);
    }

    /// Wait for a take kept as its analysis alone being written, if there
    /// is one: its bench goes next ([`Self::bench_exit`]). Whether it is
    /// still unwritten, a write that failed being tried again.
    pub(super) fn wait_for_kept(&mut self) -> bool {
        if let Some((rx, recording)) = self.bench.recording.kept_live.writing.take() {
            let written = rx.recv().unwrap_or_else(|_| part_way());
            self.kept_written_as(&recording, written);
        }
        let k = &self.bench.recording.kept_live;
        k.run.is_some() || k.unwritten.is_some()
    }

    fn kept_written_as(&mut self, recording: &Path, written: Written) {
        match written {
            (Ok(dir), Some(u)) => {
                self.done_msg(format!(
                    "Kept {} of analysis in {} ({}), without the sound.",
                    length_text(u.total_s),
                    dir.display(),
                    size_text(folder_size(&dir))
                ));
                self.kept_in_place(u, dir);
                self.scan_library();
            }
            (Err(e), Some(u)) => {
                self.error(format!(
                    "The test's take couldn't be written in {} ({e}). Its analysis is held in \
                     the app and written again in a minute: keep the app open until it's kept.",
                    u.dest.display()
                ));
                self.bench.recording.kept_live.unwritten = Some((u, Instant::now()));
            }
            (r, None) => {
                let e = r.err().unwrap_or_default();
                self.error(format!(
                    "The test's analysis couldn't be finished ({e}). What was kept as it \
                     went is in {}.",
                    recording.display()
                ));
                if self.is_recording(recording) {
                    if let Some(t) = self.bench.test.reserve.as_mut() {
                        t.saving = false;
                    }
                }
            }
        }
    }
}

impl TimegrapherApp {
    /// Whether `dir` is the folder the session records into now.
    fn is_recording(&self, dir: &Path) -> bool {
        self.bench
            .session
            .recorder
            .as_ref()
            .is_some_and(|r| r.dir() == dir)
    }

    /// The take written from `u` in `dir`: the session saved there while it
    /// is still the one recorded in `u`'s folder, and that folder's
    /// analysis kept as it went let go; the whole folder, once a new
    /// session has left it behind for its parts.
    fn kept_in_place(&mut self, u: Unwritten, dir: PathBuf) {
        if !self.is_recording(&u.recording) {
            self.left_note_to(&u.recording, &dir);
            // Already gone when it held no parts yet.
            let gone = std::fs::remove_dir_all(&u.recording);
            if let (Err(e), true) = (gone, u.recording.exists()) {
                applog::warn(&format!("the recording kept for its analysis stays: {e}"));
            }
            return;
        }
        self.note_saved_in(&dir);
        self.bench
            .session
            .mark_saved(u.total_s, dir.clone(), u.metadata);
        if let Err(e) = timegrapher_core::checkpoint::remove(&u.recording) {
            applog::warn(&format!("the analysis kept as it went stays: {e}"));
        }
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.saving = false;
            t.saved = Some(dir);
        }
        // Read again while it was written: on its take's own clock (#4534).
        self.reserve_write_owed();
    }

    /// The take being written, not said to be until `go` is let go.
    #[cfg(test)]
    pub(super) fn hold_kept_write(&mut self, go: std::sync::mpsc::Receiver<()>) {
        let writing = self.bench.recording.kept_live.writing.as_mut();
        let rx = &mut writing.expect("a take being written").0;
        let (tx, held) = std::sync::mpsc::channel();
        let written = std::mem::replace(rx, held);
        std::thread::spawn(move || {
            let _ = go.recv();
            let _ = tx.send(written.recv().unwrap());
        });
    }

    /// A failed write tried again at the next follow, as a minute on.
    #[cfg(test)]
    pub(super) fn kept_write_now(&mut self) {
        if let Some((_, at)) = self.bench.recording.kept_live.unwritten.as_mut() {
            *at -= STREAM_RETRY;
        }
    }

    /// Whether a take kept as its analysis alone is being written, or
    /// waits to be written again into `root`: Move Watches… waits for it
    /// (#2718).
    pub(super) fn kept_saving_under(&self, root: &Path) -> bool {
        let k = &self.bench.recording.kept_live;
        let again = k.unwritten.as_ref().map(|(u, _)| u.dest.as_path());
        kept_under(k.writing.is_some(), again, root)
    }

    /// A take kept as its analysis alone whose write failed, to be
    /// written again into `dest`, for a test: an empty analysis.
    #[cfg(test)]
    pub(super) fn kept_unwritten_to(&mut self, dest: &Path) {
        let log = timegrapher_core::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: 0.0,
            bph: 28_800,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: vec![],
            amplitude_windows: vec![],
            clipped_beats: vec![],
            clipped_samples: 0,
            jumps: vec![],
            sided: vec![],
            by_count: vec![],
            snippets: vec![],
            sound_answers: Vec::new(),
        };
        let cfg = timegrapher_core::stream::StreamConfig::default();
        let stored = analysis_take::from_log(log, &cfg, 2, serde_json::Value::Null);
        let u = Unwritten {
            recording: dest.join("recording"),
            stored: Box::new(stored),
            companions: Vec::new(),
            dest: dest.to_path_buf(),
            total_s: 0.0,
            metadata: self.bench.session.metadata_snapshot(self.save_metadata()),
        };
        self.bench.recording.kept_live.unwritten = Some((u, Instant::now()));
    }

    /// A take kept as its analysis alone being written, for a test.
    #[cfg(test)]
    pub(super) fn kept_writing_of(&mut self, recording: &Path) {
        let rx = std::sync::mpsc::channel().1;
        self.bench.recording.kept_live.writing = Some((rx, recording.to_path_buf()));
    }

    /// Whether a take kept as its analysis alone is being written, for
    /// the window to draw until it is and show it saved.
    pub(super) fn kept_writing(&self) -> bool {
        self.bench.recording.kept_live.writing.is_some()
    }

    /// Whether a take kept as its analysis alone is being written: what
    /// would begin a new session waits until it is, and says so.
    pub(super) fn kept_writing_busy(&mut self) -> bool {
        if self.bench.recording.kept_live.writing.is_none() {
            return false;
        }
        self.info_msg("Writing the test's take: wait until it is kept.".into());
        true
    }
}

#[cfg(test)]
thread_local! {
    /// How often a test's analysis is kept on the disk, in place of every
    /// 10 minutes, so a short run is kept.
    pub(super) static EVERY_S: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

impl TimegrapherApp {
    /// Whether the take at `path` is in the Watches folder.
    pub(super) fn in_watches(&self, path: &Path) -> bool {
        (self.watches_root()).is_some_and(|root| library::not_already_in(path, &root).is_err())
    }

    /// Whether the take at `path` is a test kept in parts, its save never
    /// finished, not in Watches yet: there it is a take like any other
    /// (#3617).
    fn unsaved_parts(&self, path: &Path) -> bool {
        checkpoint::only(path) && !self.in_watches(path)
    }

    /// What the take at `path`, named `name`, kept as its analysis alone is
    /// called while open: an unsaved test kept in parts by its start, not
    /// its folder's name (Walter on #1806).
    pub(super) fn kept_label(&self, path: &Path, name: &str) -> String {
        if !self.unsaved_parts(path) {
            return format!("{name} (analysis only)");
        }
        let about = std::fs::read(path.join(timegrapher_core::take::RECORD))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        match super::unsaved::started_of(about.as_ref()) {
            Some(s) => format!("Unsaved Power Reserve Test, started {s}"),
            None => "Unsaved Power Reserve Test".to_string(),
        }
    }

    /// The name the status line gives the take: the folder it is saved in
    /// or was opened from, but an unsaved test kept in parts by its start
    /// ([`Self::kept_label`], Walter on #1807); none for a take neither saved
    /// nor opened.
    pub(super) fn take_name(&self) -> Option<String> {
        let file_name = |p: &Path| {
            p.file_name()
                .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into())
        };
        if let Some(to) = self.bench.session.saved_to() {
            return Some(file_name(to));
        }
        if !self.opened_recording() {
            return None;
        }
        let path = Path::new(&self.bench.keeping.opened_path);
        // Only a take kept as its analysis alone is looked in.
        Some(
            match self.bench.keeping.no_sound.is_some() && self.unsaved_parts(path) {
                true => self.kept_label(path, ""),
                false => file_name(path),
            },
        )
    }
}

/// The header of the take at `path` kept as its analysis alone, and for
/// one kept as its parts alone, its save never finished, what Open says
/// of it (2c of #1514, Hugh's and Norm's words): read to its last part,
/// any left out said, and that it wasn't saved, unless it is `in_watches`
/// (#3617). Why not, when it can't be read.
pub(super) fn kept_header(
    path: &Path,
    in_watches: bool,
) -> Result<(analysis_take::Header, Option<String>), String> {
    if checkpoint::only(path) {
        let r = checkpoint::read(path).map_err(|e| e.to_string())?;
        let header = r.stored.header;
        let stopped = match in_watches {
            true => "The app stopped while recording this take.",
            false => "This take wasn't saved: the app stopped while recording.",
        };
        let mut note = format!(
            "{stopped} It {}. The watch may have run on after that.",
            super::unsaved::recorded_text(header.duration_s)
        );
        if let Some(l) = r.left_out {
            note = format!("{note} {l}");
        }
        return Ok((header, Some(note)));
    }
    let header_file = path.join(analysis_take::DIR).join(analysis_take::HEADER);
    let header = std::fs::read_to_string(&header_file)
        .ok()
        .and_then(|t| serde_json::from_str::<analysis_take::Header>(&t).ok())
        .filter(|h| h.format == analysis_take::FORMAT);
    match header {
        Some(h) => Ok((h, None)),
        None => Err(match analysis_take::read(path) {
            Err(e) => e.to_string(),
            Ok(_) => format!("{} can't be read", header_file.display()),
        }),
    }
}

/// How often the analysis is kept on the disk as it goes.
fn checkpoint_every_s() -> f64 {
    #[cfg(test)]
    if let Some(s) = EVERY_S.with(std::cell::Cell::get) {
        return s;
    }
    timegrapher_core::checkpoint::EVERY_S
}

impl Kept {
    /// A break before the next block, for the reading's USB lines
    /// ([`Keeper::cut`]). A reading that has stopped says why at the next
    /// block.
    pub(super) fn cut(&self) {
        if let Some(k) = self.run.as_ref() {
            k.cut();
        }
    }
}

/// Keep block `b` in `session`'s recording: its sound written, and read
/// as it comes by `kept`'s reading when the take is kept as its analysis
/// alone, at `bph` where that is the beat rate the Bench holds and no
/// watch is heard in it yet.
pub(super) fn keep_block(
    session: &mut crate::session::Session,
    kept: &Kept,
    b: &timegrapher_core::capture::Block,
    bph: Option<u32>,
) -> Result<(), CaptureFailure> {
    // An error stops the queued sound being processed, and no later
    // input error replaces it.
    if let Some(r) = session.recorder.as_mut() {
        r.write(b)
            .map_err(|e| CaptureFailure::Recording(e.to_string()))?;
    }
    if let Some(k) = &kept.run {
        k.held(bph);
    }
    match &kept.run {
        Some(k) if !k.push(&b.samples) => Err(CaptureFailure::Recording(
            "the analysis of the sound stopped".into(),
        )),
        _ => Ok(()),
    }
}

impl TimegrapherApp {
    /// While the session is being kept as its analysis alone, say so and
    /// refuse what would throw its sound away or add to it.
    pub(super) fn analysis_save_busy(&mut self) -> bool {
        if self.bench.keeping.analysis_save.is_none() {
            return self.kept_writing_busy();
        }
        self.info_msg(
            "Keeping the analysis of this session: it is reading the session's sound and \
             writing its analysis, so wait until it is done, or press Cancel beside its \
             progress."
                .into(),
        );
        true
    }

    /// Whether the session can be kept as its analysis alone now: a
    /// microphone session with sound, not listening.
    pub(super) fn can_save_analysis(&self) -> bool {
        self.bench.session.allows(Action::Save)
            && !self.running()
            // The session on show goes once the next one's input opens
            // (#2726, Felix 136).
            && !self.opening_input()
            && self.bench.keeping.analysis_save.is_none()
            && self.bench.session.recorder.is_some()
    }

    /// Keep the session as its analysis alone, in a new folder inside one
    /// the user picks.
    pub(super) fn save_analysis_only(&mut self) {
        if self.refuse_faulted_recording() || self.refuse_hours_gone() || !self.can_save_analysis()
        {
            return;
        }
        let mut d = rfd::FileDialog::new()
            .set_title("Choose Where to Keep the Analysis (the Take Gets Its Own Folder Inside)");
        let start = self.save_start();
        if start.is_dir() {
            d = d.set_directory(&start);
        }
        self.pick(Picker::one(d, Pick::Folder, |a, parent| {
            if a.can_save_analysis() {
                a.start_analysis_save(&parent);
            }
        }));
    }

    /// Read the session's sound again for its analysis, in the background,
    /// then write it as a take with no sound inside `parent`.
    pub(super) fn start_analysis_save(&mut self, parent: &Path) {
        if self.run_waits() {
            return self.info_msg(format!(
                "{} Save its analysis once that is done.",
                dialogs::RUN_WAITS
            ));
        }
        if self.moving_refuses(parent) {
            return;
        }
        self.reserve_read_now();
        let mut manifest = self.take_manifest();
        manifest.audio = Some(false);
        let prepared = (|| -> Result<_, String> {
            let result = self
                .reading()
                .map(serde_json::to_value)
                .transpose()
                .map_err(|e| format!("Couldn't prepare the saved reading: {e}"))?;
            let text = toml::to_string_pretty(&manifest)
                .map_err(|e| format!("Couldn't prepare {MANIFEST}: {e}"))?;
            let kept = self.results_files()?;
            Ok((result, text, kept))
        })();
        let (result, text, kept) = match prepared {
            Ok(p) => p,
            Err(e) => return self.error(e),
        };
        self.note_settings();
        self.keep_stand_notes();
        let Some(r) = self.bench.session.recorder.as_mut() else {
            return;
        };
        let total_s = r.duration_s();
        let mut required = vec![(MANIFEST, text.as_bytes())];
        required.extend(kept.iter().map(|(n, b)| (*n, b.as_slice())));
        let (name, companions) =
            match r.analysis_copy_files(&self.bench.take.calibre, result.as_ref(), &required) {
                Ok(c) => c,
                Err(e) => return self.error(format!("Keeping the analysis failed: {e}")),
            };
        let files = r.segment_paths();
        let dest = parent.join(name);
        // Read as the take on show is read: its beat rate and lift, and
        // the escape teeth core gives its session file and calibre (#1324).
        let cfg = self.entry_settings(&manifest).stream;
        let shapes = timegrapher_core::analysis_take::shape_stretches(&manifest, total_s);
        let software = report::software();
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (p2, c2) = (progress.clone(), cancel.clone());
        std::thread::spawn(move || {
            let paths: Vec<&Path> = files.iter().map(|f| f.as_path()).collect();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let stored = timegrapher_core::analysis_take::measure(
                    &paths,
                    &cfg,
                    &shapes,
                    software,
                    |s| {
                        p2.store(s.to_bits(), std::sync::atomic::Ordering::Relaxed);
                        if c2.load(std::sync::atomic::Ordering::Relaxed) {
                            std::panic::resume_unwind(Box::new(Cancelled));
                        }
                    },
                )
                .map_err(|e| e.to_string())?;
                let cancelled = || c2.load(std::sync::atomic::Ordering::Relaxed);
                if cancelled() {
                    std::panic::resume_unwind(Box::new(Cancelled));
                }
                let dir = timegrapher_core::analysis_take::save(&dest, &companions, &stored)
                    .map_err(|e| e.to_string())?;
                // Cancelled while it was being written: the folder is this
                // job's own (the save refuses one already there), so it goes.
                if cancelled() {
                    let _ = std::fs::remove_dir_all(&dir);
                    std::panic::resume_unwind(Box::new(Cancelled));
                }
                Ok(dir)
            }));
            match r {
                Ok(r) => {
                    // No one left to tell (cancelled after its last check):
                    // the folder it wrote goes too.
                    if let Err(std::sync::mpsc::SendError(Ok(dir))) = tx.send(r) {
                        let _ = std::fs::remove_dir_all(dir);
                    }
                }
                Err(e) if e.is::<Cancelled>() => {}
                Err(e) => std::panic::resume_unwind(e),
            }
        });
        self.bench.keeping.save_dir = parent.display().to_string();
        self.bench.keeping.analysis_save = Some(AnalysisSave {
            rx,
            progress,
            cancel,
            total_s,
        });
    }

    /// The analysis being kept, once it is written.
    pub(super) fn poll_analysis_save(&mut self) {
        let Some(job) = &self.bench.keeping.analysis_save else {
            return;
        };
        let done = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("it stopped part way".into()),
        };
        let Some(job) = self.bench.keeping.analysis_save.take() else {
            return;
        };
        match done {
            Ok(dir) => {
                let size = folder_size(&dir);
                self.done_msg(format!(
                    "Kept the analysis of {} of sound in {}, without the sound ({}).",
                    length_text(job.total_s),
                    dir.display(),
                    size_text(size)
                ));
                // Read already, or being read from its sound, it stays so.
                let test = self.bench.test.guided.as_ref();
                if test.is_some_and(|t| {
                    use guided::SavedRead::{Failed, Pending};
                    matches!(t.saved_read, Pending | Failed(_))
                }) {
                    self.read_test_again(&dir, Streamed::No);
                }
                self.note_copied_to(&dir);
                self.bench.keeping.analysis_kept_to = Some((dir, job.total_s));
            }
            Err(e) => self.error(format!("Keeping the analysis failed: {e}")),
        }
    }
}
