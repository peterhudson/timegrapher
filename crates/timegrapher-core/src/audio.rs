//! Loading recordings from WAV or FLAC into mono `f32` samples.

use std::fmt;
use std::path::Path;

/// A mono recording.
#[derive(Debug, Clone)]
pub struct Audio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl Audio {
    pub fn duration(&self) -> f64 {
        self.samples.len() as f64 / self.sample_rate as f64
    }
}

#[derive(Debug)]
pub enum AudioError {
    Io(std::io::Error),
    Wav(hound::Error),
    Flac(claxon::Error),
    Unsupported(String),
    /// A folder given where one recording is read: it holds none, or
    /// several ([`recording_of`]).
    Folder(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::Io(e) => write!(f, "{e}"),
            AudioError::Wav(e) => write!(f, "WAV: {e}"),
            AudioError::Flac(e) => write!(f, "FLAC: {e}"),
            AudioError::Unsupported(s) => write!(f, "unsupported audio: {s}"),
            AudioError::Folder(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for AudioError {}

/// The sample rates a recording may have. No tick can be heard below
/// 100 Hz (the floor keeps the quick silent files tests write), and a
/// header past 768 kHz is broken, not a sound card's.
const RATES: std::ops::RangeInclusive<u32> = 100..=768_000;

/// A header's format, refused unless it can be read: a rate of 0 made
/// every chunk 0 samples long, a panic in `analyze` and a hang in the
/// streamed reading (#1643); no channels or bits, or more than 32 bits,
/// would divide by zero or shift past an integer.
fn readable(sample_rate: u32, channels: u32, bits: u32) -> Result<(), AudioError> {
    let bad = |what: String| Err(AudioError::Unsupported(what));
    if !RATES.contains(&sample_rate) {
        return bad(format!(
            "a sample rate of {sample_rate} Hz (this reads {} to {} Hz)",
            RATES.start(),
            RATES.end()
        ));
    }
    if channels == 0 {
        return bad("no channels".into());
    }
    if !(1..=32).contains(&bits) {
        return bad(format!("{bits} bits a sample"));
    }
    Ok(())
}

/// Why a file whose name ends in `extension` is not read: it isn't there,
/// or it is no kind of sound file read here.
pub(crate) fn unsupported(path: &Path, extension: &str) -> AudioError {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => AudioError::Io(e),
        _ => AudioError::Unsupported(format!("file extension '{extension}'")),
    }
}

/// Load a WAV or FLAC file (chosen by extension), averaging channels to mono
/// and scaling integers to [-1, 1).
pub fn load(path: &Path) -> Result<Audio, AudioError> {
    kept(path, |path| match extension(path).as_str() {
        "wav" => load_wav(path),
        "flac" => load_flac(path),
        other => Err(unsupported(path, other)),
    })
}

/// The I/O error `e` holds, if any.
fn io_error(e: &AudioError) -> Option<&std::io::Error> {
    match e {
        AudioError::Io(e) | AudioError::Wav(hound::Error::IoError(e)) => Some(e),
        AudioError::Flac(claxon::Error::IoError(e)) => Some(e),
        _ => None,
    }
}

/// Whether `e` says a file wasn't there to open.
fn not_found(e: &AudioError) -> bool {
    io_error(e).is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// Windows' ERROR_DELETE_PENDING: a file deleted while still held open.
const DELETE_PENDING: i32 = 303;

/// Whether `e` is what opening a file deleted while still held open
/// says on Windows (#2652): access denied, or delete pending, rather
/// than not found. Its name stays until the last handle on it closes.
fn delete_pending(e: &AudioError) -> bool {
    io_error(e).is_some_and(|e| {
        e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(DELETE_PENDING)
    })
}

/// Read `path` with `read`, or, when it names a WAV that is no longer
/// there but its FLAC is, read that: the hour was kept as FLAC (#503)
/// after the list naming it was made, for instance while a take was open.
/// The FLAC holds the same samples, checked before the WAV went.
/// On Windows a WAV deleted while another reader still holds it open
/// isn't "not found" but refused until that reader lets go (#2652): it
/// is read from its FLAC too, as one already gone is. For a moment Windows
/// can refuse such a WAV and still list it (#3585), so one refused beside
/// its FLAC is tried again for up to about a second, until it opens or goes.
/// A folder, such as a take folder, is read as its one recording
/// ([`recording_of`]).
pub fn kept<T>(
    path: &Path,
    mut read: impl FnMut(&Path) -> Result<T, AudioError>,
) -> Result<T, AudioError> {
    let path = recording(path)?;
    let path = path.as_path();
    let probe = |at: &str, p: &Path, e: &AudioError| {
        eprintln!("PROBE {at}: {} {:?} {e}", p.display(), io_error(e).map(|e| e.raw_os_error()));
    };
    let mut got = read(path);
    for i in 0..100 {
        if let Err(e) = &got {
            probe(&format!("try {i} listed {}", path.exists()), path, e);
        }
        let refused = got.as_ref().is_err_and(delete_pending);
        let listed = crate::flac::is_wav(path) && path.exists();
        let going = refused && listed && crate::flac::flac_path(path).is_file();
        if !going {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        got = read(path);
    }
    match got {
        Err(e) if not_found(&e) || delete_pending(&e) => match kept_path(path) {
            Some(flac) => read(&flac).inspect_err(|e| probe("its flac", &flac, e)),
            None => {
                probe("gives up", path, &e);
                Err(e)
            }
        },
        r => r,
    }
}

/// The recording `path` names: the file itself, or a folder's one
/// recording ([`recording_of`]). The one rule for every reader of one
/// recording, so a command can map a take folder to its file before it
/// looks for the take's settings beside it (#2092).
pub fn recording(path: &Path) -> Result<std::path::PathBuf, AudioError> {
    if path.is_dir() {
        recording_of(path)
    } else {
        Ok(path.to_path_buf())
    }
}

/// The one recording in the folder `dir`, as a take folder holding a
/// single WAV or FLAC is read where one recording is asked for (#2092).
/// A folder of several, a take of hours, says to name one or read the
/// take whole (a folder of none is refused by `recordings_in`). Callers put the folder's name in
/// front, as for any file they read.
fn recording_of(dir: &Path) -> Result<std::path::PathBuf, AudioError> {
    let mut files = crate::take_path::recordings_in(dir).map_err(AudioError::Folder)?;
    match files.len() {
        1 => Ok(files.remove(0)),
        n => Err(AudioError::Folder(format!(
            "a take folder of {n} recordings: name one of them, \
             or read the whole take as a session or a long run"
        ))),
    }
}

/// The FLAC that `path` was kept as, when `path` names a WAV that is no
/// longer there and that FLAC is ([`kept`]'s rule). A reader of the
/// sound uses [`kept`], as the WAV can go between this look and its open.
pub fn kept_path(path: &Path) -> Option<std::path::PathBuf> {
    if !crate::flac::is_wav(path) || path.exists() {
        return None;
    }
    Some(crate::flac::flac_path(path)).filter(|f| f.is_file())
}

fn to_mono(interleaved: Vec<f32>, channels: usize) -> Vec<f32> {
    if channels == 1 {
        return interleaved;
    }
    interleaved
        .chunks_exact(channels)
        .map(|c| c.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// A WAV file as [`wav_reader`] hands it to `hound`: the file itself, but
/// with a stale data length (#2054) read as the length of the sound on disk.
#[derive(Debug)]
pub struct OnDisk<R> {
    inner: R,
    pos: u64,
    /// Where the data chunk's length lies, and the length to read there.
    patch: Option<(u64, [u8; 4])>,
}

impl<R: std::io::Read> std::io::Read for OnDisk<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if let Some((at, bytes)) = self.patch {
            for (i, b) in bytes.iter().enumerate() {
                let p = at + i as u64;
                if (self.pos..self.pos + n as u64).contains(&p) {
                    buf[(p - self.pos) as usize] = *b;
                }
            }
        }
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: std::io::Seek> std::io::Seek for OnDisk<R> {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.pos = self.inner.seek(to)?;
        Ok(self.pos)
    }
}

/// A WAV `hound` reads, every sound reader's way in ([`wav_reader`]).
pub type WavFile<R = std::fs::File> = hound::WavReader<std::io::BufReader<OnDisk<R>>>;

/// Open the WAV at `path` ([`wav_reader`]): read to the end of its
/// sound when it is one of a take's own sound files ([`recorded`]).
pub fn open_wav(path: &Path) -> Result<WavFile, AudioError> {
    wav_reader(
        std::fs::File::open(path).map_err(AudioError::Io)?,
        recorded(path),
    )
}

/// Whether `path` names a WAV as the recorder names a take's sound
/// (`audio-001.wav`, ...): the only files whose header can lag their sound,
/// since only the recorder writes a WAV while it is read (#2054).
pub fn recorded(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_ascii_lowercase())
        .is_some_and(|n| n.starts_with("audio-") && n.ends_with(".wav"))
}

/// Read the WAV `file` from its start. When `own` (a take's own sound
/// file, [`recorded`]), all of the sound it holds: a take whose program
/// stopped (a crash, a kill, power lost) keeps sound past the length its
/// header last gave, since each flush writes the header again only after
/// the sound before it (#2054). When the data chunk runs to the end of
/// the file and the file holds more than its header says, the sound is
/// read to the end, in whole frames. Any other WAV reads as its header
/// says, whatever follows its sound.
pub fn wav_reader<R: std::io::Read + std::io::Seek>(
    mut file: R,
    own: bool,
) -> Result<WavFile<R>, AudioError> {
    use std::io::SeekFrom;
    let patch = match own {
        true => stale_data_length(&mut file).map_err(AudioError::Io)?,
        false => None,
    };
    file.seek(SeekFrom::Start(0)).map_err(AudioError::Io)?;
    let on_disk = OnDisk {
        inner: file,
        pos: 0,
        patch: patch.map(|(at, len)| (at, len.to_le_bytes())),
    };
    hound::WavReader::new(std::io::BufReader::new(on_disk)).map_err(AudioError::Wav)
}

/// Where a WAV's data length lies and the length of the sound on disk,
/// when the header gives less than that and nothing else follows the
/// data. `None` for a file read as its header says: one whose header is
/// right, a file cut short (read as before, up to where it ends), a
/// chunk after the data (an ID3 or LIST tag), or anything this can't
/// parse (left to `hound` to judge).
fn stale_data_length<R: std::io::Read + std::io::Seek>(
    f: &mut R,
) -> std::io::Result<Option<(u64, u32)>> {
    let Some(WavLayout {
        frame,
        at,
        len,
        end,
    }) = wav_layout(f)?
    else {
        return Ok(None);
    };
    let start = at + 8;
    let on_disk = end - start;
    if frame == 0 {
        return Ok(None);
    }
    // An odd length is followed by a pad byte, not sound.
    let padded = len + (len & 1);
    if padded >= on_disk || chunk_follows(f, start + padded, end)? {
        return Ok(None);
    }
    let whole = (on_disk.min(u64::from(u32::MAX)) / frame) * frame;
    Ok((whole > len).then_some((at + 4, whole as u32)))
}

/// Where a WAV's sound lies, as its header gives it: the bytes of a frame,
/// where the data chunk starts, the length it gives and the file's own.
struct WavLayout {
    frame: u64,
    at: u64,
    len: u64,
    end: u64,
}

/// The [`WavLayout`] of `f`; `None` for anything this can't parse.
fn wav_layout<R: std::io::Read + std::io::Seek>(f: &mut R) -> std::io::Result<Option<WavLayout>> {
    use std::io::SeekFrom;
    let end = f.seek(SeekFrom::End(0))?;
    f.seek(SeekFrom::Start(0))?;
    let mut riff = [0u8; 12];
    if f.read_exact(&mut riff).is_err() || &riff[..4] != b"RIFF" || &riff[8..] != b"WAVE" {
        return Ok(None);
    }
    let mut at = 12u64;
    let mut frame = None;
    loop {
        let mut head = [0u8; 8];
        if at + 8 > end || f.read_exact(&mut head).is_err() {
            return Ok(None);
        }
        let len = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
        if &head[..4] == b"fmt " {
            let mut fmt = [0u8; 14];
            if len < 14 || f.read_exact(&mut fmt).is_err() {
                return Ok(None);
            }
            frame = Some(u64::from(u16::from_le_bytes([fmt[12], fmt[13]])));
        } else if &head[..4] == b"data" {
            return Ok(frame.map(|frame| WavLayout {
                frame,
                at,
                len,
                end,
            }));
        }
        at += 8 + len + (len & 1);
        f.seek(SeekFrom::Start(at))?;
    }
}

/// Whether the sound file `path` may hold less sound than its header says:
/// cut short on disk, or not to be told (#4728). Reads the header, and for a
/// FLAC its last block ([`crate::flac::reaches_its_end`]), never the sound.
pub(crate) fn cut_short(path: &Path) -> bool {
    if !crate::flac::is_wav(path) {
        return !crate::flac::reaches_its_end(path);
    }
    let layout = std::fs::File::open(path).and_then(|mut f| wav_layout(&mut f));
    !matches!(layout, Ok(Some(w)) if w.end >= w.at + 8 + w.len)
}

/// Whether a chunk header (four printable characters and a length that
/// fits in the file) starts at `at`: a tag after the data, not more sound.
fn chunk_follows<R: std::io::Read + std::io::Seek>(
    f: &mut R,
    at: u64,
    end: u64,
) -> std::io::Result<bool> {
    let mut head = [0u8; 8];
    if at + 8 > end {
        return Ok(false);
    }
    f.seek(std::io::SeekFrom::Start(at))?;
    f.read_exact(&mut head)?;
    let named = head[..4].iter().all(|&c| c.is_ascii_graphic() || c == b' ');
    let len = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
    Ok(named && at + 8 + len <= end)
}

fn load_wav(path: &Path) -> Result<Audio, AudioError> {
    let mut reader = open_wav(path)?;
    let spec = reader.spec();
    readable(
        spec.sample_rate,
        spec.channels.into(),
        spec.bits_per_sample.into(),
    )?;
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(AudioError::Wav)?,
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 * scale))
                .collect::<Result<_, _>>()
                .map_err(AudioError::Wav)?
        }
    };
    Ok(Audio {
        samples: to_mono(samples, spec.channels as usize),
        sample_rate: spec.sample_rate,
    })
}

fn load_flac(path: &Path) -> Result<Audio, AudioError> {
    let mut reader = crate::flac::reader(path)?;
    let info = reader.streaminfo();
    readable(info.sample_rate, info.channels, info.bits_per_sample)?;
    let scale = 1.0 / (1u64 << (info.bits_per_sample - 1)) as f32;
    let samples: Vec<f32> = reader
        .samples()
        .map(|s| s.map(|v| v as f32 * scale))
        .collect::<Result<_, _>>()
        .map_err(AudioError::Flac)?;
    Ok(Audio {
        samples: to_mono(samples, info.channels as usize),
        sample_rate: info.sample_rate,
    })
}

/// Format of a recording, read from its header without decoding it.
#[derive(Debug, Clone, Copy)]
pub struct AudioInfo {
    pub sample_rate: u32,
    /// Length in frames, when the header gives it.
    pub frames: Option<u64>,
    /// Bytes per frame as captured (channels times bytes per sample).
    pub bytes_per_frame: u32,
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn info(path: &Path) -> Result<AudioInfo, AudioError> {
    kept(path, info_of)
}

fn info_of(path: &Path) -> Result<AudioInfo, AudioError> {
    match extension(path).as_str() {
        "wav" => {
            let r = open_wav(path)?;
            let spec = r.spec();
            readable(
                spec.sample_rate,
                spec.channels.into(),
                spec.bits_per_sample.into(),
            )?;
            Ok(AudioInfo {
                sample_rate: spec.sample_rate,
                frames: Some(r.duration() as u64),
                bytes_per_frame: spec.channels as u32 * spec.bits_per_sample.div_ceil(8) as u32,
            })
        }
        "flac" => {
            let r = crate::flac::reader(path)?;
            let i = r.streaminfo();
            readable(i.sample_rate, i.channels, i.bits_per_sample)?;
            Ok(AudioInfo {
                sample_rate: i.sample_rate,
                frames: i.samples,
                bytes_per_frame: i.channels * i.bits_per_sample.div_ceil(8),
            })
        }
        other => Err(unsupported(path, other)),
    }
}

/// Decode a WAV or FLAC file block by block, calling `f` with mono samples
/// in blocks of `block` frames (the last may be shorter). Memory stays
/// bounded, so recordings of hours or days can be read.
pub fn stream(
    path: &Path,
    block: usize,
    mut f: impl FnMut(&[f32]),
) -> Result<AudioInfo, AudioError> {
    stream_while(path, block, |b| {
        f(b);
        true
    })
}

/// [`stream`] until `f` returns false: decoding stops there, within the
/// block just passed on, so the rest of the file is neither read nor
/// passed on (a replay stopped, #2414).
pub fn stream_while(
    path: &Path,
    block: usize,
    mut f: impl FnMut(&[f32]) -> bool,
) -> Result<AudioInfo, AudioError> {
    kept(path, |p| stream_head_of(p, usize::MAX, block, &mut f))
}

/// [`stream`] for the first `frames` frames only: decoding stops there,
/// so the rest of the file is neither read nor checked.
pub fn stream_head(
    path: &Path,
    frames: usize,
    block: usize,
    mut f: impl FnMut(&[f32]),
) -> Result<AudioInfo, AudioError> {
    // A file is only found missing on opening it, before any frame is
    // passed on, so reading the FLAC instead passes each frame once.
    kept(path, |p| {
        stream_head_of(p, frames, block, &mut |b: &[f32]| {
            f(b);
            true
        })
    })
}

/// Whether the WAV at `path` holds 16 or 24 bits a sample with no bytes
/// between them (24 bits can be kept in four bytes).
fn packed(path: &Path, spec: &hound::WavSpec) -> Result<bool, AudioError> {
    let frame = u64::from(spec.channels) * u64::from(spec.bits_per_sample / 8);
    let mut file = std::io::BufReader::new(std::fs::File::open(path).map_err(AudioError::Io)?);
    let layout = wav_layout(&mut file).map_err(AudioError::Io)?;
    Ok(matches!(spec.bits_per_sample, 16 | 24) && layout.is_some_and(|l| l.frame == frame))
}

/// Decode `frames` frames of 16 or 24 bits a sample from `sound`
/// ([`packed`]), passing each block of `block` to `f` until it returns
/// false: several times as fast as sample by sample.
fn stream_packed(
    mut sound: impl std::io::Read,
    spec: &hound::WavSpec,
    frames: usize,
    block: usize,
    f: &mut impl FnMut(&[f32]) -> bool,
) -> Result<(), AudioError> {
    let ch = usize::from(spec.channels);
    let size = usize::from(spec.bits_per_sample / 8);
    let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
    let value = |b: &[u8]| {
        let v = match *b {
            [lo, hi] => i32::from(i16::from_le_bytes([lo, hi])),
            _ => i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8,
        };
        v as f32 * scale
    };
    let mut bytes = Vec::new();
    let mut buf: Vec<f32> = Vec::new();
    let mut left = frames;
    while left > 0 {
        let n = left.min(block);
        bytes.resize(n * ch * size, 0);
        (sound.read_exact(&mut bytes)).map_err(|e| AudioError::Wav(e.into()))?;
        buf.clear();
        let mixed = |c: &[u8]| c.chunks_exact(size).map(value).sum::<f32>() / ch as f32;
        buf.extend(bytes.chunks_exact(size * ch).map(mixed));
        if !f(&buf) {
            break;
        }
        left -= n;
    }
    Ok(())
}

/// Decode `frames` frames of the FLAC at `path`, passing each block of
/// `block` to `f` until it returns false: a whole FLAC frame at a time, as
/// decoding is what a long take's opening waits for.
fn stream_flac(
    path: &Path,
    frames: usize,
    block: usize,
    f: &mut impl FnMut(&[f32]) -> bool,
) -> Result<(), AudioError> {
    let mut reader = crate::flac::reader(path)?;
    let scale = 1.0 / (1u64 << (reader.streaminfo().bits_per_sample - 1)) as f32;
    let mut blocks = reader.blocks();
    let mut store = Vec::new();
    let mut buf: Vec<f32> = Vec::with_capacity(block);
    let mut left = frames;
    while let Some(b) = blocks.read_next_or_eof(store).map_err(AudioError::Flac)? {
        let ch = b.channels();
        let mut i = 0;
        while i < b.duration() {
            let n = (block - buf.len()).min(left).min(b.duration() as usize);
            let to = b.duration().min(i.saturating_add(n as u32));
            if ch == 1 {
                let some = &b.channel(0)[i as usize..to as usize];
                buf.extend(some.iter().map(|&s| s as f32 * scale));
            } else {
                let sum = |i| (0..ch).map(|c| b.sample(c, i)).sum::<i32>();
                buf.extend((i..to).map(|i| sum(i) as f32 * scale / ch as f32));
            }
            left -= (to - i) as usize;
            i = to;
            if buf.len() == block {
                if !f(&buf) {
                    return Ok(());
                }
                buf.clear();
            }
            if left == 0 {
                break;
            }
        }
        if left == 0 {
            break;
        }
        store = b.into_buffer();
    }
    if !buf.is_empty() {
        f(&buf);
    }
    Ok(())
}

/// Decode the first `frames` frames of `path` in blocks of `block`,
/// passing each to `f` until it returns false.
fn stream_head_of(
    path: &Path,
    frames: usize,
    block: usize,
    f: &mut impl FnMut(&[f32]) -> bool,
) -> Result<AudioInfo, AudioError> {
    let block = block.max(1);
    let mut buf: Vec<f32> = Vec::with_capacity(block);
    let mut left = frames;
    // Pass one frame on; false once `frames` have been, or `f` said stop.
    let mut push = |v: f32, buf: &mut Vec<f32>| {
        if left == 0 {
            return false;
        }
        left -= 1;
        buf.push(v);
        if buf.len() == block {
            let more = f(buf);
            buf.clear();
            if !more {
                left = 0;
                return false;
            }
        }
        left > 0
    };
    let info = info_of(path)?;
    if frames > 0 {
        match extension(path).as_str() {
            "wav" => {
                let mut reader = open_wav(path)?;
                let spec = reader.spec();
                let ch = spec.channels as usize;
                let mut frame = Vec::with_capacity(ch);
                let mut emit = |v: f32, buf: &mut Vec<f32>| {
                    frame.push(v);
                    if frame.len() < ch {
                        return true;
                    }
                    let more = push(frame.iter().sum::<f32>() / ch as f32, buf);
                    frame.clear();
                    more
                };
                match spec.sample_format {
                    hound::SampleFormat::Float => {
                        for s in reader.samples::<f32>() {
                            if !emit(s.map_err(AudioError::Wav)?, &mut buf) {
                                break;
                            }
                        }
                    }
                    hound::SampleFormat::Int if packed(path, &spec)? => {
                        let frames = (reader.duration() as usize).min(frames);
                        stream_packed(reader.into_inner(), &spec, frames, block, f)?;
                    }
                    hound::SampleFormat::Int => {
                        let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
                        for s in reader.samples::<i32>() {
                            if !emit(s.map_err(AudioError::Wav)? as f32 * scale, &mut buf) {
                                break;
                            }
                        }
                    }
                }
            }
            _ => stream_flac(path, frames, block, f)?,
        }
    }
    if !buf.is_empty() {
        f(&buf);
    }
    Ok(info)
}

/// Write a mono 16-bit WAV (used for synthetic test signals).
pub fn write_wav(path: &Path, audio: &Audio) -> Result<(), AudioError> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: audio.sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).map_err(AudioError::Wav)?;
    for &s in &audio.samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        w.write_sample(v).map_err(AudioError::Wav)?;
    }
    w.finalize().map_err(AudioError::Wav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Every block `stream_head` hands on, joined.
    fn head(path: &Path, frames: usize) -> Result<Vec<f32>, AudioError> {
        let mut x = Vec::new();
        stream_head(path, frames, 1000, |b| x.extend_from_slice(b))?;
        Ok(x)
    }

    /// A WAV and a FLAC of the same second of sound, each also cut short
    /// a quarter before its end, as a file still being written or a damaged
    /// one is.
    fn files(dir: &Path) -> [(PathBuf, PathBuf); 2] {
        let fs = 8000;
        let samples: Vec<f32> = (0..fs)
            .map(|i| ((i % 200) as f32 - 100.0) / 200.0)
            .collect();
        let wav = dir.join("a.wav");
        write_wav(
            &wav,
            &Audio {
                samples: samples.clone(),
                sample_rate: fs as u32,
            },
        )
        .unwrap();
        let flac = dir.join("a.flac");
        let pcm = crate::excerpt::Pcm {
            sample_rate: fs as u32,
            channels: 1,
            bits_per_sample: 16,
            samples: samples
                .iter()
                .map(|v| (v * 32767.0).round() as i32)
                .collect(),
        };
        crate::excerpt::write_flac(&flac, &pcm).unwrap();
        [wav, flac].map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            let cut = p.with_file_name(format!("cut-{}", p.file_name().unwrap().to_string_lossy()));
            std::fs::write(&cut, &bytes[..bytes.len() * 3 / 4]).unwrap();
            (p, cut)
        })
    }

    /// A take's own WAV whose header gives a frame of no bytes is refused.
    #[test]
    fn a_header_with_frames_of_no_bytes_is_refused() {
        let dir = std::env::temp_dir().join(format!("tg-no-frame-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audio-001.wav");
        let sound = Audio {
            samples: vec![0.5; 100],
            sample_rate: 8000,
        };
        write_wav(&path, &sound).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[32..34].fill(0);
        bytes.extend([0; 40]);
        std::fs::write(&path, bytes).unwrap();
        assert!(open_wav(&path).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A WAV whose header says 0 Hz, or 2 GHz, is refused with a plain
    /// error by every reader, the streamed analysis too, where it made
    /// `analyze` panic and the stream hang (#1643).
    #[test]
    fn a_header_with_no_sample_rate_is_refused_by_every_reader() {
        let dir = std::env::temp_dir().join(format!("tg-audio-rate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.wav");
        let audio = Audio {
            samples: vec![0.25; 8000],
            sample_rate: 8000,
        };
        write_wav(&good, &audio).unwrap();
        let bytes = std::fs::read(&good).unwrap();
        assert_eq!(&bytes[24..28], &8000u32.to_le_bytes(), "the rate's place");
        for rate in [0u32, 99, 2_000_000_000] {
            let mut b = bytes.clone();
            b[24..28].copy_from_slice(&rate.to_le_bytes());
            b[28..32].copy_from_slice(&rate.wrapping_mul(2).to_le_bytes());
            let p = dir.join(format!("rate-{rate}.wav"));
            std::fs::write(&p, &b).unwrap();
            let want = format!("{rate} Hz");
            let says = |e: AudioError| {
                let e = e.to_string();
                assert!(e.contains(&want), "{rate}: {e}");
            };
            says(info(&p).unwrap_err());
            says(load(&p).unwrap_err());
            says(stream(&p, 1000, |_| panic!("no samples from a broken header")).unwrap_err());
            let cfg = crate::stream::StreamConfig::default();
            says(crate::stream::analyze_file(&p, &cfg, |_| {}).unwrap_err());
        }
        // The edges read.
        for rate in [100u32, 768_000] {
            let p = dir.join(format!("edge-{rate}.wav"));
            let a = Audio {
                samples: vec![0.0; 10],
                sample_rate: rate,
            };
            write_wav(&p, &a).unwrap();
            assert_eq!(info(&p).unwrap().sample_rate, rate);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 16 and 24 bits read a block at a time are the samples `hound` reads
    /// one by one, in one channel and two, and with 24 bits kept in four
    /// bytes, which are left to it.
    #[test]
    fn a_wav_read_a_block_at_a_time_is_what_it_is_read_sample_by_sample() {
        let dir = std::env::temp_dir().join(format!("tg-wav-blocks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (bits, size, ch) in [(16, 2, 1), (16, 2, 2), (24, 3, 1), (24, 3, 2), (24, 4, 1)] {
            let path = dir.join(format!("{bits}-{size}-{ch}.wav"));
            // Both ends of the range, zero, and values between.
            let top = (1i64 << (bits - 1)) - 1;
            let values = (0..5002i64).map(|i| match i {
                0 => top,
                1 => -top - 1,
                2 => -1,
                _ => (i * 7919 * 263) % top * if i % 3 == 0 { -1 } else { 1 },
            });
            let sound: Vec<u8> = values
                .flat_map(|v| (v as i32).to_le_bytes()[..size].to_vec())
                .collect();
            let (frame, rate) = (size * ch, 8000u32);
            let mut wav = b"RIFF".to_vec();
            wav.extend((36 + sound.len() as u32).to_le_bytes());
            wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
            wav.extend((ch as u16).to_le_bytes());
            wav.extend(rate.to_le_bytes());
            wav.extend((rate * frame as u32).to_le_bytes());
            wav.extend((frame as u16).to_le_bytes());
            wav.extend((bits as u16).to_le_bytes());
            wav.extend(b"data");
            wav.extend((sound.len() as u32).to_le_bytes());
            wav.extend(&sound);
            std::fs::write(&path, wav).unwrap();
            let named = path.display();
            assert_eq!(
                packed(&path, &open_wav(&path).unwrap().spec()).unwrap(),
                size < 4,
                "{named}"
            );
            let scale = 1.0 / (1u64 << (bits - 1)) as f32;
            let one_by_one: Vec<f32> = (open_wav(&path).unwrap())
                .samples::<i32>()
                .map(|s| s.unwrap() as f32 * scale)
                .collect();
            let frames: Vec<f32> = (one_by_one.chunks_exact(ch))
                .map(|c| c.iter().sum::<f32>() / ch as f32)
                .collect();
            assert_eq!(frames.len(), 5002 / ch, "{named}");
            assert!(head(&path, usize::MAX).unwrap() == frames, "{named}");
            assert!(head(&path, 1500).unwrap() == frames[..1500], "{named}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_head_is_the_streams_first_frames_and_reads_no_further() {
        let dir = std::env::temp_dir().join(format!("tg-audio-head-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (whole, cut) in files(&dir) {
            let all = head(&whole, usize::MAX).unwrap();
            assert_eq!(all.len(), 8000, "{}", whole.display());
            // The first frames, exactly as the whole stream gives them,
            // across a block boundary and on one.
            for n in [0, 1, 999, 1000, 2500, 8000, 9000] {
                assert_eq!(
                    head(&whole, n).unwrap(),
                    all[..n.min(8000)],
                    "{n} of {}",
                    whole.display()
                );
            }
            // A file cut short fails to stream to its end, but its head
            // reads: decoding stopped before the cut.
            assert!(head(&cut, usize::MAX).is_err(), "{}", cut.display());
            assert_eq!(head(&cut, 2500).unwrap(), all[..2500], "{}", cut.display());
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A stereo file's sound is the mean of its two sides, as FLAC too.
    #[test]
    fn a_stereo_flac_is_the_mean_of_its_sides() {
        let dir = std::env::temp_dir().join(format!("tg-audio-stereo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("two.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        let sides = |i: i32| ((i * 37) % 20_000 - 10_000, (i * 53) % 16_000 - 8_000);
        for i in 0..9_000 {
            let (l, r) = sides(i);
            w.write_sample(l as i16).unwrap();
            w.write_sample(r as i16).unwrap();
        }
        w.finalize().unwrap();
        let flac = dir.join("two.flac");
        crate::flac::encode_wav(&wav, &flac).unwrap();
        let want: Vec<f32> = (0..9_000)
            .map(|i| (sides(i).0 + sides(i).1) as f32 / 32_768.0 / 2.0)
            .collect();
        assert_eq!(head(&flac, usize::MAX).unwrap(), want);
        assert_eq!(head(&flac, 4_097).unwrap(), want[..4_097]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_wav_kept_as_flac_since_it_was_listed_is_read_from_its_flac() {
        let dir = std::env::temp_dir().join(format!("tg-audio-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("audio-001.wav");
        let sound = Audio {
            sample_rate: 8000,
            samples: (0..8000)
                .map(|i| ((i % 50) as f32 - 25.0) / 100.0)
                .collect(),
        };
        write_wav(&wav, &sound).unwrap();
        let heard = load(&wav).unwrap().samples;
        // Listed as a WAV, then kept as FLAC before it was read.
        crate::flac::keep_as_flac(&wav).unwrap();
        assert!(!wav.exists());
        assert_eq!(load(&wav).unwrap().samples, heard);
        assert_eq!(info(&wav).unwrap().frames, Some(8000));
        assert_eq!(head(&wav, usize::MAX).unwrap(), heard);
        assert_eq!(head(&wav, 100).unwrap(), heard[..100]);
        let pcm = crate::excerpt::read(&wav).unwrap();
        assert_eq!(pcm.samples.len(), 8000);
        // A WAV with no FLAC is still missing, and said so.
        let gone = dir.join("audio-002.wav");
        assert!(not_found(&load(&gone).unwrap_err()));
        assert!(not_found(&info(&gone).unwrap_err()));
        assert!(not_found(&head(&gone, 10).unwrap_err()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A WAV kept as FLAC while another reader still held it open is
    /// read from its FLAC (#2652). Windows refuses to open such a file
    /// until that reader lets go, saying access denied or delete pending
    /// rather than not found; here the WAV's read says so as Windows
    /// does. A WAV refused with no FLAC kept is refused, as before.
    #[test]
    fn a_wav_deleted_while_held_open_is_read_from_its_flac() {
        let dir = std::env::temp_dir().join(format!("tg-audio-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("audio-001.wav");
        let sound = Audio {
            sample_rate: 8000,
            samples: (0..8000)
                .map(|i| ((i % 50) as f32 - 25.0) / 100.0)
                .collect(),
        };
        write_wav(&wav, &sound).unwrap();
        let heard = load(&wav).unwrap().samples;
        crate::flac::keep_as_flac(&wav).unwrap();
        let refusals = [
            std::io::Error::from(std::io::ErrorKind::PermissionDenied),
            std::io::Error::from_raw_os_error(DELETE_PENDING),
        ];
        for refused in refusals {
            let kind = refused.kind();
            let mut refused = Some(refused);
            let read = kept(&wav, |p| match crate::flac::is_wav(p) {
                true => Err(AudioError::Io(refused.take().unwrap())),
                false => load(p),
            });
            assert_eq!(read.unwrap().samples, heard, "{kind:?}");
        }
        // Any other error from a WAV gone with its FLAC kept is that
        // error: the FLAC isn't read (a sharing violation, Windows' 32,
        // is not a delete pending).
        for other in [
            std::io::Error::other("a read error"),
            std::io::Error::from_raw_os_error(32),
        ] {
            let text = other.to_string();
            let mut other = Some(other);
            let mut flac_read = false;
            let read = kept(&wav, |p| match crate::flac::is_wav(p) {
                true => Err::<Audio, _>(AudioError::Io(other.take().unwrap())),
                false => {
                    flac_read = true;
                    load(p)
                }
            });
            assert_eq!(read.unwrap_err().to_string(), text);
            assert!(!flac_read, "{text}");
        }
        let refused = || AudioError::Io(std::io::ErrorKind::PermissionDenied.into());
        // A WAV still there beside its FLAC, refused, stays refused: the
        // refusal is the WAV's own, not a delete pending.
        let both = dir.join("audio-003.wav");
        write_wav(&both, &sound).unwrap();
        crate::flac::encode_wav(&both, &crate::flac::flac_path(&both)).unwrap();
        assert!(both.exists() && crate::flac::flac_path(&both).exists());
        let read = kept(&both, |p| match crate::flac::is_wav(p) {
            true => Err::<Audio, _>(refused()),
            false => load(p),
        });
        assert!(delete_pending(&read.unwrap_err()));
        // One refused a few times while still listed, then gone, is read
        // from its FLAC (#3585); one that opens after all is read itself.
        for goes in [true, false] {
            let mut tries = 0;
            let read = kept(&both, |p| {
                if !crate::flac::is_wav(p) {
                    return load(p);
                }
                tries += 1;
                if tries == 5 && goes {
                    std::fs::rename(&both, dir.join("gone")).unwrap();
                }
                match tries < 5 || goes {
                    true => Err(refused()),
                    false => load(p),
                }
            });
            assert_eq!(read.unwrap().samples, heard, "{goes}");
            assert_eq!(tries, 5, "{goes}");
            if goes {
                std::fs::rename(dir.join("gone"), &both).unwrap();
            }
        }
        // One with no FLAC beside it is not on its way out: refused at once.
        let plain = dir.join("audio-004.wav");
        write_wav(&plain, &sound).unwrap();
        let mut tries = 0;
        let read = kept(&plain, |_| {
            tries += 1;
            Err::<Audio, _>(refused())
        });
        assert!(delete_pending(&read.unwrap_err()));
        assert_eq!(tries, 1);
        // A WAV gone with no FLAC kept, refused, stays refused.
        let alone = dir.join("audio-002.wav");
        assert!(!alone.exists());
        let read = kept(&alone, |_| Err::<Audio, _>(refused()));
        assert!(delete_pending(&read.unwrap_err()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A name with no sound file's ending says the file isn't there when it
    /// isn't, and what is wrong with it when it is (#3475).
    #[test]
    fn a_missing_file_of_any_name_is_said_to_be_missing() {
        let gone = std::env::temp_dir().join(format!("tg-audio-nope-{}", std::process::id()));
        for e in [load(&gone).unwrap_err(), info(&gone).unwrap_err()] {
            assert!(not_found(&e), "{e}");
        }
        std::fs::write(&gone, "x").unwrap();
        for e in [load(&gone).unwrap_err(), info(&gone).unwrap_err()] {
            assert_eq!(e.to_string(), "unsupported audio: file extension ''");
        }
        std::fs::remove_file(&gone).unwrap();
    }

    /// A take folder holding one recording is read as that recording by
    /// every reader, as `analyze` is given one (#2092); one holding
    /// several says to name one or read the take whole, with no talk of
    /// a file extension.
    #[test]
    fn a_take_folder_reads_as_its_one_recording() {
        let dir = std::env::temp_dir().join(format!("tg-audio-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let [(wav, _), (flac, _)] = files(&dir);
        let take = dir.join("take");
        std::fs::create_dir_all(&take).unwrap();
        std::fs::rename(&wav, take.join("a.wav")).unwrap();
        let file = load(&take.join("a.wav")).unwrap();
        let folder = load(&take).unwrap();
        assert_eq!(folder.samples, file.samples);
        assert_eq!(info(&take).unwrap().frames, Some(8000));
        assert_eq!(head(&take, 100).unwrap(), file.samples[..100]);
        std::fs::rename(&flac, take.join("b.flac")).unwrap();
        for e in [
            load(&take).unwrap_err(),
            info(&take).unwrap_err(),
            head(&take, 10).unwrap_err(),
        ] {
            let e = e.to_string();
            assert_eq!(
                e,
                "a take folder of 2 recordings: name one of them, \
                 or read the whole take as a session or a long run"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
