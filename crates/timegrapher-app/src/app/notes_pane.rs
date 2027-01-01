//! The Notes pane (#4832): the note on the bench's take, its words and its
//! photos, written as the take runs. There is no Save: words go to the take
//! shortly after typing stops. Where the take can't be written just then
//! (a save of it, or a read), they stay here and go once it can.
//!
//! What the note is and where it is kept is core's
//! ([`timegrapher_core::take_note`]). This follows the take: from the bench
//! before Listen, to the unsaved sound, to the take it is saved in.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use timegrapher_core::take_note;

/// How long after the last key the words are written, and after a write
/// that failed the next is tried.
const AFTER_TYPING: Duration = Duration::from_secs(1);
/// The photos' row under the box, points: a tile and its gap.
const PHOTOS_H: f32 = watches::PHOTO_H + 8.0;

const BOX_HINT: &str = "Work done, what you saw, the room: anything the figures can't say";
const ADD_PHOTOS: &str = "Add Photos\u{2026}";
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

/// The note on a bench's take, as the pane has it.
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
                n.goes_to(live, home);
            }
            home => {
                self.note_leaves();
                let owed = self.notes_owed.iter().position(|o| o.home == home);
                self.bench.note = match owed.filter(|_| home.is_some()) {
                    Some(i) => self.notes_owed.remove(i),
                    None => Note::read(live, home),
                };
            }
        }
    }

    /// The take goes from the bench: what of its note isn't written yet
    /// waits for the take to be free. What was written with no take stays,
    /// for the next one.
    pub(super) fn note_leaves(&mut self) {
        if self.bench.note.home.is_none() {
            return;
        }
        let n = std::mem::take(&mut self.bench.note);
        if n.waits() && n.home.as_ref().is_some_and(|h| h.is_dir()) {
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
            let mut notes = std::iter::once(&a.bench.note).chain(&a.notes_owed);
            let waits = notes.any(|n| n.waits() && n.home.as_deref() == Some(take));
            (waits && a.note_held(take)).then_some(())
        })
        .is_some()
    }

    /// What no bench has any more, written where its take is free: with
    /// `now` whether due or not.
    fn write_owed(&mut self, now: bool) {
        for mut n in std::mem::take(&mut self.notes_owed) {
            let Some(home) = n.home.clone().filter(|h| h.is_dir()) else {
                continue; // deleted with its take
            };
            if !(now || n.due()) || self.note_held(&home) {
                self.notes_owed.push(n);
            } else if let Err(e) = n.write() {
                let said = n.failed.replace(Instant::now()).is_some();
                if n.waits() {
                    self.notes_owed.push(n);
                }
                if !said {
                    self.error(crate::take_note::failed(&e));
                }
            }
        }
    }

    /// As the app goes, every bench done with: what still waits is written,
    /// tried for a short while where its take is being read.
    pub(super) fn notes_at_exit(&mut self) {
        for i in 0..self.bench_count() {
            self.with_bench(i, Self::note_leaves);
        }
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
        let words = self.bench.note.dirty;
        let written = self.bench.note.write();
        if words && !self.bench.note.dirty {
            self.note_in_list();
        }
        match written {
            Ok(()) => self.bench.note.failed = None,
            Err(e) => {
                let n = &mut self.bench.note;
                let said = n.failed.is_some();
                n.failed = n.waits().then(Instant::now);
                if !said {
                    self.error(crate::take_note::failed(&e));
                }
            }
        }
    }

    /// The words written on the take, in its row in Watches.
    fn note_in_list(&mut self) {
        let n = &self.bench.note;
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
            self.bench.note.goes_to(self.recording_dir(), dir.into());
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

    /// Each bench's note read again as the watches are: it may have been
    /// changed since, in Take Note, by the CLI or another copy of the app.
    /// Not one with words of its own still to write.
    pub(super) fn notes_look(&mut self) {
        for i in 0..self.bench_count() {
            self.with_bench(i, |a| {
                let n = &mut a.bench.note;
                if n.home.is_some() && !n.unsaved() && !n.waits() {
                    // The same note, so the box keeps the keyboard.
                    let nth = std::mem::take(&mut n.nth);
                    *n = Note::read(n.live.take(), n.home.take());
                    n.nth = nth;
                }
            });
        }
    }

    /// The folder `from` is at `to` now, and the bench's note with it.
    pub(super) fn note_moved(&mut self, from: &Path, to: &Path) {
        for n in std::iter::once(&mut self.bench.note).chain(&mut self.notes_owed) {
            for p in n.home.iter_mut().chain(&mut n.photos) {
                if let Ok(rest) = p.strip_prefix(from) {
                    *p = to.join(rest);
                }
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

    /// Images dropped on the window while the pane is drawn go on the note:
    /// no desktop says where in the window they were dropped, and an image
    /// opens as nothing else. Whether they were taken.
    pub(super) fn drop_photos(&mut self, dropped: &[PathBuf]) -> bool {
        let drawn = std::mem::take(&mut self.notes_drawn);
        let images = !dropped.is_empty() && dropped.iter().all(|p| library::is_image(p));
        if drawn && images {
            self.add_note_photos(dropped);
        }
        drawn && images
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
            let home = self.bench.note.home.clone();
            let live = self.bench.note.live.clone();
            let d = watches_pane::photos_dialog("Add Photos of the Take");
            self.pick(Picker::files(d, move |a, files| {
                // The take it was asked for, or the same sound saved since.
                let n = &a.bench.note;
                if n.home == home || live.is_some() && n.live == live {
                    a.add_note_photos(&files);
                }
            }));
        }
    }

    pub(super) fn notes_pane(&mut self, ui: &mut egui::Ui) {
        self.notes_drawn = true;
        let refused = self.note_refused();
        let photos = [&self.bench.note.photos[..], &self.bench.note.adding].concat();
        let strip = if photos.is_empty() { 0.0 } else { PHOTOS_H };
        let h = (ui.available_height() - strip - 4.0).max(ui.spacing().interact_size.y);
        let n = &mut self.bench.note;
        let salt = ("take note", n.home.is_some() && n.live.is_none());
        let area = theme::scroll(egui::ScrollArea::vertical());
        area.id_salt(salt).max_height(h).show(ui, |ui| {
            let edit = egui::TextEdit::multiline(&mut n.words)
                .id_salt(("take note words", &n.nth))
                .hint_text(refused.as_deref().unwrap_or(BOX_HINT))
                .interactive(refused.is_none())
                .margin(egui::Margin::symmetric(10, 8));
            let size = Vec2::new(ui.available_width(), h);
            let r = ui.add_sized(size, edit);
            if r.changed() {
                (n.dirty, n.typed) = (true, Some(Instant::now()));
            }
            if r.lost_focus() {
                n.typed = None;
            }
            if let Some(why) = &refused {
                r.on_hover_text(why);
            }
        });
        if n.waits() {
            ui.ctx().request_repaint_after(AFTER_TYPING);
        }
        if photos.is_empty() {
            return;
        }
        ui.add_space(4.0);
        let strip = watches::Strip {
            photos: &photos,
            of: "take",
            refused: refused.as_deref(),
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
        let deleted = self.any_bench(|a| {
            let n = &mut a.bench.note;
            let home = n
                .home
                .clone()
                .filter(|_| n.photos.iter().any(|p| p == photo))?;
            let done = take_note::delete_photo(&home, photo);
            n.photos = take_note::photos(&home);
            Some(done)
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
