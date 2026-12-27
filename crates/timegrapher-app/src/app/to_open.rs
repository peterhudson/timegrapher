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

/// How [`TimegrapherApp::say_unread`]'s message starts.
const SOUND_UNREAD: &str = "The take's sound can't be read, so the ";

/// What [`TimegrapherApp::say_not_everywhere`]'s message says of the tabs it
/// names first.
const NOT_FOLLOWED: &str = ": still at the old ";

impl TimegrapherApp {
    /// Whether the `what` picked, such as "beat rate", has to wait, which
    /// is said: it needs the sound of `take` read again, and that can't be
    /// opened now, as with its drive unplugged (#4331). What is on show then
    /// stays as it was read.
    pub(super) fn sound_unread(&mut self, what: &str, take: &Path) -> bool {
        match to_open(take, self.in_watches(take)) {
            Ok(_) => {
                self.unsay_unread();
                false
            }
            Err(why) => {
                self.say_unread(what, &why);
                true
            }
        }
    }

    /// [`Self::sound_unread`] for the beat rate `bph` picked on the take just
    /// stopped, whose earlier hours its saved copy alone holds (#2040), with
    /// that copy's folder gone. Not for the rate it is read at already, nor
    /// while a move has the hours on their way, as its read waits for that.
    pub(super) fn stopped_unread(&mut self, bph: Option<u32>) -> bool {
        let heard = (self.bench.recording.live.as_ref()).and_then(|l| l.bph());
        let gone = (self.bench.session.saved_to())
            .filter(|t| !t.is_dir() && !self.moving_holds(t))
            .filter(|_| self.bench.session.paused() && !self.saved_hours_reachable())
            .filter(|_| bph.is_none() || bph != heard)
            .map(|t| format!("Can't find {}.", t.display()));
        match &gone {
            Some(why) => self.say_unread("beat rate", why),
            None => self.unsay_unread(),
        }
        gone.is_some()
    }

    fn say_unread(&mut self, what: &str, why: &str) {
        self.error(format!(
            "{SOUND_UNREAD}{what} can't change yet. Pick it again once it can.\n{why}"
        ));
    }

    /// The `what` picked on this tab isn't everywhere in its session: the
    /// takes in `left_out` have no session file there to get it (#4606), and
    /// the tabs `unread`, whose takes got it, each with why its sound can't
    /// be read again, still show what they were read with (#4565). Said of
    /// them by name, whichever tab is on show. With neither, what the last
    /// such pick left out is no longer said.
    pub(super) fn say_not_everywhere(
        &mut self,
        what: &str,
        left_out: &[PathBuf],
        unread: &[(String, String)],
    ) {
        let not_saved = format!("Couldn't save the {what} to \"");
        if left_out.is_empty() && unread.is_empty() {
            (self.message).take_if(|(m, _)| m.starts_with(&not_saved));
            return;
        }
        // Another escapement picked has the take here read again on the next
        // frame, which would clear this.
        self.keep_escapement();
        let mut said = Vec::new();
        if !left_out.is_empty() {
            let takes: Vec<_> = left_out.iter().map(|t| capture_label(t)).collect();
            let (its, it) = match takes.len() {
                1 => ("its", "it"),
                _ => ("their", "they"),
            };
            said.push(format!(
                "{not_saved}{}\", in the same session: {its} session.toml can't be found, so \
                 {it} will open again without the pick.",
                takes.join("\", \"")
            ));
        }
        if !unread.is_empty() {
            let (tabs, whys): (Vec<_>, Vec<_>) = unread.iter().cloned().unzip();
            said.push(format!(
                "{}{NOT_FOLLOWED}{what}, as the sound can't be read. Open again once the sound \
                 is back.\n{}",
                tabs.join(", "),
                whys.join("\n")
            ));
        }
        self.error(said.join(" "));
        self.message_from = None;
    }

    /// A pick goes through: that one had to wait, or that another tab didn't
    /// follow the last one, is no longer so.
    fn unsay_unread(&mut self) {
        (self.message).take_if(|(m, _)| m.starts_with(SOUND_UNREAD) || m.contains(NOT_FOLLOWED));
    }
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
