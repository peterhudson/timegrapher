//! A take's notes (#2222, #4832): what the person writes on a take, and
//! the photos they add. Two of each: the public ones may go in a report,
//! the private ones never do. Written only by the person (the Notes pane
//! and Note… in the app, `timegrapher watches note`), never by the program,
//! and never read into a figure: the take reads the same with or without
//! them.
//!
//! In a take's folder:
//! - the public note is its session file's top-level `notes`; where the
//!   sound isn't a saved take yet, `public/note.txt` ([`kept_beside`]);
//! - the public photos are in `photos/`;
//! - the private note is `private/note.txt`, and its photos are in
//!   `private/photos/`. Files of their own, never a key of the session
//!   file: a report is made from that file, and version 1.3.0 refuses a
//!   key it doesn't know.

use crate::session::Manifest;
use crate::take;
use std::io;
use std::path::{Path, PathBuf};

/// Which of a take's two notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// May go in a report.
    Public,
    /// For the person only: never in a report, nor in a problem report.
    Private,
}

/// The folder of the private note and its photos in a take's.
const PRIVATE: &str = "private";
/// The folder of the public note of sound not saved as a take yet. A
/// folder, so a save passes over it and writes the note its own way.
const PUBLIC: &str = "public";
/// The words in either folder.
const WORDS: &str = "note.txt";

impl Part {
    pub const BOTH: [Part; 2] = [Part::Public, Part::Private];

    /// The folder of a take's that holds this note's photos folder.
    fn home(self, take: &Path) -> PathBuf {
        match self {
            Part::Public => take.to_path_buf(),
            Part::Private => take.join(PRIVATE),
        }
    }
}

/// The words of `part` of the note on the take in `take`, or on sound not
/// saved yet in it: empty where it has none. An error where it can't be
/// read, so it is never taken for none and written over.
pub fn read_words(take: &Path, part: Part) -> Result<String, String> {
    let read = |file: PathBuf| match std::fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", file.display())),
    };
    if part == Part::Private {
        return Ok(read(take.join(PRIVATE).join(WORDS))?.unwrap_or_default());
    }
    let file = take.join(take::MANIFEST);
    let listed = match read(file.clone())? {
        Some(text) => {
            let m = toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            take_notes(&m)
        }
        None => None,
    };
    match listed {
        Some(words) => Ok(words),
        None => Ok(read(take.join(PUBLIC).join(WORDS))?.unwrap_or_default()),
    }
}

/// Write `words` as `part` of the note on the take in `take`; none, or
/// only spaces, removes it. With `unsaved`, `take` holds sound not saved
/// as a take yet, and its public words are kept beside it: a session file
/// there is a test's so far, which comes and goes.
pub fn set_words(take: &Path, part: Part, words: &str, unsaved: bool) -> Result<(), String> {
    match part {
        Part::Private => {
            crate::library::keeping_reading(take, || write_words(&take.join(PRIVATE), words))
        }
        Part::Public if !unsaved && take.join(take::MANIFEST).is_file() => {
            set_take_notes(take, words)
        }
        Part::Public => write_words(&take.join(PUBLIC), words),
    }
}

/// `words` as [`WORDS`] in `dir`, made where it isn't there; with none, the
/// file goes, and the folder once nothing else is in it.
fn write_words(dir: &Path, words: &str) -> Result<(), String> {
    let file = dir.join(WORDS);
    let failed = |e: io::Error| format!("{}: {e}", file.display());
    if has_words(words) {
        crate::library::make_dir_in_place(dir).map_err(failed)?;
        return crate::library::write_atomic(&file, words.as_bytes());
    }
    match std::fs::remove_file(&file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(failed(e)),
        _ => {}
    }
    // Refused while photos are in it, as it should be.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// The public words kept beside sound with no session file to hold them:
/// none where there are none, or they can't be read.
pub fn kept_beside(take: &Path) -> Option<String> {
    let words = std::fs::read_to_string(take.join(PUBLIC).join(WORDS)).ok()?;
    has_words(&words).then_some(words)
}

/// The public words kept beside the sound in `take` put into its session
/// file, where it has one that gives no note.
pub fn put_in_file(take: &Path) -> Result<(), String> {
    match (kept_beside(take), read_take_notes(take)) {
        (Some(words), None) if take.join(take::MANIFEST).is_file() => set_take_notes(take, &words),
        _ => Ok(()),
    }
}

/// The photos of `part` of the note on the take in `take`, by name.
pub fn photos(take: &Path, part: Part) -> Vec<PathBuf> {
    crate::library::photos_in(&part.home(take))
}

/// Copy the image files `files` into the photos of `part` of the note on
/// the take in `take`, all or none, as a watch's are
/// ([`crate::library::Library::add_photos`]). Returns the copies.
pub fn add_photos(take: &Path, part: Part, files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    // A take moved or deleted meanwhile isn't made again by its photos.
    if !take.is_dir() {
        return Err(format!(
            "the folder {} isn't there any more",
            take.display()
        ));
    }
    let home = part.home(take);
    let mut added = Vec::new();
    crate::library::keeping_reading(take, || {
        crate::library::make_dir_in_place(&home).map_err(|e| format!("{}: {e}", home.display()))?;
        added = crate::library::copy_photos(&home.join(crate::library::PHOTOS), files)?;
        Ok(())
    })?;
    Ok(added)
}

/// Delete `photo`, one of the photos on the take in `take`.
pub fn delete_photo(take: &Path, photo: &Path) -> Result<(), String> {
    if !Part::BOTH
        .iter()
        .any(|&p| photos(take, p).iter().any(|f| f == photo))
    {
        return Err(format!("{} is not a photo of this take", photo.display()));
    }
    crate::library::keeping_reading(take, || {
        std::fs::remove_file(photo).map_err(|e| format!("Deleting {}: {e}", photo.display()))
    })
}

/// The note on a take, as its session file gives it: none where it has
/// none, or one that is empty or only spaces.
pub fn take_notes(m: &Manifest) -> Option<String> {
    m.notes.clone().filter(|n| has_words(n))
}

/// A note that is empty or only spaces is none.
fn has_words(note: &str) -> bool {
    !note.trim().is_empty()
}

/// The note on the take in `take`, read from its session file now:
/// none where it has none, or the file can't be read.
pub fn read_take_notes(take: &Path) -> Option<String> {
    let text = std::fs::read_to_string(take.join(take::MANIFEST)).ok()?;
    take_notes(&toml::from_str(&text).ok()?)
}

/// Write `notes` as the public note on the take `take`, in its session file, the
/// rest of the file and its comments kept: an empty one, or one of only
/// spaces, removes it. The take's kept reading stays kept, since a note
/// changes nothing it is read from.
pub fn set_take_notes(take: &Path, notes: &str) -> Result<(), String> {
    let file = take.join(take::MANIFEST);
    crate::library::keeping_reading(take, || {
        let text =
            crate::recorder::read_settled(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e| format!("{}: {e}", file.display()))?;
        if has_words(notes) {
            set_top(&mut doc, notes);
        } else {
            doc.remove("notes");
        }
        crate::library::write_atomic(&file, doc.to_string().as_bytes())?;
        // Kept beside the sound before it had a session file: this is the
        // note now.
        write_words(&take.join(PUBLIC), "")
    })
}

/// `notes` as the top-level `notes` of `doc`: in its place when it has
/// one, else with the other top-level keys, never inside a
/// `[[recording]]`.
fn set_top(doc: &mut toml_edit::DocumentMut, notes: &str) {
    doc.insert("notes", toml_edit::value(notes));
}

/// The session file `new` that a save writes into the take at `dest`,
/// with the note the take there has carried over, when `new` gives none:
/// a save of the take from the Bench, made from what the Bench holds,
/// keeps a note written on it in Watches since (#2222). `new` as it is
/// where `dest` has no session file or no note, or `new` can't be read.
/// An error where the one there can't be read, waiting for it as every
/// other save does: it may hold a note the save would lose (#4004). One
/// that reads but is no session file, with no `notes` in it, is replaced.
pub(crate) fn carried(dest: &Path, new: &[u8]) -> io::Result<Vec<u8>> {
    let file = dest.join(take::MANIFEST);
    let failed = |e: &dyn std::fmt::Display| {
        // A TOML error ends its last line, and more is said after this.
        let (file, e) = (file.display(), e.to_string());
        format!(
            "{file} can't be read, and may hold a note: {}",
            e.trim_end()
        )
    };
    let text = match crate::recorder::read_settled(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(new.to_vec()),
        Err(e) => return Err(io::Error::new(e.kind(), failed(&e))),
    };
    if !text.contains("notes") {
        return Ok(new.to_vec());
    }
    let there: toml_edit::DocumentMut =
        (text.parse()).map_err(|e: toml_edit::TomlError| io::Error::other(failed(&e)))?;
    let note = there.get("notes").and_then(|n| n.as_str());
    let Some(note) = note.filter(|n| has_words(n)) else {
        return Ok(new.to_vec());
    };
    let Some(mut doc) = std::str::from_utf8(new)
        .ok()
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
    else {
        return Ok(new.to_vec());
    };
    if doc.get("notes").is_some() {
        return Ok(new.to_vec());
    }
    set_top(&mut doc, note);
    Ok(doc.to_string().into_bytes())
}

#[cfg(test)]
#[path = "take_note_tests.rs"]
mod tests;
