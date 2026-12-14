//! A Test Plan's Run Down can outlive the app that began it (#3062).
//! Each streamed plan save keeps the last block's arrival independently
//! of the clock log's cadence. Restart opens no old sound for writing:
//! the watch holds those hours, a fresh recording folder holds the new
//! ones, and Save Again updates that same take.

use super::plan_copy::Claim;
use super::*;
use crate::clockstore::InputId;
use crate::library::Library;
use crate::plan::{self, store, PlanLink, Run, Step};
use crate::session::Manifest;
use serde::Deserialize;

#[path = "restart_history.rs"]
mod history;

/// The exact point a streamed plan copy reached. The time the copy was
/// saved can be later and the last line of clock.csv can be earlier.
#[derive(Serialize, Deserialize)]
pub(super) struct Checkpoint {
    link: PlanLink,
    frame: u64,
    at: SystemTime,
}

impl Recorder {
    /// Keep a streamed plan take busy for as long as it can be written.
    /// A resumed take must still be the one selected at the restart.
    pub(super) fn plan_save(
        &mut self,
        dir: &Path,
        files: &[(&str, &[u8])],
        mode: SaveMode,
    ) -> io::Result<(Option<Checkpoint>, Option<Claim>)> {
        if mode != SaveMode::Stream && self.plan_claims.is_empty() {
            return Ok((None, None));
        }
        let manifest = files.iter().find(|(n, _)| *n == take::MANIFEST);
        let link = manifest.and_then(|(_, bytes)| {
            let text = std::str::from_utf8(bytes).ok()?;
            toml::from_str::<Manifest>(text).ok()?.plan_run
        });
        let known = self.plan_claims.iter().find(|c| c.is_at(dir));
        if let Some(first) = self.plan_claims.first() {
            if Some(&first.link) != link.as_ref() {
                if mode != SaveMode::Stream && known.is_none() {
                    return Ok((None, None));
                }
                return Err(io::Error::other("the plan's take changed during recording"));
            }
            if mode == SaveMode::Stream && known.is_none() {
                return Err(io::Error::other("the plan's take changed during recording"));
            }
        }
        let Some(link) = link else {
            return Ok((None, None));
        };
        // Stop writes back to the watch even after Save As has moved
        // live saves elsewhere. Each copy has its own saved hours.
        let claim = match known {
            Some(c) => c.queued(),
            None => {
                let c = Claim::take(dir, link.clone(), false)?;
                if self.plan_claims.is_empty() {
                    self.plan_claims.push(c.clone());
                }
                c.queued()
            }
        };
        let checkpoint = match mode {
            SaveMode::Final => None,
            SaveMode::SaveAs | SaveMode::Stream => {
                self.last_block
                    .map(|(at, frame)| Checkpoint { link, frame, at })
            }
        };
        Ok((checkpoint, Some(claim)))
    }

    /// Carry on a Run Down from a stopped app's last streamed copy.
    /// Call off the drawing thread before noting Resume on the run,
    /// while the library is held. This reads each sound file in full.
    /// The returned UTC for Run::resume is the last capture or, if the
    /// app stopped again before saving anything new, the last resume.
    /// The next block starts a new file with a break at that frame.
    /// The bench and its Resume control follow in the app part of A7b.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn restart_run_down(
        library: &Library,
        run: &Run,
        parent: &Path,
        input: &InputId,
        rate: u32,
        now: SystemTime,
    ) -> io::Result<(Self, String)> {
        let (dir, link, started, watch) = run_take(library, run, now)?;
        if crate::library::resolved(parent).starts_with(crate::library::resolved(&dir)) {
            return Err(io::Error::other(
                "the live recording needs a separate folder",
            ));
        }
        let claim = Claim::take(&dir, link.clone(), true)?;
        let saved = Saved::open(&dir, &link, input, rate, now)?;
        if saved.started_utc != started {
            return Err(io::Error::other(
                "the take changed since the library was read",
            ));
        }
        let hours = saved.hours(&claim, |_| Ok(()))?;
        let (clock, logged) = saved.clock(&dir, run)?;
        claim.check_pinned()?;
        // The take is now locked by this recorder. Recheck the run
        // and its sibling takes without trying to acquire it again.
        history::unique(&dir, &link)?;
        check_run(&watch, run)?;
        let end = saved.plan_checkpoint.at;
        let mut r = Self::start(parent, saved.info)?;
        if r.lock.is_none() {
            return Err(io::Error::other("the new recording could not be locked"));
        }
        // The new folder's log starts with every old byte. Complete its
        // last line only if the cut fell between regular clock samples.
        r.clock.seek(io::SeekFrom::Start(0))?;
        r.clock.get_mut().set_len(0)?;
        r.clock.write_all(clock.as_bytes())?;
        r.frames = saved.plan_checkpoint.frame;
        r.last_block = Some((end, r.frames));
        r.logged = logged.then_some(end);
        r.log_last_block()?;
        r.first_position = saved.first_position;
        r.started_utc = saved.started_utc;
        r.device_id = saved.device_id;
        r.device_twin = saved.device_twin;
        r.notes = saved.notes;
        r.breaks = saved.breaks;
        r.segments = saved.segments;
        r.released = hours;
        r.keep_saved_hours_in_copy();
        r.note_copy(&dir);
        r.plan_claims.push(claim);
        r.plan_cuts = saved.plan_cuts;
        r.restart_at = Some((end, now));
        r.resumed_on = Some(input.name.clone());
        r.write_session(None, None)?;
        // An app can stop again before the first new streamed save.
        // The log must still start its gap at the original frame.
        let captured = utc(end);
        let later = run.cuts.last().filter(|c| {
            crate::full_wind::unix_of_utc(&c.resumed) > crate::full_wind::unix_of_utc(&captured)
        });
        Ok((r, later.map_or(captured, |c| c.resumed.clone())))
    }
}

fn check_run(watch: &Path, run: &Run) -> io::Result<()> {
    let path = store::run_path(watch, run.id()).map_err(io::Error::other)?;
    regular_file(&path)?;
    if store::load_run(&path).map_err(io::Error::other)? != *run {
        return Err(io::Error::other("the plan run changed"));
    }
    Ok(())
}

/// Require exactly one matching take, in its own watch. A stale launch
/// prompt is no authority to write after a run has changed or ended.
fn run_take(
    library: &Library,
    run: &Run,
    now: SystemTime,
) -> io::Result<(PathBuf, PlanLink, String, PathBuf)> {
    let watch = library
        .watches
        .iter()
        .find(|w| w.watch.id == run.watch)
        .ok_or_else(|| io::Error::other("the plan's watch is missing"))?;
    check_run(&watch.dir, run)?;
    let unix = now
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs_f64();
    let interrupted = plan::interrupted_in(run, watch, unix)
        .filter(|cut| {
            matches!(run.plan.steps[cut.step], Step::RunDown { .. }) && cut.at_unix <= unix
        })
        .ok_or_else(|| io::Error::other("no interrupted Run Down at this time"))?;
    let link = run.link(interrupted.step);
    let mut takes = watch
        .takes
        .iter()
        .filter(|t| t.plan_run.as_ref() == Some(&link));
    let t = takes
        .next()
        .filter(|t| {
            t.audio
                && !t.incomplete
                && interrupted.take.as_ref() == Some(&t.name)
                && takes.next().is_none()
        })
        .ok_or_else(|| io::Error::other("a single complete Run Down take is needed"))?;
    let dir = watch.take_dir(t);
    library.take_in_library(&dir).map_err(io::Error::other)?;
    for d in [&watch.dir, &watch.dir.join(crate::library::TAKES), &dir] {
        if !fs::symlink_metadata(d)?.is_dir() {
            return Err(io::Error::other("the plan's take needs its own folder"));
        }
    }
    history::unique(&dir, &link)?;
    let started = t
        .started_utc
        .clone()
        .ok_or_else(|| io::Error::other("unknown start of take"))?;
    Ok((dir, link, started, watch.dir.clone()))
}

/// The last capture of the selected take, read at launch only. A cached
/// take's audio duration does not include the time nobody was listening.
pub(crate) fn last_capture(dir: &Path, link: &PlanLink, start: &str) -> Option<f64> {
    let s = Saved::read(dir, link).ok()?;
    let c = s.plan_checkpoint;
    if s.started_utc != start
        || c.frame == 0
        || s.info.sample_rate == 0
        || (s.duration_s * f64::from(s.info.sample_rate)).round() != c.frame as f64
    {
        return None;
    }
    let at = c.at.duration_since(UNIX_EPOCH).ok()?.as_secs_f64();
    (at >= crate::full_wind::unix_of_utc(start)?).then_some(at)
}

#[derive(Deserialize)]
pub(super) struct Saved {
    #[serde(flatten)]
    info: SessionInfo,
    device_id: Option<String>,
    #[serde(default)]
    device_twin: bool,
    first_position: String,
    started_utc: String,
    duration_s: f64,
    segments: Vec<String>,
    notes: Vec<Note>,
    #[serde(default)]
    breaks: Vec<Break>,
    #[serde(default)]
    plan_cuts: Vec<u64>,
    plan_checkpoint: Checkpoint,
}

impl Saved {
    pub(super) fn read(dir: &Path, link: &PlanLink) -> io::Result<Self> {
        let read = |name: &str| {
            let p = dir.join(name);
            regular_file(&p)?;
            read_settled(&p)
        };
        let manifest: Manifest =
            toml::from_str(&read(take::MANIFEST)?).map_err(io::Error::other)?;
        if manifest.audio == Some(false)
            || manifest.recordings.iter().any(|r| r.file != ".")
            || manifest.plan_run.as_ref() != Some(link)
            || dir.join(crate::power_reserve::FILE).try_exists()?
        {
            return Err(io::Error::other("the take is not the unfinished Run Down"));
        }
        let s: Self = serde_json::from_str(&read(take::RECORD)?).map_err(io::Error::other)?;
        if s.plan_checkpoint.link != *link {
            return Err(io::Error::other("the plan's take changed during recording"));
        }
        Ok(s)
    }

    fn open(
        dir: &Path,
        link: &PlanLink,
        input: &InputId,
        rate: u32,
        now: SystemTime,
    ) -> io::Result<Self> {
        let s = Self::read(dir, link)?;
        let checkpoint = &s.plan_checkpoint;
        if checkpoint.at > now
            || checkpoint.frame == 0
            || crate::full_wind::unix_of_utc(&s.started_utc)
                > crate::full_wind::unix_of_utc(&utc(checkpoint.at))
        {
            return Err(io::Error::other(
                "the plan checkpoint does not match this restart",
            ));
        }
        let saved = InputId {
            id: s.device_id.clone(),
            name: s.info.device.clone(),
        };
        if rate == 0
            || s.info.sample_rate != rate
            || !saved.same(input)
            || saved.id.as_deref().is_none_or(str::is_empty)
            || input.id.is_none()
        {
            return Err(io::Error::other(
                "the take needs its original input and sample rate",
            ));
        }
        Ok(s)
    }

    /// Accept only the exact sequence written by this recorder, never a
    /// path from a manifest, a spare hour, or two encodings of an hour.
    pub(super) fn hours(
        &self,
        claim: &Claim,
        mut before_decode: impl FnMut(&Path) -> io::Result<()>,
    ) -> io::Result<Vec<HeldWhole>> {
        let dir = &claim.dir;
        let mut hours = Vec::new();
        let mut frames = 0u64;
        let mut starts = Vec::new();
        let rate = self.info.sample_rate;
        for (i, name) in self.segments.iter().enumerate() {
            starts.push(frames);
            let wav = format!("audio-{:03}.wav", i + 1);
            if *name != wav && *name != as_flac(&wav) {
                return Err(io::Error::other("invalid recording segment"));
            }
            let at = dir.join(name);
            let (len, pin) = claim.pin_segment(name)?;
            before_decode(&at)?;
            // Both WAV and FLAC headers can still name every frame
            // after a file has lost its end. Decode in bounded blocks
            // once at restart, never on the recurring saves.
            let mut decoded = 0u64;
            let info =
                crate::audio::stream_file(&at, pin.file()?, 1 << 16, |b| decoded += b.len() as u64)
                    .map_err(io::Error::other)?;
            let n = info
                .frames
                .filter(|&n| n > 0 && n <= SEGMENT_S * u64::from(rate))
                .ok_or_else(|| io::Error::other("unknown recording length"))?;
            if info.sample_rate != rate || info.bytes_per_frame != STORED_BITS as u32 / 8 {
                return Err(io::Error::other(
                    "the sound does not match the recording format",
                ));
            }
            if decoded != n {
                return Err(io::Error::other("a recording segment is incomplete"));
            }
            frames = frames
                .checked_add(n)
                .ok_or_else(|| io::Error::other("too many frames"))?;
            hours.push(HeldWhole {
                pin: Some(pin),
                name: name.clone(),
                at,
                len,
            });
        }
        self.check_entries(dir)?;
        claim.check_pinned()?;
        self.check_boundaries(&starts, frames)?;
        Ok(hours)
    }

    pub(super) fn check_entries(&self, dir: &Path) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let name = entry?.file_name();
            let name = name.to_string_lossy();
            if is_sound(&name) && !self.segments.iter().any(|n| n == &name) {
                return Err(io::Error::other("unexpected recording segment in the take"));
            }
        }
        Ok(())
    }

    fn clock(&self, dir: &Path, run: &Run) -> io::Result<(String, bool)> {
        let path = dir.join(take::CLOCK_LOG);
        regular_file(&path)?;
        let text = read_settled(&path)?;
        let invalid = || io::Error::other("the clock log does not match the recording");
        let mut rows = text.lines().filter(|l| !l.starts_with('#'));
        if !text.ends_with('\n') || rows.next() != Some("unix_s,frames") {
            return Err(invalid());
        }
        let mut last = None;
        let mut cuts = self.plan_cuts.iter().peekable();
        for row in rows {
            let (at, frame) = row.split_once(',').ok_or_else(invalid)?;
            let (s, ns) = at.split_once('.').ok_or_else(invalid)?;
            if ns.len() != 9 {
                return Err(invalid());
            }
            let elapsed = std::time::Duration::new(
                s.parse().map_err(|_| invalid())?,
                ns.parse().map_err(|_| invalid())?,
            );
            let at = UNIX_EPOCH.checked_add(elapsed).ok_or_else(invalid)?;
            let f = frame.parse::<u64>().map_err(|_| invalid())?;
            if f == 0
                || f > self.plan_checkpoint.frame
                || last.is_some_and(|(prev, n)| at <= prev || f <= n)
            {
                return Err(invalid());
            }
            if let Some((prev, n)) = last {
                let marked = cuts.next_if_eq(&&n).is_some();
                self.check_gap(run, marked, (prev, n), (at, f))?;
            }
            last = Some((at, f));
        }
        let (time, frame) = last.ok_or_else(invalid)?;
        let c = &self.plan_checkpoint;
        if cuts.next().is_some()
            || frame > c.frame
            || time > c.at
            || (frame == c.frame) != (time == c.at)
        {
            return Err(invalid());
        }
        Ok((text, frame == c.frame))
    }
}
