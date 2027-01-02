//! `timegrapher session`: a watch measured in several positions, read
//! together into one report (Witschi's multi-position test). Core reads
//! the take and makes the document ([`timegrapher_core::session_doc`]);
//! here are its flags, the report folder and what is printed.

use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use timegrapher_core::library::fixed_text;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::session::{
    self, Finding, Manifest, Position, Reading, RecordingEntry, SessionReport,
};
use timegrapher_core::session_doc::{self, read_entries, rel, scan, wind_state, Said, Take};
use timegrapher_core::{csv, take, twostate};

pub(crate) use timegrapher_core::session_doc::{
    load_manifest, load_manifest_file, position_of, read_one, Ctx, LeftOut,
};
pub use timegrapher_core::session_doc::{Session, TextReport};
pub use timegrapher_core::take::MANIFEST;

pub struct Options {
    /// How the take is read.
    pub read: session_doc::Options,
    pub out: Option<PathBuf>,
    pub json: bool,
    pub init: bool,
}

/// The progress line for one recording, naming its position as every other
/// human line in the session does: "analysing du.flac: Dial Up (DU)" (#2096).
fn analysing_line(file: &str, position: Position, names: PositionNames) -> String {
    format!("analysing {file}: {}", position.label_in(names))
}

/// Prints what core says while it reads a take, on stderr: a recording's
/// line written over the one before it where `tty` is a terminal.
pub(crate) fn saying(tty: bool, names: PositionNames) -> impl Fn(Said) {
    move |said| match said {
        Said::Note(n) => eprintln!("note: {n}"),
        Said::AlsoNamed(n) => crate::long::say_also_named(&n),
        Said::Reading { file, position } => {
            let line = analysing_line(file, position, names);
            if tty {
                eprint!("\r{line:<70}");
            } else {
                eprintln!("{line}");
            }
        }
        Said::ReadingWhole => eprintln!("analysing the take whole for its run"),
        Said::LeftOut(l) => {
            if tty {
                eprintln!();
            }
            eprintln!("note: {}", l.text());
        }
        Said::Read => {
            if tty {
                eprintln!();
            }
        }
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
    let o = &o.read;
    let say = saying(false, o.position_names);
    let selection = o.calibre(&Manifest::default(), &say)?;
    let cal = selection.calibre.as_ref();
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
    let o = session_doc::Options {
        bph,
        lift,
        calibre,
        no_cycles: true,
        ..Default::default()
    };
    let say = saying(false, o.position_names);
    let selection = o.calibre(&m, &say)?;
    let ctx = Ctx::of(&m, &selection, &base, &o, &say, true);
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

/// Baseline writers request context from this same resolution/analysis pass.
pub(crate) fn read_one_with_context(
    e: &RecordingEntry,
    c: &Ctx,
) -> Result<(Reading, crate::regress_provenance::ReadContext), String> {
    let (reading, from) = session_doc::read_one_with_evidence(e, c)?;
    let context = crate::regress_provenance::ReadContext::capture(
        &from.files,
        c.base,
        &from.settings,
        from.measurement,
    )?;
    Ok((reading, context))
}

pub fn run(paths: &[PathBuf], o: &Options) -> Result<(), String> {
    // --settle is checked by its flag's parser (#2574).
    if o.init {
        return init(paths, o);
    }
    let say = saying(std::io::stderr().is_terminal(), o.read.position_names);
    let take = Take::open(paths, &o.read, &say)?;
    let s = take.read(&o.read, crate::output::software(), &say)?;
    write_out(&s, o, &take.base)
}

/// The summary, readings and report written to the report folder, and the
/// summary printed (or its JSON with `--json`).
fn write_out(s: &Session, o: &Options, base: &Path) -> Result<(), String> {
    let out = o.out.clone().unwrap_or_else(|| base.join(take::REPORT_DIR));
    let json = s.json()?;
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

/// `readings.csv`. A Complication Test's take has a last column more,
/// which stretch each reading is (#3945); where a temperature was given,
/// the last column is each reading's (#739).
fn csv(s: &Session) -> String {
    let test = s.report.complication.is_some();
    let mut t = String::from(
        "recording,position,wind_h,measured_s,beats,clean_fraction,calibrated,rate_s_per_day,rate_window_median_s_per_day,amplitude_deg,beat_error_unlock_ms,beat_error_drop_ms,jitter_us,rate_p05,rate_p95,clipped_fraction,ref_rate,ref_amplitude,ref_beat_error",
    );
    t.push_str(if test { ",complication" } else { "" });
    let warm = s.report.temperature.is_some();
    t.push_str(if warm { ",temperature_c\n" } else { "\n" });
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
        if warm {
            t.push(',');
            t.push_str(&r.temperature.map_or_else(String::new, |t| t.figures()));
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
    if let Some(t) = &s.report.temperature {
        println!("{t}");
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
            signed(i.rate_change, 1),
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
    for l in no_change_lines(s) {
        println!("{l}");
    }
}

/// Why a change between two states of wind isn't given, a line each.
pub(crate) fn no_change_lines(s: &Session) -> Vec<String> {
    let name = |p: timegrapher_core::session::Position| p.label_in(s.names);
    // Both are of one session: none of its reasons names them.
    let why = &s.report.no_change;
    timegrapher_core::session::why_words(why, ([""; 2], [""; 2]), &name).concat()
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
    use timegrapher_core::stream::StreamConfig;
    use timegrapher_core::{analysis_take, audio};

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
            read: session_doc::Options {
                bph,
                lift,
                calibre: calibre.map(String::from),
                ..Default::default()
            },
            out: None,
            json: false,
            init: false,
        }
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
        let mut o = options(None, None, None);
        o.read.settle = Some(5.0);
        let o = Options {
            out: Some(out.clone()),
            ..o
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
        let mut o = options(None, None, None);
        o.read.settle = Some(5.0);
        let o = Options {
            out: Some(out.clone()),
            ..o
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
            let mut o = options(None, None, None);
            o.read.settle = Some(10.0);
            let o = Options {
                out: Some(out.clone()),
                ..o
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
            let mut o = options(None, None, None);
            o.read.settle = Some(10.0);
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
