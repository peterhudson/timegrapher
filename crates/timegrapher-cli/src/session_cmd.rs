//! `timegrapher session`: a watch measured in several positions, read
//! together into one report (Witschi's multi-position test).

use crate::long::{ResolvedCalibre, ResolvedTrain, Train};
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use timegrapher_core::analysis::AnalysisConfig;
use timegrapher_core::calibre_store::{self, UserCalibres};
use timegrapher_core::calibres;
use timegrapher_core::complication::Stretch;
use timegrapher_core::library::fixed_text;
use timegrapher_core::longrun;
use timegrapher_core::longterm::LongConfig;
use timegrapher_core::periodicity::Wheel;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::session::{
    self, Finding, Manifest, Position, Reading, RecordingEntry, SessionReport,
};
use timegrapher_core::stream::StreamConfig;
use timegrapher_core::{analysis_take, audio, csv, power_reserve, take, test_marks, twostate};

pub use timegrapher_core::take::MANIFEST;

#[path = "session_cycled.rs"]
mod cycled;
#[path = "session_trial.rs"]
mod trial;
pub use trial::PoiseTrial;

pub struct Options {
    pub bph: Option<u32>,
    pub lift: Option<f64>,
    /// A calibre in the table (`calibres`): its beat rate, lift angle and
    /// wheels, where the flags and the session file give none.
    pub calibre: Option<String>,
    pub settle: Option<f64>,
    pub out: Option<PathBuf>,
    pub json: bool,
    pub init: bool,
    pub no_shape: bool,
    pub no_cycles: bool,
    /// `--position-names` (#1994).
    pub position_names: timegrapher_core::position_names::PositionNames,
}

#[derive(Debug)]
pub(crate) struct SessionCalibre {
    train: ResolvedTrain,
    manifest_name: Option<String>,
}

impl Options {
    /// Resolve all names from one catalogue read. Unknown manifest names are labels.
    pub(crate) fn calibre(&self, m: &Manifest) -> Result<SessionCalibre, String> {
        let user = if self.calibre.is_some() || m.calibre.is_some() {
            match calibre_store::default_path() {
                Some(path) => UserCalibres::load(&path)?,
                None => UserCalibres::default(),
            }
        } else {
            UserCalibres::default()
        };
        self.calibre_with(m, &user)
    }

    pub(crate) fn calibre_with(
        &self,
        m: &Manifest,
        user: &UserCalibres,
    ) -> Result<SessionCalibre, String> {
        let inherited = Train {
            calibre: m.calibre.as_deref(),
            escape_teeth: m.escape_teeth,
        }
        .resolve_label_with(user);
        let manifest_name = inherited.calibre.as_ref().map(|c| c.name.clone());
        let train = if self.calibre.is_some() {
            Train {
                calibre: self.calibre.as_deref(),
                escape_teeth: m.escape_teeth,
            }
            .resolve_with(user)
            .map_err(|e| {
                // A name several share is refused with those it names.
                if self
                    .calibre
                    .as_deref()
                    .is_some_and(|n| take::calibre_typed(n, user).is_err())
                {
                    return e;
                }
                // Retain the session command's existing actionable known-name list.
                format!(
                    "{e}; known: {}",
                    calibres::all()
                        .iter()
                        .map(|c| c.calibre.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?
        } else {
            inherited
        };
        Ok(SessionCalibre {
            train,
            manifest_name,
        })
    }

    /// Where the calibre and the values that win over it disagree, with
    /// the value used: the beat rate as `read` with.
    fn calibre_notes(
        &self,
        m: &Manifest,
        selection: &SessionCalibre,
        read: &AnalysisConfig,
    ) -> Vec<String> {
        let Some(c) = selection.train.calibre.as_ref() else {
            return Vec::new();
        };
        let mut notes = Vec::new();
        if self.calibre.is_some() {
            if let Some(other) = selection.manifest_name.as_deref() {
                if other != c.name {
                    notes.push(format!(
                        "the session file names the {}, --calibre the {}; using the {}",
                        other, c.name, c.name
                    ));
                }
            }
        }
        let from = |flag: bool| if flag { "the flag" } else { "the session file" };
        notes.extend(timegrapher_core::set_rate::session_set_aside_text(
            Some(c),
            read.bph,
        ));
        if let Some((b, cb)) = (read.bph)
            .zip(c.bph)
            .filter(|&(b, cb)| b != cb && timegrapher_core::set_rate::in_range(cb))
        {
            // A take kept without its sound is read at the rate it was
            // kept with, whatever is given (#4140).
            notes.push(match self.bph.or(m.bph) == Some(b) {
                true => format!(
                    "the {} beats at {cb} bph, {} says {b}; using {b}",
                    c.name,
                    from(self.bph.is_some())
                ),
                false => format!("the {} beats at {cb} bph; this is read at {b}", c.name),
            });
        }
        // The lift read by core's one rule (#2226): an assumed lift in the
        // session file gives way to the calibre's, so it is no conflict.
        let lift = take::lift_setting(self.lift, Some(m), Some(c));
        if let Some(cl) = c
            .lift_angle_deg
            .filter(|_| lift.from != take::SettingFrom::Calibre)
        {
            let l = lift.lift_deg;
            if (l - cl).abs() > 1e-9 {
                notes.push(format!(
                    "the {}'s lift angle is {cl}°, {} says {l}°; using {l}°",
                    c.name,
                    from(lift.from == take::SettingFrom::Given)
                ));
            }
        }
        if let (Some(t), Some(ct)) = (m.escape_teeth, c.escape_teeth) {
            if t != ct {
                notes.push(format!(
                    "the {}'s escape wheel has {ct} teeth, the session file says {t}; using {t}",
                    c.name
                ));
            }
        }
        notes
    }

    /// What the flags give before the session file.
    fn given(&self) -> take::Given {
        take::Given {
            bph: self.bph,
            lift_deg: self.lift,
        }
    }

    /// Beat rate: the flag, else the session file, else the calibre's;
    /// none means it is measured ([`take::stream_settings`]). Before a
    /// take recorded on Auto is read so: [`stream_config`] gives the rate
    /// read at, which `summary.json` says.
    #[cfg(test)]
    fn bph(&self, m: &Manifest, cal: Option<&ResolvedCalibre>) -> Option<u32> {
        take::stream_settings(m, cal, self.given()).analysis.bph
    }

    /// Lift angle: the flag, else the session file, else the calibre's,
    /// else the default ([`take::stream_settings`]).
    fn lift(&self, m: &Manifest, cal: Option<&ResolvedCalibre>) -> f64 {
        take::stream_settings(m, cal, self.given())
            .analysis
            .amplitude
            .lift_deg
    }
}

/// Recordings named on the command line, or found in a folder: each
/// audio file is one recording, and so is each subfolder of segments.
fn scan(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for p in paths {
        if !p.is_dir() {
            // Not there: said so, not that its name gives no position (#3475).
            fs::metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
            out.push(p.clone());
            continue;
        }
        let mut inner: Vec<PathBuf> = fs::read_dir(p)
            .map_err(|e| format!("{}: {e}", p.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|q| take::is_sound(q) || (q.is_dir() && take::has_sound(q)))
            .collect();
        inner.sort();
        if inner.is_empty() {
            return Err(format!("{}: no recordings found", p.display()));
        }
        out.extend(inner);
    }
    Ok(out)
}

fn rel(p: &Path, base: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// A session file, the folder holding it, and the folder it came from.
pub(crate) fn load_manifest(paths: &[PathBuf]) -> Result<(Manifest, PathBuf), String> {
    let single = match paths {
        [p] => Some(p),
        _ => None,
    };
    let file = single.and_then(|p| {
        if p.is_dir() && p.join(MANIFEST).is_file() {
            Some(p.join(MANIFEST))
        } else if p.extension().is_some_and(|e| e == "toml") {
            Some(p.clone())
        } else {
            None
        }
    });
    if let Some(f) = file {
        let (m, base, _) = load_manifest_file(&f)?;
        return Ok((m, base));
    }
    // No session file: every recording, with its position from its name.
    let base = match single {
        Some(p) if p.is_dir() => p.clone(),
        _ => PathBuf::from("."),
    };
    let files = scan(paths)?;
    let recordings = files
        .iter()
        .map(|f| RecordingEntry {
            file: rel(f, &base),
            ..Default::default()
        })
        .collect();
    Ok((
        Manifest {
            recordings,
            ..Default::default()
        },
        base,
    ))
}

/// Identity is computed from the exact UTF-8 bytes parsed, not a later reread.
pub(crate) fn load_manifest_file(f: &Path) -> Result<(Manifest, PathBuf, String), String> {
    let text = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
    let mut m: Manifest = toml::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
    m.validate_analysis_inputs()
        .map_err(|e| format!("{}: {e}", f.display()))?;
    check_times(&m).map_err(|e| format!("{}: {e}", f.display()))?;
    if m.recordings.is_empty() {
        return Err(format!("{}: no [[recording]] entries", f.display()));
    }
    let base = f
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    timegrapher_core::recorder::keep_placed(&base, &text, &mut m);
    Ok((m, base, crate::archive::sha256_hex(text.as_bytes())))
}

/// Seconds that must be a finite number of at least `min` (or above it,
/// when `above`), checked before any audio is read.
fn check_seconds(name: &str, value: Option<f64>, min: f64, above: bool) -> Result<(), String> {
    match value {
        Some(v) if !v.is_finite() || v < min || (above && v <= min) => Err(format!(
            "{name} is {v}; it must be a number of seconds {} {min}",
            if above { "above" } else { "of at least" }
        )),
        _ => Ok(()),
    }
}

/// The session file's settling and measuring times, its own and each
/// reading's, and each reading's start and end.
fn check_times(m: &Manifest) -> Result<(), String> {
    check_seconds("settle_s", m.settle_s, 0.0, false)?;
    check_seconds("measure_s", m.measure_s, 0.0, true)?;
    for e in &m.recordings {
        let at = |name: &str| format!("{}: {name}", e.file);
        check_seconds(&at("settle_s"), e.settle_s, 0.0, false)?;
        check_seconds(&at("measure_s"), e.measure_s, 0.0, true)?;
        check_seconds(&at("start_s"), e.start_s, 0.0, false)?;
        check_seconds(&at("end_s"), e.end_s, 0.0, true)?;
    }
    Ok(())
}

/// The progress line for one recording, naming its position as every other
/// human line in the session does: "analysing du.flac: Dial Up (DU)" (#2096).
fn analysing_line(file: &str, position: Position, names: PositionNames) -> String {
    format!("analysing {file}: {}", position.label_in(names))
}

pub(crate) fn position_of(e: &RecordingEntry) -> Result<Position, String> {
    match &e.position {
        Some(p) => Position::parse(p).ok_or_else(|| {
            format!(
                "{}: unknown position '{p}' (use {})",
                e.file,
                Position::accepted_names()
            )
        }),
        None => Position::from_file_name(&e.file).ok_or_else(|| {
            format!(
                "{}: no position in the file name; give one in {MANIFEST} (try `timegrapher session --init`)",
                e.file
            )
        }),
    }
}

/// The refusal of `--init` given other than one folder of recordings:
/// `main` gives it for more than one path as a usage error, exit 2, and
/// [`init`] for a path that is not a folder (#2574).
pub const INIT_ONE_FOLDER: &str = "--init takes one folder of recordings";

fn init(paths: &[PathBuf], o: &Options) -> Result<(), String> {
    let dir = match paths {
        [p] if p.is_dir() => p.clone(),
        _ => return Err(INIT_ONE_FOLDER.into()),
    };
    let target = dir.join(MANIFEST);
    if target.exists() {
        return Err(format!("{} already exists", target.display()));
    }
    let mut files = scan(paths)?;
    // In Witschi's order of positions, files with no position last.
    files.sort_by_key(|f| {
        let p = Position::from_file_name(&rel(f, &dir));
        (p.is_none(), p, f.clone())
    });
    let mut t = String::new();
    t.push_str("# Test session for `timegrapher session`. Edit and run:\n");
    t.push_str(&format!("#   timegrapher session {}\n\n", dir.display()));
    t.push_str("watch = \"\"\ncalibre = \"\"\n");
    let selection = o.calibre(&Manifest::default())?;
    let cal = selection.train.calibre.as_ref();
    let aside = timegrapher_core::set_rate::session_set_aside_text(cal, o.bph);
    match &aside {
        // Set aside, the rate is left for the session to hear (Walter on #2321).
        Some(note) => t.push_str(&format!(
            "# {note}. To set a rate, write bph = <the watch's beat rate> here.\n"
        )),
        None => match o
            .bph
            .or(cal.and_then(timegrapher_core::set_rate::calibre_rate))
        {
            Some(bph) => t.push_str(&format!("bph = {bph}\n")),
            // Never a guess: at a wrong rate the watch gets no reading (#3471).
            None => t.push_str(
                "# bph = <the watch's beat rate>  # left out, it is found from the sound (Auto)\n",
            ),
        },
    }
    t.push_str(&format!(
        "lift = {}\n",
        take::lift_setting(o.lift, None, cal).lift_deg
    ));
    t.push_str("# seconds skipped at the start of each recording while the watch settles\n");
    t.push_str(&format!(
        "settle_s = {}\n",
        o.settle.unwrap_or(take::SETTLE_S)
    ));
    t.push_str(
        "# known sound-card error, ppm fast (negative: slow), used where no clock log or USB lines correct\n",
    );
    t.push_str("# card_ppm_fast = 0.0\n");
    for f in &files {
        let name = rel(f, &dir);
        t.push_str("\n[[recording]]\n");
        t.push_str(&format!("file = \"{name}\"\n"));
        match Position::from_file_name(&name) {
            Some(p) => t.push_str(&format!(
                "position = \"{}\"  # {}, guessed from the name\n",
                p.code(),
                p.name()
            )),
            None => t.push_str(&format!(
                "position = \"\"  # {}\n",
                Position::accepted_names()
            )),
        }
        t.push_str(
            "# wind_h = 0  # hours since the watch was fully wound (0 = just wound); left out, the wind is not given: its own state, never fully wound\n",
        );
        if f.is_dir() {
            if let Some(log) = take::clock_log_in(f) {
                t.push_str(&format!("clock = \"{}\"\n", rel(&log, &dir)));
            }
        }
        t.push_str("# date = \"\"\n# notes = \"\"\n");
        t.push_str(
            "# reference = { rate = 0.0, amplitude = 0, beat_error = 0.0, source = \"\", clock = \"own\" }  # clock: \"own\" (the instrument's own time base) or \"sound_card\" (read from this recording)\n",
        );
    }
    fs::write(&target, t).map_err(|e| format!("{}: {e}", target.display()))?;
    if let Some(note) = aside {
        eprintln!("note: {note}");
    }
    println!(
        "Wrote {} with {} recording(s); check the positions, then run it",
        target.display(),
        files.len()
    );
    Ok(())
}

/// Up to `len_s` seconds of audio from `from_s`, across segment files, as
/// the beats are read from it ([`timegrapher_core::stream::heard_span`],
/// #3015): the sound every other reading of the take hears.
fn excerpt(
    files: &[PathBuf],
    from_s: f64,
    len_s: f64,
    usb_whine: timegrapher_core::whine::UsbWhine,
) -> Result<(Vec<f32>, f64), String> {
    let Some(first) = files.first() else {
        return Ok((Vec::new(), 0.0));
    };
    let named = |f: &Path, e: &dyn std::fmt::Display| format!("{}: {e}", f.display());
    // Each file is opened first, so one that can't be is named itself.
    let mut fs = 0.0;
    for f in files {
        let info = audio::info(f).map_err(|e| named(f, &e))?;
        if fs == 0.0 {
            fs = f64::from(info.sample_rate);
        }
    }
    let (a, b) = ((from_s * fs) as usize, ((from_s + len_s) * fs) as usize);
    let paths: Vec<&Path> = files.iter().map(|f| f.as_path()).collect();
    let out = timegrapher_core::stream::heard_span(&paths, (a, b), usb_whine)
        // Read as one recording: an error later on names the take's folder.
        .map_err(|e| named(first.parent().unwrap_or(first), &e))?;
    Ok((out, fs))
}

pub(crate) struct Ctx<'a> {
    pub m: &'a Manifest,
    pub calibre: &'a SessionCalibre,
    pub base: &'a Path,
    pub o: &'a Options,
    pub tty: bool,
    /// No progress lines (the file names stay out of logs).
    pub quiet: bool,
    /// Rates on the sound card's own clock, uncorrected: for setting
    /// beside references read from the same recordings on that clock
    /// ([`session::Reference::same_clock_as`]), as `regress` does.
    pub card_clock: bool,
    /// The USB lines read for this take's entries.
    pub usb: take::UsbOnce,
}

impl<'a> Ctx<'a> {
    /// The context `session` reads the take in `base` in: progress lines
    /// on a terminal unless `quiet`, rates on the take's own clock.
    pub(crate) fn of(
        m: &'a Manifest,
        calibre: &'a SessionCalibre,
        base: &'a Path,
        o: &'a Options,
        quiet: bool,
    ) -> Ctx<'a> {
        Ctx {
            m,
            calibre,
            base,
            o,
            tty: !quiet && std::io::stderr().is_terminal(),
            quiet,
            card_clock: false,
            usb: Default::default(),
        }
    }
}

/// The analysis settings for a session's recordings, and its calibre.
fn stream_config<'a>(c: &Ctx<'a>) -> Result<(StreamConfig, Option<&'a ResolvedCalibre>), String> {
    let cal = c.calibre.train.calibre.as_ref();
    let mut cfg = take::stream_settings(c.m, cal, c.o.given());
    timegrapher_core::set_rate::read_as_recorded(c.base, &mut cfg.analysis);
    Ok((cfg, cal))
}

/// Whether the lift angle came from `--lift`, the session file or
/// the calibre, rather than the default.
fn lift_known(c: &Ctx, cal: Option<&ResolvedCalibre>) -> bool {
    take::stream_settings(c.m, cal, c.o.given())
        .analysis
        .lift_known
}

/// What `session` reads of the sound file `file` when the session file
/// in its folder lists it: each entry naming it, read as `session` reads
/// it ([`read_one`], with `bph`, `lift` and `calibre` as `session`'s own
/// flags and no cycles), and the entries naming it with nothing to read.
/// None when the folder has no session file or it does not list `file`.
/// A session file that cannot be read, or an entry naming `file` that
/// `session` would refuse, gives `session_file` and the `error`, so the
/// file's own reading still stands.
pub(crate) fn take_of(
    file: &Path,
    bph: Option<u32>,
    lift: Option<f64>,
    calibre: Option<String>,
) -> Option<serde_json::Value> {
    let dir = timegrapher_core::take_path::folder(file)?;
    let session_file = dir.join(take::MANIFEST);
    if !session_file.is_file() {
        return None;
    }
    read_take_of(file, &session_file, bph, lift, calibre).unwrap_or_else(|error| {
        Some(serde_json::json!({
            "session_file": session_file,
            "error": error,
        }))
    })
}

/// The session file in `file`'s folder, if it has one, with only its
/// entries naming the file, and the folder they are read from: none when
/// there is no session file or no entry names the file.
pub(crate) fn listing_of(file: &Path) -> Result<Option<(Manifest, PathBuf)>, String> {
    let dir = timegrapher_core::take_path::folder(file).unwrap_or(file);
    let session_file = dir.join(take::MANIFEST);
    if !session_file.is_file() {
        return Ok(None);
    }
    listing_in(file, &session_file)
}

/// The session file `session_file` with only its entries naming `file`,
/// and the folder they are read from; none when no entry names it. Each
/// kept entry is read as in the whole session file: it settles as it does
/// there, and is one of a test's positions where the file lists others
/// ([`Manifest::cut_down`]). The one way a file's entries are taken out
/// of its session file, for `analyze`, `long` and `series` (#4008, #4011).
pub(crate) fn listing_in(
    file: &Path,
    session_file: &Path,
) -> Result<Option<(Manifest, PathBuf)>, String> {
    let (mut m, base, _) = load_manifest_file(session_file)?;
    // An entry names the file as the app and `series` find it: its sound
    // is that file alone, as a path or as a folder (".", a take's own)
    // whose only sound it is (`take_path::lists`, #1573).
    let same = |e: &RecordingEntry| timegrapher_core::take_path::lists(&base, &e.file, file);
    // An entry carrying on the position of the one before it, in another
    // file, settles as session reads it, though that one is not kept here
    // (`take::continues_position`).
    let carried: Vec<bool> = m
        .recordings
        .iter()
        .map(|e| take::continues_position(e, &m))
        .collect();
    // An entry's own settling still comes first.
    for (e, _) in m.recordings.iter_mut().zip(carried).filter(|(_, c)| *c) {
        e.settle_s = e.settle_s.or(Some(0.0));
    }
    m.cut_down = m.lists_several();
    m.recordings.retain(same);
    Ok((!m.recordings.is_empty()).then_some((m, base)))
}

fn read_take_of(
    file: &Path,
    session_file: &Path,
    bph: Option<u32>,
    lift: Option<f64>,
    calibre: Option<String>,
) -> Result<Option<serde_json::Value>, String> {
    let Some((m, base)) = listing_in(file, session_file)? else {
        return Ok(None);
    };
    let o = Options {
        position_names: Default::default(),
        bph,
        lift,
        calibre,
        settle: None,
        out: None,
        json: true,
        init: false,
        no_shape: false,
        no_cycles: true,
    };
    let selection = o.calibre(&m)?;
    let ctx = Ctx {
        m: &m,
        calibre: &selection,
        base: &base,
        o: &o,
        tty: false,
        quiet: true,
        card_clock: false,
        usb: Default::default(),
    };
    for e in &m.recordings {
        position_of(e)?;
    }
    let (readings, left_out, ..) = read_entries(&m, &ctx, |_| {})?;
    Ok(Some(serde_json::json!({
        "session_file": session_file,
        "readings": readings,
        "left_out": left_out,
    })))
}

pub(crate) fn read_one(e: &RecordingEntry, c: &Ctx) -> Result<Reading, String> {
    Ok(read_one_inner(e, c, false)?.0)
}

/// An entry of the session file with nothing to read in its recording,
/// and core's reason ([`take::NoReading`]). It is left out of the
/// readings, and the report says so.
#[derive(Debug, Clone, serde::Serialize)]
pub struct LeftOut {
    pub file: String,
    /// As a reading names it ([`position_of`]): Witschi's code in the
    /// JSON.
    pub position: Option<Position>,
    pub start_s: f64,
    /// Where its stretch ends, seconds into the recording, where the
    /// entry or core's reason gives it; for the line only, not the JSON.
    #[serde(skip)]
    pub end_s: Option<f64>,
    /// Its state of wind, for the text and CSV reports, not the JSON.
    #[serde(skip)]
    pub wind_h: Option<f64>,
    pub why: String,
}

impl LeftOut {
    pub(crate) fn new(e: &RecordingEntry, why: &take::NoReading) -> Self {
        let start_s = e.start_s.unwrap_or(0.0);
        let end_s = e.end_s.or(match why {
            take::NoReading::Unsettled { length_s, .. }
            | take::NoReading::Short { length_s, .. } => Some(start_s + length_s),
            _ => None,
        });
        // The file is named beside the reason, so not again inside it.
        let why = why.to_string();
        let why = why
            .strip_prefix(&format!("{}: ", e.file))
            .unwrap_or(&why)
            .to_string();
        LeftOut {
            file: e.file.clone(),
            position: position_of(e).ok(),
            start_s,
            end_s,
            wind_h: e.wind_h,
            why,
        }
    }

    /// The stretch left out, as the line gives it: "0–13 s"; "to 13 s"
    /// where the entry keeps only its end, its start saved equal to it
    /// ([`take::reads_nothing`]), never "at 13 s" (Hugh 102 on #2159);
    /// "from 0 s" where no end is known.
    fn span(&self) -> String {
        let s = |t: f64| fixed_text(t, 0);
        match self.end_s {
            Some(end) if end == self.start_s => format!("to {} s", s(end)),
            Some(end) => format!("{}\u{2013}{} s", s(self.start_s), s(end)),
            None => format!("from {} s", s(self.start_s)),
        }
    }

    /// The line the summary and the note print: the file, the position,
    /// the stretch ([`Self::span`]) and core's reason. A whole folder's
    /// file, ".", names nothing.
    pub fn text(&self) -> String {
        let file = Some(&self.file).filter(|f| *f != ".");
        format!(
            "{}{}, {}, left out: {}",
            file.map_or(String::new(), |f| format!("{f}, ")),
            self.position
                .map_or("-".to_string(), Position::display_label),
            self.span(),
            self.why
        )
    }
}

/// [`read_one`], or the entry left out when it has nothing to read in its
/// recording ([`take::NoReading`]), so the rest are still read.
/// With the reading, a long take's run ([`long_run_of`]).
fn read_one_or_left_out(e: &RecordingEntry, c: &Ctx) -> Result<Result<ReadRun, LeftOut>, String> {
    if take::reads_nothing(e) {
        return Ok(Err(LeftOut::new(e, &take::NoReading::Nothing)));
    }
    match read_one_inner(e, c, false) {
        Ok((reading, _, run)) => Ok(Ok((reading, run))),
        Err(take::EntryError::NoReading(why)) => Ok(Err(LeftOut::new(e, &why))),
        Err(e) => Err(e.into()),
    }
}

/// Baseline writers request context from this same resolution/analysis pass.
pub(crate) fn read_one_with_context(
    e: &RecordingEntry,
    c: &Ctx,
) -> Result<(Reading, crate::regress_provenance::ReadContext), String> {
    let (reading, context, _) = read_one_inner(e, c, true)?;
    let context = context.ok_or_else(|| "missing baseline provenance context".to_string())?;
    Ok((reading, context))
}

/// Whether the cycle search runs: off by `--no-cycles` or by the session
/// file's own `cycles = false` alike (#1880).
fn cycles_on(o: &Options, m: &Manifest) -> bool {
    !o.no_cycles && m.cycles != Some(false)
}

/// The cycles found in an entry's reading, from its own windows; none for
/// noise, or where the search is off ([`cycles_on`]).
fn cycles_of(c: &Ctx, read: &take::EntryRead) -> Vec<session::Cycle> {
    if !read.measurement.watch_heard || !cycles_on(c.o, c.m) {
        Vec::new()
    } else {
        let lc = LongConfig {
            wheels: c
                .calibre
                .train
                .wheels(read.log.bph)
                .into_iter()
                .chain(c.m.wheels.iter().map(|(name, &period_s)| Wheel {
                    name: name.clone(),
                    period_s,
                }))
                .collect(),
            ..Default::default()
        };
        // The reading's own stretch, cut as the reading is.
        let part = read.measured_part();
        let mut long = longrun::analyse_with_breaks(&part.log, part.clock, &part.breaks, &lc);
        // The cycles the Steadiness pane names (#659).
        timegrapher_core::steadiness::family_long(&part.log, part.clock, &mut long, &lc);
        session::cycles(&long, &lc.wheels)
    }
}

/// Whether a reading `m` is given a beat's shape: not for noise, nor where
/// `--no-shape` or the session file turns it off.
fn shape_wanted(c: &Ctx, m: &session::Measurement) -> bool {
    m.watch_heard && !c.o.no_shape && c.m.shape != Some(false)
}

/// The beat's shape of an entry's reading ([`shape_wanted`]): as measured
/// when a take kept as its analysis was kept, else read from its sound.
fn shape_of(
    e: &RecordingEntry,
    c: &Ctx,
    read: &take::EntryRead,
) -> Result<Option<session::ShapeSummary>, take::EntryError> {
    let shape = if !shape_wanted(c, &read.measurement) {
        None
    } else if let Some(k) = &read.kept {
        // Measured on the sound when the take was kept.
        let i =
            c.m.recordings
                .iter()
                .position(|r| std::ptr::eq(r, e))
                .or_else(|| {
                    c.m.recordings.iter().position(|r| {
                        r.file == e.file
                            && r.start_s == e.start_s
                            && r.end_s == e.end_s
                            && r.position == e.position
                    })
                });
        i.and_then(|i| k.shape_of(i))
            .map(analysis_take::StoredShape::summary_from)
    } else if let Some(at) = analysis_take::shape_stretch(&read.masked, read.settle_s, read.end_s) {
        shape_read(c, &read.files, &read.log, at)?
    } else {
        None
    };
    Ok(shape)
}

/// The beat's shape read from the sound `files` whose beats are `log`, over
/// the `len` seconds from `from`.
fn shape_read(
    c: &Ctx,
    files: &[PathBuf],
    log: &timegrapher_core::stream::BeatLog,
    (from, len): (f64, f64),
) -> Result<Option<session::ShapeSummary>, String> {
    let (x, fs) = excerpt(files, from, len, c.m.usb_whine.unwrap_or_default())?;
    Ok(analysis_take::measure_shape(
        &x,
        fs,
        &log.beats,
        log.bph,
        from,
        log.escapement,
    ))
}

/// The line on stderr as the recording `file` in `position` is read:
/// written over the one before it on a terminal.
fn analysing(c: &Ctx, file: &str, position: Position) {
    let line = analysing_line(file, position, c.o.position_names);
    if c.tty {
        eprint!("\r{line:<70}");
    } else {
        eprintln!("{line}");
    }
}

fn read_one_inner(
    e: &RecordingEntry,
    c: &Ctx,
    capture: bool,
) -> Result<
    (
        Reading,
        Option<crate::regress_provenance::ReadContext>,
        EntryRun,
    ),
    take::EntryError,
> {
    let position = position_of(e)?;
    let (cfg, cal) = stream_config(c)?;
    if !c.quiet {
        analysing(c, &e.file, position);
    }
    // The take opened as every surface opens it.
    let settings = take::EntrySettings {
        stream: cfg.clone(),
        card_clock: c.card_clock,
        settle_s: c.o.settle,
    };
    let read = take::measure_entry(
        c.base,
        c.m,
        e,
        &settings,
        |f| c.usb.read(f),
        |first| take::correction_for(c.m, first, None, None),
    )?;
    if capture && read.kept.is_some() {
        return Err(format!(
            "{}: kept as its analysis alone, with no sound to record provenance for",
            e.file
        )
        .into());
    }
    let cycles = cycles_of(c, &read);
    let shape = shape_of(e, c, &read)?;
    // A take of one entry is read whole here; one of several is read
    // whole once, after all of them ([`whole_take_run`], #1150).
    let run = if c.m.recordings.len() == 1 {
        long_run_of(c, e, &read)
    } else {
        None
    };
    let heard_s = read.log.duration_s;
    let take::EntryRead {
        files,
        log,
        clock,
        clock_text: log_text,
        breaks,
        start_s: start,
        stop_s: stop,
        settle_s: settle,
        end_s: end,
        measurement,
        ..
    } = read;
    let clock_input_sha256 = log_text
        .as_ref()
        .map(|t| crate::archive::sha256_hex(t.as_bytes()));

    let label = if e.start_s.is_some() || e.end_s.is_some() {
        format!(
            "{} ({}–{} s)",
            e.file,
            fixed_text(start, 0),
            fixed_text(stop, 0)
        )
    } else {
        e.file.clone()
    };
    let context = if capture {
        Some(crate::regress_provenance::ReadContext::capture(
            &files,
            c.base,
            &cfg,
            serde_json::json!({
                "selected_start_s": start, "selected_end_s": stop,
                "measured_start_s": settle, "measured_end_s": end,
                "audio_duration_s": log.duration_s, "sample_rate": log.sample_rate,
                "detected_bph": log.bph, "resolved_lift_known": lift_known(c, cal),
                "clock_input": e.clock, "clock_input_sha256": clock_input_sha256,
                "card_ppm": c.m.card_ppm,
                "clock_fit_reported_summary": clock,
                "applied_breaks": breaks,
                "no_shape": c.o.no_shape, "no_cycles": c.o.no_cycles,
            }),
        )?)
    } else {
        None
    };
    Ok((
        Reading {
            bph_set: cfg.analysis.bph,
            bph_set_from: cfg.analysis.bph_from,
            label,
            position,
            wind_h: e.wind_h,
            date: e.date.clone(),
            notes: e.notes.clone(),
            duration_s: stop - start,
            bph: log.bph,
            measurement,
            cycles,
            shape,
            reference: e.reference.clone(),
            run: None,
            complication: Stretch::from_saved(e.complication.as_deref()),
        },
        context,
        (run, heard_s),
    ))
}

/// The run of an entry when it is a take of its own and a long one, and
/// the seconds of sound it holds.
type EntryRun = (Option<power_reserve::Results>, f64);

/// A reading, with its entry's [`EntryRun`].
type ReadRun = (Reading, EntryRun);

/// The run of an entry that is a long take in the session's one position,
/// read as a Power Reserve Test's run, or a test kept in parts whose save
/// never finished (core [`power_reserve::of_take`]), as the app reads it.
fn long_run_of(
    c: &Ctx,
    e: &RecordingEntry,
    read: &take::EntryRead,
) -> Option<power_reserve::Results> {
    power_reserve::of_take(
        Some(&c.base.join(&e.file)),
        &power_reserve::Sound {
            log: &read.log,
            clock: read.clock.as_ref(),
            // Cut at its settling's end, as a take read whole is
            // ([`whole_take_run`]) and as the app cuts the take it opens
            // (#3218).
            breaks: &read.reading_breaks(),
            masked: &read.masked,
        },
        &read.holes(),
        &positions_listed(c),
        read.kept.is_none(),
    )
}

/// Everything the report and `summary.json` show.
#[derive(serde::Serialize)]
pub struct Session<'a> {
    /// Name and version of this layout; bumped when a field changes meaning.
    pub schema: String,
    /// Name, version and platform of the software, as in every `--json`
    /// document (see docs/reference/agent-interface.md).
    pub software: serde_json::Value,
    /// The recordings read and the settings used.
    pub input: serde_json::Value,
    pub watch: Option<&'a str>,
    pub calibre: Option<&'a str>,
    pub owner: Option<&'a str>,
    pub notes: Option<&'a str>,
    /// The first reading's beat rate set or heard, null where it was only
    /// guessed from noise ([`Reading::rate`], #2566).
    pub bph: Option<u32>,
    pub lift_deg: f64,
    /// Whether `lift_deg` came from `--lift`, the session file or the
    /// calibre rather than the default; the text and the HTML report say
    /// so when it did not (the readings carry the caveat too).
    #[serde(skip)]
    pub lift_known: bool,
    /// The names the text and the reports give positions (#1994); the JSON
    /// keeps its codes.
    #[serde(skip)]
    pub names: timegrapher_core::position_names::PositionNames,
    pub readings: Vec<Reading>,
    /// Entries with nothing to read, and why: they are not in `readings`.
    pub left_out: Vec<LeftOut>,
    pub report: SessionReport,
    /// A Power Reserve Test's run, from the folder's `power-reserve.json`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_reserve: Option<timegrapher_core::power_reserve::Results>,
    /// The Dynamic Poise fit of each state of wind with five or more
    /// upright readings ([`timegrapher_core::poise::by_state`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub poise: Vec<timegrapher_core::poise::StateFit>,
    /// The two-amplitude comparison of the fullest and least wound states
    /// of a Dynamic Poise session: whether one heavy spot explains both
    /// ([`timegrapher_core::poise_compare::compare_states`], #2672).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poise_compare: Option<timegrapher_core::poise_compare::Comparison>,
    /// The trial correction of a Dynamic Poise take kept in a Watches
    /// folder after a kept trial: how much more to correct the heavy spot
    /// ([`timegrapher_core::poise_correction::correct`], #2672), or why it
    /// can't be given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poise_trial: Option<PoiseTrial>,
    /// The plain-text reports ([`text_reports`]), each written to its
    /// `file` beside `report.html`.
    pub text_reports: Vec<TextReport>,
    /// The same tables as CSV (core `csv_report`, #2851), each written to
    /// its `file` beside the text report, the file opening with a
    /// byte-order mark that `text` leaves out.
    pub csv_reports: Vec<TextReport>,
}

/// A plain-text report and the file it is written to.
#[derive(Debug, Clone, serde::Serialize)]
pub struct TextReport {
    pub file: &'static str,
    pub text: String,
}

impl Session<'_> {
    /// The lift angle as the text and the HTML report show it, in core's
    /// words ([`timegrapher_core::measure::lift_words`]): "lift angle 52°,
    /// the default" when it is the default rather than one set for the watch.
    pub fn lift_text(&self) -> String {
        timegrapher_core::measure::lift_words(self.lift_deg, self.lift_known)
    }

    /// The beat rate as the text and the HTML report's header show it, in
    /// core's words for the first reading
    /// ([`timegrapher_core::set_rate::header_text`]): on Auto it says so,
    /// never the standard rate alone (#2432).
    pub fn rate_text(&self) -> String {
        self.readings.first().map_or_else(
            || {
                self.bph
                    .map_or_else(|| "Auto".into(), |b| format!("{b} bph"))
            },
            timegrapher_core::set_rate::header_text,
        )
    }

    /// The USB whine filter's words where the take was read through it, as
    /// its settings in `input` say (core `UsbWhine::said`, #3474).
    pub fn whine_said(&self) -> Option<&'static str> {
        use timegrapher_core::whine::UsbWhine;
        let kept = &self.input["settings"]["usb_whine"];
        <UsbWhine as serde::Deserialize>::deserialize(kept)
            .ok()?
            .said()
    }
}

pub fn run(paths: &[PathBuf], o: &Options) -> Result<(), String> {
    // --settle is checked by its flag's parser (#2574).
    if o.init {
        return init(paths, o);
    }
    let (m, base, selection) = open_take(paths, o)?;
    // The files its entries read, in the order they are joined in: never
    // others that lie in the same folder (#3881), and one gone back to
    // only once.
    let named: Vec<PathBuf> = m.recordings.iter().map(|e| base.join(&e.file)).collect();
    if let Ok(mut files) = take::sound_files(&named) {
        let mut seen = std::collections::HashSet::new();
        files.retain(|f| seen.insert(f.clone()));
        crate::long::note_join_order(&files);
    }
    let cal = selection.train.calibre.as_ref();
    let ctx = Ctx::of(&m, &selection, &base, o, false);
    let read_with = stream_config(&ctx)?.0;
    let calibre_notes = o.calibre_notes(&m, &selection, &read_with.analysis);
    for n in &calibre_notes {
        eprintln!("note: {n}");
    }
    let (readings, left_out, long_run) = read_all(&m, &ctx)?;
    if readings.is_empty() {
        // The first reason with it: the MCP server passes on this line alone.
        let why = left_out.first().map(|l| l.why.as_str());
        return Err(take::nothing_to_read(&base.join(take::MANIFEST), why));
    }
    if ctx.tty {
        eprintln!();
    }
    let report = report_of(&readings, &m, take_folder(paths))?;
    let bph = readings.first().and_then(Reading::rate);
    let files: Vec<PathBuf> = m.recordings.iter().map(|e| base.join(&e.file)).collect();
    let settings = serde_json::json!({
        "bph": read_with.analysis.bph,
        "lift_deg": o.lift(&m, cal),
        "calibre": cal.map(|c| c.name.as_str()),
        "calibre_notes": calibre_notes,
        "settle_s": o.settle,
        "shape": !o.no_shape,
        "cycles": cycles_on(o, &m),
        "analysis_only": kept_note(&base, &m),
    });
    let settings = crate::output::with_usb_whine(settings, read_with.analysis.usb_whine);
    let s = Session {
        schema: format!(
            "timegrapher.session/{}",
            crate::output::schema_version("session")
        ),
        software: crate::output::software(),
        input: crate::output::input(&files, settings),
        watch: m.watch.as_deref().filter(|w| !w.is_empty()),
        calibre: m
            .calibre
            .as_deref()
            .filter(|w| !w.is_empty())
            .or(cal.map(|c| c.name.as_str())),
        owner: m.owner.as_deref(),
        notes: m.notes.as_deref(),
        bph,
        lift_deg: o.lift(&m, cal),
        lift_known: lift_known(&ctx, cal),
        names: o.position_names,
        poise: timegrapher_core::poise::by_state(&readings),
        poise_compare: timegrapher_core::poise_compare::compare_states(&readings, None),
        poise_trial: None,
        readings,
        left_out,
        report,
        // A test's kept run, else a long take's read as one.
        power_reserve: match take_folder(paths) {
            Some(folder) => power_reserve_of(&folder)?,
            None => None,
        }
        .or(long_run),
        text_reports: Vec::new(),
        csv_reports: Vec::new(),
    };
    let poise_trial = take_folder(paths).and_then(|folder| trial::of_take(&folder, &s.readings, o));
    // A Complication Test's take is of neither test they are of (#3945).
    let (text_reports, csv_reports) = match s.report.complication {
        Some(_) => (Vec::new(), Vec::new()),
        None => text_reports(&s, &base),
    };
    let s = Session {
        text_reports,
        csv_reports,
        poise_trial,
        ..s
    };
    write_out(&s, o, &base)
}

/// The report over `readings`, as the test that made the take `m` asks:
/// a Complication Test's gives what it found and averages nothing (#3945).
fn report_of(
    readings: &[Reading],
    m: &Manifest,
    folder: Option<PathBuf>,
) -> Result<SessionReport, String> {
    if let Some(test) = timegrapher_core::complication::saved(m) {
        return Ok(session::evaluate_complication(readings, test));
    }
    // Which positions a test was of is the take's own, never of the folder
    // the command was run from.
    let tested = (folder.as_ref())
        .map(|f| take::test_positions(f, m))
        .transpose()?;
    let mut report = match tested.flatten() {
        Some(list) => session::evaluate_test(readings, &list),
        None => session::evaluate(readings),
    };
    report.test_note = folder.and_then(|f| test_note(&f, m)).map(String::from);
    Ok(report)
}

/// Every entry of the session file read: an entry with nothing to read is
/// left out, with a note, and the report lists it.
/// With them, the take's run when it is a long one: a take of one entry
/// from that entry's read ([`long_run_of`]), one of several read whole
/// once ([`whole_take_run`]), as the app opens it (#1150).
fn read_all(m: &Manifest, ctx: &Ctx<'_>) -> Result<ReadAll, String> {
    let (readings, left_out, mut long_run, heard_s) = read_entries(m, ctx, |l| {
        if ctx.tty {
            eprintln!();
        }
        eprintln!("note: {}", l.text());
    })?;
    // No run is that long in less sound: the take is read again only when
    // it could hold one.
    if m.recordings.len() > 1 && heard_s >= power_reserve::LONG_TAKE_S {
        long_run = whole_take_run(ctx)?;
    }
    Ok((readings, left_out, long_run))
}

/// Every entry of the session file read, in its order, as `session`
/// reads its take and the kept tests a trial correction rests on: an
/// entry with nothing to read is left out and passed to `on_left`. A run
/// the stand turned through positions gives a reading for each, whatever
/// the entries its file has for it ([`cycled::read`]). With them, the run
/// of an entry read as a long take, and the seconds heard that could hold
/// one: none of a run turned through positions, which is in no one of them.
pub(crate) fn read_entries(
    m: &Manifest,
    ctx: &Ctx<'_>,
    mut on_left: impl FnMut(&LeftOut),
) -> Result<Entries, String> {
    if let (Some(run), Some(e)) = (take::cycled_run(ctx.base, m)?, m.recordings.last()) {
        let read = cycled::read(e, &run, ctx)?;
        read.1.iter().for_each(on_left);
        return Ok(read);
    }
    let mut readings = Vec::new();
    let mut left_out = Vec::new();
    let mut long_run = None;
    let mut heard_s = 0.0;
    for e in &m.recordings {
        match read_one_or_left_out(e, ctx)? {
            Ok((r, (run, s))) => {
                readings.push(r);
                long_run = long_run.or(run);
                heard_s += s;
            }
            Err(l) => {
                on_left(&l);
                left_out.push(l);
            }
        }
    }
    Ok((readings, left_out, long_run, heard_s))
}

/// [`read_entries`]' readings, entries left out, an entry's long run and
/// the seconds heard.
pub(crate) type Entries = (
    Vec<Reading>,
    Vec<LeftOut>,
    Option<power_reserve::Results>,
    f64,
);

/// The take `paths` name opened as `session` opens it: its session file,
/// its folder and its calibre, every entry's position checked.
pub(crate) fn open_take(
    paths: &[PathBuf],
    o: &Options,
) -> Result<(Manifest, PathBuf, SessionCalibre), String> {
    let (m, base) = load_manifest(paths)?;
    let selection = o.calibre(&m)?;
    for e in &m.recordings {
        position_of(e)?;
    }
    Ok((m, base, selection))
}

/// The run of the take `c` names read whole, once, as its take context
/// (core [`TakeContext`]: every recording end to end, each entry's masks
/// at its recording's offset), when it is a long take in one position
/// ([`power_reserve::of_take`]): a take of several entries is one
/// run however its files are listed, as the app opens a take's folder
/// (#1150), cut where the take's readings are cut. None for a take whose entries name more than one clock log,
/// which core can't read whole.
///
/// [`TakeContext`]: timegrapher_core::take_context::TakeContext
fn whole_take_run(c: &Ctx) -> Result<Option<power_reserve::Results>, String> {
    use timegrapher_core::take_context::{Masks, TakeContext};
    let mut clocks: Vec<&str> =
        c.m.recordings
            .iter()
            .filter_map(|e| e.clock.as_deref())
            .collect();
    clocks.sort_unstable();
    clocks.dedup();
    if clocks.len() > 1 {
        return Ok(None);
    }
    let (cfg, _) = stream_config(c)?;
    let settings = take::EntrySettings {
        stream: cfg,
        card_clock: c.card_clock,
        settle_s: c.o.settle,
    };
    if !c.quiet {
        eprintln!("analysing the take whole for its run");
    }
    let (ctx, log) = TakeContext::open(
        c.base,
        c.m,
        settings,
        Masks::Cut,
        |f: &[PathBuf]| c.usb.read(f),
        |first| take::correction_for(c.m, first, None, None),
        |_, _| {},
    )?;
    // Cut where the take's readings are cut, as the app cuts the take it
    // opens.
    let breaks = ctx.reading_breaks(c.m);
    Ok(power_reserve::of_take(
        Some(c.base),
        &power_reserve::Sound {
            log: &log,
            clock: ctx.clock.as_ref(),
            breaks: &breaks,
            masked: &ctx.masked,
        },
        // Its settlings left out of its hours as a mask is (#1233); the run
        // still starts at its first beat.
        &ctx.holes(c.m),
        &positions_listed(c),
        !ctx.files.is_empty(),
    ))
}

/// The positions the take's entries name, as core names them.
fn positions_listed(c: &Ctx) -> Vec<&'static str> {
    c.m.recordings
        .iter()
        .filter_map(|e| position_of(e).ok())
        .map(Position::common)
        .collect()
}

/// The readings, the entries left out, and a long take's run.
type ReadAll = (Vec<Reading>, Vec<LeftOut>, Option<power_reserve::Results>);

/// The summary, readings and report written to the report folder, and the
/// summary printed (or its JSON with `--json`).
fn write_out(s: &Session, o: &Options, base: &Path) -> Result<(), String> {
    let out = o.out.clone().unwrap_or_else(|| base.join(take::REPORT_DIR));
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    // Held to the last file, so two runs into one folder never mix (#2744).
    let held = timegrapher_core::temp_lock::out_folder(&out)?;
    let w = |name: &str, text: &str| {
        let p = out.join(name);
        fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
    };
    w("summary.json", &json)?;
    w("readings.csv", &csv(s))?;
    w("report.html", &crate::session_report::html(s))?;
    for r in &s.text_reports {
        w(r.file, &r.text)?;
    }
    for r in &s.csv_reports {
        w(r.file, &timegrapher_core::csv_report::file_text(&r.text))?;
    }
    remove_stale_text_reports(&out, &[&s.text_reports[..], &s.csv_reports[..]].concat())?;
    drop(held);
    if o.json {
        println!("{json}");
    } else {
        print_summary(s);
        let report = out.join("report.html");
        println!(
            "Report       {}",
            std::path::absolute(&report).unwrap_or(report).display()
        );
        println!(
            "             One page in English: open it in any web browser, or attach it to an email to send it."
        );
    }
    Ok(())
}

/// The plain-text and CSV reports `session` writes that this run did not,
/// taken out of `out`, so the folder never holds a report `summary.json`
/// doesn't list (#2417). Every other file in it is kept.
fn remove_stale_text_reports(out: &Path, written: &[TextReport]) -> Result<(), String> {
    use timegrapher_core::{csv_report, text_report};
    for name in [
        text_report::POSITIONS_FILE,
        text_report::POISE_FILE,
        csv_report::POSITIONS_FILE,
        csv_report::POISE_FILE,
        csv_report::POWER_RESERVE_FILE,
    ] {
        if written.iter().any(|r| r.file == name) {
            continue;
        }
        let p = out.join(name);
        match fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("{}: {e}", p.display()))
            }
            _ => {}
        }
    }
    Ok(())
}

/// The folder holding the take `paths` name: a session file's, a folder
/// given alone, or the one folder every file given sits in. None when the
/// files are in different folders: a take's sidecars are read only from
/// its own folder, never from wherever the command was run (#1879).
fn take_folder(paths: &[PathBuf]) -> Option<PathBuf> {
    let here = |d: &Path| {
        if d.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            d.to_path_buf()
        }
    };
    if let [p] = paths {
        if p.is_dir() {
            return Some(p.clone());
        }
    }
    let mut folders = paths.iter().map(|p| p.parent().map(here));
    let first = folders.next()??;
    folders.all(|f| f.as_ref() == Some(&first)).then_some(first)
}

/// What to say before the figures of the take in `folder` where its test
/// measured nothing ([`test_marks::TEST_NOTE`]). Marks that can't be read are said,
/// and the take is read all the same.
fn test_note(folder: &Path, m: &Manifest) -> Option<&'static str> {
    match test_marks::none_measured_in(folder, m) {
        Ok(none) => none.then_some(test_marks::TEST_NOTE),
        Err(e) => {
            eprintln!("note: the test's marks weren't read: {e}");
            None
        }
    }
}

/// The Power Reserve Test's results in the session folder `base`, if it
/// holds them, hours kept before they were read over whole rounds read
/// again from the take (core [`power_reserve::read_whole`]); an unreadable
/// file is an error, not left out.
fn power_reserve_of(base: &Path) -> Result<Option<power_reserve::Results>, String> {
    power_reserve::read_whole(base)
        .map_err(|e| format!("{}: {e}", base.join(power_reserve::FILE).display()))
}

/// The plain-text reports the session's readings make (core
/// [`text_report`]), and the same tables as CSV (core `csv_report`,
/// #2851): the Positions Test's where a horizontal position was read or no
/// 45° stop was, the Dynamic Poise test's where a 45° stop was. Each is of
/// the least wound state's readings; the Positions Test's sets them
/// against the fullest state's when there are two. Both say which positions
/// were left out ([`unread_lines`]). A Power Reserve run is a CSV alone, as
/// the app saves it.
fn text_reports(s: &Session, base: &Path) -> (Vec<TextReport>, Vec<TextReport>) {
    use timegrapher_core::csv_report;
    use timegrapher_core::session::Position;
    use timegrapher_core::text_report::{self, Earlier};
    // Core picks the state the report is of, and the one it is set
    // against: wind not given is never pooled with a given state (#1665).
    let (shown, against) = timegrapher_core::session::report_states(&s.readings);
    let readings: Vec<Reading> = shown.into_iter().cloned().collect();
    let full = against.as_ref().map(|(full, hours)| {
        let full: Vec<Reading> = full.iter().map(|r| (*r).clone()).collect();
        (text_report::figures(&full), *hours)
    });
    let earlier = full.as_ref().map(|(figures, hours)| Earlier {
        figures,
        hours: timegrapher_core::reading_text::WindHours::given(0.0, *hours),
        // Both states are of one session, read at its one lift.
        lifts: [Some(s.lift_deg); 2],
        // Recordings given by hand pick nothing: over those of the six.
        picked: (s.report.test_positions.as_deref()).unwrap_or(&Position::ALL),
    });
    let header = text_report::Header {
        watch: s.watch.map(str::to_string),
        date: base
            .file_name()
            .and_then(|n| text_report::take_date(&n.to_string_lossy())),
        calibre: s.calibre.map(str::to_string),
        bph: s.bph,
        lift_angle_deg: s.lift_known.then_some(s.lift_deg),
        names: s.names,
        unread: unread_lines(s, |_| true),
        ..Default::default()
    };
    // The CSV gives the lift read at, as the app's does, known or not.
    let head = csv_report::Head {
        watch: s.watch.unwrap_or_default().to_string(),
        calibre: s.calibre.unwrap_or_default().to_string(),
        bph: s.bph,
        lift_angle_deg: Some(s.lift_deg),
        names: s.names,
        unread: header.unread.clone(),
        ..Default::default()
    };
    let flat = readings.iter().any(|r| r.position.is_horizontal());
    let poise = readings.iter().any(|r| r.position.is_poise_only());
    let (mut text, mut csv) = (Vec::new(), Vec::new());
    // A test not of the six is reported over the positions it was of
    // (#3727); any other take over the six, as the JSON is, each typed
    // angle a row under them (#3062, #4055).
    let tested = s.report.test_positions.as_deref();
    let list = tested.unwrap_or(&Position::ALL);
    let mut rows = list.to_vec();
    for r in readings.iter().filter(|r| r.position.is_typed()) {
        if tested.is_none() && !rows.contains(&r.position) {
            rows.push(r.position);
        }
    }
    if flat || rows != Position::ALL || !poise {
        let figures = text_report::figures(&readings);
        let over = (&rows[..], list);
        let text_of = text_report::positions_listed(&header, &figures, earlier, over, &readings);
        let csv_of = csv_report::positions_listed(&head, &figures, &readings, earlier, over, ',');
        text.push(TextReport {
            file: text_report::POSITIONS_FILE,
            text: text_of,
        });
        csv.push(TextReport {
            file: csv_report::POSITIONS_FILE,
            text: csv_of,
        });
    }
    if poise {
        // Only the positions the test is of.
        let unread = unread_lines(s, |p| p.top_deg().is_some());
        let header = text_report::Header {
            unread: unread.clone(),
            ..header
        };
        let head = csv_report::Head { unread, ..head };
        text.push(TextReport {
            file: text_report::POISE_FILE,
            text: text_report::poise(&header, &readings),
        });
        csv.push(TextReport {
            file: csv_report::POISE_FILE,
            text: csv_report::poise(&head, &readings, &Position::UPRIGHT, ','),
        });
    }
    if let Some(n) = s.report.test_note.as_deref() {
        for r in &mut text {
            // Under its title.
            let note = format!("\n\n{}\n", text_report::wrap(n, ""));
            r.text = r.text.replacen("\n\n", &note, 1);
        }
        for r in &mut csv {
            r.text.insert_str(0, &csv_report::line(&[n.into()], ','));
        }
    }
    if let Some(r) = &s.power_reserve {
        csv.push(TextReport {
            file: csv_report::POWER_RESERVE_FILE,
            text: csv_report::power_reserve(r, s.watch.unwrap_or_default(), ','),
        });
    }
    (text, csv)
}

/// The text and CSV reports' line for each position left out, of those the
/// report is `of`, with no reading in its state of wind (core [`text_report::left_out_line`],
/// #4514), which it names where the take has more than one.
///
/// [`text_report::left_out_line`]: timegrapher_core::text_report::left_out_line
fn unread_lines(
    s: &Session,
    of: impl Fn(timegrapher_core::session::Position) -> bool,
) -> Vec<String> {
    use timegrapher_core::session::in_wind_state;
    let first = s.readings.first().and_then(|r| r.wind_h);
    let winds = (s.readings.iter().map(|r| r.wind_h)).chain(s.left_out.iter().map(|l| l.wind_h));
    let one_state = winds.into_iter().all(|w| in_wind_state(w, first));
    let read = |l: &LeftOut| {
        let same =
            |r: &Reading| Some(r.position) == l.position && in_wind_state(r.wind_h, l.wind_h);
        s.readings.iter().any(same)
    };
    (s.left_out
        .iter()
        .filter(|l| l.position.is_none_or(&of) && !read(l)))
    .map(|l| {
        let label = (l.position).map_or_else(|| l.file.clone(), |p| p.label_in(s.names));
        let label = match one_state {
            true => label,
            false => format!("{label}, {}", wind_state(l.wind_h, None)),
        };
        timegrapher_core::text_report::left_out_line(&label, &l.why)
    })
    .collect()
}

/// For a session file whose take was kept as its analysis alone: the fact,
/// and the software that measured its sound (the beats, windows and beat
/// shape are as that version found them). Null otherwise.
fn kept_note(base: &Path, m: &Manifest) -> serde_json::Value {
    if m.audio != Some(false) {
        return serde_json::Value::Null;
    }
    match fs::read_to_string(base.join(analysis_take::DIR).join(analysis_take::HEADER))
        .ok()
        .and_then(|t| serde_json::from_str::<analysis_take::Header>(&t).ok())
    {
        Some(h) => serde_json::json!({ "note": h.note, "measured_by": h.software }),
        None => serde_json::json!({ "note": analysis_take::NO_SOUND }),
    }
}

pub fn opt(v: Option<f64>, digits: usize) -> String {
    v.filter(|x| x.is_finite())
        .map_or("-".into(), |x| fixed_text(x, digits))
}

pub fn signed(v: Option<f64>, digits: usize) -> String {
    v.filter(|x| x.is_finite()).map_or("-".into(), |x| {
        timegrapher_core::library::signed_text(x, digits)
    })
}

/// A reading's state of wind in words: `wind_h` is hours since the watch
/// was fully wound. A reading without it is "not given", never fully wound;
/// one over a cycled run says the run ([`take::RunRead`]).
pub fn wind(r: &Reading) -> String {
    match (&r.run, r.wind_h) {
        (Some(run), _) => run.text.clone(),
        (None, None) => "not given".into(),
        (None, Some(w)) => timegrapher_core::reading_text::wind_words(w),
    }
}

/// A state of wind in a sentence ("at full wind", "24 h after winding",
/// "wind not given"), or the cycled `run` its readings are over.
fn wind_state(w: Option<f64>, run: Option<&str>) -> String {
    let words = timegrapher_core::reading_text::state_words(w, run);
    if w.is_some_and(|w| w <= 0.0) {
        format!("at {words}")
    } else {
        words
    }
}

/// `readings.csv`. A Complication Test's take has a last column more,
/// which stretch each reading is (#3945).
fn csv(s: &Session) -> String {
    let test = s.report.complication.is_some();
    let mut t = String::from(
        "recording,position,wind_h,measured_s,beats,clean_fraction,calibrated,rate_s_per_day,rate_window_median_s_per_day,amplitude_deg,beat_error_unlock_ms,beat_error_drop_ms,jitter_us,rate_p05,rate_p95,clipped_fraction,ref_rate,ref_amplitude,ref_beat_error",
    );
    t.push_str(if test { ",complication\n" } else { "\n" });
    // An unknown number is an empty field. Each number is emptied on its
    // own, so a dash in a recording's quoted name is kept as it is.
    let num = |v: Option<f64>, digits: usize| match opt(v, digits) {
        d if d == "-" => String::new(),
        x => x,
    };
    for r in &s.readings {
        let m = &r.measurement;
        // The beats of a watch and their clean share, as the JSON gives
        // them (`measure::watch_count`, Norm 148 on #2943).
        let (beats, clean_fraction) = m.watch_counts();
        let rf = r.reference.clone().unwrap_or_default();
        t.push_str(&format!(
            "{},{},{},{:.1},{},{:.3},{},{},{},{},{},{},{},{},{},{:.4},{},{},{}",
            csv::field(&r.label, ','),
            // A typed angle's name holds a comma (#4381).
            csv::field(&r.position.to_string(), ','),
            num(r.wind_h, 1).replace('-', ""),
            m.measured_s(),
            beats,
            clean_fraction,
            m.calibrated,
            num(m.rate_s_per_day, 2),
            num(m.rate_window_median_s_per_day, 2),
            num(m.amplitude_deg, 1),
            num(m.beat_error_unlock_ms.map(f64::abs), 3),
            num(m.beat_error_ms.map(f64::abs), 3),
            num(m.jitter_us, 0),
            num(m.rate_p05, 1),
            num(m.rate_p95, 1),
            m.clipped_fraction,
            num(rf.rate_s_per_day, 1),
            num(rf.amplitude_deg, 0),
            num(rf.beat_error_ms, 2),
        ));
        if test {
            t.push(',');
            t.push_str(r.complication.map_or("", |c| c.saved_name()));
        }
        t.push('\n');
    }
    t
}

fn finding_lines(f: &Finding) {
    println!("  {}", f.title);
    println!("    {}", f.evidence);
}

fn print_summary(s: &Session) {
    print_watch(s);
    if let Some(n) = &s.report.test_note {
        println!("{n}");
    }
    println!();
    print_readings(s);
    print_notes(s);
    print_states(s);
    print_poise(s);
    println!();
    print_findings(&s.report, &s.readings, s.names);
}

/// The Dynamic Poise fit of each state of wind that gives one, and the
/// two-amplitude comparison, as [`poise_lines`] gives them.
fn print_poise(s: &Session) {
    for line in poise_lines(s) {
        println!();
        println!("{line}");
    }
}

/// The printed summary's Dynamic Poise lines: each state's fit, the
/// two-amplitude comparison and the trial correction, with their hours
/// named as `--position-names` chose (#2940).
pub(crate) fn poise_lines(s: &Session) -> Vec<String> {
    let mut lines: Vec<String> = s
        .poise
        .iter()
        .map(|p| {
            format!(
                "Poise {}: {}",
                wind_state(p.wind_h, p.run.as_deref()),
                s.names.poise_text(&p.fit.text)
            )
        })
        .collect();
    if let Some(c) = &s.poise_compare {
        lines.push(format!(
            "Poise at two amplitudes: {}",
            s.names.poise_text(&c.text)
        ));
    }
    if let Some(t) = &s.poise_trial {
        lines.push(format!("Poise trial correction: {}", t.text_in(s.names)));
    }
    lines
}

/// The watch, its beat rate and lift, and the power reserve run.
fn print_watch(s: &Session) {
    let name = match (s.watch, s.calibre) {
        (Some(w), Some(c)) => format!("{w}, calibre {c}"),
        (Some(w), None) => w.to_string(),
        (None, Some(c)) => format!("calibre {c}"),
        (None, None) => String::new(),
    };
    println!(
        "Watch        {}{}, {}",
        if name.is_empty() {
            String::new()
        } else {
            format!("{name}; ")
        },
        s.rate_text(),
        s.lift_text()
    );
    if let Some(said) = s.whine_said() {
        println!("Filter       {said}");
    }
    for line in run_lines(s) {
        println!("{line}");
    }
}

/// The take's Power Reserve run, and what its hours are where that needs
/// saying; nothing for a take with none.
pub(crate) fn run_lines(s: &Session) -> Vec<String> {
    let run = s.power_reserve.iter();
    run.flat_map(|p| [Some(p.sentence(&p.position)), p.hours_words()])
        .flatten()
        .collect()
}

/// The columns a reading's name takes: 21, or a Complication Test's
/// longest with its stretch.
fn name_width(s: &Session) -> usize {
    (s.readings.iter())
        .filter(|r| r.complication.is_some())
        .map(|r| r.name_in(s.names).chars().count())
        .fold(21, usize::max)
}

/// One line for each position's reading, under its heading.
fn print_readings(s: &Session) {
    // As wide as the longest words: a cycled run's, or many hours after winding.
    let w = (s.readings.iter())
        .map(|r| wind(r).chars().count())
        .fold(18, usize::max);
    let name = |r: &Reading| r.name_in(s.names);
    let p = name_width(s);
    println!(
        "{:<p$} {:<w$} {:>7} {:>5} {:>5} {:>5} {:>7} {:>15} {:>6} {:>5} {:>17}  Recording",
        "Position",
        "Wind",
        "Rate",
        "Amp",
        "BE",
        "drop",
        "Jitter",
        "10 s rates",
        "Unlock",
        "Clip",
        "Reference"
    );
    println!(
        "{:<p$} {:<w$} {:>7} {:>5} {:>5} {:>5} {:>7} {:>15} {:>6} {:>5} {:>17}",
        "", "", "s/d", "deg", "ms", "ms", "us", "s/d", "%", "%", "s/d, deg, ms"
    );
    for rd in &s.readings {
        let m = &rd.measurement;
        let rf = rd
            .reference
            .as_ref()
            .map(|f| {
                format!(
                    "{} {} {}",
                    signed(f.rate_s_per_day, 0),
                    opt(f.amplitude_deg, 0),
                    opt(f.beat_error_ms, 1)
                )
            })
            .unwrap_or_default();
        let clock = if m.calibrated { "" } else { " (card clock)" };
        if !m.watch_heard {
            println!(
                "{:<p$} {:<w$} {:<62} {:>17}  {}{clock}",
                name(rd),
                wind(rd),
                session::no_regular_beat_in(m, rd.bph_set),
                rf,
                rd.label,
            );
            continue;
        }
        println!(
            "{:<p$} {:<w$} {:>7} {:>5} {:>5} {:>5} {:>7} {:>15} {:>6} {:>5} {:>17}  {}{clock}",
            name(rd),
            wind(rd),
            signed(m.rate_s_per_day, 1),
            opt(m.amplitude_deg, 0),
            opt(m.beat_error(), 2),
            opt(m.beat_error_ms.map(f64::abs), 2),
            opt(m.jitter_us, 0),
            format!("{}..{}", signed(m.rate_p05, 0), signed(m.rate_p95, 0)),
            opt(m.unlock_coverage.map(|c| 100.0 * c), 0),
            opt(Some(100.0 * m.clipped_fraction), 1),
            rf,
            rd.label,
        );
    }
}

/// Each reading's other watch, left out of its figures: the position and
/// recording, then core's sentence.
pub(crate) fn other_watch_lines(s: &Session) -> Vec<String> {
    use timegrapher_core::measure::Caveat;
    caveat_lines(s, |c| matches!(c, Caveat::OtherRateHeard { .. }))
}

/// Each reading whose watch was heard at another rate than the one set:
/// the position and recording, then core's sentence (#2906).
pub(crate) fn set_rate_lines(s: &Session) -> Vec<String> {
    use timegrapher_core::measure::Caveat;
    caveat_lines(s, |c| matches!(c, Caveat::SetRateDisagrees { .. }))
}

/// What a co-axial's columns are, in core's words (#4226): its amplitudes
/// are estimates; its beat error is never the drop's; and each position
/// and recording with no beat error, and why.
pub(crate) fn coaxial_notes(s: &Session) -> Vec<String> {
    use timegrapher_core::measure::Caveat;
    let heard = s.readings.iter().filter(|r| r.measurement.watch_heard);
    let caveats = || heard.clone().flat_map(|r| &r.measurement.caveats);
    let whole = |c: &&Caveat| matches!(c, Caveat::CoaxialBeatError { why: None });
    let mut lines: Vec<String> = timegrapher_core::measure::coaxial_estimate_note(caveats())
        .map(String::from)
        .into_iter()
        .collect();
    lines.extend(caveats().find(whole).and_then(|c| c.long(None)));
    lines.extend(caveat_lines(s, |c| {
        matches!(c, Caveat::CoaxialBeatError { why: Some(_) })
    }));
    lines
}

/// The `kept` caveats of the readings a watch was heard in, a line each:
/// the position and recording, then core's sentence.
fn caveat_lines(s: &Session, kept: fn(&timegrapher_core::measure::Caveat) -> bool) -> Vec<String> {
    let mut lines = Vec::new();
    for r in s.readings.iter().filter(|r| r.measurement.watch_heard) {
        let caveats = r.measurement.caveats.iter();
        for c in caveats.filter(|c| kept(c)) {
            let (at, said) = (r.name_in(s.names), c.long(None));
            lines.push(format!("{at}, {}: {}", r.label, said.unwrap_or_default()));
        }
    }
    lines
}

/// What was left out, and what the columns and readings mean.
fn print_notes(s: &Session) {
    for l in &s.left_out {
        println!("Left out     {}", l.text());
    }
    for l in other_watch_lines(s) {
        println!("Left out     {l}");
    }
    for l in set_rate_lines(s) {
        println!("Set rate     {l}");
    }
    println!(
        "Unlock is the share of 2 s windows that found the unlock on both sides, on which amplitude and BE rest; Clip is the share of beats with a clipped sample."
    );
    println!(
        "BE is beat error as a size; which beat is longer is not shown, because it depends on the beat the analysis locked on first."
    );
    println!(
        "Readings leave out the settling time at the start of each position, as record's quick check does. That check uses the session file's settle_s (20 s when the file has none, as this summary does) and none of --settle, --bph, --lift, --calibre, a reading's own settle_s, measure_s, start_s, end_s, a clock log, card_ppm_fast or a restart in listening, so a reading that uses one of these can differ from it."
    );
    for l in coaxial_notes(s) {
        println!("{l}");
    }
    if s.readings.iter().any(|r| r.measurement.calibrated) {
        println!("The sound card's clock is corrected in every reading not marked (card clock).");
    }
    if let Some(n) = s.report.run_note {
        println!("{n}");
    }
    if (s.readings.iter()).any(|r| r.wind_h.is_none() && r.run.is_none()) {
        println!(
            "Wind is the hours since the watch was fully wound (wind_h in the session file); readings where it is not given are their own state, never taken as fully wound, and are left out of the isochronism and Ie."
        );
    }
    println!();
}

/// A state of wind's line in the text output: Witschi's characteristic
/// values, then the largest beat error with its ± where its position's
/// figure has one (core [`StateIndices::beat_error_max_words`], #2893).
/// What a test wasn't of is left out (core [`SessionReport::groups_shown`]).
fn state_line(
    report: &SessionReport,
    st: &timegrapher_core::session::StateIndices,
    names: PositionNames,
) -> String {
    let shown = report.groups_shown();
    let w = wind_state(st.wind_h, st.run.as_deref());
    let mut x = format!("X {} s/d", signed(st.x, 1));
    let means = [(shown.horizontal, "H", st.xh), (shown.vertical, "V", st.xv)];
    let means: Vec<String> = (means.into_iter().filter(|m| m.0))
        .map(|(_, name, v)| format!("{name} {}", signed(v, 1)))
        .collect();
    if !means.is_empty() {
        x += &format!(" ({})", means.join(", "));
    }
    let mut parts = vec![x];
    parts.push(format!(
        "D{} {} s/d, {} deg",
        report.d_over(st),
        opt(st.d_rate, 1),
        opt(st.d_amplitude, 0)
    ));
    if shown.six {
        parts.push(format!(
            "DVH {} s/d, {} deg",
            signed(st.dvh_rate, 1),
            signed(st.dvh_amplitude, 0)
        ));
    }
    if shown.di {
        parts.push(format!("Di {} s/d", signed(st.di, 1)));
    }
    let largest = st.beat_error_max_words(names);
    parts.push(format!(
        "largest beat error {}",
        largest.unwrap_or_else(|| "-".into())
    ));
    format!(
        "{:<21} {}",
        w[..1].to_uppercase() + &w[1..],
        parts.join("; ")
    )
}

/// Each reading's states, the wind states, isochronism and Im, Ie.
fn print_states(s: &Session) {
    let r = &s.report;
    let p = name_width(s);
    for rd in s.readings.iter().filter(|r| r.measurement.watch_heard) {
        let m = &rd.measurement;
        println!(
            "States       {:<p$} {}; {}",
            rd.name_in(s.names),
            twostate::describe(&m.amplitude_states, "amplitude"),
            twostate::describe(&m.rate_states, "rate")
        );
    }
    if r.states.is_empty() {
        return;
    }
    println!();
    for st in &r.states {
        println!("{}", state_line(r, st, s.names));
    }
    if let Some(n) = r.six_note {
        println!("{n}");
    }
    for i in &r.isochronism {
        println!(
            "Isochronism  {} {} s/d from {} to {} ({} deg, beat error {} ms)",
            i.position.label_in(s.names),
            signed(Some(i.rate_change), 1),
            wind_state(Some(i.from_wind_h), None).trim_start_matches("at "),
            wind_state(Some(i.to_wind_h), None).trim_start_matches("at "),
            signed(i.amplitude_change, 0),
            signed(i.beat_error_change, 2)
        );
    }
    if r.im.is_some() || r.ie.is_some() {
        println!(
            "Im {} s/d, Im* {} s/d, Ie {} s/d",
            signed(r.im, 1),
            signed(r.im_all, 1),
            opt(r.ie, 1)
        );
    }
}

fn print_findings(r: &SessionReport, readings: &[Reading], names: PositionNames) {
    if r.findings.is_empty() {
        println!("Findings     none");
    } else {
        println!("Findings");
        for f in &r.findings {
            finding_lines(&f.named_in(readings, names));
        }
        // Why a cycle is sized in ms, once, not on every line (Norm on #2100).
        if let Some(note) = timegrapher_core::session::timing_swing_note(readings) {
            println!("  {note}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state line gives the largest beat error with its position's ±,
    /// rounded up as core writes it, and the figure alone where that
    /// position has none (Vernon 211 on #2995, #2893).
    #[test]
    fn the_state_line_gives_the_largests_pm() {
        use timegrapher_core::session::{sourced_indices, BeatErrorSource::Unlock, FigureSes};
        let row = |p, be, se| {
            let ses = FigureSes {
                beat_error: se,
                ..FigureSes::NONE
            };
            (p, Some(1.0), Some(280.0), Some(be), Some(Unlock), ses)
        };
        let line = |se| {
            let st = sourced_indices(
                Some(0.0),
                &[
                    row(Position::CH, 0.2, Some(0.01)),
                    row(Position::H6, 0.7, se),
                ],
            );
            state_line(&session::evaluate(&[]), &st, PositionNames::Crown)
        };
        let with = line(Some(0.031));
        assert!(
            with.ends_with("; largest beat error 0.70 ± 0.04 ms in Crown Left (CL, 6H)"),
            "{with}"
        );
        let bare = line(None);
        assert!(
            bare.ends_with("; largest beat error 0.70 ms in Crown Left (CL, 6H)"),
            "{bare}"
        );
    }

    /// The progress line names the position in words with its common
    /// code, as the report's table does, never a Witschi code alone (#2096).
    #[test]
    fn the_progress_line_names_the_position_as_the_table_does() {
        assert_eq!(
            analysing_line("du.flac", Position::CH, PositionNames::Crown),
            "analysing du.flac: Dial Up (DU)"
        );
        assert_eq!(
            analysing_line("cu.flac", Position::H3, PositionNames::Crown),
            "analysing cu.flac: Crown Up (CU, 3H)"
        );
        assert_eq!(
            analysing_line("cu.flac", Position::H3, PositionNames::HourDown),
            "analysing cu.flac: 9 Down"
        );
        for p in Position::TEN {
            assert!(analysing_line("x", p, PositionNames::Crown).ends_with(&p.display_label()));
        }
    }

    /// `analyze FILE` reads a file's entry over the stretch `session`
    /// reads it over: one carrying on the position of the file before it
    /// settles no more, and one with its own settling keeps it (#1145).
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "a test checking session's reading against core's own window"
    )]
    fn a_files_entry_alone_settles_as_in_the_whole_session_file() {
        let dir = std::env::temp_dir().join(format!("tg-listing-settle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let audio = timegrapher_core::audio::Audio {
            sample_rate: 100,
            samples: vec![0.0; 6000],
        };
        for f in ["a.wav", "b.wav", "g.wav"] {
            timegrapher_core::audio::write_wav(&dir.join(f), &audio).unwrap();
        }
        let text = "[[recording]]\nfile = 'a.wav'\nposition = 'DU'\n\n\
                    [[recording]]\nfile = 'b.wav'\nposition = 'DU'\n\n\
                    [[recording]]\nfile = 'g.wav'\nposition = 'DU'\nsettle_s = 40.0\n";
        let session_file = dir.join(take::MANIFEST);
        fs::write(&session_file, text).unwrap();
        let whole: Manifest = toml::from_str(text).unwrap();
        let from = |e: &RecordingEntry, m: &Manifest| {
            take::reading_window(e, m, None, 60.0).unwrap().from_s
        };
        let mut read = Vec::new();
        for (i, f) in ["a.wav", "b.wav", "g.wav"].iter().enumerate() {
            let (alone, _) = listing_in(&dir.join(f), &session_file).unwrap().unwrap();
            let e = &alone.recordings[0];
            assert_eq!(from(e, &alone), from(&whole.recordings[i], &whole), "{f}");
            read.push(from(e, &alone));
        }
        assert_eq!(read, [take::SETTLE_S, 0.0, 40.0]);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn options(bph: Option<u32>, lift: Option<f64>, calibre: Option<&str>) -> Options {
        Options {
            position_names: Default::default(),
            bph,
            lift,
            calibre: calibre.map(String::from),
            settle: None,
            out: None,
            json: false,
            init: false,
            no_shape: false,
            no_cycles: false,
        }
    }

    #[test]
    fn a_defaulted_lift_angle_is_unknown() {
        let base = Path::new(".");
        let known = |o: &Options, m: &Manifest| {
            let selection = o.calibre(m).unwrap();
            let cal = selection.train.calibre.as_ref();
            let c = Ctx {
                m,
                calibre: &selection,
                base,
                o,
                tty: false,
                quiet: true,
                card_clock: false,
                usb: Default::default(),
            };
            lift_known(&c, cal)
        };
        let none = Manifest::default();
        assert!(!known(&options(None, None, None), &none));
        assert!(known(&options(None, Some(50.0), None), &none));
        assert!(known(&options(None, None, Some("Unitas 6497-2")), &none));
        let file: Manifest = toml::from_str("lift = 50\n").unwrap();
        assert!(known(&options(None, None, None), &file));
        // A calibre the table does not know leaves the lift angle unknown.
        let label: Manifest = toml::from_str("calibre = \"Bespoke 9999\"\n").unwrap();
        assert!(!known(&options(None, None, None), &label));
    }

    #[test]
    fn persisted_lift_context_follows_the_winning_value() {
        let base = Path::new(".");
        for (text, flag, expected) in [
            ("lift = 52\nlift_known = false", None, false),
            ("lift = 52\nlift_known = true", None, true),
            ("lift = 49\nlift_known = false", None, false),
            ("lift = 52\nlift_known = false", Some(52.0), true),
            ("lift = 52", None, false), // An older file's default: assumed (#685).
            ("lift = 49", None, true),  // Any other value was supplied.
            ("lift_known = true", None, false), // No accompanying value.
            (
                "calibre = \"Unitas 6497-2\"\nlift_known = false",
                None,
                true,
            ),
            ("calibre = \"Bespoke 9999\"", None, false),
        ] {
            let m: Manifest = toml::from_str(text).unwrap();
            let o = options(None, flag, None);
            let selection = o.calibre(&m).unwrap();
            let c = Ctx {
                m: &m,
                calibre: &selection,
                base,
                o: &o,
                tty: false,
                quiet: true,
                card_clock: false,
                usb: Default::default(),
            };
            let (cfg, cal) = stream_config(&c).unwrap();
            assert_eq!(lift_known(&c, cal), expected, "{text}, {flag:?}");
            assert_eq!(cfg.analysis.lift_known, expected);
            let encoded = toml::to_string(&m).unwrap();
            let again: Manifest = toml::from_str(&encoded).unwrap();
            assert_eq!(again.lift, m.lift);
            assert_eq!(again.lift_known, m.lift_known);
        }
    }

    #[test]
    fn calibre_fills_what_the_flags_and_session_file_leave_out() {
        let none = Manifest::default();
        let o = options(None, None, Some("Unitas 6497-2"));
        let selection = o.calibre(&none).unwrap();
        let cal = selection.train.calibre.as_ref();
        assert_eq!(o.bph(&none, cal), Some(21600));
        assert_eq!(o.lift(&none, cal), 44.0);
        // The session file wins over the calibre, and a flag over both.
        let file: Manifest = toml::from_str("bph = 18000\nlift = 50\n").unwrap();
        assert_eq!(o.bph(&file, cal), Some(18000));
        assert_eq!(o.lift(&file, cal), 50.0);
        let o = options(Some(28800), Some(53.0), Some("Unitas 6497-2"));
        assert_eq!(o.bph(&file, cal), Some(28800));
        assert_eq!(o.lift(&file, cal), 53.0);
        // No calibre: measured beat rate and 52 degrees, as before.
        let o = options(None, None, None);
        assert_eq!(o.bph(&none, None), None);
        assert_eq!(o.lift(&none, None), 52.0);
        // An unknown name lists the known ones.
        let e = options(None, None, Some("no such calibre"))
            .calibre(&Manifest::default())
            .unwrap_err();
        assert!(e.contains("Unitas 6497-2"), "{e}");
    }

    #[test]
    fn the_session_files_calibre_line_counts_when_the_table_knows_it() {
        let o = options(None, None, None);
        let m: Manifest = toml::from_str("calibre = \"2824-2\"\n").unwrap();
        let selection = o.calibre(&m).unwrap();
        let cal = selection.train.calibre.as_ref();
        assert_eq!(cal.map(|c| c.name.as_str()), Some("ETA 2824-2"));
        assert_eq!(o.bph(&m, cal), Some(28800));
        assert_eq!(o.lift(&m, cal), 50.0);
        assert!(notes_of(&m, &selection, &o).is_empty());
        // A name the table does not know is only a label.
        let m: Manifest = toml::from_str("calibre = \"Bespoke 9999\"\n").unwrap();
        assert!(o.calibre(&m).unwrap().train.calibre.is_none());
        // --calibre wins over the line, and explicit values over both, with
        // a note for each disagreement.
        let m: Manifest =
            toml::from_str("calibre = \"2824-2\"\nbph = 21600\nlift = 52\nescape_teeth = 15\n")
                .unwrap();
        let selection = o.calibre(&m).unwrap();
        let cal = selection.train.calibre.as_ref();
        assert_eq!(o.bph(&m, cal), Some(21600));
        assert_eq!(o.lift(&m, cal), 52.0);
        assert_eq!(
            notes_of(&m, &selection, &o).len(),
            3,
            "{:?}",
            notes_of(&m, &selection, &o)
        );
        let o = options(None, Some(55.0), Some("Rolex 3235"));
        let selection = o.calibre(&m).unwrap();
        let cal = selection.train.calibre.as_ref();
        assert_eq!(cal.map(|c| c.name.as_str()), Some("Rolex 3235"));
        assert_eq!(o.lift(&m, cal), 55.0);
        let notes = notes_of(&m, &selection, &o);
        assert!(notes[0].contains("ETA 2824-2"), "{notes:?}");
        assert_eq!(notes.len(), 3, "{notes:?}");
    }

    /// A session file's assumed lift gives way to its calibre's, with no
    /// note of a disagreement; one it was given stands (#2226).
    #[test]
    fn a_calibres_lift_outranks_a_session_files_assumed_one() {
        let o = options(None, None, None);
        let assumed: Manifest =
            toml::from_str("calibre = \"Unitas 6497-2\"\nlift = 52\nlift_known = false\n").unwrap();
        let selection = o.calibre(&assumed).unwrap();
        let a = analysis_of(&assumed, &selection, &o);
        assert_eq!((a.amplitude.lift_deg, a.lift_known), (44.0, true));
        assert!(notes_of(&assumed, &selection, &o).is_empty());
        let given: Manifest =
            toml::from_str("calibre = \"Unitas 6497-2\"\nlift = 52\nlift_known = true\n").unwrap();
        let selection = o.calibre(&given).unwrap();
        let a = analysis_of(&given, &selection, &o);
        assert_eq!((a.amplitude.lift_deg, a.lift_known), (52.0, true));
        let notes = notes_of(&given, &selection, &o);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("the session file says 52°"), "{notes:?}");
    }

    /// The user catalogue the custom-calibre tests read: a custom calibre
    /// with an alias and a wheel, and a wheel override for a shipped one.
    fn custom_user() -> UserCalibres {
        serde_json::from_value(serde_json::json!({
            "schema": calibre_store::SCHEMA,
            "custom":[{"name":"Bench 44","aliases":["Workshop-A"],"bph":21600,"lift_angle_deg":44.0,"escape_teeth":20,"wheels":[{"name":"third wheel","period_s":123.0}]}],
            "wheels":[{"calibre":"Rolex 3235","name":"third wheel","period_s":241.0}],
        })).unwrap()
    }

    /// The notes of a session file read with [`analysis_of`]'s settings.
    fn notes_of(m: &Manifest, calibre: &SessionCalibre, o: &Options) -> Vec<String> {
        o.calibre_notes(m, calibre, &analysis_of(m, calibre, o))
    }

    /// The analysis settings a session file reads with under these options.
    fn analysis_of(m: &Manifest, calibre: &SessionCalibre, o: &Options) -> AnalysisConfig {
        let ctx = Ctx {
            m,
            calibre,
            base: Path::new("."),
            o,
            tty: false,
            quiet: true,
            card_clock: false,
            usb: Default::default(),
        };
        stream_config(&ctx).unwrap().0.analysis
    }

    #[test]
    fn custom_session_catalogue_preserves_value_context_precedence() {
        let user = custom_user();
        for (text, flag_bph, flag_lift, expected) in [
            (
                "calibre = \"Workshop-A\"",
                None,
                None,
                (Some(21600), 44.0, true),
            ),
            (
                // An assumed lift gives way to the calibre's (#2226).
                "calibre = \"Workshop-A\"\nbph = 18000\nlift = 52\nlift_known = false",
                None,
                None,
                (Some(18000), 44.0, true),
            ),
            (
                "calibre = \"Workshop-A\"\nbph = 18000\nlift = 52\nlift_known = false",
                Some(28800),
                Some(52.0),
                (Some(28800), 52.0, true),
            ),
            (
                "calibre = \"Unknown label\"\nlift_known = true",
                None,
                None,
                (None, 52.0, false),
            ),
        ] {
            let m: Manifest = toml::from_str(text).unwrap();
            let o = options(flag_bph, flag_lift, None);
            let selection = o.calibre_with(&m, &user).unwrap();
            let a = analysis_of(&m, &selection, &o);
            assert_eq!((a.bph, a.amplitude.lift_deg, a.lift_known), expected);
        }
    }

    #[test]
    fn custom_session_catalogue_is_a_snapshot() {
        let mut user = custom_user();
        let m: Manifest = toml::from_str("calibre = \"Workshop-A\"").unwrap();
        let o = options(None, None, None);
        let selected = o.calibre_with(&m, &user).unwrap();
        assert_eq!(selected.train.calibre.as_ref().unwrap().name, "Bench 44");
        assert!(selected
            .train
            .wheels(21600)
            .iter()
            .any(|w| w.name == "third wheel" && w.period_s == 123.0));
        user.custom[0].lift_angle_deg = Some(60.0);
        user.custom[0].wheels[0].period_s = 999.0;
        assert_eq!(analysis_of(&m, &selected, &o).amplitude.lift_deg, 44.0);
        assert!(selected
            .train
            .wheels(21600)
            .iter()
            .any(|w| w.period_s == 123.0));
        assert!(options(None, None, Some("Unknown explicit"))
            .calibre_with(&m, &user)
            .is_err());
    }

    /// A calibre whose row gives no escape wheel names none, unless the
    /// session file gives the teeth (#3493).
    #[test]
    fn a_calibre_without_escape_teeth_names_no_escape_wheel() {
        let o = options(None, None, None);
        for (text, turns) in [
            ("calibre = \"Omega 8500\"", None),
            ("calibre = \"Omega 8500\"\nescape_teeth = 20", Some(5.0)),
        ] {
            let m: Manifest = toml::from_str(text).unwrap();
            let selected = o.calibre_with(&m, &UserCalibres::default()).unwrap();
            let escape = selected
                .train
                .wheels(28800)
                .into_iter()
                .find(|w| w.name == "escape wheel");
            assert_eq!(escape.map(|w| w.period_s), turns, "{text}");
        }
    }

    #[test]
    fn a_shipped_calibres_wheel_override_is_read_unless_the_catalogue_is_empty() {
        let user = custom_user();
        let o = options(None, None, None);
        let shipped: Manifest = toml::from_str("calibre = \"Rolex 3235\"").unwrap();
        let selected = o.calibre_with(&shipped, &user).unwrap();
        assert!(selected
            .train
            .wheels(28800)
            .iter()
            .any(|w| w.name == "third wheel" && w.period_s == 241.0));
        let corpus = o.calibre_with(&shipped, &UserCalibres::default()).unwrap();
        assert!(
            !corpus
                .train
                .wheels(28800)
                .iter()
                .any(|w| w.name == "third wheel" && w.period_s == 241.0),
            "regression adapter's explicit empty catalogue ignores ambient overrides"
        );
    }

    #[test]
    fn consumed_manifest_toml_validation_keeps_aliases_legacy_fields_and_context() {
        for (text, field) in [
            ("bph=0", "bph"),
            ("lift=nan", "lift"),
            ("lift_angle=0", "lift"),
            ("escape_teeth=0", "escape_teeth"),
            ("card_ppm_fast=1000000", "card_ppm_fast"),
        ] {
            let m: Manifest = toml::from_str(text).unwrap();
            assert!(m
                .validate_analysis_inputs()
                .unwrap_err()
                .starts_with(&format!("{field}:")));
        }
        let text="calibre=\"Unknown label\"\nlift_angle=52\nlift_known=false\ncard_ppm_fast=0\ntolerance=\"old\"\n[limits]\nrate=99\n";
        let m: Manifest = toml::from_str(text).unwrap();
        m.validate_analysis_inputs().unwrap();
        assert_eq!(m.lift, Some(52.0));
        assert_eq!(m.lift_known, Some(false));
        assert_eq!(m.calibre.as_deref(), Some("Unknown label"));
        assert_eq!(m.card_ppm, Some(0.0));
        let encoded = toml::to_string(&m).unwrap();
        let again: Manifest = toml::from_str(&encoded).unwrap();
        again.validate_analysis_inputs().unwrap();
        assert_eq!(again.lift_known, m.lift_known);
        assert!(toml::from_str::<Manifest>("no_such_key=1").is_err());
    }

    #[test]
    fn a_session_file_with_impossible_times_is_refused_before_any_audio() {
        let dir = std::env::temp_dir().join(format!("tg-times-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join(MANIFEST);
        for (text, field) in [
            ("settle_s = 0\nmeasure_s = -20\n", "measure_s"),
            ("settle_s = -20\nmeasure_s = 1\n", "settle_s"),
            ("measure_s = 0\n", "measure_s"),
            ("settle_s = nan\n", "settle_s"),
            (
                "[[recording]]\nfile = \"a.wav\"\nstart_s = nan\n",
                "a.wav: start_s",
            ),
            (
                "[[recording]]\nfile = \"a.wav\"\nstart_s = -1\n",
                "a.wav: start_s",
            ),
            (
                "[[recording]]\nfile = \"a.wav\"\nend_s = 0\n",
                "a.wav: end_s",
            ),
            (
                "[[recording]]\nfile = \"a.wav\"\nsettle_s = inf\n",
                "a.wav: settle_s",
            ),
            (
                "[[recording]]\nfile = \"a.wav\"\nmeasure_s = -5\n",
                "a.wav: measure_s",
            ),
        ] {
            let text = if text.contains("[[recording]]") {
                text.to_string()
            } else {
                format!("{text}[[recording]]\nfile = \"a.wav\"\n")
            };
            fs::write(&f, &text).unwrap();
            let err = load_manifest_file(&f).unwrap_err();
            assert!(err.contains(&format!("{field} is")), "{text}: {err}");
        }
        fs::write(
            &f,
            "settle_s = 0\nmeasure_s = 10\n[[recording]]\nfile = \"a.wav\"\nstart_s = 0\nend_s = 60\n",
        )
        .unwrap();
        load_manifest_file(&f).unwrap();
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn one_take_lists_each_position_by_time() {
        let m: Manifest = toml::from_str(
            r#"
            [[recording]]
            file = "take"
            position = "DU"
            end_s = 600

            [[recording]]
            file = "take"
            position = "CD"
            start_s = 600
            end_s = 1200

            [[recording]]
            file = "take"
            position = "CL"
            start_s = 1200
            "#,
        )
        .unwrap();
        let spans: Vec<_> = m
            .recordings
            .iter()
            .map(|e| take::span_of(e, 1500.0).unwrap())
            .collect();
        assert_eq!(spans, [(0.0, 600.0), (600.0, 1200.0), (1200.0, 1500.0)]);
    }

    #[test]
    fn a_session_file_with_a_tolerance_and_limits_still_reads() {
        // Written by `session --init` before schema /2; both are ignored.
        let m: Manifest = toml::from_str(
            "tolerance = \"mens\"\n[limits]\ndelta_rate = 12.0\noverbanking = 340.0\n",
        )
        .unwrap();
        assert!(m.recordings.is_empty());
        assert!(toml::from_str::<Manifest>("no_such_key = 1\n").is_err());
    }

    /// A recording whose name holds a comma keeps its name whole in
    /// `readings.csv`, quoted by core `csv::field` (no longer with a
    /// semicolon in place of the comma), and the row keeps its columns.
    /// A dash between commas in the name is kept too: only an unknown
    /// number becomes an empty field.
    /// The name has no double quote, which Windows can't hold in a file
    /// name; the quoter's own test covers one.
    #[test]
    fn a_recording_named_with_a_comma_keeps_its_name_in_the_csv() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-session-csvname-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = SynthConfig {
            duration_s: 30.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 3.0);
        let name = "Pepsi,-, DU.wav";
        audio::write_wav(&dir.join(name), &audio).unwrap();
        fs::write(
            dir.join("session.toml"),
            "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"Pepsi,-, DU.wav\"\nposition = \"DU\"\n",
        )
        .unwrap();
        let out = dir.join("out");
        let o = Options {
            settle: Some(5.0),
            out: Some(out.clone()),
            ..options(None, None, None)
        };
        run(std::slice::from_ref(&dir), &o).unwrap();
        let text = fs::read_to_string(out.join("readings.csv")).unwrap();
        let row = text.lines().nth(1).unwrap();
        let header = text.lines().next().unwrap();
        let rest = row.strip_prefix("\"Pepsi,-, DU.wav\",").expect(&text);
        assert_eq!(
            rest.split(',').count() + 1,
            header.split(',').count(),
            "{text}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A typed angle with a tilt and a rotation has a comma in its name:
    /// it is quoted in `readings.csv`, so every figure stays under its
    /// own header (#4381).
    #[test]
    fn a_typed_angle_keeps_each_figure_under_its_header_in_the_csv() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-session-csvangle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = SynthConfig {
            duration_s: 30.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 3.0);
        audio::write_wav(&dir.join("wrist.wav"), &audio).unwrap();
        fs::write(
            dir.join("session.toml"),
            "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"wrist.wav\"\nposition = \"Wrist Out (tilt 30°, rotation 90°)\"\n",
        )
        .unwrap();
        let out = dir.join("out");
        let o = Options {
            settle: Some(5.0),
            out: Some(out.clone()),
            ..options(None, None, None)
        };
        run(std::slice::from_ref(&dir), &o).unwrap();
        let text = fs::read_to_string(out.join("readings.csv")).unwrap();
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().unwrap().split(',').collect();
        let figures = lines
            .next()
            .unwrap()
            .strip_prefix("wrist.wav,\"Wrist Out (tilt 30°, rotation 90°)\",")
            .expect(&text);
        let cells: Vec<&str> = ["wrist.wav", "Wrist Out"]
            .into_iter()
            .chain(figures.split(','))
            .collect();
        assert_eq!(cells.len(), header.len(), "{text}");
        let at = header.iter().position(|h| *h == "amplitude_deg").unwrap();
        let amplitude: f64 = cells[at].parse().expect(&text);
        assert!((amplitude - 280.0).abs() < 5.0, "{text}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A session file with a masked bump: `session` leaves it out of the
    /// rate, says how much was masked, and counts only the seconds read.
    #[test]
    fn a_masked_bump_in_a_session_file_is_left_out() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-session-masked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bump = (50.0, 56.0);
        let cfg = SynthConfig {
            duration_s: 120.0,
            rate_s_per_day: 0.0,
            ..Default::default()
        };
        let audio = generate(
            &cfg,
            |_| 280.0,
            |t| {
                if t >= bump.0 && t < bump.1 {
                    4000.0
                } else {
                    3.0
                }
            },
        );
        audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
        let read = |masked: &str| -> serde_json::Value {
            fs::write(
                dir.join("session.toml"),
                format!("bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n{masked}"),
            )
            .unwrap();
            let out = dir.join("out");
            let o = Options {
                settle: Some(10.0),
                out: Some(out.clone()),
                ..options(None, None, None)
            };
            run(std::slice::from_ref(&dir), &o).unwrap();
            let text = fs::read_to_string(out.join("summary.json")).unwrap();
            let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
            v["csv"] = fs::read_to_string(out.join("readings.csv")).unwrap().into();
            v
        };
        let bumped = read("");
        let m = &bumped["readings"][0]["measurement"];
        let rate = m["rate_s_per_day"].as_f64().unwrap();
        assert!((rate - 3.0).abs() > 5.0, "the bump didn't show: {rate}");
        assert!(m.get("masked_s").is_none());

        let v = read("masked = [[49.0, 57.0]]\n");
        let m = &v["readings"][0]["measurement"];
        let rate = m["rate_s_per_day"].as_f64().unwrap();
        assert!((rate - 3.0).abs() < 1.0, "rate {rate}");
        assert_eq!(m["masked_s"].as_f64(), Some(8.0));
        let caveats = m["caveats"].to_string();
        assert!(caveats.contains("masked"), "{caveats}");
        assert!(!caveats.contains("beats_missing"), "{caveats}");
        // 110 s after settling, less the 8 s masked.
        let row = v["csv"]
            .as_str()
            .unwrap()
            .lines()
            .nth(1)
            .unwrap()
            .to_string();
        assert_eq!(row.split(',').nth(3), Some("102.0"), "{row}");
        assert!(v["readings"][0]["shape"].is_object(), "no shape");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Without a clock log, a recording's USB lines set the rate, as in
    /// `series` and `long`; read on the sound card's clock, as `regress`
    /// sets readings beside tg's, they don't.
    #[test]
    fn usb_lines_set_the_rate_without_a_clock_log() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-session-usb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = SynthConfig {
            duration_s: 120.0,
            rate_s_per_day: 0.0,
            ..Default::default()
        };
        let mut audio = generate(&cfg, |_| 280.0, |_| 3.0);
        // The lines of a card 20 ppm slow: a true 5, 6 and 7 kHz lands
        // 20 ppm high on its clock.
        let fs_hz = audio.sample_rate as f64;
        for (f, a) in [(5000.0, 0.002), (6000.0, 0.003), (7000.0, 0.002)] {
            let f = f * (1.0 + 20e-6);
            for (i, v) in audio.samples.iter_mut().enumerate() {
                *v += (a * (2.0 * std::f64::consts::PI * f * i as f64 / fs_hz).sin()) as f32;
            }
        }
        audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
        fs::write(
            dir.join(MANIFEST),
            "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
        )
        .unwrap();
        let (m, base, _) = load_manifest_file(&dir.join(MANIFEST)).unwrap();
        let o = options(None, None, None);
        let selection = o.calibre(&m).unwrap();
        let read = |card_clock| {
            let c = Ctx {
                m: &m,
                calibre: &selection,
                base: &base,
                o: &o,
                tty: false,
                quiet: true,
                card_clock,
                usb: Default::default(),
            };
            read_one(&m.recordings[0], &c).unwrap().measurement
        };
        let card = read(true);
        assert!(!card.calibrated);
        let on_card = card.rate_s_per_day.unwrap();
        assert!(
            (on_card - 3.0).abs() < 0.3,
            "rate on the card's clock {on_card}"
        );
        let usb = read(false);
        assert!(usb.calibrated, "the USB lines were not used");
        let corrected = usb.rate_s_per_day.unwrap();
        // 20 ppm is 1.728 s/d.
        assert!(
            (on_card - corrected - 1.728).abs() < 0.1,
            "{on_card} on the card's clock, {corrected} on the USB lines'"
        );
        // The JSON reading says what the clock corrects and where it came
        // from, as the app's clock line does (#714).
        let json = serde_json::to_value(&usb).unwrap();
        let ppm = json["clock_ppm"].as_f64().unwrap();
        // The card runs 20 ppm slow: negative, as every clock ppm is
        // positive when the card runs fast (#657).
        assert!((ppm + 20.0).abs() < 0.5, "{json}");
        let source = json["clock_source"].as_str().unwrap();
        assert!(source.contains("USB lines"), "{source}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Keeps the take at `wav` (session file `toml`, read over `span_s`) as
    /// its analysis alone in `kept`, with the session file saying so and the
    /// other files given.
    fn keep_as_analysis(
        wav: &Path,
        toml: &str,
        span_s: f64,
        kept: &Path,
        others: Vec<(String, Vec<u8>)>,
    ) {
        let m: Manifest = toml::from_str(toml).unwrap();
        let mut cfg = StreamConfig::default();
        cfg.analysis.bph = Some(28800);
        cfg.analysis.amplitude.lift_deg = 52.0;
        let shapes = analysis_take::shape_stretches(&m, span_s);
        let stored = analysis_take::measure(
            &[wav],
            &cfg,
            &shapes,
            serde_json::json!({"name": "timegrapher", "version": "test", "git_hash": "abc"}),
            |_| {},
        )
        .unwrap();
        let mut files = vec![(
            MANIFEST.to_string(),
            format!("audio = false\n{toml}").into_bytes(),
        )];
        files.extend(others);
        analysis_take::save(kept, &files, &stored).unwrap();
    }

    /// `session` on `dir` with these options, writing to `dir/out`: its
    /// summary.json.
    fn summary_of(dir: &Path, o: Options) -> serde_json::Value {
        let out = dir.join("out");
        let o = Options {
            out: Some(out.clone()),
            ..o
        };
        run(&[dir.to_path_buf()], &o).unwrap();
        let v =
            serde_json::from_str(&fs::read_to_string(out.join("summary.json")).unwrap()).unwrap();
        let _ = fs::remove_dir_all(&out);
        v
    }

    /// A clock log for audio heard to `pause`, then after a pause of `gap`,
    /// with the system clock set 2 s forward between 140 s and 150 s.
    fn clock_log_with_a_step(pause: f64, gap: f64) -> String {
        let mut clock = String::from("audio_s,unix_s\n");
        let mut audio_s: Vec<f64> = (0..=9).map(|i| i as f64 * 10.0).collect();
        audio_s.push(pause);
        audio_s.extend((10..=18).map(|i| i as f64 * 10.0));
        for a in audio_s {
            let off = if a >= pause { gap } else { 0.0 } + if a >= 150.0 { 2.0 } else { 0.0 };
            clock.push_str(&format!("{a},{}\n", 1.79e9 + a + off));
        }
        clock
    }

    /// A take kept as its analysis alone has the breaks the take with its
    /// sound has: its listed pause, and a step in its clock log that no
    /// listed pause explains.
    #[test]
    fn a_kept_take_has_the_breaks_its_sound_has() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let base =
            std::env::temp_dir().join(format!("tg-session-kept-breaks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let full = base.join("full");
        fs::create_dir_all(&full).unwrap();
        // 300 s of a watch, heard for the first 90.03 s and from 210.03 s:
        // a pause of 120 s, listed in session.json.
        let (pause, gap) = (90.03, 120.0);
        let watch = generate(
            &SynthConfig {
                duration_s: 300.0,
                rate_s_per_day: 6.0,
                beat_error_ms: 0.6,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let sr = watch.sample_rate;
        let cut = |t: f64| (t * sr as f64) as usize;
        let mut samples = watch.samples[..cut(pause)].to_vec();
        samples.extend_from_slice(&watch.samples[cut(pause + gap)..]);
        let wav = full.join("take_part01-001.wav");
        audio::write_wav(
            &wav,
            &audio::Audio {
                samples,
                sample_rate: sr,
            },
        )
        .unwrap();
        let json = format!(r#"{{"breaks": [{{"audio_s": {pause}, "gap_s": {gap}}}]}}"#);
        fs::write(full.join("session.json"), &json).unwrap();
        // The clock log: the pause's gap from 90.03 s on, and the system
        // clock set 2 s forward between 140 s and 150 s with no pause.
        let clock = clock_log_with_a_step(pause, gap);
        fs::write(full.join("clock.csv"), &clock).unwrap();
        let toml = "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n\
                    clock = \"clock.csv\"\n";
        fs::write(full.join(MANIFEST), toml).unwrap();
        let kept = base.join("kept");
        let others = vec![
            ("session.json".to_string(), json.into_bytes()),
            ("clock.csv".to_string(), clock.into_bytes()),
        ];
        keep_as_analysis(&wav, toml, 180.0, &kept, others);
        let read = |dir: &Path| {
            let o = Options {
                settle: Some(10.0),
                ..options(None, None, None)
            };
            summary_of(dir, o)
        };
        let caveat = |m: &serde_json::Value, code: &str| -> Option<u64> {
            m["caveats"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["code"] == code)
                .and_then(|c| c["count"].as_u64())
        };
        let (a, b) = (read(&full), read(&kept));
        let (ma, mb) = (
            &a["readings"][0]["measurement"],
            &b["readings"][0]["measurement"],
        );
        assert_eq!(
            ma["breaks"].as_array().map(Vec::len),
            Some(2),
            "{}",
            ma["breaks"]
        );
        assert_eq!(ma["breaks"], mb["breaks"]);
        assert_eq!(caveat(ma, "breaks"), Some(2), "{}", ma["caveats"]);
        assert_eq!(caveat(mb, "breaks"), Some(2), "{}", mb["caveats"]);
        assert_eq!(caveat(ma, "sides_by_count"), caveat(mb, "sides_by_count"));
        let rate = |m: &serde_json::Value| m["rate_s_per_day"].as_f64().unwrap();
        assert!(
            (rate(ma) - rate(mb)).abs() < 0.001,
            "{} and {}",
            rate(ma),
            rate(mb)
        );
        let _ = fs::remove_dir_all(&base);
    }

    /// Loose files read a reserve only from the folder they share, never
    /// from the working folder (#1879).
    #[test]
    fn loose_files_read_their_own_folders_reserve() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(
            take_folder(&[p("../b/DU.wav"), p("../b/DD.wav")]),
            Some(p("../b"))
        );
        assert_eq!(take_folder(&[p("DU.wav"), p("DD.wav")]), Some(p(".")));
        assert_eq!(take_folder(&[p("a/DU.wav"), p("b/DD.wav")]), None);
        assert_eq!(take_folder(&[p("w/session.toml")]), Some(p("w")));
        let dir = std::env::temp_dir();
        assert_eq!(take_folder(std::slice::from_ref(&dir)), Some(dir));
    }

    /// A Power Reserve Test's folder gives its run in `power_reserve`; a
    /// folder without one has no such key, and a broken file is an error.
    #[test]
    fn a_power_reserve_take_gives_its_run() {
        use timegrapher_core::power_reserve::{self, Ending, Heard, Results};
        let base = std::env::temp_dir().join(format!("tg-session-reserve-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        assert_eq!(power_reserve_of(&base), Ok(None));
        let heard = Heard {
            first_s: Some(2.0),
            last_s: Some(2.0 + 151_200.0),
            one_side: false,
            pauses: Vec::new(),
            lost: Vec::new(),
            covered: Vec::new(),
        };
        let r = Results::of(
            &heard,
            Ending::Stopped,
            "2026-10-22T16:15:00Z",
            "CL",
            true,
            |s| s,
        )
        .unwrap();
        power_reserve::write(&base, &r).unwrap();
        assert_eq!(power_reserve_of(&base), Ok(Some(r.clone())));
        let s = Session {
            names: Default::default(),
            schema: String::new(),
            software: serde_json::Value::Null,
            input: serde_json::Value::Null,
            watch: None,
            calibre: None,
            owner: None,
            notes: None,
            bph: Some(28800),
            lift_deg: 52.0,
            lift_known: true,
            readings: Vec::new(),
            left_out: Vec::new(),
            report: session::evaluate(&[]),
            power_reserve: Some(r),
            poise: Vec::new(),
            poise_compare: None,
            poise_trial: None,
            text_reports: Vec::new(),
            csv_reports: Vec::new(),
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["power_reserve"]["run_s"], 151_200.0);
        assert_eq!(v["power_reserve"]["ending"], "stopped");
        let none = Session {
            power_reserve: None,
            ..s
        };
        assert!(serde_json::to_value(&none)
            .unwrap()
            .get("power_reserve")
            .is_none());
        fs::write(base.join(power_reserve::FILE), "{").unwrap();
        assert!(power_reserve_of(&base).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    /// A position the app saved as settling right to its end (a Dial Up
    /// painted over 10 s in, inside the take's own settling) has nothing to
    /// read: `session` leaves it out and reads the rest, and a take with
    /// nothing else is refused, saying so.
    #[test]
    fn a_position_that_settles_to_its_end_is_left_out() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let base = std::env::temp_dir().join(format!("tg-session-settled-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let audio = generate(
            &SynthConfig {
                duration_s: 80.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        audio::write_wav(&base.join("take.wav"), &audio).unwrap();
        let entry = |pos: &str, times: &str| {
            format!("[[recording]]\nfile = \"take.wav\"\nposition = \"{pos}\"\n{times}settle_s = 0.0\n\n")
        };
        let saved = format!(
            "bph = 28800\nlift = 52\n\n{}{}{}",
            entry("DU", "start_s = 10.0\nend_s = 10.0\n"),
            entry("CU", "start_s = 10.0\nend_s = 40.0\n"),
            entry("DU", "start_s = 40.0\n"),
        );
        fs::write(base.join(MANIFEST), &saved).unwrap();
        let out = base.join("out");
        let o = Options {
            out: Some(out.clone()),
            ..options(None, None, None)
        };
        run(std::slice::from_ref(&base), &o).unwrap();
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(out.join("summary.json")).unwrap()).unwrap();
        let read: Vec<&str> = v["readings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["position"].as_str().unwrap())
            .collect();
        assert_eq!(read, ["3H", "CH"], "crown up, then dial up");
        let nothing = format!(
            "bph = 28800\n\n{}",
            entry("DU", "start_s = 10.0\nend_s = 10.0\n")
        );
        fs::write(base.join(MANIFEST), nothing).unwrap();
        let why = run(std::slice::from_ref(&base), &o).unwrap_err();
        assert!(why.contains("with anything to read"), "{why}");
        assert!(why.ends_with("ended in Settle"), "{why}");
        let _ = fs::remove_dir_all(&base);
    }

    /// Every left-out line gives its stretch as a span, and a stretch that
    /// ended within its Settle says so in core's one wording; one saved
    /// with its start equal to its end, which keeps only where it ended,
    /// reads "to 13 s", never "at 13 s" (Hugh 102 on #2159).
    #[test]
    fn a_left_out_line_gives_its_stretch_and_ended_in_settle() {
        let entry = |start: Option<f64>, end: Option<f64>| RecordingEntry {
            file: "audio-001.flac".into(),
            position: Some("DU".into()),
            start_s: start,
            end_s: end,
            ..Default::default()
        };
        let nothing = take::NoReading::Nothing;
        assert_eq!(
            LeftOut::new(&entry(Some(0.0), Some(13.0)), &nothing).text(),
            "audio-001.flac, Dial Up (DU), 0\u{2013}13 s, left out: ended in Settle"
        );
        assert_eq!(
            LeftOut::new(&entry(Some(13.1), Some(13.1)), &nothing).text(),
            "audio-001.flac, Dial Up (DU), to 13 s, left out: ended in Settle"
        );
        let unsettled = take::NoReading::Unsettled {
            file: "audio-001.flac".into(),
            settle_s: 1000.0,
            length_s: 80.0,
        };
        assert_eq!(
            LeftOut::new(&entry(None, None), &unsettled).text(),
            "audio-001.flac, Dial Up (DU), 0\u{2013}80 s, left out: a settle_s of 1000 s \
             leaves nothing of its 80 s stretch to read; give it a shorter settle_s"
        );
        let outside = take::NoReading::Outside("out".into());
        assert_eq!(
            LeftOut::new(&entry(Some(90.0), None), &outside).text(),
            "audio-001.flac, Dial Up (DU), from 90 s, left out: out"
        );
    }

    /// A two-position take in `base/full`, with its sound, and the same take
    /// kept as its analysis alone in `base/kept`: the two folders and the
    /// sound file.
    fn a_take_and_its_kept_analysis(base: &Path) -> (PathBuf, PathBuf, PathBuf) {
        use timegrapher_core::synth::{generate, SynthConfig};
        let _ = fs::remove_dir_all(base);
        let full = base.join("full");
        fs::create_dir_all(&full).unwrap();
        let audio = generate(
            &SynthConfig {
                duration_s: 120.0,
                rate_s_per_day: 6.0,
                beat_error_ms: 0.6,
                odd_gains: Some([0.9, 0.25, 1.0]),
                ..Default::default()
            },
            |t| if t < 60.0 { 280.0 } else { 260.0 },
            |_| 0.0,
        );
        let wav = full.join("take_part01-001.wav");
        audio::write_wav(&wav, &audio).unwrap();
        let toml = "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n\
                    end_s = 60.0\nmasked = [[40.0, 43.0]]\n\n[[recording]]\nfile = \".\"\n\
                    position = \"DD\"\nstart_s = 60.0\n";
        fs::write(full.join(MANIFEST), toml).unwrap();
        let kept = base.join("kept");
        keep_as_analysis(&wav, toml, 120.0, &kept, Vec::new());
        (full, kept, wav)
    }

    /// A take kept as its analysis alone reads as the take with its sound
    /// did: the same readings and beat shape for each position, with the
    /// report saying no sound was kept.
    #[test]
    fn a_take_kept_as_its_analysis_reads_as_its_sound() {
        let base = std::env::temp_dir().join(format!("tg-session-kept-{}", std::process::id()));
        let (full, kept, _) = a_take_and_its_kept_analysis(&base);
        let read = |dir: &Path| summary_of(dir, options(None, None, None));
        let (a, b) = (read(&full), read(&kept));
        for i in 0..2 {
            let (ra, rb) = (&a["readings"][i], &b["readings"][i]);
            let f = |r: &serde_json::Value, k: &str| r["measurement"][k].as_f64();
            let (x, y) = (
                f(ra, "rate_s_per_day").unwrap(),
                f(rb, "rate_s_per_day").unwrap(),
            );
            assert!((x - y).abs() < 0.05, "reading {i}: rate {x} and {y}");
            for k in ["amplitude_deg", "beat_error_ms"] {
                let (x, y) = (f(ra, k).unwrap(), f(rb, k).unwrap());
                assert!((x - y).abs() < 0.01, "reading {i}: {k} {x} and {y}");
            }
            assert_eq!(ra["measurement"]["masked_s"], rb["measurement"]["masked_s"]);
            assert!(rb["shape"].is_object(), "reading {i}: no shape");
            assert_eq!(ra["shape"], rb["shape"], "reading {i}");
        }
        assert!(a["input"]["settings"]["analysis_only"].is_null());
        let note = &b["input"]["settings"]["analysis_only"];
        assert_eq!(note["note"], analysis_take::NO_SOUND);
        assert_eq!(note["measured_by"]["version"], "test");
        let s: Session = Session {
            names: Default::default(),
            schema: String::new(),
            software: serde_json::Value::Null,
            input: b["input"].clone(),
            watch: None,
            calibre: None,
            owner: None,
            notes: None,
            bph: Some(28800),
            lift_deg: 52.0,
            lift_known: true,
            readings: Vec::new(),
            left_out: Vec::new(),
            report: session::evaluate(&[]),
            power_reserve: None,
            poise: Vec::new(),
            poise_compare: None,
            poise_trial: None,
            text_reports: Vec::new(),
            csv_reports: Vec::new(),
        };
        let html = crate::session_report::html(&s);
        assert!(html.contains("None kept") && html.contains("timegrapher test (abc)"));
        let _ = fs::remove_dir_all(&base);
    }

    /// Read at another lift, the kept amplitudes are those the sound gives
    /// at it.
    #[test]
    fn a_take_kept_as_its_analysis_reads_at_another_lift_as_its_sound() {
        let base =
            std::env::temp_dir().join(format!("tg-session-kept-lift-{}", std::process::id()));
        let (full, kept, _) = a_take_and_its_kept_analysis(&base);
        let read = |dir: &Path| summary_of(dir, options(None, Some(44.0), None));
        let (a, b) = (read(&full), read(&kept));
        for i in 0..2 {
            let f = |v: &serde_json::Value| {
                v["readings"][i]["measurement"]["amplitude_deg"]
                    .as_f64()
                    .unwrap()
            };
            assert!(
                (f(&a) - f(&b)).abs() < 0.01,
                "reading {i} at 44°: {} and {}",
                f(&a),
                f(&b)
            );
        }
        let _ = fs::remove_dir_all(&base);
    }

    /// A take is kept with its sound or as its analysis, never both, and a
    /// session file saying no sound needs the analysis to read.
    #[test]
    fn a_kept_take_has_its_sound_or_its_analysis_not_both_nor_neither() {
        let base =
            std::env::temp_dir().join(format!("tg-session-kept-both-{}", std::process::id()));
        let (_, kept, wav) = a_take_and_its_kept_analysis(&base);
        fs::copy(&wav, kept.join("take_part01-001.wav")).unwrap();
        let o = options(None, None, None);
        let err = run(std::slice::from_ref(&kept), &o).unwrap_err();
        assert!(err.contains("both sound and"), "{err}");
        fs::remove_file(kept.join("take_part01-001.wav")).unwrap();
        fs::remove_dir_all(kept.join(analysis_take::DIR)).unwrap();
        let err = run(std::slice::from_ref(&kept), &o).unwrap_err();
        assert!(err.contains("audio = false, but there is no"), "{err}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn whole_recording_without_a_span() {
        let e = RecordingEntry::default();
        assert_eq!(take::span_of(&e, 300.0).unwrap(), (0.0, 300.0));
    }

    #[test]
    fn empty_span_is_an_error() {
        let e = RecordingEntry {
            start_s: Some(400.0),
            ..Default::default()
        };
        assert!(take::span_of(&e, 300.0).is_err());
        let e = RecordingEntry {
            start_s: Some(100.0),
            end_s: Some(100.0),
            ..Default::default()
        };
        assert!(take::span_of(&e, 300.0).is_err());
    }
}
