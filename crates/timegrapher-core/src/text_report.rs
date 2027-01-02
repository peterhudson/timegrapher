//! The plain-text reports a test can be saved as: the Positions Test's
//! six positions (#1508) and the Dynamic Poise test's eight upright stops
//! (#1509). Text only: no PDF, no logos, no formatting options. Each is
//! written once here, from core's own figures, and the app, the CLI and
//! the MCP server all emit this text.
//!
//! A report is a few heading lines about the watch and the test, the
//! table in the pane's order with its summary rows, then the facts under
//! it. Figures keep the ASCII minus, as text for a file does
//! ([`crate::figure_text::true_minus`]); the rest is UTF-8 (±, °, α). A
//! missing figure is a dash, and a missing fact's line is left out.
//! Sentences wrap at [`WIDTH`] columns, never inside a figure.

use crate::figure_text::{base_digits, fixed_text, grouped, signed_text};
use crate::measure::Caveat;
use crate::poise;
use crate::position_names::PositionNames;
use crate::reading_text::WindHours;
use crate::session::{self, Measurement, Position, Reading, SourcedFigures, StateIndices};
use crate::stop::table::PositionsFigures;

/// The column the sentences wrap at (Hugh, 2026-11-14): a text file reads
/// in any editor and in an email at this width.
pub const WIDTH: usize = 72;

/// The file names `timegrapher session` writes the reports to, beside
/// `report.html`.
pub const POSITIONS_FILE: &str = "positions-report.txt";
pub const POISE_FILE: &str = "poise-report.txt";

/// A figure missing from a table.
const MISSING: &str = "-";

/// Two spaces between columns.
const GAP: &str = "  ";

/// What a report says of the watch and the test above its table. Every
/// field is left out when not known; nothing is filled in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    pub watch: Option<String>,
    /// When the take began, in its recording computer's time
    /// ([`take_date`]).
    pub date: Option<String>,
    pub calibre: Option<String>,
    /// The beat rate set or found. On Auto off every standard rate the
    /// Beat Rate line gives the first reading's rate heard instead
    /// ([`crate::set_rate::test_off_standard_text`]).
    pub bph: Option<u32>,
    pub lift_angle_deg: Option<f64>,
    pub settle_s: Option<f64>,
    pub measure_s: Option<f64>,
    /// The names the report gives positions (#1994): the app's choice, or
    /// `--position-names`.
    pub names: PositionNames,
    /// Why each position with no figures has none, a line each, for the
    /// notes: positions left out ([`left_out_line`]), and what `readings`
    /// don't say of an opened test's.
    pub unread: Vec<String>,
}

/// Why a position, named `label`, was left out: `why` is core's reason
/// ([`crate::take::NoReading`]). The one line for it under every table and
/// in every file (#4514, #4323).
pub fn left_out_line(label: &str, why: &str) -> String {
    format!("{label}: {why}")
}

/// An earlier test the report's readings are set against: the full-wind
/// test's figures, and how many hours after it this one was read, with
/// the decimals they are known to.
#[derive(Debug, Clone, Copy)]
pub struct Earlier<'a> {
    pub figures: &'a [SourcedFigures],
    pub hours: WindHours,
    /// The lift angles the two were read at, full wind first, as
    /// [`session::comparison`] takes them.
    pub lifts: [Option<f64>; 2],
    /// The positions it was of, read or not.
    pub picked: &'a [Position],
}

/// When a take began, as its folder's name records it (the app and
/// `timegrapher record` name a take by its start,
/// [`crate::library::TAKE_NAME_TIME`]): "2026-11-13 19:17". None for a
/// folder not so named.
pub fn take_date(folder_name: &str) -> Option<String> {
    crate::library::named_start(folder_name).map(|s| s.replace('T', " "))
}

/// The software line: "Open Timegrapher 1.0.1, engine 3fa2b9c1", the build
/// and the core source that read the figures ([`crate::library::engine`]).
pub fn software() -> String {
    let (version, source) = crate::library::engine();
    format!("Open Timegrapher {version}, engine {source}")
}

/// Each reading's figures, as core reads them: what the tables average.
pub fn figures(readings: &[Reading]) -> Vec<SourcedFigures> {
    readings
        .iter()
        .map(|r| session::sourced(r.position, &r.measurement))
        .collect()
}

/// The Positions Test report: the heading, the six positions in the
/// test's order ([`Position::ALL`]) with their rate, rate less the
/// average, amplitude and beat error, then Average, Largest Difference,
/// vertical less horizontal, the comparison with the full-wind test when
/// `earlier` gives one, and the conditions found in the sound.
pub fn positions(header: &Header, readings: &[Reading], earlier: Option<Earlier>) -> String {
    positions_in(header, readings, earlier, &Position::ALL)
}

/// [`positions`] with the six rows in `order`, the order of the table the
/// report is of (an opened take's, in the card's order, #1705). `order`
/// holds the six; the figures under the rows don't depend on it, save
/// that of two positions with exactly the same largest beat error the
/// first in `order` is named ([`session::largest_beat_error`]).
pub fn positions_in(
    header: &Header,
    readings: &[Reading],
    earlier: Option<Earlier>,
    order: &[Position],
) -> String {
    positions_listed(
        header,
        &figures(readings),
        earlier,
        (order, &Position::ALL),
        readings,
    )
}

/// [`positions_in`] from each position's figures, as a saved test keeps
/// them (an opened 24 hour half, #1706), the rows in `order` for a test
/// of `list`: the six, or another list's stops (#3062, step A1b), whose
/// figures and largest difference row's name are
/// [`crate::stop::table::positions_figures`]'s, as the pane shows them.
/// `readings` give the notes the conditions found in the sound; a saved
/// test has none, so its notes say only how the beat error was given.
pub fn positions_listed(
    header: &Header,
    figures: &[SourcedFigures],
    earlier: Option<Earlier>,
    (order, list): (&[Position], &[Position]),
    readings: &[Reading],
) -> String {
    let mut out = heading_of("Positions Test", header, readings);
    let pf = crate::stop::table::positions_figures(figures, order, list);
    let name = |p: Position| p.label_in(header.names);
    let mut rows = table_rows(&pf, "From Average", &name);
    let averages = mean_row(crate::poise_picture::AVERAGE, &pf);
    let summary = 1 + usize::from(averages.is_some());
    rows.extend(averages);
    let ix = pf.ix;
    rows.push(vec![
        pf.largest_label,
        plain(ix.d_rate, base_digits::RATE),
        String::new(),
        plain(ix.d_amplitude, base_digits::AMPLITUDE),
        plain(ix.d_beat_error, base_digits::BEAT_ERROR),
    ]);
    out += &table(&rows, 2, summary);
    out.push('\n');
    let mut lines = Vec::new();
    if pf.six {
        lines.push((
            "Vertical less horizontal rate",
            unit(signed(ix.dvh_rate, base_digits::RATE), " s/d"),
        ));
        lines.push((
            "Vertical less horizontal amplitude",
            unit(signed(ix.dvh_amplitude, base_digits::AMPLITUDE), "°"),
        ));
    }
    lines.push(("Largest beat error", largest_beat_error(&ix, header.names)));
    out += &facts(&lines);
    if let Some(e) = earlier {
        out += &comparison(e, (figures, list), &name);
    }
    out += &notes((readings, &header.unread), &ix, pf.left_out, &name);
    out
}

/// The report of a whole-sphere Positions Test (#3064): the heading, its
/// figures over the sphere, a row for each position as its pane lists them,
/// with the columns of [`positions`], then `notes`.
pub fn sphere(header: &Header, t: &crate::sphere::SphereTable, notes: &[String]) -> String {
    let mut out = heading_of("Positions Test over the Whole Sphere", header, &[]);
    let summary = t.summary().map(|(name, [rate, from, amplitude])| {
        // A difference has no sign; an average over the positions has.
        let sign = name != crate::sphere::table::LARGEST_DIFFERENCE;
        vec![
            name.into(),
            if sign { signed } else { plain }(rate, base_digits::RATE),
            from.map_or_else(String::new, |v| signed(Some(v), base_digits::RATE)),
            amplitude.map_or_else(String::new, |v| plain(Some(v), base_digits::AMPLITUDE)),
            String::new(),
        ]
    });
    let rows = (t.rows.iter())
        .map(|r| figure_cells(r.position.label_in(header.names), r.figures, r.from_average));
    let rows: Vec<_> = heads("From Average")
        .into_iter()
        .chain(summary)
        .chain(rows)
        .collect();
    out += &table(&rows, 2, t.rows.len());
    out += &listed(&[t.lines(), notes.to_vec()].concat());
    out
}

/// The Dynamic Poise report: the heading, the eight upright stops in the
/// pane's order ([`Position::UPRIGHT`]) with the same columns as the
/// Positions Test's table and an Average row, each stop named as the
/// pane names it ([`Position::label`], "Crown Down (9H)", Hugh on #2128),
/// then core's full sentence on
/// the once-round wave and the heavy spot ([`poise::PoiseFit::sentence`])
/// with its caveats, and the conditions found in the sound. No picture.
pub fn poise(header: &Header, readings: &[Reading]) -> String {
    let mut out = heading_of("Dynamic Poise Test", header, readings);
    let figures = figures(readings);
    let ix = session::sourced_indices_over(None, &figures, &Position::UPRIGHT);
    let name = |p: Position| p.poise_label_in(header.names);
    let pf = PositionsFigures::of(ix);
    let mut rows = table_rows(&pf, "From Average", &name);
    let averages = mean_row(crate::poise_picture::AVERAGE, &pf);
    let summary = usize::from(averages.is_some());
    rows.extend(averages);
    let ix = pf.ix;
    out += &table(&rows, 2, summary);
    out.push('\n');
    let fit = poise::shown_fit(readings.iter().map(|r| (r.position, &r.measurement)));
    // With five angles or more and no fit, the gap the test leaves round
    // the dial (Hugh 171 on #3062); with fewer, how a test fits, as before.
    let unfitted = || {
        if poise::reading_angles(readings) >= poise::MIN_SHOWN {
            poise::reading_unfitted_text(readings, true)
        } else {
            poise::pending_text()
        }
    };
    let words = fit.map_or_else(
        || format!("{}.", unfitted()),
        |f| header.names.poise_text(&f.sentence()),
    );
    out += &wrap(&words, "");
    out += &notes((readings, &header.unread), &ix, None, &name);
    out
}

/// The heading: the test's name, then the watch and how it was read, a
/// line each, with the names lined up.
fn heading_of(title: &str, h: &Header, readings: &[Reading]) -> String {
    let mut lines: Vec<(&str, String)> = Vec::new();
    let mut add = |k, v: Option<String>| {
        if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
            lines.push((k, v.trim().to_string()));
        }
    };
    add("Watch", h.watch.clone());
    add("Date", h.date.clone());
    add("Calibre", h.calibre.clone());
    add("Beat Rate", beat_rate(h.bph, readings));
    add(
        "Lift Angle",
        h.lift_angle_deg
            .map(|l| format!("{}°", fixed_text(l, base_digits::AMPLITUDE))),
    );
    add("Settling", h.settle_s.map(each));
    add("Measured", h.measure_s.map(each));
    add("Software", Some(software()));
    let mut out = format!("{title}\n\n");
    out += &facts(&lines);
    out.push('\n');
    out
}

/// A test's beat rate as its reports head it: the one set or found, `bph`,
/// or on Auto off every standard rate the one heard ([`Header::bph`]).
pub(crate) fn beat_rate(bph: Option<u32>, readings: &[Reading]) -> Option<String> {
    crate::set_rate::test_off_standard_text(readings)
        .or_else(|| bph.map(|b| format!("{} bph", grouped(u64::from(b)))))
}

/// The largest beat error with its ± and the position it was read in
/// (core [`StateIndices::beat_error_max_words`], #2364, #2893); a dash
/// when there is none.
fn largest_beat_error(ix: &StateIndices, names: PositionNames) -> String {
    ix.beat_error_max_words(names)
        .unwrap_or_else(|| MISSING.to_string())
}

/// Seconds in each position, "20 s in each position".
fn each(s: f64) -> String {
    format!("{} s in each position", fixed_text(s, 0))
}

/// Name and value lines with the values lined up.
fn facts<S: AsRef<str>>(lines: &[(&str, S)]) -> String {
    let w = lines
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(0);
    lines
        .iter()
        .map(|(k, v)| {
            let pad = w - k.chars().count();
            format!("{k}{}{GAP}{}\n", " ".repeat(pad), v.as_ref())
        })
        .collect()
}

/// The header rows and a row for each position measured.
/// `name` names each position.
fn table_rows(
    pf: &PositionsFigures,
    from: &str,
    name: &dyn Fn(Position) -> String,
) -> Vec<Vec<String>> {
    let mut rows = heads(from);
    let mean = pf.average_row().and_then(|a| a[0]);
    for v in &pf.ix.positions {
        let figures = (
            v.position,
            v.rate_s_per_day,
            v.amplitude_deg,
            v.beat_error_ms,
            v.beat_error_source,
            v.ses,
        );
        let from = v.rate_s_per_day.zip(mean).map(|(r, m)| r - m);
        rows.push(figure_cells(name(v.position), Some(figures), from));
    }
    rows
}

/// A table's two header rows.
fn heads(from: &str) -> Vec<Vec<String>> {
    let names = ["Position", "Rate", from, "Amplitude", "Beat Error"];
    let units = ["", "s/d", "s/d", "°", "ms"];
    [names, units].map(|r| r.map(String::from).to_vec()).into()
}

/// A position's cells under [`heads`], each figure with its ± where core
/// gives one, as the app's table writes the cell (#2085, #2893).
fn figure_cells(name: String, figures: Option<SourcedFigures>, from: Option<f64>) -> Vec<String> {
    let (_, rate, amplitude, beat_error, _, ses) = figures.unwrap_or((
        Position::CH,
        None,
        None,
        None,
        None,
        session::FigureSes::NONE,
    ));
    vec![
        name,
        with_pm(rate, ses.rate, base_digits::RATE, true),
        signed(from, base_digits::RATE),
        with_pm(amplitude, ses.amplitude, base_digits::AMPLITUDE, false),
        with_pm(beat_error, ses.beat_error, base_digits::BEAT_ERROR, false),
    ]
}

/// The Average row, where there is one
/// ([`crate::stop::table::average_row`], #3598).
fn mean_row(name: &str, pf: &PositionsFigures) -> Option<Vec<String>> {
    let [rate, amplitude, beat_error] = pf.average_row()?;
    Some(vec![
        name.into(),
        signed(rate, base_digits::RATE),
        String::new(),
        plain(amplitude, base_digits::AMPLITUDE),
        plain(beat_error, base_digits::BEAT_ERROR),
    ])
}

/// The rows as a table: the first column to the left, the figures to the
/// right, a rule under the `head` header rows and above the last
/// `summary` rows.
fn table(rows: &[Vec<String>], head: usize, summary: usize) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..cols)
        .map(|c| {
            rows.iter()
                .filter_map(|r| r.get(c))
                .map(|s| s.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let total = widths.iter().sum::<usize>() + GAP.len() * cols.saturating_sub(1);
    let rule = format!("{}\n", "-".repeat(total));
    let summary_at = rows.len().saturating_sub(summary).max(head);
    let mut out = String::new();
    for (i, r) in rows.iter().enumerate() {
        if i == head || (i == summary_at && summary > 0) {
            out += &rule;
        }
        let mut l = String::new();
        for (c, w) in widths.iter().enumerate() {
            let cell = r.get(c).map_or("", String::as_str);
            let pad = " ".repeat(w - cell.chars().count());
            if c == 0 {
                l += &format!("{cell}{pad}");
            } else {
                l += &format!("{GAP}{pad}{cell}");
            }
        }
        out += l.trim_end();
        out.push('\n');
    }
    out
}

/// The 24 hour half set against the full-wind test
/// ([`session::comparison`], as the app's pane reads it): each position's
/// rate and amplitude at full wind and now, and the change, then Im and
/// Ie. Positions read in only one of the two are left out.
/// Im and Ie only where both were of the six.
fn comparison(
    e: Earlier,
    (later, list): (&[SourcedFigures], &[Position]),
    name: &dyn Fn(Position) -> String,
) -> String {
    let picked = [e.picked, list];
    let Some(c) = session::comparison(e.figures, e.hours.hours, later, e.lifts, picked) else {
        return String::new();
    };
    // The hours at the precision of their source, as the pane and the CSV
    // give them (Hugh and Norm on #1713).
    let now = e.hours.words();
    // Short heads, so the table keeps within the width: the section's
    // heading names both states in full.
    let later_head = e.hours.short();
    let mut rows = vec![
        vec![
            "Position".into(),
            "Rate".into(),
            String::new(),
            String::new(),
            "Amp.".into(),
            String::new(),
            String::new(),
        ],
        vec![
            String::new(),
            "Full".into(),
            later_head.clone(),
            "Change".into(),
            "Full".into(),
            later_head,
            "Change".into(),
        ],
        vec![
            String::new(),
            "s/d".into(),
            "s/d".into(),
            "s/d".into(),
            "°".into(),
            "°".into(),
            "°".into(),
        ],
    ];
    let (r, d) = (base_digits::RATE, base_digits::AMPLITUDE);
    for (p, v) in &c.rows {
        rows.push(vec![
            name(*p),
            signed(v[0], r),
            signed(v[1], r),
            signed(v[2], r),
            plain(v[3], d),
            plain(v[4], d),
            signed(v[5], d),
        ]);
    }
    let mut out = format!("\nAgainst the Full-Wind Test, {now}\n\n");
    out += &table(&rows, 3, 0);
    if c.six {
        out.push('\n');
        out += &facts(&[
            (session::IM_NAME, unit(signed(c.im, r), " s/d")),
            (session::IE_NAME, unit(plain(c.ie, r), " s/d")),
        ]);
    }
    if let Some(n) = c.amplitude_note(e.hours) {
        out += &wrap(&n, "");
    }
    out
}

/// The notes under a table: the beat error's source, that a co-axial's
/// amplitudes are estimates ([`estimate_note`]), `left_out`
/// ([`PositionsFigures::left_out`]), then each condition found in a
/// position's sound, a bullet each, the position named by `name`, and why
/// others have no figures ([`Header::unread`]).
fn notes(
    (readings, unread): (&[Reading], &[String]),
    ix: &StateIndices,
    left_out: Option<&str>,
    name: &dyn Fn(Position) -> String,
) -> String {
    let mut lines = about(readings, ix, left_out, name);
    lines.extend(unread.iter().cloned());
    listed(&lines)
}

/// The notes under a report's table, a line each.
fn listed(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut out = String::from("\nNotes\n");
    for l in lines {
        out += &wrap(l, "- ");
    }
    out
}

/// What a report says of how its `readings` were read: [`notes`] without
/// the positions left out.
pub(crate) fn about(
    readings: &[Reading],
    ix: &StateIndices,
    left_out: Option<&str>,
    name: &dyn Fn(Position) -> String,
) -> Vec<String> {
    let mut lines = ix.beat_error_lines(name);
    lines.extend(estimate_note(readings).map(String::from));
    lines.extend(left_out.map(String::from));
    lines.extend(crate::take::run_note(readings).map(String::from));
    for r in readings {
        lines.extend(conditions(&name(r.position), r.bph_set, &r.measurement));
    }
    lines
}

/// The note under a table of `readings` where any amplitude in it is a
/// co-axial's ([`crate::measure::coaxial_estimate_note`]).
pub fn estimate_note(readings: &[Reading]) -> Option<&'static str> {
    crate::measure::coaxial_estimate_note(readings.iter().flat_map(|r| &r.measurement.caveats))
}

/// The conditions found in one position's measurement, as plain facts:
/// no regular beat, no run of beats long enough for a rate, a rate off
/// every standard rate on Auto, clipping, a short stretch of beats, how its
/// beat error and sides were read, and what was left out as another watch's.
pub fn conditions(label: &str, bph_set: Option<u32>, m: &Measurement) -> Vec<String> {
    let mut out = Vec::new();
    if !m.watch_heard {
        out.push(format!(
            "{label}: {}",
            session::no_regular_beat_in(m, bph_set)
        ));
    }
    // A short stretch says its length below.
    let short = |c: &Caveat| matches!(c, Caveat::ShortSpan { .. });
    if m.no_run() && !m.caveats.iter().any(short) {
        out.push(format!(
            "{label}: beats were heard, but {}",
            crate::measure::no_run_text()
        ));
    }
    if m.clipped_beats > 0 {
        let pct = m.clipped_fraction * 100.0;
        out.push(if pct < 0.5 {
            format!("{label}: clipping on under 1% of beats")
        } else {
            format!("{label}: clipping on {pct:.0}% of beats")
        });
    }
    // Another watch heard in part of it (#3723); alone, it is said above.
    let part = |r: &&(u32, f64)| m.watch_heard && r.1 >= 0.5;
    out.extend(
        (m.other_rates_s.iter().filter(part))
            .map(|(bph, s)| format!("{label}: {s:.0} s heard at {bph} bph left out")),
    );
    // With no watch heard, the line above says the rate heard.
    let disagrees = |c: &&Caveat| m.watch_heard && matches!(c, Caveat::SetRateDisagrees { .. });
    let said = m.caveats.iter().filter(disagrees);
    out.extend(said.filter_map(|c| Some(format!("{label}: {}", c.long(None)?))));
    // No beats of a watch are heard while the verdict waits (#3837).
    let waits = |c: &Caveat| m.awaiting && matches!(c, Caveat::ShortSpan { .. });
    out.extend(m.caveats.iter().filter_map(|c| match waits(c) {
        true => Some(format!("{label}: {}", crate::measure::waiting_text())),
        false => caveat_condition(label, c),
    }));
    out
}

/// The line for a caveat a position's reading carries, where a table says
/// it.
fn caveat_condition(label: &str, c: &Caveat) -> Option<String> {
    match c {
        Caveat::ShortSpan { .. } => Some(format!("{label}: {}", c.short(0.0, 0)?)),
        Caveat::OffStandardRate(o) => {
            Some(format!("{label}: {}", crate::measure::off_standard_line(o)))
        }
        Caveat::BeatErrorAsSize => Some(format!(
            "{label}: beat error given as a size, its sign differs either side of a cut"
        )),
        Caveat::SidesByCount { count } => Some(format!(
            "{label}: Tick and Tock named by the beat count across {count} break{}, \
             not told apart by their sound",
            crate::measure::plural(*count)
        )),
        _ => None,
    }
}

/// The words of `text`, with "6.4 ± 0.6" kept as one.
pub(crate) fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut join_next = false;
    for w in text.split_whitespace() {
        match words.last_mut() {
            Some(last) if join_next || w == "±" => {
                last.push(' ');
                last.push_str(w);
            }
            _ => words.push(w.to_string()),
        }
        join_next = w == "±";
    }
    words
}

/// `text` wrapped at [`WIDTH`] columns, the first line opening with
/// `lead` and the others indented to match. A break never falls inside a
/// figure: the space either side of a "±" holds.
pub fn wrap(text: &str, lead: &str) -> String {
    let indent = " ".repeat(lead.chars().count());
    let mut out = String::new();
    let mut line = lead.to_string();
    let mut empty = true;
    for w in words(text) {
        let len = line.chars().count() + usize::from(!empty) + w.chars().count();
        if !empty && len > WIDTH {
            out += &line;
            out.push('\n');
            line = indent.clone();
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line += &w;
        empty = false;
    }
    out += &line;
    out.push('\n');
    out
}

fn signed(v: Option<f64>, digits: usize) -> String {
    v.filter(|x| x.is_finite())
        .map_or_else(|| MISSING.into(), |x| signed_text(x, digits))
}

/// A figure with its ± after it where `se` gives one (core
/// [`crate::figure_text::figure_with_pm`]: "+10.2 ± 0.3", the ± rounded
/// up), or the dash alone.
fn with_pm(v: Option<f64>, se: Option<f64>, digits: usize, signed: bool) -> String {
    v.filter(|x| x.is_finite()).map_or_else(
        || MISSING.into(),
        |x| crate::figure_text::figure_with_pm(x, se, digits, signed),
    )
}

fn plain(v: Option<f64>, digits: usize) -> String {
    v.filter(|x| x.is_finite())
        .map_or_else(|| MISSING.into(), |x| fixed_text(x, digits))
}

/// A figure with its unit ("-35.0 s/d", "-16°"), or the dash alone.
fn unit(v: String, u: &str) -> String {
    if v == MISSING {
        v
    } else {
        format!("{v}{u}")
    }
}

#[cfg(test)]
#[path = "text_report_tests.rs"]
mod tests;
