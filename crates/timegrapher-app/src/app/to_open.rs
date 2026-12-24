//! A take checked before it is opened: everything that can refuse it is
//! read from its files here, with nothing on show touched, so an open that
//! fails leaves the take on show as it was (#3422).

use super::kept_analysis::kept_header;
use super::take_io::recordings_info;
use super::*;

/// A take that can be opened, as its files say.
pub(super) struct ToOpen {
    /// The take itself, inside the folder picked where that holds one.
    pub(super) path: PathBuf,
    /// Its session file, with the entries for it.
    pub(super) manifest: Option<(Manifest, Vec<RecordingEntry>)>,
    /// What core opens to read it whole ([`take_entry`]).
    pub(super) opening: (PathBuf, Manifest),
    pub(super) kept: Kept,
}

/// What of a take there is to read.
pub(super) enum Kept {
    /// Its sound: the files in the order they are read, and their format.
    Sound(Vec<PathBuf>, timegrapher_core::audio::AudioInfo),
    /// Its analysis alone: the header, and what Open says of it.
    Analysis(Box<analysis_take::Header>, Option<String>),
}

/// The take to open for `path`, in the Watches folder or not (`in_watches`),
/// or why it can't be opened.
pub(super) fn to_open(path: &Path, in_watches: bool) -> Result<ToOpen, String> {
    if let Some(why) = no_analysis_to_read(path) {
        return Err(why);
    }
    // A folder a take was saved into holds the take's own folder.
    let path = take_folder(path)?;
    if let Some(why) = no_analysis_to_read(&path) {
        return Err(why);
    }
    let manifest = read_manifest(&path)?;
    let kept = if checkpoint::is_kept(&path) {
        analysis_alone(&path, manifest.as_ref(), in_watches)?
    } else {
        let (files, info) = recordings_info(&path)?;
        Kept::Sound(files, info)
    };
    // The whole recording, as the command line reads it whole.
    let opening = take_entry(&path, manifest.as_ref())?;
    all_there(&path, &opening, &kept)?;
    Ok(ToOpen {
        path,
        manifest,
        opening,
        kept,
    })
}

/// Whether the files read beside the sound, or in its place, are there:
/// the take's clock log, and what `analysis/` can't be read without. What
/// is in them is read in the background, once the take opens.
fn all_there(path: &Path, (base, m): &(PathBuf, Manifest), kept: &Kept) -> Result<(), String> {
    let mut files: Vec<PathBuf> = (m.recordings.iter())
        .find_map(|e| e.clock.as_ref())
        .map(|c| base.join(c))
        .into_iter()
        .collect();
    // One kept as its parts alone has had them all read for its header.
    if matches!(kept, Kept::Analysis(..)) && !checkpoint::only(path) {
        use analysis_take::{BEATS, DIR, PROFILES, WINDOWS};
        files.extend([BEATS, WINDOWS, PROFILES].map(|f| path.join(DIR).join(f)));
    }
    for f in files {
        std::fs::File::open(&f).map_err(|e| format!("Can't read {}: {e}", f.display()))?;
    }
    Ok(())
}

/// The analysis the take at `path` is kept as, with no sound beside it.
fn analysis_alone(
    path: &Path,
    manifest: Option<&(Manifest, Vec<RecordingEntry>)>,
    in_watches: bool,
) -> Result<Kept, String> {
    let name = capture_label(path);
    if recordings_in(path).is_ok() {
        return Err(format!(
            "{name} holds both sound and an {} folder: a take is kept either with its \
             sound or as its analysis alone. Move one of them out to open the other.",
            analysis_take::DIR
        ));
    }
    if manifest.is_none_or(|(m, _)| m.audio != Some(false)) {
        return Err(format!(
            "{name} has an {} folder, but its {MANIFEST} doesn't say audio = false, so \
             it isn't known to be a take kept as its analysis alone.",
            analysis_take::DIR
        ));
    }
    let (header, note) =
        kept_header(path, in_watches).map_err(|why| format!("Can't open {name}: {why}"))?;
    Ok(Kept::Analysis(Box::new(header), note))
}
