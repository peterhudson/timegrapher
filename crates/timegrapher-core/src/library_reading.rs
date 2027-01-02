//! A take's own reading, worked out from its sound once and kept
//! outside the library (#2121), and what it is kept with: the
//! fingerprints of what it reads, in the take's folder and outside it.

use super::*;

/// A take's own reading: its last recorded position, after the watch
/// settled, on the take's clock; every entry the take lists in that
/// position read together (a take kept as one file every ten minutes is
/// one stretch), as the app reads the whole take in the position on show,
/// and a position listed once read as `timegrapher session` reads it
/// (#2121). What
/// the Watches list shows for a take, worked out from its sound (or its
/// kept analysis) once and kept ([`reading`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// The position read, as the take's `session.toml` names it.
    pub position: Option<String>,
    pub rate_s_per_day: Option<f64>,
    /// Whether the rate is on the take's clock (a clock log, USB lines or
    /// a stored correction) rather than the sound card's.
    pub calibrated: bool,
    pub amplitude_deg: Option<f64>,
    /// Signed: from the unlock, else the drop
    /// ([`crate::session::beat_error_signed`]).
    pub beat_error_ms: Option<f64>,
    /// Source of the selected beat error; absent in older saved readings.
    #[serde(default)]
    pub beat_error_source: Option<crate::session::BeatErrorSource>,
    /// Factual conditions carried from the core measurement.
    #[serde(default)]
    pub caveats: Vec<crate::measure::Caveat>,
    /// False where no regular beat was found; the figures are then none.
    pub watch_heard: bool,
}

impl Reading {
    /// Why it gives no figures, where no watch was heard, as
    /// [`crate::measure::no_watch_said`] words it (#3744). The timing
    /// scatter isn't kept with it, so nothing is said of that.
    pub fn no_watch_said(&self) -> Option<String> {
        let said = crate::measure::no_watch_said(&self.caveats, None, None);
        let unstated = crate::beats::no_regular_beat_text(None, None);
        (!self.watch_heard).then(|| match said == unstated {
            true => "No regular beat found".into(),
            false => said,
        })
    }
}

/// The file the readings are kept in, in the user's settings folder
/// ([`crate::clockstore::config_dir`]), not in the library, so a library
/// opened to read only can still keep them.
pub const READINGS_FILE: &str = "readings.json";

/// What a kept reading was worked out from outside its take's folder,
/// which the take's own stamp can't see: the engine that read it, the
/// calibre its session file names as the user's calibres resolve it, and
/// the clock correction stored for the input it was recorded on
/// ([`crate::take::correction_for`]), with the sound file that correction
/// was asked for. A reading is kept only while all of these are as they
/// were (audit F1: a correction set after the reading was kept left the
/// library showing the old rate). Also the fingerprint of each sound file
/// or folder and clock log its session file names ([`linked`]), `None`
/// where there is none to read: one outside the take's folder changes
/// without the take's own stamp changing (audit R2-1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Outside {
    engine: String,
    calibre: Option<String>,
    pub(super) first: Option<PathBuf>,
    pub(super) correction: Option<(f64, String)>,
    linked: Vec<(PathBuf, Option<String>)>,
}

/// A take's reading as kept, with what it was worked out from.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    stamp: String,
    outside: Outside,
    reading: Reading,
}

/// Readings kept before [`Outside`] was kept with them don't read as
/// these, so each is worked out once again.
type Readings = BTreeMap<String, Kept>;

/// The engine that works the readings out: this build's version and a
/// hash of core's source (`build.rs`), so a reading kept by other code
/// within the same version is worked out again (audit: engine identity).
pub(crate) const ENGINE: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "+",
    env!("TIMEGRAPHER_ENGINE_SOURCE")
);

/// The engine a kept reading was read by, as the Watches list names it
/// (#1521): this build's version as it is (a suffix such as `-dev`
/// kept) and the first 8 hex digits of core's source hash, which tell
/// two builds of one version apart. Every reading [`reading`] gives is
/// this engine's: one kept by another is read again.
pub fn engine() -> (&'static str, &'static str) {
    let (version, source) = ENGINE.split_once('+').unwrap_or((ENGINE, ""));
    (version, source.get(..8).unwrap_or(source))
}

fn readings_path() -> Option<PathBuf> {
    crate::clockstore::config_dir().map(|d| d.join(READINGS_FILE))
}

fn readings_kept() -> Readings {
    readings_path()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn reading_key(take_dir: &Path) -> String {
    std::path::absolute(take_dir)
        .unwrap_or_else(|_| take_dir.to_path_buf())
        .display()
        .to_string()
}

/// The reading kept for the take in `take_dir`, when it was worked out
/// since the take last changed; quick, it reads at most 1 MiB of each
/// sound file ([`crate::beat_cache::SPANS`]).
pub fn kept_reading(take_dir: &Path) -> Option<Reading> {
    let k = readings_kept().remove(&reading_key(take_dir))?;
    (k.stamp == reading_stamp(take_dir)
        && outside(take_dir, k.outside.first.as_deref()).ok()? == k.outside)
        .then_some(k.reading)
}

/// The take in `take_dir`'s own reading ([`Reading`]): the one kept when
/// the take hasn't changed since, else worked out and kept. Working it out
/// reads the take's sound through the stream engine, as `session` does,
/// about a minute for a 9 h take; a reading that can't be kept is only
/// worked out again next time.
pub fn reading(take_dir: &Path) -> Result<Reading, String> {
    if let Some(r) = kept_reading(take_dir) {
        return Ok(r);
    }
    let stamp = reading_stamp(take_dir);
    let (r, outside) = measure_take(take_dir)?;
    if let Some(p) = readings_path() {
        let mut kept = readings_kept();
        kept.insert(
            reading_key(take_dir),
            Kept {
                stamp,
                outside,
                reading: r.clone(),
            },
        );
        if let (Some(dir), Ok(b)) = (p.parent(), serde_json::to_vec(&kept)) {
            let _ = fs::create_dir_all(dir).map(|_| write_atomic(&p, &b));
        }
    }
    Ok(r)
}

/// Make `change` to the take in `take_dir`, one that changes nothing its
/// reading reads (a note, #2222), keeping the reading kept for it before,
/// if any: else it would be worked out again (a minute for a 9 h take).
pub(crate) fn keeping_reading(
    take_dir: &Path,
    change: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let key = reading_key(take_dir);
    let before = readings_kept()
        .remove(&key)
        .filter(|k| k.stamp == reading_stamp(take_dir));
    change()?;
    let (Some(mut k), Some(p)) = (before, readings_path()) else {
        return Ok(());
    };
    if outside(take_dir, k.outside.first.as_deref()).ok() != Some(k.outside.clone()) {
        return Ok(());
    }
    k.stamp = reading_stamp(take_dir);
    let mut kept = readings_kept();
    kept.insert(key, k);
    if let Ok(b) = serde_json::to_vec(&kept) {
        let _ = write_atomic(&p, &b);
    }
    Ok(())
}

/// The take's last position with anything to read
/// ([`crate::take::reads_nothing`]), read as `timegrapher session` reads
/// its last entry there, with no flags, or, where the take lists that
/// position more than once, every entry in it read together
/// ([`position_whole`]): its settings from its `session.toml` and calibre
/// ([`crate::take::stream_settings`]), its clock from its log, its USB
/// lines, its `card_ppm_fast` or the correction stored for its input
/// ([`crate::take::measure_entry`]). Also what it was worked out from
/// outside the take's folder ([`Outside`]).
pub(super) fn measure_take(dir: &Path) -> Result<(Reading, Outside), String> {
    measure_take_with(dir, |m, first| {
        crate::take::correction_for(m, first, None, None)
    })
}

/// [`measure_take`], with the correction for the take's first sound file
/// from `correction`. The [`Outside`] it gives holds the very correction
/// the reading used, not one looked up again after, so a correction
/// changed while the take is read can't be kept beside a reading made
/// without it.
pub(super) fn measure_take_with(
    dir: &Path,
    correction: impl FnMut(&Manifest, &Path) -> Result<Option<(f64, String)>, String>,
) -> Result<(Reading, Outside), String> {
    let (position, x, outside) = measured_with(dir, correction)?;
    let reading = Reading {
        position,
        rate_s_per_day: x.rate_s_per_day,
        calibrated: x.calibrated,
        amplitude_deg: x.amplitude_deg,
        beat_error_ms: x.beat_error_signed(),
        beat_error_source: x.beat_error_source,
        caveats: x.caveats,
        watch_heard: x.watch_heard,
    };
    Ok((reading, outside))
}

/// What the take in `dir`'s own reading ([`Reading`]) is made from: the
/// position it is of, as its session file names it, and its measurement,
/// with each figure's ± and the clock it is on, for a report that prints
/// them.
pub(crate) fn measured(
    dir: &Path,
) -> Result<(Option<String>, crate::session::Measurement), String> {
    let (position, x, _) = measured_with(dir, |m, first| {
        crate::take::correction_for(m, first, None, None)
    })?;
    Ok((position, x))
}

/// [`measured`], with the correction from `correction`, and what it was
/// worked out from outside the take's folder.
fn measured_with(
    dir: &Path,
    mut correction: impl FnMut(&Manifest, &Path) -> Result<Option<(f64, String)>, String>,
) -> Result<(Option<String>, crate::session::Measurement, Outside), String> {
    use crate::take::{EntryError, NoReading};
    let m = manifest_of(dir)?;
    let linked = linked(dir, &m);
    let cal = calibre_of(&m)?;
    let settings = own_settings_of(&m, cal.as_ref())?;
    let mut used = None;
    let mut unread = None;
    let mut found = None;
    let position = |e: &crate::session::RecordingEntry| {
        let p = e.position.as_deref();
        p.and_then(Position::parse)
    };
    let mut entries: Vec<_> = (m.recordings.iter().rev())
        .filter(|e| !crate::take::reads_nothing(e))
        .collect();
    let mut next = 0;
    while let Some(&e) = entries.get(next) {
        next += 1;
        used = None;
        let read = crate::take::measure_entry(dir, &m, e, &settings, crate::take::usb, |first| {
            let c = correction(&m, first);
            if let Ok(c) = &c {
                used = Some((first.to_path_buf(), c.clone()));
            }
            c
        });
        match read {
            Ok(read) => {
                found = Some((e, read));
                break;
            }
            // As `session` leaves such a position out, so does the
            // reading, and it takes the one before (audit R2-3).
            Err(EntryError::NoReading(why)) => {
                // A visit too short to read by itself: its position's
                // others first, as the take is read in the position it
                // ended in (Norm 263 on #3606).
                if matches!(why, NoReading::Short { .. }) {
                    entries[next..].sort_by_key(|r| position(r) != position(e));
                }
                unread.get_or_insert(why.to_string());
            }
            Err(EntryError::Failed(why)) => return Err(why),
        }
    }
    let Some((e, read)) = found else {
        return Err(unread.unwrap_or_else(|| {
            crate::take::nothing_to_read(&dir.join(crate::take::MANIFEST), None)
        }));
    };
    // A position listed as more than one entry (a take kept as one file
    // every ten minutes) is read whole, as the Bench reads it (#2121).
    let mut whole = None;
    if let Some(p) = position(e) {
        if entries.iter().filter(|r| position(r) == Some(p)).count() > 1 {
            let mut asked = None;
            whole = position_whole(dir, &m, &cal, p, |first| {
                let c = correction(&m, first);
                if let Ok(c) = &c {
                    asked = Some((first.to_path_buf(), c.clone()));
                }
                c
            });
            if whole.is_some() {
                used = asked;
            }
        }
    }
    let mut x = whole.unwrap_or(read.measurement);
    if x.no_run() {
        // No figure beside one missing for want of a run of beats, as the
        // take's cards at its end show none (Norm 262 on #3698).
        x.amplitude_deg = None;
        (x.beat_error_ms, x.beat_error_unlock_ms) = (None, None);
        x.beat_error_source = None;
    }
    let (first, correction) = used.unzip();
    Ok((
        e.position.clone(),
        x,
        outside_from(cal.as_ref(), first, correction.flatten(), linked),
    ))
}

/// The take in `dir` (session file `m`, calibre `cal`) read whole in
/// position `p`: the take opened once as one recording
/// ([`crate::take_context::TakeContext::open`]), its settled stretches in
/// `p` ([`crate::take_context::TakeContext::spans_in`]) read together by
/// core [`crate::session::measure_together`], cut where its readings are
/// cut inside them
/// ([`crate::take_context::TakeContext::reading_breaks_over`]), as the
/// app reads the whole take in the position on show. None
/// where the take can't be opened as one recording (entries on different
/// clock logs) or its windows in `p` overlap: then the last entry alone
/// is read, as `session` reads it.
fn position_whole(
    dir: &Path,
    m: &Manifest,
    cal: &Option<crate::take::Calibre>,
    p: Position,
    correction: impl FnOnce(&Path) -> Result<Option<(f64, String)>, String>,
) -> Option<crate::session::Measurement> {
    use crate::take_context::{Masks, TakeContext};
    let settings = own_settings_of(m, cal.as_ref()).ok()?;
    let (ctx, log) = TakeContext::open(
        dir,
        m,
        settings,
        Masks::Cut,
        crate::take::usb,
        correction,
        |_, _| {},
    )
    .ok()?;
    let spans = ctx.spans_in(m, p);
    let breaks = ctx.reading_breaks_over(m, &spans);
    let mut x = crate::session::measure_together(
        &log,
        ctx.clock.as_ref(),
        &breaks,
        &ctx.masked,
        (&spans, &spans),
    )?;
    x.take_doubts(ctx.settings.stream.analysis.lift_known, ctx.unlisted);
    x.clock_ppm = ctx.clock_ppm;
    x.clock_source = ctx.clock_source;
    x.clock_applied = ctx.clock_applied;
    Some(x)
}

/// The take in `dir`'s session file, its positions kept to the sound they
/// are of ([`crate::recorder::keep_placed`]).
pub fn manifest_of(dir: &Path) -> Result<Manifest, String> {
    let file = dir.join(crate::take::MANIFEST);
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut m = toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    crate::recorder::keep_placed(dir, &text, &mut m);
    Ok(m)
}

/// The settings a take's own figures are read with, nothing given: its
/// session file `m`, else its calibre `cal`, else the defaults
/// ([`crate::take::stream_settings`]). One place for a take's own
/// reading here and for a surface that reads a take's figures beside
/// the Bench's ([`own_settings`]). Why not, where `m` gives one no take is
/// opened with (#3959).
fn own_settings_of(
    m: &Manifest,
    cal: Option<&crate::take::Calibre>,
) -> Result<crate::take::EntrySettings, String> {
    m.validate_analysis_inputs()?;
    Ok(crate::take::EntrySettings {
        stream: crate::take::stream_settings(m, cal, crate::take::Given::default()),
        card_clock: false,
        settle_s: None,
    })
}

/// The settings the take whose session file is `m` is read with for its
/// own figures, as [`reading`] reads it: its own beat rate and lift, its
/// calibre's from the user's calibres where it gives none, never the
/// Bench's (Walter 147 on #2877: the app's Dynamic Poise row read a take
/// at the Bench's lift).
pub fn own_settings(m: &Manifest) -> Result<crate::take::EntrySettings, String> {
    own_settings_of(m, calibre_of(m)?.as_ref())
}

/// The take a surface reads another take beside: the watch it is of (its
/// name, and the watch's folder where one is picked) and the lift it is
/// read at, with whether that lift is known.
#[derive(Debug, Clone, Copy)]
pub struct OnShow<'a> {
    pub watch: &'a str,
    pub watch_dir: Option<&'a Path>,
    pub lift_deg: f64,
    pub lift_known: bool,
}

/// The settings the take in `dir`, session file `m`, is read with beside
/// the take `on_show`, to set the two side by side (Compare With, a
/// trial's kept tests): its own beat rate, escapement and teeth
/// ([`own_settings`]), never the Bench's (#2879). The lift is not
/// measured but assumed of the watch, and an amplitude scales with it,
/// so a take of the same watch ([`same_watch`]) is read at the lift
/// `on_show` is, and two amplitudes set side by side rest on one lift; a
/// take of another watch keeps its own (Norm 144 on #2909).
pub fn beside_settings(
    dir: &Path,
    m: &Manifest,
    on_show: &OnShow,
) -> Result<crate::take::EntrySettings, String> {
    let mut settings = own_settings(m)?;
    if same_watch(dir, m, on_show) {
        let analysis = &mut settings.stream.analysis;
        analysis.amplitude.lift_deg = on_show.lift_deg;
        analysis.lift_known = on_show.lift_known;
    }
    Ok(settings)
}

/// Whether the take in `dir`, session file `m`, is of the watch `on_show`
/// is: kept in that watch's folder (so a watch renamed since still is),
/// or its session file names that watch. No watch named on either side is
/// no watch in common.
pub fn same_watch(dir: &Path, m: &Manifest, on_show: &OnShow) -> bool {
    if on_show.watch_dir.is_some_and(|w| dir.starts_with(w)) {
        return true;
    }
    let named = on_show.watch.trim();
    !named.is_empty() && m.watch.as_deref().map(str::trim) == Some(named)
}

/// The calibre session file `m` names, as the user's calibres resolve it.
fn calibre_of(m: &Manifest) -> Result<Option<crate::take::Calibre>, String> {
    let user = match (&m.calibre, crate::calibre_store::default_path()) {
        (Some(_), Some(p)) => crate::calibre_store::UserCalibres::load(&p)?,
        _ => crate::calibre_store::UserCalibres::default(),
    };
    Ok(m.calibre
        .as_deref()
        .and_then(|n| crate::take::calibre_named(n, &user)))
}

/// What a reading of the take in `dir` would read outside its folder
/// now, the correction looked up afresh for `first` as the kept reading's
/// was asked for: quick, it reads no sound.
pub(super) fn outside(dir: &Path, first: Option<&Path>) -> Result<Outside, String> {
    let m = manifest_of(dir)?;
    let cal = calibre_of(&m)?;
    let correction = match first {
        Some(f) => crate::take::correction_for(&m, f, None, None)?,
        None => None,
    };
    Ok(outside_from(
        cal.as_ref(),
        first.map(Path::to_path_buf),
        correction,
        linked(dir, &m),
    ))
}

/// The [`Outside`] of a reading with calibre `cal`, its correction asked
/// for `first`: one place for a kept reading's and a fresh look's.
fn outside_from(
    cal: Option<&crate::take::Calibre>,
    first: Option<PathBuf>,
    correction: Option<(f64, String)>,
    linked: Vec<(PathBuf, Option<String>)>,
) -> Outside {
    Outside {
        engine: ENGINE.into(),
        calibre: cal.map(|c| format!("{c:?}")),
        first,
        correction,
        linked,
    }
}

/// The first sound file or folder or clock log that the take in `dir`'s
/// session file names by a path that won't lead to it once the folder is
/// copied or moved: one leading out of the folder, such as
/// `../audio.wav`, which the copy or move leaves behind (audit R2-2), or
/// one from the root into the folder itself, which then names where the
/// file was. Either way the take would read nothing, or the original.
/// A path from the root to elsewhere still leads there, so it isn't one.
fn named_outside(dir: &Path) -> Option<String> {
    let m = manifest_of(dir).ok()?;
    let inside = resolved(dir);
    m.recordings
        .iter()
        .flat_map(|e| std::iter::once(&e.file).chain(e.clock.as_ref()))
        .find(|f| {
            let p = Path::new(f);
            leads_out(p) || (p.is_absolute() && resolved(p).starts_with(&inside))
        })
        .cloned()
}

/// Refuses, before anything moves, a take in `dir` whose session file
/// names a file by a path that won't lead to it once the take is in a
/// watch ([`named_outside`]); `again` ends the sentence with what to do
/// once the file is in the take's folder. Add to Watch and File Under a
/// Watch both ask it (#876, #882). The take is named by its folder's
/// name, not its whole path, so the message stays short in the app.
pub(super) fn stays_readable(dir: &Path, again: &str) -> Result<(), String> {
    // A path from the root is shown by its file's name, so it doesn't
    // wrap either.
    let short = |f: String| {
        if Path::new(&f).is_absolute() {
            format!("…/{}", file_name(Path::new(&f)))
        } else {
            f
        }
    };
    match named_outside(dir).map(short) {
        Some(f) => Err(format!(
            "\"{}\" names {f}, a path that won't lead to the file once the take is in the \
             watch. Put the file in the take's folder, name it by its path there (such as \
             audio.wav), and {again}.",
            file_name(dir)
        )),
        None => Ok(()),
    }
}

/// Whether the relative path `p` leads out of the folder it is taken
/// from.
fn leads_out(p: &Path) -> bool {
    use std::path::Component;
    let mut depth = 0i32;
    for c in p.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => return false,
            Component::CurDir => {}
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return true;
                }
            }
            Component::Normal(_) => depth += 1,
        }
    }
    false
}

/// The fingerprint of each sound file or folder and clock log that the
/// take in `dir`'s session file `m` names outside its folder (by a path
/// leading out of it, or from the root), in the order named: `None` for
/// one that isn't there. What is inside is the take's own stamp's
/// ([`reading_stamp`]).
fn linked(dir: &Path, m: &Manifest) -> Vec<(PathBuf, Option<String>)> {
    m.recordings
        .iter()
        .flat_map(|e| std::iter::once(&e.file).chain(e.clock.as_ref()))
        .filter(|f| Path::new(f).is_absolute() || leads_out(Path::new(f)))
        .map(|f| {
            let p = dir.join(f);
            let s = path_stamp(&p);
            (p, s)
        })
        .collect()
}

/// The fingerprint of the file or folder at `p` ([`stamp_digest`]),
/// `None` when it isn't there.
pub(super) fn path_stamp(p: &Path) -> Option<String> {
    let m = fs::metadata(p).ok()?;
    if m.is_dir() {
        return Some(stamp_digest(&files_stamp(p, u64::MAX, |_| true)));
    }
    Some(stamp_digest(&[file_stamp(p, p, &m, u64::MAX)]))
}

/// The fingerprint of what a take's reading reads: everything in the take
/// (its session file, its sound wherever its entries name it, its clock
/// log and kept analysis) but the report `timegrapher session` writes into
/// it ([`crate::take::REPORT_DIR`]). Sound written over with other sound of
/// the same size and time changes it, as it does the beats kept
/// ([`crate::beat_cache::held_sound`], #2742).
pub(super) fn reading_stamp(dir: &Path) -> String {
    stamp_hashing(dir, u64::MAX)
}

/// [`reading_stamp`], looking into files of up to `hashed_up_to` bytes.
fn stamp_hashing(dir: &Path, hashed_up_to: u64) -> String {
    let report = dir.join(crate::take::REPORT_DIR);
    stamp_digest(&files_stamp(dir, hashed_up_to, |sub| sub != report))
}

/// [`reading_stamp`] for a surface that keeps a figure it reads from a
/// take in memory (the app's Dynamic Poise rows, #2010): what changes
/// when the take does, so it reads the take again then and only then.
/// Asked while the app draws, so it reads no sound: a file over
/// [`HASHED_UP_TO`] is told by its size and time alone.
pub fn take_stamp(dir: &Path) -> String {
    stamp_hashing(dir, HASHED_UP_TO)
}

/// The SHA-256 of `files` ([`FileStamp`]s in path order), kept in place
/// of the list so a take of hundreds of parts keeps 64 hex digits in
/// `readings.json`, not an entry per part.
fn stamp_digest(files: &[FileStamp]) -> String {
    use sha2::{Digest, Sha256};
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(files).unwrap_or_default())
    )
}

/// One file or folder a kept reading was read from: its path in the
/// take's folder (`/`-separated), and for a file its bytes, last change
/// and, unless it is too big for the stamp asked for, the SHA-256 of what
/// it holds ([`crate::beat_cache::held_sound`]). Kept file by file, not summed, so two files that swap names,
/// or a named file renamed away, change it; the hash sees an edit to the
/// session file that keeps its size and time (#2409).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct FileStamp {
    path: String,
    bytes: u64,
    modified_ns: u128,
    sha256: Option<String>,
}

/// The largest file [`take_stamp`] hashes: the session file, session.json
/// and clock logs of short takes, never a take's sound.
pub(super) const HASHED_UP_TO: u64 = 64 * 1024;

/// The [`FileStamp`] of each file and folder in `dir`, looking into each
/// folder in it that `into` takes and files of up to `hashed_up_to` bytes.
fn files_stamp(dir: &Path, hashed_up_to: u64, into: impl Fn(&Path) -> bool) -> Vec<FileStamp> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            let p = e.path();
            if m.is_dir() {
                if !into(&p) {
                    continue;
                }
                stack.push(p.clone());
            }
            files.push(file_stamp(dir, &p, &m, hashed_up_to));
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// The [`FileStamp`] of `p`, described by `m`, its path from `dir`, hashed
/// when it is of up to `hashed_up_to` bytes.
fn file_stamp(dir: &Path, p: &Path, m: &fs::Metadata, hashed_up_to: u64) -> FileStamp {
    let path = p
        .strip_prefix(dir)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    if !m.is_file() {
        return FileStamp {
            path,
            bytes: 0,
            modified_ns: 0,
            sha256: None,
        };
    }
    let sha256 = (m.len() <= hashed_up_to)
        .then(|| {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            crate::beat_cache::held_sound(&mut h, p, m.len())?;
            Some(format!("{:x}", h.finalize()))
        })
        .flatten();
    FileStamp {
        path,
        bytes: m.len(),
        modified_ns: modified_ns(m),
        sha256,
    }
}
