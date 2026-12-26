//! A take kept as its analysis alone, kept on the disk as it is recorded
//! (#1514): every [`EVERY_S`] of sound, the beats, amplitude windows and
//! Tick Tock profiles found since are written as a part of their own in
//! `analysis.partial/` in the take's folder, and `partial.json` is
//! rewritten to list it. Should the recording end without its save (a
//! crash, a power cut), the take can still be opened up to its last part
//! ([`read`]).
//!
//! A part is never rewritten: it holds only what the reading can no longer
//! change ([`Writer::after_chunk`]), but for the take's sides being named
//! the other way round, which `partial.json` records
//! ([`Partial::renamed_before`]) and [`read`] applies. Each part's files
//! are written beside their names, put on the disk and moved into place,
//! and the folder put on the disk, before `partial.json` lists them;
//! `partial.json` lists each file's length and SHA-256, and [`read`]
//! reads nothing it doesn't list. The take's own save is written from the
//! reading, not from the parts ([`crate::keeper::Keeper::finish`]); the
//! parts are removed once it is in place ([`remove`]).

use crate::amplitude::{self, AmplitudeWindow};
use crate::analysis_take::{self, Header, Stored, StretchProfiles};
use crate::archive::sha256_hex;
use crate::beats::Beat;
use crate::stream::{Seen, StreamConfig};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The folder the parts are kept in, inside the take's folder.
pub const DIR: &str = "analysis.partial";
/// The list of parts.
pub const HEADER: &str = "partial.json";
/// [`Partial::format`].
pub const FORMAT: &str = "timegrapher.analysis.partial/1";
/// Sound, seconds, each part holds: about 250 kB a part.
pub const EVERY_S: f64 = 600.0;
/// The most `partial.json` may hold: a 50-hour take lists 300 parts in
/// about 150 kB.
const MAX_HEADER: u64 = 16 << 20;

/// What `partial.json` holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partial {
    /// [`FORMAT`].
    pub format: String,
    /// The analysis as far as the parts reach: [`Header::duration_s`] is
    /// the last part's end, and the rows are the parts' together. No USB
    /// line clock, signal median or beat shape: those are measured when
    /// the take is saved. [`Header::clipped_samples`] counts up to the
    /// chunk read last, which may be past the last part's end.
    pub header: Header,
    pub parts: Vec<Part>,
    /// The parts, from the first, written before the take's sides were
    /// named the other way round ([`crate::beats::SideCheck`]): every beat
    /// in them is numbered one further, and each window's and profile's
    /// sides swapped, when they are read.
    pub renamed_before: Option<usize>,
}

/// One part: the sound it covers, seconds, and its files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Part {
    pub from_s: f64,
    pub to_s: f64,
    pub beats: PartFile,
    pub windows: PartFile,
    pub profiles: PartFile,
    /// The windows' sides the amplitude gate left out (`rows`: the
    /// windows with one).
    pub culled: PartFile,
    /// The window sides and profiles whose drop was not apart from the
    /// sound before it (`rows`: its rows; #2641). None in parts written
    /// before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_apart: Option<PartFile>,
    /// Why its windows' sides have no unlock, where the sound isn't too
    /// faint for one (`rows`: its rows; #2822). None in parts written
    /// before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_unlock: Option<PartFile>,
}

/// One file of a part, as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartFile {
    pub rows: usize,
    pub bytes: u64,
    pub sha256: String,
}

/// The name of part `i`'s file of `kind`: its number from 1, then the
/// file `analysis/` keeps the rows in.
fn part_name(i: usize, kind: &str) -> String {
    format!("{:04}-{kind}", i + 1)
}

/// How far the parts reach, as the recording goes on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Checkpointed {
    /// The last part's end, seconds of sound; 0 before the first.
    pub to_s: f64,
    /// Why the last part or list couldn't be written; none once one is.
    /// The recording and its reading go on, and the part is tried again
    /// after the next chunk.
    pub failed: Option<String>,
}

/// Writes the parts of a take being kept ([`crate::keeper::KeepAs`]).
pub(crate) struct Writer {
    dir: PathBuf,
    take: PathBuf,
    every_s: f64,
    /// How long an amplitude window is, seconds.
    window_s: f64,
    partial: Partial,
    /// Beats, profiles and side swaps of the reading written so far.
    beats: usize,
    profiles: usize,
    swaps: usize,
    /// `partial.json` is behind what the parts say.
    stale: bool,
    status: Arc<Mutex<Checkpointed>>,
}

/// What a [`Writer`] needs besides each chunk read.
pub(crate) struct Writing<'a> {
    pub take: &'a Path,
    pub every_s: f64,
    pub sample_rate: u32,
    pub bytes_per_frame: u32,
    pub cfg: &'a StreamConfig,
    pub software: serde_json::Value,
    pub status: Arc<Mutex<Checkpointed>>,
}

impl Writer {
    pub(crate) fn new(w: Writing) -> Writer {
        let header = Header {
            format: analysis_take::FORMAT.into(),
            software: w.software,
            audio: false,
            note: analysis_take::NO_SOUND.into(),
            sample_rate: w.sample_rate,
            bytes_per_frame: w.bytes_per_frame,
            duration_s: 0.0,
            bph: 0,
            lift_deg: w.cfg.analysis.amplitude.lift_deg,
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            settings: analysis_take::settings(w.cfg),
            beats: 0,
            windows: 0,
            profiles: 0,
            usb_clock: None,
            signal_median: None,
            shape: Vec::new(),
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
        };
        Writer {
            dir: w.take.join(DIR),
            take: w.take.to_path_buf(),
            every_s: w.every_s,
            window_s: w.cfg.analysis.amplitude_window_s,
            partial: Partial {
                format: FORMAT.into(),
                header,
                parts: Vec::new(),
                renamed_before: None,
            },
            beats: 0,
            profiles: 0,
            swaps: 0,
            stale: false,
            status: w.status,
        }
    }

    /// The chunk just read, `seen`, with the stretches profiled so far
    /// (`profiles`, every one ending by `profiled_to_s`): a part written
    /// for each [`Writer::every_s`] of sound that nothing read later can
    /// change. That is once the watch is heard (its beat rate is settled),
    /// before the chunk's own stretch (whose beats the next chunk may
    /// change), before a jump whose sides are still to be told apart (a
    /// swap there renumbers the beats after it), and where every
    /// amplitude window and profile is in.
    pub(crate) fn after_chunk(
        &mut self,
        seen: &Seen,
        profiles: &[StretchProfiles],
        profiled_to_s: f64,
    ) {
        for &(_, t) in &seen.swaps[self.swaps..] {
            // A swap at a jump renumbers only beats from the jump on, all
            // after the parts; naming the sides renumbers every beat.
            debug_assert!(t >= self.partial.header.duration_s || t == f64::NEG_INFINITY);
            if t == f64::NEG_INFINITY && !self.partial.parts.is_empty() {
                debug_assert!(self.partial.renamed_before.is_none());
                self.partial.renamed_before = Some(self.partial.parts.len());
                self.stale = true;
            }
        }
        self.swaps = seen.swaps.len();
        let safe_s = seen
            .core_a
            .min(seen.pending.unwrap_or(f64::INFINITY))
            .min(seen.windows_to_s)
            .min(profiled_to_s);
        let mut failed = None;
        let mut wrote = false;
        while seen.heard && self.next_to_s() <= safe_s {
            if let Err(e) = self.write_part(seen, profiles) {
                failed = Some(e);
                break;
            }
            wrote = true;
        }
        if failed.is_none() && self.stale {
            failed = self.write_header().err();
            wrote |= failed.is_none();
        }
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        status.to_s = self.partial.header.duration_s;
        // A failure stands until a later write works: a chunk with no
        // part due says nothing new, whenever the reading thread gets to
        // it.
        if failed.is_some() || wrote {
            status.failed = failed;
        }
    }

    /// The next part's end, seconds.
    fn next_to_s(&self) -> f64 {
        self.partial.header.duration_s + self.every_s
    }

    /// The next part, from `seen` and `profiles`, written and listed.
    fn write_part(&mut self, seen: &Seen, profiles: &[StretchProfiles]) -> Result<(), String> {
        let (from_s, to_s) = (self.partial.header.duration_s, self.next_to_s());
        let n_beats = seen.beats[self.beats..].partition_point(|b| b.time < to_s);
        let beats = &seen.beats[self.beats..self.beats + n_beats];
        let clipped: Vec<f64> = seen
            .clipped_beats
            .iter()
            .copied()
            .filter(|&t| from_s <= t && t < to_s)
            .collect();
        let here = |w: &AmplitudeWindow| from_s <= w.start_s && w.start_s < to_s;
        // Whole chunks, as a side is faint against its own chunk's (#2878).
        let chunks = seen.windows.iter().filter(|c| c.1.iter().any(here));
        let mut windows = crate::keeper::windows_as_kept(chunks, seen.swaps, self.window_s);
        windows.retain(here);
        let n_profiles = profiles[self.profiles..].partition_point(|p| p.end_s <= to_s);
        let profiles = &profiles[self.profiles..self.profiles + n_profiles];
        let i = self.partial.parts.len();
        let gz = |bytes: &[u8]| analysis_take::gzip(bytes).map_err(|e| e.to_string());
        let files = [
            (
                analysis_take::BEATS,
                beats.len(),
                gz(analysis_take::beats_rows(beats, &clipped, seen.bph).as_bytes())?,
            ),
            (
                analysis_take::WINDOWS,
                windows.len(),
                gz(analysis_take::windows_csv(&windows).as_bytes())?,
            ),
            (
                analysis_take::PROFILES,
                profiles.len(),
                gz(&analysis_take::profiles_bin(profiles))?,
            ),
            (
                analysis_take::CULLED,
                windows.iter().filter(|w| w.has_culled()).count(),
                gz(analysis_take::culled_csv(&windows).as_bytes())?,
            ),
            {
                let csv = analysis_take::not_apart_csv(&windows, profiles);
                let rows = csv.lines().count() - 1;
                (analysis_take::NOT_APART, rows, gz(csv.as_bytes())?)
            },
            {
                let csv = analysis_take::no_unlock_csv(&windows);
                let rows = csv.lines().count() - 1;
                (analysis_take::NO_UNLOCK, rows, gz(csv.as_bytes())?)
            },
        ];
        self.make_dir()?;
        for (kind, _, bytes) in &files {
            crate::library::write_atomic(&self.dir.join(part_name(i, kind)), bytes)?;
        }
        sync_folder(&self.dir)?;
        let [b, w, p, c, a, n] = files.map(|(_, rows, bytes)| PartFile {
            rows,
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
        let was = (self.partial.header.clone(), self.partial.parts.len());
        let h = &mut self.partial.header;
        h.duration_s = to_s;
        h.bph = seen.bph;
        h.clipped_samples = seen.clipped_samples;
        h.jumps = seen.jumps.iter().copied().filter(|&t| t < to_s).collect();
        h.sided = seen.sided.iter().copied().filter(|&t| t < to_s).collect();
        h.lock_template_kept = seen.lock_template_kept;
        // A later window may lock on, so each part's list says it anew.
        h.rate_guessed = seen.rate_guessed;
        h.beats += b.rows;
        h.windows += w.rows;
        h.profiles += p.rows;
        self.partial.parts.push(Part {
            from_s,
            to_s,
            beats: b,
            windows: w,
            profiles: p,
            culled: c,
            not_apart: Some(a),
            no_unlock: Some(n),
        });
        if let Err(e) = self.write_header() {
            // Not listed: written again, under the same names, next time.
            self.partial.header = was.0;
            self.partial.parts.truncate(was.1);
            return Err(e);
        }
        self.beats += n_beats;
        self.profiles += n_profiles;
        Ok(())
    }

    /// The parts' folder, made once.
    fn make_dir(&self) -> Result<(), String> {
        if !self.dir.is_dir() {
            std::fs::create_dir_all(&self.dir)
                .map_err(|e| format!("{}: {e}", self.dir.display()))?;
            sync_folder(&self.take)?;
        }
        Ok(())
    }

    fn write_header(&mut self) -> Result<(), String> {
        self.make_dir()?;
        let text = serde_json::to_string_pretty(&self.partial).map_err(|e| e.to_string())? + "\n";
        crate::library::write_atomic(&self.dir.join(HEADER), text.as_bytes())?;
        sync_folder(&self.dir)?;
        self.stale = false;
        Ok(())
    }
}

fn sync_folder(dir: &Path) -> Result<(), String> {
    crate::recorder::sync_folder(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

fn invalid(m: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m)
}

/// Whether the take folder `take` holds parts kept while it was recorded.
pub fn exists(take: &Path) -> bool {
    take.join(DIR).join(HEADER).is_file()
}

/// Whether the take folder `take` is kept as its parts alone: a test
/// kept as its analysis alone whose save never finished (the app stopped,
/// the power went), so it holds its parts and no `analysis/` (2c of
/// #1514). Opened, it reads to its last part ([`read`]).
pub fn only(take: &Path) -> bool {
    exists(take) && !analysis_take::is_analysis_only(take)
}

/// The take `take` kept as its analysis alone, read: from `analysis/`, or
/// for one kept as its parts alone ([`only`]), to its last part.
pub fn read_kept(take: &Path) -> io::Result<Stored> {
    match only(take) {
        true => read(take).map(|r| r.stored),
        false => analysis_take::read(take),
    }
}

/// Whether `take` is kept as its analysis alone, from `analysis/` or its
/// parts ([`only`]).
pub fn is_kept(take: &Path) -> bool {
    analysis_take::is_analysis_only(take) || only(take)
}

/// How long the sound the parts of `take` cover is, from `partial.json`
/// alone: the last part's end, as [`read`] gives it when every part reads.
pub fn length_s(take: &Path) -> io::Result<f64> {
    let partial = read_list(&take.join(DIR))?;
    Ok(partial.parts.last().map_or(0.0, |p| p.to_s))
}

/// A take read from its parts ([`read`]).
#[derive(Debug, Clone)]
pub struct Recovered {
    /// The take as far as the parts read reach: its header's
    /// `duration_s`, jumps and row counts are those of the parts read.
    pub stored: Stored,
    /// The parts left out, from the first that didn't read on, and why;
    /// none when every part listed was read.
    pub left_out: Option<String>,
}

/// The take in the folder `take` as far as the parts kept while it was
/// recorded reach: each part `partial.json` lists, its files checked
/// against their length and SHA-256 and read as `analysis/` would be, up
/// to the first that doesn't read, which with every part after it is
/// left out ([`Recovered::left_out`]). Refused when `partial.json`
/// doesn't read, or no part does.
pub fn read(take: &Path) -> io::Result<Recovered> {
    let dir = take.join(DIR);
    let partial = read_list(&dir)?;
    let mut header = partial.header;
    let mut all = Rows::default();
    let mut end_s = 0.0;
    let mut left_out = None;
    for (i, part) in partial.parts.iter().enumerate() {
        let renamed = partial.renamed_before.is_some_and(|n| i < n);
        match read_on(&dir, (i, part), end_s, renamed, &all, header.bph) {
            Ok(mut rows) => {
                end_s = part.to_s;
                all.beats.append(&mut rows.beats);
                all.clipped.append(&mut rows.clipped);
                all.windows.append(&mut rows.windows);
                all.profiles.append(&mut rows.profiles);
            }
            Err(e) if i == 0 => return Err(e),
            Err(e) => {
                let n = partial.parts.len();
                left_out = Some(format!(
                    "parts {} to {n} of {n}, from {} s: {e}",
                    i + 1,
                    part.from_s
                ));
                break;
            }
        }
    }
    if partial.parts.is_empty() {
        return Err(invalid(format!("{DIR}/{HEADER} lists no part")));
    }
    let Rows {
        beats,
        clipped,
        mut windows,
        profiles,
    } = all;
    header.duration_s = end_s;
    header.jumps.retain(|&t| t < end_s);
    header.sided.retain(|&t| t < end_s);
    (header.beats, header.windows, header.profiles) = (beats.len(), windows.len(), profiles.len());
    // Screened as a lever's; a reading for a co-axial screens them again
    // ([`crate::take::kept_at_lift`]).
    amplitude::reject_side_outliers(
        &mut windows,
        amplitude::OUTLIER_SPAN_S,
        crate::escapement::Escapement::SwissLever,
    );
    Ok(Recovered {
        stored: analysis_take::stored_from(header, (beats, clipped), windows, profiles),
        left_out,
    })
}

/// Part `i`, `part`, read on from the parts read so far, `before`, which
/// end at `end_s`: its beats numbered one further when `renamed`.
fn read_on(
    dir: &Path,
    (i, part): (usize, &Part),
    end_s: f64,
    renamed: bool,
    before: &Rows,
    bph: u32,
) -> io::Result<Rows> {
    if part.from_s != end_s || part.to_s <= part.from_s {
        return Err(invalid(format!(
            "{DIR}/{HEADER}: part {} doesn't follow on",
            i + 1
        )));
    }
    let mut rows = read_part(dir, i, part, bph)?;
    if let (Some(f), Some(l)) = (rows.beats.first(), before.beats.last()) {
        if f.time <= l.time || f.index + i64::from(renamed) <= l.index {
            return Err(invalid(format!(
                "{DIR}/{}: its first beat doesn't follow the part before",
                part_name(i, analysis_take::BEATS)
            )));
        }
    }
    if renamed {
        rows.beats.iter_mut().for_each(|b| b.index += 1);
        rows.windows
            .iter_mut()
            .for_each(AmplitudeWindow::swap_sides);
        rows.profiles
            .iter_mut()
            .for_each(StretchProfiles::swap_sides);
    }
    Ok(rows)
}

/// `partial.json` in the parts' folder `dir`, checked.
fn read_list(dir: &Path) -> io::Result<Partial> {
    let file = std::fs::File::open(dir.join(HEADER))
        .map_err(|e| io::Error::new(e.kind(), format!("{DIR}/{HEADER}: {e}")))?;
    let raw = crate::archive::read_limited(file, MAX_HEADER)?;
    if raw.len() as u64 > MAX_HEADER {
        return Err(invalid(format!("{DIR}/{HEADER} is too large")));
    }
    let partial: Partial =
        serde_json::from_slice(&raw).map_err(|e| invalid(format!("{DIR}/{HEADER}: {e}")))?;
    if partial.format != FORMAT {
        return Err(invalid(format!("{DIR}/{HEADER} is not a take's parts")));
    }
    analysis_take::check_header(&partial.header)
        .map_err(|e| invalid(format!("{DIR}/{HEADER}: {e}")))?;
    Ok(partial)
}

/// What a part holds, or the parts together.
#[derive(Default)]
struct Rows {
    beats: Vec<Beat>,
    clipped: Vec<f64>,
    windows: Vec<AmplitudeWindow>,
    profiles: Vec<StretchProfiles>,
}

/// Part `i` in the parts' folder `dir`, as `part` lists it, its beats at
/// `bph`.
fn read_part(dir: &Path, i: usize, part: &Part, bph: u32) -> io::Result<Rows> {
    let at = |kind: &str| format!("{DIR}/{}", part_name(i, kind));
    let load = |kind: &str, f: &PartFile| -> io::Result<Vec<u8>> {
        let path = dir.join(part_name(i, kind));
        let failed = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", at(kind)));
        let not_listed = || invalid(format!("{} isn't as {HEADER} lists it", at(kind)));
        // Its size first, so a large file in its place isn't read.
        if std::fs::metadata(&path).map_err(failed)?.len() != f.bytes {
            return Err(not_listed());
        }
        let bytes = std::fs::read(&path).map_err(failed)?;
        if bytes.len() as u64 != f.bytes || sha256_hex(&bytes) != f.sha256 {
            return Err(not_listed());
        }
        let limit = analysis_take::MAX_ANALYSIS_FILE;
        let out = crate::archive::read_limited(GzDecoder::new(&bytes[..]), limit)
            .map_err(|e| invalid(format!("{}: {e}", at(kind))))?;
        if out.len() as u64 > limit {
            return Err(invalid(format!("{} unpacks to too much", at(kind))));
        }
        Ok(out)
    };
    let text = |kind: &str, f: &PartFile| -> io::Result<String> {
        String::from_utf8(load(kind, f)?).map_err(|e| invalid(format!("{}: {e}", at(kind))))
    };
    let bad = |kind: &'static str| move |e: String| invalid(format!("{}: {e}", at(kind)));
    use analysis_take::{BEATS, CULLED, NOT_APART, NO_UNLOCK, PROFILES, WINDOWS};
    let (beats, clipped) =
        analysis_take::parse_beats(&text(BEATS, &part.beats)?, bph).map_err(bad(BEATS))?;
    let mut windows =
        analysis_take::parse_windows(&text(WINDOWS, &part.windows)?).map_err(bad(WINDOWS))?;
    analysis_take::parse_culled(&text(CULLED, &part.culled)?, &mut windows).map_err(bad(CULLED))?;
    let mut profiles =
        analysis_take::parse_profiles(&load(PROFILES, &part.profiles)?).map_err(bad(PROFILES))?;
    let listed = |kind: &str, f: &PartFile| -> io::Result<String> {
        let csv = text(kind, f)?;
        if csv.lines().count().saturating_sub(1) != f.rows {
            return Err(invalid(format!(
                "{} doesn't hold the rows {HEADER} lists",
                at(kind)
            )));
        }
        Ok(csv)
    };
    if let Some(f) = &part.not_apart {
        analysis_take::parse_not_apart(&listed(NOT_APART, f)?, &mut windows, &mut profiles)
            .map_err(bad(NOT_APART))?;
    }
    match &part.no_unlock {
        Some(f) => analysis_take::parse_no_unlock(&listed(NO_UNLOCK, f)?, &mut windows)
            .map_err(bad(NO_UNLOCK))?,
        None => analysis_take::no_unlock_unkept(&mut windows),
    }
    let culled = windows.iter().filter(|w| w.has_culled()).count();
    for (kind, want, got) in [
        (BEATS, part.beats.rows, beats.len()),
        (WINDOWS, part.windows.rows, windows.len()),
        (PROFILES, part.profiles.rows, profiles.len()),
        (CULLED, part.culled.rows, culled),
    ] {
        if want != got {
            return Err(invalid(format!(
                "{} holds {got} rows where {HEADER} says {want}",
                at(kind)
            )));
        }
    }
    Ok(Rows {
        beats,
        clipped,
        windows,
        profiles,
    })
}

/// Remove the parts from the take folder `take`, once its save is in
/// place; none there is no error.
pub fn remove(take: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(take.join(DIR)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chunk read up to `to_s` with nothing in it, the watch heard.
    fn seen(to_s: f64) -> Seen<'static> {
        Seen {
            x: &[],
            raw: &[],
            x0: 0,
            core_a: to_s,
            beats: &[],
            bph: 21_600,
            swaps: &[],
            pending: None,
            heard: true,
            windows: &[],
            windows_to_s: to_s,
            clipped_beats: &[],
            clipped_samples: 0,
            jumps: &[],
            sided: &[],
            lock_template_kept: false,
            rate_guessed: false,
        }
    }

    /// Each part's list keeps whether the rate is only guessed (#2583),
    /// as `analysis/` does: a take with no watch heard reopens from its
    /// parts on Auto, not at the rate guessed from its noise, and once a
    /// later window locks on, the next part's list says so.
    #[test]
    fn the_parts_keep_whether_the_rate_is_guessed() {
        let take =
            std::env::temp_dir().join(format!("tg-checkpoint-guessed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&take);
        std::fs::create_dir_all(&take).unwrap();
        let mut w = Writer::new(Writing {
            take: &take,
            every_s: 12.0,
            sample_rate: 48_000,
            bytes_per_frame: 2,
            cfg: &StreamConfig::default(),
            software: serde_json::json!({"name": "timegrapher", "version": "test"}),
            status: Arc::new(Mutex::new(Checkpointed::default())),
        });
        let guessed = |rate_guessed| Seen {
            rate_guessed,
            ..seen(12.0)
        };
        w.after_chunk(&guessed(true), &[], 12.0);
        let back = read(&take).unwrap().stored;
        assert_eq!(back.header.duration_s, 12.0);
        assert!(back.header.rate_guessed && back.log.rate_guessed);
        w.after_chunk(
            &Seen {
                rate_guessed: false,
                ..seen(24.0)
            },
            &[],
            24.0,
        );
        let back = read(&take).unwrap().stored;
        assert_eq!(back.header.duration_s, 24.0);
        assert!(!back.header.rate_guessed && !back.log.rate_guessed);
        let _ = std::fs::remove_dir_all(take);
    }

    /// A part keeps the window sides whose drop was not apart (#2641) in
    /// its own file, read back with their edges; a part whose file holds
    /// other rows than its list says is refused, and a part listed before
    /// #2641, with no such file, reads as none not apart.
    #[test]
    fn a_part_keeps_the_sides_not_apart() {
        let take = std::env::temp_dir().join(format!("tg-checkpoint-apart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&take);
        std::fs::create_dir_all(&take).unwrap();
        let mut w = Writer::new(Writing {
            take: &take,
            every_s: 12.0,
            sample_rate: 48_000,
            bytes_per_frame: 2,
            cfg: &StreamConfig::default(),
            software: serde_json::json!({"name": "timegrapher", "version": "test"}),
            status: Arc::new(Mutex::new(Checkpointed::default())),
        });
        let window = |start_s: f64| AmplitudeWindow {
            start_s,
            end_s: start_s + 2.0,
            even_deg: None,
            odd_deg: Some(250.0),
            beat_error_ms: None,
            beat_error_unlock_ms: Some(0.1),
            even_unlock_ms: None,
            odd_unlock_ms: Some(-6.0),
            even_drop_ms: None,
            odd_drop_ms: Some(-0.25),
            extra: None,
            sound_1: [0.3, 0.3],
        };
        let mut ws = vec![window(1.0), window(3.0), window(5.0)];
        ws[0].set_not_apart([Some([-6.25, -0.5]), None]);
        ws[2].set_not_apart([Some([-6.5, -0.75]), None]);
        ws[1].edit_extra(|x| x.under_reach = true);
        let windows = vec![(0, ws)];
        w.after_chunk(
            &Seen {
                windows: &windows,
                ..seen(12.0)
            },
            &[],
            12.0,
        );
        let apart = |take: &Path| -> io::Result<Vec<_>> {
            Ok(read(take)?
                .stored
                .log
                .amplitude_windows
                .iter()
                .map(AmplitudeWindow::not_apart)
                .collect())
        };
        assert_eq!(
            apart(&take).unwrap(),
            [
                [Some([-6.25, -0.5]), None],
                [None, None],
                [Some([-6.5, -0.75]), None]
            ]
        );
        let list = take.join(DIR).join(HEADER);
        let kept = std::fs::read_to_string(&list).unwrap();
        let mut json: serde_json::Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(json["parts"][0]["not_apart"]["rows"], 2);
        json["parts"][0]["not_apart"]["rows"] = 3.into();
        std::fs::write(&list, json.to_string()).unwrap();
        let e = apart(&take).unwrap_err().to_string();
        assert!(e.contains(analysis_take::NOT_APART), "{e}");
        json["parts"][0]
            .as_object_mut()
            .unwrap()
            .remove("not_apart");
        std::fs::write(&list, json.to_string()).unwrap();
        assert!(apart(&take).unwrap().iter().all(|a| *a == [None, None]));
        // Why a window has no unlock is kept the same way (#2822), and isn't
        // known in a part listed before it.
        let why = |take: &Path| -> io::Result<Vec<_>> {
            let ws = read(take)?.stored.log.amplitude_windows;
            let why = |w: &AmplitudeWindow| (w.extra().under_reach, w.extra().no_unlock_unkept);
            Ok(ws.iter().map(why).collect())
        };
        std::fs::write(&list, &kept).unwrap();
        let known = [(false, false), (true, false), (false, false)];
        assert_eq!(why(&take).unwrap(), known);
        let mut json: serde_json::Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(json["parts"][0]["no_unlock"]["rows"], 1);
        json["parts"][0]["no_unlock"]["rows"] = 2.into();
        std::fs::write(&list, json.to_string()).unwrap();
        let e = why(&take).unwrap_err().to_string();
        assert!(e.contains(analysis_take::NO_UNLOCK), "{e}");
        json["parts"][0]
            .as_object_mut()
            .unwrap()
            .remove("no_unlock");
        std::fs::write(&list, json.to_string()).unwrap();
        let unknown = [(false, false), (false, true), (false, false)];
        assert_eq!(why(&take).unwrap(), unknown);
        let _ = std::fs::remove_dir_all(take);
    }

    /// The parts leave out a side too faint in its chunk, as a save does
    /// (#2878), told from the whole chunk and not the part's own windows:
    /// here Tick is faint through most of the first part.
    #[test]
    fn a_part_leaves_out_the_sides_a_save_does() {
        let take = std::env::temp_dir().join(format!("tg-checkpoint-faint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&take);
        std::fs::create_dir_all(&take).unwrap();
        let mut w = Writer::new(Writing {
            take: &take,
            every_s: 12.0,
            sample_rate: 48_000,
            bytes_per_frame: 2,
            cfg: &StreamConfig::default(),
            software: serde_json::json!({"name": "timegrapher", "version": "test"}),
            status: Arc::new(Mutex::new(Checkpointed::default())),
        });
        let window = |i: usize| AmplitudeWindow {
            start_s: 2.0 * i as f64,
            end_s: 2.0 * i as f64 + 2.0,
            even_deg: Some(250.0),
            odd_deg: Some(250.0),
            beat_error_ms: Some(0.1),
            beat_error_unlock_ms: Some(0.1),
            even_unlock_ms: Some(-10.0),
            odd_unlock_ms: Some(-10.0),
            even_drop_ms: Some(0.0),
            odd_drop_ms: Some(0.0),
            extra: None,
            sound_1: [if i < 5 { 0.1 } else { 1.0 }, 1.0],
        };
        let windows = vec![(0, (0..12).map(window).collect::<Vec<_>>())];
        let of_part = Seen {
            windows: &windows,
            ..seen(24.0)
        };
        w.after_chunk(&of_part, &[], 24.0);
        let back = read(&take).unwrap().stored.log.amplitude_windows;
        let unlocks: Vec<_> = (back.iter())
            .map(|w| (w.even_unlock_ms.is_some(), w.odd_unlock_ms.is_some()))
            .collect();
        let want: Vec<_> = (0..12).map(|i| (i >= 5, true)).collect();
        assert_eq!(unlocks, want);
        let _ = std::fs::remove_dir_all(take);
    }

    /// A part that can't be written says why until one is: a chunk after
    /// it with no part due leaves the failure standing, however the
    /// reading thread's chunks land (#1744's Windows run).
    #[test]
    fn a_failure_stands_until_a_part_is_written() {
        let dir = std::env::temp_dir().join(format!("tg-checkpoint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A file where the take's folder should be.
        let blocked = dir.join("a file");
        std::fs::write(&blocked, b"").unwrap();
        let status = Arc::new(Mutex::new(Checkpointed::default()));
        let mut w = Writer::new(Writing {
            take: &blocked,
            every_s: 12.0,
            sample_rate: 48_000,
            bytes_per_frame: 2,
            cfg: &StreamConfig::default(),
            software: serde_json::json!({"name": "timegrapher", "version": "test"}),
            status: status.clone(),
        });
        let failed = || status.lock().unwrap().failed.clone();
        w.after_chunk(&seen(24.0), &[], 24.0);
        let why = failed().expect("a part was due");
        assert!(why.contains(DIR), "{why}");
        w.after_chunk(&seen(6.0), &[], 6.0);
        assert_eq!(failed(), Some(why));
        let _ = std::fs::remove_dir_all(dir);
    }
}
