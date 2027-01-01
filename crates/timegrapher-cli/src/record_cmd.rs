//! `timegrapher record`: record one position of a test, for as long as
//! asked, into a session folder, and add it to the folder's session file.
//!
//! Each run is one take, recorded through a station of core's
//! ([`timegrapher_core::station`]): a folder made by its recorder
//! exactly as the desktop app makes it (`audio-001.flac`, `clock.csv`,
//! `session.json`), with the app's `session.toml` inside it, so the app
//! opens it with its settings. The take is then listed in the session
//! folder's own `session.toml` with its position and state of wind, and
//! `timegrapher session FOLDER` reads them all together. The microphone
//! is open only while the command runs, for the time it says it will.
//!
//! Without a FOLDER, `--watch NAME` names a watch in the app's library
//! (`timegrapher_core::library`): the session folder is made in that
//! watch's `takes/`, named by the local date and time it started (with
//! no position, as more can be added later), and the watch's calibre,
//! beat rate and lift angle fill in what isn't given. Recording into the library holds its lock, so it is refused
//! while the app has the library open, as a second copy of the app
//! would be.
//!
//! With `--power-reserve` the run is a Power Reserve Test: it records in
//! one position until the watch stops (the last beat heard before ten
//! minutes with none, core `power_reserve`) or 80 hours pass, then keeps
//! the run's results, hour by hour, in the session folder's
//! `power-reserve.json`, as the app's Power Reserve pane does; a session
//! folder keeps one test's run, so a second is refused (#2654). In the
//! library the test is one take, as the app files it (#1732): the
//! recording itself, in a folder named by the date and time and "Power
//! Reserve" ([`library::power_reserve_take_dir`]), with its own session
//! file and `power-reserve.json`.

use crate::long::Train;
use crate::output;
use serde::Serialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use timegrapher_core::analysis::Clipping;
use timegrapher_core::audio;
use timegrapher_core::beats;
use timegrapher_core::breaks;
use timegrapher_core::calibre_store::{self, UserCalibres};
#[cfg(test)]
use timegrapher_core::calibres;
#[cfg(feature = "live")]
use timegrapher_core::capture::{self, Capture};
use timegrapher_core::capture::{Block, Event};
use timegrapher_core::escapement::Escapement;
use timegrapher_core::library::{self, Library};
use timegrapher_core::library::{base_digits, fixed_text, signed_text};
use timegrapher_core::live::{keep_trend_point, LiveAnalyzer, LiveConfig, NumberingSeen};
use timegrapher_core::measure::{self, Caveat, NoWatchReason};
use timegrapher_core::power_reserve;
use timegrapher_core::recorder::{self, SessionInfo};
use timegrapher_core::session::{self, Manifest, Position};
use timegrapher_core::station::{Input, Station};
use timegrapher_core::take::{self, MANIFEST};
use timegrapher_core::temperature::{self, Temperature};
use timegrapher_core::timing::Anchor;

#[cfg(feature = "live")]
mod quiet;

#[derive(Clone)]
pub struct Options {
    /// The session folder; `None` to make one in the library watch
    /// `watch` names.
    pub folder: Option<PathBuf>,
    /// The library, for a watch named without a FOLDER (default:
    /// Timegrapher Data in the home folder).
    pub library: Option<PathBuf>,
    pub position: String,
    pub seconds: f64,
    pub device: Option<String>,
    pub file: Option<PathBuf>,
    pub watch: Option<String>,
    pub calibre: Option<String>,
    pub bph: Option<u32>,
    pub lift: Option<f64>,
    /// Hours since full wind; left out of the session file when not given.
    pub wind_h: Option<f64>,
    /// The temperature typed in, °C; left out of the take when not given.
    pub temperature_c: Option<f64>,
    pub json: bool,
    /// Keep the latest readings here while recording (`timegrapher.live/1`).
    pub live: Option<PathBuf>,
    /// Run until the watch stops: a Power Reserve Test.
    pub power_reserve: bool,
    /// End the recording early once this file exists, as the app's Stop
    /// does: another program's way to stop it.
    pub stop_file: Option<PathBuf>,
}

/// A quick look at the take: the stretch `session` will read, after the
/// settling time, with the facts over the whole take.
#[derive(Serialize)]
struct Check {
    /// The stretch read, seconds from the start of the take.
    from_s: f64,
    to_s: f64,
    /// Whether a regular beat is heard over the stretch read (over the
    /// whole take when nothing is read).
    watch_heard: bool,
    /// The median timing scatter of the beats over the stretch read (over
    /// the whole take when it gives none), and that as a share of the
    /// beat: 2% or more is no regular beat.
    timing_scatter_ms: Option<f64>,
    timing_scatter_fraction: Option<f64>,
    /// The beat rate read at: where no regular beat is heard, the one
    /// set, or none on Auto ([`measure::watch_beats`], Norm on #2738).
    bph: Option<u32>,
    bph_set: Option<u32>,
    /// Where `bph_set` came from; left out with no rate set.
    #[serde(skip_serializing_if = "Option::is_none")]
    bph_set_from: Option<timegrapher_core::set_rate::BphFrom>,
    beats_found: usize,
    /// The beats `bph` expects over the stretch read; null where `bph` is.
    beats_expected: Option<usize>,
    rate_s_per_day: Option<f64>,
    /// The beat rate heard over the stretch read, from its rate
    /// (`bph_measured`, `bph_measured_se`; #2223).
    #[serde(flatten)]
    measured: Option<timegrapher_core::timing::MeasuredRate>,
    amplitude_deg: Option<f64>,
    beat_error_ms: Option<f64>,
    /// Where `beat_error_ms` was read, the unlock or the drop; null with none.
    beat_error_source: Option<session::BeatErrorSource>,
    clipping: Clipping,
    /// Why no regular beat is heard: `no_watch` with its reason, and the
    /// beat rate heard where the one set disagrees with it (#3472). None of
    /// them where one is heard, nor where the reason is the beats' own sound
    /// (`no_beat_sound`), for which the check states its scatter. And, a
    /// watch heard or not, another watch left out of the beats
    /// (`other_rate_heard`, #4007).
    caveats: Vec<Caveat>,
    /// Why the input failed, where that ended the take (#4755).
    #[serde(skip_serializing_if = "Option::is_none")]
    input_failed: Option<String>,
}

#[derive(Serialize)]
struct Report {
    /// The take's folder.
    take: String,
    /// The library watch the session folder was made under, when no
    /// FOLDER was given.
    library_watch: Option<String>,
    /// The session file the take was added to.
    session_file: String,
    position: &'static str,
    wind_h: Option<f64>,
    /// The temperature the take keeps; left out where none was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<Temperature>,
    /// Seconds of sound recorded.
    seconds: f64,
    /// The recording was ended early by `--stop-file`.
    stopped_early: bool,
    source: String,
    sample_rate: u32,
    check: Check,
    /// A Power Reserve Test's run, as `power-reserve.json` keeps it: null
    /// where it has none, left out for any other take.
    #[serde(skip_serializing_if = "Option::is_none")]
    power_reserve: Option<Option<power_reserve::Results>>,
}

/// The session settings: what the folder's session file says, filled in
/// from the options and the calibre table.
pub(crate) struct Settings {
    pub(crate) watch: Option<String>,
    pub(crate) calibre: Option<String>,
    pub(crate) bph: Option<u32>,
    /// Where `bph` came from (`bph_set_from`, #2224).
    pub(crate) bph_from: Option<timegrapher_core::set_rate::BphFrom>,
    pub(crate) lift: f64,
    pub(crate) lift_known: bool,
    /// Where the lift angle came from (#1648).
    pub(crate) lift_from: take::SettingFrom,
    /// Seconds `session` skips at the start of each take: the session
    /// file's, none when it gives none ([`take::measured`]'s default).
    pub(crate) settle_s: Option<f64>,
    /// The escapement the take is read for while it is recorded and
    /// checked: the session file's, else its calibre's
    /// ([`Escapement::setting`], as `session` reads it; #2345).
    pub(crate) escapement: Escapement,
    /// The calibre's row the take is read with, as resolved for it: the
    /// saved take is opened with it, as `session` opens it (#2614).
    pub(crate) calibre_row: Option<take::Calibre>,
}

impl Settings {
    /// How the take saved with session file `m` is opened, as `session`
    /// opens it: with the calibre's row too ([`take::stream_settings`],
    /// #2614), and for the escapement it was recorded for (#2345), a
    /// take with no session file of its own too.
    fn take_stream(
        &self,
        m: &Manifest,
        given: take::Given,
    ) -> timegrapher_core::stream::StreamConfig {
        let mut stream = take::stream_settings(m, self.calibre_row.as_ref(), given);
        stream.analysis.amplitude.escapement = self.escapement;
        stream
    }

    /// The escapement the take's files keep, each of them read alone too:
    /// the folder's session file's where its calibre gives another (#4497),
    /// else its calibre's by [`Escapement::kept`] (#4263).
    fn escapement_kept(&self) -> Option<Escapement> {
        let gives = self.calibre_row.as_ref().and_then(|r| r.escapement);
        if self.escapement != Escapement::setting(None, gives) {
            return Some(self.escapement);
        }
        Escapement::kept(self.calibre.as_deref()?, gives)
    }

    /// The calibre the take is read with, by its full name; else the label
    /// the session file gives, when no calibre is known by it.
    fn calibre_said(&self) -> String {
        let row = self.calibre_row.as_ref().map(|r| r.name.as_str());
        let label = self.calibre.as_deref().map(str::trim);
        row.or(label.filter(|c| !c.is_empty()))
            .map_or("no calibre".to_string(), |c| format!("calibre {c}"))
    }
}

impl Options {
    /// The session folder, once [`place`] has chosen it.
    fn dir(&self) -> &Path {
        self.folder.as_deref().unwrap_or(Path::new("."))
    }
}

/// Where the session folder is, and the library's lock while it is in a
/// library.
struct Placed {
    /// Held until the command ends.
    library: Option<Library>,
    /// The watch it was made under, without a FOLDER.
    watch: Option<String>,
    /// That watch's own calibre as its file names it, where it is not a
    /// known one: only a label, as in a session file (#4304).
    calibre_label: Option<String>,
    /// Why that watch's own beat rate is set aside, if it is.
    bph_set_aside: Option<String>,
    /// A Power Reserve Test filed into a library: the local minute it
    /// started, which names its take. The take is then one folder, as
    /// the app keeps one ([`library::power_reserve_take_dir`], #1732),
    /// and the session folder is the watch's `takes/`.
    reserve_take: Option<String>,
}

/// The library holding `folder` as one of a watch's takes, if it is one:
/// where it really is, so a link to the take, its watch or the library
/// holds the library's lock too (#1641).
fn library_of(folder: &Path) -> Option<PathBuf> {
    let abs = library::resolved(&std::path::absolute(folder).ok()?);
    let takes = abs.parent()?;
    let root = takes.parent()?.parent()?;
    (takes.file_name()? == library::TAKES && Library::is_library(root)).then(|| root.to_path_buf())
}

/// The library at `root`, held: an error saying why where it can only be
/// read (the app has it open).
fn hold(root: &Path) -> Result<Library, String> {
    let lib = Library::open(root)?;
    if let Some(why) = &lib.read_only {
        return Err(format!(
            "{}: {why}; quit the app (or close the library) first, or record into a folder \
             outside the library",
            root.display()
        ));
    }
    Ok(lib)
}

/// Choose the session folder: FOLDER as given (holding the library's lock
/// when it is a take in one), or a new one in the library watch `--watch`
/// names, whose settings fill in the options not given.
fn place(o: &mut Options) -> Result<Placed, String> {
    if let Some(f) = &o.folder {
        let held = library_of(f).map(|root| hold(&root)).transpose()?;
        return Ok(Placed {
            library: held,
            watch: None,
            calibre_label: None,
            bph_set_aside: None,
            reserve_take: None,
        });
    }
    let name = o.watch.clone().ok_or(FOLDER_OR_WATCH)?;
    let root = o
        .library
        .clone()
        .or_else(library::default_location)
        .ok_or("there is no home folder: give the library with --library")?;
    if !Library::is_library(&root) {
        return Err(format!(
            "{} is not an Open Timegrapher library (it has no {}): give the session FOLDER, or the \
             library with --library",
            root.display(),
            library::LIBRARY_FILE
        ));
    }
    let lib = hold(&root)?;
    let e = lib.named(&name).map_err(|e| {
        format!("give the name of a watch in the app's Watches, or the session FOLDER: {e}")
    })?;
    let mut w = e.watch.clone();
    o.watch = Some(w.name.clone());
    let mut calibre_label = None;
    if o.calibre.is_none() {
        if let Some(c) = w.calibre.take().filter(|c| !c.trim().is_empty()) {
            o.calibre = watch_calibre(&c)?;
            calibre_label = o.calibre.is_none().then_some(c);
        }
    }
    w.calibre = o.calibre.clone();
    let user = calibres_for(w.calibre.as_deref())?;
    let aside = w
        .bph_set_aside()
        .filter(|_| o.bph.is_none())
        .map(|b| timegrapher_core::input_domain::bph_set_aside_text(&format!("{}'s", w.name), b));
    // The calibre's as it is now, not the watch's copy of it (#4203).
    o.bph = o.bph.or(w.take_bph(&user));
    o.lift = o.lift.or(w.take_lift(&user));
    let started = chrono::Local::now()
        .format(library::TAKE_NAME_TIME)
        .to_string();
    let takes = e.dir.join(library::TAKES);
    // A Power Reserve Test is recorded straight into the watch's takes and
    // filed as one take, as the app files it; any other test gets a
    // session folder its positions are added to.
    let reserve_take = o.power_reserve.then(|| started.clone());
    // The session folder is made as it is named, in one step (#1862).
    o.folder = Some(if o.power_reserve {
        takes
    } else {
        library::make_unused_dir(&takes, &started)
            .map_err(|e| format!("{}: {e}", takes.display()))?
    });
    Ok(Placed {
        watch: Some(w.name.clone()),
        calibre_label,
        bph_set_aside: aside,
        library: Some(lib),
        reserve_take,
    })
}

/// The calibre a watch's file names, by its full name: read as a session
/// file's is ([`Train::resolve_label_with`]), since the app keeps the name
/// a take's file gave when it makes a watch from the take. `None` when it
/// is not known.
fn watch_calibre(name: &str) -> Result<Option<String>, String> {
    let train = Train {
        calibre: Some(name),
        escape_teeth: None,
    };
    let read = train.resolve_label_with(&crate::watches_edit::user_calibres()?);
    Ok(read.calibre.map(|c| c.name))
}

/// Every take is kept and added to the session, unless the session file
/// changed while it recorded and now gives another calibre, escapement,
/// beat rate or lift: then it is kept on its own and refused (#2407). The
/// report states what was measured.
pub fn run(o: &Options) -> Result<(), String> {
    let (o, rep, settings) = record(o)?;
    if o.json {
        let files: Vec<PathBuf> = o.file.iter().cloned().collect();
        output::print("record", output::input(&files, settings), &rep)?;
    } else {
        print_report(&rep);
    }
    Ok(())
}

/// Refuse a stop file already there: it would end the take at once. The
/// flag's parser asks this, so the refusal exits 2 (#2574).
pub fn stop_file_free(p: &Path) -> Result<(), String> {
    if fs::symlink_metadata(p).is_ok() {
        return Err(format!("{} is already there; remove it first", p.display()));
    }
    Ok(())
}

/// The refusal when neither FOLDER nor `--watch` says where to record.
pub const FOLDER_OR_WATCH: &str =
    "give the session FOLDER, or --watch NAME to record into a watch in the app's library";

/// Record the take as [`run`] does: the options as used, the report, and
/// the settings the JSON document's input names.
fn record(o: &Options) -> Result<(Options, Report, serde_json::Value), String> {
    let mut o = o.clone();
    if o.power_reserve {
        // As long as the watch runs, up to the limit.
        o.seconds = power_reserve::LIMIT_S;
    }
    // Checked before anything is made.
    recorded_position(&o.position)?;
    if let Some(p) = &o.stop_file {
        stop_file_free(p).map_err(|e| format!("--stop-file {e}"))?;
    }
    // --seconds and --wind-h are checked by their flags' parsers, before
    // place() makes the take's folder in a library (#2574).
    // A session folder keeps one Power Reserve Test's run (#2654).
    if o.power_reserve {
        if let Some(run) = o.folder.as_deref().and_then(held_run) {
            return Err(format!(
                "{} already holds a Power Reserve Test's run ({}); a session folder \
                 keeps one, so record this test into another folder",
                o.dir().display(),
                run.display()
            ));
        }
    }
    // Without a FOLDER, place() makes the session folder; one given is
    // made with its first take, once the input has opened (#2840).
    let made = o.folder.is_none() && !o.power_reserve;
    let placed = place(&mut o)?;
    // Its session.toml is written last: till then the library's lists are
    // not to say the file is missing (#4432).
    let session = (placed.library.is_some() && placed.reserve_take.is_none())
        .then(|| library::resolved(o.dir()));
    let held = session.as_deref().and_then(recorder::hold);
    let recorded = record_in(&o, &placed);
    if let Some(dir) = &session {
        recorder::let_go(dir, held);
    }
    if recorded.is_err() && made {
        // Only an empty folder goes: one holding a take is kept.
        let _ = fs::remove_dir(o.dir());
    }
    let (rep, settings) = recorded?;
    Ok((o, rep, settings))
}

/// The note that the calibre's beat rate was set aside, when no other
/// rate is set, so the take is read on Auto (Norm on #2321).
fn calibre_set_aside_note(calibre: Option<&take::Calibre>, bph: Option<u32>) -> Option<String> {
    use timegrapher_core::set_rate;
    let why = set_rate::set_aside_why(calibre).filter(|_| bph.is_none())?;
    Some(format!(
        "note: {why}, {}",
        set_rate::read_at_text(None, None)
    ))
}

/// Say, before recording, that the library watch's own beat rate was
/// set aside (`why`), and how the take is read instead (Hugh on #2321).
fn say_watch_set_aside(set: &Settings, why: Option<&str>) {
    if let Some(note) = watch_set_aside_note(set, why) {
        eprintln!("{note}");
    }
}

fn watch_set_aside_note(set: &Settings, why: Option<&str>) -> Option<String> {
    let read = timegrapher_core::set_rate::read_at_text(set.bph, set.bph_from);
    Some(format!("note: {}, {read}", why?))
}

/// The position a take is recorded in, as core's `Position::parse`
/// reads it; never typed angles, which only a stand turns the watch to
/// and `record` turns none, and which its session couldn't name again
/// (#3062, step A1d2).
pub(crate) fn recorded_position(text: &str) -> Result<Position, String> {
    match Position::parse(text) {
        Some(p) if p.is_typed() => Err(format!(
            "'{text}' is typed angles, which need a stand; record takes a position: use {}",
            Position::accepted_names()
        )),
        Some(p) => Ok(p),
        None => Err(format!(
            "'{text}' is not a position; use {}",
            Position::accepted_names()
        )),
    }
}

fn record_in(o: &Options, placed: &Placed) -> Result<(Report, serde_json::Value), String> {
    let pos = recorded_position(&o.position)?;
    let mut set = settings(o)?;
    set.calibre = set.calibre.or_else(|| placed.calibre_label.clone());
    say_watch_set_aside(&set, placed.bph_set_aside.as_deref());
    let started = recorder::utc(SystemTime::now());
    let captured = capture(o, pos, &set)?;
    keep(o, placed, (pos, set, started), captured)
}

/// Keep the take `captured` at `pos` from `started`: checked, listed in its
/// session file and reported.
fn keep(
    o: &Options,
    placed: &Placed,
    (pos, set, started): (Position, Settings, String),
    captured: Captured,
) -> Result<(Report, serde_json::Value), String> {
    let (mut station, source, sample_rate, ending, stopped_early, input_failed) = captured;
    let reserve_take = placed.reserve_take.as_deref();
    let check = |dir: &Path, set: &Settings| {
        let checked = check(dir, set)?;
        Ok::<_, String>(Check {
            input_failed: input_failed.clone(),
            ..checked
        })
    };
    // The sound recorded, not the time asked for (#3475).
    let seconds = station.recorded_s();
    station.set_typed_temperature_c(o.temperature_c);
    // The take ends here: its last hour is kept as FLAC too.
    let dir = station.stop()?;
    // Filed into a library, a Power Reserve Test's recording is its take.
    let dir = match reserve_take {
        Some(started) => file_reserve_take(dir, &library::power_reserve_take_dir(o.dir(), started)),
        None => dir,
    };
    write_take_manifest(&dir, pos, &set, Some("clock.csv"))?;
    let reserve = match ending {
        Some(((ending, test_bph), listened)) => {
            // The take that keeps its run itself keeps its wind too, or the
            // run would read as from full wind (#4516).
            if o.wind_h.is_some() {
                timegrapher_core::full_wind::set_take_wind_h(&dir, o.wind_h)?;
            }
            let settings = (&set, test_bph);
            let run = reserve_results(&dir, &started, pos, settings, (ending, &listened))?;
            Some(run.map(|r| r.begun_at(o.wind_h)))
        }
        None => None,
    };
    let run = reserve.as_ref().and_then(Option::as_ref);

    let (check, session_file) = if reserve_take.is_some() {
        // The take is the whole test: it keeps its run itself.
        write_reserve(&dir, run)?;
        (check(&dir, &set)?, dir.join(MANIFEST))
    } else {
        // The run goes beside the session file once that file lists the
        // take, written while the file is held (#2654); a take it doesn't
        // list keeps its run itself, beside its own session file (#2596).
        let listed = check(&dir, &set).and_then(|c| {
            let (file, wrote) = add_to_session(o, pos, &set, &dir, &started, &c, run)?;
            Ok((c, file, wrote))
        });
        match listed {
            Ok((c, file, wrote)) => {
                wrote?;
                (c, file)
            }
            Err(why) => {
                return Err(match write_reserve(&dir, run) {
                    Ok(()) => why,
                    Err(e) => format!("{why}\n{e}"),
                })
            }
        }
    };

    let rep = Report {
        take: dir.display().to_string(),
        library_watch: placed.watch.clone(),
        session_file: session_file.display().to_string(),
        position: pos.common(),
        wind_h: o.wind_h,
        temperature: temperature::of_take(&dir),
        seconds,
        stopped_early,
        source,
        sample_rate,
        check,
        power_reserve: reserve,
    };
    let settings = json!({
        "bph": set.bph, "lift_deg": set.lift, "lift_known": set.lift_known,
        "lift_from": set.lift_from, "calibre": set.calibre,
        "device": o.device, "seconds": o.seconds,
    });
    Ok((rep, settings))
}

fn settings(o: &Options) -> Result<Settings, String> {
    let (m, user) = session_file(o)?;
    settings_with(o, m, &user)
}

/// The session folder's session file, if it has one, and the user's
/// calibres when a calibre is named.
fn session_file(o: &Options) -> Result<(Option<Manifest>, UserCalibres), String> {
    let file = o.dir().join(MANIFEST);
    let m: Option<Manifest> = if file.is_file() {
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Some(toml::from_str(&text).map_err(|e| format!("Can't read {}: {e}", file.display()))?)
    } else {
        None
    };
    if let Some(manifest) = &m {
        manifest
            .validate_analysis_inputs()
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let named = o
        .calibre
        .as_deref()
        .or(m.as_ref().and_then(|m| m.calibre.as_deref()));
    let user = calibres_for(named)?;
    Ok((m, user))
}

/// The user's calibres, read only when a calibre is `named`.
pub(crate) fn calibres_for(named: Option<&str>) -> Result<UserCalibres, String> {
    match calibre_store::default_path().filter(|_| named.is_some()) {
        Some(path) => UserCalibres::load(&path),
        None => Ok(UserCalibres::default()),
    }
}

/// The settings [`resolved`] gives, saying first when the calibre's beat
/// rate is set aside.
fn settings_with(
    o: &Options,
    m: Option<Manifest>,
    user: &UserCalibres,
) -> Result<Settings, String> {
    let (set, note) = resolved(o, m, user)?;
    if let Some(note) = note {
        eprintln!("{note}");
    }
    Ok(set)
}

/// The settings a take recorded with `o` into a folder with session file
/// `m` gets, or why they can't join it, and the note saying the
/// calibre's beat rate is set aside, if it is.
fn resolved(
    o: &Options,
    m: Option<Manifest>,
    user: &UserCalibres,
) -> Result<(Settings, Option<String>), String> {
    let file = o.dir().join(MANIFEST);
    let named = o
        .calibre
        .as_deref()
        .or(m.as_ref().and_then(|m| m.calibre.as_deref()));
    let train = Train {
        calibre: named,
        escape_teeth: None,
    };
    let selected = if o.calibre.is_some() {
        train.resolve_with(user)?
    } else {
        train.resolve_label_with(user)
    };
    let table = selected.calibre.as_ref();
    let table_bph = table.and_then(timegrapher_core::set_rate::calibre_rate);
    let bph = o.bph.or(table_bph);
    let calibre = table.map(|c| c.name.clone());
    // The lift every reader reads (#2226).
    let lift = take::lift_setting(o.lift, m.as_ref(), table);
    let escapement = Escapement::setting(
        m.as_ref().and_then(|m| m.escapement),
        table.and_then(|c| c.escapement),
    );
    let Some(m) = m else {
        let note = calibre_set_aside_note(table, bph);
        let set = Settings {
            watch: o.watch.clone(),
            calibre,
            bph,
            bph_from: timegrapher_core::set_rate::BphFrom::of(o.bph, None, table_bph),
            lift: lift.lift_deg,
            lift_known: lift.known,
            lift_from: lift.from,
            settle_s: None,
            escapement,
            calibre_row: selected.calibre,
        };
        return Ok((set, note));
    };
    // A session's takes must agree on how they are measured.
    let differs = |what: &str, given: String, there: String| {
        format!(
            "{} says {what} {there}, and this take would be {given}; \
             make them agree (edit the file, or record into another folder)",
            file.display()
        )
    };
    // Another calibre than the file's would be read by its name there, not
    // as it was recorded (#4497). A label nothing is known by stands.
    let label = m.calibre.as_deref();
    let there = label.and_then(|c| take::calibre_named(c, user));
    if let (Some(_), Some(a), Some(label)) = (&o.calibre, table, label) {
        if there.as_ref().is_some_and(|c| c.name != a.name) {
            return Err(differs("calibre", a.name.clone(), label.to_string()));
        }
    }
    // Nor can a co-axial's join a file with no calibre known by its name and
    // no escapement: its takes are read as a Swiss lever's (#4611).
    if let (None, None, true, Some(a)) = (&there, m.escapement, escapement.is_co_axial(), table) {
        return Err(format!(
            "{} names no known calibre, so this take would not be read there as the {}'s, a \
             co-axial; name the calibre in the file, or record into another folder",
            file.display(),
            a.name
        ));
    }
    // An inherited catalogue fills holes only. A newly supplied flag/calibre
    // still cannot change a session's persisted numeric/context settings.
    let given_bph = o.bph.or(if o.calibre.is_some() { table_bph } else { None });
    let given_lift = o.lift.or(if o.calibre.is_some() {
        table.and_then(|c| c.lift_angle_deg)
    } else {
        None
    });
    if let (Some(a), Some(b)) = (given_bph, m.bph) {
        if a != b {
            return Err(differs("bph", a.to_string(), b.to_string()));
        }
    }
    if let (Some(a), Some(b)) = (given_lift, m.lift) {
        if (a - b).abs() > 1e-9 {
            return Err(differs("lift", format!("{a}"), format!("{b}")));
        }
    }
    // A lift supplied for this take cannot join a session that recorded
    // an assumed one (#685).
    if given_lift.is_some() && take::file_lift_known(&m, table) == Some(false) {
        return Err(format!(
            "{} records an assumed lift, but this take supplies one; edit lift_known = true \
             only if that context applies to all its takes, or record into another folder",
            file.display()
        ));
    }
    gives_settings(&file, &m, there.as_ref(), (given_bph, given_lift))?;
    let note = calibre_set_aside_note(table, m.bph.or(bph));
    let set = Settings {
        watch: m.watch.or(o.watch.clone()),
        calibre: m.calibre.or(calibre),
        bph: m.bph.or(bph),
        bph_from: timegrapher_core::set_rate::BphFrom::of(o.bph, m.bph, table_bph),
        lift: lift.lift_deg,
        lift_known: lift.known,
        lift_from: lift.from,
        settle_s: m.settle_s,
        escapement,
        calibre_row: selected.calibre,
    };
    Ok((set, note))
}

/// Refuse a take recorded at a beat rate and lift `given` for it, each if
/// any, that session file `m` (`file`) leaves out and its own calibre,
/// `named`, doesn't give the same: `session` would read the take without
/// them (#4614). The error says the lines to add.
fn gives_settings(
    file: &Path,
    m: &Manifest,
    named: Option<&take::Calibre>,
    given: (Option<u32>, Option<f64>),
) -> Result<(), String> {
    let read_bph = named.and_then(timegrapher_core::set_rate::calibre_rate);
    let read_lift = take::lift_setting(None, Some(m), named);
    let bph = given
        .0
        .filter(|b| m.bph.is_none() && read_bph != Some(*b))
        .map(|b| format!("bph = {b}"));
    let lift = given
        .1
        .filter(|l| m.lift.is_none() && (!read_lift.known || read_lift.lift_deg != *l))
        .map(|l| format!("lift = {l}, lift_known = true"));
    let lines: Vec<String> = bph.into_iter().chain(lift).collect();
    if lines.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} doesn't give the settings this take is recorded with, so it would not be read there \
         with them; add {} at the top of the file, a line each, or record into another folder",
        file.display(),
        lines.join(", ")
    ))
}

/// The take's station, its source, its sample rate, how a Power Reserve
/// Test ended and the rates it read its beats at ([`StopWatch::ended`]),
/// with what it heard, whether `--stop-file` ended it early, and why its
/// input failed, if that ended it.
type Captured = (
    Station,
    String,
    u32,
    Option<(TestEnd, power_reserve::Heard)>,
    bool,
    Option<String>,
);

/// How a Power Reserve Test ended, and the rates it read its hours and its
/// runs at ([`power_reserve::TestRate`]).
type TestEnd = (power_reserve::Ending, [Option<u32>; 2]);

/// The take recorded through a station of core's ([`Station`]), as the
/// app's benches will record: the input, the take's writer and clock log,
/// and the gap rule are the station's.
fn capture(o: &Options, pos: Position, set: &Settings) -> Result<Captured, String> {
    // The station fills in its input's name, sample rate and bits.
    let about = SessionInfo {
        watch: set.watch.clone().unwrap_or_default(),
        position: pos.common().to_string(),
        lift_deg: set.lift,
        bph: set.bph,
        device: String::new(),
        sample_rate: 0,
        bits: 0,
        software: format!("timegrapher {}", env!("CARGO_PKG_VERSION")),
        calibre: set.calibre.clone().unwrap_or_default(),
        escapement: set.escapement_kept(),
    };
    if let Some(f) = &o.file {
        // A file stands in for the microphone, read at once rather than
        // in real time: for trying the command, and for tests.
        let a = audio::load(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let fs_hz = a.sample_rate;
        let label = f.display().to_string();
        let want =
            timegrapher_core::capture::checked_sample_count(o.seconds, fs_hz)?.min(a.samples.len());
        let mut station = Station::new(Input {
            label: label.clone(),
            device_id: None,
            twin: false,
            sample_rate: fs_hz,
            bits: 16,
            is_file: true,
        });
        station.start(o.dir(), about, Some(o.seconds))?;
        let t0 = SystemTime::now();
        let block = (fs_hz / 50).max(1) as usize;
        let mut feed = o
            .live
            .as_ref()
            .map(|p| Feed::new(p, pos, o.seconds, fs_hz, set));
        let mut stop = o.power_reserve.then(|| StopWatch::new(fs_hz, set));
        let mut asked = StopFile::new(o.stop_file.as_deref());
        let mut n = 0;
        while n < want {
            if asked.asked() {
                break;
            }
            let m = (want - n).min(block);
            let b = Block {
                samples: a.samples[n..n + m].to_vec(),
                at: t0 + Duration::from_secs_f64((n + m) as f64 / fs_hz as f64),
            };
            for live in station.arrive(Event::Audio(b))?.lives {
                station.keep(live)?;
            }
            n += m;
            let samples = &a.samples[n - m..n];
            if stop.as_mut().and_then(|s| s.push(samples)).is_some() {
                break;
            }
            // With a live view, played back as it would have been heard.
            if let Some(f) = feed.as_mut() {
                f.push(samples);
                let ahead =
                    n as f64 / fs_hz as f64 - t0.elapsed().unwrap_or_default().as_secs_f64();
                if ahead > 0.0 {
                    std::thread::sleep(Duration::from_secs_f64(ahead));
                }
            }
        }
        if let Some(f) = feed.as_mut() {
            f.finish();
        }
        return Ok((
            station,
            label,
            fs_hz,
            stop.map(|mut s| (s.ended(asked.seen, false), s.heard)),
            asked.seen,
            None,
        ));
    }
    live(o, pos, set, about)
}

/// `--stop-file`: whether the file has appeared, looked for at most four
/// times a second, so another program can end the recording as the app's
/// Stop does.
struct StopFile<'a> {
    path: Option<&'a Path>,
    next: std::time::Instant,
    /// The file was seen and the recording ended for it.
    seen: bool,
}

impl<'a> StopFile<'a> {
    fn new(path: Option<&'a Path>) -> StopFile<'a> {
        StopFile {
            path,
            next: std::time::Instant::now(),
            seen: false,
        }
    }

    /// Whether to stop now.
    fn asked(&mut self) -> bool {
        let Some(p) = self.path else { return false };
        let now = std::time::Instant::now();
        if self.seen || now < self.next {
            return self.seen;
        }
        self.next = now + Duration::from_millis(250);
        self.seen = fs::symlink_metadata(p).is_ok();
        if self.seen {
            eprintln!("stopped: {} appeared", p.display());
        }
        self.seen
    }
}

/// Listening for the watch to stop during a Power Reserve Test: the beats
/// as the app hears them, looked at every couple of seconds of sound.
struct StopWatch {
    live: LiveAnalyzer,
    next_s: f64,
    /// Reads the beats at the test's own rates, each only once (#1892,
    /// #2496).
    rate: power_reserve::TestRate,
    /// The rate the test's hours are read at: the rate given, else as
    /// [`power_reserve::TestRate::hold`] holds it.
    bph: Option<u32>,
    /// The beats heard so far.
    heard: power_reserve::Heard,
}

impl StopWatch {
    fn new(fs_hz: u32, set: &Settings) -> StopWatch {
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = set.bph;
        cfg.analysis.amplitude.lift_deg = set.lift;
        cfg.analysis.amplitude.escapement = set.escapement;
        StopWatch {
            live: LiveAnalyzer::new(fs_hz, cfg),
            next_s: 2.0,
            rate: power_reserve::TestRate::default(),
            bph: set.bph,
            heard: power_reserve::Heard::default(),
        }
    }

    /// Take in `samples`: how the test has ended, once it has.
    fn push(&mut self, samples: &[f32]) -> Option<power_reserve::Ending> {
        self.live.push(samples);
        let now = self.live.duration_s();
        if now < self.next_s {
            return None;
        }
        self.next_s = now + 2.0;
        self.ending()
    }

    /// How the test has ended by the sound taken in so far, if it has
    /// ([`power_reserve::Heard::ending`]), as the app decides it.
    fn ending(&mut self) -> Option<power_reserve::Ending> {
        let lock = self.live.bph();
        self.rate.over(self.live.floors());
        (_, self.heard) = self.rate.hold(&mut self.bph, lock, self.live.beats());
        self.heard.ending(self.live.duration_s(), 0.0)
    }

    /// How the test ended when the recording did, unless the watch had
    /// stopped or the limit was reached: by hand if it was `asked` to
    /// (`--stop-file`), else as its input `failed` or its sound ran out
    /// (#4513). And the rates it read its hours and its runs at: what its
    /// results are read at (#2543).
    fn ended(&mut self, asked: bool, failed: bool) -> TestEnd {
        let ending = self.ending().unwrap_or(match (asked, failed) {
            (true, _) => power_reserve::Ending::ByHand,
            (_, true) => power_reserve::Ending::InputFailed,
            _ => power_reserve::Ending::TakeEnded,
        });
        (ending, [self.bph, self.rate.run_bph()])
    }
}

/// A Power Reserve Test's results from its take `dir`, read from the
/// sound as `session` reads it, on the take's clock log: the stop, the run
/// time and each hour. `bph` is the rate given (`None` on Auto) and
/// `test_bph` and `run_bph` the rates the test read its hours and its runs
/// at ([`power_reserve::TestRate`]): both are read at them again, as the
/// live check and the app read them (#2543), with what that check
/// `listened` to told of noise. It ended as `ending`
/// says, as decided while it listened, unless the take read at its own
/// rate contradicts a stop ([`power_reserve::of_test`], #2502). The take
/// is opened as `session` opens it, with the calibre's row and for the
/// take's escapement ([`Settings::take_stream`], #2345, #2614). None where
/// there is no run (#4512).
fn reserve_results(
    dir: &Path,
    started: &str,
    pos: Position,
    (set, [test_bph, run_bph]): (&Settings, [Option<u32>; 2]),
    (ending, listened): (power_reserve::Ending, &power_reserve::Heard),
) -> Result<Option<power_reserve::Results>, String> {
    // Opened as every command opens a take (core's `TakeContext::open` on
    // its own session file): its beats, clock log and breaks. A take with
    // no session file is read as its sound alone.
    let manifest = dir.join(MANIFEST);
    let m = match manifest.is_file() {
        true => crate::session_cmd::load_manifest_file(&manifest)?.0,
        false => Manifest::default(),
    };
    let open = |bph: Option<u32>| {
        let given = take::Given {
            bph,
            lift_deg: None,
        };
        let settings = take::EntrySettings {
            stream: set.take_stream(&m, given),
            card_clock: false,
            settle_s: None,
        };
        timegrapher_core::take_context::TakeContext::open(
            dir,
            &m,
            settings,
            timegrapher_core::take_context::Masks::Cut,
            take::usb,
            |first| take::correction_for(&m, first, None, None),
            |_, _| {},
        )
        .map_err(|e| format!("{}: {e}", dir.display()))
    };
    let (ctx, own) = open(set.bph)?;
    // Read again at the test's rate only where the take picks another.
    let again = match test_bph {
        Some(r) if r != own.bph => Some(open(Some(r))?),
        _ => None,
    };
    let (ctx, at_rate) = match &again {
        Some((c, l)) => (c, l),
        None => (&ctx, &own),
    };
    Ok(power_reserve::of_test(
        at_rate,
        run_bph,
        &own,
        ctx.clock.as_ref(),
        &ctx.breaks,
        ending,
        listened,
        started,
        pos.common(),
        true,
    ))
}

/// Seconds of beats on the live strip: the app's default.
const STRIP_S: f64 = timegrapher_core::live::DEFAULT_STRIP_S;
/// Averaging time of the live readings, seconds: the app's default.
const AVERAGE_S: f64 = timegrapher_core::live::DEFAULT_AVERAGE_S;
/// Most points kept in the live trend; older ones are thinned.
const MAX_TREND: usize = 300;

/// One live trend point: time, rate, amplitude, chosen beat error, and
/// the beat error's source.
type TrendPoint = ([Option<f64>; 4], Option<session::BeatErrorSource>);

/// The latest readings while recording, kept in a file for a live view
/// (`timegrapher.live/1`): heard as the app hears it, written about once
/// a second of audio, each time whole, so a reader never sees half a file.
struct Feed {
    path: PathBuf,
    position: &'static str,
    seconds: f64,
    live: LiveAnalyzer,
    /// The strip's anchor, set from the first beats as the app does, and
    /// moved as live renumbers them (#2318).
    anchor: Option<Anchor>,
    /// How far the anchor has followed live's renumbering.
    numbering: NumberingSeen,
    /// Times the strip's beats were renumbered: the strip's `generation`.
    strip_generation: u64,
    /// Time, rate, amplitude, chosen beat error and its source: the points
    /// kept over the whole take ([`keep_trend_point`]).
    trend: Vec<TrendPoint>,
    /// The seconds of the take between kept trend points.
    trend_step_s: f64,
    /// The newest trend point when it is not kept, given after the rest.
    trend_newest: Option<TrendPoint>,
    next_s: f64,
}

impl Feed {
    fn new(path: &Path, pos: Position, seconds: f64, fs_hz: u32, set: &Settings) -> Feed {
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = set.bph;
        cfg.analysis.amplitude.lift_deg = set.lift;
        cfg.analysis.lift_known = set.lift_known;
        cfg.analysis.amplitude.escapement = set.escapement;
        let mut f = Feed {
            path: path.to_path_buf(),
            position: pos.common(),
            seconds,
            live: LiveAnalyzer::new(fs_hz, cfg).with_figures_as_file(),
            anchor: None,
            numbering: NumberingSeen::default(),
            strip_generation: 0,
            trend: Vec::new(),
            trend_step_s: 1.0,
            trend_newest: None,
            next_s: 1.0,
        };
        f.write(false);
        f
    }

    fn push(&mut self, samples: &[f32]) {
        // As the app's feed: never held up by a read as a file (#1987).
        self.live.push(samples);
        if self.live.duration_s() >= self.next_s {
            self.next_s = self.live.duration_s().floor() + 1.0;
            self.write(false);
        }
    }

    /// The done frame: everything heard read as a file once more, as the
    /// app's Stop does, so its figures are the saved take's (#1987).
    fn finish(&mut self) {
        self.live.settle();
        self.write(true);
    }

    /// The trend as written: the kept points, then the newest.
    fn trend_points(&self) -> impl Iterator<Item = &TrendPoint> {
        self.trend.iter().chain(&self.trend_newest)
    }

    fn write(&mut self, done: bool) {
        let r = self.live.reading(AVERAGE_S);
        let t = self.live.duration_s();
        let period = self.live.bph().map(|b| 3600.0 / b as f64);
        if self
            .live
            .follow_numbering(&mut self.anchor, &mut self.numbering)
        {
            self.strip_generation += 1;
        }
        let beats = self.live.beats();
        if self.anchor.is_none() && beats.len() >= 16 {
            if let Some(p) = period {
                self.anchor = Anchor::centre_on(&beats[..16], p, 16);
            }
        }
        if r.beats_used > 0 {
            let point = (
                [
                    Some(t),
                    r.rate_s_per_day,
                    r.amplitude_deg,
                    session::beat_error_signed(r.beat_error_unlock_ms, r.beat_error_ms),
                ],
                r.beat_error_source,
            );
            // The whole take in at most MAX_TREND points (#2318).
            let at = |p: &TrendPoint| p.0[0].unwrap_or(0.0);
            self.trend_newest = keep_trend_point(
                &mut self.trend,
                &mut self.trend_step_s,
                MAX_TREND,
                at,
                point,
            );
        }
        // Each beat's lead on the anchor, ms (positive: early), as the
        // app's strip draws it; Tick is side 0.
        let strip: Vec<[f64; 3]> = match (self.anchor, period) {
            (Some(anchor), Some(p)) => beats
                .iter()
                .filter(|b| b.time >= t - STRIP_S)
                .map(|b| [b.time, anchor.lead_ms(b, p), b.index.rem_euclid(2) as f64])
                .collect(),
            _ => Vec::new(),
        };
        let col = |i: usize| -> Vec<Option<f64>> { self.trend_points().map(|p| p.0[i]).collect() };
        // The reading with the beat rate heard beside its rate (#2223).
        let mut reading = json!(r);
        if let Some(m) = r.measured() {
            m.write_into(&mut reading);
        }
        let doc = json!({
            "schema": "timegrapher.live/1",
            "position": self.position,
            "seconds": self.seconds,
            "recorded_s": t,
            "done": done,
            "average_s": AVERAGE_S,
            "beats_heard": beats.len(),
            "reading": reading,
            "strip": { "span_s": STRIP_S, "period_s": period, "generation": self.strip_generation,
                "beats": strip },
            "trend": { "t_s": col(0), "rate": col(1), "amplitude": col(2), "beat_error": col(3),
                "beat_error_source": self.trend_points().map(|p| p.1).collect::<Vec<_>>() },
        });
        let tmp = self.path.with_extension("tmp");
        if fs::write(&tmp, doc.to_string()).is_ok() {
            // Windows refuses the swap while another program (a virus
            // scanner, say) holds either file open; try again briefly
            // rather than lose the second's readings.
            for k in 0..5 {
                if k > 0 {
                    std::thread::sleep(Duration::from_millis(20));
                }
                if fs::rename(&tmp, &self.path).is_ok() {
                    break;
                }
            }
        }
    }
}

#[cfg(feature = "live")]
fn live(
    o: &Options,
    pos: Position,
    set: &Settings,
    about: SessionInfo,
) -> Result<Captured, String> {
    let (dev, device_info) = capture::find(o.device.as_deref())?;
    let (cap, _, _) = capture::open_for_duration(&dev, &device_info, None, o.seconds)?;
    let listed = capture::list().unwrap_or_default();
    let twin = capture::has_twin(&listed, cap.device_id.as_deref(), &cap.label);
    listen(o, pos, set, about, (&cap, twin))
}

/// The take of what `cap` hears, `twin` when another input has its name.
#[cfg(feature = "live")]
fn listen(
    o: &Options,
    pos: Position,
    set: &Settings,
    about: SessionInfo,
    (cap, twin): (&Capture, bool),
) -> Result<Captured, String> {
    use std::sync::mpsc::RecvTimeoutError;
    use timegrapher_core::station::Heard;
    let mut station = Station::new(Input {
        label: cap.label.clone(),
        device_id: cap.device_id.clone(),
        twin,
        sample_rate: cap.sample_rate,
        bits: cap.bits,
        is_file: false,
    });
    let dir = station.start(o.dir(), about, Some(o.seconds))?;
    let fs_hz = cap.sample_rate;
    say_recording(o, pos, &cap.label, dir);
    let mut feed = o
        .live
        .as_ref()
        .map(|p| Feed::new(p, pos, o.seconds, fs_hz, set));
    let mut stop = o.power_reserve.then(|| StopWatch::new(fs_hz, set));
    let mut asked = StopFile::new(o.stop_file.as_deref());
    let mut next_note = 10.0;
    let mut quiet = quiet::Quiet::new();
    let mut failed = None;
    'listen: while !station.full() {
        if asked.asked() {
            break;
        }
        // Never long, so a stop file is seen while no sound comes.
        let event = match cap.rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Event::Error(e)) => Err(quiet.stopped(e, cap)),
            Ok(event) => Ok(event),
            Err(RecvTimeoutError::Timeout) => Err(quiet.wait(cap, std::time::Instant::now())),
            Err(RecvTimeoutError::Disconnected) => Err(Err(quiet::NO_AUDIO.into())),
        };
        let event = match event {
            Ok(event) => event,
            Err(Ok(())) => continue,
            // The take ends where the sound did (#4755).
            Err(Err(why)) => {
                failed = Some(why);
                Event::End
            }
        };
        if matches!(event, Event::Audio(_)) {
            quiet.heard();
        }
        let arrived = station.arrive(event)?;
        for live in arrived.lives {
            let b = match station.keep(live)? {
                Some(Heard::Sound(b)) => b,
                None => break 'listen,
                Some(Heard::Break(lost)) => {
                    // The computer slept, the input stalled or glitched, or
                    // its queue filled: a break, the time lost left out.
                    if let Some(f) = feed.as_mut() {
                        f.live.skip(lost.lost_s());
                    }
                    say_break(&lost);
                    continue;
                }
            };
            if let Some(f) = feed.as_mut() {
                f.push(&b.samples);
            }
            if let Some(e) = stop.as_mut().and_then(|s| s.push(&b.samples)) {
                eprintln!("{}", e.text_after(None));
                break 'listen;
            }
            let s = station.recorded_s();
            if s >= next_note && !station.full() {
                if o.power_reserve {
                    eprintln!("  {}", power_reserve::run_text(s));
                    next_note += 600.0;
                } else {
                    eprintln!("  {} of {} s", fixed_text(s, 0), fixed_text(o.seconds, 0));
                    next_note += 10.0;
                }
            }
            if station.full() {
                break 'listen;
            }
        }
        if arrived.ended {
            break;
        }
    }
    if let Some(why) = &mut failed {
        // One line, as the session file's note of it is.
        *why = why.split_whitespace().collect::<Vec<_>>().join(" ");
        // Sound faster than real time can't be read as a watch's.
        if station.recorded_s() == 0.0 || *why == capture::FAST_TEXT {
            return Err(format!("recording failed: {why}"));
        }
        eprintln!("the input failed: {why}");
    }
    eprintln!("done: the watch can be moved");
    if let Some(f) = feed.as_mut() {
        f.finish();
    }
    Ok((
        station,
        cap.label.clone(),
        fs_hz,
        stop.map(|mut s| (s.ended(asked.seen, failed.is_some()), s.heard)),
        asked.seen,
        failed,
    ))
}

#[cfg(not(feature = "live"))]
fn live(_: &Options, _: Position, _: &Settings, _: SessionInfo) -> Result<Captured, String> {
    Err("this build has no sound input support; pass --file, or build with --features live".into())
}

fn check(dir: &Path, set: &Settings) -> Result<Check, String> {
    // The take saved, opened as every surface opens a take, with its clock
    // log, breaks and masks.
    let path = dir.join(MANIFEST);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let m: Manifest = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let e = m
        .recordings
        .first()
        .ok_or_else(|| format!("{}: no recording listed", path.display()))?;
    let settings = take::EntrySettings {
        stream: set.take_stream(&m, take::Given::default()),
        card_clock: false,
        settle_s: set.settle_s,
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "the check reads the recording just saved as session reads one entry: take::measure_opened and the peak level need the opened entry"
    )]
    let opened = take::open_entry(
        dir,
        &m,
        e,
        &settings,
        take::usb,
        |first| take::correction_for(&m, first, None, None),
        |_, _| {},
    )?;
    // Whether a regular beat was found, and clipping, over the whole take,
    // which a short take still gets.
    let log = &opened.log;
    let whole = session::measure_masked(
        log,
        opened.clock.as_ref(),
        &opened.breaks,
        &opened.masked,
        0.0,
        log.duration_s,
    );
    // A take `record` just saved has its sound: never read as silence.
    let clipping = opened
        .clipping()
        .ok_or_else(|| format!("{}: no sound to read the peak level from", dir.display()))?;
    let (whole_bph, whole_s) = (log.bph, log.duration_s);
    // The readings as `session` will take them: after the same settling
    // time.
    let read = take::measure_opened(opened, &m, e, &settings);
    // Readings only when the stretch read alone hears the watch too; a
    // take not much longer than its settling may leave too little.
    let check = |from_s: f64, to_s: f64, bph: u32, m: Option<&session::Measurement>| {
        let heard = whole.watch_heard && m.is_some_and(|m| m.watch_heard);
        // Whether a regular beat is heard, from the stretch read.
        let watch_heard = m.map_or(whole.watch_heard, |m| m.watch_heard);
        // The scatter of the stretch read, with its breaks and masks, as
        // `session` gives it; over the whole take when that stretch gives
        // none (nothing read once settled, or too short for a window),
        // unless only the whole take hears a watch: a watch's scatter is
        // no reason for none (#3472).
        let whole_us = whole
            .jitter_us
            .filter(|_| watch_heard || !whole.watch_heard);
        let scatter_us = m.and_then(|m| m.jitter_us).or(whole_us);
        // The beats of a watch, as the session's JSON counts them for the
        // take it saves (`Measurement::watch_counts`), none with nothing
        // read; and the rate as every reading gives it, from the stretch
        // read or else the whole take: the rate set, else the rate
        // listening locked at, even while the verdict waits, else none
        // (`measure::rate_given`, Norm 148 on #2943).
        let beats_found = m.map_or(0, |m| m.watch_counts().0);
        // Beats expected only where the beats are counted: a watch heard
        // and no longer waiting for its verdict. Elsewhere "0 of N" would
        // read as every beat missed (Norm 148 on #2943).
        let counted = m.is_some_and(session::Measurement::heard_as_watch);
        let r = m.unwrap_or(&whole);
        let given =
            measure::rate_given(set.bph.is_some(), r.rate_guessed, r.watch_heard, r.awaiting)
                .then_some(bph);
        // Why no watch is heard, from the stretch read. Where it is the
        // beats' own sound, the check states its scatter instead. Another
        // watch heard is always named: the beats leave it out (#4007).
        let why = |c: &&Caveat| match c {
            Caveat::OtherRateHeard { .. } => true,
            Caveat::NoWatch { reason } => !watch_heard && *reason != NoWatchReason::NoBeatSound,
            c => !watch_heard && matches!(c, Caveat::SetRateDisagrees { .. }),
        };
        let caveats = r.caveats.iter().filter(why).cloned().collect();
        let m = m.filter(|_| heard);
        Check {
            caveats,
            bph_set: set.bph,
            bph_set_from: set.bph.and(set.bph_from),
            from_s,
            to_s,
            watch_heard,
            timing_scatter_ms: scatter_us.map(|j| j / 1000.0),
            timing_scatter_fraction: beats::timing_scatter_fraction(scatter_us, bph),
            bph: given,
            beats_found,
            // At the rate given: none where it would be a rate guessed
            // from noise (Norm 148 on #2943). Over the seconds measured,
            // as the beats found are (#4007).
            beats_expected: given
                .zip(m.filter(|_| counted))
                .map(|(b, m)| beats::expected_beats(m.measured_s(), b).round() as usize),
            rate_s_per_day: m.and_then(|m| m.rate_s_per_day),
            measured: m.and_then(|m| m.measured(bph)),
            amplitude_deg: m.and_then(|m| m.amplitude_deg),
            beat_error_ms: m.and_then(|m| m.beat_error_signed()),
            beat_error_source: m.and_then(|m| m.beat_error_source),
            clipping,
            input_failed: None,
        }
    };
    match read {
        Ok(r) => {
            let m = &r.measurement;
            Ok(check(m.start_s, m.end_s, r.log.bph, Some(m)))
        }
        // Nothing to read once settled: the take is kept, with no readings.
        // Its one entry names the whole take, so its settling runs to the
        // take's end and the stretch read is empty there, whichever of
        // the reader's or the session file's settling it was.
        Err(take::EntryError::NoReading(_)) => Ok(check(whole_s, whole_s, whole_bph, None)),
        Err(take::EntryError::Failed(why)) => Err(why),
    }
}

/// A TOML string literal.
fn q(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// The settings lines of a session file.
fn header(set: &Settings) -> String {
    let mut t = String::new();
    if let Some(w) = &set.watch {
        t += &format!("watch = {}\n", q(w));
    }
    if let Some(c) = &set.calibre {
        t += &format!("calibre = {}\n", q(c));
    }
    if let Some(x) = set.escapement_kept() {
        t += &format!("escapement = {}\n", q(x.key()));
    }
    if let Some(b) = set.bph {
        t += &format!("bph = {b}\n");
    }
    t += &format!(
        "lift = {}\nlift_known = {}\n",
        toml::Value::Float(set.lift),
        set.lift_known
    );
    t
}

/// Write a Power Reserve Test's run `r`, if there is one, to
/// `power-reserve.json` in `dir`.
fn write_reserve(dir: &Path, r: Option<&power_reserve::Results>) -> Result<(), String> {
    let Some(r) = r else {
        return Ok(());
    };
    power_reserve::write(dir, r)
        .map_err(|e| format!("{}: {e}", dir.join(power_reserve::FILE).display()))
}

/// The Power Reserve Test's run the session folder `dir` already holds,
/// if any: a session folder keeps one (#2654).
fn held_run(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(power_reserve::FILE);
    fs::symlink_metadata(&p).is_ok().then_some(p)
}

/// Rename the finished recording `dir` to its Power Reserve take folder
/// `to`, waiting as every save does for a file another program has open
/// ([`recorder::rename_settled`]). Should it still be refused, the
/// recording stays where it is, under its own name, and is the take: its
/// session file and run are written there all the same, so a run of up to
/// 80 h is never lost to a rename (Felix on #1734).
fn file_reserve_take(dir: PathBuf, to: &Path) -> PathBuf {
    match recorder::rename_settled(&dir, to) {
        Ok(()) => to.to_path_buf(),
        Err(e) => {
            eprintln!(
                "warning: the take couldn't be renamed to {} ({e}); it is kept as {}",
                to.display(),
                dir.display()
            );
            dir
        }
    }
}

/// The app's session file inside the take, so the app opens the take with
/// its watch, position and settings, as a take the app saved, and
/// `series`, `long` and `session` read it at its own beat rate and lift.
/// `clock` is the take's clock log, if it has one.
pub(crate) fn write_take_manifest(
    dir: &Path,
    pos: Position,
    set: &Settings,
    clock: Option<&str>,
) -> Result<(), String> {
    let text = format!(
        "{}\n[[recording]]\nfile = \".\"\nposition = {}\n{}",
        header(set),
        q(pos.common()),
        clock.map_or(String::new(), |c| format!("clock = {}\n", q(c)))
    );
    let p = dir.join(MANIFEST);
    fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
}

/// The lock a `record` holds while it adds its take to the session file in
/// `dir`, so two at once each add theirs: core's
/// [`timegrapher_core::temp_lock`] for the session folder, which holds
/// only takes and its session file.
fn session_lock(dir: &Path) -> Result<fs::File, String> {
    timegrapher_core::temp_lock::folder("session", dir)
}

/// Whether a take recorded with `set` still joins the session file as it
/// is now, read under [`session_lock`]: the settings were chosen before
/// the take was recorded, and another `record` into the same folder can
/// have written the file since (#2407). It joins when the file, read as
/// it is now, would give the take the beat rate, lift, calibre and
/// escapement it was recorded with (the last two #4574). The lift is
/// compared exactly: both come from the same numbers (a flag, or the
/// file's value as it was written).
fn still_joins(o: &Options, set: &Settings) -> Result<(), String> {
    let (m, user) = session_file(o)?;
    let Some(m) = m else {
        return Ok(());
    };
    let bph = |b: Option<u32>| b.map_or("no bph".to_string(), |b| format!("bph {b}"));
    let recorded = |b: Option<u32>| {
        b.map_or("recorded on Auto".to_string(), |b| {
            format!("recorded with bph {b}")
        })
    };
    if m.bph.is_some_and(|b| set.bph != Some(b)) {
        return Err(format!(
            "The file now says {}, and this take was {}",
            bph(m.bph),
            recorded(set.bph)
        ));
    }
    let (now, _) = resolved(o, Some(m), &user)?;
    // A backstop: a file with another bph was refused above, and one with
    // none refuses a take given one (#4614), so this is left for a file that
    // names a calibre whose rate the take didn't have (written by hand while
    // the take recorded).
    if now.bph != set.bph {
        return Err(format!(
            "The file now gives {}, and this take was {}",
            bph(now.bph),
            recorded(set.bph)
        ));
    }
    let lift = timegrapher_core::measure::lift_words;
    if now.lift != set.lift {
        return Err(format!(
            "The file now says {}, and this take was recorded with {}",
            lift(now.lift, now.lift_known),
            lift(set.lift, set.lift_known)
        ));
    }
    if now.lift_known != set.lift_known {
        let kind = |known: bool| {
            if known {
                "a known lift"
            } else {
                "an assumed lift"
            }
        };
        return Err(format!(
            "The file now says {} ({}), and this take was recorded with {} ({})",
            kind(now.lift_known),
            lift(now.lift, now.lift_known),
            kind(set.lift_known),
            lift(set.lift, set.lift_known)
        ));
    }
    let said = |s: &Settings| {
        [
            s.calibre_said(),
            format!("escapement {}", s.escapement.key()),
        ]
    };
    for (now, was) in said(&now).into_iter().zip(said(set)) {
        if now != was {
            return Err(format!(
                "The file now gives {now}, and this take was recorded with {was}"
            ));
        }
    }
    Ok(())
}

/// List the take in the session folder's session file, writing the file
/// first when there is none. The entry is appended, so the rest of the
/// file, comments included, is left as it was. The file is read under
/// [`session_lock`] and replaced whole, so another `record` adding a take
/// at the same time loses neither entry, and a reader never sees half of
/// it.
fn add_to_session(
    o: &Options,
    pos: Position,
    set: &Settings,
    take: &Path,
    started: &str,
    c: &Check,
    reserve: Option<&power_reserve::Results>,
) -> Result<(PathBuf, Result<(), String>), String> {
    let file = o.dir().join(MANIFEST);
    let lock = session_lock(o.dir())?;
    still_joins(o, set).map_err(|why| {
        format!(
            "{} changed while this take recorded, so the take is not added to it. {why}. \
             The take is kept on its own at {}",
            file.display(),
            take.display()
        )
    })?;
    // Another test into this folder finished while this one recorded: its
    // run stays, and this take keeps its own (#2654).
    if let Some(run) = reserve.and_then(|_| held_run(o.dir())) {
        return Err(format!(
            "{} was written by another Power Reserve Test while this one recorded, and a \
             session folder keeps one test's run, so the take is not added to {}. \
             The take is kept on its own at {}, with its run",
            run.display(),
            file.display(),
            take.display()
        ));
    }
    let before = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => format!(
            "# Written by `timegrapher record`; edit freely.\n{}",
            header(set)
        ),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let name = take
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut text = before;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text += &format!(
        "\n{}[[recording]]\nfile = {}\nposition = {}\n{}date = {}\n",
        facts(c)
            .iter()
            .map(|f| format!("# {f}\n"))
            .collect::<String>(),
        q(&name),
        q(pos.common()),
        o.wind_h.map_or(String::new(), |w| format!(
            "wind_h = {}\n",
            toml::Value::Float(w)
        )),
        q(started),
    );
    toml::from_str::<Manifest>(&text)
        .map_err(|e| format!("adding the take would break {}: {e}", file.display()))?;
    library::write_atomic(&file, text.as_bytes())?;
    let wrote = write_reserve(o.dir(), reserve);
    drop(lock);
    Ok((file, wrote))
}

/// The facts about the whole take worth stating beside its readings:
/// its input failed, no regular beat, and clipping.
fn facts(c: &Check) -> Vec<String> {
    let mut f = Vec::new();
    if let Some(why) = &c.input_failed {
        f.push(format!("The input failed, which ended the take: {why}"));
    }
    if !c.watch_heard {
        f.push(measure::no_watch_said(
            &c.caveats,
            c.timing_scatter_ms.map(|ms| ms * 1000.0),
            c.bph_set,
        ));
    } else {
        let other = |c: &&Caveat| matches!(c, Caveat::OtherRateHeard { .. });
        f.extend(c.caveats.iter().filter(other).filter_map(|c| c.long(None)));
    }
    if c.clipping.beats > 0 {
        f.push(format!(
            "{}% of beats clipped",
            fixed_text(100.0 * c.clipping.beat_fraction, 1)
        ));
    }
    f
}

fn print_report(r: &Report) {
    let c = &r.check;
    println!("Take         {}", r.take);
    let wind = r
        .wind_h
        .map_or("time since full wind not given".to_string(), |w| {
            format!("{w} h after full wind")
        });
    println!(
        "Position     {} for {} s, {wind}",
        r.position,
        fixed_text(r.seconds, 0)
    );
    if let Some(t) = r.temperature {
        println!("             {}", t.line());
    }
    if r.stopped_early {
        println!("             Stopped early: the --stop-file appeared");
    }
    for f in facts(c) {
        println!("             {f}");
    }
    if c.watch_heard {
        let f = |v: Option<f64>, d: usize, u: &str| {
            v.map_or("-".to_string(), |x| format!("{} {u}", signed_text(x, d)))
        };
        // The beats only where they are counted, and the rate only where
        // one is given (Norm 148 on #2943).
        let head = [
            c.beats_expected
                .map(|e| format!("{} beats of {e} expected", c.beats_found)),
            c.bph.map(|b| format!("at {b} bph")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
        let head = if head.is_empty() {
            String::new()
        } else {
            format!(": {head}")
        };
        println!(
            "Quick look   {} to {} s{head}; rate {}, amplitude {}, beat error {}",
            fixed_text(c.from_s, 0),
            fixed_text(c.to_s, 0),
            f(c.rate_s_per_day, 1, "s/d"),
            c.amplitude_deg.map_or("-".into(), |a| {
                format!("{}°", fixed_text(a, base_digits::AMPLITUDE))
            }),
            c.beat_error_ms.map_or("-".into(), |b| {
                format!("{} ms", fixed_text(b.abs(), base_digits::BEAT_ERROR))
            }),
        );
        if c.rate_s_per_day.is_none() {
            println!(
                "             {} s measured after the {} s settle: no readings from so short a stretch.",
                fixed_text((c.to_s - c.from_s).max(0.0), 0),
                fixed_text(c.from_s, 0)
            );
        }
    }
    match &r.power_reserve {
        Some(Some(p)) => println!("{}", p.line()),
        Some(None) => println!("{}.", power_reserve::NO_RUN),
        None => {}
    }
    println!("Added to     {}", r.session_file);
}

/// What `record` says as it starts: the position, the input, the folder,
/// and how long it records.
fn say_recording(o: &Options, pos: Position, label: &str, dir: &Path) {
    if o.power_reserve {
        eprintln!(
            "recording {} ({}) from '{}' into {} until the watch stops (at most {}); \
             keep the watch still and the computer awake",
            pos.common(),
            pos.description(),
            label,
            dir.display(),
            power_reserve::limit_text()
        );
    } else {
        eprintln!(
            "recording {} ({}) for {} s from '{}' into {}; keep the watch still until it says done",
            pos.common(),
            pos.description(),
            fixed_text(o.seconds, 0),
            label,
            dir.display()
        );
    }
}

/// What `record` says about a break: sound the input dropped (#483), or a
/// stop in its sound.
fn say_break(lost: &breaks::Live) {
    match *lost {
        breaks::Live::Dropped(gap) => eprintln!(
            "  {} of sound was lost (the input's queue filled); left out as a break",
            timegrapher_core::breaks::lost_text(gap)
        ),
        breaks::Live::Break(gap) => {
            eprintln!(
                "  the sound stopped for {} s (the computer slept, or the input fell silent?); \
                 left out as a break",
                fixed_text(gap, 1)
            );
        }
        breaks::Live::Glitch => {
            eprintln!("  {}", timegrapher_core::breaks::GLITCH_TEXT);
        }
        // The start of the sound that came late before a break: said with it.
        breaks::Live::Block(_) | breaks::Live::Late | breaks::Live::Cut => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::stream::StreamConfig;

    /// The notes `record` gives when a beat rate is set aside, each as a
    /// whole line (Hugh on #2321).
    #[test]
    fn a_rate_set_aside_says_how_the_take_is_read() {
        let set = |bph, bph_from| Settings {
            watch: None,
            calibre: None,
            bph,
            bph_from,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let why = "Grandpa's beat rate of 10800 bph is set aside, outside 12000 to 72000 bph";
        assert_eq!(watch_set_aside_note(&set(None, None), None), None);
        assert_eq!(
            watch_set_aside_note(&set(None, None), Some(why)).unwrap(),
            "note: Grandpa's beat rate of 10800 bph is set aside, outside 12000 to 72000 bph, \
             so this take is read on Auto"
        );
        let calibre = Some(timegrapher_core::set_rate::BphFrom::Calibre);
        assert_eq!(
            watch_set_aside_note(&set(Some(21_600), calibre), Some(why)).unwrap(),
            "note: Grandpa's beat rate of 10800 bph is set aside, outside 12000 to 72000 bph, \
             so this take is read at the calibre's 21600 bph"
        );
        let user = timegrapher_core::calibre_store::UserCalibres::default();
        let iwc = take::calibre_named("IWC 9520", &user);
        assert_eq!(
            calibre_set_aside_note(iwc.as_ref(), None).unwrap(),
            "note: the IWC 9520's beat rate of 8000 bph is set aside, outside 12000 to 72000 bph, \
             so this take is read on Auto"
        );
        assert_eq!(calibre_set_aside_note(iwc.as_ref(), Some(18_000)), None);
    }

    #[test]
    fn live_trend_sources_stay_aligned_when_older_points_are_thinned() {
        use session::BeatErrorSource::{Drop, Unlock};
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-live-sources-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("live.json");
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let mut feed = Feed::new(&path, Position::CH, 20.0, 48000, &set);
        let sound = generate(
            &SynthConfig {
                duration_s: 20.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        for chunk in sound.samples.chunks(4800) {
            feed.live.push(chunk);
        }
        feed.trend = (0..MAX_TREND)
            .map(|i| {
                let (value, source) = if i % 2 == 0 {
                    (0.2, Unlock)
                } else {
                    (0.8, Drop)
                };
                (
                    [Some(i as f64 / 100.0), None, None, Some(value)],
                    Some(source),
                )
            })
            .collect();
        feed.finish();
        let doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let trend = &doc["trend"];
        let times = trend["t_s"].as_array().unwrap();
        let sources = trend["beat_error_source"].as_array().unwrap();
        let values = trend["beat_error"].as_array().unwrap();
        assert!(times.len() < MAX_TREND);
        assert_eq!(times.len(), sources.len());
        assert_eq!(times.len(), values.len());
        for i in 0..times.len() - 1 {
            let original = (times[i].as_f64().unwrap() * 100.0).round() as usize;
            let (value, source) = if original.is_multiple_of(2) {
                (0.2, "unlock")
            } else {
                (0.8, "drop")
            };
            assert_eq!(sources[i], source);
            assert_eq!(values[i], value);
        }
        assert!(doc["reading"]["beat_error_source"].is_string());
        assert_eq!(
            sources.last().unwrap(),
            &doc["reading"]["beat_error_source"]
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// The written trend covers the whole take, evenly, in at most
    /// `MAX_TREND` points, and ends at the done frame's reading (#2318:
    /// the rule before kept the first point and then only the newest
    /// stretch, so a long take's middle was gone).
    #[test]
    fn live_trend_keeps_the_whole_take_evenly() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-live-whole-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("live.json");
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let mut feed = Feed::new(&path, Position::CH, 20.0, 48000, &set);
        let sound = generate(
            &SynthConfig {
                duration_s: 20.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        for chunk in sound.samples.chunks(4800) {
            feed.live.push(chunk);
        }
        // 7,200 readings over the first 18 s: two hours' worth, on a grid
        // scaled to the 20 s of sound, from a first step of 1/300 s (so
        // the step ends at 32/300 s, which doesn't divide 20 s).
        assert_eq!(feed.trend_step_s, 1.0, "the step starts at 1 s");
        feed.trend_step_s = 1.0 / 300.0;
        let keep = |feed: &mut Feed, t: f64| {
            let at = |p: &TrendPoint| p.0[0].unwrap();
            feed.trend_newest = keep_trend_point(
                &mut feed.trend,
                &mut feed.trend_step_s,
                MAX_TREND,
                at,
                ([Some(t), None, None, None], None),
            );
        };
        for i in 0..7200 {
            keep(&mut feed, i as f64 / 400.0);
        }
        // One more reading early in the step the done frame falls in, so
        // the done frame is not kept and is given as the newest.
        let recorded = feed.live.duration_s();
        let step = feed.trend_step_s;
        let in_last = (recorded / step).floor() * step + 1.0 / 400.0;
        assert!(in_last < recorded, "{in_last} {recorded}");
        keep(&mut feed, in_last);
        feed.finish();
        let doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let times: Vec<f64> = doc["trend"]["t_s"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_f64().unwrap())
            .collect();
        assert!(times.len() <= MAX_TREND, "{} points", times.len());
        assert!(times.len() > MAX_TREND / 2, "{} points", times.len());
        assert_eq!(times[0], 0.0);
        // The written trend ends at the done frame, the newest reading,
        // after the kept reading in its step, each time once.
        assert_eq!(*times.last().unwrap(), doc["recorded_s"].as_f64().unwrap());
        assert_eq!(times[times.len() - 2], in_last);
        assert!(times.windows(2).all(|w| w[1] > w[0]), "out of order");
        assert_eq!(feed.trend_step_s, step);
        let gaps: Vec<f64> = times[..times.len() - 2]
            .windows(2)
            .map(|w| w[1] - w[0])
            .collect();
        // Each kept point is the first heard in its step: even to within
        // one reading's spacing.
        let even = |g: &f64| (g - step).abs() <= 1.0 / 400.0 + 1e-9;
        assert!(gaps.iter().all(even), "uneven: {gaps:?}");
        assert!(times.iter().any(|t| (t - 9.0).abs() <= step), "middle gone");
        let _ = fs::remove_dir_all(dir);
    }

    /// #2318: with the Tock late, live names the sides the other way round
    /// about 10 s in and numbers every beat so far one further. A beat the
    /// strip has written keeps its `lead_ms` (it jumped a beat period, 125
    /// ms at 28,800 bph), and its `side` changes only with the strip's
    /// `generation`.
    #[test]
    fn a_written_strip_beat_keeps_its_lead_when_the_sides_are_named() {
        use std::collections::BTreeMap;
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-live-strip-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("live.json");
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let mut feed = Feed::new(&path, Position::CH, 20.0, 48000, &set);
        let sound = generate(
            &SynthConfig {
                duration_s: 20.0,
                beat_error_ms: -1.5,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        // Each written beat's lead, side and the strip's generation, once
        // it is old enough not to be timed again, keyed by its time in 0.1 ms.
        let mut written: BTreeMap<i64, Vec<(f64, f64, u64)>> = BTreeMap::new();
        for chunk in sound.samples.chunks(48000) {
            feed.push(chunk);
            let doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let settled = doc["recorded_s"].as_f64().unwrap() - 5.0;
            let generation = doc["strip"]["generation"].as_u64().unwrap();
            for b in doc["strip"]["beats"].as_array().unwrap() {
                let [t, lead, side] = [0, 1, 2].map(|i| b[i].as_f64().unwrap());
                if t < settled {
                    let key = (t * 1e4).round() as i64;
                    written
                        .entry(key)
                        .or_default()
                        .push((lead, side, generation));
                }
            }
        }
        let mut swapped = 0;
        for seen in written.values() {
            let (lead, side, generation) = seen[0];
            for &(l, s, g) in seen {
                assert!((l - lead).abs() < 1.0, "lead {lead} then {l} ms");
                assert!(
                    s == side || g != generation,
                    "side swapped without a new generation"
                );
                swapped += usize::from(s != side);
            }
        }
        assert!(
            swapped > 0,
            "the beats written before the naming swap sides"
        );
        assert_eq!(feed.strip_generation, 1, "the sides named once");
        let _ = fs::remove_dir_all(dir);
    }

    /// The done frame's figures are the saved take's of the same sound,
    /// to the bit, as the app's Stop gives them (#1987).
    #[test]
    fn the_done_frame_reads_as_the_saved_take() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-live-done-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("live.json");
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let mut feed = Feed::new(&path, Position::CH, 20.0, 48000, &set);
        let sound = generate(
            &SynthConfig {
                duration_s: 20.0,
                rate_s_per_day: 7.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        for chunk in sound.samples.chunks(960) {
            feed.push(chunk);
        }
        feed.finish();
        let cfg = feed.live.config().clone();
        let stream = StreamConfig {
            analysis: cfg.analysis.clone(),
            ..Default::default()
        };
        let log = timegrapher_core::stream::analyze_samples(&sound.samples, 48000, &stream);
        let saved = LiveAnalyzer::from_log(log, cfg).reading(AVERAGE_S);
        let doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let done = &doc["reading"];
        assert_eq!(doc["done"], true);
        assert_eq!(done["time_s"].as_f64(), Some(saved.time_s));
        assert_eq!(done["rate_s_per_day"].as_f64(), saved.rate_s_per_day);
        assert!(saved.rate_s_per_day.is_some());
        let _ = fs::remove_dir_all(dir);
    }

    /// The take in `dir` checked as `record` checks the take it saved:
    /// listed in its own session file, here with no clock log.
    fn check_saved(dir: &Path, set: &Settings) -> Result<Check, String> {
        let text = format!(
            "{}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
            header(set)
        );
        fs::write(dir.join(MANIFEST), text).unwrap();
        check(dir, set)
    }

    /// A take that settles to its end, by its session file's own
    /// `settle_s`, is checked over an empty stretch at its end, as
    /// `session` reads nothing of it: not over the reader's default
    /// settling (#294).
    #[test]
    fn a_take_that_settles_to_its_end_is_checked_over_nothing() {
        let dir = std::env::temp_dir().join(format!("tg-record-unsettled-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let watch = timegrapher_core::synth::generate(
            &timegrapher_core::synth::SynthConfig {
                duration_s: 30.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        audio::write_wav(&dir.join("audio-001.wav"), &watch).unwrap();
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let text = format!(
            "{}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\nsettle_s = 60\n",
            header(&set)
        );
        fs::write(dir.join(MANIFEST), text).unwrap();
        let c = check(&dir, &set).unwrap();
        assert_eq!((c.from_s, c.to_s), (30.0, 30.0));
        assert_eq!(c.rate_s_per_day, None);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A noisy recording gives a percentage only when its beat rate was supplied.
    #[test]
    fn noise_without_a_set_rate_has_no_guessed_percent_in_the_quick_check() {
        let dir =
            std::env::temp_dir().join(format!("tg-record-noise-percent-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut seed = 7u64;
        let samples = (0..48_000 * 30)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed as i64 as f64 / i64::MAX as f64 * 0.1) as f32
            })
            .collect();
        audio::write_wav(
            &dir.join("audio-001.wav"),
            &audio::Audio {
                sample_rate: 48_000,
                samples,
            },
        )
        .unwrap();
        for bph in [None, Some(28800)] {
            let set = Settings {
                watch: None,
                calibre: None,
                bph,
                bph_from: None,
                lift: 52.0,
                lift_known: true,
                lift_from: take::SettingFrom::Given,
                settle_s: Some(0.0),
                escapement: Escapement::SwissLever,
                calibre_row: None,
            };
            let c = check_saved(&dir, &set).unwrap();
            assert!(!c.watch_heard);
            assert_eq!(c.bph_set, bph);
            assert!(
                c.timing_scatter_fraction.is_some(),
                "raw numerical evidence is retained"
            );
            let words = facts(&c).join(" ");
            assert!(words.contains("timing scatter"), "{words}");
            assert_eq!(words.contains("% of a beat"), bph.is_some(), "{words}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    /// A Power Reserve take's hours are read across the pauses its
    /// session.json lists, as `session` reads a take: an hour's span is
    /// true time, the pause's included.
    #[test]
    fn a_power_reserve_hour_spans_the_pauses_its_take_lists() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-record-pause-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // 300 s of a watch, heard for the first 90.03 s and from 210.03 s.
        let (pause, gap) = (90.03, 120.0);
        let watch = generate(
            &SynthConfig {
                duration_s: 300.0,
                rate_s_per_day: 6.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let sr = watch.sample_rate;
        let cut = |t: f64| (t * sr as f64) as usize;
        let mut samples = watch.samples[..cut(pause)].to_vec();
        samples.extend_from_slice(&watch.samples[cut(pause + gap)..]);
        audio::write_wav(
            &dir.join("take_part01-001.wav"),
            &audio::Audio {
                samples,
                sample_rate: sr,
            },
        )
        .unwrap();
        fs::write(
            dir.join("session.json"),
            format!(r#"{{"breaks": [{{"audio_s": {pause}, "gap_s": {gap}}}]}}"#),
        )
        .unwrap();
        let r = reserve_results(
            &dir,
            "2026-10-27T18:00:00Z",
            Position::parse("DU").unwrap(),
            (&reserve_set(Some(28800)), [Some(28800); 2]),
            (power_reserve::Ending::ByHand, &Default::default()),
        )
        .unwrap()
        .unwrap();
        let heard_s = r.last_beat_s - r.first_beat_s;
        assert_eq!(r.hours.len(), 1);
        assert!(
            (r.hours[0].span_s - (heard_s + gap)).abs() < 1.0,
            "an hour of {} s for {heard_s} s heard and a {gap} s pause",
            r.hours[0].span_s
        );
        // Read at the take's own lift, from the session file `record`
        // writes in it: a smaller lift reads a smaller amplitude (#508).
        let amplitude = |r: &power_reserve::Results| r.hours[0].amplitude_deg.unwrap();
        fs::write(
            dir.join(MANIFEST),
            "bph = 28800\nlift = 40\nlift_known = true\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
        )
        .unwrap();
        let at_40 = reserve_results(
            &dir,
            "2026-10-27T18:00:00Z",
            Position::parse("DU").unwrap(),
            (&reserve_set(Some(28800)), [Some(28800); 2]),
            (power_reserve::Ending::ByHand, &Default::default()),
        )
        .unwrap()
        .unwrap();
        assert!(
            amplitude(&at_40) < amplitude(&r) - 10.0,
            "{} deg at a 40 deg lift, {} deg at the default",
            amplitude(&at_40),
            amplitude(&r)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The quick check hears the whole take, every hour of it, not the
    /// first alone (#508): clipping in a later hour is counted, at the
    /// take's peak level, as `analyze` counts it in that hour.
    #[test]
    fn the_quick_check_counts_clipping_in_a_later_hour() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-record-whole-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        };
        let quiet = generate(&cfg, |_| 280.0, |_| 0.0);
        let loud = audio::Audio {
            samples: quiet
                .samples
                .iter()
                .map(|v| (v * 40.0).clamp(-1.0, 1.0))
                .collect(),
            sample_rate: quiet.sample_rate,
        };
        audio::write_wav(&dir.join("audio-001.wav"), &quiet).unwrap();
        audio::write_wav(&dir.join("audio-002.wav"), &loud).unwrap();
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: Some(0.0),
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let c = check_saved(&dir, &set).unwrap();
        // The loud hour as read back from its file, alone.
        let read_back = audio::load(&dir.join("audio-002.wav")).unwrap();
        let alone =
            timegrapher_core::analyze(&read_back, &timegrapher_core::AnalysisConfig::default());
        let hour = alone.summary.clipping;
        assert!(hour.beats > 0, "no clipping in the loud hour");
        assert!(
            c.clipping.beats.abs_diff(hour.beats) <= 2,
            "{} clipped beats in the take, {} in its loud hour",
            c.clipping.beats,
            hour.beats
        );
        assert_eq!(c.clipping.peak_dbfs, hour.peak_dbfs);
        assert!(
            c.from_s == 0.0 && c.to_s > 110.0,
            "{} to {} s",
            c.from_s,
            c.to_s
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A take whose unlock is never found is checked with the drop's beat
    /// error, as `session` reads the take.
    #[test]
    fn a_take_whose_unlock_is_never_found_is_checked_with_the_drops_beat_error() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-record-unlock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut cfg = SynthConfig {
            duration_s: 60.0,
            beat_error_ms: 0.8,
            ..Default::default()
        };
        cfg.sounds[0].gain = 0.0;
        let wav = dir.join("audio-001.wav");
        audio::write_wav(&wav, &generate(&cfg, |_| 250.0, |_| 0.0)).unwrap();
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let c = check_saved(&dir, &set).unwrap();
        let mut scfg = StreamConfig::default();
        scfg.analysis.bph = set.bph;
        let settings = take::EntrySettings {
            stream: scfg,
            card_clock: true,
            settle_s: None,
        };
        let opened = take::open_files(
            std::slice::from_ref(&wav),
            None,
            &settings,
            |_| Ok(None),
            |_| Ok(None),
            |_, _| {},
        )
        .unwrap();
        let m = session::measure(&opened.log, None, c.from_s, c.to_s);
        assert_eq!(m.beat_error_unlock_ms, None, "the unlock is never found");
        assert!(m.beat_error_ms.is_some());
        assert_eq!(c.beat_error_ms, m.beat_error_ms);
        assert_eq!(c.beat_error_source, Some(session::BeatErrorSource::Drop));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Two `record`s adding to one new session folder at the same moment
    /// each keep their entry: the audit of 2026-10-26 (finding ARCH-03)
    /// found the second wrote over the first. Each of six here starts as
    /// if the folder had no session file yet.
    #[test]
    fn records_at_once_each_keep_their_entry() {
        let base = std::env::temp_dir().join(format!("tg-record-at-once-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let folder = base.join("session");
        fs::create_dir_all(&folder).unwrap();
        let set = Settings {
            watch: None,
            calibre: None,
            bph: Some(28800),
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        };
        let check = || Check {
            input_failed: None,
            bph_set_from: None,
            caveats: Vec::new(),
            from_s: 0.0,
            to_s: 1.0,
            watch_heard: true,
            timing_scatter_ms: None,
            timing_scatter_fraction: None,
            bph: Some(28800),
            bph_set: Some(28800),
            beats_found: 8,
            beats_expected: Some(8),
            rate_s_per_day: None,
            measured: None,
            amplitude_deg: None,
            beat_error_ms: None,
            beat_error_source: None,
            clipping: Clipping {
                samples: 0,
                beats: 0,
                beat_fraction: 0.0,
                peak_dbfs: -20.0,
            },
        };
        let positions = ["DU", "DD", "CU", "CD", "CL", "CR"];
        let start = std::sync::Barrier::new(positions.len());
        std::thread::scope(|s| {
            for p in positions {
                let (folder, set, start) = (&folder, &set, &start);
                s.spawn(move || {
                    let mut o = options(folder.clone());
                    o.position = p.into();
                    let pos = Position::parse(p).unwrap();
                    let take = folder.join(format!("take_{p}"));
                    start.wait();
                    add_to_session(&o, pos, set, &take, "2026-10-28T00:00:00Z", &check(), None)
                        .unwrap()
                        .1
                        .unwrap();
                });
            }
        });
        let m: Manifest =
            toml::from_str(&fs::read_to_string(folder.join(MANIFEST)).unwrap()).unwrap();
        let mut files: Vec<String> = m.recordings.iter().map(|r| r.file.clone()).collect();
        files.sort();
        let mut want: Vec<String> = positions.iter().map(|p| format!("take_{p}")).collect();
        want.sort();
        assert_eq!(files, want);
        // And nothing else is left in the folder.
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&base);
    }

    /// The results are read at both of the test's rates, its hours' and
    /// its runs' (#4081): apart after another watch, and both the watch's
    /// own when it only loses a side (#4134).
    #[test]
    fn a_test_whose_watch_loses_a_side_ends_with_both_rates() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let ended = |then: SynthConfig| {
            let mut stop = StopWatch::new(48_000, &reserve_set(None));
            let first = SynthConfig {
                duration_s: 60.0,
                ..Default::default()
            };
            for cfg in [first, then] {
                for s in generate(&cfg, |_| 280.0, |_| 0.0).samples.chunks(48_000) {
                    assert_eq!(stop.push(s), None);
                }
            }
            // Its sound ran out, unless a stop was asked for (#4513).
            assert_eq!(stop.ended(false, false).0, power_reserve::Ending::TakeEnded);
            stop.ended(true, false)
        };
        let by_hand = |rates: [Option<u32>; 2]| (power_reserve::Ending::ByHand, rates);
        let one_side = SynthConfig {
            duration_s: 30.0,
            odd_gains: Some([0.0; 3]),
            ..Default::default()
        };
        assert_eq!(ended(one_side), by_hand([Some(28_800); 2]));
        let slower = SynthConfig {
            duration_s: 30.0,
            bph: 18_000,
            ..Default::default()
        };
        assert_eq!(ended(slower), by_hand([Some(28_800), Some(18_000)]));
    }

    /// The settings a Power Reserve Test is read with here: rate `bph`,
    /// no calibre.
    fn reserve_set(bph: Option<u32>) -> Settings {
        Settings {
            watch: None,
            calibre: None,
            bph,
            bph_from: None,
            lift: 52.0,
            lift_known: true,
            lift_from: take::SettingFrom::Given,
            settle_s: None,
            escapement: Escapement::SwissLever,
            calibre_row: None,
        }
    }

    /// #2614: the take `record` saved is opened with the calibre's row it
    /// resolved, as `session` opens it, so the row's escape wheel teeth
    /// are read and not the default's.
    #[test]
    fn a_saved_take_is_opened_with_its_calibre_row() {
        let dir = std::env::temp_dir().join(format!("tg-record-row-{}", std::process::id()));
        let mut o = options(dir);
        o.calibre = Some("Rolex 3135".into());
        let (set, _) = resolved(&o, None, &UserCalibres::default()).unwrap();
        let row = set.calibre_row.as_ref().expect("the calibre's row is kept");
        assert_eq!(row.escape_teeth, Some(20));
        assert_ne!(take::ESCAPE_TEETH, 20);
        // The take's own session file, as `record` writes it.
        let text = format!(
            "{}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
            header(&set)
        );
        let m: Manifest = toml::from_str(&text).unwrap();
        let stream = set.take_stream(&m, take::Given::default());
        assert_eq!(stream.analysis.escape_teeth, 20);
        assert_eq!(stream.analysis.bph, Some(28800));
        assert_eq!(stream.analysis.amplitude.lift_deg, 52.0);
    }

    /// #2614: joining a folder whose session file names the calibre, the
    /// take is still opened with that calibre's row, and for the
    /// escapement the folder's file names (#2345), which the take's own
    /// file keeps, to be read alone (#4497).
    #[test]
    fn a_take_joining_a_session_file_keeps_its_row_and_escapement() {
        let dir = std::env::temp_dir().join(format!("tg-record-row-file-{}", std::process::id()));
        let o = options(dir);
        let folder: Manifest =
            toml::from_str("calibre = \"Rolex 3135\"\nescapement = \"co-axial\"\n").unwrap();
        let (set, _) = resolved(&o, Some(folder), &UserCalibres::default()).unwrap();
        let row = set.calibre_row.as_ref().expect("the calibre's row is kept");
        assert_eq!(row.escape_teeth, Some(20));
        assert_eq!(row.escapement, None);
        assert_eq!(set.escapement, Escapement::CoAxial);
        let text = format!(
            "{}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
            header(&set)
        );
        let m: Manifest = toml::from_str(&text).unwrap();
        assert_eq!(m.escapement, Some(Escapement::CoAxial));
        let stream = set.take_stream(&m, take::Given::default());
        assert_eq!(stream.analysis.escape_teeth, 20);
        assert_eq!(stream.analysis.amplitude.escapement, Escapement::CoAxial);
    }

    /// A take of a co-axial calibre of the user's own keeps its escapement
    /// (#4263), or the other the folder's file names (#4497); one of a table
    /// row leaves it to the table.
    #[test]
    fn a_take_of_your_own_co_axial_calibre_keeps_its_escapement() {
        let user: UserCalibres = serde_json::from_value(json!({
            "schema": calibre_store::SCHEMA,
            "custom": [{"name": "Mine", "escapement": {"kind": "co-axial", "source": "You"}}],
        }))
        .unwrap();
        let mut o = options(PathBuf::from("unused-settings-folder"));
        for (calibre, kept) in [("Mine", Some(Escapement::CoAxial)), ("Omega 3861", None)] {
            o.calibre = Some(calibre.into());
            let set = settings_with(&o, None, &user).unwrap();
            assert_eq!(set.escapement, Escapement::CoAxial, "{calibre}");
            let saved: Manifest = toml::from_str(&header(&set)).unwrap();
            assert_eq!(saved.escapement, kept, "{calibre}");
        }
        // A label nothing is known by has its takes read as a lever's (#4611).
        o.calibre = Some("Mine".into());
        let label = toml::from_str("calibre = \"Shop label\"").unwrap();
        let e = settings_with(&o, Some(label), &user).err().unwrap();
        assert!(e.contains("would not be read there as the Mine's"), "{e}");
        let folder = toml::from_str("escapement = \"swiss lever\"").unwrap();
        let set = settings_with(&o, Some(folder), &user).unwrap();
        assert_eq!(set.escapement_kept(), Some(Escapement::SwissLever));
    }

    /// Another calibre than the session file's can't join it, as another
    /// lift can't: its take would be read by the file's name (#4497). The
    /// same one by another name can.
    #[test]
    fn another_calibre_than_the_sessions_is_refused() {
        let user = UserCalibres::default();
        let mut o = options(PathBuf::from("unused-settings-folder"));
        for (there, own, given) in [
            ("Seiko 7S26", "co-axial", "Omega 3861"),
            ("Omega 3861", "swiss lever", "Seiko 7S26"),
        ] {
            let file = || {
                let text = format!("calibre = \"{there}\"\nescapement = \"{own}\"");
                Some(toml::from_str::<Manifest>(&text).unwrap())
            };
            o.calibre = Some(given.into());
            let e = settings_with(&o, file(), &user).err().unwrap();
            let said = format!("says calibre {there}, and this take would be {given}");
            assert!(e.contains(&said), "{e}");
            o.calibre = there.split(' ').nth(1).map(Into::into);
            let set = settings_with(&o, file(), &user).unwrap();
            assert_eq!(set.escapement_kept().map(|x| x.key()), Some(own));
        }
    }

    /// A co-axial calibre given for a file that names none known can't join it:
    /// `session` would read the take as a Swiss lever's there (#4611). A
    /// lever's can, and so can a co-axial's where the file names the
    /// escapement.
    #[test]
    fn a_co_axial_take_is_refused_by_a_file_that_names_no_calibre() {
        let user = UserCalibres::default();
        let mut o = options(PathBuf::from("unused-settings-folder"));
        let mut read = |given: &str, line: &str| {
            o.calibre = Some(given.into());
            // At the calibre's own lift, which the file has to give (#4614).
            let lift = if given == "3861" { 38 } else { 53 };
            let m = toml::from_str(&format!("{line}\nbph = 21600\nlift = {lift}\n")).unwrap();
            settings_with(&o, Some(m), &user).map(|s| s.escapement)
        };
        let why = "names no known calibre, so this take would not be read there as the Omega \
                   3861's, a co-axial; name the calibre in the file, or record into another folder";
        for line in ["", "calibre = \" \"", "calibre = \"Shop label\""] {
            let e = read("3861", line).unwrap_err();
            assert!(e.ends_with(why), "{e}");
        }
        use Escapement::{CoAxial, SwissLever};
        for (given, line, escapement) in [
            ("3861", "calibre = \"Omega 3861\"", CoAxial),
            ("3861", "escapement = \"co-axial\"", CoAxial),
            (
                "3861",
                "calibre = \"Shop label\"\nescapement = \"co-axial\"",
                CoAxial,
            ),
            ("3861", "escapement = \"swiss lever\"", SwissLever),
            ("7S26", "", SwissLever),
            ("7S26", "calibre = \"Shop label\"", SwissLever),
        ] {
            assert_eq!(read(given, line), Ok(escapement), "{given} into {line:?}");
        }
    }

    /// A beat rate or lift given for a take, by a flag or its --calibre,
    /// can't join a file that gives none, or whose calibre gives another:
    /// `session` would read the take without it (#4614). It can where the
    /// file's calibre gives the same, and the refusal says the lines to add.
    #[test]
    fn a_setting_the_session_file_leaves_out_is_refused() {
        let user = UserCalibres::default();
        let read = |calibre: Option<&str>, bph, lift, file: &str| {
            let mut o = options(PathBuf::from("unused-settings-folder"));
            (o.calibre, o.bph, o.lift) = (calibre.map(Into::into), bph, lift);
            settings_with(&o, Some(toml::from_str(file).unwrap()), &user).map(|s| (s.bph, s.lift))
        };
        let (seiko, rate) = ("calibre = \"Seiko 7S26\"", "bph = 21600");
        let known = "lift = 52\nlift_known = true";
        for (calibre, bph, lift, file, add) in [
            (None, None, Some(45.0), rate, "lift = 45, lift_known = true"),
            // The default's number, given: the file would have it assumed.
            (None, None, Some(52.0), rate, "lift = 52, lift_known = true"),
            (
                Some("7S26"),
                None,
                None,
                rate,
                "lift = 53, lift_known = true",
            ),
            (
                Some("7S26"),
                None,
                None,
                "",
                "bph = 21600, lift = 53, lift_known = true",
            ),
            (None, Some(18514), None, known, "bph = 18514"),
            // The file's calibre gives 21600 and 53.
            (
                None,
                None,
                Some(45.0),
                seiko,
                "lift = 45, lift_known = true",
            ),
            (None, Some(18514), None, seiko, "bph = 18514"),
        ] {
            let e = read(calibre, bph, lift, file).unwrap_err();
            assert!(
                e.contains(&format!("add {add} at the top of the file")),
                "{file}: {e}"
            );
            // With the lines added, it joins as it was recorded.
            let file = format!("{}\n{file}", add.replace(", ", "\n"));
            let set = read(calibre, bph, lift, &file).unwrap();
            assert_eq!(bph.unwrap_or(set.0.unwrap()), set.0.unwrap(), "{file}");
            assert_eq!(lift.unwrap_or(set.1), set.1, "{file}");
        }
        let same = Ok((Some(21600), 53.0));
        assert_eq!(read(None, Some(21600), Some(53.0), seiko), same);
        assert_eq!(read(Some("7S26"), None, None, seiko), same);
        // Nothing given: read as the file has it.
        assert_eq!(read(None, None, None, rate), Ok((Some(21600), 52.0)));
        assert_eq!(read(None, None, None, ""), Ok((None, 52.0)));
    }

    /// A take joins its session only while the file still gives it the
    /// calibre and escapement it was recorded with, whatever was edited
    /// (#4574). The same calibre by another name still joins.
    #[test]
    fn a_take_joins_only_with_the_calibre_it_was_recorded_with() {
        let dir = std::env::temp_dir().join(format!("tg-record-joins-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // What `record` says of a take started with `was` (and `given`,
        // its --calibre) once the file is `now`, all at one rate and lift.
        let joins = |was: &str, given: Option<&str>, now: &str| {
            let mut o = options(dir.clone());
            o.calibre = given.map(Into::into);
            let write = |head: &str| {
                let text = format!("{head}\nbph = 21600\nlift = 53\nlift_known = true\n");
                fs::write(dir.join(MANIFEST), text).unwrap();
            };
            write(was);
            let set = settings(&o).unwrap();
            write(now);
            still_joins(&o, &set)
        };
        let seiko = "calibre = \"Seiko 7S26\"";
        let omega = "calibre = \"Omega 3861\"";
        let label = "calibre = \"Shop label\"";
        let refused = |was: &str, now: &str, why: &str| {
            assert_eq!(
                joins(was, None, now),
                Err(why.to_string()),
                "{was} -> {now}"
            );
        };
        let by = ", and this take was recorded with";
        let (s, x) = ("calibre Seiko 7S26", "calibre Omega 3861");
        refused(seiko, omega, &format!("The file now gives {x}{by} {s}"));
        refused(omega, seiko, &format!("The file now gives {s}{by} {x}"));
        refused("", seiko, &format!("The file now gives {s}{by} no calibre"));
        refused(seiko, "", &format!("The file now gives no calibre{by} {s}"));
        refused(
            seiko,
            label,
            &format!("The file now gives calibre Shop label{by} {s}"),
        );
        // The same calibre, set to be read for the other escapement: with
        // the calibre from the file, or given.
        let coaxial = format!("{seiko}\nescapement = \"co-axial\"");
        let why = format!("The file now gives escapement co-axial{by} escapement swiss lever");
        refused(seiko, &coaxial, &why);
        assert_eq!(joins(seiko, Some("Seiko 7S26"), &coaxial), Err(why));
        // Nothing the take is read with differs.
        let short = "calibre = \"7S26\"";
        let lever = format!("{seiko}\nescapement = \"swiss lever\"");
        for (was, given, now) in [
            (seiko, None, seiko),
            (seiko, None, short),
            (seiko, None, &lever),
            (label, None, label),
            (label, Some("Seiko 7S26"), label),
            ("", None, "calibre = \"\""),
        ] {
            assert_eq!(joins(was, given, now), Ok(()), "{was} -> {now}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    pub(super) fn options(folder: PathBuf) -> Options {
        Options {
            folder: Some(folder),
            library: None,
            position: "DU".into(),
            seconds: 1.0,
            device: None,
            file: None,
            watch: None,
            calibre: None,
            bph: None,
            lift: None,
            wind_h: None,
            temperature_c: None,
            json: false,
            live: None,
            power_reserve: false,
            stop_file: None,
        }
    }

    /// A Power Reserve run from a file: recording stops ten minutes after
    /// the watch does, and the run and its hour are kept beside the take.
    #[test]
    fn a_power_reserve_run_stops_with_the_watch_and_keeps_its_run() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let base = std::env::temp_dir().join(format!("tg-record-reserve-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let mut a = generate(
            &SynthConfig {
                duration_s: 120.0,
                rate_s_per_day: 5.0,
                ..Default::default()
            },
            |_| 260.0,
            |_| 0.0,
        );
        // The watch stops at 120 s; the file runs on silent to 760 s.
        a.samples.resize(a.sample_rate as usize * 760, 0.0);
        let wav = base.join("run.wav");
        audio::write_wav(&wav, &a).unwrap();
        let folder = base.join("session");
        let mut o = options(folder.clone());
        o.position = "CL".into();
        o.file = Some(wav);
        o.bph = Some(28800);
        o.power_reserve = true;
        // A stop file that never appears changes nothing.
        o.stop_file = Some(base.join("never"));
        let (_, rep, _) = record(&o).unwrap();
        assert!(!rep.stopped_early);
        let r = power_reserve::Results::from_json(
            &fs::read_to_string(folder.join(power_reserve::FILE)).unwrap(),
        )
        .unwrap();
        assert_eq!(r.ending, power_reserve::Ending::Stopped);
        assert_eq!(r.times, Some(power_reserve::Times::Sound));
        assert_eq!(r.position, "CL");
        assert!((r.run_s - 120.0).abs() < 1.0, "{}", r.run_s);
        assert_eq!(r.hours.len(), 1);
        assert!(
            (r.hours[0].rate_s_per_day.unwrap() - 5.0).abs() < 1.0,
            "{:?}",
            r.hours
        );
        // It stopped listening once the watch had been silent ten minutes.
        let take = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.is_dir())
            .unwrap();
        let files = timegrapher_core::recording_order::recordings_in(&take, &[]).unwrap();
        let info = audio::info(&files[0]).unwrap();
        let secs = info.frames.unwrap() as f64 / f64::from(info.sample_rate);
        assert!(secs > 715.0 && secs < 740.0, "{secs}");
        let _ = fs::remove_dir_all(&base);
    }

    /// `--stop-file` ends a Power Reserve run as Stop Test does: by hand,
    /// with its run and hours kept beside the take, the take shorter than
    /// the sound on offer.
    #[test]
    fn a_stop_file_ends_a_power_reserve_run_by_hand() {
        use timegrapher_core::synth::{generate, SynthConfig};
        let base = std::env::temp_dir().join(format!("tg-record-stop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let a = generate(
            &SynthConfig {
                duration_s: 60.0,
                rate_s_per_day: 5.0,
                ..Default::default()
            },
            |_| 260.0,
            |_| 0.0,
        );
        let wav = base.join("run.wav");
        audio::write_wav(&wav, &a).unwrap();
        let folder = base.join("session");
        let stop = base.join("stop");
        let mut o = options(folder.clone());
        o.file = Some(wav);
        o.bph = Some(28800);
        o.power_reserve = true;
        // Played back in real time, so the stop comes part way through:
        // once the live file says 12 s have been heard, however slowly a
        // busy machine plays them back (#2549), and never after the
        // recording is done.
        let live_path = base.join("live.json");
        o.live = Some(live_path.clone());
        o.stop_file = Some(stop.clone());
        let asker = std::thread::spawn(move || loop {
            let doc: Option<serde_json::Value> = fs::read_to_string(&live_path)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok());
            if let Some(d) = doc {
                if d["done"].as_bool() == Some(true) {
                    break;
                }
                if d["recorded_s"].as_f64().is_some_and(|s| s >= 12.0) {
                    fs::write(&stop, "").unwrap();
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        });
        let (_, rep, _) = record(&o).unwrap();
        asker.join().unwrap();
        assert!(rep.stopped_early);
        let r = power_reserve::Results::from_json(
            &fs::read_to_string(folder.join(power_reserve::FILE)).unwrap(),
        )
        .unwrap();
        assert_eq!(r.ending, power_reserve::Ending::ByHand);
        let take = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.is_dir())
            .unwrap();
        let files = timegrapher_core::recording_order::recordings_in(&take, &[]).unwrap();
        let info = audio::info(&files[0]).unwrap();
        let secs = info.frames.unwrap() as f64 / f64::from(info.sample_rate);
        assert!(secs > 11.0 && secs < 30.0, "{secs}");
        // The take is in the session file, as any other is.
        let listed = fs::read_to_string(folder.join(MANIFEST)).unwrap();
        assert_eq!(listed.matches("[[recording]]").count(), 1, "{listed}");
        let _ = fs::remove_dir_all(&base);
    }

    /// A Power Reserve take that can't be renamed stays a take under its
    /// recording's own name, so its run is still written (#1734).
    #[test]
    fn a_reserve_take_that_cant_be_renamed_is_kept_where_it_is() {
        let base = std::env::temp_dir().join(format!("tg-record-rename-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let rec = base.join("2026-11-14T17-18-10_YM42_CR");
        fs::create_dir_all(&rec).unwrap();
        // A folder that isn't there can't take the recording.
        let to = base.join("missing").join("2026-11-14 17.18 Power Reserve");
        assert_eq!(file_reserve_take(rec.clone(), &to), rec);
        assert!(rec.is_dir());
        let free = base.join("2026-11-14 17.18 Power Reserve");
        assert_eq!(file_reserve_take(rec.clone(), &free), free);
        assert!(free.is_dir() && !rec.exists());
        let _ = fs::remove_dir_all(&base);
    }

    /// A stop file already there is refused before anything is made.
    #[test]
    fn a_stop_file_already_there_is_refused() {
        let base = std::env::temp_dir().join(format!("tg-record-stale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let stop = base.join("stop");
        fs::write(&stop, "").unwrap();
        let folder = base.join("session");
        let mut o = options(folder.clone());
        o.file = Some(base.join("missing.wav"));
        o.stop_file = Some(stop);
        let e = run(&o).unwrap_err();
        assert!(e.contains("already there"), "{e}");
        assert!(!folder.exists());
        let _ = fs::remove_dir_all(&base);
    }

    /// Where the lift came from, as `record`'s JSON says it (#1648): a
    /// session file's own, given, a calibre's, or the default.
    #[test]
    fn the_lift_says_where_it_came_from() {
        use timegrapher_core::take::SettingFrom;
        let user = UserCalibres::default();
        let mut o = options(PathBuf::from("unused-settings-folder"));
        let kept = || toml::from_str::<Manifest>("lift = 60\nlift_known = true\n").unwrap();
        let from = |o: &Options, m: Option<Manifest>| {
            let s = settings_with(o, m, &user).unwrap();
            (s.lift, s.lift_known, s.lift_from)
        };
        assert_eq!(from(&o, Some(kept())), (60.0, true, SettingFrom::Take));
        assert_eq!(from(&o, None), (52.0, false, SettingFrom::Default));
        o.lift = Some(60.0);
        assert_eq!(from(&o, Some(kept())), (60.0, true, SettingFrom::Given));
        assert_eq!(from(&o, None), (60.0, true, SettingFrom::Given));
        o.lift = None;
        o.calibre = Some("ETA 2824-2".into());
        assert_eq!(from(&o, None).2, SettingFrom::Calibre);
        // A second take of an ETA 2824-2 whose session file keeps its own
        // lift: the take's, though the table gives one too.
        o.calibre = None;
        let eta =
            toml::from_str::<Manifest>("calibre = \"ETA 2824-2\"\nlift = 48\nlift_known = true\n")
                .unwrap();
        assert_eq!(from(&o, Some(eta)), (48.0, true, SettingFrom::Take));
    }

    /// A session file's assumed lift gives way to the lift of the calibre
    /// it names; one it was given stands (#2226).
    #[test]
    fn record_reads_a_calibres_lift_over_a_session_files_assumed_one() {
        use timegrapher_core::take::SettingFrom;
        let user = UserCalibres::default();
        let o = options(PathBuf::from("unused-settings-folder"));
        let file = |known: bool| {
            toml::from_str::<Manifest>(&format!(
                "calibre = \"Unitas 6497-2\"\nlift = 52\nlift_known = {known}\n"
            ))
            .unwrap()
        };
        let set = settings_with(&o, Some(file(false)), &user).unwrap();
        assert_eq!(
            (set.lift, set.lift_known, set.lift_from),
            (44.0, true, SettingFrom::Calibre)
        );
        let set = settings_with(&o, Some(file(true)), &user).unwrap();
        assert_eq!(
            (set.lift, set.lift_known, set.lift_from),
            (52.0, true, SettingFrom::Take)
        );
    }

    #[test]
    fn custom_record_settings_inherit_only_missing_manifest_values_and_context() {
        let user: UserCalibres = serde_json::from_value(json!({
            "schema": calibre_store::SCHEMA,
            "custom":[{"name":"Bench 44","aliases":["Workshop-A"],"bph":21600,"lift_angle_deg":44.0,"escape_teeth":20,"wheels":[]}],
            "wheels":[],
        })).unwrap();
        let mut o = options(PathBuf::from("unused-settings-folder"));
        o.calibre = Some("Workshop-A".into());
        let supplied = settings_with(&o, None, &user).unwrap();
        assert_eq!(
            (supplied.bph, supplied.lift, supplied.lift_known),
            (Some(21600), 44.0, true)
        );
        assert_eq!(supplied.calibre.as_deref(), Some("Bench 44"));
        let saved: Manifest = toml::from_str(&header(&supplied)).unwrap();
        assert_eq!(
            (saved.bph, saved.lift, saved.lift_known),
            (Some(21600), Some(44.0), Some(true))
        );
        o.calibre = None;
        let inherited: Manifest = toml::from_str("calibre = \"Workshop-A\"\n").unwrap();
        let set = settings_with(&o, Some(inherited), &user).unwrap();
        assert_eq!(
            (set.bph, set.lift, set.lift_known),
            (Some(21600), 44.0, true)
        );
        assert_eq!(
            set.calibre.as_deref(),
            Some("Workshop-A"),
            "parent label preserved"
        );
        let persisted = || {
            toml::from_str("calibre = \"Workshop-A\"\nbph=18000\nlift=52\nlift_known=false")
                .unwrap()
        };
        let set = settings_with(&o, Some(persisted()), &user).unwrap();
        // An assumed lift gives way to the calibre's (#2226).
        assert_eq!(
            (set.bph, set.lift, set.lift_known),
            (Some(18000), 44.0, true)
        );
        o.lift = Some(52.0);
        assert!(settings_with(&o, Some(persisted()), &user)
            .err()
            .unwrap()
            .contains("assumed lift"));
        o.lift = None;
        o.bph = Some(28800);
        assert!(settings_with(&o, Some(persisted()), &user).is_err());
        o.bph = None;
        o.calibre = Some("Workshop-A".into());
        assert!(settings_with(&o, Some(persisted()), &user).is_err());
        o.calibre = Some("Unknown explicit".into());
        assert!(settings_with(&o, None, &user).is_err());
        o.calibre = None;
        let label: Manifest = toml::from_str("calibre=\"Unknown label\"\nlift_known=true").unwrap();
        let set = settings_with(&o, Some(label), &user).unwrap();
        assert_eq!((set.bph, set.lift, set.lift_known), (None, 52.0, false));
        assert_eq!(set.calibre.as_deref(), Some("Unknown label"));
    }

    #[test]
    fn recorded_lift_context_roundtrips_and_rejects_changed_session_context() {
        let dir = std::env::temp_dir().join(format!("tg-record-lift-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut o = options(dir.clone());
        let assumed = settings(&o).unwrap();
        assert_eq!(assumed.lift, 52.0);
        let saved: Manifest = toml::from_str(&header(&assumed)).unwrap();
        assert_eq!(saved.lift_known, Some(false));
        fs::write(dir.join(MANIFEST), header(&assumed)).unwrap();
        assert!(!settings(&o).unwrap().lift_known);
        o.lift = Some(52.0);
        let error = settings(&o).err().expect("same number, changed context");
        assert!(error.contains("assumed lift") && error.contains("another folder"));
        fs::remove_file(dir.join(MANIFEST)).unwrap();
        let supplied = settings(&o).unwrap();
        assert!(supplied.lift_known);
        let saved: Manifest = toml::from_str(&header(&supplied)).unwrap();
        assert_eq!(saved.lift_known, Some(true));
        fs::write(dir.join(MANIFEST), header(&supplied)).unwrap();
        o.lift = None;
        assert!(settings(&o).unwrap().lift_known);
        // An older file's default lift, with no marker, was assumed (#685).
        fs::write(dir.join(MANIFEST), "lift = 52\n").unwrap();
        assert!(!settings(&o).unwrap().lift_known, "an older file's default");
        fs::write(dir.join(MANIFEST), "lift = 49\n").unwrap();
        assert!(
            settings(&o).unwrap().lift_known,
            "an older file's own value"
        );
        fs::remove_file(dir.join(MANIFEST)).unwrap();
        o.calibre = Some("Unitas 6497-2".into());
        let calibre = settings(&o).unwrap();
        assert_eq!(calibre.lift, 44.0);
        assert!(calibre.lift_known);
        assert!(calibres::find("Seagull ST36")
            .unwrap()
            .lift_angle_deg
            .is_none());
        o.calibre = Some("Seagull ST36".into());
        let named = settings(&o).unwrap();
        assert_eq!(named.lift, 52.0);
        assert!(!named.lift_known, "a name alone does not supply a lift");
        fs::remove_dir_all(dir).unwrap();
    }

    /// A take in a new folder of its own, `name`, its sound the synth
    /// watches `parts` one after the other (each its beat rate and
    /// seconds; a rate of 0 is silence), as `record` keeps it.
    fn take_of_parts(name: &str, parts: &[(u32, f64)]) -> PathBuf {
        use timegrapher_core::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-record-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut samples = Vec::new();
        let sr = SynthConfig::default().sample_rate;
        for &(bph, duration_s) in parts {
            if bph == 0 {
                samples.resize(samples.len() + (duration_s * f64::from(sr)) as usize, 0.0);
                continue;
            }
            let cfg = SynthConfig {
                bph,
                duration_s,
                ..Default::default()
            };
            samples.extend(generate(&cfg, |_| 280.0, |_| 0.0).samples);
        }
        let a = audio::Audio {
            samples,
            sample_rate: sr,
        };
        audio::write_wav(&dir.join("take_part01-001.wav"), &a).unwrap();
        dir
    }

    /// The results of the take `dir` for a test whose live check ended it
    /// as `ending`, with no beat rate given.
    fn results_for(dir: &Path, ending: power_reserve::Ending) -> power_reserve::Results {
        let du = Position::parse("DU").unwrap();
        reserve_results(
            dir,
            "2026-11-28T09:00:00Z",
            du,
            (&reserve_set(None), [None; 2]),
            (ending, &Default::default()),
        )
        .unwrap()
        .unwrap()
    }

    /// #2502: a live stop that the saved sound contradicts (the watch heard
    /// to the take's end) is written as its own ending, never a stop and
    /// never by hand, with the saved reading's run: Norm's file A from
    /// #2527, 32 s of 72,000 clicks and then a 28,800 watch. The saved
    /// reading reads the whole take at the one rate it picks, so a live
    /// check misled by its lock doesn't mislead it too.
    #[test]
    fn a_live_stop_the_saved_sound_contradicts_ends_early() {
        use power_reserve::Ending;
        let dir = take_of_parts("not-stopped", &[(72_000, 32.0), (28_800, 120.0)]);
        let r = results_for(&dir, Ending::Stopped);
        assert_eq!(r.ending, Ending::StopNotConfirmed);
        assert_eq!(r.ending.text(), "Ended early while the watch still ran");
        assert_eq!(r.ending.short(), "Ended early");
        let v = serde_json::to_value(r.ending).unwrap();
        assert_eq!(v, "stop_not_confirmed");
        // The report's line reads the run "at least" (Hugh 51).
        let mut two_min = r.clone();
        two_min.run_s = 120.0;
        two_min.silent_s = Some(0.0);
        assert_eq!(
            two_min.line(),
            "Power reserve at least 2 min 00 s. Ended early while the watch still ran."
        );
        two_min.ending = Ending::ByHand;
        assert_eq!(
            two_min.line(),
            "Power reserve 2 min 00 s. Stopped by hand while the watch still ran."
        );
        // Every other ending is written as the live check gave it.
        for e in [Ending::ByHand, Ending::Limit] {
            assert_eq!(results_for(&dir, e).ending, e);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// #2502: a real stop keeps STOP_AFTER_S of silence in the saved sound,
    /// so it is written as a stop: 100 s of a 28,800 watch, then 700 s of
    /// silence.
    #[test]
    fn a_real_stop_the_saved_sound_shows_stays_stopped() {
        use power_reserve::Ending;
        let dir = take_of_parts("stopped", &[(28_800, 100.0), (0, 700.0)]);
        let r = results_for(&dir, Ending::Stopped);
        assert_eq!(r.ending, Ending::Stopped);
        assert!(r.last_beat_s < 100.0, "last beat {}", r.last_beat_s);
        let _ = fs::remove_dir_all(&dir);
    }
}
