//! Keep in a Watch…'s copy of a take into a watch, on a thread of its own
//! with its progress shown and a Cancel (#1970): core plans it, the room
//! for it checked first ([`library::Library::plan_add`]), copies it
//! ([`library::copy_add`]) and finishes it ([`library::Library::finish_add`]).

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

/// A take being copied into a watch.
pub(super) struct TakeAdd {
    plan: library::AddPlan,
    /// The watch it goes into, by id.
    pub(super) watch: String,
    /// What was picked on the Bench as the copy began.
    picked: watches_view::Picked,
    rx: Receiver<Result<PathBuf, String>>,
    /// Bytes copied so far.
    done: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    /// What the status bar says once it is in, where not the usual words.
    said: Option<String>,
}

/// What the Calibre card's ▾ menu offers for a take opened from outside
/// Watches that names its own watch (#1628, Hugh's spec): a new watch
/// made from the take's record, or the watch already in Watches that
/// core finds by that name ([`library::Library::find`]); and why it
/// can't be done now, if it can't.
#[derive(Debug, PartialEq)]
pub(super) struct OwnWatchAdd {
    /// The watch the take names.
    pub(super) name: String,
    /// The watch of that name in Watches, by id and its own name.
    pub(super) into: Option<(String, String)>,
    /// Why the item is disabled: the Watches folder locked, or unread.
    pub(super) refused: Option<String>,
}

impl TakeAdd {
    /// How far it is: bytes copied, and all of them.
    pub(super) fn progress(&self) -> (u64, u64) {
        (self.done.load(Ordering::Relaxed), self.plan.bytes)
    }

    /// The take's folder outside the library, being copied.
    pub(super) fn from(&self) -> &Path {
        &self.plan.from
    }
}

impl TimegrapherApp {
    /// Add the take `from` to the watch `id`: moved there at once on the
    /// same disk, else copied on a thread of its own, once core has found
    /// room for it.
    pub(super) fn start_take_add(&mut self, from: PathBuf, id: String, keep_original: bool) {
        self.start_take_add_said(from, id, keep_original, None);
    }

    /// [`Self::start_take_add`], the status bar saying `said` once the
    /// take is in.
    fn start_take_add_said(
        &mut self,
        from: PathBuf,
        id: String,
        keep_original: bool,
        said: Option<String>,
    ) {
        if self.bench.keeping.take_add.is_some() {
            return self.info_msg(self.adding_already());
        }
        self.notes_try();
        let picked = self.watches_view.picked();
        let lib = match self.library_to_add_to() {
            Ok(l) => l,
            Err(e) => return self.error(e),
        };
        let plan = match lib.plan_add(&from, &id, keep_original) {
            Ok(p) => p,
            Err(e) => return self.error(format!("The take couldn't be added: {e}")),
        };
        if let Some(to) = plan.moved().map(Path::to_path_buf) {
            let done = lib.finish_add(&plan, Ok(to));
            return self.take_added(&plan.from, id, picked, done, said);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let done = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (d2, c2, p2) = (done.clone(), cancel.clone(), plan.clone());
        std::thread::spawn(move || {
            let copied = library::copy_add(&p2, &mut |n| d2.store(n, Ordering::Relaxed), &c2);
            let _ = tx.send(copied);
        });
        self.bench.keeping.take_add = Some(TakeAdd {
            plan,
            watch: id,
            picked,
            rx,
            done,
            cancel,
            said,
        });
    }

    /// Stop the copy under way: what was copied goes, and the original
    /// is as it was.
    pub(super) fn cancel_take_add(&mut self) {
        if let Some(a) = &self.bench.keeping.take_add {
            a.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The copy, once it ends, finished: in the watch, or why not.
    pub(super) fn poll_take_add(&mut self) {
        let Some(a) = &self.bench.keeping.take_add else {
            return;
        };
        let copied = match a.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("it stopped part way".into()),
        };
        let Some(mut a) = self.bench.keeping.take_add.take() else {
            return;
        };
        let stopped = a.cancel.load(Ordering::Relaxed) && copied.is_err();
        // A move's original is deleted only when nothing uses it now: the
        // take on show may be played or read while it is copied (Desmond
        // on #2020).
        let in_use = !a.plan.keep_original && self.take_busy(&a.plan.from, false).is_some();
        a.plan.keep_original |= in_use;
        let done = match &mut self.library {
            Ok(Some(lib)) => lib.finish_add(&a.plan, copied),
            _ => copied.map(|to| (to, None)),
        };
        if stopped {
            return self.info_msg(format!(
                "Stopped adding \"{}\": nothing was kept, and the original is as it was.",
                file_name(&a.plan.from)
            ));
        }
        if in_use {
            return self.added_in_use(a.watch, a.picked, done);
        }
        self.take_added(&a.plan.from, a.watch, a.picked, done, a.said);
    }

    /// A move copied in whose original was in use when the copy ended:
    /// the watch shown, and the original said to be left where it was.
    /// What is on show stays the original, in use.
    fn added_in_use(
        &mut self,
        id: String,
        picked: watches_view::Picked,
        done: Result<(PathBuf, Option<String>), String>,
    ) {
        match done {
            Ok((to, _)) => {
                self.pick_added(id, &picked);
                match self.file_added(&to) {
                    Some(why) => self.add_failed(why),
                    None => self.info_msg(in_use_words(&file_name(&to))),
                }
            }
            Err(e) => self.add_failed(format!("The take couldn't be added: {e}")),
        }
    }

    /// Say how adding `from` to the watch `id` went, and show the watch.
    fn take_added(
        &mut self,
        from: &Path,
        id: String,
        picked: watches_view::Picked,
        done: Result<(PathBuf, Option<String>), String>,
        said: Option<String>,
    ) {
        match done {
            Ok((to, left)) => {
                // What is on show is now the watch's take, copied or
                // moved.
                self.take_moved(from, &to);
                self.pick_added(id, &picked);
                let unfiled = self.file_added(&to);
                match left.or(unfiled) {
                    Some(why) => self.add_failed(why),
                    None => self.info_msg(said.unwrap_or_else(|| {
                        format!("Added \"{}\" to the watch's takes.", file_name(&to))
                    })),
                }
            }
            Err(e) => self.add_failed(format!("The take couldn't be added: {e}")),
        }
    }

    /// Pick the watch `id` a take was added to, or only show its page where
    /// the Bench has gone on since the copy began with `picked`: another
    /// watch picked, or a take heard, keeps its own (#4829). The take added,
    /// where it is on show, had its watch picked by [`Self::take_moved`].
    fn pick_added(&mut self, id: String, picked: &watches_view::Picked) {
        let p = watches_view::Picked::watch(id);
        let gone_on = !self.watches_view.is_picked(picked) || self.bench.recording.live.is_some();
        match gone_on {
            true => self.watches_view.look_at(p),
            false => self.pick_answered(p),
        }
    }

    /// Say `why` a copy into a watch failed, or what it left undone, which a
    /// close that waited for it leaves to be read.
    fn add_failed(&mut self, why: String) {
        self.stay_open();
        self.error(why);
    }

    /// The take just added at `to`, where core gives it its watch's settings
    /// ([`library::added_takes_settings`]), saved with them as one moved
    /// there is, and read again where it is on show (#4398, #4647). Any
    /// other keeps its own, and so does one with something picked for it on
    /// the cards, not in its file yet: it goes in now (#4679), a beat rate
    /// only where that was picked, as a folder's takes are written alike
    /// (#4692). Why not, where its session file couldn't be written.
    fn file_added(&mut self, to: &Path) -> Option<String> {
        let watch = match &self.library {
            Ok(Some(l)) => l.watch_of(to)?.watch.clone(),
            _ => return None,
        };
        let picked = self.picked_for(to, &watch);
        if picked.is_none() && !library::added_takes_settings(to, &watch, &self.cal.user) {
            return None;
        }
        let written = if let Some((take, m)) = &picked {
            let pick = library::TakePick {
                calibre: m.calibre.as_deref(),
                lift: m.lift.zip(m.lift_known),
                bph: library::picked_rate(take, m).map(Some),
            };
            library::keep_take_pick(take, &pick, &self.cal.user).map(|_| true)
        } else {
            library::file_take_under(to, None, &watch, &self.cal.user)
        };
        self.scan_library();
        if picked.is_none() {
            self.read_moved_everywhere(to, None, &watch, &written);
        }
        let e = written.err()?;
        Some(format!(
            "\"{}\" is in {} now, but its session file couldn't be written: {e}",
            file_name(to),
            watch.name
        ))
    }

    /// The take on show of the one just added at `to`, on the bench that has
    /// it, and what its cards say, where something was picked there that its
    /// session file lacks ([`library::picked_for_added`]).
    fn picked_for(&mut self, to: &Path, w: &library::Watch) -> Option<(PathBuf, Manifest)> {
        self.any_bench(|a| {
            let take = a.bench_take().filter(|t| t.starts_with(to))?;
            let m = a.settings_now();
            let dir = take_dir(&take)?.to_path_buf();
            library::picked_for_added(to, &dir, &m, w, &a.cal.user).then_some((dir, m))
        })
    }

    /// The folder of the take opened, when it is one (with its session
    /// file): the opened folder, or the folder of the part opened.
    fn opened_take_folder(&self) -> Option<PathBuf> {
        if !self.opened_recording() {
            return None;
        }
        let p = PathBuf::from(&self.bench.keeping.opened_path);
        let dir = if p.is_dir() {
            p
        } else {
            p.parent()?.to_path_buf()
        };
        library::is_take_folder(&dir).then_some(dir)
    }

    /// The Calibre card's Add to Watches… item, if it shows: only for a
    /// take opened from outside Watches that names a watch not in them
    /// (#1628).
    pub(super) fn own_watch_add(&self) -> Option<OwnWatchAdd> {
        if self.open_watch().is_some() {
            return None;
        }
        let (name, _) = self.named_watch()?;
        let dir = self.opened_take_folder()?;
        let (into, refused) = match &self.library {
            Ok(Some(l)) => (
                l.find(&name)
                    .map(|e| (e.watch.id.clone(), e.watch.name.clone())),
                l.read_only.clone(),
            ),
            // Made with the first watch.
            Ok(None) => (None, None),
            Err(e) => {
                let refused = Some(format!("The Watches folder can't be read: {e}"));
                return Some(OwnWatchAdd {
                    name,
                    into: None,
                    refused,
                });
            }
        };
        let root = self.watches_root()?;
        library::not_already_in(&dir, &root).ok()?;
        Some(OwnWatchAdd {
            name,
            into,
            refused,
        })
    }

    /// The item in the Calibre card's ▾ menu: Add to Watches…, or Add
    /// This Take to the watch of that name; disabled, with the reason,
    /// while the Watches folder can't be written.
    pub(super) fn own_watch_item(&mut self, ui: &mut egui::Ui) {
        let Some(o) = self.own_watch_add() else {
            return;
        };
        let (words, hover) = own_watch_words(&o);
        let r = ui
            .add_enabled(o.refused.is_none(), egui::Button::new(words))
            .on_hover_text(hover)
            .on_disabled_hover_text(o.refused.unwrap_or_default());
        if r.clicked() {
            self.add_own_watch();
        }
    }

    /// Add to Watches…: the New Watch form, filled in from the take's own
    /// record, and the copy once it is saved; or, where Watches have a
    /// watch of that name, the copy into it at once (Hugh on #1628).
    pub(super) fn add_own_watch(&mut self) {
        let Some(o) = self.own_watch_add() else {
            return;
        };
        if let Some(why) = o.refused {
            return self.info_msg(why);
        }
        match o.into {
            Some((id, n)) => self.copy_own_take(id, format!("Copied this take into {n}.")),
            None => {
                self.open_new_watch_form();
                if let Some(mut f) = self.watches_view.watch_form.take() {
                    self.fill_from_take(&mut f.watch);
                    f.watch.name = o.name;
                    self.watches_view.watch_form = Some(f);
                }
                self.bench.keeping.add_after_form = true;
            }
        }
    }

    /// Copy the take opened into the watch `id` through core's add path,
    /// the original left where it is, then show the copy; the status bar
    /// says `said` once it is in.
    pub(super) fn copy_own_take(&mut self, id: String, said: String) {
        match self.opened_take_folder() {
            Some(dir) => self.start_take_add_said(dir, id, true, Some(said)),
            None => self.error("The take is no longer open, so it wasn't copied.".into()),
        }
    }

    /// Why a take can't be added, nor the take being copied changed, while
    /// one is copied in: the watch it goes into named, where its Cancel
    /// is (Hugh on #2020).
    pub(super) fn adding_already(&self) -> String {
        let into = self
            .bench
            .keeping
            .take_add
            .as_ref()
            .and_then(|a| match &self.library {
                Ok(Some(l)) => l.watches.iter().find(|w| w.watch.id == a.watch),
                _ => None,
            });
        match into {
            Some(w) => format!(
                "A take is being copied into \"{}\". Wait for it to finish, or press Cancel there.",
                w.watch.name
            ),
            None => "A take is being copied into a watch. Wait for it to finish.".into(),
        }
    }

    /// The copy under way into the watch `id`, if any: its progress bar,
    /// how far it is in words, and Cancel.
    pub(super) fn take_add_row(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(a) = self
            .bench
            .keeping
            .take_add
            .as_ref()
            .filter(|a| a.watch == id)
        else {
            return;
        };
        let (done, all) = a.progress();
        let words = adding_words(&file_name(a.from()), done, all);
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.add(
                egui::ProgressBar::new((done as f64 / all.max(1) as f64) as f32)
                    .desired_width(160.0),
            );
            ui.label(words);
            cancel = ui
                .button("Cancel")
                .on_hover_text("Stop copying: nothing is kept, and the original is as it was")
                .clicked();
        });
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        if cancel {
            self.cancel_take_add();
        }
    }
}

/// The Add to Watches… item's words and hover for `o` (Hugh on #2857).
pub(super) fn own_watch_words(o: &OwnWatchAdd) -> (String, String) {
    match &o.into {
        Some((_, n)) => (
            format!("Add This Take to {n}"),
            format!("Copy this take into {n} in your Watches. The original stays where it is."),
        ),
        None => (
            "Add to Watches…".to_string(),
            format!(
                "Make a watch named {} from this take's details, then copy the take into it. \
                 The original stays where it is.",
                o.name
            ),
        ),
    }
}

/// A move finished as a copy, its original in use.
pub(super) fn in_use_words(name: &str) -> String {
    format!(
        "Copied \"{name}\" into the watch. The original was in use, so it was left where it \
         is: delete it there once you're done with it."
    )
}

/// A copy's progress in words: "Copying "name": 4.2 GB of 11.2 GB".
pub(super) fn adding_words(name: &str, done: u64, all: u64) -> String {
    format!("Copying \"{name}\": {}", so_far_words(done, all))
}

/// How far a copy is in words: "4.2 GB of 11.2 GB".
pub(super) fn so_far_words(done: u64, all: u64) -> String {
    format!("{} of {}", size_text(done), size_text(all))
}

#[cfg(test)]
mod tests {
    use super::super::library_folder::tests::move_all;
    use super::*;

    /// An app with a library holding the watch "Pepsi", and a take folder
    /// outside it, in `base`.
    fn with_take(tag: &str) -> (TimegrapherApp, PathBuf, String, PathBuf) {
        let base = std::env::temp_dir().join(format!("tg-app-add-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Pepsi")).unwrap();
        let id = lib.find("Pepsi").unwrap().watch.id.clone();
        drop(lib);
        let from = base.join("2026-10-22 10.00 Dial Up");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(
            from.join("session.toml"),
            "watch = \"Pepsi\"\nbph = 28800\n\n[[recording]]\n\
             file = \"take_part01-001.flac\"\nposition = \"DU\"\n",
        )
        .unwrap();
        std::fs::write(from.join("take_part01-001.flac"), vec![7u8; 3 << 20]).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        (app, base, id, from)
    }

    fn lib(app: &mut TimegrapherApp) -> &mut library::Library {
        match &mut app.library {
            Ok(Some(l)) => l,
            _ => panic!("no library"),
        }
    }

    /// The window closed while a take is copied into a watch waits for the
    /// copy and shows how far it is, then closes by itself; where the copy
    /// fails, or leaves something undone, it stays open and says why, the
    /// original as it was (#4660).
    #[test]
    fn a_close_waits_for_a_copy_into_a_watch() {
        use super::super::closing_tests::{close_waits, goes_on};
        let shown = |app: &mut TimegrapherApp, ctx: &_| {
            super::super::tests::painted_text(&close_waits(app, ctx))
        };
        for (tag, why) in [
            ("copied", None),
            ("fails", Some("the disk is full")),
            ("left", Some("isn't the same as its copy")),
        ] {
            let (mut app, base, id, from) = with_take(&format!("close-{tag}"));
            app.start_take_add(from.clone(), id, true);
            let (tx, held) = std::sync::mpsc::channel();
            let a = app.bench.keeping.take_add.as_mut().unwrap();
            let copied = std::mem::replace(&mut a.rx, held).recv().unwrap();
            let (all, done) = (a.plan.bytes, a.done.clone());
            done.store(1 << 20, Ordering::Relaxed);
            let ctx = super::super::tests::themed();
            let said = shown(&mut app, &ctx);
            assert!(said.contains("Copying a Take…"), "{said}");
            assert!(said.contains("closes once the take is copied"), "{said}");
            assert!(said.contains(&so_far_words(1 << 20, all)), "{said}");
            done.store(all, Ordering::Relaxed);
            let said = shown(&mut app, &ctx);
            assert!(said.contains("Checking…"), "{said}");
            if tag == "left" {
                // A move whose original changed meanwhile: not deleted.
                let a = app.bench.keeping.take_add.as_mut().unwrap();
                a.plan.keep_original = false;
                std::fs::write(from.join("later.txt"), "since").unwrap();
            }
            tx.send(match tag {
                "fails" => Err(why.unwrap().into()),
                _ => copied,
            })
            .unwrap();
            assert_eq!(goes_on(&mut app, &ctx).0, why.is_none(), "{tag}");
            let said = app.message.clone().unwrap().0;
            assert!(why.is_none_or(|why| said.contains(why)), "{said}");
            assert!(from.join("session.toml").is_file());
            drop(app);
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// The copy's end, as each frame polls for it.
    fn wait(app: &mut TimegrapherApp) {
        for _ in 0..1000 {
            app.poll_take_add();
            if app.bench.keeping.take_add.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the copy never ended");
    }

    /// A copy the poll is told has ended with `copied`, as its thread
    /// would tell it.
    fn ended(
        app: &mut TimegrapherApp,
        plan: library::AddPlan,
        id: &str,
        copied: Result<PathBuf, String>,
        stop: bool,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(copied).unwrap();
        app.bench.keeping.take_add = Some(TakeAdd {
            plan,
            watch: id.to_string(),
            picked: app.watches_view.picked(),
            rx,
            done: Arc::new(AtomicU64::new(0)),
            cancel: Arc::new(AtomicBool::new(stop)),
            said: None,
        });
        app.poll_take_add();
        assert!(app.bench.keeping.take_add.is_none());
    }

    /// The Watches folder's drive gone while the app is open (#4261): a
    /// take kept in a watch, copied or moved, or a recording's question
    /// answered with a new watch, is refused and said, with nothing in the
    /// drive's empty place and the original left. The drive back, the same
    /// adds it.
    #[test]
    fn a_take_is_not_added_into_the_place_of_a_drive_gone() {
        let (mut app, base, id, from) = with_take("no-drive");
        let lone = base.join("lone_DU.wav");
        let audio = timegrapher_core::audio::Audio {
            samples: vec![0.1; 8000],
            sample_rate: 8000,
        };
        timegrapher_core::audio::write_wav(&lone, &audio).unwrap();
        let mut a = app.open_ask_for(&lone).expect("asked");
        (a.add, a.new_watch) = (true, true);
        (a.bph, a.started) = (Some(28800), "2026-10-22 14:30".into());
        let need = app.open_need(&a);
        let (root, drive) = (app.library_root().unwrap(), base.join("unplugged"));
        move_all(&root, &drive);
        let empty = || std::fs::read_dir(&root).unwrap().count() == 0;
        // Core refuses too, whoever asks before looking.
        let words = "Is its drive connected?";
        let why = lib(&mut app).plan_add(&from, &id, false).unwrap_err();
        assert!(why.contains(words) && empty(), "{why}");
        for keep_original in [true, false] {
            app.message = None;
            app.start_take_add(from.clone(), id.clone(), keep_original);
            let (said, _) = app.message.clone().expect("said");
            assert!(said.contains(words), "{said}");
            assert!(app.bench.keeping.take_add.is_none() && empty());
            assert!(from.join("take_part01-001.flac").is_file());
        }
        app.answer_open_ask(a, need);
        let left = app.bench.keeping.open_ask.take().expect("left open");
        assert!(left.error.is_some_and(|e| e.contains(words)) && empty());
        // Seen to be gone, then back with the window never left.
        app.read_library();
        assert!(app.library.is_err());
        move_all(&drive, &root);
        app.start_take_add(from.clone(), id, true);
        wait(&mut app);
        assert_eq!(lib(&mut app).find("Pepsi").unwrap().takes.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The frame itself ends the copy: `poll` (each frame's work) reaches
    /// the shown bench's take add (Vernon 238 on #3040).
    #[test]
    fn each_frame_ends_a_take_add() {
        let (mut app, _base, id, from) = with_take("frame");
        app.start_take_add(from, id, true);
        for _ in 0..1000 {
            app.poll();
            if app.bench.keeping.take_add.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(app.bench.keeping.take_add.is_none(), "the copy never ended");
        assert_eq!(lib(&mut app).find("Pepsi").unwrap().takes.len(), 1);
    }

    /// Keep in a Watch… copies on a thread of its own: a second add waits
    /// for it, and so does the take being copied; it ends in the watch.
    /// Stopped, nothing is kept. A move whose original is in use when the
    /// copy ends keeps the original, and says so (Desmond on #2020).
    #[test]
    fn a_take_is_copied_in_on_a_thread_of_its_own() {
        let (mut app, base, id, from) = with_take("thread");
        app.start_take_add(from.clone(), id.clone(), true);
        assert!(app.bench.keeping.take_add.is_some(), "{:?}", app.message);
        let busy = "A take is being copied into \"Pepsi\". Wait for it to finish, or press \
                    Cancel there.";
        assert_eq!(app.take_busy(&from, true).as_deref(), Some(busy));
        // Only the person ends it: a move waiting for the take is dropped
        // (#3311).
        assert!(app.take_refusal(&from, false).is_some_and(|r| !r.ends));
        app.start_take_add(from.clone(), id.clone(), true);
        assert_eq!(app.message.clone().unwrap().0, busy);
        // Nor can the Watches folder move under it (Trevor on #2020).
        let root = app.library_root().unwrap();
        app.move_library(root.clone(), base.join("Elsewhere"));
        // Said under Move Watches…, not in the status bar (#2640).
        let m = app.move_refusal().unwrap();
        assert!(
            m.starts_with("The Watches folder can't move while a take is still being copied in"),
            "{m}"
        );
        assert!(root.is_dir() && !base.join("Elsewhere").exists());
        wait(&mut app);
        let m = app.message.clone().unwrap().0;
        assert!(m.starts_with("Added \""), "{m}");
        assert_eq!(app.watches_view.watch_open.as_deref(), Some(id.as_str()));
        assert_eq!(lib(&mut app).find("Pepsi").unwrap().takes.len(), 1);
        assert!(from.is_dir());

        // Stopped: nothing kept, the original as it was.
        let plan = lib(&mut app).plan_add(&from, &id, true).unwrap();
        ended(&mut app, plan, &id, Err("Copying: stopped".into()), true);
        let m = app.message.clone().unwrap().0;
        assert!(m.starts_with("Stopped adding \""), "{m}");
        assert_eq!(lib(&mut app).find("Pepsi").unwrap().takes.len(), 1);
        assert!(from.is_dir());

        // A move copied to another disk, its original read for the Watches
        // list as the copy ends: kept, and said.
        let never = AtomicBool::new(false);
        let mut plan = lib(&mut app).plan_add(&from, &id, true).unwrap();
        plan.keep_original = false;
        let copied = library::copy_add(&plan, &mut |_| {}, &never);
        app.watches_view.take_readings.set_now(Some(from.clone()));
        ended(&mut app, plan.clone(), &id, copied, false);
        let m = app.message.clone().unwrap().0;
        assert!(
            m.starts_with("Copied \"") && m.contains("left where it is"),
            "{m}"
        );
        assert!(from.is_dir(), "the original in use is kept");
        assert_eq!(lib(&mut app).find("Pepsi").unwrap().takes.len(), 2);

        // Not in use, a move's original goes.
        app.watches_view.take_readings.set_now(None);
        let mut plan = lib(&mut app).plan_add(&from, &id, true).unwrap();
        plan.keep_original = false;
        let copied = library::copy_add(&plan, &mut |_| {}, &never);
        ended(&mut app, plan, &id, copied, false);
        assert!(!from.exists());
        assert_eq!(lib(&mut app).find("Pepsi").unwrap().takes.len(), 3);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// `with_take`'s take opened, as Open Folder… leaves it: its session
    /// file naming `watch`, its beat rate on the card.
    fn opened(app: &mut TimegrapherApp, from: &Path, watch: &str) {
        app.bench.recording.input = Input::File;
        app.bench.keeping.opened_path = from.display().to_string();
        app.bench.take.watch = watch.into();
        app.bench.take.bph = Some(28800);
        app.watches_view.watch_open = None;
    }

    /// Add to Watches… (#1628, Hugh's spec): for a take from outside
    /// Watches naming a watch not in them, the New Watch form opens filled
    /// in from the take, and on save the take is copied into the new
    /// watch, the original left where it was; the copy is then on show,
    /// and the status bar says so in one line.
    #[test]
    fn add_to_watches_makes_the_takes_own_watch_and_copies_the_take_in() {
        let (mut app, base, _, from) = with_take("own-new");
        opened(&mut app, &from, "Rolex Submariner 41mm");
        let name = "Rolex Submariner 41mm".to_string();
        assert_eq!(
            app.own_watch_add(),
            Some(OwnWatchAdd {
                name: name.clone(),
                into: None,
                refused: None,
            })
        );
        app.add_own_watch();
        let f = app
            .watches_view
            .watch_form
            .as_ref()
            .expect("the New Watch form");
        assert!(f.new);
        assert_eq!(f.watch.name, name);
        assert_eq!(f.watch.bph, Some(28800));
        assert!(app.bench.keeping.take_add.is_none(), "nothing copied yet");
        app.save_watch_form();
        assert!(app.watches_view.watch_form.is_none());
        wait(&mut app);
        assert_eq!(
            app.message.clone().unwrap().0,
            "Added Rolex Submariner 41mm; this take copied into it."
        );
        let e = lib(&mut app).find(&name).unwrap().clone();
        assert_eq!(e.takes.len(), 1);
        assert_eq!(e.watch.bph, Some(28800));
        assert!(
            from.join("take_part01-001.flac").is_file(),
            "copied, not moved"
        );
        // The copy is on show, in its watch: nothing more to add.
        assert!(Path::new(&app.bench.keeping.opened_path).starts_with(&e.dir));
        assert_eq!(app.named_watch(), Some((name, true)));
        assert_eq!(app.own_watch_add(), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Where Watches have a watch of the name the take gives, the item is
    /// Add This Take to it: the take is copied in at once, no form. A
    /// plain New Watch… after Add to Watches… copies nothing.
    #[test]
    fn a_takes_own_watch_already_in_watches_takes_the_copy_at_once() {
        let (mut app, base, id, from) = with_take("own-into");
        opened(&mut app, &from, "pepsi ");
        let o = app.own_watch_add().unwrap();
        assert_eq!(o.into, Some((id.clone(), "Pepsi".to_string())));
        app.add_own_watch();
        assert!(app.watches_view.watch_form.is_none());
        wait(&mut app);
        assert_eq!(
            app.message.clone().unwrap().0,
            "Copied this take into Pepsi."
        );
        assert_eq!(lib(&mut app).find("Pepsi").unwrap().takes.len(), 1);
        assert!(from.is_dir());
        assert_eq!(app.watches_view.watch_open.as_deref(), Some(id.as_str()));

        // Its form left for a plain New Watch…: that watch copies nothing.
        opened(&mut app, &from, "Seamaster");
        app.add_own_watch();
        assert!(app.bench.keeping.add_after_form);
        app.open_new_watch_form();
        assert!(!app.bench.keeping.add_after_form);
        app.watches_view.watch_form.as_mut().unwrap().watch.name = "Other".into();
        app.save_watch_form();
        assert!(app.bench.keeping.take_add.is_none());
        assert!(lib(&mut app).find("Other").unwrap().takes.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The item shows only for a take opened from outside Watches naming
    /// a watch not in them, and is disabled, with the reason, while the
    /// Watches folder can only be read.
    #[test]
    fn add_to_watches_shows_only_for_a_take_from_outside_and_waits_on_a_lock() {
        let (mut app, base, _, from) = with_take("own-when");
        // No watch named, or none opened: no item.
        opened(&mut app, &from, "");
        assert_eq!(app.own_watch_add(), None);
        opened(&mut app, &from, "Seamaster");
        app.bench.recording.input = Input::Microphone;
        assert_eq!(app.own_watch_add(), None);
        // A take in the Watches folder already: no item.
        opened(&mut app, &from, "Seamaster");
        let inside = lib(&mut app).root.join("loose take");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::copy(from.join("session.toml"), inside.join("session.toml")).unwrap();
        app.bench.keeping.opened_path = inside.display().to_string();
        assert_eq!(app.own_watch_add(), None);
        // Locked: shown, disabled with the reason; a click does nothing.
        opened(&mut app, &from, "Seamaster");
        let why = "Another copy of the app has the Watches folder open".to_string();
        lib(&mut app).read_only = Some(why.clone());
        assert_eq!(app.own_watch_add().unwrap().refused, Some(why.clone()));
        app.add_own_watch();
        assert!(app.watches_view.watch_form.is_none());
        assert!(app.bench.keeping.take_add.is_none());
        assert_eq!(app.message.clone().unwrap().0, why);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A first-time user (Vernon on #2857): a new Watches folder, no watch
    /// in it yet. Add to Watches… shows, and on save the watch is in the
    /// folder with the copy in it, the original untouched.
    #[test]
    fn add_to_watches_adds_the_first_watch_for_a_first_user() {
        let (mut app, base, _, from) = with_take("own-first");
        let root = base.join("New Watches");
        app.use_library(Some(root.clone()));
        assert!(lib(&mut app).watches.is_empty(), "no watch yet");
        opened(&mut app, &from, "Rolex Submariner 41mm");
        let o = app.own_watch_add().unwrap();
        assert_eq!((o.into, o.refused), (None, None));
        app.add_own_watch();
        app.save_watch_form();
        wait(&mut app);
        assert_eq!(
            app.message.clone().unwrap().0,
            "Added Rolex Submariner 41mm; this take copied into it."
        );
        let e = lib(&mut app).find("Rolex Submariner 41mm").unwrap().clone();
        assert!(e.dir.starts_with(&root));
        assert_eq!(e.takes.len(), 1);
        assert!(from.join("take_part01-001.flac").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A Watches folder that can't be read: the item shows, disabled
    /// with the reason, and a click changes nothing.
    #[test]
    fn add_to_watches_waits_on_a_watches_folder_that_cant_be_read() {
        let (mut app, base, _, from) = with_take("own-unread");
        let root = base.join("Broken Watches");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("library.toml"), "this is not toml [").unwrap();
        app.use_library(Some(root));
        assert!(app.library.is_err());
        opened(&mut app, &from, "Seamaster");
        let why = app.own_watch_add().unwrap().refused.unwrap();
        assert!(
            why.starts_with("The Watches folder can't be read: "),
            "{why}"
        );
        app.add_own_watch();
        assert!(app.watches_view.watch_form.is_none());
        assert!(app.bench.keeping.take_add.is_none());
        assert_eq!(app.message.clone().unwrap().0, why);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// No item for a lone sound file in a plain folder (no session file),
    /// though a name is left on the card, nor while a watch is open from
    /// Watches (Vernon on #2857).
    #[test]
    fn add_to_watches_needs_a_take_folder_and_no_watch_open() {
        let (mut app, base, id, from) = with_take("own-plain");
        let plain = base.join("Downloads");
        std::fs::create_dir_all(&plain).unwrap();
        let lone = plain.join("tick.flac");
        std::fs::write(&lone, vec![7u8; 1024]).unwrap();
        opened(&mut app, &from, "Seamaster");
        assert!(app.own_watch_add().is_some());
        app.bench.keeping.opened_path = lone.display().to_string();
        assert_eq!(app.own_watch_add(), None);
        opened(&mut app, &from, "Seamaster");
        app.watches_view.watch_open = Some(id);
        assert_eq!(app.own_watch_add(), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A take compared with is read on the watch open, by its folder, on
    /// its wind as Watches lists it, and on whether the lift is known: each
    /// changed alone, it is read again (#2915, #4028).
    #[test]
    fn a_compared_takes_basis_follows_the_folder_the_wind_and_a_known_lift() {
        let (mut app, base, id, from) = with_take("basis");
        let l = lib(&mut app);
        let take = l
            .find("Pepsi")
            .unwrap()
            .dir
            .join(library::TAKES)
            .join("One");
        std::fs::create_dir_all(&take).unwrap();
        std::fs::copy(from.join("session.toml"), take.join("session.toml")).unwrap();
        l.scan();
        let none_open = app.read_basis(&take);
        app.watches_view.watch_open = Some(id);
        let open = app.read_basis(&take);
        assert_ne!(open, none_open, "its watch's folder");
        lib(&mut app).watches[0].takes[0].wind_h = Some(24.0);
        let wound = app.read_basis(&take);
        assert_ne!(wound, open, "its wind");
        let known = &mut app.bench.take.lift_context;
        *known = (app.bench.take.lift_deg, !known.1);
        assert_ne!(app.read_basis(&take), wound, "the lift known");
        let _ = std::fs::remove_dir_all(&base);
    }
}
