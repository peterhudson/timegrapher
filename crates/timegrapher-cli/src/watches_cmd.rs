//! `timegrapher watches`: the watches in the library the app keeps, each
//! with its details and its takes, and the takes Quick Listen left in
//! Unsorted (see `timegrapher_core::library`). `list` and `show` take no
//! lock and write nothing in the library, so the app can have it open
//! (the changes are `watches_edit`'s); each take's own
//! reading is worked out once and kept in the user's settings folder
//! ([`library::reading`]).

use crate::output;
use crate::record_cmd::calibres_for;
use serde_json::{json, Value};
use std::path::Path;
use timegrapher_core::calibre_store::UserCalibres;
use timegrapher_core::library::{self, Library, Reading, Take, WatchEntry, UNSORTED};

/// The library's folder: `library`, or `~/Timegrapher Data`, absolute so
/// every folder in the document can be passed on as it is.
fn root(library: Option<&Path>) -> Result<std::path::PathBuf, String> {
    let root = library
        .map(Path::to_path_buf)
        .or_else(library::default_location)
        .ok_or("there is no home folder: give the library with --library")?;
    Ok(std::path::absolute(&root).unwrap_or(root))
}

/// The library at `library`, or at `~/Timegrapher Data`, read: an error
/// naming the folder when there is none there.
fn open(library: Option<&Path>) -> Result<Library, String> {
    read(&root(library)?)
}

fn read(root: &Path) -> Result<Library, String> {
    if !Library::is_library(root) {
        return Err(format!(
            "{} is not an Open Timegrapher library (it has no {}); the app makes one with its \
             first watch, and --library names one elsewhere",
            root.display(),
            library::LIBRARY_FILE
        ));
    }
    Library::read(root)
}

fn warn_unreadable(lib: &Library) {
    for why in unreadable(lib) {
        eprintln!("couldn't read: {why}");
    }
}

/// What is wrong with each folder that couldn't be read.
fn unreadable(lib: &Library) -> Vec<&str> {
    lib.unreadable.iter().map(|u| u.why.as_str()).collect()
}

/// `watches list`: one line or entry per watch, and how many takes wait in
/// Unsorted. A watch is kept or deleted: one an older app marked archived
/// is listed like any other, and `all` is accepted and changes nothing.
///
/// With no `--library`, a home folder the app has made no library in yet
/// lists no watches, as the app's Watches view says "No watches yet"
/// (#2342 item 10); a folder `--library` names that holds none is an
/// error, as it is likely a slip.
pub fn list(library: Option<&Path>, all: bool, json: bool) -> Result<(), String> {
    let root = root(library)?;
    if library.is_none() && !Library::is_library(&root) {
        return list_none(&root, all, json);
    }
    let lib = read(&root)?;
    let watches: Vec<&WatchEntry> = lib.watches.iter().collect();
    if json {
        let user = calibres_for(watches.iter().find_map(|e| e.watch.calibre.as_deref()))?;
        let input = json!({ "library": lib.root.display().to_string(), "all": all });
        let body = json!({
            "library": lib.root.display().to_string(),
            "bytes": lib.bytes(),
            "watches": watches.iter().map(|e| {
                let w = &e.watch;
                json!({
                    "id": w.id,
                    "name": w.name,
                    "calibre": w.calibre,
                    "bph": w.take_bph(&user),
                    "lift_deg": w.take_lift(&user),
                    "archived": w.archived,
                    "takes": e.takes.len(),
                    "bytes": e.bytes(),
                    "newest_started_utc": last_start(e),
                })
            }).collect::<Vec<_>>(),
            "unsorted": lib.unsorted.takes.len(),
            "unreadable": unreadable(&lib),
            "caveats": [],
        });
        return output::print("watches", input, &body);
    }
    println!(
        "{}: {}, {}",
        lib.root.display(),
        count(watches.len(), "watch", "watches"),
        library::size_text(lib.bytes())
    );
    if !lib.unsorted.takes.is_empty() {
        println!(
            "  {UNSORTED}: {}, made with Quick Listen, {}",
            count(lib.unsorted.takes.len(), "take", "takes"),
            library::size_text(lib.unsorted.bytes())
        );
    }
    for e in &watches {
        let mut parts = Vec::new();
        if let Some(c) = e.watch.calibre.as_deref().filter(|c| !c.is_empty()) {
            parts.push(c.to_string());
        }
        parts.push(count(e.takes.len(), "take", "takes"));
        if let Some(t) = last_start(e) {
            parts.push(format!("newest started {t}"));
        }
        parts.push(library::size_text(e.bytes()));
        println!("  {}: {}", e.watch.name, parts.join(", "));
    }
    warn_unreadable(&lib);
    Ok(())
}

/// `watches list` where the app has made no library yet: the document of
/// an empty library, or a line saying where the app will make it.
fn list_none(root: &Path, all: bool, json: bool) -> Result<(), String> {
    if json {
        let input = json!({ "library": root.display().to_string(), "all": all });
        let body = json!({
            "library": root.display().to_string(),
            "bytes": 0,
            "watches": [],
            "unsorted": 0,
            "unreadable": [],
            "caveats": [],
        });
        return output::print("watches", input, &body);
    }
    println!(
        "{}: no watches yet; the app makes its library here with the first watch, \
         and --library names one elsewhere",
        root.display()
    );
    Ok(())
}

/// `watches show NAME`: one watch (by its name, ignoring case and spaces
/// at either end), or Unsorted, with every take.
pub fn show(name: &str, library: Option<&Path>, json: bool) -> Result<(), String> {
    let lib = open(library)?;
    let e = entry(&lib, name)?;
    let user = calibres_for(e.watch.calibre.as_deref())?;
    let readings = readings(e);
    if json {
        let w = &e.watch;
        let input = json!({ "library": lib.root.display().to_string(), "name": name });
        let body = json!({
            "library": lib.root.display().to_string(),
            "id": (!w.id.is_empty()).then_some(&w.id),
            "name": w.name,
            "unsorted": w.id.is_empty(),
            "folder": e.dir.display().to_string(),
            "calibre": w.calibre,
            "bph": w.take_bph(&user),
            "lift_deg": w.take_lift(&user),
            "notes": w.notes,
            "archived": w.archived,
            "fields": w.fields,
            // When it was last fully wound, UTC, as the app's Position card
            // or a test's Start gave it; null where not given (#1665).
            "full_wind": w.full_wind,
            "photos": e.photos.len(),
            "bytes": e.bytes(),
            "takes": takes_json(e, &readings),
            "unreadable": unreadable(&lib),
            "caveats": [],
        });
        return output::print("watch", input, &body);
    }
    print_watch(e, &readings, &user);
    warn_unreadable(&lib);
    Ok(())
}

/// The watch called `name`, or Unsorted.
fn entry<'a>(lib: &'a Library, name: &str) -> Result<&'a WatchEntry, String> {
    if name.trim().eq_ignore_ascii_case(UNSORTED) {
        Ok(&lib.unsorted)
    } else {
        lib.named(name)
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// When the watch's newest take started, UTC, written as `session.json`
/// has it.
fn last_start(e: &WatchEntry) -> Option<String> {
    let start = e.last_start()?;
    Some(start.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
}

/// Whether the take in `dir` is of a test stopped before any position was
/// measured, which has no figures (#3756); one whose files don't say is
/// read as any take.
fn none_measured(dir: &Path) -> bool {
    crate::session_cmd::load_manifest(&[dir.to_path_buf()])
        .and_then(|(m, _)| timegrapher_core::test_marks::none_measured_in(dir, &m))
        .unwrap_or(false)
}

/// Each take's own reading ([`library::reading`]), in the order of the
/// takes: none for an incomplete take, a test's that measured nothing
/// ([`none_measured`]), one a stand turned through
/// positions, which has a reading for each ([`Take::by_position`], #3593),
/// a Complication Test's, off and on (#3652),
/// or one that can't be read, which is said on stderr. A take not read before is read now, which takes about a
/// minute for a 9 h take, and said first.
fn readings(e: &WatchEntry) -> Vec<Option<Reading>> {
    e.takes
        .iter()
        .map(|t| {
            if t.incomplete || t.by_position || t.complication_test.is_some() {
                return None;
            }
            let dir = e.take_dir(t);
            if none_measured(&dir) {
                return None;
            }
            if library::kept_reading(&dir).is_none() {
                eprintln!("reading {} (once)", t.name);
            }
            library::reading(&dir)
                .map_err(|why| eprintln!("couldn't read {}: {why}", t.name))
                .ok()
        })
        .collect()
}

fn takes_json(e: &WatchEntry, readings: &[Option<Reading>]) -> Vec<Value> {
    e.takes
        .iter()
        .zip(readings)
        .map(|(t, reading)| {
            json!({
                "path": e.take_dir(t).display().to_string(),
                "name": t.name,
                "started_utc": t.started_utc,
                "named_start": t.named_start,
                "duration_s": t.duration_s,
                "positions": t.positions,
                "audio": t.audio,
                "incomplete": t.incomplete,
                "bytes": t.bytes,
                "reading": reading,
                "at_end": t.at_end,
                // Hours from full wind to its start; null where the wind
                // was not given, never taken as full wind (#1665).
                "wind_h": t.wind_h,
                // The temperature it was made at, and whether it was
                // logged or typed in; null where none was given (#739).
                "temperature": t.temperature,
                // The person's own note on the take; null where it has
                // none (#2222).
                "notes": t.notes,
                // The file names of the photos on it, in `photos/` of its
                // folder (#4832).
                "photos": photo_names(&e.take_dir(t)),
            })
        })
        .collect()
}

/// The file names of the photos on the take in `take`.
fn photo_names(take: &Path) -> Vec<String> {
    let photos = timegrapher_core::take_note::photos(take);
    let names = photos.iter().filter_map(|p| p.file_name());
    names.map(|n| n.to_string_lossy().into_owned()).collect()
}

/// The lift angle and beat rate are those a take of it would start with:
/// its calibre's as it is now, not the watch's copy of it (#4214).
fn print_watch(e: &WatchEntry, readings: &[Option<Reading>], user: &UserCalibres) {
    let w = &e.watch;
    println!("{}", w.name);
    println!("  Folder: {}", e.dir.display());
    if let Some(c) = &w.calibre {
        println!("  Calibre: {c}");
    }
    if let Some(l) = w.take_lift(user) {
        println!("  Lift Angle: {l}°");
    }
    if let Some(b) = w.take_bph(user) {
        println!("  Beat Rate: {b} bph");
    }
    for f in &w.fields {
        println!("  {}: {}", f.label, f.value);
    }
    if !e.photos.is_empty() {
        println!("  Photos: {}", e.photos.len());
    }
    if let Some(n) = w.notes.as_deref().filter(|n| !n.trim().is_empty()) {
        println!("  Notes: {n}");
    }
    print_takes(e, readings);
}

/// The takes, newest first, each on a line with its folder under it, to
/// pass to `session`, `long`, `series` or `watches move-take` (#2101).
fn print_takes(e: &WatchEntry, readings: &[Option<Reading>]) {
    println!(
        "  {}, {}:",
        count(e.takes.len(), "take", "takes"),
        library::size_text(e.bytes())
    );
    for (t, reading) in e.takes.iter().zip(readings) {
        let test = t.test(&e.take_dir(t));
        println!("    {}: {}", t.name, take_line(t, test, reading.as_ref()));
        if let Some(t) = &t.temperature {
            println!("      {}", t.line());
        }
        if let Some(n) = &t.notes {
            println!("{}", note_lines(n));
        }
        let photos = photo_names(&e.take_dir(t));
        if !photos.is_empty() {
            println!("      Photos: {}", photos.join(", "));
        }
        println!("      Folder: {}", e.take_dir(t).display());
    }
}

/// A take's note as `show` prints it under the take: `Note:` and the
/// note, each further line of it set in under the first, with no blank
/// line left by a trailing Return.
fn note_lines(note: &str) -> String {
    format!(
        "      Note: {}",
        note.trim_end().replace('\n', "\n            ")
    )
}

/// A take's facts as the app lists them, with its own reading's figures,
/// then its size on disk.
fn take_line(t: &Take, test: Option<library::TakeTest>, reading: Option<&Reading>) -> String {
    let mut parts = t.facts_read(test, reading);
    parts.push(library::size_text(t.bytes));
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The CLI lists a take with the app's facts: a Power Reserve Test's
    /// take names its run, and the length reads as the app writes it.
    #[test]
    fn a_take_line_reads_as_the_app_lists_the_take() {
        let t = Take {
            name: "t".into(),
            bytes: 58_300_000,
            audio: false,
            incomplete: false,
            started_utc: None,
            named_start: None,
            duration_s: Some(5400.0),
            positions: vec!["DU".into()],
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: Some(timegrapher_core::power_reserve::Summary {
                run_s: 5400.0,
                wind_s: 0.0,
                ending: timegrapher_core::power_reserve::Ending::Stopped,
                silent_s: Some(0.0),
                position: "DU".into(),
            }),
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        assert_eq!(
            take_line(&t, None, None),
            "Power Reserve 1 h 30 min · Dial Up · Analysis Only · 58.3 MB"
        );
        // A run the watch didn't end says how it ended, in core's words.
        let limit = Take {
            power_reserve: Some(timegrapher_core::power_reserve::Summary {
                run_s: 5400.0,
                wind_s: 0.0,
                ending: timegrapher_core::power_reserve::Ending::Limit,
                silent_s: Some(0.0),
                position: "DU".into(),
            }),
            ..t.clone()
        };
        assert_eq!(
            take_line(&limit, None, None),
            "Power Reserve 1 h 30 min · Reached the 80 h limit while the watch still ran \
             · Dial Up · Analysis Only · 58.3 MB"
        );
        let t = Take {
            power_reserve: None,
            ..t
        };
        assert_eq!(
            take_line(&t, None, None),
            "Dial Up · 1:30:00 · Analysis Only · 58.3 MB"
        );
        // A Positions Test's take names its kind first, as the app does.
        assert_eq!(
            take_line(&t, Some(library::TakeTest::Positions), None),
            "Positions Test · Dial Up · 1:30:00 · Analysis Only · 58.3 MB"
        );
    }
}
