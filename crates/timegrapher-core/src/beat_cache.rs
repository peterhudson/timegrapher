//! The beats found in a take's sound, kept between opens so a long take
//! opens again in seconds (#726). The sound stays the source: what is
//! kept is only a copy of what [`crate::stream::analyze_files_peak`]
//! gave, exact to the bit, and is read back only when everything that
//! made it is the same:
//!
//! - the sound files: each one's full path, length, modified time and
//!   [`SPANS`] spans of 64 KiB spread from its start to its end, in order
//!   (#1326: a copy of another take, with the same name, length, time and
//!   start, must not read as this one);
//! - the engine: this build's version and a hash of core's own source
//!   (`build.rs`), so any change to core makes every copy stale, with no
//!   version to bump by hand;
//! - every analysis setting ([`StreamConfig`]);
//! - this file's own layout ([`FORMAT`]).
//!
//! Anything else, a copy that can't be read or doesn't match, is left
//! out and the sound is read again: the worst a copy can do is cost the
//! time it was meant to save. Nothing is kept unless the surface turns it
//! on ([`set_dir`]): the app does, at its start; the command line, the MCP
//! server and the tests read the sound every time. The copies live in the
//! system's cache folder ([`default_dir`]), never beside the take, and
//! deleting that folder only makes the next open slow.
//!
//! A recording still being written keeps no copy, as it may grow. Its
//! beats are held instead ([`Unkept`]), so the take just stopped, read
//! whole at Stop, leaves them for its saved copy's open once that is
//! written, keyed to the copy's own files (#2167).

use crate::amplitude::AmplitudeWindow;
use crate::beats::Beat;
use crate::other_rate::OtherRate;
use crate::stream::{BeatLog, StreamConfig};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, SystemTime};

/// The layout's name and version, first in every copy.
/// Version 2 adds each window's culled sides' edges (#1333); 3, whether
/// the lock-on template was kept (`lock_template_kept`, #1503); 4, each
/// window's sides withheld as too faint to read (#1738); 5, whether its
/// sides disagree and which sides' amplitudes that left out (#1788); 6,
/// whether the rate was only guessed (`rate_guessed`, #2548); 7, each
/// window's sides whose drop was not apart from the sound before it, with
/// their edges (#2641); 8, the stretches heard at another beat rate
/// (`other_rates`, #3450); 9, whether the beats' sound was a watch's at
/// each half second ([`crate::sound_answers`], #3528).
pub const FORMAT: &[u8; 16] = b"timegrapher.bc/9";
/// Bytes in each span of a sound file read into the key.
const HEAD_BYTES: usize = 1 << 16;
/// Spans of each sound file read into the key: the first at its start,
/// the last at its end, the rest evenly between. 1 MiB a file, so a 40 GB
/// take still opens from its copy in seconds.
pub const SPANS: u64 = 16;
/// A take whose newest file changed this recently may still be recording:
/// no copy is kept of it.
const STILL_WRITING: Duration = Duration::from_secs(120);
/// A `.part` untouched this long is from a write that never finished
/// (the app closed or the disk filled between writing and renaming it):
/// [`hold_to`] removes it, as the library clears its stale adds (#1970).
const STALE_PART: Duration = Duration::from_secs(3600);
/// The copies' total size the folder is held to; the least recently used
/// go first.
pub const KEEP_BYTES: u64 = 2 << 30;
/// The environment variable that turns the copies off for the app
/// (any value but empty), for checking that a take reads the same from
/// its sound.
pub const OFF_VAR: &str = "TIMEGRAPHER_NO_BEAT_CACHE";

static DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Keep copies in `dir`, or none.
pub fn set_dir(dir: Option<PathBuf>) {
    *DIR.write().unwrap_or_else(|e| e.into_inner()) = dir;
}

/// Where copies are kept now, if anywhere.
pub fn dir() -> Option<PathBuf> {
    DIR.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The system's cache folder for Timegrapher's beats: never a library or
/// a take's folder, which may be read-only or on another computer.
/// `None` when [`OFF_VAR`] is set or the folder can't be named.
pub fn default_dir() -> Option<PathBuf> {
    if std::env::var_os(OFF_VAR).is_some_and(|v| !v.is_empty()) {
        return None;
    }
    cache_base().map(|b| b.join("beats"))
}

/// The system's cache folder for Timegrapher: the one place every kind of
/// cached file (beats, photo thumbnails) is put under.
pub fn cache_base() -> Option<PathBuf> {
    crate::user_dirs::app_dir(crate::user_dirs::Kind::Cache)
}

/// The key of the beats of `files` read with `cfg`, as a file name; none
/// when a file can't be looked at.
pub fn key(files: &[&Path], cfg: &StreamConfig) -> Option<String> {
    let mut h = Sha256::new();
    h.update(FORMAT);
    h.update(crate::library::ENGINE.as_bytes());
    h.update(format!("{cfg:?}").as_bytes());
    for f in files {
        let meta = fs::metadata(f).ok()?;
        let changed = meta
            .modified()
            .ok()?
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?;
        h.update(std::path::absolute(f).ok()?.as_os_str().as_encoded_bytes());
        h.update([0]);
        h.update(meta.len().to_le_bytes());
        h.update(changed.as_nanos().to_le_bytes());
        held_sound(&mut h, f, meta.len())?;
    }
    let d = h.finalize();
    Some(d.iter().take(16).map(|b| format!("{b:02x}")).collect())
}

/// Feed [`SPANS`] spans of `f`, `len` bytes long, into `h`: the whole
/// file when it is no longer than they are. The one rule for whether a
/// file still holds the same sound, for the copies kept here and the
/// Watches readings ([`crate::library::kept_reading`], #2742).
pub(crate) fn held_sound(h: &mut Sha256, f: &Path, len: u64) -> Option<()> {
    use std::io::{Seek, SeekFrom};
    let mut file = fs::File::open(f).ok()?;
    let span = HEAD_BYTES as u64;
    let mut buf = Vec::with_capacity(HEAD_BYTES);
    if len <= span * SPANS {
        file.read_to_end(&mut buf).ok()?;
        h.update(&buf);
        return Some(());
    }
    for i in 0..SPANS {
        let at = i * (len - span) / (SPANS - 1);
        file.seek(SeekFrom::Start(at)).ok()?;
        buf.clear();
        (&mut file).take(span).read_to_end(&mut buf).ok()?;
        h.update(&buf);
    }
    Some(())
}

/// The beats of `files` read with `cfg`, and the loudest sample's size,
/// as kept in `dir`; none when there is no copy or it can't be read.
pub fn read(dir: &Path, files: &[&Path], cfg: &StreamConfig) -> Option<(BeatLog, f32)> {
    let path = dir.join(key(files, cfg)?);
    let raw = fs::read(&path).ok()?;
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(&raw[..])
        .read_to_end(&mut bytes)
        .ok()?;
    let mut got = decode(&bytes)?;
    // Read for the escapement the key holds (#2313).
    got.0.escapement = cfg.analysis.amplitude.escapement;
    // Used now: last to go when the folder is held to its size.
    let _ = fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|f| f.set_modified(SystemTime::now()));
    Some(got)
}

/// Keep the beats `log` and loudest sample `peak` of `files`, read with
/// `cfg`, in `dir`; then hold the folder to [`KEEP_BYTES`]. Nothing is
/// kept for files still being written. Written to a file of its own and
/// renamed into place, so a reader never sees half of one.
pub fn write(
    dir: &Path,
    files: &[&Path],
    cfg: &StreamConfig,
    log: &BeatLog,
    peak: f32,
) -> io::Result<()> {
    if files.iter().any(|f| recently_changed(f)) {
        return Ok(());
    }
    match key(files, cfg) {
        Some(key) => put(dir, &key, log, peak),
        None => Ok(()),
    }
}

/// Whether `files` are a recording's that is still being written: one
/// in a folder a recorder holds now ([`crate::recorder::in_use`]), as
/// the take just stopped is until it ends. No copy of them is kept, as
/// they may grow; their beats may be held instead ([`Unkept::of`]).
pub fn being_recorded(files: &[&Path]) -> bool {
    files
        .iter()
        .any(|f| f.parent().is_some_and(crate::recorder::in_use))
}

/// The beats found in the sound `paths` read with `cfg`, as an open
/// finds them: from the copy kept in `cache` when it has one that
/// matches, else from the sound, telling `progress` how far through,
/// then kept there, or held ([`keep_or_hold`]); with the loudest
/// sample's size. Named `file` in its errors.
pub(crate) fn sound_log(
    cache: Option<&Path>,
    paths: &[&Path],
    cfg: &StreamConfig,
    file: &str,
    mut progress: impl FnMut(f64, f64),
) -> Result<(BeatLog, f32, Option<Unkept>), String> {
    let mut total_s = 0.0;
    for p in paths {
        let i = crate::audio::info(p).map_err(|err| format!("{}: {err}", p.display()))?;
        total_s += i.frames.unwrap_or(0) as f64 / i.sample_rate as f64;
    }
    if let Some((log, peak)) = cache.and_then(|d| read(d, paths, cfg)) {
        progress(total_s, total_s);
        return Ok((log, peak, None));
    }
    let before = recorded_frames(paths);
    let (log, peak) = crate::stream::analyze_files_peak(paths, cfg, |done_s| {
        progress(done_s, total_s.max(done_s))
    })
    .map_err(|err| format!("{file}: {err}"))?;
    let unkept = keep_or_hold(cache, paths, cfg, (&log, peak), before);
    Ok((log, peak, unkept))
}

/// How much sound `files` hold, taken before they are read, when they
/// are a recording still being written ([`being_recorded`]), which may
/// grow while it is read: for [`keep_or_hold`].
fn recorded_frames(files: &[&Path]) -> Option<Frames> {
    being_recorded(files).then(|| frames(files)).flatten()
}

/// Keep the beats `log` and loudest sample `peak` of `files`, read with
/// `cfg`, in `cache` when there is one ([`write`]); but for a recording
/// still being written, hold them instead, for a saved copy of it to
/// keep (#2167), from what it held `before` ([`recorded_frames`]). A
/// copy that can't be kept only costs the next open its time.
fn keep_or_hold(
    cache: Option<&Path>,
    files: &[&Path],
    cfg: &StreamConfig,
    (log, peak): (&BeatLog, f32),
    before: Option<Frames>,
) -> Option<Unkept> {
    if being_recorded(files) {
        return before.and_then(|b| Unkept::of(files, cfg, (log, peak), b));
    }
    if let Some(d) = cache {
        let _ = write(d, files, cfg, log, peak);
    }
    None
}

/// Beats read from sound files still being written, so [`write`] kept no
/// copy of them ([`being_recorded`]), held with what they were read from
/// (#2167): the take just stopped, read whole before it is saved.
#[derive(Clone, Debug)]
pub struct Unkept {
    cfg: StreamConfig,
    /// The sound read, sample by sample.
    sound: Sound,
    log: BeatLog,
    peak: f32,
}

impl Unkept {
    /// The beats `log` and loudest sample `peak` read with `cfg` from
    /// the sound `files`, which held `before` ([`frames`], taken before
    /// they were read), held with every sample of the files: none unless
    /// `log` read exactly that much sound and the files still hold it,
    /// so nothing written meanwhile is in it.
    pub fn of(
        files: &[&Path],
        cfg: &StreamConfig,
        (log, peak): (&BeatLog, f32),
        before: Frames,
    ) -> Option<Self> {
        if !before.read_whole_by(log) {
            return None;
        }
        let sound = sound(files).filter(|s| s.frames == before)?;
        Some(Unkept {
            cfg: cfg.clone(),
            sound,
            log: log.clone(),
            peak,
        })
    }

    /// Keep these beats in `dir` as the beats of `to`, a saved copy of
    /// the sound they were read from, so its open finds them: only when
    /// `to` decodes to the very samples read, split between as many files
    /// in the same places, at the same rate (it is read whole to check).
    /// `to` is a copy written and closed, so it is kept however recently
    /// it changed. Whether a copy was kept.
    pub fn keep_as(&self, dir: &Path, to: &[&Path]) -> io::Result<bool> {
        if frames(to).as_ref() != Some(&self.sound.frames)
            || sound(to).as_ref() != Some(&self.sound)
        {
            return Ok(false);
        }
        let Some(key) = key(to, &self.cfg) else {
            return Ok(false);
        };
        put(dir, &key, &self.log, self.peak).map(|()| true)
    }
}

/// How much sound some files hold: their sample rate and each one's
/// length in frames, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Frames {
    rate: u32,
    each: Vec<u64>,
}

impl Frames {
    /// Whether `log` read all of this sound, no more and no less.
    fn read_whole_by(&self, log: &BeatLog) -> bool {
        let total: u64 = self.each.iter().sum();
        log.sample_rate == self.rate && log.duration_s == total as f64 / f64::from(self.rate)
    }
}

/// Sound as read: how much of it in each file, and a SHA-256 of every
/// sample as decoded for reading ([`crate::audio::stream`]), file by file.
#[derive(Clone, Debug, PartialEq)]
struct Sound {
    frames: Frames,
    samples: [u8; 32],
}

/// `files` decoded whole, as [`Sound`]; none when one can't be read or
/// has another rate.
fn sound(files: &[&Path]) -> Option<Sound> {
    let mut h = Sha256::new();
    let mut rate = None;
    let mut each = Vec::with_capacity(files.len());
    for f in files {
        let mut n = 0_u64;
        let mut bytes = Vec::new();
        let info = crate::audio::stream(f, 1 << 14, |b| {
            n += b.len() as u64;
            bytes.clear();
            bytes.extend(b.iter().flat_map(|s| s.to_bits().to_le_bytes()));
            h.update(&bytes);
        })
        .ok()?;
        if *rate.get_or_insert(info.sample_rate) != info.sample_rate {
            return None;
        }
        // Where one file ends, so the same samples split otherwise differ.
        h.update(n.to_le_bytes());
        each.push(n);
    }
    let frames = Frames { rate: rate?, each };
    Some(Sound {
        frames,
        samples: h.finalize().into(),
    })
}

/// How much sound `files` hold, from their headers; none when one can't
/// be read, gives no length or has another rate.
pub fn frames(files: &[&Path]) -> Option<Frames> {
    let mut rate = None;
    let mut each = Vec::with_capacity(files.len());
    for f in files {
        let i = crate::audio::info(f).ok()?;
        if *rate.get_or_insert(i.sample_rate) != i.sample_rate {
            return None;
        }
        each.push(i.frames?);
    }
    Some(Frames { rate: rate?, each })
}

/// Keep `log` and `peak` in `dir` under `key`, then hold the folder to
/// [`KEEP_BYTES`].
fn put(dir: &Path, key: &str, log: &BeatLog, peak: f32) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&encode(log, peak))?;
    let bytes = gz.finish()?;
    // Its own name, even for two opens of the same take at once.
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = dir.join(format!("{key}.{}-{n}.part", std::process::id()));
    write_part(&part, |f| f.write_all(&bytes))?;
    crate::recorder::rename_settled(&part, &dir.join(key)).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })?;
    hold_to(dir, KEEP_BYTES);
    Ok(())
}

/// Create `part`, a file of this write's own name (never one already
/// there), and `fill` it; on any error, what was written of it is
/// removed, so a full disk leaves no half copy behind (#2571).
fn write_part(part: &Path, fill: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
    let mut f = fs::File::create_new(part)?;
    let filled = fill(&mut f);
    // Closed first: an open file can't be removed on Windows.
    drop(f);
    if filled.is_err() {
        let _ = fs::remove_file(part);
    }
    filled
}

fn recently_changed(f: &Path) -> bool {
    fs::metadata(f)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_none_or(|age| age < STILL_WRITING)
}

/// Remove the least recently used copies in `dir` until they come to no
/// more than `keep` bytes, and every `.part` left there untouched for
/// [`STALE_PART`] by a write that never finished (#2571).
fn hold_to(dir: &Path, keep: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    let mut kept: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let path = e.path();
            if !m.is_file() {
                return None;
            }
            let changed = m.modified().ok()?;
            match path.extension() {
                None => Some((changed, m.len(), path)),
                Some(x) if x == "part" => {
                    let age = now.duration_since(changed).ok()?;
                    if age >= STALE_PART {
                        let _ = fs::remove_file(&path);
                    }
                    None
                }
                Some(_) => None,
            }
        })
        .collect();
    kept.sort();
    let mut total: u64 = kept.iter().map(|k| k.1).sum();
    for (_, len, path) in kept {
        if total <= keep {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

/// `log` and `peak` as bytes, every field exact.
pub fn encode(log: &BeatLog, peak: f32) -> Vec<u8> {
    let mut o = Vec::with_capacity(32 + log.beats.len() * 20);
    o.extend_from_slice(FORMAT);
    o.extend_from_slice(&log.sample_rate.to_le_bytes());
    o.extend_from_slice(&log.bph.to_le_bytes());
    f64s(&mut o, &[log.duration_s, log.lift_deg]);
    o.extend_from_slice(&peak.to_le_bytes());
    o.extend_from_slice(&(log.clipped_samples as u64).to_le_bytes());
    o.push(u8::from(log.lock_template_kept));
    o.push(u8::from(log.rate_guessed));
    len(&mut o, log.beats.len());
    for b in &log.beats {
        o.extend_from_slice(&b.index.to_le_bytes());
        o.extend_from_slice(&b.time.to_le_bytes());
        o.extend_from_slice(&b.quality.to_le_bytes());
    }
    len(&mut o, log.amplitude_windows.len());
    for w in &log.amplitude_windows {
        f64s(&mut o, &[w.start_s, w.end_s]);
        for v in window_options(w) {
            match v {
                Some(v) => {
                    o.push(1);
                    o.extend_from_slice(&v.to_le_bytes());
                }
                None => o.push(0),
            }
        }
        let [e, d] = w.faint_withheld();
        let x = w.extra();
        let [me, md] = x.sides_moved;
        o.push(
            u8::from(e)
                | u8::from(d) << 1
                | u8::from(me) << 2
                | u8::from(md) << 3
                | u8::from(x.sides_disagree) << 4
                | u8::from(x.side_misread) << 5
                | u8::from(x.under_reach) << 6,
        );
        for h in w.sound_1 {
            o.extend_from_slice(&h.to_le_bytes());
        }
        let apart = w.not_apart();
        let apart = apart
            .iter()
            .flat_map(|e| e.map_or([None; 2], |e| e.map(Some)));
        for d in w.outliers().into_iter().chain(apart) {
            match d {
                Some(d) => {
                    o.push(1);
                    o.extend_from_slice(&d.to_le_bytes());
                }
                None => o.push(0),
            }
        }
    }
    for times in [&log.clipped_beats, &log.jumps, &log.sided, &log.by_count] {
        len(&mut o, times.len());
        f64s(&mut o, times);
    }
    len(&mut o, log.snippets.len());
    for (t, s) in &log.snippets {
        o.extend_from_slice(&t.to_le_bytes());
        len(&mut o, s.len());
        for v in s {
            o.extend_from_slice(&v.to_le_bytes());
        }
    }
    len(&mut o, log.other_rates.len());
    for r in &log.other_rates {
        o.extend(r.bph.to_le_bytes());
        o.extend(r.from_s.to_le_bytes());
        o.extend(r.to_s.to_le_bytes());
    }
    len(&mut o, log.sound_answers.len());
    o.extend(crate::sound_answers::letters(&log.sound_answers));
    o
}

fn window_options(w: &AmplitudeWindow) -> [Option<f64>; 12] {
    let [even, odd] = w.culled();
    let [eu, ed] = even.map_or([None; 2], |e| e.map(Some));
    let [ou, od] = odd.map_or([None; 2], |e| e.map(Some));
    [
        w.even_deg,
        w.odd_deg,
        w.beat_error_ms,
        w.beat_error_unlock_ms,
        w.even_unlock_ms,
        w.odd_unlock_ms,
        w.even_drop_ms,
        w.odd_drop_ms,
        eu,
        ed,
        ou,
        od,
    ]
}

fn len(o: &mut Vec<u8>, n: usize) {
    o.extend_from_slice(&(n as u64).to_le_bytes());
}

fn f64s(o: &mut Vec<u8>, v: &[f64]) {
    for x in v {
        o.extend_from_slice(&x.to_le_bytes());
    }
}

/// Reads bytes in order, never past the end.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        self.take().map(f32::from_le_bytes)
    }
    fn f64(&mut self) -> Option<f64> {
        self.take().map(f64::from_le_bytes)
    }
    fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_le_bytes)
    }
    /// A count of items each at least `each` bytes long, no more than
    /// the bytes left could hold.
    fn len(&mut self, each: usize) -> Option<usize> {
        let n = usize::try_from(u64::from_le_bytes(self.take()?)).ok()?;
        (n <= self.0.len() / each.max(1)).then_some(n)
    }
    fn f64s(&mut self) -> Option<Vec<f64>> {
        let n = self.len(8)?;
        (0..n).map(|_| self.f64()).collect()
    }
}

/// What [`encode`] wrote, or none for anything else.
pub fn decode(bytes: &[u8]) -> Option<(BeatLog, f32)> {
    let mut r = Bytes(bytes);
    if &r.take::<16>()? != FORMAT {
        return None;
    }
    let sample_rate = r.u32()?;
    let bph = r.u32()?;
    let duration_s = r.f64()?;
    let lift_deg = r.f64()?;
    let peak = r.f32()?;
    let clipped_samples = usize::try_from(u64::from_le_bytes(r.take()?)).ok()?;
    let lock_template_kept = match r.take::<1>()? {
        [0] => false,
        [1] => true,
        _ => return None,
    };
    let rate_guessed = match r.take::<1>()? {
        [0] => false,
        [1] => true,
        _ => return None,
    };
    let n = r.len(20)?;
    let beats = (0..n)
        .map(|_| {
            Some(Beat {
                index: r.i64()?,
                time: r.f64()?,
                quality: r.f32()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let n = r.len(24)?;
    let amplitude_windows = (0..n)
        .map(|_| read_window(&mut r))
        .collect::<Option<Vec<_>>>()?;
    let clipped_beats = r.f64s()?;
    let jumps = r.f64s()?;
    let sided = r.f64s()?;
    let by_count = r.f64s()?;
    let n = r.len(16)?;
    let snippets = (0..n)
        .map(|_| {
            let t = r.f64()?;
            let m = r.len(4)?;
            Some((t, (0..m).map(|_| r.f32()).collect::<Option<Vec<_>>>()?))
        })
        .collect::<Option<Vec<_>>>()?;
    let n = r.len(20)?;
    let other_rates = (0..n)
        .map(|_| {
            Some(OtherRate {
                bph: r.u32()?,
                from_s: r.f64()?,
                to_s: r.f64()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let n = r.len(1)?;
    let letters = (0..n).map(|_| r.u8()).collect::<Option<Vec<_>>>()?;
    let sound_answers = crate::sound_answers::from_letters(&letters)?;
    if !r.0.is_empty() {
        return None;
    }
    let log = BeatLog {
        lock_template_kept,
        rate_guessed,
        other_rates,
        sample_rate,
        duration_s,
        bph,
        lift_deg,
        escapement: Default::default(),
        beats,
        amplitude_windows,
        clipped_beats,
        clipped_samples,
        jumps,
        sided,
        by_count,
        snippets,
        sound_answers,
    };
    Some((log, peak))
}

fn read_window(r: &mut Bytes) -> Option<AmplitudeWindow> {
    let start_s = r.f64()?;
    let end_s = r.f64()?;
    let mut v = [None; 12];
    for x in &mut v {
        *x = match r.u8()? {
            0 => None,
            1 => Some(r.f64()?),
            _ => return None,
        };
    }
    let [even_deg, odd_deg, beat_error_ms, beat_error_unlock_ms, even_unlock_ms, odd_unlock_ms, even_drop_ms, odd_drop_ms, eu, ed, ou, od] =
        v;
    let faint = r.u8()?;
    if faint > 127 {
        return None;
    }
    let sound_1 = [r.f32()?, r.f32()?];
    // Each side's outlier amplitude, then each side's not-apart unlock
    // and drop.
    let mut more = [None; 6];
    for d in &mut more {
        *d = match r.u8()? {
            0 => None,
            1 => Some(r.f64()?),
            _ => return None,
        };
    }
    let [o0, o1, au0, ad0, au1, ad1] = more;
    let outliers = [o0, o1];
    let not_apart = [au0.zip(ad0), au1.zip(ad1)].map(|e| e.map(|(u, d)| [u, d]));
    let mut w = AmplitudeWindow {
        start_s,
        end_s,
        even_deg,
        odd_deg,
        beat_error_ms,
        beat_error_unlock_ms,
        even_unlock_ms,
        odd_unlock_ms,
        even_drop_ms,
        odd_drop_ms,
        extra: None,
        sound_1,
    };
    w.edit_extra(|x| {
        x.culled_ms = [
            eu.zip(ed).map(|(u, d)| [u, d]),
            ou.zip(od).map(|(u, d)| [u, d]),
        ];
        x.outlier_deg = outliers;
        x.faint_withheld = [faint & 1 != 0, faint & 2 != 0];
        x.sides_moved = [faint & 4 != 0, faint & 8 != 0];
        x.sides_disagree = faint & 16 != 0;
        x.side_misread = faint & 32 != 0;
        x.under_reach = faint & 64 != 0;
        x.not_apart_ms = not_apart;
    });
    Some(w)
}

#[cfg(test)]
#[path = "beat_cache_tests.rs"]
mod tests;
