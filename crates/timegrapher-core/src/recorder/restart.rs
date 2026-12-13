//! A Test Plan's Run Down can outlive the app that began it (#3062).
//! Each streamed plan save keeps the last block's arrival independently
//! of the clock log's cadence. Restart opens no old sound for writing:
//! the watch holds those hours, a fresh recording folder holds the new
//! ones, and Save Again updates that same take.

use super::*;
use crate::clockstore::InputId;
use crate::library::Library;
use crate::plan::{self, store, PlanLink, Run, Step};
use crate::session::Manifest;
use serde::Deserialize;
use std::sync::Arc;

/// The exact point a streamed plan copy reached. The time the copy was
/// saved can be later and the last line of clock.csv can be earlier.
#[derive(Serialize, Deserialize)]
pub(super) struct Checkpoint {
    link: PlanLink,
    frame: u64,
    at: SystemTime,
}

/// Held through the last pending save, even if its recorder goes first.
/// Like a recording folder's lock, this is beside the take, never in it.
#[derive(Debug, Clone)]
pub(super) struct Claim {
    dir: PathBuf,
    link: PlanLink,
    _lock: Arc<File>,
    resumed: bool,
}

impl Claim {
    pub(super) fn is_at(&self, dir: &Path) -> bool {
        self.dir == dir
    }

    /// A save queued on another thread can outlive the bench. Check
    /// the destination again there, before touching the old files. In
    /// particular, never replace a sound file that appeared since the
    /// restart but is not a segment of the take.
    pub(super) fn check(&self) -> io::Result<()> {
        if !self.resumed {
            return Ok(());
        }
        let saved = Saved::read(&self.dir, &self.link)?;
        saved.check_entries(&self.dir)
    }

    fn take(dir: &Path, link: PlanLink, resumed: bool) -> io::Result<Self> {
        let path = lock_path(dir);
        let file = match File::create_new(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                regular_file(&path)?;
                File::options().write(true).open(&path)?
            }
            Err(e) => return Err(e),
        };
        file.try_lock().map_err(io::Error::from)?;
        Ok(Self {
            dir: dir.into(),
            link,
            resumed,
            _lock: Arc::new(file),
        })
    }
}

impl Recorder {
    /// Keep a streamed plan take busy for as long as it can be written.
    /// A resumed take must still be the one selected at the restart.
    pub(super) fn plan_save(
        &mut self,
        dir: &Path,
        files: &[(&str, &[u8])],
        streamed: bool,
    ) -> io::Result<Option<Checkpoint>> {
        if !streamed && self.plan_claim.as_ref().is_none_or(|c| c.dir != dir) {
            return Ok(None);
        }
        let manifest = files.iter().find(|(n, _)| *n == take::MANIFEST);
        let link = manifest.and_then(|(_, bytes)| {
            let text = std::str::from_utf8(bytes).ok()?;
            toml::from_str::<Manifest>(text).ok()?.plan_run
        });
        if let Some(c) = &self.plan_claim {
            if c.dir != dir || Some(&c.link) != link.as_ref() {
                return Err(io::Error::other("the plan's take changed during recording"));
            }
        }
        let Some(link) = link.filter(|_| streamed) else {
            return Ok(None);
        };
        if self.plan_claim.is_none() {
            self.plan_claim = Some(Claim::take(dir, link.clone(), false)?);
        }
        Ok(self
            .last_block
            .map(|(at, frame)| Checkpoint { link, frame, at }))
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
        let (dir, link, started) = run_take(library, run, now)?;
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
        let hours = saved.hours(&dir)?;
        let (clock, logged) = saved.clock(&dir)?;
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
        r.plan_claim = Some(claim);
        r.plan_cuts = saved.plan_cuts;
        r.restart_at = Some(end);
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

/// Require exactly one matching take, in its own watch. A stale launch
/// prompt is no authority to write after a run has changed or ended.
fn run_take(
    library: &Library,
    run: &Run,
    now: SystemTime,
) -> io::Result<(PathBuf, PlanLink, String)> {
    let watch = library
        .watches
        .iter()
        .find(|w| w.watch.id == run.watch)
        .ok_or_else(|| io::Error::other("the plan's watch is missing"))?;
    let path = store::run_path(&watch.dir, run.id()).map_err(io::Error::other)?;
    regular_file(&path)?;
    if store::load_run(&path).map_err(io::Error::other)? != *run {
        return Err(io::Error::other("the plan run changed"));
    }
    let unix = now
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs_f64();
    let interrupted = plan::interrupted(run, &watch.takes, unix)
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
    let started = t
        .started_utc
        .clone()
        .ok_or_else(|| io::Error::other("unknown start of take"))?;
    Ok((dir, link, started))
}

#[derive(Deserialize)]
struct Saved {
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
    fn read(dir: &Path, link: &PlanLink) -> io::Result<Self> {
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
    fn hours(&self, dir: &Path) -> io::Result<Vec<HeldWhole>> {
        let mut hours = Vec::new();
        let mut frames = 0u64;
        let rate = self.info.sample_rate;
        for (i, name) in self.segments.iter().enumerate() {
            let wav = format!("audio-{:03}.wav", i + 1);
            if *name != wav && *name != as_flac(&wav) {
                return Err(io::Error::other("invalid recording segment"));
            }
            let at = dir.join(name);
            let len = regular_file(&at)?.len();
            // Both WAV and FLAC headers can still name every frame
            // after a file has lost its end. Decode in bounded blocks
            // once at restart, never on the recurring saves.
            let mut decoded = 0u64;
            let info = crate::audio::stream(&at, 1 << 16, |b| decoded += b.len() as u64)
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
                name: name.clone(),
                at,
                len,
            });
        }
        self.check_entries(dir)?;
        let length = crate::take_length::length_s(frames, rate);
        if frames != self.plan_checkpoint.frame
            || (self.duration_s * rate as f64).round() != frames as f64
            || self
                .breaks
                .iter()
                .any(|b| b.frame >= frames || b.audio_s > length)
            || self.breaks.windows(2).any(|w| w[0].frame >= w[1].frame)
            || self
                .plan_cuts
                .iter()
                .any(|f| !self.breaks.iter().any(|b| b.frame == *f))
        {
            return Err(io::Error::other(
                "the take does not match its recorded frames",
            ));
        }
        Ok(hours)
    }

    fn check_entries(&self, dir: &Path) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let name = entry?.file_name();
            let name = name.to_string_lossy();
            if is_sound(&name) && !self.segments.iter().any(|n| n == &name) {
                return Err(io::Error::other("unexpected recording segment in the take"));
            }
        }
        Ok(())
    }

    fn clock(&self, dir: &Path) -> io::Result<(String, bool)> {
        let path = dir.join(take::CLOCK_LOG);
        regular_file(&path)?;
        let text = read_settled(&path)?;
        let invalid = || io::Error::other("the clock log does not match the recording");
        let mut rows = text.lines().filter(|l| !l.starts_with('#'));
        if !text.ends_with('\n') || rows.next() != Some("unix_s,frames") {
            return Err(invalid());
        }
        let mut last = None;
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
            if f == 0 || last.is_some_and(|(prev, n)| at <= prev || f <= n) {
                return Err(invalid());
            }
            last = Some((at, f));
        }
        let (time, frame) = last.ok_or_else(invalid)?;
        let c = &self.plan_checkpoint;
        if frame > c.frame || time > c.at || (frame == c.frame) != (time == c.at) {
            return Err(invalid());
        }
        Ok((text, frame == c.frame))
    }
}
