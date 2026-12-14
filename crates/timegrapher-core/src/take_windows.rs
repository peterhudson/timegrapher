//! Reading windows and placement of positions on the take timeline.

use super::*;

/// The settling and measuring times a session `entry` asks for: its own,
/// else its session file's.
pub fn entry_times(entry: &RecordingEntry, manifest: &Manifest) -> (Option<f64>, Option<f64>) {
    (
        entry.settle_s.or(manifest.settle_s),
        entry.measure_s.or(manifest.measure_s),
    )
}

/// The stretch of one recorded position that is read, from the position's
/// `start_s` to `stop_s`: it starts once the watch has settled and runs
/// `measure_s` from there, or to the stop. A `settle_s` given is kept as
/// it is, up to the stop; with none, the watch settles for [`SETTLE_S`]
/// but no later than halfway, so a short position still has something to
/// read.
pub fn measured(
    start_s: f64,
    stop_s: f64,
    settle_s: Option<f64>,
    measure_s: Option<f64>,
) -> (f64, f64) {
    let settle = settle_s.unwrap_or(SETTLE_S.min((stop_s - start_s) / 2.0));
    let from = (start_s + settle).min(stop_s);
    let to = measure_s.map_or(stop_s, |m| from + m).min(stop_s);
    (from, to)
}

/// The stretch of a recording one session entry reads: the stretch it
/// names ([`span_of`]) and, within it, the stretch measured once the watch
/// has settled ([`measured`]). Seconds into the entry's sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub start_s: f64,
    pub stop_s: f64,
    pub from_s: f64,
    pub to_s: f64,
}

/// Why a session entry gives no reading.
#[derive(Debug, Clone, PartialEq)]
pub enum NoReading {
    /// It settles right to its end ([`reads_nothing`]): it ended within
    /// its Settle ([`ENDED_IN_SETTLE`]).
    Nothing,
    /// Its `start_s` and `end_s` leave nothing of the recording
    /// ([`span_of`]'s text).
    Outside(String),
    /// The settling time it was given reaches the end of its stretch.
    Unsettled {
        file: String,
        settle_s: f64,
        length_s: f64,
    },
}

impl std::fmt::Display for NoReading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NoReading::Nothing => write!(f, "{ENDED_IN_SETTLE}"),
            NoReading::Outside(why) => write!(f, "{why}"),
            NoReading::Unsettled {
                file,
                settle_s,
                length_s,
            } => write!(
                f,
                "{file}: a settle_s of {settle_s} s leaves nothing of its {length_s:.0} s \
                 stretch to read; give it a shorter settle_s"
            ),
        }
    }
}

/// Why [`measure_entry`] gives no reading: the entry has nothing to read
/// in its recording ([`NoReading`]), which a session notes and reads on
/// past, or the take could not be read at all.
#[derive(Debug, Clone, PartialEq)]
pub enum EntryError {
    NoReading(NoReading),
    Failed(String),
}

impl std::fmt::Display for EntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EntryError::NoReading(w) => write!(f, "{w}"),
            EntryError::Failed(why) => write!(f, "{why}"),
        }
    }
}

impl From<String> for EntryError {
    fn from(why: String) -> Self {
        EntryError::Failed(why)
    }
}

impl From<EntryError> for String {
    fn from(e: EntryError) -> Self {
        e.to_string()
    }
}

/// Whether a session entry's `file` names the take's whole folder
/// (".", "./" or nothing) rather than one of its sound files: the one
/// spelling check for every reader.
pub fn names_whole_folder(file: &str) -> bool {
    matches!(file, "." | "./" | "")
}

/// Whether session entry `e` of the take `m` carries on the entry listed
/// just before it: the next file of one recording in the same position,
/// read from its start after the one before was read to its end. The
/// watch was not handled between them, so no settling begins there: one
/// rule for `session`, `series` and the app (#1145).
pub fn continues_position(e: &RecordingEntry, m: &Manifest) -> bool {
    let Some(i) = m
        .recordings
        .iter()
        .position(|r| r.file == e.file && r.start_s == e.start_s && r.end_s == e.end_s)
    else {
        return false;
    };
    let Some(before) = i.checked_sub(1).map(|j| &m.recordings[j]) else {
        return false;
    };
    let position = |r: &RecordingEntry| r.position.as_deref().and_then(session::Position::parse);
    // An entry for the take's whole folder is not a file the next one
    // carries on from: the first file of the folder still settles.
    before.file != e.file
        && !names_whole_folder(&e.file)
        && !names_whole_folder(&before.file)
        && position(e).is_some()
        && position(before) == position(e)
        && e.start_s.is_none()
        && before.end_s.is_none()
        // An entry that gives its own settling settles: the watch was
        // handled there (ym42_CR_long's third file, #1184).
        && e.settle_s.is_none_or(|s| s == 0.0)
}

/// The stretch entry `e` of the take `m` reads in a recording of
/// `duration_s`, with `given_settle_s` the settling time the reader gives
/// (after the entry's own and the carrying on of a position
/// ([`continues_position`]), before the session file's), or why it reads
/// nothing. Every surface reads an entry from this window.
pub fn reading_window(
    e: &RecordingEntry,
    m: &Manifest,
    given_settle_s: Option<f64>,
    duration_s: f64,
) -> Result<Window, NoReading> {
    if reads_nothing(e) {
        return Err(NoReading::Nothing);
    }
    let (start_s, stop_s) = span_of(e, duration_s).map_err(NoReading::Outside)?;
    let (settle, measure) = entry_times(e, m);
    // A file that carries on the one before in the same position was
    // never handled at its start, so it does not settle again (#1145),
    // whatever settling the reader gives; only its own entry's stands.
    let carried_on = continues_position(e, m).then_some(0.0);
    let settle = e.settle_s.or(carried_on).or(given_settle_s).or(settle);
    if settle.is_none() && settles_through(e, m, stop_s - start_s) {
        return Err(NoReading::Nothing);
    }
    // A stretch cut from one recording settles in full, never halved.
    let settle = settle.or(cut_from_one(e, m).then_some(SETTLE_S));
    let (from_s, to_s) = measured(start_s, stop_s, settle, measure);
    if from_s >= stop_s {
        return Err(NoReading::Unsettled {
            file: e.file.clone(),
            settle_s: settle.unwrap_or(SETTLE_S),
            length_s: stop_s - start_s,
        });
    }
    Ok(Window {
        start_s,
        stop_s,
        from_s,
        to_s,
    })
}

/// The stretches a test take `m` reads in its recording `file` of
/// `duration_s`: each of its entries there from its settling's end
/// ([`reading_window`], `given_settle_s` as that takes it), in time
/// order: what [`session::measure_reading`] keeps a test's stops to
/// (#1624). It reads one stretch alone as a plain take.
pub fn read_stretches(
    m: &Manifest,
    file: &str,
    given_settle_s: Option<f64>,
    duration_s: f64,
) -> Vec<(f64, f64)> {
    let mut read: Vec<(f64, f64)> = m
        .recordings
        .iter()
        .filter(|e| e.file == file)
        .filter_map(|e| reading_window(e, m, given_settle_s, duration_s).ok())
        .map(|w| (w.from_s, w.to_s))
        .collect();
    read.sort_by(|a, b| a.0.total_cmp(&b.0));
    read
}

/// What is opened to read the recording at `path` (a recording or a
/// take's folder) whole, as `analyze --trend` reads it: the folder its
/// session file is read from, the session file (an empty one without)
/// and one entry for the whole recording. With a session file `m`
/// (holding only its entries for the recording), that entry is
/// [`whole_take`]'s: one clock log, every entry's masks.
pub fn whole_entry(
    path: &Path,
    manifest: Option<&Manifest>,
) -> Result<(PathBuf, Manifest, RecordingEntry), String> {
    let (base, file) = if path.is_dir() {
        (path.to_path_buf(), ".".to_string())
    } else {
        (
            path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
    };
    Ok(match manifest {
        Some(m) if !m.recordings.is_empty() => (base, m.clone(), whole_take(m)?),
        _ => (
            base,
            Manifest::default(),
            RecordingEntry {
                file,
                ..Default::default()
            },
        ),
    })
}

/// Each of `entries` of the take `m` that names a position: the
/// stretch's start, the start of what is read once the watch has settled
/// and the end of that ([`reading_window`], an entry that reads nothing
/// settling to its end), the position, and whether it carries on the
/// entry before it ([`continues_position`]). `length_s` is the
/// recording's length, infinite where it is not known.
pub fn listed_positions(
    m: &Manifest,
    entries: &[RecordingEntry],
    length_s: f64,
) -> Vec<ListedPosition<session::Position>> {
    entries
        .iter()
        .filter_map(|e| listed_position(e, m, reading_window(e, m, None, length_s).ok(), 0.0))
        .collect()
}

/// A listed position: the stretch's start, the start of what is read,
/// the end of that, the position, and whether the entry carries on the
/// one before it ([`continues_position`]), so that it is no change.
pub type ListedPosition<P> = (f64, f64, Option<f64>, P, bool);

/// Entry `e`'s listed position, as [`listed_positions`] gives it, in take
/// seconds: `offset_s` is where its recording starts in the take and
/// `window` its reading window already moved there (none where it reads
/// nothing); the entry's own `start_s` and `end_s` are moved by
/// `offset_s`. None when it names no position.
pub fn listed_position(
    e: &RecordingEntry,
    m: &Manifest,
    window: Option<Window>,
    offset_s: f64,
) -> Option<ListedPosition<session::Position>> {
    let p = session::Position::parse(e.position.as_deref()?)?;
    let start = e.start_s.unwrap_or(0.0) + offset_s;
    let (from, to) = match window {
        Some(w) => (w.from_s, w.to_s),
        None => {
            let end = e.end_s.map_or(start, |t| t + offset_s);
            (end, end)
        }
    };
    Some((
        start,
        from,
        to.is_finite().then_some(to),
        p,
        continues_position(e, m),
    ))
}

/// A take's changes of position (where each began, and the position)
/// and the settling after each (start, end).
pub type Positions<P> = (Vec<(f64, P)>, Vec<(f64, f64)>);

/// The positions listed (start, start of what is read, end, position,
/// carried on), as changes oldest first and the settling before each:
/// from the end of the one before (or the take's start, for the first) to
/// where its reading starts. An entry that carries on the one before it
/// ([`continues_position`]: the next file of one recording, the watch not
/// handled) is no change, so the take is one stretch across it and
/// nothing is cut there (#1166).
pub fn positions_of<P: Copy>(listed: impl Iterator<Item = ListedPosition<P>>) -> Positions<P> {
    ordered_positions(listed.map(|p| (p, false))).0
}

/// The final reading's end in take seconds. The recorded position may
/// last longer (a stopped test keeps its unused sound). Without a listed
/// end the table reads to the end of the sound, as it does live.
#[derive(Clone, Copy, Debug, Default)]
pub struct PositionEnd {
    /// A limit in the session file, rather than the length of the sound.
    to_s: Option<f64>,
}

/// Reject accidental brush strokes and leave room between dragged changes.
pub const MIN_STRETCH_S: f64 = 0.5;

/// A brush stroke this close to the newest beat sets the current position.
const LIVE_EDGE_S: f64 = 1.0;

impl PositionEnd {
    /// Pointer edits snap to tenths. Contact before or after snapping
    /// keeps the exact measurement end, even between tenths.
    pub fn edit_time(self, raw: f64, latest: f64) -> f64 {
        let end = self.through(latest);
        if raw >= end {
            end
        } else {
            ((raw.max(0.0) * 10.0).round() / 10.0).min(end)
        }
    }

    /// The same interval for the brush preview and the released stroke.
    /// The newest beat can be later than the end of a stopped measurement.
    pub fn brush(self, a: f64, b: f64, latest: f64) -> Option<(f64, f64)> {
        let from = self.edit_time(a.min(b), latest);
        let to = self.edit_time(a.max(b), latest);
        if to - from < MIN_STRETCH_S {
            return None;
        }
        let to = if to >= latest - LIVE_EDGE_S {
            self.through(latest)
        } else {
            to
        };
        Some((from, to))
    }

    /// How far a position may be read or edited given the sound available.
    pub fn through(self, end: f64) -> f64 {
        self.to_s.map_or(end, |t| t.min(end))
    }

    /// Each position's settled stretches within the sound heard so far
    /// and within the listed readings. One with nothing left is left out.
    pub fn clipped<P>(self, stretches: Vec<(P, f64, f64)>, end: f64) -> Vec<(P, f64, f64)> {
        let end = self.through(end);
        stretches
            .into_iter()
            .map(|(p, a, b)| (p, a.max(0.0), b.min(end)))
            .filter(|s| s.1 < s.2)
            .collect()
    }

    /// Save Marks lists each position once it has settled. Keep the
    /// measurement limit when the brush splits the last span, or when
    /// removing painting leaves just one. An open end stays open.
    pub fn entry(self, start: f64, next: f64, only: bool) -> (Option<f64>, Option<f64>) {
        if only && self.to_s.is_none() {
            return ((start > 0.0).then_some(start), None);
        }
        let end = self.through(next);
        (Some(start.min(end)), end.is_finite().then_some(end))
    }
}

/// Save Marks writes a position's measured start and end, with no
/// settling left. Override the session's default `measure_s` only if
/// it would cut this stretch short. An empty stretch stays empty.
pub fn position_measure_override(
    default: f64,
    start_s: Option<f64>,
    end_s: Option<f64>,
) -> Option<f64> {
    let (start, end) = (start_s?, end_s?);
    let through = |duration| measured(start, end, Some(0.0), Some(duration)).1;
    if end <= start || through(default) >= end {
        return None;
    }
    // Adding a duration rounded down in the subtraction can miss the
    // last instant. The explicit end still stops the reading exactly.
    let duration = end - start;
    Some(if through(duration) < end {
        duration.next_up()
    } else {
        duration
    })
}

/// [`positions_of`] with the last stop's reading end (#3149, #2975).
/// A folder's layout places each file's window in take seconds. Before
/// that layout is known, use the sound length only for a single file.
pub fn positions_with_end(
    m: &Manifest,
    entries: &[RecordingEntry],
    duration_s: Option<f64>,
    layout: Option<&[crate::take_context::EntryWindow]>,
) -> (Positions<session::Position>, PositionEnd) {
    let one_file = entries.windows(2).all(|w| w[0].file == w[1].file);
    let length = duration_s.filter(|_| one_file).unwrap_or(f64::INFINITY);
    ordered_positions(entries.iter().enumerate().filter_map(|(i, e)| {
        let (window, offset) = match layout {
            Some(windows) => {
                let w = windows.get(i)?;
                (w.window.as_ref().ok().copied(), w.offset_s)
            }
            None => (reading_window(e, m, None, length).ok(), 0.0),
        };
        let p = listed_position(e, m, window, offset)?;
        Some((p, e.end_s.is_some() || entry_times(e, m).1.is_some()))
    }))
}

/// Earlier stops end where the next position begins. Keep the final
/// stop's own measurement end, including whether the file specified it.
fn ordered_positions<P: Copy>(
    listed: impl Iterator<Item = (ListedPosition<P>, bool)>,
) -> (Positions<P>, PositionEnd) {
    let mut listed: Vec<_> = listed.collect();
    listed.sort_by(|(a, _), (b, _)| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut settles = Vec::new();
    for (i, &((start, from, _, p, carried), _)) in listed.iter().enumerate() {
        if carried && i > 0 {
            continue;
        }
        // The position began where the one before it ended, the first at
        // the take's start: the app saves each entry from the end of its
        // settling, the first's too. Where the one before is read on past
        // this one's start (two entries of one file, each with its own
        // window, as ym42_CR_long's third file), what it reads stays its
        // own: this one begins where that reading ends, or where its own
        // starts if sooner, as `session` reads each window (#1156).
        let began = match i.checked_sub(1).map(|j| {
            let (previous, _) = listed[j];
            previous.2
        }) {
            None => 0.0,
            Some(Some(end)) if end < start => end,
            Some(Some(end)) if end > start => end.min(from),
            Some(_) => start,
        };
        if from > began {
            settles.push((began, from));
        }
        out.push((began, p));
    }
    let to_s = listed
        .last()
        .filter(|(_, explicit)| *explicit)
        .and_then(|(p, _)| p.2);
    ((out, settles), PositionEnd { to_s })
}

/// Where no reading over a take may reach across: its breaks, each change
/// of position after the first (`changes`, oldest first) and the end of
/// each settling, in order.
pub fn reading_cuts(breaks: &[Break], changes: &[f64], settles: &[(f64, f64)]) -> Vec<f64> {
    let mut cuts: Vec<f64> = breaks.iter().map(|b| b.audio_s).collect();
    cuts.extend(changes.iter().skip(1).copied());
    cuts.extend(settles.iter().map(|s| s.1));
    cuts.sort_by(f64::total_cmp);
    cuts.dedup();
    cuts
}

/// The stretch of a recording an entry reads, seconds from its start:
/// `start_s` to `end_s`, or the whole recording when they are left out.
pub fn span_of(e: &RecordingEntry, duration_s: f64) -> Result<(f64, f64), String> {
    let start = e.start_s.unwrap_or(0.0);
    let stop = e.end_s.unwrap_or(duration_s).min(duration_s);
    if start < 0.0 || start >= stop {
        return Err(format!(
            "{}: start_s {} and end_s {} leave nothing of a {:.0} s recording",
            e.file,
            start,
            e.end_s.map_or("(end)".to_string(), |t| t.to_string()),
            duration_s
        ));
    }
    Ok((start, stop))
}

/// Whether entry `e` has nothing to read: its stretch settles right to
/// its end, which the app saves as `start_s` equal to `end_s` (the watch
/// was put in a position and moved again, or painted over, before it
/// settled). Every surface leaves such an entry out of a take's readings
/// rather than failing on it as [`span_of`] would: `session` and
/// `regress` with a note, the Watches list by reading the last entry with
/// something to read. An entry whose settling runs past its `end_s` is not
/// one of these.
pub fn reads_nothing(e: &RecordingEntry) -> bool {
    matches!((e.start_s, e.end_s), (Some(a), Some(b)) if a == b)
}
