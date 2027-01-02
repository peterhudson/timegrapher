//! A report on a watch, for its owner, as a PDF (#1866): one Positions Test on
//! one page, two side by side ([`two_tests`]), or any other takes as a list
//! ([`list`]), then each on a page of its own where the report asks for it
//! ([`take_page`]). Core reads the take as `timegrapher session` does
//! ([`crate::session_doc`]), takes every figure from what the Positions Test
//! table and the text report show, and draws the page; the caller only says
//! where to save it.
//!
//! A report is a list of parts ([`Part`]), each drawn on its own with its
//! heading. A part the take has nothing for isn't in the list, nor one the
//! user's report ([`Template`]) leaves out. A caveat is never left out.

mod sheet;
pub mod store;

pub use sheet::{Mark, Paper, Picture, Pixels, Style};

use crate::figure_text::{base_digits, figure, figure_with_pm, pm_text, true_minus};
use crate::library::Watch;
use crate::position_names::PositionNames;
use crate::session::{mean_of_words, Position, PositionValue, Reading};
use crate::session_doc::{positions_over, unread_lines, Ctx, Options, Session};
use crate::stop::table::{averages, ListFigures, OverStops, PositionsFigures};
use crate::system_fonts::{self, SystemFont};
use crate::take::{ClockApplied, ClockFrom};
use crate::{position_line, text_report};
use sheet::Sheet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use store::{Shop, TakePages, Template};

/// What a report is made with, besides its takes.
pub struct About<'a> {
    /// The watch as the library has it now; the take's own name for it
    /// where it is in none.
    pub watch: Option<&'a Watch>,
    /// The watch's photos.
    pub photos: &'a [PathBuf],
    /// The takes', each in its take's folder.
    pub take_photos: &'a [PathBuf],
    /// Which of the user's reports it is.
    pub report: &'a Template,
    pub shop: &'a Shop,
    /// Where the shop's logo is.
    pub logo: Option<PathBuf>,
    /// The paper where the shop has chosen none.
    pub paper: Paper,
    pub names: PositionNames,
    /// Reads a picture file.
    pub read: &'a dyn Fn(&Path, PictureKind) -> Result<Picture, String>,
}

/// What a picture is for: how it is kept in the PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    /// As [`Pixels::Rgb`], so its edges stay sharp.
    Logo,
    /// As [`Pixels::Jpeg`], so a page of them isn't a huge file.
    Photo,
}

impl PictureKind {
    /// The most pixels along its longer side: a logo's 160 design pixels
    /// and a photo's 344 at about 350 to an inch, as fine as a printer
    /// shows.
    pub fn most_px(self) -> u32 {
        match self {
            PictureKind::Logo => 600,
            PictureKind::Photo => 1280,
        }
    }
}

/// A photo's JPEG quality, of 100: no loss to be seen on paper, at about
/// 300 kB each.
pub const JPEG_QUALITY: u8 = 88;

/// A report made.
pub struct Report {
    pub pdf: Vec<u8>,
    /// Characters neither the page's font nor any on this computer has a
    /// letter for, printed as an empty box.
    pub missing: String,
    /// Each picture left out, and why it couldn't be read.
    pub unread: Vec<String>,
}

/// The file a report whose newest take is in `dir`, of the watch `name`, is
/// offered to be saved as: "Explorer 2 report 2026-12-15.pdf".
pub fn file_name(name: &str, dir: &Path) -> String {
    let day = started(dir).map(|t| t.format(" %Y-%m-%d").to_string());
    let name = crate::library::folder_name(name);
    format!("{name} report{}.pdf", day.unwrap_or_default())
}

/// The report on the takes in the folders `takes`, newest first: a Positions
/// Test alone on its page, two side by side with the earlier first, also in
/// what follows that page, anything else as a list. `left_out` more were
/// picked and can't be read now.
pub fn report(takes: &[PathBuf], left_out: usize, about: &About) -> Result<Report, String> {
    let alone = match takes {
        [dir] if crate::library::is_positions_test(dir) => Some(dir),
        _ => None,
    };
    // Two with one that can't be read are a list, which says why.
    let two = two_tests::in_order(takes)
        .and_then(|two| Some((two_tests::read(&two, about).ok()?, two.map(|t| t.0))));
    let (made, in_order) = two.unzip();
    let takes = in_order.as_ref().map_or(takes, |two| &two[..]);
    let (title, mut parts) = match (made, alone) {
        (Some(two), _) => two,
        (None, Some(dir)) => with_take(dir, about.names, |s, ctx| read(s, ctx, dir, about))?,
        (None, None) => list::read(takes, about)?,
    };
    if left_out > 0 {
        let about = parts.iter_mut().find_map(|p| match p {
            Part::AboutReadings(lines) => Some(lines),
            _ => None,
        });
        let line = list::left_out_line(left_out);
        match about {
            Some(lines) => lines.push(line),
            None => parts.push(Part::AboutReadings(vec![line])),
        }
    }
    let mut unread = Vec::new();
    let mut picture = |path: &PathBuf, kind| {
        let read = (about.read)(path, kind).map(Arc::new);
        // The logo is a copy under a name of the app's own.
        let name = match kind {
            PictureKind::Logo => "the logo".into(),
            PictureKind::Photo => path.file_name().unwrap_or_default().to_string_lossy(),
        };
        read.map_err(|e| unread.push(format!("{name}: {e}"))).ok()
    };
    let logo = about
        .logo
        .as_ref()
        .and_then(|l| picture(l, PictureKind::Logo));
    let mut all = |photos: &[PathBuf], wanted: bool| -> Vec<Arc<Picture>> {
        let photos = photos.iter().filter(|_| wanted);
        (photos.filter_map(|p| picture(p, PictureKind::Photo))).collect()
    };
    let photos = all(about.photos, about.report.watch_photos);
    if alone.is_some() {
        parts.push(Part::TakePhotos(all(
            about.take_photos,
            about.report.take_photos,
        )));
    } else {
        for dir in takes {
            let own = (about.take_photos.iter()).filter(|p| p.starts_with(dir));
            let own = all(&own.cloned().collect::<Vec<_>>(), about.report.take_photos);
            parts.push(Part::PhotosOf(list::photos_heading(dir), own));
        }
    }
    let paper = about.shop.paper.unwrap_or(about.paper);
    let drawn = |spare| {
        draw(
            &title,
            &parts,
            &photos,
            (about.shop, logo.clone()),
            paper,
            spare,
        )
    };
    let file = |sheet: &Sheet| {
        let pdf = sheet.pdf(&format!("{} report", title.watch))?;
        Some((pdf, sheet.missing.iter().collect()))
    };
    let own = drawn(&[]);
    let spare = system_fonts::covering_in_a_file(&own.missing);
    let with_spare = (!spare.is_empty()).then(|| file(&drawn(&spare))).flatten();
    // A font of this computer's that can't be put in the file leaves boxes.
    let made = with_spare.or_else(|| file(&own));
    let (pdf, missing) = made.ok_or("its fonts don't read")?;
    Ok(Report {
        pdf,
        missing,
        unread,
    })
}

/// What is printed of the take `s` in `dir`, read in `ctx`: all of it but the
/// photos.
fn read(s: &Session, ctx: &Ctx, dir: &Path, about: &About) -> Result<(Title, Vec<Part>), String> {
    let title = title(s, dir, about);
    let mut parts = parts(s, about.names, about.report);
    if about.report.take_pages.printed() {
        let shown = Shown::of(s, &|p| p.words_in(about.names));
        let hasnt = [!about.report.table, !about.report.differences];
        let page = results_page((s, ctx), &title, &shown, hasnt, about)?;
        parts.push(Part::Take(Box::new(page)));
    }
    Ok((title, parts))
}

/// The page of its own of the Positions Test `s`, read in `ctx`, with its
/// table and its differences where the first page `hasnt` each.
fn results_page(
    (s, ctx): (&Session, &Ctx),
    title: &Title,
    shown: &Shown,
    hasnt: [bool; 2],
    about: &About,
) -> Result<take_page::TakePage, String> {
    let over = crate::session_doc::over_time(ctx, &s.readings)?;
    let page = take_page::TakePage::new(title, shown.averages.clone())
        .over(s, over, about.names)
        .results(&shown.table, hasnt, about.names);
    everything_page::with_everything(page, (s, ctx), about)
}

/// `make` of the take in `dir`, read as `timegrapher session` reads it.
fn with_take<T>(
    dir: &Path,
    names: PositionNames,
    make: impl FnOnce(&Session, &Ctx) -> Result<T, String>,
) -> Result<T, String> {
    let options = Options {
        position_names: names,
        no_shape: true,
        no_cycles: true,
        ..Options::default()
    };
    let quiet = |_: crate::session_doc::Said| {};
    let take = crate::session_doc::Take::open(&[dir.to_path_buf()], &options, &quiet)?;
    let ctx = take.ctx(&options, &quiet);
    make(&take.read_in(&ctx, serde_json::Value::Null)?, &ctx)
}

/// When the take in `dir` began, in its recording computer's time as its
/// folder's name has it, else in this computer's.
fn started(dir: &Path) -> Option<chrono::NaiveDateTime> {
    let named = (dir.file_name()).and_then(|n| crate::library::named_start(&n.to_string_lossy()));
    if let Some(t) = named {
        return chrono::NaiveDateTime::parse_from_str(&t, "%Y-%m-%dT%H:%M").ok();
    }
    let utc = crate::library::started_utc_in(dir)?;
    let t = chrono::DateTime::parse_from_rfc3339(&utc).ok()?;
    Some(t.with_timezone(&chrono::Local).naive_local())
}

/// A take's day and time in a title.
const DATE: &str = "%-d %B %Y, %-I:%M %P";

/// The top of the page: the watch and the test, or the takes.
struct Title {
    watch: String,
    /// Calibre, beat rate and lift angle, then what the report has ticked of
    /// the watch's: its fields, and its notes.
    details: Vec<String>,
    /// "Positions Test at full wind · 15 December 2026, 9:19 pm".
    test: String,
    /// The temperature of the one take it is of, after that: "22.4 to
    /// 22.9 °C".
    temperature: Option<String>,
}

/// A part of the report under its title.
enum Part {
    /// A line for each take.
    List(Vec<list::Line>),
    /// Two Positions Tests side by side.
    TwoTests(Box<two_tests::TwoTests>),
    Averages(Box<Averages>),
    Chart(Vec<Bar>),
    Table(Table),
    Differences(Vec<[String; 2]>),
    Notes(String),
    AboutReadings(Vec<String>),
    /// On a page of its own.
    Take(Box<take_page::TakePage>),
    /// After everything else.
    TakePhotos(Vec<Arc<Picture>>),
    /// The same of one of several takes, with its heading.
    PhotosOf(String, Vec<Arc<Picture>>),
}

/// The three averages, and what is said under them.
#[derive(Debug, Clone)]
struct Averages {
    /// Its name, its figure and its ± with its unit: "Average Rate", "−1.6",
    /// "± 0.2 s/d".
    figures: [[String; 3]; 3],
    /// Said beside the rate itself: that it isn't corrected for the clock.
    beside_rate: Option<&'static str>,
    under: Vec<String>,
}

/// One position in the chart of rates.
#[derive(Debug)]
struct Bar {
    name: String,
    rate: Option<f64>,
    pm: Option<f64>,
}

#[derive(Debug)]
struct Table {
    /// Position, rate, amplitude and beat error.
    rows: Vec<[String; 4]>,
    /// Why each position with no row has none.
    left_out: Vec<String>,
}

/// A figure the take doesn't give.
const NONE: &str = "–";

fn title(s: &Session, dir: &Path, about: &About) -> Title {
    let (readings, _) = shown(s);
    let mut details = vec![in_a_line(movement(s, &readings))];
    details.extend(of_the_watch(about));
    let (wind, run) = wind_of(&readings);
    let test = test_at(crate::library::TakeTest::Positions, wind, run);
    Title {
        watch: watch_name(about, s.watch),
        details,
        test: dated(test, dir),
        temperature: temperature_of(&readings),
    }
}

/// The temperature over `readings` ([`crate::temperature::over`]); none
/// where none was logged or typed in.
fn temperature_of(readings: &[Reading]) -> Option<String> {
    let each: Vec<_> = readings.iter().map(|r| r.temperature).collect();
    crate::temperature::over(&each).map(|t| t.printed())
}

/// `line` with the temperature at its end, where there is one.
fn with_temperature(line: &str, temperature: Option<&str>) -> String {
    let facts = [Some(line), temperature].into_iter().flatten();
    let facts: Vec<&str> = facts.filter(|f| !f.is_empty()).collect();
    facts.join(" · ")
}

/// The state of wind `readings` are of, and the cycled run they are over.
fn wind_of(readings: &[Reading]) -> (Option<f64>, Option<&str>) {
    let run = (readings.iter()).find_map(|r| Some(r.run.as_ref()?.text.as_str()));
    (readings.first().and_then(|r| r.wind_h), run)
}

/// A test with its state of wind, where either is known: "Positions Test at
/// full wind".
fn test_at(test: crate::library::TakeTest, wind: Option<f64>, run: Option<&str>) -> String {
    let test = test.name();
    match wind_words(wind, run) {
        Some(wind) => format!("{test} {wind}"),
        None => test.into(),
    }
}

fn wind_words(wind: Option<f64>, run: Option<&str>) -> Option<String> {
    (wind.is_some() || run.is_some()).then(|| crate::session_doc::wind_state(wind, run))
}

/// `take` with when the take in `dir` began, where that is known.
fn dated(take: String, dir: &Path) -> String {
    match started(dir) {
        Some(t) => format!("{take} · {}", t.format(DATE)),
        None => take,
    }
}

/// The watch's name as the library has it, or as its take does.
fn watch_name(about: &About, of_take: Option<&str>) -> String {
    let watch = about.watch.map(|w| w.name.as_str()).or(of_take);
    watch.unwrap_or("Unnamed Watch").to_string()
}

/// The calibre, beat rate and lift angle the take `s` is read with, its
/// `readings` those shown.
fn movement(s: &Session, readings: &[Reading]) -> [Option<String>; 3] {
    [
        s.calibre.map(|c| format!("Calibre {c}")),
        text_report::beat_rate(s.bph, readings),
        Some(s.lift_text()),
    ]
}

fn in_a_line(facts: [Option<String>; 3]) -> String {
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    facts.join(" · ")
}

/// What the report has ticked of the watch's own: its fields, and its notes.
fn of_the_watch(about: &About) -> Vec<String> {
    let mut lines = Vec::new();
    lines.extend(about.watch.and_then(|w| fields_line(w, about.report)));
    let notes = about.watch.and_then(|w| w.notes.as_deref());
    let notes = notes.map(str::trim).filter(|n| !n.is_empty());
    lines.extend(notes.filter(|_| about.report.watch_notes).map(watch_notes));
    lines
}

/// The fields of `watch`'s that `report` has ticked and that have something
/// in them: "Customer: A. Rossi · Job Number: 1234".
fn fields_line(watch: &Watch, report: &Template) -> Option<String> {
    let printed = (watch.fields.iter())
        .filter(|f| report.ticks(&f.label) && !f.value.trim().is_empty())
        .map(|f| format!("{}: {}", f.label.trim(), f.value.trim()));
    let line = printed.collect::<Vec<_>>().join(" · ");
    (!line.is_empty()).then_some(line)
}

fn watch_notes(notes: &str) -> String {
    format!("Notes on this watch: {notes}")
}

/// The readings the report is of: the one state of wind the text report
/// gives ([`crate::session::report_states`]), as it picks it.
fn shown(s: &Session) -> (Vec<Reading>, Vec<Position>) {
    let (shown, _) = crate::session::report_states(&s.readings);
    let readings: Vec<Reading> = shown.into_iter().cloned().collect();
    let (rows, _) = positions_over(s, &readings);
    (readings, rows)
}

/// The figures of some of a take's readings.
struct Shown {
    readings: Vec<Reading>,
    table: PositionsFigures,
    of: ListFigures,
    averages: Averages,
}

impl Shown {
    /// A Positions Test's, of the readings [`shown`].
    fn of(s: &Session, name: &dyn Fn(Position) -> String) -> Shown {
        let (readings, rows) = shown(s);
        let (_, list) = positions_over(s, &readings);
        Shown::over(readings, &rows, list, name)
    }

    /// Of `readings`, a row for each of `rows`, averaged over `list`.
    fn over(
        readings: Vec<Reading>,
        rows: &[Position],
        list: &[Position],
        name: &dyn Fn(Position) -> String,
    ) -> Shown {
        let figures = text_report::figures(&readings);
        let (of, measured) = averages(&figures, rows, list);
        Shown {
            table: crate::stop::table::positions_figures(&figures, rows, list),
            averages: averages_part((&of, measured), &readings, name),
            of,
            readings,
        }
    }

    /// What is said of how the readings were read: nothing of the positions
    /// left out.
    fn about(&self, s: &Session, name: &dyn Fn(Position) -> String) -> Vec<String> {
        let mut about: Vec<String> = s.report.test_note.iter().map(|n| n.to_string()).collect();
        about.extend(text_report::about(
            &self.readings,
            &self.table.ix,
            self.table.left_out,
            name,
        ));
        let clocks = (s.report.findings.iter()).filter(|f| f.code == "clocks_differ");
        about.extend(clocks.map(|f| f.evidence.clone()));
        about
    }

    /// All that is said of them on a page of more than one take.
    fn said(&self, s: &Session, name: &dyn Fn(Position) -> String) -> Vec<String> {
        let mut said = self.averages.under.clone();
        said.extend(self.averages.beside_rate.map(|_| UNCORRECTED.to_string()));
        said.extend(self.about(s, name));
        said.extend(unread_lines(s, |_| true));
        said
    }
}

fn parts(s: &Session, names: PositionNames, report: &Template) -> Vec<Part> {
    let name = |p: Position| p.words_in(names);
    let shown = Shown::of(s, &name);
    let mut about = shown.about(s, &name);
    let Shown {
        table, averages, ..
    } = shown;
    let bars = (table.ix.positions.iter())
        .map(|v| Bar {
            name: name(v.position),
            rate: v.rate_s_per_day,
            pm: v.ses.rate,
        })
        .collect();
    let mut left_out = unread_lines(s, |_| true);
    if !report.table {
        about.append(&mut left_out);
    }
    let mut parts = vec![Part::Averages(Box::new(averages)), Part::Chart(bars)];
    if report.table {
        parts.push(Part::Table(Table {
            rows: table.ix.positions.iter().map(|v| row(v, &name)).collect(),
            left_out,
        }));
    }
    let differences = differences(&table, &name);
    if report.differences && !differences.is_empty() {
        parts.push(Part::Differences(differences));
    }
    let note = s.notes.map(str::trim).filter(|n| !n.is_empty());
    if let Some(n) = note.filter(|_| report.take_note) {
        parts.push(Part::Notes(n.to_string()));
    }
    if !about.is_empty() {
        parts.push(Part::AboutReadings(about));
    }
    parts
}

/// A figure at the head of a page, and what follows it there: "−1.6" and
/// "± 0.2 s/d". The degree sign stays with its figure.
fn large(
    (value, se): (Option<f64>, Option<f64>),
    digits: usize,
    signed: bool,
    unit: &str,
) -> [String; 2] {
    let Some(v) = value else {
        return [NONE.to_string(), String::new()];
    };
    let pm = se.and_then(|se| pm_text(se, digits));
    let v = true_minus(&figure(v, se, digits, signed));
    match unit {
        "°" => [
            format!("{v}°"),
            pm.map_or_else(String::new, |p| format!("± {p}°")),
        ],
        u => [v, pm.map_or_else(|| u.into(), |p| format!("± {p} {u}"))],
    }
}

/// The digits, the sign and the unit of a rate, an amplitude and a beat
/// error, as [`large`] takes them.
const HEADS: [(usize, bool, &str); 3] = [
    (base_digits::RATE, true, "s/d"),
    (base_digits::AMPLITUDE, false, "°"),
    (base_digits::BEAT_ERROR, false, "ms"),
];

/// The three of `of`, named `names`, for the head of a page.
fn headline(names: [&str; 3], of: &ListFigures) -> [[String; 3]; 3] {
    let of = [of.rate, of.amplitude, of.beat_error];
    [0, 1, 2].map(|i| {
        let (digits, signed, unit) = HEADS[i];
        let [figure, after] = large((of[i].mean, of[i].mean_se), digits, signed, unit);
        [names[i].to_string(), figure, after]
    })
}

const AVERAGES: [&str; 3] = ["Average Rate", "Average Amplitude", "Average Beat Error"];

fn averages_part(
    (of, measured): (&ListFigures, usize),
    readings: &[Reading],
    name: &dyn Fn(Position) -> String,
) -> Averages {
    let said = |o: OverStops| mean_of_words(o.stops, measured, o.mean.is_some());
    let words = [
        ("average rate", said(of.rate)),
        ("average amplitude", said(of.amplitude)),
        ("average beat error", said(of.beat_error)),
    ];
    let same = words.iter().all(|w| w.1 == words[0].1) && of.rate.mean.is_some();
    let under = vec![if same {
        format!("Each average is {}.", words[0].1)
    } else {
        capital(&words.map(|(n, w)| format!("{n}: {w}")).join("; ")) + "."
    }];
    headed(headline(AVERAGES, of), under, readings, name)
}

/// `figures` with `under` them, then how the rates of their `readings` are
/// corrected for the clock.
fn headed(
    figures: [[String; 3]; 3],
    mut under: Vec<String>,
    readings: &[Reading],
    name: &dyn Fn(Position) -> String,
) -> Averages {
    let clocks: Vec<(String, Option<ClockApplied>)> = readings
        .iter()
        .map(|r| (name(r.position), r.measurement.clock_applied))
        .collect();
    under.extend(clock_lines(&clocks));
    let uncorrected = clocks.iter().all(|c| c.1.is_none());
    Averages {
        figures,
        beside_rate: uncorrected.then_some("Not corrected for the sound card's clock"),
        under,
    }
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

const UNCORRECTED: &str = "The rate is not corrected for the sound card's clock.";

/// What corrects the rates for the sound card's clock, by position where
/// they differ (Norm 268 on #1866): averaging makes a rate's ± smaller and
/// leaves the clock's error whole. With none corrected, the rate itself says
/// so ([`Averages::beside_rate`]).
fn clock_lines(clocks: &[(String, Option<ClockApplied>)]) -> Vec<String> {
    let mut by_text: Vec<(String, Vec<&str>)> = Vec::new();
    for (name, clock) in clocks {
        let text = clock.map_or_else(|| UNCORRECTED.to_string(), clock_text);
        match by_text.iter_mut().find(|t| t.0 == text) {
            Some(t) => t.1.push(name),
            None => by_text.push((text, vec![name])),
        }
    }
    match &by_text[..] {
        [_] if clocks[0].1.is_none() => Vec::new(),
        [(text, _)] => vec![text.clone()],
        several => (several.iter())
            .map(|(text, names)| format!("{}: {text}", names.join(", ")))
            .collect(),
    }
}

/// A correction in a customer's words, in s/d: what it added to the rate,
/// where it came from and how well it is known. The USB lines all ride on
/// the computer's crystal, so how closely they agree says nothing of how
/// good the correction is (Norm 268 on #4808).
fn clock_text(c: ClockApplied) -> String {
    let added = -crate::clock::rate_error_s_per_day(c.ppm);
    let sd = (c.sd).map(|ppm| crate::clock::rate_error_s_per_day(ppm).abs());
    let added = true_minus(&figure_with_pm(added, sd, base_digits::RATE, true));
    let from = clock_from(c.from);
    format!("The rate is corrected by {added} s/d for the sound card's clock, {from}")
}

/// Where a correction came from and how well it is known.
fn clock_from(from: ClockFrom) -> &'static str {
    match from {
        ClockFrom::Usb | ClockFrom::LogRatedByUsb => {
            "from the USB timing in the recording. The computer's own clock sets that timing, \
             and its error isn't known."
        }
        ClockFrom::Log => "measured against the computer's clock during the test.",
        ClockFrom::Correction | ClockFrom::LogRatedByCorrection => {
            "measured or entered outside this test. How well it is known isn't given here."
        }
    }
}

fn row(v: &PositionValue, name: &dyn Fn(Position) -> String) -> [String; 4] {
    let [rate, amplitude, beat_error] = cells([
        (v.rate_s_per_day, v.ses.rate),
        (v.amplitude_deg, v.ses.amplitude),
        (v.beat_error_ms, v.ses.beat_error),
    ]);
    [name(v.position), rate, amplitude, beat_error]
}

/// A row's rate, amplitude and beat error, each with its ±.
fn cells([rate, amplitude, beat_error]: [(Option<f64>, Option<f64>); 3]) -> [String; 3] {
    let cell = |value: Option<f64>, se, digits, signed| {
        value.map_or_else(
            || NONE.to_string(),
            |x| true_minus(&figure_with_pm(x, se, digits, signed)),
        )
    };
    let degrees = amplitude.0.map_or_else(
        || NONE.to_string(),
        |a| {
            let pm = (amplitude.1).and_then(|e| pm_text(e, base_digits::AMPLITUDE));
            let pm = pm.map_or_else(String::new, |p| format!(" ± {p}°"));
            format!("{}°{pm}", figure(a, None, base_digits::AMPLITUDE, false))
        },
    );
    [
        cell(rate.0, rate.1, base_digits::RATE, true),
        degrees,
        cell(beat_error.0, beat_error.1, base_digits::BEAT_ERROR, false),
    ]
}

/// A difference between positions: what it is called, its digits, whether it
/// has a sign, and its unit.
type Difference = (&'static str, usize, bool, &'static str);

/// Those of `ix` in the rows under the table, the largest beat error apart.
fn between_positions(ix: &crate::session::StateIndices) -> [(Difference, Option<f64>); 3] {
    let (rate, degrees) = (base_digits::RATE, base_digits::AMPLITUDE);
    let largest = "Largest difference in rate between positions";
    let amplitude = "Vertical minus horizontal, amplitude";
    [
        ((largest, rate, false, " s/d"), ix.d_rate),
        (
            ("Vertical minus horizontal, rate", rate, true, " s/d"),
            ix.dvh_rate,
        ),
        ((amplitude, degrees, true, "°"), ix.dvh_amplitude),
    ]
}

/// A figure as the rows under the table have it, with no ±.
fn bare(v: f64, digits: usize, signed: bool, unit: &str) -> String {
    format!("{}{unit}", true_minus(&figure(v, None, digits, signed)))
}

/// The rows under the table, each where the test gives it: vertical minus
/// horizontal only for one of all six.
fn differences(table: &PositionsFigures, name: &dyn Fn(Position) -> String) -> Vec<[String; 2]> {
    let ix = &table.ix;
    let largest = ix.beat_error_max.map(|m| {
        let pm = ix.beat_error_max_se();
        let figure = figure_with_pm(m.beat_error_ms, pm, base_digits::BEAT_ERROR, false);
        format!("{figure} ms in {}", name(m.position))
    });
    let rows = between_positions(ix)
        .map(|((what, digits, signed, unit), v)| (what, v.map(|v| bare(v, digits, signed, unit))));
    (rows.into_iter().chain([("Largest beat error", largest)]))
        .filter_map(|(what, value)| Some([what.to_string(), value?]))
        .collect()
}

mod colour {
    pub const INK: u32 = 0x1d1d1f;
    pub const SECONDARY: u32 = 0x5f676b;
    pub const RULE: u32 = 0xc9ced1;
    pub const LIGHT_RULE: u32 = 0xe4e8ea;
    pub const ZERO: u32 = 0x4a5459;
    pub const GAINS: u32 = 0xb80c7e;
    pub const LOSES: u32 = 0xe39ac8;
    pub const EARLIER: u32 = 0xa9aeb2;
    pub const LINK: u32 = 0x0b62c4;
    pub const MEASURED: u32 = 0xf4f6f7;
}

const BODY: Style = style(13.0, colour::INK);
const SECONDARY: Style = style(13.0, colour::SECONDARY);
const SMALL: Style = style(12.0, colour::SECONDARY);
const FOOT: Style = style(11.0, colour::SECONDARY);

const fn style(px: f32, colour: u32) -> Style {
    Style {
        px,
        semibold: false,
        colour,
    }
}

const fn semibold(px: f32) -> Style {
    Style {
        px,
        semibold: true,
        colour: colour::INK,
    }
}

/// The page's margins: its sides, its top and where its footer's rule is,
/// up from the bottom, before the shop's own footer.
const SIDE: f32 = 56.0;
const TOP: f32 = 44.0;
const FOOTER: f32 = 56.0;

/// A line of body text and a row of the chart or a table.
const LINE: f32 = 18.0;
const ROW: f32 = 26.0;
/// The row where the report wouldn't fit on one page otherwise: a test of
/// ten positions does, and one of six with the shop's details.
const CLOSE_ROW: f32 = 20.0;

/// The shop's lines in the header and the footer.
const SHOP_LINE: f32 = 17.0;
const SHOP_FOOT_LINE: f32 = 16.0;
/// The most lines of the shop's own footer printed: no fewer than the
/// widest one its card takes needs.
const FOOT_LINES: usize = 14;
/// The room its logo has, and its name's lines.
const LOGO: (f32, f32) = (160.0, 52.0);
const SHOP_NAME_LINE: f32 = 25.0;

/// What is printed of the shop on each page.
#[derive(Default)]
struct Letterhead {
    logo: Option<Arc<Picture>>,
    name: Vec<String>,
    /// At the right: its address, then how to reach it.
    lines: Vec<String>,
    /// Over the credit, at the foot of the page.
    foot: Vec<String>,
}

const SHOP_NAME: Style = semibold(20.0);

impl Letterhead {
    fn new(sheet: &Sheet, shop: &Shop, logo: Option<Arc<Picture>>) -> Letterhead {
        let width = sheet.size().0 - 2.0 * SIDE;
        let wrapped = |text: &str, width, style| match text.trim() {
            "" => Vec::new(),
            text => sheet.wrapped(text, width, style),
        };
        let reach = [&shop.phone, &shop.email, &shop.website].map(|t| t.trim());
        let reach: Vec<&str> = reach.into_iter().filter(|t| !t.is_empty()).collect();
        let mut lines = wrapped(&shop.address, width * 0.45, SMALL);
        lines.extend(wrapped(&reach.join(" · "), width * 0.45, SMALL));
        let beside = logo.as_ref().map_or(0.0, |l| l.fitted(LOGO).0 + 16.0);
        // The name has all the width the lines at the right leave it.
        let taken = (lines.iter().map(|t| sheet.width(t, SMALL) + 24.0)).fold(0.0, f32::max);
        let mut foot = wrapped(&store::footer_text(&shop.footer), width, FOOT);
        // A file changed by hand can hold more than the card lets in.
        foot.truncate(FOOT_LINES);
        Letterhead {
            name: wrapped(&shop.name, width - taken - beside, SHOP_NAME),
            lines,
            foot,
            logo,
        }
    }

    /// Where the footer's rule is, up from the page's bottom.
    fn footer(&self) -> f32 {
        FOOTER + self.foot_height()
    }

    /// How far the shop's own footer moves the credit down.
    fn foot_height(&self) -> f32 {
        match self.foot.len() {
            0 => 0.0,
            n => 6.0 + SHOP_FOOT_LINE * n as f32,
        }
    }

    /// Draw the header from `y` down, all of it centred on one line; where
    /// the page goes on. Nothing for a shop with nothing in it.
    fn draw(&self, sheet: &mut Sheet, y: f32) -> f32 {
        let (left, right) = (SIDE, sheet.size().0 - SIDE);
        let logo = self.logo.as_ref().map(|l| (l, l.fitted(LOGO)));
        let height = [
            logo.map_or(0.0, |l| l.1 .1),
            self.name.len() as f32 * SHOP_NAME_LINE,
            self.lines.len() as f32 * SHOP_LINE,
        ];
        let height = height.into_iter().fold(0.0, f32::max);
        if height == 0.0 {
            return y;
        }
        let middle = y + height / 2.0;
        let mut x = left;
        if let Some((logo, (w, h))) = logo {
            sheet.picture((x, middle - h / 2.0), (w, h), logo);
            x += w + 16.0;
        }
        let line = |i: usize, n: usize, of: f32| middle + (i as f32 - (n as f32 - 1.0) / 2.0) * of;
        for (i, t) in self.name.iter().enumerate() {
            let y = line(i, self.name.len(), SHOP_NAME_LINE);
            sheet.text((x, y), t, SHOP_NAME);
        }
        for (i, t) in self.lines.iter().enumerate() {
            let y = line(i, self.lines.len(), SHOP_LINE);
            sheet.text_right((right, y), t, SMALL);
        }
        let rule = y + height + 16.0;
        sheet.line((left, rule), (right, rule), 1.0, colour::RULE);
        rule + 18.0
    }
}

/// The page being filled, from the top down.
struct Layout<'a> {
    sheet: Sheet<'a>,
    shop: Letterhead,
    /// Where the next thing goes, from the page's top.
    y: f32,
    /// How high a row of the chart or a table is.
    row: f32,
    /// The watch and the test, or the takes, said again at the top of a
    /// further page.
    again: String,
}

impl Layout<'_> {
    fn right(&self) -> f32 {
        self.sheet.size().0 - SIDE
    }

    fn width(&self) -> f32 {
        self.right() - SIDE
    }

    /// Where a page is full.
    fn bottom(&self) -> f32 {
        self.sheet.size().1 - self.shop.footer() - 8.0
    }

    /// A new page, the shop at its top.
    fn bare_page(&mut self) {
        self.sheet.add_page();
        self.y = self.shop.draw(&mut self.sheet, TOP);
    }

    /// A new page, the shop, the watch and the test at its top.
    fn next_page(&mut self) {
        self.bare_page();
        for line in self.sheet.wrapped(&self.again, self.width(), SMALL) {
            self.sheet.text((SIDE, self.y + LINE / 2.0), &line, SMALL);
            self.y += LINE;
        }
        self.y += LINE;
    }

    /// A new page where `height` isn't left on this one; whether it began
    /// one.
    fn room(&mut self, height: f32) -> bool {
        let full = self.y + height > self.bottom();
        if full {
            self.next_page();
        }
        full
    }

    /// `text` over as many lines, and pages, as it takes.
    fn paragraph(&mut self, text: &str, style: Style) {
        self.paragraph_of(text, style, LINE);
    }

    /// The same, its lines `line` high.
    fn paragraph_of(&mut self, text: &str, style: Style, line: f32) {
        let lines = self.sheet.wrapped(text, self.width(), style);
        for l in lines {
            self.room(line);
            self.sheet.text((SIDE, self.y + line / 2.0), &l, style);
            self.y += line;
        }
    }

    /// A heading, kept on one page with `next` of what it is over.
    fn heading(&mut self, text: &str, next: f32) {
        self.room(16.0 + 24.0 + next);
        self.y += 16.0;
        self.sheet.text((SIDE, self.y + 10.0), text, semibold(15.0));
        self.y += 24.0;
    }

    fn rule(&mut self, colour: u32) {
        let y = self.y;
        self.sheet.line((SIDE, y), (self.right(), y), 1.0, colour);
    }
}

/// `spare`: fonts for the letters the page's own lacks.
fn draw<'a>(
    title: &Title,
    parts: &[Part],
    photos: &[Arc<Picture>],
    (shop, logo): (&Shop, Option<Arc<Picture>>),
    paper: Paper,
    spare: &'a [SystemFont],
) -> Sheet<'a> {
    let laid = |row| draw_parts(title, parts, (shop, logo.clone()), paper, row, spare);
    let mut l = laid(ROW);
    // A few lines too many for the page close its rows up.
    if l.sheet.pages() > 1 {
        let close = laid(CLOSE_ROW);
        if close.sheet.pages() < l.sheet.pages() {
            l = close;
        }
    }
    let of_take = parts.iter().filter_map(|p| match p {
        Part::TakePhotos(photos) => Some(("Photos of the take", &photos[..])),
        Part::PhotosOf(heading, photos) => Some((&heading[..], &photos[..])),
        _ => None,
    });
    let groups: Vec<_> = (std::iter::once(("Photos of the watch", photos)).chain(of_take))
        .filter(|(_, photos)| !photos.is_empty())
        .collect();
    draw_photos(&mut l, &groups);
    draw_footers(&mut l);
    l.sheet
}

/// The report but its photos and its footers, each row `row` high.
fn draw_parts<'a>(
    title: &Title,
    parts: &[Part],
    (shop, logo): (&Shop, Option<Arc<Picture>>),
    paper: Paper,
    row: f32,
    spare: &'a [SystemFont],
) -> Layout<'a> {
    let mut sheet = Sheet::new(paper, spare);
    let shop = Letterhead::new(&sheet, shop, logo);
    let y = shop.draw(&mut sheet, TOP);
    let mut l = Layout {
        sheet,
        shop,
        y,
        row,
        again: format!("{} · {}", title.watch, title.test),
    };
    draw_title(&mut l, title);
    // Two tests have more to say, so that what is of both is one paragraph.
    let own = parts.iter().find_map(|p| match p {
        Part::TwoTests(t) => Some(&t.own),
        _ => None,
    });
    for p in parts {
        match p {
            Part::List(lines) => list::draw(&mut l, lines),
            Part::Averages(a) => draw_averages(&mut l, a),
            Part::TwoTests(t) => two_tests::draw(&mut l, t),
            Part::Chart(bars) => draw_chart(&mut l, bars, 1),
            Part::Table(t) => draw_table(&mut l, POSITIONS_HEAD, t),
            Part::Differences(rows) => draw_differences(&mut l, rows),
            Part::Notes(n) => {
                l.heading("Notes", LINE);
                l.paragraph(n, BODY);
            }
            Part::AboutReadings(lines) if own.is_some() => {
                let key = key(parts);
                let all = lines.iter().chain(&key).map(|line| sentence(line));
                let all = all.collect::<Vec<_>>().join(" ");
                l.heading("About the readings", LINE);
                l.paragraph_of(&all, SMALL, 16.0);
                for line in own.into_iter().flatten() {
                    l.y += 4.0;
                    l.paragraph_of(line, SMALL, 16.0);
                }
            }
            Part::AboutReadings(lines) => {
                l.heading("About the readings", LINE);
                for line in lines {
                    l.paragraph(line, SMALL);
                }
            }
            Part::Take(_) | Part::TakePhotos(_) | Part::PhotosOf(..) => {}
        }
    }
    if own.is_none() {
        l.room(10.0 + 2.0 * LINE);
        l.y += 10.0;
        for line in key(parts) {
            l.paragraph(&line, SMALL);
        }
    }
    for p in parts {
        if let Part::Take(p) = p {
            take_page::draw(&mut l, p);
        }
    }
    l
}

/// Between photos, across and down, and how tall one is at most: three
/// rows of upright ones to a page.
const PHOTO_GAP: f32 = 16.0;
const PHOTO_H: f32 = 270.0;

/// Each of `groups`, photos under their heading, two across, all from a page
/// of their own.
fn draw_photos(l: &mut Layout, groups: &[(&str, &[Arc<Picture>])]) {
    if groups.is_empty() {
        return;
    }
    l.next_page();
    l.y -= 16.0;
    let width = (l.width() - PHOTO_GAP) / 2.0;
    for (heading, photos) in groups {
        for (i, pair) in photos.chunks(2).enumerate() {
            let sizes: Vec<_> = pair.iter().map(|p| p.fitted((width, PHOTO_H))).collect();
            let height = sizes.iter().map(|s| s.1).fold(0.0, f32::max);
            if i == 0 {
                l.heading(heading, height);
            } else {
                l.room(height);
            }
            for (k, (photo, size)) in pair.iter().zip(sizes).enumerate() {
                let x = SIDE + (width + PHOTO_GAP) * k as f32;
                l.sheet.picture((x, l.y), size, photo);
            }
            l.y += height + PHOTO_GAP;
        }
    }
}

fn draw_title(l: &mut Layout, t: &Title) {
    let name = semibold(27.0);
    for line in l.sheet.wrapped(&t.watch, l.width(), name) {
        l.sheet.text((SIDE, l.y + 16.0), &line, name);
        l.y += 32.0;
    }
    for d in &t.details {
        l.paragraph(d, SECONDARY);
    }
    l.y += 2.0;
    let test = with_temperature(&t.test, t.temperature.as_deref());
    l.paragraph(&test, BODY);
}

fn draw_averages(l: &mut Layout, a: &Averages) {
    let height = if a.beside_rate.is_some() { 88.0 } else { 72.0 };
    l.room(14.0 + height);
    l.y += 14.0;
    l.rule(colour::RULE);
    let (top, column) = (l.y, l.width() / 3.0);
    for (i, [name, figure, after]) in a.figures.iter().enumerate() {
        let edge = SIDE + column * i as f32;
        let x = if i == 0 { edge } else { edge + 18.0 };
        if i > 0 {
            let (from, to) = ((edge, top), (edge, top + height));
            l.sheet.line(from, to, 1.0, colour::LIGHT_RULE);
        }
        l.sheet.text((x, top + 19.0), name, SECONDARY);
        l.sheet.text((x, top + 46.0), figure, semibold(29.0));
        let w = l.sheet.width(figure, semibold(29.0));
        let unit = style(14.0, colour::SECONDARY);
        l.sheet.text((x + w + 8.0, top + 51.0), after, unit);
    }
    if let Some(note) = a.beside_rate {
        l.sheet
            .text((SIDE, top + 74.0), note, style(11.0, colour::INK));
    }
    l.y = top + height;
    l.rule(colour::RULE);
    l.y += 8.0;
    for line in &a.under {
        l.paragraph(line, SMALL);
    }
}

/// The most positions drawn as one piece: more go on in the next, on the same
/// scale, so a long list is never cut off at the foot of a page.
const BARS: usize = 20;

/// `bars` with `tests` to a position: one test's, or the earlier's and the
/// later's.
fn draw_chart(l: &mut Layout, bars: &[Bar], tests: usize) {
    let pm = |b: &Bar| b.pm.unwrap_or(0.0);
    let ends = bars
        .iter()
        .filter_map(|b| Some([b.rate? - pm(b), b.rate? + pm(b)]));
    let values: Vec<f64> = ends.flatten().chain([0.0]).collect();
    let axis = position_line::value_axis(crate::steadiness::SeriesKind::Rate, &values);
    let axis = axis.expect("0 is a value");
    let row = l.row * if tests == 2 { 1.3 } else { 1.0 };
    for (i, piece) in bars.chunks(BARS * tests).enumerate() {
        let height = row * (piece.len() / tests) as f32 + 22.0;
        if i == 0 {
            l.heading("Rate in each position", height);
        } else {
            l.room(height);
        }
        draw_bars(l, (piece, tests), row, axis);
    }
}

/// `bars`, `tests` to a position, each position `row` high.
fn draw_bars(l: &mut Layout, (bars, tests): (&[Bar], usize), row: f32, [lo, hi, step]: [f64; 3]) {
    let two = tests == 2;
    let high = if two { 0.42 * row } else { 15.0 };
    // The middle of bar `i`, or of its figure, those of one position `apart`.
    let (top, right_edge) = (l.y, l.right());
    let middle = |i: usize, apart: f32| {
        let of = (i % tests) as f32 - (tests - 1) as f32 / 2.0;
        top + row * ((i / tests) as f32 + 0.5) + apart * of
    };
    let (left, right) = (SIDE + 112.0, l.right() - 96.0);
    let at = |v: f64| left + ((v - lo) / (hi - lo)) as f32 * (right - left);
    let foot = top + row * (bars.len() / tests) as f32;
    let ticks = ((hi - lo) / step).round() as i32;
    let tick = |i: i32| lo + step * f64::from(i);
    let is_zero = |v: f64| v.abs() < step / 2.0;
    for v in (0..=ticks).map(tick).filter(|&v| !is_zero(v)) {
        let x = at(v);
        l.sheet
            .line((x, top), (x, foot + 4.0), 1.0, colour::LIGHT_RULE);
    }
    let digits = usize::from(step.fract().abs() > 1e-9);
    for v in (0..=ticks).map(tick) {
        let text = true_minus(&figure(v, None, digits, true));
        l.sheet.text_centred((at(v), foot + 14.0), &text, SMALL);
    }
    for (i, b) in bars.iter().enumerate() {
        let (y, figure_y) = (middle(i, 0.46 * row), middle(i, 0.48 * row));
        let earlier = two && i % tests == 0;
        if i % tests == 0 {
            l.sheet.text((SIDE, middle(i, 0.0)), &b.name, BODY);
        }
        let of_it = match (two, earlier) {
            (false, _) => BODY,
            (_, true) => SMALL,
            _ => style(SMALL.px, colour::INK),
        };
        let Some(rate) = b.rate else {
            l.sheet.text_right((right_edge, figure_y), NONE, of_it);
            continue;
        };
        let fill = match rate >= 0.0 {
            _ if earlier => colour::EARLIER,
            true => colour::GAINS,
            false => colour::LOSES,
        };
        let (from, to) = (at(rate.min(0.0)), at(rate.max(0.0)));
        l.sheet.block([from, y - high / 2.0, to - from, high], fill);
        let text = position_line::screen(crate::steadiness::SeriesKind::Rate, rate);
        l.sheet.text_right((right_edge, figure_y), &text, of_it);
    }
    let zero = at(0.0);
    l.sheet
        .line((zero, top), (zero, foot + 4.0), 1.4, colour::ZERO);
    for (i, b) in bars.iter().enumerate() {
        let y = middle(i, 0.46 * row);
        if let (Some(rate), Some(pm)) = (b.rate, b.pm) {
            let (from, to) = (at(rate - pm), at(rate + pm));
            l.sheet.line((from, y), (to, y), 1.2, colour::INK);
            for x in [from, to] {
                l.sheet.line((x, y - 4.0), (x, y + 4.0), 1.2, colour::INK);
            }
        }
    }
    l.y = foot + 22.0;
}

/// What heads a table of positions.
const POSITIONS_HEAD: [&str; 4] = ["Position", "Rate (s/d)", "Amplitude", "Beat Error (ms)"];

fn draw_table(l: &mut Layout, head: [&str; 4], t: &Table) {
    l.room(14.0 + 2.0 * l.row);
    l.y += 14.0;
    let columns = [0.0, 0.5, 0.725, 1.0].map(|share| SIDE + l.width() * share);
    let row = |l: &mut Layout, cells: [&str; 4], style| {
        let y = l.y + l.row / 2.0;
        l.sheet.text((columns[0], y), cells[0], style);
        for (x, text) in columns.iter().zip(cells).skip(1) {
            l.sheet.text_right((*x, y), text, style);
        }
        l.y += l.row;
    };
    row(l, head, SMALL);
    for r in &t.rows {
        if l.room(l.row) {
            row(l, head, SMALL);
        }
        l.rule(colour::LIGHT_RULE);
        row(l, r.each_ref().map(String::as_str), BODY);
    }
    if !t.left_out.is_empty() {
        l.rule(colour::LIGHT_RULE);
        l.y += 4.0;
    }
    for line in &t.left_out {
        l.paragraph(line, SMALL);
    }
}

fn draw_differences(l: &mut Layout, rows: &[[String; 2]]) {
    l.room(12.0 + l.row);
    l.y += 12.0;
    for [what, value] in rows {
        l.room(l.row);
        l.rule(colour::LIGHT_RULE);
        let y = l.y + l.row / 2.0;
        l.sheet.text((SIDE, y), what, BODY);
        l.sheet.text_right((l.right(), y), value, BODY);
        l.y += l.row;
    }
}

/// What the signs mean, the lines on the chart's bars too where it has any,
/// and what read the figures.
fn key(parts: &[Part]) -> [String; 2] {
    let lines = |p: &Part| match p {
        Part::Chart(bars) => bars.iter().any(|b| b.pm.is_some()),
        Part::TwoTests(t) => t.bars.iter().any(|b| b.pm.is_some()),
        _ => false,
    };
    let drawn = match parts.iter().any(lines) {
        true => ", drawn as the black line on each bar",
        false => "",
    };
    let signs = format!(
        "s/d is seconds a day: + gains, − loses. ± is the uncertainty of the figure before \
         it{drawn}."
    );
    [signs, format!("Read by {}.", text_report::software())]
}

/// `line` with its full stop, to go on from.
fn sentence(line: &str) -> String {
    match line.ends_with(['.', '!', '?']) {
        true => line.into(),
        false => format!("{line}."),
    }
}

fn draw_footers(l: &mut Layout) {
    const SITE: &str = "opentimegrapher.org";
    let Layout { sheet, shop, .. } = l;
    let (w, h) = sheet.size();
    let pages = sheet.pages();
    for n in 0..pages {
        sheet.go_to(n);
        let y = h - shop.footer();
        sheet.line((SIDE, y), (w - SIDE, y), 1.0, colour::RULE);
        let y = y + 18.0;
        for (i, line) in shop.foot.iter().enumerate() {
            sheet.text((SIDE, y + SHOP_FOOT_LINE * i as f32), line, FOOT);
        }
        let y = y + shop.foot_height();
        let made = "Made with Open Timegrapher · ";
        sheet.text((SIDE, y), made, FOOT);
        let x = SIDE + sheet.width(made, FOOT);
        let blue = style(FOOT.px, colour::LINK);
        sheet.link((x, y), SITE, &format!("https://{SITE}"), blue);
        let page = format!("Page {} of {pages}", n + 1);
        sheet.text_right((w - SIDE, y), &page, FOOT);
    }
}

mod complication_page;
mod everything_page;
mod example;
mod list;
mod reserve_page;
mod take_page;
mod two_tests;

pub use example::{example, Example};

#[cfg(test)]
#[path = "watch_report_tests.rs"]
mod tests;
