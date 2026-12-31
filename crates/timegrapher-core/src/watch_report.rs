//! A report on a watch, for its owner: one Positions Test on one page, as a
//! PDF (#1866). Core reads the take as `timegrapher session` does
//! ([`crate::session_doc`]), takes every figure from what the Positions Test
//! table and the text report show, and draws the page; the caller only says
//! where to save it.
//!
//! The page is a list of parts ([`Part`]), each drawn on its own with its
//! heading. A part the take has nothing for isn't in the list.

mod sheet;

pub use sheet::Paper;

use crate::figure_text::{base_digits, figure, figure_with_pm, pm_text, true_minus};
use crate::library::Watch;
use crate::position_names::PositionNames;
use crate::session::{mean_of_words, Position, PositionValue, Reading};
use crate::session_doc::{positions_over, unread_lines, Options, Session};
use crate::stop::table::{averages, OverStops, PositionsFigures};
use crate::system_fonts::{self, SystemFont};
use crate::take::{ClockApplied, ClockFrom};
use crate::{position_line, text_report};
use sheet::{Sheet, Style};
use std::path::Path;

/// The fields a user can add to a watch that its report prints, by label.
/// The rest can hold what its owner shouldn't see, such as what was paid
/// for it.
const PRINTED_FIELDS: [&str; 1] = ["Customer"];

/// What a report is made with, besides the take.
pub struct About<'a> {
    /// The watch as the library has it now; the take's own name for it
    /// where it is in none.
    pub watch: Option<&'a Watch>,
    pub paper: Paper,
    pub names: PositionNames,
}

/// A report made.
pub struct Report {
    pub pdf: Vec<u8>,
    /// Characters neither the page's font nor any on this computer has a
    /// letter for, printed as an empty box.
    pub missing: String,
}

/// The file a report on the take in `dir`, of the watch `name`, is offered
/// to be saved as: "Explorer 2 report 2026-12-15.pdf".
pub fn file_name(name: &str, dir: &Path) -> String {
    let day = started(dir).map(|t| t.format(" %Y-%m-%d").to_string());
    let name = crate::library::folder_name(name);
    format!("{name} report{}.pdf", day.unwrap_or_default())
}

/// The report on the Positions Test in the take folder `dir`.
pub fn positions_test(dir: &Path, about: &About) -> Result<Report, String> {
    let (title, parts) = with_session(dir, about.names, |s| {
        (title(s, dir, about), parts(s, about.names))
    })?;
    let report = |sheet: &Sheet| {
        Some(Report {
            missing: sheet.missing.iter().collect(),
            pdf: sheet.pdf(&format!("{} report", title.watch))?,
        })
    };
    let own = draw(&title, &parts, about.paper, &[]);
    let spare = system_fonts::covering_in_a_file(&own.missing);
    let with_spare = (!spare.is_empty())
        .then(|| report(&draw(&title, &parts, about.paper, &spare)))
        .flatten();
    // A font of this computer's that can't be put in the file leaves boxes.
    (with_spare.or_else(|| report(&own))).ok_or_else(|| "its fonts don't read".into())
}

/// `make` of the take in `dir`, read as `timegrapher session` reads it.
fn with_session<T>(
    dir: &Path,
    names: PositionNames,
    make: impl FnOnce(&Session) -> T,
) -> Result<T, String> {
    let options = Options {
        position_names: names,
        no_shape: true,
        no_cycles: true,
        ..Options::default()
    };
    let quiet = |_: crate::session_doc::Said| {};
    let take = crate::session_doc::Take::open(&[dir.to_path_buf()], &options, &quiet)?;
    let session = take.read(&options, serde_json::Value::Null, &quiet)?;
    Ok(make(&session))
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

/// The top of the page: the watch and the test.
struct Title {
    watch: String,
    /// Calibre, beat rate and lift angle, then the watch's printed fields.
    details: Vec<String>,
    /// "Positions Test at full wind · 15 December 2026, 9:19 pm".
    test: String,
}

/// A part of the page under its title.
enum Part {
    Averages(Box<Averages>),
    Chart(Vec<Bar>),
    Table(Table),
    Differences(Vec<[String; 2]>),
    Notes(String),
    AboutReadings(Vec<String>),
}

/// The three averages, and what is said under them.
#[derive(Debug)]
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
    let movement = [
        s.calibre.map(|c| format!("Calibre {c}")),
        text_report::beat_rate(s.bph, &readings),
        Some(s.lift_text()),
    ];
    let mut details = vec![movement
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")];
    let fields = about.watch.map_or(&[][..], |w| &w.fields);
    for label in PRINTED_FIELDS {
        let filled = |f: &&crate::library::Field| f.label == label && !f.value.trim().is_empty();
        let field = fields.iter().find(filled);
        details.extend(field.map(|f| format!("{label}: {}", f.value.trim())));
    }
    let run = readings
        .iter()
        .find_map(|r| Some(r.run.as_ref()?.text.as_str()));
    let wind = readings.first().and_then(|r| r.wind_h);
    let mut test = "Positions Test".to_string();
    if wind.is_some() || run.is_some() {
        test += &format!(" {}", crate::session_doc::wind_state(wind, run));
    }
    if let Some(t) = started(dir) {
        test += &t.format(" · %-d %B %Y, %-I:%M %P").to_string();
    }
    let watch = about.watch.map(|w| w.name.as_str()).or(s.watch);
    Title {
        watch: watch.unwrap_or("Unnamed Watch").to_string(),
        details,
        test,
    }
}

/// The readings the report is of: the one state of wind the text report
/// gives ([`crate::session::report_states`]), as it picks it.
fn shown(s: &Session) -> (Vec<Reading>, Vec<Position>) {
    let (shown, _) = crate::session::report_states(&s.readings);
    let readings: Vec<Reading> = shown.into_iter().cloned().collect();
    let (rows, _) = positions_over(s, &readings);
    (readings, rows)
}

fn parts(s: &Session, names: PositionNames) -> Vec<Part> {
    let (readings, rows) = shown(s);
    let (_, list) = positions_over(s, &readings);
    let figures = text_report::figures(&readings);
    let table = crate::stop::table::positions_figures(&figures, &rows, list);
    let name = |p: Position| p.words_in(names);
    let bars = (table.ix.positions.iter())
        .map(|v| Bar {
            name: name(v.position),
            rate: v.rate_s_per_day,
            pm: v.ses.rate,
        })
        .collect();
    let mut about: Vec<String> = s.report.test_note.iter().map(|n| n.to_string()).collect();
    about.extend(text_report::about(
        &readings,
        &table.ix,
        table.left_out,
        &name,
    ));
    let clocks = (s.report.findings.iter()).filter(|f| f.code == "clocks_differ");
    about.extend(clocks.map(|f| f.evidence.clone()));
    let mut parts = vec![
        Part::Averages(Box::new(averages_part(
            averages(&figures, &rows, list),
            &readings,
            &name,
        ))),
        Part::Chart(bars),
        Part::Table(Table {
            rows: table.ix.positions.iter().map(|v| row(v, &name)).collect(),
            left_out: unread_lines(s, |_| true),
        }),
    ];
    let differences = differences(&table, &name);
    if !differences.is_empty() {
        parts.push(Part::Differences(differences));
    }
    if let Some(n) = s.notes.map(str::trim).filter(|n| !n.is_empty()) {
        parts.push(Part::Notes(n.to_string()));
    }
    if !about.is_empty() {
        parts.push(Part::AboutReadings(about));
    }
    parts
}

fn averages_part(
    (of, measured): (crate::stop::table::ListFigures, usize),
    readings: &[Reading],
    name: &dyn Fn(Position) -> String,
) -> Averages {
    let one = |title: &str, o: OverStops, digits, signed, unit: &str| {
        let value = (o.mean).map(|v| true_minus(&figure(v, o.mean_se, digits, signed)));
        let pm = o.mean.and(o.mean_se).and_then(|se| pm_text(se, digits));
        // The degree sign stays with its figure.
        let (figure, after) = match (value, unit) {
            (None, _) => (NONE.to_string(), String::new()),
            (Some(v), "°") => (
                format!("{v}°"),
                pm.map_or_else(String::new, |p| format!("± {p}°")),
            ),
            (Some(v), u) => (v, pm.map_or_else(|| u.into(), |p| format!("± {p} {u}"))),
        };
        [title.to_string(), figure, after]
    };
    let said = |o: OverStops| mean_of_words(o.stops, measured, o.mean.is_some());
    let words = [
        ("average rate", said(of.rate)),
        ("average amplitude", said(of.amplitude)),
        ("average beat error", said(of.beat_error)),
    ];
    let same = words.iter().all(|w| w.1 == words[0].1) && of.rate.mean.is_some();
    let mut under = vec![if same {
        format!("Each average is {}.", words[0].1)
    } else {
        capital(&words.map(|(n, w)| format!("{n}: {w}")).join("; ")) + "."
    }];
    let clocks: Vec<(String, Option<ClockApplied>)> = readings
        .iter()
        .map(|r| (name(r.position), r.measurement.clock_applied))
        .collect();
    under.extend(clock_lines(&clocks));
    let uncorrected = clocks.iter().all(|c| c.1.is_none());
    Averages {
        figures: [
            one("Average Rate", of.rate, base_digits::RATE, true, "s/d"),
            one(
                "Average Amplitude",
                of.amplitude,
                base_digits::AMPLITUDE,
                false,
                "°",
            ),
            one(
                "Average Beat Error",
                of.beat_error,
                base_digits::BEAT_ERROR,
                false,
                "ms",
            ),
        ],
        beside_rate: uncorrected.then_some("Not corrected for the sound card's clock"),
        under,
    }
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// What corrects the rates for the sound card's clock, by position where
/// they differ (Norm 268 on #1866): averaging makes a rate's ± smaller and
/// leaves the clock's error whole. With none corrected, the rate itself says
/// so ([`Averages::beside_rate`]).
fn clock_lines(clocks: &[(String, Option<ClockApplied>)]) -> Vec<String> {
    let mut by_text: Vec<(String, Vec<&str>)> = Vec::new();
    for (name, clock) in clocks {
        let text = clock.map_or_else(
            || "The rate is not corrected for the sound card's clock.".to_string(),
            clock_text,
        );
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
    let from = match c.from {
        ClockFrom::Usb | ClockFrom::LogRatedByUsb => {
            "from the USB timing in the recording. The computer's own clock sets that timing, \
             and its error isn't known."
        }
        ClockFrom::Log => "measured against the computer's clock during the test.",
        ClockFrom::Correction | ClockFrom::LogRatedByCorrection => {
            "measured or entered outside this test. How well it is known isn't given here."
        }
    };
    format!("The rate is corrected by {added} s/d for the sound card's clock, {from}")
}

fn row(v: &PositionValue, name: &dyn Fn(Position) -> String) -> [String; 4] {
    let cell = |value: Option<f64>, se, digits, signed| {
        value.map_or_else(
            || NONE.to_string(),
            |x| true_minus(&figure_with_pm(x, se, digits, signed)),
        )
    };
    let degrees = v.amplitude_deg.map_or_else(
        || NONE.to_string(),
        |a| {
            let pm = v
                .ses
                .amplitude
                .and_then(|e| pm_text(e, base_digits::AMPLITUDE));
            let pm = pm.map_or_else(String::new, |p| format!(" ± {p}°"));
            format!("{}°{pm}", figure(a, None, base_digits::AMPLITUDE, false))
        },
    );
    [
        name(v.position),
        cell(v.rate_s_per_day, v.ses.rate, base_digits::RATE, true),
        degrees,
        cell(
            v.beat_error_ms,
            v.ses.beat_error,
            base_digits::BEAT_ERROR,
            false,
        ),
    ]
}

/// The rows under the table, each where the test gives it: vertical minus
/// horizontal only for one of all six.
fn differences(table: &PositionsFigures, name: &dyn Fn(Position) -> String) -> Vec<[String; 2]> {
    let ix = &table.ix;
    let text = |v: Option<f64>, digits, signed, unit: &str| {
        v.map(|v| format!("{}{unit}", true_minus(&figure(v, None, digits, signed))))
    };
    let largest = ix.beat_error_max.map(|m| {
        let pm = ix.beat_error_max_se();
        let figure = figure_with_pm(m.beat_error_ms, pm, base_digits::BEAT_ERROR, false);
        format!("{figure} ms in {}", name(m.position))
    });
    [
        (
            "Largest difference in rate between positions",
            text(ix.d_rate, base_digits::RATE, false, " s/d"),
        ),
        (
            "Vertical minus horizontal, rate",
            text(ix.dvh_rate, base_digits::RATE, true, " s/d"),
        ),
        (
            "Vertical minus horizontal, amplitude",
            text(ix.dvh_amplitude, base_digits::AMPLITUDE, true, "°"),
        ),
        ("Largest beat error", largest),
    ]
    .into_iter()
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
    pub const LINK: u32 = 0x0b62c4;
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
/// up from the bottom.
const SIDE: f32 = 56.0;
const TOP: f32 = 44.0;
const FOOTER: f32 = 56.0;

/// A line of body text and a row of the chart or a table.
const LINE: f32 = 18.0;
const ROW: f32 = 26.0;
/// The row where a test has more positions than the six, so that ten still
/// fit on one page.
const CLOSE_ROW: f32 = 20.0;

/// The page being filled, from the top down.
struct Layout<'a> {
    sheet: Sheet<'a>,
    /// Where the next thing goes, from the page's top.
    y: f32,
    /// How high a row of the chart or a table is.
    row: f32,
    /// The watch and the test, said again at the top of a further page.
    again: String,
}

impl Layout<'_> {
    fn right(&self) -> f32 {
        self.sheet.size().0 - SIDE
    }

    fn width(&self) -> f32 {
        self.right() - SIDE
    }

    /// A new page where `height` isn't left on this one; whether it began
    /// one.
    fn room(&mut self, height: f32) -> bool {
        let bottom = self.sheet.size().1 - FOOTER - 8.0;
        let full = self.y + height > bottom;
        if full {
            self.sheet.add_page();
            self.y = TOP;
            for line in self.sheet.wrapped(&self.again, self.width(), SMALL) {
                self.sheet.text((SIDE, self.y + LINE / 2.0), &line, SMALL);
                self.y += LINE;
            }
            self.y += LINE;
        }
        full
    }

    /// `text` over as many lines, and pages, as it takes.
    fn paragraph(&mut self, text: &str, style: Style) {
        let lines = self.sheet.wrapped(text, self.width(), style);
        for l in lines {
            self.room(LINE);
            self.sheet.text((SIDE, self.y + LINE / 2.0), &l, style);
            self.y += LINE;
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
fn draw<'a>(title: &Title, parts: &[Part], paper: Paper, spare: &'a [SystemFont]) -> Sheet<'a> {
    let rows = parts.iter().find_map(|p| match p {
        Part::Table(t) => Some(t.rows.len()),
        _ => None,
    });
    let positions = rows.unwrap_or(0);
    let mut l = Layout {
        sheet: Sheet::new(paper, spare),
        y: TOP,
        row: if positions > Position::ALL.len() {
            CLOSE_ROW
        } else {
            ROW
        },
        again: format!("{} · {}", title.watch, title.test),
    };
    draw_title(&mut l, title);
    for p in parts {
        match p {
            Part::Averages(a) => draw_averages(&mut l, a),
            Part::Chart(bars) => draw_chart(&mut l, bars),
            Part::Table(t) => draw_table(&mut l, t),
            Part::Differences(rows) => draw_differences(&mut l, rows),
            Part::Notes(n) => {
                l.heading("Notes", LINE);
                l.paragraph(n, BODY);
            }
            Part::AboutReadings(lines) => {
                l.heading("About the readings", LINE);
                for line in lines {
                    l.paragraph(line, SMALL);
                }
            }
        }
    }
    let lines = |p: &Part| matches!(p, Part::Chart(bars) if bars.iter().any(|b| b.pm.is_some()));
    draw_key(&mut l, parts.iter().any(lines));
    draw_footers(&mut l.sheet);
    l.sheet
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
    l.paragraph(&t.test, BODY);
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

/// The most bars drawn as one piece: more go on in the next, on the same
/// scale, so a long list is never cut off at the foot of a page.
const BARS: usize = 20;

fn draw_chart(l: &mut Layout, bars: &[Bar]) {
    let pm = |b: &Bar| b.pm.unwrap_or(0.0);
    let ends = bars
        .iter()
        .filter_map(|b| Some([b.rate? - pm(b), b.rate? + pm(b)]));
    let values: Vec<f64> = ends.flatten().chain([0.0]).collect();
    let axis = position_line::value_axis(crate::steadiness::SeriesKind::Rate, &values);
    let axis = axis.expect("0 is a value");
    for (i, piece) in bars.chunks(BARS).enumerate() {
        let height = l.row * piece.len() as f32 + 22.0;
        if i == 0 {
            l.heading("Rate in each position", height);
        } else {
            l.room(height);
        }
        draw_bars(l, piece, axis);
    }
}

fn draw_bars(l: &mut Layout, bars: &[Bar], [lo, hi, step]: [f64; 3]) {
    let (left, right) = (SIDE + 112.0, l.right() - 96.0);
    let at = |v: f64| left + ((v - lo) / (hi - lo)) as f32 * (right - left);
    let (top, foot) = (l.y, l.y + l.row * bars.len() as f32);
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
        let y = top + l.row * (i as f32 + 0.5);
        l.sheet.text((SIDE, y), &b.name, BODY);
        let Some(rate) = b.rate else {
            l.sheet.text_right((l.right(), y), NONE, BODY);
            continue;
        };
        let fill = if rate >= 0.0 {
            colour::GAINS
        } else {
            colour::LOSES
        };
        let (from, to) = (at(rate.min(0.0)), at(rate.max(0.0)));
        l.sheet.block([from, y - 7.5, to - from, 15.0], fill);
        let text = position_line::screen(crate::steadiness::SeriesKind::Rate, rate);
        l.sheet.text_right((l.right(), y), &text, BODY);
    }
    let zero = at(0.0);
    l.sheet
        .line((zero, top), (zero, foot + 4.0), 1.4, colour::ZERO);
    for (i, b) in bars.iter().enumerate() {
        let y = top + l.row * (i as f32 + 0.5);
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

fn draw_table(l: &mut Layout, t: &Table) {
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
    let head = ["Position", "Rate (s/d)", "Amplitude", "Beat Error (ms)"];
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

/// What the signs mean, and what read the figures; the lines on the chart's
/// bars too where it has any (`lines`).
fn draw_key(l: &mut Layout, lines: bool) {
    l.room(10.0 + 2.0 * LINE);
    l.y += 10.0;
    let drawn = match lines {
        true => ", drawn as the black line on each bar",
        false => "",
    };
    let signs = format!(
        "s/d is seconds a day: + gains, − loses. ± is the uncertainty of the figure before \
         it{drawn}."
    );
    l.paragraph(&signs, SMALL);
    l.paragraph(&format!("Read by {}.", text_report::software()), SMALL);
}

fn draw_footers(sheet: &mut Sheet) {
    const SITE: &str = "opentimegrapher.org";
    let (w, h) = sheet.size();
    let pages = sheet.pages();
    for n in 0..pages {
        sheet.go_to(n);
        let y = h - FOOTER;
        sheet.line((SIDE, y), (w - SIDE, y), 1.0, colour::RULE);
        let y = y + 18.0;
        let made = "Made with Open Timegrapher · ";
        sheet.text((SIDE, y), made, FOOT);
        let x = SIDE + sheet.width(made, FOOT);
        let blue = style(FOOT.px, colour::LINK);
        sheet.link((x, y), SITE, &format!("https://{SITE}"), blue);
        let page = format!("Page {} of {pages}", n + 1);
        sheet.text_right((w - SIDE, y), &page, FOOT);
    }
}

#[cfg(test)]
#[path = "watch_report_tests.rs"]
mod tests;
