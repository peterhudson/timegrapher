//! Physical recording files in the desktop's established joining order.
//!
//! Callers parse their session manifest and pass its file entries. This
//! module chooses only file order; it does not apply measurement settings,
//! position intervals, clock corrections or break mappings.

use std::path::{Path, PathBuf};

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Where the order `files` are joined in disagrees with when they were
/// written: a file whose modification time is earlier than the one before
/// it by more than that file's own length. Said so the order can be
/// checked, not changed. None for a take's own segments, which its
/// `session.json` lists in order ([`crate::breaks::are_take_segments`]):
/// an hour kept as FLAC later is written after the hours that follow it.
/// The app says it when it opens a folder, the command line as a note
/// (#1203).
pub fn order_warning(files: &[PathBuf]) -> Option<String> {
    let segments: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    if crate::breaks::are_take_segments(&segments) {
        return None;
    }
    let when = |f: &PathBuf| std::fs::metadata(f).and_then(|m| m.modified()).ok();
    let length = |f: &PathBuf| {
        crate::audio::info(f)
            .ok()
            .and_then(|i| i.frames.map(|n| n as f64 / i.sample_rate.max(1) as f64))
    };
    for pair in files.windows(2) {
        let (Some(a), Some(b)) = (when(&pair[0]), when(&pair[1])) else {
            continue;
        };
        let Ok(back) = a.duration_since(b) else {
            continue;
        };
        if back.as_secs_f64() > length(&pair[0]).unwrap_or(0.0) {
            return Some(format!(
                "{} was written before {}, which comes ahead of it: check the order the files \
                 are joined in.",
                file_name(&pair[1]),
                file_name(&pair[0])
            ));
        }
    }
    None
}

/// One explicit path unchanged (a WAV gone but kept as FLAC as its FLAC),
/// or a folder's direct WAV/FLAC files.
/// Existing files listed by the manifest come first, then unlisted files
/// in natural name order. Missing, nested and whole-folder entries do not
/// rank files; repeated entries rank a physical file only once.
///
/// A WAV whose name is also there as a FLAC (`audio-001.wav` beside
/// `audio-001.flac`) is the same sound kept as FLAC (#503): the FLAC is
/// read and the WAV left out, and an entry naming the WAV ranks the FLAC.
/// A FLAC only takes its name once it is checked against the WAV
/// ([`crate::flac::encode_wav`]), so the WAV is left over until deleted.
/// A take's last file is left out while it is still empty ([`only_begun`]).
pub fn recordings_in(path: &Path, listed: &[String]) -> Result<Vec<PathBuf>, String> {
    if !path.is_dir() {
        return in_folder(path, listed, Vec::new());
    }
    in_folder(path, listed, names_seen(path)?)
}

/// The names in the folder `path`, no hour of a take missed while it is
/// kept as FLAC ([`seen_in`]).
pub(crate) fn names_seen(path: &Path) -> Result<Vec<PathBuf>, String> {
    seen_in(|| names_in(path))
}

/// What the folder `path` lists now, read once.
fn names_in(path: &Path) -> Result<Vec<PathBuf>, String> {
    Ok(std::fs::read_dir(path)
        .map_err(|e| format!("Can't read the folder {}: {e}", path.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect())
}

/// The names a folder lists, by `list` asked twice, each name once. One
/// listing can miss an hour kept as FLAC while it runs: past the FLAC's
/// name before it is taken, and at the WAV's after that is deleted, as
/// happened on Windows (#2945). That FLAC is in place by the listing's
/// end, so the next one names it.
fn seen_in(mut list: impl FnMut() -> Result<Vec<PathBuf>, String>) -> Result<Vec<PathBuf>, String> {
    let mut seen = list()?;
    seen.extend(list()?);
    seen.sort();
    seen.dedup();
    Ok(seen)
}

/// The file an hour is read from: its FLAC once it is kept as FLAC
/// (#503), whether or not its WAV is deleted yet; any other path as it
/// is. A take's hour can be kept as FLAC while it is read (the recorder
/// keeps the hour closed at a Stop so on a thread of its own, #2945).
pub(crate) fn as_kept(p: &Path) -> PathBuf {
    let f = crate::flac::flac_path(p);
    match crate::flac::is_wav(p) && f.is_file() {
        true => f,
        false => p.to_path_buf(),
    }
}

/// The file `p` is read from ([`as_kept`]) when it is there. Looked at
/// again when it isn't: a WAV kept as FLAC meanwhile is gone only after
/// its FLAC took its name (#2945).
fn kept_file(p: &Path) -> Option<PathBuf> {
    let there = |k: PathBuf| k.is_file().then_some(k);
    there(as_kept(p)).or_else(|| there(as_kept(p)))
}

/// Whether the WAV `p` is kept as a FLAC that `seen` lists too, however
/// its name is cased there: the hour is read from that FLAC as the
/// listing spells it, and `p` is left out (#503). Only a FLAC the WAV's
/// own name reaches ([`crate::flac::flac_path`]) counts, so on a disk
/// that tells case apart `x.FLAC` beside `x.wav` is a file of its own.
fn twin_listed(p: &Path, seen: &[PathBuf]) -> bool {
    let flac = crate::flac::flac_path(p);
    crate::flac::is_wav(p)
        && flac.is_file()
        && seen.iter().any(|q| {
            q.parent() == flac.parent()
                && (q.file_name().and_then(|n| n.to_str()))
                    .zip(flac.file_name().and_then(|n| n.to_str()))
                    .is_some_and(|(q, f)| q.eq_ignore_ascii_case(f))
        })
}

/// [`recordings_in`], the folder `path` holding `seen` as its listings
/// read it ([`seen_in`]). A WAV a listing saw that is kept as FLAC by the
/// time it is looked at ([`kept_file`]) is read as that FLAC, never left
/// out with the FLAC not yet listed (#2945); one whose FLAC a listing
/// names too is left out ([`twin_listed`]), so each hour is read once.
fn in_folder(path: &Path, listed: &[String], seen: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    if !path.is_dir() {
        // A WAV named that is there is the one read, as every reader of
        // one file reads it ([`crate::audio::kept`]): a FLAC of its name
        // may be another recording (#3402). One gone is read as its FLAC.
        let there = path.is_file();
        return Ok(vec![if there { path.into() } else { as_kept(path) }]);
    }
    let mut files: Vec<PathBuf> = seen
        .iter()
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("flac"))
        })
        .filter(|p| !twin_listed(p, &seen))
        .filter_map(|p| kept_file(p))
        .collect();
    if files.is_empty() {
        return Err(format!(
            "There are no WAV or FLAC files in {}.",
            path.display()
        ));
    }
    files.sort_by(|a, b| natural_order(&file_name(a), &file_name(b)));
    let mut names: Vec<String> = Vec::new();
    for entry in listed {
        let file = kept_file(&path.join(entry));
        if let Some(file) = file.filter(|f| f.parent().is_some_and(|parent| parent == path)) {
            let name = file_name(&file);
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    // Stable sorting retains natural order among unlisted files.
    files.sort_by_key(|file| {
        names
            .iter()
            .position(|name| name == &file_name(file))
            .unwrap_or(usize::MAX)
    });
    if matches!(&files[..], [.., before, last] if only_begun(before, last)) {
        files.pop();
    }
    Ok(files)
}

/// Whether `last`, a take's last file, had only just begun, after the file
/// `before`, when its program stopped: it is empty, as its header is
/// written with its first sound, so there is nothing in it to read
/// (#4373). The take's `session.json` then lists `before` and not `last`.
/// An empty file anywhere else, one it lists, or one with no such list to
/// tell by, may be sound lost, and is still refused by its readers.
fn only_begun(before: &Path, last: &Path) -> bool {
    let empty = |p: &Path| p.metadata().is_ok_and(|m| m.len() == 0);
    if !crate::audio::recorded(last) || !empty(last) || empty(before) {
        return false;
    }
    let record = last.with_file_name(crate::take::RECORD);
    let Ok(Some(about)) = crate::breaks::read_session(&record) else {
        return false;
    };
    let kept = |name: &str| crate::flac::kept_name(Path::new(name));
    let listed = |file: &Path| {
        let segments = about["segments"].as_array().into_iter().flatten();
        let mut names = segments.filter_map(|s| s.as_str());
        names.any(|s| kept(s) == kept(&file_name(file)))
    };
    listed(before) && !listed(last)
}

/// Numbers in names count as numbers, without integer overflow. Otherwise
/// compare ignoring case, with the original spelling as the final tie break.
pub fn natural_order(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some((d, run)) if *d == digit => run.push(c),
                _ => out.push((digit, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for ((da, ra), (db, rb)) in ca.iter().zip(&cb) {
        let o = match (da, db) {
            (true, true) => {
                let (ta, tb) = (ra.trim_start_matches('0'), rb.trim_start_matches('0'));
                ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb))
            }
            _ => ra.to_lowercase().cmp(&rb.to_lowercase()),
        };
        if o.is_ne() {
            return o;
        }
    }
    ca.len().cmp(&cb.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("tg-recording-order-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn file(&self, name: &str) {
            std::fs::write(self.0.join(name), []).unwrap();
        }
        fn names(&self, listed: &[&str]) -> Vec<String> {
            recordings_in(
                &self.0,
                &listed.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
            .unwrap()
            .iter()
            .map(|p| file_name(p))
            .collect()
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_hour_kept_as_flac_is_read_once_in_its_place() {
        let f = Folder::new();
        for n in [
            "audio-001.wav",
            "audio-001.flac",
            "audio-002.wav",
            "audio-003.flac",
        ] {
            f.file(n);
        }
        // Mid-swap: the hour's WAV beside its checked FLAC is left out.
        assert_eq!(
            f.names(&[]),
            ["audio-001.flac", "audio-002.wav", "audio-003.flac"]
        );
        // A session file written while the hours were WAVs still ranks
        // them: an entry naming a WAV kept as FLAC ranks the FLAC.
        let listed = ["audio-003.wav", "audio-002.wav", "audio-001.wav"];
        assert_eq!(
            f.names(&listed),
            ["audio-003.flac", "audio-002.wav", "audio-001.flac"]
        );
        // A FLAC alone, named by its WAV's name, is still a FLAC.
        std::fs::remove_file(f.0.join("audio-001.wav")).unwrap();
        assert_eq!(
            f.names(&listed),
            ["audio-003.flac", "audio-002.wav", "audio-001.flac"]
        );
        // A file named on its own: a WAV kept as FLAC is its FLAC.
        let one = |n: &str| {
            recordings_in(&f.0.join(n), &[])
                .unwrap()
                .iter()
                .map(|p| file_name(p))
                .collect::<Vec<_>>()
        };
        assert_eq!(one("audio-001.wav"), ["audio-001.flac"]);
        assert_eq!(one("audio-002.wav"), ["audio-002.wav"]);
        // A FLAC with no WAV twin and other names are as they were.
        f.file("other.wav");
        assert_eq!(
            f.names(&[]),
            [
                "audio-001.flac",
                "audio-002.wav",
                "audio-003.flac",
                "other.wav"
            ]
        );
    }

    /// The folder read while an hour is kept as FLAC (#2945): the listing
    /// saw the hour's WAV alone, and by the time it is looked at its FLAC
    /// has taken its name, with the WAV still there or already deleted.
    /// The hour is read as its FLAC, once, whatever the listing saw; a WAV
    /// gone with no FLAC is left out as before.
    #[test]
    fn an_hour_kept_as_flac_while_the_folder_is_read_is_read_as_its_flac() {
        let f = Folder::new();
        for n in ["audio-001.flac", "audio-002.wav"] {
            f.file(n);
        }
        let seen = |names: &[&str]| names.iter().map(|n| f.0.join(n)).collect();
        let names = |seen: Vec<PathBuf>| -> Result<Vec<String>, String> {
            Ok(in_folder(&f.0, &[], seen)?
                .iter()
                .map(|p| file_name(p))
                .collect())
        };
        let read = |v: &[&str]| Ok(v.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        // Listed before the FLAC took its name; looked at once the WAV
        // went.
        assert_eq!(names(seen(&["audio-001.wav"])), read(&["audio-001.flac"]));
        assert_eq!(
            names(seen(&["audio-001.wav", "audio-002.wav"])),
            read(&["audio-001.flac", "audio-002.wav"])
        );
        // Listed after the FLAC took its name, before the WAV went: both.
        assert_eq!(
            names(seen(&["audio-001.wav", "audio-001.flac", "audio-002.wav"])),
            read(&["audio-001.flac", "audio-002.wav"])
        );
        // Looked at after the FLAC took its name, before the WAV went.
        f.file("audio-001.wav");
        assert_eq!(names(seen(&["audio-001.wav"])), read(&["audio-001.flac"]));
        std::fs::remove_file(f.0.join("audio-001.wav")).unwrap();
        // A WAV gone with no FLAC: left out, as any file gone is.
        assert_eq!(
            names(seen(&["audio-003.wav", "audio-002.wav"])),
            read(&["audio-002.wav"])
        );
        assert!(names(seen(&["audio-003.wav"])).is_err());
        // Through the folder read itself: as before.
        assert_eq!(f.names(&[]), ["audio-001.flac", "audio-002.wav"]);
        // One hour, whichever side of the keep it was named on.
        assert_eq!(
            as_kept(&f.0.join("audio-001.wav")),
            f.0.join("audio-001.flac")
        );
        assert_eq!(
            as_kept(&f.0.join("audio-002.wav")),
            f.0.join("audio-002.wav")
        );
    }

    /// The folder's two listings as each could see an hour being kept as
    /// FLAC (#2945). An hour the first missed whole is read from the
    /// second: the only one of a short take, which said there were no
    /// files, and one of several, which was left out with nothing said.
    /// A WAV the first named, gone by the second, is its FLAC, once.
    #[test]
    fn an_hour_one_listing_missed_is_read_from_the_other() {
        let read = |there: &[&str], first: &[&str], second: &[&str]| {
            let f = Folder::new();
            there.iter().for_each(|n| f.file(n));
            let mut listings = [first, second].into_iter();
            let seen = seen_in(|| {
                let names = listings.next().expect("two listings");
                Ok(names.iter().map(|n| f.0.join(n)).collect())
            });
            let files = in_folder(&f.0, &[], seen.unwrap()).unwrap();
            files.iter().map(|p| file_name(p)).collect::<Vec<_>>()
        };
        let one = ["audio-001.flac"];
        assert_eq!(read(&one, &["audio-001.flac.part"], &one), one);
        let hours = ["audio-001.flac", "audio-002.flac", "audio-003.flac"];
        for missed in 0..hours.len() {
            let mut first = hours.to_vec();
            first.remove(missed);
            assert_eq!(read(&hours, &first, &hours), hours, "hour {missed} missed");
        }
        assert_eq!(read(&hours, &hours[1..], &hours[..2]), hours, "one each");
        let wav = ["audio-001.flac", "audio-002.flac", "audio-003.wav"];
        assert_eq!(read(&hours, &wav, &hours), hours, "gone by the second");
        assert_eq!(read(&hours, &wav, &wav), hours, "gone after both");
        assert_eq!(read(&wav, &wav, &wav), wav, "there, listed twice");
        let gone = ["audio-001.flac", "audio-002.flac", "audio-004.wav"];
        assert_eq!(read(&hours[..2], &gone, &hours[..2]), hours[..2]);
    }

    /// A WAV named on its own is the one read, whatever a FLAC of its name
    /// holds (#3402); once it is gone, that FLAC.
    #[test]
    fn a_named_wav_is_the_one_read() {
        let f = Folder::new();
        for n in ["DU.wav", "DU.flac"] {
            f.file(n);
        }
        let read = |n: &str| recordings_in(&f.0.join(n), &[]).unwrap();
        assert_eq!(read("DU.wav"), [f.0.join("DU.wav")]);
        assert_eq!(read("DU.flac"), [f.0.join("DU.flac")]);
        std::fs::remove_file(f.0.join("DU.wav")).unwrap();
        assert_eq!(read("DU.wav"), [f.0.join("DU.flac")]);
    }

    /// A WAV beside its FLAC twin cased otherwise (`x.wav`, `x.FLAC`):
    /// on a disk that ignores case the FLAC is its twin and the hour is
    /// read once, as the listing spells it; on one that tells case apart
    /// they are two files, both read (Felix 60 on #2961).
    #[test]
    fn a_twin_cased_otherwise_is_read_once_where_the_disk_ignores_case() {
        let f = Folder::new();
        for n in ["x.wav", "x.FLAC"] {
            f.file(n);
        }
        let ignores_case = f.0.join("x.flac").is_file();
        let want: &[&str] = match ignores_case {
            true => &["x.FLAC"],
            false => &["x.FLAC", "x.wav"],
        };
        assert_eq!(f.names(&[]), want, "ignores case: {ignores_case}");
    }

    #[test]
    fn natural_comparison_retains_desktop_numeric_case_and_tie_rules() {
        use std::cmp::Ordering::{Equal, Less};
        for (a, b) in [
            ("part2.wav", "part10.wav"),
            ("take_part01-099", "take_part02-001"),
            ("A.wav", "b.wav"),
            ("part02.wav", "part2.wav"),
            ("A.wav", "a.wav"),
            (
                "part999999999999999999999999999999",
                "part1000000000000000000000000000000",
            ),
        ] {
            assert_eq!(natural_order(a, b), Less, "{a} versus {b}");
            assert_eq!(natural_order(b, a), Less.reverse());
        }
        assert_eq!(natural_order("same00.wav", "same00.wav"), Equal);
    }

    #[test]
    fn folder_selection_is_direct_audio_files_in_natural_order() {
        let folder = Folder::new();
        for name in ["part10.WAV", "part2.flac", "part01.wav", "notes.txt"] {
            folder.file(name);
        }
        std::fs::create_dir(folder.0.join("directory.wav")).unwrap();
        assert_eq!(
            folder.names(&[]),
            ["part01.wav", "part2.flac", "part10.WAV"]
        );
    }

    #[test]
    fn manifest_first_occurrences_rank_only_existing_direct_files() {
        let folder = Folder::new();
        for name in ["part10.wav", "part2.wav", "part1.wav", "part3.wav"] {
            folder.file(name);
        }
        std::fs::create_dir(folder.0.join("nested")).unwrap();
        folder.file("nested/part1.wav");
        assert_eq!(
            folder.names(&[
                "missing.wav",
                ".",
                "nested/part1.wav",
                "part10.wav",
                "part2.wav",
                "part10.wav"
            ]),
            ["part10.wav", "part2.wav", "part1.wav", "part3.wav"]
        );
        assert_eq!(
            folder.names(&[".", "missing.wav", "nested/part1.wav"]),
            ["part1.wav", "part2.wav", "part3.wav", "part10.wav"]
        );
    }

    #[test]
    fn empty_folders_fail_and_explicit_paths_are_unchanged() {
        let folder = Folder::new();
        std::fs::create_dir(folder.0.join("sub.wav")).unwrap();
        assert!(recordings_in(&folder.0, &[]).is_err());
        let explicit = folder.0.join("not-present.anything");
        assert_eq!(recordings_in(&explicit, &[]).unwrap(), [explicit]);
    }
    /// Files joined in another order than they were written are named, by
    /// more than the earlier one's own length; a take's own segments,
    /// listed in its `session.json`, are its order whatever their times
    /// (#1203).
    #[test]
    fn files_written_out_of_their_joined_order_are_named() {
        let dir = Folder::new();
        let second = |name: &str| {
            let a = crate::audio::Audio {
                samples: vec![0.0; 8000],
                sample_rate: 8000,
            };
            crate::audio::write_wav(&dir.0.join(name), &a).unwrap();
        };
        second("a.wav");
        second("b.wav");
        let files =
            |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|n| dir.0.join(n)).collect() };
        assert_eq!(order_warning(&files(&["a.wav", "b.wav"])), None);
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(dir.0.join("b.wav"))
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
        assert_eq!(
            order_warning(&files(&["a.wav", "b.wav"])).as_deref(),
            Some(
                "b.wav was written before a.wav, which comes ahead of it: check the order the \
                 files are joined in."
            )
        );
        assert_eq!(order_warning(&files(&["b.wav", "a.wav"])), None);
        std::fs::write(
            dir.0.join("session.json"),
            r#"{"segments":["a.wav","b.wav"]}"#,
        )
        .unwrap();
        assert_eq!(order_warning(&files(&["a.wav", "b.wav"])), None);
    }
}
