//! Saving what the microphone hears, so every test can be analysed again.
//!
//! A recording is a folder holding the audio as files of at most an hour
//! each (`audio-001.flac`, `audio-002.flac`, ...), a clock log
//! (`clock.csv`: system time against frames captured, every 10 s) and
//! `session.json` with the watch, position, lift angle and settings.
//! `timegrapher long <folder>/ --clock <folder>/clock.csv` reads it as one
//! continuous recording calibrated against the system clock.
//!
//! Each hour is written as a WAV (`audio-001.wav`), whose header a flush
//! keeps whole should the program stop. Once the hour closes (it is full,
//! listening pauses), a thread of its own keeps it as FLAC ([`crate::flac::keep_as_flac`], #503), and `session.json` names
//! the FLAC from then on. A copy saved meanwhile holds every closed hour
//! as FLAC too; only an hour still being written is copied as a WAV.
//!
//! A pause leaves the audio running straight on but the time between out:
//! listening again starts a new file, the clock log gets a line either side
//! of the gap (frames running on, none made up across it), and
//! `session.json` gains a `breaks` entry with the frame it starts at, its
//! file, the host time of its first frame, the gap and the input. A take
//! never paused has no `breaks` key at all. `frame` counts from the take's
//! first frame (frame 0 of `audio-001.wav`) and runs on across files, so
//! `audio_s` is `frame` over the sample rate; readers key on `frame`, and
//! `segment`, `utc` and `device` are for people.

use crate::capture::Block;
use crate::take;
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod claim;
mod closed_hour;
mod glitch_gap;
mod live_files;
#[cfg(test)]
mod no_sound_tests;
mod on_disk;
#[cfg(test)]
mod on_disk_tests;
mod plan_copy;
mod recorded;
mod released;
#[cfg(test)]
mod released_tests;
mod restart;
pub(crate) use restart::last_capture;
#[cfg(test)]
mod restart_tests;
#[cfg(test)]
mod sample_tests;
mod saved_flac;
#[cfg(test)]
mod session_file_tests;
mod settle;
use closed_hour::{open_closed_hour, open_in_place};
pub use glitch_gap::{GLITCH_GAP_MIN_S, GLITCH_SPAN_S};
pub use on_disk::{mend_stopped, sound_on_disk_s};
pub use recorded::{recorded_setup, saved_ranges, Moved, RecordedSetup, SavedRange, MOVED_TO};
use released::HeldWhole;
pub use saved_flac::{holding_wav, keep_saved_as_flac, keep_saved_as_flac_unless};
use settle::{held_open, settled};
pub use settle::{read_settled, rename_settled, sync_file, sync_folder};

/// Bits a sample of every take's sound is kept at, whatever the
/// microphone gives. Four 24-bit takes held nothing in their low 8 bits
/// and read the same kept at 16 (#1176); the stand's noise is a few
/// 16-bit steps, rounding adds a third of one.
pub const STORED_BITS: u16 = 16;

/// A sample of sound between -1 and 1 as it is kept at [`STORED_BITS`]:
/// rounded to the nearest step, full scale one step short of the top.
/// The recorder keeps a microphone's sound this way, and a floating-point
/// WAV is kept as FLAC this way ([`crate::flac::encode_wav`]). Not a
/// number keeps as 0.
pub fn stored_sample(s: f32) -> i32 {
    let full = ((1u64 << (STORED_BITS - 1)) - 1) as f32;
    (s.clamp(-1.0, 1.0) * full).round() as i32
}

/// A `bits`-bit integer sample as it is kept at [`STORED_BITS`]: rounded
/// to the nearest step, half away from zero, the top kept in range. One
/// already at [`STORED_BITS`] or fewer keeps as it is, so sound from a
/// 16-bit microphone in a wider file keeps exactly.
pub fn stored_int(x: i32, bits: u16) -> i32 {
    match bits.checked_sub(STORED_BITS) {
        None | Some(0) => x,
        Some(drop) => {
            let top = (1i64 << (STORED_BITS - 1)) - 1;
            let r = (x as f64 / (1u64 << drop) as f64).round() as i64;
            r.clamp(-top - 1, top) as i32
        }
    }
}

/// What is known about a recording when it starts.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct SessionInfo {
    pub watch: String,
    /// Position code: DU, DD, CU, CD, CL or CR.
    pub position: String,
    pub lift_deg: f64,
    /// Beat rate set by hand; `None` when it is guessed.
    pub bph: Option<u32>,
    pub device: String,
    pub sample_rate: u32,
    /// The microphone's own depth; its sound is kept at [`STORED_BITS`].
    pub bits: u16,
    /// Program and version that made the recording.
    pub software: String,
    /// The calibre picked, empty when none (left out of the file then), so
    /// sound that is never saved opens with it (#2396).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub calibre: String,
    /// The take's own escapement, as `session.toml`'s `escapement` key
    /// sets it, outranking its calibre's; None (left out) for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escapement: Option<crate::escapement::Escapement>,
}

/// Something that happened during the recording, at a time in the audio.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Note {
    pub audio_s: f64,
    pub utc: String,
    pub text: String,
}

#[derive(Serialize)]
struct SessionFile<'a> {
    #[serde(flatten)]
    info: &'a SessionInfo,
    /// The input's endpoint id, beside its name `device` (#2406).
    #[serde(skip_serializing_if = "Option::is_none")]
    device_id: Option<&'a str>,
    /// Another input offered had its name (#2406).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    device_twin: bool,
    /// The position it started in; `position` is the latest (#2397).
    first_position: &'a str,
    started_utc: &'a str,
    ended_utc: Option<String>,
    duration_s: f64,
    segments: Vec<String>,
    notes: &'a [Note],
    /// Left out altogether while there are none, so a take that was never
    /// paused reads as it always has.
    #[serde(skip_serializing_if = "<[Break]>::is_empty")]
    breaks: &'a [Break],
    /// Only a streamed plan copy needs the exact last block on restart.
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_checkpoint: Option<restart::Checkpoint>,
    /// The breaks due to a stopped app, by frame, apart from ordinary
    /// pauses and lost sound.
    #[serde(skip_serializing_if = "<[u64]>::is_empty")]
    plan_cuts: &'a [u64],
    /// Readings at the end, as the program saw them.
    result: Option<&'a serde_json::Value>,
}

/// Where listening carried on after a pause. The audio runs straight on
/// across it, but the time between is missing, so a reader starts afresh
/// there: a fresh lock on the beats, and a clock fit that doesn't span it.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct Break {
    /// Seconds of audio before it, for people.
    pub audio_s: f64,
    /// Frames in the whole take before it; readers key on this.
    pub frame: u64,
    /// The file the sound after it starts in: a new one after a pause,
    /// usually the one being written where sound was lost and listening ran
    /// on (#2605; the next, at a break exactly where an hour ends). Readers
    /// key on `frame`, never on this.
    pub segment: String,
    /// Host time of the first frame after it.
    pub utc: String,
    /// Host time from the last frame before it to the first after it, from
    /// the clock log's lines either side; at a glitch, the step in the
    /// blocks' arrival across it ([`GLITCH_SPAN_S`]).
    pub gap_s: f64,
    /// The input listened to after it (another card has its own clock
    /// error).
    pub device: String,
}

const SEGMENT_S: u64 = 3600;

/// A take kept while it records has its sound added to its copy each time
/// this much more has been heard ([`Recorder::begin_stream_save`]). This
/// is the save cadence, not a bound on loss during a failed write.
pub const STREAM_EVERY_S: f64 = 5.0;
/// In a recording folder whose take records into its copy as it goes, the
/// file naming that copy's folder: sound left here after a crash is
/// already there, but for its last few seconds. Never copied with a save.
pub const STREAMED_TO: &str = "streamed-to.txt";

/// After a failed save of a take kept while it records, the next is tried
/// this much later.
pub const STREAM_RETRY: std::time::Duration = std::time::Duration::from_secs(60);
const CLOCK_EVERY_S: f64 = 10.0;
/// Over the first seconds of a take the clock log gets a line every
/// [`CLOCK_EARLY_EVERY_S`] instead, so a take of a few seconds still has
/// the entries a clock fit needs ([`crate::clock::ClockFit`] wants three
/// after it drops a stray one). Few enough that a log still reaches
/// [`crate::clock::MIN_POINTS`] entries, where it may correct a rate,
/// only after about a minute.
pub const CLOCK_EARLY_S: f64 = 3.0;
const CLOCK_EARLY_EVERY_S: f64 = 1.0;

/// A clock log's fit, `fit`, for a take `duration_s` long. A take too
/// short for its log to hold the entries a fit needs, one Stopped within
/// [`CLOCK_EARLY_S`] (two lines a second apart, #2334), is read on the
/// sound card's clock, as a take with no log is: its short log is no
/// fault, and none is returned. Over a longer take, a log too short to
/// fit is, said in the error's words.
pub fn fit_unless_short(
    fit: Result<crate::clock::ClockFit, crate::clock::ClockError>,
    duration_s: f64,
) -> Result<Option<crate::clock::ClockFit>, String> {
    match fit {
        Err(crate::clock::ClockError::TooFewPoints(_)) if duration_s <= CLOCK_EARLY_S => Ok(None),
        fit => fit.map(Some).map_err(|e| e.to_string()),
    }
}

/// Whether the clock log takes a line for a block that arrived at `at`,
/// with `audio_s` of the take written by its end, when the last line on
/// the regular cadence was for a block that arrived at `last` (`None`: no
/// line yet, or a break since): every [`CLOCK_EVERY_S`], or
/// [`CLOCK_EARLY_EVERY_S`] over the first [`CLOCK_EARLY_S`].
pub fn clock_line_due(audio_s: f64, last: Option<SystemTime>, at: SystemTime) -> bool {
    let every = if audio_s <= CLOCK_EARLY_S + 1e-9 {
        CLOCK_EARLY_EVERY_S
    } else {
        CLOCK_EVERY_S
    };
    match last {
        None => true,
        Some(t) => at
            .duration_since(t)
            .map(|d| d.as_secs_f64() >= every - 1e-9)
            .unwrap_or(false),
    }
}

pub struct Recorder {
    live: live_files::LiveFiles,
    dir: PathBuf,
    info: SessionInfo,
    /// The position at the start, which `set_info` never changes: later
    /// positions are the "position" notes.
    first_position: String,
    started_utc: String,
    writer: Option<hound::WavWriter<BufWriter<File>>>,
    segments: Vec<String>,
    /// Closed hours being kept as FLAC, by their WAV's name.
    converting: Vec<(String, Converting)>,
    /// Whether closed hours are kept as FLAC; only a test keeps them WAVs.
    keep_flac: bool,
    /// A test holds the next closed hour's FLAC back until it sends or
    /// drops the other end (`released_tests::hold_flac`).
    #[cfg(test)]
    hold_flac: Option<std::sync::mpsc::Receiver<()>>,
    /// Whether the sound is written at all ([`Recorder::without_sound`]).
    sound: bool,
    seg_frames: u64,
    frames: u64,
    clock: BufWriter<File>,
    last_clock: Option<SystemTime>,
    /// The arrival of the block the clock log's last line is for.
    logged: Option<SystemTime>,
    /// The latest block's arrival and the frames written by then.
    last_block: Option<(SystemTime, u64)>,
    /// Paused: the host time of the last frame before the pause, until
    /// listening carries on.
    paused_at: Option<SystemTime>,
    /// A real pause before a final save. A live input gap also has a
    /// paused_at time, but listening continues through it.
    listening_paused: bool,
    /// Save As may redirect streaming. The final save still returns
    /// to the watch, so every destination stays claimed until then.
    plan_claims: Vec<plan_copy::Claim>,
    /// Its breaks due to a stopped app, by frame.
    plan_cuts: Vec<u64>,
    /// Last sound and earliest possible new sound, until the first block back.
    restart_at: Option<(SystemTime, SystemTime)>,
    /// Sound lost before the next block ([`Recorder::sound_lost`]).
    lost_s: Option<f64>,
    glitch: glitch_gap::GlitchGap,
    /// The input listened to after the pause, when it was named.
    resumed_on: Option<String>,
    /// The input's endpoint id, and whether another input offered had
    /// its name ([`Recorder::on_endpoint`]).
    device_id: Option<String>,
    device_twin: bool,
    breaks: Vec<Break>,
    notes: Vec<Note>,
    /// The folder name the first copy was saved under, so Save Again lands
    /// in the same place.
    saved_name: Option<std::ffi::OsString>,
    /// Each copy saved, by the folder it is in (resolved) and its name: a
    /// save into one of those folders updates that copy, and into any
    /// other is a new copy there, never into a take of the same name (#2401).
    copies: Vec<(PathBuf, std::ffi::OsString)>,
    /// A folder made for a copy not yet saved ([`Recorder::claim_first_copy`]).
    claimed: Option<PathBuf>,
    /// The hour still being written as the last save left it in the copy,
    /// and its length there: the next save into the same copy adds only
    /// what came since ([`Recorder::begin_stream_save`]).
    grown: Option<(PathBuf, u64)>,
    /// Whether a closed hour its saved copy holds whole is kept there
    /// alone ([`Recorder::keep_saved_hours_in_copy`]).
    copy_alone: bool,
    /// Closed hours the saved copy holds alone, read from there (#2040).
    released: Vec<HeldWhole>,
    /// Each closed hour the last save wrote, at its length there (#2052).
    saved_hours: released::SavedHours,
    /// Closed hours a save checked in its copy, kept here until no thread
    /// is keeping them as FLAC here.
    releasing: Vec<HeldWhole>,
    saved_plan: Option<plan_copy::Receipt>,
    /// Readers of the hours here ([`Recorder::hold_hours_for`]): none is
    /// let go while one is still reading.
    readers: Vec<std::sync::Weak<()>>,
    /// Held locked while recording ([`in_use`]), beside the folder rather
    /// than in it, so a save never copies it.
    lock: Option<File>,
}

/// A closed hour being kept as FLAC on a thread of its own.
type Converting = std::thread::JoinHandle<Result<PathBuf, crate::audio::AudioError>>;

/// Whether `name` is one of a recording's sound files, as the recorder
/// names them: no companion file may take such a name.
fn is_sound(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("audio-")
}

/// The lock file beside a recording folder while it is being recorded.
fn lock_path(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(".lock");
    dir.with_file_name(name)
}

/// Whether the recording folder `dir` is being recorded into now, by this
/// app or another copy of it: its lock is held. The system lets go of a
/// lock when its holder quits or is killed, so a folder left behind reads
/// as not in use.
pub fn in_use(dir: &Path) -> bool {
    match File::open(lock_path(dir)) {
        Ok(f) => matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)),
        Err(_) => false,
    }
}

/// Remove the lock file a recording left beside `dir`, when nothing holds
/// it.
pub fn remove_stale_lock(dir: &Path) {
    if !in_use(dir) {
        let _ = fs::remove_file(lock_path(dir));
    }
}

fn io_err(e: hound::Error) -> io::Error {
    match e {
        hound::Error::IoError(e) => e,
        other => io::Error::other(other.to_string()),
    }
}

impl Recorder {
    /// Start a recording in a new folder under `parent`, named after the
    /// start time, the watch and the position.
    pub fn start(parent: &Path, info: SessionInfo) -> io::Result<Recorder> {
        let now = SystemTime::now();
        let started_utc = utc(now);
        let mut name = stamp_of(&started_utc);
        let watch = safe_name(&info.watch);
        if !watch.is_empty() {
            name = format!("{name}_{watch}");
        }
        name = format!("{name}_{}", safe_name(&info.position));
        let dir = new_dir(parent, &name)?;
        // Best effort: a system that can't lock only loses the in-use check.
        let lock = File::create(lock_path(&dir))
            .ok()
            .filter(|f| f.try_lock().is_ok());
        let mut clock = BufWriter::new(File::create(dir.join(take::CLOCK_LOG))?);
        writeln!(
            clock,
            "# system time (Unix seconds) against audio frames captured"
        )?;
        writeln!(clock, "unix_s,frames")?;
        let r = Recorder {
            live: live_files::LiveFiles::new(&dir, clock.get_ref())?,
            dir,
            first_position: info.position.clone(),
            info,
            started_utc,
            writer: None,
            segments: Vec::new(),
            converting: Vec::new(),
            keep_flac: true,
            #[cfg(test)]
            hold_flac: None,
            sound: true,
            seg_frames: 0,
            frames: 0,
            clock,
            last_clock: None,
            logged: None,
            last_block: None,
            paused_at: None,
            listening_paused: false,
            plan_claims: Vec::new(),
            plan_cuts: Vec::new(),
            restart_at: None,
            lost_s: None,
            glitch: Default::default(),
            resumed_on: None,
            device_id: None,
            device_twin: false,
            breaks: Vec::new(),
            notes: Vec::new(),
            saved_name: None,
            copies: Vec::new(),
            claimed: None,
            grown: None,
            copy_alone: false,
            released: Vec::new(),
            saved_hours: Default::default(),
            releasing: Vec::new(),
            saved_plan: None,
            readers: Vec::new(),
            lock,
        };
        r.write_session(None, None)?;
        Ok(r)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Name the endpoint id of the input listened to, as `session.json`'s
    /// `device_id`, so the take's input is told from another of the same
    /// name (#2406), and with `twin` (`device_twin`) that another input
    /// offered had its name, so the take opened is corrected as it was
    /// live ([`crate::clockstore::ClockStore::for_input`]). None (a file)
    /// leaves the id out; no twin leaves `device_twin` out.
    pub fn on_endpoint(&mut self, id: Option<String>, twin: bool) -> io::Result<()> {
        self.device_id = id;
        self.device_twin = twin;
        self.write_session(None, None)
    }

    /// Write none of the sound from the start: the recording keeps its
    /// clock log, session file and breaks, and its sound goes to a
    /// [`crate::keeper::Keeper`] instead, for a take kept as its analysis
    /// alone (#1514). Refused once any sound is written. Such a recording
    /// is never saved with its sound ([`Recorder::begin_save`] refuses).
    pub fn without_sound(&mut self) -> io::Result<()> {
        if self.frames > 0 {
            return Err(io::Error::other(
                "the recording already holds sound, so it can't go without",
            ));
        }
        self.sound = false;
        Ok(())
    }

    /// Whether the sound is written ([`Recorder::without_sound`]).
    pub fn keeps_sound(&self) -> bool {
        self.sound
    }

    /// Bytes a frame of the sound takes in its files, written or not.
    pub fn bytes_per_frame(&self) -> u32 {
        u32::from(STORED_BITS / 8)
    }

    /// What was known when the recording started.
    pub fn info(&self) -> &SessionInfo {
        &self.info
    }

    /// The position the recording started in. [`Recorder::info`] has the
    /// latest one.
    pub fn first_position(&self) -> &str {
        &self.first_position
    }

    /// What happened during it, oldest first.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// The take's length so far, the frames recorded ([`crate::take_length`]).
    pub fn duration_s(&self) -> f64 {
        crate::take_length::length_s(self.frames, self.info.sample_rate)
    }

    /// Mark a break before block `b`, the first after a pause whose last
    /// frame was heard at `before`, and start a new file for it.
    fn start_break(&mut self, b: &Block, before: SystemTime, device: String) -> io::Result<()> {
        if self.frames == 0 {
            return Ok(());
        }
        if self.sound && self.seg_frames >= SEGMENT_S * u64::from(self.info.sample_rate) {
            self.close_segment()?;
        }
        if self.sound && self.writer.is_none() {
            self.open_segment()?;
        }
        let fs = self.info.sample_rate as f64;
        // A block arrives with its last frame; its first came earlier.
        let first =
            b.at.checked_sub(std::time::Duration::from_secs_f64(
                b.samples.len() as f64 / fs,
            ))
            .unwrap_or(b.at);
        let gap_s = match first.duration_since(before) {
            Ok(d) => d.as_secs_f64(),
            Err(e) => -e.duration().as_secs_f64(),
        };
        self.glitch.broke(self.breaks.len(), self.frames, gap_s);
        self.breaks.push(Break {
            audio_s: self.frames as f64 / fs,
            frame: self.frames,
            segment: self.segments.last().cloned().unwrap_or_default(),
            utc: utc(first),
            gap_s,
            device,
        });
        Ok(())
    }

    /// Where listening carried on after a pause, oldest first.
    pub fn breaks(&self) -> &[Break] {
        &self.breaks
    }

    /// Close the hour being written, and keep it as FLAC on a thread of
    /// its own.
    fn close_segment(&mut self) -> io::Result<()> {
        let Some(w) = self.writer.take() else {
            return Ok(());
        };
        w.finalize().map_err(io_err)?;
        if let Some(name) = self.segments.last().filter(|_| self.keep_flac).cloned() {
            let wav = self.dir.join(&name);
            #[cfg(test)]
            let hold = self.hold_flac.take();
            let live = self.live.clone();
            let job = std::thread::spawn(move || {
                #[cfg(test)]
                if let Some(hold) = hold {
                    let _ = hold.recv();
                }
                live.convert(&wav).map_err(crate::audio::AudioError::Io)
            });
            self.converting.push((name, job));
        }
        Ok(())
    }

    /// Take in the hours kept as FLAC since last time (all of them, waiting
    /// on each, with `wait`): `segments` and the breaks name the FLAC from
    /// now on. An hour that could not be converted stays a WAV, whole.
    /// Returns whether a name changed, for `session.json` to follow.
    fn reap(&mut self, wait: bool) -> bool {
        let mut renamed = false;
        let mut i = 0;
        while i < self.converting.len() {
            if !wait && !self.converting[i].1.is_finished() {
                i += 1;
                continue;
            }
            let (wav, job) = self.converting.remove(i);
            let Ok(Ok(flac)) = job.join() else {
                continue;
            };
            let flac = flac.file_name().unwrap_or_default().to_string_lossy();
            let names = self.segments.iter_mut();
            for n in names.chain(self.breaks.iter_mut().map(|b| &mut b.segment)) {
                if *n == wav {
                    *n = flac.to_string();
                    renamed = true;
                }
            }
        }
        renamed
    }

    fn open_segment(&mut self) -> io::Result<()> {
        let name = format!("audio-{:03}.wav", self.segments.len() + 1);
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: self.info.sample_rate,
            bits_per_sample: STORED_BITS,
            sample_format: hound::SampleFormat::Int,
        };
        let file = File::create_new(self.dir.join(&name))?;
        self.live.remember(self.dir.join(&name), &file)?;
        self.writer = Some(hound::WavWriter::new(BufWriter::new(file), spec).map_err(io_err)?);
        self.segments.push(name);
        self.seg_frames = 0;
        Ok(())
    }

    /// Append a block of audio.
    pub fn write(&mut self, b: &Block) -> io::Result<()> {
        let fs = self.info.sample_rate as u64;
        // Only sound can advance the checkpoint or consume a pending loss.
        if b.samples.is_empty() {
            return Ok(());
        }
        if !self.plan_claims.is_empty() && self.last_block.is_some_and(|(last, _)| b.at <= last) {
            return Err(io::Error::other("the plan's block time did not advance"));
        }
        if let Some((before, resume)) = self.restart_at {
            // Arrival minus block length estimates the first frame's time.
            // A late delivery can lengthen this estimate. Leading loss is
            // already included in that interval and must not be added again.
            let elapsed = b.at.duration_since(resume).map_err(io::Error::other)?;
            if elapsed < std::time::Duration::from_secs_f64(b.samples.len() as f64 / fs as f64) {
                return Err(io::Error::other("the first new frame precedes Resume"));
            }
            self.paused_at = Some(before);
            self.lost_s = None;
        }
        self.listening_paused = false;
        if let Some(gap) = self.lost_s.take() {
            // As if paused where the gap began: the break lists the gap.
            let first_s = b.samples.len() as f64 / fs as f64 + gap;
            self.paused_at =
                b.at.checked_sub(std::time::Duration::from_secs_f64(first_s.max(0.0)));
        }
        if let Some(before) = self.paused_at.take() {
            let device = self
                .resumed_on
                .take()
                .unwrap_or_else(|| self.info.device.clone());
            self.start_break(b, before, device)?;
            if self.restart_at.take().is_some() {
                self.plan_cuts.push(self.frames);
            }
        }
        let sound = self.sound;
        for &s in b.samples.iter().filter(|_| sound) {
            if self.writer.is_none() || self.seg_frames >= SEGMENT_S * fs {
                self.close_segment()?;
                self.open_segment()?;
            }
            let w = self.writer.as_mut().expect("segment open");
            w.write_sample(stored_sample(s)).map_err(io_err)?;
            self.seg_frames += 1;
        }
        self.frames += b.samples.len() as u64;
        if let Some((i, gap)) = self.glitch.block(b.at, self.frames, self.info.sample_rate) {
            self.breaks[i].gap_s = gap;
        }
        let due = clock_line_due(self.duration_s(), self.last_clock, b.at);
        self.last_block = Some((b.at, self.frames));
        if due {
            self.log_last_block()?;
            // Keep the WAV header valid in case the program stops abruptly.
            if let Some(w) = self.writer.as_mut() {
                w.flush().map_err(io_err)?;
            }
            self.last_clock = Some(b.at);
            // session.json follows the sound as its header does, so a stop
            // leaves its length and hours (#2412); only a rename must land.
            let renamed = self.reap(false);
            let written = self.write_session(None, None);
            if renamed {
                written?;
            }
            self.release_due();
        }
        Ok(())
    }

    /// A clock log line for the latest block, unless the last line is
    /// already for it: every 10 s, and wherever the sound stops (a pause,
    /// a save, the end), so a take of a few seconds still has two lines
    /// to read its clock from.
    fn log_last_block(&mut self) -> io::Result<()> {
        if let Some((at, frames)) = self.last_block {
            if self.logged != Some(at) {
                let unix = at.duration_since(UNIX_EPOCH).unwrap_or_default();
                writeln!(
                    self.clock,
                    "{}.{:09},{}",
                    unix.as_secs(),
                    unix.subsec_nanos(),
                    frames
                )?;
                self.logged = Some(at);
            }
        }
        self.clock.flush()
    }

    /// Write out what is buffered, so the files on disk hold everything
    /// so far and can be read while the recording carries on.
    pub fn flush(&mut self) -> io::Result<()> {
        if let Some(w) = self.writer.as_mut() {
            w.flush().map_err(io_err)?;
        }
        self.clock.flush()
    }

    /// The audio files so far, in order (after [`Recorder::flush`] they
    /// hold everything written).
    pub fn segment_paths(&self) -> Vec<PathBuf> {
        self.read_from()
    }

    /// Note an event (a change of position, say) at the current audio time.
    pub fn note(&mut self, text: &str) -> io::Result<()> {
        self.notes.push(Note {
            audio_s: self.duration_s(),
            utc: utc(SystemTime::now()),
            text: text.to_string(),
        });
        self.write_session(None, None)
    }

    /// The watch moved to the position `code` names, noted at the current
    /// audio time ([`MOVED_TO`]). Before any sound is written the take
    /// begins there instead, as its first position, with no move noted
    /// (#3122): a guided test that turns the card to its first stop as the
    /// take starts begins the take in that stop.
    pub fn moved_to(&mut self, code: &str) -> io::Result<()> {
        if self.frames == 0 {
            self.first_position = code.to_string();
            return self.write_session(None, None);
        }
        self.note(&format!("{MOVED_TO}{code}"))
    }

    /// Update the settings saved with the recording (a new position, lift
    /// angle or calibre).
    pub fn set_info(&mut self, info: SessionInfo) -> io::Result<()> {
        self.info.position = info.position;
        self.info.lift_deg = info.lift_deg;
        self.info.bph = info.bph;
        self.info.watch = info.watch;
        self.info.calibre = info.calibre;
        self.info.escapement = info.escapement;
        self.write_session(None, None)
    }

    /// `session.json` replaced whole (#1639): a failed write leaves the
    /// last good one, never an empty file.
    fn write_session(
        &self,
        ended: Option<String>,
        result: Option<&serde_json::Value>,
    ) -> io::Result<()> {
        let text = self.session_text(ended, result, false, None)?;
        crate::library::write_atomic(&self.dir.join(take::RECORD), text.as_bytes())
            .map_err(io::Error::other)
    }

    /// `session.json`'s text; for a saved copy (`copy`), naming every
    /// closed hour as the FLAC the copy holds it as.
    fn session_text(
        &self,
        ended: Option<String>,
        result: Option<&serde_json::Value>,
        copy: bool,
        plan_checkpoint: Option<restart::Checkpoint>,
    ) -> io::Result<String> {
        let name = |n: &String| match copy
            && !self.is_open(n)
            && !self.released_at(n).is_some_and(crate::flac::is_wav)
        {
            true => as_flac(n),
            false => n.clone(),
        };
        let breaks: Vec<Break> = self
            .breaks
            .iter()
            .map(|b| Break {
                segment: name(&b.segment),
                ..b.clone()
            })
            .collect();
        let f = SessionFile {
            info: &self.info,
            device_id: self.device_id.as_deref(),
            device_twin: self.device_twin,
            first_position: &self.first_position,
            started_utc: &self.started_utc,
            ended_utc: ended,
            duration_s: self.duration_s(),
            segments: self.segments.iter().map(name).collect(),
            notes: &self.notes,
            breaks: &breaks,
            plan_checkpoint,
            plan_cuts: &self.plan_cuts,
            result,
        };
        serde_json::to_string_pretty(&f).map_err(io::Error::other)
    }

    /// Note a pause in listening. The clock log gets a line for the last
    /// block before it and another for the first block after it, so both
    /// sides of the gap are measured; audio written after [`Recorder::resume`]
    /// starts a new file and a [`Break`].
    pub fn pause(&mut self) -> io::Result<()> {
        self.pause_here()?;
        self.listening_paused = true;
        // Listening again starts a new hour, so this one is done: it is
        // kept as FLAC while paused, and a save then holds it so. A pause
        // that could not be noted leaves the hour as it is, for recovery.
        self.close_segment()
    }

    /// [`Recorder::pause`] where sound was lost and listening runs on: the
    /// hour being written stays open, so the sound after the break goes
    /// on in the same file (#2605).
    pub fn pause_here(&mut self) -> io::Result<()> {
        self.log_last_block()?;
        if let Some((at, _)) = self.last_block {
            self.paused_at = Some(at);
        }
        self.last_clock = None;
        if let Some(w) = self.writer.as_mut() {
            w.flush().map_err(io_err)?;
        }
        self.note("paused")
    }

    /// Note sound lost from a live input, `gap_s` true seconds of it, as
    /// [`crate::breaks::GapWatch`] finds it: the next block written starts
    /// a break listed with that gap, and the clock log adds no line before
    /// it. Sound lost more than once with no block between adds up, so
    /// a drop and the gap found after it are one break of both (#1051).
    pub fn sound_lost(&mut self, gap_s: f64) {
        self.lost_s = Some(self.lost_s.unwrap_or(0.0) + gap_s);
        self.last_clock = None;
    }

    /// [`Recorder::sound_lost`] at a glitch, its loss not known: unless a
    /// gap found with it says how much, the break lists the step in the
    /// blocks' arrival across it ([`GLITCH_SPAN_S`], #2605).
    pub fn sound_glitched(&mut self) {
        self.sound_lost(0.0);
        self.glitch.glitched();
    }

    /// Note the sound lost at `l`, a break the gap rule gave back
    /// ([`crate::breaks::GapWatch`]): at a glitch as
    /// [`Recorder::sound_glitched`], any other as [`Recorder::sound_lost`]
    /// of its gap. Nothing at a block.
    pub fn lost_at(&mut self, l: &crate::breaks::Live) {
        match l {
            crate::breaks::Live::Block(_) => {}
            crate::breaks::Live::Glitch => self.sound_glitched(),
            other => self.sound_lost(other.lost_s()),
        }
    }

    /// Carry on after [`Recorder::pause`], listening to `device` at the
    /// take's own sample rate (the caller refuses any other). The next block
    /// written starts a break either way; this names its input.
    pub fn resume(&mut self, device: &str) {
        self.listening_paused = false;
        if self.paused_at.is_some() {
            self.resumed_on = Some(device.to_string());
        }
    }

    /// The name for a copy: the start time, then the watch's name and the
    /// calibre when they are known by the time of the copy. No position:
    /// session.json and session.toml say where the watch was and when.
    /// When the recording started, as `2026-10-20T21:32:00Z`.
    pub fn started_utc(&self) -> &str {
        &self.started_utc
    }

    fn copy_name(&self, calibre: &str) -> std::ffi::OsString {
        let mut name = stamp_of(&self.started_utc);
        for part in [safe_name(&self.info.watch), safe_name(calibre)] {
            if !part.is_empty() {
                name = format!("{name}_{part}");
            }
        }
        name.into()
    }

    /// What a copy kept as its analysis alone holds beside its `analysis/`
    /// folder ([`crate::analysis_take::save`]): every file of the recording
    /// but its sound, with session.json as a copy has it (`result` saved as
    /// the readings at the time), then `required_files`; and the copy's
    /// folder name, the copy's name ending `_analysis`.
    pub fn analysis_copy_files(
        &mut self,
        calibre: &str,
        result: Option<&serde_json::Value>,
        required_files: &[(&str, &[u8])],
    ) -> io::Result<(std::ffi::OsString, NamedFiles)> {
        self.flush()?;
        let mut name = self.copy_name(calibre);
        name.push("_analysis");
        let session = self.session_text(Some(utc(SystemTime::now())), result, false, None)?;
        let mut files = vec![(take::RECORD.to_string(), session.into_bytes())];
        let mut names: Vec<_> = fs::read_dir(&self.dir)?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != take::RECORD && !is_sound(n))
            .collect();
        names.sort();
        for n in names {
            if required_files
                .iter()
                .any(|(r, _)| r.eq_ignore_ascii_case(&n))
            {
                continue;
            }
            let bytes = fs::read(self.dir.join(&n))?;
            files.push((n, bytes));
        }
        files.extend(
            required_files
                .iter()
                .map(|&(n, b)| (n.to_string(), b.to_vec())),
        );
        Ok((name, files))
    }

    /// Copy the recording so far into a new folder under `parent`, named
    /// after the start time, the watch and `calibre` (either left out when
    /// empty), keeping on recording here. `result` is saved with the
    /// settings as the readings at the time of the copy. Returns the copy.
    ///
    /// Saved again into the same place, only what changed is written: an
    /// audio file closed by a pause that is already there at its full
    /// length is left alone, so Save Again copies the new sound, the open
    /// file, clock.csv and session.json.
    pub fn save_copy(
        &mut self,
        parent: &Path,
        calibre: &str,
        result: Option<&serde_json::Value>,
    ) -> io::Result<PathBuf> {
        self.save_copy_with_files(parent, calibre, result, &[])
    }

    /// Save the sound and required companion files as one recoverable update.
    /// Names must be single file names, distinct from the recorder's own files.
    /// All changed files are staged before replacing the previous copy. An I/O
    /// failure during installation rolls back earlier replacements; if rollback
    /// itself fails, the error names the retained recovery directory.
    /// This is not a process-crash or power-loss atomicity guarantee.
    pub fn save_copy_with_files(
        &mut self,
        parent: &Path,
        calibre: &str,
        result: Option<&serde_json::Value>,
        required_files: &[(&str, &[u8])],
    ) -> io::Result<PathBuf> {
        self.save_copy_using(parent, calibre, result, required_files, |_, _| Ok(()))
    }

    fn save_copy_using(
        &mut self,
        parent: &Path,
        calibre: &str,
        result: Option<&serde_json::Value>,
        required_files: &[(&str, &[u8])],
        before: impl FnMut(SaveStep, &Path) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        let copy = self
            .begin_save_ending(
                parent,
                calibre,
                result,
                required_files,
                SaveMode::Final,
                |_| {},
            )?
            .write_using(before)?;
        self.note_saved(&copy);
        Ok(copy.dir)
    }

    /// The quick part of [`Recorder::save_copy_with_files`]: check where
    /// the copy goes and note the recording as it stands now, for
    /// [`PendingSave::write`] to copy on another thread while recording
    /// carries on here. The copy holds the sound up to now and no more:
    /// the open audio file up to its frames now, with its header as it is
    /// now, and clock.csv up to its last line now.
    pub fn begin_save(
        &mut self,
        parent: &Path,
        calibre: &str,
        result: Option<&serde_json::Value>,
        required_files: &[(&str, &[u8])],
    ) -> io::Result<PendingSave> {
        // The app pauses before saving a test's final results. A user
        // can also choose Save As while the plan is still listening.
        let mode = if !self.listening_paused && !self.plan_claims.is_empty() {
            SaveMode::SaveAs
        } else {
            SaveMode::Final
        };
        self.begin_save_ending(parent, calibre, result, required_files, mode, |_| {})
    }

    /// [`Recorder::begin_save`] for a take whose copy is kept up to date
    /// every few seconds while it records: the clock log takes no line of
    /// its own for the save, so it keeps the cadence it has unsaved (a
    /// save's own line would add one every few seconds), and the copy's
    /// log ends at its last line on that cadence. Into the copy saved
    /// before, the hour still being written gets only the sound since.
    pub fn begin_stream_save(
        &mut self,
        parent: &Path,
        calibre: &str,
        result: Option<&serde_json::Value>,
        required_files: &[(&str, &[u8])],
    ) -> io::Result<PendingSave> {
        self.begin_save_ending(
            parent,
            calibre,
            result,
            required_files,
            SaveMode::Stream,
            |_| {},
        )
    }

    /// Refuse a save of this recording with `required_files` beside it:
    /// one keeping no sound, or a companion name that is invalid, reserved
    /// or already taken.
    fn check_save(&self, required_files: &[(&str, &[u8])]) -> io::Result<()> {
        if !self.sound {
            return Err(io::Error::other(
                "this recording keeps no sound: it is kept as its analysis alone",
            ));
        }
        let mut names = std::collections::BTreeSet::new();
        for &(name, _) in required_files {
            let mut parts = Path::new(name).components();
            if !matches!(parts.next(), Some(std::path::Component::Normal(_)))
                || parts.next().is_some()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                || [take::RECORD, take::CLOCK_LOG].contains(&name.to_ascii_lowercase().as_str())
                || is_sound(name)
                || self.dir.join(name).exists()
                || !names.insert(name.to_ascii_lowercase())
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("invalid or reserved companion file name: {name}"),
                ));
            }
        }
        Ok(())
    }

    fn begin_save_ending(
        &mut self,
        parent: &Path,
        calibre: &str,
        result: Option<&serde_json::Value>,
        required_files: &[(&str, &[u8])],
        mode: SaveMode,
        before_snapshot: impl FnOnce(&mut Self),
    ) -> io::Result<PendingSave> {
        self.check_save(required_files)?;
        // The copy's clock log ends where its sound does.
        if mode != SaveMode::Stream {
            self.log_last_block()?;
        }
        fs::create_dir_all(parent)?;
        let (dest, fresh) = self.copy_dest(parent, calibre)?;
        self.flush()?;
        if self.reap(false) {
            self.write_session(None, None)?;
        }
        let (checkpoint, plan_claim) = self.plan_save(&dest, required_files, mode)?;
        let session = self.session_text(Some(utc(SystemTime::now())), result, true, checkpoint)?;
        let mut files = Vec::new();
        // Enumerate the hours explicitly: a missing one must not disappear
        // from read_dir and turn an incomplete take into a success.
        for n in &self.segments {
            let mut f = self.pending_segment(n)?;
            self.check_released_elsewhere(&mut f, n, &dest);
            // Only a streamed save grows the copy in place: Save and Save
            // Again stage every file, as before.
            if mode == SaveMode::Stream {
                f.grow_from = self.grown_from(&dest.join(f.name()), &f);
            }
            files.push(f);
        }
        // The other files, but any sound file the hours left (a WAV beside
        // its FLAC, a FLAC being written).
        let mut sources = std::collections::BTreeSet::from([self.dir.join(take::CLOCK_LOG)]);
        for e in fs::read_dir(&self.dir)? {
            let e = e?;
            let n = e.file_name();
            if e.file_type()?.is_file()
                && n != take::RECORD
                && n != STREAMED_TO
                && !is_sound(&n.to_string_lossy())
            {
                sources.insert(e.path());
            }
        }
        for source in sources {
            let metadata = regular_file(&source)?;
            // A file still being written only grows, but each flush writes
            // the open audio file's header again: keep its start as it is
            // now.
            let mut head = Vec::new();
            let opened = File::open(&source)?;
            (&opened)
                .take(SNAPSHOT_HEAD.min(metadata.len()))
                .read_to_end(&mut head)?;
            files.push(PendingFile {
                writer: None,
                source,
                len: metadata.len(),
                head,
                opened: Some(opened),
                held: None,
                held_from: None,
                as_flac: false,
                open_sound: false,
                grow_from: None,
                release: None,
            });
        }
        let mut written = vec![(take::RECORD.to_string(), session.into_bytes())];
        written.extend(
            required_files
                .iter()
                .map(|&(n, b)| (n.to_string(), b.to_vec())),
        );
        before_snapshot(self);
        let live = plan_claim.as_ref().map(|_| self.live.clone());
        if let Some(live) = &live {
            for f in &files {
                live.snapshot(f)?;
            }
        }
        Ok(PendingSave {
            live,
            switching: mode == SaveMode::SaveAs && !self.plan_claims.iter().any(|c| c.is_at(&dest)),
            final_save: mode == SaveMode::Final && plan_claim.is_some(),
            plan_claim,
            parent: parent.to_path_buf(),
            dest,
            fresh,
            files,
            written,
        })
    }

    /// Whether `name` is the hour still being written.
    fn is_open(&self, name: &str) -> bool {
        self.writer.is_some() && self.segments.last().is_some_and(|s| s == name)
    }

    /// The hour `name` as a save copies it. The open one is copied as it
    /// is now. A closed one never changes again, and is held open so that
    /// keeping it as FLAC meanwhile cannot take it from the save: a WAV
    /// the copy holds as FLAC, a FLAC as it is (the WAV may have become
    /// one since its name was noted).
    fn pending_segment(&self, name: &str) -> io::Result<PendingFile> {
        if self.is_open(name) {
            let source = self.dir.join(name);
            let len = regular_file(&source)?.len();
            let mut head = Vec::new();
            let opened = File::open(&source)?;
            (&opened)
                .take(SNAPSHOT_HEAD.min(len))
                .read_to_end(&mut head)?;
            return Ok(PendingFile {
                writer: self.live.writer(&source),
                source,
                len,
                head,
                opened: Some(opened),
                held: None,
                held_from: None,
                as_flac: false,
                open_sound: true,
                grow_from: None,
                release: None,
            });
        }
        // An hour the copy holds alone is read from there (#2040), only
        // while it is still this take's, as checked (#2560).
        let here = self.released_at(name).is_none();
        // Capture the writer before opening the path. The converter
        // can finish between this open and validation of the full list.
        let writer = if here {
            self.live.writer(&self.dir.join(name))
        } else {
            None
        };
        let (source, held, len) = match self.open_released(name) {
            Some(opened) => opened?,
            None => open_closed_hour(&self.dir.join(name))?,
        };
        let held_from = if here {
            None
        } else if self.plan_claims.is_empty() {
            // Even after Stop the next Save As must read the same hour.
            self.released
                .iter()
                .find(|h| h.name == name)
                .and_then(|h| h.pin.clone())
        } else {
            let claim = self
                .plan_claims
                .iter()
                .find(|c| source.parent() == Some(&c.dir))
                .ok_or_else(|| io::Error::other("the plan no longer holds this hour"))?;
            Some(claim.source(&source)?)
        };
        Ok(PendingFile {
            writer,
            // Existing hours of a resumed take stay byte for byte as
            // they were, including the WAV open at the cut.
            as_flac: here && crate::flac::is_wav(&source),
            source,
            len,
            head: Vec::new(),
            opened: None,
            held: Some(held),
            held_from,
            open_sound: false,
            grow_from: None,
            release: (self.copy_alone && here && self.to_check(name)).then(|| name.to_string()),
        })
    }

    /// Where the copy at `to` of the hour still being written, `f`, already
    /// holds what the last save left there: its length then, when the
    /// hour has only grown since and that length is past the start a save
    /// writes again.
    fn grown_from(&self, to: &Path, f: &PendingFile) -> Option<u64> {
        let (path, len) = self.grown.as_ref()?;
        (f.open_sound && path == to && *len >= f.head.len() as u64 && *len <= f.len).then_some(*len)
    }

    /// The copy saved last moved from `from` to `to` (filed under a
    /// watch): Save Again saves into it there, and a take recording into
    /// its folder grows it there.
    pub fn copy_moved(&mut self, from: &Path, to: &Path) {
        self.copy_renamed(from, to);
        if let Some((path, _)) = self.grown.as_mut() {
            if let Ok(rest) = path.strip_prefix(from) {
                *path = to.join(rest);
            }
        }
        self.released_moved(from, to);
    }

    /// Note a copy [`PendingSave::write`] wrote, so Save Again saves into
    /// it.
    pub fn note_saved(&mut self, copy: &SavedCopy) {
        if copy.final_save {
            self.plan_claims.clear();
        }
        // A queued reply can arrive after a later save or an exchange.
        // Never switch writers or release live files against that reply.
        if copy.receipt.as_ref().is_some_and(|p| !p.intact()) {
            return;
        }
        self.saved_plan.clone_from(&copy.receipt);
        if let Some(claim) = copy.switch_to.as_ref().and_then(plan_copy::NewClaim::take) {
            self.plan_claims.push(claim);
        }
        self.note_copy(&copy.dir);
        self.grown = copy.grown.clone();
        self.saved_into(copy);
        self.take_released(&copy.held_whole);
    }

    /// Close the files, saving `result` (the readings at the end) with the
    /// settings. Returns the folder.
    ///
    /// Waits for the hours being kept as FLAC, so the folder is left as it
    /// stays. An hour still being written (no pause since it began) is
    /// left a WAV.
    pub fn finish(mut self, result: Option<serde_json::Value>) -> io::Result<PathBuf> {
        if let Some(w) = self.writer.take() {
            w.finalize().map_err(io_err)?;
        }
        self.reap(true);
        self.log_last_block()?;
        self.write_session(Some(utc(SystemTime::now())), result.as_ref())?;
        if self.lock.take().is_some() {
            let _ = fs::remove_file(lock_path(&self.dir));
        }
        Ok(self.dir.clone())
    }

    /// [`Recorder::finish`], keeping the hour still being written as FLAC
    /// too, so every hour of the take is: for a recording that ends here,
    /// as `timegrapher record` does. Waits for its conversion (about 20 s
    /// for a whole hour at 48 kHz). An hour that cannot be converted stays
    /// a whole WAV.
    pub fn finish_as_flac(mut self, result: Option<serde_json::Value>) -> io::Result<PathBuf> {
        self.close_segment()?;
        self.finish(result)
    }

    /// Stop as a kill stops the program: nothing more is written (no
    /// buffer flushed, no `Drop`), and the system lets go of the lock.
    #[cfg(test)]
    pub(crate) fn killed(mut self) -> PathBuf {
        let dir = self.dir.clone();
        drop(self.lock.take());
        std::mem::forget(self);
        dir
    }
}

/// A recorder let go without [`Recorder::finish`] (a new session, a
/// fault, the app closing) waits for the hours still being kept as FLAC,
/// as `finish` does, and writes `session.json` naming them. Left to run
/// on, a conversion would delete a WAV the folder's `session.json` still
/// names, after the app had moved on from the folder.
impl Drop for Recorder {
    fn drop(&mut self) {
        if self.reap(true) {
            let _ = self.write_session(None, None);
        }
    }
}

/// Files by name, with their bytes.
pub type NamedFiles = Vec<(String, Vec<u8>)>;

/// How much of the start of a file still being written a save keeps as
/// it was when the save began: the open audio file's header lies within
/// it, and every flush writes that header again.
const SNAPSHOT_HEAD: u64 = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveMode {
    Stream,
    SaveAs,
    Final,
}

/// A copy of a recording as it stood at [`Recorder::begin_save`], to write
/// on any thread with [`PendingSave::write`] while the recording carries
/// on.
#[derive(Debug)]
pub struct PendingSave {
    live: Option<live_files::LiveFiles>,
    switching: bool,
    plan_claim: Option<plan_copy::Claim>,
    final_save: bool,
    parent: PathBuf,
    dest: PathBuf,
    /// A new copy's folder or the copy saved before (#2401, #2437).
    fresh: claim::SaveInto,
    files: Vec<PendingFile>,
    /// session.json and the companion files, written whole.
    written: NamedFiles,
}

#[derive(Debug)]
struct PendingFile {
    /// The recorder's writer at open, independent of whatever now
    /// occupies the WAV name. Held only for the queued snapshot.
    writer: Option<std::sync::Arc<File>>,
    source: PathBuf,
    /// Its length at the start of the save: no more is copied.
    len: u64,
    /// Its first bytes then, copied instead of what is there by the time
    /// of the copy. Empty for a closed audio file.
    head: Vec<u8>,
    /// The file `head` was read from, held open from the start of the save:
    /// the open hour may be kept as FLAC, its WAV gone, before the copy (#1409).
    opened: Option<File>,
    /// A closed audio file, held open from the start of the save; left
    /// alone when the copy already holds it whole.
    held: Option<File>,
    /// The plan copy holding this closed hour, when released.
    held_from: Option<plan_copy::Source>,
    /// A closed WAV, which the copy holds as FLAC.
    as_flac: bool,
    /// The hour still being written.
    open_sound: bool,
    /// Its copy's length after the last save into the same copy, when
    /// only the sound since needs adding ([`Recorder::grown_from`]).
    grow_from: Option<u64>,
    /// A closed hour kept in the recording folder, by its name there, to
    /// check in the copy once written ([`released::checked`]).
    release: Option<String>,
}

impl PendingFile {
    /// Its name in the copy.
    fn name(&self) -> std::ffi::OsString {
        let file = Path::new(self.source.file_name().expect("recording file"));
        match self.as_flac {
            true => crate::flac::flac_path(file).into_os_string(),
            false => file.as_os_str().to_os_string(),
        }
    }

    /// Whether `there`, in the copy already, holds it whole: a closed audio
    /// file at its full length, or with the same samples as the WAV it is
    /// the FLAC of. A file still being written is always copied again.
    fn already(&self, there: &Path, len: u64) -> bool {
        match (&self.held, self.as_flac) {
            (Some(held), true) => crate::flac::same_samples_file(held, there).unwrap_or(false),
            (Some(_), false) => len == self.len,
            (None, _) => false,
        }
    }

    /// The file to copy from: held open since the save began, else by name.
    fn reader(&self) -> io::Result<File> {
        match &self.opened {
            Some(f) => f.try_clone(),
            None => File::open(&self.source),
        }
    }

    /// Write it to `to`, as it was at the start of the save.
    fn copy_to(&self, to: &Path) -> io::Result<()> {
        let Some(held) = &self.held else {
            return copy_as_it_was(self, to);
        };
        if self.as_flac {
            crate::flac::encode_wav_file(held, to).map_err(io::Error::other)?;
            return Ok(());
        }
        let mut from = held;
        from.seek(io::SeekFrom::Start(0))?;
        let copied = io::copy(&mut from.take(self.len), &mut File::create(to)?)?;
        if copied != self.len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("{} got shorter during the save", self.source.display()),
            ));
        }
        Ok(())
    }
}

/// `name` with `.flac` in place of its extension.
fn as_flac(name: &str) -> String {
    crate::flac::flac_path(Path::new(name))
        .to_string_lossy()
        .into_owned()
}

/// The metadata of `p`, which must be a regular file and no link.
fn regular_file(p: &Path) -> io::Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(p)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", p.display()),
        ));
    }
    Ok(metadata)
}

/// A copy [`PendingSave::write`] wrote.
#[derive(Debug, Clone)]
pub struct SavedCopy {
    receipt: Option<plan_copy::Receipt>,
    switch_to: Option<plan_copy::NewClaim>,
    final_save: bool,
    /// The copy's folder, as the caller spelled its parent.
    pub dir: PathBuf,
    /// The hour still being written as copied, and its length there.
    grown: Option<(PathBuf, u64)>,
    /// The closed hours checked in it, on the disk (#2040).
    held_whole: Vec<HeldWhole>,
    /// Each closed hour it holds, at its length there (#2052).
    written: Vec<HeldWhole>,
}

impl PendingSave {
    /// Where the copy goes.
    pub fn dest(&self) -> &Path {
        &self.dest
    }

    /// Write the copy: stage every changed file, then put them in place
    /// together, keeping the copy saved before until they all are (see
    /// [`Recorder::save_copy_with_files`]). Pass the result to
    /// [`Recorder::note_saved`].
    pub fn write(self) -> io::Result<SavedCopy> {
        self.write_using(|_, _| Ok(()))
    }

    fn check_sources(&self) -> io::Result<()> {
        for f in &self.files {
            if let Some(source) = &f.held_from {
                let held = f
                    .held
                    .as_ref()
                    .ok_or_else(|| io::Error::other("missing plan recording segment"))?;
                source.check(&f.source, held)?;
            } else if let Some(live) = &self.live {
                live.snapshot(f)?;
            }
        }
        Ok(())
    }

    fn write_using(
        self,
        mut before: impl FnMut(SaveStep, &Path) -> io::Result<()>,
    ) -> io::Result<SavedCopy> {
        self.check_sources()?;
        let mut update = SaveUpdate::new(&self.parent, &self.dest)?;
        let mut plan = self
            .plan_claim
            .as_ref()
            .map(|c| c.prepare(&mut update, &self.files))
            .transpose()?;
        update.fresh = self.fresh.checked(&self.dest)?;
        let mut grown = None;
        for f in &self.files {
            let file = f.name();
            let to = self.dest.join(&file);
            if f.open_sound {
                grown = Some((to.clone(), f.len));
            }
            if self.plan_claim.is_none()
                && f.grow_from
                    .is_some_and(|from| grow_in_place(f, from, &to).unwrap_or(false))
            {
                continue;
            }
            let there = match fs::symlink_metadata(&to) {
                Ok(m) if !m.is_file() => {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!("{} is not a regular file", to.display()),
                    ))
                }
                Ok(m) => f.already(&to, m.len()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => false,
                Err(e) => return Err(e),
            };
            if there && !update.plan.new_sound(&file) {
                continue;
            }
            before(SaveStep::Stage, &to)?;
            let staged = update.staged.join(&file);
            update.plan.stage(&staged, || {
                let reused = plan
                    .as_mut()
                    .map(|s| s.stage_hour(f, &staged))
                    .transpose()?;
                if reused != Some(true) {
                    f.copy_to(&staged)?;
                }
                Ok(())
            })?;
        }
        for (file, bytes) in &self.written {
            before(SaveStep::Stage, &self.dest.join(file))?;
            let path = update.staged.join(file);
            update.plan.stage(&path, || {
                // A note written on the take since it was saved stays (#2222).
                if file == take::MANIFEST {
                    return fs::write(&path, crate::take_note::carried(&self.dest, bytes));
                }
                fs::write(&path, bytes)
            })?;
        }
        self.check_sources()?;
        let mut held_whole = update.install(&self, &mut before)?;
        let mut written = released::written(&self.files, &self.dest);
        let receipt = plan.as_ref().map(|_| update.plan.receipt(&self.dest));
        if let Some(mut state) = plan {
            state.saved(update, &self.files);
            state.pin_hours(&mut held_whole)?;
            state.pin_hours(&mut written)?;
        }
        Ok(SavedCopy {
            receipt,
            switch_to: self
                .plan_claim
                .clone()
                .filter(|_| self.switching)
                .map(plan_copy::NewClaim::new),
            final_save: self.final_save,
            dir: self.dest,
            grown,
            held_whole,
            written,
        })
    }
}

/// Add to `to`, the copy of the hour still being written as the last save
/// left it (`from` bytes long), the sound since: the bytes from there up
/// to the hour's length at the start of the save, then its first bytes as
/// they were then, which hold its header with the new length. False, with
/// `to` untouched, where the copy is no longer as that save left it: the
/// whole hour is then copied as on a first save.
///
/// Written in place, not staged: the sound already in the copy stays put
/// and a few seconds' more is added, where staging would copy the whole
/// hour again every few seconds. Stopped part way, the copy's header still
/// gives the length before; the copy is a take's own `audio-NNN.wav`, so
/// it reads on through the sound copied so far, in whole frames
/// ([`crate::audio::wav_reader`], #2054).
fn grow_in_place(f: &PendingFile, from: u64, to: &Path) -> io::Result<bool> {
    grow_open(f, from, open_in_place(to)?)
}

fn grow_open(f: &PendingFile, from: u64, mut out: File) -> io::Result<bool> {
    if out.metadata()?.len() != from {
        return Ok(false);
    }
    let mut source = f.reader()?;
    source.seek(io::SeekFrom::Start(from))?;
    out.seek(io::SeekFrom::Start(from))?;
    let rest = f.len - from;
    let copied = io::copy(&mut source.take(rest), &mut out)?;
    if copied != rest {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("{} got shorter during the save", f.source.display()),
        ));
    }
    // The new sound is on disk before the header that counts it: a power
    // cut between the two leaves the header giving the length before.
    out.sync_data()?;
    out.seek(io::SeekFrom::Start(0))?;
    out.write_all(&f.head)?;
    out.sync_data()?;
    Ok(true)
}

/// Copy `f` as it was at the start of the save: its first bytes as they
/// were then, and the rest up to its length then.
fn copy_as_it_was(f: &PendingFile, to: &Path) -> io::Result<()> {
    let mut out = File::create(to)?;
    out.write_all(&f.head)?;
    let mut from = f.reader()?;
    from.seek(io::SeekFrom::Start(f.head.len() as u64))?;
    let rest = f.len - f.head.len() as u64;
    let copied = io::copy(&mut from.take(rest), &mut out)?;
    if copied != rest {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("{} got shorter during the save", f.source.display()),
        ));
    }
    Ok(())
}

/// Narrow fault-injection points for the save transaction's filesystem work.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SaveStep {
    Stage,
    Link,
    Copy,
    Install,
    Restore,
    /// The copy's folder synced before any hour counts as held whole there.
    Sync,
}

#[derive(Debug)]
struct SaveUpdate {
    plan: plan_copy::Destination,
    root: PathBuf,
    staged: PathBuf,
    backup: PathBuf,
    dest: PathBuf,
    retain: bool,
    /// See [`PendingSave`]'s `fresh`.
    fresh: claim::SaveInto,
}

impl SaveUpdate {
    fn new(parent: &Path, dest: &Path) -> io::Result<Self> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = loop {
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = parent.join(format!(".timegrapher-save-{}-{id}", std::process::id()));
            match fs::create_dir(&root) {
                Ok(()) => break root,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        };
        Self::in_folder(root, dest)
    }

    fn in_folder(root: PathBuf, dest: &Path) -> io::Result<Self> {
        let update = Self {
            plan: Default::default(),
            staged: root.join("staged"),
            backup: root.join("backup"),
            root,
            dest: dest.to_path_buf(),
            retain: false,
            fresh: claim::SaveInto::New,
        };
        fs::create_dir(&update.staged)?;
        fs::create_dir(&update.backup)?;
        Ok(update)
    }

    fn restore(
        &self,
        file: &std::ffi::OsStr,
        to: &Path,
        had_old: bool,
        before: &mut impl FnMut(SaveStep, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        before(SaveStep::Restore, to)?;
        self.plan.check_folder(&self.dest)?;
        if self.plan.replacing(file) {
            self.plan.check_old(file, &self.backup.join(file))?;
            if !matches!(fs::symlink_metadata(to),Err(e) if e.kind()==io::ErrorKind::NotFound)
                && !self.plan.owns(file, to)?
            {
                return Err(io::Error::other(
                    "another recording now occupies the saved name",
                ));
            }
        } else if self.plan.active() && !self.plan.owns(file, to)? {
            return Ok(());
        }
        match settled(|| fs::remove_file(to), held_open) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        if had_old {
            settled(|| fs::rename(self.backup.join(file), to), held_open)?;
        }
        Ok(())
    }

    /// Only names previously installed or recovered by this claim may
    /// move into backup, including the record and clock log.
    fn back_up(
        &self,
        file: &std::ffi::OsStr,
        changed: &mut Vec<(std::ffi::OsString, bool)>,
    ) -> io::Result<()> {
        let to = self.dest.join(file);
        let backup = self.backup.join(file);
        self.plan.check_folder(&self.dest)?;
        self.plan.check_old(file, &to)?;
        if !matches!(fs::symlink_metadata(&backup),Err(e) if e.kind()==io::ErrorKind::NotFound) {
            return Err(io::Error::other("the backup name is occupied"));
        }
        settled(|| fs::rename(&to, &backup), held_open)?;
        changed.push((file.to_owned(), true));
        self.plan.check_old(file, &backup)
    }

    fn install_plan_file(
        &mut self,
        file: std::ffi::OsString,
        before: &mut impl FnMut(SaveStep, &Path) -> io::Result<()>,
        changed: &mut Vec<(std::ffi::OsString, bool)>,
    ) -> io::Result<()> {
        let to = self.dest.join(&file);
        let sound = is_sound(&file.to_string_lossy());
        if sound {
            before(SaveStep::Install, &to)?;
        }
        let replacing = self.plan.replacing(&file);
        if replacing {
            self.back_up(&file, changed)?;
        }
        if !sound {
            before(SaveStep::Install, &to)?;
        }
        self.plan.check_folder(&self.dest)?;
        let result = self
            .plan
            .install_file(&file, &self.staged.join(&file), &to, before);
        if !replacing && self.plan.created(&file) {
            changed.push((file, false));
        }
        result
    }

    /// Retire an owned WAV reversibly, only after checking its FLAC
    /// and the rest of the copy. Keep the backup until commit.
    fn retire(
        &mut self,
        files: &[PendingFile],
        changed: &mut Vec<(std::ffi::OsString, bool)>,
    ) -> io::Result<()> {
        for f in files {
            let file = PathBuf::from(f.name());
            if f.held.is_none() || crate::flac::is_wav(&file) {
                continue;
            }
            let wav = file.with_extension("wav").into_os_string();
            if self.plan.active() {
                if self.plan.replacing(&wav) {
                    self.back_up(&wav, changed)?;
                    self.plan.retire(wav);
                }
            } else {
                let path = self.dest.join(wav);
                if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                    let _ = fs::remove_file(path);
                }
            }
        }
        Ok(())
    }

    fn prepare_install(&mut self) -> io::Result<(Vec<std::ffi::OsString>, bool)> {
        let mut files: Vec<_> = fs::read_dir(&self.staged)?
            .map(|e| e.map(|e| e.file_name()))
            .collect::<io::Result<_>>()?;
        files.sort();
        self.plan.check_stage(&files)?;
        if self.plan.active() {
            files.sort_by_key(|n| n == take::RECORD);
        }
        // Reject directory/symlink collisions before touching the previous copy.
        for file in &files {
            match fs::symlink_metadata(self.dest.join(file)) {
                Ok(m) if !m.is_file() => {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!("{} is not a regular file", self.dest.join(file).display()),
                    ))
                }
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        self.plan.check_folder(&self.dest)?;
        self.plan.check_sound(&self.dest)?;
        self.fresh.check(&self.dest)?;
        let created = match fs::create_dir(&self.dest) {
            Ok(()) => true,
            // A new copy's folder is its own, never a take made meanwhile.
            Err(e)
                if e.kind() == io::ErrorKind::AlreadyExists
                    && self.fresh != claim::SaveInto::New
                    && self.dest.is_dir() =>
            {
                false
            }
            Err(e) => return Err(e),
        };
        if created {
            self.plan.created_folder(&self.dest)?;
        }
        Ok((files, created))
    }

    fn install(
        &mut self,
        pending: &PendingSave,
        before: &mut impl FnMut(SaveStep, &Path) -> io::Result<()>,
    ) -> io::Result<Vec<HeldWhole>> {
        let (files, created) = self.prepare_install()?;
        let mut changed = Vec::new();
        let mut whole = Vec::new();
        let result = (|| {
            for file in files {
                let to = self.dest.join(&file);
                if self.plan.active() {
                    self.install_plan_file(file, before, &mut changed)?;
                    continue;
                }
                let backup = self.backup.join(&file);
                let had_old = match settled(|| fs::rename(&to, &backup), held_open) {
                    Ok(()) => true,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => false,
                    Err(e) => return Err(e),
                };
                changed.push((file.clone(), had_old));
                before(SaveStep::Install, &to)?;
                self.plan.check_folder(&self.dest)?;
                settled(|| fs::rename(self.staged.join(&file), &to), held_open)?;
            }
            if self.plan.active() {
                pending.check_sources()?;
                self.plan.verify(&self.dest, &self.backup)?;
            }
            self.retire(&pending.files, &mut changed)?;
            whole = released::checked(&pending.files, &self.dest, before);
            if self.plan.active() {
                pending.check_sources()?;
                self.plan.verify(&self.dest, &self.backup)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            let mut rollback_error = None;
            for (file, had_old) in changed.into_iter().rev() {
                let to = self.dest.join(&file);
                let restored = self.restore(&file, &to, had_old, before);
                if let Err(e) = restored {
                    rollback_error = Some(e);
                }
            }
            if created && self.plan.check_folder(&self.dest).is_ok() {
                let _ = fs::remove_dir(&self.dest);
            }
            if let Some(rollback) = rollback_error {
                self.retain = true;
                return Err(io::Error::other(format!(
                    "{error}; rollback failed: {rollback}; recovery files retained in {}",
                    self.root.display()
                )));
            }
            return Err(error);
        }
        Ok(whole)
    }
}

impl Drop for SaveUpdate {
    fn drop(&mut self) {
        if self.retain {
            return;
        }
        if self.plan.active() {
            self.plan.cleanup(self);
        } else {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

/// A new folder `name` under `parent`, or `name_2`, `name_3` and on when
/// that is taken (a take started in the same second as another, with the
/// same watch and position): never one that already exists, whose files a
/// new recording would overwrite.
fn new_dir(parent: &Path, name: &str) -> io::Result<PathBuf> {
    crate::library::make_free_dir(parent, name, "_")
}

/// `2026-10-08T21-04-05` for a folder name, from a [`utc`] time.
fn stamp_of(utc: &str) -> String {
    utc[..19]
        .chars()
        .map(|c| if c == ':' { '-' } else { c })
        .collect()
}

fn safe_name(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// `2026-10-08T21:04:05.123Z` for a system time.
pub fn utc(t: SystemTime) -> String {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60,
        d.subsec_millis()
    )
}

#[cfg(test)]
#[path = "recorder/recorder_tests.rs"]
mod tests;
