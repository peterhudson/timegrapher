//! Masks and positions saved into a take's session file.

use super::take_io::{folder_layout, listed_in, manifest_masks, manifest_positions};
use super::*;
use timegrapher_core::take_context::{in_files, EntryWindow, FilePart};
use timegrapher_core::take_path::same;

/// The marks a take's session file holds, to tell a change made by another
/// copy of the app from one made here (#3999).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct FileMarks {
    /// In the strip's seconds.
    pub(super) masks: Vec<(f64, f64)>,
    /// Each entry's position, start, end and settling.
    positions: Vec<(Option<String>, [Option<f64>; 3])>,
}

impl FileMarks {
    pub(super) fn of(entries: &[RecordingEntry], layout: Option<&[EntryWindow]>) -> FileMarks {
        FileMarks {
            masks: manifest_masks(entries, layout),
            positions: (entries.iter())
                .map(|e| (e.position.clone(), [e.start_s, e.end_s, e.settle_s]))
                .collect(),
        }
    }

    pub(super) fn same_positions(&self, other: &FileMarks) -> bool {
        self.positions == other.positions
    }

    /// These masks, with the positions `was` held.
    pub(super) fn with_positions_of(self, was: &FileMarks) -> FileMarks {
        FileMarks {
            positions: was.positions.clone(),
            ..self
        }
    }

    /// `mine` with what was masked in the file since it was `was` masked
    /// too, and what was brought back there brought back.
    pub(super) fn masks_onto(&self, was: &FileMarks, mine: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let mut out = without(mine, &without(&was.masks, &self.masks));
        out.extend(without(&self.masks, &was.masks));
        out
    }
}

/// The marks in the session file of the take at `path` now; None where it
/// has none or it can't be read.
pub(super) fn marks_in(path: &Path) -> Option<FileMarks> {
    let (m, entries) = read_manifest(path).ok()??;
    let layout = folder_layout(path, &m, &entries);
    let windows = layout.as_ref().map(|l| l.1.as_slice());
    Some(FileMarks::of(&entries, windows))
}

/// The stretches `spans` less what `cut` covers.
fn without(spans: &[(f64, f64)], cut: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = spans.to_vec();
    for &(a, b) in cut {
        out = (out.iter())
            .flat_map(|&(x, y)| [(x, y.min(a)), (x.max(b), y)])
            .filter(|(x, y)| x < y)
            .collect();
    }
    out
}

/// Save `masked` to the entries for `path` in its take's session file,
/// leaving the rest of the file as it was, comments and keys this app
/// doesn't read too, and with `positions` (start, end and position
/// code of each stretch, as [`App::opened_entries`] gives them) put one
/// entry per stretch in place of those entries, each keeping what the
/// entry it came from said besides ([`Listed::stretches`]). Positions are
/// refused where the entries list more than one file. Marks over a file of
/// the folder that no entry is for are refused too ([`not_kept`]).
pub(super) fn save_marks_to_take(
    path: &Path,
    masked: &[[f64; 2]],
    positions: Option<&Entries>,
    recorded: &[RecordedPosition],
) -> Result<PathBuf, String> {
    let dir = take_dir(path)
        .ok_or_else(|| format!("{} has no folder", path.display()))?
        .to_path_buf();
    let file = dir.join(MANIFEST);
    let text = timegrapher_core::recorder::read_settled(&file)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    let listed = |t: &dyn toml_edit::TableLike| {
        t.get("file")
            .and_then(|f| f.as_str())
            .is_some_and(|f| lists(&dir, f, path))
    };
    let one_file = |files: Vec<String>| {
        if files.windows(2).any(|w| w[0] != w[1]) {
            Err(format!(
                "{} lists {} as more than one file, so its positions can't be saved",
                file.display(),
                capture_label(path)
            ))
        } else {
            Ok(())
        }
    };
    // The entries `listed` finds, read from the same text.
    let m: Manifest =
        toml::from_str(&text).map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    // Its positions painted again are of the sound left, and saved as such,
    // in place of all it lists: never where none is painted after the gap.
    let to_s = timegrapher_core::recorder::placed_to_s(&dir, &text, &m);
    let after = |to| (positions.iter().copied().flatten()).any(|p| p.1.is_none_or(|end| end > to));
    if to_s.is_some_and(|to| !after(to)) {
        return Err(
            "some of the take's sound is gone. Put the missing file back in its folder and open it \
             again, or unmask the sound that comes after it and paint its positions."
                .into(),
        );
    }
    let entries: Vec<RecordingEntry> = (m.recordings.iter())
        .filter(|e| lists(&dir, &e.file, path))
        .cloned()
        .collect();
    let layout = folder_layout(path, &m, &entries);
    if let Some(l) = &layout {
        if let Some(why) = not_kept(&dir, &m, &entries, l, masked, positions.is_some()) {
            return Err(format!("{} {why}", file.display()));
        }
    }
    let windows = layout.as_ref().map(|l| l.1.as_slice());
    let opened = Listed::of(&m, &entries, windows, to_s);
    let marks = Marks {
        listed: &listed,
        one_file: &one_file,
        masked,
        dir: &dir,
        layout: layout.as_ref(),
        entries: &entries,
        opened,
    };
    let changed = match doc.get_mut("recording") {
        Some(toml_edit::Item::ArrayOfTables(tables)) => marks.in_tables(tables, positions)?,
        Some(toml_edit::Item::Value(toml_edit::Value::Array(entries))) => {
            marks.in_inline(entries, positions)?
        }
        _ => 0,
    };
    if changed == 0 {
        return Err(format!(
            "{} doesn't list {}",
            file.display(),
            capture_label(path)
        ));
    }
    // With the positions, what was recorded under any painting of them: with
    // the first hour gone, nobody knows what.
    if positions.is_some() {
        let known = to_s.is_none_or(|to| to > 0.0);
        let recorded = if known { recorded } else { &[] };
        set_recorded(&mut doc, &recorded_with(&m, &entries, recorded));
    }
    let text = timegrapher_core::recorder::of_sound_left(&dir, doc.to_string());
    write_replacing(&file, &text)?;
    Ok(file)
}

/// Why marks can't be saved in the folder `dir`, laid out as `files` and its
/// `entries`' windows: positions where no entry is for one of the files, or a
/// mask added over such a file. It is the sound of none of the entries, so
/// marks put on them would be over other sound (#4575).
fn not_kept(
    dir: &Path,
    m: &Manifest,
    entries: &[RecordingEntry],
    (files, windows): &(Vec<FilePart>, Vec<EntryWindow>),
    masked: &[[f64; 2]],
    positions: bool,
) -> Option<String> {
    let mine: Vec<(f64, f64)> = masked.iter().map(|m| (m[0], m[1])).collect();
    let added = without(&mine, &FileMarks::of(entries, Some(windows)).masks);
    let over = |i: usize| {
        let mut parts = added.iter().flat_map(|&(a, b)| in_files(files, a, b));
        parts.any(|(j, _, _)| j == i)
    };
    let (_, f) = files
        .iter()
        .enumerate()
        .find(|&(i, _)| !windows.iter().any(|w| w.parts.contains(&i)) && (positions || over(i)))?;
    let name = capture_label(&f.path);
    let mut listed = m.recordings.iter().map(|e| &e.file);
    let wav = listed.find(|w| read_as(dir, w, &f.path));
    Some(match (wav, positions) {
        (Some(wav), _) => format!(
            "doesn't list {name}. It lists {wav}, which is there too: move one of the two to \
             another folder, then open the take again."
        ),
        (None, true) => format!("doesn't list {name}, so positions can't be saved there."),
        (None, false) => format!(
            "doesn't list {name}, so masks over it can't be saved there. Bring that sound \
             back into the readings to save the rest."
        ),
    })
}

/// Whether the listed `file` is a WAV still in `dir` beside `flac`, the
/// FLAC of its name read in its place, which may be another recording
/// (#3402).
fn read_as(dir: &Path, file: &str, flac: &Path) -> bool {
    let wav = dir.join(file);
    timegrapher_core::flac::is_wav(&wav)
        && wav.is_file()
        && same(&timegrapher_core::flac::kept_name(&wav), flac)
}

/// What the folder `path`, of which `files` are read, is opened without:
/// what its session file says of each WAV whose FLAC is read ([`read_as`],
/// #4588).
pub(super) fn not_used(path: &Path, files: &[PathBuf]) -> Option<String> {
    let mut wavs = timegrapher_core::take_path::listed_order(path).filter(|_| path.is_dir())?;
    wavs.retain(|w| files.iter().any(|f| read_as(path, w, f)));
    wavs.sort();
    wavs.dedup();
    (!wavs.is_empty()).then(|| {
        format!(
            "The position and masks {MANIFEST} has for {} aren't used: a FLAC of the same name \
             is there too and is read in its place. Move one of the two to another folder, \
             then open the take again.",
            wavs.join(", ")
        )
    })
}

/// Where on the strip the files are that an entry is for.
fn listed_parts(files: &[FilePart], windows: &[EntryWindow]) -> Vec<(f64, f64)> {
    (windows.iter())
        .flat_map(|w| &files[w.parts.clone()])
        .map(|f| (f.offset_s, f.offset_s + f.duration_s))
        .collect()
}

/// What [`save_marks_to_take`] puts in a session file's entries.
struct Marks<'a> {
    /// Whether an entry is one for the take's file.
    listed: &'a dyn Fn(&dyn toml_edit::TableLike) -> bool,
    /// Refuses positions where the entries list more than one file.
    one_file: &'a dyn Fn(Vec<String>) -> Result<(), String>,
    masked: &'a [[f64; 2]],
    /// The take's folder, and where each of its sound files sits on the
    /// strip when it has several: an entry for one of them keeps the masks
    /// over it, in seconds into it (#1154).
    dir: &'a Path,
    layout: Option<&'a (Vec<FilePart>, Vec<EntryWindow>)>,
    entries: &'a [RecordingEntry],
    /// The entries for the take's file as they were.
    opened: Listed,
}

impl Marks<'_> {
    /// An entry's masked stretches, or none.
    fn set(&self, t: &mut dyn toml_edit::TableLike) {
        let masked = self.masked_in(&file_of(t));
        if masked.is_empty() {
            t.remove("masked");
        } else {
            let mut spans = toml_edit::Array::new();
            for m in masked {
                spans.push(toml_edit::Array::from_iter([m[0], m[1]]));
            }
            t.insert("masked", toml_edit::value(spans));
        }
    }

    /// A stretch's position, times and masks put on `t`, a
    /// copy of the entry it came from; only the masks where it is that
    /// entry as it was.
    fn place(&self, t: &mut dyn toml_edit::TableLike, s: &Stretch) {
        if !s.as_it_was {
            place_position(t, &s.at);
        }
        if s.of_sound_left {
            // Its clock log is the whole take's.
            let ours = ["file", "position", "start_s", "end_s", "settle_s", "clock"];
            let said = t.iter().map(|(k, _)| k.to_string());
            let said: Vec<_> = said.filter(|k| !ours.contains(&k.as_str())).collect();
            for k in said {
                t.remove(&k);
            }
        }
        self.set(t);
    }

    /// The masks an entry naming `file` keeps: for one file of a folder
    /// take, those over it, cut at its ends and in seconds into it, with
    /// those it had [`Self::past_its_end`]; else every mask, in the strip's
    /// seconds.
    fn masked_in(&self, file: &str) -> Vec<[f64; 2]> {
        let named = self.dir.join(file);
        let at = self
            .layout
            .and_then(|(f, w)| Some((f, w, f.iter().position(|p| same(&p.path, &named))?)));
        let Some((files, windows, i)) = at else {
            return self.masked.to_vec();
        };
        let mut own: Vec<[f64; 2]> = (self.masked.iter())
            .flat_map(|m| in_files(files, m[0], m[1]))
            .filter(|&(j, _, _)| j == i)
            .map(|(_, a, b)| [a, b])
            .collect();
        let past = self.past_its_end(file, &files[i], &listed_parts(files, windows));
        if past.is_empty() {
            return own;
        }
        own.extend(past);
        let own = timegrapher_core::session::masked_spans(&own);
        own.into_iter().map(|(a, b)| [a, b]).collect()
    }

    /// What the entries naming `file`, at `at` on the strip, already mask
    /// past its end where no `listed` file is, and still shows masked: kept
    /// as it was, never dropped by a save of something else (#4575).
    fn past_its_end(&self, file: &str, at: &FilePart, listed: &[(f64, f64)]) -> Vec<[f64; 2]> {
        let (from, to) = (at.offset_s, at.offset_s + at.duration_s);
        let shown: Vec<(f64, f64)> = self.masked.iter().map(|m| (m[0], m[1])).collect();
        let mut out = Vec::new();
        for m in (self.entries.iter().filter(|e| e.file == file)).flat_map(|e| &e.masked) {
            let was = ((m[0] + from).max(to), m[1] + from);
            if was.0 >= was.1 {
                continue;
            }
            let brought_back = without(&[was], &shown);
            for (a, b) in without(&without(&[was], &brought_back), listed) {
                // Its own ends as the file has them, not rounded again.
                let a = if a == m[0] + from { m[0] } else { a - from };
                let b = if b == m[1] + from { m[1] } else { b - from };
                out.push([a, b]);
            }
        }
        out
    }

    /// The marks in `[[recording]]` tables; how many entries they changed.
    fn in_tables(
        &self,
        tables: &mut toml_edit::ArrayOfTables,
        positions: Option<&Entries>,
    ) -> Result<usize, String> {
        let mut changed = 0;
        let Some(positions) = positions else {
            for t in tables.iter_mut().filter(|t| (self.listed)(*t)) {
                self.set(t);
                changed += 1;
            }
            return Ok(changed);
        };
        let from: Vec<&toml_edit::Table> = tables.iter().filter(|t| (self.listed)(*t)).collect();
        (self.one_file)(from.iter().map(|t| file_of(*t)).collect())?;
        let mut out = toml_edit::ArrayOfTables::new();
        for t in tables.iter() {
            if !(self.listed)(t) {
                out.push(t.clone());
                continue;
            }
            changed += 1;
            // All of them in the place of the first, in the order given.
            if changed > 1 {
                continue;
            }
            let place = t.position();
            let mut used = vec![false; from.len()];
            for s in self.opened.stretches(positions) {
                let mut e = from[s.from].clone();
                // A comment stays on the first copy alone.
                if std::mem::replace(&mut used[s.from], true) {
                    e.decor_mut().set_prefix("\n");
                    for (_, item) in e.iter_mut() {
                        if let Some(v) = item.as_value_mut() {
                            v.decor_mut().clear();
                        }
                    }
                }
                keep_together(&mut e, place);
                self.place(&mut e, &s);
                out.push(e);
            }
        }
        *tables = out;
        Ok(changed)
    }

    /// The marks in a `recording = [...]` array of inline tables; how many
    /// entries they changed.
    fn in_inline(
        &self,
        entries: &mut toml_edit::Array,
        positions: Option<&Entries>,
    ) -> Result<usize, String> {
        let mut changed = 0;
        let Some(positions) = positions else {
            for t in entries.iter_mut().filter_map(|v| v.as_inline_table_mut()) {
                if (self.listed)(t) {
                    self.set(t);
                    changed += 1;
                }
            }
            return Ok(changed);
        };
        let from: Vec<&toml_edit::InlineTable> = (entries.iter())
            .filter_map(|v| v.as_inline_table())
            .filter(|t| (self.listed)(*t))
            .collect();
        (self.one_file)(from.iter().map(|t| file_of(*t)).collect())?;
        let mut out = toml_edit::Array::new();
        for v in entries.iter() {
            if !v.as_inline_table().is_some_and(|t| (self.listed)(t)) {
                out.push_formatted(v.clone());
                continue;
            }
            changed += 1;
            if changed > 1 {
                continue;
            }
            for s in self.opened.stretches(positions) {
                let mut e = from[s.from].clone();
                self.place(&mut e, &s);
                out.push(e);
            }
        }
        *entries = out;
        Ok(changed)
    }
}

/// The entries for a take's file as its session file lists them, before
/// its positions are put in place, in the order of the sound.
struct Listed {
    /// Which of the entries each is, as the file lists them.
    order: Vec<usize>,
    /// Where each begins, its settling with it: it runs to the next one.
    began: Vec<f64>,
    /// Each as [`entries_of`] gives a stretch, to tell one not painted.
    /// Empty where an entry names no position.
    was: Entries,
    /// What each says besides, as the file lists them.
    said: Vec<String>,
    /// To where they are of its sound, an hour's file gone from there
    /// ([`timegrapher_core::recorder::placed_to_s`]).
    to_s: f64,
}

/// One entry to write.
struct Stretch {
    /// The entry it came from, as the file lists them.
    from: usize,
    at: (Option<f64>, Option<f64>, String),
    /// It wasn't painted, nor its settling: the entry is written as it was.
    as_it_was: bool,
    /// It is after an hour that is gone, so no entry says anything of it.
    of_sound_left: bool,
}

impl Listed {
    fn of(
        m: &Manifest,
        entries: &[RecordingEntry],
        layout: Option<&[EntryWindow]>,
        to_s: Option<f64>,
    ) -> Listed {
        // With the first hour gone, not even what has no start is.
        let to_s = to_s.map_or(f64::INFINITY, |to| match to > 0.0 {
            true => to,
            false => f64::NEG_INFINITY,
        });
        let start = |i: &usize| entries[*i].start_s.unwrap_or(0.0);
        let mut order: Vec<usize> = (0..entries.len()).collect();
        order.sort_by(|a, b| start(a).total_cmp(&start(b)));
        let said = entries.iter().map(said).collect();
        let shown = manifest_positions(m, entries, None, layout);
        let end = timegrapher_core::take::read_to(listed_in(m, entries, None, layout).into_iter());
        if shown.0.len() == entries.len() {
            Listed {
                order,
                began: shown.0.iter().map(|s| s.0).collect(),
                was: entries_in(&shown, end),
                said,
                to_s,
            }
        } else {
            let began = order.iter().map(start).collect();
            Listed {
                order,
                began,
                was: Vec::new(),
                said,
                to_s,
            }
        }
    }

    /// The entries to write for `positions` in place of those listed: each
    /// stretch from the entry whose sound it is, cut where it runs on into
    /// one that says something else, so each keeps its own wind, notes,
    /// clock and reference (#3425). What is after an hour that is gone
    /// keeps the clock alone: the rest is of other sound (#4495).
    fn stretches(&self, positions: &Entries) -> Vec<Stretch> {
        let mut out: Vec<Stretch> = Vec::new();
        // Where the stretch before ended, and so this one's settling began.
        let mut ended = f64::NEG_INFINITY;
        for (start, end, code) in positions {
            let (a, b) = times(start, end);
            let settling = std::mem::replace(&mut ended, b);
            let first = out.len();
            for (k, &from) in self.order.iter().enumerate() {
                let began = match k {
                    0 => f64::NEG_INFINITY,
                    _ => self.began[k],
                };
                let ends = self.began.get(k + 1).copied().unwrap_or(f64::INFINITY);
                let ends = ends.min(self.to_s);
                let (x, y) = (a.max(began), b.min(ends));
                // One that is all settling holds no sound: it is of the
                // entry it ends in.
                if x >= y && !(a == b && began < a && a <= ends) {
                    continue;
                }
                let as_it_was = self.was.get(k).is_some_and(|(s, e, c)| {
                    let (s, e) = times(s, e);
                    c == code && y == e && x == s && settling == began
                });
                let at = (
                    if x > a { Some(x) } else { *start },
                    if y < b { Some(y) } else { *end },
                    code.clone(),
                );
                match out[first..].last_mut() {
                    Some(last) if self.said[last.from] == self.said[from] => {
                        last.at.1 = at.1;
                        last.as_it_was = false;
                    }
                    _ => out.push(Stretch {
                        from,
                        at,
                        as_it_was,
                        of_sound_left: false,
                    }),
                }
            }
            if b > self.to_s {
                out.push(Stretch {
                    from: self.order[0],
                    at: (
                        Some(self.to_s).filter(|to| *to > a).or(*start),
                        *end,
                        code.clone(),
                    ),
                    as_it_was: false,
                    of_sound_left: true,
                });
            }
        }
        out
    }
}

/// An entry's start and end, one left out reaching past the sound.
fn times(start: &Option<f64>, end: &Option<f64>) -> (f64, f64) {
    (
        start.unwrap_or(f64::NEG_INFINITY),
        end.unwrap_or(f64::INFINITY),
    )
}

/// Where the sound of a take's file runs from one of its `entries` into one
/// that says something else: Save keeps a stretch from each there, so what
/// is painted over it shows as two.
pub(super) fn joins(
    m: &Manifest,
    entries: &[RecordingEntry],
    layout: Option<&[EntryWindow]>,
) -> Vec<f64> {
    let l = Listed::of(m, entries, layout, m.placed_to_s);
    (1..l.order.len())
        .filter(|&k| l.began[k] < l.to_s && l.said[l.order[k - 1]] != l.said[l.order[k]])
        .map(|k| l.began[k])
        .collect()
}

/// What an entry says besides what Save places itself.
fn said(e: &RecordingEntry) -> String {
    let e = RecordingEntry {
        position: None,
        start_s: None,
        end_s: None,
        settle_s: None,
        masked: Vec::new(),
        ..e.clone()
    };
    format!("{e:?}")
}

/// Put an entry at `place` in the file, the tables under it, such as
/// `[recording.reference]`, right after it: copied, they would all be
/// written after its last copy, which no reader can read.
fn keep_together(t: &mut toml_edit::Table, place: Option<usize>) {
    fn put(t: &mut toml_edit::Table, at: usize) {
        t.set_position(at);
        for (_, item) in t.iter_mut() {
            match item {
                toml_edit::Item::Table(t) => put(t, at),
                toml_edit::Item::ArrayOfTables(a) => a.iter_mut().for_each(|t| put(t, at)),
                _ => {}
            }
        }
    }
    if let Some(at) = place {
        put(t, at);
    }
}

/// The file an entry names.
fn file_of(t: &dyn toml_edit::TableLike) -> String {
    t.get("file")
        .and_then(|f| f.as_str())
        .unwrap_or_default()
        .to_string()
}

/// One stretch's entry: the one it came from, with its own position and
/// times.
fn place_position(
    t: &mut dyn toml_edit::TableLike,
    (start, end, code): &(Option<f64>, Option<f64>, String),
) {
    t.insert("position", toml_edit::value(code.as_str()));
    for (key, v) in [("start_s", start), ("end_s", end)] {
        match v {
            Some(v) => t.insert(key, toml_edit::value(*v)),
            None => t.remove(key),
        };
    }
    // Each start is already after its settling: nothing to skip again.
    t.insert("settle_s", toml_edit::value(0.0));
}

/// What the session file `m` is to say was recorded under any painting,
/// `recorded` being the recording's that `entries` list. Where it lists
/// others each is named, and theirs stays as it was (#3961): one that
/// names none, as files had it before, is read for each, so each gets it.
fn recorded_with(
    m: &Manifest,
    entries: &[RecordingEntry],
    recorded: &[RecordedPosition],
) -> Vec<RecordedPosition> {
    let ours = |f: &str| entries.iter().any(|e| e.file == f);
    let of = |r: &RecordedPosition, file: &str| RecordedPosition {
        file: Some(file.to_string()),
        ..r.clone()
    };
    let mut others: Vec<&str> = (m.recordings.iter().map(|e| e.file.as_str()))
        .filter(|f| !ours(f))
        .collect();
    others.sort_unstable();
    others.dedup();
    if others.is_empty() {
        return recorded.to_vec();
    }
    let mut out = Vec::new();
    for r in &m.recorded {
        match &r.file {
            Some(f) if ours(f) => {}
            Some(_) => out.push(r.clone()),
            None => out.extend(others.iter().map(|f| of(r, f))),
        }
    }
    let own = entries.first().map_or("", |e| &e.file);
    out.extend(recorded.iter().map(|r| of(r, own)));
    out
}

/// What was recorded under any painting of the positions, or none.
fn set_recorded(doc: &mut toml_edit::DocumentMut, recorded: &[RecordedPosition]) {
    if recorded.is_empty() {
        doc.remove("recorded");
        return;
    }
    let mut out = toml_edit::ArrayOfTables::new();
    for r in recorded {
        let mut t = toml_edit::Table::new();
        if let Some(f) = &r.file {
            t.insert("file", toml_edit::value(f.as_str()));
        }
        t.insert("position", toml_edit::value(r.position.as_str()));
        for (key, v) in [("start_s", r.start_s), ("end_s", r.end_s)] {
            if let Some(v) = v {
                t.insert(key, toml_edit::value(v));
            }
        }
        out.push(t);
    }
    doc.insert("recorded", toml_edit::Item::ArrayOfTables(out));
}

#[cfg(test)]
#[path = "session_marks_tests.rs"]
mod tests;
