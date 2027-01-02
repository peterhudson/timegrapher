//! Audio input without a screen: the sound input devices and what they
//! offer, capture from one of them, a file replayed at its own speed, and
//! the level of a block of samples. The desktop app is one user of this;
//! the CLI or an agent setting up a microphone can make the same calls.
//!
//! Device access needs the `capture` feature, which links the platform's
//! audio library (ALSA on Linux, CoreAudio, WASAPI); file replay and level
//! checks work without it.

use crate::audio;
use crate::hearing::{Ear, Tap};
use crate::waited::Arrivals;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Validate an acquisition length without looking up or opening a device.
pub fn checked_duration(seconds: f64) -> Result<Duration, String> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err("must be a finite positive number of seconds".into());
    }
    let duration = Duration::try_from_secs_f64(seconds)
        .map_err(|_| "is outside the clock's representable duration range".to_string())?;
    if duration.is_zero() {
        return Err("is too short to represent as a duration".into());
    }
    Ok(duration)
}

/// How long past the sound asked for the buffered microphone check waits
/// for its delivery.
const DELIVERY_GRACE: Duration = Duration::from_secs(2);

/// The buffered microphone check allows [`DELIVERY_GRACE`]. Check both the
/// grace-period addition and the platform's monotonic clock.
pub fn checked_recording_deadline(seconds: f64) -> Result<Instant, String> {
    recording_deadline_from(Instant::now(), checked_duration(seconds)?)
}

fn recording_deadline_from(now: Instant, duration: Duration) -> Result<Instant, String> {
    let duration = duration
        .checked_add(DELIVERY_GRACE)
        .ok_or("with its delivery grace period exceeds the clock's duration range")?;
    now.checked_add(duration)
        .ok_or_else(|| "with its delivery grace period exceeds the clock's deadline range".into())
}

/// Convert a length at the selected device/file rate, without saturating
/// a float-to-integer cast or silently accepting a zero-sample recording.
pub fn checked_sample_count(seconds: f64, sample_rate: u32) -> Result<usize, String> {
    checked_duration(seconds)?;
    if sample_rate == 0 {
        return Err("the input sample rate must be positive".into());
    }
    let samples = (seconds * f64::from(sample_rate)).round();
    if !samples.is_finite() || samples >= (usize::MAX as u128 + 1) as f64 {
        return Err(format!(
            "exceeds the sample-count range at {sample_rate} Hz"
        ));
    }
    if samples < 1.0 {
        return Err(format!("is shorter than one sample at {sample_rate} Hz"));
    }
    Ok(samples as usize)
}

#[cfg(any(feature = "capture", test))]
fn checked_buffer_capacity(samples: usize) -> Result<(), String> {
    if samples > isize::MAX as usize / std::mem::size_of::<f32>() {
        return Err("exceeds the buffered recording's byte-capacity range".into());
    }
    Ok(())
}

/// A block of mono samples in [-1, 1] and the system time it arrived.
#[derive(Debug, Clone)]
pub struct Block {
    pub samples: Vec<f32>,
    pub at: SystemTime,
}

#[derive(Debug)]
pub enum Event {
    Audio(Block),
    /// A live input dropped this many frames of sound just before the next
    /// block, because the queue ([`QUEUE_BLOCKS`]) was full: nothing took
    /// its blocks for a while. The stretch is gone, so whatever reads on
    /// treats it as a break and never splices the sound either side.
    Lost(u64),
    /// A live input glitched: its sound card or system reported a buffer
    /// underrun or overrun (cpal's `Xrun`), so a moment of sound may be
    /// missing here, of a length not known, and the input carries on. Not
    /// sent where its blocks' arrival shows no sound is missing ([`LiveQueue`]).
    /// Whatever reads on treats it as a break, as [`Event::Lost`] (#1046).
    Glitch,
    /// A replayed file has reached its end.
    End,
    Error(String),
}

/// How many blocks a capture's queue holds before an input has to drop
/// sound (a live input, see [`Event::Lost`]) or wait (a replayed file). At
/// the 10 ms blocks inputs commonly send that is two minutes of sound
/// ([`QUEUE_SOUND_S`]), or about 23 MB at 48 kHz, so memory stays bounded
/// however long nothing takes the blocks (#483).
pub const QUEUE_BLOCKS: usize = 12_000;

/// The seconds of sound a capture's queue holds: [`QUEUE_BLOCKS`] blocks
/// of 10 ms, or fewer blocks of a live input asked for longer reads
/// ([`queue_blocks`]).
pub const QUEUE_SOUND_S: f64 = 120.0;

/// The seconds of sound a live input on Linux is asked to bring with each
/// read (#2605), and one on Windows to keep in hand (#4737).
///
/// On Linux the sound library keeps two reads in hand, so a
/// computer busy elsewhere for longer than a read can lose one. The
/// input's own read is often 512 frames (10.7 ms at 48 kHz): about 21 ms
/// in hand, which a busy computer overran and lost 10.7 ms of sound each
/// time. This is 200 ms in hand: a read is never more than one read
/// behind, so the computer may be busy elsewhere for a whole read, 100 ms,
/// and lose none.
///
/// Windows keeps this much in hand and still brings a block every 10 ms.
/// Its own choice is 22 ms, which three stations started together on Auto
/// overran.
pub const LIVE_READ_S: f64 = 0.1;

/// The frames per read asked of a live input at `rate` frames a second:
/// [`LIVE_READ_S`] of sound, within the `(min, max)` frames a read the
/// input takes, when it says.
pub fn live_read_frames(rate: u32, range: Option<(u32, u32)>) -> u32 {
    let want = (LIVE_READ_S * f64::from(rate)).round().max(1.0) as u32;
    match range {
        Some((min, max)) if min <= max => want.clamp(min.max(1), max.max(1)),
        _ => want,
    }
}

/// How many blocks of `frames` at `rate` a live input's queue holds:
/// [`QUEUE_SOUND_S`] of sound, so longer reads keep the same bound on
/// sound and memory as [`QUEUE_BLOCKS`] blocks of 10 ms.
pub fn queue_blocks(frames: u32, rate: u32) -> usize {
    let blocks = QUEUE_SOUND_S * f64::from(rate.max(1)) / f64::from(frames.max(1));
    (blocks.ceil() as usize).clamp(1, QUEUE_BLOCKS)
}

/// Why a reading that can't hold a gap stops at [`Event::Lost`].
pub const LOST_TEXT: &str = "the input dropped sound because nothing took it in time";

/// Why a reading that can't hold a gap stops at [`Event::Glitch`].
pub const GLITCH_TEXT: &str =
    "the computer fell behind reading this input for a moment, and some sound may be lost";

/// How many seconds of sound a live input may send ahead of the wall
/// clock before it is refused: room for a sound card's first buffer, and
/// for a burst after the computer was slow to call for the sound (#2379).
pub const FAST_INPUT_AHEAD_S: f64 = 2.0;

/// The share of the time listened that a live input may run ahead, beyond
/// [`FAST_INPUT_AHEAD_S`]: 1,000 parts per million, ten times a cheap sound
/// card's clock error, so a sound card's clock is never mistaken for a
/// fast input over a take of days (#2379).
pub const FAST_INPUT_AHEAD_SHARE: f64 = 0.001;

/// Why a live input is refused when it sends sound faster than real time,
/// as a null input does that makes up silence as fast as it is asked
/// (#2379).
pub const FAST_TEXT: &str = "this input sends sound faster than real time, so a watch can't be \
     timed from it. Choose another input";

/// How long opening an input or an output waits for the computer's sound
/// system to start the stream (#2688). A sound server that never starts
/// it (seen: PipeWire with no session manager, waiting for ever in
/// `snd_pcm_prepare`) would otherwise hold whatever asked, and the app's
/// window with it. Starting a stream takes well under a second as a rule;
/// past this the stream is taken as not started, and is let go if it
/// starts later.
pub const START_WAIT_S: f64 = 5.0;

/// How long, s, a silent input opened again is given to send sound before
/// it is opened once more ([`Stream::open_again`]).
pub const OPEN_AGAIN_EVERY_S: f64 = 10.0;

/// Why an input or output is refused when the sound system doesn't start
/// it within [`START_WAIT_S`] (#2688): the same for both, as it is the
/// sound system that didn't answer.
/// Names the wait, which a test holds to [`START_WAIT_S`].
pub const START_TEXT: &str = "the sound system didn't start the sound within 5 s. Choose another \
     input or output, or restart the desktop's sound server";

/// Why the inputs aren't listed when the sound system doesn't answer
/// within [`START_WAIT_S`] (#2958): asking it could wait for ever.
pub const ANSWER_TEXT: &str = "the sound system didn't answer within 5 s. Restart the desktop's \
     sound server, or the computer";

/// The sending side of a live input's queue. A block that doesn't fit is
/// dropped and counted, and the count goes as [`Event::Lost`] ahead of the
/// next block that fits, so the loss is known where it fell. An input that
/// sends sound faster than real time ([`FAST_INPUT_AHEAD_S`]) is refused:
/// [`Event::Error`] with [`FAST_TEXT`] goes once, and nothing after it.
///
/// A glitch the input reports ([`LiveQueue::glitches`]) goes as
/// [`Event::Glitch`] ahead of the next block, unless that block brings
/// sound that had waited ([`Arrivals::push`]): Windows reports that as a
/// glitch too, though the sound runs straight on (#4754).
pub struct LiveQueue {
    tx: SyncSender<Event>,
    lost: u64,
    /// The input's frames per second.
    rate: u32,
    /// When the first block arrived, and the frames sent since then,
    /// counted with that first block.
    first: Option<Instant>,
    frames: u64,
    /// Refused as too fast; and whether the refusal has gone.
    fast: bool,
    told: bool,
    /// Set where the input reports a glitch; taken at the next block.
    glitched: Arc<AtomicBool>,
    arrivals: Arrivals,
}

impl LiveQueue {
    pub fn new(tx: SyncSender<Event>, rate: u32) -> Self {
        LiveQueue {
            tx,
            lost: 0,
            rate,
            first: None,
            frames: 0,
            fast: false,
            told: false,
            glitched: Arc::default(),
            arrivals: Arrivals::new(rate),
        }
    }

    /// Where the input's error callback says it glitched.
    pub fn glitches(&self) -> Arc<AtomicBool> {
        self.glitched.clone()
    }

    /// Queue `b`, or drop it and count its frames when the queue is full.
    /// Never waits, as an audio callback mustn't.
    pub fn send(&mut self, b: Block) {
        self.send_at(b, Instant::now());
    }

    /// [`LiveQueue::send`], for a block arriving at `now`.
    fn send_at(&mut self, b: Block, now: Instant) {
        let frames = b.samples.len() as u64;
        let (ahead_s, listened) = self.pace(frames, now);
        self.fast |= ahead_s > FAST_INPUT_AHEAD_S + listened * FAST_INPUT_AHEAD_SHARE;
        if self.fast {
            if !self.told {
                self.told = self.tx.try_send(Event::Error(FAST_TEXT.into())).is_ok();
            }
            return;
        }
        let waited = self.arrivals.push(frames, ahead_s);
        let glitch = self.glitched.swap(false, Ordering::Relaxed) && !waited;
        if self.lost > 0 {
            match self.tx.try_send(Event::Lost(self.lost)) {
                Ok(()) => self.lost = 0,
                Err(TrySendError::Full(_)) => {
                    self.lost += frames;
                    return;
                }
                Err(TrySendError::Disconnected(_)) => return,
            }
        }
        // With no room for the glitch, the block goes as lost: a break too.
        if glitch && self.tx.try_send(Event::Glitch).is_err() {
            self.lost += frames;
            return;
        }
        if let Err(TrySendError::Full(_)) = self.tx.try_send(Event::Audio(b)) {
            self.lost += frames;
        }
    }

    /// Count `frames` more, arriving at `now`: how far ahead of the wall
    /// clock all the sound sent since the first block is, and the time since
    /// that block, both in seconds.
    fn pace(&mut self, frames: u64, now: Instant) -> (f64, f64) {
        let first = *self.first.get_or_insert(now);
        self.frames += frames;
        let listened = now.saturating_duration_since(first).as_secs_f64();
        let sent = self.frames as f64 / f64::from(self.rate.max(1));
        (sent - listened, listened)
    }
}

/// A running source of audio. Dropping it stops the source.
pub struct Capture {
    pub rx: Receiver<Event>,
    pub sample_rate: u32,
    /// Bits per sample the source delivers (16 for the usual USB
    /// timegrapher microphones), for the format of a saved recording.
    pub bits: u16,
    /// Device name or file name.
    pub label: String,
    /// A device's endpoint id ([`InputDevice::id`]), which tells two
    /// inputs of one name apart (#2406); None for a file.
    pub device_id: Option<String>,
    pub is_file: bool,
    stop: Arc<AtomicBool>,
    /// A replayed file's speed, times its own, as f32 bits.
    speed: Arc<AtomicU32>,
    /// The live input's sound held for an output while it is heard
    /// ([`Capture::ear`], #2236); a file's is never filled.
    tap: Arc<Tap>,
    /// A device's stream, and how to open it again; None for a file.
    pub stream: Option<Stream>,
}

/// What holds a live input's stream open: dropping it closes the stream.
pub type OpenStream = Box<dyn std::any::Any + Send>;

type Opener = Box<dyn FnMut() -> Result<OpenStream, String> + Send>;

/// A live input's stream, which can be closed and opened again while its
/// [`Capture`] goes on taking what it sends (#4530).
#[derive(Clone)]
pub struct Stream(Arc<Mutex<InHand>>);

struct InHand {
    /// None between closing and opening again, and once let go.
    now: Option<OpenStream>,
    /// Opens it, sending where it sent before; None once let go.
    open: Option<Opener>,
}

impl Stream {
    /// The stream `open` makes, opened now and each time it is
    /// [`Stream::open_again`].
    pub fn start(
        mut open: impl FnMut() -> Result<OpenStream, String> + Send + 'static,
    ) -> Result<Stream, String> {
        let now = Some(open()?);
        let open: Option<Opener> = Some(Box::new(open));
        Ok(Stream(Arc::new(Mutex::new(InHand { now, open }))))
    }

    /// Close the stream and open the same input again, its sound going on
    /// in the same queue after an [`Event::Glitch`]: how much was lost
    /// between shows in the times of the blocks, as after a sleep
    /// ([`crate::breaks::GapWatch`]). Waits for the
    /// sound system, so never on the window's frame. Once the capture is
    /// let go it opens nothing.
    pub fn open_again(&self) -> Result<(), String> {
        let mut held = self.lock();
        held.now = None;
        if let Some(open) = held.open.as_mut() {
            let now = open()?;
            held.now = Some(now);
        }
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, InHand> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Capture {
    /// Play a replayed file faster or slower than its own speed (1.0),
    /// from the next block on. No effect on a device.
    pub fn set_speed(&self, speed: f32) {
        self.speed
            .store(speed.clamp(0.1, 100.0).to_bits(), Ordering::Relaxed);
    }

    /// Start hearing this input at `volume` (0 to 1): its sound is held
    /// for an output from now until the [`Ear`] is let go (#2236).
    /// [`hear`] plays it on an output. A file is refused with
    /// [`crate::hearing::NOT_LIVE_TEXT`]: only a microphone is heard.
    pub fn ear(&self, volume: f32) -> Result<Ear, String> {
        if self.is_file {
            return Err(crate::hearing::NOT_LIVE_TEXT.into());
        }
        Ok(Ear::open(self.tap.clone(), volume))
    }

    /// Hear the microphone through the USB whine filter, or as it came
    /// (#3015, [`crate::hearing::Tap::set_usb_whine`]). Only what is heard:
    /// the readings take the take's own setting.
    pub fn set_usb_whine(&self, on: bool) {
        self.tap.set_usb_whine(on);
    }

    /// The r the reading's USB whine filter found, for what is heard to
    /// follow ([`crate::hearing::Tap::set_usb_whine_ratio`]); none yet
    /// changes nothing.
    pub fn set_usb_whine_ratio(&self, r: Option<f64>) {
        if let Some(r) = r {
            self.tap.set_usb_whine_ratio(r);
        }
    }

    /// What is heard of this input is filtered by
    /// ([`crate::hearing::Tap::usb_whine`]).
    pub fn usb_whine(&self) -> (bool, Option<f64>) {
        self.tap.usb_whine()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(s) = &self.stream {
            // After an opening under way, whose stream goes too.
            let mut held = s.lock();
            (held.now, held.open) = (None, None);
        }
    }
}

/// Peak and RMS of some audio, and how much of it is clipped.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Level {
    pub samples: usize,
    pub peak_dbfs: f64,
    pub rms_dbfs: f64,
    /// Fraction of samples at or within 0.1% of full scale.
    pub clipped_fraction: f64,
}

impl Level {
    pub fn of(x: &[f32]) -> Level {
        if x.is_empty() {
            return Level {
                peak_dbfs: f64::NEG_INFINITY,
                rms_dbfs: f64::NEG_INFINITY,
                ..Default::default()
            };
        }
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs())) as f64;
        let ms = x.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / x.len() as f64;
        let clipped = x.iter().filter(|v| v.abs() >= 0.999).count();
        Level {
            samples: x.len(),
            peak_dbfs: 20.0 * peak.max(1e-12).log10(),
            rms_dbfs: 10.0 * ms.max(1e-24).log10(),
            clipped_fraction: clipped as f64 / x.len() as f64,
        }
    }
}

/// Replay a WAV or FLAC file at its own speed, as if the watch were on the
/// microphone; [`Capture::set_speed`] plays it faster or slower.
pub fn replay_file(path: &Path) -> Result<Capture, String> {
    let label = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    replay_files(&[path.to_path_buf()], label)
}

/// Replay several files one after the other as one recording, as a take
/// saved in parts was heard: they must share a sample rate.
pub fn replay_files(paths: &[PathBuf], label: String) -> Result<Capture, String> {
    let parts = paths.to_vec();
    // A file waits for room rather than dropping sound.
    from_files(
        paths,
        label,
        |_| QUEUE_BLOCKS,
        move |fs, tx, stop, speed| {
            replay(&parts, fs, tx, stop, speed);
        },
    )
}

/// The recording that `send`, on a thread of its own, reads from `paths`
/// into a queue of `queue` blocks: it is given their sample rate, the
/// queue, and the capture's stop and speed.
fn from_files(
    paths: &[PathBuf],
    label: String,
    queue: impl Fn(u32) -> usize,
    send: impl FnOnce(u32, &SyncSender<Event>, &AtomicBool, &AtomicU32) + Send + 'static,
) -> Result<Capture, String> {
    let first = paths.first().ok_or("No recordings to replay")?;
    // Each error names its file when there are several.
    let named = |p: &Path, e: String| match paths.len() {
        1 => e,
        _ => format!("{}: {e}", p.display()),
    };
    let info = audio::info(first).map_err(|e| named(first, e.to_string()))?;
    let fs = info.sample_rate;
    for p in &paths[1..] {
        let i = audio::info(p).map_err(|e| named(p, e.to_string()))?;
        if i.sample_rate != fs {
            return Err(format!(
                "{} is at {} Hz but {} is at {fs} Hz",
                p.display(),
                i.sample_rate,
                first.display()
            ));
        }
    }
    let (tx, rx) = sync_channel(queue(fs));
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let speed = Arc::new(AtomicU32::new(1.0f32.to_bits()));
    let speed2 = speed.clone();
    std::thread::spawn(move || send(fs, &tx, &stop2, &speed2));
    Ok(Capture {
        rx,
        sample_rate: fs,
        bits: (info.bytes_per_frame.max(2) * 8).min(24) as u16,
        label,
        device_id: None,
        is_file: true,
        stop,
        speed,
        tap: Tap::new(fs),
        stream: None,
    })
}

/// Send the sound of `paths` to `tx` at its own speed times `speed`, then
/// [`Event::End`]; or an [`Event::Error`] naming the file that could not
/// be read. Reading stops within the block in hand once `stop` is set or
/// nothing takes the blocks any more (the [`Capture`] dropped), so a
/// stopped replay does not read on to the end of its file (#2414).
/// Returns how many blocks were read.
fn replay(
    paths: &[PathBuf],
    fs: u32,
    tx: &SyncSender<Event>,
    stop: &AtomicBool,
    speed: &AtomicU32,
) -> usize {
    let several = paths.len() > 1;
    let start = Instant::now();
    // When the sound sent so far is due, at the speed each block went
    // out at.
    let mut due = Duration::ZERO;
    let mut read = 0;
    for p in paths {
        let r = audio::stream_while(p, (fs / 50).max(1) as usize, |b| {
            read += 1;
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            let x = f32::from_bits(speed.load(Ordering::Relaxed)) as f64;
            due += Duration::from_secs_f64(b.len() as f64 / fs as f64 / x);
            let block = Block {
                samples: b.to_vec(),
                at: SystemTime::now(),
            };
            if tx.send(Event::Audio(block)).is_err() {
                return false;
            }
            if let Some(wait) = due.checked_sub(start.elapsed()) {
                std::thread::sleep(wait);
            }
            !stop.load(Ordering::Relaxed)
        });
        if let Err(e) = r {
            let _ = tx.send(Event::Error(if several {
                format!("{}: {e}", p.display())
            } else {
                e.to_string()
            }));
            return read;
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
    }
    let _ = tx.send(Event::End);
    read
}

/// For the app's long take test alone.
#[cfg(feature = "sim")]
#[path = "capture_as_mic.rs"]
mod as_mic;
#[cfg(feature = "sim")]
pub use as_mic::{take_as_microphone, AsMic};

#[cfg(any(feature = "capture", test))]
#[path = "capture_unbroken.rs"]
mod unbroken;

#[path = "capture_port.rs"]
mod port;
pub(crate) use port::usb_port_path;
pub use port::{card_id, kept_by_port, kept_id, kept_mic_sure, only_card, usb_port};

/// A range of formats a device offers.
#[derive(Debug, Clone, Serialize)]
pub struct InputConfig {
    pub min_channels: u16,
    pub max_channels: u16,
    pub min_sample_rate: u32,
    pub max_sample_rate: u32,
    pub sample_format: String,
}

/// A sound input device and the formats it offers.
#[derive(Debug, Clone, Serialize)]
pub struct InputDevice {
    /// Stable identifier; it, or part of the name, selects the device.
    /// It is cpal's device id, `<host>:<device>`; on Linux the device part
    /// is the ALSA PCM name, as in `alsa:hw:CARD=Device,DEV=0`, so the
    /// sound card (for its mixer) can be read from it.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    pub is_default: bool,
    /// The device's own default configuration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_config: Option<InputConfig>,
    pub supported: Vec<InputConfig>,
}

/// A sound output the system offers (#2236).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputDevice {
    /// The output's id, which [`find_output`] takes.
    pub id: String,
    /// Its name as the system gives it, such as "External Headphones".
    pub name: String,
    pub is_default: bool,
}

/// What a short recording was made with.
#[derive(Debug, Clone, Serialize)]
pub struct Recorded {
    pub device: InputDevice,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
    pub started_utc: String,
}

/// The sample rate asked of a device when it offers it. USB timegrapher
/// microphones commonly do 44.1 or 48 kHz; the recordings so far are 48 kHz.
pub const PREFERRED_RATE: u32 = 48000;

#[cfg_attr(not(feature = "capture"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Match {
    Id,
    Name,
    Partial,
}

/// How a device query matches an input, case-insensitively: its whole id
/// (with or without the `host:` prefix), its whole name, part of the id or
/// name, or not at all.
#[cfg_attr(not(feature = "capture"), allow(dead_code))]
fn matches(id: &str, name: &str, query: &str) -> Option<Match> {
    let (id, name, q) = (id.to_lowercase(), name.to_lowercase(), query.to_lowercase());
    let bare = id.split_once(':').map_or(id.as_str(), |(_, rest)| rest);
    if id == q || bare == q {
        Some(Match::Id)
    } else if name == q {
        Some(Match::Name)
    } else if id.contains(&q) || name.contains(&q) {
        Some(Match::Partial)
    } else {
        None
    }
}

/// Which of `devices` a `query` that is no input's whole id names: the
/// input of that whole name, else the only one the query is part of.
/// Refused where it could be several, two microphones of one name among
/// them (#4175). ALSA's several ids for one card count once: as
/// [`choices`] offers it, or by its card where it offers none of them.
#[cfg_attr(not(feature = "capture"), allow(dead_code))]
fn named(devices: &[InputDevice], query: &str) -> Result<usize, String> {
    let hits = |how: Match| -> Vec<usize> {
        let hit = |d: &InputDevice| matches(&d.id, &d.name, query) == Some(how);
        (0..devices.len()).filter(|&i| hit(&devices[i])).collect()
    };
    let ids = |hits: &[usize]| -> Vec<&str> {
        let mut ids: Vec<&str> = hits.iter().map(|&i| devices[i].id.as_str()).collect();
        ids.dedup();
        ids
    };
    let whole = hits(Match::Name);
    let (first, several) = if whole.is_empty() {
        let part = hits(Match::Partial);
        (part.first().copied(), ids(&part))
    } else {
        let offered = choices(devices);
        let mut several = ids(&whole);
        if several.iter().any(|id| offered.iter().any(|c| c.id == *id)) {
            several.retain(|id| offered.iter().any(|c| c.id == *id));
        } else {
            let mut cards = std::collections::HashSet::new();
            several.retain(|id| cards.insert(card_of(id).unwrap_or(id)));
        }
        (Some(whole[0]), several)
    };
    let first = first.ok_or_else(|| no_input_error(Some(query)))?;
    if several.len() > 1 {
        return Err(format!(
            "'{query}' matches several inputs: {}; give the whole id",
            several.join(", ")
        ));
    }
    Ok(first)
}

/// One entry of a device menu for a person to choose from.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct InputChoice {
    /// The device id to open (as in [`InputDevice::id`]).
    pub id: String,
    pub label: String,
    /// One or two sentences on when to use it.
    pub detail: String,
    pub is_default: bool,
}

/// Under a microphone menu that offers the system default as an entry of
/// its own beside the microphones it stands for: which one it is, the app
/// can't tell (#3462). None where the default is one of the microphones,
/// marked so: only ALSA's list has a system default of its own.
pub fn default_note(offered: &[InputChoice]) -> Option<&'static str> {
    (offered.len() > 1 && offered.iter().any(|c| c.id == "alsa:default"))
        .then_some("System default may be one of these microphones.")
}

/// Whether input `id` is the desktop sound server's on Linux, not a
/// microphone of its own: it stands for whichever one the desktop's sound
/// settings choose, so it may be one another station has (#4370).
pub fn is_sound_server(id: &str) -> bool {
    matches!(id, "alsa:default" | "alsa:pipewire" | "alsa:pulse")
}

/// The inputs worth offering a person, from a device list (see `list`).
///
/// On Linux, ALSA lists every card several times over (front, dsnoop,
/// sysdefault, surround, null and so on) and names the sound server's
/// default input "Default ALSA Output". This keeps the system default
/// (normally the desktop sound server, which shares the microphone with
/// other programs) and each card's direct `hw:` device, labelled as such.
/// Other systems' lists are kept as they are, the default first, those of
/// one name told apart by their ids ([`told_apart`]).
pub fn choices(devices: &[InputDevice]) -> Vec<InputChoice> {
    offered(devices, "input")
}

/// The outputs worth offering a person (see `outputs`), by the one rule
/// the inputs are offered by ([`choices`]): on Linux the system default
/// and each card's direct device, not ALSA's plugins (null, rate
/// converters, JACK, OSS and so on), which play nothing a watchmaker can
/// hear. Other systems' lists are kept as they are, the default first.
pub fn output_choices(outputs: &[OutputDevice]) -> Vec<InputChoice> {
    let devices: Vec<InputDevice> = outputs
        .iter()
        .map(|o| InputDevice {
            id: o.id.clone(),
            name: o.name.clone(),
            manufacturer: None,
            is_default: o.is_default,
            default_config: None,
            supported: Vec::new(),
        })
        .collect();
    offered(&devices, "output")
}

/// The devices of one kind worth offering, `noun` naming the kind
/// ("input" or "output") where the words say which.
fn offered(devices: &[InputDevice], noun: &str) -> Vec<InputChoice> {
    let alsa: Vec<&InputDevice> = devices
        .iter()
        .filter(|d| d.id.starts_with("alsa:"))
        .collect();
    if alsa.is_empty() {
        let mut out: Vec<InputChoice> = devices
            .iter()
            .map(|d| InputChoice {
                id: d.id.clone(),
                label: match (told_apart(devices, d), d.is_default) {
                    (Some(which), true) => format!("{} ({which}, default)", d.name),
                    (Some(which), false) => format!("{} ({which})", d.name),
                    (None, true) => format!("{} (default)", d.name),
                    (None, false) => d.name.clone(),
                },
                detail: d.manufacturer.clone().unwrap_or_default(),
                is_default: d.is_default,
            })
            .collect();
        out.sort_by_key(|c| !c.is_default);
        return out;
    }
    let server = |name: &str| {
        let n = name.to_lowercase();
        if n.contains("pipewire") {
            Some("PipeWire")
        } else if n.contains("pulse") {
            Some("PulseAudio")
        } else {
            None
        }
    };
    let shared = format!(
        "Whichever {noun} the desktop's sound settings choose, shared with other \
         programs. Use this while the desktop sound server is running."
    );
    let mut out = Vec::new();
    let mut have_default = false;
    for d in &alsa {
        if &d.id[5..] == "default" {
            have_default = true;
            out.push(InputChoice {
                id: d.id.clone(),
                label: match server(&d.name) {
                    Some(s) => format!("System default (via {s})"),
                    None => "System default".into(),
                },
                detail: shared.clone(),
                is_default: true,
            });
        }
    }
    for d in &alsa {
        let bare = &d.id[5..];
        if (bare == "pipewire" || bare == "pulse") && !have_default {
            out.push(InputChoice {
                id: d.id.clone(),
                label: format!(
                    "{} sound server",
                    if bare == "pipewire" {
                        "PipeWire"
                    } else {
                        "PulseAudio"
                    }
                ),
                detail: shared.clone(),
                is_default: false,
            });
        }
    }
    let direct = direct_devices(&alsa);
    for d in &direct {
        // The device named where its card has several of one name.
        let twins = direct
            .iter()
            .filter(|o| o.name == d.name && card_of(&o.id) == card_of(&d.id))
            .count();
        let dev = d.id.rsplit("DEV=").next().filter(|_| twins > 1);
        // Two cards of one name (two of the same USB adapter) with the
        // same device: told apart by the card.
        let same = direct
            .iter()
            .filter(|o| {
                o.name == d.name && hw_parts(&o.id).map(|p| p.1) == hw_parts(&d.id).map(|p| p.1)
            })
            .count();
        let card = card_of(&d.id).filter(|_| same > 1);
        out.push(InputChoice {
            id: d.id.clone(),
            label: match (card, dev) {
                (Some(c), Some(n)) => format!("{} #{n} ({c}, direct)", d.name),
                (Some(c), None) => format!("{} ({c}, direct)", d.name),
                (None, Some(n)) => format!("{} #{n} (direct)", d.name),
                (None, None) => format!("{} (direct)", d.name),
            },
            detail: "Straight to the sound card, bypassing the desktop sound server. \
                     It can't open while the sound server holds the card; then choose \
                     the system default."
                .into(),
            is_default: false,
        });
    }
    out
}

/// What tells `d` from the others of its name in `devices`, off ALSA
/// (#4176): the parts of its id, between colons, that aren't the same in
/// all of them, as a Mac's id for a USB microphone holds the port it is in
/// or its serial number; the whole id where theirs are not alike in form.
/// None where no other has its name, or all have one id.
fn told_apart(devices: &[InputDevice], d: &InputDevice) -> Option<String> {
    let parts = |d: &'_ InputDevice| -> Vec<String> {
        let id = d.id.split_once(':').map_or(d.id.as_str(), |(_, rest)| rest);
        id.split(':').map(str::to_string).collect()
    };
    let own = parts(d);
    let named: Vec<Vec<String>> = (devices.iter())
        .filter(|o| o.name == d.name)
        .map(parts)
        .collect();
    if named.iter().all(|p| *p == own) {
        return None;
    }
    let alike = named.iter().all(|p| p.len() == own.len());
    let differs = |i: usize| !alike || named.iter().any(|p| p[i] != own[i]);
    let kept: Vec<String> = (own.iter().enumerate())
        .filter(|(i, _)| differs(*i))
        .map(|(_, p)| p.clone())
        .collect();
    Some(kept.join(":"))
}

/// Whether an input offered ([`choices`]) other than the one with
/// endpoint `id` is named `name`: then a clock kept by that name alone
/// can't be told to be that input's (#2406). ALSA lists one card under
/// several ids of one name; those not offered are not twins.
pub fn has_twin(devices: &[InputDevice], id: Option<&str>, name: &str) -> bool {
    choices(devices)
        .iter()
        .filter_map(|c| devices.iter().find(|d| d.id == c.id))
        .any(|d| d.name == name && id != Some(d.id.as_str()))
}

/// The (card, device) of a `hw:CARD=..,DEV=..` id.
fn hw_parts(id: &str) -> Option<(String, String)> {
    let rest = id.strip_prefix("alsa:hw:")?;
    let mut card = None;
    let mut dev = None;
    for kv in rest.split(',') {
        match kv.split_once('=') {
            Some(("CARD", v)) => card = Some(v.to_string()),
            Some(("DEV", v)) => dev = Some(v.to_string()),
            _ => {}
        }
    }
    Some((card?, dev?))
}

/// The card an ALSA id names, by its name or its number, whatever plugin
/// opens it: `Device` in `hw:CARD=Device,DEV=0`, `plughw:CARD=Device,DEV=0`
/// and `sysdefault:CARD=Device`.
pub(crate) fn card_of(id: &str) -> Option<&str> {
    let (_plugin, args) = id.strip_prefix("alsa:")?.split_once(':')?;
    args.split(',').find_map(|kv| kv.strip_prefix("CARD="))
}

/// Each card's direct `hw:` inputs, one per device. ALSA can list the same
/// device twice, once by the card's name (`hw:CARD=PCH,DEV=0`) and once by
/// its number (`hw:CARD=0,DEV=0`). This keeps the named one, which stays
/// the same when cards are numbered differently after a restart. Only a
/// named entry and a numbered one, of the same device name and `DEV=`,
/// are taken for the same device, each paired once: two named cards (or
/// two numbered) are two cards, such as two of the same USB adapter
/// (`CARD=Device` and `CARD=Device_1`), and both are kept.
fn direct_devices<'a>(alsa: &[&'a InputDevice]) -> Vec<&'a InputDevice> {
    let numbered =
        |id: &str| hw_parts(id).is_some_and(|(card, _)| card.chars().all(|c| c.is_ascii_digit()));
    // Each kept entry, and whether a twin of the other kind has joined it.
    let mut out: Vec<(&InputDevice, bool)> = Vec::new();
    for d in alsa
        .iter()
        .copied()
        .filter(|d| d.id[5..].starts_with("hw:"))
    {
        let dev = hw_parts(&d.id).map(|p| p.1);
        let twin = out.iter().position(|(o, paired)| {
            !paired
                && o.name == d.name
                && dev.is_some()
                && hw_parts(&o.id).map(|p| p.1) == dev
                && numbered(&o.id) != numbered(&d.id)
        });
        match twin {
            // The named one is kept, whichever came first.
            Some(i) if numbered(&out[i].0.id) => out[i] = (d, true),
            Some(i) => out[i].1 = true,
            None => out.push((d, false)),
        }
    }
    out.into_iter().map(|(d, _)| d).collect()
}

/// How [`find`]'s error starts when there is no default input to open.
const NO_DEFAULT_INPUT: &str = "no default sound input";

/// How [`find`]'s error starts when no input matches the name asked for.
const NO_MATCHING_INPUT: &str = "no sound input matches";

/// cpal's `DeviceNotAvailable` error, as its `Display` words it: the
/// input asked for is not there (on a computer with no sound card, #2103).
const CPAL_DEVICE_NOT_AVAILABLE: &str = "audio device is not available";

/// cpal's error for an input unplugged while open, which
/// [`explain_error`] also reads as a missing input.
const CPAL_DEVICE_UNPLUGGED: &str = "no longer available";

/// How a running input's error starts when the system no longer has it,
/// each system's own words after it in brackets: a microphone unplugged, or
/// one Windows takes away as Remote Desktop connects (#4788). They send the
/// same error, so nothing tells them apart. Such an input may come back
/// ([`Stream::open_again`]); any other error is the end of it.
pub const GONE_TEXT: &str = "This microphone was unplugged, or the computer took it away.";

/// Whether an input's error `e` says it is gone ([`GONE_TEXT`]).
pub fn is_gone(e: &str) -> bool {
    e.starts_with(GONE_TEXT)
}

/// The words that mark an error as there being no sound input to open:
/// [`find`]'s two errors, built from the same constants, and cpal's for
/// an input that is not there or was unplugged. A busy input is not
/// among them: it is there, only held by another program.
const NO_INPUT_PHRASES: [&str; 4] = [
    CPAL_DEVICE_NOT_AVAILABLE,
    NO_DEFAULT_INPUT,
    NO_MATCHING_INPUT,
    CPAL_DEVICE_UNPLUGGED,
];

/// [`find`]'s error when there is no default input.
fn no_default_input_error() -> String {
    format!("{NO_DEFAULT_INPUT}; name one (see the list of devices)")
}

/// [`find`]'s error when no input matches `query`.
fn no_matching_input_error(query: &str) -> String {
    format!("{NO_MATCHING_INPUT} '{query}'")
}

/// The error for `query` (the default input when `None`) where there is
/// no such input, as on a computer with none: [`find`] returns it, and
/// the app's tests answer with it rather than open an input through the
/// computer's sound system (#2683).
pub fn no_input_error(query: Option<&str>) -> String {
    query.map_or_else(no_default_input_error, no_matching_input_error)
}

/// Whether an error from opening or finding an input, `error`, says there
/// was no sound input to open, so that a surface can point at the list of
/// inputs (#2103). The phrases are core's own and cpal's, kept here beside
/// the messages they match so that rewording one cannot silently stop it.
pub fn no_input(error: &str) -> bool {
    let lower = error.to_lowercase();
    NO_INPUT_PHRASES.iter().any(|p| lower.contains(p))
}

/// A plainer account of an error from opening or reading an input.
pub fn explain_error(e: &str) -> String {
    if e == FAST_TEXT || e == START_TEXT {
        // Said after "Input stopped." or "Can't open the input.", so as a
        // sentence of its own.
        return sentence(e);
    }
    match error_class(e) {
        Some(ErrorClass::NotConnected) => {
            format!("{NOT_CONNECTED_CAUSE} Plug it in, or choose another. ({e})")
        }
        Some(ErrorClass::Missing) => format!(
            "{MISSING_CAUSE} If the desktop sound server is running it is probably holding \
             it: choose the system default instead, or close what is using it. Otherwise \
             check the microphone is plugged in. ({e})"
        ),
        Some(ErrorClass::Behind) => format!("{BEHIND_CAUSE} Sound was lost. ({e})"),
        Some(ErrorClass::Refused) => format!(
            "{REFUSED_CAUSE} Choose the system default, then pick the jack in the desktop's \
             sound settings. ({e})"
        ),
        _ => e.to_string(),
    }
}

/// The cause [`explain_error`] gives first, alone: one short sentence
/// for a surface with room for one line (#3240), read from `text`, the
/// error or any words built round it (as "Can't open the input. …").
/// `None` for an error with no cause of its own.
pub fn error_cause(text: &str) -> Option<String> {
    Some(match error_class(text)? {
        ErrorClass::Fast => format!("{}.", sentence(FAST_TEXT.split(',').next()?)),
        ErrorClass::Start => format!("{}.", sentence(START_TEXT.split(". ").next()?)),
        ErrorClass::Gone => GONE_TEXT.into(),
        ErrorClass::NotConnected => NOT_CONNECTED_CAUSE.into(),
        ErrorClass::Missing => MISSING_CAUSE.into(),
        ErrorClass::Behind => BEHIND_CAUSE.into(),
        ErrorClass::Refused => REFUSED_CAUSE.into(),
    })
}

const NOT_CONNECTED_CAUSE: &str = "This microphone isn't connected.";
const MISSING_CAUSE: &str = "This input is busy or missing.";
const BEHIND_CAUSE: &str = "The computer fell behind reading this input.";
const REFUSED_CAUSE: &str = "The sound card refused this input.";

/// The kinds of input error [`explain_error`] words.
enum ErrorClass {
    Fast,
    Start,
    /// It went while it was heard ([`GONE_TEXT`]).
    Gone,
    /// No input listed is the one asked for ([`find`]).
    NotConnected,
    Missing,
    Behind,
    Refused,
}

/// Which kind of error `text` is, in [`explain_error`]'s order.
fn error_class(text: &str) -> Option<ErrorClass> {
    let l = text.to_lowercase();
    let first = |t: &str, end: &str| t.split(end).next().unwrap_or(t).to_lowercase();
    if l.contains(&first(FAST_TEXT, ",")) {
        Some(ErrorClass::Fast)
    } else if l.contains(&first(START_TEXT, ". ")) {
        Some(ErrorClass::Start)
    } else if text.contains(GONE_TEXT) {
        // Before the system's words it quotes.
        Some(ErrorClass::Gone)
    } else if l.contains(NO_MATCHING_INPUT) {
        // Before the rest: the id it quotes may hold their words, as
        // "alsa" (#3456).
        Some(ErrorClass::NotConnected)
    } else if l.contains("no longer available")
        || l.contains("unplugged")
        || l.contains("busy")
        || l.contains("not available")
    {
        Some(ErrorClass::Missing)
    } else if l.contains("underrun") || l.contains("overrun") {
        Some(ErrorClass::Behind)
    } else if l.contains("alsa") || l.contains("htstamp") {
        Some(ErrorClass::Refused)
    } else {
        None
    }
}

/// `t` with its first letter a capital.
fn sentence(t: &str) -> String {
    let mut c = t.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

#[cfg(feature = "capture")]
pub use device::{
    find, find_output, hear, host, list, list_formats, open, open_for_duration, open_input,
    outputs, play, record, Hearing, Playback,
};

#[cfg(feature = "capture")]
mod device {
    use super::*;
    use crate::audio::Audio;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample};
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::sync::OnceLock;

    /// What `dev` is called. On Linux nothing is opened for it.
    fn named(dev: &cpal::Device, default_id: Option<&str>) -> InputDevice {
        let id = dev.id().map(|i| i.to_string()).unwrap_or_default();
        let desc = dev.description().ok();
        InputDevice {
            is_default: default_id == Some(id.as_str()),
            name: desc
                .as_ref()
                .map(|d| d.name().to_string())
                .unwrap_or_else(|| id.clone()),
            manufacturer: desc.and_then(|d| d.manufacturer().map(str::to_string)),
            id,
            default_config: None,
            supported: Vec::new(),
        }
    }

    /// [`named`], and the formats `dev` offers: on Linux it is opened for
    /// a moment to ask.
    fn describe(dev: &cpal::Device, default_id: Option<&str>) -> InputDevice {
        let supported = dev
            .supported_input_configs()
            .map(|it| {
                merge(it.map(|c| InputConfig {
                    min_channels: c.channels(),
                    max_channels: c.channels(),
                    min_sample_rate: c.min_sample_rate(),
                    max_sample_rate: c.max_sample_rate(),
                    sample_format: c.sample_format().to_string(),
                }))
            })
            .unwrap_or_default();
        let default_config = dev.default_input_config().ok().map(|c| InputConfig {
            min_channels: c.channels(),
            max_channels: c.channels(),
            min_sample_rate: c.sample_rate(),
            max_sample_rate: c.sample_rate(),
            sample_format: c.sample_format().to_string(),
        });
        InputDevice {
            default_config,
            supported,
            ..named(dev, default_id)
        }
    }

    /// Fold configurations that differ only by channel count into ranges:
    /// virtual devices list every count from 1 to 32 for every format.
    fn merge(configs: impl Iterator<Item = InputConfig>) -> Vec<InputConfig> {
        let mut out: Vec<InputConfig> = Vec::new();
        for c in configs {
            match out.iter_mut().find(|o| {
                o.sample_format == c.sample_format
                    && o.min_sample_rate == c.min_sample_rate
                    && o.max_sample_rate == c.max_sample_rate
            }) {
                Some(o) => {
                    o.min_channels = o.min_channels.min(c.min_channels);
                    o.max_channels = o.max_channels.max(c.max_channels);
                }
                None => out.push(c),
            }
        }
        out
    }

    fn default_id(host: &cpal::Host) -> Option<String> {
        host.default_input_device()
            .and_then(|d| d.id().ok())
            .map(|i| i.to_string())
    }

    /// The audio host in use (ALSA, CoreAudio, WASAPI, ...).
    pub fn host() -> String {
        format!("{:?}", cpal::default_host().id())
    }

    /// What `ask` finds out from the sound system, asked on a new thread;
    /// with no answer within `wait`, [`ANSWER_TEXT`], and the thread is
    /// left to end on its own (#2958).
    fn answered_within<T: Send + 'static>(
        ask: impl FnOnce() -> Result<T, String> + Send + 'static,
        wait: Duration,
    ) -> Result<T, String> {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("audio inputs".into())
            .spawn(move || {
                let _ = tx.send(ask());
            })
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(wait).unwrap_or_else(|e| match e {
            RecvTimeoutError::Timeout => Err(ANSWER_TEXT.to_string()),
            RecvTimeoutError::Disconnected => {
                Err("the thread asking the sound system stopped".to_string())
            }
        })
    }

    /// Every input the default audio host offers, the default first, by
    /// name alone, its formats left empty: on Linux asking those opens each
    /// input for a moment, one another station records from too (#4530).
    /// Waits for the sound system no longer than [`START_WAIT_S`].
    pub fn list() -> Result<Vec<InputDevice>, String> {
        let wait = Duration::from_secs_f64(START_WAIT_S);
        answered_within(|| list_now(named), wait)
    }

    /// [`list`], with the formats each input offers.
    pub fn list_formats() -> Result<Vec<InputDevice>, String> {
        let wait = Duration::from_secs_f64(START_WAIT_S);
        answered_within(|| list_now(describe), wait)
    }

    fn list_now(
        info: fn(&cpal::Device, Option<&str>) -> InputDevice,
    ) -> Result<Vec<InputDevice>, String> {
        let host = cpal::default_host();
        let def = default_id(&host);
        let devs = host.input_devices().map_err(|e| e.to_string())?;
        let mut out: Vec<InputDevice> = devs.map(|d| info(&d, def.as_deref())).collect();
        out.sort_by_key(|d| !d.is_default);
        Ok(out)
    }

    /// The input whose id or name is, or else contains, `query`
    /// (case-insensitive), refused where that is several inputs, or the default input when `query` is `None`.
    /// The id may be given with or without its host prefix, so
    /// `hw:CARD=Device,DEV=0` picks `alsa:hw:CARD=Device,DEV=0` over
    /// `alsa:plughw:CARD=Device,DEV=0`; or as kept ([`super::kept_id`]),
    /// so `alsa:usb:1-2,DEV=0` picks the card in that USB port (#3220).
    /// Waits as [`list`] does, and opens no other input.
    pub fn find(query: Option<&str>) -> Result<(cpal::Device, InputDevice), String> {
        let query = query.map(str::to_string);
        let wait = Duration::from_secs_f64(START_WAIT_S);
        answered_within(move || find_now(query.as_deref()), wait)
    }

    fn find_now(query: Option<&str>) -> Result<(cpal::Device, InputDevice), String> {
        let host = cpal::default_host();
        let def = default_id(&host);
        let Some(q) = query else {
            let d = host
                .default_input_device()
                .ok_or_else(|| super::no_input_error(None))?;
            let info = describe(&d, def.as_deref());
            return Ok((d, info));
        };
        let mut found = Vec::new();
        for d in host.input_devices().map_err(|e| e.to_string())? {
            let info = named(&d, def.as_deref());
            if super::matches(&info.id, &info.name, q) == Some(super::Match::Id)
                || (q.starts_with("alsa:usb:") && super::kept_id(&info.id) == q)
            {
                let info = describe(&d, def.as_deref());
                return Ok((d, info));
            }
            found.push((d, info));
        }
        let listed: Vec<InputDevice> = found.iter().map(|f| f.1.clone()).collect();
        let (d, _) = found.swap_remove(super::named(&listed, q)?);
        let info = describe(&d, def.as_deref());
        Ok((d, info))
    }

    /// The configuration used for a device: `rate` (48 kHz by default) if
    /// it offers it, in as few channels as possible, 16-bit if it has it;
    /// otherwise its own default.
    fn pick(dev: &cpal::Device, rate: u32) -> Result<cpal::SupportedStreamConfig, String> {
        let ranges: Vec<_> = dev
            .supported_input_configs()
            .map_err(|e| e.to_string())?
            .collect();
        let best = ranges
            .iter()
            .filter(|r| r.min_sample_rate() <= rate && r.max_sample_rate() >= rate)
            .min_by_key(|r| (r.channels(), format_rank(r.sample_format())))
            .map(|r| r.with_sample_rate(rate));
        match best {
            Some(c) => Ok(c),
            None => dev.default_input_config().map_err(|e| e.to_string()),
        }
    }

    /// The frames per read a live input is asked for ([`live_read_frames`])
    /// on Linux (#2605), and the frames Windows is asked to keep in hand
    /// (#4737). There the range is left out: cpal gives the 10 ms between
    /// blocks as the only size, but Windows takes a longer one. On a Mac
    /// the input's own reads are kept.
    fn long_read(supported: &cpal::SupportedStreamConfig) -> Option<u32> {
        let range = match supported.buffer_size() {
            cpal::SupportedBufferSize::Range { min, max } if !cfg!(windows) => Some((*min, *max)),
            _ => None,
        };
        cfg!(any(target_os = "linux", windows))
            .then(|| live_read_frames(supported.config().sample_rate, range))
    }

    /// How many blocks the queue holds for an input asked for `read`
    /// frames. Windows still brings blocks of 10 ms (#4737).
    fn queue_for(read: Option<u32>, rate: u32) -> usize {
        match read {
            Some(frames) if !cfg!(windows) => queue_blocks(frames, rate),
            _ => QUEUE_BLOCKS,
        }
    }

    /// Prefer 16-bit integer, the native format of most timegrapher microphones.
    fn format_rank(f: SampleFormat) -> u8 {
        match f {
            SampleFormat::I16 => 0,
            SampleFormat::I32 => 1,
            SampleFormat::F32 => 2,
            _ => 3,
        }
    }

    /// Start capturing from the input kept as `kept`
    /// ([`super::kept_input`]), or the default input when `None`. An id is
    /// never read as part of another's, as [`find`] reads a name typed:
    /// that would open another station's microphone for one unplugged
    /// (#4099).
    pub fn open_input(kept: Option<&str>, rate: Option<u32>) -> Result<Capture, String> {
        let (dev, info) = match kept {
            None => find(None)?,
            Some(kept) => {
                let dev = kept_device(kept)?;
                let def = default_id(&cpal::default_host());
                let info = describe(&dev, def.as_deref());
                (dev, info)
            }
        };
        open(&dev, &info, rate).map(|(c, _)| c)
    }

    /// Refuse the sound server's input (Linux) unless it still stands for
    /// the one it `stood_for` at first: with several microphones another may
    /// be another watch's. Refused too where the server doesn't say which.
    fn still_same(stood_for: &OnceLock<Option<String>>) -> Result<(), String> {
        let first = stood_for.get_or_init(crate::mixer::default_source);
        if first.is_none() {
            return Err("the sound server doesn't say which input the system default is".into());
        }
        (crate::mixer::default_source() == *first)
            .then_some(())
            .ok_or_else(|| "the system default is another input now".to_string())
    }

    /// The input kept as `kept`, no other opened to find it.
    fn kept_device(kept: &str) -> Result<cpal::Device, String> {
        (cpal::default_host()
            .input_devices()
            .map_err(|e| e.to_string())?)
        .find(|d| (d.id()).is_ok_and(|i| super::port::is_kept(&i.to_string(), kept)))
        .ok_or_else(|| super::no_input_error(Some(kept)))
    }

    /// Start capturing from `dev`, mixed down to mono, as blocks on a channel.
    pub fn open(
        dev: &cpal::Device,
        info: &InputDevice,
        rate: Option<u32>,
    ) -> Result<(Capture, Recorded), String> {
        let supported = pick(dev, rate.unwrap_or(PREFERRED_RATE))?;
        open_config(dev, info, supported)
    }

    /// Query the actual format and check its requested sample count before
    /// opening the input stream. Device-independent validation runs first.
    pub fn open_for_duration(
        dev: &cpal::Device,
        info: &InputDevice,
        rate: Option<u32>,
        seconds: f64,
    ) -> Result<(Capture, Recorded, usize), String> {
        checked_duration(seconds)?;
        let supported = pick(dev, rate.unwrap_or(PREFERRED_RATE))?;
        let want = checked_sample_count(seconds, supported.config().sample_rate)?;
        let (capture, recorded) = open_config(dev, info, supported)?;
        Ok((capture, recorded, want))
    }

    fn open_config(
        dev: &cpal::Device,
        info: &InputDevice,
        supported: cpal::SupportedStreamConfig,
    ) -> Result<(Capture, Recorded), String> {
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.config();
        let read = long_read(&supported);
        let (tx, rx) = sync_channel(queue_for(read, config.sample_rate));
        let tap = Tap::new(config.sample_rate);
        let ear_tap = tap.clone();
        // Opened again, it is looked for afresh by its own id, as Windows
        // wants after taking it away (#4788), and so stays the same one
        // though the system default has moved; a USB microphone on Linux is
        // the one in that port, whatever it is called by then (#4116).
        let kept = super::kept_id(&info.id);
        let dev = dev.clone();
        let stood_for = Arc::new(OnceLock::new());
        let server = super::is_sound_server(&info.id);
        if server {
            let stood_for = stood_for.clone();
            // On a thread of its own, so no take waits for the answer.
            let _ = std::thread::Builder::new()
                .name("default input".into())
                .spawn(move || {
                    stood_for.get_or_init(crate::mixer::default_source);
                });
        }
        let mut again = false;
        let stream = Stream::start(move || {
            let (tx, tap) = (tx.clone(), ear_tap.clone());
            let (dev, kept) = (dev.clone(), kept.clone());
            let stood_for = stood_for.clone();
            let again = std::mem::replace(&mut again, true);
            let held = Held::start(move || {
                let dev = match (again, server) {
                    (false, _) => dev,
                    (true, true) => still_same(&stood_for).map(|()| dev)?,
                    (true, false) => kept_device(&kept)?,
                };
                start_input(&dev, config, format, read, tx, tap, again)
            })?;
            Ok(Box::new(held) as OpenStream)
        })?;
        let rec = Recorded {
            device: info.clone(),
            sample_rate: config.sample_rate,
            channels: config.channels,
            sample_format: format.to_string(),
            started_utc: crate::recorder::utc(SystemTime::now()),
        };
        Ok((
            Capture {
                rx,
                sample_rate: config.sample_rate,
                bits: if format.sample_size() <= 2 { 16 } else { 24 },
                label: info.name.clone(),
                device_id: Some(info.id.clone()).filter(|i| !i.is_empty()),
                is_file: false,
                stop: Arc::new(AtomicBool::new(false)),
                speed: Arc::new(AtomicU32::new(1.0f32.to_bits())),
                tap,
                stream: Some(stream),
            },
            rec,
        ))
    }

    /// Build `dev`'s stream in `format`, its reads `read` frames long where
    /// it takes that. Opened `again`, its first sound is a break.
    fn start_input(
        dev: &cpal::Device,
        cfg: cpal::StreamConfig,
        format: SampleFormat,
        read: Option<u32>,
        tx: SyncSender<Event>,
        tap: Arc<Tap>,
        again: bool,
    ) -> Result<cpal::Stream, String> {
        let build_with = |cfg: &cpal::StreamConfig, tx: SyncSender<Event>| {
            let tap = tap.clone();
            match format {
                SampleFormat::I16 => Ok(build::<i16>(dev, cfg, tx, tap, again)),
                SampleFormat::U16 => Ok(build::<u16>(dev, cfg, tx, tap, again)),
                SampleFormat::I32 => Ok(build::<i32>(dev, cfg, tx, tap, again)),
                SampleFormat::F32 => Ok(build::<f32>(dev, cfg, tx, tap, again)),
                SampleFormat::I8 => Ok(build::<i8>(dev, cfg, tx, tap, again)),
                SampleFormat::U8 => Ok(build::<u8>(dev, cfg, tx, tap, again)),
                SampleFormat::F64 => Ok(build::<f64>(dev, cfg, tx, tap, again)),
                other => Err(format!("unsupported sample format {other}")),
            }
        };
        // The long read first (#2605); an input that refuses it is
        // opened with its own.
        if let Some(frames) = read {
            let long = cpal::StreamConfig {
                buffer_size: cpal::BufferSize::Fixed(frames),
                ..cfg
            };
            if let Ok(s) = build_with(&long, tx.clone())? {
                return Ok(s);
            }
        }
        build_with(&cfg, tx)?.map_err(|e| e.to_string())
    }

    /// Record `seconds` from `dev` (configured as for [`open`]), mixed to
    /// mono, and how many times sound was lost meanwhile. No loss lies in
    /// the sound given ([`super::unbroken::hear`]): after one it listens
    /// for up to `seconds` more, and the sound may be shorter after several.
    pub fn record(
        dev: &cpal::Device,
        info: InputDevice,
        seconds: f64,
    ) -> Result<(Audio, Recorded, usize), String> {
        checked_recording_deadline(seconds)?;
        let supported = pick(dev, PREFERRED_RATE)?;
        let want = checked_sample_count(seconds, supported.config().sample_rate)?;
        checked_buffer_capacity(want)?;
        let (cap, mut rec) = open_config(dev, &info, supported)?;
        let deadline = checked_recording_deadline(seconds)?;
        let heard = super::unbroken::hear(&cap.rx, want, rec.sample_rate, deadline)?;
        if let Some(from) = heard.from {
            rec.started_utc = crate::recorder::utc(from);
        }
        let audio = Audio {
            samples: heard.samples,
            sample_rate: rec.sample_rate,
        };
        Ok((audio, rec, heard.losses))
    }

    /// A stream kept on a thread of its own, so that what holds it can move
    /// between threads, which some systems' streams can't. Dropping it
    /// stops the stream and waits until it has.
    pub struct Held {
        stop: Option<std::sync::mpsc::Sender<()>>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Held {
        /// Build a stream with `make` on a new thread and start it, within
        /// [`START_WAIT_S`].
        pub(crate) fn start(
            make: impl FnOnce() -> Result<cpal::Stream, String> + Send + 'static,
        ) -> Result<Held, String> {
            let make = move || {
                let s = make()?;
                s.play().map_err(|e| e.to_string())?;
                Ok(s)
            };
            Held::start_within(make, Duration::from_secs_f64(START_WAIT_S))
        }

        /// Make a stream (`make` starts it too) on a new thread, and hold
        /// it there. A stream not made within `wait` is refused with
        /// [`START_TEXT`]; its thread is left to end on its own, and lets
        /// go of the stream at once if it is ever made (#2688).
        fn start_within<S: 'static>(
            make: impl FnOnce() -> Result<S, String> + Send + 'static,
            wait: Duration,
        ) -> Result<Held, String> {
            let (ready_tx, ready_rx) = channel();
            let (stop, stop_rx) = channel::<()>();
            let thread = std::thread::Builder::new()
                .name("audio stream".into())
                .spawn(move || match make() {
                    Ok(s) => {
                        let _ = ready_tx.send(Ok(()));
                        // Until the holder lets go: at once for a stream
                        // made too late, whose `stop` went with the refusal.
                        let _ = stop_rx.recv();
                        drop(s);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                })
                .map_err(|e| e.to_string())?;
            match ready_rx.recv_timeout(wait) {
                Ok(Ok(())) => Ok(Held {
                    stop: Some(stop),
                    thread: Some(thread),
                }),
                Ok(Err(e)) => {
                    let _ = thread.join();
                    Err(e)
                }
                Err(RecvTimeoutError::Timeout) => Err(START_TEXT.to_string()),
                Err(RecvTimeoutError::Disconnected) => {
                    let _ = thread.join();
                    Err("the audio stream's thread stopped".to_string())
                }
            }
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            drop(self.stop.take());
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    /// Sound playing on the default output. Dropping it stops the sound.
    pub struct Playback {
        /// Samples of the source played so far.
        played: Arc<std::sync::atomic::AtomicUsize>,
        len: usize,
        rate: u32,
        _stream: Held,
    }

    impl Playback {
        /// How far through the sound it has played, seconds.
        pub fn position_s(&self) -> f64 {
            self.played.load(Ordering::Relaxed).min(self.len) as f64 / self.rate as f64
        }

        pub fn finished(&self) -> bool {
            self.played.load(Ordering::Relaxed) >= self.len
        }
    }

    /// Every output the default audio host offers, the default first.
    /// Only their names are read: no output is opened.
    pub fn outputs() -> Result<Vec<OutputDevice>, String> {
        let host = cpal::default_host();
        let def = host
            .default_output_device()
            .and_then(|d| d.id().ok())
            .map(|i| i.to_string());
        let mut out: Vec<OutputDevice> = host
            .output_devices()
            .map_err(|e| e.to_string())?
            .map(|d| output_of(&d, def.as_deref()))
            .collect();
        out.sort_by_key(|d| !d.is_default);
        Ok(out)
    }

    fn output_of(dev: &cpal::Device, default_id: Option<&str>) -> OutputDevice {
        let id = dev.id().map(|i| i.to_string()).unwrap_or_default();
        OutputDevice {
            is_default: default_id == Some(id.as_str()),
            name: dev
                .description()
                .ok()
                .map(|d| d.name().to_string())
                .unwrap_or_else(|| id.clone()),
            id,
        }
    }

    /// The output whose id is `id`, as listed or as kept
    /// ([`super::kept_id`]), or the default output when `id` is
    /// `None`, and how the system names it.
    pub fn find_output(id: Option<&str>) -> Result<(cpal::Device, OutputDevice), String> {
        let host = cpal::default_host();
        let def = host
            .default_output_device()
            .and_then(|d| d.id().ok())
            .map(|i| i.to_string());
        // The default by its place in the list where it is there, so it
        // has the name [`outputs`] gives it: the system's default device
        // can name itself otherwise ("Default Audio Device").
        let card = id.and_then(super::card_id);
        let want = card.as_deref().or(id).or(def.as_deref());
        let listed = match want {
            Some(want) => host
                .output_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.id().is_ok_and(|i| i.to_string() == want)),
            None => None,
        };
        let dev = match (listed, id) {
            (Some(d), _) => Some(d),
            (None, None) => host.default_output_device(),
            (None, Some(_)) => None,
        };
        let dev = dev.ok_or_else(|| match id {
            None => "no sound output found".to_string(),
            Some(id) => format!("the sound output {id} isn't there now"),
        })?;
        let info = output_of(&dev, def.as_deref());
        Ok((dev, info))
    }

    /// The configuration an output plays at: `rate` where it offers it,
    /// as 32-bit float in two channels or fewer where it has them;
    /// otherwise its own default, the sound resampled to it.
    fn output_config(dev: &cpal::Device, rate: u32) -> Result<cpal::SupportedStreamConfig, String> {
        let supported = dev
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .filter(|c| c.min_sample_rate() <= rate && rate <= c.max_sample_rate())
            .max_by_key(|c| (c.sample_format() == SampleFormat::F32, c.channels() <= 2))
            .map(|c| c.with_sample_rate(rate));
        match supported {
            Some(c) => Ok(c),
            None => dev.default_output_config().map_err(|e| e.to_string()),
        }
    }

    /// Start `dev` playing what `source` makes for an output at
    /// `config`'s rate, on every channel.
    fn start_output<S: Source>(
        dev: cpal::Device,
        supported: &cpal::SupportedStreamConfig,
        source: impl FnOnce(u32) -> S,
    ) -> Result<Held, String> {
        let config: cpal::StreamConfig = supported.config();
        let format = supported.sample_format();
        let src = source(config.sample_rate);
        Held::start(move || {
            match format {
                SampleFormat::F32 => build_output::<f32, S>(&dev, &config, src),
                SampleFormat::I16 => build_output::<i16, S>(&dev, &config, src),
                SampleFormat::U16 => build_output::<u16, S>(&dev, &config, src),
                SampleFormat::I32 => build_output::<i32, S>(&dev, &config, src),
                SampleFormat::F64 => build_output::<f64, S>(&dev, &config, src),
                other => return Err(format!("unsupported output format {other}")),
            }
            .map_err(|e| e.to_string())
        })
    }

    /// Play mono `samples` at `rate` on the default output, on every channel,
    /// resampled if the output can't run at `rate`.
    pub fn play(samples: Arc<Vec<f32>>, rate: u32) -> Result<Playback, String> {
        let dev = cpal::default_host()
            .default_output_device()
            .ok_or("no sound output found")?;
        let supported = output_config(&dev, rate)?;
        let played = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (len, counted) = (samples.len(), played.clone());
        let stream = start_output(dev, &supported, |out_rate| Feed {
            samples,
            pos: 0.0,
            step: rate as f64 / out_rate as f64,
            played: counted,
        })?;
        Ok(Playback {
            played,
            len,
            rate,
            _stream: stream,
        })
    }

    /// The microphone heard on an output (#2236). Dropping it stops the
    /// sound and the holding of it.
    pub struct Hearing {
        ear: Ear,
        _stream: Held,
    }

    impl Hearing {
        /// How loud it is heard, 0 to 1 ([`Ear::set_volume`]).
        pub fn set_volume(&self, volume: f32) {
            self.ear.set_volume(volume);
        }
    }

    /// Play what `ear` hears on the output whose id is `output`, or the
    /// default output, mono on every channel and resampled as [`play`]
    /// is, at the ear's volume. Opening the output can take up to
    /// [`START_WAIT_S`], so call it off a window's frame.
    pub fn hear(ear: Ear, output: Option<&str>) -> Result<Hearing, String> {
        let (dev, _) = find_output(output)?;
        let supported = output_config(&dev, ear.rate())?;
        let stream = start_output(dev, &supported, |out_rate| ear.heard(out_rate))?;
        Ok(Hearing {
            ear,
            _stream: stream,
        })
    }

    /// What an output's callback plays: [`Source::fill`] once a callback,
    /// then [`Source::next`] for each frame, then [`Source::played`].
    trait Source: Send + 'static {
        fn fill(&mut self) {}
        fn next(&mut self) -> f32;
        fn played(&mut self) {}
    }

    /// A sound kept whole, as the output callback reads it.
    struct Feed {
        samples: Arc<Vec<f32>>,
        /// Position in source samples.
        pos: f64,
        /// Source samples per output frame.
        step: f64,
        played: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Source for Feed {
        fn next(&mut self) -> f32 {
            let samples = &self.samples;
            let s = crate::hearing::between(|i| samples.get(i).copied(), self.pos)
                .or_else(|| samples.get(self.pos as usize).copied())
                .unwrap_or(0.0);
            self.pos += self.step;
            s
        }

        fn played(&mut self) {
            self.played.store(
                (self.pos as usize).min(self.samples.len()),
                Ordering::Relaxed,
            );
        }
    }

    impl Source for crate::hearing::Heard {
        fn fill(&mut self) {
            crate::hearing::Heard::fill(self);
        }

        fn next(&mut self) -> f32 {
            crate::hearing::Heard::sample(self)
        }
    }

    fn build_output<T, S: Source>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mut source: S,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample + FromSample<f32>,
    {
        let ch = config.channels.max(1) as usize;
        device.build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                source.fill();
                for frame in data.chunks_mut(ch) {
                    let s = T::from_sample(source.next());
                    frame.iter_mut().for_each(|o| *o = s);
                }
                source.played();
            },
            |_| {},
            None,
        )
    }

    /// What an error from a running input becomes: a glitch (cpal's
    /// `Xrun`, after which the stream carries on) or a stop, the input gone
    /// ([`GONE_TEXT`]) where cpal says the stream must be opened anew.
    fn event_of(e: &cpal::Error) -> Event {
        match e.kind() {
            cpal::ErrorKind::Xrun => Event::Glitch,
            cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated => {
                Event::Error(format!("{GONE_TEXT} ({e})"))
            }
            _ => Event::Error(e.to_string()),
        }
    }

    /// Asks Windows to run this thread ahead of the app's own work, as
    /// sound software does: three stations started together on Auto kept it
    /// waiting until sound was lost (#4737). Whether it did; elsewhere there
    /// is nothing to ask. Never undone: it ends with the stream's thread.
    fn raise_thread() -> bool {
        #[cfg(windows)]
        {
            use windows::{core::w, Win32::System::Threading::AvSetMmThreadCharacteristicsW};
            // SAFETY: the name is a constant, and the index's place outlives the call.
            unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut 0) }.is_ok()
        }
        #[cfg(not(windows))]
        false
    }

    /// What a live input does with each block: mixed down to mono, heard,
    /// and queued. The thread that brings them is raised at the first
    /// (`raise`); refused, it takes them as it is.
    fn taker<T>(
        ch: usize,
        mut queue: LiveQueue,
        tap: Arc<Tap>,
        raise: fn() -> bool,
    ) -> impl FnMut(&[T]) + Send + 'static
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let mut first = true;
        move |data| {
            if std::mem::take(&mut first) {
                raise();
            }
            let samples: Vec<f32> = data
                .chunks(ch)
                .map(|f| {
                    f.iter()
                        .map(|&s| <f32 as FromSample<T>>::from_sample_(s))
                        .sum::<f32>()
                        / ch as f32
                })
                .collect();
            // Heard before anything reads it (#2236): as it came, or
            // through the USB whine filter, which only follows the r
            // the reading found and never searches here (#3015).
            tap.push(&samples);
            queue.send(Block {
                samples,
                at: SystemTime::now(),
            });
        }
    }

    fn build<T>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        tx: SyncSender<Event>,
        tap: Arc<Tap>,
        again: bool,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let ch = config.channels.max(1) as usize;
        let err_tx = tx.clone();
        let queue = LiveQueue::new(tx, config.sample_rate);
        let glitched = queue.glitches();
        // Sound was lost while it was closed, however little: under
        // [`crate::breaks::MIN_GAP_S`] the blocks' times alone say nothing
        // of it (#4788).
        glitched.store(again, Ordering::Relaxed);
        let mut take = taker::<T>(ch, queue, tap, raise_thread);
        device.build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| take(data),
            move |e: cpal::Error| match event_of(&e) {
                // A gap, not a stop: the stream carries on after it
                // (#1046), and the block after it says if sound is missing.
                Event::Glitch => glitched.store(true, Ordering::Relaxed),
                // Never waits: an error that doesn't fit is dropped, and
                // the input then reads as sending no sound.
                stop => drop(err_tx.try_send(stop)),
            },
            None,
        )
    }

    #[cfg(test)]
    mod held_tests {
        use super::*;
        use std::sync::mpsc::Receiver;

        /// A stand-in for a stream, that says when it is let go.
        struct Probe(std::sync::mpsc::Sender<()>);

        impl Drop for Probe {
            fn drop(&mut self) {
                let _ = self.0.send(());
            }
        }

        fn probe() -> (Probe, Receiver<()>) {
            let (tx, rx) = channel();
            (Probe(tx), rx)
        }

        /// A stream the sound system never starts (#2688) is refused once
        /// the wait is up, however long making it goes on, and is let go
        /// at once if it is made after all. Started on a thread of the
        /// test's own, so a wait without end fails here and doesn't hang.
        #[test]
        fn a_stream_never_started_is_refused_in_time_and_let_go_if_made_late() {
            let (go, gate) = channel::<()>();
            let (probe, dropped) = probe();
            let wait = Duration::from_millis(200);
            let (done, result) = channel();
            std::thread::spawn(move || {
                let asked = Instant::now();
                let held = Held::start_within(
                    move || {
                        let _ = gate.recv();
                        Ok(probe)
                    },
                    wait,
                );
                let _ = done.send((held.map(|_| ()), asked.elapsed()));
            });
            let (held, took) = result
                .recv_timeout(Duration::from_secs(10))
                .expect("opening waited without end");
            assert_eq!(held, Err(START_TEXT.to_string()));
            assert!(took >= wait, "{took:?}");
            // Made after the refusal: nobody holds it, so it goes.
            go.send(()).unwrap();
            dropped
                .recv_timeout(Duration::from_secs(10))
                .expect("a stream made late was kept");
        }

        /// A sound system that never answers which inputs there are is
        /// given up on once the wait is up (#2958); one that answers, or
        /// says why it can't, is passed on.
        #[test]
        fn a_sound_system_that_never_answers_is_given_up_on() {
            let (go, gate) = channel::<()>();
            let wait = Duration::from_millis(200);
            let (done, result) = channel();
            std::thread::spawn(move || {
                let asked = Instant::now();
                let found = answered_within(
                    move || {
                        let _ = gate.recv();
                        Ok(1)
                    },
                    wait,
                );
                let _ = done.send((found, asked.elapsed()));
            });
            let (found, took) = result
                .recv_timeout(Duration::from_secs(10))
                .expect("asking waited without end");
            let _ = go.send(());
            assert_eq!(found, Err(ANSWER_TEXT.to_string()));
            assert!(took >= wait, "{took:?}");
            let long = Duration::from_secs(10);
            assert_eq!(answered_within(|| Ok(2), long), Ok(2));
            let no = answered_within(|| Err::<(), _>("no host".to_string()), long);
            assert_eq!(no, Err("no host".to_string()));
        }

        /// `Held::start` itself waits [`START_WAIT_S`], no longer and no
        /// less, then refuses (#2688). Its make blocks and then fails, so
        /// no sound device is needed.
        #[test]
        fn opening_waits_start_wait_s_then_refuses() {
            let (go, gate) = channel::<()>();
            let (done, result) = channel();
            std::thread::spawn(move || {
                let asked = Instant::now();
                let held = Held::start(move || {
                    let _ = gate.recv();
                    Err("made late".into())
                });
                let _ = done.send((held.map(|_| ()), asked.elapsed()));
            });
            let wait = Duration::from_secs_f64(START_WAIT_S);
            let (held, took) = result
                .recv_timeout(wait + Duration::from_secs(5))
                .expect("opening waited without end");
            let _ = go.send(());
            assert_eq!(held, Err(START_TEXT.to_string()));
            assert!(took >= wait, "{took:?}");
        }

        /// A stream made in time is held until its holder lets go, and one
        /// that can't be made says why.
        #[test]
        fn a_stream_made_in_time_is_held_until_let_go() {
            let (probe, dropped) = probe();
            let held = Held::start_within(move || Ok(probe), Duration::from_secs(10))
                .expect("made at once");
            assert!(dropped.recv_timeout(Duration::from_millis(200)).is_err());
            drop(held);
            assert!(
                dropped.try_recv().is_ok(),
                "let go by the time drop returns"
            );
            let refused = Held::start_within(
                || Err::<Probe, _>("no such stream".into()),
                Duration::from_secs(10),
            );
            assert_eq!(refused.err().as_deref(), Some("no such stream"));
        }

        /// The refusal names the wait it is given, as a sentence of its
        /// own after "Can't open the input.".
        #[test]
        fn the_refusal_names_its_wait() {
            assert!(START_TEXT.contains(&format!("within {START_WAIT_S} s.")));
            assert!(ANSWER_TEXT.contains(&format!("within {START_WAIT_S} s.")));
            assert!(explain_error(START_TEXT).starts_with("The sound system didn't start"));
        }
    }

    #[cfg(test)]
    mod event_tests {
        use super::*;

        /// An input is asked for 100 ms on Linux and Windows, and its queue
        /// holds two minutes of the blocks it brings: 100 ms each on Linux,
        /// still 10 ms on Windows, whose range names only that (#4737).
        #[test]
        fn an_input_is_asked_for_100_ms_and_the_queue_holds_two_minutes() {
            let asked = |min, max| {
                let range = cpal::SupportedBufferSize::Range { min, max };
                let read = long_read(&cpal::SupportedStreamConfig::new(
                    1,
                    48_000,
                    range,
                    SampleFormat::I16,
                ));
                (read, queue_for(read, 48_000))
            };
            if cfg!(windows) {
                assert_eq!(asked(480, 480), (Some(4_800), QUEUE_BLOCKS));
            } else if cfg!(target_os = "linux") {
                assert_eq!(asked(32, 8_192), (Some(4_800), 1_200));
            } else {
                assert_eq!(asked(32, 8_192), (None, QUEUE_BLOCKS));
            }
        }

        /// Where Windows won't raise the thread, the listen goes on (#4737):
        /// every block still comes, with no error, and each stream asks once.
        #[test]
        fn a_thread_not_raised_still_takes_the_sound() {
            use std::sync::atomic::AtomicUsize;
            static ASKED: AtomicUsize = AtomicUsize::new(0);
            let refused = || {
                ASKED.fetch_add(1, Ordering::Relaxed);
                false
            };
            // Two streams, each with a thread of its own to ask for.
            for stream in 1..=2 {
                let (tx, rx) = sync_channel(8);
                let queue = LiveQueue::new(tx, 48_000);
                let mut take = taker::<i16>(2, queue, Tap::new(48_000), refused);
                for _ in 0..3 {
                    take(&[16_384, 0, -16_384, 0]);
                }
                drop(take);
                let blocks: Vec<Vec<f32>> = rx
                    .iter()
                    .map(|e| match e {
                        Event::Audio(b) => b.samples,
                        other => panic!("{other:?}"),
                    })
                    .collect();
                assert_eq!(blocks, vec![vec![0.25, -0.25]; 3]);
                assert_eq!(ASKED.load(Ordering::Relaxed), stream);
            }
        }

        /// A buffer underrun or overrun is a glitch the take goes on
        /// through; any other stream error stops it.
        #[test]
        fn a_glitch_carries_on_and_other_errors_stop() {
            assert!(matches!(
                event_of(&cpal::ErrorKind::Xrun.into()),
                Event::Glitch
            ));
            // Gone, as Windows says it of a microphone taken away (#4788).
            use cpal::ErrorKind::{BackendError, DeviceNotAvailable, StreamInvalidated};
            for (kind, gone) in [
                (DeviceNotAvailable, true),
                (StreamInvalidated, true),
                (BackendError, false),
            ] {
                let said = "OS Error -2004287484 (FormatMessageW() returned error 317)";
                match event_of(&cpal::Error::with_message(kind, said)) {
                    Event::Error(e) => {
                        assert_eq!(super::super::is_gone(&e), gone, "{e}");
                        assert!(super::super::explain_error(&e).contains(said));
                        let cause = super::super::error_cause(&format!("Input stopped. {e}"));
                        assert_eq!(cause.as_deref(), gone.then_some(GONE_TEXT));
                    }
                    other => panic!("{other:?}"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// A live input is asked for reads of 100 ms (#2605): 200 ms in hand,
    /// where the input's own 512-frame reads at 48 kHz held 21 ms and a
    /// busy computer lost a read at a time. Within the reads it takes.
    #[test]
    fn a_live_input_is_asked_for_long_reads() {
        assert_eq!(super::live_read_frames(48_000, None), 4_800);
        assert_eq!(super::live_read_frames(44_100, Some((32, 8_192))), 4_410);
        // Two reads in hand, of which one may be waiting: a stall of a
        // read's length loses nothing. That is 100 ms now, and was
        // 10.7 ms with the input's own reads.
        let ridden = |frames: u32| f64::from(frames) / 48_000.0;
        assert!(ridden(super::live_read_frames(48_000, None)) >= 0.1);
        assert!(ridden(512) < 0.011);
        // An input that takes no read so long gets its longest.
        assert_eq!(super::live_read_frames(48_000, Some((64, 2_048))), 2_048);
        assert_eq!(super::live_read_frames(8_000, Some((1_024, 4_096))), 1_024);
        // A range the input gives backwards is not trusted.
        assert_eq!(super::live_read_frames(48_000, Some((9, 3))), 4_800);
    }

    /// The queue holds the same two minutes of sound, and so the same
    /// memory, whatever the reads (#483, #2605).
    #[test]
    fn the_queue_holds_two_minutes_whatever_the_reads() {
        assert_eq!(super::queue_blocks(480, 48_000), super::QUEUE_BLOCKS);
        assert_eq!(super::queue_blocks(4_800, 48_000), 1_200);
        assert_eq!(super::queue_blocks(4_410, 44_100), 1_200);
        assert_eq!(super::queue_blocks(u32::MAX, 8_000), 1);
        // Reads shorter than 10 ms keep the bound on memory.
        assert_eq!(super::queue_blocks(100, 48_000), super::QUEUE_BLOCKS);
    }

    #[test]
    fn acquisition_durations_reject_invalid_and_unrepresentable_values() {
        for seconds in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -1.0,
            f64::MAX,
            f64::MIN_POSITIVE,
        ] {
            assert!(checked_duration(seconds).is_err(), "{seconds}");
        }
        for seconds in [5.0, 120.0, 1200.0] {
            assert_eq!(checked_duration(seconds).unwrap().as_secs_f64(), seconds);
        }
    }

    #[test]
    fn acquisition_deadline_checks_grace_and_platform_clock_overflow() {
        let now = Instant::now();
        let grace_error = recording_deadline_from(now, Duration::MAX).unwrap_err();
        assert!(grace_error.contains("duration range"), "{grace_error}");
        let deadline_error =
            recording_deadline_from(now, Duration::from_secs(u64::MAX - 2)).unwrap_err();
        assert!(
            deadline_error.contains("deadline range"),
            "{deadline_error}"
        );
        assert_eq!(
            recording_deadline_from(now, Duration::from_secs(5)).unwrap(),
            now + Duration::from_secs(7)
        );
    }

    #[test]
    fn acquisition_sample_counts_check_the_actual_rate_before_casting() {
        assert_eq!(checked_sample_count(60.0, 48000).unwrap(), 2_880_000);
        assert_eq!(checked_sample_count(0.01, 100).unwrap(), 1);
        assert!(checked_sample_count(1e-9, 48000)
            .unwrap_err()
            .contains("one sample"));
        assert!(checked_sample_count(1.0, 0).is_err());
        assert!(checked_sample_count((usize::MAX as u128 + 1) as f64 / 48000.0, 48000).is_err());
    }

    #[test]
    fn acquisition_buffer_capacity_is_checked_without_allocating() {
        let maximum = isize::MAX as usize / std::mem::size_of::<f32>();
        assert!(checked_buffer_capacity(maximum).is_ok());
        assert!(checked_buffer_capacity(maximum + 1).is_err());
    }

    #[test]
    fn device_id_without_host_prefix_is_exact() {
        let m = |id| {
            matches(
                id,
                "USB PnP Sound Device, USB Audio",
                "hw:CARD=Device,DEV=0",
            )
        };
        assert_eq!(m("alsa:hw:CARD=Device,DEV=0"), Some(Match::Id));
        assert_eq!(m("alsa:plughw:CARD=Device,DEV=0"), Some(Match::Partial));
        assert_eq!(m("alsa:hw:CARD=PCH,DEV=0"), None);
        assert_eq!(
            matches("alsa:default", "Default ALSA Output", "ALSA:DEFAULT"),
            Some(Match::Id)
        );
        assert_eq!(
            matches("alsa:x", "USB PnP Sound Device", "usb pnp"),
            Some(Match::Partial)
        );
    }

    use super::*;

    /// An input opened again is closed first, as a sound card opens once;
    /// one that won't open can be tried again; and once its capture is let
    /// go it is closed and never opens again (#4530).
    #[test]
    fn a_stream_is_closed_before_it_opens_again_and_never_after_its_capture() {
        struct Card(Arc<AtomicBool>);
        impl Drop for Card {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let open = Arc::new(AtomicBool::new(false));
        let tries = Arc::new(AtomicU32::new(0));
        let (card, count) = (open.clone(), tries.clone());
        let stream = Stream::start(move || {
            assert!(!card.swap(true, Ordering::SeqCst), "opened while open");
            let card = Card(card.clone());
            match count.fetch_add(1, Ordering::SeqCst) {
                2 => Err("busy".into()),
                _ => Ok(Box::new(card) as OpenStream),
            }
        })
        .unwrap();
        stream.open_again().unwrap();
        assert!(open.load(Ordering::SeqCst));
        assert_eq!(stream.open_again(), Err("busy".into()));
        assert!(!open.load(Ordering::SeqCst));
        stream.open_again().unwrap();

        let path = std::env::temp_dir().join(format!("otg-again-{}.wav", std::process::id()));
        let sound = audio::Audio {
            samples: vec![0.0; 480],
            sample_rate: 48_000,
        };
        audio::write_wav(&path, &sound).unwrap();
        let mut capture = replay_file(&path).unwrap();
        capture.stream = Some(stream.clone());
        drop(capture);
        assert!(!open.load(Ordering::SeqCst), "closed with its capture");
        assert_eq!(stream.open_again(), Ok(()));
        assert_eq!(tries.load(Ordering::SeqCst), 4, "nothing opened after it");
        let _ = std::fs::remove_file(&path);
    }

    fn dev(id: &str, name: &str, is_default: bool) -> InputDevice {
        InputDevice {
            id: id.into(),
            name: name.into(),
            manufacturer: None,
            is_default,
            default_config: None,
            supported: Vec::new(),
        }
    }

    /// A replay at 8 times its own speed takes an eighth of the time.
    #[test]
    fn replay_speed_sets_the_pace() {
        let dir = std::env::temp_dir().join(format!("tg-replay-speed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("two-seconds.wav");
        let audio = audio::Audio {
            samples: vec![0.0; 16_000],
            sample_rate: 8000,
        };
        audio::write_wav(&f, &audio).unwrap();
        let c = replay_file(&f).unwrap();
        c.set_speed(8.0);
        let start = Instant::now();
        let mut samples = 0;
        loop {
            match c.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                Event::Audio(b) => samples += b.samples.len(),
                Event::End => break,
                Event::Error(e) => panic!("{e}"),
                Event::Lost(n) => panic!("a file waits, but lost {n} frames"),
                Event::Glitch => panic!("a file never glitches"),
            }
        }
        let took = start.elapsed().as_secs_f64();
        assert_eq!(samples, 16_000);
        assert!(took < 1.0, "2 s at 8x took {took:.2} s");
        assert!(took > 0.15, "2 s at 8x took only {took:.2} s");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A replay stopped after its first block reads a block or two more,
    /// not the rest of the file, whether it is a WAV or a FLAC: when the
    /// capture is dropped, when nothing takes its blocks any more, and
    /// when it is told to stop with its queue still taken (#2414).
    #[test]
    fn a_stopped_replay_stops_reading() {
        let dir = std::env::temp_dir().join(format!("tg-replay-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A minute at 8 kHz is 3000 blocks of 20 ms.
        let wav = dir.join("minute.wav");
        let audio = audio::Audio {
            samples: (0..480_000)
                .map(|i| ((i % 80) as f32 / 80.0) - 0.5)
                .collect(),
            sample_rate: 8000,
        };
        audio::write_wav(&wav, &audio).unwrap();
        let flac = dir.join("minute.flac");
        crate::flac::encode_wav(&wav, &flac).unwrap();
        let speed = AtomicU32::new(100.0f32.to_bits());
        for f in [&wav, &flac] {
            let paths = [f.clone()];
            // Dropped: the queue (of one block here) is no longer taken.
            let stop = AtomicBool::new(false);
            let (tx, rx) = sync_channel(1);
            let read = std::thread::scope(|s| {
                let job = s.spawn(|| replay(&paths, 8000, &tx, &stop, &speed));
                assert!(matches!(rx.recv().unwrap(), Event::Audio(_)));
                stop.store(true, Ordering::Relaxed);
                drop(rx);
                job.join().unwrap()
            });
            assert!(read <= 4, "{}: {read} blocks read", f.display());
            // Nothing takes the blocks any more, stop never set: the
            // failed send alone ends it.
            let stop = AtomicBool::new(false);
            let (tx, rx) = sync_channel(1);
            let read = std::thread::scope(|s| {
                let job = s.spawn(|| replay(&paths, 8000, &tx, &stop, &speed));
                assert!(matches!(rx.recv().unwrap(), Event::Audio(_)));
                drop(rx);
                job.join().unwrap()
            });
            assert!(read <= 4, "{}: {read} blocks read, stop unset", f.display());
            // Told to stop, the queue still taken: it ends there.
            let stop = AtomicBool::new(false);
            let (tx, rx) = sync_channel(1);
            let (read, after) = std::thread::scope(|s| {
                let job = s.spawn(|| replay(&paths, 8000, &tx, &stop, &speed));
                assert!(matches!(rx.recv().unwrap(), Event::Audio(_)));
                stop.store(true, Ordering::Relaxed);
                let mut after = 0;
                while let Ok(e) = rx.recv() {
                    match e {
                        Event::Audio(_) => after += 1,
                        Event::End => break,
                        _ => panic!("only sound and its end"),
                    }
                }
                (job.join().unwrap(), after)
            });
            assert!(read <= 4, "{}: {read} blocks read", f.display());
            assert!(after <= 2, "{}: {after} blocks after the stop", f.display());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A take saved in parts replays as one recording, the parts in the
    /// order given; parts at different sample rates are refused.
    #[test]
    fn parts_replay_in_order() {
        let dir = std::env::temp_dir().join(format!("tg-replay-parts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = |name: &str, value: f32, rate: u32| {
            let f = dir.join(name);
            let audio = audio::Audio {
                samples: vec![value; 4000],
                sample_rate: rate,
            };
            audio::write_wav(&f, &audio).unwrap();
            f
        };
        let a = part("take_part01-001.wav", 0.25, 8000);
        let b = part("take_part01-002.wav", -0.5, 8000);
        let c = replay_files(&[a.clone(), b], "take".into()).unwrap();
        assert_eq!(c.label, "take");
        c.set_speed(100.0);
        let mut got = Vec::new();
        loop {
            match c.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                Event::Audio(b) => got.extend(b.samples),
                Event::End => break,
                Event::Error(e) => panic!("{e}"),
                Event::Lost(n) => panic!("a file waits, but lost {n} frames"),
                Event::Glitch => panic!("a file never glitches"),
            }
        }
        assert_eq!(got.len(), 8000);
        assert!((got[100] - 0.25).abs() < 1e-3 && (got[7900] + 0.5).abs() < 1e-3);
        let odd = part("take_part01-003.wav", 0.0, 11025);
        let e = replay_files(&[a, odd], "take".into()).err().unwrap();
        assert!(e.contains("11025 Hz"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The outputs offered by the inputs' rule (#2236, Walter 144 on
    /// #2863): on Linux the system default, named as the Microphone menu
    /// names it, and each card's direct device; none of ALSA's plugins,
    /// such as "Discard all samples", which play nothing heard.
    #[test]
    fn outputs_are_offered_by_the_inputs_rule() {
        let out = |id: &str, name: &str, is_default| OutputDevice {
            id: id.into(),
            name: name.into(),
            is_default,
        };
        let pulse = "Playback/recording through the PulseAudio sound server";
        let list = vec![
            out("alsa:default", pulse, true),
            out(
                "alsa:null",
                "Discard all samples (playback) or generate zero samples (capture)",
                false,
            ),
            out(
                "alsa:samplerate",
                "Rate Converter Plugin Using Samplerate Library",
                false,
            ),
            out("alsa:jack", "JACK Audio Connection Kit", false),
            out("alsa:oss", "Open Sound System", false),
            out("alsa:pulse", "PulseAudio Sound Server", false),
            out(
                "alsa:hw:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
            out(
                "alsa:plughw:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
            out(
                "alsa:dmix:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
            out(
                "alsa:hw:CARD=0,DEV=0",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
        ];
        let c = output_choices(&list);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "System default (via PulseAudio)",
                "HDA Intel PCH, ALC897 Analog (direct)",
            ]
        );
        assert_eq!(c[0].id, "alsa:default");
        assert!(c[0].is_default);
        assert!(
            c[0].detail.starts_with("Whichever output "),
            "{}",
            c[0].detail
        );
        // The inputs' menu says "input" in the same words.
        let inputs = choices(&[dev("alsa:default", pulse, true)]);
        assert!(inputs[0].detail.starts_with("Whichever input "));
        // Alone it repeats no other; beside others it may be one (#3462).
        assert_eq!(default_note(&inputs), None);
        assert!(default_note(&c).is_some());
        assert_eq!(inputs[0].label, c[0].label);
        // Elsewhere the list is kept, the default first and so named.
        let mac = output_choices(&[
            out("coreaudio:phones", "External Headphones", false),
            out("coreaudio:speakers", "MacBook Pro Speakers", true),
        ]);
        let labels: Vec<&str> = mac.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            ["MacBook Pro Speakers (default)", "External Headphones"]
        );
    }

    #[test]
    fn menu_keeps_the_default_and_direct_devices() {
        // As cpal lists them on a Linux workstation (some of them).
        let usb = "USB PnP Sound Device, USB Audio";
        let list = vec![
            dev(
                "alsa:default",
                "Default ALSA Output (currently PipeWire Media Server)",
                true,
            ),
            dev("alsa:pipewire", "PipeWire Sound Server", false),
            dev("alsa:null", "Discard all samples", false),
            dev("alsa:sysdefault:CARD=Device", usb, false),
            dev("alsa:front:CARD=Device,DEV=0", usb, false),
            dev("alsa:dsnoop:CARD=Device,DEV=0", usb, false),
            dev("alsa:hw:CARD=Device,DEV=0", usb, false),
            dev("alsa:plughw:CARD=Device,DEV=0", usb, false),
            dev(
                "alsa:hw:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
            dev(
                "alsa:hw:CARD=PCH,DEV=2",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
            // The same devices again, by the cards' numbers.
            dev("alsa:hw:CARD=1,DEV=0", usb, false),
            dev("alsa:plughw:CARD=1,DEV=0", usb, false),
            dev(
                "alsa:hw:CARD=0,DEV=0",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
            dev(
                "alsa:hw:CARD=0,DEV=2",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
        ];
        let c = choices(&list);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "System default (via PipeWire)",
                "USB PnP Sound Device, USB Audio (direct)",
                "HDA Intel PCH, ALC897 Analog #0 (direct)",
                "HDA Intel PCH, ALC897 Analog #2 (direct)",
            ]
        );
        assert_eq!(c[0].id, "alsa:default");
        assert!(c[0].is_default);
        assert_eq!(c[1].id, "alsa:hw:CARD=Device,DEV=0");
        assert_eq!(c[3].id, "alsa:hw:CARD=PCH,DEV=2");
    }

    /// A device ALSA lists only by the card's number keeps that id, and a
    /// numbered twin listed first gives way to the named one.
    #[test]
    fn menu_lists_each_direct_device_once() {
        let analog = "HDA Intel PCH, ALC1220 Analog";
        let alt = "HDA Intel PCH, ALC1220 Alt Analog";
        let list = vec![
            dev("alsa:hw:CARD=0,DEV=0", analog, false),
            dev("alsa:hw:CARD=PCH,DEV=0", analog, false),
            dev("alsa:hw:CARD=PCH,DEV=2", alt, false),
            dev("alsa:hw:CARD=0,DEV=2", alt, false),
            dev("alsa:hw:CARD=2,DEV=0", "Card 2", false),
        ];
        let c = choices(&list);
        let ids: Vec<&str> = c.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "alsa:hw:CARD=PCH,DEV=0",
                "alsa:hw:CARD=PCH,DEV=2",
                "alsa:hw:CARD=2,DEV=0"
            ]
        );
        assert_eq!(c[1].label, "HDA Intel PCH, ALC1220 Alt Analog (direct)");
    }

    /// Two of the same USB adapter are two cards of one name: both stay
    /// listed, each once, told apart by the card, whether ALSA lists them
    /// by name first or by number first.
    #[test]
    fn two_identical_cards_stay_two_inputs() {
        let usb = "USB Audio Device, USB Audio";
        let named = [
            dev("alsa:hw:CARD=Device,DEV=0", usb, false),
            dev("alsa:hw:CARD=Device_1,DEV=0", usb, false),
        ];
        let numbered = [
            dev("alsa:hw:CARD=1,DEV=0", usb, false),
            dev("alsa:hw:CARD=2,DEV=0", usb, false),
        ];
        let want = ["alsa:hw:CARD=Device,DEV=0", "alsa:hw:CARD=Device_1,DEV=0"];
        for list in [
            [named.clone(), numbered.clone()].concat(),
            [numbered.clone(), named.clone()].concat(),
        ] {
            let c = choices(&list);
            let ids: Vec<&str> = c.iter().map(|c| c.id.as_str()).collect();
            assert_eq!(ids, want);
            assert_eq!(c[0].label, "USB Audio Device, USB Audio (Device, direct)");
            assert_eq!(c[1].label, "USB Audio Device, USB Audio (Device_1, direct)");
        }
        // Each card with two devices: the card and the device both named.
        let two =
            |card: &str| [0, 1].map(|n| dev(&format!("alsa:hw:CARD={card},DEV={n}"), usb, false));
        let labels: Vec<String> = choices(&[two("Device"), two("Device_1")].concat())
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert_eq!(
            labels,
            [
                "USB Audio Device, USB Audio #0 (Device, direct)",
                "USB Audio Device, USB Audio #1 (Device, direct)",
                "USB Audio Device, USB Audio #0 (Device_1, direct)",
                "USB Audio Device, USB Audio #1 (Device_1, direct)",
            ]
        );
        // A named entry takes one numbered twin only: a second numbered
        // card of the same name is another card, and stays.
        let list = [named[0].clone(), numbered[0].clone(), numbered[1].clone()];
        let ids: Vec<String> = choices(&list).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["alsa:hw:CARD=Device,DEV=0", "alsa:hw:CARD=2,DEV=0"]);
        // Two listed only by number are two cards too.
        let ids: Vec<String> = choices(&numbered).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["alsa:hw:CARD=1,DEV=0", "alsa:hw:CARD=2,DEV=0"]);
    }

    #[test]
    fn sound_card_errors_read_plainly() {
        let e = "get_htstamp `0.0` was earlier than get_trigger_htstamp `37477.441341653`";
        assert!(explain_error(e).starts_with("The sound card refused this input."));
        assert!(explain_error(e).ends_with(&format!("({e})")));
        let alsa = "ALSA function 'snd_pcm_open' failed with error 'Invalid argument (22)'";
        assert!(explain_error(alsa).contains("Choose the system default"));
        assert!(explain_error("A buffer underrun or overrun occurred.")
            .starts_with("The computer fell behind reading this input"));
        assert_eq!(explain_error("something else"), "something else");
        // The cause alone, the first sentence of each (#3240).
        assert_eq!(
            error_cause(e).as_deref(),
            Some("The sound card refused this input.")
        );
        assert_eq!(
            error_cause(&format!(
                "Input stopped. {}",
                explain_error("A buffer underrun.")
            ))
            .as_deref(),
            Some("The computer fell behind reading this input.")
        );
        assert_eq!(
            error_cause(&explain_error(FAST_TEXT)).as_deref(),
            Some("This input sends sound faster than real time.")
        );
        assert_eq!(
            error_cause(START_TEXT).as_deref(),
            Some("The sound system didn't start the sound within 5 s.")
        );
        assert_eq!(error_cause("something else"), None);
        for e in [e, alsa, "A buffer underrun or overrun occurred.", "busy"] {
            let cause = error_cause(e).unwrap();
            assert!(explain_error(e).starts_with(&cause), "{e}");
        }
        // A fast input's refusal reads as a sentence after "Input stopped."
        // (#2379), its words kept.
        let fast = explain_error(FAST_TEXT);
        assert!(fast.starts_with("This input sends sound faster than real time"));
        assert_eq!(fast.to_lowercase(), FAST_TEXT.to_lowercase());
    }

    /// `no_input` counts core's own two errors as `find` builds them, and
    /// cpal's for an input not there or unplugged; a busy input, or any
    /// other error, is not counted (#2103).
    #[test]
    fn no_input_counts_a_missing_input_only() {
        for missing in [
            no_default_input_error(),
            no_matching_input_error("Scarlett"),
            "The requested audio device is not available. It may have been disconnected."
                .to_string(),
            "The requested device is no longer available. For example, it has been unplugged."
                .to_string(),
        ] {
            assert!(no_input(&missing), "{missing}");
        }
        for other in [
            "The device is busy: another program is using it.",
            "'USB' matches several inputs: a, b; give the whole id",
            "A buffer underrun or overrun occurred.",
        ] {
            assert!(!no_input(other), "{other}");
        }
    }

    /// A microphone kept that isn't on this computer is said to be so,
    /// whatever its id holds: ALSA's read as the sound card's refusal, and
    /// a name with "busy" in it as a busy input (#3456).
    #[test]
    fn a_microphone_not_there_is_not_a_refusal() {
        for id in ["alsa:hw:CARD=Gone,DEV=0", "coreaudio:gone", "Busy Bench"] {
            let e = no_input_error(Some(id));
            let why = error_cause(&e);
            assert_eq!(why.as_deref(), Some("This microphone isn't connected."));
            let whole = explain_error(&e);
            assert!(whole.starts_with("This microphone isn't connected."));
            assert!(whole.contains(id), "it names it: {whole}");
            assert!(!whole.contains("sound settings"), "{whole}");
        }
    }

    #[test]
    fn other_systems_keep_their_list() {
        let list = vec![
            dev("wasapi:a", "Mic", false),
            dev("wasapi:b", "USB Mic", true),
        ];
        let c = choices(&list);
        assert_eq!(c[0].label, "USB Mic (default)");
        assert_eq!(c.len(), 2);
        assert!(explain_error(
            "The requested device is no longer available. For example, it has been unplugged."
        )
        .starts_with("This input is busy or missing"));
    }

    /// Two microphones alike on a Mac have one name: each line says the
    /// part of its id that is its own, the port or the serial number, and
    /// one alone says only its name (#4176).
    #[test]
    fn two_alike_have_two_lines_on_a_mac() {
        let usb = "USB PnP Sound Device";
        let labels = |ids: &[(&str, bool)]| -> Vec<String> {
            let list: Vec<InputDevice> = (ids.iter())
                .map(|(id, first)| dev(&format!("coreaudio:{id}"), usb, *first))
                .chain([dev("coreaudio:BuiltIn", "MacBook Pro Microphone", false)])
                .collect();
            choices(&list).into_iter().map(|c| c.label).collect()
        };
        let mac = "MacBook Pro Microphone";
        let at = |port: &str| format!("AppleUSBAudioEngine:C-Media:{usb}:{port}:1");
        let (a, b) = (at("14200000"), at("14300000"));
        assert_eq!(
            labels(&[(&a, false), (&b, true)]),
            [
                "USB PnP Sound Device (14300000, default)",
                "USB PnP Sound Device (14200000)",
                mac
            ]
        );
        assert_eq!(labels(&[(&a, false)]), [usb, mac]);
        // Ids that aren't alike in form are given whole.
        assert_eq!(
            labels(&[(&a, false), ("other", false)]),
            [format!("{usb} ({a})"), format!("{usb} (other)"), mac.into()]
        );
        // One id for both: nothing tells them apart.
        assert_eq!(labels(&[(&a, false), (&a, false)]), [usb, usb, mac]);
    }

    /// The whole name of two microphones is refused as a part of it is,
    /// and names both; one card that ALSA lists several times is one
    /// microphone, opened as it was before (#4175).
    #[test]
    fn a_name_two_inputs_share_is_refused() {
        let usb = "USB PnP Sound Device, USB Audio";
        let card = |c: &str| {
            [
                format!("alsa:sysdefault:CARD={c}"),
                format!("alsa:hw:CARD={c},DEV=0"),
                format!("alsa:plughw:CARD={c},DEV=0"),
            ]
            .map(|id| dev(&id, usb, false))
        };
        let one = card("Device");
        assert_eq!(named(&one, usb), Ok(0));
        assert_eq!(named(&one, &usb.to_lowercase()), Ok(0));
        let both = [card("Device"), card("Device_1")].concat();
        assert_eq!(
            named(&both, usb).unwrap_err(),
            format!(
                "'{usb}' matches several inputs: alsa:hw:CARD=Device,DEV=0, \
                 alsa:hw:CARD=Device_1,DEV=0; give the whole id"
            )
        );
        // None of the ids one the menu offers: one microphone a card.
        let plugins = [&both[2..3], &both[..1], &both[3..4]].concat();
        assert_eq!(named(&plugins[..2], usb), Ok(0));
        let refused = named(&plugins, usb).unwrap_err();
        let ids = "alsa:plughw:CARD=Device,DEV=0, alsa:sysdefault:CARD=Device_1;";
        assert!(refused.contains(ids), "{refused}");
        let mac = [
            dev("coreaudio:a", "Mic", false),
            dev("coreaudio:b", "Mic", false),
        ];
        for query in ["Mic", "mi"] {
            assert_eq!(
                named(&mac, query).unwrap_err(),
                format!(
                    "'{query}' matches several inputs: coreaudio:a, coreaudio:b; give the whole id"
                )
            );
        }
        // A whole name before one it is part of.
        let longer = [
            dev("coreaudio:a", "Mic 2", false),
            dev("coreaudio:b", "Mic", false),
        ];
        assert_eq!(named(&longer, "Mic"), Ok(1));
        assert_eq!(
            named(&mac, "line").unwrap_err(),
            no_input_error(Some("line"))
        );
    }

    #[test]
    fn level_of_a_sine() {
        let x: Vec<f32> = (0..48000).map(|i| 0.5 * (i as f32 * 0.1).sin()).collect();
        let l = Level::of(&x);
        assert!((l.peak_dbfs + 6.02).abs() < 0.05, "{}", l.peak_dbfs);
        assert!((l.rms_dbfs + 9.03).abs() < 0.05, "{}", l.rms_dbfs);
        assert_eq!(l.clipped_fraction, 0.0);
    }

    #[test]
    fn a_full_queue_drops_sound_and_says_how_much_before_the_next_block() {
        let (tx, rx) = sync_channel(2);
        let mut feed = LiveQueue::new(tx, 48_000);
        let at = SystemTime::UNIX_EPOCH;
        let block = |k: usize, n: usize| Block {
            samples: vec![k as f32; n],
            at,
        };
        // Nothing takes the blocks: two fit, the next three (30 + 40 + 50
        // frames) are dropped.
        for (k, n) in [(0, 10), (1, 20), (2, 30), (3, 40), (4, 50)] {
            feed.send(block(k, n));
        }
        let got = |rx: &Receiver<Event>| -> Vec<String> {
            rx.try_iter()
                .map(|e| match e {
                    Event::Audio(b) => format!("audio {}", b.samples[0]),
                    Event::Lost(n) => format!("lost {n}"),
                    other => format!("{other:?}"),
                })
                .collect()
        };
        assert_eq!(got(&rx), ["audio 0", "audio 1"]);
        // Room again: the loss goes first, then the block.
        feed.send(block(5, 60));
        assert_eq!(got(&rx), ["lost 120", "audio 5"]);
        // Room for the count but not the block after it: that block is
        // the next loss.
        feed.send(block(6, 10));
        feed.send(block(7, 10));
        feed.send(block(8, 10));
        assert_eq!(got(&rx), ["audio 6", "audio 7"]);
        feed.send(block(9, 10));
        assert_eq!(got(&rx), ["lost 10", "audio 9"]);
        // Nothing lost since: blocks only.
        feed.send(block(10, 10));
        feed.send(block(11, 10));
        assert_eq!(got(&rx), ["audio 10", "audio 11"]);
    }

    /// [`after_blocks`] of 9 s.
    fn after_steady(then: &[(usize, f64, bool)]) -> Vec<String> {
        after_blocks(900, then)
    }

    /// `n` 10 ms blocks at 48 kHz, up to 0.8 ms late, then the blocks
    /// `then` gives as (frames, seconds behind the first `n`, glitched),
    /// then 1 s more as late as the last of them: what came out from `then`
    /// on, sound as its frames.
    fn after_blocks(n: usize, then: &[(usize, f64, bool)]) -> Vec<String> {
        let (tx, rx) = sync_channel(2_000);
        let mut feed = LiveQueue::new(tx, 48_000);
        let glitched = feed.glitches();
        let start = Instant::now() + Duration::from_secs(1);
        let mut end = 0;
        let mut send = |k: usize, frames: usize, behind: f64| {
            end += frames;
            let late = [0.0, 0.0008, 0.0002, 0.0005][k % 4];
            let at = end as f64 / 48_000.0 + behind + late;
            let b = Block {
                samples: vec![0.0; frames],
                at: SystemTime::UNIX_EPOCH,
            };
            feed.send_at(b, start + Duration::from_secs_f64(at));
        };
        (0..n).for_each(|k| send(k, 480, 0.0));
        for (k, &(frames, behind, glitch)) in then.iter().enumerate() {
            if glitch {
                glitched.store(true, Ordering::Relaxed);
            }
            send(k + 1, frames, behind);
        }
        let behind = then.last().map_or(0.0, |t| t.1);
        (0..100).for_each(|k| send(k, 480, behind));
        rx.try_iter()
            .skip(n)
            .map(|e| match e {
                Event::Audio(b) => b.samples.len().to_string(),
                other => format!("{other:?}"),
            })
            .take(then.len() + then.iter().filter(|t| t.2).count())
            .collect()
    }

    /// Windows reports a glitch each time a card a little fast of the
    /// computer's clock has filled a block more, though no sound is missing
    /// (#4754): the block comes 10 ms early, and nothing is said.
    #[test]
    fn a_block_more_from_a_fast_card_is_no_glitch() {
        let extra = [(480, -0.01, true), (480, -0.01, false)];
        assert_eq!(after_steady(&extra), ["480", "480", "480"]);
    }

    /// Lost sound is always said, and once (#4754): the 8 ms the issue's
    /// recording lost at a time, a loss of 2 ms hidden in a block more, a
    /// glitch the arrivals say nothing of, and 10 ms after one late block.
    #[test]
    fn a_glitch_that_may_have_lost_sound_is_said() {
        for behind in [0.008, 0.0, -0.008] {
            let lost = [(96, behind, true), (480, behind, false)];
            assert_eq!(after_steady(&lost), ["Glitch", "96", "480"], "{behind}");
            let lost = [(480, behind, true), (480, behind, false)];
            assert_eq!(after_steady(&lost), ["Glitch", "480", "480"], "{behind}");
        }
        let after_late = [(480, 0.02, false), (480, 0.01, true)];
        assert_eq!(after_steady(&after_late), ["480", "Glitch", "480"]);
    }

    /// In the first second there is too little to tell a block more from one
    /// on time after late ones, so a glitch is said (#4754).
    #[test]
    fn a_glitch_in_the_first_second_is_said() {
        let extra = [(480, -0.01, true), (480, -0.01, false)];
        assert_eq!(after_blocks(90, &extra), ["Glitch", "480", "480"]);
    }

    /// Blocks shorter than their arrival may vary by never count as sound
    /// that waited: 1 ms ones, the last 0.3 ms late, its glitch said (#4754).
    #[test]
    fn a_glitch_among_very_short_blocks_is_said() {
        let (tx, rx) = sync_channel(2_000);
        let mut feed = LiveQueue::new(tx, 48_000);
        let start = Instant::now() + Duration::from_secs(1);
        for k in 1..=1_500 {
            let last = k == 1_500;
            if last {
                feed.glitches().store(true, Ordering::Relaxed);
            }
            let at = 0.001 * f64::from(k) + if last { 0.0003 } else { 0.0 };
            let b = Block {
                samples: vec![0.0; 48],
                at: SystemTime::UNIX_EPOCH,
            };
            feed.send_at(b, start + Duration::from_secs_f64(at));
        }
        let said = rx.try_iter().filter(|e| matches!(e, Event::Glitch));
        assert_eq!(said.count(), 1);
    }

    /// The blocks just after a loss come late, so one on time after them
    /// looks early: a second glitch there is said all the same, as in the
    /// issue's recording, 2 ms after 28 ms were lost.
    #[test]
    fn a_glitch_soon_after_a_glitch_is_said() {
        let twice = [(96, 0.028, true), (480, 0.012, true), (480, 0.012, false)];
        let said = ["Glitch", "96", "Glitch", "480", "480"];
        assert_eq!(after_steady(&twice), said);
    }

    /// Blocks of `secs` seconds at 1 kHz, `n` of them, sent `every` seconds
    /// apart from one start, the queue drained after each: what came out.
    fn paced(secs: f64, every: f64, n: usize) -> Vec<String> {
        let (tx, rx) = sync_channel(4);
        let mut feed = LiveQueue::new(tx, 1_000);
        let start = Instant::now();
        let mut out = Vec::new();
        for k in 0..n {
            let at = start + Duration::from_secs_f64(k as f64 * every);
            feed.send_at(
                Block {
                    samples: vec![0.0; (secs * 1_000.0) as usize],
                    at: SystemTime::UNIX_EPOCH,
                },
                at,
            );
            out.extend(rx.try_iter().map(|e| match e {
                Event::Audio(_) => "audio".to_string(),
                Event::Error(e) => e,
                other => format!("{other:?}"),
            }));
        }
        out
    }

    /// A null input makes up silence as fast as it is asked (#2379): at
    /// 2.5 times real time it is refused once it is two seconds ahead, with
    /// one error, and nothing after it.
    #[test]
    fn an_input_faster_than_real_time_is_refused_once() {
        // 0.1 s blocks every 0.04 s: 0.06 s further ahead each block, so
        // the 33rd (3.3 s sent at 1.28 s) is the first over two seconds
        // ahead.
        let out = paced(0.1, 0.04, 200);
        assert_eq!(out.len(), 33, "{out:?}");
        assert!(out[..32].iter().all(|e| e == "audio"), "{out:?}");
        assert_eq!(out[32], FAST_TEXT);
    }

    /// A sound card at its own pace, or 999 parts per million fast over
    /// a whole day, is never refused; nor is a first buffer of nearly two
    /// seconds.
    #[test]
    fn an_input_at_its_own_pace_is_never_refused() {
        assert!(paced(0.01, 0.01, 10_000).iter().all(|e| e == "audio"));
        // A day in 1 s blocks, each 0.999 ms short of a second apart.
        assert!(paced(1.0, 0.999_001, 86_400).iter().all(|e| e == "audio"));
        assert!(paced(1.99, 1.0, 1).iter().all(|e| e == "audio"));
        // Exactly two seconds ahead is still within the limit.
        assert_eq!(paced(2.0, 1.0, 1), ["audio"]);
        assert_eq!(paced(2.01, 1.0, 1), [FAST_TEXT]);
    }

    /// Once refused, an input stays refused though it falls back within
    /// the limit: a 2.01 s first block, then 20 s at real time, by when
    /// the 0.1% share has grown past the 0.01 s it was over, gives the
    /// refusal and nothing else.
    #[test]
    fn a_refused_input_stays_refused() {
        let (tx, rx) = sync_channel(64);
        let mut feed = LiveQueue::new(tx, 1_000);
        let start = Instant::now();
        let block = |n: usize| Block {
            samples: vec![0.0; n],
            at: SystemTime::UNIX_EPOCH,
        };
        feed.send_at(block(2_010), start);
        for k in 1..=20 {
            feed.send_at(block(1_000), start + Duration::from_secs(k));
        }
        let got: Vec<Event> = rx.try_iter().collect();
        assert!(
            matches!(&got[..], [Event::Error(e)] if e == FAST_TEXT),
            "{got:?}"
        );
    }

    /// The refusal waits for room in a full queue, and goes once.
    #[test]
    fn the_refusal_waits_for_room_and_goes_once() {
        let (tx, rx) = sync_channel(1);
        let mut feed = LiveQueue::new(tx, 1_000);
        let at = Instant::now();
        let block = |n: usize| Block {
            samples: vec![0.0; n],
            at: SystemTime::UNIX_EPOCH,
        };
        feed.send_at(block(1_000), at);
        // Three seconds at once, with the queue full: refused, not told.
        feed.send_at(block(3_000), at);
        feed.send_at(block(10), at);
        assert!(matches!(rx.try_recv(), Ok(Event::Audio(_))));
        assert!(rx.try_recv().is_err());
        feed.send_at(block(10), at);
        feed.send_at(block(10), at);
        let got: Vec<Event> = rx.try_iter().collect();
        assert!(
            matches!(&got[..], [Event::Error(e)] if e == FAST_TEXT),
            "{got:?}"
        );
    }
}
