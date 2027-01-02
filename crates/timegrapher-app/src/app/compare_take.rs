//! Compare With from an ordinary take (#1851): a take that holds the six
//! positions, though not saved as a Positions Test, read as the test it
//! is set against. Each position is read as that take's own table reads
//! it, on the thread of its own a take's reading needs.

use super::*;
use std::sync::mpsc::{Receiver, TryRecvError};
use timegrapher_core::session::Manifest;
use timegrapher_core::stand::note::{self, StandNote};
use timegrapher_core::take;

/// What a take is read on: its session file as it was, the lift on show
/// with whether it is known, its hours since full wind, the watch on
/// show, by name and folder: only a take of that watch is read at that
/// lift; and the user's calibres, whose lift another's can be (#4505), and
/// clock corrections (#4872). Any
/// of them otherwise, it is read again (#4028, #2915).
pub(super) type Basis = (
    poise_pane::Stamp,
    (f64, bool),
    Option<f64>,
    (String, Option<PathBuf>),
    [poise_pane::Stamp; 2],
);

/// The take Compare With is set against.
#[derive(Clone)]
pub(super) struct Of {
    dir: PathBuf,
    /// What it is read on.
    basis: Basis,
    /// Set against the full-wind test's results kept with it, not the take
    /// read as a test: where from.
    results: Option<Results>,
}

/// Where a full-wind test's results came from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Results {
    /// Picked from the watch's own in Compare With.
    Listed,
    /// Loaded from a file.
    File,
    /// A plan's 24 Hours After step, which runs against them.
    Plan,
}

/// A take being read to compare with, and its folder's name.
pub(super) struct Reading {
    pub(super) name: String,
    /// The take, and what it is read on: none for a test's own read.
    of: Option<Of>,
    rx: Receiver<Result<guided::FullWind, String>>,
}

#[cfg(test)]
impl Reading {
    /// A read of the take `name` still under way, and what lands it, for
    /// a test to say when.
    pub(super) fn pending(
        name: &str,
    ) -> (
        std::sync::mpsc::Sender<Result<guided::FullWind, String>>,
        Self,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        (
            tx,
            Self {
                name: name.into(),
                of: None,
                rx,
            },
        )
    }
}

/// The take folder `path` names: the folder it is the session file or
/// another file of, when that holds a session file. None for a file
/// outside a take, such as a saved Positions Test's results on their own.
pub(super) fn take_dir_of(path: &Path) -> Option<PathBuf> {
    folder_of(path).filter(|dir| dir.join(take::MANIFEST).is_file())
}

/// The folder `path` names: itself when it is one, else the folder it
/// is in. The folder whose `session.json` speaks for a take opened from
/// `path`, as its breaks are read ([`timegrapher_core::breaks::of_files`]),
/// with or without a session file (#2558).
pub(super) fn folder_of(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        Some(path.to_path_buf())
    } else {
        path.parent().map(Path::to_path_buf)
    }
}

/// Put the stand's `notes` on the rows of the positions `m`'s entries give
/// their sound (#3053), so a comparison with a flagged reading says so.
fn note_rows(rows: &mut [guided::KeptRow], m: &Manifest, notes: &[StandNote]) {
    for row in rows {
        let at = Position::from_name(&row.position);
        let on = |n: &&StandNote| {
            (m.recordings.iter())
                .filter(|e| e.position.as_deref().and_then(Position::from_name) == at)
                .any(|e| n.overlaps(e.start_s, e.end_s))
        };
        row.stand_notes = notes.iter().filter(on).cloned().collect();
    }
}

/// The take in `dir` read as the results of a Positions Test begun when
/// the take began: each of the six positions its session file lists, in
/// the test's order, read with `settings` by the one reading of a take's
/// positions its own This Take table shows when it is opened
/// ([`table_of_take`]): the same settled stretches, a position
/// listed twice read as one, the same figures to the bit (Norm on #1853).
pub(super) fn full_wind_of_take(
    dir: &Path,
    m: &Manifest,
    settings: take::EntrySettings,
) -> Result<guided::FullWind, String> {
    let began_utc =
        library::started_utc_in(dir).ok_or("its session.json doesn't say when it began")?;
    let began_unix = timegrapher_core::full_wind::unix_of_utc(&began_utc)
        .ok_or_else(|| format!("its start time {began_utc} can't be read"))?;
    let (bph, lift) = (
        settings.stream.analysis.bph,
        settings.stream.analysis.amplitude.lift_deg,
    );
    let table = table_of_take(dir, m, settings)?;
    let mut positions = kept_rows(&table);
    let mut notes = note::in_entries(&m.recordings);
    notes.extend(note::in_folder(dir));
    note_rows(&mut positions, m, &notes);
    if positions.is_empty() {
        return Err("it holds none of the six positions".into());
    }
    Ok(guided::FullWind {
        format: guided::RESULTS_FORMAT.into(),
        began_utc,
        began_unix,
        watch: m.watch.clone().unwrap_or_default(),
        calibre: m.calibre.clone().unwrap_or_default(),
        bph,
        lift_angle_deg: Some(lift),
        settle_s: m.settle_s,
        measure_s: m.measure_s,
        positions,
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        // A plain take keeps no list: its positions as its table reads
        // them.
        stops: Vec::new(),
    })
}

/// The take in `base` read for its This Take table, as the window opens
/// and reads it, off the window's thread: core's `TakeContext::open`
/// with its masks kept, its engine readied by [`super::take_io::ready_engine`] on the
/// positions, settling and masks its session file gives, and the table
/// read by [`take_reads::read_table`] over each position's settled
/// stretches ([`take_reads::stretches_in`]). For Compare With reading
/// another take (#1851), so its rows are the bits that take's own table
/// shows when it is opened.
pub(super) fn table_of_take(
    base: &Path,
    m: &Manifest,
    settings: timegrapher_core::take::EntrySettings,
) -> Result<guided::FreeTable, String> {
    use timegrapher_core::take;
    // Marks that can't be read are said when the take is opened.
    if timegrapher_core::test_marks::none_measured_in(base, m) == Ok(true) {
        return Ok(guided::FreeTable::default());
    }
    // In no position known, its sound would all be read as the first (#4495).
    if !m.recordings.is_empty() && m.recordings.iter().all(|e| m.sound_gone(e)) {
        return Err(take::NoReading::SoundGone.to_string());
    }
    let analysis = settings.stream.analysis.clone();
    let (o, log) = timegrapher_core::take_context::TakeContext::open(
        base,
        m,
        settings,
        timegrapher_core::take_context::Masks::Kept,
        take::usb,
        |first| take::correction_for(m, first, None, None),
        |_, _| {},
    )?;
    let (changes, settles) = o.positions(m);
    let recordings =
        timegrapher_core::take_context::recordings(base, &m.recordings, &o.files, &o.entries);
    let stretches: Vec<(f64, Position)> = changes
        .iter()
        .filter_map(|&(a, p)| Some((a, Position::of_core(p)?)))
        .collect();
    let inputs = super::take_io::OpenInputs {
        bph: analysis.bph,
        lift_deg: analysis.amplitude.lift_deg,
        lift_known: analysis.lift_known,
        escapement: analysis.amplitude.escapement,
        usb_whine: analysis.usb_whine,
        average_s: AVERAGES[0],
        masked: o.masked.clone(),
        changes: stretches.iter().map(|s| s.0).collect(),
        settles: settles.clone(),
    };
    let live = super::take_io::ready_engine(
        log,
        &inputs,
        &o.breaks,
        TimegrapherApp::rate_clock(&o.clock),
    );
    // The positions as the window loads them, and the watch in the first
    // until they say (`apply_manifest_placed`).
    let ends = super::take_io::ends_of(o.listed_positions(m), m);
    let mut session = crate::session::Session::default();
    let now = super::take_io::load_positions(
        &mut session,
        &stretches,
        &settles,
        (super::take_io::recorded_of(m), ends),
        live.duration_s(),
        stretches.first().map_or(Position::DialUp, |s| s.1),
    );
    let end = live
        .beats()
        .last()
        .map_or(live.duration_s(), |b| b.time)
        .max(live.duration_s());
    // A run turned through positions on a stand reads each visit's, as its
    // own table does ([`TimegrapherApp::reserve_stretches`]).
    // Results that can't be read stop the comparison, saying why: the
    // session alone would give every position's time to the first.
    let run = timegrapher_core::power_reserve::read_in(base)?.and_then(|r| r.cycle);
    let spans = match run {
        Some(c) => timegrapher_core::power_reserve::cycle::measured_in(&c.visits, end),
        None => take_reads::stretches_in(&session, now),
    };
    let spans = take_reads::clipped(spans, end);
    // The masks as the window keeps them (`put_masked`) and the table
    // reads them.
    let masked = timegrapher_core::session::masked_spans(
        &o.masked.iter().map(|&(a, b)| [a, b]).collect::<Vec<_>>(),
    );
    let log = take_reads::log_over(
        &live,
        &masked,
        &[],
        spans.iter().map(|s| (s.1, s.2)).collect(),
    )
    .ok_or("its beat rate isn't known")?;
    let clock = reading_clock(o.clock.as_ref(), true, None, log.duration_s);
    let breaks = steady::reading_breaks(o.breaks, &log);
    Ok(take_reads::read_table(
        (&log, clock.as_ref(), &breaks, &masked),
        &recordings,
        &spans,
        live.config().analysis.bph,
    ))
}

/// The six positions of a take's table that were read, in the test's
/// order, as a saved test keeps them.
pub(super) fn kept_rows(table: &guided::FreeTable) -> Vec<guided::KeptRow> {
    guided::Kind::Positions
        .order()
        .iter()
        .filter_map(|p| {
            let want = timegrapher_core::session::Position::parse(p.code())?;
            let r = table.six.0.iter().find(|r| r.position == want)?;
            let m = &r.measurement;
            Some(guided::KeptRow {
                position: p.code().to_string(),
                rate_s_per_day: m.rate_s_per_day,
                amplitude_deg: m.amplitude_deg,
                beat_error_ms: m.beat_error(),
                beat_error_source: m.beat_error_source,
                ses: timegrapher_core::session::FigureSes::of(m),
                stand_notes: Vec::new(),
                masked: Vec::new(),
                correction: m.clock_known,
            })
        })
        .collect()
}

/// The name of the take folder `dir`.
fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into())
}

/// The words while the take `name` is read to compare with.
fn reading_words(name: &str) -> String {
    format!("Reading {name}…")
}

impl TimegrapherApp {
    /// Set the next test against `earlier` (`file`: loaded from a file or
    /// a take), or against none. A take still being read to compare with
    /// is let go, so it can't land over this newer choice (#2411).
    pub(super) fn set_compare_with(&mut self, earlier: Option<guided::FullWind>, file: bool) {
        let reading = self.bench.test.compare_take.take();
        let said = |r: Reading| {
            self.message
                .as_ref()
                .is_some_and(|m| m.0 == reading_words(&r.name))
        };
        if reading.is_some_and(said) {
            self.message = None;
        }
        self.bench.test.guided_earlier = earlier;
        self.bench.test.guided_earlier_file = file;
        self.bench.test.compare_read = None;
    }

    /// Compare With's work on every frame, whichever panes show: a take
    /// read to compare with lands, so Start Test never waits on a read
    /// already done (#2411), and a test set up against another watch
    /// than the one picked now is searched for again.
    pub(super) fn compare_with_each_frame(&mut self, ctx: &egui::Context) {
        self.poll_compare_take();
        self.compare_take_again();
        if self.bench.test.compare_take.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        self.find_full_wind();
        if let Some(wait) = self.full_wind_recheck(guided::unix_now()) {
            ctx.request_repaint_after(wait);
        }
    }

    /// What the take in `dir` is read on now.
    pub(super) fn read_basis(&self, dir: &Path) -> Basis {
        let wind_h = self.open_watch().and_then(|e| {
            let t = e.takes.iter().find(|t| e.take_dir(t) == dir);
            t.and_then(|t| t.wind_h)
        });
        let file = dir.join(take::MANIFEST);
        let lift = (self.bench.take.lift_deg, self.lift_known());
        let watch = self.bench.take.watch.clone();
        let watch = (watch, self.open_watch().map(|e| e.dir.clone()));
        let settings = [
            timegrapher_core::calibre_store::default_path(),
            clockstore::path(),
        ]
        .map(|p| p.and_then(|p| poise_pane::stamp(&p)));
        (poise_pane::stamp(&file), lift, wind_h, watch, settings)
    }

    /// Read the take set against again once it would be read on anything
    /// else: another lift or watch on show, a mask saved in it (#2915), or a
    /// calibre or a stored clock correction changed. One that can't be read then stays followed, so it is
    /// read once it is mended (#4505). Not one moved or deleted since, nor
    /// while a test runs against it.
    fn compare_take_again(&mut self) {
        let changed = self.bench.test.compare_read.as_ref().and_then(|of| {
            let basis = self.read_basis(&of.dir);
            let read = basis.0.is_some() && basis != of.basis;
            read.then(|| Of {
                basis,
                ..of.clone()
            })
        });
        if let Some(of) = changed.filter(|_| !self.guided_running()) {
            self.bench.test.compare_read = Some(of.clone());
            match of.results {
                Some(from) => self.compare_with_results(of.dir, from),
                None => self.read_compare_take(of.dir),
            }
        }
    }

    /// Set against the full-wind test whose results are kept with the take
    /// in `dir`, as that take is read now: read again in the background
    /// where it is read otherwise than they were ([`results_again`],
    /// #4224).
    pub(super) fn compare_with_results(&mut self, dir: PathBuf, from: Results) {
        let of = Of {
            basis: self.read_basis(&dir),
            dir,
            results: Some(from),
        };
        if from != Results::Plan {
            self.set_compare_with(None, false);
        }
        let name = folder_name(&of.dir);
        if !results_again::outdated(&of.dir) {
            return self.compare_take_read(results_again::kept(&of.dir), &name, Some(of));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let dir = of.dir.clone();
        std::thread::spawn(move || {
            let _ = tx.send(results_again::read_own(&dir, None));
        });
        self.read_to_compare(Reading {
            name,
            of: Some(of),
            rx,
        });
    }

    /// Wait for `reading`: with no watch, there is no Compare With to say
    /// so.
    fn read_to_compare(&mut self, reading: Reading) {
        if self.open_watch().is_none() {
            self.info_msg(reading_words(&reading.name));
        }
        self.bench.test.compare_take = Some(reading);
    }

    /// Read the take in `dir` to compare with, in the background, with
    /// its own beat rate, never the Bench's, and the lift on show where it
    /// is of the same watch (core `library::beside_settings`, #2879).
    pub(super) fn read_compare_take(&mut self, dir: PathBuf) {
        let of = Some(Of {
            basis: self.read_basis(&dir),
            dir: dir.clone(),
            results: None,
        });
        let m = match library::manifest_of(&dir) {
            Ok(m) => m,
            Err(e) => return self.error(format!("Couldn't load {e}")),
        };
        let name = folder_name(&dir);
        // What fails here is the user's calibres file, which `e` names, not
        // the session file (Vernon 185).
        let watch_dir = self.open_watch().map(|e| e.dir.as_path());
        let settings = match library::beside_settings(&dir, &m, &self.on_show(watch_dir)) {
            Ok(s) => s,
            Err(e) => {
                return self.error(format!(
                    "Couldn't read the take {name} to compare with: {e}"
                ))
            }
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(full_wind_of_take(&dir, &m, settings));
        });
        // Nothing is set against while it is read: Start waits for it,
        // never taking the choice it replaces (#2411).
        self.set_compare_with(None, false);
        self.read_to_compare(Reading { name, of, rx });
    }

    /// The take being read to compare with, once read: set against, or
    /// said why not.
    pub(super) fn poll_compare_take(&mut self) {
        let Some(r) = &self.bench.test.compare_take else {
            return;
        };
        let read = match r.rx.try_recv() {
            Ok(read) => read,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("its reading stopped".into()),
        };
        let (name, of) = (r.name.clone(), r.of.clone());
        self.bench.test.compare_take = None;
        self.compare_take_read(read, &name, of);
    }

    /// The take `name` as `read` to compare with: set against, or said why
    /// not. A plan's step already runs against its old results, and goes on
    /// against these.
    fn compare_take_read(
        &mut self,
        read: Result<guided::FullWind, String>,
        name: &str,
        of: Option<Of>,
    ) {
        let full = match read {
            Ok(full) => full,
            Err(e) => {
                return self.error(format!(
                    "Couldn't read the take {name} to compare with: {e}"
                ))
            }
        };
        match of.as_ref().and_then(|of| of.results) {
            Some(Results::Plan) => {
                let half = self
                    .bench
                    .test
                    .guided
                    .as_mut()
                    .and_then(|t| t.full.as_mut());
                if let Some((against, _)) = half.filter(|(f, _)| f.same_test(&full)) {
                    *against = full;
                }
                return;
            }
            Some(Results::Listed) => self.set_compare_with(Some(full), false),
            Some(Results::File) | None => self.full_wind_loaded(full, name),
        }
        self.bench.test.compare_read = of;
    }

    /// The full-wind test loaded from `name`, set against. With no watch
    /// there is no Compare With to name it, and its table can be below the
    /// pane's This Take, out of sight: the status bar says where it is
    /// (#2911).
    pub(super) fn full_wind_loaded(&mut self, full: guided::FullWind, name: &str) {
        self.set_compare_with(Some(full), true);
        if self.open_watch().is_none() {
            self.info_msg(format!(
                "Loaded {name} as the Full Wind table, the last in the Positions Test pane."
            ));
        }
    }

    /// What Compare With shows: the take being read, else the test it
    /// is set against, from the watch's own or a file, else none.
    pub(super) fn compare_with_text(&mut self, ui: &egui::Ui) -> String {
        self.poll_compare_take();
        if let Some(r) = &self.bench.test.compare_take {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
            return reading_words(&r.name);
        }
        match &self.bench.test.guided_earlier {
            Some(e) if self.bench.test.guided_earlier_file => {
                format!(
                    "{} (from a file)",
                    guided::choice_text(e, self.position_names)
                )
            }
            Some(e) => guided::choice_text(e, self.position_names),
            None if self.bench.test.guided_choices.is_empty() => {
                "None from 12 to 36 hours ago".to_string()
            }
            None => "Pick a full-wind test".to_string(),
        }
    }
}

#[cfg(test)]
mod stand_tests {
    use super::*;

    /// Compared with a take whose DD entry a stand flagged, the
    /// comparison's DD row has the note and the others none (#3053,
    /// Vernon 310).
    #[test]
    fn a_compared_takes_flagged_position_keeps_its_note() {
        let m: Manifest = toml::from_str(
            "[[recording]]\nfile = \".\"\nposition = \"DU\"\nend_s = 20.0\n\n\
             [[recording]]\nfile = \".\"\nposition = \"DD\"\nstart_s = 20.0\n\
             stand_note = \"DD moved\"\n",
        )
        .unwrap();
        let row = |p: &str| guided::KeptRow {
            position: p.into(),
            rate_s_per_day: None,
            amplitude_deg: None,
            beat_error_ms: None,
            beat_error_source: None,
            ses: timegrapher_core::session::FigureSes::NONE,
            stand_notes: Vec::new(),
            masked: Vec::new(),
            correction: None,
        };
        let mut rows = [row("DU"), row("DD"), row("CU")];
        note_rows(&mut rows, &m, &note::in_entries(&m.recordings));
        let notes = rows.map(|r| guided::Kind::Positions.stand_words(&r.stand_notes));
        assert_eq!(notes, [vec![], vec!["DD moved".to_string()], vec![]]);
    }

    /// So has one whose `session.json` has the note (#3801), on the
    /// position its sound is in.
    #[test]
    fn a_compared_take_gives_the_note_its_session_json_keeps() {
        let dir = std::env::temp_dir().join(format!("tg-compared-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = timegrapher_core::synth::SynthConfig {
            duration_s: 40.0,
            ..Default::default()
        };
        let audio = timegrapher_core::synth::generate(&cfg, |_| 280.0, |_| 0.0);
        timegrapher_core::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
        let about = serde_json::json!({ "started_utc": "2026-12-24T08:00:00Z",
            "stand_notes": [{ "position": "DD", "start_s": 20.0, "end_s": 40.0,
                "fault": "left_limits" }] });
        std::fs::write(dir.join(take::RECORD), about.to_string()).unwrap();
        let m: Manifest = toml::from_str(
            "bph = 28800\n\n\
             [[recording]]\nfile = \".\"\nposition = \"DU\"\nend_s = 20.0\nsettle_s = 0.0\n\n\
             [[recording]]\nfile = \".\"\nposition = \"DD\"\nstart_s = 20.0\nsettle_s = 0.0\n",
        )
        .unwrap();
        let settings = take::EntrySettings {
            stream: take::stream_settings(&m, None, take::Given::default()),
            card_clock: false,
            settle_s: None,
        };
        let full = full_wind_of_take(&dir, &m, settings).unwrap();
        let notes: Vec<_> = (full.positions.iter())
            .map(|r| (r.position.as_str(), r.stand_notes.len()))
            .collect();
        assert_eq!(notes, [("DU", 0), ("DD", 1)]);
        // Read just now, so never said to be another version's (#4859).
        assert_eq!(full.engine, guided::engine());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod cycled_tests {
    use super::*;
    use timegrapher_core::session::FigureSes;
    use timegrapher_core::synth::{generate, SynthConfig};

    /// The This Take table of a take the stand turned through positions
    /// and the readings `session` gives of it are the same figures to the
    /// bit, each with its ± (Norm 263 on #3440).
    #[test]
    fn a_cycled_takes_table_is_what_session_reads() {
        let dir = std::env::temp_dir().join(format!("tg-cycled-table-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Dial Up, Dial Down, Dial Up, Dial Down: 5 s, then 20 s measured.
        let visit = |i: usize| {
            let from = 27.0 * i as f64;
            serde_json::json!({ "position": (["DU", "DD"][i % 2]), "from_s": from,
                "measure_from_s": from + 5.0, "to_s": from + 25.0 })
        };
        let up = |t: f64| ((t / 27.0) as usize).is_multiple_of(2);
        let cfg = SynthConfig {
            duration_s: 106.0,
            ..Default::default()
        };
        let audio = generate(
            &cfg,
            |t| if up(t) { 280.0 } else { 250.0 },
            |t| if up(t) { 6.0 } else { -4.0 },
        );
        timegrapher_core::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
        let run = serde_json::json!({
            "schema": "power-reserve/1", "started_utc": "2026-12-20T10:00:00Z",
            "position": "DU DD", "sound_kept": true, "ending": "by_hand",
            "first_beat_s": 0.05, "last_beat_s": 105.9, "run_s": 105.85,
            "cycle": { "positions": ["DU", "DD"], "settle_s": 5.0, "each_s": 20.0,
                "visits": (0..4).map(visit).collect::<Vec<_>>(),
                "pause_positions": [], "stopped_in": null },
        });
        std::fs::write(dir.join("power-reserve.json"), run.to_string()).unwrap();
        for bph in ["", "bph = 28800\n"] {
            let m: Manifest = toml::from_str(&format!(
                "{bph}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\nsettle_s = 0.0\n\
                 masked = [[60.0, 65.0]]\n"
            ))
            .unwrap();
            let settings = || take::EntrySettings {
                stream: take::stream_settings(&m, None, take::Given::default()),
                card_clock: false,
                settle_s: None,
            };
            let table = table_of_take(&dir, &m, settings()).unwrap();
            let run = take::cycled_run(&dir, &m).unwrap().unwrap();
            let read = take::measure_cycled(
                &dir,
                &m,
                &m.recordings[0],
                &run,
                &settings(),
                take::usb,
                |_| Ok(None),
            )
            .unwrap();
            assert_eq!(read.positions.len(), 2);
            assert_eq!(table.six.0.len(), 2);
            for p in &read.positions {
                let row = table.six.0.iter().find(|r| r.position == p.position);
                let (row, own) = (&row.unwrap().measurement, &p.measurement);
                assert!(own.rate_s_per_day.is_some() && own.amplitude_deg.is_some());
                assert_eq!(row.rate_s_per_day, own.rate_s_per_day);
                assert_eq!(row.amplitude_deg, own.amplitude_deg);
                assert_eq!(row.beat_error(), own.beat_error());
                assert_eq!(FigureSes::of(row), FigureSes::of(own));
                assert_eq!(row.measured_s(), own.measured_s());
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
