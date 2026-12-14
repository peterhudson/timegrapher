//! File and folder utilities for takes and the watch library.

use super::*;

/// What a recording added to a watch is given, of what its files and the
/// watch didn't say.
pub(super) struct Fill {
    pub(super) bph: Option<u32>,
    /// The lift angle, and whether it was given rather than left at the
    /// default.
    pub(super) lift: Option<(f64, bool)>,
    pub(super) position: Option<Position>,
    pub(super) started_utc: Option<String>,
    pub(super) duration_s: f64,
}

/// The session.json for a take given `fill`: the one at `existing`, if
/// there is one, with its start and length added where it has none.
pub(super) fn with_start(existing: Option<&Path>, fill: &Fill) -> Result<String, String> {
    let mut v = match existing.filter(|p| p.is_file()) {
        Some(p) => {
            let text = timegrapher_core::recorder::read_settled(p)
                .map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_str(&text).map_err(|e| format!("Can't read {}: {e}", p.display()))?
        }
        None => serde_json::json!({}),
    };
    let o = v
        .as_object_mut()
        .ok_or("session.json doesn't hold an object")?;
    if let Some(s) = &fill.started_utc {
        o.entry("started_utc").or_insert_with(|| s.clone().into());
    }
    if fill.duration_s > 0.0 {
        o.entry("duration_s")
            .or_insert_with(|| fill.duration_s.into());
    }
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// Write `fill` into the session files of the take at `take`, added to
/// `watch` from outside: only what they leave out, keeping the rest of
/// session.toml as it was, comments too.
pub(super) fn fill_take(take: &Path, watch: &library::Watch, fill: &Fill) -> Result<(), String> {
    let file = take.join(MANIFEST);
    let text = timegrapher_core::recorder::read_settled(&file)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    if !doc.contains_key("watch") {
        doc["watch"] = toml_edit::value(watch.name.as_str());
    }
    if let Some(c) = watch.calibre.as_deref().filter(|c| !c.is_empty()) {
        if !doc.contains_key("calibre") {
            doc["calibre"] = toml_edit::value(c);
        }
    }
    if let Some(b) = fill.bph {
        doc["bph"] = toml_edit::value(i64::from(b));
    }
    if let Some((l, known)) = fill.lift {
        doc["lift"] = toml_edit::value(l);
        doc["lift_known"] = toml_edit::value(known);
    }
    if let Some(p) = fill.position {
        let set = |t: &mut dyn toml_edit::TableLike| {
            if !t.contains_key("position") {
                t.insert("position", toml_edit::value(p.code()));
            }
        };
        match doc.get_mut("recording") {
            Some(toml_edit::Item::ArrayOfTables(tables)) => tables.iter_mut().for_each(|t| set(t)),
            Some(toml_edit::Item::Value(toml_edit::Value::Array(entries))) => entries
                .iter_mut()
                .filter_map(|v| v.as_inline_table_mut())
                .for_each(|t| set(t)),
            _ => {}
        }
    }
    write_replacing(&file, &doc.to_string())?;
    if fill.started_utc.is_some() {
        let json = take.join("session.json");
        write_replacing(&json, &with_start(Some(&json), fill)?)?;
    }
    Ok(())
}

/// `text` as a minute in this computer's time, written 2026-10-22 14:30.
pub(super) fn parse_local_minute(text: &str) -> Option<std::time::SystemTime> {
    use chrono::TimeZone;
    let t = chrono::NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M").ok()?;
    chrono::Local
        .from_local_datetime(&t)
        .earliest()
        .map(std::time::SystemTime::from)
}

/// A recording's length in seconds, when its header says.
pub(super) fn audio_length(f: &Path) -> Option<f64> {
    timegrapher_core::audio::info(f)
        .ok()
        .and_then(|i| i.frames.map(|n| n as f64 / i.sample_rate.max(1) as f64))
}

/// When the first of `files` started, by when it was last written less
/// its length: a guess, offered to be corrected.
pub(super) fn started_guess(files: &[PathBuf]) -> Option<chrono::DateTime<chrono::Local>> {
    let f = files.first()?;
    let written = std::fs::metadata(f).ok()?.modified().ok()?;
    let length = Duration::from_secs_f64(audio_length(f).unwrap_or(0.0).max(0.0));
    Some(written.checked_sub(length).unwrap_or(written).into())
}

/// Write `text` to `target` by core's one rule for a file put in place
/// whole: a file beside it, flushed to disk, then renamed over it, so
/// neither a failed write nor a power cut leaves half a file (#1286).
pub(super) fn write_replacing(target: &Path, text: &str) -> Result<(), String> {
    library::write_atomic(target, text.as_bytes())
}

/// How the files in a folder are put together, said where a folder is
/// opened. The command line's `long` and `series` read folders the same way.
pub(super) const FOLDER_RULE: &str =
    "A recording this app saved (its own folder, or the folder you saved it \
     into), or a folder of WAV or FLAC segments of one long run, joined end to end in the order \
     its session.toml lists them, else in file-name order with numbers counted (part2 before \
     part10).";

pub(super) fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Names compared with each run of digits read as a number, so part2
/// comes before part10, and otherwise ignoring case.
pub(crate) fn natural_order(a: &str, b: &str) -> std::cmp::Ordering {
    timegrapher_core::recording_order::natural_order(a, b)
}

/// Why a folder whose session file says it was kept without its sound
/// can't be read, when it has no `analysis/` folder: it is refused as
/// `timegrapher session` refuses it, sound in it or not.
pub(super) fn no_analysis_to_read(path: &Path) -> Option<String> {
    let dir = take_dir(path)?;
    if checkpoint::is_kept(dir) || !dir.join(MANIFEST).is_file() {
        return None;
    }
    let m: Manifest = toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).ok()?).ok()?;
    (m.audio == Some(false)).then(|| {
        format!(
            "{}: its {MANIFEST} says audio = false, but there is no {}/ folder to read.",
            capture_label(dir),
            analysis_take::DIR
        )
    })
}

/// The folder to open for `path`: itself when it holds sound (or isn't a
/// folder), else the one take folder inside it, which is where the app
/// saves a take. Several takes inside are named so one can be picked.
pub(super) fn take_folder(path: &Path) -> Result<PathBuf, String> {
    let is_take = |p: &Path| recordings_in(p).is_ok() || checkpoint::is_kept(p);
    if !path.is_dir() || is_take(path) {
        return Ok(path.to_path_buf());
    }
    let mut takes: Vec<PathBuf> = std::fs::read_dir(path)
        .map_err(|e| format!("Can't read the folder {}: {e}", path.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && is_take(p))
        .collect();
    takes.sort();
    match takes.len() {
        0 => recordings_in(path).map(|_| path.to_path_buf()),
        1 => Ok(takes.remove(0)),
        _ => Err(format!(
            "{} holds {} takes; open one of them: {}.",
            path.display(),
            takes.len(),
            takes
                .iter()
                .map(|p| capture_label(p))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

pub(super) use timegrapher_core::library::folder_bytes as folder_size;

/// A library move's outcome, from its thread ([`library::move_library`]).
pub(super) type LibraryMove = std::sync::mpsc::Receiver<Result<Option<String>, String>>;

/// Open `dir` in the system's file manager.
pub(super) fn reveal(dir: &Path) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(dir).spawn()?;
    // Waited on apart, so it leaves no zombie process behind.
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub(super) fn capture_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
