//! A take's note (#2222, #4832): the words the person writes on a take, and
//! the photos they add. Written only by the person (the Notes pane and
//! Note… in the app, `timegrapher watches note`), never by the program, and
//! never read into a figure: the take reads the same with or without them.
//!
//! In a take's folder, the words are its session file's top-level `notes`
//! and the photos are in `photos/`. Beside sound that isn't a saved take
//! yet, the words are in `note/note.txt` ([`kept_beside`]).

use crate::session::Manifest;
use crate::take;
use std::io;
use std::path::{Path, PathBuf};

/// The folder of the words beside sound not saved as a take yet. A folder,
/// so a save passes over it and writes the note its own way.
const BESIDE: &str = "note";
/// The words in it.
const WORDS: &str = "note.txt";

/// The words of the note on the take in `take`, or on sound not saved yet
/// in it: empty where it has none. An error where they can't be read, so
/// they are never taken for none and written over.
pub fn read_words(take: &Path) -> Result<String, String> {
    let read = |file: PathBuf| match crate::recorder::read_settled(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", file.display())),
    };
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
        None => Ok(read(take.join(BESIDE).join(WORDS))?.unwrap_or_default()),
    }
}

/// Write `words` as the note on the take in `take`; none, or only spaces,
/// removes it. With `unsaved`, `take` holds sound not saved as a take yet,
/// and its words are kept beside it: a session file there is a test's so
/// far, which comes and goes.
pub fn set_words(take: &Path, words: &str, unsaved: bool) -> Result<(), String> {
    match !unsaved && take.join(take::MANIFEST).is_file() {
        true => set_take_notes(take, words),
        false => write_beside(take, words),
    }
}

/// `words` kept beside the sound in `take`; with none, nothing is.
fn write_beside(take: &Path, words: &str) -> Result<(), String> {
    let dir = take.join(BESIDE);
    let file = dir.join(WORDS);
    let failed = |e: io::Error| format!("{}: {e}", file.display());
    if has_words(words) {
        crate::library::make_dir_in_place(&dir).map_err(failed)?;
        return crate::library::write_atomic(&file, words.as_bytes());
    }
    match std::fs::remove_file(&file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(failed(e)),
        _ => {}
    }
    // Refused while anything else is in it, as it should be.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// The words kept beside sound with no session file to hold them: none
/// where there are none, or they can't be read.
pub fn kept_beside(take: &Path) -> Option<String> {
    let words = std::fs::read_to_string(take.join(BESIDE).join(WORDS)).ok()?;
    has_words(&words).then_some(words)
}

/// The words kept beside the sound in `take` put into its session file,
/// where it has one that gives no note. Where it gives the same words, they
/// go: left, they would come back once an app that doesn't know them removes
/// that note. Other words stay, as nobody has been shown them.
pub fn put_in_file(take: &Path) -> Result<(), String> {
    match (kept_beside(take), read_take_notes(take)) {
        (Some(words), None) if take.join(take::MANIFEST).is_file() => set_take_notes(take, &words),
        (Some(words), Some(note)) if words == note => write_beside(take, ""),
        _ => Ok(()),
    }
}

/// The photos on the take in `take`, by name.
pub fn photos(take: &Path) -> Vec<PathBuf> {
    crate::library::photos_in(take)
}

/// Copy the image files `files` into the photos on the take in `take`, all
/// or none, as a watch's are ([`crate::library::Library::add_photos`]).
/// Returns the copies.
pub fn add_photos(take: &Path, files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut added = Vec::new();
    crate::library::keeping_reading(take, || {
        added = crate::library::copy_photos(&take.join(crate::library::PHOTOS), files)?;
        Ok(())
    })?;
    Ok(added)
}

/// Delete `photo`, one of the photos on the take in `take`.
pub fn delete_photo(take: &Path, photo: &Path) -> Result<(), String> {
    if !photos(take).iter().any(|f| f == photo) {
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

/// Write `notes` as the note on the take `take`, in its session file, the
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
        write_beside(take, "")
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
