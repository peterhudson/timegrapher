//! The library folder: finding it, reading it, and moving it.

use super::*;
use crate::watches::Recording;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use timegrapher_core::library::TAKE_OVER_EVERY;
use timegrapher_core::recorder;

/// Saved takes whose hours are still WAVs (saved before hours were kept
/// as FLAC, #503, or stopped before one was converted), kept as FLAC one
/// at a time on a thread of their own.
pub(super) struct WavKeep {
    /// How many takes are done, of `of`.
    done: Arc<AtomicUsize>,
    of: usize,
    /// When it is over: the hours converted, and the takes that couldn't
    /// be, each with why.
    rx: mpsc::Receiver<(usize, Vec<String>)>,
    /// The takes the Bench has in use ([`TimegrapherApp::takes_in_use`]),
    /// kept up to date each frame: their hours are left as WAVs for
    /// another time, so none is converted from under the analysis on show
    /// or the save into the take (#1988).
    open: Arc<Mutex<Vec<PathBuf>>>,
}

impl WavKeep {
    /// Whether take folder `dir` is a take in use, holds one, or lies
    /// in one (a session folder's take of one position, Trevor).
    fn is_open(open: &Mutex<Vec<PathBuf>>, dir: &Path) -> bool {
        open.lock().map_or(true, |o| {
            o.iter().any(|o| o.starts_with(dir) || dir.starts_with(o))
        })
    }
}

impl WavKeep {
    /// The status bar's fact while it works.
    pub(super) fn words(&self) -> String {
        let done = self.done.load(Ordering::Relaxed).min(self.of);
        format!("Keeping saved takes as FLAC: {done} of {}", self.of)
    }
}

/// Why Move Watches… waits while a take is recorded or saved into the
/// library.
const RECORDING_INSIDE: &str = "The Watches folder can't move while a take is being recorded \
     or saved into it. Stop the take if it's recording, let its save finish, then choose Move \
     Watches… again.";

/// Move Watches… while a take is copied into a watch, or a take's sound
/// removed, on a thread of its own: the old folder would be deleted under
/// it (Trevor on #2020).
const COPYING_INSIDE: &str = "The Watches folder can't move while a take is still being \
     copied in or having its sound removed. Wait for that to finish, then choose Move Watches… \
     again.";

/// Move Watches… while Save Report… writes its zip into the folder, or
/// reads a take in it, on a thread of its own: the zip could land after
/// the copy was checked, or be copied half written (#2754).
pub(super) const REPORT_INSIDE: &str = "The Watches folder can't move while a report is being \
     saved into it or from a take in it. Wait for the report to finish, then choose Move \
     Watches… again.";

/// Saving into the Watches folder while it is moved (#2718).
pub(super) const MOVING_NOW: &str =
    "Not saved while your watches are being moved. Try again once the move ends.";

/// Report a Problem's preview of a take in the Watches folder while it is
/// moved: its files are being copied, then removed (#2763).
pub(super) const MOVING_PREVIEW: &str = "The sound shows once your watches have finished moving.";

/// Move Watches… while a take's sound is open to be read for the Watches
/// list: on Windows its folder can't be renamed, so a move on the same
/// disk would turn into a full copy (#2576).
pub(super) const READING_INSIDE: &str = "The Watches folder can't move while takes in it are \
     being read for the Watches list. Wait for that to finish, then choose Move Watches… again.";

/// Move Watches… while a take in the folder is being read for the
/// Dynamic Poise test, for Compare With or a trial (Felix 132 on #2721).
pub(super) const POISE_READING_INSIDE: &str = "The Watches folder can't move while takes in it \
     are being read for the Dynamic Poise test. Wait for that to finish, then choose Move \
     Watches… again.";

/// Move Watches… while an opened test's results in the folder are being
/// read again (#3696).
pub(super) const TEST_READING_INSIDE: &str = "The Watches folder can't move while a take in it \
     is being read for the Positions Test. Wait for that to finish, then choose Move Watches… \
     again.";

/// Move Watches… while the take just stopped is being read from its saved
/// take in the folder (#3799).
pub(super) const STOP_READING_INSIDE: &str = "The Watches folder can't move while a take in it \
     is being analysed. Wait for that to finish, then choose Move Watches… again.";

/// Move Watches… while a plan run's takes in the folder are being read
/// for Open Run-Down (Felix 66 on #3295).
pub(super) const RUN_DOWN_READING_INSIDE: &str = "The Watches folder can't move while takes in \
     it are being read for the run-down. Wait for that to finish, then choose Move Watches… \
     again.";

/// Move Watches… while a take in the folder is being played: its sound
/// is open, as when it is read (#2644).
pub(super) const PLAYING_INSIDE: &str = "The Watches folder can't move while a take in it is \
     being played. Press Stop, then choose Move Watches… again.";

/// Move Watches… while saved takes are being kept as FLAC.
pub(super) const WAV_KEEP_WAIT: &str = "The Watches folder can't move while its saved takes are \
     being kept as FLAC. Wait for that to finish, then choose Move Watches… again.";

/// The status fact's hover.
pub(super) const WAV_KEEP_HINT: &str = "Takes saved before recordings were kept as FLAC, \
     or stopped before an hour was converted, are converted an hour at a time. Each hour is \
     checked sample for sample before its WAV is deleted, and a take being recorded is left \
     alone.";

impl TimegrapherApp {
    /// The library's folder: the one chosen, else `~/Timegrapher Data`.
    pub(super) fn library_root(&self) -> Option<PathBuf> {
        self.library_dir.clone().or_else(library::default_location)
    }

    /// Read the library afresh: none yet where the default folder holds no
    /// `library.toml`. A folder chosen in Settings held one when it was
    /// chosen ([`Self::use_library`]), so without one it isn't there, most
    /// likely with its drive (#4261).
    pub(super) fn read_library(&mut self) {
        let was = match &self.library {
            Ok(Some(l)) => Some(l.root.clone()),
            _ => None,
        };
        // Let go of this copy's own lock first, or the new one finds it
        // held and reads as another copy's.
        self.library = Ok(None);
        self.library = match self.library_root() {
            Some(root) if library::Library::is_library(&root) => {
                // Its scans leave a changed take's clock for later, read
                // on the reading thread (#2413).
                library::Library::open_with(&root, library::Clocks::Later).map(Some)
            }
            Some(root) if self.library_dir.is_some() => Err(library::not_there(&root)),
            _ => Ok(None),
        };
        // Another Watches folder: the old one's clocks waiting to be read
        // are dropped, so its readings don't wait behind them (#2593).
        let now = match &self.library {
            Ok(Some(l)) => Some(&l.root),
            _ => None,
        };
        if was.is_some() && was.as_ref() != now {
            self.watches_view.take_readings.drop_clocks();
        }
    }

    /// At start-up: keep as FLAC every saved hour in the library still kept
    /// as a WAV, on a thread of its own. Not when another copy of the app
    /// has the library: that copy does it.
    pub(super) fn keep_saved_wavs(&mut self) {
        let Ok(Some(lib)) = &self.library else { return };
        if lib.read_only.is_some() {
            return;
        }
        let mut dirs: Vec<PathBuf> = lib
            .watches
            .iter()
            .chain([&lib.unsorted])
            .flat_map(|e| e.takes.iter().map(|t| e.take_dir(t)))
            .flat_map(|d| recorder::holding_wav(&d))
            .collect();
        dirs.dedup();
        if dirs.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let done = Arc::new(AtomicUsize::new(0));
        let count = done.clone();
        let open = Arc::new(Mutex::new(self.takes_in_use()));
        let on_show = open.clone();
        self.wav_keep = Some(WavKeep {
            done,
            of: dirs.len(),
            rx,
            open,
        });
        std::thread::spawn(move || {
            let (mut hours, mut failed) = (0, Vec::new());
            for d in dirs {
                let stop = || WavKeep::is_open(&on_show, &d);
                match recorder::keep_saved_as_flac_unless(&d, &stop) {
                    Ok(n) => hours += n,
                    Err(e) => failed.push(e),
                }
                count.fetch_add(1, Ordering::Relaxed);
            }
            let _ = tx.send((hours, failed));
        });
    }

    /// Take in the end of [`Self::keep_saved_wavs`]: the library read again
    /// for its takes' sizes, and any take it couldn't convert logged and
    /// said.
    pub(super) fn poll_wav_keep(&mut self) {
        let Some(k) = &self.wav_keep else {
            return;
        };
        if let Ok(mut o) = k.open.lock() {
            *o = self.takes_in_use();
        }
        // A thread that died sends nothing: its end all the same, so the
        // status bar doesn't keep its count (Trevor).
        let (hours, failed) = match k.rx.try_recv() {
            Ok(end) => end,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => (
                0,
                vec!["the conversion stopped before it finished".to_string()],
            ),
        };
        self.wav_keep = None;
        let unit = if hours == 1 { "hour" } else { "hours" };
        applog::info(&format!("Kept {hours} saved {unit} as FLAC"));
        for e in &failed {
            applog::warn(&format!("Couldn't keep a saved hour as FLAC: {e}"));
        }
        if let Some(e) = failed.first() {
            let m = format!("Couldn't keep a saved hour as FLAC, so it stays a WAV: {e}");
            self.message = Some((m, true));
            self.message_from = None;
        }
        self.read_library();
    }

    /// Act on a button in Settings' Watches Folder section.
    pub(super) fn library_action(&mut self, act: settings_window::LibraryAction) {
        use settings_window::LibraryAction;
        self.library_move_failed = None;
        match act {
            LibraryAction::Show => {
                if let Some(root) = self.library_root() {
                    if let Err(e) = reveal(&root) {
                        self.error(format!("Couldn't open {}: {e}", root.display()));
                    }
                }
            }
            LibraryAction::Move => {
                let (Some(root), Ok(Some(_))) = (self.library_root(), &self.library) else {
                    return;
                };
                // Said under the button, not in the status bar behind
                // Settings' backdrop (#2640).
                self.bench.keeping.move_refused = self.move_wait(&root).is_some();
                if self.bench.keeping.move_refused {
                    return;
                }
                let mut d = rfd::FileDialog::new().set_title("Move the Library Into a Folder");
                if let Some(parent) = root.parent() {
                    d = d.set_directory(parent);
                }
                let name = root
                    .file_name()
                    .map_or_else(|| library::DEFAULT_NAME.into(), |n| n.to_owned());
                self.pick(Picker::one(d, Pick::Folder, move |a, parent| {
                    a.bench.keeping.library_move_ask = Some(parent.join(name));
                }));
            }
            LibraryAction::Choose => {
                let d = rfd::FileDialog::new()
                    .set_title("Choose a Watches Folder, or an Empty Folder for a New One");
                self.pick(Picker::one(d, Pick::Folder, Self::choose_library));
            }
            LibraryAction::UseDefault => self.use_library(None),
        }
    }

    /// Use the folder picked in Choose…'s dialog as the library, unless it
    /// holds files but no watches.
    fn choose_library(&mut self, dir: PathBuf) {
        let empty = std::fs::read_dir(&dir).map_or(true, |mut d| d.next().is_none());
        if !library::Library::is_library(&dir) && !empty {
            return self.error(format!(
                "{} holds files but no watches: choose a Watches folder, or an empty folder for a \
                 new one",
                dir.display()
            ));
        }
        self.use_library(Some(dir));
    }

    /// Use the library at `dir` (`None`: the default) from now on, made
    /// there now where a folder chosen has none yet: later, one without
    /// is a drive that isn't there ([`Self::read_library`]).
    pub(super) fn use_library(&mut self, dir: Option<PathBuf>) {
        // The default chosen by name is the default.
        self.library_dir = dir.filter(|d| Some(d) != library::default_location().as_ref());
        self.read_library();
        if (self.library_dir.as_deref()).is_some_and(|d| !library::Library::is_library(d)) {
            self.make_library();
        }
    }

    /// Make the library at its folder.
    pub(super) fn make_library(&mut self) {
        self.library = match self.library_root() {
            Some(root) => {
                library::Library::open_or_create_with(&root, library::Clocks::Later).map(Some)
            }
            None => Err("there is no folder for it: choose one in Settings".into()),
        };
    }

    /// Read the folder chosen in Settings again where it wasn't there, or
    /// no longer is: its drive may have come or gone since (#4261). Not
    /// while it is moved. Whether it was read.
    pub(super) fn look_for_library(&mut self) -> bool {
        let there = matches!(&self.library, Ok(Some(l)) if library::Library::is_library(&l.root));
        if there || self.library_dir.is_none() || self.library_moving.is_some() {
            return false;
        }
        let why = self.library.as_ref().err().cloned();
        self.read_library();
        // What was refused for it is no longer so.
        if self.library.is_ok() {
            self.message
                .take_if(|(m, _)| why.is_some_and(|w| m.contains(&w)));
        }
        true
    }

    /// The library to add to, looked for first, or why there is none.
    pub(super) fn library_to_add_to(&mut self) -> Result<&mut library::Library, String> {
        self.look_for_library();
        match &mut self.library {
            Ok(Some(l)) => Ok(l),
            Ok(None) => Err("There is no Watches folder.".into()),
            Err(e) => Err(format!("Your watches can't be read: {e}")),
        }
    }

    /// Read the Watches folder again when the window comes back to the
    /// front, so a take another program added while the app was open
    /// (`timegrapher watches add-take`, a sync) is listed without a
    /// restart. Its cache keeps this quick: only a take whose files
    /// changed is read again. The take the session was saved in is looked
    /// at again too. Then the clocks of takes its scans left for later.
    /// Not while the folder is moved: a scan would open the old folder's
    /// files while they are copied and then removed (Windows can't remove
    /// a file held open), and list a folder half removed. Unlocked for the
    /// move, it writes no cache there (#2664). The move's end reads the
    /// folder again either way.
    pub(super) fn reread_library_on_focus(&mut self, ctx: &egui::Context) {
        let back = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::WindowFocused(true)))
        }) && self.library_moving.is_none();
        if back {
            self.scan_library();
        }
        // Nor "Saved" for a take deleted meanwhile (#2052).
        if back {
            self.look_at_saved_copy();
        }
        self.read_clocks_later(ctx);
    }

    /// While another copy of the app has the Watches folder open, ask each
    /// [`TAKE_OVER_EVERY`] whether it has let go of it: this copy then
    /// takes the folder over (#3491), and keeps its saved WAVs as FLAC, as
    /// a launch does. A plan run there is left to the next launch: the
    /// other copy may only have turned to another folder, and still run it.
    pub(super) fn take_over_library(&mut self, ctx: &egui::Context) {
        let Ok(Some(l)) = &mut self.library else {
            return;
        };
        if !l.held_elsewhere() || self.library_moving.is_some() {
            return;
        }
        ctx.request_repaint_after(TAKE_OVER_EVERY);
        let asked = self.take_over_asked;
        if asked.is_some_and(|t| t.elapsed() < TAKE_OVER_EVERY) {
            return;
        }
        self.take_over_asked = Some(Instant::now());
        let why = l.read_only.clone();
        if !l.take_over() {
            return;
        }
        // What was refused for it ("Quick Listen can't keep its take: …")
        // is no longer so.
        self.message
            .take_if(|(m, _)| why.is_some_and(|w| m.contains(&w)));
        applog::info("The other copy let go of the Watches folder: this one can change it now");
        // What it saved in the takes open here shows here (#3999).
        for i in 0..self.bench_count() {
            self.with_bench(i, Self::show_marks_saved_elsewhere);
        }
        if self.wav_keep.is_none() {
            self.keep_saved_wavs();
        }
        ctx.request_repaint();
    }

    /// Read on the reading thread the clocks of the takes the library's
    /// scans left for later, so no frame waits on a take's sound (#2413);
    /// once they are read, the library is scanned again for their
    /// corrected end rates, quickly. A take being recorded waits until it
    /// stops, as its reading does.
    fn read_clocks_later(&mut self, ctx: &egui::Context) {
        self.read_clocks_but(&self.takes_writing(), ctx);
    }

    /// [`Self::read_clocks_later`], leaving out the takes in `writing`.
    /// No scan while the folder is moved, as on focus (#2664).
    fn read_clocks_but(&mut self, writing: &[Recording], ctx: &egui::Context) {
        let moving = self.library_moving.is_some();
        let x = &mut self.watches_view.take_readings;
        x.poll();
        let Ok(Some(l)) = &mut self.library else {
            return;
        };
        if x.clocks_read() && !moving {
            l.scan();
        }
        let unread: Vec<PathBuf> = l
            .clocks_unread()
            .iter()
            .filter(|d| !writing.iter().any(|r| r.take == **d))
            .cloned()
            .collect();
        x.want_clocks(&unread, ctx);
    }

    /// Move Library… asks first, saying what moves and where.
    pub(super) fn library_move_dialog(&mut self, ctx: &egui::Context) {
        let (Some(to), Some(from)) = (
            self.bench.keeping.library_move_ask.clone(),
            self.library_root(),
        ) else {
            return;
        };
        let what = match &self.library {
            Ok(Some(l)) => format!(
                "Its {} and their takes ({}) are moved there,",
                if l.watches.len() == 1 {
                    "1 watch".to_string()
                } else {
                    format!("{} watches", l.watches.len())
                },
                size_text(l.bytes())
            ),
            _ => "Everything in it is moved there,".to_string(),
        };
        let mut choice = None;
        let modal = theme::sheet(egui::Id::new("move library")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(
                RichText::new(format!("Move your watches to {}?", to.display()))
                    .font(theme::semibold(15.0)),
            );
            ui.add_space(4.0);
            ui.label(format!(
                "{what} and the app keeps them there from now on. Onto another disk they are \
                 copied, checked and only then removed from {}.",
                from.display()
            ));
            ui.add_space(8.0);
            if let Some(i) = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, "Move", ""),
                    DialogButton::new(Role::Cancel, "Cancel", ""),
                ],
            ) {
                choice = Some(i == 0);
            }
        });
        if let Some(go) = dialogs::yes_no(choice, &modal) {
            self.bench.keeping.library_move_ask = None;
            if go {
                self.move_library(from, to);
            }
        }
    }

    /// Move the library on a thread of its own: a copy onto another disk
    /// can take a while.
    pub(super) fn move_library(&mut self, from: PathBuf, to: PathBuf) {
        // Asked again here: a take may have started, or a save begun,
        // while the folder was picked or the move asked about.
        self.bench.keeping.move_refused = self.move_wait(&from).is_some();
        if self.bench.keeping.move_refused {
            return;
        }
        // Nothing more is read for the Watches list until the move ends,
        // so no old-folder take is opened while it is copied (#2645).
        self.watches_view.take_readings.hold(true);
        // A library this copy of the app holds can't be moved.
        if let Ok(Some(l)) = &mut self.library {
            l.unlock();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let dest = to.clone();
        std::thread::spawn(move || {
            let _ = tx.send(library::move_library(&from, &dest));
        });
        self.library_moving = Some((to, rx));
    }

    /// What went wrong in a move, `why`: in the status bar, and in Settings
    /// where it was asked for ([`Self::library_move_failed`]).
    fn move_failed(&mut self, why: String) {
        self.library_move_failed = Some(why.clone());
        self.error(why);
    }

    /// Why Move Watches… was refused, while the cause lasts: once it has
    /// passed, nothing is said (#2640).
    pub(super) fn move_refusal(&mut self) -> Option<&'static str> {
        if !self.bench.keeping.move_refused {
            return None;
        }
        let why = self.library_root().and_then(|r| self.move_wait(&r));
        self.bench.keeping.move_refused = why.is_some();
        why
    }

    /// Why the library at `root` can't be moved now, if it can't, for
    /// any bench ([`Self::bench_move_wait`]): one recording into it while
    /// another shows holds it up as much (#1862).
    pub(super) fn move_wait(&mut self, root: &Path) -> Option<&'static str> {
        self.any_bench(|a| a.bench_move_wait(root))
    }

    /// Why the library at `root` can't be moved now for the bench, if it
    /// can't: its takes being converted where they are now, then
    /// [`Self::move_refused`].
    fn bench_move_wait(&self, root: &Path) -> Option<&'static str> {
        if self.wav_keep.is_some() {
            return Some(WAV_KEEP_WAIT);
        }
        self.move_refused(root)
    }

    /// Why the library at `root` can't be moved now, if it can't: a take
    /// still growing inside it, or a save being written, would be copied
    /// half written, and the save would note the old place after the
    /// move (Vernon on #1667); nor while a take in it is played, or read
    /// or waiting to be read for the Watches list, its sound open
    /// (#2576, #2644, #2645), or for the Dynamic Poise test (#2721) or the
    /// run-down (#3295), or as a take just stopped (#3799), or
    /// while a report is saved into it or from a take in it (#2754).
    fn move_refused(&self, root: &Path) -> Option<&'static str> {
        let recording = self.running()
            && self
                .bench
                .session
                .saved_to()
                .is_some_and(|p| p.starts_with(root));
        // A test's take written as its analysis alone, results waiting to
        // be written again a minute on, or a finished test's take read
        // again to write its results, is a save too (#2718).
        let retry = (self.bench.test.reserve.as_ref())
            .and_then(|t| t.unwritten.as_ref())
            .is_some_and(|(p, _)| p.starts_with(root));
        let saving = self.bench.keeping.saving.is_some()
            || self.bench.keeping.analysis_save.is_some()
            || self.kept_saving_under(root)
            || self.test_read_under(root)
            || retry;
        if self.bench.keeping.take_add.is_some() || self.bench.keeping.take_keep.is_some() {
            return Some(COPYING_INSIDE);
        }
        if recording || saving {
            return Some(RECORDING_INSIDE);
        }
        if self.report.saving_under(root) {
            return Some(REPORT_INSIDE);
        }
        if self.playing_in(root) {
            return Some(PLAYING_INSIDE);
        }
        if self.results_reading_under(root) {
            return Some(TEST_READING_INSIDE);
        }
        if self.stop_reading_under(root) {
            return Some(STOP_READING_INSIDE);
        }
        if self.poise_reading_under(root) {
            return Some(POISE_READING_INSIDE);
        }
        if self.run_down_reading_under(root) {
            return Some(RUN_DOWN_READING_INSIDE);
        }
        self.watches_view
            .take_readings
            .asked_under(root)
            .then_some(READING_INSIDE)
    }

    /// Whether `path` is in the Watches folder while it is being moved,
    /// old place or new. Nothing is written there then: a write landing
    /// in the old folder after the copy was checked would be removed with
    /// it, and one that keeps its byte count would pass the check and be
    /// lost (#2718); one landing in the new folder mid-copy would be
    /// counted against the copy, or left among its files (#2728).
    pub(super) fn moving_holds(&self, path: &Path) -> bool {
        let Some((to, _)) = &self.library_moving else {
            return false;
        };
        path.starts_with(to) || self.library_root().is_some_and(|r| path.starts_with(r))
    }

    /// Report a Problem, drawn: it reads none of a take's sound for its
    /// preview while the move holds it, and says why there (#2763); what
    /// a save that ended says goes to the status bar.
    pub(super) fn report_ui(&mut self, ctx: &egui::Context) {
        let held = self.report.reads().iter().any(|p| self.moving_holds(p));
        self.report.hold_reads(held.then_some(MOVING_PREVIEW));
        if let Some(m) = self.report.ui(ctx) {
            self.info_msg(m);
        }
    }

    /// [`Self::moving_holds`], said: what was asked for is not done, and
    /// can be asked for again once the move ends. A place picked to save
    /// to asks this too (#2728).
    pub(crate) fn moving_refuses(&mut self, path: &Path) -> bool {
        let held = self.moving_holds(path);
        if held {
            self.info_msg(MOVING_NOW.into());
        }
        held
    }

    /// Why nothing can be written beside the recording at `path`: it is in
    /// the Watches folder, links followed, and this copy of the app can
    /// only read that.
    pub(super) fn only_reads(&self, path: &Path) -> Option<String> {
        let Ok(Some(l)) = &self.library else {
            return None;
        };
        let why = l.read_only.as_ref()?;
        let at = take_dir(path)?.canonicalize().ok()?;
        (at.starts_with(l.root.canonicalize().ok()?)).then(|| why.clone())
    }

    /// Read the Watches folder again, its rows showing what was just
    /// written; not while it is moved, as on focus (#2664, #2718). The
    /// move's end reads it again either way.
    pub(super) fn scan_library(&mut self) {
        if self.library_moving.is_some() || self.look_for_library() {
            return;
        }
        if let Ok(Some(l)) = &mut self.library {
            l.scan();
        }
    }

    /// The move's outcome, once it is done.
    pub(super) fn poll_library_move(&mut self, ctx: &egui::Context) {
        let Some((to, rx)) = &self.library_moving else {
            return;
        };
        let to = to.clone();
        match rx.try_recv() {
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
            Ok(Ok(left)) => {
                // The whole library is at `to` either way, so it is used
                // there, and so is every take open from it (#1646).
                self.library_moving = None;
                if let Some(from) = self.library_root() {
                    self.paths_moved(&from, &to);
                }
                self.use_library(Some(to.clone()));
                match left {
                    None => self.info_msg(format!("Moved your watches to {}.", to.display())),
                    Some(why) => self.move_failed(why),
                }
            }
            Ok(Err(e)) => {
                self.library_moving = None;
                self.read_library();
                self.move_failed(format!("Your watches couldn't be moved: {e}"));
            }
            Err(TryRecvError::Disconnected) => {
                self.library_moving = None;
                self.read_library();
                self.move_failed("Moving your watches stopped without finishing.".into());
            }
        }
        // Ended either way: the Watches list's readings go on (#2645), and
        // the end is drawn at once. This runs after the panes drew this
        // frame, so without asking, the frame showing it waits for input
        // (#2668).
        if self.library_moving.is_none() {
            self.watches_view.take_readings.hold(false);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The copy of the app left open when the other closes takes the
    /// Watches folder over with no click (#3491), and then keeps a saved
    /// hour still a WAV there as FLAC, as a launch does.
    #[test]
    fn the_copy_left_open_takes_the_watches_folder_over() {
        let base = std::env::temp_dir().join(format!("tg-app-take-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let other = library::Library::create(&root).unwrap();
        let dir = root.join(library::UNSORTED).join(library::TAKES).join("t");
        std::fs::create_dir_all(&dir).unwrap();
        let audio = timegrapher_core::audio::Audio {
            samples: vec![0.1; 8000],
            sample_rate: 8000,
        };
        timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
        let record = r#"{"segments": ["audio-001.wav"]}"#;
        std::fs::write(dir.join("session.json"), record).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let read_only = |app: &TimegrapherApp| match &app.library {
            Ok(Some(l)) => l.read_only.is_some(),
            _ => unreachable!(),
        };
        let ctx = egui::Context::default();
        let ask = |app: &mut TimegrapherApp| {
            app.take_over_asked = None;
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.take_over_library(ctx));
        };
        for _ in 0..3 {
            ask(&mut app);
        }
        assert!(read_only(&app) && app.wav_keep.is_none(), "still held");
        assert!(!app.quick_listen_ready(true), "refused, and said");
        assert!(app.message.is_some());
        drop(other);
        ask(&mut app);
        // Asked again only once the time is up, not each frame.
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.take_over_library(ctx));
        assert!(read_only(&app));
        // Never while a move is under way.
        let (_tx, rx) = mpsc::channel();
        app.library_moving = Some((base.join("moved"), rx));
        ask(&mut app);
        assert!(read_only(&app));
        app.library_moving = None;
        ask(&mut app);
        assert!(!read_only(&app));
        assert_eq!(app.message, None, "said no longer");
        let t = Instant::now();
        while app.wav_keep.is_some() && t.elapsed().as_secs() < 30 {
            app.poll_wav_keep();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(dir.join("audio-001.flac").is_file());
        assert!(!dir.join("audio-001.wav").exists());
        assert!(!read_only(&app), "kept when the folder is read again");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Everything in the folder `from` moved into `to`, `from` left empty, as
    /// a drive's place is with the drive gone. Not the folder itself: Windows
    /// refuses that while the app holds the library's lock file in it open.
    pub(in crate::app) fn move_all(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            timegrapher_core::recorder::rename_settled(&e.path(), &to.join(e.file_name())).unwrap();
        }
    }

    /// The chosen Watches folder's drive isn't there as the app opens, its
    /// empty place left (#4261): the list says so, nothing is made in that
    /// place, and the watches are back with the drive on coming back to the
    /// window. Gone again while the app runs, Quick Listen and a new watch
    /// are refused, and put nothing in its place either.
    #[test]
    fn a_watches_folder_whose_drive_is_missing_is_said_and_found_again() {
        let base = std::env::temp_dir().join(format!("tg-app-no-drive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (root, drive) = (base.join("Watches"), base.join("unplugged"));
        drop({
            let mut lib = library::Library::create(&root).unwrap();
            lib.add(&library::Watch::new("Alpha")).unwrap();
            lib
        });
        let unplug = || move_all(&root, &drive);
        let plug = || {
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0, "left empty");
            move_all(&drive, &root);
        };
        let watches = |app: &TimegrapherApp| match &app.library {
            Ok(Some(l)) => l.watches.len(),
            _ => 0,
        };
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let listed = |app: &mut TimegrapherApp| {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.watch_pane(ui));
            });
            format!("{:?}", out.shapes)
        };
        let focus = |app: &mut TimegrapherApp| {
            let back = egui::RawInput {
                events: vec![egui::Event::WindowFocused(true)],
                ..Default::default()
            };
            let _ = ctx.run(back, |ctx| app.reread_library_on_focus(ctx));
        };
        unplug();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.library_dir = Some(root.clone());
        app.read_library();
        let words = "Is its drive connected?";
        let drawn = listed(&mut app);
        assert!(drawn.contains(words), "{drawn}");
        assert!(!drawn.contains("No watches yet"), "{drawn}");
        assert!(!app.quick_listen_ready(true));
        let (said, _) = app.message.clone().expect("refused, and said");
        assert!(said.contains(words), "{said}");
        plug();
        focus(&mut app);
        assert_eq!(watches(&app), 1, "back with the drive");
        assert_eq!(app.message, None, "said no longer");
        // Gone while the app runs, before it looks: Quick Listen looks.
        unplug();
        assert!(!app.quick_listen_ready(true));
        let (said, _) = app.message.take().expect("refused, and said");
        assert!(said.contains(words), "{said}");
        plug();
        focus(&mut app);
        assert_eq!(watches(&app), 1);
        // Never while the folder is moved: its end reads it again.
        unplug();
        let (_tx, rx) = mpsc::channel();
        app.library_moving = Some((base.join("moved"), rx));
        app.ensure_library();
        assert_eq!(watches(&app), 1, "as it was");
        app.library_moving = None;
        // A new watch is refused too.
        app.watches_view.watch_form = Some(watches::Form {
            watch: library::Watch::new("Beta"),
            new: true,
            error: None,
        });
        app.save_watch_form();
        let refused = |app: &TimegrapherApp| {
            let form = app.watches_view.watch_form.as_ref();
            form.and_then(|f| f.error.clone())
        };
        let why = refused(&app).expect("not added");
        assert!(why.contains(words), "{why}");
        // The drive back, the same press adds it, the window never left.
        plug();
        app.save_watch_form();
        assert_eq!((refused(&app), watches(&app)), (None, 2));
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A new user's first watch, no folder chosen, makes the Watches
    /// folder in the home folder, and not before.
    #[test]
    fn the_first_watch_of_a_new_user_makes_the_default_folder() {
        const MARKER: &str = "TG_FIRST_WATCH_HOME";
        let Some(home) = std::env::var_os(MARKER).map(PathBuf::from) else {
            // A home folder of its own, in a child test process.
            let home =
                std::env::temp_dir().join(format!("tg-app-first-home-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            std::fs::create_dir_all(&home).unwrap();
            let path = module_path!().split_once("::").unwrap().1;
            let name = "the_first_watch_of_a_new_user_makes_the_default_folder";
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{path}::{name}"), "--nocapture"])
                .envs([MARKER, "HOME", "USERPROFILE"].map(|k| (k, &home)))
                .output()
                .unwrap();
            let out = String::from_utf8_lossy(&output.stdout);
            let err = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{out}\n{err}");
            assert!(out.contains("1 passed"), "{out}");
            let _ = std::fs::remove_dir_all(&home);
            return;
        };
        let root = home.join(library::DEFAULT_NAME);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.read_library();
        assert!(matches!(app.library, Ok(None)) && !root.exists());
        app.watches_view.watch_form = Some(watches::Form {
            watch: library::Watch::new("Alpha"),
            new: true,
            error: None,
        });
        app.save_watch_form();
        assert!(app.watches_view.watch_form.is_none(), "added");
        assert!(library::Library::is_library(&root));
        assert!(matches!(&app.library, Ok(Some(l)) if l.root == root && l.watches.len() == 1));
    }

    /// An empty folder chosen in Settings is made a Watches folder there
    /// and then, so opening the app again finds it; one that can't be made
    /// says why (#4261).
    #[test]
    fn an_empty_folder_chosen_is_made_a_watches_folder_at_once() {
        let base = std::env::temp_dir().join(format!("tg-app-new-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("empty")).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.choose_library(base.join("empty"));
        assert!(library::Library::is_library(&base.join("empty")));
        app.read_library();
        assert!(matches!(&app.library, Ok(Some(l)) if l.watches.is_empty()));
        std::fs::write(base.join("file"), "x").unwrap();
        app.use_library(Some(base.join("file").join("in it")));
        let why = app.library.as_ref().map(|_| ()).expect_err("not made");
        assert!(!why.contains("drive"), "{why}");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The app opens its library leaving a changed take's clock for later
    /// (#2413), reads it on the reading thread (not for the take being
    /// recorded), and on a later frame, with no focus event, scans again so
    /// the take has its corrected end rate.
    #[test]
    fn the_app_reads_a_takes_clock_after_the_open() {
        let base = std::env::temp_dir().join(format!("tg-app-clock-later-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let dir = root.join(library::UNSORTED).join(library::TAKES).join("t");
        crate::take_readings::clock_take(&dir, 8000);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let corrected = |app: &TimegrapherApp| match &app.library {
            Ok(Some(l)) => l.unsorted.takes[0]
                .at_end
                .as_ref()
                .and_then(|a| a.rate_corrected_s_per_day),
            _ => unreachable!(),
        };
        let unread = |app: &TimegrapherApp| match &app.library {
            Ok(Some(l)) => l.clocks_unread().to_vec(),
            _ => unreachable!(),
        };
        assert_eq!(unread(&app), std::slice::from_ref(&dir), "left for later");
        assert_eq!(corrected(&app), None);
        let ctx = egui::Context::default();
        // Not while it is being recorded.
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.read_clocks_but(&[Recording::on_show(&dir)], ctx)
        });
        assert_eq!(app.watches_view.take_readings.clocks_waiting(), 0);
        let mut frames = 0;
        while corrected(&app).is_none() && frames < 3000 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                app.reread_library_on_focus(ctx)
            });
            std::thread::sleep(std::time::Duration::from_millis(10));
            frames += 1;
        }
        let rate = corrected(&app).expect("corrected on a later frame");
        assert!((rate - 3.5).abs() > 4.0, "{rate}");
        assert!(unread(&app).is_empty());
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Another Watches folder drops the old one's clocks waiting to be
    /// read, so the new one's readings don't wait behind them; the same
    /// folder read again keeps them (#2593).
    #[test]
    fn another_watches_folder_drops_the_old_ones_clocks() {
        let base = std::env::temp_dir().join(format!("tg-app-clock-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (one, two) = (base.join("one"), base.join("two"));
        drop(library::Library::create(&one).unwrap());
        drop(library::Library::create(&two).unwrap());
        let dir = one.join(library::UNSORTED).join(library::TAKES).join("t");
        crate::take_readings::clock_take(&dir, 8000);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(one.clone()));
        let ctx = egui::Context::default();
        let held = app.watches_view.take_readings.now();
        let now = held.lock().unwrap();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.read_clocks_but(&[], ctx)
        });
        assert_eq!(app.watches_view.take_readings.clocks_waiting(), 1);
        app.read_library();
        assert_eq!(
            app.watches_view.take_readings.clocks_waiting(),
            1,
            "same folder"
        );
        app.use_library(Some(two));
        assert_eq!(
            app.watches_view.take_readings.clocks_waiting(),
            0,
            "dropped"
        );
        drop(now);
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A conversion thread that dies sends nothing: that is its end too,
    /// said, so the status bar doesn't keep its count (Trevor, #1120).
    #[test]
    fn a_conversion_that_dies_ends_and_says_so() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (tx, rx) = mpsc::channel();
        drop(tx);
        app.wav_keep = Some(WavKeep {
            done: Arc::new(AtomicUsize::new(0)),
            of: 2,
            rx,
            open: Arc::default(),
        });
        app.message_from = app.message_from.take().or(Some(Default::default()));
        app.poll_wav_keep();
        assert!(app.wav_keep.is_none());
        assert_eq!(app.message_from, None, "no station's");
        let (m, bad) = app.message.clone().expect("said");
        assert!(bad && m.contains("stopped before it finished"), "{m}");
    }

    /// Each frame the keep reads again the takes the Bench has in use: a
    /// take first saved into while it works is left alone from then on
    /// (Trevor on #2268).
    #[test]
    fn a_take_saved_into_while_the_keep_works_is_left_alone() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (_tx, rx) = mpsc::channel();
        app.wav_keep = Some(WavKeep {
            done: Arc::new(AtomicUsize::new(0)),
            of: 2,
            rx,
            open: Arc::default(),
        });
        let takes = std::env::temp_dir().join("tg-keep-refresh").join("takes");
        let (held, other) = (
            takes.join("2026-10-20 14.32"),
            takes.join("2026-10-20 15.00"),
        );
        let open = |app: &TimegrapherApp, d: &Path| {
            let k = app.wav_keep.as_ref().unwrap();
            WavKeep::is_open(&k.open, d)
        };
        assert!(!open(&app, &held));
        let metadata = app.bench.session.metadata_snapshot(app.save_metadata());
        app.bench.session.mark_saved(5.0, held.clone(), metadata);
        app.poll_wav_keep();
        assert!(open(&app, &held));
        assert!(!open(&app, &other));
    }

    /// While it works, the window draws again by itself, so the count
    /// moves and the fact goes when it ends without the mouse being moved
    /// (Walter's walk of #1120).
    #[test]
    fn the_window_draws_again_while_it_works() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (_tx, rx) = mpsc::channel();
        app.wav_keep = Some(WavKeep {
            done: Arc::new(AtomicUsize::new(0)),
            of: 2,
            rx,
            open: Arc::default(),
        });
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let delay = |app: &mut TimegrapherApp| {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.status_facts(ui));
            });
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
        };
        delay(&mut app);
        assert!(delay(&mut app) <= std::time::Duration::from_secs(1));
    }

    /// Move Watches… is refused while a take in the folder is being played,
    /// as Move To… is for that take: its sound is open, so on Windows the
    /// folder can't be renamed. One rule for both; a recording played from
    /// outside the folder doesn't hold it (#2644).
    #[test]
    fn the_watches_folder_waits_while_a_take_in_it_is_played() {
        let base = std::env::temp_dir().join(format!("tg-app-move-playing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let take = root
            .join(library::UNSORTED)
            .join(library::TAKES)
            .join("2026-10-20 14.32");
        app.bench.keeping.opened_path = take.join("audio-001.flac").display().to_string();
        let tx = crate::app::tests::queued_capture(&mut app, &base);
        assert!(app.running());
        let waits = Some(library_folder::PLAYING_INSIDE);
        assert_eq!(
            app.take_busy(&take, false).as_deref(),
            Some("This take is being played. Press Stop first.")
        );
        app.library_action(settings_window::LibraryAction::Move);
        assert!(!app.picking(), "no folder asked for");
        assert_eq!(app.move_refusal(), waits);
        let to = base.join("Elsewhere");
        app.move_library(root.clone(), to.clone());
        assert!(app.library_moving.is_none());
        assert_eq!(app.move_refusal(), waits);
        assert!(root.is_dir() && !to.exists());
        // Played from outside the Watches folder, it doesn't hold it.
        app.bench.keeping.opened_path = base.join("Opened").join("a.wav").display().to_string();
        assert_eq!(app.move_refusal(), None, "the cause has passed");
        app.library_action(settings_window::LibraryAction::Move);
        assert!(app.picking());
        // Stopped, a take still opened from the folder doesn't hold it
        // (Vernon 135).
        app.bench.keeping.opened_path = take.join("audio-001.flac").display().to_string();
        drop(tx);
        app.bench.recording.capture = None;
        assert_eq!(app.move_wait(&root), None);
        assert_eq!(app.take_busy(&take, false), None);
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Move Watches… waits while Save Report… writes its zip into the
    /// folder, or reads a take in it, on its own thread; a report saved
    /// elsewhere from a take elsewhere doesn't hold it, and once the save
    /// ends, with the report window shut, the move goes ahead (#2754).
    #[test]
    fn the_watches_folder_waits_while_a_report_is_saved_into_it_or_from_it() {
        let base = std::env::temp_dir().join(format!("tg-app-move-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let take = (root.join(library::UNSORTED).join(library::TAKES)).join("2026-10-20 14.32");
        let away = base.join("Downloads");
        let waits = Some(library_folder::REPORT_INSIDE);
        let to = base.join("Elsewhere");
        for places in [
            vec![root.join("report.zip"), away.join("a.wav")],
            vec![away.join("report.zip"), take.join("audio-001.flac")],
        ] {
            let held = app.report.saving_held(places);
            app.library_action(settings_window::LibraryAction::Move);
            assert!(!app.picking(), "no folder asked for");
            assert_eq!(app.move_refusal(), waits);
            app.move_library(root.clone(), to.clone());
            assert!(app.library_moving.is_none());
            assert_eq!(app.move_refusal(), waits);
            assert!(root.is_dir() && !to.exists());
            drop(held);
            let ctx = egui::Context::default();
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                app.report.ui(ctx);
            });
            assert_eq!(app.move_refusal(), None, "the save has ended");
        }
        let held = app
            .report
            .saving_held(vec![away.join("r.zip"), away.join("a.wav")]);
        assert_eq!(app.move_wait(&root), None, "saved and read elsewhere");
        app.library_action(settings_window::LibraryAction::Move);
        assert!(app.picking());
        drop(held);
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Move Watches… waits for every take in the folder still asked for on
    /// the Watches reading thread, not only the one being read at that
    /// moment; once the move starts nothing more is asked of the thread
    /// until it ends, so no old-folder take is opened while it is copied
    /// (#2645).
    #[test]
    fn the_watches_folder_waits_for_takes_queued_to_be_read() {
        let base = std::env::temp_dir().join(format!("tg-app-move-queued-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let takes = root.join(library::UNSORTED).join(library::TAKES);
        let (first, second) = (
            takes.join("2026-10-20 14.32"),
            takes.join("2026-10-20 15.00"),
        );
        let ctx = egui::Context::default();
        let at = timegrapher_core::library::ReadingsRevision::default();
        // A take waits on the reading thread, none is being read: the move
        // waits for it all the same.
        app.watches_view.take_readings.set_waiting(second.clone());
        assert!(!app.watches_view.take_readings.being_read(&root));
        app.library_action(settings_window::LibraryAction::Move);
        assert!(!app.picking(), "no folder asked for");
        assert_eq!(app.move_refusal(), Some(library_folder::READING_INSIDE));
        // Asked and answered, it holds it no more.
        app.watches_view.take_readings.want(&first, &at, &ctx);
        app.watches_view.take_readings.want(&second, &at, &ctx);
        // Sent to the thread, until its answer is taken in.
        assert!(app.watches_view.take_readings.asked_under(&root));
        app.watches_view.take_readings.wait();
        assert_eq!(app.move_refusal(), None, "the cause has passed");
        // Moving: nothing more is asked until the move ends.
        let to = base.join("Elsewhere").join("Timegrapher Data");
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        app.move_library(root.clone(), to.clone());
        assert!(app.library_moving.is_some());
        let third = takes.join("2026-10-20 16.00");
        app.watches_view.take_readings.want(&third, &at, &ctx);
        assert_eq!(app.watches_view.take_readings.of(&third), None, "held");
        let t = std::time::Instant::now();
        while app.library_moving.is_some() && t.elapsed().as_secs() < 30 {
            app.poll_library_move(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(library::Library::is_library(&to), "{:?}", app.message);
        let moved = to
            .join(library::UNSORTED)
            .join(library::TAKES)
            .join("2026-10-20 16.00");
        app.watches_view.take_readings.want(&moved, &at, &ctx);
        assert!(
            app.watches_view.take_readings.of(&moved).is_some(),
            "let go"
        );
        app.watches_view.take_readings.wait();
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// While the Watches folder is moved, neither the window coming back
    /// to the front nor a clock landing scans it, so none opens its files
    /// as they are copied and removed; nothing is written there either.
    /// The move's end reads the folder again, and is drawn without input
    /// (#2664, #2668).
    #[test]
    fn nothing_scans_the_watches_folder_while_it_is_moved() {
        let base = std::env::temp_dir().join(format!("tg-app-move-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let takes = root.join(library::UNSORTED).join(library::TAKES);
        let dir = takes.join("t");
        crate::take_readings::clock_take(&dir, 8000);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let ctx = egui::Context::default();
        // Its clock asked for and read, not yet taken in.
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.read_clocks_but(&[], ctx)
        });
        let x = &mut app.watches_view.take_readings;
        for _ in 0..1200 {
            if x.clocks_waiting() == 0 {
                break;
            }
            x.poll();
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(x.clocks_waiting(), 0, "clock read");
        // Another take added from outside, then the move starts.
        crate::take_readings::clock_take(&takes.join("u"), 8000);
        let cache = root.join(library::CACHE_FILE);
        let before = std::fs::read(&cache).unwrap();
        let (tx, rx) = mpsc::channel();
        // Held where it is, unlocked as `move_library` does: its end
        // reads the same folder.
        if let Ok(Some(l)) = &mut app.library {
            l.unlock();
        }
        app.library_moving = Some((root.clone(), rx));
        let listed = |app: &TimegrapherApp| match &app.library {
            Ok(Some(l)) => (l.unsorted.takes.len(), l.clocks_unread().len()),
            _ => unreachable!(),
        };
        let back = egui::RawInput {
            events: vec![egui::Event::WindowFocused(true)],
            ..Default::default()
        };
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.read_clocks_but(&[], ctx)
        });
        assert_eq!(listed(&app), (1, 1), "not scanned as the clock lands");
        let _ = ctx.run(back.clone(), |ctx| app.reread_library_on_focus(ctx));
        assert_eq!(listed(&app), (1, 1), "nor on focus");
        assert_eq!(std::fs::read(&cache).unwrap(), before, "nothing written");
        // Still moving, the next look is asked for later; once it ends,
        // its end is drawn at once (a frame drawn before this frame's
        // panes knew), and the folder is read again.
        let wake =
            |out: egui::FullOutput| out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        // A frame with no input first: the focus asks for one at once.
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let out = ctx.run(egui::RawInput::default(), |ctx| app.poll_library_move(ctx));
        assert!(wake(out) > Duration::from_millis(100), "a look later");
        tx.send(Ok(None)).unwrap();
        let out = ctx.run(egui::RawInput::default(), |ctx| app.poll_library_move(ctx));
        assert!(app.library_moving.is_none());
        assert_eq!(wake(out), Duration::ZERO, "drawn again at once");
        assert_eq!(listed(&app).0, 2, "read again");
        let _ = ctx.run(back, |ctx| app.reread_library_on_focus(ctx));
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// While the Watches folder is moved, nothing is written into it:
    /// a take's masks, its wind, its sound removed, a save into a watch,
    /// a test's take. Each is refused and said, and can be done once the
    /// move ends; nor does a write elsewhere scan it. Results or a test's
    /// take waiting to be written again into it hold the move back
    /// (#2718).
    #[test]
    fn nothing_is_written_into_the_watches_folder_while_it_is_moved() {
        use timegrapher_core::take::MANIFEST;
        let base = std::env::temp_dir().join(format!("tg-app-move-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let takes = root.join(library::UNSORTED).join(library::TAKES);
        let dir = takes.join("t");
        crate::take_readings::clock_take(&dir, 8000);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        // Results waiting to be written again into a take in it.
        let mut t = crate::reserve::Test::new(Position::DialUp, true, String::new(), 0.0);
        t.unwritten = Some((dir.clone(), Instant::now()));
        app.bench.test.reserve = Some(t);
        assert_eq!(app.move_wait(&root), Some(RECORDING_INSIDE));
        app.bench.test.reserve = None;
        assert_eq!(app.move_wait(&root), None);
        // A finished test's take read again, its results then written
        // into it (Felix 135).
        app.test_read_of(&dir);
        assert_eq!(app.move_wait(&root), Some(RECORDING_INSIDE));
        app.test_read_of(&base.join("Elsewhere"));
        assert_eq!(app.move_wait(&root), None);
        app.bench.results.bg.test_read = None;
        // A test's take kept as its analysis alone being written, wherever
        // it goes; or one waiting to be written again into the folder.
        app.kept_writing_of(&base.join("Recording"));
        assert_eq!(app.move_wait(&root), Some(RECORDING_INSIDE));
        app.bench.recording.kept_live = Default::default();
        assert_eq!(app.move_wait(&root), None);
        app.kept_unwritten_to(&takes.join("kept"));
        assert_eq!(app.move_wait(&root), Some(RECORDING_INSIDE));
        app.kept_unwritten_to(&base.join("Elsewhere"));
        assert_eq!(app.move_wait(&root), None);
        app.bench.recording.kept_live = Default::default();
        let kept_under = super::super::kept_analysis::kept_under;
        assert!(kept_under(false, Some(&dir), &root));
        assert!(!kept_under(false, Some(&base.join("Elsewhere")), &root));
        assert!(!kept_under(false, None, &root));
        // The take opened, a stretch masked, then the move starts.
        app.bench.keeping.opened_path = dir.display().to_string();
        app.bench.take.opened_masks = Some(Vec::new());
        app.bench.take.masked = vec![(1.0, 2.0)];
        let file = dir.join(MANIFEST);
        let before = std::fs::read(&file).unwrap();
        let cache = root.join(library::CACHE_FILE);
        let listed = std::fs::read(&cache).unwrap();
        let (tx, rx) = mpsc::channel();
        if let Ok(Some(l)) = &mut app.library {
            l.unlock();
        }
        app.library_moving = Some((root.clone(), rx));
        let said = |app: &mut TimegrapherApp| {
            let m = app.message.take().map(|(m, _)| m);
            assert_eq!(m.as_deref(), Some(MOVING_NOW));
        };
        app.save_marks();
        said(&mut app);
        assert!(app.marks_unsaved(), "kept to save later");
        app.set_take_wind(&dir, Some(2.0));
        said(&mut app);
        app.start_take_keep(dir.clone());
        said(&mut app);
        assert!(app.bench.keeping.take_keep.is_none());
        app.save_into(&takes);
        said(&mut app);
        app.start_analysis_save(&takes);
        said(&mut app);
        // Unsaved sound moved into it: refused, left where it is.
        let unsaved = base.join("Unsaved").join("s");
        std::fs::create_dir_all(&unsaved).unwrap();
        app.move_kept_into(&unsaved, &takes, "recording");
        said(&mut app);
        assert!(unsaved.is_dir());
        app.scan_library();
        assert_eq!(std::fs::read(&file).unwrap(), before, "nothing written");
        assert_eq!(std::fs::read(&cache).unwrap(), listed, "nor scanned");
        assert_eq!(std::fs::read_dir(&takes).unwrap().count(), 1, "no take");
        // Elsewhere, a save goes ahead.
        assert!(!app.moving_holds(&base.join("Elsewhere")));
        // Once the move ends, the masks are saved.
        tx.send(Ok(None)).unwrap();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.poll_library_move(ctx));
        assert!(app.library_moving.is_none());
        app.save_marks();
        assert!(!app.marks_unsaved());
        assert_ne!(std::fs::read(&file).unwrap(), before, "saved now");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A copy of the app that can only read the Watches folder, as another
    /// has it open, saves no masks into a take in it, opened by its folder,
    /// by its sound file or through a link: it says why and keeps them
    /// unsaved (#3426). One outside the folder is saved.
    #[test]
    fn masks_are_not_saved_into_watches_this_copy_can_only_read() {
        use timegrapher_core::take::MANIFEST;
        let base = std::env::temp_dir().join(format!("tg-app-read-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let first = library::Library::create(&root).unwrap();
        let dir = root.join(library::UNSORTED).join(library::TAKES).join("t");
        let outside = base.join("outside");
        for d in [&dir, &outside] {
            crate::take_readings::clock_take(d, 8000);
        }
        let sound = recordings_in(&dir).unwrap().remove(0);
        #[allow(unused_mut)]
        let mut inside = vec![dir.clone(), sound];
        #[cfg(unix)]
        {
            let link = base.join("link");
            std::os::unix::fs::symlink(&dir, &link).unwrap();
            inside.push(link);
        }
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let why = match &app.library {
            Ok(Some(l)) => l.read_only.clone().expect("the first copy has it"),
            _ => panic!("the watches opened"),
        };
        let file = dir.join(MANIFEST);
        let before = std::fs::read(&file).unwrap();
        app.bench.take.opened_masks = Some(Vec::new());
        app.bench.take.masked = vec![(1.0, 2.0)];
        for path in &inside {
            app.bench.keeping.opened_path = path.display().to_string();
            app.save_marks();
            let said = app.message.take().expect("said");
            assert_eq!(
                said,
                (format!("Couldn't save the masked stretches: {why}"), true)
            );
            assert!(app.marks_unsaved(), "kept to save later");
            assert_eq!(std::fs::read(&file).unwrap(), before, "{path:?}");
        }
        app.bench.keeping.opened_path = outside.display().to_string();
        app.save_marks();
        assert!(!app.marks_unsaved(), "{:?}", app.message);
        assert!(std::fs::read_to_string(outside.join(MANIFEST))
            .unwrap()
            .contains("masked"));
        drop((app, first));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A report saved anywhere while the Watches folder moves is refused
    /// and said if it would read a take in the folder, old place or new:
    /// its files are being copied and removed. From a take elsewhere it
    /// is saved (Felix 141 on #2758, #2754).
    #[test]
    fn a_report_from_a_take_in_the_watches_folder_waits_for_its_move() {
        use crate::pick::{answer, Pick};
        use crate::report::{Kind, Shown, Source};
        let base = std::env::temp_dir().join(format!("tg-app-move-rpt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let to = base.join("Other Disk").join("Timegrapher Data");
        let away = base.join("Downloads");
        std::fs::create_dir_all(&away).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let (_tx, rx) = mpsc::channel();
        if let Ok(Some(l)) = &mut app.library {
            l.unlock();
        }
        app.library_moving = Some((to.clone(), rx));
        let source = |files: Vec<PathBuf>, kept: Option<PathBuf>| Source {
            files,
            total_s: 60.0,
            name: "t".into(),
            live: false,
            end_s: 60.0,
            about: serde_json::Value::Null,
            cfg: None,
            kept,
        };
        let app = Mutex::new(app);
        let save = |src: Source, zip: &Path| {
            let mut a = app.lock().unwrap();
            a.report.show(Kind::Bug, Some(src), Shown::default());
            a.report.press_save();
            a.report_save_asked();
            drop(a);
            assert!(answer(&app, |_, pick| {
                assert_eq!(pick, Pick::Save);
                vec![zip.to_path_buf()]
            }));
            app.lock().unwrap().message.take().map(|(m, _)| m)
        };
        let take = (root.join(library::UNSORTED).join(library::TAKES)).join("2026-10-20 14.32");
        let zip = away.join("report.zip");
        for src in [
            source(vec![take.join("audio-001.flac")], None),
            source(Vec::new(), Some(take.clone())),
            source(vec![to.join("t").join("audio-001.flac")], None),
        ] {
            assert_eq!(save(src, &zip).as_deref(), Some(MOVING_NOW));
            assert!(
                !app.lock().unwrap().report.saving_under(&base),
                "no save begun"
            );
        }
        // From a take elsewhere, the save goes ahead.
        let other = base.join("Opened").join("a.wav");
        assert_eq!(save(source(vec![other.clone()], None), &zip), None);
        let a = app.lock().unwrap();
        assert!(a.report.saving_under(&away) && a.report.saving_under(&other));
        drop(a);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Report a Problem open on a take in the Watches folder while the
    /// folder moves: the preview reads none of its sound until the move
    /// ends, and then reads it, and Save Report… saves it, where the take
    /// went, not from the emptied old folder (#2763, #2764).
    #[test]
    fn report_a_problem_follows_its_take_when_the_watches_folder_moves() {
        use crate::report::{Kind, Shown, Source};
        use timegrapher_core::synth::{generate, SynthConfig};
        let base = std::env::temp_dir().join(format!("tg-app-move-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let take = (root.join(library::UNSORTED).join(library::TAKES)).join("2026-10-20 14.32");
        std::fs::create_dir_all(&take).unwrap();
        let wav = take.join("audio-001.wav");
        let cfg = SynthConfig {
            duration_s: 4.0,
            ..Default::default()
        };
        timegrapher_core::audio::write_wav(&wav, &generate(&cfg, |_| 280.0, |_| 0.0)).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let source = Source {
            files: vec![wav.clone()],
            total_s: 4.0,
            name: "t".into(),
            live: false,
            end_s: 4.0,
            about: serde_json::Value::Null,
            cfg: None,
            kept: None,
        };
        app.report.show(Kind::Bug, Some(source), Shown::default());
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let frame = |app: &mut TimegrapherApp| {
            app.message = None;
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.report_ui(ctx));
            app.poll_library_move(&ctx);
            app.message.take().map(|(m, _)| m)
        };
        let to = base.join("Other Disk").join("Timegrapher Data");
        app.move_library(root.clone(), to.clone());
        assert!(app.library_moving.is_some());
        frame(&mut app);
        assert!(!app.report.previewed(), "nothing read while it moves");
        let t = std::time::Instant::now();
        while app.library_moving.is_some() && t.elapsed().as_secs() < 30 {
            frame(&mut app);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!root.exists() && library::Library::is_library(&to));
        let now = to.join(wav.strip_prefix(&root).unwrap());
        assert_eq!(app.report.reads(), vec![now.clone()]);
        frame(&mut app);
        assert!(app.report.previewed(), "read where it went");
        let zip = base.join("Downloads").join("r.zip");
        std::fs::create_dir_all(zip.parent().unwrap()).unwrap();
        app.report.save_to(zip.clone());
        let mut said = None;
        let t = std::time::Instant::now();
        while said.is_none() && t.elapsed().as_secs() < 60 {
            said = frame(&mut app);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(said.is_some_and(|m| m.starts_with("Saved the report")));
        assert!(zip.is_file());
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// While the Watches folder is moved, a place the user picks to save
    /// to (a table, a test's results, a report, a pane's picture) inside
    /// it, old place or new, is refused and said, and nothing is written;
    /// elsewhere the save goes ahead. A pane's picture picked before the
    /// move began is refused when it comes to be written (#2728). A file
    /// or folder picked there for anything else is handed on.
    #[test]
    fn a_save_picked_inside_the_watches_folder_waits_for_its_move() {
        use crate::pick::{answer, Pick};
        let base = std::env::temp_dir().join(format!("tg-app-move-pick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        drop(library::Library::create(&root).unwrap());
        let to = base.join("Other Disk").join("Timegrapher Data");
        let elsewhere = base.join("Elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let (tx, rx) = mpsc::channel();
        if let Ok(Some(l)) = &mut app.library {
            l.unlock();
        }
        app.library_moving = Some((to.clone(), rx));
        let app = Mutex::new(app);
        let save_at = |path: &Path| {
            app.lock()
                .unwrap()
                .save_text_as(rfd::FileDialog::new(), "the table", "a,b\n".into());
            assert!(answer(&app, |_, pick| {
                assert_eq!(pick, Pick::Save);
                vec![path.to_path_buf()]
            }));
            app.lock().unwrap().message.take().map(|(m, _)| m)
        };
        for picked in [root.join("table.csv"), to.join("table.csv")] {
            assert_eq!(save_at(&picked).as_deref(), Some(MOVING_NOW));
            assert!(!picked.exists(), "nothing written at {}", picked.display());
        }
        let table = elsewhere.join("table.csv");
        assert!(save_at(&table).is_some_and(|m| m.starts_with("Saved the table to")));
        assert_eq!(std::fs::read_to_string(&table).unwrap(), "a,b\n");
        // Only a place to save is refused: a file or folder picked inside
        // it (to open, say) is handed on as before.
        for pick in [Pick::File, Pick::Folder] {
            app.lock().unwrap().pick(crate::pick::Picker::one(
                rfd::FileDialog::new(),
                pick,
                |a, p| a.info_msg(format!("picked {}", p.display())),
            ));
            assert!(answer(&app, |_, _| vec![root.join("t")]));
            let m = app.lock().unwrap().message.take().map(|(m, _)| m);
            assert!(
                m.is_some_and(|m| m.starts_with("picked ")),
                "{pick:?} refused"
            );
        }
        // A pane's picture picked before the move, drawn once it began: an
        // SVG is written as it is drawn, a PNG once its screenshot is in.
        let mut app = app.into_inner().unwrap();
        let svg = root.join("pane.svg");
        app.start_export(Pane::Charts, svg.clone());
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(10.0, 10.0));
        app.pane_drawn_for_export(&ctx, rect, Vec::new(), Color32::WHITE);
        assert_eq!(
            app.message.take().map(|(m, _)| m).as_deref(),
            Some(MOVING_NOW)
        );
        assert!(!svg.exists() && app.bench.panes_view.export.is_none());
        let png = to.join("pane.png");
        app.start_export(Pane::Charts, png.clone());
        app.pane_drawn_for_export(&ctx, rect, Vec::new(), Color32::WHITE);
        let shot = egui::RawInput {
            events: vec![egui::Event::Screenshot {
                viewport_id: egui::ViewportId::ROOT,
                user_data: Default::default(),
                image: Arc::new(egui::ColorImage::filled([20, 20], Color32::WHITE)),
            }],
            ..Default::default()
        };
        let _ = ctx.run(shot, |ctx| app.export_tick(ctx));
        assert_eq!(
            app.message.take().map(|(m, _)| m).as_deref(),
            Some(MOVING_NOW)
        );
        assert!(!png.exists() && app.bench.panes_view.export.is_none());
        // Once the move ends, the same save goes ahead.
        tx.send(Err("stopped".into())).unwrap();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.poll_library_move(ctx));
        assert!(app.library_moving.is_none());
        app.start_export(Pane::Charts, svg.clone());
        app.pane_drawn_for_export(&ctx, rect, Vec::new(), Color32::WHITE);
        assert!(svg.is_file(), "saved once the move ended");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}
