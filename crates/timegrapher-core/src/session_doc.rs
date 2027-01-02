//! The document `timegrapher session --json` prints (`timegrapher.session`),
//! read and put together once for every surface that writes one: a take's
//! recordings, a reading for each, the report over them and the text and
//! CSV reports. Nothing is printed here: what a reader is told on the way
//! goes to its caller ([`Said`]), and so does the software's own name.

mod cycled;
mod entries;
mod opening;
mod over_time;
mod steady;
mod trial;

pub use entries::{read_entries, read_one, read_one_with_evidence, Ctx, Evidence, LeftOut};
pub use opening::{
    load_manifest, load_manifest_file, position_of, rel, scan, Options, SessionCalibre,
};
pub use over_time::{over_time, OverTime, WindowValue};
pub use steady::{tested, Found, Tested, Untested};
pub use trial::PoiseTrial;

use crate::session::{self, Manifest, Position, Reading, SessionReport};
use crate::{analysis_take, doc_input, power_reserve, take, test_marks};
use entries::{cycles_on, lift_known, read_all, stream_config};
use std::fs;
use std::path::{Path, PathBuf};

/// The version of the `session` document: `session/2` dropped the
/// tolerances, limits, verdicts and the findings' severity and advice,
/// `session/3` made a state of wind not given its own (`wind_h` null)
/// instead of full wind's, `session/4` gave `bph` null where the rate was
/// only guessed from noise (#2566), `session/5` counts a reading's
/// `measurement.beats` 0 and its `clean_fraction` 0 where no watch is
/// heard (#2738), `session/6` gives a Complication Test's take no
/// averages (`report.states` empty, #3945), and `session/7` has
/// `rate_change` null where the two rates don't compare (#4878).
pub const VERSION: u32 = 7;

/// What a take's reader is told while it is read. The command line prints
/// it on stderr.
pub enum Said<'a> {
    /// A fact about the take or its settings.
    Note(String),
    /// Which calibre a short name several share was read as: the same for
    /// every take a run reads, so said once.
    AlsoNamed(String),
    /// A recording about to be read.
    Reading { file: &'a str, position: Position },
    /// The take about to be read whole, for its run.
    ReadingWhole,
    /// An entry with nothing to read.
    LeftOut(&'a LeftOut),
    /// Every recording read.
    Read,
}

/// Where [`Said`] goes.
pub type Say<'a> = &'a dyn Fn(Said<'_>);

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
    pub names: crate::position_names::PositionNames,
    pub readings: Vec<Reading>,
    /// Entries with nothing to read, and why: they are not in `readings`.
    pub left_out: Vec<LeftOut>,
    pub report: SessionReport,
    /// A Power Reserve Test's run, from the folder's `power-reserve.json`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_reserve: Option<crate::power_reserve::Results>,
    /// The Dynamic Poise fit of each state of wind with five or more
    /// upright readings ([`crate::poise::by_state`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub poise: Vec<crate::poise::StateFit>,
    /// The two-amplitude comparison of the fullest and least wound states
    /// of a Dynamic Poise session: whether one heavy spot explains both
    /// ([`crate::poise_compare::compare_states`], #2672).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poise_compare: Option<crate::poise_compare::Comparison>,
    /// The trial correction of a Dynamic Poise take kept in a Watches
    /// folder after a kept trial: how much more to correct the heavy spot
    /// ([`crate::poise_correction::correct`], #2672), or why it
    /// can't be given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poise_trial: Option<PoiseTrial>,
    /// The plain-text reports, each written to its `file` beside
    /// `report.html`.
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
    /// The document's text, as `timegrapher session --json` prints it.
    pub fn json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// The lift angle as the text and the HTML report show it, in core's
    /// words ([`crate::measure::lift_words`]): "lift angle 52°,
    /// the default" when it is the default rather than one set for the watch.
    pub fn lift_text(&self) -> String {
        crate::measure::lift_words(self.lift_deg, self.lift_known)
    }

    /// The beat rate as the text and the HTML report's header show it, in
    /// core's words for the first reading
    /// ([`crate::set_rate::header_text`]): on Auto it says so,
    /// never the standard rate alone (#2432).
    pub fn rate_text(&self) -> String {
        self.readings.first().map_or_else(
            || {
                self.bph
                    .map_or_else(|| "Auto".into(), |b| format!("{b} bph"))
            },
            crate::set_rate::header_text,
        )
    }

    /// The USB whine filter's words where the take was read through it, as
    /// its settings in `input` say (core `UsbWhine::said`, #3474).
    pub fn whine_said(&self) -> Option<&'static str> {
        use crate::whine::UsbWhine;
        let kept = &self.input["settings"]["usb_whine"];
        <UsbWhine as serde::Deserialize>::deserialize(kept)
            .ok()?
            .said()
    }
}

/// The take `paths` name opened as `session` opens it: its session file,
/// its folder and its calibre, every entry's position checked.
pub fn open_take(
    paths: &[PathBuf],
    o: &Options,
    say: Say,
) -> Result<(Manifest, PathBuf, SessionCalibre), String> {
    let (m, base) = load_manifest(paths)?;
    let selection = o.calibre(&m, say)?;
    for e in &m.recordings {
        position_of(e)?;
    }
    Ok((m, base, selection))
}

/// A take opened to be read ([`Take::read`]).
pub struct Take {
    manifest: Manifest,
    /// The folder its session file's recordings are named from.
    pub base: PathBuf,
    calibre: SessionCalibre,
    folder: Option<PathBuf>,
}

impl Take {
    /// The take `paths` name: a take's folder, its session file, or the
    /// recordings themselves.
    pub fn open(paths: &[PathBuf], o: &Options, say: Say) -> Result<Take, String> {
        let (manifest, base, calibre) = open_take(paths, o, say)?;
        Ok(Take {
            manifest,
            base,
            calibre,
            folder: take_folder(paths),
        })
    }

    /// The take read at `o`, the options it was opened with, as the
    /// document `timegrapher session --json` prints. `software` is the
    /// program writing it.
    pub fn read(
        &self,
        o: &Options,
        software: serde_json::Value,
        say: Say,
    ) -> Result<Session<'_>, String> {
        self.read_in(&self.ctx(o, say), software)
    }

    /// What [`Self::read_in`] reads the take in: its sound is held there for
    /// another reading of it ([`over_time`]).
    pub(crate) fn ctx<'a>(&'a self, o: &'a Options, say: Say<'a>) -> Ctx<'a> {
        Ctx::of(&self.manifest, &self.calibre, &self.base, o, say, false)
    }

    /// [`Self::read`] in `ctx`, which [`Self::ctx`] made.
    pub(crate) fn read_in(
        &self,
        ctx: &Ctx,
        software: serde_json::Value,
    ) -> Result<Session<'_>, String> {
        let Take {
            manifest: m,
            base,
            calibre: selection,
            folder,
        } = self;
        let (o, say) = (ctx.o, ctx.say);
        // The files its entries read, in the order they are joined in: never
        // others that lie in the same folder (#3881), and one gone back to
        // only once.
        let named: Vec<PathBuf> = m.recordings.iter().map(|e| base.join(&e.file)).collect();
        if let Ok(mut files) = take::sound_files(&named) {
            let mut seen = std::collections::HashSet::new();
            files.retain(|f| seen.insert(f.clone()));
            if let Some(n) = crate::recording_order::order_warning(&files) {
                say(Said::Note(n));
            }
        }
        let cal = selection.calibre.as_ref();
        let read_with = stream_config(ctx)?.0;
        let calibre_notes = o.calibre_notes(m, selection, &read_with.analysis);
        for n in &calibre_notes {
            say(Said::Note(n.clone()));
        }
        let (readings, left_out, long_run) = read_all(m, ctx)?;
        if readings.is_empty() {
            // The first reason with it: the MCP server passes on this line alone.
            let why = left_out.first().map(|l| l.why.as_str());
            return Err(take::nothing_to_read(&base.join(take::MANIFEST), why));
        }
        say(Said::Read);
        let mut report = report_of(&readings, m, folder.as_deref(), say)?;
        let given: Vec<_> = readings.iter().map(|r| r.temperature).collect();
        report.temperature = crate::temperature::over(&given).map(|t| t.line());
        let bph = readings.first().and_then(Reading::rate);
        let files: Vec<PathBuf> = m.recordings.iter().map(|e| base.join(&e.file)).collect();
        let settings = serde_json::json!({
            "bph": read_with.analysis.bph,
            "lift_deg": o.lift(m, cal),
            "calibre": cal.map(|c| c.name.as_str()),
            "calibre_notes": calibre_notes,
            "settle_s": o.settle,
            "shape": !o.no_shape,
            "cycles": cycles_on(o, m),
            "analysis_only": kept_note(base, m),
        });
        let settings = doc_input::with_usb_whine(settings, read_with.analysis.usb_whine);
        let s = Session {
            schema: format!("timegrapher.session/{VERSION}"),
            software,
            input: doc_input::input(&files, settings),
            watch: m.watch.as_deref().filter(|w| !w.is_empty()),
            calibre: m
                .calibre
                .as_deref()
                .filter(|w| !w.is_empty())
                .or(cal.map(|c| c.name.as_str())),
            owner: m.owner.as_deref(),
            notes: m.notes.as_deref(),
            bph,
            lift_deg: o.lift(m, cal),
            lift_known: lift_known(ctx, cal),
            names: o.position_names,
            poise: crate::poise::by_state(&readings),
            poise_compare: crate::poise_compare::compare_states(&readings, None),
            poise_trial: None,
            readings,
            left_out,
            report,
            // A test's kept run, else a long take's read as one.
            power_reserve: match folder {
                Some(folder) => power_reserve_of(folder)?,
                None => None,
            }
            .or(long_run),
            text_reports: Vec::new(),
            csv_reports: Vec::new(),
        };
        let poise_trial =
            (folder.as_deref()).and_then(|folder| trial::of_take(folder, &s.readings, o, say));
        // A Complication Test's take is of neither test they are of (#3945).
        let (text_reports, csv_reports) = match s.report.complication {
            Some(_) => (Vec::new(), Vec::new()),
            None => text_reports(&s, base),
        };
        Ok(Session {
            text_reports,
            csv_reports,
            poise_trial,
            ..s
        })
    }
}

/// The report over `readings`, as the test that made the take `m` asks:
/// a Complication Test's gives what it found and averages nothing (#3945).
fn report_of(
    readings: &[Reading],
    m: &Manifest,
    folder: Option<&Path>,
    say: Say,
) -> Result<SessionReport, String> {
    if let Some(test) = crate::complication::saved(m) {
        return Ok(session::evaluate_complication(readings, test));
    }
    // Which positions a test was of is the take's own, never of the folder
    // the command was run from.
    let tested = folder.map(|f| take::test_positions(f, m)).transpose()?;
    let mut report = match tested.flatten() {
        Some(list) => session::evaluate_test(readings, &list),
        None => session::evaluate(readings),
    };
    report.test_note = folder.and_then(|f| test_note(f, m, say)).map(String::from);
    Ok(report)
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
fn test_note(folder: &Path, m: &Manifest, say: Say) -> Option<&'static str> {
    match test_marks::none_measured_in(folder, m) {
        Ok(none) => none.then_some(test_marks::TEST_NOTE),
        Err(e) => {
            say(Said::Note(format!("the test's marks weren't read: {e}")));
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
    use crate::csv_report;
    use crate::session::Position;
    use crate::text_report::{self, Earlier};
    // Core picks the state the report is of, and the one it is set
    // against: wind not given is never pooled with a given state (#1665).
    let (shown, against) = crate::session::report_states(&s.readings);
    let readings: Vec<Reading> = shown.into_iter().cloned().collect();
    let full = against.as_ref().map(|(full, hours)| {
        let full: Vec<Reading> = full.iter().map(|r| (*r).clone()).collect();
        let on = crate::session::ReadOn::of(&full, Some(s.lift_deg));
        (text_report::figures(&full), on, *hours)
    });
    // Both states are of one session, read at its one lift.
    let now = crate::session::ReadOn::of(&readings, Some(s.lift_deg));
    let earlier = full.as_ref().map(|(figures, on, hours)| Earlier {
        figures,
        hours: crate::reading_text::WindHours::given(0.0, *hours),
        on: [on, &now],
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
    let (rows, list) = positions_over(s, &readings);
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

/// The rows of a Positions Test's table of `readings`, and the positions its
/// averages are over. A test not of the six is reported over the positions
/// it was of (#3727); any other take over the six, as the JSON is, each
/// typed angle a row under them (#3062, #4055).
pub(crate) fn positions_over<'a>(
    s: &'a Session,
    readings: &[Reading],
) -> (Vec<Position>, &'a [Position]) {
    let tested = s.report.test_positions.as_deref();
    let list = tested.unwrap_or(&Position::ALL);
    let mut rows = list.to_vec();
    for r in readings.iter().filter(|r| r.position.is_typed()) {
        if tested.is_none() && !rows.contains(&r.position) {
            rows.push(r.position);
        }
    }
    (rows, list)
}

/// The text and CSV reports' line for each position left out, of those the
/// report is `of`, with no reading in its state of wind (core [`text_report::left_out_line`],
/// #4514), which it names where the take has more than one.
///
/// [`text_report::left_out_line`]: crate::text_report::left_out_line
pub(crate) fn unread_lines(
    s: &Session,
    of: impl Fn(crate::session::Position) -> bool,
) -> Vec<String> {
    use crate::session::in_wind_state;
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
        crate::text_report::left_out_line(&label, &l.why)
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

/// A state of wind in a sentence ("at full wind", "24 h after winding",
/// "wind not given"), or the cycled `run` its readings are over.
pub fn wind_state(w: Option<f64>, run: Option<&str>) -> String {
    let words = crate::reading_text::state_words(w, run);
    if w.is_some_and(|w| w <= 0.0) {
        format!("at {words}")
    } else {
        words
    }
}

#[cfg(test)]
mod tests;
