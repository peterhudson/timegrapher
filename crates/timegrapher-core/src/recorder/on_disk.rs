//! A recording folder its program left without finishing it (a crash, a
//! kill, power lost): how much sound it holds, read from the sound
//! itself, and its `session.json` brought up to that (#2412, #2431).
//! While it records, `session.json` follows the sound only every
//! clock line, so after a stop it can say less than the files hold.

use super::*;

/// Seconds of sound the recording folder `dir` holds, from its sound
/// files as Open reads them ([`crate::recording_order::recordings_in`],
/// each WAV to the end of its sound, [`crate::audio::open_wav`]). None
/// when that can't be known: no sound file, one that can't be read, or
/// an hour its `session.json` lists that is not in the folder (kept in
/// its take alone, #2040), so never a length short of the sound.
pub fn sound_on_disk_s(dir: &Path) -> Option<f64> {
    let about = read_record(dir).unwrap_or_default();
    if hours_gone(dir, &about) {
        return None;
    }
    let listed = listed_segments(&about);
    let files = crate::recording_order::recordings_in(dir, &listed).ok()?;
    crate::take_length::of_files(&files)
}

/// What of a recording folder's sound the take it was recording into
/// lacks ([`sound_not_in`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NotIn {
    /// Its last seconds at most: what a crash costs.
    Seconds,
    /// This much, seconds.
    Lacks(f64),
    /// Not known: a sound file in the recording folder can't be read, one
    /// in the take holds less than its header says, or nothing says that
    /// the take there is of this recording.
    Unknown,
}

/// How much of the sound in the recording folder `dir` isn't in `take`,
/// the take it was recording into: over each sound file in `dir`, what it
/// has past the file of the same hour there. A take that couldn't be
/// written for a while (a full drive) can lack far more than its last few
/// seconds (#4032). Lengths tell nothing of a take that doesn't name the
/// same start (#4493).
pub fn sound_not_in(dir: &Path, take: &Path) -> NotIn {
    let started = crate::library::started_utc_in(dir);
    if !started.is_some_and(|s| claim::names_this_take(take, &s)) {
        return NotIn::Unknown;
    }
    let listed = read_record(dir).map_or_else(Vec::new, |a| listed_segments(&a));
    let Ok(files) = crate::recording_order::recordings_in(dir, &listed) else {
        return NotIn::Unknown;
    };
    let mut lacks_s = 0.0;
    for f in files {
        let Some(here_s) = crate::take_length::of_files(std::slice::from_ref(&f)) else {
            return NotIn::Unknown;
        };
        let there = take.join(f.file_name().unwrap_or_default());
        // The same hour there, as its WAV or its FLAC.
        let mut there = ["wav", "flac"].map(|e| there.with_extension(e)).to_vec();
        there.retain(|t| t.is_file());
        // Its header's length says nothing of a file cut short (#4728).
        if there.iter().any(|t| crate::audio::cut_short(t)) {
            return NotIn::Unknown;
        }
        let there_s = there
            .into_iter()
            .filter_map(|t| crate::take_length::of_files(&[t]))
            .fold(0.0, f64::max);
        lacks_s += (here_s - there_s).max(0.0);
    }
    match lacks_s > 2.0 * STREAM_EVERY_S {
        true => NotIn::Lacks(lacks_s),
        false => NotIn::Seconds,
    }
}

/// Whether the take in `take` is another recording than the one in the
/// folder `dir`: each names its start, and they differ (#4493).
pub fn is_another_take(dir: &Path, take: &Path) -> bool {
    let started = crate::library::started_utc_in;
    (started(dir).zip(started(take))).is_some_and(|(here, there)| here != there)
}

/// Bring the `session.json` of the recording folder `dir`, left by a
/// program that stopped, up to the sound it holds: its `duration_s` the
/// sound's length ([`sound_on_disk_s`]), and its `segments` naming every
/// sound file in the folder, an hour begun since its last write
/// included, so the take reads the same length wherever it goes next
/// (Open, Move To…, a watch). Written whole ([`crate::library::write_atomic`]);
/// left as it is while the folder is recorded into ([`in_use`]), or when
/// the length can't be known. Returns the sound's length.
pub fn mend_stopped(dir: &Path) -> io::Result<Option<f64>> {
    let Some(length_s) = sound_on_disk_s(dir) else {
        return Ok(None);
    };
    let Some(mut about) = read_record(dir).filter(|_| !in_use(dir)) else {
        return Ok(Some(length_s));
    };
    let mut segments = listed_segments(&about);
    let files = crate::recording_order::recordings_in(dir, &segments).map_err(io::Error::other)?;
    for f in &files {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        if !segments.iter().any(|s| same_hour(s, &name)) {
            segments.push(name.into_owned());
        }
    }
    let said = about["duration_s"].as_f64();
    if said == Some(length_s) && listed_segments(&about) == segments {
        return Ok(Some(length_s));
    }
    about["duration_s"] = serde_json::json!(length_s);
    about["segments"] = serde_json::json!(segments);
    let text = serde_json::to_string_pretty(&about).map_err(io::Error::other)?;
    crate::library::write_atomic(&dir.join(take::RECORD), text.as_bytes())
        .map_err(io::Error::other)?;
    Ok(Some(length_s))
}

/// How much of its take is gone from before the sound in the recording
/// folder `dir`, seconds: the first hours its `session.json` lists, kept
/// in the take alone (#2040), which has gone since. The times the program
/// kept of it count from the take's start (#4167). None where that can't
/// be known: an hour is gone between two that are here.
pub fn gone_before_s(dir: &Path) -> Option<f64> {
    let Some(about) = read_record(dir) else {
        return Some(0.0);
    };
    let listed = listed_segments(&about);
    // None of them here, its sound goes by other names now.
    let first = listed.iter().position(|s| segment_here(dir, s));
    let first = first.unwrap_or_default();
    if first == 0 && listed.iter().all(|s| !segment_here(dir, s)) {
        return Some(0.0);
    }
    if !listed[first..].iter().all(|s| segment_here(dir, s)) {
        return None;
    }
    hour_start_s(&about, &listed[..=first])
}

/// Where the sound file `name` of the take in `dir` is in the take's sound
/// there, seconds from and to: all of it for the only one, and for one of
/// its hours, its own ([`gone_before_s`]). None where the take doesn't list
/// it.
pub(crate) fn hour_in_take(dir: &Path, name: &str) -> Option<(f64, f64)> {
    let about = read_record(dir).unwrap_or_default();
    let listed = listed_segments(&about);
    if listed.len() < 2 {
        return Some((0.0, f64::INFINITY));
    }
    let i = listed.iter().position(|s| same_hour(s, name))?;
    let gone_s = gone_before_s(dir)?;
    let starts = |i: usize| Some(hour_start_s(&about, &listed[..=i])? - gone_s);
    let to = match i + 1 < listed.len() {
        true => starts(i + 1)?,
        false => f64::INFINITY,
    };
    Some((starts(i)?, to))
}

/// Where the last of `hours`, the first ones `about` (a `session.json`)
/// lists, starts, seconds from the take's start.
fn hour_start_s(about: &serde_json::Value, hours: &[String]) -> Option<f64> {
    let rate = about["sample_rate"].as_u64()?;
    let breaks = || about["breaks"].as_array().into_iter().flatten();
    // Each starts an hour after the one before, or at the pause that
    // closed that one early: the first break in it.
    let start = hours.iter().skip(1).fold(0, |start, name| {
        let paused = breaks().filter(|b| b["segment"] == **name);
        let paused = paused.filter_map(|b| b["frame"].as_u64()).min();
        (start + SEGMENT_S * rate).min(paused.unwrap_or(u64::MAX))
    });
    Some(start as f64 / rate as f64)
}

/// What is said where an hour of a take's sound is gone from before some
/// that is here, so the times kept of what comes after can't be placed.
pub const SOUND_GONE: &str = "Some of its sound is gone, so its positions after that aren't known.";

/// The line, a comment, of a session file whose times count over the sound
/// that was left when they were given, an hour gone from its start or its
/// middle, not from the whole take's start ([`of_sound_left`], #4254).
pub const OF_SOUND_LEFT: &str =
    "# Some of the sound was gone when this was written: its times count over what was left.\n";

/// `text`, a session file whose times were just given to the sound now in
/// `dir`, with [`OF_SOUND_LEFT`] where an hour is gone from before some that
/// is here: at its end, where no edit to a key takes it out.
pub fn of_sound_left(dir: &Path, mut text: String) -> String {
    if sound_gone_at_s(dir).is_some() && !says_of_sound_left(&text) {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(OF_SOUND_LEFT);
    }
    text
}

fn says_of_sound_left(text: &str) -> bool {
    text.lines().any(|l| l == OF_SOUND_LEFT.trim_end())
}

/// To where times counted from the start of the take in `dir` are those of
/// its sound, seconds, where an hour its `session.json` lists is gone from
/// before one that is there: the first such hour's start, 0 for the take's
/// first (#4495). None where none is: one with only its last hours gone, or
/// all of its sound, keeps its times.
pub fn sound_gone_at_s(dir: &Path) -> Option<f64> {
    let about = read_record(dir)?;
    let listed = listed_segments(&about);
    let last = listed.iter().rposition(|s| segment_here(dir, s))?;
    let gone = listed[..last].iter().position(|s| !segment_here(dir, s))?;
    Some(hour_start_s(&about, &listed[..=gone]).unwrap_or(0.0))
}

/// [`sound_gone_at_s`] for the take in `dir` whose session file is `m`,
/// read from `text`: none where its times don't rest on what is gone, as
/// it names one stretch with no time or mask past that (#4496), or was
/// written of the sound left ([`OF_SOUND_LEFT`]), as a crashed take's last
/// part is ([`mend_positions`]).
pub fn placed_to_s(dir: &Path, text: &str, m: &crate::session::Manifest) -> Option<f64> {
    if m.audio == Some(false) || says_of_sound_left(text) {
        return None;
    }
    let to_s = sound_gone_at_s(dir)?;
    let whole = |e: &&crate::session::RecordingEntry| take::names_whole_folder(&e.file);
    let whole: Vec<_> = m.recordings.iter().filter(whole).collect();
    let rests = match whole[..] {
        [] => false,
        [e] => (e.start_s.iter().chain(&e.end_s))
            .chain(e.masked.iter().flatten())
            .any(|t| *t > to_s),
        _ => true,
    };
    rests.then_some(to_s)
}

/// Keep the positions of the session file `m`, read from `text` in `dir`,
/// to the sound they are of ([`placed_to_s`], #4254): one that runs past it
/// ends there, and nothing is read of one after it
/// ([`crate::session::Manifest::sound_gone`]). Every reader that puts a
/// session file's times on its sound does this.
pub fn keep_placed(dir: &Path, text: &str, m: &mut crate::session::Manifest) {
    let Some(to_s) = placed_to_s(dir, text, m) else {
        return;
    };
    m.placed_to_s = Some(to_s);
    let end = |end: Option<f64>| Some(end.unwrap_or(to_s).min(to_s));
    let whole = |file: &str| take::names_whole_folder(file);
    let before = |start: Option<f64>| start.unwrap_or(0.0) < to_s;
    let placed = |e: &&mut crate::session::RecordingEntry| whole(&e.file) && before(e.start_s);
    for e in m.recordings.iter_mut().filter(placed) {
        e.end_s = end(e.end_s);
    }
    let of_whole = |r: &crate::session::RecordedPosition| r.file.as_deref().is_none_or(whole);
    m.recorded.retain(|r| !of_whole(r) || before(r.start_s));
    for r in m.recorded.iter_mut().filter(|r| of_whole(r)) {
        r.end_s = end(r.end_s);
    }
}

/// The first line of the session file kept beside a guided test's sound as
/// it goes (#4155): its times count from the take's start, whatever sound
/// is still here. No session file written of a take opened has it.
pub const SO_FAR: &str = "# A test so far: its times count from the start of the whole take.\n";

/// Bring the session file a guided test kept beside its sound in `dir`
/// ([`SO_FAR`]), left by a program that stopped, to the sound still there:
/// its positions and masks moved back by what is gone before it
/// ([`gone_before_s`]), and its hours since full wind on by as much
/// (#4220), once: it says so then ([`OF_SOUND_LEFT`]). The file goes where
/// none of its positions is left, or where they can't be placed.
pub fn mend_positions(dir: &Path) -> io::Result<()> {
    let file = dir.join(take::MANIFEST);
    let gone_s = gone_before_s(dir);
    if gone_s == Some(0.0) || !file.is_file() {
        return Ok(());
    }
    let text = read_settled(&file)?;
    let Some(so_far) = text.strip_prefix(SO_FAR) else {
        return Ok(());
    };
    let mut m: crate::session::Manifest = toml::from_str(so_far).map_err(io::Error::other)?;
    m.recordings.retain_mut(|e| {
        let Some(gone_s) = gone_s.filter(|g| e.end_s.is_none_or(|to| to > *g)) else {
            return false;
        };
        let back = |t: f64| (t - gone_s).max(0.0);
        e.start_s = e.start_s.map(back);
        e.end_s = e.end_s.map(back);
        e.masked.iter_mut().flatten().for_each(|t| *t = back(*t));
        e.masked.retain(|[from, to]| to > from);
        e.wind_h = crate::steadiness::hours_since_wind(e.wind_h, gone_s / 3600.0)
            .map(crate::full_wind::to_tenth);
        true
    });
    if m.recordings.is_empty() {
        return fs::remove_file(&file);
    }
    let text = of_sound_left(dir, toml::to_string_pretty(&m).map_err(io::Error::other)?);
    crate::library::write_atomic(&file, text.as_bytes()).map_err(io::Error::other)
}

fn read_record(dir: &Path) -> Option<serde_json::Value> {
    let bytes = fs::read(dir.join(take::RECORD)).ok()?;
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .filter(serde_json::Value::is_object)
}

fn listed_segments(about: &serde_json::Value) -> Vec<String> {
    about["segments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_string))
        .collect()
}

/// Whether an hour that the recording folder or take `dir` lists in its
/// `session.json` (`about`, read) isn't in it: kept in a take alone
/// (#2040), which has gone since.
pub fn hours_gone(dir: &Path, about: &serde_json::Value) -> bool {
    listed_segments(about).iter().any(|s| !segment_here(dir, s))
}

/// Whether some of the sound of the take in `dir` is gone: a file its
/// `session.json` lists, the last ones too, where others are there. One with
/// none of them goes by other names now, as in [`gone_before_s`].
pub fn some_sound_gone(dir: &Path) -> bool {
    let about = read_record(dir).unwrap_or_default();
    hours_gone(dir, &about) && listed_segments(&about).iter().any(|s| segment_here(dir, s))
}

/// Whether the hour `name` is in `dir`, as itself or as the FLAC it was
/// kept as.
fn segment_here(dir: &Path, name: &str) -> bool {
    let p = dir.join(name);
    p.is_file() || (crate::flac::is_wav(&p) && crate::flac::flac_path(&p).is_file())
}

/// Whether the listed hour `listed` is the file `name`: itself, or the
/// FLAC its WAV was kept as.
fn same_hour(listed: &str, name: &str) -> bool {
    listed == name || as_flac(listed) == name
}
