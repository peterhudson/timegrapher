//! Reading a take's entries, one reading for each, as `session` gives
//! them.

use super::{cycled, position_of, Options, Said, Say, SessionCalibre};
use crate::complication::Stretch;
use crate::library::fixed_text;
use crate::longterm::LongConfig;
use crate::periodicity::Wheel;
use crate::session::{self, Manifest, Position, Reading, RecordingEntry};
use crate::stream::StreamConfig;
use crate::temperature::log::Log;
use crate::{analysis_take, audio, longrun, power_reserve, take};
use std::path::{Path, PathBuf};

pub struct Ctx<'a> {
    pub m: &'a Manifest,
    pub calibre: &'a SessionCalibre,
    pub base: &'a Path,
    pub o: &'a Options,
    /// Told what is read as it is read ([`Said`]).
    pub say: Say<'a>,
    /// No progress told (the file names stay out of logs).
    pub quiet: bool,
    /// Rates on the sound card's own clock, uncorrected: for setting
    /// beside references read from the same recordings on that clock
    /// ([`session::Reference::same_clock_as`]), as `regress` does.
    pub card_clock: bool,
    /// This take's entries as they are opened.
    pub opened: take::OpenedOnce<'a>,
    /// The temperature of each of its readings (#739).
    pub temperature: crate::temperature::Given,
}

impl<'a> Ctx<'a> {
    /// The context `session` reads the take in `base` in: its progress
    /// told unless `quiet`, rates on the take's own clock.
    pub fn of(
        m: &'a Manifest,
        calibre: &'a SessionCalibre,
        base: &'a Path,
        o: &'a Options,
        say: Say<'a>,
        quiet: bool,
    ) -> Ctx<'a> {
        Ctx {
            m,
            calibre,
            base,
            o,
            say,
            quiet,
            card_clock: false,
            opened: take::OpenedOnce::of(base, m),
            temperature: crate::temperature::Given::listed(base, m),
        }
    }
}

/// Up to `len_s` seconds of audio from `from_s`, across segment files, as
/// the beats are read from it ([`crate::stream::heard_span`],
/// #3015): the sound every other reading of the take hears.
fn excerpt(
    files: &[PathBuf],
    from_s: f64,
    len_s: f64,
    usb_whine: crate::whine::UsbWhine,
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
    let out = crate::stream::heard_span(&paths, (a, b), usb_whine)
        // Read as one recording: an error later on names the take's folder.
        .map_err(|e| named(first.parent().unwrap_or(first), &e))?;
    Ok((out, fs))
}

/// The analysis settings for a session's recordings, and its calibre.
pub(super) fn stream_config<'a>(
    c: &Ctx<'a>,
) -> Result<(StreamConfig, Option<&'a take::Calibre>), String> {
    let cal = c.calibre.calibre.as_ref();
    let mut cfg = take::stream_settings(c.m, cal, c.o.given());
    crate::set_rate::read_as_recorded(c.base, &mut cfg.analysis);
    Ok((cfg, cal))
}

/// Whether the lift angle came from `--lift`, the session file or
/// the calibre, rather than the default.
pub(super) fn lift_known(c: &Ctx, cal: Option<&take::Calibre>) -> bool {
    take::stream_settings(c.m, cal, c.o.given())
        .analysis
        .lift_known
}

/// One entry of the session file read.
pub fn read_one(e: &RecordingEntry, c: &Ctx) -> Result<Reading, String> {
    Ok(read_one_inner(e, c, false)?.0)
}

/// [`read_one`], with what it was read from and at, from the same pass.
pub fn read_one_with_evidence(e: &RecordingEntry, c: &Ctx) -> Result<(Reading, Evidence), String> {
    let (reading, evidence, _) = read_one_inner(e, c, true)?;
    let evidence = evidence.ok_or_else(|| "missing baseline provenance context".to_string())?;
    Ok((reading, evidence))
}

/// What a reading was made from: the sound files in decoder order, the
/// settings, and the spans, clock and breaks used.
#[derive(Debug)]
pub struct Evidence {
    pub files: Vec<PathBuf>,
    pub settings: StreamConfig,
    pub measurement: serde_json::Value,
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
    pub fn new(e: &RecordingEntry, why: &take::NoReading) -> Self {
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
    pub(crate) fn span(&self) -> String {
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

/// Whether the cycle search runs: off by `--no-cycles` or by the session
/// file's own `cycles = false` alike (#1880).
pub(super) fn cycles_on(o: &Options, m: &Manifest) -> bool {
    !o.no_cycles && m.cycles != Some(false)
}

/// The wheels cycles are named after: the calibre's at `bph`, and those the
/// session file lists.
pub(super) fn wheels(c: &Ctx, bph: u32) -> Vec<Wheel> {
    let own = c.m.wheels.iter().map(|(name, &period_s)| Wheel {
        name: name.clone(),
        period_s,
    });
    c.calibre.wheels(bph).into_iter().chain(own).collect()
}

/// The cycles found in an entry's reading, from its own windows; none for
/// noise, or where the search is off ([`cycles_on`]).
fn cycles_of(c: &Ctx, read: &take::EntryRead) -> Vec<session::Cycle> {
    if !read.measurement.watch_heard || !cycles_on(c.o, c.m) {
        Vec::new()
    } else {
        let cal = c.calibre.calibre.as_ref();
        if let Some(note) = take::rate_apart(cal, read.log.bph) {
            (c.say)(Said::Note(note));
        }
        let lc = LongConfig {
            wheels: wheels(c, read.log.bph),
            ..Default::default()
        };
        // The reading's own stretch, cut as the reading is.
        let part = read.measured_part();
        let mut long = longrun::analyse_with_breaks(&part.log, part.clock, &part.breaks, &lc);
        // The cycles the Steadiness pane names (#659).
        crate::steadiness::family_long(&part.log, part.clock, &mut long, &lc);
        session::cycles(&long, &lc.wheels)
    }
}

/// Whether a reading `m` is given a beat's shape: not for noise, nor where
/// `--no-shape` or the session file turns it off.
pub(super) fn shape_wanted(c: &Ctx, m: &session::Measurement) -> bool {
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
pub(super) fn shape_read(
    c: &Ctx,
    files: &[PathBuf],
    log: &crate::stream::BeatLog,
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

/// The entry `e` opened for this read of its take ([`take::OpenedOnce`]).
pub(super) fn open(
    e: &RecordingEntry,
    c: &Ctx,
    settings: &take::EntrySettings,
) -> Result<take::OpenedEntry, String> {
    let correction = |first: &Path| take::correction_for(c.m, first, None, None);
    (c.opened).open(e, settings, take::usb, correction, |_, _| {})
}

fn read_one_inner(
    e: &RecordingEntry,
    c: &Ctx,
    capture: bool,
) -> Result<(Reading, Option<Evidence>, EntryRun), take::EntryError> {
    let position = position_of(e)?;
    let (cfg, cal) = stream_config(c)?;
    if !c.quiet {
        (c.say)(Said::Reading {
            file: &e.file,
            position,
        });
    }
    // The take opened as every surface opens it.
    let settings = take::EntrySettings {
        stream: cfg.clone(),
        card_clock: c.card_clock,
        settle_s: c.o.settle,
    };
    let read = take::measure_opened(open(e, c, &settings)?, c.m, e, &settings)?;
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
    let context = capture.then(|| Evidence {
        files,
        settings: cfg.clone(),
        measurement: serde_json::json!({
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
    });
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
            temperature: c.temperature.of(e),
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
            lost: &[],
            temperature: &Log::of_entry(c.base, e),
        },
        &read.holes(),
        &positions_listed(c),
        read.kept.is_none(),
    )
}

/// Every entry of the session file read: an entry with nothing to read is
/// left out, with a note, and the report lists it.
/// With them, the take's run when it is a long one: a take of one entry
/// from that entry's read ([`long_run_of`]), one of several read whole
/// once ([`whole_take_run`]), as the app opens it (#1150).
pub(super) fn read_all(m: &Manifest, ctx: &Ctx<'_>) -> Result<ReadAll, String> {
    let (readings, left_out, mut long_run, heard_s) =
        read_entries(m, ctx, |l| (ctx.say)(Said::LeftOut(l)))?;
    // No run is that long in less sound, nor in several positions: the
    // take is read whole only when it could hold one.
    if m.recordings.len() > 1
        && heard_s >= power_reserve::LONG_TAKE_S
        && power_reserve::one_position(&positions_listed(ctx)).is_some()
    {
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
pub fn read_entries(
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
pub type Entries = (
    Vec<Reading>,
    Vec<LeftOut>,
    Option<power_reserve::Results>,
    f64,
);

/// The run of the take `c` names read whole, once, as its take context
/// (core [`TakeContext`]: every recording end to end, each entry's masks
/// at its recording's offset), when it is a long take in one position
/// ([`power_reserve::of_take`]): a take of several entries is one
/// run however its files are listed, as the app opens a take's folder
/// (#1150), cut where the take's readings are cut. None for a take whose
/// entries name more than one clock log, or whose sound lies in more than
/// one folder, which core can't read whole (#4751).
///
/// [`TakeContext`]: crate::take_context::TakeContext
fn whole_take_run(c: &Ctx) -> Result<Option<power_reserve::Results>, String> {
    use crate::take_context::{Masks, TakeContext};
    let sound: Vec<PathBuf> = (c.m.recordings.iter())
        .map(|e| c.base.join(&e.file))
        .collect();
    let folder = |p: &PathBuf| crate::take_path::folder(p).map(Path::to_path_buf);
    if sound.windows(2).any(|p| folder(&p[0]) != folder(&p[1])) {
        return Ok(None);
    }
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
        (c.say)(Said::ReadingWhole);
    }
    let (ctx, log) = TakeContext::open_by(c.base, c.m, settings, Masks::Cut, |e, s| open(e, c, s))?;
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
            lost: &[],
            temperature: &ctx.temperature,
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
pub(super) type ReadAll = (Vec<Reading>, Vec<LeftOut>, Option<power_reserve::Results>);
