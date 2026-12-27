//! The take a path belongs to (#1573): the session file in a take's
//! folder, or beside a sound file in one, and its entries for that path.
//! One rule for the app, the command line and MCP, so a sound file inside
//! a take is read with the take's lift, calibre and watch wherever it is
//! opened.

use std::path::{Path, PathBuf};

use crate::recording_order::as_kept;
use crate::session::{Manifest, RecordingEntry};
use crate::take::MANIFEST;

/// The folder a path's take would be in: the path itself when it is a
/// folder, else the folder the file is in, which is `.` for a bare file
/// name (#4044).
pub fn folder(path: &Path) -> Option<&Path> {
    if path.is_dir() {
        return Some(path);
    }
    let dir = path.parent()?;
    let bare = dir.as_os_str().is_empty();
    Some(if bare { Path::new(".") } else { dir })
}

/// The session file in `path`'s take folder ([`folder`]), parsed and with
/// its entries for `path`, with what was recorded under the painting of
/// that recording and no other's (#3961): none when there is no session
/// file or it doesn't list `path`. An error when the session file can't be
/// read, or its analysis settings are not ones a reading can be made with.
pub fn take_of(path: &Path) -> Result<Option<(Manifest, Vec<RecordingEntry>)>, String> {
    let Some(dir) = folder(path) else {
        return Ok(None);
    };
    let file = dir.join(MANIFEST);
    if !file.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut m: Manifest =
        toml::from_str(&text).map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    crate::recorder::keep_placed(dir, &text, &mut m);
    let entries: Vec<RecordingEntry> = m
        .recordings
        .iter()
        .filter(|e| lists(dir, &e.file, path))
        .cloned()
        .collect();
    if entries.is_empty() {
        return Ok(None);
    }
    m.validate_analysis_inputs()
        .map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    let of = |f: &String| entries.iter().all(|e| e.file == *f);
    m.recorded.retain(|r| r.file.as_ref().is_none_or(of));
    Ok(Some((m, entries)))
}

/// The files the session file in `dir` lists, in its order: none when it
/// has none or can't be read.
pub fn listed_order(dir: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).ok()?;
    let manifest: Manifest = toml::from_str(&text).ok()?;
    Some(manifest.recordings.into_iter().map(|e| e.file).collect())
}

/// The recordings to analyse for `path`: the file itself, or a folder's
/// WAV and FLAC files (the segments of one long recording) in the order
/// its session file lists them, then any it doesn't list in natural name
/// order ([`crate::recording_order::recordings_in`]).
pub fn recordings_in(path: &Path) -> Result<Vec<PathBuf>, String> {
    let listed = if path.is_dir() {
        listed_order(path).unwrap_or_default()
    } else {
        Vec::new()
    };
    crate::recording_order::recordings_in(path, &listed)
}

/// Whether `a` and `b`, each a sound file or a take's folder, are of one
/// take whose marks are saved over each other: the same file or folder by
/// any name, or a folder and a recording in it (#3943). Two recordings in
/// one folder are not: each saves its own entries. A WAV since kept as
/// FLAC is its FLAC; one still beside a FLAC of its name is that only
/// where they hold the same samples (#4102).
pub fn shares_marks(a: &Path, b: &Path) -> bool {
    if a == b || same(a, b) {
        return true;
    }
    let holds = |dir: &Path, file: &Path| {
        dir.is_dir() && recordings_in(dir).is_ok_and(|f| f.iter().any(|f| same(f, file)))
    };
    let (ka, kb) = (&as_kept(a), &as_kept(b));
    holds(ka, kb) || holds(kb, ka) || (ka == kb || same(ka, kb)) && is_kept(a, ka) && is_kept(b, kb)
}

/// Whether `p` is the sound at `kept` ([`as_kept`]): itself, a WAV gone
/// since, or one whose samples that FLAC holds.
fn is_kept(p: &Path, kept: &Path) -> bool {
    p == kept
        || match std::fs::File::open(p) {
            Ok(wav) => crate::flac::same_samples_file(&wav, kept).unwrap_or(false),
            Err(_) => !p.is_file(),
        }
}

/// Whether `a` and `b` are one file or folder on disk, a WAV that is gone
/// being the FLAC it was kept as ([`crate::audio::kept_path`], #4504). One
/// still there is itself, whatever a FLAC beside it holds.
pub fn same(a: &Path, b: &Path) -> bool {
    let at = |p: &Path| {
        let kept = crate::audio::kept_path(p);
        kept.as_deref().unwrap_or(p).canonicalize()
    };
    matches!((at(a), at(b)), (Ok(a), Ok(b)) if a == b)
}

/// Whether a session file in `dir` whose entry names `file` lists `path`:
/// the [`same`] file or folder, or the whole folder when `path` is the only
/// recording in it, as a take saved for a lone file lists it.
pub fn lists(dir: &Path, file: &str, path: &Path) -> bool {
    let named = dir.join(file);
    same(&named, path)
        || (path.is_dir()
            && recordings_in(path).is_ok_and(|files| files.iter().any(|p| same(p, &named))))
        || (!path.is_dir()
            && named.is_dir()
            && folder(path).is_some_and(|p| same(p, &named))
            && recordings_in(&named).is_ok_and(|f| f.len() == 1 && same(&f[0], path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A take is one by any name, a folder and a recording in it are one,
    /// and two recordings in a folder, or two folders, are not (#3943).
    #[test]
    fn a_folder_and_a_recording_in_it_share_their_marks() {
        let base = std::env::temp_dir().join(format!("otg-shares-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (one, two) = (base.join("one"), base.join("two"));
        for f in [one.join("a.wav"), one.join("b.wav"), two.join("a.wav")] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "").unwrap();
        }
        let shares = |a: &Path, b: &Path| {
            assert_eq!(shares_marks(a, b), shares_marks(b, a));
            shares_marks(a, b)
        };
        assert!(shares(&one, &two.join("..").join("one")));
        assert!(shares(&one, &one.join("a.wav")));
        assert!(shares(&one, &one.join("b.wav")));
        assert!(!shares(&one.join("a.wav"), &one.join("b.wav")));
        assert!(!shares(&one, &two));
        assert!(!shares(&one, &two.join("a.wav")));
        // Opened as a WAV, kept as FLAC since.
        std::fs::rename(two.join("a.wav"), two.join("a.flac")).unwrap();
        assert!(shares(&two, &two.join("a.wav")));
        assert!(shares(&two.join("a.flac"), &two.join("a.wav")));
        // A WAV beside a FLAC of its name is it only where the sound is
        // the same (#4102). Their folder reads the FLAC.
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let (wav, flac) = (base.join("DU.wav"), base.join("DU.flac"));
        let write = |n: i16, first: i16| {
            let mut w = hound::WavWriter::create(&wav, spec).unwrap();
            (0..n).for_each(|i| w.write_sample(i ^ first).unwrap());
            w.finalize().unwrap();
        };
        write(8_000, 0);
        crate::flac::encode_wav(&wav, &flac).unwrap();
        assert!(shares(&wav, &flac), "its own copy, the WAV left over");
        write(16_000, 0);
        assert!(!shares(&wav, &flac), "a longer one");
        write(8_000, 1);
        assert!(!shares(&wav, &flac), "another as long");
        assert!(shares(&wav, &wav) && shares(&base, &flac));
        std::fs::remove_file(&wav).unwrap();
        assert!(shares(&wav, &flac), "kept as FLAC since");
        // One gone from the disk is still the one it was.
        assert!(shares(&base.join("gone"), &base.join("gone")));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A WAV listed whose sound is now a FLAC lists that FLAC, by either
    /// name and as the folder; one still beside a FLAC of its name is
    /// itself alone (#4504).
    #[test]
    fn a_wav_kept_as_flac_is_still_listed() {
        let dir = std::env::temp_dir().join(format!("otg-lists-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (wav, flac) = (dir.join("du.wav"), dir.join("du.flac"));
        std::fs::write(&flac, "").unwrap();
        for path in [&flac, &wav, &dir] {
            assert!(lists(&dir, "du.wav", path), "{path:?}");
            assert!(lists(&dir, ".", path), "{path:?} of the folder");
            assert!(!lists(&dir, "dd.wav", path), "{path:?} is not dd");
        }
        assert!(lists(&dir, "du.flac", &wav));
        std::fs::write(&wav, "").unwrap();
        assert!(lists(&dir, "du.wav", &wav) && lists(&dir, "du.flac", &flac));
        assert!(!lists(&dir, "du.wav", &flac) && !lists(&dir, "du.flac", &wav));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
