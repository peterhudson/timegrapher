//! The Positions Test, Dynamic Poise and Power Reserve tables as text a
//! spreadsheet or a shop system takes (#2851): the one writer the app's Save as CSV… and
//! Copy, `timegrapher session` and the MCP server all emit. Lines about
//! the watch and the test, the table the pane shows with each figure's
//! standard error in a column of its own, the summary rows and the notes
//! under it, then in a 24 hour half the full-wind test against it.
//!
//! Fields are split by `sep` (a comma for a CSV file, a tab for the
//! clipboard) and quoted by [`crate::csv::field`]. Figures are at their
//! place ([`base_digits`], #1470) with a plain minus sign, and a figure
//! not read is an empty cell. A file is written with a byte-order mark
//! ([`file_text`]) so a spreadsheet reads it as UTF-8; the clipboard's
//! text has none.

use crate::be_angle;
use crate::csv;
use crate::figure_text::{base_digits, fixed_text, pm_text};
use crate::poise;
use crate::power_reserve::{warmth, Results};
use crate::session::{self, Position, PositionValue, Reading, SourcedFigures};
use crate::stop::table::PositionsFigures;
use crate::temperature::{self, Given};
use crate::text_report::{self, Earlier};

/// The file names `timegrapher session` writes the tables to, beside the
/// plain-text reports ([`text_report::POSITIONS_FILE`]).
pub const POSITIONS_FILE: &str = "positions-report.csv";
pub const POISE_FILE: &str = "poise-report.csv";
pub const POWER_RESERVE_FILE: &str = "power-reserve-report.csv";

/// The byte-order mark a CSV file opens with: without it, Excel on
/// Windows reads the file in the system's code page and garbles `°` and
/// any accented watch name.
pub const BOM: &str = "\u{feff}";

/// `text` as a CSV file holds it: [`BOM`] first. The clipboard takes
/// `text` as it is.
pub fn file_text(text: &str) -> String {
    format!("{BOM}{text}")
}

/// What the lines above the table say of the watch and the test. The
/// watch, calibre, beat rate and lift lines are always written, empty
/// where not known; the rest only when given.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Head {
    pub watch: String,
    pub calibre: String,
    /// The beat rate set or found. On Auto off every standard rate the
    /// Beat Rate line gives the first reading's rate heard instead, in
    /// the text report's words
    /// ([`crate::set_rate::test_off_standard_text`]).
    pub bph: Option<u32>,
    pub lift_angle_deg: Option<f64>,
    /// When the test began, `2026-10-08T21:04:05.123Z`.
    pub began_utc: Option<String>,
    /// In a 24 hour half: when the full-wind test began, and the hours
    /// since then.
    pub full_wind: Option<(String, f64)>,
    pub settle_s: Option<f64>,
    pub measure_s: Option<f64>,
    /// How the rows and the notes name the positions (#1994).
    pub names: crate::position_names::PositionNames,
    /// Why each position with no figures has none, as the text report's
    /// [`text_report::Header::unread`].
    pub unread: Vec<String>,
    /// The temperature of the one take the test is ([`crate::temperature`]),
    /// for readings that don't say their own.
    pub temperature: Given,
}

/// The lines about the watch and the test, one `name sep value` each.
/// The beat rate heard is read from `readings`.
pub fn head(h: &Head, readings: &[Reading], sep: char) -> String {
    let mut out = String::new();
    let mut add = |k: &str, v: String| out += &line(&[k.into(), v], sep);
    add("Watch", h.watch.trim().to_string());
    add("Calibre", h.calibre.clone());
    add(
        "Beat Rate (bph)",
        crate::set_rate::test_off_standard_text(readings)
            .or_else(|| h.bph.map(|b| b.to_string()))
            .unwrap_or_default(),
    );
    add(
        "Lift Angle (°)",
        h.lift_angle_deg
            .map_or_else(String::new, |l| fixed_text(l, base_digits::AMPLITUDE)),
    );
    if let Some(b) = &h.began_utc {
        add("Test Began (UTC)", b.clone());
    }
    if let Some((began, hours)) = &h.full_wind {
        add("Full-Wind Test Began (UTC)", began.clone());
        add("Hours After Full Wind", format!("{hours:.1}"));
    }
    if let Some(s) = h.settle_s {
        add("Settling (s)", fixed_text(s, 0));
    }
    if let Some(s) = h.measure_s {
        add("Measured (s)", fixed_text(s, 0));
    }
    out
}

/// One line of `cells`, each quoted by [`csv::field`], split by `sep`.
pub fn line(cells: &[String], sep: char) -> String {
    let mut l = cells
        .iter()
        .map(|c| csv::field(c, sep))
        .collect::<Vec<_>>()
        .join(&sep.to_string());
    l.push('\n');
    l
}

/// A Power Reserve run ([`Results`]) of `watch`: the run, then after a
/// blank line its hours, with a last column of their temperature where any
/// was logged (#739).
pub fn power_reserve(r: &Results, watch: &str, sep: char) -> String {
    let mut out = String::new();
    let line = |cells: &[String]| line(cells, sep);
    out += &line(&["Watch".into(), watch.into()]);
    if !r.started_utc.is_empty() {
        out += &line(&["Started (UTC)".into(), r.started_utc.clone()]);
    }
    out += &line(&["Position".into(), r.position.clone()]);
    out += &line(&[r.run_label(), r.run_words()]);
    out += &line(&["Ended".into(), r.ending_text()]);
    if let Some(w) = r.source.text() {
        out += &line(&["Read from".into(), w.into()]);
    }
    if let Some(w) = r.hours_words() {
        out += &line(&["Hours".into(), w]);
    }
    out += "\n";
    let warm = warmth::logged(&r.hours);
    let mut heads = vec![
        "Hour".into(),
        "Length (s)".into(),
        "Rate (s/d)".into(),
        "Amplitude (deg)".into(),
        "Beat error (ms)".into(),
        "Beat error from".into(),
        format!("{} (deg)", be_angle::NAME),
        "Read (s)".into(),
    ];
    heads.extend(warm.then(|| "Temperature (°C)".into()));
    out += &line(&heads);
    // Core's figure rule, plain: no plus, an ASCII minus, never "-0".
    let num = |v: Option<f64>, d: usize| v.map_or_else(String::new, |x| fixed_text(x, d));
    for h in &r.hours {
        let mut cells = vec![
            // Where its row starts: whole, or a round's own (#4637).
            h.start_s
                .map_or_else(|| h.hour.to_string(), |s| fixed_text(s / 3600.0, 2)),
            fixed_text(h.span_s, 0),
            num(h.rate_s_per_day, base_digits::RATE),
            num(h.amplitude_deg, base_digits::AMPLITUDE),
            num(h.beat_error_ms.map(f64::abs), base_digits::BEAT_ERROR),
            // Empty when none is recorded, as for a figure not measured.
            h.beat_error_source
                .map_or_else(String::new, |s| s.to_string()),
            h.be_angle().map_or_else(String::new, |a| a.number()),
            // Empty where its share is a dash.
            num(h.read_share().map(|_| h.read_s), 0),
        ];
        cells.extend(warm.then(|| num(h.temperature_c, 1)));
        out += &line(&cells);
    }
    if let Some(n) = crate::power_reserve::estimate_note(&r.hours) {
        out += "\n";
        out += &line(&[n.into()]);
    }
    out
}

/// The positions of `figures` in the order they first come: a table's
/// rows, top to bottom.
pub fn order_of(figures: &[SourcedFigures]) -> Vec<Position> {
    let mut out: Vec<Position> = Vec::new();
    for f in figures {
        if !out.contains(&f.0) {
            out.push(f.0);
        }
    }
    out
}

/// The Positions Test: the [`head`], then after a blank line the table
/// of `figures` with a row for each position of `order` read (repeat
/// readings of a position averaged, core
/// [`session::sourced_indices_over`]), Average, Largest Difference, the
/// vertical less horizontal figures and the notes: the largest beat
/// error, each condition `readings` found in the sound and the Beat
/// Error average's note. Where a temperature was given, a last column has
/// each position's and a note says where it came from (#739). Then, with `earlier`, the full-wind test against
/// it ([`comparison`]).
pub fn positions(
    h: &Head,
    figures: &[SourcedFigures],
    readings: &[Reading],
    earlier: Option<Earlier>,
    order: &[Position],
    sep: char,
) -> String {
    positions_listed(h, figures, readings, earlier, (order, &Position::ALL), sep)
}

/// [`positions`] for a test of `list`: the six, or another list's stops
/// (#3062, step A1b), whose figures and largest difference row's name are
/// [`crate::stop::table::positions_figures`]'s, as the pane shows them.
pub fn positions_listed(
    h: &Head,
    figures: &[SourcedFigures],
    readings: &[Reading],
    earlier: Option<Earlier>,
    (order, list): (&[Position], &[Position]),
    sep: char,
) -> String {
    let mut out = head(h, readings, sep);
    out.push('\n');
    let pf = crate::stop::table::positions_figures(figures, order, list);
    let label = |p: Position| p.label_in(h.names);
    let own: Vec<_> = (readings.iter())
        .map(|r| r.temperature.or_else(|| h.temperature.at(r.position)))
        .collect();
    let warmth = temperature::over(&own).map(|t| t.line());
    let at = |p: Position| {
        let of = readings.iter().zip(&own).filter(|(r, _)| r.position == p);
        temperature::over(&of.map(|(_, t)| *t).collect::<Vec<_>>())
            .map_or_else(String::new, |t| t.figures())
    };
    let warm: Option<&dyn Fn(Position) -> String> = warmth.is_some().then_some(&at);
    out += &table(&pf, &label, warm, sep);
    let ix = pf.ix;
    let blank = String::new;
    let mut largest = vec![
        pf.largest_label,
        num(ix.d_rate, base_digits::RATE),
        blank(),
        blank(),
        num(ix.d_amplitude, base_digits::AMPLITUDE),
        blank(),
        num(ix.d_beat_error, base_digits::BEAT_ERROR),
        blank(),
    ];
    largest.extend(warm.map(|_| blank()));
    out += &line(&largest, sep);
    out.push('\n');
    let dvh = [
        ("rate (s/d)", ix.dvh_rate, base_digits::RATE),
        ("amplitude (°)", ix.dvh_amplitude, base_digits::AMPLITUDE),
    ];
    for (of, v, digits) in dvh.into_iter().filter(|_| pf.six) {
        out += &line(
            &[format!("Vertical less horizontal {of}"), num(v, digits)],
            sep,
        );
    }
    let notes = ix.beat_error_max_sentence(h.names).into_iter().chain(
        readings
            .iter()
            .flat_map(|r| text_report::conditions(&label(r.position), r.bph_set, &r.measurement)),
    );
    let run = crate::take::run_note(readings).map(String::from);
    let left_out = pf.left_out.map(String::from);
    let estimate = text_report::estimate_note(readings).map(String::from);
    for n in notes
        .chain(h.unread.iter().cloned())
        .chain(ix.beat_error_note(label))
        .chain(estimate)
        .chain(left_out)
        .chain(run)
        .chain(warmth)
    {
        out += &line(&[n], sep);
    }
    if let Some(c) = earlier.and_then(|e| comparison(e, (figures, list), h.names, sep)) {
        out.push('\n');
        out += &c;
    }
    out
}

/// The Dynamic Poise test: the [`head`], then after a blank line the
/// table of the upright stops in `order` with the same columns as the
/// Positions Test's and an Average row, each stop named by the hour
/// ([`Position::label`]), then core's words on the fit
/// ([`poise::shown_fit`]) once there is one, its hours named as `h.names`
/// names them (#2940), then the notes: each condition `readings` found in
/// the sound first, as in [`positions`]' (#4580).
pub fn poise(h: &Head, readings: &[Reading], order: &[Position], sep: char) -> String {
    let mut out = head(h, readings, sep);
    out.push('\n');
    let figures = text_report::figures(readings);
    let ix = session::sourced_indices_over(None, &figures, order);
    let pf = PositionsFigures::of(ix);
    let label = |p: Position| p.poise_label_in(h.names);
    out += &table(&pf, &label, None, sep);
    if let Some(f) = poise::shown_fit(readings.iter().map(|r| (r.position, &r.measurement))) {
        out.push('\n');
        out += &line(&[h.names.poise_text(&f.text)], sep);
    }
    let conditions = readings
        .iter()
        .flat_map(|r| text_report::conditions(&label(r.position), r.bph_set, &r.measurement));
    let estimate = text_report::estimate_note(readings).map(String::from);
    let run = crate::take::run_note(readings).map(String::from);
    for n in conditions
        .chain(h.unread.iter().cloned())
        .chain(estimate)
        .chain(run)
    {
        out += &line(&[n], sep);
    }
    out
}

/// A whole-sphere Positions Test (#3064): the [`head`], then after a blank
/// line its figures over the sphere and a row for each position, as its pane
/// shows them, with the columns of [`positions`], then `notes`.
pub fn sphere(h: &Head, t: &crate::sphere::SphereTable, notes: &[String], sep: char) -> String {
    let mut out = head(h, &[], sep);
    out.push('\n');
    out += &line(&HEADS.map(String::from), sep);
    let blank = String::new;
    for (name, [rate, from, amplitude]) in t.summary() {
        let cells = [
            name.into(),
            num(rate, base_digits::RATE),
            blank(),
            num(from, base_digits::RATE),
            num(amplitude, base_digits::AMPLITUDE),
            blank(),
            blank(),
            blank(),
        ];
        out += &line(&cells, sep);
    }
    for r in &t.rows {
        let name = r.position.label_in(h.names);
        out += &line(&figure_cells(name, r.figures, r.from_average), sep);
    }
    out.push('\n');
    for n in t.lines().into_iter().chain(notes.iter().cloned()) {
        out += &line(&[n], sep);
    }
    out
}

/// A table's columns, without a temperature's.
const HEADS: [&str; 8] = [
    "Position",
    "Rate (s/d)",
    "Rate Standard Error (s/d)",
    "From Average (s/d)",
    "Amplitude (°)",
    "Amplitude Standard Error (°)",
    "Beat Error (ms)",
    "Beat Error Standard Error (ms)",
];

/// The table's head, a row for each position and the Average row
/// ([`crate::stop::table::average_row`], #3598), with each position's
/// temperature last where `warm` gives them.
fn table(
    pf: &PositionsFigures,
    name: &dyn Fn(Position) -> String,
    warm: Option<&dyn Fn(Position) -> String>,
    sep: char,
) -> String {
    let mut heads = HEADS.map(String::from).to_vec();
    heads.extend(warm.map(|_| "Temperature (°C)".to_string()));
    let mut out = line(&heads, sep);
    let averages = pf.average_row();
    for v in &pf.ix.positions {
        let mut cells = row(v, averages.and_then(|a| a[0]), name);
        cells.extend(warm.map(|t| t(v.position)));
        out += &line(&cells, sep);
    }
    let Some([rate, amplitude, beat_error]) = averages else {
        return out;
    };
    let blank = String::new;
    let mut average = vec![
        crate::poise_picture::AVERAGE.into(),
        num(rate, base_digits::RATE),
        blank(),
        blank(),
        num(amplitude, base_digits::AMPLITUDE),
        blank(),
        num(beat_error, base_digits::BEAT_ERROR),
        blank(),
    ];
    average.extend(warm.map(|_| blank()));
    out += &line(&average, sep);
    out
}

/// One position's row: each figure, then its standard error
/// ([`se_cell`]); From Average after the rate's, with none.
fn row(v: &PositionValue, mean: Option<f64>, name: &dyn Fn(Position) -> String) -> Vec<String> {
    let from = v.rate_s_per_day.zip(mean).map(|(x, m)| x - m);
    let figures = (
        v.position,
        v.rate_s_per_day,
        v.amplitude_deg,
        v.beat_error_ms,
        v.beat_error_source,
        v.ses,
    );
    figure_cells(name(v.position), Some(figures), from)
}

/// A position's cells under [`HEADS`], empty with no `figures`.
fn figure_cells(name: String, figures: Option<SourcedFigures>, from: Option<f64>) -> Vec<String> {
    let (r, a, b) = (
        base_digits::RATE,
        base_digits::AMPLITUDE,
        base_digits::BEAT_ERROR,
    );
    let (rate, amplitude, beat_error, ses) = figures.map_or(
        (None, None, None, session::FigureSes::NONE),
        |(_, rate, amplitude, beat_error, _, ses)| (rate, amplitude, beat_error, ses),
    );
    vec![
        name,
        num(rate, r),
        se_cell(rate, ses.rate, r),
        num(from, r),
        num(amplitude, a),
        se_cell(amplitude, ses.amplitude, a),
        num(beat_error, b),
        se_cell(beat_error, ses.beat_error, b),
    ]
}

/// A figure's standard error cell: the text a table writes after its
/// "±" (core [`pm_text`], at the figure's place, rounded up; Norm on
/// #2851), empty where the figure or its ± is not given. Never `0`.
pub fn se_cell(figure: Option<f64>, se: Option<f64>, digits: usize) -> String {
    figure
        .filter(|x| x.is_finite())
        .and(se)
        .and_then(|s| pm_text(s, digits))
        .unwrap_or_default()
}

/// The 24 hour half set against the full-wind test (core
/// [`session::comparison`]): a head, each position's rate and amplitude
/// at full wind and now and the change, then Im, Ie and any note on the
/// amplitudes. Im and Ie only where both were of the six
/// ([`session::Comparison::six`]). None when the two share no position.
pub fn comparison(
    e: Earlier,
    (later, list): (&[SourcedFigures], &[Position]),
    names: crate::position_names::PositionNames,
    sep: char,
) -> Option<String> {
    let c = session::comparison(e.figures, e.hours.hours, later, e.lifts, [e.picked, list])?;
    let h = format!("{:.1} h", c.hours);
    let mut out = line(
        &[
            "Position".to_string(),
            "Rate at Full Wind (s/d)".into(),
            format!("Rate at {h} (s/d)"),
            "Rate Change (s/d)".into(),
            "Amplitude at Full Wind (°)".into(),
            format!("Amplitude at {h} (°)"),
            "Amplitude Change (°)".into(),
        ],
        sep,
    );
    for (p, v) in &c.rows {
        let mut cells = vec![p.label_in(names)];
        for (i, x) in v.iter().enumerate() {
            let d = if i < 3 {
                base_digits::RATE
            } else {
                base_digits::AMPLITUDE
            };
            cells.push(num(*x, d));
        }
        out += &line(&cells, sep);
    }
    if c.six {
        out.push('\n');
        for (name, v) in [(session::IM_NAME, c.im), (session::IE_NAME, c.ie)] {
            out += &line(&[format!("{name}, s/d"), num(v, base_digits::RATE)], sep);
        }
    }
    if let Some(n) = c.amplitude_note(e.hours) {
        out += &line(&[n], sep);
    }
    Some(out)
}

/// A figure at `digits` decimals with a plain minus, or an empty cell.
fn num(v: Option<f64>, digits: usize) -> String {
    v.map_or_else(String::new, |x| fixed_text(x, digits))
}

#[cfg(test)]
#[path = "csv_report_tests.rs"]
mod tests;
