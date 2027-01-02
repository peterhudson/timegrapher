//! The first page of a report on two Positions Tests (#1866): both side by
//! side, the earlier first and grey, and what changed
//! ([`crate::session::test_changes`]).

use super::*;
use crate::clockstore::InputId;
use crate::session::{test_changes, Change, TestChanges, TestRead};
use chrono::NaiveDateTime;

/// The two tests and when each began, the earlier first.
pub(super) type InOrder = [(PathBuf, NaiveDateTime); 2];

/// `takes` in the order they were taken, where they are two Positions Tests
/// and it is known which was first.
pub(super) fn in_order(takes: &[PathBuf]) -> Option<InOrder> {
    let [a, b] = takes else { return None };
    if ![a, b].iter().all(|d| crate::library::is_positions_test(d)) {
        return None;
    }
    let (a, b) = ((a.clone(), started(a)?), (b.clone(), started(b)?));
    let order = match (began_utc(&a.0), began_utc(&b.0)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => a.1.cmp(&b.1),
    };
    match order {
        // Two with one heading can't be told apart on the page.
        _ if a.1 == b.1 => None,
        std::cmp::Ordering::Less => Some([a, b]),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some([b, a]),
    }
}

/// When the take in `dir` began, where its record says: the name of its
/// folder is to the minute, and is by clocks that can be put back or forward
/// before the next, or that are another time zone's.
fn began_utc(dir: &Path) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    let utc = crate::library::started_utc_in(dir)?;
    chrono::DateTime::parse_from_rfc3339(&utc).ok()
}

/// What the page has of both tests, drawn in this order.
pub(super) struct TwoTests {
    /// What heads each test's column: "15 Dec".
    columns: [String; 2],
    /// Each test's line under the title.
    lines: [String; 2],
    /// Each average's name, then both tests' and the change, each a figure
    /// and what follows it.
    averages: [(&'static str, [[String; 2]; 3]); 3],
    /// Neither test's rate is corrected for the clock.
    beside_rate: Option<&'static str>,
    /// Two to a position, the earlier test's first.
    pub(super) bars: Vec<Bar>,
    /// A position, then each figure's two and its change.
    table: Vec<[String; 10]>,
    /// A difference, both tests' and its change.
    differences: Vec<[String; 4]>,
    /// What About the Readings says of one test, or of some positions: a
    /// line each, as in its paragraph nothing would show where that ends.
    pub(super) own: Vec<String>,
}

/// A test read for the page.
struct Side {
    shown: Shown,
    list: Vec<Position>,
    lift_deg: f64,
    card: Option<InputId>,
    movement: [Option<String>; 3],
    watch: Option<String>,
    wind: Option<String>,
    temperature: Option<String>,
    note: Option<String>,
    said: Vec<String>,
    page: Option<take_page::TakePage>,
}

/// The sound card the whole take in `dir` was recorded on, where it is known.
fn card(dir: &Path) -> Option<InputId> {
    let m = crate::library::manifest_of(dir).ok()?;
    let mut cards = (m.recordings.iter()).map(|r| {
        // Another input had its name, so it can't be told from that one.
        let (card, twin) = crate::clockstore::recorded_device(&dir.join(&r.file))?;
        (!twin).then_some(card)
    });
    let first = cards.next()??;
    let one = cards.all(|c| c.is_some_and(|c| c.same(&first)));
    one.then_some(first)
}

fn side(dir: &Path, about: &About) -> Result<Side, String> {
    let name = |p: Position| p.words_in(about.names);
    with_take(dir, about.names, |s, ctx| {
        let shown = Shown::of(s, &name);
        let page = match about.report.take_pages {
            TakePages::Results => {
                let title = title(s, dir, about);
                // The first page's table has no ±.
                let hasnt = [true; 2];
                Some(results_page((s, ctx), &title, &shown, hasnt, about.names)?)
            }
            _ => None,
        };
        let note = s.notes.map(str::trim).filter(|n| !n.is_empty());
        let (wind, run) = wind_of(&shown.readings);
        Ok(Side {
            list: positions_over(s, &shown.readings).1.to_vec(),
            lift_deg: s.lift_deg,
            card: card(dir),
            movement: movement(s, &shown.readings),
            watch: s.watch.map(String::from),
            wind: wind_words(wind, run),
            temperature: temperature_of(&shown.readings),
            note: note.filter(|_| about.report.take_note).map(String::from),
            said: shown.said(s, &name),
            page,
            shown,
        })
    })
}

/// The title and the parts of the report on `tests`, all but their photos.
/// They are read one at a time.
pub(super) fn read(tests: &InOrder, about: &About) -> Result<(Title, Vec<Part>), String> {
    let name = |p: Position| p.words_in(about.names);
    let [(first, first_at), (second, second_at)] = tests;
    let mut sides = [side(first, about)?, side(second, about)?];
    let (columns, on) = columns([*first_at, *second_at]);
    let uncorrected = sides.iter().all(|s| s.shown.averages.beside_rate.is_some());
    for side in sides.iter_mut().filter(|_| uncorrected) {
        // It is said once, beside the rate.
        side.said.retain(|line| line != UNCORRECTED);
    }
    let changes = test_changes(&sides.each_ref().map(|s| TestRead {
        readings: &s.shown.readings,
        list: &s.list,
        table: &s.shown.table,
        averages: &s.shown.of,
        lift_deg: Some(s.lift_deg),
        card: s.card.as_ref(),
    }));

    let common = list::common(sides.iter().map(|s| &s.movement));
    let line = |side: &Side, at: NaiveDateTime| {
        let began = at.format(DATE).to_string();
        let taken: Vec<String> = [Some(began), side.wind.clone()]
            .into_iter()
            .flatten()
            .collect();
        let own = list::own(Some(&side.movement), &common);
        let all = [
            Some(taken.join(", ")),
            Some(in_a_line(own)).filter(|o| !o.is_empty()),
            side.temperature.clone(),
        ];
        all.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    };
    let lines = [line(&sides[0], *first_at), line(&sides[1], *second_at)];
    let mut details = vec![in_a_line(common)];
    details.retain(|d| !d.is_empty());
    details.extend(of_the_watch(about));
    let title = Title {
        watch: watch_name(about, sides.iter().find_map(|s| s.watch.as_deref())),
        details,
        test: format!("Two Positions Tests, {} apart", apart(tests)),
        // Each test's line has its own.
        temperature: None,
    };

    let said = [0, 1].map(|i| (columns[i].clone(), &sides[i].said[..]));
    let of_one = |line: &String| columns.iter().any(|c| line.starts_with(&format!("{c}: ")));
    let (mut own, mut about_readings): (Vec<String>, Vec<String>) =
        list::said_of(&said).into_iter().partition(of_one);
    let (of_all, of_some) = why_no_change(&changes, &columns, &on, &name);
    about_readings.extend(of_all);
    own.extend(of_some);
    if changes.averages.iter().any(|c| c.se.is_some()) {
        about_readings.push(CHANGE_PM.into());
    }
    let notes = [0, 1].map(|i| Some(format!("{}: {}", columns[i], sides[i].note.as_ref()?)));
    let notes: Vec<String> = notes.into_iter().flatten().collect();

    let mut page = TwoTests::new(&sides, changes, (columns, lines), about.report, &name);
    page.own = own;
    let mut parts = vec![Part::TwoTests(Box::new(page))];
    if !notes.is_empty() {
        parts.push(Part::Notes(notes.join("\n")));
    }
    parts.push(Part::AboutReadings(about_readings));
    let pages = sides.into_iter().filter_map(|s| s.page);
    parts.extend(pages.map(|p| Part::Take(Box::new(p))));
    Ok((title, parts))
}

/// Said once of the changes that have a ± (Norm 268 and Hugh 228 on #1866).
pub(super) const CHANGE_PM: &str =
    "The ± of a change says how well the two tests were read. A change \
    under twice its ± may be no change at all. A larger one is a real difference between the \
    two readings, but a watch also changes by itself from hour to hour, and with wind and \
    temperature.";

/// Why figures both tests have are given no change: what is said of all
/// that both have, and of some positions.
pub(super) fn why_no_change(
    changes: &TestChanges,
    columns: &[String; 2],
    on: &[String; 2],
    name: &dyn Fn(Position) -> String,
) -> (Vec<String>, Vec<String>) {
    let tests = columns.each_ref().map(|c| &c[..]);
    let on = on.each_ref().map(|c| &c[..]);
    let reason = |(why, of): &(crate::session::NoChange, Vec<Position>)| {
        let why = why.text(tests, on);
        match &of[..] {
            [] => why,
            of => {
                let of: Vec<String> = of.iter().map(|p| name(*p)).collect();
                format!("{}: {why}", of.join(", "))
            }
        }
    };
    let (of_all, of_some): (Vec<_>, Vec<_>) = changes.why.iter().partition(|w| w.1.is_empty());
    let mut why: Vec<String> = of_all.into_iter().map(reason).collect();
    if changes.other_positions {
        why.push(
            "No change is given for an average or a difference that isn't of the same positions \
             in both tests."
                .into(),
        );
    }
    (why, of_some.into_iter().map(reason).collect())
}

/// What heads the column of each of two tests that began `at`, and the same
/// after its "on" or "at": their dates, with the year where the years differ,
/// or their times on one day.
pub(super) fn columns(at: [NaiveDateTime; 2]) -> ([String; 2], [String; 2]) {
    let [a, b] = at.map(|t| t.date());
    let (word, format) = match chrono::Datelike::year(&a) == chrono::Datelike::year(&b) {
        _ if a == b => ("at", "%-I:%M %P"),
        true => ("on", "%-d %b"),
        false => ("on", "%-d %b %Y"),
    };
    let columns = at.map(|t| t.format(format).to_string());
    let on = columns.each_ref().map(|c| format!("{word} {c}"));
    (columns, on)
}

/// How long after the first test the second began: in hours, and in days from
/// three of them.
pub(super) fn apart([(first, first_at), (second, second_at)]: &InOrder) -> String {
    let apart = match (began_utc(first), began_utc(second)) {
        (Some(a), Some(b)) => b - a,
        _ => *second_at - *first_at,
    };
    let hours = apart.num_seconds() as f64 / 3600.0;
    match hours < 72.0 {
        true => format!("{hours:.1} hours"),
        false => format!("{:.0} days", hours / 24.0),
    }
}

impl TwoTests {
    fn new(
        sides: &[Side; 2],
        changes: TestChanges,
        (columns, lines): ([String; 2], [String; 2]),
        report: &Template,
        name: &dyn Fn(Position) -> String,
    ) -> TwoTests {
        let averages = [0, 1, 2].map(|i| {
            let (digits, _, unit) = HEADS[i];
            let test = |side: &Side| {
                let [_, figure, after] = side.shown.averages.figures[i].clone();
                [figure, after]
            };
            let c = changes.averages[i];
            let change = match c.change {
                Some(_) => large((c.change, c.se), digits, true, unit),
                None => Default::default(),
            };
            (AVERAGES[i], [test(&sides[0]), test(&sides[1]), change])
        });
        let bar = |p: Position, side: &Side| {
            let read = side
                .shown
                .table
                .ix
                .positions
                .iter()
                .find(|v| v.position == p);
            Bar {
                name: name(p),
                rate: read.and_then(|v| v.rate_s_per_day),
                pm: read.and_then(|v| v.ses.rate),
            }
        };
        let positions = &changes.positions;
        TwoTests {
            bars: (positions.iter())
                .flat_map(|(p, _)| [bar(*p, &sides[0]), bar(*p, &sides[1])])
                .collect(),
            table: match report.table {
                true => positions.iter().map(|(p, c)| row(name(*p), c)).collect(),
                false => Vec::new(),
            },
            differences: match report.differences {
                true => differences(sides, &changes, name),
                false => Vec::new(),
            },
            beside_rate: (sides[0].shown.averages.beside_rate)
                .and(sides[1].shown.averages.beside_rate),
            columns,
            lines,
            averages,
            own: Vec::new(),
        }
    }
}

/// A figure of both tests and its change, each blank where there is none.
fn in_columns(c: &Change, digits: usize, signed: bool, unit: &str) -> [String; 3] {
    let text =
        |v: Option<f64>, signed| v.map_or_else(String::new, |v| bare(v, digits, signed, unit));
    [
        text(c.of[0], signed),
        text(c.of[1], signed),
        text(c.change, true),
    ]
}

fn row(name: String, of: &[Change; 3]) -> [String; 10] {
    let mut row: [String; 10] = Default::default();
    row[0] = name;
    for (i, c) in of.iter().enumerate() {
        let (digits, signed, unit) = HEADS[i];
        // The others' units are in the headings.
        let unit = if unit == "°" { unit } else { "" };
        let cells = in_columns(c, digits, signed, unit);
        row[1 + 3 * i..4 + 3 * i].clone_from_slice(&cells);
    }
    row
}

/// The rows under the table, each where either test gives it.
fn differences(
    sides: &[Side; 2],
    changes: &TestChanges,
    name: &dyn Fn(Position) -> String,
) -> Vec<[String; 4]> {
    let rows = between_positions(&sides[0].shown.table.ix).map(|(row, _)| row);
    let mut rows = rows.map(|(what, ..)| what.to_string()).to_vec();
    let max = |s: &Side| Some(name(s.shown.table.ix.beat_error_max?.position));
    rows.push(match sides.each_ref().map(max) {
        [Some(a), Some(b)] if a == b => format!("Largest beat error, {a} both times"),
        [Some(a), Some(b)] => format!("Largest beat error, {a} then {b}"),
        [a, b] => format!("Largest beat error, {}", a.or(b).unwrap_or_default()),
    });
    let kinds = between_positions(&sides[0].shown.table.ix).map(|((_, d, s, u), _)| (d, s, u));
    let kinds = kinds
        .into_iter()
        .chain([(base_digits::BEAT_ERROR, false, " ms")]);
    (rows.into_iter().zip(kinds).zip(&changes.differences))
        .filter(|(_, c)| c.of.iter().any(Option::is_some))
        .map(|((what, (digits, signed, unit)), c)| {
            let [a, b, change] = in_columns(c, digits, signed, unit);
            [what, a, b, change]
        })
        .collect()
}

/// A figure of the later test, and of the earlier.
const TEST_STYLES: [Style; 2] = [SECONDARY, BODY];

pub(super) fn draw(l: &mut Layout, t: &TwoTests) {
    draw_lines(l, &t.lines);
    draw_averages(l, t);
    draw_chart(l, &t.bars, 2);
    if !t.table.is_empty() {
        draw_table(l, t);
    }
    if !t.differences.is_empty() {
        draw_differences(l, t);
    }
}

/// Each test's line, after the colours of its bars.
fn draw_lines(l: &mut Layout, lines: &[String; 2]) {
    l.y += 4.0;
    let colours: [&[u32]; 2] = [&[colour::EARLIER], &[colour::GAINS, colour::LOSES]];
    for (line, colours) in lines.iter().zip(colours) {
        let mut x = SIDE;
        for c in colours {
            l.sheet.block([x, l.y + 4.0, 12.0, 12.0], *c);
            x += 15.0;
        }
        x += 4.0;
        let line = match colours.len() {
            1 => line.clone(),
            _ => format!("{line} (dark gains, light loses)"),
        };
        for text in l.sheet.wrapped(&line, l.right() - x, BODY) {
            l.sheet.text((x, l.y + 10.0), &text, BODY);
            l.y += 20.0;
        }
    }
}

fn draw_averages(l: &mut Layout, t: &TwoTests) {
    const AVERAGE_ROW: f32 = 22.0;
    let note = if t.beside_rate.is_some() { 14.0 } else { 0.0 };
    let height = 29.0 + 3.0 * AVERAGE_ROW + 5.0 + note;
    l.room(10.0 + height);
    l.y += 10.0;
    l.rule(colour::RULE);
    let (top, column) = (l.y, l.width() / 3.0);
    let names = [&t.columns[0][..], &t.columns[1][..], "Change"];
    let named = names.map(|n| l.sheet.width(n, SECONDARY));
    let named = named.into_iter().fold(0.0, f32::max) + 14.0;
    for (i, (average, figures)) in t.averages.iter().enumerate() {
        let edge = SIDE + column * i as f32;
        let x = if i == 0 { edge } else { edge + 18.0 };
        if i > 0 {
            let (from, to) = ((edge, top), (edge, top + height));
            l.sheet.line(from, to, 1.0, colour::LIGHT_RULE);
        }
        l.sheet.text((x, top + 18.0), average, SECONDARY);
        for (k, [figure, after]) in figures.iter().enumerate() {
            let y = top + 29.0 + AVERAGE_ROW * (k as f32 + 0.5);
            l.sheet.text((x, y), names[k], SECONDARY);
            l.sheet.text((x + named, y), figure, semibold(20.0));
            let w = l.sheet.width(figure, semibold(20.0));
            l.sheet.text((x + named + w + 7.0, y + 1.5), after, SMALL);
        }
    }
    if let Some(note) = t.beside_rate {
        let y = top + height - 12.0;
        l.sheet.text((SIDE, y), note, style(11.0, colour::INK));
    }
    l.y = top + height;
    l.rule(colour::RULE);
}

/// The right edges of `n` columns as wide as each other, after a first that
/// ends at `from`.
fn edges(l: &Layout, n: usize, from: f32) -> Vec<f32> {
    let wide = (l.right() - from) / n as f32;
    (1..=n).map(|i| from + wide * i as f32).collect()
}

/// `names` at the right of their columns, each in as many lines as it takes.
fn draw_heads(l: &mut Layout, first: &str, names: &[&str], edges: &[f32]) {
    const HEAD_LINE: f32 = 14.0;
    let wide = edges[1] - edges[0] - 6.0;
    let heads: Vec<_> = (names.iter())
        .map(|n| l.sheet.wrapped(n, wide, SMALL))
        .collect();
    let lines = heads.iter().map(Vec::len).max().unwrap_or(1);
    let foot = l.y + HEAD_LINE * (lines - 1) as f32 + l.row / 2.0;
    l.sheet.text((SIDE, foot), first, SMALL);
    for (head, x) in heads.iter().zip(edges) {
        for (i, line) in head.iter().rev().enumerate() {
            l.sheet
                .text_right((*x, foot - HEAD_LINE * i as f32), line, SMALL);
        }
    }
    l.y = foot + l.row / 2.0;
}

/// Rows under `heads`, said again on each page: a name, then the earlier
/// test's figure, the later's and the change, for each figure there is.
fn draw_rows<'a>(
    l: &mut Layout,
    rows: impl Iterator<Item = &'a [String]>,
    edges: &[f32],
    heads: impl Fn(&mut Layout),
) {
    heads(l);
    let wide = edges[0] - (edges[1] - edges[0]) * 0.9 - SIDE;
    for row in rows {
        let name = l.sheet.wrapped(&row[0], wide, BODY);
        let more = (name.len().max(1) - 1) as f32 * LINE;
        if l.room(l.row + more) {
            heads(l);
        }
        l.rule(colour::LIGHT_RULE);
        let y = l.y + l.row / 2.0;
        for (i, line) in name.iter().enumerate() {
            l.sheet.text((SIDE, y + LINE * i as f32), line, BODY);
        }
        for (i, (x, text)) in edges.iter().zip(&row[1..]).enumerate() {
            let style = TEST_STYLES[usize::from(i % 3 > 0)];
            l.sheet.text_right((*x, y), text, style);
        }
        l.y += l.row + more;
    }
}

fn draw_table(l: &mut Layout, t: &TwoTests) {
    l.room(10.0 + 3.0 * l.row + 14.0);
    l.y += 10.0;
    let edges = edges(l, 9, SIDE + 108.0);
    let names = [&t.columns[0][..], &t.columns[1][..], "Change"];
    let heads = |l: &mut Layout| {
        for (i, over) in ["Rate (s/d)", "Amplitude", "Beat Error (ms)"]
            .iter()
            .enumerate()
        {
            let at = (edges[3 * i + 2], l.y + 9.0);
            l.sheet.text_right(at, over, SMALL);
        }
        l.y += 18.0;
        draw_heads(l, "Position", &names.repeat(3), &edges);
    };
    draw_rows(l, t.table.iter().map(|r| &r[..]), &edges, heads);
}

fn draw_differences(l: &mut Layout, t: &TwoTests) {
    l.room(6.0 + 2.0 * l.row);
    l.y += 6.0;
    let edges = edges(l, 3, SIDE + l.width() * 0.6);
    let names = [&t.columns[0][..], &t.columns[1][..], "Change"];
    let heads = |l: &mut Layout| draw_heads(l, "", &names, &edges);
    draw_rows(l, t.differences.iter().map(|r| &r[..]), &edges, heads);
}

/// Two made-up tests of as many positions as a test wants.
#[cfg(test)]
pub(super) fn made_up(positions: usize) -> TwoTests {
    let columns = ["15 Dec", "16 Dec"].map(String::from);
    let figure = |f: &str, after: &str| [f.to_string(), after.to_string()];
    let average = [
        figure("−1.6", "± 0.2 s/d"),
        figure("−4.4", "± 0.2 s/d"),
        figure("−2.8", "± 0.3 s/d"),
    ];
    let name = |i: usize| format!("Position {i}");
    let bars = |i: usize| {
        [1.0, -2.0].map(|rate| Bar {
            name: name(i),
            rate: Some(rate),
            pm: Some(0.3),
        })
    };
    let row = |i: usize| {
        let cells = ["+1.0", "−2.0", "−3.0", "280°", "260°", "−20°"];
        let all = cells.iter().chain(&["0.30", "0.31", "+0.01"]);
        let mut row = vec![name(i)];
        row.extend(all.map(|c| c.to_string()));
        row.try_into().unwrap()
    };
    TwoTests {
        lines: ["15 December 2026, 9:19 pm", "16 December 2026, 9:25 pm"].map(String::from),
        averages: AVERAGES.map(|name| (name, average.clone())),
        beside_rate: None,
        bars: (0..positions).flat_map(bars).collect(),
        table: (0..positions).map(row).collect(),
        differences: vec![["A difference", "1", "2", "+1"].map(String::from); 4],
        columns,
        own: Vec::new(),
    }
}
