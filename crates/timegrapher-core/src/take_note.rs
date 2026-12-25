//! A take's note (#2222): one free-text note the person writes on a take,
//! kept as its session file's top-level `notes`. Written only by the
//! person (Note… in the app, `timegrapher watches note`), never by the
//! program, and never read into a figure: the take reads the same with or
//! without it.

use crate::session::Manifest;
use crate::take;
use std::io;
use std::path::Path;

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
        crate::library::write_atomic(&file, doc.to_string().as_bytes())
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
