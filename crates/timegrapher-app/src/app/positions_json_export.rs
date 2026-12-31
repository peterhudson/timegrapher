//! Export exactly the saved session document that the plain CLI prints.
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use timegrapher_core::{
    library,
    session_doc::{Options, Said, Take},
};

/// The destination must not be in the take, even via a symlink.
pub(super) fn outside_take(folder: &Path, output: &Path) -> Result<PathBuf, String> {
    let canonical = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let root = canonical(folder)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = canonical(parent)?;
    let name = output.file_name().ok_or("Choose a JSON file name")?;
    let destination = parent.join(name);
    if parent.starts_with(&root)
        || destination
            .canonicalize()
            .is_ok_and(|p| p.starts_with(&root))
    {
        return Err("Choose a file outside the saved take's folder".into());
    }
    Ok(destination)
}

/// Remember what the file chooser's destination was when the worker began.
fn destination_state(path: &Path) -> Result<Option<(u64, SystemTime)>, String> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => m
            .modified()
            .map(|time| Some((m.len(), time)))
            .map_err(|e| e.to_string()),
        Ok(_) => Err("Choose a regular JSON file, not a folder or link".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Called on a worker, from the app and the CLI parity test. Core alone
/// makes the document; neither the current table nor unsaved audio is used.
pub(super) fn write_saved_positions_json(
    folder: &Path,
    output: &Path,
    software: serde_json::Value,
) -> Result<(), String> {
    let destination = outside_take(folder, output)?;
    let output_was = destination_state(&destination)?;
    let stamp = library::take_stamp(folder);
    let options = Options::default();
    let say = &|_: Said<'_>| {};
    let take = Take::open(&[folder.to_path_buf()], &options, say).map_err(|why| {
        if why.contains("timegrapher session --init") {
            "This take has a recording with no position. Mark its position in Open Timegrapher and save the take before exporting JSON.".into()
        } else {
            why
        }
    })?;
    let text = take.read(&options, software, say)?.json()?;
    if stamp != library::take_stamp(folder) {
        return Err("The saved take changed while it was read. Save it and try again.".into());
    }
    let destination = outside_take(folder, &destination)?;
    if output_was != destination_state(&destination)? {
        return Err("The destination changed while the take was read. Choose it again.".into());
    }
    library::write_atomic(&destination, text.as_bytes())
}
