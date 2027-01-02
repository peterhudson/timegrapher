//! The Notes pane (#4832): the note on the bench's take, its words and its
//! photos, written as the take runs. There is no Save: words go to the take
//! shortly after typing stops. Where the take can't be written just then
//! (a save of it, or a read), they stay here and go once it can.
//!
//! What the note is and where it is kept is core's
//! ([`timegrapher_core::take_note`]). This follows the take: from the bench
//! before Listen, to the unsaved sound, to the take it is saved in.
//!
//! The Watches view has the picked take's note in a column of its own, the
//! same box and photos ([`TimegrapherApp::take_note_column`]). Where a tab
//! has the take, it is that tab's note.

use super::*;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use timegrapher_core::take_note;

/// How long after the last key the words are written, and after a write
/// that failed the next is tried.
const AFTER_TYPING: Duration = Duration::from_secs(1);
/// The photos' row under the box, points: a tile and its gap.
const PHOTOS_H: f32 = watches::PHOTO_H + 8.0;

const BOX_HINT: &str = "Work done, what you saw, the room: anything the figures can't say";
/// The least height of the box in the Watches view, points.
const COLUMN_BOX_H: f32 = 156.0;
const ADD_PHOTOS: &str = "Add Photos\u{2026}";
const PHOTOS_TITLE: &str = "Add Photos of the Take";
const PHOTOS_NOT_ADDED: &str = "The photos weren't added: the take isn't there any more.";
const ADD_HINT: &str = "Copy photos into the take: JPEG, PNG, HEIC or TIFF. Or drop them here.";
/// Why a recording with no folder of its own takes no note.
const NO_FOLDER: &str = "This recording isn't a take yet, so it can't keep a note. Keep it in a \
     watch first.";

/// Tells one note from the next, so that Undo in the box stays in the note
/// it was typed in.
#[derive(Debug, PartialEq, Hash)]
struct Nth(u64);

impl Default for Nth {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// The note on a take, as it is written: a bench's, or the one picked in the
/// Watches view.
#[derive(Debug, Default)]
pub(super) struct Note {
    nth: Nth,
    /// The folder the take is recorded into, which tells one recording
    /// from the next.
    live: Option<PathBuf>,
    /// The folder the note is kept in: the take's, or with the sound not
    /// saved yet. None before there is a take: it goes with the next.
    home: Option<PathBuf>,
    words: String,
    /// The photos in `home`.
    photos: Vec<PathBuf>,
    /// Photos to copy into `home`: the person's own files, or those with
    /// the sound before it was saved.
    adding: Vec<PathBuf>,
    /// The words are not written yet, and when the last was typed.
    dirty: bool,
    typed: Option<Instant>,
    /// When a write last failed, said in the status bar once.
    failed: Option<Instant>,
    /// Why the note there can't be read, so it isn't written over.
    unread: Option<String>,
    /// A recording opened, and its folder, looked up once.
    opened: Option<(PathBuf, Option<PathBuf>)>,
}

impl Note {
    fn has_any(&self) -> bool {
        !self.words.trim().is_empty() || !self.photos.is_empty() || !self.adding.is_empty()
    }

    /// Whether something here isn't in `home` yet.
    fn waits(&self) -> bool {
        self.dirty || !self.adding.is_empty()
    }

    /// Whether `home` holds sound not saved as a take.
    fn unsaved(&self) -> bool {
        self.home.is_some() && self.home == self.live
    }

    /// Whether what waits is to be written now.
    fn due(&self) -> bool {
        let just = |at: Option<Instant>| at.is_some_and(|at| at.elapsed() < AFTER_TYPING);
        self.waits() && !just(self.failed) && (!just(self.typed) || !self.adding.is_empty())
    }

    /// The note kept in `home`, read.
    fn read(live: Option<PathBuf>, home: Option<PathBuf>) -> Self {
        let mut n = Self {
            live,
            ..Self::default()
        };
        if let Some(home) = &home {
            match take_note::read_words(home) {
                Ok(words) => n.words = words,
                Err(e) => n.unread = Some(e),
            }
            n.photos = take_note::photos(home);
        }
        n.home = home;
        n
    }

    /// Read again, unless it has something of its own still to write: it may
    /// have been changed by the CLI or another copy of the app.
    fn look(&mut self) {
        if self.home.is_some() && !self.unsaved() && !self.waits() {
            // The same note, so the box keeps the keyboard.
            let nth = std::mem::take(&mut self.nth);
            *self = Note::read(self.live.take(), self.home.take());
            self.nth = nth;
        }
    }

    /// Write what waits into `home`.
    fn write(&mut self) -> Result<(), String> {
        let Some(home) = self.home.clone() else {
            return Ok(());
        };
        if self.dirty {
            take_note::set_words(&home, &self.words, self.unsaved())?;
            self.dirty = false;
        }
        // A file moved or deleted since it was picked is let go of.
        let (there, gone): (Vec<_>, Vec<_>) = self.adding.drain(..).partition(|p| p.is_file());
        if !there.is_empty() {
            let added = take_note::add_photos(&home, &there);
            if added.is_err() {
                self.adding = there;
            }
            added?;
            self.photos = take_note::photos(&home);
        }
        match gone.first() {
            Some(p) => Err(format!("{} isn't there any more", p.display())),
            None => Ok(()),
        }
    }

    /// The same recording kept in `home` from now on: all of it goes there.
    fn goes_to(&mut self, live: Option<PathBuf>, home: PathBuf) {
        let there = take_note::photos(&home);
        let is_there = |p: &PathBuf| there.iter().any(|t| t.file_name() == p.file_name());
        let mut photos = std::mem::take(&mut self.photos);
        photos.retain(|p| !is_there(p));
        photos.append(&mut self.adding);
        (self.adding, self.photos) = (photos, there);
        self.dirty = !self.words.is_empty();
        (self.live, self.home, self.failed) = (live, Some(home), None);
    }

    /// It written into the take in `dir` as well.
    fn copy_to(&self, dir: &Path) -> Result<(), String> {
        if !self.words.is_empty() {
            take_note::set_words(dir, &self.words, false)?;
        }
        let photos = [&self.photos[..], &self.adding].concat();
        if !photos.is_empty() {
            take_note::add_photos(dir, &photos)?;
        }
        Ok(())
    }

    /// What of it there is, as a question names it, and whether that is
    /// more than one thing.
    fn named(&self) -> (&'static str, bool) {
        let photos = !self.photos.is_empty() || !self.adding.is_empty();
        named(!self.words.trim().is_empty(), photos)
    }
}

fn named(words: bool, photos: bool) -> (&'static str, bool) {
    match (words, photos) {
        (true, false) => ("note", false),
        (false, _) => ("photos", true),
        (true, true) => ("note and photos", true),
    }
}

/// What the question before the unsaved sound in `dir` is deleted adds of
/// the note kept with it.
pub(super) fn deleted_with(dir: &Path) -> String {
    let note = Note::read(None, Some(dir.into()));
    match note.named() {
        _ if !note.has_any() => String::new(),
        (what, true) => format!(" Its {what} go with it."),
        (what, false) => format!(" Its {what} goes with it."),
    }
}

impl TimegrapherApp {
    /// The folder the take is recorded into, once any of it is heard, and
    /// the one its note is kept in.
    fn note_place(&mut self) -> (Option<PathBuf>, Option<PathBuf>) {
        let live = self.recording_dir().filter(|_| !self.nothing_heard());
        let saved = self.bench.session.saved_to().map(Path::to_path_buf);
        let home = saved.filter(|_| !self.saved_copy_gone());
        let home = home.or_else(|| live.clone()).or_else(|| {
            let path = self.note_opened()?;
            let known = self.bench.note.opened.take().filter(|(p, _)| *p == path);
            let (path, dir) = known.unwrap_or_else(|| {
                // A lone file's folder is the person's own, not a take's.
                let dir = compare_take::folder_of(&path).filter(|d| {
                    d.join(MANIFEST).is_file()
                        || self.in_watches(d)
                        || timegrapher_core::recorder::recorded_setup(d).is_some()
                });
                (path, dir)
            });
            self.bench.note.opened = Some((path, dir.clone()));
            dir
        });
        (live, home)
    }

    /// The recording opened here, read or not: one whose read failed keeps
    /// its note (#4061).
    fn note_opened(&self) -> Option<PathBuf> {
        (self.take_on_show()).or_else(|| self.bench.take_not_read())
    }

    /// The note follows its take: a recording saved, or saved elsewhere,
    /// takes its note along, and another take shows its own.
    fn note_follow(&mut self) {
        let (live, home) = self.note_place();
        let n = &mut self.bench.note;
        if n.home == home {
            n.live = live;
            return;
        }
        match home {
            // Written before Listen, or kept with this sound till now.
            Some(home) if live.is_some() && (n.home.is_none() || n.live == live) => {
                self.note_kept_in(live, home);
            }
            home => {
                self.note_leaves();
                self.bench.note = self.note_off_bench(live, home);
            }
        }
    }

    /// The bench's recording is kept in `home` from now on: its note goes
    /// there, and the photos being picked for it.
    fn note_kept_in(&mut self, live: Option<PathBuf>, home: PathBuf) {
        let asked = &mut self.watches_view.photos_for;
        if asked.is_some() && *asked == self.bench.note.home {
            *asked = Some(home.clone());
        }
        self.bench.note.goes_to(live, home);
    }

    /// The note kept in `home`, no bench's yet: the picked take's or one
    /// with words still to write, as it is here, else read.
    fn note_off_bench(&mut self, live: Option<PathBuf>, home: Option<PathBuf>) -> Note {
        let owed = self.notes_owed.iter().position(|o| o.home == home);
        let mut note = match owed.filter(|_| home.is_some()) {
            Some(i) => self.notes_owed.remove(i),
            None if home.is_some() && self.watches_view.note.home == home => {
                std::mem::take(&mut self.watches_view.note)
            }
            None => return Note::read(live, home),
        };
        note.live = live;
        note
    }

    /// Run `f` with the note of `take` as the bench's: that of the bench
    /// which has the take, else the Watches view's own, which is then this
    /// take's. So a take never has two notes being written.
    fn with_note_of<R>(&mut self, take: &Path, f: impl FnOnce(&mut Self) -> R) -> R {
        let has = |n: &Note| n.home.as_deref() == Some(take);
        if let Some(i) = (0..self.bench_count()).find(|&i| has(&self.bench_at(i).note)) {
            return self.with_bench(i, f).expect("a bench found by its number");
        }
        if !has(&self.watches_view.note) {
            let n = std::mem::take(&mut self.watches_view.note);
            self.owe_note(n);
            self.watches_view.note = self.note_off_bench(None, Some(take.into()));
        }
        std::mem::swap(&mut self.bench.note, &mut self.watches_view.note);
        // Put back through a crash too, as [`Self::with_bench`] does.
        let r = catch_unwind(AssertUnwindSafe(|| f(self)));
        std::mem::swap(&mut self.bench.note, &mut self.watches_view.note);
        r.unwrap_or_else(|crash| resume_unwind(crash))
    }

    /// The take goes from the bench: what of its note isn't written yet
    /// waits for the take to be free. What was written with no take stays,
    /// for the next one.
    pub(super) fn note_leaves(&mut self) {
        if self.bench.note.home.is_none() {
            return;
        }
        let n = std::mem::take(&mut self.bench.note);
        self.owe_note(n);
    }

    /// `n` is off the screen: what waits of it is written once its take is
    /// free, not waiting for a pause in the typing.
    fn owe_note(&mut self, mut n: Note) {
        if n.waits() && n.home.as_ref().is_some_and(|h| h.is_dir()) {
            n.typed = None;
            self.notes_owed.push(n);
        }
    }

    /// Whether the take in `dir` can't be written just now: it is being
    /// saved into, read, copied, moved, or kept as its analysis alone.
    fn note_held(&self, dir: &Path) -> bool {
        let job = |b: &bench::Bench| {
            let k = &b.keeping;
            (k.take_add.as_ref()).is_some_and(|a| a.from().starts_with(dir))
                || (k.take_keep.as_ref()).is_some_and(|(t, ..)| t == dir)
        };
        self.bench.keeping.saving.is_some()
            || self.kept_writing()
            || self.held_open(dir, true).is_some()
            || self.moving_holds(dir)
            || self.benches().any(job)
    }

    /// The bench's note followed to its take, and what waits written once
    /// it is due and the take is free. Part of every bench's frame.
    pub(super) fn note_tick(&mut self) {
        self.note_follow();
        let home = self.bench.note.home.clone();
        if home.is_some_and(|h| self.bench.note.due() && !self.note_held(&h)) {
            self.note_write();
        }
        self.write_owed(false);
    }

    /// Write what waits of the bench's note, whether due or not.
    pub(super) fn note_write_now(&mut self) {
        self.note_follow();
        if self.bench.note.waits() {
            self.note_write();
        }
    }

    /// The same, unless the take can't be written just now.
    pub(super) fn note_try(&mut self) {
        self.note_follow();
        let home = self.bench.note.home.clone();
        if home.is_some_and(|h| self.bench.note.waits() && !self.note_held(&h)) {
            self.note_write();
        }
    }

    /// The same for every bench, before a take is copied whole or its note
    /// is opened elsewhere.
    pub(super) fn notes_try(&mut self) {
        for i in 0..self.bench_count() {
            self.with_bench(i, Self::note_try);
        }
        self.write_owed(true);
    }

    /// What waits of the note of `take` written, before the take is read for
    /// it; whether it has to wait till the take is free. One that can't be
    /// written says so, and isn't waited for.
    pub(super) fn note_awaited(&mut self, take: &Path) -> bool {
        self.notes_try();
        self.any_bench(|a| {
            let off = std::iter::once(&a.watches_view.note).chain(&a.notes_owed);
            let mut notes = std::iter::once(&a.bench.note).chain(off);
            let waits = notes.any(|n| n.waits() && n.home.as_deref() == Some(take));
            (waits && a.note_held(take)).then_some(())
        })
        .is_some()
    }

    /// What no bench has, written where its take is free: with `now` whether
    /// due or not.
    fn write_owed(&mut self, now: bool) {
        let mut picked = std::mem::take(&mut self.watches_view.note);
        self.write_off_bench(&mut picked, now);
        self.watches_view.note = picked;
        for mut n in std::mem::take(&mut self.notes_owed) {
            if !n.home.as_ref().is_some_and(|h| h.is_dir()) {
                continue; // deleted with its take
            }
            self.write_off_bench(&mut n, now);
            if n.waits() {
                self.notes_owed.push(n);
            }
        }
    }

    fn write_off_bench(&mut self, n: &mut Note, now: bool) {
        let free = (n.home.as_ref()).is_some_and(|h| !self.note_held(h));
        if free && n.waits() && (now || n.due()) {
            self.write_note(n);
        }
    }

    /// What Quit says of each note no bench has that couldn't be written.
    fn notes_failed_text(&self) -> Option<String> {
        let notes = std::iter::once(&self.watches_view.note).chain(&self.notes_owed);
        let said: Vec<String> = notes
            .filter(|n| n.failed.is_some() && n.waits())
            .filter_map(|n| {
                let (what, _) = named(n.dirty, !n.adding.is_empty());
                let take = file_name(n.home.as_ref()?);
                Some(format!(
                    "The {what} of \"{take}\" couldn't be written to the take and will be \
                     thrown away."
                ))
            })
            .collect();
        (!said.is_empty()).then(|| said.join("\n"))
    }

    /// Ask before quitting about those, once no tab has anything to ask
    /// (#4862), each tried again first. Returns whether it asks.
    pub(super) fn quit_asks_of_notes(&mut self) -> bool {
        self.write_owed(true);
        let asks = self.notes_failed_text().is_some();
        if asks {
            self.watches_view.view = View::Watches;
            self.confirm = Some(Confirm::QuitNotes);
        }
        asks
    }

    /// The question, until they are written or let go.
    pub(super) fn quit_notes_dialog(&mut self, ctx: &egui::Context) {
        let Some(text) = self.notes_failed_text() else {
            self.confirm = None;
            return self.confirmed(Confirm::QuitNotes, ctx);
        };
        let mut choice = None;
        theme::sheet(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(360.0);
            let title = dialogs::confirm_title(&Confirm::QuitNotes);
            ui.label(RichText::new(title).font(theme::semibold(15.0)));
            ui.add_space(4.0);
            ui.label(text);
            ui.add_space(8.0);
            let buttons = [
                DialogButton::new(Role::Default, "Save", ""),
                DialogButton::new(Role::Destructive, dialogs::QUIT_UNSAVED, ""),
                DialogButton::new(Role::Cancel, "Cancel", ""),
            ];
            choice = theme::dialog_buttons(ui, &buttons);
        });
        match choice {
            // Carried on above once they are written.
            Some(0) => self.write_owed(true),
            Some(1) => {
                self.confirm = None;
                self.confirmed(Confirm::QuitNotes, ctx);
            }
            Some(_) => self.confirm = None,
            None => {}
        }
    }

    /// As the app goes, every bench done with: what still waits is written,
    /// tried for a short while where its take is being read.
    pub(super) fn notes_at_exit(&mut self) {
        for i in 0..self.bench_count() {
            self.with_bench(i, Self::note_leaves);
        }
        let picked = std::mem::take(&mut self.watches_view.note);
        self.owe_note(picked);
        let mut failed = None;
        let began = Instant::now();
        while began.elapsed() < e_stop::QUIT_WAIT {
            self.notes_owed.retain_mut(|n| {
                failed = n.write().err();
                n.waits()
            });
            if self.notes_owed.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let why = failed.unwrap_or_default();
        applog::warn(&format!("a take's note was not written: {why}"));
    }

    fn note_write(&mut self) {
        let mut n = std::mem::take(&mut self.bench.note);
        self.write_note(&mut n);
        self.bench.note = n;
    }

    /// Write what waits of `n`, its take's row in Watches with it; or say
    /// once why not.
    fn write_note(&mut self, n: &mut Note) {
        let words = n.dirty;
        let written = n.write();
        if words && !n.dirty {
            self.note_in_list(n);
        }
        match written {
            Ok(()) => n.failed = None,
            Err(e) => {
                let said = n.failed.is_some();
                n.failed = n.waits().then(Instant::now);
                if !said {
                    self.error(crate::take_note::failed(&e));
                }
            }
        }
    }

    /// The words of `n`, in its take's row in Watches.
    fn note_in_list(&mut self, n: &Note) {
        let (Some(home), Ok(Some(lib))) = (&n.home, &mut self.library) else {
            return;
        };
        for e in lib.watches.iter_mut().chain([&mut lib.unsorted]) {
            if home.parent() != Some(&e.dir.join(library::TAKES)) && home.parent() != Some(&e.dir) {
                continue;
            }
            for t in &mut e.takes {
                if home.file_name().is_some_and(|name| name == t.name.as_str()) {
                    t.notes = Some(n.words.clone()).filter(|w| !w.trim().is_empty());
                }
            }
        }
    }

    /// What is typed goes at the next chance, not waiting for a pause: at
    /// Stop, and as another tab shows.
    pub(super) fn note_typed(&mut self) {
        self.bench.note.typed = None;
    }

    /// The bench's sound is saved in `dir`: its note goes there now, before
    /// anything else reads the take or the sound goes.
    pub(super) fn note_saved_in(&mut self, dir: &Path) {
        self.note_follow();
        if self.bench.note.home.as_deref() != Some(dir) {
            self.note_kept_in(self.recording_dir(), dir.into());
        }
        if self.bench.note.waits() {
            self.note_write();
        }
    }

    /// A copy of the take, without its sound, was written in `dir`: its
    /// note goes with it, and stays here too.
    pub(super) fn note_copied_to(&mut self, dir: &Path) {
        if let Err(e) = self.bench.note.copy_to(dir) {
            self.error(crate::take_note::failed(&e));
        }
    }

    /// The take of sound no bench has any more, left in `kept`, was written
    /// in `dir`: its note goes there before `kept` is deleted.
    pub(super) fn left_note_to(&mut self, kept: &Path, dir: &Path) {
        if let Err(e) = Note::read(None, Some(kept.into())).copy_to(dir) {
            self.error(crate::take_note::failed(&e));
        }
    }

    /// `take` was deleted, and its note in Watches with it.
    pub(super) fn note_deleted(&mut self, take: &Path) {
        if self.watches_view.note.home.as_deref() == Some(take) {
            self.watches_view.note = Note::default();
        }
    }

    /// Each note here read again, as the watches are.
    pub(super) fn notes_look(&mut self) {
        for i in 0..self.bench_count() {
            self.with_bench(i, |a| a.bench.note.look());
        }
        self.watches_view.note.look();
    }

    /// The folder `from` is at `to` now, and the bench's note with it, and
    /// photos being picked for a take there.
    pub(super) fn note_moved(&mut self, from: &Path, to: &Path) {
        let v = &mut self.watches_view;
        let mut paths: Vec<_> = v.photos_for.iter_mut().collect();
        let off = std::iter::once(&mut v.note).chain(&mut self.notes_owed);
        for n in std::iter::once(&mut self.bench.note).chain(off) {
            paths.extend(n.home.iter_mut().chain(&mut n.photos));
        }
        for p in paths {
            if let Ok(rest) = p.strip_prefix(from) {
                *p = to.join(rest);
            }
        }
    }

    /// Whether the note here goes with sound not saved, or couldn't be
    /// written into its take.
    pub(super) fn note_unsaved(&self) -> bool {
        let n = &self.bench.note;
        n.unsaved() && n.has_any() || self.note_failed()
    }

    /// Whether there is a note here and no take for it.
    pub(super) fn note_alone(&self) -> bool {
        self.bench.note.home.is_none() && self.bench.note.has_any()
    }

    /// Whether what is written here couldn't be kept with its saved take.
    pub(super) fn note_failed(&self) -> bool {
        let n = &self.bench.note;
        !n.unsaved() && n.home.is_some() && n.failed.is_some() && n.waits()
    }

    /// What a question before throwing the take away says of its note:
    /// nothing where it is saved, or there is none.
    pub(super) fn note_lost_text(&self) -> Option<String> {
        let n = &self.bench.note;
        let (what, many) = match self.note_failed() {
            // Only what isn't in the take yet.
            true => named(n.dirty, !n.adding.is_empty()),
            false => n.named(),
        };
        let they = if many { "they" } else { "it" };
        if self.note_alone() {
            Some(format!(
                "There is no take yet to keep the {what} with, so {they} will be thrown away."
            ))
        } else if self.note_failed() {
            Some(format!(
                "The {what} couldn't be written to the take and will be thrown away."
            ))
        } else if self.note_unsaved() && self.rest_left().is_none() {
            let are = if many { "are" } else { "is" };
            Some(format!("Its {what} {are} kept or thrown away with it."))
        } else {
            None
        }
    }

    /// Why the note can't be written on the take on show, if it can't.
    fn note_refused(&self) -> Option<String> {
        let n = &self.bench.note;
        if n.home.is_none() {
            return self.note_opened().map(|_| NO_FOLDER.into());
        }
        let read_only = matches!(&self.library, Ok(Some(l)) if l.read_only.is_some());
        let ours = read_only && n.home.as_ref().is_some_and(|h| self.in_watches(h));
        let read_only = ours.then(|| watches::ONLY_READS.to_string());
        let unread = || Some(format!("The note can't be read: {}", n.unread.as_ref()?));
        read_only.or_else(unread)
    }

    /// Images dropped on the window while a note is drawn go on it:
    /// no desktop says where in the window they were dropped, and an image
    /// opens as nothing else. Whether they were taken.
    pub(super) fn drop_photos(&mut self, dropped: &[PathBuf]) -> bool {
        let drawn = std::mem::take(&mut self.notes_drawn);
        let images = !dropped.is_empty() && dropped.iter().all(|p| library::is_image(p));
        if drawn && images {
            let picked = self
                .note_picked()
                .filter(|_| self.watches_view.view == View::Watches);
            match picked {
                Some(take) => self.with_note_of(&take, |a| a.add_note_photos(dropped)),
                None => self.add_note_photos(dropped),
            }
        }
        drawn && images
    }

    /// The take picked on the page the Watches view shows.
    fn note_picked(&self) -> Option<PathBuf> {
        self.take_alone_picked(&self.open_group()?)
    }

    /// The take picked of `e`'s, where nothing is picked with it.
    fn take_alone_picked(&self, e: &library::WatchEntry) -> Option<PathBuf> {
        let rows = self.rows_picked(e);
        let [picked] = &rows[..] else { return None };
        let mut takes = e.takes.iter().map(|t| e.take_dir(t));
        takes.find(|dir| dir == picked)
    }

    fn add_note_photos(&mut self, files: &[PathBuf]) {
        match self.note_refused() {
            Some(why) => self.error(why),
            None => self.bench.note.adding.extend_from_slice(files),
        }
    }

    /// The pane's toolbar: Add Photos…, and its "?".
    pub(super) fn notes_tools(&mut self, ui: &mut egui::Ui, title: &str) {
        let refused = self.note_refused();
        let mut add = false;
        theme::pane_toolbar(ui, title, help::NOTES, |ui| {
            add |= theme::tool_words_button(ui, ADD_PHOTOS, ADD_HINT, refused.as_deref());
        });
        if add {
            self.ask_photos(self.bench.note.home.clone());
        }
    }

    /// Add Photos… on the note in `take`, or the bench's with no take yet:
    /// the photos picked go to the take where it is by then.
    fn ask_photos(&mut self, take: Option<PathBuf>) {
        self.watches_view.photos_for = take;
        let d = watches_pane::photos_dialog(PHOTOS_TITLE);
        self.pick(Picker::files(d, |a, files| {
            let take = a.watches_view.photos_for.take();
            let n = &a.bench.note;
            // With no take then, the one begun since has the note.
            if n.home == take || take.is_none() && n.live.is_some() {
                return a.add_note_photos(&files);
            }
            match take.filter(|t| t.is_dir()) {
                Some(take) => a.with_note_of(&take, |a| a.add_note_photos(&files)),
                None => a.error(PHOTOS_NOT_ADDED.into()),
            }
        }));
    }

    /// The picked take's note, at the far right of the Watches view: which
    /// take, then the parts of the pane.
    pub(super) fn take_note_column(&mut self, ui: &mut egui::Ui, e: &library::WatchEntry) {
        let picked = self.take_alone_picked(e);
        let t = (e.takes.iter()).find(|t| picked.as_ref() == Some(&e.take_dir(t)));
        let second = theme::pal(ui).text_secondary;
        watches::title_row(ui, "Note on This Take", None, |ui| {
            if let Some(t) = t {
                ui.label(RichText::new(watches::started_words(t)).color(second));
            }
        });
        let Some(take) = t.map(|t| e.take_dir(t)) else {
            ui.label(RichText::new("Pick a take to see its note.").color(second));
            return;
        };
        self.notes_drawn = true;
        let focus = std::mem::take(&mut self.watches_view.note_asked);
        let add = self.with_note_of(&take, |a| {
            let refused = a.note_refused();
            let r = a.note_box(ui, refused.as_deref(), COLUMN_BOX_H);
            if focus {
                r.request_focus();
            }
            a.note_photos(ui, refused.as_deref());
            ui.add_enabled(refused.is_none(), theme::secondary(ui, ADD_PHOTOS))
                .on_hover_text(ADD_HINT)
                .on_disabled_hover_text(refused.unwrap_or_default())
                .clicked()
        });
        if add {
            self.ask_photos(Some(take));
        }
        // The note of the take picked before this one.
        if !self.notes_owed.is_empty() {
            ui.ctx().request_repaint_after(AFTER_TYPING);
        }
    }

    pub(super) fn notes_pane(&mut self, ui: &mut egui::Ui) {
        self.notes_drawn = true;
        let refused = self.note_refused();
        let n = &self.bench.note;
        let photos = !n.photos.is_empty() || !n.adding.is_empty();
        let strip = if photos { PHOTOS_H } else { 0.0 };
        let h = (ui.available_height() - strip - 4.0).max(ui.spacing().interact_size.y);
        let salt = ("take note", n.home.is_some() && n.live.is_none());
        let area = theme::scroll(egui::ScrollArea::vertical());
        area.id_salt(salt).max_height(h).show(ui, |ui| {
            self.note_box(ui, refused.as_deref(), h);
        });
        self.note_photos(ui, refused.as_deref());
    }

    /// The box of the note's words, `h` points tall or as the words need;
    /// `refused`, why none can be typed.
    fn note_box(&mut self, ui: &mut egui::Ui, refused: Option<&str>, h: f32) -> egui::Response {
        let n = &mut self.bench.note;
        let edit = egui::TextEdit::multiline(&mut n.words)
            .id_salt(("take note words", &n.nth))
            .hint_text(refused.unwrap_or(BOX_HINT))
            .interactive(refused.is_none())
            .margin(egui::Margin::symmetric(10, 8));
        let r = ui.add_sized(Vec2::new(ui.available_width(), h), edit);
        if r.changed() {
            (n.dirty, n.typed) = (true, Some(Instant::now()));
        }
        if r.lost_focus() {
            n.typed = None;
        }
        if n.waits() {
            ui.ctx().request_repaint_after(AFTER_TYPING);
        }
        match refused {
            Some(why) => r.on_hover_text(why),
            None => r,
        }
    }

    /// The note's photos in a row, where it has any.
    fn note_photos(&mut self, ui: &mut egui::Ui, refused: Option<&str>) {
        let photos = [&self.bench.note.photos[..], &self.bench.note.adding].concat();
        if photos.is_empty() {
            return;
        }
        ui.add_space(4.0);
        let strip = watches::Strip {
            photos: &photos,
            of: "take",
            refused,
            not_copied: &self.bench.note.adding,
        };
        let act = watches::photo_strip(ui, &strip, &mut self.watches_view.thumbs);
        if let Some(watches::PhotoAction::Delete(photo)) = act {
            let n = &mut self.bench.note;
            match n.adding.iter().position(|p| *p == photo) {
                Some(i) => drop(n.adding.remove(i)),
                None => {
                    self.watches_view.take_ask = Some(watches::Ask::DeleteTakePhoto { photo });
                }
            }
        } else if let Some(act) = act {
            self.show_photo(act);
        }
    }

    /// Delete `photo` from the take it is on, asked about already.
    pub(super) fn delete_note_photo(&mut self, photo: &Path) {
        let Some(take) = photo.parent().and_then(Path::parent) else {
            return;
        };
        let deleted = self.with_note_of(take, |a| {
            let n = &mut a.bench.note;
            (n.photos.iter().any(|p| p == photo)).then(|| {
                let done = take_note::delete_photo(take, photo);
                n.photos = take_note::photos(take);
                done
            })
        });
        match deleted {
            Some(Ok(())) => {
                self.watches_view.thumbs.forget(photo);
                self.info_msg(format!("Deleted \"{}\".", file_name(photo)));
            }
            Some(Err(e)) => self.error(format!("The photo couldn't be deleted: {e}")),
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "notes_pane_tests.rs"]
mod tests;
