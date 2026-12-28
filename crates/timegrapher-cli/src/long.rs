//! The `long` command: a long recording in, a report folder out.

use crate::session_cmd::signed;
use std::fs::{self, File};
use std::io::{BufWriter, IsTerminal, Write};
use std::path::{Path, PathBuf};
use timegrapher_core::calibre_store::{self, UserCalibres};
#[cfg(test)]
use timegrapher_core::calibres::{self, Calibre};
use timegrapher_core::clock::{self, ClockFit};
use timegrapher_core::escapement::Escapement;
use timegrapher_core::full_wind;
use timegrapher_core::heard_read::unhear_lead;
use timegrapher_core::library::{base_digits, fixed_text};
use timegrapher_core::longrun::{self, LongReport};
use timegrapher_core::longterm::{self, false_alarm_text, Component, LongConfig};
use timegrapher_core::periodicity::{standard_wheels, Wheel};
use timegrapher_core::session;
use timegrapher_core::set_rate;
use timegrapher_core::stream::{BeatLog, StreamConfig};
use timegrapher_core::take_context::{Masks, Stretches, TakeContext};
use timegrapher_core::{audio, joined, take, take_length, take_path};

/// Which wheels to name: a calibre's train, and the escape wheel at a
/// given number of teeth.
pub(crate) struct Train<'a> {
    pub calibre: Option<&'a str>,
    pub escape_teeth: Option<u32>,
}

#[cfg(test)]
impl Train<'_> {
    /// The calibre named, checked before any audio is read.
    pub(crate) fn calibre(&self) -> Result<Option<&'static Calibre>, String> {
        self.calibre
            .map(|n| {
                calibres::find(n).ok_or_else(|| {
                    let known: Vec<&str> =
                        calibres::all().iter().map(|c| c.calibre.as_str()).collect();
                    format!(
                        "--calibre '{n}' is not in the table; known: {}",
                        known.join(", ")
                    )
                })
            })
            .transpose()
    }

    /// The wheels for a recording at `bph`. A calibre whose table gives no
    /// escape wheel gets one from `--escape-teeth` or its teeth, else none
    /// is named (Norm on #3493). With no calibre, only `--escape-teeth`'s escape wheel
    /// is named, or none.
    pub(crate) fn wheels(&self, bph: u32) -> Result<Vec<Wheel>, String> {
        Ok(self.wheels_for(self.calibre()?, bph))
    }

    fn wheels_for(&self, calibre: Option<&Calibre>, bph: u32) -> Vec<Wheel> {
        let Some(c) = calibre else {
            return uncalibred(bph, self.escape_teeth);
        };
        if let Some(cb) = c.bph.filter(|&cb| cb != bph && set_rate::in_range(cb)) {
            eprintln!(
                "note: the {} beats at {cb} bph; this is read at {bph}",
                c.calibre
            );
        }
        let mut w = c.wheels();
        if !w.iter().any(|w| w.name == "escape wheel") {
            let teeth = self.escape_teeth.or(c.escape_teeth);
            w.extend(
                teeth
                    .into_iter()
                    .flat_map(|t| standard_wheels(bph, t))
                    .filter(|w| w.name == "escape wheel"),
            );
        }
        w
    }
}

/// The periods to mark for reference when no wheel is named: 1 min and
/// 1 h ([`timegrapher_core::periodicity::reference_lines`]), else none.
pub(crate) fn reference_lines(
    named: &[Wheel],
) -> Vec<timegrapher_core::periodicity::ReferenceLine> {
    if named.is_empty() {
        timegrapher_core::periodicity::reference_lines()
    } else {
        Vec::new()
    }
}

/// The wheels to name with no calibre: the escape wheel `--escape-teeth`
/// gives, or none. Which wheel turns once a minute or once an hour is the
/// calibre's to say.
fn uncalibred(bph: u32, teeth: Option<u32>) -> Vec<Wheel> {
    teeth.map_or_else(Vec::new, |t| {
        standard_wheels(bph, t)
            .into_iter()
            .filter(|w| w.name == "escape wheel")
            .collect()
    })
}

/// Owned catalogue selection shared by CLI analysis and recording commands.
/// Regression callers deliberately supply an empty user catalogue.
#[derive(Debug)]
pub(crate) struct ResolvedTrain {
    pub calibre: Option<ResolvedCalibre>,
    escape_teeth: Option<u32>,
}

/// A calibre as the catalogue gives it ([`take::Calibre`]).
pub(crate) type ResolvedCalibre = take::Calibre;

impl ResolvedTrain {
    /// The escapement a recording with no session file is read for: its
    /// calibre's ([`timegrapher_core::escapement::Escapement::setting`],
    /// #2313).
    pub(crate) fn escapement(&self) -> Escapement {
        let calibre = self.calibre.as_ref().and_then(|c| c.escapement);
        Escapement::setting(None, calibre)
    }
}

impl Train<'_> {
    /// The train of the take `m`: a calibre given is looked up; the
    /// session file's may be a label of the owner's own, as `session`
    /// reads it.
    pub(crate) fn resolve_for_take(
        &self,
        m: &timegrapher_core::session::Manifest,
    ) -> Result<ResolvedTrain, String> {
        let resolved = match (self.calibre, m.calibre.as_deref()) {
            (Some(_), _) | (None, None) => self.resolve()?,
            (None, Some(name)) => {
                let user = match calibre_store::default_path() {
                    Some(p) => UserCalibres::load(&p)?,
                    None => UserCalibres::default(),
                };
                Train {
                    calibre: Some(name),
                    escape_teeth: self.escape_teeth,
                }
                .resolve_label_with(&user)
            }
        };
        Ok(resolved.with_escape_teeth(self.escape_teeth.or(m.escape_teeth)))
    }

    pub(crate) fn resolve(&self) -> Result<ResolvedTrain, String> {
        // Defaults must not depend on a catalogue that was not requested.
        if self.calibre.is_none() {
            return self.resolve_with(&UserCalibres::default());
        }
        self.resolve_at(calibre_store::default_path().as_deref())
    }

    pub(crate) fn resolve_at(&self, path: Option<&Path>) -> Result<ResolvedTrain, String> {
        if self.calibre.is_none() {
            return self.resolve_with(&UserCalibres::default());
        }
        let user = match path {
            Some(path) => UserCalibres::load(path)?,
            None => UserCalibres::default(),
        };
        self.resolve_with(&user)
    }

    /// The calibre a session or watch file names: a name that is unknown remains a
    /// descriptive label, and one several calibres share is read as the
    /// app reads it, with a note.
    pub(crate) fn resolve_label_with(&self, user: &UserCalibres) -> ResolvedTrain {
        let calibre = self
            .calibre
            .and_then(|name| take::calibre_named(name, user));
        if let (Some(name), Some(c)) = (self.calibre, calibre.as_ref()) {
            note_also_named(name, &c.name);
        }
        ResolvedTrain {
            calibre,
            escape_teeth: self.escape_teeth,
        }
    }

    /// The calibre typed for `--calibre` ([`take::calibre_typed`]).
    pub(crate) fn resolve_with(&self, user: &UserCalibres) -> Result<ResolvedTrain, String> {
        let calibre = self.calibre.map(|name| {
            take::calibre_typed(name, user)?.ok_or_else(|| format!(
                "--calibre '{name}' is not in the catalogue; use `timegrapher calibres --search \"{name}\"`"
            ))
        }).transpose()?;
        Ok(ResolvedTrain {
            calibre,
            escape_teeth: self.escape_teeth,
        })
    }
}

/// Say, once a run, which calibre a file's short name several in
/// the table share was read as, and the others it names (core's words, #1878); nothing
/// when the user's own calibre of that name was taken.
fn note_also_named(name: &str, taken: &str) {
    static SAID: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    use timegrapher_core::calibres;
    if calibres::find(name).is_some_and(|c| c.calibre == taken) {
        if let Some(note) = calibres::also_named_note(name) {
            SAID.get_or_init(|| eprintln!("note: {note}"));
        }
    }
}

impl ResolvedTrain {
    pub(crate) fn with_escape_teeth(mut self, teeth: Option<u32>) -> Self {
        self.escape_teeth = teeth;
        self
    }

    /// Preserve the direct long/series train behavior: fill a missing escape
    /// wheel only. Their --calibre still does not set analysis BPH.
    pub(crate) fn wheels(&self, bph: u32) -> Vec<Wheel> {
        let Some(c) = &self.calibre else {
            return uncalibred(bph, self.escape_teeth);
        };
        if let Some(cb) = c.bph.filter(|&cb| cb != bph && set_rate::in_range(cb)) {
            eprintln!(
                "note: the {} beats at {cb} bph; this is read at {bph}",
                c.name
            );
        }
        let mut wheels = c.wheels.clone();
        if !wheels.iter().any(|w| w.name == "escape wheel") {
            let teeth = self.escape_teeth.or(c.escape_teeth);
            wheels.extend(
                teeth
                    .into_iter()
                    .flat_map(|t| standard_wheels(bph, t))
                    .filter(|w| w.name == "escape wheel"),
            );
        }
        wheels
    }

    /// The calibre's meshes, marked beside its wheels
    /// ([`timegrapher_core::calibre_store::Catalog::meshes`]); none with
    /// no calibre.
    pub(crate) fn meshes(&self) -> Vec<timegrapher_core::train::MeshLine> {
        self.calibre
            .as_ref()
            .map(|c| c.meshes.clone())
            .unwrap_or_default()
    }

    /// The lift angle for long and series: `--lift`, else the calibre's,
    /// else the default.
    pub(crate) fn lift_deg(&self, flag: Option<f64>) -> f64 {
        self.lift_given(flag).unwrap_or(take::DEFAULT_LIFT_DEG)
    }

    /// The lift angle `--lift` or the calibre gives, if either does: when
    /// neither does, the lift is the default and the reading says so
    /// (`lift_unknown`).
    fn lift_given(&self, flag: Option<f64>) -> Option<f64> {
        let lift = take::lift_setting(flag, None, self.calibre.as_ref());
        lift.known.then_some(lift.lift_deg)
    }

    /// What `lift_deg` fell back on, said as `analyze` says it, when
    /// neither `--lift` nor the calibre gave a lift angle.
    pub(crate) fn lift_default_note(&self, flag: Option<f64>) -> Option<String> {
        if flag.is_some() {
            return None;
        }
        let why = take::lift_default_why(self.calibre.as_ref())?;
        Some(format!(
            "note: lift {}°, the default; {why}",
            take::DEFAULT_LIFT_DEG
        ))
    }

    /// Analyze's existing explicit escape-teeth override wins over named wheels.
    pub(crate) fn analysis_wheels(&self, bph: u32) -> Vec<Wheel> {
        let mut wheels = self.wheels(bph);
        if let Some(teeth) = self.escape_teeth {
            wheels.retain(|w| w.name != "escape wheel");
            wheels.extend(
                standard_wheels(bph, teeth)
                    .into_iter()
                    .filter(|w| w.name == "escape wheel"),
            );
        }
        wheels
    }
}

/// A `--wheel` value, NAME=SECONDS: the period is held to core's domain
/// for a length of time, finite and above 0 (`input_domain::above`), so
/// NaN and the infinities are refused (#2423). The error names no flag:
/// clap adds it at the command line, `parse_wheel` here.
pub(crate) fn wheel(s: &str) -> Result<Wheel, String> {
    let (name, secs) = s.rsplit_once('=').ok_or("expected NAME=SECONDS")?;
    let period_s: f64 = secs
        .trim()
        .parse()
        .map_err(|_| format!("'{secs}' is not a number of seconds"))?;
    let period_s =
        timegrapher_core::input_domain::above(period_s, 0.0).map_err(|e| format!("period {e}"))?;
    Ok(Wheel {
        name: name.trim().to_string(),
        period_s,
    })
}

pub(crate) fn parse_wheel(s: &str) -> Result<Wheel, String> {
    wheel(s).map_err(|e| format!("--wheel '{s}': {e}"))
}

/// Expand each directory in place, in the desktop's manifest-first/natural
/// order. Explicit paths and repetitions keep their argument positions.
pub(crate) fn expand_dirs(files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    timegrapher_core::take::sound_files(files)
}

/// A note on stderr where the files read as one recording were written in
/// another order than they are joined in (core's
/// `recording_order::order_warning`, as the app says it, #1203).
pub(crate) fn note_join_order(files: &[PathBuf]) {
    if let Some(n) = timegrapher_core::recording_order::order_warning(files) {
        eprintln!("note: {n}");
    }
}

/// Where the sound card's clock error comes from: a clock log recorded
/// with the take, else `--card-ppm`, else the stored error for `device` or
/// for the input the recording names.
pub struct ClockArgs<'a> {
    pub log: Option<&'a Path>,
    pub device: Option<&'a str>,
    pub card_ppm: Option<f64>,
}

/// A recording or take, read for `long` and `series`.
pub(crate) struct Read {
    /// The sound files read, in order; empty for a take kept as its
    /// analysis alone.
    pub files: Vec<PathBuf>,
    /// The take's session file, when a take folder was given.
    pub take: Option<PathBuf>,
    /// What to name the output after: the first file, else the take.
    pub name: PathBuf,
    /// The settings the beats were found at.
    pub cfg: StreamConfig,
    pub train: ResolvedTrain,
    /// The calibre and escape wheel teeth, as given or as the session
    /// file names them.
    pub calibre: Option<String>,
    pub escape_teeth: Option<u32>,
    /// The clock log read, when there is one.
    pub clock_log: Option<PathBuf>,
    /// The wheels the session file names, to name components after.
    pub wheels: Vec<Wheel>,
    pub log: BeatLog,
    /// The take's length: its sound read whole, before any stretch is cut
    /// from it, frames ÷ rate on the sound card's clock
    /// ([`timegrapher_core::take_length`], #2351).
    pub length_s: f64,
    pub clock: Option<crate::clock_cmd::AppliedClock>,
    pub breaks: Vec<timegrapher_core::breaks::Break>,
    /// Why the breaks are not all the take's own list's, when they are not.
    pub unlisted: Option<timegrapher_core::breaks::Unlisted>,
    /// [`joined::positions_caveat`] of the take's session file, and that
    /// its positions after an hour that is gone are left out.
    pub positions: Vec<timegrapher_core::measure::Caveat>,
    /// [`joined::pauses_unseen`] of a take read in stretches: read whole,
    /// the reading counts them itself.
    pub pauses_unseen: Option<timegrapher_core::measure::Caveat>,
    /// The stretches left out, start and end, take seconds: masked by
    /// hand, a hole inside one position's run ([`TakeContext::spans`]),
    /// or, read heard only ([`read_heard`]), heard no watch in.
    pub masked: Vec<(f64, f64)>,
    /// The take's stretches read, audio seconds, when it is read in
    /// stretches ([`TakeContext::spans`]): `log` and `breaks` are then
    /// the stretches joined end to end, already on `clock`. Read heard
    /// only ([`read_heard`]), each from its first heard instant to its last.
    pub stretches: Option<Vec<(f64, f64)>>,
    /// The hours since full wind at the take's first sound ([`wind_of`]).
    pub wind_h: Option<f64>,
    /// What to add to the time read to be the take's, which its hours
    /// count, and the seconds of `log` not read
    /// ([`timegrapher_core::heard_read::HeardRead`]).
    pub time_out: Vec<(f64, f64)>,
    pub unread_s: f64,
    pub lock_rate: Option<f64>,
}

impl Read {
    /// What the long-run analysis reads this at: the train's wheels, the
    /// session file's, then the `extra` ones given, and the time not read.
    pub fn long_config(&self, extra: Vec<Wheel>) -> LongConfig {
        let mut wheels = self.train.wheels(self.log.bph);
        wheels.extend(self.wheels.iter().cloned());
        wheels.extend(extra);
        LongConfig {
            wheels,
            unread_s: self.unread_s,
            lock_rate: self.lock_rate,
            ..Default::default()
        }
    }
}

/// The hours since full wind at a take's first sound: those its session file
/// gives ([`full_wind::take_wind_h`]).
///
/// Given only where its entries all give the same and it is one `--wind-h`
/// would take: read as one recording, entries at two winds have no one
/// count of hours. None is given either for `alone`, one file of the take in
/// `base`, that is not its first: the time before it is not known (Norm on
/// #3802).
fn wind_of(m: &session::Manifest, base: &Path, alone: Option<&Path>) -> Option<f64> {
    let first = full_wind::take_wind_h(m)?;
    let same = m.recordings.iter().all(|e| e.wind_h == Some(first));
    let from_start = || {
        alone.is_none_or(|file| {
            let of_take = take_path::recordings_in(base).unwrap_or_default();
            of_take.first().is_some_and(|f| take_path::same(f, file))
        })
    };
    (first >= 0.0 && same && from_start()).then_some(first)
}

/// The watch settings of a take folder with no session file, from the
/// `session.json` its sound was recorded with
/// ([`timegrapher_core::recorder::recorded_setup`]), as the app opens sound
/// never saved; `None` for anything else.
fn recorded(files: &[PathBuf]) -> Option<session::Manifest> {
    let [dir] = files else { return None };
    let r = timegrapher_core::recorder::recorded_setup(dir)?;
    Some(session::Manifest {
        calibre: r.calibre,
        escapement: r.escapement,
        bph: r.bph,
        lift: r.lift_deg,
        ..Default::default()
    })
}

/// `cfg` with the settings of the take `m` in the folder `base`: those
/// given, else the take's own ([`take::stream_settings`]).
fn take_settings(
    m: &session::Manifest,
    base: &Path,
    train: &ResolvedTrain,
    cfg: &StreamConfig,
    lift: Option<f64>,
) -> StreamConfig {
    let given = take::Given {
        bph: cfg.analysis.bph,
        lift_deg: lift,
    };
    let set = take::stream_settings(m, train.calibre.as_ref(), given);
    let mut cfg = cfg.clone();
    cfg.analysis.bph = set.analysis.bph;
    cfg.analysis.bph_from = set.analysis.bph_from;
    // A take recorded on Auto is read on Auto, as `session` reads it.
    set_rate::read_as_recorded(base, &mut cfg.analysis);
    cfg.analysis.amplitude.lift_deg = set.analysis.amplitude.lift_deg;
    cfg.analysis.lift_known = set.analysis.lift_known;
    cfg.analysis.escape_teeth = set.analysis.escape_teeth;
    cfg.analysis.amplitude.escapement = set.analysis.amplitude.escapement;
    // Read through the filter its session file keeps (#3015).
    cfg.analysis.usb_whine = set.analysis.usb_whine;
    cfg
}

/// The train and settings sound files are read at: a folder's `recorded`
/// ones ([`recorded`]) as a take's are, else the flags' alone.
fn file_settings(
    recorded: Option<&session::Manifest>,
    files: &[PathBuf],
    train: &Train,
    cfg: &StreamConfig,
    lift: Option<f64>,
) -> Result<(ResolvedTrain, StreamConfig), String> {
    if let (Some(m), [dir]) = (recorded, files) {
        let t = train.resolve_for_take(m)?;
        let cfg = take_settings(m, dir, &t, cfg, lift);
        return Ok((t, cfg));
    }
    let t = train.resolve()?;
    let mut cfg = cfg.clone();
    cfg.analysis.amplitude.lift_deg = t.lift_deg(lift);
    cfg.analysis.amplitude.escapement = t.escapement();
    cfg.analysis.lift_known = t.lift_given(lift).is_some();
    Ok((t, cfg))
}

/// Read `files` whole, for `bundle`; [`read_heard`] for `long` and
/// `series`. A take's folder (one holding a
/// `session.toml`) is opened as every surface opens a take
/// ([`take::open_entry`] on [`take::whole_take`]): its beat rate, lift
/// angle, escape teeth, calibre and wheels, `card_ppm_fast`, clock log and
/// masks, with the flags given first. One sound file its folder's
/// session file lists is read the same way, as that take's entries for it
/// ([`crate::session_cmd::listing_in`]). Anything else is read as
/// sound files, one continuous recording; a folder of them with no session
/// file is read at the watch settings its `session.json` was recorded with
/// ([`recorded`]).
pub(crate) fn read(
    files: &[PathBuf],
    clock_args: ClockArgs,
    cfg: &StreamConfig,
    lift: Option<f64>,
    train: Train,
) -> Result<Read, String> {
    read_with(files, clock_args, cfg, lift, train, None)
}

/// [`read`], then only the stretches a watch is heard in, as the app's
/// steadiness and distributions panes read them
/// ([`timegrapher_core::heard_read::heard_read`], Norm on #2480): the
/// heard flags from the take's readings at `heard`'s Average Over, built
/// as the app's opened take builds them ([`trend_of`]). What `long` and
/// `series` read.
pub(crate) fn read_heard(
    files: &[PathBuf],
    clock_args: ClockArgs,
    cfg: &StreamConfig,
    lift: Option<f64>,
    train: Train,
    heard: HeardAt,
) -> Result<Read, String> {
    read_with(files, clock_args, cfg, lift, train, Some(heard))
}

/// How [`read_heard`] tells where a watch is heard.
#[derive(Clone, Copy)]
pub(crate) struct HeardAt {
    /// The Average Over of the readings that say so, s.
    average_s: f64,
    /// Whether stretches no reading hears a watch in are read whole, so
    /// their reading can say why there are no figures (`long`), or not at
    /// all.
    whole_if_none: bool,
}

impl HeardAt {
    /// As `series` reads, at its `--reading`.
    pub fn series(average_s: f64) -> HeardAt {
        HeardAt {
            average_s,
            whole_if_none: false,
        }
    }

    /// As `long` reads: at `series`' own Average Over.
    fn long() -> HeardAt {
        HeardAt {
            average_s: timegrapher_core::steadiness::Config::default().rate_reading_s,
            whole_if_none: true,
        }
    }
}

/// The readings over time of `log`, each averaged over `average_s`, as
/// the app's opened take and `analyze --trend` read them: core's one
/// set-up ([`timegrapher_core::heard_read::reading_engine`]) on every beat
/// of the take, its rates on `clock` where it corrects.
pub(crate) fn trend_of(
    log: &BeatLog,
    analysis: &timegrapher_core::analysis::AnalysisConfig,
    cuts: timegrapher_core::heard_read::Cuts,
    clock: Option<&ClockFit>,
    average_s: f64,
) -> Vec<timegrapher_core::live::TrendReading> {
    let cfg = timegrapher_core::live::LiveConfig {
        analysis: analysis.clone(),
        max_beats: usize::MAX,
        ..Default::default()
    };
    let clock = clock.filter(|c| c.corrects());
    timegrapher_core::heard_read::reading_engine(log.clone(), cfg, cuts, clock).trend(average_s)
}

fn read_with(
    files: &[PathBuf],
    clock_args: ClockArgs,
    cfg: &StreamConfig,
    lift: Option<f64>,
    train: Train,
    heard_at: Option<HeardAt>,
) -> Result<Read, String> {
    if let [path] = files {
        let manifest = path.join(take::MANIFEST);
        if manifest.is_file() {
            let (m, base, _) = crate::session_cmd::load_manifest_file(&manifest)?;
            let take = (manifest.as_path(), m, base);
            return read_take(take, false, clock_args, cfg, lift, train, heard_at);
        }
        // A sound file its folder's session file lists is read as that
        // take's entries for it, as the app opens it (#1573).
        if let (false, Some(dir)) = (path.is_dir(), take_path::folder(path)) {
            if take_path::take_of(path)?.is_some() {
                let manifest = dir.join(take::MANIFEST);
                if let Some((m, base)) = crate::session_cmd::listing_in(path, &manifest)? {
                    let take = (manifest.as_path(), m, base);
                    return read_take(take, true, clock_args, cfg, lift, train, heard_at);
                }
            }
        }
    }
    let recorded = recorded(files);
    let (resolved_train, cfg) = file_settings(recorded.as_ref(), files, &train, cfg, lift)?;
    let recorded = recorded.unwrap_or_default();
    let files = expand_dirs(files)?;
    note_join_order(&files);
    let file = files.first().ok_or("no recording given")?.clone();
    audio::info(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    // Once the recordings open, so a run that fails on them says only why.
    if let Some(note) = resolved_train.lift_default_note(lift.or(recorded.lift)) {
        eprintln!("{note}");
    }
    // Opened as core opens a take (`take::open_files`): its beats, its
    // clock from the clock log, USB lines or known correction, its breaks.
    let settings = take::EntrySettings {
        stream: cfg.clone(),
        card_clock: false,
        settle_s: None,
    };
    let mut progress = Progress::new();
    let opened = take::open_files(
        &files,
        clock_args.log,
        &settings,
        take::usb,
        |first| take::correction(first, clock_args.device, clock_args.card_ppm),
        |done, total| progress.at(done, Some(total), |d| fixed_text(d / 60.0, 0), "min"),
    )?;
    progress.end();
    let clock =
        crate::clock_cmd::AppliedClock::of(opened.clock, opened.clock_ppm, opened.clock_source);
    let (log, breaks, unlisted) = (opened.log, opened.breaks, opened.unlisted);
    let length_s = log.duration_s;
    // Read heard only, the heard flags come from the recording's readings
    // as the app reads a recording it opens: cut at its breaks.
    let fit = clock.as_ref().map(|c| &c.fit);
    let mut trend = heard_at.map(|at| {
        let cuts = timegrapher_core::heard_read::Cuts {
            breaks: &breaks,
            ..Default::default()
        };
        (at, trend_of(&log, &cfg.analysis, cuts, fit, at.average_s))
    });
    let whole = [(0.0, log.duration_s)];
    if let Some((_, t)) = &mut trend {
        unhear_lead(t, &log, fit, &breaks, &[], &whole);
    }
    let (log, breaks, masked, time_out, unread_s) =
        match heard_of(trend.as_ref(), &whole, log.duration_s, || {
            longrun::whole_reading(&log, fit, &breaks).watch_heard
        }) {
            Some(heard) => {
                let r = timegrapher_core::heard_read::heard_read::<()>(
                    log,
                    breaks,
                    Vec::new(),
                    None,
                    Some(heard),
                    fit,
                );
                (r.log, r.breaks, r.masked, r.time_out, r.unread_s)
            }
            None => (log, breaks, Vec::new(), Vec::new(), 0.0),
        };
    Ok(Read {
        files,
        take: None,
        name: file,
        cfg,
        train: resolved_train,
        calibre: train.calibre.map(Into::into).or(recorded.calibre),
        escape_teeth: train.escape_teeth,
        clock_log: clock_args.log.map(Path::to_path_buf),
        wheels: Vec::new(),
        log,
        length_s,
        clock,
        breaks,
        unlisted,
        positions: Vec::new(),
        pauses_unseen: None,
        masked,
        stretches: None,
        wind_h: None,
        time_out,
        unread_s,
        lock_rate: None,
    })
}

/// What tells which stretches a watch is heard in, from `trend`, the
/// readings and what they were read at, for a take ending at `end_s` read
/// in `spans`; none where they are to be read whole: nothing heard
/// ([`HeardAt::whole_if_none`]), or no more than chance gives in a take
/// that reads as no watch (`watch_in_whole`,
/// [`timegrapher_core::heard_read::Heard::by_chance`]).
fn heard_of<'a>(
    trend: Option<&'a (HeardAt, Vec<timegrapher_core::live::TrendReading>)>,
    spans: &[(f64, f64)],
    end_s: f64,
    watch_in_whole: impl FnOnce() -> bool,
) -> Option<timegrapher_core::heard_read::Heard<'a>> {
    let (at, trend) = trend?;
    let heard = timegrapher_core::heard_read::Heard {
        trend,
        average_s: at.average_s,
        end_s,
    };
    let none = || heard.within(spans).is_empty();
    let whole = heard.by_chance(spans, watch_in_whole) || (at.whole_if_none && none());
    (!whole).then_some(heard)
}

/// The wheels the session file `m` names, to name components after.
fn wheels_of(m: &timegrapher_core::session::Manifest) -> Vec<Wheel> {
    m.wheels
        .iter()
        .map(|(name, &period_s)| Wheel {
            name: name.clone(),
            period_s,
        })
        .collect()
}

/// A take's readings over `average_s`, read heard only: as the app's
/// opened take reads them, cut at its breaks, moves and settlings, with
/// its masks ([`trend_of`]), less what passes for a watch in the noise before
/// it in each of its `runs`, or in the whole take with none ([`unhear_lead`]).
fn take_trend(
    ctx: &TakeContext,
    m: &timegrapher_core::session::Manifest,
    runs: Option<&Stretches>,
    log: &BeatLog,
    cfg: &StreamConfig,
    average_s: f64,
) -> Vec<timegrapher_core::live::TrendReading> {
    let (moves, settles) = ctx.positions(m);
    let changes: Vec<f64> = moves.iter().map(|s| s.0).collect();
    let cuts = timegrapher_core::heard_read::Cuts {
        breaks: &ctx.breaks,
        changes: &changes,
        settles: &settles,
        masked: &ctx.masked,
    };
    let clock = ctx.clock.as_ref();
    let mut trend = trend_of(log, &cfg.analysis, cuts, clock, average_s);
    let whole = [(0.0, log.duration_s)];
    let (spans, holes) = runs.map_or((&whole[..], &[][..]), |s| (&s.read, &s.holes));
    let out = session::with_holes(&ctx.masked, holes);
    unhear_lead(&mut trend, log, clock, &ctx.breaks, &out, spans);
    trend
}

/// [`read`] of the take described by the session file `manifest`, read as
/// `m` in the folder `base`: `alone`, only its entries for one sound file
/// ([`crate::session_cmd::listing_in`]).
fn read_take(
    (manifest, mut m, base): (&Path, session::Manifest, PathBuf),
    alone: bool,
    clock_args: ClockArgs,
    cfg: &StreamConfig,
    lift: Option<f64>,
    train: Train,
    heard_at: Option<HeardAt>,
) -> Result<Read, String> {
    let resolved_train = train.resolve_for_take(&m)?;
    let cfg = take_settings(&m, &base, &resolved_train, cfg, lift);
    if lift.is_none() && m.lift.is_none() {
        if let Some(note) = resolved_train.lift_default_note(None) {
            eprintln!("{note}");
        }
    }
    // A clock log given names the take's clock for every entry, as the
    // one clock log the whole take is read on.
    if let Some(log) = clock_args.log {
        let log = std::path::absolute(log).map_err(|err| format!("{}: {err}", log.display()))?;
        for e in &mut m.recordings {
            e.clock = Some(log.display().to_string());
        }
    }
    let settings = take::EntrySettings {
        stream: cfg.clone(),
        card_clock: false,
        settle_s: None,
    };
    let mut progress = Progress::new();
    let (ctx, log) = TakeContext::open(
        &base,
        &m,
        settings,
        Masks::Cut,
        take::usb,
        |first| take::correction_for(&m, first, clock_args.card_ppm, clock_args.device),
        |done, total| {
            let pct = 100.0 * done / total.max(f64::MIN_POSITIVE);
            progress.at(pct, Some(100.0), |d| fixed_text(d, 0), "%")
        },
    )
    .map_err(|e| format!("{}: {e}", manifest.display()))?;
    progress.end();
    let log_path = m
        .recordings
        .iter()
        .find_map(|e| e.clock.as_ref())
        .map(|c| base.join(c));
    // Each entry's window, as `session` and the app read it, joined in
    // take seconds; a hole inside one position's run cut as a mask is.
    let stretches = match ctx.spans(&m) {
        Ok(s) => s,
        // `bundle`'s report still gives the beats of a take that is all
        // settling.
        Err(_) if heard_at.is_none() => None,
        Err(why) => return Err(take::nothing_to_read(manifest, Some(&why.to_string()))),
    };
    let files: Vec<PathBuf> = ctx.files.iter().map(|f| f.path.clone()).collect();
    note_join_order(&files);
    let runs = stretches.as_ref();
    let trend = heard_at.map(|at| (at, take_trend(&ctx, &m, runs, &log, &cfg, at.average_s)));
    let clock = crate::clock_cmd::AppliedClock::of(ctx.clock, ctx.clock_ppm, ctx.clock_source);
    let fit = clock.as_ref().map(|c| &c.fit);
    // Every stretch left out, masked by hand, a hole, or (read heard only)
    // heard no watch in, is cut at both ends, as `session` cuts a mask
    // (#1185): no reading spans one. Read in stretches, they are then
    // joined end to end on the clock.
    let whole = [(0.0, log.duration_s)];
    let spans = stretches.as_ref().map_or(&whole[..], |s| &s.read);
    let heard = heard_of(trend.as_ref(), spans, log.duration_s, || {
        longrun::whole_reading(&log, fit, &ctx.breaks).watch_heard
    });
    let length_s = log.duration_s;
    let read = timegrapher_core::heard_read::heard_read(
        log,
        ctx.breaks,
        ctx.masked,
        stretches.as_ref(),
        heard,
        fit,
    );
    let pauses_unseen = read
        .runs
        .as_deref()
        .and_then(|spans| joined::pauses_unseen(spans, &read.on_take, fit));
    let lock_rate = (read.before_join.as_ref()).and_then(timegrapher_core::analysis::lock_rate_of);
    let (log, breaks, masked, stretches) = (read.log, read.breaks, read.masked, read.runs);
    // Read whole, its sound after the hour that is gone is read too.
    let gone = m.placed_to_s.filter(|_| stretches.is_some());
    let gone = gone.map(|_| timegrapher_core::measure::Caveat::SoundGone);
    let positions = joined::positions_caveat(&m).into_iter().chain(gone);
    let name = files.first().cloned().unwrap_or_else(|| base.clone());
    let wheels = wheels_of(&m);
    let alone = files.first().filter(|_| alone).map(PathBuf::as_path);
    let wind_h = wind_of(&m, &base, alone);
    Ok(Read {
        files,
        take: Some(manifest.to_path_buf()),
        name,
        cfg,
        train: resolved_train,
        calibre: train.calibre.or(m.calibre.as_deref()).map(Into::into),
        escape_teeth: train.escape_teeth.or(m.escape_teeth),
        clock_log: log_path,
        wheels,
        log,
        length_s,
        clock,
        breaks,
        unlisted: ctx.unlisted,
        positions: positions.collect(),
        pauses_unseen,
        masked,
        stretches,
        wind_h,
        time_out: read.time_out,
        unread_s: read.unread_s,
        lock_rate,
    })
}

/// How far through the sound the beats have been found, said every tenth
/// of the way on a terminal (in place) or as lines, the end once.
struct Progress {
    tty: bool,
    last: f64,
    said: bool,
}

impl Progress {
    fn new() -> Self {
        Progress {
            tty: std::io::stderr().is_terminal(),
            last: 0.0,
            said: false,
        }
    }

    /// `done` of `total`, each written by `fmt` and followed by `unit`.
    fn at(&mut self, done: f64, total: Option<f64>, fmt: impl Fn(f64) -> String, unit: &str) {
        let step = if unit == "%" { 10.0 } else { 600.0 };
        if done - self.last >= step || total.is_some_and(|t| done >= t && self.last < t) {
            self.last = done;
            let msg = match total {
                _ if unit == "%" => format!("analysed {}%", fmt(done)),
                Some(t) => format!("analysed {} of {} {unit}", fmt(done), fmt(t)),
                None => format!("analysed {} {unit}", fmt(done)),
            };
            self.said = true;
            if self.tty {
                eprint!("\r{msg}   ");
            } else {
                eprintln!("{msg}");
            }
        }
    }

    fn end(&self) {
        if self.tty && self.said {
            eprintln!();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    files: &[PathBuf],
    clock_args: ClockArgs,
    cfg: &StreamConfig,
    lift: Option<f64>,
    train: Train,
    wheels: &[String],
    out: Option<PathBuf>,
    json: bool,
) -> Result<(), String> {
    let extra: Vec<Wheel> = wheels
        .iter()
        .map(|w| parse_wheel(w))
        .collect::<Result<_, _>>()?;
    // Only where a watch is heard, as `series` reads (Norm on #3493).
    let read = read_heard(files, clock_args, cfg, lift, train, HeardAt::long())?;
    let lc = read.long_config(extra);
    let Read {
        files,
        take: take_file,
        name: file,
        cfg,
        train: resolved_train,
        calibre,
        escape_teeth,
        clock_log,
        log,
        length_s,
        clock: applied,
        breaks,
        unlisted,
        positions,
        pauses_unseen,
        masked,
        stretches,
        ..
    } = read;
    let cfg = &cfg;
    // Said beside the readings, except a clock log's own (the report
    // gives its fit).
    let fixed = applied
        .as_ref()
        .and_then(|a| a.ppm.map(|ppm| (ppm, a.from.clone())));
    let clock_note = fixed.as_ref().map(|(_, from)| from.as_str());
    let clock = applied.map(|a| a.fit);
    let out = out.unwrap_or_else(|| {
        let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("run");
        file.with_file_name(format!("{stem}_long"))
    });

    let meshes = resolved_train.meshes();
    let mut rep = longrun::read_take(
        &log,
        clock.as_ref(),
        &breaks,
        stretches.is_some(),
        cfg.analysis.bph,
        &lc,
    );
    add_caveats(&mut rep.caveats, cfg, unlisted, positions, pauses_unseen);
    // A take read in stretches is on its clock already.
    let clock = clock.filter(|_| stretches.is_none());
    // The cycles listed are the ones the Steadiness pane names (#659).
    timegrapher_core::steadiness::family_long(&log, clock.as_ref(), &mut rep, &lc);

    // Held to the last file, so two runs into one folder never mix (#2744).
    let _held = timegrapher_core::temp_lock::out_folder(&out)?;
    write_tables(&out, &log, clock.as_ref(), &breaks, &rep)?;
    let length = take_length::length_read_text(length_s, stretches.as_deref(), &masked);
    let settings = serde_json::json!({
        "take": take_file.map(|p| p.display().to_string()),
        "clock_log": clock_log.map(|p| p.display().to_string()),
        "clock_correction": fixed.as_ref().map(|(ppm, from)| serde_json::json!({ "ppm": ppm, "from": from })),
        "bph": cfg.analysis.bph,
        "lift_deg": cfg.analysis.amplitude.lift_deg,
        "masked": masked,
        "stretches": stretches,
        "notch_hz": cfg.analysis.envelope.notch_hz,
        "highpass_hz": cfg.analysis.envelope.highpass_hz,
        "calibre": calibre,
        "escape_teeth": escape_teeth,
        "wheels": wheels,
        "named_wheels": lc.wheels,
        "named_meshes": meshes,
        "wheel_marks": timegrapher_core::steady_views::wheel_marks(&lc.wheels, &meshes),
        "mesh_marks": timegrapher_core::steady_views::mesh_marks(&meshes),
        "reference_lines": reference_lines(&lc.wheels),
        "out": out.display().to_string(),
    });
    let summary = crate::output::to_json(
        "long",
        crate::output::input_read(&files, settings, cfg.analysis.usb_whine),
        &Summary::from(&rep),
    )?;
    let to = out.join("summary.json");
    fs::write(&to, &summary).map_err(|e| format!("{}: {e}", to.display()))?;
    let no_rate = rep.no_rate_text(cfg.analysis.bph);
    let filter = cfg.analysis.usb_whine.said();
    let said = (clock_note, no_rate.as_deref(), filter);
    write_html(&out, &file, &files, (&rep, &length), &lc.wheels, said)?;
    if json {
        println!("{summary}");
    } else {
        print_summary(&rep, &length, &lc.wheels, said);
        println!("Report       {}", out.join("report.html").display());
    }
    Ok(())
}

/// The caveats a take's reading carries beyond the analysis's own, for
/// long and series alike: a lift angle that is the default, breaks it
/// could not list, positions, pauses the clock did not see.
pub(crate) fn add_caveats(
    caveats: &mut Vec<timegrapher_core::measure::Caveat>,
    cfg: &StreamConfig,
    unlisted: Option<timegrapher_core::breaks::Unlisted>,
    positions: Vec<timegrapher_core::measure::Caveat>,
    pauses_unseen: Option<timegrapher_core::measure::Caveat>,
) {
    use timegrapher_core::measure::{add, Caveat};
    if !cfg.analysis.lift_known {
        add(caveats, Caveat::LiftUnknown);
    }
    if let Some(why) = unlisted {
        add(caveats, Caveat::BreaksUnlisted { why });
    }
    for c in positions.into_iter().chain(pauses_unseen) {
        add(caveats, c);
    }
}

/// The beats, amplitude, slices and folds written as CSV to `out`. Their
/// true times are the report's: on `clock`, with each pause in `breaks`
/// the clock didn't see added (#1883).
fn write_tables(
    out: &Path,
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[timegrapher_core::breaks::Break],
    rep: &LongReport,
) -> Result<(), String> {
    let io = |p: PathBuf, r: std::io::Result<()>| r.map_err(|e| format!("{}: {e}", p.display()));
    let cuts = timegrapher_core::clean::Cuts::new(clock, breaks, &[]);
    io(
        out.join("beats.csv"),
        write_watch_beats(&out.join("beats.csv"), log, &cuts, rep),
    )?;
    io(
        out.join("amplitude.csv"),
        write_amplitude(&out.join("amplitude.csv"), log, &cuts, rep),
    )?;
    io(
        out.join("slices.csv"),
        write_slices(&out.join("slices.csv"), rep),
    )?;
    io(
        out.join("folds.csv"),
        write_folds(&out.join("folds.csv"), rep),
    )?;
    Ok(())
}

/// The one-page HTML report written to `out`, titled by the first file:
/// `rep` with the take's length and what was left out of it beside it
/// ([`take_length::length_read_text`]), and what is `said` of its clock,
/// rate and filter ([`crate::report::html`]).
fn write_html(
    out: &Path,
    file: &Path,
    files: &[PathBuf],
    (rep, length): (&LongReport, &str),
    wheels: &[Wheel],
    said: (Option<&str>, Option<&str>, Option<&str>),
) -> Result<(), String> {
    let io = |p: PathBuf, r: std::io::Result<()>| r.map_err(|e| format!("{}: {e}", p.display()));
    let name = file
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("recording");
    // No files for a take kept as its analysis alone: titled by the take.
    let title = match files.len() {
        0 | 1 => name.to_string(),
        n => format!("{name} and {} more", n - 1),
    };
    io(
        out.join("report.html"),
        fs::write(
            out.join("report.html"),
            crate::report::html(&title, (rep, length), wheels, said),
        ),
    )?;
    Ok(())
}

/// The `clock_sources_disagree`, `breaks_unlisted`, `pauses_unseen`, `sides_by_count`,
/// `beat_error_as_size`, `positions` and `sound_gone` caveats in core's short words
/// ([`timegrapher_core::measure::Caveat::short`]), and `coaxial_estimate`
/// in core's sentence, which names the amplitude (#4286), each with its label.
pub(crate) fn caveat_lines(
    caveats: &[timegrapher_core::measure::Caveat],
) -> Vec<(&'static str, String)> {
    use timegrapher_core::measure::Caveat;
    caveats
        .iter()
        .filter_map(|c| {
            let label = match c {
                Caveat::ClockSourcesDisagree { .. } => "Clock",
                Caveat::BreaksUnlisted { .. } => "Breaks",
                Caveat::PausesUnseen { .. } => "Breaks",
                Caveat::SidesByCount { .. } => "Sides",
                Caveat::BeatErrorAsSize => "Conditions",
                Caveat::Positions { .. } => "Positions",
                Caveat::SoundGone => "Positions",
                Caveat::CoaxialEstimate => return Some(("Conditions", c.long(None)?)),
                _ => return None,
            };
            // None of their words use the lift angle or the beats found.
            Some((label, c.short(0.0, 0)?))
        })
        .collect()
}

/// The report without the long arrays, for `summary.json` and `--json`.
#[derive(serde::Serialize)]
struct Summary<'a> {
    duration_s: f64,
    sample_rate: u32,
    bph: Option<u32>,
    lift_deg: f64,
    beats_found: usize,
    clean_fraction: f64,
    clock: &'a Option<ClockFit>,
    /// The take's pauses and jumps, as `LongReport` gives them (#1297).
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    breaks: &'a [timegrapher_core::breaks::Break],
    /// The run's whole fit, its drop's beat error null on a co-axial
    /// (`Escapement::overall_json`, #2313).
    overall: serde_json::Value,
    #[serde(skip_serializing_if = "Escapement::is_swiss_lever")]
    escapement: Escapement,
    beat_error_unlock_ms: Option<f64>,
    rate_p05: Option<f64>,
    rate_p95: Option<f64>,
    amplitude_deg: Option<f64>,
    amplitude_p05: Option<f64>,
    amplitude_p95: Option<f64>,
    rate_periods: Vec<SlimComponent>,
    amplitude_periods: Vec<SlimComponent>,
    caveats: &'a [timegrapher_core::measure::Caveat],
}

#[derive(serde::Serialize)]
struct SlimComponent {
    period_s: f64,
    resolution_s: f64,
    significance: f64,
    beyond_simulated: bool,
    harmonics: u8,
    explained: f64,
    /// s/d for rate, degrees for amplitude.
    peak_to_peak: f64,
    /// Rate only: peak-to-peak of the folded timing, ms.
    timing_peak_to_peak_ms: Option<f64>,
    /// The size to show and its unit: `peak_to_peak`, except that a rate
    /// cycle shorter than 30 s is stated as its timing swing in ms.
    size: f64,
    size_unit: &'static str,
    wheel: Option<String>,
    nearest_wheel: Option<(String, f64)>,
    /// Rate only: [`session::amplitude_swings_too`].
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'static str>,
}

fn slim(
    c: &Component,
    ptp: f64,
    timing_ms: Option<f64>,
    (size, size_unit): (f64, &'static str),
) -> SlimComponent {
    SlimComponent {
        period_s: c.period_s,
        resolution_s: c.resolution_s,
        significance: c.significance,
        beyond_simulated: c.beyond_simulated,
        harmonics: c.harmonics,
        explained: c.explained,
        peak_to_peak: ptp,
        timing_peak_to_peak_ms: timing_ms,
        size,
        size_unit,
        wheel: c.wheel.clone(),
        nearest_wheel: c.nearest_wheel.clone(),
        note: None,
    }
}

impl<'a> From<&'a LongReport> for Summary<'a> {
    fn from(r: &'a LongReport) -> Self {
        Summary {
            duration_s: r.duration_s,
            sample_rate: r.sample_rate,
            bph: r.bph,
            lift_deg: r.lift_deg,
            beats_found: r.beats_found,
            clean_fraction: r.clean_fraction,
            clock: &r.clock,
            breaks: &r.breaks,
            overall: r.overall_json(),
            escapement: r.escapement,
            beat_error_unlock_ms: r.beat_error_unlock_ms,
            rate_p05: r.rate_p05,
            rate_p95: r.rate_p95,
            amplitude_deg: r.amplitude_deg,
            amplitude_p05: r.amplitude_p05,
            amplitude_p95: r.amplitude_p95,
            caveats: &r.caveats,
            rate_periods: r
                .rate_components
                .iter()
                .map(|c| SlimComponent {
                    note: session::amplitude_swings_too(r, &c.component),
                    ..slim(
                        &c.component,
                        c.rate_swing_s_per_day,
                        Some(c.timing_swing_ms),
                        c.size(),
                    )
                })
                .collect(),
            amplitude_periods: r
                .amplitude
                .components
                .iter()
                .map(|c| slim(c, c.peak_to_peak, None, (c.peak_to_peak, "deg")))
                .collect(),
        }
    }
}

pub fn false_alarm(sig: f64) -> String {
    if sig > 300.0 {
        "<1e-300".into()
    } else {
        format!("{:.0e}", 10f64.powf(-sig))
    }
}

fn opt(v: Option<f64>, digits: usize) -> String {
    v.map_or("-".into(), |x| fixed_text(x, digits))
}

/// The run's rate over the whole take, to 0.1 s/d (math standards
/// section 11, #2094): "+16.5". The text and the HTML report both write it.
pub(crate) fn rate_text(rate_s_per_day: f64) -> String {
    signed(Some(rate_s_per_day), base_digits::RATE)
}

/// One end of the slices' 5th to 95th percentile rate range, to 1 s/d
/// (math standards section 11, #2094): "-19", "+8".
pub(crate) fn range_text(rate_s_per_day: Option<f64>) -> String {
    signed(rate_s_per_day, base_digits::RATE_RANGE)
}

/// The run's amplitude, its median and its slices' range, to 1° with the
/// degree sign (#2094), said the same in the text and the HTML report:
/// "269° median; slices from 255° to 270°".
pub(crate) fn amplitude_text(r: &LongReport) -> String {
    use timegrapher_core::steadiness::SeriesKind;
    let deg = |v: Option<f64>| v.map_or("-".into(), |x| SeriesKind::Amplitude.fmt(x));
    format!(
        "{} median; slices from {} to {}",
        deg(r.amplitude_deg),
        deg(r.amplitude_p05),
        deg(r.amplitude_p95)
    )
}

/// The lift the run's amplitudes were worked out from, said the same in
/// the text and the HTML (#1881).
pub(crate) fn lift_of(r: &LongReport) -> String {
    let known = !r
        .caveats
        .contains(&timegrapher_core::measure::Caveat::LiftUnknown);
    timegrapher_core::measure::lift_words(r.lift_deg, known)
}

/// ", N bph" for the beat rate a report gives, or nothing where it
/// gives none: on Auto with no regular beat heard (Norm on #2738).
pub(crate) fn bph_words(bph: Option<u32>) -> String {
    bph.map_or_else(String::new, |b| format!(", {b} bph"))
}

/// " at N bph" for the beat rate a reading gives, or nothing where it
/// gives none, as [`bph_words`] (Norm on #2738).
pub(crate) fn at_bph_words(bph: Option<u32>) -> String {
    bph.map_or_else(String::new, |b| format!(" at {b} bph"))
}

/// `length`: the take's length ([`Read::length_s`]), its sound, not the
/// report's span on true time (#2351), and what was left out of it.
/// `no_rate`: what the report says in its rate's place where it gives no
/// rate in s/d ([`LongReport::no_rate_text`]). `filter`: the USB whine filter's words
/// where the take was read through it (`UsbWhine::said`).
fn print_summary(
    r: &LongReport,
    length: &str,
    wheels: &[Wheel],
    (clock_note, no_rate, filter): (Option<&str>, Option<&str>, Option<&str>),
) {
    println!(
        "Recording    {} at {} Hz{}, {} beats ({}% clean)",
        length,
        r.sample_rate,
        bph_words(r.bph),
        r.beats_found,
        fixed_text(r.clean_fraction * 100.0, 1)
    );
    match (&r.clock, clock_note) {
        (Some(c), Some(note)) => println!(
            "Clock        {}; corrected with the steady error {note}",
            clock::card_error_words(c.ppm, Some(c.ppm_sd), "true time"),
        ),
        (Some(c), None) if !c.corrects() => println!(
            "Clock        not calibrated: {}",
            c.withheld.map(|w| w.note()).unwrap_or_default()
        ),
        (Some(c), None) => println!(
            "Clock        {}; corrected from {} entries, {} ms rms{}",
            clock::card_error_words(c.ppm, Some(c.ppm_sd), "the computer's clock"),
            c.points,
            fixed_text(c.residual_ms, 1),
            if c.tracks_drift { ", drift followed" } else { "" }
        ),
        (None, _) => println!("Clock        not calibrated: rates are read on the sound card's clock, whose error is not measured here (--clock, or a card error stored with `timegrapher clock`, corrects it)"),
    }
    if r.clock.as_ref().is_some_and(|c| c.corrects()) {
        println!("             tg, and a session's reference rates, read on the sound card's clock: add the error above to compare");
    }
    if let Some(said) = filter {
        println!("Filter       {said}");
    }
    // No regular beat: the sentence alone, as `analyze` gives it.
    if let Some(line) = no_rate.filter(|_| r.no_watch().is_some()) {
        println!("{line}");
        return;
    }
    match (&r.overall, no_rate) {
        (_, Some(line)) => println!("Rate         {line}"),
        (Some(f), None) => println!(
            "Rate         {} s/d {}; {} slices from {} to {} s/d (5th-95th pct)",
            rate_text(f.rate_s_per_day),
            timegrapher_core::longrun::RUN_RATE_IS,
            crate::report::slice_name(r.slice_s),
            range_text(r.rate_p05),
            range_text(r.rate_p95)
        ),
        (None, None) => println!("Rate         not enough clean beats to fit"),
    }
    if let Some(f) = &r.overall {
        println!(
            "Beat error   {}",
            crate::beat_error_text(
                r.beat_error_unlock_ms,
                r.escapement.drop_beat_error(f.beat_error_ms),
                &r.caveats
            )
        );
    }
    for (label, line) in caveat_lines(&r.caveats) {
        println!("{label:<13}{line}");
    }
    println!("Amplitude    {} ({})", amplitude_text(r), lift_of(r));
    print_cycles(r, wheels);
}

/// The periodic changes in rate and amplitude, one line each. A rate line
/// gives no share (Norm on #2100): "–", and why is said once.
fn print_cycles(r: &LongReport, wheels: &[Wheel]) {
    let line = |c: &Component, size: String, share: Option<f64>| {
        let share = share.map_or("–".into(), |p| format!("{}%", fixed_text(p, 0)));
        println!(
            "  {:>9} s ±{:<6} {:<35} explains {:>4}  false alarm {:<7}  {}",
            fixed_text(c.period_s, 2),
            fixed_text(c.resolution_s, 2),
            size,
            share,
            false_alarm_text(c.significance, c.beyond_simulated, false_alarm),
            longterm::wheel_note(c, wheels)
        );
    };
    let shortest = |s: &timegrapher_core::longterm::Search| println!("  {}", s.shortest_text());
    let level =
        timegrapher_core::steady_views::false_alarm_level(LongConfig::default().false_alarm);
    println!("Periodic changes in rate (the rate read from the beats, not 10 s readings):");
    shortest(&r.timing.search);
    if r.rate_components.is_empty() && r.timing.search.searched() {
        println!("  none named ({level}, held across the take's tests)");
    }
    for c in &r.rate_components {
        let (size, unit) = c.size();
        line(&c.component, session::size_words(size, unit), None);
        if let Some(note) = session::amplitude_swings_too(r, &c.component) {
            println!("    {note}");
        }
    }
    if !r.rate_components.is_empty() {
        println!("  {}", session::RATE_SHARE_NOTE);
    }
    if let Some(note) = session::long_timing_swing_note(r) {
        println!("  {note}");
    }
    println!("Periodic changes in amplitude:");
    shortest(&r.amplitude.search);
    if r.amplitude.components.is_empty() && r.amplitude.search.searched() {
        println!("  none named ({level}, held across the take's tests)");
    }
    for c in &r.amplitude.components {
        line(
            c,
            session::size_words(c.peak_to_peak, "deg"),
            Some(c.explained * 100.0),
        );
    }
}

/// The beats of a watch, written as [`write_beats`] writes them: none
/// where the report hears no regular beat, or none yet while its verdict
/// waits (`LongReport::heard_as_watch`), as its peaks are no watch's
/// (`measure::watch_beats`, Norm on #2738), so the file has its header
/// alone.
fn write_watch_beats(
    p: &Path,
    log: &BeatLog,
    cuts: &timegrapher_core::clean::Cuts,
    rep: &LongReport,
) -> std::io::Result<()> {
    if rep.heard_as_watch() {
        return write_beats(p, log, cuts);
    }
    let mut w = BufWriter::new(File::create(p)?);
    writeln!(w, "{BEATS_HEADER}")?;
    w.flush()
}

/// The header of `beats.csv`.
const BEATS_HEADER: &str = "index,time_s,true_time_s,quality";

fn write_beats(
    p: &Path,
    log: &BeatLog,
    cuts: &timegrapher_core::clean::Cuts,
) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(p)?);
    writeln!(w, "{BEATS_HEADER}")?;
    for b in &log.beats {
        writeln!(
            w,
            "{},{:.6},{:.6},{:.3}",
            b.index,
            b.time,
            cuts.true_time(b.time),
            b.quality
        )?;
    }
    w.flush()
}

/// The amplitude windows' figures, none where the report gives no
/// amplitude (no regular beat heard, `LongReport::withholds`).
fn write_amplitude(
    p: &Path,
    log: &BeatLog,
    cuts: &timegrapher_core::clean::Cuts,
    rep: &LongReport,
) -> std::io::Result<()> {
    let heard = !rep.withholds(timegrapher_core::steadiness::SeriesKind::Amplitude);
    let mut w = BufWriter::new(File::create(p)?);
    writeln!(
        w,
        "start_s,end_s,true_start_s,even_deg,odd_deg,beat_error_ms,beat_error_unlock_ms"
    )?;
    for a in log.amplitude_windows.iter().filter(|_| heard) {
        writeln!(
            w,
            "{:.3},{:.3},{:.3},{},{},{},{}",
            a.start_s,
            a.end_s,
            cuts.true_time(a.start_s),
            a.even_deg.map_or(String::new(), |v| format!("{v:.1}")),
            a.odd_deg.map_or(String::new(), |v| format!("{v:.1}")),
            log.escapement
                .drop_beat_error(a.beat_error_ms)
                .map_or(String::new(), |v| format!("{v:.3}")),
            a.beat_error_unlock_ms
                .map_or(String::new(), |v| format!("{v:.3}"))
        )?;
    }
    w.flush()
}

fn write_slices(p: &Path, r: &LongReport) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(p)?);
    writeln!(
        w,
        "start_s,end_s,rate_s_per_day,beat_error_ms,beat_error_unlock_ms,amplitude_deg"
    )?;
    for s in &r.slices {
        writeln!(
            w,
            "{:.1},{:.1},{},{},{},{}",
            s.start_s,
            s.end_s,
            opt(s.rate_s_per_day, 2),
            opt(s.beat_error_ms, 3),
            opt(s.beat_error_unlock_ms, 3),
            opt(s.amplitude_deg, 1)
        )?;
    }
    w.flush()
}

fn write_folds(p: &Path, r: &LongReport) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(p)?);
    writeln!(w, "series,period_s,phase,mean,shape,unit")?;
    for c in &r.rate_components {
        let n = c.rate_shape.len();
        for (i, v) in c.rate_shape.iter().enumerate() {
            writeln!(
                w,
                "rate,{:.3},{:.4},,{:.3},s/d",
                c.component.period_s,
                (i as f64 + 0.5) / n as f64,
                v
            )?;
        }
    }
    for c in &r.amplitude.components {
        let n = c.shape.len();
        for (i, (m, s)) in c.fold.profile.iter().zip(&c.shape).enumerate() {
            writeln!(
                w,
                "amplitude,{:.3},{:.4},{:.3},{:.3},deg",
                c.period_s,
                (i as f64 + 0.5) / n as f64,
                m,
                s
            )?;
        }
    }
    w.flush()
}

#[cfg(test)]
mod recording_order_tests {
    use super::*;

    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("tg-cli-order-{}-{n}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            for name in ["part10.wav", "part2.FLAC", "part1.wav", "notes.txt"] {
                fs::write(path.join(name), []).unwrap();
            }
            fs::create_dir(path.join("directory.wav")).unwrap();
            Self(path)
        }
        fn manifest(&self, text: &str) {
            fs::write(self.0.join("session.toml"), text).unwrap();
        }
        fn names(&self) -> Vec<String> {
            expand_dirs(std::slice::from_ref(&self.0))
                .unwrap()
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn directory_expansion_uses_typed_manifest_then_natural_order() {
        let folder = Folder::new();
        assert_eq!(folder.names(), ["part1.wav", "part2.FLAC", "part10.wav"]);
        folder.manifest("[[recording]]\nfile='part10.wav'\nposition='DU'\nstart_s=0\nend_s=1\n\n[[recording]]\nfile='part10.wav'\nposition='DD'\nstart_s=1\nend_s=2\n\n[[recording]]\nfile='part2.FLAC'\n");
        assert_eq!(folder.names(), ["part10.wav", "part2.FLAC", "part1.wav"]);
    }

    #[test]
    fn invalid_manifest_falls_back_without_changing_session_validation() {
        let folder = Folder::new();
        for text in [
            "[[recording]",
            "unknown_field=true\n[[recording]]\nfile='part10.wav'\n",
            "[[recording]]\nposition='DU'\n",
        ] {
            folder.manifest(text);
            assert_eq!(
                folder.names(),
                ["part1.wav", "part2.FLAC", "part10.wav"],
                "{text}"
            );
        }
    }

    #[test]
    fn missing_nested_and_whole_folder_entries_do_not_hide_direct_files() {
        let folder = Folder::new();
        fs::create_dir(folder.0.join("nested")).unwrap();
        fs::write(folder.0.join("nested/part2.FLAC"), []).unwrap();
        folder.manifest("[[recording]]\nfile='.'\n\n[[recording]]\nfile='missing.wav'\n\n[[recording]]\nfile='nested/part2.FLAC'\n\n[[recording]]\nfile='part10.wav'\n");
        assert_eq!(folder.names(), ["part10.wav", "part1.wav", "part2.FLAC"]);
        // read_one also expands base.join(".") for a whole-folder entry.
        assert_eq!(
            expand_dirs(&[folder.0.join(".")]).unwrap(),
            ["part10.wav", "part1.wav", "part2.FLAC"].map(|name| folder.0.join(name))
        );
    }

    #[test]
    fn explicit_argument_order_and_repetitions_survive_folder_expansion() {
        let folder = Folder::new();
        let first = folder.0.join("part10.wav");
        let last = folder.0.join("not-present.anything");
        let input = [first.clone(), folder.0.clone(), first.clone(), last.clone()];
        assert_eq!(
            expand_dirs(&input).unwrap(),
            [
                first.clone(),
                folder.0.join("part1.wav"),
                folder.0.join("part2.FLAC"),
                first.clone(),
                first,
                last
            ]
        );
    }

    #[test]
    fn causal_natural_order_without_audio_named_directories() {
        let folder = Folder::new();
        fs::remove_dir(folder.0.join("directory.wav")).unwrap();
        // No manifest or audio-named directory: only numeric order differs.
        assert_eq!(folder.names(), ["part1.wav", "part2.FLAC", "part10.wav"]);
    }

    #[test]
    fn causal_manifest_precedence_with_matching_lexical_and_natural_names() {
        let folder = Folder::new();
        fs::remove_dir(folder.0.join("directory.wav")).unwrap();
        for name in ["part1.wav", "part2.FLAC", "part10.wav"] {
            fs::remove_file(folder.0.join(name)).unwrap();
        }
        for name in ["alpha.wav", "beta.wav", "gamma.wav"] {
            fs::write(folder.0.join(name), []).unwrap();
        }
        folder.manifest("[[recording]]\nfile='gamma.wav'\n");
        // Lexical and natural order agree; only manifest precedence differs.
        assert_eq!(folder.names(), ["gamma.wav", "alpha.wav", "beta.wav"]);
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;
    use serde_json::json;
    use timegrapher_core::calibre_store::Catalog;

    fn user() -> UserCalibres {
        serde_json::from_value(json!({
            "schema": calibre_store::SCHEMA,
            "custom": [{"name": "Bench 44", "aliases": ["Workshop-A"], "bph": 21600,
                "lift_angle_deg": 44.0, "escape_teeth": 20,
                "wheels": [{"name":"escape wheel","period_s":8.0},{"name":"third wheel","period_s":123.0}]}],
            "wheels": [{"calibre":"Rolex 3235","name":"third wheel","period_s":241.0}],
        })).unwrap()
    }

    fn pairs(wheels: Vec<Wheel>) -> Vec<(String, f64)> {
        wheels.into_iter().map(|w| (w.name, w.period_s)).collect()
    }

    #[test]
    fn catalogue_custom_alias_resolves_discovered_values_and_wheels() {
        let user = user();
        let cat = Catalog::new(&user);
        let discovered = cat.find("workshop a").unwrap();
        let train = Train {
            calibre: Some("workshop a"),
            escape_teeth: None,
        }
        .resolve_with(&user)
        .unwrap();
        let c = train.calibre.as_ref().unwrap();
        assert_eq!(c.name, discovered.name());
        assert_eq!(c.bph, Some(21600));
        assert_eq!(c.lift_angle_deg, Some(44.0));
        assert_eq!(c.escape_teeth, Some(20));
        assert_eq!(pairs(train.wheels(21600)), pairs(cat.wheels(discovered)));
        assert!(
            Train {
                calibre: Some("workshop a"),
                escape_teeth: None
            }
            .calibre()
            .is_err(),
            "legacy session adapter remains deliberately separate"
        );
    }

    #[test]
    fn lift_comes_from_the_flag_then_the_calibre_then_the_default() {
        let user = user();
        let named = Train {
            calibre: Some("workshop a"),
            escape_teeth: None,
        }
        .resolve_with(&user)
        .unwrap();
        assert_eq!(named.lift_deg(None), 44.0);
        assert_eq!(named.lift_deg(Some(50.0)), 50.0);
        let none = Train {
            calibre: None,
            escape_teeth: None,
        }
        .resolve_with(&user)
        .unwrap();
        assert_eq!(none.lift_deg(None), take::DEFAULT_LIFT_DEG);
        assert_eq!(
            none.lift_default_note(None).as_deref(),
            Some("note: lift 52°, the default; calibre not set")
        );
        assert_eq!(named.lift_default_note(None), None);
        assert_eq!(none.lift_default_note(Some(50.0)), None);
    }

    #[test]
    fn a_calibre_without_a_lift_figure_falls_back_and_says_so() {
        let mut user = user();
        user.custom[0].lift_angle_deg = None;
        let train = Train {
            calibre: Some("workshop a"),
            escape_teeth: None,
        }
        .resolve_with(&user)
        .unwrap();
        assert_eq!(train.lift_deg(None), take::DEFAULT_LIFT_DEG);
        assert_eq!(train.lift_deg(Some(48.0)), 48.0);
        assert_eq!(
            train.lift_default_note(None).as_deref(),
            Some("note: lift 52°, the default; the calibre's lift angle is not in the table")
        );
    }

    #[test]
    fn catalogue_custom_name_shadow_uses_existing_catalogue_precedence() {
        let mut user = user();
        user.custom[0].aliases.push("ETA 2824-2".into());
        let entry = Catalog::new(&user).find("ETA 2824-2").unwrap();
        assert!(entry.is_custom());
        let resolved = Train {
            calibre: Some("ETA 2824-2"),
            escape_teeth: None,
        }
        .resolve_with(&user)
        .unwrap();
        let c = resolved.calibre.as_ref().unwrap();
        assert_eq!(c.name, entry.name());
        assert_eq!(c.lift_angle_deg, Some(44.0));
        assert_eq!(
            pairs(resolved.wheels(21600)),
            pairs(Catalog::new(&user).wheels(entry))
        );
    }

    #[test]
    fn catalogue_snapshot_is_owned_and_shipped_overrides_match_discovery() {
        let mut user = user();
        let train = Train {
            calibre: Some("Rolex 3235"),
            escape_teeth: None,
        }
        .resolve_with(&user)
        .unwrap();
        let discovery = Catalog::new(&user).wheels(Catalog::new(&user).find("Rolex 3235").unwrap());
        let effective = pairs(train.wheels(28800));
        assert!(effective.contains(&("third wheel".into(), 241.0)));
        for wheel in discovery {
            assert!(effective.contains(&(wheel.name, wheel.period_s)));
        }
        user.wheels[0].period_s = 999.0;
        assert_eq!(
            pairs(train.wheels(28800)),
            effective,
            "no store reread during analysis"
        );
        let custom = Train {
            calibre: Some("Workshop-A"),
            escape_teeth: Some(15),
        }
        .resolve_with(&user)
        .unwrap();
        assert!(
            pairs(custom.wheels(21600)).contains(&("escape wheel".into(), 8.0)),
            "long/series retain their named-wheel precedence"
        );
        let overridden = pairs(custom.analysis_wheels(21600));
        assert!(!overridden.contains(&("escape wheel".into(), 8.0)));
        let expected = standard_wheels(21600, 15)
            .into_iter()
            .find(|w| w.name == "escape wheel")
            .unwrap();
        assert!(overridden.contains(&(expected.name, expected.period_s)));
        assert!(overridden.contains(&("third wheel".into(), 123.0)));
    }

    #[test]
    fn catalogue_empty_store_preserves_every_shipped_train_and_defaults() {
        let empty = UserCalibres::default();
        // Every shipped calibre, each on whichever core is free.
        timegrapher_core::cores::on_every_core(calibres::all(), |c| {
            let bph = c.bph.unwrap_or(28800);
            for teeth in [None, Some(15), Some(20)] {
                let train = Train {
                    calibre: Some(&c.calibre),
                    escape_teeth: teeth,
                };
                let resolved = ResolvedTrain {
                    calibre: take::calibre_named(&c.calibre, &empty),
                    escape_teeth: teeth,
                };
                assert_eq!(
                    pairs(resolved.wheels(bph)),
                    pairs(train.wheels_for(Some(c), bph)),
                    "{} {teeth:?}",
                    c.calibre
                );
            }
        });
        for teeth in [None, Some(15), Some(20)] {
            let train = Train {
                calibre: None,
                escape_teeth: teeth,
            };
            assert_eq!(
                pairs(train.resolve_with(&empty).unwrap().wheels(28800)),
                pairs(train.wheels(28800).unwrap())
            );
        }
        assert!(Train {
            calibre: Some("not a calibre"),
            escape_teeth: None
        }
        .resolve_with(&empty)
        .is_err());
        let mut partial = empty;
        partial
            .custom
            .push(serde_json::from_value(json!({"name":"Partial","wheels":[]})).unwrap());
        let train = Train {
            calibre: Some("Partial"),
            escape_teeth: None,
        }
        .resolve_with(&partial)
        .unwrap();
        assert!(train.calibre.as_ref().unwrap().bph.is_none());
        assert!(train.wheels(28800).is_empty(), "no escape wheel is guessed");
        // The row's own teeth name it, even with no wheel or beat rate given.
        partial.custom.push(
            serde_json::from_value(json!({"name":"Teeth","escape_teeth":20,"wheels":[]})).unwrap(),
        );
        let train = Train {
            calibre: Some("Teeth"),
            escape_teeth: None,
        }
        .resolve_with(&partial)
        .unwrap();
        assert_eq!(
            pairs(train.wheels(28800)),
            [("escape wheel".to_string(), 5.0)]
        );
    }
}

#[cfg(test)]
mod caveat_tests {
    use super::caveat_lines;
    use timegrapher_core::measure::Caveat;

    /// Long's and series' text say the caveats they have no line of their
    /// own for in core's short words, each with its label.
    #[test]
    fn caveats_with_no_line_of_their_own_are_said_in_cores_words() {
        let lines = caveat_lines(&[
            Caveat::ClockSourcesDisagree {
                usb_ppm: 120.0,
                log_ppm: 20.0,
                log_ppm_sd: 2.0,
                against: Default::default(),
            },
            Caveat::LiftUnknown,
            Caveat::BreaksUnlisted {
                why: timegrapher_core::breaks::Unlisted::Unreadable,
            },
            Caveat::BeatErrorAsSize,
            Caveat::Positions { count: 3 },
        ]);
        assert_eq!(
            lines,
            [
                ("Clock", "USB lines and clock log 100 ppm apart".to_string()),
                ("Breaks", "breaks from the clock log".to_string()),
                (
                    "Conditions",
                    "beat error given as a size: its sign differs either side of a cut".to_string()
                ),
                (
                    "Positions",
                    "3 positions: a rate change with position can read as one with amplitude"
                        .to_string()
                ),
            ]
        );
    }
}

#[cfg(test)]
mod take_tests {
    use super::*;
    use timegrapher_core::synth::{generate, SynthConfig};

    /// A take folder: two minutes of a watch at 3 s/d with a bump of the
    /// stand from 50 to 56 s, and `session` as its session file.
    fn take(name: &str, session: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tg-long-take-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let audio = generate(
            &SynthConfig {
                duration_s: 120.0,
                rate_s_per_day: 3.0,
                ..Default::default()
            },
            |_| 280.0,
            |t| {
                if (50.0..56.0).contains(&t) {
                    4000.0
                } else {
                    3.0
                }
            },
        );
        audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
        // The recorder's clock log: system time against bytes written, a
        // line every 10 s, the card on time.
        let fs_hz = audio.sample_rate as f64;
        let log: String = (0..=12)
            .map(|i| {
                let t = i as f64 * 10.0;
                format!("{:.3} {}\n", 1.79e9 + t, 44 + (t * fs_hz) as u64 * 2)
            })
            .collect();
        fs::write(dir.join("clock.csv"), log).unwrap();
        fs::write(dir.join(take::MANIFEST), session).unwrap();
        dir
    }

    fn read_take(dir: &Path) -> Read {
        read(
            std::slice::from_ref(&dir.to_path_buf()),
            ClockArgs {
                log: None,
                device: None,
                card_ppm: None,
            },
            &StreamConfig::default(),
            None,
            Train {
                calibre: None,
                escape_teeth: None,
            },
        )
        .unwrap()
    }

    /// A sound file inside a take is read as the take reads it, as the app
    /// opens it: its folder's session file gives the lift angle, beat rate
    /// and stretches, not the 52° default (#1573). A sound file its
    /// folder's session file doesn't list is read on its own.
    #[test]
    fn a_sound_file_in_a_take_folder_is_read_with_its_session_file() {
        let dir = take(
            "file-in-take",
            "bph = 28800\nlift = 55\n\n\
             [[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
        );
        let folder = read_take(&dir);
        let file = read_take(&dir.join("take.wav"));
        assert_eq!(file.take, folder.take);
        assert_eq!(file.cfg.analysis.amplitude.lift_deg, 55.0);
        assert!(file.cfg.analysis.lift_known);
        assert_eq!(file.cfg.analysis.bph, Some(28800));
        assert_eq!(file.stretches, folder.stretches);
        assert_eq!(file.log.beats.len(), folder.log.beats.len());
        fs::copy(dir.join("take.wav"), dir.join("other.wav")).unwrap();
        let other = read_take(&dir.join("other.wav"));
        assert_eq!(other.take, None);
        assert_eq!(other.cfg.analysis.amplitude.lift_deg, 52.0);
    }

    /// A take saved by the app, one entry per position over one recording,
    /// is read with its session file's beat rate, lift angle, escape
    /// teeth, wheels, card_ppm_fast and masks, as `session` reads it.
    #[test]
    fn a_take_folder_is_read_with_its_session_file() {
        let dir = take(
            "settings",
            "bph = 28800\nlift = 49\nescape_teeth = 20\ncard_ppm_fast = -20.0\n\
             wheels = { \"third wheel\" = 450.0 }\n\n\
             [[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 60.0\nmasked = [[49.0, 57.0]]\n\n\
             [[recording]]\nfile = \"take.wav\"\nposition = \"CU\"\nstart_s = 60.0\nmasked = [[49.0, 57.0]]\n",
        );
        let r = read_take(&dir);
        assert_eq!(r.take.as_deref(), Some(dir.join(take::MANIFEST).as_path()));
        assert_eq!(r.cfg.analysis.bph, Some(28800));
        assert_eq!(r.cfg.analysis.amplitude.lift_deg, 49.0);
        assert!(r.cfg.analysis.lift_known);
        assert_eq!(r.cfg.analysis.escape_teeth, 20);
        assert_eq!(r.escape_teeth, Some(20));
        assert_eq!(r.log.lift_deg, 49.0);
        assert_eq!(r.wheels[0].name, "third wheel");
        assert_eq!(r.masked, vec![(49.0, 57.0)]);
        // Each position from the end of its settling, joined: the mask is
        // 29 s to 37 s into the first stretch, read from 20 s.
        assert_eq!(
            r.stretches,
            Some(vec![(take::SETTLE_S, 60.0), (60.0 + take::SETTLE_S, 120.0)])
        );
        assert!(
            !r.log.beats.iter().any(|b| (29.0..37.0).contains(&b.time)),
            "a beat in the mask"
        );
        // And it is cut at both ends, as `session` cuts it (#1185).
        for at in [29.0, 37.0] {
            assert!(
                r.breaks
                    .iter()
                    .any(|b| (b.audio_s - at).abs() < 0.01 && b.gap_s == 0.0),
                "no cut at {at}: {:?}",
                r.breaks
            );
        }
        let clock = r.clock.unwrap();
        assert_eq!(clock.ppm, Some(-20.0));
        assert!(clock.from.contains("card_ppm"), "{}", clock.from);
        assert_eq!(r.clock_log, None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The clock log the entries name puts the readings on its clock,
    /// before any card_ppm_fast; a log given with --clock comes first.
    #[test]
    fn a_take_folder_is_read_on_its_clock_log() {
        let dir = take(
            "clock",
            "card_ppm_fast = -20.0\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nclock = \"clock.csv\"\n",
        );
        let r = read_take(&dir);
        let clock = r.clock.unwrap();
        assert_eq!(clock.ppm, None);
        assert!(clock.from.contains("clock.csv"), "{}", clock.from);
        assert!(clock.fit.ppm.abs() < 1.0, "{}", clock.fit.ppm);
        assert_eq!(r.clock_log, Some(dir.join("clock.csv")));
        // Read from the end of its settling, as `session` and the app read
        // it: the first 20 s are left out.
        assert_eq!(r.stretches, Some(vec![(take::SETTLE_S, 120.0)]));
        assert!(r.log.beats[0].time < 1.0, "{:?}", r.log.beats[0]);
        assert!((r.log.duration_s - (120.0 - take::SETTLE_S)).abs() < 0.01);
        assert!(!r.cfg.analysis.lift_known);
        assert_eq!(r.pauses_unseen, None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A pause the take lists but its clock log shows no gap at adds no
    /// time read in stretches, and is said there as it is read whole
    /// (#646): its caveat goes where its figure goes.
    #[test]
    fn a_take_folder_says_a_pause_its_clock_log_did_not_see() {
        let dir = take(
            "unseen",
            "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nclock = \"clock.csv\"\n",
        );
        fs::write(
            dir.join(take::RECORD),
            r#"{"breaks": [{"audio_s": 70.0, "gap_s": 30.0}]}"#,
        )
        .unwrap();
        let r = read_take(&dir);
        assert_eq!(r.stretches, Some(vec![(take::SETTLE_S, 120.0)]));
        assert_eq!(
            r.pauses_unseen,
            Some(timegrapher_core::measure::Caveat::PausesUnseen { count: 1 })
        );
        // No time counted for it: the stretch reads its 100 s.
        assert!((r.log.duration_s - (120.0 - take::SETTLE_S)).abs() < 0.01);
        let _ = fs::remove_dir_all(&dir);
    }

    /// `--json` and `summary.json` give the take's breaks, as the report
    /// has them (#1297): a pause the take lists, with no clock log to
    /// doubt it, is a break with its gap.
    #[test]
    fn the_summary_gives_the_takes_breaks() {
        let dir = take(
            "summary-breaks",
            "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
        );
        fs::remove_file(dir.join("clock.csv")).unwrap();
        fs::write(
            dir.join(take::RECORD),
            r#"{"breaks": [{"audio_s": 70.0, "gap_s": 30.0}]}"#,
        )
        .unwrap();
        let out = dir.join("out");
        run(
            std::slice::from_ref(&dir),
            ClockArgs {
                log: None,
                device: None,
                card_ppm: None,
            },
            &StreamConfig::default(),
            None,
            Train {
                calibre: None,
                escape_teeth: None,
            },
            &[],
            Some(out.clone()),
            false,
        )
        .unwrap();
        let summary: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(out.join("summary.json")).unwrap()).unwrap();
        let breaks = summary["breaks"].as_array().expect("breaks given");
        // The bump, where no watch is heard, is cut at both ends (#3493).
        let gaps: Vec<_> = breaks.iter().map(|b| b["gap_s"].as_f64()).collect();
        assert_eq!(gaps, [Some(0.0), Some(30.0), Some(0.0)], "{breaks:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod csv_time_tests {
    use super::*;
    use timegrapher_core::beats::Beat;
    use timegrapher_core::breaks::Break;

    /// Beats every 0.2 s of audio from 0 to `to` s.
    fn log_to(to: f64) -> BeatLog {
        BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: to,
            bph: 18_000,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: (0..)
                .map(|i| Beat {
                    index: i,
                    time: i as f64 * 0.2,
                    quality: 1.0,
                })
                .take_while(|b| b.time < to)
                .collect(),
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        }
    }

    /// beats.csv's `true_time_s` at audio second `t`, as `write_tables`
    /// writes it.
    fn csv_true_time(log: &BeatLog, clock: Option<&ClockFit>, breaks: &[Break], t: f64) -> f64 {
        let dir =
            std::env::temp_dir().join(format!("tg-csv-{}-{}", std::process::id(), clock.is_some()));
        fs::create_dir_all(&dir).unwrap();
        let cuts = timegrapher_core::clean::Cuts::new(clock, breaks, &[]);
        let p = dir.join("beats.csv");
        write_beats(&p, log, &cuts).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        text.lines()
            .skip(1)
            .map(|l| {
                l.split(',')
                    .map(|f| f.parse::<f64>().unwrap())
                    .collect::<Vec<_>>()
            })
            .find(|f| (f[1] - t).abs() < 1e-6)
            .map(|f| f[2])
            .unwrap_or_else(|| panic!("no beat at {t} s"))
    }

    /// With no clock log, a 30 s pause at audio second 60 puts a beat at
    /// audio second 65 at 95 s, in the CSV as in the report (#1883).
    #[test]
    fn a_pause_moves_the_csv_true_time_as_the_report_does() {
        let log = log_to(120.0);
        let breaks = [Break {
            audio_s: 60.0,
            gap_s: 30.0,
        }];
        assert!((csv_true_time(&log, None, &breaks, 59.0) - 59.0).abs() < 1e-6);
        assert!((csv_true_time(&log, None, &breaks, 65.0) - 95.0).abs() < 1e-6);
        let r = longrun::analyse_with_breaks(&log, None, &breaks, &LongConfig::default());
        assert!((r.duration_s - 150.0).abs() < 1e-6, "{}", r.duration_s);
    }

    /// With a clock log that saw the pause, its gap is the log's and is
    /// not added again: the CSV's true time is the log's.
    #[test]
    fn a_pause_the_clock_log_saw_is_counted_once() {
        let k = 1.0 + 20e-6;
        let mut pairs: Vec<(f64, f64)> = (0..=30)
            .map(|i| (i as f64 * 10.0, 1.79e9 + i as f64 * 10.0 * k))
            .collect();
        pairs.extend((0..30).map(|i| {
            let t = 305.1 + i as f64 * 10.0;
            (t, 1.79e9 + t * k + 30.0)
        }));
        let clock = ClockFit::new(&pairs).unwrap();
        let log = log_to(500.0);
        let breaks = [Break {
            audio_s: 305.0,
            gap_s: 30.0,
        }];
        for t in [100.0, 400.0] {
            let got = csv_true_time(&log, Some(&clock), &breaks, t);
            let want = timegrapher_core::clean::Cuts::new(Some(&clock), &breaks, &[]).true_time(t);
            assert!((got - want).abs() < 1e-6, "{t}: {got} against {want}");
            assert!(
                (got - clock.map(t)).abs() < 1e-3,
                "{t}: {got} against the log's {}",
                clock.map(t)
            );
        }
        assert!(
            clock.map(400.0) - clock.map(100.0) > 329.0,
            "the log carries the pause"
        );
    }
}

#[cfg(test)]
mod tests {
    /// Told again and again that all is read, as while another watch is
    /// looked for (#4701), the end is said once.
    #[test]
    fn the_end_of_the_sound_is_said_once() {
        for (total, unit) in [(100.0, "%"), (3600.0, "min")] {
            let mut p = super::Progress::new();
            let mut said = |done: f64| {
                p.said = false;
                p.at(done, Some(total), |d| d.to_string(), unit);
                p.said
            };
            assert!(said(total), "{unit}: the end");
            assert!(!said(total), "{unit}: said again");
        }
    }
}
